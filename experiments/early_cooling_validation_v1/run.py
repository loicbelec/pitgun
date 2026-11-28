#!/usr/bin/env python3
"""Fresh early cooling/common-charge validation, fixed nine and bounded references."""
import argparse
from copy import deepcopy
import fcntl
import hashlib
import importlib.util
from pathlib import Path

HERE=Path(__file__).resolve().parent
ROOT=HERE.parents[1]
spec=importlib.util.spec_from_file_location('early_development',ROOT/'experiments/early_cooling_design_v1/run.py')
e=importlib.util.module_from_spec(spec);spec.loader.exec_module(e)
s,v,legacy=e.s,e.v,e.legacy


def previous(era):
    a=legacy.load(ROOT/f'experiments/early_cooling_design_v1/results/era{era}-v1.json.gz')
    return {r['case']['id']:r for r in a['rows']}


def design(plan,era):
    previous_rows=previous(era)
    control=next(r for r in previous_rows.values()if r['case']['id']==f'early-cooling-v1/{era}/MONZA/career/exit')
    matrix=[{'case':deepcopy(control['case']),'fresh':False,'role':'historical','group':None}]
    development=legacy.load(ROOT/'experiments/early_cooling_design_v1/plan-v1.json')
    for m in e.design(development,era):
        if m['role']!='career'or m['fresh']:continue
        c=deepcopy(m['case']);c.update(id=c['id'].replace('early-cooling-v1','early-validation-v1'),seed=plan['seed'],initial_fuel_kg=plan['initial_fuel_kg'][str(era)])
        matrix.append({'case':c,'fresh':False,'role':'career','group':None})
    profile=legacy.load(ROOT/plan['career_profile'])
    for circuit,cap in plan['field_groups'][str(era)]:
        ctx=next(c for c in profile['contexts']if c['era']==era and c['circuit']==circuit)
        proposals=[c for c in ctx['cases']if c['budget']==cap]
        if len(proposals)!=9:raise ValueError('fixed nine preparation missing')
        group=f'{era}/{circuit}/{cap}'
        base=deepcopy(control['case']);energy,hardware=e.revisions('v8_1960'if era==1 else'v8_1970')
        base.update(circuit=circuit,fixture_id=f'craft_engineering:era{era}-exit',kind='field',seed=plan['seed'],
            initial_fuel_kg=plan['initial_fuel_kg'][str(era)],energy_supply_revision=energy,cooling_hardware_revision=hardware,effective_budget=cap)
        for p in proposals:
            c=deepcopy(base);c.update(id=f'early-validation-v1/{group}/{p["actor"]}',actor=p['actor'],
                effective_allocation=p['allocation'],gear=p['gear'],downforce=p['downforce'],strategy=p['strategy'],mode=profile['roster'][p['actor']]['mode'])
            matrix.append({'case':c,'fresh':False,'role':'rival','group':group})
        franz=next(p for p in proposals if p['actor']=='franz_hermann')
        floor=[0,0,0,0]if era==1 else[2,1,4,1]
        balanced=legacy.BASE.scale([1,1,1,1],cap,floor)
        concentrated=([0,cap//2,cap-cap//2,0]if era==1 else[2,(cap-3)//2,cap-3-(cap-3)//2,1])
        choices=[('concentrated',concentrated,franz['gear'],franz['downforce']),
            ('balanced',balanced,.5,.5),('balanced_shorter',balanced,.35,.5),
            ('cooling_aware',legacy.BASE.scale([1,2,3,2],cap,floor),franz['gear'],franz['downforce']),
            ('franz_preparation',franz['allocation'],franz['gear'],franz['downforce'])]
        for label,points,gear,df in choices:
            c=deepcopy(base);c.update(id=f'early-validation-v1/{group}/player/{label}',actor='balanced_reference',mode='balanced',effective_allocation=points,gear=gear,downforce=df,strategy=franz['strategy'])
            matrix.append({'case':c,'fresh':False,'role':'player','group':group})
    if era==2:
        c=deepcopy(previous_rows['early-cooling-v1/2/MONTREAL/field/moderate']['case']);c.update(id=c['id']+'/105kg-pair',initial_fuel_kg=105.)
        matrix.append({'case':c,'fresh':False,'role':'mass_pair','group':None})
    repeat=next(m for m in matrix if m['role']=='rival'and m['case']['actor']=='franz_hermann')
    matrix.append(dict(deepcopy(repeat),fresh=True))
    if len(matrix)!=plan['era_gp_counts'][str(era)]:raise ValueError('validation matrix count changed')
    return matrix


def preflight(worker,plan,era,matrix):
    old=previous(era);count=0
    for m in matrix:
        if m['fresh']:continue
        c=m['case'];d=worker.execute(c,resolve=True)['data']
        if not d.get('resolved_only'):raise ValueError('validation input invalid')
        r=d['receipt']
        if m['role']=='historical':
            if r!=old[c['id']]['data']['receipt']:raise ValueError('historical receipt changed')
        elif r['initial_state']['fuel_mass']!=plan['initial_fuel_kg'][str(era)]:raise ValueError('unequal common starting mass')
        if m['role']=='mass_pair':
            before=deepcopy(old[c['id'].removesuffix('/105kg-pair')]['data']['receipt']);after=deepcopy(r)
            for x in [before,after]:x.pop('physical_input_digest');x['initial_state'].pop('fuel_mass')
            if before!=after:raise ValueError('paired charge changed non-mass input')
        count+=1
    return {'unique_resolutions':count,'common_initial_mass_bound':True,'mass_pair_non_mass_identity':True}


def review(archives,plan):
    bridges=[];repeats=[];failures=[];rows=[];groups=[]
    for era,a in archives.items():
        matrix=design(plan,era);jm=e.journal_matrix(matrix);old=previous(era);originals={}
        if not a['complete']or len(a['rows'])!=len(matrix)or a['source_matrix_sha256']!=hashlib.sha256(legacy.encoded(jm)).hexdigest()or a['provenance']['identity']['binary_sha256']!=plan['binary_sha256']['legacy']:raise ValueError('changed validation archive')
        for row,m in zip(a['rows'],matrix):
            c=m['case'];d=row['data']
            if row['case']!=c or d['case']!=c or row['binary_sha256']!=plan['binary_sha256']['legacy']or row['checks']!=v.checks(d,era):raise ValueError('changed native binding')
            if m['fresh']:repeats.append(d==originals[c['id']]);continue
            originals[c['id']]=d
            if m['role']=='historical':bridges.append(d==old[c['id']]['data']);continue
            x=s.summarize(row);x.update(era=era,role=m['role'],group=m['group']);rows.append(x)
            errors=s.prefix_checks(d)+[x for x in row['checks']if x not in ['fuel_scope','physical_or_resolution_failure']]
            if x['initial_fuel_kg']!=plan['initial_fuel_kg'][str(era)]:errors.append('initial_mass_scope')
            if x['outcome']!='finished':errors.append('full_gp_required')
            elif x['remaining_fuel_kg']<5.:errors.append('reserve_below_5kg')
            if x['maximum_engine_temperature_c']>150.:errors.append('engine_above_150c')
            if c['effective_allocation'][3]>=2 and x['maximum_engine_temperature_c']>135.:errors.append('developed_cooling_above_135c')
            if errors:failures.append({'id':c['id'],'errors':errors})
        for group in sorted({m['group']for m in matrix if m['group']}):
            rivals=sorted([r for r in rows if r['group']==group and r['role']=='rival'],key=lambda r:r['time_s']if r['time_s']is not None else float('inf'))
            players=[r for r in rows if r['group']==group and r['role']=='player']
            groups.append({'group':group,'rival_order':[r['case_id'].split('/')[-1]for r in rivals],
                'best_rival_time_s':rivals[0]['time_s'],
                'player_positions':[{'recipe':r['case_id'].split('/')[-1],
                    'position':1+sum(a['time_s']<r['time_s']for a in rivals)if r['time_s']is not None and all(a['time_s']is not None for a in rivals)else None,
                    'time_s':r['time_s']}for r in players]})
    concentrated_wins=sum(any(p['recipe']=='concentrated'and p['position']==1 for p in g['player_positions'])for g in groups)
    if len(groups)!=4 or concentrated_wins==4:failures.append({'id':'balance','errors':['concentrated_wins_all_or_missing_groups']})
    passed=not failures and bridges==[True,True]and repeats==[True,True]
    return {'schema':'pitgun.early-cooling-validation-review/v1','status':'BOUNDED_VALIDATION_PASS'if passed else'REFINE',
        'attempts':sum(len(a['rows'])for a in archives.values()),'completed_gp':sum(r['data']['outcome']['ok']for a in archives.values()for r in a['rows']),
        'accepted_laps':sum(len(r['data']['laps'])for a in archives.values()for r in a['rows']),
        'exact_historical_bridges':bridges,'exact_repeats':repeats,'failures':failures,'groups':groups,'rows':rows,
        'runtime_admitted':False,'scope':'Fresh bounded native validation, field budgets8/12 and12/24; no all-budget, game or hybrid admission.'}


def main():
    p=argparse.ArgumentParser()
    for k in ['binary','cache','output']:p.add_argument('--'+k,type=Path,required=True)
    args=p.parse_args();path=HERE/'plan-v1.json';plan=legacy.load(path);plan['retained_files']=dict(plan['retained_files'])
    for f in list(HERE.glob('*.py'))+[path,HERE/'ACCEPTANCE.md']:plan['retained_files'][str(f.relative_to(ROOT))]=legacy.sha(f)
    args.cache.parent.mkdir(parents=True,exist_ok=True);archives={}
    with(args.cache.parent/'native-worker.lock').open('a')as lock:
        fcntl.flock(lock,fcntl.LOCK_EX|fcntl.LOCK_NB)
        for era in [1,2]:
            folder=args.cache/f'era{era}';matrix=design(plan,era);jm=e.journal_matrix(matrix);worker=v.Router(args.binary,folder/'native',plan,era)
            if worker.identity['binary_sha256']!=plan['binary_sha256']['legacy']:raise ValueError('wrong validation binary')
            pre=preflight(worker,plan,era,matrix);j=legacy.Journal(folder/'journal',worker.cache,worker.identity,jm)
            progress=legacy.advance_batch(worker,j,jm,folder/'progress.json',len(jm),1800.);worker.verify()
            if not progress['complete']:print(progress,flush=True);return
            out=folder/'results.json.gz'
            if not out.exists():j.export(out,{'schema':'pitgun.early-cooling-validation-era/v1','era':era,'plan':legacy.load(path),'provenance':worker.pin,'preflight':pre,'source_matrix_sha256':hashlib.sha256(legacy.encoded(jm)).hexdigest()})
            a=legacy.load(out)
            if a['journal_sha256']!=legacy.sha(j.path):raise ValueError('validation journal changed')
            archives[era]=a;print(f'era{era}: {len(matrix)} attempts complete',flush=True)
        result=review(archives,legacy.load(path))
        if not args.output.exists()or legacy.load(args.output)!=result:legacy.write(args.output,result)
        print({k:result[k]for k in ['status','attempts','completed_gp','exact_historical_bridges','exact_repeats','failures']},flush=True)


if __name__=='__main__':main()
