#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Reelin. `--demo` : coffre de démonstration neuf, jeu fictif. `--theme dark|light`,
//! `--tab journee|prospection|dossiers|...`, `--size 1440x900`, `--open <id>` pour les captures.

use gpui_kit::prelude::*;
use gpui_kit::{Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};
use reelin_app::app::{Ouverture, ReelinApp};
use reelin_socle::theme::{self, Appearance, Mode};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // Le relais d'une application d'IA (`pont`) : ni fenêtre, ni coffre.
    if args.iter().any(|a| a == "--mcp") {
        reelin_app::pont::relais();
        return;
    }
    let flag = |f: &str| args.iter().any(|a| a == f);
    let value = |f: &str| {
        args.iter()
            .position(|a| a == f)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let mode = match value("--theme").as_deref() {
        Some("light") => Mode::Light,
        _ => Mode::Dark,
    };
    let ouverture = Ouverture {
        demo: flag("--demo"),
        onglet: value("--tab"),
        selection: value("--open"),
        menu: value("--menu"),
        theme: value("--theme").map(|_| mode),
        lieu: flag("--reel").then_some(reelin_app::entreprise::Lieu::Reel),
        exporter: value("--exporter"),
    };
    let win = value("--size").and_then(|v| {
        let (w, h) = v.split_once('x')?;
        Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?))
    });
    if !ouverture.demo {
        reelin_app::store::reinitialiser_si_demande();
    }
    gpui_kit::platform::application()
        .with_assets(reelin_socle::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            reelin_socle::assets::load_fonts(cx);
            reelin_socle::i18n::set_language("fr");
            let appearance = Appearance {
                mode,
                dark_logo: false,
                // Violet par défaut de la charte des apps internes.
                accent: theme::parse_hex("#494a6a"),
                scope: cleis_core::settings::AccentScope::Extended,
                tint: None,
                image: None,
            };
            theme::apply(&appearance, cx);
            let (w, h) = win.unwrap_or((1440., 900.));
            let bounds = Bounds::centered(None, size(px(w), px(h)), cx);
            let opts = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Reelin".into()),
                    traffic_light_position: Some(gpui_kit::point(px(14.), px(16.))),
                    ..gpui_kit::component::TitleBar::title_bar_options()
                }),
                app_owns_titlebar_drag: true,
                window_min_size: Some(size(px(1100.), px(640.))),
                ..Default::default()
            };
            let ouverture = ouverture.clone();
            let opened = gpui_kit::open_window(opts, cx, move |window, cx| {
                cx.new(|cx| ReelinApp::new(ouverture.clone(), window, cx))
            });
            match opened {
                Ok((h, v)) => {
                    // La barre de menus du Mac (Préférences, Fichier, Affichage…).
                    if cfg!(target_os = "macos") {
                        cx.defer(move |cx| reelin_app::menu::install(cx, v, h));
                    }
                }
                Err(e) => {
                    eprintln!("reelin: fenêtre : {e}");
                    cx.quit();
                }
            }
            cx.activate(true);
        });
}
