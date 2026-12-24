//! Réglages › Sauvegarde : toute l'entreprise dans un fichier protégé par un mot de passe, et la
//! reprise d'un tel fichier (elle ajoute ce qui manque, sans rien remplacer).

use crate::app::{ReelinApp, maintenant};
use crate::archive;
use crate::kit;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Entity, Window, div, px};
use reelin_core::archive::{Archive, Reprise, Verification, reprise, verifier};
use reelin_socle::app::Phase;
use reelin_socle::theme::*;
use reelin_socle::ui::{self, BtnKind};
use std::path::PathBuf;

/// Un fichier plus gros n'est pas lu en mémoire.
const MAX: u64 = 2 << 30;

pub struct SauvegardeUi {
    mot: Entity<InputState>,
    encore: Entity<InputState>,
    /// L'archive choisie, et le mot de passe qui l'ouvre.
    fichier: Option<PathBuf>,
    ouvre: Entity<InputState>,
    lue: Option<Lue>,
    erreur: Option<String>,
    /// Ce qui est en cours (chiffrer, relire).
    occupe: Option<&'static str>,
}

struct Lue {
    entreprise: String,
    cree: i64,
    controle: Verification,
    reprise: Reprise,
}

/// Les sortes dont le nombre parle, dans l'ordre où elles s'affichent.
const COMPTES: [(&str, &str); 9] = [
    ("projet", "Dossiers"),
    ("bquote", "Devis"),
    ("binvoice", "Factures et avoirs"),
    ("bpurchase", "Achats et frais"),
    ("r.order", "Commandes"),
    ("contact", "Contacts"),
    ("r.lead", "Pistes"),
    ("r.activity", "Échanges"),
    ("r.brand", "Marques"),
];

impl ReelinApp {
    fn sauvegarde(&mut self, window: &mut Window, cx: &mut Context<Self>) -> &mut SauvegardeUi {
        if self.sauvegarde_ui.is_none() {
            let mut secret = |ph: &'static str| {
                cx.new(|cx| InputState::new(window, cx).masked(true).placeholder(ph))
            };
            self.sauvegarde_ui = Some(SauvegardeUi {
                mot: secret("Mot de passe, 12 caractères au moins"),
                encore: secret("Le même, encore une fois"),
                ouvre: secret("Mot de passe du fichier"),
                fichier: None,
                lue: None,
                erreur: None,
                occupe: None,
            });
        }
        self.sauvegarde_ui.as_mut().expect("posé au-dessus")
    }

    fn sauvegarde_erreur(&mut self, e: impl Into<String>, cx: &mut Context<Self>) {
        if let Some(u) = &mut self.sauvegarde_ui {
            u.erreur = Some(e.into());
            u.occupe = None;
        }
        cx.notify();
    }

    /// Les fiches de l'entreprise ouverte ; `complet` : avec les justificatifs.
    fn fiches_ouvertes(&self, complet: bool, cx: &gpui_kit::App) -> Option<Archive> {
        let c = self.cleis.as_ref()?.read(cx);
        let Phase::Main(s) = &c.phase else {
            return None;
        };
        let nom = s.org.as_ref().map(|o| o.m.name.clone());
        let nom = nom.unwrap_or_else(|| "Bac à sable".into());
        let quand = maintenant();
        Some(if complet {
            archive::exporter(s, &self.base, &nom, quand)
        } else {
            archive::toutes_les_fiches(s, &self.base, &nom, quand)
        })
    }

    fn sauvegarder(&mut self, cx: &mut Context<Self>) {
        let Some(u) = &mut self.sauvegarde_ui else {
            return;
        };
        u.erreur = None;
        let mot = u.mot.read(cx).value().to_string();
        if mot.chars().count() < 12 {
            return self.sauvegarde_erreur("Douze caractères au moins.", cx);
        }
        if mot != u.encore.read(cx).value().as_ref() {
            return self.sauvegarde_erreur("Les deux mots de passe sont différents.", cx);
        }
        if !self.facturation_admin(cx) || !self.peut_exporter("sauvegarde", cx) {
            return;
        }
        let jour = &self.aujourdhui;
        let rx = cx.prompt_for_new_path(
            &crate::export::telechargements(),
            Some(&format!("Reelin {jour}.reelin")),
        );
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(chemin))) = rx.await else {
                return;
            };
            let Ok(Some(a)) = this.update(cx, |this, cx| {
                if let Some(u) = &mut this.sauvegarde_ui {
                    u.occupe = Some("Sauvegarde en cours…");
                }
                cx.notify();
                this.fiches_ouvertes(true, cx)
            }) else {
                return;
            };
            let vers = chemin.clone();
            let r = cx
                .background_executor()
                .spawn(async move {
                    let octets = archive::chiffrer(&a, &mot)?;
                    std::fs::write(&vers, &octets).map_err(|e| e.to_string())?;
                    // Relue aussitôt : une sauvegarde qui ne s'ouvre pas n'en est pas une.
                    let relue = std::fs::read(&vers).map_err(|e| e.to_string())?;
                    let relue = archive::dechiffrer(&relue, &mot)?;
                    if relue != a {
                        return Err("Le fichier écrit ne se relit pas à l'identique.".to_owned());
                    }
                    Ok((a.fiches.len(), verifier(&a).fichiers_manquants.len()))
                })
                .await;
            let _ = this.update(cx, |this, cx| match r {
                Ok((n, manque)) => {
                    this.sauvegarde_ui = None;
                    let mut m = format!("{n} fiches sauvegardées et relues");
                    if manque > 0 {
                        m += &format!(
                            ", mais {manque} justificatif(s) ne sont pas encore arrivés sur ce poste"
                        );
                    }
                    this.toast = Some(m);
                    cx.notify();
                }
                Err(e) => this.sauvegarde_erreur(format!("Sauvegarde impossible : {e}"), cx),
            });
        })
        .detach();
    }

    fn choisir_archive(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choisir".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(chemins))) = rx.await {
                let _ = this.update(cx, |this, cx| {
                    if let Some(u) = &mut this.sauvegarde_ui {
                        u.fichier = chemins.into_iter().next();
                        u.lue = None;
                        u.erreur = None;
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Ouvre l'archive choisie et dit ce qu'elle ajouterait ; rien n'est encore écrit.
    fn lire_archive(&mut self, cx: &mut Context<Self>) {
        let Some(u) = &mut self.sauvegarde_ui else {
            return;
        };
        let Some(chemin) = u.fichier.clone() else {
            return;
        };
        let mot = u.ouvre.read(cx).value().to_string();
        u.occupe = Some("Lecture de l'archive…");
        u.erreur = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let r = cx
                .background_executor()
                .spawn(async move {
                    let taille = std::fs::metadata(&chemin).map_err(|e| e.to_string())?.len();
                    if taille > MAX {
                        return Err("Fichier trop gros.".to_owned());
                    }
                    archive::dechiffrer(&std::fs::read(&chemin).map_err(|e| e.to_string())?, &mot)
                })
                .await;
            let _ = this.update(cx, |this, cx| match r {
                Ok(a) => this.montrer_archive(&a, cx),
                Err(e) => this.sauvegarde_erreur(e, cx),
            });
        })
        .detach();
    }

    pub fn montrer_archive(&mut self, a: &Archive, cx: &mut Context<Self>) {
        let Some(ici) = self.fiches_ouvertes(false, cx) else {
            return;
        };
        let a = &match self.session(cx) {
            Some(s) => reelin_core::archive::renouveler(a.clone(), &s.billing.effaces),
            None => return,
        };
        if let Some(u) = &mut self.sauvegarde_ui {
            u.occupe = None;
            u.lue = Some(Lue {
                entreprise: a.entreprise.clone(),
                cree: a.cree,
                controle: verifier(a),
                reprise: reprise(a, &ici),
            });
        }
        cx.notify();
    }

    fn reprendre_archive(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.facturation_admin(cx) {
            return;
        }
        let (Some(c), Some(l)) = (
            self.cleis.clone(),
            self.sauvegarde_ui.as_mut().and_then(|u| u.lue.take()),
        ) else {
            return;
        };
        // Ce qui attendait ici est écrit d'abord.
        self.ecrire(cx);
        let r = c.update(cx, |c, cx| c.reelin_reprendre(&l.reprise, window, cx));
        match r {
            Ok(fait) => {
                let n = fait.fiches + archive::reprendre_base(&mut self.base, &l.reprise);
                self.ecrire(cx);
                self.empreinte_devis = Default::default();
                self.sauvegarde_ui = None;
                self.toast = Some(if fait.refuses.is_empty() {
                    format!("{n} fiches ajoutées, {} fichiers", fait.fichiers)
                } else {
                    format!(
                        "{n} fiches ajoutées ; {} non reprises : {}",
                        fait.refuses.len(),
                        fait.refuses[..fait.refuses.len().min(3)].join(", ")
                    )
                });
            }
            Err(e) => {
                if let Some(u) = &mut self.sauvegarde_ui {
                    u.lue = Some(l);
                }
                self.sauvegarde_erreur(e, cx);
            }
        }
        cx.notify();
    }
}

pub fn page(
    app: &mut ReelinApp,
    t: &Tokens,
    window: &mut Window,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let page = div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(ui::page_heading(super::reglages::SAUVEGARDE));
    if !app.facturation_admin(cx) {
        return page.child(ui::section(t).child(kit::faint(
            t,
            "Réservé aux administrateurs de l'organisation.",
        )));
    }
    let u = app.sauvegarde(window, cx);
    let secret = |e: &Entity<InputState>| Input::new(e).w(px(280.));
    let bouton =
        |id: &'static str, kind, texte: &'static str| crate::app::bouton(id, t, kind, texte);
    let libre = u.occupe.is_none();
    page.child(
        ui::section(t)
            .child(ui::section_title(t, "Tout garder dans un fichier"))
            .child(kit::faint(
                t,
                "Dossiers, devis, factures, achats et justificatifs, contacts, prospection et réglages. Le mot de passe protège le fichier : perdu, il ne se retrouve pas.",
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(12.))
                    .child(secret(&u.mot))
                    .child(secret(&u.encore))
                    .when(libre, |d| {
                        d.child(kit::clic(
                            bouton("sv-garder", BtnKind::Primary, "Sauvegarder…"),
                            cx,
                            |this, _, cx| this.sauvegarder(cx),
                        ))
                    }),
            ),
    )
    .child(reprendre(u, t, cx))
    .children(u.occupe.map(|o| kit::faint(t, o)))
    .children(
        u.erreur
            .clone()
            .map(|e| div().text_color(t.danger_text).child(e)),
    )
}

fn reprendre(u: &SauvegardeUi, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let mut s = ui::section(t)
        .child(ui::section_title(t, "Reprendre une sauvegarde"))
        .child(kit::faint(
            t,
            "Ajoute à l'entreprise ouverte ce qui lui manque. Ce qui existe déjà ne change pas.",
        ));
    let nom = u
        .fichier
        .as_ref()
        .and_then(|f| f.file_name())
        .map(|n| n.to_string_lossy().into_owned());
    if let Some(l) = &u.lue {
        return s.child(resume(l, t, cx));
    }
    let choisi = nom.is_some();
    s = s.child(
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(kit::clic(
                crate::app::bouton("sv-choisir", t, BtnKind::Default, "Choisir le fichier…"),
                cx,
                |this, _, cx| this.choisir_archive(cx),
            ))
            .children(nom),
    );
    s.when(choisi, |s| {
        s.child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(Input::new(&u.ouvre).w(px(280.)))
                .when(u.occupe.is_none(), |d| {
                    d.child(kit::clic(
                        crate::app::bouton("sv-lire", t, BtnKind::Primary, "Ouvrir"),
                        cx,
                        |this, _, cx| this.lire_archive(cx),
                    ))
                }),
        )
    })
}

/// Ce que l'archive ajouterait, avant de l'ajouter.
fn resume(l: &Lue, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let r = &l.reprise;
    let jour = crate::app::date_fr(&reelin_core::rules::jour_de(l.cree));
    let mut d = div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(format!("{}, sauvegardée le {jour}", l.entreprise));
    for (sorte, nom) in COMPTES {
        let n = r.fiches.iter().filter(|f| f.sorte == sorte).count();
        if n > 0 {
            d = d.child(
                div()
                    .flex()
                    .justify_between()
                    .max_w(px(280.))
                    .child(nom)
                    .child(n.to_string()),
            );
        }
    }
    if r.deja > 0 {
        d = d.child(kit::faint(
            t,
            format!("{} fiches déjà là, laissées telles quelles", r.deja),
        ));
    }
    let c = &l.controle;
    let mut soucis = vec![];
    if !c.fichiers_abimes.is_empty() {
        soucis.push(format!(
            "Fichiers abîmés : {}",
            c.fichiers_abimes.join(", ")
        ));
    }
    if !c.fichiers_manquants.is_empty() {
        soucis.push(format!(
            "{} justificatifs absents de la sauvegarde",
            c.fichiers_manquants.len()
        ));
    }
    if !c.liens_casses.is_empty() {
        soucis.push(format!(
            "{} fiches citent une fiche effacée depuis",
            c.liens_casses.len()
        ));
    }
    let bloque = !r.numeros_pris.is_empty();
    if bloque {
        soucis.push(format!(
            "Numéros déjà pris ici par d'autres fiches : {}. Cette sauvegarde vient d'une autre entreprise, elle se reprend dans une entreprise vide.",
            r.numeros_pris[..r.numeros_pris.len().min(4)].join(", ")
        ));
    }
    for x in soucis {
        d = d.child(div().text_color(t.warning_text).child(x));
    }
    let vide = r.fiches.is_empty();
    d.when(vide, |d| {
        d.child(kit::faint(t, "Rien à ajouter : tout est déjà là."))
    })
    .child(
        div()
            .flex()
            .gap(px(8.))
            .pt(px(6.))
            .child(kit::clic(
                crate::app::bouton("sv-annuler", t, BtnKind::Default, "Annuler"),
                cx,
                |this, _, _| this.sauvegarde_ui = None,
            ))
            .when(!vide && !bloque, |d| {
                d.child(kit::clic(
                    crate::app::bouton("sv-ajouter", t, BtnKind::Primary, "Ajouter ces fiches"),
                    cx,
                    |this, w, cx| this.reprendre_archive(w, cx),
                ))
            }),
    )
}
