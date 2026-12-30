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
| `r.settings` | `reelin_core::Reglages` | Reelin | Premier numéro de dossier, durées des relations, exercice, objectifs ; `habillage` d'Alunites (documents sans marque, CGV par défaut) ; `en_service` (quand l'organisation a été mise en service, absent avant) |
| `r.brand` | `reelin_core::Marque` | Reelin | Nom, site, couleur ; `habillage` de ses documents (logo, couleur, mention, pied de page, CGV, polices) |
| `r.asset` | `reelin_core::Fichier` | Reelin | Fichier de l'habillage, un par emplacement (`logo-<marque>`, `police-<marque>`, `police-titres-<marque>`, `…-alunites`) : nom, type, contenu en base64, taille, police intégrable ou non (4 Mo au plus) |
| `r.company` | `reelin_core::Societe` | Reelin | Compagne d'un contact société (secteur, client) |
| `r.person` | `reelin_core::Personne` | Reelin | Compagne d'un contact personne (« Ne plus contacter » daté, définitif) |
| `r.import` | `reelin_core::importation::Lot` | Reelin | Import d'un tableau : fichier, par qui, nombre de pistes, cases complétées sur les fiches existantes, dates de répartition, annulation |
| `r.lead` | `reelin_core::Piste` | Reelin | Piste de prospection : personne, marque, statut, responsable et compte d'envoi (prénom affiché, identifiant de membre `responsable_id`, `envoi_id`), prochaine action, message |
| `r.mapping` | `reelin_core::importation::Correspondances` | Reelin | Une seule fiche (`import`) : colonnes, statuts, marques et personnes appris aux imports précédents |
| `r.goal` | `reelin_core::prospection::Objectif` | Reelin | Objectif de prospection : pour qui, par qui, nombre, critères, dates, proposition en attente, anciens termes. L'app ne le montre qu'aux deux personnes (ou à l'équipe si elles partagent) ; comme toute fiche, il est chiffré pour l'organisation entière |
| `r.member` | `reelin_core::prospection::Membre` | Reelin | Choix d'une personne : avancement partagé, compte LinkedIn Premium |
| `r.profiles` | `reelin_core::droits::Profils` | Reelin | Une seule fiche : les profils, leurs droits, qui a lequel, celui de qui n'est pas nommé, et ce que voit qui ne voit pas toute l'entreprise |
| `r.rights` | `reelin_core::prospection::Droits` | Reelin | Une seule fiche : IA reliées et leurs plafonds, ordre par tâche, application d'IA de chacun |
| `r.rules` | `reelin_core::prospection::Regles` | Reelin | Une seule fiche : consignes communes et par marque, règles vérifiées, versions précédentes |
| `r.key` | `reelin_core::ia::Cle` | Reelin | Clé d'une IA reliée ; jamais affichée, jamais dans une archive |
| `r.usage` | `reelin_core::ia::Depense` | Reelin | Une demande faite à une IA : qui, quand, modèle, coût en millionièmes de dollar |
| `r.search` | `reelin_core::ia::Recherche` | Reelin | Recherche de l'IA : critères, sociétés et contacts proposés avec leurs sources, décisions |
| `r.activity` | `reelin_core::Echange` | Reelin | Échange daté, rattaché à une piste, une personne ou un dossier |
| `r.fact` | `reelin_core::Fait` | Reelin | Fait sourcé, vérifié par un humain |
| `r.dossier` | `reelin_core::Dossier` | Reelin | Suivi commercial d'un dossier : numéro (clé partagée avec Cleis), étape, marque, probabilité |
| `r.catalog` | `reelin_core::catalogue::Catalogue` | Facturation | Dossiers d'activités, codes, coûts, textes, marques, historique des prix |
| `r.costs` | `reelin_core::couts::CoutInterne` | Administrateurs | Coût moyen d'une journée interne, et membres payés sur facture |
| `r.journal` | `reelin_core::journal::Trace` | Facturation, ou l'espace de la fiche changée | Ce qui a changé sur une fiche : par qui, champs avant et après ; une trace par fiche, par personne et par heure |
| `r.time` | `reelin_core::temps::TempsValide` | Facturation | Temps validé d'une personne sur un dossier : minutes par activité, minutes proposées par l'agenda, par qui et quand |
| `r.export` | `reelin_core::export::Modele` | Reelin | Modèle d'export de la facturation : contenu, colonnes, états, marques, période, format |
| `r.order` | `reelin_core::commandes::Commande` | Facturation | Commande fournisseur (BC-AAAA-NNNN), étapes, rapprochement |
| `r.emission` | `reelin_core::numerotation::Emission` | Facturation | Émission d'une facture commencée : compteur, plancher, jour, clé de reprise, numéro reçu, orphelins |
| `r.template` | `reelin_core::modeles::ModeleDevis` | Facturation | Modèle de devis : lignes, objet, introduction, notes, remise, acompte et paiement ; aucun client |
| `r.terms` | `reelin_core::devises::Conditions` | Facturation | Conditions d'un client (sous l'identifiant du contact) : pays, régime de TVA, mention, devise, langue des documents |
| `r.transmission` | `reelin_core::electronique::Envoi` | Facturation | Transmission d'une facture (une par facture, sous son identifiant) : plateforme (vide : suivi noté à la main), étape, flux, empreinte du fichier, essais, historique des statuts (codes 200 à 213) |
| `r.received` | `reelin_core::electronique::Recue` | Facturation | Facture reçue : ce que dit son XML, fichier d'origine scellé, tri, achat qu'elle est devenue, historique. Identifiant tiré du flux (ou du fichier) : relevée par deux postes, elle reste une |
| `r.reminder` | `reelin_core::relance::Relance` | Facturation | Une relance d'une facture impayée : facture, jour, niveau (`rappel`, `ferme`, `demeure`), qui. La facture émise ne change pas |
| `r.past` | `reelin_core::anciens::Tranche` | Facturation | Anciens dossiers, repris de l'export du logiciel d'avant, en lecture seule : `rang` (numéro de dossier divisé par 50) et `contenu` (liste d'`Ancien` en JSON, deflate brut, base64). Montants en centimes tels que dans l'export, quantités en dix-millièmes, dates en jours depuis 1970 |


## Archive d'une entreprise (export complet)

- Contenu (`reelin_core::archive::Archive`, format 1) : `app` (« reelin »), `entreprise`, `cree`, `fiches` (sorte, identifiant, espace d'origine, contenu JSON : toutes les sortes ci-dessus, les fiches `b…`, les contacts sous `contact`, les lignes de projets sous `projet`) et `fichiers` (clé citée par les fiches, nom, taille, SHA-256, contenu en base64).
- Fichier écrit (`reelin_app::archive`) : en-tête `REELIN-ARCHIVE-1\n`, sel (16 octets), réglages Argon2id (mémoire, passes, voies : trois entiers de 32 bits), puis le JSON scellé en AES-256-GCM avec la clé tirée du mot de passe (12 caractères au moins, choisi à l'export). Jamais écrit en clair ; un mauvais mot de passe ou un octet modifié est refusé.
- Avant tout import : `verifier` (liens entre fiches, fichiers présents et intacts, doublons) ; après un aller et retour : `ecarts` doit être vide.

## Fichier du catalogue (export et import, D-75)

- JSON (`reelin_core::catalogue_echange::Echange`) : `format` (« reelin-catalogue »), `version` (1), `origine` (nom de l'entreprise), `quand`, `dossiers` (chemins « Tournage › Équipe », dans l'ordre), `activites` (code, chemin du dossier, nom, unité, prix jour, heure et forfait, coût objectif, textes FR et EN, marques, icône, archivée, historique des prix si demandé). Jamais d'identifiant : une activité se retrouve par son code.
- Excel ou CSV (`;`, UTF-8 avec BOM) : colonnes Code, Dossier, Nom, Unité, Prix HT, Coût objectif, Nom EN, Texte du devis ; une ligne par activité. Relu dans n'importe quel ordre de colonnes (Code et Nom obligatoires).
- Import : un code inconnu d'un tableau est refusé (case vide : nouvelle activité, code donné par Reelin) ; un code inconnu et valable d'un JSON est gardé.

## Journal

- **30/12/2026, anciens dossiers** : nouvelle sorte `r.past` ; `marges_anciens` sur `r.profiles` (qui voit leurs coûts), écrit seulement quand il est rempli. Sur `r.settings` : `activites_anciennes` (groupe de l'ancien logiciel, dossier du catalogue où le compter, par noms) et `ajustements` (comptés dans les marges), écrits seulement quand ils servent.
- **30/12/2026, intermittents** : `cachet` sur `bpurchase` (`metier` : `technicien` ou `artiste` ; `brut` d'une journée en centimes ; `jours` et `coef` en millièmes ; `excl` est le coût qui en est tiré) ; `coef_technicien` et `coef_artiste` (millièmes) sur `bset`, absents : 1,7.
- **30/12/2026, facturation** : `delai` (`jours`, `fin_de_mois`) sur `r.terms`, sur le client d'un devis ou d'une facture et sur `binvoice` (délai propre à la facture) ; `fin_de_mois` et `annee_debut` (mois où commence l'année des numéros ; absent : année civile) sur `bset` ; `du_devis` sur une ligne de `binvoice` (la ligne du devis qu'elle facture). Écrits seulement quand ils servent.
- **27/12/2026, profils et périmètres** : droits `paiements`, `ia` et `donner_objectifs` ; `perimetres` sur `r.profiles` (`personne`, `marques`, `dossiers`), écrit seulement pour qui ne voit pas toute l'entreprise ; deux listes vides : aucun dossier. `objectifs` et `recherches` ne sont plus lus sur `r.rights` : ce sont des droits de profil.
- **26/12/2026, relations** : `relation` sur `r.company` (déclarés : `ressenti`, `projets`, `dernier` en `AAAA`, `AAAA-MM` ou `AAAA-MM-JJ`, `connue_de`, `note`, `par`, `quand` ; choix : `rappels`, `pas_avant`, `taire`) et `relation_jours` sur `r.settings` (relation chaude, puis à entretenir ; `dormant_jours` dit quand elle est oubliée). Écrits seulement quand ils servent. Le texte raconté n'est jamais gardé.
- **25/12/2026, e-mails** : `courriel` sur `r.activity` (`sens` : `envoye` ou `recu` ; `message` : identifiant du message, absent s'il est noté à la main) et `courriels` sur `r.rules` (marque, vide pour toutes, puis ses modèles : `nom`, `objet`, `corps`), écrits seulement quand ils servent. Le texte et l'objet n'entrent dans l'échange que si leur auteur les partage.
- **25/12/2026, ordre du catalogue** : `rang` sur une activité de `r.catalog` (sa place dans son dossier) et dans le fichier JSON du catalogue ; écrit seulement quand l'ordre a été rangé à la main.
- **25/12/2026, plateforme agréée** : `plateforme` (identifiant de `reelin_core::plateformes`, ou `autre`) et `plateforme_nom` sur `bset` ; `lu_sur` sur un statut noté à la main de `r.transmission` et `r.received`. Écrits seulement quand ils sont remplis.
- **24/12/2026, doublons** : `fusion` sur `bproj` (page du dossier gardé), écrit seulement pour un doublon fusionné. Fusions croisées ou en chaîne : `reelin_core::fusions::finales` donne le même dossier restant sur tous les postes ; pistes et échanges gardent leur dossier d'origine.
- **24/12/2026, reprise d'une sauvegarde** : une fiche effacée du serveur revient sous un identifiant tiré de l'ancien (`archive::renouveler`), toujours le même.
- **24/12/2026, journal et mise en service** : nouvelle sorte `r.journal` ; `en_service` sur `r.settings`, écrit seulement quand il sert.
- **24/12/2026, relances et trésorerie** : nouvelle sorte `r.reminder` ; `echeance` sur `bpurchase` (jour, depuis 1970) ; `solde`, `solde_jour` et `charges` sur `r.costs` (espace des administrateurs), écrits seulement quand ils servent.
- **24/12/2026, profils** : nouvelle sorte `r.profiles` ; `signature` sur `r.member`, écrite seulement quand elle est remplie. Un droit inconnu d'une version plus ancienne y est lu « inconnu » et ne donne rien.
- **24/12/2026, frais et pilotage** : `frais` sur `bpurchase` (qui a payé, lignes : libellé, TTC, taux, TVA récupérable ou non) et `objectifs_marge` sur `r.settings` (points de base, mêmes clés que `objectifs`), écrits seulement quand ils servent.
- **24/12/2026, lot du devis** : nouvelle sorte `r.terms`. Sur `bquote` et `binvoice` : `devise`, `cours` (dix-millièmes d'unité pour 1 €), `langue` ; sur leur client : `pays`, `regime`, `mention_tva` ; sur `bquote` : `deplacement` ; sur une ligne : `accord`, `provision`. Sur `r.catalog`, une activité : `accords` (client, prix, du, au) et `provision`. Tous écrits seulement quand ils servent.
- **23/12/2026, modèles et facture électronique** : nouvelles sortes `r.template`, `r.transmission` et `r.received`. `escompte` sur `bset` (mention d'escompte), écrit seulement quand il est rempli. Aucune autre fiche ne change.
- **23/12/2026, nuit** : marges, temps et exports. Nouvelles sortes `r.time` et `r.export`. `r.costs` ne garde plus qu'un coût moyen d'une journée (aucune donnée de salaire) ; les anciennes fiches de coûts par personne ne sont plus lues. Sur `r.catalog` : `part_defaut`, `remise_max`, `part` d'un dossier, `plancher`, `plafond` et `options` d'une activité. Sur le devis : `estimation` (objectif de coût, figé à l'envoi, corrections datées) et `accord` ; sur une ligne : `variante`. Tous écrits seulement quand ils servent.
- **24/12/2026, suite** : `exclue` sur `r.company` (`marques`, vide pour toutes ; `raison`, `par`, `quand`), `motif` sur `r.lead` et sur `bquote` (pourquoi l'affaire s'arrête, texte libre), écrits seulement quand ils servent. `updated` d'un contact est en **secondes** (comme Cleis) ; les dates `modifie`, `cree`, `quand` des fiches `r.…` sont en millisecondes. Reelin lit encore un contact daté en millisecondes (versions d'avant) et le réécrit en secondes.
- **24/12/2026** : `source` sur `r.lead` (comment la personne est arrivée, texte libre) et `pdf` sur `binvoice` (le PDF scellé à l'émission : identifiant du fichier et nom), écrits seulement quand ils servent.
- **23/12/2026, soir** : prospection assistée. Nouvelles sortes `r.goal`, `r.member`, `r.rights`, `r.rules`, `r.key`, `r.usage`, `r.search` ; `objectif` sur `r.lead` et `envoi` sur `r.activity`, écrits seulement quand ils servent.
- **23/12/2026** : import de tableaux. Nouvelles sortes `r.import` et `r.mapping` ; `lot` sur `r.company`, `r.person`, `r.lead` ; `cible` sur `r.company` ; `priorite` et `a_verifier` sur `r.lead`. Tous écrits seulement quand ils servent : les fiches d'avant restent identiques.
- **21/12/2026** : fichier du catalogue (JSON format 1, Excel, CSV). Aucune sorte ne change.
- **19/12/2026** : habillage des documents. Nouvelle sorte `r.asset` ; champ `habillage` sur `r.brand` et `r.settings`, absent tant qu'il est vide (les fiches d'avant gardent leur format) ; `legal_form` et `capital` sur la fiche `bset` de la facturation (format partagé avec Cleis), absents tant qu'ils sont vides.
- **15/12/2026** : formats figés par les essais (D-57). Nouvelle sorte `r.emission` (numérotation des factures par le compteur du serveur, émission en deux temps).
- **15/12/2026, soir** : `r.catalog`, `r.costs` et `r.order` passent dans `reelin-core` (même format). Identifiants de membres (D-57, A4) : `responsable_id` et `envoi_id` sur `r.lead`, `auteur_id` sur `r.activity`, `responsable_id` sur `r.dossier` ; écrits seulement quand ils sont connus (organisation), les fiches d'avant restent identiques ; la comparaison se fait par identifiant quand les deux côtés en ont un, sinon par prénom (`reelin_core::Qui`).
- **15/12/2026, soir** : archive d'une entreprise, format 1.
- **15/12/2026, soir** : provenance `origine` (`saisie`, `import`, `ia`, `robot`) sur `r.company`, `r.person`, `r.lead`, `r.fact`, écrite seulement pour une fiche importée, proposée par un LLM ou créée par un robot.
