//! Draws one staff of one system. Things are placed from the inside out: notes, then marks that
//! hug the notes, then rows of dynamics, words and names. Each asks a skyline how far out the
//! previous things reached, which is what keeps them from colliding.

use crate::draw::*;
use crate::engrave::*;
use crate::model::*;
use crate::texts::*;
use crate::tunings::Piece;
use std::collections::BTreeMap;

#[path = "fretdraw.rs"]
pub mod fretdraw;
#[path = "handdraw.rs"]
mod handdraw;
use fretdraw::fret_text;

pub struct Buf {
    pub ix: usize,
    pub items: Vec<Item>,
    pub sp: f32,
    pub height: f32,
    bin: f32,
    top: Vec<f32>,
    bot: Vec<f32>,
    ext: (f32, f32),
}
impl Buf {
    fn reserve(&mut self, b: [f32; 4]) {
        let (i, j) = self.range(b[0], b[2]);
        for k in i..=j {
            self.top[k] = self.top[k].min(b[1]);
            self.bot[k] = self.bot[k].max(b[3]);
        }
    }
    fn range(&self, x0: f32, x1: f32) -> (usize, usize) {
        let m = self.top.len() - 1;
        let f = |x: f32| ((x / self.bin).max(0.0) as usize).min(m);
        (f(x0), f(x1.max(x0)))
    }
    /// Highest ink between two x positions, or None.
    fn high(&self, x0: f32, x1: f32) -> Option<f32> {
        let (i, j) = self.range(x0, x1);
        Some(self.top[i..=j].iter().copied().fold(f32::MAX, f32::min)).filter(|v| *v < 1e6)
    }
    fn low(&self, x0: f32, x1: f32) -> Option<f32> {
        let (i, j) = self.range(x0, x1);
        Some(self.bot[i..=j].iter().copied().fold(f32::MIN, f32::max)).filter(|v| *v > -1e6)
    }
    pub fn top_extent(&self) -> f32 {
        -self.top.iter().copied().fold(0.0, f32::min).min(self.ext.0)
    }
    pub fn bottom_extent(&self) -> f32 {
        self.bot.iter().copied().fold(0.0, f32::max).max(self.ext.1) - self.height
    }
    /// The skyline is only needed while staves are being stacked.
    pub fn drop_sky(&mut self) {
        self.ext = (-self.top_extent(), self.bottom_extent() + self.height);
        self.top = vec![f32::MAX];
        self.bot = vec![f32::MIN];
    }
}
/// How far the staff below must drop so nothing touches.
pub fn clearance(a: &Buf, b: &Buf) -> f32 {
    let n = a.bot.len().min(b.top.len());
    (0..n)
        .map(|i| {
            let r = i.saturating_sub(1)..(i + 2).min(n);
            let lo = (a.bot[i] - a.height).max(0.0);
            let hi = b.top[r].iter().map(|t| (-t).max(0.0)).fold(0.0, f32::max);
            lo + hi
        })
        .fold(0.0, f32::max)
}

/// Two staves of one player, as of a piano.
fn pair(s: &Score, a: usize, b: usize) -> bool {
    let (p, q) = (&s.staves[a], &s.staves[b]);
    p.player == q.player && [p, q].iter().all(|x| x.kind == StaffKind::Standard && x.ossia.is_none())
}
/// Dynamics, hairpins and words of expression, which share one row.
pub fn in_the_row(s: &Score, it: &Item) -> bool {
    match it.elem {
        Some(Elem::Mark { staff, bar, id }) => s.cell(staff, bar).marks.iter().any(|m| m.id == id && matches!(m.kind, MarkKind::Dynamic(_) | MarkKind::Text(_, TextStyle::Expression))),
        Some(Elem::Span { id }) => s.spans.iter().any(|x| x.id == id && matches!(x.kind, SpanKind::Cresc | SpanKind::Dim)),
        _ => false,
    }
}
/// The row between two staves of one player: how far its centre is below the upper staff, and how
/// far down it may go before it meets the lower one. `dist` is from top line to top line.
pub fn row_between(s: &Score, a: &Buf, b: &Buf, dist: f32, sp: f32) -> Option<(f32, f32)> {
    if !pair(s, a.ix, b.ix) {
        return None;
    }
    let (mut centre, mut most) = (f32::MIN, f32::MAX);
    for it in a.items.iter().filter(|i| i.bb[1] > a.height && in_the_row(s, i)) {
        let c = match &it.shape {
            Shape::Glyph { y, .. } | Shape::Text { y, .. } => y - 0.55 * sp,
            _ => (it.bb[1] + it.bb[3]) / 2.0,
        };
        centre = centre.max(c - a.height);
        most = most.min(dist + b.high(it.bb[0], it.bb[2]).unwrap_or(0.0).min(0.0) - it.bb[3] - 0.6 * sp);
    }
    (centre > f32::MIN).then_some((centre, most))
}

/// A chord that has found its place.
struct P<'a, 'b> {
    c: &'b Ch<'a>,
    bar: usize,
    x: f32,
    w: f32,
    /// Outer edges of the heads.
    top: f32,
    bot: f32,
    stem: Option<(f32, f32)>,
    /// The event whose stem moves when the end of this one is dragged.
    grip: Id,
}
impl P<'_, '_> {
    fn part(&self, staff: usize, what: What) -> Option<Elem> {
        Some(Elem::Extra { staff, bar: self.bar, voice: self.c.v, ev: self.c.ev.id, what })
    }
    fn mid(&self) -> f32 {
        self.x + self.w / 2.0
    }
}

struct D<'s> {
    s: &'s Score,
    st: &'s Staff,
    b: Buf,
    sp: f32,
    /// The middle of the staff, in spaces from the top line.
    mid: f32,
    gap: f32,
    ink: Ink,
    font: &'s str,
    /// A line that was organised: rows keep one level, and stand between the staves of a piano.
    neat: bool,
    paired: bool,
}

/// Flat and sharp signs in names such as "Clarinet in Bb".
pub fn pretty(s: &str) -> String {
    let mut out = String::new();
    let cs: Vec<char> = s.chars().collect();
    for (i, c) in cs.iter().enumerate() {
        let root = i > 0 && ('A'..='G').contains(&cs[i - 1]) && (i < 2 || !cs[i - 2].is_alphabetic());
        let end = cs.get(i + 1).map_or(true, |n| !n.is_alphabetic());
        out.push(match c {
            'b' if root && end => '♭',
            '#' if root => '♯',
            c => *c,
        });
    }
    out
}

impl<'s> D<'s> {
    /// How far something was moved by hand, in mm.
    fn by(&self, m: &Moved, key: &str) -> [f32; 2] {
        if m.is_empty() { [0.0; 2] } else { moved(m, key).map(|v| v * self.sp) }
    }
    fn y(&self, pos: i32) -> f32 {
        (self.mid - pos as f32 / 2.0) * self.sp
    }
    fn push(&mut self, shape: Shape, e: Option<Elem>, reserve: bool) -> [f32; 4] {
        let mut it = Item::new(shape, e);
        it.ink = self.ink;
        let bb = it.bb;
        if reserve {
            self.keep(bb, e);
        }
        self.b.items.push(it);
        bb
    }
    /// Keep a place free. Things moved by hand keep the place they came from, so nothing around
    /// them gives way: not the marks next to them, nor the staves, nor the page.
    fn keep(&mut self, b: [f32; 4], e: Option<Elem>) {
        let [x, y] = match e {
            None | Some(Elem::Note { .. } | Elem::Rest { .. } | Elem::Barline { .. } | Elem::Repeat { .. } | Elem::Extra { what: What::Stem, .. }) => [0.0; 2],
            Some(e) => self.s.shift_of(e).unwrap_or_default().map(|v| v * self.sp),
        };
        self.b.reserve([b[0] - x, b[1] - y, b[2] - x, b[3] - y]);
    }
    fn g(&mut self, c: char, x: f32, y: f32, k: f32, e: Option<Elem>) -> [f32; 4] {
        self.push(Shape::Glyph { c, size: 4.0 * self.sp * k, x, y }, e, true)
    }
    fn line(&mut self, a: [f32; 2], b: [f32; 2], w: f32, e: Option<Elem>) -> [f32; 4] {
        self.push(Shape::Line { a, b, w: w * self.sp }, e, true)
    }
    fn text(&mut self, f: Font, s: &str, size: f32, x: f32, y: f32, e: Option<Elem>) -> [f32; 4] {
        self.push(Shape::Text { font: f, s: s.into(), size, x, y }, e, true)
    }
    /// Baseline for something above, `h` tall, clear of everything already there.
    fn above(&self, x0: f32, x1: f32, gap: f32, min: f32) -> f32 {
        let base = -min * self.sp;
        if !self.s.style.avoid_collisions {
            return base;
        }
        self.b.high(x0, x1).map_or(base, |t| base.min(t - gap * self.sp))
    }
    /// Top edge for something below.
    fn below(&self, x0: f32, x1: f32, gap: f32, min: f32) -> f32 {
        let base = self.b.height + min * self.sp;
        if !self.s.style.avoid_collisions {
            return base;
        }
        self.b.low(x0, x1).map_or(base, |t| base.max(t + gap * self.sp))
    }
    /// Line several things up on one row, unless one of them would drag the rest far away.
    fn row(&self, spans: &[(f32, f32)], up: bool, gap: f32, min: f32) -> Vec<f32> {
        let need: Vec<f32> = spans.iter().map(|&(a, b)| if up { self.above(a, b, gap, min) } else { self.below(a, b, gap, min) }).collect();
        let far = if self.neat { 4.5 } else { 2.5 } * self.sp;
        if up {
            let m = need.iter().copied().fold(f32::MAX, f32::min);
            need.iter().map(|n| m.max(n - far)).collect()
        } else {
            let m = need.iter().copied().fold(f32::MIN, f32::max);
            need.iter().map(|n| m.min(n + far)).collect()
        }
    }

    fn clef(&mut self, c: Clef, x: f32, k: f32, e: Elem) {
        let sp = self.sp;
        let x = x + if let Elem::Clef { staff, bar, tick } = e { self.by(&self.s.cell(staff, bar).moved, &format!("clef{tick}"))[0] } else { 0.0 };
        let (ch, y) = match c {
            Clef::Treble => ('\u{E050}', 3.0),
            Clef::Treble8vb => ('\u{E052}', 3.0),
            Clef::Treble8va => ('\u{E053}', 3.0),
            Clef::Soprano => ('\u{E05C}', 4.0),
            Clef::Alto => ('\u{E05C}', 2.0),
            Clef::Tenor => ('\u{E05C}', 1.0),
            Clef::Bass => ('\u{E062}', 1.0),
            Clef::Bass8vb => ('\u{E064}', 1.0),
            Clef::Percussion => ('\u{E069}', self.mid),
            Clef::Tab if self.st.lines == 4 => ('\u{E06E}', self.mid),
            Clef::Tab => ('\u{E06D}', self.mid),
        };
        self.g(ch, x, y * sp, k * if c == Clef::Tab { self.gap * 0.95 } else { 1.0 }, Some(e));
    }
    /// Key signature; `old` adds naturals when everything is cancelled.
    fn key(&mut self, clef: Clef, old: i8, new: i8, mut x: f32, e: Elem) {
        const SH: [i32; 7] = [4, 1, 5, 2, -1, 3, 0];
        const FL: [i32; 7] = [0, 3, -1, 2, -2, 1, -3];
        if self.st.kind != StaffKind::Standard {
            return;
        }
        if let Elem::Key { bar } = e {
            x += self.by(&self.s.bars[bar].moved, "key")[0];
        }
        let shift = match clef {
            Clef::Bass | Clef::Bass8vb => -2,
            Clef::Alto => -1,
            Clef::Tenor => 1,
            Clef::Soprano => 2,
            _ => 0,
        };
        let (n, c, set) = if new != 0 { (new, acc_char(new.signum()), new > 0) } else { (old, acc_char(0), old > 0) };
        for i in 0..n.unsigned_abs() as usize {
            let mut p = if set { SH[i] } else { FL[i] } + shift;
            if p > 5 {
                p -= 7;
            }
            self.g(c, x, self.y(p), 1.0, Some(e));
            x += self.sp;
        }
    }
    fn time(&mut self, ts: TimeSig, x: f32, e: Elem) {
        let sp = self.sp;
        let x = x + if let Elem::Time { bar } = e { self.by(&self.s.bars[bar].moved, "time")[0] } else { 0.0 };
        if ts.symbol && ts.num == ts.den && (ts.num == 4 || ts.num == 2) {
            self.g(if ts.num == 4 { '\u{E08A}' } else { '\u{E08B}' }, x, self.mid * sp, 1.0, Some(e));
            return;
        }
        let w = |n: u8| n.to_string().chars().map(|c| glyph(Font::Music, digit(0xE080, c)).adv * 4.0 * sp).sum::<f32>();
        let full = w(ts.num).max(w(ts.den));
        for (n, dy) in [(ts.num, -1.0), (ts.den, 1.0)] {
            let mut p = x + (full - w(n)) / 2.0;
            for c in n.to_string().chars() {
                let g = digit(0xE080, c);
                self.g(g, p, (self.mid + dy) * sp, 1.0, Some(e));
                p += glyph(Font::Music, g).adv * 4.0 * sp;
            }
        }
    }
    /// A run of dashes with an optional hook at the end; `hook` points down when positive.
    fn dashes(&mut self, x0: f32, x1: f32, y: f32, hook: f32, e: Elem) {
        let sp = self.sp;
        let mut x = x0;
        while x < x1 {
            self.line([x, y], [(x + 0.9 * sp).min(x1), y], 0.13, Some(e));
            x += 1.7 * sp;
        }
        if hook != 0.0 {
            self.line([x1, y], [x1, y + hook * sp], 0.13, Some(e));
        }
    }
    fn chord_symbol(&mut self, t: &str, look: &Look, x: f32, y: f32, e: Elem) -> f32 {
        let set = self.s.style.set(Kind::Chords, look);
        if let Some((over, under)) = t.rsplit_once('|') {
            // A polychord: one chord on top of another, with a line between them.
            let (sp, ts) = (self.sp, set.size / 2.5);
            let (a, b) = (chord_width(over, &self.s.style, look) * sp, chord_width(under, &self.s.style, look) * sp);
            let w = a.max(b);
            self.chord_symbol(under, look, x + (w - b) / 2.0, y, e);
            let line = y - 2.3 * ts * sp;
            self.line([x - 0.2 * sp, line], [x + w + 0.2 * sp, line], 0.16, Some(e));
            self.chord_symbol(over, look, x + (w - a) / 2.0, line - 0.5 * ts * sp, e);
            return x + w;
        }
        if t == SAME {
            // Heavier than the sign that repeats a bar, and as tall as the letters around it.
            let u = set.size / 2.5 * self.sp;
            let bar = vec![[x + 0.1 * u, y], [x + 0.82 * u, y], [x + 1.97 * u, y - 1.75 * u], [x + 1.25 * u, y - 1.75 * u]];
            self.push(Shape::Poly(bar), Some(e), true);
            for c in [[x + 0.4 * u, y - 1.32 * u], [x + 1.67 * u, y - 0.43 * u]] {
                let dot = (0..16).map(|k| (k as f32 / 16.0 * std::f32::consts::TAU).sin_cos()).map(|(a, b)| [c[0] + a * 0.255 * u, c[1] + b * 0.255 * u]).collect();
                self.push(Shape::Poly(dot), Some(e), true);
            }
            return x + 2.07 * u;
        }
        let mut p = x;
        for (s, k, up) in chord_parts(t) {
            let (f, size) = (set.font, set.size * k * self.sp);
            self.text(f, &s, size, p, y - up * self.sp * set.k, Some(e));
            p += text_width(f, &s, size);
        }
        p
    }
    /// The ink a chord symbol would cover: left, top, right, bottom.
    fn chord_box(&self, t: &str, look: &Look, x: f32, y: f32) -> [f32; 4] {
        let set = self.s.style.set(Kind::Chords, look);
        let ts = set.size / 2.5;
        if let Some((over, under)) = t.rsplit_once('|') {
            let w = chord_width(over, &self.s.style, look).max(chord_width(under, &self.s.style, look)) * self.sp;
            let (a, b) = (self.chord_box(over, look, x, y - 2.8 * ts * self.sp), self.chord_box(under, look, x, y));
            return [x - 0.2 * self.sp, a[1], x + w + 0.2 * self.sp, b[3]];
        }
        if t == SAME {
            return [x, y - 1.75 * ts * self.sp, x + 2.2 * ts * self.sp, y];
        }
        let mut r = [x, y, x + chord_width(t, &self.s.style, look) * self.sp, y];
        for (s, k, up) in chord_parts(t) {
            let bb = Item::new(Shape::Text { font: set.font, s, size: set.size * k * self.sp, x, y: y - up * self.sp * set.k }, None).bb;
            (r[1], r[3]) = (r[1].min(bb[1]), r[3].max(bb[3]));
        }
        r
    }
    fn frets(&mut self, fr: &[i8], x: f32, bottom: f32, e: Elem) {
        let sp = self.sp;
        let n = fr.len().max(2);
        let (dx, dy, rows) = (0.75 * sp, 0.95 * sp, 4);
        let max = fr.iter().copied().max().unwrap_or(0);
        let min = fr.iter().copied().filter(|f| *f > 0).min().unwrap_or(1);
        let base = if max <= 4 { 1 } else { min };
        let top = bottom - dy * rows as f32;
        let w = dx * (n - 1) as f32;
        for i in 0..n {
            self.line([x + i as f32 * dx, top], [x + i as f32 * dx, bottom], 0.1, Some(e));
        }
        for r in 0..=rows {
            self.line([x, top + r as f32 * dy], [x + w, top + r as f32 * dy], if r == 0 && base == 1 { 0.35 } else { 0.1 }, Some(e));
        }
        let f = text_font("PT Sans", false, false);
        if base > 1 {
            self.text(f, &format!("{base}"), 1.5 * sp, x + w + 0.4 * sp, top + 0.9 * dy, Some(e));
        }
        for (i, &v) in fr.iter().enumerate() {
            let cx = x + i as f32 * dx;
            if v <= 0 {
                let s = if v == 0 { "o" } else { "x" };
                self.text(f, s, 1.3 * sp, cx - 0.33 * sp, top - 0.35 * sp, Some(e));
            } else {
                let cy = top + (v - base) as f32 * dy + dy / 2.0;
                let r = 0.3 * sp;
                let pts = (0..14).map(|k| (k as f32 / 14.0 * std::f32::consts::TAU).sin_cos()).map(|(a, b)| [cx + a * r, cy + b * r]).collect();
                self.push(Shape::Poly(pts), Some(e), true);
            }
        }
    }
}
pub fn digit(base: u32, c: char) -> char {
    char::from_u32(base + c.to_digit(10).unwrap_or(0)).unwrap()
}
/// Written in place of a chord: the one before goes on.
pub const SAME: &str = "%";
/// Split a chord name into runs: text, relative size, height in spaces.
pub fn chord_parts(t: &str) -> Vec<(String, f32, f32)> {
    let acc = |s: &str| {
        let c: Vec<char> = s.chars().collect();
        c.iter()
            .enumerate()
            .map(|(i, x)| match x {
                '#' => '♯',
                'b' if c.get(i + 1).map_or(i == 0, |n| n.is_ascii_digit()) => '♭',
                x => *x,
            })
            .collect::<String>()
    };
    let (body, bass) = match t.split_once('/') {
        Some((a, b)) if b.starts_with(|c: char| ('A'..='G').contains(&c)) => (a, Some(b)),
        _ => (t, None),
    };
    let mut out = vec![];
    let mut rest = body;
    if let Some(r) = body.chars().next().filter(|c| ('A'..='G').contains(c)) {
        let mut root = r.to_string();
        rest = &body[1..];
        if let Some(a) = rest.chars().next().filter(|c| *c == 'b' || *c == '#') {
            root.push(if a == 'b' { '♭' } else { '♯' });
            rest = &rest[1..];
        }
        if rest.starts_with('m') && !rest.starts_with("maj") {
            root.push('m');
            rest = &rest[1..];
        }
        out.push((root, 1.0, 0.0));
    }
    if !rest.is_empty() {
        out.push((acc(rest), 0.7, 0.75));
    }
    if let Some(b) = bass {
        out.push((format!("/{}", pretty(b)), 1.0, 0.0));
    }
    out
}
pub fn chord_width(t: &str, st: &Style, look: &Look) -> f32 {
    if let Some((a, b)) = t.rsplit_once('|') {
        return chord_width(a, st, look).max(chord_width(b, st, look));
    }
    let set = st.set(Kind::Chords, look);
    if t == SAME {
        return 2.2 * set.size / 2.5;
    }
    chord_parts(t).iter().map(|(s, k, _)| text_width(set.font, s, set.size * k)).sum()
}
fn dyn_glyphs(t: &str) -> Option<String> {
    t.chars()
        .map(|c| {
            Some(match c {
                'p' => '\u{E520}',
                'm' => '\u{E521}',
                'f' => '\u{E522}',
                'r' => '\u{E523}',
                's' => '\u{E524}',
                'z' => '\u{E525}',
                'n' => '\u{E526}',
                _ => return None,
            })
        })
        .collect()
}

/// Choose strings and frets for a chord: the lowest hand position that fits every note.
pub fn tab_frets(notes: &[Note], tuning: &[u8]) -> Vec<(usize, u8, i32)> {
    let mut used = vec![false; tuning.len()];
    let mut out = vec![];
    for (i, n) in notes.iter().enumerate() {
        if let Some(s) = n.string.filter(|s| (*s as usize) < tuning.len() && n.pitch.midi() >= tuning[*s as usize] as i32) {
            used[s as usize] = true;
            out.push((i, s, n.pitch.midi() - tuning[s as usize] as i32));
        }
    }
    let mut rest: Vec<usize> = (0..notes.len()).filter(|i| !out.iter().any(|o| o.0 == *i)).collect();
    rest.sort_by_key(|i| -notes[*i].pitch.midi());
    for i in rest {
        let m = notes[i].pitch.midi();
        let best = (0..tuning.len()).filter(|s| !used[*s] && m >= tuning[*s] as i32).min_by_key(|s| m - tuning[*s] as i32);
        if let Some(s) = best {
            used[s] = true;
            out.push((i, s as u8, m - tuning[s] as i32));
        }
    }
    out
}

pub fn staff(s: &Score, v: &View, sys: &Sys, ix: usize, an: &[StaffBar], is_top: bool, gsp: f32) -> Buf {
    let st = &s.staves[ix];
    let sp = gsp * st.size;
    let gap = line_gap(st.kind);
    let height = (st.lines.max(1) - 1) as f32 * sp * gap;
    let bin = gsp * 0.5;
    let n = ((sys.x1 + 10.0 * gsp) / bin) as usize + 2;
    let mut d = D {
        s,
        st,
        sp,
        mid: (st.lines.max(1) - 1) as f32 / 2.0 * gap,
        gap,
        ink: Ink::Ink,
        font: &s.style.text_font,
        neat: !v.strip && v.setup.is_neat(sys.b0, sys.b1),
        paired: !v.strip && v.setup.is_neat(sys.b0, sys.b1) && v.staves.iter().skip_while(|&&i| i != ix).nth(1).is_some_and(|&i| pair(s, ix, i)),
        b: Buf { ix, items: vec![], sp, height, bin, top: vec![f32::MAX; n], bot: vec![f32::MIN; n], ext: (0.0, height) },
    };
    let tab = st.kind == StaffKind::Tab;
    // Next to the staff it mirrors, tablature leaves rhythm and marks to that staff.
    let linked = st.mirror.is_some_and(|m| v.staves.iter().any(|&i| s.staves[i].id == m));
    let (r0, r1) = st.ossia.map_or((sys.b0, sys.b1), |(a, b)| (a.max(sys.b0), b.min(sys.b1)));
    let bars: Vec<&SysBar> = sys.bars.iter().filter(|b| b.bar + b.n > r0 && b.bar < r1).collect();
    let (Some(first), Some(last)) = (bars.first(), bars.last()) else { return d.b };

    // Staff lines.
    let lx0 = if first.bar == sys.b0 { sys.x0 } else { first.x0 };
    let lx1 = if last.bar + last.n >= sys.b1 { sys.x1 } else { last.x1 };
    for i in 0..st.lines {
        let y = i as f32 * sp * gap;
        d.push(Shape::Line { a: [lx0, y], b: [lx1, y], w: s.style.staff_line_w * sp }, None, false);
    }

    // Clef, key and time at the start.
    let b0 = first.bar;
    let mut x = lx0 + 0.7 * gsp;
    let at_sys = b0 == sys.b0;
    if at_sys {
        d.clef(an[b0].clef, x, 1.0, Elem::Clef { staff: ix, bar: b0, tick: 0 });
        x += 2.9 * gsp;
        d.key(an[b0].clef, 0, an[b0].key, x, Elem::Key { bar: b0 });
        let kw = v.staves.iter().map(|&i| key_width(0, if s.staves[i].kind == StaffKind::Standard { s.shift_at(i, b0).2 } else { 0 })).fold(0.0, f32::max);
        x += kw * gsp;
        if (b0 == 0 || s.bars[b0].time.is_some()) && !(tab && linked) {
            d.time(s.time_at(b0), x, Elem::Time { bar: b0 });
        }
    }

    // Place every chord, first without beams.
    let mut ps: Vec<P> = vec![];
    for (q, sb) in bars.iter().enumerate() {
        let b = sb.bar;
        let bar = &s.bars[b];
        let cell = s.cell(ix, b);
        if q > 0 || !at_sys {
            let mut hx = sb.x0 + 0.8 * gsp;
            if b > 0 && new_key(s, v, b) {
                if an[b - 1].key != an[b].key {
                    d.key(an[b].clef, an[b - 1].key, an[b].key, hx, Elem::Key { bar: b });
                }
                let kw = v.staves.iter().map(|&i| if s.staves[i].kind == StaffKind::Standard { key_width(s.shift_at(i, b - 1).2, s.shift_at(i, b).2) } else { 0.0 }).fold(0.0, f32::max);
                hx += kw * gsp;
            }
            if let (Some(t), false) = (bar.time, tab && linked) {
                d.time(t, hx, Elem::Time { bar: b });
            }
        }
        // A clef for the next bar sits just before the barline.
        if !tab && b + sb.n < s.bars.len() {
            if let Some(c) = s.cell(ix, b + sb.n).clefs.iter().find(|c| c.tick == 0) {
                let room = if bar.repeat_end > 0 { 1.0 } else { 0.0 };
                d.clef(c.clef, sb.x1 - (2.7 + room) * gsp, 0.72, Elem::Clef { staff: ix, bar: b + sb.n, tick: 0 });
            }
        }
        let own = d.by(&cell.moved, "rest");
        if sb.n > 1 {
            let y = d.mid * sp + own[1];
            let (a, z) = (sb.start + 0.5 * sp + own[0], sb.x1 - 1.2 * sp + own[0]);
            let e = Some(Elem::BarRest { staff: ix, bar: b });
            d.line([a, y], [z, y], 0.7, e);
            d.line([a, y - sp], [a, y + sp], 0.16, e);
            d.line([z, y - sp], [z, y + sp], 0.16, e);
            let t = sb.n.to_string();
            let w: f32 = t.chars().map(|c| glyph(Font::Music, digit(0xE080, c)).adv * 4.0 * sp).sum();
            let mut p = (a + z - w) / 2.0;
            for c in t.chars() {
                let g = digit(0xE080, c);
                d.g(g, p, -1.6 * sp + own[1], 1.0, e);
                p += glyph(Font::Music, g).adv * 4.0 * sp;
            }
            continue;
        }
        if cell.simile {
            let c = '\u{E500}';
            d.g(c, (sb.start + sb.x1 - gw(c) * sp) / 2.0 + own[0], d.mid * sp + own[1], 1.0, Some(Elem::BarRest { staff: ix, bar: b }));
            continue;
        }
        if an[b].chords.iter().all(|c| c.v > 0) && cell.voices[0].is_empty() {
            if !(linked && tab) {
                let c = rest_char(0);
                let y = if st.lines >= 5 { (d.mid - 1.0) * sp } else { d.mid * sp };
                let lift = if an[b].chords.is_empty() { 0.0 } else { -2.0 * sp };
                d.g(c, (sb.start + sb.x1 - gw(c) * sp) / 2.0 + own[0], y + lift + own[1], 1.0, Some(Elem::BarRest { staff: ix, bar: b }));
            }
        }
        for c in cell.clefs.iter().filter(|c| c.tick > 0 && !tab) {
            let cx = sb.x_at(c.tick);
            d.clef(c.clef, cx - 2.6 * sp, 0.72, Elem::Clef { staff: ix, bar: b, tick: c.tick });
        }
        for c in &an[b].chords {
            let x = sb.x_at(c.t) + (c.nudge + c.ev.dx) * sp;
            if c.ev.is_rest() {
                if !(tab && linked) {
                    rest(&mut d, ix, b, c, x);
                }
                let y = d.mid * sp;
                ps.push(P { c, bar: b, x, w: gw(rest_char(c.ev.dur.base)) * sp, top: y - sp, bot: y + sp, stem: None, grip: c.ev.id });
                continue;
            }
            let w = event_head(c.ev).map_or(1.18, gw) * c.k * sp;
            let (top, bot) = if tab {
                (0.0, height)
            } else {
                (d.y(c.heads.last().unwrap().pos) - half_head(c.ev) * sp * c.k, d.y(c.heads[0].pos) + half_head(c.ev) * sp * c.k)
            };
            ps.push(P { c, bar: b, x, w, top, bot, stem: None, grip: c.ev.id });
        }
    }
    let tuning = &st.open();
    if tab {
        tab_notes(&mut d, ix, &ps, tuning, linked);
    } else {
        stems(&mut d, ix, &mut ps);
        for p in &ps {
            if !p.c.ev.is_rest() {
                chord(&mut d, ix, p);
            }
        }
    }

    // Ties, following each voice.
    if !tab {
        for v in 0..4 {
            let line: Vec<&P> = ps.iter().filter(|p| p.c.v == v).collect();
            if let Some(p) = line.first() {
                if p.c.t == 0 && p.bar == sys.b0 && p.bar > 0 {
                    let before = s.cell(ix, p.bar - 1).voices[v].last();
                    for h in &p.c.heads {
                        let m = p.c.ev.notes[h.n].pitch.tone();
                        if before.map_or(false, |e| e.notes.iter().any(|n| n.tie && n.pitch.tone() == m)) {
                            tie(&mut d, p, h.pos, p.x - 2.2 * sp, p.x - 0.12 * sp, None);
                        }
                    }
                }
            }
            for (i, p) in line.iter().enumerate() {
                for h in p.c.heads.iter().filter(|h| h.head != Some(TOUCH)) {
                    if !p.c.ev.notes[h.n].tie {
                        continue;
                    }
                    let a = p.x + p.w + (h.x.max(0.0) + 0.12) * sp + if p.c.ev.dur.dots > 0 { 0.9 * sp } else { 0.0 };
                    let next = line.get(i + 1);
                    let mut a = a;
                    let mut b = next.map_or(sys.x1 - 0.3 * sp, |q| q.x - 0.12 * sp);
                    if half_head(p.c.ev) > 0.5 {
                        // Over slashes there is room to go from middle to middle.
                        a = p.x + 0.6 * p.w;
                        b = next.map_or(b, |q| q.x + 0.45 * q.w);
                    }
                    tie(&mut d, p, h.pos, a, b, p.part(ix, What::Tie(h.n as u8)));
                }
            }
        }
    }

    // Marks that belong to single notes.
    if !linked {
        for p in &ps {
            note_marks(&mut d, ix, p);
        }
    }

    // What the hands do to the strings.
    let sid = s.staves[s.source(ix)].id;
    let alone = !linked && !v.staves.iter().any(|&i| s.staves[i].mirror == Some(sid));
    if st.kind != StaffKind::Percussion {
        fretdraw::notes(&mut d, ix, &ps, linked, alone, &bars);
    }

    // Lines that follow notes: slurs and glissandos.
    let mine: Vec<&Span> = s.spans.iter().filter(|x| x.staff == sid && !x.kind.system() && x.b0 < r1 && x.b1 >= r0).collect();
    let strings = s.tab_of(ix).map(|t| s.staves[t].open()).unwrap_or_default();
    if !linked && !tab {
        handdraw::before(&mut d, ix, &ps, &mine, &strings);
    }
    let bar_of = |b: usize| bars.iter().find(|x| x.bar <= b && b < x.bar + x.n);
    let near = |b: usize, t: Tick, v: u8| -> Option<&P> {
        let hit = |p: &&P| p.bar == b && p.c.t == t && !p.c.ev.is_rest();
        ps.iter().find(|p| hit(p) && p.c.v == v as usize).or_else(|| ps.iter().find(hit))
    };
    for sl in mine.iter().filter(|x| x.kind == SpanKind::Slur) {
        slur(&mut d, sys, sl, &ps, near(sl.b0, sl.t0, sl.voice), near(sl.b1, sl.t1, sl.voice), first.start);
    }
    for g in mine.iter().filter(|x| matches!(x.kind, SpanKind::GlissLine | SpanKind::GlissWavy)) {
        let (Some(a), Some(b)) = (near(g.b0, g.t0, g.voice), near(g.b1, g.t1, g.voice)) else { continue };
        if tab {
            // From number to number, on the strings they stand on.
            let end = |p: &P| -> Option<[f32; 3]> {
                let list = tab_frets(&p.c.ev.notes, &strings);
                let wide = list.iter().map(|f| text_width(text_font("PT Sans", true, false), &fretdraw::fret_text(&p.c.ev.notes[f.0], f.2, false), 1.75 * sp)).fold(0.0, f32::max);
                let y = list.iter().map(|f| f.1 as f32).sum::<f32>() / list.len().max(1) as f32 * sp * d.gap;
                (!list.is_empty()).then_some([p.x + 0.6 * sp - wide / 2.0, p.x + 0.6 * sp + wide / 2.0, y])
            };
            let (Some(m), Some(n)) = (end(a), end(b)) else { continue };
            let sound = |p: &P| p.c.ev.notes.iter().map(|n| n.pitch.midi()).sum::<i32>() as f32 / p.c.ev.notes.len() as f32;
            // On one string it leans the way it sounds, as slides do.
            let lean = if (m[2] - n[2]).abs() > 0.1 * sp { 0.0 } else if sound(b) >= sound(a) { 0.35 * sp } else { -0.35 * sp };
            let ([p, q], x, y) = (g.bend.tab, g.dx, g.dy);
            glide(&mut d, [m[1] + (0.25 + x + p[0]) * sp, m[2] + lean + (y + p[1]) * sp], [n[0] - (0.25 - x - q[0]) * sp, n[2] - lean + (y + q[1]) * sp], g, if linked { Word::No } else { Word::Over });
            continue;
        }
        let (ya, yb) = ((a.top + a.bot) / 2.0, (b.top + b.bot) / 2.0);
        let (p, q) = (g.bend.a, g.bend.b);
        glide(&mut d, [a.x + a.w + (0.4 + g.dx + p[0]) * sp, ya + (g.dy + p[1]) * sp], [b.x - (b.c.left + 0.4 - g.dx - q[0]) * sp, yb + (g.dy + q[1]) * sp], g, Word::Along);
    }

    for x in mine.iter().filter(|x| x.kind == SpanKind::Band && !tab) {
        let (Some(a), Some(b)) = (near(x.b0, x.t0, x.voice), near(x.b1, x.t1, x.voice)) else { continue };
        let (p, q) = (x.bend.a, x.bend.b);
        let (x0, x1) = (a.x + a.w - 0.05 * sp + (x.dx + p[0]) * sp, b.x + 0.05 * sp + (x.dx + q[0]) * sp);
        let (m, n) = ((x.dy + p[1]) * sp, (x.dy + q[1]) * sp);
        if x1 > x0 {
            d.push(Shape::Poly(vec![[x0, a.top + m], [x1, b.top + n], [x1, b.bot + n], [x0, a.bot + m]]), Some(Elem::Span { id: x.id }), true);
        }
    }

    tuplets(&mut d, ix, &ps, tab && linked);

    // Spans measured along the staff.
    let ends = |x: &Span| -> (f32, f32, bool, bool) {
        let starts = x.b0 >= sys.b0;
        let stops = x.b1 < sys.b1;
        let a = if starts { bar_of(x.b0).map_or(first.start, |b| b.x_at(x.t0)) } else { first.start - 1.0 * sp };
        let b = if stops {
            bar_of(x.b1).map_or(last.x1, |b| {
                // Reach the end of the last note covered.
                let next = b.cols.iter().find(|c| c.0 > x.t1).map_or(b.x1 - 0.8 * sp, |c| c.1 - 0.8 * sp);
                next.max(b.x_at(x.t1) + 1.2 * sp)
            })
        } else {
            last.x1 - 0.3 * sp
        };
        let (p, q) = (if starts { x.bend.a[0] } else { 0.0 }, if stops { x.bend.b[0] } else { 0.0 });
        (a + (x.dx + p) * sp, b + (x.dx + q) * sp, starts, stops)
    };
    for x in mine.iter().filter(|x| x.kind == SpanKind::Trill && !linked) {
        let (a, b, starts, _) = ends(x);
        let e = Some(Elem::Span { id: x.id });
        let y = d.above(a, b, 0.6, 1.2) + x.dy * sp;
        let mut p = a;
        if starts {
            p = d.g('\u{E566}', a, y, 1.0, e)[2] + 0.2 * sp;
        }
        while p < b - 0.5 * sp {
            d.g('\u{EAA4}', p, y - 0.5 * sp, 1.0, e);
            p += glyph(Font::Music, '\u{EAA4}').adv.max(0.05) * 4.0 * sp;
        }
    }
    if !linked {
        handdraw::over(&mut d, ix, &ps, &strings);
        for x in mine.iter().filter(|x| x.kind == SpanKind::Barre) {
            let (a, b, starts, stops) = ends(x);
            let e = Elem::Span { id: x.id };
            let f = text_font(d.font, false, false);
            let size = 1.8 * s.style.plain_set(Kind::Guitar).k * sp;
            let word = if starts { x.text.clone() } else { format!("({})", x.text) };
            let line = (x.b0, x.t0) != (x.b1, x.t1);
            let w = text_width(f, &word, size);
            let y = d.above(a, if line { b.max(a + w) } else { a + w }, 0.6, 0.9) + x.dy * sp;
            d.text(f, &word, size, a, y, Some(e));
            if line && b > a + w + 0.8 * sp {
                let h = y - 0.45 * sp;
                d.line([a + w + 0.4 * sp, h], [b, h], 0.13, Some(e));
                if stops {
                    d.line([b, h], [b, h + 0.8 * sp], 0.13, Some(e));
                }
            }
        }
    }
    for x in mine.iter().filter(|x| matches!(x.kind, SpanKind::PalmMute | SpanKind::LetRing) && (tab || alone) || x.kind == SpanKind::Words && !linked) {
        let (a, b, starts, stops) = ends(x);
        let e = Elem::Span { id: x.id };
        let y = d.above(a, b, 0.7, 1.0) + x.dy * sp;
        let set = s.style.plain_set(Kind::Guitar);
        let word = match x.kind {
            SpanKind::PalmMute => "P.M.",
            SpanKind::LetRing => "let ring",
            _ if x.text.is_empty() => "…",
            _ => &x.text,
        };
        // A new line of music repeats the words in brackets.
        let word = if starts { word.to_string() } else { format!("({word})") };
        let r = d.text(set.font, &word, set.size * sp, a, y, Some(e));
        d.dashes(r[2] + 0.4 * sp, b, y - 0.5 * sp, if stops { 1.0 } else { 0.0 }, e);
    }
    if !linked {
        for x in &mine {
            let (text, up) = match x.kind {
                SpanKind::Oct8va => ("8va", true),
                SpanKind::Oct8vb => ("8vb", false),
                SpanKind::Oct15ma => ("15ma", true),
                SpanKind::Oct15mb => ("15mb", false),
                _ => continue,
            };
            let (a, b, starts, stops) = ends(x);
            let e = Elem::Span { id: x.id };
            let y = if up { d.above(a, b, 0.7, 1.4) } else { d.below(a, b, 0.7, 1.4) + 1.4 * sp } + x.dy * sp;
            let label = if starts { text.to_string() } else { format!("({text})") };
            let set = s.style.plain_set(Kind::Octaves);
            let r = d.text(set.font, &label, set.size * sp, a, y, Some(e));
            let ly = if up { y - 1.2 * sp * set.k } else { y };
            d.dashes(r[2] + 0.4 * sp, b, ly, if !stops { 0.0 } else if up { 1.0 } else { -1.0 }, e);
        }
        symbols(&mut d, ix, &bars, &ps);
        for x in mine.iter().filter(|x| matches!(x.kind, SpanKind::Hold | SpanKind::Wave) && !tab) {
            // At the height of its notes, also on the next line of music.
            let heads: Vec<(f32, i32)> = match near(x.b0, x.t0, x.voice) {
                Some(p) => p.c.heads.iter().map(|h| (p.x + p.w + 0.35 * sp, h.pos)).collect(),
                None if x.b0 < sys.b0 => an[x.b0].chords.iter().find(|c| c.t == x.t0 && c.v == x.voice as usize).map_or(vec![], |c| c.heads.iter().map(|h| (first.start - 0.5 * sp, h.pos)).collect()),
                None => vec![],
            };
            let (_, b, starts, stops) = ends(x);
            let block = s.cell(ix, x.b0).voices[x.voice as usize % 4].iter().scan(0, |t, e| { *t += e.ticks(); Some((*t - e.ticks(), e)) }).any(|(t, e)| t == x.t0 && e.notes.iter().any(|n| n.head.cluster()));
            if let (true, SpanKind::Hold, Some(lo), Some(hi)) = (block, x.kind, heads.first(), heads.last()) {
                // A cluster goes on as a band.
                let a = lo.0 - 0.4 * sp + if starts { (x.dx + x.bend.a[0]) * sp } else { 0.0 };
                let (t, u) = (d.y(hi.1) - 0.5 * sp + x.dy * sp, d.y(lo.1) + 0.5 * sp + x.dy * sp);
                if b > a {
                    d.push(Shape::Poly(vec![[a, t], [b, t], [b, u], [a, u]]), Some(Elem::Span { id: x.id }), true);
                }
                continue;
            }
            for (a, pos) in heads {
                let a = a + if starts { (x.dx + x.bend.a[0]) * sp } else { 0.0 };
                let y = d.y(pos) + x.dy * sp;
                held(&mut d, x, a, b, y, stops);
            }
        }
        for x in mine.iter().filter(|x| matches!(x.kind, SpanKind::PressMore | SpanKind::PressLess)) {
            let (a, b, starts, stops) = ends(x);
            let (e, low) = (Some(Elem::Span { id: x.id }), x.side < 0);
            let y = if low { d.below(a, b, 0.6, 0.9) + 1.0 * sp } else { d.above(a, b, 0.6, 0.9) } + x.dy * sp;
            // Broken over two lines of music, it goes on as thick as it stopped.
            let (from, to) = (if starts { 0.0 } else { 0.5 }, if stops { 1.0 } else { 0.5 });
            let h = |v: f32| (0.08 + 0.92 * if x.kind == SpanKind::PressMore { v } else { 1.0 - v }) * sp;
            if b > a {
                d.push(Shape::Poly(vec![[a, y], [a, y - h(from)], [b, y - h(to)], [b, y]]), e, true);
            }
        }
        for x in mine.iter().filter(|x| x.kind == SpanKind::Change) {
            let (a, b, starts, stops) = ends(x);
            let (e, low) = (Some(Elem::Span { id: x.id }), x.side < 0);
            let set = s.style.plain_set(Kind::Technique);
            let (f, size) = (set.font, set.size * sp);
            let (from, to) = x.text.split_once('|').unwrap_or((&x.text, ""));
            let from = if starts || from.is_empty() { from.to_string() } else { format!("({from})") };
            let wide = |t: &str| if t.is_empty() { 0.0 } else { text_width(f, t, size) + 0.5 * sp };
            let (w0, w1) = (wide(&from), if stops { wide(to) } else { 0.0 });
            // Two words need room for an arrow between them.
            let b = b.max(a + w0 + w1 + 1.8 * sp);
            let y = if low { d.below(a, b, 0.6, 1.0) + 1.3 * sp } else { d.above(a, b, 0.7, 1.0) } + x.dy * sp;
            if !from.is_empty() {
                d.text(f, &from, size, a, y, e);
            }
            if stops && !to.is_empty() {
                d.text(f, to, size, b - w1 + 0.5 * sp, y, e);
            }
            let (p, q, h) = (a + w0, b - w1, y - 0.28 * size);
            let tip = if stops { 0.9 * sp } else { 0.0 };
            d.line([p, h], [q - 0.6 * tip, h], 0.13, e);
            if stops {
                d.push(Shape::Poly(vec![[q, h], [q - tip, h - 0.32 * sp], [q - 0.75 * tip, h], [q - tip, h + 0.32 * sp]]), e, true);
            }
        }
        rows(&mut d, ix, &bars, &ps, &mine, &ends);
    }
    if is_top {
        system_marks(&mut d, sys, &bars, &ends);
    }
    if let (Some(b), false) = (Some(sys.b1).filter(|b| *b < s.bars.len() && r1 == sys.b1), st.ossia.is_some()) {
        // Reminder of what changes in the next line.
        let mut x = last.x1 + 0.6 * gsp;
        if new_key(s, v, b) {
            if an[b - 1].key != an[b].key {
                d.key(an[b - 1].clef, an[b - 1].key, an[b].key, x, Elem::Key { bar: b });
            }
            x += v.staves.iter().map(|&i| if s.staves[i].kind == StaffKind::Standard { key_width(s.shift_at(i, b - 1).2, s.shift_at(i, b).2) } else { 0.0 }).fold(0.0, f32::max) * gsp;
        }
        if let (Some(t), false) = (s.bars[b].time, tab && linked) {
            d.time(t, x, Elem::Time { bar: b });
        }
    }
    d.b
}

/// Whether any staff in view may read another key from this bar on.
fn new_key(s: &Score, v: &View, b: usize) -> bool {
    s.bars[b].key.is_some() || v.staves.iter().any(|&i| s.cell(i, b).instr.is_some())
}

fn rest(d: &mut D, ix: usize, b: usize, c: &Ch, x: f32) {
    let base = c.ev.dur.base;
    let ch = rest_char(base);
    let off = match c.ev.slash {
        // Centred a little above the small notes of the other hits.
        Slash::Kick => -((d.st.lines.max(1) as f32 - 1.0) / 2.0 + 1.5),
        _ if c.multi => if c.high() { -2.0 } else { 2.0 },
        _ => 0.0,
    };
    let line = if base == 0 && d.st.lines >= 5 { d.mid - 1.0 } else { d.mid };
    let y = (line + off + c.ev.dy) * d.sp;
    let e = Some(Elem::Rest { staff: ix, bar: b, voice: c.v, ev: c.ev.id });
    d.ink = c.ev.color.map_or(Ink::Ink, Ink::Rgb);
    let bb = d.g(ch, x, y, c.k, e);
    for k in 0..c.ev.dur.dots {
        let dx = d.s.style.dot_rest_gap + d.s.style.dot_between * k as f32;
        d.g('\u{E1E7}', bb[2] + dx * d.sp, y - 0.5 * d.sp, c.k, e);
    }
    for (bit, g) in [(art::DAMP, '\u{E638}'), (art::FERMATA, '\u{E4C0}')] {
        if c.ev.art & bit != 0 {
            let what = What::Art(bit.trailing_zeros() as u8);
            let (fy, by) = (d.above(x, bb[2], 0.5, 0.8), d.by(&c.ev.moved, &what.key()));
            let e = Some(Elem::Extra { staff: ix, bar: b, voice: c.v, ev: c.ev.id, what });
            d.g(g, (x + bb[2]) / 2.0 - gw(g) / 2.0 * d.sp + by[0], fy - glyph(Font::Music, g).bb[3].min(0.0) * d.sp + by[1], 1.0, e);
        }
    }
    d.ink = Ink::Ink;
}

/// Decide where stems end, group by group, and draw the beams.
/// A line that holds a note, straight or as a wave, with its arrowhead.
fn held(d: &mut D, x: &Span, a: f32, b: f32, y: f32, tip: bool) {
    let (sp, e) = (d.sp, Some(Elem::Span { id: x.id }));
    let end = if tip { b - 0.9 * sp } else { b };
    if end <= a {
        return;
    }
    if x.kind == SpanKind::Hold {
        d.line([a, y], [end + 0.2 * sp, y], 0.32, e);
    } else {
        // Half waves, all of one thickness.
        let n = (((end - a) / (1.1 * sp)).round() as usize).max(1);
        let (w, high, thick) = ((end - a) / n as f32, 0.42 * sp, 0.24 * sp);
        let at = |k: usize, side: f32| {
            let t = k as f32 / 10.0 * std::f32::consts::PI;
            let slope = -high * std::f32::consts::PI / w * t.cos();
            let l = (1.0 + slope * slope).sqrt();
            [a + t / std::f32::consts::PI * w - slope / l * side, y - high * t.sin() + side / l]
        };
        let up = (0..=n * 10).map(|k| at(k, -thick / 2.0));
        let down = (0..=n * 10).rev().map(|k| at(k, thick / 2.0));
        d.push(Shape::Poly(up.chain(down).collect()), e, true);
    }
    if tip {
        d.push(Shape::Poly(vec![[b, y], [end, y - 0.5 * sp], [end, y + 0.5 * sp]]), e, true);
    }
}

fn stems(d: &mut D, ix: usize, ps: &mut [P]) {
    let sp = d.sp;
    let sty = &d.s.style;
    let mid = d.mid * sp;
    let hw = sty.stem_w * sp / 2.0;
    let mut done = vec![false; ps.len()];
    for i in 0..ps.len() {
        let c = ps[i].c;
        if done[i] || c.ev.is_rest() || c.ev.dur.base < 1 || c.ev.slash == Slash::Time {
            continue;
        }
        let ids: Vec<usize> = match c.beam {
            Some(g) => (i..ps.len()).filter(|&j| ps[j].bar == ps[i].bar && ps[j].c.beam == Some(g)).collect(),
            None => vec![i],
        };
        ids.iter().for_each(|&j| done[j] = true);
        let up = c.up;
        let sx = |p: &P| if up { p.x + p.w - hw } else { p.x + hw };
        let edge = |p: &P| if up { p.top + 0.5 * sp * p.c.k } else { p.bot - 0.5 * sp * p.c.k };
        let sign = if up { -1.0 } else { 1.0 };
        let flags = |p: &P| (p.c.ev.dur.base - 2).max(0) as f32;
        if ids.len() == 1 {
            let p = &ps[i];
            let len = (sty.stem_len + (flags(p) - 2.0).max(0.0) * 0.75) * p.c.k;
            let mut y = edge(p) + sign * len * sp;
            // Notes on ledger lines reach back to the middle line.
            if p.c.k == 1.0 && (y - mid) * sign < 0.0 {
                y = mid;
            }
            let by = d.by(&p.c.ev.moved, "stem")[1];
            if by != 0.0 {
                y = edge(p) + sign * ((y + by - edge(p)) * sign).max(0.8 * sp * p.c.k);
            }
            ps[i].stem = Some((sx(p), y));
            continue;
        }
        let k = c.k;
        let (a, z) = (&ps[ids[0]], &ps[*ids.last().unwrap()]);
        let (xa, xz) = (sx(a), sx(z));
        let span = (xz - xa).max(0.1);
        let inner = ids[1..ids.len() - 1].iter().map(|&j| edge(&ps[j]) * sign).fold(f32::MIN, f32::max);
        let outer = (edge(a) * sign).max(edge(z) * sign);
        let rise = if inner >= outer { 0.0 } else { ((edge(z) - edge(a)) * 0.45).clamp(-1.25 * sp, 1.25 * sp).clamp(-span * 0.25, span * 0.25) };
        let mut slope = rise / span;
        let mut y0 = f32::MAX;
        for &j in &ids {
            let p = &ps[j];
            let len = (sty.stem_len - 0.5 + (flags(p) - 1.0) * 0.55).max(sty.stem_len - 0.25) * k;
            let end = edge(p) + sign * len * sp;
            let end = if (end - mid) * sign < 0.0 && k == 1.0 { mid } else { end };
            // Work in "distance from the heads" so one min covers both directions.
            y0 = y0.min(-(end - slope * (sx(p) - xa)) * sign);
        }
        // Where the beam was put by hand: the first stem moves all of it, the last one its end.
        let (first, last) = (a.c.ev.id, z.c.ev.id);
        let y0 = -y0 * sign + d.by(&a.c.ev.moved, "stem")[1];
        slope += d.by(&z.c.ev.moved, "stem")[1] / span;
        let beam = Some(Elem::Extra { staff: ix, bar: a.bar, voice: a.c.v, ev: first, what: What::Stem });
        let at = |x: f32| y0 + slope * (x - xa);
        let th = sty.beam_w * sp * k;
        let max = ids.iter().map(|&j| ps[j].c.ev.dur.base - 2).max().unwrap();
        for lv in 0..max {
            let off = -sign * lv as f32 * (sty.beam_w + 0.25) * sp * k;
            let has = |j: usize| ps[ids[j]].c.ev.dur.base - 2 > lv;
            let mut j = 0;
            while j < ids.len() {
                if !has(j) {
                    j += 1;
                    continue;
                }
                let mut e = j;
                let split = |j: usize| lv > 0 && ps[ids[j]].c.ev.sub;
                while e + 1 < ids.len() && has(e + 1) && !split(e + 1) {
                    e += 1;
                }
                let (mut x0, mut x1) = (sx(&ps[ids[j]]) - hw, sx(&ps[ids[e]]) + hw);
                if e == j {
                    // A lone short note gets a stub pointing into its beat.
                    if j > 0 && (!split(j) || j + 1 == ids.len()) { x0 = x1 - 1.1 * sp } else { x1 = x0 + 1.1 * sp }
                }
                let inward = -sign * th;
                let q = [[x0, at(x0) + off], [x1, at(x1) + off], [x1, at(x1) + off + inward], [x0, at(x0) + off + inward]];
                d.push(Shape::Poly(q.to_vec()), beam, true);
                j = e + 1;
            }
        }
        for &j in &ids {
            let x = sx(&ps[j]);
            ps[j].stem = Some((x, at(x) - sign * 0.1 * sp));
            ps[j].grip = if ps[j].c.ev.id == last { last } else { first };
        }
    }
}

/// One to five strokes, then the z of a buzz roll.
fn trem_char(n: u8) -> char {
    if n > 5 { '\u{E22A}' } else { char::from_u32(0xE21F + n as u32).unwrap() }
}

/// Scoops and plops lead into the noteheads, falls and doits leave them.
fn jazz(d: &mut D, p: &P, e: Option<Elem>) {
    let c = p.c;
    let sp = d.sp;
    let before = p.x - (c.heads.iter().map(|h| (-h.acc_x).max(-h.x)).fold(0.0, f32::max) + 0.25 + if c.ev.notes.iter().any(|n| n.paren) { crate::engrave::PAREN_ROOM } else { 0.0 } + c.hands_w) * sp;
    let jazz = art::SCOOP | art::PLOP | art::FALL | art::DOIT;
    let after = p.x + (c.right - 1.45) * sp;
    for h in c.heads.iter().filter(|_| c.ev.art & jazz != 0) {
        let y = d.y(h.pos);
        for (bit, g, lead) in [(art::SCOOP, '\u{E5D0}', true), (art::PLOP, '\u{E5E0}', true), (art::FALL, '\u{E5D7}', false), (art::DOIT, '\u{E5D4}', false)] {
            if c.ev.art & bit != 0 {
                let x = if lead { before - glyph(Font::Music, g).bb[2] * 4.0 * sp } else { after };
                d.g(g, x, y, 1.0, e);
            }
        }
    }
}

fn chord(d: &mut D, ix: usize, p: &P) {
    let c = p.c;
    let (sp, k) = (d.sp, c.k);
    let el = |n: usize| Some(Elem::Note { staff: ix, bar: p.bar, voice: c.v, ev: c.ev.id, n });
    d.ink = c.ev.color.map_or(Ink::Ink, Ink::Rgb);
    // Ledger lines.
    let edge = d.st.lines as i32 - 1;
    let (lo, hi) = (c.heads[0].pos, c.heads.last().unwrap().pos);
    let (lx, rx) = c.heads.iter().fold((0.0f32, 0.0f32), |a, h| (a.0.min(h.x), a.1.max(h.x)));
    let (lx, rx) = (p.x + (lx - 0.35 * k) * sp, p.x + p.w + (rx + 0.35 * k) * sp);
    let ledgers: Vec<i32> = (1..20).flat_map(|i| [edge + 2 * i, -edge - 2 * i]).filter(|q| c.ev.slash == Slash::No && (*q <= hi && *q > 0 || *q >= lo && *q < 0)).collect();
    for q in ledgers {
        d.line([lx, d.y(q)], [rx, d.y(q)], 0.16, None);
    }
    let mut dots: Vec<i32> = vec![];
    let block = c.ev.slash == Slash::No && c.ev.notes.iter().any(|n| n.head.cluster());
    if block {
        cluster(d, p, &el);
    }
    for h in &c.heads {
        let y = d.y(h.pos);
        let note = &c.ev.notes[h.n];
        let own = match h.head {
            Some(TOUCH) => Some('\u{E0D9}'),
            Some(x) => head_char(x, c.ev.dur.base),
            None if c.ev.slash == Slash::Time => event_head(c.ev),
            None => head_char(note.head, c.ev.dur.base),
        };
        if let Some((pos, alter)) = h.sounds {
            // Small and in brackets above.
            let (z, y) = (0.62, d.y(pos));
            let x = p.x + 0.2 * sp;
            d.g('\u{E0A4}', x, y, z, el(h.n));
            let mut left = x - 0.1 * sp;
            if let Some(a) = alter {
                let c = sign(a, &d.s.style);
                left -= (gw(c) * z + 0.1) * sp;
                d.g(c, left, y, z, el(h.n));
            }
            d.g('\u{E0F5}', left - (gw('\u{E0F5}') * z + 0.05) * sp, y, z, el(h.n));
            d.g('\u{E0F6}', x + (gw('\u{E0A4}') * z + 0.1) * sp, y, z, el(h.n));
            for q in (1..20).map(|i| edge + 2 * i).filter(|q| *q <= pos) {
                d.line([x - 0.2 * sp, d.y(q)], [x + 0.95 * sp, d.y(q)], 0.12, None);
            }
        }
        if let Some(g) = own.filter(|_| !block) {
            let r = d.g(g, p.x + h.x * sp, y, k, el(h.n));
            if note.paren {
                d.g('\u{E0F5}', p.x + h.x * sp - (gw('\u{E0F5}') + 0.12) * k * sp, y, k, el(h.n));
                d.g('\u{E0F6}', r[2] + 0.12 * k * sp, y, k, el(h.n));
            }
        }
        if let Some((a, paren)) = h.acc {
            let what = What::Acc(h.n as u8);
            let (e, by) = (p.part(ix, what), d.by(&c.ev.moved, &what.key()));
            let (mut ax, y) = (p.x + h.acc_x * sp + by[0], y + by[1]);
            if paren {
                d.g('\u{E26A}', ax, y, k, e);
                ax += 0.5 * sp;
            }
            let c = sign(a, &d.s.style);
            let r = d.g(c, ax, y, k, e);
            if paren {
                d.g('\u{E26B}', r[2] + 0.1 * sp, y, k, e);
            }
        }
        if c.ev.dur.dots > 0 {
            let line = (h.pos - edge).rem_euclid(2) == 0;
            let mut q = if line { h.pos + if c.multi && !c.up { -1 } else { 1 } } else { h.pos };
            while dots.contains(&q) {
                q -= 2;
            }
            dots.push(q);
            let x = p.x + p.w + (c.heads.iter().map(|h| h.x).fold(0.0, f32::max) + d.s.style.dot_gap + if c.ev.notes.iter().any(|n| n.paren) { crate::engrave::PAREN_ROOM * k } else { 0.0 }) * sp;
            for i in 0..c.ev.dur.dots {
                d.g('\u{E1E7}', x + i as f32 * d.s.style.dot_between * sp, d.y(q), k, el(h.n));
            }
        }
    }
    if let Some((sx, sy)) = p.stem {
        // Slashes meet the stem at their tips.
        let tip = |h: Head| if h == Head::Slash { if c.ev.dur.base < 2 { 0.0 } else { 0.95 } } else { 0.17 } * sp * k;
        let (low, high) = (&c.heads[0], c.heads.last().unwrap());
        let from = if c.up { d.y(lo) - tip(c.ev.notes[low.n].head) } else { d.y(hi) + tip(c.ev.notes[high.n].head) };
        // The outer end can be taken hold of; the rest of the stem stands for the note.
        let part = from + (sy - from) * 0.65;
        let grip = Some(Elem::Extra { staff: ix, bar: p.bar, voice: c.v, ev: p.grip, what: What::Stem });
        if p.grip == c.ev.id {
            d.line([sx, from], [sx, part], d.s.style.stem_w, el(0));
            d.line([sx, part - (sy - from) * 0.05], [sx, sy], d.s.style.stem_w, grip);
        } else {
            // Inside a beam the tip moves the whole beam, but keeps the colour of its own note.
            d.line([sx, part], [sx, sy], d.s.style.stem_w, grip);
            d.line([sx, from], [sx, sy], d.s.style.stem_w, el(0));
        }
        let f = c.ev.dur.base - 3;
        if c.beam.is_none() && f >= 0 {
            let g = char::from_u32((0xE240 + f as i32 * 2 + !c.up as i32) as u32).unwrap();
            d.g(g, sx - d.s.style.stem_w * sp / 2.0, sy, k, el(0));
        }
        if c.ev.trem > 0 {
            let g = trem_char(c.ev.trem);
            let near = if c.up { p.top } else { p.bot };
            d.g(g, sx, (sy + near) / 2.0, k, el(0));
        }
    } else if c.ev.trem > 0 {
        let g = trem_char(c.ev.trem);
        d.g(g, p.mid(), p.top - 1.5 * sp, k, el(0));
    }
    if c.ev.arpeggio {
        let (e, by) = (p.part(ix, What::Arp), d.by(&c.ev.moved, "arp"));
        let x = p.x - (c.left - c.ev.grace.len() as f32 * 1.3).max(0.9) * sp + 0.3 * sp + by[0];
        let (mut y, end) = (p.top - 0.2 * sp + by[1], p.bot + 0.2 * sp + by[1]);
        let mut s = 1.0;
        while y < end {
            let n = y + 0.6 * sp;
            let q = 0.45 * sp * s;
            d.push(Shape::Curve([[x, y], [x + q, y + 0.2 * sp], [x + q, y + 0.4 * sp], [x, n]], 0.16 * sp), e, true);
            y = n;
            s = -s;
        }
        if c.ev.arp_dir != 0 {
            let (tip, s) = if c.ev.arp_dir > 0 { (p.top - 1.0 * sp + by[1], 1.0) } else { (y + 0.8 * sp, -1.0) };
            d.push(Shape::Poly(vec![[x, tip], [x + 0.4 * sp, tip + 0.9 * s * sp], [x - 0.4 * sp, tip + 0.9 * s * sp]]), e, true);
        }
    }
    jazz(d, p, el(0));
    // Grace notes, right to left.
    let own = Some(Elem::Grace { staff: ix, bar: p.bar, voice: c.v, ev: c.ev.id });
    let by = d.by(&c.ev.moved, "grace");
    let mut gx = p.x + by[0] - (c.heads.iter().map(|h| -h.acc_x).fold(0.0, f32::max) + 0.5 + if c.ev.art & (art::SCOOP | art::PLOP) != 0 { crate::engrave::SCOOP_ROOM } else { 0.0 } + c.hands_w) * sp;
    for g in c.ev.grace.iter().rev() {
        let k = 0.62;
        gx -= 1.3 * sp;
        let clef = d.s.clef_at(ix, p.bar, c.t);
        let (dd, cc, _) = d.s.shift_at(ix, p.bar);
        let mut top = f32::MAX;
        for n in &g.notes {
            let w = n.pitch.transpose(dd, cc);
            let pos = staff_pos(w.diatonic(), clef, d.st.lines);
            let y = d.y(pos) + by[1];
            top = top.min(y);
            d.g('\u{E0A4}', gx, y, k, own);
            let mut q = edge + 2;
            while q <= pos {
                d.line([gx - 0.25 * sp, d.y(q) + by[1]], [gx + 1.0 * sp, d.y(q) + by[1]], 0.13, None);
                q += 2;
            }
            let mut q = -edge - 2;
            while q >= pos {
                d.line([gx - 0.25 * sp, d.y(q) + by[1]], [gx + 1.0 * sp, d.y(q) + by[1]], 0.13, None);
                q -= 2;
            }
            if w.alt() != key_alter(d.s.shift_at(ix, p.bar).2, w.step).into() {
                d.g(sign(w.alt(), &d.s.style), gx - 0.8 * sp, y, k, own);
            }
        }
        let sx = gx + 1.18 * k * sp - 0.05 * sp;
        d.line([sx, top - 0.1 * sp], [sx, top - 2.3 * sp], 0.09, own);
        if g.dur.base >= 3 {
            let f = char::from_u32((0xE240 + (g.dur.base as i32 - 3) * 2) as u32).unwrap();
            d.g(f, sx, top - 2.3 * sp, k, own);
        }
        if g.slash {
            d.line([sx - 0.6 * sp, top - 1.0 * sp], [sx + 0.7 * sp, top - 1.9 * sp], 0.1, own);
        }
        if g.notes.iter().any(|n| n.pitch.alt() != Alt::default()) {
            gx -= 0.7 * sp;
        }
    }
    d.ink = Ink::Ink;
}

/// Everything from the lowest to the highest note as one block: open for long notes, filled for
/// short ones, like the heads it stands for.
fn cluster(d: &mut D, p: &P, el: &dyn Fn(usize) -> Option<Elem>) {
    let (sp, c) = (d.sp, p.c);
    let (x0, x1) = (p.x, p.x + p.w);
    let n = c.heads.len();
    let y = |i: usize| d.y(c.heads[i].pos);
    // Each note owns the part around it, so it can be chosen and moved.
    let cut: Vec<[f32; 2]> = (0..n).map(|i| [if i + 1 == n { y(i) - 0.5 * sp } else { (y(i) + y(i + 1)) / 2.0 }, if i == 0 { y(i) + 0.5 * sp } else { (y(i) + y(i - 1)) / 2.0 }]).collect();
    let w = 0.2 * sp;
    for (i, [a, b]) in cut.iter().enumerate() {
        let e = el(c.heads[i].n);
        let mut rect = |x0: f32, y0: f32, x1: f32, y1: f32| d.push(Shape::Poly(vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]), e, true);
        if c.ev.dur.base >= 2 {
            // A little over the seam, or a pale line shows there.
            rect(x0, *a, x1, if i == 0 { *b } else { b + 0.05 * sp });
        } else {
            rect(x0, *a, x0 + w, *b);
            rect(x1 - w, *a, x1, *b);
            if i == 0 {
                rect(x0, b - w, x1, *b);
            }
            if i + 1 == n {
                rect(x0, *a, x1, a + w);
            }
        }
    }
    // White or black keys: a natural or a sharp on the side without a stem.
    let g = match c.ev.notes.iter().map(|n| n.head).find(|h| h.cluster()) {
        Some(Head::ClusterWhite) => acc_char(0),
        Some(Head::ClusterBlack) => acc_char(1),
        _ => return,
    };
    let bb = glyph(Font::Music, g).bb;
    let (k, x) = (0.8, p.mid() - gw(g) * 0.4 * sp);
    let y = if c.up && p.stem.is_some() { cut[0][1] + 0.3 * sp - bb[1] * 4.0 * sp * k } else { cut[n - 1][0] - 0.3 * sp - bb[3] * 4.0 * sp * k };
    d.g(g, x, y, k, el(c.heads[0].n));
}

fn tie(d: &mut D, p: &P, pos: i32, a: f32, b: f32, e: Option<Elem>) {
    if b <= a {
        return;
    }
    let c = p.c;
    let sp = d.sp;
    let up = if c.multi {
        c.high()
    } else if c.heads.len() > 1 {
        let i = c.heads.iter().position(|h| h.pos == pos).unwrap_or(0);
        i * 2 >= c.heads.len()
    } else {
        !c.up
    };
    let s = if up { -1.0 } else { 1.0 };
    let len = (b - a) / sp;
    let h = (0.35 + len * 0.07).clamp(0.4, 1.3) * sp * s;
    let y = d.y(pos) + if half_head(c.ev) > 0.5 { 1.2 } else { 0.38 } * sp * s;
    let q = (b - a) * 0.22;
    let by = match e {
        Some(Elem::Extra { what, .. }) => d.by(&c.ev.moved, &what.key()),
        _ => [0.0; 2],
    };
    let (a, b, y) = (a + by[0], b + by[0], y + by[1]);
    d.push(Shape::Curve([[a, y], [a + q, y + h * 1.33], [b - q, y + h * 1.33], [b, y]], d.s.style.slur_w * sp), e, true);
}

fn note_marks(d: &mut D, ix: usize, p: &P) {
    let c = p.c;
    let ev = c.ev;
    let sp = d.sp;
    // From the lowest note up, so they stand over each other like the notes.
    let cents: Vec<(usize, String)> = c.heads.iter().filter_map(|h| Some((h.n, small_print(h.acc?.0, &d.s.style)?))).collect();
    if ev.is_rest() || (ev.art == 0 && ev.finger.is_empty() && cents.is_empty()) {
        return;
    }
    // An articulation: what it is called, and where it was put by hand.
    let own = |d: &D, bit: u32| {
        let w = What::Art(bit.trailing_zeros() as u8);
        (p.part(ix, w), d.by(&ev.moved, &w.key()))
    };
    let tab = d.st.kind == StaffKind::Tab;
    // Next to the notehead, away from the stem; with two voices, on the outside.
    let up = tab || if c.multi { c.high() } else { !c.up || ev.dur.base < 1 };
    let on_stem = c.multi && p.stem.is_some();
    let mut near = if up { c.heads.last().map_or(4, |h| h.pos) } else { c.heads.first().map_or(-4, |h| h.pos) };
    if on_stem {
        let y = p.stem.unwrap().1;
        near = ((d.mid - y / sp) * 2.0).round() as i32;
    }
    let dir = if up { 1 } else { -1 };
    let mut q = if tab { (d.mid * 2.0).ceil() as i32 + 1 } else { near };
    let edge = d.st.lines as i32 - 1;
    for (bit, a, b, outside) in [
        (art::STACCATO, 0xE4A2u32, 0xE4A3u32, false),
        (art::TENUTO, 0xE4A4, 0xE4A5, false),
        (art::STACCATISSIMO, 0xE4A8, 0xE4A9, true),
        (art::ACCENT, 0xE4A0, 0xE4A1, true),
        (art::MARCATO, 0xE4AC, 0xE4AD, true),
    ] {
        if ev.art & bit == 0 {
            continue;
        }
        q += 2 * dir;
        if outside && q.abs() <= edge {
            q = (edge + 1) * dir;
        }
        // Inside the staff, dots sit in spaces.
        if q.abs() <= edge && (q - edge).rem_euclid(2) == 0 {
            q += dir;
        }
        let g = char::from_u32(if up { a } else { b }).unwrap();
        let bb = glyph(Font::Music, g).bb;
        let w = (bb[0] + bb[2]) * 2.0 * sp;
        // Glyphs grow away from their origin; centre small ones on the position.
        let h = (bb[3] - bb[1]) * 2.0 * sp;
        let y = d.y(q) + if up { h } else { -h } * if outside { 0.6 } else { 1.0 };
        let (e, by) = own(d, bit);
        d.g(g, p.mid() - w + by[0], y + by[1], 1.0, e);
        if outside {
            q += dir;
        }
    }
    for (bit, g) in [
        (art::HARMONIC, 0xE614u32),
        (art::PIZZ_LH, 0xE633),
        (art::SNAP, 0xE631),
        (art::DAMP, 0xE638),
        (art::UPBOW, 0xE612),
        (art::DOWNBOW, 0xE610),
        (art::TRILL, 0xE566),
        (art::MORDENT, 0xE56D),
        (art::PRALL, 0xE56C),
        (art::TURN, 0xE567),
        (art::TURN_INV, 0xE568),
        (art::FERMATA, 0xE4C0),
    ] {
        if ev.art & bit != 0 {
            let g = char::from_u32(g).unwrap();
            let bb = glyph(Font::Music, g).bb;
            let half = (bb[2] - bb[0]) * 2.0 * sp;
            let y = d.above(p.mid() - half, p.mid() + half, 0.45, 0.8) - bb[3] * 4.0 * sp;
            let (e, by) = own(d, bit);
            d.g(g, p.mid() - half - bb[0] * 4.0 * sp + by[0], y + by[1], 1.0, e);
        }
    }
    if !ev.finger.is_empty() {
        let f = text_font("PT Sans", true, false);
        let w = text_width(f, &ev.finger, 1.7 * sp);
        let y = d.above(p.mid() - w / 2.0, p.mid() + w / 2.0, 0.4, 0.7);
        let by = d.by(&ev.moved, "finger");
        d.text(f, &ev.finger, 1.7 * sp, p.mid() - w / 2.0 + by[0], y + by[1], p.part(ix, What::Finger));
    }
    let size = 1.35 * sp;
    let mut top = f32::MAX;
    for (n, t) in cents {
        let w = text_width(Font::Sans, &t, size);
        let y = d.above(p.mid() - w / 2.0, p.mid() + w / 2.0, 0.35, 0.6).min(top);
        d.text(Font::Sans, &t, size, p.mid() - w / 2.0, y, p.part(ix, What::Acc(n as u8)));
        top = y - 0.9 * size;
    }
    for (bit, g) in [(art::BREATH, '\u{E4CE}'), (art::CAESURA, '\u{E4D1}')] {
        if ev.art & bit != 0 {
            let (e, by) = own(d, bit);
            d.g(g, p.x + (c.right + 0.7) * sp + by[0], 0.3 * sp + by[1], 1.0, e);
        }
    }
}

fn slur(d: &mut D, sys: &Sys, x: &Span, ps: &[P], a: Option<&P>, b: Option<&P>, start: f32) {
    let sp = d.sp;
    let (open, shut) = (x.b0 < sys.b0, x.b1 >= sys.b1);
    if (a.is_none() && !open) || (b.is_none() && !shut) {
        return;
    }
    let inside: Vec<&P> = ps.iter().filter(|p| (p.bar, p.c.t) >= (x.b0, x.t0) && (p.bar, p.c.t) <= (x.b1, x.t1) && !p.c.ev.is_rest()).collect();
    let up = match x.side {
        1 => true,
        -1 => false,
        _ if d.st.kind == StaffKind::Tab => true,
        _ if inside.iter().any(|p| p.c.multi) => x.voice % 2 == 0,
        _ => !inside.iter().all(|p| p.c.up),
    };
    let s = if up { -1.0 } else { 1.0 };
    let (ba, bb) = (if a.is_some() { x.bend.a } else { [0.0; 2] }, if b.is_some() { x.bend.b } else { [0.0; 2] });
    let xa = a.map_or(start - 1.2 * sp, |p| p.mid()) + ba[0] * sp;
    let xb = b.map_or(sys.x1 - 0.4 * sp, |p| p.mid()) + bb[0] * sp;
    if xb - xa < 0.5 * sp {
        return;
    }
    let end = |d: &D, p: &P| {
        let near = 0.45 * sp;
        let v = if up { d.b.high(p.mid() - near, p.mid() + near) } else { d.b.low(p.mid() - near, p.mid() + near) };
        v.unwrap_or(if up { p.top } else { p.bot }) + s * 0.45 * sp
    };
    let ya = a.map(|p| end(d, p));
    let yb = b.map(|p| end(d, p));
    let far = if up { -0.8 * sp } else { d.b.height + 0.8 * sp };
    let (ya, yb) = (ya.or(yb).unwrap_or(far) + ba[1] * sp, yb.or(ya).unwrap_or(far) + bb[1] * sp);
    let len = (xb - xa) / sp;
    let mut h = (0.7 + len * 0.09).clamp(0.9, 3.2) * sp;
    if d.s.style.avoid_collisions {
        for i in 2..=14 {
            let t = i as f32 / 16.0;
            let px = xa + (xb - xa) * t;
            let v = if up { d.b.high(px - 0.2 * sp, px + 0.2 * sp) } else { d.b.low(px - 0.2 * sp, px + 0.2 * sp) };
            if let Some(v) = v {
                let need = ((v - (ya + (yb - ya) * t)) * s + 0.35 * sp) / (3.0 * t * (1.0 - t));
                h = h.max(need.min(9.0 * sp));
            }
        }
    }
    if x.bend.arc != 0.0 {
        h = (h + x.bend.arc * sp).max(0.2 * sp);
    }
    let q = (xb - xa) * 0.24;
    let slant = (yb - ya) * 0.24;
    let pts = [[xa, ya], [xa + q, ya + slant + s * h], [xb - q, yb - slant + s * h], [xb, yb]].map(|p| [p[0] + x.dx * sp, p[1] + x.dy * sp]);
    d.push(Shape::Curve(pts, d.s.style.slur_w * sp), Some(Elem::Span { id: x.id }), false);
    for i in 0..12 {
        let (p, q) = (bezier(&pts, i as f32 / 12.0), bezier(&pts, (i + 1) as f32 / 12.0));
        d.keep([p[0], p[1].min(q[1]) - 0.1 * sp, q[0], p[1].max(q[1]) + 0.1 * sp], Some(Elem::Span { id: x.id }));
    }
}

/// Where the word of a glissando goes: along its line, over the whole staff, or nowhere because the
/// notation next to it says it already.
#[derive(PartialEq)]
enum Word {
    Along,
    Over,
    No,
}
fn glide(d: &mut D, a: [f32; 2], b: [f32; 2], g: &Span, word: Word) {
    let e = Some(Elem::Span { id: g.id });
    let sp = d.sp;
    if b[0] <= a[0] {
        return;
    }
    if g.kind == SpanKind::GlissLine {
        d.line(a, b, 0.14, e);
        if !g.text.is_empty() && word != Word::No {
            // Over the middle, clear of the line on both sides, or over everything when it is short.
            let f = text_font(d.font, false, true);
            let w = text_width(f, &g.text, 1.6 * sp);
            let m = (a[0] + b[0] - w) / 2.0;
            let y = if word == Word::Along && w < (b[0] - a[0]) * 0.9 {
                let at = |x: f32| a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0]);
                at(m).min(at(m + w)) - 0.45 * sp
            } else {
                d.above(m, m + w, 0.4, 0.6)
            };
            d.text(f, &g.text, 1.6 * sp, m, y, e);
        }
    } else {
        let n = ((b[0] - a[0]) / (0.55 * sp)).ceil().max(1.0) as usize;
        let at = |i: usize| [a[0] + (b[0] - a[0]) * i as f32 / n as f32, a[1] + (b[1] - a[1]) * i as f32 / n as f32];
        for i in 0..n {
            let (p, q) = (at(i), at(i + 1));
            let s = if i % 2 == 0 { -0.35 } else { 0.35 } * sp;
            let t = (q[0] - p[0]) * 0.3;
            d.push(Shape::Curve([p, [p[0] + t, p[1] + s], [q[0] - t, q[1] + s], q], 0.18 * sp), e, true);
        }
    }
}

fn tuplets(d: &mut D, ix: usize, ps: &[P], quiet: bool) {
    if quiet {
        return;
    }
    let sp = d.sp;
    let mut seen: BTreeMap<Id, Vec<usize>> = BTreeMap::new();
    for (i, p) in ps.iter().enumerate() {
        if let Some(t) = p.c.ev.tup {
            seen.entry(t.id).or_default().push(i);
        }
    }
    for ids in seen.values() {
        let g: Vec<&P> = ids.iter().map(|&i| &ps[i]).collect();
        let t = g[0].c.ev.tup.unwrap();
        let (a, z) = (g[0], g[g.len() - 1]);
        let sounding: Vec<&&P> = g.iter().filter(|p| !p.c.ev.is_rest()).collect();
        let up = if a.c.multi { a.c.high() } else { sounding.iter().filter(|p| p.c.up).count() * 2 >= sounding.len().max(1) };
        let joined = a.c.beam.is_some() && g.iter().all(|p| p.c.beam == a.c.beam);
        let (x0, x1) = (a.x - 0.2 * sp, z.x + z.w + 0.2 * sp);
        let text = if t.m == 2 && t.n == 3 || t.n > t.m && t.n < t.m * 2 { t.n.to_string() } else { format!("{}:{}", t.n, t.m) };
        let gs: Vec<char> = text.chars().map(|c| if c == ':' { '\u{E88A}' } else { digit(0xE880, c) }).collect();
        let w: f32 = gs.iter().map(|c| glyph(Font::Music, *c).adv * 4.0 * sp).sum();
        let mid = (x0 + x1) / 2.0;
        let y = if up { d.above(x0, x1, 0.55, 0.6) } else { d.below(x0, x1, 0.55, 0.6) + 1.35 * sp };
        let (e, by) = (a.part(ix, What::Tup), d.by(&a.c.ev.moved, "tup"));
        let (x0, x1, mid, y) = (x0 + by[0], x1 + by[0], mid + by[0], y + by[1]);
        let mut x = mid - w / 2.0;
        for c in gs {
            d.g(c, x, y, 1.0, e);
            x += glyph(Font::Music, c).adv * 4.0 * sp;
        }
        if !joined {
            let by = y - 0.6 * sp;
            let hook = if up { 0.7 } else { -0.7 } * sp;
            for (p, q) in [(x0, mid - w / 2.0 - 0.3 * sp), (mid + w / 2.0 + 0.3 * sp, x1)] {
                if q > p {
                    d.line([p, by], [q, by], 0.13, e);
                }
            }
            d.line([x0, by], [x0, by + hook], 0.13, e);
            d.line([x1, by], [x1, by + hook], 0.13, e);
        }
    }
}

/// Symbols of new music and the user's own.
fn symbols(d: &mut D, ix: usize, bars: &[&SysBar], ps: &[P]) {
    let (s, sp) = (d.s, d.sp);
    // Fingering charts stand in a row, hole beside hole.
    let axis = |m: &Mark| match &m.kind {
        MarkKind::Symbol(Sym { svg: Some(v), stand: Stand::Below, .. }) => crate::art::art(v).and_then(|a| Some((a.axis?, a.w))),
        _ => None,
    };
    let middle = |b: &SysBar, m: &Mark| {
        let here = || ps.iter().filter(|p| p.bar == b.bar && p.c.t == m.tick);
        let p = here().find(|p| !p.c.ev.is_rest()).or_else(|| here().next());
        (p, p.map_or(b.x_at(m.tick) + 0.6 * sp, |p| p.mid()))
    };
    let row = bars.iter().flat_map(|b| s.cell(ix, b.bar).marks.iter().map(move |m| (b, m))).filter_map(|(b, m)| {
        let (a, w) = axis(m)?;
        let k = sp * m.look.size.unwrap_or(1.0).clamp(0.2, 6.0);
        let x0 = middle(b, m).1 + m.dx * sp - a[0] * k;
        Some(d.below(x0, x0 + w * k, 0.6, 1.2) + a[1] * k)
    }).reduce(f32::max);
    for b in bars {
        for m in &s.cell(ix, b.bar).marks {
            let MarkKind::Symbol(x) = &m.kind else { continue };
            let k = m.look.size.unwrap_or(1.0).clamp(0.2, 6.0);
            let (items, [w, h]) = crate::symbols::outlines(x, sp * k, Some(Elem::Mark { staff: ix, bar: b.bar, id: m.id }));
            let (p, mut cx) = middle(b, m);
            let axis = axis(m).map(|a| a.0);
            if let Some(a) = axis {
                cx += w / 2.0 - a[0] * sp * k;
            }
            let mut stand = x.stand;
            if p.is_none_or(|p| p.c.ev.is_rest()) && matches!(stand, Stand::Stem | Stand::Note) {
                stand = Stand::Above;
            }
            let (dx, dy) = (m.dx * sp, m.dy * sp);
            let y = match (stand, p) {
                (Stand::Note, Some(p)) => (p.top + p.bot) / 2.0 - h / 2.0,
                (Stand::Stem, Some(P { stem: Some((sx, sy)), c, top, bot, .. })) => {
                    cx = *sx;
                    (sy + if c.up { *top } else { *bot }) / 2.0 - h / 2.0
                }
                (Stand::Stem, Some(p)) => p.top - 0.5 * sp - h,
                (Stand::Below, _) if axis.is_some() => row.unwrap_or(0.0) - axis.unwrap()[1] * sp * k,
                (Stand::Below, _) => d.below(cx + dx - w / 2.0, cx + dx + w / 2.0, 0.5, 0.9),
                _ => d.above(cx + dx - w / 2.0, cx + dx + w / 2.0, 0.45, 0.8) - h,
            };
            for mut it in items {
                it.shift(cx - w / 2.0 + dx, y + dy);
                if it.ink == Ink::Ink {
                    it.ink = d.ink;
                }
                d.keep(it.bb, it.elem);
                d.b.items.push(it);
            }
        }
    }
}

/// Dynamics, expression, pedal, lyrics below; techniques, diagrams and chord names above.
fn rows(d: &mut D, ix: usize, bars: &[&SysBar], ps: &[P], mine: &[&Span], ends: &dyn Fn(&Span) -> (f32, f32, bool, bool)) {
    let sp = d.sp;
    let s = d.s;
    let sung = ps.iter().any(|p| !p.c.ev.lyrics.is_empty());
    let marks: Vec<(usize, f32, &Mark)> = bars.iter().flat_map(|b| (b.bar..b.bar + 1).flat_map(move |i| s.cell(ix, i).marks.iter().map(move |m| (b.bar, b.x_at(m.tick), m)))).collect();
    let el = |b: usize, m: &Mark| Elem::Mark { staff: ix, bar: b, id: m.id };

    // Figured bass comes first below the staff. Its top lines stand on one height.
    let figs: Vec<_> = marks.iter().filter_map(|(b, x, m)| if let MarkKind::Figures(t) = &m.kind { Some((*b, x + 0.1 * sp, *m, t)) } else { None }).collect();
    let spans: Vec<(f32, f32)> = figs.iter().map(|f| { let r = crate::figbass::reach(f.3); (f.1 - r.0 * sp, f.1 + r.1 * sp) }).collect();
    for ((b, x, m, t), y) in figs.into_iter().zip(d.row(&spans, false, 0.7, 1.2)) {
        let (x, y) = (x + m.dx * sp, y + m.dy * sp);
        for (i, l) in t.split('/').enumerate() {
            let y = y + (crate::figbass::HEIGHT + i as f32 * crate::figbass::LINE) * sp;
            let (signs, lead, _) = crate::figbass::line(l);
            for (at, sign) in signs {
                let x = x + (at - lead) * sp;
                match sign {
                    crate::figbass::Sign::Glyph(c) => {
                        d.g(c, x, y, crate::figbass::SCALE, Some(el(b, m)));
                    }
                    crate::figbass::Sign::Dash => {
                        d.line([x, y - 0.5 * sp], [x + 0.8 * sp, y - 0.5 * sp], 0.14, Some(el(b, m)));
                    }
                }
            }
        }
    }

    // Dynamics and hairpins share one row.
    enum R<'x> {
        Dyn(usize, &'x Mark, String),
        Words(usize, &'x Mark, &'x str),
        Hair(&'x Span, bool, bool),
    }
    let mut row: Vec<(f32, f32, R)> = vec![];
    for (b, x, m) in &marks {
        match &m.kind {
            MarkKind::Dynamic(t) => {
                let gl = dyn_glyphs(t);
                let w = match &gl {
                    Some(g) => g.chars().map(|c| glyph(Font::Music, c).adv * 4.0 * sp).sum(),
                    None => text_width(text_font(d.font, true, true), t, 2.3 * sp),
                };
                let a = x + 0.6 * sp - w / 2.0 + m.dx * sp;
                row.push((a, a + w, R::Dyn(*b, m, gl.unwrap_or_default())));
            }
            MarkKind::Text(t, TextStyle::Expression) => row.push((x + m.dx * sp, x + m.dx * sp + { let f = s.style.set(Kind::Expression, &m.look); text_width(f.font, t, f.size * sp) }, R::Words(*b, m, t))),
            _ => {}
        }
    }
    // Words that begin on a dynamic stand to its right.
    for i in 0..row.len() {
        if let R::Words(..) = row[i].2 {
            let end = row.iter().filter(|q| matches!(q.2, R::Dyn(..)) && q.0 < row[i].1 && q.1 > row[i].0).map(|q| q.1).fold(f32::MIN, f32::max);
            if end > row[i].0 {
                let by = end + 0.6 * sp - row[i].0;
                row[i].0 += by;
                row[i].1 += by;
            }
        }
    }
    let solid: Vec<(f32, f32)> = row.iter().map(|r| (r.0, r.1)).collect();
    for x in mine.iter().filter(|x| matches!(x.kind, SpanKind::Cresc | SpanKind::Dim)) {
        let (mut a, mut b, st, en) = ends(x);
        for q in &solid {
            // Start after a dynamic, stop before the next one.
            if q.0 <= a + 1.5 * sp && q.1 > a {
                a = q.1 + 0.5 * sp;
            } else if q.0 > a && q.0 < b + 1.5 * sp {
                b = b.min(q.0 - 0.5 * sp);
            }
        }
        if b > a + 0.5 * sp {
            row.push((a, b, R::Hair(x, st, en)));
        }
    }
    let ys = d.row(&row.iter().map(|r| (r.0, r.1)).collect::<Vec<_>>(), sung, 0.7, if sung { 1.0 } else if d.paired { 1.7 } else { 1.2 });
    for ((a, b, r), y) in row.into_iter().zip(ys) {
        // `y` is the near edge of a row two spaces tall; `c` its centre line.
        let c = if sung { y - 0.8 * sp } else { y + 0.8 * sp };
        match r {
            R::Dyn(bar, m, g) => {
                let y = c + (0.55 + m.dy) * sp;
                if g.is_empty() {
                    if let MarkKind::Dynamic(t) = &m.kind {
                        d.text(text_font(d.font, true, true), t, 2.3 * sp, a, y, Some(el(bar, m)));
                    }
                }
                let mut x = a;
                for ch in g.chars() {
                    d.g(ch, x, y, 1.0, Some(el(bar, m)));
                    x += glyph(Font::Music, ch).adv * 4.0 * sp;
                }
            }
            R::Words(bar, m, t) => {
                let f = s.style.set(Kind::Expression, &m.look);
                d.text(f.font, t, f.size * sp, a, c + (0.55 * f.k + m.dy) * sp, Some(el(bar, m)));
            }
            R::Hair(x, st, en) => {
                let e = Some(Elem::Span { id: x.id });
                let c = c + x.dy * sp;
                let h = (0.15 * (b - a) / sp).clamp(0.45, 0.65) * sp;
                // A hairpin cut by a line break keeps a small opening.
                let (l, r) = if x.kind == SpanKind::Cresc { (if st { 0.0 } else { h * 0.4 }, h) } else { (h, if en { 0.0 } else { h * 0.4 }) };
                // From nothing, or down to nothing: a small ring at the point.
                let ring = |d: &mut D, x: f32, y: f32| {
                    let r = 0.32 * sp;
                    let k = 0.5523 * r;
                    for (u, v) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
                        d.push(Shape::Curve([[x + u * r, y], [x + u * r, y + v * k], [x + u * k, y + v * r], [x, y + v * r]], 0.14 * sp), e, true);
                    }
                    2.0 * r
                };
                let (p, q) = (c + if st { x.bend.a[1] } else { 0.0 } * sp, c + if en { x.bend.b[1] } else { 0.0 } * sp);
                let (mut a, mut b) = (a, b);
                if x.niente() && x.kind == SpanKind::Cresc && st {
                    a += ring(d, a + 0.32 * sp, p);
                }
                if x.niente() && x.kind == SpanKind::Dim && en {
                    b -= ring(d, b - 0.32 * sp, q);
                }
                d.line([a, p - l], [b, q - r], 0.14, e);
                d.line([a, p + l], [b, q + r], 0.14, e);
            }
        }
    }

    let peds: Vec<_> = mine.iter().filter(|x| x.kind == SpanKind::Pedal).map(|x| (*x, ends(x))).collect();
    let ys = d.row(&peds.iter().map(|p| (p.1 .0, p.1 .1)).collect::<Vec<_>>(), false, 0.6, 1.6);
    for ((x, (a, b, st, en)), y) in peds.into_iter().zip(ys) {
        let e = Elem::Span { id: x.id };
        let y = y + (1.9 + x.dy) * sp;
        let p = if st { d.g('\u{E650}', a, y, 1.0, Some(e))[2] + 0.3 * sp } else { a };
        if x.text == "star" {
            if en {
                d.g('\u{E655}', b - 1.2 * sp, y, 1.0, Some(e));
            }
        } else if b > p {
            d.line([p, y], [b, y], 0.14, Some(e));
            if en {
                d.line([b, y], [b, y - 1.0 * sp], 0.14, Some(e));
            }
        }
    }

    // Lyrics, one baseline per verse.
    if sung {
        // Verses keep the distance that the largest lyrics need.
        let mut k = s.style.plain_set(Kind::Lyrics).k;
        let mut words: Vec<(u8, f32, f32, &P, &Lyric)> = vec![];
        for p in ps {
            for l in &p.c.ev.lyrics {
                let f = s.style.set(Kind::Lyrics, &l.look);
                let w = text_width(f.font, &l.text, f.size * sp);
                k = k.max(f.k);
                words.push((l.verse, p.mid() - w / 2.0, p.mid() + w / 2.0, p, l));
            }
        }
        let low = words.iter().map(|w| d.below(w.1, w.2, 0.6, 1.4 * k)).fold(0.0, f32::max);
        for v in 0..4u8 {
            let line: Vec<_> = words.iter().filter(|w| w.0 == v).collect();
            let y = low + (1.6 + 2.5 * v as f32) * k * sp;
            for (i, (_, a, b, p, l)) in line.iter().enumerate() {
                let e = Elem::Lyric { staff: ix, bar: p.bar, voice: p.c.v, ev: p.c.ev.id, verse: v };
                let by = d.by(&p.c.ev.moved, &format!("lyric{v}"));
                let (b, y) = (b + by[0], y + by[1]);
                let f = s.style.set(Kind::Lyrics, &l.look);
                d.text(f.font, &l.text, f.size * sp, *a + by[0], y, Some(e));
                let next = line.get(i + 1);
                let to = next.map_or(bars.last().unwrap().x1, |n| n.1);
                if l.hyphen {
                    let gap = to - b;
                    let n = (gap / (8.0 * sp)).floor().max(1.0) as usize;
                    if gap > 0.3 * sp {
                        for k in 0..n {
                            let c = b + gap * (k as f32 + 0.5) / n as f32;
                            d.line([c - 0.35 * sp, y - 0.6 * sp], [c + 0.35 * sp, y - 0.6 * sp], 0.16, Some(e));
                        }
                    }
                } else {
                    // Extension line under the notes the word is held over.
                    let held = ps.iter().filter(|q| q.c.v == p.c.v && (q.bar, q.c.t) > (p.bar, p.c.t) && next.map_or(true, |n| (q.bar, q.c.t) < (n.3.bar, n.3.c.t)));
                    let end = held.take_while(|q| !q.c.ev.is_rest() && q.c.ev.lyrics.is_empty()).last();
                    if let Some(q) = end.filter(|q| q.x + q.w > b + sp) {
                        d.line([b + 0.2 * sp, y], [q.x + q.w, y], 0.13, Some(e));
                    }
                }
            }
        }
    }

    // The player picks up another instrument.
    if s.staves[..ix].iter().all(|q| q.hidden || q.player != s.staves[ix].player) {
        for sb in bars.iter() {
            if let Some(i) = &s.cell(ix, sb.bar).instr {
                let set = s.style.plain_set(Kind::Changes);
                let (f, size, t) = (set.font, set.size * sp, pretty(&format!("To {}", i.name)));
                let x = sb.start;
                let y = d.above(x, x + text_width(f, &t, size), 0.6, 1.0);
                let by = d.by(&s.cell(ix, sb.bar).moved, "change");
                d.text(f, &t, size, x + by[0], y + by[1], Some(Elem::Change { staff: ix, bar: sb.bar }));
            }
        }
    }
    // Above the staff: words, then diagrams, then chord names, then words in a box on top.
    for (b, x, m) in &marks {
        if let MarkKind::Text(t, st @ (TextStyle::Plain | TextStyle::Technique)) = &m.kind {
            let set = s.style.set(Kind::of(*st), &m.look);
            let (f, size) = (set.font, set.size * sp);
            let x = x + m.dx * sp;
            let y = d.above(x, x + text_width(f, t, size), 0.6, 1.0) + m.dy * sp;
            d.text(f, t, size, x, y, Some(el(*b, m)));
        }
    }
    // How a fretted instrument is tuned, over its first staff.
    let st = &s.staves[ix];
    if let Some(first) = bars.first().filter(|b| b.bar == 0 && s.staves[..ix].iter().all(|q| q.hidden || q.player != st.player)) {
        if let Some(line) = s.tab_of(ix).map(|t| s.tuning_line(t)).filter(|l| !l.is_empty()) {
            let set = s.style.plain_set(Kind::Technique);
            let (f, size, k) = (set.font, set.size * sp, 0.85);
            let ring = |n: u8| char::from_u32(0xE833 + n.min(9) as u32).unwrap();
            let wide = |p: &Piece| match p {
                Piece::Word(w) => text_width(f, w, size),
                Piece::Circle(n) => glyph(Font::Music, ring(*n)).adv * 4.0 * sp * k,
            };
            let e = Some(Elem::Tuning { staff: ix });
            let by = moved(&s.meta.moved, &format!("tuning{}", st.id));
            let x0 = first.start;
            let y = d.above(x0, x0 + line.iter().map(wide).sum::<f32>(), 0.9, 1.6) + by[1] * sp;
            let mut x = x0 + by[0] * sp;
            for p in &line {
                match p {
                    Piece::Word(w) => d.text(f, w, size, x, y, e),
                    Piece::Circle(n) => {
                        let bb = glyph(Font::Music, ring(*n)).bb;
                        // Centred on the small letters beside it.
                        d.g(ring(*n), x, y - 0.35 * size - (bb[1] + bb[3]) * 2.0 * sp * k, k, e)
                    }
                };
                x += wide(p);
            }
        }
    }
    let gr: Vec<_> = marks.iter().filter(|m| matches!(m.2.kind, MarkKind::Frets(_))).collect();
    let ys = d.row(&gr.iter().map(|g| (g.1 - 1.4 * sp, g.1 + 3.5 * sp)).collect::<Vec<_>>(), true, 0.7, 1.2);
    for ((b, x, m), y) in gr.into_iter().zip(ys) {
        if let MarkKind::Frets(fr) = &m.kind {
            d.frets(fr, x - 1.2 * sp + m.dx * sp, y + m.dy * sp, el(*b, m));
        }
    }
    let ch: Vec<_> = marks.iter().filter_map(|(b, x, m)| if let MarkKind::Chord(t) = &m.kind { Some((*b, *x, *m, t)) } else { None }).collect();
    let ys = d.row(&ch.iter().map(|c| (c.1, c.1 + chord_width(c.3, &s.style, &c.2.look) * sp)).collect::<Vec<_>>(), true, 0.7, 1.6);
    let floor = d.b.top.clone();
    let mut boxes: Vec<[f32; 4]> = vec![];
    for (b, x, m) in &marks {
        let MarkKind::Text(t, st @ (TextStyle::Boxed | TextStyle::Capsule)) = &m.kind else { continue };
        let capsule = *st == TextStyle::Capsule;
        let set = s.style.set(Kind::of(*st), &m.look);
        let (f, size) = (set.font, set.size * sp);
        let w = text_width(f, t, size);
        let pad = if capsule { 0.6 } else { 0.9 };
        // It stands over the chord names at its own beat. That height stays while it is moved
        // sideways, so nothing hops up and down under the pointer.
        let mut y = d.above(x + m.dx * sp, x + m.dx * sp + w, pad, 1.0);
        if s.style.avoid_collisions {
            for ((_, cx, cm, name), cy) in ch.iter().zip(&ys) {
                let r = d.chord_box(name, &cm.look, *cx, *cy);
                if r[0] < x + w + sp && r[2] > x - sp {
                    y = y.min(r[1] - (pad + 0.3) * sp);
                }
            }
        }
        let (x, y) = (x + m.dx * sp, y + m.dy * sp);
        let (from, clear) = (d.b.items.len(), (d.b.top.clone(), d.b.bot.clone(), d.b.ext));
        let draw = |d: &mut D, x: f32, y: f32| {
            let r = d.text(f, t, size, x, y, Some(el(*b, m)));
            if capsule {
                bracket(d, [x, y, x + w], size, el(*b, m));
            } else {
                frame(d, r, 0.4, el(*b, m));
            }
            d.b.items[from..].iter().fold(r, |a, i| [a[0].min(i.bb[0]), a[1].min(i.bb[1]), a[2].max(i.bb[2]), a[3].max(i.bb[3])])
        };
        let mut r = draw(d, x, y);
        if s.style.avoid_collisions && (m.dx != 0.0 || m.dy != 0.0) {
            // Whatever was moved by hand gives way: here the box, to chord names left in their place.
            let still: Vec<[f32; 4]> = ch.iter().zip(&ys).filter(|((_, _, m, _), _)| m.dx == 0.0 && m.dy == 0.0).map(|((_, x, m, t), y)| d.chord_box(t, &m.look, *x, *y)).collect();
            let by = beside(r, &still, &[], r[3], true, sp);
            if by != [0.0; 2] {
                d.b.items.truncate(from);
                (d.b.top, d.b.bot, d.b.ext) = clear;
                r = draw(d, x + by[0], y + by[1]);
            }
        }
        boxes.push(r);
    }
    let all: Vec<[f32; 4]> = ch.iter().zip(&ys).map(|((_, x, m, t), y)| d.chord_box(t, &m.look, x + m.dx * sp, y + m.dy * sp)).collect();
    for (i, ((b, x, m, t), y)) in ch.into_iter().zip(ys).enumerate() {
        let by = if s.style.avoid_collisions {
            let near: Vec<[f32; 4]> = all.iter().enumerate().filter(|o| o.0 != i && !meets(o.1, &all[i])).map(|o| *o.1).collect();
            let (a, z) = d.b.range(all[i][0], all[i][2]);
            let ground = floor[a..=z].iter().copied().fold(-0.6 * sp, f32::min) - 0.4 * sp;
            beside(all[i], &boxes, &near, ground, m.dx != 0.0 || m.dy != 0.0, sp)
        } else {
            [0.0; 2]
        };
        d.chord_symbol(t, &m.look, x + m.dx * sp + by[0], y + m.dy * sp + by[1], el(b, m));
    }
}
fn meets(a: &[f32; 4], b: &[f32; 4]) -> bool {
    a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1]
}
/// How far a chord name has to move so that it doesn't touch a box. Next to a box it stops at
/// the side it came from; it only goes over or under one when it was put there. `near` are the
/// other chord names, `ground` is the lowest its foot may go, `moved` says it was placed by hand.
fn beside(r: [f32; 4], boxes: &[[f32; 4]], near: &[[f32; 4]], ground: f32, moved: bool, sp: f32) -> [f32; 2] {
    let gap = 0.4 * sp;
    let wide: Vec<[f32; 4]> = boxes.iter().map(|b| [b[0] - gap, b[1] - gap, b[2] + gap, b[3] + gap]).collect();
    let hit: Vec<&[f32; 4]> = wide.iter().filter(|b| meets(&r, b)).collect();
    if hit.is_empty() {
        return [0.0; 2];
    }
    let at = |by: [f32; 2]| [r[0] + by[0], r[1] + by[1], r[2] + by[0], r[3] + by[1]];
    let free = |by: &[f32; 2]| wide.iter().chain(near).all(|o| !meets(&at(*by), o));
    let size = |by: &[f32; 2]| by[0].abs() + by[1].abs();
    let e = 0.01 * sp;
    let least = |v: Vec<[f32; 2]>| v.into_iter().filter(|by| free(by)).min_by(|a, b| size(a).total_cmp(&size(b)));
    let side = least(wide.iter().flat_map(|b| [[b[0] - r[2] - e, 0.0], [b[2] - r[0] + e, 0.0]]).collect());
    let over = least(wide.iter().map(|b| [0.0, b[1] - r[3] - e]).filter(|by| by[1] < 0.0).collect());
    let under = least(wide.iter().map(|b| [0.0, b[3] - r[1] + e]).filter(|by| by[1] > 0.0 && r[3] + by[1] <= ground.max(r[3])).collect());
    let above = hit.iter().all(|b| r[3] < (b[1] + b[3]) / 2.0);
    let below = hit.iter().all(|b| r[1] > (b[1] + b[3]) / 2.0);
    let first = if above { over } else if below { under } else { None };
    let side = side.filter(|by| moved || by[0].abs() < 3.0 * sp);
    first.or(side).or(under).or(over).unwrap_or([0.0; 2])
}
/// The rounded bracket over a jazz style: a heavy bar whose ends curve down beside the words.
/// `r` is the left edge, baseline and right edge of the text.
fn bracket(d: &mut D, r: [f32; 3], size: f32, e: Elem) {
    let sp = d.sp;
    let (top, bot) = (r[1] - 0.72 * size - 0.55 * sp, r[1] + 0.1 * size);
    let bend = 0.9 * sp;
    let (a, z) = (r[0] - 0.75 * sp, r[2] + 0.75 * sp);
    d.line([a + bend * 0.5, top], [z - bend * 0.5, top], 0.34, Some(e));
    for (x, s) in [(a, 1.0), (z, -1.0)] {
        // Thick at the bar, thin at the foot, like a pen stroke.
        let n = 14;
        let edge = |out: f32| -> Vec<[f32; 2]> {
            (0..=n)
                .map(|i| {
                    let u = i as f32 / n as f32;
                    let q = 1.0 - u;
                    let p = |a: f32, b: f32, c: f32, d: f32| q * q * q * a + 3.0 * q * q * u * b + 3.0 * q * u * u * c + u * u * u * d;
                    let half = (0.17 - 0.09 * u) * sp * out;
                    let (px, py) = (p(bend * 0.55, -0.02 * sp, -0.02 * sp, 0.3 * sp), p(top, top, (top + bot) / 2.0 + 0.3 * sp, bot));
                    // The outside faces up at the bar and sideways lower down.
                    let turn = (u * 2.5).min(1.0) * std::f32::consts::FRAC_PI_2;
                    [x + s * (px - half * turn.sin()), py - half * turn.cos()]
                })
                .collect()
        };
        let mut pts = edge(1.0);
        pts.extend(edge(-1.0).into_iter().rev());
        d.push(Shape::Poly(pts), Some(e), true);
    }
}
fn frame(d: &mut D, r: [f32; 4], pad: f32, e: Elem) {
    let p = pad * d.sp;
    let (a, b, c, z) = (r[0] - p, r[1] - p, r[2] + p, r[3] + p);
    for (u, v) in [([a, b], [c, b]), ([c, b], [c, z]), ([c, z], [a, z]), ([a, z], [a, b])] {
        d.line(u, v, 0.16, Some(e));
    }
}

/// Endings, tempo, rehearsal marks and jumps, which belong to everybody.
fn system_marks(d: &mut D, sys: &Sys, bars: &[&SysBar], ends: &dyn Fn(&Span) -> (f32, f32, bool, bool)) {
    let sp = d.sp;
    let s = d.s;
    for x in s.spans.iter().filter(|x| x.kind == SpanKind::Volta && x.b0 < sys.b1 && x.b1 >= sys.b0) {
        let e = Elem::Span { id: x.id };
        let find = |b: usize| bars.iter().find(|q| q.bar <= b && b < q.bar + q.n);
        let a = find(x.b0).map_or(bars[0].x0, |b| b.x0) + 0.3 * sp;
        let z = find(x.b1).map_or(sys.x1, |b| b.x1) - 0.3 * sp;
        let y = d.above(a, z, 2.4, 3.2) + x.dy * sp;
        d.line([a, y], [z, y], 0.16, Some(e));
        if x.b0 >= sys.b0 {
            d.line([a, y], [a, y + 2.0 * sp], 0.16, Some(e));
            let set = s.style.plain_set(Kind::Endings);
            d.text(set.font, &x.text, set.size * sp, a + 0.5 * sp, y + (0.3 + 1.5 * set.k) * sp, Some(e));
        }
        if x.b1 < sys.b1 && s.bars[x.b1].repeat_end > 0 {
            d.line([z, y], [z, y + 2.0 * sp], 0.16, Some(e));
        }
    }
    for x in s.spans.iter().filter(|x| matches!(x.kind, SpanKind::Rit | SpanKind::Accel) && x.b0 < sys.b1 && x.b1 >= sys.b0) {
        let e = Elem::Span { id: x.id };
        let (a, b, st, _) = ends(x);
        let y = d.above(a, b, 0.8, 1.8) + x.dy * sp;
        let word = if x.kind == SpanKind::Rit { "rit." } else { "accel." };
        let set = s.style.plain_set(Kind::Gradual);
        let r = if st { d.text(set.font, word, set.size * sp, a, y, Some(e))[2] } else { a };
        d.dashes(r + 0.8 * sp, b, y - 0.4 * sp, 0.0, e);
    }
    for b in bars {
        let bar = &s.bars[b.bar];
        for (i, j) in bar.jumps.iter().enumerate() {
            let e = Some(Elem::Jump { bar: b.bar, ix: i });
            let by = d.by(&bar.moved, &format!("jump{i}"));
            match j {
                Jump::Segno | Jump::Coda => {
                    let g = if *j == Jump::Segno { '\u{E047}' } else { '\u{E048}' };
                    let y = d.above(b.x0, b.x0 + 3.0 * sp, 0.8, 1.4);
                    d.g(g, b.x0 + 0.2 * sp + by[0], y + by[1], 1.0, e);
                }
                _ => {
                    let set = s.style.plain_set(Kind::Jumps);
                    let w = text_width(set.font, j.text(), set.size * sp);
                    let y = d.above(b.x1 - w, b.x1, 0.8, 1.4);
                    d.text(set.font, j.text(), set.size * sp, b.x1 - w + by[0], y + by[1], e);
                }
            }
        }
    }
    let mut row = vec![];
    for b in bars {
        for t in &s.bars[b.bar].tempos {
            let x = if t.tick == 0 { b.start - 0.4 * sp } else { b.x_at(t.tick) };
            let set = s.style.set(Kind::Tempo, &t.look);
            let mut w = text_width(set.font, &t.text, set.size * sp);
            if t.show_bpm {
                w += 6.0 * sp * set.k;
            }
            if t.capsule {
                w += 2.6 * sp;
            }
            row.push((b.bar, x + t.dx * sp, w, t));
        }
    }
    let ys = d.row(&row.iter().map(|r| (r.1, r.1 + r.2)).collect::<Vec<_>>(), true, 0.9, 1.8);
    for ((bar, x, _, t), y) in row.into_iter().zip(ys) {
        let e = Some(Elem::Tempo { bar, id: t.id });
        let y = y + t.dy * sp;
        let set = s.style.set(Kind::Tempo, &t.look);
        let size = set.size * sp;
        let mut x = x;
        if !t.text.is_empty() {
            let w = text_width(set.font, &t.text, size);
            if t.capsule {
                x += 0.8 * sp;
                bracket(d, [x, y, x + w], size, Elem::Tempo { bar, id: t.id });
            }
            x = d.text(set.font, &t.text, size, x, y, e)[2] + if t.capsule { 1.7 } else { 0.8 } * sp;
        }
        if t.show_bpm {
            let g = match t.beat.base {
                0 => '\u{ECA2}',
                1 => '\u{ECA3}',
                2 => '\u{ECA5}',
                3 => '\u{ECA7}',
                _ => '\u{ECA9}',
            };
            x = d.g(g, x, y, 0.62 * set.k, e)[2] + 0.25 * sp;
            if t.beat.dots > 0 {
                x = d.g('\u{ECB7}', x, y, 0.62 * set.k, e)[2] + 0.2 * sp;
            }
            let n = if t.bpm.fract() == 0.0 { format!("{}", t.bpm as i32) } else { format!("{:.1}", t.bpm) };
            // The number stays light beside a heavy tempo word.
            let light = s.style.set(Kind::Tempo, &Look { bold: Some(false), ..t.look.clone() });
            d.text(light.font, &format!(" = {n}"), size * 0.92, x, y, e);
        }
    }
    for b in bars {
        if let Some(r) = &s.bars[b.bar].rehearsal {
            let set = s.style.set(Kind::Rehearsal, &r.look);
            let size = set.size * sp;
            let w = text_width(set.font, &r.text, size);
            let x = b.x0 + (0.4 + r.dx) * sp;
            let y = d.above(x - 0.6 * sp, x + w + 0.6 * sp, 1.3, 2.0) + r.dy * sp;
            let e = Elem::Rehearsal { bar: b.bar };
            let bb = d.text(set.font, &r.text, size, x, y, Some(e));
            frame(d, bb, 0.5, e);
        }
    }
}

/// Tablature on its own shows its rhythm: stems and beams below the staff, or above it for the
/// upper of two voices.
fn tab_rhythm(d: &mut D, ix: usize, ps: &[P]) {
    let sp = d.sp;
    let sounds = |p: &P| !p.c.ev.is_rest() && p.c.ev.dur.base >= 1 && !matches!(p.c.ev.slash, Slash::Time | Slash::Kick);
    let mut done = vec![false; ps.len()];
    for i in 0..ps.len() {
        if done[i] || !sounds(&ps[i]) {
            continue;
        }
        let c = ps[i].c;
        let ids: Vec<usize> = match c.beam {
            Some(g) => (i..ps.len()).filter(|&j| ps[j].bar == ps[i].bar && ps[j].c.beam == Some(g) && sounds(&ps[j])).collect(),
            None => vec![i],
        };
        ids.iter().for_each(|&j| done[j] = true);
        let up = c.v % 2 == 0 && ps.iter().any(|q| q.bar == ps[i].bar && q.c.v % 2 == 1);
        let (y, sign) = if up { (-0.8 * sp, -1.0) } else { (d.b.height + 0.8 * sp, 1.0) };
        let end = y + sign * if c.ev.dur.base == 1 { 1.2 } else { 2.6 } * sp;
        let x = |j: usize| ps[j].x + 0.6 * sp;
        let elem = |j: usize| Some(Elem::Note { staff: ix, bar: ps[j].bar, voice: ps[j].c.v, ev: ps[j].c.ev.id, n: 0 });
        for &j in &ids {
            let ev = ps[j].c.ev;
            d.ink = ev.color.map_or(Ink::Ink, Ink::Rgb);
            d.line([x(j), y], [x(j), end], 0.12, elem(j));
            for k in 0..ev.dur.dots {
                d.g('\u{E1E7}', x(j) + (0.4 + 0.5 * k as f32) * sp, y + sign * 0.4 * sp, 1.0, elem(j));
            }
        }
        d.ink = Ink::Ink;
        if ids.len() == 1 {
            if c.ev.dur.base >= 3 {
                let g = char::from_u32((0xE240 + !up as i32 + (c.ev.dur.base as i32 - 3) * 2) as u32).unwrap();
                d.g(g, x(i) - 0.06 * sp, end, 0.75, elem(i));
            }
            continue;
        }
        let levels = |k: usize| ps[ids[k]].c.ev.dur.base - 2;
        for lv in 0..(0..ids.len()).map(levels).max().unwrap_or(0) {
            let b = end - sign * lv as f32 * 0.65 * sp;
            let mut k = 0;
            while k < ids.len() {
                if levels(k) <= lv {
                    k += 1;
                    continue;
                }
                let mut z = k;
                while z + 1 < ids.len() && levels(z + 1) > lv && !(lv > 0 && ps[ids[z + 1]].c.ev.sub) {
                    z += 1;
                }
                let (mut x0, mut x1) = (x(ids[k]) - 0.06 * sp, x(ids[z]) + 0.06 * sp);
                if z == k {
                    if k > 0 { x0 = x1 - 0.9 * sp } else { x1 = x0 + 0.9 * sp }
                }
                let t = b - sign * 0.4 * sp;
                d.push(Shape::Poly(vec![[x0, b], [x1, b], [x1, t], [x0, t]]), elem(ids[k]), true);
                k = z + 1;
            }
        }
    }
}
fn tab_notes(d: &mut D, ix: usize, ps: &[P], tuning: &[u8], linked: bool) {
    let sp = d.sp;
    let f = text_font("PT Sans", true, false);
    let mut held: Vec<(usize, i32)> = vec![];
    for p in ps {
        let c = p.c;
        d.ink = Ink::Ink;
        if c.ev.is_rest() {
            held.retain(|h| h.0 != c.v);
            continue;
        }
        let frets = tab_frets(&c.ev.notes, tuning);
        let was: Vec<i32> = held.iter().filter(|h| h.0 == c.v).map(|h| h.1).collect();
        held.retain(|h| h.0 != c.v);
        for &(n, string, fret) in &frets {
            let note = &c.ev.notes[n];
            let y = string as f32 * sp * d.gap;
            let e = Some(Elem::Note { staff: ix, bar: p.bar, voice: c.v, ev: c.ev.id, n });
            // A held note is only shown again where the bar starts.
            let tied = was.contains(&note.pitch.tone());
            if note.tie {
                held.push((c.v, note.pitch.tone()));
            }
            if tied && c.t != 0 {
                continue;
            }
            if c.ev.slash != Slash::No {
                // Rhythm notation looks the same here as on a staff; kicks belong to drums.
                if let (true, Some(g)) = (n == 0 && c.ev.slash != Slash::Kick, event_head(c.ev)) {
                    d.ink = Ink::Paper;
                    let (a, z, m) = (p.x - 0.2 * sp, p.x + p.w + 0.2 * sp, d.mid * sp);
                    d.push(Shape::Poly(vec![[a, m - 0.1 * sp], [z, m - 0.1 * sp], [z, m + 0.1 * sp], [a, m + 0.1 * sp]]), None, false);
                    d.ink = c.ev.color.map_or(Ink::Ink, Ink::Rgb);
                    d.g(g, p.x, m, 1.0, e);
                }
                continue;
            }
            let t = fret_text(note, fret, tied);
            let size = 1.75 * sp;
            let w = text_width(f, &t, size);
            let x = p.x + 0.6 * sp - w / 2.0;
            d.ink = Ink::Paper;
            d.push(Shape::Poly(vec![[x - 0.15 * sp, y - 0.4 * sp], [x + w + 0.15 * sp, y - 0.4 * sp], [x + w + 0.15 * sp, y + 0.4 * sp], [x - 0.15 * sp, y + 0.4 * sp]]), None, false);
            d.ink = c.ev.color.map_or(Ink::Ink, Ink::Rgb);
            d.text(f, &t, size, x, y + 0.62 * sp, e);
        }
    }
    if !linked {
        tab_rhythm(d, ix, ps);
    }
    d.ink = Ink::Ink;
}

// ---------------------------------------------------------------- around the staves

/// Lines, brackets, names and barlines of a placed system.
pub fn system_frame(s: &Score, v: &View, sys: &Sys, sp: f32, first: bool, out: &mut Vec<Item>) {
    let mut line = |a: [f32; 2], b: [f32; 2], w: f32, e: Option<Elem>| out.push(Item::new(Shape::Line { a, b, w: w * sp }, e));
    let st = &sys.staves;
    let is = |r: usize| &s.staves[st[r].ix];
    let main: Vec<usize> = (0..st.len()).filter(|&r| is(r).ossia.is_none()).collect();
    let bw = s.style.barline_w;
    if main.len() > 1 {
        let (a, b) = (&st[main[0]], &st[*main.last().unwrap()]);
        line([sys.x0, a.y], [sys.x0, b.y + b.height()], bw, None);
    }
    // Which staves share a barline.
    let fam = |r: usize| s.player_of(st[r].ix).family.as_str();
    let mut groups: Vec<Vec<usize>> = vec![];
    for &r in &main {
        let join = groups.last().and_then(|g| g.last()).map_or(false, |&q| is(q).player == is(r).player || (fam(q) == fam(r) && matches!(fam(r), "Woodwind" | "Brass" | "Strings" | "Tuned percussion")));
        if join {
            groups.last_mut().unwrap().push(r);
        } else {
            groups.push(vec![r]);
        }
    }
    let mut spans: Vec<(f32, f32, Vec<usize>, (usize, usize))> = groups.iter().map(|g| (st[g[0]].y, st[*g.last().unwrap()].y + st[*g.last().unwrap()].height(), g.clone(), (sys.b0, sys.b1))).collect();
    for r in 0..st.len() {
        if let Some(o) = is(r).ossia {
            spans.push((st[r].y, st[r].y + st[r].height(), vec![r], o));
        }
    }
    for sb in &sys.bars {
        let b = sb.bar + sb.n - 1;
        let bar = &s.bars[b];
        let x = sb.x1;
        let e = Some(Elem::Barline { bar: b });
        for (y0, y1, g, range) in &spans {
            if sb.bar < range.0 || sb.bar >= range.1 {
                continue;
            }
            let (y0, y1) = if y1 - y0 < 0.1 { (y0 - sp, y1 + sp) } else { (*y0, *y1) };
            let thick = 0.5;
            let open = Some(Elem::Repeat { bar: sb.bar });
            let mut dots = |x: f32, e: Option<Elem>| {
                for &r in g {
                    let m = st[r].y + st[r].height() / 2.0;
                    for dy in [-0.5, 0.5] {
                        out.push(Item::new(Shape::Glyph { c: '\u{E044}', size: 4.0 * st[r].sp, x: x - 0.2 * st[r].sp, y: m + dy * st[r].sp }, e));
                    }
                }
            };
            if bar.repeat_end > 0 {
                dots(x - 1.5 * sp, e);
            }
            if s.bars[sb.bar].repeat_start {
                let at = if sb.bar == sys.b0 { sb.start - 1.6 * sp } else { sb.x0 };
                dots(at + 1.4 * sp, open);
            }
            let mut line = |a: [f32; 2], b: [f32; 2], w: f32, e: Option<Elem>| out.push(Item::new(Shape::Line { a, b, w: w * sp }, e));
            if s.bars[sb.bar].repeat_start {
                let at = if sb.bar == sys.b0 { sb.start - 1.6 * sp } else { sb.x0 };
                line([at + thick / 2.0 * sp, y0], [at + thick / 2.0 * sp, y1], thick, open);
                line([at + 0.95 * sp, y0], [at + 0.95 * sp, y1], bw, open);
            }
            let mut line = |a, b, w| line(a, b, w, e);
            match bar.barline {
                _ if bar.repeat_end > 0 => {
                    line([x - thick / 2.0 * sp, y0], [x - thick / 2.0 * sp, y1], thick);
                    line([x - 0.95 * sp, y0], [x - 0.95 * sp, y1], bw);
                }
                Barline::Normal => line([x, y0], [x, y1], bw),
                Barline::Double => {
                    line([x, y0], [x, y1], bw);
                    line([x - 0.55 * sp, y0], [x - 0.55 * sp, y1], bw);
                }
                Barline::Final => {
                    line([x - thick / 2.0 * sp, y0], [x - thick / 2.0 * sp, y1], thick);
                    line([x - 0.95 * sp, y0], [x - 0.95 * sp, y1], bw);
                }
                Barline::Dashed => {
                    let mut y = y0;
                    while y < y1 {
                        line([x, y], [x, (y + 0.5 * sp).min(y1)], bw);
                        y += sp;
                    }
                }
                Barline::Tick => line([x, y0 - 0.5 * sp], [x, y0 + 0.5 * sp], bw),
                Barline::Short => {
                    for &r in g {
                        let m = st[r].y + st[r].height() / 2.0;
                        line([x, m - sp], [x, m + sp], bw);
                    }
                }
                Barline::Invisible => {}
            }
        }
        // Invisible barlines can still be clicked.
        if bar.barline == Barline::Invisible {
            let mut it = Item::new(Shape::Line { a: [x, st[0].y], b: [x, st[0].y + st[0].height()], w: 0.01 }, e);
            it.ink = Ink::Paper;
            out.push(it);
        }
    }
    // Brackets for families, braces for players with several staves.
    for g in &groups {
        let (a, b) = (&st[g[0]], &st[*g.last().unwrap()]);
        let (y0, y1) = (a.y, b.y + b.height());
        let players = g.iter().map(|&r| is(r).player).collect::<std::collections::BTreeSet<_>>().len();
        if g.len() > 1 && players == 1 && !g.iter().any(|&r| is(r).kind == StaffKind::Tab) {
            let h = y1 - y0;
            let x = sys.x0 - 0.35 * sp;
            // A brace from two mirrored curves, stretched to any height.
            let m = (y0 + y1) / 2.0;
            let w = (h * 0.035).clamp(0.9 * sp, 1.5 * sp);
            for (p, q) in [(y0, m), (y1, m)] {
                let t = q - p;
                out.push(Item::new(Shape::Curve([[x, p], [x - w * 1.5, p + t * 0.35], [x + w * 0.35, p + t * 0.7], [x - w, q]], 0.42 * sp), None));
            }
        } else if players > 1 {
            let x = sys.x0 - 0.75 * sp;
            out.push(Item::new(Shape::Line { a: [x, y0 - 0.3 * sp], b: [x, y1 + 0.3 * sp], w: 0.45 * sp }, None));
            out.push(Item::new(Shape::Glyph { c: '\u{E003}', size: 4.0 * sp, x: x - 0.225 * sp, y: y0 - 0.3 * sp }, None));
            out.push(Item::new(Shape::Glyph { c: '\u{E004}', size: 4.0 * sp, x: x - 0.225 * sp, y: y1 + 0.3 * sp }, None));
        }
    }
    // Names.
    let mode = if first { v.setup.names_first } else { v.setup.names_next };
    let nf = s.style.plain_set(Kind::Names);
    if mode != Names::None {
        let mut done: Vec<Id> = vec![];
        for &r in &main {
            let id = is(r).player;
            if done.contains(&id) {
                continue;
            }
            done.push(id);
            let of: Vec<usize> = main.iter().copied().filter(|&q| is(q).player == id).collect();
            let p = s.instr_at(st[r].ix, sys.b0);
            let t = pretty(if mode == Names::Full { &p.name } else { &p.abbr });
            let size = nf.size * sp;
            let (a, b) = (&st[of[0]], &st[*of.last().unwrap()]);
            let y = (a.y + b.y + b.height()) / 2.0 + size * 0.3;
            let x = sys.x0 - 2.2 * sp - text_width(nf.font, &t, size);
            let by = moved(&s.meta.moved, &format!("name{}", is(r).id));
            out.push(Item::new(Shape::Text { font: nf.font, s: t, size, x: x + by[0] * sp, y: y + by[1] * sp }, Some(Elem::Name { staff: st[r].ix })));
        }
    }
    if s.style.bar_numbers && sys.b0 > 0 && !st.is_empty() {
        let t = bar_number(s, sys.b0);
        let set = s.style.plain_set(Kind::Numbers);
        let (f, size) = (set.font, set.size * sp);
        // A rehearsal mark takes the corner; the number moves out to its left.
        let x = sys.x0 - if s.bars[sys.b0].rehearsal.is_some() { text_width(f, &t, size) + 0.8 * sp } else { 0.0 };
        let by = moved(&s.bars[sys.b0].moved, "number");
        out.push(Item::new(Shape::Text { font: f, s: t, size, x: x + by[0] * sp, y: st[main.first().copied().unwrap_or(0)].y + (by[1] - 1.9) * sp }, Some(Elem::Number { bar: sys.b0 })));
    }
}
/// Printed bar number; a pickup bar is not counted.
pub fn bar_number(s: &Score, b: usize) -> String {
    let pickup = s.bars[0].len.map_or(false, |l| l < s.time_at(0).ticks());
    (b + !pickup as usize).to_string()
}

/// Heights of the title, the subtitle and the line with the names.
fn title_rows(s: &Score) -> [f32; 3] {
    let t = s.style.title_pt * PT;
    let m = &s.meta;
    let k = |k: Kind, text: &str| if text.is_empty() { 0.0 } else { s.style.plain_set(k).k };
    [t * 1.25 * k(Kind::Title, &m.title), t * 0.75 * k(Kind::Subtitle, &m.subtitle), t * 0.75 * k(Kind::Composer, &m.composer).max(k(Kind::Lyricist, &m.lyricist))]
}
pub fn title_height(s: &Score, v: &View) -> f32 {
    let t = s.style.title_pt * PT;
    let mut h = title_rows(s).iter().sum();
    if h == 0.0 && !v.part.is_empty() {
        h = t * 0.6;
    }
    h + if h > 0.0 { 3.0 } else { 0.0 }
}
/// Title block, page numbers and footer.
pub fn page_furniture(s: &Score, v: &View, pg: &mut Page, n: usize) {
    let m = &s.meta;
    let su = &v.setup;
    let (l, r) = (su.margins[3], pg.w - su.margins[1]);
    let mid = (l + r) / 2.0;
    let [h0, h1, h2] = title_rows(s);
    let set = |k| s.style.plain_set(k);
    let pages = set(Kind::Pages);
    let sp = su.staff_mm / 4.0;
    let mut put = |f: Font, s: &str, size: f32, ax: f32, x: f32, y: f32, e: Option<Elem>| {
        if !s.is_empty() {
            let by = if let Some(Elem::Meta(i)) = e { moved(&m.moved, &i.to_string()) } else { [0.0; 2] };
            let (x, y) = (x - text_width(f, s, size) * ax + by[0] * sp, y + by[1] * sp);
            pg.items.push(Item::new(Shape::Text { font: f, s: s.into(), size, x, y }, e));
        }
    };
    if n == 0 {
        let mut y = su.margins[0];
        put(pages.font, &pretty(&v.part), 3.9 * pages.k, 0.0, l, y + 2.0, None);
        if !m.title.is_empty() {
            put(set(Kind::Title).font, &m.title, set(Kind::Title).size, 0.5, mid, y + h0 * 0.68, Some(Elem::Meta(0)));
            y += h0;
        }
        if !m.subtitle.is_empty() {
            put(set(Kind::Subtitle).font, &m.subtitle, set(Kind::Subtitle).size, 0.5, mid, y + h1 * 0.4 / 0.75, Some(Elem::Meta(1)));
            y += h1;
        }
        y += h2 * 0.5 / 0.75;
        put(set(Kind::Lyricist).font, &m.lyricist, set(Kind::Lyricist).size, 0.0, l, y, Some(Elem::Meta(3)));
        put(set(Kind::Composer).font, &m.composer, set(Kind::Composer).size, 1.0, r, y, Some(Elem::Meta(2)));
        put(set(Kind::Copyright).font, &m.copyright, set(Kind::Copyright).size, 0.5, mid, pg.h - su.margins[2] + 1.0, Some(Elem::Meta(4)));
    } else {
        let num = (n + 1).to_string();
        // Outer corners, as in a bound copy.
        let even = (n + 1) % 2 == 0;
        put(pages.font, &num, pages.size, if even { 0.0 } else { 1.0 }, if even { l } else { r }, su.margins[0] - 3.0, None);
        let head = if v.part.is_empty() { m.title.clone() } else { format!("{} – {}", m.title, pretty(&v.part)) };
        // The heading is in italics unless something else was chosen.
        let italic = s.style.fonts.get(Kind::Pages.about().key).and_then(|l| l.italic).unwrap_or(true);
        put(s.style.set(Kind::Pages, &Look { italic: Some(italic), ..Default::default() }).font, &head, 3.0 * pages.k, 0.5, mid, su.margins[0] - 3.0, None);
    }
}
