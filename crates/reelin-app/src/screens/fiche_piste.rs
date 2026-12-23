//! La fiche d'une piste, ouverte au centre : à gauche la personne, l'étape, la prochaine action
//! et le message à relire ; à droite le suivi (ce qui a été fait, du plus récent au plus ancien)
//! et la note d'échange. Tout se modifie en place et s'enregistre en quittant le champ.

use crate::app::{ReelinApp, maintenant};
use crate::kit::{self, clic};
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::prelude::*;
use gpui_kit::{ClipboardItem, Context, Div, SharedString, Window, div, px};
use reelin_core::Statut;
use reelin_core::rules::date_courte;
use reelin_socle::theme::*;
use reelin_socle::ui::{self, BtnKind, Tone, W_MEDIUM, W_STRONG};

fn champ(t: &Tokens, label: &str, el: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(
            div()
                .flex_none()
                .w(px(120.))
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(label.to_owned()),
        )
        .child(div().flex_1().min_w_0().child(el))
}

fn bloc(t: &Tokens) -> Div {
    div()
        .p(px(16.))
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(t.line)
        .bg(t.surface)
        .flex()
        .flex_col()
        .gap(px(10.))
}

pub fn centre(
    app: &mut ReelinApp,
    t: &Tokens,
    piste: &str,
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
    let opposee = p.opposee.is_some();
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
    let retard = l
        .echeance
        .as_ref()
        .filter(|e| e.as_str() <= app.aujourdhui.as_str())
        .is_some();

    let pid = piste.to_owned();
    let entete = div()
        .flex()
        .items_center()
        .gap(px(12.))
        .child(clic(
            crate::app::bouton("fiche-retour", t, BtnKind::Ghost, "‹ Retour"),
            cx,
            |this, _, cx| {
                this.garder_message(cx);
                this.piste = None;
                this.fiche = None;
            },
        ))
        .child(ui::avatar(t, &p.initiales(), 36.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(TEXT_XL)
                        .font_weight(W_STRONG)
                        .truncate()
                        .child(p.nom_complet()),
                )
                .child(kit::faint(
                    t,
                    [p.poste.as_str(), societe.as_str()]
                        .into_iter()
                        .filter(|x| !x.is_empty())
                        .collect::<Vec<_>>()
                        .join(" · "),
                )),
        )
        .child(kit::brand_chip(t, &m.nom, &m.couleur))
        .when(opposee, |d| {
            d.child(ui::chip(t, Tone::Danger, "Ne plus contacter", true))
        })
        .when(l.a_verifier, |d| {
            let pid = piste.to_owned();
            d.child(
                clic(
                    crate::app::bouton("verifiee", t, BtnKind::Primary, "Fiche vérifiée"),
                    cx,
                    move |this, _, cx| {
                        let Some(mut l) = this.base.pistes.get(&pid).cloned() else {
                            return;
                        };
                        l.a_verifier = false;
                        let r = this.base.modifier_piste(l, maintenant());
                        this.apres(r, cx);
                    },
                )
                .tooltip(ui::tip(
                    "Remplie par une IA ou un import : confirmez la personne, la société et le message",
                )),
            )
        })
        .child(clic(
            crate::app::bouton(
                "ouvrir-dossier",
                t,
                BtnKind::Default,
                if l.dossier.is_some() {
                    "Voir le dossier"
                } else {
                    "Ouvrir un dossier"
                },
            ),
            cx,
            move |this, window, cx| {
                this.garder_message(cx);
                if let Some(d) = this.base.pistes.get(&pid).and_then(|l| l.dossier.clone()) {
                    this.onglet = crate::app::Onglet::Dossiers;
                    if let (Some(c), Ok(page)) = (this.cleis.clone(), d.parse::<uuid::Uuid>()) {
                        crate::facturation::aller(
                            &c,
                            reelin_socle::screens::billing::View::Project(cleis_core::PageId(page)),
                            cx,
                        );
                    }
                } else {
                    this.dialogue_nouveau_dossier(Some(pid.clone()), window, cx);
                }
            },
        ));

    let mut statuts = div().flex().flex_wrap().gap(px(4.));
    for s in Statut::TOUS {
        let active = l.statut == s;
        let pid = piste.to_owned();
        let chip = div()
            .id(SharedString::from(format!("st-{s:?}")))
            .h(px(26.))
            .px(px(10.))
            .flex()
            .items_center()
            .rounded(RADIUS_SM)
            .text_size(TEXT_SM)
            .font_weight(W_MEDIUM)
            .border_1()
            .border_color(if active { t.focus } else { t.line_strong })
            .text_color(if active { t.accent_text } else { t.text_muted })
            .when(active, |d| d.bg(t.accent_soft))
            .when(!active, |d| d.hover(|h| h.bg(t.surface_hover)))
            .child(s.libelle());
        statuts = statuts.child(clic(chip, cx, move |this, _, cx| {
            this.garder_message(cx);
            let r = this.base.changer_statut(&pid, s, maintenant());
            this.apres(r, cx);
        }));
    }

    let mut a_faire = bloc(t).child(
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(kit::label(t, "À faire"))
            .when(retard, |d| {
                d.child(ui::chip(t, Tone::Warn, "en retard", false))
            }),
    );
    if let Some(f) = &app.fiche {
        let mut reports = div().flex().gap(px(4.));
        for (j, lib) in [
            (0i64, "Aujourd'hui"),
            (2, "+2 j"),
            (7, "+1 sem."),
            (30, "+1 mois"),
        ] {
            reports = reports.child(clic(
                ui::button(
                    SharedString::from(format!("rep-{j}")),
                    t,
                    BtnKind::Ghost,
                    true,
                )
                .child(lib),
                cx,
                move |this, window, cx| this.reporter(j, window, cx),
            ));
        }
        a_faire = a_faire
            .child(champ(t, "Action", Input::new(&f.action)))
            .child(champ(
                t,
                "Échéance",
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().w(px(120.)).child(Input::new(&f.echeance)))
                    .child(reports),
            ))
            .child(champ(
                t,
                "Responsable",
                kit::faint(t, l.responsable.clone()),
            ))
            .child(
                div()
                    .id("envoi")
                    .tooltip(ui::tip("Compte utilisé pour l'envoi (LinkedIn ou autre)"))
                    .child(champ(t, "Compte d'envoi", kit::faint(t, l.envoi.clone()))),
            );
    }

    let mut msg = bloc(t).child(kit::label(
        t,
        if l.statut == Statut::AInviter {
            "Note d'invitation"
        } else {
            "Message"
        },
    ));
    if let Some(st) = message {
        let url = p.linkedin.clone();
        let pid = piste.to_owned();
        msg = msg
            .child(Textarea::new(&st))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .id("regles")
                            .flex_1()
                            .text_size(TEXT_XS)
                            .text_color(t.text_muted)
                            .tooltip(ui::tip("Relu par un humain avant envoi ; rien ne part tout seul sur LinkedIn"))
                            .child("À relire avant envoi"),
                    )
                    .child(
                        div()
                            .text_size(TEXT_XS)
                            .text_color(if longueur > limite { t.danger_text } else { t.success_text })
                            .child(format!("{longueur} / {limite}")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.))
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
                    .child(
                        clic(
                            crate::app::bouton("envoye", t, BtnKind::Default, "Marquer envoyé"),
                            cx,
                            move |this, window, cx| {
                                this.garder_message(cx);
                                let Some(l) = this.base.pistes.get(&pid).cloned() else { return };
                                let suivant = match l.statut {
                                    Statut::AInviter => Statut::Invitee,
                                    Statut::Connectee => Statut::EnDiscussion,
                                    s => s,
                                };
                                let quand = maintenant();
                                let mut r = this.base.noter_echange(
                                    &pid,
                                    &format!("{} envoyé par {}", l.action, l.envoi),
                                    quand,
                                );
                                if r.is_ok() && suivant != l.statut {
                                    r = this.base.changer_statut(&pid, suivant, quand);
                                }
                                if r.is_ok()
                                    && let Some(f) = &this.fiche
                                {
                                    f.action.update(cx, |s, cx| s.set_value("Relancer", window, cx));
                                }
                                this.apres(r, cx);
                                this.reporter(7, window, cx);
                                this.toast = Some("Noté, relance dans 7 jours".into());
                            },
                        )
                        .tooltip(ui::tip("Note l'envoi dans le suivi et prévoit la relance dans 7 jours")),
                    ),
            );
    }

    let mut coord = bloc(t).child(kit::label(t, "Coordonnées"));
    if let Some(f) = &app.fiche {
        coord = coord
            .child(champ(t, "Poste", Input::new(&f.poste)))
            .child(champ(t, "Société", kit::faint(t, societe.clone())))
            .child(champ(t, "E-mail", Input::new(&f.email)))
            .child(champ(t, "Téléphone", Input::new(&f.telephone)))
            .child(champ(t, "LinkedIn", Input::new(&f.linkedin)));
    }
    let personne = l.personne.clone();
    if !opposee {
        coord = coord.child(
            div().flex().child(
                clic(
                    crate::app::bouton("npc", t, BtnKind::DangerGhost, "Ne plus contacter"),
                    cx,
                    move |this, _, cx| {
                        let r = this.base.ne_plus_contacter(&personne, maintenant());
                        this.apres(r, cx);
                    },
                )
                .tooltip(ui::tip("Définitif : la personne ne recevra plus de piste")),
            ),
        );
    }

    let pid2 = piste.to_owned();
    let mut fait = div().flex().flex_col();
    let histo = app.base.historique(|e| {
        e.piste.as_deref() == Some(pid2.as_str())
            || e.personne.as_deref() == Some(l.personne.as_str())
    });
    let n = histo.len().min(40);
    for (i, e) in histo.into_iter().take(40).enumerate() {
        fait =
            fait.child(
                div()
                    .flex()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .child(div().size(px(8.)).mt(px(5.)).rounded_full().bg(if i == 0 {
                                t.focus
                            } else {
                                t.line_strong
                            }))
                            .when(i + 1 < n, |d| d.child(div().w(px(1.)).flex_1().bg(t.line))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .pb(px(12.))
                            .flex()
                            .flex_col()
                            .child(div().text_size(TEXT_SM).child(e.texte.clone()))
                            .child(div().text_size(TEXT_XS).text_color(t.text_muted).child(
                                format!("{} · {}", date_courte(&e.date, app.annee), e.auteur),
                            )),
                    ),
            );
    }
    let suivi = bloc(t)
        .child(kit::label(t, "Suivi"))
        .child(
            div()
                .id("note-aide")
                .tooltip(ui::tip(
                    "Entrée pour noter un échange (appel, e-mail, rendez-vous)",
                ))
                .child(Input::new(&app.note)),
        )
        .child(fait);

    div()
        .id("fiche-centre")
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(16.))
        .px(px(24.))
        .py(px(16.))
        .child(entete)
        .child(statuts)
        .child(
            div()
                .flex()
                .gap(px(16.))
                .items_start()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(16.))
                        .child(a_faire)
                        .child(msg)
                        .child(coord),
                )
                .child(div().w(px(380.)).flex_none().flex().flex_col().child(suivi)),
        )
}
