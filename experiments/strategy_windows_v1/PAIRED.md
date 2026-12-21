# Does the choice improve the race?

A strategy proposal can be well formed, cite a real measurement and still
lose the race. Here we measure the consequences with the native solver
independently of the model call.

## What the model knows

At one preselected crossing per race, release a [strategy brief](DECISION_CONTEXT.md)
with up to five comparable player laps, the mounted tyres, relevant rival
services and the remaining plan for each legal action. Use the unchanged
Monza evidence prompt. The model selects one action key and one measurement key.
A measurement identifies what the model cited. It cannot establish why it
chose that action. The solver supplies the underlying numbers and the plan.

The local Ollama script accepts only the frozen views on its inference path.
Requests omit scenario names, provenance, seed, later laps and race results.
The scoring path uses the recorded selections without any inference.
The two models have identical generation settings (temperature 0, seed 7,
2,048 context, 256 maximum generated tokens). Each receives a separate
stateless request, in the listed order, after model loading. The local
model digest and request digest accompany every answer.

## Experimental controls

| Circuit and era | Seed | Decision after | Original stops | Tyres |
|---|---:|---:|---|---|
| Sakhir IV | 64101 | 21 | 26, 40 | Hard or Soft → Medium → Hard |
| Jeddah V | 64102 | 20 | 25, 38 | Hard or Soft → Medium → Hard |
| Barcelona III | 64103 | 31 | 37, 52 or 37, 63 | Medium → Hard → Soft |

These are deliberately challenging plans, chosen before running the comparisons.
The circuits were studied previously, with different plans or seeds. This
is a small diagnostic set of three pairs. The pairs are correlated, and
the plans do not represent the distribution of player choices.

Run each case three times using catalog v1.10.7, qualified career physics
and the same nine calibrated rivals. A scheduled consultation fixes the
crossing even when there is no nearby rival stop. Keep the original plan
at every other consultation. At the chosen crossing:

* **Keep** executes both planned stops.
* **Advance** moves the first stop to the end of the next lap and retains
  the second stop.
* **Replace** also pits at the end of the next lap, using the same next
  compound, then runs that set through the finish.

The experimental script checks the observation identity, player lap times
through the crossing, nine rival finish times, actual service laps and race
completion before comparing results. There are five legal choices at each crossing. If a model picks a different
replacement compound, scoring stops until that continuation is simulated.
This happened once, for Mistral 7B on Soft at Jeddah. A 19th race measures
that exact proposal. The three original outcomes stay intact.

Compare against always keeping and a simple rule defined before scoring.
The rule advances when every comparable lap is slower, elapsed time increases
and average wear growth is positive. Otherwise it keeps the plan.
A positive gain means a faster finish than Keep. Regret is the time lost
against the fastest measured action, which is only knowable
after the race. Neither is a forecast.

## Findings

Each entry below is **time saved in seconds versus Keep**, rounded to
milliseconds. Positive is faster. Replace uses Medium at Sakhir and Jeddah,
Hard at Barcelona. The last two columns show the actual proposals.

| Crossing | Advance | Replace | Ministral 3 14B | Mistral 7B |
|---|---:|---:|---|---|
| Sakhir Hard | +2.586 | −139.662 | Keep | Replace |
| Sakhir Soft | +42.519 | −99.929 | Keep | Keep |
| Jeddah Hard | +1.701 | −16.116 | Advance | Replace |
| Jeddah Soft | +38.911 | +21.014 | Keep | Replace with Soft (−61.991) |
| Barcelona stop 52 | +48.740 | +65.173 | Keep | Replace |
| Barcelona stop 63 | +42.366 | +61.323 | Keep | Keep |

| Policy | Sum saved (s) | Best measured | Places gained in total | Median / max call (s) |
|---|---:|---:|---:|---:|
| Keep | 0 | 0/6 | 0 | — |
| Always advance (retrospective) | +176.823 | 4/6 | +2 | — |
| Always replace (retrospective) | −108.197 | 2/6 | −11 | — |
| Trend rule | +134.304 | 3/6 | +1 | — |
| Ministral 3 14B | +1.701 | 1/6 | 0 | 3.916 / 4.717 |
| Mistral 7B | −152.596 | 1/6 | −12 | 2.560 / 3.165 |

The 12 choices and evidence keys validated. Calls used Ollama 0.40.22
on the same Mac, running Ministral first. The native simulation was still
running for part of the test. These durations exclude model loading,
MCP, queueing and browser transport. They do not establish a live deadline.
The separate [Monza control](paired/monza-control.json) returned Keep,
citing the 93 ms improvement, in 5.299 s. Monza was used for prompt design.

Three lessons from the paired outcomes:

* At Sakhir on Soft, wear was already capped at 100% on all five laps.
  The last lap improved by 306 ms. The trend rule and both models missed
  a 42.519 s opportunity. A flat reading at the cap hides further wear.
* At Jeddah on Soft, removing the second stop could gain 21.014 s on
  Medium or lose 61.991 s on Soft. Scoring only the command kind would
  give Mistral 7B credit for the wrong compound.
* Barcelona's two observations differ only in options and remaining plan.
  Replacing both services produced the same finishing time either way.
  Even a 65.173 s improvement left this car tenth.

Every case benefited from acting. A constant Advance policy would save
176.823 s here, outperforming even the trend rule. This is a retrospective
diagnostic, not a general strategy ranking. Keep won the previous
[intervention study](INTERVENTIONS.md). All six current observations are
scheduled, without rival service evidence. This says nothing about choosing
a trigger, negotiating repeated decisions or predicting an opponent.

For the next evaluation, balance the situations where each action can win,
reserve unseen races and compare against constant policies. Test whether
identifying a saturated measurement, exposing a bounded same-compound
pace reference and highlighting deleted stops help. Derive each feature
only from data available at the crossing. Keep the original prompt as a
control because it instructs uncertain models to keep the plan.

## Reproduce

From the framework root, with requirements-dev.txt installed, score the
recorded evidence without an Ollama server or a Rust build.

```sh
dir=experiments/strategy_windows_v1
(cd "$dir" && python3 -m unittest)
python3 "$dir/study.py"
```

For an independent native replay, run sequentially. This computes 18 planned GPs and one additional continuation.
The trial execution IDs and runtime marker are reproducible local fixtures.
No authorization, production score or live model command is created.

```sh
set -e
dir=experiments/strategy_windows_v1
tmp=$(mktemp -d)
for arm in keep advance replace; do
  python3 "$dir/paired.py" "$arm" > "$tmp/$arm.json"
  PITGUN_DECISION_INPUT="$tmp/$arm.json" cargo test --release --locked \
    -p pitgun-racing-simulator --lib comparison::paired_races -- --ignored --nocapture > "$tmp/$arm.log"
  sed -n 's/^RESULT //p' "$tmp/$arm.log" >> "$tmp/results.jsonl"
done
sed -n 's/^BRIEF //p' "$tmp/keep.log" > "$tmp/briefs.jsonl"
diff -u "$dir/paired/briefs.jsonl" "$tmp/briefs.jsonl"
cp "$dir/paired/trials.jsonl" "$tmp/trials.jsonl"
python3 "$dir/study.py" --data "$tmp" --extra > "$tmp/extra.json"
PITGUN_DECISION_INPUT="$tmp/extra.json" cargo test --release --locked \
  -p pitgun-racing-simulator --lib comparison::paired_races -- --ignored --nocapture > "$tmp/extra.log"
sed -n 's/^RESULT //p' "$tmp/extra.log" >> "$tmp/results.jsonl"
diff -u "$dir/paired/results.jsonl" "$tmp/results.jsonl"
python3 "$dir/study.py" --data "$tmp"
```

Optionally run fresh inference with both pinned local models. Save the
new answers separately. The model can vary across runtimes or hardware,
even with the same settings. To reproduce the score, retain the answers.

```sh
python3 "$dir/study.py" --data "$tmp" --probe > "$tmp/trials.jsonl"
python3 "$dir/study.py" --data "$tmp"
```
