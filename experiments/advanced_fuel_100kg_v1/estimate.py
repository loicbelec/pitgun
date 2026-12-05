#!/usr/bin/env python3
"""Frozen-work feasibility arithmetic, never a new fuel/mass simulation."""
import gzip
import hashlib
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
ARCHIVE = ROOT/'experiments/thermal_profile_validation_v1/results/era3-v1.json.gz'


def estimate():
    data = json.loads(gzip.decompress(ARCHIVE.read_bytes()))
    records, seen = [], set()
    for row in data['rows']:
        c, d = row['case'], row['data']
        if c['policy_id'] != 'fast015_exchange165' or c['id'] in seen:
            continue
        seen.add(c['id'])
        laps = d['laps']; duration = sum(l['time_s'] for l in laps)
        duration += d['receipt']['pit_loss_s'] * sum(l['service_completed'] for l in laps)
        work_kwh = sum(l['thermal_ledger']['engine_shaft_work_j'] for l in laps)/3_600_000.
        idle_kg = duration*.0004
        old_consumption = d['receipt']['initial_state']['fuel_mass']-laps[-1]['fuel_after_lap_kg']
        residual = old_consumption-(.24*work_kwh+idle_kg)
        if abs(residual) > 1e-8:
            raise ValueError('reference fuel/work identity differs')
        ceiling = (100.-5.-idle_kg)/work_kwh
        records.append({'case_id': c['id'], 'circuit': c['circuit'], 'actor': c['actor'],
            'effective_budget': c['effective_budget'], 'reference_initial_mass_kg': 140.,
            'accepted_laps': len(laps), 'planned_laps': sum(s['laps'] for s in c['strategy']['stints']),
            'scope': 'full_gp_frozen_work' if d['outcome']['ok'] else 'accepted_prefix_only',
            'work_kwh': work_kwh, 'elapsed_with_service_s': duration,
            'reference_consumption_kg': old_consumption, 'reconstruction_residual_kg': residual,
            'bsfc_ceiling_for_100kg_and_5kg_reserve_at_fixed_work': ceiling,
            'equivalent_efficiency_at_ceiling_excluding_idle': 3.6/(43.*ceiling),
            'fixed_work_consumption_kg': {str(b): b*work_kwh+idle_kg for b in [.20, .19, .18, .17, .16]},
            'row_sha256': hashlib.sha256(json.dumps(row, sort_keys=True, separators=(',', ':')).encode()).hexdigest()})
    return {'schema': 'pitgun.advanced-100kg-frozen-work-estimate/v1',
        'archive_sha256': hashlib.sha256(ARCHIVE.read_bytes()).hexdigest(),
        'new_native_gp': 0, 'target_initial_mass_kg': 100., 'target_reserve_kg': 5.,
        'idle_fuel_kg_per_s': .0004, 'lower_heating_value_mj_per_kg': 43.,
        'coefficients_and_equivalent_efficiency_excluding_idle': {str(b): 3.6/(43.*b) for b in [.24, .20, .19, .18, .17, .16]},
        'records': records, 'runtime_admitted': False, 'new_charge_or_bsfc_qualified': False,
        'limit': 'Arithmetic on unchanged 140kg-reference work only. Starting at 100kg and changing BSFC changes mass, engine heat, derating and the resulting work. Partial prefixes are not complete GP predictions. The thermal profile itself was rejected for shared adoption.'}


if __name__ == '__main__':
    (HERE/'estimate-v1.json').write_text(json.dumps(estimate(), indent=2)+'\n')
