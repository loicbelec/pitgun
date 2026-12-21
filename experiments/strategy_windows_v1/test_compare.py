import unittest
from compare import pressure, select


def crossing(lap, stop, rival=False):
    return dict(lap=lap, next=stop, can_pit=True, eligible=['other'] if rival else [],
                compound='soft', pace_ms=80000 + lap, wear_bp=100 * lap)


def run(*frames):
    return dict(frames=frames, policy=dict(cooldown_laps=2, max_windows=1))


class StrategyTest(unittest.TestCase):
    def test_new_alert_never_consumes_the_stop(self):
        data = run(crossing(3, 8, True), crossing(5, 8, True), crossing(6, 8))
        self.assertEqual([w['lap'] for w in select(data, 5, False)], [3])
        self.assertEqual([w['lap'] for w in select(data, 5, True)], [3, 6])
        self.assertEqual([w['lap'] for w in select(data, 4, True)], [6])

    def test_adjacent_alert_is_not_queued(self):
        data = run(crossing(3, 6, True), crossing(4, 6))
        self.assertEqual(select(data, 5, True), [dict(lap=4, planned=True, rival=False)])

    def test_merge_and_preserve_later_review(self):
        data = run(crossing(3, 5, True), crossing(5, 7, True))
        self.assertEqual(select(data, 5, True), [dict(lap=3, planned=True, rival=True),
                                               dict(lap=5, planned=True, rival=False)])

    def test_pressure_needs_uninterrupted_same_stint_evidence(self):
        recent = [crossing(n, 8) for n in range(1, 4)]
        self.assertTrue(pressure(recent))
        for change in [dict(compound='hard'), dict(wear_bp=0), dict(next=6),
                       dict(lap=1), dict(pace_ms=80000)]:
            self.assertFalse(pressure([recent[0], dict(recent[1], **change), recent[2]]))
        self.assertFalse(pressure(recent[:2]))


if __name__ == '__main__':
    unittest.main()
