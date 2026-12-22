# What happens if the driver pits early?

A rival entering the pits provides evidence for a decision. The remaining
length of the next stint is one of the costs of acting. Consider an alert
after lap 18 with Mediums due at the end of lap 23 and Hards at lap 40.

| Action | Stops | Medium stint | Later planned reviews |
|---|---|---|---|
| `keep_plan` | 23, 40 | Laps 24–40 (17 laps) | 21, 38 |
| `advance_next_stop` | 19, 40 | Laps 20–40 (21 laps) | 38 |
| `pit_next_lap` with Mediums | 19 | Laps 20–53 (34 laps) | None |

## Local control contract

The native Racing experiment explicitly sets
`"advance_next_stop": "pitgun.racing-advance-next-stop/v1"` in the run
configuration. It requires the rival policy v2, scheduled reviews, service
windows and the player's own strategy observation. An omitted capability
is absent from the serialized configuration. The signed profile omits it.
The browser, provider adapters and Pitgun Connect still use their existing
two-action contracts.

The action within a proposal names the **original** lap of the next stop.

```json
{"kind":"advance_next_stop","planned_pit_lap":23}
```

The observation and service clock determine when the stop can happen.
The solver moves that stop to the open service boundary and reuses its
resolved compound. The old tyres finish the driving portion of that lap.
No caller selects an arbitrary intervention time or changes the compound.
The next planned tyre must already be delegated. Requests naming another
stop, arriving late or crossing a closed boundary cannot mutate the plan.
A timeout keeps the plan. An exact retry returns the original receipt.

The [simulator tests](../../crates/pitgun-racing-simulator/src/control_prototype/tests.rs)
check the receipt, the frozen driving prefix, the second scheduled review,
the tyre after service and replay against a separately configured fixed
plan. The [solver tests](../../crates/pitgun-racing-solver/tests/physical_kernel.rs)
also check invalid targets before a valid request on the same boundary.

## Paired full Grands Prix

The [input generator](interventions.py) selects four observed alerts from
the [first study](README.md). All three arms use the same ten-car race,
six-lap horizon, tyres, setup, seed and run configuration. Only the action
at the selected crossing changes. All other decisions keep the active plan.
Both early actions fit the same next compound. These are scripted experiments
with no model calls. The horizon and cases were selected after the first
study. They cannot establish how often a policy wins in normal play.

The report rejects mismatched inputs, frozen observations, elapsed lap
prefixes, rival times, incomplete races and missing or stale reviews.
Keeping the plan must match the original full result digest. When a single
stop remains, both early actions must have identical result digests.
The wear checkpoint is the crossing before the second planned service, or
before the finish for the last-stop control. Service resets the wear state.
Wear is rounded to basis points. The first reading of 10,000 is measured
only through the penultimate crossing. All these outcome measurements are
offline diagnostics and must stay out of the controller's inputs.

## Results on 21 December 2026

All twelve runs completed, covering 630 player laps. The
[paired results](interventions.json) report the player's elapsed time.
Positive differences below mean slower than keeping the active plan.

| Scenario | Alert | Keep | Advance one | Replace through finish |
|---|---|---|---|---|
| Monza III, delayed | 18 | P3 | +8.660 s, P4 | +83.851 s, P10 |
| Sakhir IV, delayed | 20 | P4 | +15.461 s, P4 | +144.479 s, P10 |
| Jeddah V, delayed | 17 | P7 | +2.910 s, P8 | +48.036 s, P9 |
| Jeddah V, original | 26 | P7 | +1.826 s, P7 | +1.826 s, P7 |

In the three delayed plans, advancing the first stop extended the Medium
stint by four laps. Retaining the second stop kept its scheduled review
at laps 38, 42 and 36 respectively. At Sakhir the wear reading at lap 43
rose from 71.37% to 88.12%. Cancelling the second stop entirely drove
the simulated wear reading to 100% on laps 47, 46 and 48 respectively.
In the original Jeddah plan only the Hard stop remained. Both early commands
moved it from 32 to 27 and produced the same canonical output.

Keeping the plan was fastest in these four comparisons. An early alert
alone does not justify pitting. A useful next experiment should include
independent scenarios where worn tyres make an earlier stop plausible,
compare with always keeping the plan, and show the controller the resulting
stint lengths before asking it to choose. This study does not compare
alternate compounds, dynamic opponent responses or model quality.

## Reproduce from the framework root

Run sequentially to keep CPU load low. Only temporary logs retain crossing
summaries. The checked-in report contains paired results and identities.

```sh
set -e
dir=experiments/strategy_windows_v1
tmp=$(mktemp -d)
(cd "$dir" && python3 -m unittest)
for arm in keep replace advance; do
  python3 "$dir/interventions.py" "$arm" > "$tmp/$arm.json"
  PITGUN_STRATEGY_CASES="$tmp/$arm.json" PITGUN_EARLY_HORIZON=6 \
    cargo test --locked --release -p pitgun-racing-simulator --lib \
    control_prototype::relevance::audit::record -- --ignored --nocapture > "$tmp/$arm.log"
done
python3 "$dir/interventions.py" report "$tmp"/*.log > "$tmp/interventions.json"
diff -u "$dir/interventions.json" "$tmp/interventions.json"
```
