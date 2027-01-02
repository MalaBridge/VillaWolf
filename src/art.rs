//! The user's own symbols. An SVG file is turned into plain outlines once, when it is brought in,
//! and those outlines stay inside the score, so it looks the same on every computer.

use crate::draw::{to_skia, Cmd};
use resvg::usvg;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use usvg::tiny_skia_path::PathSegment;

/// A hundred units of a saved symbol are one staff space.
const UNIT: f32 = 100.0;
/// How tall a symbol stands when its file doesn't say, and how wide it may get, in staff spaces.
const TALL: f32 = 3.0;
const WIDE: f32 = 12.0;
/// More than this is a picture rather than a symbol, and would slow the score down.
const MOST: usize = 400_000;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tint {
    /// The colour of the music.
    Ink,
    Paper,
    Rgb([u8; 3]),
}
#[derive(Debug)]
pub struct Part {
    /// In staff spaces, from the top left corner of the symbol.
    pub path: Vec<Cmd>,
    pub skia: Option<::tiny_skia::Path>,
    pub bb: [f32; 4],
    pub even: bool,
    pub tint: Tint,
}
#[derive(Debug)]
pub struct Art {
    pub w: f32,
    pub h: f32,
    pub parts: Vec<Arc<Part>>,
    /// The point that belongs under the note, where it isn't simply the middle. Symbols that have
    /// one stand in a row with it.
    pub axis: Option<[f32; 2]>,
    /// What a fingering chart was made from; see `fingers.rs`.
    pub fingering: String,
}

/// The outlines of a saved symbol. Each one is worked out once.
pub fn art(svg: &Arc<str>) -> Option<Arc<Art>> {
    static ALL: OnceLock<Mutex<HashMap<Arc<str>, Option<Arc<Art>>>>> = OnceLock::new();
    let mut all = ALL.get_or_init(Default::default).lock().unwrap();
    all.entry(svg.clone()).or_insert_with(|| read(svg).ok().map(|r| Arc::new(r.0))).clone()
}

/// Make a symbol of an SVG file: its clean form, and what had to be left out.
pub fn import(svg: &str) -> Result<(Arc<str>, Vec<&'static str>), String> {
    let (a, lost) = read(svg)?;
    let out = write(&a);
    if out.len() > MOST {
        return Err("This picture is too detailed for a symbol. Simplify its paths in the program it comes from, then try again.".into());
    }
    Ok((out.into(), lost))
}

fn write(a: &Art) -> String {
    let r = |v: f32| (v * UNIT * 10.0).round() / 10.0;
    let (w, h) = (r(a.w), r(a.h));
    let mut o = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\" data-staff-space=\"{UNIT}\"");
    if let Some(p) = a.axis {
        o += &format!(" data-axis=\"{} {}\"", r(p[0]), r(p[1]));
    }
    if !a.fingering.is_empty() {
        o += &format!(" data-fingering=\"{}\"", a.fingering);
    }
    o += ">";
    for p in &a.parts {
        let fill = match p.tint {
            Tint::Ink => "#000".to_string(),
            Tint::Paper => "#fff".into(),
            Tint::Rgb(c) => format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]),
        };
        o += &format!("<path fill=\"{fill}\"{} d=\"", if p.even { " fill-rule=\"evenodd\"" } else { "" });
        for c in &p.path {
            o += &match *c {
                Cmd::M(x, y) => format!("M{} {}", r(x), r(y)),
                Cmd::L(x, y) => format!("L{} {}", r(x), r(y)),
                Cmd::Q(a, b, x, y) => format!("Q{} {} {} {}", r(a), r(b), r(x), r(y)),
                Cmd::C(a, b, c, d, x, y) => format!("C{} {} {} {} {} {}", r(a), r(b), r(c), r(d), r(x), r(y)),
                Cmd::Z => "Z".into(),
            };
        }
        o += "\"/>";
    }
    o + "</svg>"
}

struct Found {
    path: usvg::tiny_skia_path::Path,
    even: bool,
    tint: Tint,
}
fn read(svg: &str) -> Result<(Art, Vec<&'static str>), String> {
    let mut opt = usvg::Options::default();
    if svg.contains("<text") {
        opt.fontdb_mut().load_system_fonts();
    }
    let tree = usvg::Tree::from_str(svg, &opt).map_err(|e| format!("This SVG file can't be read: {e}."))?;
    let (mut all, mut lost) = (vec![], vec![]);
    walk(tree.root(), 1.0, &mut all, &mut lost);
    lost.sort();
    lost.dedup();
    // A white sheet behind everything would cover the staff.
    while all.len() > 1 && all[0].tint == Tint::Paper {
        let b = all[0].path.bounds();
        if all[1..].iter().all(|f| { let q = f.path.bounds(); q.left() >= b.left() - 0.5 && q.top() >= b.top() - 0.5 && q.right() <= b.right() + 0.5 && q.bottom() <= b.bottom() + 0.5 }) {
            all.remove(0);
        } else {
            break;
        }
    }
    let b = all.iter().map(|f| f.path.bounds()).fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |a, r| [a[0].min(r.left()), a[1].min(r.top()), a[2].max(r.right()), a[3].max(r.bottom())]);
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    if all.is_empty() || !(w.max(h) > 0.0) {
        return Err(if lost.is_empty() { "There is nothing drawn in this SVG file.".into() } else { "This SVG file only holds a photo or effects, and a symbol needs lines or shapes.".to_string() });
    }
    let said = |name: &str| svg.split_once(&format!(" {name}=\"")).and_then(|x| x.1.split('"').next());
    let given = said("data-staff-space").and_then(|v| v.parse::<f32>().ok()).filter(|v| *v > 0.0);
    let k = given.map_or_else(|| (TALL / h.max(1e-3)).min(WIDE / w.max(1e-3)), |u| 1.0 / u);
    let f = |x: f32, y: f32| ((x - b[0]) * k, (y - b[1]) * k);
    let parts = all.iter().map(|q| {
        let path: Vec<Cmd> = q.path.segments().map(|s| match s {
            PathSegment::MoveTo(p) => { let p = f(p.x, p.y); Cmd::M(p.0, p.1) }
            PathSegment::LineTo(p) => { let p = f(p.x, p.y); Cmd::L(p.0, p.1) }
            PathSegment::QuadTo(a, p) => { let (a, p) = (f(a.x, a.y), f(p.x, p.y)); Cmd::Q(a.0, a.1, p.0, p.1) }
            PathSegment::CubicTo(a, b, p) => { let (a, b, p) = (f(a.x, a.y), f(b.x, b.y), f(p.x, p.y)); Cmd::C(a.0, a.1, b.0, b.1, p.0, p.1) }
            PathSegment::Close => Cmd::Z,
        }).collect();
        let r = q.path.bounds();
        let (a, z) = (f(r.left(), r.top()), f(r.right(), r.bottom()));
        Arc::new(Part { skia: to_skia(&path), path, bb: [a.0, a.1, z.0, z.1], even: q.even, tint: q.tint })
    }).collect();
    let axis = said("data-axis").and_then(|v| v.split_once(' ')).and_then(|(x, y)| Some(f(x.parse().ok()?, y.parse().ok()?))).map(|p| [p.0, p.1]);
    let fingering: String = said("data-fingering").unwrap_or("").chars().filter(|c| c.is_ascii_alphanumeric() || " :+-".contains(*c)).collect();
    Ok((Art { w: w * k, h: h * k, parts, axis, fingering }, lost))
}

fn walk(g: &usvg::Group, see: f32, out: &mut Vec<Found>, lost: &mut Vec<&'static str>) {
    let see = see * g.opacity().get();
    if g.clip_path().is_some() || g.mask().is_some() {
        lost.push("clipping and masks");
    }
    if !g.filters().is_empty() {
        lost.push("blur and other effects");
    }
    for n in g.children() {
        match n {
            usvg::Node::Group(g) => walk(g, see, out, lost),
            usvg::Node::Path(p) if p.is_visible() => {
                let fill = |out: &mut Vec<Found>, lost: &mut Vec<&'static str>| {
                    if let Some(f) = p.fill() {
                        if let (Some(tint), Some(path)) = (tint(f.paint(), see * f.opacity().get(), lost), p.data().clone().transform(p.abs_transform())) {
                            out.push(Found { path, even: f.rule() == usvg::FillRule::EvenOdd, tint });
                        }
                    }
                };
                let stroke = |out: &mut Vec<Found>, lost: &mut Vec<&'static str>| {
                    if let Some(s) = p.stroke() {
                        let pen = s.to_tiny_skia();
                        let data = match &pen.dash {
                            Some(d) => p.data().dash(d, 4.0),
                            None => Some(p.data().clone()),
                        };
                        let line = data.and_then(|d| d.stroke(&pen, 4.0)).and_then(|d| d.transform(p.abs_transform()));
                        if let (Some(tint), Some(path)) = (tint(s.paint(), see * s.opacity().get(), lost), line) {
                            out.push(Found { path, even: false, tint });
                        }
                    }
                };
                if p.paint_order() == usvg::PaintOrder::FillAndStroke {
                    fill(out, lost);
                    stroke(out, lost);
                } else {
                    stroke(out, lost);
                    fill(out, lost);
                }
            }
            usvg::Node::Path(_) => {}
            usvg::Node::Image(_) => lost.push("photos"),
            usvg::Node::Text(t) => walk(t.flattened(), see, out, lost),
        }
    }
}
/// The colour something has on white paper. None when it can't be seen at all.
fn tint(p: &usvg::Paint, see: f32, lost: &mut Vec<&'static str>) -> Option<Tint> {
    if see < 0.02 {
        return None;
    }
    let middle = |s: &[usvg::Stop]| {
        let n = s.len().max(1) as f32;
        [0, 1, 2].map(|i| s.iter().map(|s| [s.color().red, s.color().green, s.color().blue][i] as f32).sum::<f32>() / n)
    };
    let c = match p {
        usvg::Paint::Color(c) => [c.red as f32, c.green as f32, c.blue as f32],
        usvg::Paint::LinearGradient(g) => {
            lost.push("changing colours");
            middle(g.stops())
        }
        usvg::Paint::RadialGradient(g) => {
            lost.push("changing colours");
            middle(g.stops())
        }
        usvg::Paint::Pattern(_) => {
            lost.push("patterns");
            return None;
        }
    };
    let c = c.map(|v| (v * see + 255.0 * (1.0 - see)).round() as u8);
    Some(if c.iter().all(|v| *v < 48) {
        Tint::Ink
    } else if c.iter().all(|v| *v > 250) {
        Tint::Paper
    } else {
        Tint::Rgb(c)
    })
}

// ---------------------------------------------------------------- the user's collection

/// The symbols kept on this computer, for use in any score.
pub fn folder() -> std::path::PathBuf {
    crate::files::data_dir().join("symbols")
}
pub fn kept() -> Vec<(String, Arc<str>)> {
    let Ok(d) = std::fs::read_dir(folder()) else { return vec![] };
    let mut v: Vec<(String, Arc<str>)> = d.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("svg"))).filter_map(|p| Some((p.file_stem()?.to_str()?.to_string(), std::fs::read_to_string(&p).ok()?.into()))).collect();
    v.sort_by_key(|x| x.0.to_lowercase());
    v
}
/// Keep a symbol under a name of its own. Returns the name it got.
pub fn keep(name: &str, svg: &str) -> Result<String, String> {
    let safe: String = name.chars().map(|c| if "/\\:*?\"<>|".contains(c) || c.is_control() { ' ' } else { c }).collect();
    let safe = match safe.trim().trim_matches('.') {
        "" => "Symbol",
        n => n,
    };
    let _ = std::fs::create_dir_all(folder());
    let at = |n: &str| folder().join(format!("{n}.svg"));
    let mut n = safe.to_string();
    let mut i = 2;
    while at(&n).exists() && std::fs::read_to_string(at(&n)).ok().as_deref() != Some(svg) {
        n = format!("{safe} {i}");
        i += 1;
    }
    crate::files::write_safely(&at(&n), svg.as_bytes())?;
    Ok(n)
}
pub fn forget(name: &str) -> Result<(), String> {
    std::fs::remove_file(folder().join(format!("{name}.svg"))).map_err(|e| format!("Couldn't remove {name}: {e}."))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn svg_files_become_plain_outlines() {
        let src = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 100">
            <rect width="200" height="100" fill="white"/>
            <g transform="translate(50 20) scale(2)"><circle cx="10" cy="10" r="10" fill="none" stroke="#000" stroke-width="2"/></g>
            <path d="M60 60h20v20h-20z" fill="#c00000"/></svg>"##;
        let (clean, lost) = import(src).unwrap();
        assert!(lost.is_empty(), "{lost:?}");
        let a = art(&clean).unwrap();
        // The white sheet is gone, and the symbol stands three spaces tall.
        assert_eq!(a.parts.len(), 2);
        assert_eq!((a.parts[0].tint, a.parts[1].tint), (Tint::Ink, Tint::Rgb([192, 0, 0])));
        assert!((a.h - TALL).abs() < 0.05, "{}", a.h);
        // A second time round nothing changes any more.
        assert_eq!(import(&clean).unwrap().0, clean);
        assert!(import("<svg xmlns=\"http://www.w3.org/2000/svg\"/>").is_err());
        assert!(import("hello").is_err());
    }
}
