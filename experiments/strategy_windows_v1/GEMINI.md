# Can an analyst improve the plan without finding the optimum?

The [six held-out situations](HOLDOUT.md) provide 30 complete race outcomes.
Reuse those outcomes to test a hosted strategist on exactly the same choices
as the three local models. The player's planned stops give a practical
reference. Count quicker, equal and slower finishes, then consider time saved,
places gained and worst losses. A correct choice key only establishes that
the proposal is legal. Citing a measurement only establishes that it exists.

## Results on 21 December 2026

The [first-attempt log](holdout/gemini.jsonl) has eleven valid answers
and one HTTP 503 on the enriched Barcelona request. The probe stopped at
that error. Only the two unattempted Jeddah calls were then issued.
The failed call has no latency measurement or fallback action. The valid
Barcelona answer remains in the log. Exclude that circuit for both contexts
and all providers in this comparison. This leaves two scenarios at Monza,
two at Sakhir and one at Jeddah. The original six-case local report is unchanged.

| Model | Initial gain (s) | Enriched gain (s) | Faster / equal / slower with enrichment | Net places with enrichment |
|---|---:|---:|---:|---:|
| Gemini 3.5 Flash Lite | 0 | +24.966 | 1 / 4 / 0 | 0 |
| Ministral 3 14B | −6.678 | +60.659 | 2 / 2 / 1 | −1 |
| Qwen 3.5 9B | 0 | −205.130 | 0 / 3 / 2 | −8 |
| Mistral 7B | −151.886 | −235.613 | 1 / 2 / 2 | −15 |

Gains compare the selected continuation with keeping the player's plan
at each crossing. The counts refer to the same baseline. These are five
scheduled decisions, not five independent trials of live driving.

Gemini kept the plan throughout the initial projection. With enrichment
it moved Monza's Soft stop from lap 22 to lap 19 and kept lap 39. The
car finished 24.966 s sooner, still tenth. Changing to Hard through the
finish could have gained more. At Sakhir on Soft both projections kept
the plan, missing 27.255 s. Every valid Gemini answer cited the same
measurement key, the change in elapsed time over the observed window.
This validates the measurement link without establishing causal reasoning.

All eleven valid calls completed within the 8 s comparison threshold,
with a maximum of 6.754 s. End-to-end delivery is untested. Treat the 503
as a service failure when testing fallback. An unavailable strategist must
leave the existing plan intact without claiming a model chose to keep it.

## Scope

The two projections use identical system instructions, user content and JSON
Schema across providers. The schema permits one legal choice and one available
measurement key. Each scenario gets one call per projection in alternating
order. No future data, name, standing, result digest or opponent identity
is included. These are synthetic Racing observations.

The adapter uses the game's Gemini 3.5 Flash Lite model alias, temperature
zero and maximum 512 output tokens. The local trials use a 256-token limit,
seed 7 and their recorded runner settings. Google reports a model version
string, not a pinned weights digest. Record the answer for replay. Do not
assume sampling or latency is directly comparable across runtimes.

The probe uses the provider HTTPS API independently of the game. The
experiment has no access to careers, delegated actions or score publication.
It does not test the live two-command controller, quota middleware, pairing
or MCP transport. A 20 s socket timeout allows measuring slow responses.
Report calls over the 8 s reference separately. Timings exclude the fixed
13 s pause between calls. No decision is applied to a game.

## Offline validation

From the framework root, with requirements-dev.txt installed:

```sh
dir=experiments/strategy_windows_v1
(cd "$dir" && python3 -m unittest)
python3 "$dir/holdout.py"
python3 "$dir/gemini_study.py" --with-local
```

The Gemini scorer checks all twelve entries, including order, model
revision, request and observation digests, legal actions, selected facts,
service plans and the recorded native outcomes. The schema and the action
resolver are shared with the local comparison. A missing trial prevents scoring. An explicit
failure excludes both sides of the pair, with the failure retained in the
report. Archived records omit credentials, raw provider bodies and private
reasoning.

## Optional live probe

Only use the following command with explicit provider authorization, a
separate allowance for 12 requests and GEMINI_API_KEY in the process
environment. Each invocation consumes provider quota independently of
the game's counter. The script requires a new output path and stops on
the first error. Keep the partial log if it stops. No retry is automatic.

```sh
tmp=$(mktemp -d)
python3 "$dir/gemini_study.py" --probe "$tmp/trials.jsonl"
python3 "$dir/gemini_study.py" --trials "$tmp/trials.jsonl"
```
