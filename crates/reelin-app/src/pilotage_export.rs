//! Le Pilotage hors de l'écran : le graphique en image, la page en PDF. Les mêmes chiffres que
//! l'écran (`pilotage::Page`), sur fond clair.

use crate::pilotage::{Colonne, Page, court, echelle};
use reelin_docs::Sheet;
use resvg::{tiny_skia, usvg};
use std::fmt::Write;

const FACTURE: [u8; 3] = [0x4b, 0x4a, 0x78];
const EN_COURS: [u8; 3] = [0xb9, 0xb8, 0xdb];
const PROBABLE: [u8; 3] = [0xe6, 0xe5, 0xf3];
const MARGE: [u8; 3] = [0x3f, 0x8f, 0x6b];
const N1: [u8; 3] = [0xa3, 0xa3, 0xa3];

/// Un rectangle du graphique : x, haut, largeur, hauteur, couleur.
type Rect = (f32, f32, f32, f32, [u8; 3]);

struct Trace {
    rects: Vec<Rect>,
    /// Graduations : hauteur, texte.
    axe: Vec<(f32, String)>,
    /// Objectifs : x, y, largeur.
    objectifs: Vec<(f32, f32, f32)>,
    /// Noms des colonnes : milieu, texte.
    noms: Vec<(f32, String)>,
}

/// Le graphique, dans un cadre de `w` × `h` : la même géométrie pour l'image et le PDF.
fn tracer(cols: &[Colonne], x0: f32, y0: f32, w: f32, h: f32) -> Trace {
    let (pas, max) = echelle(cols);
    let y = |v: i64| y0 + h - v.max(0) as f32 / max as f32 * h;
    let part = w / cols.len().max(1) as f32;
    let large = (part * 0.4).min(h * 0.3);
    let mut t = Trace {
        rects: vec![],
        axe: (0..)
            .map(|i| i * pas)
            .take_while(|v| *v <= max)
            .map(|v| (y(v), court(v)))
            .collect(),
        objectifs: vec![],
        noms: vec![],
    };
    for (i, c) in cols.iter().enumerate() {
        let milieu = x0 + part * (i as f32 + 0.5);
        let x = milieu - large / 2.;
        let mut bas = 0;
        for (v, couleur) in [
            (c.g.facture, FACTURE),
            (c.g.en_cours, EN_COURS),
            (c.g.probable, PROBABLE),
        ] {
            if v > 0 {
                t.rects
                    .push((x, y(bas + v), large, y(bas) - y(bas + v), couleur));
                bas += v;
            }
        }
        let fin = large / 3.;
        if c.g.marge > 0 {
            t.rects.push((
                x + large + 2.,
                y(c.g.marge),
                fin,
                y(0) - y(c.g.marge),
                MARGE,
            ));
        }
        if let Some(v) = c.n1.filter(|v| *v > 0) {
            t.rects.push((x - fin - 2., y(v), fin, y(0) - y(v), N1));
        }
        if let Some(o) = c.objectif {
            t.objectifs.push((milieu - part * 0.45, y(o), part * 0.9));
        }
        t.noms.push((milieu, c.nom.clone()));
    }
    t
}

fn legende(page: &Page) -> Vec<(String, [u8; 3])> {
    let mut v = vec![
        ("Facturé".to_owned(), FACTURE),
        ("En cours".into(), EN_COURS),
        ("Probable".into(), PROBABLE),
        ("Marge brute".into(), MARGE),
    ];
    if let Some(c) = &page.compare {
        v.push((format!("Facturé {c}"), N1));
    }
    if page.colonnes.iter().any(|c| c.objectif.is_some()) {
        v.push(("Objectif".into(), [0, 0, 0]));
    }
    v
}

/// Le graphique, en image de 1600 × 900.
pub fn png(page: &Page) -> anyhow::Result<Vec<u8>> {
    let texte = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let hexa = |c: [u8; 3]| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
    let mut s = String::from(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="900" font-family="Geist"><rect width="1600" height="900" fill="#ffffff"/>"##,
    );
    write!(
        s,
        r##"<text x="80" y="82" font-size="34" font-weight="600">{}</text><text x="80" y="120" font-size="22" fill="#666666">{}</text>"##,
        texte(page.titre),
        texte(&page.sous)
    )?;
    let t = tracer(&page.colonnes, 160., 230., 1360., 560.);
    for (y, n) in &t.axe {
        write!(
            s,
            r##"<rect x="160" y="{y}" width="1360" height="1" fill="#dddddd"/><text x="146" y="{}" font-size="18" fill="#777777" text-anchor="end">{}</text>"##,
            y + 6.,
            texte(n)
        )?;
    }
    for (x, y, w, h, c) in &t.rects {
        write!(
            s,
            r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{}"/>"##,
            hexa(*c)
        )?;
    }
    for (x, y, w) in &t.objectifs {
        write!(
            s,
            r##"<rect x="{x}" y="{}" width="{w}" height="3" fill="#111111"/>"##,
            y - 1.5
        )?;
    }
    for (x, n) in &t.noms {
        write!(
            s,
            r##"<text x="{x}" y="828" font-size="20" fill="#444444" text-anchor="middle">{}</text>"##,
            texte(n)
        )?;
    }
    for (i, (n, c)) in legende(page).into_iter().enumerate() {
        let x = 160 + i * 190;
        write!(
            s,
            r##"<rect x="{x}" y="160" width="18" height="18" rx="3" fill="{}"/><text x="{}" y="175" font-size="18" fill="#444444">{n}</text>"##,
            hexa(c),
            x + 26
        )?;
    }
    s += "</svg>";
    let mut o = usvg::Options::default();
    let polices = o.fontdb_mut();
    polices.load_font_data(reelin_docs::REGULAR.to_vec());
    polices.load_font_data(reelin_docs::BOLD.to_vec());
    let arbre = usvg::Tree::from_str(&s, &o)?;
    let mut image =
        tiny_skia::Pixmap::new(1600, 900).ok_or_else(|| anyhow::anyhow!("image trop grande"))?;
    resvg::render(
        &arbre,
        tiny_skia::Transform::identity(),
        &mut image.as_mut(),
    );
    Ok(image.encode_png()?)
}

/// La page : tuiles, graphique (vue d'ensemble) et tableau.
pub fn pdf(page: &Page, titres: &[&str], lignes: &[Vec<String>]) -> Vec<u8> {
    const G: f32 = 42.;
    let w = Sheet::W - 2. * G;
    let rgb = |c: [u8; 3]| c.map(|v| f32::from(v) / 255.);
    let mut s = Sheet::new();
    s.text(true, 16., 0., G, 60., page.titre);
    s.text(false, 9., 0.4, G, 76., &page.sous);
    let part = w / page.tuiles.len().max(1) as f32;
    for (i, k) in page.tuiles.iter().enumerate() {
        let x = G + part * i as f32;
        s.text(false, 7.5, 0.4, x, 106., k.nom);
        s.text(true, 12., 0., x, 122., &k.valeur);
        for (j, l) in s
            .wrap(false, 6.5, &k.sous, part - 6.)
            .iter()
            .take(2)
            .enumerate()
        {
            s.text(false, 6.5, 0.5, x, 134. + 8. * j as f32, l);
        }
    }
    let mut y = 170.;
    if page.groupes.is_empty() && page.controle.is_empty() {
        let t = tracer(&page.colonnes, G + 36., y + 24., w - 36., 200.);
        let mut x = G + 36.;
        for (n, c) in legende(page) {
            s.fill_rgb(x, y, 7., 7., rgb(c));
            s.text(false, 7.5, 0.3, x + 11., y + 6.5, &n);
            x += 22. + s.width(false, 7.5, &n);
        }
        for (h, n) in &t.axe {
            s.line(G + 36., *h, G + w, *h, 0.87);
            s.text_right(false, 7., 0.45, G + 30., h + 2.5, n);
        }
        for (x, top, l, h, c) in &t.rects {
            s.fill_rgb(*x, *top, *l, *h, rgb(*c));
        }
        for (x, top, l) in &t.objectifs {
            s.fill(*x, top - 0.6, *l, 1.2, 0.);
        }
        for (x, n) in &t.noms {
            let l = s.width(false, 7.5, n);
            s.text(false, 7.5, 0.3, x - l / 2., y + 238., n);
        }
        y += 270.;
    }
    let autres = titres.len().saturating_sub(1).max(1) as f32;
    let nom = w * 0.26;
    let large = (w - nom) / autres;
    let tete = |s: &mut Sheet, y: f32| {
        for (i, t) in titres.iter().enumerate() {
            if i == 0 {
                s.text(true, 7.5, 0.3, G, y, t);
            } else {
                s.text_right(true, 7.5, 0.3, G + nom + large * i as f32, y, t);
            }
        }
        s.line(G, y + 5., G + w, y + 5., 0.6);
    };
    tete(&mut s, y);
    for l in lignes {
        y += 18.;
        if y > Sheet::H - 50. {
            s.new_page();
            y = 60.;
            tete(&mut s, y);
            y += 18.;
        }
        for (i, v) in l.iter().enumerate() {
            if i == 0 {
                let v = s.wrap(false, 8.5, v, nom).into_iter().next();
                s.text(false, 8.5, 0., G, y, v.as_deref().unwrap_or_default());
            } else {
                s.text_right(false, 8.5, 0., G + nom + large * i as f32, y, v);
            }
        }
        s.line(G, y + 5., G + w, y + 5., 0.9);
    }
    s.finish(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pilotage::Groupe;

    #[test]
    fn l_image_et_le_pdf_s_ecrivent() {
        let page = Page {
            titre: "Chiffre d'affaires et marge",
            sous: "Exercice 2026-27 · Exemple & Fils".into(),
            tuiles: vec![],
            colonnes: vec![Colonne {
                nom: "nov. à févr.".into(),
                mois: (0, 4),
                g: Groupe {
                    facture: 1_800_000,
                    en_cours: 600_000,
                    probable: 300_000,
                    marge: 1_200_000,
                    ca_marge: 2_400_000,
                    ..Default::default()
                },
                n1: Some(900_000),
                objectif: Some(3_000_000),
            }],
            objectifs: vec![],
            groupes: vec![],
            colonnes_groupes: 7,
            compare: Some("2025-26".into()),
            controle: vec![],
        };
        let image = png(&page).unwrap();
        let pdf = pdf(
            &page,
            &["Période", "Facturé"],
            &vec![vec!["nov.".into(), "18000,00".into()]; 80],
        );
        assert!(image.starts_with(b"\x89PNG") && pdf.starts_with(b"%PDF"));
        if let Ok(d) = std::env::var("REELIN_VOIR") {
            std::fs::write(format!("{d}/pilotage.png"), image).unwrap();
            std::fs::write(format!("{d}/pilotage.pdf"), pdf).unwrap();
        }
    }
}
