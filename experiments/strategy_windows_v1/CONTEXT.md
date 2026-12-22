# Does extra context change the choice?

This offline A/B diagnostic reuses the [six paired crossing observations](PAIRED.md).
It is exploratory. The observations motivated the extra features, and all six
races reward intervening. Use different races to test generalization.

## Observed results

Total time saved relative to the original plan across six scenarios.
Positive places indicate an improvement. Each model was queried once per
projection per scenario. All 24 answers passed the choice and evidence checks.

| Local model | Context | Saved (s) | Places | Best measured | Median call (s) |
|---|---|---:|---:|---:|---:|
| Qwen 3.5 9B | Original | 8.758 | −3 | 0/6 | 2.823 |
| Qwen 3.5 9B | Enriched | 8.758 | −3 | 0/6 | 3.259 |
| Ministral 3 14B | Original | 1.701 | 0 | 1/6 | 4.108 |
| Ministral 3 14B | Enriched | 101.968 | +1 | 3/6 | 4.979 |

Ministral repeated all six original request digests and returned the same
choice and measurement keys as the first campaign. With extra context it
changed three actions. At Sakhir on Hard it advanced the stop (+2.586 s).
At Jeddah on Soft it replaced the plan with Hard to the finish (+55.315 s),
beating the previous best measured continuation by 16.404 s. At Barcelona
with a late second stop it advanced (+42.366 s). This makes 100.267 s
additional savings on these cases. Qwen repeated all six choices across
projections. At Barcelona the Medium replacement produced a finish just
5 ms faster than keeping the late plan.

The larger action pool changes the retrospective best at Jeddah. Compare
regret only within the same pool. The original fixed trend rule saved
134.304 s and always advancing saved 176.823 s. On the saturated Sakhir
Soft case neither model acted, despite the new scale information. The next
test needs previously unseen windows where keeping the plan is preferable,
and a reference from before saturation if the live observation permits it.
Avoid promoting a default or attributing a gain to a single feature from
this exploratory set.

## What changed

Compare the original `evidence` projection with `context-v1`. Both share the
same system prompt, authorized choices, measurement keys and response schema.
The new projection computes three summaries from fields already disclosed:

* Count the comparable laps reading 10,000 basis points and identify whether
  the mounted set currently reads that limit. The rounded wear channel can
  saturate. The reading alone cannot indicate the rate of further wear.
* Identify the quickest of up to five comparable laps on the same set and
  subtract it from the latest lap time. This reference is local to the window.
  It cannot recover the pace of fresh tyres if the full window is worn.
* Show which later scheduled stops disappear and whether the next set must
  last until the finish. Advancing only the first service preserves subsequent
  stops. Replacing the plan can change both their count and the compound.

These are presentation changes in the Python experiment. The Rust observation,
its schema, simulation and game are unchanged. The five-lap window is bounded.
The model receives no continuation or outcome. This test varies all three
summaries together and cannot attribute a change to any individual field.

## Method

Use Ollama 0.40.22 locally, with installed model digests pinned in
[study.py](study.py). Each call uses temperature 0, seed 7, 2,048 context
tokens and up to 256 generated tokens. Qwen 3.5 9B Q4_K_M uses `think=false`.
Ministral 3 14B uses its default, preserving the previous requests. The two
configurations differ. Compare the effect of context within each model first.

For each model, preload it, then alternate which projection goes first across
successive scenarios. Each call starts a separate conversation. Latency covers
the local chat call after preloading. Prompt caching, model order and overlapping
native simulations may affect timing. The eight-second figure is a reference
only. No MCP round trip or live deadline is enforced here.

Archive the [24 responses](paired/context-trials.jsonl) and score them against
the original 19 native outcomes and [three additional races](paired/context-results.jsonl).
The latter cover the two Barcelona Medium replacements and the Jeddah Hard
replacement. All comparisons use the same pool of outcomes. Best measured
means fastest among the arms actually simulated for that case. The comparison
never substitutes a different compound. A new unmeasured action stops scoring.

## Reproduce

From the framework root with requirements-dev.txt installed, the default
commands run offline. The original study stays separately reproducible.

```sh
dir=experiments/strategy_windows_v1
(cd "$dir" && python3 -m unittest)
python3 "$dir/study.py"
python3 "$dir/context_study.py"
```

To recompute the three supplemental native races, run:

```sh
set -e
tmp=$(mktemp -d)
python3 "$dir/context_study.py" --rebuild > "$tmp/rebuild.json"
PITGUN_DECISION_INPUT="$tmp/rebuild.json" cargo test --release --locked \
  -p pitgun-racing-simulator --lib comparison::paired_races -- --ignored --nocapture > "$tmp/rebuild.log"
sed -n 's/^RESULT //p' "$tmp/rebuild.log" > "$tmp/rebuilt.jsonl"
diff -u "$dir/paired/context-results.jsonl" "$tmp/rebuilt.jsonl"
```

To sample fresh answers, use the two pinned models on localhost. Keep all
outputs outside the original evidence directory. The optional native step
runs only previously unmeasured choices. Reuse the archived responses for
exact offline score replay.

```sh
set -e
tmp=$(mktemp -d)
python3 "$dir/context_study.py" --probe > "$tmp/trials.jsonl"
python3 "$dir/context_study.py" --trials "$tmp/trials.jsonl" --missing > "$tmp/extra.json"
if grep -q '"request"' "$tmp/extra.json"; then
  PITGUN_DECISION_INPUT="$tmp/extra.json" cargo test --release --locked \
    -p pitgun-racing-simulator --lib comparison::paired_races -- --ignored --nocapture > "$tmp/extra.log"
  sed -n 's/^RESULT //p' "$tmp/extra.log" > "$tmp/extra.jsonl"
else
  touch "$tmp/extra.jsonl"
fi
python3 "$dir/context_study.py" --trials "$tmp/trials.jsonl" --additional-results "$tmp/extra.jsonl"
```
