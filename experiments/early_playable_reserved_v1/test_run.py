import copy
import importlib.util
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location('reserve_under_test', HERE/'run.py')
r = importlib.util.module_from_spec(spec)
spec.loader.exec_module(r)


class ReservedProtocolTest(unittest.TestCase):
    def development_review(self):
        groups = []
        for circuit in ['MONZA', 'SILVERSTONE']:
            for budget in [8, 12]:
                candidates = []
                for recipe in r.s.RECIPES:
                    c = r.s.vary(r.s.baseline(circuit, budget), recipe)
                    candidates.append(dict(recipe=recipe, case=c, time_s=1000+(recipe!='gear_050'),
                                           gap_best_rival_s=-1 if recipe=='gear_050' else 0, rank=1 if recipe=='gear_050' else 2))
                groups.append(dict(circuit=circuit, budget=budget,
                                   best=next(c for c in candidates if c['recipe']=='gear_050'), candidates=candidates))
        return dict(status='PLAYER_WIN_FOUND', groups=groups)

    def test_fixed_thirty_preserves_traits_field_and_source_cases(self):
        review = self.development_review()
        original = copy.deepcopy(review)
        with tempfile.TemporaryDirectory() as folder:
            archive = Path(folder)/'archive.json'
            archive.write_text('{}')
            selection = r.selection(archive, review)
        before = copy.deepcopy(selection)
        matrix = r.matrix(selection)
        self.assertEqual(review, original)
        self.assertEqual(selection, before)
        self.assertEqual(len(matrix), 30)
        self.assertFalse(selection['driver_traits_changed'])
        self.assertFalse(selection['rival_preparations_changed'])
        self.assertEqual(selection['global_recipe'], 'gear_050')
        for context in selection['contexts']:
            rows = [m['case'] for m in matrix if m['case']['circuit']==context['circuit']]
            self.assertEqual(len(rows), 10)
            self.assertEqual(sum(c['actor']=='balanced_reference' for c in rows), 1)
            for c in rows:
                self.assertEqual(c['seed'], 85479)
                self.assertEqual(sum(c['effective_allocation']), context['budget'])
                self.assertEqual(c['initial_fuel_kg'], 100)
            for car in rows:
                if car['actor']=='balanced_reference':
                    continue
                prior = next(x['case'] for x in r.s.prior(1)['rows']
                             if x['case']['circuit']==context['circuit']
                             and x['case']['effective_budget']==context['budget']
                             and x['case']['actor']==car['actor'])
                self.assertEqual({k:v for k,v in car.items() if k not in ['id','seed']},
                                 {k:v for k,v in prior.items() if k not in ['id','seed']})

    def test_no_win_stops_before_reserve(self):
        review = self.development_review()
        review['status'] = 'REFINE'
        with self.assertRaisesRegex(ValueError, 'no eligible development winner'):
            r.selection(Path('not-read'), review)

    def test_changed_seed_and_context_are_rejected(self):
        with self.assertRaisesRegex(ValueError, 'reserved seed changed'):
            r.matrix(dict(reserved_seed=85331, contexts=[]))
        with self.assertRaisesRegex(ValueError, 'reserved contexts changed'):
            r.matrix(dict(reserved_seed=85479, contexts=[]))

    def test_altered_development_review_cannot_unlock_reserve(self):
        with tempfile.TemporaryDirectory() as folder:
            archive = Path(folder)/'archive.json'
            review = Path(folder)/'review.json'
            archive.write_text('{}')
            review.write_text('{"status":"PLAYER_WIN_FOUND"}')
            with patch.object(r.s, 'review', return_value=dict(status='REFINE')):
                with self.assertRaisesRegex(ValueError, 'development review does not match'):
                    r.validated_selection(archive, review)

    def test_joint_extension_has_equal_budget_unchanged_catalog_rivals(self):
        matrix = r.joint.matrix()
        self.assertEqual(len(matrix), 18)
        rivals = r.joint.rivals()
        self.assertEqual([m['case'] for m in matrix[:9]], rivals)
        self.assertEqual(len({c['actor'] for c in rivals}), 9)
        for m in matrix:
            c = m['case']
            self.assertEqual(c['circuit'], 'MONZA')
            self.assertEqual(c['effective_budget'], 14)
            self.assertEqual(sum(c['effective_allocation']), 14)
            self.assertEqual(c['seed'], 85331)
            self.assertEqual(c['downforce'], .5)
            self.assertEqual(c['initial_fuel_kg'], 100)
        for m in matrix[9:]:
            self.assertEqual(m['case']['actor'], 'balanced_reference')
            self.assertEqual(m['case']['mode'], 'balanced')
            self.assertEqual(m['case']['effective_allocation'][3], 2)

    def test_joint_winner_unlocks_only_its_equal_budget_reserve_context(self):
        review = self.development_review()
        review['status'] = 'REFINE'
        c = r.joint.matrix()[9]['case']
        extra = dict(status='PLAYER_WIN_FOUND', groups=[dict(circuit='MONZA', budget=14,
                         best=dict(case=c, recipe='aero-020', gap_best_rival_s=-10))])
        with tempfile.TemporaryDirectory() as folder:
            archive = Path(folder)/'archive.json'
            archive.write_text('{}')
            selected = r.selection(archive, review, extra)
        selected['joint_archive_sha256'] = 'validated-test-binding'
        matrix = r.matrix(selected)
        monza = [m['case'] for m in matrix if m['case']['circuit']=='MONZA']
        self.assertEqual(len(matrix), 30)
        self.assertEqual(len(monza), 10)
        self.assertTrue(all(c['effective_budget']==14 for c in monza))
        for c, original in zip(monza[:9], r.joint.rivals()):
            self.assertEqual({k:v for k,v in c.items() if k not in ['id','seed']},
                             {k:v for k,v in original.items() if k not in ['id','seed']})

    def test_joint_nonwinner_cannot_open_reserve(self):
        review = self.development_review()
        review['status'] = 'REFINE'
        with self.assertRaisesRegex(ValueError, 'no eligible development winner'):
            r.selection(Path('not-read'), review, dict(status='REFINE'))


if __name__=='__main__':
    unittest.main()
