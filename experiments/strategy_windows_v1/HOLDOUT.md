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
