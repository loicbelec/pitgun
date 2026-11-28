#!/usr/bin/env python3
"""Frozen paired thermal validation, serial era journals and no fitting."""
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
spec = importlib.util.spec_from_file_location('thermal_validation_source', ROOT / 'experiments/era3_stop_diagnostic_v1/diagnostic.py')
stop = importlib.util.module_from_spec(spec)
spec.loader.exec_module(stop)
legacy = stop.legacy
LEGAL = ['hm1', 'sm1', 'hmh_quarter', 'hmh_thirds']


@cache
def fixtures(era):
    path = 'experiments/era3_common_fuel_v1/results/career-fixtures-v2.json' if era == 3 else 'experiments/opponent_physics_v2/results/career-fixtures-v1.json'
    return legacy.load(ROOT / path)['fixtures']


def fixture(era, stage):
    return next(f for f in fixtures(era) if f['id'] == f'craft_engineering:era{era}-{stage}')


def strategy(laps, recipe):
    if recipe in ['hard2', 'medium2', 'soft2', 'hmh_thirds']:
        bounds = [0, laps // 3, 2 * laps // 3, laps]
        ids = ['hard', 'medium', 'hard'] if recipe == 'hmh_thirds' else [recipe[:-1]] * 3
    elif recipe == 'hmh_quarter':
        bounds, ids = [0, laps // 4, 3 * laps // 4, laps], ['hard', 'medium', 'hard']
    elif recipe == 'hmhm3':
        bounds, ids = [0, laps // 4, laps // 2, 3 * laps // 4, laps], ['hard', 'medium', 'hard', 'medium']
    else:
        bounds, ids = [0, laps // 2, laps], ['hard' if recipe == 'hm1' else 'soft', 'medium']
    return {'stints': [{'tire_id': t, 'laps': b - a} for t, a, b in zip(ids, bounds, bounds[1:])], 'pit_laps': bounds[1:-1]}


def case(plan, era, ctx, stage, recipe, policy, stress=False):
    f = fixture(era, stage)
    floors = legacy.floors(f);budget = f['discretionaryPoints'] + sum(floors)
    points = legacy.BASE.scale([1, 1, 1, 1] if stage == 'entry' else [3, 2, 4, 3], budget, floors)
    c = {'id': f'validation-v1/{era}/{ctx["circuit"]}/{stage}/{recipe}/{policy}' + ('/stress82' if stress else ''),
        'policy_id': policy, 'circuit': ctx['circuit'], 'seed': plan['stress_seed'] if stress else plan['seed'],
        'fixture_id': f['id'], 'actor': 'balanced_reference', 'kind': 'career',
        'effective_budget': budget, 'effective_allocation': points,
        'downforce': .75 if era == 3 and stage == 'exit' else .5,
        'gear': .65 if era == 3 and stage == 'exit' else .5,
        'mode': 'balanced', 'strategy': strategy(ctx['laps'], recipe)}
    if era == 3:
        c.update(fixture_revision=2, initial_fuel_kg=140.)
    if stress:
        c.update(fixture_id=fixture(3, 'developed')['id'], actor='charles_leclair', kind='field',
                 effective_budget=82, effective_allocation=[20, 20, 20, 20], downforce=1., gear=.9)
    return c


def design(plan, era):
    matrix, labels = [], []
    stages = ['entry'] if era == 1 else ['entry', 'exit'] if era == 2 else ['exit']
    recipes = ['hard2', 'soft2'] + LEGAL + (['medium2', 'hmhm3'] if era == 3 else [])
    for stage in stages:
        for ctx in plan['contexts'][str(era)]:
            for recipe in recipes:
                for policy in plan['policies']:
                    matrix.append({'case': case(plan, era, ctx, stage, recipe, policy), 'fresh': False})
                    labels.append({'stage': stage, 'recipe': recipe, 'policy': policy,
                                   'role': 'legal' if recipe in LEGAL else 'diagnostic'})
    if era == 3:
        for ctx in plan['contexts']['3']:
            for policy in plan['policies']:
                matrix.append({'case': case(plan, 3, ctx, 'exit', 'hmh_thirds', policy, True), 'fresh': False})
                labels.append({'stage': 'stress82', 'recipe': 'hmh_thirds', 'policy': policy, 'role': 'stress'})
    for circuit, stage, recipe in plan['repeats'][str(era)]:
        i = next(i for i, (m, l) in enumerate(zip(matrix, labels)) if m['case']['circuit'] == circuit
                 and l['stage'] == stage and l['recipe'] == recipe and l['policy'] == plan['candidate'])
        matrix.append(dict(deepcopy(matrix[i]), fresh=True));labels.append(deepcopy(labels[i]))
    if len(matrix) != plan['era_gp_counts'][str(era)]:
        raise ValueError('frozen era matrix count differs')
    return matrix, labels


def checks(data, era):
    return legacy.checks(data) if era == 3 else legacy.BASE.checks(data)


class Router:
    def __init__(self, binary, folder, plan, era):
        cls = legacy.Worker if era == 3 else legacy.BASE.Campaign
        self.workers = {p: cls(binary, folder, dict(plan, policy=path)) for p, path in plan['policies'].items()}
        first = next(iter(self.workers.values()));self.cache, self.identity, self.pin = first.cache, first.identity, first.pin
        if any(w.identity != self.identity for w in self.workers.values()): raise ValueError('unequal policy worker pins')

    def execute(self, c, fresh=False, resolve=False): return self.workers[c['policy_id']].execute(c, fresh, resolve)
    def verify(self): next(iter(self.workers.values())).verify()


def pair_key(c, label): return c['circuit'], label['stage'], label['recipe']


def preflight(worker, plan, era, matrix, labels):
    pairs = {}
    constants = ['bonus_offsets', 'budget', 'components', 'driver', 'engine', 'fixture_id',
        'fixture_digest', 'initial_state', 'kind', 'actor', 'laps', 'mechanical', 'pit_loss_s',
        'points', 'request_digest', 'stops', 'fixture_available_effective_budget']
    for item, label in zip(matrix, labels):
        if item['fresh']: continue
        c = item['case'];r = worker.execute(c, resolve=True)
        if r['returncode'] or not r['data'].get('resolved_only'): raise ValueError('input resolution failed: ' + c['id'])
        receipt = r['data']['receipt']
        if receipt['initial_state']['fuel_mass'] != (140. if era == 3 else 100.): raise ValueError('wrong era fuel')
        pairs.setdefault(pair_key(c, label), {})[label['policy']] = receipt
    for key, receipts in pairs.items():
        base, new = receipts[plan['baseline']], receipts[plan['candidate']]
        if any(base[k] != new[k] for k in constants): raise ValueError('paired preparation drift: ' + str(key))
        expected = deepcopy(base['resolved_compounds'])
        for compound in expected:
            for k in ['surface_capacity_j_per_k', 'carcass_capacity_j_per_k']: compound['heat'][k] *= .15
            for k in ['surface_air_idle_conductance_w_per_k', 'surface_air_speed_conductance_w_per_k_mps',
                      'carcass_air_conductance_w_per_k', 'surface_road_conductance_w_per_k']: compound['heat'][k] *= 1.65
        if new['resolved_compounds'] != expected: raise ValueError('unintended tire/grip/heat change')
        if base['policy_digest'] == new['policy_digest'] or base['physical_input_digest'] == new['physical_input_digest']:
            raise ValueError('policy did not change the physical input')
    return {'era': era, 'unique_resolutions': sum(not m['fresh'] for m in matrix), 'matched_pairs': len(pairs)}


def compound_metrics(row):
    d = row['data'];bounds = [0] + row['case']['strategy']['pit_laps'] + [len(d['laps'])]
    result = []
    for stint, start, end in zip(row['case']['strategy']['stints'], bounds, bounds[1:]):
        laps = d['laps'][start:end]
        if len(laps) < 2: continue
        tail = laps[-min(3, len(laps)):]
        result.append({'compound': stint['tire_id'], 'starts_lap': start + 1,
            'window_relative_lap': next((i+1 for i,l in enumerate(laps) if l['peak_window_fraction'] > 0), None),
            'second_lap_temperature_grip': laps[1]['temperature_grip_mean'],
            'tail_temperature_grip': sum(l['temperature_grip_mean']*l['time_s'] for l in tail)/sum(l['time_s']for l in tail),
            'tail_surface_c': sum(l['surface_mean_c']*l['time_s'] for l in tail)/sum(l['time_s']for l in tail),
            'tail_carcass_c': sum(l['carcass_mean_c']*l['time_s'] for l in tail)/sum(l['time_s']for l in tail)})
    return result


def review(archives, plan):
    if set(archives) != {1, 2, 3}:
        raise ValueError('validation review requires all three complete eras')
    if any(data['provenance']['identity']['binary_sha256'] != plan['binary_sha256']['3' if era == 3 else 'legacy']
           for era, data in archives.items()):
        raise ValueError('validation review requires the frozen era adapter binaries')
    failures, reserves, repeats, scenarios, stress = [], [], [], [], []
    for era, data in archives.items():
        matrix, labels = design(plan, era);rows = data['rows']
        if not data['complete'] or len(rows) != len(matrix) or data['source_matrix_sha256'] != hashlib.sha256(legacy.encoded(matrix)).hexdigest():
            raise ValueError('partial/changed era evidence')
        for r, m in zip(rows, matrix):
            if r['case'] != m['case'] or r['data']['case'] != m['case'] or r['checks'] != checks(r['data'], era):
                raise ValueError('native evidence binding changed')
            if r['binary_sha256'] != data['provenance']['identity']['binary_sha256']: raise ValueError('binary drift')
            if r['checks']: failures.append({'era':era,'id':r['case']['id'],'checks':r['checks'],'outcome':r['data']['outcome']})
            if r['data']['outcome']['ok'] and r['data']['outcome']['final_state']['fuel_mass'] < 5.:
                reserves.append({'id':r['case']['id'],'fuel_kg':r['data']['outcome']['final_state']['fuel_mass']})
        original={r['case']['id']:r for r,m in zip(rows,matrix)if not m['fresh']}
        repeats += [r['data']==original[r['case']['id']]['data']for r,m in zip(rows,matrix)if m['fresh']]
        groups={}
        for r,l,m in zip(rows,labels,matrix):
            if m['fresh']: continue
            groups.setdefault((r['case']['circuit'],l['stage']),[]).append((r,l))
        for (circuit,stage),group in groups.items():
            if any(r['checks']for r,_ in group):
                record={'era':era,'circuit':circuit,'stage':stage,'complete_checked':False}
            else:
                options={p:{}for p in plan['policies']}
                for r,l in group:
                    options[l['policy']][l['recipe']]={**stop.summarize(r),'role':l['role'],'stint_thermal':compound_metrics(r)}
                record={'era':era,'circuit':circuit,'stage':stage,'complete_checked':True,'options':options}
                if stage!='stress82':
                    base=options[plan['baseline']];new=options[plan['candidate']]
                    best0=min(base[k]['time_s']for k in LEGAL);best1=min(new[k]['time_s']for k in LEGAL)
                    usable=[k for k in LEGAL if new[k]['time_s']<=best0*1.03 and new[k]['mean_temperature_grip']>=.85
                        and new[k]['mean_temperature_grip']>=base[k]['mean_temperature_grip']-.03]
                    record.update(best_legal_time_ratio=best1/best0,usable_regression_plans=usable,
                        regression_gate=bool(usable)and best1<=best0*1.03)
                    if era==3:
                        nominal=[new[k]for k in ['hard2','medium2','soft2']]
                        record['usable_thermal_compounds']=[p['stint_thermal'][0]['compound']for p in nominal
                            if all(s['window_relative_lap']is not None and s['window_relative_lap']<=2 and
                                s['second_lap_temperature_grip']>=.93 and s['tail_temperature_grip']>=.93
                                and s['tail_surface_c']<=130 and s['tail_carcass_c']<=150 for s in p['stint_thermal'])]
                        record['three_minus_best_legal_s']=new['hmhm3']['time_s']-best1
            (stress if stage=='stress82'else scenarios).append(record)
    native=not failures and not reserves and all(repeats)
    regression=all(s.get('regression_gate',False)for s in scenarios if s['era']in[1,2])
    iii=[s for s in scenarios if s['era']==3]
    thermal=all(bool(s.get('usable_thermal_compounds'))for s in iii)
    plans=any(s.get('three_minus_best_legal_s',float('-inf'))>=0 for s in iii)
    passed=native and regression and thermal and plans
    return {'schema':'pitgun.frozen-thermal-validation-review/v1','complete':True,
        'status':'PASS_BOUNDED_VALIDATION'if passed else'REFINE','new_native_gp':sum(len(a['rows'])for a in archives.values()),
        'gates':{'native_finish_reserve_repeats':native,'legacy_legal_plan_regression':regression,
                 'iii_at_least_one_usable_compound_per_context':thermal,'iii_three_stop_not_universal':plans},
        'failures':failures,'low_reserve':reserves,'exact_repeats':repeats,'scenarios':scenarios,'stress':stress,
        'runtime_admitted':False,'scope':plan['scope']}


def main():
    p=argparse.ArgumentParser()
    for k in ['legacy-binary','era3-binary','cache','output']:p.add_argument('--'+k,type=Path,required=True)
    args=p.parse_args();path=HERE/'plan-v1.json';plan=legacy.load(path)
    if legacy.sha(ROOT/plan['policies'][plan['candidate']])!=plan['candidate_sha256']:raise ValueError('frozen candidate changed')
    plan['retained_files']=dict(plan['retained_files'])
    for f in list(HERE.glob('*.py'))+[path]:plan['retained_files'][str(f.relative_to(ROOT))]=legacy.sha(f)
    args.cache.parent.mkdir(parents=True,exist_ok=True);archives={}
    with(args.cache.parent/'native-worker.lock').open('a')as lock:
        fcntl.flock(lock,fcntl.LOCK_EX|fcntl.LOCK_NB)
        for era in [1,2,3]:
            binary=args.era3_binary if era==3 else args.legacy_binary
            expected=plan['binary_sha256']['3'if era==3 else'legacy'];folder=args.cache/f'era{era}';matrix,labels=design(plan,era)
            worker=Router(binary,folder/'native',plan,era)
            if worker.identity['binary_sha256']!=expected:raise ValueError('wrong adapter executable')
            digest=hashlib.sha256(legacy.encoded(matrix)).hexdigest();output=folder/'results.json.gz'
            if output.exists():
                old=legacy.load(output)
                if old['source_matrix_sha256']!=digest or old['provenance']['identity']!=worker.identity:raise ValueError('different archive')
            pre=preflight(worker,plan,era,matrix,labels);legacy.write(folder/'preflight.json',pre)
            cls=legacy.EraJournal if era==3 else legacy.Journal
            journal=cls(folder/'journal',worker.cache,worker.identity,matrix)
            progress=legacy.advance_batch(worker,journal,matrix,folder/'progress.json',len(matrix),3600.)
            worker.verify()
            if not progress['complete']:print(progress,flush=True);return
            if not output.exists():journal.export(output,{'schema':'pitgun.thermal-validation-era/v1','era':era,
                'plan':legacy.load(path),'provenance':worker.pin,'preflight':pre,'source_matrix_sha256':digest})
            elif legacy.load(output)['journal_sha256']!=legacy.sha(journal.path):raise ValueError('journal changed')
            archives[era]=legacy.load(output)
            print(f'era{era} complete {len(matrix)}GP',flush=True)
        result=review(archives,legacy.load(path))
        if not args.output.exists()or legacy.load(args.output)!=result:legacy.write(args.output,result)
        print({k:result[k]for k in ['status','new_native_gp','gates']},flush=True)


if __name__=='__main__':main()
