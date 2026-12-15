# Suivi · indépendance du moteur (décision privée D-57)

Branche `refacto/independance`, partie de `main` au commit `a376cfb` (version 0.7.1). Principes : voir « Architecture du moteur » dans `CLAUDE.md`. Fonctions et interface inchangées ; données fictives seulement.

## Étapes

| # | Étape | État | Commit |
|---|---|---|---|
| 1 | Décision consignée (mémoire privée, `CLAUDE.md`) | fait | voir ci-dessous |
| 2 | Essais de caractérisation (facturation) et de formats (`r.…`) | fait | voir ci-dessous |
| 3 | Garde-fous CI : WebAssembly, arbre des dépendances | fait | voir ci-dessous |
| 4 | Facturation copiée dans `reelin-core` | à faire | |
| 5 | Logique pure sortie du socle et des écrans, adaptateur | à faire | |
| 6 | Allègement n° 1 du socle | à faire | |
| 7 | Dossier propre à Reelin (option B à valider avec le développeur de Cleis) | en attente | |
| 8 | Identifiants de membres | à faire | |
| 9 | Numérotation des pièces par le serveur | à faire | |
| 10 | Allègement n° 2 (bibliothèque, agenda) | à faire | |
| 11 | Provenance, `reelin-docs`, export et import complets | à faire | |

## Essais

- `crates/reelin-core/tests/caracterisation_facturation.rs` : rapport de 400 lignes (numérotation, montants, TVA, acompte, solde, avoir, contrôles, XML Factur-X complet, chiffres d'un dossier, statuts, formats `b…`), comparé à `tests/attendus/facturation.txt`. Écrit contre `cleis_core::billing` (module `sujet`) ; à l'étape 4, seul `sujet` change.
- `crates/reelin-core/tests/formats_reelin.rs` : fiches `r.…` du moteur, écrites, relues, lues vides, comparées à `tests/attendus/formats-reelin.txt`.
- Régénération (`REELIN_FIGER=1`) : seulement à la création ou pour un changement voulu et noté ici.

## Anomalies préexistantes relevées (non corrigées par la refactorisation)

1. **Arrondi des montants négatifs** : `Line::amount` ajoute 0,5 centime puis tronque vers zéro ; un prix négatif perd donc un centime (−100,00 € × 1 = −99,99 €). Conséquence : l'avoir d'une facture ne l'annule pas exactement (acompte 1 615,41 € HT, avoir −1 615,39 € HT dans le rapport). Correction à décider (arrondi au plus proche, symétrique), puis attendus mis à jour dans un commit à part.
2. **Motif `{MM}`** : accepté dans un motif de numéro mais remplacé par rien (`BC-{YYYY}-{MM}-{####}` → `BC-2027--0009`).
3. **Piste au statut inconnu** : une fiche `r.lead` dont le statut vient d'une version plus récente est ignorée à la lecture (rien n'est perdu sur le serveur, mais la piste n'apparaît pas).
4. **Espace par défaut** : `Settings::default()` (et les autres fiches `b…`) prennent un identifiant d'espace neuf à chaque création, ce qui rend ces valeurs non reproductibles.

## Garde-fous

- `outils/frontiere.sh` : refuse toute crate d'interface, de stockage, de réseau, de Cleis ou de Seamline dans l'arbre normal de `reelin-core` (22 crates aujourd'hui), puis `cargo check --target wasm32-unknown-unknown`. `uuid` prend l'option `js` pour cette cible seulement.
- CI : prépare Cleis (les essais de caractérisation en ont besoin), lance le garde-fou, tourne aussi sur les branches `refacto/**`.

## Problèmes rencontrés

- Le premier rapport changeait d'un passage à l'autre : l'espace par défaut des réglages est tiré au hasard (anomalie 4) ; fixé dans l'essai.

## Prochaines actions

Étape 3, puis 4.
