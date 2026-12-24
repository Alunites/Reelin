//! Toutes les fiches ouvertes par ce poste, et les opérations qui les changent. Chaque opération
//! passe par les règles (`rules`) et note les fiches à enregistrer (`a_ecrire`).

use crate::export::Modele;
use crate::ia::{Cle, Depense, Recherche};
use crate::importation::{Correspondances, Lot};
use crate::model::*;
use crate::prospection::{Droits, Membre, Objectif, Regles};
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
    /// Fichiers de l'habillage (logos, polices).
    pub fichiers: BTreeMap<String, Fichier>,
    /// Imports de tableaux déjà faits, et les correspondances apprises.
    pub lots: BTreeMap<String, Lot>,
    pub correspondances: Correspondances,
    /// Prospection à plusieurs : objectifs, choix de chacun, droits, règles et consignes.
    pub objectifs: BTreeMap<String, Objectif>,
    pub membres: BTreeMap<String, Membre>,
    pub droits: Droits,
    pub profils: crate::droits::Profils,
    pub regles: Regles,
    /// IA : clés, dépenses, recherches en cours.
    pub cles: BTreeMap<String, Cle>,
    pub depenses: BTreeMap<String, Depense>,
    pub recherches: BTreeMap<String, Recherche>,
    /// Modèles d'export de la facturation.
    pub modeles: BTreeMap<String, Modele>,
    /// Fiches retirées (import défait), à effacer du coffre : (sorte, id).
    pub a_effacer: Vec<(&'static str, String)>,
    /// Fiches changées, à sceller et enregistrer : (sorte, id, contenu).
    pub a_ecrire: Vec<(&'static str, String, serde_json::Value)>,
    /// Fiches écrites par une version plus récente, que celle-ci ne sait pas lire.
    pub illisibles: std::collections::BTreeSet<(&'static str, String)>,
    /// Écritures refusées pour cette raison, à dire.
    pub refusees: usize,
    /// Champs inconnus de cette version, par fiche.
    pub surplus: BTreeMap<(&'static str, String), serde_json::Map<String, serde_json::Value>>,
    /// Qui agit (nom affiché), pour l'historique.
    pub moi: String,
    /// Son identifiant de membre, dans une organisation (D-57, A4).
    pub moi_id: Option<String>,
}

/// Ce qui change sur plusieurs pistes à la fois ; `None` ne touche à rien.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Changement {
    pub statut: Option<Statut>,
    pub echeance: Option<String>,
    pub responsable: Option<(String, Option<String>)>,
}

impl Base {
    /// Qui utilise l'app.
    pub fn qui(&self) -> crate::Qui<'_> {
        crate::Qui {
            nom: &self.moi,
            id: self.moi_id.as_deref(),
        }
    }
}

fn note<T: Fiche>(out: &mut Vec<(&'static str, String, serde_json::Value)>, f: &T) {
    if let Ok(v) = serde_json::to_value(f) {
        out.push((T::SORTE, f.id().to_owned(), v));
    }
}

impl Base {
    /// Range une fiche lue (coffre ou serveur), sans la noter à écrire. Une fiche que cette
    /// version ne sait pas lire est comptée (`illisibles`) et ne sera pas écrasée ; un champ
    /// qu'elle ne connaît pas est gardé pour la prochaine écriture (`surplus`).
    pub fn charger(&mut self, sorte: &'static str, v: serde_json::Value) {
        fn put<T: Fiche>(
            m: &mut BTreeMap<String, T>,
            v: &serde_json::Value,
        ) -> Option<serde_json::Value> {
            let f = serde_json::from_value::<T>(v.clone()).ok()?;
            let relue = serde_json::to_value(&f).ok();
            m.insert(f.id().to_owned(), f);
            relue
        }
        fn seule<T: Fiche>(place: &mut T, v: &serde_json::Value) -> Option<serde_json::Value> {
            *place = serde_json::from_value::<T>(v.clone()).ok()?;
            serde_json::to_value(&*place).ok()
        }
        let relue = match sorte {
            "r.brand" => put(&mut self.marques, &v),
            "r.company" => put(&mut self.societes, &v),
            "r.person" => put(&mut self.personnes, &v),
            "r.lead" => put(&mut self.pistes, &v),
            "r.activity" => put(&mut self.echanges, &v),
            "r.fact" => put(&mut self.faits, &v),
            "r.dossier" => put(&mut self.dossiers, &v),
            "r.asset" => put(&mut self.fichiers, &v),
            "r.import" => put(&mut self.lots, &v),
            "r.mapping" => seule(&mut self.correspondances, &v),
            "r.goal" => put(&mut self.objectifs, &v),
            "r.member" => put(&mut self.membres, &v),
            "r.key" => put(&mut self.cles, &v),
            "r.usage" => put(&mut self.depenses, &v),
            "r.search" => put(&mut self.recherches, &v),
            "r.export" => put(&mut self.modeles, &v),
            "r.rights" => seule(&mut self.droits, &v),
            "r.profiles" => seule(&mut self.profils, &v),
            "r.rules" => seule(&mut self.regles, &v),
            "r.settings" => seule(&mut self.reglages, &v),
            _ => return,
        };
        let id = v
            .get("id")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_owned();
        match (relue, v) {
            (Some(serde_json::Value::Object(connus)), serde_json::Value::Object(mut plus)) => {
                plus.retain(|k, _| !connus.contains_key(k));
                if !plus.is_empty() {
                    self.surplus.insert((sorte, id), plus);
                }
            }
            (None, _) => {
                self.illisibles.insert((sorte, id));
            }
            _ => {}
        }
    }

    pub const SORTES: [&'static str; 20] = [
        "r.settings",
        "r.brand",
        "r.company",
        "r.person",
        "r.lead",
        "r.activity",
        "r.fact",
        "r.dossier",
        "r.asset",
        "r.import",
        "r.mapping",
        "r.goal",
        "r.member",
        "r.rights",
        "r.profiles",
        "r.rules",
        "r.key",
        "r.usage",
        "r.search",
        "r.export",
    ];

    /// Si rien n'attend d'être écrit ni effacé.
    pub fn a_jour(&self) -> bool {
        self.a_ecrire.is_empty() && self.a_effacer.is_empty()
    }

    /// Les fiches à écrire, chacune une fois, dans son dernier état.
    pub fn prendre_a_ecrire(&mut self) -> Vec<(&'static str, String, serde_json::Value)> {
        let mut vues = std::collections::HashSet::new();
        let mut v = std::mem::take(&mut self.a_ecrire);
        v.reverse();
        v.retain(|(sorte, id, _)| vues.insert((*sorte, id.clone())));
        v.reverse();
        for (sorte, id, f) in &mut v {
            if let (Some(plus), Some(f)) =
                (self.surplus.get(&(*sorte, id.clone())), f.as_object_mut())
            {
                for (k, x) in plus {
                    f.entry(k.clone()).or_insert_with(|| x.clone());
                }
            }
        }
        v
    }

    /// Note une fiche à écrire (déjà rangée par l'appelant).
    pub(crate) fn noter_fiche<T: Fiche>(&mut self, f: &T) {
        note(&mut self.a_ecrire, f);
    }

    /// Note une fiche à effacer ; ce qui restait à écrire d'elle est oublié.
    pub(crate) fn effacer(&mut self, sorte: &'static str, id: String) {
        self.a_ecrire.retain(|(s, i, _)| !(*s == sorte && *i == id));
        self.a_effacer.push((sorte, id));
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
            auteur_id: self.moi_id.clone(),
            envoi: None,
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

    /// Ces sociétés deviennent clientes (L-25) : visibles dans Cleis avec leurs personnes. Rend
    /// combien ne l'étaient pas encore.
    pub fn devenir_clientes(&mut self, ids: &[String], quand: i64) -> usize {
        let mut n = 0;
        for id in ids {
            let Some(so) = self.societes.get_mut(id).filter(|s| !s.client) else {
                continue;
            };
            so.client = true;
            so.modifie = quand;
            note(&mut self.a_ecrire, so);
            n += 1;
        }
        n
    }

    /// Un devis signé, ou un dossier terminé, fait avancer l'étape des dossiers ; jamais reculer,
    /// jamais rouvrir un dossier perdu à la main. Rend si une étape a changé.
    pub fn suivre_etapes(&mut self, signes: &[String], termines: &[String], quand: i64) -> bool {
        let avancer: Vec<Dossier> = self
            .dossiers
            .values()
            .filter_map(|d| {
                let etape = if termines.contains(&d.id) {
                    Etape::Paye
                } else if signes.contains(&d.id) {
                    Etape::Production
                } else {
                    return None;
                };
                let avant = matches!(
                    d.etape,
                    Etape::AvantVente | Etape::AppelOffres | Etape::Signe
                );
                (avant || etape == Etape::Paye && !matches!(d.etape, Etape::Paye | Etape::Perdu))
                    .then(|| Dossier { etape, ..d.clone() })
            })
            .collect();
        let change = !avancer.is_empty();
        for d in avancer {
            let _ = self.modifier_dossier(d, quand);
        }
        change
    }

    /// Met une société hors de la prospection (C11), partout ou pour ces marques. Ses pistes
    /// ouvertes concernées passent « sans suite » ; rend leur nombre.
    pub fn exclure_societe(
        &mut self,
        societe: &str,
        marques: Vec<String>,
        raison: &str,
        quand: i64,
    ) -> Result<usize, Refus> {
        let mut so = self
            .societes
            .get(societe)
            .ok_or(Refus::Introuvable)?
            .clone();
        let x = Exclusion {
            marques,
            raison: raison.trim().to_owned(),
            par: self.moi.clone(),
            quand,
        };
        let arretees: Vec<String> = self
            .pistes
            .values()
            .filter(|l| {
                l.statut.ouverte()
                    && x.vaut_pour(&l.marque)
                    && self
                        .personnes
                        .get(&l.personne)
                        .is_some_and(|p| p.societe.as_deref() == Some(societe))
            })
            .map(|l| l.id.clone())
            .collect();
        so.exclue = Some(x);
        self.enregistrer_societe(so, quand)?;
        for id in &arretees {
            self.arreter_piste(id, Statut::SansSuite, "Société exclue", quand)?;
        }
        Ok(arretees.len())
    }

    /// Lève l'exclusion d'une société ; ses pistes arrêtées ne se rouvrent pas seules.
    pub fn reprendre_societe(&mut self, societe: &str, quand: i64) -> Result<(), Refus> {
        let mut so = self
            .societes
            .get(societe)
            .ok_or(Refus::Introuvable)?
            .clone();
        so.exclue = None;
        self.enregistrer_societe(so, quand).map(|_| ())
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
            if statut.ouverte() || statut == Statut::Gagnee {
                m.motif.clear();
            }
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

    /// Arrête une piste, avec sa raison (O6). Déjà arrêtée : la raison change.
    pub fn arreter_piste(
        &mut self,
        piste: &str,
        statut: Statut,
        motif: &str,
        quand: i64,
    ) -> Result<(), Refus> {
        self.changer_statut(piste, statut, quand)?;
        let mut l = self.pistes.get(piste).ok_or(Refus::Introuvable)?.clone();
        let motif = motif.trim();
        if l.motif != motif {
            l.motif = motif.to_owned();
            self.modifier_piste(l, quand)?;
        }
        Ok(())
    }

    /// Plusieurs pistes d'un coup (P6). Rend combien ont changé, et combien l'ont refusé.
    pub fn modifier_pistes(
        &mut self,
        ids: &[String],
        c: &Changement,
        quand: i64,
    ) -> (usize, usize) {
        let (mut faites, mut refusees) = (0, 0);
        for id in ids {
            if let Some(s) = c.statut
                && self.changer_statut(id, s, quand).is_err()
            {
                refusees += 1;
                continue;
            }
            let Some(mut l) = self.pistes.get(id).cloned() else {
                continue;
            };
            if let Some(e) = &c.echeance {
                l.echeance = Some(e.clone());
            }
            if let Some((nom, id)) = &c.responsable {
                l.responsable = nom.clone();
                l.responsable_id = id.clone();
            }
            if self.pistes.get(id) != Some(&l) && self.modifier_piste(l, quand).is_err() {
                refusees += 1;
                continue;
            }
            faites += 1;
        }
        (faites, refusees)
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

    /// La piste ouverte d'une personne.
    pub fn piste_ouverte(&self, personne: &str) -> Option<&Piste> {
        self.pistes
            .values()
            .find(|l| l.personne == personne && l.statut.ouverte())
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

    // ---- Dossiers (suivi commercial d'un projet de la facturation) ----

    /// Ouvre un dossier en avant-vente, avec le prochain numéro (D-05, D-26).
    pub fn ouvrir_dossier(
        &mut self,
        mut d: Dossier,
        depuis_piste: Option<&str>,
        quand: i64,
    ) -> Result<String, Refus> {
        // `id` et `numero` sont ceux du projet de la facturation quand il existe.
        if d.id.is_empty() {
            d.id = new_id();
        }
        if d.numero == 0 {
            d.numero = rules::prochain_numero(self);
        }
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

    /// Pistes et échanges d'un dossier fusionné (`de`, `vers`) passent dans celui qui reste.
    pub fn suivre_fusions(&mut self, fusions: &[(String, String)], quand: i64) {
        let vers = |d: &Option<String>| {
            let d = d.as_ref()?;
            fusions
                .iter()
                .find(|(de, _)| de == d)
                .map(|(_, v)| v.clone())
        };
        for l in self.pistes.values_mut() {
            if let Some(v) = vers(&l.dossier) {
                (l.dossier, l.modifie) = (Some(v), quand);
                note(&mut self.a_ecrire, l);
            }
        }
        for e in self.echanges.values_mut() {
            if let Some(v) = vers(&e.dossier) {
                (e.dossier, e.modifie) = (Some(v), quand);
                note(&mut self.a_ecrire, e);
            }
        }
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

    /// Range un fichier de l'habillage à l'emplacement `id` (`logo-<marque>`…), en remplaçant
    /// celui qui y était.
    pub fn deposer_fichier(
        &mut self,
        id: &str,
        nom: &str,
        mime: &str,
        octets: &[u8],
        integrable: Option<bool>,
        quand: i64,
    ) -> Result<(), Refus> {
        // 4 Mo au plus : la fiche part au serveur avec les autres.
        if octets.len() > 4 * 1024 * 1024 {
            return Err(Refus::Champ("Fichier trop lourd (4 Mo au plus)".into()));
        }
        let f = Fichier {
            id: id.to_owned(),
            nom: nom.to_owned(),
            mime: mime.to_owned(),
            donnees: data_encoding::BASE64.encode(octets),
            taille: octets.len() as u64,
            integrable,
            modifie: quand,
        };
        note(&mut self.a_ecrire, &f);
        self.fichiers.insert(f.id.clone(), f);
        Ok(())
    }

    /// L'habillage d'une marque (`Some(id)`) ou d'Alunites (`None`).
    pub fn enregistrer_habillage(
        &mut self,
        marque: Option<&str>,
        h: Habillage,
        quand: i64,
    ) -> Result<(), Refus> {
        match marque {
            Some(id) => {
                let mut m = self.marques.get(id).cloned().ok_or(Refus::Introuvable)?;
                m.habillage = h;
                self.enregistrer_marque(m, quand);
            }
            None => {
                let mut r = self.reglages.clone();
                r.habillage = h;
                r.modifie = quand;
                note(&mut self.a_ecrire, &r);
                self.reglages = r;
            }
        }
        Ok(())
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
}

#[cfg(test)]
mod tests_habillage {
    use super::*;

    /// 19/12/2026 : un logo déposé se relit à l'octet près ; l'habillage d'une marque et celui
    /// d'Alunites sont notés à écrire ; un fichier de plus de 4 Mo est refusé.
    #[test]
    fn logo_et_habillage() {
        let mut b = Base::default();
        let m = b.enregistrer_marque(
            Marque {
                nom: "Superficiel".into(),
                ..Default::default()
            },
            1,
        );
        let octets = vec![0x89, b'P', b'N', b'G', 1, 2, 3];
        b.deposer_fichier(
            &format!("logo-{m}"),
            "logo.png",
            "image/png",
            &octets,
            None,
            2,
        )
        .unwrap();
        assert_eq!(b.fichiers[&format!("logo-{m}")].octets(), Some(octets));
        let h = Habillage {
            logo: Some(format!("logo-{m}")),
            mention: "Superficiel by Alunites".into(),
            ..Default::default()
        };
        b.enregistrer_habillage(Some(&m), h.clone(), 3).unwrap();
        assert_eq!(b.marques[&m].habillage, h);
        b.enregistrer_habillage(
            None,
            Habillage {
                cgv: "Article 1.".into(),
                ..Default::default()
            },
            4,
        )
        .unwrap();
        assert_eq!(b.reglages.habillage.cgv, "Article 1.");
        let a = b.prendre_a_ecrire();
        assert!(a.iter().any(|(s, _, _)| *s == "r.asset"));
        assert!(a.iter().any(|(s, _, _)| *s == "r.settings"));
        assert!(
            b.deposer_fichier("x", "gros", "image/png", &vec![0; 5 * 1024 * 1024], None, 5)
                .is_err()
        );
        assert!(
            b.enregistrer_habillage(Some("inconnue"), Habillage::default(), 6)
                .is_err()
        );
    }
}
