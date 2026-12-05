#!/usr/bin/env python3
"""Qualify read-only lap observations against retained whole native controls."""
import argparse
from copy import deepcopy
from functools import cache
import fcntl
import hashlib
import importlib.util
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
spec = importlib.util.spec_from_file_location('observation_range', ROOT / 'experiments/thermal_operating_range_v1/run.py')
r = importlib.util.module_from_spec(spec)
spec.loader.exec_module(r)
v, legacy = r.v, r.legacy


@cache
def source_rows(era):
    data = legacy.load(ROOT / f'experiments/thermal_operating_range_v1/results/era{era}-v1.json.gz')
    return {row['case']['policy_id']: row for row in data['rows']}


def design(plan, era):
    matrix = []
    for policy in plan['policies']:
        c = deepcopy(source_rows(era)[policy]['case'])
        matrix.append({'case': c, 'fresh': False})
        c = deepcopy(c); c['observe_heat_v1'] = True
        matrix.append({'case': c, 'fresh': False})
    matrix.append(dict(deepcopy(matrix[-1]), fresh=True))
    if len(matrix) != 5 or matrix[-1]['case']['policy_id'] != 'fast015_exchange165':
        raise ValueError('frozen observation bridge changed')
    return matrix


def without_observation(data):
    data = deepcopy(data)
    data['case'].pop('observe_heat_v1', None)
    for lap in data.get('laps', []):
        lap.pop('heat_observation_v1', None)
    return data


def preflight(worker, matrix, era):
    receipts = {}
    for item in matrix:
        if item['fresh']:
            continue
        c = item['case']; row = worker.execute(c, resolve=True)
        if row['returncode'] or not row['data'].get('resolved_only'):
            raise ValueError('observation input resolution failed')
        receipt = row['data']['receipt']; reference = source_rows(era)[c['policy_id']]['data']['receipt']
        if receipt != reference:
            raise ValueError('observer changed resolved physical input')
        receipts[c['policy_id']] = receipt['physical_input_digest']
    return {'exact_retained_physical_input_bridges': len(matrix)-1,
            'physical_digests': receipts}


def observation_errors(lap):
    o = lap['heat_observation_v1']; ledger = lap['thermal_ledger']; errors = []
    for key, reference in [('partition_minus_generated_ledger', ledger['tire_generated_heat_j'])]:
        if abs(o['source_partition_from_accepted_ledger_j'][key]) > 1e-10 * max(1., abs(reference)):
            errors.append('source_partition')
    if abs(o['accepted_shaft_work_minus_thermal_ledger_j']) > 1e-10 * max(1., abs(ledger['engine_shaft_work_j'])):
        errors.append('shaft_work')
    for key, field in [('air', 'tire_air_exchange_signed_j'), ('road', 'tire_road_exchange_signed_j')]:
        if abs(o['estimate_minus_accepted_ledger_j'][key]) > .02 * max(1., abs(ledger[field])):
            errors.append(key + '_estimation')
    if abs(o['duration_s']-lap['time_s']) > 1e-7 * max(1., lap['time_s']):
        errors.append('duration')
    return errors


def summarize(row):
    laps = row['data']['laps'][14:17]
    duration = sum(l['heat_observation_v1']['duration_s'] for l in laps)
    weighted = lambda key: sum(l['heat_observation_v1'][key] * l['heat_observation_v1']['duration_s'] for l in laps)/duration
    return {'lap_window': [l['lap'] for l in laps],
        'speed_kmh': 3.6 * weighted('contact_speed_time_mean_mps'),
        'aggregate_normal_load_mean_n': weighted('aggregate_normal_load_time_mean_n'),
        'engine_shaft_kw': weighted('accepted_mean_engine_shaft_w')/1000.,
        'engine_available_kw': weighted('accepted_mean_engine_available_w')/1000.,
        'source_mean_kw': {key: sum(l['heat_observation_v1']['source_partition_from_accepted_ledger_j'][key] for l in laps)/duration/1000.
            for key in ['rolling_to_tire', 'deformation_to_tire', 'surface', 'carcass']},
        'estimated_exchange_mean_kw': {key: sum(l['heat_observation_v1']['estimated_exchange_j'][key] for l in laps)/duration/1000.
            for key in ['surface_to_air', 'carcass_to_air', 'surface_to_road', 'surface_to_carcass']}}


def review(archives, plan):
    if set(archives) != {1, 2, 3}:
        raise ValueError('all three observation eras required')
    bridges, enabled_matches, repeats, failures, scenarios = [], [], [], [], []
    residual_max = {'air': 0., 'road': 0.}
    for era, data in archives.items():
        matrix = design(plan, era); binary = plan['binary_sha256']['3' if era == 3 else 'legacy']
        if (not data['complete'] or len(data['rows']) != 5 or
                data['source_matrix_sha256'] != hashlib.sha256(legacy.encoded(matrix)).hexdigest() or
                data['provenance']['identity']['binary_sha256'] != binary):
            raise ValueError('partial/changed observation archive')
        defaults, enabled = {}, {}
        for row, item in zip(data['rows'], matrix):
            c = item['case']
            if (row['case'] != c or row['data']['case'] != c or row['binary_sha256'] != binary or
                    row['checks'] != v.checks(row['data'], era)):
                raise ValueError('observation native binding changed')
            if row['checks']:
                failures.append({'id': c['id'], 'checks': row['checks']})
            if item['fresh']:
                repeats.append(row['data'] == enabled[c['policy_id']]['data'])
            elif c.get('observe_heat_v1'):
                enabled[c['policy_id']] = row
            else:
                defaults[c['policy_id']] = row
                bridges.append(row['data'] == source_rows(era)[c['policy_id']]['data'])
        for policy, row in enabled.items():
            enabled_matches.append(without_observation(row['data']) == defaults[policy]['data'])
            for lap in row['data'].get('laps', []):
                errors = observation_errors(lap)
                if errors:
                    failures.append({'era': era, 'policy': policy, 'lap': lap['lap'], 'checks': errors})
                for key, field in [('air', 'tire_air_exchange_signed_j'), ('road', 'tire_road_exchange_signed_j')]:
                    relative = abs(lap['heat_observation_v1']['estimate_minus_accepted_ledger_j'][key])/max(1., abs(lap['thermal_ledger'][field]))
                    residual_max[key] = max(residual_max[key], relative)
            if len(row['data'].get('laps', [])) >= 17:
                scenarios.append({'era': era, 'policy': policy, **summarize(row)})
    passed = not failures and all(bridges+enabled_matches+repeats)
    return {'schema': 'pitgun.thermal-observability-review/v1', 'status': 'OBSERVABILITY_VALIDATED' if passed else 'REFINE',
        'native_attempts': sum(len(d['rows']) for d in archives.values()),
        'completed_gp': sum(row['data']['outcome']['ok'] for d in archives.values() for row in d['rows']),
        'accepted_laps': sum(len(row['data'].get('laps', [])) for d in archives.values() for row in d['rows']),
        'exact_retained_default_data_bridges': bridges, 'exact_observer_no_effect_matches': enabled_matches,
        'exact_repeats': repeats, 'failures': failures, 'maximum_relative_exchange_estimation_error': residual_max,
        'scenarios': scenarios, 'runtime_admitted': False, 'physical_equations_changed': False}


def main():
    p = argparse.ArgumentParser()
    for key in ['legacy-binary', 'era3-binary', 'cache', 'output']:
        p.add_argument('--' + key, type=Path, required=True)
    args = p.parse_args(); path = HERE/'plan-v1.json'; plan = legacy.load(path)
    plan['retained_files'] = dict(plan['retained_files'])
    for f in list(HERE.glob('*.py')) + [path, HERE/'ACCEPTANCE.md']:
        plan['retained_files'][str(f.relative_to(ROOT))] = legacy.sha(f)
    args.cache.parent.mkdir(parents=True, exist_ok=True); archives = {}
    with (args.cache.parent/'native-worker.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        for era in [1, 2, 3]:
            folder = args.cache/f'era{era}'; matrix = design(plan, era)
            binary = args.era3_binary if era == 3 else args.legacy_binary
            worker = v.Router(binary, folder/'native', plan, era)
            if worker.identity['binary_sha256'] != plan['binary_sha256']['3' if era == 3 else 'legacy']:
                raise ValueError('unregistered observer executable')
            digest = hashlib.sha256(legacy.encoded(matrix)).hexdigest(); output = folder/'results.json.gz'
            if output.exists():
                old = legacy.load(output)
                if old['source_matrix_sha256'] != digest or old['provenance']['identity'] != worker.identity:
                    raise ValueError('different completed observation archive')
            pre = preflight(worker, matrix, era)
            cls = legacy.EraJournal if era == 3 else legacy.Journal
            journal = cls(folder/'journal', worker.cache, worker.identity, matrix)
            progress = legacy.advance_batch(worker, journal, matrix, folder/'progress.json', 5, 1800.)
            worker.verify()
            if not progress['complete']:
                print(progress, flush=True); return
            if not output.exists():
                journal.export(output, {'schema': 'pitgun.thermal-observability-era/v1', 'era': era,
                    'plan': legacy.load(path), 'provenance': worker.pin, 'preflight': pre, 'source_matrix_sha256': digest})
            elif legacy.load(output)['journal_sha256'] != legacy.sha(journal.path):
                raise ValueError('observation journal changed')
            archives[era] = legacy.load(output)
            print(f'era{era}: 5 GP complete', flush=True)
        result = review(archives, legacy.load(path))
        if not args.output.exists() or legacy.load(args.output) != result:
            legacy.write(args.output, result)
        print({k: result[k] for k in ['status', 'native_attempts', 'completed_gp', 'exact_retained_default_data_bridges', 'exact_observer_no_effect_matches', 'exact_repeats']}, flush=True)


if __name__ == '__main__':
    main()
