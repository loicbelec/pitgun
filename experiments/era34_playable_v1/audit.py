#!/usr/bin/env python3
"""Read-only full evidence audit and native/WASM bridge extraction; zero new GP."""
import argparse
from copy import deepcopy
import importlib.util
import json
import math
from pathlib import Path

HERE=Path(__file__).resolve().parent
spec=importlib.util.spec_from_file_location('four_era_protocol',HERE/'run.py');r=importlib.util.module_from_spec(spec);spec.loader.exec_module(r)

def audit(row):
    d=row['data']['native'];inp=d['receipt']['input'];L=d['thermal_ledger'];out=d['outcome'];ls=d['laps'];errors=r.checks(d)
    if not out['ok']:return errors+['incomplete GP']
    elapsed=sum(x['time_s']for x in ls)+out['service_time_s']
    burnt=inp['state']['fuel_mass']-ls[-1]['fuel_after_lap_kg'];f=inp['fuel_mass'];lhv=inp['thermal_physics_v2']['engine']['fuel_lower_heating_value_j_per_kg']
    predicted=L['engine_shaft_work_j']/3.6e6*f['brake_specific_fuel_consumption_kg_per_kwh']+elapsed*f['idle_fuel_flow_kg_per_s']
    if abs(burnt-predicted)>1e-8:errors.append('work-fuel reconstruction')
    if abs(burnt*lhv-L['fuel_chemical_energy_j'])>1e-10*max(1,abs(L['fuel_chemical_energy_j'])):errors.append('chemical fuel reconstruction')
    if abs(L['tire_generated_heat_j']+L['tire_direct_environment_heat_j']-L['tire_rolling_dissipation_j']-L['tire_deformation_dissipation_j'])>1e-5:errors.append('contact dissipation partition')
    era=row['case']['era'];car=row['case']['actor'];components=row['data']['request']['input']['competitor_vehicle_components'].get(car,{})
    engine=components.get('engine_id','v8_1960')
    eta,expected_lhv=(.29,43.5e6)if engine=='v8_1970'else((.32,41.5e6)if era==3 else(.34,42.8e6))
    if not math.isclose(f['brake_specific_fuel_consumption_kg_per_kwh'],3.6e6/(eta*expected_lhv),rel_tol=1e-14)or lhv!=expected_lhv or f['idle_fuel_flow_kg_per_s']!=.0004:errors.append('installed-engine energy binding')
    if inp['state']['fuel_mass']!={3:180,4:170}[era]:errors.append('common starting charge')
    services=sum(x['service_completed']for x in ls)
    if abs(out['service_time_s']-22*services)>1e-8:errors.append('paid22s services')
    return errors

def bridges(rows,folder,complete=False):
    unique={}
    for row in rows:
        key=json.dumps(row['data']['request'],sort_keys=True)
        unique.setdefault(key,row)
    vectors=[]
    for row in unique.values():
        d=row['data'];vectors.append({'id':row['case']['id'],'request':d['request'],'expected':{k:{'physical_input_digest':v}for k,v in d['physical_inputs'].items()},'full_race_qa':False})
    model=rows[0]['data']['model']
    r.write(folder/'new-inputs.json',{'model':model,'checked_inputs':sum(len(v['expected'])for v in vectors),'vectors':vectors})
    full=[]
    for era,circuit in [(3,'MONZA'),(4,'SAKHIR')]:
        prefix=f'{era}/{circuit}/nominal';group=[x for x in rows if x['case']['id']==prefix or x['case']['id'].startswith(prefix+'/')and not x['case'].get('repeat_of')]
        if len(group)!=10:
            if complete:raise ValueError('Missing whole field '+prefix)
            continue
        expected={}
        for row in group:
            if audit(row):raise ValueError('Invalid whole field '+row['case']['id'])
            d=row['data']['native'];actor=row['case']['actor']
            expected[actor]={'physical_input_digest':d['receipt']['physical_input_digest'],'lap_times_ms':[math.floor(l['time_s']*1000+.5)+(22000 if l['service_completed']else 0)for l in d['laps']]}
        full.append({'id':prefix,'request':group[0]['data']['request'],'expected':expected,'full_race_qa':True})
    r.write(folder/'full-race-reference.json',{'model':model,'vectors':full})
    return {'unique_fields':len(vectors),'checked_inputs':sum(len(v['expected'])for v in vectors),'full_fields':len(full)}

def main():
    p=argparse.ArgumentParser();p.add_argument('cache',type=Path);p.add_argument('output',type=Path);p.add_argument('--complete',action='store_true');args=p.parse_args()
    rows=[r.load(f)for f in sorted((args.cache/'rows').glob('*.json'))]
    if args.complete and len(rows)!=80:raise ValueError('Incomplete frozen campaign')
    failures=[{'id':x['case']['id'],'errors':audit(x)}for x in rows if audit(x)]
    b=bridges(rows,args.output.parent,args.complete)
    r.write(args.output,{'schema':'pitgun.four-era-additional-ledger-audit/v1','passed':not failures,'rows':len(rows),'failures':failures,'bridge':b,'new_simulations':0})
    print(json.dumps({'rows':len(rows),'failures':failures,'bridge':b}))
if __name__=='__main__':main()
