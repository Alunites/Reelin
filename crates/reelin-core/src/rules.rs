//! Les règles mécaniques, tenues par le code et non par le LLM.

use crate::model::*;
use crate::{Base, Refus};

/// NOM en majuscules.
pub fn nom(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_uppercase()
}

/// Prénom : initiale en majuscule à chaque partie (Jean-Pierre, Anne Marie).
pub fn prenom(s: &str) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = String::new();
    let mut debut = true;
    for c in s.chars() {
        if debut {
            out.extend(c.to_uppercase());
        } else {
            out.extend(c.to_lowercase());
        }
        debut = c == ' ' || c == '-';
    }
    out
}

/// Une personne n'est jamais suivie pour deux marques à la fois ; une personne opposée ne
/// reçoit plus de piste.
pub fn peut_ouvrir_piste(
    b: &Base,
    personne: &str,
    marque: &str,
    sauf: Option<&str>,
) -> Result<(), Refus> {
    let p = b.personnes.get(personne).ok_or(Refus::Introuvable)?;
    if p.opposee.is_some() {
        return Err(Refus::NePlusContacter);
    }
    if let Some(s) = p.societe.as_ref().and_then(|s| b.societes.get(s))
        && s.exclue.as_ref().is_some_and(|x| x.vaut_pour(marque))
    {
        return Err(Refus::SocieteExclue(s.nom.clone()));
    }
    if let Some(autre) = b.pistes.values().find(|l| {
        l.personne == personne
            && l.statut.ouverte()
            && l.marque != marque
            && Some(l.id.as_str()) != sauf
    }) {
        return Err(Refus::AutreMarque(b.nom_marque(&autre.marque)));
    }
    Ok(())
}

/// Prochain numéro de dossier : au moins le premier réglé, après le plus haut déjà donné.
pub fn prochain_numero(b: &Base) -> u32 {
    let max = b.dossiers.values().map(|d| d.numero).max().unwrap_or(0);
    b.reglages.premier_dossier.max(max + 1)
}

/// Le premier numéro ne descend jamais sous un numéro déjà donné (D-26).
pub fn premier_numero_possible(b: &Base, n: u32) -> Result<(), Refus> {
    if n == 0 {
        return Err(Refus::Champ("Le numéro doit être positif.".into()));
    }
    if let Some(max) = b.dossiers.values().map(|d| d.numero).max()
        && n <= max
    {
        return Err(Refus::NumeroTropBas(max + 1));
    }
    Ok(())
}

/// Jour civil (UTC) d'un instant en millisecondes : `AAAA-MM-JJ`.
pub fn jour_de(ms: i64) -> String {
    let (y, m, d) = civil(ms.div_euclid(86_400_000));
    format!("{y:04}-{m:02}-{d:02}")
}

/// Jours depuis 1970 → (année, mois, jour), algorithme de Howard Hinnant.
pub fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// `AAAA-MM-JJ` → jours depuis 1970.
pub fn jours(date: &str) -> Option<i64> {
    let mut it = date.split('-');
    let y: i64 = it.next()?.parse().ok()?;
    let m: i64 = it.next()?.parse().ok()?;
    let d: i64 = it.next()?.parse().ok()?;
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// Un jour travaillé : lundi à vendredi (le jour 0, 1er janvier 1970, était un jeudi), hors jours
/// fériés.
pub fn ouvre(jour: i64) -> bool {
    (jour + 3).rem_euclid(7) < 5 && !ferie(jour)
}

/// Les jours fériés communs à toute la France (Code du travail, L3133-1).
pub fn ferie(jour: i64) -> bool {
    let (a, m, j) = civil(jour);
    if matches!(
        (m, j),
        (1, 1) | (5, 1) | (5, 8) | (7, 14) | (8, 15) | (11, 1) | (11, 11) | (12, 25)
    ) {
        return true;
    }
    // Lundi de Pâques, Ascension, lundi de Pentecôte.
    let p = paques(a);
    [p + 1, p + 39, p + 50].contains(&jour)
}

/// Le dimanche de Pâques (calcul grégorien anonyme).
fn paques(a: i64) -> i64 {
    let (g, s, r) = (a % 19, a / 100, a % 100);
    let h = (19 * g + s - s / 4 - (s - (s + 8) / 25 + 1) / 3 + 15) % 30;
    let l = (32 + 2 * (s % 4) + 2 * (r / 4) - h - r % 4) % 7;
    let m = (g + 11 * h + 22 * l) / 451;
    let n = h + l - 7 * m + 114;
    jours(&format!("{a}-{:02}-{:02}", n / 31, n % 31 + 1)).unwrap_or_default()
}

/// Le lundi de la semaine d'une date.
pub fn lundi(date: &str) -> String {
    jours(date).map_or_else(
        || date.to_owned(),
        |j| jour_de((j - (j + 3).rem_euclid(7)) * 86_400_000),
    )
}

/// Le jour qui vient `n` jours ouvrés après une date.
pub fn jours_ouvres_apres(date: &str, n: i64) -> Option<String> {
    let mut jour = jours(date)?;
    for _ in 0..n {
        jour += 1;
        while !ouvre(jour) {
            jour += 1;
        }
    }
    Some(jour_de(jour * 86_400_000))
}

/// `n` jours plus tard, au premier jour travaillé ; le jour même pour 0.
pub fn dans(date: &str, n: i64) -> String {
    let Some(mut jour) = jours(date) else {
        return date.to_owned();
    };
    jour += n;
    while n > 0 && !ouvre(jour) {
        jour += 1;
    }
    jour_de(jour * 86_400_000)
}

/// Si l'action prévue est déjà une relance.
pub fn est_relance(action: &str) -> bool {
    crate::texte::fold(action).starts_with("relanc")
}

/// Les sociétés où quelqu'un a répondu, avec cette personne : on ne sollicite pas ses collègues
/// pendant l'échange.
pub fn societes_en_discussion(b: &Base) -> std::collections::HashMap<&str, &str> {
    b.pistes
        .values()
        .filter(|l| matches!(l.statut, Statut::EnDiscussion | Statut::Devis))
        .filter_map(|l| {
            let p = b.personnes.get(&l.personne)?;
            Some((p.societe.as_deref()?, p.id.as_str()))
        })
        .collect()
}

/// La personne qui a répondu dans la société de cette piste, si ce n'est pas elle.
pub fn collegue_en_discussion<'a>(
    b: &'a Base,
    en_discussion: &std::collections::HashMap<&str, &'a str>,
    l: &Piste,
) -> Option<&'a str> {
    if !matches!(
        l.statut,
        Statut::AInviter | Statut::Invitee | Statut::Connectee
    ) {
        return None;
    }
    let societe = b.personnes.get(&l.personne)?.societe.as_deref()?;
    en_discussion
        .get(societe)
        .copied()
        .filter(|p| *p != l.personne)
}

/// « 11 déc. » ou « 11 déc. 2025 » si l'année diffère.
pub fn date_courte(date: &str, annee_courante: i64) -> String {
    const MOIS: [&str; 12] = [
        "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.",
        "déc.",
    ];
    let Some(j) = jours(date) else {
        return date.to_owned();
    };
    let (y, m, d) = civil(j);
    if y == annee_courante {
        format!("{d} {}", MOIS[m as usize - 1])
    } else {
        format!("{d} {} {y}", MOIS[m as usize - 1])
    }
}

/// Ce qui est à faire aujourd'hui ou en retard, pour une personne (ou toute l'équipe).
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Piste { piste: String, retard: i64 },
    Dossier { dossier: String, retard: i64 },
}

pub fn actions_du_jour(b: &Base, aujourdhui: &str, responsable: Option<crate::Qui>) -> Vec<Action> {
    let today = jours(aujourdhui).unwrap_or(0);
    let mien = |r: &str, id: Option<&str>| responsable.is_none_or(|x| x.est(r, id));
    let mut out = vec![];
    let en_discussion = societes_en_discussion(b);
    for l in b.pistes.values() {
        if !l.statut.ouverte() || !mien(&l.responsable, l.responsable_id.as_deref()) {
            continue;
        }
        if b.personnes
            .get(&l.personne)
            .is_some_and(|p| p.opposee.is_some())
            || collegue_en_discussion(b, &en_discussion, l).is_some()
        {
            continue;
        }
        if let Some(e) = l.echeance.as_deref().and_then(jours)
            && e <= today
        {
            out.push(Action::Piste {
                piste: l.id.clone(),
                retard: today - e,
            });
        }
    }
    for d in b.dossiers.values() {
        if !mien(&d.responsable, d.responsable_id.as_deref())
            || matches!(d.etape, Etape::Paye | Etape::Perdu)
            || b.doublons.contains_key(&d.id)
        {
            continue;
        }
        if let Some(e) = d.echeance.as_deref().and_then(jours)
            && e <= today
        {
            out.push(Action::Dossier {
                dossier: d.id.clone(),
                retard: today - e,
            });
        }
    }
    out
}

/// La semaine qui vient : aujourd'hui et les jours travaillés suivants, `n` en tout.
pub fn jours_a_venir(aujourdhui: i64, n: usize) -> Vec<i64> {
    std::iter::once(aujourdhui)
        .chain((aujourdhui + 1..).filter(|j| ouvre(*j)))
        .take(n)
        .collect()
}

/// Ce qui est prévu un de ces jours-là, aujourd'hui excepté (`actions_du_jour` le dit) : le rang
/// du jour, et l'action. Une échéance un jour chômé se voit au jour travaillé qui suit.
pub fn a_venir(b: &Base, semaine: &[i64], responsable: Option<crate::Qui>) -> Vec<(usize, Action)> {
    let (Some(&premier), Some(&dernier)) = (semaine.first(), semaine.last()) else {
        return vec![];
    };
    // Le même tri qu'aujourd'hui, comme si l'on était au dernier jour.
    let fin = jour_de(dernier * 86_400_000);
    actions_du_jour(b, &fin, responsable)
        .into_iter()
        .filter_map(|a| {
            let retard = match &a {
                Action::Piste { retard, .. } | Action::Dossier { retard, .. } => *retard,
            };
            let jour = dernier - retard;
            (jour > premier).then(|| (semaine.partition_point(|j| *j < jour), a))
        })
        .collect()
}

fn datee(e: &Option<String>) -> bool {
    e.as_deref().is_some_and(|e| jours(e).is_some())
}

/// Une piste déjà contactée, sans date de prochaine action. Avec un dossier, c'est lui qui la dit.
pub fn piste_sans_suite(l: &crate::Piste) -> bool {
    l.statut.ouverte() && l.statut != Statut::AInviter && l.dossier.is_none() && !datee(&l.echeance)
}

/// Ce qui avance sans suite prévue (O3) : les pistes déjà contactées, et les dossiers à vendre,
/// sans date de prochaine action.
pub fn sans_suite(b: &Base, responsable: Option<crate::Qui>) -> (Vec<String>, Vec<String>) {
    let mien = |r: &str, id: Option<&str>| responsable.is_none_or(|x| x.est(r, id));
    let pistes = b
        .pistes
        .values()
        .filter(|l| piste_sans_suite(l) && mien(&l.responsable, l.responsable_id.as_deref()))
        .map(|l| l.id.clone())
        .collect();
    let dossiers = b
        .dossiers
        .values()
        .filter(|d| {
            matches!(d.etape, Etape::AvantVente | Etape::AppelOffres)
                && !datee(&d.echeance)
                && !b.doublons.contains_key(&d.id)
                && mien(&d.responsable, d.responsable_id.as_deref())
        })
        .map(|d| d.id.clone())
        .collect();
    (pistes, dossiers)
}

/// Sociétés clientes sans devis signé ni échange depuis `dormant_jours` (D-07).
pub fn clients_dormants(b: &Base, aujourdhui: &str) -> Vec<String> {
    let today = jours(aujourdhui).unwrap_or(0);
    let limite = today - b.reglages.dormant_jours as i64;
    b.societes
        .values()
        .filter(|s| s.client)
        .filter(|s| {
            let dossiers: Vec<&Dossier> = b
                .dossiers
                .values()
                .filter(|d| {
                    d.societe.as_deref() == Some(s.id.as_str()) && !b.doublons.contains_key(&d.id)
                })
                .collect();
            let en_cours = dossiers
                .iter()
                .any(|d| !matches!(d.etape, Etape::Facture | Etape::Paye | Etape::Perdu));
            let dernier = dossiers
                .iter()
                .flat_map(|d| {
                    b.echanges
                        .values()
                        .filter(move |e| {
                            e.dossier.as_deref().map(|x| b.dossier_de(x)) == Some(d.id.as_str())
                        })
                        .filter_map(|e| jours(&e.date))
                })
                .max()
                .unwrap_or(i64::MIN);
            !en_cours && dernier < limite
        })
        .map(|s| s.id.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_semaine_qui_vient_saute_les_jours_chomes() {
        // Jeudi 24 décembre 2026 : Noël et le week-end passent.
        let j = |d: &str| jours(d).unwrap();
        let s = jours_a_venir(j("2026-12-24"), 3);
        assert_eq!(s, [j("2026-12-24"), j("2026-12-28"), j("2026-12-29")]);
        let mut b = Base::default();
        for (id, e) in [
            ("a", "2026-12-24"),
            ("b", "2026-12-26"),
            ("c", "2026-12-29"),
            ("d", "2026-12-30"),
        ] {
            let d = crate::Dossier {
                id: id.into(),
                echeance: Some(e.into()),
                ..Default::default()
            };
            b.dossiers.insert(id.into(), d);
        }
        let v: Vec<_> = a_venir(&b, &s, None)
            .into_iter()
            .map(|(i, a)| match a {
                Action::Dossier { dossier, .. } => (i, dossier),
                Action::Piste { piste, .. } => (i, piste),
            })
            .collect();
        assert_eq!(v, [(1, "b".to_owned()), (2, "c".to_owned())]);
        // Un doublon fusionné n'est plus à suivre ; défaire la fusion le ramène.
        b.doublons.insert("c".into(), "b".into());
        assert_eq!(a_venir(&b, &s, None).len(), 1);
        b.doublons.clear();
        assert_eq!(a_venir(&b, &s, None).len(), 2);
    }

    fn base() -> (Base, String, String, String) {
        let mut b = Base::default();
        let m1 = b.enregistrer_marque(
            Marque {
                nom: "Alunites".into(),
                ..Default::default()
            },
            1,
        );
        let m2 = b.enregistrer_marque(
            Marque {
                nom: "Cadence".into(),
                ..Default::default()
            },
            1,
        );
        let p = b
            .enregistrer_personne(
                Personne {
                    prenom: "claire".into(),
                    nom: "Duval".into(),
                    ..Default::default()
                },
                1,
            )
            .unwrap();
        (b, m1, m2, p)
    }

    #[test]
    fn jours_feries_sautes() {
        let f = |d: &str| ferie(jours(d).unwrap());
        for d in [
            "2026-04-06",
            "2026-05-14",
            "2026-05-25",
            "2027-03-29",
            "2027-05-06",
            "2027-05-17",
            "2026-12-25",
        ] {
            assert!(f(d), "{d}");
        }
        assert!(!f("2026-12-24") && !f("2027-03-28"));
        assert_eq!(
            jours_ouvres_apres("2026-12-24", 1).as_deref(),
            Some("2026-12-28")
        );
    }

    #[test]
    fn noms() {
        assert_eq!(nom(" de  la Tour "), "DE LA TOUR");
        assert_eq!(prenom("jean-pierre"), "Jean-Pierre");
        assert_eq!(prenom("ANNE marie"), "Anne Marie");
    }

    #[test]
    fn une_personne_une_marque() {
        let (mut b, m1, m2, p) = base();
        let l = b
            .nouvelle_piste(
                Piste {
                    personne: p.clone(),
                    marque: m1.clone(),
                    ..Default::default()
                },
                2,
            )
            .unwrap();
        let err = b
            .nouvelle_piste(
                Piste {
                    personne: p.clone(),
                    marque: m2.clone(),
                    ..Default::default()
                },
                3,
            )
            .unwrap_err();
        assert_eq!(err, Refus::AutreMarque("Alunites".into()));
        b.changer_statut(&l, Statut::Perdue, 4).unwrap();
        assert!(
            b.nouvelle_piste(
                Piste {
                    personne: p.clone(),
                    marque: m2,
                    ..Default::default()
                },
                5
            )
            .is_ok()
        );
        // Rouvrir la première piste tomberait sur l'autre marque.
        assert!(b.changer_statut(&l, Statut::Invitee, 6).is_err());
        assert_eq!(b.personnes[&p].nom, "DUVAL");
        assert_eq!(b.personnes[&p].prenom, "Claire");
    }

    #[test]
    fn ne_plus_contacter_definitif() {
        let (mut b, m1, _, p) = base();
        let l = b
            .nouvelle_piste(
                Piste {
                    personne: p.clone(),
                    marque: m1.clone(),
                    ..Default::default()
                },
                2,
            )
            .unwrap();
        b.ne_plus_contacter(&p, 3).unwrap();
        assert_eq!(b.pistes[&l].statut, Statut::SansSuite);
        assert_eq!(
            b.nouvelle_piste(
                Piste {
                    personne: p.clone(),
                    marque: m1,
                    ..Default::default()
                },
                4
            ),
            Err(Refus::NePlusContacter)
        );
        let mut pers = b.personnes[&p].clone();
        pers.opposee = None;
        b.enregistrer_personne(pers, 5).unwrap();
        assert!(b.personnes[&p].opposee.is_some());
        assert!(b.changer_statut(&l, Statut::Invitee, 6).is_err());
    }

    #[test]
    fn numeros_de_dossier() {
        let mut b = Base::default();
        let a = b.ouvrir_dossier(Dossier::default(), None, 1).unwrap();
        assert_eq!(b.dossiers[&a].numero, 6000);
        let c = b.ouvrir_dossier(Dossier::default(), None, 2).unwrap();
        assert_eq!(b.dossiers[&c].numero, 6001);
        assert_eq!(
            b.regler_premier_numero(6001, 3),
            Err(Refus::NumeroTropBas(6002))
        );
        b.regler_premier_numero(6500, 3).unwrap();
        let e = b.ouvrir_dossier(Dossier::default(), None, 4).unwrap();
        assert_eq!(b.dossiers[&e].numero, 6500);
        // Le numéro ne change jamais.
        let mut d = b.dossiers[&a].clone();
        d.numero = 1;
        b.modifier_dossier(d, 5).unwrap();
        assert_eq!(b.dossiers[&a].numero, 6000);
    }

    #[test]
    fn dossier_depuis_une_piste() {
        let (mut b, m1, _, p) = base();
        let s = b
            .enregistrer_societe(
                Societe {
                    nom: "Atelier Lumen".into(),
                    ..Default::default()
                },
                1,
            )
            .unwrap();
        let mut pers = b.personnes[&p].clone();
        pers.societe = Some(s.clone());
        b.enregistrer_personne(pers, 1).unwrap();
        let l = b
            .nouvelle_piste(
                Piste {
                    personne: p.clone(),
                    marque: m1,
                    ..Default::default()
                },
                2,
            )
            .unwrap();
        let d = b
            .ouvrir_dossier(
                Dossier {
                    id: "page-1".into(),
                    numero: 6123,
                    titre: "Campagne".into(),
                    ..Default::default()
                },
                Some(&l),
                3,
            )
            .unwrap();
        assert_eq!(d, "page-1");
        assert_eq!(b.dossiers[&d].numero, 6123);
        assert_eq!(b.dossiers[&d].societe.as_deref(), Some(s.as_str()));
        assert_eq!(b.pistes[&l].statut, Statut::Devis);
        assert_eq!(b.pistes[&l].dossier.as_deref(), Some("page-1"));
        // L-25 : ouvrir un dossier ne suffit pas, il faut un devis signé (ou la main).
        assert!(!b.societes[&s].client);
        assert_eq!(b.devenir_clientes(&[s.clone(), "inconnue".into()], 4), 1);
        assert!(b.societes[&s].client);
        assert_eq!(b.devenir_clientes(&[s], 5), 0);
    }

    /// C11 : une société exclue ne reçoit plus de piste, partout ou pour une marque ; ses pistes
    /// ouvertes s'arrêtent, et l'exclusion se lève.
    #[test]
    fn une_societe_s_exclut() {
        let (mut b, m1, m2, p) = base();
        let s = b
            .enregistrer_societe(
                Societe {
                    nom: "Atelier Lumen".into(),
                    ..Default::default()
                },
                1,
            )
            .unwrap();
        let mut pers = b.personnes[&p].clone();
        pers.societe = Some(s.clone());
        b.enregistrer_personne(pers, 1).unwrap();
        let piste = |marque: &str| Piste {
            personne: p.clone(),
            marque: marque.into(),
            ..Default::default()
        };
        let l = b.nouvelle_piste(piste(&m1), 2).unwrap();
        assert_eq!(
            b.exclure_societe(&s, vec![m1.clone()], "Concurrent", 3),
            Ok(1)
        );
        assert_eq!(b.pistes[&l].statut, Statut::SansSuite);
        assert_eq!(
            b.nouvelle_piste(piste(&m1), 4),
            Err(Refus::SocieteExclue("Atelier Lumen".into()))
        );
        let l2 = b.nouvelle_piste(piste(&m2), 5).unwrap();
        assert_eq!(b.exclure_societe(&s, vec![], "", 6), Ok(1));
        assert!(b.changer_statut(&l2, Statut::Invitee, 7).is_err());
        b.reprendre_societe(&s, 8).unwrap();
        assert!(b.changer_statut(&l2, Statut::Invitee, 9).is_ok());
    }

    /// O3 et étapes : ce qui n'a pas de suite prévue se voit, et le devis signé fait avancer.
    #[test]
    fn rien_ne_reste_sans_suite() {
        let (mut b, m1, _, p) = base();
        let l = b
            .nouvelle_piste(
                Piste {
                    personne: p,
                    marque: m1,
                    ..Default::default()
                },
                2,
            )
            .unwrap();
        assert_eq!(
            sans_suite(&b, None),
            (vec![], vec![]),
            "pas encore contactée"
        );
        b.changer_statut(&l, Statut::Connectee, 3).unwrap();
        assert_eq!(sans_suite(&b, None).0, std::slice::from_ref(&l));
        let ouvrir = |b: &mut Base, etape| {
            b.ouvrir_dossier(
                Dossier {
                    etape,
                    ..Default::default()
                },
                None,
                4,
            )
            .unwrap()
        };
        let ao = ouvrir(&mut b, Etape::AppelOffres);
        let prod = ouvrir(&mut b, Etape::Production);
        assert_eq!(sans_suite(&b, None).1, std::slice::from_ref(&ao));
        assert!(b.suivre_etapes(std::slice::from_ref(&ao), std::slice::from_ref(&prod), 5));
        assert_eq!(b.dossiers[&ao].etape, Etape::Production);
        assert_eq!(b.dossiers[&prod].etape, Etape::Paye);
        assert!(!b.suivre_etapes(&[ao, prod.clone()], &[prod], 6));
    }

    /// O6 : la raison d'une perte est gardée, et s'efface si la piste reprend.
    #[test]
    fn une_perte_garde_sa_raison() {
        let (mut b, m1, _, p) = base();
        let l = b
            .nouvelle_piste(
                Piste {
                    personne: p,
                    marque: m1,
                    ..Default::default()
                },
                2,
            )
            .unwrap();
        b.arreter_piste(&l, Statut::Perdue, " Prix ", 3).unwrap();
        assert_eq!(b.pistes[&l].motif, "Prix");
        b.changer_statut(&l, Statut::Invitee, 4).unwrap();
        assert_eq!(b.pistes[&l].motif, "");
    }

    /// 24/12/2026 : une semaine plus tard, jamais un week-end ni un jour férié.
    #[test]
    fn dans_quelques_jours() {
        assert_eq!(dans("2026-12-23", 7), "2026-12-30");
        assert_eq!(
            dans("2026-12-23", 2),
            "2026-12-28",
            "Noël, puis le week-end"
        );
        assert_eq!(dans("2026-12-25", 0), "2026-12-25");
    }

    #[test]
    fn dates() {
        assert_eq!(jour_de(0), "1970-01-01");
        assert_eq!(
            jours("2026-12-11").map(|j| jour_de(j * 86_400_000)),
            Some("2026-12-11".into())
        );
        assert_eq!(date_courte("2026-12-04", 2026), "4 déc.");
        assert_eq!(date_courte("2025-03-12", 2026), "12 mars 2025");
    }
}
