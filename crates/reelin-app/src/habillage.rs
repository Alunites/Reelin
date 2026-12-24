//! Habillage des documents (maquettes « Habillage » et « PdfDevis », 19/12/2026) : l'état de la
//! page Réglages › Habillage des marques, le dépôt des logos et des polices (fiches `r.asset`),
//! et l'habillage de chaque dossier donné à la facturation pour ses PDF et son aperçu.

use crate::app::{ReelinApp, maintenant};
use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::{AppContext, Context, Entity, Window};
use reelin_core::Habillage;
use std::collections::HashMap;
use std::sync::Arc;

/// Un emplacement de fichier de l'habillage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Emplacement {
    Logo,
    Police,
    PoliceTitres,
}

impl Emplacement {
    fn prefixe(self) -> &'static str {
        match self {
            Emplacement::Logo => "logo",
            Emplacement::Police => "police",
            Emplacement::PoliceTitres => "police-titres",
        }
    }
}

/// La page ouverte : la marque choisie (aucune : Alunites) et ses champs.
pub struct HabillageUi {
    pub marque: Option<String>,
    pub couleur: Entity<InputState>,
    pub mention: Entity<InputState>,
    pub pied: Entity<InputState>,
    pub cgv: Entity<TextareaState>,
    pub cgv_propres: bool,
    /// Pipette (19/12/2026) : la couleur prise, posée dans le champ au prochain dessin.
    pub pipette_prise: Option<[u8; 3]>,
    /// Windows : pipette en cours, la couleur sous la souris ; Entrée la prend, Échap annule.
    pub pipette_vue: Option<Option<[u8; 3]>>,
    pub pipette_focus: Option<gpui_kit::FocusHandle>,
}

/// Ce que la facturation a reçu la dernière fois (les fiches n'ont pas changé depuis : rien à
/// renvoyer).
#[derive(Default)]
pub struct Cache {
    pub signature: u64,
    /// Les logos lus, par fiche : (date de la fiche, image).
    pub images: HashMap<String, (i64, Option<reelin_docs::Picture>)>,
}

/// L'emplacement d'un fichier : `logo-<marque>` ou `logo-alunites`.
pub fn id_fichier(e: Emplacement, marque: Option<&str>) -> String {
    format!("{}-{}", e.prefixe(), marque.unwrap_or("alunites"))
}

/// `#rrggbb` en couleur du PDF.
fn rgb(hex: &str) -> Option<[f32; 3]> {
    let c = reelin_socle::theme::parse_hex(hex)?;
    Some([c.r, c.g, c.b])
}

/// La licence d'une police permet-elle de l'intégrer dans un PDF ? `None` : ce n'est pas une
/// police lisible.
pub fn police_integrable(octets: &[u8]) -> Option<bool> {
    reelin_docs::police_integrable(octets)
}

impl ReelinApp {
    /// L'habillage enregistré d'une marque (aucune : Alunites).
    pub fn habillage_de(&self, marque: Option<&str>) -> Habillage {
        match marque {
            Some(id) => self
                .base
                .marques
                .get(id)
                .map(|m| m.habillage.clone())
                .unwrap_or_default(),
            None => self.base.reglages.habillage.clone(),
        }
    }

    /// Ouvre la page sur une marque (aucune : Alunites), ses champs remplis.
    pub fn habillage_choisir(
        &mut self,
        marque: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let h = self.habillage_de(marque.as_deref());
        let couleur_marque = marque
            .as_deref()
            .and_then(|id| self.base.marques.get(id))
            .map(|m| m.couleur.clone())
            .unwrap_or_default();
        let champ = |v: String, ph: String, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).placeholder(ph).default_value(v))
        };
        let couleur = champ(
            h.couleur.clone(),
            if couleur_marque.is_empty() {
                "#494A6A".into()
            } else {
                couleur_marque
            },
            window,
            cx,
        );
        let mention = champ(h.mention.clone(), "Marque by Alunites".into(), window, cx);
        let pied = champ(h.pied.clone(), "site.fr · activité".into(), window, cx);
        let cgv = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(8, 18)
                .default_value(h.cgv.clone())
        });
        self.habillage_ui = Some(HabillageUi {
            marque,
            couleur,
            mention,
            pied,
            cgv,
            cgv_propres: h.cgv_propres,
            pipette_prise: None,
            pipette_vue: None,
            pipette_focus: None,
        });
        cx.notify();
    }

    /// L'habillage tel que la page le montre (champs en cours de saisie compris).
    pub fn habillage_saisi(&self, cx: &gpui_kit::App) -> Option<(Option<String>, Habillage)> {
        let ui = self.habillage_ui.as_ref()?;
        let mut h = self.habillage_de(ui.marque.as_deref());
        h.couleur = ui.couleur.read(cx).value().trim().to_owned();
        h.mention = ui.mention.read(cx).value().trim().to_owned();
        h.pied = ui.pied.read(cx).value().trim().to_owned();
        h.cgv = ui.cgv.read(cx).value().to_string();
        h.cgv_propres = ui.marque.is_some() && ui.cgv_propres;
        Some((ui.marque.clone(), h))
    }

    /// « Enregistrer » : l'habillage de la marque choisie.
    pub fn habillage_enregistrer(&mut self, cx: &mut Context<Self>) {
        let Some((marque, h)) = self.habillage_saisi(cx) else {
            return;
        };
        if !h.couleur.is_empty() && rgb(&h.couleur).is_none() {
            self.toast = Some("Couleur illisible : #RRVVBB".into());
            cx.notify();
            return;
        }
        let r = self
            .base
            .enregistrer_habillage(marque.as_deref(), h, maintenant());
        if r.is_ok() {
            self.toast = Some("Habillage enregistré".into());
        }
        self.apres(r, cx);
        self.ecrire(cx);
    }

    /// Choisir un fichier (logo, police) : déposé dans le coffre, rattaché à l'habillage.
    pub fn habillage_deposer(&mut self, e: Emplacement, cx: &mut Context<Self>) {
        let marque = self.habillage_ui.as_ref().and_then(|u| u.marque.clone());
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let lu = reelin_socle::pieces::lire(&path);
            this.update(cx, |this, cx| {
                let octets = match lu {
                    Ok(o) => o,
                    Err(err) => {
                        this.toast = Some(format!("Fichier illisible : {err}"));
                        cx.notify();
                        return;
                    }
                };
                let nom = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                this.habillage_fichier(e, marque.as_deref(), &nom, &octets, cx);
            })
            .ok();
        })
        .detach();
    }

    /// La pipette : la loupe du système (Mac), ou la couleur sous la souris lue en continu
    /// jusqu'à Entrée ou Échap (Windows).
    pub fn habillage_pipette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match reelin_pipette::MODE {
            reelin_pipette::Mode::Systeme => {
                let (tx, rx) = std::sync::mpsc::channel();
                reelin_pipette::echantillonner(move |rgb| {
                    let _ = tx.send(rgb);
                });
                cx.spawn(async move |this, cx| {
                    // La loupe rend sa couleur sur le fil principal ; on la relève ici.
                    for _ in 0..3000 {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(100))
                            .await;
                        match rx.try_recv() {
                            Ok(rgb) => {
                                let _ = this.update(cx, |this, cx| {
                                    if let (Some(u), Some(c)) = (this.habillage_ui.as_mut(), rgb) {
                                        u.pipette_prise = Some(c);
                                    }
                                    cx.notify();
                                });
                                return;
                            }
                            Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
                            Err(std::sync::mpsc::TryRecvError::Empty) => {}
                        }
                    }
                })
                .detach();
            }
            reelin_pipette::Mode::SousLaSouris => {
                let focus = cx.focus_handle();
                window.focus(&focus, cx);
                if let Some(u) = self.habillage_ui.as_mut() {
                    u.pipette_vue = Some(reelin_pipette::sous_la_souris());
                    u.pipette_focus = Some(focus);
                }
                cx.spawn(async move |this, cx| {
                    loop {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(40))
                            .await;
                        let encore = this
                            .update(cx, |this, cx| {
                                let Some(u) = this.habillage_ui.as_mut() else {
                                    return false;
                                };
                                if u.pipette_vue.is_none() {
                                    return false;
                                }
                                let rgb = reelin_pipette::sous_la_souris();
                                if u.pipette_vue != Some(rgb) {
                                    u.pipette_vue = Some(rgb);
                                    cx.notify();
                                }
                                true
                            })
                            .unwrap_or(false);
                        if !encore {
                            return;
                        }
                    }
                })
                .detach();
            }
            reelin_pipette::Mode::Aucune => {}
        }
        cx.notify();
    }

    /// Windows : Entrée prend la couleur montrée, Échap annule.
    pub fn habillage_pipette_fin(&mut self, prendre: bool, cx: &mut Context<Self>) {
        if let Some(u) = self.habillage_ui.as_mut() {
            if prendre && let Some(Some(c)) = u.pipette_vue {
                u.pipette_prise = Some(c);
            }
            u.pipette_vue = None;
            u.pipette_focus = None;
        }
        cx.notify();
    }

    /// Des fichiers glissés depuis le Finder ou l'Explorateur (19/12/2026) : une image va au
    /// logo, une police à `police` (celle du texte, sauf si la zone visée est celle des titres).
    pub fn habillage_glisses(
        &mut self,
        chemins: Vec<std::path::PathBuf>,
        police: Emplacement,
        cx: &mut Context<Self>,
    ) {
        let marque = self.habillage_ui.as_ref().and_then(|u| u.marque.clone());
        let mut rien = true;
        for chemin in chemins {
            let ext = chemin
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let e = match ext.as_str() {
                "png" | "jpg" | "jpeg" | "svg" => Emplacement::Logo,
                "ttf" | "otf" => police,
                _ => continue,
            };
            rien = false;
            let nom = chemin
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            match reelin_socle::pieces::lire(&chemin) {
                Ok(o) => self.habillage_fichier(e, marque.as_deref(), &nom, &o, cx),
                Err(err) => {
                    self.toast = Some(format!("Fichier illisible : {err}"));
                    cx.notify();
                }
            }
        }
        if rien {
            self.toast = Some("Logo : PNG, JPEG ou SVG ; police : TrueType ou OpenType".into());
            cx.notify();
        }
    }

    /// Range un fichier déposé, après l'avoir vérifié (logo : PNG, JPEG, ou SVG gardé en PNG ; police : lisible, et
    /// ce que dit sa licence de l'intégration dans un PDF).
    pub fn habillage_fichier(
        &mut self,
        e: Emplacement,
        marque: Option<&str>,
        nom: &str,
        octets: &[u8],
        cx: &mut Context<Self>,
    ) {
        // Un SVG devient une image nette : les PDF et l'aperçu n'ont qu'un seul chemin.
        let dessine = (e == Emplacement::Logo && nom.to_lowercase().ends_with(".svg"))
            .then(|| logo_svg(octets))
            .flatten();
        let octets = dessine.as_deref().unwrap_or(octets);
        let (mime, integrable) = match e {
            Emplacement::Logo => {
                let Some(p) = reelin_docs::Picture::read(Arc::from(octets)) else {
                    self.toast = Some("Logo illisible : PNG, JPEG ou SVG".into());
                    cx.notify();
                    return;
                };
                (if p.jpeg { "image/jpeg" } else { "image/png" }, None)
            }
            Emplacement::Police | Emplacement::PoliceTitres => {
                let Some(ok) = police_integrable(octets) else {
                    self.toast = Some("Police illisible : TrueType ou OpenType".into());
                    cx.notify();
                    return;
                };
                let mime = if nom.to_lowercase().ends_with(".otf") {
                    "font/otf"
                } else {
                    "font/ttf"
                };
                (mime, Some(ok))
            }
        };
        let id = id_fichier(e, marque);
        let quand = maintenant();
        let r = self
            .base
            .deposer_fichier(&id, nom, mime, octets, integrable, quand);
        if let Err(err) = r {
            self.apres(Err(err), cx);
            return;
        }
        let mut h = self.habillage_de(marque);
        match e {
            Emplacement::Logo => h.logo = Some(id),
            Emplacement::Police => h.police = Some(id),
            Emplacement::PoliceTitres => h.police_titres = Some(id),
        }
        let r = self.base.enregistrer_habillage(marque, h, quand);
        if r.is_ok() {
            self.toast = Some(match integrable {
                Some(false) => {
                    "Police rangée ; sa licence interdit de l'intégrer dans un PDF".to_owned()
                }
                _ => format!("{nom} rangé"),
            });
        }
        self.apres(r, cx);
        self.ecrire(cx);
    }

    /// Retire le fichier d'un emplacement de l'habillage (la fiche du fichier reste).
    pub fn habillage_retirer(&mut self, e: Emplacement, cx: &mut Context<Self>) {
        let marque = self.habillage_ui.as_ref().and_then(|u| u.marque.clone());
        let mut h = self.habillage_de(marque.as_deref());
        match e {
            Emplacement::Logo => h.logo = None,
            Emplacement::Police => h.police = None,
            Emplacement::PoliceTitres => h.police_titres = None,
        }
        let r = self
            .base
            .enregistrer_habillage(marque.as_deref(), h, maintenant());
        self.apres(r, cx);
        self.ecrire(cx);
    }

    /// Le logo d'une fiche, lu une fois par version de la fiche.
    pub fn image(&mut self, id: &str) -> Option<reelin_docs::Picture> {
        let f = self.base.fichiers.get(id)?;
        if let Some((quand, p)) = self.habillage_cache.images.get(id)
            && *quand == f.modifie
        {
            return p.clone();
        }
        let p = f
            .octets()
            .and_then(|o| reelin_docs::Picture::read(Arc::from(o.into_boxed_slice())));
        self.habillage_cache
            .images
            .insert(id.to_owned(), (f.modifie, p.clone()));
        p
    }

    /// L'habillage d'un document, pour la facturation : celui de `h`, la couleur de la marque à
    /// défaut de la sienne, les CGV d'Alunites à défaut des siennes.
    pub fn pour_document(
        &mut self,
        h: &Habillage,
        couleur_marque: &str,
        dossier: Option<&reelin_core::Dossier>,
    ) -> reelin_socle::screens::billing::Habillage {
        let logo = h.logo.as_deref().and_then(|id| self.image(id));
        let cgv = if h.cgv_propres {
            h.cgv.clone()
        } else {
            self.base.reglages.habillage.cgv.clone()
        };
        let polices = [&h.police, &h.police_titres].map(|id| {
            let f = self.base.fichiers.get(id.as_deref()?)?;
            Some(Arc::from(f.octets()?.into_boxed_slice()))
        });
        reelin_socle::screens::billing::Habillage {
            logo,
            polices,
            mention: h.mention.clone(),
            couleur: rgb(if h.couleur.is_empty() {
                couleur_marque
            } else {
                &h.couleur
            }),
            pied: h.pied.clone(),
            cgv,
            dossier: dossier
                .filter(|d| d.numero > 0)
                .map(|d| d.numero.to_string())
                .unwrap_or_default(),
            responsable: dossier.map(|d| d.responsable.clone()).unwrap_or_default(),
            marque: String::new(),
        }
    }

    /// Donne à la facturation l'habillage de chaque dossier, quand les fiches ont changé.
    pub fn habillages_pour_facturation(&mut self, cx: &mut Context<Self>) {
        use std::hash::{Hash, Hasher};
        let mut sig = std::collections::hash_map::DefaultHasher::new();
        self.base.reglages.modifie.hash(&mut sig);
        for m in self.base.marques.values() {
            (&m.id, m.modifie).hash(&mut sig);
        }
        for d in self.base.dossiers.values() {
            (&d.id, d.modifie, d.numero).hash(&mut sig);
        }
        for f in self.base.fichiers.values() {
            (&f.id, f.modifie).hash(&mut sig);
        }
        let sig = sig.finish();
        if sig == self.habillage_cache.signature {
            return;
        }
        let Some(c) = self.cleis.clone() else {
            return;
        };
        let alunites = self.base.reglages.habillage.clone();
        let defaut = self.pour_document(&alunites, "", None);
        let dossiers: Vec<reelin_core::Dossier> = self.base.dossiers.values().cloned().collect();
        let mut carte = HashMap::new();
        for d in &dossiers {
            let (h, couleur, nom) = match d.marque.as_deref().and_then(|m| self.base.marques.get(m))
            {
                Some(m) => (m.habillage.clone(), m.couleur.clone(), m.nom.clone()),
                None => (alunites.clone(), String::new(), String::new()),
            };
            let mut doc = self.pour_document(&h, &couleur, Some(d));
            doc.marque = nom;
            carte.insert(d.id.clone(), doc);
        }
        c.update(cx, |a, _| {
            if let Some(s) = a.session() {
                s.billing.ui.habillages = carte;
                s.billing.ui.habillage_defaut = Some(defaut);
            }
        });
        self.habillage_cache.signature = sig;
    }
}

/// Un logo SVG dessiné en PNG, 1 600 points sur son plus grand côté. Une image ou un fichier
/// extérieur qu'il nommerait n'est jamais lu.
fn logo_svg(octets: &[u8]) -> Option<Vec<u8>> {
    use resvg::{tiny_skia, usvg};
    let mut o = usvg::Options::default();
    o.image_href_resolver.resolve_string = Box::new(|_, _| None);
    let polices = o.fontdb_mut();
    polices.load_font_data(reelin_docs::REGULAR.to_vec());
    polices.load_font_data(reelin_docs::BOLD.to_vec());
    let arbre = usvg::Tree::from_data(octets, &o).ok()?;
    let t = arbre.size();
    let k = 1600. / t.width().max(t.height());
    let cote = |v: f32| (v * k).ceil().max(1.) as u32;
    let mut image = tiny_skia::Pixmap::new(cote(t.width()), cote(t.height()))?;
    resvg::render(
        &arbre,
        tiny_skia::Transform::from_scale(k, k),
        &mut image.as_mut(),
    );
    image.encode_png().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_logo_svg_devient_une_image() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="10"><rect width="40" height="10" fill="#4b4a78"/><image href="/etc/hosts" width="4" height="4"/></svg>"##;
        let png = logo_svg(svg).unwrap();
        assert!(reelin_docs::Picture::read(Arc::from(&png[..])).is_some());
        let lu = png::Decoder::new(&png[..]).read_info().unwrap();
        assert_eq!((lu.info().width, lu.info().height), (1600, 400));
        assert!(logo_svg(b"pas un dessin").is_none());
    }

    /// Un logo fictif : un bloc de couleur et trois barres.
    fn logo_essai() -> Vec<u8> {
        let (w, h) = (240u32, 80u32);
        let mut px = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let bloc = x < 70 && (8..72).contains(&y);
                let barre = x >= 86
                    && [(14, 30), (38, 50), (58, 66)]
                        .iter()
                        .any(|(a, b)| (*a..*b).contains(&y))
                    && x < 86 + 150 - y;
                let c = if bloc {
                    [243, 170, 85, 255]
                } else if barre {
                    [40, 40, 52, 255]
                } else {
                    [0, 0, 0, 0]
                };
                px.extend_from_slice(&c);
            }
        }
        let mut out = vec![];
        {
            let mut e = png::Encoder::new(&mut out, w, h);
            e.set_color(png::ColorType::Rgba);
            e.set_depth(png::BitDepth::Eight);
            if let Ok(mut wr) = e.write_header() {
                let _ = wr.write_image_data(&px);
            }
        }
        out
    }

    #[test]
    fn emplacements() {
        assert_eq!(id_fichier(Emplacement::Logo, Some("m1")), "logo-m1");
        assert_eq!(
            id_fichier(Emplacement::PoliceTitres, None),
            "police-titres-alunites"
        );
        assert_eq!(rgb("#ff0000").map(|c| c[0]), Some(1.));
        assert_eq!(rgb("rouge"), None);
        let l = reelin_docs::Picture::read(Arc::from(logo_essai())).expect("un PNG");
        assert_eq!((l.width, l.height), (240, 80));
    }
}
