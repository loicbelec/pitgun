# Overnight early-era budget audit

A native offline qualification of the existing nine-rival table with approved
fuel/efficiency and early radiator hardware. The current game is unchanged.

- **564 single-car GP attempts:** era I 170, then era II 394, sequentially.
- 40 circuit/budget groups; nine fixed rivals and five player recipes per group.
- I full-GP budgets 8/12/24/27; II 8/24/50/53. Intermediate integer caps receive
  structural and native resolution checks, not blanket performance qualification.
- One core with 20% requested runnable duty and nice 15; record actual child CPU.
  No temperature inference from CPU alone. Computational time never enters the
  physical model; exact controls/repeats test this boundary.
- Atomic native cache plus the existing durable journal. All acceptance failures
  are retained; no parameter fitting during an opened cohort.

`run.py --binary FROZEN_BINARY --cache PRIVATE_CACHE --output PRIVATE_REVIEW`
starts/resumes the same source-pinned cohort. A `STOP` file inside PRIVATE_CACHE
pauses at the next GP boundary (or during resolution preflight). Remove it before
an intentional resume. `progress.json` distinguishes resolution from GP progress.
The screen may sleep; the separate operational launcher inhibits idle system
sleep during the task. Closing a laptop lid or shutting it down can interrupt it.

`finish.py` runs only after the complete 564-attempt audit. It reproduces the
review and cache-only resume with native execution forbidden, packages evidence,
records ranks/gaps and physical findings, and conditionally cleans the explicitly
reviewed build-cache paths. It refuses redirected/non-Cargo directories or active
build/executable references. Frozen executables, results, local service targets,
source and Docker volumes are preserved. Free space is measured before/after;
allocated-size estimates are not a promise of equal recovered filesystem space.
Optional publication updates the existing branch/PR/issues without merging or
deploying. Unrelated worktree edits prevent automatic publication.

See [ACCEPTANCE.md](ACCEPTANCE.md) for scope, stop/compound rules and thresholds.
A REFINE outcome is useful evidence and does not admit a runtime candidate.
