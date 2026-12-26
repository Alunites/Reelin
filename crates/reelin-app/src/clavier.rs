//! Ce que font Annuler, Rétablir, Rechercher et Échap dans Reelin (`menu` y mène), et la durée
//! des messages.

use crate::app::{Onglet, ReelinApp};
use gpui_kit::{Context, Window};
use reelin_socle::app::Phase;
use std::time::Duration;

impl ReelinApp {
    /// Les fiches de cet onglet sont ouvertes : ni coffre fermé, ni verrou de l'organisation.
    pub fn ouvert(&self, o: Onglet, cx: &gpui_kit::App) -> bool {
        self.cleis.as_ref().is_some_and(|c| {
            use crate::connexion::{Etat, etat, verrouille};
            matches!(
                etat(self.lieu, c, cx),
                Etat::BacASable | Etat::Ouverte { .. }
            ) && !verrouille(c, o, cx)
        }) && self.onglet_permis(o, cx)
    }

    /// L'onglet montré est ouvert, sans Réglages ni fenêtre par-dessus.
    fn onglet_libre(&self, cx: &gpui_kit::App) -> bool {
        self.reglages.is_none() && self.dialogue.is_none() && self.ouvert(self.onglet, cx)
    }

    /// Annule ou refait le dernier changement de l'onglet montré.
    pub fn annuler(&mut self, refaire: bool, cx: &mut Context<Self>) {
        if !self.onglet_libre(cx) {
            return;
        }
        let Some(c) = self.cleis.clone() else { return };
        let fait = match self.onglet {
            Onglet::Dossiers => c.update(cx, |a, cx| a.billing_undo(refaire, cx)),
            Onglet::Contacts => c.update(cx, |a, cx| a.records_undo(refaire, cx)),
            Onglet::Prospection | Onglet::Journee => {
                self.garder_message(cx);
                self.ecrire(cx);
                let quand = crate::app::maintenant();
                match self.annulation.revenir(&mut self.base, refaire, quand) {
                    Ok(fait) => {
                        self.fermer_piste_disparue();
                        fait
                    }
                    Err(e) => {
                        self.toast = Some(e.to_string());
                        return;
                    }
                }
            }
            Onglet::Pilotage => return,
        };
        if !fait {
            self.toast = Some(
                if refaire {
                    "Rien à refaire"
                } else {
                    "Rien à annuler"
                }
                .into(),
            );
        }
    }

    /// Le curseur dans la recherche de l'onglet.
    pub fn vers_recherche(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.onglet_libre(cx) {
            return;
        }
        let case = match self.onglet {
            Onglet::Prospection => Some(self.recherche.clone()),
            Onglet::Contacts => self.cleis.as_ref().and_then(|c| match &c.read(cx).phase {
                Phase::Main(s) => s.contacts_ui.search.clone(),
                _ => None,
            }),
            _ => None,
        };
        if let Some(st) = case {
            st.update(cx, |s, cx| s.focus(window, cx));
        }
    }

    /// Ferme ce qui est au-dessus : menu, fenêtre. Rend si quelque chose l'était.
    pub fn echap(&mut self, cx: &mut Context<Self>) -> bool {
        let ferme = if self.calendrier.take().is_some()
            || self.menu_objectif.take().is_some()
            || self.choix_relations.menu.take().is_some()
            || self.palette.take().is_some()
            || self.pilotage.fermer()
        {
            true
        } else if self.menu_entreprise {
            self.menu_entreprise = false;
            true
        } else if self
            .cleis
            .clone()
            .is_some_and(|c| c.update(cx, |a, cx| a.close_top(cx)))
        {
            true
        } else {
            self.dialogue.take().is_some() || self.fermer_connexion()
        };
        if ferme {
            cx.notify();
        }
        ferme
    }

    /// Le message à montrer, de Reelin ou de la facturation. Il s'efface seul : après 4 secondes,
    /// 8 quand il est long à lire.
    pub fn message(&mut self, cx: &mut Context<Self>) -> Option<String> {
        let montre = self
            .toast
            .clone()
            .or_else(|| match &self.cleis.as_ref()?.read(cx).phase {
                Phase::Main(s) => s.toast.as_ref().map(ToString::to_string),
                _ => None,
            });
        if montre != self.toast_vu {
            self.toast_vu = montre.clone();
            if let Some(m) = montre.clone() {
                let duree = Duration::from_secs(if m.chars().count() > 60 { 8 } else { 4 });
                self.toast_fin = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(duree).await;
                    this.update(cx, |this, cx| {
                        if this.toast_vu.as_ref() == Some(&m) {
                            this.effacer_message(cx);
                        }
                    })
                    .ok();
                }));
            }
        }
        montre
    }

    pub fn effacer_message(&mut self, cx: &mut Context<Self>) {
        self.toast = None;
        self.toast_vu = None;
        if let Some(c) = self.cleis.clone() {
            c.update(cx, |a, _| {
                if let Some(s) = a.session() {
                    s.toast = None;
                }
            });
        }
        cx.notify();
    }
}
