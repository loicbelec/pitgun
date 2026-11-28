# Accepted mechanical work observation — frozen diagnostic

Four retained actual-100kg cases: Monza nominal43 and Montreal stress82, each
with the approved 42% and 46% ICE revision, normal cooling (11/20). Add one fresh
independent repeat of Montreal46. Five attempts, one native worker, no fitting.
These remain III V6T mechanical surrogates, not admitted V/VI or hybrid vehicles.

The sole new input flag exports the already-calculated longitudinal work ledger
for each accepted lap. It cannot alter physical input, solver equations or controls.
Removing only the flag and added ledger fields must reproduce all four entire
retained outputs exactly, including fuel exhaustion. Repeat must be exact.

Require finite ledgers; nonnegative dissipations; local maximum vehicle/driveline
residuals <=1e-5J; each lap and summed vehicle/driveline work closure <=1e-8 of
max(1J, shaft work). Mechanical shaft work must equal the retained thermal ledger
within that relative tolerance. Existing accepted-prefix fuel/heat/continuity and
pit reset checks remain active. Fuel shortfalls are retained outcomes, not a new
pass for the previous complete-GP-plus5kg-reserve gate. No new temperature gate.

Report accepted-prefix energy partitions and friction braking as an ideal upper
bound on energy that might be recoverable. No axle, power, SOC, storage or
efficiency model exists in this diagnostic; recovered energy is never applied.
No extrapolated whole-GP consumption, minimum initial mass or battery feasibility
is qualified. No new coefficients, admitted vehicle/fuel profile or game change.

Freeze source, executable and retained artifact hashes before calculation. Keep
the completed journal/cache and verify resume with zero native calls and unchanged
bytes/mtimes. Subsequent physical interventions require a new protocol namespace.
