#!/usr/bin/env python3
"""Finite fuel study; does not change a catalog or publish a simulation."""
import argparse,copy,fcntl,gzip,hashlib,importlib.util,json,math,subprocess,os
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
spec=importlib.util.spec_from_file_location('lim',ROOT/'experiments/early_budget_envelope_v1/throttle.py');lim=importlib.util.module_from_spec(spec);spec.loader.exec_module(lim)
def enc(x):return (json.dumps(x,ensure_ascii=False,sort_keys=True,separators=(',',':'),allow_nan=False)+'\n').encode()
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def write(p,x):p.parent.mkdir(parents=True,exist_ok=True);t=p.with_suffix('.tmp');t.write_bytes(enc(x));t.replace(p)
def main():
 p=argparse.ArgumentParser();p.add_argument('--binary',type=Path,required=True);p.add_argument('--cache',type=Path,required=True);a=p.parse_args()
 source=ROOT/'experiments/era34_playable_v1/results/screen-v1.json.gz'
 original=json.loads(gzip.decompress(source.read_bytes()))['rows'];old=[r for r in original if r['case']['era']==4]
 cases=[dict(id=r['case']['id'],actor=r['case']['actor'],request=r['case']['request'],repeat_of=r['case'].get('repeat_of'))for r in old]
 worst=sorted([r for r in old if r['case']['actor']=='player' and r['case']['role']=='ceiling'],key=lambda r:r['data']['native']['laps'][-1]['fuel_after_lap_kg'])[:2]
 for r in worst:
  for gear in [0.,1.]:
   c=copy.deepcopy(r['case']);t=c['request']['input']['competitors'][0]['tuning'];t.update(downforce_slider=1.,gear_ratio_slider=gear);c['request']['input']['player_tuning']=t
   cases.append(dict(id=c['id']+'/stress-df1-gear'+str(gear),actor='player',request=c['request'],repeat_of=None))
 assert len(cases)==47
 os.environ['PITGUN_QUALIFICATION_CATALOG_VERSION']='1.10.7'
 a.cache.mkdir(parents=True,exist_ok=True)
 pins=dict(binary_sha256=sha(a.binary),source_sha256=sha(source),protocol_sha256=sha(Path(__file__).with_name('FUEL160_ACCEPTANCE.md')),matrix_sha256=hashlib.sha256(enc(cases)).hexdigest(),fuel_kg=160.,runner_sha256=sha(Path(__file__)),profile_sha256=sha(ROOT/'catalogs/racing/v1.10.7/simulation/qualified-career/profile-v1.json'),cases=cases)
 pin=a.cache/'pins.json'
 if pin.exists():assert json.loads(pin.read_bytes())==pins,'Changed frozen inputs'
 else:write(pin,pins)
 with (a.cache/'worker.lock').open('a') as lock:
  fcntl.flock(lock,fcntl.LOCK_EX|fcntl.LOCK_NB);rows=[];calls=0
  for i,c in enumerate(cases):
   assert sha(a.binary)==pins['binary_sha256']
   out=a.cache/'rows'/f'{i:03d}.json'
   if out.exists():row=json.loads(out.read_bytes())
   else:
    req=a.cache/'request.json';write(req,c['request']);run=lim.limited_run([a.binary,req,c['actor']],timeout_s=1800)
    if run['returncode']:raise RuntimeError(run['stderr'])
    if run['observed_nice']!=15 or run['observed_core_fraction']>.30:raise RuntimeError('Resource policy not met')
    d=json.loads(run['stdout']);row=dict(case=c,data=d,execution={k:v for k,v in run.items()if k not in ['stdout','stderr']});write(out,row);calls+=1
   assert row['case']==c
   assert row['data']['counterfactual_fuel_kg'] is None
   assert row['data']['resolved']['input']['state']['fuel_mass']==160.
   d=row['data']['diagnostic'];laps=d['laps'];errors=[]
   if not d['outcome']['ok']:errors.append('incomplete')
   if d['outcome'].get('final_state',{}).get('fuel_mass',-1)<5:errors.append('reserve')
   if any(b['state']['fuel_mass']>x['state']['fuel_mass']+1e-9 for x,b in zip(laps,laps[1:])):errors.append('fuel increase')
   for l in laps:
    ledger=l['thermal']['ledger']
    for k in ['maximum_tire_balance_residual_j','maximum_engine_balance_residual_j','maximum_fuel_balance_residual_j']:
     if not math.isfinite(ledger[k]) or ledger[k]>1e-5:errors.append(k)
   rows.append(row);summary=dict(id=c['id'],ok=not errors,errors=errors,outcome=d['outcome'],lap27_fuel_kg=laps[26]['state']['fuel_mass']if len(laps)>26 else None,peak_carcass_c=max(l['carcass_max_c']for l in laps),peak_surface_c=max(l['surface_max_c']for l in laps))
   write(a.cache/'progress.json',dict(complete=False,done=i+1,total=len(cases),last=summary,native_calls=calls));print(json.dumps(summary),flush=True)
  all_reserves=[r['data']['diagnostic']['outcome'].get('final_state',{}).get('fuel_mass',-1)for r in rows]
  repeats=[r['data']['diagnostic']==next(x['data']['diagnostic']for x in rows if x['case']['id']==r['case']['repeat_of'])for r in rows if r['case']['repeat_of']]
  write(a.cache/'summary.json',dict(complete=True,attempts=len(rows),exact_repeats=repeats,passed=all(v>=5 for v in all_reserves)and all(repeats),minimum_reserve_kg=min(r['data']['diagnostic']['outcome'].get('final_state',{}).get('fuel_mass',-1)for r in rows),public_admission=False))
  write(a.cache/'progress.json',dict(complete=True,done=len(rows),total=len(cases),native_calls=calls));print('COMPLETE',flush=True)
if __name__=='__main__':main()
