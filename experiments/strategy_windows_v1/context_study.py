"""Compare two projections of the same observation. No inference without --probe."""
import argparse
import json
from pathlib import Path

from study import (CONTEXT_MODELS, DATA, EVIDENCE_PROFILES, check, extra_cases,
                   probe, read_rows, read_views, score)


def recorded_results():
    return read_rows(DATA / "results.jsonl") + read_rows(DATA / "context-results.jsonl")


def compare(views, results, trials):
    check(all(t["profile"] in EVIDENCE_PROFILES for t in trials), "Unexpected profile")
    report = {}
    for profile in EVIDENCE_PROFILES:
        sample = [t for t in trials if t["profile"] == profile]
        scores = score(views, results, sample, CONTEXT_MODELS, profile)
        report[profile] = {m: scores[m] for m in CONTEXT_MODELS}
    return report


def missing(views, results, trials):
    return [case for case in extra_cases(views, trials)
            if not any(row["action"] == case["action"] and row["name"] == case["name"]
                       for row in results)]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--probe", action="store_true", help="Query pinned local models")
    mode.add_argument("--rebuild", action="store_true", help="Generate all extra arms beyond the original study")
    mode.add_argument("--missing", action="store_true", help="Emit unsimulated native requests")
    parser.add_argument("--trials", type=Path, default=DATA / "context-trials.jsonl")
    parser.add_argument("--additional-results", type=Path)
    args = parser.parse_args()
    views = read_views(DATA / "briefs.jsonl")
    if args.probe:
        probe(views, CONTEXT_MODELS, EVIDENCE_PROFILES)
    else:
        trials = read_rows(args.trials)
        results = read_rows(DATA / "results.jsonl") if args.rebuild else recorded_results()
        if args.additional_results:
            results.extend(read_rows(args.additional_results))
        evaluate = missing if args.missing or args.rebuild else compare
        print(json.dumps(evaluate(views, results, trials), indent=2))
