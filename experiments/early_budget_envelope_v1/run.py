#!/usr/bin/env python3
"""Frozen I/II budget-envelope audit, one CPU-throttled native child at a time."""
import argparse
from copy import deepcopy
import fcntl
from functools import cache
import hashlib
import importlib.util
import json
from pathlib import Path
import signal
import sys
import time

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
spec = importlib.util.spec_from_file_location('early_reserved', ROOT/'experiments/early_cooling_validation_v1/run.py')
e = importlib.util.module_from_spec(spec); spec.loader.exec_module(e)
legacy, v, s = e.legacy, e.v, e.s
spec = importlib.util.spec_from_file_location('native_limiter', HERE/'throttle.py')
throttle = importlib.util.module_from_spec(spec); spec.loader.exec_module(throttle)


@cache
def controls(era):
    a = legacy.load(ROOT/f'experiments/early_cooling_validation_v1/results/era{era}-v1.json.gz')
    return next(r for r in a['rows'] if '/career/exit' in r['case']['id'] and r['case']['circuit']=='MONZA')


@cache
def resource(path):
    return legacy.load(ROOT/path)


def group_cases(plan, era, ctx, cap):
    profile = resource(plan['career_profile'])
    props = [p for p in ctx['cases'] if p['budget']==cap]
    if len(props)!=9: raise ValueError('nine runtime table preparations required')
    group = f'{era}/{ctx["circuit"]}/{cap}'
    base = deepcopy(controls(era)['case'])
    energy, hardware = e.e.revisions('v8_1960' if era==1 else 'v8_1970')
    base.update(kind='field_envelope_v1', fixture_id=f'craft_engineering:era{era}-exit',
                circuit=ctx['circuit'], seed=plan['seed'], effective_budget=cap,
                energy_supply_revision=energy, cooling_hardware_revision=hardware,
                initial_fuel_kg=plan['initial_fuel_kg'][str(era)])
    result = []
    for p in props:
        c = deepcopy(base)
        c.update(id=f'early-envelope-v1/{group}/{p["actor"]}', actor=p['actor'],
                 effective_allocation=p['allocation'], gear=p['gear'], downforce=p['downforce'],
                 strategy=p['strategy'], mode=profile['roster'][p['actor']]['mode'])
        result.append({'case':c,'fresh':False,'role':'rival','group':group})
    franz = next(p for p in props if p['actor']=='franz_hermann')
    floor = [0,0,0,0] if era==1 else [2,1,4,1]
    recipes = [
        ('concentrated', legacy.BASE.scale([0,1,1,0],cap,floor),franz['gear'],franz['downforce'],franz['strategy']),
        ('balanced',legacy.BASE.scale([1,1,1,1],cap,floor),.5,.5,franz['strategy']),
        ('balanced_two_stop',legacy.BASE.scale([1,1,1,1],cap,floor),.5,.5,
         v.strategy(sum(x['laps'] for x in franz['strategy']['stints']),'hmh_thirds')),
        ('cooling_aware',legacy.BASE.scale([1,2,3,2],cap,floor),franz['gear'],franz['downforce'],franz['strategy']),
        ('franz_preparation',franz['allocation'],franz['gear'],franz['downforce'],franz['strategy'])]
    for label, points, gear, df, strategy in recipes:
        c = deepcopy(base)
        c.update(id=f'early-envelope-v1/{group}/player/{label}',actor='balanced_reference',mode='balanced',
                 effective_allocation=points,gear=gear,downforce=df,strategy=strategy)
        result.append({'case':c,'fresh':False,'role':'player','group':group})
    return result


def design(plan, era):
    profile = legacy.load(ROOT/plan['career_profile'])
    result = [{'case':deepcopy(controls(era)['case']),'fresh':False,'role':'historical','group':None}]
    for ctx in profile['contexts']:
        if ctx['era']==era:
            for cap in plan['full_gp_budgets'][str(era)]: result.extend(group_cases(plan,era,ctx,cap))
    repeat = next(m for m in result if m['role']=='rival' and m['case']['actor']=='franz_hermann')
    result.append(dict(deepcopy(repeat),fresh=True))
    if len(result)!=plan['era_gp_counts'][str(era)]: raise ValueError('matrix size changed')
    return result


def structural_preflight(plan, era):
    p=resource(plan['career_profile']); env=resource(plan['budget_envelope'])['coverage'][str(era)]
    count=0
    for ctx in p['contexts']:
        if ctx['era']!=era:continue
        for budget in range(env['minimum'],env['maximum']+1):
            rows=group_cases(plan,era,ctx,budget)
            for m in rows:
                c=m['case']; a=c['effective_allocation']; f=legacy.BASE.floors(era)
                if sum(a)!=budget or any(not lo<=n<=20 for n,lo in zip(a,f)):raise ValueError('illegal table projection')
                st=c['strategy']; n=sum(x['laps'] for x in st['stints'])
                if not 1<=len(st['pit_laps'])<=2 or len(st['stints'])!=len(st['pit_laps'])+1:raise ValueError('illegal stops')
                if len(set(x['tire_id'] for x in st['stints']))<2:raise ValueError('mixed compounds required')
                if st['pit_laps']!=[sum(x['laps'] for x in st['stints'][:i]) for i in range(1,len(st['stints']))]:raise ValueError('stint/pit mismatch')
                if n<=0 or any(x['laps']<=0 for x in st['stints']):raise ValueError('bad stint')
                count+=1
    return {'structural_preparations':count,'every_integer_cap_checked':True,
            'scope':'Runtime field table and common field floors, not every co-owned HQ combination or optimum search.'}


class Worker(legacy.BASE.Campaign):
    def __init__(self,binary,folder,plan):
        super().__init__(binary,folder,dict(plan,policy=plan['policies']['rolling-heat-065']))
        self.native_calls=0
    def execute(self,c,fresh=False,resolve=False):
        self.verify(); path=self.cache/legacy.key(c,fresh,resolve)
        if path.exists():
            r=legacy.load(path)
            if r['case']!=c or r['data']['case']!=c or r['binary_sha256']!=self.identity['binary_sha256']:raise ValueError('cache binding changed')
            if not resolve and r['checks']!=legacy.BASE.checks(r['data']):raise ValueError('native checks changed')
            return r
        request=self.cache/'current-case.json';legacy.write(request,c)
        run=throttle.limited_run([self.binary,ROOT/self.plan['policy'],request]+(['--resolve-only'] if resolve else []))
        self.native_calls+=1;self.verify()
        if 'setpriority: Operation not permitted' in run['stderr'] or (run['observed_nice'] is not None and run['observed_nice']<15):
            raise RuntimeError('background priority was not applied')
        if run['observed_core_fraction']>.30:
            raise RuntimeError('child exceeded low-load qualification; inspect before continuing')
        if run['returncode']:raise RuntimeError('native process failed: '+run['stderr'])
        d=json.loads(run['stdout'])
        if d['case']!=c:raise ValueError('native echo changed')
        if 'receipt' not in d:raise ValueError('resolution failure: '+str(d['outcome']))
        row={'case':c,'data':d,'wall_s':run['wall_s'],'checks':[] if resolve and d.get('resolved_only') else legacy.BASE.checks(d),
             'binary_sha256':self.identity['binary_sha256'],'returncode':run['returncode'],'stderr':run['stderr'],
             'cpu_limiter':{k:v for k,v in run.items() if k not in ['stdout','stderr','returncode']}}
        legacy.write(path,row);return row


def preflight(worker,plan,era,matrix,folder):
    target=folder/'preflight.json'
    if target.exists():
        meta=legacy.load(target)
        if meta['resolution_archive_sha256']!=legacy.sha(folder/'resolutions.json.gz'):raise ValueError('resolution evidence changed')
        return meta
    meta=structural_preflight(plan,era);count=0;resolved=[]
    # Native checks at every integer cap, one representative per circuit/cap.
    profile=legacy.load(ROOT/plan['career_profile']);env=legacy.load(ROOT/plan['budget_envelope'])['coverage'][str(era)]
    cases=[m['case'] for m in matrix if not m['fresh']]
    for ctx in profile['contexts']:
        if ctx['era']==era:
            for cap in range(env['minimum'],env['maximum']+1): cases.append(group_cases(plan,era,ctx,cap)[0]['case'])
    unique={hashlib.sha256(legacy.encoded(c)).hexdigest():c for c in cases}
    for c in unique.values():
        if (folder.parent/'STOP').exists():raise InterruptedError('STOP requested during preflight')
        row=worker.execute(c,resolve=True);d=row['data'];r=d['receipt']
        resolved.append(row)
        if not d.get('resolved_only'):raise ValueError('native resolve failed')
        if c['kind']!='career' and r['initial_state']['fuel_mass']!=plan['initial_fuel_kg'][str(era)]:raise ValueError('unequal initial mass')
        if r['budget']!=c['effective_budget'] or r['points']!=c['effective_allocation']:raise ValueError('budget drift')
        count+=1
        if count%25==0:
            progress={'phase':'resolving','era':era,'completed_resolutions':count,'expected_resolutions':len(unique)}
            legacy.write(folder.parent/'progress.json',progress);print(json.dumps(progress),flush=True)
    meta['native_resolutions']=count
    archive=folder/'resolutions.json.gz'
    legacy.write(archive,{'schema':'pitgun.early-envelope-resolutions/v1','rows':resolved,'binary_sha256':worker.identity['binary_sha256']})
    meta['resolution_archive_sha256']=legacy.sha(archive)
    legacy.write(target,meta);return meta


def review(archives,plan):
    failures=[];rows=[];bridges=[];repeats=[];groups=[];cpu=[]
    for era,a in archives.items():
        matrix=design(plan,era);jm=e.e.journal_matrix(matrix);originals={}
        if not a['complete'] or len(a['rows'])!=len(matrix) or a['source_matrix_sha256']!=hashlib.sha256(legacy.encoded(jm)).hexdigest():raise ValueError('archive matrix drift')
        if a['provenance']['identity']['binary_sha256']!=plan['binary_sha256']['legacy']:raise ValueError('archive binary drift')
        for row,m in zip(a['rows'],matrix):
            c=m['case'];d=row['data']
            if row['case']!=c or d['case']!=c or row['binary_sha256']!=plan['binary_sha256']['legacy'] or row['checks']!=legacy.BASE.checks(d):raise ValueError('native binding drift')
            cpu.append(row['cpu_limiter'])
            if m['fresh']:repeats.append(d==originals[c['id']]);continue
            originals[c['id']]=d
            if m['role']=='historical':bridges.append(d==controls(era)['data']);continue
            r=s.summarize(row);r.update(era=era,role=m['role'],group=m['group']);rows.append(r)
            errors=s.prefix_checks(d)+[x for x in row['checks'] if x not in ['fuel_scope','physical_or_resolution_failure']]
            if r['initial_fuel_kg']!=plan['initial_fuel_kg'][str(era)]:errors.append('initial_mass_scope')
            if r['outcome']!='finished':errors.append('full_gp_required')
            elif r['remaining_fuel_kg']<5:errors.append('reserve_below_5kg')
            if r['maximum_engine_temperature_c']>150:errors.append('engine_above_150c')
            if c['effective_allocation'][3]>=2 and r['maximum_engine_temperature_c']>135:errors.append('developed_cooling_above_135c')
            if errors:failures.append({'id':c['id'],'errors':errors})
        for group in sorted({m['group'] for m in matrix if m['group']}):
            rivals=sorted([r for r in rows if r['group']==group and r['role']=='rival'],key=lambda r:r['time_s'] if r['time_s'] is not None else float('inf'))
            players=[r for r in rows if r['group']==group and r['role']=='player']
            groups.append({'group':group,'rival_order':[r['case_id'].split('/')[-1] for r in rivals],
              'players':[{'recipe':r['case_id'].split('/')[-1],'position':1+sum(a['time_s']<r['time_s'] for a in rivals) if r['time_s'] is not None and all(a['time_s'] is not None for a in rivals) else None,
                          'gap_best_rival_s':r['time_s']-rivals[0]['time_s'] if r['time_s'] is not None and rivals[0]['time_s'] is not None else None} for r in players]})
    numerical=[f for f in failures if any(x not in ['reserve_below_5kg','engine_above_150c','developed_cooling_above_135c','full_gp_required'] for x in f['errors'])]
    for era in [1,2]:
        g=[g for g in groups if g['group'].startswith(str(era)+'/')]
        if g and all(any(p['recipe']=='concentrated' and p['position']==1 for p in x['players']) for x in g):failures.append({'id':f'era{era}/balance','errors':['concentrated_wins_all_groups']})
    return {'schema':'pitgun.early-budget-envelope-review/v1','status':'BOUNDED_ENVELOPE_PASS' if not failures and bridges==[True,True] and repeats==[True,True] else 'REFINE',
            'attempts':sum(len(a['rows']) for a in archives.values()),'completed_gp':sum(r['data']['outcome']['ok'] for a in archives.values() for r in a['rows']),
            'accepted_laps':sum(len(r['data']['laps']) for a in archives.values() for r in a['rows']),
            'exact_historical_bridges':bridges,'exact_repeats':repeats,'failures':failures,'numerical_failures':numerical,
            'groups':groups,'rows':rows,'cpu':{'child_cpu_s':sum(c['child_cpu_s'] for c in cpu),'limited_wall_s':sum(c['wall_s'] for c in cpu),
                                           'observed_core_fraction':sum(c['child_cpu_s'] for c in cpu)/sum(c['wall_s'] for c in cpu)},
            'runtime_admitted':False,'scope':'Four full-GP budget levels per era, all qualified contexts. Integer-cap resolution is not every legal setup or actual HQ ownership qualification.'}


def main():
    parser=argparse.ArgumentParser()
    for k in ['binary','cache','output']:parser.add_argument('--'+k,type=Path,required=True)
    parser.add_argument('--max-new-gp',type=int,default=564)
    parser.add_argument('--max-wall-seconds',type=float,default=43200.)
    args=parser.parse_args();plan=legacy.load(HERE/'plan-v1.json');plan['retained_files']=dict(plan['retained_files'])
    for p in list(HERE.glob('*.py'))+[HERE/'plan-v1.json',HERE/'ACCEPTANCE.md']:plan['retained_files'][str(p.relative_to(ROOT))]=legacy.sha(p)
    args.cache.mkdir(parents=True,exist_ok=True);archives={};began=time.monotonic();new=0
    signal.signal(signal.SIGTERM,lambda *_: (_ for _ in ()).throw(KeyboardInterrupt()))
    with (args.cache.parent/'native-worker.lock').open('a') as lock:
        fcntl.flock(lock,fcntl.LOCK_EX|fcntl.LOCK_NB)
        for era in [1,2]:
            folder=args.cache/f'era{era}';matrix=design(plan,era);jm=e.e.journal_matrix(matrix)
            worker=Worker(args.binary,folder/'native',plan)
            if worker.identity['binary_sha256']!=plan['binary_sha256']['legacy']:raise ValueError('wrong frozen binary')
            meta=preflight(worker,plan,era,matrix,folder)
            j=legacy.Journal(folder/'journal',worker.cache,worker.identity,jm)
            for i,m in enumerate(matrix):
                if i<len(j.records):continue
                if (args.cache/'STOP').exists() or new>=args.max_new_gp or time.monotonic()-began>=args.max_wall_seconds:
                    print('Paused at a GP boundary; rerun identical command to resume.',flush=True);return
                cached=(worker.cache/legacy.key(m['case'],m['fresh'])).exists()
                row=worker.execute(m['case'],fresh=m['fresh']);j.append(i,row)
                if not cached:new+=1
                progress={'era':era,'completed':i+1,'expected':len(matrix),'new_gp_this_run':new,'last_case':m['case']['id'],
                          'last_core_fraction':row['cpu_limiter']['observed_core_fraction'],'complete':False}
                legacy.write(args.cache/'progress.json',progress)
                print(json.dumps(progress),flush=True)
            worker.verify();out=folder/'results.json.gz'
            if not out.exists():j.export(out,{'schema':'pitgun.early-envelope-era/v1','era':era,'plan':legacy.load(HERE/'plan-v1.json'),
                                             'provenance':worker.pin,'preflight':meta,'source_matrix_sha256':hashlib.sha256(legacy.encoded(jm)).hexdigest()})
            a=legacy.load(out)
            if a['journal_sha256']!=legacy.sha(j.path):raise ValueError('journal changed')
            archives[era]=a
        result=review(archives,legacy.load(HERE/'plan-v1.json'))
        if not args.output.exists() or legacy.load(args.output)!=result:legacy.write(args.output,result)
        legacy.write(args.cache/'progress.json',{'complete':True,'attempts':result['attempts'],'status':result['status'],'new_gp_this_run':new})
        print(json.dumps({k:result[k] for k in ['status','attempts','completed_gp','cpu']}),flush=True)


if __name__=='__main__':main()
