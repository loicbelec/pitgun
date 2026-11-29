import unittest
import run as e


class CoolingProtocolTests(unittest.TestCase):
    def test_fixed_serial_scope_and_actual_hardware(self):
        p=e.legacy.load(e.HERE/'plan-v1.json')
        for era,count in [(1,17),(2,33)]:
            matrix=e.design(p,era)
            self.assertEqual(len(matrix),count)
            self.assertEqual(sum(m['fresh']for m in matrix),1)
            self.assertEqual(sum(m['role']=='career'and not m['fresh']for m in matrix),2*len(p['contexts'][str(era)]))
            for m in matrix:
                c=m['case']
                if m['role']=='field':
                    self.assertEqual(c['effective_budget'],8 if era==1 else 24)
                    self.assertEqual(len(c['strategy']['pit_laps']),2)
                if m['role']=='career':
                    f=next(f for f in e.v.fixtures(era)if f['id']==c['fixture_id'])
                    comp=f['technology'].get('components');engine=comp.get('engine_id','v8_1960')if comp else'v8_1960'
                    self.assertEqual((c['energy_supply_revision'],c['cooling_hardware_revision']),e.revisions(engine))

    def test_radiator_design_closes_declared_steady_energy_balance(self):
        p=e.legacy.load(e.HERE/'candidate-v1.json');d=e.legacy.load(e.HERE/'design-points-v1.json')
        for name,x in d['designs'].items():
            hardware=p['radiators'][name]
            waste=(1/x['reference_eta']-1)*x['reference_shaft_power_w']+x['reference_idle_fuel_kg_per_s']*x['reference_lhv_j_per_kg']
            rejected=(x['passive_conductance_w_per_k']+x['base_size']*(hardware['idle_conductance_w_per_k']+hardware['speed_conductance_w_per_k_mps']*x['reference_air_speed_mps']))*(x['reference_coolant_c']-x['reference_ambient_c'])
            self.assertAlmostEqual(rejected,waste*x['coolant_waste_fraction'],places=7)


if __name__=='__main__':unittest.main()
