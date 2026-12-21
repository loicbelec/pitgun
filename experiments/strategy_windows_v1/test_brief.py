import json
import unittest

import jsonschema
from probe_brief import projection, menu, load_payload


class StrategyBriefTest(unittest.TestCase):
    def test_actions_are_the_exact_observed_choices(self):
        wire = projection("actions")
        payload = json.loads(wire["messages"][1]["content"])
        validator = jsonschema.Draft202012Validator(wire["format"])
        for option in payload["options"]:
            validator.validate(dict(action=option["action"], rationale="Observed plan"))
        for action in [dict(kind="advance_next_stop", planned_pit_lap=40),
                       dict(kind="advance_next_stop", planned_pit_lap=23, tire_id="soft"),
                       dict(kind="pit_next_lap", tire_id="intermediate"),
                       dict(kind="keep_plan", extra=True)]:
            self.assertFalse(validator.is_valid(dict(action=action, rationale="Invalid")))

    def test_no_future_laps_or_evidence_metadata_sent(self):
        text = projection()["messages"][1]["content"]
        self.assertLessEqual(len(text.encode()), 8192)
        for field in ("digest", "seed", "execution_id", "service_at_us", "competitor_id", "outcome"):
            self.assertNotIn(field, text)
        p = json.loads(text)
        self.assertEqual([s["lap"] for s in p["comparable_laps"]], list(range(14, 19)))
        self.assertEqual(p["trend"]["last_minus_first_ms"], -93)
        self.assertEqual(p["trend"]["mean_wear_increase_bp_per_lap"], 243)
        self.assertFalse(p["trend"]["every_lap_slower"])
        self.assertEqual([o["next_set"]["laps"] for o in p["choices"]], [17, 21, 34, 34, 34])

    def test_human_readable_choices_preserve_the_exact_original_command(self):
        wire = projection("choices")
        choices = menu(load_payload())
        self.assertEqual(choices["advance_23_to_19"]["action"],
                         dict(kind="advance_next_stop", planned_pit_lap=23))
        self.assertEqual(choices["replace_at_19_medium"]["action"],
                         dict(kind="pit_next_lap", tire_id="medium"))
        validator = jsonschema.Draft202012Validator(wire["format"])
        for key in choices:
            validator.validate(dict(choice=key, rationale="Observed plan"))
        self.assertFalse(validator.is_valid(dict(choice="advance_40_to_19", rationale="Wrong stop")))
        self.assertNotIn("planned_pit_lap", wire["messages"][1]["content"])

    def test_only_available_evidence_can_be_referenced(self):
        p = load_payload()
        p["trend"] = None
        p["rival_stops"] = []
        wire = projection("evidence", p)
        validator = jsonschema.Draft202012Validator(wire["format"])
        validator.validate(dict(choice="keep_plan", evidence="mounted_set"))
        for unavailable in ["last_minus_first_ms", "rival_stops", "predicted_gain"]:
            self.assertFalse(validator.is_valid(dict(choice="keep_plan", evidence=unavailable)))
        self.assertFalse(validator.is_valid(dict(choice="keep_plan", evidence="mounted_set", wear_bp=123)))

    def test_archived_proposals_match_the_exact_probe_requests(self):
        from probe_brief import HERE, digest
        recorded = json.loads((HERE / "monza-probes.json").read_text())
        for trial in recorded["trials"]:
            wire = projection(trial["profile"])
            self.assertEqual(wire["model"], recorded["model"])
            self.assertEqual(digest(wire), trial["request_digest"])
            jsonschema.Draft202012Validator(wire["format"]).validate(trial["proposal"])
