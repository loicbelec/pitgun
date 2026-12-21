import copy
import json
import unittest

from probe_brief import projection
from study import ARMS, CASES, DATA, HERE, MODELS, digest, extra_cases, outcomes, read_rows, read_views, score, validate_trial


class PairedStudyTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.views = read_views(DATA / "briefs.jsonl")
        cls.results = read_rows(DATA / "results.jsonl")
        cls.trials = read_rows(DATA / "trials.jsonl")

    def test_control_is_outside_new_cases(self):
        control = json.loads((DATA / "monza-control.json").read_text())
        view = json.loads((HERE / "monza-brief.json").read_text())
        self.assertNotIn(view, self.views.values())
        self.assertEqual(validate_trial(view, dict(control, brief_digest=digest(view))),
                         {"kind": "keep_plan"})

    def test_controlled_inputs(self):
        for name, case in CASES["keep"].items():
            for arm in ARMS:
                self.assertEqual({**CASES[arm][name], "action": case["action"]}, case)
        for race in ["sakhir", "jeddah"]:
            hard = copy.deepcopy(CASES["keep"][race + "-hard"]["request"])
            player = next(p for p in hard["input"]["competitors"] if p["is_player"])
            player["stint_strategy"]["stints"][0]["tire_id"] = "soft"
            self.assertEqual(hard, CASES["keep"][race + "-soft"]["request"])

    def test_barcelona_changes_only_the_declared_future(self):
        early = self.views["barcelona-early"]["payload"]
        late = self.views["barcelona-late"]["payload"]
        self.assertEqual({k for k in early if early[k] != late[k]}, {"remaining_plan", "options"})

    def test_blind_projections(self):
        for name, view in self.views.items():
            content = projection("evidence", view["payload"])["messages"][1]["content"]
            for private in [name, "seed", "digest", "position", "outcome", "execution_id", "time_ms_total"]:
                self.assertNotIn(private, content)
            observation = json.loads(content)
            self.assertEqual(len(observation["comparable_laps"]), 5)
            self.assertEqual(observation["comparable_laps"][-1]["lap"], CASES["keep"][name]["at"])

    def test_no_confounded_comparisons(self):
        for field in ["prefix", "rivals", "brief_digest", "status", "stops", "laps"]:
            changed = copy.deepcopy(self.results)
            changed[0][field] = None
            with self.subTest(field=field), self.assertRaises(ValueError):
                outcomes(self.views, changed)
        for rows in (self.results[1:], self.results + self.results[:1]):
            with self.assertRaises(ValueError):
                outcomes(self.views, rows)

    def test_trial_is_bound_to_its_evidence_and_prompt(self):
        trial = self.trials[0]
        view = self.views[trial["name"]]
        for field in ["cited_measurement", "resulting_plan", "resolved_action", "request_digest",
                      "brief_digest", "installed_digest", "applied"]:
            with self.subTest(field=field), self.assertRaises(ValueError):
                validate_trial(view, {**trial, field: None})

    def test_unplanned_compound_requires_its_own_race(self):
        extra = extra_cases(self.views, self.trials)
        self.assertEqual(len(extra), 1)
        case, = extra
        self.assertEqual(case["name"], "jeddah-soft")
        self.assertEqual(case["action"], dict(kind="pit_next_lap", tire_id="soft"))
        with self.assertRaisesRegex(ValueError, "Unmeasured action"):
            score(self.views, self.results[:-1], self.trials)

    def test_replay_recorded_trials(self):
        report = score(self.views, self.results, self.trials)
        self.assertEqual(set(report), {"trend", *ARMS, *MODELS})
        self.assertEqual(report["keep"]["gain_ms"], 0)
        self.assertEqual(report["advance"]["gain_ms"], 176823)
        self.assertEqual(report["trend"]["gain_ms"], 134304)
        self.assertEqual(report["ministral-3:14b"]["gain_ms"], 1701)
        self.assertEqual(report["mistral:7b"]["gain_ms"], -152596)
        for result in report.values():
            self.assertEqual(result["regret_ms"] + result["gain_ms"], report["keep"]["regret_ms"])
        for trials in (self.trials[:-1], self.trials + self.trials[:1]):
            with self.assertRaises(ValueError):
                score(self.views, self.results, trials)
