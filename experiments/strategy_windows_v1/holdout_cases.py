"""Freeze six new crossings, five actions each. No outcomes or model calls here."""
import argparse
import json

from paired import inputs

# IDs start at 101 to avoid the earlier six local study executions.
SCENARIOS = [
    ("monza-hard", "MONZA-3", 77201, 18, [22, 39], ["hard", "medium", "hard"]),
    ("monza-soft", "MONZA-3", 77201, 18, [22, 39], ["soft", "medium", "hard"]),
    ("sakhir-hard", "SAKHIR-4", 77202, 20, [24, 41], ["hard", "medium", "hard"]),
    ("sakhir-soft", "SAKHIR-4", 77202, 20, [24, 41], ["soft", "medium", "hard"]),
    ("barcelona", "BARCELONA-3", 77203, 30, [36, 59], ["medium", "hard", "soft"]),
    ("jeddah", "JEDDAH-5", 77204, 26, [31, 46], ["soft", "hard", "medium"]),
]
ARMS = ("keep", "advance", "hard", "medium", "soft")


def cases(arm):
    if arm not in ARMS:
        raise ValueError("Unknown arm")
    base = arm if arm in ("keep", "advance") else "replace"
    for case in inputs(base, SCENARIOS, first_id=101):
        if base == "replace":
            case["action"]["tire_id"] = arm
        yield case


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("arm", choices=ARMS)
    print(json.dumps(list(cases(parser.parse_args().arm))))
