import unittest
from copy import deepcopy
import followup as f


class FollowupTests(unittest.TestCase):
    def test_finite_followup_with_exact_control_reuse(self):
        plan = f.legacy.load(f.HERE / 'plan-v1.json');m, labels = f.screen.design(plan)
        self.assertEqual(len(m), 20)
        self.assertEqual(sum(l['reused'] for l in labels), 9)
        self.assertEqual(sum(not l['reused'] for l in labels), 11)
        self.assertEqual(sum(x['fresh'] for x in m), 2)
        self.assertEqual(f.legacy.load(f.ROOT / plan['parent_decision'])['status'], 'REFINE')

    def test_profile_changes_only_declared_capacity_exchange_fields(self):
        p = f.legacy.load(f.HERE / 'plan-v1.json');base = f.legacy.load(f.ROOT / p['policy'])
        name = 'fast015_exchange165';definition = p['policies'][name];expected = deepcopy(base)
        for c in expected['compounds'].values():
            for k in f.screen.CAPACITY: c['heat'][k] *= .15
            for k in f.screen.EXCHANGE: c['heat'][k] *= 1.65
        self.assertEqual(f.legacy.load(f.ROOT / definition['path']), expected)
        # Same unmodified function still rejects the old baseline's thermal behavior.
        old = f.screen.source_rows();metrics = f.screen.thermal_metrics(
            old['III/stop-diagnostic-v1/MONZA/hard1'], old['III/stop-diagnostic-v1/MONZA/hard2'])
        self.assertFalse(metrics['gates']['window_by_second_lap'])
        self.assertFalse(metrics['gates']['late_carcass_ceiling145'])


if __name__ == '__main__': unittest.main()
