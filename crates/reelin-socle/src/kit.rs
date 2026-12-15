//! Emergency kit (screen 23, mockups 56b, 56b2, 56b3): A4 PDF pages to print, written directly
//! (PDF 1.4, the standard Helvetica and Courier fonts, no images). The kit holds everything to
//! note and keep: where the vault is and how it opens, its sync places with the secrets Cleis
//! keeps for them, the recovery key when it was just made (boxes to fill by hand otherwise),
//! the code at opening's key and recovery codes, the organizations (address, server key, backup
//! key) and the steps on a new computer. Never the master password: a line to write it by hand.

use crate::i18n::tr;
use std::fmt::Write as _;

/// One sync place, as printed.
#[derive(Clone, Debug, Default)]
pub struct KitPlace {
    /// "Main place" or "Copy".
    pub role: String,
    /// Provider name: Folder, OneDrive, GitHub, SFTP…
    pub kind: String,
    pub at: String,
    /// Further lines (account, server, branch, server key…).
    pub fields: Vec<(String, String)>,
    /// What Cleis keeps to reach it (password, token, private key), with its label.
    pub secret: Option<(String, String)>,
    /// Said when there is nothing to print (signs in through the browser).
    pub note: Option<String>,
}

/// One organization, as printed.
#[derive(Clone, Debug, Default)]
pub struct KitOrg {
    pub name: String,
    /// Server address, or the shared folder.
    pub address: String,
    pub server_keys: Vec<String>,
    pub role: String,
    /// Its recovery key is on: boxes to fill from its own sheet (Super Admins).
    pub recovery: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Kit {
    pub owner: String,
    pub computer: String,
    pub made: i64,
    pub vault: String,
    pub opens_with: String,
    pub has_password: bool,
    /// The recovery key just made (printed whole).
    pub recovery: Option<String>,
    /// When the current recovery key was made (boxes to fill), if there is one.
    pub recovery_made: Option<i64>,
    /// Code at opening: its authenticator key and unused recovery codes.
    pub open_code: Option<(String, Vec<String>)>,
    pub places: Vec<KitPlace>,
    pub orgs: Vec<KitOrg>,
    /// The key of the organization backups kept in this vault.
    pub backup_key: Option<String>,
}

/// The organization recovery key's own sheet (56b3), printed when the key is made.
#[derive(Clone, Debug, Default)]
pub struct OrgSheet {
    pub org: String,
    pub by: String,
    pub made: i64,
    pub key: String,
    pub address: String,
    pub server_keys: Vec<String>,
    pub supers: Vec<String>,
}

// ---------- PDF writing ----------

const W: f32 = 595.;
const H: f32 = 842.;
const LEFT: f32 = 50.;
const RIGHT: f32 = W - 50.;
const TOP: f32 = H - 46.;
const BOTTOM: f32 = 58.;
const INK: &str = "0.10 0.10 0.10";
const MUTED: &str = "0.36 0.36 0.36";
const FAINT: &str = "0.60 0.60 0.60";
const LINE: &str = "0.80 0.80 0.80";
const ACCENT: &str = "0.286 0.290 0.416";
const RED: &str = "0.706 0.137 0.094";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Font {
    Regular,
    Bold,
    Mono,
    MonoBold,
}

impl Font {
    fn name(self) -> &'static str {
        match self {
            Font::Regular => "F1",
            Font::Bold => "F2",
            Font::Mono => "F3",
            Font::MonoBold => "F4",
        }
    }
}

/// Helvetica's widths (thousandths of the size) for ASCII 32 to 126, from its AFM.
const HELV: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

fn width(s: &str, f: Font, size: f32) -> f32 {
    let units: f32 = s
        .chars()
        .map(|c| match f {
            Font::Mono | Font::MonoBold => 600.,
            _ => {
                let w = match c as u32 {
                    n @ 32..=126 => f32::from(HELV[(n - 32) as usize]),
                    _ => 556.,
                };
                if f == Font::Bold { w * 1.06 } else { w }
            }
        })
        .sum();
    units * size / 1000.
}

/// Escapes a string for a PDF literal in WinAnsi; other characters become `?`.
fn lit(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('(');
    for ch in s.chars() {
        let code = match ch {
            '(' | ')' | '\\' => {
                o.push('\\');
                o.push(ch);
                continue;
            }
            '€' => 0x80,
            '…' => 0x85,
            '‹' => 0x8b,
            'œ' => 0x9c,
            'Œ' => 0x8c,
            '‘' => 0x91,
            '’' => 0x92,
            '“' => 0x93,
            '”' => 0x94,
            '•' => 0x95,
            '–' => 0x96,
            '—' => 0x97,
            '›' => 0x9b,
            '\u{a0}' | '\u{202f}' => 0x20,
            c if (c as u32) < 0x80 => {
                o.push(c);
                continue;
            }
            c if (c as u32) <= 0xff => c as u32,
            _ => u32::from(b'?'),
        };
        let _ = write!(o, "\\{code:03o}");
    }
    o.push(')');
    o
}

/// Splits `s` into lines no wider than `max`, at spaces (a word longer than a line is cut).
fn wrap(s: &str, f: Font, size: f32, max: f32) -> Vec<String> {
    let mut lines = vec![];
    for para in s.split('\n') {
        let mut cur = String::new();
        for word in para.split(' ') {
            let tried = if cur.is_empty() {
                word.to_owned()
            } else {
                format!("{cur} {word}")
            };
            if width(&tried, f, size) <= max {
                cur = tried;
                continue;
            }
            if !cur.is_empty() {
                lines.push(std::mem::take(&mut cur));
            }
            // A word wider than the line (a path, a key): cut it.
            let mut piece = String::new();
            for c in word.chars() {
                piece.push(c);
                if width(&piece, f, size) > max {
                    piece.pop();
                    lines.push(std::mem::take(&mut piece));
                    piece.push(c);
                }
            }
            cur = piece;
        }
        lines.push(cur);
    }
    lines
}

struct Doc {
    pages: Vec<String>,
    c: String,
    y: f32,
    footer: String,
}

impl Doc {
    fn new(footer: String) -> Self {
        Self {
            pages: vec![],
            c: String::new(),
            y: TOP,
            footer,
        }
    }

    fn text_at(&mut self, x: f32, y: f32, f: Font, size: f32, rgb: &str, s: &str) {
        let _ = writeln!(
            self.c,
            "BT {rgb} rg /{} {size} Tf {x:.1} {y:.1} Td {} Tj ET",
            f.name(),
            lit(s)
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, stroke: &str, lw: f32, dash: bool) {
        let d = if dash { "[3 2] 0 d" } else { "[] 0 d" };
        let _ = writeln!(
            self.c,
            "{stroke} RG {lw} w {d} {x:.1} {y:.1} {w:.1} {h:.1} re S [] 0 d"
        );
    }

    fn hline(&mut self, x0: f32, x1: f32, y: f32, rgb: &str, lw: f32) {
        let _ = writeln!(
            self.c,
            "{rgb} RG {lw} w {x0:.1} {y:.1} m {x1:.1} {y:.1} l S"
        );
    }

    fn disc(&mut self, cx: f32, cy: f32, r: f32, rgb: &str) {
        let k = r * 0.5523;
        let _ = writeln!(
            self.c,
            "{rgb} rg {:.1} {cy:.1} m {:.1} {:.1} {:.1} {:.1} {cx:.1} {:.1} c {:.1} {:.1} {:.1} {:.1} {:.1} {cy:.1} c {:.1} {:.1} {:.1} {:.1} {cx:.1} {:.1} c {:.1} {:.1} {:.1} {:.1} {:.1} {cy:.1} c f",
            cx + r,
            cx + r,
            cy + k,
            cx + k,
            cy + r,
            cy + r,
            cx - k,
            cy + r,
            cx - r,
            cy + k,
            cx - r,
            cx - r,
            cy - k,
            cx - k,
            cy - r,
            cy - r,
            cx + k,
            cy - r,
            cx + r,
            cy - k,
            cx + r,
        );
    }

    /// Room for `h` more points on this page, or a new page.
    fn need(&mut self, h: f32) {
        if self.y - h < BOTTOM {
            self.end_page();
        }
    }

    fn end_page(&mut self) {
        let c = std::mem::take(&mut self.c);
        self.pages.push(c);
        self.y = TOP;
    }

    /// Prose lines, wrapped.
    fn para(&mut self, x: f32, s: &str, f: Font, size: f32, rgb: &str) {
        for l in wrap(s, f, size, RIGHT - x) {
            self.need(size * 1.5);
            self.text_at(x, self.y - size, f, size, rgb, &l);
            self.y -= size * 1.5;
        }
    }

    fn section(&mut self, n: usize, title: &str, note: Option<&str>) {
        self.need(60.);
        self.y -= 10.;
        let base = self.y - 11.;
        self.disc(LEFT + 6.5, base + 3.5, 6.5, INK);
        let num = n.to_string();
        let nw = width(&num, Font::Bold, 7.5);
        self.text_at(
            LEFT + 6.5 - nw / 2.,
            base + 1.,
            Font::Bold,
            7.5,
            "1 1 1",
            &num,
        );
        self.text_at(LEFT + 20., base, Font::Bold, 11., INK, title);
        if let Some(n) = note {
            let w = width(n, Font::Regular, 8.);
            self.text_at(RIGHT - w, base, Font::Regular, 8., FAINT, n);
        }
        self.y = base - 6.;
        self.hline(LEFT, RIGHT, self.y, INK, 1.1);
        self.y -= 8.;
    }

    /// A label and its value (value wrapped beside the label).
    fn field(&mut self, k: &str, v: &str, mono: bool) {
        let (f, size) = if mono {
            (Font::Mono, 8.)
        } else {
            (Font::Regular, 8.5)
        };
        let x = LEFT + 100.;
        let lines = wrap(v, f, size, RIGHT - x);
        self.need(13. * lines.len() as f32);
        self.text_at(LEFT, self.y - 9., Font::Regular, 8.5, MUTED, k);
        for l in lines {
            self.text_at(x, self.y - 9., f, size, INK, &l);
            self.y -= 13.;
        }
    }

    /// A key in a framed box: printed in groups, or boxes to fill by hand (13 groups).
    fn key_box(&mut self, label: &str, right: &str, key: Option<&str>, groups: usize) {
        let inner = RIGHT - LEFT - 20.;
        let lines: Vec<String> = match key {
            Some(k) => wrap(k, Font::MonoBold, 11., inner),
            None => vec![],
        };
        let blank_rows = groups.div_ceil(8);
        let body = if key.is_some() {
            lines.len() as f32 * 16.
        } else {
            blank_rows as f32 * 20.
        };
        let h = 26. + body;
        self.need(h + 6.);
        let top = self.y;
        self.rect(
            LEFT,
            top - h,
            RIGHT - LEFT,
            h,
            if key.is_some() { INK } else { MUTED },
            1.,
            key.is_none(),
        );
        self.text_at(LEFT + 10., top - 14., Font::Regular, 7.5, MUTED, label);
        let rw = width(right, Font::Regular, 7.5);
        self.text_at(
            RIGHT - 10. - rw,
            top - 14.,
            Font::Regular,
            7.5,
            MUTED,
            right,
        );
        let mut y = top - 32.;
        if key.is_some() {
            for l in &lines {
                self.text_at(LEFT + 10., y, Font::MonoBold, 11., INK, l);
                y -= 16.;
            }
        } else {
            let cell = 44.;
            let gap = (inner - cell * 8.) / 7.;
            for i in 0..groups {
                let (row, col) = (i / 8, i % 8);
                let x = LEFT + 10. + col as f32 * (cell + gap);
                let yy = top - 40. - row as f32 * 20.;
                self.hline(x, x + cell, yy, LINE, 1.);
            }
        }
        self.y = top - h - 6.;
    }

    /// A box to write in by hand, under its label.
    fn write_box(&mut self, label: &str, h: f32) {
        self.need(h + 20.);
        self.text_at(LEFT, self.y - 8., Font::Regular, 8., MUTED, label);
        self.y -= 14.;
        self.rect(LEFT, self.y - h, RIGHT - LEFT, h, LINE, 0.8, false);
        self.hline(LEFT + 10., RIGHT - 10., self.y - h + 9., LINE, 0.6);
        self.y -= h + 6.;
    }

    fn steps(&mut self, steps: &[String]) {
        for (i, s) in steps.iter().enumerate() {
            let lines = wrap(s, Font::Regular, 9., RIGHT - LEFT - 14.);
            self.need(14. * lines.len() as f32);
            self.text_at(
                LEFT,
                self.y - 9.,
                Font::Regular,
                9.,
                INK,
                &format!("{}.", i + 1),
            );
            for l in lines {
                self.text_at(LEFT + 14., self.y - 9., Font::Regular, 9., INK, &l);
                self.y -= 14.;
            }
        }
    }

    /// Title block at the top of the first page.
    fn header(&mut self, title: &str, sub: &str, right: &[(&str, bool)]) {
        let y = self.y;
        // Square mark with a key outline.
        let _ = writeln!(self.c, "{ACCENT} rg {LEFT:.1} {:.1} 28 28 re f", y - 28.);
        let _ = writeln!(
            self.c,
            "1 1 1 RG 1.6 w {:.1} {:.1} m {:.1} {:.1} l S {:.1} {:.1} m {:.1} {:.1} l S",
            LEFT + 12.,
            y - 16.,
            LEFT + 21.,
            y - 7.,
            LEFT + 18.,
            y - 10.,
            LEFT + 20.,
            y - 12.,
        );
        self.disc(LEFT + 10., y - 18., 4.2, "1 1 1");
        self.disc(LEFT + 10., y - 18., 2.4, ACCENT);
        self.text_at(LEFT + 38., y - 14., Font::Bold, 18., INK, title);
        self.text_at(LEFT + 38., y - 27., Font::Regular, 8.5, MUTED, sub);
        let mut ry = y - 8.;
        for (l, red) in right {
            for line in wrap(l, Font::Regular, 7.5, 190.) {
                let f = if *red { Font::Bold } else { Font::Regular };
                let w = width(&line, f, 7.5);
                self.text_at(RIGHT - w, ry, f, 7.5, if *red { RED } else { MUTED }, &line);
                ry -= 10.;
            }
        }
        self.y = y - 40.;
    }

    fn finish(mut self) -> Vec<u8> {
        if !self.c.is_empty() || self.pages.is_empty() {
            self.end_page();
        }
        let n = self.pages.len();
        let kept = tr("Kept at:");
        let pages: Vec<String> = self
            .pages
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let mut c = c.clone();
                let _ = writeln!(c, "{LINE} RG 0.6 w {LEFT:.1} 50 m {RIGHT:.1} 50 l S");
                let foot = if n > 1 {
                    format!("{} · {}/{n}", self.footer, i + 1)
                } else {
                    self.footer.clone()
                };
                let _ = writeln!(
                    c,
                    "BT {FAINT} rg /F1 7.5 Tf {LEFT:.1} 38 Td {} Tj ET",
                    lit(&foot)
                );
                let k = format!("{kept} ______________________");
                let w = width(&k, Font::Regular, 7.5);
                let _ = writeln!(
                    c,
                    "BT {FAINT} rg /F1 7.5 Tf {:.1} 38 Td {} Tj ET",
                    RIGHT - w,
                    lit(&k)
                );
                c
            })
            .collect();
        pdf(&pages)
    }
}

/// The PDF file around the pages' content streams.
fn pdf(pages: &[String]) -> Vec<u8> {
    // 1 catalog, 2 pages, 3-6 fonts, then a page and its contents for each page.
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        String::new(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_owned(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>"
            .to_owned(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>"
            .to_owned(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier-Bold /Encoding /WinAnsiEncoding >>"
            .to_owned(),
    ];
    let mut kids = vec![];
    for c in pages {
        let page = objects.len() + 1;
        kids.push(format!("{page} 0 R"));
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {W} {H}] /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R /F4 6 0 R >> >> /Contents {} 0 R >>",
            page + 1
        ));
        objects.push(format!("<< /Length {} >>\nstream\n{c}endstream", c.len()));
    }
    objects[1] = format!(
        "<< /Type /Pages /Kids [{}] /Count {} >>",
        kids.join(" "),
        pages.len()
    );
    let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = vec![];
    for (i, o) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    let mut x = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for o in offsets {
        let _ = writeln!(x, "{o:010} 00000 n ");
    }
    let _ = write!(
        x,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    );
    out.extend_from_slice(x.as_bytes());
    out
}

/// A key in groups of four with dashes, as Cleis shows it.
fn grouped(k: &str) -> String {
    let flat: Vec<char> = k.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    flat.chunks(4)
        .map(|c| c.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("-")
}

// ---------- The kit ----------

pub fn emergency_kit(k: &Kit) -> Vec<u8> {
    let mut d = Doc::new(tr("Cleis · emergency kit · keep the latest one only").to_owned());
    let mut sub = vec![];
    if !k.owner.trim().is_empty() {
        sub.push(k.owner.clone());
    }
    sub.push(crate::trf!("made on {}", crate::format::date(k.made)));
    sub.push(k.computer.clone());
    d.header(
        tr("Emergency kit"),
        &sub.join(" · "),
        &[
            (tr("Print it, keep it away from the computer."), false),
            (tr("Whoever holds this page can open your vault."), true),
        ],
    );
    let mut n = 0;
    let mut next = || {
        n += 1;
        n
    };

    d.section(next(), tr("Your vault"), None);
    d.field(tr("On this computer"), &k.vault, true);
    d.field(tr("Opens with"), &k.opens_with, false);

    d.section(next(), tr("Master password"), Some(tr("by hand")));
    if k.has_password {
        d.write_box(
            tr("Write it by hand — Cleis never keeps it, and never prints it"),
            30.,
        );
    } else {
        d.para(
            LEFT,
            tr("This vault has no master password: the recovery key below opens it."),
            Font::Regular,
            8.5,
            MUTED,
        );
    }

    let recovery_n = next();
    d.section(recovery_n, tr("Recovery key"), None);
    match (&k.recovery, k.recovery_made) {
        (Some(key), made) => {
            d.key_box(
                tr("Opens the vault without the master password, on any computer"),
                &crate::trf!("Made {}", crate::format::date(made.unwrap_or(k.made))),
                Some(&grouped(key)),
                13,
            );
            d.para(
                LEFT,
                tr("Printed now because the key was just made. Replacing it later makes this kit useless: print the new one."),
                Font::Regular,
                7.5,
                MUTED,
            );
        }
        (None, Some(made)) => {
            d.key_box(
                tr("Opens the vault without the master password, on any computer"),
                &crate::trf!("Made {}", crate::format::date(made)),
                None,
                13,
            );
            d.para(
                LEFT,
                tr("Cleis does not keep it: copy it by hand from your note, or replace it in Settings › Account to print a full kit."),
                Font::Regular,
                7.5,
                MUTED,
            );
        }
        (None, None) => d.para(
            LEFT,
            tr("No recovery key yet: make one in Settings › Account, then print the kit it offers."),
            Font::Regular,
            8.5,
            MUTED,
        ),
    }
    if let Some((secret, codes)) = &k.open_code {
        d.y -= 4.;
        d.field(tr("Code at opening"), &grouped(secret), true);
        if !codes.is_empty() {
            d.field(tr("Its recovery codes"), &codes.join("   "), true);
        }
    }

    if !k.places.is_empty() {
        d.section(next(), tr("Sync places"), None);
        for (i, p) in k.places.iter().enumerate() {
            if i > 0 {
                d.y -= 6.;
            }
            d.need(30.);
            d.text_at(
                LEFT,
                d.y - 9.,
                Font::Bold,
                9.,
                INK,
                &format!("{} · {}", p.role, p.kind),
            );
            d.y -= 15.;
            d.field(tr("Where"), &p.at, true);
            for (k, v) in &p.fields {
                d.field(k, v, true);
            }
            if let Some((label, secret)) = &p.secret {
                d.field(label, secret, true);
            }
            if let Some(note) = &p.note {
                d.field("", note, false);
            }
        }
    }

    for o in &k.orgs {
        d.section(next(), &crate::trf!("{} — organization", o.name), None);
        d.field(tr("Server"), &o.address, true);
        for (i, f) in o.server_keys.iter().enumerate() {
            d.field(if i == 0 { tr("Server key") } else { "" }, f, true);
        }
        if !o.role.is_empty() {
            d.field(tr("Your role"), &o.role, false);
        }
        if o.recovery {
            d.y -= 4.;
            d.key_box(
                tr("Organization recovery key — opens its spaces if every admin loses access"),
                tr("Printed on its own sheet when made"),
                None,
                13,
            );
        }
    }
    if let Some(b) = &k.backup_key {
        if k.orgs.is_empty() {
            d.section(next(), tr("Organizations"), None);
        }
        d.y -= 4.;
        d.key_box(
            tr("Backup key — opens the organization backups (.cleisorg)"),
            tr("Kept in this vault"),
            Some(&grouped(b)),
            13,
        );
    }

    // The steps stay together.
    d.need(96.);
    d.section(next(), tr("On a new computer"), None);
    d.steps(&[
        tr("Install Cleis from github.com/matv-studio/Cleis/releases.").to_owned(),
        tr("Choose Restore my vault, then one of the sync places above.").to_owned(),
        crate::trf!(
            "Type the master password — or the recovery key ({}) if it is lost.",
            recovery_n
        ),
        tr("Organizations come back by themselves; check the server key above if Cleis asks.")
            .to_owned(),
    ]);
    d.finish()
}

/// The organization recovery key's sheet (56b3).
pub fn org_recovery_sheet(o: &OrgSheet) -> Vec<u8> {
    let mut d =
        Doc::new(tr("Cleis · organization recovery key · keep the latest one only").to_owned());
    let sub = if o.by.is_empty() {
        crate::trf!("{} · made on {}", o.org, crate::format::date(o.made))
    } else {
        crate::trf!(
            "{} · made by {} on {}",
            o.org,
            o.by,
            crate::format::date(o.made)
        )
    };
    d.header(
        tr("Organization recovery key"),
        &sub,
        &[
            (tr("Keep it in a safe, away from the computers."), false),
            (tr("It opens every space of the organization."), true),
        ],
    );
    d.section(1, tr("The key"), None);
    d.key_box(
        tr("Opens the spaces if every admin loses access"),
        &crate::trf!("Made {}", crate::format::date(o.made)),
        Some(&o.key),
        13,
    );
    d.para(
        LEFT,
        tr("Cleis keeps only its public half. Making a new one (Settings › Encryption) makes this sheet useless."),
        Font::Regular,
        7.5,
        MUTED,
    );
    d.section(2, tr("Organization"), None);
    d.field(tr("Name"), &o.org, false);
    d.field(tr("Server"), &o.address, true);
    for (i, f) in o.server_keys.iter().enumerate() {
        d.field(if i == 0 { tr("Server key") } else { "" }, f, true);
    }
    if !o.supers.is_empty() {
        d.field(tr("Admins"), &o.supers.join(" · "), false);
    }
    d.section(3, tr("When to use it"), None);
    d.steps(&[
        tr("Every admin has lost access, or a space shows Key missing.").to_owned(),
        tr("An Admin opens Settings › Encryption › Use the recovery key.").to_owned(),
        tr("Choose this sheet's PDF there, or a text file with the key typed in: the spaces are given back to the members.")
            .to_owned(),
    ]);
    d.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Kit {
        Kit {
            owner: "Lea Martin".into(),
            computer: "LAPTOP-LEA".into(),
            made: 1_795_000_000,
            vault: "C:\\Users\\lea\\AppData\\Roaming\\Cleis\\vault.cleis".into(),
            opens_with: "Master password".into(),
            has_password: true,
            recovery: Some(
                "7QKM-4D2X-H9RT-0WBC-PZ61-N8VA-E3JS-Y5GF-K2QD-M7XR-T4HB-C9WN-P6EG".into(),
            ),
            recovery_made: Some(1_795_000_000),
            open_code: Some(("JBSWY3DPEHPK3PXP".into(), vec!["k7m2-x9pq".into()])),
            places: vec![KitPlace {
                role: "Main place".into(),
                kind: "SFTP".into(),
                at: "lea@nas.example-studio.lan:/share/vault.cleis".into(),
                fields: vec![("Server key".into(), "SHA256:abcd".into())],
                secret: Some(("Password".into(), "pa(ss)word".into())),
                note: None,
            }],
            orgs: vec![KitOrg {
                name: "Example Studio".into(),
                address: "vault.example-studio.lan:8443".into(),
                server_keys: vec!["SHA256:5ea1·07c3·9b44·2fd8".into()],
                role: "Admin".into(),
                recovery: true,
            }],
            backup_key: Some("A6F2QKQTR3XM7DWHE2PBN5JCVZGZ4TQSKJHRW6YAM3FDXQBEQA4A".into()),
        }
    }

    #[test]
    fn kit_is_a_pdf_with_every_key() {
        let pdf = emergency_kit(&sample());
        // To look at it: CLEIS_KIT_OUT=folder cargo test -p cleis-app kit_
        if let Some(d) = std::env::var_os("CLEIS_KIT_OUT") {
            let d = std::path::PathBuf::from(d);
            std::fs::write(d.join("kit.pdf"), &pdf).unwrap();
            let mut later = sample();
            later.recovery = None;
            std::fs::write(d.join("kit-later.pdf"), emergency_kit(&later)).unwrap();
        }
        let s = String::from_utf8_lossy(&pdf);
        assert!(s.starts_with("%PDF-1.4"));
        assert!(s.trim_end().ends_with("%%EOF"));
        for needle in [
            "(7QKM-4D2X-H9RT",
            "(pa\\(ss\\)word)",
            "(A6F2-QKQT-R3XM",
            "(JBSW-Y3DP-EHPK-3PXP)",
            "(k7m2-x9pq)",
            "(vault.example-studio.lan:8443)",
            "(SHA256:5ea1\\267",
        ] {
            assert!(s.contains(needle), "{needle}");
        }
        // The xref offset points at the table.
        let start: usize = s
            .rsplit("startxref\n")
            .next()
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert!(pdf[start..].starts_with(b"xref"));
    }

    #[test]
    fn kit_without_the_key_leaves_boxes() {
        let mut k = sample();
        k.recovery = None;
        let s = String::from_utf8_lossy(&emergency_kit(&k)).into_owned();
        assert!(!s.contains("7QKM"));
        assert!(s.contains("copy it by hand"));
    }

    #[test]
    fn long_kits_take_more_pages() {
        let mut k = sample();
        for _ in 0..12 {
            k.places.push(k.places[0].clone());
        }
        let s = String::from_utf8_lossy(&emergency_kit(&k)).into_owned();
        assert!(s.contains("/Count 2") || s.contains("/Count 3"));
    }

    #[test]
    fn org_sheet_holds_the_key() {
        let s = String::from_utf8_lossy(&org_recovery_sheet(&OrgSheet {
            org: "Example Studio".into(),
            by: "Lea Martin".into(),
            made: 1_795_000_000,
            key: "H4TR-GXQM-2KDW".into(),
            address: "vault.example-studio.lan:8443".into(),
            server_keys: vec![],
            supers: vec!["Lea Martin".into()],
        }))
        .into_owned();
        assert!(s.contains("(H4TR-GXQM-2KDW)"));
    }

    #[test]
    fn org_key_reads_back_from_its_sheet() {
        let kp = seamline_crypto::KeyPair::generate().unwrap();
        let pdf = org_recovery_sheet(&OrgSheet {
            org: "Example Studio".into(),
            key: crate::org::recovery_text(&kp),
            ..Default::default()
        });
        let back = crate::org::parse_recovery(&String::from_utf8_lossy(&pdf)).unwrap();
        assert_eq!(back.public().0, kp.public().0);
    }

    #[test]
    fn wrapping_cuts_long_words() {
        let l = wrap(&"x".repeat(300), Font::Mono, 8., 100.);
        assert!(l.len() > 1 && l.iter().all(|s| width(s, Font::Mono, 8.) <= 100.));
    }
}
