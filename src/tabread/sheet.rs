//! What stands on one page, whatever it came from: letters and signs with their place, straight
//! lines, thick strokes and curves. Pages of a PDF with real text give these directly; pictures
//! give them through `ink.rs`. A picture of the page is kept too, to show it for review.

use super::shape::Look;
use hayro_interpret::font::{Glyph as PdfGlyph, GlyphRun};
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::kurbo::{Affine, BezPath, PathEl, Rect, Shape};
use hayro_interpret::{interpret_page, BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, FillRule, Image, ImageData, ImageDrawProps, InterpreterCache, InterpreterSettings, Paint, SoftMask, TransformExt};
use tiny_skia::{Color, FilterQuality, Paint as Ink, PathBuilder, Pixmap, PixmapPaint, Stroke, StrokeDash, Transform};

/// x0, y0, x1, y1 with y pointing down.
pub type Box4 = [f32; 4];

/// A letter, number or music sign.
#[derive(Clone, Debug)]
pub struct Sign {
    /// Empty when the file doesn't say which letter it is.
    pub text: String,
    /// Where its ink is.
    pub bb: Box4,
    /// Height of the letters of its font.
    pub em: f32,
    /// 1 when the file says what it is, less when it was recognised from its shape.
    pub sure: f32,
    /// Its shape, to recognise it when the text says nothing useful.
    pub look: Option<Look>,
}
/// A straight stroke. Thin ones are staff lines, stems and bar lines, thick ones beams.
#[derive(Clone, Copy, Debug)]
pub struct Seg {
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub w: f32,
}
impl Seg {
    pub fn flat(&self) -> bool {
        (self.a[1] - self.b[1]).abs() < 0.02 * (self.a[0] - self.b[0]).abs()
    }
    pub fn upright(&self) -> bool {
        (self.a[0] - self.b[0]).abs() < 0.02 * (self.a[1] - self.b[1]).abs()
    }
    pub fn x(&self) -> f32 {
        (self.a[0] + self.b[0]) / 2.0
    }
    pub fn y(&self) -> f32 {
        (self.a[1] + self.b[1]) / 2.0
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Curve {
    pub bb: Box4,
    /// Ends and the middle, from left to right.
    pub at: [[f32; 2]; 3],
}
#[derive(Clone, Default)]
pub struct Picture {
    pub w: usize,
    pub h: usize,
    /// 0 black, 255 white.
    pub px: Vec<u8>,
}
#[derive(Clone, Default)]
pub struct Sheet {
    pub w: f32,
    pub h: f32,
    pub signs: Vec<Sign>,
    pub segs: Vec<Seg>,
    pub curves: Vec<Curve>,
    pub picture: Picture,
    /// Read from a picture rather than from text and lines in the file.
    pub scanned: bool,
}

/// The longest side a page picture may have, so that an odd file can't fill the memory.
const LONGEST: f32 = 5200.0;
/// More pages than this are refused.
pub const MOST_PAGES: usize = 200;

/// Every page of a PDF. Pages are drawn `scale` times 72 dots per inch.
#[cfg_attr(not(test), allow(dead_code))]
pub fn pdf(data: Vec<u8>, scale: f32) -> Result<Vec<Sheet>, String> {
    let mut out = vec![];
    pages(data, scale, None, &mut |s, _, _| {
        out.push(s);
        true
    })?;
    Ok(out)
}
/// The pages of a PDF one by one, or only one of them. `each` gets the page, its number and how
/// many there are, and says whether to go on.
pub fn pages(data: Vec<u8>, scale: f32, only: Option<usize>, each: &mut dyn FnMut(Sheet, usize, usize) -> bool) -> Result<(), String> {
    use hayro_interpret::hayro_syntax::LoadPdfError;
    let pdf = Pdf::new(data).map_err(|e| match e {
        LoadPdfError::Invalid => "This PDF is damaged and can't be read.".to_string(),
        _ => "This PDF is locked with a password. Save a copy without the password and open that.".to_string(),
    })?;
    let pages = pdf.pages();
    if pages.len() > MOST_PAGES {
        return Err(format!("This PDF has {} pages. VillaWolf reads up to {MOST_PAGES} at a time: save the pages you need as their own PDF.", pages.len()));
    }
    let cache = InterpreterCache::new();
    let (mut any, all) = (false, pages.len());
    for (i, p) in pages.iter().enumerate().filter(|p| only.is_none_or(|o| o == p.0)) {
        let (w, h) = p.render_dimensions();
        if !(w > 1.0 && h > 1.0) {
            continue;
        }
        let k = scale.min(LONGEST / w.max(h));
        let mut map = Pixmap::new((w * k).ceil() as u32, (h * k).ceil() as u32).ok_or("A page of this PDF has an impossible size.")?;
        map.fill(Color::WHITE);
        let mut ctx = Context::new(p.initial_transform(true).to_kurbo(), Rect::new(0.0, 0.0, w as f64, h as f64), &cache, pdf.xref(), InterpreterSettings::default());
        let mut pen = Pen { sheet: Sheet { w, h, ..Default::default() }, map, k };
        interpret_page(p, &mut ctx, &mut pen);
        let Pen { mut sheet, map, .. } = pen;
        sheet.picture = Picture { w: map.width() as usize, h: map.height() as usize, px: map.pixels().iter().map(|p| ((p.red() as u32 * 77 + p.green() as u32 * 151 + p.blue() as u32 * 28) >> 8) as u8).collect() };
        any = true;
        if !each(sheet, i, all) {
            return Ok(());
        }
    }
    if !any {
        return Err("This PDF has no pages in it.".into());
    }
    Ok(())
}

struct Pen {
    sheet: Sheet,
    map: Pixmap,
    k: f32,
}
fn rgba(p: &Paint) -> [u8; 4] {
    match p {
        Paint::Color(c) => c.to_rgba().to_rgba8(),
        Paint::Pattern(_) => [128, 128, 128, 255],
    }
}
/// Dark enough to be part of the music. White is used to blank out staff lines behind numbers.
fn dark(c: [u8; 4]) -> bool {
    c[3] > 60 && (c[0] as u32 + c[1] as u32 + c[2] as u32) < 600
}
fn skia(p: &BezPath) -> Option<tiny_skia::Path> {
    let mut b = PathBuilder::new();
    for e in p.elements() {
        match *e {
            PathEl::MoveTo(a) => b.move_to(a.x as f32, a.y as f32),
            PathEl::LineTo(a) => b.line_to(a.x as f32, a.y as f32),
            PathEl::QuadTo(a, c) => b.quad_to(a.x as f32, a.y as f32, c.x as f32, c.y as f32),
            PathEl::CurveTo(a, c, d) => b.cubic_to(a.x as f32, a.y as f32, c.x as f32, c.y as f32, d.x as f32, d.y as f32),
            PathEl::ClosePath => b.close(),
        }
    }
    b.finish()
}
fn bb(p: &BezPath) -> Box4 {
    let r = p.bounding_box();
    [r.x0 as f32, r.y0 as f32, r.x1 as f32, r.y1 as f32]
}
impl Pen {
    fn fill(&mut self, p: &BezPath, c: [u8; 4], rule: FillRule) {
        let Some(path) = skia(p) else { return };
        let mut ink = Ink::default();
        ink.set_color_rgba8(c[0], c[1], c[2], c[3]);
        let rule = if matches!(rule, FillRule::EvenOdd) { tiny_skia::FillRule::EvenOdd } else { tiny_skia::FillRule::Winding };
        self.map.fill_path(&path, &ink, rule, Transform::from_scale(self.k, self.k), None);
    }
    fn stroke(&mut self, p: &BezPath, c: [u8; 4], w: f32, dash: &[f32]) {
        let Some(path) = skia(p) else { return };
        let mut ink = Ink::default();
        ink.set_color_rgba8(c[0], c[1], c[2], c[3]);
        let s = Stroke { width: w.max(0.7 / self.k), dash: StrokeDash::new(dash.to_vec(), 0.0), ..Default::default() };
        self.map.stroke_path(&path, &ink, &s, Transform::from_scale(self.k, self.k), None);
    }
    /// Sort one closed outline into thin line, beam or curve.
    fn filled(&mut self, sub: &BezPath) {
        let mut pts: Vec<[f32; 2]> = vec![];
        let mut round = false;
        for e in sub.elements() {
            let mut add = |p: hayro_interpret::kurbo::Point| {
                let q = [p.x as f32, p.y as f32];
                if pts.last().is_none_or(|l| (l[0] - q[0]).abs() + (l[1] - q[1]).abs() > 0.01) {
                    pts.push(q);
                }
            };
            match *e {
                PathEl::MoveTo(a) | PathEl::LineTo(a) => add(a),
                PathEl::QuadTo(_, a) | PathEl::CurveTo(_, _, a) => {
                    round = true;
                    add(a)
                }
                PathEl::ClosePath => {}
            }
        }
        if pts.len() > 1 && pts.first().zip(pts.last()).is_some_and(|(a, b)| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 0.02) {
            pts.pop();
        }
        let b = bb(sub);
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        if !round && pts.len() == 4 {
            // The two short sides are the ends of the stroke.
            let len = |i: usize| ((pts[i][0] - pts[(i + 1) % 4][0]).powi(2) + (pts[i][1] - pts[(i + 1) % 4][1]).powi(2)).sqrt();
            let i = if len(0) + len(2) <= len(1) + len(3) { 0 } else { 1 };
            let mid = |i: usize| [(pts[i][0] + pts[(i + 1) % 4][0]) / 2.0, (pts[i][1] + pts[(i + 1) % 4][1]) / 2.0];
            let (p, q) = (mid(i), mid((i + 2) % 4));
            self.sheet.segs.push(order(Seg { a: p, b: q, w: (len(i) + len((i + 2) % 4)) / 2.0 }));
        } else if round && w > if w > 6.0 { 2.2 } else { 3.0 } * h.max(0.1) {
            self.curve(sub);
        } else {
            // A sign drawn as an outline: recognised by its shape later.
            self.sheet.signs.push(Sign { text: String::new(), bb: b, em: h, sure: 0.0, look: skia(sub).and_then(|p| Look::from_path(&p)) });
        }
    }
    fn curve(&mut self, p: &BezPath) {
        let b = bb(p);
        let mut pts: Vec<[f32; 2]> = vec![];
        hayro_interpret::kurbo::flatten(p.elements().iter().copied(), 0.1, |e| {
            if let PathEl::MoveTo(a) | PathEl::LineTo(a) = e {
                pts.push([a.x as f32, a.y as f32]);
            }
        });
        if pts.is_empty() {
            return;
        }
        let near = |x: f32| {
            let r = 0.06 * (b[2] - b[0]) + 0.2;
            let v: Vec<f32> = pts.iter().filter(|p| (p[0] - x).abs() <= r).map(|p| p[1]).collect();
            if v.is_empty() { (b[1] + b[3]) / 2.0 } else { v.iter().sum::<f32>() / v.len() as f32 }
        };
        let m = (b[0] + b[2]) / 2.0;
        self.sheet.curves.push(Curve { bb: b, at: [[b[0], near(b[0])], [m, near(m)], [b[2], near(b[2])]] });
    }
    fn stroked(&mut self, p: &BezPath, w: f32) {
        let mut at = [0.0f32; 2];
        let mut start = at;
        let mut curve: Option<BezPath> = None;
        for e in p.elements() {
            match *e {
                PathEl::MoveTo(a) => {
                    at = [a.x as f32, a.y as f32];
                    start = at;
                }
                PathEl::LineTo(a) => {
                    let q = [a.x as f32, a.y as f32];
                    self.sheet.segs.push(order(Seg { a: at, b: q, w }));
                    at = q;
                }
                PathEl::ClosePath => {
                    if (at[0] - start[0]).abs() + (at[1] - start[1]).abs() > 0.02 {
                        self.sheet.segs.push(order(Seg { a: at, b: start, w }));
                    }
                    at = start;
                }
                PathEl::QuadTo(_, q) | PathEl::CurveTo(_, _, q) => {
                    let c = curve.get_or_insert_with(BezPath::new);
                    c.move_to((at[0] as f64, at[1] as f64));
                    c.push(*e);
                    at = [q.x as f32, q.y as f32];
                }
            }
        }
        if let Some(c) = curve {
            self.curve(&c);
        }
    }
}
fn order(s: Seg) -> Seg {
    if (s.a[0], s.a[1]) <= (s.b[0], s.b[1]) { s } else { Seg { a: s.b, b: s.a, w: s.w } }
}
/// The outlines a path is made of, one by one.
fn subs(p: &BezPath) -> Vec<BezPath> {
    let mut v: Vec<BezPath> = vec![];
    for e in p.elements() {
        if matches!(e, PathEl::MoveTo(_)) || v.is_empty() {
            v.push(BezPath::new());
        }
        v.last_mut().unwrap().push(*e);
    }
    v.retain(|s| s.elements().len() > 1);
    v
}
impl<'a> Device<'a> for Pen {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'a>, mode: &DrawMode) {
        let p = props.transform * path;
        let c = rgba(&props.paint);
        // Lines keep their thickness in the units of the drawing they are in.
        let grow = props.transform.determinant().abs().sqrt() as f32;
        let (fill, stroke) = match mode {
            DrawMode::Fill(r) => (Some(*r), None),
            DrawMode::Stroke(s) => (None, Some(s)),
            DrawMode::FillAndStroke(r, s) => (Some(*r), Some(s)),
            DrawMode::Invisible => return,
        };
        if let Some(r) = fill {
            self.fill(&p, c, r);
            if dark(c) {
                let parts = subs(&p);
                // An outline within another one is a hole in the same sign, such as in a "0".
                let boxes: Vec<[f32; 4]> = parts.iter().map(bb).collect();
                let small = |b: &[f32; 4]| b[2] - b[0] < 40.0;
                let area = |b: &[f32; 4]| (b[2] - b[0]) * (b[3] - b[1]);
                let mut around: Vec<usize> = (0..parts.len()).collect();
                if parts.len() < 5000 {
                    for (i, b) in boxes.iter().enumerate() {
                        let outer = boxes.iter().enumerate().filter(|(j, o)| *j != i && small(o) && o[0] <= b[0] && o[1] <= b[1] && o[2] >= b[2] && o[3] >= b[3] && area(o) > area(b)).max_by(|x, y| area(x.1).total_cmp(&area(y.1)));
                        around[i] = outer.map_or(i, |o| o.0);
                    }
                }
                for (i, s) in parts.iter().enumerate().filter(|(i, _)| around[*i] == *i) {
                    if around.iter().filter(|a| **a == i).count() == 1 {
                        self.filled(s);
                        continue;
                    }
                    let sign: BezPath = parts.iter().zip(&around).filter(|x| *x.1 == i).flat_map(|x| x.0.elements().iter().copied()).collect();
                    let b = boxes[i];
                    self.sheet.signs.push(Sign { text: String::new(), bb: b, em: b[3] - b[1], sure: 0.0, look: skia(&sign).and_then(|p| Look::from_path(&p)) });
                }
            }
        }
        if let Some(s) = stroke {
            let w = s.line_width * grow;
            let dash: Vec<f32> = s.dash_array.iter().map(|d| d * grow).collect();
            self.stroke(&p, c, w, &dash);
            if dark(c) {
                self.stroked(&p, w);
            }
        }
    }
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, mode: &DrawMode) {
        let c = rgba(&props.paint);
        for g in run.glyphs() {
            let text = g.as_unicode().map(|t| match t {
                hayro_interpret::hayro_cmap::BfString::Char(c) => c.to_string(),
                hayro_interpret::hayro_cmap::BfString::String(s) => s,
            });
            match &**g {
                PdfGlyph::Outline(o) => {
                    let t: Affine = props.transform * g.transform();
                    let p = t * o.outline();
                    if p.elements().is_empty() {
                        continue;
                    }
                    let shown = !matches!(mode, DrawMode::Invisible);
                    if shown {
                        self.fill(&p, c, FillRule::NonZero);
                    }
                    if shown && dark(c) {
                        let em = t.determinant().abs().sqrt() as f32 * 1000.0;
                        let text = text.unwrap_or_default();
                        let sure = if text.is_empty() { 0.0 } else { 1.0 };
                        self.sheet.signs.push(Sign { text, bb: bb(&p), em, sure, look: skia(&p).and_then(|p| Look::from_path(&p)) });
                    }
                }
                PdfGlyph::Type3(t3) => {
                    let had = (self.sheet.signs.len(), self.sheet.segs.len(), self.sheet.curves.len());
                    t3.interpret(self, props.transform, g.transform(), &props.paint);
                    // What the letter was drawn with counts as one sign.
                    let mut all: Vec<Box4> = self.sheet.signs.drain(had.0..).map(|s| s.bb).collect();
                    all.extend(self.sheet.segs.drain(had.1..).map(|s| [s.a[0].min(s.b[0]), s.a[1].min(s.b[1]), s.a[0].max(s.b[0]), s.a[1].max(s.b[1])]));
                    all.extend(self.sheet.curves.drain(had.2..).map(|s| s.bb));
                    if let Some(b) = all.into_iter().reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]) {
                        let text = text.unwrap_or_default();
                        self.sheet.signs.push(Sign { sure: if text.is_empty() { 0.0 } else { 1.0 }, text, bb: b, em: b[3] - b[1], look: None });
                    }
                }
            }
        }
    }
    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) {
        let k = self.k;
        let mut put = |w: u32, h: u32, sf: (f32, f32), px: Vec<[u8; 4]>| {
            let Some(mut m) = Pixmap::new(w, h) else { return };
            for (d, s) in m.pixels_mut().iter_mut().zip(px) {
                *d = tiny_skia::ColorU8::from_rgba(s[0], s[1], s[2], s[3]).premultiply();
            }
            let c = props.transform.as_coeffs().map(|x| x as f32);
            let t = Transform::from_row(c[0], c[1], c[2], c[3], c[4], c[5]).pre_scale(sf.0, sf.1).post_scale(k, k);
            self.map.draw_pixmap(0, 0, m.as_ref(), &PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() }, t, None);
        };
        match image {
            Image::Raster(r) => r.with_rgba(
                |d, a| {
                    let alpha = |i: usize| a.as_ref().filter(|a| a.width == d.width() && a.height == d.height()).map_or(255, |a| a.data[i]);
                    let px = match &d {
                        ImageData::Rgb(x) => x.data.chunks_exact(3).enumerate().map(|(i, p)| [p[0], p[1], p[2], alpha(i)]).collect(),
                        ImageData::Luma(x) => x.data.iter().enumerate().map(|(i, p)| [*p, *p, *p, alpha(i)]).collect(),
                    };
                    put(d.width(), d.height(), d.scale_factors(), px);
                },
                None,
            ),
            Image::Stencil(s) => s.with_stencil(
                |d, paint| {
                    let c = rgba(paint);
                    put(d.width, d.height, d.scale_factors, d.data.iter().map(|a| [c[0], c[1], c[2], *a]).collect());
                },
                None,
            ),
        }
    }
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_clip_rect(&mut self, _: &Rect) {}
    fn pop_clip(&mut self) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode, _: bool, _: bool) {}
    fn pop_transparency_group(&mut self) {}
}
