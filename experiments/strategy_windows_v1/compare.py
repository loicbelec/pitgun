"""Compare requests only. No altered policy is allowed to rewrite a recorded race."""
import json
import argparse
from collections import Counter
from pathlib import Path
from cases import build

PLANNED_LEAD = 2  # racing-planned-stop-review/v1


def pressure(recent):
    """Consecutive slower laps with increasing wear on the same stint."""
    if len(recent) != 3 or len({f['next'] for f in recent}) != 1:
        return False
    if len({f['compound'] for f in recent}) != 1 or not recent[0]['wear_bp']:
        return False
    return all(b['lap'] == a['lap'] + 1 and b['wear_bp'] > a['wear_bp']
               and b['pace_ms'] > a['pace_ms'] for a, b in zip(recent, recent[1:]))


def select(run, horizon, protected, require_pressure=False):
    """Shadow arbitration. The candidate stop IDs come from Rust's real filter."""
    policy = run['policy']
    spacing = policy['cooldown_laps']
    seen, early, last = set(), set(), None
    windows = []
    budget = policy['max_windows']
    for i, f in enumerate(run['frames']):
        n, target = f['lap'], f['next']
        if target is None or target in seen or not f['can_pit']:
            continue
        lead = target - n
        planned = lead == PLANNED_LEAD
        rival = (bool(f['eligible']) and PLANNED_LEAD <= lead <= horizon
                 and budget > 0 and (last is None or n - last >= spacing))
        if protected and not planned:
            rival = rival and target not in early and lead >= PLANNED_LEAD + spacing
            if require_pressure:
                rival = rival and pressure(run['frames'][max(i-2, 0):i+1])
        if rival:
            last = n
            budget -= 1
            if not planned:
                early.add(target)
        if planned or rival:
            windows.append(dict(lap=n, planned=planned, rival=rival))
            if planned or not protected:
                seen.add(target)
    return windows


def reason(f, stop, policy):
    """First exclusion only, independent of provider, cooldown or call budget."""
    if not stop['released'] or stop['age_us'] is None:
        return 'not_visible'
    if f['next'] is None or not f['can_pit'] or f['next'] - f['lap'] <= 1:
        return 'no_actionable_target'
    if f['next'] - f['lap'] > 8:
        return 'beyond_max_horizon'
    if stop['age_us'] > policy['max_event_age_us']:
        return 'expired'
    if stop['gap_us'] is None:
        return 'missing_crossing'
    if stop['gap_us'] > policy['max_pre_stop_gap_us']:
        return 'distant'
    return 'candidate'


def measure(run):
    policy = run['policy']
    assert policy['planned_stop_within_laps'] == PLANNED_LEAD
    assert select(run, PLANNED_LEAD, False) == run['decisions'], run['name']
    breakdown = Counter()
    evidence = []
    for i, f in enumerate(run['frames']):
        candidates = []
        for stop in f['stops']:
            label = reason(f, stop, policy)
            breakdown[label] += 1
            if label == 'candidate':
                candidates.append(stop)
        assert sorted(s['id'] for s in candidates) == sorted(f['eligible'])
        if candidates:
            evidence.append(dict(lap=f['lap'], stop=f['next'], rivals=len(candidates),
                                 gap_us=min(s['gap_us'] for s in candidates),
                                 pace_ms=f['pace_ms'], wear_bp=f['wear_bp'],
                                 pressure=pressure(run['frames'][max(i-2, 0):i+1])))
    return dict(name=run['name'], request=run['request'], outcome=run['outcome'],
                laps=len(run['frames'])+1, stops=dict(breakdown), evidence=evidence,
                baseline=run['decisions'])


def compare(runs, horizon, protected, require_pressure=False):
    stats = dict(horizon=horizon, planned=0, merged=0, early=0, races_with_early=0,
                 lost_reviews=0, local_requests=0, hosted_requests=0)
    for run in runs:
        selected = select(run, horizon, protected, require_pressure)
        current = {w['lap'] for w in run['decisions'] if w['planned']}
        retained = {w['lap'] for w in selected if w['planned']}
        if protected:
            assert retained == current
        count = sum(not w['planned'] for w in selected)
        stats['planned'] += len(retained)
        stats['merged'] += sum(w['planned'] and w['rival'] for w in selected)
        stats['early'] += count
        stats['races_with_early'] += int(count > 0)
        stats['lost_reviews'] += len(current - retained)
        stats['local_requests'] += len(selected)
        # Provisioning estimate only: hosted participant stays on the baseline.
        stats['hosted_requests'] += len(run['decisions'])
    return stats


def report(runs):
    measured = [measure(r) for r in runs]
    stops = sum((Counter(r['stops']) for r in measured), Counter())
    return dict(schema='experiment.racing-strategy-windows/v1',
                catalog='v1.10.7', policy=runs[0]['policy'], stops=dict(stops),
                baseline=compare(runs, 2, False),
                wider=[compare(runs, h, False) for h in range(3, 9)],
                protected=[compare(runs, h, True) for h in range(4, 9)],
                with_pressure=[compare(runs, h, True, True) for h in range(4, 9)],
                cases=measured)


def load(paths):
    rows = {}
    for filename in paths:
        for line in Path(filename).read_text().splitlines():
            if line.startswith('AUDIT '):
                run = json.loads(line[6:])
                if run['name'] in rows:
                    raise ValueError(f"Duplicate case {run['name']}")
                rows[run['name']] = run
    return rows


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('paths', nargs='+')
    parser.add_argument('--confirm', help='Native V2 capture with the same input and Keep plan')
    args = parser.parse_args()
    runs = load(args.paths)
    cases = list(build())
    if set(runs) != {c['name'] for c in cases}:
        raise ValueError('Expected one complete record for every scenario')
    ordered = [runs[c['name']] for c in cases]
    assert all(r['policy'] == ordered[0]['policy'] for r in ordered)
    result = report(ordered)
    if args.confirm:
        result['confirmation'] = []
        for name, trial in load([args.confirm]).items():
            baseline = runs[name]
            horizon = trial['policy']['planned_stop_within_laps']
            assert trial['policy'] == dict(baseline['policy'], planned_stop_within_laps=horizon,
                                           schema_version='pitgun.racing-rival-pit-policy/v2')
            assert trial['request'] == baseline['request']
            assert trial['outcome'] == baseline['outcome']
            assert trial['frames'] == baseline['frames']
            assert trial['decisions'] == select(baseline, horizon, True)
            result['confirmation'].append(dict(name=name, horizon=horizon, windows=trial['decisions']))
        assert result['confirmation']
    print(json.dumps(result, indent=2, sort_keys=True))
