#!/usr/bin/env python3
"""Bounded player search; unchanged I/II physics and fixed-nine personalities."""
import argparse
from copy import deepcopy
import fcntl
from functools import cache
import hashlib
import importlib.util
from pathlib import Path

HERE=Path(__file__).resolve().parent
ROOT=HERE.parents[1]
spec=importlib.util.spec_from_file_location('early_envelope_source',ROOT/'experiments/early_budget_envelope_v1/run.py')
e=importlib.util.module_from_spec(spec);spec.loader.exec_module(e)
legacy=e.legacy
RECIPES=['baseline','gear_020','gear_050','chassis_plus','engine_plus','cooling_plus','aero_plus','cooling_minus','sm40','sm60','mh50','hm50']


@cache
def prior(era):
    return legacy.load(ROOT/f'experiments/early_budget_envelope_v1/results/era{era}-v1.json.gz')


def baseline(circuit,budget):
    return deepcopy(next(r['case'] for r in prior(1)['rows'] if r['case']['id']==f'early-envelope-v1/1/{circuit}/{budget}/player/franz_preparation'))


def vary(base,recipe):
    c=deepcopy(base)
    if recipe=='baseline':return c
    c['id']=f'early-playable-v1/{c["circuit"]}/{c["effective_budget"]}/{recipe}'
    if recipe.startswith('gear_'):c['gear']={'gear_020':.2,'gear_050':.5}[recipe]
    moves={'chassis_plus':(2,1),'engine_plus':(1,2),'cooling_plus':(1,3),'aero_plus':(2,0),'cooling_minus':(3,2)}
    if recipe in moves:
        donor,receiver=moves[recipe];c['effective_allocation'][donor]-=1;c['effective_allocation'][receiver]+=1
    if recipe in ['sm40','sm60','mh50','hm50']:
        n=sum(s['laps'] for s in c['strategy']['stints']);fraction={'sm40':.4,'sm60':.6}.get(recipe,.5)
        pit=int(n*fraction);ids={'sm40':['soft','medium'],'sm60':['soft','medium'],'mh50':['medium','hard'],'hm50':['hard','medium']}[recipe]
        c['strategy']={'stints':[{'tire_id':t,'laps':b-a} for t,a,b in zip(ids,[0,pit],[pit,n])],'pit_laps':[pit]}
    return c


def matrix():
    return [{'case':vary(baseline(c,b),recipe),'fresh':False} for c in ['MONZA','SILVERSTONE'] for b in [8,12] for recipe in RECIPES]


def review(a,plan):
    m=matrix();expected=hashlib.sha256(legacy.encoded(m)).hexdigest()
    if not a['complete'] or a['source_matrix_sha256']!=expected or len(a['rows'])!=48:raise ValueError('incomplete/changed search')
    groups=[];failures=[];bridges=[]
    for circuit in ['MONZA','SILVERSTONE']:
        for budget in [8,12]:
            candidates=[]
            rivals=[r for r in prior(1)['rows'] if r['case']['circuit']==circuit and r['case']['effective_budget']==budget and r['case']['actor']!='balanced_reference' and not r['case']['id'].startswith('early-cooling')]
            rivals=list({r['case']['actor']:r for r in rivals}.values())
            if len(rivals)!=9:raise ValueError('missing reference nine')
            for row,item in zip(a['rows'],m):
                c=item['case'];d=row['data']
                if row['case']!=c or d['case']!=c or row['binary_sha256']!=plan['binary_sha256']['legacy'] or row['checks']!=legacy.BASE.checks(d):raise ValueError('native binding drift')
                if c['circuit']!=circuit or c['effective_budget']!=budget:continue
                errors=e.s.prefix_checks(d)+row['checks']
                if not d['outcome']['ok']:errors.append('complete_gp_required')
                if d['laps'] and d['laps'][-1]['fuel_after_lap_kg']<5:errors.append('reserve_below_5kg')
                if errors:failures.append({'id':c['id'],'errors':errors})
                recipe='baseline' if c['id'].startswith('early-envelope') else c['id'].split('/')[-1]
                if recipe=='baseline':
                    old=next(r for r in prior(1)['rows'] if r['case']==c)
                    bridges.append(d==old['data'])
                t=d['outcome'].get('time_s');best=min(r['data']['outcome']['time_s'] for r in rivals)
                candidates.append({'recipe':recipe,'case':c,'time_s':t,'gap_best_rival_s':t-best if t is not None else None,
                                   'rank':1+sum(r['data']['outcome']['time_s']<t for r in rivals) if t is not None else None})
            good=[x for x in candidates if x['time_s'] is not None]
            groups.append({'circuit':circuit,'budget':budget,'best':min(good,key=lambda x:x['time_s']) if good else None,'candidates':candidates})
    winner=any(g['best'] and g['best']['rank']==1 for g in groups)
    return {'schema':'pitgun.early-playable-search-review/v1','status':'PLAYER_WIN_FOUND' if winner and not failures and all(bridges) else 'REFINE',
            'attempts':48,'completed_gp':sum(r['data']['outcome']['ok'] for r in a['rows']),'failures':failures,'exact_historical_bridges':bridges,
            'groups':groups,'runtime_admitted':False,'next':'Freeze selected player preparations, then reserved-seed full fields; if no win, use at most18 preparation interventions, never driver-trait/physics changes.'}


def main():
    p=argparse.ArgumentParser()
    for name in ['binary','cache','output']:p.add_argument('--'+name,type=Path,required=True)
    args=p.parse_args();plan=legacy.load(HERE/'plan-v1.json');plan['retained_files']=dict(plan['retained_files'])
    for f in list(HERE.glob('*.py'))+[HERE/'plan-v1.json',HERE/'candidate-v1.json',HERE/'ACCEPTANCE.md']:
        plan['retained_files'][str(f.relative_to(ROOT))]=legacy.sha(f)
    args.cache.mkdir(parents=True,exist_ok=True)
    with (args.cache.parent/'native-worker.lock').open('a') as lock:
        fcntl.flock(lock,fcntl.LOCK_EX|fcntl.LOCK_NB)
        worker=e.Worker(args.binary,args.cache/'native',plan);m=matrix()
        if worker.identity['binary_sha256']!=plan['binary_sha256']['legacy']:raise ValueError('wrong native executable')
        for item in m:
            d=worker.execute(item['case'],resolve=True)['data']
            if not d.get('resolved_only') or d['receipt']['initial_state']['fuel_mass']!=100:raise ValueError('search resolution failed')
        j=legacy.Journal(args.cache/'journal',worker.cache,worker.identity,m)
        progress=legacy.advance_batch(worker,j,m,args.cache/'progress.json',48,7200.)
        worker.verify()
        if not progress['complete']:print(progress,flush=True);return
        output=args.cache/'results.json.gz'
        if not output.exists():j.export(output,{'schema':'pitgun.early-playable-search-results/v1','plan':legacy.load(HERE/'plan-v1.json'),
                                              'source_matrix_sha256':hashlib.sha256(legacy.encoded(m)).hexdigest(),'provenance':worker.pin})
        a=legacy.load(output)
        if a['journal_sha256']!=legacy.sha(j.path):raise ValueError('journal changed')
        result=review(a,legacy.load(HERE/'plan-v1.json'));legacy.write(args.output,result)
        print({k:result[k] for k in ['status','attempts','completed_gp','failures','exact_historical_bridges']},flush=True)


if __name__=='__main__':main()
