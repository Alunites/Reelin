//! Billing tab (lot 70, D-245): its sidebar, Overview (70j), the clients and freelancers, the
//! boxes typed in (made at the next render), the menus and dialogs. Projects (70a, 70b) are in
//! `bill_projects.rs`, quotes, invoices and purchases (70c-70e) in `bill_docs.rs`, activities and costs
//! (70i), Settings › Billing (70h) and a contact's Billing tab (70g) in `bill_rates.rs`.

use crate::app::{Session, SocleApp, Tab};
use crate::billing as b;
use crate::billing::{VersCleis, VersReelin};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::{ContactId, PageId};
use gpui_kit::Focusable;
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, Entity, Hsla, SharedString, Stateful, Subscription, Window, div, px,
};
use reelin_core::droits::Droit;
use reelin_core::facturation::*;
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Projects(Pick),
    Project(PageId),
    Quotes,
    Quote(DocId),
    Invoices,
    Purchases,
    Clients,
    Freelancers,
    Rates,
    /// Reelin : coûts et marges, sous-page du catalogue (L-12).
    Costs,
    /// Reelin : les commandes fournisseurs passées, pas encore facturées, tous dossiers.
    Orders,
    /// Reelin (D-75) : importer et exporter le catalogue, sous-page du catalogue.
    CatEchange,
    /// Reelin : les modèles de devis, sous-page du catalogue.
    Modeles,
    /// Reelin : les factures reçues, à vérifier avant d'être des achats.
    Recues,
    /// Reelin : les dossiers repris de l'ancien logiciel, en lecture seule.
    Anciens,
}

impl Default for View {
    fn default() -> Self {
        View::Projects(Pick::All)
    }
}

/// The views of the projects (70a's sidebar).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pick {
    #[default]
    All,
    /// Reelin : avant-vente et appel d'offres (pas encore de devis signé).
    PreSale,
    Production,
    ToInvoice,
    Overdue,
    /// Reelin : payés.
    Done,
}

/// Reelin (D-41) : le filtre des listes de devis, factures et achats choisi dans la colonne de
/// gauche de Dossiers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Liste {
    #[default]
    Tout,
    /// Devis envoyés, ni signés ni refusés.
    ARelancer,
    /// Factures en brouillon.
    AEmettre,
    /// Factures émises, pas encore payées.
    AEncaisser,
    /// Factures émises, échéance passée, pas payées.
    EnRetard,
    Encaissees,
    /// Achats à refacturer au client, pas encore refacturés.
    ARefacturer,
    /// Notes de frais validées, à rembourser à quelqu'un.
    ARembourser,
}

impl Liste {
    pub fn garde_devis(self, q: &reelin_core::facturation::Quote) -> bool {
        match self {
            Liste::ARelancer => q.status == reelin_core::facturation::QuoteStatus::Sent,
            _ => true,
        }
    }
    pub fn garde_facture(self, i: &reelin_core::facturation::Invoice, today: i64) -> bool {
        use reelin_core::facturation::InvoiceState as S;
        let st = i.state();
        match self {
            Liste::AEmettre => st == S::Draft,
            Liste::AEncaisser => !matches!(st, S::Draft | S::Cashed),
            Liste::EnRetard => !matches!(st, S::Draft | S::Cashed) && i.due < today,
            Liste::Encaissees => st == S::Cashed,
            _ => true,
        }
    }
    pub fn garde_achat(self, p: &reelin_core::facturation::Purchase) -> bool {
        match self {
            Liste::ARefacturer => p.rebill && p.rebilled_on.is_none(),
            Liste::ARembourser => reelin_core::frais::rembourse_a(p).is_some(),
            _ => true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Period {
    Month,
    Quarter,
    #[default]
    Year,
}

impl Period {
    pub fn label(self) -> &'static str {
        match self {
            Period::Month => "Month",
            Period::Quarter => "Quadrimestre",
            Period::Year => "Exercice",
        }
    }
    /// Its first and last day around `today`. Reelin (14/12/2026) : comptés depuis le début de
    /// l'exercice (`crate::reelin::debut_exercice`), en quadrimestres plutôt qu'en trimestres.
    pub fn range(self, today: i64) -> (i64, i64) {
        self.range_depuis(today, crate::reelin::debut_exercice())
    }

    /// La période autour de `today`, l'exercice commençant au mois `debut` (1 à 12).
    pub fn range_depuis(self, today: i64, debut: u32) -> (i64, i64) {
        let (y, m, _) = cleis_core::work::ymd(today);
        let months: i64 = match self {
            Period::Month => 1,
            Period::Quarter => 4,
            Period::Year => 12,
        };
        let debut = i64::from(debut.clamp(1, 12));
        let abs = y * 12 + i64::from(m) - 1;
        let depuis = (i64::from(m) - debut).rem_euclid(12);
        let start = abs - depuis + depuis / months * months;
        let end = start + months;
        let jour =
            |a: i64| cleis_core::work::days(a.div_euclid(12), (a.rem_euclid(12) + 1) as u32, 1);
        (jour(start), jour(end) - 1)
    }
}

/// The cockpit of a project (70b).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProjTab {
    #[default]
    Overview,
    Quote,
    Time,
    /// Reelin : les commandes fournisseurs du dossier.
    Orders,
    Purchases,
    Invoices,
    Files,
}

/// The purchases shown (70e).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Bought {
    #[default]
    ToCheck,
    Approved,
    Paid,
    All,
}

/// A list a dropdown offers (`options`, `choose`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    PurchaseProject(DocId),
    PurchaseActivity(DocId),
    PurchaseCategory(DocId),
    PurchaseSupplier(DocId),
    QuoteProject(DocId),
    QuoteClient(DocId),
    LineUnit(DocId, usize),
    /// Reelin : l'option d'une ligne d'activité (L-09).
    LineOption(DocId, usize),
    /// Reelin : les conditions d'un client, la devise et la langue d'un devis (D-64), le client
    /// d'un accord-cadre de l'activité ouverte (D-69).
    Client(ContactId, super::bill_devis::Volet),
    DevisDevise(DocId),
    DevisLangue(DocId),
    AccordClient(usize),
    InvoiceState(DocId),
    ProjectLead(PageId),
    NewInvoice(PageId),
    InvoiceClient(DocId),
    /// Reelin : le délai de paiement d'une facture en brouillon.
    DelaiFacture(DocId),
    /// Reelin : le modèle dont part un devis vide.
    ModeleDevis(DocId),
    /// Reelin, facture électronique (`bill_electronique.rs`).
    StatutElectronique(DocId),
    Plateforme,
    RecueCommande(DocId),
    RecueDossier(DocId),
    RefusRecue(DocId),
    /// Reelin : une liste de la note de frais.
    Frais(super::bill_frais::Choix),
    /// Reelin : une liste du cachet d'un intermittent.
    Cachet(super::bill_cachet::Choix),
    Group,
    Filter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    Pick(Field),
    /// The line picker of a quote or a draft invoice (70c).
    AddLine(DocId),
    /// "…" of a project, a quote, an invoice.
    More(DocId),
    ProjectMore(PageId),
    /// Reelin : « Changer de marque… » d'un dossier (19/12/2026).
    ProjectBrand(PageId),
    Columns,
    /// Reelin : déplacer vers un dossier du catalogue (la sélection, ou l'activité ouverte).
    CatMove(bool),
    /// Reelin : hausse ou baisse des prix de la sélection.
    CatPrice,
}

/// What is typed in a dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialog {
    /// A payment recorded on an invoice.
    Payment(DocId),
    /// Sending a quote or an invoice by e-mail (from the account signed in, Settings › Server).
    Send(DocId),
    /// An invoice's new state, with its note (disputed, rejected).
    State(DocId, InvoiceState),
    /// Deleting a draft quote or invoice, a purchase.
    Delete(DocId),
    /// The bank details (70h: shown masked, changed here).
    Bank,
    /// Reelin : le motif d'un statut électronique, d'un refus.
    StatutElectronique(DocId, reelin_core::electronique::Statut),
    RefusRecue(DocId),
    /// Reelin : le déplacement guidé d'un devis (D-67).
    Deplacement(DocId),
    /// Reelin : une note de frais (`ui.frais`).
    Frais,
    /// Reelin : le cachet d'un intermittent (`ui.cachet`).
    Cachet,
    /// Reelin : le descriptif d'une ligne, sur plusieurs lignes.
    Descriptif(DocId, usize),
    /// Reelin : le descriptif de l'activité ouverte dans le catalogue ; `true` : en anglais.
    DescriptifActivite(bool),
    /// Reelin : l'en-tête d'un devis, avec sa fiche projet.
    Entete(DocId),
    /// Reelin : relancer une facture impayée (F8).
    Relance(DocId, reelin_core::relance::Niveau),
    /// Reelin (D-05) : un doublon, et le dossier gardé.
    Fusion(PageId, Option<PageId>),
    /// Reelin (L-47) : ranger un devis dans le projet d'un autre client.
    AutreProjet(DocId, Option<PageId>),
    /// Reelin (L-47) : un nouveau client, qui n'est pas celui du projet.
    ClientDevis(DocId, ContactId),
    /// Reelin (L-48) : une autre société reçoit la facture.
    AutreSociete(DocId, Option<ContactId>),
    /// Reelin : facturer un pourcentage d'un devis, ou les lignes choisies.
    Pourcentage(DocId),
    ParLignes(DocId),
    /// Reelin (S3) : ce qui a changé sur un dossier.
    Journal(PageId),
}

/// A box typed in: its text, and the value it was last filled with.
pub struct Boxed {
    pub input: Entity<InputState>,
    pub value: String,
    _sub: Subscription,
}

/// The boxes of the Billing screens, made at the next render (a box needs the window): a screen
/// asks for one by its key (`want`), `ensure_billing` makes it and fills it again when its
/// record changed (Ctrl+Z, another computer) and it does not have the keyboard.
#[derive(Default)]
pub struct Boxes {
    pub map: HashMap<String, Boxed>,
    pub want: RefCell<Vec<(String, String, &'static str)>>,
}

impl Boxes {
    /// The box of `key` showing `value` (`None` until it is made).
    pub fn get(
        &self,
        key: &str,
        value: &str,
        placeholder: &'static str,
    ) -> Option<Entity<InputState>> {
        match self.map.get(key) {
            Some(b) => {
                if b.value != value {
                    self.want
                        .borrow_mut()
                        .push((key.to_owned(), value.to_owned(), placeholder));
                }
                Some(b.input.clone())
            }
            None => {
                self.want
                    .borrow_mut()
                    .push((key.to_owned(), value.to_owned(), placeholder));
                None
            }
        }
    }
}

/// L'habillage d'un document, donné par Reelin : logo, mention, couleur, pied de page, CGV, et
/// le dossier avec son responsable.
#[derive(Clone, Debug, Default)]
pub struct Habillage {
    pub logo: Option<reelin_docs::Picture>,
    /// Polices de la marque : le texte, les titres.
    pub polices: [Option<std::sync::Arc<[u8]>>; 2],
    pub mention: String,
    pub couleur: Option<[f32; 3]>,
    pub pied: String,
    pub cgv: String,
    /// « 6010 », et le responsable du dossier.
    pub dossier: String,
    pub responsable: String,
    /// Le nom de la marque (vide : documents sans marque), pour « … est une marque de … ».
    pub marque: String,
}

#[derive(Default)]
pub struct BillingUi {
    pub view: View,
    /// Reelin : filtre des listes de devis, factures et achats.
    pub liste: Liste,
    /// Reelin : ce que le socle lui demande, lu et vidé au dessin suivant.
    pub reelin_demande: Option<crate::reelin::Demande>,
    /// Reelin : où en est chaque dossier (identifiant de page).
    pub suites: std::collections::HashMap<String, crate::reelin::Suite>,
    /// Reelin : organisation pas encore en service (D-59), aucun numéro réel n'est donné.
    pub en_test: bool,
    /// Reelin : ce que la personne peut faire, et la signature de ses e-mails.
    pub droits: Option<std::collections::BTreeSet<Droit>>,
    /// Reelin : les dossiers que la personne voit ; `None` : tous.
    pub perimetre: Option<std::collections::BTreeSet<PageId>>,
    pub signature: String,
    /// Reelin : tri de la liste des dossiers (colonne, décroissant) ; aucun : numéro décroissant.
    pub tri: Option<(&'static str, bool)>,
    /// Reelin, catalogue (D-43) : dossier choisi (aucun : toutes ; `catalogue::ARCHIVES`),
    /// activités cochées, activité ouverte, tri.
    pub cat_choix: Option<String>,
    /// Reelin (D-75) : l'écran « Importer, exporter » du catalogue.
    pub cat_echange: crate::catalogue_fichiers::EchangeUi,
    pub cat_sel: Vec<String>,
    pub cat_fiche: Option<String>,
    pub cat_tri: Option<(&'static str, bool)>,
    /// Reelin : le dossier du catalogue renommé dans la colonne de gauche.
    pub cat_renomme: Option<String>,
    /// Reelin : la case à focaliser dès qu'elle existe (renommer, nouvelle activité).
    pub focus_box: Option<String>,
    /// Reelin : la fiche de l'activité montrée en anglais.
    pub cat_en: bool,
    /// Reelin : les marques (nom, couleur), données par Reelin à chaque dessin.
    pub marques: Vec<(String, Hsla)>,
    /// Reelin : la marque de chaque dossier (identifiant de page), donnée par Reelin.
    pub marque_dossier: std::collections::HashMap<String, (String, Hsla)>,
    /// Reelin (maquette « PdfDevis », 19/12/2026) : l'habillage des documents de chaque dossier
    /// (identifiant de page), et celui des documents sans dossier ou sans marque (Alunites).
    /// Aucun habillage par défaut : la mise en page d'avant (Cleis).
    pub habillages: std::collections::HashMap<String, Habillage>,
    pub habillage_defaut: Option<Habillage>,
    pub period: Period,
    pub proj_tab: ProjTab,
    /// Reelin : le temps ajusté avant d'être validé, par dossier et par personne (L-13).
    pub temps: HashMap<(PageId, cleis_core::MemberId), i64>,
    pub bought: Bought,
    pub menu: Option<Menu>,
    pub dialog: Option<Dialog>,
    pub boxes: Boxes,
    /// The invoice and the purchase shown beside their lists.
    pub invoice: Option<DocId>,
    pub purchase: Option<DocId>,
    /// Reelin : la facture reçue ouverte ; la commande et le dossier choisis avant d'accepter
    /// (`None` : aucun ; absent : ce que Reelin propose).
    pub recue: Option<DocId>,
    pub recue_commande: HashMap<DocId, Option<String>>,
    pub recue_dossier: HashMap<DocId, Option<PageId>>,
    /// Reelin, bac à sable : ce que la plateforme simulée répondra.
    pub issue: crate::plateforme::Issue,
    /// The quote shown as it prints, alone (Aperçu).
    pub preview: bool,
    /// Reelin (maquette « EditeurDevis », 18/12/2026) : le devis et sa page côte à côte ;
    /// sinon, hors Aperçu, Édition seule, le mode d'ouverture (demande du 19/12/2026).
    pub cote_a_cote: bool,
    /// Reelin (maquette « DevisEditeur2 ») : la section dont le panneau est ouvert (document,
    /// identifiant de la ligne).
    pub section: Option<(DocId, String)>,
    /// La page montrée par l'aperçu (0 : la première).
    pub apercu_page: usize,
    /// Projects grouped by client, or by status.
    pub group: Option<&'static str>,
    /// Columns hidden in the projects' table (70a).
    pub hidden_cols: Vec<&'static str>,
    /// Projects' filter: only the late ones, those with an overrun.
    pub only_over: bool,
    /// Reelin : la liste ne montre que ces dossiers (nom du choix, pages), depuis le Pilotage.
    pub choisis: Option<(String, std::collections::BTreeSet<PageId>)>,
    pub sending: bool,
    /// Reelin : la ligne tapée et sa suggestion (D-52) ; le déplacement en cours de réglage.
    pub saisie: Option<super::bill_devis::Saisie>,
    pub deplacement: Option<reelin_core::deplacement::Deplacement>,
    /// La note de frais du dialogue.
    pub frais: Option<super::bill_frais::Saisie>,
    /// Reelin : les anciens dossiers, et l'export en cours de reprise.
    pub anciens: super::bill_anciens::AnciensUi,
    /// Reelin : le cachet en cours de saisie.
    pub cachet: Option<reelin_core::facturation::Purchase>,
    /// La facture dont le dépassement du devis vient d'être annoncé : un second clic l'émet.
    pub depasse: Option<DocId>,
    pub zone: Option<gpui_kit::Entity<gpui_kit::component::input::TextareaState>>,
    /// The last PDF made in the tests and the demo (no file chooser there).
    pub last_pdf: Option<(String, Vec<u8>)>,
}

impl BillingUi {
    /// The boxes are filled again from the records at the next render (Ctrl+Z).
    pub fn refresh_boxes(&mut self) {
        for b in self.boxes.map.values_mut() {
            b.value = "\u{0}".into();
        }
    }
    pub fn text(&self, key: &str, cx: &gpui_kit::App) -> String {
        self.boxes
            .map
            .get(key)
            .map(|b| b.input.read(cx).value().to_string())
            .unwrap_or_default()
    }
}

/// A box drawn: the one made, or its value as text until then.
pub fn field_box(
    s: &Session,
    key: impl Into<String>,
    value: &str,
    placeholder: &'static str,
    t: &Tokens,
    right: bool,
) -> AnyElement {
    let key = key.into();
    match s.billing.ui.boxes.get(&key, value, placeholder) {
        Some(st) => Input::new(&st)
            .id(SharedString::from(format!("bx-{key}")))
            .text_size(TEXT_MD)
            .when(right, |i| i.text_right())
            .into_any_element(),
        None => div()
            .h(CONTROL_SM)
            .px(px(8.))
            .flex()
            .items_center()
            .when(right, |d| d.justify_end())
            .text_color(if value.is_empty() {
                t.text_faint
            } else {
                t.text
            })
            .child(if value.is_empty() {
                crate::i18n::tr_owned(placeholder)
            } else {
                value.to_owned()
            })
            .into_any_element(),
    }
}

/// Une date de la facturation : `JJ/MM/AAAA` à la main, ou choisie dans le calendrier.
pub fn date_box(
    s: &Session,
    key: impl Into<String>,
    jour: i64,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> AnyElement {
    date_ou_vide(s, key, Some(jour), t, cx)
}

/// La même, qui peut rester vide.
pub fn date_ou_vide(
    s: &Session,
    key: impl Into<String>,
    jour: Option<i64>,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> AnyElement {
    use super::calendar;
    let key = key.into();
    let value = jour.map(jour_fr).unwrap_or_default();
    let Some(st) = s.billing.ui.boxes.get(&key, &value, "DD/MM/YYYY") else {
        return field_box(s, key, &value, "DD/MM/YYYY", t, false);
    };
    let cible = calendar::CalTarget::Facturation(key.clone());
    let ouvert = s.calendar.as_ref().filter(|c| c.target == cible);
    div()
        .relative()
        .child(
            Input::new(&st)
                .id(SharedString::from(format!("bx-{key}")))
                .text_size(TEXT_MD)
                .suffix(calendar::open_button(
                    format!("cal-open-{key}"),
                    cible.clone(),
                    t,
                    cx,
                )),
        )
        .when_some(ouvert, |d, c| {
            d.child(calendar::popup(calendar::render(s, c, t, cx), CONTROL_MD))
        })
        .into_any_element()
}

/// Un jour en `JJ/MM/AAAA`.
pub fn jour_fr(jour: i64) -> String {
    let iso = cleis_core::work::iso(jour);
    let p: Vec<&str> = iso.split('-').collect();
    match p[..] {
        [a, m, j] => format!("{j}/{m}/{a}"),
        _ => iso,
    }
}

/// Le jour tapé dans une case de la facturation, quelle que soit sa forme.
pub fn lire_jour(v: &str) -> Option<i64> {
    cleis_core::import_csv::parse_date(v.trim())
        .as_deref()
        .and_then(cleis_core::entry::iso_days)
}

/// A box without its frame (a quote's line, a table's cell).
pub fn bare_box(
    s: &Session,
    key: impl Into<String>,
    value: &str,
    placeholder: &'static str,
    t: &Tokens,
) -> AnyElement {
    let key = key.into();
    match s.billing.ui.boxes.get(&key, value, placeholder) {
        Some(st) => Input::new(&st)
            .id(SharedString::from(format!("bx-{key}")))
            .appearance(false)
            .text_size(TEXT_MD)
            .into_any_element(),
        None => div()
            .text_color(if value.is_empty() {
                t.text_faint
            } else {
                t.text
            })
            .child(if value.is_empty() {
                crate::i18n::tr_owned(placeholder)
            } else {
                value.to_owned()
            })
            .into_any_element(),
    }
}

/// Le même pour un nombre : les chiffres à droite, sans marge, pour qu'aucun ne soit coupé.
pub fn num_box(
    s: &Session,
    key: String,
    value: &str,
    placeholder: &'static str,
    t: &Tokens,
) -> AnyElement {
    match s.billing.ui.boxes.get(&key, value, placeholder) {
        Some(st) => Input::new(&st)
            .id(SharedString::from(format!("bx-{key}")))
            .appearance(false)
            .text_size(TEXT_MD)
            .text_right()
            .px(px(0.))
            .into_any_element(),
        None => bare_box(s, key, value, placeholder, t),
    }
}

impl SocleApp {
    /// Makes the boxes the last render asked for, and fills those whose record changed.
    pub fn ensure_billing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.bill_zone(window, cx);
        let Some(s) = self.session() else { return };
        let want = std::mem::take(&mut *s.billing.ui.boxes.want.borrow_mut());
        if want.is_empty() {
            self.bill_focus_box(window, cx);
            return;
        }
        let mut made = false;
        for (key, value, ph) in want {
            let s = self.session().expect("session");
            if let Some(bx) = s.billing.ui.boxes.map.get_mut(&key) {
                if bx.value != value && !bx.input.read(cx).focus_handle(cx).is_focused(window) {
                    bx.input
                        .update(cx, |i, cx| i.set_value(value.clone(), window, cx));
                }
                bx.value = value;
                continue;
            }
            let ph = crate::i18n::tr_owned(ph);
            let input = cx.new(|cx| {
                let mut i = InputState::new(window, cx).placeholder(ph);
                i.set_value(value.clone(), window, cx);
                i
            });
            let k = key.clone();
            let sub = cx.subscribe_in(
                &input,
                window,
                move |this, st, ev: &InputEvent, window, cx| {
                    match ev {
                        // Reelin : le catalogue demande une validation (Entrée ou ✓) ;
                        // quitter la case garde la modification en attente, sans l'enregistrer.
                        InputEvent::Blur if a_valider(&k) => cx.notify(),
                        InputEvent::PressEnter { .. } if a_valider(&k) => {
                            this.bill_valider(&k, window, cx);
                        }
                        InputEvent::PressEnter { .. } | InputEvent::Blur => {
                            let v = st.read(cx).value().to_string();
                            if let Some(s) = this.session()
                                && s.billing.ui.saisie.as_ref().is_some_and(|x| x.cle == k)
                            {
                                s.billing.ui.saisie = None;
                            }
                            this.bill_commit(&k, v, window, cx);
                        }
                        // D-52 : la description d'une ligne propose ce qui se vend déjà.
                        InputEvent::Change
                            if k.ends_with(".desc")
                                && st.read(cx).focus_handle(cx).is_focused(window) =>
                        {
                            if let Some(s) = this.session() {
                                s.billing.ui.saisie = Some(super::bill_devis::Saisie {
                                    cle: k.clone(),
                                    choix: 0,
                                });
                            }
                            cx.notify();
                        }
                        InputEvent::Change
                            // Searches and the line picker follow the typing.
                            if (k.starts_with("s.")
                                || k.starts_with("add.")
                                || k.starts_with("dlg.dep.")
                                || k.starts_with("dlg.fac.")
                                || a_valider(&k)) =>
                            {
                                cx.notify();
                            }
                        _ => {}
                    }
                },
            );
            let s = self.session().expect("session");
            s.billing.ui.boxes.map.insert(
                key,
                Boxed {
                    input,
                    value,
                    _sub: sub,
                },
            );
            made = true;
        }
        if made {
            cx.notify();
        }
        self.bill_focus_box(window, cx);
    }

    /// Reelin : focalise la case demandée (`focus_box`) dès qu'elle existe, texte sélectionné.
    fn bill_focus_box(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(k) = s.billing.ui.focus_box.clone() else {
            return;
        };
        let Some(input) = s.billing.ui.boxes.map.get(&k).map(|b| b.input.clone()) else {
            return;
        };
        s.billing.ui.focus_box = None;
        input.update(cx, |i, cx| {
            i.focus(window, cx);
            i.select_all(window, cx);
        });
    }

    /// Reelin : enregistre la case validée (Entrée ou ✓).
    pub fn bill_valider(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(v) = s
            .billing
            .ui
            .boxes
            .map
            .get(key)
            .map(|b| b.input.read(cx).value().to_string())
        else {
            return;
        };
        if s.billing
            .ui
            .cat_renomme
            .as_deref()
            .is_some_and(|d| key == format!("catd.{d}.side.nom"))
        {
            s.billing.ui.cat_renomme = None;
        }
        self.bill_commit(key, v, window, cx);
        self.bill_focus(window, cx);
        cx.notify();
    }

    /// Reelin : annule la modification en attente (Échap ou ✕).
    pub fn bill_annuler(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        if s.billing
            .ui
            .cat_renomme
            .as_deref()
            .is_some_and(|d| key == format!("catd.{d}.side.nom"))
        {
            s.billing.ui.cat_renomme = None;
        }
        if let Some(b) = s.billing.ui.boxes.map.get(key) {
            let v = b.value.clone();
            b.input.update(cx, |i, cx| i.set_value(v, window, cx));
        }
        self.bill_focus(window, cx);
        cx.notify();
    }

    /// Le profil n'ouvre pas cette vue : le dit, et rend vrai.
    pub fn bill_vue_fermee(&mut self, v: View, cx: &mut Context<Self>) -> bool {
        let demande: &[Droit] = match v {
            View::Invoices => &[Droit::VoirFactures, Droit::Facturer],
            View::Purchases | View::Orders | View::Recues | View::Freelancers => {
                &[Droit::VoirFactures, Droit::Achats]
            }
            View::Rates => &[Droit::VoirCatalogue],
            View::Anciens => &[Droit::VoirDossiers],
            _ => &[],
        };
        // Une facture reçue n'est encore à aucun dossier : elle n'est dans aucun périmètre.
        if matches!(v, View::Recues | View::Anciens) && self.session().is_some_and(|s| b::limite(s))
        {
            self.toast("Votre accès est limité à des dossiers choisis", cx);
            return true;
        }
        !demande.is_empty() && self.bill_refuse(demande, cx)
    }

    /// Shows a Billing view (the menus closed).
    pub fn bill_go(&mut self, v: View, cx: &mut Context<Self>) {
        if self.bill_vue_fermee(v, cx) {
            return;
        }
        // The projects are the Library's.
        self.load_pages();
        // Émissions de factures restées en attente (D-57, A6).
        self.bill_reprendre_emissions(cx);
        // Envois et statuts de la plateforme : le suivi dort quand il n'a rien à faire.
        if self.session().is_some_and(|s| s.billing.suivi == 0) {
            self.bill_suivre(cx);
        }
        if let Some(s) = self.session() {
            s.tab = Tab::Billing;
            if let View::Quote(id) = s.billing.ui.view
                && v != View::Quote(id)
            {
                self.bill_effacer_devis_vide(id, cx);
            }
        }
        if let Some(s) = self.session() {
            let ui = &mut s.billing.ui;
            if ui.view != v {
                ui.preview = false;
                ui.apercu_page = 0;
            }
            if let View::Project(_) = v
                && !matches!(ui.view, View::Project(_))
            {
                ui.proj_tab = ProjTab::Overview;
            }
            if matches!(v, View::Projects(_)) {
                ui.choisis = None;
            }
            ui.view = v;
            ui.menu = None;
        }
        cx.notify();
    }

    /// Un devis quitté sans rien y avoir écrit s'efface (L-20). Un court délai laisse la case
    /// quittée s'enregistrer ; Ctrl+Z le ramène.
    fn bill_effacer_devis_vide(&mut self, id: DocId, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(1500))
                .await;
            this.update(cx, |this, cx| {
                let Some(s) = this.session() else { return };
                let vide = s.billing.ui.view != View::Quote(id)
                    && b::quote(s, id).is_some_and(|q| {
                        q.vide()
                            && q.title.trim() == b::project_name(s, q.project.map(|p| p.c())).trim()
                    });
                if vide && let Err(e) = super::bill_docs::delete_doc(s, id) {
                    eprintln!("devis vide : {e}");
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The keyboard to the tab (Ctrl+Z, Esc), away from any box.
    pub fn bill_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            let f = s.main_focus.clone();
            window.focus(&f, cx);
        }
    }

    pub fn bill_menu(&mut self, m: Menu, cx: &mut Context<Self>) {
        if self.just_closed(&format!("{m:?}")) {
            return;
        }
        if let Some(s) = self.session() {
            s.billing.ui.menu = if s.billing.ui.menu == Some(m) {
                None
            } else {
                Some(m)
            };
        }
        cx.notify();
    }

    pub fn bill_dialog(&mut self, d: Option<Dialog>, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.billing.ui.dialog = d;
            s.billing.ui.menu = None;
        }
        cx.notify();
    }

    /// The text of a box, kept in its record (its key says which).
    pub fn bill_commit(
        &mut self,
        key: &str,
        v: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        if s.billing
            .ui
            .boxes
            .map
            .get(key)
            .is_some_and(|b| b.value == v)
        {
            return;
        }
        if let Some(bx) = s.billing.ui.boxes.map.get_mut(key) {
            bx.value = v.clone();
        }
        // Le coût d'une journée est gardé dans l'espace des administrateurs, fait au premier usage.
        if key == "coutj" {
            self.assurer_espace_admin(cx);
        }
        let Some(s) = self.session() else { return };
        let parts: Vec<&str> = key.split('.').collect();
        let r = match parts.as_slice() {
            ["s", ..] | ["add", ..] | ["dlg", ..] => return,
            ["set", f] => commit_settings(s, f, &v),
            ["q", id, f] => commit_quote(s, id, None, f, &v),
            ["q", id, "o", l] => commit_objectif(s, id, l.parse().unwrap_or(usize::MAX), &v),
            ["q", id, "l", l, f] => commit_quote(s, id, l.parse().ok(), f, &v),
            ["i", id, f] => commit_invoice(s, id, None, f, &v),
            ["i", id, "l", l, f] => commit_invoice(s, id, l.parse().ok(), f, &v),
            ["p", id, f] => commit_purchase(s, id, f, &v),
            ["c", id, f] => commit_contact(s, id, f, &v),
            ["bc", id, f] => crate::commandes::commit(s, id, f, &v),
            ["mod", id, "nom"] => super::bill_modeles::commit(s, id, &v),
            // Liste et fiche de l'activité : des cases distinctes pour le même champ.
            ["cat" | "catf", id, f] => crate::catalogue::commit(s, id, f, &v),
            ["catd", id, "nom"] => crate::catalogue::commit_dossier(s, id, &v),
            ["catd", id, "side", "nom"] => crate::catalogue::commit_dossier(s, id, &v),
            ["cato", id, i, f] => {
                crate::catalogue::commit_option(s, id, i.parse().unwrap_or(usize::MAX), f, &v)
            }
            ["cata", id, i, f] => {
                crate::catalogue::commit_accord(s, id, i.parse().unwrap_or(usize::MAX), f, &v)
            }
            ["coutj"] => crate::couts::commit(s, &v),
            ["coefi", m] => super::bill_cachet::commit_coef(s, m, &v),
            ["marge", d] => crate::catalogue::commit_marge(s, d, &v),
            _ => Ok(()),
        };
        if let Err(e) = r {
            self.toast(e, cx);
        }
        let _ = window;
        self.billing_saved(cx);
    }
}

/// Reelin : la case attend une validation (sa valeur diffère de celle enregistrée).
pub fn en_attente(s: &Session, key: &str, cx: &gpui_kit::App) -> bool {
    s.billing
        .ui
        .boxes
        .map
        .get(key)
        .is_some_and(|b| *b.input.read(cx).value() != *b.value)
}

/// Reelin : les cases du catalogue s'enregistrent sur validation, pas en quittant la case.
pub fn a_valider(k: &str) -> bool {
    [
        "cat.", "catf.", "catd.", "cato.", "coutj", "coefi.", "marge.",
    ]
    .iter()
    .any(|p| k.starts_with(p))
        || (k.starts_with("cata.") && k.ends_with(".prix"))
}

fn doc(id: &str) -> Option<DocId> {
    uuid::Uuid::parse_str(id).ok()
}

fn commit_settings(s: &mut Session, f: &str, v: &str) -> Result<(), String> {
    let Some(sp) = b::space(s) else {
        return Ok(());
    };
    let mut st = b::settings(s);
    st.space = sp.r();
    let v = v.trim().to_owned();
    match f {
        "legal_name" => st.legal_name = v,
        "legal_form" => st.legal_form = v,
        "capital" => st.capital = v,
        "rcs" => st.rcs = v,
        "ids" => {
            // "SIREN · SIRET" in one box (70h).
            let mut it = v.split(['·', '/', '|']).map(str::trim);
            st.siren = it.next().unwrap_or_default().to_owned();
            st.siret = it.next().unwrap_or_default().to_owned();
        }
        "vat_number" => st.vat_number = v,
        "address" => st.address = v,
        "quote_pattern" | "invoice_pattern" | "credit_pattern"
            if !reelin_core::facturation::motif_valable(&v) =>
        {
            return Err("Motif de numéro : une suite de # entre accolades ({###}), et au besoin {YYYY} ou {YY}".into());
        }
        "quote_pattern" => st.quote_pattern = v,
        "invoice_pattern" => st.invoice_pattern = v,
        "credit_pattern" => st.credit_pattern = v,
        "vat_rate" => st.vat_rate = b::parse_pct(&v).ok_or_else(|| tr("Not a rate").to_owned())?,
        "payment_days" => st.payment_days = v.parse().map_err(|_| tr("Not a number").to_owned())?,
        "payment_terms" => st.payment_terms = v,
        "penalties" => st.penalties = v,
        "escompte" => st.escompte = v,
        "plateforme_nom" => {
            super::bill_electronique::seul_un_administrateur(s)?;
            st.plateforme_nom = v
        }
        "hours_a_day" => {
            st.hours_a_day = v
                .parse::<u32>()
                .ok()
                .filter(|h| (1..=24).contains(h))
                .ok_or_else(|| tr("Not a number").to_owned())?
        }
        "quote_valid_days" => {
            st.quote_valid_days = v.parse().map_err(|_| tr("Not a number").to_owned())?
        }
        "deposit" => {
            st.deposit = v
                .trim_end_matches('%')
                .trim()
                .parse::<u32>()
                .ok()
                .filter(|d| *d <= 100)
                .ok_or_else(|| tr("Not a number").to_owned())?
        }
        "iban" => st.iban = v.to_uppercase(),
        "bic" => st.bic = v.to_uppercase(),
        _ => return Ok(()),
    }
    b::save(s, st, tr("Billing settings"))
}

/// Un montant tapé ; vide : zéro. Illisible, il est refusé, jamais compté pour zéro.
fn montant(v: &str) -> Result<i64, String> {
    if v.trim().is_empty() {
        return Ok(0);
    }
    b::parse_cents(v).ok_or_else(|| format!("Montant illisible : {v}"))
}

/// The lines of a document changed by a box.
fn commit_line(l: &mut Line, f: &str, v: &str) -> Result<(), String> {
    let v = v.trim();
    match f {
        "desc" => l.description = v.to_owned(),
        "texte" => l.texte = v.to_owned(),
        "qty" => l.qty = b::parse_qty(v).ok_or_else(|| tr("Not a number").to_owned())?,
        "price" => l.price = montant(v)?,
        "discount" => {
            l.discount = if v.is_empty() || v == "—" {
                0
            } else {
                b::parse_pct(v).ok_or_else(|| tr("Not a rate").to_owned())?
            }
        }
        "vat" => l.vat = b::parse_pct(v).ok_or_else(|| tr("Not a rate").to_owned())?,
        _ => {}
    }
    Ok(())
}

fn commit_quote(
    s: &mut Session,
    id: &str,
    line: Option<usize>,
    f: &str,
    v: &str,
) -> Result<(), String> {
    let Some(mut q) = doc(id).and_then(|id| b::quote(s, id)).cloned() else {
        return Ok(());
    };
    match line {
        Some(i) => {
            if let Some(l) = q.lines.get_mut(i) {
                commit_line(l, f, v)?;
            }
        }
        None => match f {
            "title" => q.title = v.trim().to_owned(),
            "notes" => q.notes = v.to_owned(),
            "person" => q.client.person = v.trim().to_owned(),
            "person_email" => q.client.person_email = v.trim().to_owned(),
            "valid" => {
                q.valid_days = v
                    .trim()
                    .parse()
                    .map_err(|_| tr("Not a number").to_owned())?
            }
            "deposit" => {
                q.deposit = v
                    .trim()
                    .trim_end_matches('%')
                    .trim()
                    .parse()
                    .ok()
                    .filter(|d| *d <= 100)
                    .ok_or_else(|| tr("Not a number").to_owned())?
            }
            "payment" => q.payment = v.trim().to_owned(),
            "po" => q.client.purchase_order = v.trim().to_owned(),
            "cours" => {
                let c = reelin_core::devises::lire_cours(v)
                    .ok_or_else(|| "Un cours s'écrit 1,0412".to_owned())?;
                let d = q.devise().to_owned();
                q.changer_devise(&d, c);
            }
            "objet" => q.objet = v.trim().to_owned(),
            "remise" => {
                q.remise = if v.trim().is_empty() || v.trim() == "—" {
                    0
                } else {
                    b::parse_pct(v.trim()).ok_or_else(|| tr("Not a rate").to_owned())?
                }
            }
            _ => {}
        },
    }
    let what = crate::trf!("Quote {}", q.number);
    b::save(s, q, &what)
}

/// L'objectif de coût d'une ligne précisé à la main ; vide : il est de nouveau calculé (L-12).
fn commit_objectif(s: &mut Session, id: &str, rang: usize, v: &str) -> Result<(), String> {
    let Some(mut q) = doc(id).and_then(|id| b::quote(s, id)).cloned() else {
        return Ok(());
    };
    let v = v.trim();
    let cout = if v.is_empty() {
        None
    } else {
        Some(b::parse_cents(v).ok_or_else(|| format!("Montant illisible : {v}"))?)
    };
    let (c, r) = (crate::catalogue::catalogue(s), b::rates(s));
    let qui = crate::catalogue::qui(s);
    reelin_core::marges::preciser(&mut q, rang, cout, &c, &r, cleis_core::now(), &qui);
    let what = crate::trf!("Quote {}", q.number);
    b::save(s, q, &what)
}

fn commit_invoice(
    s: &mut Session,
    id: &str,
    line: Option<usize>,
    f: &str,
    v: &str,
) -> Result<(), String> {
    let Some(mut inv) = doc(id).and_then(|id| b::invoice(s, id)).cloned() else {
        return Ok(());
    };
    // Issued: never changed (a credit note corrects it).
    if inv.issued() {
        return Err(tr("An issued invoice is corrected by a credit note").to_owned());
    }
    match line {
        Some(i) => {
            if let Some(l) = inv.lines.get_mut(i) {
                commit_line(l, f, v)?;
            }
        }
        None => match f {
            "title" => inv.title = v.trim().to_owned(),
            "notes" => inv.notes = v.to_owned(),
            "po" => inv.client.purchase_order = v.trim().to_owned(),
            _ => {}
        },
    }
    let what = crate::trf!("Invoice {}", inv.number);
    b::save(s, inv, &what)
}

fn commit_purchase(s: &mut Session, id: &str, f: &str, v: &str) -> Result<(), String> {
    let Some(mut p) = doc(id).and_then(|id| b::purchase(s, id)).cloned() else {
        return Ok(());
    };
    let v = v.trim();
    match f {
        "supplier" => p.supplier_name = v.to_owned(),
        "number" => p.number = v.to_owned(),
        "excl" => p.excl = montant(v)?,
        "vat" => p.vat = montant(v)?,
        "desc" => p.description = v.to_owned(),
        "date" => p.date = lire_jour(v).ok_or_else(|| tr("Not a date").to_owned())?,
        "echeance" if v.is_empty() => p.echeance = None,
        "echeance" => p.echeance = Some(lire_jour(v).ok_or_else(|| tr("Not a date").to_owned())?),
        _ => {}
    }
    let what = p.supplier_name.clone();
    b::save(s, p, &what)
}

fn commit_contact(s: &mut Session, id: &str, f: &str, v: &str) -> Result<(), String> {
    let Ok(cid) = serde_json::from_str::<ContactId>(&format!("\"{id}\"")) else {
        return Ok(());
    };
    let Some(c) = s.contacts.iter().find(|c| c.id == cid) else {
        return Ok(());
    };
    if f == "mention_tva" {
        return super::bill_devis::commit_mention(s, cid, v);
    }
    let mut bl = c.billing.clone().unwrap_or_default();
    let v = v.trim().to_owned();
    match f {
        "legal_name" => bl.legal_name = v,
        "siren" => bl.siren = v,
        "siret" => bl.siret = v,
        "vat_number" => bl.vat_number = v,
        "head_office" => bl.head_office = v,
        "billing_address" => bl.billing_address = v,
        "delivery_address" => bl.delivery_address = v,
        "invoice_email" => bl.invoice_email = v,
        "vat_rate" => {
            bl.vat_rate = if v.is_empty() {
                None
            } else {
                Some(b::parse_pct(&v).ok_or_else(|| tr("Not a rate").to_owned())?)
            }
        }
        "rate_day" => bl.rate_day = b::parse_cents(&v),
        "rate_hour" => bl.rate_hour = b::parse_cents(&v),
        _ => return Ok(()),
    }
    b::save_contact_billing(s, cid, (!bl.is_empty()).then_some(bl))
}

// ------------------------------------------------------------------ small parts

/// A panel of the charter: raised, bordered, rounded.
pub fn card(t: &Tokens) -> Div {
    div()
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(t.line)
        .bg(t.surface)
        .p(px(16.))
        .flex()
        .flex_col()
}

/// A card's title: its icon, its name, a tooltip.
pub fn card_head(id: &str, t: &Tokens, ico: &str, title: &str, info: Option<&str>) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .mb(px(8.))
        .font_weight(W_MEDIUM)
        .child(icon(ico, 14., t.text_muted))
        .child(crate::i18n::tr_owned(title))
        .when_some(info, |d, i| d.child(hint(&format!("{id}-info"), t, i)))
}

/// One figure of the strip at the top (70a, 70b, 70j).
#[allow(clippy::too_many_arguments)]
pub fn stat(
    id: &str,
    t: &Tokens,
    ico: &str,
    label: &str,
    value: String,
    colour: Hsla,
    sub: String,
    info: Option<&str>,
) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .px(px(14.))
        .py(px(10.))
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(icon(ico, 13., t.text_muted))
                .child(crate::i18n::tr_owned(label))
                .when_some(info, |d, i| d.child(hint(&format!("st-{id}"), t, i))),
        )
        .child(
            div()
                .id(SharedString::from(format!("st-{id}-value")))
                .text_size(px(22.))
                .font_weight(W_STRONG)
                .text_color(colour)
                .whitespace_nowrap()
                .child(value)
                .test_support(),
        )
        .child(
            div()
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .child(sub),
        )
}

/// The strip of figures: one bordered row, the figures side by side.
pub fn stats(t: &Tokens, items: Vec<Div>) -> Div {
    let n = items.len();
    let mut row = div()
        .flex()
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(t.line)
        .bg(t.surface);
    for (i, d) in items.into_iter().enumerate() {
        row = row.child(d.when(i + 1 < n, |d| d.border_r_1().border_color(t.line)));
    }
    row
}

/// A column of a table: its width (`None`: what remains), aligned right for numbers.
#[derive(Clone, Copy)]
pub struct Col {
    pub w: Option<f32>,
    pub right: bool,
}

pub const fn col(w: f32) -> Col {
    Col {
        w: Some(w),
        right: false,
    }
}
pub const fn num(w: f32) -> Col {
    Col {
        w: Some(w),
        right: true,
    }
}
pub const FILL: Col = Col {
    w: None,
    right: false,
};

pub fn cell(c: Col, el: impl IntoElement) -> Div {
    let d = div()
        .px(px(10.))
        .flex()
        .items_center()
        .gap(px(6.))
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .when(c.right, |d| d.justify_end());
    match c.w {
        // Fenêtre étroite : les colonnes se resserrent ensemble, à l'identique sur chaque ligne.
        Some(w) => d.w(px(w)).flex_shrink_1(),
        None => d.flex_1().min_w(px(140.)),
    }
    .child(el)
}

/// A table's head row.
pub fn head_row(t: &Tokens, cols: &[Col], names: &[&str]) -> Div {
    let mut r = div()
        .h(px(32.))
        .flex()
        .items_center()
        .border_b_1()
        .border_color(t.line)
        .text_size(TEXT_SM)
        .text_color(t.text_muted);
    for (c, n) in cols.iter().zip(names) {
        r = r.child(cell(*c, crate::i18n::tr_owned(n)));
    }
    r
}

/// Reelin : le titre d'une colonne tiré vers un autre.
#[derive(Clone)]
pub struct ColonneGlissee(pub &'static str, pub String);

pub struct FantomeColonne(ColonneGlissee, gpui_kit::Point<gpui_kit::Pixels>);

impl gpui_kit::Render for FantomeColonne {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = crate::theme::tokens(cx);
        div().pl(self.1.x).pt(self.1.y).child(
            div()
                .h(px(26.))
                .px(px(10.))
                .rounded(RADIUS_MD)
                .bg(t.surface_raised)
                .border_1()
                .border_color(t.focus)
                .shadow_lg()
                .text_size(TEXT_SM)
                .font_weight(W_MEDIUM)
                .text_color(t.text)
                .flex()
                .items_center()
                .child(self.0.1.clone()),
        )
    }
}

/// Reelin (D-41) : en-tête de la liste des dossiers, triée au clic (flèche sur la colonne
/// triée, second clic : sens inverse).
pub fn head_row_tri(
    t: &Tokens,
    cols: &[(&'static str, Col, &str)],
    tri: (&'static str, bool),
    cx: &mut Context<SocleApp>,
) -> Div {
    let mut r = div()
        .h(px(32.))
        .flex()
        .items_center()
        .border_b_1()
        .border_color(t.line)
        .text_size(TEXT_SM)
        .text_color(t.text_muted);
    for (k, c, n) in cols {
        let k = *k;
        let on = tri.0 == k;
        let fleche = if on {
            if tri.1 { " ↓" } else { " ↑" }
        } else {
            ""
        };
        let lit = t.accent_soft;
        let nom = crate::i18n::tr_owned(n);
        r = r.child(cell(
            *c,
            div()
                .id(SharedString::from(format!("tri-{k}")))
                .cursor_pointer()
                .rounded(RADIUS_SM)
                .px(px(2.))
                .when(on, |d| d.text_color(t.text))
                .hover(|d| d.text_color(t.text))
                .child(format!("{}{fleche}", nom))
                // Glisser un titre sur un autre : la colonne se place avant lui (14/12/2026).
                .on_drag(ColonneGlissee(k, nom.clone()), |g, decalage, _, cx| {
                    let g = g.clone();
                    cx.new(|_| FantomeColonne(g, decalage))
                })
                .drag_over::<ColonneGlissee>(move |d, _, _, _| d.bg(lit))
                .on_drop(cx.listener(move |_this, g: &ColonneGlissee, _, cx| {
                    crate::reelin::placer_colonne(g.0, k);
                    cx.notify();
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        let cur = s.billing.ui.tri.unwrap_or(("no", true));
                        let desc = if cur.0 == k {
                            !cur.1
                        } else {
                            !matches!(k, "name" | "client" | "lead" | "status")
                        };
                        s.billing.ui.tri = Some((k, desc));
                    }
                    cx.notify();
                })),
        ));
    }
    r
}

/// A table's row (`id` for clicks and the tests).
pub fn row_of(id: impl Into<SharedString>, t: &Tokens, on: bool) -> Stateful<Div> {
    div()
        .id(gpui_kit::ElementId::Name(id.into()))
        .h(px(34.))
        .flex_none()
        .flex()
        .items_center()
        .border_b_1()
        .border_color(t.line)
        .cursor_pointer()
        .when(on, |d| d.bg(t.accent_soft))
        .when(!on, |d| d.hover(|d| d.bg(t.surface_hover)))
}

/// A thin bar: `part` of `whole`, its colour.
pub fn bar(t: &Tokens, part: i64, whole: i64, colour: Hsla, w: f32) -> Div {
    let f = if whole > 0 {
        (part as f32 / whole as f32).clamp(0., 1.)
    } else {
        0.
    };
    div()
        .w(px(w))
        .h(px(5.))
        .flex_none()
        .rounded_full()
        .bg(t.surface_active)
        .child(div().h_full().w(px(w * f)).rounded_full().bg(colour))
}

/// `+1.5 d` in orange: an overrun.
pub fn over_chip(t: &Tokens, minutes: i64, mad: i64) -> Div {
    chip(t, Tone::Warn, format!("+{}", b::days(minutes, mad)), false)
}

/// The tone of an invoice's state (70d).
pub fn state_chip(t: &Tokens, inv: &Invoice, avoirs: &Avoirs, today: i64) -> Div {
    if let Some(d) = avoirs.retard(inv, today) {
        return chip(
            t,
            Tone::Warn,
            crate::i18n::plural(d as usize, "Due {} day ago", "Due {} days ago"),
            false,
        );
    }
    let tone = match inv.state() {
        InvoiceState::Draft | InvoiceState::Issued => Tone::Neutral,
        InvoiceState::Sent => Tone::Neutral,
        InvoiceState::Approved => Tone::Set,
        InvoiceState::Disputed => Tone::Warn,
        InvoiceState::Rejected => Tone::Danger,
        InvoiceState::Cashed => Tone::Ok,
    };
    let label = if inv.is_credit() && inv.issued() {
        tr("Credit note").to_owned()
    } else if avoirs.annulee(inv) {
        "Annulée par avoir".to_owned()
    } else {
        tr(inv.state().label()).to_owned()
    };
    chip(t, tone, label, false)
}

pub fn project_chip(t: &Tokens, st: ProjectStatus) -> Div {
    let tone = match st {
        ProjectStatus::NoQuote | ProjectStatus::QuoteDraft | ProjectStatus::QuoteSent => {
            Tone::Neutral
        }
        ProjectStatus::InProduction => Tone::Set,
        ProjectStatus::ToInvoice => Tone::Warn,
        ProjectStatus::Overdue => Tone::Danger,
        ProjectStatus::Paid => Tone::Ok,
    };
    chip(t, tone, crate::i18n::tr_owned(st.label()), false)
}

/// An activity's icon (its own, or the tag).
pub fn act_icon(a: Option<&Activity>) -> &str {
    a.and_then(|a| a.icon.as_deref()).unwrap_or("tag")
}

/// A button showing a choice and opening its list.
pub fn select(
    id: impl Into<SharedString>,
    s: &Session,
    t: &Tokens,
    label: String,
    f: Field,
    cx: &mut Context<SocleApp>,
) -> AnyElement {
    select_as(id, s, t, label, f, false, cx)
}

/// `select` without its frame (a table's cell).
pub fn select_bare(
    id: impl Into<SharedString>,
    s: &Session,
    t: &Tokens,
    label: String,
    f: Field,
    cx: &mut Context<SocleApp>,
) -> AnyElement {
    select_as(id, s, t, label, f, true, cx)
}

fn select_as(
    id: impl Into<SharedString>,
    s: &Session,
    t: &Tokens,
    label: String,
    f: Field,
    bare: bool,
    cx: &mut Context<SocleApp>,
) -> AnyElement {
    let id: SharedString = id.into();
    let open = s.billing.ui.menu == Some(Menu::Pick(f));
    div()
        .relative()
        .w_full()
        .child(
            div()
                .id(gpui_kit::ElementId::Name(id))
                .h(CONTROL_MD)
                .w_full()
                .px(px(10.))
                .flex()
                .items_center()
                .gap(px(6.))
                .rounded(RADIUS_MD)
                .when(!bare, |d| {
                    d.border_1()
                        .border_color(t.line_strong)
                        .bg(t.surface_raised)
                })
                .when(bare, |d| d.px(px(4.)))
                .cursor_pointer()
                .hover(|d| d.bg(t.surface_hover))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(label),
                )
                .child(icon("chevron", 12., t.text_muted))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.bill_menu(Menu::Pick(f), cx)
                }))
                .test_support(),
        )
        .when(open, |d| d.child(pick_menu(s, f, t, cx)))
        .into_any_element()
}

/// Dans la liste des projets d'un devis : ceux des autres clients.
const AUTRE: &str = "autre";

/// The options of a list: id, label, icon, chosen.
pub fn options(s: &Session, f: Field) -> Vec<(String, String, Option<&'static str>, bool)> {
    let projects = || {
        let mut v: Vec<(String, String, Option<&'static str>, bool)> =
            vec![(String::new(), tr("— Overheads").to_owned(), None, false)];
        v.extend(
            b::projects(s)
                .into_iter()
                .map(|p| (p.page.to_string(), p.name, Some("briefcase"), false)),
        );
        v
    };
    let acts = |none: &str| {
        let mut v: Vec<(String, String, Option<&'static str>, bool)> =
            vec![(String::new(), crate::i18n::tr_owned(none), None, false)];
        v.extend(
            b::rates(s)
                .activities
                .into_iter()
                .map(|a| (a.id, a.name, Some("tag"), false)),
        );
        v
    };
    let mut v = match f {
        Field::PurchaseProject(id) => {
            let cur = b::purchase(s, id)
                .and_then(|p| p.project)
                .map(|p| p.to_string())
                .unwrap_or_default();
            projects()
                .into_iter()
                .map(|(k, l, i, _)| {
                    let on = k == cur;
                    (k, l, i, on)
                })
                .collect()
        }
        Field::QuoteProject(id) => {
            let cur = b::quote(s, id)
                .and_then(|p| p.project)
                .map(|p| p.to_string())
                .unwrap_or_default();
            let client = b::quote(s, id).and_then(|q| q.client.contact.c());
            let autres: Vec<String> = b::projects(s)
                .iter()
                .filter(|p| super::bill_rangement::d_un_autre(s, p, client))
                .map(|p| p.page.to_string())
                .collect();
            let mut v = projects();
            v[0].1 = tr("No project").to_owned();
            // Celui d'un autre client ne se prend pas d'un clic à côté (L-47).
            v.retain(|(k, ..)| *k == cur || !autres.contains(k));
            if !autres.is_empty() {
                v.push((
                    AUTRE.to_owned(),
                    "Projet d'un autre client…".to_owned(),
                    None,
                    false,
                ));
            }
            v.into_iter()
                .map(|(k, l, i, _)| {
                    let on = k == cur;
                    (k, l, i, on)
                })
                .collect()
        }
        Field::PurchaseActivity(id) => {
            let cur = b::purchase(s, id)
                .and_then(|p| p.activity.clone())
                .unwrap_or_default();
            acts("No activity")
                .into_iter()
                .map(|(k, l, i, _)| {
                    let on = k == cur;
                    (k, l, i, on)
                })
                .collect()
        }
        Field::PurchaseCategory(id) => {
            let cur = b::purchase(s, id)
                .map(|p| p.category.clone())
                .unwrap_or_default();
            CATEGORIES
                .iter()
                .map(|c| (c.to_string(), crate::i18n::tr_owned(c), None, *c == cur))
                .collect()
        }
        Field::Client(..) | Field::DevisDevise(_) | Field::DevisLangue(_) => {
            super::bill_devis::options(s, f)
        }
        Field::Frais(c) => super::bill_frais::options(s, c),
        Field::Cachet(c) => super::bill_cachet::options(s, c),
        Field::PurchaseSupplier(_)
        | Field::QuoteClient(_)
        | Field::InvoiceClient(_)
        | Field::AccordClient(_) => {
            let cur = match f {
                Field::PurchaseSupplier(id) => b::purchase(s, id).and_then(|p| p.supplier),
                Field::QuoteClient(id) => b::quote(s, id).and_then(|q| q.client.contact),
                Field::InvoiceClient(id) => b::invoice(s, id).and_then(|q| q.client.contact),
                Field::AccordClient(i) => s.billing.ui.cat_fiche.as_ref().and_then(|a| {
                    let c = crate::catalogue::catalogue(s);
                    c.fiche(a)?.accords.get(i)?.client
                }),
                _ => None,
            };
            let mut ids = if matches!(f, Field::PurchaseSupplier(_)) {
                b::freelancers(s)
            } else {
                b::clients(s)
            };
            let mut rest: Vec<ContactId> = s
                .contacts
                .iter()
                .filter(|c| !ids.contains(&c.id))
                .map(|c| c.id)
                .collect();
            rest.sort_by_key(|id| cleis_core::text::fold(&b::contact_name(s, Some(*id))));
            ids.extend(rest);
            ids.into_iter()
                .map(|id| {
                    (
                        id.to_string(),
                        b::contact_name(s, Some(id)),
                        Some("user"),
                        Some(id) == cur.c(),
                    )
                })
                .collect()
        }
        Field::LineUnit(id, i) => {
            let cur = b::quote(s, id)
                .map(|q| q.lines.clone())
                .or_else(|| b::invoice(s, id).map(|q| q.lines.clone()))
                .and_then(|l| l.get(i).map(|l| l.unit));
            Unit::ALL
                .iter()
                .map(|u| {
                    (
                        u.label().to_owned(),
                        crate::i18n::tr_owned(u.label()),
                        None,
                        Some(*u) == cur,
                    )
                })
                .collect()
        }
        Field::LineOption(id, i) => {
            let ligne = b::quote(s, id)
                .map(|q| &q.lines)
                .or_else(|| b::invoice(s, id).map(|f| &f.lines))
                .and_then(|l| l.get(i));
            let cur = b::settings(s).currency;
            match ligne.map(|l| (&l.kind, &l.variante)) {
                Some((LineKind::Activity(a), choisie)) => crate::catalogue::catalogue(s)
                    .fiche(a)
                    .map(|f| {
                        f.options
                            .iter()
                            .map(|o| {
                                (
                                    o.nom.clone(),
                                    format!("{} · {}", o.nom, b::exact(o.prix, &cur)),
                                    None,
                                    o.nom == *choisie,
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                _ => vec![],
            }
        }
        Field::ProjectLead(page) => {
            let cur = b::projects(s)
                .into_iter()
                .find(|p| p.page == page)
                .and_then(|p| b::lead_of(s, &p));
            s.org
                .as_ref()
                .and_then(|o| o.state.as_ref())
                .map(|st| {
                    st.members
                        .iter()
                        .filter(|m| !m.revoked)
                        .map(|m| {
                            (
                                m.id.to_string(),
                                m.name.clone(),
                                Some("user"),
                                Some(m.id) == cur,
                            )
                        })
                        .collect()
                })
                .unwrap_or_default()
        }
        Field::InvoiceState(id) => {
            let cur = b::invoice(s, id).map(|i| i.state());
            [
                InvoiceState::Sent,
                InvoiceState::Approved,
                InvoiceState::Disputed,
                InvoiceState::Rejected,
                InvoiceState::Cashed,
            ]
            .iter()
            .map(|st| {
                (
                    st.label().to_owned(),
                    crate::i18n::tr_owned(st.label()),
                    None,
                    Some(*st) == cur,
                )
            })
            .collect()
        }
        Field::NewInvoice(page) => super::bill_facturer::menu(s, page),
        Field::DelaiFacture(id) => super::bill_facturer::delais_facture(s, id),
        Field::ModeleDevis(_)
        | Field::StatutElectronique(_)
        | Field::Plateforme
        | Field::RecueCommande(_)
        | Field::RecueDossier(_)
        | Field::RefusRecue(_) => super::bill_electronique::options(s, f),
        Field::Group => [
            ("", "None"),
            ("client", "Client"),
            ("status", "Status"),
            ("lead", "Lead"),
        ]
        .iter()
        .map(|(k, l)| {
            (
                k.to_string(),
                crate::i18n::tr_owned(l),
                None,
                s.billing.ui.group.unwrap_or("") == *k,
            )
        })
        .collect(),
        Field::Filter => vec![(
            "over".into(),
            tr("With an overrun").to_owned(),
            Some("hourglass"),
            s.billing.ui.only_over,
        )],
    };
    // A long list keeps the chosen one first? No: the order of the list, the chosen one ticked.
    v.truncate(400);
    v
}

/// The menu of a list, under its button.
pub fn pick_menu(s: &Session, f: Field, t: &Tokens, cx: &mut Context<SocleApp>) -> AnyElement {
    // En place (et non `absolute`) : sa hauteur compte, il s'ouvre vers le haut en bas de fenêtre.
    let mut m = menu_box(t)
        .relative()
        .id("bill-pick")
        .min_w(px(220.))
        .max_h(px(360.))
        .overflow_y_scroll()
        .occlude();
    for (i, (k, label, ico, on)) in options(s, f).into_iter().enumerate() {
        let key = k.clone();
        m = m.child(
            menu_item(
                SharedString::from(format!("bpick-{i}")),
                t,
                ico,
                label,
                false,
            )
            .child(div().flex_1())
            .when(on, |d| d.child(icon("check", 14., t.accent_text)))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.bill_choose(f, key.clone(), window, cx)
            }))
            .test_support(),
        );
    }
    popup_below_left(drop_in(m.test_support()), CONTROL_MD).into_any_element()
}

impl SocleApp {
    /// A choice made in a list.
    pub fn bill_choose(
        &mut self,
        f: Field,
        k: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        s.billing.ui.menu = None;
        let page = |k: &str| -> Option<PageId> { serde_json::from_str(&format!("\"{k}\"")).ok() };
        let contact =
            |k: &str| -> Option<ContactId> { serde_json::from_str(&format!("\"{k}\"")).ok() };
        let r: Result<(), String> = match f {
            Field::PurchaseProject(id) => b::purchase(s, id).cloned().map_or(Ok(()), |mut p| {
                p.project = (page(&k)).r();
                let w = p.supplier_name.clone();
                b::save(s, p, &w)
            }),
            Field::PurchaseActivity(id) => b::purchase(s, id).cloned().map_or(Ok(()), |mut p| {
                p.activity = (!k.is_empty()).then(|| k.clone());
                let w = p.supplier_name.clone();
                b::save(s, p, &w)
            }),
            Field::PurchaseCategory(id) => b::purchase(s, id).cloned().map_or(Ok(()), |mut p| {
                p.category = k.clone();
                let w = p.supplier_name.clone();
                b::save(s, p, &w)
            }),
            Field::PurchaseSupplier(id) => b::purchase(s, id).cloned().map_or(Ok(()), |mut p| {
                p.supplier = (contact(&k)).r();
                p.supplier_name = b::contact_name(s, p.supplier.c());
                let w = p.supplier_name.clone();
                b::save(s, p, &w)
            }),
            Field::QuoteProject(id) if k == AUTRE => {
                return self.bill_dialog(Some(Dialog::AutreProjet(id, None)), cx);
            }
            Field::QuoteProject(id) => super::bill_rangement::ranger(s, id, page(&k)),
            Field::QuoteClient(id) => {
                let c = contact(&k);
                if let Some(c) = c.filter(|c| super::bill_rangement::a_detacher(s, id, Some(*c))) {
                    return self.bill_dialog(Some(Dialog::ClientDevis(id, c)), cx);
                }
                super::bill_rangement::changer_client(s, id, c)
            }
            Field::InvoiceClient(id) => super::bill_rangement::choisir_client(s, id, contact(&k)),
            Field::LineUnit(id, i) => {
                let u = Unit::ALL
                    .into_iter()
                    .find(|u| u.label() == k)
                    .unwrap_or_default();
                if let Some(mut q) = b::quote(s, id).cloned() {
                    if let Some(l) = q.lines.get_mut(i) {
                        l.unit = u;
                    }
                    let w = crate::trf!("Quote {}", q.number);
                    b::save(s, q, &w)
                } else if let Some(mut q) = b::invoice(s, id).cloned().filter(|i| !i.issued()) {
                    if let Some(l) = q.lines.get_mut(i) {
                        l.unit = u;
                    }
                    let w = crate::trf!("Invoice {}", q.number);
                    b::save(s, q, &w)
                } else {
                    Ok(())
                }
            }
            Field::LineOption(id, i) => super::bill_docs::choisir_option(s, id, i, &k),
            Field::Frais(c) => {
                self.bill_frais_choix(c, &k, cx);
                return;
            }
            Field::Cachet(c) => {
                self.bill_cachet_choix(c, &k, cx);
                return;
            }
            Field::Client(..) | Field::DevisDevise(_) | Field::DevisLangue(_) => {
                super::bill_devis::choisir(s, f, &k)
            }
            Field::AccordClient(i) => match s.billing.ui.cat_fiche.clone() {
                Some(a) => {
                    let c = contact(&k);
                    let nom = b::contact_name(s, c);
                    crate::catalogue::changer_accords(s, &a, |v| {
                        if let Some(x) = v.get_mut(i) {
                            (x.client, x.nom) = (c.r(), nom);
                        }
                    })
                }
                None => Ok(()),
            },
            Field::ProjectLead(pg) => {
                let sp = b::space(s).unwrap_or_default();
                let mut pb = b::project_bill(s, pg).cloned().unwrap_or(ProjectBill {
                    page: pg.r(),
                    space: sp.r(),
                    ..Default::default()
                });
                pb.lead = serde_json::from_str(&format!("\"{k}\"")).ok();
                b::save(s, pb, &b::project_name(s, Some(pg)))
            }
            Field::InvoiceState(id) => {
                let st = [
                    InvoiceState::Sent,
                    InvoiceState::Approved,
                    InvoiceState::Disputed,
                    InvoiceState::Rejected,
                    InvoiceState::Cashed,
                ]
                .into_iter()
                .find(|x| x.label() == k);
                if let Some(st) = st {
                    if matches!(st, InvoiceState::Disputed | InvoiceState::Rejected) {
                        s.billing.ui.dialog = Some(Dialog::State(id, st));
                        cx.notify();
                        return;
                    }
                    if st == InvoiceState::Cashed {
                        if let Err(e) = b::exiger(s, &[Droit::Paiements]) {
                            self.toast(e, cx);
                            return;
                        }
                        s.billing.ui.dialog = Some(Dialog::Payment(id));
                        cx.notify();
                        return;
                    }
                    super::bill_docs::set_state(s, id, st, String::new())
                } else {
                    Ok(())
                }
            }
            Field::NewInvoice(pg) => return self.bill_facturer_choix(pg, &k, cx),
            Field::DelaiFacture(id) => super::bill_facturer::regler_delai(s, id, &k),
            Field::ModeleDevis(_)
            | Field::StatutElectronique(_)
            | Field::Plateforme
            | Field::RecueCommande(_)
            | Field::RecueDossier(_)
            | Field::RefusRecue(_) => {
                self.bill_choisir_electronique(f, &k, cx);
                return;
            }
            Field::Group => {
                s.billing.ui.group = match k.as_str() {
                    "client" => Some("client"),
                    "status" => Some("status"),
                    "lead" => Some("lead"),
                    _ => None,
                };
                Ok(())
            }
            Field::Filter => {
                s.billing.ui.only_over = !s.billing.ui.only_over;
                Ok(())
            }
        };
        if let Err(e) = r {
            self.toast(e, cx);
        }
        let _ = window;
        self.billing_saved(cx);
    }
}

// ------------------------------------------------------------------ the tab

/// The Billing tab: sidebar, the view, the status bar.
pub fn page(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let ui = &s.billing.ui;
    let center: AnyElement = if b::space(s).is_none() {
        no_access(s, t, cx).into_any_element()
    } else {
        match ui.view {
            View::Projects(p) => super::bill_projects::list(s, p, t, cx).into_any_element(),
            View::Project(pg) => super::bill_projects::cockpit(s, pg, t, cx).into_any_element(),
            View::Quotes => super::bill_docs::quotes(s, t, cx).into_any_element(),
            View::Quote(id) => super::bill_docs::quote_page(s, id, t, cx).into_any_element(),
            View::Invoices => super::bill_docs::invoices(s, t, cx).into_any_element(),
            View::Purchases => super::bill_docs::purchases(s, t, cx).into_any_element(),
            View::Clients => people(s, true, t, cx).into_any_element(),
            View::Freelancers => people(s, false, t, cx).into_any_element(),
            View::Rates => super::bill_catalogue::page(s, t, cx).into_any_element(),
            View::Costs => super::bill_couts::page(s, t, cx).into_any_element(),
            View::CatEchange => super::bill_cat_echange::page(s, t, cx).into_any_element(),
            View::Orders => super::bill_projects::commandes_en_cours(s, t, cx).into_any_element(),
            View::Modeles => super::bill_modeles::page(s, t, cx).into_any_element(),
            View::Recues => super::bill_electronique::recues(s, t, cx).into_any_element(),
            View::Anciens => super::bill_anciens::page(s, t, cx).into_any_element(),
        }
    };
    let crumb = crumb(s);
    div()
        .relative()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .flex()
        .flex_col()
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .when(!s.prefs.hidden_sidebars.contains("billing"), |d| {
                    d.child(crate::ui::side_in(
                        "billing-side-in",
                        false,
                        crate::ui::resizable(
                            sidebar(s, t, cx),
                            crate::ui::PanelDrag {
                                key: "billing-side",
                                right: false,
                                min: 180.,
                                max: 400.,
                            },
                            t,
                            cx,
                        ),
                    ))
                })
                .when_some(
                    crate::ui::leaving(s, "billing")
                        .filter(|_| s.prefs.hidden_sidebars.contains("billing")),
                    |d, since| {
                        let w = f32::from(crate::ui::panel_width(s, "billing-side", SIDEBAR_W));
                        d.child(crate::ui::side_out(
                            "billing-side",
                            since,
                            false,
                            w,
                            sidebar(s, t, cx),
                        ))
                    },
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(crate::ui::page_in(
                            format!("bill-{:?}", ui.view),
                            div().flex_1().min_h_0().flex().flex_col().child(center),
                        )),
                ),
        )
        .child(
            div()
                .h(STATUSBAR_H)
                .flex_none()
                .flex()
                .items_center()
                .gap(px(12.))
                .px(px(12.))
                .border_t_1()
                .border_color(t.line)
                .bg(t.surface)
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(icon(view_icon(ui.view), 12., t.text_muted))
                        .child(crumb),
                )
                .child(
                    div()
                        .id("bill-enc")
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(icon("shield", 12., t.text_muted))
                        .child(tr("End-to-end encryption"))
                        .tooltip(tip(tr("Only the members of the Billing space open it"))),
                ),
        )
}

fn view_icon(v: View) -> &'static str {
    match v {
        View::Projects(_) | View::Project(_) => "briefcase",
        View::Quotes | View::Quote(_) => "file",
        View::Invoices => "receipt",
        View::Purchases => "cart",
        View::Clients => "users",
        View::Freelancers => "user",
        View::Rates => "tag",
        View::Costs => "pie",
        View::Orders => "cart",
        View::CatEchange => "upload",
        View::Modeles => "file",
        View::Recues => "inbox",
        View::Anciens => "folder",
    }
}

fn crumb(s: &Session) -> String {
    let ui = &s.billing.ui;
    let period = crate::i18n::tr_owned(ui.period.label()).to_lowercase();
    match ui.view {
        View::Projects(Pick::All) => format!("{} · {}", tr("Projects"), period),
        View::Projects(Pick::PreSale) => "Dossiers · avant-vente et AO".to_owned(),
        View::Projects(Pick::Done) => "Dossiers · terminés".to_owned(),
        View::Orders => "Commandes en cours".to_owned(),
        View::Projects(Pick::Production) => format!("{} · {}", tr("Projects"), tr("In production")),
        View::Projects(Pick::ToInvoice) => format!("{} · {}", tr("Projects"), tr("To invoice")),
        View::Projects(Pick::Overdue) => format!("{} · {}", tr("Projects"), tr("Overdue")),
        View::Project(p) => format!("{} › {}", tr("Projects"), b::project_name(s, Some(p))),
        View::Quotes => tr("Quotes").to_owned(),
        View::Quote(id) => format!(
            "{} › {}",
            tr("Quotes"),
            b::quote(s, id)
                .map(|q| q.number.clone())
                .unwrap_or_default()
        ),
        View::Invoices => match ui.invoice.and_then(|i| b::invoice(s, i)) {
            Some(i) => format!("{} · {}", tr("Invoices"), i.number),
            None => tr("Invoices").to_owned(),
        },
        View::Purchases => format!(
            "{} · {}",
            tr("Purchases"),
            tr(match ui.bought {
                Bought::ToCheck => "to check",
                Bought::Approved => "approved",
                Bought::Paid => "paid",
                Bought::All => "all",
            })
        ),
        View::Clients => format!("{} › {}", tr("Billing"), tr("Clients")),
        View::Freelancers => format!("{} › {}", tr("Billing"), tr("Freelancers")),
        View::Rates => format!("{} › Catalogue", tr("Billing")),
        View::Costs => format!("{} › Coûts et marges", tr("Billing")),
        View::CatEchange => format!("{} › Importer, exporter", tr("Billing")),
        View::Modeles => format!("{} › Modèles de devis", tr("Billing")),
        View::Recues => "Factures reçues".to_owned(),
        View::Anciens => "Anciens dossiers".to_owned(),
    }
}

fn sidebar(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Stateful<Div> {
    // Reelin (D-41) : Ventes et Achats passent ici. Dossiers par étape, puis le côté client et
    // le côté fournisseurs (droit Facturation : administrateurs pour l'instant).
    use super::contacts::side_item;
    let v = s.billing.ui.view;
    // Navigation B (D-44) : le catalogue et ses réglages ont leur propre colonne.
    if matches!(
        v,
        View::Rates | View::Costs | View::CatEchange | View::Modeles
    ) {
        return super::bill_catalogue::sidebar(s, t, cx);
    }
    let liste = s.billing.ui.liste;
    let bought = s.billing.ui.bought;
    let open = b::space(s).is_some();
    let today = super::commun::today();
    let mut picks = [0usize; 6];
    if open {
        for p in b::projects(s) {
            let f = b::figures_of(s, p.page);
            picks[0] += 1;
            match b::status_of(s, &p, &f) {
                ProjectStatus::NoQuote | ProjectStatus::QuoteDraft | ProjectStatus::QuoteSent => {
                    picks[1] += 1
                }
                ProjectStatus::InProduction => picks[2] += 1,
                ProjectStatus::ToInvoice => picks[3] += 1,
                ProjectStatus::Overdue => picks[4] += 1,
                ProjectStatus::Paid => picks[5] += 1,
            }
        }
    }
    let nq = |l: Liste| {
        b::quotes(s)
            .into_iter()
            .filter(|q| l.garde_devis(q))
            .count()
    };
    let ni = |l: Liste| {
        b::invoices(s)
            .into_iter()
            .filter(|i| l.garde_facture(i, today))
            .count()
    };
    let np = |f: &dyn Fn(&reelin_core::facturation::Purchase) -> bool| {
        b::purchases(s).into_iter().filter(|p| f(p)).count()
    };
    let go = |view: View, l: Liste, bt: Option<Bought>| {
        move |this: &mut SocleApp,
              _: &gpui_kit::ClickEvent,
              window: &mut Window,
              cx: &mut Context<SocleApp>| {
            this.bill_focus(window, cx);
            if let Some(s) = this.session() {
                s.billing.ui.liste = l;
                if let Some(bt) = bt {
                    s.billing.ui.bought = bt;
                }
            }
            this.bill_go(view, cx)
        }
    };
    #[allow(clippy::too_many_arguments)]
    let item = |id: &'static str,
                ico: &'static str,
                label: &str,
                n: Option<usize>,
                on: bool,
                view: View,
                l: Liste,
                bt: Option<Bought>,
                cx: &mut Context<SocleApp>| {
        // Ce qui attend garde sa couleur une fois la famille dépliée (L-21).
        let couleur = match id {
            "bill-i-retard" => Some(t.danger_text),
            "bill-q-relancer" | "bill-i-emettre" | "bill-recues" | "bill-purchases"
            | "bill-p-payer" => Some(t.warning_text),
            _ => None,
        }
        .filter(|_| n.is_some_and(|n| n > 0));
        side_item(
            id,
            t,
            Some(ico),
            crate::i18n::tr_owned(label),
            n.filter(|_| couleur.is_none()),
            on,
        )
        .when_some(couleur.zip(n), |d, (c, n)| {
            d.child(
                div()
                    .text_size(TEXT_SM)
                    .font_weight(W_MEDIUM)
                    .text_color(c)
                    .child(n.to_string()),
            )
        })
        .on_click(cx.listener(go(view, l, bt)))
        .test_support()
    };
    let droit = b::is_admin(s);
    let cote_client = b::peut(s, Droit::VoirFactures) || b::peut(s, Droit::Facturer);
    let cote_fourn = b::peut(s, Droit::VoirFactures) || b::peut(s, Droit::Achats);
    let pk = |p: Pick| v == View::Projects(p);
    let lv = |vv: View, l: Liste| v == vv && liste == l;
    let pv = |l: Liste, bt: Bought| v == View::Purchases && liste == l && bought == bt;
    // Retours du 14/12 : familles repliables (préférence gardée), liste qui défile, Tarifs et
    // coûts et Réglages toujours visibles en bas.
    let folded = |k: &str| s.prefs.folded_sections.contains(k);
    // Côté client et Côté fournisseurs : repliés par défaut (19/12/2026) ; leur clé (« + »)
    // présente veut dire ouvert.
    let ferme = |k: &str| !s.prefs.folded_sections.contains(k);
    let mut doss = div().flex().flex_col().gap(px(2.));
    doss = doss.child(item(
        "bill-projects",
        "briefcase",
        "Tous les dossiers",
        Some(picks[0]),
        pk(Pick::All) || matches!(v, View::Project(_)),
        View::Projects(Pick::All),
        Liste::Tout,
        None,
        cx,
    ));
    doss = doss.child(item(
        "bill-v-presale",
        "target",
        "Avant-vente et AO",
        Some(picks[1]),
        pk(Pick::PreSale),
        View::Projects(Pick::PreSale),
        Liste::Tout,
        None,
        cx,
    ));
    doss = doss.child(item(
        "bill-v-production",
        "clock",
        "En production",
        Some(picks[2]),
        pk(Pick::Production),
        View::Projects(Pick::Production),
        Liste::Tout,
        None,
        cx,
    ));
    doss = doss.child(item(
        "bill-v-toinvoice",
        "send",
        "À facturer",
        Some(picks[3]),
        pk(Pick::ToInvoice),
        View::Projects(Pick::ToInvoice),
        Liste::Tout,
        None,
        cx,
    ));
    doss = doss.child(item(
        "bill-v-overdue",
        "warn",
        "En retard",
        Some(picks[4]),
        pk(Pick::Overdue),
        View::Projects(Pick::Overdue),
        Liste::Tout,
        None,
        cx,
    ));
    doss = doss.child(item(
        "bill-v-done",
        "check",
        "Terminés",
        Some(picks[5]),
        pk(Pick::Done),
        View::Projects(Pick::Done),
        Liste::Tout,
        None,
        cx,
    ));
    let mut client = div().flex().flex_col().gap(px(2.));
    client = client.child(item(
        "bill-quotes",
        "file",
        "Devis",
        Some(nq(Liste::Tout)),
        lv(View::Quotes, Liste::Tout) || matches!(v, View::Quote(_)),
        View::Quotes,
        Liste::Tout,
        None,
        cx,
    ));
    client = client.child(item(
        "bill-q-relancer",
        "send",
        "Devis à relancer",
        Some(nq(Liste::ARelancer)),
        lv(View::Quotes, Liste::ARelancer),
        View::Quotes,
        Liste::ARelancer,
        None,
        cx,
    ));
    client = client.child(item(
        "bill-invoices",
        "receipt",
        "Factures",
        Some(ni(Liste::Tout)),
        lv(View::Invoices, Liste::Tout),
        View::Invoices,
        Liste::Tout,
        None,
        cx,
    ));
    client = client.child(item(
        "bill-i-emettre",
        "file",
        "Factures à émettre",
        Some(ni(Liste::AEmettre)),
        lv(View::Invoices, Liste::AEmettre),
        View::Invoices,
        Liste::AEmettre,
        None,
        cx,
    ));
    client = client.child(item(
        "bill-i-encaisser",
        "clock",
        "À encaisser",
        Some(ni(Liste::AEncaisser)),
        lv(View::Invoices, Liste::AEncaisser),
        View::Invoices,
        Liste::AEncaisser,
        None,
        cx,
    ));
    client = client.child(item(
        "bill-i-retard",
        "warn",
        "En retard de paiement",
        Some(ni(Liste::EnRetard)),
        lv(View::Invoices, Liste::EnRetard),
        View::Invoices,
        Liste::EnRetard,
        None,
        cx,
    ));
    client = client.child(item(
        "bill-i-encaissees",
        "check",
        "Encaissées",
        Some(ni(Liste::Encaissees)),
        lv(View::Invoices, Liste::Encaissees),
        View::Invoices,
        Liste::Encaissees,
        None,
        cx,
    ));
    client = client.child(item(
        "bill-clients",
        "users",
        "Fiches clients",
        Some(b::clients(s).len()),
        v == View::Clients,
        View::Clients,
        Liste::Tout,
        None,
        cx,
    ));
    let mut fourn = div().flex().flex_col().gap(px(2.));
    fourn = fourn.child(item(
        "bill-orders",
        "cart",
        "Commandes en cours",
        Some(
            b::commandes(s)
                .iter()
                .filter(|c| c.statut.engagee())
                .count(),
        ),
        v == View::Orders,
        View::Orders,
        Liste::Tout,
        None,
        cx,
    ));
    let recues = super::bill_electronique::a_verifier(s);
    if !b::limite(s) {
        fourn = fourn.child(item(
            "bill-recues",
            "inbox",
            "Factures reçues",
            Some(recues),
            v == View::Recues,
            View::Recues,
            Liste::Tout,
            None,
            cx,
        ));
    }
    fourn = fourn.child(item(
        "bill-purchases",
        "cart",
        "Achats à valider",
        Some(np(&|p| {
            matches!(
                p.status,
                PurchaseStatus::Received | PurchaseStatus::Disputed
            )
        })),
        pv(Liste::Tout, Bought::ToCheck),
        View::Purchases,
        Liste::Tout,
        Some(Bought::ToCheck),
        cx,
    ));
    fourn = fourn.child(item(
        "bill-p-payer",
        "receipt",
        "Factures à payer",
        Some(np(&|p| p.status == PurchaseStatus::Approved)),
        pv(Liste::Tout, Bought::Approved),
        View::Purchases,
        Liste::Tout,
        Some(Bought::Approved),
        cx,
    ));
    fourn = fourn.child(item(
        "bill-p-frais",
        "receipt",
        "Frais à rembourser",
        Some(np(&|p| reelin_core::frais::rembourse_a(p).is_some())),
        pv(Liste::ARembourser, Bought::All),
        View::Purchases,
        Liste::ARembourser,
        Some(Bought::All),
        cx,
    ));
    fourn = fourn.child(item(
        "bill-p-refacturer",
        "send",
        "À refacturer",
        Some(np(&|p| p.rebill && p.rebilled_on.is_none())),
        pv(Liste::ARefacturer, Bought::All),
        View::Purchases,
        Liste::ARefacturer,
        Some(Bought::All),
        cx,
    ));
    fourn = fourn.child(item(
        "bill-p-tous",
        "cart",
        "Tous les achats",
        Some(np(&|_| true)),
        pv(Liste::Tout, Bought::All),
        View::Purchases,
        Liste::Tout,
        Some(Bought::All),
        cx,
    ));
    fourn = fourn.child(item(
        "bill-freelancers",
        "user",
        "Prestataires",
        Some(b::freelancers(s).len()),
        v == View::Freelancers,
        View::Freelancers,
        Liste::Tout,
        None,
        cx,
    ));
    use crate::ui::{fold_head, fold_section};
    let mut liste = div()
        .id("billing-side-list")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(2.));
    if open {
        liste = liste
            .child(fold_head(
                "bill-g-dossiers",
                "bill-dossiers",
                "Dossiers",
                folded("bill-dossiers"),
                t,
                cx,
            ))
            .children(fold_section(
                s,
                "bill-dossiers",
                folded("bill-dossiers"),
                doss,
            ));
        // Maquette « ColonneDossiers » : repliée, une famille montre ce qui attend (pastille),
        // et le détail au survol.
        let attente = |enfant: AnyElement,
                       id: &'static str,
                       ferme: bool,
                       pastille: Option<(String, bool)>,
                       detail: String| {
            div()
                .id(id)
                .relative()
                .child(enfant)
                .when_some(pastille.filter(|_| ferme), |d, (txt, alerte)| {
                    d.child(
                        // La hauteur et la marge du titre : la pastille est au milieu de sa ligne.
                        div()
                            .absolute()
                            .right(px(8.))
                            .top(px(8.))
                            .h(px(28.))
                            .flex()
                            .items_center()
                            .child(
                                div()
                                    .px(px(6.))
                                    .rounded(RADIUS_SM)
                                    .text_size(TEXT_XS)
                                    .bg(if alerte { t.danger_bg } else { t.warning_bg })
                                    .text_color(if alerte {
                                        t.danger_text
                                    } else {
                                        t.warning_text
                                    })
                                    .child(txt),
                            ),
                    )
                })
                .when(ferme && !detail.is_empty(), |d| d.tooltip(tip(detail)))
        };
        let pluriel = |n: usize, un: &str, plusieurs: &str| {
            format!("{n} {}", if n > 1 { plusieurs } else { un })
        };
        let (retard, relancer, emettre) = (
            ni(Liste::EnRetard),
            nq(Liste::ARelancer),
            ni(Liste::AEmettre),
        );
        let detail_client = [
            (
                retard,
                pluriel(retard, "facture en retard", "factures en retard"),
            ),
            (
                relancer,
                pluriel(relancer, "devis à relancer", "devis à relancer"),
            ),
            (
                emettre,
                pluriel(emettre, "facture à émettre", "factures à émettre"),
            ),
        ]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(_, t)| t)
        .collect::<Vec<_>>()
        .join(" · ");
        let pastille_client = if retard > 0 {
            Some((format!("{retard} en retard"), true))
        } else if relancer > 0 {
            Some((format!("{relancer} à relancer"), false))
        } else if emettre > 0 {
            Some((format!("{emettre} à émettre"), false))
        } else {
            None
        };
        let (a_payer, a_valider) = (
            np(&|p| p.status == PurchaseStatus::Approved),
            np(&|p| {
                matches!(
                    p.status,
                    PurchaseStatus::Received | PurchaseStatus::Disputed
                )
            }),
        );
        let detail_fourn = [
            (
                recues,
                pluriel(
                    recues,
                    "facture reçue à vérifier",
                    "factures reçues à vérifier",
                ),
            ),
            (
                a_payer,
                pluriel(a_payer, "facture à payer", "factures à payer"),
            ),
            (
                a_valider,
                pluriel(a_valider, "achat à valider", "achats à valider"),
            ),
        ]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(_, t)| t)
        .collect::<Vec<_>>()
        .join(" · ");
        let pastille_fourn = if a_payer > 0 {
            Some((format!("{a_payer} à payer"), false))
        } else if recues > 0 {
            Some((format!("{recues} à vérifier"), false))
        } else if a_valider > 0 {
            Some((format!("{a_valider} à valider"), false))
        } else {
            None
        };
        if cote_client {
            liste = liste
                .child(attente(
                    fold_head(
                        "bill-g-client",
                        "bill-client+",
                        "Côté client",
                        ferme("bill-client+"),
                        t,
                        cx,
                    )
                    .test_support()
                    .into_any_element(),
                    "bill-g-client-z",
                    ferme("bill-client+"),
                    pastille_client,
                    detail_client,
                ))
                .children(fold_section(
                    s,
                    "bill-client+",
                    ferme("bill-client+"),
                    client,
                ));
        }
        if cote_fourn {
            liste = liste
                .child(attente(
                    fold_head(
                        "bill-g-fourn",
                        "bill-fourn+",
                        "Côté fournisseurs",
                        ferme("bill-fourn+"),
                        t,
                        cx,
                    )
                    .test_support()
                    .into_any_element(),
                    "bill-g-fourn-z",
                    ferme("bill-fourn+"),
                    pastille_fourn,
                    detail_fourn,
                ))
                .children(fold_section(s, "bill-fourn+", ferme("bill-fourn+"), fourn));
        }
    }
    div()
        .id("billing-sidebar")
        .w(crate::ui::panel_width(s, "billing-side", SIDEBAR_W))
        .flex_none()
        .h_full()
        .map(|d| crate::ui::side_bg(d, "billing", s, t))
        .border_r_1()
        .border_color(t.line)
        .p(px(8.))
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(liste)
        .when(open && super::bill_anciens::montre(s), |d| {
            d.child(div().h(px(1.)).my(px(4.)).bg(t.line)).child(item(
                "bill-anciens",
                "folder",
                "Anciens dossiers",
                None,
                v == View::Anciens,
                View::Anciens,
                Liste::Tout,
                None,
                cx,
            ))
        })
        .when(open && b::peut(s, Droit::VoirCatalogue), |d| {
            d.child(div().h(px(1.)).my(px(4.)).bg(t.line)).child(item(
                "bill-rates",
                "tag",
                "Catalogue et marges",
                None,
                v == View::Rates,
                View::Rates,
                Liste::Tout,
                None,
                cx,
            ))
        })
        .when(open && droit, |d| {
            d.child(
                side_item(
                    "bill-settings",
                    t,
                    Some("gear"),
                    tr("Billing settings").to_owned(),
                    None,
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.tab = Tab::Settings;
                        s.settings_page = "Billing";
                    }
                    cx.notify();
                }))
                .test_support(),
            )
        })
}

/// A member of the organization outside the Billing space: what to do (an admin can make it).
fn no_access(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let can_make = b::is_admin(s) && b::known_space(s).is_none();
    div().flex_1().flex().items_center().justify_center().child(
        card(t)
            .w(px(420.))
            .items_center()
            .gap(px(12.))
            .child(icon("lock", 24., t.text_muted))
            .child(div().font_weight(W_MEDIUM).child(tr("Billing")))
            .child(
                div()
                    .id("bill-noaccess")
                    .text_color(t.text_muted)
                    .text_size(TEXT_SM)
                    .child(if can_make {
                        tr("No Billing space yet").to_owned()
                    } else {
                        tr("Ask an admin to add you to the Billing space").to_owned()
                    })
                    .test_support(),
            )
            .when(can_make, |d| {
                d.child(
                    button("bill-make-space", t, BtnKind::Primary, false)
                        .child(icon("plus", 14., t.primary_ink))
                        .child(tr("Create the Billing space"))
                        .tooltip(tip(tr(
                            "End-to-end encrypted; add its members in Settings › Spaces",
                        )))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.billing_create_space(cx);
                            cx.notify();
                        }))
                        .test_support(),
                )
            }),
    )
}

// ------------------------------------------------------------------ the toolbar

/// The toolbar of a view: its title or search at the left, its controls at the right.
pub fn toolbar(
    t: &Tokens,
    left: impl IntoElement,
    right: impl IntoElement,
    cx: &mut Context<SocleApp>,
) -> Div {
    div()
        .h(px(48.))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(12.))
        .border_b_1()
        .border_color(t.line)
        .child(super::main::sidebar_toggle(
            "billing-sidebar-toggle",
            "billing",
            t,
            cx,
        ))
        .child(left)
        .child(div().flex_1())
        .child(right)
}

/// Reelin (D-41) : le bouton qui crée, à gauche de la recherche d'une liste (plus dans la barre
/// du haut).
pub fn bouton_creer(
    id: &'static str,
    label: &str,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> impl IntoElement {
    button(id, t, BtnKind::Primary, false)
        .child(icon("plus", 14., t.primary_ink))
        .child(label.to_owned())
        .on_click(cx.listener(move |this, _, window, cx| this.bill_primary(id, window, cx)))
        .test_support()
}

pub fn title(t: &Tokens, text: &str) -> Div {
    div()
        .text_size(TEXT_LG)
        .font_weight(W_STRONG)
        .text_color(t.text)
        .child(crate::i18n::tr_owned(text))
}

/// The period chosen (70a, 70j).
pub fn period_seg(s: &Session, t: &Tokens, all: &[Period], cx: &mut Context<SocleApp>) -> Div {
    let cur = s.billing.ui.period;
    let sel = all.iter().position(|p| *p == cur).unwrap_or(0);
    div().flex().child(crate::ui::slide_seg(
        "bill-period",
        t,
        sel,
        all.iter()
            .map(|p| {
                let p = *p;
                crate::ui::seg_option(
                    SharedString::from(format!("bill-period-{:?}", p)),
                    t,
                    p == cur,
                )
                .px(px(10.))
                .child(crate::i18n::tr_owned(p.label()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.billing.ui.period = p;
                    }
                    cx.notify();
                }))
                .test_support()
                .into_any_element()
            })
            .collect(),
    ))
}

/// The search box of a list (`s.<list>`).
pub fn search(
    s: &Session,
    key: &'static str,
    ph: &'static str,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> AnyElement {
    let k = format!("s.{key}");
    match s.billing.ui.boxes.get(&k, "", ph) {
        Some(st) => div()
            .w(px(260.))
            .min_w(px(110.))
            .flex_shrink_1()
            .child(search_box(&st, key, t, cx))
            .into_any_element(),
        None => div().w(px(260.)).h(CONTROL_MD).into_any_element(),
    }
}

/// The text of a search box, folded.
pub fn query(s: &Session, key: &str, cx: &gpui_kit::App) -> String {
    cleis_core::text::fold(s.billing.ui.text(&format!("s.{key}"), cx).trim())
}

// ------------------------------------------------------------------ Overview (70j)

// ------------------------------------------------------------------ clients, freelancers

fn people(s: &Session, clients: bool, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let cur = b::settings(s).currency;
    let ids = if clients {
        b::clients(s)
    } else {
        b::freelancers(s)
    };
    let q = query(s, if clients { "clients" } else { "freelancers" }, cx);
    let projects = b::projects(s);
    let cols = if clients {
        vec![FILL, col(160.), num(90.), num(120.), num(110.)]
    } else {
        vec![FILL, col(160.), num(120.), num(140.), num(120.)]
    };
    let names: &[&str] = if clients {
        &["Name", "City", "Projects", "Invoiced", "To collect"]
    } else {
        &["Name", "City", "Rate", "Purchases", "Activity"]
    };
    let mut list = div().flex().flex_col().child(head_row(t, &cols, names));
    let all_inv = b::invoices(s);
    let avoirs = b::avoirs(s);
    let all_pu = b::purchases(s);
    let r = b::rates(s);
    let mut n = 0;
    for id in ids {
        let Some(c) = s.contacts.iter().find(|c| c.id == id) else {
            continue;
        };
        let name = c.display_name();
        if !q.is_empty() && !cleis_core::text::fold(&name).contains(&q) {
            continue;
        }
        n += 1;
        let city = c
            .addresses
            .first()
            .map(|a| a.value.city.clone())
            .unwrap_or_default();
        let mut row = row_of(format!("bill-person-{id}"), t, false)
            .child(cell(
                cols[0],
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(contact_avatar(t, c, 20.))
                    .child(div().font_weight(W_MEDIUM).child(name)),
            ))
            .child(cell(
                cols[1],
                div().text_color(t.text_muted).child(if city.is_empty() {
                    "—".into()
                } else {
                    city
                }),
            ));
        if clients {
            let np = projects.iter().filter(|p| p.client == Some(id)).count();
            let inv: i64 = all_inv
                .iter()
                .filter(|i| avoirs.compte(i) && i.client.contact == Some(id.r()))
                .map(|i| i.totaux_eur().excl)
                .sum();
            let due: i64 = all_inv
                .iter()
                .filter(|i| i.client.contact == Some(id.r()))
                .map(|i| i.eur(avoirs.reste(i)))
                .sum();
            row = row
                .child(cell(cols[2], np.to_string()))
                .child(cell(cols[3], b::whole(inv, &cur)))
                .child(cell(
                    cols[4],
                    if due > 0 {
                        b::whole(due, &cur)
                    } else {
                        "—".into()
                    },
                ));
        } else {
            let bl = c.billing.clone().unwrap_or_default();
            let rate = bl
                .rate_day
                .map(|d| crate::trf!("{} / day", b::exact(d, &cur)))
                .or(bl
                    .rate_hour
                    .map(|h| crate::trf!("{} / h", b::whole(h, &cur))))
                .unwrap_or_else(|| "—".into());
            let spent: i64 = all_pu
                .iter()
                .filter(|p| p.supplier == Some(id.r()) && p.counts())
                .map(|p| p.excl)
                .sum();
            // Les activités de ses achats.
            let mut acts: Vec<String> = all_pu
                .iter()
                .filter(|p| p.supplier == Some(id.r()))
                .filter_map(|p| r.activity(p.activity.as_deref()?).map(|a| a.name.clone()))
                .collect();
            acts.sort();
            acts.dedup();
            row = row
                .child(cell(cols[2], rate))
                .child(cell(
                    cols[3],
                    if spent > 0 {
                        b::whole(spent, &cur)
                    } else {
                        "—".into()
                    },
                ))
                .child(cell(
                    cols[4],
                    div().text_color(t.text_muted).child(acts.join(", ")),
                ));
        }
        list = list.child(
            row.on_click(cx.listener(move |this, _, window, cx| this.show_contact(id, window, cx)))
                .tooltip(tip(tr("Open in Contacts")))
                .test_support(),
        );
    }
    if n == 0 {
        list = list.child(div().p(px(16.)).text_color(t.text_faint).child(if clients {
            tr("The projects' clients, and the companies with a SIREN in Contacts")
        } else {
            tr("The contacts with a purchase rate (Contacts › Billing)")
        }));
    }
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(toolbar(
            t,
            search(
                s,
                if clients { "clients" } else { "freelancers" },
                "Search",
                t,
                cx,
            ),
            div(),
            cx,
        ))
        .child(crate::scroll::area(
            "bill-people",
            &s.scrolls,
            div()
                .id("bill-people")
                .flex_1()
                .overflow_y_scroll()
                .p(px(12.))
                .child(list),
            t,
            cx,
        ))
}

// ------------------------------------------------------------------ dialogs

pub fn dialog(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Option<AnyElement> {
    let d = s.billing.ui.dialog?;
    let (title, body, ok, ok_id, danger): (String, Div, &str, &'static str, bool) = match d {
        Dialog::Payment(id) => {
            let inv = b::invoice(s, id)?;
            let cur = super::bill_devis::devise_de(s, id);
            let left = (inv.totals().incl - inv.paid()).max(0);
            (
                crate::trf!("Payment of {}", inv.number),
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(field(
                        t,
                        "Amount",
                        field_box(
                            s,
                            "dlg.amount",
                            &crate::format::money_cents(left, &cur),
                            "0",
                            t,
                            false,
                        ),
                    ))
                    .child(field(
                        t,
                        "Date",
                        date_box(s, "dlg.date", super::commun::today(), t, cx),
                    ))
                    .child(field(
                        t,
                        "Note",
                        field_box(s, "dlg.note", "", "Transfer", t, false),
                    )),
                "Record",
                "bill-dlg-ok",
                false,
            )
        }
        Dialog::Send(id) => {
            let (to, subject) = super::bill_docs::send_defaults(s, id)?;
            let from = crate::mailbox::of_shown(s)
                .map(|m| m.shared_or_account().to_owned())
                .unwrap_or_default();
            (
                tr("Send by e-mail").to_owned(),
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(field(
                        t,
                        "From",
                        div()
                            .id("bill-send-from")
                            .text_color(if from.is_empty() {
                                t.warning_text
                            } else {
                                t.text_muted
                            })
                            .child(if from.is_empty() {
                                tr("Sign in with a work account in Settings › Server").to_owned()
                            } else {
                                from.to_string()
                            })
                            .test_support(),
                    ))
                    .child(field(
                        t,
                        "To",
                        field_box(s, "dlg.to", &to, "client@example-client.com", t, false),
                    ))
                    .child(field(
                        t,
                        "Subject",
                        field_box(s, "dlg.subject", &subject, "", t, false),
                    ))
                    .child(field(
                        t,
                        "Message",
                        field_box(s, "dlg.body", tr("Please find it attached."), "", t, false),
                    ))
                    .when(!s.billing.ui.signature.is_empty(), |d| {
                        d.child(
                            div()
                                .id("bill-send-signature")
                                .text_size(TEXT_SM)
                                .text_color(t.text_faint)
                                .child(s.billing.ui.signature.clone())
                                .tooltip(tip("Votre signature, réglée dans Mon profil")),
                        )
                    }),
                "Send",
                "bill-dlg-ok",
                false,
            )
        }
        Dialog::State(id, st) => {
            let inv = b::invoice(s, id)?;
            (
                format!("{} · {}", inv.number, tr(st.label())),
                div().child(field(
                    t,
                    "Note",
                    field_box(s, "dlg.note", "", "Reason", t, false),
                )),
                st.label(),
                "bill-dlg-ok",
                st == InvoiceState::Rejected,
            )
        }
        Dialog::Delete(id) => {
            let what = b::quote(s, id)
                .map(|q| crate::trf!("Quote {}", q.number))
                .or_else(|| b::invoice(s, id).map(|i| crate::trf!("Invoice {}", i.number)))
                .or_else(|| {
                    b::purchase(s, id).map(|p| format!("{} {}", p.supplier_name, p.number))
                })?;
            (
                crate::trf!("Delete {}?", what),
                div()
                    .text_color(t.text_muted)
                    .child(tr("Ctrl+Z brings it back")),
                "Delete",
                "bill-dlg-ok",
                true,
            )
        }
        Dialog::StatutElectronique(id, statut) => (
            format!("{} · {}", b::invoice(s, id)?.number, statut.libelle()),
            div().child(field(
                t,
                "Motif",
                field_box(s, "dlg.motif", "", "Ce que dit le client", t, false),
            )),
            "Noter",
            "bill-dlg-ok",
            statut.echec(),
        ),
        Dialog::RefusRecue(id) => (
            format!("Refuser {}", b::recue(s, id)?.lue.numero),
            div().child(field(
                t,
                "Motif",
                field_box(s, "dlg.motif", "", "Transmis au fournisseur", t, false),
            )),
            "Refuser",
            "bill-dlg-ok",
            true,
        ),
        Dialog::Entete(id) => (
            "En-tête du devis".to_owned(),
            super::bill_devis::corps_entete(s, id, t, cx)?,
            "Enregistrer",
            "bill-dlg-ok",
            false,
        ),
        Dialog::Relance(id, n) => (
            format!("Relancer {}", b::invoice(s, id)?.number),
            super::bill_relance::corps(s, id, n, t, cx)?,
            "Ouvrir l'e-mail",
            "bill-dlg-ok",
            false,
        ),
        Dialog::Fusion(page, garde) => (
            format!("Fusionner « {} »", b::project_name(s, Some(page))),
            super::bill_fusion::corps(s, page, garde, t, cx),
            match super::bill_fusion::empechement(s, page) {
                Some(_) => "Compris",
                None => "Fusionner",
            },
            "bill-dlg-ok",
            false,
        ),
        Dialog::AutreProjet(id, choisi) => (
            "Projet d'un autre client".to_owned(),
            super::bill_rangement::corps_autre(s, id, choisi, t, cx)?,
            "Ranger le devis ici",
            "bill-dlg-ok",
            false,
        ),
        Dialog::AutreSociete(id, choisie) => (
            "Facturer à une autre société".to_owned(),
            super::bill_rangement::corps_societe(s, id, choisie, t, cx)?,
            "Facturer à cette société",
            "bill-dlg-ok",
            false,
        ),
        Dialog::Pourcentage(id) => (
            format!("Facturer un pourcentage de {}", b::quote(s, id)?.number),
            super::bill_facturer::corps_pourcentage(s, id, t, cx)?,
            "Préparer la facture",
            "bill-dlg-ok",
            false,
        ),
        Dialog::ParLignes(id) => (
            format!("Facturer des lignes de {}", b::quote(s, id)?.number),
            super::bill_facturer::corps_lignes(s, id, t, cx)?,
            "Préparer la facture",
            "bill-dlg-ok",
            false,
        ),
        Dialog::ClientDevis(id, c) => (
            "Changer le client du devis ?".to_owned(),
            super::bill_rangement::corps_client(s, id, c, t)?,
            "Changer et détacher",
            "bill-dlg-ok",
            false,
        ),
        Dialog::Journal(page) => (
            "Ce qui a changé".to_owned(),
            div().child(
                div()
                    .id("bill-journal")
                    .max_h(px(460.))
                    .overflow_y_scroll()
                    .child(super::bill_journal::lignes(s, Some(page), 100, t)),
            ),
            "Fermer",
            "bill-dlg-ok",
            false,
        ),
        Dialog::Descriptif(id, i) => (
            "Descriptif".to_owned(),
            super::bill_devis::corps_descriptif(s, id, i, t)?,
            "Save",
            "bill-dlg-ok",
            false,
        ),
        Dialog::DescriptifActivite(en) => (
            if en {
                "Descriptif en anglais".to_owned()
            } else {
                "Descriptif".to_owned()
            },
            super::bill_catalogue::corps_descriptif(s, t)?,
            "Save",
            "bill-dlg-ok",
            false,
        ),
        Dialog::Deplacement(id) => (
            "Déplacement".to_owned(),
            super::bill_devis::corps_deplacement(s, t, cx),
            if b::quote(s, id)?.deplacement.is_some() {
                "Mettre à jour"
            } else {
                "Ajouter au devis"
            },
            "bill-dlg-ok",
            false,
        ),
        Dialog::Cachet => (
            "Cachet d'un intermittent".to_owned(),
            super::bill_cachet::corps(s, t, cx),
            "Save",
            "bill-dlg-ok",
            false,
        ),
        Dialog::Frais => (
            "Note de frais".to_owned(),
            super::bill_frais::corps(s, t, cx),
            "Save",
            "bill-dlg-ok",
            false,
        ),
        Dialog::Bank => {
            let st = b::settings(s);
            (
                tr("Bank details").to_owned(),
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(field(
                        t,
                        "IBAN",
                        field_box(s, "dlg.iban", &st.iban, "FR76 …", t, false),
                    ))
                    .child(field(
                        t,
                        "BIC",
                        field_box(s, "dlg.bic", &st.bic, "", t, false),
                    )),
                "Save",
                "bill-dlg-ok",
                false,
            )
        }
    };
    Some(
        div()
            .absolute()
            .inset_0()
            .child(
                scrim(t)
                    .id("bill-dlg-scrim")
                    .occlude()
                    .on_click(cx.listener(|this, _, _, cx| this.bill_dialog(None, cx))),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(dialog_in(
                        "bill-dlg",
                        dialog_box(t)
                            .occlude()
                            .w(px(match d {
                                Dialog::Frais | Dialog::Cachet | Dialog::ParLignes(_) => 740.,
                                Dialog::Entete(_)
                                | Dialog::Descriptif(..)
                                | Dialog::DescriptifActivite(_)
                                | Dialog::Relance(..)
                                | Dialog::Journal(_)
                                | Dialog::AutreProjet(..)
                                | Dialog::AutreSociete(..)
                                | Dialog::Fusion(..) => 560.,
                                _ => 440.,
                            }))
                            .child(div().font_weight(W_STRONG).mb(px(12.)).child(title))
                            .child(body)
                            .child(
                                div()
                                    .mt(px(16.))
                                    .flex()
                                    .justify_end()
                                    .gap(px(8.))
                                    .when(!matches!(d, Dialog::Journal(_)), |x| {
                                        x.child(
                                            button("bill-dlg-cancel", t, BtnKind::Ghost, false)
                                                .child(tr("Cancel"))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.bill_dialog(None, cx)
                                                }))
                                                .test_support(),
                                        )
                                    })
                                    .child(
                                        button(
                                            ok_id,
                                            t,
                                            if danger {
                                                BtnKind::Danger
                                            } else {
                                                BtnKind::Primary
                                            },
                                            false,
                                        )
                                        .child(crate::i18n::tr_owned(ok))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.bill_dialog_ok(d, window, cx)
                                        }))
                                        .test_support(),
                                    ),
                            ),
                    )),
            )
            .into_any_element(),
    )
}

impl SocleApp {
    fn bill_dialog_ok(&mut self, d: Dialog, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let text = |k: &str, s: &Session, cx: &Context<Self>| s.billing.ui.text(k, cx);
        let r: Result<(), String> = match d {
            Dialog::Payment(id) => {
                let amount = b::parse_cents(&text("dlg.amount", s, cx));
                let day = lire_jour(&text("dlg.date", s, cx));
                let note = text("dlg.note", s, cx);
                match (amount, day) {
                    (Some(a), Some(day)) if a > 0 => {
                        super::bill_docs::record_payment(s, id, a, day, note)
                    }
                    (_, None) => Err(tr("Not a date").to_owned()),
                    _ => Err(tr("Not an amount").to_owned()),
                }
            }
            Dialog::Send(id) => {
                let to = text("dlg.to", s, cx);
                let subject = text("dlg.subject", s, cx);
                let body = text("dlg.body", s, cx);
                s.billing.ui.dialog = None;
                self.bill_send(id, to, subject, body, cx);
                for k in ["dlg.to", "dlg.subject", "dlg.body"] {
                    if let Some(s) = self.session() {
                        s.billing.ui.boxes.map.remove(k);
                    }
                }
                return;
            }
            Dialog::State(id, st) => {
                let note = text("dlg.note", s, cx);
                super::bill_docs::set_state(s, id, st, note)
            }
            Dialog::StatutElectronique(..) | Dialog::RefusRecue(_) => {
                let motif = text("dlg.motif", s, cx);
                s.billing.ui.dialog = None;
                s.billing.ui.boxes.map.remove("dlg.motif");
                match d {
                    Dialog::StatutElectronique(id, statut) => {
                        self.bill_noter_statut(id, statut, motif, cx)
                    }
                    Dialog::RefusRecue(id) => self.bill_refuser_recue(id, motif, cx),
                    _ => {}
                }
                return;
            }
            Dialog::Fusion(d, g) => return self.bill_fusionner(d, g, cx),
            Dialog::Journal(_) => return self.bill_dialog(None, cx),
            Dialog::AutreSociete(_, None) => Err("Choisissez une société".to_owned()),
            Dialog::AutreSociete(id, Some(c)) => super::bill_rangement::facturer_a(s, id, c),
            Dialog::AutreProjet(_, None) => Err("Choisissez un projet".to_owned()),
            Dialog::AutreProjet(id, page) => super::bill_rangement::ranger(s, id, page),
            Dialog::ClientDevis(id, c) => super::bill_rangement::changer_client(s, id, Some(c)),
            Dialog::Pourcentage(id) => super::bill_facturer::pourcentage(s, id, cx),
            Dialog::ParLignes(id) => super::bill_facturer::par_lignes(s, id, cx),
            Dialog::Entete(id) => return self.bill_entete_ok(id, cx),
            Dialog::Relance(id, n) => return self.bill_relancer(id, n, true, cx),
            Dialog::Descriptif(id, i) => return self.bill_descriptif_ok(id, i, cx),
            Dialog::DescriptifActivite(en) => return self.cat_descriptif_ok(en, cx),
            Dialog::Deplacement(id) => return self.bill_deplacement_ok(id, cx),
            Dialog::Frais => return self.bill_frais_ok(cx),
            Dialog::Cachet => return self.bill_cachet_ok(cx),
            Dialog::Delete(id) => super::bill_docs::delete_doc(s, id),
            Dialog::Bank => {
                let iban = text("dlg.iban", s, cx).trim().to_uppercase();
                let bic = text("dlg.bic", s, cx).trim().to_uppercase();
                let mut st = b::settings(s);
                st.iban = iban;
                st.bic = bic;
                b::save(s, st, tr("Bank details"))
            }
        };
        let s = self.session().expect("session");
        match r {
            Ok(()) => {
                s.billing.ui.dialog = None;
                // A dialog's boxes start empty the next time.
                s.billing.ui.boxes.map.retain(|k, _| !k.starts_with("dlg."));
            }
            Err(e) => self.toast(e, cx),
        }
        let _ = window;
        self.billing_saved(cx);
    }
}

// ------------------------------------------------------------------ the menu of a right click

/// What a right click in Billing is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BillTarget {
    Project(PageId),
    Quote(DocId),
    Invoice(DocId),
    Purchase(DocId),
    Line(DocId, usize),
    /// Reelin : un dossier du catalogue (rang dans `Catalogue.dossiers`).
    CatDossier(usize),
}

pub fn ctx_menu(
    s: &Session,
    target: BillTarget,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> Option<Div> {
    use super::ctx::{Rows, act, item};
    let mut r = Rows::new(t);
    match target {
        BillTarget::Project(pg) => {
            r.row(act(
                item("cx-bp-open", t, "briefcase", tr("Open"), None, false),
                cx,
                move |this, _, cx| this.bill_go(View::Project(pg), cx),
            ));
            r.sep();
            r.row(act(
                item("cx-bp-quote", t, "file", tr("New quote"), None, false),
                cx,
                move |this, _, cx| this.bill_new_quote(Some(pg), cx),
            ));
            r.row(act(
                item(
                    "cx-bp-invoice",
                    t,
                    "receipt",
                    tr("New invoice"),
                    None,
                    false,
                ),
                cx,
                move |this, _, cx| {
                    this.bill_go(View::Project(pg), cx);
                    this.bill_menu(Menu::Pick(Field::NewInvoice(pg)), cx);
                },
            ));
        }
        BillTarget::Quote(id) => {
            let q = b::quote(s, id)?;
            r.row(act(
                item("cx-bq-open", t, "file", tr("Open"), None, false),
                cx,
                move |this, _, cx| this.bill_go(View::Quote(id), cx),
            ));
            r.row(act(
                item("cx-bq-pdf", t, "download", tr("PDF"), None, false),
                cx,
                move |this, _, cx| this.bill_pdf(id, cx),
            ));
            r.row(act(
                item("cx-bq-dup", t, "copy", tr("Duplicate"), None, false),
                cx,
                move |this, _, cx| this.bill_duplicate_quote(id, cx),
            ));
            if q.status == QuoteStatus::Signed {
                r.row(act(
                    item(
                        "cx-bq-invoice",
                        t,
                        "receipt",
                        tr("Convert to invoice"),
                        None,
                        false,
                    ),
                    cx,
                    move |this, _, cx| this.bill_convert(id, cx),
                ));
            }
            r.sep();
            r.row(act(
                item("cx-bq-delete", t, "trash", tr("Delete"), None, true),
                cx,
                move |this, _, cx| this.bill_dialog(Some(Dialog::Delete(id)), cx),
            ));
        }
        BillTarget::Invoice(id) => {
            let inv = b::invoice(s, id)?;
            r.row(act(
                item("cx-bi-open", t, "receipt", tr("Open"), None, false),
                cx,
                move |this, _, cx| {
                    if let Some(s) = this.session() {
                        s.billing.ui.invoice = Some(id);
                    }
                    this.bill_go(View::Invoices, cx)
                },
            ));
            r.row(act(
                item("cx-bi-pdf", t, "download", tr("Factur-X"), None, false),
                cx,
                move |this, _, cx| this.bill_pdf(id, cx),
            ));
            if inv.issued() && !inv.is_credit() && b::peut(s, Droit::Paiements) {
                r.row(act(
                    item("cx-bi-pay", t, "euro", tr("Record a payment"), None, false),
                    cx,
                    move |this, _, cx| this.bill_dialog(Some(Dialog::Payment(id)), cx),
                ));
            }
            if inv.issued() && !inv.is_credit() && b::peut(s, Droit::Facturer) {
                r.row(act(
                    item("cx-bi-credit", t, "undo", tr("Credit note"), None, false),
                    cx,
                    move |this, _, cx| this.bill_credit(id, cx),
                ));
            }
            if !inv.issued() {
                r.sep();
                r.row(act(
                    item("cx-bi-delete", t, "trash", tr("Delete"), None, true),
                    cx,
                    move |this, _, cx| this.bill_dialog(Some(Dialog::Delete(id)), cx),
                ));
            }
        }
        BillTarget::Purchase(id) => {
            let p = b::purchase(s, id)?;
            if p.status != PurchaseStatus::Approved && p.status != PurchaseStatus::Paid {
                r.row(act(
                    item("cx-bu-approve", t, "check", tr("Approve"), None, false),
                    cx,
                    move |this, _, cx| this.bill_purchase_status(id, PurchaseStatus::Approved, cx),
                ));
            }
            if p.status != PurchaseStatus::Paid {
                r.row(act(
                    item("cx-bu-paid", t, "euro", tr("Mark paid"), None, false),
                    cx,
                    move |this, _, cx| this.bill_purchase_status(id, PurchaseStatus::Paid, cx),
                ));
            }
            if p.status != PurchaseStatus::Disputed {
                r.row(act(
                    item("cx-bu-dispute", t, "x", tr("Dispute"), None, false),
                    cx,
                    move |this, _, cx| this.bill_purchase_status(id, PurchaseStatus::Disputed, cx),
                ));
            }
            r.sep();
            r.row(act(
                item("cx-bu-delete", t, "trash", tr("Delete"), None, true),
                cx,
                move |this, _, cx| this.bill_dialog(Some(Dialog::Delete(id)), cx),
            ));
        }
        BillTarget::Line(id, i) => {
            r.row(act(
                item("cx-bl-up", t, "arrowU", tr("Move up"), None, false),
                cx,
                move |this, _, cx| this.bill_line_move(id, i, -1, cx),
            ));
            r.row(act(
                item("cx-bl-down", t, "arrowD", tr("Move down"), None, false),
                cx,
                move |this, _, cx| this.bill_line_move(id, i, 1, cx),
            ));
            r.row(act(
                item("cx-bl-dup", t, "copy", tr("Duplicate"), None, false),
                cx,
                move |this, _, cx| this.bill_line_dup(id, i, cx),
            ));
            // Reelin (maquette « DevisEditeur2 ») : descriptif, offerte ; pour une section, son
            // panneau.
            let ligne = b::quote(s, id)
                .and_then(|q| q.lines.get(i).cloned())
                .or_else(|| b::invoice(s, id).and_then(|f| f.lines.get(i).cloned()));
            if let Some(l) = ligne {
                r.sep();
                if l.kind != LineKind::Note {
                    r.row(act(
                        item("cx-bl-zone", t, "text", "Descriptif…", None, false),
                        cx,
                        move |this, _, cx| this.bill_dialog(Some(Dialog::Descriptif(id, i)), cx),
                    ));
                }
                match l.kind {
                    LineKind::Section => {
                        let lid = l.id.clone();
                        r.row(act(
                            item(
                                "cx-bl-sec",
                                t,
                                "heading",
                                tr("Section settings…"),
                                None,
                                false,
                            ),
                            cx,
                            move |this, _, cx| this.bill_section_choisir(id, Some(lid.clone()), cx),
                        ));
                    }
                    LineKind::Note => {}
                    _ => {
                        let txt = if l.offert {
                            "Not free any more"
                        } else {
                            "Offer the line"
                        };
                        r.row(act(
                            item("cx-bl-offert", t, "gift", tr(txt), None, false),
                            cx,
                            move |this, _, cx| {
                                this.bill_line_set(id, i, |l| l.offert = !l.offert, cx)
                            },
                        ));
                        r.row(act(
                            item(
                                "cx-bl-provision",
                                t,
                                "euro",
                                if l.provision {
                                    "N'est plus une provision"
                                } else {
                                    "Noter comme provision"
                                },
                                None,
                                false,
                            ),
                            cx,
                            move |this, _, cx| {
                                this.bill_line_set(id, i, |l| l.provision = !l.provision, cx)
                            },
                        ));
                    }
                }
            }
            r.sep();
            r.row(act(
                item("cx-bl-delete", t, "trash", tr("Delete"), None, true),
                cx,
                move |this, _, cx| this.bill_line_delete(id, i, cx),
            ));
        }
        BillTarget::CatDossier(i) => {
            super::bill_catalogue::menu_dossier(s, i, &mut r, t, cx)?;
        }
    }
    Some(r.menu)
}

/// The right click on a Billing row.
pub fn on_right(
    target: BillTarget,
    cx: &mut Context<SocleApp>,
) -> impl Fn(&gpui_kit::MouseDownEvent, &mut Window, &mut gpui_kit::App) + 'static {
    super::ctx::on_right(super::ctx::CtxTarget::Bill(target), cx)
}

impl SocleApp {}

/// A label and its control, in a dialog.
fn field(t: &Tokens, label: &str, control: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .child(
            div()
                .w(px(90.))
                .flex_none()
                .text_color(t.text_muted)
                .child(crate::i18n::tr_owned(label)),
        )
        .child(div().flex_1().min_w_0().child(control))
}
