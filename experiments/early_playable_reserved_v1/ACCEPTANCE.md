# Reserved I field validation — fixed thirty GP

This follows the already frozen 48-attempt player search. It cannot run a new
search or adjust the rival field, driver traits, physics or available budgets.
The optional eighteen-GP phase is implemented separately in `joint_followup.py`;
its pre-execution amendment is frozen in `JOINT_FOLLOWUP.md`. It keeps the nine
catalog preparations unchanged. This runner never performs that search itself.

`freeze_selection.py` reconstructs the development review from the retained archive before
accepting it. It refuses selection unless an eligible player win exists. Freeze
and commit its output before opening reserved seed **85479**. An existing
different selection is never overwritten. If the first search fails, stop here
and document a separate bounded follow-up; do not turn the reserve into tuning.
The runner also requires `--search-archive` and `--search-review`, reconstructs
this selection itself before starting any native process, and checks that the
development evidence has not changed during execution. If the optional phase is
used, provide both `--joint-archive` and `--joint-review`; reconstruct it too,
bind its initial-search hashes, and pin both extra evidence files. The original
48-review remains REFINE. At least one validated development phase must have P1.

Monza and Silverstone each use their best development preparation, selecting the
budget with the smallest gap to the best rival (lower budget breaks a tie).
Zandvoort at budget12 uses the recipe with the best average relative gain over
baseline in the four development groups. This third context is an extrapolation,
not an independently optimized preparation. Monza may instead use the optional
14-budget winner if its gap is smaller. Keep the fixed same-budget nine.

Exactly three fields of nine rivals plus the player are simulated. Require all
30 complete GP, the unchanged physical/continuity/accounting checks, common
100kg initial fuel, >=5kg reserve and the prior engine-temperature gates.
At least one field must place the player P1. A failure is recorded, not followed
by automatic expansion. The overall calibration ceiling remains96 (48+18+30).

Native input-resolution calls and integration regressions are counted separately
from full GP calibration. Execution reuses the existing hashed binary, immutable
resource pins, append-only journal, exclusive worker lock and nice15/~20% duty
limiter. Neither the public catalog nor runtime admission changes on a pass.
The candidate remains I/II-scoped; these reserved fields specifically test an
accessible I victory and do not claim to find every optimal player setup.
