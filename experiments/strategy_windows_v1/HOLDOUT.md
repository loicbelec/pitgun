# Six new strategy decisions

## Protocol frozen before scoring

Use the six [requests](holdout_cases.py) with new seeds, scheduled crossings
and two remaining stops. Keep all cases, including ties, unexpected winners
and failed inferences. The intent is to include situations where waiting,
moving only the first stop or abandoning the second stop can each help.
No promise of equal class counts. These are new plans on familiar circuits,
not independent track samples. The first two pairs each isolate the opening
compound. The last two plans test whether a late service is worth retaining.

Run **every** listed action through the native ten-car simulator. Keep the
plan outside the designated crossing. Compare against always keeping, always
advancing, each fixed replacement compound and the previous trend rule.
Measure total and per-case elapsed time saved against Keep, cumulative places
gained, exact minimum-time matches and time lost relative to the fastest of
five continuations. A tie gives full credit. Do not select a subset after
observing outcomes.

Use both existing projections unchanged from ff332e0 on all three pinned
local models (Ministral 3 14B, Qwen 3.5 9B with thinking disabled, Mistral
7B). Alternate projection order per scenario. One call per condition after
loading. No result data in the prompt. Report invalid answers and latency
separately. No substituted actions or dropped rows. This offline diagnostic
evaluates proposals, not the live transport deadline or trigger policy.

## Reading the comparison

The candidate set was committed as `e3b9428` before scoring. For each
scenario, switch only the command at the specified crossing. With two
stops left, these are the five distinct actions in the native experiment.

| Action | First service | New compound | Second service |
|---|---|---|---|
| Keep | Original lap | Planned | Retained |
| Advance | Next lap | Planned | Retained |
| Hard | Next lap | Hard | Cancelled |
| Medium | Next lap | Medium | Cancelled |
| Soft | Next lap | Soft | Cancelled |

The menu, five comparable laps at most, planned stops and measured facts
come from the [observation](holdout/briefs.jsonl). The runner checks the
exact set of actions before allowing a probe. The [outcomes](holdout/results.jsonl)
stay outside that path. Each group must match on the full observation
digest, player lap times through the crossing and the nine rival finish
times. Every player's actual service laps must match the projected choice.
The [proposals](holdout/trials.jsonl) resolve through the original menu.
Their request digests bind the projection, model tag and generation settings.
The recorded Ollama artifact digests are checked separately.

The prompt targets total time. An improvement need not change final rank.
Positive gains indicate faster finishes than the original plan. A negative
gain means an intervention cost time. For each scenario, subtract the
minimum time across its five actions from the chosen time to obtain the
lost time. Only the scored continuations reveal that minimum. It is not a
forecast available to a controller. The trend baseline uses the
[unchanged rule](paired.py) from the earlier study.

## Measured outcomes

Time saved against Keep in seconds. Bold cells identify the fastest action at
that crossing, including ties. Every scenario used ten cars.

| Start | After lap | Plan | Keep | Advance | Hard | Medium | Soft |
|---|---:|---|---:|---:|---:|---:|---:|
| Monza Hard | 18 | 22, 39 | 0 | -6.678 | **+22.052** | -84.723 | -197.037 |
| Monza Soft | 18 | 22, 39 | 0 | +24.966 | **+53.668** | -53.244 | -165.706 |
| Sakhir Hard | 20 | 24, 41 | **0** | -4.427 | -46.268 | -151.886 | -237.533 |
| Sakhir Soft | 20 | 24, 41 | 0 | **+27.255** | -14.610 | -120.378 | -206.016 |
| Barcelona Medium | 30 | 36, 59 | 0 | +44.899 | **+56.892** | -12.039 | -103.432 |
| Jeddah Soft | 26 | 31, 46 | 0 | +40.120 | **+65.183** | +59.091 | +0.996 |

| Policy | Context | Gain (s) | Places gained | Fastest | Lost time (s) | Median / max call (ms) |
|---|---|---:|---:|---:|---:|---:|
| Ministral 3 14B | evidence | -6.678 | -1 | 1/6 | 231.728 | 4239.0 / 5491 |
| Ministral 3 14B | context-v1 | +105.558 | -1 | 0/6 | 119.492 | 5309.5 / 5828 |
| Qwen 3.5 9B | evidence | -12.039 | +0 | 1/6 | 237.089 | 2874.5 / 3106 |
| Qwen 3.5 9B | context-v1 | -217.169 | -8 | 0/6 | 442.219 | 3354.5 / 3508 |
| Mistral 7B | evidence | -94.994 | -8 | 1/6 | 320.044 | 2601.0 / 3400 |
| Mistral 7B | context-v1 | -178.721 | -15 | 1/6 | 403.771 | 3303.0 / 3731 |
| Keep | — | +0.000 | +0 | 1/6 | 225.050 | — |
| Advance | — | +126.135 | -1 | 1/6 | 98.915 | — |
| Hard | — | +136.917 | -2 | 4/6 | 88.133 | — |
| Medium | — | -363.179 | -15 | 0/6 | 588.229 | — |
| Soft | — | -908.728 | -15 | 0/6 | 1133.778 | — |
| Trend | — | +40.472 | -1 | 0/6 | 184.578 | — |

Choices in the same order as the table of scenarios above. The three tyre
names mean that the first stop moves to the next lap and the second disappears.

| Model | Context | Monza H | Monza S | Sakhir H | Sakhir S | Barcelona | Jeddah |
|---|---|---|---|---|---|---|---|
| Ministral 3 14B | evidence | advance | keep | keep | keep | keep | keep |
| Ministral 3 14B | context-v1 | keep | advance | advance | keep | advance | advance |
| Qwen 3.5 9B | evidence | keep | keep | keep | keep | medium | keep |
| Qwen 3.5 9B | context-v1 | keep | medium | medium | keep | medium | keep |
| Mistral 7B | evidence | keep | keep | medium | keep | hard | keep |
| Mistral 7B | context-v1 | medium | keep | medium | keep | hard | soft |

## Interpretation

All 36 proposals validated, with zero chat calls above eight seconds in
Ollama 0.40.22. The models were preloaded individually in the order listed.
The first calls overlapped the end of native simulations. These timings
exclude model loading, MCP, queueing and browser transport. The projections
and generation settings are those of the [context experiment](CONTEXT.md).
The arms were computed independently of the calls. No game command was issued.

* All three action families win at least once. Hard replacement wins four
  times, Keep once and Advance once. Neither the class mix nor the frequencies
  reflect production play. The constant Hard policy saves 136.917 s but
  loses two places in total. It is a reference for this set only.
* Ministral improves by 112.236 s with extra context, but never chooses the
  fastest of the five actions with that projection. It advances at Sakhir
  on Hard, costing a position, and fails to advance on Soft. Score elapsed
  time and finishing position separately. At Barcelona every action yields
  tenth, with a 160.324 s spread between fastest and slowest.
* Qwen changes two decisions with enrichment. Both replacements commit to
  long Medium stints. Their combined additional loss is 205.130 s. The
  same presentation is not consistently useful across models.
* At Sakhir on Soft all six model conditions keep the plan despite the
  potential 27.255 s improvement. Wear reads 100% across the window.
  Test a bounded pre-saturation reference on new cases before changing
  defaults. Do not teach a blanket response to a saturated measurement.
* The Hard starts at Monza and Sakhir include rival-stop evidence, unlike
  their Soft counterparts. An identical initial setup apart from the tyres
  does not imply identical events. No causal claim about a single prompt
  field, a rival stop or model capability follows from these six cases.

Future provider probes can use the same frozen inputs and exact action
mapping without computing new race continuations. Preserve the provider's
effective schema, parameters, model revision, failures and timing separately.
Reusing these six cases for tuning makes them diagnostic examples thereafter.

## Reproduce

Use the framework's Python development requirements. Score recorded answers
offline from the repository root with no model, credentials or network.

```sh
dir=experiments/strategy_windows_v1
(cd "$dir" && python3 -m unittest)
python3 "$dir/holdout.py"
```

Replay the five arms sequentially to limit CPU load. Each invocation runs
six full GPs through the [Rust test harness](../../crates/pitgun-racing-simulator/src/control_prototype/relevance/comparison.rs)
with catalog v1.10.7 and qualified career physics. Compare both the inputs
released to controllers and the results with the checked-in evidence.

```sh
set -e
tmp=$(mktemp -d)
for arm in keep advance hard medium soft; do
  python3 "$dir/holdout_cases.py" "$arm" > "$tmp/$arm.json"
  PITGUN_DECISION_INPUT="$tmp/$arm.json" cargo test --release --locked \
    -p pitgun-racing-simulator --lib comparison::paired_races -- --ignored --nocapture > "$tmp/$arm.log"
  sed -n 's/^RESULT //p' "$tmp/$arm.log" >> "$tmp/results.jsonl"
done
sed -n 's/^BRIEF //p' "$tmp/keep.log" > "$tmp/briefs.jsonl"
diff -u "$dir/holdout/briefs.jsonl" "$tmp/briefs.jsonl"
diff -u "$dir/holdout/results.jsonl" "$tmp/results.jsonl"
python3 "$dir/holdout.py" --data "$tmp" --trials "$dir/holdout/trials.jsonl"
```

Optionally collect new local proposals. Use the installed models pinned
by [study.py](study.py). This sends 36 requests to local Ollama after
preloading each model. Model output and timing may vary across executions.
Keep the original evidence for reproducible scoring. The scorer rejects an
incomplete set of trials rather than silently converting failures to Keep.

```sh
trials=$(mktemp)
python3 "$dir/holdout.py" --probe > "$trials"
python3 "$dir/holdout.py" --trials "$trials"
```
