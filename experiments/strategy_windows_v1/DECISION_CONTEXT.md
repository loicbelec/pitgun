# From a lap crossing to a strategy choice

At Monza III, five rivals stopped on lap 17. When the player completed
lap 18, should the team react? The simulator can say which actions are
possible and how each changes the declared plan. The controller must
decide whether the evidence warrants a change.

This is a local experiment. The career, signed service policy, hosted
models and Pitgun Connect pairing are unchanged. The model probe reads
one fixed observation over loopback and has no route to apply an action.

## Read the observation

Open the [frozen example](monza-brief.json). The first layer identifies
the execution, run, sequence, time horizon, schema and source records.
Only selected fields inside the payload reach the model.

| Measured at the horizon | Interpretation |
|---|---|
| Hard tyres, 18 laps, 44.37% accumulated wear | No calibrated failure threshold or estimate of remaining life |
| Lap 14 took 105,067 ms and lap 18 took 104,974 ms | A 93 ms reduction despite increasing wear. The last interval was 1 ms slower. |
| 971 basis points of wear across four intervals | 2.43 percentage points per lap, rounded to the nearest basis point |
| Five rival services on lap 17 | Historical absolute crossing gaps. No current running order or competitor plans |
| Configured service penalty of 22 s | One component of the cost of a stop. Warm-up and subsequent tyre performance still matter. |

The initial plan is the deliberately delayed Monza case from the
[paired study](INTERVENTIONS.md). The three available decisions below use
the same next compound. Full replacement also permits Hard and Soft here.

| Choice | More laps on current Hard | Stop after lap | Next Medium set |
|---|---:|---|---:|
| Keep | 5 | 23, 40 | 17 laps |
| Advance the next service | 1 | 19, 40 | 21 laps |
| Replace through the finish | 1 | 19 | 34 laps |

These lengths follow from inclusive stint ranges. The lap ending at
service still uses the old tyre. No future lap times are computed for
these alternatives. The solver may already have driven the next lap to
locate the service boundary. Those measurements stay outside this view.

## What belongs where

1. The Racing solver commits the lap and signals actual service. Recording
   that signal also handles replacement by the same compound.
2. [Context history](../../crates/pitgun-racing-simulator/src/control_prototype/context.rs)
   keeps one to five completed player laps. The latest service lap is
   tracked separately. No telemetry archive is required for this feature.
3. A cadence and an event can share a single consultation. An early rival
   alert under policy v2 leaves the later planned review intact when the
   plan is kept. Passive observations never request inference.
4. The [Racing projection](../../crates/pitgun-racing-simulator/src/control_prototype/decision.rs)
   skips the start, service lap and first lap after service. At least
   three contiguous comparable laps are required for a trend. Missing
   trends serialize as null. The time delta is last minus first. The wear
   rate uses the difference of rounded endpoints divided by the number of
   intervals. Both are descriptive, with no correction for fuel or traffic.
5. The [experimental schema](../../schemas/racing-strategy-brief/v1.json)
   describes an integer payload limited to 8,192 bytes. The generic
   [observation envelope](../../docs/SIMULATION_OBSERVATION_V1.md) binds it
   to the native decision and the typed consultation. Stream identity,
   ordering and time horizons belong in the framework. Tyre rules,
   comparability and choice construction belong in Racing.
6. The offline adapter maps each unique choice to an exact authorized
   action from the frozen input. The model cannot set a new lap or compound
   by writing prose. In a future live integration, a response still needs
   the original observation identity, open window and simulator validation.

## Three local trials with Mistral 7B

The [archived responses](monza-probes.json) include model-reported identity,
request digests, elapsed times and the exact replies. The same input, seed 7,
temperature 0, context limit 2,048 and output limit 256 were used. The
instructions, projection and output schema changed together.

| Profile | Response | Finding |
|---|---|---|
| actions | Advance stop 23 | The explanation treated 23 as the new service lap and invented supporting evidence about the compound. |
| choices | Keep | The explanation called the mounted Hard tyres Medium. Both prose responses ended abruptly. |
| evidence | Keep, citing rival stops | The selected evidence exists. It explains why the review opened, but does not establish that keeping is optimal. |

A valid reference prevents fabricated numbers from entering the displayed
measurement. It cannot prove causal reasoning. This single example was used
to refine the prompt. It cannot rank models or isolate the effect of one
prompt change. Compare separately on unseen cases where keeping, advancing
and replacing each have a plausible advantage. Measure elapsed time against
always keeping, invalid choices, unsupported claims and latency. Retain the
resolved choice and evidence for replay rather than calling a model again.

## Reproduce

Use Python with the framework's requirements-dev.txt installed. From the
framework root the default command prints the request without any network
access. Use `--mistral` for a locally installed mistral:7b or `--ministral`
for ministral-3:14b. The [paired model study](PAIRED.md) preserves this
prompt and reports the Monza control separately from six new cases.

```sh
dir=experiments/strategy_windows_v1
python3 scripts/validate-schemas.py
(cd "$dir" && python3 -m unittest)
python3 "$dir/probe_brief.py"
python3 "$dir/probe_brief.py" --profile evidence --mistral
```

For a fresh native capture, run the following commands. The probe stops at
the first decision. It requires no model, remote service or score submission.

```sh
set -e
dir=experiments/strategy_windows_v1
tmp=$(mktemp -d)
python3 "$dir/cases.py" > "$tmp/cases.json"
PITGUN_STRATEGY_CASES="$tmp/cases.json" cargo test --release --locked \
  -p pitgun-racing-simulator --lib audit::monza_brief -- --ignored --nocapture > "$tmp/race.log"
sed -n 's/^BRIEF //p' "$tmp/race.log" | python3 -m json.tool --indent 2 > "$tmp/brief.json"
diff -u "$dir/monza-brief.json" "$tmp/brief.json"
```
