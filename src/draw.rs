//! Fonts and the display list. The engraver emits [`Item`]s in millimetres; the screen, PNG,
//! SVG and PDF outputs all turn the same outlines into ink, so they can't disagree.

use crate::model::{Id, Tick};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use ttf_parser::{Face, OutlineBuilder};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Font {
    Music,
    Serif,
    SerifI,
    SerifB,
    SerifBI,
    Old,
    OldI,
    OldB,
    Sans,
    SansB,
    Narrow,
    NarrowB,
    Mono,
    MonoB,
    Poster,
    /// A text face outside this list, see [`crate::fonts`].
    Extra(u16),
}
pub const FONT_FILES: [(Font, &[u8]); 15] = [
    (Font::Music, include_bytes!("../assets/fonts/Bravura.otf")),
    (Font::Serif, include_bytes!("../assets/fonts/PT_Serif-Web-Regular.ttf")),
    (Font::SerifI, include_bytes!("../assets/fonts/PT_Serif-Web-Italic.ttf")),
    (Font::SerifB, include_bytes!("../assets/fonts/PT_Serif-Web-Bold.ttf")),
    (Font::SerifBI, include_bytes!("../assets/fonts/PT_Serif-Web-BoldItalic.ttf")),
    (Font::Old, include_bytes!("../assets/fonts/OldStandard-Regular.ttf")),
    (Font::OldI, include_bytes!("../assets/fonts/OldStandard-Italic.ttf")),
    (Font::OldB, include_bytes!("../assets/fonts/OldStandard-Bold.ttf")),
    (Font::Sans, include_bytes!("../assets/fonts/PT_Sans-Web-Regular.ttf")),
    (Font::SansB, include_bytes!("../assets/fonts/PT_Sans-Web-Bold.ttf")),
    (Font::Narrow, include_bytes!("../assets/fonts/PT_Sans-Narrow-Web-Regular.ttf")),
    (Font::NarrowB, include_bytes!("../assets/fonts/PT_Sans-Narrow-Web-Bold.ttf")),
    (Font::Mono, include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf")),
    (Font::MonoB, include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf")),
    (Font::Poster, include_bytes!("../assets/fonts/RussoOne-Regular.ttf")),
];
/// Text families with faces in this list.
pub const TEXT_FONTS: [&str; 3] = ["PT Serif", "Old Standard", "PT Sans"];

/// Pick a face of a text family.
pub fn text_font(family: &str, bold: bool, italic: bool) -> Font {
    match (family, bold, italic) {
        ("Old Standard", true, _) => Font::OldB,
        ("Old Standard", _, true) => Font::OldI,
        ("Old Standard", ..) => Font::Old,
        ("PT Sans", true, _) => Font::SansB,
        ("PT Sans", ..) => Font::Sans,
        (_, true, true) => Font::SerifBI,
        (_, true, _) => Font::SerifB,
        (_, _, true) => Font::SerifI,
        _ => Font::Serif,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    M(f32, f32),
    L(f32, f32),
    Q(f32, f32, f32, f32),
    C(f32, f32, f32, f32, f32, f32),
    Z,
}
/// A glyph with an em of 1 and y pointing down.
#[derive(Default)]
pub struct Glyph {
    pub path: Vec<Cmd>,
    pub adv: f32,
    /// x0, y0, x1, y1
    pub bb: [f32; 4],
    pub skia: Option<tiny_skia::Path>,
}
struct Out<'a> {
    s: f32,
    v: &'a mut Vec<Cmd>,
}
impl OutlineBuilder for Out<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.v.push(Cmd::M(x * self.s, -y * self.s));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.v.push(Cmd::L(x * self.s, -y * self.s));
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.v.push(Cmd::Q(a * self.s, -b * self.s, x * self.s, -y * self.s));
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.v.push(Cmd::C(a * self.s, -b * self.s, c * self.s, -d * self.s, x * self.s, -y * self.s));
    }
    fn close(&mut self) {
        self.v.push(Cmd::Z);
    }
}
pub(crate) struct Loaded {
    face: Face<'static>,
    cache: Mutex<HashMap<char, Arc<Glyph>>>,
}
impl Loaded {
    pub fn new(face: Face<'static>) -> Loaded {
        Loaded { face, cache: Mutex::default() }
    }
}
fn loaded(f: Font) -> &'static Loaded {
    if let Font::Extra(n) = f {
        return crate::fonts::extra(n);
    }
    static FONTS: OnceLock<Vec<Loaded>> = OnceLock::new();
    let all = FONTS.get_or_init(|| FONT_FILES.iter().map(|(_, d)| Loaded { face: Face::parse(d, 0).expect("embedded font"), cache: Mutex::default() }).collect());
    &all[FONT_FILES.iter().position(|x| x.0 == f).unwrap()]
}
pub fn glyph(f: Font, c: char) -> Arc<Glyph> {
    thread_local!(static LOCAL: std::cell::RefCell<HashMap<(Font, char), Arc<Glyph>>> = Default::default());
    LOCAL.with(|l| {
        l.borrow_mut()
            .entry((f, c))
            .or_insert_with(|| {
                let fd = loaded(f);
                fd.cache.lock().unwrap().entry(c).or_insert_with(|| Arc::new(load(&fd.face, c))).clone()
            })
            .clone()
    })
}
fn load(face: &Face, c: char) -> Glyph {
    let s = 1.0 / face.units_per_em() as f32;
    // Accidentals inside words borrow the music font's shapes at text size.
    if let Some(m) = [('♭', '\u{E260}'), ('♮', '\u{E261}'), ('♯', '\u{E262}')].iter().find(|x| x.0 == c).map(|x| x.1) {
        let g = load(&loaded(Font::Music).face, m);
        let (k, dy) = if c == '♭' { (1.1, -0.19) } else { (0.88, -0.31) };
        let path = place(&g.path, k, 0.03, dy);
        let bb = [g.bb[0] * k + 0.03, g.bb[1] * k + dy, g.bb[2] * k + 0.03, g.bb[3] * k + dy];
        return Glyph { skia: to_skia(&path), path, adv: g.bb[2] * k + 0.07, bb };
    }
    // Fonts from elsewhere may lack letters that PT Serif has.
    let serif = &loaded(Font::Serif).face;
    if !std::ptr::eq(face, serif) && face.glyph_index(c).is_none() && serif.glyph_index(c).is_some() {
        return load(serif, c);
    }
    // A text font without the character falls back to a plain hyphen, never to nothing.
    let Some(id) = face.glyph_index(c).or_else(|| face.glyph_index('-')) else { return Glyph::default() };
    let mut path = vec![];
    let bb = face.outline_glyph(id, &mut Out { s, v: &mut path }).map_or([0.0; 4], |r| [r.x_min as f32 * s, -r.y_max as f32 * s, r.x_max as f32 * s, -r.y_min as f32 * s]);
    let skia = to_skia(&path);
    Glyph { path, adv: face.glyph_hor_advance(id).unwrap_or(0) as f32 * s, bb, skia }
}
pub fn to_skia(p: &[Cmd]) -> Option<tiny_skia::Path> {
    let mut b = tiny_skia::PathBuilder::new();
    for c in p {
        match *c {
            Cmd::M(x, y) => b.move_to(x, y),
            Cmd::L(x, y) => b.line_to(x, y),
            Cmd::Q(a, c, x, y) => b.quad_to(a, c, x, y),
            Cmd::C(a, c, d, e, x, y) => b.cubic_to(a, c, d, e, x, y),
            Cmd::Z => b.close(),
        }
    }
    b.finish()
}
pub fn text_width(f: Font, s: &str, size: f32) -> f32 {
    s.chars().map(|c| glyph(f, c).adv).sum::<f32>() * size
}

/// Something in the score that can be clicked, selected and inspected.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Elem {
    Note { staff: usize, bar: usize, voice: usize, ev: Id, n: usize },
    Rest { staff: usize, bar: usize, voice: usize, ev: Id },
    BarRest { staff: usize, bar: usize },
    /// The grace notes before a chord.
    Grace { staff: usize, bar: usize, voice: usize, ev: Id },
    Lyric { staff: usize, bar: usize, voice: usize, ev: Id, verse: u8 },
    Mark { staff: usize, bar: usize, id: Id },
    Span { id: Id },
    Tempo { bar: usize, id: Id },
    Rehearsal { bar: usize },
    Jump { bar: usize, ix: usize },
    Barline { bar: usize },
    /// The sign that opens a repeat, before a bar.
    Repeat { bar: usize },
    Clef { staff: usize, bar: usize, tick: Tick },
    Key { bar: usize },
    Time { bar: usize },
    Name { staff: usize },
    /// A small part of a chord or rest that has its own place.
    Extra { staff: usize, bar: usize, voice: usize, ev: Id, what: What },
    /// The bar number at the start of a line.
    Number { bar: usize },
    /// The words where a player picks up another instrument.
    Change { staff: usize, bar: usize },
    /// The line about strings and capo over a fretted instrument.
    Tuning { staff: usize },
    /// 0 title, 1 subtitle, 2 composer, 3 lyricist, 4 copyright
    Meta(u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum What {
    /// An articulation, by the number of its bit.
    Art(u8),
    /// The accidental and the tie of one note of the chord.
    Acc(u8),
    Tie(u8),
    /// The number and bracket of a tuplet, kept by its first note.
    Tup,
    Finger,
    /// Left-hand finger, right-hand finger and string number of one note.
    Lh(u8),
    Rh(u8),
    Str(u8),
    /// The end of the stem. Under a beam the first one carries the beam and the last one its slant.
    Stem,
    Arp,
    /// The line of a slide: 0 to the next note, 1 into the note, 2 out of it. The one on the
    /// tablature has its own place.
    Slide { n: u8, kind: u8, tab: bool },
    /// The sign of a bend, and the slur of hammer-ons and pull-offs that begins at a note.
    Bend { n: u8, tab: bool },
    Hopo { n: u8, tab: bool },
}
impl What {
    /// Which note of the chord it belongs to.
    pub fn head(&self) -> Option<usize> {
        let mut w = *self;
        w.head_mut().map(|n| *n as usize)
    }
    pub fn head_mut(&mut self) -> Option<&mut u8> {
        match self {
            What::Acc(n) | What::Tie(n) | What::Lh(n) | What::Rh(n) | What::Str(n) | What::Slide { n, .. } | What::Bend { n, .. } | What::Hopo { n, .. } => Some(n),
            _ => None,
        }
    }
    /// Has two ends that can be pulled, each with a place of its own.
    pub fn pulls(&self) -> bool {
        matches!(self, What::Slide { .. } | What::Bend { .. } | What::Hopo { .. })
    }
    pub fn key(&self) -> String {
        match self {
            What::Art(n) => format!("art{n}"),
            What::Acc(n) => format!("acc{n}"),
            What::Tie(n) => format!("tie{n}"),
            What::Tup => "tup".into(),
            What::Finger => "finger".into(),
            What::Lh(n) => format!("lh{n}"),
            What::Rh(n) => format!("rh{n}"),
            What::Str(n) => format!("str{n}"),
            What::Stem => "stem".into(),
            What::Arp => "arp".into(),
            What::Slide { n, kind, tab } => format!("slide{kind}{}{n}", if *tab { "t" } else { "" }),
            What::Bend { n, tab } => format!("bend{}{n}", if *tab { "t" } else { "" }),
            What::Hopo { n, tab } => format!("hopo{}{n}", if *tab { "t" } else { "" }),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ink {
    Ink,
    /// Paper colour, to blank something out.
    Paper,
    Rgb([u8; 3]),
}

#[derive(Clone, Debug)]
pub enum Shape {
    Glyph { c: char, size: f32, x: f32, y: f32 },
    Text { font: Font, s: String, size: f32, x: f32, y: f32 },
    Line { a: [f32; 2], b: [f32; 2], w: f32 },
    Poly(Vec<[f32; 2]>),
    /// Tapered curve: four control points and its thickness in the middle.
    Curve([[f32; 2]; 4], f32),
    /// One outline of a symbol of the user's own; `size` is a staff space.
    Art { part: std::sync::Arc<crate::art::Part>, size: f32, x: f32, y: f32 },
}
#[derive(Clone, Debug)]
pub struct Item {
    pub shape: Shape,
    pub elem: Option<Elem>,
    pub ink: Ink,
    pub bb: [f32; 4],
}
impl Item {
    pub fn new(shape: Shape, elem: Option<Elem>) -> Item {
        let bb = shape.bounds();
        Item { shape, elem, ink: Ink::Ink, bb }
    }
    pub fn shift(&mut self, dx: f32, dy: f32) {
        self.bb = [self.bb[0] + dx, self.bb[1] + dy, self.bb[2] + dx, self.bb[3] + dy];
        match &mut self.shape {
            Shape::Glyph { x, y, .. } | Shape::Text { x, y, .. } | Shape::Art { x, y, .. } => {
                *x += dx;
                *y += dy;
            }
            Shape::Line { a, b, .. } => {
                for p in [a, b] {
                    p[0] += dx;
                    p[1] += dy;
                }
            }
            Shape::Poly(v) => v.iter_mut().for_each(|p| {
                p[0] += dx;
                p[1] += dy;
            }),
            Shape::Curve(v, _) => v.iter_mut().for_each(|p| {
                p[0] += dx;
                p[1] += dy;
            }),
        }
    }
}
pub fn bezier(p: &[[f32; 2]; 4], t: f32) -> [f32; 2] {
    let u = 1.0 - t;
    let k = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    [0, 1].map(|i| (0..4).map(|j| p[j][i] * k[j]).sum())
}
fn hull(p: impl Iterator<Item = [f32; 2]>) -> [f32; 4] {
    p.fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])])
}
impl Shape {
    pub fn bounds(&self) -> [f32; 4] {
        match self {
            Shape::Glyph { c, size, x, y } => {
                let b = glyph(Font::Music, *c).bb;
                [x + b[0] * size, y + b[1] * size, x + b[2] * size, y + b[3] * size]
            }
            Shape::Text { font, s, size, x, y } => {
                let mut b = [*x, *y, *x, *y];
                let mut p = *x;
                for c in s.chars() {
                    let g = glyph(*font, c);
                    b = [b[0].min(p + g.bb[0] * size), b[1].min(y + g.bb[1] * size), b[2].max(p + g.bb[2] * size), b[3].max(y + g.bb[3] * size)];
                    p += g.adv * size;
                }
                b
            }
            Shape::Line { a, b, w } => {
                let h = w / 2.0;
                let r = hull([*a, *b].into_iter());
                [r[0] - h, r[1] - h, r[2] + h, r[3] + h]
            }
            Shape::Poly(v) => hull(v.iter().copied()),
            Shape::Art { part, size, x, y } => [x + part.bb[0] * size, y + part.bb[1] * size, x + part.bb[2] * size, y + part.bb[3] * size],
            Shape::Curve(p, w) => {
                let r = hull((0..=8).map(|i| bezier(p, i as f32 / 8.0)));
                [r[0], r[1] - w / 2.0, r[2], r[3] + w / 2.0]
            }
        }
    }
    /// Where its outline crosses itself it is open rather than filled.
    pub fn even(&self) -> bool {
        matches!(self, Shape::Art { part, .. } if part.even)
    }
    /// The filled outline, for exporters.
    pub fn outline(&self) -> Vec<Cmd> {
        match self {
            Shape::Glyph { c, size, x, y } => place(&glyph(Font::Music, *c).path, *size, *x, *y),
            Shape::Text { font, s, size, x, y } => {
                let mut p = *x;
                let mut out = vec![];
                for c in s.chars() {
                    let g = glyph(*font, c);
                    out.extend(place(&g.path, *size, p, *y));
                    p += g.adv * size;
                }
                out
            }
            Shape::Line { a, b, w } => {
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let l = (dx * dx + dy * dy).sqrt().max(1e-6);
                let (nx, ny) = (-dy / l * w / 2.0, dx / l * w / 2.0);
                poly(&[[a[0] + nx, a[1] + ny], [b[0] + nx, b[1] + ny], [b[0] - nx, b[1] - ny], [a[0] - nx, a[1] - ny]])
            }
            Shape::Poly(v) => poly(v),
            Shape::Art { part, size, x, y } => place(&part.path, *size, *x, *y),
            Shape::Curve(p, w) => {
                // Offset the inner control points both ways to get a crescent with fine tips.
                let k = w * 0.62;
                let (dx, dy) = (p[3][0] - p[0][0], p[3][1] - p[0][1]);
                let l = (dx * dx + dy * dy).sqrt().max(1e-6);
                let (nx, ny) = (-dy / l * k, dx / l * k);
                vec![
                    Cmd::M(p[0][0], p[0][1]),
                    Cmd::C(p[1][0] + nx, p[1][1] + ny, p[2][0] + nx, p[2][1] + ny, p[3][0], p[3][1]),
                    Cmd::C(p[2][0] - nx, p[2][1] - ny, p[1][0] - nx, p[1][1] - ny, p[0][0], p[0][1]),
                    Cmd::Z,
                ]
            }
        }
    }
}
fn poly(v: &[[f32; 2]]) -> Vec<Cmd> {
    let mut o: Vec<Cmd> = v.iter().enumerate().map(|(i, p)| if i == 0 { Cmd::M(p[0], p[1]) } else { Cmd::L(p[0], p[1]) }).collect();
    o.push(Cmd::Z);
    o
}
fn place(p: &[Cmd], s: f32, x: f32, y: f32) -> Vec<Cmd> {
    let f = |a: f32, b: f32| (a * s + x, b * s + y);
    p.iter()
        .map(|c| match *c {
            Cmd::M(a, b) => {
                let p = f(a, b);
                Cmd::M(p.0, p.1)
            }
            Cmd::L(a, b) => {
                let p = f(a, b);
                Cmd::L(p.0, p.1)
            }
            Cmd::Q(a, b, c, d) => {
                let (p, q) = (f(a, b), f(c, d));
                Cmd::Q(p.0, p.1, q.0, q.1)
            }
            Cmd::C(a, b, c, d, e, g) => {
                let (p, q, r) = (f(a, b), f(c, d), f(e, g));
                Cmd::C(p.0, p.1, q.0, q.1, r.0, r.1)
            }
            Cmd::Z => Cmd::Z,
        })
        .collect()
}

/// Colours for a picture of a page. `mark` tints chosen elements.
pub struct Paint<'a> {
    pub ink: [u8; 3],
    pub paper: Option<[u8; 3]>,
    pub mark: &'a dyn Fn(&Elem) -> Option<[u8; 3]>,
}

/// Draw the part of a page that falls in a pixel window. `s` is pixels per millimetre.
pub fn raster(items: &[Item], s: f32, ox: f32, oy: f32, w: u32, h: u32, p: &Paint) -> tiny_skia::Pixmap {
    use tiny_skia::{Color, FillRule, Paint as P, Rect, Transform};
    let mut pm = tiny_skia::Pixmap::new(w.max(1), h.max(1)).expect("non-empty picture");
    if let Some(c) = p.paper {
        pm.fill(Color::from_rgba8(c[0], c[1], c[2], 255));
    }
    let view = [ox / s, oy / s, (ox + w as f32) / s, (oy + h as f32) / s];
    let m = 1.0 / s;
    for it in items {
        if it.bb[2] + m < view[0] || it.bb[0] - m > view[2] || it.bb[3] + m < view[1] || it.bb[1] - m > view[3] {
            continue;
        }
        let c = match it.elem.as_ref().and_then(|e| (p.mark)(e)) {
            Some(c) if it.ink != Ink::Paper => c,
            _ => match it.ink {
                Ink::Ink => p.ink,
                Ink::Paper => p.paper.unwrap_or([255; 3]),
                Ink::Rgb(c) => c,
            },
        };
        let mut paint = P::default();
        paint.set_color_rgba8(c[0], c[1], c[2], 255);
        paint.anti_alias = true;
        match &it.shape {
            Shape::Glyph { c, size, x, y } => {
                if let Some(path) = &glyph(Font::Music, *c).skia {
                    let k = size * s;
                    pm.fill_path(path, &paint, FillRule::Winding, Transform::from_row(k, 0.0, 0.0, k, x * s - ox, y * s - oy), None);
                }
            }
            Shape::Text { font, s: text, size, x, y } => {
                let k = size * s;
                let mut px = *x;
                for c in text.chars() {
                    let g = glyph(*font, c);
                    if let Some(path) = &g.skia {
                        pm.fill_path(path, &paint, FillRule::Winding, Transform::from_row(k, 0.0, 0.0, k, px * s - ox, y * s - oy), None);
                    }
                    px += g.adv * size;
                }
            }
            Shape::Art { part, size, x, y } => {
                if let Some(path) = &part.skia {
                    let k = size * s;
                    pm.fill_path(path, &paint, if part.even { FillRule::EvenOdd } else { FillRule::Winding }, Transform::from_row(k, 0.0, 0.0, k, x * s - ox, y * s - oy), None);
                }
            }
            // Straight lines snap to whole pixels, or staves turn into grey fog at low zoom.
            Shape::Line { a, b, w: lw } if a[1] == b[1] || a[0] == b[0] => {
                let t = (lw * s).round().max(1.0);
                let (x0, x1) = (a[0].min(b[0]) * s - ox, a[0].max(b[0]) * s - ox);
                let (y0, y1) = (a[1].min(b[1]) * s - oy, a[1].max(b[1]) * s - oy);
                let r = if a[1] == b[1] {
                    let y = (y0 - t / 2.0).round();
                    Rect::from_ltrb(x0, y, x1.max(x0 + 0.5), y + t)
                } else {
                    let x = (x0 - t / 2.0).round();
                    Rect::from_ltrb(x, y0, x + t, y1.max(y0 + 0.5))
                };
                if let Some(r) = r {
                    if lw * s < 0.6 {
                        paint.set_color_rgba8(c[0], c[1], c[2], (255.0 * (lw * s / 0.6).max(0.45)) as u8);
                    }
                    if r.width() < 3.0 && r.width().fract() != 0.0 {
                        // tiny-skia trips over rectangles made of nothing but two partly covered pixels.
                        pm.fill_path(&tiny_skia::PathBuilder::from_rect(r), &paint, FillRule::Winding, Transform::identity(), None);
                    } else {
                        pm.fill_rect(r, &paint, Transform::identity(), None);
                    }
                }
            }
            sh => {
                if let Some(path) = to_skia(&sh.outline()) {
                    pm.fill_path(&path, &paint, FillRule::Winding, Transform::from_row(s, 0.0, 0.0, s, -ox, -oy), None);
                }
            }
        }
    }
    pm
}
