#!/usr/bin/env python3
"""Bounded chemical power availability with causal electrical substitution."""
import argparse
from copy import deepcopy
import fcntl
import hashlib
import importlib.util
import math
from pathlib import Path

HERE=Path(__file__).resolve().parent
ROOT=HERE.parents[1]
spec=importlib.util.spec_from_file_location('flow_hybrid',ROOT/'experiments/hybrid_energy_screen_v1/run.py')
h=importlib.util.module_from_spec(spec);spec.loader.exec_module(h)
s,v,legacy=h.s,h.v,h.legacy


def controls():
    a=legacy.load(ROOT/'experiments/hybrid_energy_screen_v1/results/era3-v1.json.gz')
    return {r['case']['id']:r for r in a['rows']if r['case'].get('hybrid_enabled')and r['case'].get('hybrid_hardware_revision')=='kinetic_300'}


def design(plan,era):
    if era<3:return [{'case':deepcopy(h.early_control(era)['case']),'fresh':False}]
    matrix=[]
    for row in controls().values():
        matrix.append({'case':deepcopy(row['case']),'fresh':False})
        for hardware in ['flow3000_held_store','flow3000_hybrid']:
            c=deepcopy(row['case']);c.update(id=c['id']+'/flow/'+hardware,hybrid_hardware_revision=hardware,hybrid_policy_revision='modern_flow_limit_v1')
            matrix.append({'case':c,'fresh':False})
    base=next(r['case']for r in controls().values()if r['case']['circuit']=='MONZA'and r['case']['energy_supply_revision']=='hybrid_ice_candidate')
    for ctx in plan['fresh_contexts']:
        c=deepcopy(base);c.update(id=f'flow-v1/fresh/{ctx["circuit"]}/nominal43',seed=plan['seed'],circuit=ctx['circuit'],
            strategy=v.strategy(ctx['laps'],'hmh_thirds'),hybrid_hardware_revision='flow3000_hybrid',hybrid_policy_revision='modern_flow_limit_v1')
        matrix.append({'case':c,'fresh':False})
    for circuit in ['MONZA','MONTREAL']:
        repeat=next(m for m in matrix if '/flow/'in m['case']['id']and m['case']['circuit']==circuit and m['case']['energy_supply_revision']=='hybrid_ice_candidate'and m['case']['hybrid_hardware_revision']=='flow3000_hybrid')
        matrix.append(dict(deepcopy(repeat),fresh=True))
    if len(matrix)!=26:raise ValueError('flow matrix changed')
    return matrix


def preflight(worker,plan,era,matrix):
    old=controls()if era==3 else{h.early_control(era)['case']['id']:h.early_control(era)};n=0
    for m in matrix:
        if m['fresh']:continue
        c=m['case'];d=worker.execute(c,resolve=True)['data']
        if not d.get('resolved_only'):raise ValueError('flow input invalid')
        r=d['receipt']
        if c['id']in old:
            if r!=old[c['id']]['data']['receipt']:raise ValueError('historical flow-control receipt changed')
        else:
            q=r['hybrid_hardware_v1'];p=q['energy']['parameters'];e=r['energy_supply_v1'];fuel=e['fuel_consumption'];lhv=e['lower_heating_value_j_per_kg']
            eta=3_600_000/(fuel['brake_specific_fuel_consumption_kg_per_kwh']*lhv)
            expected=(3e9/3600-fuel['idle_fuel_flow_kg_per_s']*lhv)*eta
            if abs(p['maximum_ice_shaft_power_w']-expected)>1e-8 or q['fuel_energy_flow_limit_w']!=3e9/3600:raise ValueError('flow cap not coupled to actual fuel law')
            if q['resolved_empty_mass_kg']!=850. or q['additional_vehicle_mass_kg']!=50. or r['initial_state']['fuel_mass']!=100.:raise ValueError('flow mass drift')
            if '/flow/'in c['id']:
                reference=old[c['id'].split('/flow/')[0]]['data']['receipt']
                for key in reference:
                    if key not in ['physical_input_digest','hybrid_hardware_v1']and r[key]!=reference[key]:raise ValueError('unregistered flow intervention:'+key)
                before=reference['hybrid_hardware_v1']['energy'];after=deepcopy(q['energy']);after['parameters'].pop('maximum_ice_shaft_power_w')
                if c['hybrid_hardware_revision']=='flow3000_held_store':after['parameters']['reserve_energy_j']=.2e6;after['parameters']['recoverable_brake_fraction']=.6
                if after!=before:raise ValueError('battery/initial/controller changed beyond declared comparison')
        n+=1
    return {'unique_resolutions':n,'resolved_chemical_idle_shaft_identity':True,'same_electrical_hardware_and_mass':True}


def block_errors(block,limit,duration):
    if not all(isinstance(x,(float,int))and math.isfinite(x)for x in block.values()):return ['nonfinite_flow']
    errors=[]
    if block['limit_w']!=limit:errors.append('unbound_flow_limit')
    if not 0.<=block['maximum_delivered_power_w']<=limit+1e-6:errors.append('ice_above_flow_limit')
    if not 0.<=block['time_at_limit_s']<=duration+1e-7:errors.append('flow_time_accounting')
    return errors


def flow_errors(d):
    projected=deepcopy(d);q=d['receipt']['hybrid_hardware_v1'];p=q['energy']['parameters'];errors=[]
    for source,lap in zip(d['laps'],projected['laps']):
        L=lap['mechanical_work_v1']['hybrid_energy_v1']['ledger'];block=L.pop('ice_power_limit_v1',None)
        if not block:errors.append('missing_flow_ledger');continue
        errors+=block_errors(block,p['maximum_ice_shaft_power_w'],source['time_s'])
        if d['case']['hybrid_hardware_revision']=='flow3000_held_store':
            if L['deployed_shaft_j']!=0. or L['recovered_braking_wheel_j']!=0. or lap['mechanical_work_v1']['hybrid_energy_v1']['final_state']['stored_energy_j']!=2e6:errors.append('held_store_generated_assist')
    return errors+h.hybrid_errors(projected)


def summarize(row):
    x=h.summarize(row);d=row['data'];x['fresh_context']=x['case_id'].startswith('flow-v1/fresh/')
    if d['laps']:
        blocks=[l['mechanical_work_v1']['hybrid_energy_v1']['ledger']['ice_power_limit_v1']for l in d['laps']]
        e=d['receipt']['energy_supply_v1'];fuel=e['fuel_consumption'];lhv=e['lower_heating_value_j_per_kg'];eta=3_600_000/(fuel['brake_specific_fuel_consumption_kg_per_kwh']*lhv)
        peak=max(b['maximum_delivered_power_w']for b in blocks)
        x.update(maximum_ice_shaft_power_w=peak,maximum_chemical_flow_w=peak/eta+fuel['idle_fuel_flow_kg_per_s']*lhv,time_at_flow_ceiling_s=sum(b['time_at_limit_s']for b in blocks))
    return x


def review(archives,plan):
    bridges=[];repeats=[];failures=[];rows=[]
    for era,a in archives.items():
        matrix=design(plan,era);binary=plan['binary_sha256']['3'if era==3 else'legacy'];originals={};old=controls()if era==3 else{h.early_control(era)['case']['id']:h.early_control(era)}
        if not a['complete']or len(a['rows'])!=len(matrix)or a['source_matrix_sha256']!=hashlib.sha256(legacy.encoded(matrix)).hexdigest()or a['provenance']['identity']['binary_sha256']!=binary:raise ValueError('changed flow archive')
        for row,m in zip(a['rows'],matrix):
            c=m['case'];d=row['data']
            if row['case']!=c or d['case']!=c or row['binary_sha256']!=binary or row['checks']!=v.checks(d,era):raise ValueError('flow row binding changed')
            if m['fresh']:repeats.append(d==originals[c['id']]);continue
            originals[c['id']]=d
            if c['id']in old:bridges.append(d==old[c['id']]['data']);continue
            x=summarize(row);rows.append(x);errors=flow_errors(d)
            if x['outcome']=='other_failure':errors.append('unexpected_failure')
            if errors:failures.append({'id':c['id'],'errors':errors})
    chain=not failures and len(bridges)==6 and all(bridges)and repeats==[True,True]
    powered=[r for r in rows if r['hardware']=='flow3000_hybrid']
    gate=len(powered)==16 and all(r['outcome']=='finished'and r['remaining_fuel_kg']>=5. for r in powered)
    return {'schema':'pitgun.modern-flow-limit-review/v1','status':'FLOW_CHAIN_PASS_100KG_BOUNDED_PASS'if chain and gate else'FLOW_CHAIN_PASS_100KG_REFINE'if chain else'REFINE',
        'attempts':sum(len(a['rows'])for a in archives.values()),'completed_gp':sum(r['data']['outcome']['ok']for a in archives.values()for r in a['rows']),
        'accepted_laps':sum(len(r['data']['laps'])for a in archives.values()for r in a['rows']),
        'exact_historical_bridges':bridges,'exact_repeats':repeats,'failures':failures,'flow_chain_pass':chain,'modern100kg_bounded_gate':gate,
        'rows':rows,'runtime_admitted':False,'scope':'Constant chemical envelope and mechanical surrogates; not full FIA/modern vehicle/tire/field qualification.'}


def main():
    p=argparse.ArgumentParser()
    for key in ['legacy-binary','era3-binary','cache','output']:p.add_argument('--'+key,type=Path,required=True)
    args=p.parse_args();path=HERE/'plan-v1.json';plan=legacy.load(path);plan['retained_files']=dict(plan['retained_files'])
    for f in list(HERE.glob('*.py'))+[path,HERE/'ACCEPTANCE.md']:plan['retained_files'][str(f.relative_to(ROOT))]=legacy.sha(f)
    args.cache.parent.mkdir(parents=True,exist_ok=True);archives={}
    with(args.cache.parent/'native-worker.lock').open('a')as lock:
        fcntl.flock(lock,fcntl.LOCK_EX|fcntl.LOCK_NB)
        for era in [1,2,3]:
            folder=args.cache/f'era{era}';matrix=design(plan,era);binary=args.era3_binary if era==3 else args.legacy_binary
            worker=v.Router(binary,folder/'native',plan,era)
            if worker.identity['binary_sha256']!=plan['binary_sha256']['3'if era==3 else'legacy']:raise ValueError('wrong flow binary')
            pre=preflight(worker,plan,era,matrix);cls=legacy.EraJournal if era==3 else legacy.Journal;j=cls(folder/'journal',worker.cache,worker.identity,matrix)
            progress=legacy.advance_batch(worker,j,matrix,folder/'progress.json',len(matrix),1800.);worker.verify()
            if not progress['complete']:print(progress,flush=True);return
            out=folder/'results.json.gz'
            if not out.exists():j.export(out,{'schema':'pitgun.modern-flow-limit-era/v1','era':era,'plan':legacy.load(path),'provenance':worker.pin,'preflight':pre,'source_matrix_sha256':hashlib.sha256(legacy.encoded(matrix)).hexdigest()})
            a=legacy.load(out)
            if a['journal_sha256']!=legacy.sha(j.path):raise ValueError('flow journal changed')
            archives[era]=a;print(f'era{era}: {len(matrix)} attempts complete',flush=True)
        result=review(archives,legacy.load(path))
        if not args.output.exists()or legacy.load(args.output)!=result:legacy.write(args.output,result)
        print({k:result[k]for k in ['status','attempts','completed_gp','flow_chain_pass','modern100kg_bounded_gate','failures']},flush=True)


if __name__=='__main__':main()
