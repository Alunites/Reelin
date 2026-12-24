//! Les personnes et sociétés de Reelin sont des contacts de Cleis (D-38).
//!
//! - Le contact (format Cleis, vu dans l'onglet Contacts et, une fois partagé, dans Cleis) tient
//!   l'identité et les coordonnées : nom, poste, société, e-mail, téléphone, LinkedIn, ville,
//!   site, SIREN, notes, étiquettes.
//! - La fiche compagne de Reelin (`r.person`, `r.company`) garde ce que Cleis n'a pas : secteur,
//!   « Ne plus contacter » daté et définitif, client.
//! - Un nouveau prospect va dans le dossier de contacts « Prospection », propre à Reelin. Une
//!   société qui devient cliente (premier devis signé, L-25) passe, avec ses personnes, dans un dossier partagé.

use cleis_core::contact::{Contact, ContactKind};
use cleis_core::{Address, ContactId, Labeled, SpaceId};
use reelin_core::{Base, Personne, Societe};
use std::collections::HashMap;

pub const PROSPECT: &str = "Prospect";
pub const CLIENT: &str = "Client";
pub const NE_PLUS_CONTACTER: &str = "Ne plus contacter";
/// Les rôles d'un contact pour Reelin (plusieurs possibles).
pub const ROLES: [&str; 6] = [
    PROSPECT,
    CLIENT,
    "Fournisseur",
    "Prestataire",
    "Intermittent",
    "Partenaire",
];
const LINKEDIN: &str = "LinkedIn";

pub fn id_contact(id: &str) -> Option<ContactId> {
    uuid::Uuid::parse_str(id).ok().map(ContactId)
}

fn fold(s: &str) -> String {
    cleis_core::text::fold(s.trim())
}

fn est_linkedin(u: &Labeled<String>) -> bool {
    u.label == LINKEDIN || u.value.contains("linkedin.com")
}

/// Remplace la première valeur, ou l'ajoute ; une valeur vide retire la première.
fn poser(liste: &mut Vec<Labeled<String>>, label: &str, valeur: &str) {
    let v = valeur.trim();
    match (liste.first_mut(), v.is_empty()) {
        (Some(x), false) => x.value = v.to_owned(),
        (None, false) => liste.push(Labeled::new(label, v.to_owned())),
        (Some(_), true) => {
            liste.remove(0);
        }
        (None, true) => {}
    }
}

/// Une personne lue dans un contact ; `compagne` garde ce que Cleis n'a pas.
pub fn personne(c: &Contact, societe: Option<String>, compagne: Option<&Personne>) -> Personne {
    let mut p = compagne.cloned().unwrap_or_default();
    p.id = c.id.to_string();
    p.prenom = c.given.clone();
    p.nom = c.family.to_uppercase();
    p.poste = c.job_title.clone();
    p.email = c
        .emails
        .first()
        .map(|e| e.value.clone())
        .unwrap_or_default();
    p.telephone = c
        .phones
        .first()
        .map(|e| e.value.clone())
        .unwrap_or_default();
    p.linkedin = c
        .urls
        .iter()
        .find(|u| est_linkedin(u))
        .map(|u| u.value.clone())
        .unwrap_or_default();
    if societe.is_some() || compagne.is_none() {
        p.societe = societe;
    }
    // « Ne plus contacter » est définitif : posé d'un côté ou de l'autre, il reste.
    if c.labels.contains(NE_PLUS_CONTACTER) && p.opposee.is_none() {
        p.opposee = Some(en_ms(c.updated));
    }
    p.modifie = p.modifie.max(en_ms(c.updated));
    p
}

/// Au-delà, une date de contact est en millisecondes (Reelin les écrivait ainsi jusqu'au
/// 24/12/2026) : en secondes, elle tomberait après l'an 5000.
const EN_SECONDES: i64 = 100_000_000_000;

/// Cleis date ses contacts à la seconde, Reelin ses fiches à la milliseconde.
fn en_s(t: i64) -> i64 {
    if t > EN_SECONDES { t / 1000 } else { t }
}

fn en_ms(t: i64) -> i64 {
    if t > EN_SECONDES { t } else { t * 1000 }
}

/// Une société lue dans un contact (sorte Organisation).
pub fn societe(c: &Contact, compagne: Option<&Societe>) -> Societe {
    let mut so = compagne.cloned().unwrap_or_default();
    so.id = c.id.to_string();
    so.nom = if c.company.trim().is_empty() {
        c.display_name()
    } else {
        c.company.clone()
    };
    so.ville = c
        .addresses
        .first()
        .map(|a| a.value.city.clone())
        .unwrap_or_default();
    so.site = c
        .urls
        .iter()
        .find(|u| !est_linkedin(u))
        .map(|u| u.value.clone())
        .unwrap_or_default();
    so.note = c.notes.clone();
    if let Some(b) = &c.billing
        && !b.siren.is_empty()
    {
        so.siren = b.siren.clone();
    }
    so.client = so.client || c.labels.contains(CLIENT);
    so.modifie = so.modifie.max(en_ms(c.updated));
    so
}

/// Le contact d'une personne, en partant de son contact actuel s'il existe.
pub fn contact_personne(
    p: &Personne,
    societe_nom: &str,
    existant: Option<&Contact>,
    space: SpaceId,
) -> Contact {
    let mut c = existant.cloned().unwrap_or_else(|| {
        let mut c = Contact::new(space);
        if let Some(id) = id_contact(&p.id) {
            c.id = id;
        }
        c
    });
    c.kind = ContactKind::Person;
    c.given = p.prenom.trim().to_owned();
    c.family = p.nom.trim().to_uppercase();
    c.job_title = p.poste.trim().to_owned();
    c.company = societe_nom.trim().to_owned();
    poser(&mut c.emails, "Travail", &p.email);
    poser(&mut c.phones, "Travail", &p.telephone);
    let li = p.linkedin.trim();
    match (c.urls.iter_mut().find(|u| est_linkedin(u)), li.is_empty()) {
        (Some(u), false) => u.value = li.to_owned(),
        (None, false) => c.urls.push(Labeled::new(LINKEDIN, li.to_owned())),
        (Some(_), true) => c.urls.retain(|u| !est_linkedin(u)),
        (None, true) => {}
    }
    if !ROLES.iter().any(|r| c.labels.contains(*r)) {
        c.labels.insert(PROSPECT.into());
    }
    if p.opposee.is_some() {
        c.labels.insert(NE_PLUS_CONTACTER.into());
    }
    c.updated = en_s(c.updated).max(en_s(p.modifie));
    c
}

/// Le contact d'une société (sorte Organisation).
pub fn contact_societe(so: &Societe, existant: Option<&Contact>, space: SpaceId) -> Contact {
    let mut c = existant.cloned().unwrap_or_else(|| {
        let mut c = Contact::new(space);
        if let Some(id) = id_contact(&so.id) {
            c.id = id;
        }
        c
    });
    c.kind = ContactKind::Organization;
    c.company = so.nom.trim().to_owned();
    let ville = so.ville.trim();
    match (c.addresses.first_mut(), ville.is_empty()) {
        (Some(a), _) => a.value.city = ville.to_owned(),
        (None, false) => c.addresses.push(Labeled::new(
            "Travail",
            Address {
                city: ville.to_owned(),
                ..Default::default()
            },
        )),
        (None, true) => {}
    }
    let site = so.site.trim();
    match (
        c.urls.iter_mut().find(|u| !est_linkedin(u)),
        site.is_empty(),
    ) {
        (Some(u), false) => u.value = site.to_owned(),
        (None, false) => c.urls.push(Labeled::new("Site", site.to_owned())),
        (Some(_), true) => c.urls.retain(est_linkedin),
        (None, true) => {}
    }
    c.notes = so.note.clone();
    let siren = so.siren.trim();
    if !siren.is_empty() || c.billing.as_ref().is_some_and(|b| !b.siren.is_empty()) {
        c.billing.get_or_insert_with(Default::default).siren = siren.to_owned();
    }
    if so.client {
        c.labels.remove(PROSPECT);
        c.labels.insert(CLIENT.into());
    } else if !ROLES.iter().any(|r| c.labels.contains(*r)) {
        c.labels.insert(PROSPECT.into());
    }
    c.updated = en_s(c.updated).max(en_s(so.modifie));
    c
}

/// Relit les contacts dans la base : les sociétés, puis les personnes, rattachées à leur
/// société par son nom (comme Cleis). Les fiches compagnes sans contact restent.
pub fn relire(base: &mut Base, contacts: &[Contact]) {
    let mut par_nom: HashMap<String, String> = base
        .societes
        .values()
        .map(|s| (fold(&s.nom), s.id.clone()))
        .collect();
    for c in contacts
        .iter()
        .filter(|c| c.kind == ContactKind::Organization)
    {
        let so = societe(c, base.societes.get(&c.id.to_string()));
        par_nom.insert(fold(&so.nom), so.id.clone());
        base.societes.insert(so.id.clone(), so);
    }
    for c in contacts.iter().filter(|c| c.kind == ContactKind::Person) {
        let soc = (!c.company.trim().is_empty())
            .then(|| par_nom.get(&fold(&c.company)).cloned())
            .flatten();
        let p = personne(c, soc, base.personnes.get(&c.id.to_string()));
        base.personnes.insert(p.id.clone(), p);
    }
}

/// Une empreinte de la liste des contacts : elle change quand un contact change.
pub fn empreinte(contacts: &[Contact]) -> (usize, i64) {
    (
        contacts.len(),
        contacts.iter().map(|c| c.updated).max().unwrap_or(0),
    )
}

/// Ce qu'il faut écrire dans Cleis pour des fiches notées à écrire : les contacts, et ceux qui
/// passent du dossier Prospection au dossier partagé (sociétés devenues clientes, avec leurs
/// personnes).
pub struct AEcrire {
    pub contacts: Vec<Contact>,
    pub a_partager: Vec<ContactId>,
}

pub fn preparer(
    base: &Base,
    notes: &[(&'static str, String, serde_json::Value)],
    contacts: &[Contact],
    prospection: SpaceId,
) -> AEcrire {
    let par_id: HashMap<ContactId, &Contact> = contacts.iter().map(|c| (c.id, c)).collect();
    let existant = |id: &str| id_contact(id).and_then(|cid| par_id.get(&cid).copied());
    let mut out = AEcrire {
        contacts: vec![],
        a_partager: vec![],
    };
    for (_, id, _) in notes.iter().filter(|(s, ..)| *s == "r.company") {
        let Some(so) = base.societes.get(id) else {
            continue;
        };
        let avant = existant(id);
        let c = contact_societe(so, avant, avant.map(|c| c.space).unwrap_or(prospection));
        if so.client && c.space == prospection {
            out.a_partager.push(c.id);
            for p in base.personnes.values() {
                if p.societe.as_deref() == Some(id.as_str())
                    && let Some(pc) = existant(&p.id).filter(|pc| pc.space == prospection)
                {
                    out.a_partager.push(pc.id);
                }
            }
        }
        out.contacts.push(c);
    }
    for (_, id, _) in notes.iter().filter(|(s, ..)| *s == "r.person") {
        let Some(p) = base.personnes.get(id) else {
            continue;
        };
        let soc = p
            .societe
            .as_ref()
            .and_then(|s| base.societes.get(s))
            .map(|s| s.nom.clone())
            .unwrap_or_default();
        let avant = existant(id);
        out.contacts.push(contact_personne(
            p,
            &soc,
            avant,
            avant.map(|c| c.space).unwrap_or(prospection),
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Base {
        let mut b = Base::default();
        reelin_core::demo::remplir(&mut b, 1_797_000_000_000);
        b
    }

    #[test]
    fn aller_retour_personnes_et_societes() {
        let b = base();
        let espace = SpaceId::new();
        let notes = b.a_ecrire.clone();
        let w = preparer(&b, &notes, &[], espace);
        assert_eq!(
            w.contacts.len(),
            b.personnes.len() + b.societes.len(),
            "un contact par personne et par société"
        );
        assert!(w.contacts.iter().all(|c| c.space == espace));
        assert!(w.contacts.iter().all(|c| c.labels.contains(PROSPECT)));
        // Relu dans une base qui n'a que les fiches compagnes.
        let mut b2 = Base::default();
        for (id, p) in &b.personnes {
            b2.personnes.insert(id.clone(), p.clone());
        }
        for (id, s) in &b.societes {
            b2.societes.insert(id.clone(), s.clone());
        }
        relire(&mut b2, &w.contacts);
        for (id, p) in &b.personnes {
            let q = &b2.personnes[id];
            assert_eq!(
                (&q.prenom, &q.nom, &q.poste, &q.email, &q.societe),
                (
                    &p.prenom,
                    &p.nom.to_uppercase(),
                    &p.poste,
                    &p.email,
                    &p.societe
                )
            );
        }
        for (id, s) in &b.societes {
            let t = &b2.societes[id];
            assert_eq!(
                (&t.nom, &t.ville, &t.secteur),
                (&s.nom, &s.ville, &s.secteur)
            );
        }
    }

    #[test]
    fn un_contact_change_dans_cleis_revient_dans_reelin() {
        let b = base();
        let espace = SpaceId::new();
        let notes = b.a_ecrire.clone();
        let mut w = preparer(&b, &notes, &[], espace);
        let c = w
            .contacts
            .iter_mut()
            .find(|c| c.kind == ContactKind::Person)
            .unwrap();
        c.phones = vec![Labeled::new("Mobile", "06 00 00 00 01".into())];
        c.labels.insert(NE_PLUS_CONTACTER.into());
        let id = c.id.to_string();
        let mut b2 = b.clone();
        relire(&mut b2, &w.contacts);
        assert_eq!(b2.personnes[&id].telephone, "06 00 00 00 01");
        assert!(
            b2.personnes[&id].opposee.is_some(),
            "Ne plus contacter posé dans Cleis"
        );
    }

    #[test]
    fn une_societe_cliente_passe_au_dossier_partage() {
        let mut b = base();
        let espace = SpaceId::new();
        let notes = b.a_ecrire.clone();
        let w = preparer(&b, &notes, &[], espace);
        let sid = b.societes.keys().next().unwrap().clone();
        b.societes.get_mut(&sid).unwrap().client = true;
        let notes = vec![("r.company", sid.clone(), serde_json::Value::Null)];
        let w2 = preparer(&b, &notes, &w.contacts, espace);
        let c = &w2.contacts[0];
        assert!(c.labels.contains(CLIENT) && !c.labels.contains(PROSPECT));
        assert!(w2.a_partager.contains(&c.id));
        let personnes = b
            .personnes
            .values()
            .filter(|p| p.societe.as_deref() == Some(sid.as_str()))
            .count();
        assert_eq!(
            w2.a_partager.len(),
            1 + personnes,
            "la société et ses personnes"
        );
    }

    /// Une correction faite dans Cleis après Reelin reste la plus récente.
    #[test]
    fn les_dates_parlent_la_meme_unite() {
        let b = base();
        let w = preparer(&b, &b.a_ecrire.clone(), &[], SpaceId::new());
        assert!(w.contacts.iter().all(|c| c.updated < EN_SECONDES));
        let mut c = w.contacts[0].clone();
        c.updated = 1_797_000_000_000;
        assert_eq!(en_s(c.updated), 1_797_000_000, "une fiche déjà mal datée");
        c.updated = 1_797_000_060;
        assert_eq!(en_ms(c.updated), 1_797_000_060_000);
    }
}
