#!/usr/bin/env python3
"""Bounded thermal capacity/exchange screen; unchanged grip and energy equations."""
import argparse
from copy import deepcopy
from functools import cache
import fcntl
import hashlib
import importlib.util
import math
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
spec = importlib.util.spec_from_file_location('thermal_stint_source', ROOT / 'experiments/era3_stop_diagnostic_v1/diagnostic.py')
stop = importlib.util.module_from_spec(spec)
spec.loader.exec_module(stop)
legacy = stop.legacy
CAPACITY = ['surface_capacity_j_per_k', 'carcass_capacity_j_per_k']
EXCHANGE = ['surface_air_idle_conductance_w_per_k', 'surface_air_speed_conductance_w_per_k_mps',
            'carcass_air_conductance_w_per_k', 'surface_road_conductance_w_per_k']


@cache
def source_rows():
    a = legacy.load(ROOT / 'experiments/era3_grip_ablation_v1/results/ablation-v1.json.gz')
    return {r['case']['id']: r for r in a['rows'] if 'direct_grip_ablation' not in r['case']}


def design(plan):
    matrix, labels = [], []
    for policy in plan['policies']:
        for circuit in plan['circuits']:
            for stops in [1, 2, 3]:
                c = deepcopy(source_rows()[f'III/stop-diagnostic-v1/{circuit}/hard{stops}']['case'])
                if policy != 'rolling-heat-065':
                    c['policy_id'] = policy
                    c['id'] = f'III/thermal-transient-v1/{circuit}/hard{stops}/{policy}'
                matrix.append({'case': c, 'fresh': False})
                labels.append({'policy': policy, 'circuit': circuit, 'stops': stops,
                               'reused': policy == 'rolling-heat-065'})
    for circuit, stops, policy in plan['repeats']:
        i = next(i for i, l in enumerate(labels) if (l['circuit'], l['stops'], l['policy']) == (circuit, stops, policy))
        matrix.append(dict(deepcopy(matrix[i]), fresh=True))
        labels.append(dict(labels[i], reused=False))
    if len(matrix) != plan['gp_count'] or sum(l['reused'] for l in labels) != plan['reuse_count']:
        raise ValueError('frozen matrix counts changed')
    return matrix, labels


def expected_compounds(baseline, definition):
    result = deepcopy(baseline['resolved_compounds'])
    for compound in result:
        for k in CAPACITY:
            compound['heat'][k] *= definition['capacity_scale']
        for k in EXCHANGE:
            compound['heat'][k] *= definition['exchange_scale']
    return result


def require_matched(receipt, baseline, definition):
    for key in stop.CONSTANT_RECEIPT + ['request_digest']:
        if key not in ['policy_id', 'policy_digest'] and receipt[key] != baseline[key]:
            raise ValueError('unintended non-thermal change: ' + key)
    if receipt['resolved_compounds'] != expected_compounds(baseline, definition):
        raise ValueError('unintended tire/heat change beyond declared capacity/exchange scaling')


class Router:
    def __init__(self, binary, folder, plan):
        # All policy files are retained in every identity. Only the declared
        # CLI policy path differs; cached case IDs include policy identity.
        self.workers = {name: legacy.Worker(binary, folder,
            dict(plan, policy=definition['path'])) for name, definition in plan['policies'].items()}
        first = next(iter(self.workers.values()))
        self.cache, self.identity, self.pin = first.cache, first.identity, first.pin
        if any(w.identity != self.identity for w in self.workers.values()):
            raise ValueError('policy workers do not share the same source/binary identity')

    def verify(self):
        next(iter(self.workers.values())).verify()

    def execute(self, case, fresh=False, resolve=False):
        return self.workers[case['policy_id']].execute(case, fresh, resolve)


def preflight(worker, plan, matrix, labels):
    imports = []
    for item, label in zip(matrix, labels):
        if item['fresh']:
            continue
        c = item['case']
        old = source_rows()[f'III/stop-diagnostic-v1/{c["circuit"]}/hard{label["stops"]}']
        resolved = worker.execute(c, resolve=True)
        if resolved['returncode'] or not resolved['data'].get('resolved_only'):
            raise ValueError('native policy input failed resolution: ' + c['id'])
        require_matched(resolved['data']['receipt'], old['data']['receipt'], plan['policies'][label['policy']])
        if label['reused']:
            if (old['case'] != c or old['checks'] or old['binary_sha256'] != plan['native_binary_sha256']
                    or resolved['data']['receipt'] != old['data']['receipt']):
                raise ValueError('source control does not bridge exactly')
            imported = dict(old, reuse_provenance={'archive': plan['source_archive'],
                'archive_sha256': plan['retained_files'][plan['source_archive']],
                'source_row_sha256': hashlib.sha256(legacy.encoded(old)).hexdigest()})
            path = worker.cache / legacy.key(c)
            if path.exists() and legacy.load(path) != imported:
                raise ValueError('refusing to replace different control evidence')
            if not path.exists():
                legacy.write(path, imported)
            imports.append(c['id'])
    if len(imports) != plan['reuse_count']:
        raise ValueError('wrong control import count')
    return {'resolved_unique': 54, 'exact_control_input_bridges': len(imports),
            'policy_files': {k: legacy.sha(ROOT / v['path']) for k, v in plan['policies'].items()}}


def thermal_metrics(one, two):
    warmups, tails = [], []
    for row, mode in [(two, 'two_stop'), (one, 'one_stop')]:
        d, c = row['data'], row['case']
        bounds = [0] + c['strategy']['pit_laps'] + [len(d['laps'])]
        for start, end in zip(bounds, bounds[1:]):
            laps = d['laps'][start:end]
            if mode == 'two_stop':
                warmups.append({'starts_lap': start + 1,
                    'initial_c': laps[0]['surface_start_c'],
                    'first_window_relative_lap': next((i + 1 for i, l in enumerate(laps) if l['peak_window_fraction'] > 0), None),
                    'first_lap_end_c': laps[0]['surface_end_c'],
                    'second_lap_mean_temperature_grip': laps[1]['temperature_grip_mean']})
            else:
                last, prior = laps[-3:], laps[-6:-3]
                mean = lambda group, field: sum(l[field] * l['time_s'] for l in group) / sum(l['time_s'] for l in group)
                tails.append({'ends_lap': end, 'surface_mean_c': mean(last, 'surface_mean_c'),
                    'surface_max_c': max(l['surface_max_c'] for l in last),
                    'carcass_mean_c': mean(last, 'carcass_mean_c'),
                    'temperature_grip_mean': mean(last, 'temperature_grip_mean'),
                    'surface_drift_c': mean(last, 'surface_mean_c') - mean(prior, 'surface_mean_c')})
    gates = {
        'cold_mount_preserved': all(w['initial_c'] == 70. for w in warmups),
        'window_by_second_lap': all(w['first_window_relative_lap'] is not None and w['first_window_relative_lap'] <= 2 for w in warmups),
        'second_lap_grip_floor093': all(w['second_lap_mean_temperature_grip'] >= .93 for w in warmups),
        'late_surface_band': all(90. <= t['surface_mean_c'] <= 130. for t in tails),
        'late_surface_peak_ceiling140': all(t['surface_max_c'] <= 140. for t in tails),
        'late_carcass_ceiling145': all(t['carcass_mean_c'] <= 145. for t in tails),
        'late_grip_floor093': all(t['temperature_grip_mean'] >= .93 for t in tails),
        'late_drift_within3C': all(abs(t['surface_drift_c']) <= 3. for t in tails)}
    return {'warmups': warmups, 'tails': tails, 'gates': gates,
            'aspirational_second_lap_grip095': all(w['second_lap_mean_temperature_grip'] >= .95 for w in warmups)}


def review(data):
    plan = data['plan']
    matrix, labels = design(plan)
    rows = data['rows']
    if (not data['complete'] or len(rows) != len(matrix)
            or data['source_matrix_sha256'] != hashlib.sha256(legacy.encoded(matrix)).hexdigest()):
        raise ValueError('incomplete or changed thermal screen')
    for r, m in zip(rows, matrix):
        if (r['case'] != m['case'] or r['data']['case'] != m['case']
                or r['checks'] != legacy.checks(r['data']) or r['binary_sha256'] != plan['native_binary_sha256']):
            raise ValueError('changed row evidence')
    originals = {r['case']['id']: r for r, m in zip(rows, matrix) if not m['fresh']}
    repeats = [r['data'] == originals[r['case']['id']]['data'] for r, m in zip(rows, matrix) if m['fresh']]
    numerical = all(not r['checks'] and r['data']['outcome']['ok'] and
        r['data']['outcome']['final_state']['fuel_mass'] >= plan['minimum_finish_reserve_kg'] for r in rows) and all(repeats)
    profiles, eligible = {}, []
    if numerical:
        for name, definition in plan['policies'].items():
            contexts = []
            for circuit in plan['circuits']:
                group = {l['stops']: r for r, l, m in zip(rows, labels, matrix)
                         if not m['fresh'] and l['policy'] == name and l['circuit'] == circuit}
                contexts.append({'circuit': circuit, **thermal_metrics(group[1], group[2]),
                    'plans': {str(k): stop.summarize(r) for k, r in group.items()},
                    'three_minus_two_s': group[3]['data']['outcome']['time_s'] - group[2]['data']['outcome']['time_s']})
            passed = all(all(c['gates'].values()) for c in contexts)
            profiles[name] = {'screen_pass': passed, 'contexts': contexts}
            if passed and name != 'rolling-heat-065':
                eligible.append(name)
    selected = min(eligible, key=lambda k: (abs(math.log(plan['policies'][k]['capacity_scale']))
        + abs(math.log(plan['policies'][k]['exchange_scale'])), k), default=None)
    return {'schema': 'pitgun.era3-thermal-transient-review/v1', 'complete': True,
        'numerical_pass': numerical, 'attempts': len(rows), 'reused_gp': sum(l['reused'] for l in labels),
        'new_native_gp': sum(not l['reused'] for l in labels),
        'new_native_laps': sum(len(r['data'].get('laps', [])) for r, l in zip(rows, labels) if not l['reused']),
        'exact_repeats': repeats, 'profiles': profiles, 'eligible': eligible, 'selected': selected,
        'status': 'CANDIDATE_FOR_VALIDATION' if selected else 'REFINE',
        'minimum_finish_reserve_kg': min((r['data']['outcome']['final_state']['fuel_mass'] for r in rows if r['data']['outcome']['ok']), default=None),
        'runtime_admitted': False, 'scope': plan['scope']}


def main():
    p = argparse.ArgumentParser()
    for k in ['binary', 'cache', 'output']:
        p.add_argument('--' + k, type=Path, required=True)
    args = p.parse_args();path = HERE / 'plan-v1.json';plan = legacy.load(path)
    plan['retained_files'] = dict(plan['retained_files'])
    for f in list(HERE.glob('*.py')) + [path]:
        plan['retained_files'][str(f.relative_to(ROOT))] = legacy.sha(f)
    matrix, labels = design(plan);args.cache.parent.mkdir(parents=True, exist_ok=True)
    with (args.cache.parent / 'native-worker.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        worker = Router(args.binary, args.cache / 'native', plan)
        if worker.identity['binary_sha256'] != plan['native_binary_sha256']:
            raise ValueError('wrong frozen executable')
        digest = hashlib.sha256(legacy.encoded(matrix)).hexdigest()
        if args.output.exists():
            old = legacy.load(args.output)
            if old['source_matrix_sha256'] != digest or old['provenance']['identity'] != worker.identity:
                raise ValueError('refusing to replace different archive')
        pre = preflight(worker, plan, matrix, labels);legacy.write(args.cache / 'preflight.json', pre)
        journal = legacy.EraJournal(args.cache / 'journal', worker.cache, worker.identity, matrix)
        progress = legacy.advance_batch(worker, journal, matrix, args.cache / 'progress.json', 48, 3600.)
        worker.verify()
        if not progress['complete']:
            print({k: v for k, v in progress.items() if k != 'timings'}, flush=True);return
        if not args.output.exists():
            journal.export(args.output, {'schema': 'pitgun.era3-thermal-transient-screen/v1',
                'plan': legacy.load(path), 'provenance': worker.pin, 'preflight': pre, 'source_matrix_sha256': digest})
        elif legacy.load(args.output)['journal_sha256'] != legacy.sha(journal.path):
            raise ValueError('archive journal differs')
        result = review(legacy.load(args.output));dest = args.output.parent / 'transient-review-v1.json'
        if not dest.exists() or legacy.load(dest) != result:
            legacy.write(dest, result)
        print({k: result[k] for k in ['status', 'numerical_pass', 'new_native_gp', 'eligible', 'selected']}, flush=True)


if __name__ == '__main__': main()
