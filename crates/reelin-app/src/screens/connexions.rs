//! Réglages › Connexions (maquettes « Connexions », « ConnexionRegler », « MesConnexions ») : ce
//! qui relie Reelin au dehors, un service par ligne, et le seul endroit où cela se règle. Les
//! autres écrans disent l'état et mènent ici. « Mes connexions » est la page de chacun.
//!
//! Une ligne ne dit que ce que Reelin sait : pas d'échange noté, pas de date.

use crate::app::{Onglet, ReelinApp};
use crate::kit::{self, clic};
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, SharedString, Window, div, px};
use reelin_core::electronique::Etape;
use reelin_core::export::{Contenu, Modele, Periode};
use reelin_core::ia::dollars;
use reelin_core::rules::{date_courte, jour_de};
use reelin_socle::app::Session;
use reelin_socle::billing as b;
use reelin_socle::screens::billing::View;
use reelin_socle::theme::*;
use reelin_socle::ui::{self, BtnKind, Tone, W_MEDIUM, W_STRONG};

/// Largeur du panneau « Régler ».
const PANNEAU: f32 = 600.;
const COL_FLUX: f32 = 180.;
const COL_ETAT: f32 = 88.;
const COL_QUAND: f32 = 156.;
const COL_REGLER: f32 = 68.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    Courriel,
    Boite,
    Factures,
    Compta,
    Paie,
    Ia,
}

impl Service {
    pub const TOUS: [Service; 6] = [
        Service::Courriel,
        Service::Boite,
        Service::Factures,
        Service::Compta,
        Service::Paie,
        Service::Ia,
    ];

    fn cle(self) -> &'static str {
        match self {
            Service::Courriel => "courriel",
            Service::Boite => "boite",
            Service::Factures => "factures",
            Service::Compta => "compta",
            Service::Paie => "paie",
            Service::Ia => "ia",
        }
    }

    fn nom(self) -> &'static str {
        match self {
            Service::Courriel => "E-mails et agenda",
            Service::Boite => "Boîte partagée",
            Service::Factures => "Facturation électronique",
            Service::Compta => "Comptabilité",
            Service::Paie => "Paie",
            Service::Ia => "IA",
        }
    }

    fn icone(self) -> &'static str {
        match self {
            Service::Courriel => "mail",
            Service::Boite => "users",
            Service::Factures => "receipt",
            Service::Compta => "table",
            Service::Paie => "wallet",
            Service::Ia => "sparkle",
        }
    }

    /// Ce qui entre dans Reelin, ce qui en sort ; vide : rien.
    fn flux(self) -> (&'static str, &'static str) {
        match self {
            Service::Courriel => ("E-mails et rendez-vous", "E-mails écrits dans Reelin"),
            Service::Boite => ("Contacts", "Devis et factures envoyés"),
            Service::Factures => ("Statuts, factures reçues", "Factures émises"),
            Service::Compta => ("", "Factures et achats"),
            Service::Paie => ("", "Temps"),
            Service::Ia => ("Prospects, textes proposés", "Ce que vous demandez"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Etat {
    Reliee,
    ARevoir,
    ARegler,
    ParFichier,
    /// Bac à sable et organisation d'essai : rien ne sort.
    Simulee,
    /// La liaison n'est pas encore écrite.
    AVenir,
}

impl Etat {
    fn puce(self, t: &Tokens) -> Div {
        let (ton, nom) = match self {
            Etat::Reliee => (Tone::Ok, "Reliée"),
            Etat::ARevoir => (Tone::Warn, "À revoir"),
            Etat::ARegler => (Tone::Set, "À régler"),
            Etat::ParFichier => (Tone::Neutral, "Par fichier"),
            Etat::Simulee => (Tone::Warn, "Simulée"),
            Etat::AVenir => (Tone::Neutral, "À venir"),
        };
        ui::chip(t, ton, nom, false)
    }
}

/// Où en est un service.
pub struct Ligne {
    /// Le compte, la plateforme ou le format, sous son nom.
    pub avec: String,
    pub etat: Etat,
    /// Le dernier échange connu ; vide : aucun.
    pub quand: String,
    pub detail: String,
}

impl Ligne {
    fn neuve(avec: impl Into<String>, etat: Etat, detail: impl Into<String>) -> Self {
        Ligne {
            avec: avec.into(),
            etat,
            quand: String::new(),
            detail: detail.into(),
        }
    }
}

fn boite(s: &Session) -> Ligne {
    let m = reelin_socle::mailbox::of_shown(s);
    let mut l = match &m {
        None if s.essai => Ligne::neuve("", Etat::Simulee, "Aucun envoi"),
        None => Ligne::neuve("", Etat::ARegler, "Aucune boîte reliée"),
        Some(m) => {
            let etat = if s.essai {
                Etat::Simulee
            } else if m.last_error.is_some() {
                Etat::ARevoir
            } else {
                Etat::Reliee
            };
            let detail = match etat {
                Etat::ARevoir => "Boîte injoignable",
                Etat::Simulee => "Aucun envoi",
                _ => "",
            };
            Ligne::neuve(m.shared_or_account(), etat, detail)
        }
    };
    if let Some(m) = m.filter(|m| m.last_at > 0) {
        l.quand = reelin_socle::screens::commun::ago(m.last_at);
    }
    l
}

fn factures(s: &Session) -> Ligne {
    let envois = b::envois(s);
    let attendent = envois
        .iter()
        .filter(|e| e.etape == Etape::Bloque || !e.erreur.is_empty())
        .count();
    let st = b::settings(s);
    let simulee = reelin_socle::plateforme::nom(s);
    let nom = simulee
        .or(reelin_core::plateformes::nom(&st))
        .unwrap_or_default();
    let mut l = match (simulee, st.plateforme.is_empty()) {
        (Some(_), _) => Ligne::neuve(nom, Etat::Simulee, "Rien n'est transmis"),
        (None, true) => Ligne::neuve("", Etat::ARegler, "Plateforme à choisir"),
        (None, false) => Ligne::neuve(nom, Etat::ParFichier, "Dépôt à la main"),
    };
    if attendent > 0 {
        l.etat = Etat::ARevoir;
        l.detail = if attendent == 1 {
            "1 facture attend".into()
        } else {
            format!("{attendent} factures attendent")
        };
    }
    if let Some(q) = envois
        .iter()
        .flat_map(|e| e.historique.iter().map(|h| h.quand))
        .max()
    {
        l.quand = reelin_socle::screens::commun::ago(q);
    }
    l
}

fn ia(app: &ReelinApp) -> Ligne {
    let ias = &app.base.droits.ias;
    if ias.is_empty() {
        return Ligne::neuve("", Etat::ARegler, "Aucune clé");
    }
    let noms: Vec<_> = ias.iter().map(|x| x.nom.as_str()).collect();
    let simulee = ias
        .iter()
        .all(|x| x.modele == reelin_core::simulation::MODELE);
    let echec = matches!(&app.ia.essai, Some((id, Err(_))) if ias.iter().any(|x| x.id == *id));
    let etat = match (echec, simulee) {
        (true, _) => Etat::ARevoir,
        (_, true) => Etat::Simulee,
        _ => Etat::Reliee,
    };
    let detail = match etat {
        Etat::ARevoir => "Le dernier essai a échoué".to_owned(),
        Etat::Simulee => "Réponses fictives".to_owned(),
        _ => {
            let depense: u64 = ias
                .iter()
                .map(|x| app.base.depense_du_mois(&x.id, &app.aujourdhui))
                .sum();
            let plafond: u32 = ias.iter().map(|x| x.plafond / 100).sum();
            format!("{} sur {plafond} $ ce mois-ci", dollars(depense))
        }
    };
    let mut l = Ligne::neuve(noms.join(", "), etat, detail);
    let dernier = app
        .base
        .depenses
        .values()
        .filter(|d| ias.iter().any(|x| x.id == d.ia))
        .map(|d| d.quand)
        .max();
    if let Some(q) = dernier {
        l.quand = date_courte(&jour_de(q), app.annee);
    }
    l
}

/// L'état d'un service, d'après ce que Reelin sait.
pub fn ligne(app: &ReelinApp, x: Service, cx: &gpui_kit::App) -> Ligne {
    let sans = || Ligne::neuve("", Etat::ARegler, "");
    match x {
        Service::Courriel => Ligne::neuve("Microsoft 365", Etat::AVenir, "Envoi noté à la main"),
        Service::Boite => app.session(cx).map_or_else(sans, boite),
        Service::Factures => app.session(cx).map_or_else(sans, factures),
        Service::Compta | Service::Paie => Ligne::neuve("Excel ou CSV", Etat::ParFichier, ""),
        Service::Ia => ia(app),
    }
}

// ------------------------------------------------------------------ la page

fn reserve(t: &Tokens) -> Div {
    ui::section(t).child(kit::faint(
        t,
        "Réservé aux administrateurs de l'organisation.",
    ))
}

pub fn page(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let corps = div().flex().flex_col().gap(px(16.));
    let titre = ui::page_heading(super::reglages::CONNEXIONS);
    if !app.facturation_admin(cx) {
        return corps.child(titre).child(reserve(t));
    }
    let lignes = Service::TOUS.map(|x| (x, ligne(app, x, cx)));
    let a_revoir = lignes
        .iter()
        .filter(|(_, l)| l.etat == Etat::ARevoir)
        .count();
    let mut table = div()
        .flex()
        .flex_col()
        .bg(t.surface_raised)
        .border_1()
        .border_color(t.line)
        .rounded(RADIUS_LG)
        .child(tete(t));
    for (x, l) in lignes {
        table = table.child(rangee(x, &l, t, cx));
    }
    corps
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(titre)
                .when(a_revoir > 0, |d| {
                    d.child(ui::chip(
                        t,
                        Tone::Warn,
                        format!("{a_revoir} à revoir"),
                        false,
                    ))
                }),
        )
        .child(table)
        .child(fichiers(t, cx))
}

fn sens(t: &Tokens, icone: &'static str, texte: &'static str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(TEXT_SM)
        .text_color(t.text_muted)
        .child(ui::icon(icone, 12., t.text_faint))
        .child(texte)
}

fn colonnes() -> Div {
    div().flex().items_center().gap(px(12.)).px(px(16.))
}

fn tete(t: &Tokens) -> Div {
    colonnes()
        .h(px(34.))
        .text_size(TEXT_SM)
        .text_color(t.text_muted)
        .child(div().flex_1().min_w_0().child("Service"))
        .child(
            div()
                .w(px(COL_FLUX))
                .flex_none()
                .flex()
                .gap(px(12.))
                .child(sens(t, "download", "Entre"))
                .child(sens(t, "upload", "Sort")),
        )
        .child(div().w(px(COL_ETAT)).flex_none().child("État"))
        .child(div().w(px(COL_QUAND)).flex_none().child("Dernier échange"))
        .child(div().w(px(COL_REGLER)).flex_none())
}

fn rangee(x: Service, l: &Ligne, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let (entre, sort) = x.flux();
    let quand = match (l.quand.is_empty(), l.detail.is_empty()) {
        (false, _) => Some(l.quand.clone()),
        (true, true) => Some("–".to_owned()),
        (true, false) => None,
    };
    colonnes()
        .min_h(px(60.))
        .py(px(8.))
        .border_t_1()
        .border_color(t.line)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(vignette(t, x))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().font_weight(W_MEDIUM).child(x.nom()))
                        .when(!l.avec.is_empty(), |d| {
                            d.child(kit::faint(t, l.avec.clone()).truncate())
                        }),
                ),
        )
        .child(
            div()
                .w(px(COL_FLUX))
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(2.))
                .when(!entre.is_empty(), |d| d.child(sens(t, "download", entre)))
                .when(!sort.is_empty(), |d| d.child(sens(t, "upload", sort))),
        )
        .child(
            div()
                .w(px(COL_ETAT))
                .flex_none()
                .flex()
                .child(l.etat.puce(t)),
        )
        .child(
            div()
                .w(px(COL_QUAND))
                .flex_none()
                .min_w_0()
                .children(quand.map(|q| div().truncate().child(q)))
                .when(!l.detail.is_empty(), |d| {
                    d.child(kit::faint(t, l.detail.clone()).truncate())
                }),
        )
        .child(
            div()
                .w(px(COL_REGLER))
                .flex_none()
                .flex()
                .justify_end()
                .child(clic(
                    ui::button(
                        SharedString::from(format!("cx-{}", x.cle())),
                        t,
                        BtnKind::Default,
                        true,
                    )
                    .child("Régler"),
                    cx,
                    move |this, _, _| this.connexion = Some(x),
                )),
        )
}

fn vignette(t: &Tokens, x: Service) -> Div {
    div()
        .size(px(32.))
        .flex_none()
        .rounded(RADIUS_MD)
        .bg(t.surface_active)
        .flex()
        .items_center()
        .justify_center()
        .child(ui::icon(x.icone(), 16., t.text_muted))
}

/// Un import ou un export, là où il se fait.
#[derive(Clone, Copy)]
enum Fichier {
    ImporterProspects,
    ImporterContacts,
    ImporterTarifs,
    ExporterDossiers,
    ExporterProspects,
    ExporterTarifs,
}

/// Des raccourcis vers les imports et les exports, qui restent dans leur écran.
fn fichiers(t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let colonne = |titre: &'static str,
                   icone: &'static str,
                   v: [(&'static str, &'static str, &'static str, Fichier); 3],
                   cx: &mut Context<ReelinApp>| {
        let mut c = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(kit::label(t, titre).pb(px(4.)));
        for (id, nom, ou, f) in v {
            c = c.child(clic(
                div()
                    .id(id)
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h(px(30.))
                    .mx(px(-8.))
                    .px(px(8.))
                    .rounded(RADIUS_MD)
                    .hover(|d| d.bg(t.surface_hover))
                    .child(ui::icon(icone, 13., t.text_muted))
                    .child(nom)
                    .child(kit::faint(t, ou)),
                cx,
                move |this, window, cx| this.ouvrir_fichiers(f, window, cx),
            ));
        }
        c
    };
    ui::section(t)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(ui::section_title(t, "Fichiers"))
                .child(kit::faint(t, "Ouvre l'écran où ça se passe")),
        )
        .child(
            div()
                .flex()
                .gap(px(24.))
                .child(colonne(
                    "Importer",
                    "download",
                    [
                        (
                            "cx-i-prospects",
                            "Prospects",
                            "Prospection",
                            Fichier::ImporterProspects,
                        ),
                        (
                            "cx-i-contacts",
                            "Contacts",
                            "Contacts",
                            Fichier::ImporterContacts,
                        ),
                        (
                            "cx-i-tarifs",
                            "Tarifs et marges",
                            "Catalogue",
                            Fichier::ImporterTarifs,
                        ),
                    ],
                    cx,
                ))
                .child(colonne(
                    "Exporter",
                    "upload",
                    [
                        (
                            "cx-e-dossiers",
                            "Dossiers, devis, factures, achats, temps",
                            "Pilotage",
                            Fichier::ExporterDossiers,
                        ),
                        (
                            "cx-e-prospects",
                            "Prospects",
                            "Prospection",
                            Fichier::ExporterProspects,
                        ),
                        (
                            "cx-e-tarifs",
                            "Tarifs et marges",
                            "Catalogue",
                            Fichier::ExporterTarifs,
                        ),
                    ],
                    cx,
                )),
        )
}

// ------------------------------------------------------------------ le panneau « Régler »

/// Le panneau du service ouvert, sur la page.
pub fn panneau(
    app: &mut ReelinApp,
    t: &Tokens,
    window: &mut Window,
    cx: &mut Context<ReelinApp>,
) -> Option<AnyElement> {
    let x = app.connexion?;
    if !app.facturation_admin(cx) {
        return None;
    }
    let l = ligne(app, x, cx);
    let corps: AnyElement = match x {
        Service::Courriel => courriel(t).into_any_element(),
        Service::Boite | Service::Factures => socle(app, x, t, window, cx),
        Service::Compta => exports(
            t,
            "Reelin prépare les tableaux ; ils s'importent ensuite dans le logiciel comptable.",
            &[
                ("cx-x-factures", "Factures du mois dernier", Contenu::Factures),
                ("cx-x-achats", "Achats du mois dernier, avec justificatifs", Contenu::Achats),
            ],
            cx,
        )
        .into_any_element(),
        Service::Paie => exports(
            t,
            "Le temps par personne et par dossier. Le format du logiciel de paie reste à choisir. Les notes de frais sont dans les achats.",
            &[("cx-x-temps", "Temps du mois dernier", Contenu::Temps)],
            cx,
        )
        .into_any_element(),
        Service::Ia => super::reglages_ia::connexion(app, t, cx).into_any_element(),
    };
    let entete = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(12.))
        .px(px(20.))
        .h(px(60.))
        .border_b_1()
        .border_color(t.line)
        .child(vignette(t, x))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(TEXT_LG)
                .font_weight(W_STRONG)
                .child(x.nom()),
        )
        .child(l.etat.puce(t))
        .child(
            clic(
                ui::icon_button("cx-fermer", t, "x", false),
                cx,
                |this, _, _| {
                    this.fermer_connexion();
                },
            )
            .tooltip(ui::tip("Fermer")),
        );
    let cote = div()
        .id("cx-panneau")
        .occlude()
        .w(px(PANNEAU))
        .max_w_full()
        .h_full()
        .flex()
        .flex_col()
        .bg(t.surface)
        .border_l_1()
        .border_color(t.line_strong)
        .shadow_lg()
        .child(entete)
        .child(
            div()
                .id("cx-corps")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p(px(20.))
                .child(corps)
                .test_support(),
        );
    // Un clic à côté du panneau le ferme.
    let voile = clic(
        div()
            .id("cx-voile")
            .absolute()
            .inset_0()
            .occlude()
            .bg(t.overlay),
        cx,
        |this, _, _| {
            this.fermer_connexion();
        },
    );
    Some(
        div()
            .absolute()
            .inset_0()
            .flex()
            .justify_end()
            .child(voile)
            .child(ui::side_in(format!("cx-panneau-{}", x.cle()), true, cote))
            .into_any_element(),
    )
}

/// La boîte partagée et la plateforme agréée : leurs réglages sont ceux du socle.
fn socle(
    app: &ReelinApp,
    x: Service,
    t: &Tokens,
    window: &mut Window,
    cx: &mut Context<ReelinApp>,
) -> AnyElement {
    let Some(c) = app.cleis.clone() else {
        return div().into_any_element();
    };
    c.update(cx, |a, cx| {
        a.ensure_billing(window, cx);
        let Some(s) = a.session() else {
            return div().into_any_element();
        };
        let d = if x == Service::Boite {
            reelin_socle::screens::org_contacts::page(s, t, cx)
        } else {
            reelin_socle::screens::bill_electronique::reglages(s, t, cx)
        };
        // Une case demandée par ce dessin est faite au suivant.
        if !s.billing.ui.boxes.want.borrow().is_empty() {
            cx.notify();
        }
        d.into_any_element()
    })
}

fn courriel(t: &Tokens) -> Div {
    ui::section(t)
        .child("La liaison avec Outlook n'existe pas encore : aucun compte n'est demandé.")
        .child(kit::faint(
            t,
            "Aujourd'hui, Reelin prépare l'e-mail, l'ouvre dans votre messagerie, et vous notez l'envoi d'un clic.",
        ))
        .child(kit::faint(
            t,
            "Une fois reliée, chacun branchera sa propre boîte dans Mes connexions. Reelin notera seul qui a écrit, quand et dans quel sens ; le texte restera privé.",
        ))
}

fn exports(
    t: &Tokens,
    aide: &'static str,
    v: &[(&'static str, &'static str, Contenu)],
    cx: &mut Context<ReelinApp>,
) -> Div {
    let mut s = ui::section(t).child(kit::faint(t, aide));
    for (id, nom, contenu) in v {
        let contenu = *contenu;
        s = s.child(
            ui::row(t, false)
                .child(div().flex_1().min_w_0().child(*nom))
                .child(
                    clic(
                        crate::app::bouton(id, t, BtnKind::Default, "Préparer"),
                        cx,
                        move |this, window, cx| {
                            this.exports.modele = Modele {
                                contenu,
                                periode: Periode::MoisDernier,
                                justificatifs: contenu == Contenu::Achats,
                                ..Default::default()
                            };
                            this.exports
                                .nom
                                .update(cx, |i, cx| i.set_value("", window, cx));
                            this.ouvrir_fichiers(Fichier::ExporterDossiers, window, cx);
                        },
                    )
                    .tooltip(ui::tip("Ouvre l'export, à vérifier avant d'enregistrer")),
                ),
        );
    }
    s
}

// ------------------------------------------------------------------ mes connexions

/// La page de chacun : sa boîte, son application Claude, et ce que l'entreprise a relié.
pub fn miennes(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let outlook = ui::section(t).child(
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(vignette(t, Service::Courriel))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().font_weight(W_MEDIUM).child("Ma boîte Outlook"))
                    .child(kit::faint(
                        t,
                        "Pour classer seuls mes échanges avec les clients et prospects",
                    )),
            )
            .child(Etat::AVenir.puce(t)),
    );
    // Une personne sans droit d'administration ne voit pas la boîte partagée : rien n'en est dit.
    let admin = app.facturation_admin(cx);
    let facture = app.droit(reelin_core::droits::Droit::Facturer, cx);
    let mut entreprise = ui::section(t).child(ui::section_title(t, "Reliées par l'entreprise"));
    for x in Service::TOUS {
        let visible = match x {
            Service::Boite => admin,
            Service::Factures => admin || facture,
            Service::Ia => true,
            _ => false,
        };
        if !visible {
            continue;
        }
        let l = ligne(app, x, cx);
        entreprise = entreprise.child(
            ui::row(t, false)
                .child(vignette(t, x))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().font_weight(W_MEDIUM).child(x.nom()))
                        .when(!l.avec.is_empty(), |d| {
                            d.child(kit::faint(t, l.avec.clone()).truncate())
                        }),
                )
                .child(l.etat.puce(t)),
        );
    }
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(ui::page_heading(super::reglages::MES_CONNEXIONS))
        .child(outlook)
        .child(super::reglages_ia::mon_claude(app, t, cx))
        .child(entreprise)
}

// ------------------------------------------------------------------ les gestes

impl ReelinApp {
    /// Réglages › Connexions, le panneau d'un service ouvert.
    pub fn ouvrir_connexion(&mut self, x: Service, window: &mut Window, cx: &mut Context<Self>) {
        self.ouvrir_page_reglages(super::reglages::CONNEXIONS, window, cx);
        self.connexion = Some(x);
    }

    /// Ferme le panneau ; une clé en cours de saisie est oubliée. Rend s'il était ouvert.
    pub fn fermer_connexion(&mut self) -> bool {
        self.ia_ui = None;
        self.connexion.take().is_some()
    }

    fn ouvrir_fichiers(&mut self, f: Fichier, window: &mut Window, cx: &mut Context<Self>) {
        self.fermer_connexion();
        match f {
            Fichier::ImporterTarifs | Fichier::ExporterTarifs => {
                return self.voir_liste(View::CatEchange, cx);
            }
            Fichier::ImporterProspects | Fichier::ExporterProspects => {
                self.aller_onglet(Onglet::Prospection, cx);
            }
            Fichier::ImporterContacts => self.aller_onglet(Onglet::Contacts, cx),
            Fichier::ExporterDossiers => self.aller_onglet(Onglet::Pilotage, cx),
        }
        match f {
            Fichier::ImporterProspects => {
                self.ajouter_prospects(super::ajouter::Moyen::Tableau, window, cx)
            }
            Fichier::ImporterContacts => {
                if let Some(c) = self.cleis.clone() {
                    c.update(cx, |a, cx| a.open_contact_import(cx));
                }
            }
            Fichier::ExporterProspects => crate::export::choisir_et_exporter(self, cx),
            _ => self.exports.ouvert = true,
        }
    }
}
