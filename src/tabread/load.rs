//! Opens PDFs and pictures, one or many, and reads them page after page into one piece.

use super::found::{Found, Leaf};
use super::sheet::{self, Picture, Sheet};
use super::{finish, ink, read};
use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

pub const PICTURES: [&str; 5] = ["png", "jpg", "jpeg", "tif", "tiff"];

/// How far the reading is, seen from the window.
#[derive(Default)]
pub struct Progress {
    pub done: AtomicUsize,
    pub all: AtomicUsize,
    pub stop: AtomicBool,
}

fn ext(p: &Path) -> String {
    p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase()
}
/// Whether a file holds pages rather than music data.
pub fn is_page(p: &Path) -> bool {
    let e = ext(p);
    e == "pdf" || PICTURES.contains(&e.as_str())
}

/// Order as a person counts: "page2" before "page10".
pub fn natural(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let number = |i: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut s = String::new();
                    while let Some(c) = i.next_if(|c| c.is_ascii_digit()) {
                        s.push(c);
                    }
                    s.trim_start_matches('0').to_string()
                };
                let (n, m) = (number(&mut x), number(&mut y));
                let o = n.len().cmp(&m.len()).then(n.cmp(&m));
                if o != Ordering::Equal {
                    return o;
                }
            }
            (Some(c), Some(d)) => {
                if c != d {
                    return c.cmp(&d);
                }
                x.next();
                y.next();
            }
        }
    }
}

fn grey(i: image::DynamicImage) -> Picture {
    let i = i.to_rgba8();
    // Clear paper is white.
    let px = i.pixels().map(|p| { let [r, g, b, a] = p.0.map(|v| v as u32); let v = (r * 77 + g * 151 + b * 28) >> 8; ((v * a + 255 * (255 - a)) / 255) as u8 }).collect();
    Picture { w: i.width() as usize, h: i.height() as usize, px }
}
/// The pages of a picture file; a TIFF can hold several.
fn pictures(p: &Path) -> Result<Vec<Picture>, String> {
    use image::{DynamicImage, ImageDecoder, ImageReader};
    let bad = |e: &dyn std::fmt::Display| format!("{} can't be read as a picture: {e}.", p.file_name().and_then(|n| n.to_str()).unwrap_or("The file"));
    if matches!(ext(p).as_str(), "tif" | "tiff") {
        if let Some(v) = tiff_pages(p).filter(|v| v.len() > 1) {
            return Ok(v);
        }
    }
    let r = ImageReader::open(p).and_then(|r| r.with_guessed_format()).map_err(|e| bad(&e))?;
    let mut d = r.into_decoder().map_err(|e| bad(&e))?;
    // Phones keep a photo as it was held and note how to turn it.
    let turn = d.orientation().ok();
    let mut i = DynamicImage::from_decoder(d).map_err(|e| bad(&e))?;
    if let Some(t) = turn {
        i.apply_orientation(t);
    }
    Ok(vec![grey(i)])
}
fn tiff_pages(p: &Path) -> Option<Vec<Picture>> {
    use tiff::decoder::{Decoder, DecodingResult};
    use tiff::ColorType;
    let mut d = Decoder::new(std::io::BufReader::new(std::fs::File::open(p).ok()?)).ok()?;
    let mut out = vec![];
    loop {
        let (w, h) = d.dimensions().ok()?;
        let (w, h) = (w as usize, h as usize);
        let kind = d.colortype().ok()?;
        let DecodingResult::U8(v) = d.read_image().ok()? else { return None };
        let px: Vec<u8> = match kind {
            ColorType::Gray(8) => v,
            // One bit a dot, eight to a byte, every row from a new byte: how fax and scanner pages come.
            ColorType::Gray(1) => (0..w * h).map(|i| { let (x, y) = (i % w, i / w); if v.get(y * w.div_ceil(8) + x / 8).is_some_and(|b| b >> (7 - x % 8) & 1 == 1) { 255 } else { 0 } }).collect(),
            ColorType::RGB(8) => v.chunks_exact(3).map(|c| ((c[0] as u32 * 77 + c[1] as u32 * 151 + c[2] as u32 * 28) >> 8) as u8).collect(),
            _ => return None,
        };
        if px.len() != w * h {
            return None;
        }
        out.push(Picture { w, h, px });
        if !d.more_images() || out.len() >= sheet::MOST_PAGES {
            return Some(out);
        }
        d.next_image().ok()?;
    }
}

/// Read all files, in natural order, into one piece.
pub fn open(mut files: Vec<PathBuf>, p: &Progress) -> Result<Found, String> {
    let name = |p: &PathBuf| p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
    files.sort_by(|a, b| natural(&name(a), &name(b)));
    let mut f = Found::default();
    p.all.store(files.len(), Relaxed);
    let mut before = 0;
    for file in &files {
        if p.stop.load(Relaxed) {
            break;
        }
        if ext(file) == "pdf" {
            let data = std::fs::read(file).map_err(|e| format!("Couldn't open {}: {e}.", file.display()))?;
            sheet::pages(data.clone(), 2.0, None, &mut |s, i, all| {
                p.all.fetch_max(before + all, Relaxed);
                let was = (f.measures.len(), f.count());
                add(&s, &mut f);
                // Nothing in the text of the page: it may be a scan inside a PDF, or drawn as outlines.
                if f.count() == was.1 && s.picture.px.iter().any(|x| *x < 128) {
                    let mut again = None;
                    let _ = sheet::pages(data.clone(), 200.0 / 72.0, Some(i), &mut |s, _, _| {
                        again = Some(s.picture);
                        false
                    });
                    if let Some(pic) = again {
                        let mut g = Found { pages: vec![Leaf::default(); f.pages.len() - 1], title: f.title.clone(), ..Default::default() };
                        add(&ink::page(&pic), &mut g);
                        if g.count() > 0 {
                            f.measures.truncate(was.0);
                            f.pages.pop();
                            merge(&mut f, g);
                        }
                    }
                }
                p.done.fetch_add(1, Relaxed);
                !p.stop.load(Relaxed)
            })?;
        } else {
            for pic in pictures(file)? {
                add(&ink::page(&pic), &mut f);
                f.scanned = true;
            }
            p.done.fetch_add(1, Relaxed);
        }
        before = p.done.load(Relaxed);
        p.all.fetch_max(before + 1, Relaxed);
    }
    if p.stop.load(Relaxed) {
        return Err(String::new());
    }
    if f.count() == 0 {
        return Err("No tablature was found on these pages. VillaWolf looks for staves of four to eight lines with fret numbers on them. Handwritten tablature can't be read, and a small or blurred picture may need a better scan, at 200 dots per inch or more.".into());
    }
    f.split();
    f.others.iter_mut().for_each(finish);
    finish(&mut f);
    Ok(f)
}
fn add(s: &Sheet, f: &mut Found) {
    let ix = f.pages.len();
    read::page(s, ix, f);
    f.pages.push(Leaf { w: s.w, h: s.h, picture: small(&s.picture) });
}
/// Take over what was read from the picture of a page.
fn merge(f: &mut Found, g: Found) {
    f.measures.extend(g.measures);
    f.pages.extend(g.pages.into_iter().next_back());
    f.scanned = true;
    if f.title.is_empty() {
        f.title = g.title;
    }
    if f.composer.is_empty() {
        f.composer = g.composer;
    }
    if !f.tuning_read && g.tuning_read {
        (f.tuning, f.tuning_read) = (g.tuning, true);
    }
    f.capo = f.capo.max(g.capo);
    f.key = f.key.or(g.key);
    f.tempo = f.tempo.or(g.tempo);
    if f.instr.is_empty() {
        f.instr = g.instr;
    }
}
/// The page as it is shown for checking; old graphics cards refuse anything larger.
fn small(p: &Picture) -> Picture {
    let by = (p.w as f32 / 1400.0).max(p.h as f32 / 2000.0);
    if by <= 1.0 {
        return Picture { w: p.w, h: p.h, px: p.px.clone() };
    }
    ink::resize(p, 1.0 / by)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tabread::found::{Beat, Fret, Len, Measure};

    /// Eight bars made up here, on two different rhythms.
    fn tune() -> Found {
        let note = |string, fret| Fret { string, fret, sure: 1.0, ..Default::default() };
        let beat = |base, notes: &[(u8, u8)]| Beat { len: Some(Len::new(base, 0)), notes: notes.iter().map(|n| note(n.0, n.1)).collect(), ..Default::default() };
        let bar = |i: u8| Measure {
            time: (i == 0).then_some((4, 4)),
            beats: if i % 2 == 0 {
                vec![beat(2, &[(1, 3 + i), (3, 5)]), beat(3, &[(2, 0)]), beat(3, &[(2, 2)]), beat(2, &[(4, 10 + i)]), beat(2, &[(0, 9 - i)])]
            } else {
                vec![beat(3, &[(3, i)]), beat(3, &[(3, 4)]), beat(3, &[(2, 7)]), beat(3, &[(1, 8)]), beat(1, &[(0, 6), (2, 7)])]
            },
            ..Default::default()
        };
        Found { title: "Study in A".into(), tuning: vec![64, 59, 55, 50, 45, 40], instr: "guitar".into(), measures: (0..8).map(bar).collect(), ..Default::default() }
    }
    type Bars = Vec<Vec<(Option<Len>, Vec<(u8, u8)>)>>;
    fn bars(f: &Found) -> Bars {
        f.measures.iter().map(|m| m.beats.iter().map(|b| { let mut n: Vec<_> = b.notes.iter().map(|n| (n.string, n.fret)).collect(); n.sort_unstable(); (b.len, n) }).collect()).collect()
    }
    fn page() -> (crate::model::Score, std::sync::Arc<crate::engrave::Layout>) {
        let s = crate::tabscore::build(&tune());
        let l = crate::engrave::layout(&s, &crate::engrave::View::full(&s));
        (s, l.into())
    }
    fn folder(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("villawolf-{n}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    #[test]
    fn our_own_pdf_reads_back() {
        let (_, l) = page();
        let d = folder("tab-pdf");
        std::fs::write(d.join("a.pdf"), crate::files::pdf(&l, "", "")).unwrap();
        let f = open(vec![d.join("a.pdf")], &Progress::default()).unwrap();
        std::fs::remove_dir_all(d).unwrap();
        assert_eq!(bars(&f), bars(&tune()));
    }
    #[test]
    fn pictures_are_joined_in_order() {
        let (_, l) = page();
        let d = folder("tab-pictures");
        let png = crate::files::png(&l.pages[0], 200.0).unwrap();
        // The same page twice, given in the wrong order, and one as a TIFF.
        std::fs::write(d.join("page2.png"), &png).unwrap();
        let i = image::load_from_memory(&png).unwrap();
        let mut paper = image::RgbImage::from_pixel(i.width(), i.height(), image::Rgb([255; 3]));
        i.to_rgba8().enumerate_pixels().for_each(|(x, y, p)| paper.put_pixel(x, y, image::Rgb([0, 1, 2].map(|c| (255 - (255 - p.0[c] as u32) * p.0[3] as u32 / 255) as u8))));
        image::imageops::crop_imm(&paper, 0, 0, i.width(), i.height()).to_image().save(d.join("page10.tif")).unwrap();
        let p = Progress::default();
        let f = open(vec![d.join("page10.tif"), d.join("page2.png")], &p).unwrap();
        std::fs::remove_dir_all(d).unwrap();
        assert!(f.scanned && f.pages.len() == 2 && f.measures.len() == 16);
        assert_eq!(p.done.load(Relaxed), 2);
        let (got, want) = (bars(&f), bars(&tune()));
        let right = (0..16).map(|i| want[i % 8].iter().flat_map(|b| &b.1).count().min(got[i].iter().flat_map(|b| &b.1).filter(|n| want[i % 8].iter().any(|b| b.1.contains(n))).count())).sum::<usize>();
        assert!(right >= 86, "{right} of 92 numbers");
    }
    #[test]
    fn a_page_without_tablature_says_so() {
        let d = folder("tab-none");
        image::GrayImage::from_pixel(300, 400, image::Luma([255])).save(d.join("a.png")).unwrap();
        std::fs::write(d.join("b.jpg"), b"not a picture").unwrap();
        assert!(open(vec![d.join("a.png")], &Progress::default()).err().unwrap().contains("No tablature"));
        assert!(open(vec![d.join("b.jpg")], &Progress::default()).err().unwrap().contains("b.jpg"));
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn pages_are_counted_as_people_do() {
        let mut v = vec!["page10.png", "Page2.png", "page1.png", "page002b.png", "intro.png", "page 3.png"];
        v.sort_by(|a, b| natural(a, b));
        assert_eq!(v, ["intro.png", "page 3.png", "page1.png", "Page2.png", "page002b.png", "page10.png"]);
    }
}
