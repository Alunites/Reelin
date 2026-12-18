//! Quotes and invoices as PDF (D-245): the company and the client, the lines by section, the
//! totals by VAT rate, the mentions; an invoice carries its Factur-X XML (EN 16931) in a PDF/A-3.

use crate::{Attachment, Sheet};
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
}

/// `attach`: the invoice, the settings and whether the invoice a credit note corrects was a
/// deposit invoice (its BT-3), for the Factur-X XML.
pub fn document(p: &Printed, attach: Option<(&Invoice, &Settings, bool)>) -> Vec<u8> {
    let d = feuille(p);
    let _ = p.currency;
    let attachment = attach.map(|(inv, s, deposit_credited)| Attachment {
        name: "factur-x.xml".into(),
        mime: "text/xml".into(),
        data: reelin_core::facturation::cii_xml_of(inv, s, deposit_credited).into_bytes(),
        xmp: xmp(&p.title, p.number),
    });
    d.finish(attachment)
}

/// The pages of the document, as the PDF draws them: the preview of the quote editor
/// (Reelin, 18/12/2026) draws the same operations, so what it shows is the PDF.
pub fn pages(p: &Printed) -> Vec<Vec<crate::Op>> {
    feuille(p).l.pages
}

/// The document laid out on its sheet.
fn feuille(p: &Printed) -> Sheet {
    let mut d = Sheet::new();
    let ink = 0.1;
    let muted = 0.42;
    // The company, at the left.
    let c = p.company;
    let mut top = 60.;
    d.text(true, 13., ink, LEFT, top, &c.legal_name);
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
        let ids = if c.siret.is_empty() {
            format!("{} {}", p.labels.siren, c.siren)
        } else {
            format!("{} {} · SIRET {}", p.labels.siren, c.siren, c.siret)
        };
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
    let mut ct = top.max(120.) + 28.;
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
    for l in p.lines {
        let rows = d.wrap(
            matches!(l.kind, LineKind::Section),
            9.5,
            &l.description,
            cols[1] - cols[0] - 10.,
        );
        let h = 14. * rows.len().max(1) as f32 + 4.;
        if y + h > Sheet::H - 150. {
            d.new_page();
            y = 70.;
            head(&mut d, y);
            y += 22.;
        }
        match l.kind {
            LineKind::Section => {
                y += 4.;
                d.text(true, 10., ink, cols[0], y, &l.description);
                y += 18.;
                continue;
            }
            LineKind::Note => {
                for r in &rows {
                    d.text(false, 9., muted, cols[0], y, r);
                    y += 14.;
                }
                y += 2.;
                continue;
            }
            _ => {}
        }
        for (i, r) in rows.iter().enumerate() {
            d.text(false, 9.5, ink, cols[0], y + 14. * i as f32, r);
        }
        d.text(false, 9.5, muted, cols[1], y, &(p.unit)(l.unit));
        d.text_right(false, 9.5, ink, cols[2] + 35., y, &(p.qty)(l.qty));
        d.text_right(false, 9.5, ink, cols[3] + 62., y, &(p.money)(l.price));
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
        d.text_right(false, 9.5, ink, cols[5], y, &(p.money)(l.amount()));
        y += h;
        d.line(LEFT - 6., y - 10., RIGHT + 6., y - 10., 0.88);
    }
    // The totals.
    let t = totals(p.lines);
    y += 10.;
    if y > Sheet::H - 170. {
        d.new_page();
        y = 70.;
    }
    let tx = 360.;
    d.text(false, 10., muted, tx, y, &p.labels.excl);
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
    d.line(tx, y, RIGHT, y, 0.6);
    y += 18.;
    d.text(true, 12., ink, tx, y, &p.labels.incl);
    d.text_right(true, 12., ink, RIGHT, y, &(p.money)(t.incl));
    // Notes and mentions at the foot.
    let mut fy = y + 36.;
    if !p.notes.trim().is_empty() {
        for r in d.wrap(false, 9., p.notes, RIGHT - LEFT) {
            d.text(false, 9., ink, LEFT, fy, &r);
            fy += 13.;
        }
        fy += 6.;
    }
    for m in &p.mentions {
        for r in d.wrap(false, 8., m, RIGHT - LEFT) {
            if fy > Sheet::H - 60. {
                d.new_page();
                fy = 70.;
            }
            d.text(false, 8., muted, LEFT, fy, &r);
            fy += 11.;
        }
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

/// The Factur-X XML carried by a received PDF (its embedded `factur-x.xml`), or the file itself
/// when it is the XML.
pub fn factur_x_of(bytes: &[u8]) -> Option<String> {
    use std::io::Read;
    let text = String::from_utf8_lossy(bytes);
    if text.contains("CrossIndustryInvoice") && !bytes.starts_with(b"%PDF") {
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
            },
            notes: "",
            mentions: vec!["Late penalties: 3 × legal rate".into()],
            currency: "EUR",
            money: &money,
            qty: &qty,
            unit: &unit,
            pct: &pct,
        };
        let pdf = document(&p, Some((&inv, &s, false)));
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
        let p = purchase_from_cii(&xml).unwrap();
        assert_eq!(
            (p.number.as_str(), p.excl, p.vat),
            ("F-2027-0012", 195_000, 39_000)
        );
    }
}
