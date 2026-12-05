#!/usr/bin/env python3
"""Reserved-seed whole-field check after frozen player development selection."""
import argparse
from copy import deepcopy
import fcntl
import hashlib
import importlib.util
from pathlib import Path

HERE=Path(__file__).resolve().parent
ROOT=HERE.parents[1]
SEARCH=ROOT/'experiments/early_playable_v1'
spec=importlib.util.spec_from_file_location('early_playable_search',SEARCH/'run.py')
s=importlib.util.module_from_spec(spec);spec.loader.exec_module(s)
e,legacy=s.e,s.legacy
spec=importlib.util.spec_from_file_location('early_joint_source',HERE/'joint_followup.py')
joint=importlib.util.module_from_spec(spec);spec.loader.exec_module(joint)


def validated_selection(archive_path,review_path,joint_archive_path=None,joint_review_path=None):
    archive=legacy.load(archive_path);review=legacy.load(review_path)
    if review!=s.review(archive,legacy.load(SEARCH/'plan-v1.json')):raise ValueError('development review does not match retained native rows')
    if (joint_archive_path is None)!=(joint_review_path is None):raise ValueError('joint evidence must be supplied together')
    extra=None
    if joint_archive_path is not None:
        a=legacy.load(joint_archive_path);extra=legacy.load(joint_review_path)
        if review['status']!='REFINE' or review['failures']:raise ValueError('joint phase requires valid original no-win result')
        if a['initial_search_sha256']!=legacy.sha(archive_path) or a['initial_review_sha256']!=legacy.sha(review_path):raise ValueError('joint source search changed')
        if extra!=joint.review(a,legacy.load(SEARCH/'plan-v1.json')):raise ValueError('joint review does not match retained native rows')
    selected=selection(archive_path,review,extra)
    if extra is not None:
        selected['joint_archive_sha256']=legacy.sha(joint_archive_path)
        selected['joint_review_sha256']=legacy.sha(joint_review_path)
        selected['joint_protocol_sha256']=legacy.sha(HERE/'JOINT_FOLLOWUP.md')
    selected['search_review_sha256']=legacy.sha(review_path)
    selected['source_plan_sha256']=legacy.sha(SEARCH/'plan-v1.json')
    return selected


def selection(search_archive,search_review,joint_review=None):
    if search_review['status']!='PLAYER_WIN_FOUND' and (joint_review is None or joint_review['status']!='PLAYER_WIN_FOUND'):raise ValueError('no eligible development winner; use bounded intervention phase')
    average={recipe:sum(next(c['time_s'] for c in g['candidates'] if c['recipe']==recipe)/next(c['time_s'] for c in g['candidates'] if c['recipe']=='baseline')-1 for g in search_review['groups'])/4 for recipe in s.RECIPES}
    global_recipe=min(s.RECIPES,key=lambda name:(average[name],s.RECIPES.index(name)))
    contexts=[]
    for circuit in ['MONZA','SILVERSTONE']:
        choices=search_review['groups']+(joint_review['groups'] if joint_review is not None else [])
        g=min([g for g in choices if g['circuit']==circuit],key=lambda g:(g['best']['gap_best_rival_s'],g['budget']))
        contexts.append({'circuit':circuit,'budget':g['budget'],'player':deepcopy(g['best']['case']),'recipe':g['best']['recipe']})
    contexts.append({'circuit':'ZANDVOORT','budget':12,'player':s.vary(s.baseline('ZANDVOORT',12),global_recipe),'recipe':global_recipe})
    return {'schema':'pitgun.early-playable-reserved-selection/v1','search_archive_sha256':legacy.sha(search_archive),
            'reserved_seed':85479,'global_recipe':global_recipe,'contexts':contexts,'driver_traits_changed':False,'rival_preparations_changed':False,'runtime_admitted':False}


def matrix(selected):
    if selected['reserved_seed']!=85479:raise ValueError('reserved seed changed')
    if [c['circuit'] for c in selected['contexts']]!=['MONZA','SILVERSTONE','ZANDVOORT']:raise ValueError('reserved contexts changed')
    result=[]
    for ctx in selected['contexts']:
        if ctx['circuit']=='MONZA' and ctx['budget']==14 and 'joint_archive_sha256' in selected:
            rivals=joint.rivals()
        else:
            rivals=[r['case'] for r in s.prior(1)['rows'] if r['case']['kind']=='field_envelope_v1' and r['case']['circuit']==ctx['circuit'] and r['case']['effective_budget']==ctx['budget'] and r['case']['actor']!='balanced_reference']
        rivals=list({c['actor']:c for c in rivals}.values())
        if len(rivals)!=9:raise ValueError('missing reserved nine')
        for original in rivals+[ctx['player']]:
            c=deepcopy(original);c['seed']=selected['reserved_seed'];c['id']=f'early-playable-reserve-v1/{ctx["circuit"]}/{ctx["budget"]}/{c["actor"]}'
            result.append({'case':c,'fresh':False})
    if len(result)!=30 or len({x['case']['id'] for x in result})!=30:raise ValueError('reserved matrix drift')
    return result


def finish_time(row):
    value=row['data']['outcome'].get('time_s')
    return value if isinstance(value,(int,float)) else float('inf')


def review(a,plan,selected):
    m=matrix(selected);failures=[];groups=[]
    if not a['complete'] or len(a['rows'])!=30 or a['source_matrix_sha256']!=hashlib.sha256(legacy.encoded(m)).hexdigest():raise ValueError('incomplete/mutated reserve')
    for row,item in zip(a['rows'],m):
        c=item['case'];d=row['data']
        if row['case']!=c or d['case']!=c or row['binary_sha256']!=plan['binary_sha256']['legacy'] or row['checks']!=legacy.BASE.checks(d):raise ValueError('reserved native binding drift')
        errors=e.s.prefix_checks(d)+row['checks']
        if not d['outcome']['ok']:errors.append('complete_gp_required')
        if d['receipt']['initial_state']['fuel_mass']!=100:errors.append('initial_fuel_scope')
        if d['laps']:
            if d['laps'][-1]['fuel_after_lap_kg']<5:errors.append('reserve_below_5kg')
            peak=max(l['engine_max_c'] for l in d['laps'])
            if peak>150 or (c['effective_allocation'][3]>=2 and peak>135):errors.append('engine_thermal_gate')
        if errors:failures.append({'id':c['id'],'errors':errors})
    for ctx in selected['contexts']:
        rows=[r for r in a['rows'] if r['case']['circuit']==ctx['circuit'] and r['case']['effective_budget']==ctx['budget']]
        order=sorted(rows,key=finish_time)
        player=next(r for r in rows if r['case']['actor']=='balanced_reference')
        rank=1+sum(finish_time(r)<finish_time(player) for r in rows if r is not player)
        groups.append({'circuit':ctx['circuit'],'budget':ctx['budget'],'recipe':ctx['recipe'],'player_position':rank,'order':[r['case']['actor'] for r in order]})
    passed=not failures and any(g['player_position']==1 for g in groups)
    return {'schema':'pitgun.early-playable-reserved-review/v1','status':'RESERVED_PLAYER_WIN_PASS' if passed else 'REFINE',
            'attempts':30,'completed_gp':sum(r['data']['outcome']['ok'] for r in a['rows']),'failures':failures,'groups':groups,
            'accepted_laps':sum(len(r['data']['laps']) for r in a['rows']),'runtime_admitted':False,
            'scope':'Reserved-seed I fields; no all-setup optimum claim, actual-HQ/native-WASM/signed admission remain separate.'}


def main():
    p=argparse.ArgumentParser()
    for key in ['binary','cache','output','selection']:p.add_argument('--'+key,type=Path,required=True)
    for key in ['search-archive','search-review']:p.add_argument('--'+key,type=Path,required=True)
    for key in ['joint-archive','joint-review']:p.add_argument('--'+key,type=Path)
    args=p.parse_args();selected=legacy.load(args.selection)
    if selected!=validated_selection(args.search_archive,args.search_review,args.joint_archive,args.joint_review):raise ValueError('frozen selection differs from development evidence')
    evidence=[f for f in [args.search_archive,args.search_review,args.joint_archive,args.joint_review] if f is not None]
    evidence_sha=[legacy.sha(f) for f in evidence]
    plan=legacy.load(SEARCH/'plan-v1.json');plan['retained_files']=dict(plan['retained_files'])
    for f in list(HERE.glob('*.py'))+list(SEARCH.glob('*.py'))+[SEARCH/'plan-v1.json',SEARCH/'candidate-v1.json',SEARCH/'ACCEPTANCE.md',HERE/'ACCEPTANCE.md',args.selection]:plan['retained_files'][str(f.resolve().relative_to(ROOT))]=legacy.sha(f)
    if args.joint_archive is not None:
        for f in [HERE/'JOINT_FOLLOWUP.md',HERE/'reachable-budgets-v1.json']:plan['retained_files'][str(f.relative_to(ROOT))]=legacy.sha(f)
    m=matrix(selected);args.cache.mkdir(parents=True,exist_ok=True)
    with(args.cache.parent/'native-worker.lock').open('a') as lock:
        fcntl.flock(lock,fcntl.LOCK_EX|fcntl.LOCK_NB)
        worker=e.Worker(args.binary,args.cache/'native',plan)
        if worker.identity['binary_sha256']!=plan['binary_sha256']['legacy']:raise ValueError('wrong frozen native executable')
        for item in m:
            d=worker.execute(item['case'],resolve=True)['data']
            if not d.get('resolved_only'):raise ValueError('reserve resolution failed')
        j=legacy.Journal(args.cache/'journal',worker.cache,worker.identity,m)
        progress=legacy.advance_batch(worker,j,m,args.cache/'progress.json',30,7200.)
        worker.verify()
        if [legacy.sha(f) for f in evidence]!=evidence_sha:raise ValueError('development evidence changed during reserve')
        if not progress['complete']:print(progress,flush=True);return
        output=args.cache/'results.json.gz'
        if not output.exists():j.export(output,{'schema':'pitgun.early-playable-reserved-results/v1','selection':selected,'provenance':worker.pin,'source_matrix_sha256':hashlib.sha256(legacy.encoded(m)).hexdigest()})
        a=legacy.load(output)
        if a['journal_sha256']!=legacy.sha(j.path):raise ValueError('reserved journal changed')
        result=review(a,legacy.load(SEARCH/'plan-v1.json'),selected)
        if not args.output.exists() or legacy.load(args.output)!=result:legacy.write(args.output,result)
        print({k:result[k] for k in ['status','attempts','completed_gp','failures','groups']},flush=True)


if __name__=='__main__':main()
