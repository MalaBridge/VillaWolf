//! The ends of slurs, hairpins and other lines, and lining things up in a row or a column.

use crate::app::{App, Sel};
use crate::draw::{bezier, Elem, Item, Shape, What};
use crate::engrave::{Layout, Sys};
use crate::model::*;
use crate::place::contents;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

// ---------------------------------------------------------------- the ends of lines

/// A handle of a selected line: 0 its beginning, 1 its end, 2 the bulge of a slur.
#[derive(Clone, Copy, Debug)]
pub struct Handle {
    pub e: Elem,
    pub which: u8,
    pub page: usize,
    pub at: [f32; 2],
    /// A slur above its notes.
    up: bool,
}
/// Lines from one note to another, as opposed to those along the staff.
fn between_notes(k: SpanKind) -> bool {
    matches!(k, SpanKind::Slur | SpanKind::GlissWavy | SpanKind::GlissLine)
}
fn hairpin(k: SpanKind) -> bool {
    matches!(k, SpanKind::Cresc | SpanKind::Dim)
}
/// Where the beginning or end of a line stands by itself, across the page.
fn natural(l: &Layout, k: SpanKind, end: bool, at: (usize, Tick)) -> Option<f32> {
    let (_, _, b) = l.find(at.0)?;
    Some(match (k, end) {
        (SpanKind::Volta, false) => b.x0,
        (SpanKind::Volta, true) => b.x1,
        (k, true) if !between_notes(k) => {
            let next = b.cols.iter().find(|c| c.0 > at.1).map_or(b.x1, |c| c.1) - 0.8 * l.sp;
            next.max(b.x_at(at.1) + 1.2 * l.sp)
        }
        _ => b.x_at(at.1),
    })
}
/// The system a height on a page belongs to.
fn system_at(l: &Layout, page: usize, y: f32) -> Option<&Sys> {
    let far = |s: &Sys| {
        let (a, b) = (s.staves[0].y, s.staves.last().map_or(0.0, |q| q.y + q.height()));
        (a - y).max(y - b).max(0.0)
    };
    l.pages.get(page)?.systems.iter().min_by(|a, b| far(a).total_cmp(&far(b)))
}
fn middle(i: &Item) -> f32 {
    (i.bb[1] + i.bb[3]) / 2.0
}
/// The end point of what is drawn there, on the left or the right.
fn tip(mine: &[&Item], right: bool, sp: f32) -> [f32; 2] {
    let side = |i: &Item| if right { i.bb[2] } else { -i.bb[0] };
    let most = mine.iter().map(|i| side(i)).fold(f32::MIN, f32::max);
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for i in mine.iter().filter(|i| most - side(i) < sp) {
        let (a, b) = match &i.shape {
            Shape::Line { a, b, .. } => {
                let y = if (a[0] > b[0]) == right { a[1] } else { b[1] };
                (y, y)
            }
            _ => (i.bb[1], i.bb[3]),
        };
        (lo, hi) = (lo.min(a), hi.max(b));
    }
    [if right { most } else { -most }, (lo + hi) / 2.0]
}

/// The handles 3 and 4 are the ends of a glissando on the tablature.
const TAB_ENDS: u8 = 3;

impl App {
    /// Handles to drag, when a single line is selected.
    pub fn handles(&self) -> Vec<Handle> {
        let id = match &self.sel {
            Sel::Items(v) => match v[..] {
                [Elem::Span { id }] => id,
                [e @ Elem::Extra { what, .. }] if what.pulls() => return self.part_ends(e, what),
                _ => return vec![],
            },
            _ => return vec![],
        };
        let l = &self.layout;
        let Some(x) = self.s().spans.iter().find(|x| x.id == id) else { return vec![] };
        let slur = x.kind == SpanKind::Slur;
        let mut out: Vec<Handle> = vec![];
        for (page, pg) in l.pages.iter().enumerate() {
            for sys in &pg.systems {
                let (starts, stops) = ((sys.b0..sys.b1).contains(&x.b0), (sys.b0..sys.b1).contains(&x.b1));
                if !starts && !stops {
                    continue;
                }
                let mine: Vec<&Item> = pg.items.iter().filter(|i| i.elem == Some(Elem::Span { id }) && system_at(l, page, middle(i)).is_some_and(|s| s.b0 == sys.b0)).collect();
                // The word over a glissando isn't an end of its line.
                let line = matches!(x.kind, SpanKind::GlissLine | SpanKind::GlissWavy);
                let mut mine: Vec<&Item> = mine.into_iter().filter(|i| !line || !matches!(i.shape, Shape::Text { .. })).collect();
                if line {
                    // The line on the tablature has its own ends.
                    let tab = |i: &Item| {
                        let far = |q: &crate::engrave::SysStaff| (q.y - middle(i)).max(middle(i) - q.y - q.height()).max(0.0);
                        sys.staves.iter().min_by(|a, b| far(a).total_cmp(&far(b))).is_some_and(|q| self.s().staves[q.ix].kind == StaffKind::Tab)
                    };
                    let (low, high): (Vec<&Item>, Vec<&Item>) = mine.into_iter().partition(|i| tab(i));
                    mine = high;
                    if !low.is_empty() {
                        out.extend([false, true].map(|end| Handle { e: Elem::Span { id }, which: TAB_ENDS + end as u8, page, at: tip(&low, end, l.sp), up: false }));
                    }
                }
                if mine.is_empty() {
                    continue;
                }
                let curve = mine.iter().find_map(|i| if let (Shape::Curve(p, _), true) = (&i.shape, slur) { Some(*p) } else { None });
                let (a, b) = curve.map_or_else(|| (tip(&mine, false, l.sp), tip(&mine, true, l.sp)), |p| (p[0], p[3]));
                let mid = curve.map(|p| bezier(&p, 0.5));
                let up = mid.is_some_and(|m| m[1] < (a[1] + b[1]) / 2.0);
                let mut add = |which, at| out.push(Handle { e: Elem::Span { id }, which, page, at, up });
                if starts {
                    add(0, a);
                }
                if stops {
                    add(1, b);
                }
                if let (Some(m), true) = (mid, starts) {
                    add(2, m);
                }
            }
        }
        out
    }
    /// The two ends of a slide, of a slur over hammer-ons, or of the sign of a bend.
    fn part_ends(&self, e: Elem, what: What) -> Vec<Handle> {
        let l = &self.layout;
        for (page, pg) in l.pages.iter().enumerate() {
            let own = |i: &&Item| i.elem == Some(e) && !matches!(i.shape, Shape::Text { .. });
            let lines: Vec<&Item> = pg.items.iter().filter(own).filter(|i| matches!(i.shape, Shape::Line { .. })).collect();
            let all: Vec<&Item> = pg.items.iter().filter(own).collect();
            if all.is_empty() {
                continue;
            }
            let curve = all.iter().find_map(|i| if let Shape::Curve(p, _) = &i.shape { Some(*p) } else { None });
            if let What::Bend { .. } = what {
                // One where it leaves the string, the other at its highest point on the right.
                let most = |k: usize, s: f32| all.iter().map(|i| i.bb[k] * s).fold(f32::MIN, f32::max) * s;
                let from = curve.map_or([most(0, -1.0), most(3, 1.0)], |p| p[0]);
                return [from, [most(2, 1.0), most(1, -1.0)]].into_iter().zip(0..).map(|(at, which)| Handle { e, which, page, at, up: false }).collect();
            }
            if let (Some(p), true) = (curve, matches!(what, What::Hopo { .. })) {
                return [p[0], p[3]].into_iter().zip(0..).map(|(at, which)| Handle { e, which, page, at, up: false }).collect();
            }
            let mine = lines;
            if !mine.is_empty() {
                return [false, true].map(|end| Handle { e, which: end as u8, page, at: tip(&mine, end, l.sp), up: false }).to_vec();
            }
        }
        vec![]
    }
    /// Drag a handle to a place on a page. `l` is the layout `base` had.
    pub fn pull_end(&mut self, base: &Arc<Score>, l: &Layout, h: &Handle, page: usize, to: [f32; 2]) {
        let d = [(to[0] - h.at[0]) / l.sp, (to[1] - h.at[1]) / l.sp];
        if let Elem::Extra { staff, bar, voice, ev, what } = h.e {
            if page != h.page {
                return;
            }
            let key = format!("{}{}", what.key(), if h.which == 1 { "b" } else { "a" });
            let label = match what {
                What::Bend { .. } => "Resize bend",
                What::Hopo { .. } => "Resize slur",
                _ => "Resize slide",
            };
            return self.drag_from(base, label, |s| {
                if let Some(e) = s.event_mut(staff, bar, voice, ev) {
                    let was = moved(&e.moved, &key);
                    e.moved.insert(key, [was[0] + d[0], was[1] + d[1]]);
                }
            });
        }
        let Some(x) = base.spans.iter().find(|x| Elem::Span { id: x.id } == h.e).cloned() else { return };
        let mut new = x.clone();
        if h.which >= TAB_ENDS {
            let p = &mut new.bend.tab[(h.which - TAB_ENDS) as usize];
            *p = [p[0] + d[0], p[1] + d[1]];
        } else if h.which == 2 {
            // The curve reaches three quarters of the height of its control points.
            new.bend.arc = x.bend.arc + if h.up { -d[1] } else { d[1] } / 0.75;
        } else {
            let end = h.which == 1;
            let (was, other) = if end { ((x.b1, x.t1), (x.b0, x.t0)) } else { ((x.b0, x.t0), (x.b1, x.t1)) };
            let (Some(sys), Some(from)) = (system_at(l, page, to[1]), natural(l, x.kind, end, was)) else { return };
            let want = to[0] - h.at[0] + from;
            let mut places = places(base, sys, &x, end);
            if (sys.b0..sys.b1).contains(&was.0) {
                places.push(was);
            }
            let free = between_notes(x.kind);
            places.retain(|p| if end { *p > other || (!free && *p == other) } else { *p < other || (!free && *p == other) });
            let far = |p: &(usize, Tick)| natural(l, x.kind, end, *p).map_or(f32::MAX, |n| (n - want).abs());
            // The line of a glissando is as long as one likes; near another note it jumps there.
            let slides = matches!(x.kind, SpanKind::GlissWavy | SpanKind::GlissLine);
            let own = (sys.b0..sys.b1).contains(&was.0);
            let near = places.into_iter().filter(|p| !slides || !own || *p == was || far(p) < l.sp);
            let Some(p) = near.min_by(|a, b| far(a).total_cmp(&far(b))) else { return };
            let old = if end { x.bend.b } else { x.bend.a };
            let mut off = [old[0] + (want - natural(l, x.kind, end, p).unwrap_or(want)) / l.sp, old[1] + d[1]];
            if x.kind == SpanKind::Volta || (free && p != was) {
                off = [0.0; 2];
            } else if !free {
                // Lines hold on to notes, and stay level unless they are clearly tilted.
                if off[0].abs() < 0.6 {
                    off[0] = 0.0;
                }
                if off[1].abs() < 0.6 || !hairpin(x.kind) {
                    off[1] = 0.0;
                }
            }
            if end {
                (new.b1, new.t1, new.bend.b) = (p.0, p.1, off);
            } else {
                (new.b0, new.t0, new.bend.a) = (p.0, p.1, off);
            }
        }
        self.drag_from(base, "Resize line", |s| {
            if let Some(q) = s.spans.iter_mut().find(|q| q.id == new.id) {
                *q = new;
            }
        });
    }
}
/// Where an end of a line can be fastened in a system.
fn places(s: &Score, sys: &Sys, x: &Span, end: bool) -> Vec<(usize, Tick)> {
    let staff = s.staves.iter().position(|q| q.id == x.staff).filter(|_| !x.kind.system());
    let mut out = vec![];
    for sb in &sys.bars {
        if x.kind == SpanKind::Volta {
            out.push(if end { (sb.bar + sb.n - 1, x.t1.min(sb.len - 1)) } else { (sb.bar, 0) });
            continue;
        }
        let Some(st) = staff else {
            out.extend(sb.cols.iter().map(|c| (sb.bar, c.0)));
            continue;
        };
        let before = out.len();
        for evs in &s.cell(st, sb.bar).voices {
            let mut t = 0;
            for e in evs {
                if !between_notes(x.kind) || !e.is_rest() {
                    out.push((sb.bar, t));
                }
                t += e.ticks();
            }
        }
        if out.len() == before && !between_notes(x.kind) {
            out.push((sb.bar, 0));
        }
    }
    out
}

// ---------------------------------------------------------------- in a row, in a column

/// Where something stands on the page.
struct Stand {
    e: Elem,
    page: usize,
    b0: usize,
    /// The staff it goes with, its top line, its space, and where the system begins.
    staff: usize,
    top: f32,
    sp: f32,
    left: f32,
    /// Base line, left edge and middle.
    y: f32,
    x: f32,
    mid: f32,
}
impl Stand {
    fn at(&self, row: bool, centred: bool) -> f32 {
        if row { self.y - self.top } else if centred { self.mid - self.left } else { self.x - self.left }
    }
}
fn span(s: &Score, id: Id) -> Option<&Span> {
    s.spans.iter().find(|x| x.id == id)
}
fn alignable(s: &Score, e: &Elem) -> bool {
    match e {
        Elem::Span { id } => span(s, *id).is_some_and(|x| !between_notes(x.kind)),
        Elem::Extra { what, .. } => matches!(what, What::Art(_) | What::Finger | What::Tup | What::Lh(_) | What::Rh(_) | What::Str(_)),
        Elem::Note { .. } | Elem::Rest { .. } | Elem::BarRest { .. } | Elem::Grace { .. } | Elem::Barline { .. } | Elem::Repeat { .. } | Elem::Clef { .. } | Elem::Key { .. } | Elem::Time { .. } => false,
        _ => true,
    }
}
/// Things of one kind line up with each other when a whole passage is selected.
fn sort_of(s: &Score, e: &Elem) -> String {
    match *e {
        Elem::Mark { staff, bar, id } => match s.cell(staff, bar).marks.iter().find(|m| m.id == id).map(|m| &m.kind) {
            Some(MarkKind::Dynamic(_)) => "dynamic".into(),
            Some(MarkKind::Text(_, t)) => format!("{t:?}"),
            Some(MarkKind::Chord(_)) => "chord".into(),
            Some(MarkKind::Frets(_)) => "frets".into(),
            Some(MarkKind::Figures(_)) => "figures".into(),
            None => String::new(),
        },
        Elem::Span { id } => match span(s, id).map(|x| x.kind) {
            Some(SpanKind::Cresc | SpanKind::Dim) => "dynamic".into(),
            Some(SpanKind::Rit | SpanKind::Accel) => "tempo".into(),
            k => format!("{k:?}"),
        },
        Elem::Lyric { verse, .. } => format!("lyric {verse}"),
        Elem::Tempo { .. } => "tempo".into(),
        Elem::Rehearsal { .. } => "rehearsal".into(),
        Elem::Jump { .. } => "jump".into(),
        Elem::Extra { what, .. } => what.key(),
        _ => format!("{e:?}"),
    }
}
fn bar_of(s: &Score, e: &Elem) -> Option<usize> {
    match *e {
        Elem::Span { id } => span(s, id).map(|x| x.b0),
        Elem::Mark { bar, .. } | Elem::Lyric { bar, .. } | Elem::Extra { bar, .. } | Elem::Tempo { bar, .. } | Elem::Rehearsal { bar } | Elem::Jump { bar, .. } | Elem::Number { bar } | Elem::Change { bar, .. } => Some(bar),
        _ => None,
    }
}
fn tick_of(s: &Score, e: &Elem) -> Tick {
    match *e {
        Elem::Mark { staff, bar, id } => s.cell(staff, bar).marks.iter().find(|m| m.id == id).map_or(0, |m| m.tick),
        Elem::Tempo { bar, id } => s.bars[bar].tempos.iter().find(|m| m.id == id).map_or(0, |m| m.tick),
        Elem::Lyric { staff, bar, voice, ev, .. } | Elem::Extra { staff, bar, voice, ev, .. } => s.find_event(staff, bar, voice, ev).map_or(0, |x| x.0),
        Elem::Span { id } => span(s, id).map_or(0, |x| x.t0),
        _ => 0,
    }
}
/// Page, first bar of the line, staff, below the staff, kind, bar and beat.
type Key = (usize, usize, usize, bool, String, (usize, Tick));

impl App {
    fn stands(&self, v: &[Elem]) -> Vec<Stand> {
        let s = self.s();
        let l = &self.layout;
        let want: HashMap<Elem, usize> = v.iter().enumerate().map(|(i, e)| (*e, i)).collect();
        let mut by: BTreeMap<(usize, usize), Vec<&Item>> = BTreeMap::new();
        for (p, pg) in l.pages.iter().enumerate() {
            for i in &pg.items {
                if let Some(k) = i.elem.and_then(|e| want.get(&e)) {
                    by.entry((*k, p)).or_default().push(i);
                }
            }
        }
        let mut out: Vec<Stand> = vec![];
        for ((k, page), mut items) in by {
            let e = v[k];
            // A line that goes on over more systems counts where it begins.
            if out.last().is_some_and(|o| o.e == e) {
                continue;
            }
            let bar = bar_of(s, &e);
            let sys = match bar.and_then(|b| l.find(b)) {
                Some(f) if f.0 == page => f.1,
                Some(_) => continue,
                None => match system_at(l, page, middle(items[0])) {
                    Some(s) => s,
                    None => continue,
                },
            };
            if matches!(e, Elem::Span { .. }) {
                items.retain(|i| system_at(l, page, middle(i)).is_some_and(|q| q.b0 == sys.b0));
            }
            if items.is_empty() {
                continue;
            }
            let staff = match e {
                Elem::Mark { staff, .. } | Elem::Lyric { staff, .. } | Elem::Extra { staff, .. } | Elem::Change { staff, .. } => Some(staff),
                Elem::Span { id } => span(s, id).filter(|x| !x.kind.system()).and_then(|x| s.staves.iter().position(|q| q.id == x.staff)),
                _ => None,
            };
            let q = sys.staves.iter().find(|q| Some(q.ix) == staff).unwrap_or(&sys.staves[0]);
            let bb = items.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |a, i| [a[0].min(i.bb[0]), a[1].min(i.bb[1]), a[2].max(i.bb[2]), a[3].max(i.bb[3])]);
            // A hairpin points at the middle of the letters, which stand on the base line.
            let pin = matches!(e, Elem::Span { id } if span(s, id).is_some_and(|x| hairpin(x.kind)));
            let y = items.iter().find_map(|i| if let Shape::Text { y, .. } | Shape::Glyph { y, .. } = &i.shape { Some(*y) } else { None });
            let y = y.unwrap_or((bb[1] + bb[3]) / 2.0 + if pin { 0.55 * q.sp } else { 0.0 });
            out.push(Stand { e, page, b0: sys.b0, staff: q.ix, top: q.y, sp: q.sp, left: sys.x0, y, x: bb[0], mid: (bb[0] + bb[2]) / 2.0 });
        }
        out
    }
    /// Line up what is selected: in a row at one height, or in a column under each other.
    pub fn align(&mut self, row: bool) {
        self.ensure_layout();
        let passage = matches!(self.sel, Sel::Range(_));
        let s = self.s();
        let mut v: Vec<Elem> = match &self.sel {
            Sel::None => vec![],
            Sel::Items(v) => v.clone(),
            Sel::Range(r) => contents(s, r, self.takes_all(r)),
        };
        v.retain(|e| alignable(s, e));
        let mut groups: BTreeMap<Key, Vec<Stand>> = BTreeMap::new();
        for x in self.stands(&v) {
            let mut key: Key = (x.page, x.b0, if row { x.staff } else { 0 }, false, String::new(), (0, 0));
            if passage {
                key.4 = sort_of(s, &x.e);
                if row {
                    key.3 = x.y > x.top + 2.0 * x.sp;
                } else {
                    key.5 = (bar_of(s, &x.e).unwrap_or(0), tick_of(s, &x.e));
                }
            }
            groups.entry(key).or_default().push(x);
        }
        groups.retain(|_, g| g.len() > 1);
        if groups.is_empty() {
            let how = if row { "on the same staff and line of music" } else { "on the same line of music" };
            return self.warn(&format!("Select two or more marks, words or lines {how}, then align them."));
        }
        // Where each one should stand, counted from its staff or from the start of the line.
        let mut goal: HashMap<Elem, (f32, bool)> = HashMap::new();
        for g in groups.values() {
            let centred = g.iter().all(|x| matches!(x.e, Elem::Mark { .. }) && sort_of(s, &x.e) == "dynamic");
            let at = |x: &Stand| x.at(row, centred);
            // A row goes to the one farthest from the staff, so nothing runs into the notes.
            let low = row && g.iter().map(at).sum::<f32>() / g.len() as f32 > 2.0 * g[0].sp;
            let to = g.iter().map(at).fold(if low { f32::MIN } else { f32::MAX }, if low { f32::max } else { f32::min });
            g.iter().for_each(|x| {
                goal.insert(x.e, (to, centred));
            });
        }
        let label = if row { "Align in a row" } else { "Align in a column" };
        let all: Vec<Elem> = goal.keys().copied().collect();
        let Some(base) = self.score.clone() else { return };
        // Marks make room for each other, so moving one may shift its neighbour: look again.
        for _ in 0..5 {
            self.ensure_layout();
            let moves: Vec<(Elem, f32)> = self.stands(&all).iter().map(|x| (x.e, (goal[&x.e].0 - x.at(row, goal[&x.e].1)) / x.sp)).filter(|m| m.1.abs() > 0.02).collect();
            if moves.is_empty() {
                break;
            }
            let mut s = self.s().clone();
            moves.iter().for_each(|(e, d)| s.shift(&[*e], if row { 0.0 } else { *d }, if row { *d } else { 0.0 }));
            self.drag_from(&base, label, |x| *x = s);
        }
        if self.score.as_ref().is_some_and(|s| Arc::ptr_eq(s, &base)) {
            self.say("These are lined up already.");
        }
    }
}
