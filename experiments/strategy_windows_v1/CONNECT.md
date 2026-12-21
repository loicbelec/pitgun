# From observation to an applied stop

A seven-lap Monza test starts ten cars together. The player plans to stop
after laps 4 and 6. After lap 2, the simulator releases a single review
covering the planned stop and a group of nine rival stops. A model can
cite that event but cannot infer a rival's next compound or remaining pace.

| Participant answer | Actual stops | Effect |
|---|---|---|
| `keep_plan` | 4, 6 | Original stints |
| `advance_4_to_3` | 3, 6 | Mount Medium one lap earlier and retain Hard after lap 6 |
| `replace_at_3_hard` | 3 | Mount Hard through the finish |

## Follow the contract

1. Read the pending observation with `read_experimental_controlled_racing_strategy_json`.
   The unsigned session supplies the execution UUID and the digest of the
   underlying player observation. Reading never advances the engine.
2. A private loopback assignment grants exactly `race-strategist / review-plan / propose`
   for one execution. Connect binds the [input](../../schemas/racing-strategy-brief/v1.json)
   at 1.0.0 and the [choice](../../apps/pitgun-cli/src/connect/strategy-output.json)
   at 0.1.0 by their canonical digests. Legacy jobs and advice grants are ineligible.
3. The [Rust projection](../../crates/pitgun-racing-simulator/src/control_prototype/decision/provider.rs)
   is shared by the CLI and WASM. It checks the declared stints, the feasible
   edits and trend arithmetic. It sends only the bounded context, instruction
   and dynamic enums to the model. The host keeps execution IDs, credentials,
   future simulation and final standings private. The provider profile is
   `pitgun.racing-strategy-context/v1`.
4. A reply such as `{"choice":"advance_4_to_3","evidence":"rival_stops"}`
   must name a listed edit and available measurement. The evidence key lets
   a UI retrieve the fact. It cannot prove the model reasoned correctly.
   The MCP receipt still says `applied: false`.
5. Call `resolve_experimental_controlled_racing_strategy_json` with the
   original observation digest and raw reply. Only the current frozen menu
   maps the key to an action. Submit through the original native proposal
   path, which checks the legal service window and idempotency key.
   Replay the recorded proposals without calling any provider.

The local pilot keeps model identity and evidence in a separate host record.
The native source `reference_controller` alone cannot identify a model.
A missed deadline or unavailable participant has explicit fallback provenance.
The existing signed career, verification contracts and published catalogs
remain unchanged.

## Reproduce the offline checks

```sh
cargo test --locked -p pitgun-cli --bin pitgun strategy_tests
cargo test --locked -p pitgun-racing-simulator --lib strategy_brief_merges
```

The CLI checks all six [frozen cases](HOLDOUT.md) against fingerprints of
the Python `projection("context-v1", payload)`. Hash the canonical object
with fields `version` (the provider profile), `instructions` (system message),
`context` (user message string) and `format` (response schema). Enum order
matters. The simulator test also covers a simultaneous cadence, rival and
planned review and the review that survives the earlier stop.

In the local integration run Mistral 7B chose Keep and cited the rival
stops. A scripted MCP participant exercised Advance. Both runs replayed
with identical receipts and result evidence. This short fixture exercises
the protocol. Use the [paired study](GEMINI.md) for strategy comparisons.
