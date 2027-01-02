//! From score to pages: work out stems, beams and accidentals, space the bars, break them into
//! systems and pages, then hand every staff to `staffdraw`. Lengths are in staff spaces until
//! a system is placed, and in millimetres afterwards.

use crate::draw::*;
use crate::model::*;
use crate::texts::*;
use crate::staffdraw::{self, Buf};
use std::collections::HashMap;

/// What to lay out: the full score, or one part.
#[derive(Clone)]
pub struct View {
    pub staves: Vec<usize>,
    pub setup: PageSetup,
    /// One endless system for the scrolling view.
    pub strip: bool,
    /// Part name, empty for the full score.
    pub part: String,
}
impl View {
    pub fn full(s: &Score) -> View {
        View { staves: shown(s, (0..s.staves.len()).collect()), setup: s.setup.clone(), strip: false, part: String::new() }
    }
    pub fn part(s: &Score, p: &Part) -> View {
        View { staves: shown(s, s.staves_of(&p.players)), setup: p.setup.clone(), strip: false, part: p.name.clone() }
    }
}

/// Without the hidden staves, unless there is nothing else.
fn shown(s: &Score, v: Vec<usize>) -> Vec<usize> {
    let seen: Vec<usize> = v.iter().copied().filter(|i| !s.staves[*i].hidden).collect();
    if seen.is_empty() { v } else { seen }
}

#[derive(Default)]
pub struct Layout {
    pub pages: Vec<Page>,
    /// Staff space in mm at normal size.
    pub sp: f32,
}
pub struct Page {
    pub w: f32,
    pub h: f32,
    pub items: Vec<Item>,
    pub systems: Vec<Sys>,
    pub hash: u64,
}
pub struct Sys {
    pub b0: usize,
    pub b1: usize,
    pub x0: f32,
    pub x1: f32,
    pub staves: Vec<SysStaff>,
    pub bars: Vec<SysBar>,
}
#[derive(Clone, Copy)]
pub struct SysStaff {
    pub ix: usize,
    /// Top line, in mm.
    pub y: f32,
    pub sp: f32,
    pub lines: u8,
    /// From line to line, in staff spaces.
    pub gap: f32,
}
impl SysStaff {
    pub fn height(&self) -> f32 {
        (self.lines.max(1) - 1) as f32 * self.sp * self.gap
    }
}
/// The strings of tablature lie further apart than the lines of a staff, so that the numbers of a
/// chord don't touch.
pub fn line_gap(k: StaffKind) -> f32 {
    if k == StaffKind::Tab { 1.4 } else { 1.0 }
}
#[derive(Clone)]
pub struct SysBar {
    pub bar: usize,
    /// More than one for a multi-bar rest.
    pub n: usize,
    pub x0: f32,
    pub x1: f32,
    /// Where notes may start.
    pub start: f32,
    pub cols: Vec<(Tick, f32)>,
    pub len: Tick,
    /// The part of its width that follows the bar's stretch, in mm.
    pub flex: f32,
}
impl SysBar {
    pub fn x_at(&self, t: Tick) -> f32 {
        let mut prev = (0, self.start);
        for &(ct, cx) in &self.cols {
            if ct == t {
                return cx;
            }
            if ct > t {
                return prev.1 + (cx - prev.1) * (t - prev.0) as f32 / (ct - prev.0).max(1) as f32;
            }
            prev = (ct, cx);
        }
        prev.1 + (self.x1 - prev.1) * (t - prev.0) as f32 / (self.len - prev.0).max(1) as f32
    }
    pub fn tick_at(&self, x: f32) -> Tick {
        let mut prev = (0, self.start);
        for &(ct, cx) in &self.cols {
            if cx > x {
                let f = ((x - prev.1) / (cx - prev.1).max(0.01)).clamp(0.0, 1.0);
                return prev.0 + ((ct - prev.0) as f32 * f) as Tick;
            }
            prev = (ct, cx);
        }
        let f = ((x - prev.1) / (self.x1 - prev.1).max(0.01)).clamp(0.0, 0.999);
        prev.0 + ((self.len - prev.0) as f32 * f) as Tick
    }
}
impl Layout {
    /// Page, system and bar holding a position.
    pub fn find(&self, bar: usize) -> Option<(usize, &Sys, &SysBar)> {
        self.pages.iter().enumerate().find_map(|(p, pg)| {
            let s = pg.systems.iter().find(|s| s.b0 <= bar && bar < s.b1)?;
            Some((p, s, s.bars.iter().find(|b| b.bar <= bar && bar < b.bar + b.n)?))
        })
    }
}

// ---------------------------------------------------------------- one staff, analysed

pub struct HeadL {
    /// Half-spaces above the middle of the staff.
    pub pos: i32,
    pub n: usize,
    /// Accidental: alteration and whether it is bracketed.
    pub acc: Option<(Alt, bool)>,
    pub acc_x: f32,
    pub x: f32,
    /// Another head than the note's own.
    pub head: Option<Head>,
    /// Where an artificial harmonic sounds: place and accidental, in brackets.
    pub sounds: Option<(i32, Option<Alt>)>,
}
/// The open diamond where a stopped string is touched. Stands for a second head of the same note.
pub const TOUCH: Head = Head::Headless;
/// A chord or rest ready to be placed.
pub struct Ch<'a> {
    pub v: usize,
    pub t: Tick,
    pub ev: &'a Event,
    /// Low to high.
    pub heads: Vec<HeadL>,
    pub up: bool,
    /// Several voices share this bar.
    pub multi: bool,
    pub left: f32,
    pub right: f32,
    pub k: f32,
    /// Beam group within the bar.
    pub beam: Option<usize>,
    /// Sideways shift, in spaces, when voices collide.
    pub nudge: f32,
    /// A barré begins here.
    pub barre: bool,
    /// How far in front of the note the left hand, the right hand and the bracket of a barré stand;
    /// 0 when there is none.
    pub hands: [f32; 3],
    /// What they take up together.
    pub hands_w: f32,
}
impl Ch<'_> {
    /// With several voices, whether this one keeps its marks above.
    pub fn high(&self) -> bool {
        self.v % 2 == 0 || self.ev.slash == Slash::Kick
    }
}
pub struct StaffBar<'a> {
    pub chords: Vec<Ch<'a>>,
    pub clef: Clef,
    pub key: i8,
}

pub fn acc_char(a: i8) -> char {
    match a {
        -2 => '\u{E264}',
        -1 => '\u{E260}',
        0 => '\u{E261}',
        1 => '\u{E262}',
        _ => '\u{E263}',
    }
}
/// The sign for any distance from the plain note. Quarter tones have signs of their own, or
/// arrows; whatever lies between gets the nearest ordinary sign with one arrow, or two from a
/// sixth of a tone on.
pub fn sign(a: Alt, st: &Style) -> char {
    let i = (a.half.clamp(-2, 2) + 2) as u32;
    if a.cents == 0 {
        return acc_char(a.half);
    }
    let own = match a.total() {
        -150 => Some(['\u{E281}', '\u{E271}']),
        -50 => Some(['\u{E280}', '\u{E273}']),
        50 => Some(['\u{E282}', '\u{E272}']),
        150 => Some(['\u{E283}', '\u{E274}']),
        _ => None,
    };
    if let Some(c) = own {
        return c[st.quarter_arrows as usize];
    }
    let row = match (a.cents > 0, a.cents.unsigned_abs() > 29) {
        (false, false) => 0xE2C0,
        (true, false) => 0xE2C5,
        (false, true) => 0xE2CA,
        (true, true) => 0xE2CF,
    };
    char::from_u32(row + i).unwrap()
}
/// What is written over a note whose sign that can't say the whole distance.
pub fn small_print(a: Alt, st: &Style) -> Option<String> {
    (st.cents && a.cents != 0 && a.cents.unsigned_abs() != 50).then(|| format!("{:+}", a.cents).replace('-', "\u{2212}"))
}
/// Glyph width in staff spaces.
pub fn gw(c: char) -> f32 {
    glyph(Font::Music, c).bb[2] * 4.0
}
pub fn head_char(h: Head, base: i8) -> Option<char> {
    let i = if base < 0 { 0 } else { base.min(2) as usize + 1 };
    let row: [u32; 4] = match h {
        Head::Normal => [0xE0A0, 0xE0A2, 0xE0A3, 0xE0A4],
        Head::Cross => [0xE0A6, 0xE0A7, 0xE0A8, 0xE0A9],
        Head::Diamond => [0xE0D7, 0xE0D8, 0xE0D9, 0xE0DB],
        Head::Slash => [0xE10A, 0xE104, 0xE104, 0xE101],
        Head::Triangle => [0xE0BA, 0xE0BB, 0xE0BC, 0xE0BE],
        Head::CircleX => [0xE0B0, 0xE0B1, 0xE0B2, 0xE0B3],
        Head::Headless => return None,
        Head::TriangleDown => [0xE0C3, 0xE0C4, 0xE0C5, 0xE0C7],
        Head::Square => [0xE0A1, 0xE0B8, 0xE0B8, 0xE0B9],
        Head::Plus => [0xE0AC, 0xE0AD, 0xE0AE, 0xE0AF],
        Head::Moon => [0xE0CA, 0xE0CA, 0xE0CA, 0xE0CB],
        Head::Circled => [0xE0E7, 0xE0E6, 0xE0E5, 0xE0E4],
        Head::ArrowUp => [0xE0ED, 0xE0EE, 0xE0EF, 0xE0F0],
        Head::ArrowDown => [0xE0F1, 0xE0F2, 0xE0F3, 0xE0F4],
        // Drawn as one block; this is how wide it is.
        Head::Cluster | Head::ClusterWhite | Head::ClusterBlack => [0xE0A2, 0xE0A2, 0xE0A3, 0xE0A4],
    };
    char::from_u32(row[i])
}

/// Boundaries of beam groups for a metre.
fn beam_bounds(ts: TimeSig) -> Vec<Tick> {
    let u = 4 * Q / ts.den as i64;
    let g: Vec<i64> = match (ts.num, ts.den) {
        (3, 8) => vec![3],
        (5, 8) => vec![3, 2],
        (7, 8) => vec![2, 2, 3],
        (n, d) if n % 3 == 0 && d >= 8 => vec![3; n as usize / 3],
        (n, d) if d >= 8 => {
            let mut v = vec![2; n as usize / 2];
            if n % 2 == 1 {
                v.push(1);
            }
            v
        }
        (n, _) => vec![1; n as usize],
    };
    g.iter()
        .scan(0, |a, x| {
            *a += x * u;
            Some(*a)
        })
        .collect()
}

fn beam_groups(chords: &mut [Ch], ts: TimeSig) {
    let bounds = beam_bounds(ts);
    let mut group = 0;
    for v in 0..4 {
        let ix: Vec<usize> = (0..chords.len()).filter(|&i| chords[i].v == v).collect();
        // In 4/4 and 2/4, plain eighths are beamed across two beats.
        let halves = ts.den == 4 && ts.num % 2 == 0;
        let plain = |a: Tick| ix.iter().filter(|&&i| chords[i].t >= a && chords[i].t < a + 2 * Q).all(|&i| chords[i].ev.dur.base == 3 && chords[i].ev.dur.dots == 0 && chords[i].ev.tup.is_none() || chords[i].ev.dur.base < 3);
        let bucket = |t: Tick| {
            let h = t / (2 * Q) * 2 * Q;
            if halves && plain(h) {
                (h, 0)
            } else {
                (bounds.iter().filter(|b| **b <= t).count() as i64, 1)
            }
        };
        let mut runs: Vec<Vec<usize>> = vec![];
        let mut last: Option<(i64, i32)> = None;
        for &i in &ix {
            let e = chords[i].ev;
            if e.is_rest() || e.dur.base < 3 || e.beam == BeamMode::None || e.slash == Slash::Time {
                last = None;
                continue;
            }
            let b = bucket(chords[i].t);
            let joins = last.is_some() && e.beam != BeamMode::Break && (last == Some(b) || matches!(e.beam, BeamMode::Join | BeamMode::End));
            if joins {
                runs.last_mut().unwrap().push(i);
            } else {
                runs.push(vec![i]);
            }
            last = if e.beam == BeamMode::End { None } else { Some(b) };
        }
        for r in runs.into_iter().filter(|r| r.len() > 1) {
            // The whole group takes the direction of the note furthest from the middle.
            let forced = r.iter().find_map(|&i| Some(chords[i].ev.stem).filter(|s| *s != 0));
            let up = match forced {
                Some(s) => s > 0,
                None if chords[r[0]].ev.slash == Slash::Kick => true,
                None if chords[r[0]].ev.slash == Slash::Rhythm => chords[r[0]].up,
                None if chords[r[0]].multi => v % 2 == 0,
                None => {
                    let hi = r.iter().map(|&i| chords[i].heads.last().unwrap().pos).max().unwrap();
                    let lo = r.iter().map(|&i| chords[i].heads[0].pos).min().unwrap();
                    -lo > hi
                }
            };
            for i in r {
                chords[i].up = up;
                chords[i].beam = Some(group);
            }
            group += 1;
        }
    }
}

/// Room for a bracket beside a notehead, and for a scoop or plop before one.
pub const PAREN_ROOM: f32 = 0.55;
pub const SCOOP_ROOM: f32 = 1.5;

/// Spread seconds either side of the stem and stack accidentals; fills in the extents.
pub fn finish_chord(c: &mut Ch, st: &Style) {
    let base = c.ev.dur.base;
    if c.ev.is_rest() {
        c.right = gw(rest_char(base)) + if c.ev.dur.dots > 0 { st.dot_rest_gap + 0.4 + st.dot_between * (c.ev.dur.dots - 1) as f32 } else { 0.0 };
        return;
    }
    let w = event_head(c.ev).map_or(1.18, gw) * c.k;
    let mut right = w;
    let n = c.heads.len();
    // Walk away from the stem's starting end, flipping every other note of a second.
    let mut prev: Option<(i32, bool)> = None;
    for j in 0..n {
        let i = if c.up { j } else { n - 1 - j };
        let p = c.heads[i].pos;
        let flip = prev.map_or(false, |(q, f)| (p - q).abs() <= 1 && !f);
        c.heads[i].x = if !flip { 0.0 } else if c.up { w - 0.1 } else { -(w - 0.1) };
        if flip {
            if c.up { right = 2.0 * w } else { c.left = c.left.max(w) }
        }
        prev = Some((p, flip));
    }
    if c.ev.notes.iter().any(|n| n.paren) {
        c.left += PAREN_ROOM * c.k;
        right += PAREN_ROOM * c.k;
    }
    let base_left = c.left;
    let mut cols: Vec<(f32, Vec<i32>)> = vec![];
    for i in (0..n).rev() {
        let Some((a, paren)) = c.heads[i].acc else { continue };
        let p = c.heads[i].pos;
        let aw = (gw(sign(a, st)) + if paren { 1.0 } else { 0.0 }) * c.k;
        let col = cols.iter().position(|(_, ps)| ps.iter().all(|q| (p - q).abs() >= 6)).unwrap_or_else(|| {
            let x = cols.last().map_or(base_left + st.acc_note_gap, |l| l.0 + st.acc_gap);
            cols.push((x, vec![]));
            cols.len() - 1
        });
        let start = if col == 0 { base_left + st.acc_note_gap } else { cols[col - 1].0 + st.acc_gap };
        cols[col].0 = cols[col].0.max(start + aw);
        cols[col].1.push(p);
        c.heads[i].acc_x = -(start + aw);
        c.left = c.left.max(start + aw);
    }
    // Fingers stand right in front, then what they hold down.
    let was = c.left;
    let count = |f: fn(&Note) -> Option<u8>| c.ev.notes.iter().filter(|n| f(n).is_some()).count();
    let twice = |f: fn(&Note) -> Option<u8>| c.ev.notes.windows(2).any(|w| f(&w[0]).is_some() && f(&w[0]) == f(&w[1]));
    if count(|n| n.lh) > 0 {
        c.left += if twice(|n| n.lh) { 0.45 } else { 0.1 };
        c.hands[0] = c.left + 0.55;
        c.left += 1.05;
    }
    if count(|n| n.rh) > 1 {
        c.left += if twice(|n| n.rh) { 0.45 } else { 0.1 };
        c.hands[1] = c.left + 0.55;
        c.left += 1.2;
    }
    if c.barre && n > 1 {
        c.hands[2] = c.left + 0.55;
        c.left += 1.1;
    }
    c.hands_w = c.left - was;
    if c.ev.dur.dots > 0 {
        right += st.dot_gap + 0.4 + st.dot_between * (c.ev.dur.dots - 1) as f32;
    }
    if base >= 3 && c.beam.is_none() && c.up {
        right = right.max(w + 1.0 * c.k);
    }
    if c.ev.art & (art::FALL | art::DOIT) != 0 {
        right += 1.7;
    }
    if c.ev.art & (art::SCOOP | art::PLOP) != 0 {
        c.left += SCOOP_ROOM;
    }
    if c.ev.arpeggio {
        c.left += 1.0;
    }
    c.left += c.ev.grace.iter().map(|g| 1.3 + if g.notes.iter().any(|n| n.pitch.alt() != Alt::default()) { 0.7 } else { 0.0 }).sum::<f32>() + if c.ev.grace.is_empty() { 0.0 } else { 0.5 };
    c.right = right;
}
pub fn rest_char(base: i8) -> char {
    char::from_u32((0xE4E3 + base as i32) as u32).unwrap()
}

/// Where a harmonic is written. Without a second value it is an ordinary note; `None` in it asks
/// for a diamond alone, otherwise it holds the touched and the sounding pitch.
fn harmonic(n: &Note, touch: bool) -> (Pitch, Option<Option<(Pitch, Pitch)>>) {
    let up = |p: Pitch, h: i32| {
        let steps = h.div_euclid(12) * 7 + [0, 1, 1, 2, 2, 3, 3, 4, 5, 5, 6, 6][h.rem_euclid(12) as usize];
        p.transpose(steps, h)
    };
    let node = n.harm.node.round() as i32;
    match n.harm.kind {
        HarmKind::Natural => (if touch { n.pitch } else { up(n.pitch, n.harm.lift()) }, Some(None)),
        // An octave above: the player knows where, so the stopped pitch is enough.
        HarmKind::Artificial if node == 12 => (n.pitch, Some(None)),
        HarmKind::Artificial | HarmKind::Tapped => (n.pitch, Some(Some((up(n.pitch, node), up(n.pitch, n.harm.lift()))))),
        _ => (n.pitch, None),
    }
}

/// The notehead of a chord. Stemless slashes look the same whatever their length.
pub fn event_head(ev: &Event) -> Option<char> {
    match ev.slash {
        Slash::Time => head_char(Head::Slash, 2),
        _ => ev.notes.first().and_then(|n| head_char(n.head, ev.dur.base)),
    }
}
/// Half the height of a chord's noteheads, in spaces.
pub fn half_head(ev: &Event) -> f32 {
    if ev.slash == Slash::Time || ev.notes.iter().any(|n| n.head == Head::Slash) { 1.0 } else { 0.5 }
}

/// Staff position of a written pitch.
pub fn staff_pos(diat: i32, clef: Clef, lines: u8) -> i32 {
    diat - clef.middle() - if clef == Clef::Percussion && lines == 1 { 1 } else { 0 }
}

pub fn analyse<'a>(s: &'a Score, staff: usize) -> Vec<StaffBar<'a>> {
    let src = s.source(staff);
    let st = &s.staves[staff];
    let tab = st.kind == StaffKind::Tab;
    let mut clef = if tab { Clef::Tab } else { s.staves[src].clef };
    let mut instr = &s.player_of(staff).instr;
    let mut ts = TimeSig::new(4, 4);
    let mut key = 0;
    let octs: Vec<(&Span, i32)> = s
        .spans
        .iter()
        .filter(|x| x.staff == s.staves[src].id)
        .filter_map(|x| match x.kind {
            SpanKind::Oct8va => Some((x, -7)),
            SpanKind::Oct8vb => Some((x, 7)),
            SpanKind::Oct15ma => Some((x, -14)),
            SpanKind::Oct15mb => Some((x, 14)),
            _ => None,
        })
        .collect();
    let barres: Vec<(usize, Tick)> = s.spans.iter().filter(|x| x.staff == s.staves[src].id && x.kind == SpanKind::Barre && x.text.contains('C')).map(|x| (x.b0, x.t0)).collect();
    let mut tied: Vec<(usize, i32)> = vec![];
    let mut prev_alt: HashMap<i32, Alt> = HashMap::new();
    let mut out = Vec::with_capacity(s.bars.len());
    for (b, bar) in s.bars.iter().enumerate() {
        let cell: &Cell = &s.staves[src].cells[b];
        ts = bar.time.unwrap_or(ts);
        key = bar.key.unwrap_or(key);
        if let Some(i) = &cell.instr {
            instr = i;
        }
        let (d, c, wkey) = if st.kind != StaffKind::Standard {
            (0, 0, key)
        } else if s.concert && instr.trans.0 % 7 != 0 {
            (0, 0, key)
        } else {
            Score::written_shift(&s.read_as(src, instr), key)
        };
        if let Some(x) = cell.clefs.iter().find(|x| x.tick == 0) {
            if !tab {
                clef = x.clef;
            }
        }
        let start_clef = clef;
        let multi = cell.voices.iter().filter(|v| v.iter().any(|e| !e.hidden)).count() > 1;
        let mut chords: Vec<Ch> = vec![];
        for (v, evs) in cell.voices.iter().enumerate() {
            let mut t = 0;
            for ev in evs {
                if !ev.hidden {
                    chords.push(Ch { v, t, ev, heads: vec![], up: true, multi, left: 0.0, right: 1.2, k: if ev.cue || ev.slash == Slash::Kick { 0.7 } else { 1.0 }, beam: None, nudge: 0.0, barre: false, hands: [0.0; 3], hands_w: 0.0 });
                }
                t += ev.ticks();
            }
        }
        chords.sort_by_key(|c| (c.t, c.v));
        let mut alt: HashMap<i32, Alt> = HashMap::new();
        let mut next_tied: Vec<(usize, i32)> = vec![];
        let mut cur: [Vec<i32>; 4] = Default::default();
        for (v, m) in tied.drain(..) {
            cur[v].push(m);
        }
        for ch in &mut chords {
            let cl = if tab { clef } else { cell.clefs.iter().rev().find(|x| x.tick <= ch.t).map_or(start_clef, |x| x.clef) };
            let oct = octs.iter().find(|(x, _)| (x.b0, x.t0) <= (b, ch.t) && (b, ch.t) <= (x.b1, x.t1)).map_or(0, |x| x.1);
            let was = std::mem::take(&mut cur[ch.v]);
            if ch.ev.slash != Slash::No {
                // Rhythm notation has one height and no accidentals.
                let kick = ch.ev.slash == Slash::Kick;
                if let Some(note) = ch.ev.notes.first() {
                    ch.heads.push(HeadL { pos: if kick { st.lines.max(1) as i32 + 1 } else { 0 }, n: 0, acc: None, acc_x: 0.0, x: 0.0, head: None, sounds: None });
                    if note.tie {
                        cur[ch.v].push(note.pitch.tone());
                    }
                }
                ch.multi |= kick;
                ch.up = kick || ch.ev.stem == 1 || ch.ev.stem == 0 && multi && ch.v % 2 == 0;
                continue;
            }
            for (n, note) in ch.ev.notes.iter().enumerate() {
                let (shown, harm) = if st.kind == StaffKind::Standard { harmonic(note, s.style.harm_touch) } else { (note.pitch, None) };
                let w = if st.kind == StaffKind::Standard { shown.transpose(d, c) } else { note.pitch };
                let diat = w.diatonic() + oct;
                let mut acc = None;
                if st.kind == StaffKind::Standard {
                    let k = Alt::from(key_alter(wkey, w.step));
                    let own = w.alt();
                    let now = alt.get(&diat).copied().unwrap_or(k);
                    let tied_in = was.contains(&note.pitch.tone());
                    let need = now != own && !tied_in;
                    let caution = s.style.cautionary && !need && !tied_in && !alt.contains_key(&diat) && prev_alt.get(&diat).map_or(false, |a| *a != own);
                    acc = match note.acc {
                        AccMode::Auto if need || caution => Some((own, false)),
                        AccMode::Auto | AccMode::Hide => None,
                        AccMode::Show => Some((own, false)),
                        AccMode::Paren => Some((own, true)),
                    };
                    if !tied_in {
                        alt.insert(diat, own);
                    }
                }
                let at = |p: Pitch| {
                    let w = p.transpose(d, c);
                    (staff_pos(w.diatonic() + oct, cl, st.lines), (w.alt() != key_alter(wkey, w.step).into()).then_some(w.alt()))
                };
                ch.heads.push(HeadL { pos: staff_pos(diat, cl, st.lines), n, acc, acc_x: 0.0, x: 0.0, head: harm.map(|_| Head::Diamond).filter(|_| !matches!(harm, Some(Some(_)))), sounds: None });
                if let Some(Some((touch, sound))) = harm {
                    let (pos, a) = at(touch);
                    ch.heads.push(HeadL { pos, n, acc: a.map(|a| (a, false)), acc_x: 0.0, x: 0.0, head: Some(TOUCH), sounds: Some(at(sound)) });
                }
                if note.tie {
                    cur[ch.v].push(note.pitch.tone());
                }
            }
            ch.heads.sort_by_key(|h| h.pos);
            ch.up = match (ch.ev.stem, multi) {
                (1, _) => true,
                (-1, _) => false,
                (_, true) => ch.v % 2 == 0,
                _ => ch.heads.is_empty() || ch.heads.last().unwrap().pos + ch.heads[0].pos < 0,
            };
        }
        for (v, c) in cur.iter().enumerate() {
            next_tied.extend(c.iter().map(|m| (v, *m)));
        }
        tied = next_tied;
        // Only alterations away from the key are worth a reminder in the next bar.
        prev_alt = alt.into_iter().filter(|(d, a)| *a != key_alter(wkey, d.rem_euclid(7) as i8).into()).collect();
        beam_groups(&mut chords, ts);
        for c in &mut chords {
            c.barre = barres.contains(&(b, c.t));
            if tab {
                c.right = 1.6;
            } else {
                finish_chord(c, &s.style);
            }
        }
        // Voices a second apart, or in unison with different heads, step aside.
        if multi && !tab {
            for i in 0..chords.len() {
                for j in 0..chords.len() {
                    if [i, j].iter().any(|&q| matches!(chords[q].ev.slash, Slash::Time | Slash::Kick)) {
                        continue;
                    }
                    if chords[i].t == chords[j].t && chords[i].up && !chords[j].up && !chords[i].heads.is_empty() && !chords[j].heads.is_empty() {
                        let gap = chords[i].heads[0].pos - chords[j].heads.last().unwrap().pos;
                        let same = chords[i].ev.dur.base.min(2) == chords[j].ev.dur.base.min(2);
                        if gap < 2 && !(gap == 0 && same) {
                            chords[j].nudge = if gap == 1 { 1.1 } else { 1.25 };
                            chords[j].right += 1.25;
                        }
                    }
                }
            }
        }
        if !tab {
            if let Some(x) = cell.clefs.last() {
                clef = x.clef;
            }
        }
        out.push(StaffBar { chords, clef: start_clef, key: wkey });
    }
    out
}

// ---------------------------------------------------------------- spacing

/// One bar, or a run of empty bars shown as a multi-bar rest.
struct Unit {
    b: usize,
    n: usize,
    /// Room for signature changes and the repeat sign before the first note.
    head: f32,
    /// (tick, natural x after `head`, springs so far)
    cols: Vec<(Tick, f32, f32)>,
    nat: f32,
    spring: f32,
    /// Room for a clef change drawn before the closing barline.
    tail: f32,
}

pub fn key_width(old: i8, new: i8) -> f32 {
    let n = if new == 0 { old.unsigned_abs() } else { new.unsigned_abs() };
    if old == new {
        0.0
    } else {
        n as f32 * 1.0 + 0.8
    }
}
pub fn time_width(ts: TimeSig) -> f32 {
    if ts.num >= 10 || ts.den >= 10 {
        4.2
    } else {
        2.7
    }
}
fn spring(dt: Tick, st: &Style) -> f32 {
    3.4 * st.spacing * (dt as f32 / Q as f32).powf(0.58)
}

fn measure_unit(s: &Score, v: &View, an: &[Vec<StaffBar>], b: usize, n: usize) -> Unit {
    let bar = &s.bars[b];
    let mut head = 1.0;
    if b > 0 {
        head += an.iter().map(|a| key_width(a[b - 1].key, a[b].key)).fold(0.0, f32::max);
        if let Some(t) = bar.time {
            head += time_width(t);
        }
    }
    if bar.repeat_start {
        head += 1.4;
    }
    let mut tail = 0.4;
    if b + n < s.bars.len() && v.staves.iter().any(|&i| s.staves[i].kind != StaffKind::Tab && s.cell(i, b + n).clefs.iter().any(|c| c.tick == 0)) {
        tail += 2.6;
    }
    if bar.repeat_end > 0 {
        tail += 1.0;
    }
    if n > 1 {
        let g = 8.0 * bar.stretch;
        return Unit { b, n, head, cols: vec![(0, 0.0, 0.0)], nat: 3.0 + g, spring: g, tail };
    }
    let len = s.bar_len(b);
    let mut ticks: Vec<Tick> = an.iter().flat_map(|a| a[b].chords.iter().map(|c| c.t)).collect();
    for &i in &v.staves {
        let cell = s.cell(i, b);
        ticks.extend(cell.marks.iter().filter(|m| matches!(m.kind, MarkKind::Chord(_))).map(|m| m.tick));
        ticks.extend(cell.clefs.iter().map(|c| c.tick));
    }
    ticks.push(0);
    ticks.retain(|t| *t < len);
    ticks.sort();
    ticks.dedup();
    let silent = an.iter().all(|a| a[b].chords.is_empty());
    let mut cols: Vec<(Tick, f32, f32)> = vec![];
    // Right edge reached so far on each staff, for notes, for each verse and for chord symbols.
    let mut edge = vec![f32::MIN; an.len()];
    let mut words = vec![[f32::MIN; 4]; an.len()];
    let mut names = vec![f32::MIN; an.len()];
    let mut figs = vec![f32::MIN; an.len()];
    let (mut x, mut sum) = (0.0f32, 0.0f32);
    let lyr = |l: &Lyric| {
        let t = s.style.set(Kind::Lyrics, &l.look);
        text_width(t.font, &l.text, t.size)
    };
    for (i, &t) in ticks.iter().enumerate() {
        if i > 0 {
            let g = spring(t - ticks[i - 1], &s.style) * bar.stretch;
            x += g;
            sum += g;
        }
        let mut need = x;
        for (k, a) in an.iter().enumerate() {
            let cell = s.cell(v.staves[k], b);
            let clef_w = if t > 0 && cell.clefs.iter().any(|c| c.tick == t) { 2.6 } else { 0.0 };
            for c in a[b].chords.iter().filter(|c| c.t == t) {
                need = need.max(edge[k] + 0.35 + c.left + clef_w);
                if i == 0 {
                    need = need.max(c.left - 0.4);
                }
                for l in &c.ev.lyrics {
                    let w = lyr(l);
                    need = need.max(words[k][l.verse.min(3) as usize] + 0.7 + w / 2.0 - 0.6);
                }
            }
            for m in cell.marks.iter().filter(|m| m.tick == t) {
                if let MarkKind::Chord(_) = m.kind {
                    need = need.max(names[k] + 0.8);
                }
                if let MarkKind::Figures(t) = &m.kind {
                    need = need.max(figs[k] + 0.4 + crate::figbass::reach(t).0);
                }
            }
        }
        x = need;
        for (k, a) in an.iter().enumerate() {
            for c in a[b].chords.iter().filter(|c| c.t == t) {
                edge[k] = edge[k].max(x + c.right);
                for l in &c.ev.lyrics {
                    let w = lyr(l);
                    words[k][l.verse.min(3) as usize] = x + 0.6 + w / 2.0 + if l.hyphen { 0.9 } else { 0.0 };
                }
            }
            for m in s.cell(v.staves[k], b).marks.iter().filter(|m| m.tick == t) {
                if let MarkKind::Chord(c) = &m.kind {
                    names[k] = x + staffdraw::chord_width(c, &s.style, &m.look);
                }
                if let MarkKind::Figures(t) = &m.kind {
                    figs[k] = x + crate::figbass::reach(t).1;
                }
            }
        }
        cols.push((t, x, sum));
    }
    let g = if silent { 6.5 } else { spring(len - ticks.last().unwrap(), &s.style) } * bar.stretch;
    let wordy = words.iter().flat_map(|w| w.iter()).chain(names.iter()).copied().fold(f32::MIN, f32::max);
    let nat = (x + g).max(edge.iter().copied().fold(0.0, f32::max) + 0.5).max(wordy + 0.3);
    Unit { b, n, head, cols, nat, spring: sum + g, tail }
}

/// Group blank bars for a multi-bar rest.
fn units(s: &Score, v: &View, an: &[Vec<StaffBar>]) -> Vec<Unit> {
    let mut out = vec![];
    let mut b = 0;
    let blank = |b: usize| v.staves.iter().all(|&i| s.cell(i, b).is_blank());
    let edge = |i: usize| s.spans.iter().any(|x| x.kind.system() && (x.b0 == i || x.b1 + 1 == i));
    while b < s.bars.len() {
        let mut n = 1;
        if v.setup.multirest && !v.strip && blank(b) {
            while b + n < s.bars.len() && blank(b + n) && !edge(b + n) {
                let (p, q) = (&s.bars[b + n - 1], &s.bars[b + n]);
                let plain = q.time.is_none() && q.key.is_none() && q.tempos.is_empty() && q.rehearsal.is_none() && !q.repeat_start && q.jumps.is_empty() && q.len.is_none();
                let ends = p.barline != Barline::Normal || p.repeat_end > 0 || v.setup.breaks.contains_key(&(b + n - 1)) || !p.jumps.is_empty() || p.len.is_some();
                if !plain || ends {
                    break;
                }
                n += 1;
            }
        }
        out.push(measure_unit(s, v, an, b, n));
        b += n;
    }
    out
}

// ---------------------------------------------------------------- the whole job

/// Run a job for each index on a few threads; results keep their order.
pub fn parallel<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let threads = std::thread::available_parallelism().map_or(2, |x| x.get()).min(8).min(n);
    if threads < 2 || n < 4 {
        return (0..n).map(f).collect();
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut all: Vec<(usize, T)> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..threads)
            .map(|_| {
                sc.spawn(|| {
                    let mut v = vec![];
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if i >= n {
                            return v;
                        }
                        v.push((i, f(i)));
                    }
                })
            })
            .collect();
        hs.into_iter().flat_map(|h| h.join().expect("layout thread")).collect()
    });
    all.sort_by_key(|x| x.0);
    all.into_iter().map(|x| x.1).collect()
}

/// Where lines end when every one gets `n` bars. Page breaks made by hand stay and start the
/// count afresh, a pickup doesn't count, and one or two bars too many are shared out, so none
/// is left dangling at the end.
pub fn grouped(s: &Score, v: &View, n: usize) -> Vec<usize> {
    let mut v = View { staves: v.staves.clone(), setup: v.setup.clone(), strip: false, part: String::new() };
    v.setup.breaks.retain(|_, b| *b == Break::Page);
    let an = parallel(v.staves.len(), |i| analyse(s, v.staves[i]));
    let ends: Vec<usize> = units(s, &v, &an).iter().map(|u| u.b + u.n - 1).collect();
    let mut out = vec![];
    let mut a = 0;
    while a < ends.len() {
        let z = (a..ends.len()).find(|&i| v.setup.breaks.contains_key(&ends[i])).map_or(ends.len(), |i| i + 1);
        let pickup = a == 0 && s.bars[0].len.map_or(false, |l| l < s.time_at(0).ticks());
        let mut at = a + pickup as usize;
        while z > at + n {
            let left = z - at;
            at += match left - n {
                1 => left,
                2 if n > 3 => left / 2,
                _ => n,
            };
            if at < z {
                out.push(ends[at - 1]);
            }
        }
        a = z;
    }
    out
}

struct Drawn {
    sys: Sys,
    bufs: Vec<Buf>,
    /// Staff-top offsets from the top line of the first staff.
    offs: Vec<f32>,
    above: f32,
    below: f32,
    /// Room added by hand above the first staff, and above all of them together.
    lift: f32,
    hand: f32,
    /// Organised, how each staff is related to the one above it, and the dynamics that stand
    /// between two staves of one player: their centre below the upper staff and how far they may go.
    neat: bool,
    kin: Vec<usize>,
    slide: Vec<Option<(f32, f32)>>,
}
/// How much wider than their bare minimum organised lines are.
const COMFORT: f32 = 1.2;
/// Extra room above a staff, in spaces, and its share of what is left over on a page: the same
/// player, the same family, anyone else.
const AIR: [f32; 3] = [0.0, 0.5, 2.0];
const SHARE: [f32; 3] = [0.25, 0.6, 1.0];
const BETWEEN: f32 = 3.0;
fn kinship(s: &Score, a: usize, b: usize) -> usize {
    let (p, q) = (s.player_of(a), s.player_of(b));
    if s.staves[a].player == s.staves[b].player || s.staves[b].ossia.is_some() || s.staves[a].ossia.is_some() {
        0
    } else if p.family == q.family {
        1
    } else {
        2
    }
}

pub fn layout(s: &Score, v: &View) -> Layout {
    let su = &v.setup;
    let sp = su.staff_mm / 4.0;
    if v.staves.is_empty() || s.bars.is_empty() {
        let page = Page { w: su.w, h: su.h, items: vec![], systems: vec![], hash: 0 };
        return Layout { pages: vec![page], sp };
    }
    let an = parallel(v.staves.len(), |i| analyse(s, v.staves[i]));
    let un = units(s, v, &an);

    // Widths of names and of the clef/key prefix.
    let nf = s.style.plain_set(Kind::Names);
    let name_w = |mode: Names| -> f32 {
        let w = v
            .staves
            .iter()
            .map(|&i| {
                let ins = &s.player_of(i).instr;
                text_width(nf.font, &staffdraw::pretty(if mode == Names::Full { &ins.name } else { &ins.abbr }), nf.size * sp)
            })
            .fold(0.0, f32::max);
        if mode == Names::None {
            0.0
        } else {
            w + 1.2 * sp
        }
    };
    let bracket = if v.staves.len() > 1 { 2.0 * sp } else { 0.0 };
    let indent = |first: bool| bracket + name_w(if first { su.names_first } else { su.names_next });
    let prefix = |b: usize| -> f32 {
        let key = an.iter().map(|a| key_width(0, a[b].key)).fold(0.0, f32::max);
        let t = if b == 0 || s.bars[b].time.is_some() { time_width(s.time_at(b)) } else { 0.0 };
        (3.6 + key + t + if s.bars[b].repeat_start { 1.4 } else { 0.0 } + 0.9) * sp
    };
    // Reminder signatures at the end of a line whose next bar changes them.
    let courtesy = |b: usize| -> f32 {
        if b >= s.bars.len() {
            return 0.0;
        }
        let k = an.iter().map(|a| key_width(a[b - 1].key, a[b].key)).fold(0.0, f32::max);
        (k + s.bars[b].time.map_or(0.0, time_width)) * sp
    };
    let left = su.margins[3];
    let avail = su.w - su.margins[1] - left;
    // How far the edges of the system starting at a bar were moved in by hand.
    let edges = |b: usize| -> (f32, Option<f32>) {
        let e = if v.strip { None } else { su.edges.get(&b) };
        e.map_or((0.0, None), |e| (e.left * sp, e.right.map(|r| r * sp)))
    };

    // Best set of system breaks: least squared slack over the whole score.
    let n = un.len();
    // What a line costs beyond its fill where the bars are organised: sections begin on a new
    // line, phrases stay whole, and nobody has to read a dozen bars in one go.
    let section = |b: usize| {
        let (p, q) = (&s.bars[b - 1], &s.bars[b]);
        q.rehearsal.is_some() || matches!(p.barline, Barline::Double | Barline::Final) || p.repeat_end > 0 || q.repeat_start
    };
    let mut phrase = vec![0; s.bars.len() + 1];
    for b in 1..s.bars.len() {
        phrase[b] = if section(b) || (b == 1 && s.bars[0].len.is_some_and(|l| l < s.time_at(0).ticks())) { 0 } else { phrase[b - 1] + 1 };
    }
    let cut = |b: usize| s.spans.iter().any(|x| x.kind == SpanKind::Slur && x.b0 < b && x.b1 >= b);
    let taste = |i: usize, j: usize, slack: f64| -> f64 {
        let (b0, end) = (un[i].b, un[j].b + un[j].n);
        if !(b0..end).all(|b| su.neat.contains(&b)) {
            // Organised bars and others don't share a line.
            return slack * slack + 0.4;
        }
        let over = COMFORT as f64 * (1.0 - slack) - 1.0;
        let mut cost = if over > 0.0 { 4.0 } else { 0.4 } * over * over;
        cost += 0.02 * (j + 1 - i).saturating_sub(8) as f64;
        cost += if (j + 1 - i) % 4 == 0 || j + 1 - i <= 2 { 0.0 } else { 0.03 };
        // A new key or metre likes to begin a line, but music that changes all the time can't wait for it.
        cost += 0.01 * (b0 + 1..end).filter(|b| s.bars[*b].time.is_some() || s.bars[*b].key.is_some()).count().min(3) as f64;
        cost += 0.25 * (b0 + 1..end).filter(|b| section(*b)).count() as f64;
        if end < s.bars.len() {
            cost += match phrase[end] % 4 {
                0 => 0.0,
                2 => 0.04,
                _ => 0.08,
            };
            cost += if cut(end) { 0.015 } else { 0.0 };
        } else if slack > 0.5 && i > 0 {
            cost += 0.3;
        }
        cost
    };
    let ends = |j: usize| j + 1 == n || su.breaks.contains_key(&(un[j].b + un[j].n - 1));
    let opens = |i: usize| i == 0 || ends(i - 1);
    let breaks: Vec<(usize, usize)> = if v.strip {
        vec![(0, n)]
    } else {
        let mut best = vec![(f64::MAX, 0usize); n + 1];
        best[0].0 = 0.0;
        for i in 0..n {
            if best[i].0 == f64::MAX {
                continue;
            }
            let (el, er) = edges(un[i].b);
            let room = (avail - indent(i == 0) - prefix(un[i].b) - el - er.unwrap_or(0.0)).max(10.0 * sp);
            if opens(i) {
                // A line with a break on both sides stays one line if a little squeezing does it,
                // and with a lot of squeezing when it was asked for as one system.
                let z = (i..n).find(|&j| ends(j)).unwrap();
                let end = un[z].b + un[z].n;
                let w: f32 = un[i..=z].iter().enumerate().map(|(q, u)| (u.nat + u.tail + if q == 0 { 0.0 } else { u.head }) * sp).sum();
                let most = if su.whole.get(&(end - 1)) == Some(&Break::System) { 1.6 } else if i > 0 || z + 1 < n { 1.12 } else if su.is_neat(0, end) { 1.0 / COMFORT } else { 1.0 };
                if w <= (room - courtesy(end)) * most {
                    if best[i].0 + 0.002 < best[z + 1].0 {
                        best[z + 1] = (best[i].0 + 0.002, i);
                    }
                    continue;
                }
            }
            let mut w = 0.0;
            for j in i..n {
                let u = &un[j];
                w += (u.nat + u.tail + if j == i { 0.0 } else { u.head }) * sp;
                let end = u.b + u.n;
                let r = room - courtesy(end);
                if w > r && j > i {
                    break;
                }
                let slack = ((r - w) / r.max(1.0)).max(-1.0) as f64;
                let forced = su.breaks.contains_key(&(end - 1));
                // A page that is as full as any other has no last line to be lenient with.
                let lenient = forced && !su.spread.contains(&(end - 1));
                // A bar pushed onto a line of its own looks lost; sooner loosen the lines before it.
                let lone = j == i && un[i].n == 1 && !opens(i) && ends(j) && slack > 0.5;
                let cost = best[i].0 + if su.is_neat(un[i].b, end) { taste(i, j, slack) } else { slack * slack } * if lenient { 0.1 } else { 1.0 } + if lone { 0.5 } else { 0.0 } + 0.002;
                if cost < best[j + 1].0 {
                    best[j + 1] = (cost, i);
                }
                if forced {
                    break;
                }
            }
        }
        let mut v = vec![];
        let mut j = n;
        while j > 0 {
            let i = best[j].1;
            v.push((i, j));
            j = i;
        }
        v.reverse();
        v
    };

    let count = breaks.len();
    let mut drawn: Vec<Drawn> = parallel(count, |k| {
        let (i, j) = breaks[k];
        let us = &un[i..j];
        let b0 = us[0].b;
        let b1 = us.last().unwrap().b + us.last().unwrap().n;
        let (el, er) = edges(b0);
        let x0 = left + indent(k == 0) + el;
        let pre = prefix(b0);
        let tail_w = courtesy(b1);
        let nat: f32 = us.iter().enumerate().map(|(q, u)| (u.nat + u.tail + if q == 0 { 0.0 } else { u.head }) * sp).sum();
        let room = (left + avail - er.unwrap_or(0.0) - x0 - pre - tail_w).max(8.0 * sp);
        let springs: f32 = us.iter().map(|u| u.spring).sum::<f32>().max(0.1);
        let last = k + 1 == count;
        let neat = !v.strip && su.is_neat(b0, b1);
        let extra = if v.strip || (last && nat < room * 0.5 && er.is_none()) { if neat { nat * (COMFORT - 1.0) } else { 0.0 } } else { room - nat };
        // Text-heavy bars can be a touch too wide; squeeze evenly rather than run off the page.
        let (extra, squeeze) = if extra < 0.0 { (0.0, room / nat) } else { (extra, 1.0) };
        let mut x = x0;
        let mut bars = vec![];
        for (q, u) in us.iter().enumerate() {
            let bx0 = x;
            let start = x + if q == 0 { pre } else { u.head * sp * squeeze };
            let f = |nx: f32, c: f32| start + nx * sp * squeeze + extra * c / springs;
            let x1 = f(u.nat + u.tail, u.spring);
            bars.push(SysBar { bar: u.b, n: u.n, x0: bx0, x1, start, cols: u.cols.iter().map(|c| (c.0, f(c.1, c.2))).collect(), len: s.bar_len(u.b), flex: u.spring * (sp * squeeze + extra / springs) });
            x = x1;
        }
        let x1 = x + tail_w;
        let vis: Vec<usize> = (0..v.staves.len())
            .filter(|&q| {
                let st = &s.staves[v.staves[q]];
                if st.hidden || st.ossia.map_or(false, |(a, b)| b <= b0 || a >= b1) {
                    return false;
                }
                let empty = su.hide_empty && k > 0 && st.ossia.is_none() && (b0..b1).all(|b| s.cell(v.staves[q], b).is_blank());
                !empty
            })
            .collect();
        // Never hide everything.
        let vis = if vis.is_empty() { vec![0] } else { vis };
        let sys0 = Sys { b0, b1, x0, x1, staves: vec![], bars };
        let main = vis.iter().position(|&q| s.staves[v.staves[q]].ossia.is_none()).unwrap_or(0);
        let mut bufs: Vec<Buf> = vis.iter().enumerate().map(|(r, &q)| staffdraw::staff(s, v, &sys0, v.staves[q], &an[q], r == main, sp)).collect();
        // Stack the staves, opening up wherever the music needs it. In organised lines different
        // players stand further apart than the staves of one, and families further than that.
        let kin: Vec<usize> = (0..bufs.len()).map(|r| if neat && r > 0 { kinship(s, bufs[r - 1].ix, bufs[r].ix) } else { 0 }).collect();
        let tall: f32 = bufs.iter().map(|b| b.height + su.staff_gap * sp).sum();
        let roomy = if tall + kin.iter().map(|k| AIR[*k] * sp).sum::<f32>() < (su.h - su.margins[0] - su.margins[2]) * 0.9 { 1.0 } else { 0.0 };
        let mut offs = vec![0.0f32];
        let by = |ix: usize| {
            let id = s.staves[ix].id;
            if v.strip { su.gaps_strip.get(&id).copied().unwrap_or(0.0) * sp } else { su.gap(b0, b1, id) * sp }
        };
        let lift = by(bufs[0].ix);
        let mut hand = lift;
        for r in 1..bufs.len() {
            let st = &s.staves[bufs[r].ix];
            let rule = (su.staff_gap + st.extra_gap + roomy * AIR[kin[r]]) * sp;
            let clear = if s.style.avoid_collisions { staffdraw::clearance(&bufs[r - 1], &bufs[r]) + 1.0 * sp } else { 0.0 };
            let prev_ossia = s.staves[bufs[r - 1].ix].ossia.is_some();
            let gap = if prev_ossia { clear.max(2.5 * sp) } else { rule.max(clear) };
            // Whoever moves a staff by hand may bring it closer than the rule allows.
            let own = by(bufs[r].ix).max(1.0 * sp - gap);
            hand += own;
            offs.push(offs[r - 1] + bufs[r - 1].height + gap + own);
        }
        let slide = (0..bufs.len()).map(|r| if neat && r + 1 < bufs.len() && kin[r + 1] == 0 { staffdraw::row_between(s, &bufs[r], &bufs[r + 1], offs[r + 1] - offs[r], sp) } else { None }).collect();
        let above = bufs.iter().zip(&offs).map(|(b, o)| b.top_extent() - o).fold(0.0, f32::max);
        let lasth = offs.last().unwrap() + bufs.last().unwrap().height;
        let below = bufs.iter().zip(&offs).map(|(b, o)| b.bottom_extent() + o - lasth).fold(0.0, f32::max);
        let staves = bufs.iter().zip(&offs).map(|(b, o)| SysStaff { ix: b.ix, y: *o, sp: b.sp, lines: s.staves[b.ix].lines, gap: line_gap(s.staves[b.ix].kind) }).collect();
        for b in &mut bufs {
            b.drop_sky();
        }
        Drawn { sys: Sys { staves, ..sys0 }, bufs, offs, above, below, lift, hand, neat, kin, slide }
    });

    // Pages.
    let mut pages: Vec<Page> = vec![];
    let title_h = if v.strip { 0.0 } else { staffdraw::title_height(s, v) };
    if v.strip {
        let d = &drawn[0];
        let h = d.above + d.below + d.offs.last().unwrap() + d.bufs.last().unwrap().height + 16.0 * sp;
        let w = d.sys.x1 + 10.0;
        let y = d.above + 8.0 * sp;
        let mut pg = Page { w, h, items: vec![], systems: vec![], hash: 0 };
        let still = vec![0.0; d.offs.len()];
        place_system(s, v, drawn.remove(0), y, &still, sp, true, &mut pg);
        pg.hash = hash(&pg.items);
        return Layout { pages: vec![pg], sp };
    }
    let limits = |first: bool| (su.margins[0] + if first { title_h } else { 0.0 }, su.h - su.margins[2] - if first && !s.meta.copyright.is_empty() { 4.0 } else { 0.0 });
    // How many systems from `a` on go on one page, where their first staves begin and where the
    // last one ends. `k` narrows the room between systems.
    let fill = |a: usize, z: usize, k: f32, first: bool| -> (usize, Vec<f32>, f32) {
        let (top, bottom) = limits(first);
        let (mut y, mut end) = (top, top);
        let mut at = vec![];
        for (q, d) in drawn.iter().enumerate().take(z).skip(a) {
            let h = d.offs.last().unwrap() + d.bufs.last().unwrap().height;
            let line = if q > a {
                // From the last staff of one system to the first of the next.
                y + ((su.system_gap * sp * k).max(drawn[q - 1].below + d.above + 1.5 * sp) + d.lift).max(1.0 * sp)
            } else {
                (y + d.above.max(if first { 0.0 } else { 2.0 * sp }) + d.lift).max(2.0 * sp)
            };
            if q > a && line + h + d.below > bottom {
                break;
            }
            end = line + h + d.below;
            y = line + h;
            at.push(line);
        }
        (a + at.len(), at, end)
    };
    let page_ends = |q: usize| su.breaks.get(&(drawn[q].sys.b1 - 1)) == Some(&Break::Page);
    // First and last system of every page, and how much the gaps are narrowed.
    let mut plan: Vec<(usize, usize, f32)> = vec![];
    let mut a = 0;
    while a < count {
        let z = (a..count).find(|&q| page_ends(q)).map_or(count, |q| q + 1);
        let from = plan.len();
        while a < z {
            let mut b = fill(a, z, 1.0, plan.is_empty()).0;
            // A player turns after a right-hand page. When a rest is near, the page ends there.
            if !v.part.is_empty() && plan.len() % 2 == 0 && b < z && b > a + 3 && drawn[a].neat {
                let best = (0..=2).filter(|d| b - d >= a + 3).max_by_key(|d| (rests(s, v, drawn[b - d].sys.b0).min(3), std::cmp::Reverse(*d)));
                b -= best.unwrap_or(0);
            }
            // One more system rather than a page with a hole in it.
            let mut k = 1.0;
            if drawn[a].neat && b < z {
                let (_, _, end) = fill(a, b, 1.0, plan.is_empty());
                let d = &drawn[b];
                let next = d.offs.last().unwrap() + d.bufs.last().unwrap().height;
                let more = fill(a, b + 1, 0.8, plan.is_empty()).0;
                if more > b && limits(plan.is_empty()).1 - end > 0.5 * next {
                    (b, k) = (more, 0.8);
                }
            }
            plan.push((a, b, k));
            a = b;
        }
        // The last system isn't pushed alone onto a new page: the others move together for it,
        // or keep it company.
        let n = plan.len();
        if n - from < 2 {
            continue;
        }
        let (p, l) = (plan[n - 2], plan[n - 1]);
        let lone = l.1 - l.0 == 1;
        let whole = n - from == 2 && su.whole.get(&(drawn[z - 1].sys.b1 - 1)) == Some(&Break::Page);
        if !lone && !whole {
            continue;
        }
        if let Some(k) = [0.9, 0.8, 0.7, 0.6].into_iter().find(|&k| fill(p.0, l.1, k, n == 2).0 == l.1) {
            plan.truncate(n - 2);
            plan.push((p.0, l.1, k));
        } else if lone && p.1 - p.0 >= 3 && fill(l.0 - 1, l.1, 1.0, false).0 == l.1 {
            plan[n - 2].1 -= 1;
            plan[n - 1].0 -= 1;
        }
    }
    let plan: Vec<_> = plan.into_iter().enumerate().map(|(i, (a, b, k))| (fill(a, b, k, i == 0), page_ends(b - 1))).collect();
    let mut group = drawn.into_iter();
    for ((i, lines, end), forced) in plan {
        let first_page = pages.is_empty();
        let (top, bottom) = limits(first_page);
        let on: Vec<(Drawn, f32)> = lines.into_iter().map(|y| (group.next().unwrap(), y)).collect();
        // Spread what is left over, unless the page is mostly empty.
        let room = bottom - end;
        // Staves moved by hand don't push the others about, as long as there is room for that.
        let spare = room + on.iter().map(|x| x.0.hand).sum::<f32>();
        let last_page = i == count;
        let staff_gaps: usize = on.iter().map(|x| x.0.offs.len() - 1).sum();
        let weights = (on.len() - 1) as f32 * 2.0 + staff_gaps as f32;
        let full = 1.0 - spare / (bottom - top);
        let neat = on.iter().all(|x| x.0.neat);
        let each = if su.justify && weights > 0.0 && spare > 0.0 && (neat || !forced || su.spread.contains(&(on.last().unwrap().0.sys.b1 - 1))) && full > if last_page { 0.8 } else { 0.55 } { (spare / weights).min(6.0 * sp).min((room / weights).max(0.0)) } else { 0.0 };
        // An organised page puts the air between systems and families, not inside a piano.
        let part = |d: &Drawn| -> f32 { d.kin.iter().skip(1).map(|k| SHARE[*k]).sum() };
        let each = if neat && each > 0.0 {
            let weights = (on.len() - 1) as f32 * BETWEEN + on.iter().map(|x| part(&x.0)).sum::<f32>();
            (spare.min(room.max(0.0)) / weights).min(3.0 * sp)
        } else {
            each
        };
        let mut pg = Page { w: su.w, h: su.h, items: vec![], systems: vec![], hash: 0 };
        let mut shift = 0.0;
        for (q, (d, y)) in on.into_iter().enumerate() {
            let by: Vec<f32> = (0..d.offs.len()).scan(0.0, |a, r| {
                *a += if r == 0 { 0.0 } else if neat { SHARE[d.kin[r]] } else { 1.0 };
                Some(*a * each)
            }).collect();
            let grown = by.last().unwrap() + each * if neat { BETWEEN } else { 2.0 };
            place_system(s, v, d, y + shift, &by, sp, first_page && q == 0, &mut pg);
            shift += grown;
        }
        staffdraw::page_furniture(s, v, &mut pg, pages.len());
        pages.push(pg);
    }
    for p in &mut pages {
        p.hash = hash(&p.items);
    }
    Layout { pages, sp }
}

/// How many bars in a row are silent on both sides of a page turn before bar `b`, taken together.
fn rests(s: &Score, v: &View, b: usize) -> usize {
    let quiet = |b: &usize| v.staves.iter().all(|&i| s.cell(i, *b).voices.iter().flatten().all(|e| e.is_rest()));
    (0..b).rev().take_while(quiet).count() + (b..s.bars.len()).take_while(quiet).count()
}

fn place_system(s: &Score, v: &View, mut d: Drawn, y: f32, by: &[f32], sp: f32, first: bool, pg: &mut Page) {
    for (r, st) in d.sys.staves.iter_mut().enumerate() {
        st.y = y + d.offs[r] + by[r];
        // Dynamics of a piano stand halfway between its staves, unless the lower one is in the way.
        let low = d.slide[r].map_or(0.0, |(centre, most)| {
            let (gap, more) = (d.offs[r + 1] - d.offs[r] - d.bufs[r].height, by[r + 1] - by[r]);
            ((gap + more) / 2.0 - centre).min(most + more).max(0.0)
        });
        for mut it in std::mem::take(&mut d.bufs[r].items) {
            let own = low > 0.0 && staffdraw::in_the_row(s, &it);
            it.shift(0.0, st.y + if own { low } else { 0.0 });
            pg.items.push(it);
        }
    }
    staffdraw::system_frame(s, v, &d.sys, sp, first, &mut pg.items);
    pg.systems.push(d.sys);
}

/// A cheap fingerprint, so unchanged pages keep their picture.
fn hash(items: &[Item]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for it in items {
        it.elem.hash(&mut h);
        for v in it.bb {
            v.to_bits().hash(&mut h);
        }
        match &it.shape {
            Shape::Glyph { c, .. } => c.hash(&mut h),
            Shape::Text { s, font, .. } => (s, *font).hash(&mut h),
            _ => {}
        }
        if let Ink::Rgb(c) = it.ink {
            c.hash(&mut h);
        }
    }
    h.finish()
}
