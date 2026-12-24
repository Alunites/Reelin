//! Exports de la facturation, côté app (L-15) : ce que la personne connectée peut voir, le
//! fichier Excel ou CSV, et les justificatifs des achats dans un dossier à côté. Le contenu du
//! tableau est dans `reelin_core::export`.

use crate::app::ReelinApp;
use gpui_kit::Context;
use reelin_core::Base;
use reelin_core::export::{Contenu, Donnees, DossierExport, Modele, Tableau, TempsExport, tableau};
use reelin_socle::app::{Phase, Session};
use reelin_socle::billing::{self as b, VersCleis, VersReelin};
use reelin_socle::screens::commun::today;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Le profil ouvre-t-il ce contenu ? Comme les listes des mêmes pièces.
pub fn permis(s: &Session, c: Contenu) -> bool {
    use reelin_core::droits::Droit::*;
    match c {
        Contenu::Factures => b::peut(s, VoirFactures) || b::peut(s, Facturer),
        Contenu::Achats => b::peut(s, VoirFactures) || b::peut(s, Achats),
        Contenu::Dossiers | Contenu::Devis | Contenu::Temps => true,
    }
}

/// Le tableau d'un modèle, avec ce que la personne connectée peut voir.
pub fn calculer(s: &Session, base: &Base, m: &Modele) -> Tableau {
    if !permis(s, m.contenu) {
        return Tableau::default();
    }
    let projets = b::projects(s);
    let temps = if m.contenu == Contenu::Temps {
        projets.iter().flat_map(|p| temps_de(s, p.page)).collect()
    } else {
        vec![]
    };
    let dossiers = projets
        .into_iter()
        .map(|p| {
            // Les chiffres d'un dossier demandent du calcul : seulement quand ils sont exportés.
            let chiffres = if m.contenu == Contenu::Dossiers {
                b::figures_of(s, p.page)
            } else {
                Default::default()
            };
            DossierExport {
                page: p.page.r(),
                client: b::contact_name(s, p.client),
                responsable: b::lead_of(s, &p)
                    .map(|m| b::member(s, m).0)
                    .unwrap_or_default(),
                etat: b::status_of(s, &p, &chiffres),
                echeance: p.due,
                chiffres,
                voit_marge: b::sees_margin(s, p.page),
                numero: p.no,
                nom: p.name,
            }
        })
        .collect();
    tableau(
        m,
        &Donnees {
            base,
            dossiers,
            devis: b::quotes(s),
            factures: b::invoices(s),
            achats: b::purchases(s),
            temps,
            minutes_par_jour: b::settings(s).minutes_a_day(),
            aujourdhui: today(),
        },
    )
}

/// Le temps d'un dossier, par personne et par activité, daté de son dernier jour.
fn temps_de(s: &Session, page: cleis_core::PageId) -> Vec<TempsExport> {
    let valides: Vec<_> = reelin_socle::couts::lignes(s, page)
        .into_iter()
        .filter(|l| !l.a_valider())
        .map(|l| l.membre)
        .collect();
    let taux = b::rates(s);
    let mut v: BTreeMap<(String, String, bool), (i64, i64)> = BTreeMap::new();
    for w in b::work_of(s, page) {
        if w.member.is_some_and(|m| !b::sees_time_of(s, m.c())) {
            continue;
        }
        let personne = w
            .member
            .map(|m| b::member(s, m.c()).0)
            .unwrap_or_else(|| w.name.clone());
        let activite = w
            .activity
            .as_deref()
            .and_then(|a| taux.activity(a))
            .map(|a| a.name.clone())
            .unwrap_or_default();
        // Le temps d'un indépendant se contrôle sur sa facture : rien à valider.
        let valide = w.member.is_none_or(|m| valides.contains(&m));
        let e = v.entry((personne, activite, valide)).or_default();
        e.0 += w.minutes;
        e.1 = e.1.max(w.day);
    }
    v.into_iter()
        .map(
            |((personne, activite, valide), (minutes, jour))| TempsExport {
                page: page.r(),
                personne,
                activite,
                minutes,
                jour,
                valide,
            },
        )
        .collect()
}

/// Le dossier des justificatifs, à côté du fichier exporté.
fn a_cote(fichier: &Path) -> PathBuf {
    let nom = fichier
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    fichier.with_file_name(format!("{nom} - justificatifs"))
}

/// Écrit les justificatifs ; rend combien sont écrits et combien manquent sur ce poste.
fn ecrire_justificatifs(
    s: &Session,
    achats: &[reelin_core::facturation::DocId],
    dossier: &Path,
) -> std::io::Result<(usize, usize)> {
    let (mut ecrits, mut manquants) = (0, 0);
    for id in achats {
        let Some(p) = b::purchase(s, *id).filter(|p| p.file.is_some()) else {
            continue;
        };
        let Some((nom, octets)) = crate::archive::justificatif(s, p) else {
            manquants += 1;
            continue;
        };
        std::fs::create_dir_all(dossier)?;
        let (y, m, d) = reelin_core::jours::ymd(p.date);
        let debut = format!("{y}-{m:02}-{d:02} {} {}", p.supplier_name, p.number);
        let mut chemin = dossier.join(reelin_socle::pieces::nom_sur(&format!("{debut} - {nom}")));
        let mut n = 2;
        while chemin.exists() {
            chemin = dossier.join(reelin_socle::pieces::nom_sur(&format!(
                "{debut} ({n}) - {nom}"
            )));
            n += 1;
        }
        std::fs::write(chemin, octets)?;
        ecrits += 1;
    }
    Ok((ecrits, manquants))
}

/// Écrit l'export ; rend le compte rendu montré à la personne.
pub fn ecrire(s: &Session, base: &Base, m: &Modele, chemin: &Path) -> anyhow::Result<String> {
    let t = calculer(s, base, m);
    crate::export::ecrire_tableau(chemin, m.contenu.nom(), &t.titres, &t.lignes)?;
    let n = t.lignes.len();
    let mut dit = format!("{n} ligne{} exportée{}", pluriel(n), pluriel(n));
    if m.justificatifs && m.contenu == Contenu::Achats {
        let (e, manque) = ecrire_justificatifs(s, &t.achats, &a_cote(chemin))?;
        dit += &format!(", {e} justificatif{}", pluriel(e));
        if manque > 0 {
            dit += &format!(" ({manque} pas encore sur ce poste)");
        }
    }
    Ok(format!("{dit} : {}", chemin.display()))
}

pub fn pluriel(n: usize) -> &'static str {
    if n > 1 { "s" } else { "" }
}

/// Demande où enregistrer, puis exporte.
pub fn choisir_et_exporter(app: &mut ReelinApp, cx: &mut Context<ReelinApp>) {
    let m = app.exports.modele.clone();
    if !app.peut_exporter(m.contenu.nom(), cx) {
        return;
    }
    let nom = if m.nom.is_empty() {
        m.contenu.nom()
    } else {
        &m.nom
    };
    let ext = if m.csv { "csv" } else { "xlsx" };
    let defaut = reelin_socle::pieces::nom_sur(&format!("{nom} {}.{ext}", app.aujourdhui));
    let rx = cx.prompt_for_new_path(&crate::export::telechargements(), Some(&defaut));
    cx.spawn(async move |this, cx| {
        if let Ok(Ok(Some(chemin))) = rx.await {
            let _ = this.update(cx, |this, cx| {
                let r = match this.cleis.as_ref().map(|c| &c.read(cx).phase) {
                    Some(Phase::Main(s)) => ecrire(s, &this.base, &m, &chemin),
                    _ => return,
                };
                this.toast = Some(r.unwrap_or_else(|e| format!("Export impossible : {e}")));
                cx.notify();
            });
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noms_de_fichiers() {
        assert_eq!(
            a_cote(Path::new("/tmp/Achats 2026.xlsx")),
            Path::new("/tmp/Achats 2026 - justificatifs")
        );
    }
}
