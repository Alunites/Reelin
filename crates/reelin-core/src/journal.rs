//! Le journal des modifications (S3) : qui a changé quoi, quand, avant et après. Fiche
//! `r.journal`, une par fiche suivie, par personne et par heure : corriger dix fois le même
//! montant ne fait qu'une ligne. Les brouillons ne sont pas suivis, sauf quand on les efface.

use crate::ids::{MemberId, SpaceId};
use crate::jours::ymd;
use crate::money::euros;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Geste {
    Cree,
    #[default]
    Modifie,
    Efface,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Champ {
    pub nom: String,
    pub avant: String,
    pub apres: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Trace {
    pub id: String,
    pub space: SpaceId,
    pub sorte: String,
    /// L'identifiant de la fiche changée, et ce qu'elle est (« Devis D-2027-041 »).
    pub fiche: String,
    pub quoi: String,
    /// Le dossier concerné (l'identifiant de sa page).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dossier: Option<String>,
    pub par: Option<MemberId>,
    pub geste: Geste,
    pub champs: Vec<Champ>,
    /// Secondes.
    pub updated: i64,
}

/// Ce qu'on suit, et son nom. Les clés des IA n'y sont pas.
const SUIVIES: [(&str, &str); 13] = [
    ("bquote", "Devis"),
    ("binvoice", "Facture"),
    ("bpurchase", "Achat"),
    ("r.order", "Commande"),
    ("bset", "Réglages de la facturation"),
    ("brates", "Tarifs"),
    ("r.catalog", "Catalogue"),
    ("r.costs", "Coût interne et trésorerie"),
    ("r.terms", "Conditions d'un client"),
    ("r.settings", "Réglages de Reelin"),
    ("r.profiles", "Profils"),
    ("r.rights", "IA et droits de prospection"),
    ("r.brand", "Marque"),
];

pub fn suivie(sorte: &str) -> bool {
    SUIVIES.iter().any(|(s, _)| *s == sorte)
}

fn brouillon(sorte: &str, v: &Value) -> bool {
    match sorte {
        // Revenu en brouillon après l'envoi : le client en a une copie, ses changements se suivent.
        "bquote" => v["status"] == "draft" && v["sent"].is_null(),
        "binvoice" => v["steps"].as_array().is_none_or(|s| s.is_empty()),
        "r.order" => v["statut"] == "brouillon",
        _ => false,
    }
}

/// La trace d'une écriture, à fondre dans celle de la même heure (`deja`). `None` : rien à noter.
pub fn tracer(
    sorte: &str,
    fiche: &str,
    avant: Option<&Value>,
    apres: Option<&Value>,
    par: Option<MemberId>,
    quand: i64,
    deja: impl FnOnce(&str) -> Option<Trace>,
) -> Option<Trace> {
    let (_, nom) = SUIVIES.iter().find(|(s, _)| *s == sorte)?;
    let geste = match (avant, apres) {
        (None, Some(_)) => Geste::Cree,
        (Some(_), None) => Geste::Efface,
        _ => Geste::Modifie,
    };
    let v = apres.or(avant)?;
    if geste != Geste::Efface && brouillon(sorte, v) && avant.is_none_or(|a| brouillon(sorte, a)) {
        return None;
    }
    let mut champs = vec![];
    if let (Some(a), Some(b)) = (avant, apres) {
        comparer("", a, b, sorte, &mut champs);
        if champs.is_empty() {
            return None;
        }
    }
    let texte = |k: &str| v[k].as_str().filter(|x| !x.is_empty());
    let precis: Vec<&str> = match sorte {
        "bpurchase" => vec![texte("supplier_name"), texte("number")],
        "r.brand" => vec![texte("nom")],
        _ => vec![
            texte("number")
                .or(texte("numero"))
                .or(texte("title"))
                .or(texte("objet")),
        ],
    }
    .into_iter()
    .flatten()
    .collect();
    let nom = if v["kind"]["t"] == "credit" {
        "Avoir"
    } else {
        nom
    };
    let qui = par.map(|m| m.to_string()).unwrap_or_default();
    let id = format!("{sorte}-{fiche}-{qui}-{}", quand / 3600);
    let mut t = deja(&id).unwrap_or(Trace {
        geste,
        ..Default::default()
    });
    for c in champs {
        match t.champs.iter_mut().find(|x| x.nom == c.nom) {
            Some(x) => x.apres = c.apres,
            None => t.champs.push(c),
        }
    }
    // Revenu à l'état d'avant (Ctrl+Z) : plus rien à dire de ce champ.
    t.champs.retain(|c| c.avant != c.apres);
    t.champs.truncate(60);
    if t.geste == Geste::Modifie || geste == Geste::Efface {
        t.geste = geste;
    }
    Some(Trace {
        id,
        sorte: sorte.into(),
        fiche: fiche.into(),
        quoi: [&[nom][..], &precis].concat().join(" "),
        dossier: ["project", "projet"]
            .iter()
            .find_map(|k| v[*k].as_str())
            .map(str::to_owned),
        par,
        updated: quand,
        ..t
    })
}

/// Champs de service : ils changent sans que personne n'ait rien décidé.
const TUS: [&str; 24] = [
    "id",
    "space",
    "updated",
    "modifie",
    "created",
    "cree",
    "estimation",
    "pdf",
    "sent",
    "cours",
    "invoices",
    "rebilled",
    "origine",
    "surplus",
    "historique",
    "logo",
    "police",
    "page",
    "unit",
    "jour_essai",
    "code",
    "etapes",
    "at",
    "saut",
];

fn libelle(k: &str) -> &str {
    match k {
        "status" | "statut" => "État",
        "number" | "numero" => "Numéro",
        "title" => "Titre",
        "description" => "Libellé",
        "texte" => "Descriptif",
        "date" => "Date",
        "due" | "echeance" => "Échéance",
        "signed" => "Signé le",
        "excl" | "ht" => "Montant HT",
        "vat" | "tva" | "vat_rate" => "TVA",
        "price" | "prix" => "Prix",
        "cout" => "Coût",
        "qty" => "Quantité",
        "discount" | "remise" => "Remise",
        "remise_max" => "Remise la plus forte sans accord",
        "part_defaut" => "Part de coût par défaut",
        "client" | "client_name" => "Client",
        "supplier_name" | "fournisseur_nom" => "Fournisseur",
        "category" => "Catégorie",
        "accord" => "Accord",
        "notes" | "note" => "Notes",
        "objet" => "Objet",
        "motif" => "Motif",
        "payment" | "payment_terms" => "Paiement",
        "payment_days" => "Délai de paiement (jours)",
        "deposit" => "Acompte (%)",
        "devise" | "currency" => "Devise",
        "iban" => "IBAN",
        "bic" => "BIC",
        "plateforme" => "Plateforme de facturation électronique",
        "plateforme_nom" => "Nom de la plateforme",
        "fin_de_mois" => "Fin de mois",
        "delai" => "Délai de paiement",
        "annee_debut" => "Année des numéros",
        "quote_pattern" => "Numéros des devis",
        "invoice_pattern" => "Numéros des factures",
        "credit_pattern" => "Numéros des avoirs",
        "legal_name" => "Raison sociale",
        "address" | "adresse" => "Adresse",
        "jour" => "Coût d'une journée",
        "solde" => "Solde du compte",
        "solde_jour" => "Solde relevé le",
        "charges" => "Charges fixes",
        "livraison" => "Livraison",
        "premier_dossier" => "Premier numéro de dossier",
        "debut_exercice" => "Début d'exercice (mois)",
        "dormant_jours" => "Relation oubliée (jours)",
        "relation_jours" => "Relation chaude, à entretenir (jours)",
        "objectifs" => "Objectifs",
        "objectifs_marge" => "Objectifs de marge",
        "en_service" => "Mise en service",
        "droits" => "Droits",
        "personnes" => "Personnes",
        "defaut" => "Profil par défaut",
        "habillage" => "Habillage",
        "frais" => "Note de frais",
        "coef_technicien" => "Coefficient des techniciens",
        "coef_artiste" => "Coefficient des artistes",
        "file" => "Fichier",
        "nom" | "name" => "Nom",
        "offert" => "Offert",
        "option" => "En option",
        "sent_to" => "Envoyée à",
        "project" | "projet" => "Dossier",
        autre => autre,
    }
}

fn comparer(prefixe: &str, a: &Value, b: &Value, sorte: &str, out: &mut Vec<Champ>) {
    let (Some(a), Some(b)) = (a.as_object(), b.as_object()) else {
        return;
    };
    let mut cles: Vec<&String> = a.keys().chain(b.keys()).collect();
    cles.sort();
    cles.dedup();
    let mut dire = |nom: &str, avant: String, apres: String| {
        out.push(Champ {
            nom: format!("{prefixe}{nom}"),
            avant,
            apres,
        })
    };
    let mut plus_loin = vec![];
    for k in cles {
        let (x, y) = (
            a.get(k).unwrap_or(&Value::Null),
            b.get(k).unwrap_or(&Value::Null),
        );
        if TUS.contains(&k.as_str()) || x == y || (vide(x) && vide(y)) {
            continue;
        }
        let nom = libelle(k);
        match k.as_str() {
            // Le journal se lit par des personnes qui ne voient pas les coûts.
            "cachet" => dire("Cachet", String::new(), "changé".into()),
            "excl" if a.contains_key("cachet") || b.contains_key("cachet") => {}
            "steps" => {
                let etat = |v: &Value| {
                    let d = v.as_array().and_then(|s| s.last());
                    d.map(|s| mot(s["state"].as_str().unwrap_or_default()))
                        .unwrap_or_else(|| "brouillon".into())
                };
                dire("État", etat(x), etat(y));
            }
            "payments" => {
                let somme = |v: &Value| {
                    let v = v.as_array().map(Vec::as_slice).unwrap_or_default();
                    euros(v.iter().filter_map(|p| p["cents"].as_i64()).sum())
                };
                dire("Payé", somme(x), somme(y));
            }
            "iban" => {
                let fin = |v: &Value| {
                    let c: Vec<char> = v.as_str().unwrap_or_default().chars().collect();
                    let n = c.len().saturating_sub(4);
                    match c.is_empty() {
                        true => String::new(),
                        false => format!("…{}", c[n..].iter().collect::<String>()),
                    }
                };
                let (x, y) = (fin(x), fin(y));
                let y = if x == y { format!("{y} (changé)") } else { y };
                dire(nom, x, y);
            }
            _ if liste(x) || liste(y) => {
                let vide = vec![];
                let (l, m) = (x.as_array().unwrap_or(&vide), y.as_array().unwrap_or(&vide));
                if l.iter().chain(m).any(Value::is_object) {
                    plus_loin.push((l.clone(), m.clone()));
                } else {
                    let ecart = |de: &[Value], par: &[Value]| {
                        let v: Vec<String> = de
                            .iter()
                            .filter(|e| !par.contains(e))
                            .map(|e| valeur(k, e, sorte))
                            .collect();
                        court(&v.join(", "))
                    };
                    let (retire, ajoute) = (ecart(l, m), ecart(m, l));
                    dire(nom, retire, ajoute);
                }
            }
            _ => {
                let (x, mut y) = (valeur(k, x, sorte), valeur(k, y, sorte));
                if x == y {
                    y = "changé".into();
                }
                dire(nom, x, y);
            }
        }
    }
    for (l, m) in plus_loin {
        elements(prefixe, &l, &m, sorte, out);
    }
}

/// Lignes d'un devis, activités d'un catalogue, profils… : ajoutées, retirées, changées.
fn elements(prefixe: &str, l: &[Value], m: &[Value], sorte: &str, out: &mut Vec<Champ>) {
    let cle = |v: &Value, i: usize| match v["id"].as_str().filter(|x| !x.is_empty()) {
        Some(x) => x.to_owned(),
        None => i.to_string(),
    };
    let trouve = |v: &[Value], c: &str| {
        v.iter()
            .enumerate()
            .find(|(i, e)| cle(e, *i) == c)
            .map(|(_, e)| e.clone())
    };
    for (i, e) in l.iter().enumerate() {
        let nom = format!("{prefixe}{}", appel(e));
        match trouve(m, &cle(e, i)) {
            None => out.push(Champ {
                nom,
                avant: "présent".into(),
                apres: "retiré".into(),
            }),
            Some(n) if n != *e => comparer(&format!("{nom} · "), e, &n, sorte, out),
            Some(_) => {}
        }
    }
    for (i, e) in m.iter().enumerate() {
        if trouve(l, &cle(e, i)).is_none() {
            out.push(Champ {
                nom: format!("{prefixe}{}", appel(e)),
                avant: String::new(),
                apres: "ajouté".into(),
            });
        }
    }
}

fn appel(v: &Value) -> String {
    let nom = ["nom", "name", "description", "titre", "title"]
        .iter()
        .find_map(|k| v[*k].as_str().filter(|x| !x.is_empty()));
    match nom {
        Some(n) => format!("« {} »", n.chars().take(40).collect::<String>()),
        None => "Ligne".into(),
    }
}

fn liste(v: &Value) -> bool {
    v.is_array()
}

fn vide(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::Bool(b) => !b,
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
        Value::Number(_) => false,
    }
}

fn court(s: &str) -> String {
    let n = s.chars().count();
    match n > 120 {
        true => format!("{}…", s.chars().take(119).collect::<String>()),
        false => s.to_owned(),
    }
}

fn jour(n: i64) -> String {
    let (a, m, j) = ymd(n);
    format!("{j:02}/{m:02}/{a}")
}

fn mot(s: &str) -> String {
    match s {
        "draft" => "brouillon",
        "sent" => "envoyé",
        "signed" => "signé",
        "refused" => "refusé",
        "issued" => "émise",
        "approved" => "validée",
        "disputed" => "contestée",
        "rejected" => "rejetée",
        "cashed" => "encaissée",
        "received" => "à valider",
        "paid" => "payée",
        autre => autre,
    }
    .to_owned()
}

fn valeur(k: &str, v: &Value, sorte: &str) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(b) => if *b { "oui" } else { "non" }.into(),
        Value::String(s) if matches!(k, "status" | "statut") => mot(s),
        // Un identifiant ne dit rien à personne.
        Value::String(s) if s.len() == 36 && s.matches('-').count() == 4 => "autre fiche".into(),
        Value::String(s) => court(s),
        Value::Number(n) => {
            let Some(n) = n.as_i64() else {
                return n.to_string();
            };
            let pct = |n: i64| match n % 100 {
                0 => format!("{} %", n / 100),
                r => format!("{},{:02} %", n / 100, r.abs()),
            };
            match k {
                "vat" if sorte == "bpurchase" => euros(n),
                "excl" | "ht" | "price" | "prix" | "cout" | "solde" | "charges" => euros(n),
                "jour" if sorte == "r.costs" => euros(n),
                "vat" | "tva" | "vat_rate" | "discount" | "remise" | "remise_max" => pct(n),
                "date" | "due" | "echeance" | "signed" | "livraison" | "solde_jour" => jour(n),
                "en_service" => match n {
                    0 => "en test".into(),
                    n => format!("en service le {}", jour(n / 86_400_000)),
                },
                "qty" => match n % 1000 {
                    0 => (n / 1000).to_string(),
                    r => format!("{},{:03}", n / 1000, r.abs())
                        .trim_end_matches('0')
                        .to_owned(),
                },
                _ => n.to_string(),
            }
        }
        Value::Object(o) => ["name", "nom", "raison", "etat"]
            .iter()
            .find_map(|k| o.get(*k)?.as_str())
            .map(court)
            .unwrap_or_else(|| "rempli".into()),
        Value::Array(_) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn note(a: Option<Value>, b: Option<Value>, deja: Option<Trace>) -> Option<Trace> {
        tracer("bquote", "q1", a.as_ref(), b.as_ref(), None, 7200, |_| deja)
    }

    #[test]
    fn avant_et_apres_se_lisent() {
        let a = json!({"number": "D-1", "status": "sent", "project": "p", "remise": 0,
            "lines": [{"id": "a", "description": "Tournage", "price": 80_000, "qty": 1000},
                      {"id": "b", "description": "Montage", "price": 1}]});
        let mut b = a.clone();
        b["status"] = json!("signed");
        b["remise"] = json!(550);
        b["lines"] = json!([{"id": "a", "description": "Tournage", "price": 90_000, "qty": 1500},
                            {"id": "c", "description": "Drone", "price": 1}]);
        let t = note(Some(a.clone()), Some(b.clone()), None).unwrap();
        assert_eq!(
            (t.quoi.as_str(), t.dossier.as_deref()),
            ("Devis D-1", Some("p"))
        );
        let lu: Vec<String> = t
            .champs
            .iter()
            .map(|c| format!("{} : {} → {}", c.nom, c.avant, c.apres))
            .collect();
        assert_eq!(
            lu,
            [
                "Remise : 0 % → 5,50 %",
                "État : envoyé → signé",
                "« Tournage » · Prix : 800\u{a0}€ → 900\u{a0}€",
                "« Tournage » · Quantité : 1 → 1,5",
                "« Montage » : présent → retiré",
                "« Drone » :  → ajouté",
            ]
        );
        // La même heure, revenu en arrière : une seule fiche, qui ne dit plus rien.
        let t2 = note(Some(b), Some(a), Some(t.clone())).unwrap();
        assert_eq!(t2.id, t.id);
        assert!(
            t2.champs
                .iter()
                .all(|c| !c.nom.contains("Prix") && c.nom != "État")
        );
    }

    #[test]
    fn un_devis_parti_reste_suivi_en_brouillon() {
        let parti = json!({"status": "sent", "sent": 5, "remise": 0});
        let mut repris = parti.clone();
        repris["status"] = json!("draft");
        let t = note(Some(parti), Some(repris.clone()), None).unwrap();
        let mut change = repris.clone();
        change["remise"] = json!(550);
        let t = note(Some(repris), Some(change.clone()), Some(t)).unwrap();
        assert_eq!(t.champs.len(), 2);
        // Effacé dans la même heure : c'est ce qui reste dit.
        let t = note(Some(change), None, Some(t)).unwrap();
        assert_eq!(t.geste, Geste::Efface);
        let avoir = json!({"steps": [1], "number": "A-1", "kind": {"t": "credit", "v": "x"}});
        let t = tracer("binvoice", "a", None, Some(&avoir), None, 0, |_| None).unwrap();
        assert_eq!(t.quoi, "Avoir A-1");
    }

    #[test]
    fn un_brouillon_ne_se_suit_pas_sauf_efface() {
        let d = json!({"status": "draft", "title": "Film"});
        assert!(note(None, Some(d.clone()), None).is_none());
        let t = note(Some(d), None, None).unwrap();
        assert_eq!((t.geste, t.quoi.as_str()), (Geste::Efface, "Devis Film"));
        assert!(!suivie("r.key") && !suivie("r.journal"));
    }
}
