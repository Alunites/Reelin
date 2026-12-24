//! Pilotage › Exports (L-15) : dossiers, devis, factures, achats ou temps, filtrés, avec les
//! colonnes voulues, en Excel ou CSV ; un réglage se garde en modèle pour toute l'équipe.

use crate::app::{ReelinApp, bouton, maintenant};
use crate::export_facturation::{calculer, choisir_et_exporter, pluriel};
use crate::kit::{self, clic};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Entity, div, px};
use reelin_core::export::{Cellule, Contenu, Modele, Periode, Tableau};
use reelin_socle::app::Phase;
use reelin_socle::theme::*;
use reelin_socle::ui::{self, BtnKind, W_MEDIUM};

/// L'état de l'écran : le modèle en cours, enregistré ou non.
pub struct Exports {
    pub ouvert: bool,
    pub modele: Modele,
    pub nom: Entity<InputState>,
}

/// Lignes montrées dans l'aperçu.
const APERCU: usize = 12;

/// Coche ou décoche une valeur d'un filtre ; vide veut dire « toutes ».
fn basculer(v: &mut Vec<String>, cle: &str) {
    match v.iter().position(|x| x == cle) {
        Some(i) => {
            v.remove(i);
        }
        None => v.push(cle.to_owned()),
    }
}

/// Coche ou décoche une colonne ; toutes le sont quand la liste est vide, et il en reste une.
fn basculer_colonne(m: &mut Modele, cle: &str) {
    let toutes = m.contenu.colonnes();
    if m.colonnes.is_empty() {
        m.colonnes = toutes.iter().map(|(c, _)| (*c).to_owned()).collect();
    }
    basculer(&mut m.colonnes, cle);
    if m.colonnes.is_empty() {
        m.colonnes.push(cle.to_owned());
    } else if m.colonnes.len() == toutes.len() {
        m.colonnes.clear();
    }
}

fn rangee(t: &Tokens, titre: &str) -> Div {
    div().flex().items_start().gap(px(10.)).child(
        div()
            .flex_none()
            .w(px(90.))
            .pt(px(4.))
            .text_size(TEXT_SM)
            .text_color(t.text_muted)
            .child(titre.to_owned()),
    )
}

fn choix() -> Div {
    div().flex_1().min_w_0().flex().flex_wrap().gap(px(6.))
}

pub fn centre(app: &mut ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let m = app.exports.modele.clone();
    let tab = match app.cleis.as_ref().map(|c| &c.read(cx).phase) {
        Some(Phase::Main(s)) => calculer(s, &app.base, &m),
        _ => Tableau::default(),
    };
    let n = tab.lignes.len();

    // Les modèles de l'équipe, puis « Nouveau ».
    let mut modeles: Vec<&Modele> = app.base.modeles.values().collect();
    modeles.sort_by_key(|x| x.nom.to_lowercase());
    let mut liste = choix();
    for x in modeles {
        let x = x.clone();
        liste = liste.child(clic(
            kit::pastille(format!("ex-m-{}", x.id), t, m.id == x.id, x.nom.clone()),
            cx,
            move |this, window, cx| {
                let nom = x.nom.clone();
                this.exports.modele = x.clone();
                this.exports
                    .nom
                    .update(cx, |i, cx| i.set_value(nom, window, cx));
            },
        ));
    }
    liste = liste.child(clic(
        kit::pastille("ex-nouveau".into(), t, m.id.is_empty(), "Nouveau"),
        cx,
        |this, window, cx| {
            this.exports.modele = Modele::default();
            this.exports
                .nom
                .update(cx, |i, cx| i.set_value("", window, cx));
        },
    ));

    let mut contenus = choix();
    let permis = |c: &Contenu| {
        app.session(cx)
            .is_some_and(|s| crate::export_facturation::permis(s, *c))
    };
    let ouverts: Vec<_> = Contenu::TOUS.into_iter().filter(permis).collect();
    for c in ouverts {
        contenus = contenus.child(clic(
            kit::pastille(format!("ex-c-{c:?}"), t, m.contenu == c, c.nom()),
            cx,
            move |this, _, _| {
                let m = &mut this.exports.modele;
                if m.contenu != c {
                    // Les colonnes et les états ne sont pas les mêmes d'un contenu à l'autre.
                    m.contenu = c;
                    m.colonnes.clear();
                    m.etats.clear();
                }
            },
        ));
    }
    let mut periodes = choix();
    for p in Periode::TOUTES {
        periodes = periodes.child(clic(
            kit::pastille(format!("ex-p-{p:?}"), t, m.periode == p, p.nom()),
            cx,
            move |this, _, _| this.exports.modele.periode = p,
        ));
    }
    let mut etats = choix().child(clic(
        kit::pastille("ex-e-tous".into(), t, m.etats.is_empty(), "Tous"),
        cx,
        |this, _, _| this.exports.modele.etats.clear(),
    ));
    for e in m.contenu.etats() {
        etats = etats.child(clic(
            kit::pastille(format!("ex-e-{e}"), t, m.etats.iter().any(|x| x == e), e),
            cx,
            move |this, _, _| basculer(&mut this.exports.modele.etats, e),
        ));
    }
    let mut marques = choix().child(clic(
        kit::pastille("ex-b-toutes".into(), t, m.marques.is_empty(), "Toutes"),
        cx,
        |this, _, _| this.exports.modele.marques.clear(),
    ));
    for x in app.base.marques.values() {
        let id = x.id.clone();
        marques = marques.child(clic(
            kit::pastille(
                format!("ex-b-{id}"),
                t,
                m.marques.contains(&id),
                x.nom.clone(),
            ),
            cx,
            move |this, _, _| basculer(&mut this.exports.modele.marques, &id),
        ));
    }
    let mut colonnes = choix();
    for (c, titre) in m.contenu.colonnes() {
        let on = m.colonnes.is_empty() || m.colonnes.iter().any(|x| x == c);
        colonnes = colonnes.child(clic(
            kit::pastille(format!("ex-k-{c}"), t, on, *titre),
            cx,
            move |this, _, _| basculer_colonne(&mut this.exports.modele, c),
        ));
    }
    let mut format = choix().items_center();
    for (csv, nom) in [(false, "Excel"), (true, "CSV")] {
        format = format.child(clic(
            kit::pastille(format!("ex-f-{nom}"), t, m.csv == csv, nom),
            cx,
            move |this, _, _| this.exports.modele.csv = csv,
        ));
    }
    if m.contenu == Contenu::Achats {
        format = format
            .child(div().w(px(12.)))
            .child(clic(
                ui::switch("ex-justif", t, m.justificatifs),
                cx,
                |this, _, _| this.exports.modele.justificatifs = !this.exports.modele.justificatifs,
            ))
            .child("Joindre les justificatifs")
            .child(kit::faint(t, "dans un dossier à côté du fichier"));
    }

    let reglages = kit::bloc(t)
        .child(rangee(t, "Modèle").child(liste))
        .child(div().h(px(1.)).bg(t.line))
        .child(rangee(t, "Contenu").child(contenus))
        .child(rangee(t, "Période").child(periodes))
        .child(rangee(t, "États").child(etats))
        .when(!app.base.marques.is_empty(), |d| {
            d.child(rangee(t, "Marques").child(marques))
        })
        .child(rangee(t, "Colonnes").child(colonnes))
        .child(rangee(t, "Fichier").child(format))
        .child(div().h(px(1.)).bg(t.line))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().w(px(260.)).child(Input::new(&app.exports.nom)))
                .child(clic(
                    bouton(
                        "ex-garder",
                        t,
                        BtnKind::Default,
                        if m.id.is_empty() {
                            "Garder comme modèle"
                        } else {
                            "Enregistrer le modèle"
                        },
                    ),
                    cx,
                    |this, _, cx| this.garder_modele(cx),
                ))
                .when(!m.id.is_empty(), |d| {
                    d.child(clic(
                        bouton("ex-suppr", t, BtnKind::Ghost, "Supprimer le modèle"),
                        cx,
                        |this, window, cx| {
                            let id = std::mem::take(&mut this.exports.modele).id;
                            this.base.supprimer_modele(&id);
                            this.exports
                                .nom
                                .update(cx, |i, cx| i.set_value("", window, cx));
                        },
                    ))
                })
                .child(div().flex_1())
                .child(kit::faint(t, format!("{n} ligne{}", pluriel(n))))
                .child(clic(
                    bouton("ex-exporter", t, BtnKind::Primary, "Exporter"),
                    cx,
                    |this, _, cx| choisir_et_exporter(this, cx),
                )),
        );

    let entete = kit::entete(t, "Exports").child(kit::faint(
        t,
        "Pour la comptabilité, un tableau de suivi ou un partage",
    ));
    super::objectifs::page(
        "exports",
        entete,
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(reglages)
            .child(apercu(t, &tab)),
    )
}

/// Les premières lignes, telles qu'elles seront dans le fichier.
fn apercu(t: &Tokens, tab: &Tableau) -> Div {
    let n = tab.lignes.len();
    if n == 0 {
        return kit::bloc(t).child(kit::faint(t, "Rien à exporter avec ces filtres."));
    }
    let case = |texte: String, droite: bool| {
        div()
            .flex_none()
            .w(px(130.))
            .px(px(8.))
            .truncate()
            .when(droite, |d| d.flex().justify_end())
            .child(texte)
    };
    let a_droite: Vec<bool> = (0..tab.titres.len())
        .map(|i| {
            tab.lignes
                .iter()
                .any(|l| matches!(l[i], Cellule::Montant(_) | Cellule::Nombre(_)))
        })
        .collect();
    let mut table = div().flex().flex_col().text_size(TEXT_SM).child(
        div()
            .flex()
            .items_center()
            .h(px(30.))
            .border_b_1()
            .border_color(t.line)
            .font_weight(W_MEDIUM)
            .text_color(t.text_muted)
            .children(
                tab.titres
                    .iter()
                    .zip(&a_droite)
                    .map(|(x, d)| case((*x).to_owned(), *d)),
            ),
    );
    for l in tab.lignes.iter().take(APERCU) {
        table = table.child(
            div()
                .flex()
                .items_center()
                .h(px(28.))
                .border_b_1()
                .border_color(t.line)
                .children(l.iter().zip(&a_droite).map(|(c, d)| case(c.en_texte(), *d))),
        );
    }
    kit::bloc(t)
        .child(
            div()
                .id("ex-apercu")
                .w_full()
                .overflow_x_scroll()
                .child(table),
        )
        .when(n > APERCU, |d| {
            d.child(kit::faint(
                t,
                format!(
                    "et {} autre{} dans le fichier",
                    n - APERCU,
                    pluriel(n - APERCU)
                ),
            ))
        })
}

impl ReelinApp {
    /// Enregistre le modèle en cours sous le nom écrit.
    fn garder_modele(&mut self, cx: &mut Context<Self>) {
        let nom = self.exports.nom.read(cx).value().trim().to_string();
        if nom.is_empty() {
            self.toast = Some("Nommez ce modèle pour le garder".into());
            return;
        }
        let m = &mut self.exports.modele;
        m.nom = nom;
        if m.id.is_empty() {
            m.id = reelin_core::new_id();
            m.cree = maintenant();
        }
        self.base
            .enregistrer_modele(self.exports.modele.clone(), maintenant());
        self.toast = Some("Modèle gardé, visible par toute l'équipe".into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colonnes_au_choix() {
        let mut m = Modele::default();
        let n = m.contenu.colonnes().len();
        basculer_colonne(&mut m, "nom");
        assert_eq!(m.colonnes.len(), n - 1);
        basculer_colonne(&mut m, "nom");
        assert!(m.colonnes.is_empty(), "toutes de nouveau");
        m.colonnes = vec!["nom".into()];
        basculer_colonne(&mut m, "nom");
        assert_eq!(m.colonnes, ["nom"], "il en reste une");
    }
}
