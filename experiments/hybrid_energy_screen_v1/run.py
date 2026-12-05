#!/usr/bin/env python3
"""Conservative causal native hybrid screen; preserve shortfalls and old identity."""
import argparse
from copy import deepcopy
import fcntl
import hashlib
import importlib.util
import math
from pathlib import Path

HERE=Path(__file__).resolve().parent
ROOT=HERE.parents[1]
spec=importlib.util.spec_from_file_location('hybrid_work',ROOT/'experiments/mechanical_work_audit_v1/run.py')
w=importlib.util.module_from_spec(spec);spec.loader.exec_module(w)
s,v,legacy=w.s,w.v,w.legacy


def early_control(era):
    a=legacy.load(ROOT/f'experiments/early_cooling_validation_v1/results/era{era}-v1.json.gz')
    circuit='MONZA'if era==1 else'MONTREAL'
    return next(r for r in a['rows']if r['case']['id']==f'early-validation-v1/{era}/{circuit}/career/exit')


def design(plan,era):
    if era<3:return [{'case':deepcopy(early_control(era)['case']),'fresh':False}]
    matrix=[]
    for row in w.sources().values():
        matrix.append({'case':deepcopy(row['case']),'fresh':False})
        for hardware,enabled in [('kinetic_300',False),('kinetic_120',True),('kinetic_300',True)]:
            c=deepcopy(row['case']);c.update(id=c['id']+f'/hybrid/{hardware}/{"on"if enabled else"off"}',
                hybrid_hardware_revision=hardware,hybrid_enabled=enabled,observe_mechanical_work_v1=True)
            if not enabled:c.pop('hybrid_enabled')
            matrix.append({'case':c,'fresh':False})
    for circuit in ['MONZA','MONTREAL']:
        repeat=next(m for m in matrix if m['case']['circuit']==circuit and m['case'].get('hybrid_enabled')and m['case']['hybrid_hardware_revision']=='kinetic_300'and m['case']['energy_supply_revision']=='hybrid_ice_candidate')
        matrix.append(dict(deepcopy(repeat),fresh=True))
    if len(matrix)!=18:raise ValueError('hybrid matrix changed')
    return matrix


def preflight(worker,plan,era,matrix):
    old=w.sources()if era==3 else{early_control(era)['case']['id']:early_control(era)['data']}
    n=0
    for m in matrix:
        if m['fresh']:continue
        c=m['case'];d=worker.execute(c,resolve=True)['data']
        if not d.get('resolved_only'):raise ValueError('hybrid resolution failed')
        r=d['receipt']
        if not c.get('hybrid_hardware_revision'):
            reference=old[c['id']]['data']['receipt']if era==3 else old[c['id']]['receipt']
            if r!=reference:raise ValueError('historical physical receipt changed')
        else:
            base_id=c['id'].split('/hybrid/')[0];reference=old[base_id]['data']['receipt'];h=r['hybrid_hardware_v1']
            for key in reference:
                if key!='physical_input_digest'and r[key]!=reference[key]:raise ValueError('non-hybrid preparation changed:'+key)
            if h['additional_vehicle_mass_kg']!=50. or h['resolved_empty_mass_kg']!=850. or r['initial_state']['fuel_mass']!=100.:raise ValueError('unbound hybrid mass/fuel')
            if h['enabled']!=c.get('hybrid_enabled',False):raise ValueError('unbound controller')
        n+=1
    return {'unique_resolutions':n,'physical_hardware_and_controller_bound':True}


def hybrid_errors(d):
    errors=s.prefix_checks(d);receipt=d['receipt']['hybrid_hardware_v1'];params=receipt['energy']['parameters'];previous=receipt['energy']['initial_state']['stored_energy_j']
    for lap in d['laps']:
        e=lap['mechanical_work_v1'];h=e.get('hybrid_energy_v1')
        if not receipt['enabled']:
            if h:errors.append('disabled_has_hybrid_state')
            errors+=w.lap_errors(lap);continue
        if not h:errors.append('missing_hybrid_state');continue
        if h.get('schema_version')!='pitgun.racing-hybrid-energy/v1':errors.append('hybrid_schema')
        a,b,L=h['initial_state'],h['final_state'],h['ledger']
        if not all(isinstance(x,(float,int))and math.isfinite(x)for obj in [a,b,L]for x in obj.values()):errors.append('nonfinite_hybrid');continue
        if a['stored_energy_j']!=previous or a['charged_store_energy_this_lap_j']!=0. or a['discharged_store_energy_this_lap_j']!=0.:errors.append('store_or_budget_boundary')
        previous=b['stored_energy_j']
        if not 0.<=previous<=params['usable_energy_j']:errors.append('store_bound')
        if not 0.<=b['charged_store_energy_this_lap_j']<=params['max_charge_store_energy_per_lap_j']:errors.append('charge_budget')
        if not 0.<=b['discharged_store_energy_this_lap_j']<=params['max_discharge_store_energy_per_lap_j']:errors.append('discharge_budget')
        if any(L[key]<0. for key in L if key not in ['storage_change_j']):errors.append('negative_loss_or_flow')
        if abs(b['stored_energy_j']-a['stored_energy_j']-L['storage_change_j'])>1e-4:errors.append('store_delta')
        residual=L['recovered_braking_wheel_j']-L['reverse_driveline_loss_j']-L['charge_loss_j']-L['deployed_shaft_j']-L['discharge_loss_j']-L['auxiliary_energy_j']-L['storage_change_j']
        if abs(residual)>1e-4 or L['maximum_balance_residual_j']>1e-5:errors.append('electrical_closure')
        for actual,bound in [('maximum_regen_shaft_power_w','max_regen_shaft_power_w'),('maximum_deploy_shaft_power_w','max_deploy_shaft_power_w'),('maximum_shaft_torque_nm','maximum_shaft_torque_nm')]:
            if L[actual]>params[bound]+1e-6:errors.append(actual)
        tolerance=1e-8*max(1.,e['engine_shaft_work_j']+L['deployed_shaft_j'])
        vehicle=e['wheel_propulsion_work_j']-L['recovered_braking_wheel_j']-sum(e[k]for k in ['friction_brake_work_j','drag_work_j','rolling_work_j','potential_change_j','kinetic_change_j'])
        drivetrain=e['engine_shaft_work_j']+L['deployed_shaft_j']-e['wheel_propulsion_work_j']-(e['driveline_loss_j']-L['reverse_driveline_loss_j'])-e['clutch_slip_loss_j']
        if abs(vehicle)>tolerance or abs(drivetrain)>tolerance:errors.append('mechanical_hybrid_closure')
        if abs(e['engine_shaft_work_j']-lap['thermal_ledger']['engine_shaft_work_j'])>tolerance:errors.append('actual_ice_work')
        if e['maximum_vehicle_balance_residual_j']>1e-5 or e['maximum_driveline_balance_residual_j']>1e-5:errors.append('local_work_closure')
    return errors


def summarize(row):
    r=s.summarize(row);d=row['data'];c=row['case'];r.update(hardware=c['hybrid_hardware_revision'],enabled=c.get('hybrid_enabled',False))
    if r['enabled'] and d['laps']:
        hs=[l['mechanical_work_v1']['hybrid_energy_v1']for l in d['laps']]
        r.update(final_store_mj=hs[-1]['final_state']['stored_energy_j']/1e6,
            deployed_shaft_mj=sum(h['ledger']['deployed_shaft_j']for h in hs)/1e6,
            recovered_braking_mj=sum(h['ledger']['recovered_braking_wheel_j']for h in hs)/1e6,
            conversion_and_reverse_loss_mj=sum(h['ledger']['charge_loss_j']+h['ledger']['discharge_loss_j']+h['ledger']['reverse_driveline_loss_j']for h in hs)/1e6)
    return r


def review(archives,plan):
    bridges=[];repeats=[];failures=[];rows=[]
    for era,a in archives.items():
        matrix=design(plan,era);binary=plan['binary_sha256']['3'if era==3 else'legacy'];originals={}
        old=w.sources()if era==3 else{early_control(era)['case']['id']:early_control(era)}
        if not a['complete']or len(a['rows'])!=len(matrix)or a['source_matrix_sha256']!=hashlib.sha256(legacy.encoded(matrix)).hexdigest()or a['provenance']['identity']['binary_sha256']!=binary:raise ValueError('changed hybrid archive')
        for row,m in zip(a['rows'],matrix):
            c=m['case'];d=row['data']
            if row['case']!=c or d['case']!=c or row['binary_sha256']!=binary or row['checks']!=v.checks(d,era):raise ValueError('hybrid row binding changed')
            if m['fresh']:repeats.append(d==originals[c['id']]);continue
            originals[c['id']]=d
            if c['id']in old:bridges.append(d==old[c['id']]['data']);continue
            x=summarize(row);rows.append(x);errors=hybrid_errors(d)
            if x['outcome']=='other_failure':errors.append('unexpected_failure')
            if errors:failures.append({'id':c['id'],'errors':errors})
    chain=not failures and len(bridges)==6 and all(bridges)and repeats==[True,True]
    high=[r for r in rows if r['hardware']=='kinetic_300'and r['enabled']]
    fuel_gate=len(high)==4 and all(r['outcome']=='finished'and r['remaining_fuel_kg']>=5. for r in high)
    return {'schema':'pitgun.hybrid-energy-screen-review/v1',
        'status':'HYBRID_CHAIN_PASS_100KG_SURROGATE_PASS'if chain and fuel_gate else'HYBRID_CHAIN_PASS_100KG_REFINE'if chain else'REFINE',
        'attempts':sum(len(a['rows'])for a in archives.values()),'completed_gp':sum(r['data']['outcome']['ok']for a in archives.values()for r in a['rows']),
        'accepted_laps':sum(len(r['data']['laps'])for a in archives.values()for r in a['rows']),
        'exact_historical_bridges':bridges,'exact_repeats':repeats,'failures':failures,'hybrid_chain_pass':chain,
        'modern100kg_surrogate_gate':fuel_gate,'rows':rows,'runtime_admitted':False,
        'scope':'Native mechanical surrogate +50kg, no qualified modern vehicle/flow-limit/tire profile/runtime admission.'}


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
            if worker.identity['binary_sha256']!=plan['binary_sha256']['3'if era==3 else'legacy']:raise ValueError('wrong hybrid binary')
            pre=preflight(worker,plan,era,matrix);cls=legacy.EraJournal if era==3 else legacy.Journal;j=cls(folder/'journal',worker.cache,worker.identity,matrix)
            progress=legacy.advance_batch(worker,j,matrix,folder/'progress.json',len(matrix),1800.);worker.verify()
            if not progress['complete']:print(progress,flush=True);return
            out=folder/'results.json.gz'
            if not out.exists():j.export(out,{'schema':'pitgun.hybrid-energy-screen-era/v1','era':era,'plan':legacy.load(path),'provenance':worker.pin,'preflight':pre,'source_matrix_sha256':hashlib.sha256(legacy.encoded(matrix)).hexdigest()})
            a=legacy.load(out)
            if a['journal_sha256']!=legacy.sha(j.path):raise ValueError('hybrid journal changed')
            archives[era]=a;print(f'era{era}: {len(matrix)} attempts complete',flush=True)
        result=review(archives,legacy.load(path))
        if not args.output.exists()or legacy.load(args.output)!=result:legacy.write(args.output,result)
        print({k:result[k]for k in ['status','attempts','completed_gp','hybrid_chain_pass','modern100kg_surrogate_gate','failures']},flush=True)


if __name__=='__main__':main()
