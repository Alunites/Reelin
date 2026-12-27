//! Ce qui relie la facturation et les fiches de Reelin : une société devient cliente à son devis
//! signé (L-25), l'étape d'un dossier avance avec lui, et ce que les écrans du socle demandent
//! (`Demande`) se fait ici.

use crate::app::{Dialogue, Onglet, ReelinApp, maintenant};
use crate::screens::connexions::Service;
use cleis_core::ContactId;
use gpui_kit::{Context, Window};
use reelin_core::facturation::QuoteStatus;
use reelin_core::historique::{self, Lien};
use reelin_core::rules::{date_courte, jours};
use reelin_socle::app::{Phase, Session};
use reelin_socle::billing as b;
use reelin_socle::reelin::{DOSSIER_PROSPECTION, Demande, LigneSuivi, Suite, SuiviContact};
use reelin_socle::screens::billing::View;
use std::collections::HashMap;

/// Ce qui, changé, peut faire un client de plus ou avancer un dossier.
pub fn empreinte(s: &Session) -> [i64; 5] {
    let q = b::quotes(s);
    // Les dates sont à la seconde : les devis signés se comptent aussi.
    let signes = q.iter().filter(|q| q.status == QuoteStatus::Signed).count();
    let termines = b::projects(s).iter().filter(|p| p.done).count();
    [
        q.len() as i64,
        q.iter().map(|q| q.updated).sum(),
        signes as i64,
        termines as i64,
        s.billing
            .projects
            .iter()
            .filter(|p| p.fusion.is_some())
            .count() as i64,
    ]
}

/// Un identifiant de page ou de contact, tel que les fiches de Reelin le gardent.
pub fn page(id: &str) -> Option<cleis_core::PageId> {
    id.parse::<uuid::Uuid>().ok().map(cleis_core::PageId)
}

impl ReelinApp {
    pub fn session<'a>(&self, cx: &'a gpui_kit::App) -> Option<&'a Session> {
        match &self.cleis.as_ref()?.read(cx).phase {
            Phase::Main(s) => Some(s),
            _ => None,
        }
    }

    /// Un devis signé rend sa société cliente et fait avancer son dossier. Ce n'est pas un geste
    /// de la personne : Cmd+Z ne le défait pas.
    pub fn suivre_facturation(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.cleis.clone().filter(|_| self.charge) else {
            return;
        };
        let Phase::Main(s) = &c.read(cx).phase else {
            return;
        };
        let e = empreinte(s);
        if e == self.empreinte_devis {
            return;
        }
        self.empreinte_devis = e;
        self.ecrire(cx);
        let Phase::Main(s) = &c.read(cx).phase else {
            return;
        };
        let base = &self.base;
        let mut clientes = vec![];
        let mut signes = vec![];
        for q in b::quotes(s)
            .into_iter()
            .filter(|q| q.status == QuoteStatus::Signed)
        {
            let dossier = q.project.map(|p| p.to_string());
            let contact = q.client.contact.map(|c| c.to_string());
            clientes.extend(
                contact
                    .and_then(|c| match base.personnes.get(&c) {
                        Some(p) => p.societe.clone(),
                        None => Some(c),
                    })
                    .or_else(|| base.dossiers.get(dossier.as_ref()?)?.societe.clone()),
            );
            signes.extend(dossier);
        }
        let termines: Vec<String> = b::projects(s)
            .into_iter()
            .filter(|p| p.done)
            .map(|p| p.page.to_string())
            .collect();
        // Les pistes d'un doublon suivent dans le dossier gardé (D-05).
        let doublons = (b::fusions(s).into_iter())
            .map(|(de, vers)| (de.to_string(), vers.to_string()))
            .collect();
        // Marquée cliente dans l'onglet Contacts, mais encore rangée avec les prospects.
        let prospection = s
            .spaces
            .iter()
            .find(|sp| sp.for_contacts && sp.name == DOSSIER_PROSPECTION)
            .map(|sp| sp.id);
        let a_ranger: Vec<String> = s
            .contacts
            .iter()
            .filter(|c| Some(c.space) == prospection)
            .map(|c| c.id.to_string())
            .filter(|id| base.societes.get(id).is_some_and(|x| x.client))
            .collect();
        let quand = maintenant();
        self.base.devenir_clientes(&clientes, quand);
        self.base.suivre_etapes(&signes, &termines, quand);
        self.base.doublons = doublons;
        c.update(cx, |a, _| {
            if let Some(s) = a.session() {
                b::rattacher(s);
            }
        });
        for id in a_ranger {
            if let Some(so) = self.base.societes.get(&id).cloned() {
                let r = self.base.enregistrer_societe(so, quand).map(|_| ());
                self.apres(r, cx);
            }
        }
        self.annulation.suivre(&self.base);
        cx.notify();
    }

    /// Ce qu'un écran du socle vient de demander.
    pub fn faire(&mut self, d: Demande, window: &mut Window, cx: &mut Context<Self>) {
        match d {
            Demande::NouveauDossier => self.dialogue_nouveau_dossier(None, window, cx),
            Demande::Habillage => {
                self.ouvrir_page_reglages(crate::screens::reglages::HABILLAGE, window, cx)
            }
            Demande::Profils => {
                self.ouvrir_page_reglages(crate::screens::reglages::DROITS, window, cx)
            }
            Demande::BoitePartagee => self.ouvrir_connexion(Service::Boite, window, cx),
            Demande::Plateforme => self.ouvrir_connexion(Service::Factures, window, cx),
            Demande::Marque(page, nom) => {
                self.changer_marque_dossier(&page.to_string(), nom.as_deref(), cx)
            }
            Demande::Suite(page) => self.dialogue_suite(&page.to_string(), window, cx),
            Demande::Piste(id) => {
                self.montrer(crate::app::FiltrePistes::Toutes, cx);
                self.onglet = Onglet::Prospection;
                self.ouvrir_piste(&id, window, cx);
            }
            Demande::Dossier(page) => self.voir_liste(View::Project(page), cx),
            Demande::Devis(id) => self.voir_liste(View::Quote(id), cx),
            Demande::Facture(id) => {
                self.voir_liste(View::Invoices, cx);
                if let Some(c) = self.cleis.clone() {
                    c.update(cx, |a, _| {
                        if let Some(s) = a.session() {
                            s.billing.ui.invoice = Some(id);
                        }
                    });
                }
            }
            Demande::MarquerClient(id) => {
                let id = id.to_string();
                if self
                    .base
                    .devenir_clientes(std::slice::from_ref(&id), maintenant())
                    > 0
                {
                    let nom = self.base.nom_societe(Some(&id));
                    self.toast = Some(format!("{nom} est cliente"));
                }
            }
            Demande::Exclure(id) => self.dialogue_exclure(&id.to_string(), window, cx),
            Demande::Reprendre(id) => {
                let r = self.base.reprendre_societe(&id.to_string(), maintenant());
                self.apres(r, cx);
            }
            Demande::ExporterDonnees(id) => self.exporter_personne(&id.to_string(), cx),
            Demande::EffacerDonnees(id) => {
                self.dialogue = Some(Dialogue::Effacer(vec![id.to_string()]))
            }
        }
        cx.notify();
    }

    /// Où en est chaque dossier, pour la page du dossier.
    pub fn suites(&self) -> HashMap<String, Suite> {
        self.base
            .dossiers
            .values()
            .map(|d| {
                let date = d
                    .echeance
                    .as_deref()
                    .filter(|e| jours(e).is_some())
                    .map(|e| date_courte(e, self.annee));
                let action = [Some(d.action.trim().to_owned()), date]
                    .into_iter()
                    .flatten()
                    .filter(|x| !x.is_empty())
                    .collect::<Vec<_>>()
                    .join(", ");
                let retard = d
                    .echeance
                    .as_deref()
                    .is_some_and(|e| e < self.aujourdhui.as_str());
                (
                    d.id.clone(),
                    Suite {
                        etape: d.etape.libelle().into(),
                        action,
                        retard,
                    },
                )
            })
            .collect()
    }

    /// Ce qui s'est passé avec une personne ou une société, selon ce que l'on peut voir.
    pub fn lignes_suivi(&self, cle: &str, max: usize, cx: &gpui_kit::App) -> Vec<LigneSuivi> {
        let Some(s) = self.session(cx) else {
            return vec![];
        };
        // La prospection a son verrou : ce qui en vient ne se montre pas par un autre onglet.
        let ouverte = self.ouvert(Onglet::Prospection, cx);
        let compta = self.ouvert(Onglet::Dossiers, cx);
        let (devis, factures) = if compta {
            (b::quotes(s), b::invoices(s))
        } else {
            (vec![], vec![])
        };
        historique::de(&self.base, cle, devis, factures)
            .into_iter()
            .filter(|e| match &e.lien {
                Some(Lien::Piste(id)) => {
                    ouverte && (self.base.pistes.get(id)).is_some_and(|l| self.piste_permise(l, cx))
                }
                _ => true,
            })
            .take(max)
            .map(|e| LigneSuivi {
                date: date_courte(&e.date, self.annee),
                texte: e.texte,
                detail: e.detail,
                montant: e.montant.map(|m| b::whole(m, "EUR")).unwrap_or_default(),
                lien: e.lien.and_then(|l| {
                    Some(match l {
                        Lien::Piste(id) => Demande::Piste(id),
                        Lien::Dossier(id) => Demande::Dossier(page(&id)?),
                        Lien::Devis(id) => Demande::Devis(id),
                        Lien::Facture(id) => Demande::Facture(id),
                    })
                }),
            })
            .collect()
    }

    /// Ce que l'onglet Historique du contact ouvert montre (C7).
    pub fn suivi_contact(&self, cx: &gpui_kit::App) -> SuiviContact {
        let Some(s) = self.session(cx) else {
            return SuiviContact::default();
        };
        let Some(id) = s.selected_contact else {
            return SuiviContact::default();
        };
        let cle = id.to_string();
        let ouverte = self.ouvert(Onglet::Prospection, cx);
        let lignes = self.lignes_suivi(&cle, 100, cx);
        let societe = self.base.societes.get(&cle).map(|x| {
            let raison = x.exclue.as_ref().map(|e| {
                let ou = if e.marques.is_empty() {
                    "Exclue de la prospection".to_owned()
                } else {
                    let m: Vec<String> =
                        e.marques.iter().map(|m| self.base.nom_marque(m)).collect();
                    format!("Exclue de la prospection pour {}", m.join(", "))
                };
                [ou, e.raison.clone(), e.par.clone()]
                    .into_iter()
                    .filter(|x| !x.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ")
            });
            (x.client, raison)
        });
        SuiviContact {
            contact: Some(id),
            lignes,
            societe: societe.filter(|_| ouverte),
            personne: ouverte && self.base.personnes.contains_key(&cle),
        }
    }

    /// Remet à une personne ce que Reelin sait d'elle.
    fn exporter_personne(&mut self, id: &str, cx: &mut Context<Self>) {
        let texte = match self.base.donnees_personne(id) {
            Ok(t) => t,
            Err(e) => {
                self.toast = Some(e.to_string());
                return;
            }
        };
        if !self.peut_exporter("données d'une personne", cx) {
            return;
        }
        let nom = format!(
            "{}.txt",
            self.base.nom_personne(id).replace(['/', ':'], "-")
        );
        let rx = cx.prompt_for_new_path(&crate::export::telechargements(), Some(&nom));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(chemin))) = rx.await {
                let _ = this.update(cx, |this, cx| {
                    this.toast = Some(match std::fs::write(&chemin, texte) {
                        Ok(()) => format!("Données enregistrées : {}", chemin.display()),
                        Err(e) => format!("Export impossible : {e}"),
                    });
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Efface des personnes pour de bon. Celles que des devis ou des factures citent restent.
    pub fn effacer_personnes(&mut self, ids: &[String], cx: &mut Context<Self>) {
        self.dialogue = None;
        self.garder_message(cx);
        self.ecrire(cx);
        let Some(c) = self.cleis.clone() else { return };
        let citees: Vec<ContactId> = self.session(cx).map(b::clients).unwrap_or_default();
        let (mut n, mut gardees) = (0, 0);
        for id in ids {
            if crate::contacts::id_contact(id).is_some_and(|x| citees.contains(&x)) {
                gardees += 1;
                continue;
            }
            let societe = self
                .base
                .personnes
                .get(id)
                .map(|p| self.base.nom_societe(p.societe.as_deref()))
                .unwrap_or_default();
            if let Err(e) = self.base.effacer_personne(id, maintenant()) {
                self.toast = Some(e.to_string());
                return;
            }
            n += 1;
            // « Ne plus contacter » : son contact repart de zéro, sans ses autres coordonnées.
            if let Some(p) = self.base.personnes.get(id) {
                let neuf = self.session(cx).and_then(|s| {
                    let ancien = s.contacts.iter().find(|c| c.id.to_string() == *id)?;
                    Some(crate::contacts::contact_personne(
                        p,
                        &societe,
                        None,
                        ancien.space,
                    ))
                });
                if let Some(neuf) = neuf
                    && let Err(e) = c.update(cx, |a, _| a.reelin_put_contacts(vec![neuf]))
                {
                    self.toast = Some(format!("Enregistrement impossible : {e}"));
                    return;
                }
            }
        }
        self.ecrire(cx);
        // Annuler ne doit pas faire revenir ce qui vient d'être effacé.
        self.annulation = Default::default();
        self.annulation.suivre(&self.base);
        self.fermer_piste_disparue();
        self.toast = Some(match (n, gardees) {
            (0, _) => "Citée par des devis ou des factures : elle reste".into(),
            (1, 0) => "Personne effacée".into(),
            (n, 0) => format!("{n} personnes effacées"),
            (n, g) => format!("{n} effacées, {g} gardées : des devis ou des factures les citent"),
        });
        cx.notify();
    }
}
