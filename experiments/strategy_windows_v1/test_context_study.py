import copy
import json
import unittest

from context_study import compare, missing, recorded_results
from probe_brief import MINISTRAL, QWEN, compact, model_request
from study import DATA, EVIDENCE_PROFILES, read_rows, read_views


class ContextTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.views = read_views(DATA / "briefs.jsonl")
        cls.results = recorded_results()

    def test_same_prompt_menu_and_measured_sources(self):
        for view in self.views.values():
            payload = view["payload"]
            before = compact(payload)
            for model in [QWEN, MINISTRAL]:
                base, rich = [model_request(p, payload, model) for p in EVIDENCE_PROFILES]
                self.assertEqual(base["messages"][0], rich["messages"][0])
                self.assertEqual(base["format"], rich["format"])
                self.assertEqual(base["options"], rich["options"])
                self.assertEqual(rich.get("think"), False if model == QWEN else None)
                data = json.loads(rich["messages"][1]["content"])
                del data["window_reference"], data["wear_scale"]
                for choice in data["choices"]:
                    del choice["later_planned_stops_removed"], choice["next_set_runs_to_finish"]
                self.assertEqual(data, json.loads(base["messages"][1]["content"]))
            self.assertEqual(compact(payload), before)

    def test_saturation_does_not_imply_a_performance_forecast(self):
        p = self.views["sakhir-soft"]["payload"]
        data = json.loads(model_request("context-v1", p, QWEN)["messages"][1]["content"])
        self.assertTrue(data["wear_scale"]["at_display_limit"])
        self.assertEqual(data["window_reference"], dict(best_observed_lap=21, last_minus_best_observed_ms=0,
                                                       sample_count=5, samples_at_display_limit=5))
        self.assertEqual(data["trend"]["mean_wear_increase_bp_per_lap"], 0)
        keep, advance, *replace = data["choices"]
        for c in [keep, advance]:
            self.assertEqual(c["later_planned_stops_removed"], [])
            self.assertFalse(c["next_set_runs_to_finish"])
        for c in replace:
            self.assertEqual(c["later_planned_stops_removed"], [40])
            self.assertTrue(c["next_set_runs_to_finish"])

    def test_no_comparable_laps(self):
        p = dict(self.views["sakhir-hard"]["payload"], comparable_laps=[], trend=None)
        data = json.loads(model_request("context-v1", p, MINISTRAL)["messages"][1]["content"])
        self.assertNotIn("window_reference", data)
        self.assertFalse(data["wear_scale"]["at_display_limit"])

    def test_replay_requires_matched_conditions(self):
        trials = read_rows(DATA / "context-trials.jsonl")
        first_campaign = read_rows(DATA / "results.jsonl")
        self.assertEqual(missing(self.views, self.results, trials), [])
        self.assertTrue(missing(self.views, first_campaign, trials))
        with self.assertRaisesRegex(ValueError, "Unmeasured action"):
            compare(self.views, first_campaign, trials)
        report = compare(self.views, self.results, trials)
        self.assertEqual(len(trials), 24)
        for profile in EVIDENCE_PROFILES:
            self.assertEqual(set(report[profile]), {QWEN, MINISTRAL})
        baseline, enriched = (report[k] for k in EVIDENCE_PROFILES)
        self.assertEqual(baseline[QWEN]["choices"], enriched[QWEN]["choices"])
        self.assertEqual(enriched[QWEN]["gain_ms"], 8758)
        self.assertEqual(baseline[MINISTRAL]["gain_ms"], 1701)
        self.assertEqual(enriched[MINISTRAL]["gain_ms"], 101968)
        self.assertEqual(enriched[MINISTRAL]["choices"]["jeddah-soft"], "replace_hard")
        self.assertEqual(enriched[MINISTRAL]["best_measured"], 3)
        altered = copy.deepcopy(trials)
        altered[0]["profile"] = "context-v1"
        for incorrect in (altered, trials[:-1], trials + trials[:1]):
            with self.assertRaises(ValueError):
                compare(self.views, self.results, incorrect)
