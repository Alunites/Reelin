//! Files of the Library (lot 4, D-157): uploaded from the computer (Upload files…, a drop on the
//! sidebar or a page, "/" › File), kept sealed in the vault in pieces of 4 MiB, listed in their
//! folder with a preview, shown in a page (their preview or one line), opened in the viewer
//! (images, PDF, spreadsheets, documents, text) or with the computer's own app (video, sound,
//! presentations; 3D models in Obview 3D).

use super::library::{Node, children, me, save, title_of};
use crate::app::{CleisApp, Session};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::library::{
    Block, BlockKind, CHUNK, FileInfo, FileType, FolderView, NodeKind, PageDoc, Place, Protection,
    Target,
};
use cleis_core::{PageId, SpaceId};
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, MouseButton, SharedString, div, px};
use sha2::Digest;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The largest file shown in the viewer from memory; a bigger one opens with the computer's app.
const VIEW_MAX: u64 = 256 << 20;
/// The largest image or PDF read for a preview in a list or a page.
const THUMB_MAX: u64 = 40 << 20;
/// Pages of a PDF drawn in the viewer.
const PDF_PAGES: usize = 300;
/// Rows and columns of a spreadsheet shown.
const SHEET_ROWS: usize = 2000;
const SHEET_COLS: usize = 60;
/// Text shown.
const TEXT_MAX: usize = 2 << 20;

/// A file being uploaded: its name, the bytes done, its size.
#[derive(Clone)]
pub struct Upload {
    pub name: String,
    pub done: u64,
    pub total: u64,
}

/// What the viewer shows.
pub enum Content {
    Loading,
    Image(Arc<gpui_kit::Image>),
    /// The pages drawn so far, and how many the file has.
    Pdf(Vec<Arc<gpui_kit::Image>>, usize),
    Text(String),
    /// Each sheet: its name, its rows.
    Sheet(Vec<(String, Vec<Vec<String>>)>),
    /// A Word document (.docx), read and edited (mockup 64g).
    Word(Box<super::word_view::WordDoc>),
    /// A PowerPoint deck (.pptx), read, edited and presented (mockup 64h).
    Slides(Box<super::slide_view::DeckDoc>),
    /// A video or a sound, played by Cleis (mockups 64d, 64e).
    Media(Box<super::media_view::MediaDoc>),
    /// Shown by the computer's own app (video, sound, presentations, 3D…).
    System,
    /// A PDF's text, read after its pages: kept beside them (never shown as such).
    PdfText(Vec<crate::pdf_text::PageText>),
    Error(String),
}

pub struct Viewer {
    pub file: PageId,
    pub content: Content,
    pub sheet: usize,
    /// The whole window (03/12/2026: a window over the page by default, ⤢ for the whole).
    pub full: bool,
    /// The zoom chosen (1 = the file's own size); None: fitted to the view.
    pub zoom: Option<f32>,
    /// A picture moved from the centre of its window (pixels), by dragging it once zoomed.
    pub pan: (f32, f32),
    /// A drag under way: where the pointer and the picture were when it started.
    pub drag: Option<((f32, f32), (f32, f32))>,
    /// A picture turned by quarter turns (mockup 59k; the view only, not the file).
    pub turned: u8,
    /// A text or CSV being edited (mockups 59k2, 59k3).
    pub edit: Option<FileEdit>,
    /// A text's code shown rather than its rendering (mockup 64a; always for plain code).
    pub code_view: bool,
    /// The code view's box (mockup 64b), made at the next drawing.
    pub code: Option<gpui_kit::Entity<gpui_kit::component::input::EditorState>>,
    /// The language and layout shown in the code view's bar.
    pub facts: Option<super::code_view::Facts>,
    /// Code, Split or Preview while editing a rendered text (mockup 64c).
    pub split: super::code_view::Split,
    /// An SVG's text, read when Code is chosen.
    pub source: Option<String>,
    /// A PDF's text, its selection and Find (mockup 64f).
    pub pdf: super::pdf_view::PdfUi,
    /// A Word document's Read / Edit, the paragraph typed in (mockup 64g).
    pub word: super::word_view::WordUi,
    /// A deck's slide shown, Edit, the text typed in, Present (mockup 64h).
    pub deck: super::slide_view::DeckUi,
}

impl Viewer {
    pub fn new(file: PageId, content: Content, full: bool, ext: &str) -> Self {
        Viewer {
            file,
            content,
            sheet: 0,
            full,
            zoom: None,
            pan: (0., 0.),
            drag: None,
            turned: 0,
            edit: None,
            code_view: !cleis_core::code::renders(ext),
            code: None,
            facts: None,
            split: Default::default(),
            source: None,
            pdf: Default::default(),
            word: Default::default(),
            deck: Default::default(),
        }
    }
}

/// The viewer's window being resized: the pointer and the size at the start, which edges move
/// (right, bottom).
pub type Sizing = ((f32, f32), (f32, f32), (bool, bool));

/// What an edited file holds while it is edited.
pub enum FileEdit {
    Text(gpui_kit::Entity<gpui_kit::component::input::EditorState>),
    /// A CSV's cells, its separator.
    Csv(
        Vec<Vec<gpui_kit::Entity<gpui_kit::component::input::InputState>>>,
        char,
    ),
}

/// A picture's own size in pixels, read from its header.
pub fn size_of(img: &gpui_kit::Image) -> Option<(f32, f32)> {
    let (w, h) = image::ImageReader::new(std::io::Cursor::new(img.bytes()))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()?;
    (w > 0 && h > 0).then_some((w as f32, h as f32))
}

/// The viewer's zoom slider being dragged.
#[derive(Clone)]
pub struct ZoomDrag;

/// The viewer's window edge being dragged (07/12/2026: a GPUI drag, so letting go anywhere ends
/// it, even over the window, which covers the veil).
#[derive(Clone)]
pub struct SizeDrag;

/// The slider's range (03/12/2026): 10 % to 400 %.
pub const ZOOM_MIN: f32 = 0.1;
pub const ZOOM_MAX: f32 = 4.;
const ZOOM_TRACK: f32 = 120.;

/// A file's preview in a list or a page: its picture once read.
#[derive(Clone)]
pub enum Thumb {
    Loading,
    /// The preview and its width over its height (the block is drawn to it, 03/12/2026).
    Image(Arc<gpui_kit::Image>, Option<f32>),
    None,
}

/// A number that eases to where it is sent (`go`) in `ms`, read at each drawing (07/12/2026:
/// things whose size the layout needs while they move, as the viewer's strip).
#[derive(Clone, Copy, Debug)]
pub struct Glide {
    from: f32,
    to: f32,
    at: Option<std::time::Instant>,
    ms: f32,
}

impl Glide {
    pub const fn still(v: f32) -> Self {
        Self {
            from: v,
            to: v,
            at: None,
            ms: 0.,
        }
    }

    pub fn value(&self) -> f32 {
        let Some(at) = self.at else { return self.to };
        let p = (at.elapsed().as_secs_f32() * 1000. / self.ms.max(1.)).min(1.);
        let e = 1. - (1. - p).powi(5);
        self.from + (self.to - self.from) * e
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn moving(&self) -> bool {
        self.at
            .is_some_and(|at| at.elapsed().as_secs_f32() * 1000. < self.ms)
    }

    /// From where it is now to `to`; `ms` 0: at once.
    pub fn go(&mut self, to: f32, ms: f32) {
        if (self.to - to).abs() < f32::EPSILON {
            return;
        }
        self.from = self.value();
        self.to = to;
        self.at = (ms > 0.).then(std::time::Instant::now);
        self.ms = ms;
    }
}

/// The strip of files under the viewer (07/12/2026): docked (`shown`, from the preference),
/// or peeked at over the file while it is hidden; the arrow that calls it back.
pub struct StripUi {
    pub shown: Glide,
    pub peek: Glide,
    pub arrow: Glide,
    pub over_zone: bool,
    pub over_strip: bool,
    pub zone_since: Option<std::time::Instant>,
    /// The file the strip was last scrolled to, and its scroll.
    pub centred: Option<PageId>,
    pub scroll: gpui_kit::ScrollHandle,
    pub slide: Glide,
    /// Read from the preference at the first drawing.
    pub ready: bool,
}

impl Default for StripUi {
    fn default() -> Self {
        Self {
            shown: Glide::still(1.),
            peek: Glide::still(0.),
            arrow: Glide::still(0.),
            over_zone: false,
            over_strip: false,
            zone_since: None,
            centred: None,
            scroll: gpui_kit::ScrollHandle::new(),
            slide: Glide::still(0.),
            ready: false,
        }
    }
}

impl StripUi {
    pub fn moving(&self) -> bool {
        self.shown.moving() || self.peek.moving() || self.arrow.moving() || self.slide.moving()
    }
}

/// Texts read for previews in pages, by (file, its hash).
pub type PreviewTexts = HashMap<(PageId, String), Option<Arc<String>>>;

/// The Library's files: uploads under way, the viewer, the file chosen in a folder, previews,
/// copies opened with the computer's apps (erased when Cleis locks).
/// Where each HTML preview window of a page was drawn (block id → file, bounds).
pub type InlinePlaces =
    std::rc::Rc<std::cell::RefCell<HashMap<String, (PageId, gpui_kit::Bounds<gpui_kit::Pixels>)>>>;

#[derive(Default)]
pub struct Files {
    /// An image of a page being made wider or narrower (its block, the width shown).
    pub resizing: Option<(String, f32)>,
    /// The viewer's window being resized (mockup 59k): the pointer and the size at the start,
    /// which edges move (right, bottom).
    pub sizing: Option<Sizing>,
    /// The pointer moved since the edge was pressed (the drag started).
    pub sizing_moved: bool,
    /// Demo (`--lib viewer-edit-md`): edit the text once it is read.
    pub edit_when_read: bool,
    /// Demo: the deck presented once read.
    pub present_when_read: bool,
    /// Demo: what the player shows once read (`viewer-video-menu`, `viewer-audio`…).
    pub media_demo: Option<String>,
    /// When a resize ended: the click that ends it must not close the viewer.
    pub sized_at: Option<std::time::Instant>,
    /// A picture of a page dragged sideways (mockup 59l): its block, the place it would take.
    pub placing: Option<(String, char)>,
    /// Files from the computer dragged over a page: the block they would land by (`page`,
    /// `block`, above it).
    pub drop_at: Option<(PageId, String, bool)>,
    pub uploads: Vec<Upload>,
    pub viewer: Option<Viewer>,
    /// A sound playing after its viewer closed (the status bar's small player, mockup 64e).
    pub playing: Option<Box<super::media_view::MediaDoc>>,
    /// The lengths of sound files read for the list of a folder (seconds), this session.
    pub lengths: std::collections::HashMap<PageId, f64>,
    /// The small player's next redraw is asked for.
    pub ticking: bool,
    /// The side the file shown came from: 1 after the one before it, -1 before it, 0 opened.
    pub came: f32,
    /// Where each folder put in a page is scrolled (its block's id).
    pub folder_scrolls:
        std::cell::RefCell<std::collections::HashMap<String, gpui_kit::ScrollHandle>>,
    /// The strip of files under the viewer: shown or hidden, peeked at, scrolled (07/12/2026).
    pub strip: std::cell::RefCell<StripUi>,
    /// The viewer just closed, fading out since then.
    pub closing: Option<(Viewer, std::time::Instant)>,
    /// 07/12/2026: an HTML page shown by the system's web view, over the viewer's body.
    pub web: Option<super::code_view::WebPage>,
    /// The file whose web view a task is making (D-219: never inside the drawing).
    pub web_making: Option<PageId>,
    /// Where the web page's part of the viewer was last drawn, and whether it was drawn.
    pub web_place: std::rc::Rc<std::cell::Cell<Option<gpui_kit::Bounds<gpui_kit::Pixels>>>>,
    pub web_drawn: std::cell::Cell<bool>,
    /// The web view could not be made: Cleis' own rendering for the rest of the session.
    pub web_failed: std::cell::Cell<bool>,
    /// 14/12/2026: HTML files shown in a page by the system's web view, scripts included (the
    /// user's choice over a picture): one per preview window (its block's id).
    pub inline_webs: HashMap<String, super::code_view::WebPage>,
    /// The preview windows whose web view a task is making (never inside the drawing, D-222).
    pub inline_making: std::collections::HashSet<String>,
    /// The HTML preview windows drawn last: block id → (file, where its page part was drawn).
    pub inline_places: InlinePlaces,
    pub selected: Option<PageId>,
    pub thumbs: std::cell::RefCell<HashMap<(PageId, String), Thumb>>,
    /// Previews being read: a few at a time, so a folder of photos never holds the interface.
    pub thumbs_busy: std::cell::Cell<usize>,
    /// 07/12/2026: the texts of Markdown and HTML files shown as a preview in a page (read
    /// once each, `None` when it could not be read).
    pub texts: std::cell::RefCell<PreviewTexts>,
    /// Mockup 75d: the pictures drawn from the files' start (code, tables, Word, slides, sounds).
    pub glances: std::cell::RefCell<super::lib_glance::Glances>,
    /// A preview's edge being dragged: where the pointer and the size were at its start.
    pub resize_from: Option<(f32, f32)>,
    /// A preview made taller or shorter (its block, the height shown).
    pub resizing_h: Option<(String, f32)>,
    pub temp: Vec<PathBuf>,
    /// A media folder shown in a page (D-159): the folder under it being browsed there (block
    /// id → folder), without leaving the page.
    pub browsing: HashMap<String, PageId>,
}

// ---------- reading and writing ----------

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A file's node: its space, its description, its name.
pub fn file_of(s: &Session, id: PageId) -> Option<(SpaceId, FileInfo, String)> {
    let n = s.library.nodes.get(&id)?;
    let f = n.meta.file.clone()?;
    Some((n.space, f, n.meta.title.clone()))
}

/// A file's type.
pub fn type_of(s: &Session, id: PageId) -> FileType {
    file_of(s, id).map_or(FileType::Other, |(_, f, _)| FileType::of(&f.ext))
}

/// A file's pieces as kept in the vault, with the keys that open them: read here (the vault is
/// on this thread), opened and checked elsewhere (`open_sealed`).
pub struct Sealed {
    id: PageId,
    hash: String,
    size: u64,
    parts: Vec<(u32, SpaceId, Vec<u8>)>,
    keys: HashMap<SpaceId, cleis_store::BlobKey>,
}

pub fn sealed_of(s: &Session, id: PageId) -> Result<Sealed, String> {
    let (_, info, _) = file_of(s, id).ok_or_else(|| tr("This file is gone").to_owned())?;
    let mut keys: HashMap<SpaceId, cleis_store::BlobKey> = HashMap::new();
    let mut parts = Vec::with_capacity(info.chunks as usize);
    for n in 0..info.chunks.max(1) {
        let (space, sealed) = s
            .vault
            .sealed_blob(id, n)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| tr("This file has not fully arrived yet").to_owned())?;
        if let std::collections::hash_map::Entry::Vacant(e) = keys.entry(space) {
            e.insert(s.vault.blob_key(space).map_err(|e| e.to_string())?);
        }
        parts.push((n, space, sealed));
    }
    Ok(Sealed {
        id,
        hash: info.hash,
        size: info.size,
        parts,
        keys,
    })
}

/// The pieces opened, joined and checked against the file's SHA-256 (any thread).
pub fn open_sealed(f: Sealed) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(f.size as usize);
    for (n, space, sealed) in &f.parts {
        let plain = f.keys[space]
            .open(f.id, *n, sealed)
            .map_err(|e| e.to_string())?;
        out.extend_from_slice(&plain);
    }
    if hex(&sha2::Sha256::digest(&out)) != f.hash {
        return Err(tr("This file is damaged (its content does not match)").to_owned());
    }
    Ok(out)
}

/// A file's content, read and checked, on this thread (small files: previews, a copy saved).
pub fn read_plain(s: &Session, id: PageId) -> Result<Vec<u8>, String> {
    open_sealed(sealed_of(s, id)?)
}

/// A file's content kept whole, in sealed pieces, on this thread (the demo, a small file).
pub fn store_file(
    s: &Session,
    space: SpaceId,
    id: PageId,
    name: &str,
    bytes: &[u8],
) -> Result<FileInfo, String> {
    let key = s.vault.blob_key(space).map_err(|e| e.to_string())?;
    let pieces: Vec<&[u8]> = if bytes.is_empty() {
        vec![&[]]
    } else {
        bytes.chunks(CHUNK).collect()
    };
    for (n, p) in pieces.iter().enumerate() {
        let sealed = key.seal(id, n as u32, p).map_err(|e| e.to_string())?;
        s.vault
            .put_sealed_blob(space, id, n as u32, &sealed)
            .map_err(|e| e.to_string())?;
    }
    Ok(FileInfo {
        size: bytes.len() as u64,
        ext: ext_of(name),
        hash: hex(&sha2::Sha256::digest(bytes)),
        chunks: pieces.len() as u32,
    })
}

/// What an upload finds: the folders to make (their path under the place chosen), the files.
struct Plan {
    dirs: Vec<Vec<String>>,
    files: Vec<(Vec<String>, PathBuf, String, u64)>,
}

fn plan_upload(paths: &[PathBuf]) -> Plan {
    fn walk(p: &mut Plan, path: &Path, rel: Vec<String>, depth: u8) {
        let Ok(md) = std::fs::metadata(path) else {
            return;
        };
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if name.starts_with('.') {
            return;
        }
        if md.is_dir() {
            if depth > 12 {
                return;
            }
            let mut here = rel;
            here.push(name);
            p.dirs.push(here.clone());
            let mut entries: Vec<_> = std::fs::read_dir(path)
                .map(|r| r.filter_map(Result::ok).collect())
                .unwrap_or_default();
            entries.sort_by_key(|e| e.file_name());
            for e in entries {
                walk(p, &e.path(), here.clone(), depth + 1);
            }
        } else if md.is_file() {
            p.files.push((rel, path.to_path_buf(), name, md.len()));
        }
    }
    let mut p = Plan {
        dirs: vec![],
        files: vec![],
    };
    for path in paths {
        walk(&mut p, path, vec![], 0);
    }
    p
}

/// Reads piece `n` of a file on disk, adds it to the hash, seals it.
fn read_seal(
    path: &Path,
    n: u32,
    key: &cleis_store::BlobKey,
    id: PageId,
    mut hasher: sha2::Sha256,
) -> Result<(Vec<u8>, sha2::Sha256, u64), String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    f.seek(SeekFrom::Start(u64::from(n) * CHUNK as u64))
        .map_err(|e| e.to_string())?;
    let mut buf = Vec::with_capacity(CHUNK);
    f.take(CHUNK as u64)
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    hasher.update(&buf);
    let sealed = key.seal(id, n, &buf).map_err(|e| e.to_string())?;
    Ok((sealed, hasher, buf.len() as u64))
}

/// Where uploaded files go: the place in the tree, and the page whose blocks show them (a drop
/// on a page, "/" › File), after which block.
#[derive(Clone)]
pub struct UploadTo {
    pub space: SpaceId,
    pub parent: Option<PageId>,
    pub blocks: Option<(PageId, Option<String>)>,
}

/// The extension of a file name, lowercase.
fn ext_of(name: &str) -> String {
    Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

impl CleisApp {
    /// Upload files… (the Library's right-click, a folder's Upload, "/" › File): the system's
    /// picker. Files, or a folder with `folders` (Windows' picker takes one or the other, never
    /// both: asking for both showed folders only, 30/11/2026).
    pub fn upload_prompt(&mut self, to: UploadTo, cx: &mut Context<Self>) {
        self.upload_prompt_for(to, false, cx)
    }

    pub fn upload_prompt_for(&mut self, to: UploadTo, folders: bool, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: !folders,
            directories: folders,
            multiple: true,
            prompt: Some(tr("Upload").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && !paths.is_empty()
            {
                this.update(cx, |this, cx| this.upload_paths(to, paths, cx))
                    .ok();
            }
        })
        .detach();
    }

    /// Uploads files and folders (folders become folders of the Library): each file is read
    /// and sealed piece by piece away from the interface, its node made once all its pieces
    /// are kept (a file half read leaves nothing behind).
    pub fn upload_paths(&mut self, to: UploadTo, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.load_library();
        cx.spawn(async move |this, cx| {
            let plan = cx
                .background_spawn(async move { plan_upload(&paths) })
                .await;
            if plan.files.is_empty() && plan.dirs.is_empty() {
                return;
            }
            // The folders first, in their order.
            let Ok(folders) = this.update(cx, |this, cx| {
                let mut made: HashMap<Vec<String>, PageId> = HashMap::new();
                for d in &plan.dirs {
                    let parent = if d.len() > 1 {
                        made.get(&d[..d.len() - 1]).copied()
                    } else {
                        to.parent
                    };
                    if let Some(id) =
                        this.add_folder_node(to.space, parent, d.last().map_or("", |x| x), cx)
                    {
                        made.insert(d.clone(), id);
                    }
                }
                if let Some(s) = this.session() {
                    s.library.files.uploads = plan
                        .files
                        .iter()
                        .map(|(_, _, name, size)| Upload {
                            name: name.clone(),
                            done: 0,
                            total: *size,
                        })
                        .collect();
                }
                cx.notify();
                made
            }) else {
                return;
            };
            let mut after = to.blocks.as_ref().and_then(|(_, b)| b.clone());
            let mut failed: Vec<String> = vec![];
            for (i, (rel, path, name, size)) in plan.files.into_iter().enumerate() {
                let parent = if rel.is_empty() {
                    to.parent
                } else {
                    folders.get(&rel).copied().or(to.parent)
                };
                let Ok(Some(key)) = this.update(cx, |this, _| {
                    this.session().and_then(|s| s.vault.blob_key(to.space).ok())
                }) else {
                    return;
                };
                let id = PageId::new();
                let chunks = size.div_ceil(CHUNK as u64).max(1) as u32;
                let mut hasher = sha2::Sha256::new();
                let mut ok = true;
                for n in 0..chunks {
                    let (p, k) = (path.clone(), key.clone());
                    let h = hasher.clone();
                    let res = cx
                        .background_spawn(async move { read_seal(&p, n, &k, id, h) })
                        .await;
                    match res {
                        Ok((sealed, h2, len)) => {
                            hasher = h2;
                            let kept = this.update(cx, |this, cx| {
                                let Some(s) = this.session() else {
                                    return false;
                                };
                                let r = s.vault.put_sealed_blob(to.space, id, n, &sealed);
                                if let Some(u) = s.library.files.uploads.get_mut(i) {
                                    u.done += len;
                                }
                                cx.notify();
                                r.is_ok()
                            });
                            if !matches!(kept, Ok(true)) {
                                ok = false;
                                break;
                            }
                        }
                        Err(_) => {
                            ok = false;
                            break;
                        }
                    }
                }
                let info = FileInfo {
                    size,
                    ext: ext_of(&name),
                    hash: hex(&hasher.finalize()),
                    chunks,
                };
                let made = this.update(cx, |this, cx| {
                    if !ok {
                        if let Some(s) = this.session() {
                            let _ = s.vault.purge_blobs(id, 0);
                        }
                        return None;
                    }
                    this.add_file_node(to.space, parent, id, &name, &info, cx);
                    // Shown in the page it was dropped on (D-157), one after the other.
                    if rel.is_empty()
                        && let Some((page, _)) = &to.blocks
                    {
                        let mut b = Block::new(BlockKind::File, "");
                        b.target = Some(Target::Page(id).key());
                        // Mockup 64j: as a card, or as the last one was shown; a picture
                        // shows itself.
                        b.view = if FileType::of(&info.ext) == FileType::Image {
                            None
                        } else {
                            this.session()
                                .and_then(|s| file_show_view(&s.prefs.library.file_show))
                        };
                        let bid = b.id.clone();
                        // "" : above the page's first block.
                        let first = this
                            .session()
                            .and_then(|s| s.library.nodes.get(page))
                            .and_then(|n| n.blocks.first().map(|b| b.id.clone()));
                        let place = match (&after, first) {
                            (Some(a), Some(f)) if a.is_empty() => Place::Before(f),
                            (Some(a), _) if a.is_empty() => Place::End,
                            (Some(a), _) => Place::After(a.clone()),
                            (None, _) => Place::End,
                        };
                        this.lib_change(*page, |d| d.insert(place, &b).map(|_| ()), cx);
                        return Some(bid);
                    }
                    None
                });
                match made {
                    Ok(Some(bid)) => after = Some(bid),
                    Ok(None) if !ok => failed.push(name),
                    Ok(None) => {}
                    Err(_) => return,
                }
            }
            this.update(cx, |this, cx| {
                if let Some(s) = this.session() {
                    s.library.files.uploads.clear();
                    if !failed.is_empty() {
                        s.toast = Some(crate::trf!("Not uploaded: {}", failed.join(", ")).into());
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn add_folder_node(
        &mut self,
        space: SpaceId,
        parent: Option<PageId>,
        name: &str,
        _cx: &mut Context<Self>,
    ) -> Option<PageId> {
        let s = self.session()?;
        let id = PageId::new();
        let d = PageDoc::new(id, NodeKind::Folder, name, parent);
        // A folder brought into a media folder is a media folder too (07/12/2026).
        if parent
            .and_then(|p| s.library.nodes.get(&p))
            .is_some_and(|p| p.meta.media)
        {
            let _ = d.set_media(true);
            let _ = d.set_icon(Some("cleis:image"));
        }
        if let Some(m) = me(s, space) {
            let _ = d.set_author(m);
            d.touch(Some(m));
        }
        place_last(s, &d, space, parent);
        s.library.nodes.insert(id, Node::new(space, d));
        save(s, id);
        Some(id)
    }

    /// A file of the Library, its pieces already kept.
    pub fn add_file_node(
        &mut self,
        space: SpaceId,
        parent: Option<PageId>,
        id: PageId,
        name: &str,
        info: &FileInfo,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        let d = PageDoc::new_file(id, name, parent, info);
        let _ = d.set_icon(Some(&format!("cleis:{}", FileType::of(&info.ext).icon())));
        if let Some(m) = me(s, space) {
            let _ = d.set_author(m);
            d.touch(Some(m));
        }
        place_last(s, &d, space, parent);
        s.library.nodes.insert(id, Node::new(space, d));
        save(s, id);
        cx.notify();
    }

    /// The viewer, on `file` (D-139): its content read, then drawn by its kind.
    pub fn open_file(&mut self, file: PageId, cx: &mut Context<Self>) {
        // A Word document or deck edited is saved before another file shows.
        self.save_word(cx);
        self.save_deck(cx);
        self.stop_media();
        let Some(s) = self.session() else { return };
        // 07/12/2026: the file after the one shown comes in from the right, the one before from
        // the left (arrows, strip, a player's next).
        s.library.files.came = s
            .library
            .files
            .viewer
            .as_ref()
            .map(|v| v.file)
            .filter(|cur| *cur != file)
            .and_then(|cur| {
                let all = siblings(s, cur);
                let a = all.iter().position(|x| *x == cur)?;
                let b = all.iter().position(|x| *x == file)?;
                Some(if b > a { 1. } else { -1. })
            })
            .unwrap_or(0.);
        // The sound of the status bar's player, back in the viewer as it is.
        if s.library
            .files
            .playing
            .as_ref()
            .is_some_and(|d| d.file == file)
        {
            let doc = s.library.files.playing.take();
            if let (Some(doc), Some((_, info, _))) = (doc, file_of(s, file)) {
                let full = s.library.files.viewer.as_ref().is_some_and(|v| v.full);
                s.library.files.selected = Some(file);
                s.library.files.viewer =
                    Some(Viewer::new(file, Content::Media(doc), full, &info.ext));
                cx.notify();
                return;
            }
        }
        let Some((_, info, _)) = file_of(s, file) else {
            return;
        };
        let ty = FileType::of(&info.ext);
        s.library.files.selected = Some(file);
        let shown_here = matches!(
            ty,
            FileType::Image
                | FileType::Pdf
                | FileType::Text
                | FileType::Html
                | FileType::Sheet
                | FileType::Word
                | FileType::Slides
                | FileType::Other
        ) && info.size <= VIEW_MAX
            || matches!(ty, FileType::Video | FileType::Audio)
                && super::media_view::playable(&info.ext)
                && info.size <= super::media_view::MEDIA_MAX
                && !(ty == FileType::Word && info.ext != "docx")
                && !(ty == FileType::Slides && info.ext != "pptx");
        if !shown_here {
            let full = s.library.files.viewer.as_ref().is_some_and(|v| v.full);
            s.library.files.viewer = Some(Viewer::new(file, Content::System, full, &info.ext));
            cx.notify();
            return;
        }
        let full = s.library.files.viewer.as_ref().is_some_and(|v| v.full);
        s.library.files.viewer = Some(Viewer::new(file, Content::Loading, full, &info.ext));
        let sealed = match sealed_of(s, file) {
            Ok(f) => f,
            Err(e) => {
                set_content(s, file, Content::Error(e));
                cx.notify();
                return;
            }
        };
        let ext = info.ext.clone();
        // Mockup 64d: sound out and the real clock, except in the tests and the demo.
        let clock = if self.no_shortcuts {
            cleis_media::Clock::Manual
        } else {
            cleis_media::Clock::Device
        };
        cx.notify();
        // Opened, checked and read away from the interface; a PDF's pages come one by one.
        let (tx, rx) = async_channel::unbounded::<Result<Content, String>>();
        cx.background_spawn(async move {
            let bytes = match open_sealed(sealed) {
                Ok(b) => b,
                Err(e) => {
                    let _ = tx.send_blocking(Err(e));
                    return;
                }
            };
            let c = match ty {
                FileType::Image => match image_format(&ext) {
                    Some(f) => Ok(Content::Image(Arc::new(gpui_kit::Image::from_bytes(
                        f, bytes,
                    )))),
                    None => Ok(Content::System),
                },
                // Mockup 64k: a file of unknown kind whose start is text opens as text.
                FileType::Other if !cleis_core::code::looks_text(&bytes) => Ok(Content::System),
                FileType::Text | FileType::Html | FileType::Other => {
                    let mut text =
                        String::from_utf8_lossy(&bytes[..bytes.len().min(TEXT_MAX)]).into_owned();
                    if bytes.len() > TEXT_MAX {
                        text.push_str("\n…");
                    }
                    Ok(Content::Text(text))
                }
                FileType::Pdf => {
                    let mut pages: Vec<Arc<gpui_kit::Image>> = vec![];
                    let mut failed = None;
                    let for_text = bytes.clone();
                    pdf_pages(bytes, 1.6, PDF_PAGES, |r| match r {
                        Ok((img, total)) => {
                            pages.push(img);
                            tx.send_blocking(Ok(Content::Pdf(pages.clone(), total)))
                                .is_ok()
                        }
                        Err(e) => {
                            failed = Some(e);
                            false
                        }
                    });
                    match failed {
                        Some(e) => Err(e),
                        None if pages.is_empty() => Err(tr("This PDF cannot be read").to_owned()),
                        // Mockup 64f: its text, once the pages are drawn.
                        None => {
                            let text = crate::pdf_text::pdf_text(for_text, PDF_PAGES);
                            let _ = tx.send_blocking(Ok(Content::PdfText(text)));
                            return;
                        }
                    }
                }
                FileType::Sheet => read_sheets(&ext, &bytes),
                FileType::Word => {
                    super::word_view::WordDoc::read(&bytes).map(|d| Content::Word(Box::new(d)))
                }
                FileType::Slides => {
                    super::slide_view::DeckDoc::read(&bytes).map(|d| Content::Slides(Box::new(d)))
                }
                FileType::Video | FileType::Audio => {
                    super::media_view::MediaDoc::open(file, bytes, &ext, clock)
                        .map(|d| Content::Media(Box::new(d)))
                }
                _ => Ok(Content::System),
            };
            let _ = tx.send_blocking(c);
        })
        .detach();
        cx.spawn(async move |this, cx| {
            while let Ok(r) = rx.recv().await {
                let go_on = this
                    .update(cx, |this, cx| {
                        let Some(s) = this.session() else {
                            return false;
                        };
                        if !s
                            .library
                            .files
                            .viewer
                            .as_ref()
                            .is_some_and(|v| v.file == file)
                        {
                            return false;
                        }
                        let c = r.unwrap_or_else(Content::Error);
                        let media = matches!(c, Content::Media(_));
                        set_content(s, file, c);
                        if media {
                            this.media_opened(cx);
                        }
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !go_on {
                    break;
                }
            }
        })
        .detach();
    }

    /// Each drawing: the next one asked for while the strip moves or has not reached the file
    /// shown yet.
    pub fn ensure_strip(&mut self, window: &mut gpui_kit::Window) {
        let Some(s) = self.session() else { return };
        let Some(id) = s.library.files.viewer.as_ref().map(|v| v.file) else {
            return;
        };
        let st = s.library.files.strip.borrow();
        if st.moving() || st.slide.at.is_some() || st.centred != Some(id) {
            window.request_animation_frame();
        }
    }

    /// The strip of files shown for good (`true`) or hidden; kept for the next files.
    pub fn strip_set(&mut self, on: bool, cx: &mut Context<Self>) {
        let quick = self.no_shortcuts;
        let ms = |v: f32| if quick { 0. } else { v };
        if let Some(s) = self.session() {
            let mut st = s.library.files.strip.borrow_mut();
            st.ready = true;
            st.shown.go(if on { 1. } else { 0. }, ms(240.));
            st.peek = Glide::still(0.);
            st.arrow = Glide::still(0.);
            st.over_zone = false;
            st.over_strip = false;
        }
        self.update_prefs(|p| p.library.no_strip = !on, cx);
        cx.notify();
    }

    /// The pointer in or out of the band at the bottom of the viewer, the strip hidden.
    pub fn strip_zone(&mut self, over: bool, cx: &mut Context<Self>) {
        let quick = self.no_shortcuts;
        let Some(s) = self.session() else { return };
        let since = {
            let mut st = s.library.files.strip.borrow_mut();
            st.over_zone = over;
            if over {
                st.arrow.go(1., if quick { 0. } else { 140. });
                let now = std::time::Instant::now();
                st.zone_since = Some(now);
                Some(now)
            } else {
                None
            }
        };
        match since {
            // A second more there: the strip comes over the file.
            Some(since) => {
                cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(1000))
                        .await;
                    this.update(cx, |this, cx| {
                        if let Some(s) = this.session() {
                            let mut st = s.library.files.strip.borrow_mut();
                            if st.over_zone && st.zone_since == Some(since) {
                                st.peek.go(1., if quick { 0. } else { 220. });
                            }
                        }
                        cx.notify();
                    })
                    .ok();
                })
                .detach();
            }
            None => self.strip_leave_later(cx),
        }
        cx.notify();
    }

    /// The pointer in or out of the strip peeked at.
    pub fn strip_over(&mut self, over: bool, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.library.files.strip.borrow_mut().over_strip = over;
        }
        if !over {
            self.strip_leave_later(cx);
        }
        cx.notify();
    }

    /// Out of both the band and the strip for a moment: the strip and the arrow go.
    fn strip_leave_later(&mut self, cx: &mut Context<Self>) {
        let quick = self.no_shortcuts;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(250))
                .await;
            this.update(cx, |this, cx| {
                if let Some(s) = this.session() {
                    let mut st = s.library.files.strip.borrow_mut();
                    if !st.over_zone && !st.over_strip {
                        st.peek.go(0., if quick { 0. } else { 200. });
                        st.arrow.go(0., if quick { 0. } else { 160. });
                        st.zone_since = None;
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 07/12/2026 (user's request, replaces mockup 64e's sound going on in the status bar): the
    /// film or sound shown stops when the viewer shows another file or closes. Paused at once:
    /// the closing fade, or a frame being read, may keep the player a little longer.
    fn stop_media(&mut self) {
        let Some(s) = self.session() else { return };
        if let Some(v) = s.library.files.viewer.as_ref()
            && let Content::Media(d) = &v.content
        {
            d.player.pause();
        }
    }

    pub fn close_viewer(&mut self, cx: &mut Context<Self>) {
        self.save_word(cx);
        self.save_deck(cx);
        self.stop_media();
        // Tests and the demo close at once; otherwise it fades out (03/12/2026).
        let fade = !self.no_shortcuts;
        let now = std::time::Instant::now();
        if let Some(s) = self.session() {
            let v = s.library.files.viewer.take();
            s.library.files.closing = v.filter(|_| fade).map(|v| (v, now));
        }
        cx.notify();
        if fade {
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(crate::ui::LEAVE_MS + 40))
                    .await;
                this.update(cx, |this, cx| {
                    if let Some(s) = this.session()
                        && s.library
                            .files
                            .closing
                            .as_ref()
                            .is_some_and(|(_, t)| *t == now)
                    {
                        s.library.files.closing = None;
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
    }

    /// ← / →: the file before or after in its folder.
    pub fn viewer_step(&mut self, by: i32, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(cur) = s.library.files.viewer.as_ref().map(|v| v.file) else {
            return;
        };
        let all = siblings(s, cur);
        let Some(i) = all.iter().position(|x| *x == cur) else {
            return;
        };
        let j = i as i32 + by;
        if j < 0 || j as usize >= all.len() {
            return;
        }
        let next = all[j as usize];
        self.open_file(next, cx);
    }

    /// The file written in a folder of the computer, then opened by its app (3D models: Obview
    /// 3D when it is installed). The copy is erased when Cleis locks.
    pub fn open_with_system(&mut self, file: PageId, obview: bool, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some((_, _, name)) = file_of(s, file) else {
            return;
        };
        let dir = std::env::temp_dir().join(format!("cleis-open-{}", std::process::id()));
        let path = dir.join(safe_name(&name));
        s.library.files.temp.push(dir.clone());
        self.write_plain_to(
            file,
            path,
            move |this, path, cx| {
                if obview && let Some(exe) = obview_path() {
                    if std::process::Command::new(exe).arg(&path).spawn().is_ok() {
                        return;
                    }
                } else if obview && cfg!(target_os = "macos") {
                    let ok = std::process::Command::new("open")
                        .args(["-a", "Obview 3D"])
                        .arg(&path)
                        .spawn()
                        .is_ok();
                    if ok {
                        return;
                    }
                }
                let _ = this;
                cx.open_with_system(&path);
            },
            cx,
        );
    }

    /// Save a copy…: the file written where the user says.
    /// A page written as Markdown (audit 01/12/2026): its title, then its blocks with their
    /// marks; saved where the person chooses.
    pub fn export_markdown(&mut self, page: PageId, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(n) = s.library.nodes.get(&page) else {
            return;
        };
        let title = if n.meta.title.is_empty() {
            tr("Untitled").to_owned()
        } else {
            n.meta.title.clone()
        };
        let text = format!(
            "# {title}\n\n{}",
            cleis_core::library::blocks_markdown_with(
                &super::lib_blocks::with_synced(s, &n.blocks),
                &|b| super::lib_blocks::export_lines(s, page, b),
            )
        );
        let dir = directories::UserDirs::new()
            .and_then(|u| u.document_dir().map(Path::to_path_buf))
            .unwrap_or_else(std::env::temp_dir);
        let rx = cx.prompt_for_new_path(&dir, Some(&format!("{}.md", safe_name(&title))));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(path))) = rx.await {
                let r = std::fs::write(&path, text.as_bytes());
                this.update(cx, |this, cx| {
                    if let Some(s) = this.session() {
                        s.toast = Some(match r {
                            Ok(()) => tr("Exported").into(),
                            Err(e) => crate::trf!("Not saved: {}", e).into(),
                        });
                    }
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    /// A page as a PDF (D-168): what a block points at named by its title.
    pub fn export_pdf(&mut self, page: PageId, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(n) = s.library.nodes.get(&page) else {
            return;
        };
        let title = if n.meta.title.is_empty() {
            tr("Untitled").to_owned()
        } else {
            n.meta.title.clone()
        };
        // What a block holding no text says: a link's name, a table's rows… (D-183).
        let label = |b: &cleis_core::library::Block| super::lib_blocks::export_lines(s, page, b);
        // A synced copy prints its original's blocks (D-171).
        let blocks = super::lib_blocks::with_synced(s, &n.blocks);
        let bytes = crate::page_pdf::page_pdf(&title, &blocks, &label);
        let dir = directories::UserDirs::new()
            .and_then(|u| u.document_dir().map(Path::to_path_buf))
            .unwrap_or_else(std::env::temp_dir);
        let rx = cx.prompt_for_new_path(&dir, Some(&format!("{}.pdf", safe_name(&title))));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(path))) = rx.await {
                let r = std::fs::write(&path, &bytes);
                this.update(cx, |this, cx| {
                    if let Some(s) = this.session() {
                        s.toast = Some(match r {
                            Ok(()) => tr("Exported").into(),
                            Err(e) => crate::trf!("Not saved: {}", e).into(),
                        });
                    }
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    pub fn save_file_copy(&mut self, file: PageId, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some((_, _, name)) = file_of(s, file) else {
            return;
        };
        let dir = directories::UserDirs::new()
            .and_then(|u| u.download_dir().map(Path::to_path_buf))
            .unwrap_or_else(std::env::temp_dir);
        let rx = cx.prompt_for_new_path(&dir, Some(&safe_name(&name)));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(path))) = rx.await {
                this.update(cx, |this, cx| {
                    this.write_plain_to(
                        file,
                        path,
                        |this, _, cx| {
                            if let Some(s) = this.session() {
                                s.toast = Some(tr("Copy saved").into());
                            }
                            cx.notify();
                        },
                        cx,
                    )
                })
                .ok();
            }
        })
        .detach();
    }

    /// Writes a file's content to `path` piece by piece (opened away from the interface), then
    /// calls `done`.
    fn write_plain_to(
        &mut self,
        file: PageId,
        path: PathBuf,
        done: impl FnOnce(&mut CleisApp, PathBuf, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        let Some((_, info, _)) = file_of(s, file) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let Ok(mut out) = std::fs::File::create(&path) else {
                this.update(cx, |this, cx| {
                    if let Some(s) = this.session() {
                        s.toast = Some(tr("Could not write the file").into());
                    }
                    cx.notify();
                })
                .ok();
                return;
            };
            let mut hasher = sha2::Sha256::new();
            for n in 0..info.chunks.max(1) {
                let Ok(Some((sealed, key))) = this.update(cx, |this, _| {
                    let s = this.session()?;
                    let (space, sealed) = s.vault.sealed_blob(file, n).ok()??;
                    Some((sealed, s.vault.blob_key(space).ok()?))
                }) else {
                    break;
                };
                let h = hasher.clone();
                let mut o = out;
                // Opened, hashed and written away from the interface.
                let r = cx
                    .background_spawn(async move {
                        let plain = key.open(file, n, &sealed).map_err(|e| e.to_string());
                        let res = plain.and_then(|plain| {
                            let mut h = h;
                            h.update(&plain);
                            std::io::Write::write_all(&mut o, &plain)
                                .map(|_| h)
                                .map_err(|e| e.to_string())
                        });
                        (o, res)
                    })
                    .await;
                out = r.0;
                match r.1 {
                    Ok(h) => hasher = h,
                    Err(_) => break,
                }
            }
            drop(out);
            let good = hex(&hasher.finalize()) == info.hash;
            this.update(cx, |this, cx| {
                if good {
                    done(this, path, cx);
                } else {
                    let _ = std::fs::remove_file(&path);
                    if let Some(s) = this.session() {
                        s.toast = Some(tr("This file has not fully arrived yet").into());
                    }
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Lock: the copies opened with the computer's apps are erased.
    pub fn erase_opened_copies(&mut self) {
        if let Some(s) = self.session() {
            for d in s.library.files.temp.drain(..) {
                let _ = std::fs::remove_dir_all(d);
            }
        }
    }

    /// Right-click › Show as (mockup 64j): a card, a thumbnail or the preview; the next file put
    /// in a page shows the same.
    pub fn file_block_show(
        &mut self,
        page: PageId,
        block: &str,
        show: &'static str,
        cx: &mut Context<Self>,
    ) {
        let b = block.to_owned();
        self.lib_change(
            page,
            |d| d.set_view(&b, file_show_view(show).as_deref()),
            cx,
        );
        self.update_prefs(|p| p.library.file_show = show.to_owned(), cx);
        if let Some(s) = self.session() {
            s.ctx = None;
        }
    }

    /// A file block shown as one line, or as its preview again.
    pub fn file_block_view(
        &mut self,
        page: PageId,
        block: &str,
        line: bool,
        cx: &mut Context<Self>,
    ) {
        let b = block.to_owned();
        self.lib_change(page, |d| d.set_view(&b, line.then_some("link")), cx);
        if let Some(s) = self.session() {
            s.ctx = None;
        }
    }

    /// Protection › (D-138): set here for everything under it, or as above.
    pub fn set_protection(&mut self, id: PageId, p: Option<Protection>, cx: &mut Context<Self>) {
        self.lib_change(id, |d| d.set_protection(p), cx);
        if let Some(s) = self.session() {
            s.ctx = None;
        }
        cx.notify();
    }
}

/// A node made last under `parent`.
fn place_last(s: &mut Session, d: &PageDoc, space: SpaceId, parent: Option<PageId>) {
    let last = children(&s.library, space, parent)
        .last()
        .and_then(|l| s.library.nodes.get(l))
        .map(|n| n.meta.order);
    let _ = d.set_order(cleis_core::library::order_between(last, None));
    if let Some(m) = me(s, space) {
        let _ = d.set_author(m);
        d.touch(Some(m));
    } else {
        d.touch(None);
    }
}

fn set_content(s: &mut Session, file: PageId, c: Content) {
    if let Some(v) = s.library.files.viewer.as_mut().filter(|v| v.file == file) {
        if let Content::PdfText(t) = c {
            v.pdf.text = Some(Arc::new(t));
            return;
        }
        v.content = c;
        v.code = None;
        v.facts = None;
    }
}

/// A name the computer accepts for a copy.
pub(crate) fn safe_name(name: &str) -> String {
    let n: String = name
        .chars()
        .map(|c| {
            if "\\/:*?\"<>|".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    if n.trim().is_empty() {
        "file".to_owned()
    } else {
        n
    }
}

/// Where Obview 3D is installed, when it is.
pub fn obview_path() -> Option<PathBuf> {
    let mut places: Vec<PathBuf> = vec![];
    if cfg!(windows) {
        for var in ["LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(base) = std::env::var_os(var) {
                let base = PathBuf::from(base);
                places.push(base.join("Programs").join("Obview 3D").join("obview.exe"));
                places.push(base.join("Obview 3D").join("obview.exe"));
            }
        }
    } else if cfg!(target_os = "macos") {
        places.push(PathBuf::from(
            "/Applications/Obview 3D.app/Contents/MacOS/obview",
        ));
    } else {
        for dir in std::env::var("PATH").unwrap_or_default().split(':') {
            places.push(Path::new(dir).join("obview"));
        }
    }
    places.into_iter().find(|p| p.is_file())
}

fn image_format(ext: &str) -> Option<gpui_kit::ImageFormat> {
    use gpui_kit::ImageFormat as F;
    Some(match ext {
        "png" => F::Png,
        "jpg" | "jpeg" => F::Jpeg,
        "webp" => F::Webp,
        "gif" => F::Gif,
        "svg" => F::Svg,
        "bmp" => F::Bmp,
        "tif" | "tiff" => F::Tiff,
        "ico" => F::Ico,
        _ => return None,
    })
}

/// A PDF's pages drawn (hayro, on the processor), sent one by one with the page count.
fn pdf_pages(
    bytes: Vec<u8>,
    scale: f32,
    max: usize,
    mut each: impl FnMut(Result<(Arc<gpui_kit::Image>, usize), String>) -> bool,
) {
    use hayro::hayro_syntax::Pdf;
    let pdf = match Pdf::new(bytes) {
        Ok(p) => p,
        Err(_) => {
            each(Err(tr("This PDF cannot be read").to_owned()));
            return;
        }
    };
    let settings = hayro::hayro_interpret::InterpreterSettings::default();
    let cache = hayro::RenderCache::new();
    let render = hayro::RenderSettings::default();
    let pix = hayro::PixmapSettings {
        x_scale: scale,
        y_scale: scale,
        bg_color: hayro::vello_cpu::color::palette::css::WHITE,
    };
    let pages = pdf.pages();
    let total = pages.len();
    for page in pages.iter().take(max) {
        let p = hayro::render(page, &cache, &settings, &render, &pix);
        let Ok(png) = p.into_png() else { continue };
        let img = Arc::new(gpui_kit::Image::from_bytes(gpui_kit::ImageFormat::Png, png));
        if !each(Ok((img, total))) {
            return;
        }
    }
}

/// The first page of a PDF, small (a preview).
fn pdf_first_page(bytes: Vec<u8>) -> Option<Arc<gpui_kit::Image>> {
    let mut first = None;
    pdf_pages(bytes, 0.5, 1, |r| {
        first = r.ok().map(|(i, _)| i);
        false
    });
    first
}

fn read_sheets(ext: &str, bytes: &[u8]) -> Result<Content, String> {
    if ext == "csv" || ext == "tsv" {
        let text = String::from_utf8_lossy(bytes);
        let sep = if ext == "tsv" { '\t' } else { ',' };
        let rows = csv_rows(&text, sep);
        return Ok(Content::Sheet(vec![(String::new(), rows)]));
    }
    use calamine::Reader;
    let mut wb = calamine::open_workbook_auto_from_rs(std::io::Cursor::new(bytes.to_vec()))
        .map_err(|e| e.to_string())?;
    let mut out = vec![];
    for name in wb.sheet_names().to_owned() {
        let Ok(range) = wb.worksheet_range(&name) else {
            continue;
        };
        let rows: Vec<Vec<String>> = range
            .rows()
            .take(SHEET_ROWS)
            .map(|r| r.iter().take(SHEET_COLS).map(|c| c.to_string()).collect())
            .collect();
        out.push((name, rows));
    }
    if out.is_empty() {
        return Err(tr("This spreadsheet has no sheet").to_owned());
    }
    Ok(Content::Sheet(out))
}

/// The rows of a CSV text (quotes kept as the format says).
fn csv_rows(text: &str, sep: char) -> Vec<Vec<String>> {
    let mut rows = vec![];
    let mut row = vec![];
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    cell.push('"');
                    chars.next();
                }
                '"' => quoted = false,
                _ => cell.push(c),
            }
            continue;
        }
        match c {
            '"' => quoted = true,
            c if c == sep => row.push(std::mem::take(&mut cell)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
                if rows.len() >= SHEET_ROWS {
                    return rows;
                }
            }
            _ => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

/// The files beside `file` in its folder (or page), in their order.
pub fn siblings(s: &Session, file: PageId) -> Vec<PageId> {
    let Some(n) = s.library.nodes.get(&file) else {
        return vec![];
    };
    // In a page: its files in the order of their blocks.
    if let Some(page) = n.meta.parent.and_then(|p| s.library.nodes.get(&p))
        && page.meta.kind == NodeKind::Page
    {
        let mut v: Vec<PageId> = vec![];
        for b in page.blocks.iter().filter(|b| b.kind == BlockKind::File) {
            if let Some(Target::Page(f)) = b.target.as_deref().and_then(Target::parse)
                && !v.contains(&f)
                && s.library
                    .nodes
                    .get(&f)
                    .is_some_and(|x| x.meta.trashed.is_none())
            {
                v.push(f);
            }
        }
        return v;
    }
    children(&s.library, n.space, n.meta.parent)
        .into_iter()
        .filter(|id| {
            s.library
                .nodes
                .get(id)
                .is_some_and(|x| x.meta.kind == NodeKind::File)
        })
        .collect()
}

/// The pages that show `file` (its blocks).
pub fn used_in(s: &Session, file: PageId) -> Vec<PageId> {
    let key = Target::Page(file).key();
    s.library
        .nodes
        .iter()
        .filter(|(_, n)| n.meta.trashed.is_none())
        .filter(|(_, n)| {
            super::page_blocks::flatten(&n.blocks)
                .iter()
                .any(|b| b.kind == BlockKind::File && b.target.as_deref() == Some(key.as_str()))
        })
        .map(|(id, _)| *id)
        .collect()
}

/// The protection that holds for `id`: its own, or the nearest above, or Readable (D-138).
/// Every file shown in a page, with those pages: read once for a list of files (02/12/2026:
/// `used_in` row by row read every page's blocks for each row, and froze long lists).
pub fn uses_index(s: &Session) -> HashMap<PageId, Vec<PageId>> {
    let mut out: HashMap<PageId, Vec<PageId>> = HashMap::new();
    for (id, n) in &s.library.nodes {
        if n.meta.trashed.is_some() || n.blocks.is_empty() {
            continue;
        }
        for b in super::page_blocks::flatten(&n.blocks) {
            if b.kind != BlockKind::File {
                continue;
            }
            if let Some(Target::Page(f)) = b.target.as_deref().and_then(Target::parse) {
                let v = out.entry(f).or_default();
                if !v.contains(id) {
                    v.push(*id);
                }
            }
        }
    }
    out
}

pub fn protection_of(s: &Session, id: PageId) -> (Protection, Option<PageId>) {
    let mut cur = Some(id);
    let mut depth = 0;
    while let Some(c) = cur {
        let Some(n) = s.library.nodes.get(&c) else {
            break;
        };
        if let Some(p) = n.meta.protection {
            return (p, Some(c));
        }
        cur = n.meta.parent;
        depth += 1;
        if depth > 64 {
            break;
        }
    }
    (s.prefs.library.protection_default(), None)
}

/// The copies opened by an earlier run of Cleis that did not quit (a crash, a power cut).
pub fn erase_stale_copies() {
    let mine = format!("cleis-open-{}", std::process::id());
    let Ok(dir) = std::fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    for e in dir.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with("cleis-open-") && name != mine {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// A file's size as people read it.
pub fn size_text(bytes: u64) -> String {
    const K: f64 = 1024.;
    let b = bytes as f64;
    if b < K {
        crate::trf!("{} B", bytes)
    } else if b < K * K {
        crate::trf!("{} KB", (b / K).round() as u64)
    } else if b < K * K * K {
        crate::trf!("{} MB", one_decimal(b / K / K))
    } else if b < K * K * K * K {
        crate::trf!("{} GB", one_decimal(b / K / K / K))
    } else {
        crate::trf!("{} TB", one_decimal(b / K / K / K / K))
    }
}

/// 2.4 (1 decimal; a comma in French).
fn one_decimal(v: f64) -> String {
    let s = format!("{v:.1}");
    if crate::i18n::is_french() {
        s.replace('.', ",")
    } else {
        s
    }
}

/// Previews read at the same time (each file's pieces are read on this thread first).
const THUMBS_AT_ONCE: usize = 3;
/// Longest side of a preview, in pixels: small to keep in memory and on the GPU.
const THUMB_SIDE: u32 = 480;

/// A file's preview picture (images, a PDF's first page), made small once then kept; `None`
/// for the other kinds, a file too big, or while it is made (02/12/2026: full-size photos
/// held the interface and the memory).
pub fn thumb(
    s: &Session,
    file: PageId,
    cx: &mut Context<CleisApp>,
) -> Option<Arc<gpui_kit::Image>> {
    let (_, info, _) = file_of(s, file)?;
    let ty = FileType::of(&info.ext);
    let film = ty == FileType::Video && super::media_view::playable(&info.ext);
    if !(matches!(ty, FileType::Image | FileType::Pdf) || film) || info.size > THUMB_MAX {
        return None;
    }
    let key = (file, info.hash.clone());
    if let Some(t) = s.library.files.thumbs.borrow().get(&key) {
        return match t {
            Thumb::Image(i, _) => Some(i.clone()),
            _ => None,
        };
    }
    // Asked again at the next frame, once one under way is done.
    let busy = &s.library.files.thumbs_busy;
    if busy.get() >= THUMBS_AT_ONCE {
        return None;
    }
    busy.set(busy.get() + 1);
    s.library
        .files
        .thumbs
        .borrow_mut()
        .insert(key.clone(), Thumb::Loading);
    let Ok(sealed) = sealed_of(s, file) else {
        busy.set(busy.get() - 1);
        s.library.files.thumbs.borrow_mut().insert(key, Thumb::None);
        return None;
    };
    // Opened and drawn small away from the interface, shown at the next frame.
    let ext = info.ext.clone();
    let task = cx.background_spawn(async move {
        let bytes = open_sealed(sealed).ok()?;
        let img = if ty == FileType::Image {
            small_image(&ext, bytes)
        } else if film {
            film_picture(&ext, bytes)
        } else {
            pdf_first_page(bytes)
        }?;
        let ratio = ratio_of(&img);
        Some((img, ratio))
    });
    cx.spawn(async move |this, cx| {
        let img = task.await;
        this.update(cx, |this, cx| {
            if let Some(s) = this.session() {
                let busy = &s.library.files.thumbs_busy;
                busy.set(busy.get().saturating_sub(1));
                s.library
                    .files
                    .thumbs
                    .borrow_mut()
                    .insert(key, img.map_or(Thumb::None, |(i, r)| Thumb::Image(i, r)));
            }
            cx.notify();
        })
        .ok();
    })
    .detach();
    None
}

/// 07/12/2026: the text of a Markdown or HTML file shown as a preview in a page, read away
/// from the interface the first time (`None` meanwhile, and above 512 KB).
pub fn preview_text(s: &Session, file: PageId, cx: &mut Context<CleisApp>) -> Option<Arc<String>> {
    let (_, info, _) = file_of(s, file)?;
    if info.size > 512 * 1024 || cleis_core::code::rendering(&info.ext).is_none() {
        return None;
    }
    let key = (file, info.hash.clone());
    if let Some(t) = s.library.files.texts.borrow().get(&key) {
        return t.clone();
    }
    s.library.files.texts.borrow_mut().insert(key.clone(), None);
    let sealed = sealed_of(s, file).ok()?;
    let task = cx.background_spawn(async move {
        let bytes = open_sealed(sealed).ok()?;
        Some(Arc::new(String::from_utf8_lossy(&bytes).into_owned()))
    });
    cx.spawn(async move |this, cx| {
        let text = task.await;
        this.update(cx, |this, cx| {
            if let Some(s) = this.session() {
                s.library.files.texts.borrow_mut().insert(key, text);
            }
            cx.notify();
        })
        .ok();
    })
    .detach();
    None
}

/// A preview's width over its height, read from its header.
fn ratio_of(img: &gpui_kit::Image) -> Option<f32> {
    let (w, h) = image::ImageReader::new(std::io::Cursor::new(img.bytes()))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()?;
    (w > 0 && h > 0).then(|| w as f32 / h as f32)
}

/// The width over the height of a file's preview, once made.
pub fn thumb_ratio(s: &Session, file: PageId) -> Option<f32> {
    let (_, info, _) = file_of(s, file)?;
    match s
        .library
        .files
        .thumbs
        .borrow()
        .get(&(file, info.hash.clone()))
    {
        Some(Thumb::Image(_, r)) => *r,
        _ => None,
    }
}

/// The round mark over a film's picture, so it reads as a film.
pub fn film_mark(side: f32) -> gpui_kit::Div {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .size(px(side))
                .rounded_full()
                .bg(gpui_kit::rgba(0x00000099))
                .flex()
                .items_center()
                .justify_center()
                .child(crate::ui::icon("playTri", side * 0.5, gpui_kit::white())),
        )
}

/// A film's preview (mockup 64d): its picture at a tenth of its length (past a black start),
/// as a PNG.
fn film_picture(ext: &str, bytes: Vec<u8>) -> Option<Arc<gpui_kit::Image>> {
    let bytes = Arc::new(bytes);
    let info = cleis_media::probe(&bytes, ext).ok()?;
    let f = cleis_media::picture_at(&bytes, ext, (info.duration * 0.1).min(5.), THUMB_SIDE).ok()?;
    let mut rgba = f.bgra.clone();
    for p in rgba.chunks_mut(4) {
        p.swap(0, 2);
    }
    let img = image::RgbaImage::from_raw(f.width, f.height, rgba)?;
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(Arc::new(gpui_kit::Image::from_bytes(
        gpui_kit::ImageFormat::Png,
        out.into_inner(),
    )))
}

/// A picture's preview: at most `THUMB_SIDE` on its longest side, as a PNG. A format Cleis
/// does not decode itself is kept as it is.
pub fn small_image(ext: &str, bytes: Vec<u8>) -> Option<Arc<gpui_kit::Image>> {
    let png = |img: image::DynamicImage| {
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).ok()?;
        Some(Arc::new(gpui_kit::Image::from_bytes(
            gpui_kit::ImageFormat::Png,
            out.into_inner(),
        )))
    };
    let decoded = match ext {
        "svg" => return svg_small(&bytes).and_then(png),
        "png" => image::load_from_memory_with_format(&bytes, image::ImageFormat::Png),
        "jpg" | "jpeg" => image::load_from_memory_with_format(&bytes, image::ImageFormat::Jpeg),
        "webp" => image::load_from_memory_with_format(&bytes, image::ImageFormat::WebP),
        // A GIF moves: kept whole when it is small.
        "gif" if bytes.len() <= 2 << 20 => {
            return Some(Arc::new(gpui_kit::Image::from_bytes(
                gpui_kit::ImageFormat::Gif,
                bytes,
            )));
        }
        "gif" => image::load_from_memory_with_format(&bytes, image::ImageFormat::Gif),
        _ => {
            return image_format(ext).map(|f| Arc::new(gpui_kit::Image::from_bytes(f, bytes)));
        }
    };
    let img = decoded.ok()?;
    if img.width() <= THUMB_SIDE && img.height() <= THUMB_SIDE {
        return png(img);
    }
    png(img.thumbnail(THUMB_SIDE, THUMB_SIDE))
}

/// An SVG drawn at most `THUMB_SIDE` wide or high (the system's fonts loaded once).
fn svg_small(bytes: &[u8]) -> Option<image::DynamicImage> {
    use resvg::{tiny_skia, usvg};
    static FONTS: std::sync::OnceLock<Arc<usvg::fontdb::Database>> = std::sync::OnceLock::new();
    let fonts = FONTS.get_or_init(|| {
        let mut db = usvg::fontdb::Database::new();
        db.load_system_fonts();
        Arc::new(db)
    });
    let opt = usvg::Options {
        fontdb: fonts.clone(),
        ..Default::default()
    };
    let tree = usvg::Tree::from_data(bytes, &opt).ok()?;
    let size = tree.size();
    let scale = (THUMB_SIDE as f32 / size.width().max(size.height())).min(4.);
    let (w, h) = (
        ((size.width() * scale).ceil() as u32).max(1),
        ((size.height() * scale).ceil() as u32).max(1),
    );
    let mut pix = tiny_skia::Pixmap::new(w, h)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pix.as_mut(),
    );
    // tiny-skia keeps premultiplied colours.
    let mut rgba = pix.take();
    for px in rgba.as_chunks_mut::<4>().0 {
        let a = u32::from(px[3]);
        if a > 0 && a < 255 {
            for c in &mut px[..3] {
                *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    image::RgbaImage::from_raw(w, h, rgba).map(image::DynamicImage::ImageRgba8)
}

// ---------- drawing ----------

/// The uploads under way, at the bottom of the sidebar.
pub fn uploads_line(s: &Session, t: &Tokens) -> Option<AnyElement> {
    let ups = &s.library.files.uploads;
    if ups.is_empty() {
        return None;
    }
    let (done, total): (u64, u64) = ups
        .iter()
        .fold((0, 0), |(a, b), u| (a + u.done, b + u.total.max(1)));
    let left = ups.iter().filter(|u| u.done < u.total).count();
    let pct = (done as f32 / total.max(1) as f32).clamp(0., 1.);
    Some(
        div()
            .id("lib-uploads")
            .px(px(8.))
            .py(px(6.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .text_size(TEXT_SM)
            .text_color(t.text_muted)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(icon("upload", 13., t.text_muted))
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .child(crate::trf!("Uploading {} files", left.max(1))),
                    )
                    .child(format!("{}%", (pct * 100.).round() as u32)),
            )
            .child(
                div()
                    .h(px(3.))
                    .w_full()
                    .rounded_full()
                    .bg(t.surface_active)
                    .child(
                        div()
                            .h_full()
                            .rounded_full()
                            .bg(t.accent_text)
                            .w(gpui_kit::relative(pct)),
                    ),
            )
            .test_support()
            .into_any_element(),
    )
}

/// A file's line in a folder (mockup Lib-Files): name, size, modified, by, used in.
/// A column of a folder's list (D-183): `w` wide while there is room, narrower (its text cut
/// with « … ») when there is not; the name keeps at least 150 px.
pub fn list_col(w: f32) -> gpui_kit::Div {
    div()
        .flex_basis(px(w))
        .flex_shrink(1.)
        .min_w(px(36.))
        .truncate()
}

/// The name column of a folder's list: what is left, at least 150 px (D-183).
pub fn name_col() -> gpui_kit::Div {
    div().flex_1().min_w(px(150.))
}

/// `uses`: where each file is shown (`uses_index`, made once for the whole list).
pub fn file_row(
    s: &Session,
    id: PageId,
    uses: &HashMap<PageId, Vec<PageId>>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let Some(n) = s.library.nodes.get(&id) else {
        return div().into_any_element();
    };
    let Some(info) = n.meta.file.as_ref() else {
        return div().into_any_element();
    };
    let ty = FileType::of(&info.ext);
    let selected = s.library.files.selected == Some(id);
    let used = uses.get(&id).map_or(&[][..], Vec::as_slice);
    let by = n
        .meta
        .author
        .map(|m| super::agenda::person_name(s, &cleis_core::work::Person::Member(m)))
        .unwrap_or_default();
    div()
        .id(SharedString::from(format!("lib-file-{id}")))
        .h(px(38.))
        .flex()
        .items_center()
        .gap(px(12.))
        .px(px(8.))
        .border_t_1()
        .border_color(t.line)
        .cursor_pointer()
        .when(selected, |d| d.bg(t.accent_soft))
        .when(!selected, |d| d.hover(|d| d.bg(t.surface_hover)))
        .child(
            name_col()
                .flex()
                .items_center()
                .gap(px(9.))
                .font_weight(W_MEDIUM)
                .child(icon(ty.icon(), 15., t.text_muted))
                .child(div().truncate().child(n.meta.title.clone())),
        )
        .child(
            list_col(80.)
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(size_text(info.size)),
        )
        .child(
            list_col(110.)
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(crate::format::date(n.meta.updated)),
        )
        .child(
            list_col(120.)
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(by),
        )
        .child(
            list_col(150.)
                .text_size(TEXT_SM)
                .text_color(if used.is_empty() {
                    t.text_faint
                } else {
                    t.text_muted
                })
                .child(match used.first() {
                    Some(p) => title_of(&s.library, *p),
                    None => "—".to_owned(),
                }),
        )
        .on_click(cx.listener(move |this, ev: &gpui_kit::ClickEvent, _, cx| {
            if ev.click_count() >= 2 {
                this.open_file(id, cx);
            } else if let Some(s) = this.session() {
                s.library.files.selected = Some(id);
                cx.notify();
            }
        }))
        .on_mouse_down(
            MouseButton::Right,
            super::ctx::on_right(super::ctx::CtxTarget::Lib(Some(id), Some(n.space)), cx),
        )
        .test_support()
        .into_any_element()
}

/// The panel of the file chosen in a folder (mockup Lib-Files): its preview, its name, Open,
/// where it is shown, where it is kept, its protection.
pub fn file_panel(
    s: &Session,
    id: PageId,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Option<AnyElement> {
    let n = s.library.nodes.get(&id)?;
    let info = n.meta.file.clone()?;
    let ty = FileType::of(&info.ext);
    let pic = thumb(s, id, cx);
    let used = used_in(s, id);
    let (prot, from) = protection_of(s, id);
    let path: Vec<String> = super::library::path_of(&s.library, id)
        .into_iter()
        .filter(|p| *p != id)
        .map(|p| title_of(&s.library, p))
        .collect();
    let mut details = div().flex().flex_col().gap(px(6.));
    for p in &used {
        let p = *p;
        details = details.child(
            div()
                .id(SharedString::from(format!("lib-file-used-{p}")))
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(icon("link", 13., t.text_muted))
                .child(tr("Shown in"))
                .child(
                    div()
                        .id(SharedString::from(format!("lib-file-usedlink-{p}")))
                        .text_color(t.accent_text)
                        .cursor_pointer()
                        .hover(|d| d.underline())
                        .child(title_of(&s.library, p)),
                )
                .on_click(cx.listener(move |this, _, window, cx| this.open_page(p, window, cx)))
                .test_support(),
        );
    }
    details = details
        .child(
            div()
                .flex()
                .items_start()
                .gap(px(8.))
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(icon("folder", 13., t.text_muted))
                .child(div().flex_1().child(if path.is_empty() {
                    tr("At the top of the section").to_owned()
                } else {
                    path.join(" / ")
                })),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(icon(
                    if prot == Protection::Encrypted {
                        "lock"
                    } else {
                        "unlock"
                    },
                    13.,
                    t.text_muted,
                ))
                .child(match (prot, from) {
                    (Protection::Readable, Some(f)) if f != id => {
                        crate::trf!("Readable · like {}", title_of(&s.library, f))
                    }
                    (Protection::Encrypted, Some(f)) if f != id => {
                        crate::trf!("Encrypted · like {}", title_of(&s.library, f))
                    }
                    (Protection::Readable, _) => tr("Readable").to_owned(),
                    (Protection::Encrypted, _) => tr("Encrypted").to_owned(),
                }),
        );
    let model = ty == FileType::Model;
    Some(
        crate::ui::resizable(
            div()
                .id("lib-file-panel")
                .w(crate::ui::panel_width(s, "library-file", px(320.)))
                .flex_none()
                .h_full()
                .flex()
                .flex_col()
                .border_l_1()
                .border_color(t.line)
                .map(|d| crate::ui::side_bg(d, "lib-file", s, t))
                .child(
                    div()
                        .id("lib-file-preview")
                        .h(px(220.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(t.bg)
                        .overflow_hidden()
                        .cursor_pointer()
                        .child(match pic {
                            Some(img) => gpui_kit::img(img)
                                .max_w_full()
                                .max_h(px(220.))
                                .into_any_element(),
                            None => icon(ty.icon(), 48., t.text_faint).into_any_element(),
                        })
                        .on_click(cx.listener(move |this, _, _, cx| this.open_file(id, cx)))
                        .test_support(),
                )
                .child(
                    div()
                        .p(px(14.))
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(div().font_weight(W_STRONG).child(n.meta.title.clone()))
                        .child(
                            div()
                                .text_size(TEXT_SM)
                                .text_color(t.text_faint)
                                .child(format!("{} · {}", tr(ty.name()), size_text(info.size))),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(px(6.))
                                .child(
                                    button("lib-file-open", t, BtnKind::Default, false)
                                        .child(icon("expand", 13., t.text_muted))
                                        .child(tr("Open"))
                                        .on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                this.open_file(id, cx)
                                            }),
                                        )
                                        .test_support(),
                                )
                                .child(
                                    button("lib-file-system", t, BtnKind::Default, false)
                                        .child(if model {
                                            tr("Open in Obview 3D")
                                        } else {
                                            tr("Open with…")
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.open_with_system(id, model, cx)
                                        }))
                                        .test_support(),
                                )
                                .child(
                                    icon_button("lib-file-save", t, "download", true)
                                        .tooltip(tip(tr("Save a copy…")))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.save_file_copy(id, cx)
                                        }))
                                        .test_support(),
                                ),
                        )
                        .child(div().h(px(1.)).bg(t.line).my(px(4.)))
                        .child(details),
                ),
            crate::ui::PanelDrag {
                key: "library-file",
                right: true,
                min: 240.,
                max: 560.,
            },
            t,
            cx,
        )
        .into_any_element(),
    )
}

/// The viewer (mockup Lib-Viewer): over the Library, the file shown by its kind, the files of
/// its folder below; ← → for the others, Esc closes.
pub fn viewer(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<AnyElement> {
    // A viewer being closed is drawn a moment longer, fading (03/12/2026).
    let (v, out) = match (&s.library.files.viewer, &s.library.files.closing) {
        (Some(v), _) => (v, None),
        (None, Some((v, since))) => (v, Some(*since)),
        _ => return None,
    };
    let id = v.file;
    let n = s.library.nodes.get(&id)?;
    let info = n.meta.file.clone()?;
    let ty = FileType::of(&info.ext);
    let all = siblings(s, id);
    let at = all.iter().position(|x| *x == id).unwrap_or(0);
    let path: Vec<String> = super::library::path_of(&s.library, id)
        .into_iter()
        .filter(|p| *p != id)
        .map(|p| title_of(&s.library, p))
        .collect();
    let model = ty == FileType::Model;
    // 03/12/2026: pictures and PDF pages at their own size, fitted to the view by default, a
    // zoom from 10 % to 400 %.
    let size: Option<(f32, f32)> = match &v.content {
        Content::Image(i) => size_of(i),
        Content::Pdf(p, _) => p.first().and_then(|i| size_of(i)),
        _ => None,
    };
    let pdf = matches!(v.content, Content::Pdf(..));
    let picture = matches!(v.content, Content::Image(..));
    // The strip's height as it slides in or out (hidden: 0, the file takes its room).
    let strip_frac = {
        let mut st = s.library.files.strip.borrow_mut();
        if !st.ready {
            st.ready = true;
            st.shown = Glide::still(if s.prefs.library.no_strip { 0. } else { 1. });
        }
        st.shown.value()
    };
    let strip_h = if all.len() > 1 { 84. * strip_frac } else { 0. };
    // 03/12/2026 (user's request): the window takes the file's proportions, between a floor and
    // 85 % of the view, and keeps its size while zooming (only what it shows changes).
    let (area_w, area_h) = VIEW_AREA
        .with(|a| a.get())
        .unwrap_or((s.win_w, s.win_h - 80.));
    // Mockup 59k: a size given by dragging the window's edges, kept for the next file.
    let custom = s
        .prefs
        .library
        .viewer_size
        .filter(|_| !v.full)
        .map(|(w, h)| {
            (
                (w as f32).clamp(POP_MIN.0, (area_w - ARROWS_ROOM - 16.).max(POP_MIN.0)),
                (h as f32).clamp(POP_MIN.1, (area_h - 16.).max(POP_MIN.1)),
            )
        });
    let (avail_w, avail_h) = if v.full {
        (area_w - 48., area_h - 44. - strip_h - 48.)
    } else if let Some((w, h)) = custom {
        (w - 48., h - 44. - strip_h - 48.)
    } else {
        (
            area_w * POP_SHARE - 48.,
            area_h * POP_SHARE - 44. - strip_h - 48.,
        )
    };
    let fit = size.map(|(w, h)| {
        let by_w = (avail_w / w).max(0.05);
        if pdf {
            by_w.min(1.)
        } else {
            by_w.min((avail_h / h).max(0.05)).min(1.)
        }
    });
    let zoom = v.zoom.or(fit).unwrap_or(1.);
    // Text, tables and documents: the zoom scales their type (100 % when fitted).
    let k = if size.is_some() { 1. } else { zoom };
    let body: AnyElement = match (&v.edit, &v.content) {
        (Some(e), _) => edit_view(v, e, &info.ext, t, cx),
        (None, c) => match c {
            Content::Loading => div()
                .text_color(t.text_muted)
                .child(tr("Opening…"))
                .into_any_element(),
            Content::Error(e) => div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(10.))
                .text_color(t.text_muted)
                .child(icon("warn", 28., t.warning_text))
                .child(e.clone())
                .into_any_element(),
            // Mockup 64a: an SVG's source, in the code view.
            Content::Image(_) if super::code_view::code_shown(v, &info.ext) => {
                super::code_view::code_body(v, t, cx)
            }
            Content::Image(img) => {
                // 03/12/2026: the wheel zooms around the pointer, a drag moves the picture.
                let (w, h) = size.unwrap_or((800., 600.));
                let (px_, py_) = v.pan;
                div()
                    .on_children_prepainted(|b, _, _| {
                        if let Some(b) = b.first() {
                            let c = b.center();
                            STAGE.with(|s| s.set((f32::from(c.x), f32::from(c.y))));
                        }
                    })
                    .id("viewer-scroll")
                    .size_full()
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor(if v.drag.is_some() {
                        gpui_kit::CursorStyle::ClosedHand
                    } else {
                        gpui_kit::CursorStyle::OpenHand
                    })
                    .on_scroll(cx.listener(move |this, ev: &gpui_kit::ScrollEvent, _, cx| {
                        let dy = f32::from(ev.delta.pixel_delta(px(20.)).y);
                        if dy != 0. {
                            let at = (f32::from(ev.position.x), f32::from(ev.position.y));
                            this.viewer_zoom_by((dy * 0.0025).exp(), Some(at), zoom, cx);
                        }
                    }))
                    .on_mouse_down(
                        gpui_kit::MouseButton::Left,
                        cx.listener(|this, ev: &gpui_kit::MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            if let Some(v) =
                                this.session().and_then(|s| s.library.files.viewer.as_mut())
                            {
                                v.drag = Some((
                                    (f32::from(ev.position.x), f32::from(ev.position.y)),
                                    v.pan,
                                ));
                            }
                            cx.notify();
                        }),
                    )
                    .on_mouse_move(cx.listener(
                        move |this, ev: &gpui_kit::MouseMoveEvent, _, cx| {
                            let Some(v) =
                                this.session().and_then(|s| s.library.files.viewer.as_mut())
                            else {
                                return;
                            };
                            match (v.drag, ev.pressed_button) {
                                (Some((from, pan)), Some(gpui_kit::MouseButton::Left)) => {
                                    v.pan = (
                                        pan.0 + f32::from(ev.position.x) - from.0,
                                        pan.1 + f32::from(ev.position.y) - from.1,
                                    );
                                    if v.zoom.is_none() {
                                        v.zoom = Some(zoom);
                                    }
                                    cx.notify();
                                }
                                (Some(_), _) => {
                                    v.drag = None;
                                    cx.notify();
                                }
                                _ => {}
                            }
                        },
                    ))
                    .on_mouse_up(
                        gpui_kit::MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            if let Some(v) =
                                this.session().and_then(|s| s.library.files.viewer.as_mut())
                            {
                                v.drag = None;
                            }
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .id("viewer-picture")
                            .flex_none()
                            .relative()
                            .left(px(px_))
                            .top(px(py_))
                            .w(px(w * zoom))
                            .h(px(h * zoom))
                            // A click on the picture keeps it; around it, it closes.
                            .on_click(|_, _, cx| cx.stop_propagation())
                            .child(
                                gpui_kit::img(img.clone())
                                    .size_full()
                                    .object_fit(gpui_kit::ObjectFit::Contain),
                            ),
                    )
                    .into_any_element()
            }
            Content::Pdf(pages, total) => {
                let mut col = div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(16.))
                    .py(px(24.));
                let width = size.map_or(820., |(w, _)| w) * zoom;
                for (i, p) in pages.iter().enumerate() {
                    let img = gpui_kit::img(p.clone()).w(px(width)).into_any_element();
                    col = col.child(super::pdf_view::page(&v.pdf, i, img, width, t, cx));
                }
                if pages.len() < (*total).min(PDF_PAGES) {
                    col = col.child(
                        div()
                            .text_color(t.text_muted)
                            .child(tr("Drawing the pages…")),
                    );
                }
                div()
                    .id("viewer-pdf")
                    .size_full()
                    .overflow_scroll()
                    .track_scroll(&PDF_SCROLL.with(|h| h.clone()))
                    .on_scroll(ctrl_zoom(zoom, cx))
                    .child(div().min_w_full().flex().justify_center().child(col))
                    .into_any_element()
            }
            Content::Text(text) => match cleis_core::code::rendering(&info.ext) {
                // 07/12/2026: an HTML page as it is (styles and scripts), by the web view.
                Some(cleis_core::code::Rendering::Html)
                    if !v.code_view && super::code_view::web_shows(s, text) =>
                {
                    super::code_view::web_body(s, t)
                }
                Some(cleis_core::code::Rendering::Html) if !v.code_view => {
                    super::code_view::html_static("viewer-preview", text, v.file, k, t, cx)
                }
                Some(kind) if !v.code_view => {
                    super::code_view::preview("viewer-preview", kind, text, k, t)
                }
                _ => super::code_view::code_body(v, t, cx),
            },
            Content::Sheet(sheets) => sheet_view(sheets, v.sheet, k, zoom, t, cx),
            Content::Word(w) => super::word_view::body(v, w, k, t, cx),
            Content::Slides(d) => {
                super::slide_view::body(v, d, (avail_w, avail_h), (s.win_w, s.win_h), t, cx)
            }
            Content::Media(d) => super::media_view::body(v, d, s, t, cx),
            Content::PdfText(_) => div().into_any_element(),
            Content::System => div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(12.))
                .child(icon(ty.icon(), 56., t.text_faint))
                .child(div().font_weight(W_STRONG).child(n.meta.title.clone()))
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .child(format!("{} · {}", tr(ty.name()), size_text(info.size))),
                )
                .child(
                    button("viewer-system-open", t, BtnKind::Primary, false)
                        .child(if model {
                            tr("Open in Obview 3D")
                        } else {
                            tr("Open with…")
                        })
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.open_with_system(id, model, cx)),
                        )
                        .test_support(),
                )
                .into_any_element(),
        },
    };
    // 07/12/2026: every file of the folder (200 around the one shown), scrolled by the wheel;
    // its ring glides to the file shown and the strip scrolls it into view.
    let from = at.saturating_sub(100).min(all.len().saturating_sub(200));
    let mut row = div().relative().flex().flex_none().mx_auto().gap(px(8.));
    for (i, f) in all.iter().enumerate().skip(from).take(200) {
        let f = *f;
        let on = f == id;
        let fty = type_of(s, f);
        let pic = thumb(s, f, cx);
        let _ = on;
        row = row.child(
            div()
                .id(SharedString::from(format!("viewer-thumb-{i}")))
                .w(px(96.))
                .h(px(64.))
                .flex_none()
                .rounded(RADIUS_MD)
                .overflow_hidden()
                .bg(t.surface_raised)
                .border_color(t.line)
                .border_1()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .relative()
                .child(match pic.clone() {
                    Some(img) => gpui_kit::img(img)
                        .size_full()
                        .object_fit(gpui_kit::ObjectFit::Cover)
                        .into_any_element(),
                    None => icon(fty.icon(), 18., t.text_muted).into_any_element(),
                })
                .when(pic.is_some() && fty == FileType::Video, |d| {
                    d.child(film_mark(20.))
                })
                .on_click(cx.listener(move |this, _, _, cx| this.open_file(f, cx)))
                .test_support(),
        );
    }
    let ring_at = (at.saturating_sub(from)) as f32 * 104.;
    let ring = div()
        .absolute()
        .top_0()
        .w(px(96.))
        .h(px(64.))
        .rounded(RADIUS_MD)
        .border_2()
        .border_color(t.accent_text);
    let row = row.child(crate::ui::move_to(
        "viewer-ring",
        ring,
        crate::ui::slide_track("viewer-ring", [ring_at, 0.]),
        |d, x, _| d.left(px(x)),
    ));
    // The file shown is brought into the strip's view (it glides there).
    let strip_scroll = {
        let mut st = s.library.files.strip.borrow_mut();
        let handle = st.scroll.clone();
        let view = f32::from(handle.bounds().size.width);
        let max = f32::from(handle.max_offset().x);
        if st.centred != Some(id) && view > 0. {
            let want = -(ring_at + 48. - view / 2.).clamp(0., max.max(0.));
            if st.centred.is_some() {
                let now = f32::from(handle.offset().x);
                st.slide = Glide::still(now);
                st.slide.go(want, 260.);
            } else {
                handle.set_offset(gpui_kit::point(px(want), px(0.)));
            }
            st.centred = Some(id);
        }
        if st.slide.at.is_some() {
            let x = st.slide.value();
            handle.set_offset(gpui_kit::point(px(x), px(0.)));
            if !st.slide.moving() {
                st.slide.at = None;
            }
        }
        handle
    };
    let strip_inner = move |peek: bool, cx: &mut Context<CleisApp>| {
        div()
            .id(if peek {
                "viewer-strip-peek-in"
            } else {
                "viewer-strip"
            })
            .relative()
            .h(px(84.))
            .flex_none()
            .bg(t.surface)
            .border_t_1()
            .border_color(t.line)
            // The wheel scrolls the strip only, never what is behind it (07/12/2026).
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .id(if peek {
                        "viewer-strip-scroll-peek"
                    } else {
                        "viewer-strip-scroll"
                    })
                    .size_full()
                    .flex()
                    .items_center()
                    .px(px(14.))
                    .overflow_x_scroll()
                    .track_scroll(&strip_scroll)
                    .child(row),
            )
            // The tab on its top edge: hide it (docked), keep it (peeked at).
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .id(if peek {
                                "viewer-strip-keep"
                            } else {
                                "viewer-strip-hide"
                            })
                            .w(px(40.))
                            .h(px(14.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_b(RADIUS_SM)
                            .bg(t.surface_raised)
                            .border_1()
                            .border_t_0()
                            .border_color(t.line)
                            .cursor_pointer()
                            .hover(|d| d.bg(t.surface_hover))
                            .child(icon(
                                if peek { "chevronU" } else { "chevron" },
                                11.,
                                t.text_muted,
                            ))
                            .tooltip(tip(tr(if peek {
                                "Keep the files shown"
                            } else {
                                "Hide the files"
                            })))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.strip_set(peek, cx)
                            }))
                            .test_support(),
                    ),
            )
            .on_click(|_, _, cx| cx.stop_propagation())
            .test_support()
    };
    let (shown_target, peek_v, peek_target, arrow_v) = {
        let st = s.library.files.strip.borrow();
        (
            st.shown.target(),
            st.peek.value(),
            st.peek.target(),
            st.arrow.value(),
        )
    };
    let hidden = all.len() > 1 && shown_target < 0.5 && strip_h < 0.5;
    let peeking = hidden && (peek_v > 0.01 || peek_target > 0.5);
    let mut docked = None;
    let mut peeked = None;
    if all.len() > 1 && strip_h > 0.5 {
        docked = Some(
            div()
                .h(px(strip_h))
                .flex_none()
                .overflow_hidden()
                .child(strip_inner(false, cx)),
        );
    } else if peeking {
        peeked = Some(
            div()
                .id("viewer-strip-peek")
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(-84. * (1. - peek_v)))
                .occlude()
                .shadow_lg()
                .on_hover(cx.listener(|this, hovered: &bool, _, cx| this.strip_over(*hovered, cx)))
                .child(strip_inner(true, cx))
                .test_support(),
        );
    }
    // Hidden: a band at the bottom shows the arrow when the pointer comes; a second more there
    // and the strip comes over the file, gone again once the pointer leaves it.
    let zone = hidden.then(|| {
        div()
            .id("viewer-strip-zone")
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            // 60 % lower than the first 56 px (07/12/2026): a film's controls stay reachable.
            .h(px(23.))
            .flex()
            .items_end()
            .justify_center()
            .pb(px(2.))
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| this.strip_zone(*hovered, cx)))
            .child(
                div()
                    .id("viewer-strip-show")
                    .opacity(arrow_v)
                    .when(arrow_v < 0.02, |d| d.invisible())
                    .w(px(44.))
                    .h(px(19.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(t.surface_raised)
                    .border_1()
                    .border_color(t.line_strong)
                    .shadow_lg()
                    .cursor_pointer()
                    .hover(|d| d.bg(t.surface_hover))
                    .child(icon("chevronU", 13., t.text))
                    .tooltip(tip(tr("Show the files")))
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.strip_set(true, cx)
                    }))
                    .test_support(),
            )
            .test_support()
    });

    // 07/12/2026: over the whole view the arrows sit on the document's edges; around the window
    // they stand outside it, never over it (`outside`).
    let nav = |id: &'static str,
               ico: &'static str,
               by: i32,
               left: bool,
               outside: bool,
               cx: &mut Context<CleisApp>| {
        div()
            .when(!outside, |d| {
                d.absolute()
                    .top(gpui_kit::relative(0.5))
                    .when(left, |d| d.left(px(12.)))
                    .when(!left, |d| d.right(px(12.)))
            })
            .child(
                icon_button(id, t, ico, false)
                    .tooltip(tip(tr(if by < 0 { "Previous" } else { "Next" })))
                    .size(px(34.))
                    .bg(t.surface_raised)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.viewer_step(by, cx)
                    }))
                    .test_support(),
            )
    };
    let head = div()
        .h(px(44.))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(10.))
        .px(px(12.))
        .bg(t.surface)
        .border_b_1()
        .border_color(t.line)
        .child(icon(ty.icon(), 15., t.text_muted))
        .child(
            div()
                .font_weight(W_STRONG)
                .truncate()
                .child(n.meta.title.clone()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(TEXT_SM)
                .text_color(t.text_faint)
                .child(format!(
                    "{}{}",
                    if path.is_empty() {
                        String::new()
                    } else {
                        format!("{} · ", path.join(" / "))
                    },
                    crate::trf!("{} of {}", at + 1, all.len().max(1))
                )),
        )
        // Mockup 64f: Find in a PDF, before its zoom.
        .children(super::pdf_view::find_box(&v.pdf, t))
        .when(
            !matches!(
                v.content,
                Content::Loading | Content::Error(_) | Content::System | Content::Slides(_) | Content::Media(_)
            ) && v.edit.is_none()
                // Mockup 64b: the code view has no zoom (Ctrl + wheel is the editor's).
                && !super::code_view::code_shown(v, &info.ext),
            |d| d.child(zoom_controls(zoom, v.zoom.is_none(), t, cx)),
        )
        .children(type_tools(s, v, &info, size, zoom, t, cx))
        .child(
            button("viewer-open", t, BtnKind::Default, false)
                .child(if model {
                    tr("Open in Obview 3D")
                } else {
                    tr("Open with…")
                })
                .on_click(cx.listener(move |this, _, _, cx| this.open_with_system(id, model, cx)))
                .test_support(),
        )
        .child(
            icon_button("viewer-save", t, "download", false)
                .tooltip(tip(tr("Save a copy…")))
                .on_click(cx.listener(move |this, _, _, cx| this.save_file_copy(id, cx)))
                .test_support(),
        )
        .child(
            icon_button(
                "viewer-full",
                t,
                if v.full { "shrink" } else { "expand" },
                false,
            )
            .tooltip(tip(tr(if v.full { "Smaller" } else { "Full screen" })))
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(v) = this.session().and_then(|s| s.library.files.viewer.as_mut()) {
                    v.full = !v.full;
                }
                cx.notify();
            }))
            .test_support(),
        )
        .child(
            icon_button("viewer-close", t, "x", false)
                .tooltip(tip(tr("Close (Esc)")))
                .on_click(cx.listener(|this, _, _, cx| this.close_viewer(cx)))
                .test_support(),
        );
    // Text, sheets and documents fill the view: a click in them keeps it open.
    let fills = matches!(
        v.content,
        Content::Text(_)
            | Content::Sheet(_)
            | Content::Word(_)
            | Content::Slides(_)
            | Content::System
    );
    let body = if fills {
        div()
            .id("viewer-doc")
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(body)
            .into_any_element()
    } else {
        body
    };
    let panel = div()
        .relative()
        .flex()
        .flex_col()
        .bg(t.bg)
        .child(head)
        .child(
            div()
                .id("viewer-area")
                .flex_1()
                .min_h_0()
                .relative()
                .flex()
                .items_center()
                .justify_center()
                // 03/12/2026: a click beside the document closes it, as the cross does.
                .on_click(cx.listener(|this, _, _, cx| this.close_viewer(cx)))
                // 07/12/2026 (animations): another file slides in from its side; what was
                // being read fades in once it is.
                .child({
                    let loaded = !matches!(v.content, Content::Loading);
                    let came = s.library.files.came;
                    let held = |el: AnyElement| {
                        div()
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(el)
                    };
                    let read = crate::ui::fade_in(&format!("vc-{}-{loaded}", v.file), held(body));
                    let key = format!("vf-{}", v.file);
                    let moving: AnyElement = if came == 0. {
                        held(read.into_any_element()).into_any_element()
                    } else {
                        crate::ui::tab_in(key, -came, held(read.into_any_element()))
                            .into_any_element()
                    };
                    div().absolute().inset_0().child(moving)
                })
                // Audit of 09/12 (point 9): the arrows inside the window, on its edges, in both
                // sizes (outside it, they lay over the tree and the page's text).
                .when(at > 0, |d| {
                    d.child(nav("viewer-prev", "chevronL", -1, true, false, cx))
                })
                .when(at + 1 < all.len(), |d| {
                    d.child(nav("viewer-next", "chevronR", 1, false, false, cx))
                }),
        )
        .children(docked)
        .children(zone)
        .children(peeked);
    // 03/12/2026: one layout for the window over the page and the whole view; ⤢ makes it
    // grow from one to the other (a spring kept by its id), it opens rising into place and
    // fades away when closed.
    let (max_w, max_h) = (
        (area_w * POP_SHARE)
            .min(area_w - ARROWS_ROOM - 16.)
            .max(POP_MIN.0),
        (area_h * POP_SHARE).max(POP_MIN.1),
    );
    let fitted = fit.unwrap_or(1.);
    let (pop_w, pop_h) = match size {
        Some((w, h)) => {
            let ww = (w * fitted + 48.).clamp(POP_MIN.0, max_w);
            let hh = if pdf {
                max_h
            } else {
                (h * fitted + 48. + 44. + strip_h).clamp(POP_MIN.1, max_h)
            };
            (ww, hh)
        }
        None => (max_w.min(1100.), max_h.min(820.)),
    };
    let (pop_w, pop_h) = custom.unwrap_or((pop_w, pop_h));
    let panel = panel.when(!v.full, |d| d.children(size_grips(pop_w, pop_h, t, cx)));
    let _ = picture;
    let to = if v.full { 1. } else { 0. };
    let spring = gpui_kit::SpringAnimation::new(gpui_kit::SpringConfig::new(420., 41., 1.)).to(to);
    let radius = f32::from(RADIUS_LG);
    let line = t.line_strong;
    let frame = div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .with_spring("viewer-morph", spring, move |f, p| {
            let p = p.clamp(0., 1.);
            let lerp = |a: f32, b: f32| a + (b - a) * p;
            f.child(
                panel
                    .id("viewer-window")
                    .flex_none()
                    .w(px(lerp(pop_w, area_w)))
                    .h(px(lerp(pop_h, area_h)))
                    .max_w_full()
                    .max_h_full()
                    .rounded(px(lerp(radius, 0.)))
                    .overflow_hidden()
                    .when(p < 0.98, |d| d.border_1().border_color(line).shadow_lg())
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .test_support(),
            )
        });
    let layer = div()
        .absolute()
        .inset_0()
        .on_children_prepainted(|b, _, _| {
            if let Some(b) = b.first() {
                let size = (f32::from(b.size.width), f32::from(b.size.height));
                VIEW_AREA.with(|a| a.set(Some(size)));
            }
        })
        .bg(gpui_kit::black().opacity(0.45))
        .on_drag_move::<SizeDrag>(cx.listener(
            |this, ev: &gpui_kit::DragMoveEvent<SizeDrag>, _, cx| {
                let Some(s) = this.session() else { return };
                let Some(((x0, y0), (w0, h0), (right, bottom))) = s.library.files.sizing else {
                    return;
                };
                s.library.files.sizing_moved = true;
                // The window stays centred: each edge moves by what the pointer moved, the
                // other with it.
                let p = ev.event.position;
                let (dx, dy) = (f32::from(p.x) - x0, f32::from(p.y) - y0);
                let w = if right { w0 + 2. * dx } else { w0 };
                let h = if bottom { h0 + 2. * dy } else { h0 };
                s.prefs.library.viewer_size =
                    Some((w.max(POP_MIN.0) as u32, h.max(POP_MIN.1) as u32));
                cx.notify();
            },
        ))
        .child(frame)
        .children(super::pdf_view::menu(&v.pdf, t, cx));
    use gpui_kit::AnimationExt;
    if let Some(since) = out {
        // Closing: the same view fading and sinking a little, no longer taking clicks.
        return Some(
            layer
                .id("lib-viewer-out")
                .with_animation(
                    gpui_kit::ElementId::Name(format!("viewer-out-{since:?}").into()),
                    gpui_kit::Animation::new(std::time::Duration::from_millis(crate::ui::LEAVE_MS))
                        .with_easing(gpui_kit::ease_out_quint()),
                    |d, v| d.opacity(1. - v).mt(px(v * 8.)),
                )
                .into_any_element(),
        );
    }
    Some(
        layer
            .id("lib-viewer")
            .occlude()
            // The veil around the window closes it (03/12/2026), not the end of a resize.
            .on_click(cx.listener(|this, _, _, cx| {
                let resized =
                    this.session().is_some_and(|s| {
                        s.library.files.sizing.is_some()
                            || s.library.files.sized_at.take().is_some_and(|t| {
                                t.elapsed() < std::time::Duration::from_millis(400)
                            })
                    });
                if !resized {
                    this.close_viewer(cx)
                }
            }))
            .test_support()
            .with_animation(
                "viewer-in",
                gpui_kit::Animation::new(std::time::Duration::from_millis(crate::ui::PAGE_MS))
                    .with_easing(gpui_kit::ease_out_quint()),
                |d, v| d.opacity(v).mt(px((1. - v) * 10.)),
            )
            .into_any_element(),
    )
}

/// Find (mockup 64f): the PDF scrolled to page `page`.
pub fn scroll_pdf_to(page: usize) {
    if let Some(dy) = super::pdf_view::page_offset(page) {
        PDF_SCROLL.with(|h| h.set_offset(gpui_kit::point(px(0.), px(-(dy - 16.).max(0.)))));
    }
}

thread_local! {
    /// The size of the view the viewer covers, measured at the last drawing: the target of ⤢.
    static VIEW_AREA: std::cell::Cell<Option<(f32, f32)>> = const { std::cell::Cell::new(None) };
    /// The PDF's scrolling, for the page shown (mockup 59k).
    static PDF_SCROLL: gpui_kit::ScrollHandle = gpui_kit::ScrollHandle::new();
    /// The centre of the picture's stage (window pixels), for a zoom around the pointer.
    static STAGE: std::cell::Cell<(f32, f32)> = const { std::cell::Cell::new((0., 0.)) };
}

/// The viewer's window: at most this share of the view, at least this size (03/12/2026).
const POP_SHARE: f32 = 0.85;
/// An arrow beside the window, and the gap between them (07/12/2026: outside the window).
const ARROW_SLOT: f32 = 34.;
const ARROW_GAP: f32 = 12.;
/// What the two arrows take beside the window.
const ARROWS_ROOM: f32 = 2. * (ARROW_SLOT + 2. * ARROW_GAP);
const POP_MIN: (f32, f32) = (560., 360.);

/// Ctrl (⌘ on a Mac) + wheel zooms a PDF, a text, a table or a document; the wheel alone scrolls.
fn ctrl_zoom(
    zoom: f32,
    cx: &mut Context<CleisApp>,
) -> impl Fn(&gpui_kit::ScrollEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static {
    cx.listener(move |this, ev: &gpui_kit::ScrollEvent, _, cx| {
        if !ev.modifiers.secondary(cx) {
            return;
        }
        let dy = f32::from(ev.delta.pixel_delta(px(20.)).y);
        if dy != 0. {
            cx.stop_propagation();
            this.viewer_zoom_by((dy * 0.0025).exp(), None, zoom, cx);
        }
    })
}

impl CleisApp {
    /// Zooms the viewer by `by` from `from` (the zoom shown); a picture keeps the point under
    /// the pointer `at` in place.
    pub fn viewer_zoom_by(
        &mut self,
        by: f32,
        at: Option<(f32, f32)>,
        from: f32,
        cx: &mut Context<Self>,
    ) {
        let Some(v) = self.session().and_then(|s| s.library.files.viewer.as_mut()) else {
            return;
        };
        let to = (from * by).clamp(ZOOM_MIN, ZOOM_MAX);
        if let Some((x, y)) = at {
            let (cx0, cy0) = STAGE.with(|s| s.get());
            let (ax, ay) = (x - cx0, y - cy0);
            let r = to / from;
            v.pan = (ax - (ax - v.pan.0) * r, ay - (ay - v.pan.1) * r);
        }
        v.zoom = Some(to);
        cx.notify();
    }
}

/// Fit and the zoom slider of the viewer (03/12/2026).
fn zoom_controls(zoom: f32, fitted: bool, t: &Tokens, cx: &mut Context<CleisApp>) -> AnyElement {
    let frac = ((zoom - ZOOM_MIN) / (ZOOM_MAX - ZOOM_MIN)).clamp(0., 1.);
    let set = |this: &mut CleisApp, z: Option<f32>, cx: &mut Context<CleisApp>| {
        if let Some(v) = this.session().and_then(|s| s.library.files.viewer.as_mut()) {
            v.zoom = z;
            if z.is_none() {
                v.pan = (0., 0.);
            }
        }
        cx.notify();
    };
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(
            button("viewer-fit", t, BtnKind::Ghost, true)
                .when(fitted, |d| d.bg(t.accent_soft))
                .child(tr("Fit"))
                .tooltip(tip(tr("Fit to the view")))
                .on_click(cx.listener(move |this, _, _, cx| set(this, None, cx)))
                .test_support(),
        )
        .child(
            div()
                .id("viewer-zoom")
                .w(px(ZOOM_TRACK))
                .h(px(20.))
                .relative()
                .cursor_pointer()
                .tooltip(tip(tr("Zoom")))
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(9.))
                        .h(px(2.))
                        .rounded_full()
                        .bg(t.line_strong),
                )
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .top(px(9.))
                        .h(px(2.))
                        .w(px(ZOOM_TRACK * frac))
                        .rounded_full()
                        .bg(t.primary),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(4.))
                        .left(px(ZOOM_TRACK * frac - 6.))
                        .size(px(12.))
                        .rounded_full()
                        .bg(t.text)
                        .border_1()
                        .border_color(t.line_strong),
                )
                .on_drag(ZoomDrag, |_, _, _, cx| cx.new(|_| super::dnd::NoGhost))
                .on_drag_move::<ZoomDrag>(cx.listener(
                    move |this, ev: &gpui_kit::DragMoveEvent<ZoomDrag>, _, cx| {
                        let x = f32::from(ev.event.position.x - ev.bounds.left());
                        let f = (x / ZOOM_TRACK).clamp(0., 1.);
                        let z = ZOOM_MIN + f * (ZOOM_MAX - ZOOM_MIN);
                        set(this, Some((z * 20.).round() / 20.), cx);
                    },
                ))
                .on_click(|_, _, cx| cx.stop_propagation())
                .test_support(),
        )
        .child(
            div()
                .w(px(40.))
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(format!("{} %", (zoom * 100.).round())),
        )
        .into_any_element()
}

fn sheet_view(
    sheets: &[(String, Vec<Vec<String>>)],
    at: usize,
    k: f32,
    zoom: f32,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let at = at.min(sheets.len().saturating_sub(1));
    let Some((_, rows)) = sheets.get(at) else {
        return div().into_any_element();
    };
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut grid = div()
        .flex_none()
        .flex()
        .flex_col()
        .border_1()
        .border_color(t.line_strong);
    for (ri, r) in rows.iter().enumerate() {
        let mut line = div()
            .flex()
            .when(ri > 0, |d| d.border_t_1().border_color(t.line));
        for ci in 0..cols {
            line = line.child(
                div()
                    .w(px(140. * k))
                    .flex_none()
                    .px(px(8. * k))
                    .py(px(4. * k))
                    .when(ci > 0, |d| d.border_l_1().border_color(t.line))
                    .when(ri == 0, |d| d.bg(t.surface).font_weight(W_MEDIUM))
                    .truncate()
                    .text_size(px(13. * k))
                    .child(r.get(ci).cloned().unwrap_or_default()),
            );
        }
        grid = grid.child(line);
    }
    let mut tabs = div().flex().gap(px(2.)).px(px(16.)).pt(px(8.));
    if sheets.len() > 1 {
        for (i, (name, _)) in sheets.iter().enumerate() {
            tabs = tabs.child(
                div()
                    .id(SharedString::from(format!("viewer-sheet-{i}")))
                    .px(px(10.))
                    .h(px(26.))
                    .flex()
                    .items_center()
                    .rounded(RADIUS_SM)
                    .cursor_pointer()
                    .when(i == at, |d| d.bg(t.accent_soft).font_weight(W_STRONG))
                    .when(i != at, |d| {
                        d.text_color(t.text_muted).hover(|d| d.bg(t.surface_hover))
                    })
                    .child(name.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(v) =
                            this.session().and_then(|s| s.library.files.viewer.as_mut())
                        {
                            v.sheet = i;
                        }
                        cx.notify();
                    }))
                    .test_support(),
            );
        }
    }
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(tabs)
        .child(
            div()
                .id("viewer-sheet")
                .flex_1()
                .min_h_0()
                .overflow_scroll()
                .on_scroll(ctrl_zoom(zoom, cx))
                .p(px(16.))
                .child(div().flex().items_start().child(grid)),
        )
        .into_any_element()
}

/// The view word of a file block shown as `show` ("card", "thumb", "preview").
pub fn file_show_view(show: &str) -> Option<String> {
    match show {
        "thumb" => Some("thumb".into()),
        "preview" => None,
        _ => Some("card".into()),
    }
}

/// How a file block shows: "card" (also the one line of before 0.3.9), "thumb" or "preview".
pub fn file_show_of(view: Option<&str>) -> &'static str {
    match view {
        Some("card") | Some("link") => "card",
        Some("thumb") => "thumb",
        _ => "preview",
    }
}

/// A file shown in a page (D-157): an image or a PDF's first page with its name under it, or a
/// card (icon, name, kind, size); `line`: one line. A click opens the viewer.
pub fn file_block(s: &Session, b: &Block, t: &Tokens, cx: &mut Context<CleisApp>) -> AnyElement {
    let target = b
        .target
        .as_deref()
        .and_then(Target::parse)
        .and_then(|tg| match tg {
            Target::Page(p) => Some(p),
            _ => None,
        });
    let bid = b.id.clone();
    let Some((id, n)) = target.and_then(|p| s.library.nodes.get(&p).map(|n| (p, n))) else {
        return div()
            .id(SharedString::from(format!("blk-file-{bid}")))
            .h(px(36.))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(RADIUS_MD)
            .border_1()
            .border_color(t.line)
            .text_color(t.text_faint)
            .child(icon("file", 15., t.text_faint))
            .child(tr("File removed"))
            .into_any_element();
    };
    let Some(info) = n.meta.file.clone() else {
        return div().into_any_element();
    };
    let ty = FileType::of(&info.ext);
    let show = file_show_of(b.view.as_deref());
    let name = n.meta.title.clone();
    let caption = format!("{} · {}", tr(ty.name()), size_text(info.size));
    let open = cx.listener(move |this, _, _, cx| this.open_file(id, cx));
    // Mockup 64j: a card (its picture or icon, name, size) or a thumbnail (a small picture).
    if show != "preview" {
        let pic = thumb(s, id, cx);
        // Mockup 75d: the other kinds get a picture drawn from their start.
        let drawn = pic
            .is_none()
            .then(|| super::lib_glance::glance(s, id, cx))
            .flatten();
        let thumb_look = show == "thumb";
        let pictured = pic.is_some() || drawn.is_some();
        let face = div()
            .flex_none()
            .rounded(RADIUS_SM)
            .overflow_hidden()
            .bg(t.surface_raised)
            .flex()
            .items_center()
            .justify_center()
            .when(thumb_look, |d| d.w_full().h(px(112.)))
            .when(!thumb_look && !pictured, |d| d.size(px(34.)))
            // Mockup 75d: a card's picture at its left, wider than an icon.
            .when(!thumb_look && pictured, |d| {
                d.w(px(56.)).h(px(38.)).border_1().border_color(t.line)
            })
            .relative()
            .map(|d| match (&pic, &drawn) {
                (None, Some(g)) => d.child(super::lib_glance::face(
                    &format!("blk-glance-{bid}"),
                    g,
                    if thumb_look { 196. } else { 56. },
                    if thumb_look { 112. } else { 38. },
                    t,
                )),
                _ => match &pic {
                    Some(img) => d
                        .child(
                            gpui_kit::img(img.clone())
                                .size_full()
                                .object_fit(gpui_kit::ObjectFit::Cover),
                        )
                        .when(ty == FileType::Video, |d| {
                            d.child(film_mark(if thumb_look { 28. } else { 16. }))
                        }),
                    None => d.child(icon(
                        if ty == FileType::Video {
                            "play"
                        } else {
                            ty.icon()
                        },
                        if thumb_look { 26. } else { 15. },
                        t.text_muted,
                    )),
                },
            });
        let words = div()
            .min_w_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .text_size(TEXT_MD)
                    .font_weight(W_MEDIUM)
                    .truncate()
                    .child(name.clone()),
            )
            .child(
                div()
                    .text_size(TEXT_XS)
                    .text_color(t.text_faint)
                    .truncate()
                    .child(caption.clone()),
            );
        let card = div()
            .id(SharedString::from(format!("blk-file-{bid}")))
            .rounded(RADIUS_MD)
            .border_1()
            .border_color(t.line)
            .bg(t.surface)
            .cursor_pointer()
            .hover(|d| d.border_color(t.line_strong))
            .map(|d| {
                if thumb_look {
                    return d
                        .w(px(208.))
                        .p(px(6.))
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(face)
                        .child(div().px(px(4.)).pb(px(2.)).child(words));
                }
                d.w(px(360.))
                    .h(px(52.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(face)
                    .child(div().flex_1().min_w_0().child(words))
                    .child(
                        icon_button(
                            SharedString::from(format!("blk-file-save-{bid}")),
                            t,
                            "download",
                            true,
                        )
                        .tooltip(tip(tr("Save a copy…")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.save_file_copy(id, cx)
                        })),
                    )
            })
            .on_click(open)
            .test_support();
        return div().flex().child(card).into_any_element();
    }
    let pic = thumb(s, id, cx);
    // Its width (30/11/2026): the one dragged now, the one kept (`w:<px>`), or its own.
    let width = s
        .library
        .files
        .resizing
        .as_ref()
        .filter(|(x, _)| *x == b.id)
        .map(|(_, w)| *w)
        .or_else(|| img_view(b.view.as_deref()).0);
    // Mockup 59l: left, centre or right on its line (while dragged: where it would go).
    let placing = s
        .library
        .files
        .placing
        .as_ref()
        .filter(|(x, _)| *x == b.id)
        .map(|(_, a)| *a);
    let align = placing.unwrap_or(img_view(b.view.as_deref()).1);
    let group = SharedString::from(format!("blk-img-{bid}"));
    // 03/12/2026: the frame, its outline and its handle are the picture's own size (its width
    // over its height known from the preview), not the page's width.
    let ratio = thumb_ratio(s, id);
    let shown_w = width.or_else(|| ratio.map(|r| (480. * r).min(760.)));
    // 07/12/2026, mockup 75d: a file with a picture drawn by Cleis (code, Markdown and HTML,
    // tables, Word, slides, sounds) shown as a window on it, resized at its left, right and
    // bottom edges like a picture; a click opens it.
    if pic.is_none()
        && let Some(g) = super::lib_glance::glance(s, id, cx)
    {
        let height = s
            .library
            .files
            .resizing_h
            .as_ref()
            .filter(|(x, _)| *x == b.id)
            .map(|(_, h)| *h)
            .or_else(|| view_height(b.view.as_deref()))
            .unwrap_or(if matches!(*g, super::lib_glance::Glance::Wave(_)) {
                120.
            } else {
                320.
            });
        let w = width.unwrap_or(620.);
        let group = SharedString::from(format!("blk-prev-{bid}"));
        let edge = |side: char, cx: &mut Context<CleisApp>| {
            let bottom = side == 'b';
            // Where the press was and the size then: the drag counts from there.
            let size = if bottom { height } else { w };
            div()
                .id(SharedString::from(format!("blk-prev-edge-{side}-{bid}")))
                .absolute()
                .when(side == 'l', |d| d.left_0().top_0().bottom_0().w(px(10.)))
                .when(side == 'r', |d| d.right_0().top_0().bottom_0().w(px(10.)))
                .when(bottom, |d| d.left_0().right_0().bottom_0().h(px(10.)))
                .flex()
                .items_center()
                .justify_center()
                .when(bottom, |d| d.cursor_row_resize())
                .when(!bottom, |d| d.cursor_col_resize())
                .invisible()
                .group_hover(group.clone(), |d| d.visible())
                .child(
                    div()
                        .when(bottom, |d| d.w(px(44.)).h(px(4.)))
                        .when(!bottom, |d| d.w(px(4.)).h(px(44.)))
                        .rounded_full()
                        .bg(gpui_kit::black().opacity(0.55))
                        .border_1()
                        .border_color(gpui_kit::white().opacity(0.7)),
                )
                .tooltip(tip(tr("Drag to resize")))
                .on_mouse_down(
                    gpui_kit::MouseButton::Left,
                    cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, _, _| {
                        if let Some(s) = this.session() {
                            let at = if bottom { ev.position.y } else { ev.position.x };
                            s.library.files.resize_from = Some((f32::from(at), size));
                        }
                    }),
                )
                .on_drag(
                    PreviewResize {
                        block: b.id.clone(),
                        side,
                    },
                    |_, _, _, cx| cx.new(|_| super::dnd::NoGhost),
                )
                .on_click(|_, _, cx| cx.stop_propagation())
                .test_support()
        };
        return div()
            .id(SharedString::from(format!("blk-file-{bid}")))
            .group(group.clone())
            .w(px(w))
            .max_w_full()
            .h(px(height))
            .rounded(RADIUS_LG)
            .overflow_hidden()
            .border_1()
            .border_color(t.line)
            .bg(t.surface)
            .cursor_pointer()
            .hover(|d| d.border_color(t.line_strong))
            .relative()
            .on_drag_move::<PreviewResize>({
                let bid = bid.clone();
                cx.listener(
                    move |this, ev: &gpui_kit::DragMoveEvent<PreviewResize>, _, cx| {
                        let drag = ev.drag(cx).clone();
                        if drag.block != bid {
                            return;
                        }
                        let Some(s) = this.session() else { return };
                        let pos = ev.event.position;
                        let (along, now) = if drag.side == 'b' {
                            (f32::from(pos.y), f32::from(ev.bounds.size.height))
                        } else {
                            (f32::from(pos.x), f32::from(ev.bounds.size.width))
                        };
                        let (from, size) = *s.library.files.resize_from.get_or_insert((along, now));
                        let d = along - from;
                        match drag.side {
                            'b' => {
                                s.library.files.resizing_h =
                                    Some((bid.clone(), (size + d).clamp(80., 1600.).round()))
                            }
                            'l' => {
                                s.library.files.resizing =
                                    Some((bid.clone(), (size - d).clamp(160., 2400.).round()))
                            }
                            _ => {
                                s.library.files.resizing =
                                    Some((bid.clone(), (size + d).clamp(160., 2400.).round()))
                            }
                        }
                        cx.notify();
                    },
                )
            })
            .child({
                // 14/12/2026: an HTML file runs as it is (scripts included) in the system's web
                // view, laid over this part while the window is whole in the page; Cleis' own
                // rendering stays under it (cut by the scrolling, under a menu).
                let html = matches!(
                    *g,
                    super::lib_glance::Glance::Rendered(cleis_core::code::Rendering::Html, _)
                ) && cleis_webview::supported()
                    && !s.library.files.web_failed.get();
                let live = html
                    && s.library
                        .files
                        .inline_webs
                        .get(&b.id)
                        .is_some_and(|w| w.shown);
                let places = s.library.files.inline_places.clone();
                let key = b.id.clone();
                div()
                    .absolute()
                    .inset_0()
                    .bottom(px(30.))
                    .when(!live, |d| {
                        d.child(super::lib_glance::face(
                            &format!("blk-preview-{bid}"),
                            &g,
                            w,
                            height - 30.,
                            t,
                        ))
                    })
                    .when(html, |d| {
                        d.child(
                            gpui_kit::canvas(
                                move |bounds, _, _| {
                                    places.borrow_mut().insert(key.clone(), (id, bounds));
                                },
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .inset_0(),
                        )
                    })
            })
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(30.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .bg(t.surface_raised)
                    .border_t_1()
                    .border_color(t.line)
                    .text_size(TEXT_XS)
                    .text_color(t.text_faint)
                    .child(icon(ty.icon(), 12., t.text_faint))
                    .child(div().flex_1().truncate().child(name.clone()))
                    .child(caption.clone()),
            )
            // The whole window on the file opens it (its rendering keeps its own clicks).
            .child(
                div()
                    .id(SharedString::from(format!("blk-preview-open-{bid}")))
                    .absolute()
                    .inset_0()
                    .on_click(open),
            )
            .child(edge('l', cx))
            .child(edge('r', cx))
            .child(edge('b', cx))
            .test_support()
            .into_any_element();
    }
    match pic {
        Some(img) => div()
            .id(SharedString::from(format!("blk-file-{bid}")))
            .flex()
            .flex_col()
            .when(align == 'l', |d| d.items_start())
            .when(align == 'c', |d| d.items_center())
            .when(align == 'r', |d| d.items_end())
            .relative()
            // Dragged sideways: snaps to a third of the line, a line shows where.
            .on_drag_move::<ImgPlace>({
                let bid = bid.clone();
                cx.listener(move |this, ev: &gpui_kit::DragMoveEvent<ImgPlace>, _, cx| {
                    if ev.drag(cx).block != bid {
                        return;
                    }
                    let w = f32::from(ev.bounds.size.width).max(1.);
                    let x = f32::from(ev.event.position.x - ev.bounds.left()) / w;
                    let a = if x < 1. / 3. {
                        'l'
                    } else if x < 2. / 3. {
                        'c'
                    } else {
                        'r'
                    };
                    if let Some(s) = this.session()
                        && s.library.files.placing.as_ref().map(|p| p.1) != Some(a)
                    {
                        s.library.files.placing = Some((bid.clone(), a));
                        cx.notify();
                    }
                })
            })
            .when_some(placing, |d, a| {
                d.child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .w(px(2.))
                        .bg(t.accent_text)
                        .when(a == 'l', |d| d.left_0())
                        .when(a == 'c', |d| d.left(gpui_kit::relative(0.5)))
                        .when(a == 'r', |d| d.right_0()),
                )
            })
            .gap(px(4.))
            .child(
                div()
                    .id(SharedString::from(format!("blk-img-box-{bid}")))
                    .group(group.clone())
                    .relative()
                    .rounded(RADIUS_MD)
                    .overflow_hidden()
                    .border_1()
                    .border_color(t.line)
                    .cursor_pointer()
                    .max_w_full()
                    .when_some(shown_w, |d, w| d.w(px(w)))
                    .when_some(ratio, |d, r| d.aspect_ratio(r))
                    .when(ratio.is_none() && width.is_none(), |d| d.max_h(px(480.)))
                    .child(match ratio {
                        Some(_) => gpui_kit::img(img)
                            .size_full()
                            .object_fit(gpui_kit::ObjectFit::Contain),
                        None => gpui_kit::img(img)
                            .max_w_full()
                            .when_some(width, |d, _| d.w_full())
                            .when(width.is_none(), |d| d.max_h(px(480.)))
                            .object_fit(gpui_kit::ObjectFit::Contain),
                    })
                    // Only the picture opens it (03/12/2026), not the line beside it.
                    .on_click(open)
                    .on_drag(
                        ImgPlace {
                            block: b.id.clone(),
                        },
                        |_, _, _, cx| cx.new(|_| super::dnd::NoGhost),
                    )
                    // Its right edge dragged: wider or narrower, kept with the block.
                    .on_drag_move::<ImgResize>({
                        let bid = bid.clone();
                        cx.listener(
                            move |this, ev: &gpui_kit::DragMoveEvent<ImgResize>, _, cx| {
                                if ev.drag(cx).block != bid {
                                    return;
                                }
                                let w = f32::from(ev.event.position.x - ev.bounds.left())
                                    .clamp(80., 2400.)
                                    .round();
                                if let Some(s) = this.session() {
                                    s.library.files.resizing = Some((bid.clone(), w));
                                }
                                cx.notify();
                            },
                        )
                    })
                    .child(align_bar(&b.id, align, &group, t, cx))
                    .child(
                        div()
                            .id(SharedString::from(format!("blk-img-edge-{bid}")))
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .right_0()
                            .w(px(10.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_col_resize()
                            .invisible()
                            .group_hover(group.clone(), |d| d.visible())
                            .child(
                                div()
                                    .w(px(4.))
                                    .h(px(40.))
                                    .max_h_full()
                                    .rounded_full()
                                    .bg(gpui_kit::black().opacity(0.55))
                                    .border_1()
                                    .border_color(gpui_kit::white().opacity(0.7)),
                            )
                            .tooltip(tip(tr("Drag to resize")))
                            .on_drag(
                                ImgResize {
                                    block: b.id.clone(),
                                },
                                |_, _, _, cx| cx.new(|_| super::dnd::NoGhost),
                            )
                            .on_click(|_, _, cx| cx.stop_propagation())
                            .test_support(),
                    )
                    .test_support(),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_size(TEXT_SM)
                    .text_color(t.text_faint)
                    .child(icon(ty.icon(), 12., t.text_faint))
                    .child(name)
                    .child(div().child(size_text(info.size))),
            )
            .test_support()
            .into_any_element(),
        None => div()
            .id(SharedString::from(format!("blk-file-{bid}")))
            .w(px(420.))
            .max_w_full()
            .p(px(12.))
            .flex()
            .items_center()
            .gap(px(12.))
            .rounded(RADIUS_LG)
            .border_1()
            .border_color(t.line)
            .bg(t.surface)
            .cursor_pointer()
            .hover(|d| d.border_color(t.line_strong))
            .child(
                div()
                    .size(px(40.))
                    .flex_none()
                    .rounded(RADIUS_MD)
                    .bg(t.surface_raised)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(ty.icon(), 20., t.text_muted)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().font_weight(W_MEDIUM).truncate().child(name))
                    .child(
                        div()
                            .text_size(TEXT_SM)
                            .text_color(t.text_faint)
                            .child(caption),
                    ),
            )
            .on_click(open)
            .test_support()
            .into_any_element(),
    }
}

// ---------- media folders (D-159) ----------

/// What a media folder holds: its media folders first, then its files, as in a file browser.
pub fn media_items(s: &Session, folder: PageId) -> Vec<PageId> {
    let Some(n) = s.library.nodes.get(&folder) else {
        return vec![];
    };
    let mut kids = children(&s.library, n.space, Some(folder));
    kids.retain(|k| {
        s.library
            .nodes
            .get(k)
            .is_some_and(|c| c.meta.kind == NodeKind::File || c.meta.kind == NodeKind::Folder)
    });
    kids.sort_by_key(|k| {
        s.library
            .nodes
            .get(k)
            .is_none_or(|c| c.meta.kind != NodeKind::Folder)
    });
    kids
}

/// "6 files · 486 MB" (and its folders), everything under the folder counted.
pub fn media_summary(s: &Session, folder: PageId) -> String {
    let (mut files, mut bytes, mut folders) = (0usize, 0u64, 0usize);
    // The nodes grouped by parent once (not every node read again for each folder).
    let mut under: HashMap<PageId, Vec<(PageId, &Node)>> = HashMap::new();
    for (id, n) in &s.library.nodes {
        if let Some(p) = n.meta.parent
            && n.meta.trashed.is_none()
        {
            under.entry(p).or_default().push((*id, n));
        }
    }
    let mut todo = vec![folder];
    while let Some(f) = todo.pop() {
        for (id, n) in under.get(&f).map_or(&[][..], Vec::as_slice) {
            match n.meta.kind {
                NodeKind::File => {
                    files += 1;
                    bytes += n.meta.file.as_ref().map_or(0, |i| i.size);
                }
                NodeKind::Folder => {
                    if f == folder {
                        folders += 1;
                    }
                    todo.push(*id);
                }
                _ => {}
            }
        }
    }
    let mut out = if files == 1 {
        tr("1 file").to_owned()
    } else {
        crate::trf!("{} files", files)
    };
    if folders > 0 {
        out = format!(
            "{} · {}",
            if folders == 1 {
                tr("1 folder").to_owned()
            } else {
                crate::trf!("{} folders", folders)
            },
            out
        );
    }
    if bytes > 0 {
        out = format!("{out} · {}", size_text(bytes));
    }
    out
}

/// Where a tile is drawn: a media folder's own page (a click chooses, two open), or a page
/// that shows it (a click previews; a folder is browsed in place).
#[derive(Clone)]
pub enum TileIn {
    Folder,
    Block { block: String },
}

/// One tile of a media folder: its picture (or the sign of its kind), its name, its size.
pub fn media_tile(
    s: &Session,
    id: PageId,
    at: TileIn,
    look: FolderView,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    // Mockup 64j: big tiles, small ones, or a card (a small picture beside the name).
    let (face_h, card, small) = match look {
        FolderView::Thumbs => (58., false, true),
        FolderView::Cards => (30., true, true),
        _ => (112., false, false),
    };
    let Some(n) = s.library.nodes.get(&id) else {
        return div().into_any_element();
    };
    let folder = n.meta.kind == NodeKind::Folder;
    let selected = matches!(at, TileIn::Folder) && s.library.files.selected == Some(id);
    let (ty, meta) = match &n.meta.file {
        Some(info) => (FileType::of(&info.ext), size_text(info.size)),
        None => (FileType::Other, media_summary(s, id)),
    };
    let pic: Option<Arc<gpui_kit::Image>> = if folder { None } else { thumb(s, id, cx) };
    // A folder shows its first pictures, as an album does.
    let peeks: Vec<Arc<gpui_kit::Image>> = if folder {
        media_items(s, id)
            .into_iter()
            .filter(|k| {
                s.library
                    .nodes
                    .get(k)
                    .is_some_and(|c| c.meta.kind == NodeKind::File)
            })
            .filter_map(|k| thumb(s, k, cx))
            .take(4)
            .collect()
    } else {
        vec![]
    };
    let ext = n
        .meta
        .file
        .as_ref()
        .map(|i| i.ext.to_ascii_uppercase())
        .unwrap_or_default();
    let group = SharedString::from(format!("tile-{id}"));
    // 10/12/2026: a tile keeps its shape (16:9) whatever the page's width (full width
    // stretched them).
    // 10/12/2026: a folder is drawn with a tab on its top left, not as a file's rectangle.
    let tabbed = folder && !card;
    let face = div()
        .relative()
        .when(!card && !folder, |d| d.w_full().aspect_ratio(16. / 9.))
        .when(tabbed, |d| d.w_full().flex_1().min_h_0())
        .when(card, |d| d.h(px(face_h)).w(px(face_h)).flex_none())
        .rounded(RADIUS_MD)
        .when(tabbed, |d| d.rounded_tl(px(0.)))
        .overflow_hidden()
        .border_1()
        .border_color(if selected { t.accent_text } else { t.line })
        .group_hover(group.clone(), |d| {
            if selected {
                d
            } else {
                d.border_color(t.line_strong)
            }
        })
        .bg(t.surface_raised)
        .flex()
        .items_center()
        .justify_center()
        .map(|d| match (&pic, folder, ty) {
            // A PDF's first page whole, on the tile's ground; a picture fills the tile.
            (Some(img), _, FileType::Pdf) => d.p(px(8.)).child(
                gpui_kit::img(img.clone())
                    .size_full()
                    .object_fit(gpui_kit::ObjectFit::Contain),
            ),
            (Some(img), _, ty) => d
                .child(
                    gpui_kit::img(img.clone())
                        .size_full()
                        .object_fit(gpui_kit::ObjectFit::Cover),
                )
                .when(ty == FileType::Video, |d| d.child(film_mark(28.))),
            (None, true, _) if !peeks.is_empty() => {
                // One or two pictures side by side; three or four in two columns.
                let cols: Vec<Vec<Arc<gpui_kit::Image>>> = match peeks.len() {
                    1 | 2 => peeks.iter().map(|p| vec![p.clone()]).collect(),
                    3 => vec![vec![peeks[0].clone()], peeks[1..].to_vec()],
                    _ => vec![peeks[..2].to_vec(), peeks[2..].to_vec()],
                };
                d.items_stretch()
                    .child(
                        div()
                            .size_full()
                            .flex()
                            .gap(px(2.))
                            .children(cols.into_iter().map(|col| {
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .h_full()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .children(col.into_iter().map(|img| {
                                        div().flex_1().min_h_0().overflow_hidden().child(
                                            gpui_kit::img(img)
                                                .size_full()
                                                .object_fit(gpui_kit::ObjectFit::Cover),
                                        )
                                    }))
                            })),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(6.))
                            .bottom(px(6.))
                            .size(px(24.))
                            .rounded(RADIUS_SM)
                            .bg(gpui_kit::black().opacity(0.55))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon("folder", 14., gpui_kit::white())),
                    )
            }
            (None, true, _) => d.child(icon("folder", if small { 15. } else { 30. }, t.text_muted)),
            (None, false, FileType::Video) => {
                d.child(icon("play", if small { 16. } else { 34. }, t.text_muted))
            }
            (None, false, ty) => {
                d.child(icon(ty.icon(), if small { 14. } else { 28. }, t.text_muted))
            }
        })
        .when(!small && !folder && !ext.is_empty() && pic.is_none(), |d| {
            d.child(
                div()
                    .absolute()
                    .right(px(6.))
                    .bottom(px(6.))
                    .px(px(5.))
                    .rounded(RADIUS_SM)
                    .bg(gpui_kit::black().opacity(0.55))
                    .text_size(TEXT_XS)
                    .text_color(gpui_kit::white())
                    .child(ext),
            )
        });
    let face = if tabbed {
        let line = if selected { t.accent_text } else { t.line };
        let hover = if selected { line } else { t.line_strong };
        div()
            .w_full()
            .aspect_ratio(16. / 9.)
            .flex()
            .flex_col()
            .child(
                div()
                    .w(gpui_kit::relative(0.4))
                    .h(px(if small { 7. } else { 11. }))
                    .mb(px(-1.))
                    .rounded_t(RADIUS_MD)
                    .border_t_1()
                    .border_l_1()
                    .border_r_1()
                    .border_color(if selected { line } else { t.line_strong })
                    .group_hover(group.clone(), |d| d.border_color(hover))
                    .bg(t.surface_active),
            )
            .child(face)
            .into_any_element()
    } else {
        face.into_any_element()
    };
    let space = n.space;
    let tile = div()
        .id(SharedString::from(format!("lib-tile-{id}")))
        .group(group)
        .min_w_0()
        .flex()
        .when(!card, |d| d.flex_col().gap(px(if small { 4. } else { 6. })))
        .when(card, |d| {
            d.items_center()
                .gap(px(9.))
                .h(px(46.))
                .px(px(8.))
                .rounded(RADIUS_MD)
                .border_1()
                .border_color(if selected { t.accent_text } else { t.line })
                .bg(t.surface_raised)
                .hover(|d| d.border_color(t.line_strong))
        })
        .cursor_pointer()
        .child(face)
        .child(
            div()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(1.))
                // 10/12/2026: a folder's name centred under it.
                .when(tabbed, |d| d.items_center().text_center())
                .child(
                    div()
                        .max_w_full()
                        .text_size(if small { TEXT_SM } else { TEXT_MD })
                        .font_weight(W_MEDIUM)
                        .truncate()
                        .child(n.meta.title.clone()),
                )
                .when(look != FolderView::Thumbs, |d| {
                    d.child(
                        div()
                            .text_size(TEXT_XS)
                            .text_color(t.text_faint)
                            .truncate()
                            .child(meta),
                    )
                }),
        )
        .on_mouse_down(
            MouseButton::Right,
            super::ctx::on_right(super::ctx::CtxTarget::Lib(Some(id), Some(space)), cx),
        );
    let tile = match at {
        TileIn::Folder => tile.on_click(cx.listener(
            move |this, ev: &gpui_kit::ClickEvent, window, cx| {
                // 10/12/2026: one click goes into a folder.
                if folder {
                    this.open_page(id, window, cx);
                } else if ev.click_count() >= 2 {
                    this.open_file(id, cx);
                } else if let Some(s) = this.session() {
                    s.library.files.selected = (!folder).then_some(id);
                    cx.notify();
                }
            },
        )),
        TileIn::Block { block, .. } => tile.on_click(cx.listener(move |this, _, _, cx| {
            if folder {
                if let Some(s) = this.session() {
                    s.library.files.browsing.insert(block.clone(), id);
                }
                cx.notify();
            } else {
                this.open_file(id, cx);
            }
        })),
    };
    tile.test_support().into_any_element()
}

/// The tiles of a media folder, four (three on a small window) by line, the drop box last.
pub fn media_grid(
    s: &Session,
    folder: PageId,
    at: TileIn,
    look: FolderView,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> gpui_kit::Div {
    let space = s.library.nodes.get(&folder).map(|n| n.space);
    let narrow = s.win_w > 0. && s.win_w < 1180.;
    let (cols, gap, drop_h) = match look {
        FolderView::Thumbs => (if narrow { 6 } else { 8 }, 10., 58.),
        FolderView::Cards => (if narrow { 3 } else { 4 }, 8., 46.),
        _ => (if narrow { 3 } else { 4 }, 12., 112.),
    };
    let mut grid = div().grid().grid_cols(cols).gap(px(gap));
    for k in media_items(s, folder) {
        grid = grid.child(media_tile(s, k, at.clone(), look, t, cx));
    }
    let drop_id = match &at {
        TileIn::Folder => "lib-media-drop".to_owned(),
        TileIn::Block { block, .. } => format!("lib-media-drop-{block}"),
    };
    grid.when_some(space, |g, space| {
        g.child(
            div()
                .id(SharedString::from(drop_id))
                .when(look == FolderView::Cards, |d| d.h(px(drop_h)))
                .when(look != FolderView::Cards, |d| {
                    d.w_full().aspect_ratio(16. / 9.)
                })
                .rounded(RADIUS_MD)
                .border_1()
                .border_dashed()
                .border_color(t.line_strong)
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .text_size(TEXT_SM)
                .text_color(t.text_faint)
                .cursor_pointer()
                .hover(|d| d.text_color(t.text_muted).bg(t.surface_hover))
                .child(icon("upload", 15., t.text_faint))
                .child(tr("Drop files here"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.upload_prompt(
                        UploadTo {
                            space,
                            parent: Some(folder),
                            blocks: None,
                        },
                        cx,
                    )
                }))
                .test_support(),
        )
    })
}

/// Preview, Thumbnails, Cards or List (mockup 64j): icons, their names in tooltips.
pub fn media_toggle(
    id: &str,
    folder: PageId,
    view: FolderView,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> gpui_kit::Div {
    const VIEWS: [(FolderView, &str, &str); 4] = [
        (FolderView::Grid, "grid", "Preview"),
        (FolderView::Thumbs, "thumbs", "Thumbnails"),
        (FolderView::Cards, "cards", "Cards"),
        (FolderView::List, "list", "List"),
    ];
    // The highlight slides from one to the other (D-161).
    let el = div()
        .flex()
        .flex_none()
        .p(px(2.))
        .gap(px(2.))
        .bg(t.bg)
        .border_1()
        .border_color(t.line_strong)
        .rounded(RADIUS_MD)
        .children(VIEWS.map(|(v, ico, name)| {
            let on = view == v;
            div()
                .id(SharedString::from(format!("{id}-{name}")))
                .size(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(RADIUS_SM)
                .cursor_pointer()
                .when(!on, |d| d.hover(|d| d.bg(t.surface_hover)))
                .child(icon(
                    ico,
                    14.,
                    if on { t.accent_text } else { t.text_muted },
                ))
                .tooltip(tip(tr(name)))
                .on_click(cx.listener(move |this, _, _, cx| this.set_folder_view(folder, v, cx)))
                .test_support()
        }));
    let at = VIEWS.iter().position(|(v, _, _)| *v == view).unwrap_or(0);
    crate::ui::slide_under(id, t, at, el)
}

/// A media folder shown in a page (D-159): its head (name, what it holds, Grid or List,
/// Upload), then its files, browsed in place; or, as a link, one line that opens it.
pub fn folder_block(s: &Session, b: &Block, t: &Tokens, cx: &mut Context<CleisApp>) -> AnyElement {
    let bid = b.id.clone();
    let Some(root) = b
        .target
        .as_deref()
        .and_then(Target::parse)
        .and_then(|tg| match tg {
            Target::Page(p) => Some(p),
            _ => None,
        })
        .filter(|p| {
            s.library
                .nodes
                .get(p)
                .is_some_and(|n| n.meta.trashed.is_none())
        })
    else {
        return div()
            .id(SharedString::from(format!("blk-folder-{bid}")))
            .h(px(36.))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(RADIUS_MD)
            .border_1()
            .border_color(t.line)
            .text_color(t.text_faint)
            .child(icon("database", 15., t.text_faint))
            .child(tr("Folder removed"))
            .into_any_element();
    };
    // The folder browsed in the block: the one chosen there, if still under the root.
    let under_root = |f: PageId| {
        let mut cur = Some(f);
        while let Some(c) = cur {
            if c == root {
                return true;
            }
            cur = s.library.nodes.get(&c).and_then(|n| n.meta.parent);
        }
        false
    };
    let at = s
        .library
        .files
        .browsing
        .get(&bid)
        .copied()
        .filter(|f| under_root(*f) && s.library.nodes.contains_key(f))
        .unwrap_or(root);
    let Some(n) = s.library.nodes.get(&at) else {
        return div().into_any_element();
    };
    let space = n.space;
    let view = s
        .library
        .nodes
        .get(&root)
        .map_or(FolderView::Grid, |r| r.meta.folder_view);
    let open = cx.listener(move |this, _, window, cx| this.open_page(at, window, cx));
    if b.view.as_deref() == Some("link") {
        return div()
            .id(SharedString::from(format!("blk-folder-{bid}")))
            .h(px(32.))
            .px(px(6.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(RADIUS_SM)
            .cursor_pointer()
            .hover(|d| d.bg(t.surface_hover))
            .child(super::library::meta_icon(t, &n.meta, 15.))
            .child(
                div()
                    .text_color(t.accent_text)
                    .child(title_of(&s.library, root)),
            )
            .child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(t.text_faint)
                    .child(media_summary(s, root)),
            )
            .on_click(open)
            .test_support()
            .into_any_element();
    }
    // The path from the root to the folder browsed: each step goes back there.
    let mut path = vec![];
    let mut cur = Some(at);
    while let Some(c) = cur {
        path.push(c);
        if c == root {
            break;
        }
        cur = s.library.nodes.get(&c).and_then(|n| n.meta.parent);
    }
    path.reverse();
    let mut crumbs = div().flex().items_center().gap(px(4.)).min_w_0();
    for (i, f) in path.iter().copied().enumerate() {
        let last = i + 1 == path.len();
        if i > 0 {
            crumbs = crumbs.child(div().text_color(t.text_faint).child("/"));
        }
        let b2 = bid.clone();
        crumbs = crumbs.child(
            div()
                .id(SharedString::from(format!("blk-folder-crumb-{bid}-{i}")))
                .px(px(4.))
                .rounded(RADIUS_SM)
                .truncate()
                .font_weight(if last { W_STRONG } else { W_MEDIUM })
                .text_color(if last { t.text } else { t.text_muted })
                .when(!last, |d| {
                    d.cursor_pointer()
                        .hover(|d| d.bg(t.surface_hover).text_color(t.text))
                })
                .child(title_of(&s.library, f))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        if f == root {
                            s.library.files.browsing.remove(&b2);
                        } else {
                            s.library.files.browsing.insert(b2.clone(), f);
                        }
                    }
                    cx.notify();
                }))
                .test_support(),
        );
    }
    let head = div()
        .h(px(42.))
        .pl(px(12.))
        .pr(px(8.))
        .flex()
        .items_center()
        .gap(px(8.))
        .border_b_1()
        .border_color(t.line)
        .child(icon("database", 15., t.text_muted))
        .child(crumbs)
        .child(
            div()
                .flex_none()
                .text_size(TEXT_SM)
                .text_color(t.text_faint)
                .child(media_summary(s, at)),
        )
        .child(div().flex_1())
        .child(media_toggle(
            &format!("blk-folder-view-{bid}"),
            root,
            view,
            t,
            cx,
        ))
        // 07/12/2026: a folder made or a folder of the computer brought in where it is browsed,
        // as on the folder's own page.
        .child(
            icon_button(
                SharedString::from(format!("blk-folder-new-{bid}")),
                t,
                "folderPlus",
                true,
            )
            .tooltip(tip(tr("New folder")))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.new_media_folder(space, Some(at), window, cx);
                if let Some(np) = this.session().and_then(|s| s.library.new_page.as_mut()) {
                    np.stay = true;
                }
            }))
            .test_support(),
        )
        .child(
            icon_button(
                SharedString::from(format!("blk-folder-import-{bid}")),
                t,
                "folderUp",
                true,
            )
            .tooltip(tip(tr("Upload a folder…")))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.upload_prompt_for(
                    UploadTo {
                        space,
                        parent: Some(at),
                        blocks: None,
                    },
                    true,
                    cx,
                )
            }))
            .test_support(),
        )
        .child(
            button(
                SharedString::from(format!("blk-folder-upload-{bid}")),
                t,
                BtnKind::Default,
                true,
            )
            .child(icon("upload", 14., t.text))
            .child(tr("Upload"))
            .tooltip(tip(tr("Files of this computer")))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.upload_prompt(
                    UploadTo {
                        space,
                        parent: Some(at),
                        blocks: None,
                    },
                    cx,
                )
            }))
            .test_support(),
        )
        .child(
            icon_button(
                SharedString::from(format!("blk-folder-open-{bid}")),
                t,
                "expand",
                true,
            )
            .tooltip(tip(tr("Open in its page")))
            .on_click(open)
            .test_support(),
        );
    let body: AnyElement = if view != FolderView::List {
        media_grid(s, at, TileIn::Block { block: bid.clone() }, view, t, cx).into_any_element()
    } else {
        let mut list = div().flex().flex_col();
        for k in media_items(s, at) {
            list = list.child(media_line(s, k, &bid, t, cx));
        }
        list.into_any_element()
    };
    let accent = t.accent_soft;
    let scroll = s
        .library
        .files
        .folder_scrolls
        .borrow_mut()
        .entry(bid.clone())
        .or_default()
        .clone();
    // 07/12/2026: the wheel over the folder scrolls it first; the page once it is at its end.
    crate::ui::scroll_first(div(), scroll.clone())
        .id(SharedString::from(format!("blk-folder-{bid}")))
        .w_full()
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(t.line)
        .bg(t.surface)
        .flex()
        .flex_col()
        .child(head)
        .child(
            div()
                .id(SharedString::from(format!("blk-folder-body-{bid}")))
                .max_h(px(380.))
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .p(px(12.))
                // Another folder browsed: its files come in (30/11/2026).
                // Another display (Preview, Thumbnails, Cards, List) fades in too (07/12/2026).
                .child(crate::ui::page_in(
                    format!("mf-{bid}-{at}-{view:?}"),
                    div().child(body),
                ))
                .test_support(),
        )
        // Files dropped on it go into the folder browsed.
        .drag_over::<gpui_kit::ExternalPaths>(move |d, _, _, _| d.bg(accent))
        .on_drop(
            cx.listener(move |this, p: &gpui_kit::ExternalPaths, _, cx| {
                cx.stop_propagation();
                if let Some(s) = this.session() {
                    s.library.files.drop_at = None;
                }
                this.import_paths(space, Some(at), p.paths().to_vec(), cx)
            }),
        )
        .test_support()
        .into_any_element()
}

/// A line of a media folder shown as a list in a page.
fn media_line(
    s: &Session,
    id: PageId,
    block: &str,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let Some(n) = s.library.nodes.get(&id) else {
        return div().into_any_element();
    };
    let folder = n.meta.kind == NodeKind::Folder;
    let (ico, meta) = match &n.meta.file {
        Some(i) => (FileType::of(&i.ext).icon(), size_text(i.size)),
        None => ("database", media_summary(s, id)),
    };
    let block = block.to_owned();
    div()
        .id(SharedString::from(format!("lib-mline-{id}")))
        .h(px(34.))
        .px(px(6.))
        .flex()
        .items_center()
        .gap(px(9.))
        .rounded(RADIUS_SM)
        .cursor_pointer()
        .hover(|d| d.bg(t.surface_hover))
        .child(icon(ico, 15., t.text_muted))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .font_weight(W_MEDIUM)
                .child(n.meta.title.clone()),
        )
        .child(
            div()
                .text_size(TEXT_SM)
                .text_color(t.text_faint)
                .child(meta),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            if folder {
                if let Some(s) = this.session() {
                    s.library.files.browsing.insert(block.clone(), id);
                }
                cx.notify();
            } else {
                this.open_file(id, cx);
            }
        }))
        .test_support()
        .into_any_element()
}

// ---------- Settings › Library files (mockup Settings-Files) ----------

/// Readable or Encrypted, as two buttons side by side.
fn protect_seg(
    id: String,
    t: &Tokens,
    on: Protection,
    cx: &mut Context<CleisApp>,
    set: impl Fn(&mut CleisApp, Protection, &mut Context<CleisApp>) + Clone + 'static,
) -> impl IntoElement {
    let mut b = super::agenda::SegBox::new(&id);
    for (k, p, label) in [
        ("r", Protection::Readable, "Readable"),
        ("e", Protection::Encrypted, "Encrypted"),
    ] {
        let set = set.clone();
        b = b.opt(
            div()
                .id(SharedString::from(format!("{id}-{k}")))
                .h(px(22.))
                .px(px(10.))
                .flex()
                .items_center()
                .rounded(RADIUS_SM)
                .cursor_pointer()
                .font_weight(W_MEDIUM)
                .when(on == p, |d| d.text_color(t.accent_text))
                .when(on != p, |d| {
                    d.text_color(t.text_muted)
                        .hover(|d| d.text_color(t.text).bg(t.surface_hover))
                })
                .child(tr(label))
                .on_click(cx.listener(move |this, _, _, cx| set(this, p, cx)))
                .test_support(),
            on == p,
        );
    }
    div().flex().child(b.build(t))
}

/// Settings › Library files: the protection of each folder and page of the Library (what is
/// under them follows), and of the new top folders (D-138, D-157).
pub fn settings_page(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> gpui_kit::Div {
    let ui = &s.library;
    let mut folders = div().flex().flex_col();
    let mut first = true;
    for (space, name) in super::library::sections(s) {
        let tops: Vec<PageId> = children(ui, space, None)
            .into_iter()
            .filter(|id| {
                ui.nodes
                    .get(id)
                    .is_some_and(|n| matches!(n.meta.kind, NodeKind::Folder | NodeKind::Page))
            })
            .collect();
        if tops.is_empty() {
            continue;
        }
        folders = folders.child(
            div()
                .px(px(14.))
                .pt(px(if first { 10. } else { 14. }))
                .pb(px(4.))
                .text_size(TEXT_XS)
                .font_weight(W_MEDIUM)
                .text_color(t.text_muted)
                .child(name),
        );
        first = false;
        for top in tops {
            folders = folders.child(protect_row(s, top, 0, t, cx));
            // One level below: folders and pages, which may differ from their top.
            for sub in children(ui, space, Some(top)) {
                if ui
                    .nodes
                    .get(&sub)
                    .is_some_and(|n| n.meta.kind == NodeKind::Folder)
                {
                    folders = folders.child(protect_row(s, sub, 1, t, cx));
                }
            }
        }
    }
    let default = s.prefs.library.protection_default();
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(
            div()
                .text_size(TEXT_XL)
                .line_height(px(26.))
                .font_weight(W_STRONG)
                .child(tr("Library")),
        )
        .child(
            section(t)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(section_title(t, "Protection by folder"))
                        .child(
                            div()
                                .id("set-files-info")
                                .child(icon("info", 14., t.text_faint))
                                .tooltip(tip(tr(
                                    "Readable: ordinary files on the organization's server, open without Cleis; the server's admins can read them. Encrypted: read only by the members with access, in Cleis. In your own vault, every file is encrypted.",
                                ))),
                        ),
                )
                .child(folders),
        )
        .child(
            section(t)
                .child(section_title(t, "New folders"))
                .child(
                    row(t, true)
                        .child(div().flex_1().min_w_0().child(tr("Protection of a new top folder")))
                        .child(protect_seg(
                            "set-files-default".into(),
                            t,
                            default,
                            cx,
                            |this, p, cx| {
                                if let Some(s) = this.session() {
                                    s.prefs.library.encrypt_new = p == Protection::Encrypted;
                                    if let Err(e) = s.vault.set_preferences(&mut s.prefs) {
                                        s.toast = Some(crate::trf!("Not saved: {}", e).into());
                                    }
                                }
                                cx.notify();
                            },
                        )),
                ),
        )
}

fn protect_row(
    s: &Session,
    id: PageId,
    depth: usize,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let Some(n) = s.library.nodes.get(&id) else {
        return div().into_any_element();
    };
    let (p, from) = protection_of(s, id);
    let note = match from {
        Some(f) if f == id => None,
        Some(_) => Some(tr("from above")),
        None => Some(tr("default")),
    };
    div()
        .h(px(44.))
        .pl(px(14. + depth as f32 * 20.))
        .pr(px(14.))
        .flex()
        .items_center()
        .gap(px(9.))
        .border_t_1()
        .border_color(t.line)
        .child(super::library::meta_icon(t, &n.meta, 15.))
        .child(div().flex_1().truncate().child(title_of(&s.library, id)))
        .when_some(note, |d, n| {
            d.child(div().text_size(TEXT_XS).text_color(t.text_faint).child(n))
        })
        .child(protect_seg(
            format!("set-prot-{id}"),
            t,
            p,
            cx,
            move |this, p, cx| this.set_protection(id, Some(p), cx),
        ))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_quotes_and_lines() {
        let r = csv_rows("a,\"b, c\",d\n\"x\"\"y\",2,3\n", ',');
        assert_eq!(r, vec![vec!["a", "b, c", "d"], vec!["x\"y", "2", "3"]]);
    }

    #[test]
    fn previews_are_small() {
        let big = image::RgbImage::from_pixel(2000, 1000, image::Rgb([200, 30, 30]));
        let mut png = std::io::Cursor::new(Vec::new());
        big.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let t = super::small_image("png", png.into_inner()).unwrap();
        let back = image::load_from_memory(t.bytes()).unwrap();
        assert_eq!((back.width(), back.height()), (480, 240));
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="40" height="20" fill="red"/></svg>"#;
        let t = super::small_image("svg", svg.to_vec()).unwrap();
        let back = image::load_from_memory(t.bytes()).unwrap();
        assert_eq!((back.width(), back.height()), (160, 80));
    }

    #[test]
    fn names_and_sizes() {
        assert_eq!(safe_name("a/b:c?.pdf"), "a_b_c_.pdf");
        assert_eq!(ext_of("Brief v3.PDF"), "pdf");
        assert!(size_text(5 << 20).contains("5.0"));
    }
}

/// The right edge of an image in a page, dragged (its block).
#[derive(Clone)]
pub struct ImgResize {
    pub block: String,
}

/// An edge of a file's preview in a page dragged (mockup 75d): its block, `l`, `r` or `b`.
#[derive(Clone)]
pub struct PreviewResize {
    pub block: String,
    pub side: char,
}

/// A preview's height kept with its block (`h:<px>`).
pub fn view_height(view: Option<&str>) -> Option<f32> {
    view.unwrap_or_default()
        .split_whitespace()
        .find_map(|w| w.strip_prefix("h:"))
        .and_then(|h| h.parse().ok())
}

/// A picture of a page dragged sideways to its place on the line (mockup 59l).
#[derive(Clone)]
pub struct ImgPlace {
    pub block: String,
}

impl CleisApp {
    /// The drag of an image's edge ended: its width kept with its block (`w:<px>`).
    pub fn end_img_resize(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        s.library.files.resize_from = None;
        let wide = s.library.files.resizing.take();
        let tall = s.library.files.resizing_h.take();
        let Some(block) = wide
            .as_ref()
            .map(|x| x.0.clone())
            .or_else(|| tall.as_ref().map(|x| x.0.clone()))
        else {
            return;
        };
        let Some(page) = s.library.open else { return };
        let old = s
            .library
            .nodes
            .get(&page)
            .and_then(|n| n.doc.block(&block))
            .and_then(|b| b.view.clone());
        let (w0, align) = img_view(old.as_deref());
        let w = wide.map(|x| x.1).or(w0);
        let h = tall.map(|x| x.1).or_else(|| view_height(old.as_deref()));
        let mut view = img_view_text(w, align).unwrap_or_default();
        if let Some(h) = h {
            if !view.is_empty() {
                view.push(' ');
            }
            view.push_str(&format!("h:{h}"));
        }
        let view = (!view.is_empty()).then_some(view);
        self.lib_change(page, |d| d.set_view(&block, view.as_deref()), cx);
    }

    /// A picture dragged sideways let go: it takes the place shown.
    pub fn end_img_place(&mut self, cx: &mut Context<Self>) {
        let Some((block, a)) = self.session().and_then(|s| s.library.files.placing.take()) else {
            return;
        };
        self.align_picture(&block, a, cx);
    }

    /// Mockup 59l: a picture placed left, centre or right on its line (its width kept).
    pub fn align_picture(&mut self, block: &str, align: char, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(page) = s.library.open else { return };
        let width = s
            .library
            .nodes
            .get(&page)
            .and_then(|n| n.doc.block(block))
            .and_then(|b| img_view(b.view.as_deref()).0);
        let view = img_view_text(width, align);
        self.lib_change(page, |d| d.set_view(block, view.as_deref()), cx);
    }
}

impl CleisApp {
    /// The viewer's edge let go (anywhere): its size kept for the next file.
    pub fn end_viewer_resize(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        if s.library.files.sizing.take().is_none() {
            return;
        }
        s.library.files.sizing_moved = false;
        s.library.files.sized_at = Some(std::time::Instant::now());
        let _ = s.vault.set_preferences(&mut s.prefs);
        cx.notify();
    }
}

/// The window's right edge, bottom edge and corner, dragged to resize it (mockup 59k).
fn size_grips(w: f32, h: f32, t: &Tokens, cx: &mut Context<CleisApp>) -> Vec<AnyElement> {
    let grip = |id: &'static str, right: bool, bottom: bool, cx: &mut Context<CleisApp>| {
        div()
            .id(id)
            .absolute()
            .when(right && !bottom, |d| {
                d.top(px(44.)).bottom(px(14.)).right_0().w(px(6.))
            })
            .when(bottom && !right, |d| {
                d.left_0().right(px(14.)).bottom_0().h(px(6.))
            })
            .when(right && bottom, |d| d.right_0().bottom_0().size(px(14.)))
            .cursor(if right && bottom {
                gpui_kit::CursorStyle::ResizeUpLeftDownRight
            } else if right {
                gpui_kit::CursorStyle::ResizeLeftRight
            } else {
                gpui_kit::CursorStyle::ResizeUpDown
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if let Some(s) = this.session() {
                        let at = (f32::from(ev.position.x), f32::from(ev.position.y));
                        s.library.files.sizing = Some((at, (w, h), (right, bottom)));
                        s.library.files.sizing_moved = false;
                    }
                }),
            )
            .on_drag(SizeDrag, |_, _, _, cx| cx.new(|_| super::dnd::NoGhost))
            .on_click(cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                // Pressed and let go without moving: nothing to keep.
                if let Some(s) = this.session()
                    && !s.library.files.sizing_moved
                {
                    s.library.files.sizing = None;
                }
            }))
            .test_support()
            .into_any_element()
    };
    let corner = div()
        .absolute()
        .right(px(3.))
        .bottom(px(3.))
        .size(px(9.))
        .border_r_2()
        .border_b_2()
        .border_color(t.text_faint)
        .rounded_br(px(3.))
        .into_any_element();
    vec![
        grip("viewer-size-right", true, false, cx),
        grip("viewer-size-bottom", false, true, cx),
        corner,
        grip("viewer-size-corner", true, true, cx),
    ]
}

/// A file the viewer can change: a text or a CSV, not too big, where it may be written.
fn editable(s: &Session, file: PageId, info: &FileInfo) -> bool {
    let ty = FileType::of(&info.ext);
    let kind = ty == FileType::Text
        || ty == FileType::Html
        || (ty == FileType::Sheet && matches!(info.ext.as_str(), "csv" | "tsv"));
    kind && info.size as usize <= TEXT_MAX
        && file_of(s, file).is_some_and(|(space, _, _)| s.may(space, cleis_core::org::Perm::Edit))
}

/// The tools of the file's kind in the viewer's bar (mockup 59k): a picture turns and copies,
/// a PDF says its page and prints, a text or a CSV is edited.
fn type_tools(
    s: &Session,
    v: &Viewer,
    info: &FileInfo,
    size: Option<(f32, f32)>,
    zoom: f32,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Vec<AnyElement> {
    let mut out: Vec<AnyElement> = vec![];
    let sep = || {
        div()
            .w(px(1.))
            .h(px(18.))
            .bg(t.line_strong)
            .into_any_element()
    };
    if let Some(e) = &v.edit {
        let _ = e;
        out.push(chip(t, Tone::Auto, tr("Editing"), false).into_any_element());
        out.extend(super::code_view::tools(v, &info.ext, true, t, cx));
        out.push(
            button("viewer-edit-cancel", t, BtnKind::Default, true)
                .child(tr("Cancel"))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(v) = this.session().and_then(|s| s.library.files.viewer.as_mut()) {
                        v.edit = None;
                    }
                    cx.notify();
                }))
                .test_support()
                .into_any_element(),
        );
        out.push(
            button("viewer-edit-save", t, BtnKind::Primary, true)
                .child(tr("Save"))
                .on_click(cx.listener(|this, _, _, cx| this.save_file_edit(cx)))
                .test_support()
                .into_any_element(),
        );
        return out;
    }
    match &v.content {
        Content::Image(_) if super::code_view::code_shown(v, &info.ext) => {
            out.extend(super::code_view::tools(v, &info.ext, false, t, cx));
        }
        Content::Image(_) => {
            if info.ext.eq_ignore_ascii_case("svg") {
                out.extend(super::code_view::tools(v, &info.ext, false, t, cx));
            }
            out.push(sep());
            out.push(
                icon_button("viewer-rotate", t, "rotate", false)
                    .tooltip(tip(tr("Rotate")))
                    .on_click(cx.listener(|this, _, _, cx| this.turn_picture(cx)))
                    .test_support()
                    .into_any_element(),
            );
            out.push(
                icon_button("viewer-copy", t, "copy", false)
                    .tooltip(tip(tr("Copy the image")))
                    .on_click(cx.listener(|this, _, _, cx| {
                        let img = this.session().and_then(|s| {
                            match s.library.files.viewer.as_ref().map(|v| &v.content) {
                                Some(Content::Image(i)) => Some(i.clone()),
                                _ => None,
                            }
                        });
                        if let Some(i) = img {
                            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_image(&i));
                            if let Some(s) = this.session() {
                                s.toast = Some(tr("Image copied").into());
                            }
                            cx.notify();
                        }
                    }))
                    .test_support()
                    .into_any_element(),
            );
        }
        Content::Pdf(pages, total) => {
            let step = size.map_or(1100., |(_, h)| h * zoom + 16.);
            let y = -f32::from(PDF_SCROLL.with(|h| h.offset().y));
            let at = ((y + step * 0.4) / step).floor().max(0.) as usize + 1;
            out.push(sep());
            out.push(
                div()
                    .id("viewer-page")
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child(crate::trf!(
                        "Page {} / {}",
                        at.min((*total).max(pages.len())),
                        total
                    ))
                    .into_any_element(),
            );
            let file = v.file;
            out.push(
                icon_button("viewer-print", t, "printer", false)
                    .tooltip(tip(tr("Print")))
                    .on_click(cx.listener(move |this, _, _, cx| this.print_file(file, cx)))
                    .test_support()
                    .into_any_element(),
            );
        }
        Content::Text(_) => {
            out.extend(super::code_view::tools(
                v,
                &info.ext,
                editable(s, v.file, info),
                t,
                cx,
            ));
        }
        // Mockup 64h: Read / Edit, saved, Present.
        Content::Slides(_) => {
            let may = info.ext == "pptx"
                && file_of(s, v.file)
                    .is_some_and(|(space, _, _)| s.may(space, cleis_core::org::Perm::Edit));
            out.extend(super::slide_view::tools(&v.deck, may, t, cx));
        }
        // Mockup 64g: Read / Edit, and whether it is saved.
        Content::Word(_) => {
            let may = info.ext == "docx"
                && file_of(s, v.file)
                    .is_some_and(|(space, _, _)| s.may(space, cleis_core::org::Perm::Edit));
            out.extend(super::word_view::tools(&v.word, may, t, cx));
        }
        Content::Sheet(_) if editable(s, v.file, info) => {
            out.push(
                button("viewer-edit", t, BtnKind::Default, true)
                    .child(icon("pen", 13., t.text_muted))
                    .child(tr("Edit"))
                    .on_click(cx.listener(|this, _, window, cx| this.edit_file(window, cx)))
                    .test_support()
                    .into_any_element(),
            );
        }
        _ => {}
    }
    out
}

/// The text or the cells being edited (mockups 59k2, 59k3).
fn edit_view(
    v: &Viewer,
    e: &FileEdit,
    ext: &str,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    match e {
        FileEdit::Text(st) => {
            super::code_view::edit_body(v, st, cleis_core::code::rendering(ext), t, cx)
        }
        FileEdit::Csv(rows, _) => {
            let mut grid = div()
                .flex()
                .flex_col()
                .border_1()
                .border_color(t.line_strong);
            for (r, row) in rows.iter().enumerate() {
                let mut line = div().flex();
                for (c, cell) in row.iter().enumerate() {
                    line = line.child(
                        div()
                            .w(px(170.))
                            .flex_none()
                            .border_r_1()
                            .when(r > 0, |d| d.border_t_1())
                            .border_color(t.line)
                            .when(r == 0, |d| d.bg(t.surface).font_weight(W_STRONG))
                            .child(
                                gpui_kit::component::input::Input::new(cell)
                                    .id(SharedString::from(format!("csv-{r}-{c}")))
                                    .appearance(false),
                            ),
                    );
                }
                grid = grid.child(line);
            }
            div()
                .id("viewer-edit-csv")
                .size_full()
                .overflow_scroll()
                .p(px(18.))
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(grid)
                .child(
                    div()
                        .pt(px(10.))
                        .flex()
                        .gap(px(8.))
                        .child(
                            button("csv-add-row", t, BtnKind::Ghost, true)
                                .child(icon("plus", 13., t.text_muted))
                                .child(tr("Row"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.csv_grow(true, window, cx)
                                }))
                                .test_support(),
                        )
                        .child(
                            button("csv-add-col", t, BtnKind::Ghost, true)
                                .child(icon("plus", 13., t.text_muted))
                                .child(tr("Column"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.csv_grow(false, window, cx)
                                }))
                                .test_support(),
                        ),
                )
                .into_any_element()
        }
    }
}

/// A CSV written back: cells with the separator, a quote or a line break between quotes.
pub fn csv_text(rows: &[Vec<String>], sep: char) -> String {
    let mut out = String::new();
    for row in rows {
        let line: Vec<String> = row
            .iter()
            .map(|c| {
                if c.contains(sep) || c.contains('"') || c.contains('\n') || c.contains('\r') {
                    format!("\"{}\"", c.replace('"', "\"\""))
                } else {
                    c.clone()
                }
            })
            .collect();
        out.push_str(&line.join(&sep.to_string()));
        out.push('\n');
    }
    out
}

impl CleisApp {
    /// The picture turned a quarter to the right (the view, not the file).
    pub fn turn_picture(&mut self, cx: &mut Context<Self>) {
        let Some(v) = self.session().and_then(|s| s.library.files.viewer.as_mut()) else {
            return;
        };
        let Content::Image(img) = &v.content else {
            return;
        };
        let Ok(pic) = image::load_from_memory(img.bytes()) else {
            return;
        };
        let mut png = Vec::new();
        if pic
            .rotate90()
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .is_ok()
        {
            v.content = Content::Image(Arc::new(gpui_kit::Image::from_bytes(
                gpui_kit::ImageFormat::Png,
                png,
            )));
            v.turned = (v.turned + 1) % 4;
            v.zoom = None;
            v.pan = (0., 0.);
        }
        cx.notify();
    }

    /// A PDF sent to the computer's printer (its copy erased when Cleis locks).
    pub fn print_file(&mut self, file: PageId, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some((_, _, name)) = file_of(s, file) else {
            return;
        };
        let dir = std::env::temp_dir().join(format!("cleis-open-{}", std::process::id()));
        let path = dir.join(safe_name(&name));
        s.library.files.temp.push(dir.clone());
        let dry = self.no_shortcuts;
        self.write_plain_to(
            file,
            path,
            move |this, path, cx| {
                let sent = dry || {
                    #[cfg(target_os = "windows")]
                    let c = std::process::Command::new("powershell")
                        .args([
                            "-NoProfile",
                            "-Command",
                            "Start-Process",
                            "-Verb",
                            "Print",
                            "-FilePath",
                        ])
                        .arg(&path)
                        .spawn();
                    #[cfg(not(target_os = "windows"))]
                    let c = std::process::Command::new("lp").arg(&path).spawn();
                    c.is_ok()
                };
                if let Some(s) = this.session() {
                    s.toast = Some(
                        if sent {
                            tr("Sent to the printer")
                        } else {
                            tr("No printer answered")
                        }
                        .into(),
                    );
                }
                cx.notify();
            },
            cx,
        );
    }

    /// Edit (mockups 59k2, 59k3): the text in a box, a CSV's cells in boxes.
    pub fn edit_file(&mut self, window: &mut gpui_kit::Window, cx: &mut Context<Self>) {
        use gpui_kit::component::input::{EditorState, InputState};
        let Some(v) = self.session().and_then(|s| s.library.files.viewer.as_ref()) else {
            return;
        };
        let edit = match &v.content {
            Content::Text(text) => {
                let text = text.clone();
                let lang = v.facts.as_ref().map(|f| f.lang.clone()).unwrap_or_else(|| {
                    let ext = self
                        .session()
                        .and_then(|s| file_of(s, v_file(s)))
                        .map(|(_, i, _)| i.ext)
                        .unwrap_or_default();
                    cleis_core::code::language(&ext, "", text.lines().next().unwrap_or_default())
                });
                let st = cx.new(|cx| {
                    EditorState::new(window, cx)
                        .language(lang)
                        .line_number(true)
                        .searchable(true)
                        .default_value(text)
                });
                st.update(cx, |st, cx| st.focus(window, cx));
                FileEdit::Text(st)
            }
            Content::Sheet(sheets) => {
                let rows = sheets.first().map(|s| s.1.clone()).unwrap_or_default();
                let sep = match self.session().and_then(|s| file_of(s, v_file(s))) {
                    Some((_, i, _)) if i.ext == "tsv" => '\t',
                    _ => ',',
                };
                let width = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
                let cells = rows
                    .into_iter()
                    .map(|r| {
                        (0..width)
                            .map(|c| {
                                let value = r.get(c).cloned().unwrap_or_default();
                                cx.new(|cx| InputState::new(window, cx).default_value(value))
                            })
                            .collect()
                    })
                    .collect();
                FileEdit::Csv(cells, sep)
            }
            _ => return,
        };
        if let Some(v) = self.session().and_then(|s| s.library.files.viewer.as_mut()) {
            v.edit = Some(edit);
        }
        cx.notify();
    }

    /// + Row, + Column while a CSV is edited.
    pub fn csv_grow(&mut self, row: bool, window: &mut gpui_kit::Window, cx: &mut Context<Self>) {
        use gpui_kit::component::input::InputState;
        let Some(Some(FileEdit::Csv(rows, _))) = self
            .session()
            .and_then(|s| s.library.files.viewer.as_mut())
            .map(|v| v.edit.as_mut())
        else {
            return;
        };
        let width = rows.first().map_or(1, Vec::len);
        let mut fresh = |cx: &mut Context<Self>| cx.new(|cx| InputState::new(window, cx));
        if row {
            let line = (0..width).map(|_| fresh(cx)).collect();
            rows.push(line);
        } else {
            for r in rows.iter_mut() {
                r.push(fresh(cx));
            }
        }
        cx.notify();
    }

    /// Save: the file's new content kept in place of the old (the pieces beyond it erased),
    /// shown again.
    pub fn save_file_edit(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(v) = s.library.files.viewer.as_ref() else {
            return;
        };
        let file = v.file;
        let (bytes, sheet) = match &v.edit {
            Some(FileEdit::Text(st)) => (st.read(cx).value().to_string().into_bytes(), None),
            Some(FileEdit::Csv(rows, sep)) => {
                let values: Vec<Vec<String>> = rows
                    .iter()
                    .map(|r| r.iter().map(|c| c.read(cx).value().to_string()).collect())
                    .collect();
                (csv_text(&values, *sep).into_bytes(), Some(values))
            }
            None => return,
        };
        let Some((space, _, name)) = file_of(s, file) else {
            return;
        };
        let info = match store_file(s, space, file, &name, &bytes) {
            Ok(i) => i,
            Err(e) => {
                s.toast = Some(crate::trf!("Not saved: {}", e).into());
                cx.notify();
                return;
            }
        };
        let _ = s.vault.purge_blobs(file, info.chunks);
        self.lib_change(file, |d| d.set_file(&info), cx);
        if let Some(s) = self.session()
            && let Some(v) = s.library.files.viewer.as_mut()
        {
            v.edit = None;
            v.code = None;
            v.facts = None;
            v.content = match sheet {
                Some(rows) => Content::Sheet(vec![(String::new(), rows)]),
                None => Content::Text(String::from_utf8_lossy(&bytes).into_owned()),
            };
            s.toast = Some(tr("Saved").into());
        }
        cx.notify();
    }
}

/// Demo: the file opened is edited as soon as its text is read.
pub fn demo_edit_when_read(
    app: &mut CleisApp,
    _: &mut gpui_kit::Window,
    cx: &mut Context<CleisApp>,
) {
    if let Some(s) = app.session() {
        s.library.files.edit_when_read = true;
    }
    cx.notify();
}

fn v_file(s: &Session) -> PageId {
    s.library
        .files
        .viewer
        .as_ref()
        .map(|v| v.file)
        .unwrap_or_default()
}

/// A picture block's view: its width (`w:<px>`) and its place on the line (`a:l|c|r`).
pub fn img_view(view: Option<&str>) -> (Option<f32>, char) {
    let mut out = (None, 'l');
    for word in view.unwrap_or_default().split_whitespace() {
        if let Some(w) = word.strip_prefix("w:") {
            out.0 = w.parse::<f32>().ok();
        } else if let Some(a) = word.strip_prefix("a:") {
            out.1 = match a {
                "c" => 'c',
                "r" => 'r',
                _ => 'l',
            };
        }
    }
    out
}

pub fn img_view_text(width: Option<f32>, align: char) -> Option<String> {
    let mut words = vec![];
    if let Some(w) = width {
        words.push(format!("w:{w}"));
    }
    if align != 'l' {
        words.push(format!("a:{align}"));
    }
    (!words.is_empty()).then(|| words.join(" "))
}

/// Left, centre, right: shown over the picture when the pointer is on it (mockup 59l).
fn align_bar(
    block: &str,
    align: char,
    group: &SharedString,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let mut bar = div()
        .absolute()
        .top(px(6.))
        .right(px(16.))
        .flex()
        .gap(px(2.))
        .p(px(2.))
        .rounded(RADIUS_MD)
        .bg(t.surface_raised)
        .border_1()
        .border_color(t.line_strong)
        .invisible()
        .group_hover(group.clone(), |d| d.visible());
    for (a, ico, label) in [
        ('l', "alignL", "Left"),
        ('c', "alignC", "Centre"),
        ('r', "alignR", "Right"),
    ] {
        let b = block.to_owned();
        bar = bar.child(
            icon_button(
                SharedString::from(format!("blk-align-{a}-{block}")),
                t,
                ico,
                true,
            )
            .when(a == align, |d| d.bg(t.accent_soft))
            .tooltip(tip(tr(label)))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.align_picture(&b, a, cx)
            }))
            .test_support(),
        );
    }
    bar.into_any_element()
}
