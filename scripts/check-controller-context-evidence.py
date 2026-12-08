#!/usr/bin/env python3
"""Check candidate schema instances and past-only history, not model quality."""
import copy
import json
from pathlib import Path
import sys

import jsonschema

ROOT = Path(__file__).resolve().parents[1]
SCHEMA = json.loads((ROOT / "schemas/racing-controller-context/v1.json").read_text())
VALIDATOR = jsonschema.Draft202012Validator(SCHEMA)


def validate(context):
    VALIDATOR.validate(context)
    rows = context["recent_laps"]
    end = context["measurement"]["lap"]
    if [r["lap"] for r in rows] != list(range(end - len(rows) + 1, end + 1)):
        raise ValueError("history is not ordered consecutive completed laps")
    if rows[-1] != context["measurement"]:
        raise ValueError("measurement differs from latest retained fact")
    if context["observed_at_us"] != context["measurement"]["end_at_us"]:
        raise ValueError("observation does not bind the captured measurement time")
    if any(r["end_at_us"] > context["observed_at_us"] for r in rows):
        raise ValueError("history exceeds observation horizon")
    if any(a["end_at_us"] >= b["end_at_us"] for a, b in zip(rows, rows[1:])):
        raise ValueError("completed fact times do not increase")
    for row in rows:
        if row["state_phase"] == "after_lap" and row["state_tire_id"] != row["completed_lap_tire_id"]:
            raise ValueError("compound changed without a completed service")
    if "scheduled_cadence" in context["review_reasons"] and context["consultation_policy_digest"] is None:
        raise ValueError("scheduled consultation has no bound policy")


def main():
    if len(sys.argv) != 2:
        raise SystemExit("Usage: python scripts/check-controller-context-evidence.py QUALIFICATION_DIRECTORY")
    directory = Path(sys.argv[1])
    report = json.loads((directory / "report.json").read_text())
    if report.get("passed") is not True or not report.get("governedEvidenceExactNativeWasm"):
        raise ValueError("qualification did not establish governed evidence parity")
    checked = 0
    decisions = 0
    for row in report["records"]:
        for context in row["contexts"]:
            validate(context)
            checked += 1
        native = json.loads((directory / (row["id"] + "-native.json")).read_text())
        for observation in native["boundaries"]:
            validate(observation["context"])
            decisions += 1
        config = json.loads(json.loads((directory / (row["id"] + "-input.json")).read_text())["configJson"])
        for key, schema in [("controller_context", "racing-controller-context-policy"), ("consultation", "racing-consultation-policy")]:
            jsonschema.validate(config[key], json.loads((ROOT / "schemas" / schema / "v1.json").read_text()))
    template = report["records"][0]["contexts"][-1]
    mutations = []
    for kind in ["future", "duplicate", "measurement", "unknown", "phase", "missing-policy"]:
        bad = copy.deepcopy(template)
        if kind == "future": bad["recent_laps"][0]["end_at_us"] = bad["observed_at_us"] + 1
        if kind == "duplicate": bad["recent_laps"][0] = copy.deepcopy(bad["recent_laps"][-1])
        if kind == "measurement": bad["measurement"]["fuel_mass_kg"] += 1
        if kind == "unknown": bad["future_result"] = "not authorized"
        if kind == "phase":
            bad["recent_laps"][-1]["state_phase"] = "after_lap"
            bad["recent_laps"][-1]["state_tire_id"] = "undeclared"
            bad["measurement"] = copy.deepcopy(bad["recent_laps"][-1])
        if kind == "missing-policy":
            bad["review_reasons"] = ["scheduled_cadence"]
            bad["consultation_policy_digest"] = None
        try:
            validate(bad)
        except (ValueError, jsonschema.ValidationError):
            mutations.append(kind)
        else:
            raise AssertionError("corrupt context accepted: " + kind)
    print(json.dumps({"passed": True, "readContextInstances": checked, "decisionContextInstances": decisions, "policyInstances": len(report["records"]) * 2, "rejectedMutations": mutations,
                      "scope": "Source schemas and semantic history only; no provider or physical solve"}))


if __name__ == "__main__":
    main()
