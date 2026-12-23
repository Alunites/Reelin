//! Export des pistes en Excel (.xlsx) ou en CSV, avec les colonnes que l'import relit : un
//! fichier exporté se réimporte sans réglage.

use crate::app::ReelinApp;
use gpui_kit::Context;
use reelin_core::Base;
use std::path::Path;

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
pub fn lignes(base: &Base) -> Vec<[String; 12]> {
    let mut v: Vec<[String; 12]> = base
        .pistes
        .values()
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

fn csv_champ(s: &str) -> String {
    if s.contains([';', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

/// Écrit le fichier ; l'extension choisit le format (`.csv`, sinon Excel).
pub fn ecrire(base: &Base, chemin: &Path) -> anyhow::Result<usize> {
    let lignes = lignes(base);
    let csv = chemin
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("csv"));
    if csv {
        let mut out = String::from("\u{feff}");
        out.push_str(&COLONNES.join(";"));
        out.push_str("\r\n");
        for l in &lignes {
            out.push_str(&l.iter().map(|c| csv_champ(c)).collect::<Vec<_>>().join(";"));
            out.push_str("\r\n");
        }
        std::fs::write(chemin, out)?;
    } else {
        use rust_xlsxwriter::{Format, Workbook};
        let mut wb = Workbook::new();
        let ws = wb.add_worksheet();
        ws.set_name("Pistes")?;
        let gras = Format::new().set_bold();
        for (c, h) in COLONNES.iter().enumerate() {
            ws.write_string_with_format(0, c as u16, *h, &gras)?;
        }
        for (r, l) in lignes.iter().enumerate() {
            for (c, v) in l.iter().enumerate() {
                ws.write_string(r as u32 + 1, c as u16, v)?;
            }
        }
        ws.set_freeze_panes(1, 0)?;
        ws.autofit();
        wb.save(chemin)?;
    }
    Ok(lignes.len())
}

/// Demande où enregistrer, puis exporte.
pub fn choisir_et_exporter(cx: &mut Context<ReelinApp>) {
    let dir = directories::UserDirs::new()
        .and_then(|u| u.download_dir().map(|d| d.to_path_buf()))
        .unwrap_or_else(std::env::temp_dir);
    let rx = cx.prompt_for_new_path(&dir, Some("Pistes Reelin.xlsx"));
    cx.spawn(async move |this, cx| {
        if let Ok(Ok(Some(chemin))) = rx.await {
            let _ = this.update(cx, |this, cx| {
                this.toast = Some(match ecrire(&this.base, &chemin) {
                    Ok(n) => format!("{n} pistes exportées : {}", chemin.display()),
                    Err(e) => format!("Export impossible : {e}"),
                });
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
            let n = super::ecrire(&b, &f).unwrap();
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
