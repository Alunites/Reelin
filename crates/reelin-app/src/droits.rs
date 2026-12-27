//! Les droits de la personne connectée dans l'app (`reelin_core::droits`), donnés au socle, et
//! l'essai d'un profil par un administrateur.

use crate::app::{Onglet, ReelinApp, maintenant};
use cleis_core::PageId;
use gpui_kit::Context;
use reelin_core::droits::{Droit, Profils};
use reelin_socle::billing as b;

impl ReelinApp {
    pub fn droit(&self, d: Droit, cx: &gpui_kit::App) -> bool {
        self.session(cx).is_some_and(|s| b::peut(s, d))
    }

    /// Ce que la personne voit, quand ce n'est pas toute l'entreprise. Le dossier dont elle est
    /// responsable en fait toujours partie.
    fn perimetre(&self, cx: &gpui_kit::App) -> Option<std::collections::BTreeSet<PageId>> {
        if self.essai_profil.is_some() || self.vrai_admin(cx) {
            return None;
        }
        self.base.profils.perimetre(self.base.qui())?;
        let s = self.session(cx)?;
        let moi = b::me(s);
        Some(
            b::projects_et_doublons(s)
                .iter()
                .filter(|p| {
                    self.base.dossier_permis(&p.page.to_string())
                        || moi.is_some() && b::lead_of(s, p) == moi
                })
                .map(|p| p.page)
                .collect(),
        )
    }

    /// Un dossier que la personne peut voir.
    pub fn dossier_vu(&self, page: &str, cx: &gpui_kit::App) -> bool {
        self.session(cx).is_some_and(|s| {
            b::permis_ici(
                s,
                crate::clients::page(page).map(reelin_socle::billing::VersReelin::r),
            )
        })
    }

    /// Un dossier de cette marque (`None` : sans marque) sortirait de ce que la personne voit.
    pub fn marque_hors_perimetre(&self, marque: Option<&String>, cx: &gpui_kit::App) -> bool {
        self.session(cx).is_some_and(b::limite)
            && !self
                .base
                .profils
                .perimetre(self.base.qui())
                .is_some_and(|p| marque.is_some_and(|m| p.marques.contains(m)))
    }

    /// Les droits du profil essayé, sinon les siens ; et la signature de ses e-mails.
    pub(crate) fn droits_pour_socle(&mut self, cx: &mut Context<Self>) {
        let droits = match self.profil_essaye() {
            Some(p) => p.droits.clone(),
            None => self.base.mes_droits(self.vrai_admin(cx)),
        };
        let perimetre = self.perimetre(cx);
        let signature = self.base.mes_choix().signature;
        let en_test = self.en_test(cx);
        let Some(c) = &self.cleis else { return };
        // Écrire à chaque dessin ferait dessiner sans fin.
        let pareil = self.session(cx).is_none_or(|s| {
            s.billing.ui.droits.as_ref() == Some(&droits)
                && s.billing.ui.perimetre == perimetre
                && s.billing.ui.signature == signature
                && s.billing.ui.en_test == en_test
        });
        if !pareil {
            c.update(cx, |a, _| {
                if let Some(s) = a.session() {
                    s.billing.ui.droits = Some(droits);
                    s.billing.ui.perimetre = perimetre;
                    s.billing.memo = Default::default();
                    s.billing.ui.signature = signature;
                    s.billing.ui.en_test = en_test;
                }
            });
        }
        if !self.onglet_permis(self.onglet, cx) {
            self.onglet = Onglet::Journee;
        }
    }

    /// Une vraie organisation pas encore mise en service (D-59).
    pub fn en_test(&self, cx: &gpui_kit::App) -> bool {
        self.lieu == crate::entreprise::Lieu::Reel
            && !self.en_essai()
            && self.base.reglages.en_service == 0
            && self.session(cx).is_some_and(|s| s.org.is_some())
    }

    /// Met l'organisation en service, ou la remet en test ; un administrateur seulement.
    pub fn mettre_en_service(&mut self, oui: bool, cx: &mut Context<Self>) {
        if !self.facturation_admin(cx) {
            return;
        }
        let quand = maintenant();
        let mut r = self.base.reglages.clone();
        r.en_service = if oui { quand } else { 0 };
        self.base.enregistrer_reglages(r, quand);
        self.ecrire(cx);
        self.droits_pour_socle(cx);
    }

    pub fn profil_essaye(&self) -> Option<&reelin_core::droits::Profil> {
        let id = self.essai_profil.as_ref()?;
        self.base.profils.profils.iter().find(|p| p.id == *id)
    }

    /// Montre Reelin comme ce profil le voit, sur ce poste, jusqu'à « Revenir ».
    pub fn essayer_profil(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        if id.is_none() || self.vrai_admin(cx) {
            self.essai_profil = id;
            self.reglages = None;
            self.droits_pour_socle(cx);
        }
    }

    /// Administrateur de l'organisation, quel que soit le profil essayé.
    pub fn vrai_admin(&self, cx: &gpui_kit::App) -> bool {
        self.session(cx).is_some_and(b::is_admin)
    }

    /// Administrateur, et pas en train d'essayer un autre profil.
    pub fn facturation_admin(&self, cx: &gpui_kit::App) -> bool {
        self.essai_profil.is_none() && self.vrai_admin(cx)
    }

    /// Un onglet que le profil ne donne pas n'est pas montré.
    pub fn onglet_permis(&self, o: Onglet, cx: &gpui_kit::App) -> bool {
        match o {
            Onglet::Journee | Onglet::Contacts => true,
            Onglet::Prospection => self.droit(Droit::Prospection, cx),
            Onglet::Dossiers => self.droit(Droit::VoirDossiers, cx),
            Onglet::Pilotage => self.droit(Droit::Pilotage, cx),
        }
    }

    /// La piste d'un autre ne se voit qu'avec le droit ; celle de personne est à tous.
    pub fn piste_permise(&self, l: &reelin_core::Piste, cx: &gpui_kit::App) -> bool {
        l.responsable.is_empty()
            || self
                .base
                .qui()
                .est(&l.responsable, l.responsable_id.as_deref())
            || self.droit(Droit::PistesDesAutres, cx)
    }

    pub fn regler_profils(&mut self, f: impl FnOnce(&mut Profils), cx: &mut Context<Self>) {
        let admin = self.facturation_admin(cx);
        let r = self.base.regler_profils(admin, f, maintenant());
        self.apres(r, cx);
    }
}
