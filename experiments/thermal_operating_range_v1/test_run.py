import unittest
from copy import deepcopy
import run as r


class OperatingRangeTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.plan = r.legacy.load(r.HERE / 'plan-v1.json')

    def test_only_policy_identity_changes_within_reference(self):
        for era in [1, 2, 3]:
            matrix = r.design(self.plan, era)
            self.assertEqual(len(matrix), 5)
            self.assertEqual(sum(m['fresh'] for m in matrix), 1)
            cases = []
            for m in matrix:
                c = deepcopy(m['case']); c.pop('id'); c.pop('policy_id'); cases.append(c)
                self.assertEqual(c['seed'], 85017)
                self.assertEqual(c['downforce'], .5)
                self.assertEqual(c['gear'], .5)
                self.assertEqual(c['strategy']['pit_laps'], [17, 35])
            self.assertTrue(all(c == cases[0] for c in cases))

    def test_factorial_covers_independent_effects(self):
        self.assertEqual({tuple(p.values()) for p in self.plan['factors'].values()},
                         {(1., 1.), (.15, 1.), (1., 1.65), (.15, 1.65)})
        base = r.legacy.load(r.ROOT / self.plan['policies']['rolling-heat-065'])
        for name, path in self.plan['policies'].items():
            expected = deepcopy(base)
            for compound in expected['compounds'].values():
                for k in r.CAPACITY: compound['heat'][k] *= self.plan['factors'][name]['capacity']
                for k in r.EXCHANGE: compound['heat'][k] *= self.plan['factors'][name]['exchange']
            self.assertEqual(r.legacy.load(r.ROOT / path), expected)

    def test_missing_era_cannot_produce_complete_review(self):
        with self.assertRaisesRegex(ValueError, 'all three'):
            r.review({1: {'complete': True}}, self.plan)

    def test_fuel_ledger_reconstructs_same_prefix_without_new_gp(self):
        d = r.fuel_review(self.plan)
        self.assertEqual(d['new_gp'], 0)
        self.assertFalse(d['new_charge_qualified'])
        old, new = (d['records'][k] for k in ['rolling-heat-065', 'fast015_exchange165'])
        self.assertGreater(new['shaft_work_j'], old['shaft_work_j'])
        self.assertGreater(new['consumed_kg'], old['consumed_kg'])
        self.assertLess(new['drive_time_s'], old['drive_time_s'])
        self.assertTrue(all(abs(x['reconstruction_residual_kg']) < 1e-8 for x in [old, new]))


if __name__ == '__main__':
    unittest.main()
