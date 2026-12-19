"""Exercise both local MCP routes against exactly the same released observation."""
import copy
import json
import subprocess
import unittest
from unittest.mock import patch

import grid
import relay


@unittest.skipUnless((grid.HERE.parents[1] / "target/debug/examples/grid-controller").is_file(),
                     "Build the grid-controller example before running the MCP tests")
class MissionTest(unittest.TestCase):
    def setUp(self):
        self.event = json.loads((grid.HERE / "record.json").read_text())["observation"]

    def test_same_measurement_two_distinct_outcomes(self):
        original = copy.deepcopy(self.event)
        with patch.object(relay, "balance", side_effect=AssertionError("advice attempted dispatch")):
            note = relay.ask(self.event, advice=True)
        self.assertEqual(note, {"above_threshold": True})
        self.assertEqual(relay.ask(self.event), {"discharge_kw": 15000})
        self.assertEqual(self.event, original)
        with patch.object(grid, "flow", return_value=169746):
            with self.assertRaisesRegex(ValueError, "Invalid response"):
                grid.evaluate(original["metadata"]["execution_id"], lambda event: note)

    def test_client_requires_pinned_role_operation_and_both_schemas(self):
        for key, bad in [("role", "controller"), ("operation", "dispatch"),
                         ("access", "propose"), ("output", relay.mission(False)["output"]),
                         ("input", relay.mission(False)["output"])]:
            invalid = dict(relay.mission(True), **{key: bad})
            with self.subTest(key=key), patch.object(relay, "mission", return_value=invalid):
                with self.assertRaises(subprocess.CalledProcessError) as caught:
                    relay.ask(self.event, advice=True)
                self.assertIn(b"Unsupported mission", caught.exception.stderr)
