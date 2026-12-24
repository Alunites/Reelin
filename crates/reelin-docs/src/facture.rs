//! Quotes and invoices as PDF (D-245): the company and the client, the lines by section, the
//! totals by VAT rate, the mentions; an invoice carries its Factur-X XML (EN 16931) in a PDF/A-3.

use crate::{Attachment, Face, Op, PAGE_H, Picture, Sheet};
use reelin_core::facturation::*;

const LEFT: f32 = 50.;
const RIGHT: f32 = Sheet::W - 50.;

/// What a document prints, read by the app from the record (its words already translated).
pub struct Printed<'a> {
    pub title: String,
    pub number: &'a str,
    pub date: String,
    /// "Valid until …", "Due …".
    pub when: String,
    pub company: &'a Settings,
    pub client: &'a Party,
    pub lines: &'a [Line],
    pub labels: Labels,
    pub notes: &'a str,
    pub mentions: Vec<String>,
    pub currency: &'a str,
    pub money: &'a dyn Fn(i64) -> String,
    pub qty: &'a dyn Fn(i64) -> String,
    pub unit: &'a dyn Fn(Unit) -> String,
    pub pct: &'a dyn Fn(u32) -> String,
    /// Reelin (maquette « PdfDevis », 19/12/2026) : l'habillage de la marque. Aucun : la mise en
    /// page d'avant (société en haut à gauche, sans logo ni pied de page).
    pub en_tete: Option<EnTete<'a>>,
    /// Reelin (maquette « DevisEditeur2 ») : la remise commerciale du devis (points de base),
    /// son objet et son introduction, imprimés sous le client. Facture : 0 et vides.
    pub remise: u32,
    pub objet: &'a str,
    pub introduction: &'a str,
}

/// L'habillage d'un document : le logo et la mention de la marque en haut à gauche, sa couleur
/// (filet sous l'en-tête, titres des sections, filet du total), le dossier et son responsable
/// sous les dates, un pied de page sur chaque page (mention de la marque, ligne légale), les CGV
/// imprimées à la suite.
pub struct EnTete<'a> {
    pub logo: Option<Picture>,
    /// Polices de la marque (fichiers TrueType ou OpenType) : le texte, les titres.
    pub polices: [Option<&'a [u8]>; 2],
    pub mention: &'a str,
    pub couleur: Option<[f32; 3]>,
    /// « Dossier 6010 · Responsable : … » (vide : rien).
    pub dossier: String,
    /// Pied de page, première ligne : la mention et le pied de page de la marque.
    pub pied: String,
    /// Pied de page, seconde ligne : raison sociale, forme, capital, SIREN, TVA, adresse.
    pub legal: String,
    pub cgv: &'a str,
    /// « Émetteur », « Conditions générales de vente ».
    pub emetteur: String,
    pub cgv_titre: String,
    /// Maquette « PdfMentions » : « Superficiel est une marque d'Alunites SAS », sous le logo
    /// (vide : documents sans marque) ; dans le bloc Émetteur, la forme et le capital
    /// (« SAS au capital de 10 000 € ») et le RCS (« RCS Lyon »).
    pub marque_de: String,
    pub capital: String,
    pub rcs: String,
}

/// The words of the document, in the user's language.
pub struct Labels {
    pub client: String,
    pub description: String,
    pub unit: String,
    pub qty: String,
    pub price: String,
    pub discount: String,
    pub total: String,
    pub excl: String,
    pub vat: String,
    pub incl: String,
    pub page: String,
    pub siren: String,
    pub vat_number: String,
    pub iban: String,
    /// « Remise commerciale », « Total HT après remise », « Options non comprises », « Offert »,
    /// « Sous-total », « en option », « HT ».
    pub remise: String,
    pub apres_remise: String,
    pub options: String,
    pub offert: String,
    pub sous_total: String,
    pub en_option: String,
    pub excl_court: String,
}

/// Ce que le Factur-X emporte : la facture, l'entreprise, la facture qu'un avoir corrige, et le
/// nom de la marque (vide : aucun).
pub type Jointe<'a> = (&'a Invoice, &'a Settings, Option<&'a Invoice>, &'a str);

/// The PDF, with its Factur-X XML when `attach` gives the invoice.
pub fn document(p: &Printed, attach: Option<Jointe>) -> Vec<u8> {
    let d = feuille(p);
    let attachment = attach.map(|(inv, s, corrige, marque)| Attachment {
        name: "factur-x.xml".into(),
        mime: "text/xml".into(),
        data: reelin_core::facturation::cii_xml(inv, s, corrige, marque).into_bytes(),
        xmp: xmp(&p.title, p.number),
    });
    d.finish(attachment)
}

/// Les lignes d'un descriptif (aucune s'il est vide).
fn lignes_de(d: &Sheet, texte: &str, largeur: f32) -> Vec<String> {
    if texte.trim().is_empty() {
        return vec![];
    }
    texte
        .trim()
        .lines()
        .flat_map(|p| d.wrap(false, 8.5, p, largeur))
        .collect()
}

/// The pages of the document, as the PDF draws them: the preview of the quote editor
/// (Reelin, 18/12/2026) draws the same operations, so what it shows is the PDF.
pub fn pages(p: &Printed) -> Pages {
    let d = feuille(p);
    let polices = d.traits();
    Pages {
        pages: d.l.pages,
        images: d.l.images,
        polices,
    }
}

/// Les pages d'un document, les images qu'elles dessinent, les polices de la marque (texte,
/// titres).
#[derive(Default)]
pub struct Pages {
    pub pages: Vec<Vec<Op>>,
    pub images: Vec<Picture>,
    pub polices: [Option<crate::Trait>; 2],
}

/// The document laid out on its sheet.
fn feuille<'a>(p: &Printed<'a>) -> Sheet<'a> {
    let mut d = Sheet::new();
    if let Some(e) = &p.en_tete {
        d.polices(e.polices[0], e.polices[1]);
    }
    let ink = 0.1;
    let muted = 0.42;
    let c = p.company;
    let couleur = p.en_tete.as_ref().and_then(|e| e.couleur);
    // Reelin, habillage de la marque : logo et mention à gauche, documents à droite, filet de
    // couleur, puis émetteur et client côte à côte.
    let mut top = 60.;
    let mut client_top = None;
    if let Some(e) = &p.en_tete {
        let mut ly = 40.;
        match &e.logo {
            Some(pic) => {
                let r = (150. / pic.width as f32).min(46. / pic.height as f32);
                let (w, h) = (pic.width as f32 * r, pic.height as f32 * r);
                d.image(pic, LEFT, ly, w, h);
                ly += h + 14.;
            }
            None => {
                ly += 14.;
                d.text(true, 13., ink, LEFT, ly, &c.legal_name);
                ly += 16.;
            }
        }
        if !e.marque_de.is_empty() {
            d.text(false, 8.5, muted, LEFT, ly, &e.marque_de);
            ly += 12.;
        }
        if !e.mention.is_empty() {
            d.text(false, 9., muted, LEFT, ly, e.mention);
            ly += 6.;
        }
        if !e.dossier.is_empty() {
            let t = if p.when.is_empty() { 109. } else { 122. };
            d.text_right(false, 9., muted, RIGHT, t, &e.dossier);
        }
        let rule = ly.max(132.);
        match couleur {
            Some(rgb) => d.fill_rgb(LEFT, rule, RIGHT - LEFT, 2., rgb),
            None => d.fill(LEFT, rule, RIGHT - LEFT, 1.2, 0.25),
        }
        top = rule + 24.;
        client_top = Some(top);
        d.text(false, 8.5, muted, LEFT, top, &e.emetteur.to_uppercase());
        top += 15.;
        d.text(true, 11., ink, LEFT, top, &c.legal_name);
        if !e.capital.is_empty() {
            top += 13.;
            d.text(false, 9., muted, LEFT, top, &e.capital);
        }
    } else {
        // The company, at the left.
        d.text(true, 13., ink, LEFT, top, &c.legal_name);
    }
    for l in c
        .address
        .split([',', '\n'])
        .map(str::trim)
        .filter(|l| !l.is_empty())
    {
        top += 13.;
        d.text(false, 9., muted, LEFT, top, l);
    }
    if !c.siren.is_empty() {
        top += 13.;
        let mut ids = if c.siret.is_empty() {
            format!("{} {}", p.labels.siren, c.siren)
        } else {
            format!("{} {} · SIRET {}", p.labels.siren, c.siren, c.siret)
        };
        if let Some(e) = p.en_tete.as_ref().filter(|e| !e.rcs.is_empty()) {
            ids.push_str(&format!(" · {}", e.rcs));
        }
        d.text(false, 9., muted, LEFT, top, &ids);
    }
    if !c.vat_number.is_empty() {
        top += 13.;
        d.text(
            false,
            9.,
            muted,
            LEFT,
            top,
            &format!("{} {}", p.labels.vat_number, c.vat_number),
        );
    }
    // The document, at the right.
    d.text_right(true, 18., ink, RIGHT, 64., &p.title);
    d.text_right(false, 10., muted, RIGHT, 82., p.number);
    d.text_right(false, 9., muted, RIGHT, 96., &p.date);
    if !p.when.is_empty() {
        d.text_right(false, 9., muted, RIGHT, 109., &p.when);
    }
    // The client.
    let mut ct = client_top.unwrap_or(top.max(120.) + 28.);
    let cx = 330.;
    d.text(false, 8.5, muted, cx, ct, &p.labels.client.to_uppercase());
    ct += 15.;
    let name = if p.client.legal_name.is_empty() {
        &p.client.name
    } else {
        &p.client.legal_name
    };
    d.text(true, 11., ink, cx, ct, name);
    if !p.client.person.is_empty() {
        ct += 13.;
        d.text(false, 9., muted, cx, ct, &p.client.person);
    }
    for l in p
        .client
        .address
        .split([',', '\n'])
        .map(str::trim)
        .filter(|l| !l.is_empty())
    {
        ct += 13.;
        d.text(false, 9., muted, cx, ct, l);
    }
    if !p.client.siren.is_empty() {
        ct += 13.;
        d.text(
            false,
            9.,
            muted,
            cx,
            ct,
            &format!("{} {}", p.labels.siren, p.client.siren),
        );
    }
    if !p.client.vat_number.is_empty() {
        ct += 13.;
        d.text(
            false,
            9.,
            muted,
            cx,
            ct,
            &format!("{} {}", p.labels.vat_number, p.client.vat_number),
        );
    }
    // The lines.
    // 18/12/2026 : la colonne Total HT élargie ; « — » de la remise recouvrait le début des
    // montants à quatre chiffres (« 1 950,00 » barré en apparence).
    let cols = [LEFT, 265., 293., 333., 415., RIGHT];
    let mut y = ct.max(top) + 40.;
    if !p.objet.trim().is_empty() {
        for r in d.wrap(true, 11., p.objet.trim(), RIGHT - LEFT) {
            d.text(true, 11., ink, LEFT, y, &r);
            y += 15.;
        }
        y += 4.;
    }
    if !p.introduction.trim().is_empty() {
        for para in p.introduction.trim().lines() {
            for r in d.wrap(false, 9.5, para, RIGHT - LEFT) {
                d.text(false, 9.5, ink, LEFT, y, &r);
                y += 13.5;
            }
        }
        y += 6.;
    }
    if !p.objet.trim().is_empty() || !p.introduction.trim().is_empty() {
        y += 14.;
    }
    let head = |d: &mut Sheet, y: f32| {
        d.fill(LEFT - 6., y - 12., RIGHT - LEFT + 12., 18., 0.94);
        d.text(true, 8.5, muted, cols[0], y, &p.labels.description);
        d.text(true, 8.5, muted, cols[1], y, &p.labels.unit);
        d.text_right(true, 8.5, muted, cols[2] + 35., y, &p.labels.qty);
        d.text_right(true, 8.5, muted, cols[3] + 62., y, &p.labels.price);
        d.text_right(true, 8.5, muted, cols[4] + 40., y, &p.labels.discount);
        d.text_right(true, 8.5, muted, cols[5], y, &p.labels.total);
    };
    head(&mut d, y);
    y += 22.;
    // Reelin (maquette « DevisEditeur2 », 19/12/2026) : sections et sous-sections avec leur
    // sous-total et leur descriptif, lignes en retrait, ligne offerte, section en option (hors
    // total), saut de page avant une section, section montrée par son total seul.
    let bas = Sheet::H - if p.en_tete.is_some() { 170. } else { 150. };
    let mut masque_jusqua = 0;
    let mut dans_option = 0;
    for (i, l) in p.lines.iter().enumerate() {
        if i < masque_jusqua {
            continue;
        }
        let parent = section_de(p.lines, i);
        let retrait = match parent.map(|k| p.lines[k].sous) {
            Some(true) => 22.,
            Some(false) => 11.,
            None => 0.,
        };
        let largeur = cols[1] - cols[0] - 10. - retrait;
        if l.kind == LineKind::Section {
            let fin = fin_section(p.lines, i);
            if l.option && i >= dans_option {
                dans_option = fin;
            }
            let retrait = if l.sous { 11. } else { 0. };
            let titre = if l.sous {
                l.description.clone()
            } else {
                l.description.to_uppercase()
            };
            let desc = lignes_de(&d, &l.texte, RIGHT - LEFT - 150. - retrait);
            let h = 22. + 12. * desc.len() as f32;
            if (l.saut && y > 140.) || y + h + 18. > bas {
                d.new_page();
                y = 70.;
                head(&mut d, y);
                y += 22.;
            }
            y += 4.;
            let taille = if l.sous { 9.5 } else { 10. };
            match couleur {
                Some(rgb) if !l.sous => d.text_rgb(true, taille, rgb, cols[0] + retrait, y, &titre),
                _ => d.text(true, taille, ink, cols[0] + retrait, y, &titre),
            }
            if l.option {
                let w = d.width(true, taille, &titre);
                d.text(
                    false,
                    8.,
                    muted,
                    cols[0] + retrait + w + 8.,
                    y,
                    &format!("({})", p.labels.en_option),
                );
            }
            if !l.sans_sous_total {
                d.text_right(
                    true,
                    taille,
                    ink,
                    cols[5],
                    y,
                    &(p.money)(sous_total(p.lines, i)),
                );
                d.text_right(false, 8., muted, cols[4] + 40., y, &p.labels.sous_total);
            }
            for r in &desc {
                y += 12.;
                d.text(false, 8.5, muted, cols[0] + retrait, y, r);
            }
            y += 18.;
            if l.total_seul {
                masque_jusqua = fin;
                d.line(LEFT - 6., y - 10., RIGHT + 6., y - 10., 0.88);
            }
            continue;
        }
        let rows = d.wrap(false, 9.5, &l.description, largeur);
        let desc = lignes_de(&d, &l.texte, largeur);
        let h = 14. * rows.len().max(1) as f32 + 12. * desc.len() as f32 + 4.;
        if y + h > bas {
            d.new_page();
            y = 70.;
            head(&mut d, y);
            y += 22.;
        }
        let x0 = cols[0] + retrait;
        if l.kind == LineKind::Note {
            for r in &rows {
                d.text(false, 9., muted, x0, y, r);
                y += 14.;
            }
            y += 2.;
            continue;
        }
        let gris = if i < dans_option { muted } else { ink };
        for (k, r) in rows.iter().enumerate() {
            d.text(false, 9.5, gris, x0, y + 14. * k as f32, r);
        }
        let dy = 14. * rows.len().max(1) as f32;
        for (k, r) in desc.iter().enumerate() {
            d.text(false, 8.5, muted, x0, y + dy - 2. + 12. * k as f32, r);
        }
        d.text(false, 9.5, muted, cols[1], y, &(p.unit)(l.unit));
        d.text_right(false, 9.5, gris, cols[2] + 35., y, &(p.qty)(l.qty));
        d.text_right(false, 9.5, gris, cols[3] + 62., y, &(p.money)(l.price));
        d.text_right(
            false,
            9.5,
            muted,
            cols[4] + 40.,
            y,
            &if l.discount > 0 {
                (p.pct)(l.discount)
            } else {
                "—".into()
            },
        );
        if l.offert {
            d.text_right(true, 9.5, muted, cols[5], y, &p.labels.offert);
        } else {
            d.text_right(false, 9.5, gris, cols[5], y, &(p.money)(l.amount()));
        }
        y += h;
        d.line(LEFT - 6., y - 10., RIGHT + 6., y - 10., 0.88);
    }
    // The totals.
    let t = totals_remise(p.lines, p.remise);
    y += 10.;
    if y > Sheet::H - 190. {
        d.new_page();
        y = 70.;
    }
    let tx = 330.;
    if t.remise != 0 {
        d.text(false, 10., muted, tx, y, &p.labels.excl);
        d.text_right(false, 10., ink, RIGHT, y, &(p.money)(t.excl + t.remise));
        y += 16.;
        d.text(
            false,
            10.,
            muted,
            tx,
            y,
            &format!("{} {}", p.labels.remise, (p.pct)(p.remise)),
        );
        d.text_right(
            false,
            10.,
            ink,
            RIGHT,
            y,
            &format!("− {}", (p.money)(t.remise)),
        );
        y += 16.;
        d.text(false, 10., muted, tx, y, &p.labels.apres_remise);
    } else {
        d.text(false, 10., muted, tx, y, &p.labels.excl);
    }
    d.text_right(false, 10., ink, RIGHT, y, &(p.money)(t.excl));
    for (rate, _, vat) in &t.vat {
        y += 16.;
        d.text(
            false,
            10.,
            muted,
            tx,
            y,
            &format!("{} {}", p.labels.vat, (p.pct)(*rate)),
        );
        d.text_right(false, 10., ink, RIGHT, y, &(p.money)(*vat));
    }
    y += 8.;
    match couleur {
        Some(rgb) => d.fill_rgb(tx, y - 0.5, RIGHT - tx, 1., rgb),
        None => d.line(tx, y, RIGHT, y, 0.6),
    }
    y += 18.;
    d.text(true, 12., ink, tx, y, &p.labels.incl);
    d.text_right(true, 12., ink, RIGHT, y, &(p.money)(t.incl));
    if t.options != 0 {
        y += 16.;
        d.text(false, 9., muted, tx, y, &p.labels.options);
        d.text_right(
            false,
            9.,
            muted,
            RIGHT,
            y,
            &format!("{} {}", (p.money)(t.options), p.labels.excl_court),
        );
    }
    // Notes and mentions at the foot.
    let mut fy = y + 36.;
    if !p.notes.trim().is_empty() {
        for r in d.wrap(false, 9., p.notes, RIGHT - LEFT) {
            d.text(false, 9., ink, LEFT, fy, &r);
            fy += 13.;
        }
        fy += 6.;
    }
    // With a footer, the mentions stop above it, and the bank details join them.
    let fin = if p.en_tete.is_some() {
        Sheet::H - 92.
    } else {
        Sheet::H - 60.
    };
    let mut mentions = p.mentions.clone();
    if p.en_tete.is_some() && !c.iban.is_empty() {
        mentions.push(format!(
            "{} {}{}",
            p.labels.iban,
            c.iban,
            if c.bic.is_empty() {
                String::new()
            } else {
                format!(" · BIC {}", c.bic)
            }
        ));
    }
    for m in &mentions {
        for r in d.wrap(false, 8., m, RIGHT - LEFT) {
            if fy > fin {
                d.new_page();
                fy = 70.;
            }
            d.text(false, 8., muted, LEFT, fy, &r);
            fy += 11.;
        }
    }
    if let Some(e) = &p.en_tete {
        // Les CGV, à la suite, sur une nouvelle page.
        if !e.cgv.trim().is_empty() {
            d.new_page();
            let mut cy = 70.;
            match couleur {
                Some(rgb) => d.text_rgb(true, 12., rgb, LEFT, cy, &e.cgv_titre),
                None => d.text(true, 12., ink, LEFT, cy, &e.cgv_titre),
            }
            cy += 20.;
            for para in e.cgv.lines() {
                if para.trim().is_empty() {
                    cy += 6.;
                    continue;
                }
                for r in d.wrap(false, 8., para, RIGHT - LEFT) {
                    if cy > fin {
                        d.new_page();
                        cy = 70.;
                    }
                    d.text(false, 8., ink, LEFT, cy, &r);
                    cy += 11.;
                }
            }
        }
        // Le pied de page, sur chaque page : un filet, la mention de la marque, la ligne légale.
        let widths = |d: &Sheet, size: f32, text: &str| d.wrap(false, size, text, RIGHT - LEFT);
        let pied = widths(&d, 7.5, &e.pied);
        let legal = widths(&d, 7., &e.legal);
        let lignes: Vec<(f32, f32, String)> = pied
            .into_iter()
            .map(|t| (7.5, 0.42, t))
            .chain(legal.into_iter().map(|t| (7., 0.5, t)))
            .collect();
        if !lignes.is_empty() {
            let first = Sheet::H - 46. - 10. * (lignes.len() as f32 - 1.);
            for page in d.l.pages.iter_mut() {
                page.push(Op::Line {
                    x1: LEFT,
                    y1: PAGE_H - (first - 12.),
                    x2: RIGHT,
                    y2: PAGE_H - (first - 12.),
                    grey: 0.88,
                });
                for (i, (size, grey, t)) in lignes.iter().enumerate() {
                    page.push(Op::Text {
                        face: Face::Regular,
                        size: *size,
                        grey: *grey,
                        x: LEFT,
                        y: PAGE_H - (first + 10. * i as f32),
                        text: t.clone(),
                        rgb: None,
                    });
                }
            }
        }
        return d;
    }
    if !c.iban.is_empty() {
        let bank = format!(
            "{} {}{}",
            p.labels.iban,
            c.iban,
            if c.bic.is_empty() {
                String::new()
            } else {
                format!(" · BIC {}", c.bic)
            }
        );
        d.text(false, 8., muted, LEFT, Sheet::H - 48., &bank);
    }
    d
}

/// The XMP of a Factur-X PDF/A-3b (with the PDF/A extension schema of the `fx` namespace).
fn xmp(title: &str, number: &str) -> String {
    let esc = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    format!(
        r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/">
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:Description rdf:about="" xmlns:pdfaid="http://www.aiim.org/pdfa/ns/id/"><pdfaid:part>3</pdfaid:part><pdfaid:conformance>B</pdfaid:conformance></rdf:Description>
<rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title><rdf:Alt><rdf:li xml:lang="x-default">{} {}</rdf:li></rdf:Alt></dc:title></rdf:Description>
<rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/"><xmp:CreatorTool>Cleis</xmp:CreatorTool></rdf:Description>
<rdf:Description rdf:about="" xmlns:pdf="http://ns.adobe.com/pdf/1.3/"><pdf:Producer>Cleis</pdf:Producer></rdf:Description>
<rdf:Description rdf:about="" xmlns:fx="urn:factur-x:pdfa:CrossIndustryDocument:invoice:1p0#"><fx:DocumentType>INVOICE</fx:DocumentType><fx:DocumentFileName>factur-x.xml</fx:DocumentFileName><fx:Version>1.0</fx:Version><fx:ConformanceLevel>EN 16931</fx:ConformanceLevel></rdf:Description>
<rdf:Description rdf:about="" xmlns:pdfaExtension="http://www.aiim.org/pdfa/ns/extension/" xmlns:pdfaSchema="http://www.aiim.org/pdfa/ns/schema#" xmlns:pdfaProperty="http://www.aiim.org/pdfa/ns/property#">
<pdfaExtension:schemas><rdf:Bag><rdf:li rdf:parseType="Resource">
<pdfaSchema:schema>Factur-X PDFA Extension Schema</pdfaSchema:schema>
<pdfaSchema:namespaceURI>urn:factur-x:pdfa:CrossIndustryDocument:invoice:1p0#</pdfaSchema:namespaceURI>
<pdfaSchema:prefix>fx</pdfaSchema:prefix>
<pdfaSchema:property><rdf:Seq>
<rdf:li rdf:parseType="Resource"><pdfaProperty:name>DocumentFileName</pdfaProperty:name><pdfaProperty:valueType>Text</pdfaProperty:valueType><pdfaProperty:category>external</pdfaProperty:category><pdfaProperty:description>The name of the embedded XML document</pdfaProperty:description></rdf:li>
<rdf:li rdf:parseType="Resource"><pdfaProperty:name>DocumentType</pdfaProperty:name><pdfaProperty:valueType>Text</pdfaProperty:valueType><pdfaProperty:category>external</pdfaProperty:category><pdfaProperty:description>The type of the hybrid document</pdfaProperty:description></rdf:li>
<rdf:li rdf:parseType="Resource"><pdfaProperty:name>Version</pdfaProperty:name><pdfaProperty:valueType>Text</pdfaProperty:valueType><pdfaProperty:category>external</pdfaProperty:category><pdfaProperty:description>The version of the XML schema</pdfaProperty:description></rdf:li>
<rdf:li rdf:parseType="Resource"><pdfaProperty:name>ConformanceLevel</pdfaProperty:name><pdfaProperty:valueType>Text</pdfaProperty:valueType><pdfaProperty:category>external</pdfaProperty:category><pdfaProperty:description>The conformance level of the embedded XML document</pdfaProperty:description></rdf:li>
</rdf:Seq></pdfaSchema:property>
</rdf:li></rdf:Bag></pdfaExtension:schemas>
</rdf:Description>
</rdf:RDF>
</x:xmpmeta>
<?xpacket end="w"?>"#,
        esc(title),
        esc(number)
    )
}

/// Un flux décompressé au-delà n'est pas lu : un fichier reçu peut être piégé.
const XML_MAX: u64 = 16 << 20;

/// The Factur-X XML carried by a received PDF (its embedded `factur-x.xml`), or the file itself
/// when it is the XML (CII, or UBL).
pub fn factur_x_of(bytes: &[u8]) -> Option<String> {
    use std::io::Read;
    let text = String::from_utf8_lossy(bytes);
    if !bytes.starts_with(b"%PDF")
        && (text.contains("CrossIndustryInvoice") || text.contains(reelin_core::electronique::UBL))
    {
        return Some(text.into_owned());
    }
    // Every stream of the PDF, inflated: the one that is the CII XML.
    let mut at = 0;
    while let Some(i) = bytes[at..].windows(6).position(|w| w == b"stream") {
        let mut start = at + i + 6;
        if bytes.get(start) == Some(&b'\r') {
            start += 1;
        }
        if bytes.get(start) == Some(&b'\n') {
            start += 1;
        }
        let Some(end) = bytes[start..].windows(9).position(|w| w == b"endstream") else {
            break;
        };
        let raw = &bytes[start..start + end];
        let mut out = String::new();
        if flate2::read::ZlibDecoder::new(raw)
            .take(XML_MAX)
            .read_to_string(&mut out)
            .is_ok()
            && out.contains("CrossIndustryInvoice")
        {
            return Some(out);
        }
        let plain = String::from_utf8_lossy(raw);
        if plain.contains("CrossIndustryInvoice") {
            return Some(plain.into_owned());
        }
        at = start + end + 9;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_invoice_carries_its_factur_x() {
        let s = Settings {
            legal_name: "Example Studio SAS".into(),
            siren: "900990042".into(),
            address: "8 rue de l'Exemple, 69002 Lyon".into(),
            iban: "FR76 9900 0000 0000 0000 0000 042".into(),
            ..Default::default()
        };
        let client = Party {
            legal_name: "Example Bank SA".into(),
            siren: "900990001".into(),
            address: "4 rue de l'Exemple, 75002 Paris".into(),
            ..Default::default()
        };
        let lines = vec![
            Line {
                kind: LineKind::Section,
                description: "Shooting".into(),
                ..Default::default()
            },
            Line {
                kind: LineKind::Text,
                description: "Camera operator".into(),
                unit: Unit::Day,
                qty: 3000,
                price: 65_000,
                vat: 2000,
                ..Default::default()
            },
        ];
        let inv = Invoice {
            number: "F-2027-0012".into(),
            client: client.clone(),
            lines: lines.clone(),
            ..Default::default()
        };
        let money = |c: i64| format!("{}.{:02} EUR", c / 100, c % 100);
        let qty = |q: i64| format!("{}", q / 1000);
        let unit = |u: Unit| u.label().to_owned();
        let pct = |b: u32| format!("{} %", b / 100);
        let p = Printed {
            title: "Invoice".into(),
            number: "F-2027-0012",
            date: "8 Jan 2027".into(),
            when: "Due 7 Feb 2027".into(),
            company: &s,
            client: &client,
            lines: &lines,
            labels: Labels {
                client: "Client".into(),
                description: "Description".into(),
                unit: "Unit".into(),
                qty: "Qty".into(),
                price: "Unit price".into(),
                discount: "Discount".into(),
                total: "Total".into(),
                excl: "Total excl. VAT".into(),
                vat: "VAT".into(),
                incl: "Total incl. VAT".into(),
                page: "Page".into(),
                siren: "SIREN".into(),
                vat_number: "VAT".into(),
                iban: "IBAN".into(),
                remise: "Remise commerciale".into(),
                apres_remise: "Total HT après remise".into(),
                options: "Options non comprises".into(),
                offert: "Offert".into(),
                sous_total: "Sous-total".into(),
                en_option: "en option".into(),
                excl_court: "HT".into(),
            },
            notes: "",
            mentions: vec!["Late penalties: 3 × legal rate".into()],
            currency: "EUR",
            money: &money,
            qty: &qty,
            unit: &unit,
            pct: &pct,
            en_tete: None,
            remise: 0,
            objet: "",
            introduction: "",
        };
        let pdf = document(&p, Some((&inv, &s, None, "")));
        if let Ok(out) = std::env::var("CLEIS_BILL_OUT") {
            std::fs::write(out, &pdf).unwrap();
        }
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.starts_with("%PDF-1.7"));
        assert!(text.contains("/AFRelationship /Data") && text.contains("factur-x.xml"));
        assert!(text.contains("<pdfaid:part>3</pdfaid:part>"));
        assert!(text.contains("/OutputIntents"));
        // The XML read back from the PDF, as a received purchase would be.
        let xml = factur_x_of(&pdf).expect("the XML");
        let p = reelin_core::electronique::lire_cii(&xml)
            .unwrap()
            .achat(doc_id());
        assert_eq!(
            (p.number.as_str(), p.excl, p.vat),
            ("F-2027-0012", 195_000, 39_000)
        );
    }

    /// Reelin, habillage d'une marque (19/12/2026) : logo PNG à transparence, couleur, pied de
    /// page sur chaque page, CGV à la suite ; le PDF reste lisible et garde son XML.
    #[test]
    fn habillage_de_marque() {
        // Un logo de 4 × 2 pixels, à moitié transparent.
        let mut png = vec![];
        {
            let mut e = png::Encoder::new(&mut png, 4, 2);
            e.set_color(png::ColorType::Rgba);
            e.set_depth(png::BitDepth::Eight);
            let mut w = e.write_header().unwrap();
            let px: Vec<u8> = (0..8)
                .flat_map(|i| [200, 120, 40, if i % 2 == 0 { 255 } else { 0 }])
                .collect();
            w.write_image_data(&px).unwrap();
        }
        let logo = Picture::read(png.into()).expect("un PNG");
        assert_eq!((logo.width, logo.height, logo.jpeg), (4, 2, false));
        let s = Settings {
            legal_name: "Example Studio SAS".into(),
            ..Default::default()
        };
        let client = Party {
            name: "Example Bank".into(),
            ..Default::default()
        };
        let lines = vec![
            Line {
                kind: LineKind::Section,
                description: "Tournage".into(),
                ..Default::default()
            },
            Line {
                description: "Cadreur".into(),
                qty: 2000,
                price: 65_000,
                ..Default::default()
            },
        ];
        let money = |c: i64| format!("{}.{:02} EUR", c / 100, c % 100);
        let qty = |q: i64| (q / 1000).to_string();
        let unit = |_: Unit| "Day".to_owned();
        let pct = |p: u32| format!("{} %", p / 100);
        let cgv = "Article 1. Objet.\nLes présentes conditions s'appliquent à toute commande.";
        let p = Printed {
            title: "Devis".into(),
            number: "D-2027-0001",
            date: "2 janv. 2027".into(),
            when: "Valable jusqu'au 1 févr. 2027".into(),
            company: &s,
            client: &client,
            lines: &lines,
            labels: Labels {
                client: "Client".into(),
                description: "Description".into(),
                unit: "Unité".into(),
                qty: "Qté".into(),
                price: "PU HT".into(),
                discount: "Remise".into(),
                total: "Total HT".into(),
                excl: "Total HT".into(),
                vat: "TVA".into(),
                incl: "Total TTC".into(),
                page: "Page".into(),
                siren: "SIREN".into(),
                vat_number: "TVA".into(),
                iban: "IBAN".into(),
                remise: "Remise commerciale".into(),
                apres_remise: "Total HT après remise".into(),
                options: "Options non comprises".into(),
                offert: "Offert".into(),
                sous_total: "Sous-total".into(),
                en_option: "en option".into(),
                excl_court: "HT".into(),
            },
            notes: "",
            mentions: vec![],
            currency: "EUR",
            money: &money,
            qty: &qty,
            unit: &unit,
            pct: &pct,
            en_tete: Some(EnTete {
                polices: [None, None],
                logo: Some(logo),
                mention: "Marque by Example Studio",
                couleur: Some([0.95, 0.67, 0.33]),
                dossier: "Dossier 6010 · Responsable : Sam".into(),
                pied: "Marque by Example Studio · example-studio.com".into(),
                legal: "Example Studio SAS · SAS au capital de 10 000 € · SIREN 900 990 042".into(),
                cgv,
                emetteur: "Émetteur".into(),
                cgv_titre: "Conditions générales de vente".into(),
                marque_de: "Exemple Films est une marque d'Example Studio SAS".into(),
                capital: "SAS au capital de 10 000 €".into(),
                rcs: "RCS Lyon".into(),
            }),
            remise: 0,
            objet: "",
            introduction: "",
        };
        let Pages { pages, images, .. } = pages(&p);
        assert_eq!(pages.len(), 2, "le devis, puis les CGV");
        assert_eq!(images.len(), 1);
        // Le pied de page est sur chaque page.
        for page in &pages {
            assert!(
                page.iter().any(
                    |o| matches!(o, Op::Text { text, .. } if text.contains("SIREN 900 990 042"))
                )
            );
        }
        let pdf = document(&p, None);
        if let Ok(out) = std::env::var("REELIN_HABILLAGE_OUT") {
            std::fs::write(out, &pdf).unwrap();
        }
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/XObject << /Im0"));
        assert!(text.contains("/SMask"));
    }
}
