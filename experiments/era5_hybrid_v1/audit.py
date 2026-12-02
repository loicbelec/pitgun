#!/usr/bin/env python3
"""Independent retained-ledger reconstruction; read-only, no new simulations."""
import argparse, hashlib, json, math
from pathlib import Path

def audit(row):
 d=row['data']['native'];i=d['receipt']['input'];laps=d['laps'];errors=[]
 f=i['fuel_mass'];lhv=i['thermal_physics_v2']['engine']['fuel_lower_heating_value_j_per_kg'];h=d['receipt'].get('hybrid')
 eta,expected_lhv=(.42,41.5e6)if h else(.34,42.8e6)
 if lhv!=expected_lhv or not math.isclose(f['brake_specific_fuel_consumption_kg_per_kwh'],3.6e6/(eta*expected_lhv),rel_tol=1e-14):errors.append('installed conversion/fuel binding')
 expected_fuel=170. if row['case']['role']=='legacy-entry' else 100.
 if i['state']['fuel_mass']!=expected_fuel:errors.append('common charge binding')
 previous_fuel=i['state']['fuel_mass'];previous_elapsed=0.;worst_fuel=worst_driveline=worst_vehicle=0.
 for lap in laps:
  m=lap['mechanical_work_v1'];e=m.get('hybrid_energy_v1');L=e['ledger']if e else{}
  elapsed=lap['elapsed_s']-previous_elapsed;burn=previous_fuel-lap['fuel_after_lap_kg']
  predicted=m['engine_shaft_work_j']/3.6e6*f['brake_specific_fuel_consumption_kg_per_kwh']+elapsed*f['idle_fuel_flow_kg_per_s']
  worst_fuel=max(worst_fuel,abs(burn-predicted))
  if abs(burn-predicted)>1e-8:errors.append('per-lap work/fuel reconstruction')
  if abs(burn*lhv-lap['thermal_ledger']['fuel_chemical_energy_j'])>1e-10*max(1.,abs(burn*lhv)):errors.append('chemical reconstruction')
  drive=m['engine_shaft_work_j']+L.get('deployed_shaft_j',0.)-m['wheel_propulsion_work_j']-m['driveline_loss_j']+L.get('reverse_driveline_loss_j',0.)-m['clutch_slip_loss_j']
  vehicle=m['wheel_propulsion_work_j']-m['friction_brake_work_j']-L.get('recovered_braking_wheel_j',0.)-m['drag_work_j']-m['rolling_work_j']-m['potential_change_j']-m['kinetic_change_j']
  worst_driveline=max(worst_driveline,abs(drive));worst_vehicle=max(worst_vehicle,abs(vehicle))
  if abs(drive)>1e-4 or abs(vehicle)>1e-4:errors.append('whole-lap mechanical reconstruction')
  for key in ['maximum_driveline_balance_residual_j','maximum_vehicle_balance_residual_j','maximum_thermal_balance_residual_j']:
   if m[key]>1e-5:errors.append(key)
  if h and L['maximum_shaft_torque_nm']>h['energy']['parameters']['maximum_shaft_torque_nm']+1e-6:errors.append('torque bound')
  previous_fuel=lap['fuel_after_lap_kg'];previous_elapsed=lap['elapsed_s']
 thermal=d['thermal_ledger']
 if abs(thermal['tire_generated_heat_j']+thermal['tire_direct_environment_heat_j']-thermal['tire_rolling_dissipation_j']-thermal['tire_deformation_dissipation_j'])>1e-5:errors.append('tire contact partition')
 if d['outcome']['ok'] and abs(d['outcome']['service_time_s']-22*sum(l['service_completed']for l in laps))>1e-8:errors.append('paid services')
 return {'id':row['case']['id'],'errors':sorted(set(errors)),'maximum_fuel_residual_kg':worst_fuel,'maximum_whole_lap_driveline_residual_j':worst_driveline,'maximum_whole_lap_vehicle_residual_j':worst_vehicle}

def main():
 p=argparse.ArgumentParser();p.add_argument('cache',type=Path);p.add_argument('output',type=Path);p.add_argument('--complete',action='store_true');a=p.parse_args()
 files=sorted((a.cache/'rows').glob('*.json'));rows=[json.loads(f.read_bytes())for f in files]
 if a.complete and len(rows)!=43:raise ValueError('Incomplete campaign')
 checks=[audit(row)for row in rows];result={'schema':'pitgun.era5-hybrid-additional-ledger-audit/v1','passed':not any(c['errors']for c in checks),'rows':len(rows),'checks':checks,'files':{f.name:'sha256:'+hashlib.sha256(f.read_bytes()).hexdigest()for f in files},'new_simulations':0}
 a.output.parent.mkdir(parents=True,exist_ok=True);a.output.write_text(json.dumps(result,indent=2)+'\n');print(json.dumps({'rows':len(rows),'passed':result['passed'],'failures':[c for c in checks if c['errors']]}))
if __name__=='__main__':main()
