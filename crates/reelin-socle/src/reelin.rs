//! Ce que Reelin ajoute au socle repris de Cleis : ouvrir un dossier en partant du client.
//! Un dossier de Reelin est un projet de la facturation (une ligne de la table des projets),
//! avec son numéro, son client et ses personnes.

use crate::app::SocleApp;
use crate::i18n::tr;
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
pub fn clients(app: &mut SocleApp) -> Vec<Client> {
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

/// Ce que les écrans du socle demandent à Reelin, lu et vidé à son dessin suivant.
#[derive(Clone, Debug, PartialEq)]
pub enum Demande {
    /// La fenêtre de création d'un dossier (client d'abord).
    NouveauDossier,
    Habillage,
    /// Réglages › Profils et droits.
    Profils,
    /// Réglages › Connexions, sur la boîte partagée ou la facturation électronique.
    BoitePartagee,
    Plateforme,
    /// La marque choisie pour un dossier (`None` : sans marque).
    Marque(PageId, Option<String>),
    /// L'étape, la prochaine action et la chance de signature d'un dossier.
    Suite(PageId),
    /// Ouvrir ce que montre l'historique d'un contact.
    Piste(String),
    Dossier(PageId),
    Devis(reelin_core::facturation::DocId),
    Facture(reelin_core::facturation::DocId),
    /// Un contact : le marquer client, l'exclure de la prospection ou l'y remettre, remettre ses
    /// données à la personne, l'effacer.
    MarquerClient(ContactId),
    Exclure(ContactId),
    Reprendre(ContactId),
    ExporterDonnees(ContactId),
    EffacerDonnees(ContactId),
}

/// Où en est un dossier, montré sur sa page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Suite {
    pub etape: String,
    /// « Relancer, 12 janv. »
    pub action: String,
    pub retard: bool,
}

/// Ce que Reelin sait d'un contact, montré dans son onglet Historique.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SuiviContact {
    pub contact: Option<ContactId>,
    pub lignes: Vec<LigneSuivi>,
    /// Une société que Reelin suit : cliente, exclue (pourquoi, par qui).
    pub societe: Option<(bool, Option<String>)>,
    /// Une personne : ses données peuvent lui être remises ou effacées.
    pub personne: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LigneSuivi {
    pub date: String,
    pub texte: String,
    pub detail: String,
    pub montant: String,
    pub lien: Option<Demande>,
}

impl SocleApp {
    pub fn demander(&mut self, d: Demande, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.billing.ui.menu = None;
            s.billing.ui.reelin_demande = Some(d);
        }
        cx.notify();
    }
}

impl SocleApp {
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
        numero: Option<u32>,
        cx: &mut Context<Self>,
    ) -> Option<(PageId, u32)> {
        let table = self.reelin_table_id()?;
        // Sans serveur : après le plus haut numéro de toute la facturation, pas seulement de
        // cette table (19/12/2026 : un dossier 6000 en double dans le bac à sable).
        let plancher = plus_haut_numero(self)
            .map(|n| n + 1)
            .unwrap_or(premier)
            .max(premier);
        let s = self.session()?;
        let space = s.pages.nodes.get(&table)?.space;
        let moi = crate::pages::me(s, space);
        let mut values = vec![("client".to_owned(), Cell::Contact(client))];
        if let Some(m) = moi {
            values.push(("people".to_owned(), Cell::People(vec![m])));
        }
        let row = self.new_row(table, values, cx)?;
        let titre = titre.trim().to_owned();
        self.page_change(row, |d| d.set_title(&titre), cx);
        // Numéro donné par le compteur du serveur (D-55), sinon le suivant calculé ici : il
        // remplace celui que la table a mis, qui ne voit que ses propres lignes.
        let n = numero.unwrap_or(plancher);
        self.set_cell(row, "no", Some(Cell::Number(f64::from(n))), cx);
        Some((row, n))
    }
}

/// Le plus haut numéro de dossier déjà donné dans la facturation, anciens dossiers compris.
pub fn plus_haut_numero(app: &mut SocleApp) -> Option<u32> {
    let s = app.session()?;
    crate::billing::projects_et_doublons(s)
        .iter()
        .filter_map(|p| match s.pages.nodes.get(&p.page)?.cells.get("no") {
            Some(Cell::Number(n)) => Some(*n as u32),
            // Un numéro saisi en texte dans Cleis (« 05738 ») : comparé comme le dit Seamline (S-05).
            Some(Cell::Text(t)) => seamline_proto::project::value(t),
            _ => None,
        })
        .chain(crate::anciens::plus_haut_numero(s))
        .max()
}

pub const EN_TEST: &str = "Organisation pas encore en service : aucun numéro n'est donné. À régler dans Réglages › Exercice et numérotation";

/// Le numéro que chaque série donnerait maintenant, vu de ce poste (D-58) : le serveur peut être
/// déjà plus loin.
pub fn prochains_numeros(app: &mut SocleApp, premier: u32) -> Vec<(&'static str, String)> {
    use reelin_core::numerotation::{MOTIF_COMMANDE, Piece, Tirage};
    let dossier = plus_haut_numero(app).map_or(premier, |n| (n + 1).max(premier));
    let mut v = vec![("Dossiers", dossier.to_string())];
    let Some(s) = app.session() else { return v };
    let (st, jour) = (crate::billing::settings(s), crate::screens::commun::today());
    let factures = crate::billing::toutes_factures(s);
    for (nom, piece) in [
        ("Devis", Piece::Devis),
        ("Factures", Piece::Facture),
        ("Avoirs", Piece::Avoir),
        ("Commandes", Piece::Commande),
    ] {
        let motif = match piece {
            Piece::Commande => MOTIF_COMMANDE,
            p => p.motif(&st),
        };
        let pris: Vec<&str> = match piece {
            Piece::Devis => crate::billing::tous_devis(s)
                .iter()
                .map(|q| q.number.as_str())
                .collect(),
            Piece::Commande => crate::billing::toutes_commandes(s)
                .iter()
                .map(|c| c.numero.as_str())
                .collect(),
            p => factures
                .iter()
                .filter(|i| i.issued() && Piece::de(i).suite(&st) == p.suite(&st))
                .map(|i| i.number.as_str())
                .collect(),
        };
        let annee = match piece {
            Piece::Commande => crate::billing::year_of(jour),
            _ => st.annee_des_numeros(jour),
        };
        let t = Tirage::de(piece, motif, annee, pris);
        v.extend(t.numero(t.plancher).map(|n| (nom, n)));
    }
    v
}

/// Le dossier de contacts propre à Reelin, jamais montré dans Cleis (D-04, D-38).
pub const DOSSIER_PROSPECTION: &str = "Prospection";

/// La marque des espaces de Reelin dans une organisation (D-55, `SpaceInfo::app`).
pub const APP: &str = "reelin";

/// L'espace des fiches de Reelin (pistes, marques, dossiers, réglages…) dans une organisation.
pub const ESPACE_FICHES: &str = "Reelin";

impl SocleApp {
    /// Vrai coffre membre d'une organisation (pas le bac à sable, dont l'organisation est
    /// inventée en mémoire).
    pub fn reelin_en_organisation(&mut self) -> bool {
        !self.demo && self.session().is_some_and(|s| s.org.is_some())
    }

    /// Un espace de Reelin de l'organisation montrée (D-55), créé s'il manque. Un membre qui
    /// n'a pas encore reçu celui d'un autre en crée un à lui : le partage passe par Réglages ›
    /// Espaces, en attendant les rôles (D-28).
    pub fn reelin_espace_org(
        &mut self,
        nom: &str,
        contacts: bool,
        cx: &mut Context<Self>,
    ) -> Option<cleis_core::SpaceId> {
        let s = self.session()?;
        let cle = s.org.as_ref()?.m.key();
        let trouve = s.vault.spaces().ok()?.into_iter().find(|sp| {
            sp.app.as_deref() == Some(APP)
                && sp.name == nom
                && sp.for_contacts == contacts
                && s.org_of(sp.id).is_some_and(|o| o.m.key() == cle)
        });
        if let Some(sp) = trouve {
            return Some(sp.id);
        }
        // En cours de création (pas encore listé par le serveur) : le même.
        if let Some(id) = s.org.as_ref().and_then(|o| {
            o.making
                .iter()
                .find(|id| o.names.get(id).is_some_and(|n| n == nom))
                .copied()
        }) {
            return Some(id);
        }
        self.org_new_reelin_space(nom, contacts, cx)
    }

    /// La table des projets où vont les nouveaux dossiers : celle d'un projet existant, sinon une
    /// table de projets encore vide (organisation neuve).
    pub fn reelin_table_id(&mut self) -> Option<PageId> {
        let s = self.session()?;
        crate::billing::projects_et_doublons(s)
            .iter()
            .find_map(|p| s.pages.nodes.get(&p.page)?.meta.parent)
            .or_else(|| {
                s.pages
                    .nodes
                    .iter()
                    .find(|(_, n)| {
                        n.meta.projects
                            && n.meta.kind == cleis_core::library::NodeKind::Table
                            && n.meta.trashed.is_none()
                            && !n.meta.template
                            && (s.org.is_none() || crate::billing::of_shown(s, n.space))
                    })
                    .map(|(id, _)| *id)
            })
    }

    /// La table des projets où vivent les dossiers (D-55) : celle de l'organisation s'il y en a
    /// une ; sinon une table de projets est faite dans un espace de sa Bibliothèque (créé s'il
    /// le faut). Rend vrai quand une table existe ou vient d'être faite.
    pub fn reelin_table_projets(
        &mut self,
        window: &mut gpui_kit::Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let a_une = self.reelin_table_id().is_some();
        let Some(s) = self.session() else {
            return false;
        };
        if a_une {
            return true;
        }
        let en_org = s.org.is_some();
        let espace = if en_org {
            s.spaces
                .iter()
                .find(|sp| {
                    sp.kind == cleis_store::SpaceKind::Organization
                        && !sp.for_contacts
                        && !sp.billing
                        && !sp.admin
                        && !sp.calendar
                        && sp.app.is_none()
                })
                .map(|sp| sp.id)
        } else {
            Some(s.vault.home_space())
        };
        let espace = match espace {
            Some(e) => e,
            None => match self.org_new_library_space("Projets", cx) {
                Some(e) => e,
                None => return false,
            },
        };
        let _ = window;
        self.new_project_table(espace, cx).is_some()
    }

    /// Où écrire les fiches de Reelin : l'espace « Reelin » de l'organisation, sinon l'espace
    /// personnel du coffre (bac à sable, coffre sans organisation).
    pub fn reelin_espace_fiches(&mut self, cx: &mut Context<Self>) -> Option<cleis_core::SpaceId> {
        if self.reelin_en_organisation() {
            return self.reelin_espace_org(ESPACE_FICHES, false, cx);
        }
        Some(self.session()?.vault.home_space())
    }

    /// Le compteur de numéros tenu par le serveur (D-05, D-55) : `fait` reçoit la valeur, au
    /// moins `plancher`, jamais donnée deux fois. Rend faux sans organisation joignable (le
    /// numéro se calcule alors sur ce poste).
    pub fn reelin_numero_serveur(
        &mut self,
        nom: &str,
        plancher: i64,
        fait: impl FnOnce(&mut SocleApp, Result<i64, String>, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.reelin_en_organisation() || self.org_conn().is_none() {
            return false;
        }
        let req = cleis_core::org::NextNumber {
            name: nom.to_owned(),
            floor: plancher,
            key: None,
        };
        self.org_request::<_, cleis_core::org::NumberReply>(
            "/v1/counter",
            req,
            move |app, r, cx| fait(app, r.map(|n| n.value), cx),
            cx,
        );
        true
    }

    /// L'organisation n'est pas en service (D-59) : le dit, et rend vrai. Un essai prendrait un
    /// numéro que l'ancien logiciel donnera aussi, ou un numéro de la série légale.
    pub fn reelin_sans_numero(&mut self, cx: &mut Context<Self>) -> bool {
        let en_test = self.session().is_some_and(|s| s.billing.ui.en_test);
        if en_test {
            self.toast(EN_TEST, cx);
        }
        en_test
    }

    /// Le numéro d'un devis ou d'une commande (D-57, A6), comme celui d'un dossier : dans une
    /// organisation joignable, le compteur du serveur, au-dessus des numéros déjà pris ; sinon
    /// `local`, calculé sur ce poste comme avant. Une erreur du serveur ne crée rien.
    pub fn reelin_tirer_numero(
        &mut self,
        tirage: reelin_core::numerotation::Tirage,
        local: String,
        fait: impl FnOnce(&mut SocleApp, String, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.reelin_sans_numero(cx) {
            return;
        }
        if !self.reelin_en_organisation() || self.org_conn().is_none() {
            fait(self, local, cx);
            return;
        }
        let nom = tirage.compteur.clone();
        let plancher = tirage.plancher;
        self.reelin_numero_serveur(
            &nom,
            plancher,
            move |app, r, cx| match r.map(|n| tirage.numero(n)) {
                Ok(Some(numero)) => fait(app, numero, cx),
                Ok(None) => app.toast(tr("Not created: the server gave no number"), cx),
                Err(e) => app.toast(
                    crate::trf!("Not created: the server gave no number ({})", e),
                    cx,
                ),
            },
            cx,
        );
    }

    /// Le dossier de contacts « Prospection », créé s'il manque : dans l'organisation (espace de
    /// Reelin) pour le vrai coffre, dans le coffre pour le bac à sable.
    pub fn reelin_prospection(&mut self, cx: &mut Context<Self>) -> Option<cleis_core::SpaceId> {
        if self.reelin_en_organisation() {
            return self.reelin_espace_org(DOSSIER_PROSPECTION, true, cx);
        }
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
            .filter(|sp| sp.for_contacts && sp.name != DOSSIER_PROSPECTION && sp.app.is_none())
            .collect();
        autres
            .iter()
            .find(|sp| sp.name == "Clients")
            .or(autres
                .iter()
                .find(|sp| sp.kind == cleis_store::SpaceKind::Organization))
            .or(autres.first())
            .map(|sp| sp.id)
    }

    /// Enregistre des contacts (nouveaux ou modifiés) d'un seul geste, et les range dans la liste
    /// de la session.
    pub fn reelin_put_contacts(&mut self, cs: Vec<Contact>) -> cleis_store::Result<()> {
        let Some(s) = self.session() else {
            return Ok(());
        };
        s.vault.put_contacts(&cs)?;
        let places: std::collections::HashMap<ContactId, usize> = s
            .contacts
            .iter()
            .enumerate()
            .map(|(i, c)| (c.id, i))
            .collect();
        for c in cs {
            match places.get(&c.id) {
                Some(i) => s.contacts[*i] = c,
                None => {
                    s.contact_trash.retain(|x| x.id != c.id);
                    s.contacts.push(c)
                }
            }
        }
        Ok(())
    }

    /// Efface pour de bon des contacts (import défait).
    pub fn reelin_effacer_contacts(
        &mut self,
        ids: &std::collections::HashSet<ContactId>,
    ) -> cleis_store::Result<()> {
        let Some(s) = self.session() else {
            return Ok(());
        };
        for id in ids {
            s.vault.purge_contact(*id)?;
        }
        s.contacts.retain(|c| !ids.contains(&c.id));
        Ok(())
    }

    /// Déplace des contacts vers un autre dossier (règles et annulation de Cleis). Réussi, il ne
    /// dit rien : la personne n'a pas demandé ce déplacement ; un refus s'affiche.
    pub fn reelin_deplacer(
        &mut self,
        ids: Vec<ContactId>,
        to: cleis_core::SpaceId,
        cx: &mut Context<Self>,
    ) {
        let Some(avant) = self.session().map(|s| s.toast.take()) else {
            return;
        };
        self.move_contacts(ids.clone(), to, cx);
        if let Some(s) = self.session()
            && !s
                .contacts
                .iter()
                .any(|c| ids.contains(&c.id) && c.space != to)
        {
            s.toast = avant;
        }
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

/// Le coût interne, et ce que le journal en dit, ne vont que dans l'espace des administrateurs.
fn des_admins(l: &reelin_core::archive::Ligne) -> bool {
    l.sorte == "r.costs" || l.sorte == "r.journal" && l.contenu["sorte"] == "r.costs"
}

/// Ce qu'une reprise d'archive a fait.
#[derive(Debug, Default)]
pub struct Repris {
    pub fiches: usize,
    pub fichiers: usize,
    /// Ce qui n'a pas pu être écrit, et pourquoi.
    pub refuses: Vec<String>,
}

impl SocleApp {
    /// Écrit ce qu'une archive ajoute à l'entreprise ouverte : contacts, dossiers (lignes de la
    /// table des projets), justificatifs, puis facturation. Les identifiants d'origine sont
    /// gardés, les liens entre fiches restent donc vrais. Les fiches de Reelin (`r.…` de la
    /// prospection) sont l'affaire de l'app.
    pub fn reelin_reprendre(
        &mut self,
        r: &reelin_core::archive::Reprise,
        window: &mut gpui_kit::Window,
        cx: &mut Context<Self>,
    ) -> Result<Repris, String> {
        let mut fait = Repris::default();
        let demo = self.demo;
        let fact = match self.session().and_then(|s| crate::billing::space(s)) {
            Some(sp) => Some(sp),
            None if demo => None,
            None => self.billing_create_space(cx),
        }
        .ok_or("L'espace de facturation n'a pas pu être créé.")?;
        let admins = match self.session().and_then(|s| crate::billing::admin_space(s)) {
            Some(sp) => Some(sp),
            None if r.fiches.iter().any(des_admins) => self.org_new_admin_space(cx),
            None => None,
        };
        let prospection = self
            .reelin_prospection(cx)
            .ok_or("Le dossier Prospection n'a pas pu être créé.")?;
        let partage = self.reelin_dossier_partage().unwrap_or(prospection);

        let mut contacts = vec![];
        for l in r.fiches.iter().filter(|l| l.sorte == "contact") {
            match serde_json::from_value::<Contact>(l.contenu.clone()) {
                Ok(mut c) => {
                    c.space = if l.espace == DOSSIER_PROSPECTION {
                        prospection
                    } else {
                        partage
                    };
                    contacts.push(c);
                }
                Err(_) => fait.refuses.push(format!("Contact {}", l.id)),
            }
        }
        fait.fiches += contacts.len();
        self.reelin_put_contacts(contacts)
            .map_err(|e| e.to_string())?;

        let dossiers: Vec<_> = r.fiches.iter().filter(|l| l.sorte == "projet").collect();
        if !dossiers.is_empty() {
            if !self.reelin_table_projets(window, cx) {
                return Err("La table des dossiers n'a pas pu être créée.".into());
            }
            let table = self
                .reelin_table_id()
                .ok_or("La table des dossiers est introuvable.")?;
            for l in dossiers {
                if self.reprendre_dossier(table, l, cx).is_some() {
                    fait.fiches += 1;
                } else {
                    fait.refuses.push(format!("Dossier {}", l.contenu["no"]));
                }
            }
        }

        let s = self.session().ok_or("Reelin est verrouillé.")?;
        for f in &r.fichiers {
            let ecrit = f.octets().map_err(|e| e.to_string()).and_then(|o| {
                let id = serde_json::from_value::<PageId>(serde_json::json!(f.cle))
                    .map_err(|e| e.to_string())?;
                crate::screens::bill_docs::ranger_fichier_sous(s, fact, id, &o)
            });
            match ecrit {
                Ok(()) => fait.fichiers += 1,
                Err(e) => fait.refuses.push(format!("{} : {e}", f.nom)),
            }
        }
        for l in &r.fiches {
            let espace = match (des_admins(l), admins) {
                (true, Some(a)) => a,
                (true, None) => {
                    fait.refuses.push("Coûts internes".into());
                    continue;
                }
                _ => fact,
            };
            match crate::billing::reprendre(s, &l.sorte, l.contenu.clone(), espace) {
                Some(Ok(())) => fait.fiches += 1,
                Some(Err(e)) => fait.refuses.push(format!("{} {} : {e}", l.sorte, l.id)),
                None => {}
            }
        }
        self.billing_saved(cx);
        Ok(fait)
    }

    fn reprendre_dossier(
        &mut self,
        table: PageId,
        l: &reelin_core::archive::Ligne,
        cx: &mut Context<Self>,
    ) -> Option<()> {
        use cleis_core::library::FieldKind;
        let id = serde_json::from_value::<PageId>(serde_json::json!(l.id)).ok()?;
        // Encore dans la corbeille : il en sort, tel qu'il était.
        if self.session()?.pages.nodes.contains_key(&id) {
            return self.page_change(id, |d| d.set_trashed(None), cx);
        }
        let c = &l.contenu;
        let mut cases = vec![];
        if let Some(n) = c["no"].as_str().filter(|n| !n.is_empty()) {
            cases.push((
                "no".to_owned(),
                match n.parse::<f64>() {
                    Ok(x) => Cell::Number(x),
                    Err(_) => Cell::Text(n.to_owned()),
                },
            ));
        }
        if let Ok(client) = serde_json::from_value::<ContactId>(c["client"].clone()) {
            cases.push(("client".to_owned(), Cell::Contact(client)));
        }
        if let Some(d) = c["due"].as_i64() {
            cases.push(("due".to_owned(), Cell::Date(d)));
        }
        if c["done"] == true {
            let s = self.session()?;
            let fini = s
                .pages
                .nodes
                .get(&table)?
                .fields
                .iter()
                .find(|f| f.id == "status")
                .and_then(|f| match &f.kind {
                    FieldKind::Choice { options } => options.iter().find(|o| {
                        matches!(
                            cleis_core::text::fold(&o.label).as_str(),
                            "done" | "termine" | "fait"
                        )
                    }),
                    _ => None,
                })
                .map(|o| o.id.clone());
            if let Some(o) = fini {
                cases.push(("status".to_owned(), Cell::Choice(o)));
            }
        }
        let page = self.new_row_sous(id, table, cases, cx)?;
        let titre = c["name"].as_str().unwrap_or_default().to_owned();
        self.page_change(page, |d| d.set_title(&titre), cx);
        Some(())
    }
}
