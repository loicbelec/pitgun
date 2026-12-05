#!/usr/bin/env python3
"""Approved energy pairs at actual initial mass; bounded, no coefficient fitting."""
import argparse
from copy import deepcopy
from functools import cache
import fcntl
import hashlib
import importlib.util
import math
from pathlib import Path
import re

HERE=Path(__file__).resolve().parent
ROOT=HERE.parents[1]
spec=importlib.util.spec_from_file_location('supply_observer',ROOT/'experiments/thermal_observability_v1/run.py')
o=importlib.util.module_from_spec(spec);spec.loader.exec_module(o)
v,legacy=o.v,o.legacy


@cache
def controls(era):
    data=legacy.load(ROOT/f'experiments/thermal_observability_v1/results/era{era}-v1.json.gz')
    policy='fast015_exchange165' if era==3 else 'rolling-heat-065'
    row=next(r for r in data['rows'] if r['case']['policy_id']==policy and not r['case'].get('observe_heat_v1'))
    result=[row]
    if era==3:
        data=legacy.load(ROOT/'experiments/thermal_profile_validation_v1/results/era3-v1.json.gz')
        result.append(next(r for r in data['rows'] if r['case']['circuit']=='MONTREAL' and
            r['case']['actor']=='charles_leclair' and r['case']['policy_id']==policy))
    return result


def design(plan,era):
    matrix=[{'case':deepcopy(r['case']),'fresh':False}for r in controls(era)]
    if era<3:
        for cooling in ([0,4] if era==1 else [1,4]):
            for revision in [None,'classic_v8_initial' if era==1 else 'classic_v8_developed']:
                c=deepcopy(matrix[0]['case']);points=[2,2,4,cooling]if era==1 else[6,4,10,cooling]
                c.update(id=f'energy-screen-v1/{era}/cool{cooling}/{revision or "legacy"}',kind='field',
                    effective_allocation=points,effective_budget=sum(points),actor='balanced_reference')
                if revision:c['energy_supply_revision']=revision
                matrix.append({'case':c,'fresh':False})
        repeat=next(m for m in matrix if m['case'].get('energy_supply_revision') and m['case']['effective_allocation'][3]==(0 if era==1 else 1))
    else:
        for source in controls(3):
            base=source['case'];nominal=base['circuit']=='MONZA'
            choices=[(None,140.)]if nominal else[]
            choices += [('turbo_initial',140.)]
            if nominal:choices += [('turbo_optimized',140.)]
            choices += [('direct_injection_advanced',100.),('hybrid_ice_candidate',100.)]
            for revision,kg in choices:
                c=deepcopy(base);c['strategy']=v.strategy(53 if nominal else 70,'hmh_thirds')
                c.update(id=f'energy-screen-v1/3/{c["circuit"]}/{revision or "legacy"}/{int(kg)}kg',initial_fuel_kg=kg)
                if revision:c['energy_supply_revision']=revision
                matrix.append({'case':c,'fresh':False})
                if nominal and revision in ['direct_injection_advanced','hybrid_ice_candidate']:
                    low=deepcopy(c);low['id']+='/cool1';low['kind']='field';low['effective_allocation'][3]=1
                    low['effective_budget']=sum(low['effective_allocation']);matrix.append({'case':low,'fresh':False})
        repeat=next(m for m in matrix if m['case']['circuit']=='MONTREAL'and m['case'].get('energy_supply_revision')=='hybrid_ice_candidate')
    matrix.append(dict(deepcopy(repeat),fresh=True))
    if len(matrix)!=plan['era_gp_counts'][str(era)]:raise ValueError('frozen energy screen count differs')
    return matrix


def preflight(worker,plan,matrix):
    policy=legacy.load(ROOT/plan['energy_policy']);resolved=[]
    for item in matrix:
        if item['fresh']:continue
        c=item['case'];r=worker.execute(c,resolve=True)
        if r['returncode'] or not r['data'].get('resolved_only'):raise ValueError('energy input resolution failed: '+c['id'])
        receipt=r['data']['receipt'];revision=c.get('energy_supply_revision');e=receipt.get('energy_supply_v1')
        if receipt['initial_state']['fuel_mass']!=c.get('initial_fuel_kg',100.):raise ValueError('initial charge differs')
        if bool(e)!=bool(revision):raise ValueError('hidden/absent energy override')
        if e:
            p=policy['engine_revisions'][revision];f=policy['fuels'][p['fuel_id']]
            if e['engine_revision_id']!=revision or e['fuel_id']!=p['fuel_id']or e['brake_thermal_efficiency']!=p['brake_thermal_efficiency']or e['lower_heating_value_j_per_kg']!=f['lower_heating_value_j_per_kg']:raise ValueError('changed approved energy pair')
            expected=3_600_000/(p['brake_thermal_efficiency']*f['lower_heating_value_j_per_kg'])
            if e['fuel_consumption']!={'brake_specific_fuel_consumption_kg_per_kwh':expected,'idle_fuel_flow_kg_per_s':.0004}:raise ValueError('changed derived consumption')
        resolved.append(receipt)
    return {'resolved_cases':len(resolved),'approved_pairs_bound':True}


def prefix_checks(d):
    if not d.get('laps')or 'receipt'not in d:return ['missing_accepted_prefix']
    errors=[];L=d['thermal_ledger'];r=d['receipt'];ls=d['laps']
    for field in ['maximum_tire_balance_residual_j','maximum_engine_balance_residual_j','maximum_fuel_balance_residual_j']:
        if not math.isfinite(L[field])or L[field]>1e-5:errors.append(field)
    if abs(L['tire_generated_heat_j']+L['tire_direct_environment_heat_j']-L['tire_rolling_dissipation_j']-L['tire_deformation_dissipation_j'])>1e-5:errors.append('tire_dissipation')
    if max(d['maximum_carry_jumps_speed_engine_surface_carcass_wear'])>1e-8 or not d['pit_resets_exact']:errors.append('continuity_or_service')
    energy=r.get('energy_supply_v1',{})
    fuel=energy.get('fuel_consumption',{'brake_specific_fuel_consumption_kg_per_kwh':.24,'idle_fuel_flow_kg_per_s':.0004})
    lhv=energy.get('lower_heating_value_j_per_kg',43e6)
    elapsed=sum(l['time_s'] for l in ls)+r['pit_loss_s']*sum(l['service_completed'] for l in ls)
    burnt=r['initial_state']['fuel_mass']-ls[-1]['fuel_after_lap_kg']
    predicted=L['engine_shaft_work_j']/3_600_000*fuel['brake_specific_fuel_consumption_kg_per_kwh']+elapsed*fuel['idle_fuel_flow_kg_per_s']
    if abs(burnt-predicted)>1e-8:errors.append('work_fuel_reconstruction')
    if abs(burnt*lhv-L['fuel_chemical_energy_j'])>1e-10*max(1.,abs(L['fuel_chemical_energy_j'])):errors.append('chemical_fuel_reconstruction')
    return errors


def summarize(row):
    d=row['data'];c=row['case'];ls=d.get('laps',[]);ok=d['outcome']['ok']
    fuel_failure=not ok and bool(re.match(r'^V3 fuel depleted on lap \d+:',d['outcome'].get('error','')))
    return {'case_id':c['id'],'revision':c.get('energy_supply_revision','legacy'),'circuit':c['circuit'],
        'initial_fuel_kg':d['receipt']['initial_state']['fuel_mass'],'allocation':c['effective_allocation'],
        'declared_budget':c['effective_budget'],'outcome':'finished'if ok else'fuel_shortfall'if fuel_failure else'other_failure',
        'accepted_laps':len(ls),'planned_laps':d['receipt']['laps'],'remaining_fuel_kg':ls[-1]['fuel_after_lap_kg']if ls else None,
        'time_s':d['outcome'].get('time_s'),'accepted_drive_time_s':sum(l['time_s']for l in ls),
        'maximum_engine_temperature_c':max((l['engine_max_c']for l in ls),default=None),
        'minimum_power_fraction':min((l['minimum_power_fraction']for l in ls),default=None),
        'derated_time_s':sum(l['derated_time_s']for l in ls),'shaft_work_mj':d.get('thermal_ledger',{}).get('engine_shaft_work_j',0)/1e6,
        'coolant_heat_mj':d.get('thermal_ledger',{}).get('engine_coolant_heat_j',0)/1e6,
        'native_checks':row['checks'],'prefix_checks':prefix_checks(d),'error':d['outcome'].get('error')}


def review(archives,plan):
    if set(archives)!={1,2,3}:raise ValueError('all three source eras required')
    bridges=[];repeats=[];summaries=[];numeric=[];tested=set()
    for era,data in archives.items():
        matrix=design(plan,era);binary=plan['binary_sha256']['3'if era==3 else'legacy']
        if not data['complete']or len(data['rows'])!=len(matrix)or data['source_matrix_sha256']!=hashlib.sha256(legacy.encoded(matrix)).hexdigest()or data['provenance']['identity']['binary_sha256']!=binary:raise ValueError('partial/changed energy evidence')
        originals={};old={r['case']['id']:r for r in controls(era)}
        for row,item in zip(data['rows'],matrix):
            if row['case']!=item['case']or row['data']['case']!=item['case']or row['binary_sha256']!=binary or row['checks']!=v.checks(row['data'],era):raise ValueError('energy evidence binding changed')
            if item['fresh']:repeats.append(row['data']==originals[row['case']['id']]['data']);continue
            originals[row['case']['id']]=row
            if row['case']['id']in old:bridges.append(row['data']==old[row['case']['id']]['data'])
            s=summarize(row);summaries.append(s)
            if s['revision']!='legacy':tested.add(s['revision'])
            if s['prefix_checks']or s['outcome']=='other_failure'or(s['outcome']=='finished'and s['native_checks']):numeric.append(s['case_id'])
    modern=[s for s in summaries if s['revision']in['direct_injection_advanced','hybrid_ice_candidate']]
    modern_pass=len(modern)==6 and all(s['initial_fuel_kg']==100. and s['outcome']=='finished'and s['remaining_fuel_kg']>=5. for s in modern)
    exact=len(bridges)==4 and all(bridges)and len(repeats)==3 and all(repeats)
    return {'schema':'pitgun.energy-supply-screen-review/v1','status':'BOUNDED_SURROGATE_PASS'if modern_pass and exact and not numeric else'REFINE',
        'attempts':sum(len(d['rows'])for d in archives.values()),'completed_gp':sum(r['data']['outcome']['ok']for d in archives.values()for r in d['rows']),
        'accepted_laps':sum(len(r['data'].get('laps',[]))for d in archives.values()for r in d['rows']),
        'exact_historical_bridges':bridges,'exact_repeats':repeats,'accepted_prefix_checks_pass':not numeric,'numerical_or_unexpected_failure_ids':numeric,
        'tested_energy_revisions':sorted(tested),'modern_100kg_finish_and_reserve_gate':modern_pass,'rows':summaries,
        'runtime_admitted':False,'scope':'Same-hardware modern ICE surrogate, no battery or actual V/VI career admission. Tire candidate not qualified globally.'}


def main():
    p=argparse.ArgumentParser()
    for k in ['legacy-binary','era3-binary','cache','output']:p.add_argument('--'+k,type=Path,required=True)
    args=p.parse_args();path=HERE/'plan-v1.json';plan=legacy.load(path);plan['retained_files']=dict(plan['retained_files'])
    for f in list(HERE.glob('*.py'))+[path,HERE/'ACCEPTANCE.md']:plan['retained_files'][str(f.relative_to(ROOT))]=legacy.sha(f)
    args.cache.parent.mkdir(parents=True,exist_ok=True);archives={}
    with(args.cache.parent/'native-worker.lock').open('a')as lock:
        fcntl.flock(lock,fcntl.LOCK_EX|fcntl.LOCK_NB)
        for era in [1,2,3]:
            folder=args.cache/f'era{era}';matrix=design(plan,era);binary=args.era3_binary if era==3 else args.legacy_binary
            worker=v.Router(binary,folder/'native',plan,era)
            if worker.identity['binary_sha256']!=plan['binary_sha256']['3'if era==3 else'legacy']:raise ValueError('wrong energy adapter')
            digest=hashlib.sha256(legacy.encoded(matrix)).hexdigest();output=folder/'results.json.gz'
            if output.exists():
                old=legacy.load(output)
                if old['source_matrix_sha256']!=digest or old['provenance']['identity']!=worker.identity:raise ValueError('different energy archive')
            pre=preflight(worker,plan,matrix);cls=legacy.EraJournal if era==3 else legacy.Journal
            journal=cls(folder/'journal',worker.cache,worker.identity,matrix)
            progress=legacy.advance_batch(worker,journal,matrix,folder/'progress.json',len(matrix),1800.);worker.verify()
            if not progress['complete']:print(progress,flush=True);return
            if not output.exists():journal.export(output,{'schema':'pitgun.energy-supply-screen-era/v1','era':era,'plan':legacy.load(path),'provenance':worker.pin,'preflight':pre,'source_matrix_sha256':digest})
            elif legacy.load(output)['journal_sha256']!=legacy.sha(journal.path):raise ValueError('energy archive journal differs')
            archives[era]=legacy.load(output);print(f'era{era}: {len(matrix)} attempts complete',flush=True)
        result=review(archives,legacy.load(path))
        if not args.output.exists()or legacy.load(args.output)!=result:legacy.write(args.output,result)
        print({k:result[k]for k in ['status','attempts','completed_gp','accepted_prefix_checks_pass','modern_100kg_finish_and_reserve_gate']},flush=True)


if __name__=='__main__':main()
