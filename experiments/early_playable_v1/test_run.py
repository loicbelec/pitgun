import unittest
import run as r


class SearchProtocolTests(unittest.TestCase):
    def test_bounded_matrix_and_only_declared_player_changes(self):
        m=r.matrix();self.assertEqual(len(m),48)
        self.assertEqual(len({x['case']['id'] for x in m}),48)
        for item in m:
            c=item['case'];base=r.baseline(c['circuit'],c['effective_budget'])
            self.assertEqual(c['actor'],'balanced_reference')
            self.assertEqual(c['mode'],base['mode'])
            self.assertEqual(c['seed'],base['seed'])
            self.assertEqual(c['initial_fuel_kg'],100)
            self.assertEqual(sum(c['effective_allocation']),c['effective_budget'])
            self.assertTrue(all(0<=x<=20 for x in c['effective_allocation']))
            self.assertEqual(len(c['strategy']['pit_laps']),1)
            self.assertEqual(sum(x['laps'] for x in c['strategy']['stints']),53 if c['circuit']=='MONZA' else 52)
            self.assertEqual(c['energy_supply_revision'],base['energy_supply_revision'])
            self.assertEqual(c['cooling_hardware_revision'],base['cooling_hardware_revision'])


if __name__=='__main__':unittest.main()
