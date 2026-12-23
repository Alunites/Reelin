//! L'état de l'app, le cadre (barre du haut, onglets, scène) et les actions communes.

use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Entity, SharedString, Subscription, Window, div, px};
use reelin_core::{Base, Refus, rules};
use reelin_socle::billing::VersCleis;
use reelin_socle::theme::*;
use reelin_socle::ui::{self, BtnKind, NoDrag, W_MEDIUM};

#[derive(Clone, Debug, Default)]
pub struct Ouverture {
    pub demo: bool,
    pub onglet: Option<String>,
    pub selection: Option<String>,
    pub menu: Option<String>,
    /// Thème imposé par la ligne de commande (captures) ; sinon celui des Réglages.
    pub theme: Option<reelin_socle::theme::Mode>,
    /// L'entreprise imposée (`--reel` : le vrai coffre, pour les essais) ; sinon celle choisie
    /// la dernière fois sur ce poste.
    pub lieu: Option<crate::entreprise::Lieu>,
    /// Essai de l'export complet (`--exporter FICHIER`) : bac à sable seulement, puis l'app se
    /// ferme.
    pub exporter: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Onglet {
    Journee,
    Prospection,
    Contacts,
    Dossiers,
    Pilotage,
}

impl Onglet {
    /// Cinq onglets (D-41) : Ventes et Achats sont dans la colonne de gauche de Dossiers.
    pub const TOUS: [Onglet; 5] = [
        Onglet::Journee,
        Onglet::Prospection,
        Onglet::Contacts,
        Onglet::Dossiers,
        Onglet::Pilotage,
    ];
    pub fn libelle(self) -> &'static str {
        match self {
            Onglet::Journee => "Ma journée",
            Onglet::Prospection => "Prospection",
            Onglet::Contacts => "Contacts",
            Onglet::Dossiers => "Dossiers",
            Onglet::Pilotage => "Pilotage",
        }
    }
    /// Le mot gardé dans `onglets.txt`.
    pub fn cle(self) -> &'static str {
        match self {
            Onglet::Journee => "journee",
            Onglet::Prospection => "prospection",
            Onglet::Contacts => "contacts",
            Onglet::Dossiers => "dossiers",
            Onglet::Pilotage => "pilotage",
        }
    }

    /// L'ordre des onglets relu sur ce poste : ceux qui manquent à la fin, dans l'ordre habituel.
    pub fn ordre(lu: &str) -> Vec<Onglet> {
        let mut v: Vec<Onglet> = vec![];
        for o in lu.split(',').filter_map(|m| Onglet::depuis(m.trim())) {
            if !v.contains(&o) {
                v.push(o);
            }
        }
        for o in Onglet::TOUS {
            if !v.contains(&o) {
                v.push(o);
            }
        }
        v
    }

    /// L'onglet glissé, posé avant `avant` (`None` : à la fin).
    pub fn inserer(ordre: &[Onglet], glisse: Onglet, avant: Option<Onglet>) -> Vec<Onglet> {
        let mut v: Vec<Onglet> = ordre.iter().copied().filter(|o| *o != glisse).collect();
        let i = avant
            .and_then(|a| v.iter().position(|o| *o == a))
            .unwrap_or(v.len());
        v.insert(i, glisse);
        v
    }

    pub fn depuis(s: &str) -> Option<Onglet> {
        Some(match s {
            "journee" => Onglet::Journee,
            "prospection" => Onglet::Prospection,
            "contacts" => Onglet::Contacts,
            "dossiers" => Onglet::Dossiers,
            // Anciens onglets : leurs listes sont dans Dossiers.
            "ventes" | "achats" => Onglet::Dossiers,
            "pilotage" => Onglet::Pilotage,
            _ => return None,
        })
    }
}

/// Filtre de la colonne de gauche de Ma journée.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FiltreJour {
    Tout,
    Pistes,
    Dossiers,
    Retard,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FiltrePistes {
    /// Ses objectifs et ce qu'il y a à faire aujourd'hui.
    MonTableau,
    /// Les recherches de l'IA.
    Trouver,
    Equipe,
    /// Les ajouts d'une IA (un lot), à vérifier.
    Ajouts(String),
    Toutes,
    Miennes,
    Marque(String),
    /// Ouvertes sans date : à répartir.
    Reserve,
    /// Remplies par une IA ou un import, à relire.
    AVerifier,
    Dormants,
    Opposees,
}

/// La fiche d'une piste ouverte au centre : ce qui se modifie en place.
pub struct Fiche {
    pub piste: String,
    /// Ce que ses cases montraient à l'ouverture : seul ce que la personne a changé est écrit.
    lu: Lu,
    _subs: Vec<Subscription>,
    pub action: Entity<InputState>,
    pub echeance: Entity<InputState>,
    pub poste: Entity<InputState>,
    pub email: Entity<InputState>,
    pub telephone: Entity<InputState>,
    pub linkedin: Entity<InputState>,
}

/// Les cases d'une fiche, telles que le coffre les donne.
#[derive(Clone, Debug, Default, PartialEq)]
struct Lu {
    message: String,
    action: String,
    echeance: String,
    poste: String,
    email: String,
    telephone: String,
    linkedin: String,
}

impl Lu {
    fn de(l: &reelin_core::Piste, p: &reelin_core::Personne) -> Self {
        Lu {
            message: l.message.clone(),
            action: l.action.clone(),
            echeance: l.echeance.as_deref().map(date_fr).unwrap_or_default(),
            poste: p.poste.clone(),
            email: p.email.clone(),
            telephone: p.telephone.clone(),
            linkedin: p.linkedin.clone(),
        }
    }
}

/// `AAAA-MM-JJ` → `JJ/MM/AAAA`.
pub fn date_fr(d: &str) -> String {
    let p: Vec<&str> = d.split('-').collect();
    if p.len() == 3 {
        format!("{}/{}/{}", p[2], p[1], p[0])
    } else {
        d.to_owned()
    }
}

/// `JJ/MM/AAAA`, `JJ/MM` (année en cours) ou `AAAA-MM-JJ` → `AAAA-MM-JJ`.
pub fn lire_date(s: &str, annee: i64) -> Option<String> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let (y, m, d) = if s.contains('-') {
        let p: Vec<&str> = s.split('-').collect();
        (
            p.first()?.parse::<i64>().ok()?,
            p.get(1)?.parse::<u32>().ok()?,
            p.get(2)?.parse::<u32>().ok()?,
        )
    } else {
        let p: Vec<&str> = s.split(['/', '.']).collect();
        let y = match p.get(2) {
            Some(y) if y.len() == 2 => 2000 + y.parse::<i64>().ok()?,
            Some(y) => y.parse().ok()?,
            None => annee,
        };
        (y, p.get(1)?.parse().ok()?, p.first()?.parse().ok()?)
    };
    let txt = format!("{y:04}-{m:02}-{d:02}");
    let j = reelin_core::rules::jours(&txt)?;
    (reelin_core::rules::jour_de(j * 86_400_000) == txt).then_some(txt)
}

/// Le client d'un dossier : connu de la facturation, ou société de la prospection.
#[derive(Clone, Debug, PartialEq)]
pub enum ChoixClient {
    Facturation(cleis_core::ContactId, String),
    Prospection(String),
}

impl ChoixClient {
    pub fn nom(&self) -> &str {
        match self {
            ChoixClient::Facturation(_, n) | ChoixClient::Prospection(n) => n,
        }
    }
}

/// Les champs d'une boîte de dialogue ouverte.
pub enum Dialogue {
    NouvellePiste {
        champs: Vec<(&'static str, Entity<InputState>)>,
        marque: Option<String>,
        erreur: Option<String>,
    },
    NouveauDossier {
        /// Recherche du client (clients de la facturation et sociétés de la prospection).
        recherche: Entity<InputState>,
        client: Option<ChoixClient>,
        titre: Entity<InputState>,
        marque: Option<String>,
        /// Avant-vente, appel d'offres ou en production (D-40, D-41).
        etape: reelin_core::Etape,
        piste: Option<String>,
        erreur: Option<String>,
    },
    /// Un objectif, fixé ou ajusté, ou les critères d'une recherche.
    Objectif(Box<crate::screens::objectifs::ObjectifUi>),
    /// Un fichier ou un bloc collé, relu avant d'entrer.
    Import(Box<crate::screens::importer::ImportUi>),
    Reglages {
        premier: Entity<InputState>,
        dormant: Entity<InputState>,
        moi: Entity<InputState>,
        marques: Vec<(String, Entity<InputState>)>,
        nouvelle: Entity<InputState>,
        /// Mois de début d'exercice (1 à 12) et objectifs des trois quadrimestres, en euros.
        debut: Entity<InputState>,
        objectifs: [Entity<InputState>; 3],
        erreur: Option<String>,
        /// Confirmation de la réinitialisation des données de test affichée.
        reinit: bool,
    },
    /// Une organisation ajoutée (maquette « OrganisationRejointe ») : l'ouvrir maintenant ou plus
    /// tard.
    Rejointe {
        id: String,
        nom: String,
        /// Le mot de passe de ce poste l'ouvrira ; sinon il se choisit au redémarrage.
        habituel: bool,
    },
}

pub struct ReelinApp {
    pub base: Base,
    /// Démonstration : coffre neuf et jetable.
    pub demo: bool,
    /// L'entreprise ouverte : bac à sable ou vrai coffre (D-55).
    pub lieu: crate::entreprise::Lieu,
    /// Le vrai coffre ouvert (vide : le premier ; D-60), et sa fiche du registre (nom, serveur,
    /// marque « essai »), lue au démarrage.
    pub coffre: String,
    pub fiche_entreprise: crate::entreprise::Fiche,
    /// Les fiches de Reelin lues du coffre ouvert.
    pub charge: bool,
    /// Essai de l'export complet demandé au lancement (D-57, étape 11).
    pub exporter: Option<String>,
    /// La dernière relecture du coffre (synchronisation) prise en compte.
    pub relectures: u64,
    /// Pour ne relire les contacts de Cleis que lorsqu'ils changent.
    pub empreinte_contacts: (usize, i64),
    pub onglet: Onglet,
    pub aujourdhui: String,
    pub annee: i64,
    // Ma journée
    pub filtre_jour: FiltreJour,
    // Prospection
    pub filtre_pistes: FiltrePistes,
    pub colonnes: bool,
    pub piste: Option<String>,
    pub recherche: Entity<InputState>,
    pub message: Option<(String, Entity<TextareaState>)>,
    /// Les champs modifiables de la fiche ouverte au centre.
    pub fiche: Option<Fiche>,
    pub note: Entity<InputState>,
    /// Les demandes faites aux IA, et les recherches montrées (L-17).
    pub ia: crate::ia::Etat,
    pub trouver: crate::screens::trouver::Etat,
    /// Ce que l'application d'IA de la personne vient d'ajouter (un lot), et sa porte.
    pub ajouts_ia: Option<String>,
    pub pont: Option<crate::pont::Pont>,
    /// Réglages › Consignes et règles, et une IA en cours de réglage.
    pub regles_ui: Option<crate::screens::reglages_ia::ReglesUi>,
    pub ia_ui: Option<crate::screens::reglages_ia::IaUi>,
    // Dossiers
    pub dialogue: Option<Dialogue>,
    pub toast: Option<String>,
    pub erreur_store: Option<String>,
    /// Une version plus récente publiée (mises à jour comme dans Cleis).
    pub mise_a_jour: Option<reelin_socle::update::Release>,
    pub maj_en_cours: bool,
    /// La facturation (socle repris de Cleis).
    pub cleis: Option<Entity<reelin_socle::app::SocleApp>>,
    /// Fenêtre déplacée à la souris (D-41) : décalage depuis le centre, et point de départ du
    /// geste en cours.
    pub dlg_decalage: (f32, f32),
    /// Pilotage : période (0 l'exercice, 1 à 3 un quadrimestre) et comparaison à N-1.
    pub pilotage_periode: u8,
    pub pilotage_n1: bool,
    pub dlg_geste: Option<(f32, f32)>,
    /// Réglages ouverts (page Réglages de Cleis, D-38) : l'état de la rubrique Prospection.
    pub reglages: Option<Dialogue>,
    /// Le menu d'entreprise de la barre de titre (D-60), et l'instant où il s'est fermé (le clic
    /// qui le ferme ne le rouvre pas).
    pub menu_entreprise: bool,
    pub menu_ferme: Option<std::time::Instant>,
    /// L'ordre des onglets du haut, changé en les glissant (comme dans Cleis), gardé sur ce poste.
    pub ordre_onglets: Vec<Onglet>,
    /// Serveur injoignable : la carte se redessine chaque seconde (compte à rebours).
    pub tic: bool,
    /// Réglages › Habillage des marques (19/12/2026), et ce que la facturation en a reçu.
    pub habillage_ui: Option<crate::habillage::HabillageUi>,
    pub habillage_cache: crate::habillage::Cache,
    pub _subs: Vec<Subscription>,
}

/// Le nom d'une organisation du registre ; « Nouvelle organisation » tant qu'elle n'a pas été
/// ouverte.
pub fn nom_fiche(f: &crate::entreprise::Fiche) -> String {
    if f.nom.trim().is_empty() {
        "Nouvelle organisation".into()
    } else {
        f.nom.clone()
    }
}

/// Instant présent en millisecondes.
pub fn maintenant() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

impl ReelinApp {
    pub fn new(o: Ouverture, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut base = Base {
            moi: crate::store::lire_moi().unwrap_or_else(|| "Alex".into()),
            ..Default::default()
        };
        let mut erreur_store = None;
        let local = chrono::Local::now();
        let aujourdhui = local.format("%Y-%m-%d").to_string();
        let annee = aujourdhui[..4].parse().unwrap_or(2026);
        let recherche = cx.new(|cx| InputState::new(window, cx).placeholder("Rechercher"));
        let note = cx.new(|cx| InputState::new(window, cx).placeholder("Noter un échange"));
        let mut subs = vec![];
        subs.push(
            cx.subscribe_in(&recherche, window, |_, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    cx.notify();
                }
            }),
        );
        subs.push(
            cx.subscribe_in(&note, window, |this, st, ev: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = ev {
                    let texte = st.read(cx).value().to_string();
                    if let Some(p) = this.piste.clone()
                        && !texte.trim().is_empty()
                    {
                        let r = this.base.noter_echange(&p, &texte, maintenant());
                        this.apres(r, cx);
                        st.update(cx, |s, cx| s.set_value("", window, cx));
                    }
                }
            }),
        );
        // Un seul coffre : celui de la session de Cleis (D-38). Bac à sable : le coffre d'essai,
        // jeu fictif écrit au premier lancement. Vrai coffre (D-55) : rien n'est lu avant son
        // ouverture par la personne (écran d'accueil ou d'ouverture de Cleis).
        let lieu = if o.demo {
            crate::entreprise::Lieu::Essai
        } else {
            o.lieu.unwrap_or_else(crate::entreprise::lire)
        };
        let ouvert = match lieu {
            crate::entreprise::Lieu::Essai => {
                crate::connexion::ouvrir_bac_a_sable(o.demo, o.theme, window, cx)
            }
            crate::entreprise::Lieu::Reel => {
                crate::connexion::ouvrir_entreprise(o.theme, window, cx)
            }
        };
        let cleis = match ouvert {
            Ok(c) => {
                // Un contact changé dans l'onglet Contacts (écran de Cleis) revient dans les
                // pistes ; le vrai coffre ouvert, ses fiches sont lues.
                subs.push(cx.observe(&c, |this, c, cx| {
                    if !this.charge && matches!(c.read(cx).phase, reelin_socle::app::Phase::Main(_))
                    {
                        this.charger_session(cx);
                    }
                    this.relire_fiches(cx);
                    if let reelin_socle::app::Phase::Main(s) = &c.read(cx).phase {
                        let e = crate::contacts::empreinte(&s.contacts);
                        if e != this.empreinte_contacts {
                            this.empreinte_contacts = e;
                            crate::contacts::relire(&mut this.base, &s.contacts);
                        }
                    }
                    cx.notify();
                }));
                Some(c)
            }
            Err(e) => {
                erreur_store = Some(format!("Coffre : {e}"));
                if lieu == crate::entreprise::Lieu::Essai {
                    reelin_core::demo::remplir(&mut base, maintenant());
                    base.prendre_a_ecrire();
                }
                None
            }
        };
        let empreinte_contacts = cleis
            .as_ref()
            .and_then(|c| match &c.read(cx).phase {
                reelin_socle::app::Phase::Main(s) => Some(crate::contacts::empreinte(&s.contacts)),
                _ => None,
            })
            .unwrap_or_default();
        let mut app = ReelinApp {
            base,
            demo: o.demo,
            lieu,
            coffre: crate::entreprise::coffre_actif(),
            fiche_entreprise: crate::entreprise::fiche(&crate::entreprise::coffre_actif()),
            charge: false,
            exporter: o.exporter.clone(),
            relectures: 0,
            empreinte_contacts,
            onglet: o
                .onglet
                .as_deref()
                .and_then(Onglet::depuis)
                .unwrap_or(Onglet::Journee),
            aujourdhui,
            annee,
            filtre_jour: FiltreJour::Tout,
            filtre_pistes: FiltrePistes::MonTableau,
            colonnes: true,
            piste: None,
            recherche,
            message: None,
            fiche: None,
            note,
            ia: Default::default(),
            trouver: Default::default(),
            ajouts_ia: None,
            pont: None,
            regles_ui: None,
            ia_ui: None,
            dialogue: None,
            toast: None,
            erreur_store,
            cleis,
            mise_a_jour: None,
            maj_en_cours: false,
            reglages: None,
            dlg_decalage: (0., 0.),
            pilotage_periode: 0,
            pilotage_n1: false,
            dlg_geste: None,
            menu_entreprise: false,
            menu_ferme: None,
            ordre_onglets: Onglet::ordre(&crate::store::lire_onglets()),
            tic: false,
            habillage_ui: None,
            habillage_cache: Default::default(),
            _subs: subs,
        };
        if let Some(c) = app.cleis.clone()
            && matches!(c.read(cx).phase, reelin_socle::app::Phase::Main(_))
        {
            app.charger_session(cx);
        }
        app.vue_facturation(cx);
        if !o.demo {
            app.verifier_versions(cx);
        }
        // Captures : une fiche ouverte d'office.
        match app.onglet {
            Onglet::Prospection | Onglet::Journee => {
                app.filtre_pistes = match o.menu.as_deref() {
                    Some("trouver") => FiltrePistes::Trouver,
                    Some("equipe") => FiltrePistes::Equipe,
                    Some("pistes") => FiltrePistes::Toutes,
                    _ => FiltrePistes::MonTableau,
                };
                let premiere = app
                    .base
                    .pistes
                    .values()
                    .filter(|l| l.statut == reelin_core::Statut::Connectee)
                    .min_by_key(|l| l.cree)
                    .map(|l| l.id.clone());
                let fiche = o.menu.as_deref() == Some("fiche");
                if let Some(p) = o.selection.clone().or(premiere.filter(|_| fiche)) {
                    app.ouvrir_piste(&p, window, cx);
                }
            }
            _ => {}
        }
        match o.menu.as_deref() {
            Some("nouvelle-piste") => app.dialogue_nouvelle_piste(window, cx),
            Some("coller") => app.dialogue_import(window, cx),
            Some("reglages") => app.dialogue_reglages(window, cx),
            Some("objectif") => app.dialogue_objectif(window, cx),
            Some("regles") => {
                app.ouvrir_page_reglages(crate::screens::reglages::REGLES, window, cx)
            }
            Some("ia") => app.ouvrir_page_reglages(crate::screens::reglages::IA, window, cx),
            Some("entreprises") => {
                app.ouvrir_page_reglages(crate::screens::reglages::ORGANISATIONS, window, cx)
            }
            Some("ajouter-organisation") => app.ajouter_organisation(window, cx),
            Some("habillage") => {
                app.ouvrir_page_reglages(crate::screens::reglages::HABILLAGE, window, cx)
            }
            Some("menu-entreprise") => app.menu_entreprise = true,
            Some("exercice") => {
                app.ouvrir_page_reglages(crate::screens::reglages::EXERCICE, window, cx)
            }
            Some("liste-devis") => app.voir_liste(reelin_socle::screens::billing::View::Quotes, cx),
            Some("liste-achats") => {
                app.voir_liste(reelin_socle::screens::billing::View::Purchases, cx)
            }
            Some("liste-commandes") => {
                app.voir_liste(reelin_socle::screens::billing::View::Orders, cx)
            }
            Some(m @ ("catalogue" | "catalogue-tournage" | "catalogue-fiche" | "couts")) => {
                use reelin_socle::screens::billing::View;
                app.voir_liste(
                    if m == "couts" {
                        View::Costs
                    } else {
                        View::Rates
                    },
                    cx,
                );
                if let Some(c) = &app.cleis {
                    c.update(cx, |a, _| {
                        if let Some(s) = a.session() {
                            if m != "catalogue" {
                                s.billing.ui.cat_choix = Some("trn".into());
                            }
                            if m == "catalogue-fiche" {
                                // Le montage : des personnes le font, la fiche montre « Coût selon ».
                                s.billing.ui.cat_fiche = Some("edit".into());
                                s.billing.ui.cat_sel = vec!["edit".into(), "grade".into()];
                            }
                        }
                    });
                }
            }
            // Captures (maquettes « CatalogueExport » et « CatalogueImport », D-75) : l'export,
            // puis l'import d'un tableau retouché (un prix changé, un ajout dans un dossier
            // nouveau, un code inconnu refusé, un ajout sous son coût).
            Some(m @ ("catalogue-export" | "catalogue-import")) => {
                use reelin_socle::screens::billing::View;
                app.voir_liste(View::CatEchange, cx);
                if let Some(c) = app.cleis.clone() {
                    c.update(cx, |a, cx| {
                        let Some(s) = a.session() else {
                            return;
                        };
                        s.billing.ui.cat_echange.exporter = m == "catalogue-export";
                        if m == "catalogue-import" {
                            use reelin_core::catalogue_echange as ech;
                            let e = ech::exporter(
                                &reelin_socle::billing::rates(s),
                                &reelin_socle::catalogue::catalogue(s),
                                &ech::Choix::default(),
                                "Bac à sable",
                                0,
                            );
                            let mut v: Vec<Vec<String>> =
                                vec![ech::COLONNES.iter().map(|x| x.to_string()).collect()];
                            v.extend(ech::tableau(&e).into_iter().map(|l| l.to_vec()));
                            if let Some(l) = v.get_mut(1) {
                                let p = ech::centimes(&l[4]).unwrap_or(0) + 5_000;
                                l[4] = ech::euros(p);
                            }
                            let l = |x: &[&str]| x.iter().map(|s| s.to_string()).collect();
                            v.push(l(&[
                                "",
                                "Tournage › Lumière",
                                "Kit lumière LED",
                                "Jour",
                                "280",
                                "120",
                            ]));
                            v.push(l(&["TOU-099", "Tournage", "Steadicam", "Jour", "900", ""]));
                            v.push(l(&["", "Frais refacturés", "Repas", "Forfait", "25", "30"]));
                            let csv: String = v
                                .iter()
                                .map(|l: &Vec<String>| l.join(";") + "\r\n")
                                .collect();
                            let chemin = std::env::temp_dir().join("catalogue-retouche.csv");
                            if std::fs::write(&chemin, csv).is_ok() {
                                a.cat_lire_import(&chemin, cx);
                            }
                        }
                    });
                }
            }
            // Capture (maquette « CatalogueGardeFous ») : une activité nouvelle, code donné,
            // nom proche d'une autre, vendue sous son coût.
            Some("catalogue-garde-fous") => {
                use reelin_socle::screens::billing::View;
                app.voir_liste(View::Rates, cx);
                if let Some(c) = app.cleis.clone() {
                    c.update(cx, |a, cx| {
                        if let Some(s) = a.session() {
                            s.billing.ui.cat_choix = Some("trn".into());
                        }
                        a.cat_nouvelle_activite(cx);
                        let id = a.session().and_then(|s| s.billing.ui.cat_fiche.clone());
                        if let Some(id) = id {
                            a.billing_do(cx, move |s| {
                                let mut r = reelin_socle::billing::rates(s);
                                if let Some(x) = r.activities.iter_mut().find(|x| x.id == id) {
                                    x.name = "Cadreur drone".into();
                                    x.day = Some(40_000);
                                }
                                let mut k = reelin_socle::catalogue::catalogue(s);
                                k.fiche_mut(&id).cout = Some(45_000);
                                reelin_socle::billing::write(s, r)?;
                                reelin_socle::billing::write(s, k)
                            });
                        }
                    });
                }
            }
            Some("reglages-general") => app.a_propos(window, cx),
            // Capture : Réglages › Facturation de l'organisation (carte Envoi, Documents).
            Some("reglages-facturation") => {
                app.ouvrir_page_reglages("Billing", window, cx);
                // Le bas de la page (Envoi, Documents), une fois dessinée.
                if let Some(c) = app.cleis.clone() {
                    cx.spawn(async move |_, cx| {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(1500))
                            .await;
                        c.update(cx, |a, cx| {
                            if let Some(s) = a.session() {
                                let h = s.scrolls.handle("settings-body");
                                let max = h.max_offset().y;
                                h.set_offset(gpui_kit::point(px(0.), -max));
                            }
                            cx.notify();
                        });
                    })
                    .detach();
                }
            }
            Some("reglages-reinit") => {
                app.dialogue_reglages(window, cx);
                if let Some(Dialogue::Reglages { reinit, .. }) = &mut app.reglages {
                    *reinit = true;
                }
            }
            Some("nouveau-dossier") => {
                let p = app
                    .base
                    .pistes
                    .values()
                    .find(|l| l.statut == reelin_core::Statut::EnDiscussion)
                    .map(|l| l.id.clone());
                app.dialogue_nouveau_dossier(p, window, cx)
            }
            Some("nouveau-dossier-vide") => app.dialogue_nouveau_dossier(None, window, cx),
            // Essai de bout en bout (19/12/2026) : deux dossiers de suite, sans serveur, ont deux
            // numéros (un 6000 en double dans le bac à sable).
            Some("deux-dossiers") => {
                for titre in ["Premier essai", "Second essai"] {
                    app.dialogue_nouveau_dossier(None, window, cx);
                    if let Some(Dialogue::NouveauDossier {
                        titre: t, client, ..
                    }) = &mut app.dialogue
                    {
                        t.update(cx, |s, cx| s.set_value(titre, window, cx));
                        *client = Some(ChoixClient::Prospection("Roche Menuiserie".into()));
                    }
                    app.creer_dossier(window, cx);
                    app.ecrire(cx);
                }
                app.onglet = Onglet::Dossiers;
                app.vue_facturation(cx);
            }
            // Essai de bout en bout : un dossier ouvert depuis une piste, jusqu'au projet.
            Some("dossier-cree") => {
                let p = app
                    .base
                    .pistes
                    .values()
                    .find(|l| l.statut == reelin_core::Statut::EnDiscussion)
                    .map(|l| l.id.clone());
                app.dialogue_nouveau_dossier(p, window, cx);
                if let Some(Dialogue::NouveauDossier { titre, .. }) = &app.dialogue {
                    titre.update(cx, |s, cx| s.set_value("Campagne de printemps", window, cx));
                }
                app.creer_dossier(window, cx);
            }
            // Essai de bout en bout des commandes : trois commandes dans un dossier, l'une
            // rapprochée de sa facture d'achat.
            Some("commandes") => {
                app.onglet = Onglet::Dossiers;
                if let Some(c) = app.cleis.clone() {
                    let page = c.update(cx, |a, cx| {
                        let s = a.session()?;
                        let page = reelin_socle::billing::purchases(s)
                            .into_iter()
                            .find(|p| p.supplier_name == "Nadia Petit")?
                            .project?;
                        // Le chemin de l'interface (`reelin_nouvelle_commande`) : dans le bac à
                        // sable, le numéro est calculé sur le poste et la commande écrite aussitôt.
                        let ajouter = |a: &mut reelin_socle::app::SocleApp,
                                       f: &'static str,
                                       o: &'static str,
                                       ht: &'static str,
                                       etapes: usize,
                                       rapprocher: bool,
                                       cx: &mut gpui_kit::Context<reelin_socle::app::SocleApp>| {
                            a.reelin_nouvelle_commande(page.c(), cx, move |a, id, _| {
                                if let Some(s) = a.session() {
                                    for (k, v) in [("fournisseur", f), ("objet", o), ("ht", ht)] {
                                        let _ = reelin_socle::commandes::commit(s, &id, k, v);
                                    }
                                }
                                for _ in 0..etapes {
                                    let _ = a.reelin_commande_suivante(&id);
                                }
                                if rapprocher {
                                    let _ = a.reelin_rapprocher(&id);
                                }
                            });
                        };
                        ajouter(a, "Nadia Petit", "3 jours de cadreuse", "1200", 1, true, cx);
                        ajouter(
                            a,
                            "Example Rental",
                            "Location caméra et optiques",
                            "850",
                            2,
                            false,
                            cx,
                        );
                        ajouter(a, "", "Étalonnage", "", 0, false, cx);
                        if let Some(s) = a.session() {
                            s.billing.ui.proj_tab = reelin_socle::screens::billing::ProjTab::Orders;
                        }
                        Some(page)
                    });
                    if let Some(page) = page {
                        crate::facturation::aller(
                            &c,
                            reelin_socle::screens::billing::View::Project(page.c()),
                            cx,
                        );
                    }
                }
            }
            // Essai de bout en bout des devis : un devis neuf dans un dossier, par le chemin de
            // l'interface (numéro suivant de la série dans le bac à sable).
            // Captures : un logo fictif et une mention pour toutes les marques, puis l'aperçu.
            Some(m @ ("habillage-essai" | "habillage-page")) => {
                let logo = crate::habillage::logo_essai();
                let mut ids: Vec<Option<String>> =
                    app.base.marques.keys().cloned().map(Some).collect();
                ids.push(None);
                for id in ids {
                    app.habillage_fichier(
                        crate::habillage::Emplacement::Logo,
                        id.as_deref(),
                        "logo-essai.png",
                        &logo,
                        cx,
                    );
                    let mut h = app.habillage_de(id.as_deref());
                    h.mention = "Marque by Exemple Studio".into();
                    h.pied = "example-studio.com · Studio de production".into();
                    h.cgv =
                        "Article 1. Objet. Les présentes conditions s'appliquent à toute commande."
                            .into();
                    let _ = app
                        .base
                        .enregistrer_habillage(id.as_deref(), h, maintenant());
                }
                app.ecrire(cx);
                app.toast = None;
                if m == "habillage-page" {
                    app.ouvrir_page_reglages(crate::screens::reglages::HABILLAGE, window, cx);
                } else {
                    app.onglet = Onglet::Dossiers;
                    if let Some(c) = app.cleis.clone() {
                        c.update(cx, |a, cx| {
                            let id = a.session().and_then(|s| {
                                reelin_socle::billing::quotes(s)
                                    .into_iter()
                                    .max_by_key(|q| q.lines.len())
                                    .map(|q| q.id)
                            });
                            if let Some(id) = id {
                                a.bill_go(reelin_socle::screens::billing::View::Quote(id), cx);
                                if let Some(s) = a.session() {
                                    s.billing.ui.preview = true;
                                }
                            }
                        });
                    }
                }
            }
            // Captures : le devis le plus long du jeu d'essai, avec son aperçu (maquette
            // « EditeurDevis »).
            Some(
                m @ ("devis-ouvert" | "devis-cote" | "devis-apercu" | "devis-apercu2"
                | "devis-section"),
            ) => {
                app.onglet = Onglet::Dossiers;
                if let Some(c) = app.cleis.clone() {
                    c.update(cx, |a, cx| {
                        let id = a.session().and_then(|s| {
                            reelin_socle::billing::quotes(s)
                                .into_iter()
                                .max_by_key(|q| q.lines.len())
                                .map(|q| q.id)
                        });
                        if let Some(id) = id {
                            a.bill_go(reelin_socle::screens::billing::View::Quote(id), cx);
                            if let Some(s) = a.session() {
                                s.billing.ui.preview = m.starts_with("devis-apercu");
                                s.billing.ui.apercu_page = usize::from(m == "devis-apercu2");
                                s.billing.ui.cote_a_cote = m == "devis-cote";
                                if m == "devis-section" {
                                    let l = reelin_socle::billing::quote(s, id).and_then(|q| {
                                        q.lines
                                            .iter()
                                            .find(|l| l.description == "Tournage")
                                            .map(|l| l.id.clone())
                                    });
                                    s.billing.ui.section = l.map(|l| (id, l));
                                }
                            }
                        }
                    });
                }
            }
            Some("devis-cree") => {
                app.onglet = Onglet::Dossiers;
                if let Some(c) = app.cleis.clone() {
                    c.update(cx, |a, cx| {
                        let page = a.session().and_then(|s| {
                            reelin_socle::billing::purchases(s)
                                .into_iter()
                                .find(|p| p.supplier_name == "Nadia Petit")?
                                .project
                        });
                        a.bill_new_quote(page.c(), cx);
                    });
                }
            }
            // Essai de bout en bout de la circulation : dossier ouvert, puis la société
            // cliente dans le dossier de contacts partagé.
            Some("dossier-cree-contacts") => {
                let p = app
                    .base
                    .pistes
                    .values()
                    .find(|l| l.statut == reelin_core::Statut::EnDiscussion)
                    .map(|l| l.id.clone());
                app.dialogue_nouveau_dossier(p, window, cx);
                if let Some(Dialogue::NouveauDossier { titre, .. }) = &app.dialogue {
                    titre.update(cx, |s, cx| s.set_value("Campagne de printemps", window, cx));
                }
                app.creer_dossier(window, cx);
                app.ecrire(cx);
                app.onglet = Onglet::Contacts;
                if let Some(c) = app.cleis.clone() {
                    c.update(cx, |a, _| {
                        let partage = a.reelin_dossier_partage();
                        if let (Some(s), Some(sp)) = (a.session(), partage) {
                            s.contacts_ui.filter =
                                reelin_socle::screens::contacts::ContactFilter::Folder(sp);
                        }
                    });
                }
            }
            _ => {}
        }
        app
    }

    /// Au démarrage puis toutes les six heures : une version plus récente sur GitHub ?
    pub fn verifier_versions(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                let r = cx
                    .background_spawn(async {
                        reelin_socle::update::check(crate::store::lire_canal_beta())
                    })
                    .await;
                if let Ok(Some(rel)) = r {
                    let _ = this.update(cx, |this, cx| {
                        this.mise_a_jour = Some(rel);
                        cx.notify();
                    });
                }
                cx.background_executor()
                    .timer(reelin_socle::update::EVERY)
                    .await;
            }
        })
        .detach();
    }

    /// Réglages : efface les données de test de ce poste au redémarrage (D-37).
    pub fn reinitialiser(&mut self, cx: &mut Context<Self>) {
        let demo = self.demo;
        if demo {
            self.toast = Some("Démonstration : rien à effacer".into());
            return;
        }
        match crate::store::demander_reinitialisation() {
            Ok(()) => cx.restart(),
            Err(e) => {
                if let Some(Dialogue::Reglages { erreur, reinit, .. }) = &mut self.reglages {
                    *erreur = Some(format!("Réinitialisation impossible : {e}"));
                    *reinit = false;
                }
            }
        }
    }

    /// Une page des Réglages de Reelin.
    pub fn ouvrir_page_reglages(
        &mut self,
        page: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dialogue_reglages(window, cx);
        if let Some(c) = self.cleis.clone() {
            c.update(cx, |a, cx| {
                if let Some(s) = a.session() {
                    s.settings_page = page;
                }
                cx.notify();
            });
        }
    }

    /// Menu « À propos de Reelin » : Réglages › Général, où sont la version et les mises à jour.
    pub fn a_propos(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dialogue_reglages(window, cx);
        if let Some(c) = self.cleis.clone() {
            c.update(cx, |a, cx| {
                if let Some(s) = a.session() {
                    s.settings_page = "Preferences";
                }
                cx.notify();
            });
        }
    }

    /// Menu « Rechercher une mise à jour… » : une seule recherche, avec une réponse.
    pub fn rechercher_version(&mut self, cx: &mut Context<Self>) {
        self.toast = Some("Recherche d'une nouvelle version".into());
        cx.spawn(async move |this, cx| {
            let r = cx
                .background_spawn(async {
                    reelin_socle::update::check(crate::store::lire_canal_beta())
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.toast = Some(match r {
                    Ok(Some(rel)) => {
                        let t = format!(
                            "Version {} disponible : bouton en haut à droite",
                            rel.version
                        );
                        this.mise_a_jour = Some(rel);
                        t
                    }
                    Ok(None) => format!("Reelin {} est à jour", env!("CARGO_PKG_VERSION")),
                    Err(e) => format!("Recherche impossible : {e}"),
                });
                cx.notify();
            });
        })
        .detach();
    }

    /// Télécharge, vérifie et installe la version trouvée, puis quitte (elle se relance).
    pub fn installer_version(&mut self, cx: &mut Context<Self>) {
        let Some(rel) = self.mise_a_jour.clone() else {
            return;
        };
        if rel.package.is_none() {
            cx.open_url(&rel.page);
            return;
        }
        self.maj_en_cours = true;
        self.toast = Some(format!("Téléchargement de la version {}", rel.version));
        cx.spawn(async move |this, cx| {
            let r = cx
                .background_spawn(async move { reelin_socle::update::install(&rel) })
                .await;
            let _ = this.update(cx, |this, cx| match r {
                Ok(()) => cx.quit(),
                Err(e) => {
                    this.maj_en_cours = false;
                    this.toast = Some(format!("Mise à jour impossible : {e}"));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Une liste de la colonne de gauche de Dossiers (menu Affichage, captures).
    pub fn voir_liste(&mut self, v: reelin_socle::screens::billing::View, cx: &mut Context<Self>) {
        self.garder_message(cx);
        self.reglages = None;
        self.onglet = Onglet::Dossiers;
        if let Some(c) = &self.cleis {
            c.update(cx, |a, _| {
                if let Some(s) = a.session() {
                    s.billing.ui.liste = reelin_socle::screens::billing::Liste::Tout;
                    s.billing.ui.bought = reelin_socle::screens::billing::Bought::All;
                }
            });
            crate::facturation::aller(c, v, cx);
        }
        cx.notify();
    }

    /// L'onglet choisi ouvre la vue correspondante de la facturation de Cleis.
    /// Le vrai coffre pas encore ouvert : écran d'accueil ou d'ouverture, sans onglets.
    /// Redessine dans une seconde (compte à rebours du serveur injoignable).
    fn tic_connexion(&mut self, cx: &mut Context<Self>) {
        if self.tic {
            return;
        }
        self.tic = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_secs(1))
                .await;
            let _ = this.update(cx, |this, cx| {
                this.tic = false;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn coffre_ferme(&self, cx: &gpui_kit::App) -> bool {
        self.cleis
            .as_ref()
            .is_some_and(|c| !matches!(c.read(cx).phase, reelin_socle::app::Phase::Main(_)))
    }

    /// Le nom montré en haut à gauche : le bac à sable, l'organisation du vrai coffre ouvert, ou
    /// celle notée à sa dernière ouverture.
    pub fn nom_entreprise(&self, cx: &gpui_kit::App) -> String {
        match self.lieu {
            crate::entreprise::Lieu::Essai if self.cleis.is_some() => "Bac à sable".into(),
            crate::entreprise::Lieu::Essai => "Sans coffre".into(),
            crate::entreprise::Lieu::Reel => self
                .cleis
                .as_ref()
                .and_then(|c| match &c.read(cx).phase {
                    reelin_socle::app::Phase::Main(s) => s.org.as_ref().map(|o| o.m.name.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| nom_fiche(&self.fiche_entreprise)),
        }
    }

    /// L'entreprise ouverte est une entreprise d'essai : le bac à sable, ou un vrai coffre marqué
    /// « essai » (D-60).
    pub fn en_essai(&self) -> bool {
        match self.lieu {
            crate::entreprise::Lieu::Essai => self.cleis.is_some(),
            crate::entreprise::Lieu::Reel => self.fiche_entreprise.essai,
        }
    }

    /// Change d'entreprise : le choix est gardé sur ce poste, puis Reelin redémarre.
    pub fn changer_entreprise(&mut self, lieu: crate::entreprise::Lieu, cx: &mut Context<Self>) {
        self.ecrire(cx);
        match crate::entreprise::ecrire(lieu) {
            Ok(()) => cx.restart(),
            Err(e) => {
                self.toast = Some(format!("Changement impossible : {e}"));
                cx.notify();
            }
        }
    }

    /// Marque l'entreprise `id` comme entreprise d'essai, ou l'inverse.
    pub fn marquer_essai(&mut self, id: &str, essai: bool, cx: &mut Context<Self>) {
        crate::entreprise::marquer_essai(id, essai);
        if id == self.coffre {
            self.fiche_entreprise.essai = essai;
            if self.lieu == crate::entreprise::Lieu::Reel
                && let Some(c) = self.cleis.clone()
            {
                c.update(cx, |a, _| {
                    if let Some(s) = a.session() {
                        s.essai = essai;
                    }
                });
            }
        }
        cx.notify();
    }

    /// Ouvre le vrai coffre `id` (une autre entreprise) : Reelin redémarre.
    pub fn ouvrir_coffre(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.lieu == crate::entreprise::Lieu::Reel && self.coffre == id {
            return;
        }
        self.ecrire(cx);
        match crate::entreprise::ecrire_coffre(id) {
            Ok(()) => cx.restart(),
            Err(e) => {
                self.toast = Some(format!("Changement impossible : {e}"));
                cx.notify();
            }
        }
    }

    /// Ajouter une organisation : la page des Réglages ; poste verrouillé, l'accueil d'un nouveau
    /// coffre (mot de passe, adresse du serveur, code d'invitation).
    pub fn ajouter_organisation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.coffre_ferme(cx) {
            let id = crate::entreprise::nouvel_id();
            self.ouvrir_coffre(&id, cx);
        } else {
            self.ouvrir_page_reglages(crate::screens::reglages::AJOUTER, window, cx);
        }
    }

    /// Réglages › Ajouter une organisation, « Rejoindre » : l'invitation lue sur le serveur est
    /// gardée jusqu'au redémarrage, qui crée le coffre avec le mot de passe habituel.
    pub fn rejoindre(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.cleis.clone() else { return };
        let lu = c.update(cx, |a, cx| {
            let s = a.session()?;
            let r = s.join.read(cx);
            s.join.error = r.as_ref().err().cloned();
            cx.notify();
            r.ok()
        });
        let Some(ask) = lu else { return };
        let adresse = reelin_socle::org::adresse(&ask.address).unwrap_or(ask.address);
        let erreur = if crate::entreprise::entreprises()
            .iter()
            .any(|f| f.adresse == adresse && f.nom == ask.org)
        {
            Some(format!("{} est déjà sur ce poste", ask.org))
        } else {
            let id = crate::entreprise::nouvel_id();
            // Le mot de passe habituel : celui de l'organisation ouverte ; du bac à sable, celui
            // de la première organisation de ce poste.
            let habituel = match self.lieu {
                crate::entreprise::Lieu::Reel => Some(self.coffre.clone()),
                crate::entreprise::Lieu::Essai => crate::entreprise::entreprises()
                    .into_iter()
                    .map(|f| f.id)
                    .find(|id| crate::entreprise::chemin_coffre(id).exists()),
            }
            .filter(|id| {
                reelin_socle::app::opens_with_password(&crate::entreprise::chemin_coffre(id))
            });
            let connu = habituel.is_some();
            match crate::entreprise::noter_attente(crate::entreprise::Attente {
                id: id.clone(),
                habituel,
                organisation: ask.org.clone(),
                adresse,
                code: ask.code,
                nom: ask.name,
                email: ask.email,
            }) {
                Ok(()) => {
                    self.dialogue = Some(Dialogue::Rejointe {
                        id,
                        nom: ask.org,
                        habituel: connu,
                    });
                    None
                }
                Err(e) => Some(format!("Ajout impossible : {e}")),
            }
        };
        c.update(cx, |a, cx| {
            if let Some(s) = a.session() {
                match erreur {
                    Some(e) => s.join.error = Some(e.into()),
                    // Le code ne reste pas affiché une fois gardé.
                    None => {
                        s.join = Default::default();
                        s.settings_page = crate::screens::reglages::ORGANISATIONS;
                    }
                }
            }
            cx.notify();
        });
        cx.notify();
    }

    /// Lit les fiches de Reelin et les contacts du coffre ouvert. Bac à sable : jeu fictif au
    /// premier lancement, recalé à la date du jour, projets d'exemple rattachés à une marque.
    /// Vrai coffre : ce qu'il contient, rien d'inventé.
    pub fn charger_session(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.cleis.clone() else {
            return;
        };
        self.charge = true;
        let essai = self.lieu == crate::entreprise::Lieu::Essai;
        let coffre = self.coffre.clone();
        let en_essai = self.en_essai();
        let mut base = Base {
            moi: self.base.moi.clone(),
            ..Default::default()
        };
        let lu = c.update(cx, |app, cx| {
            if !essai {
                crate::connexion::apres_ouverture(app, cx);
            }
            let s = app
                .session()
                .ok_or_else(|| anyhow::anyhow!("coffre fermé"))?;
            // Entreprise d'essai (D-60) : PDF marqués « ESSAI », aucun envoi.
            s.essai = en_essai;
            // Le coffre ajouté est créé : son invitation ne sert plus.
            if !essai {
                crate::entreprise::effacer_attente(&coffre);
            }
            // Vrai coffre : son organisation notée pour le menu d'entreprise (D-60).
            if !essai && let Some(o) = s.org.as_ref() {
                crate::entreprise::noter(&coffre, &o.m.name, &o.m.address);
            }
            // Vrai coffre : qui utilise l'app est un membre de l'organisation (D-57, A4).
            if !essai {
                base.moi_id = s
                    .org
                    .as_ref()
                    .and_then(|o| o.state.as_ref())
                    .map(|st| st.me.id.to_string());
            }
            // Vrai coffre : le prénom vient du compte de l'organisation, tant qu'aucun n'est choisi
            // dans Réglages › Mon profil.
            if !essai
                && crate::store::lire_moi().is_none()
                && let Some(prenom) = s
                    .org
                    .as_ref()
                    .and_then(|o| o.state.as_ref())
                    .and_then(|st| st.me.name.split_whitespace().next().map(str::to_owned))
            {
                base.moi = prenom.clone();
                crate::store::ecrire_moi(&prenom);
            }
            let vide = crate::store::charger(&s.vault, &s.contacts, &mut base)?;
            if !essai {
                return anyhow::Ok(());
            }
            let projets = reelin_socle::billing::projects(s);
            if vide {
                reelin_core::demo::remplir(&mut base, maintenant());
                crate::pilotage::objectifs_fictifs(&mut base, maintenant());
                crate::store::ecrire(app, &mut base, cx)?;
            }
            // Bac à sable : le jeu d'essai à votre nom et à la date du jour.
            let mut change = reelin_core::demo::rafraichir(&mut base, maintenant());
            // Les projets d'exemple de la facturation reçoivent une marque (colonne Marque,
            // Pilotage par marque).
            let marques: Vec<String> = base.marques.keys().cloned().collect();
            if !marques.is_empty() {
                for (i, p) in projets.iter().enumerate() {
                    let id = p.page.to_string();
                    if base.dossiers.contains_key(&id) {
                        continue;
                    }
                    let d = reelin_core::Dossier {
                        id: id.clone(),
                        numero: p.no.trim().parse().unwrap_or(0),
                        titre: p.name.clone(),
                        marque: Some(marques[i % marques.len()].clone()),
                        responsable: base.moi.clone(),
                        responsable_id: base.moi_id.clone(),
                        probabilite: 50,
                        ..Default::default()
                    };
                    if base.ouvrir_dossier(d, None, maintenant()).is_ok()
                        && let Some(mut d) = base.dossiers.get(&id).cloned()
                    {
                        d.etape = if p.done {
                            reelin_core::Etape::Paye
                        } else {
                            reelin_core::Etape::Production
                        };
                        let _ = base.modifier_dossier(d, maintenant());
                        change = true;
                    }
                }
            }
            if change {
                crate::store::ecrire(app, &mut base, cx)?;
            }
            anyhow::Ok(())
        });
        match lu {
            Ok(()) => {
                self.base = base;
                self.erreur_store = None;
                self.reprendre_pont(cx);
            }
            Err(e) => self.erreur_store = Some(format!("Coffre : {e}")),
        }
        // Essai de l'export complet (bac à sable seulement), puis l'app se ferme.
        if let Some(chemin) = self.exporter.take() {
            let compte = match &c.read(cx).phase {
                reelin_socle::app::Phase::Main(s) if essai => {
                    crate::archive::essai(s, &self.base, &chemin, maintenant())
                }
                _ => Err("Export d'essai : bac à sable seulement.".into()),
            };
            let compte = compte.unwrap_or_else(|e| format!("Échec : {e}"));
            let _ = std::fs::write(format!("{chemin}.txt"), &compte);
            eprintln!("{compte}");
            // Essai sans fenêtre : fin immédiate, rien d'autre à enregistrer.
            std::process::exit(0);
        }
        if let reelin_socle::app::Phase::Main(s) = &c.read(cx).phase {
            self.empreinte_contacts = crate::contacts::empreinte(&s.contacts);
            self.relectures = s.relectures;
        }
        self.vue_facturation(cx);
        cx.notify();
    }

    /// Après une synchronisation : les fiches de Reelin écrites par les collègues sont relues (ce
    /// qui attendait ici est écrit d'abord).
    fn relire_fiches(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.cleis.clone().filter(|_| self.charge) else {
            return;
        };
        let compte = match &c.read(cx).phase {
            reelin_socle::app::Phase::Main(s) => s.relectures,
            _ => return,
        };
        if compte == self.relectures {
            return;
        }
        self.relectures = compte;
        self.ecrire(cx);
        let mut base = Base {
            moi: self.base.moi.clone(),
            moi_id: self.base.moi_id.clone(),
            ..Default::default()
        };
        let reelin_socle::app::Phase::Main(s) = &c.read(cx).phase else {
            return;
        };
        match crate::store::charger(&s.vault, &s.contacts, &mut base) {
            Ok(_) if self.base.a_jour() => {
                self.base = base;
                self.fermer_piste_disparue();
            }
            // Une écriture a échoué : on garde ce qui est à l'écran, rien n'est perdu.
            Ok(_) => {}
            Err(e) => self.toast = Some(format!("Relecture impossible : {e}")),
        }
    }

    /// Referme la fiche ouverte si sa piste n'existe plus (import annulé, ici ou ailleurs).
    pub fn fermer_piste_disparue(&mut self) {
        if let Some(p) = &self.piste
            && !self.base.pistes.contains_key(p)
        {
            self.piste = None;
            self.fiche = None;
            self.message = None;
        }
    }

    pub fn vue_facturation(&mut self, cx: &mut Context<Self>) {
        use reelin_socle::screens::billing::{Pick, View};
        let v = match self.onglet {
            Onglet::Dossiers => Some(View::Projects(Pick::All)),
            Onglet::Pilotage => Some(View::Overview),
            _ => None,
        };
        let Some(c) = &self.cleis else { return };
        match v {
            Some(v) => crate::facturation::aller(c, v, cx),
            // Les autres onglets ne montrent pas la facturation : la session quitte seulement la
            // page Réglages, sinon le prochain dessin la rouvrirait (`veut_reglages`).
            None => {
                let retour = if self.onglet == Onglet::Contacts {
                    reelin_socle::app::Tab::Contacts
                } else {
                    reelin_socle::app::Tab::Billing
                };
                c.update(cx, |a, _| {
                    if let Some(s) = a.session()
                        && s.tab == reelin_socle::app::Tab::Settings
                    {
                        s.tab = retour;
                    }
                });
            }
        }
    }

    /// Après une opération sur la base : redessine (ce qui a changé est alors écrit), ou affiche
    /// le refus.
    pub fn apres(&mut self, r: Result<(), Refus>, cx: &mut Context<Self>) {
        if let Err(e) = r {
            self.toast = Some(e.to_string());
        }
        cx.notify();
    }

    /// Écrit ce qui a changé (fiches de Reelin, contacts) dans le coffre de la session ; appelé
    /// à chaque dessin.
    pub fn ecrire(&mut self, cx: &mut Context<Self>) {
        if self.base.a_jour() {
            return;
        }
        let Some(c) = self.cleis.clone() else {
            self.base.prendre_a_ecrire();
            return;
        };
        let base = &mut self.base;
        let r = c.update(cx, |app, cx| crate::store::ecrire(app, base, cx));
        if let Err(e) = r {
            self.toast = Some(format!("Enregistrement impossible : {e}"));
        }
        if let reelin_socle::app::Phase::Main(s) = &c.read(cx).phase {
            self.empreinte_contacts = crate::contacts::empreinte(&s.contacts);
        }
    }

    pub fn ouvrir_piste(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(lu) = self.lire_fiche(id) else {
            return;
        };
        self.piste = Some(id.to_owned());
        let st = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(6, 14)
                .default_value(lu.message.clone())
        });
        self.message = Some((id.to_owned(), st));
        let mut subs = vec![];
        let mut champ = |v: &str, ph: &'static str| {
            let e = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(ph)
                    .default_value(v.to_owned())
            });
            subs.push(
                cx.subscribe_in(&e, window, |this, _, ev: &InputEvent, _, cx| {
                    if matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                        this.garder_message(cx);
                    }
                }),
            );
            e
        };
        self.fiche = Some(Fiche {
            piste: id.to_owned(),
            action: champ(&lu.action, "Prochaine action"),
            echeance: champ(&lu.echeance, "JJ/MM"),
            poste: champ(&lu.poste, "Poste"),
            email: champ(&lu.email, "E-mail"),
            telephone: champ(&lu.telephone, "Téléphone"),
            linkedin: champ(&lu.linkedin, "Profil LinkedIn"),
            lu,
            _subs: subs,
        });
    }

    fn lire_fiche(&self, id: &str) -> Option<Lu> {
        let l = self.base.pistes.get(id)?;
        let p = self
            .base
            .personnes
            .get(&l.personne)
            .cloned()
            .unwrap_or_default();
        Some(Lu::de(l, &p))
    }

    /// Ce que montrent les cases de la fiche ouverte.
    fn saisie(&self, cx: &Context<Self>) -> Option<Lu> {
        let f = self.fiche.as_ref()?;
        let val = |e: &Entity<InputState>| e.read(cx).value().trim().to_string();
        let (_, message) = self.message.as_ref().filter(|(id, _)| *id == f.piste)?;
        Some(Lu {
            message: message.read(cx).value().to_string(),
            action: val(&f.action),
            echeance: val(&f.echeance),
            poste: val(&f.poste),
            email: val(&f.email),
            telephone: val(&f.telephone),
            linkedin: val(&f.linkedin),
        })
    }

    /// La fiche a changé ailleurs (collègue, IA, envoi noté) : ses cases suivent, tant que la
    /// personne n'y écrit pas.
    fn rafraichir_fiche(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = &self.fiche else { return };
        let id = f.piste.clone();
        if let Some(neuf) = self.lire_fiche(&id)
            && neuf != f.lu
            && self.saisie(cx).as_ref() == Some(&f.lu)
        {
            self.ouvrir_piste(&id, window, cx);
        }
    }

    /// Ce qui a été tapé dans la fiche (message, prochaine action, coordonnées) est enregistré.
    /// Une case que la personne n'a pas touchée garde ce qu'un autre y a mis entre-temps.
    pub fn garder_message(&mut self, cx: &mut Context<Self>) {
        let quand = maintenant();
        let (Some(tape), Some(f)) = (self.saisie(cx), &self.fiche) else {
            return;
        };
        let (lu, id) = (f.lu.clone(), f.piste.clone());
        if tape == lu {
            return;
        }
        let Some(mut l) = self.base.pistes.get(&id).cloned() else {
            return;
        };
        let avant = l.clone();
        let change = |a: &String, b: &String| (a != b).then(|| a.clone());
        if let Some(m) = change(&tape.message, &lu.message) {
            l.message = m;
        }
        if let Some(a) = change(&tape.action, &lu.action) {
            l.action = a;
        }
        if let Some(e) = change(&tape.echeance, &lu.echeance) {
            let date = lire_date(&e, self.annee);
            if e.is_empty() || date.is_some() {
                l.echeance = date;
            } else {
                self.toast = Some("Date illisible : JJ/MM ou JJ/MM/AAAA".into());
            }
        }
        if l != avant {
            let r = self.base.modifier_piste(l.clone(), quand);
            self.apres(r, cx);
        }
        if let Some(mut p) = self.base.personnes.get(&l.personne).cloned() {
            let avant = p.clone();
            for (case, t, l) in [
                (&mut p.poste, &tape.poste, &lu.poste),
                (&mut p.email, &tape.email, &lu.email),
                (&mut p.telephone, &tape.telephone, &lu.telephone),
                (&mut p.linkedin, &tape.linkedin, &lu.linkedin),
            ] {
                if let Some(v) = change(t, l) {
                    *case = v;
                }
            }
            if p != avant {
                let r = self.base.enregistrer_personne(p, quand).map(|_| ());
                self.apres(r, cx);
            }
        }
        // Ce que le coffre a rangé autrement, ou qu'un autre a changé, se relit au dessin suivant.
        if let Some(f) = &mut self.fiche {
            f.lu = tape;
        }
    }

    /// Change ce que montre la Prospection ; la fiche ouverte est gardée puis refermée.
    pub fn montrer(&mut self, f: FiltrePistes, cx: &mut Context<Self>) {
        self.garder_message(cx);
        self.piste = None;
        self.fiche = None;
        self.message = None;
        self.filtre_pistes = f;
    }

    /// Reporte la prochaine action de `jours` jours à partir d'aujourd'hui.
    pub fn reporter(&mut self, jours: i64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = &self.fiche else { return };
        let j = reelin_core::rules::jours(&self.aujourdhui).unwrap_or(0) + jours;
        let d = date_fr(&reelin_core::rules::jour_de(j * 86_400_000));
        f.echeance.update(cx, |s, cx| s.set_value(d, window, cx));
        self.garder_message(cx);
    }

    pub fn dialogue_nouvelle_piste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let champs = [
            ("Prénom", "prenom"),
            ("NOM", "nom"),
            ("Poste", "poste"),
            ("Société", "societe"),
            ("E-mail", "email"),
            ("Profil LinkedIn", "linkedin"),
        ]
        .into_iter()
        .map(|(ph, k)| (k, cx.new(|cx| InputState::new(window, cx).placeholder(ph))))
        .collect::<Vec<_>>();
        if let Some((_, st)) = champs.first() {
            st.update(cx, |s, cx| s.focus(window, cx));
        }
        let marque = match &self.filtre_pistes {
            FiltrePistes::Marque(m) => Some(m.clone()),
            _ => self.base.marques.values().next().map(|m| m.id.clone()),
        };
        self.dialogue = Some(Dialogue::NouvellePiste {
            champs,
            marque,
            erreur: None,
        });
    }

    pub fn creer_piste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Dialogue::NouvellePiste { champs, marque, .. }) = &self.dialogue else {
            return;
        };
        let get = |k: &str| {
            champs
                .iter()
                .find(|(kk, _)| *kk == k)
                .map(|(_, st)| st.read(cx).value().trim().to_string())
                .unwrap_or_default()
        };
        let (prenom, nom, poste, societe, email, linkedin) = (
            get("prenom"),
            get("nom"),
            get("poste"),
            get("societe"),
            get("email"),
            get("linkedin"),
        );
        let Some(marque) = marque.clone() else {
            if let Some(Dialogue::NouvellePiste { erreur, .. }) = &mut self.dialogue {
                *erreur =
                    Some("Choisissez la marque (Réglages › Marques s'il n'y en a pas).".into());
            }
            cx.notify();
            return;
        };
        let quand = maintenant();
        let res: Result<String, Refus> = (|| {
            if nom.is_empty() {
                return Err(Refus::Champ("Le NOM est obligatoire.".into()));
            }
            let societe_id = if societe.is_empty() {
                None
            } else if let Some(s) = self
                .base
                .societes
                .values()
                .find(|s| s.nom.eq_ignore_ascii_case(&societe))
            {
                Some(s.id.clone())
            } else {
                Some(self.base.enregistrer_societe(
                    reelin_core::Societe {
                        nom: societe.clone(),
                        ..Default::default()
                    },
                    quand,
                )?)
            };
            // Même personne déjà connue (même nom, prénom et société) : on la reprend.
            let existante = self
                .base
                .personnes
                .values()
                .find(|p| {
                    p.nom == rules::nom(&nom)
                        && p.prenom == rules::prenom(&prenom)
                        && p.societe == societe_id
                })
                .map(|p| p.id.clone());
            let personne = match existante {
                Some(id) => id,
                None => self.base.enregistrer_personne(
                    reelin_core::Personne {
                        prenom,
                        nom,
                        poste,
                        societe: societe_id,
                        email,
                        linkedin,
                        ..Default::default()
                    },
                    quand,
                )?,
            };
            self.base.nouvelle_piste(
                reelin_core::Piste {
                    personne,
                    marque,
                    responsable: self.base.moi.clone(),
                    responsable_id: self.base.moi_id.clone(),
                    envoi: self.base.moi.clone(),
                    envoi_id: self.base.moi_id.clone(),
                    action: "Inviter".into(),
                    echeance: Some(self.aujourdhui.clone()),
                    ..Default::default()
                },
                quand,
            )
        })();
        match res {
            Ok(id) => {
                self.dialogue = None;
                self.onglet = Onglet::Prospection;
                self.ouvrir_piste(&id, window, cx);
                self.toast = Some("Piste créée".into());
            }
            Err(e) => {
                if let Some(Dialogue::NouvellePiste { erreur, .. }) = &mut self.dialogue {
                    *erreur = Some(e.to_string());
                }
            }
        }
        cx.notify();
    }

    pub fn dialogue_nouveau_dossier(
        &mut self,
        piste: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Depuis une piste : sa société comme client, sa marque.
        let (societe, marque) = piste
            .as_ref()
            .and_then(|p| self.base.pistes.get(p))
            .map(|l| {
                let s = self
                    .base
                    .personnes
                    .get(&l.personne)
                    .and_then(|p| p.societe.as_deref())
                    .map(|s| self.base.nom_societe(Some(s)))
                    .unwrap_or_default();
                (s, Some(l.marque.clone()))
            })
            .unwrap_or_default();
        let client = (!societe.is_empty()).then(|| self.choix_client(&societe, cx));
        let recherche = cx.new(|cx| InputState::new(window, cx).placeholder("Client"));
        let titre = cx.new(|cx| InputState::new(window, cx).placeholder("Projet"));
        let sub = cx.subscribe_in(&recherche, window, |_, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                cx.notify();
            }
        });
        self._subs.push(sub);
        if client.is_some() {
            titre.update(cx, |s, cx| s.focus(window, cx));
        } else {
            recherche.update(cx, |s, cx| s.focus(window, cx));
        }
        self.dialogue = Some(Dialogue::NouveauDossier {
            recherche,
            client,
            titre,
            marque,
            etape: reelin_core::Etape::AvantVente,
            piste,
            erreur: None,
        });
    }

    /// Le numéro que prendra le prochain dossier (compteur unique, jamais redonné).
    pub fn numero_suivant(&mut self, cx: &mut Context<Self>) -> Option<u32> {
        let premier = self.base.reglages.premier_dossier;
        let c = self.cleis.clone()?;
        let haut = c.update(cx, |a, _| reelin_socle::reelin::plus_haut_numero(a));
        Some(haut.map(|n| n + 1).unwrap_or(premier).max(premier))
    }

    /// Un client par son nom : celui de la facturation s'il existe, sinon une société de la
    /// prospection qui deviendra cliente.
    pub fn choix_client(&self, nom: &str, cx: &mut Context<Self>) -> ChoixClient {
        let connu = self.cleis.as_ref().and_then(|c| {
            c.update(cx, |app, _| reelin_socle::reelin::clients(app))
                .into_iter()
                .find(|x| cleis_core::text::fold(&x.nom) == cleis_core::text::fold(nom))
        });
        match connu {
            Some(c) => ChoixClient::Facturation(c.id, c.nom),
            None => ChoixClient::Prospection(nom.to_owned()),
        }
    }

    /// Les clients proposés pour une recherche : ceux de la facturation, puis les sociétés de la
    /// prospection qu'elle ne connaît pas encore.
    pub fn clients_proposes(&self, q: &str, cx: &mut Context<Self>) -> Vec<(ChoixClient, bool)> {
        let q = cleis_core::text::fold(q.trim());
        let facturation = self
            .cleis
            .as_ref()
            .map(|c| c.update(cx, |app, _| reelin_socle::reelin::clients(app)))
            .unwrap_or_default();
        let ok = |n: &str| q.is_empty() || cleis_core::text::fold(n).contains(&q);
        let mut v: Vec<(ChoixClient, bool)> = facturation
            .iter()
            .filter(|c| ok(&c.nom))
            .map(|c| (ChoixClient::Facturation(c.id, c.nom.clone()), c.client))
            .collect();
        let mut prospects: Vec<&reelin_core::Societe> = self
            .base
            .societes
            .values()
            .filter(|s| ok(&s.nom))
            .filter(|s| {
                !facturation
                    .iter()
                    .any(|c| cleis_core::text::fold(&c.nom) == cleis_core::text::fold(&s.nom))
            })
            .collect();
        prospects.sort_by_key(|s| s.nom.to_lowercase());
        v.extend(
            prospects
                .into_iter()
                .map(|s| (ChoixClient::Prospection(s.nom.clone()), false)),
        );
        v.truncate(8);
        v
    }

    /// La marque d'un dossier, changée après coup (19/12/2026 : « si on s'est trompé »).
    /// `nom` : celui d'une marque, `None` : sans marque.
    pub fn changer_marque_dossier(
        &mut self,
        page: &str,
        nom: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        let Some(mut d) = self.base.dossiers.get(page).cloned() else {
            self.toast =
                Some("Ce dossier n'a pas de fiche Reelin : marque non enregistrée.".into());
            cx.notify();
            return;
        };
        let id = nom.and_then(|n| {
            self.base
                .marques
                .values()
                .find(|m| m.nom == n)
                .map(|m| m.id.clone())
        });
        if d.marque == id {
            return;
        }
        d.marque = id;
        let r = self.base.modifier_dossier(d, maintenant());
        self.apres(r, cx);
    }

    pub fn creer_dossier(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Vrai coffre (D-55) : une organisation neuve n'a pas encore de table des projets ;
        // Reelin la fait avant le premier dossier.
        if self.lieu == crate::entreprise::Lieu::Reel
            && let Some(c) = self.cleis.clone()
        {
            c.update(cx, |app, cx| app.reelin_table_projets(window, cx));
        }
        self.creer_dossier_avec(None, cx);
    }

    /// `recu` : la réponse du compteur du serveur (vrai coffre, D-55) ; `None` la première fois.
    /// Sans réponse du serveur, le dossier attend son numéro (D-05) : rien n'est créé.
    fn creer_dossier_avec(&mut self, recu: Option<Result<i64, String>>, cx: &mut Context<Self>) {
        let Some(Dialogue::NouveauDossier {
            client,
            titre,
            marque,
            etape,
            piste,
            ..
        }) = &self.dialogue
        else {
            return;
        };
        let titre = titre.read(cx).value().trim().to_string();
        let (client, marque, piste, etape) =
            (client.clone(), marque.clone(), piste.clone(), *etape);
        let erreur = |this: &mut Self, e: &str| {
            if let Some(Dialogue::NouveauDossier { erreur, .. }) = &mut this.dialogue {
                *erreur = Some(e.to_owned());
            }
        };
        let Some(client) = client else {
            return erreur(self, "Choisissez d'abord le client.");
        };
        if titre.is_empty() {
            return erreur(self, "Le projet n'a pas de titre.");
        }
        let Some(cleis) = self.cleis.clone() else {
            return erreur(self, "La facturation n'est pas ouverte.");
        };
        let premier = self.base.reglages.premier_dossier;
        let numero = match recu {
            Some(Ok(n)) => u32::try_from(n).ok(),
            Some(Err(e)) => {
                return erreur(
                    self,
                    &format!("Le serveur n'a pas donné de numéro ({e}). Réessayez."),
                );
            }
            None if self.lieu == crate::entreprise::Lieu::Reel => {
                // Pas de numéro tiré pour rien : la table des projets d'abord.
                if cleis.update(cx, |a, _| a.reelin_table_id().is_none()) {
                    return erreur(
                        self,
                        "Le dossier n'a pas pu être créé (table des projets introuvable).",
                    );
                }
                // Le numéro vient du compteur du serveur, jamais deux fois le même (D-05).
                let moi = cx.entity().downgrade();
                let demande = cleis.update(cx, |app, cx| {
                    let plancher = i64::from(premier).max(
                        reelin_socle::reelin::plus_haut_numero(app)
                            .map(|n| i64::from(n) + 1)
                            .unwrap_or(0),
                    );
                    app.reelin_numero_serveur(
                        seamline_proto::project::COUNTER,
                        plancher,
                        move |_, r, cx| {
                            cx.defer(move |cx| {
                                let _ =
                                    moi.update(cx, |this, cx| this.creer_dossier_avec(Some(r), cx));
                            });
                        },
                        cx,
                    )
                });
                if demande {
                    return;
                }
                None
            }
            None => None,
        };
        let t = titre.clone();
        let fait = cleis.update(cx, |app, cx| {
            let id = match &client {
                ChoixClient::Facturation(id, _) => Some(*id),
                ChoixClient::Prospection(nom) => app.reelin_client(nom),
            }?;
            app.reelin_new_dossier(id, &t, premier, numero, cx)
        });
        let Some((page, numero)) = fait else {
            return erreur(
                self,
                "Le dossier n'a pas pu être créé (table des projets introuvable).",
            );
        };
        // La société de la prospection devient cliente.
        let societe = self
            .base
            .societes
            .values()
            .find(|s| cleis_core::text::fold(&s.nom) == cleis_core::text::fold(client.nom()))
            .map(|s| s.id.clone());
        let d = reelin_core::Dossier {
            id: page.to_string(),
            numero,
            titre,
            societe,
            marque,
            etape,
            responsable: self.base.moi.clone(),
            responsable_id: self.base.moi_id.clone(),
            probabilite: 50,
            ..Default::default()
        };
        let r = self
            .base
            .ouvrir_dossier(d, piste.as_deref(), maintenant())
            .map(|_| ());
        self.apres(r, cx);
        self.dialogue = None;
        self.onglet = Onglet::Dossiers;
        crate::facturation::aller(
            &cleis,
            reelin_socle::screens::billing::View::Project(page),
            cx,
        );
        self.toast = Some(format!("Dossier {numero} créé"));
        cx.notify();
    }

    pub fn dialogue_reglages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let champ = |v: String, ph: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).placeholder(ph).default_value(v))
        };
        let premier = champ(
            self.base.reglages.premier_dossier.to_string(),
            "6000",
            window,
            cx,
        );
        // En mois (12 = 365 jours) : plus parlant que des jours (14/12/2026).
        let dormant = champ(
            ((self.base.reglages.dormant_jours * 12 + 182) / 365)
                .max(1)
                .to_string(),
            "12",
            window,
            cx,
        );
        let moi = champ(self.base.moi.clone(), "Votre prénom", window, cx);
        let marques = self
            .base
            .marques
            .values()
            .map(|m| (m.id.clone(), m.nom.clone()))
            .collect::<Vec<_>>()
            .into_iter()
            .map(|(id, nom)| (id, champ(nom, "Marque", window, cx)))
            .collect();
        let nouvelle = champ(String::new(), "Nouvelle marque", window, cx);
        let debut = champ(
            self.base.reglages.debut_exercice.to_string(),
            "11",
            window,
            cx,
        );
        let ex = crate::pilotage::Exercice::de(
            reelin_socle::screens::commun::today(),
            self.base.reglages.debut_exercice,
        );
        let objectifs = [1, 2, 3].map(|q| {
            let v = self
                .base
                .reglages
                .objectifs
                .get(&ex.cle(q))
                .map(|c| (c / 100).to_string())
                .unwrap_or_default();
            champ(v, "Objectif HT", window, cx)
        });
        self.dialogue = None;
        self.fiche = None;
        if let Some(c) = self.cleis.clone() {
            c.update(cx, |app, cx| {
                if let Some(s) = app.session() {
                    s.tab = reelin_socle::app::Tab::Settings;
                    s.settings_page = crate::screens::reglages::PAGE;
                }
                cx.notify();
            });
        }
        self.reglages = Some(Dialogue::Reglages {
            premier,
            dormant,
            moi,
            marques,
            nouvelle,
            debut,
            objectifs,
            erreur: None,
            reinit: false,
        });
    }

    /// Relit les réglages et les enregistre.
    pub fn enregistrer_reglages(&mut self, cx: &mut Context<Self>) {
        let Some(Dialogue::Reglages {
            premier,
            dormant,
            moi,
            marques,
            nouvelle,
            debut,
            objectifs,
            ..
        }) = &self.reglages
        else {
            return;
        };
        let val = |e: &Entity<InputState>| e.read(cx).value().trim().to_string();
        let (p, d, m, n) = (val(premier), val(dormant), val(moi), val(nouvelle));
        let mois = val(debut);
        let objs: Vec<String> = objectifs
            .iter()
            .map(|e| val(e).replace([' ', '\u{a0}', '\u{202f}', '€'], ""))
            .collect();
        let noms: Vec<(String, String)> =
            marques.iter().map(|(id, e)| (id.clone(), val(e))).collect();
        let quand = maintenant();
        let deja = self
            .cleis
            .as_ref()
            .and_then(|c| c.update(cx, |app, _| reelin_socle::reelin::plus_haut_numero(app)));
        let r: Result<(), reelin_core::Refus> = (|| {
            let p: u32 = p.parse().map_err(|_| {
                reelin_core::Refus::Champ("Premier numéro : un nombre entier.".into())
            })?;
            if p != self.base.reglages.premier_dossier {
                if let Some(max) = deja.filter(|max| p <= *max) {
                    return Err(reelin_core::Refus::NumeroTropBas(max + 1));
                }
                self.base.regler_premier_numero(p, quand)?;
            }
            let d: u32 = d
                .parse::<u32>()
                .map(|m| (m.max(1) * 365 + 6) / 12)
                .map_err(|_| {
                    reelin_core::Refus::Champ("Client dormant : un nombre de mois.".into())
                })?;
            // Les mêmes mois relus donnent les mêmes jours : pas de changement fantôme.
            let d = if (self.base.reglages.dormant_jours * 12 + 182) / 365 == (d * 12 + 182) / 365 {
                self.base.reglages.dormant_jours
            } else {
                d
            };
            if d != self.base.reglages.dormant_jours {
                let mut r = self.base.reglages.clone();
                r.dormant_jours = d.max(1);
                self.base.enregistrer_reglages(r, quand);
            }
            let mois: u32 = mois
                .parse()
                .ok()
                .filter(|m| (1..=12).contains(m))
                .ok_or_else(|| {
                    reelin_core::Refus::Champ("Début d'exercice : un mois, de 1 à 12.".into())
                })?;
            let ex = crate::pilotage::Exercice::de(reelin_socle::screens::commun::today(), mois);
            let mut r = self.base.reglages.clone();
            r.debut_exercice = mois;
            for (i, o) in objs.iter().enumerate() {
                let cle = ex.cle(i + 1);
                if o.is_empty() {
                    r.objectifs.remove(&cle);
                } else {
                    let e: i64 = o.parse().map_err(|_| {
                        reelin_core::Refus::Champ(
                            "Objectif : un montant en euros, sans centimes.".into(),
                        )
                    })?;
                    r.objectifs.insert(cle, e * 100);
                }
            }
            if r != self.base.reglages {
                self.base.enregistrer_reglages(r, quand);
            }
            for (id, nom) in noms {
                if let Some(mk) = self.base.marques.get(&id).cloned()
                    && !nom.is_empty()
                    && mk.nom != nom
                {
                    let mut mk = mk;
                    mk.nom = nom;
                    self.base.enregistrer_marque(mk, quand);
                }
            }
            if !n.is_empty() {
                self.base.enregistrer_marque(
                    reelin_core::Marque {
                        nom: n,
                        couleur: "#8889b0".into(),
                        ..Default::default()
                    },
                    quand,
                );
            }
            Ok(())
        })();
        match r {
            Ok(()) => {
                if !m.is_empty() && m != self.base.moi {
                    self.base.moi = m.clone();
                    crate::store::ecrire_moi(&m);
                    reelin_core::demo::rafraichir(&mut self.base, maintenant());
                }
                if let Some(Dialogue::Reglages { erreur, .. }) = &mut self.reglages {
                    *erreur = None;
                }
                self.toast = Some("Réglages enregistrés".into());
            }
            Err(e) => {
                if let Some(Dialogue::Reglages { erreur, .. }) = &mut self.reglages {
                    *erreur = Some(e.to_string());
                }
            }
        }
        cx.notify();
    }

    pub fn piste_visible(&self, l: &reelin_core::Piste, cx: &Context<Self>) -> bool {
        let q = reelin_core::texte::fold(&self.recherche.read(cx).value());
        let ok_filtre = match &self.filtre_pistes {
            FiltrePistes::Ajouts(lot) => l.lot.as_ref() == Some(lot),
            FiltrePistes::MonTableau
            | FiltrePistes::Trouver
            | FiltrePistes::Equipe
            | FiltrePistes::Toutes => true,
            FiltrePistes::Miennes => self
                .base
                .qui()
                .est(&l.responsable, l.responsable_id.as_deref()),
            FiltrePistes::Marque(m) => &l.marque == m,
            FiltrePistes::Reserve => l.en_reserve(),
            FiltrePistes::AVerifier => l.a_verifier,
            FiltrePistes::Dormants | FiltrePistes::Opposees => true,
        };
        if !ok_filtre {
            return false;
        }
        if q.trim().is_empty() {
            return true;
        }
        let p = self.base.personnes.get(&l.personne);
        let societe = p.and_then(|p| p.societe.as_deref());
        let texte = reelin_core::texte::fold(&format!(
            "{} {} {}",
            p.map(|p| p.nom_complet()).unwrap_or_default(),
            p.map(|p| p.poste.clone()).unwrap_or_default(),
            self.base.nom_societe(societe)
        ));
        q.split_whitespace().all(|w| texte.contains(w))
    }
}

impl ReelinApp {
    /// Un mouvement ou une touche : l'inactivité repart de zéro dans la session du socle.
    fn activite(&mut self, cx: &mut Context<Self>) {
        if let Some(c) = self.cleis.clone() {
            c.update(cx, |a, _| a.touch_activity());
        }
    }
}

impl Render for ReelinApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ecrire(cx);
        // Reelin reste ouvert la nuit : la journée suit le calendrier.
        let jour = chrono::Local::now().format("%Y-%m-%d").to_string();
        if jour != self.aujourdhui {
            self.annee = jour[..4].parse().unwrap_or(self.annee);
            self.aujourdhui = jour;
        }
        self.rafraichir_fiche(window, cx);
        let veut_reglages = self.reglages.is_none()
            && self.cleis.as_ref().is_some_and(|c| {
                matches!(&c.read(cx).phase, reelin_socle::app::Phase::Main(s)
                    if s.tab == reelin_socle::app::Tab::Settings)
            });
        if veut_reglages {
            let page = self.cleis.as_ref().and_then(|c| match &c.read(cx).phase {
                reelin_socle::app::Phase::Main(s) => Some(s.settings_page),
                _ => None,
            });
            self.dialogue_reglages(window, cx);
            if let (Some(c), Some(page)) = (self.cleis.clone(), page) {
                c.update(cx, |a, _| {
                    if let Some(s) = a.session() {
                        s.settings_page = page;
                    }
                });
            }
        }
        // « Créer un dossier » cliqué dans la facturation : la fenêtre de Reelin (client d'abord).
        let demande = self.cleis.clone().and_then(|c| {
            c.update(cx, |a, _| {
                a.session().and_then(|s| s.billing.ui.reelin_demande.take())
            })
        });
        if demande == Some("nouveau-dossier") {
            self.dialogue_nouveau_dossier(None, window, cx);
        }
        if demande == Some("habillage") {
            self.ouvrir_page_reglages(crate::screens::reglages::HABILLAGE, window, cx);
        }
        // « Changer de marque… » d'un dossier, choisi dans la facturation (19/12/2026).
        let marque = self.cleis.clone().and_then(|c| {
            c.update(cx, |a, _| {
                a.session().and_then(|s| s.billing.ui.reelin_marque.take())
            })
        });
        if let Some((page, nom)) = marque {
            self.changer_marque_dossier(&page.to_string(), nom.as_deref(), cx);
        }
        // Le contour du plateau suit la couleur d'accent (charte, D-47 revu le 16/12) ; le bac
        // à sable se signale par son badge TEST.
        let t = tokens(cx).clone();
        // Vrai coffre pas encore ouvert (D-55) : l'écran d'accueil ou d'ouverture de Cleis.
        let ferme = self
            .cleis
            .clone()
            .filter(|c| !matches!(c.read(cx).phase, reelin_socle::app::Phase::Main(_)));
        // Les dialogues de la session (clé de récupération, organisation…), au-dessus de tout.
        let dialogues_session = match (&ferme, self.cleis.clone()) {
            (None, Some(c)) => crate::connexion::dialogues(&c, window, cx),
            _ => vec![],
        };
        // La connexion à l'entreprise (`connexion`) : serveur injoignable, première lecture,
        // accès bloqué, onglet verrouillé par la règle de l'organisation, passage sur le serveur.
        let etat = match (&ferme, &self.cleis) {
            (None, Some(c)) => Some(crate::connexion::etat(self.lieu, c, cx)),
            _ => None,
        };
        if let Some(crate::connexion::Etat::Injoignable { .. }) = etat {
            self.tic_connexion(cx);
        }
        let scene_connexion = etat
            .as_ref()
            .and_then(|e| crate::screens::connexion::scene(self, e, &t, cx));
        let verrouille = self.reglages.is_none()
            && self
                .cleis
                .as_ref()
                .is_some_and(|c| crate::connexion::verrouille(c, self.onglet, cx));
        if !verrouille && let Some(c) = &self.cleis {
            crate::connexion::oublier_carte(c, cx);
        }
        let passage = self
            .cleis
            .as_ref()
            .and_then(|c| crate::connexion::passage(c, cx))
            .map(|h| crate::screens::connexion::passage(&h, &t, cx));
        let page: gpui_kit::AnyElement = if let Some(c) = ferme {
            div().size_full().child(c).into_any_element()
        } else if let Some(s) = scene_connexion {
            s.into_any_element()
        } else if verrouille {
            crate::screens::connexion::verrou(self, &t, window, cx)
        } else if self.reglages.is_some() {
            crate::screens::reglages::render(self, &t, window, cx)
        } else {
            match self.onglet {
                Onglet::Journee => {
                    crate::screens::journee::render(self, &t, window, cx).into_any_element()
                }
                Onglet::Prospection => {
                    crate::screens::prospection::render(self, &t, window, cx).into_any_element()
                }
                Onglet::Contacts => match &self.cleis {
                    Some(c) => crate::facturation::contacts(c, window, cx),
                    None => crate::screens::a_venir(self, &t).into_any_element(),
                },
                Onglet::Dossiers => match self.cleis.clone() {
                    Some(c) => {
                        // Le catalogue montre les marques de Reelin (D-43).
                        let m: Vec<_> = self
                            .base
                            .marques
                            .values()
                            .map(|m| (m.nom.clone(), crate::kit::brand_color(&t, &m.couleur)))
                            .collect();
                        // La marque de chaque dossier, et l'exercice pour les périodes.
                        let md: std::collections::HashMap<String, (String, gpui_kit::Hsla)> = self
                            .base
                            .dossiers
                            .values()
                            .filter_map(|d| {
                                let m = self.base.marques.get(d.marque.as_deref()?)?;
                                Some((
                                    d.id.clone(),
                                    (m.nom.clone(), crate::kit::brand_color(&t, &m.couleur)),
                                ))
                            })
                            .collect();
                        reelin_socle::reelin::regler_debut_exercice(
                            self.base.reglages.debut_exercice,
                        );
                        // L'habillage des documents de chaque dossier (« PdfDevis »).
                        self.habillages_pour_facturation(cx);
                        c.update(cx, |a, _| {
                            if let Some(s) = a.session() {
                                s.billing.ui.marques = m;
                                s.billing.ui.marque_dossier = md;
                            }
                        });
                        crate::facturation::vue(&c, window, cx)
                    }
                    None => crate::screens::a_venir(self, &t).into_any_element(),
                },
                Onglet::Pilotage => {
                    crate::screens::pilotage::render(self, &t, window, cx).into_any_element()
                }
            }
        };
        let dialogue = crate::screens::dialogues::render(self, &t, window, cx);
        // Les messages de la facturation (socle de Cleis : « PDF enregistré », erreurs…) sont
        // montrés comme ceux de Reelin (18/12/2026 : ils ne s'affichaient nulle part).
        let toast = self.toast.clone().or_else(|| {
            self.cleis.as_ref().and_then(|c| match &c.read(cx).phase {
                reelin_socle::app::Phase::Main(s) => s.toast.as_ref().map(|m| m.to_string()),
                _ => None,
            })
        });
        div()
            .size_full()
            // L'inactivité (verrouillage du coffre, code redemandé par l'organisation) se compte
            // depuis le dernier mouvement ou la dernière touche, comme dans Cleis.
            .on_mouse_move(cx.listener(|this, _, _, cx| this.activite(cx)))
            .capture_key_down(cx.listener(|this, _, _, cx| this.activite(cx)))
            .flex()
            // La scène d'abord, la barre du haut ensuite, en ordre inversé : la barre se peint
            // après la scène, et l'onglet actif couvre son trait (comme dans Cleis).
            .flex_col_reverse()
            .bg(t.chrome)
            .text_color(t.text)
            .text_size(TEXT_MD)
            .font_family(FONT)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .mx(px(6.))
                    .mb(px(6.))
                    .border_1()
                    .border_color(t.stage_line)
                    .rounded(px(10.))
                    .overflow_hidden()
                    .relative()
                    .flex()
                    .bg(t.bg)
                    .child(page)
                    .children(passage)
                    .child(ui::corner_caps(10., t.chrome, t.stage_line))
                    .when_some(toast, |d, msg| {
                        d.child(
                            div()
                                .absolute()
                                .bottom(px(16.))
                                .left_0()
                                .right_0()
                                .flex()
                                .justify_center()
                                .child(
                                    div()
                                        .id("toast")
                                        .px(px(14.))
                                        .py(px(8.))
                                        .rounded(RADIUS_LG)
                                        .bg(t.surface_raised)
                                        .border_1()
                                        .border_color(t.line_strong)
                                        .text_size(TEXT_SM)
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.toast = None;
                                            if let Some(c) = this.cleis.clone() {
                                                c.update(cx, |a, _| {
                                                    if let Some(s) = a.session() {
                                                        s.toast = None;
                                                    }
                                                });
                                            }
                                            cx.notify();
                                        }))
                                        .child(msg),
                                ),
                        )
                    }),
            )
            .child(ui::title_bar(&t, window, topbar(self, &t, cx)))
            .when_some(dialogue, |d, dlg| d.relative().child(dlg))
            .when(!dialogues_session.is_empty(), |d| {
                d.relative().children(dialogues_session)
            })
    }
}

/// L'entreprise ouverte et son menu (D-60, retour du 18/12/2026 : on ne voyait pas si c'était un
/// menu ou une session). Un bouton bordé, avec ▾ : les entreprises de ce poste, le bac à sable,
/// « Ajouter une organisation… ». Badge TEST pour une entreprise d'essai.
fn entreprise(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> impl IntoElement {
    let essai = app.en_essai();
    let nom = app.nom_entreprise(cx);
    let ouvert = app.menu_entreprise;
    let bouton = div()
        .id("entreprise")
        .no_drag()
        .h(px(26.))
        .pl(px(8.))
        .pr(px(6.))
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded(RADIUS_MD)
        .border_1()
        .border_color(if ouvert { t.line_strong } else { t.line })
        .when(ouvert, |d| d.bg(t.surface_hover))
        .cursor_pointer()
        .hover(|d| d.bg(t.surface_hover).border_color(t.line_strong))
        .when(essai, |d| d.child(badge_test(t)))
        .child(
            div()
                .min_w_0()
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .text_size(TEXT_SM)
                .font_weight(W_MEDIUM)
                .text_color(t.text)
                .child(nom),
        )
        .child(ui::icon("chevron", 12., t.text_muted))
        .tooltip(ui::tip(if essai {
            "Organisation d'essai : changer d'organisation"
        } else {
            "Changer d'organisation"
        }))
        .on_click(cx.listener(|this, _, _, cx| {
            let vient_de_fermer = this
                .menu_ferme
                .is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(300));
            if !vient_de_fermer {
                this.menu_entreprise = !this.menu_entreprise;
            }
            cx.notify();
        }));
    div().relative().min_w_0().child(bouton).when(ouvert, |d| {
        d.child(ui::popup_below_left(menu_entreprise(app, t, cx), px(26.)))
    })
}

/// Le badge des entreprises d'essai.
fn badge_test(t: &Tokens) -> Div {
    div()
        .flex_none()
        .h(px(16.))
        .px(px(5.))
        .rounded(RADIUS_SM)
        .bg(t.warning_bg)
        .text_color(t.warning_text)
        .text_size(TEXT_XS)
        .font_weight(ui::W_STRONG)
        .flex()
        .items_center()
        .child("TEST")
}

/// Le menu d'entreprise : une ligne par entreprise de ce poste (coche sur celle ouverte), le bac
/// à sable, puis les actions.
fn menu_entreprise(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let ferme = app.coffre_ferme(cx);
    let reel = app.lieu == crate::entreprise::Lieu::Reel;
    let ligne = |id: SharedString, nom: String, active: bool, essai: bool, aide: String| {
        ui::menu_item(id, t, None, "", false)
            .child(
                div()
                    .w(px(14.))
                    .flex_none()
                    .when(active, |d| d.child(ui::icon("check", 14., t.accent_text))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .when(active, |d| d.font_weight(W_MEDIUM))
                    .child(nom),
            )
            .when(essai, |d| d.child(badge_test(t)))
            .tooltip(ui::tip(aide))
    };
    let mut m = ui::menu_box(t)
        .relative()
        .w(px(260.))
        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
            if this.menu_entreprise {
                this.menu_entreprise = false;
                this.menu_ferme = Some(std::time::Instant::now());
                cx.notify();
            }
        }))
        .child(
            div()
                .px(px(8.))
                .pt(px(4.))
                .pb(px(2.))
                .text_size(TEXT_XS)
                .text_color(t.text_faint)
                .child("Organisations"),
        );
    for f in crate::entreprise::entreprises() {
        let active = reel && f.id == app.coffre;
        let aide = if f.adresse.is_empty() {
            "Vos données sur le serveur de l'organisation".to_owned()
        } else {
            format!("Serveur {}", f.adresse)
        };
        let id = f.id.clone();
        m = m.child(
            ligne(
                SharedString::from(format!("ent-menu-{}", f.id)),
                nom_fiche(&f),
                active,
                f.essai,
                aide,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.menu_entreprise = false;
                this.ouvrir_coffre(&id, cx);
                cx.notify();
            })),
        );
    }
    m = m.child(
        ligne(
            "ent-menu-bac".into(),
            "Bac à sable".into(),
            !reel,
            false,
            "Données fictives sur ce poste, pour essayer et développer".into(),
        )
        .child(
            div()
                .text_size(TEXT_XS)
                .text_color(t.text_faint)
                .child("local"),
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.menu_entreprise = false;
            if this.lieu != crate::entreprise::Lieu::Essai {
                this.changer_entreprise(crate::entreprise::Lieu::Essai, cx);
            }
            cx.notify();
        })),
    );
    m = m.child(div().my(px(4.)).h(px(1.)).bg(t.line)).child(
        ui::menu_item(
            "ent-menu-ajout",
            t,
            Some("plus"),
            "Ajouter une organisation…",
            false,
        )
        .tooltip(ui::tip(
            "Avec l'adresse de son serveur et un code d'invitation",
        ))
        .on_click(cx.listener(|this, _, window, cx| {
            this.menu_entreprise = false;
            this.ajouter_organisation(window, cx);
            cx.notify();
        })),
    );
    if !ferme {
        m = m.child(
            ui::menu_item(
                "ent-menu-reglages",
                t,
                Some("building"),
                crate::screens::reglages::ORGANISATIONS,
                false,
            )
            .on_click(cx.listener(|this, _, window, cx| {
                this.menu_entreprise = false;
                this.ouvrir_page_reglages(crate::screens::reglages::ORGANISATIONS, window, cx);
                cx.notify();
            })),
        );
    }
    m
}

/// Le symbole et le nom de Reelin (kit de marque du 14/12/2026), clairs sur fond sombre.
/// La moitié gauche (ou droite) d'un onglet, pendant qu'on en glisse un : un trait à son bord
/// montre où il ira ; lâché là, il passe avant `avant` (`None` : à la fin).
fn zone_onglet(
    id: &str,
    gauche: bool,
    avant: Option<Onglet>,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> impl IntoElement {
    let trait_ = t.accent_text;
    div()
        .id(SharedString::from(id.to_owned()))
        .absolute()
        .top_0()
        .bottom_0()
        .w(gpui_kit::relative(0.5))
        .when(gauche, |d| d.left_0())
        .when(!gauche, |d| d.right_0())
        .drag_over::<reelin_socle::screens::dnd::DraggedTab>(move |d, _, _, _| {
            if gauche {
                d.border_l_2().border_color(trait_)
            } else {
                d.border_r_2().border_color(trait_)
            }
        })
        .on_drop(cx.listener(
            move |this, dt: &reelin_socle::screens::dnd::DraggedTab, _, cx| {
                cx.stop_propagation();
                if let Some(g) = Onglet::depuis(&dt.id) {
                    this.ordre_onglets = Onglet::inserer(&this.ordre_onglets, g, avant);
                    crate::store::ecrire_onglets(
                        &this
                            .ordre_onglets
                            .iter()
                            .map(|o| o.cle())
                            .collect::<Vec<_>>()
                            .join(","),
                    );
                    cx.notify();
                }
            },
        ))
}

fn marque(t: &Tokens) -> Div {
    use std::sync::{Arc, OnceLock};
    static IMAGES: OnceLock<[Arc<gpui_kit::Image>; 4]> = OnceLock::new();
    let [sym, sym_inv, mot, mot_inv] = IMAGES.get_or_init(|| {
        let png = |b: &'static [u8]| {
            Arc::new(gpui_kit::Image::from_bytes(
                gpui_kit::ImageFormat::Png,
                b.to_vec(),
            ))
        };
        [
            png(include_bytes!("../assets/symbole-couleur.png")),
            png(include_bytes!("../assets/symbole-inverse.png")),
            png(include_bytes!("../assets/wordmark.png")),
            png(include_bytes!("../assets/wordmark-inverse.png")),
        ]
    });
    let sombre = t.mode == reelin_socle::theme::Mode::Dark;
    div()
        .flex()
        .items_center()
        .flex_none()
        .gap(px(7.))
        .child(
            gpui_kit::img(if sombre { sym_inv.clone() } else { sym.clone() })
                .h(px(18.))
                .w(px(18. * 66. / 54.)),
        )
        .child(
            gpui_kit::img(if sombre { mot_inv.clone() } else { mot.clone() })
                .h(px(14.))
                .w(px(14. * 132. / 43.)),
        )
}

fn topbar(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let mut nav = div().flex().items_end().h_full().gap(px(2.));
    // Vrai coffre fermé : ni onglets ni réglages tant qu'il n'est pas ouvert.
    let ferme = app.coffre_ferme(cx);
    // Entreprise pas lisible (serveur injoignable…) : onglets grisés, sans clic.
    let terne = !ferme
        && app.cleis.as_ref().is_some_and(|c| {
            matches!(
                crate::connexion::etat(app.lieu, c, cx),
                crate::connexion::Etat::Injoignable { .. }
                    | crate::connexion::Etat::Connexion
                    | crate::connexion::Etat::Bloquee
            )
        });
    for &o in &app.ordre_onglets {
        if ferme {
            break;
        }
        let cadenas = !terne
            && app
                .cleis
                .as_ref()
                .is_some_and(|c| crate::connexion::verrouille(c, o, cx));
        let libelle = div()
            .relative()
            .flex()
            .items_center()
            .gap(px(6.))
            .when(cadenas, |d| d.child(ui::icon("lock", 12., t.text_faint)))
            .child(o.libelle());
        if terne {
            nav = nav.child(
                div()
                    .id(SharedString::from(format!("tab-{o:?}")))
                    .h(px(32.))
                    .px(px(16.))
                    .flex()
                    .items_center()
                    .font_weight(W_MEDIUM)
                    .text_color(t.text_faint)
                    .opacity(0.5)
                    .child(o.libelle()),
            );
            continue;
        }
        let active = app.onglet == o && app.reglages.is_none();
        let base = div()
            .id(SharedString::from(format!("tab-{o:?}")))
            .h(px(32.))
            .px(px(16.))
            .flex()
            .items_center()
            .font_weight(W_MEDIUM)
            .no_drag()
            .relative()
            .on_drag(
                reelin_socle::screens::dnd::DraggedTab {
                    id: o.cle().into(),
                    label: o.libelle().into(),
                },
                {
                    let ghost = t.clone();
                    move |d, _, _, cx| {
                        let (l, tt) = (d.label.clone(), ghost.clone());
                        cx.new(|_| reelin_socle::screens::dnd::TabGhost(l, tt))
                    }
                },
            );
        let el = if active {
            base.h(px(33.))
                .mb(px(-1.))
                .relative()
                .text_color(t.accent_text)
                .child(tab_shape(t))
                .child(libelle)
        } else {
            base.text_color(t.text_muted)
                .rounded_t(px(8.))
                .hover(|d| d.text_color(t.text).bg(t.surface_hover))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _window, cx| {
                    this.garder_message(cx);
                    this.reglages = None;
                    this.onglet = o;
                    this.vue_facturation(cx);
                    cx.notify();
                }))
                .child(libelle)
        };
        // Glissés de côté, les onglets changent d'ordre (comme dans Cleis, D-161 de Cleis) ; un
        // trait montre où l'onglet ira, extrémités comprises (19/12/2026).
        let suivant = app
            .ordre_onglets
            .iter()
            .skip_while(|x| **x != o)
            .nth(1)
            .copied();
        let el = el
            .child(zone_onglet(&format!("tab-g-{o:?}"), true, Some(o), t, cx))
            .child(zone_onglet(&format!("tab-d-{o:?}"), false, suivant, t, cx));
        nav = nav.child(el);
    }
    // La barre de titre laisse déjà la place des boutons de fenêtre (78 px sur Mac, 12 ailleurs) :
    // pas de marge en plus (14/12/2026). Symbole, nom et entreprise sur le même axe.
    // Sur Mac, un peu d'air après les boutons de la fenêtre.
    let left = div()
        .h(TOPBAR_H)
        .min_w_0()
        .flex()
        .items_center()
        .when(cfg!(target_os = "macos"), |d| d.pl(px(10.)))
        .child(marque(t))
        .child(
            div()
                .flex_none()
                .w(px(1.))
                .h(px(16.))
                .mx(px(10.))
                .bg(t.line_strong),
        )
        .child(entreprise(app, t, cx));
    let version = app.mise_a_jour.as_ref().map(|r| {
        let label = if app.maj_en_cours {
            "Installation…".to_owned()
        } else {
            format!("Version {}", r.version)
        };
        bouton("maj", t, BtnKind::Default, &label)
            .no_drag()
            .child(ui::icon("download", 14., t.text_muted))
            .tooltip(ui::tip("Installer la nouvelle version ; Reelin se relance"))
            .on_click(cx.listener(|this, _, _, cx| {
                if !this.maj_en_cours {
                    this.installer_version(cx);
                }
                cx.notify();
            }))
    });
    // Le voyant de connexion au serveur, comme dans Cleis (retour du 18/12/2026) : vraies
    // entreprises seulement, le bac à sable n'a pas de serveur.
    let voyant = if app.lieu == crate::entreprise::Lieu::Reel && !ferme {
        app.cleis
            .clone()
            .and_then(|c| crate::connexion::voyant(&c, cx))
    } else {
        None
    };
    let right = div()
        .flex()
        .items_center()
        .justify_end()
        .gap(px(6.))
        .pr(px(8.))
        .when_some(version, |d, b| d.child(b))
        .when_some(voyant, |d, v| d.child(v))
        .when(!ferme, |d| {
            d.child(
                div()
                    .id("reglages")
                    .no_drag()
                    .tooltip(ui::tip("Réglages"))
                    .child(
                        ui::icon_button("reglages-btn", t, "gear", false)
                            .when(app.reglages.is_some(), |d| d.bg(t.accent_soft)),
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.reglages.is_some() {
                            this.reglages = None;
                            this.vue_facturation(cx);
                        } else {
                            this.garder_message(cx);
                            this.dialogue_reglages(window, cx);
                        }
                        cx.notify();
                    })),
            )
        })
        .child(
            div()
                .id("moi")
                .tooltip(ui::tip(app.base.moi.clone()))
                .child(ui::avatar(t, &initiales(&app.base.moi), 26.)),
        );
    div()
        .size_full()
        .flex()
        .items_end()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .items_end()
                .child(left),
        )
        .child(nav)
        .child(
            div()
                .flex_1()
                .h_full()
                .flex()
                .items_center()
                .justify_end()
                .child(right),
        )
}

pub fn initiales(nom: &str) -> String {
    nom.split_whitespace()
        .filter_map(|w| w.chars().next())
        .take(2)
        .collect::<String>()
        .to_uppercase()
}

/// L'onglet actif (charte § 5) : il s'évase dans la scène, comme dans Cleis.
fn tab_shape(t: &Tokens) -> impl IntoElement {
    let (fill, line) = (t.bg, t.stage_line);
    gpui_kit::canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            use gpui_kit::{PathBuilder, point};
            let r = 8.;
            let (x0, y0) = (f32::from(b.origin.x), f32::from(b.origin.y));
            let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
            let base = y0 + h - 0.5;
            let (l, rt) = (x0 + r + 0.5, x0 + w - r - 0.5);
            let top = y0 + 0.5;
            let p = |x: f32, y: f32| point(px(x), px(y));
            let outline = |mut pb: PathBuilder| {
                pb.move_to(p(x0, base));
                pb.curve_to(p(l, base - r), p(l, base));
                pb.line_to(p(l, top + r));
                pb.curve_to(p(l + r, top), p(l, top));
                pb.line_to(p(rt - r, top));
                pb.curve_to(p(rt, top + r), p(rt, top));
                pb.line_to(p(rt, base - r));
                pb.curve_to(p(x0 + w, base), p(rt, base));
                pb
            };
            let mut area = outline(PathBuilder::fill());
            area.line_to(p(x0 + w, y0 + h + 2.));
            area.line_to(p(x0, y0 + h + 2.));
            area.close();
            if let Ok(path) = area.build() {
                window.paint_path(path, fill);
            }
            if let Ok(path) = outline(PathBuilder::stroke(px(1.))).build() {
                window.paint_path(path, line);
            }
        },
    )
    .absolute()
    .top_0()
    .bottom_0()
    .left(px(-8.))
    .right(px(-8.))
}

/// Bouton de la charte avec son libellé.
pub fn bouton(id: &str, t: &Tokens, kind: BtnKind, texte: &str) -> gpui_kit::Stateful<Div> {
    ui::button(SharedString::from(id.to_owned()), t, kind, false).child(texte.to_owned())
}

#[cfg(test)]
mod tests_onglets {
    use super::Onglet;

    #[test]
    fn ordre_relu_et_complete() {
        assert_eq!(Onglet::ordre(""), Onglet::TOUS.to_vec());
        let o = Onglet::ordre("pilotage, journee,inconnu,pilotage");
        assert_eq!(
            o,
            [
                Onglet::Pilotage,
                Onglet::Journee,
                Onglet::Prospection,
                Onglet::Contacts,
                Onglet::Dossiers
            ]
        );
    }

    #[test]
    fn glisser() {
        let t = Onglet::TOUS.to_vec();
        // Pilotage lâché avant Prospection.
        assert_eq!(
            Onglet::inserer(&t, Onglet::Pilotage, Some(Onglet::Prospection)),
            [
                Onglet::Journee,
                Onglet::Pilotage,
                Onglet::Prospection,
                Onglet::Contacts,
                Onglet::Dossiers
            ]
        );
        // Ma journée lâchée entre Contacts et Dossiers.
        assert_eq!(
            Onglet::inserer(&t, Onglet::Journee, Some(Onglet::Dossiers)),
            [
                Onglet::Prospection,
                Onglet::Contacts,
                Onglet::Journee,
                Onglet::Dossiers,
                Onglet::Pilotage
            ]
        );
        // Aux extrémités : en premier, et à la fin.
        assert_eq!(
            Onglet::inserer(&t, Onglet::Pilotage, Some(Onglet::Journee))[0],
            Onglet::Pilotage
        );
        assert_eq!(
            Onglet::inserer(&t, Onglet::Journee, None).last(),
            Some(&Onglet::Journee)
        );
        // Lâché à sa place : rien ne bouge.
        assert_eq!(
            Onglet::inserer(&t, Onglet::Contacts, Some(Onglet::Dossiers)),
            t
        );
    }
}
