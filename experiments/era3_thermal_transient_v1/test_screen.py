import unittest
from copy import deepcopy
import screen as s


class ThermalScreenTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.plan = s.legacy.load(s.HERE / 'plan-v1.json')
        cls.matrix, cls.labels = s.design(cls.plan)

    def test_finite_matrix_exact_reuse_and_no_grip_ablation(self):
        self.assertEqual(len(self.matrix), 57)
        self.assertEqual(sum(l['reused'] for l in self.labels), 9)
        self.assertEqual(sum(not l['reused'] for l in self.labels), 48)
        self.assertEqual(sum(m['fresh'] for m in self.matrix), 3)
        for m, label in zip(self.matrix, self.labels):
            self.assertNotIn('direct_grip_ablation', m['case'])
            if label['reused']:
                self.assertEqual(m['case'], s.source_rows()[m['case']['id']]['case'])

    def test_variants_only_change_declared_policy_parameters(self):
        base = s.legacy.load(s.ROOT / self.plan['policies']['rolling-heat-065']['path'])
        for name, definition in self.plan['policies'].items():
            expected = deepcopy(base)
            for c in expected['compounds'].values():
                for k in s.CAPACITY: c['heat'][k] *= definition['capacity_scale']
                for k in s.EXCHANGE: c['heat'][k] *= definition['exchange_scale']
            self.assertEqual(s.legacy.load(s.ROOT / definition['path']), expected)

    def test_cases_keep_preparation_driver_plan_and_fuel(self):
        for m, l in zip(self.matrix, self.labels):
            old = s.source_rows()[f'III/stop-diagnostic-v1/{l["circuit"]}/hard{l["stops"]}']['case']
            c = dict(m['case'], id=old['id'], policy_id=old['policy_id'])
            self.assertEqual(c, old)

    def test_receipt_guard_rejects_engine_or_wear_curve_drift(self):
        row = next(iter(s.source_rows().values()));r = row['data']['receipt']
        definition = self.plan['policies']['rolling-heat-065'];s.require_matched(r, r, definition)
        changed = deepcopy(r);changed['engine'] = 'changed'
        with self.assertRaises(ValueError): s.require_matched(changed, r, definition)
        changed = deepcopy(r);changed['resolved_compounds'][0]['tire']['wear_grip_curve'] = None
        with self.assertRaises(ValueError): s.require_matched(changed, r, definition)

    def test_original_profile_fails_preregistered_warmup_and_long_stint_targets(self):
        old = s.source_rows()
        m = s.thermal_metrics(old['III/stop-diagnostic-v1/BARCELONA/hard1'], old['III/stop-diagnostic-v1/BARCELONA/hard2'])
        self.assertTrue(m['gates']['cold_mount_preserved'])
        self.assertFalse(m['gates']['window_by_second_lap'])
        self.assertFalse(m['gates']['late_surface_band'])

    def test_partial_evidence_cannot_select(self):
        with self.assertRaises(ValueError): s.review({'plan': self.plan, 'rows': [], 'complete': False})


if __name__ == '__main__': unittest.main()
