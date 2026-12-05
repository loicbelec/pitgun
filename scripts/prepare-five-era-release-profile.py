#!/usr/bin/env python3
"""Build an additive candidate; never rewrite the retained I–V catalog."""
from pathlib import Path
import hashlib,json,shutil
ROOT=Path(__file__).resolve().parents[1]
OUT=ROOT/'catalogs/racing/v1.10.7'
def build():
 source=ROOT/'catalogs/racing/v1.10.6'
 if not OUT.exists():shutil.copytree(source,OUT)
 p=json.loads((source/'simulation/qualified-career/profile-v1.json').read_text())
 p['energy_hardware']['initial_fuel_kg_by_era']['4']=160.
 p['portable_math_v1']=True;p['hybrid_telemetry_v1']=True
 p['scope']={'eras':[1,2,3,4,5],'status':'Five-era release candidate; admission requires separately retained qualification and exact runtime allowlist.','fuel':'IV common160kg candidate; V retains common170kg legacy / common100kg works hybrid. Same charge for all actors within a race; no post-result correction.','math':'Explicit software libm0.2.16 for selected nonlinear operations. Historical omitted semantics retain original primitives.','hybrid':'Works-owned kinetic hybrid; automatic initial control, native cursor-aligned battery telemetry. No new live energy command or FIA/industrial identification claim.'}
 p['source_policy_digest']='sha256:'+hashlib.sha256(Path(__file__).read_bytes()+(ROOT/'experiments/five_era_release_v1/FUEL160_ACCEPTANCE.md').read_bytes()).hexdigest()
 (OUT/'simulation/qualified-career/profile-v1.json').write_text(json.dumps(p,ensure_ascii=False,indent=2)+'\n')
 (OUT/'README.md').write_text('# Five-era release candidate\n\nCatalog1.10.7/model0.16.7. Additive candidate: IV160kg, opt-in portable arithmetic, cursor-aligned hybrid telemetry. Qualification and signed-service/runtime admission are separate; see experiments/five_era_release_v1. Old resources and LATEST remain exact.\n')
if __name__=='__main__':build()
