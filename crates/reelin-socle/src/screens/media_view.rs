//! Video and sound played in the viewer (D-202, mockups 64d, 64e), on Cleis' own engine
//! (`cleis-media`): the picture with its controls over it (they fade after 2 s without moving),
//! right-click and the settings menu; a sound file with its waveform and the other sounds of its
//! folder. A sound goes on playing when the viewer closes: a small player stays in the status bar.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use cleis_core::PageId;
use cleis_media::subtitles::Cue;
use cleis_media::{Bytes, Clock, Info, Player};
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Bounds, Context, MouseButton, Pixels, Point, RenderImage, SharedString, Window,
    canvas, div, px,
};

use super::lib_files::{Content, file_of, siblings};
use crate::app::CleisApp;
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;

/// The biggest file played (it is held decrypted in memory).
pub const MEDIA_MAX: u64 = 1 << 30;

/// Extensions the engine reads.
pub fn playable(ext: &str) -> bool {
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "mp4"
            | "mov"
            | "m4v"
            | "mkv"
            | "webm"
            | "mp3"
            | "wav"
            | "flac"
            | "m4a"
            | "aac"
            | "ogg"
            | "opus"
            | "aif"
            | "aiff"
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aspect {
    Original,
    Fill,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MediaMenu {
    Settings,
    Speed,
    Audio,
    /// Right-click, at a place of the window.
    Context(Point<Pixels>),
}

pub struct MediaDoc {
    pub file: PageId,
    pub player: Arc<Player>,
    pub info: Info,
    pub bytes: Bytes,
    pub ext: String,
    /// A sound's waveform (read after it opens).
    pub peaks: Option<Vec<f32>>,
    pub image: Option<Arc<RenderImage>>,
    /// The keyboard given to the Library's keys once (they reach `media_key`).
    pub focused: bool,
    pub menu: Option<MediaMenu>,
    /// The pointer last moved over the picture (the controls show 2 s after).
    pub moved: Instant,
    pub cues: Vec<Cue>,
    pub subs_on: bool,
    pub aspect: Aspect,
    /// The controls were hidden at the last drawing; how many times they came back.
    pub ctl_hidden: std::cell::Cell<bool>,
    pub ctl_epoch: std::cell::Cell<u32>,
}

impl MediaDoc {
    pub fn open(file: PageId, bytes: Vec<u8>, ext: &str, clock: Clock) -> Result<Self, String> {
        let bytes = Arc::new(bytes);
        let player = Player::open(bytes.clone(), ext, clock)?;
        let info = player.info().clone();
        // A sound starts at once; a film waits for the click (it is often opened to look).
        if info.video.is_none() && clock != Clock::Manual {
            player.play();
        }
        Ok(Self {
            file,
            player: Arc::new(player),
            info,
            bytes,
            ext: ext.to_owned(),
            peaks: None,
            image: None,
            focused: false,
            menu: None,
            moved: Instant::now(),
            cues: vec![],
            subs_on: true,
            aspect: Aspect::Original,
            ctl_hidden: Default::default(),
            ctl_epoch: Default::default(),
        })
    }
}

thread_local! {
    /// Where the bars were drawn (progress, volume, waveform), for a click on them.
    static BARS: RefCell<HashMap<&'static str, Bounds<Pixels>>> = RefCell::new(HashMap::new());
}

pub(crate) fn remember(key: &'static str) -> impl IntoElement {
    canvas(
        move |b, _, _| BARS.with(|m| m.borrow_mut().insert(key, b)),
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

pub(crate) fn fraction(key: &'static str, p: Point<Pixels>) -> Option<f32> {
    BARS.with(|m| {
        let b = *m.borrow().get(key)?;
        let w = f32::from(b.size.width);
        (w > 0.).then(|| (f32::from(p.x - b.origin.x) / w).clamp(0., 1.))
    })
}

/// `1:22`, `1:02:05`.
pub fn clock(t: f64) -> String {
    let t = t.max(0.) as u64;
    let (h, m, s) = (t / 3600, t / 60 % 60, t % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// A seek by drag on a bar.
pub struct BarDrag(pub &'static str);

/// The viewer's body for a video or a sound.
pub fn body(
    v: &super::lib_files::Viewer,
    d: &MediaDoc,
    s: &crate::app::Session,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let _ = v;
    if d.info.video.is_some() {
        video_el(d, t, cx)
    } else {
        sound_el(d, s, t, cx)
    }
}

fn ctl_btn(
    id: &str,
    ico: &'static str,
    tip_text: &'static str,
    c: gpui_kit::Hsla,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(SharedString::from(id.to_owned()))
        .size(px(30.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(RADIUS_SM)
        .cursor_pointer()
        .hover(|d| d.bg(gpui_kit::rgba(0xffffff22)))
        .child(icon(ico, 16., c))
        .tooltip(tip(tr(tip_text)))
}

fn video_el(d: &MediaDoc, t: &Tokens, cx: &mut Context<CleisApp>) -> AnyElement {
    let p = &d.player;
    let playing = p.playing();
    let pos = p.position();
    let dur = d.info.duration.max(0.001);
    let white = gpui_kit::rgb(0xffffff).into();
    // Mockup 64d: the controls fade out 2 s after the pointer last moved, while it plays (the
    // picture is redrawn at each frame then, so the fade needs no timer of its own).
    let alpha = if !playing || d.menu.is_some() {
        1.
    } else {
        (1. - (d.moved.elapsed().as_secs_f32() - 2.) / 0.3).clamp(0., 1.)
    };
    let shown = alpha > 0.;
    let frac = (pos / dur).clamp(0., 1.) as f32;
    let sub = d
        .subs_on
        .then(|| cleis_media::subtitles::at(&d.cues, pos).map(str::to_owned))
        .flatten();
    // The bar: played, the pointer's place and its time.
    let bar = div()
        .id("media-bar")
        .h(px(14.))
        .w_full()
        .relative()
        .cursor_pointer()
        .flex()
        .items_center()
        .child(remember("bar"))
        .child(
            div()
                .w_full()
                .h(px(4.))
                .rounded_full()
                .bg(gpui_kit::rgba(0xffffff40))
                .child(
                    div()
                        .h_full()
                        .rounded_full()
                        .bg(t.primary)
                        .w(gpui_kit::relative(frac)),
                ),
        )
        .child(
            div()
                .absolute()
                .top(px(1.))
                .left(gpui_kit::relative(frac))
                .ml(px(-6.))
                .size(px(12.))
                .rounded_full()
                .bg(white),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &gpui_kit::MouseDownEvent, _, cx| {
                cx.stop_propagation();
                if let Some(f) = fraction("bar", ev.position) {
                    this.media_seek_to(f, cx);
                }
            }),
        )
        .on_drag(BarDrag("bar"), |_, _, _, cx| {
            cx.new(|_| super::dnd::NoGhost)
        })
        .on_drag_move::<BarDrag>(cx.listener(
            |this, ev: &gpui_kit::DragMoveEvent<BarDrag>, _, cx| {
                if ev.drag(cx).0 == "bar"
                    && let Some(f) = fraction("bar", ev.event.position)
                {
                    this.media_seek_to(f, cx);
                }
            },
        ))
        .on_click(|_, _, cx| cx.stop_propagation())
        .test_support();
    let vol = if p.muted() { 0. } else { p.volume() };
    let volume = div()
        .id("media-volume")
        .w(px(70.))
        .h(px(14.))
        .relative()
        .flex()
        .items_center()
        .cursor_pointer()
        .child(remember("volume"))
        .child(
            div()
                .w_full()
                .h(px(3.))
                .rounded_full()
                .bg(gpui_kit::rgba(0xffffff40))
                .child(
                    div()
                        .h_full()
                        .rounded_full()
                        .bg(white)
                        .w(gpui_kit::relative(vol)),
                ),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &gpui_kit::MouseDownEvent, _, cx| {
                cx.stop_propagation();
                if let Some(f) = fraction("volume", ev.position) {
                    this.media_volume(f, cx);
                }
            }),
        )
        .on_drag(BarDrag("volume"), |_, _, _, cx| {
            cx.new(|_| super::dnd::NoGhost)
        })
        .on_drag_move::<BarDrag>(cx.listener(
            |this, ev: &gpui_kit::DragMoveEvent<BarDrag>, _, cx| {
                if ev.drag(cx).0 == "volume"
                    && let Some(f) = fraction("volume", ev.event.position)
                {
                    this.media_volume(f, cx);
                }
            },
        ))
        .on_click(|_, _, cx| cx.stop_propagation())
        .test_support();
    let speed = p.speed();
    let controls = div()
        .id("media-controls")
        .px(px(16.))
        .pt(px(36.))
        .pb(px(10.))
        .flex()
        .flex_col()
        .gap(px(6.))
        .bg(gpui_kit::linear_gradient(
            180.,
            gpui_kit::linear_color_stop(gpui_kit::rgba(0x00000000), 0.),
            gpui_kit::linear_color_stop(gpui_kit::rgba(0x000000b0), 1.),
        ))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(bar)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .text_color(white)
                .child(
                    ctl_btn(
                        "media-play",
                        if playing { "pause" } else { "playTri" },
                        "Play or pause (Space)",
                        white,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.media_toggle(cx)))
                    .test_support(),
                )
                .child(
                    ctl_btn("media-prev", "skipB", "Previous file", white)
                        .on_click(cx.listener(|this, _, _, cx| this.viewer_step(-1, cx)))
                        .test_support(),
                )
                .child(
                    ctl_btn("media-next", "skipF", "Next file", white)
                        .on_click(cx.listener(|this, _, _, cx| this.viewer_step(1, cx)))
                        .test_support(),
                )
                .child(
                    ctl_btn(
                        "media-mute",
                        if vol == 0. { "mute" } else { "volume" },
                        "Mute (M)",
                        white,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.media_mute(cx)))
                    .test_support(),
                )
                .child(volume)
                .child(
                    div()
                        .id("media-time")
                        .ml(px(10.))
                        .text_size(TEXT_SM)
                        .font_family(SharedString::from("monospace"))
                        .child(format!("{} / {}", clock(pos), clock(dur)))
                        .test_support(),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .id("media-speed")
                        .px(px(7.))
                        .py(px(2.))
                        .rounded(RADIUS_SM)
                        .bg(gpui_kit::rgba(0xffffff26))
                        .text_size(TEXT_XS)
                        .cursor_pointer()
                        .child(speed_label(speed))
                        .tooltip(tip(tr("Speed")))
                        .on_click(
                            cx.listener(|this, _, _, cx| this.media_menu(MediaMenu::Speed, cx)),
                        )
                        .test_support(),
                )
                .child(
                    ctl_btn(
                        "media-cc",
                        "captions",
                        "Subtitles",
                        if d.cues.is_empty() {
                            gpui_kit::rgba(0xffffff66).into()
                        } else {
                            white
                        },
                    )
                    .when(d.subs_on && !d.cues.is_empty(), |b| {
                        b.bg(gpui_kit::rgba(0xffffff26))
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.media_subs(cx)))
                    .test_support(),
                )
                .child(
                    ctl_btn("media-settings", "gear", "Settings", white)
                        .when(d.menu == Some(MediaMenu::Settings), |b| {
                            b.bg(gpui_kit::rgba(0xffffff26))
                        })
                        .on_click(
                            cx.listener(|this, _, _, cx| this.media_menu(MediaMenu::Settings, cx)),
                        )
                        .test_support(),
                )
                .child(
                    ctl_btn("media-full", "expand", "Whole window (F)", white)
                        .on_click(cx.listener(|this, _, _, cx| this.media_full(cx)))
                        .test_support(),
                ),
        );
    // Shown again (the pointer moved): they fade in, 07/12/2026.
    if shown && d.ctl_hidden.get() {
        d.ctl_epoch.set(d.ctl_epoch.get() + 1);
    }
    d.ctl_hidden.set(!shown);
    let controls = crate::ui::fade_in(
        &format!("media-ctl-{}", d.ctl_epoch.get()),
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .opacity(alpha)
            .when(!shown, |d| d.invisible())
            .child(controls),
    );
    let menu = d.menu.clone().map(|m| media_menu(d, m, t, cx));
    let picture: AnyElement = match &d.image {
        Some(img) => gpui_kit::img(img.clone())
            .size_full()
            .object_fit(match d.aspect {
                Aspect::Original => gpui_kit::ObjectFit::Contain,
                Aspect::Fill => gpui_kit::ObjectFit::Cover,
            })
            .into_any_element(),
        None => div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(icon("play", 28., gpui_kit::rgba(0xffffff80).into()))
            .into_any_element(),
    };
    div()
        .id("media-video")
        // The area's height is not definite for a child at 100 %: fill it by its edges.
        .absolute()
        .inset_0()
        .overflow_hidden()
        .bg(gpui_kit::black())
        .on_mouse_move(cx.listener(|this, _, _, cx| {
            if let Some(d) = this.media_doc() {
                d.moved = Instant::now();
            }
            cx.notify();
        }))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, ev: &gpui_kit::MouseDownEvent, _, cx| {
                cx.stop_propagation();
                this.media_menu(MediaMenu::Context(ev.position), cx);
            }),
        )
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(|this, ev: &gpui_kit::ClickEvent, _, cx| {
            cx.stop_propagation();
            if this.media_doc().is_some_and(|d| d.menu.is_some()) {
                if let Some(d) = this.media_doc() {
                    d.menu = None;
                }
                cx.notify();
            } else if ev.click_count() >= 2 {
                this.media_full(cx);
            } else {
                this.media_toggle(cx);
            }
        }))
        .child(picture)
        .when_some(sub, |e, text| {
            // It glides above the controls when they show, down when they go (07/12/2026).
            let low = if shown { 92. } else { 36. };
            e.child(
                crate::ui::move_to(
                    "media-sub",
                    div().absolute().left_0().right_0(),
                    crate::ui::slide_track("media-sub", [low, 0.]),
                    |d, b, _| d.bottom(px(b)),
                )
                .child(
                    div()
                        .id("media-subtitle")
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .px(px(10.))
                                .py(px(3.))
                                .rounded(RADIUS_SM)
                                .bg(gpui_kit::rgba(0x000000a0))
                                .text_color(white)
                                .text_size(px(18.))
                                .child(text),
                        )
                        .test_support(),
                ),
            )
        })
        .child(controls)
        .children(menu)
        .test_support()
        .into_any_element()
}

fn speed_label(s: f32) -> String {
    let v = format!("{s}");
    format!("{}×", v.trim_end_matches(".0"))
}

const SPEEDS: [f32; 7] = [0.25, 0.5, 0.75, 1., 1.25, 1.5, 2.];

/// The settings menu, the speed and sound track lists, or right-click.
fn media_menu(d: &MediaDoc, m: MediaMenu, t: &Tokens, cx: &mut Context<CleisApp>) -> AnyElement {
    let p = &d.player;
    let row = |id: String, ico: Option<&'static str>, label: &str, value: String| {
        menu_item(id, t, ico, label, false).child(
            div()
                .ml_auto()
                .pl(px(16.))
                .text_size(TEXT_SM)
                .text_color(t.text_faint)
                .child(value),
        )
    };
    let mut boxed = menu_box(t).relative().id("media-menu").min_w(px(230.));
    match &m {
        MediaMenu::Settings => {
            let track = d
                .info
                .audio_tracks
                .get(p.audio_track())
                .map(|n| crate::i18n::tr_dynamic(n).to_string())
                .unwrap_or_else(|| tr("None").to_owned());
            boxed = boxed
                .child(
                    row(
                        "media-set-speed".into(),
                        Some("clock"),
                        "Speed",
                        speed_label(p.speed()),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.media_menu(MediaMenu::Speed, cx)))
                    .test_support(),
                )
                .child(
                    row(
                        "media-set-subs".into(),
                        Some("captions"),
                        "Subtitles",
                        if d.cues.is_empty() {
                            tr("None").to_owned()
                        } else if d.subs_on {
                            tr("On").to_owned()
                        } else {
                            tr("Off").to_owned()
                        },
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.media_subs(cx)))
                    .test_support(),
                )
                .child(
                    row(
                        "media-set-audio".into(),
                        Some("music"),
                        "Audio track",
                        track,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.media_menu(MediaMenu::Audio, cx)))
                    .test_support(),
                )
                .child(
                    super::ctx::toggle_item("media-set-loop", t, "Loop", p.looping())
                        .on_click(cx.listener(|this, _, _, cx| this.media_loop(cx)))
                        .test_support(),
                )
                .child(
                    row(
                        "media-set-aspect".into(),
                        Some("widen"),
                        "Aspect ratio",
                        tr(match d.aspect {
                            Aspect::Original => "Original",
                            Aspect::Fill => "Fill",
                        })
                        .to_owned(),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.media_aspect(cx)))
                    .test_support(),
                );
        }
        MediaMenu::Speed => {
            for s in SPEEDS {
                boxed = boxed.child(
                    super::ctx::check_item(
                        format!("media-speed-{}", (s * 100.) as u32),
                        t,
                        &speed_label(s),
                        (p.speed() - s).abs() < 0.01,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.media_speed(s, cx)))
                    .test_support(),
                );
            }
        }
        MediaMenu::Audio => {
            for (i, name) in d.info.audio_tracks.iter().enumerate() {
                boxed = boxed.child(
                    super::ctx::check_item(
                        format!("media-track-{i}"),
                        t,
                        name,
                        p.audio_track() == i,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.media_track(i, cx)))
                    .test_support(),
                );
            }
        }
        MediaMenu::Context(_) => {
            let pos = p.position();
            boxed = boxed
                .child(
                    menu_item(
                        "media-cx-play",
                        t,
                        Some(if p.playing() { "pause" } else { "playTri" }),
                        if p.playing() { "Pause" } else { "Play" },
                        false,
                    )
                    .child(
                        div()
                            .ml_auto()
                            .pl(px(16.))
                            .text_size(TEXT_SM)
                            .text_color(t.text_faint)
                            .child(tr("Space")),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.media_toggle(cx);
                        this.media_close_menu(cx);
                    }))
                    .test_support(),
                )
                .child(
                    row(
                        "media-cx-speed".into(),
                        Some("clock"),
                        "Speed",
                        speed_label(p.speed()),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.media_menu(MediaMenu::Speed, cx)))
                    .test_support(),
                )
                .when(d.info.audio_tracks.len() > 1, |b| {
                    b.child(
                        row(
                            "media-cx-audio".into(),
                            Some("music"),
                            "Audio track",
                            String::new(),
                        )
                        .on_click(
                            cx.listener(|this, _, _, cx| this.media_menu(MediaMenu::Audio, cx)),
                        )
                        .test_support(),
                    )
                })
                .child(div().h(px(1.)).my(px(4.)).bg(t.line))
                .child(
                    menu_item("media-cx-frame", t, Some("image"), "Copy this frame", false)
                        .on_click(cx.listener(|this, _, _, cx| this.media_copy_frame(cx)))
                        .test_support(),
                )
                .child(
                    menu_item(
                        "media-cx-time",
                        t,
                        Some("copy"),
                        crate::trf!("Copy the time ({})", clock(pos)),
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.media_copy_time(cx)))
                    .test_support(),
                )
                .child(div().h(px(1.)).my(px(4.)).bg(t.line))
                .child(
                    super::ctx::toggle_item("media-cx-loop", t, "Loop", p.looping())
                        .on_click(cx.listener(|this, _, _, cx| this.media_loop(cx)))
                        .test_support(),
                )
                .child(
                    menu_item("media-cx-open", t, Some("external"), "Open with…", false)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.media_close_menu(cx);
                            if let Some(f) = this.media_doc().map(|d| d.file) {
                                this.open_with_system(f, false, cx);
                            }
                        }))
                        .test_support(),
                );
        }
    }
    let boxed = boxed.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
    match m {
        MediaMenu::Context(at) => gpui_kit::deferred(
            gpui_kit::anchored()
                .position_mode(gpui_kit::AnchoredPositionMode::Window)
                .position(at)
                .snap_to_window_with_margin(px(8.))
                .child(drop_in(boxed)),
        )
        .with_priority(10)
        .into_any_element(),
        // Settings › Speed, Audio track: the next list fades in in its place (07/12/2026).
        other => div()
            .absolute()
            .right(px(16.))
            .bottom(px(64.))
            .child(crate::ui::menu_in(
                format!("media-menu-{other:?}"),
                div().child(boxed),
            ))
            .into_any_element(),
    }
}

/// A sound file (mockup 64e): its tile, name, waveform and controls, the other sounds beside it.
fn sound_el(
    d: &MediaDoc,
    s: &crate::app::Session,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let p = &d.player;
    let playing = p.playing();
    let pos = p.position();
    let dur = d.info.duration.max(0.001);
    let frac = (pos / dur).clamp(0., 1.) as f32;
    let (title, folder) = file_of(s, d.file)
        .map(|(_, _, name)| {
            let stem = name
                .rsplit_once('.')
                .map_or(name.clone(), |(a, _)| a.to_owned());
            let folder = s
                .library
                .nodes
                .get(&d.file)
                .and_then(|n| n.meta.parent)
                .and_then(|p| s.library.nodes.get(&p))
                .map(|n| n.meta.title.clone())
                .unwrap_or_default();
            (stem, folder)
        })
        .unwrap_or_default();
    let a = d.info.audio.clone().unwrap_or_default();
    let mut meta = vec![];
    if !folder.is_empty() {
        meta.push(folder);
    }
    meta.push(d.ext.clone());
    let mut codec = a.codec.clone();
    if let Some(b) = a.bitrate {
        codec.push_str(&format!(" {} kb/s", (b + 500) / 1000));
    }
    meta.push(codec);
    meta.push(format!("{} kHz", (a.rate as f32 / 1000.).round()));
    // The waveform: bars, the part played in the accent.
    let bars = 140usize;
    let mut wave = div()
        .id("media-wave")
        .relative()
        .h(px(96.))
        .w_full()
        .flex()
        .items_center()
        .gap(px(2.))
        .cursor_pointer()
        .child(remember("wave"));
    let peaks = d.peaks.clone().unwrap_or_default();
    for i in 0..bars {
        let v = if peaks.is_empty() {
            0.08
        } else {
            let a = i * peaks.len() / bars;
            let b = ((i + 1) * peaks.len() / bars).max(a + 1);
            peaks[a..b.min(peaks.len())]
                .iter()
                .copied()
                .fold(0f32, f32::max)
                .max(0.04)
        };
        let played = (i as f32 + 0.5) / bars as f32 <= frac;
        wave = wave.child(div().flex_1().h(px(96. * v)).rounded_full().bg(if played {
            t.primary
        } else {
            t.line_strong
        }));
    }
    let wave = wave
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(gpui_kit::relative(frac))
                .w(px(2.))
                .bg(t.text),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &gpui_kit::MouseDownEvent, _, cx| {
                if let Some(f) = fraction("wave", ev.position) {
                    this.media_seek_to(f, cx);
                }
            }),
        )
        .on_drag(BarDrag("wave"), |_, _, _, cx| {
            cx.new(|_| super::dnd::NoGhost)
        })
        .on_drag_move::<BarDrag>(cx.listener(
            |this, ev: &gpui_kit::DragMoveEvent<BarDrag>, _, cx| {
                if ev.drag(cx).0 == "wave"
                    && let Some(f) = fraction("wave", ev.event.position)
                {
                    this.media_seek_to(f, cx);
                }
            },
        ))
        .test_support();
    let btn = |id: &str, ico: &'static str, tip_text: &'static str, on: bool| {
        div()
            .id(SharedString::from(id.to_owned()))
            .size(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(RADIUS_SM)
            .cursor_pointer()
            .when(on, |d| d.bg(t.accent_soft))
            .hover(|d| d.bg(t.surface_hover))
            .child(icon(
                ico,
                16.,
                if on { t.accent_text } else { t.text_muted },
            ))
            .tooltip(tip(tr(tip_text)))
    };
    let vol = if p.muted() { 0. } else { p.volume() };
    let controls = div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(
            btn("media-prev", "skipB", "Previous file", false)
                .on_click(cx.listener(|this, _, _, cx| this.viewer_step(-1, cx)))
                .test_support(),
        )
        .child(
            div()
                .id("media-play")
                .size(px(44.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(t.primary)
                .cursor_pointer()
                .child(icon(
                    if playing { "pause" } else { "playTri" },
                    18.,
                    gpui_kit::white(),
                ))
                .tooltip(tip(tr("Play or pause (Space)")))
                .on_click(cx.listener(|this, _, _, cx| this.media_toggle(cx)))
                .test_support(),
        )
        .child(
            btn("media-next", "skipF", "Next file", false)
                .on_click(cx.listener(|this, _, _, cx| this.viewer_step(1, cx)))
                .test_support(),
        )
        .child(
            btn("media-loop", "repeat", "Loop", p.looping())
                .on_click(cx.listener(|this, _, _, cx| this.media_loop(cx)))
                .test_support(),
        )
        .child(
            div()
                .relative()
                .child(
                    div()
                        .id("media-speed")
                        .px(px(7.))
                        .py(px(2.))
                        .rounded(RADIUS_SM)
                        .bg(t.surface_hover)
                        .text_size(TEXT_XS)
                        .cursor_pointer()
                        .child(speed_label(p.speed()))
                        .tooltip(tip(tr("Speed")))
                        .on_click(
                            cx.listener(|this, _, _, cx| this.media_menu(MediaMenu::Speed, cx)),
                        )
                        .test_support(),
                )
                .when(d.menu == Some(MediaMenu::Speed), |e| {
                    e.child(div().absolute().top(px(26.)).left_0().child(media_menu(
                        d,
                        MediaMenu::Speed,
                        t,
                        cx,
                    )))
                }),
        )
        .child(
            btn(
                "media-mute",
                if vol == 0. { "mute" } else { "volume" },
                "Mute (M)",
                false,
            )
            .on_click(cx.listener(|this, _, _, cx| this.media_mute(cx)))
            .test_support(),
        )
        .child(
            div()
                .id("media-volume")
                .w(px(90.))
                .h(px(14.))
                .relative()
                .flex()
                .items_center()
                .cursor_pointer()
                .child(remember("volume"))
                .child(
                    div()
                        .w_full()
                        .h(px(3.))
                        .rounded_full()
                        .bg(t.line_strong)
                        .child(
                            div()
                                .h_full()
                                .rounded_full()
                                .bg(t.text)
                                .w(gpui_kit::relative(vol)),
                        ),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, ev: &gpui_kit::MouseDownEvent, _, cx| {
                        if let Some(f) = fraction("volume", ev.position) {
                            this.media_volume(f, cx);
                        }
                    }),
                )
                .on_drag(BarDrag("volume"), |_, _, _, cx| {
                    cx.new(|_| super::dnd::NoGhost)
                })
                .on_drag_move::<BarDrag>(cx.listener(
                    |this, ev: &gpui_kit::DragMoveEvent<BarDrag>, _, cx| {
                        if ev.drag(cx).0 == "volume"
                            && let Some(f) = fraction("volume", ev.event.position)
                        {
                            this.media_volume(f, cx);
                        }
                    },
                ))
                .test_support(),
        );
    // The other sounds of the folder.
    let mut list = div()
        .id("media-list")
        .flex()
        .flex_col()
        .rounded(RADIUS_MD)
        .border_1()
        .border_color(t.line)
        .overflow_hidden();
    let others: Vec<PageId> = siblings(s, d.file)
        .into_iter()
        .filter(|f| {
            file_of(s, *f).is_some_and(|(_, i, _)| {
                cleis_core::library::FileType::of(&i.ext) == cleis_core::library::FileType::Audio
            })
        })
        .collect();
    for (k, f) in others.iter().enumerate() {
        let Some((_, info, name)) = file_of(s, *f) else {
            continue;
        };
        let cur = *f == d.file;
        let length = if cur {
            Some(d.info.duration)
        } else {
            s.library.files.lengths.get(f).copied()
        };
        let f2 = *f;
        let _ = info;
        list = list.child(
            div()
                .id(SharedString::from(format!("media-row-{k}")))
                .h(px(40.))
                .px(px(14.))
                .flex()
                .items_center()
                .gap(px(10.))
                .when(k > 0, |e| e.border_t_1().border_color(t.line))
                .when(cur, |e| e.bg(t.surface_active))
                .cursor_pointer()
                .hover(|e| e.bg(t.surface_hover))
                .child(icon(
                    if cur && playing { "pause" } else { "music" },
                    14.,
                    t.text_muted,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .when(cur, |e| e.font_weight(W_MEDIUM))
                        .child(name),
                )
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(t.text_faint)
                        .font_family(SharedString::from("monospace"))
                        .child(length.map(clock).unwrap_or_default()),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if cur {
                        this.media_toggle(cx);
                    } else {
                        this.open_file(f2, cx);
                    }
                }))
                .test_support(),
        );
    }
    div()
        .id("media-sound")
        .absolute()
        .inset_0()
        .overflow_y_scroll()
        .p(px(40.))
        .flex()
        .flex_col()
        .gap(px(28.))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex()
                .gap(px(30.))
                .child(
                    div()
                        .size(px(180.))
                        .flex_none()
                        .rounded(RADIUS_LG)
                        .bg(gpui_kit::linear_gradient(
                            135.,
                            // Audit of 09/12 (point 23): the accent's, not colours of its own.
                            gpui_kit::linear_color_stop(t.primary, 0.),
                            gpui_kit::linear_color_stop(t.primary.opacity(0.55), 1.),
                        ))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon("mic", 44., gpui_kit::white())),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(
                            div()
                                .text_size(px(22.))
                                .font_weight(W_STRONG)
                                .truncate()
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(TEXT_SM)
                                .text_color(t.text_muted)
                                .child(meta.join(" · ")),
                        )
                        .child(div().mt(px(8.)).child(wave))
                        .child(
                            div()
                                .flex()
                                .justify_between()
                                .text_size(TEXT_SM)
                                .text_color(t.text_muted)
                                .font_family(SharedString::from("monospace"))
                                .child(div().id("media-time").child(clock(pos)).test_support())
                                .child(clock(dur)),
                        )
                        .child(div().mt(px(4.)).child(controls)),
                ),
        )
        .when(others.len() > 1, |e| {
            e.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(
                        div()
                            .text_size(TEXT_SM)
                            .text_color(t.text_muted)
                            .child(tr("In this folder")),
                    )
                    .child(list.test_support()),
            )
        })
        .test_support()
        .into_any_element()
}

/// The small player of the status bar (a sound playing after the viewer closed).
pub fn mini(s: &crate::app::Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<AnyElement> {
    let d = s.library.files.playing.as_ref()?;
    let name = file_of(s, d.file).map(|(_, _, n)| n).unwrap_or_default();
    let playing = d.player.playing();
    let file = d.file;
    // It fades in when the viewer closes over a sound playing (07/12/2026).
    Some(
        crate::ui::fade_in(
            &format!("media-mini-{}", d.file),
            div().child(
                div()
                    .id("media-mini")
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .mr(px(16.))
                    .child(
                        div()
                            .id("mini-play")
                            .cursor_pointer()
                            .child(icon(if playing { "pause" } else { "playTri" }, 12., t.text))
                            .on_click(cx.listener(|this, _, _, cx| this.media_toggle(cx)))
                            .test_support(),
                    )
                    .child(
                        div()
                            .id("mini-open")
                            .max_w(px(260.))
                            .truncate()
                            .cursor_pointer()
                            .text_color(t.text)
                            .child(format!("{name} · {}", clock(d.player.position())))
                            .on_click(cx.listener(move |this, _, _, cx| this.open_file(file, cx)))
                            .test_support(),
                    )
                    .child(
                        div()
                            .id("mini-next")
                            .cursor_pointer()
                            .child(icon("skipF", 12., t.text_muted))
                            .on_click(cx.listener(|this, _, _, cx| this.mini_next(cx)))
                            .test_support(),
                    )
                    .child(
                        div()
                            .id("mini-close")
                            .cursor_pointer()
                            .child(icon("x", 12., t.text_muted))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(s) = this.session() {
                                    s.library.files.playing = None;
                                }
                                cx.notify();
                            }))
                            .test_support(),
                    )
                    .test_support(),
            ),
        )
        .into_any_element(),
    )
}

impl CleisApp {
    /// The video or sound shown, or else the sound playing in the background.
    pub fn media_doc(&mut self) -> Option<&mut MediaDoc> {
        let s = self.session()?;
        let files = &mut s.library.files;
        if let Some(v) = files.viewer.as_mut()
            && let Content::Media(d) = &mut v.content
        {
            return Some(d);
        }
        files.playing.as_deref_mut()
    }

    /// Each drawing: the picture due, the next drawing asked for while it plays, the keyboard.
    pub fn ensure_media(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut to_drop = vec![];
        let mut busy = false;
        let Some(s) = self.session() else { return };
        let main_focus = s.main_focus.clone();
        let files = &mut s.library.files;
        let shown = files.viewer.as_mut().and_then(|v| match &mut v.content {
            Content::Media(d) => Some(d.as_mut()),
            _ => None,
        });
        let behind = files.playing.as_ref().is_some_and(|d| d.player.playing());
        for d in shown.into_iter() {
            if !d.focused {
                window.focus(&main_focus, cx);
                d.focused = true;
            }
            let (frame, new) = d.player.frame();
            if new && let Some(f) = frame {
                let img = image::RgbaImage::from_raw(f.width, f.height, f.bgra.clone());
                if let Some(img) = img {
                    let r = Arc::new(RenderImage::new(vec![image::Frame::new(img)]));
                    if let Some(old) = d.image.replace(r) {
                        to_drop.push(old);
                    }
                }
            }
            if d.player.playing() {
                busy = true;
            }
        }
        // The status bar's player: its time redrawn twice a second, not at each frame.
        if behind && !files.ticking {
            files.ticking = true;
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(500))
                    .await;
                this.update(cx, |this, cx| {
                    if let Some(s) = this.session() {
                        s.library.files.ticking = false;
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        for old in to_drop {
            let _ = window.drop_image(old);
        }
        if busy {
            window.request_animation_frame();
        }
        self.read_lengths(cx);
    }

    /// The lengths of the other sounds of a sound's folder (read once, away from the screen).
    fn read_lengths(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(file) = s
            .library
            .files
            .viewer
            .as_ref()
            .and_then(|v| match &v.content {
                Content::Media(d) if d.info.video.is_none() => Some(d.file),
                _ => None,
            })
        else {
            return;
        };
        let todo: Vec<PageId> = siblings(s, file)
            .into_iter()
            .filter(|f| {
                *f != file
                    && !s.library.files.lengths.contains_key(f)
                    && file_of(s, *f).is_some_and(|(_, i, _)| {
                        cleis_core::library::FileType::of(&i.ext)
                            == cleis_core::library::FileType::Audio
                            && i.size <= 64 << 20
                    })
            })
            .collect();
        for f in todo {
            s.library.files.lengths.insert(f, 0.);
            let Ok(sealed) = super::lib_files::sealed_of(s, f) else {
                continue;
            };
            let ext = file_of(s, f).map(|(_, i, _)| i.ext).unwrap_or_default();
            let task = cx.background_spawn(async move {
                let bytes = super::lib_files::open_sealed(sealed).ok()?;
                cleis_media::probe(&Arc::new(bytes), &ext)
                    .ok()
                    .map(|i| i.duration)
            });
            cx.spawn(async move |this, cx| {
                if let Some(d) = task.await {
                    this.update(cx, |this, cx| {
                        if let Some(s) = this.session() {
                            s.library.files.lengths.insert(f, d);
                        }
                        cx.notify();
                    })
                    .ok();
                }
            })
            .detach();
        }
    }

    /// Once a media file is shown: its waveform (a sound) or its subtitles (a video).
    pub fn media_opened(&mut self, cx: &mut Context<Self>) {
        self.media_demo(cx);
        let Some(d) = self.media_doc() else { return };
        let (bytes, ext, video, file) = (
            d.bytes.clone(),
            d.ext.clone(),
            d.info.video.is_some(),
            d.file,
        );
        if !video {
            let task =
                cx.background_spawn(async move { cleis_media::peaks(&bytes, &ext, 600).ok() });
            cx.spawn(async move |this, cx| {
                let p = task.await;
                this.update(cx, |this, cx| {
                    if let Some(d) = this.media_doc().filter(|d| d.file == file) {
                        d.peaks = p;
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
            return;
        }
        // Subtitles: a .srt or .vtt of the same name in the folder.
        let Some(s) = self.session() else { return };
        let Some((_, _, name)) = file_of(s, file) else {
            return;
        };
        let stem = name
            .rsplit_once('.')
            .map_or(name.clone(), |(a, _)| a.to_owned());
        let sub = siblings(s, file).into_iter().find(|f| {
            file_of(s, *f).is_some_and(|(_, i, n)| {
                matches!(i.ext.as_str(), "srt" | "vtt")
                    && n.rsplit_once('.').is_some_and(|(a, _)| a == stem)
            })
        });
        let Some(sub) = sub else { return };
        let Ok(sealed) = super::lib_files::sealed_of(s, sub) else {
            return;
        };
        let task = cx.background_spawn(async move {
            let b = super::lib_files::open_sealed(sealed).ok()?;
            Some(cleis_media::subtitles::parse(&String::from_utf8_lossy(&b)))
        });
        cx.spawn(async move |this, cx| {
            if let Some(cues) = task.await {
                this.update(cx, |this, cx| {
                    if let Some(d) = this.media_doc().filter(|d| d.file == file) {
                        d.cues = cues;
                    }
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    /// Demo (captures): the state each `--lib viewer-…` asks for.
    fn media_demo(&mut self, cx: &mut Context<Self>) {
        let Some(what) = self
            .session()
            .and_then(|s| s.library.files.media_demo.take())
        else {
            return;
        };
        let what = what.as_str();
        let Some(d) = self.media_doc() else { return };
        let p = d.player.clone();
        match what {
            "viewer-audio" | "media-mini" => {
                p.seek(2.6);
                p.set_speed(1.);
            }
            _ => p.seek(1.4),
        }
        match what {
            "viewer-video-menu" => d.menu = Some(MediaMenu::Settings),
            "viewer-video-ctx" => {
                d.menu = Some(MediaMenu::Context(gpui_kit::point(px(620.), px(330.))))
            }
            "viewer-video-bare" => d.moved = Instant::now() - Duration::from_secs(10),
            _ => {}
        }
        if what == "viewer-video-bare" || what == "media-mini" {
            p.play();
        }
        if what == "media-mini" {
            self.close_viewer(cx);
        }
        cx.notify();
    }

    pub fn media_toggle(&mut self, cx: &mut Context<Self>) {
        if let Some(d) = self.media_doc() {
            d.player.toggle();
            d.moved = Instant::now();
        }
        cx.notify();
    }

    pub fn media_seek_to(&mut self, frac: f32, cx: &mut Context<Self>) {
        if let Some(d) = self.media_doc() {
            let t = frac as f64 * d.info.duration;
            d.player.seek(t);
            d.moved = Instant::now();
        }
        cx.notify();
    }

    pub fn media_seek_by(&mut self, dt: f64, cx: &mut Context<Self>) {
        if let Some(d) = self.media_doc() {
            let t = d.player.position() + dt;
            d.player.seek(t);
            d.moved = Instant::now();
        }
        cx.notify();
    }

    pub fn media_volume(&mut self, v: f32, cx: &mut Context<Self>) {
        if let Some(d) = self.media_doc() {
            d.player.set_volume(v);
        }
        cx.notify();
    }

    pub fn media_mute(&mut self, cx: &mut Context<Self>) {
        if let Some(d) = self.media_doc() {
            let m = !d.player.muted();
            d.player.set_muted(m);
        }
        cx.notify();
    }

    pub fn media_speed(&mut self, s: f32, cx: &mut Context<Self>) {
        if let Some(d) = self.media_doc() {
            d.player.set_speed(s);
            d.menu = None;
        }
        cx.notify();
    }

    pub fn media_track(&mut self, i: usize, cx: &mut Context<Self>) {
        if let Some(d) = self.media_doc() {
            d.player.set_audio_track(i);
            d.menu = None;
        }
        cx.notify();
    }

    pub fn media_loop(&mut self, cx: &mut Context<Self>) {
        if let Some(d) = self.media_doc() {
            let on = !d.player.looping();
            d.player.set_loop(on);
        }
        cx.notify();
    }

    pub fn media_subs(&mut self, cx: &mut Context<Self>) {
        if let Some(d) = self.media_doc() {
            d.subs_on = !d.subs_on;
        }
        cx.notify();
    }

    pub fn media_aspect(&mut self, cx: &mut Context<Self>) {
        if let Some(d) = self.media_doc() {
            d.aspect = match d.aspect {
                Aspect::Original => Aspect::Fill,
                Aspect::Fill => Aspect::Original,
            };
        }
        cx.notify();
    }

    pub fn media_menu(&mut self, m: MediaMenu, cx: &mut Context<Self>) {
        if let Some(d) = self.media_doc() {
            d.menu = if d.menu.as_ref() == Some(&m) {
                None
            } else {
                Some(m)
            };
            d.moved = Instant::now();
        }
        cx.notify();
    }

    pub fn media_close_menu(&mut self, cx: &mut Context<Self>) {
        if let Some(d) = self.media_doc() {
            d.menu = None;
        }
        cx.notify();
    }

    pub fn media_full(&mut self, cx: &mut Context<Self>) {
        if let Some(v) = self.session().and_then(|s| s.library.files.viewer.as_mut()) {
            v.full = !v.full;
        }
        cx.notify();
    }

    /// The picture shown, copied as an image.
    pub fn media_copy_frame(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.media_doc() else { return };
        d.menu = None;
        let (frame, _) = d.player.frame();
        let Some(f) = frame else { return };
        let mut rgba = f.bgra.clone();
        for px in rgba.chunks_mut(4) {
            px.swap(0, 2);
        }
        let mut png = vec![];
        let ok = image::RgbaImage::from_raw(f.width, f.height, rgba)
            .map(|img| {
                img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
                    .is_ok()
            })
            .unwrap_or(false);
        if ok {
            let img = gpui_kit::Image::from_bytes(gpui_kit::ImageFormat::Png, png);
            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_image(&img));
            if let Some(s) = self.session() {
                s.toast = Some(tr("Frame copied").into());
            }
        }
        cx.notify();
    }

    pub fn media_copy_time(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.media_doc() else { return };
        d.menu = None;
        let t = clock(d.player.position());
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(t));
        cx.notify();
    }

    /// The keys of the player (mockup 64d): Space, ← →, ↑ ↓, F, M, J K L, comma and period.
    pub fn media_key(&mut self, key: &str, _shift: bool, cx: &mut Context<Self>) -> bool {
        let Some(d) = self.media_doc() else {
            return false;
        };
        d.moved = Instant::now();
        let p = d.player.clone();
        match key {
            "space" | "k" => p.toggle(),
            "left" => p.seek(p.position() - 5.),
            "right" => p.seek(p.position() + 5.),
            "j" => p.seek(p.position() - 10.),
            "l" => p.seek(p.position() + 10.),
            "up" => p.set_volume(p.volume() + 0.1),
            "down" => p.set_volume(p.volume() - 0.1),
            "m" => p.set_muted(!p.muted()),
            "," => p.step(-1),
            "." => p.step(1),
            "f" => {
                self.media_full(cx);
                return true;
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    /// The small player's next: the next sound of its folder.
    pub fn mini_next(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(cur) = s.library.files.playing.as_ref().map(|d| d.file) else {
            return;
        };
        let all = siblings(s, cur);
        let next = all
            .iter()
            .skip_while(|f| **f != cur)
            .skip(1)
            .find(|f| {
                file_of(s, **f).is_some_and(|(_, i, _)| {
                    cleis_core::library::FileType::of(&i.ext)
                        == cleis_core::library::FileType::Audio
                })
            })
            .copied();
        s.library.files.playing = None;
        if let Some(n) = next {
            self.open_file(n, cx);
        }
        cx.notify();
    }
}
