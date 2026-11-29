import unittest
from copy import deepcopy
import run as w


class WorkObservationTests(unittest.TestCase):
    def test_design_keeps_100kg_legal_plans_and_only_enables_observation(self):
        matrix = w.design()
        self.assertEqual(len(matrix), 5)
        self.assertEqual(sum(m['fresh'] for m in matrix), 1)
        for m in matrix:
            c = deepcopy(m['case'])
            self.assertIs(c.pop('observe_mechanical_work_v1'), True)
            self.assertEqual(c, w.sources()[c['id']]['case'])
            self.assertEqual(c['initial_fuel_kg'], 100.)
            self.assertEqual(len(c['strategy']['pit_laps']), 2)

    def test_strip_removes_only_explicit_observation(self):
        d = {'case': {'id': 'a', 'observe_mechanical_work_v1': True},
             'laps': [{'mechanical_work_v1': {}, 'thermal_ledger': {'energy': 123.}}],
             'outcome': {'ok': False, 'error': 'shortfall'}}
        clean = w.without_observation(d)
        self.assertEqual(clean['laps'], [{'thermal_ledger': {'energy': 123.}}])
        self.assertEqual(clean['outcome'], d['outcome'])
        self.assertIn('mechanical_work_v1', d['laps'][0])

    def test_work_checks_detect_missing_loss_and_shaft_disagreement(self):
        e = dict(engine_shaft_work_j=100., wheel_propulsion_work_j=90.,
                 drag_work_j=50., rolling_work_j=20., friction_brake_work_j=20.,
                 driveline_loss_j=10., clutch_slip_loss_j=0., potential_change_j=0.,
                 kinetic_change_j=0., maximum_vehicle_balance_residual_j=0.,
                 maximum_driveline_balance_residual_j=0.)
        lap = {'mechanical_work_v1': e, 'thermal_ledger': {'engine_shaft_work_j': 100.}}
        self.assertEqual(w.lap_errors(lap), [])
        e['rolling_work_j'] = 0.
        self.assertIn('vehicle_work_closure', w.lap_errors(lap))
        e['rolling_work_j'] = -1.
        self.assertIn('negative_rolling_work_j', w.lap_errors(lap))
        e['engine_shaft_work_j'] = 101.
        self.assertIn('thermal_shaft_identity', w.lap_errors(lap))
        self.assertIn('driveline_work_closure', w.lap_errors(lap))

    def test_invalid_dissipation_and_nonfinite_are_rejected(self):
        lap = {'mechanical_work_v1': {'engine_shaft_work_j': float('nan')}}
        self.assertEqual(w.lap_errors(lap), ['nonfinite_ledger'])


if __name__ == '__main__':
    unittest.main()
