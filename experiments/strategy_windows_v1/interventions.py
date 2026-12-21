"""Paired whole-race counterfactuals using only observed early rival alerts."""
import json
import sys
from pathlib import Path

from cases import HERE, build

ARMS = ("keep", "replace", "advance")
# Three first-stop interventions and an unchanged reference with only one stop left.
WINDOWS = {"MONZA-3-later6": 18, "SAKHIR-4-later6": 20, "JEDDAH-5-later6": 17,
           "JEDDAH-5-reference": 26}


def inputs(arm):
    if arm not in ARMS:
        raise ValueError(arm)
    return [dict(case, choice=arm, at=WINDOWS[case["name"]])
            for case in build() if case["name"] in WINDOWS]


def read_trials(paths):
    rows = {}
    frames = {}
    for path in paths:
        # Each log is one arm. AUDIT follows its matching TRIAL line.
        key = None
        for line in Path(path).read_text().splitlines():
            if line.startswith("AUDIT "):
                audit = json.loads(line[6:])
                if key is None or key in frames or any(
                    rows[key][k] != audit[k] for k in ("name", "outcome", "run", "request", "decisions")
                ):
                    raise ValueError("Unpaired lap frames")
                frames[key] = audit["frames"]
                continue
            if not line.startswith("TRIAL "):
                continue
            row = json.loads(line[6:])
            key = (row["name"], row["choice"])
            if key in rows:
                raise ValueError(f"Duplicate trial {key}")
            rows[key] = row
    if set(rows) != {(n, a) for n in WINDOWS for a in ARMS}:
        raise ValueError("Expected all four scenarios and all three arms")
    for key, row in rows.items():
        samples = frames.get(key, [])
        if [s["lap"] for s in samples] != list(range(1, row["laps"])):
            raise ValueError(f"Incomplete lap frames {key}")
        # A service resets wear at the end of its lap. Use the previous
        # crossing for like-for-like comparisons before the second service.
        plan = row["observation"]["plan"]
        lap = (plan[1] if len(plan) > 1 else row["laps"]) - 1
        row["checkpoint"] = {k: samples[lap - 1][k] for k in ("lap", "wear_bp", "compound", "pace_ms")}
        row["first_wear_cap_lap"] = next(
            (s["lap"] for s in samples if s["wear_bp"] == 10000), None)
    return rows


def compare(name, rows, baseline):
    def require(ok, message):
        if not ok:
            raise ValueError(f"{name} {message}")

    keep, replace, advance = (rows[name, arm] for arm in ARMS)
    require(keep["request"] == baseline["request"], "input changed")
    require(keep["outcome"] == baseline["outcome"], "Keep changed the historical output")
    at = WINDOWS[name]
    seen = keep["observation"]
    require(seen["lap"] == at and seen["plan"][0] == seen["stop"], "wrong observation")
    require(4 <= seen["stop"] - at <= 6, "not an early stop")
    past = [lap for lap in keep["stops"] if lap <= at]
    require(keep["stops"] == past + seen["plan"], "baseline plan changed")
    require(replace["stops"] == past + [at + 1], "replacement kept a later stop")
    require(advance["stops"] == replace["stops"] + seen["plan"][1:], "wrong stop advanced")
    if len(seen["plan"]) == 1:
        require(replace["outcome"] == advance["outcome"], "last-stop control diverged")
    result = {}
    for arm in ARMS:
        row = rows[name, arm]
        for key in ("request", "run", "prefix", "rivals", "observation"):
            require(row[key] == keep[key], f"{arm} mismatched {key}")
        require(row["laps"] == baseline["laps"] and row["status"] == {"type": "finished"},
                f"{arm} did not finish")
        require(any(d["lap"] == at and d["rival"] and not d["planned"]
                    for d in row["decisions"]), f"{arm} missing rival alert")
        reviews = [d["lap"] for d in row["decisions"] if d["planned"] and d["lap"] > at]
        require(reviews == [lap - 2 for lap in row["stops"] if lap > at + 1],
                f"{arm} stale or missing later review")
        result[arm] = {k: row[k] for k in (
            "stops", "time_ms", "position", "outcome", "checkpoint", "first_wear_cap_lap")}
        result[arm].update(delta_ms=row["time_ms"] - keep["time_ms"], later_reviews=reviews)
    return dict(name=name, laps=keep["laps"], observation=seen, results=result,
                **{k: keep[k] for k in ("request", "run", "prefix", "rivals")})


def report(paths):
    rows = read_trials(paths)
    previous = json.loads((HERE / "results.json").read_text())["cases"]
    baseline = {c["name"]: c for c in previous}
    return [compare(name, rows, baseline[name]) for name in WINDOWS]


if __name__ == "__main__":
    if sys.argv[1] == "report":
        print(json.dumps(report(sys.argv[2:]), sort_keys=True, indent=2))
    else:
        print(json.dumps(inputs(sys.argv[1])))
