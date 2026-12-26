//! L'IA d'une personne travaille dans sa prospection (MCP, L-17) : le protocole et les outils,
//! sans réseau ni fichier. L'app transporte les lignes.
//!
//! L'IA agit au nom de la personne qui l'a reliée, avec les règles de l'interface. Ses ajouts sont
//! « à vérifier », signés, et s'annulent d'un bloc. Elle ne peut ni marquer un message envoyé, ni
//! supprimer, ni lever « Ne plus contacter », ni voir ou toucher un dossier, un devis, une facture :
//! ces outils n'existent pas.

use crate::base::Base;
use crate::ia::{Ajout, ContactTrouve, SocieteTrouvee};
use crate::importation::{Ligne, cle_societe, ouvrir_lot, retoucher};
use crate::model::*;
use crate::prospection::{Consignes, Objectif, avancement};
use crate::texte::fold;
use crate::{Refus, rules};
use serde_json::{Value, json};
use std::collections::HashSet;

/// Les versions du protocole comprises, la plus récente d'abord.
const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// Une IA reliée, le temps de sa connexion.
#[derive(Clone, Debug, Default)]
pub struct Connexion {
    /// Le nom que l'application donne (« Claude »).
    client: String,
    /// Ses ajouts, à annuler d'un bloc.
    lot: Option<String>,
    /// Les pistes dont elle a écrit le message : elle peut le reprendre.
    messages: HashSet<String>,
}

impl Connexion {
    /// Le lot de ses ajouts, s'il y en a eu.
    pub fn lot(&self) -> Option<&str> {
        self.lot.as_deref()
    }
}

/// Répond à une ligne reçue ; `None` pour une notification.
pub fn repondre(
    base: &mut Base,
    c: &mut Connexion,
    ligne: &str,
    aujourdhui: &str,
    quand: i64,
) -> Option<Value> {
    let Ok(m) = serde_json::from_str::<Value>(ligne) else {
        return Some(erreur(&Value::Null, -32_700, "JSON illisible"));
    };
    let id = m.get("id").cloned()?;
    let p = &m["params"];
    let resultat = match m["method"].as_str().unwrap_or_default() {
        "initialize" => {
            c.client = p["clientInfo"]["title"]
                .as_str()
                .or(p["clientInfo"]["name"].as_str())
                .unwrap_or("IA")
                .chars()
                .filter(|x| !x.is_control())
                .take(40)
                .collect();
            let voulue = p["protocolVersion"].as_str().unwrap_or_default();
            let version = VERSIONS
                .iter()
                .find(|v| **v == voulue)
                .unwrap_or(&VERSIONS[0]);
            json!({
                "protocolVersion": version,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "reelin", "title": "Reelin", "version": env!("CARGO_PKG_VERSION")},
                "instructions": "Prospection de Reelin. Lis d'abord `consignes` et `voir_objectifs`. \
                    N'ajoute que des informations professionnelles publiques, vues sur une page dont tu \
                    donnes l'adresse ; n'invente rien, laisse vide ce que tu ignores. Tout ce que tu \
                    ajoutes est relu par une personne."
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools": outils(base)}),
        "tools/call" => {
            let nom = p["name"].as_str().unwrap_or_default();
            if !outils(base).iter().any(|o| o["name"] == nom) {
                return Some(erreur(&id, -32_602, "Outil inconnu"));
            }
            let (texte, rate) = match appeler(base, c, nom, &p["arguments"], aujourdhui, quand) {
                Ok(v) => (v.to_string(), false),
                Err(e) => (e.to_string(), true),
            };
            json!({"content": [{"type": "text", "text": texte}], "isError": rate})
        }
        _ => return Some(erreur(&id, -32_601, "Méthode inconnue")),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": resultat}))
}

fn erreur(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// Les outils permis par les réglages de l'organisation.
fn outils(base: &Base) -> Vec<Value> {
    let texte = |d: &str| json!({"type": "string", "description": d});
    let outil = |nom: &str, titre: &str, quoi: &str, champs: Value, requis: &[&str], lit: bool| {
        json!({
            "name": nom, "title": titre, "description": quoi,
            "inputSchema": {"type": "object", "properties": champs, "required": requis,
                "additionalProperties": false},
            "annotations": {"readOnlyHint": lit, "destructiveHint": false, "openWorldHint": false}
        })
    };
    let mut v = vec![
        outil(
            "consignes",
            "Lire les consignes",
            "Les marques, leurs consignes de prospection et les longueurs de message.",
            json!({}),
            &[],
            true,
        ),
        outil(
            "voir_objectifs",
            "Voir mes objectifs",
            "Les objectifs de prospection en cours de la personne, et où ils en sont.",
            json!({}),
            &[],
            true,
        ),
        outil(
            "voir_pistes",
            "Voir les pistes",
            "Qui est suivi, par qui, où ça en est. À lire avant tout ajout, pour éviter les \
             doublons.",
            json!({
                "recherche": texte("Nom, société ou poste ; vide : tout"),
                "seulement_les_miennes": {"type": "boolean"},
                "page": {"type": "integer", "minimum": 1}
            }),
            &[],
            true,
        ),
        outil(
            "ajouter_contacts",
            "Ajouter une société et ses contacts",
            "Ajoute des contacts d'une société, avec leur piste, « à vérifier ». Reelin refuse ce \
             qui est déjà suivi ou à ne plus contacter, et dit pourquoi.",
            json!({
                "marque": texte("Le nom de la marque"),
                "objectif": texte("Identifiant de l'objectif, s'il y en a un"),
                "cible": {"type": "string", "enum": ["agence", "annonceur", "ancien_client"]},
                "societe": {
                    "type": "object",
                    "properties": {
                        "nom": texte("Nom courant"),
                        "activite": texte("En quelques mots"),
                        "lieu": texte("Ville ou département"),
                        "site": texte("Adresse du site"),
                        "pourquoi": texte("Le fait récent qui justifie le contact"),
                        "source": texte("Adresse web de la page où ce fait est écrit"),
                        "source_date": texte("Date de cette page"),
                        "angle": texte("Ce que la marque pourrait proposer"),
                        "contre": texte("Ce qui plaide contre un contact")
                    },
                    "required": ["nom", "activite", "pourquoi", "source"]
                },
                "contacts": {"type": "array", "minItems": 1, "maxItems": 12, "items": {
                    "type": "object",
                    "properties": {
                        "prenom": texte("Prénom"),
                        "nom": texte("Nom"),
                        "poste": texte("Poste actuel, tel qu'il est publié"),
                        "linkedin": texte("Adresse du profil, si elle a été vue"),
                        "source": texte("Adresse web où cette personne est citée"),
                        "raison": texte("Pourquoi cette personne"),
                        "priorite": {"type": "string", "enum": ["A", "B", "C"]}
                    },
                    "required": ["prenom", "nom", "poste"]
                }}
            }),
            &["marque", "societe", "contacts"],
            false,
        ),
        outil(
            "completer_fiche",
            "Compléter une fiche",
            "Remplit les cases vides d'un contact suivi par la personne ; ne remplace jamais ce \
             qui est écrit.",
            json!({
                "piste": texte("Identifiant de la piste"),
                "poste": texte("Poste actuel"),
                "linkedin": texte("Adresse du profil"),
                "email": texte("Adresse publiée, jamais déduite"),
                "telephone": texte("Numéro professionnel publié")
            }),
            &["piste"],
            false,
        ),
        outil(
            "preparer_message",
            "Préparer un message",
            "Écrit le prochain message d'une piste, que la personne relira et enverra elle-même.",
            json!({
                "piste": texte("Identifiant de la piste"),
                "message": texte("Le message, dans la longueur donnée par `voir_pistes`")
            }),
            &["piste", "message"],
            false,
        ),
    ];
    if base.droits.mcp_echanges {
        v.push(outil(
            "lire_echanges",
            "Lire les échanges d'une piste",
            "Ce qui a été noté avec un contact suivi par la personne.",
            json!({"piste": texte("Identifiant de la piste")}),
            &["piste"],
            true,
        ));
    }
    v
}

fn appeler(
    base: &mut Base,
    c: &mut Connexion,
    nom: &str,
    a: &Value,
    aujourdhui: &str,
    quand: i64,
) -> Result<Value, Refus> {
    if !base.droits.mcp {
        return Err(Refus::Champ(
            "Le travail d'une IA dans Reelin est désactivé (Réglages › Profils et droits).".into(),
        ));
    }
    let texte = |champ: &str| a[champ].as_str().unwrap_or_default().trim().to_owned();
    Ok(match nom {
        "consignes" => consignes(base),
        "voir_objectifs" => {
            let q = base.qui();
            // Les siens seulement : ceux qu'un collègue partage ne regardent pas son IA.
            let v: Vec<Value> = base
                .objectifs_visibles(aujourdhui)
                .into_iter()
                .filter(|o| o.pour(q))
                .map(|o| objectif(base, o))
                .collect();
            json!({"objectifs": v})
        }
        "voir_pistes" => {
            let miennes = a["seulement_les_miennes"].as_bool().unwrap_or(false);
            let page = a["page"].as_u64().unwrap_or(1).max(1) as usize;
            voir_pistes(base, &fold(&texte("recherche")), miennes, page)
        }
        "ajouter_contacts" => ajouter(base, c, a, aujourdhui, quand)?,
        "completer_fiche" => {
            let l = ma_piste(base, &texte("piste"))?;
            let lien = texte("linkedin");
            if !lien.is_empty() && !lien.starts_with("https://") {
                return Err(Refus::Champ("Le profil est une adresse https://".into()));
            }
            let ligne = Ligne {
                poste: texte("poste"),
                linkedin: lien,
                email: texte("email"),
                telephone: texte("telephone"),
                ..Default::default()
            };
            let lot = lot(base, c, quand);
            let change = retoucher(base, &lot, l, &ligne, quand)?;
            json!({"complete": change})
        }
        "preparer_message" => {
            let mut l = ma_piste(base, &texte("piste"))?;
            let m = texte("message");
            let max = longueur(base, &l);
            if m.is_empty() || m.chars().count() > max as usize {
                return Err(Refus::Champ(format!(
                    "Le message fait de 1 à {max} caractères, espaces compris."
                )));
            }
            if !l.message.trim().is_empty() && !c.messages.contains(&l.id) {
                return Err(Refus::Champ(
                    "Un message est déjà prêt : la personne le garde ou l'efface.".into(),
                ));
            }
            c.messages.insert(l.id.clone());
            l.message = m;
            let lot = lot(base, c, quand);
            retoucher(base, &lot, l, &Ligne::default(), quand)?;
            json!({"pret": true})
        }
        "lire_echanges" => {
            let l = ma_piste(base, &texte("piste"))?;
            let mut v: Vec<&Echange> = base
                .echanges
                .values()
                .filter(|e| e.piste.as_ref() == Some(&l.id))
                .collect();
            v.sort_by_key(|e| e.modifie);
            let v: Vec<Value> = v
                .into_iter()
                .map(|e| json!({"date": e.date, "par": e.auteur, "texte": e.texte}))
                .collect();
            json!({"echanges": v})
        }
        _ => return Err(Refus::Introuvable),
    })
}

/// Le lot de cette connexion, ouvert au premier ajout.
fn lot(base: &mut Base, c: &mut Connexion, quand: i64) -> String {
    if let Some(id) = &c.lot
        && base.lots.get(id).is_some_and(|l| l.annule.is_none())
    {
        return id.clone();
    }
    let id = ouvrir_lot(base, &source(c), quand);
    c.lot = Some(id.clone());
    id
}

fn source(c: &Connexion) -> String {
    format!("{}, depuis son application", c.client)
}

fn longueur(base: &Base, l: &Piste) -> u32 {
    match base.longueur_max(l) {
        0 => base.regles.message_max,
        n => n,
    }
}

/// Une piste ouverte suivie par la personne, et dont le contact accepte d'être contacté.
fn ma_piste(base: &Base, id: &str) -> Result<Piste, Refus> {
    let l = base.pistes.get(id).ok_or(Refus::Introuvable)?;
    if !base.qui().est(&l.responsable, l.responsable_id.as_deref()) {
        return Err(Refus::Champ(format!(
            "Cette piste est suivie par {}.",
            l.responsable
        )));
    }
    if base
        .personnes
        .get(&l.personne)
        .is_some_and(|p| p.opposee.is_some())
    {
        return Err(Refus::NePlusContacter);
    }
    if !l.statut.ouverte() {
        return Err(Refus::Champ("Cette piste est fermée.".into()));
    }
    Ok(l.clone())
}

fn consignes(base: &Base) -> Value {
    let r = &base.regles;
    let marques: Vec<Value> = base
        .marques
        .values()
        .map(|m| {
            let mut v = json!({"nom": m.nom, "site": m.site});
            if let Some(c) = r.marques.get(&m.id) {
                for (titre, texte) in Consignes::TITRES.iter().zip(c.champs()) {
                    v[*titre] = json!(texte);
                }
            }
            v
        })
        .collect();
    json!({
        "communes": r.communes, "marques": marques,
        "contacts_par_pme": [r.pme.0, r.pme.1],
        "contacts_par_grande_entreprise": [r.grande.0, r.grande.1],
        "toujours": "Une personne, une seule marque. « Ne plus contacter » est définitif. \
            Une seule relance."
    })
}

fn objectif(base: &Base, o: &Objectif) -> Value {
    let a = avancement(base, o);
    json!({
        "id": o.id, "nombre": o.nombre, "faits": a.contacts, "reponses": a.reponses,
        "marque": o.marque.as_ref().map(|m| base.nom_marque(m)),
        "cible": o.cible.map(Cible::libelle), "secteur": o.secteur, "zone": o.zone,
        "mot": o.mot, "echeance": o.echeance
    })
}

fn voir_pistes(base: &Base, cherche: &str, miennes: bool, page: usize) -> Value {
    const PAR_PAGE: usize = 50;
    let q = base.qui();
    let mut v: Vec<Value> = vec![];
    let mut total = 0;
    for l in base.pistes.values() {
        let mienne = q.est(&l.responsable, l.responsable_id.as_deref());
        let Some(p) = base.personnes.get(&l.personne) else {
            continue;
        };
        let societe = p.societe.as_ref().and_then(|s| base.societes.get(s));
        let nom = societe.map(|s| s.nom.as_str()).unwrap_or_default();
        let ici = fold(&format!("{} {nom} {}", p.nom_complet(), p.poste));
        if (miennes && !mienne) || !ici.contains(cherche) {
            continue;
        }
        total += 1;
        if total <= (page - 1) * PAR_PAGE || total > page * PAR_PAGE {
            continue;
        }
        let mut x = json!({
            "piste": l.id, "personne": p.nom_complet(), "societe": nom,
            "marque": base.nom_marque(&l.marque), "suivie_par": l.responsable,
            "etape": l.statut.libelle(),
        });
        if p.opposee.is_some() {
            x["ne_plus_contacter"] = json!(true);
        } else if mienne {
            x["poste"] = json!(p.poste);
            x["linkedin"] = json!(p.linkedin);
            x["a_verifier"] = json!(l.a_verifier);
            x["message_pret"] = json!(!l.message.trim().is_empty());
            x["longueur_message"] = json!(longueur(base, l));
        }
        v.push(x);
    }
    json!({"pistes": v, "total": total, "page": page, "pages": total.div_ceil(PAR_PAGE)})
}

fn ajouter(
    base: &mut Base,
    c: &mut Connexion,
    a: &Value,
    aujourdhui: &str,
    quand: i64,
) -> Result<Value, Refus> {
    let illisible = |_| Refus::Champ("Société ou contacts mal remplis.".into());
    let s: SocieteTrouvee = serde_json::from_value(a["societe"].clone()).map_err(illisible)?;
    let v: Vec<ContactTrouve> = serde_json::from_value(a["contacts"].clone()).map_err(illisible)?;
    if cle_societe(&s.nom).is_empty() || v.is_empty() || v.len() > 12 {
        return Err(Refus::Champ(
            "Il faut une société et de 1 à 12 contacts.".into(),
        ));
    }
    if !s.source.starts_with("http") {
        return Err(Refus::Champ("Il manque l'adresse de la source.".into()));
    }
    let marque = fold(a["marque"].as_str().unwrap_or_default());
    let marque = base
        .marques
        .values()
        .find(|m| fold(&m.nom) == marque)
        .map(|m| m.id.clone())
        .ok_or_else(|| Refus::Champ("Marque inconnue : lis `consignes`.".into()))?;
    let q = base.qui();
    let objectif = a["objectif"].as_str().filter(|o| {
        base.objectifs
            .get(*o)
            .is_some_and(|o| o.pour(q) && o.en_cours(aujourdhui))
    });
    let ajout = Ajout {
        source: source(c),
        marque,
        objectif: objectif.map(str::to_owned),
        lot: c.lot.clone(),
    };
    let cible = serde_json::from_value(a["cible"].clone()).ok();
    let demandes = v.len();
    let b = base.ajouter_contacts(&ajout, &s, cible, &v, aujourdhui, quand)?;
    c.lot = Some(b.lot);
    Ok(json!({
        "ajoutes": b.pistes,
        "ecartes": demandes - b.pistes,
        "note": "À vérifier par la personne. Un contact écarté était déjà connu, ou à ne plus contacter.",
        "le": rules::jour_de(quand)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::importation::annuler;

    const JOUR: &str = "2026-12-23";

    fn base() -> Base {
        let mut b = Base {
            moi: "Nora".into(),
            ..Default::default()
        };
        b.droits.mcp = true;
        b.enregistrer_marque(
            Marque {
                id: "m1".into(),
                nom: "Marque Une".into(),
                ..Default::default()
            },
            1,
        );
        b
    }

    fn appel(b: &mut Base, c: &mut Connexion, nom: &str, a: Value, quand: i64) -> (String, bool) {
        let ligne = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": nom, "arguments": a}});
        let r = repondre(b, c, &ligne.to_string(), JOUR, quand).unwrap();
        (
            r["result"]["content"][0]["text"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            r["result"]["isError"] == true || r.get("error").is_some(),
        )
    }

    fn moulin(nom: &str) -> Value {
        json!({"marque": "marque une",
            "societe": {"nom": "Moulin Test", "activite": "Farines", "pourquoi": "Ouvre un atelier",
                "source": "https://exemple.fr/a"},
            "contacts": [{"prenom": "Élodie", "nom": nom, "poste": "Directrice"}]})
    }

    #[test]
    fn protocole() {
        let mut b = base();
        let mut c = Connexion::default();
        let mut r = |l: &str| repondre(&mut b, &mut c, l, JOUR, 1);
        let i = r(
            r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"claude-ai"}}}"#,
        )
        .unwrap();
        assert_eq!(i["result"]["protocolVersion"], "2025-06-18");
        assert!(r(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
        assert_eq!(r("{").unwrap()["error"]["code"], -32_700);
        assert_eq!(
            r(r#"{"id":2,"method":"autre"}"#).unwrap()["error"]["code"],
            -32_601
        );
        let l = r(r#"{"id":3,"method":"tools/list"}"#).unwrap();
        let noms: Vec<&str> = l["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|o| o["name"].as_str())
            .collect();
        assert_eq!(noms.len(), 6);
        assert!(!noms.contains(&"lire_echanges"), "coupé par défaut");
    }

    #[test]
    fn ajouter_ecrire_annuler() {
        let mut b = base();
        let mut c = Connexion::default();
        let (t, rate) = appel(&mut b, &mut c, "ajouter_contacts", moulin("Un"), 10);
        assert!(!rate, "{t}");
        let l = b.pistes.values().next().unwrap().clone();
        assert!(l.a_verifier && l.origine == Some(Origine::Ia));
        let m = |t: &str| json!({"piste": l.id, "message": t});
        assert!(!appel(&mut b, &mut c, "preparer_message", m("Bonjour ?"), 11).1);
        assert!(!appel(&mut b, &mut c, "preparer_message", m("Bonsoir ?"), 12).1);
        assert!(appel(&mut b, &mut c, "preparer_message", m(&"a".repeat(501)), 13).1);
        assert_eq!(b.pistes[&l.id].message, "Bonsoir ?");
        let f = json!({"piste": l.id, "poste": "Autre", "email": "e@exemple.fr"});
        assert!(!appel(&mut b, &mut c, "completer_fiche", f, 14).1);
        let p = &b.personnes[&l.personne];
        assert_eq!(
            (p.poste.as_str(), p.email.as_str()),
            ("Directrice", "e@exemple.fr")
        );
        assert!(!appel(&mut b, &mut c, "ajouter_contacts", moulin("Deux"), 15).1);
        assert_eq!((b.lots.len(), b.pistes.len()), (1, 2));
        let lot = b.lots.keys().next().unwrap().clone();
        assert_eq!(annuler(&mut b, &lot, 20).unwrap(), (2, 0));
        assert!(b.pistes.is_empty() && b.societes.is_empty());
    }

    #[test]
    fn jamais_plus_que_la_personne() {
        let mut b = base();
        let mut c = Connexion::default();
        appel(&mut b, &mut c, "ajouter_contacts", moulin("Un"), 10);
        let l = b.pistes.values().next().unwrap().clone();
        let m = json!({"piste": l.id, "message": "Bonjour"});
        // Un message écrit par la personne n'est pas remplacé.
        let mut sien = l.clone();
        sien.message = "Le mien".into();
        b.modifier_piste(sien, 11).unwrap();
        assert!(
            appel(
                &mut b,
                &mut Connexion::default(),
                "preparer_message",
                m.clone(),
                12
            )
            .1
        );
        // L'IA d'une autre personne ne touche pas à ses pistes et n'en voit pas le détail.
        b.moi = "Hugo".into();
        assert!(appel(&mut b, &mut c, "preparer_message", m.clone(), 13).1);
        let (t, _) = appel(&mut b, &mut c, "voir_pistes", json!({}), 14);
        assert!(t.contains("Nora") && !t.contains("Directrice"));
        b.moi = "Nora".into();
        b.ne_plus_contacter(&l.personne, 15).unwrap();
        assert!(appel(&mut b, &mut c, "preparer_message", m, 16).1);
        assert!(appel(&mut b, &mut c, "marquer_envoye", json!({}), 17).1);
        b.droits.mcp = false;
        assert!(appel(&mut b, &mut c, "voir_pistes", json!({}), 18).1);
    }
}
