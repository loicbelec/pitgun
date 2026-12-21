"""Probe local models with frozen observations, then independently score choices."""
import argparse
import json
import sys
from pathlib import Path
from statistics import median

import jsonschema

from cases import HERE
from paired import ARMS, inputs, trend_policy
from probe_brief import (EVIDENCE_PROFILES, GENERATION, MINISTRAL, MODEL, QWEN, digest,
                         facts, infer, installed_digest, local, menu, model_request, validate_envelope)

MODELS = {
    MINISTRAL: "4760c35aeb9d9e9c6174c2492562c0b999e80a222804fd96b1915ab72bbcdcf7",
    MODEL: "6577803aa9a036369e481d648a2baebb381ebc6e897f2bb9a766a2aa7bfbc1cf",
}
CONTEXT_MODELS = {
    QWEN: "56671c2ab9385f9cfcb404638e32cd62d88e3501d44822208363c010179a3c90",
    MINISTRAL: MODELS[MINISTRAL],
}
DATA = HERE / "paired"
CASES = {arm: {c["name"]: c for c in inputs(arm)} for arm in ARMS}


def check(condition, message):
    if not condition:
        raise ValueError(message)


def read_rows(path):
    return [json.loads(line) for line in path.read_text().splitlines()]


def read_views(path, cases=CASES):
    rows = read_rows(path)
    check([r["name"] for r in rows] == list(cases["keep"]), "Missing, reordered or duplicate observations")
    views = {}
    for row in rows:
        name, view = row["name"], row["view"]
        case = cases["keep"][name]
        p = validate_envelope(view)
        check(view["metadata"]["execution_id"] == case["execution"] and p["completed_laps"] == case["at"]
              and p["total_laps"] == case["request"]["input"]["laps"], f"Wrong observation for {name}")
        check(all(lap["lap"] <= case["at"] for lap in p["comparable_laps"]), "Future sample")
        views[name] = view
    return views


def probe(views, models=MODELS, profiles=("evidence",)):
    # This path accepts observations only. Never pass a case name or an outcome to infer().
    print("Local Ollama", local("version")["version"], file=sys.stderr)
    for model, pin in models.items():
        check(installed_digest(model) == pin, "Local model version changed")
        local("chat", dict(model=model, messages=[], stream=False, options=GENERATION, keep_alive="2m"))
        for i, (name, view) in enumerate(views.items()):
            for profile in (profiles if i % 2 == 0 else profiles[::-1]):
                trial = infer(profile, view["payload"], model)
                check(trial["installed_digest"] == pin, "Unexpected model")
                print(json.dumps(dict(name=name, brief_digest=digest(view), **trial)), flush=True)
                print(name, model, profile, trial["proposal"], trial["elapsed_ms"], file=sys.stderr)


def extra_cases(views, trials):
    """Simulate any legal replacement compound not in the three planned arms."""
    missing = {}
    for trial in trials:
        name = trial["name"]
        action = validate_trial(views[name], trial)
        if not any(CASES[arm][name]["action"] == action for arm in ARMS):
            check(action["kind"] == "pit_next_lap", "Unexpected unmeasured action")
            missing[name, action["tire_id"]] = dict(CASES["keep"][name], action=action)
    return list(missing.values())


def outcomes(views, rows, cases=CASES):
    groups = {name: {} for name in views}
    for row in rows:
        name = row["name"]
        view = views[name]
        p = view["payload"]
        matched = [a for a in cases if cases[a][name]["action"] == row["action"]]
        if matched:
            arm = matched[0]
        else:
            check(row["action"]["kind"] == "pit_next_lap", "Unknown action")
            arm = "replace_" + row["action"]["tire_id"]
        check(arm not in groups[name], "Duplicate action")
        check(row["brief_digest"] == digest(view), f"Wrong pre-decision state for {name}")
        check(row["status"] == {"type": "finished"} and row["laps"] == p["total_laps"]
              and row["time_ms"] > 0 and 1 <= row["position"] <= 10, "Incomplete race")
        check(any(o["action"] == row["action"] and o["remaining_stops"] == row["stops"]
                  for o in p["options"]), "Action did not produce the declared stops")
        groups[name][arm] = row
    for name, group in groups.items():
        check(set(group) >= set(cases), f"Missing outcome for {name}")
        check(len({(r["prefix"], r["rivals"]) for r in group.values()}) == 1,
              f"Different prior laps or rival times for {name}")
    return groups


def validate_trial(view, trial):
    p = view["payload"]
    model = trial["model"]
    wire = model_request(trial["profile"], p, model)
    check(trial["profile"] in EVIDENCE_PROFILES and trial["applied"] is False and trial["elapsed_ms"] >= 0
          and trial["installed_digest"] == (MODELS | CONTEXT_MODELS)[model] and trial["brief_digest"] == digest(view)
          and trial["request_digest"] == digest(wire), "Trial provenance mismatch")
    return validate_choice(p, trial, wire["format"])


def validate_choice(p, trial, schema):
    proposal = trial["proposal"]
    jsonschema.Draft202012Validator(schema).validate(proposal)
    selected = menu(p)[proposal["choice"]]
    check(selected == trial["resulting_plan"] and selected["action"] == trial["resolved_action"]
          and facts(p)[proposal["evidence"]] == trial["cited_measurement"], "Trial evidence mismatch")
    return selected["action"]


def score(views, results, trials, models=MODELS, profile="evidence", *, cases=CASES, validator=validate_trial):
    groups = outcomes(views, results, cases)
    policies = {**{a: dict.fromkeys(views, a) for a in cases},
                "trend": {name: trend_policy(v["payload"]) for name, v in views.items()},
                **{model: {} for model in models}}
    for trial in trials:
        name, model = trial["name"], trial["model"]
        check(model in models and trial["profile"] == profile, "Mixed study conditions")
        action = validator(views[name], trial)
        matches = [a for a, row in groups[name].items() if row["action"] == action]
        check(len(matches) == 1, f"Unmeasured action for {name}. Simulate it before scoring.")
        check(name not in policies[model], "Duplicate trial")
        policies[model][name] = matches[0]
    for policy, choices in policies.items():
        check(choices.keys() == views.keys(), f"Incomplete policy {policy}")

    report = {}
    for policy, choices in policies.items():
        gains, regret, positions = [], [], []
        for name, arm in choices.items():
            group = groups[name]
            selected = group[arm]
            gains.append(group["keep"]["time_ms"] - selected["time_ms"])
            positions.append(group["keep"]["position"] - selected["position"])
            regret.append(selected["time_ms"] - min(r["time_ms"] for r in group.values()))
        # Separate the value of interventions from hindsight-optimal matches.
        report[policy] = dict(choices=choices, gain_ms=sum(gains), places_gained=sum(positions),
                              vs_plan=dict(faster=sum(x > 0 for x in gains), equal=gains.count(0),
                                           slower=sum(x < 0 for x in gains)),
                              best_measured=regret.count(0), regret_ms=sum(regret))
        elapsed = [t["elapsed_ms"] for t in trials if t["model"] == policy]
        if elapsed:
            report[policy].update(median_ms=median(elapsed), max_ms=max(elapsed),
                                  over_8s=sum(t > 8000 for t in elapsed))
    return report


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--data", type=Path, default=DATA)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--probe", action="store_true", help="Run local Ollama on frozen observations")
    mode.add_argument("--extra", action="store_true", help="Generate requests for additional selected compounds")
    args = parser.parse_args()
    views = read_views(args.data / "briefs.jsonl")
    if args.probe:
        probe(views)
    elif args.extra:
        print(json.dumps(extra_cases(views, read_rows(args.data / "trials.jsonl"))))
    else:
        result = score(views, read_rows(args.data / "results.jsonl"), read_rows(args.data / "trials.jsonl"))
        print(json.dumps(result, indent=2))
