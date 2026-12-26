//! « Racontez vos relations » (L-46) : la personne écrit ce qu'elle sait en vrac, le colle dans
//! son Claude, et colle ici sa réponse. Reelin en fait un tableau, relu et corrigé avant
//! d'entrer. Le texte de départ n'est jamais gardé, et rien ne part tout seul.

use super::dialogues::{erreur_txt, pied};
use crate::app::{Dialogue, ReelinApp, maintenant};
use crate::kit::{self, clic};
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::prelude::*;
use gpui_kit::{ClipboardItem, Context, Div, Entity, SharedString, Window, div, px};
use reelin_core::relations::{self as rel, Recit, Ressenti};
use reelin_socle::theme::*;
use reelin_socle::ui::{self, BtnKind, Tone, W_MEDIUM};

pub struct RaconterUi {
    pub texte: Entity<TextareaState>,
    /// La consigne est copiée : reste à coller la réponse.
    copie: bool,
    pub reponse: Entity<TextareaState>,
    pub lignes: Vec<Ligne>,
    erreur: Option<String>,
}

/// Une société du tableau, ses cases en cours de correction.
pub struct Ligne {
    lu: Recit,
    nom: Entity<InputState>,
    projets: Entity<InputState>,
    pub dernier: Entity<InputState>,
    connue_de: Entity<InputState>,
    note: Entity<InputState>,
}

/// `AAAA-MM` → `MM/AAAA`, comme on l'écrit.
fn a_corriger(moment: &str) -> String {
    let mut p: Vec<&str> = moment.split('-').collect();
    p.reverse();
    p.join("/")
}

impl Ligne {
    fn neuve(lu: Recit, window: &mut Window, cx: &mut Context<ReelinApp>) -> Self {
        let mut case = |v: String, ph: &'static str| {
            cx.new(|cx| InputState::new(window, cx).placeholder(ph).default_value(v))
        };
        Ligne {
            nom: case(lu.nom.clone(), "Société"),
            projets: case(lu.projets.map(|n| n.to_string()).unwrap_or_default(), "?"),
            dernier: case(
                lu.dernier.as_deref().map(a_corriger).unwrap_or_default(),
                "?",
            ),
            connue_de: case(lu.connue_de.join(", "), "?"),
            note: case(lu.note.clone(), ""),
            lu,
        }
    }

    /// Ce que montrent ses cases.
    fn lire(&self, aujourdhui: &str, cx: &gpui_kit::App) -> Result<Recit, String> {
        let val = |e: &Entity<InputState>| e.read(cx).value().trim().to_string();
        let nom = val(&self.nom);
        let vide = |s: &str| s.is_empty() || s == "?";
        let (projets, dernier) = (val(&self.projets), val(&self.dernier));
        Ok(Recit {
            projets: match vide(&projets) {
                true => None,
                false => Some(
                    projets
                        .parse()
                        .map_err(|_| format!("{nom} : le nombre de projets, en chiffres"))?,
                ),
            },
            dernier: match vide(&dernier) {
                true => None,
                false => Some(rel::lire_moment(&dernier, aujourdhui).ok_or_else(|| {
                    format!("{nom} : dernier échange illisible, écrivez 10/2025 ou 2025")
                })?),
            },
            connue_de: rel::lire_noms(&val(&self.connue_de)),
            note: val(&self.note),
            nom,
            ..self.lu.clone()
        })
    }
}

fn ouverte(app: &mut ReelinApp) -> Option<&mut RaconterUi> {
    match &mut app.dialogue {
        Some(Dialogue::Raconter(ui)) => Some(ui),
        _ => None,
    }
}

impl ReelinApp {
    pub fn dialogue_raconter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let texte = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder(
                    "Très bonne relation avec Dupont, trois projets. Martin paie en retard…",
                )
                .auto_grow(7, 12)
        });
        texte.update(cx, |s, cx| s.focus(window, cx));
        let reponse = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Collez ici toute la réponse de Claude")
                .auto_grow(4, 8)
        });
        self.dialogue = Some(Dialogue::Raconter(Box::new(RaconterUi {
            texte,
            copie: false,
            reponse,
            lignes: vec![],
            erreur: None,
        })));
    }

    fn copier_recit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let jour = self.aujourdhui.clone();
        let Some(ui) = ouverte(self) else { return };
        let texte = ui.texte.read(cx).value().to_string();
        if texte.trim().is_empty() {
            ui.erreur = Some("Écrivez d'abord quelques mots.".into());
            return;
        }
        ui.erreur = None;
        ui.copie = true;
        ui.reponse.update(cx, |s, cx| s.focus(window, cx));
        cx.write_to_clipboard(ClipboardItem::new_string(rel::consigne(&texte, &jour)));
        self.toast = Some("Copié : collez-le dans Claude".into());
    }

    fn lire_reponse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ui) = ouverte(self) {
            let texte = ui.reponse.read(cx).value().to_string();
            self.relire_recits(&texte, window, cx);
        }
    }

    /// La réponse de Claude devient un tableau à corriger.
    pub fn relire_recits(&mut self, texte: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Dialogue::Raconter(ui)) = &mut self.dialogue else {
            return;
        };
        match self.base.lire_recits(texte, &self.aujourdhui) {
            Ok(v) => {
                ui.erreur = None;
                ui.lignes = v.into_iter().map(|r| Ligne::neuve(r, window, cx)).collect();
            }
            Err(e) => ui.erreur = Some(e.to_string()),
        }
    }

    fn enregistrer_recits(&mut self, cx: &mut Context<Self>) {
        let Some(Dialogue::Raconter(ui)) = &mut self.dialogue else {
            return;
        };
        let lu: Result<Vec<Recit>, String> = ui
            .lignes
            .iter()
            .map(|l| l.lire(&self.aujourdhui, cx))
            .collect();
        let r = lu.and_then(|v| {
            self.base
                .enregistrer_recits(&v, maintenant())
                .map_err(|e| e.to_string())
        });
        match r {
            Ok(n) => {
                self.dialogue = None;
                let mot = if n > 1 {
                    format!("{n} relations enregistrées")
                } else {
                    "Relation enregistrée".into()
                };
                self.toast = Some(format!("{mot} · Annuler les retire toutes"));
            }
            Err(e) => ui.erreur = Some(e),
        }
    }
}

pub fn corps(
    app: &ReelinApp,
    ui: &RaconterUi,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> (&'static str, Div, f32) {
    let c = div().flex().flex_col().gap(px(12.));
    if !ui.lignes.is_empty() {
        return (
            "Relisez avant d'enregistrer",
            tableau(app, ui, t, cx),
            1180.,
        );
    }
    let erreur = ui.erreur.clone().map(|e| erreur_txt(t, e));
    let c = c
        .child(
            div()
                .id("rc-aide")
                .child(kit::faint(
                    t,
                    "En vrac, comme vous le diriez : qui, combien de projets, depuis quand, ce qu'il faut savoir.",
                ))
                .tooltip(ui::tip("Ce texte n'est pas gardé dans Reelin")),
        )
        .child(Textarea::new(&ui.texte));
    let c = if ui.copie {
        c.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().flex_1().child(kit::label(
                    t,
                    "Collez dans Claude, puis collez ici sa réponse",
                )))
                .child(clic(
                    crate::app::bouton("rc-copier", t, BtnKind::Ghost, "Copier à nouveau"),
                    cx,
                    |this, window, cx| this.copier_recit(window, cx),
                )),
        )
        .child(Textarea::new(&ui.reponse))
        .children(erreur)
        .child(pied(t, cx, "Lire la réponse", |this, window, cx| {
            this.lire_reponse(window, cx)
        }))
    } else {
        c.children(erreur)
            .child(pied(t, cx, "Copier pour Claude", |this, window, cx| {
                this.copier_recit(window, cx)
            }))
    };
    ("Racontez vos relations", c, 640.)
}

fn tableau(app: &ReelinApp, ui: &RaconterUi, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    const L: [f32; 6] = [180., 118., 72., 206., 62., 96.];
    let fixe = |w: f32| div().w(px(w)).flex_none();
    let titres = div()
        .flex()
        .items_center()
        .gap(px(8.))
        .text_size(TEXT_XS)
        .font_weight(W_MEDIUM)
        .text_color(t.text_muted)
        .child(fixe(L[0]).child("Société"))
        .child(fixe(L[1]))
        .child(fixe(L[2]))
        .child(fixe(L[3]).child("Relation"))
        .child(fixe(L[4]).child("Projets"))
        .child(fixe(L[5]).child("Dernier échange"))
        .child(fixe(130.).child("Qui la connaît"))
        .child(div().flex_1().child("Note"))
        .child(fixe(24.));
    let mut lignes = div()
        .id("rc-lignes")
        .max_h(px(440.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(6.));
    for (i, l) in ui.lignes.iter().enumerate() {
        let change = move |this: &mut ReelinApp, f: &dyn Fn(&mut Recit)| {
            if let Some(l) = ouverte(this).and_then(|ui| ui.lignes.get_mut(i)) {
                f(&mut l.lu);
            }
        };
        let connue = match (&l.lu.societe, &l.lu.proche) {
            (Some(_), None) => div()
                .flex()
                .child(ui::chip(t, Tone::Ok, "Déjà suivie", false))
                .into_any_element(),
            (None, None) => div()
                .flex()
                .child(ui::chip(t, Tone::Auto, "Nouvelle", false))
                .into_any_element(),
            // Un nom presque pareil : la personne dit si c'est elle.
            (s, Some(p)) => {
                let (on, p) = (s.is_some(), p.clone());
                clic(
                    kit::pastille(
                        format!("rc-proche-{i}"),
                        t,
                        on,
                        if on { "C'est elle" } else { "Est-ce elle ?" },
                    ),
                    cx,
                    move |this, _, _| {
                        change(this, &|r| r.societe = (!on).then(|| p.clone()));
                    },
                )
                .tooltip(ui::tip(format!(
                    "Reelin connaît « {} »",
                    app.base.nom_societe(l.lu.proche.as_deref())
                )))
                .into_any_element()
            }
        };
        let client = l.lu.client;
        let deja =
            l.lu.societe
                .as_ref()
                .and_then(|s| app.base.societes.get(s))
                .is_some_and(|s| s.client);
        let mut ressenti = div().flex().gap(px(4.));
        for (j, x) in Ressenti::TOUS.into_iter().enumerate() {
            let on = l.lu.ressenti == Some(x);
            ressenti = ressenti.child(clic(
                kit::pastille(format!("rc-r-{i}-{j}"), t, on, x.libelle()),
                cx,
                move |this, _, _| change(this, &|r| r.ressenti = (!on).then_some(x)),
            ));
        }
        lignes = lignes.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(fixe(L[0]).child(Input::new(&l.nom)))
                .child(fixe(L[1]).child(connue))
                .child(
                    fixe(L[2]).flex().child(
                        clic(
                            kit::pastille(
                                format!("rc-client-{i}"),
                                t,
                                client || deja,
                                if client || deja { "Client" } else { "Prospect" },
                            ),
                            cx,
                            move |this, _, _| change(this, &|r| r.client = deja || !client),
                        )
                        .tooltip(ui::tip(
                            "Client : une société pour qui vous avez déjà travaillé ; elle devient visible dans Cleis",
                        )),
                    ),
                )
                .child(fixe(L[3]).child(ressenti))
                .child(fixe(L[4]).child(Input::new(&l.projets)))
                .child(fixe(L[5]).child(Input::new(&l.dernier)))
                .child(fixe(130.).child(Input::new(&l.connue_de)))
                .child(div().flex_1().min_w_0().child(Input::new(&l.note)))
                .child(
                    clic(
                        ui::icon_button(SharedString::from(format!("rc-x-{i}")), t, "x", true),
                        cx,
                        move |this, _, _| {
                            if let Some(ui) = ouverte(this)
                                && i < ui.lignes.len()
                            {
                                ui.lignes.remove(i);
                            }
                        },
                    )
                    .tooltip(ui::tip("Ne pas garder cette ligne")),
                ),
        );
    }
    let n = ui.lignes.len();
    let action = if n > 1 {
        format!("Enregistrer {n} relations")
    } else {
        "Enregistrer".into()
    };
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(kit::faint(
            t,
            "Une case vide ou « ? » : pas dit, donc rien de noté.",
        ))
        .child(titres)
        .child(lignes)
        .children(ui.erreur.clone().map(|e| erreur_txt(t, e)))
        .child(pied(t, cx, &action, |this, _, cx| {
            this.enregistrer_recits(cx)
        }))
}
