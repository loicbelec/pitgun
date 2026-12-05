#!/usr/bin/env python3
"""Serial early-engine radiator development on actual installed hardware."""
import argparse
from copy import deepcopy
import fcntl
import hashlib
import importlib.util
from pathlib import Path

HERE=Path(__file__).resolve().parent
ROOT=HERE.parents[1]
spec=importlib.util.spec_from_file_location('early_energy',ROOT/'experiments/energy_supply_screen_v1/run.py')
s=importlib.util.module_from_spec(spec);spec.loader.exec_module(s)
v,legacy=s.v,s.legacy


def source_rows(era):
    data=legacy.load(ROOT/f'experiments/energy_supply_screen_v1/results/era{era}-v1.json.gz')
    return {r['case']['id']:r for r in data['rows'] if r['case'].get('energy_supply_revision')}


def revisions(engine):
    return {'v8_1960':('classic_v8_initial','classic_initial_design'),
            'v8_1970':('classic_v8_developed','classic_developed_design')}[engine]


def design(plan,era):
    matrix=[]
    for row in source_rows(era).values():
        matrix.append({'case':deepcopy(row['case']),'fresh':False,'role':'historical'})
        c=deepcopy(row['case']);c['cooling_hardware_revision']=revisions('v8_1960'if era==1 else'v8_1970')[1]
        c['id']+='/radiator-design';matrix.append({'case':c,'fresh':False,'role':'matched'})
    for ctx in plan['contexts'][str(era)]:
        for label,points in [('low',[2,2,4,0]if era==1 else[6,7,10,1]),('moderate',[1,1,4,2]if era==1 else[5,5,10,4])]:
            c=deepcopy(matrix[1]['case']);energy,hardware=revisions('v8_1960'if era==1 else'v8_1970')
            c.update(id=f'early-cooling-v1/{era}/{ctx["circuit"]}/field/{label}',circuit=ctx['circuit'],
                seed=plan['seed'],kind='field',actor='balanced_reference',effective_allocation=points,
                effective_budget=sum(points),energy_supply_revision=energy,cooling_hardware_revision=hardware,
                strategy=v.strategy(ctx['laps'],'hmh_thirds'))
            matrix.append({'case':c,'fresh':False,'role':'field'})
        for stage in ['entry','exit']:
            c=v.case(plan,era,ctx,stage,'sm1','rolling-heat-065')
            f=v.fixture(era,stage);comp=f['technology'].get('components');engine=comp.get('engine_id','v8_1960') if comp else 'v8_1960'
            energy,hardware=revisions(engine)
            c.update(id=f'early-cooling-v1/{era}/{ctx["circuit"]}/career/{stage}',energy_supply_revision=energy,cooling_hardware_revision=hardware)
            matrix.append({'case':c,'fresh':False,'role':'career'})
    repeat=next(m for m in matrix if m['role']=='career'and m['case']['circuit']=='MONZA'and m['case']['fixture_id'].endswith('exit'))
    matrix.append(dict(deepcopy(repeat),fresh=True))
    if len(matrix)!=plan['era_gp_counts'][str(era)]:raise ValueError('early design size differs')
    return matrix


def journal_matrix(matrix):return [{k:m[k]for k in ['case','fresh']}for m in matrix]


def preflight(worker,plan,era,matrix):
    policy=legacy.load(ROOT/plan['cooling_policy']);old=source_rows(era);n=0
    for m in matrix:
        if m['fresh']:continue
        c=m['case'];d=worker.execute(c,resolve=True)['data'];r=d['receipt']
        if not d.get('resolved_only')or r['initial_state']['fuel_mass']!=100.:raise ValueError('early input invalid')
        if m['role']=='historical'and r!=old[c['id']]['data']['receipt']:raise ValueError('legacy receipt changed')
        if m['role']=='matched':
            reference=deepcopy(old[c['id'].removesuffix('/radiator-design')]['data']['receipt']);actual=deepcopy(r)
            for x in [reference,actual]:
                x.pop('physical_input_digest');x.pop('cooling_hardware_v1',None)
                heat=x['energy_supply_v1']['resolved_engine_heat']
                heat.pop('radiator_idle_conductance_w_per_k');heat.pop('radiator_speed_conductance_w_per_k_mps')
            if actual!=reference:raise ValueError('unregistered matched intervention')
        if m['role']!='historical':
            q=r['cooling_hardware_v1'];a=policy['radiators'][c['cooling_hardware_revision']];size=.75+2.5*c['effective_allocation'][3]/20
            if q['size']!=size or q['resolved_speed_conductance_w_per_k_mps']!=a['speed_conductance_w_per_k_mps']*size:raise ValueError('cooling design drift')
        n+=1
    return {'resolved_unique_cases':n,'only_declared_hardware_changed':True}


def review(archives,plan):
    bridges=[];repeats=[];failures=[];rows=[];matched=[]
    for era,a in archives.items():
        matrix=design(plan,era);jm=journal_matrix(matrix);old=source_rows(era);originals={}
        if not a['complete']or len(a['rows'])!=len(matrix)or a['source_matrix_sha256']!=hashlib.sha256(legacy.encoded(jm)).hexdigest()or a['provenance']['identity']['binary_sha256']!=plan['binary_sha256']['legacy']:raise ValueError('changed archive binding')
        for row,m in zip(a['rows'],matrix):
            c=m['case'];d=row['data']
            if row['case']!=c or d['case']!=c or row['binary_sha256']!=plan['binary_sha256']['legacy']or row['checks']!=v.checks(d,era):raise ValueError('changed native binding')
            if m['fresh']:repeats.append(d==originals[c['id']]);continue
            originals[c['id']]=d
            if m['role']=='historical':bridges.append(d==old[c['id']]['data']);continue
            r=s.summarize(row);r.update(era=era,role=m['role']);rows.append(r)
            errors=s.prefix_checks(d)
            if r['outcome']!='finished':errors.append('full_gp_required')
            elif r['remaining_fuel_kg']<5.:errors.append('reserve_below_5kg')
            if r['maximum_engine_temperature_c']>150.:errors.append('engine_above_150c')
            if c['effective_allocation'][3]>=2 and r['maximum_engine_temperature_c']>135.:errors.append('developed_cooling_above_135c')
            if errors:failures.append({'id':c['id'],'errors':errors})
            if m['role']=='matched':
                reference=old[c['id'].removesuffix('/radiator-design')]['data']
                matched.append({'era':era,'cooling':c['effective_allocation'][3],
                    'new_engine_max_c':r['maximum_engine_temperature_c'],
                    'old_engine_max_c':max(l['engine_max_c']for l in reference['laps']),
                    'min_power':r['minimum_power_fraction'],
                    'first5_time_s':sum(l['time_s']for l in d['laps'][:5]),
                    'full_time_s':r['time_s']})
    pair_checks=[]
    for era in [1,2]:
        pairs=sorted([m for m in matched if m['era']==era],key=lambda m:m['cooling']);lo,hi=pairs
        benefit=(lo['first5_time_s']-hi['first5_time_s'])/lo['first5_time_s']
        good=all(m['new_engine_max_c']<m['old_engine_max_c']for m in pairs)and hi['min_power']>lo['min_power']
        if era==1:good=good and benefit<=.05
        pair_checks.append({'era':era,'pass':good,'first5_cooling_time_benefit':benefit,'matched':pairs})
    passed=not failures and len(bridges)==4 and all(bridges)and repeats==[True,True]and all(p['pass']for p in pair_checks)
    return {'schema':'pitgun.early-cooling-review/v1','status':'DEVELOPMENT_PASS'if passed else'REFINE',
        'attempts':sum(len(a['rows'])for a in archives.values()),'completed_gp':sum(r['data']['outcome']['ok']for a in archives.values()for r in a['rows']),
        'accepted_laps':sum(len(r['data']['laps'])for a in archives.values()for r in a['rows']),
        'exact_historical_bridges':bridges,'exact_repeats':repeats,'failures':failures,'cooling_pair_checks':pair_checks,
        'rows':rows,'runtime_admitted':False,'scope':'Development screen; fresh reserved field/driver validation still required.'}


def main():
    p=argparse.ArgumentParser()
    for k in ['binary','cache','output']:p.add_argument('--'+k,type=Path,required=True)
    args=p.parse_args();path=HERE/'plan-v1.json';plan=legacy.load(path);plan['retained_files']=dict(plan['retained_files'])
    for f in list(HERE.glob('*.py'))+[path,HERE/'ACCEPTANCE.md']:plan['retained_files'][str(f.relative_to(ROOT))]=legacy.sha(f)
    args.cache.parent.mkdir(parents=True,exist_ok=True);archives={}
    with(args.cache.parent/'native-worker.lock').open('a')as lock:
        fcntl.flock(lock,fcntl.LOCK_EX|fcntl.LOCK_NB)
        for era in [1,2]:
            folder=args.cache/f'era{era}';matrix=design(plan,era);jm=journal_matrix(matrix);worker=v.Router(args.binary,folder/'native',plan,era)
            if worker.identity['binary_sha256']!=plan['binary_sha256']['legacy']:raise ValueError('wrong early radiator binary')
            pre=preflight(worker,plan,era,matrix);j=legacy.Journal(folder/'journal',worker.cache,worker.identity,jm)
            progress=legacy.advance_batch(worker,j,jm,folder/'progress.json',len(jm),1800.);worker.verify()
            if not progress['complete']:print(progress,flush=True);return
            output=folder/'results.json.gz'
            if not output.exists():j.export(output,{'schema':'pitgun.early-cooling-era/v1','era':era,'plan':legacy.load(path),'provenance':worker.pin,'preflight':pre,'source_matrix_sha256':hashlib.sha256(legacy.encoded(jm)).hexdigest()})
            a=legacy.load(output)
            if a['journal_sha256']!=legacy.sha(j.path):raise ValueError('changed early journal')
            archives[era]=a;print(f'era{era}: {len(matrix)} attempts complete',flush=True)
        result=review(archives,legacy.load(path))
        if not args.output.exists()or legacy.load(args.output)!=result:legacy.write(args.output,result)
        print({k:result[k]for k in ['status','attempts','completed_gp','exact_historical_bridges','exact_repeats','failures']},flush=True)


if __name__=='__main__':main()
