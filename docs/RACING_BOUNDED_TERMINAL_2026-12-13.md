# Bounded canonical terminal presentation

13 December 2026. Framework #430, game #315. Stacked on streaming validation
(framework PR512); these are separate changes and separate memory comparisons.

## Boundary

This is an experimental Racing presentation ABI, not a generic observation
contract, new physics model, new telemetry sampling policy or replacement for
independent verification. The native `RaceOutput` is still authoritative. Final
global samples are delivered intact and are never replaced with live lap samples.

Two new exports opt in explicitly:

- `pull_experimental_controlled_racing_chunked_session_json(handle)` returns the
  existing live batches/decisions until the native result is complete, then a
  `pitgun.racing-control-terminal-manifest/v1`.
- `read_experimental_controlled_racing_terminal_chunk_json(handle, part)` returns
  `pitgun.racing-control-terminal-chunk/v1`, at most64 canonical frames from one
  original envelope. A bounded writer refuses more than2MiB of encoded JSON
  before retaining those excess bytes. The manifest uses the same writer.

The manifest contains handle, original terminal stream batch (result metadata
only), per-envelope `frame_counts`, `part_count`, `max_frames_per_part:64`, and
`terminal_sequence`. Each page binds handle, zero-based part, original envelope
index, frame offset and exact original frames. Pages preserve envelope/frame
ordering and optional fields. Reads accept the next part or a retry of the most
recent part; skipped/older/out-of-range parts are refused. No physics advances
during terminal reads.

Native frame envelopes move into the session's terminal owner; only bounded
result metadata is cloned for presentation. After every part has been read,
metadata completion restores the original envelopes by move, then computes the
same full canonical digest, journal and service evidence. Premature completion
is refused. The full-result completion API is refused for this transport to avoid
accidentally recreating the huge final response. Release/abort drops the handle,
terminal owner and envelopes together. Retrying a failed digest does not clear
an already-restored output.

The previous presentation API, full completion and compact Verifier replay API
remain available for their original handles. Mixing presentation/replay/chunked
transports is refused. No existing bridge, immutable artifact URL, catalog,
authorization contract or selected player runtime is replaced.

## Worker/main handoff

Capability selection requires a reviewed bridge **and all actual WASM exports**
(chunked pull, chunk read, metadata completion). A new JS wrapper cannot activate
this path for an older pinned binary. The production loader still imports only
its existing reviewed bridges. Private compiled QA can explicitly pin a new
bridge file and independently verifies both hashes.

The Worker holds one manifest/page at a time. The main side acknowledges the
manifest before the first read and each consumed page before the next read.
Existing transferred numeric columns are reused; the main side checks handle,
part, offset, envelope coverage and terminal sequence. No main-side acknowledgement
is sent after storage/validation failure or cancellation. The final ordinary
stream snapshot is emitted only after every page is acknowledged. It receives
the assembled compact source before observers, results or completion consume it.

Raw/custom columns retain a lossless compatibility escape: if a later page cannot
be packed, the result is fully reconstructed rather than attaching a compact
source that hides the raw remainder. This path has no compact-memory claim.
The small native completion metadata supplies the original canonical digest and
evidence; the main side never calculates replacement physics/proof.

## Checks and identities

Source `5616c20137dad88800c2dad0ef988d25eb5dc201`:

| Private artifact | SHA-256 |
| --- | --- |
| WASM | `e3f3899af60edeb443118ced77911deb52027804d992f94a1504a1b5386b7a32` |
| New bridge | `33db24c251e6b586db1da599cb578b3306ea51df4f60b13c8565083005e7109d` |
| Comparison baseline | `5f892ea13fcfc2a668c4f09fc0b3c47b40c369e92a033b759748d108e080436a` |

The native build uses installed Rust1.89 and wasm-bindgen0.2.106.11 native
controlled-stream tests pass, including exact reconstructed results/frames,
canonical digest, evidence and complete journal for Keep/Pit/fallback. The
writer overflow test verifies bytes are refused before exceeding the cap.
Strict simulator-library Clippy and format pass. The game has861 passing tests,
including actual buffer transfer, sparse envelope coverage, optional-export
gating, stopped acknowledgements, partial abort and malformed messages. Existing
generated-declaration lint/bundle warnings remain.

## Browser measurements and decision

[Four compiled browser runs](qa/bounded-terminal-2026-12-13/browser-pairs.json)
compare two alternating full-weekend pairs with baseline5f892ea1 on one Mac.
Same catalog1.10.7/model0.16.7/seed11960/5Hz/ten cars,37,278 canonical frames and
24 channels. Every RACE full canonical digest and native evidence matches;
the five session requests/results match.583 pages, at most64 frames each.

| Metric | Baseline A / B | Chunked A / B |
| --- | ---: | ---: |
| Largest native control JSON, characters | 97,451,496 /97,451,496 | 3,911,370 /3,911,370 |
| Terminal-presentation WASM capacity | 861 /861MiB | 669 /669MiB |
| Final-completion WASM capacity | 861 /861MiB | **954 /954MiB** |
| Sampled aggregate browser RACE RSS peak | 3,576 /3,399MiB | 3,300 /3,417MiB |

The remaining3.9M-character response is a live batch; only terminal responses
are bounded by this change. Final digest
`sha256:dce3f43e42d379853843d7554b30b44ac788f395c962018f5b38d1fd0ab2396b`
matches throughout. Explicit HQ GC returns main JS near10MiB and Workers stop.

**Keep experimental, do not activate by default.** RSS median falls3.7% but paired
changes disagree and ranges overlap; this does not establish robust overall peak
improvement. WASM capacity grows669→954MiB during completion versus861MiB for the
baseline. That stage still validates/canonicalizes/projects evidence; known JCS
member buffers remain, but this measurement cannot attribute all285MiB to one
call. Capacity and process RSS overlap and must not be summed. Browser action/
demand elapsed is94s baseline versus96s candidate; no CPU acceleration is claimed.

[Signed-service qualification](qa/bounded-terminal-2026-12-13/signed-service.json)
passes Keep/Pit/timeout through three fresh signatures and independent pinned
candidate compact replay. Partial terminal transfer is interrupted and rebuilt
with identical original signed input/proposals, no reauthorization/model call;
the resulting Keep proof verifies.58/59/58 pages, at most168,164 characters each,
with UTF-8 cap checks. Six recomputed hostile histories reject; changed copied
server bytes stay pending and restoration verifies the same ID. These5-lap cases
are separate from full-career browser recovery. Single-window permutation is not
claimed. A transient image-cache export failure passes on one unchanged retry.

[Final-source confirmation](qa/bounded-terminal-2026-12-13/confirmation.json)
repeats the complete compiled five-session cycle after the wrapper-capability
guard is completed: same full digest/native evidence/requests/results and583
pages. This separate functional pass is not added as a third memory pair.
[Cleanup](qa/bounded-terminal-2026-12-13/cleanup.json) removes1,499,353,088 allocated
bytes of generated targets/disposable server copies; available filesystem bytes
rise1,255,931,904. Source, private candidate, player data and persistent volumes
remain. Existing owner5313 and the five Docker services are available.

No hosted admission, whole-career recovery, Safari or long-soak acceptance follows.
Native final history and canonicalizer member buffers still remain resident;
isolate completion allocations before admission. This transport does not claim
constant-memory simulation or eliminate all JSON from live batches.
