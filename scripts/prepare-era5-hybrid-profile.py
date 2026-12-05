#!/usr/bin/env python3
"""Additive local V candidate. Previously retained catalogs are never rewritten."""
from pathlib import Path
import copy, hashlib, itertools, json, shutil
ROOT=Path(__file__).resolve().parents[1]
OUT=ROOT/'catalogs/racing/v1.10.6'
def load(p):return json.loads(p.read_text())
def write(p,v):p.parent.mkdir(parents=True,exist_ok=True);p.write_text(json.dumps(v,ensure_ascii=False,indent=2)+'\n')
def build():
 source=ROOT/'catalogs/racing/v1.10.5'
 if not OUT.exists():shutil.copytree(source,OUT)
 p=load(source/'simulation/qualified-career/profile-v1.json')
 corpus=ROOT/'experiments/era5_hybrid_v1/results/career-fixtures-v1.json'; fixtures=load(corpus)
 p['supported_eras']=[1,2,3,4,5]
 p['tire_operating_by_era']['5']=copy.deepcopy(p['tire_operating_by_era']['4'])
 h=p['energy_hardware'];h['initial_fuel_kg_by_era']['5']=100.
 h['initial_fuel_kg_by_player_engine_by_era']={'5':{'v8_1960':170.,'v8_1970':170.,'v6t':170.,'v6t_hybrid':100.}}
 h['engines']['v6t_hybrid']={'energy_revision':'direct_injection_advanced','radiator_revision':'works_hybrid'}
 h['engine_bindings_by_era']['5']={'v6t':copy.deepcopy(h['engine_bindings_by_era']['4']['v6t'])}
 h['cooling']['radiators']['works_hybrid']={'compatible_installed_engine_ids':['v6t_hybrid'],'idle_conductance_w_per_k':70.,'speed_conductance_w_per_k_mps':70.}
 # Explicit research abstraction, not an assertion of historical/FIA compliance.
 # No MGU-H, active engine-driven charging or battery thermal model in V1.
 hardware=load(ROOT/'experiments/modern_flow_limit_v1/candidate-v1.json')['hardware']['flow3000_hybrid']
 hardware['compatible_installed_engine_ids']=['v6t_hybrid'];hardware['compatible_energy_revisions']=['direct_injection_advanced']
 p['hybrid_hardware']={'schema_version':'pitgun.racing-hybrid-hardware/v1','hardware':{'works_kinetic_v1':hardware}}
 p['hybrid_bindings_by_engine']={'v6t_hybrid':'works_kinetic_v1'}
 p['installed_component_baseline_by_era']['5']={'engine_id':'v6t_hybrid','offsets':[0,0,0,0]}
 sample=next(f for f in fixtures['fixtures']if f['id']=='craft_engineering:era5-developed')
 for r in sample['preparedRequests']:
  circuit=r['circuitId'];laps=r['request']['input']['laps']
  prior=next((c for c in p['contexts']if c['era']==4 and c['circuit']==circuit),p['contexts'][-1])
  cases=copy.deepcopy(prior['cases'])
  for i,c in enumerate(cases):
   compounds=['hard','medium','hard']if i%3!=1 else ['medium','hard'];lengths=[laps//len(compounds)]*len(compounds);lengths[-1]+=laps-sum(lengths)
   c['strategy']={'stints':[{'tire_id':t,'laps':n}for t,n in zip(compounds,lengths)],'pit_laps':list(itertools.accumulate(lengths))[:-1]}
  p['contexts'].append({'era':5,'circuit':circuit,'allocation_projection':'capped-weighted-integer/v1','cases':cases})
 p['scope']={'eras':[1,2,3,4,5],'local_only':True,'hybrid':'Explicit works engine ownership only. Existing KERS bench/research does not install a power unit. Kinetic-only research abstraction, 300 kW shaft / 4 MJ store, not FIA compliance.','public_admission':False,'fuel':'V: common170 kg with retained legacy player engine; common100 kg with installed works hybrid. Determined before execution from trusted hardware, never from lap results; no top-up. Preworks100 kg negative control retained.'}
 p['source_policy_digest']='sha256:'+hashlib.sha256(Path(__file__).read_bytes()+corpus.read_bytes()).hexdigest()
 write(OUT/'simulation/qualified-career/profile-v1.json',p)
 (OUT/'README.md').write_text('# Era V hybrid local candidate\n\nCatalog 1.10.6 / model 0.16.6. Retains I–IV resources. V installs explicit battery hardware only with the works V6. Local qualification only; no signed or public admission. See experiments/era5_hybrid_v1.\n')
if __name__=='__main__':build()
