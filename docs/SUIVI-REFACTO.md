# Suivi · indépendance du moteur (décision privée D-57)

Branche `refacto/independance`, partie de `main` au commit `a376cfb` (version 0.7.1). Principes : voir « Architecture du moteur » dans `CLAUDE.md`. Fonctions et interface inchangées ; données fictives seulement.

## Étapes

| # | Étape | État | Commit |
|---|---|---|---|
| 1 | Décision consignée (mémoire privée, `CLAUDE.md`) | fait | voir ci-dessous |
| 2 | Essais de caractérisation (facturation) et de formats (`r.…`) | fait | voir ci-dessous |
| 3 | Garde-fous CI : WebAssembly, arbre des dépendances | fait | voir ci-dessous |
| 4 | Facturation copiée dans `reelin-core` | fait | `8212454` |
| 5 | Logique pure sortie du socle et des écrans, adaptateur | fait pour catalogue, coûts, commandes, pilotage | voir ci-dessous |
| 6 | Allègement n° 1 du socle | à faire | |
| 7 | Dossier propre à Reelin (option B à valider avec le développeur de Cleis) | en attente | |
| 8 | Identifiants de membres | fait | voir ci-dessous |
| 9 | Numérotation des pièces par le serveur | factures, avoirs, devis et commandes faits ; essai contre un serveur local fait | `1ae7392`, voir ci-dessous |
| 10 | Allègement n° 2 (bibliothèque, agenda) | à faire | |
| 11 | Provenance, `reelin-docs`, export et import complets | export complet chiffré, provenance et `reelin-docs` faits ; import (avec maquette) à faire | voir ci-dessous |

## Essais

- `crates/reelin-core/tests/caracterisation_facturation.rs` : rapport de 400 lignes (numérotation, montants, TVA, acompte, solde, avoir, contrôles, XML Factur-X complet, chiffres d'un dossier, statuts, formats `b…`), comparé à `tests/attendus/facturation.txt`. Écrit contre `cleis_core::billing` (module `sujet`) ; à l'étape 4, seul `sujet` change.
- `crates/reelin-core/tests/formats_reelin.rs` : fiches `r.…` du moteur, écrites, relues, lues vides, comparées à `tests/attendus/formats-reelin.txt`.
- Régénération (`REELIN_FIGER=1`) : seulement à la création ou pour un changement voulu et noté ici.

## Anomalies préexistantes relevées (non corrigées par la refactorisation)

1. **Arrondi des montants négatifs** : `Line::amount` ajoute 0,5 centime puis tronque vers zéro ; un prix négatif perd donc un centime (−100,00 € × 1 = −99,99 €). Conséquence : l'avoir d'une facture ne l'annule pas exactement (acompte 1 615,41 € HT, avoir −1 615,39 € HT dans le rapport). Correction à décider (arrondi au plus proche, symétrique), puis attendus mis à jour dans un commit à part.
2. **Motif `{MM}`** : accepté dans un motif de numéro mais remplacé par rien (`BC-{YYYY}-{MM}-{####}` → `BC-2027--0009`).
3. **Piste au statut inconnu** : une fiche `r.lead` dont le statut vient d'une version plus récente est ignorée à la lecture (rien n'est perdu sur le serveur, mais la piste n'apparaît pas).
4. **Espace par défaut** : `Settings::default()` (et les autres fiches `b…`) prennent un identifiant d'espace neuf à chaque création, ce qui rend ces valeurs non reproductibles.

## Étape 4 : facturation dans le moteur

- `reelin_core::facturation` = `cleis_core::billing` sans `task_work` ni `event_work` (lecture de l'agenda de Cleis, restée dans le socle) ; `reelin_core::ids` (identifiants de même forme JSON que ceux de Seamline) ; `reelin_core::jours`.
- Socle et app : `cleis_core::billing` remplacé par `reelin_core::facturation` ; passage d'un identifiant à l'autre par `VersReelin::r()` et `VersCleis::c()` (`reelin-socle/src/billing.rs`), appliqués d'après les erreurs du compilateur (124 au départ).
- Les coordonnées de facturation d'un contact restent le type de Cleis (`cleis_core::billing::ContactBilling`, dans la fiche `contact` partagée).
- Vérifié : rapport de caractérisation identique octet par octet ; `reelin-core` 13 essais, app 14, socle 89 ; clippy sans avertissement (core, app) ; frontière et WebAssembly ; captures avant et après (PC) identiques au pixel près pour Ma journée, ventes, achats, commandes, fiche d'activité.

## Étape 9 : numérotation des factures

- `reelin_core::numerotation` : `compteur` (`facture-2027`, `avoir-2027`), `plancher` (plus haut pris + 1), `Emission` (fiche `r.emission`), `preparer`, `numeroter`, `supprimable`, `annulable`, `manquants` ; 6 essais (deux temps, reprise, double numéro noté orphelin, avoirs dans leur série, trous, format).
- Socle, dans une organisation : émission enregistrée puis numéro demandé (`/v1/counter` avec `key`), facture écrite avec son émission en un pas ; coupure : émission en attente, reprise à l'ouverture de la facturation (`bill_reprendre_emissions`) ou au clic suivant ; suppression d'une facture en cours de numérotation refusée ; Ctrl+Z refusé pour un pas qui remettrait en brouillon une facture émise. Bac à sable : chemin inchangé (`bill_issue_local`).
- Essai contre un vrai serveur (`crates/reelin-app/tests/numerotation_serveur.rs`, `seamline-server` lancé sur 127.0.0.1, données fictives) : trois factures à la suite (0001 à 0003), avoir dans sa série, plancher repris d'une série commencée ailleurs (13), vingt émissions simultanées depuis trois postes (0004 à 0023, ni trou ni doublon), serveur arrêté puis relancé (émission en attente reprise au jour d'origine, 0024), réponse perdue (le serveur actuel donne le numéro suivant : trou détecté par `manquants`, numéro de trop noté orphelin). Les postes concurrents partagent la session d'un membre (un code d'invitation ne sert qu'une fois). Non couvert : le passage par l'interface (`bill_issue`), à vérifier à la main dans l'app.
- Depuis Seamline 0.5.1 (S-06), le serveur garde la clé de reprise (l'identifiant de la facture) : une réponse perdue redemandée, ou la même facture émise depuis deux postes, reçoit le même numéro. Essai : scénario 6 de `numerotation_serveur` (même numéro, `again`, aucun trou, aucun orphelin).

### Devis et commandes (étape 9, suite)

- Moteur : `numerotation::Tirage` (compteur `devis-AAAA` ou `commande-AAAA`, plancher au-dessus des numéros déjà pris, numéro écrit avec le motif ; valeur nulle ou négative refusée), 1 essai.
- Socle : `reelin_tirer_numero`, sur le modèle du numéro de dossier (D-55) : organisation joignable, compteur du serveur ; bac à sable ou organisation sans connexion, numéro calculé sur le poste comme avant ; erreur du serveur, rien n'est créé (« Non créé : le serveur n'a pas donné de numéro »). Devis et commandes sont écrits quand le numéro arrive (`bill_new_quote_with`, `reelin_nouvelle_commande` prennent une suite).
- Pas d'émission en deux temps : la suite sans trou n'est imposée qu'aux factures ; un brouillon de devis supprimé laisse un trou admis.
- Essais : scénario 7 de `numerotation_serveur` (devis à partir de 8 au-dessus de D-2027-007, 12 devis tirés depuis 3 postes à la fois sans doublon ni trou, commandes BC-2027-0003 et 0004, série des factures intacte) ; bout en bout dans le bac à sable : `--menu devis-cree` (nouveau, D-2026-044 à la suite de la série) et `--menu commandes` passé par le chemin de l'interface (BC-2026-0001 à 0003, comme avant).

## Seamline 0.5.1 (16/12)

Écrit dans Seamline pour les besoins de Reelin (demande du 16/12 : Seamline évolue avec les applis) : clé de reprise du compteur et lecture des compteurs (S-06), transfert de propriété d'un espace réservé (S-07), organisations hébergées sous `/o/<nom>` (S-08), module `project` (S-05). Reelin : étiquette `v0.5.1`, copie de Cleis alignée par `outils/preparer-cleis.sh`, clé envoyée à l'émission des factures, compteur des dossiers par `seamline_proto::project::COUNTER`, numéros de dossier saisis en texte dans Cleis lus par `project::value`, essai `organisation_hebergee` (l'accueil rejoint `adresse/o/essai`, le code d'une entreprise n'ouvre pas l'autre).

À brancher avec une maquette : ajouter une entreprise (Réglages › Entreprises et connexions), transférer la propriété d'un espace réservé, prochain numéro de chaque série (`/v1/counters`) dans Exercice et numérotation, séries dans l'export complet.

## Seamline 0.5.4 et report de main (18/12)

- Étiquette `v0.5.4` (0.5.2 : même code que 0.5.1, complet ; 0.5.3 : archive de mise à jour apportée par l'appli ; 0.5.4 : fichiers à la demande, stockage côté serveur). Seul changement pour Reelin : `Pull` reçoit `..Default::default()` ; Reelin ne demande pas les fichiers à la demande et garde tout sur le poste, comme avant.
- Commit de `main` du 17/12 reporté (recherche d'une version plus récente de Seamline dans les réglages du serveur ; conflit des traductions résolu en gardant les deux).
- Essais : tous verts (moteur, documents, socle, app, serveur local) ; captures Ma journée, Devis, devis créé, Pilotage, Catalogue, Commandes, Réglages.

## Étape 5 : logique pure dans le moteur

- `reelin_core::catalogue` (types `r.catalog`, recherche, marges, `utilisee`, `devis_en_cours`, `changer_prix`, `ajuster`, jeu d'essai avec l'instant fourni), `couts` (`r.costs`, coût par jour, coefficients, `appliquer`, `poser_coef`), `commandes` (`r.order`, numéro, engagé), `pilotage` (exercice, quadrimestres, trois couches, marques : `calculer` sur des `Entrees` fournies), `texte` (pliage des recherches).
- Le socle et l'app gardent la lecture de la session et l'enregistrement (`pub use reelin_core::…::*` puis fonctions minces).
- Essai nouveau : `pilotage::tests::trois_couches_et_marques` (facturé, avoir, N-1, en cours au mois d'échéance, probable pondéré, à payer, marques par période). Observation : un avoir ne réduit pas « à encaisser » (comportement repris, noté dans l'essai).
- Reste dans le socle, faute de besoin : la saisie des cases (`commit`), qui lit les montants tapés.

## Étape 8 : identifiants de membres

- `responsable_id`, `envoi_id` (piste), `auteur_id` (échange), `responsable_id` (dossier), écrits seulement quand ils sont connus ; `Base::moi_id` pris du compte de l'organisation (vrai coffre), vide dans le bac à sable.
- `reelin_core::Qui::est` compare par identifiant quand les deux côtés en ont un, sinon par prénom : Ma journée, Prospection (« mes pistes »), actions du jour, échanges de la semaine. Un prénom changé ne fait plus perdre ses pistes à quelqu'un dans une organisation.
- Formats : seules des lignes ajoutées dans `formats-reelin.txt` ; les fiches d'avant sont identiques.

## Étape 11 : export complet

- Moteur : `reelin_core::archive` (archive, `verifier`, `ecarts`, fichiers avec empreinte), 4 essais.
- App : `reelin_app::archive` (export depuis la session : fiches Reelin, facturation, contacts, lignes de projets, justificatifs d'achat ; chiffrement par mot de passe, Argon2id et AES-256-GCM de Seamline), 1 essai (relue, mauvais mot de passe refusé, octet modifié refusé, rien en clair).
- Essai de bout en bout sans fenêtre (`reelin --demo --exporter FICHIER`, bac à sable seulement) : 285 fiches de 19 sortes, aucun lien cassé, aucun doublon, archive relue identique (aucun écart), mauvais mot de passe refusé, nom de l'entreprise introuvable dans le fichier. Sept justificatifs signalés manquants : ceux du jeu d'essai n'ont pas de contenu (anomalie 8) ; la lecture d'un vrai justificatif reste donc à vérifier.
- Pas encore fait : l'import (vers un bac à sable ou une autre entreprise), qui demande une maquette (choix du fichier, mot de passe, compte rendu avant d'écrire), et l'écran de l'export.

## `reelin-docs` (étape 11)

- Nouvelle crate `crates/reelin-docs` : le générateur de PDF (A4, Geist embarquée et cherchable, PDF/A-3 avec pièce jointe) et la mise en page des devis et factures (`facture`, ex-`bill_pdf`). Sans interface ni stockage, compilée pour WebAssembly et vérifiée par `outils/frontiere.sh` et la CI.
- Le socle garde la mise en page des pages de la bibliothèque (`page_pdf`, blocs, formules) sur cette crate ; `bill_pdf` ne fait plus que la réexporter. Les polices regular, semibold et mono et le profil sRGB ne sont plus en double : le socle les prend de `reelin_docs`.
- Vérifié : le PDF de facture de l'essai (Factur-X compris) est identique à l'octet près avant et après, compilé avec les options de l'app. Compilée seule, la crate prend le compresseur par défaut de `flate2` : flux compressés différents, contenu décompressé identique (10 flux sur 10).

## Provenance (étape 11)

- `reelin_core::Origine` (saisie, import, IA, robot) sur sociétés, personnes, pistes et faits ; une proposition collée (bloc d'un LLM) est notée `ia`, une ligne de fichier `import`, et la piste reçoit aussi l'identifiant de membre de qui la valide. Écrite seulement quand ce n'est pas une saisie : les fiches d'avant restent identiques. Essai : `import::tests::provenance_notee`.

## Garde-fous

- `outils/frontiere.sh` : refuse toute crate d'interface, de stockage, de réseau, de Cleis ou de Seamline dans l'arbre normal de `reelin-core` et de `reelin-docs` (40 crates à eux deux), puis `cargo check --target wasm32-unknown-unknown`. `uuid` prend l'option `js` pour cette cible seulement.
- CI : prépare Cleis (les essais de caractérisation en ont besoin), lance le garde-fou, tourne aussi sur les branches `refacto/**`.

5. **Ctrl+Z après une émission** (corrigé à l'étape 9, car il touchait la numérotation) : annuler l'émission remettait la facture en brouillon et libérait son numéro.
6. **Captures sous WSL** : Dossiers, Catalogue, Coût des personnes et Pilotage restent noirs dans l'écran virtuel du PC, avant comme après la refactorisation (même échec sur `a376cfb`). Dans la session (Xvfb, llvmpipe), Achats s'affiche normalement : l'échec tient à l'écran virtuel du PC.

7. **Ordre des clés JSON** : avec l'option `preserve_order` de `serde_json`, tirée par une autre crate quand tout l'espace de travail est compilé ensemble, les rapports écrits avec `to_value` changeaient d'ordre ; les essais écrivent maintenant le JSON clés triées (rapports identiques).

8. **Justificatifs du jeu d'essai** : les achats fictifs citent un fichier (`file`) qui n'existe pas dans le coffre (« Le fichier n'est pas encore arrivé » à l'ouverture).

## Problèmes rencontrés

- Le premier rapport changeait d'un passage à l'autre : l'espace par défaut des réglages est tiré au hasard (anomalie 4) ; fixé dans l'essai.

- Le 15/12 vers 21 h 25, WSL du PC ne démarre plus : son disque (`ext4.vhdx`) est tenu par un autre processus. Compilations et essais faits dans la session à la place.

## Prochaines actions

1. Étape 6 (allègement n° 1 du socle), bornée à ce qui ne touche pas le coffre de la session.
2. Import de l'archive et écran de l'export : maquette à faire valider.
