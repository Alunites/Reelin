//! Toutes les fiches ouvertes par ce poste, et les opérations qui les changent. Chaque opération
//! passe par les règles (`rules`) et note les fiches à enregistrer (`a_ecrire`).

use crate::model::*;
use crate::{Refus, new_id, rules};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub struct Base {
    pub reglages: Reglages,
    pub marques: BTreeMap<String, Marque>,
    pub societes: BTreeMap<String, Societe>,
    pub personnes: BTreeMap<String, Personne>,
    pub pistes: BTreeMap<String, Piste>,
    pub echanges: BTreeMap<String, Echange>,
    pub faits: BTreeMap<String, Fait>,
    pub dossiers: BTreeMap<String, Dossier>,
    pub devis: BTreeMap<String, Devis>,
    /// Fiches changées, à sceller et enregistrer : (sorte, id, contenu).
    pub a_ecrire: Vec<(&'static str, String, serde_json::Value)>,
    /// Qui agit (nom affiché), pour l'historique.
    pub moi: String,
}

fn note<T: Fiche>(out: &mut Vec<(&'static str, String, serde_json::Value)>, f: &T) {
    if let Ok(v) = serde_json::to_value(f) {
        out.retain(|(s, i, _)| !(*s == T::SORTE && i == f.id()));
        out.push((T::SORTE, f.id().to_owned(), v));
    }
}

impl Base {
    /// Range une fiche lue (coffre ou serveur), sans la noter à écrire.
    pub fn charger(&mut self, sorte: &str, v: serde_json::Value) {
        fn put<T: Fiche>(m: &mut BTreeMap<String, T>, v: serde_json::Value) {
            if let Ok(f) = serde_json::from_value::<T>(v) {
                m.insert(f.id().to_owned(), f);
            }
        }
        match sorte {
            "r.brand" => put(&mut self.marques, v),
            "r.company" => put(&mut self.societes, v),
            "r.person" => put(&mut self.personnes, v),
            "r.lead" => put(&mut self.pistes, v),
            "r.activity" => put(&mut self.echanges, v),
            "r.fact" => put(&mut self.faits, v),
            "r.dossier" => put(&mut self.dossiers, v),
            "r.quote" => put(&mut self.devis, v),
            "r.settings" => {
                if let Ok(r) = serde_json::from_value(v) {
                    self.reglages = r;
                }
            }
            _ => {}
        }
    }

    pub const SORTES: [&'static str; 9] = [
        "r.settings",
        "r.brand",
        "r.company",
        "r.person",
        "r.lead",
        "r.activity",
        "r.fact",
        "r.dossier",
        "r.quote",
    ];

    pub fn prendre_a_ecrire(&mut self) -> Vec<(&'static str, String, serde_json::Value)> {
        std::mem::take(&mut self.a_ecrire)
    }

    fn histo(
        &mut self,
        piste: Option<&str>,
        personne: Option<&str>,
        dossier: Option<&str>,
        texte: String,
        quand: i64,
    ) {
        let e = Echange {
            id: new_id(),
            piste: piste.map(str::to_owned),
            personne: personne.map(str::to_owned),
            dossier: dossier.map(str::to_owned),
            date: rules::jour_de(quand),
            texte,
            auteur: self.moi.clone(),
            modifie: quand,
        };
        note(&mut self.a_ecrire, &e);
        self.echanges.insert(e.id.clone(), e);
    }

    // ---- Sociétés et personnes ----

    pub fn enregistrer_societe(&mut self, mut s: Societe, quand: i64) -> Result<String, Refus> {
        if s.nom.trim().is_empty() {
            return Err(Refus::Champ("Le nom de la société est vide.".into()));
        }
        if s.id.is_empty() {
            s.id = new_id();
        }
        s.nom = s.nom.trim().to_owned();
        s.modifie = quand;
        note(&mut self.a_ecrire, &s);
        let id = s.id.clone();
        self.societes.insert(id.clone(), s);
        Ok(id)
    }

    pub fn enregistrer_personne(&mut self, mut p: Personne, quand: i64) -> Result<String, Refus> {
        if p.nom.trim().is_empty() && p.prenom.trim().is_empty() {
            return Err(Refus::Champ("Le nom est vide.".into()));
        }
        if p.id.is_empty() {
            p.id = new_id();
        } else if let Some(old) = self.personnes.get(&p.id) {
            // « Ne plus contacter » est définitif : on ne peut pas le retirer.
            p.opposee = p.opposee.or(old.opposee);
        }
        p.prenom = rules::prenom(&p.prenom);
        p.nom = rules::nom(&p.nom);
        p.modifie = quand;
        note(&mut self.a_ecrire, &p);
        let id = p.id.clone();
        self.personnes.insert(id.clone(), p);
        Ok(id)
    }

    /// « Ne plus contacter » : définitif, ferme toutes les pistes ouvertes de la personne.
    pub fn ne_plus_contacter(&mut self, personne: &str, quand: i64) -> Result<(), Refus> {
        let p = self.personnes.get_mut(personne).ok_or(Refus::Introuvable)?;
        if p.opposee.is_none() {
            p.opposee = Some(quand);
            p.modifie = quand;
            let p = p.clone();
            note(&mut self.a_ecrire, &p);
        }
        let ouvertes: Vec<String> = self
            .pistes
            .values()
            .filter(|l| l.personne == personne && l.statut.ouverte())
            .map(|l| l.id.clone())
            .collect();
        for id in ouvertes {
            if let Some(l) = self.pistes.get_mut(&id) {
                l.statut = Statut::SansSuite;
                l.modifie = quand;
                let l = l.clone();
                note(&mut self.a_ecrire, &l);
            }
        }
        self.histo(
            None,
            Some(personne),
            None,
            "Ne plus contacter".into(),
            quand,
        );
        Ok(())
    }

    // ---- Pistes ----

    pub fn nouvelle_piste(&mut self, mut l: Piste, quand: i64) -> Result<String, Refus> {
        rules::peut_ouvrir_piste(self, &l.personne, &l.marque, None)?;
        l.id = new_id();
        l.cree = quand;
        l.modifie = quand;
        note(&mut self.a_ecrire, &l);
        let id = l.id.clone();
        let texte = format!("Piste créée ({})", self.nom_marque(&l.marque));
        let pers = l.personne.clone();
        self.pistes.insert(id.clone(), l);
        self.histo(Some(&id), Some(&pers), None, texte, quand);
        Ok(id)
    }

    pub fn changer_statut(&mut self, piste: &str, statut: Statut, quand: i64) -> Result<(), Refus> {
        let l = self.pistes.get(piste).ok_or(Refus::Introuvable)?.clone();
        if statut.ouverte() && !l.statut.ouverte() {
            rules::peut_ouvrir_piste(self, &l.personne, &l.marque, Some(piste))?;
        }
        if l.statut == statut {
            return Ok(());
        }
        let l = {
            let m = self.pistes.get_mut(piste).ok_or(Refus::Introuvable)?;
            m.statut = statut;
            m.modifie = quand;
            m.clone()
        };
        note(&mut self.a_ecrire, &l);
        self.histo(
            Some(piste),
            Some(&l.personne),
            None,
            format!("Statut : {}", statut.libelle()),
            quand,
        );
        Ok(())
    }

    pub fn modifier_piste(&mut self, l: Piste, quand: i64) -> Result<(), Refus> {
        let old = self.pistes.get(&l.id).ok_or(Refus::Introuvable)?.clone();
        if l.marque != old.marque && l.statut.ouverte() {
            rules::peut_ouvrir_piste(self, &l.personne, &l.marque, Some(&l.id))?;
        }
        let mut l = l;
        l.modifie = quand;
        note(&mut self.a_ecrire, &l);
        self.pistes.insert(l.id.clone(), l);
        Ok(())
    }

    pub fn noter_echange(&mut self, piste: &str, texte: &str, quand: i64) -> Result<(), Refus> {
        let l = self.pistes.get(piste).ok_or(Refus::Introuvable)?.clone();
        self.histo(
            Some(piste),
            Some(&l.personne),
            l.dossier.as_deref(),
            texte.trim().to_owned(),
            quand,
        );
        Ok(())
    }

    // ---- Dossiers et devis ----

    /// Ouvre un dossier en avant-vente, avec le prochain numéro (D-05, D-26).
    pub fn ouvrir_dossier(
        &mut self,
        mut d: Dossier,
        depuis_piste: Option<&str>,
        quand: i64,
    ) -> Result<String, Refus> {
        d.id = new_id();
        d.numero = rules::prochain_numero(self);
        d.etape = Etape::AvantVente;
        d.cree = quand;
        d.modifie = quand;
        if let Some(pid) = depuis_piste
            && let Some(l) = self.pistes.get(pid).cloned()
        {
            let p = self.personnes.get(&l.personne).cloned();
            d.contact = d.contact.or(Some(l.personne.clone()));
            d.societe = d.societe.or(p.and_then(|p| p.societe));
            d.marque = d.marque.or(Some(l.marque.clone()));
            let mut l = l;
            l.dossier = Some(d.id.clone());
            if l.statut.ouverte() {
                l.statut = Statut::Devis;
            }
            l.modifie = quand;
            note(&mut self.a_ecrire, &l);
            self.pistes.insert(l.id.clone(), l);
        }
        note(&mut self.a_ecrire, &d);
        let id = d.id.clone();
        let texte = format!("Dossier {} ouvert", d.numero);
        let contact = d.contact.clone();
        self.dossiers.insert(id.clone(), d);
        self.histo(depuis_piste, contact.as_deref(), Some(&id), texte, quand);
        Ok(id)
    }

    pub fn modifier_dossier(&mut self, d: Dossier, quand: i64) -> Result<(), Refus> {
        let old = self.dossiers.get(&d.id).ok_or(Refus::Introuvable)?;
        let mut d = d;
        // Le numéro ne change jamais.
        d.numero = old.numero;
        d.modifie = quand;
        note(&mut self.a_ecrire, &d);
        self.dossiers.insert(d.id.clone(), d);
        Ok(())
    }

    pub fn nouveau_devis(&mut self, dossier: &str, quand: i64) -> Result<String, Refus> {
        let d = self
            .dossiers
            .get(dossier)
            .ok_or(Refus::Introuvable)?
            .clone();
        let annee = &rules::jour_de(quand)[..4];
        let dv = Devis {
            id: new_id(),
            dossier: dossier.to_owned(),
            numero: rules::prochain_devis(self, annee),
            objet: d.titre.clone(),
            date: rules::jour_de(quand),
            validite_jours: 30,
            lignes: vec![Ligne {
                libelle: String::new(),
                quantite: 100,
                unite: "forfait".into(),
                prix: 0,
                tva: 2000,
            }],
            acompte: 30,
            etat: EtatDevis::Brouillon,
            conditions: "Paiement à 30 jours. Acompte à la signature.".into(),
            modifie: quand,
        };
        note(&mut self.a_ecrire, &dv);
        let id = dv.id.clone();
        let texte = format!("Devis {} créé", dv.numero);
        self.devis.insert(id.clone(), dv);
        self.histo(None, d.contact.as_deref(), Some(dossier), texte, quand);
        Ok(id)
    }

    pub fn modifier_devis(&mut self, dv: Devis, quand: i64) -> Result<(), Refus> {
        let old = self.devis.get(&dv.id).ok_or(Refus::Introuvable)?;
        if old.etat.fige() {
            return Err(Refus::DevisFige);
        }
        let mut dv = dv;
        dv.numero = old.numero.clone();
        dv.dossier = old.dossier.clone();
        dv.etat = old.etat;
        dv.modifie = quand;
        note(&mut self.a_ecrire, &dv);
        self.devis.insert(dv.id.clone(), dv);
        Ok(())
    }

    /// Envoyé, signé, refusé. Signer fait passer le dossier en « Signé » et la société en
    /// cliente ; les autres devis du dossier encore en cours sont remplacés.
    pub fn changer_etat_devis(
        &mut self,
        devis: &str,
        etat: EtatDevis,
        quand: i64,
    ) -> Result<(), Refus> {
        let mut dv = self.devis.get(devis).ok_or(Refus::Introuvable)?.clone();
        if dv.etat == etat {
            return Ok(());
        }
        dv.etat = etat;
        dv.modifie = quand;
        note(&mut self.a_ecrire, &dv);
        let dossier = dv.dossier.clone();
        let texte = format!("Devis {} : {}", dv.numero, etat.libelle());
        self.devis.insert(dv.id.clone(), dv);
        if etat == EtatDevis::Envoye {
            let autres: Vec<String> = self
                .devis
                .values()
                .filter(|o| o.dossier == dossier && o.id != devis && o.etat == EtatDevis::Envoye)
                .map(|o| o.id.clone())
                .collect();
            for id in autres {
                if let Some(o) = self.devis.get_mut(&id) {
                    o.etat = EtatDevis::Remplace;
                    o.modifie = quand;
                    let o = o.clone();
                    note(&mut self.a_ecrire, &o);
                }
            }
        }
        if etat == EtatDevis::Signe
            && let Some(d) = self.dossiers.get_mut(&dossier)
        {
            if d.etape == Etape::AvantVente {
                d.etape = Etape::Signe;
                d.probabilite = 100;
            }
            d.modifie = quand;
            let d = d.clone();
            note(&mut self.a_ecrire, &d);
            if let Some(s) = d.societe.as_ref().and_then(|s| self.societes.get_mut(s))
                && !s.client
            {
                s.client = true;
                s.modifie = quand;
                let s = s.clone();
                note(&mut self.a_ecrire, &s);
            }
            let pistes: Vec<String> = self
                .pistes
                .values()
                .filter(|l| l.dossier.as_deref() == Some(dossier.as_str()))
                .map(|l| l.id.clone())
                .collect();
            for id in pistes {
                if let Some(l) = self.pistes.get_mut(&id) {
                    l.statut = Statut::Gagnee;
                    l.modifie = quand;
                    let l = l.clone();
                    note(&mut self.a_ecrire, &l);
                }
            }
        }
        let contact = self.dossiers.get(&dossier).and_then(|d| d.contact.clone());
        self.histo(None, contact.as_deref(), Some(&dossier), texte, quand);
        Ok(())
    }

    pub fn regler_premier_numero(&mut self, n: u32, quand: i64) -> Result<(), Refus> {
        rules::premier_numero_possible(self, n)?;
        self.reglages.premier_dossier = n;
        self.reglages.modifie = quand;
        let r = self.reglages.clone();
        note(&mut self.a_ecrire, &r);
        Ok(())
    }

    pub fn enregistrer_marque(&mut self, mut m: Marque, quand: i64) -> String {
        if m.id.is_empty() {
            m.id = new_id();
        }
        m.modifie = quand;
        note(&mut self.a_ecrire, &m);
        let id = m.id.clone();
        self.marques.insert(id.clone(), m);
        id
    }

    pub fn enregistrer_reglages(&mut self, mut r: Reglages, quand: i64) {
        r.premier_dossier = self.reglages.premier_dossier;
        r.modifie = quand;
        note(&mut self.a_ecrire, &r);
        self.reglages = r;
    }

    // ---- Lecture ----

    pub fn nom_marque(&self, id: &str) -> String {
        self.marques
            .get(id)
            .map(|m| m.nom.clone())
            .unwrap_or_default()
    }
    pub fn nom_personne(&self, id: &str) -> String {
        self.personnes
            .get(id)
            .map(Personne::nom_complet)
            .unwrap_or_default()
    }
    pub fn nom_societe(&self, id: Option<&str>) -> String {
        id.and_then(|s| self.societes.get(s))
            .map(|s| s.nom.clone())
            .unwrap_or_default()
    }
    /// Échanges d'une personne, d'une piste ou d'un dossier, du plus récent au plus ancien.
    pub fn historique(&self, f: impl Fn(&Echange) -> bool) -> Vec<&Echange> {
        let mut v: Vec<&Echange> = self.echanges.values().filter(|e| f(e)).collect();
        v.sort_by_key(|e| std::cmp::Reverse(e.modifie));
        v
    }
    pub fn devis_du_dossier(&self, dossier: &str) -> Vec<&Devis> {
        let mut v: Vec<&Devis> = self
            .devis
            .values()
            .filter(|d| d.dossier == dossier)
            .collect();
        v.sort_by(|a, b| b.numero.cmp(&a.numero));
        v
    }
}
