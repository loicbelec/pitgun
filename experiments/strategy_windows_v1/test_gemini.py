import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import jsonschema

import gemini_study as gemini
from probe_brief import projection


class GeminiAdapterTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.views = gemini.observations(gemini.DATA / "briefs.jsonl")
        cls.payload = cls.views["monza-hard"]["payload"]
        cls.body = gemini.request("evidence", cls.payload)

    def test_same_choices_instructions_and_context_as_local(self):
        for name, profile, view in gemini.conditions(self.views):
            body = gemini.request(profile, view["payload"])
            original = projection(profile, view["payload"])
            self.assertEqual(body["systemInstruction"]["parts"][0]["text"], original["messages"][0]["content"])
            self.assertEqual(body["contents"][0]["parts"][0]["text"], original["messages"][1]["content"])
            self.assertEqual(body["generationConfig"]["responseJsonSchema"], original["format"])
            for field in (name, "execution_id", "outcome", "seed", "gain_ms", "api_key", "brief_digest"):
                self.assertNotIn(field, gemini.compact(body))

    def test_response_contract_and_recorded_evidence(self):
        text = '{"choice":"keep_plan","evidence":"mounted_set"}'
        def parse(content, finish="STOP", extra=None):
            parts = [dict(thought=True, text="unrecorded"), dict(text=content)]
            if extra:
                parts.append(extra)
            raw = dict(modelVersion=gemini.MODEL, candidates=[dict(
                content=dict(parts=parts), finishReason=finish)])
            return gemini.answer(raw, self.body, self.payload)

        record = parse(text)
        self.assertNotIn("unrecorded", str(record))
        self.assertEqual(record["resolved_action"], {"kind": "keep_plan"})
        self.assertEqual(record["cited_measurement"]["tire_id"], "hard")
        for bad in [text.replace("keep_plan", "advance_999"), text.replace("mounted_set", "future"),
                    text[:-1] + ',"choice":"keep_plan"}', text[:-1] + ',"gain":1000}', '{}']:
            with self.assertRaises((ValueError, jsonschema.ValidationError)):
                parse(bad)
        with self.assertRaises(ValueError):
            parse(text, finish="MAX_TOKENS")
        with self.assertRaises(ValueError):
            parse(text, extra=dict(functionCall={}))

    def test_no_automatic_retry_no_overwrite_no_secret_in_error(self):
        with tempfile.TemporaryDirectory() as directory, patch.dict("os.environ", {"GEMINI_API_KEY": "test-secret"}), \
                patch.object(gemini, "send", side_effect=ValueError("test-secret")) as send, \
                patch("sys.stderr"):
            output = Path(directory) / "trials.jsonl"
            with self.assertRaises(SystemExit):
                gemini.probe(self.views, output)
            self.assertNotIn("test-secret", output.read_text())
            self.assertNotIn("proposal", json.loads(output.read_text()))
            with self.assertRaises(FileExistsError):
                gemini.probe(self.views, output)
            send.assert_called_once()


class GeminiReplayTest(unittest.TestCase):
    def test_complete_unmodified_recording_required(self):
        views = gemini.observations(gemini.DATA / "briefs.jsonl")
        results = gemini.read_rows(gemini.DATA / "results.jsonl")
        trials = gemini.read_rows(gemini.DATA / "gemini.jsonl")
        self.assertEqual(len(trials), 12)
        with patch.object(gemini, "send", side_effect=AssertionError("Unexpected network access")):
            summary = gemini.compare(views, results, trials)
        paired = summary["paired_cases"]
        self.assertEqual(summary["valid"] + len(summary["failures"]), 12)
        local = gemini.matched_local(views, results, gemini.read_rows(gemini.DATA / "trials.jsonl"), paired)
        for profile in local.values():
            for model in profile.values():
                self.assertEqual(list(model["choices"]), paired)
        for error in summary["failures"]:
            self.assertNotIn(error["name"], paired)
        for profile in gemini.EVIDENCE_PROFILES:
            sample = [t for t in trials if t["profile"] == profile and t["name"] in paired]
            selected = [r for trial in sample for r in results
                        if r["name"] == trial["name"] and r["action"] == trial["resolved_action"]]
            self.assertEqual(len(selected), len(paired))
            keep = [r for r in results if r["action"]["kind"] == "keep_plan" and r["name"] in paired]
            gain = sum(r["time_ms"] for r in keep) - sum(r["time_ms"] for r in selected)
            self.assertEqual(summary[profile]["gain_ms"], gain)
        for field in ("model_version", "brief_digest", "request_digest", "cited_measurement",
                      "resulting_plan", "resolved_action", "applied"):
            altered = [dict(trials[0], **{field: "changed"})] + trials[1:]
            with self.assertRaises(ValueError):
                gemini.compare(views, results, altered)
        for bad in (trials[:-1], trials[::-1], trials + trials[:1]):
            with self.assertRaises(ValueError):
                gemini.compare(views, results, bad)
