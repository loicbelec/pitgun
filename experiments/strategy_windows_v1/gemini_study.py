"""Score recorded Gemini proposals offline. Only --probe FILE contacts Google."""
import argparse
import hashlib
import http.client
import json
import os
import re
import sys
import time
from pathlib import Path

import jsonschema

from holdout import DATA, REQUESTS, compare as local_report, observations
from probe_brief import EVIDENCE_PROFILES, compact, digest, facts, menu, projection
from study import check, outcomes, read_rows, score, validate_choice

MODEL = "gemini-3.5-flash-lite"
HOST = "generativelanguage.googleapis.com"
PATH = f"/v1beta/models/{MODEL}:generateContent"
VERSION = re.compile(re.escape(MODEL) + r"(?:[-.][A-Za-z0-9_.-]{1,64})?")
BRIEFS = "223b9ce558d8651f3732db707c5033256a666ee74cf7df1742761b0a39f09f8e"


def request(profile, payload):
    check(profile in EVIDENCE_PROFILES, "Unknown context")
    src = projection(profile, payload)
    system, user = src["messages"]
    return dict(systemInstruction=dict(parts=[dict(text=system["content"])]),
                contents=[dict(role="user", parts=[dict(text=user["content"])])],
                generationConfig=dict(temperature=0, maxOutputTokens=512,
                                      responseMimeType="application/json", responseJsonSchema=src["format"]))


def send(body, key):
    conn = http.client.HTTPSConnection(HOST, timeout=20)
    try:
        conn.request("POST", PATH, compact(body).encode(),
                     {"Content-Type": "application/json", "x-goog-api-key": key})
        response = conn.getresponse()
        if response.status != 200:
            raise ValueError(f"HTTP {response.status}")
        raw = response.read(65537)
        check(len(raw) <= 65536, "Response too large")
        return json.loads(raw)
    finally:
        conn.close()


def unique_keys(items):
    result = dict(items)
    check(len(items) == len(result), "Duplicate response key")
    return result


def answer(raw, body, payload):
    candidate, = raw["candidates"]
    parts = candidate["content"]["parts"]
    check(candidate["finishReason"] == "STOP" and all(
        set(part) <= {"text", "thought", "thoughtSignature"} for part in parts), "Unsupported reply")
    proposal = json.loads("".join(part["text"] for part in parts if not part.get("thought")),
                          object_pairs_hook=unique_keys)
    jsonschema.Draft202012Validator(body["generationConfig"]["responseJsonSchema"]).validate(proposal)
    selected = menu(payload)[proposal["choice"]]
    version = raw["modelVersion"]
    check(VERSION.fullmatch(version), "Unknown revision")
    return dict(model_version=version, proposal=proposal, resolved_action=selected["action"],
                resulting_plan=selected, cited_measurement=facts(payload)[proposal["evidence"]])


def conditions(views):
    for i, (name, view) in enumerate(views.items()):
        for profile in (EVIDENCE_PROFILES if i % 2 == 0 else EVIDENCE_PROFILES[::-1]):
            yield name, profile, view


def probe(views, path):
    sequence = list(conditions(views))
    check(len(sequence) == 12, "Unexpected campaign size")
    capture(sequence, path)


def capture(sequence, path):
    key = os.environ.get("GEMINI_API_KEY")
    check(key and key.isascii() and key.isprintable(), "Set GEMINI_API_KEY before using --probe")
    with path.open("x", encoding="utf-8") as log:
        for i, (name, profile, view) in enumerate(sequence):
            if i:
                time.sleep(13)
            body = request(profile, view["payload"])
            row = dict(name=name, model=MODEL, profile=profile, brief_digest=digest(view),
                       request_digest=digest(body), applied=False)
            start = time.monotonic()
            try:
                raw = send(body, key)
                row["elapsed_ms"] = round((time.monotonic() - start) * 1000)
                row.update(answer(raw, body, view["payload"]))
            except (OSError, http.client.HTTPException, ValueError, KeyError, TypeError,
                    jsonschema.ValidationError) as error:
                # Never store provider error bodies, credentials or hidden reasoning.
                row["elapsed_ms"] = round((time.monotonic() - start) * 1000)
                row["error"] = str(error) if re.fullmatch(r"HTTP [0-9]{3}", str(error)) else type(error).__name__
            print(compact(row), file=log, flush=True)
            print(name, profile, row.get("proposal", row.get("error")), row.get("elapsed_ms"), file=sys.stderr)
            if "error" in row:
                raise SystemExit("Probe stopped. Partial record preserved, no retries or fallback.")


def validate(view, trial):
    body = request(trial["profile"], view["payload"])
    check(trial["model"] == MODEL and trial["applied"] is False
          and type(trial["elapsed_ms"]) is int and trial["elapsed_ms"] >= 0
          and trial["brief_digest"] == digest(view) and trial["request_digest"] == digest(body)
          and VERSION.fullmatch(trial["model_version"]),
          "Gemini provenance mismatch")
    return validate_choice(view["payload"], trial, body["generationConfig"]["responseJsonSchema"])


def compare(views, results, trials):
    check([(t["name"], t["profile"]) for t in trials] == [(n, p) for n, p, _ in conditions(views)],
          "Incomplete or mixed campaign")
    outcomes(views, results, REQUESTS)
    failures = {}
    for trial in trials:
        view = views[trial["name"]]
        if "error" not in trial:
            validate(view, trial)
            continue
        check(trial["applied"] is False and trial["model"] == MODEL
              and trial["brief_digest"] == digest(view)
              and trial["request_digest"] == digest(request(trial["profile"], view["payload"]))
              and "proposal" not in trial and "resolved_action" not in trial, "Invalid failure record")
        failures[trial["name"], trial["profile"]] = trial["error"]
    versions = {t["model_version"] for t in trials if "error" not in t}
    check(len(versions) == 1, "Missing or mixed model revisions")
    # Compare the same scenarios on both sides. Do not impute a Keep for a failed call.
    paired = {n: v for n, v in views.items() if not any((n, p) in failures for p in EVIDENCE_PROFILES)}
    check(bool(paired), "No paired observations")
    report = dict(model_version=versions.pop(), valid=len(trials) - len(failures), attempts=len(trials),
                  paired_cases=list(paired), failures=[dict(name=n, profile=p, error=e)
                                                       for (n, p), e in failures.items()])
    group = [r for r in results if r["name"] in paired]
    for profile in EVIDENCE_PROFILES:
        sample = [t for t in trials if t["profile"] == profile and t["name"] in paired]
        report[profile] = score(paired, group, sample, [MODEL], profile,
                                cases=REQUESTS, validator=validate)[MODEL]
    return report


def matched_local(views, results, trials, paired_cases):
    # Keep the complete local benchmark intact. Re-score the shared cases separately.
    local_report(views, results, trials)
    selected = {n: views[n] for n in paired_cases}
    return local_report(selected, [r for r in results if r["name"] in selected],
                        [t for t in trials if t["name"] in selected])["models"]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--with-local", action="store_true", help="Include local models on the same pairs")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--probe", type=Path, help="Send 12 Google API requests and write a new file")
    mode.add_argument("--trials", type=Path, help="Score a separate recording offline")
    args = parser.parse_args()
    source = DATA / "briefs.jsonl"
    check(hashlib.sha256(source.read_bytes()).hexdigest() == BRIEFS, "Changed fixture")
    views = observations(source)
    if args.probe:
        probe(views, args.probe)
    else:
        records = read_rows(args.trials or DATA / "gemini.jsonl")
        results = read_rows(DATA / "results.jsonl")
        report = compare(views, results, records)
        if args.with_local:
            report["local"] = matched_local(views, results, read_rows(DATA / "trials.jsonl"),
                                             report["paired_cases"])
        print(json.dumps(report, indent=2))
