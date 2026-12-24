//! Écriture d'un tableau en Excel (.xlsx) ou en CSV, et export des pistes avec les colonnes que
//! l'import relit : un fichier exporté se réimporte sans réglage.

use crate::app::ReelinApp;
use gpui_kit::Context;
use reelin_core::Base;
use reelin_core::export::Cellule;
use reelin_socle::catalogue_fichiers::champ_csv;
use std::path::{Path, PathBuf};

pub const COLONNES: [&str; 12] = [
    "Prénom",
    "NOM",
    "Poste",
    "Société",
    "E-mail",
    "Profil LinkedIn",
    "Marque",
    "Étape",
    "Responsable",
    "Compte d'envoi",
    "Prochaine action",
    "Échéance",
];

/// Une ligne par piste (personnes opposées comprises, signalées en Étape).
pub fn lignes(base: &Base, permise: impl Fn(&reelin_core::Piste) -> bool) -> Vec<[String; 12]> {
    let mut v: Vec<[String; 12]> = base
        .pistes
        .values()
        .filter(|l| permise(l))
        .map(|l| {
            let p = base.personnes.get(&l.personne).cloned().unwrap_or_default();
            [
                p.prenom.clone(),
                p.nom.clone(),
                p.poste.clone(),
                base.nom_societe(p.societe.as_deref()),
                p.email.clone(),
                p.linkedin.clone(),
                base.nom_marque(&l.marque),
                if p.opposee.is_some() {
                    "Ne plus contacter".to_owned()
                } else {
                    l.statut.libelle().to_owned()
                },
                l.responsable.clone(),
                l.envoi.clone(),
                l.action.clone(),
                l.echeance.clone().unwrap_or_default(),
            ]
        })
        .collect();
    v.sort_by(|a, b| (a[6].as_str(), a[1].as_str()).cmp(&(b[6].as_str(), b[1].as_str())));
    v
}

/// Écrit un tableau ; l'extension choisit le format (`.csv`, sinon Excel).
pub fn ecrire_tableau(
    chemin: &Path,
    feuille: &str,
    titres: &[&str],
    lignes: &[Vec<Cellule>],
) -> anyhow::Result<()> {
    let csv = chemin
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("csv"));
    if csv {
        let mut out = String::from("\u{feff}");
        let mut ligne = |v: Vec<String>| {
            out.push_str(&v.join(";"));
            out.push_str("\r\n");
        };
        ligne(titres.iter().map(|t| champ_csv(t)).collect());
        for l in lignes {
            ligne(l.iter().map(|c| champ_csv(&c.en_texte())).collect());
        }
        std::fs::write(chemin, out)?;
        return Ok(());
    }
    use rust_xlsxwriter::{Format, Workbook};
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    ws.set_name(feuille)?;
    let gras = Format::new().set_bold();
    let euros = Format::new().set_num_format("#,##0.00");
    let jour = Format::new().set_num_format("dd/mm/yyyy");
    for (c, h) in titres.iter().enumerate() {
        ws.write_string_with_format(0, c as u16, *h, &gras)?;
    }
    for (r, l) in lignes.iter().enumerate() {
        for (c, v) in l.iter().enumerate() {
            let (r, c) = (r as u32 + 1, c as u16);
            match v {
                Cellule::Vide => {}
                Cellule::Texte(s) => {
                    ws.write_string(r, c, s)?;
                }
                Cellule::Montant(m) => {
                    ws.write_number_with_format(r, c, *m as f64 / 100., &euros)?;
                }
                // Excel compte les jours depuis le 30/12/1899.
                Cellule::Date(j) => {
                    ws.write_number_with_format(r, c, (*j + 25_569) as f64, &jour)?;
                }
                Cellule::Nombre(n) => {
                    ws.write_number(r, c, *n)?;
                }
            }
        }
    }
    ws.set_freeze_panes(1, 0)?;
    ws.autofit();
    wb.save(chemin)?;
    Ok(())
}

/// Écrit les pistes ; rend leur nombre.
pub fn ecrire(
    base: &Base,
    chemin: &Path,
    permise: impl Fn(&reelin_core::Piste) -> bool,
) -> anyhow::Result<usize> {
    let lignes: Vec<Vec<Cellule>> = lignes(base, permise)
        .into_iter()
        .map(|l| l.into_iter().map(Cellule::Texte).collect())
        .collect();
    ecrire_tableau(chemin, "Pistes", &COLONNES, &lignes)?;
    Ok(lignes.len())
}

/// Le dossier des téléchargements, où un export se range par défaut.
pub fn telechargements() -> PathBuf {
    directories::UserDirs::new()
        .and_then(|u| u.download_dir().map(|d| d.to_path_buf()))
        .unwrap_or_else(std::env::temp_dir)
}

impl ReelinApp {
    /// Le droit d'exporter de l'organisation, demandé et noté ; le refus se dit.
    pub fn peut_exporter(&mut self, quoi: &str, cx: &mut Context<Self>) -> bool {
        let Some(c) = self.cleis.clone() else {
            return false;
        };
        let r = c.update(cx, |c, cx| c.exporter(quoi.to_owned(), cx));
        if let Err(e) = r {
            self.toast = Some(e.into());
            cx.notify();
        }
        r.is_ok()
    }
}

/// Demande où enregistrer, puis exporte.
pub fn choisir_et_exporter(app: &mut ReelinApp, cx: &mut Context<ReelinApp>) {
    if !app.peut_exporter("pistes", cx) {
        return;
    }
    let rx = cx.prompt_for_new_path(&telechargements(), Some("Pistes Reelin.xlsx"));
    cx.spawn(async move |this, cx| {
        if let Ok(Ok(Some(chemin))) = rx.await {
            let _ = this.update(cx, |this, cx| {
                this.toast = Some(
                    match ecrire(&this.base, &chemin, |l| this.piste_permise(l, cx)) {
                        Ok(n) => format!("{n} pistes exportées : {}", chemin.display()),
                        Err(e) => format!("Export impossible : {e}"),
                    },
                );
                cx.notify();
            });
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use reelin_core::importation::{Correspondances, Plan, lire, reconnaitre};

    #[test]
    fn export_puis_import() {
        let mut b = reelin_core::Base::default();
        reelin_core::demo::remplir(&mut b, 1_797_000_000_000);
        let dir = std::env::temp_dir().join(format!("reelin-export-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for nom in ["pistes.xlsx", "pistes.csv"] {
            let f = dir.join(nom);
            let n = super::ecrire(&b, &f, |_| true).unwrap();
            assert_eq!(n, b.pistes.len());
            let feuilles = crate::import::lire_fichier(&f).unwrap();
            let appris = Correspondances::default();
            let lecture = reconnaitre(&feuilles[0], &appris).unwrap();
            assert!(lecture.inconnus.is_empty(), "{:?}", lecture.inconnus);
            let lignes = lire(&feuilles[0], &lecture);
            assert_eq!(lignes.len(), n, "{nom}");
            assert!(lignes.iter().any(|p| p.societe == "Atelier Lumen"));
            // Réimporté dans la même base : tout est déjà connu.
            let plan = Plan::nouveau(&b, nom, lignes, appris, reelin_core::Origine::Import);
            assert_eq!(plan.comptes().doublons, n, "{nom}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
