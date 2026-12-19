import copy
from fractions import Fraction
import json
import unittest
from unittest.mock import patch

import grid


class BatteryTest(unittest.TestCase):
    def test_power_and_reserve(self):
        self.assertEqual(grid.balance(3000000, 0), 3000000)
        self.assertEqual(grid.balance(3000000, 15000), Fraction(14500000, 9))
        for level, power in [(2000000, 15000), (6000000, 0), (3000000, 15001),
                             (3000000, -1), (3000000, False), (3000000, 15000.0)]:
            with self.assertRaises(ValueError):
                grid.balance(level, power)

    def test_replay_rejects_inconsistent_records(self):
        log = json.loads((grid.HERE / "record.json").read_text())
        # Keep unit tests independent of the optional numerical solver.
        def sample(tick, power):
            return 169746 if tick and not power else 156883
        with patch.object(grid, "flow", sample):
            self.assertEqual(grid.replay(log), log)
            for key, field, change in [("proposal", "discharge_kw", 0), ("applied", "tick", 1),
                                       ("case", "interval_s", 60),
                                       ("observation", "payload_digest", "changed")]:
                damaged = copy.deepcopy(log)
                damaged[key][field] = change
                with self.assertRaises(ValueError):
                    grid.replay(damaged)
