#!/usr/bin/env python3
"""The optional eighteen GP: nine unchanged rivals and nine joint player setups."""
import argparse
from copy import deepcopy
import fcntl
import hashlib
import importlib.util
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
SEARCH = ROOT/'experiments/early_playable_v1'
spec = importlib.util.spec_from_file_location('joint_search_source', SEARCH/'run.py')
s = importlib.util.module_from_spec(spec)
spec.loader.exec_module(s)
e, legacy = s.e, s.legacy


def rivals():
    plan = legacy.load(SEARCH/'plan-v1.json')
    profile = legacy.load(ROOT/plan['career_profile'])
    ctx = next(c for c in profile['contexts'] if c['era']==1 and c['circuit']=='MONZA')
    return [m['case'] for m in e.group_cases(plan, 1, ctx, 14) if m['role']=='rival']


def matrix():
    field = rivals()
    base = deepcopy(s.baseline('MONZA', 12))
    players = []
    for label, allocation in [('aero', [1, 6, 5, 2]), ('power', [0, 6, 6, 2]), ('chassis', [0, 7, 5, 2])]:
        for gear in [.2, .5, .8]:
            c = deepcopy(base)
            c.update(id=f'early-playable-joint-v1/MONZA/14/{label}-{int(gear*100):03}',
                     effective_budget=14, effective_allocation=allocation, gear=gear)
            players.append(c)
    return [{'case':c, 'fresh':False} for c in field+players]


def review(a, plan):
    m = matrix()
    if not a['complete'] or len(a['rows'])!=18 or a['source_matrix_sha256']!=hashlib.sha256(legacy.encoded(m)).hexdigest():
        raise ValueError('incomplete/changed joint follow-up')
    failures = []
    for row, item in zip(a['rows'], m):
        c, d = item['case'], row['data']
        if row['case']!=c or d['case']!=c or row['binary_sha256']!=plan['binary_sha256']['legacy'] or row['checks']!=legacy.BASE.checks(d):
            raise ValueError('joint native binding drift')
        errors = e.s.prefix_checks(d)+row['checks']
        if not d['outcome']['ok']: errors.append('complete_gp_required')
        if d['receipt']['initial_state']['fuel_mass']!=100: errors.append('initial_fuel_scope')
        if d['laps']:
            if d['laps'][-1]['fuel_after_lap_kg']<5: errors.append('reserve_below_5kg')
            peak = max(l['engine_max_c'] for l in d['laps'])
            if peak>150 or (c['effective_allocation'][3]>=2 and peak>135): errors.append('engine_thermal_gate')
        if errors: failures.append({'id':c['id'], 'errors':errors})
    rival_times = [r['data']['outcome'].get('time_s') for r in a['rows'][:9]]
    candidates = []
    for row in a['rows'][9:]:
        t = row['data']['outcome'].get('time_s')
        candidates.append({'recipe':row['case']['id'].split('/')[-1], 'case':row['case'], 'time_s':t,
                           'gap_best_rival_s':t-min(rival_times) if t is not None and all(x is not None for x in rival_times) else None,
                           'rank':1+sum(x<t for x in rival_times) if t is not None and all(x is not None for x in rival_times) else None})
    good = [c for c in candidates if c['time_s'] is not None]
    best = min(good, key=lambda c:c['time_s']) if good else None
    return {'schema':'pitgun.early-playable-joint-review/v1',
            'status':'PLAYER_WIN_FOUND' if best and best['rank']==1 and not failures else 'REFINE',
            'attempts':18, 'completed_gp':sum(r['data']['outcome']['ok'] for r in a['rows']), 'failures':failures,
            'groups':[{'circuit':'MONZA', 'budget':14, 'best':best, 'candidates':candidates}],
            'runtime_admitted':False, 'rival_preparations_changed':False,
            'scope':'Optional18: unchanged catalog nine plus joint player allocation/gear search at an affordable HQ budget. Original48 remain REFINE.'}


def main():
    p = argparse.ArgumentParser()
    for name in ['binary', 'cache', 'output', 'search-archive', 'search-review']:
        p.add_argument('--'+name, type=Path, required=True)
    args = p.parse_args()
    plan = legacy.load(SEARCH/'plan-v1.json')
    before = (legacy.sha(args.search_archive), legacy.sha(args.search_review))
    original = s.review(legacy.load(args.search_archive), plan)
    if original!=legacy.load(args.search_review) or original['status']!='REFINE' or original['failures']:
        raise ValueError('follow-up requires the valid completed no-win search')
    plan['retained_files'] = dict(plan['retained_files'])
    for f in list(HERE.glob('*.py'))+list(SEARCH.glob('*.py'))+[HERE/'JOINT_FOLLOWUP.md', HERE/'reachable-budgets-v1.json', SEARCH/'plan-v1.json']:
        plan['retained_files'][str(f.relative_to(ROOT))] = legacy.sha(f)
    args.cache.mkdir(parents=True, exist_ok=True)
    with (args.cache.parent/'native-worker.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX|fcntl.LOCK_NB)
        worker = e.Worker(args.binary, args.cache/'native', plan)
        if worker.identity['binary_sha256']!=plan['binary_sha256']['legacy']: raise ValueError('wrong frozen executable')
        m = matrix()
        for item in m:
            d = worker.execute(item['case'], resolve=True)['data']
            if not d.get('resolved_only') or d['receipt']['initial_state']['fuel_mass']!=100: raise ValueError('joint resolution failed')
        j = legacy.Journal(args.cache/'journal', worker.cache, worker.identity, m)
        progress = legacy.advance_batch(worker, j, m, args.cache/'progress.json', 18, 7200.)
        worker.verify()
        if before!=(legacy.sha(args.search_archive), legacy.sha(args.search_review)): raise ValueError('initial search changed')
        if not progress['complete']:
            print(progress, flush=True)
            return
        out = args.cache/'results.json.gz'
        if not out.exists():
            j.export(out, {'schema':'pitgun.early-playable-joint-results/v1', 'provenance':worker.pin,
                           'source_matrix_sha256':hashlib.sha256(legacy.encoded(m)).hexdigest(),
                           'initial_search_sha256':before[0], 'initial_review_sha256':before[1]})
        a = legacy.load(out)
        if a['journal_sha256']!=legacy.sha(j.path): raise ValueError('joint journal changed')
        result = review(a, plan)
        legacy.write(args.output, result)
        print({k:result[k] for k in ['status', 'attempts', 'completed_gp', 'failures', 'groups']}, flush=True)


if __name__=='__main__': main()
