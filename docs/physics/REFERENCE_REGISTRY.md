# Registre des références et fidélité historique

Source canonique : [REFERENCE_REGISTRY.json](REFERENCE_REGISTRY.json). Index généré, versionné dans Git.

Consolidation du 2026-12-02 : **43 sources**, 4 registres historiques préservés, 17 paramètres/cibles reliés à 38 valeurs de fichiers.

La date de consolidation ne signifie pas que tous les articles ont été relus. La profondeur et les dates de lecture connues sont indiquées par source. Une référence de structure, une mesure, un règlement, une hypothèse et une validation expérimentale ont des portées différentes.

## Règles de calibration

1. Choisir une période, une famille de moteur et des conditions représentatives avant de qualifier la fidélité historique d’une ère ; les ères du jeu ne sont pas des saisons réglementaires exactes.
2. Traiter rendement au vilebrequin, rendement complet du PU et récupération électrique comme des frontières distinctes. Documenter régime/charge et minimum de banc versus moyenne de course.
3. Conserver PCI (MJ/kg), masse volumique (kg/L à température donnée) et énergie volumique (MJ/L) séparés ; documenter les conversions. Séparer capacité du réservoir, charge initiale, masse consommée et débit.
4. Toute valeur doit indiquer source, unité, conditions, plage/incertitude disponible et statut : publiée, dérivée, hypothèse calibrée ou adaptation de gameplay.
5. Privilégier une plage historique cohérente à une valeur artificiellement précise. Ne pas modifier PCI/rendement uniquement pour forcer une masse cible ou un classement.
6. En cas d’écart à l’histoire, soit requalifier les paramètres, soit déclarer explicitement une adaptation de gameplay avec sa raison et son effet ; ne pas l’attribuer à la publication.
7. Distinguer calibration, vérification numérique, validation sur cas réservés et identification par mesures réelles ; une bibliographie ne ferme pas ces quatre gates.
8. Lors d’un changement physique, versionner les ressources et conserver les résultats négatifs et anciennes identités. Cette consolidation ne change aucun catalogue ni runtime.
9. Pour le blueprint, citer la source et la section réellement utilisées, la réduction de modèle, les hypothèses, les limites et la campagne qui les éprouve. Les dates de consultation restent celles des lectures réelles.

## Valeurs actuelles et niveau de preuve

Dans cette branche, III/IV sont ouvertes dans un banc local non classé ; V/VI restent en recherche. Cela ne vaut pas admission publique de ce candidat. Les paramètres ci-dessous sont contrôlés contre leurs fichiers, sans modifier les politiques physiques.

| Élément | Valeur | Statut de preuve | Sources |
|---|---|---|---|
| Ère 1 — rendement ICE / PCI | η ICE = 26 % ; PCI = 43 MJ/kg | Identification historique à compléter | [mercedes-thermal-efficiency](#mercedes-thermal-efficiency), [iea-gasoline-properties](#iea-gasoline-properties) |
| Ère 2 — rendement ICE / PCI | η ICE = 29 % ; PCI = 43.5 MJ/kg | Identification historique à compléter | [mercedes-thermal-efficiency](#mercedes-thermal-efficiency), [iea-gasoline-properties](#iea-gasoline-properties) |
| Ère 3 — rendement ICE / PCI | η ICE = 32 % ; PCI = 41.5 MJ/kg | Ordre de grandeur étayé | [honda-ra168e-bsfc-1989](#honda-ra168e-bsfc-1989), [honda-racing-fuel-1989](#honda-racing-fuel-1989) |
| Ère 4 — rendement ICE / PCI | η ICE = 34 % ; PCI = 42.8 MJ/kg | Identification historique à compléter | [mercedes-thermal-efficiency](#mercedes-thermal-efficiency), [iea-gasoline-properties](#iea-gasoline-properties) |
| Ère 5 — rendement ICE / PCI | η ICE = 42 % ; PCI = 41.5 MJ/kg | Identification historique à compléter | [mercedes-thermal-efficiency](#mercedes-thermal-efficiency), [iea-gasoline-properties](#iea-gasoline-properties) |
| Ère 6 — rendement ICE / PCI | η ICE = 46 % ; PCI = 39.5 MJ/kg | Identification historique à compléter | [mercedes-thermal-efficiency](#mercedes-thermal-efficiency), [iea-gasoline-properties](#iea-gasoline-properties) |
| Charge de départ commune — ère 1 | 100 kg | Qualification native, histoire à compléter | [honda-ra271-1964](#honda-ra271-1964), [mclaren-m7a-1968](#mclaren-m7a-1968), [iea-gasoline-properties](#iea-gasoline-properties) |
| Charge de départ commune — ère 2 | 105 kg | Qualification native, histoire à compléter | [honda-ra271-1964](#honda-ra271-1964), [mclaren-m7a-1968](#mclaren-m7a-1968), [iea-gasoline-properties](#iea-gasoline-properties) |
| Charge candidate — ère III | 180 kg | Candidat à couverture limitée | [fia-1986-fuel](#fia-1986-fuel), [honda-f1-history-2009](#honda-f1-history-2009), [honda-racing-fuel-1989](#honda-racing-fuel-1989) |
| Objectif des ères modernes | 100 kg | Objectif de conception | [fia-2014-race-fuel](#fia-2014-race-fuel), [renault-energy-2014](#renault-energy-2014), [f1-2019-fuel](#f1-2019-fuel) |
| Gomme hard étiquetée C3 : fenêtre actuelle | 95–125 °C | Attribution / génération à clarifier | [pirelli-2019-windows](#pirelli-2019-windows) |
| Charge candidate locale — ère IV | 170 kg | Candidat à couverture limitée | Aucune mesure historique identifiée |
| Stock utile du groupe hybride V | 4 MJ | Candidat à couverture limitée | Aucune mesure historique identifiée |
| Assistance électrique maximale du groupe V | 300 kW | Candidat à couverture limitée | Aucune mesure historique identifiée |
| Plafond chimique constant du groupe V | 3000 MJ/h | Ordre de grandeur étayé | [fia-2026-c-issue21-energy](#fia-2026-c-issue21-energy) |
| Charge commune V avant achat du groupe hybride | 170 kg | Candidat à couverture limitée | Aucune mesure historique identifiée |
| Charge commune V avec groupe hybride installé | 100 kg | Objectif de conception | Aucune mesure historique identifiée |

Le JSON stocke `eta_ice` comme fraction sans dimension ; le tableau l’exprime en %. Les PCI sont en MJ/kg. Aucun rapprochement de sources ne vaut identification historique ou admission du runtime.

- **engine-classic_v8_initial** — Révision du matériel réellement installé. Valeurs de développement ; le minimum RA168E appuie seulement l’ordre de grandeur III. Les repères PU modernes ne mesurent pas directement eta ICE. Fichiers : [experiments/era_fuel_efficiency_v1/candidate-v1.json](../../experiments/era_fuel_efficiency_v1/candidate-v1.json), [catalogs/racing/v1.10.5/simulation/qualified-career/profile-v1.json](../../catalogs/racing/v1.10.5/simulation/qualified-career/profile-v1.json).
- **engine-classic_v8_developed** — Révision du matériel réellement installé. Valeurs de développement ; le minimum RA168E appuie seulement l’ordre de grandeur III. Les repères PU modernes ne mesurent pas directement eta ICE. Fichiers : [experiments/era_fuel_efficiency_v1/candidate-v1.json](../../experiments/era_fuel_efficiency_v1/candidate-v1.json), [catalogs/racing/v1.10.5/simulation/qualified-career/profile-v1.json](../../catalogs/racing/v1.10.5/simulation/qualified-career/profile-v1.json).
- **engine-turbo_initial** — Révision du matériel réellement installé. Valeurs de développement ; le minimum RA168E appuie seulement l’ordre de grandeur III. Les repères PU modernes ne mesurent pas directement eta ICE. Fichiers : [experiments/era_fuel_efficiency_v1/candidate-v1.json](../../experiments/era_fuel_efficiency_v1/candidate-v1.json), [catalogs/racing/v1.10.5/simulation/qualified-career/profile-v1.json](../../catalogs/racing/v1.10.5/simulation/qualified-career/profile-v1.json).
- **engine-turbo_optimized** — Révision du matériel réellement installé. Valeurs de développement ; le minimum RA168E appuie seulement l’ordre de grandeur III. Les repères PU modernes ne mesurent pas directement eta ICE. Le banc IV 1.10.5 déclare ce programme carburant/conversion pour le V6T installé, sur la même mécanique de couple ; un V8 conservé garde sa propre révision. Ce n’est pas une mesure historique identifiée. Fichiers : [experiments/era_fuel_efficiency_v1/candidate-v1.json](../../experiments/era_fuel_efficiency_v1/candidate-v1.json), [catalogs/racing/v1.10.5/simulation/qualified-career/profile-v1.json](../../catalogs/racing/v1.10.5/simulation/qualified-career/profile-v1.json).
- **engine-direct_injection_advanced** — Révision du matériel réellement installé. Valeurs de développement ; le minimum RA168E appuie seulement l’ordre de grandeur III. Les repères PU modernes ne mesurent pas directement eta ICE. Fichiers : [experiments/era_fuel_efficiency_v1/candidate-v1.json](../../experiments/era_fuel_efficiency_v1/candidate-v1.json).
- **engine-hybrid_ice_candidate** — Révision du matériel réellement installé. Valeurs de développement ; le minimum RA168E appuie seulement l’ordre de grandeur III. Les repères PU modernes ne mesurent pas directement eta ICE. Fichiers : [experiments/era_fuel_efficiency_v1/candidate-v1.json](../../experiments/era_fuel_efficiency_v1/candidate-v1.json).
- **charge-era-1** — Qualification native des cas retenus ; référence historique de consommation/voiture correspondante encore à établir. Capacité ne vaut pas consommation. Fichiers : [docs/physics/EARLY_PLAYABLE_QUALIFICATION_2026-11-29.json](../../docs/physics/EARLY_PLAYABLE_QUALIFICATION_2026-11-29.json), [catalogs/racing/v1.10.5/simulation/qualified-career/profile-v1.json](../../catalogs/racing/v1.10.5/simulation/qualified-career/profile-v1.json).
- **charge-era-2** — Qualification native des cas retenus ; référence historique de consommation/voiture correspondante encore à établir. Capacité ne vaut pas consommation. Fichiers : [docs/physics/EARLY_PLAYABLE_QUALIFICATION_2026-11-29.json](../../docs/physics/EARLY_PLAYABLE_QUALIFICATION_2026-11-29.json), [catalogs/racing/v1.10.5/simulation/qualified-career/profile-v1.json](../../catalogs/racing/v1.10.5/simulation/qualified-career/profile-v1.json).
- **charge-era-3-candidate** — Pilote initial de deux cas turbo, puis charge commune du banc local 1.10.5 : 37 essais III, 35 cas distincts, réserve minimale 30,071 kg. Qualification locale bornée, pas couverture de toutes les préparations ni admission publique. La comparaison de capacité 220 L/1984 reste illustrative ; aucun véhicule/GP historique exact n’est identifié. Fichiers : [experiments/era3_energy_qualification_v2/results/decision-v2.json](../../experiments/era3_energy_qualification_v2/results/decision-v2.json), [catalogs/racing/v1.10.5/simulation/qualified-career/profile-v1.json](../../catalogs/racing/v1.10.5/simulation/qualified-career/profile-v1.json).
- **charge-modern-objective** — Charge initiale ; réserve de 5 kg implique au plus 95 kg consommés. La référence 2014 limite 100 kg consommés, frontière différente. Matériel moderne/hybridation à qualifier explicitement. Fichiers : [experiments/era_fuel_efficiency_v1/RESEARCH.md](../../experiments/era_fuel_efficiency_v1/RESEARCH.md).
- **hard-window-attribution** — La source Pirelli2019 donne C3=[105,135]. La fenêtre de Pitgun est une hypothèse ; ne pas la présenter comme copiée de2019 ni la corriger partout sans choisir une génération et requalifier. Fichiers : [experiments/thermal_balance_sensitivity_v1/rolling-heat-065.json](../../experiments/thermal_balance_sensitivity_v1/rolling-heat-065.json), [experiments/era3_thermal_transient_v2/selected-profile.json](../../experiments/era3_thermal_transient_v2/selected-profile.json).
- **charge-era-4-local-candidate** — Valeur conservatrice déclarée avant le calcul, pour tous les acteurs du banc IV 1.10.5. 43 essais / 41 cas distincts finissent avec au moins 33,072 kg de réserve. Aucune mesure historique identifiée dans ce registre ne justifie précisément 170 kg ; le bilan de simulation et le choix de gameplay ne deviennent pas une référence de consommation réelle. La cible moderne 100 kg reste séparée. Fichiers : [catalogs/racing/v1.10.5/simulation/qualified-career/profile-v1.json](../../catalogs/racing/v1.10.5/simulation/qualified-career/profile-v1.json), [experiments/era34_playable_v1/ACCEPTANCE.md](../../experiments/era34_playable_v1/ACCEPTANCE.md), [experiments/era34_playable_v1/results/review-v1.json](../../experiments/era34_playable_v1/results/review-v1.json).
- **era5-works-store** — Hypothèse de matériel retenue du candidat natif, non mesure de batterie industrielle. Stock utilisable, différent des flux DC réglementaires. Fichiers : [catalogs/racing/v1.10.6/simulation/qualified-career/profile-v1.json](../../catalogs/racing/v1.10.6/simulation/qualified-career/profile-v1.json), [experiments/era5_hybrid_v1/README.md](../../experiments/era5_hybrid_v1/README.md), [experiments/era5_hybrid_v1/ACCEPTANCE.md](../../experiments/era5_hybrid_v1/ACCEPTANCE.md), [experiments/era5_hybrid_v1/RESULTS_V1.md](../../experiments/era5_hybrid_v1/RESULTS_V1.md), [experiments/era5_hybrid_v1/results/review-v1.json](../../experiments/era5_hybrid_v1/results/review-v1.json), [experiments/era5_hybrid_v1/results/audit-v1.json](../../experiments/era5_hybrid_v1/results/audit-v1.json).
- **era5-works-shaft** — Plafond mécanique de recherche, non transposition du plafond FIA350 kW DC. Conserve/Balanced/Attack demandent0/60/100% du plafond, sans créer de charge. Fichiers : [catalogs/racing/v1.10.6/simulation/qualified-career/profile-v1.json](../../catalogs/racing/v1.10.6/simulation/qualified-career/profile-v1.json), [experiments/era5_hybrid_v1/README.md](../../experiments/era5_hybrid_v1/README.md), [experiments/era5_hybrid_v1/ACCEPTANCE.md](../../experiments/era5_hybrid_v1/ACCEPTANCE.md), [experiments/era5_hybrid_v1/RESULTS_V1.md](../../experiments/era5_hybrid_v1/RESULTS_V1.md), [experiments/era5_hybrid_v1/results/review-v1.json](../../experiments/era5_hybrid_v1/results/review-v1.json), [experiments/era5_hybrid_v1/results/audit-v1.json](../../experiments/era5_hybrid_v1/results/audit-v1.json).
- **era5-works-chemical** — Seul le plafond constant est transféré. Régimes, limites partielles, vitesses et règles événementielles non reproduits : aucune conformité FIA revendiquée. Fichiers : [catalogs/racing/v1.10.6/simulation/qualified-career/profile-v1.json](../../catalogs/racing/v1.10.6/simulation/qualified-career/profile-v1.json), [experiments/era5_hybrid_v1/README.md](../../experiments/era5_hybrid_v1/README.md), [experiments/era5_hybrid_v1/ACCEPTANCE.md](../../experiments/era5_hybrid_v1/ACCEPTANCE.md), [experiments/era5_hybrid_v1/RESULTS_V1.md](../../experiments/era5_hybrid_v1/RESULTS_V1.md), [experiments/era5_hybrid_v1/results/review-v1.json](../../experiments/era5_hybrid_v1/results/review-v1.json), [experiments/era5_hybrid_v1/results/audit-v1.json](../../experiments/era5_hybrid_v1/results/audit-v1.json).
- **era5-preworks-charge** — Choix conservateur préalable au calcul ; tous les concurrents reçoivent la même masse. Le contrôle170 kg reste séparé du contre-exemple100 kg épuisé au tour41 de Monza. Pas de mesure historique identifiée. Fichiers : [catalogs/racing/v1.10.6/simulation/qualified-career/profile-v1.json](../../catalogs/racing/v1.10.6/simulation/qualified-career/profile-v1.json), [experiments/era5_hybrid_v1/README.md](../../experiments/era5_hybrid_v1/README.md), [experiments/era5_hybrid_v1/ACCEPTANCE.md](../../experiments/era5_hybrid_v1/ACCEPTANCE.md), [experiments/era5_hybrid_v1/RESULTS_V1.md](../../experiments/era5_hybrid_v1/RESULTS_V1.md), [experiments/era5_hybrid_v1/results/review-v1.json](../../experiments/era5_hybrid_v1/results/review-v1.json), [experiments/era5_hybrid_v1/results/audit-v1.json](../../experiments/era5_hybrid_v1/results/audit-v1.json).
- **era5-works-charge** — Objectif de gameplay du propriétaire, non une consommation FIA mesurée. Exiger la réserve5 kg dans les cas qualifiés ; pas de redimensionnement après résultat. Fichiers : [catalogs/racing/v1.10.6/simulation/qualified-career/profile-v1.json](../../catalogs/racing/v1.10.6/simulation/qualified-career/profile-v1.json), [experiments/era5_hybrid_v1/README.md](../../experiments/era5_hybrid_v1/README.md), [experiments/era5_hybrid_v1/ACCEPTANCE.md](../../experiments/era5_hybrid_v1/ACCEPTANCE.md), [experiments/era5_hybrid_v1/RESULTS_V1.md](../../experiments/era5_hybrid_v1/RESULTS_V1.md), [experiments/era5_hybrid_v1/results/review-v1.json](../../experiments/era5_hybrid_v1/results/review-v1.json), [experiments/era5_hybrid_v1/results/audit-v1.json](../../experiments/era5_hybrid_v1/results/audit-v1.json).

## Points à compléter

- **early-history** — Identifier rendements et carburants de références précoces comparables :26/29% et43/43,5MJ/kg restent des hypothèses, pas des mesures des moteurs historiques nommés. [Suivi](https://github.com/loicbelec/pitgun/issues/445).
- **capacity-vs-use** — Compléter les capacités de réservoir par des consommations sur distances/conditions comparables avant de revendiquer une calibration historique des100/105kg. [Suivi](https://github.com/loicbelec/pitgun/issues/492).
- **hard-window-attribution** — Choisir la génération et la signification de la fenêtre hard/C3 ;95–125°C est différent du105–135°C publié par Pirelli en2019. Aucun remplacement automatique des politiques. [Suivi](https://github.com/loicbelec/pitgun/issues/472).
- **michelin-review** — Référence Michelin technique à retrouver/lire ; la nouvelle page VE fournit du contexte, pas les paramètres F1 des campagnes précédentes.
- **paper-depth** — Les lectures intégrales et dérivations encore non faites restent visibles ; ne pas réattribuer à NASCAR ou Sorniotti une équation seulement inspirée d’un résumé.

## Plan de réutilisation pour le blueprint

Le contenu public pourra être construit depuis ce registre dans `loicbelec/pitgun-blueprints`. Aucun changement du site ni déploiement n’est inclus ici.

- **Moteurs, carburants et histoire** — Période et véhicule de référence, frontière ICE/PU, PCI/densité et masse initiale/consommée.
- **Pneus et thermique** — États surface/carcasse, bilans, grip/usure, génération des gommes et paramètres mesurés ou calibrés.
- **Mécanique et aérodynamique** — Travail, pertes, unités, carte traînée/appui et domaine de validité.
- **Hybridation et mobilité** — Flux causaux, stock d’énergie, rendement des conversions et limites ; matériel disponible.
- **Méthode et framework** — Source → hypothèse → équation → ressource versionnée → campagne → verdict → runtime ; autre domaine industriel.

Chaque chapitre doit relier sa source à la réduction de modèle, aux équations propres de Pitgun, aux paramètres, aux campagnes et à leur verdict. Les coefficients calibrés ne deviennent pas des mesures publiées.

## Sources

### nascar-thermal-2024

**Tyre and brake thermal management in NASCAR** — D. J. N. Limebeer, R. A. Dollar, S. Sivaramakrishnan, N. Gordhan.

[Source](https://www.tandfonline.com/doi/full/10.1080/00423114.2024.2342534) · DOI `10.1080/00423114.2024.2342534`.

- Domaine / rôle : tire thermal, wear, brake thermal / `candidate`.
- Usage dans Pitgun : Compare contact dissipation/temperature/wear coupling and brake thermal states. Do not transfer NASCAR fitted parameters to Pitgun.
- Portée et limites : Circuit, vehicle, tire and instrumented test conditions differ; no independent Pitgun parameter identification yet.
- Lecture : publisher indexed abstract and equation excerpts; direct full-text request returned403; full derivation/data review remains required
- Dates de lecture annotées : 2026-11-21.
- Année de publication / volume : 2025.
- Rapports liés : [docs/physics/FOUNDATION_2026-11-21.md](../../docs/physics/FOUNDATION_2026-11-21.md), [docs/physics/REFERENCES_V1.json](../../docs/physics/REFERENCES_V1.json), [experiments/era3_thermal_transient_v1/AUDIT.md](../../experiments/era3_thermal_transient_v1/AUDIT.md).

### sorniotti-2009

**Tire Thermal Model for Enhanced Vehicle Dynamics Simulation** — Aldo Sorniotti.

[Source](https://saemobilus.sae.org/papers/tire-thermal-model-enhanced-vehicle-dynamics-simulation-2009-01-0441) · DOI `10.4271/2009-01-0441`.

- Domaine / rôle : tire thermal, grip / `candidate`.
- Usage dans Pitgun : Study how working conditions and temperature influence a brush-model force response.
- Portée et limites : Not evidence that one/two temperature states or a particular parameter set are adequate for this game.
- Lecture : publisher abstract and university bibliographic record; full equations not reviewed
- Dates de lecture annotées : 2026-11-21.
- Année de publication / volume : 2009.
- Rapports liés : [docs/physics/FOUNDATION_2026-11-21.md](../../docs/physics/FOUNDATION_2026-11-21.md), [docs/physics/REFERENCES_V1.json](../../docs/physics/REFERENCES_V1.json).

### fastsim-2015

**FASTSim: A Model to Estimate Vehicle Efficiency, Cost and Performance** — Aaron Brooker, Jeffrey Gonder, Lijuan Wang, Eric Wood, Sean Lopp, Laurie Ramroth.

[Source](https://research-hub.nlr.gov/en/publications/fastsim-a-model-to-estimate-vehicle-efficiency-cost-and-performan-2/) · DOI `10.4271/2015-01-0973`.

- Domaine / rôle : powertrain, regeneration, vehicle energy / `structure`.
- Usage dans Pitgun : Reference for reduced-order vehicle energy flows, efficiencies, component power limits and regenerative braking. | Motivates reduced component energy flows, explicit losses/limits and separation of component model from calibration. No FASTSim coefficients, efficiency curve or source code copied. Newtonian work-energy equations and discretization derived in Pitgun.
- Portée et limites : Drive-cycle efficiency evidence does not validate racing tire forces or lap-time predictions.
- Lecture : laboratory publication abstract and metadata; not a completed implementation comparison | Full PDF available; abstract and Powertrain Components/Vehicle/Fuel Converter/Motor/Battery sections on PDF pages1–3 read; not a complete source-code or validation-data replication.
- Dates de lecture annotées : 2026-11-21.
- Année de publication / volume : 2015.
- Rapports liés : [docs/physics/FOUNDATION_2026-11-21.md](../../docs/physics/FOUNDATION_2026-11-21.md), [docs/physics/REFERENCES_ENERGY_V1.json](../../docs/physics/REFERENCES_ENERGY_V1.json), [docs/physics/REFERENCES_V1.json](../../docs/physics/REFERENCES_V1.json).

### pybamm-2021

**Python Battery Mathematical Modelling (PyBaMM)** — Valentin Sulzer, Scott G. Marquis, Robert Timms, Martin Robinson, S. Jon Chapman.

[Source](https://pybamm.org/publications/) · DOI `10.5334/jors.309`.

- Domaine / rôle : battery reference model / `candidate`.
- Usage dans Pitgun : Candidate offline reference environment and guidance toward model-specific citations.
- Portée et limites : Software credibility is not battery parameter identification or validation of a Pitgun battery.
- Lecture : official publications page and citation metadata
- Dates de lecture annotées : 2026-11-21.
- Année de publication / volume : 2021.
- Rapports liés : [docs/physics/FOUNDATION_2026-11-21.md](../../docs/physics/FOUNDATION_2026-11-21.md), [docs/physics/REFERENCES_V1.json](../../docs/physics/REFERENCES_V1.json).

### pybamm-thevenin-25-12

**PyBaMM Thevenin model documentation** — Publication primaire / documentation officielle.

[Source](https://docs.pybamm.org/en/v25.12.0/source/api/models/equivalent_circuit/thevenin.html).

- Domaine / rôle : battery equivalent circuit, battery thermal / `candidate`.
- Usage dans Pitgun : Compare a bounded energy-store model with OCV/resistance/one-RC dynamics if voltage/temperature constraints prove relevant.
- Portée et limites : An equivalent circuit still needs chemistry/cell-specific data; runtime dependency not introduced.
- Lecture : model structure/options and thermal-coupling documentation reviewed
- Dates de lecture annotées : 2026-11-21.
- Version documentaire : 25.12.0.
- Rapports liés : [docs/physics/FOUNDATION_2026-11-21.md](../../docs/physics/FOUNDATION_2026-11-21.md), [docs/physics/REFERENCES_V1.json](../../docs/physics/REFERENCES_V1.json).

### nasa-induced-drag

**Induced Drag Coefficient** — Publication primaire / documentation officielle.

[Source](https://www1.grc.nasa.gov/beginners-guide-to-aeronautics/induced-drag-coefficient/).

- Domaine / rôle : aerodynamics / `candidate`.
- Usage dans Pitgun : Explain the qualitative appui/drag tradeoff and reference-area consistency.
- Portée et limites : Finite-wing theory is not a validated whole-racecar aerodynamic map, especially with ground effect.
- Lecture : equation and reference-area conventions reviewed
- Dates de lecture annotées : 2026-11-21.
- Rapports liés : [docs/physics/FOUNDATION_2026-11-21.md](../../docs/physics/FOUNDATION_2026-11-21.md), [docs/physics/REFERENCES_V1.json](../../docs/physics/REFERENCES_V1.json), [experiments/aero_tradeoff_audit_v1/README.md](../../experiments/aero_tradeoff_audit_v1/README.md).

### pypowsybl-docs

**pypowsybl documentation** — Publication primaire / documentation officielle.

[Source](https://powsybl.readthedocs.io/projects/pypowsybl/en/stable/).

- Domaine / rôle : future energy workload / `candidate`.
- Usage dans Pitgun : Assess a future adapter using an existing network solver to test generic simulation/controller lifecycle.
- Portée et limites : A moving stable URL must be replaced by a pinned release/data set for an experiment. No RTE endorsement, data access or partnership is inferred.
- Lecture : network/load-flow/security-analysis API overview reviewed; no integration executed
- Dates de lecture annotées : 2026-11-21.
- Rapports liés : [docs/physics/FOUNDATION_2026-11-21.md](../../docs/physics/FOUNDATION_2026-11-21.md), [docs/physics/REFERENCES_V1.json](../../docs/physics/REFERENCES_V1.json).

### illinois-me420-lumped

**ME420 Lecture7: Conduction — 1D Fins and Lumped Capacitance** — Nenad Miljkovic.

[Source](https://etrl.mechanical.illinois.edu/pdf/ME420/Lecture%207%20-%20Conduction%20-%201D%20Fins%20and%20Lumped%20Capacitance.pdf).

- Domaine / rôle : hybrid / `structure`.
- Usage dans Pitgun : C dT/dt = Q - H(T-Tamb), constant-input exact step independently derived; Q is the additional held heat source. Numerical expm1/adiabatic treatment implemented and tested locally.
- Portée et limites : The course states a uniform-temperature/small-Biot assumption. An aggregate engine temperature is a reduced proxy; no validation of Pitgun engine heat capacity, conductance, heat fraction or multi-node engine temperature is supplied.
- Lecture : Scanned primary course PDF; rendered PDF pages7–9 (handwritten60–62) visually reviewed. Pages7–8 contain aggregate thermal balance, exponential cooling, isothermal assumption and small Biot criterion.
- Dates de lecture annotées : 2026-11-21.
- Rapports liés : [docs/physics/REFERENCES_ENERGY_V1.json](../../docs/physics/REFERENCES_ENERGY_V1.json).

### choi-cooling-2020

**Comparative Study of Physics-Based Modeling and Neural Network Approach to Predict Cooling in Vehicle Integrated Thermal Management System** — Choi et al..

[Source](https://www.mdpi.com/1996-1073/13/20/5301).

- Domaine / rôle : thermal / `structure`.
- Usage dans Pitgun : Explicit chemical/shaft/waste energy accounting; own one-node aggregate coolant model and provisional radiator parameters.
- Portée et limites : Full circuits, measured transfer coefficients, vehicle-specific percentages, NN or parameter identification.
- Lecture : Publisher HTML sections2.1–2.1.1, equation1 chemical input/shaft/coolant/oil/exhaust and thermostat context.
- Date exacte à retrouver dans les rapports cités ; la consolidation ne vaut pas relecture.
- Année de publication / volume : 2020.
- Rapports liés : [docs/physics/REFERENCES_THERMAL_V2.json](../../docs/physics/REFERENCES_THERMAL_V2.json), [docs/physics/THERMAL_PHYSICS_V2.md](../../docs/physics/THERMAL_PHYSICS_V2.md).

### schabauer-tyre-2024

**A Semi-physical Multi-layer Tyre Temperature Model that Enables a Pragmatic Parameter Identification** — Schabauer, Scherndl, Lex.

[Source](https://link.springer.com/chapter/10.1007/978-3-031-66968-2_29).

- Domaine / rôle : thermal / `structure`.
- Usage dans Pitgun : Principle of separate fast surface and slow structure; explicit dissipative sources and signed air/road exchange. Own two-node reduction.
- Portée et limites : Full three-layer+sidewall model, force/slip characteristics or measured parameters. Pitgun k*N*u^2 closure and work-based wear are hypotheses, not equations attributed to this paper.
- Lecture : Publisher HTML sections1–2, equations1–7: capacities, interlayer conduction, rolling/hysteresis/sliding heat, road and air boundaries.
- Date exacte à retrouver dans les rapports cités ; la consolidation ne vaut pas relecture.
- Année de publication / volume : 2024.
- Rapports liés : [docs/physics/REFERENCES_THERMAL_V2.json](../../docs/physics/REFERENCES_THERMAL_V2.json), [docs/physics/THERMAL_PHYSICS_V2.md](../../docs/physics/THERMAL_PHYSICS_V2.md), [experiments/three_compound_thermal_v1/README.md](../../experiments/three_compound_thermal_v1/README.md).

### fia-2025-tr-issue3-energy

**2025 Formula 1 Technical Regulations, issue 3** — FIA.

[Source](https://www.fia.com/sites/default/files/documents/fia_2025_formula_1_technical_regulations_-_issue_03_-_2025-04-07.pdf).

- Domaine / rôle : hybrid / `structure`.
- Usage dans Pitgun : Mechanical power and stored-energy order-of-magnitude reference
- Portée et limites : Kinetic-only Pitgun model does not include the architecture's MGU-H; stored counters are not regulatory DC measurements
- Lecture : Power-unit energy-flow diagram, page 53
- Dates de lecture annotées : 2026-11-28.
- Repère : Power-unit energy-flow diagram, page 53.
- Année de publication / volume : 2025.
- Période ou objet historique : 2025 rules.
- Rapports liés : [docs/physics/REFERENCES_HYBRID_V1.json](../../docs/physics/REFERENCES_HYBRID_V1.json), [experiments/hybrid_energy_screen_v1/NOTES.md](../../experiments/hybrid_energy_screen_v1/NOTES.md), [experiments/mechanical_work_audit_v1/NEXT_EXPERIMENT.md](../../experiments/mechanical_work_audit_v1/NEXT_EXPERIMENT.md).

### fia-2026-c-issue21-energy

**2026 Formula 1 Regulations, Section C, issue 21** — FIA.

[Source](https://www.fia.com/system/files/documents/fia_2026_f1_regulations_-_section_c_technical_-_iss_21_-_2026-10-19.pdf).

- Domaine / rôle : hybrid / `structure`.
- Usage dans Pitgun : Chemical-flow ceiling, electrical power/storage and torque orders of magnitude
- Portée et limites : Only a constant chemical ceiling is transferred; RPM, partial-load, per-cylinder, speed and event-dependent limits are not implemented; ECU conversion convention is not measured efficiency
- Lecture : C5.2.3-C5.2.11, C5.2.21
- Dates de lecture annotées : 2026-11-28.
- Repère : C5.2.3-C5.2.11, C5.2.21.
- Année de publication / volume : 2026.
- Période ou objet historique : 2026 rules.
- Rapports liés : [docs/physics/REFERENCES_HYBRID_V1.json](../../docs/physics/REFERENCES_HYBRID_V1.json), [experiments/era_fuel_efficiency_v1/RESEARCH.md](../../experiments/era_fuel_efficiency_v1/RESEARCH.md), [experiments/hybrid_energy_screen_v1/NOTES.md](../../experiments/hybrid_energy_screen_v1/NOTES.md), [experiments/mechanical_work_audit_v1/NEXT_EXPERIMENT.md](../../experiments/mechanical_work_audit_v1/NEXT_EXPERIMENT.md), [experiments/modern_flow_limit_v1/NOTES.md](../../experiments/modern_flow_limit_v1/NOTES.md), [experiments/era5_hybrid_v1/README.md](../../experiments/era5_hybrid_v1/README.md).

### honda-ra168e-bsfc-1989

**Honda Formula One Turbo-charged V-6 1.5L Engine** — Otobe et al. — Honda R&D / SAE.

[Source](https://saemobilus.sae.org/papers/honda-formula-one-turbo-charged-v-6-15l-engine-890877) · DOI `10.4271/890877`.

- Domaine / rôle : engine, fuel, history / `parameter_anchor`.
- Usage dans Pitgun : Comparer la conversion rendement/PCI à la consommation spécifique minimale publiée.
- Portée et limites : Un minimum au banc ne représente pas toute la carte régime/charge ni une consommation moyenne en GP.
- Lecture : Résumé primaire SAE consulté ; pas de revendication de lecture intégrale du papier SAE.
- Dates de lecture annotées : 2026-11-30.
- Repère : Résumé, RA168E 1988.
- Année de publication / volume : 1989.
- Période ou objet historique : RA168E 1988.
- Donnée `ra168e-min-bsfc` : Consommation spécifique minimale publiée = **272 g/kWh**. Conditions : RA168E 1988 ; minimum au banc, hors attribution à un cycle complet de course.
- Rapports liés : [experiments/era_fuel_efficiency_v1/RESEARCH.md](../../experiments/era_fuel_efficiency_v1/RESEARCH.md).

### honda-racing-fuel-1989

**Développement du moteur Honda F1 V6 turbo 1,5 L** — Honda R&D Technical Review.

[Source](https://www.jstage.jst.go.jp/article/hondatechnicalreview/1/0/1_1989_1_1/_pdf/-char/en) · DOI `10.69239/hondatechnicalreview.1989_1_1`.

- Domaine / rôle : fuel, history / `parameter_anchor`.
- Usage dans Pitgun : Propriétés du carburant de course : densité et PCI ; distinguer masse et volume.
- Portée et limites : Carburant Honda/Elf spécifique ; ne pas étendre sa densité à toutes les saisons ou essences.
- Lecture : Table 3 dans les extraits primaires indexés consultée ; téléchargement intégral en échec de délai lors de la vérification.
- Dates de lecture annotées : 2026-11-30.
- Repère : Table 3 : carburant de course, masse volumique à 15 °C.
- Année de publication / volume : 1989.
- Période ou objet historique : Honda/Elf racing fuel, 1988 context.
- Donnée `honda-fuel-density` : Masse volumique du mélange de course décrit = **0.84 kg/L**. Conditions : Table 3 à 15 °C ; mélange spécifique Honda/Elf ; pas une densité de toutes les saisons.
- Donnée `honda-fuel-lhv` : Pouvoir calorifique inférieur du mélange décrit = **9816.7 kcal/kg**. Conditions : Table 3 ; conversion explicite éventuelle vers MJ/kg, pas une constante par saison.

### honda-ra168e-history

**RA168E — histoire du moteur 1988** — Honda.

[Source](https://global.honda/en/POWEREDbyHONDA/1988_ra168e/).

- Domaine / rôle : engine, fuel, history / `operating_context`.
- Usage dans Pitgun : Identifier le moteur et le contexte des carburants aromatiques.
- Portée et limites : Une page historique ne fournit pas une carte d’efficacité complète.
- Lecture : Annotations des rapports locaux ; profondeur de lecture conservée, sans nouvelle revue intégrale.
- Date exacte à retrouver dans les rapports cités ; la consolidation ne vaut pas relecture.
- Période ou objet historique : 1988.
- Rapports liés : [experiments/era_fuel_efficiency_v1/RESEARCH.md](../../experiments/era_fuel_efficiency_v1/RESEARCH.md).

### honda-combustion-efficiency

**Powertrain — Combustion Efficiency** — Honda.

[Source](https://global.honda/en/tech/motorsports/Formula-1/Powertrain_Combustion_Efficiency/).

- Domaine / rôle : engine, hybrid / `operating_context`.
- Usage dans Pitgun : Documenter les progrès de combustion et leur environnement technique.
- Portée et limites : Les comparaisons intégrant le MGU-K ne sont pas une mesure directe du seul rendement ICE.
- Lecture : Annotations des rapports locaux ; profondeur de lecture conservée, sans nouvelle revue intégrale.
- Date exacte à retrouver dans les rapports cités ; la consolidation ne vaut pas relecture.
- Rapports liés : [experiments/era_fuel_efficiency_v1/RESEARCH.md](../../experiments/era_fuel_efficiency_v1/RESEARCH.md).

### mercedes-thermal-efficiency

**The Trickle-Down Effect of F1 Technology** — Mercedes-AMG F1.

[Source](https://www.mercedesamgf1.com/news/the-trickle-down-effect-of-f1-technology).

- Domaine / rôle : engine, hybrid, history / `parameter_anchor`.
- Usage dans Pitgun : Ordres de grandeur publiés des V8 précédant 2014 et des PU modernes.
- Portée et limites : Le V8 évoqué ne constitue pas une mesure d’un moteur de 1960/1970 ; conserver les frontières ICE/PU.
- Lecture : Page officielle, paragraphe rendement, revérifié le 2026-11-30.
- Dates de lecture annotées : 2026-11-30.
- Repère : Paragraphe thermal efficiency.
- Donnée `mercedes-v8-efficiency` : Rendement des V8 de la génération évoquée = **30 percent_approx**. Conditions : Génération précédant les V6 turbo hybrides 2014 ; pas une mesure des V8 1960/1970 de Pitgun.
- Donnée `mercedes-pu-efficiency` : Rendement PU moderne annoncé = **50 percent_lower_bound_exclusive**. Conditions : Frontière PU de la communication constructeur ; ne pas assimiler automatiquement au rendement ICE seul.
- Rapports liés : [experiments/era_fuel_efficiency_v1/RESEARCH.md](../../experiments/era_fuel_efficiency_v1/RESEARCH.md).

### mercedes-sustainable-pu

**Mercedes-Benz Accelerates Sustainable Change in Motorsport** — Mercedes-AMG F1.

[Source](https://www.mercedesamgf1.com/news/mercedes-benz-accelerates-sustainable-change-in-motorsport).

- Domaine / rôle : engine, hybrid / `operating_context`.
- Usage dans Pitgun : Contexte du rendement de la chaîne hybride et de son évolution.
- Portée et limites : La communication constructeur ne valide pas les paramètres batterie ni un turbo non hybride de Pitgun.
- Lecture : Page officielle, paragraphe PU 2014 et rendement, revérifié le 2026-11-30.
- Dates de lecture annotées : 2026-11-30.
- Rapports liés : [experiments/advanced_fuel_100kg_v1/README.md](../../experiments/advanced_fuel_100kg_v1/README.md).

### iea-gasoline-properties

**Fuel properties — gasoline** — IEA Advanced Motor Fuels.

[Source](https://iea-amf.org/content/fuel_information/diesel_gasoline/fuel_properties).

- Domaine / rôle : fuel / `parameter_anchor`.
- Usage dans Pitgun : Distinguer PCI/PCS, densité massique et énergie volumique ; ordres de grandeur essence.
- Portée et limites : Les exemples et spécifications contemporaines ne caractérisent pas un mélange historique précis.
- Lecture : Tables essence 3/4 lues ; données déjà vérifiées dans la passe bibliographique du 2026-11-30.
- Date exacte à retrouver dans les rapports cités ; la consolidation ne vaut pas relecture.
- Repère : Gasoline : Tables 3 et 4.
- Donnée `gasoline-reference-density` : Enveloppe des spécifications essence présentées = **[720, 775] kg/m3**. Conditions : 15 °C, spécifications contemporaines sélectionnées ; pas une identification d’essence historique.
- Rapports liés : [experiments/era_fuel_efficiency_v1/RESEARCH.md](../../experiments/era_fuel_efficiency_v1/RESEARCH.md).

### honda-ra271-1964

**Honda RA271 — caractéristiques** — Honda.

[Source](https://global.honda/en/F1/machine/1964_HondaRA271/).

- Domaine / rôle : fuel, history / `history`.
- Usage dans Pitgun : Repère précoce de capacité de réservoir et de puissance.
- Portée et limites : Capacité de réservoir, ni charge obligatoire ni consommation réelle ; la voiture n’est pas le V8 de Pitgun.
- Lecture : Fiche constructeur, tableau châssis/moteur consulté.
- Date exacte à retrouver dans les rapports cités ; la consolidation ne vaut pas relecture.
- Période ou objet historique : 1964.
- Donnée `ra271-tank` : Capacité du réservoir = **130 L**. Conditions : RA271 1964 ; capacité, pas masse effectivement embarquée/consommée.
- Rapports liés : [experiments/era_fuel_efficiency_v1/RESEARCH.md](../../experiments/era_fuel_efficiency_v1/RESEARCH.md).

### mclaren-m7a-1968

**M7A — 1968 Formula 1 McLaren** — McLaren Racing.

[Source](https://www.mclaren.com/racing/heritage/formula-1/cars/1968-formula-1-mclaren-m7a/).

- Domaine / rôle : fuel, history / `history`.
- Usage dans Pitgun : Repère de capacité pour un véhicule à moteur DFV.
- Portée et limites : Le texte donne 40 gallons sans préciser la convention ; ne pas convertir silencieusement ni déduire une consommation.
- Lecture : Description constructeur consultée.
- Date exacte à retrouver dans les rapports cités ; la consolidation ne vaut pas relecture.
- Année de publication / volume : 2025.
- Période ou objet historique : 1968.
- Donnée `m7a-tanks` : Capacité décrite = **40 gallon_unspecified**. Conditions : McLaren M7A 1968 ; convention de gallon non explicitée sur la page.
- Rapports liés : [experiments/era_fuel_efficiency_v1/RESEARCH.md](../../experiments/era_fuel_efficiency_v1/RESEARCH.md).

### fia-1986-fuel

**Formula One Technical Regulations 1986** — FIA.

[Source](https://historicdb.fia.com/sites/default/files/regulations/1728483242/formula_one_techical_regulations_1986.pdf).

- Domaine / rôle : fuel, history / `history`.
- Usage dans Pitgun : Documenter le plafond volumique des réservoirs du turbo historique.
- Portée et limites : La règle est datée et exprimée en litres ; elle ne fixe pas la masse sans densité.
- Lecture : Article 6.1 consulté.
- Date exacte à retrouver dans les rapports cités ; la consolidation ne vaut pas relecture.
- Repère : Article 6.1.
- Année de publication / volume : 1986.
- Période ou objet historique : 1986.
- Donnée `fia-1986-tank-limit` : Capacité maximale réglementaire = **195 L**. Conditions : Règlement F1 1986, article 6.1 ; aucune masse implicite.

### honda-f1-history-2009

**Summary of Honda Formula One Engine in Third-Era Activities** — Kazuo Sakurahara — Honda R&D.

[Source](https://www.jstage.jst.go.jp/article/hondatechnicalreview/F1/SP/F1_2009_F1_SP_3/_pdf/-char/en).

- Domaine / rôle : engine, fuel, history / `history`.
- Usage dans Pitgun : Historique des capacités/règlements et évolutions de moteurs.
- Portée et limites : Les capacités 1984/1986 et le mélange de carburant 1988 sont des références distinctes.
- Lecture : Table 1 consultée ; pas de revendication de revue intégrale.
- Date exacte à retrouver dans les rapports cités ; la consolidation ne vaut pas relecture.
- Repère : Table 1, page imprimée 13.
- Année de publication / volume : 2009.
- Période ou objet historique : 1984-2009.
- Donnée `fia-1984-tank-limit` : Repère du tableau historique = **220 L**. Conditions : Règle 1984 citée dans Table 1 ; ne pas coupler au mélange Honda 1988 comme s’il s’agissait de la même voiture.

### fia-2014-race-fuel

**World Motor Sport Council — règlement 2014** — FIA.

[Source](https://www.fia.com/news/world-motor-sport-council-1).

- Domaine / rôle : fuel, hybrid, history / `history`.
- Usage dans Pitgun : Ancrer l’objectif moderne de 100 kg dans une référence datée de carburant consommé.
- Portée et limites : Consommation départ-arrivée, débit et masse embarquée sont trois quantités distinctes.
- Lecture : Communiqué primaire consulté.
- Date exacte à retrouver dans les rapports cités ; la consolidation ne vaut pas relecture.
- Année de publication / volume : 2013.
- Période ou objet historique : 2014.
- Donnée `fia-2014-race-use` : Maximum de carburant consommé en course = **100 kg**. Conditions : 2014, extinction des feux à l’arrivée ; ni charge de départ ni débit.
- Donnée `fia-2014-flow` : Débit maximal distinct = **100 kg/h**. Conditions : Limite de débit ; ne pas confondre avec la masse de course.
- Rapports liés : [experiments/era_fuel_efficiency_v1/RESEARCH.md](../../experiments/era_fuel_efficiency_v1/RESEARCH.md).

### renault-energy-2014

**Renault reveals race-intent 2014 power unit — Energy F1-2014** — Renault Sport F1.

[Source](https://nl.media.renaultgroup.com/wp-content/uploads/2013/06/F1_motor_presskit.pdf).

- Domaine / rôle : fuel, engine, hybrid / `operating_context`.
- Usage dans Pitgun : Lier le budget carburant à l’efficacité et aux flux électriques explicitement comptabilisés.
- Portée et limites : Dossier de présentation, pas identification du modèle Pitgun ; certaines conditions demandent de gérer le carburant.
- Lecture : Sections introduction et energy management consultées.
- Date exacte à retrouver dans les rapports cités ; la consolidation ne vaut pas relecture.
- Année de publication / volume : 2013.
- Période ou objet historique : 2014.
- Rapports liés : [experiments/era_fuel_efficiency_v1/RESEARCH.md](../../experiments/era_fuel_efficiency_v1/RESEARCH.md).

### f1-2019-fuel

**F1 Rules & Regulations: What’s new for 2019?** — Formula 1.

[Source](https://www.formula1.com/en/latest/article/f1-rules-and-regulations-what%C3%A2%E2%82%AC%E2%84%A2s-new-for-2019.2DIt7TEs9YqI8IY6mEcwsM).

- Domaine / rôle : fuel, history / `history`.
- Usage dans Pitgun : Dater l’évolution de l’allocation de course 105 vers 110 kg.
- Portée et limites : 100 kg n’est pas un plafond universel de toutes les générations modernes.
- Lecture : Section increased fuel allowance consultée.
- Date exacte à retrouver dans les rapports cités ; la consolidation ne vaut pas relecture.
- Année de publication / volume : 2019.
- Période ou objet historique : 2019.
- Donnée `f1-2019-race-use` : Allocation consommable de course = **110 kg**. Conditions : 2019, précédemment 105 kg ; référence datée, pas règle universelle moderne.
- Rapports liés : [experiments/era_fuel_efficiency_v1/RESEARCH.md](../../experiments/era_fuel_efficiency_v1/RESEARCH.md).

### mercedes-tyre-temperature

**INSIGHT: Temperature Talk** — Mercedes-AMG F1.

[Source](https://www.mercedesamgf1.com/news/insight-temperature-talk).

- Domaine / rôle : tire / `operating_context`.
- Usage dans Pitgun : Fenêtre thermique utile, froid/chaud, réglages et pilotage.
- Portée et limites : Ne détermine pas les capacités, conductances ou gaussiennes de Pitgun.
- Lecture : Explication constructeur consultée dans les rapports thermiques ; URL revue le 2026-11-30.
- Date exacte à retrouver dans les rapports cités ; la consolidation ne vaut pas relecture.
- Rapports liés : [experiments/era3_grip_ablation_v1/REFERENCES.md](../../experiments/era3_grip_ablation_v1/REFERENCES.md), [experiments/gear_threshold_v1/OWNER_FEEDBACK_2026-11-24.md](../../experiments/gear_threshold_v1/OWNER_FEEDBACK_2026-11-24.md), [experiments/three_compound_thermal_v1/README.md](../../experiments/three_compound_thermal_v1/README.md), [experiments/tyre_operating_policy_v1/README.md](../../experiments/tyre_operating_policy_v1/README.md).

### mercedes-surface-bulk

**What impact do temperatures have on an F1 tyre?** — Mercedes-AMG F1.

[Source](https://www.linkedin.com/posts/mercedes-amg-petronas-formula-one-team_what-impact-do-temperatures-have-on-an-f1-activity-7115015810992988160-kJk7).

- Domaine / rôle : tire / `operating_context`.
- Usage dans Pitgun : Séparer réponse rapide de surface et réchauffement plus lent du volume.
- Portée et limites : Une température localisée ne se confond pas avec le nœud agrégé de Pitgun.
- Lecture : Référence officielle issue du retour propriétaire du 2026-11-24 ; contenu non relu intégralement dans cette consolidation.
- Date exacte à retrouver dans les rapports cités ; la consolidation ne vaut pas relecture.
- Rapports liés : [experiments/gear_threshold_v1/OWNER_FEEDBACK_2026-11-24.md](../../experiments/gear_threshold_v1/OWNER_FEEDBACK_2026-11-24.md).

### pirelli-2019-windows

**What’s new with Pirelli’s 2019 Formula 1 tyres?** — Pirelli.

[Source](https://press.pirelli.com/whats-new-with-pirellis-2019-formula-1-tyres/).

- Domaine / rôle : tire, history / `parameter_anchor`.
- Usage dans Pitgun : Fenêtres publiées par gomme et génération.
- Portée et limites : Génération 2019 seulement ; couche thermique de mesure non précisée sur cette page ; pas une valeur universelle pour les pneus historiques.
- Lecture : Section Wider working ranges revérifiée le 2026-11-30.
- Dates de lecture annotées : 2026-11-30.
- Repère : Wider working ranges.
- Année de publication / volume : 2019.
- Période ou objet historique : 2019.
- Donnée `pirelli-2019-c3` : Fenêtre publiée C3 = **[105, 135] degC**. Conditions : Génération 2019 ; frontière de mesure/couche non précisée sur cette page.
- Donnée `pirelli-2019-c4` : Fenêtre publiée C4 = **[90, 120] degC**. Conditions : Génération 2019, pas toutes les constructions/ères.
- Donnée `pirelli-2019-c5` : Fenêtre publiée C5 = **[85, 115] degC**. Conditions : Génération 2019, pas une température de couverture.
- Rapports liés : [experiments/gear_threshold_v1/OWNER_FEEDBACK_2026-11-24.md](../../experiments/gear_threshold_v1/OWNER_FEEDBACK_2026-11-24.md).

### pirelli-2022-preheat

**2022 Pirelli Motorsport season presentation** — Pirelli.

[Source](https://press.pirelli.com/2022-pirelli-motorsport-season-presentation/).

- Domaine / rôle : tire, history / `operating_context`.
- Usage dans Pitgun : Repère de préchauffage 70 °C en F1.
- Portée et limites : Température de couverture et état homogène surface/carcasse au montage ne sont pas identiques.
- Lecture : Annotations des rapports locaux ; profondeur de lecture conservée, sans nouvelle revue intégrale.
- Date exacte à retrouver dans les rapports cités ; la consolidation ne vaut pas relecture.
- Année de publication / volume : 2022.
- Période ou objet historique : 2022.
- Rapports liés : [experiments/gear_threshold_v1/OWNER_FEEDBACK_2026-11-24.md](../../experiments/gear_threshold_v1/OWNER_FEEDBACK_2026-11-24.md), [experiments/tyre_operating_policy_v1/README.md](../../experiments/tyre_operating_policy_v1/README.md).

### fia-pirelli-monza-2026

**Italian GP 2026 — Pirelli preview** — FIA / Pirelli.

[Source](https://www.fia.com/system/files/decision-document/2026_italian_grand_prix_-_competition_notes_-_pirelli_preview.pdf).

- Domaine / rôle : tire / `operating_context`.
- Usage dans Pitgun : Prescriptions de chauffe : limite externe et durée.
- Portée et limites : Ne valide ni une carcasse à 70 °C ni une politique historique universelle.
- Lecture : Annotations des rapports locaux ; profondeur de lecture conservée, sans nouvelle revue intégrale.
- Date exacte à retrouver dans les rapports cités ; la consolidation ne vaut pas relecture.
- Repère : Document 3 du 2 septembre 2026, annexe page 2.
- Année de publication / volume : 2026.
- Période ou objet historique : Italian GP 2026.
- Rapports liés : [experiments/tyre_operating_policy_v1/README.md](../../experiments/tyre_operating_policy_v1/README.md).

### fia-pirelli-bahrain-2025

**Bahrain GP 2025 — Pirelli preview** — FIA / Pirelli.

[Source](https://www.fia.com/system/files/decision-document/2025_bahrain_grand_prix_-_event_notes_-_pirelli_preview.pdf).

- Domaine / rôle : tire / `operating_context`.
- Usage dans Pitgun : Distinguer mesure de surface et consigne du contrôleur de couverture.
- Portée et limites : Les couches et conditions de mesure ne sont pas interchangeables.
- Lecture : Annotations des rapports locaux ; profondeur de lecture conservée, sans nouvelle revue intégrale.
- Date exacte à retrouver dans les rapports cités ; la consolidation ne vaut pas relecture.
- Année de publication / volume : 2025.
- Période ou objet historique : Bahrain GP 2025.
- Rapports liés : [experiments/gear_threshold_v1/OWNER_FEEDBACK_2026-11-24.md](../../experiments/gear_threshold_v1/OWNER_FEEDBACK_2026-11-24.md), [experiments/three_compound_thermal_v1/README.md](../../experiments/three_compound_thermal_v1/README.md).

### pirelli-2025-compounds

**The 2025 Formula 1 season in numbers** — Pirelli.

[Source](https://press.pirelli.com/the-2025-formula-1-season-in-numbers/).

- Domaine / rôle : tire / `operating_context`.
- Usage dans Pitgun : Justification du choix réduit C3/C4/C5 à partir de leur usage.
- Portée et limites : La fréquence d’usage ne donne aucun coefficient de grip ou de chaleur.
- Lecture : Annotations des rapports locaux ; profondeur de lecture conservée, sans nouvelle revue intégrale.
- Date exacte à retrouver dans les rapports cités ; la consolidation ne vaut pas relecture.
- Année de publication / volume : 2025.
- Période ou objet historique : 2025.
- Rapports liés : [experiments/three_compound_thermal_v1/README.md](../../experiments/three_compound_thermal_v1/README.md).

### pirelli-mexico-test-2025

**Final day of Pirelli testing: Bottas and Vesti on track** — Pirelli.

[Source](https://press.pirelli.com/final-day-of-pirelli-testing-bottas-and-vesti-on-track-0/).

- Domaine / rôle : tire / `operating_context`.
- Usage dans Pitgun : Contexte de réchauffement et conditions du test de développement 2026.
- Portée et limites : Ne démontre pas un tour de chauffe universel pour chaque voiture/gomme/circuit.
- Lecture : Annotations des rapports locaux ; profondeur de lecture conservée, sans nouvelle revue intégrale.
- Date exacte à retrouver dans les rapports cités ; la consolidation ne vaut pas relecture.
- Année de publication / volume : 2025.
- Période ou objet historique : 2025 test for 2026 tires.
- Rapports liés : [experiments/era3_grip_ablation_v1/REFERENCES.md](../../experiments/era3_grip_ablation_v1/REFERENCES.md).

### fia-tyre-tender-2025-2027

**Invitation to tender: F1 tyres 2025–2027** — FIA.

[Source](https://legal.fia.com/web/appeloffre.nsf/0F43EC70A0FACADFC1258991006043A9/%24FILE/ITT%20F1%20TYRES%202025-2027%20%28including%20F2%20and%20F3%29_UPDATE%2014.04.2023.pdf?openelement=).

- Domaine / rôle : tire / `operating_context`.
- Usage dans Pitgun : Distinguer durée de performance, usure, durabilité et objectif de fenêtre de grip.
- Portée et limites : Cahier de conception daté, pas une mesure d’un pneu fabriqué ni des coefficients de Pitgun.
- Lecture : Annotations des rapports locaux ; profondeur de lecture conservée, sans nouvelle revue intégrale.
- Date exacte à retrouver dans les rapports cités ; la consolidation ne vaut pas relecture.
- Repère : Annexe F1 A2/A4.
- Année de publication / volume : 2023.
- Rapports liés : [experiments/pit_strategy_audit_v1/RESULTS_V1.md](../../experiments/pit_strategy_audit_v1/RESULTS_V1.md), [experiments/tire_performance_v1/README.md](../../experiments/tire_performance_v1/README.md).

### west-limebeer-tyre-management

**Optimal Tyre Management for a High-Performance Race Car — manuscrit** — West et Limebeer.

[Source](https://repository.up.ac.za/server/api/core/bitstreams/a08bc69d-ba39-4611-b73d-905d3f494118/content).

- Domaine / rôle : tire, strategy / `structure`.
- Usage dans Pitgun : Séparer états thermiques, usure et adhérence non linéaire.
- Portée et limites : Pas de transfert direct des paramètres ; la date du manuscrit ne vaut pas date de publication finale.
- Lecture : Annotations des rapports locaux ; profondeur de lecture conservée, sans nouvelle revue intégrale.
- Date exacte à retrouver dans les rapports cités ; la consolidation ne vaut pas relecture.
- Année de publication / volume : 2022.
- Rapports liés : [experiments/pit_strategy_audit_v1/RESULTS_V1.md](../../experiments/pit_strategy_audit_v1/RESULTS_V1.md), [experiments/tire_performance_v1/README.md](../../experiments/tire_performance_v1/README.md).

### pirelli-qatar-2024

**What the teams said — race day in Qatar 2024** — Formula 1 / déclarations Pirelli.

[Source](https://www.formula1.com/en/latest/article/what-the-teams-said-race-day-in-qatar-2024.51c2RZOH7QrgX8NhNsAYSI).

- Domaine / rôle : tire / `operating_context`.
- Usage dans Pitgun : Exemple de différence entre usure matérielle et perte de performance.
- Portée et limites : Une observation d’événement ne constitue pas une loi universelle de dégradation.
- Lecture : Annotations des rapports locaux ; profondeur de lecture conservée, sans nouvelle revue intégrale.
- Date exacte à retrouver dans les rapports cités ; la consolidation ne vaut pas relecture.
- Année de publication / volume : 2024.
- Période ou objet historique : Qatar GP 2024.
- Rapports liés : [experiments/pit_strategy_audit_v1/RESULTS_V1.md](../../experiments/pit_strategy_audit_v1/RESULTS_V1.md).

### farroni-trt-evo

**TRT EVO: Advances in real-time thermodynamic tire modeling for vehicle dynamics simulations** — Farroni et al..

[Source](https://journals.sagepub.com/doi/10.1177/0954407018808992) · DOI `10.1177/0954407018808992`.

- Domaine / rôle : tire / `structure`.
- Usage dans Pitgun : États thermiques distincts, propriétés du pneu et identification.
- Portée et limites : Le modèle à deux nœuds de Pitgun n’est pas TRT EVO ; aucun coefficient n’est identifié par cette référence.
- Lecture : Annotations des rapports locaux ; profondeur de lecture conservée, sans nouvelle revue intégrale.
- Date exacte à retrouver dans les rapports cités ; la consolidation ne vaut pas relecture.
- Année de publication / volume : 2019.
- Rapports liés : [experiments/era3_thermal_transient_v1/AUDIT.md](../../experiments/era3_thermal_transient_v1/AUDIT.md), [experiments/thermal_operating_range_v1/NEXT_EXPERIMENT.md](../../experiments/thermal_operating_range_v1/NEXT_EXPERIMENT.md).

### cattani-road-heat-2023

**Tyre–Road Heat Transfer Coefficient Equation Proposal** — Paolo Cattani, Lucia Cattani, Anna Magrini.

[Source](https://www.mdpi.com/2076-3417/13/21/11996) · DOI `10.3390/app132111996`.

- Domaine / rôle : tire / `candidate`.
- Usage dans Pitgun : Comparer échanges de contact en fonction de vitesse et longueur d’empreinte.
- Portée et limites : Coefficient W/(m² K) distinct d’une conductance agrégée W/K ; hypothèse candidate, pas loi déjà installée.
- Lecture : Annotations des rapports locaux ; profondeur de lecture conservée, sans nouvelle revue intégrale.
- Dates de lecture annotées : 2026-11-30.
- Repère : Équations 1, 11–12.
- Année de publication / volume : 2023.
- Rapports liés : [experiments/thermal_operating_range_v1/NEXT_EXPERIMENT.md](../../experiments/thermal_operating_range_v1/NEXT_EXPERIMENT.md).

### hyttinen-rolling-2023

**A semi-physical thermodynamic transient rolling resistance model with nonlinear viscoelasticity** — Hyttinen, Österlöf, Jerrelind, Drugge.

[Source](https://link.springer.com/article/10.1007/s11043-023-09650-8) · DOI `10.1007/s11043-023-09650-8`.

- Domaine / rôle : tire, energy / `candidate`.
- Usage dans Pitgun : Étudier le couplage température et résistance au roulement.
- Portée et limites : Paramètres de pneus poids lourds non transférables à la F1 ; publication en ligne 2023, volume 2024.
- Lecture : Annotations des rapports locaux ; profondeur de lecture conservée, sans nouvelle revue intégrale.
- Date exacte à retrouver dans les rapports cités ; la consolidation ne vaut pas relecture.
- Année de publication / volume : 2024.
- Première publication en ligne : 2023.
- Rapports liés : [experiments/thermal_operating_range_v1/NEXT_EXPERIMENT.md](../../experiments/thermal_operating_range_v1/NEXT_EXPERIMENT.md).

### michelin-ev-rolling

**How tires impact your electric vehicle’s range** — Michelin.

[Source](https://www.michelin.ca/en/auto/learn/electric-mobility-guide/how-tires-impact-your-electric-vehicle-range).

- Domaine / rôle : tire, energy / `candidate`.
- Usage dans Pitgun : Contexte constructeur sur l’hystérésis, les pertes au roulement et l’énergie.
- Portée et limites : Pneus routiers/VE, pas données de pneus F1 ni coefficient repris dans Pitgun.
- Lecture : Nouvelle source primaire HTML consultée le 2026-11-30 ; non utilisée rétrospectivement dans les calibrations antérieures.
- Dates de lecture annotées : 2026-11-30.
- Année de publication / volume : 2025.
- Nouvelle piste enregistrée lors de cette consolidation ; aucune utilisation rétroactive attribuée aux anciennes campagnes.

### michelin-rolling-book-candidate

**Michelin — The Tyre / Rolling Resistance and Fuel Savings (édition à vérifier)** — Document attribué à Michelin, copie universitaire.

[Source](https://www.dimnp.unipi.it/guiggiani-m/Michelin_Tire_Rolling_Resistance.pdf).

- Domaine / rôle : tire, energy / `candidate`.
- Usage dans Pitgun : Piste technique à retrouver et lire avant adoption.
- Portée et limites : Pas de donnée ni équation attribuée à ce document avant lecture et identification de son édition.
- Lecture : Métadonnées indexées seulement ; accès au PDF en erreur 502 le 2026-11-30.
- Dates de lecture annotées : 2026-11-30.
- Nouvelle piste enregistrée lors de cette consolidation ; aucune utilisation rétroactive attribuée aux anciennes campagnes.

### nasa-drag-equation

**Drag Equation** — NASA Glenn.

[Source](https://www1.grc.nasa.gov/beginners-guide-to-aeronautics/drag-equation/).

- Domaine / rôle : aero / `structure`.
- Usage dans Pitgun : Conventions de force de traînée, surface et pression dynamique.
- Portée et limites : Ne fournit pas une carte aérodynamique de voiture de course avec effet de sol.
- Lecture : Annotations des rapports locaux ; profondeur de lecture conservée, sans nouvelle revue intégrale.
- Date exacte à retrouver dans les rapports cités ; la consolidation ne vaut pas relecture.
- Rapports liés : [experiments/aero_tradeoff_audit_v1/README.md](../../experiments/aero_tradeoff_audit_v1/README.md).

## Registres antérieurs et maintenance

Les quatre registres précédents restent inchangés. Le JSON canonique conserve leurs notices, identifiants et empreintes ; les lectures successives de FASTSim sont regroupées sous un identifiant avec alias.

- [docs/physics/REFERENCES_V1.json](../../docs/physics/REFERENCES_V1.json)
- [docs/physics/REFERENCES_ENERGY_V1.json](../../docs/physics/REFERENCES_ENERGY_V1.json)
- [docs/physics/REFERENCES_THERMAL_V2.json](../../docs/physics/REFERENCES_THERMAL_V2.json)
- [docs/physics/REFERENCES_HYBRID_V1.json](../../docs/physics/REFERENCES_HYBRID_V1.json)

Modifier le JSON canonique puis régénérer et vérifier hors ligne :

```sh
python3 scripts/physics-reference-registry.py --write
python3 scripts/physics-reference-registry.py --check
```

Le contrôle vérifie identifiants, citations internes, fichiers, notices historiques inchangées, unités/conditions des données et valeurs liées aux politiques. Il ne prétend pas avoir vérifié tous les liens externes ni validé les valeurs physiques. Aucun accès réseau, calcul de GP ou service n’est requis.
