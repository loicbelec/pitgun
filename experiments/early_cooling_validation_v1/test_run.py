import unittest
import run as v


class ReservedValidationTests(unittest.TestCase):
    def test_serial_counts_common_mass_and_fixed_modes(self):
        plan=v.legacy.load(v.HERE/'plan-v1.json');profile=v.legacy.load(v.ROOT/plan['career_profile'])
        for era,count in [(1,36),(2,45)]:
            matrix=v.design(plan,era);self.assertEqual(len(matrix),count)
            self.assertEqual(sum(m['fresh']for m in matrix),1)
            self.assertEqual(sum(m['role']=='rival'and not m['fresh']for m in matrix),18)
            for m in matrix:
                c=m['case']
                if m['role']!='historical':self.assertEqual(c['initial_fuel_kg'],100. if era==1 else 105.)
                if m['role']=='rival':self.assertEqual(c['mode'],profile['roster'][c['actor']]['mode'])
                self.assertEqual(sum(c['effective_allocation']),c['effective_budget'])

    def test_mass_pair_keeps_original_preparation(self):
        plan=v.legacy.load(v.HERE/'plan-v1.json');m=next(m for m in v.design(plan,2)if m['role']=='mass_pair')
        c=dict(m['case']);c.pop('initial_fuel_kg');c['id']=c['id'].removesuffix('/105kg-pair')
        self.assertEqual(c,v.previous(2)[c['id']]['case'])


if __name__=='__main__':unittest.main()
