"""Offline comparison on frozen unseen plans. Only --probe accesses loopback."""
import argparse
import json
from pathlib import Path

from holdout_cases import ARMS, cases
from probe_brief import EVIDENCE_PROFILES, MINISTRAL, MODEL, QWEN, compact
from study import (CONTEXT_MODELS, HERE, MODELS, check, outcomes, probe, read_rows,
                   read_views, score)

DATA = HERE / "holdout"
REQUESTS = {a: {case["name"]: case for case in cases(a)} for a in ARMS}
PINS = {MINISTRAL: MODELS[MINISTRAL], QWEN: CONTEXT_MODELS[QWEN], MODEL: MODELS[MODEL]}


def observations(path):
    views = read_views(path, REQUESTS)
    for name, view in views.items():
        p = view["payload"]
        expected = {compact(REQUESTS[a][name]["action"]) for a in ARMS}
        offered = [compact(o["action"]) for o in p["options"]]
        check(len(offered) == len(ARMS) and set(offered) == expected, f"Menu changed for {name}")
        plan = REQUESTS["keep"][name]["request"]["input"]["pit_strategy"]
        check(next(o["remaining_stops"] for o in p["options"] if o["action"]["kind"] == "keep_plan")
              == plan["player_pit_laps"], f"Wrong plan for {name}")
    return views


def compare(views, results, trials):
    groups = outcomes(views, results, REQUESTS)
    references = {}
    for name, group in groups.items():
        check(set(group) == set(ARMS), f"Incomplete action coverage for {name}")
        best = min(row["time_ms"] for row in group.values())
        references[name] = dict(
            best=[a for a in ARMS if group[a]["time_ms"] == best],
            gain_ms={a: group["keep"]["time_ms"] - group[a]["time_ms"] for a in ARMS},
        )
    check(all(t["profile"] in EVIDENCE_PROFILES for t in trials), "Unexpected profile")
    report = dict(scenarios=references, models={})
    for profile in EVIDENCE_PROFILES:
        sample = [t for t in trials if t["profile"] == profile]
        scores = score(views, results, sample, PINS, profile, cases=REQUESTS)
        report["models"][profile] = {model: scores.pop(model) for model in PINS}
        report["baselines"] = scores
    return report


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--data", type=Path, default=DATA)
    parser.add_argument("--probe", action="store_true", help="Run all three pinned models locally")
    parser.add_argument("--trials", type=Path, help="Use separate recorded proposals")
    args = parser.parse_args()
    views = observations(args.data / "briefs.jsonl")
    if args.probe:
        probe(views, PINS, EVIDENCE_PROFILES)
    else:
        trials = read_rows(args.trials or args.data / "trials.jsonl")
        result = compare(views, read_rows(args.data / "results.jsonl"), trials)
        print(json.dumps(result, indent=2))
