import unittest
import run as f


class FlowProtocolTests(unittest.TestCase):
    def test_frozen_scope_covers_actual_exported_distances_and_keeps_100kg(self):
        p=f.legacy.load(f.HERE/'plan-v1.json');matrix=f.design(p,3)
        self.assertEqual(len(matrix),26);self.assertEqual(sum(m['fresh']for m in matrix),2)
        fresh=[m['case']for m in matrix if m['case']['id'].startswith('flow-v1/fresh/')]
        self.assertEqual(len(fresh),12)
        self.assertEqual({c['circuit']for c in fresh},{c['circuit']for c in p['fresh_contexts']})
        for c in fresh:
            self.assertEqual(c['initial_fuel_kg'],100.)
            laps=next(x['laps']for x in p['fresh_contexts']if x['circuit']==c['circuit'])
            self.assertEqual(sum(s['laps']for s in c['strategy']['stints']),laps)
            self.assertEqual(len(c['strategy']['pit_laps']),2)

    def test_flow_profiles_keep_battery_hardware_and_declare_held_store_difference(self):
        p=f.legacy.load(f.HERE/'candidate-v1.json')['hardware']
        h=p['flow3000_hybrid'];b=p['flow3000_held_store']
        self.assertEqual(h['fuel_energy_flow_limit_w'],3e9/3600)
        self.assertEqual(h['additional_vehicle_mass_kg'],50.)
        self.assertEqual(h['energy']['initial_state'],b['energy']['initial_state'])
        a=dict(h['energy']['parameters']);c=dict(b['energy']['parameters'])
        self.assertEqual(c.pop('recoverable_brake_fraction'),0.)
        self.assertEqual(c.pop('reserve_energy_j'),2e6)
        a.pop('recoverable_brake_fraction');a.pop('reserve_energy_j');self.assertEqual(a,c)

    def test_flow_witness_rejects_excess_actual_power_and_changed_limit(self):
        b=dict(limit_w=100.,maximum_delivered_power_w=100.,time_at_limit_s=1.)
        self.assertEqual(f.block_errors(b,100.,1.),[])
        b['maximum_delivered_power_w']=101.
        self.assertIn('ice_above_flow_limit',f.block_errors(b,100.,1.))
        b['limit_w']=110.
        self.assertIn('unbound_flow_limit',f.block_errors(b,100.,1.))


if __name__=='__main__':unittest.main()
