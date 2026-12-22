"""Offline, single-crossing comparison on frozen ten-car races."""
import argparse
import copy
import json

from cases import build

SCENARIOS = [
    ("sakhir-hard", "SAKHIR-4", 64101, 21, [26, 40], ["hard", "medium", "hard"]),
    ("sakhir-soft", "SAKHIR-4", 64101, 21, [26, 40], ["soft", "medium", "hard"]),
    ("jeddah-hard", "JEDDAH-5", 64102, 20, [25, 38], ["hard", "medium", "hard"]),
    ("jeddah-soft", "JEDDAH-5", 64102, 20, [25, 38], ["soft", "medium", "hard"]),
    ("barcelona-early", "BARCELONA-3", 64103, 31, [37, 52], ["medium", "hard", "soft"]),
    ("barcelona-late", "BARCELONA-3", 64103, 31, [37, 63], ["medium", "hard", "soft"]),
]
ARMS = ("keep", "advance", "replace")


def trend_policy(payload):
    """Simple comparator fixed before scoring. No wear threshold or forecast."""
    t = payload["trend"]
    if (t and t["every_lap_slower"] and t["last_minus_first_ms"] > 0
            and t["mean_wear_increase_bp_per_lap"] > 0):
        return "advance"
    return "keep"


def inputs(arm, scenarios=SCENARIOS, *, first_id=1):
    sources = {c["name"]: c["request"] for c in build()}
    for i, (name, source, seed, at, stops, tires) in enumerate(scenarios, first_id):
        request = copy.deepcopy(sources[source + "-reference"])
        request["seed"] = seed
        data = request["input"]
        player = next(p for p in data["competitors"] if p["is_player"])
        stints = [dict(tire_id=t, laps=b - a)
                  for a, b, t in zip([0] + stops, stops + [data["laps"]], tires, strict=True)]
        player["stint_strategy"] = dict(pit_laps=stops, stints=stints)
        data["pit_strategy"]["player_pit_laps"] = stops
        action = dict(keep=dict(kind="keep_plan"),
                      advance=dict(kind="advance_next_stop", planned_pit_lap=stops[0]),
                      replace=dict(kind="pit_next_lap", tire_id=tires[1]))[arm]
        yield dict(name=name, request=request, at=at,
                   execution=f"019b0000-0000-7000-8000-{i:012d}", action=action)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("arm", choices=ARMS)
    print(json.dumps(list(inputs(parser.parse_args().arm))))
