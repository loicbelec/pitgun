# Livraison locale I/II — périmètre fermé

Objectif : une combinaison jouable et identifiable, sans nouvelle équation ni
élargissement vers l'hybridation ou un profil pneumatique universel.

## Combinaison retenue pour qualification

| Propriété | I | II |
|---|---|---|
| Rendement | V8 initial 26 % | V8 développé 29 % ; ancien V8 conservé à 26 % |
| PCI | 43 MJ/kg | 43,5 MJ/kg pour le développé ; 43 MJ/kg pour l'ancien |
| Charge initiale commune | 100 kg | 105 kg |
| Radiateur | early_cooling_design_v1 | Matériel compatible réellement installé |
| Pneus | rolling-heat-065 | rolling-heat-065 |
| Plateau | Neuf personnalités existantes | Neuf personnalités existantes |
| Électricité | Absente | Absente |

Les bonus HQ sont comptés une fois. Les préparations adverses utilisent le budget
disponible, pas la dépense du joueur ni ses résultats. Le choix du rendement et du
radiateur dépend du matériel ; seul le forfait de carburant commun dépend de
l'ère de l'événement. Aucun moteur n'est offert lors d'un changement d'ère.

## Preuves et limites

- `early_budget_envelope_v1` : 564/564 GP terminés, quatre niveaux de budget par
  ère, dix contextes, comptes physiques et réserves conformes. Les autres budgets
  ont une résolution/structure contrôlée, pas une simulation de chaque réglage.
- Les sept GP d'entrée en II conservés dans `early_cooling_validation_v1`
  utilisent l'ancien V8 (`classic_v8_initial`) avec105kg : tous terminent, avec
  au moins43,645kg restants. Cela couvre ces sept configurations de référence,
  pas chaque allocation possible avec cet ancien moteur. Ces preuves existaient
  déjà ; aucun GP supplémentaire n'est lancé pour cette vérification d'archives.
- La recherche `early_playable_v1` est plafonnée à 48 GP. Si nécessaire, au plus
  18 essais complémentaires ; puis 30 essais de réserve.
  Les48 premiers sont terminés sans anomalie, mais sans victoire (Monza12 :
  P2 à5,409s). Leur verdict REFINE est conservé. Le complément18 est terminé :
  neuf IA inchangées et neuf réglages combinés du joueur à Monza14, budget HQ
  réellement accessible. Il reste REFINE : meilleur P2, à3,566s de Charles,
  devant Franz. Protocole : `early_playable_reserved_v1/JOINT_FOLLOWUP.md`.
  Le plafond de calibration est96. Une victoire de développement seule ne
  sélectionne pas le candidat pour le jeu.
- Les configurations HQ réelles et les comparaisons natif/WASM doivent compléter
  les champs synthétiques. La recherche sur les pneus communs aux ères reste
  distincte ; cette livraison emploie explicitement le profil précoce déjà testé.

## Raccordement en préparation

Catalogue candidat **1.10.4**, modèle **0.16.4**, profil **1.3.0**, contrôle local
**3.3.0**. Chaque identité dépend des ressources réelles. Les catalogues et
modèles antérieurs, leurs octets et le pointeur public `LATEST` sont préservés.
Les politiques physiques résident dans le catalogue Racing ; les propriétés
résolues et le carburant entrent dans l'empreinte physique habituelle.

Pour ce nouveau modèle, Authority normalise la préparation du joueur puis
reconstruit le plateau de confiance depuis le catalogue, avant empreinte et
signature. Cela préserve les valeurs exactes des rivaux : la quantification
générique d'un curseur peut sinon changer `0.35` en `0.35000000000000003` et
faire échouer le contrôle d'entrée déjà préparée. Le chemin des anciens modèles
et le noyau physique/WASM restent inchangés. Cette correction est couverte par
le test de signature et de conservation exacte du plateau, en qualification.

Le module résout les ressources à partir des composants acquis, avant le départ,
pour le joueur et les rivaux. L'interface lit uniquement la charge initiale
commune du catalogue ; elle ne recalcule ni rendement, ni consommation, ni
refroidissement. Aucun code Racing n'entre dans le framework générique.

`prepare-early-energy-bridge.py` transfère 40 champs archivés, soit 400 empreintes
et leurs temps de référence, sans nouveau calcul. `early_energy_bridge` les
compare au nouveau chemin. Les tests de composants couvrent les douze états de
carrière début/fin des trois doctrines. Les deux tests natifs ciblés passent et les 400 empreintes correspondent
exactement. Preuves : `experiments/early_playable_v1/runtime-bridge/`. Les nouveaux
points d'admission des services passent leurs quatre tests natifs ciblés (nouveau
et ancien modèle). La recette HTTP locale passe les trois scénarios de maintien,
arrêt avancé et expiration, avec six historiques altérés rejetés par rejeu WASM
indépendant. L'artefact serveur altéré donne `PENDING` puis, une fois restauré,
`VERIFIED` avec le même identifiant. La fixture courte comporte une seule fenêtre
et ne couvre donc pas une permutation de plusieurs décisions.

Le runtime WASM produit depuis `70c98d1` passe également les **400/400** empreintes
sur les mêmes 40 plateaux. Artefact :
`sha256:2cb1df7dba91b0a02d2ce1820c5d744e9f5658c5bdf6e3fc95b1934d01891812`.
Le jeu associé passe ses **791 tests**, le lint et le build. Le rapport compact
est conservé dans le dépôt du jeu sous
`docs/physics/early-energy-input-parity-v1.json`.

Deux GP complets natif/WASM concordent : Monza I/budget8 et Montréal II/budget24,
avec mêmes classements et0ms d'écart sur les vingt temps finaux. Le parcours
Chrome passe les trois pratiques et le GP I, puis le retour au HQ ; l'entrée II
passe également FP1. La reprise Chrome conserve le manifeste et le préfixe du
journal, termine le GP et retrouve position, boîte, puissance et freinage de la
course ininterrompue. Son préfixe contrôlé précède la première décision ; aucun
checkpoint complet du solveur n'est revendiqué. Rapport consolidé côté jeu :
`docs/physics/early-energy-local-qa-v1.json`.
La concordance des entrées et les tests logiciels ne prouvent pas
la compétitivité ni l'existence d'une victoire du joueur sur le seed réservé.
L'admission signée Authority/Verifier est séparée
et reste fermée dans les métadonnées initiales. L'aperçu propriétaire 5253 et ses
sauvegardes restent inchangés ; l'aperçu du candidat utilise le port **5270**,
avec stockage distinct, sans fournisseur de modèles ni publication.

Suivi : [ticket #499](https://github.com/loicbelec/pitgun/issues/499).

## Verdict de cette passe fermée

**Raccordement technique validé ; équilibrage encore à affiner.** Les 66 GP sont
terminés (3 474 tours), sans anomalie physique ; minimum 40,930 kg restants et
maximum 127,240 °C moteur dans cette recherche I. Les 400 comparaisons initiales
d'empreintes sont complétées par 90 comparaisons natives/WASM exactes sur les
nouveaux réglages à 14 points. Ces comptes sont des comparaisons, pas 490 entrées
physiques nécessairement distinctes. La preuve consolidée et les empreintes
d'archives sont dans `EARLY_PLAYABLE_QUALIFICATION_2026-11-29.json`.

Aucune configuration testée n'a obtenu P1. La réserve 85479 n'est donc pas
ouverte (0/30) et aucun `selection-v1.json` n'est produit. La recherche s'arrête
à la frontière convenue ; elle ne prouve pas que toute victoire est impossible.
Le candidat 5270 permet la recette propriétaire I/II. Avant d'ouvrir la réserve,
la prochaine passe doit définir un ajustement borné des préparations adverses
ou une nouvelle hypothèse de préparation du joueur, avec son protocole propre.
Ce résultat ne justifie pas de réécrire les équations ni de réduire les talents
des pilotes. Le catalogue/WASM actuellement testé reste inchangé.
