//! Billing tab (lot 70, D-245): its sidebar, Overview (70j), the clients and freelancers, the
//! boxes typed in (made at the next render), the menus and dialogs. Projects (70a, 70b) are in
//! `bill_projects.rs`, quotes, invoices and purchases (70c-70e) in `bill_docs.rs`, Rates & costs
//! (70i), Settings › Billing (70h) and a contact's Billing tab (70g) in `bill_rates.rs`.

use crate::app::{CleisApp, Session, Tab};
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
    AnyElement, Context, Div, Entity, Hsla, SharedString, Stateful, Subscription, Window, deferred,
    div, px,
};
use reelin_core::facturation::*;
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Overview,
    Projects(Pick),
    Project(PageId),
    Quotes,
    Quote(DocId),
    Invoices,
    Purchases,
    Clients,
    Freelancers,
    Rates,
    /// Reelin : le coût des personnes, sous-page du catalogue (navigation B, D-44).
    Costs,
    /// Reelin : les commandes fournisseurs passées, pas encore facturées, tous dossiers.
    Orders,
    /// Reelin (D-75) : importer et exporter le catalogue, sous-page du catalogue.
    CatEchange,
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
            _ => true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Period {
    Month,
    Quarter,
    HalfYear,
    #[default]
    Year,
}

impl Period {
    pub fn label(self) -> &'static str {
        match self {
            Period::Month => "Month",
            Period::Quarter => "Quadrimestre",
            Period::HalfYear => "Half-year",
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
            Period::HalfYear => 6,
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
    InvoiceState(DocId),
    ActUnit(usize),
    CostKind(usize),
    CostPerson(usize),
    /// Reelin : le statut d'une personne (coût des personnes, D-50).
    CoutStatut(usize),
    ProjectLead(PageId),
    NewInvoice(PageId),
    InvoiceClient(DocId),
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
    /// Reelin : ce que la facturation demande à Reelin (« nouveau-dossier » : sa fenêtre de
    /// création), lu et vidé au dessin suivant.
    pub reelin_demande: Option<&'static str>,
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
    /// Reelin : la personne ouverte dans Coût des personnes.
    pub cout_sel: Option<String>,
    /// Reelin : la fiche de l'activité montrée en anglais.
    pub cat_en: bool,
    /// Reelin : la personne choisie pour simuler la marge d'une activité.
    pub cat_cout_qui: Option<String>,
    /// Reelin : les marques (nom, couleur), données par Reelin à chaque dessin.
    pub marques: Vec<(String, Hsla)>,
    /// Reelin : la marque de chaque dossier (identifiant de page), donnée par Reelin.
    pub marque_dossier: std::collections::HashMap<String, (String, Hsla)>,
    /// Reelin : la marque choisie pour un dossier (page, nom ; `None` : sans marque), que
    /// Reelin enregistre sur sa fiche de dossier.
    pub reelin_marque: Option<(PageId, Option<String>)>,
    /// Reelin (maquette « PdfDevis », 19/12/2026) : l'habillage des documents de chaque dossier
    /// (identifiant de page), et celui des documents sans dossier ou sans marque (Alunites).
    /// Aucun habillage par défaut : la mise en page d'avant (Cleis).
    pub habillages: std::collections::HashMap<String, Habillage>,
    pub habillage_defaut: Option<Habillage>,
    pub period: Period,
    pub proj_tab: ProjTab,
    pub bought: Bought,
    pub menu: Option<Menu>,
    pub dialog: Option<Dialog>,
    pub boxes: Boxes,
    /// The invoice and the purchase shown beside their lists.
    pub invoice: Option<DocId>,
    pub purchase: Option<DocId>,
    /// The quote shown as it prints, alone (Aperçu).
    pub preview: bool,
    /// Reelin (maquette « EditeurDevis », 18/12/2026) : le devis et sa page côte à côte ;
    /// sinon, hors Aperçu, Édition seule, le mode d'ouverture (demande du 19/12/2026).
    pub cote_a_cote: bool,
    /// Reelin (maquette « DevisEditeur2 ») : la section dont le panneau est ouvert (document,
    /// identifiant de la ligne), et les lignes dont la case du descriptif est montrée même vide.
    pub section: Option<(DocId, String)>,
    pub descriptifs: std::collections::HashSet<String>,
    /// La page montrée par l'aperçu (0 : la première).
    pub apercu_page: usize,
    /// Projects grouped by client, or by status.
    pub group: Option<&'static str>,
    /// Columns hidden in the projects' table (70a).
    pub hidden_cols: Vec<&'static str>,
    /// Projects' filter: only the late ones, those with an overrun.
    pub only_over: bool,
    pub sending: bool,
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

impl CleisApp {
    /// Makes the boxes the last render asked for, and fills those whose record changed.
    pub fn ensure_billing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        if !matches!(
            s.tab,
            Tab::Billing | Tab::Settings | Tab::Contacts | Tab::Calendar
        ) {
            return;
        }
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
                            this.bill_commit(&k, v, window, cx);
                        }
                        InputEvent::Change
                            // Searches and the line picker follow the typing.
                            if (k.starts_with("s.") || k.starts_with("add.") || a_valider(&k)) => {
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

    /// Shows a Billing view (the menus closed).
    pub fn bill_go(&mut self, v: View, cx: &mut Context<Self>) {
        // The projects are the Library's.
        self.load_library();
        // Émissions de factures restées en attente (D-57, A6).
        self.bill_reprendre_emissions(cx);
        if let Some(s) = self.session() {
            s.tab = Tab::Billing;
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
            ui.view = v;
            ui.menu = None;
        }
        cx.notify();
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
        let parts: Vec<&str> = key.split('.').collect();
        let r = match parts.as_slice() {
            ["s", ..] | ["add", ..] | ["dlg", ..] => return,
            ["set", f] => commit_settings(s, f, &v),
            ["act", i, f] => commit_activity(s, i.parse().unwrap_or(usize::MAX), f, &v),
            ["cost", i, f] => commit_cost(s, i.parse().unwrap_or(usize::MAX), f, &v),
            ["q", id, f] => commit_quote(s, id, None, f, &v),
            ["q", id, "l", l, f] => commit_quote(s, id, l.parse().ok(), f, &v),
            ["i", id, f] => commit_invoice(s, id, None, f, &v),
            ["i", id, "l", l, f] => commit_invoice(s, id, l.parse().ok(), f, &v),
            ["p", id, f] => commit_purchase(s, id, f, &v),
            ["c", id, f] => commit_contact(s, id, f, &v),
            ["bc", id, f] => crate::commandes::commit(s, id, f, &v),
            // Liste et fiche de l'activité : des cases distinctes pour le même champ.
            ["cat" | "catf", id, f] => crate::catalogue::commit(s, id, f, &v),
            ["catd", id, "nom"] => crate::catalogue::commit_dossier(s, id, &v),
            ["catd", id, "side", "nom"] => crate::catalogue::commit_dossier(s, id, &v),
            ["pc", id, f] => crate::couts::commit_personne(s, id, f, &v),
            ["coef", i] => crate::couts::commit_coef(s, i.parse().unwrap_or(usize::MAX), &v),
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
    ["cat.", "catf.", "catd.", "pc.", "coef."]
        .iter()
        .any(|p| k.starts_with(p))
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
        "quote_pattern" => st.quote_pattern = v,
        "invoice_pattern" => st.invoice_pattern = v,
        "credit_pattern" => st.credit_pattern = v,
        "vat_rate" => st.vat_rate = b::parse_pct(&v).ok_or_else(|| tr("Not a rate").to_owned())?,
        "payment_days" => st.payment_days = v.parse().map_err(|_| tr("Not a number").to_owned())?,
        "payment_terms" => st.payment_terms = v,
        "penalties" => st.penalties = v,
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

fn commit_activity(s: &mut Session, i: usize, f: &str, v: &str) -> Result<(), String> {
    let mut r = b::rates(s);
    let Some(a) = r.activities.get_mut(i) else {
        return Ok(());
    };
    let v = v.trim();
    match f {
        "name" if !v.is_empty() => a.name = v.to_owned(),
        "day" => a.day = b::parse_cents(v),
        "hour" => a.hour = b::parse_cents(v),
        "flat" => a.flat = b::parse_cents(v),
        "section" => a.section = v.to_owned(),
        _ => return Ok(()),
    }
    if a.unit == Unit::Flat && f == "day" {
        a.flat = a.day;
    }
    let name = a.name.clone();
    b::save(s, r, &name)
}

fn commit_cost(s: &mut Session, i: usize, f: &str, v: &str) -> Result<(), String> {
    let Some(mut c) = b::costs(s) else {
        return Ok(());
    };
    if b::admin_space(s).is_none() {
        return Ok(());
    }
    let Some(p) = c.people.get_mut(i) else {
        return Ok(());
    };
    match f {
        "name" => p.name = v.trim().to_owned(),
        "day" => {
            p.per_day = b::parse_cents(v);
            if p.per_day.is_some() {
                p.per_hour = None;
            }
        }
        "hour" => {
            p.per_hour = b::parse_cents(v);
            if p.per_hour.is_some() {
                p.per_day = None;
            }
        }
        // "Project management, Editing": the activities by name.
        "activities" => {
            let r = b::rates(s);
            p.activities = v
                .split(',')
                .filter_map(|n| {
                    let n = cleis_core::text::fold(n.trim());
                    r.activities
                        .iter()
                        .find(|a| cleis_core::text::fold(&a.name) == n)
                        .map(|a| a.id.clone())
                })
                .collect();
        }
        _ => return Ok(()),
    }
    let what = p.name.clone();
    b::save(s, c, &what)
}

/// The lines of a document changed by a box.
fn commit_line(l: &mut Line, f: &str, v: &str) -> Result<(), String> {
    let v = v.trim();
    match f {
        "desc" => l.description = v.to_owned(),
        "texte" => l.texte = v.to_owned(),
        "qty" => l.qty = b::parse_qty(v).ok_or_else(|| tr("Not a number").to_owned())?,
        "price" => l.price = b::parse_cents(v).unwrap_or(0),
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
                    .map_err(|_| tr("Not a number").to_owned())?
            }
            "payment" => q.payment = v.trim().to_owned(),
            "po" => q.client.purchase_order = v.trim().to_owned(),
            "objet" => q.objet = v.trim().to_owned(),
            "introduction" => q.introduction = v.trim().to_owned(),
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
    // Issued: never changed (a credit note corrects it), but for its notes.
    if inv.issued() && f != "notes" {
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
        "excl" => p.excl = b::parse_cents(v).unwrap_or(0),
        "vat" => p.vat = b::parse_cents(v).unwrap_or(0),
        "desc" => p.description = v.to_owned(),
        "date" => {
            p.date = cleis_core::entry::iso_days(v)
                .or_else(|| {
                    // 12/01/2027
                    let n: Vec<u32> = v
                        .split(['/', '.', '-'])
                        .filter_map(|x| x.trim().parse().ok())
                        .collect();
                    (n.len() == 3)
                        .then(|| cleis_core::work::days_from_ymd(i64::from(n[2]), n[1], n[0]))
                        .flatten()
                })
                .ok_or_else(|| tr("Not a date").to_owned())?
        }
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
        "payment_terms" => bl.payment_terms = v,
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
        Some(w) => d.w(px(w)).flex_none(),
        None => d.flex_1(),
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
    cx: &mut Context<CleisApp>,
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
pub fn state_chip(t: &Tokens, inv: &Invoice, today: i64) -> Div {
    if let Some(d) = inv.late(today) {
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
    cx: &mut Context<CleisApp>,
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
    cx: &mut Context<CleisApp>,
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
    cx: &mut Context<CleisApp>,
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
            let mut v = projects();
            v[0].1 = tr("No project").to_owned();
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
        Field::PurchaseSupplier(_) | Field::QuoteClient(_) | Field::InvoiceClient(_) => {
            let cur = match f {
                Field::PurchaseSupplier(id) => b::purchase(s, id).and_then(|p| p.supplier),
                Field::QuoteClient(id) => b::quote(s, id).and_then(|q| q.client.contact),
                Field::InvoiceClient(id) => b::invoice(s, id).and_then(|q| q.client.contact),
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
        Field::ActUnit(i) => {
            let cur = b::rates(s).activities.get(i).map(|a| a.unit);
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
        Field::CoutStatut(i) => {
            let c = crate::couts::couts(s);
            let cur = b::costs(s).and_then(|x| {
                x.people.get(i).map(|p| {
                    c.base(&p.id)
                        .map(|b| b.statut)
                        .unwrap_or_else(|| crate::couts::statut_de(p.kind))
                })
            });
            crate::couts::Statut::TOUS
                .iter()
                .map(|st| {
                    (
                        st.rang().to_string(),
                        st.libelle().to_owned(),
                        None,
                        Some(*st) == cur,
                    )
                })
                .collect()
        }
        Field::CostKind(i) => {
            let cur = b::costs(s).and_then(|c| c.people.get(i).map(|p| p.kind));
            [
                (CostKind::Staff, "Staff"),
                (CostKind::Freelancer, "Freelancer"),
            ]
            .iter()
            .map(|(k, l)| {
                (
                    l.to_string(),
                    crate::i18n::tr_owned(l),
                    None,
                    Some(*k) == cur,
                )
            })
            .collect()
        }
        Field::CostPerson(_) => {
            let mut v: Vec<(String, String, Option<&'static str>, bool)> = s
                .org
                .as_ref()
                .and_then(|o| o.state.as_ref())
                .map(|st| {
                    st.members
                        .iter()
                        .filter(|m| !m.revoked)
                        .map(|m| (format!("m:{}", m.id), m.name.clone(), Some("user"), false))
                        .collect()
                })
                .unwrap_or_default();
            v.extend(b::freelancers(s).into_iter().map(|c| {
                (
                    format!("c:{c}"),
                    b::contact_name(s, Some(c)),
                    Some("users"),
                    false,
                )
            }));
            v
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
        Field::NewInvoice(page) => {
            let f = b::figures_of(s, page);
            let mut v = vec![];
            if let Some(q) = f.quote.and_then(|q| b::quote(s, q)) {
                let has = |k: fn(&InvoiceKind) -> bool| {
                    b::invoices(s)
                        .iter()
                        .any(|i| i.quote == Some(q.id) && k(&i.kind))
                };
                if !has(|k| matches!(k, InvoiceKind::Deposit(_))) {
                    v.push((
                        "deposit".into(),
                        crate::trf!("Deposit {} %", q.deposit),
                        Some("receipt"),
                        false,
                    ));
                }
                v.push((
                    "step".into(),
                    tr("Step…").to_owned(),
                    Some("receipt"),
                    false,
                ));
                if !has(|k| matches!(k, InvoiceKind::Balance)) {
                    v.push((
                        "balance".into(),
                        tr("Balance").to_owned(),
                        Some("receipt"),
                        false,
                    ));
                }
            }
            v.push((
                "blank".into(),
                tr("Blank invoice").to_owned(),
                Some("file"),
                false,
            ));
            v
        }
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
pub fn pick_menu(s: &Session, f: Field, t: &Tokens, cx: &mut Context<CleisApp>) -> AnyElement {
    let mut m = menu_box(t)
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

impl CleisApp {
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
            Field::QuoteProject(id) => b::quote(s, id).cloned().map_or(Ok(()), |mut q| {
                q.project = (page(&k)).r();
                if q.client.contact.is_none()
                    && let Some(c) = b::projects(s)
                        .into_iter()
                        .find(|p| Some(p.page) == q.project.c())
                        .and_then(|p| p.client)
                {
                    q.client = b::party_of(s, Some(c));
                }
                let w = crate::trf!("Quote {}", q.number);
                b::save(s, q, &w)
            }),
            Field::QuoteClient(id) => b::quote(s, id).cloned().map_or(Ok(()), |mut q| {
                let keep = (
                    q.client.person.clone(),
                    q.client.person_email.clone(),
                    q.client.purchase_order.clone(),
                );
                q.client = b::party_of(s, contact(&k));
                (
                    q.client.person,
                    q.client.person_email,
                    q.client.purchase_order,
                ) = keep;
                let w = crate::trf!("Quote {}", q.number);
                b::save(s, q, &w)
            }),
            Field::InvoiceClient(id) => b::invoice(s, id).cloned().map_or(Ok(()), |mut q| {
                if q.issued() {
                    return Err(tr("An issued invoice is corrected by a credit note").to_owned());
                }
                q.client = b::party_of(s, contact(&k));
                let w = crate::trf!("Invoice {}", q.number);
                b::save(s, q, &w)
            }),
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
            Field::ActUnit(i) => {
                let mut r = b::rates(s);
                if let Some(a) = r.activities.get_mut(i) {
                    a.unit = Unit::ALL
                        .into_iter()
                        .find(|u| u.label() == k)
                        .unwrap_or_default();
                }
                b::save(s, r, tr("Rates & costs"))
            }
            Field::CostKind(i) => match b::costs(s) {
                Some(mut c) if b::admin_space(s).is_some() => {
                    if let Some(p) = c.people.get_mut(i) {
                        p.kind = if k == "Freelancer" {
                            CostKind::Freelancer
                        } else {
                            CostKind::Staff
                        };
                    }
                    b::save(s, c, tr("Rates & costs"))
                }
                _ => Ok(()),
            },
            Field::CoutStatut(i) => {
                match b::costs(s).and_then(|c| c.people.get(i).map(|p| p.id.clone())) {
                    None => Ok(()),
                    Some(p) => {
                        let st = k
                            .parse::<usize>()
                            .ok()
                            .and_then(|r| crate::couts::Statut::TOUS.get(r).copied())
                            .unwrap_or_default();
                        let mut c = crate::couts::couts(s);
                        c.base_mut(&p).statut = st;
                        crate::couts::enregistrer(s, c, st.libelle())
                    }
                }
            }
            Field::CostPerson(i) => match b::costs(s) {
                Some(mut c) if b::admin_space(s).is_some() => {
                    if let Some(p) = c.people.get_mut(i) {
                        if let Some(m) = k.strip_prefix("m:") {
                            p.member = serde_json::from_str(&format!("\"{m}\"")).ok();
                            p.contact = None;
                            p.kind = CostKind::Staff;
                            p.name = p.member.map(|m| b::member(s, m.c()).0).unwrap_or_default();
                        } else if let Some(c2) = k.strip_prefix("c:") {
                            p.contact = (contact(c2)).r();
                            p.member = None;
                            p.kind = CostKind::Freelancer;
                            p.name = b::contact_name(s, p.contact.c());
                            let rate = p
                                .contact
                                .and_then(|c| s.contacts.iter().find(|x| x.id == c.c()))
                                .and_then(|c| c.billing.clone());
                            if let Some(r) = rate {
                                p.per_day = r.rate_day.or(p.per_day);
                                p.per_hour = if r.rate_day.is_some() {
                                    None
                                } else {
                                    r.rate_hour.or(p.per_hour)
                                };
                            }
                        }
                    }
                    b::save(s, c, tr("Rates & costs"))
                }
                _ => Ok(()),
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
                        s.billing.ui.dialog = Some(Dialog::Payment(id));
                        cx.notify();
                        return;
                    }
                    super::bill_docs::set_state(s, id, st, String::new())
                } else {
                    Ok(())
                }
            }
            Field::NewInvoice(pg) => {
                drop(k.clone());
                let r = super::bill_docs::new_invoice_for(s, pg, &k);
                if let Ok(Some(id)) = &r {
                    s.billing.ui.view = View::Invoices;
                    s.billing.ui.invoice = Some(*id);
                }
                r.map(|_| ())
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
pub fn page(s: &Session, t: &Tokens, window: &Window, cx: &mut Context<CleisApp>) -> Div {
    let _ = window;
    let ui = &s.billing.ui;
    let center: AnyElement = if b::space(s).is_none() {
        no_access(s, t, cx).into_any_element()
    } else {
        match ui.view {
            View::Overview => overview(s, t, cx).into_any_element(),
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
        }
    };
    let crumb = crumb(s);
    div()
        .relative()
        .flex_1()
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
        View::Overview => "chart",
        View::Projects(_) | View::Project(_) => "briefcase",
        View::Quotes | View::Quote(_) => "file",
        View::Invoices => "receipt",
        View::Purchases => "cart",
        View::Clients => "users",
        View::Freelancers => "user",
        View::Rates => "tag",
        View::Costs => "users",
        View::Orders => "cart",
        View::CatEchange => "upload",
    }
}

fn crumb(s: &Session) -> String {
    let ui = &s.billing.ui;
    let period = crate::i18n::tr_owned(ui.period.label()).to_lowercase();
    match ui.view {
        View::Overview => format!("{} › {}", tr("Billing"), tr("Overview")),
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
        View::Rates => format!("{} › {}", tr("Billing"), tr("Rates & costs")),
        View::Costs => format!("{} › Coût des personnes", tr("Billing")),
        View::CatEchange => format!("{} › Importer, exporter", tr("Billing")),
    }
}

fn sidebar(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Stateful<Div> {
    // Reelin (D-41) : Ventes et Achats passent ici. Dossiers par étape, puis le côté client et
    // le côté fournisseurs (droit Facturation : administrateurs pour l'instant).
    use super::contacts::side_item;
    let v = s.billing.ui.view;
    // Navigation B (D-44) : le catalogue et ses réglages ont leur propre colonne.
    if matches!(v, View::Rates | View::Costs | View::CatEchange) {
        return super::bill_catalogue::sidebar(s, t, cx);
    }
    let liste = s.billing.ui.liste;
    let bought = s.billing.ui.bought;
    let open = b::space(s).is_some();
    let today = super::agenda::today();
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
        move |this: &mut CleisApp,
              _: &gpui_kit::ClickEvent,
              window: &mut Window,
              cx: &mut Context<CleisApp>| {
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
                cx: &mut Context<CleisApp>| {
        side_item(id, t, Some(ico), crate::i18n::tr_owned(label), n, on)
            .on_click(cx.listener(go(view, l, bt)))
            .test_support()
    };
    let droit = b::is_admin(s);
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
            s.billing
                .orders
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
                        div()
                            .absolute()
                            .right(px(8.))
                            .top(px(8.))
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
        } else if a_valider > 0 {
            Some((format!("{a_valider} à valider"), false))
        } else {
            None
        };
        if droit {
            liste = liste
                .child(attente(
                    fold_head(
                        "bill-g-client",
                        "bill-client",
                        "Côté client",
                        ferme("bill-client+"),
                        t,
                        cx,
                    )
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
                ))
                .child(attente(
                    fold_head(
                        "bill-g-fourn",
                        "bill-fourn",
                        "Côté fournisseurs",
                        ferme("bill-fourn+"),
                        t,
                        cx,
                    )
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
        .when(open && droit, |d| {
            d.child(div().h(px(1.)).my(px(4.)).bg(t.line))
                .child(item(
                    "bill-rates",
                    "tag",
                    "Rates & costs",
                    None,
                    v == View::Rates,
                    View::Rates,
                    Liste::Tout,
                    None,
                    cx,
                ))
                .child(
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
fn no_access(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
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
    cx: &mut Context<CleisApp>,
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
    cx: &mut Context<CleisApp>,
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
pub fn period_seg(s: &Session, t: &Tokens, all: &[Period], cx: &mut Context<CleisApp>) -> Div {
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
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let k = format!("s.{key}");
    match s.billing.ui.boxes.get(&k, "", ph) {
        Some(st) => div()
            .w(px(260.))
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

fn overview(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let st = b::settings(s);
    let cur = st.currency.clone();
    let mad = st.minutes_a_day();
    let today = super::agenda::today();
    let (from, to) = s.billing.ui.period.range(today);
    let within = |d: i64| d >= from && d <= to;
    let invoices: Vec<&Invoice> = b::invoices(s)
        .into_iter()
        .filter(|i| i.counts() && within(i.date))
        .collect();
    let invoiced: i64 = invoices.iter().map(|i| i.totals().excl).sum();
    let bought: Vec<&Purchase> = b::purchases(s)
        .into_iter()
        .filter(|p| p.counts() && within(p.date))
        .collect();
    let purchases: i64 = bought.iter().map(|p| p.excl).sum();
    let costs = b::costs(s).filter(|_| b::is_admin(s) || b::sees_costs(s));
    let projects = b::projects(s);
    // Internal time in the period, at each person's cost.
    let mut internal = 0i64;
    let mut by_month_internal: std::collections::BTreeMap<(i64, u32), i64> = Default::default();
    if let Some(c) = &costs {
        for p in &projects {
            for w in b::work_of(s, p.page).into_iter().filter(|w| within(w.day)) {
                if let Some(pc) = w.member.and_then(|m| c.of_member(m))
                    && pc.kind == CostKind::Staff
                {
                    let v = pc.cost_of(w.minutes, mad);
                    internal += v;
                    let (y, m, _) = cleis_core::work::ymd(w.day);
                    *by_month_internal.entry((y, m)).or_default() += v;
                }
            }
        }
    }
    let gross = invoiced - purchases;
    let net = costs.as_ref().map(|_| gross - internal);
    let all_inv = b::invoices(s);
    let to_collect: i64 = all_inv.iter().map(|i| i.to_collect()).sum();
    let late: Vec<&&Invoice> = all_inv.iter().filter(|i| i.late(today).is_some()).collect();
    let late_sum: i64 = late.iter().map(|i| i.to_collect()).sum();
    // Overruns of the projects active in the period.
    let mut over_by_act: std::collections::BTreeMap<String, (i64, Vec<String>)> =
        Default::default();
    let mut over_total = 0i64;
    let mut over_value = 0i64;
    let mut over_projects = 0;
    let r = b::rates(s);
    for p in &projects {
        let f = b::figures_of(s, p.page);
        let o = f.over();
        if o > 0 {
            over_projects += 1;
            over_total += o;
            for l in f.lines.iter().filter(|l| l.over() > 0) {
                let a = l.activity.clone().unwrap_or_default();
                let e = over_by_act.entry(a.clone()).or_default();
                e.0 += l.over();
                e.1.push(p.name.clone());
                if let Some(act) = r.activity(&a) {
                    over_value += act.value_of_minutes(l.over(), mad);
                }
            }
        }
    }
    let pct = |v: i64| {
        if invoiced > 0 {
            format!("{} %", (v * 100 + invoiced / 2) / invoiced)
        } else {
            "—".into()
        }
    };
    let strip = stats(
        t,
        vec![
            stat(
                "ov-invoiced",
                t,
                "receipt",
                "Invoiced",
                b::whole(invoiced, &cur),
                t.text,
                period_text(from, to),
                None,
            ),
            stat(
                "ov-gross",
                t,
                "chart",
                "Gross margin",
                b::whole(gross, &cur),
                t.success_text,
                pct(gross),
                Some("Invoiced minus purchases"),
            ),
            stat(
                "ov-net",
                t,
                "clock",
                "Net margin",
                net.map(|n| b::whole(n, &cur)).unwrap_or_else(|| "—".into()),
                t.success_text,
                net.map(pct).unwrap_or_else(|| tr("Admins only").to_owned()),
                Some("After internal time at each person's day cost"),
            ),
            stat(
                "ov-collect",
                t,
                "warn",
                "To collect",
                b::whole(to_collect, &cur),
                t.warning_text,
                if late.is_empty() {
                    tr("None overdue").to_owned()
                } else {
                    format!(
                        "{} · {}",
                        crate::i18n::plural(late.len(), "{} overdue", "{} overdue"),
                        b::whole(late_sum, &cur)
                    )
                },
                None,
            ),
            stat(
                "ov-over",
                t,
                "hourglass",
                "Overruns",
                b::days(over_total, mad),
                t.warning_text,
                format!(
                    "{} · {}",
                    crate::i18n::plural(over_projects, "{} project", "{} projects"),
                    b::whole(over_value, &cur)
                ),
                Some("Days spent beyond the days sold, at the sale rate"),
            ),
        ],
    );
    // By month: invoiced, purchases, internal time.
    let mut months: Vec<(i64, u32)> = vec![];
    let mut d = from;
    while d <= to {
        let (y, m, _) = cleis_core::work::ymd(d);
        if !months.contains(&(y, m)) {
            months.push((y, m));
        }
        d += 28;
    }
    let (ty, tm, _) = cleis_core::work::ymd(to);
    if !months.contains(&(ty, tm)) {
        months.push((ty, tm));
    }
    let month_of = |day: i64| {
        let (y, m, _) = cleis_core::work::ymd(day);
        (y, m)
    };
    let series: Vec<(String, i64, i64, i64)> = months
        .iter()
        .map(|ym| {
            let inv: i64 = invoices
                .iter()
                .filter(|i| month_of(i.date) == *ym)
                .map(|i| i.totals().excl)
                .sum();
            let pur: i64 = bought
                .iter()
                .filter(|p| month_of(p.date) == *ym)
                .map(|p| p.excl)
                .sum();
            let int = by_month_internal.get(ym).copied().unwrap_or(0);
            (month_name(ym.1), inv, pur, int)
        })
        .collect();
    let top = series
        .iter()
        .map(|(_, a, b2, c)| (*a).max(b2 + c))
        .max()
        .unwrap_or(0)
        .max(1);
    let chart_h = 190.;
    let mut bars = div()
        .flex()
        .items_end()
        .justify_around()
        .h(px(chart_h + 22.))
        .gap(px(8.));
    for (i, (name, inv, pur, int)) in series.iter().enumerate() {
        let h = |v: i64| px(chart_h * v as f32 / top as f32);
        bars = bars.child(
            div()
                .id(SharedString::from(format!("ov-month-{i}")))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .flex()
                        .items_end()
                        .gap(px(4.))
                        .h(px(chart_h))
                        .child(
                            div()
                                .w(px(22.))
                                .h(h(*inv))
                                .rounded_t(px(3.))
                                .bg(series_colour(0)),
                        )
                        .child(
                            div()
                                .w(px(22.))
                                .flex()
                                .flex_col()
                                .child(div().h(h(*int)).rounded_t(px(3.)).bg(series_colour(2)))
                                .child(div().h(h(*pur)).bg(series_colour(1))),
                        ),
                )
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .child(name.clone()),
                )
                .tooltip(tip(format!(
                    "{} · {} {} · {} {} · {} {}",
                    name,
                    tr("Invoiced"),
                    b::whole(*inv, &cur),
                    tr("Purchases"),
                    b::whole(*pur, &cur),
                    tr("Internal time"),
                    b::whole(*int, &cur)
                ))),
        );
    }
    let legend = |i: usize, l: &str| {
        div()
            .flex()
            .items_center()
            .gap(px(4.))
            .child(div().size(px(8.)).rounded(px(2.)).bg(series_colour(i)))
            .child(crate::i18n::tr_owned(l))
    };
    let by_month = card(t)
        .flex_1()
        .min_w_0()
        .child(
            div()
                .flex()
                .items_center()
                .child(
                    card_head(
                        "ov-month",
                        t,
                        "chart",
                        &crate::trf!("By month · k{}", crate::format::symbol(&cur)),
                        None,
                    )
                    .mb_0(),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .flex()
                        .gap(px(10.))
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .child(legend(0, "Invoiced"))
                        .child(legend(1, "Purchases"))
                        .when(costs.is_some(), |d| d.child(legend(2, "Internal time"))),
                ),
        )
        .child(div().mt(px(12.)).child(bars));
    // Net margin by client.
    let mut by_client: std::collections::BTreeMap<ContactId, (i64, i64)> = Default::default();
    for p in &projects {
        let Some(c) = p.client else { continue };
        let f = b::figures_of(s, p.page);
        let e = by_client.entry(c).or_default();
        e.0 += f.invoiced;
        e.1 += f.net().unwrap_or(0);
    }
    let mut clients: Vec<(ContactId, i64, i64)> = by_client
        .into_iter()
        .map(|(c, (i, n))| (c, i, n))
        .filter(|(_, i, _)| *i > 0)
        .collect();
    clients.sort_by_key(|(_, i, _)| std::cmp::Reverse(*i));
    clients.truncate(6);
    let mut client_rows = div().flex().flex_col().gap(px(8.));
    for (c, inv, net) in &clients {
        let pc = if *inv > 0 { net * 100 / inv } else { 0 };
        let cid = *c;
        client_rows = client_rows.child(
            div()
                .id(SharedString::from(format!("ov-client-{c}")))
                .flex()
                .items_center()
                .gap(px(10.))
                .cursor_pointer()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(b::contact_name(s, Some(*c))),
                )
                .child(
                    div()
                        .w(px(80.))
                        .flex()
                        .justify_end()
                        .text_color(t.text_muted)
                        .child(b::whole(*inv, &cur)),
                )
                .child(bar(t, pc.max(0), 50, t.success_text, 90.))
                .child(
                    div()
                        .w(px(40.))
                        .flex()
                        .justify_end()
                        .child(if costs.is_some() {
                            format!("{pc} %")
                        } else {
                            "—".into()
                        }),
                )
                .on_click(
                    cx.listener(move |this, _, window, cx| this.show_contact(cid, window, cx)),
                )
                .test_support(),
        );
    }
    let by_client = card(t)
        .w(px(460.))
        .flex_none()
        .child(
            div()
                .flex()
                .child(card_head(
                    "ov-client",
                    t,
                    "building",
                    "Net margin by client",
                    None,
                ))
                .child(div().flex_1())
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .child(tr("invoiced · net %")),
                ),
        )
        .child(if clients.is_empty() {
            div()
                .text_color(t.text_faint)
                .text_size(TEXT_SM)
                .child(tr("No invoice in this period"))
                .into_any_element()
        } else {
            client_rows.into_any_element()
        });
    // Overruns by activity.
    let cols = [FILL, num(70.), col(320.)];
    let mut over =
        div()
            .flex()
            .flex_col()
            .child(head_row(t, &cols, &["Activity", "Over", "Projects"]));
    for (a, (m, names)) in &over_by_act {
        let name = r
            .activity(a)
            .map(|x| x.name.clone())
            .unwrap_or_else(|| tr("No activity").to_owned());
        let mut names = names.clone();
        names.dedup();
        over = over.child(
            div()
                .h(px(34.))
                .flex()
                .items_center()
                .border_b_1()
                .border_color(t.line)
                .child(cell(cols[0], div().font_weight(W_MEDIUM).child(name)))
                .child(cell(
                    cols[1],
                    div()
                        .text_color(t.warning_text)
                        .child(format!("+{}", b::days(*m, mad))),
                ))
                .child(cell(
                    cols[2],
                    div()
                        .text_color(t.text_muted)
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(names.join(", ")),
                )),
        );
    }
    let carried = {
        let mut c = [0i64; 3];
        for p in &projects {
            let o = b::figures_of(s, p.page).over();
            let k = b::project_bill(s, p.page)
                .map(|x| x.carried)
                .unwrap_or_default();
            c[k as usize] += o;
        }
        c
    };
    let overruns = card(t)
        .flex_1()
        .min_w_0()
        .child(
            div()
                .flex()
                .child(card_head(
                    "ov-over",
                    t,
                    "hourglass",
                    "Overruns by activity",
                    None,
                ))
                .child(div().flex_1())
                .when(!b::is_admin(s), |d| {
                    d.child(
                        div()
                            .id("ov-by-person")
                            .child(
                                chip(t, Tone::Neutral, tr("By person: admins").to_owned(), false)
                                    .child(icon("lock", 11., t.text_muted)),
                            )
                            .tooltip(tip(tr("Rates & costs › Who sees what"))),
                    )
                }),
        )
        .child(if over_by_act.is_empty() {
            div()
                .text_color(t.text_faint)
                .text_size(TEXT_SM)
                .child(tr("No overrun"))
                .into_any_element()
        } else {
            over.into_any_element()
        })
        .child(
            div()
                .mt(px(10.))
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(crate::trf!(
                    "Carried: agency {} · projects {} · clients {}",
                    b::days(carried[0], mad),
                    b::days(carried[1], mad),
                    b::days(carried[2], mad)
                )),
        );
    // To collect.
    let mut due: Vec<&&Invoice> = all_inv.iter().filter(|i| i.to_collect() > 0).collect();
    due.sort_by_key(|i| i.due);
    let mut collect = div().flex().flex_col();
    for i in due.iter().take(8) {
        let id = i.id;
        let when = if let Some(d) = i.late(today) {
            chip(
                t,
                Tone::Warn,
                crate::i18n::plural(d as usize, "{} day late", "{} days late"),
                false,
            )
        } else {
            chip(
                t,
                Tone::Neutral,
                crate::i18n::plural((i.due - today) as usize, "in {} day", "in {} days"),
                false,
            )
        };
        collect = collect.child(
            row_of(format!("ov-due-{id}"), t, false)
                .child(cell(
                    col(104.),
                    div().text_color(t.text_muted).child(i.number.clone()),
                ))
                .child(cell(
                    FILL,
                    div()
                        .min_w_0()
                        .truncate()
                        .child(i.client.shown_name().to_owned()),
                ))
                .child(cell(num(84.), b::whole(i.to_collect(), &cur)))
                .child(cell(num(104.), when))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.billing.ui.invoice = Some(id);
                    }
                    this.bill_go(View::Invoices, cx)
                }))
                .test_support(),
        );
    }
    let to_collect_card = card(t)
        .w(px(460.))
        .flex_none()
        .child(card_head("ov-collect", t, "receipt", "To collect", None))
        .child(if due.is_empty() {
            div()
                .text_color(t.text_faint)
                .text_size(TEXT_SM)
                .child(tr("Nothing to collect"))
                .into_any_element()
        } else {
            collect.into_any_element()
        })
        .when(!late.is_empty(), |d| {
            d.child(
                div().mt(px(10.)).child(
                    button("ov-remind", t, BtnKind::Default, true)
                        .child(icon("send", 14., t.text_muted))
                        .child(tr("Send reminders"))
                        .tooltip(tip(tr(
                            "By e-mail to each invoice's contact, from the account signed in",
                        )))
                        .on_click(cx.listener(|this, _, _, cx| this.bill_send_reminders(cx)))
                        .test_support(),
                ),
            )
        });
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(toolbar(
            t,
            title(t, "Overview"),
            period_seg(
                s,
                t,
                &[
                    Period::Month,
                    Period::Quarter,
                    Period::HalfYear,
                    Period::Year,
                ],
                cx,
            ),
            cx,
        ))
        .child(crate::scroll::area(
            "bill-overview-body",
            &s.scrolls,
            div()
                .id("bill-overview-body")
                .flex_1()
                .overflow_y_scroll()
                .p(px(16.))
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(strip)
                .child(div().flex().gap(px(16.)).child(by_month).child(by_client))
                .child(
                    div()
                        .flex()
                        .gap(px(16.))
                        .child(overruns)
                        .child(to_collect_card),
                ),
            t,
            cx,
        ))
}

pub fn series_colour(i: usize) -> Hsla {
    match i {
        0 => gpui_kit::rgb(0x7aa2f7).into(),
        1 => gpui_kit::rgb(0xf0a046).into(),
        _ => gpui_kit::rgb(0x4cc4d4).into(),
    }
}

pub fn month_name(m: u32) -> String {
    const EN: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    tr(EN[(m.clamp(1, 12) - 1) as usize]).to_owned()
}

fn period_text(from: i64, to: i64) -> String {
    let (y1, m1, _) = cleis_core::work::ymd(from);
    let (y2, m2, _) = cleis_core::work::ymd(to);
    if (y1, m1) == (y2, m2) {
        format!("{} {} · {}", month_name(m1), y1, tr("excl. VAT"))
    } else {
        format!(
            "{}–{} {} · {}",
            month_name(m1),
            month_name(m2),
            y2,
            tr("excl. VAT")
        )
    }
}

// ------------------------------------------------------------------ clients, freelancers

fn people(s: &Session, clients: bool, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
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
    let all_pu = b::purchases(s);
    let r = b::rates(s);
    let costs = b::costs(s);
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
                .filter(|i| i.counts() && i.client.contact == Some(id.r()))
                .map(|i| i.totals().excl)
                .sum();
            let due: i64 = all_inv
                .iter()
                .filter(|i| i.client.contact == Some(id.r()))
                .map(|i| i.to_collect())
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
            let acts = costs
                .as_ref()
                .and_then(|c| c.people.iter().find(|p| p.contact == Some(id.r())))
                .map(|p| {
                    p.activities
                        .iter()
                        .filter_map(|a| r.activity(a).map(|a| a.name.clone()))
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default();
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
                .child(cell(cols[4], div().text_color(t.text_muted).child(acts)));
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

pub fn dialog(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<AnyElement> {
    let d = s.billing.ui.dialog?;
    let cur = b::settings(s).currency;
    let (title, body, ok, ok_id, danger): (String, Div, &str, &'static str, bool) = match d {
        Dialog::Payment(id) => {
            let inv = b::invoice(s, id)?;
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
                        field_box(
                            s,
                            "dlg.date",
                            &cleis_core::work::iso(super::agenda::today()),
                            "YYYY-MM-DD",
                            t,
                            false,
                        ),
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
                    )),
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
                            .w(px(440.))
                            .child(div().font_weight(W_STRONG).mb(px(12.)).child(title))
                            .child(body)
                            .child(
                                div()
                                    .mt(px(16.))
                                    .flex()
                                    .justify_end()
                                    .gap(px(8.))
                                    .child(
                                        button("bill-dlg-cancel", t, BtnKind::Ghost, false)
                                            .child(tr("Cancel"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.bill_dialog(None, cx)
                                            }))
                                            .test_support(),
                                    )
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

impl CleisApp {
    fn bill_dialog_ok(&mut self, d: Dialog, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let text = |k: &str, s: &Session, cx: &Context<Self>| s.billing.ui.text(k, cx);
        let r: Result<(), String> = match d {
            Dialog::Payment(id) => {
                let amount = b::parse_cents(&text("dlg.amount", s, cx));
                let day = cleis_core::entry::iso_days(text("dlg.date", s, cx).trim())
                    .unwrap_or(super::agenda::today());
                let note = text("dlg.note", s, cx);
                match amount {
                    Some(a) if a > 0 => super::bill_docs::record_payment(s, id, a, day, note),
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
        // A dialog's boxes start empty the next time.
        s.billing.ui.boxes.map.retain(|k, _| !k.starts_with("dlg."));
        match r {
            Ok(()) => s.billing.ui.dialog = None,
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
    Activity(usize),
    Cost(usize),
    Line(DocId, usize),
    /// Reelin : un dossier du catalogue (rang dans `Catalogue.dossiers`).
    CatDossier(usize),
}

pub fn ctx_menu(
    s: &Session,
    target: BillTarget,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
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
            if inv.issued() && !inv.is_credit() {
                r.row(act(
                    item("cx-bi-pay", t, "euro", tr("Record a payment"), None, false),
                    cx,
                    move |this, _, cx| this.bill_dialog(Some(Dialog::Payment(id)), cx),
                ));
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
        BillTarget::Activity(i) => {
            r.row(act(
                item("cx-ba-up", t, "arrowU", tr("Move up"), None, false),
                cx,
                move |this, _, cx| this.bill_move_activity(i, -1, cx),
            ));
            r.row(act(
                item("cx-ba-down", t, "arrowD", tr("Move down"), None, false),
                cx,
                move |this, _, cx| this.bill_move_activity(i, 1, cx),
            ));
            r.sep();
            r.row(act(
                item("cx-ba-delete", t, "trash", tr("Delete"), None, true),
                cx,
                move |this, _, cx| this.bill_delete_activity(i, cx),
            ));
        }
        BillTarget::Cost(i) => {
            r.row(act(
                item("cx-bc-delete", t, "trash", tr("Delete"), None, true),
                cx,
                move |this, _, cx| this.bill_delete_cost(i, cx),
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
                if l.texte.is_empty() {
                    r.row(act(
                        item(
                            "cx-bl-texte",
                            t,
                            "text",
                            tr("Add a description"),
                            None,
                            false,
                        ),
                        cx,
                        move |this, _, cx| this.bill_descriptif(id, i, cx),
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
    cx: &mut Context<CleisApp>,
) -> impl Fn(&gpui_kit::MouseDownEvent, &mut Window, &mut gpui_kit::App) + 'static {
    super::ctx::on_right(super::ctx::CtxTarget::Bill(target), cx)
}

impl CleisApp {
    pub fn bill_move_activity(&mut self, i: usize, by: isize, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            let mut r = b::rates(s);
            let j = i as isize + by;
            if j < 0 || j as usize >= r.activities.len() || i >= r.activities.len() {
                return Ok(());
            }
            r.activities.swap(i, j as usize);
            b::save(s, r, tr("Rates & costs"))
        });
    }

    pub fn bill_delete_activity(&mut self, i: usize, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            let mut r = b::rates(s);
            if i >= r.activities.len() {
                return Ok(());
            }
            let a = r.activities.remove(i);
            b::save(s, r, &a.name)
        });
    }

    pub fn bill_add_activity(&mut self, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            let mut r = b::rates(s);
            r.activities.push(Activity {
                id: uid(),
                name: tr("New activity").to_owned(),
                icon: None,
                unit: Unit::Day,
                ..Default::default()
            });
            b::save(s, r, tr("New activity"))
        });
    }

    pub fn bill_delete_cost(&mut self, i: usize, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| match b::costs(s) {
            Some(mut c) if b::admin_space(s).is_some() && i < c.people.len() => {
                let p = c.people.remove(i);
                b::save(s, c, &p.name)
            }
            _ => Ok(()),
        });
    }

    pub fn bill_add_cost(&mut self, cx: &mut Context<Self>) {
        // The admins' space is made the first time (as the mailbox's).
        if self.session().is_some_and(|s| b::admin_space(s).is_none())
            && let Some(sp) = self.org_new_admin_space(cx)
            && let Some(o) = self.session().and_then(|s| s.org.as_mut())
        {
            o.hidden.insert(sp);
        }
        self.billing_do(cx, |s| match b::costs(s) {
            Some(mut c) if b::admin_space(s).is_some() => {
                c.people.push(PersonCost {
                    id: uid(),
                    name: String::new(),
                    kind: CostKind::Staff,
                    ..Default::default()
                });
                let i = c.people.len() - 1;
                s.billing.ui.menu = Some(Menu::Pick(Field::CostPerson(i)));
                b::save(s, c, tr("Person"))
            }
            _ => Err(tr("Admins only").to_owned()),
        });
    }

    /// Opens a project's page in the Library.
    pub fn bill_open_library(&mut self, page: PageId, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.tab = Tab::Library;
        }
        self.open_page(page, window, cx);
    }

    /// Reminders of the invoices overdue (70j): one e-mail each, from the account signed in.
    pub fn bill_send_reminders(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let today = super::agenda::today();
        let late: Vec<DocId> = b::invoices(s)
            .into_iter()
            .filter(|i| i.late(today).is_some())
            .map(|i| i.id)
            .collect();
        for id in late {
            let Some(s) = self.session() else { return };
            let Some(inv) = b::invoice(s, id) else {
                continue;
            };
            let to = if inv.client.person_email.is_empty() {
                inv.client.email.clone()
            } else {
                inv.client.person_email.clone()
            };
            let subject = crate::trf!("Reminder: invoice {}", inv.number);
            let body = crate::trf!(
                "Invoice {} was due on {}. Thank you for paying it at your earliest convenience.",
                inv.number,
                b::short_day(inv.due)
            );
            self.bill_send(id, to, subject, body, cx);
        }
    }
}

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

pub fn deferred_menu(el: impl IntoElement) -> AnyElement {
    deferred(el).with_priority(2).into_any_element()
}
