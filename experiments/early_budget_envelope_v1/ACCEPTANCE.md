# Low-load I/II budget-envelope audit V1

Freeze source, protocol, native binary and resources before new GP computation.
Run era I then II with one child, nice 15, 50 ms runnable / 200 ms stopped (20%
requested duty on one core). Record actual child CPU/wall time. This schedules
execution only; no simulation input uses wall time. No temperature claim: macOS
thermal telemetry is unavailable in this session.

## Cohort

- 170 era-I attempts: three qualified contexts × four budgets × 14 preparations,
  one historical full-output control and one independent full-output repeat.
- 394 era-II attempts: seven contexts × four budgets × 14 preparations, one
  historical full-output control and one independent full-output repeat.
- Total: **564 native attempts**, not 564 ten-car race simulations. Each attempt
  is one car over the actual complete GP distance; fields are paired by equal
  conditions and declared budget, as in the existing offline qualification.
- I full-GP budgets: 8, 12, 24, 27. II: 8, 24, 50, 53.
- Each group uses the nine unchanged runtime-table preparations and five player
  recipes: concentrated engine/chassis, balanced, balanced HMH two-stop,
  cooling-aware, and the Franz preparation with reference-driver traits.
- Structurally check the current table and player recipes at every integer cap,
  and resolve a native representative per circuit/cap plus all full-GP inputs.
  Resolving inputs is not simulating every integer cap or legal allocation.

Use the current conservative game envelope (co-owned-development upper bounds,
not affordability/progression proof). I uses classic initial V8, common 100 kg;
II uses developed V8 and common 105 kg. Effective floors remain the field's
[0,0,0,0] / [2,1,4,1]. Optional HQ ownership/floor combinations and entry-engine
carry remain distinct from this field-table study and were not newly exported.
Explicit `field_envelope_v1` is an offline adapter scope; historical `field`
bounds stay unchanged. Per-axis cap 20 and exact point totals remain enforced.

## Frozen interpretation

Keep approved fuel/radiator resources, legacy early tire profile, driver traits,
modes/noise streams, transmission, weather and pit-service costs unchanged.
Do not fit against opened audit results or patch a failed cohort into a pass.
All plans mix compounds and have at most two voluntary stops.

Retain full/partial outputs and check fuel/chemical/thermal/mechanical balances,
continuity, service, exact input/budget bindings, >=5 kg finish reserve, engine
<=150°C and <=135°C where cooling >=2. Report every failure and all rank/gap
results. Concentrated engine/chassis must not win every sampled group in either
era; no fixed driver order, uniform winning recipe or guaranteed player win is
required. Five player recipes are not an optimum search. A recipe returning
fewer stops can be a physical finding, not permission to lift the two-stop rule.

Whole retained controls and independent repeats must be exact. Prove a completed
cache-only resume without subprocesses and with unchanged row bytes/mtimes.
Report measured CPU cost separately from modeled race time. Stop/resume uses
atomic caches and a durable row journal. `STOP` in the private campaign folder
pauses between complete GP; unexpected native resolution/infrastructure errors
stop the process. Preserve all completed rows on interruption.

No current game, save, WASM, Authority/Verifier, catalog pointer or deployment
change. Pending shared tire source/exchange qualification is not closed by this
study. Recalibration, if needed, gets a separate frozen development/validation
namespace. Modern hybrid hardware remains outside this early-era cohort.
