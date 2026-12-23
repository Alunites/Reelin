//! Reelin : les fichiers de l'export et de l'import du catalogue (D-75, L-03) : JSON complet,
//! Excel ou CSV à plat. Le contenu, le plan et l'application sont dans
//! `reelin_core::catalogue_echange` ; ici, la lecture et l'écriture des fichiers, et l'état de
//! l'écran « Importer, exporter ».

use reelin_core::catalogue_echange::{self as ech, COLONNES, Echange, LigneLue, Plan, Source};
use std::path::Path;

/// Le format choisi à l'export.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Format {
    #[default]
    Json,
    Excel,
    Csv,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Format::Json => "json",
            Format::Excel => "xlsx",
            Format::Csv => "csv",
        }
    }
}

/// Un import lu, pas encore écrit.
#[derive(Clone, Debug, Default)]
pub struct ImportEnCours {
    /// Nom du fichier.
    pub fichier: String,
    /// « Exporté de Bac à sable le 21/12 · 46 activités, 9 dossiers · JSON complet ».
    pub resume: String,
    pub source: Option<Source>,
    pub plan: Plan,
    pub cochees: Vec<bool>,
    /// Pour chaque ligne : les devis encore ouverts qui gardent l'ancien prix.
    pub devis: Vec<usize>,
}

/// L'état de l'écran « Importer, exporter » du catalogue.
#[derive(Clone, Debug)]
pub struct EchangeUi {
    pub exporter: bool,
    pub format: Format,
    pub seulement_dossier: bool,
    pub archivees: bool,
    pub historique: bool,
    pub import: Option<ImportEnCours>,
    /// Le filtre de la liste du plan : « modif », « ajout », « refus », « inchangee ».
    pub filtre: &'static str,
}

impl Default for EchangeUi {
    fn default() -> Self {
        Self {
            exporter: false,
            format: Format::Json,
            seulement_dossier: false,
            archivees: true,
            historique: true,
            import: None,
            filtre: "modif",
        }
    }
}

/// Écrit le fichier ; rend le nombre d'activités.
pub fn ecrire(e: &Echange, format: Format, chemin: &Path) -> anyhow::Result<usize> {
    match format {
        Format::Json => {
            std::fs::write(chemin, serde_json::to_string_pretty(e)?)?;
        }
        Format::Csv => {
            let mut out = String::from("\u{feff}");
            out.push_str(&COLONNES.join(";"));
            out.push_str("\r\n");
            for l in ech::tableau(e) {
                out.push_str(&l.iter().map(|c| champ_csv(c)).collect::<Vec<_>>().join(";"));
                out.push_str("\r\n");
            }
            std::fs::write(chemin, out)?;
        }
        Format::Excel => {
            use rust_xlsxwriter::{Format as F, Workbook};
            let mut wb = Workbook::new();
            let ws = wb.add_worksheet();
            ws.set_name("Catalogue")?;
            let gras = F::new().set_bold();
            let euro = F::new().set_num_format("0.00");
            for (c, h) in COLONNES.iter().enumerate() {
                ws.write_string_with_format(0, c as u16, *h, &gras)?;
            }
            for (r, (l, a)) in ech::tableau(e).iter().zip(&e.activites).enumerate() {
                let r = r as u32 + 1;
                for (c, v) in l.iter().enumerate() {
                    let montant = match c {
                        4 => a.prix(),
                        5 => a.cout,
                        _ => None,
                    };
                    match montant {
                        Some(m) => {
                            ws.write_number_with_format(r, c as u16, m as f64 / 100., &euro)?;
                        }
                        None => {
                            ws.write_string(r, c as u16, v)?;
                        }
                    }
                }
            }
            ws.set_freeze_panes(1, 0)?;
            ws.autofit();
            wb.save(chemin)?;
        }
    }
    Ok(e.activites.len())
}

/// Un texte qu'un tableur prendrait pour une formule. Un nombre ou un téléphone n'en est pas une.
fn formule(s: &str) -> bool {
    s.starts_with(['=', '+', '-', '@', '\t', '\r'])
        && (s.starts_with(['=', '@', '\t', '\r'])
            || s.chars()
                .any(|c| !(c.is_ascii_digit() || c.is_whitespace() || "+-.,()€%".contains(c))))
}

/// Un champ de CSV, entre guillemets quand il le faut. Une formule glissée dans un nom est
/// désamorcée par une apostrophe, que `lire_csv` retire.
pub fn champ_csv(s: &str) -> String {
    if formule(s) {
        return champ_csv(&format!("'{s}"));
    }
    if s.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

/// Un CSV relu (guillemets, retours à la ligne dans un champ, « ; » ou « , »).
pub fn lire_csv(texte: &str) -> Vec<Vec<String>> {
    let texte = texte.trim_start_matches('\u{feff}');
    let premiere = texte.lines().next().unwrap_or("");
    let sep = if premiere.matches(';').count() >= premiere.matches(',').count() {
        ';'
    } else {
        ','
    };
    let mut lignes = vec![];
    let mut ligne = vec![];
    let mut champ = String::new();
    let mut guillemets = false;
    let mut it = texte.chars().peekable();
    while let Some(c) = it.next() {
        if guillemets {
            match c {
                '"' if it.peek() == Some(&'"') => {
                    champ.push('"');
                    it.next();
                }
                '"' => guillemets = false,
                c => champ.push(c),
            }
            continue;
        }
        match c {
            '"' => guillemets = true,
            '\r' => {}
            '\n' => {
                ligne.push(std::mem::take(&mut champ));
                lignes.push(std::mem::take(&mut ligne));
            }
            c if c == sep => ligne.push(std::mem::take(&mut champ)),
            c => champ.push(c),
        }
    }
    if !champ.is_empty() || !ligne.is_empty() {
        ligne.push(champ);
        lignes.push(ligne);
    }
    for c in lignes.iter_mut().flatten() {
        if c.strip_prefix('\'').is_some_and(formule) {
            c.remove(0);
        }
    }
    lignes
}

/// Ce qu'un fichier contient : les activités (ou les refus de lecture), les dossiers, la
/// source et un résumé de son origine.
pub struct Lu {
    pub activites: Vec<(usize, LigneLue)>,
    pub dossiers: Vec<String>,
    pub source: Source,
    pub resume: String,
}

/// Lit un fichier du catalogue ; l'extension choisit le format.
pub fn lire(chemin: &Path) -> anyhow::Result<Lu> {
    let ext = chemin
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase)
        .unwrap_or_default();
    match ext.as_str() {
        "json" => {
            let e: Echange = serde_json::from_str(&std::fs::read_to_string(chemin)?)
                .map_err(|e| anyhow::anyhow!("JSON illisible : {e}"))?;
            if e.format != ech::FORMAT {
                anyhow::bail!("ce JSON n'est pas un catalogue exporté par Reelin");
            }
            if e.version > ech::VERSION {
                anyhow::bail!(
                    "catalogue d'une version plus récente de Reelin : mettez l'app à jour"
                );
            }
            let (j, m, a) = reelin_core::jours::ymd(e.quand.div_euclid(86_400));
            let resume = format!(
                "Exporté de {} le {:02}/{:02}/{} · {} activité{}, {} dossier{} · JSON complet",
                if e.origine.is_empty() {
                    "Reelin"
                } else {
                    &e.origine
                },
                a,
                m,
                j,
                e.activites.len(),
                if e.activites.len() > 1 { "s" } else { "" },
                e.dossiers.len(),
                if e.dossiers.len() > 1 { "s" } else { "" },
            );
            Ok(Lu {
                activites: e
                    .activites
                    .into_iter()
                    .enumerate()
                    .map(|(i, a)| (i + 1, Ok(a)))
                    .collect(),
                dossiers: e.dossiers,
                source: Source::Json,
                resume,
            })
        }
        "csv" | "txt" => {
            let lignes = lire_csv(&std::fs::read_to_string(chemin)?);
            tableau(&lignes, "CSV")
        }
        _ => {
            use calamine::{Data, Reader, open_workbook_auto};
            let mut wb = open_workbook_auto(chemin)?;
            let nom = wb
                .sheet_names()
                .first()
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("classeur vide"))?;
            let range = wb.worksheet_range(&nom)?;
            let lignes: Vec<Vec<String>> = range
                .rows()
                .map(|r| {
                    r.iter()
                        .map(|c| match c {
                            // Un montant tapé dans Excel : « 750 », « 750.5 ».
                            Data::Float(f) => format!("{f}"),
                            c => c.to_string().trim().to_owned(),
                        })
                        .collect()
                })
                .collect();
            tableau(&lignes, "Excel")
        }
    }
}

fn tableau(lignes: &[Vec<String>], quoi: &str) -> anyhow::Result<Lu> {
    let activites = ech::depuis_tableau(lignes).map_err(|e| anyhow::anyhow!(e))?;
    let n = activites.len();
    Ok(Lu {
        activites,
        dossiers: vec![],
        source: Source::Tableau,
        resume: format!(
            "Tableau {quoi} · {n} ligne{} · prix, coûts, noms et textes à plat",
            if n > 1 { "s" } else { "" }
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use reelin_core::catalogue::{Catalogue, DossierCat};
    use reelin_core::catalogue_echange::{Choix, Sorte, planifier};
    use reelin_core::facturation::{Activity, Rates, Unit};

    #[test]
    fn formules_desamorcees() {
        for f in ["=1+2", "@SUM(A1)", "-cmd|x", "+A1;B", "=HYPERLINK(\"x\")"] {
            let c = champ_csv(f);
            assert!(c.trim_start_matches('"').starts_with('\''), "{c}");
            assert_eq!(lire_csv(&format!("{c};b\n"))[0][0], f);
        }
        for n in ["-12,50", "+33 6 00 00 00 00", "- 1 200 €", "l'été", "'70"] {
            assert_eq!(champ_csv(n), n);
            assert_eq!(lire_csv(&format!("{n};b\n"))[0][0], n);
        }
    }

    #[test]
    fn trois_formats_relus_sans_changement() {
        let r = Rates {
            activities: vec![Activity {
                id: "a".into(),
                name: "Montage; image \"et\" son".into(),
                unit: Unit::Day,
                day: Some(55_050),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut c = Catalogue {
            dossiers: vec![DossierCat {
                part: None,
                id: "p".into(),
                nom: "Post-production".into(),
                parent: None,
            }],
            ..Default::default()
        };
        let f = c.fiche_mut("a");
        f.code = "POS-001".into();
        f.dossier = Some("p".into());
        f.cout = Some(30_000);
        f.texte = "Montage image et son,\nallers-retours compris.".into();
        let e = ech::exporter(&r, &c, &Choix::default(), "Essai", 1_797_000_000_000);
        let dir = std::env::temp_dir().join(format!("reelin-cat-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in [Format::Json, Format::Excel, Format::Csv] {
            let chemin = dir.join(format!("catalogue.{}", f.extension()));
            assert_eq!(ecrire(&e, f, &chemin).unwrap(), 1);
            let lu = lire(&chemin).unwrap();
            let p = planifier(&r, &c, &lu.activites, &lu.dossiers, lu.source);
            assert_eq!(p.lignes.len(), 1, "{f:?}");
            assert_eq!(
                p.lignes[0].sorte,
                Sorte::Inchangee,
                "{f:?} {:?}",
                p.lignes[0]
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
