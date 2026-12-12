//! Le panneau d'une piste : la personne, le message à relire, les actions, l'historique.

use crate::app::{ReelinApp, maintenant};
use crate::kit::{self, clic};
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::prelude::*;
use gpui_kit::{ClipboardItem, Context, Div, SharedString, Window, div, px};
use reelin_core::Statut;
use reelin_core::rules::date_courte;
use reelin_socle::theme::*;
use reelin_socle::ui::{self, BtnKind, Tone, W_MEDIUM};

pub fn panel(
    app: &mut ReelinApp,
    t: &Tokens,
    piste: &str,
    journee: bool,
    _window: &mut Window,
    cx: &mut Context<ReelinApp>,
) -> gpui_kit::Stateful<Div> {
    let l = app.base.pistes[piste].clone();
    let p = app
        .base
        .personnes
        .get(&l.personne)
        .cloned()
        .unwrap_or_default();
    let m = app.base.marques.get(&l.marque).cloned().unwrap_or_default();
    let societe = app.base.nom_societe(p.societe.as_deref());
    let limite = if l.statut == Statut::AInviter {
        300
    } else {
        500
    };
    let message = app
        .message
        .as_ref()
        .filter(|(id, _)| id == piste)
        .map(|(_, st)| st.clone());
    let longueur = message
        .as_ref()
        .map(|st| st.read(cx).value().chars().count())
        .unwrap_or(0);
    let autres: Vec<String> = app
        .base
        .pistes
        .values()
        .filter(|o| o.id != l.id && o.statut.ouverte())
        .filter(|o| {
            app.base
                .personnes
                .get(&o.personne)
                .is_some_and(|op| op.societe.is_some() && op.societe == p.societe)
        })
        .map(|o| {
            format!(
                "{} : {}",
                app.base.nom_marque(&o.marque),
                app.base.nom_personne(&o.personne)
            )
        })
        .take(2)
        .collect();
    let opposee = p.opposee.is_some();

    let mut col = kit::panel(t, 340.)
        .id("fiche-piste")
        .overflow_y_scroll()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(ui::avatar(t, &p.initiales(), 32.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .font_weight(W_MEDIUM)
                                .truncate()
                                .child(p.nom_complet()),
                        )
                        .child(kit::faint(t, format!("{} · {}", p.poste, societe))),
                )
                .child(clic(
                    ui::icon_button("fermer-piste", t, "x", true),
                    cx,
                    |this, _, cx| {
                        this.garder_message(cx);
                        this.piste = None;
                    },
                )),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(6.))
                .child(kit::brand_chip(t, &m.nom, &m.couleur))
                .child(ui::chip(t, Tone::Neutral, l.statut.libelle(), false))
                .when(opposee, |d| {
                    d.child(ui::chip(t, Tone::Danger, "Ne plus contacter", true))
                }),
        );
    let mut infos = vec![
        ("Responsable", l.responsable.clone(), None),
        ("Envoi", l.envoi.clone(), None),
        (
            "Prochaine action",
            match &l.echeance {
                Some(e) => format!("{}, {}", l.action, date_courte(e, app.annee)),
                None => l.action.clone(),
            },
            l.echeance
                .as_ref()
                .filter(|e| e.as_str() <= app.aujourdhui.as_str())
                .map(|_| t.warning_text),
        ),
    ];
    if !p.email.is_empty() {
        infos.push(("E-mail", p.email.clone(), None));
    }
    if !autres.is_empty() {
        infos.push(("Même société", autres.join(", "), None));
    }
    col = col.child(kit::facts(t, infos));

    // Statut : une puce par étape.
    let mut statuts = div().flex().flex_wrap().gap(px(4.));
    for s in Statut::TOUS {
        let active = l.statut == s;
        let pid = piste.to_owned();
        let chip = div()
            .id(SharedString::from(format!("st-{s:?}")))
            .h(px(24.))
            .px(px(8.))
            .flex()
            .items_center()
            .rounded(RADIUS_SM)
            .text_size(TEXT_XS)
            .font_weight(W_MEDIUM)
            .border_1()
            .border_color(if active { t.focus } else { t.line_strong })
            .text_color(if active { t.accent_text } else { t.text_muted })
            .when(active, |d| d.bg(t.accent_soft))
            .when(!active, |d| d.hover(|h| h.bg(t.surface_hover)))
            .child(s.libelle());
        statuts = statuts.child(clic(chip, cx, move |this, _, cx| {
            let r = this.base.changer_statut(&pid, s, maintenant());
            this.apres(r, cx);
        }));
    }
    col = col.child(kit::label(t, "Étape")).child(statuts);

    if let Some(st) = message {
        let url = p.linkedin.clone();
        let pid = piste.to_owned();
        col = col
            .child(kit::label(t, if l.statut == Statut::AInviter { "Note d'invitation" } else { "Message" }))
            .child(Textarea::new(&st))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_size(TEXT_XS)
                    .text_color(t.text_muted)
                    .child(
                        div()
                            .id("regles")
                            .tooltip(ui::tip("Relu par un humain avant envoi ; rien ne part tout seul sur LinkedIn"))
                            .child("À relire avant envoi"),
                    )
                    .child(
                        div()
                            .text_color(if longueur > limite { t.danger_text } else { t.success_text })
                            .child(format!("{longueur} / {limite}")),
                    ),
            )
            .child(clic(
                crate::app::bouton("copier", t, BtnKind::Primary, "Copier et ouvrir le profil"),
                cx,
                move |this, _, cx| {
                    this.garder_message(cx);
                    if let Some((_, st)) = &this.message {
                        let texte = st.read(cx).value().to_string();
                        cx.write_to_clipboard(ClipboardItem::new_string(texte));
                    }
                    if url.starts_with("https://") && !url.ends_with("-demo") {
                        cx.open_url(&url);
                        this.toast = Some("Message copié, profil ouvert".into());
                    } else {
                        this.toast = Some("Message copié (profil fictif, non ouvert)".into());
                    }
                },
            ))
            .child(clic(
                crate::app::bouton("envoye", t, BtnKind::Default, "Marquer envoyé"),
                cx,
                move |this, _, cx| {
                    this.garder_message(cx);
                    let Some(l) = this.base.pistes.get(&pid).cloned() else { return };
                    let suivant = match l.statut {
                        Statut::AInviter => Statut::Invitee,
                        Statut::Connectee => Statut::EnDiscussion,
                        s => s,
                    };
                    let quand = maintenant();
                    let mut r = this.base.noter_echange(&pid, &format!("{} envoyé par {}", l.action, l.envoi), quand);
                    if r.is_ok() && suivant != l.statut {
                        r = this.base.changer_statut(&pid, suivant, quand);
                    }
                    if r.is_ok()
                        && let Some(mut l) = this.base.pistes.get(&pid).cloned()
                    {
                        // Relance dans 7 jours.
                        let j = reelin_core::rules::jours(&this.aujourdhui).unwrap_or(0) + 7;
                        l.echeance = Some(reelin_core::rules::jour_de(j * 86_400_000));
                        l.action = "Relancer".into();
                        r = this.base.modifier_piste(l, quand);
                    }
                    this.apres(r, cx);
                    this.toast = Some("Noté, relance dans 7 jours".into());
                },
            ));
    }

    let pid = piste.to_owned();
    let pid2 = piste.to_owned();
    let personne = l.personne.clone();
    col = col
        .child(
            div()
                .flex()
                .gap(px(8.))
                .child(clic(
                    crate::app::bouton("ouvrir-dossier", t, BtnKind::Default, "Ouvrir un dossier"),
                    cx,
                    move |this, window, cx| {
                        if let Some(d) = this.base.pistes.get(&pid).and_then(|l| l.dossier.clone())
                        {
                            this.onglet = crate::app::Onglet::Dossiers;
                            if let (Some(c), Ok(page)) =
                                (this.cleis.clone(), d.parse::<uuid::Uuid>())
                            {
                                crate::facturation::aller(
                                    &c,
                                    reelin_socle::screens::billing::View::Project(
                                        cleis_core::PageId(page),
                                    ),
                                    cx,
                                );
                            }
                        } else {
                            this.dialogue_nouveau_dossier(Some(pid.clone()), window, cx);
                        }
                    },
                ))
                .when(!opposee, |d| {
                    d.child(
                        clic(
                            crate::app::bouton("npc", t, BtnKind::DangerGhost, "Ne plus contacter"),
                            cx,
                            move |this, _, cx| {
                                let r = this.base.ne_plus_contacter(&personne, maintenant());
                                this.apres(r, cx);
                            },
                        )
                        .tooltip(ui::tip("Définitif : la personne ne recevra plus de piste")),
                    )
                }),
        )
        .child(kit::label(t, "Historique"))
        .child(Input::new(&app.note))
        .child({
            let mut h = div().flex().flex_col().gap(px(8.));
            for e in app
                .base
                .historique(|e| {
                    e.piste.as_deref() == Some(pid2.as_str())
                        || e.personne.as_deref() == Some(l.personne.as_str())
                })
                .into_iter()
                .take(12)
            {
                h = h.child(
                    div()
                        .flex()
                        .gap(px(6.))
                        .text_size(TEXT_SM)
                        .child(
                            div()
                                .flex_none()
                                .text_color(t.text)
                                .child(date_courte(&e.date, app.annee)),
                        )
                        .child(
                            div()
                                .text_color(t.text_muted)
                                .child(format!("{} · {}", e.texte, e.auteur)),
                        ),
                );
            }
            h
        });
    let _ = journee;
    col
}
