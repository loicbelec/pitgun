#!/usr/bin/env python3
"""Finite local-only qualification. One nice(15), 20%-duty child, durable cache."""
import argparse
from copy import deepcopy
import fcntl
import gzip
import hashlib
import importlib.util
import json
import math
import os
from pathlib import Path
import subprocess
import time

HERE=Path(__file__).resolve().parent
ROOT=HERE.parents[1]
spec=importlib.util.spec_from_file_location('limiter',ROOT/'experiments/early_budget_envelope_v1/throttle.py')
lim=importlib.util.module_from_spec(spec);spec.loader.exec_module(lim)

def encoded(v):return (json.dumps(v,ensure_ascii=False,sort_keys=True,separators=(',',':'),allow_nan=False)+'\n').encode()
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def load(p):return json.loads(gzip.decompress(p.read_bytes())if p.suffix=='.gz'else p.read_bytes())
def write(p,v):
    p.parent.mkdir(parents=True,exist_ok=True)
    temporary=p.with_name(p.name+'.tmp');temporary.write_bytes(encoded(v));temporary.replace(p)

def allocate(cap,floors):
    a=list(floors)
    for _ in range(min(cap,80)-sum(a)):
        i=min((i for i in range(4)if a[i]<20),key=lambda i:a[i]/[3,4,5,4][i]);a[i]+=1
    return a

def matrix():
    corpus=load(HERE/'results/career-fixtures-v1.json');items=[]
    f=next(f for f in corpus['fixtures']if f['id']=='craft_engineering:era5-developed')
    nominal=f['discretionaryPoints']+sum(f['offsets'].values())
    ceiling=max(x['availableEffectiveCap']for x in corpus['ownershipEnvelopes'])
    for saved in f['preparedRequests']:
        wire=deepcopy(saved['request']);inp=wire['input'];laps=inp['laps'];first=laps//3
        strategy={'stints':[{'tire_id':'hard','laps':first},{'tire_id':'medium','laps':first},{'tire_id':'hard','laps':laps-2*first}],'pit_laps':[first,first*2]}
        a=allocate(nominal,list(f['offsets'].values()))
        tuning=dict(zip(['aero_points','chassis_points','engine_points','cooling_points'],a),downforce_slider=.5,gear_ratio_slider=.5)
        inp['competitors']=[deepcopy(next(c for c in inp['competitors']if c['is_player']))]
        inp['competitors'][0].update(budget_cap=nominal,tuning=tuning,stint_strategy=strategy)
        inp['competitors'][0].pop('points',None);inp['player_tuning']=tuning;inp['pit_strategy']={'player_pit_laps':strategy['pit_laps']}
        wire['seed']=inp['seed']=94128
        item={'id':f'5/{saved["circuitId"]}/nominal','era':5,'role':'nominal','actor':'player','request':wire};items.append(item)
    for circuit in ['MONTREAL','SINGAPORE']:
        item=deepcopy(next(i for i in items if i['id']==f'5/{circuit}/nominal'));item.update(id=f'5/{circuit}/ceiling',role='ceiling')
        a=allocate(ceiling,list(f['offsets'].values()));inp=item['request']['input'];tuning=dict(zip(['aero_points','chassis_points','engine_points','cooling_points'],a),downforce_slider=.5,gear_ratio_slider=.5)
        inp['competitors'][0].update(budget_cap=ceiling,tuning=tuning);inp['player_tuning']=tuning;items.append(item)
    entry=next(f for f in corpus['fixtures']if f['id']=='craft_engineering:era5-entry')
    for circuit in ['MONZA','MONTREAL']:
        item=deepcopy(next(i for i in items if i['id']==f'5/{circuit}/nominal'));item.update(id=f'5/{circuit}/legacy-entry',role='legacy-entry')
        inp=item['request']['input'];inp['competitor_vehicle_components']={'player':entry['technology']['components']}
        cap=entry['discretionaryPoints']+sum(entry['offsets'].values());a=allocate(cap,list(entry['offsets'].values()));tuning=dict(zip(['aero_points','chassis_points','engine_points','cooling_points'],a),downforce_slider=.5,gear_ratio_slider=.5)
        inp['competitors'][0].update(budget_cap=cap,tuning=tuning);inp['player_tuning']=tuning;items.append(item)
    for circuit in ['MONZA','MONTREAL']:
        for mode in ['conserve','attack']:
            item=deepcopy(next(i for i in items if i['id']==f'5/{circuit}/nominal'));item.update(id=f'5/{circuit}/{mode}',role=mode);item['request']['input']['hybrid_deployment_mode_v1']=mode;items.append(item)
    for actor in sorted(load(ROOT/'catalogs/racing/v1.10.6/simulation/qualified-career/profile-v1.json')['roster']):
        item=deepcopy(next(i for i in items if i['id']=='5/MONTREAL/nominal'));item.update(id='5/MONTREAL/field/'+actor,role='field',actor=actor);items.append(item)
    for circuit in ['MONZA','SINGAPORE']:
        item=deepcopy(next(i for i in items if i['id']==f'5/{circuit}/nominal'));item.update(id=item['id']+'/repeat',repeat_of=item['id']);items.append(item)
    if len(items)!=43 or len({i['id']for i in items})!=43:raise ValueError('Frozen 43-attempt scope changed')
    return items

def checks(d):
    errors=[];laps=d['laps'];out=d['outcome'];r=d['receipt']['input'];ledger=d['thermal_ledger']
    if not laps:return ['no accepted lap']
    for key in ['maximum_tire_balance_residual_j','maximum_engine_balance_residual_j','maximum_fuel_balance_residual_j']:
        if not math.isfinite(ledger[key])or ledger[key]>1e-5:errors.append(key)
    if max(d['maximum_carry_jumps_speed_engine_surface_carcass_wear'])>1e-8 or not d['pit_resets_exact']:errors.append('continuity/service')
    if out['ok']and (len(laps)!=r['lap_count']or out['elapsed_accounting_residual_s']>1e-6):errors.append('lap/service accounting')
    if any(not math.isfinite(l['engine_max_c'])or not math.isfinite(l['surface_max_c'])or l['fuel_after_lap_kg']<0 for l in laps):errors.append('finite states')
    if any(b['fuel_after_lap_kg']>a['fuel_after_lap_kg']+1e-10 for a,b in zip(laps,laps[1:])):errors.append('fuel increase')
    hybrid=d['receipt'].get('hybrid')
    if hybrid:
        parameters=hybrid['energy']['parameters'];previous=hybrid['energy']['initial_state']['stored_energy_j']
        for lap in laps:
            electrical=lap['mechanical_work_v1']['hybrid_energy_v1'];L=electrical['ledger'];start=electrical['initial_state'];end=electrical['final_state']
            if start['stored_energy_j']!=previous:errors.append('battery carry/reset')
            if start['charged_store_energy_this_lap_j']!=0 or start['discharged_store_energy_this_lap_j']!=0:errors.append('lap throughput reset')
            previous=end['stored_energy_j']
            if not (parameters['reserve_energy_j']-1e-5<=previous<=parameters['usable_energy_j']+1e-5):errors.append('SOC bounds')
            balance=L['recovered_braking_wheel_j']-L['reverse_driveline_loss_j']-L['charge_loss_j']-L['deployed_shaft_j']-L['discharge_loss_j']-L['auxiliary_energy_j']-L['storage_change_j']
            if abs(balance)>1e-3 or abs(previous-start['stored_energy_j']-L['storage_change_j'])>1e-3:errors.append('electrical balance')
            if L['maximum_deploy_shaft_power_w']>parameters['max_deploy_shaft_power_w']+1e-5 or L['maximum_regen_shaft_power_w']>parameters['max_regen_shaft_power_w']+1e-5:errors.append('power bound')
            if end['charged_store_energy_this_lap_j']>parameters['max_charge_store_energy_per_lap_j']+1e-5 or end['discharged_store_energy_this_lap_j']>parameters['max_discharge_store_energy_per_lap_j']+1e-5:errors.append('throughput bound')
            ice=L['ice_power_limit_v1']
            if ice['maximum_delivered_power_w']>ice['limit_w']+1e-4:errors.append('ICE chemical flow')
            fuel=r['fuel_mass'];lhv=r['thermal_physics_v2']['engine']['fuel_lower_heating_value_j_per_kg'];eta=3600000/(fuel['brake_specific_fuel_consumption_kg_per_kwh']*lhv)
            if abs(ice['limit_w']-(hybrid['fuel_energy_flow_limit_w']-fuel['idle_fuel_flow_kg_per_s']*lhv)*eta)>1e-7:errors.append('flow/efficiency binding')
            if hybrid['energy']['deployment_mode_v1']=='conserve' and L['deployed_shaft_j']!=0:errors.append('conserve deployed')
    return sorted(set(errors))

def summarize(item,data):
    d=data['native'];laps=d['laps'];out=d['outcome']
    return {'id':item['id'],'era':item['era'],'role':item['role'],'actor':item['actor'],'finished':out['ok'],'error':out.get('error'),
      'accepted_laps':len(laps),'remaining_fuel_kg':laps[-1]['fuel_after_lap_kg']if laps else None,'time_s':out.get('time_s'),
      'maximum_engine_c':max((x['engine_max_c']for x in laps),default=None),'maximum_surface_c':max((x['surface_max_c']for x in laps),default=None),
      'maximum_carcass_c':max((x['carcass_max_c']for x in laps),default=None),'minimum_power_fraction':min((x['minimum_power_fraction']for x in laps),default=None),
      'physical_input_digest':d['receipt']['physical_input_digest'],'hybrid':d['receipt'].get('hybrid'),'recovered_store_mj':sum(l['mechanical_work_v1']['hybrid_energy_v1']['ledger']['charged_store_energy_j']for l in laps)/1e6 if d['receipt'].get('hybrid')else None,'deployed_shaft_mj':sum(l['mechanical_work_v1']['hybrid_energy_v1']['ledger']['deployed_shaft_j']for l in laps)/1e6 if d['receipt'].get('hybrid')else None,'battery_final_mj':laps[-1]['mechanical_work_v1']['hybrid_energy_v1']['final_state']['stored_energy_j']/1e6 if laps and d['receipt'].get('hybrid')else None,'checks':checks(d)}

def main():
    p=argparse.ArgumentParser();p.add_argument('--binary',type=Path,required=True);p.add_argument('--cache',type=Path,required=True);p.add_argument('--output',type=Path,required=True);args=p.parse_args()
    m=matrix();args.cache.mkdir(parents=True,exist_ok=True)
    pins={'binary_sha256':sha(args.binary),'matrix_sha256':hashlib.sha256(encoded(m)).hexdigest(),
      'source_commit':subprocess.check_output(['git','rev-parse','HEAD'],cwd=ROOT,text=True).strip(),
      'files':{str(f.relative_to(ROOT)):sha(f)for f in [Path(__file__),HERE/'ACCEPTANCE.md',HERE/'results/career-fixtures-v1.json',ROOT/'catalogs/racing/v1.10.6/simulation/qualified-career/profile-v1.json']}}
    pinfile=args.cache/'pins.json'
    if pinfile.exists()and load(pinfile)!=pins:raise ValueError('Changed frozen campaign pins; use a new campaign directory')
    if not pinfile.exists():write(pinfile,pins)
    with (args.cache/'worker.lock').open('a')as lock:
        fcntl.flock(lock,fcntl.LOCK_EX|fcntl.LOCK_NB)
        rows=[];summaries=[];calls=0
        for index,item in enumerate(m):
            for name,digest in pins['files'].items():
                if sha(ROOT/name)!=digest:raise ValueError('Frozen source changed')
            if sha(args.binary)!=pins['binary_sha256']:raise ValueError('Frozen executable changed')
            key=hashlib.sha256(encoded(item)).hexdigest();path=args.cache/'rows'/f'{index:03d}-{key}.json'
            if path.exists():row=load(path)
            else:
                request=args.cache/'request.json';write(request,item['request'])
                run=lim.limited_run([args.binary,request,item['actor']],timeout_s=1800)
                if run['returncode']:raise RuntimeError(run['stderr'])
                if run['observed_core_fraction']>.30 or run['observed_nice']!=15:raise ValueError('Resource policy not met')
                data=json.loads(run['stdout']);row={'case':item,'data':data,'binary_sha256':pins['binary_sha256'],'execution':{k:v for k,v in run.items()if k not in ['stdout','stderr']}}
                write(path,row);calls+=1
            if row['case']!=item or row['binary_sha256']!=pins['binary_sha256']:raise ValueError('Changed cache identity')
            summaries.append(summarize(item,row['data']));rows.append(row)
            write(args.cache/'progress.json',{'complete':False,'done':index+1,'total':len(m),'last':summaries[-1],'native_calls_this_invocation':calls})
            print(json.dumps({'done':index+1,'total':len(m),'summary':summaries[-1]}),flush=True)
        repeats=[row['data']==next(x['data']for x in rows if x['case']['id']==row['case']['repeat_of'])for row in rows if 'repeat_of'in row['case']]
        passed=all(x['finished']and x['remaining_fuel_kg']>=5 and not x['checks']for x in summaries)and all(repeats)
        result={'schema':'pitgun.era5-hybrid-local-qualification/v1','status':'BOUNDED_LOCAL_PASS'if passed else'REFINE','attempts':len(m),'accepted_laps':sum(x['accepted_laps']for x in summaries),'exact_repeats':repeats,'pins':pins,'rows':summaries,'public_admission':False,'scope':'Finite local test coverage; not all legal settings, historical identification, optimal strategy or fine field calibration.'}
        archive=args.cache/'results.json.gz'
        if not archive.exists():archive.write_bytes(gzip.compress(encoded({'pins':pins,'rows':rows}),mtime=0))
        write(args.output,result);write(args.cache/'progress.json',{'complete':True,'done':len(m),'total':len(m),'status':result['status'],'native_calls_this_invocation':calls})
        print(json.dumps({'status':result['status'],'attempts':len(m),'native_calls':calls}),flush=True)

if __name__=='__main__':main()
