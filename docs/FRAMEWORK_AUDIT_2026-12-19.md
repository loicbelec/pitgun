# Framework audit and first cross-domain run

19 December 2026 · local engineering review · [Editable diagrams, three pages](img/framework.drawio)

The question was whether an external decision can travel through the same
participant when the numerical engine and the meaning of the decision change.
The answer for a single decision is yes. A general hosted simulation service
still requires work on the host, policy, receipts and replay.

![Two embeddings of the same Connect participant](img/framework-architecture.svg)

## Scope and evidence

Baseline revisions before this change were framework `c553094`, game
`112edbf` and infrastructure `dc2e27e`. The review used the workspace Cargo
graph, implementation call sites, the game MCP jobs, relay and browser
checks, the deployed domain names and public health endpoints. It did not
execute a hosted race or review every internal backend or infrastructure secret.

Run `python3 scripts/check-domain-boundaries.py` from the repository root.
The CI check follows normal and build-time workspace dependencies transitively
from six shared libraries. It excludes development dependencies. It cannot
detect domain vocabulary hidden inside a crate or a remote service.

| Area | Evidence | Decision |
| --- | --- | --- |
| Core, runtime, contract, policy, signing | No production dependency path to a Racing crate. Racing examples and test vectors occur in otherwise shared modules. | Preserve execution identity, logical time, canonicalization and the existing linked workload boundary. |
| Historical simulator and solver | Both have direct Racing dependencies. The compatibility surfaces are documented in [framework boundaries](FRAMEWORK_BOUNDARIES.md). | Keep consumers and WASM bindings working until migration. Track retirement in [#405](https://github.com/loicbelec/pitgun/issues/405). |
| Client | The previous participant called the Racing projection directly. The provider hard-coded its prompt version and the reference policy lived in the CLI. | Move transport, grant checks, attempt control, polling, model calls and proposal verification to `pitgun-connect`. Its sole workspace dependency is `pitgun-contract`. The full CLI still embeds Racing commands. |
| Game | The MCP host projects Racing state. The gateway and signed weekend are scoped to a career. Local read-only practice/analysis tools use the development server. | Keep the Pit Wall and the game gateway specialized. A role grant and the data schema must evolve separately. |
| Authority | The service links Racing contract, policy and simulator and exposes dedicated Racing routes. | Keep authorization and input admission together for the current game. Require separate reviewed resource bindings for a new workload. |
| Verifier | Native replay and retained WASM replay are tied to Racing identities. | Extract only after qualifying a second workload with an explicit numerical comparison policy. |
| Catalog and schemas | The artifact identity contains an id, version and digest. The experimental observation already exists on [#511](https://github.com/loicbelec/pitgun/pull/511). | Reuse the Rust contract from `ded6366` byte for byte. No schema publication, new registry or change to catalog pointers. |
| Infrastructure | Separate staging HTTPS route, private gateway database and outward client connection. | Keep staging access closed. No new host, wildcard, inbound player port or model endpoint is required. |

## What is actually shared

The game CLI composes the Racing adapters in
[connect/racing.rs](../apps/pitgun-cli/src/connect/racing.rs). Legacy v1/v2
model requests keep their exact instruction, context and output schema
fingerprints. v3 stays disabled for native model inference. The deterministic
reference can only retain the existing plan. The
[Connect library](../crates/pitgun-connect/src/contract.rs) checks the request
digest, selects exactly one registered adapter and rejects unknown, ambiguous
and incompatible modes before taking a lease. It checks the original request
again on claim. The assigned identity determines model or reference mode.
The adapter decides what data can enter a prompt and how to bound the reply.
There is no dynamic code download or user-selected input schema.

For the [grid example](../experiments/grid_connect/README.md) the participant
binds the typed envelope to the execution and to the exact local payload schema
identity. The payload digest and release horizon are checked during decoding.
The host remains responsible for run binding, ordering, permission and effect.
The two executables share Rust code and MCP calls. They have separate allowlists
and hosts. Racing still sends its existing wire format.

![Signed Racing path](img/framework-execution.svg)

## What the experiments establish

- A local isolated browser career at Barcelona completed three practices and
  a 66-lap race with ten cars. The Rust client and Mistral 7B recorded a pit
  decision after lap 32. Reopening after participant restart preserved the
  execution and matching native receipts. No result was published.
- A separate PHP and TLS rehearsal used a disposable PostgreSQL database.
  It exercised code redemption, Rust discovery and disconnect using a fixture
  digest. It did not run model inference on staging.
- On IEEE 14, the storage reference participant responded through a minimal
  loopback MCP fixture. OpenLoadFlow converged for the baseline and changed
  injection. Independent processes produced the same journal results rounded
  to kW, replaying without a controller. The experiment uses synthetic battery
  values and illustrative dispatch rules. It has no hosted signature or
  Verifier verdict.

![Proposal and application](img/framework-control.svg)

## Local follow-up after the first staging qualification

The [assigned staging rehearsal](https://github.com/loicbelec/infra-vps/blob/b714582/pitgun/staging/API_STAGING.md#first-hosted-code-exchange--19-december-2026)
qualified strategy on the legacy game route. The later [local IEEE 14 check](../experiments/grid_connect/README.md#one-observation-two-permissions)
separates read-only assessment and proposed dispatch for one input.
It uses the Rust participant with deterministic callbacks. An input,
output, role, operation or permission mismatch fails before connecting.
The experiment leaves the public catalog and the staging grant unchanged.

## Follow-up audit and delivery gates

1. Carry the local scoped permission check into the Racing gateway and
   issuer. Start with post-session advice. Keep the existing strategy pilot
   isolated until Racing admission, expiry, cancellation and replay pass.
2. Route local post-session analysis, live advice and practice suggestions
   through those permissions. Retain priority for time-critical proposals.
   Expose observations, model, deadline, rejection, application and replay
   separately in the console. Repeat local role and recovery tests.
3. Qualify one assigned staging weekend before any wider rollout. Preserve
   existing backup and isolated restore gates. Production needs separate approval.
4. Extend [#416](https://github.com/loicbelec/pitgun/issues/416) with a
   series of observation windows, charge and discharge, timeout, duplicate
   and restart handling under a shared host. Test the same recorded commands
   across platforms before committing to a numeric tolerance. Compare
   [#417](https://github.com/loicbelec/pitgun/issues/417) against both domains.
5. Only then review a stable public contract, publication through existing
   schemas and catalog, and the product blueprint. The shared runtime still
   has no universal numerical solver interface.

## Paired participant follow-up

The opt-in local participant now reuses one MCP connection configuration
for advice and proposals. The scoped mission allowlist, delivery checks
and interruption logic live in pitgun-connect. Racing supplies the roles,
schemas, projection and response validation. The two IEEE 14 adapter tests
still pass, but the persistent pairing experiment used Racing only.
The hosted issuer still needs independent evidence and assignment checks
before it can delegate advisory roles. See [Connect](../apps/pitgun-cli/CONNECT.md).
