#!/usr/bin/env python3
"""Export bounded real native/WASM observation vectors, never telemetry or secrets."""
import hashlib
import json
from pathlib import Path
import sys

if len(sys.argv) != 3:
    raise SystemExit("Usage: export-observation-fixtures.py QUALIFICATION_DIRECTORY NEW_FIXTURE")
directory, target = map(Path, sys.argv[1:])
raw = (directory / "report.json").read_bytes()
report = json.loads(raw)
if report.get("passed") is not True or not all(r.get("sharedEnvelopeExactNativeWasm") for r in report["records"]):
    raise ValueError("Actual native/WASM envelope equality is required")
record = next(r for r in report["records"] if r["id"] == "every-lap")
native = json.loads((directory / "every-lap-native.json").read_text())
cases = []
for parent, context in zip(native["boundaries"], record["consultationEnvelopes"], strict=True):
    assert context["observation"]["payload"] == parent["context"]
    cases.append({"id": f"completed-lap-{parent['completed_laps']}", "native_parent": parent,
                  "native_parent_digest": context["observation"]["metadata"]["source_records"][0], "context": context})
target.parent.mkdir(parents=True, exist_ok=True)
with target.open("x") as file:
    json.dump({"schema": "pitgun.local-observation-fixtures/v1", "scope": "Local five-lap fixture, real native/WASM facts; not service authorization, an energy proof or model quality",
               "source": {"runtime_digest": report["runtimeDigest"], "bindings_digest": report["bindingsDigest"],
                          "catalog_version": report["catalogVersion"], "qualification_digest": "sha256:" + hashlib.sha256(raw).hexdigest(), "provider_calls": 0}, "cases": cases}, file, indent=2)
    file.write("\n")
print(f"Exported {len(cases)} native observation vectors to {target}")
