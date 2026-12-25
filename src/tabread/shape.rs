//! Tells signs by their shape. Every candidate is squeezed into a small square and compared with
//! the same picture of digits and letters from the fonts VillaWolf carries, and of the music signs
//! in Bravura. No separate recognition model is needed, so nothing is added to the download.

use crate::draw::{Font, FONT_FILES};
use std::sync::OnceLock;
use tiny_skia::{FillRule, Paint, Path, PathBuilder, Pixmap, Transform};
use ttf_parser::{Face, OutlineBuilder};

/// What a sign means for the music.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Other,
    /// 0 whole, 1 half, 2 black.
    Head(i8),
    /// 0 whole, 1 half, 2 quarter and on.
    Rest(i8),
    Flag(u8),
    Dot,
    Wave,
}
/// By the sign's text: music fonts follow the SMuFL numbering, and shapes are named with it too.
pub fn kind(t: &str) -> Kind {
    let Some(c) = t.trim().chars().next() else { return Kind::Other };
    match c {
        '\u{E0A2}' | '\u{E0A6}' | '\u{E0D8}' | '\u{1D15D}' => Kind::Head(0),
        '\u{E0A3}' | '\u{E0A7}' | '\u{E0D9}' | '\u{1D157}' => Kind::Head(1),
        '\u{E0A4}' | '\u{E0A8}'..='\u{E0AF}' | '\u{E0B0}'..='\u{E0B9}' | '\u{E0DB}' | '\u{E0E2}' | '\u{1D158}' => Kind::Head(2),
        '\u{E4E3}'..='\u{E4EB}' => Kind::Rest((c as u32 - 0xE4E3) as i8),
        '\u{E4F4}' | '\u{1D13B}' => Kind::Rest(0),
        '\u{E4F5}' | '\u{1D13C}' => Kind::Rest(1),
        '\u{1D13D}'..='\u{1D142}' => Kind::Rest((c as u32 - 0x1D13D + 2) as i8),
        '\u{E240}'..='\u{E24F}' => Kind::Flag(((c as u32 - 0xE240) / 2 + 1) as u8),
        '\u{1D16E}'..='\u{1D172}' => Kind::Flag((c as u32 - 0x1D16E + 1) as u8),
        '\u{E1E7}' | '\u{E044}' | '\u{E4A2}' | '\u{E4A3}' | '.' | '·' | '•' | '\u{1D16D}' if t.trim().chars().count() == 1 => Kind::Dot,
        '\u{EAA0}'..='\u{EAB0}' | '\u{EAC0}'..='\u{EAF0}' | '\u{E56E}' => Kind::Wave,
        _ => Kind::Other,
    }
}

pub const SIDE: usize = 16;
/// A small picture of a sign's ink, 0 none and 255 full, with the sign's width over its height.
#[derive(Clone, Debug)]
pub struct Look {
    pub px: [u8; SIDE * SIDE],
    pub aspect: f32,
}
impl Look {
    /// From ink values of a rectangle, row by row.
    pub fn from_ink(w: usize, h: usize, at: impl Fn(usize, usize) -> f32) -> Look {
        let mut px = [0u8; SIDE * SIDE];
        let (kx, ky) = (w as f32 / SIDE as f32, h as f32 / SIDE as f32);
        for (j, row) in px.chunks_mut(SIDE).enumerate() {
            for (i, p) in row.iter_mut().enumerate() {
                let (x0, x1, y0, y1) = (i as f32 * kx, (i + 1) as f32 * kx, j as f32 * ky, (j + 1) as f32 * ky);
                let (mut sum, mut area) = (0.0, 0.0);
                for y in y0 as usize..(y1.ceil() as usize).min(h) {
                    let fy = (y1.min(y as f32 + 1.0) - y0.max(y as f32)).max(0.0);
                    for x in x0 as usize..(x1.ceil() as usize).min(w) {
                        let f = fy * (x1.min(x as f32 + 1.0) - x0.max(x as f32)).max(0.0);
                        sum += f * at(x, y);
                        area += f;
                    }
                }
                *p = (sum / f32::max(area, 1e-6) * 255.0) as u8;
            }
        }
        Look { px, aspect: w as f32 / h.max(1) as f32 }
    }
    pub fn from_path(p: &Path) -> Option<Look> {
        let b = p.bounds();
        if b.width() <= 0.0 || b.height() <= 0.0 {
            return None;
        }
        const N: u32 = 48;
        let mut m = Pixmap::new(N, N)?;
        let mut ink = Paint::default();
        ink.anti_alias = false;
        ink.set_color_rgba8(0, 0, 0, 255);
        m.fill_path(p, &ink, FillRule::Winding, Transform::from_translate(-b.left(), -b.top()).post_scale(N as f32 / b.width(), N as f32 / b.height()), None);
        let px = m.pixels();
        let mut l = Look::from_ink(N as usize, N as usize, |x, y| px[y * N as usize + x].alpha() as f32 / 255.0);
        l.aspect = b.width() / b.height();
        Some(l)
    }
    fn unit(&self) -> Unit {
        // A light blur forgives a pixel of shift.
        let v = |x: i32, y: i32| if x < 0 || y < 0 || x >= SIDE as i32 || y >= SIDE as i32 { 0.0 } else { self.px[y as usize * SIDE + x as usize] as f32 };
        let mut u = [0.0f32; SIDE * SIDE];
        for y in 0..SIDE as i32 {
            for x in 0..SIDE as i32 {
                u[y as usize * SIDE + x as usize] = 4.0 * v(x, y) + 2.0 * (v(x - 1, y) + v(x + 1, y) + v(x, y - 1) + v(x, y + 1)) + v(x - 1, y - 1) + v(x + 1, y - 1) + v(x - 1, y + 1) + v(x + 1, y + 1);
            }
        }
        let mean = u.iter().sum::<f32>() / u.len() as f32;
        u.iter_mut().for_each(|x| *x -= mean);
        let n = u.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-3);
        u.iter_mut().for_each(|x| *x /= n);
        u
    }
}
type Unit = [f32; SIDE * SIDE];

struct Model {
    c: char,
    unit: Unit,
    aspect: f32,
    /// Usual height in staff spaces; 0 for letters, whose size says nothing.
    tall: f32,
}
struct Draw(PathBuilder);
impl OutlineBuilder for Draw {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, -y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, -y);
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.0.quad_to(a, -b, x, -y);
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.0.cubic_to(a, -b, c, -d, x, -y);
    }
    fn close(&mut self) {
        self.0.close();
    }
}
fn model(face: &Face, c: char, music: bool) -> Option<Model> {
    let mut d = Draw(PathBuilder::new());
    face.outline_glyph(face.glyph_index(c)?, &mut d)?;
    let p = d.0.finish()?;
    let l = Look::from_path(&p)?;
    Some(Model { c, unit: l.unit(), aspect: l.aspect, tall: if music { p.bounds().height() / face.units_per_em() as f32 * 4.0 } else { 0.0 } })
}
/// Letters of the fonts every PDF reader knows, such as Helvetica, drawn by the PDF reader itself.
fn standard(chars: &str) -> Vec<Model> {
    use pdf_writer::{Content, Name, Pdf, Rect, Ref, Str};
    let names: [&[u8]; 6] = [b"Helvetica", b"Helvetica-Bold", b"Helvetica-Oblique", b"Times-Roman", b"Times-Bold", b"Times-Italic"];
    let mut pdf = Pdf::new();
    let r = Ref::new;
    pdf.catalog(r(1)).pages(r(2));
    pdf.pages(r(2)).kids([r(3)]).count(1);
    let mut p = pdf.page(r(3));
    p.media_box(Rect::new(0.0, 0.0, 40.0 * chars.len() as f32, 400.0)).parent(r(2)).contents(r(4));
    let mut res = p.resources();
    let mut f = res.fonts();
    let keys = [b"A", b"B", b"C", b"D", b"E", b"F"];
    keys.iter().enumerate().for_each(|(i, k)| { f.pair(Name(*k), r(5 + i as i32)); });
    drop(f);
    drop(res);
    drop(p);
    names.iter().enumerate().for_each(|(i, n)| { pdf.type1_font(r(5 + i as i32)).base_font(Name(n)); });
    let mut c = Content::new();
    for (i, k) in keys.iter().enumerate() {
        for (j, ch) in chars.bytes().enumerate() {
            c.begin_text().set_font(Name(*k), 30.0).next_line(40.0 * j as f32 + 5.0, 60.0 * i as f32 + 15.0).show(Str(&[ch])).end_text();
        }
    }
    let raw = c.finish();
    let raw: &[u8] = raw.as_ref();
    pdf.stream(r(4), raw);
    super::sheet::pdf(pdf.finish(), 0.1).map_or(vec![], |s| s.into_iter().flat_map(|s| s.signs).collect()).into_iter().filter_map(|s| {
        // The place on the page says which letter it is.
        let c = chars.as_bytes().get((s.bb[0] / 40.0) as usize)?;
        let l = s.look?;
        Some(Model { c: *c as char, unit: l.unit(), aspect: l.aspect, tall: 0.0 })
    }).collect()
}
const MUSIC: &str = "\u{E0A2}\u{E0A3}\u{E0A4}\u{E0A9}\u{E4E5}\u{E4E6}\u{E4E7}\u{E4E8}\u{E240}\u{E241}\u{E242}\u{E243}\u{E244}\u{E245}\u{E050}\u{E062}\u{E260}\u{E261}\u{E262}\u{E08A}\u{E4C0}\u{E047}\u{E048}\u{E080}\u{E081}\u{E082}\u{E083}\u{E084}\u{E085}\u{E086}\u{E087}\u{E088}\u{E089}";
fn models() -> &'static (Vec<Model>, Vec<Model>, Vec<Model>) {
    static M: OnceLock<(Vec<Model>, Vec<Model>, Vec<Model>)> = OnceLock::new();
    M.get_or_init(|| {
        let faces: Vec<(Font, Face)> = FONT_FILES.iter().filter_map(|(f, d)| Some((*f, Face::parse(d, 0).ok()?))).collect();
        let of = |s: &str| {
            let mut v = standard(s);
            for (f, face) in faces.iter().filter(|f| !matches!(f.0, Font::Music | Font::Old | Font::OldI | Font::OldB | Font::Poster)) {
                let _ = f;
                v.extend(s.chars().filter_map(|c| model(face, c, false)));
            }
            v
        };
        let music = faces.iter().filter(|f| f.0 == Font::Music).flat_map(|f| MUSIC.chars().filter_map(|c| model(&f.1, c, true)).collect::<Vec<_>>()).collect();
        (of("0123456789xX()"), of("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789()#&/=.,-"), music)
    })
}
fn best(set: &[Model], l: &Look, tall: Option<f32>) -> Option<(char, f32)> {
    let u = l.unit();
    let mut top: Vec<(char, f32)> = vec![];
    for m in set {
        let bent = (l.aspect / m.aspect).ln().abs();
        if bent > 0.75 {
            continue;
        }
        let off = match tall {
            Some(t) if m.tall > 0.0 && t > 0.0 => (t / m.tall).ln().abs(),
            _ => 0.0,
        };
        if off > 0.7 {
            continue;
        }
        let s = m.unit.iter().zip(&u).map(|(a, b)| a * b).sum::<f32>() - 0.22 * bent - 0.12 * off;
        match top.iter_mut().find(|t| t.0.eq_ignore_ascii_case(&m.c) && t.0.to_ascii_lowercase() == m.c.to_ascii_lowercase()) {
            Some(t) if t.1 < s => *t = (m.c, s),
            Some(_) => {}
            None => top.push((m.c, s)),
        }
    }
    top.sort_by(|a, b| b.1.total_cmp(&a.1));
    let (c, s) = *top.first()?;
    // Certain when it fits well and nothing else fits nearly as well.
    let next = top.get(1).map_or(0.0, |t| t.1);
    let clear = ((s - next) / 0.10).clamp(0.0, 1.0);
    Some((c, (s.clamp(0.0, 1.0) * (0.72 + 0.28 * clear)).min(0.99)))
}
/// The digit, "x" or bracket a shape looks like, and how sure that is.
pub fn digit(l: &Look) -> Option<(char, f32)> {
    best(&models().0, l, None)
}
pub fn letter(l: &Look) -> Option<(char, f32)> {
    best(&models().1, l, None)
}
/// The music sign a shape looks like. `tall` is its height in staff spaces.
pub fn music(l: &Look, tall: f32) -> Option<(char, f32)> {
    best(&models().2, l, Some(tall))
}

/// Name a sign from its shape: `gap` is the staff space around it and `line` how far its top and
/// its foot are from the nearest staff lines. Text that agrees with its shape is left alone.
pub fn name(text: &str, l: &Look, wide: f32, tall: f32, line: (f32, f32)) -> Option<(char, f32)> {
    let t = text.trim();
    let c = t.chars().next();
    let odd = c.is_none_or(|c| ('\u{E000}'..='\u{F8FF}').contains(&c) || c == '\u{FFFD}' || (c as u32) < 32);
    if t.chars().count() > 1 && !odd || kind(t) != Kind::Other && kind(t) != Kind::Dot {
        return None;
    }
    if c.is_some_and(|c| ('\u{E000}'..='\u{ECBF}').contains(&c) && MUSIC.contains(c)) {
        return None;
    }
    let full = l.px.iter().map(|p| *p as f32).sum::<f32>() / (255.0 * l.px.len() as f32);
    let punct = c.is_some_and(|c| "-–—_|.,'\"/\\=~:;".contains(c));
    if !punct || c == Some('.') {
        if (0.8..1.25).contains(&(wide / tall)) && tall < 0.62 && tall > 0.18 && (0.70..0.9).contains(&full) {
            return Some(('\u{E1E7}', 0.9));
        }
    }
    if !punct && full > 0.93 && (1.4..3.6).contains(&(wide / tall)) && (0.3..0.85).contains(&tall) && wide > 0.8 {
        return if line.0 < 0.16 && line.0 < line.1 { Some(('\u{E4E3}', 0.9)) } else if line.1 < 0.16 { Some(('\u{E4E4}', 0.9)) } else { None };
    }
    if punct {
        return None;
    }
    if !odd {
        if let Some(c) = c.filter(|c| c.is_ascii()) {
            // The letter may really be that letter.
            let same = |r: Option<(char, f32)>| r.is_some_and(|r| r.0.eq_ignore_ascii_case(&c) && r.1 > 0.5);
            if same(digit(l)) || same(letter(l)) {
                return None;
            }
        } else if t == "\u{2039}" {
            // The "m" of old chord fonts.
            return letter(l).filter(|m| m.1 > 0.9);
        }
        return music(l, tall).filter(|m| m.1 > 0.82);
    }
    let m = music(l, tall).filter(|m| m.1 > 0.70);
    let d = digit(l).filter(|d| d.1 > 0.70);
    match (m, d) {
        (Some(m), Some(d)) => Some(if d.1 > m.1 { d } else { m }),
        (m, d) => m.or(d),
    }
}
