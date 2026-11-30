import importlib.util
from pathlib import Path
import unittest

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location('energy_pilot_under_test',HERE/'pilot.py')
p = importlib.util.module_from_spec(spec)
spec.loader.exec_module(p)


class PilotBoundaryTest(unittest.TestCase):
    def test_only_initial_fuel_and_ids_change_in_the_paired_cases(self):
        plan = p.legacy.load(HERE/'plan-v2.json')
        matrix = p.matrix(plan)
        self.assertEqual(len(matrix),6)
        self.assertEqual([m['case'] for m in matrix[:2]],[r['case'] for r in p.controls()])
        for i in range(2):
            old, new = matrix[i]['case'],matrix[i+2]['case']
            self.assertEqual({k:v for k,v in old.items() if k not in ['id','initial_fuel_kg']},
                             {k:v for k,v in new.items() if k not in ['id','initial_fuel_kg']})
            self.assertEqual(old['initial_fuel_kg'],140)
            self.assertEqual(new['initial_fuel_kg'],180)
            self.assertEqual(matrix[i+4]['case'],new)
            self.assertTrue(matrix[i+4]['fresh'])
            self.assertFalse(new.get('hybrid_enabled',False))

    def test_original_shortfalls_remain_explicit_and_physically_accounted(self):
        rows = p.controls()
        self.assertEqual([len(r['data']['laps']) for r in rows],[51,60])
        for row in rows:
            self.assertFalse(row['data']['outcome']['ok'])
            self.assertEqual(p.source.prefix_checks(row['data']),[])
            self.assertEqual(row['case']['energy_supply_revision'],'turbo_initial')

    def test_incomplete_or_altered_evidence_cannot_be_qualified(self):
        plan = p.legacy.load(HERE/'plan-v2.json')
        m = p.matrix(plan)
        archive = dict(complete=True,rows=[{}]*6,source_matrix_sha256='altered')
        with self.assertRaisesRegex(ValueError,'incomplete/changed'):
            p.review(archive,plan)
        archive['source_matrix_sha256'] = p.hashlib.sha256(p.legacy.encoded(m)).hexdigest()
        archive['complete'] = False
        with self.assertRaisesRegex(ValueError,'incomplete/changed'):
            p.review(archive,plan)

    def test_current_game_fixture_reuse_is_exact(self):
        old = p.legacy.load(p.ROOT/'experiments/era3_common_fuel_v1/results/career-fixtures-v2.json')
        new = p.legacy.load(HERE/'results/current-game-fixtures-v2.json.gz')
        self.assertEqual(new['fixtures'],old['fixtures'])
        self.assertEqual(new['ownershipEnvelopes'],old['ownershipEnvelopes'])
        self.assertEqual(new['opponentTechnology'],old['opponentTechnology'])
        self.assertEqual(len(new['fixtures']),9)
        self.assertEqual(sum(len(f['preparedRequests']) for f in new['fixtures']),108)


if __name__=='__main__': unittest.main()
