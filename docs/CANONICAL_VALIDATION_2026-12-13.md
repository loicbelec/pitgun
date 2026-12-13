# Streaming typed canonical validation

13 December 2026. Framework #430 / game #315. Implementation source
`eb8e9aa31a96ea9aeda7633b136a184c19b58cb9`.

## Change and compatibility boundary

`canonical_json_bytes` and `canonical_json_digest` previously validated typed
inputs by constructing a complete `serde_value::Value` tree and traversing it.
The new private Serde serializer validates leaves during traversal. Sequences
retain their first refusal; maps retain their original sorted keys and child
refusal summaries, preserving sorted error priority and last duplicate-key wins.
A validation refusal is an `Ok` payload so a later custom serialization error
still takes precedence, exactly as in the original two-pass implementation.

This removes the full validation tree, not validation itself. Safe integers,
finite floats, NFC, map-key policy, enum wrappers, paths and Serde errors keep
their previous behavior. The original validator remains a test-only oracle.
Four additional tests cover unusual map keys/duplicates, late serialization
errors, enums/bytes and 400 nested combinations, checking exact canonical bytes,
digests and refusal strings. Existing vectors and second-pass failure tests stay
in force. No golden vector or public API changes.

The SHA-256 destination already streamed before this change. RFC8785 member
sorting/buffering remains; active maps also retain their keys. This is not a
constant-memory canonicalizer. The strict raw-JSON parsing path is unchanged.
No Racing concepts, observation-schema changes or energy-domain assumptions are
introduced into the generic contract layer.

## Isolated native allocation experiment

[Raw trials](qa/canonical-validation-2026-12-13/allocation-pairs.json) and
[summary](qa/canonical-validation-2026-12-13/allocation-summary.json).

The test-only allocator wraps `System`; the lazily generated synthetic input is
an **object containing an array** of typed rows with 24 scalar channels. Three
alternating repetitions per mode and size run in fresh isolated processes. The
input is never materialized. Additional live allocation is measured above the
fixture baseline; this is not RSS, WASM capacity or an actual GP workload.

| 37,278 synthetic rows | Previous validation | Streaming validation |
| --- | ---: | ---: |
| Validation peak additional live allocation | 1,399,911,320 B | 2,982 B |
| Full digest peak additional live allocation | 1,399,911,320 B | 122,819,630 B |
| Instrumented validation median | 1,685 ms | 1,400 ms |
| Instrumented full-digest median | 3,221 ms | 2,942 ms |

Both full-digest paths produce
`sha256:1bbe1504ce7af16a8ecb3a0b8ffdce2a10c974b8e588bca76ae40238e07f2200`.
At 1,024 rows, full-digest peak allocation falls from 38,430,690 B to 3,843,117 B,
also with identical digests. The remaining large object-member buffer is visible
in the full-digest result. A root-array-only experiment would hide that cost and
must not be substituted for this fixture. Instrumented timings are indicative;
some small preliminary trials overlapped Clippy. They establish no simulation,
browser or Verifier latency improvement.

Reproduce one mode, alone, with installed dependencies/toolchain:

```sh
PITGUN_CANONICAL_PROBE_MODE=stream-digest PITGUN_CANONICAL_PROBE_ROWS=37278 \
  cargo test --offline -p pitgun-contract determinism::validation_allocation::measure \
  -- --ignored --exact --nocapture --test-threads=1
```

Run `original-validation`, `stream-validation`, `original-digest`, `stream-digest`
in fresh processes to compare. Do not run the ignored diagnostic as part of a
concurrent normal test suite; allocation readings are process-wide. Recorded
native measurements used Rust 1.99, opt-level 1, debug info/incremental disabled.

## Private WASM qualification

Candidate built with installed Rust 1.89 for `wasm32-unknown-unknown`, locked
dependencies and the existing wasm-bindgen 0.2.106 fallback. Its bridge remains
byte-identical to the retained bridge. No public artifact is overwritten.

| Identity | Value |
| --- | --- |
| New candidate WASM | `sha256:5f892ea13fcfc2a668c4f09fc0b3c47b40c369e92a033b759748d108e080436a` |
| Retained WASM | `sha256:f22314c7e3f5dde8f8e126cbc76fea3b4f3083c27d8e9b7c0055eefe988e6535` |
| Common bridge | `sha256:2b7a283354bfa4abdc63b6a706166695f880e7ec31502d58b1a1ce8241c5793f` |

The candidate is deliberately a new immutable identity. Runtime admission,
catalog releases, owner bench and hosted environments remain unchanged. Browser
A/B and local signed-service results must accompany any integration decision;
native synthetic allocation alone does not waive those gates.

Two alternating actual compiled full-weekend browser pairs now pass with the
same five physical requests/results, native RACE output and telemetry summaries.
[Scalar browser evidence](qa/canonical-validation-2026-12-13/browser-pairs.json):
completion WASM capacity1,386.56→861.06MiB in both pairs (−37.9%); sampled
aggregate RACE Chrome RSS median−10.3%, largest renderer median−12.9%. The
terminal JSON remains97,451,496 characters and its WASM capacity is unchanged.
These RSS values are scoped to matched pairs on one Mac, not a general peak
budget or Safari acceptance. Browser frame counts/summary equality alone do not
establish equality of every frame value.

A separate [full canonical-result check](qa/canonical-validation-2026-12-13/native-wasm-parity.json)
runs the prepared retained Monza53 request in fresh Node/WASM processes. Both
actual artifacts produce the exact complete `RaceOutput` digest
`sha256:c8c9590a8c4e8c60d9846e0364da9741affb786a2f2004c4011186ad66476e2d`,
including canonical final telemetry. Ten cars,36,321 frames,Keep-plan decisions;
this seed73013 reference is distinct from the browser memory fixture. The first
unprepared-input diagnostic was refused; the retained recipe explicitly prepares
the input through the native API before execution. No tolerance/rebaseline.

[Signed-service qualification](qa/canonical-validation-2026-12-13/signed-service.json)
passes Keep/Pit/timeout through fresh local Authority signatures and an
independent candidate WASM replay. Pit laps3/2/3; three distinct final identities.
Six recomputed hostile histories are rejected (missing/extra, observation,
effect, tire, lateness); a changed disposable server artifact stays pending and
restoring it verifies the original ID. One decision cannot exercise nontrivial
history reordering; existing native ordering tests cover that separately. These
are5-lap fixtures, not signed full-career recovery or hosted admission.

## Checks

Contract unit/integration/doc tests pass on Rust 1.99 and installed Rust 1.89;
signing/runtime suites and nine controlled-stream tests pass. Strict contract
library Clippy and rustfmt pass. Tests-only Clippy passes with allowances for
four existing approximate-constant/digit-grouping warnings in unchanged codec
and frame fixtures. No unrelated fixtures or dependencies are changed.

Game qualification passes all856 tests, dedicated QA TypeScript and full lint/
build (only existing generated warnings/bundle-size warning). The editable
draw.io pipeline now has a second page for this candidate. Newly generated
Cargo/bindgen targets are removed after tests; [cleanup](qa/canonical-validation-2026-12-13/cleanup.json)
records1,526,640,640 allocated bytes removed and1,284,124,672 additional available
filesystem bytes. Candidate bytes and compact evidence remain; existing local
services/player bench, public runtimes and persistent volumes are preserved.

Next: bound canonical terminal delivery in the Racing adapter without changing
the canonical global samples or governed evidence. Safari peak/long-soak and
runtime admission remain distinct release gates.
