import unittest
from copy import deepcopy
import run as h


class HybridProtocolTests(unittest.TestCase):
    def test_frozen_design_keeps_actual_100kg_and_matched_hardware(self):
        plan=h.legacy.load(h.HERE/'plan-v1.json')
        self.assertEqual([len(h.design(plan,e))for e in [1,2,3]],[1,1,18])
        matrix=h.design(plan,3)
        self.assertEqual(sum(m['fresh']for m in matrix),2)
        fresh=[m['case']for m in matrix if not m['fresh']and m['case'].get('hybrid_hardware_revision')]
        self.assertEqual(len(fresh),12)
        for c in fresh:
            self.assertEqual(c['initial_fuel_kg'],100.)
            self.assertEqual(len(c['strategy']['pit_laps']),2)
            old=deepcopy(h.w.sources()[c['id'].split('/hybrid/')[0]]['case'])
            for key in old:
                if key!='id':self.assertEqual(c[key],old[key])
        policy=h.legacy.load(h.HERE/'candidate-v1.json')
        self.assertEqual({p['additional_vehicle_mass_kg']for p in policy['hardware'].values()},{50.})

    def test_state_tampering_is_detected_even_when_fuel_and_work_remain_unchanged(self):
        archive=h.legacy.load(h.ROOT/'experiments/mechanical_work_audit_v1/results/native-v1.json.gz')
        data=deepcopy(archive['rows'][0]['data'])
        policy=h.legacy.load(h.HERE/'candidate-v1.json')['hardware']['kinetic_300']
        data['receipt']['hybrid_hardware_v1']=dict(policy,enabled=True)
        state=deepcopy(policy['energy']['initial_state'])
        keys=['recovered_braking_wheel_j','recovered_shaft_j','reverse_driveline_loss_j','charge_loss_j',
              'charged_store_energy_j','discharged_store_energy_j','deployed_shaft_j','discharge_loss_j',
              'auxiliary_energy_j','storage_change_j','maximum_balance_residual_j','maximum_regen_shaft_power_w',
              'maximum_deploy_shaft_power_w','maximum_shaft_torque_nm','steps']
        for lap in data['laps']:
            lap['mechanical_work_v1']['hybrid_energy_v1']={'schema_version':'pitgun.racing-hybrid-energy/v1','initial_state':deepcopy(state),'final_state':deepcopy(state),'ledger':dict.fromkeys(keys,0.)}
        self.assertEqual(h.hybrid_errors(data),[])
        data['laps'][0]['mechanical_work_v1']['hybrid_energy_v1']['final_state']['stored_energy_j']+=1.
        self.assertIn('store_delta',h.hybrid_errors(data))
        self.assertIn('store_or_budget_boundary',h.hybrid_errors(data))


if __name__=='__main__':unittest.main()
