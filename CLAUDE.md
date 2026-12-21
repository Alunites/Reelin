# CLAUDE.md · Reelin

Lis ce fichier en entier avant de toucher au projet. Le dépôt est **public** : il ne contient que le code et la marche à suivre. Les noms, les rôles, les décisions détaillées et le cahier des charges sont privés (voir « Reprise »). Chaque session repart de zéro : ce fichier et la mémoire privée sont la mémoire partagée entre sessions. Toute décision importante y est consignée avant de fermer la session.

> **Règle de méthode** : sur un chantier structurant, on consigne d'abord l'intention et les décisions (pourquoi, ce qui est acté, ce qui reste en suspens), on fait valider, **puis** on code. Garder l'historique de l'intention, ne pas l'écraser.

## Ce qu'est Reelin

Reelin est l'app commerciale d'Alunites et de ses marques : prospection (pistes, suivi, aide par LLM), dossiers, devis, facturation (électronique comprise), achats, taux, coûts et marges. Elle remplace l'ancien logiciel de facturation et les fichiers Excel de prospection.

- **Nom** : de l'anglais *reel in*, « ramener au moulinet ».
- **Lien avec Cleis** : Cleis (dépôt `matv-studio/Cleis`) est l'app de travail interne. Reelin est une deuxième app cliente du **même serveur** de Cleis, dans la même organisation : mêmes comptes, espaces, droits et chiffrement.
- **Facturation** : elle quitte Cleis et appartient à Reelin, qui la maintient et l'améliore.

## Reprise (nouvelle session)

1. Lire ce fichier.
2. Lire la mémoire privée, dans les documents du projet claude.ai « Apps interne » (outil Projects) : `claude/reelin-decisions.md` (décisions numérotées), `claude/reelin-cahier.md` (cahier des charges), `claude/reelin-pour-matthis.md` (ce qui attend le développeur de Cleis). Équipe et rôles : document Claude « Reelin, mémoire privée » (https://claude.ai/artifact/MwBcdBvTWh8csQ9dU72SRS).
3. Vérifier le compte GitHub : `gh api repos/Alunites/Reelin --jq .permissions` (push attendu). Les sessions ne peuvent pas créer de dépôt.
4. Rattacher les dépôts utiles : `Alunites/Reelin` en écriture ; `matv-studio/Cleis` en lecture seule.
5. `outils/preparer-cleis.sh`, puis reprendre à « Prochaine étape ».

Session locale sur le Mac de développement (Claude Code, demande du 21/12) : la mémoire privée n'y est pas lisible par l'outil Projects ; une copie est posée à la main dans `memoire/` (ignoré par git), annoncée par `CLAUDE.local.md` (ignoré aussi). On construit et on essaie sur le Mac (`cargo run -p reelin-app`), sans version Windows tant qu'il n'y a pas de V1 ; on pousse sur `main` pour garder une sauvegarde et la CI. Toute décision prise en local est recopiée dans la mémoire privée du projet claude.ai à la session suivante qui y a accès.

## Pile

- **App** : Rust, interface GPUI comme Cleis, pour Windows et macOS. Pas de version téléphone pour l'instant.
- **Socle** : `crates/reelin-socle` (bibliothèque `reelin_socle`) est la copie de l'app Cleis (commit `33642af`, remise au niveau de Cleis 0.4.8 le 15/12 par une fusion à trois, la facturation gardée ; seuls les calendriers de la boîte partagée ont été retirés le 21/12 comme dans Cleis, pour passer sur les crates de Cleis 0.5.7), devenue code de Reelin : structure d'app, thème, composants, PDF et **toute la facturation** (écrans et logique). Reelin la maintient et l'améliore ; on en retire au fur et à mesure ce qui ne sert pas (coffre de mots de passe, bibliothèque, agenda…).
- **Moteur** : Seamline (dépôt `matv-studio/Seamline`, étiquette `v0.5.9` : chiffrement, client réseau, formats, serveur ; depuis le 21/12 (L-11), rien de l'organisation n'est gardé sur le poste : en mémoire comme Cleis 0.5.3, fichiers lus à la demande (`lazy_blobs`, `/v1/pieces`), un poste qui l'avait sur le disque la quitte une fois (`reelin-socle/src/hors_disque.rs`) ; ce qu'apporte chaque version aux applis : `docs/API.md` de Seamline) et les crates de Cleis sans interface figées sur le commit de Cleis 0.5.7 (`outils/preparer-cleis.sh`, sans correctif : les sortes `r.…` sont acceptées ; le script met la copie de Cleis sur la même étiquette de Seamline que Reelin, pour qu'un seul Seamline soit compilé). Formats partagés : `vendor/cleis/docs/FORMATS.md`. Depuis D-57, la facturation (types et calculs, sortes `b…` au même format) est dans `reelin-core` (`facturation`, `numerotation`, `catalogue`, `couts`, `commandes`, `pilotage`) ; seules les coordonnées de facturation d'un contact restent le type de `cleis-core` (fiche `contact` partagée).
- **Serveur** : `seamline-server` de l'organisation (sur le NAS du bureau). Reelin n'a pas de serveur à lui. Depuis Seamline 0.5.1 (S-08), un serveur héberge d'autres organisations sous `/o/<nom>` (`seamline-server org-add --data DIR --id essai --org TITRE`) : l'entreprise d'essai se rejoint à `adresse:8443/o/essai` par l'accueil habituel.
- **Seamline évolue avec Reelin** (demande du 16/12) : ce dont Reelin a besoin côté serveur s'écrit dans Seamline (ajouts seulement, essais de Seamline verts, `docs/API.md` et `docs/DECISIONS.md` de Seamline tenus pour Cleis), puis une version de Seamline (chaque mise à jour monte de 0.0.1 : 0.5.1, 0.5.2…), puis l'étiquette dans Reelin.
- **Tâches de fond** : un robot Reelin sans fenêtre, plus tard.

## Architecture du moteur (décision privée D-57, 15/12)

Reelin reste en Rust, GPUI et Seamline, mais son moteur métier doit pouvoir servir plus tard une API, un robot, un serveur MCP, une IA ou un client web, sans dépendre de Cleis, de GPUI ni de Seamline. On ne construit rien de tout cela maintenant, et pas d'abstraction avant le besoin.

- **Trois couches** : `reelin-core` (moteur : prospection, facturation, catalogue, coûts, commandes, pilotage), avec `reelin-docs` (PDF des devis et factures, Factur-X) ; un adaptateur Seamline unique dans l'app (charger, appliquer les changements, tirer les numéros, fournir le jour et l'acteur) ; l'interface GPUI (app et socle). Le moteur reçoit des données et rend un résultat ou un refus ; l'adaptateur fait les effets.
- **Frontière vérifiée en CI** : `reelin-core` et `reelin-docs` compilent pour `wasm32-unknown-unknown` et ne dépendent d'aucune crate d'interface, de stockage, de Cleis ni de Seamline (`outils/frontiere.sh`). Ni fichier, ni réseau, ni horloge, ni état global dans le moteur : le jour, l'heure et les identifiants viennent de l'appelant.
- **La facturation appartient à Reelin** : types et calculs dans `reelin-core`, formats des sortes `b…` inchangés. Montants en centimes (`i64`), quantités en millièmes, TVA en points de base, arrondis à un seul endroit.
- **Le dossier appartient à Reelin** (fiche `r.dossier`, numéro = clé partagée avec Cleis) ; l'équipe est désignée par identifiant de membre ; les formats `r.…` sont décrits et versionnés dans `docs/FORMATS-REELIN.md`.
- **Numérotation des factures** : séquence chronologique et continue, sans trou ni doublon (CGI). Numéros tirés du compteur du serveur, émission notée avant l'appel et reprise après une coupure ; une facture au numéro réservé ne se supprime pas.
- **Opérations métier explicites** : entrée sérialisable, résultat ou refus typé, `Acteur` passé en paramètre. Provenance des fiches créées (saisie, import, IA, robot).
- Suivi du chantier : `docs/SUIVI-REFACTO.md` (branche `refacto/independance`).

## Règles

- **Commits** : auteur `Alunites <191973627+Alunites@users.noreply.github.com>`, jamais une adresse réelle. Messages en français : `feat:`, `fix:`, `docs:`, `chore:`… Terminer par les lignes `Co-Authored-By` et `Claude-Session`.
- **Dépôt public** : aucune donnée personnelle, aucun nom de l'équipe, aucun secret, aucune information interne dans git (ni fichiers, ni messages de commit). Jeux d'essai fictifs. Ce qui est interne va dans la mémoire privée.
- **Cleis** : on ne modifie pas le dépôt de Cleis. Ce qui manque côté serveur est noté dans `claude/reelin-pour-matthis.md` ; un point bloquant est signalé au propriétaire.
- **Interface** : maquette validée avant code. Textes en français, sans tiret cadratin ; peu de texte visible, des info-bulles.
- **Limites** : rien n'est envoyé automatiquement sur LinkedIn ; toute proposition d'un LLM est vérifiée par un humain ; « Ne plus contacter » est définitif (RGPD).
- **Avant chaque envoi** : format, analyse, tests et essais de bout en bout, puis suivre la CI du dernier commit.

## Construire, essayer, capturer

- `outils/preparer-cleis.sh` : copie de Cleis figée dans `vendor/cleis` (à lancer une fois, et après chaque changement de commit).
- `outils/frontiere.sh` : le moteur sans interface, stockage, Cleis ni Seamline, et compilé pour WebAssembly (aussi dans la CI).
- `cargo test -p reelin-core -p reelin-docs -p reelin-app` (et `-p reelin-socle --lib`, 85 essais ; `reelin-core` 40, `reelin-docs` 2, `reelin-pipette` 1, plus les essais de caractérisation `tests/caracterisation_facturation.rs` et `tests/formats_reelin.rs`, et contre un vrai serveur local `tests/numerotation_serveur.rs` et `tests/organisation_hebergee.rs`) ; `cargo clippy -p reelin-core -p reelin-app -p reelin-pipette --all-targets` ; `cargo fmt --all`. `reelin-pipette` (pipette de l'habillage, AppKit et GDI) est la seule crate où `unsafe` est permis : elle se vérifie aussi pour Mac et Windows depuis Linux (`cargo clippy -p reelin-pipette --target aarch64-apple-darwin`, puis `x86_64-pc-windows-msvc`).
- `cargo run -p reelin-app -- --demo` : coffres de démonstration neufs. `--reel` : le vrai coffre (à mot de passe) de ce poste. Options : `--tab journee|prospection|contacts|dossiers|ventes|achats|pilotage`, `--menu nouvelle-piste|coller|reglages|entreprises|exercice|catalogue|catalogue-tournage|catalogue-fiche|couts`, `--theme light`.
- Essai du vrai coffre contre un serveur local (données fictives, jamais le NAS) : `cargo build -p seamline-server`, puis `target/debug/seamline-server init --data /tmp/sl --org "Exemple Studio" --listen 127.0.0.1:8443` (donne le code d'invitation) et `run --data /tmp/sl --listen 127.0.0.1:8443` ; Reelin lancé avec `--reel` et un `HOME` (et `XDG_CONFIG_HOME`, `XDG_DATA_HOME`) à part.
- `outils/captures.sh` (Xvfb, ImageMagick, mesa-vulkan-drivers ; paquets GPUI comme la CI de Cleis) : captures dans `target/captures/`.
- Versions au bureau (par défaut depuis le 15/12) : `outils/local/lancer-version.ps1 -Sha <sha complet>` sur le PC (copier d'abord `version.ps1`, `suivi.ps1`, `lancer-version.ps1` et `mac-live.sh` dans `C:\MATV_LOCAL\_Interne\Reelin\ci\scripts`) : la version tourne hors de la session SSH et **sa progression reste affichée en direct** (demande du 18/12) dans une fenêtre du bureau du PC (`suivi.ps1`, tâche planifiée interactive « Reelin, version », journal `ci\versions\version-en-cours.log`) et dans une fenêtre Terminal de l'iMac (`mac-live.sh`, repris de Cleis) ; elle lance `outils/local/version.ps1 -Sha <sha complet>` (Windows ; en même temps Mac Apple silicon sur l'iMac par `outils/local/mac-version.sh`, compilation croisée), fichiers et `SHA256SUMS` dans `C:\MATV_LOCAL\_Interne\Reelin\ci\versions\vX.Y.Z` ; la session les récupère (dossier relié) et vérifie `SHA256SUMS`. La session ne peut pas créer de version sur GitHub (403 « not permitted for this session type » ; jusqu'à la 0.7.0, les brouillons venaient du workflow `Release`) : depuis le 18/12, le compte du `gh` du PC a l'écriture sur ce dépôt et crée le brouillon, comme pour Cleis (`gh release create vX.Y.Z -R Alunites/Reelin --draft --target <sha> --title "Reelin X.Y.Z" --notes-file … <les trois fichiers>`, lancé dans `ci\versions\vX.Y.Z`). Durées du 18/12 (0.7.1, tout recompilé après le passage à Seamline 0.5.4) : Windows 7 min, Mac Apple silicon 95 min sur l'iMac (compilation croisée, iMac chargé par d'autres builds). L'image Apple silicon s'ouvre une première fois sur un Mac ARM avant publication. Accès au PC : SSH de la machine virtuelle de l'app Claude (clé des builds), compilation et captures dans WSL (`/root/build/reelin`, environ 35 s après une modification).
- Versions sur GitHub (secours) : workflow `Release` lancé à la main (`gh workflow run release.yml`) : image disque Mac (Apple silicon) et `.exe` Windows dans une version GitHub en **brouillon**, que le propriétaire publie ; les apps installées la proposent alors. Le workflow `Version` ne fait que des « Artifacts » d'essai. `outils/mac.sh` construit sur un Mac (app sans avertissement de Gatekeeper).
- Première construction complète dans la session : une quarantaine de minutes (2 cœurs). Le disque se remplit vite (binaires de débogage) : `cargo clean -p reelin-app -p reelin-socle -p reelin-core` quand il manque de place.

## Prochaine étape

Fait le 12/12 (version 0.2.0) : facturation copiée dans le socle ; dossier ouvert en partant du client ; fiche de piste au centre (à faire, échéance, message, coordonnées, suivi) ; import et export Excel ou CSV ; menu du Mac ; mises à jour dans l'app.

Fait le 13/12 (version 0.3.0, décision privée D-38 : tout ce qui est commun vient de Cleis) :
- Réglages = page Réglages de Cleis en mode Reelin (`settings::reelin_page`, sans remplissage, agenda, bibliothèque, logo, raccourcis du coffre) + page Prospection (`screens/reglages.rs`) ; carte Mises à jour dans Général ; menu À propos.
- Un seul coffre : celui de la session Cleis (`facturation::ouvrir`). Fiches Reelin en sortes `r.…` (`store.rs`) ; personnes et sociétés en contacts de Cleis (`contacts.rs`, dossier « Prospection », étiquettes) ; fiches compagnes `r.person` et `r.company` pour ce que Cleis n'a pas.
- Onglet Contacts = écran Contacts de Cleis ; un dossier ouvert rend la société cliente et la passe, avec ses personnes, au dossier partagé.
- Commandes fournisseurs (`reelin-socle/src/commandes.rs`, sorte `r.order`, onglet Commandes du dossier) : numéro BC-AAAA-NNNN, étapes, rapprochement avec la facture d'achat, coûts engagés.

Fait le 13/12 (version 0.4.0, décisions privées D-40 et D-41, maquettes validées) :
- Onglets : Ma journée, Prospection, Contacts, Dossiers, Pilotage. Ventes et Achats entrent dans Dossiers, en listes de la colonne de gauche (`Liste` dans `screens/billing.rs`) : côté client (droit Facturation) et côté fournisseurs.
- Liste des dossiers : colonne N°, tri par colonne (`BillingUi.tri`), bouton « Créer un dossier » à gauche de la recherche et ligne sous le tableau ; plus de bouton dans la barre du haut.
- Page du dossier : numéro en tête, cartes des pièces à créer (devis, commande, achat, note de frais prévue, facture) ; étape Appel d'offres à la création ; fenêtres déplaçables par leur barre de titre.
- Pilotage (`reelin-app/src/pilotage.rs`, `screens/pilotage.rs`) : exercice (début réglable, 1er novembre par défaut), quadrimestres, facturé, en cours, probable (devis envoyés × probabilité), comparaison N-1, par marque, objectifs par quadrimestre réglés dans la page Prospection des Réglages (droit Facturation).

Fait le 14/12 (version 0.4.1) : sortie des Réglages par les onglets corrigée ; familles repliables dans la colonne de Dossiers ; logo et icône de l'app (`crates/reelin-app/assets`, `packaging/`, `build.rs` pour Windows).

Fait le 14/12 (version 0.5.0, décisions privées D-43 et D-44) : Tarifs et coûts devient le catalogue, sous-page de Dossiers avec sa propre colonne (`screens/bill_catalogue.rs`) : « ‹ Dossiers », dossiers et sous-dossiers d'activités, Archivées, puis Coût des personnes (`View::Costs`) et Entreprise et mentions. Liste avec recherche, tri, prix et coûts modifiables sur place, sélection et actions en lot (déplacer, prix en %, archiver) ; fiche de l'activité (unité, prix, coût et marge, section, texte du devis, marques, historique des prix). Données : sorte `r.catalog` (`catalogue.rs`), une fiche par espace de facturation, annulable par Ctrl+Z ; les activités restent celles de `brates`. Jeu d'essai du catalogue en français.

Fait le 14/12 au soir : barre du haut, onglet actif peint après la scène (plus de trait dessous) ; logo et entreprise recalés (la barre de titre laisse déjà la place des boutons de fenêtre).

Fait le 14/12 (version 0.6.0, décision privée D-50, maquettes validées) :
- Catalogue : clic droit sur un dossier (`BillTarget::CatDossier`, `menu_dossier`) : renommer dans la colonne, sous-dossier, activité, monter, descendre, archiver, supprimer. Les menus du clic droit de Cleis sont maintenant dessinés dans Reelin (`ctx::outside` et `ctx::render` dans `facturation.rs`).
- Validation explicite des cases du catalogue et du coût des personnes (`a_valider`, `a_valider_case`) : Entrée ou ✓ enregistre, Échap ou ✕ annule, quitter la case n'enregistre rien ; prix modifié : ancien et nouveau prix, marge, devis en cours qui gardent l'ancien prix.
- Glisser des activités (la sélection, ou la ligne) vers un dossier de la colonne (`ActivitesGlissees`).
- Fiche d'activité : FR ou EN (nom et texte du devis en anglais, `Fiche.nom_en`, `texte_en`, le français repris s'ils sont vides) ; « Coût selon » : le coût du métier ou d'une personne qui le fait, pour simuler la marge.
- Coût des personnes (`screens/bill_couts.rs`, `couts.rs`, sorte `r.costs` dans l'espace des administrateurs) : statut, base, coefficients employeur ; le coût par jour des fiches de Cleis (`bcosts`) en est tiré.

Fait le 14/12 au soir (version 0.6.1, décisions privées D-47, D-48) :
- Bac à sable : badge TEST et nom en haut à gauche (un clic ouvre Réglages › Entreprises et connexions ; le menu d'entreprise n'apparaîtra qu'à partir de deux entreprises) (contour du plateau à la couleur d'accent, comme partout : cadre jaune retiré le 16/12), organisation d'essai nommée « Bac à sable ».
- Jeu d'essai recalé à chaque ouverture (`reelin_core::demo::rafraichir`, `Reglages.jour_essai`) : échéances décalées à la date du jour, pistes du premier membre fictif passées à qui utilise l'app.
- Réglages › Entreprises et connexions (`screens/reglages.rs`, `ENTREPRISES`) : bac à sable (données, numérotation, connexions et leur mode, réinitialisation), ajout d'une entreprise (prévu), circuit des versions Stable ou Bêta (`store::lire_canal_beta`, pré-versions de GitHub).
- « Cleis » remplacé par « Reelin » dans les textes de l'app (`i18n/fr.json`), sauf le serveur ; Sécurité, Comptes et Synchro du coffre personnel masqués ; vrai nom de l'ordinateur, appareils fictifs retirés.

Fait le 15/12 (version 0.6.2) :
- Réglages de Reelin en pages : Mon profil, Prospection (client dormant en mois), Marques, Exercice et numérotation (début d'exercice par mois, objectifs par quadrimestre en € HT, premier numéro de dossier), Entreprises et connexions.
- Liste des dossiers : colonne Marque (`BillingUi.marque_dossier`, donnée par Reelin), périodes comptées depuis le début d'exercice en quadrimestres (`Period::range_depuis`, `reelin::debut_exercice`), colonnes déplaçables en glissant leurs titres (`reelin::ordre_colonnes`, fichier `colonnes-dossiers.txt` du poste).
- Dossier : « Changer de responsable » affiche la liste des membres.
- Catalogue : supprimer une activité jamais employée (`catalogue::utilisee`) ; sinon l'archiver.
- Jeu d'essai de la facturation en français (titres des projets, lignes, paiements, achats) ; projets d'exemple rattachés à une marque dans le bac à sable ; démonstration (`--demo`) toujours sur un coffre neuf.

Fait le 15/12 (version 0.7.0, décision privée D-55) :
- Passage sur Seamline `v0.5.0` et Cleis 0.4.8 (socle fusionné, contacts sans type, métiers ; plus de correctif de Cleis).
- Deux entreprises sur un poste (`entreprise.rs`, fichier `entreprise.txt`) : le bac à sable (coffre au mot de passe fixe) et le vrai coffre (`reelin.cleis`, à mot de passe), qui rejoint l'organisation par l'accueil de Cleis (adresse du serveur, code d'invitation). Changer d'entreprise relance Reelin (Réglages › Entreprises et connexions ; badge en haut à gauche quand le coffre est fermé). Le bac à sable ne reçoit jamais les clés d'une vraie organisation.
- Vrai coffre : accueil et ouverture de Cleis dessinés dans la scène (`CleisApp::embedded`, sans seconde barre de titre), dialogues de la session posés par Reelin (`main::reelin_dialogs` : clé de récupération, organisation, dossiers, PIN), rien d'inventé (ni jeu d'essai, ni marques) ; prénom pris du compte de l'organisation.
- Dans une organisation : fiches de Reelin dans l'espace « Reelin » et contacts de prospection dans « Prospection », espaces marqués `app = "reelin"` (Cleis ne les montre pas), donnés d'abord à qui les crée (`reelin_espace_org`) ; numéro de dossier tiré du compteur du serveur (`/v1/counter`, nom `dossier`, plancher : premier numéro ou plus haut + 1 ; sans réponse, pas de dossier) ; table des projets faite si l'organisation n'en a pas (`reelin_table_projets`).

Fait le 18/12 (version 0.7.2, décision privée D-60, codé sans maquette à la demande du propriétaire) :
- Plusieurs entreprises sur un poste : un vrai coffre par entreprise (`reelin.cleis` pour la première, `reelin-<id>.cleis` ensuite ; `entreprise.rs`, `entreprise.txt` vaut `essai`, `reel` ou `reel:<id>`), chacun rejoint à son organisation par l'accueil habituel (une entreprise hébergée : `adresse:8443/o/<nom>`). Un coffre par entreprise et non plusieurs organisations dans un coffre : les fiches `r.…` ne disent pas de quelle organisation elles viennent (`Vault::reelin` lit tout le coffre), elles se mêleraient. « Ajouter une organisation » de la page Réglages de Cleis est donc masqué dans Reelin.
- Registre `entreprises.json` (dossier de réglages du poste) : nom et serveur notés à chaque ouverture, marque « essai » (badge TEST) posée dans Réglages › Entreprises et connexions. Ce n'est pas encore le repère du serveur (`org-add --test`, à venir dans Seamline).
- Barre de titre : l'entreprise est un bouton bordé avec ▾, qui ouvre le menu d'entreprise (les entreprises du poste, le bac à sable, « Ajouter une entreprise… », « Entreprises et connexions »), aussi depuis l'accueil et l'écran d'ouverture. Changer d'entreprise relance Reelin. Capture : `--menu menu-entreprise`.
- Le bac à sable reste, en entrée du menu, tant que l'entreprise d'essai ne sait pas se remplir d'un jeu d'essai.

Fait le 18/12 au soir (version 0.7.3, retours du propriétaire notés dans la mémoire privée) :
- Catalogue et coût des personnes au centime (`billing::exact`) : 0,66 € ne s'affiche plus 1 €, et revalider une case n'enregistre plus le montant arrondi ; le coût se modifie dans une case bordée, comme le prix.
- Bouton PDF : « Enregistrer sous » (le PDF n'est plus gardé en mémoire hors des essais) ; les messages de la facturation du socle (`Session::toast`) s'affichent dans Reelin.
- Voyant de connexion au serveur dans la barre de titre (`screens::main::sync_status` de Cleis), vraies entreprises seulement.
- Onglets du haut déplaçables en les glissant, ordre gardé sur le poste (`onglets.txt`).
- Entreprise d'essai (bac à sable ou entreprise marquée « essai ») : PDF titrés « … · ESSAI » avec la mention « Document d'essai, sans valeur », envoi par e-mail refusé (`Session::essai`).
- Devis, maquette « EditeurDevis » (aperçu) : Édition, Côte à côte (par défaut) et Aperçu ; la page est dessinée à partir des mêmes opérations que le PDF (`reelin_docs::facture::pages`, `screens/bill_apercu.rs`), à jour à chaque modification ; prévision et mentions sous la page en Côte à côte. Colonnes du tableau du PDF élargies (le « — » de la remise recouvrait les totaux). Captures : `--menu devis-ouvert`, `--menu devis-apercu`.

Fait le 19/12 dans la nuit (version 0.7.4, maquettes « Habillage » et « PdfDevis ») :
- Lignes du devis et de la facture : glisser-déposer par la poignée (`LigneGlissee`), Alt+↑ / Alt+↓ (ou Ctrl) pour monter ou descendre la ligne, la saisie suit (`bill_line_move_to`, `bill_line_key`).
- Habillage des documents : Réglages › Habillage des marques (`screens/habillage.rs`, `habillage.rs`), aussi par « Habillage des marques » du catalogue : pour « Par défaut » (Alunites, documents sans marque, CGV par défaut) et chaque marque, logo (PNG ou JPEG), couleur, mention, pied de page, CGV (celles d'Alunites ou propres), polices (rangées, licence vérifiée par `fsType`, pas encore utilisées par le PDF), aperçu d'un devis d'exemple. Fichiers dans la nouvelle sorte `r.asset` (un par emplacement, base64, 4 Mo au plus) ; `habillage` sur `r.brand` et `r.settings`. Aucune fonction nouvelle de Seamline : il accepte déjà toute sorte `r.…`.
- PDF et aperçu (`reelin_docs::facture::EnTete`) : logo et mention en haut à gauche, dossier et responsable sous les dates, filet et titres des sections à la couleur de la marque, émetteur et client côte à côte, pied de page sur chaque page (mention, pied, ligne légale avec forme et capital), CGV imprimées à la suite. Images dans le PDF (`Picture`, PNG décodé par `png`, JPEG tel quel, transparence en `SMask`). Forme juridique et capital dans Entreprise et mentions (`bset`, ajout seulement). Reelin donne l'habillage de chaque dossier à la facturation (`BillingUi.habillages`) quand les fiches changent.
- Captures : `--menu habillage-page`, `--menu habillage-essai` (logo fictif dessiné par le code).

Fait le 19/12 (version 0.7.5, retours du propriétaire notés dans la mémoire privée, D-65) :
- Dossier sans serveur (bac à sable) : numéro après le plus haut de toute la facturation (`reelin_new_dossier`), plus de 6000 en double ; capture `--menu deux-dossiers`.
- Adresse d'une entreprise hébergée : ponctuation finale retirée, nom invalide après `/o/` refusé avec un message (`org::adresse`) au lieu de joindre l'organisation principale.
- Réglages › Facturation › Envoi : compte sur une ligne, texte en info-bulle, bouton « Réglages › Boîte mail » (le compte d'envoi est la boîte mail de l'organisation) ; capture `--menu reglages-facturation` (bas de la page).
- Devis ouvert en Édition (`BillingUi.cote_a_cote`) ; capture `--menu devis-cote`. « Côté client » et « Côté fournisseurs » repliés par défaut (clés `bill-client+`, `bill-fourn+` : présentes = ouvertes).
- « Changer de marque… » dans le menu d'un dossier (`Menu::ProjectBrand`, `BillingUi.reelin_marque`, `ReelinApp::changer_marque_dossier`).
- D-65 : la section d'une activité dans un devis est son dossier (ou sous-dossier) du catalogue (`Catalogue::section_de`) ; la section retient son dossier (`Line.origine`, ajout au format `bquote`, vide omis) et s'y range même renommée (`facturation::ranger_activite`) ; champ « Section du devis » retiré de la fiche.
- Catalogue : sous-dossiers dépliables par un chevron (un niveau ; `cat-ouvert:<id>` dans `folded_sections`).
- Habillage : logo et polices glissés depuis le système (`habillage_glisses`) ; pipette (`reelin-pipette` : loupe du système sur Mac, couleur sous la souris sur Windows, Entrée pour prendre).
- Onglets du haut : trait d'insertion pendant le glisser, extrémités comprises (`zone_onglet`, `Onglet::inserer`).

Fait le 21/12 (version 0.7.6, maquettes du 19/12 validées le 19/12 par « lance le code », D-70) :
- Éditeur de devis (maquette « DevisEditeur2 ») : sous-sections (`Line.sous`), lignes en retrait sous leur section, sous-totaux (`facturation::sous_total`), descriptif sous une ligne ou un titre (`Line.texte`, repris du catalogue ; clic droit « Ajouter un descriptif »), ligne offerte (`offert`), section en option hors total (`option`), saut de page (`saut`), total seul (`total_seul`), sans sous-total, remise sur une section (`discount` du titre) et remise commerciale du devis (`Quote.remise`), objet et introduction (`Quote.objet`, `introduction`) ; panneau de la section à droite (clic sur un titre) ; section repliable dans l'éditeur ; une section glissée ou déplacée (Alt+↑/↓) emmène ses lignes et se pose avant ou après le bloc visé (`facturation::deplacer`). Tout passe par `facturation::effectives` (options retirées, remises en lignes négatives par taux) : totaux, PDF, Factur-X et facture de solde. Captures : `--menu devis-section`, `devis-apercu2` (seconde page).
- Arrondi des lignes négatives corrigé (`Line::amount` : « + 500 » puis division vers zéro comptait − 279,99 pour − 280,00) ; un avoir annule maintenant exactement sa facture ; caractérisation refigée (`REELIN_FIGER=1`).
- Mentions légales (maquette « PdfMentions ») : RCS (ville du greffe, `Settings.rcs`, Entreprise et mentions), « Superficiel est une marque d'Example Studio SAS » sous le logo (`bill_docs::marque_de`), forme et capital dans le bloc Émetteur, RCS après le SIREN et dans la ligne légale.
- Colonne Dossiers (maquette « ColonneDossiers ») : familles repliées avec une pastille (« 1 en retard », « 1 à payer ») et le détail au survol.
- Catalogue (maquette « CatalogueGardeFous ») : code donné à la création (`Catalogue::code_suivant` : le préfixe déjà employé dans le dossier, sinon trois lettres du dossier), « Elle existe peut-être déjà » dans la fiche d'une activité jamais employée (`catalogue::ressemblantes`), « Sous le coût » ; capture `--menu catalogue-garde-fous`.
- Pas encore : modèle et « fiche projet » de l'en-tête du devis, descriptif sur plusieurs lignes (la case est d'une ligne), nom commercial de la marque dans le Factur-X.

Fait le 21/12 (version 0.7.7, maquettes « CatalogueImport » et « CatalogueExport » validées le 21/12, décisions locales L-01 à L-08) :
- Catalogue, Importer, exporter (`View::CatEchange`, `screens/bill_cat_echange.rs`) : export JSON complet, Excel ou CSV (`catalogue_fichiers.rs`) ; import qui montre ajouts, modifications (ancien et nouveau prix, coût), inchangées, absentes, dossiers à créer et lignes refusées, chaque ligne cochable (sous le coût : décochée), puis écrit en un seul Ctrl+Z (`reelin_core::catalogue_echange` : `exporter`, `planifier`, `appliquer`). Correspondance par le code ; dossiers retrouvés par leur chemin ; historique des prix tenu ; rien n'est supprimé. Captures : `--menu catalogue-export`, `catalogue-import`.
- Codes gérés par Reelin seul (D-74) : case du code en lecture seule (liste et fiche), « N sans code · Donner les codes » (`Catalogue::donner_codes` : codes absents, hors règle ou en double), une copie reçoit un nouveau code.
- Ligne d'activité d'un devis : nom et prix du catalogue figés (D-72, L-01) ; quantité, remise et descriptif restent modifiables.
- Cases à valider du catalogue : ✓ et ✕ flottent à droite de la case au lieu de prendre sa largeur (le texte tapé dans la case Coût ne se voyait pas).

Fait le 21/12 au soir (décisions locales L-10, L-11 ; étude `memoire/etude-cleis-0.5.7.md`) : passage sur Seamline `v0.5.9` et les crates de Cleis 0.5.7 (`580ad22`) ; `[patch.crates-io]` de `sspi` repris de Seamline (un patch ne passe pas aux dépendants). Socle : calendriers de la boîte partagée retirés (correctif `bd8297d` de Cleis), champs nouveaux remplis (`State.here_since`, `moved_in`, `SpaceInfo.library`, `Device.forgotten`, `FolderLink.from`). L'app ne change pas encore : prochaine étape, la couche de connexion de Reelin (organisation en mémoire, rien sur le poste, verrouillage de Cleis), puis retrait de ce qui vient de Cleis et ne sert pas. Sur le Mac, `nas::tests::openssh_plain_install` échoue dès que `seamline-server` est construit (il attend un processeur x86_64) : module de Cleis à retirer.

Fait le 21/12 au soir (étapes 1 et 2 de `memoire/plan-connexion.md`, go du propriétaire) : l'organisation hors du disque. Une organisation jointe par un serveur vit en mémoire (`Vault::set_volatile` au premier tour, tirage paresseux `lazy_blobs`, morceaux des justificatifs lus à leur ouverture : `org::morceaux_absents`, `lire_morceaux`) ; un poste qui la tient dans son fichier (Reelin 0.7.7) envoie ce qui manque, l'efface du fichier et la relit (`hors_disque` : `avant`, `apres`, `injoignable`, état dans `Session::hors_disque`, sans carte tant que la maquette « PassageServeur » n'est pas validée) ; serveur injoignable : rien n'est effacé. Le code de l'organisation n'est plus demandé d'après ce que le poste savait (le serveur le demande, `pin_required`). Raisons des refus du serveur (Seamline 0.5.8) écrites dans le terminal. Essai contre un vrai serveur : `crates/reelin-socle/tests/hors_disque.rs`. Maquettes à valider sur le canevas : « ServeurInjoignable », « DeverrouillageOnglets », « PassageServeur ». Les essais `opening::` du socle attendent le trousseau du Mac (fenêtre d'autorisation) : `cargo test -p reelin-socle --lib -- --skip opening::` sur le Mac.

Suite :
1. Maquettes validées, à coder : accords-cadres, modes de calcul et options des activités, déplacement guidé, devise et régime de TVA, notes de frais, Mon profil, Pilotage, Administration. Maquettes en attente : saisie au clavier avec suggestions dans le devis ; modèles de devis, habillage par marque, éditeur de devis et PDF. Puis PDF de la commande et coûts engagés dans les marges ; langue du devis (prend `nom_en`, `texte_en`) ; import de la paie (coefficient mesuré).
2. Branchement : fait pour la session, les espaces Reelin et Prospection, le compteur des dossiers. Numéros des factures, avoirs, devis et commandes par le compteur du serveur, avec la clé de reprise de Seamline 0.5.1 (réponse perdue ou deux postes : même numéro, aucun trou) : faits sur la branche `refacto/independance`. Entreprise d'essai sur le serveur : Seamline prêt (S-08), rejointe par l'accueil actuel ; l'ajout d'une entreprise dans Réglages › Entreprises et connexions attend sa maquette. Restent : espace des coûts, robot.
3. Rôles et droits (D-28) : page Administration, onglets et actions par rôle, données par espace.
4. Retrait du socle de ce qui ne sert pas (coffre de mots de passe, bibliothèque, agenda) ; jeu fictif de la facturation en français.
5. Retours du propriétaire rangés par onglet dans la mémoire privée.
