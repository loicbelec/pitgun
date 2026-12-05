# Advanced-engine 100 kg target — physical feasibility, not coefficient admission

The owner now requests investigating a 100 kg starting charge for advanced eras,
instead of accepting a larger common charge as the only solution. Keep equal
fuel/engine properties for player and nine IA. Leave I/II admitted properties
and historical evidence unchanged. Scope is engine-family constants first;
full RPM/load maps, economy UI and initial-mass controls remain deferred #498.

The appropriate candidate parameter is brake-specific fuel consumption (BSFC),
not a display-only fuel scale or silently reduced delivered power. At the current
43 MJ/kg lower heating value, the work-related equivalent efficiency is:

`eta = 3.6 / (BSFC_kg_per_kWh × LHV_MJ_per_kg)`

| BSFC | Efficiency, excluding the separate idle term |
|---|---:|
| 0.24 kg/kWh, current | 34.9% |
| 0.20 | 41.9% |
| 0.19 | 44.1% |
| 0.18 | 46.5% |
| 0.17 | 49.2% |
| 0.16 | 52.3% |

These are derived model values, not measured engine identification. Mercedes
reports about/above 50% for modern F1 power units, including hybrid-era context
([team source](https://www.mercedesamgf1.com/news/mercedes-benz-accelerates-sustainable-change-in-motorsport)).
That does not validate assigning the same value to Pitgun's non-hybrid turbo
or historical engine families. Do not insert not-yet-modeled battery recovery
into an ICE fuel coefficient and count it again when hybridization arrives.

## Evidence and limits

`estimate.py` reanalyses the retained III candidate trajectories at their original
140 kg and unchanged work, with no native GP. It reconstructs reference fuel
consumption, then estimates work-only BSFC ceilings for 100 kg minus 5 kg reserve.
All unique records and source hashes are retained in `estimate-v1.json`, including
the explicit incomplete Montreal stress prefix. This is development arithmetic,
not a fresh validation of the rejected thermal candidate.

For the Charles/max82 Montreal case, the first 68 accepted laps alone need BSFC
≤0.1618 kg/kWh to stay within 95 kg at that fixed work, equivalent to ≥51.7%
excluding idle. There are still two planned laps beyond that prefix. This is an
ambitious requirement, not proof that lowering one coefficient will qualify the
complete race. Reduced initial mass and changed heat/derating require native
paired tests; the fixed-trajectory estimate cannot replace them.

## Implementation order

1. Retain 100 kg as an advanced-era **target**, with physically justified bounded
   engine-family efficiency constants. Do not silently replace global 0.24 for
   every engine or modify completed campaigns.
2. Finish the bounded tire source/load and exchange development, then freeze
   the joint tire/fuel candidate before new validation and IA fitting.
3. Resolve candidate constants as explicit versioned physical inputs, preserving
   `chemical energy = fuel mass × LHV`, shaft work, coolant heat and exhaust/other
   losses. One common family property for player/IA, independent of identity,
   rank, seed, circuit results and initial strategy.
4. Native tests start at the actual 100 kg, first high-demand cases then per-era
   finite coverage, with completed GP, reserve, exact repeats and energy closure.
   Keep one process and serial era lots. Do not infer a regulatory requirement.
5. Audit cooling sensitivity and thermal derating again: increased fuel efficiency
   lowers waste heat at equal shaft work, which can erase a gameplay tradeoff if
   radiator/thermostat/cooling properties are not jointly checked. Do not add
   artificial heat solely to preserve a chosen rank or setup penalty.
6. If the target requires an implausible family efficiency, retain that failure
   and revisit physical work/drag assumptions or the future explicit hybrid
   model. Do not force 100 kg by compromising the energy balance. Qualification
   criteria and model/catalog/replay identity remain explicit.

No BSFC, charge, thermal library, game, provider or catalog change in this note.
