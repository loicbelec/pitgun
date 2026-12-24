# pitgun-authority

See the [service inventory](../../docs/SERVICES.md) for deployment status and storage boundaries.

Experimental service control: `POST /v1/authorizations/racing/services`, with
`GET /v1/authorizations/racing/services/readyz`. This separate capability requires
an explicitly configured compatible catalog and pinned WASM digest; it is off
by default and does not reinterpret old driver-mode signatures. See
[signed service control](../../docs/RACING_SERVICE_AUTHORIZATION_V1.md).

`pitgun-authority` canonicalizes domain input and authorizes immutable
deterministic runs. A signature proves which bytes the authority accepted. It
does not prove that an untrusted client computed the submitted result
correctly; the verifier still replays or samples executions.

## Racing deterministic authorization

`POST /v1/authorizations/racing` accepts a Racing run input, a stable subject
and either:

- an exact immutable `catalog_release` already loaded by the authority; or
- an explicit `data_pack` for a catalog-free workload.

Mutable discovery URLs, `latest`, and Presentation Pack identity are never
accepted as deterministic identity.

```json
{
  "subject": "398105f6-2f4b-4874-9a1f-0f3aa1ee9d05",
  "seed": "42",
  "catalog_release": {
    "schema_version": "pitgun.catalog-release-identity/v1",
    "id": "pitgun.racing",
    "version": "1.0.0",
    "manifest_digest": "sha256:5f36612a3ce265750051ca913747c0c05bc08a534dc307bbc7b02b8cb2f6e156"
  },
  "input": {
    "track_id": "LASVEGAS",
    "laps": 50,
    "competitors": [],
    "vehicle_id": "f1_2026",
    "era": 6,
    "hz": 20
  }
}
```

The response contains:

- `canonical_input`, after Racing policy normalization;
- a strict `DeterministicRunContractV1`;
- its recomputable `run_id`;
- the exact model, Simulation Pack and policy identities;
- subject, audience, nonce, validity and signing-key ID;
- an HMAC-SHA256 signature over RFC 8785 canonical authorization bytes.

The catalog release is returned as resolution metadata, outside `run_id`. The
contract binds its Simulation Pack through `data_pack`.

## Racing dynamic-attempt authorization

`POST /v1/authorizations/racing/attempts` authorizes a concrete execution whose
final driver-instruction history is not yet known. It accepts the same catalog-
backed Racing input plus a client-generated UUIDv7 `execution_id`. Catalog-free
requests are not accepted because Authority must resolve the exact governed
instruction profile.

Authority derives the decision envelope itself. The browser cannot select or
widen its modes, boundary granularity, event ceiling, competitors, lap count,
or segment count. The response returns:

- the canonical initial Racing input;
- the exact catalog release;
- the content-addressed Racing decision envelope;
- a signed `RunAttemptAuthorizationV1` binding that envelope and execution ID.

Catalogs without a driver-instruction profile return `503`; Authority never
invents a fallback for historical releases. Existing immutable authorization
through `POST /v1/authorizations/racing` remains unchanged.

## Availability and delayed submission

An authority outage has deliberately asymmetric behavior:

1. a previously issued authorization remains independently verifiable;
2. a player may finish an already-authorized execution;
3. its result may be submitted until `expires_at_ms +
   late_submission_grace_ms`;
4. a new local run may remain playable, but cannot enter the verified
   leaderboard;
5. the authority never retroactively signs a run invented while it was
   unavailable.

The client may keep an unverified result locally and retry a normal submission,
but it must not label that result as verified.

## Replay protection

Every issuance receives a cryptographically random signed `nonce`. Signature
verification does not consume it. The verifier persistence boundary must
atomically record the nonce when accepting a result and reject any later reuse.

## Key rotation

The active authority key is selected by:

- exactly one of `PITGUN_SIGNING_SECRET` or `PITGUN_SIGNING_SECRET_FILE`:
  private HMAC material for local development or its mounted secret-file path
  for hosted environments;
- `PITGUN_SIGNING_KEY_ID`: stable public identifier included in signed bytes.

To rotate:

1. create a new random secret and a new key ID;
2. deploy them to the authority;
3. add the new pair to verifier configuration before issuing with it;
4. retain the previous verifier key until the last authorization it signed has
   passed expiry plus late-submission grace;
5. remove the old key only after that deadline.

The browser receives the key ID and signature, never HMAC material. `SigningKey`
also redacts its `Debug` representation. HMAC is appropriate while authority
and verifier share one trusted deployment boundary. A future independently
operated or publicly verifiable ecosystem should version a new asymmetric
signature algorithm rather than distributing the HMAC secret.

## Configuration

| Variable | Default | Meaning |
|---|---:|---|
| `PITGUN_SIGNING_SECRET` | optional | Active private HMAC material for local development |
| `PITGUN_SIGNING_SECRET_FILE` | optional | Mounted HMAC secret path for hosted environments |
| `PITGUN_SIGNING_KEY_ID` | `pitgun-authority-v1` | Active verification-key ID |
| `PITGUN_AUTHORITY_AUDIENCE` | `pitgun.verifier` | Only intended verifier |
| `PITGUN_SIM_CONTRACT_TTL_SECONDS` | `300` | New-execution authorization window |
| `PITGUN_LATE_SUBMISSION_GRACE_SECONDS` | `900` | Additional result-submission window |
| `PITGUN_ALLOW_CATALOG_FREE` | `false` | Permit explicitly identified non-catalog data packs |
| `PITGUN_TUNING_POLICY_PATH` | `policies/gametuning.v1.yaml` | Exact Racing policy bytes |
| `PITGUN_RACING_MODEL_VERSION` | `1.0.0` | Exact supported model generation (`1.0.0`, `2.0.0`, or non-production candidates `0.10.0`, `0.11.0`, and `0.14.0`) |
| `PITGUN_RACING_CATALOG_RELEASE_DIR` | unset | Optional immutable Racing release directory |
| `PITGUN_AUTHORITY_BIND` | `0.0.0.0:8080` | HTTP listener |

`/readyz` returns `503` when signing material is unavailable. `/healthz`
reports only process liveness.

Exactly one signing source must be configured. Setting both fails closed. A
hosted Compose stack should mount a read-only Docker secret and set
`PITGUN_SIGNING_SECRET_FILE=/run/secrets/pitgun_authority_signing_secret`.

## Legacy setup contract

`POST /v1/contracts/simulation` remains temporarily available for existing
consumers of `SimulationContractV1`. New integrations must use the deterministic
authorization endpoint.

## Container image

The dedicated image is published as:

```text
ghcr.io/loicbelec/pitgun-authority:<git-commit-sha>
```

It contains the authority binary plus the exact checked-in policy and immutable
Racing `v1.0.0`, `v1.2.0`, `v1.3.0`, and non-production `v1.5.0`, `v1.6.0`, `v1.7.0`, and `v1.8.0` catalog
releases. The image defaults to the V1 model/catalog pair; environments must
override both Racing variables together to select V2 or the V3 thermal
and timeline candidates.

```text
/opt/pitgun/policies/gametuning.v1.yaml
/opt/pitgun/catalogs/racing/v1.0.0
/opt/pitgun/catalogs/racing/v1.2.0
/opt/pitgun/catalogs/racing/v1.3.0
/opt/pitgun/catalogs/racing/v1.5.0
/opt/pitgun/catalogs/racing/v1.6.0
/opt/pitgun/catalogs/racing/v1.7.0
/opt/pitgun/catalogs/racing/v1.8.0
```

The corresponding path variables are configured as non-secret image defaults.
`PITGUN_SIGNING_SECRET`, key rotation and environment-specific routing remain
deployment concerns and are never baked into the image.

Pull requests build and smoke-test the container without publishing it. A merge
to `main` publishes only the immutable commit-SHA tag consumed by
`infra-vps`.


## Shared request state and memory regression

The router and handlers share an immutable `Arc<AppState>`. `AppState` deliberately
has no `Clone` implementation: its catalogue owns resource bytes, and cloning the
entire state per request can exhaust the production 256 MiB limit. Signing and
canonicalization still borrow the same unchanged state.

PR image CI runs `scripts/check-authority-memory.py` in a disposable Docker
container with 256 MiB, no swap, 0.5 CPU and an ephemeral localhost port. It checks
128 concurrent health/readiness probes, 66 signed static/dynamic authorizations,
canonical response stability, rejection of an incorrect catalogue, and cgroup OOM
counters. The signing secret is a public fixture; no live URL or real key is used.

```sh
python3 scripts/check-authority-memory.py --image pitgun-authority:fixed \
  --report /tmp/authority-memory.json
```

Add `--baseline-report FILE` to compare canonical authorizations to a previous
report. `--expect-oom` is only for an isolated reproduction of the old image, never
a release acceptance mode. Container cleanup runs even after an assertion failure.

The 30 September production image `16a10af37554f0a005a3f83745b7336abc07f4e2`
reproduced OOM/137 with eight concurrent probes. Locally, the fixed image peaked
at 48,435,200 bytes (46.2 MiB), with every request succeeding and no OOM events.
These measurements used Linux/AMD64 emulation on Apple Silicon and catalogue
1.8.0/model 0.14.0; native CI and staging acceptance remain required. Evidence:
[`docs/qa/authority-memory-2026-09-30`](../../docs/qa/authority-memory-2026-09-30/).

No memory-limit increase is needed for this measured workload. This regression
is bounded acceptance, not a claim of unlimited concurrent capacity.

## Coexisting browser generations (compact release, 21 November 2026)

The service admission HTTP body accepts optional `runtime_digest`. It selects
only a digest in the operator configuration: the primary
`PITGUN_RACING_SERVICE_WASM_DIGEST` or the comma-separated
`PITGUN_RACING_SERVICE_ADMITTED_WASM_DIGESTS` (at most eight additional distinct
digests). Unknown or malformed digests are rejected before signing. No URL, code,
bridge or filesystem path can be supplied. Configuration requires a primary and
refuses duplicates/malformed entries. Omitting the field keeps the primary,
preserving old browser requests; the dynamic-driver admission body is unchanged.

For the compact rollout, keep07f5bd5c as Authority's primary for old clients and
explicitly admit9af4de2f as additional. The new browser sends its saved weekend's
exact digest, so both an old FP-started weekend and a new weekend can reach RACE.
The selection is still bound into the existing signed decision envelope and
native evidence; no signature/profile/version is relabelled. Existing signed
permissions are never reissued during recovery.

Authority issuance allowlists and Verifier retained replay routes serve distinct
roles: adding a replay route alone does not authorize new issuance. Install the
compatible Verifier, both original byte pairs and retained manifest before adding
the new Authority admission. A save-compatible rollback can choose07 for new
weekends while continuing to read and finish existing9af weekends; both issuances
and both replay routes remain available until explicitly retired.
