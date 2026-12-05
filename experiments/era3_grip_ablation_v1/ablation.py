#!/usr/bin/env python3
"""Three-circuit factorial direct-grip intervention; all runs physically re-solved."""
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
spec = importlib.util.spec_from_file_location('matched_stop_source', ROOT / 'experiments/era3_stop_diagnostic_v1/diagnostic.py')
stop = importlib.util.module_from_spec(spec)
spec.loader.exec_module(stop)
legacy = stop.legacy
MODES = ['no_temperature_grip', 'no_wear_grip', 'no_direct_grip_loss']


@cache
def source_rows():
    a = legacy.load(ROOT / 'experiments/era3_stop_diagnostic_v1/results/diagnostic-v1.json.gz')
    return {r['case']['id']: r for r in a['rows'] if not r['case'].get('direct_grip_ablation')
            and r['case']['circuit'] in ['BARCELONA', 'MONZA', 'MONACO']
            and r['case']['id'].endswith(('/hard1', '/hard2', '/hard3'))}


def design(plan):
    originals = source_rows()
    matrix, labels = [], []
    # Recompute all nine controls first with the new diagnostic executable.
    for mode in ['control'] + MODES:
        for circuit in plan['circuits']:
            for stops in [1, 2, 3]:
                old = originals[f'III/stop-diagnostic-v1/{circuit}/hard{stops}']['case']
                c = deepcopy(old)
                if mode != 'control':
                    c['id'] = f'III/grip-ablation-v1/{circuit}/hard{stops}/{mode}'
                    c['direct_grip_ablation'] = mode
                matrix.append({'case': c, 'fresh': False})
                labels.append({'circuit': circuit, 'stops': stops, 'mode': mode})
    for circuit, stops, mode in plan['repeats']:
        i = next(i for i, l in enumerate(labels) if (l['circuit'], l['stops'], l['mode']) == (circuit, stops, mode))
        matrix.append(dict(deepcopy(matrix[i]), fresh=True))
        labels.append(deepcopy(labels[i]))
    if len(matrix) != plan['gp_count']:
        raise ValueError('matrix count differs')
    return matrix, labels


def expected_tire(tire, mode):
    t = deepcopy(tire)
    if mode in ['no_temperature_grip', 'no_direct_grip_loss']:
        t['temp_min_k'] = 1.
    if mode in ['no_wear_grip', 'no_direct_grip_loss']:
        t['wear_grip_curve'] = {'model': 'progressive_v1', 'linear_loss': 0., 'late_life_loss': 0., 'late_life_power': 4}
    return t


def require_intervention(case, receipt, baseline):
    stop.require_matched(receipt, baseline)
    if receipt['request_digest'] != baseline['request_digest']:
        raise ValueError('pre-intervention prepared request changed')
    mode = case.get('direct_grip_ablation', 'control')
    compounds = deepcopy(baseline['resolved_compounds'])
    for c in compounds:
        c['tire'] = expected_tire(c['tire'], mode)
    if compounds != receipt['resolved_compounds']:
        raise ValueError('thermal/compound input changed beyond direct grip intervention')
    if mode == 'control':
        if receipt != baseline:
            raise ValueError('control physical receipt does not bridge exactly')
        return
    diag = receipt['direct_grip_ablation']
    if diag['schema'] != 'pitgun.diagnostic-direct-grip-ablation/v1' or diag['mode'] != mode:
        raise ValueError('missing/wrong diagnostic intervention binding')
    policy = legacy.load(ROOT / 'experiments/thermal_balance_sensitivity_v1/rolling-heat-065.json')
    hard_mu = policy['performance']['compounds']['hard']['mu_scale']
    candidates = [c['tire'] for c in compounds if c['tire']['mu_scale'] == hard_mu]
    if len(candidates) != 1:
        raise ValueError('ambiguous hard compound identity')
    hard = candidates[0]
    if diag['initial_tire'] != hard or diag['pit_tires'] != [hard] * len(case['strategy']['pit_laps']):
        raise ValueError('intervention did not cover initial and replacement tires')
    if receipt['physical_input_digest'] == baseline['physical_input_digest']:
        raise ValueError('intervention did not change resolved physical input')


class Worker(legacy.Worker):
    def execute(self, case, fresh=False, resolve=False):
        row = super().execute(case, fresh, resolve)
        if not resolve and 'direct_grip_ablation' not in case:
            if row['data'] != source_rows()[case['id']]['data']:
                raise ValueError('control entire-data bridge failed; stop before interventions')
        return row


def preflight(worker, matrix):
    for item in matrix:
        if item['fresh']:
            continue
        c = item['case']
        r = worker.execute(c, resolve=True)
        if r['returncode'] or not r['data'].get('resolved_only'):
            raise ValueError('native resolution failed: ' + c['id'])
        old = source_rows()[f'III/stop-diagnostic-v1/{c["circuit"]}/hard{len(c["strategy"]["pit_laps"])}']
        require_intervention(c, r['data']['receipt'], old['data']['receipt'])
    return {'unique_resolved': 36, 'control_input_bridges': 9, 'explicit_interventions': 27}


def review(data):
    plan = data['plan']
    matrix, labels = design(plan)
    if (not data['complete'] or len(data['rows']) != len(matrix)
            or data['source_matrix_sha256'] != hashlib.sha256(legacy.encoded(matrix)).hexdigest()):
        raise ValueError('partial or changed intervention matrix')
    rows = data['rows']
    for r, m in zip(rows, matrix):
        if (r['case'] != m['case'] or r['data']['case'] != m['case']
                or r['binary_sha256'] != plan['native_binary_sha256']
                or r['checks'] != legacy.checks(r['data'])):
            raise ValueError('changed native evidence')
    original = {r['case']['id']: r for r, m in zip(rows, matrix) if not m['fresh']}
    repeats = [r['data'] == original[r['case']['id']]['data'] for r, m in zip(rows, matrix) if m['fresh']]
    bridges = [r['data'] == source_rows()[r['case']['id']]['data'] for r, l, m in zip(rows, labels, matrix)
               if l['mode'] == 'control' and not m['fresh']]
    numerical = all(not r['checks'] and r['data']['outcome']['ok'] and
        r['data']['outcome']['final_state']['fuel_mass'] >= plan['minimum_finish_reserve_kg'] for r in rows)
    numerical &= all(bridges) and all(repeats)
    contexts, factor_checks = [], []
    if numerical:
        for circuit in plan['circuits']:
            modes = {}
            for mode in ['control'] + MODES:
                group = {str(l['stops']): stop.summarize(r) for r, l, m in zip(rows, labels, matrix)
                         if not m['fresh'] and l['circuit'] == circuit and l['mode'] == mode}
                for p in group.values():
                    if mode in ['no_temperature_grip', 'no_direct_grip_loss']:
                        factor_checks.append(p['mean_temperature_grip'] == 1.)
                    if mode in ['no_wear_grip', 'no_direct_grip_loss']:
                        factor_checks.append(p['mean_wear_grip'] == 1. and p['minimum_wear_grip'] == 1.)
                modes[mode] = {'stops': group, 'three_minus_two_s': group['3']['time_s'] - group['2']['time_s'],
                    'best_sampled_stops': min(group, key=lambda k: group[k]['time_s'])}
            # This is a factorial contrast of whole re-solved races, not an
            # additive attribution of telemetry samples or a real-world parameter.
            d = {k: v['three_minus_two_s'] for k, v in modes.items()}
            interaction = d['control'] - d['no_temperature_grip'] - d['no_wear_grip'] + d['no_direct_grip_loss']
            contexts.append({'circuit': circuit, 'modes': modes, 'factorial_interaction_s': interaction})
    numerical &= all(factor_checks)
    return {'schema': 'pitgun.era3-direct-grip-ablation-review/v1', 'complete': True,
        'numerical_pass': numerical, 'attempts': len(rows),
        'completed_gp': sum(r['data']['outcome']['ok'] for r in rows),
        'laps': sum(len(r['data'].get('laps', [])) for r in rows),
        'minimum_finish_reserve_kg': min((r['data']['outcome']['final_state']['fuel_mass'] for r in rows if r['data']['outcome']['ok']), default=None),
        'full_control_bridges': bridges, 'exact_repeats': repeats,
        'neutral_factors_exact': all(factor_checks),
        'failures': [{'id': r['case']['id'], 'checks': r['checks']} for r in rows if r['checks']],
        'contexts': contexts, 'runtime_admitted': False,
        'scope': 'Three circuits, hard-only diagnostic plans, opened seed and fixed exit preparation. Direct performance interventions only; thermal work/wear integration remains active and trajectories are re-solved. No corrected parameter or production policy.'}


def main():
    p = argparse.ArgumentParser()
    for k in ['binary', 'cache', 'output']:
        p.add_argument('--' + k, required=True, type=Path)
    args = p.parse_args()
    path = HERE / 'plan-v1.json'
    plan = legacy.load(path)
    plan['retained_files'] = dict(plan['retained_files'])
    for f in list(HERE.glob('*.py')) + [path]:
        plan['retained_files'][str(f.relative_to(ROOT))] = legacy.sha(f)
    matrix, _ = design(plan)
    args.cache.parent.mkdir(parents=True, exist_ok=True)
    with (args.cache.parent / 'native-worker.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        worker = Worker(args.binary, args.cache / 'native', plan)
        if worker.identity['binary_sha256'] != plan['native_binary_sha256']:
            raise ValueError('wrong diagnostic executable')
        digest = hashlib.sha256(legacy.encoded(matrix)).hexdigest()
        if args.output.exists():
            old = legacy.load(args.output)
            if old['source_matrix_sha256'] != digest or old['provenance']['identity'] != worker.identity:
                raise ValueError('cannot overwrite another archive')
        pre = preflight(worker, matrix)
        legacy.write(args.cache / 'preflight.json', pre)
        journal = legacy.EraJournal(args.cache / 'journal', worker.cache, worker.identity, matrix)
        progress = legacy.advance_batch(worker, journal, matrix, args.cache / 'progress.json', 39, 1800.)
        worker.verify()
        if not progress['complete']:
            print({k: v for k, v in progress.items() if k != 'timings'}, flush=True)
            return
        if not args.output.exists():
            journal.export(args.output, {'schema': 'pitgun.era3-direct-grip-ablation/v1', 'plan': legacy.load(path),
                'provenance': worker.pin, 'preflight': pre, 'source_matrix_sha256': digest})
        elif legacy.load(args.output)['journal_sha256'] != legacy.sha(journal.path):
            raise ValueError('archive journal changed')
        result = review(legacy.load(args.output))
        dest = args.output.parent / 'grip-review-v1.json'
        if not dest.exists() or legacy.load(dest) != result:
            legacy.write(dest, result)
        print({k: result[k] for k in ['numerical_pass', 'attempts', 'completed_gp', 'full_control_bridges',
            'exact_repeats', 'neutral_factors_exact']}, flush=True)


if __name__ == '__main__':
    main()
