import unittest
from copy import deepcopy
import validate as v


class FrozenValidationTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls): cls.plan=v.legacy.load(v.HERE/'plan-v1.json')

    def test_finite_serial_era_counts_and_independent_repeats(self):
        counts=[]
        for era,n in [(1,26),(2,50),(3,38)]:
            m,l=v.design(self.plan,era);self.assertEqual(len(m),n)
            self.assertEqual(sum(x['fresh']for x in m),2);counts.append(len(m))
        self.assertEqual(sum(counts),114)

    def test_paired_cases_only_change_policy_and_record_identifier(self):
        for era in [1,2,3]:
            matrix,labels=v.design(self.plan,era);pairs={}
            for m,l in zip(matrix,labels):
                if m['fresh']:continue
                c=deepcopy(m['case']);c.pop('policy_id');c.pop('id')
                group=(c['circuit'],l['stage'],l['recipe'])
                self.assertEqual(pairs.setdefault(group,c),c)

    def test_legal_and_diagnostic_roles_never_confused(self):
        for era in [1,2,3]:
            matrix,labels=v.design(self.plan,era);compounds=set()
            for m,l in zip(matrix,labels):
                c=m['case'];s=c['strategy'];compounds|={x['tire_id']for x in s['stints']}
                if l['role']=='legal':
                    self.assertLessEqual(len(s['pit_laps']),2)
                    self.assertGreaterEqual(len({x['tire_id']for x in s['stints']}),2)
                if l['recipe']=='hmhm3':self.assertEqual(l['role'],'diagnostic')
            self.assertEqual(compounds,{'soft','medium','hard'})

    def test_adapter_fields_and_budget_binding(self):
        for era in [1,2,3]:
            matrix,labels=v.design(self.plan,era)
            for m,l in zip(matrix,labels):
                c=m['case'];self.assertNotIn('direct_grip_ablation',c)
                if era<3:
                    self.assertNotIn('initial_fuel_kg',c);self.assertNotIn('fixture_revision',c)
                else:self.assertEqual(c['initial_fuel_kg'],140.)
                if l['role']=='stress':
                    self.assertEqual(c['effective_budget'],82);self.assertEqual(sum(c['effective_allocation']),80)
                else:
                    f=v.fixture(era,l['stage']);floors=v.legacy.floors(f)
                    self.assertEqual(c['effective_budget'],f['discretionaryPoints']+sum(floors))
                    self.assertEqual(sum(c['effective_allocation']),c['effective_budget'])

    def test_official_distances_and_seed_separation(self):
        for era in [1,2,3]:
            matrix,labels=v.design(self.plan,era)
            laps={c['circuit']:c['laps']for c in self.plan['contexts'][str(era)]}
            for m,l in zip(matrix,labels):
                c=m['case'];self.assertEqual(sum(s['laps']for s in c['strategy']['stints']),laps[c['circuit']])
                self.assertEqual(c['seed'],self.plan['stress_seed']if l['role']=='stress'else self.plan['seed'])

    def test_incomplete_archive_cannot_pass_validation(self):
        with self.assertRaises(ValueError):v.review({1:{'complete':False,'rows':[]}},self.plan)

    def test_complete_iii_cannot_replace_missing_legacy_eras(self):
        with self.assertRaisesRegex(ValueError,'all three complete eras'):
            v.review({3:{'complete':True}},self.plan)

    def test_unknown_adapter_rejected_before_scoring(self):
        archives={e:{'provenance':{'identity':{'binary_sha256':self.plan['binary_sha256']['3'if e==3 else'legacy']}}}for e in [1,2,3]}
        archives[3]['provenance']['identity']['binary_sha256']='unregistered'
        with self.assertRaisesRegex(ValueError,'frozen era adapter binaries'):v.review(archives,self.plan)


if __name__=='__main__':unittest.main()
