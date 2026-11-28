import unittest
from copy import deepcopy
import run as s


class EnergyScreenTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):cls.plan=s.legacy.load(s.HERE/'plan-v1.json')

    def test_matrix_is_bounded_and_all_modern_cases_start_at_actual_100kg(self):
        all_cases=[]
        for era,n in [(1,6),(2,6),(3,13)]:
            matrix=s.design(self.plan,era);self.assertEqual(len(matrix),n)
            self.assertEqual(sum(m['fresh']for m in matrix),1)
            all_cases += [m['case']for m in matrix if not m['fresh']]
        modern=[c for c in all_cases if c.get('energy_supply_revision')in['direct_injection_advanced','hybrid_ice_candidate']]
        self.assertEqual(len(modern),6)
        for c in modern:
            self.assertEqual(c['initial_fuel_kg'],100.)
            self.assertEqual(len(c['strategy']['pit_laps']),2)
            self.assertGreaterEqual(len({t['tire_id']for t in c['strategy']['stints']}),2)
        self.assertEqual(len({c['energy_supply_revision']for c in all_cases if c.get('energy_supply_revision')}),6)

    def test_runtime_policy_is_exactly_owner_approved_pairs(self):
        proposal=s.legacy.load(s.ROOT/'experiments/era_fuel_efficiency_v1/proposal-v1.json')
        policy=s.legacy.load(s.ROOT/self.plan['energy_policy'])
        for p in proposal['progression_proposals']:
            e=policy['engine_revisions'][p['proposed_power_unit_revision']]
            self.assertEqual(e['brake_thermal_efficiency'],p['brake_thermal_efficiency'])
            self.assertEqual(e['fuel_id'],p['fuel_id'])
            f=policy['fuels'][e['fuel_id']]
            self.assertEqual(3_600_000/(e['brake_thermal_efficiency']*f['lower_heating_value_j_per_kg']),p['derived_bsfc_kg_per_kwh'])

    def test_cooling_changes_only_explicit_budget_and_cooling_axis(self):
        for era in [1,2,3]:
            cases=[m['case']for m in s.design(self.plan,era)if not m['fresh']and m['case'].get('energy_supply_revision')]
            for low in cases:
                if era<3 and low['effective_allocation'][3]!=(0 if era==1 else 1):continue
                if era==3 and not low['id'].endswith('/cool1'):continue
                high=next(c for c in cases if c.get('energy_supply_revision')==low['energy_supply_revision']and c['circuit']==low['circuit']and c['effective_allocation'][3]>low['effective_allocation'][3])
                a,b=deepcopy(low),deepcopy(high)
                for c in [a,b]:c.pop('id');c.pop('effective_budget');c['effective_allocation'][3]=0;c['kind']='field'
                self.assertEqual(a,b)

    def test_prefix_check_catches_energy_error_even_when_fuel_depletes(self):
        row=s.controls(3)[1]
        self.assertFalse(row['data']['outcome']['ok'])
        self.assertEqual(s.prefix_checks(row['data']),[])
        corrupted=deepcopy(row['data']);corrupted['thermal_ledger']['fuel_chemical_energy_j']+=1e6
        self.assertIn('chemical_fuel_reconstruction',s.prefix_checks(corrupted))

    def test_partial_era_set_cannot_be_reviewed_as_complete(self):
        with self.assertRaisesRegex(ValueError,'all three'):s.review({3:{'complete':True}},self.plan)


if __name__=='__main__':unittest.main()
