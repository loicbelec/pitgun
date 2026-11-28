# Era progression through explicit engine efficiency and fuel properties

Research date: **2026-11-28**. Proposal only; no native GP or runtime change.
The owner requests different engine efficiencies and fuels across progression,
with plausible external orders of magnitude. This refines the 100 kg target;
it does not qualify that charge or override the tire development in progress.

## Findings from primary sources

1. [Honda authors, SAE 890877, 1989](https://saemobilus.sae.org/papers/honda-formula-one-turbo-charged-v-6-15l-engine-890877):
   the publisher-indexed abstract reports a minimum **272 g/kWh** for the 1988
   RA168E. This is an optimum operating point, not a race-average consumption.
   Direct publisher opening encountered a JavaScript verification screen; the
   indexed publisher abstract was available, not the full paper. At a hypothetical
   41.5 MJ/kg blend this corresponds to about **31.9%** work-related efficiency.
2. [Honda RA168E history](https://global.honda/en/POWEREDbyHONDA/1988_ra168e/):
   an **84% toluene / 16% n-heptane** fuel helped resist knock. This supports an
   aromatic-rich turbo-fuel identity. It does not establish our surrogate's
   precise blend energy, mixture percentage basis or a universal turbo fuel.
3. [Mercedes, technology transfer](https://www.mercedesamgf1.com/news/the-trickle-down-effect-of-f1-technology):
   former V8 engines are described around **30%** thermal efficiency, while
   modern complete power units exceed **50%**. Keep ICE shaft efficiency and
   full-PU accounting boundaries distinct when borrowing these figures.
4. [Honda, combustion-efficiency development](https://global.honda/en/tech/motorsports/Formula-1/Powertrain_Combustion_Efficiency/):
   injector, compression, pre-chamber, fuel and thermal-environment changes are
   developed together; its output comparisons explicitly include the MGU-K.
   Neither that comparison nor complete-PU efficiency is a free battery credit
   for the current ICE-only simulation.
5. [IEA-AMF, gasoline properties](https://iea-amf.org/content/fuel_information/diesel_gasoline/fuel_properties):
   an illustrative gasoline lower heating value is **42.6 MJ/kg**, versus
   **45.4 MJ/kg gross**. Energy density, knock resistance and fuel sustainability
   are different properties. Higher octane does not itself specify more MJ/kg.
6. [FIA 2026 Technical Regulations, issue 21, 19 October 2026](https://www.fia.com/system/files/documents/fia_2026_f1_regulations_-_section_c_technical_-_iss_21_-_2026-10-19.pdf),
   **C16.2**, page C165: permitted petrol LHV **38–41 MJ/kg**; density at 15°C
   **720–785 kg/m³**. This is a useful modern fuel envelope, not a regulation
   Pitgun must implement. A sustainable formulation need not have higher MJ/kg.

These anchors qualify orders of magnitude, not all era-specific values below.
In particular the current 0.24 kg/kWh is already more efficient at fixed shaft
work than the quoted historical Honda minimum. Decreasing it to 0.16–0.17 for
every advanced car would be a major technology assumption, not historical repair.

## Proposed development values, not measured historical identification

The ranges and central values are **engineering hypotheses for Pitgun's
progression**, not published confidence intervals or six reconstructed historical
engines. The eras are not a one-to-one chronology of F1 engine regulations.

| Era | Proposed installed technology revision | ICE efficiency range; central | Fuel surrogate | LHV central | Derived BSFC central |
|---|---|---:|---|---:|---:|
| I | Initial classic V8 | 24–28%; **26%** | Conventional petrol | 43.0 MJ/kg | 322 g/kWh |
| II | Developed classic V8 | 27–31%; **29%** | Conventional racing petrol | 43.5 MJ/kg | 285 g/kWh |
| III | Initial turbo | 30–34%; **32%** | Aromatic-rich turbo blend | 41.5 MJ/kg | 271 g/kWh |
| IV | Optimized combustion/control | 32–36%; **34%** | Optimized racing petrol | 42.8 MJ/kg | 247 g/kWh |
| V | Advanced direct injection | 40–45%; **42%** | Oxygenated/E10-like blend | 41.5 MJ/kg | 207 g/kWh |
| VI | Future hybrid ICE component | 44–49%; **46%** | Advanced sustainable petrol | 39.5 MJ/kg | 198 g/kWh |

The III LHV is a research surrogate, not a copied Honda formulation; its resulting
271 g/kWh is deliberately close to the independent 272 g/kWh primary anchor.
The precision displayed is arithmetic, not fuel-property measurement accuracy.
The half-MJ difference between I and II is optional authoring, not evidence that
gasoline energy rose with calendar year. Fuel identity may change while LHV
stays similar. Do not invent six steadily increasing heating values for progression.

V/VI efficiencies require actual advanced combustion technology, not renaming an
older turbo. Their proposed ICE constants are not direct substitutions of the
published >50% full-PU statement. Recovery/deployment and battery losses must be
added as explicit energy paths when hybridization is implemented. VII remains
unspecified: speculative/lunar propulsion does not inherit a fake gasoline law.

## Resolution and equations

Store two distinct versioned resources in Racing content:

- Power-unit revision: ICE brake efficiency and separate idle/auxiliary policy;
  later a bounded RPM/load efficiency map.
- Compatible fuel: lower heating value, identity/composition metadata; density
  when converting mass to litres. Octane can constrain an authored engine/fuel
  compatibility choice, but has no claimed dynamic knock effect yet.

The era makes developments available. **Actually installed technology and fuel**
resolve physical properties. Entering a new era with the old engine must not
silently improve its efficiency. Existing `v6t` shared across III/IV needs an
explicit revision/development if it is to represent different efficiencies.
The generic framework remains unaware of eras and fuels.

One source of truth:

`BSFC_kg_per_kWh = 3,600,000 / (eta_ICE × LHV_J_per_kg)`

`burn_kg = BSFC × accepted_shaft_work_J / 3,600,000 + idle_flow × elapsed_s`

`chemical_J = burn_kg × LHV`; rejected heat follows chemical input minus shaft
work with explicit coolant/exhaust partition. Do not tune efficiency, LHV and
BSFC as three independent knobs or keep old heat after changing fuel input.
At fixed efficiency/shaft work, changing LHV changes fuel mass, not chemical work
requirement; that distinction is important for preserving the heat balance.
At fixed mass, a lower-LHV fuel supplies less chemical energy.

### Existing game mapping caveat

The pinned game 7e06578 resolves the player's power unit from acquired
developments: `e2_v8_engine` → v8_1970, `e3_turbocharger` → v6t. Rivals select
v6t_hybrid from V, while the component-composition player path still selects
v6t. Legacy whole-vehicle fallbacks have different unlock gates. Before runtime
admission, reconcile those mappings and explicitly identify what hybrid behavior
is actually active; an engine name is not proof of implemented energy recovery.
`e4_fuel_lab` is named **Mobile Oil Lab** and concerns lubricant chemistry; it
is not already an authored fuel-efficiency upgrade.

## Consequences for qualification

This progression gives a stronger physical basis than a constant BSFC for all
engines. It also makes **100 kg a modern-efficiency/energy-management target**,
not a guarantee for a historical turbo GP. Do not force III to a modern >50%
efficiency to fit the fuel budget. If the owner wants universal 100 kg, discuss
the resulting game abstraction explicitly rather than presenting it as history.

No existing catalog/default, saved career, opponent trait, fuel charge or thermal
equation changes here. After the bounded tire development, create an opt-in joint
candidate, test real initial mass and heat/derating/cooling sensitivity, then
qualify each era serially. Requalify IA preparations after these physical inputs
are frozen. Retain old profiles and replay/leaderboard identities.

`proposal-v1.json` is executable research data only: all six BSFC values have
been checked against the efficiency/LHV conversion. No native campaign launched.
