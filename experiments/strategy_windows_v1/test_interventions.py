import unittest

from interventions import ARMS, WINDOWS, compare, inputs


class InterventionTest(unittest.TestCase):
    def setUp(self):
        self.name = "MONZA-3-later6"
        self.baseline = dict(laps=53, request="input", outcome="fixed")
        self.rows = {}
        for arm, stops, reviews in zip(ARMS, [[23, 40], [19], [19, 40]], [[21, 38], [], [38]]):
            self.rows[self.name, arm] = dict(
                request="input", run="run", prefix="past", rivals="other cars",
                checkpoint={}, first_wear_cap_lap=None,
                observation=dict(lap=18, stop=23, plan=[23, 40]), stops=stops,
                status=dict(type="finished"), laps=53, time_ms=1000, position=1,
                outcome="fixed" if arm == "keep" else arm,
                decisions=[dict(lap=18, planned=False, rival=True)]
                + [dict(lap=n, planned=True, rival=False) for n in reviews],
            )

    def test_identical_inputs(self):
        reference = {r["name"]: r["request"] for r in inputs("keep")}
        self.assertEqual(set(reference), set(WINDOWS))
        for choice in ARMS:
            self.assertEqual({r["name"]: r["request"] for r in inputs(choice)}, reference)

    def test_deltas_are_from_player_time(self):
        self.rows[self.name, "advance"]["time_ms"] -= 23
        self.assertEqual(compare(self.name, self.rows, self.baseline)["results"]["advance"]["delta_ms"], -23)

    def test_reject_changed_prefix_or_opponents(self):
        for key in ("prefix", "rivals", "run", "observation"):
            row = self.rows[self.name, "advance"]
            original = row[key]
            row[key] = "other"
            with self.assertRaisesRegex(ValueError, "mismatched"):
                compare(self.name, self.rows, self.baseline)
            row[key] = original

    def test_later_stop_must_keep_its_review(self):
        self.rows[self.name, "advance"]["decisions"].pop()
        with self.assertRaisesRegex(ValueError, "review"):
            compare(self.name, self.rows, self.baseline)

    def test_last_stop_must_have_identical_outcome(self):
        for arm in ARMS:
            row = self.rows[self.name, arm]
            row["stops"] = row["stops"][:1]
            row["observation"]["plan"] = [23]
            row["decisions"] = [d for d in row["decisions"] if d["lap"] < 38]
        with self.assertRaisesRegex(ValueError, "last-stop"):
            compare(self.name, self.rows, self.baseline)
