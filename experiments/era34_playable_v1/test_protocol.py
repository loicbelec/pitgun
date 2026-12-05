import importlib.util
from pathlib import Path
import unittest
p=Path(__file__).with_name('run.py')
spec=importlib.util.spec_from_file_location('four_era_protocol',p);r=importlib.util.module_from_spec(spec);spec.loader.exec_module(r)
class Protocol(unittest.TestCase):
 def test_scope_and_effective_caps(self):
  m=r.matrix();self.assertEqual(len(m),80)
  self.assertEqual(sum('repeat_of'in x for x in m),4)
  for x in m:
   inp=x['request']['input'];car=inp['competitors'][0]
   self.assertEqual(sum(s['laps']for s in car['stint_strategy']['stints']),inp['laps'])
   self.assertLessEqual(len(car['stint_strategy']['pit_laps']),2)
   self.assertLessEqual(sum(car['tuning'][k]for k in ['aero_points','chassis_points','engine_points','cooling_points']),car['budget_cap'])
   self.assertTrue(all(0<=car['tuning'][k]<=20 for k in ['aero_points','chassis_points','engine_points','cooling_points']))
 def test_all_actual_circuits_and_retained_entry(self):
  source=r.load(r.HERE/'results/career-fixtures-v1.json');m=r.matrix()
  for era in [3,4]:
   fixture=next(f for f in source['fixtures']if f['id']==f'craft_engineering:era{era}-developed')
   expected={q['circuitId']for q in fixture['preparedRequests']}
   for role in ['nominal','ceiling']:
    self.assertEqual({x['request']['input']['track_id']for x in m if x['era']==era and x['role']==role},expected)
  retained=[x for x in m if x['role']=='retained-v8'];self.assertEqual(len(retained),2)
  self.assertTrue(all(x['request']['input']['competitor_vehicle_components']['player']['engine_id']=='v8_1970' for x in retained))
if __name__=='__main__':unittest.main()
