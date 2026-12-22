"""Local, synthetic storage experiment. All controller messages use integers."""
import argparse
from fractions import Fraction
import hashlib
import json
from pathlib import Path
import uuid

HERE = Path(__file__).resolve().parent
SCHEMA = json.loads((HERE / "measurement.json").read_text())
CASE = dict(network="IEEE14", solver="OpenLoadFlow", pypowsybl="1.18.0",
            line="L1-2-1", load="B3-L", demand_kw=[94200, 109200, 109200],
            interval_s=300, capacity_wh=5000000, initial_wh=3000000,
            reserve_wh=1000000, efficiency_percent=90, limit_kw=15000, threshold_kw=160000)


def digest(value):
    # Restricted to the ASCII, integer-only records in this fixture.
    raw = json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False)
    return "sha256:" + hashlib.sha256(raw.encode()).hexdigest()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def balance(wh, power_kw):
    require(type(power_kw) is int and power_kw in (0, CASE["limit_kw"]), "Illegal discharge")
    used_wh = Fraction(power_kw * 1000 * CASE["interval_s"] * 100,
                       3600 * CASE["efficiency_percent"])
    final = wh - used_wh
    require(CASE["reserve_wh"] <= final <= wh <= CASE["capacity_wh"], "Storage bounds")
    return final


def flow(tick, power_kw):
    import pypowsybl as pp
    require(pp.__version__ == CASE["pypowsybl"], "Wrong solver version")
    pp.set_config_read(False)
    network = pp.network.create_ieee14()
    network.update_loads(id=CASE["load"], p0=(CASE["demand_kw"][tick] - power_kw) / 1000)
    result = pp.loadflow.run_ac(network, parameters=pp.loadflow.Parameters(distributed_slack=False),
                                provider=CASE["solver"])
    require(len(result) == 1 and result[0].status == pp.loadflow.ComponentStatus.CONVERGED,
            "AC solution failed")
    return round(1000 * network.get_lines().loc[CASE["line"], "p1"])


def observe(execution, line_kw):
    require(str(uuid.UUID(execution)) == execution and uuid.UUID(execution).version == 7,
            "Invalid execution")
    payload = dict(line_kw=line_kw, threshold_kw=CASE["threshold_kw"],
                   discharge_limit_kw=CASE["limit_kw"], stored_wh=CASE["initial_wh"])
    metadata = dict(execution_id=execution, run_digest=digest(CASE), stream_id="line-1-2",
                    sequence=0, clock=dict(kind="logical-fixed-step", epoch=0,
                                          tick_numerator_us=CASE["interval_s"] * 1000000,
                                          tick_denominator=1),
                    observed_through_tick=1, coverage=dict(start_tick=1, end_tick=1),
                    payload_schema=dict(id="experiment.ieee14.storage", version="0.1.0",
                                        digest=digest(SCHEMA)), source_records=[])
    return dict(schema_version="pitgun.simulation-observation/v1", metadata=metadata,
                payload=payload, payload_digest=digest(payload))


def evaluate(execution, controller):
    initial = flow(0, 0)
    line_kw = flow(1, 0)
    observation = observe(execution, line_kw)
    # Observation does not itself grant a decision. The host opens one window.
    require(line_kw > CASE["threshold_kw"], "Fixture did not trigger")
    answer = controller(observation)
    require(type(answer) is dict and set(answer) == {"discharge_kw"}, "Invalid response")
    power = answer["discharge_kw"]
    final = balance(CASE["initial_wh"], power)
    return dict(case=CASE, observation=observation, request_digest=digest(observation),
                proposal=answer, applied=dict(tick=2, discharge_kw=power),
                final_wh=dict(numerator=final.numerator, denominator=final.denominator),
                initial_kw=initial, baseline_kw=flow(2, 0), controlled_kw=flow(2, power))


def replay(log):
    def recorded(observation):
        require(digest(observation) == log["request_digest"], "Wrong input")
        return log["proposal"]
    result = evaluate(log["observation"]["metadata"]["execution_id"], recorded)
    require(digest(result) == digest(log), "Replay mismatch")
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--record", type=Path)
    mode.add_argument("--replay", type=Path)
    args = parser.parse_args()
    if args.record:
        import secrets
        from relay import ask
        # Synthetic UUIDv7 with current Unix milliseconds.
        import time
        number = ((time.time_ns() // 1000000) << 80) | (7 << 76) | (secrets.randbits(12) << 64)
        execution = str(uuid.UUID(int=number | (2 << 62) | secrets.randbits(62)))
        result = evaluate(execution, ask)
        with args.record.open("x") as file:
            json.dump(result, file, indent=2)
            file.write("\n")
    else:
        result = replay(json.loads(args.replay.read_text()))
    print(json.dumps({k: result[k] for k in ("initial_kw", "baseline_kw", "controlled_kw",
                                            "applied", "final_wh")}))
