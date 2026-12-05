import sys
import time
import unittest
import run as r


class ProtocolTests(unittest.TestCase):
    def test_matrix_and_all_integer_structure(self):
        p=r.legacy.load(r.HERE/'plan-v1.json')
        for era,count in [(1,170),(2,394)]:
            m=r.design(p,era)
            self.assertEqual(len(m),count)
            self.assertEqual(sum(x['fresh'] for x in m),1)
            self.assertEqual(sum(x['role']=='historical' for x in m),1)
            self.assertTrue(r.structural_preflight(p,era)['every_integer_cap_checked'])
            for x in m:
                c=x['case'];self.assertEqual(sum(c['effective_allocation']),c['effective_budget'])
                if x['role']!='historical':
                    self.assertEqual(c['kind'],'field_envelope_v1')
                    self.assertEqual(c['initial_fuel_kg'],100 if era==1 else 105)
                    self.assertLessEqual(len(c['strategy']['pit_laps']),2)
                    if x['role']=='rival':
                        self.assertEqual(c['mode'],r.resource(p['career_profile'])['roster'][c['actor']]['mode'])

    def test_cpu_duty_and_child_output(self):
        code='import time; t=time.process_time();\nwhile time.process_time()-t<.15: pass\nprint("bounded")'
        a=r.throttle.limited_run([sys.executable,'-c',code],timeout_s=10)
        self.assertEqual(a['returncode'],0)
        self.assertEqual(a['stdout'].strip(),'bounded')
        self.assertLess(a['observed_core_fraction'],.30)
        self.assertGreater(a['child_cpu_s'],.14)
        self.assertEqual(a['requested_core_fraction'],.2)

    def test_short_lived_child_can_finish_between_process_checks(self):
        for _ in range(20):
            a=r.throttle.limited_run(['/usr/bin/true'])
            self.assertEqual(a['returncode'],0)

    def test_limiter_rejects_unbounded_duty_and_reaps_timeout(self):
        with self.assertRaises(ValueError):r.throttle.limited_run([sys.executable,'-V'],idle_s=0)
        with self.assertRaises(TimeoutError):
            r.throttle.limited_run([sys.executable,'-c','import time;time.sleep(10)'],timeout_s=.1)
        a=r.throttle.limited_run([sys.executable,'-c','raise SystemExit(7)'])
        self.assertEqual(a['returncode'],7)


if __name__=='__main__':unittest.main()
