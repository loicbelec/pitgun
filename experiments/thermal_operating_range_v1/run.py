#!/usr/bin/env python3
"""Factorial source/exchange diagnosis; no model selection or runtime admission."""
import argparse
from copy import deepcopy
import fcntl
import hashlib
import importlib.util
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
spec = importlib.util.spec_from_file_location('range_validation', ROOT / 'experiments/thermal_profile_validation_v1/validate.py')
v = importlib.util.module_from_spec(spec)
spec.loader.exec_module(v)
legacy = v.legacy
CAPACITY = ['surface_capacity_j_per_k', 'carcass_capacity_j_per_k']
EXCHANGE = ['surface_air_idle_conductance_w_per_k', 'surface_air_speed_conductance_w_per_k_mps',
            'carcass_air_conductance_w_per_k', 'surface_road_conductance_w_per_k']


def design(plan, era):
    matrix = []
    stage = 'entry' if era == 1 else 'exit'
    for policy in plan['policies']:
        c = v.case(plan, era, {'circuit': 'MONZA', 'laps': 53}, stage, 'hard2', policy)
        c.update(id=f'operating-range-v1/{era}/{policy}', downforce=.5, gear=.5)
        matrix.append({'case': c, 'fresh': False})
    matrix.append(dict(deepcopy(matrix[-1]), fresh=True))
    if len(matrix) != 5 or matrix[-1]['case']['policy_id'] != 'fast015_exchange165':
        raise ValueError('frozen factorial/repeat changed')
    return matrix


def preflight(worker, plan, era, matrix):
    receipts = {}
    for item in matrix:
        if item['fresh']:
            continue
        c = item['case']; row = worker.execute(c, resolve=True)
        if row['returncode'] or not row['data'].get('resolved_only'):
            raise ValueError('input resolution failed')
        receipts[c['policy_id']] = row['data']['receipt']
    baseline = receipts['rolling-heat-065']
    if baseline['initial_state']['fuel_mass'] != (140. if era == 3 else 100.):
        raise ValueError('fuel scope drift')
    for name, receipt in receipts.items():
        changed = {'policy_id', 'policy_digest', 'physical_input_digest', 'resolved_compounds'}
        if {k: x for k, x in receipt.items() if k not in changed} != {k: x for k, x in baseline.items() if k not in changed}:
            raise ValueError('non-thermal preparation changed')
        expected = deepcopy(baseline['resolved_compounds'])
        for compound in expected:
            for field in CAPACITY:
                compound['heat'][field] *= plan['factors'][name]['capacity']
            for field in EXCHANGE:
                compound['heat'][field] *= plan['factors'][name]['exchange']
        if receipt['resolved_compounds'] != expected:
            raise ValueError('unregistered thermal intervention')
    return {'unique_resolutions': len(receipts), 'only_capacity_external_exchange_changed': True}


def metrics(laps):
    if not laps:
        raise ValueError('empty lap window')
    duration = sum(l['time_s'] for l in laps)
    weighted = lambda k: sum(l[k] * l['time_s'] for l in laps) / duration
    keys = ['tire_generated_heat_j', 'tire_air_exchange_signed_j', 'tire_road_exchange_signed_j',
            'tire_storage_change_j', 'tire_rolling_dissipation_j', 'tire_deformation_dissipation_j',
            'engine_shaft_work_j']
    return {'laps': [l['lap'] for l in laps], 'drive_time_s': duration,
        'surface_mean_c': weighted('surface_mean_c'), 'carcass_mean_c': weighted('carcass_mean_c'),
        'temperature_grip_mean': weighted('temperature_grip_mean'),
        'mean_powers_w': {k.removesuffix('_j'): sum(l['thermal_ledger'][k] for l in laps) / duration for k in keys},
        'minimum_power_fraction': min(l['minimum_power_fraction'] for l in laps),
        'fuel_after_window_kg': laps[-1]['fuel_after_lap_kg']}


def review(archives, plan):
    if set(archives) != {1, 2, 3}:
        raise ValueError('all three reference archives required')
    scenarios, failures, repeats = [], [], []
    for era, data in archives.items():
        matrix = design(plan, era)
        binary = plan['binary_sha256']['3' if era == 3 else 'legacy']
        if (not data['complete'] or len(data['rows']) != 5 or
                data['source_matrix_sha256'] != hashlib.sha256(legacy.encoded(matrix)).hexdigest() or
                data['provenance']['identity']['binary_sha256'] != binary):
            raise ValueError('partial/changed operating-range archive')
        for row, item in zip(data['rows'], matrix):
            if (row['case'] != item['case'] or row['data']['case'] != item['case'] or
                    row['binary_sha256'] != binary or row['checks'] != v.checks(row['data'], era)):
                raise ValueError('changed native evidence binding')
            if row['checks']:
                failures.append({'id': row['case']['id'], 'checks': row['checks'], 'outcome': row['data']['outcome']})
        originals = {r['case']['policy_id']: r for r, m in zip(data['rows'], matrix) if not m['fresh']}
        repeats.append(data['rows'][-1]['data'] == originals['fast015_exchange165']['data'])
        profiles = {}
        for name, row in originals.items():
            d = row['data']; laps = d.get('laps', [])
            profiles[name] = {'ok': d['outcome']['ok'], 'accepted_laps': len(laps),
                'first_two_laps': metrics(laps[:2]) if len(laps) >= 2 else None,
                'first_stint_tail': metrics(laps[14:17]) if len(laps) >= 17 else None,
                'outcome': d['outcome'], 'case': row['case'], 'resolved_engine': d.get('receipt', {}).get('engine')}
        scenarios.append({'era': era, 'policies': profiles})
    return {'schema': 'pitgun.thermal-operating-range-review/v1', 'status': 'DIAGNOSTIC_ONLY',
        'attempts': sum(len(d['rows']) for d in archives.values()),
        'completed_gp': sum(r['data']['outcome']['ok'] for d in archives.values() for r in d['rows']),
        'accepted_laps': sum(len(r['data'].get('laps', [])) for d in archives.values() for r in d['rows']),
        'native_checks_pass': not failures, 'exact_repeats': repeats, 'failures': failures,
        'scenarios': scenarios, 'runtime_admitted': False, 'selected_policy': None}


def fuel_review(plan):
    archive = ROOT / plan['fuel_archive']
    data = legacy.load(archive)
    rows = [r for r in data['rows'] if r['case']['circuit'] == 'MONTREAL' and r['case']['actor'] == 'charles_leclair']
    if len(rows) != 2 or {r['case']['policy_id'] for r in rows} != {'rolling-heat-065', 'fast015_exchange165'}:
        raise ValueError('expected exactly one matched stress pair')
    records = {}
    for row in rows:
        d = row['data']; laps = d['laps'][:68]
        if len(laps) != 68 or any(l['lap'] != i+1 for i, l in enumerate(laps)):
            raise ValueError('matched accepted prefix differs')
        # Two services already completed in this common accepted prefix.
        services = sum(l['service_completed'] for l in laps)
        if services != 2 or d['receipt']['pit_loss_s'] != 22.:
            raise ValueError('service accounting changed')
        shaft = sum(l['thermal_ledger']['engine_shaft_work_j'] for l in laps)
        drive = sum(l['time_s'] for l in laps)
        work_fuel = shaft / 3_600_000. * .24
        idle_fuel = (drive + services * 22.) * .0004
        consumed = d['receipt']['initial_state']['fuel_mass'] - laps[-1]['fuel_after_lap_kg']
        residual = consumed - work_fuel - idle_fuel
        if abs(residual) > 1e-8:
            raise ValueError('fuel does not reconstruct from pinned work/idle law')
        records[row['case']['policy_id']] = {'source_row_sha256': hashlib.sha256(legacy.encoded(row)).hexdigest(),
            'accepted_prefix_laps': 68, 'drive_time_s': drive, 'service_time_s': services * 22.,
            'shaft_work_j': shaft, 'work_fuel_kg': work_fuel, 'idle_fuel_kg': idle_fuel,
            'consumed_kg': consumed, 'remaining_kg': laps[-1]['fuel_after_lap_kg'],
            'reconstruction_residual_kg': residual, 'outcome': d['outcome']}
    return {'schema': 'pitgun.matched-fuel-ledger-review/v1', 'archive_sha256': legacy.sha(archive),
        'new_gp': 0, 'bsfc_kg_per_kwh': .24, 'idle_kg_per_s': .0004,
        'records': records, 'new_charge_qualified': False}


def main():
    p = argparse.ArgumentParser()
    for key in ['legacy-binary', 'era3-binary', 'cache', 'output']:
        p.add_argument('--' + key, type=Path, required=True)
    args = p.parse_args(); path = HERE / 'plan-v1.json'; plan = legacy.load(path)
    plan['retained_files'] = dict(plan['retained_files'])
    for f in list(HERE.glob('*.py')) + [path, HERE / 'ACCEPTANCE.md']:
        plan['retained_files'][str(f.relative_to(ROOT))] = legacy.sha(f)
    args.cache.parent.mkdir(parents=True, exist_ok=True); archives = {}
    with (args.cache.parent / 'native-worker.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        for era in [1, 2, 3]:
            binary = args.era3_binary if era == 3 else args.legacy_binary
            folder = args.cache / f'era{era}'; matrix = design(plan, era)
            worker = v.Router(binary, folder / 'native', plan, era)
            if worker.identity['binary_sha256'] != plan['binary_sha256']['3' if era == 3 else 'legacy']:
                raise ValueError('unregistered executable')
            digest = hashlib.sha256(legacy.encoded(matrix)).hexdigest(); output = folder / 'results.json.gz'
            if output.exists():
                old = legacy.load(output)
                if old['source_matrix_sha256'] != digest or old['provenance']['identity'] != worker.identity:
                    raise ValueError('different completed archive')
            pre = preflight(worker, plan, era, matrix)
            cls = legacy.EraJournal if era == 3 else legacy.Journal
            journal = cls(folder / 'journal', worker.cache, worker.identity, matrix)
            progress = legacy.advance_batch(worker, journal, matrix, folder / 'progress.json', 5, 1800.)
            worker.verify()
            if not progress['complete']:
                print(progress, flush=True); return
            if not output.exists():
                journal.export(output, {'schema': 'pitgun.thermal-operating-range-era/v1', 'era': era,
                    'plan': legacy.load(path), 'provenance': worker.pin, 'preflight': pre, 'source_matrix_sha256': digest})
            elif legacy.load(output)['journal_sha256'] != legacy.sha(journal.path):
                raise ValueError('archive journal changed')
            archives[era] = legacy.load(output)
            print(f'era{era} complete: 5 GP', flush=True)
        result = {'thermal': review(archives, legacy.load(path)), 'fuel': fuel_review(plan)}
        if not args.output.exists() or legacy.load(args.output) != result:
            legacy.write(args.output, result)
        print({k: result['thermal'][k] for k in ['status', 'attempts', 'completed_gp', 'native_checks_pass', 'exact_repeats']}, flush=True)


if __name__ == '__main__':
    main()
