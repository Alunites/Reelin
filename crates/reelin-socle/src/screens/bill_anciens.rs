//! Reelin : les anciens dossiers (`crate::anciens`), en lecture seule : la liste, un dossier et
//! ses pièces, et la reprise de l'export (contrôle d'abord, écriture ensuite).

use super::billing::*;
use crate::anciens::{self as an, Reprise};
use crate::app::{Session, SocleApp};
use crate::billing as b;
use crate::theme::*;
use crate::ui::*;
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, PathPromptOptions, SharedString, div, px};
use reelin_core::anciens::{Ancien, Piece, Role, Sorte};
use reelin_core::pilotage::Exercice;

const PAR_PAGE: usize = 100;

#[derive(Default)]
pub struct AnciensUi {
    /// Le dossier ouvert.
    pub ouvert: Option<u32>,
    /// L'année de début de l'exercice montré ; aucune : tous.
    pub exercice: Option<i64>,
    /// Une sélection venue du Pilotage : son nom et ses dossiers.
    pub choisis: Option<(String, std::collections::BTreeSet<u32>)>,
    /// Les pages de la liste déjà demandées, après la première.
    pub pages: usize,
    pub reprise: Option<Reprise>,
    /// Un fichier est en cours de lecture.
    pub lit: bool,
}

/// L'entrée de la colonne : dès qu'il y a un historique, ou pour qui peut le reprendre.
pub fn montre(s: &Session) -> bool {
    an::voit(s) && (!s.billing.anciens.is_empty() || an::reprend(s))
}

fn exercice(jour: i64) -> Exercice {
    Exercice::de(jour, crate::reelin::debut_exercice())
}

fn nom_exercice(annee: i64) -> String {
    Exercice {
        annee,
        mois: crate::reelin::debut_exercice(),
    }
    .nom()
}

fn eur(c: i64) -> String {
    b::exact(c, "EUR")
}

fn petit(t: &Tokens, s: impl Into<SharedString>) -> Div {
    div()
        .min_w_0()
        .whitespace_normal()
        .text_size(TEXT_SM)
        .text_color(t.text_muted)
        .child(s.into())
}

pub fn page(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let ui = &s.billing.ui.anciens;
    let v = an::anciens(s);
    let ouvert = ui
        .ouvert
        .and_then(|n| v.binary_search_by_key(&n, |d| d.numero).ok())
        .map(|i| &v[i]);
    let (gauche, corps) = if let Some(r) = &ui.reprise {
        (
            title(t, "Reprendre les anciens dossiers").into_any_element(),
            reprise(r, t, cx),
        )
    } else if let Some(d) = ouvert {
        (
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    icon_button("an-retour", t, "chevronL", false)
                        .tooltip(tip("Anciens dossiers"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.bill_anciens_maj(cx, |u| u.ouvert = None)
                        }))
                        .test_support(),
                )
                .child(title(t, &format!("{:04} · {}", d.numero, d.titre)))
                .into_any_element(),
            dossier(d, an::voit_couts(s), t),
        )
    } else {
        (
            search(s, "anciens", "Rechercher un ancien dossier", t, cx),
            liste(s, &v, t, cx),
        )
    };
    let importer = an::reprend(s) && ui.reprise.is_none() && ouvert.is_none();
    let lit = ui.lit;
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(toolbar(
            t,
            gauche,
            div().when(importer, |d| {
                d.child(
                    button("an-importer", t, BtnKind::Default, false)
                        .child(icon("upload", 14., t.text_muted))
                        .child(if lit {
                            "Lecture du fichier…"
                        } else {
                            "Importer l'export…"
                        })
                        .tooltip(tip(
                            "Le fichier de l'ancien logiciel. Vous voyez d'abord ce qui changerait",
                        ))
                        .on_click(cx.listener(|this, _, _, cx| this.bill_anciens_choisir(cx)))
                        .test_support(),
                )
            }),
            cx,
        ))
        .child(crate::scroll::area(
            "bill-anciens-body",
            &s.scrolls,
            div()
                .id("bill-anciens-body")
                .flex_1()
                .overflow_y_scroll()
                .p(px(12.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(corps),
            t,
            cx,
        ))
}

fn liste(s: &Session, v: &[Ancien], t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let ui = &s.billing.ui.anciens;
    let couts = an::voit_couts(s);
    if v.is_empty() {
        return petit(
            t,
            "Aucun ancien dossier. L'export complet de l'ancien logiciel se reprend ici ; il peut \
             être relu autant de fois qu'il le faut.",
        );
    }
    let q = query(s, "anciens", cx);
    let dernier = |d: &Ancien| d.derniere().map(|j| exercice(j).annee);
    let annees: std::collections::BTreeSet<i64> = v.iter().filter_map(dernier).collect();
    let selection = ui.choisis.as_ref().map(|(nom, _)| {
        div().flex().child(
            button("an-choisis", t, BtnKind::Default, true)
                .child(nom.clone())
                .child(icon("x", 12., t.text_muted))
                .tooltip(tip("Revoir tous les anciens dossiers"))
                .on_click(
                    cx.listener(|this, _, _, cx| this.bill_anciens_maj(cx, |u| u.choisis = None)),
                )
                .test_support(),
        )
    });
    let mut choix = div().flex().flex_wrap().gap(px(4.));
    for a in std::iter::once(None).chain(annees.into_iter().rev().map(Some)) {
        let on = ui.exercice == a;
        choix = choix.child(
            seg_option(
                SharedString::from(format!("an-ex-{}", a.unwrap_or(0))),
                t,
                on,
            )
            .when(on, |d| d.bg(t.surface_active))
            .child(a.map_or("Tous".into(), nom_exercice))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.bill_anciens_maj(cx, |u| {
                    u.exercice = a;
                    u.pages = 0;
                })
            }))
            .test_support(),
        );
    }
    let garde: Vec<&Ancien> = v
        .iter()
        .rev()
        .filter(|d| (ui.choisis.as_ref()).is_none_or(|(_, v)| v.contains(&d.numero)))
        .filter(|d| ui.exercice.is_none() || dernier(d) == ui.exercice)
        .filter(|d| {
            q.is_empty()
                || cleis_core::text::fold(&format!("{:04} {} {}", d.numero, d.client, d.titre))
                    .contains(&q)
        })
        .collect();
    let mut cols = vec![col(70.), col(220.), FILL, col(90.), num(120.)];
    let mut noms = vec!["N°", "Client", "Dossier", "Exercice", "Facturé HT"];
    if couts {
        cols.extend([num(120.), num(120.)]);
        noms.extend(["Achats et temps", "Marge"]);
    }
    let montres = PAR_PAGE * (1 + ui.pages);
    let mut table = div().flex().flex_col().child(head_row(t, &cols, &noms));
    for d in garde.iter().take(montres) {
        let (n, x) = (d.numero, d.sommes());
        let cout = x.achats + x.internes;
        table = table.child(
            row_of(format!("an-{n}"), t, false)
                .cursor_pointer()
                .child(cell(
                    cols[0],
                    div().font_weight(W_MEDIUM).child(format!("{n:04}")),
                ))
                .child(cell(cols[1], div().truncate().child(d.client.clone())))
                .child(cell(cols[2], div().truncate().child(d.titre.clone())))
                .child(cell(
                    cols[3],
                    div()
                        .text_color(t.text_muted)
                        .child(dernier(d).map(nom_exercice).unwrap_or_default()),
                ))
                .child(cell(cols[4], eur(x.ventes)))
                .when(couts, |r| {
                    r.child(cell(cols[5], eur(cout)))
                        .child(cell(cols[6], eur(x.ventes - cout)))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.bill_anciens_maj(cx, |u| u.ouvert = Some(n))
                }))
                .test_support(),
        );
    }
    let reste = garde.len().saturating_sub(montres);
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .children(selection)
        .child(choix)
        .child(petit(
            t,
            crate::i18n::plural(garde.len(), "{} dossier", "{} dossiers"),
        ))
        .child(table)
        .when(reste > 0, |d| {
            d.child(
                div().flex().child(
                    button("an-suite", t, BtnKind::Ghost, true)
                        .child(format!("Afficher la suite ({reste})"))
                        .on_click(
                            cx.listener(|this, _, _, cx| {
                                this.bill_anciens_maj(cx, |u| u.pages += 1)
                            }),
                        )
                        .test_support(),
                ),
            )
        })
}

/// Une pièce d'achat ne se montre qu'à qui voit les coûts.
fn porte_un_cout(p: &Piece) -> bool {
    !matches!(
        p.role(),
        Role::Facture | Role::Devis | Role::AjustementVente
    )
}

fn dossier(d: &Ancien, couts: bool, t: &Tokens) -> Div {
    let x = d.sommes();
    let cout = x.achats + x.internes;
    let neutre = |id: &str, ico: &str, nom: &str, v: String, sous: &str| {
        stat(id, t, ico, nom, v, t.text, sous.to_owned(), None)
    };
    let mut chiffres = vec![neutre(
        "an-ca",
        "receipt",
        "Facturé HT",
        eur(x.ventes),
        &d.client,
    )];
    if couts {
        chiffres.push(neutre(
            "an-achats",
            "cart",
            "Achats",
            eur(x.achats),
            "factures fournisseurs et frais",
        ));
        chiffres.push(neutre(
            "an-interne",
            "clock",
            "Temps interne",
            eur(x.internes),
            "coût noté à l'époque",
        ));
        chiffres.push(neutre(
            "an-marge",
            "pie",
            "Marge",
            eur(x.ventes - cout),
            "facturé moins achats et temps",
        ));
    }
    let ajust = (x.ajust_ventes != 0 || x.ajust_achats != 0).then(|| {
        petit(
            t,
            if couts {
                format!(
                    "Ajustements, à part des totaux : ventes {}, achats {}",
                    eur(x.ajust_ventes),
                    eur(x.ajust_achats)
                )
            } else {
                format!("Ajustements, à part des totaux : {}", eur(x.ajust_ventes))
            },
        )
    });
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(stats(t, chiffres))
        .children(ajust)
        .children(
            d.pieces
                .iter()
                .filter(|p| couts || !porte_un_cout(p))
                .enumerate()
                .map(|(i, p)| piece(i, p, couts, t)),
        )
}

fn piece(i: usize, p: &Piece, couts: bool, t: &Tokens) -> Div {
    let achat = porte_un_cout(p);
    let total = if achat { p.cout() } else { p.vente() };
    let qui = if achat && p.role() != Role::Commande {
        &p.emetteur
    } else {
        &p.destinataire
    };
    let qui = qui
        .iter()
        .filter(|x| !x.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join(" · ");
    let cols = [col(200.), FILL, num(80.), num(120.), col(190.)];
    let mut c = card(t)
        .gap(px(4.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    div()
                        .font_weight(W_STRONG)
                        .child(format!("{} {}", p.nom(), p.numero)),
                )
                .child(petit(t, jour_fr(p.date)))
                .child(div().flex_1().min_w_0().truncate().child(qui))
                .child(div().font_weight(W_MEDIUM).child(eur(total))),
        )
        .child(head_row(
            t,
            &cols,
            &["Activité", "Descriptif", "Quantité", "HT", "État"],
        ));
    for (j, l) in p.lignes.iter().enumerate() {
        let quantite = b::qty_text(l.quantite / 10);
        let mut texte = l.texte.clone();
        if l.coupe {
            texte.push('…');
        }
        let etat = match l.etat_date {
            Some(d) => format!("{} {}", l.etat, jour_fr(d)),
            None => l.etat.clone(),
        };
        c = c.child(
            row_of(format!("an-l-{i}-{j}"), t, false)
                .child(cell(cols[0], div().truncate().child(l.activite.clone())))
                .child(cell(
                    cols[1],
                    div()
                        .id(SharedString::from(format!("an-t-{i}-{j}")))
                        .truncate()
                        .text_color(t.text_muted)
                        .child(texte)
                        .when(l.coupe, |d| {
                            d.tooltip(tip(
                                "Texte coupé par l'export : la suite est dans l'ancien logiciel",
                            ))
                        }),
                ))
                .child(cell(cols[2], quantite))
                .child(cell(
                    cols[3],
                    if l.sorte == Sorte::Vente {
                        eur(l.vente)
                    } else if couts {
                        eur(l.cout_retenu())
                    } else {
                        "—".into()
                    },
                ))
                .child(cell(
                    cols[4],
                    div().truncate().text_color(t.text_muted).child(etat),
                )),
        );
    }
    c
}

/// Ce que l'export changerait, et ce qu'il vaut mieux savoir avant.
fn reprise(r: &Reprise, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let p = &r.plan;
    let n = |id: &str, ico: &str, nom: &str, v: usize, sous: &str| {
        stat(id, t, ico, nom, v.to_string(), t.text, sous.into(), None)
    };
    let absents = stat(
        "an-absents",
        t,
        "archive",
        "Absents du fichier",
        p.disparus.len().to_string(),
        if p.disparus.is_empty() {
            t.text
        } else {
            t.warning_text
        },
        "gardés dans Reelin".into(),
        None,
    );
    let mut alertes: Vec<String> = vec![];
    for (serie, combien) in &r.trous {
        alertes.push(format!(
            "Factures, série {serie} : {}",
            crate::i18n::plural(*combien, "{} numéro absent", "{} numéros absents")
        ));
    }
    if !r.dates_etranges.is_empty() {
        let l: Vec<String> = (r.dates_etranges.iter().take(8))
            .map(|x| x.to_string())
            .collect();
        alertes.push(format!(
            "Date de pièce sans doute fausse, reprise telle quelle : ligne {}{}",
            l.join(", "),
            if r.dates_etranges.len() > 8 {
                "…"
            } else {
                ""
            }
        ));
    }
    if !r.divergents.is_empty() {
        alertes.push(crate::i18n::plural(
            r.divergents.len(),
            "{} dossier a deux clients ou deux titres : le premier est gardé",
            "{} dossiers ont deux clients ou deux titres : le premier est gardé",
        ));
    }
    let bloc = |titre: String, lignes: Vec<String>, couleur| {
        card(t)
            .gap(px(4.))
            .child(div().font_weight(W_STRONG).text_color(couleur).child(titre))
            .children(lignes.into_iter().map(|l| petit(t, l)))
    };
    let cols = [FILL, num(150.), num(150.), num(150.), num(150.), num(150.)];
    let mut table = div().flex().flex_col().child(head_row(
        t,
        &cols,
        &[
            "Exercice",
            "Facturé HT",
            "Achats",
            "Temps interne",
            "Ajust. ventes",
            "Ajust. achats",
        ],
    ));
    for (a, x) in r.totaux.iter().rev() {
        table = table.child(
            row_of(format!("an-tot-{a}"), t, false)
                .child(cell(cols[0], nom_exercice(*a)))
                .child(cell(cols[1], eur(x.ventes)))
                .child(cell(cols[2], eur(x.achats)))
                .child(cell(cols[3], eur(x.internes)))
                .child(cell(cols[4], eur(x.ajust_ventes)))
                .child(cell(cols[5], eur(x.ajust_achats))),
        );
    }
    let bon = r.erreurs.is_empty();
    let rien = p.nouveaux.is_empty() && p.changes.is_empty();
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(petit(
            t,
            format!(
                "{} · {} lignes, {} dossiers dont {} ouverts",
                r.fichier, r.lignes, r.dossiers, r.ouverts
            ),
        ))
        .child(stats(
            t,
            vec![
                n(
                    "an-nouveaux",
                    "plus",
                    "Nouveaux",
                    p.nouveaux.len(),
                    "à ajouter",
                ),
                n(
                    "an-changes",
                    "pen",
                    "Changés",
                    p.changes.len(),
                    "à remplacer",
                ),
                n(
                    "an-inchanges",
                    "check",
                    "Inchangés",
                    p.inchanges,
                    "rien n'est écrit",
                ),
                absents,
            ],
        ))
        .when(!bon, |d| {
            let mut l: Vec<String> = r.erreurs.iter().take(20).map(|e| e.to_string()).collect();
            if r.erreurs.len() > 20 {
                l.push(format!("et {} autres", r.erreurs.len() - 20));
            }
            d.child(bloc(
                "Des lignes ne se lisent pas : rien ne sera importé".into(),
                l,
                t.danger_text,
            ))
        })
        .when(!alertes.is_empty(), |d| {
            d.child(bloc("À savoir".into(), alertes, t.warning_text))
        })
        .child(
            div()
                .flex()
                .gap(px(8.))
                .when(bon && !rien, |d| {
                    d.child(
                        button("an-ok", t, BtnKind::Primary, false)
                            .child("Importer")
                            .on_click(cx.listener(|this, _, _, cx| this.bill_anciens_ecrire(cx)))
                            .test_support(),
                    )
                })
                .when(bon && rien, |d| {
                    d.child(petit(t, "Reelin a déjà tout ce qui est dans ce fichier."))
                })
                .child(
                    button("an-rapport", t, BtnKind::Default, false)
                        .child("Copier le rapport sans données")
                        .tooltip(tip(
                            "Des comptes et des numéros de ligne : aucun nom, titre ni montant",
                        ))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let r = this
                                .session()
                                .and_then(|s| s.billing.ui.anciens.reprise.as_ref())
                                .map(|r| r.rapport.clone());
                            if let Some(r) = r {
                                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(r));
                                this.toast("Rapport copié", cx);
                            }
                        }))
                        .test_support(),
                )
                .child(
                    button("an-annuler", t, BtnKind::Ghost, false)
                        .child("Fermer")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.bill_anciens_maj(cx, |u| u.reprise = None)
                        }))
                        .test_support(),
                ),
        )
        .child(petit(
            t,
            "Totaux du fichier, à la date de chaque pièce. Devis et commandes n'y comptent pas.",
        ))
        .child(table)
}

impl SocleApp {
    pub fn bill_anciens_maj(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut AnciensUi)) {
        if let Some(s) = self.session() {
            f(&mut s.billing.ui.anciens);
        }
        cx.notify();
    }

    fn bill_anciens_choisir(&mut self, cx: &mut Context<Self>) {
        if self.session().is_none_or(|s| s.billing.ui.anciens.lit) {
            return;
        }
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Lire l'export".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(chemins))) = rx.await
                && let Some(p) = chemins.into_iter().next()
            {
                this.update(cx, |this, cx| this.bill_anciens_lire(p, cx))
                    .ok();
            }
        })
        .detach();
    }

    /// Lit un export à côté de l'écran, et montre ce qu'il changerait (aussi pour les essais).
    pub fn bill_anciens_lire(&mut self, chemin: std::path::PathBuf, cx: &mut Context<Self>) {
        let Some(d) = self.session().and_then(|s| an::demander(s)) else {
            return;
        };
        self.bill_anciens_maj(cx, |u| u.lit = true);
        let lu = cx.background_spawn(async move { an::preparer(d, &chemin) });
        cx.spawn(async move |this, cx| {
            let r = lu.await;
            this.update(cx, |this, cx| {
                let mut dire = None;
                this.bill_anciens_maj(cx, |u| {
                    u.lit = false;
                    match r {
                        Ok(r) => {
                            u.ouvert = None;
                            u.reprise = Some(r);
                        }
                        Err(e) => dire = Some(e),
                    }
                });
                if let Some(e) = dire {
                    this.toast(e, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn bill_anciens_ecrire(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(r) = s.billing.ui.anciens.reprise.take() else {
            return;
        };
        let m = an::ecrire(s, r).unwrap_or_else(|e| e);
        self.toast(m, cx);
        self.billing_saved(cx);
    }
}
