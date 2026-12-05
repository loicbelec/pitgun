#!/usr/bin/env python3
"""Matched actual-exit stint diagnostic; unchanged native model and fixed field."""
import argparse
from copy import deepcopy
from functools import cache
import fcntl
import hashlib
import importlib.util
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
spec = importlib.util.spec_from_file_location('era3_stop_legacy', ROOT / 'experiments/era3_joint_preparation_v1/run.py')
legacy = importlib.util.module_from_spec(spec)
spec.loader.exec_module(legacy)


@cache
def source_rows():
    archive = legacy.load(ROOT / 'experiments/joint_era3_preparation_v1/results/campaign-v1.json.gz')
    return {r['case']['id']: r for r in archive['rows'] if r['case']['kind'] == 'career'
            and r['case']['fixture_id'].endswith('-exit')
            and r['case']['id'].endswith(('/career-exit-balanced', '/career-exit-three_stop'))}


def strategy(laps, recipe):
    if recipe == 'two_hmh':
        bounds, tires = [0, laps // 4, 3 * laps // 4, laps], ['hard', 'medium', 'hard']
    elif recipe == 'two_smh':
        bounds, tires = [0, laps // 3, 2 * laps // 3, laps], ['soft', 'medium', 'hard']
    else:
        stops = int(recipe[-1])
        bounds = [i * laps // (stops + 1) for i in range(stops + 2)]
        tires = ['hard'] * (stops + 1)
    return {'stints': [{'tire_id': t, 'laps': b - a}
                       for t, a, b in zip(tires, bounds, bounds[1:])], 'pit_laps': bounds[1:-1]}


def design(plan):
    old = source_rows()
    matrix, labels = [], []
    for ctx in plan['contexts']:
        circuit = ctx['circuit']
        for recipe, suffix in [('one_hm', 'balanced'), ('three_hmhm', 'three_stop')]:
            c = deepcopy(old[f'III/joint-v1/{circuit}/43/balanced_reference/career-exit-{suffix}']['case'])
            matrix.append({'case': c, 'fresh': False})
            labels.append({'recipe': recipe, 'reused': True, 'competitive_reference': recipe == 'one_hm'})
        base = matrix[-2]['case']
        for recipe in ['two_hmh', 'two_smh', 'hard1', 'hard2', 'hard3']:
            c = deepcopy(base)
            c['id'] = f'III/stop-diagnostic-v1/{circuit}/{recipe}'
            c['strategy'] = strategy(ctx['laps'], recipe)
            matrix.append({'case': c, 'fresh': False})
            labels.append({'recipe': recipe, 'reused': False, 'competitive_reference': recipe.startswith('two_')})
    for circuit, recipe in plan['repeats']:
        i = next(i for i, (m, label) in enumerate(zip(matrix, labels))
                 if m['case']['circuit'] == circuit and label['recipe'] == recipe)
        matrix.append(dict(deepcopy(matrix[i]), fresh=True))
        labels.append(dict(labels[i], reused=False))
    if len(matrix) != plan['gp_count'] or sum(x['reused'] for x in labels) != plan['reuse_count']:
        raise ValueError('matrix count changed')
    return matrix, labels


CONSTANT_RECEIPT = ['policy_id', 'policy_digest', 'laps', 'budget', 'spent_budget',
    'unused_budget', 'fixture_available_effective_budget', 'kind', 'actor', 'bonus_offsets',
    'points', 'fixture_id', 'fixture_digest', 'components', 'driver', 'initial_state',
    'engine', 'mechanical', 'pit_loss_s']


def require_matched(receipt, baseline):
    for k in CONSTANT_RECEIPT:
        if receipt[k] != baseline[k]:
            raise ValueError('non-strategy physical receipt changed: ' + k)


def preflight(worker, plan, matrix, labels):
    old = source_rows()
    baselines, imports = {}, []
    for item, label in zip(matrix, labels):
        if item['fresh']:
            continue
        case = item['case']
        row = worker.execute(case, resolve=True)
        if row['returncode'] or not row['data'].get('resolved_only'):
            raise ValueError('native input resolution failed: ' + case['id'])
        receipt = row['data']['receipt']
        base = baselines.setdefault(case['circuit'], receipt)
        require_matched(receipt, base)
        if label['reused']:
            prior = old[case['id']]
            if (prior['case'] != case or prior['checks'] or prior['binary_sha256'] != plan['native_binary_sha256']
                    or prior['data']['receipt']['physical_input_digest'] != receipt['physical_input_digest']):
                raise ValueError('historical native input does not bridge')
            imported = dict(prior, reuse_provenance={'archive': plan['source_archive'],
                'archive_sha256': plan['retained_files'][plan['source_archive']],
                'source_row_sha256': hashlib.sha256(legacy.encoded(prior)).hexdigest()})
            path = worker.cache / legacy.key(case)
            if path.exists() and legacy.load(path) != imported:
                raise ValueError('refusing to replace different imported evidence')
            if not path.exists():
                legacy.write(path, imported)
            imports.append(case['id'])
    if len(imports) != plan['reuse_count']:
        raise ValueError('reuse count changed')
    return {'unique_resolved': sum(not m['fresh'] for m in matrix),
            'matched_circuits': len(baselines), 'reused_gp': len(imports)}


def summarize(row):
    d, c = row['data'], row['case']
    out = d['outcome']
    if not out['ok']:
        return {'case_id': c['id'], 'ok': False, 'error': out.get('error'), 'checks': row['checks']}
    laps = d['laps']
    drive = sum(l['time_s'] for l in laps)
    weighted = lambda k: sum(l[k] * l['time_s'] for l in laps) / drive
    return {'case_id': c['id'], 'ok': True, 'time_s': out['time_s'],
        'drive_s': out['drive_time_s'], 'service_s': out['service_time_s'],
        'finish_fuel_kg': out['final_state']['fuel_mass'],
        'minimum_wear_grip': min(l['wear_grip_end'] for l in laps),
        'mean_wear_grip': weighted('wear_grip_mean'),
        'mean_temperature_grip': weighted('temperature_grip_mean'),
        'mean_surface_c': weighted('surface_mean_c'),
        'hot_fraction': weighted('hot_fraction'), 'cold_fraction': weighted('cold_fraction'),
        'near_full_wear_laps': sum(l['wear_end'] >= .95 for l in laps),
        'derated_s': sum(l['derated_time_s'] for l in laps),
        'minimum_engine_power': min(l['minimum_power_fraction'] for l in laps),
        'stints': [{
            'compound': s['tire_id'], 'laps': s['laps'],
            'end_wear': laps[end - 1]['wear_end'],
            'end_wear_grip': laps[end - 1]['wear_grip_end']}
            for s, end in zip(c['strategy']['stints'],
                [sum(s['laps'] for s in c['strategy']['stints'][:i + 1])
                 for i in range(len(c['strategy']['stints']))])]}


def review(data):
    plan = data['plan']
    matrix, labels = design(plan)
    rows = data['rows']
    if (not data['complete'] or len(rows) != len(matrix)
            or data['source_matrix_sha256'] != hashlib.sha256(legacy.encoded(matrix)).hexdigest()):
        raise ValueError('incomplete or changed matrix')
    for r, m in zip(rows, matrix):
        if (r['case'] != m['case'] or r['data']['case'] != m['case']
                or r['checks'] != legacy.checks(r['data']) or r['binary_sha256'] != plan['native_binary_sha256']):
            raise ValueError('changed row evidence')
    original = {r['case']['id']: r for r, m in zip(rows, matrix) if not m['fresh']}
    repeats = [{'id': r['case']['id'], 'exact': r['data'] == original[r['case']['id']]['data']}
               for r, m in zip(rows, matrix) if m['fresh']]
    numerical = all(not r['checks'] and r['data']['outcome']['ok'] and
        r['data']['outcome']['final_state']['fuel_mass'] >= plan['minimum_finish_reserve_kg'] for r in rows)
    numerical &= all(r['exact'] for r in repeats)
    field = legacy.load(ROOT / plan['field_review'])['comparisons']
    contexts = []
    if numerical:
        for ctx in plan['contexts']:
            circuit = ctx['circuit']
            recipes = {label['recipe']: summarize(row) for row, item, label in zip(rows, matrix, labels)
                       if not item['fresh'] and row['case']['circuit'] == circuit}
            ai = next(f['field'] for f in field if f['circuit'] == circuit and f['budget'] == 43)
            for label in ['one_hm', 'two_hmh', 'two_smh', 'three_hmhm']:
                p = recipes[label]
                p['rank_vs_retained_field'] = 1 + sum(r['time_s'] < p['time_s'] for r in ai.values())
            best_two = min(['two_hmh', 'two_smh'], key=lambda k: recipes[k]['time_s'])
            contexts.append({'circuit': circuit, 'recipes': recipes, 'best_sampled_two': best_two,
                'three_minus_best_two_s': recipes['three_hmhm']['time_s'] - recipes[best_two]['time_s'],
                'hard3_minus_hard2_s': recipes['hard3']['time_s'] - recipes['hard2']['time_s']})
    broad = numerical and sum(c['three_minus_best_two_s'] < 0 for c in contexts) >= plan['broad_pressure_contexts']
    isolated = numerical and sum(c['hard3_minus_hard2_s'] < 0 for c in contexts) >= plan['broad_pressure_contexts']
    return {'schema': 'pitgun.era3-stop-diagnostic-review/v1', 'complete': True,
        'numerical_pass': numerical, 'status': 'INVESTIGATE_MODEL' if broad and isolated else 'REVIEW_PREPARATION' if numerical else 'NUMERICAL_REFINE',
        'attempts': len(rows), 'reused_gp': sum(x['reused'] for x in labels),
        'new_native_gp': sum(not x['reused'] for x in labels),
        'new_native_laps': sum(len(r['data'].get('laps', [])) for r, l in zip(rows, labels) if not l['reused']),
        'minimum_finish_reserve_kg': min((r['data']['outcome']['final_state']['fuel_mass']
            for r in rows if r['data']['outcome']['ok']), default=None),
        'failures': [{'id': r['case']['id'], 'checks': r['checks']} for r in rows if r['checks']],
        'repeats': repeats, 'contexts': contexts, 'broad_mixed_three_stop_pressure': broad,
        'broad_same_hard_stop_pressure': isolated, 'runtime_admitted': False,
        'scope': 'Matched fixed exit preparation, opened seed, authored stint fractions; diagnostic single-compound plans are not game-legal. No global strategy optimum or physical validation/admission claim.'}


def main():
    p = argparse.ArgumentParser()
    for k in ['binary', 'cache', 'output']:
        p.add_argument('--' + k, type=Path, required=True)
    args = p.parse_args()
    path = HERE / 'plan-v1.json'
    plan = legacy.load(path)
    plan['retained_files'] = dict(plan['retained_files'])
    for f in list(HERE.glob('*.py')) + [path]:
        plan['retained_files'][str(f.relative_to(ROOT))] = legacy.sha(f)
    matrix, labels = design(plan)
    args.cache.parent.mkdir(parents=True, exist_ok=True)
    with (args.cache.parent / 'native-worker.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        worker = legacy.Worker(args.binary, args.cache / 'native', plan)
        if worker.identity['binary_sha256'] != plan['native_binary_sha256']:
            raise ValueError('wrong frozen native executable')
        digest = hashlib.sha256(legacy.encoded(matrix)).hexdigest()
        if args.output.exists():
            old = legacy.load(args.output)
            if old['source_matrix_sha256'] != digest or old['provenance']['identity'] != worker.identity:
                raise ValueError('refusing to replace another archive')
        pre = preflight(worker, plan, matrix, labels)
        legacy.write(args.cache / 'preflight.json', pre)
        journal = legacy.EraJournal(args.cache / 'journal', worker.cache, worker.identity, matrix)
        progress = legacy.advance_batch(worker, journal, matrix, args.cache / 'progress.json', 64, 3600.)
        worker.verify()
        if not progress['complete']:
            print({k: v for k, v in progress.items() if k != 'timings'}, flush=True)
            return
        if not args.output.exists():
            journal.export(args.output, {'schema': 'pitgun.era3-stop-diagnostic/v1', 'plan': legacy.load(path),
                'provenance': worker.pin, 'preflight': pre, 'source_matrix_sha256': digest})
        elif legacy.load(args.output)['journal_sha256'] != legacy.sha(journal.path):
            raise ValueError('archive journal changed')
        result = review(legacy.load(args.output))
        dest = args.output.parent / 'stop-review-v1.json'
        if not dest.exists() or legacy.load(dest) != result:
            legacy.write(dest, result)
        print({k: result[k] for k in ['status', 'numerical_pass', 'attempts', 'new_native_gp',
            'broad_mixed_three_stop_pressure', 'broad_same_hard_stop_pressure']}, flush=True)


if __name__ == '__main__':
    main()
