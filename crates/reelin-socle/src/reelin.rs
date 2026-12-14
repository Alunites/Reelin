//! Ce que Reelin ajoute au socle repris de Cleis : ouvrir un dossier en partant du client.
//! Un dossier de Reelin est un projet de la facturation (une ligne de la table des projets),
//! avec son numéro, son client et ses personnes.

use crate::app::CleisApp;
use cleis_core::contact::{Contact, ContactKind};
use cleis_core::library::Cell;
use cleis_core::{ContactId, PageId};
use gpui_kit::Context;

/// Un client proposé à l'ouverture d'un dossier.
#[derive(Clone, Debug, PartialEq)]
pub struct Client {
    pub id: ContactId,
    pub nom: String,
    /// Déjà client (projet, devis, facture ou SIREN) plutôt que simple contact.
    pub client: bool,
}

/// Les sociétés et personnes que la facturation connaît, les clients d'abord.
pub fn clients(app: &mut CleisApp) -> Vec<Client> {
    let Some(s) = app.session() else {
        return vec![];
    };
    let deja = crate::billing::clients(s);
    let mut v: Vec<Client> = s
        .contacts
        .iter()
        .map(|c| Client {
            id: c.id,
            nom: crate::billing::contact_name(s, Some(c.id)),
            client: deja.contains(&c.id),
        })
        .filter(|c| !c.nom.trim().is_empty())
        .collect();
    v.sort_by(|a, b| {
        b.client
            .cmp(&a.client)
            .then(a.nom.to_lowercase().cmp(&b.nom.to_lowercase()))
    });
    v
}

impl CleisApp {
    /// La fiche d'une société par son nom, créée si elle n'existe pas (une société de la
    /// prospection devient cliente).
    pub fn reelin_client(&mut self, nom: &str) -> Option<ContactId> {
        let s = self.session()?;
        let nom = nom.trim();
        if nom.is_empty() {
            return None;
        }
        let pareil = |c: &Contact| {
            cleis_core::text::fold(&c.company) == cleis_core::text::fold(nom)
                && (c.kind == ContactKind::Organization
                    || c.given.is_empty() && c.family.is_empty())
        };
        if let Some(c) = s.contacts.iter().find(|c| pareil(c)) {
            return Some(c.id);
        }
        // Le dossier des contacts de l'organisation, sinon les contacts personnels.
        let space = s
            .spaces
            .iter()
            .find(|sp| sp.for_contacts)
            .map(|sp| sp.id)
            .unwrap_or_else(|| s.vault.home_space());
        let mut c = Contact::new(space);
        c.kind = ContactKind::Organization;
        c.company = nom.to_owned();
        s.vault.put_contact(&c).ok()?;
        let id = c.id;
        s.contacts.push(c);
        Some(id)
    }

    /// Un dossier neuf : une ligne de la table des projets, avec son client, son titre, la
    /// personne qui l'ouvre et le numéro suivant (jamais sous `premier`, D-26). Rend la page et
    /// son numéro.
    pub fn reelin_new_dossier(
        &mut self,
        client: ContactId,
        titre: &str,
        premier: u32,
        cx: &mut Context<Self>,
    ) -> Option<(PageId, u32)> {
        let s = self.session()?;
        let table = crate::billing::projects(s)
            .iter()
            .find_map(|p| s.library.nodes.get(&p.page)?.meta.parent)?;
        let space = s.library.nodes.get(&table)?.space;
        let moi = crate::screens::library::me(s, space);
        let mut values = vec![("client".to_owned(), Cell::Contact(client))];
        if let Some(m) = moi {
            values.push(("people".to_owned(), Cell::People(vec![m])));
        }
        let row = self.new_row(table, values, cx)?;
        let titre = titre.trim().to_owned();
        self.lib_edit(row, false, |d| d.set_title(&titre), cx);
        let s = self.session()?;
        let no = match s.library.nodes.get(&row)?.cells.get("no") {
            Some(Cell::Number(n)) => *n as u32,
            _ => 0,
        };
        let no = if no < premier {
            self.set_cell(row, "no", Some(Cell::Number(premier as f64)), cx);
            premier
        } else {
            no
        };
        Some((row, no))
    }
}

/// Le plus haut numéro de dossier déjà donné dans la facturation.
pub fn plus_haut_numero(app: &mut CleisApp) -> Option<u32> {
    let s = app.session()?;
    crate::billing::projects(s)
        .iter()
        .filter_map(|p| match s.library.nodes.get(&p.page)?.cells.get("no") {
            Some(Cell::Number(n)) => Some(*n as u32),
            _ => None,
        })
        .max()
}

/// Le dossier de contacts propre à Reelin, jamais montré dans Cleis (D-04, D-38).
pub const DOSSIER_PROSPECTION: &str = "Prospection";

impl CleisApp {
    /// Le dossier de contacts « Prospection », créé s'il manque.
    pub fn reelin_prospection(&mut self) -> Option<cleis_core::SpaceId> {
        let s = self.session()?;
        if let Some(sp) = s
            .spaces
            .iter()
            .find(|sp| sp.for_contacts && sp.name == DOSSIER_PROSPECTION)
        {
            return Some(sp.id);
        }
        let id = s
            .vault
            .create_space(
                DOSSIER_PROSPECTION,
                cleis_store::SpaceKind::Personal,
                cleis_store::EncryptionMode::Standard,
                true,
            )
            .ok()?;
        if let Ok(sp) = s.vault.spaces() {
            s.spaces = sp;
            // Les espaces Facturation restent à part (jamais listés comme les autres).
            crate::billing::take_spaces(s);
        }
        Some(id)
    }

    /// Le dossier partagé où va un client (circulation vers Cleis) : « Clients » s'il existe,
    /// sinon le premier dossier de contacts qui n'est pas celui de la prospection.
    pub fn reelin_dossier_partage(&mut self) -> Option<cleis_core::SpaceId> {
        let s = self.session()?;
        let autres: Vec<_> = s
            .spaces
            .iter()
            .filter(|sp| sp.for_contacts && sp.name != DOSSIER_PROSPECTION)
            .collect();
        autres
            .iter()
            .find(|sp| sp.name == "Clients")
            .or(autres.first())
            .map(|sp| sp.id)
    }

    /// Enregistre un contact (nouveau ou modifié) et le range dans la liste de la session.
    pub fn reelin_put_contact(&mut self, c: Contact) -> bool {
        let Some(s) = self.session() else {
            return false;
        };
        if s.vault.put_contact(&c).is_err() {
            return false;
        }
        match s.contacts.iter_mut().find(|x| x.id == c.id) {
            Some(x) => *x = c,
            None => s.contacts.push(c),
        }
        s.refilter();
        true
    }

    /// Déplace des contacts vers un autre dossier (règles et annulation de Cleis).
    pub fn reelin_deplacer(
        &mut self,
        ids: Vec<ContactId>,
        to: cleis_core::SpaceId,
        cx: &mut Context<Self>,
    ) {
        self.move_contacts(ids, to, cx);
    }
}

/// Réouverture du coffre de test : l'organisation de démonstration est refaite en mémoire à
/// chaque lancement ; ses espaces Facturation (et Admins) lui sont rattachés de nouveau, sinon
/// la facturation ne trouve plus son espace et ses exemples disparaissent.
pub fn rattacher_facturation(s: &mut crate::app::Session) {
    if s.billing.spaces.is_empty()
        && let Ok(sp) = s.vault.spaces()
    {
        s.billing.spaces = sp.into_iter().filter(|x| x.billing).collect();
    }
    let ids: Vec<(cleis_core::SpaceId, String)> = s
        .billing
        .spaces
        .iter()
        .map(|x| (x.id, x.name.clone()))
        .collect();
    if let Some(o) = s.org.as_mut() {
        for (id, nom) in ids {
            o.names.entry(id).or_insert(nom);
            if let Some(st) = o.state.as_mut()
                && !st.me.spaces.contains(&id)
            {
                st.me.spaces.push(id);
            }
        }
    }
}

// ------------------------------------------------------------------ réglages d'affichage

static DEBUT_EXERCICE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

/// Le mois de début d'exercice (1 à 12), donné par Reelin : les périodes de la facturation
/// (mois, quadrimestre, exercice) en partent. 1 : l'année civile.
pub fn debut_exercice() -> u32 {
    DEBUT_EXERCICE
        .load(std::sync::atomic::Ordering::Relaxed)
        .clamp(1, 12)
}

pub fn regler_debut_exercice(m: u32) {
    DEBUT_EXERCICE.store(m.clamp(1, 12), std::sync::atomic::Ordering::Relaxed);
}

fn fichier_colonnes() -> Option<std::path::PathBuf> {
    directories::ProjectDirs::from("fr", "Alunites", "Reelin")
        .map(|d| d.config_dir().join("colonnes-dossiers.txt"))
}

/// Toutes les colonnes de la liste des dossiers, dans l'ordre choisi sur ce poste.
pub fn ordre_colonnes() -> Vec<&'static str> {
    let defaut: Vec<&'static str> = ["no", "name"]
        .into_iter()
        .chain(
            crate::screens::bill_projects::COLUMNS
                .iter()
                .map(|(k, _)| *k),
        )
        .collect();
    let lu = fichier_colonnes()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .unwrap_or_default();
    ranger(&defaut, &lu)
}

/// L'ordre lu (clés séparées par des virgules), complété des colonnes qu'il n'a pas.
fn ranger(defaut: &[&'static str], lu: &str) -> Vec<&'static str> {
    let mut v: Vec<&'static str> = lu
        .split(',')
        .filter_map(|k| defaut.iter().find(|d| **d == k.trim()).copied())
        .collect();
    v.dedup();
    for d in defaut {
        if !v.contains(d) {
            v.push(d);
        }
    }
    v
}

/// Place la colonne `de` juste avant `avant`, et garde l'ordre.
pub fn placer_colonne(de: &'static str, avant: &'static str) {
    if de == avant {
        return;
    }
    let mut v = ordre_colonnes();
    v.retain(|k| *k != de);
    let i = v.iter().position(|k| *k == avant).unwrap_or(v.len());
    v.insert(i, de);
    if let Some(f) = fichier_colonnes() {
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(f, v.join(","));
    }
}

#[cfg(test)]
mod tests_affichage {
    #[test]
    fn ordre_complete_et_sans_inconnu() {
        let d = ["no", "name", "client", "brand"];
        assert_eq!(super::ranger(&d, ""), d.to_vec());
        assert_eq!(
            super::ranger(&d, "client,zzz,no"),
            vec!["client", "no", "name", "brand"]
        );
    }

    #[test]
    fn periodes_sur_l_exercice() {
        use crate::screens::billing::Period;
        use cleis_core::work::days;
        super::regler_debut_exercice(11);
        // Le 14/12/2026 : exercice du 1/11/2026 au 31/10/2027, quadrimestre nov. à févr.
        let j = days(2026, 12, 14);
        assert_eq!(
            Period::Year.range(j),
            (days(2026, 11, 1), days(2027, 11, 1) - 1)
        );
        assert_eq!(
            Period::Quarter.range(j),
            (days(2026, 11, 1), days(2027, 3, 1) - 1)
        );
        assert_eq!(
            Period::Month.range(j),
            (days(2026, 12, 1), days(2027, 1, 1) - 1)
        );
        super::regler_debut_exercice(1);
        assert_eq!(
            Period::Year.range(j),
            (days(2026, 1, 1), days(2027, 1, 1) - 1)
        );
    }
}
