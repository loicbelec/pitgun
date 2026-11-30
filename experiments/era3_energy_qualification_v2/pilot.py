#!/usr/bin/env python3
"""Small paired fuel feasibility check; no new equations, field fit or admission."""
import argparse
from copy import deepcopy
import fcntl
import hashlib
import importlib.util
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
spec = importlib.util.spec_from_file_location('era3_energy_source', ROOT/'experiments/energy_supply_screen_v1/run.py')
source = importlib.util.module_from_spec(spec)
spec.loader.exec_module(source)
legacy = source.legacy
spec = importlib.util.spec_from_file_location('era3_low_load', ROOT/'experiments/early_budget_envelope_v1/throttle.py')
throttle = importlib.util.module_from_spec(spec)
spec.loader.exec_module(throttle)


def controls():
    a = legacy.load(ROOT/'experiments/energy_supply_screen_v1/results/era3-v1.json.gz')
    rows = [r for r in a['rows'] if r['case'].get('energy_supply_revision')=='turbo_initial']
    rows = list({r['case']['id']:r for r in rows}.values())
    if [r['case']['circuit'] for r in rows]!=['MONZA', 'MONTREAL']:
        raise ValueError('retained turbo controls changed')
    return rows


def matrix(plan):
    old = [{'case':deepcopy(r['case']), 'fresh':False} for r in controls()]
    new = []
    for original in old:
        c = deepcopy(original['case'])
        c['id'] = f'era3-energy-v2/{c["circuit"]}/turbo32/{int(plan["pilot_fuel_kg"])}kg'
        c['initial_fuel_kg'] = plan['pilot_fuel_kg']
        new.append({'case':c, 'fresh':False})
    return old+new+[dict(deepcopy(m), fresh=True) for m in new]


class Worker(legacy.Worker):
    def execute(self, case, fresh=False, resolve=False):
        self.verify()
        path = self.cache/legacy.key(case, fresh, resolve)
        if path.exists():
            r = legacy.load(path)
            if r['case']!=case or r['data']['case']!=case or r['binary_sha256']!=self.identity['binary_sha256']:
                raise ValueError('native cache binding changed')
            if not resolve and r['checks']!=legacy.checks(r['data']):
                raise ValueError('native checker drift')
            return r
        request = self.cache/'current-case.json'
        legacy.write(request, case)
        run = throttle.limited_run([self.binary, ROOT/self.plan['policy'], request]+(['--resolve-only'] if resolve else []))
        self.verify()
        if run['returncode']:
            raise RuntimeError('native execution failed: '+run['stderr'])
        if run['observed_core_fraction']>.30 or (run['observed_nice'] is not None and run['observed_nice']<15):
            raise RuntimeError('low-load resource policy not met')
        data = json.loads(run['stdout'])
        if data['case']!=case or 'receipt' not in data:
            raise ValueError('native echo/resolution failure')
        row = {'case':case, 'data':data, 'wall_s':run['wall_s'],
               'checks':[] if resolve and data.get('resolved_only') else legacy.checks(data),
               'binary_sha256':self.identity['binary_sha256'], 'returncode':0, 'stderr':run['stderr'],
               'cpu_limiter':{k:v for k,v in run.items() if k not in ['stdout','stderr','returncode']}}
        legacy.write(path, row)
        return row


def preflight(worker, plan, m):
    resolved = [worker.execute(item['case'], resolve=True)['data'] for item in m[:4]]
    for i in range(2):
        old, new = resolved[i]['receipt'], resolved[i+2]['receipt']
        if any(not d.get('resolved_only') for d in [resolved[i],resolved[i+2]]):
            raise ValueError('resolution required')
        if old!=controls()[i]['data']['receipt']:
            raise ValueError('historical physical-input receipt changed')
        if old['initial_state']['fuel_mass']!=140 or new['initial_state']['fuel_mass']!=plan['pilot_fuel_kg']:
            raise ValueError('unregistered initial mass')
        expected = deepcopy(old)
        expected['initial_state']['fuel_mass'] = plan['pilot_fuel_kg']
        expected['physical_input_digest'] = new['physical_input_digest']
        if expected!=new or old['physical_input_digest']==new['physical_input_digest']:
            raise ValueError('paired input changed beyond initial fuel')
        energy = new['energy_supply_v1']
        if energy['engine_revision_id']!='turbo_initial' or energy['brake_thermal_efficiency']!=.32 or energy['lower_heating_value_j_per_kg']!=41.5e6:
            raise ValueError('approved energy pair changed')
    return {'paired_resolutions':2,'exact_historical_receipts':2,'only_initial_fuel_changed':True}


def review(a, plan):
    m = matrix(plan)
    if not a['complete'] or len(a['rows'])!=6 or a['source_matrix_sha256']!=hashlib.sha256(legacy.encoded(m)).hexdigest():
        raise ValueError('incomplete/changed pilot matrix')
    if a['provenance']['identity']['binary_sha256']!=plan['native_binary_sha256']:
        raise ValueError('wrong archive executable')
    for row, item in zip(a['rows'],m):
        if row['case']!=item['case'] or row['data']['case']!=item['case'] or row['binary_sha256']!=plan['native_binary_sha256'] or row['checks']!=legacy.checks(row['data']):
            raise ValueError('native row/checker binding changed')
    bridges = [a['rows'][i]['data']==controls()[i]['data'] for i in range(2)]
    repeats = [a['rows'][i+2]['data']==a['rows'][i+4]['data'] for i in range(2)]
    numeric = [{'id':r['case']['id'], 'errors':source.prefix_checks(r['data'])} for r in a['rows'] if source.prefix_checks(r['data'])]
    summaries = [source.summarize(r) for r in a['rows'][2:4]]
    valid = all(x['outcome']=='finished' and x['remaining_fuel_kg']>=5 and not x['native_checks'] for x in summaries)
    passed = all(bridges+repeats) and not numeric and valid
    return {'schema':'pitgun.era3-energy-pilot-review/v2', 'status':'BOUNDED_TURBO_FUEL_PASS' if passed else 'REFINE',
            'attempts':6, 'historical_replays':2, 'new_distinct_gp':2, 'fresh_repeats':2,
            'completed_gp':sum(r['data']['outcome']['ok'] for r in a['rows']),
            'accepted_laps':sum(len(r['data']['laps']) for r in a['rows']),
            'exact_historical_bridges':bridges, 'exact_repeats':repeats, 'numerical_failures':numeric,
            'pilot_initial_fuel_kg':plan['pilot_fuel_kg'], 'rows':summaries,
            'common_era_charge_selected':False, 'runtime_admitted':False,
            'scope':'Two retained turbo cases with the prior experimental fast015 tire profile. Fuel feasibility only, not shared tire qualification, actual V8 entry, full-era coverage, IA balance or game admission.'}


def main():
    p = argparse.ArgumentParser()
    for key in ['binary','cache','output']:
        p.add_argument('--'+key,type=Path,required=True)
    args = p.parse_args()
    pilot = legacy.load(HERE/'plan-v2.json')
    plan = legacy.load(ROOT/'experiments/energy_supply_screen_v1/plan-v1.json')
    plan['policy'] = plan['policies']['fast015_exchange165']
    plan['retained_files'] = dict(plan['retained_files'])
    for f in list(HERE.glob('*.py'))+[HERE/'ACCEPTANCE.md',HERE/'plan-v2.json',HERE/'results/career-equivalence-v1.json',ROOT/plan['policy']]:
        plan['retained_files'][str(f.relative_to(ROOT))] = legacy.sha(f)
    m = matrix(pilot)
    args.cache.mkdir(parents=True,exist_ok=True)
    with (args.cache.parent/'native-worker.lock').open('a') as lock:
        fcntl.flock(lock,fcntl.LOCK_EX|fcntl.LOCK_NB)
        worker = Worker(args.binary,args.cache/'native',plan)
        if worker.identity['binary_sha256']!=pilot['native_binary_sha256']:
            raise ValueError('wrong frozen executable')
        pre = preflight(worker,pilot,m)
        legacy.write(args.cache/'preflight.json',pre)
        journal = legacy.EraJournal(args.cache/'journal',worker.cache,worker.identity,m)
        progress = legacy.advance_batch(worker,journal,m,args.cache/'progress.json',6,7200.)
        worker.verify()
        if not progress['complete']:
            print(progress,flush=True)
            return
        archive = args.cache/'results.json.gz'
        if not archive.exists():
            journal.export(archive,{'schema':'pitgun.era3-energy-pilot/v2','provenance':worker.pin,'preflight':pre,
                                   'source_matrix_sha256':hashlib.sha256(legacy.encoded(m)).hexdigest()})
        a = legacy.load(archive)
        if a['journal_sha256']!=legacy.sha(journal.path):
            raise ValueError('journal changed')
        result = review(a,pilot)
        if not args.output.exists() or legacy.load(args.output)!=result:
            legacy.write(args.output,result)
        print(json.dumps(result),flush=True)


if __name__=='__main__': main()
