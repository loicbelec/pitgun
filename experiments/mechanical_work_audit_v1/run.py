#!/usr/bin/env python3
"""Read-only accepted work partition; preserve every retained physical outcome."""
import argparse
from copy import deepcopy
import fcntl
import hashlib
import importlib.util
import math
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
spec = importlib.util.spec_from_file_location('work_supply', ROOT/'experiments/energy_supply_screen_v1/run.py')
s = importlib.util.module_from_spec(spec)
spec.loader.exec_module(s)
v, legacy = s.v, s.legacy


def sources():
    archive = legacy.load(ROOT/'experiments/energy_supply_screen_v1/results/era3-v1.json.gz')
    return {r['case']['id']: r for r in archive['rows']
            if r['case'].get('energy_supply_revision') in ['direct_injection_advanced', 'hybrid_ice_candidate']
            and not r['case']['id'].endswith('/cool1')}


def design():
    matrix = []
    for row in sources().values():
        c = deepcopy(row['case'])
        c['observe_mechanical_work_v1'] = True
        matrix.append({'case': c, 'fresh': False})
    repeat = next(m for m in matrix if m['case']['circuit'] == 'MONTREAL'
                  and m['case']['energy_supply_revision'] == 'hybrid_ice_candidate')
    matrix.append(dict(deepcopy(repeat), fresh=True))
    if len(matrix) != 5:
        raise ValueError('frozen four-case design changed')
    return matrix


def without_observation(data):
    d = deepcopy(data)
    d['case'].pop('observe_mechanical_work_v1', None)
    for lap in d['laps']:
        lap.pop('mechanical_work_v1', None)
    return d


def lap_errors(lap):
    e = lap['mechanical_work_v1']
    if not all(isinstance(x, (int, float)) and math.isfinite(x) for x in e.values()):
        return ['nonfinite_ledger']
    errors = []
    for key in ['drag_work_j', 'rolling_work_j', 'wheel_propulsion_work_j',
                'friction_brake_work_j', 'engine_shaft_work_j', 'driveline_loss_j', 'clutch_slip_loss_j']:
        if e[key] < 0:
            errors.append('negative_' + key)
    for key in ['maximum_vehicle_balance_residual_j', 'maximum_driveline_balance_residual_j']:
        if e[key] < 0 or e[key] > 1e-5:
            errors.append(key)
    tolerance = 1e-8 * max(1., abs(e['engine_shaft_work_j']))
    vehicle = e['wheel_propulsion_work_j'] - sum(e[k] for k in [
        'friction_brake_work_j', 'drag_work_j', 'rolling_work_j', 'potential_change_j', 'kinetic_change_j'])
    driveline = e['engine_shaft_work_j'] - sum(e[k] for k in [
        'wheel_propulsion_work_j', 'driveline_loss_j', 'clutch_slip_loss_j'])
    if abs(vehicle) > tolerance:
        errors.append('vehicle_work_closure')
    if abs(driveline) > tolerance:
        errors.append('driveline_work_closure')
    if abs(e['engine_shaft_work_j'] - lap['thermal_ledger']['engine_shaft_work_j']) > tolerance:
        errors.append('thermal_shaft_identity')
    return errors


def summarize(row):
    d, c = row['data'], row['case']
    laps = d['laps']
    keys = ['engine_shaft_work_j', 'wheel_propulsion_work_j', 'drag_work_j', 'rolling_work_j',
            'friction_brake_work_j', 'driveline_loss_j', 'clutch_slip_loss_j', 'potential_change_j', 'kinetic_change_j']
    total = {k: sum(l['mechanical_work_v1'][k] for l in laps) for k in keys}
    drive = sum(l['time_s'] for l in laps)
    e = d['receipt']['energy_supply_v1']
    eta = e['brake_thermal_efficiency']
    lhv = e['lower_heating_value_j_per_kg']
    efficiency = d['receipt']['mechanical']['driveline_efficiency']
    return {'case_id': c['id'], 'circuit': c['circuit'], 'revision': c['energy_supply_revision'],
            'accepted_laps': len(laps), 'planned_laps': d['receipt']['laps'], 'outcome': d['outcome'],
            'accepted_distance_km': sum(l['mechanical_work_v1']['distance_m'] for l in laps)/1000.,
            'accepted_drive_time_s': drive,
            'accepted_fuel_burn_kg': d['receipt']['initial_state']['fuel_mass']-laps[-1]['fuel_after_lap_kg'],
            'work_mj': {k.removesuffix('_j'): x/1e6 for k, x in total.items()},
            'mean_shaft_kw': total['engine_shaft_work_j']/drive/1000.,
            'shares_of_shaft': {k.removesuffix('_j'): total[k]/total['engine_shaft_work_j']
                                for k in ['drag_work_j', 'rolling_work_j', 'friction_brake_work_j', 'driveline_loss_j', 'clutch_slip_loss_j']},
            'ideal_friction_braking_upper_bound_mj': total['friction_brake_work_j']/1e6,
            'ideal_braking_equivalent_fuel_kg': total['friction_brake_work_j']/efficiency/eta/lhv,
            'scope': 'Accepted prefix only. Ideal lossless wheel-energy reuse upper bound, no hybrid feasibility or full-GP qualification.'}


def preflight(worker, matrix):
    old = sources()
    for item in matrix:
        if item['fresh']:
            continue
        row = worker.execute(item['case'], resolve=True)
        if row['returncode'] or row['data']['receipt'] != old[item['case']['id']]['data']['receipt']:
            raise ValueError('observer changed bound physical input')
    return {'exact_physical_input_bridges': 4}


def review(archive, plan):
    matrix, old = design(), sources()
    binary = plan['binary_sha256']['3']
    if not archive['complete'] or len(archive['rows']) != len(matrix):
        raise ValueError('partial mechanical evidence')
    if archive['source_matrix_sha256'] != hashlib.sha256(legacy.encoded(matrix)).hexdigest():
        raise ValueError('changed work matrix')
    if archive['provenance']['identity']['binary_sha256'] != binary:
        raise ValueError('changed work executable')
    matches, repeats, failures, summaries, originals = [], [], [], [], {}
    for row, item in zip(archive['rows'], matrix):
        c = item['case']
        if row['case'] != c or row['data']['case'] != c or row['binary_sha256'] != binary or row['checks'] != v.checks(row['data'], 3):
            raise ValueError('changed native binding')
        if item['fresh']:
            repeats.append(row['data'] == originals[c['id']])
        else:
            originals[c['id']] = row['data']
            matches.append(without_observation(row['data']) == old[c['id']]['data'])
            summaries.append(summarize(row))
        errors = s.prefix_checks(row['data'])
        for lap in row['data']['laps']:
            errors += [f'lap{lap["lap"]}:{e}' for e in lap_errors(lap)]
        if errors:
            failures.append({'id': c['id'], 'errors': errors})
    passed = len(matches) == 4 and all(matches) and repeats == [True] and not failures
    return {'schema': 'pitgun.mechanical-work-audit-review/v1',
            'status': 'OBSERVATION_VALIDATED' if passed else 'REFINE',
            'attempts': len(matrix), 'completed_gp': sum(r['data']['outcome']['ok'] for r in archive['rows']),
            'accepted_laps': sum(len(r['data']['laps']) for r in archive['rows']),
            'exact_retained_data_bridges': matches, 'exact_repeats': repeats, 'failures': failures,
            'rows': summaries, 'runtime_admitted': False, 'physical_equations_changed': False}


def main():
    p = argparse.ArgumentParser()
    for k in ['binary', 'cache', 'output']:
        p.add_argument('--'+k, type=Path, required=True)
    args = p.parse_args()
    path = HERE/'plan-v1.json'
    plan = legacy.load(path)
    plan['retained_files'] = dict(plan['retained_files'])
    for f in list(HERE.glob('*.py'))+[path, HERE/'ACCEPTANCE.md']:
        plan['retained_files'][str(f.relative_to(ROOT))] = legacy.sha(f)
    matrix = design()
    args.cache.parent.mkdir(parents=True, exist_ok=True)
    with (args.cache.parent/'native-worker.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        worker = v.Router(args.binary, args.cache/'native', plan, 3)
        if worker.identity['binary_sha256'] != plan['binary_sha256']['3']:
            raise ValueError('unregistered mechanical observer binary')
        pre = preflight(worker, matrix)
        journal = legacy.EraJournal(args.cache/'journal', worker.cache, worker.identity, matrix)
        progress = legacy.advance_batch(worker, journal, matrix, args.cache/'progress.json', 5, 1800.)
        worker.verify()
        if not progress['complete']:
            print(progress, flush=True)
            return
        output = args.cache/'results.json.gz'
        if not output.exists():
            journal.export(output, {'schema': 'pitgun.mechanical-work-audit-native/v1',
                'plan': legacy.load(path), 'provenance': worker.pin, 'preflight': pre,
                'source_matrix_sha256': hashlib.sha256(legacy.encoded(matrix)).hexdigest()})
        archive = legacy.load(output)
        if archive['journal_sha256'] != legacy.sha(journal.path):
            raise ValueError('work journal differs')
        result = review(archive, legacy.load(path))
        if not args.output.exists() or legacy.load(args.output) != result:
            legacy.write(args.output, result)
        print({k: result[k] for k in ['status', 'attempts', 'completed_gp', 'accepted_laps', 'exact_retained_data_bridges', 'exact_repeats']}, flush=True)


if __name__ == '__main__':
    main()
