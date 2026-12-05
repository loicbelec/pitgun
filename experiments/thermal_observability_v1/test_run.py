import unittest
from copy import deepcopy
import run as o


class ObservationProtocolTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.plan = o.legacy.load(o.HERE/'plan-v1.json')

    def test_matrix_has_independent_control_enabled_repeat_per_era(self):
        for era in [1, 2, 3]:
            m = o.design(self.plan, era)
            self.assertEqual(len(m), 5)
            self.assertEqual(sum(x['fresh'] for x in m), 1)
            for i in [0, 2]:
                enabled = deepcopy(m[i+1]['case']); self.assertTrue(enabled.pop('observe_heat_v1'))
                self.assertEqual(enabled, m[i]['case'])
                self.assertEqual(m[i]['case'], o.source_rows(era)[enabled['policy_id']]['case'])

    def test_observer_normalization_does_not_hide_physical_changes(self):
        base = {'case': {'id': 'a'}, 'laps': [{'time_s': 90.}], 'outcome': {'ok': True}}
        observed = deepcopy(base); observed['case']['observe_heat_v1'] = True
        observed['laps'][0]['heat_observation_v1'] = {'duration_s': 90.}
        self.assertEqual(o.without_observation(observed), base)
        observed['laps'][0]['time_s'] += 1.
        self.assertNotEqual(o.without_observation(observed), base)

    def test_incomplete_era_set_cannot_pass(self):
        with self.assertRaisesRegex(ValueError, 'all three'):
            o.review({3: {'complete': True}}, self.plan)


if __name__ == '__main__':
    unittest.main()
