import copy
import json
import unittest

from holdout import ARMS, DATA, EVIDENCE_PROFILES, PINS, REQUESTS, compare, observations, read_rows
from probe_brief import compact, model_request
from study import DATA as PREVIOUS


class HoldoutTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.views = observations(DATA / "briefs.jsonl")

    def test_only_action_changes_between_runs(self):
        for name, case in REQUESTS["keep"].items():
            for arm in ARMS:
                self.assertEqual({**REQUESTS[arm][name], "action": case["action"]}, case)
        for circuit in ("monza", "sakhir"):
            request = copy.deepcopy(REQUESTS["keep"][circuit + "-hard"]["request"])
            player = next(p for p in request["input"]["competitors"] if p["is_player"])
            player["stint_strategy"]["stints"][0]["tire_id"] = "soft"
            self.assertEqual(request, REQUESTS["keep"][circuit + "-soft"]["request"])

    def test_separate_executions_and_no_future_in_prompts(self):
        previous = read_rows(PREVIOUS / "briefs.jsonl")
        for view in self.views.values():
            for row in previous:
                for key in ("execution_id", "run_digest"):
                    self.assertNotEqual(view["metadata"][key], row["view"]["metadata"][key])
            p = view["payload"]
            for model in PINS:
                for profile in EVIDENCE_PROFILES:
                    wire = model_request(profile, p, model)
                    content = wire["messages"][1]["content"]
                    for private in ("request_digest", "run_digest", "execution_id", "outcome",
                                    "position", "seed", "gain_ms", "regret_ms"):
                        self.assertNotIn(private, content)
                    data = json.loads(content)
                    self.assertEqual(len(data["choices"]), 5)
                    self.assertEqual(data["comparable_laps"][-1]["lap"], p["completed_laps"])


class ScoreTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.views = observations(DATA / "briefs.jsonl")
        cls.results = read_rows(DATA / "results.jsonl")
        cls.trials = read_rows(DATA / "trials.jsonl")

    def test_require_every_action_and_all_comparisons(self):
        for rows in [self.results[:-1], self.results + self.results[:1]]:
            with self.assertRaises(ValueError):
                compare(self.views, rows, self.trials)
        mixed = copy.deepcopy(self.trials)
        mixed[0]["brief_digest"] = "other"
        for trials in [self.trials[:-1], self.trials + self.trials[:1], mixed]:
            with self.assertRaises(ValueError):
                compare(self.views, self.results, trials)

    def test_check_all_policy_totals_against_raw_outcomes(self):
        report = compare(self.views, self.results, self.trials)
        self.assertEqual(len(self.results), 30)
        self.assertEqual(len(self.trials), 36)
        for name, ref in report["scenarios"].items():
            times = {compact(r["action"]): r["time_ms"] for r in self.results if r["name"] == name}
            self.assertEqual(len(times), len(ARMS))
            keep = times[compact({"kind": "keep_plan"})]
            for arm in ARMS:
                elapsed = times[compact(REQUESTS[arm][name]["action"])]
                self.assertEqual(ref["gain_ms"][arm], keep - elapsed)
                self.assertEqual(arm in ref["best"], elapsed == min(times.values()))
        for profile, models in report["models"].items():
            for model, metrics in models.items():
                sample = [t for t in self.trials if t["model"] == model and t["profile"] == profile]
                gain = places = 0
                counts = dict(faster=0, equal=0, slower=0)
                for t in sample:
                    group = [r for r in self.results if r["name"] == t["name"]]
                    selected, = [r for r in group if r["action"] == t["resolved_action"]]
                    keep, = [r for r in group if r["action"]["kind"] == "keep_plan"]
                    delta = keep["time_ms"] - selected["time_ms"]
                    counts["faster" if delta > 0 else "slower" if delta < 0 else "equal"] += 1
                    gain += delta
                    places += keep["position"] - selected["position"]
                self.assertEqual(metrics["vs_plan"], counts)
                self.assertEqual(metrics["gain_ms"], gain)
                self.assertEqual(metrics["places_gained"], places)
