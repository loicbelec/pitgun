# Streaming the canonical fields of a paged result

17 December 2026 · Framework #430 · Game #315 · Experimental PR #513

The previous paged transport grew from 668.94 to 953.94 MiB at metadata
completion. The generic JCS writer sorts object members. Its destination
already consumed SHA-256 incrementally, yet it buffered the full encoded
array when the array was a value inside an object.

## Implementation

Commit `09d5686` adds an opt-in helper for pure, repeatable, derived structs.
Validate the entire typed input first. Visit the short field list to collect
names, sort them by UTF-16 code units and visit just the selected value on
each pass. Keys and final values still use the existing JCS writer. The outer
struct and each struct inside its designated array are streamed. Array order
is preserved. No field list is copied from Racing into the generic framework.

The cost of visiting the field list is quadratic in the number of fields of
each envelope. Use the ordinary digest for dynamic keys, side effects,
flattened structs, or large field counts. The general digest API and the
unpaged path remain unchanged. Racing opts into the helper solely for paged
metadata completion with `player_batches` as the nested sequence. Individual
frame objects and other nested fields can still buffer. The simulator still
owns the complete telemetry while it computes evidence.

## Results

[Isolated native allocator](qa/struct-digest-2026-12-17/allocation.json).
The lazy object with 37,278 rows of 24 channels uses 122,819,630 bytes of
additional peak live allocation for the existing digest and 5,222 bytes for
the struct digest. At 1,024 rows the values are 3,843,117 and 5,221 bytes.
Identical SHA-256 at each size. Each case ran in a separate process. These
figures exclude input storage. No CPU speedup claim follows from this probe.

[Compiled browser pairs](qa/struct-digest-2026-12-17/browser-pairs.json).
Chrome 159 on the same Mac, fresh temporary profiles, alternating old paged
WASM `e3f3899a` and new paged WASM `2b8759fa`, same bridge `33db24c2`.
Two complete weekends per version with identical requests, results, native
evidence and full canonical digest. In both pairs presentation stays at
668.94 MiB and completion falls from 953.94 to 668.94 MiB. The 285 MiB
capacity increase disappears after changing only the paged digest path.
Capacity growth is allocator-dependent. It is not a measurement of the
exact number of resident bytes attributable to a particular member.

| Sampled Chrome process tree RSS peak in MiB | Original | Candidate |
| --- | ---: | ---: |
| Pair A | 2,680 | 2,735 |
| Pair B | 3,175 | 2,351 |

The two comparisons move in opposite directions. Keep the candidate private.
RSS overlaps linear capacity. Do not add them. Unit tests and other builds
were scheduled outside the measured RACE computations. Some practice sessions
overlapped unrelated tests. Use this experiment for completion attribution,
not wall-clock performance, Safari or a general browser budget.

[Independent signed replay](qa/struct-digest-2026-12-17/signed-service.json)
verified Keep, Pit and timeout using the private candidate on five-lap inputs.
The Keep case resumed after partial transfer. Six altered histories were
rejected and a changed server artifact stayed pending until restored.
Full Monza53 browser comparisons were separate from these signed cases.
No public pin, physics, telemetry sampling, Authority policy or schema change.

## Reproduce

Run the isolated diagnostic twice with `PITGUN_CANONICAL_PROBE_MODE` set to
`stream-digest` then `struct-digest` and `PITGUN_CANONICAL_PROBE_ROWS=37278`.

```sh
cargo test --locked --offline -p pitgun-contract determinism::validation_allocation::measure \
  -- --ignored --exact --nocapture --test-threads=1
```

Recorded on Rust 1.99 with dev opt-level 1, debug info and incremental builds
disabled. The private WASM used Rust 1.89, release, wasm-bindgen 0.2.106.
Use the [previous recipe](RACING_BOUNDED_TERMINAL_2026-12-13.md) with the new
manifest in the candidate position and the previous paged manifest as reference.
The game QA command is `node scripts/control/canonical-memory-comparison.mjs
PRIVATE_OUTPUT NEW_MANIFEST PREVIOUS_PAGED_MANIFEST`.
