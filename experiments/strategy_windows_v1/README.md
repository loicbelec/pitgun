# Racing strategy windows

How often could a strategist react to a rival's pit stop while there is still
time to change the player's plan? This experiment separates three questions.

1. What information had the simulator released at this crossing?
2. Would the policy offer a decision now, and would the planned review survive?
3. Would a particular decision improve the result? The [intervention experiment](INTERVENTIONS.md)
   measures this separately. The initial sweep always keeps the plan.

The [decision context experiment](DECISION_CONTEXT.md) freezes the Monza
crossing and checks three presentations with a local model. The
[paired model study](PAIRED.md) then asks two models to select an action
without seeing the GP results and measures the time cost of their choices.
The [context comparison](CONTEXT.md) reuses those same observations with
Qwen and Ministral to measure the effect of extra summaries.
The [new crossing study](HOLDOUT.md) freezes six further scenarios and scores
all five actions per scenario before comparing three local models.
The [Gemini comparison](GEMINI.md) reuses those outcomes to measure how
often an intervention actually improves the player's plan.
Install the framework's Python development requirements before running the
offline tests.

The [Connect pilot](CONNECT.md) takes the enriched context into an unsigned WASM session and checks native decisions and replay.

## Two policies, one observation stream

The [native filter](../../crates/pitgun-racing-simulator/src/control_prototype/relevance.rs)
consumes a rival stop once. Proximity means a gap at the same lap crossing
before service. It is neither the current distance nor a predicted gain.
Only a completed, released stop with a known crossing, at most 8 seconds of
gap and 120 seconds of age can qualify. Multiple rivals form one episode.

The current signed profile uses a two-lap horizon. At crossing N, the driver
can pit at N+1. The declared stop must be later than N+1 and no later than
N+2. Consequently only N+2 qualifies, exactly the planned review. Widening
that horizon in v1 closes the whole target episode on the first rival alert.

The experimental local `pitgun.racing-rival-pit-policy/v2` reserves the
planned review. An early alert is possible at most once for that stop.
The review must still be at least one cooldown away. With a two-lap cooldown
and a five-lap horizon this gives the following rule.

| Laps to declared stop | Behaviour |
|---|---|
| More than 5 | Observe only |
| 5 or 4 | Offer a decision if a fresh nearby rival stopped and budget permits |
| 3 | No extra question immediately before the review |
| 2 | Review the plan, merging any fresh eligible evidence |
| 1 or less | No opportunity to advance this stop |

The ordinary rival budget of three windows and the two-lap cooldown still
apply. Planned reviews remain independent of that budget. No stale event
is queued. An actual `pit_next_lap` **replaces the entire remaining plan**,
so the previous target disappears. The local `advance_next_stop` experiment
preserves the later stops and their scheduled reviews.

The game keeps its existing signed configuration and hosted call policy.
The generic framework has no provider, quota, circuit or tyre rules.
A model can receive an observation without being allowed to change anything.
Do not interpret an eligible window as a successful inference.

## Method

[Inputs](cases.py) cover Monza I, Montréal II, Monza III, Sakhir IV,
Jeddah V and Barcelona III. Four runs per case use the original plan,
the same plan with cooling points moved to engine, and two stress cases
delaying all player stops by four or six laps. The qualification procedure
reconstructs the nine opponents from catalog v1.10.7. Each circuit/era
uses one seed across the four variants. The delays deliberately probe the
timing boundary. They are not a distribution of real player behaviour.

The [test-only capture](../../crates/pitgun-racing-simulator/src/control_prototype/relevance/audit.rs)
reads the pending facts immediately before the real selector runs.
At each crossing it also calls the same native v1 filter with its maximum
eight-lap horizon and empty prior history. The offline [comparison](compare.py)
takes subsets, applies cooldown, coalescing and budgets, and checks v1
against every recorded decision. Stops are counted individually by first
exclusion. Windows are counted once per crossing. Unreleased or missing
facts never imply proximity. No future opponent plan enters the selector.

The optional pressure check requires two successive slower lap times with
increasing wear over three consecutive crossings on the same compound
and stint. It excludes a wear reset and a change of planned target.
It is an experimental filter, with no causal claim about degradation.
The native alert policy leaves those measurements available for analysis
instead of requiring a pace trend to acknowledge a rival stop.

## Results · 21 December 2026

[24 complete GPs](results.json) cover 1,396 player laps. Of 312 released
rival stops, 120 had no actionable target, 84 were beyond the maximum
horizon, 6 were stale and 45 exceeded the gap bound. The remaining 57
stops grouped into 16 potential windows. The figures below count windows.

| Candidate | Planned retained | Early | Total |
|---|---:|---:|---:|
| Signed settings, 2 laps | 36 | 0 | 36 |
| v1 widened to 6 | 20 | 16 | 36 |
| v2 at 4 | 36 | 0 | 36 |
| v2 at 5 | 36 | 7 | 43 |
| v2 at 6, 7 or 8 | 36 | 9 | 45 |
| v2 at 6, also requiring pressure | 36 | 6 | 42 |

Six laps is the shortest tested horizon admitting all nine spaced
opportunities. Seven candidate windows were too close to review time.
Seven of the nine early windows came from deliberately delayed plans.
The other two were in Jeddah with unshifted plans. Only six races had
an early window. Use pace and wear as context for now. A 30 ms drift
across laps 24–26 in Jeddah counts as pressure in this probe, but is weak
evidence for a pit stop. The estimates assume one local request per
window. Hosted participation stays on v1. No model was invoked.

## Reproduce

Run in the framework root with Python 3 and the Rust toolchain. The full
native sweep is opt-in and CPU intensive. It runs sequentially by default.
Temporary files hold crossing summaries, without raw sample histories.

```sh
dir=experiments/strategy_windows_v1
tmp=$(mktemp -d)
python3 "$dir/cases.py" > "$tmp/cases.json"
(cd "$dir" && python3 -m unittest)
cargo test --locked --release -p pitgun-racing-simulator --lib control_prototype
PITGUN_STRATEGY_CASES="$tmp/cases.json" cargo test --locked --release -p pitgun-racing-simulator --lib control_prototype::relevance::audit::record -- --ignored --nocapture > "$tmp/base.log"
python3 -c 'import json,sys; print(json.dumps([r for r in json.load(sys.stdin) if r["name"]=="MONZA-1-later6"]))' < "$tmp/cases.json" > "$tmp/check.json"
PITGUN_STRATEGY_CASES="$tmp/check.json" PITGUN_EARLY_HORIZON=5 cargo test --locked --release -p pitgun-racing-simulator --lib control_prototype::relevance::audit::record -- --ignored --nocapture > "$tmp/check.log"
python3 -c 'import json,sys; print(json.dumps([r for r in json.load(sys.stdin) if r["name"]=="JEDDAH-5-reference"]))' < "$tmp/cases.json" > "$tmp/jeddah.json"
PITGUN_STRATEGY_CASES="$tmp/jeddah.json" PITGUN_EARLY_HORIZON=6 cargo test --locked --release -p pitgun-racing-simulator --lib control_prototype::relevance::audit::record -- --ignored --nocapture >> "$tmp/check.log"
python3 "$dir/compare.py" "$tmp/base.log" --confirm "$tmp/check.log" > "$tmp/results.json"
diff -u "$dir/results.json" "$tmp/results.json"
```

The confirmation checks all recorded crossing summaries, the request and
result digests, and the observed v2 decisions against the shadow prediction.
The native tests also replay a seven-lap ten-car case with both Keep and Pit.
The result digest alone cannot attest to a competitor's score. This is a
local experiment with no score publication, release identity or hosted API.
