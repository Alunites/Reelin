//! Porte les demandes de Reelin (`reelin_core::ia`) jusqu'à Claude, avec la clé de
//! l'organisation, et rend la réponse et ce qu'elle a consommé. Seul fichier à refaire pour un
//! autre fournisseur.

use crate::app::{ReelinApp, maintenant};
use anthropic::types::beta::messages::{
    BetaContentBlock, BetaEffortLevel, BetaFallbacksParam, BetaJsonOutputFormat, BetaMessageParam,
    BetaOutputConfig, BetaStopReason, BetaUserLocation, BetaWebSearchTool20260318,
    BetaWebSearchTool20260318ResponseInclusion, MessageCreateParams,
};
use anthropic::{ApiErrorKind, CallError, Client};
use gpui_kit::Context;
use reelin_core::Refus;
use reelin_core::ia::{Branchement, Conso, Demande, Requete, cout, dollars};

/// La réponse, et ce qui a été consommé même quand elle est inutilisable.
#[derive(Debug, PartialEq)]
pub struct Reponse {
    pub texte: Result<String, String>,
    pub conso: Conso,
}

/// Une longue recherche se met en pause et reprend ; au-delà, elle n'aboutira pas.
const REPRISES: usize = 5;

/// Demande à Claude. Bloquant : à appeler hors de l'interface.
pub fn demander(cle: &str, modele: &str, r: &Requete) -> Reponse {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    match (rt, Client::builder().api_key(cle).build()) {
        (Ok(rt), Ok(client)) => rt.block_on(envoyer(&client, modele, r)),
        _ => Reponse {
            texte: Err("Connexion impossible à préparer sur ce poste.".into()),
            conso: Conso::default(),
        },
    }
}

async fn envoyer(client: &Client, modele: &str, r: &Requete) -> Reponse {
    let mut conso = Conso::default();
    let effort = if r.approfondi {
        BetaEffortLevel::High
    } else if r.recherches > 0 {
        BetaEffortLevel::Medium
    } else {
        BetaEffortLevel::Low
    };
    let mut p = MessageCreateParams::new(
        modele.to_owned(),
        [BetaMessageParam::user(r.texte.clone())],
        32_000,
    )
    .system(r.consigne.clone())
    .output_config(
        BetaOutputConfig::new()
            .effort(effort)
            .format(BetaJsonOutputFormat::new(r.format.clone())),
    );
    // Un refus à tort est repris par un autre modèle de Claude (Haiku ne le propose pas).
    if !modele.contains("haiku") {
        p = p
            .add_beta("server-side-fallback-2026-07-01")
            .fallbacks(BetaFallbacksParam::Default);
    }
    if r.recherches > 0 {
        p = p.add_tool(
            BetaWebSearchTool20260318::new()
                .max_uses(i64::from(r.recherches))
                .response_inclusion(BetaWebSearchTool20260318ResponseInclusion::Excluded)
                .user_location(BetaUserLocation::new().country("FR")),
        );
    }
    let mut texte = Err("La recherche n'a pas abouti. Réessaie plus tard.".to_owned());
    for _ in 0..REPRISES {
        let flux = match client
            .beta()
            .messages()
            .create_stream(&p)
            .accumulate()
            .await
        {
            Ok(f) => f,
            Err(e) => {
                texte = Err(expliquer(&e));
                break;
            }
        };
        let Ok(m) = flux.final_message().await else {
            // Coupée en route : le compte exact est perdu, l'estimation le remplace.
            conso.entree += r.estimation.entree;
            conso.sortie += r.estimation.sortie;
            texte = Err("La réponse de Claude s'est interrompue. Réessaie.".into());
            break;
        };
        let n = |x: i64| u64::try_from(x).unwrap_or(0);
        let u = &m.usage;
        conso.entree += n(u.input_tokens);
        conso.sortie += n(u.output_tokens);
        conso.cache_lu += n(u.cache_read_input_tokens.unwrap_or(0));
        conso.cache_ecrit += n(u.cache_creation_input_tokens.unwrap_or(0));
        conso.recherches += u
            .server_tool_use
            .as_ref()
            .map_or(0, |s| n(s.web_search_requests));
        match m.stop_reason {
            Some(BetaStopReason::EndTurn) => {
                // Le JSON est dans le dernier bloc de texte : avant, il peut y avoir des notes.
                let dernier = m.content.iter().rev().find_map(|b| match b {
                    BetaContentBlock::Text(t) => Some(t.text.clone()),
                    _ => None,
                });
                texte = dernier.ok_or_else(|| "Réponse vide.".to_owned());
                break;
            }
            Some(BetaStopReason::PauseTurn) => p = p.add_message(m),
            Some(BetaStopReason::Refusal) => {
                texte = Err("Claude a refusé cette demande. Reformule-la.".into());
                break;
            }
            Some(BetaStopReason::MaxTokens) => {
                texte = Err("Réponse trop longue, coupée. Demande moins à la fois.".into());
                break;
            }
            _ => {
                texte = Err("Réponse hors du format attendu. Réessaie.".into());
                break;
            }
        }
    }
    Reponse { texte, conso }
}

/// Ce qui n'a pas marché, et quoi faire. Jamais le message brut : il peut citer la demande.
fn expliquer(e: &CallError) -> String {
    match e {
        CallError::Api(e) => match e.kind() {
            ApiErrorKind::Authentication => "Clé refusée par Claude. Elle est à remplacer.",
            ApiErrorKind::PaymentRequired => "Plus de crédits API chez Claude.",
            ApiErrorKind::PermissionDenied => "Cette clé n'a pas le droit d'utiliser ce modèle.",
            ApiErrorKind::NotFound => "Modèle inconnu de Claude.",
            ApiErrorKind::RateLimit => "Trop de demandes à la fois. Réessaie dans une minute.",
            ApiErrorKind::Overloaded | ApiErrorKind::ServiceUnavailable => {
                "Claude est surchargé. Réessaie dans quelques minutes."
            }
            ApiErrorKind::BadRequest => {
                "Demande refusée par Claude : crédits épuisés, limite de dépense atteinte, ou \
                 recherche web coupée dans la Console."
            }
            _ => "Claude a répondu par une erreur. Réessaie plus tard.",
        },
        CallError::Timeout(_) => "Claude n'a pas répondu à temps. Réessaie.",
        CallError::Connection(_) => "Pas de connexion à Claude. Vérifie Internet.",
        _ => "Réponse de Claude illisible. Réessaie.",
    }
    .to_owned()
}

/// Où va la réponse d'une demande en cours.
#[derive(Clone, Debug, PartialEq)]
pub enum Suite {
    /// Des sociétés, dans cette recherche.
    Societes(String),
    /// Les contacts d'une société de cette recherche.
    Contacts(String, String),
    /// Le message de cette piste, à la place de celui-ci.
    Message(String, String),
    /// Les priorités de ces pistes.
    Tri(Vec<[String; 4]>),
    /// L'essai d'une connexion.
    Essai(String),
}

/// Une demande qui n'a pas abouti, à reprendre avec l'IA de secours si la personne le veut.
pub struct Secours {
    pub raison: String,
    pub ia: Branchement,
    requete: Requete,
    suite: Suite,
    rang: usize,
}

impl Secours {
    pub fn prix(&self) -> String {
        dollars(cout(&self.ia.modele, self.requete.estimation))
    }
}

#[derive(Default)]
pub struct Etat {
    /// Les demandes parties, et leur coût estimé (compté dans les plafonds en attendant).
    en_cours: Vec<(Suite, u64)>,
    pub secours: Option<Secours>,
    /// Le dernier essai de connexion : l'IA, et ce qu'il a donné.
    pub essai: Option<(String, Result<String, String>)>,
}

impl Etat {
    pub fn attend(&self, s: &Suite) -> bool {
        self.en_cours.iter().any(|(x, _)| x == s)
    }
    pub fn occupee(&self) -> bool {
        !self.en_cours.is_empty()
    }
}

impl ReelinApp {
    /// Le prix annoncé d'une demande ; `None` si aucune IA n'est reliée pour elle.
    pub fn prix(&self, d: &Demande) -> Option<String> {
        let ia = *self.base.ias_pour(d.tache()).first()?;
        Some(dollars(cout(&ia.modele, d.preparer(&self.base).estimation)))
    }

    pub fn demander(&mut self, d: &Demande, suite: Suite, cx: &mut Context<Self>) {
        let r = d.preparer(&self.base);
        self.lancer(r, suite, 0, cx);
    }

    /// Relie l'IA simulée du bac à sable.
    pub fn relier_simulation(&mut self, cx: &mut Context<Self>) {
        let b = Branchement {
            nom: "IA simulée".into(),
            modele: reelin_core::simulation::MODELE.into(),
            plafond: 1,
            ..Default::default()
        };
        let admin = self.facturation_admin(cx);
        let r = self
            .base
            .relier_ia(admin, b, reelin_core::simulation::MODELE, maintenant())
            .and_then(|_| {
                let moi = self.moi();
                self.base.regler_droits(
                    admin,
                    |d| {
                        if !d.recherches.contains(&moi) {
                            d.recherches.push(moi);
                        }
                    },
                    maintenant(),
                )
            });
        if r.is_ok() {
            self.toast = Some("IA simulée : les réponses sont fictives et gratuites".into());
        }
        self.apres(r, cx);
    }

    /// Reprend avec l'IA de secours, sur le clic de la personne.
    pub fn secourir(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.ia.secours.take() {
            self.lancer(s.requete, s.suite, s.rang, cx);
        }
    }

    fn lancer(&mut self, r: Requete, suite: Suite, rang: usize, cx: &mut Context<Self>) {
        if self.ia.attend(&suite) {
            return;
        }
        let Some(ia) = self.base.ias_pour(r.tache).get(rang).map(|b| (*b).clone()) else {
            self.toast =
                Some("Aucune IA n'est reliée pour cette tâche (Réglages › IA et droits).".into());
            return;
        };
        let estime = cout(&ia.modele, r.estimation);
        let deja: u64 = self.ia.en_cours.iter().map(|(_, c)| c).sum();
        match self
            .base
            .peut_depenser(&ia, estime + deja, &self.aujourdhui)
        {
            Ok(()) => self.envoyer(ia, r, suite, rang, cx),
            Err(e) => self.echec(e.to_string(), r, suite, rang),
        }
    }

    /// Essaie une connexion (administrateur, hors plafond : quelques cents, notés).
    pub fn essayer_ia(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(ia) = self.base.droits.ias.iter().find(|b| b.id == id).cloned() else {
            return;
        };
        self.ia.essai = None;
        let suite = Suite::Essai(ia.id.clone());
        if !self.ia.attend(&suite) {
            self.envoyer(ia, reelin_core::ia::essai(), suite, 0, cx);
        }
    }

    fn envoyer(
        &mut self,
        ia: Branchement,
        r: Requete,
        suite: Suite,
        rang: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(cle) = self.base.cles.get(&ia.id).map(|c| c.secret.clone()) else {
            return;
        };
        self.ia
            .en_cours
            .push((suite.clone(), cout(&ia.modele, r.estimation)));
        if ia.modele == reelin_core::simulation::MODELE {
            let texte = Ok(reelin_core::simulation::repondre(&r));
            let conso = Conso::default();
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(900))
                    .await;
                let rep = Reponse { texte, conso };
                let _ = this.update(cx, |this, cx| this.recevoir(&ia, rep, r, suite, rang, cx));
            })
            .detach();
            return;
        }
        // Un fil à part : une recherche approfondie dure plusieurs minutes.
        let (tx, rx) = tokio::sync::oneshot::channel();
        let modele = ia.modele.clone();
        std::thread::spawn(move || {
            let rep = demander(&cle, &modele, &r);
            let _ = tx.send((rep, r));
        });
        cx.spawn(async move |this, cx| {
            if let Ok((rep, r)) = rx.await {
                let _ = this.update(cx, |this, cx| this.recevoir(&ia, rep, r, suite, rang, cx));
            }
        })
        .detach();
    }

    /// Range une réponse, et note ce qu'elle a coûté même si elle est inutilisable.
    pub fn recevoir(
        &mut self,
        ia: &Branchement,
        rep: Reponse,
        r: Requete,
        suite: Suite,
        rang: usize,
        cx: &mut Context<Self>,
    ) {
        self.ia.en_cours.retain(|(s, _)| *s != suite);
        let quand = maintenant();
        let prix = if rep.conso == Conso::default() {
            String::new()
        } else {
            format!(
                " · {}",
                dollars(self.base.noter_depense(ia, rep.conso, quand))
            )
        };
        match rep.texte {
            Err(e) => self.echec(e, r, suite, rang),
            Ok(texte) => {
                self.toast = Some(match self.ranger(ia, &texte, &suite, cx) {
                    Ok(m) => format!("{m}{prix}"),
                    Err(e) => e.to_string(),
                });
            }
        }
        self.ecrire(cx);
        cx.notify();
    }

    fn echec(&mut self, raison: String, requete: Requete, suite: Suite, rang: usize) {
        if let Suite::Essai(id) = suite {
            self.ia.essai = Some((id, Err(raison)));
            return;
        }
        let ia = self
            .base
            .ias_pour(requete.tache)
            .get(rang + 1)
            .map(|b| (*b).clone());
        match ia {
            Some(ia) => {
                self.ia.secours = Some(Secours {
                    raison,
                    ia,
                    requete,
                    suite,
                    rang: rang + 1,
                });
            }
            None => self.toast = Some(raison),
        }
    }

    fn ranger(
        &mut self,
        ia: &Branchement,
        texte: &str,
        suite: &Suite,
        cx: &mut Context<Self>,
    ) -> Result<String, Refus> {
        let quand = maintenant();
        let s = |n: usize| if n > 1 { "s" } else { "" };
        Ok(match suite {
            Suite::Societes(id) => {
                let v = reelin_core::ia::lire_societes(texte)?;
                match self.base.proposer_societes(id, &ia.nom, v, quand)? {
                    0 => "Aucune nouvelle société".into(),
                    n => format!("{n} société{} trouvée{}", s(n), s(n)),
                }
            }
            Suite::Contacts(id, societe) => {
                let v = reelin_core::ia::lire_contacts(texte)?;
                match self.base.proposer_contacts(id, societe, v, quand)? {
                    0 => format!("{societe} : aucun contact sûr trouvé"),
                    n => format!("{societe} : {n} contact{} trouvé{}", s(n), s(n)),
                }
            }
            Suite::Message(piste, avant) => {
                let m = reelin_core::ia::lire_message(texte)?;
                self.garder_message(cx);
                let mut l = self
                    .base
                    .pistes
                    .get(piste)
                    .ok_or(Refus::Introuvable)?
                    .clone();
                if l.message != *avant {
                    return Err(Refus::Champ(
                        "Vous avez écrit entre-temps : votre message est gardé.".into(),
                    ));
                }
                l.message = m;
                self.base.modifier_piste(l, quand)?;
                "Message proposé, à relire".into()
            }
            Suite::Tri(pistes) => {
                let tri = reelin_core::ia::lire_tri(texte, pistes)?;
                let n = self.base.appliquer_tri(&tri, quand)?;
                format!("{n} piste{} classée{} A, B ou C", s(n), s(n))
            }
            Suite::Essai(id) => {
                self.ia.essai = Some((
                    id.clone(),
                    Ok("Claude répond, la recherche web marche.".into()),
                ));
                "Connexion vérifiée".into()
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anthropic::transport::mock::MockHttpClient;
    use reelin_core::ia::Criteres;
    use serde_json::{Value, json};

    fn requete() -> Requete {
        Demande::Societes {
            criteres: Criteres::default(),
            nombre: 3,
            eviter: vec![],
        }
        .preparer(&reelin_core::Base::default())
    }

    fn evenements(texte: &str, fin: &str) -> Vec<(&'static str, Value)> {
        let e = |nom, v: Value| (nom, v);
        vec![
            e(
                "message_start",
                json!({"type": "message_start", "message": {"id": "m", "type": "message",
                    "role": "assistant", "model": "claude-opus-5-6", "content": [],
                    "stop_reason": null, "stop_sequence": null,
                    "usage": {"input_tokens": 1000, "output_tokens": 1}}}),
            ),
            e(
                "content_block_start",
                json!({"type": "content_block_start", "index": 0,
                    "content_block": {"type": "text", "text": ""}}),
            ),
            e(
                "content_block_delta",
                json!({"type": "content_block_delta", "index": 0,
                    "delta": {"type": "text_delta", "text": texte}}),
            ),
            e(
                "content_block_stop",
                json!({"type": "content_block_stop", "index": 0}),
            ),
            e(
                "message_delta",
                json!({"type": "message_delta",
                    "delta": {"stop_reason": fin, "stop_sequence": null},
                    "usage": {"output_tokens": 200, "server_tool_use":
                        {"web_search_requests": 2, "web_fetch_requests": 0}}}),
            ),
            e("message_stop", json!({"type": "message_stop"})),
        ]
    }

    fn essai(api: &MockHttpClient) -> Reponse {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(envoyer(&api.client(), "claude-opus-5-6", &requete()))
    }

    /// Une recherche mise en pause reprend, et les deux passages sont comptés.
    #[test]
    fn pause_puis_reponse() {
        let api = MockHttpClient::new();
        api.push_events(evenements("Je cherche", "pause_turn"));
        api.push_events(evenements(r#"{"societes":[]}"#, "end_turn"));
        let r = essai(&api);
        assert_eq!(r.texte.unwrap(), r#"{"societes":[]}"#);
        assert_eq!((r.conso.entree, r.conso.recherches), (2000, 4));
        let q = api.last_request().json();
        assert_eq!(q["tools"][0]["type"], "web_search_20260318");
        assert_eq!(q["tools"][0]["max_uses"], 5);
        assert_eq!(q["fallbacks"], "default");
        assert_eq!(q["output_config"]["format"]["type"], "json_schema");
        assert_eq!(q["messages"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn echecs_expliques() {
        let api = MockHttpClient::new();
        let e = json!({"type": "error",
            "error": {"type": "authentication_error", "message": "invalid x-api-key secret"}});
        api.push_json(401, e);
        let r = essai(&api).texte.unwrap_err();
        assert!(r.contains("Clé refusée") && !r.contains("secret"));
        api.push_events(evenements("", "refusal"));
        let r = essai(&api);
        assert!(r.texte.unwrap_err().contains("refusé"));
        assert_eq!(r.conso.entree, 1000, "un refus est compté");
    }
}
