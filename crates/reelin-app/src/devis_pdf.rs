//! Un devis en PDF, par le générateur de Cleis (`reelin_socle::bill_pdf`, D-245) : même mise en page
//! et mêmes totaux par taux de TVA.

use cleis_core::billing::{Line, LineKind, Party, Settings, Unit};
use reelin_core::Base;
use reelin_core::money::{acompte, euros};
use reelin_core::rules::{jour_de, jours};
use std::path::PathBuf;

const MOIS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

fn date_longue(d: &str) -> String {
    let Some(j) = jours(d) else {
        return d.to_owned();
    };
    let (y, m, day) = reelin_core::rules::civil(j);
    format!("{day} {} {y}", MOIS[m as usize - 1])
}

/// Les octets du PDF d'un devis, et son nom de fichier.
pub fn fabriquer(base: &Base, devis: &str) -> anyhow::Result<(String, Vec<u8>)> {
    let d = base
        .devis
        .get(devis)
        .ok_or_else(|| anyhow::anyhow!("devis introuvable"))?;
    let dossier = base.dossiers.get(&d.dossier);
    let r = &base.reglages;
    let company = Settings {
        legal_name: r.entreprise.clone(),
        siren: r.siren.clone(),
        vat_number: r.tva_intra.clone(),
        address: r.adresse.clone(),
        iban: r.iban.clone(),
        currency: "EUR".into(),
        doc_language: "fr".into(),
        ..Settings::default()
    };
    let societe = dossier
        .and_then(|x| x.societe.as_ref())
        .and_then(|s| base.societes.get(s));
    let contact = dossier
        .and_then(|x| x.contact.as_ref())
        .and_then(|p| base.personnes.get(p));
    let client = Party {
        name: societe.map(|s| s.nom.clone()).unwrap_or_default(),
        legal_name: societe.map(|s| s.nom.clone()).unwrap_or_default(),
        siren: societe.map(|s| s.siren.clone()).unwrap_or_default(),
        address: societe.map(|s| s.ville.clone()).unwrap_or_default(),
        person: contact
            .map(|p| format!("{} · {}", p.nom_complet(), p.poste))
            .unwrap_or_default(),
        person_email: contact.map(|p| p.email.clone()).unwrap_or_default(),
        ..Party::default()
    };
    let lines: Vec<Line> = d
        .lignes
        .iter()
        .enumerate()
        .map(|(i, l)| Line {
            id: i.to_string(),
            kind: LineKind::Text,
            description: l.libelle.clone(),
            unit: match l.unite.as_str() {
                "jour" => Unit::Day,
                "heure" => Unit::Hour,
                _ => Unit::Flat,
            },
            // Reelin : centièmes ; Cleis : millièmes.
            qty: l.quantite * 10,
            price: l.prix,
            discount: 0,
            vat: l.tva.max(0) as u32,
        })
        .collect();
    let money = |c: i64| euros(c);
    let qty = |q: i64| {
        let c = q / 10;
        crate::app::quantite_texte(c)
    };
    let unit = |u: Unit| {
        match u {
            Unit::Day => "jour",
            Unit::Hour => "heure",
            Unit::Flat => "forfait",
        }
        .to_owned()
    };
    let pct = |p: u32| {
        if p.is_multiple_of(100) {
            format!("{} %", p / 100)
        } else {
            format!("{},{} %", p / 100, (p % 100) / 10)
        }
    };
    let mut mentions = vec![];
    if d.acompte > 0 {
        mentions.push(format!(
            "Acompte à la signature : {} %, soit {} TTC",
            d.acompte,
            euros(acompte(d))
        ));
    }
    if !d.conditions.is_empty() {
        mentions.push(d.conditions.clone());
    }
    if let Some(x) = dossier {
        mentions.push(format!("Dossier {}", x.numero));
    }
    let fin = jours(&d.date).map(|j| jour_de((j + d.validite_jours as i64) * 86_400_000));
    let p = reelin_socle::bill_pdf::Printed {
        title: "Devis".into(),
        number: &d.numero,
        date: date_longue(&d.date),
        when: fin
            .map(|f| format!("Valable jusqu'au {}", date_longue(&f)))
            .unwrap_or_default(),
        company: &company,
        client: &client,
        lines: &lines,
        labels: reelin_socle::bill_pdf::Labels {
            client: "Client".into(),
            description: "Désignation".into(),
            unit: "Unité".into(),
            qty: "Qté".into(),
            price: "Prix unitaire".into(),
            discount: "Remise".into(),
            total: "Total HT".into(),
            excl: "Total HT".into(),
            vat: "TVA".into(),
            incl: "Total TTC".into(),
            page: "Page".into(),
            siren: "SIREN".into(),
            vat_number: "N° de TVA".into(),
            iban: "IBAN".into(),
        },
        notes: &d.objet,
        mentions,
        currency: "EUR",
        money: &money,
        qty: &qty,
        unit: &unit,
        pct: &pct,
    };
    Ok((
        format!("{}.pdf", d.numero),
        reelin_socle::bill_pdf::document(&p, None),
    ))
}

/// Écrit le PDF dans le dossier Téléchargements (ou le dossier temporaire) et rend son chemin.
pub fn enregistrer(base: &Base, devis: &str) -> anyhow::Result<PathBuf> {
    let (nom, octets) = fabriquer(base, devis)?;
    let dir = directories::UserDirs::new()
        .and_then(|u| u.download_dir().map(|d| d.to_path_buf()))
        .unwrap_or_else(std::env::temp_dir);
    let chemin = dir.join(nom);
    std::fs::write(&chemin, octets)?;
    Ok(chemin)
}

#[cfg(test)]
mod tests {
    #[test]
    fn pdf_d_un_devis() {
        let mut b = reelin_core::Base::default();
        reelin_core::demo::remplir(&mut b, 1_797_000_000_000);
        let id = b.devis.keys().next().cloned().unwrap();
        let (nom, octets) = super::fabriquer(&b, &id).unwrap();
        assert!(nom.starts_with("DE-"));
        assert!(octets.starts_with(b"%PDF"));
        assert!(octets.len() > 2000);
    }
}
