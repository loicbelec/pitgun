import unittest
from copy import deepcopy
import ablation as a


class GripDiagnosticTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.plan = a.legacy.load(a.HERE / 'plan-v1.json')
        cls.matrix, cls.labels = a.design(cls.plan)

    def test_exact_controls_before_interventions_and_fresh_counts(self):
        self.assertEqual(len(self.matrix), 39)
        self.assertEqual(sum(m['fresh'] for m in self.matrix), 3)
        self.assertTrue(all(l['mode'] == 'control' for l in self.labels[:9]))
        for m in self.matrix[:9]:
            self.assertEqual(m['case'], a.source_rows()[m['case']['id']]['case'])

    def test_only_case_id_and_diagnostic_flag_change(self):
        for m, label in zip(self.matrix, self.labels):
            expected = a.source_rows()[f'III/stop-diagnostic-v1/{label["circuit"]}/hard{label["stops"]}']['case']
            c = deepcopy(m['case']); c.pop('direct_grip_ablation', None)
            c['id'] = expected['id']
            self.assertEqual(c, expected)

    def test_receipt_guard_accepts_exact_control_and_rejects_heat_or_engine_change(self):
        row = next(iter(a.source_rows().values())); r = row['data']['receipt']
        a.require_intervention(row['case'], r, r)
        for key in ['engine', 'driver', 'pit_loss_s', 'initial_state']:
            changed = deepcopy(r); changed[key] = 'changed'
            with self.assertRaises(ValueError): a.require_intervention(row['case'], changed, r)
        changed = deepcopy(r); changed['resolved_compounds'][0]['heat']['thermal_wear_gain'] += .1
        with self.assertRaises(ValueError): a.require_intervention(row['case'], changed, r)

    def test_partial_matrix_cannot_produce_interpretation(self):
        with self.assertRaises(ValueError): a.review({'plan': self.plan, 'rows': [], 'complete': False})


if __name__ == '__main__': unittest.main()
