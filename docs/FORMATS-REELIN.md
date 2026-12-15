# Formats des fiches de Reelin

Décision privée D-57 (A5) : ce que Reelin écrit sur le serveur Seamline est décrit ici et versionné. Une fiche est un objet JSON scellé dans un espace de l'organisation, sous une **sorte** `r.…` (fiches propres à Reelin) ou `b…` (facturation, format repris de Cleis, voir `vendor/cleis/docs/FORMATS.md`).

## Règles

- Tout champ a une valeur par défaut (`#[serde(default)]`) : une fiche ancienne, incomplète ou vide se lit.
- Un champ inconnu est ignoré à la lecture : une version plus ancienne lit une fiche plus récente sans erreur (mais ne garde pas ce champ si elle la réécrit).
- On n'enlève ni ne renomme un champ sans migration qui lit l'ancien nom ; un changement voulu s'accompagne d'une ligne dans le journal ci-dessous et de la mise à jour de `crates/reelin-core/tests/attendus/formats-reelin.txt`.
- Identifiants : UUID en texte ; dates métier `AAAA-MM-JJ` ou jours depuis 1970 (facturation) ; instants en millisecondes (`modifie`, `cree` des fiches `r.…`) ou en secondes (fiches `b…`) ; montants en centimes.
- Les essais `crates/reelin-core/tests/formats_reelin.rs` et `caracterisation_facturation.rs` (formats `b…`) échouent dès qu'un format change.

## Sortes

| Sorte | Type | Espace | Contenu |
|---|---|---|---|
| `r.settings` | `reelin_core::Reglages` | Reelin | Premier numéro de dossier, client dormant, exercice, objectifs |
| `r.brand` | `reelin_core::Marque` | Reelin | Nom, site, couleur |
| `r.company` | `reelin_core::Societe` | Reelin | Compagne d'un contact société (secteur, client) |
| `r.person` | `reelin_core::Personne` | Reelin | Compagne d'un contact personne (« Ne plus contacter » daté, définitif) |
| `r.lead` | `reelin_core::Piste` | Reelin | Piste de prospection : personne, marque, statut, responsable, compte d'envoi, prochaine action, message |
| `r.activity` | `reelin_core::Echange` | Reelin | Échange daté, rattaché à une piste, une personne ou un dossier |
| `r.fact` | `reelin_core::Fait` | Reelin | Fait sourcé, vérifié par un humain |
| `r.dossier` | `reelin_core::Dossier` | Reelin | Suivi commercial d'un dossier : numéro (clé partagée avec Cleis), étape, marque, probabilité |
| `r.catalog` | `reelin_socle::catalogue::Catalogue` | Facturation | Dossiers d'activités, codes, coûts, textes, marques, historique des prix |
| `r.costs` | `reelin_socle::couts::CoutsPersonnes` | Administrateurs | Statut, base et coefficients du coût des personnes |
| `r.order` | `reelin_socle::commandes::Commande` | Facturation | Commande fournisseur (BC-AAAA-NNNN), étapes, rapprochement |
| `r.emission` | `reelin_core::numerotation::Emission` | Facturation | Émission d'une facture commencée : compteur, plancher, jour, clé de reprise, numéro reçu, orphelins |

Les fiches `r.catalog`, `r.costs` et `r.order` passeront dans `reelin-core` à l'étape 5 de la refactorisation (même format).

## Journal

- **15/12/2026** : formats figés par les essais (D-57). Nouvelle sorte `r.emission` (numérotation des factures par le compteur du serveur, émission en deux temps).
