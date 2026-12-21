"""Offline Racing fixture. --mistral or --ministral sends its payload to local Ollama once.
No MCP pairing, live window, simulator write, download or fallback.
"""
import argparse
import hashlib
import http.client
import json
from pathlib import Path
from time import monotonic

import jsonschema

HERE = Path(__file__).resolve().parent
MODEL = "mistral:7b"
MINISTRAL = "ministral-3:14b"
PROMPT = """Minimize total race time. You have one frozen observation, no forecasts.
Select one exact action from options. A rival stop is evidence to review, not an order.
Compare how long the next set must last and which later stops survive. The configured
loss is per service, not a predicted gain. A crossing gap is historical and unsigned.
Wear is cumulative in basis points (100 bp = 1 percentage point), not remaining life.
First-to-last changes do not prove a cause. Do not invent an ideal temperature,
a failure threshold, future pace, rivals' plans or fuel range. If uncertain keep_plan.
Return only JSON with action and a short English rationale citing measured data
and a plan consequence (180 characters maximum)."""
CHOICE_PROMPT = """Minimize total elapsed race time. Choose one listed choice. Refer only
to the measured laps and the resulting plan for that choice. Stop numbers are
end-of-lap services. Advance moves the original stop to an earlier lap and
preserves later stops. Replace cancels all later stops. Check the required
length of the next set. A rival stop gives no evidence of tyre performance
or failure. Pre-stop gaps are historical. No forecast, compound comparison,
failure threshold or optimal temperature is available. A negative time delta
means the last comparable lap was faster. Wear is cumulative (100 bp = 1%).
Keep the plan when evidence is insufficient. Return JSON with choice and a
brief complete English sentence under 150 characters. Cite one measured fact
and one consequence. Do not claim an unmeasured cause or gain."""
EVIDENCE_PROMPT = """Minimize total race time. Select exactly one choice and the key of one
observed fact most relevant to your choice. The car stays on its current set
until the listed service. Each service has a configured cost. Compare how
long the following set has to last. A rival stop is a reason to review, not
proof of a tyre issue. Pre-stop gaps are historical. Wear is accumulated in
basis points, not a failure threshold. Negative last_minus_first_ms means
the last comparable lap was faster. No predicted gain, tyre lifetime or
comparative compound performance is known. Keep the plan if evidence is
insufficient. Answer only with choice and evidence keys. Do not output prose."""
GENERATION = dict(temperature=0, seed=7, num_ctx=2048, num_predict=256)


def compact(value):
    return json.dumps(value, separators=(",", ":"), sort_keys=True, allow_nan=False)


def digest(value):
    # This fixture uses only ASCII keys and portable integers.
    return "sha256:" + hashlib.sha256(compact(value).encode()).hexdigest()


def load_payload():
    envelope = json.loads((HERE / "monza-brief.json").read_text())
    return validate_envelope(envelope)


def validate_envelope(envelope):
    schema = json.loads((HERE.parents[1] / "schemas/racing-strategy-brief/v1.json").read_text())
    metadata, payload = envelope["metadata"], envelope["payload"]
    if (metadata["stream_id"] != "racing.player.strategy"
            or metadata["payload_schema"] != dict(id="racing-strategy-brief", version="1.0.0", digest=digest(schema))
            or digest(payload) != envelope["payload_digest"]):
        raise ValueError("Unexpected local brief identity")
    jsonschema.Draft202012Validator(schema).validate(payload)
    return payload


def menu(payload):
    # Keep the target identifier private. Only the selected key maps back
    # to an action from this frozen observation. Never parse a lap from text.
    choices = {}
    for option in payload["options"]:
        action = option["action"]
        stops = option["remaining_stops"]
        if action["kind"] == "keep_plan":
            key = "keep_plan"
        elif action["kind"] == "advance_next_stop":
            key = f"advance_{action['planned_pit_lap']}_to_{stops[0]}"
        elif action["kind"] == "pit_next_lap":
            key = f"replace_at_{stops[0]}_{action['tire_id']}"
        else:
            raise ValueError("Unknown action")
        if key in choices:
            raise ValueError("Ambiguous choice")
        choices[key] = option
    return choices


def facts(payload):
    state = payload["current_set"]
    result = {"mounted_set": {k: state[k] for k in ("tire_id", "laps_completed", "wear_bp")}}
    if payload["trend"] is not None:
        t = payload["trend"]
        for key in ("last_minus_first_ms", "mean_wear_increase_bp_per_lap"):
            result[key] = {k: t[k] for k in ("from_lap", "through_lap", key)}
    if payload["rival_stops"]:
        result["rival_stops"] = payload["rival_stops"]
    return result


def projection(profile="evidence", payload=None):
    if payload is None:
        payload = load_payload()
    if profile in ("choices", "evidence"):
        choices = menu(payload)
        data = {k: v for k, v in payload.items() if k not in ("options", "remaining_plan")}
        data["choices"] = [
            dict(choice=key, stop_after_laps=opt["remaining_stops"],
                 more_laps_on_current_set=opt["more_laps_on_current_set"], next_set=opt["next_set"])
            for key, opt in choices.items()
        ]
        # Keep later compounds visible without copying the entire action list.
        data["declared_stints"] = payload["remaining_plan"]
        if profile == "evidence":
            data["available_evidence"] = list(facts(payload))
            for option in data["choices"]:
                option["stay_on"] = payload["current_set"]["tire_id"]
            response = dict(type="object", additionalProperties=False, required=["choice", "evidence"],
                            properties=dict(choice=dict(type="string", enum=list(choices)),
                                            evidence=dict(type="string", enum=data["available_evidence"])))
            return dict(model=MODEL, stream=False, keep_alive="2m", options=GENERATION, format=response,
                        messages=[dict(role="system", content=EVIDENCE_PROMPT), dict(role="user", content=compact(data))])
        response = dict(type="object", additionalProperties=False, required=["choice", "rationale"],
                        properties=dict(choice=dict(type="string", enum=list(choices)),
                                        rationale=dict(type="string", minLength=1, maxLength=180)))
        return dict(model=MODEL, stream=False, keep_alive="2m", options=GENERATION, format=response,
                    messages=[dict(role="system", content=CHOICE_PROMPT), dict(role="user", content=compact(data))])
    if profile != "actions":
        raise ValueError("Unknown projection")
    variants = []
    for option in payload["options"]:
        action = option["action"]
        fields = {k: {"type": "string" if isinstance(v, str) else "integer", "const": v}
                  for k, v in action.items()}
        variants.append(dict(type="object", additionalProperties=False, required=list(fields), properties=fields))
    response = dict(type="object", additionalProperties=False, required=["action", "rationale"],
                    properties=dict(action={"oneOf": variants},
                                    rationale=dict(type="string", minLength=1, maxLength=180)))
    return dict(model=MODEL, stream=False, keep_alive="2m", options=GENERATION, format=response,
                messages=[dict(role="system", content=PROMPT), dict(role="user", content=compact(payload))])


def local(path, body=None):
    conn = http.client.HTTPConnection("127.0.0.1", 11434, timeout=60)
    try:
        conn.request("POST" if body else "GET", "/api/" + path, compact(body).encode() if body else None,
                     {"Content-Type": "application/json"})
        resp = conn.getresponse()
        if resp.status != 200:
            raise ValueError("Ollama unavailable")
        return json.loads(resp.read(65536))
    finally:
        conn.close()


def installed_digest(model):
    matches = [m for m in local("tags")["models"] if m["name"] == model]
    if len(matches) != 1 or any(matches[0].get(k) for k in ("remote_model", "remote_host")):
        raise ValueError("Expected exactly one installed local model")
    return matches[0]["digest"]


def infer(profile, payload=None, model=MODEL):
    if payload is None:
        payload = load_payload()
    wire = projection(profile, payload)
    wire["model"] = model
    choices = menu(payload) if profile != "actions" else {}
    installed = installed_digest(model)
    start = monotonic()
    result = local("chat", wire)
    elapsed = round((monotonic() - start) * 1000)
    message = result["message"]
    if (result["model"] != model or not result["done"] or result["done_reason"] != "stop"
            or message["role"] != "assistant" or message.get("tool_calls")):
        raise ValueError("Incomplete or unsupported model response")
    proposal = json.loads(message["content"])
    jsonschema.Draft202012Validator(wire["format"]).validate(proposal)
    if profile != "evidence" and not proposal["rationale"].strip():
        raise ValueError("Empty rationale")
    action = choices[proposal["choice"]]["action"] if choices else proposal["action"]
    grounded = {}
    if profile == "evidence":
        grounded = dict(cited_measurement=facts(payload)[proposal["evidence"]],
                        resulting_plan=choices[proposal["choice"]])
    return dict(model=model, profile=profile, resolved_action=action, **grounded, installed_digest=installed, request_digest=digest(wire),
                elapsed_ms=elapsed, prompt_tokens=result.get("prompt_eval_count"),
                proposal=proposal, applied=False)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    models = parser.add_mutually_exclusive_group()
    models.add_argument("--mistral", dest="model", action="store_const", const=MODEL)
    models.add_argument("--ministral", dest="model", action="store_const", const=MINISTRAL)
    parser.add_argument("--profile", choices=["actions", "choices", "evidence"], default="evidence")
    args = parser.parse_args()
    print(json.dumps(infer(args.profile, model=args.model) if args.model else projection(args.profile), indent=2))
