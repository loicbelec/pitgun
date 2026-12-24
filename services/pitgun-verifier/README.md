# pitgun-verifier

See the [service inventory](../../docs/SERVICES.md) for deployment status and storage boundaries.

Experimental service control: `POST /v1/verifications/racing/services`, with
`GET /v1/verifications/racing/services/readyz`. The separate route replays a
configured hash-pinned Pitgun WASM/bridge using a fixed restricted Node adapter;
it does not fall back to cross-target native floating-point comparisons. It is
off by default. The old routes are unchanged. See
[configuration and proof scope](../../docs/RACING_SERVICE_AUTHORIZATION_V1.md).

`pitgun-verifier` independently validates deterministic execution evidence. The
Racing workload is its first hosted adapter.

The verification engine:

1. verifies the Authority signature, audience, validity window, and `run_id`;
2. checks the strict Racing V1 contract profile;
3. resolves the statically linked model and retained immutable Simulation Pack;
4. checks the retained Authority policy identity;
5. recalculates receipt, output, and telemetry-summary digests;
6. binds the concrete `execution_id` to the authorized run;
7. replays the exact Racing workload through `pitgun-runtime`;
8. emits `VerificationVerdictV1`.

For catalog-governed dynamic attempts, the verifier also authenticates the
signed initial attempt and decision envelope, derives the final contract from
the exact completed instruction timeline, binds the Authority-owned
`execution_id`, and replays that timeline against the retained physical
resources. The resulting verdict carries the final dynamic `run_id`, not the
initial attempt identity.

For the non-production Model V3 thermal candidate, submitted lineage also
contains the exact catalog release, Simulation Pack, model, and reviewed
thermal-family profile digest. The Verifier reconstructs that projection from
its retained catalog before replay and rejects substitutions.

## Catalog-backed and direct-pack runs

The signed deterministic contract contains the immutable Simulation Pack
identity, not the mutable catalog discovery path. A catalog-backed Authority
request and a direct immutable-pack request therefore have the same verifier
semantics when they select the same pack.

The verifier resolves that exact identity from its retained catalog/archive.
Missing retained bytes produce a retryable `PENDING` decision. A present but
different identity produces terminal `REJECTED`.

## Boundaries

The pure engine does not:

- trust a client-provided verdict;
- persist leaderboard rows;
- consume an authorization nonce;
- claim durable idempotency;
- perform mutable `latest` discovery;

The `pitgun-verifier` binary exposes an internal worker API:

- `GET /healthz`;
- `GET /readyz`;
- `POST /v1/verifications/racing`.
- `POST /v1/verifications/racing/attempts`.

The first endpoint preserves immutable-run compatibility. The second accepts
`RacingDynamicVerificationSubmissionV1` and fails closed on missing, inserted,
reordered, out-of-bounds, or physically inconsistent instruction histories.

`PENDING` uses HTTP 202. Terminal `VERIFIED` and `REJECTED` decisions use HTTP
200 because both are successfully processed, server-owned verdicts. Malformed
transport input and internal failures are not verdicts.

Deterministic replay runs on bounded blocking workers. Configure the limit with
`PITGUN_VERIFIER_MAX_CONCURRENT_REPLAYS`; the VPS-oriented default is `2`.

The opt-in service-control WASM replay has a separate operator process budget:
`PITGUN_SERVICE_REPLAY_TIMEOUT_SECONDS` (default `120`, integer `1..=600`).
Choose it from a full-race measurement on the target host, and give the calling
API a longer timeout. A timeout remains `PENDING/dependency_unavailable`, never a
successful verification. The child is killed and reaped before its shared slot
is released. This setting changes no signed deadline, runtime, physics, history,
or evidence comparison. Requests cannot supply it. Process failure, timeout and
adapter failure produce bounded operational diagnostics without proof bodies.

For both worker POST routes, authorization timeliness uses the server clock after
the complete JSON evidence has been received and decoded, **before** waiting for a
replay slot. The same captured time is passed to the pure verifier and recorded
in its verdict. Queue congestion cannot expire evidence already received in time;
evidence received after its signed deadline remains rejected. Concurrency limits,
signature checks and signed validity bounds are unchanged. No client timestamp is
accepted. A separate API storing a `PENDING` submission does not extend this window
if it only forwards the evidence to this worker after expiry.

The worker loads:

- retained Authority HMAC verification material from
  `PITGUN_SIGNING_SECRET_FILE` (or inline material only for local development);
- its retained key identifier from `PITGUN_SIGNING_KEY_ID`;
- its expected audience from `PITGUN_VERIFIER_AUDIENCE`;
- its exact Racing generation from `PITGUN_RACING_MODEL_VERSION` (V1 by default,
  with `0.10.0` reserved for the non-production V3 thermal candidate);
- the immutable Racing release from `PITGUN_RACING_CATALOG_RELEASE_DIR`;
- its dynamic-attempt generation from `PITGUN_RACING_ATTEMPT_MODEL_VERSION`
  (`0.14.0` by default);
- the immutable dynamic-attempt release from
  `PITGUN_RACING_ATTEMPT_CATALOG_RELEASE_DIR` (`v1.8.0` in the image);
- the accepted tuning policy from `PITGUN_TUNING_POLICY_PATH`.

### Service-control runtime retention (opt-in)

`POST /v1/verifications/racing/services` uses the operator-configured primary
runtime and adapter. The image also contains `wasm-service-replay-compact.mjs`;
it is usable only with a separately admitted runtime exporting the replay ABI.
Copying the adapter into the image does not activate it. Keep the existing
`wasm-service-replay.mjs` for older runtimes.

To retain earlier service-control attempts during a runtime upgrade, set
`PITGUN_RETAINED_SERVICE_REPLAYS_FILE` to an absolute operator-owned JSON file:

```json
{
  "schema": "pitgun.retained-service-replays/v1",
  "replays": [{
    "catalog_release_dir": "/opt/pitgun/catalogs/racing/v1.8.1",
    "node": "/usr/local/bin/node",
    "script": "/opt/pitgun/replay/wasm-service-replay.mjs",
    "wasm": "/retained/OLD_DIGEST/engine.wasm",
    "bridge": "/retained/OLD_DIGEST/bridge.mjs",
    "runtime_digest": "sha256:REPLACE_WITH_64_HEX_DIGITS",
    "bridge_digest": "sha256:REPLACE_WITH_64_HEX_DIGITS",
    "timeout_seconds": 120
  }]
}
```

This is deployment configuration, not a public run schema. The file is bounded
to 64 KiB and eight retained entries. Unknown fields/versions, incompatible packs,
bad paths/pins and duplicate catalog/runtime pairs fail startup. Each adapter's
Node/script/runtime/bridge identity is bound into its verdict's verifier digest.
Every route shares the same replay semaphore and existing signature/history
checks. Requests select only among preloaded exact catalog/runtime pairs; unknown
pairs reach the strict primary rejection path, with no fetch or executable load
from request paths. Retained entries never grant Authority permission to issue
new attempts for them.

Stage the complete retained artifacts/config **before** Authority issues the new
runtime. Keep existing immutable bytes for already signed attempts; do not retag
or re-sign them. Rollback must retain both generations until their admitted proof
retention requirements are met. Retaining an entry does not make expired evidence
valid or add durable queuing. With no manifest configured, behavior is unchanged.

The local qualification tool is
`node scripts/qualify-signed-service-replay.mjs NEW_WASM NEW_BRIDGE OLD_WASM OLD_BRIDGE NEW_PRIVATE_OUTPUT_DIR`.
Build the Authority/Verifier release binaries and the
`racing_service_control_probe` release example first. The recipe uses ephemeral
loopback services and a disposable key, executes actual WASM, exercises old/new
routes and hostile histories, and writes sensitive fixtures only to the new
private output directory. It calls no LLM and deploys nothing.

An optional final `metadata` argument qualifies the browser's metadata-only
presentation completion on the candidate; legacy retained artifacts still use
their full completion. This is distinct from the Verifier replay-only API.
See the [browser transport audit](../../docs/qa/browser-completion-2026-11-18/README.md)
for precision, recovery and release/admission limits.

`/readyz` fails closed when signing-key verification material or retained
catalog bytes are unavailable.

The published container retains the immutable Racing `v1.0.0`, `v1.2.0`,
`v1.3.0`, non-production `v1.5.0` and `v1.6.0`, and dynamic candidate `v1.8.0`
releases. Environments select exact release directories together with their
compatible model generations; the image never follows mutable catalog
discovery.

The HTTP endpoint is an internal boundary. It must not be routed directly to a
browser. Durable nonce consumption and idempotent verdict persistence belong to
the game/backend submission transaction. Keeping the engine separate also
allows the worker to move from the VPS to another machine, including a future
Mac mini, without changing the verdict contract.

Moving this entire service currently moves shared HMAC material as well; it is
a trusted-zone operation. The preferred future remote **replay-only executor**
must receive no signing material or database credentials. Authentication,
durable jobs and protected receipt-time forwarding are separate, not implemented
by runtime retention. See [ADR0003](../../docs/adr/0003-distributed-execution-and-independent-replay.md).
