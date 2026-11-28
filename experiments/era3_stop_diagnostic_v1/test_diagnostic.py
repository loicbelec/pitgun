import unittest
from copy import deepcopy
import diagnostic as d


class StopDiagnosticTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.plan = d.legacy.load(d.HERE / 'plan-v1.json')
        cls.matrix, cls.labels = d.design(cls.plan)

    def test_only_identifier_and_plan_vary(self):
        bases = {}
        for item, label in zip(self.matrix, self.labels):
            c = deepcopy(item['case'])
            for key in ['id', 'strategy']:
                c.pop(key)
            prior = bases.setdefault(c['circuit'], c)
            self.assertEqual(c, prior)
            self.assertEqual(c['effective_budget'], 43)
            self.assertEqual(c['initial_fuel_kg'], 140.)
            self.assertEqual(c['seed'], 83051)

    def test_reuse_is_exact_and_counts_exclude_imports(self):
        self.assertEqual(len(self.matrix), 88)
        self.assertEqual(sum(l['reused'] for l in self.labels), 24)
        self.assertEqual(sum(not l['reused'] for l in self.labels), 64)
        self.assertEqual(sum(m['fresh'] for m in self.matrix), 4)
        for m, label in zip(self.matrix, self.labels):
            if label['reused']:
                self.assertEqual(m['case'], d.source_rows()[m['case']['id']]['case'])

    def test_diagnostic_only_plans_never_become_competitive_reference(self):
        for m, label in zip(self.matrix, self.labels):
            tires = {s['tire_id'] for s in m['case']['strategy']['stints']}
            if label['recipe'].startswith('hard'):
                self.assertEqual(tires, {'hard'})
                self.assertFalse(label['competitive_reference'])
            if label['competitive_reference']:
                self.assertEqual(len(tires) >= 2, True)
                self.assertLessEqual(len(m['case']['strategy']['pit_laps']), 2)

    def test_full_distance_and_matched_mixed_compound_distance(self):
        for ctx in self.plan['contexts']:
            counts = []
            for m, label in zip(self.matrix, self.labels):
                if m['fresh'] or m['case']['circuit'] != ctx['circuit']:
                    continue
                s = m['case']['strategy']
                self.assertEqual(sum(t['laps'] for t in s['stints']), ctx['laps'])
                self.assertTrue(all(t['laps'] > 0 for t in s['stints']))
                if label['recipe'] in ['one_hm', 'two_hmh', 'three_hmhm']:
                    counts.append(sum(t['laps'] for t in s['stints'] if t['tire_id'] == 'hard'))
            self.assertLessEqual(max(counts) - min(counts), 1)

    def test_match_guard_detects_driver_engine_budget_and_pit_cost_change(self):
        r = next(iter(d.source_rows().values()))['data']['receipt']
        for k in ['driver', 'engine', 'points', 'initial_state', 'pit_loss_s']:
            altered = deepcopy(r); altered[k] = 'changed'
            with self.assertRaises(ValueError):
                d.require_matched(altered, r)

    def test_incomplete_matrix_cannot_be_interpreted(self):
        with self.assertRaises(ValueError):
            d.review({'plan': self.plan, 'rows': [], 'complete': False})


if __name__ == '__main__':
    unittest.main()
