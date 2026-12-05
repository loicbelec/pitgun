#!/usr/bin/env python3
"""Build an additive, local-only four-era resource; never edit a retained release."""
from pathlib import Path
import hashlib
import json
import shutil

ROOT=Path(__file__).resolve().parents[1]
OUT=ROOT/'catalogs/racing/v1.10.5'

def load(p): return json.loads(p.read_text())
def write(p,v): p.parent.mkdir(parents=True,exist_ok=True);p.write_text(json.dumps(v,ensure_ascii=False,indent=2)+'\n')

def build():
    source=ROOT/'catalogs/racing/v1.10.4'
    if not OUT.exists(): shutil.copytree(source,OUT)
    p=load(source/'simulation/qualified-career/profile-v1.json')
    fixtures=load(ROOT/'experiments/era34_playable_v1/results/career-fixtures-v1.json')
    p['supported_eras']=[1,2,3,4]
    p['tire_operating_by_era']={str(e):load(ROOT/'experiments/era3_thermal_transient_v2/selected-profile.json')for e in [3,4]}
    hardware=p['energy_hardware']
    hardware['energy']=load(ROOT/'experiments/era_fuel_efficiency_v1/candidate-v1.json')
    hardware['initial_fuel_kg_by_era'].update({'3':180.,'4':170.})
    hardware['engines']['v6t']={'energy_revision':'turbo_initial','radiator_revision':'turbo_design'}
    # Explicit era-IV fuel/supply programme on the same installed turbo mechanics.
    # An unupgraded V8 keeps its installed-engine revision, even in later eras.
    hardware['engine_bindings_by_era']={'4':{'v6t':{'energy_revision':'turbo_optimized','radiator_revision':'turbo_design'}}}
    hardware['cooling']['radiators']['turbo_design']={'compatible_installed_engine_ids':['v6t'],'idle_conductance_w_per_k':70.,'speed_conductance_w_per_k_mps':70.}
    roster=list(p['roster'])
    weights=[[3,4,5,4],[4,4,5,3],[3,5,4,4],[4,3,5,4],[3,4,6,3],[5,4,4,3],[3,5,5,3],[4,4,4,4],[3,3,5,5]]
    for era in [3,4]:
        representative=next(f for f in fixtures['fixtures']if f['id']==f'craft_engineering:era{era}-developed')
        p['installed_component_baseline_by_era'][str(era)]={'engine_id':'v6t','offsets':[0,0,0,0]}
        for r in representative['preparedRequests']:
            circuit=r['circuitId'];laps=r['request']['input']['laps'];cases=[]
            for i,actor in enumerate(roster):
                # Fixed variety, at most two voluntary services. No player result/tuning input.
                compounds=['hard','medium','hard']if i%3!=1 else ['medium','hard']
                lengths=[laps//len(compounds)]*len(compounds);lengths[-1]+=laps-sum(lengths)
                strategy={'stints':[{'tire_id':t,'laps':n}for t,n in zip(compounds,lengths)],'pit_laps':list(__import__('itertools').accumulate(lengths))[:-1]}
                old=next((c for c in p['contexts']if c['era']==2 and c['circuit']==circuit),None)
                prior=next((c for c in old['cases']if c['actor']==actor and c['budget']==24),None)if old else None
                cases.append({'actor':actor,'allocation':weights[i],'budget':0,'gear':prior['gear']if prior else .45+(i%3-1)*.05,'downforce':prior['downforce']if prior else .5+(i%3-1)*.05,'strategy':strategy})
            p['contexts'].append({'era':era,'circuit':circuit,'allocation_projection':'capped-weighted-integer/v1','cases':cases})
    p['scope']={'eras':[1,2,3,4],'local_only':True,'field_status':'I/II retained; III/IV fixed imperfect projected preparations, pending qualification','hybrid':False,'era4_supply':'Explicit optimized fuel/conversion programme for installed V6T; retained V8 keeps29%. Same torque mechanics; not a battery or KERS admission.'}
    p['source_policy_digest']='sha256:'+hashlib.sha256((ROOT/'scripts/prepare-era34-playable-profile.py').read_bytes()+ (ROOT/'experiments/era34_playable_v1/results/career-fixtures-v1.json').read_bytes()).hexdigest()
    write(OUT/'simulation/qualified-career/profile-v1.json',p)
    (OUT/'README.md').write_text('# Local four-era physics preview\n\nCatalog1.10.5 / model0.16.5. Additive local resource: I/II inputs are preserved; III/IV fixed nine, bounded integer budget projection, explicit installed engine energy, common charge, tire policy and paid service loss. No battery/KERS physics or public admission. Qualification evidence lives in experiments/era34_playable_v1. Older releases and LATEST remain unchanged.\n')
    return p
if __name__=='__main__':
    p=build();print(json.dumps({'eras':p['supported_eras'],'contexts':len(p['contexts']),'new_projected_contexts':sum('allocation_projection'in c for c in p['contexts'])}))
