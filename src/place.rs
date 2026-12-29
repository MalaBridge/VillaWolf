//! Moving things by hand, as in Sibelius: what is inside a passage, where each thing keeps its
//! shift, and what dragging bar lines, staves and the ends of systems does to the score.

use crate::app::{App, Range, Sel, Showing};
use crate::draw::{Elem, What};
use crate::engrave::Sys;
use crate::model::*;
use std::collections::HashSet;
use std::sync::Arc;

// ---------------------------------------------------------------- what belongs together

fn parts(e: &Event, (staff, bar, voice): (usize, usize, usize), head: Option<usize>, out: &mut Vec<Elem>) {
    let mut add = |what| out.push(Elem::Extra { staff, bar, voice, ev: e.id, what });
    for n in (0..e.notes.len()).filter(|n| head.is_none_or(|h| h == *n)) {
        add(What::Acc(n as u8));
        add(What::Tie(n as u8));
        let x = &e.notes[n];
        for (has, what) in [(x.lh.is_some(), What::Lh(n as u8)), (x.rh.is_some(), What::Rh(n as u8)), (x.circled, What::Str(n as u8))].into_iter().chain([x.slide != Slide::No, x.slide_in != 0, x.slide_out != 0].into_iter().zip(0..).flat_map(|(has, kind)| [false, true].map(|tab| (has, What::Slide { n: n as u8, kind, tab })))).chain([false, true].into_iter().flat_map(|tab| [(!x.bend.is_empty(), What::Bend { n: n as u8, tab }), (x.hopo, What::Hopo { n: n as u8, tab })])) {
            if has {
                add(what);
            }
        }
    }
    if head.unwrap_or(0) == 0 {
        (0..32u8).filter(|b| e.art & (1 << b) != 0).for_each(|b| add(What::Art(b)));
        [What::Finger, What::Stem, What::Arp].into_iter().for_each(&mut add);
    }
    if head.is_none() && e.tup.is_some() {
        add(What::Tup);
    }
}
/// Everything inside a passage. `all`: the passage takes in every staff, so what belongs to the
/// whole system (tempo, rehearsal marks, bar lines, endings, signatures) is in it too.
pub fn contents(s: &Score, r: &Range, all: bool) -> Vec<Elem> {
    if r.a.0 >= s.bars.len() || r.s0 >= s.staves.len() {
        return vec![];
    }
    let system = |e: &Elem| match e {
        Elem::Tempo { .. } | Elem::Rehearsal { .. } | Elem::Jump { .. } | Elem::Barline { .. } | Elem::Repeat { .. } => true,
        Elem::Span { id } => s.spans.iter().any(|x| x.id == *id && x.kind.system()),
        _ => false,
    };
    let mut out: Vec<Elem> = crate::filter::everything(s, r).into_iter().filter(|e| all || !system(e)).collect();
    let inside = |at: (usize, Tick)| at >= r.a && at < r.b;
    let last = r.b.0.min(s.bars.len() - 1);
    for staff in r.s0..=r.s1.min(s.staves.len() - 1) {
        for bar in r.a.0..=last {
            let c = s.cell(staff, bar);
            if inside((bar, 0)) {
                out.push(Elem::Clef { staff, bar, tick: 0 });
                out.push(Elem::Change { staff, bar });
                if c.voices.iter().all(|v| v.is_empty()) && !c.simile {
                    out.push(Elem::BarRest { staff, bar });
                }
            }
            out.extend(c.clefs.iter().filter(|x| x.tick > 0 && inside((bar, x.tick))).map(|x| Elem::Clef { staff, bar, tick: x.tick }));
            for (voice, evs) in c.voices.iter().enumerate() {
                let mut t = 0;
                for e in evs {
                    if inside((bar, t)) {
                        parts(e, (staff, bar, voice), None, &mut out);
                    }
                    t += e.ticks();
                }
            }
        }
    }
    if all {
        out.extend(s.spans.iter().filter(|x| x.kind == SpanKind::Volta && inside((x.b0, x.t0))).map(|x| Elem::Span { id: x.id }));
        for bar in (r.a.0..=last).filter(|b| inside((*b, 0))) {
            out.extend([Elem::Key { bar }, Elem::Time { bar }, Elem::Number { bar }]);
        }
    }
    out
}
/// Selected things with the small parts that belong to them.
pub fn with_parts(s: &Score, v: &[Elem]) -> HashSet<Elem> {
    let mut out: Vec<Elem> = v.to_vec();
    for e in v {
        let (at, ev, head) = match *e {
            Elem::Note { staff, bar, voice, ev, n } => ((staff, bar, voice), ev, n),
            Elem::Rest { staff, bar, voice, ev } => ((staff, bar, voice), ev, 0),
            _ => continue,
        };
        if let Some((_, x)) = s.find_event(at.0, at.1, at.2, ev) {
            parts(x, at, Some(head), &mut out);
        }
    }
    out.into_iter().collect()
}

// ---------------------------------------------------------------- the shift kept with each thing

fn key_of(e: Elem) -> Option<String> {
    Some(match e {
        Elem::Extra { what, .. } => what.key(),
        Elem::Grace { .. } => "grace".into(),
        Elem::Lyric { verse, .. } => format!("lyric{verse}"),
        Elem::BarRest { .. } => "rest".into(),
        Elem::Clef { tick, .. } => format!("clef{tick}"),
        Elem::Change { .. } => "change".into(),
        Elem::Key { .. } => "key".into(),
        Elem::Time { .. } => "time".into(),
        Elem::Number { .. } => "number".into(),
        Elem::Jump { ix, .. } => format!("jump{ix}"),
        Elem::Meta(i) => i.to_string(),
        _ => return None,
    })
}
/// Which ways a thing can go: sideways, up and down. Heights of notes and clefs have a meaning.
pub fn free(e: Elem) -> (bool, bool) {
    match e {
        Elem::Extra { what: What::Stem, .. } => (false, true),
        Elem::Extra { what: What::Acc(_), .. } | Elem::Note { .. } | Elem::Rest { .. } | Elem::Grace { .. } | Elem::Clef { .. } | Elem::Key { .. } | Elem::Time { .. } => (true, false),
        Elem::Barline { .. } | Elem::Repeat { .. } => (false, false),
        _ => (true, true),
    }
}
impl Score {
    /// Change the shift of one thing.
    fn place(&mut self, e: Elem, f: impl Fn(&mut f32, &mut f32)) {
        match e {
            Elem::Mark { staff, bar, id } => self.cell_mut(staff, bar).marks.iter_mut().filter(|m| m.id == id).for_each(|m| f(&mut m.dx, &mut m.dy)),
            Elem::Span { id } => self.spans.iter_mut().filter(|m| m.id == id).for_each(|m| f(&mut m.dx, &mut m.dy)),
            Elem::Tempo { bar, id } => self.bar_mut(bar).tempos.iter_mut().filter(|m| m.id == id).for_each(|m| f(&mut m.dx, &mut m.dy)),
            Elem::Rehearsal { bar } => self.bar_mut(bar).rehearsal.iter_mut().for_each(|m| f(&mut m.dx, &mut m.dy)),
            Elem::Note { staff, bar, voice, ev, .. } | Elem::Rest { staff, bar, voice, ev } => {
                if let Some(m) = self.event_mut(staff, bar, voice, ev) {
                    f(&mut m.dx, &mut m.dy);
                }
            }
            _ => {
                let key = match e {
                    Elem::Name { staff } => Some(format!("name{}", self.staves[staff].id)),
                    Elem::Tuning { staff } => Some(format!("tuning{}", self.staves[staff].id)),
                    _ => key_of(e),
                };
                let Some(key) = key else { return };
                let map = match e {
                    Elem::Extra { staff, bar, voice, ev, .. } | Elem::Grace { staff, bar, voice, ev } | Elem::Lyric { staff, bar, voice, ev, .. } => match self.event_mut(staff, bar, voice, ev) {
                        Some(x) => &mut x.moved,
                        None => return,
                    },
                    Elem::BarRest { staff, bar } | Elem::Clef { staff, bar, .. } | Elem::Change { staff, bar } => &mut self.cell_mut(staff, bar).moved,
                    Elem::Key { bar } | Elem::Time { bar } | Elem::Number { bar } | Elem::Jump { bar, .. } => &mut self.bar_mut(bar).moved,
                    _ => &mut self.meta.moved,
                };
                let [mut x, mut y] = moved(map, &key);
                f(&mut x, &mut y);
                if x.abs() < 1e-3 && y.abs() < 1e-3 {
                    map.remove(&key);
                } else {
                    map.insert(key, [x, y]);
                }
            }
        }
    }
    /// Move things by hand, in staff spaces. A chord moves once, however many of its notes are chosen.
    pub fn shift(&mut self, v: &[Elem], dx: f32, dy: f32) {
        let mut seen = HashSet::new();
        for e in v {
            if let Elem::Note { ev, .. } = e {
                if !seen.insert(*ev) {
                    continue;
                }
            }
            let (h, v) = free(*e);
            let (dx, dy) = (if h { dx } else { 0.0 }, if v { dy } else { 0.0 });
            if (dx, dy) != (0.0, 0.0) {
                self.place(*e, |x, y| {
                    *x += dx;
                    *y += dy;
                });
            }
        }
    }
    /// How far a thing was moved. None when it can't be.
    pub fn shift_of(&self, e: Elem) -> Option<[f32; 2]> {
        let small = |m: &Moved| key_of(e).map(|k| moved(m, &k));
        match e {
            Elem::Mark { staff, bar, id } => self.cell(staff, bar).marks.iter().find(|m| m.id == id).map(|m| [m.dx, m.dy]),
            Elem::Span { id } => self.spans.iter().find(|m| m.id == id).map(|m| [m.dx, m.dy]),
            Elem::Tempo { bar, id } => self.bars[bar].tempos.iter().find(|m| m.id == id).map(|m| [m.dx, m.dy]),
            Elem::Rehearsal { bar } => self.bars[bar].rehearsal.as_ref().map(|m| [m.dx, m.dy]),
            Elem::Extra { staff, bar, voice, ev, .. } | Elem::Grace { staff, bar, voice, ev } | Elem::Lyric { staff, bar, voice, ev, .. } => self.find_event(staff, bar, voice, ev).and_then(|x| small(&x.1.moved)),
            Elem::Note { staff, bar, voice, ev, .. } | Elem::Rest { staff, bar, voice, ev } => self.find_event(staff, bar, voice, ev).map(|x| [x.1.dx, x.1.dy]),
            Elem::BarRest { staff, bar } | Elem::Clef { staff, bar, .. } | Elem::Change { staff, bar } => small(&self.cell(staff, bar).moved),
            Elem::Key { bar } | Elem::Time { bar } | Elem::Number { bar } | Elem::Jump { bar, .. } => small(&self.bars[bar].moved),
            Elem::Meta(_) => small(&self.meta.moved),
            Elem::Name { staff } => Some(moved(&self.meta.moved, &format!("name{}", self.staves[staff].id))),
            Elem::Tuning { staff } => Some(moved(&self.meta.moved, &format!("tuning{}", self.staves[staff].id))),
            Elem::Barline { .. } | Elem::Repeat { .. } => None,
        }
    }
    /// Put things back where VillaWolf would place them.
    pub fn put_back(&mut self, v: &[Elem]) {
        for e in v {
            match *e {
                Elem::Note { staff, bar, voice, ev, .. } | Elem::Rest { staff, bar, voice, ev } => {
                    if let Some(e) = self.event_mut(staff, bar, voice, ev) {
                        (e.dx, e.dy, e.stem, e.beam, e.sub) = (0.0, 0.0, 0, BeamMode::Auto, false);
                        e.moved.retain(|k, _| k.starts_with("lyric") || k == "grace");
                    }
                }
                Elem::Span { id } => self.spans.iter_mut().filter(|m| m.id == id).for_each(|m| (m.dx, m.dy, m.side, m.bend) = (0.0, 0.0, 0, Bend::default())),
                Elem::Barline { bar } => {
                    for b in [bar, bar + 1] {
                        if self.bars.get(b).is_some_and(|b| b.stretch != 1.0) {
                            self.bar_mut(b).stretch = 1.0;
                        }
                    }
                }
                Elem::Extra { staff, bar, voice, ev, what } if what.pulls() => {
                    if let Some(e) = self.event_mut(staff, bar, voice, ev) {
                        e.moved.retain(|k, _| k.trim_end_matches(['a', 'b']) != what.key());
                    }
                }
                // Only what was moved, so nothing else is copied.
                e if self.shift_of(e).is_some_and(|d| d != [0.0; 2]) => self.place(e, |x, y| (*x, *y) = (0.0, 0.0)),
                _ => {}
            }
        }
    }
}

// ---------------------------------------------------------------- bar lines, systems and staves

/// Something of the page itself that was taken hold of.
#[derive(Clone, Debug)]
pub enum Grip {
    /// The bars on both sides of a bar line and the width of each that can give, in mm.
    Bar { left: (usize, f32), right: Option<(usize, f32)>, sys: (usize, usize) },
    /// The end of a system: how far in it stands now, and how far it may go.
    Edge { b0: usize, left: bool, now: f32, lo: f32, hi: f32, last: bool },
    /// Staves, how far up they can go, and where the first of them stands: bar, staff, page, height.
    Staff { rows: Vec<Row>, up: f32, at: (usize, usize, usize, f32) },
}
#[derive(Clone, Debug)]
pub struct Row {
    this: Gap,
    /// What stays in its place when only this staff moves.
    next: Option<Gap>,
}
#[derive(Clone, Debug)]
struct Gap {
    bars: (usize, usize),
    staff: Id,
    now: f32,
}
/// Room above a staff in the system of these bars.
fn set_gap(p: &mut PageSetup, strip: bool, g: &Gap, by: f32) {
    let v = g.now + by;
    let on = v.abs() > 0.04;
    if strip {
        p.gaps_strip.remove(&g.staff);
        if on {
            p.gaps_strip.insert(g.staff, v);
        }
        return;
    }
    clear_gaps(p, g.bars, &|id| id == g.staff);
    if on {
        p.gaps.entry(g.bars.0).or_default().insert(g.staff, v);
    }
}
fn clear_gaps(p: &mut PageSetup, bars: (usize, usize), which: &dyn Fn(Id) -> bool) {
    p.gaps.range_mut(bars.0..bars.1.max(bars.0)).for_each(|g| g.1.retain(|id, _| !which(*id)));
    p.gaps.retain(|_, g| !g.is_empty());
}
pub fn setup_of(s: &mut Score, sh: Showing) -> &mut PageSetup {
    if let Showing::Part(id) = sh {
        if let Some(i) = s.parts.iter().position(|p| p.id == id) {
            return &mut s.parts[i].setup;
        }
    }
    &mut s.setup
}

impl App {
    /// Whether a passage takes in every staff on view.
    pub fn takes_all(&self, r: &Range) -> bool {
        let v = self.view().staves;
        v.iter().min().is_some_and(|a| r.s0 <= *a) && v.iter().max().is_some_and(|b| r.s1 >= *b)
    }
    /// Take hold of a bar line. The last one of a line is the end of the system.
    pub fn grip_bar(&self, bar: usize) -> Option<Grip> {
        let (_, sys, sb) = self.layout.find(bar)?;
        if bar + 1 >= sys.b1 && !self.strip {
            return self.grip_edge(sys.b0, false);
        }
        let right = if self.strip { None } else { sys.bars.iter().find(|b| b.bar == sb.bar + sb.n).map(|b| (b.bar, b.flex)) };
        Some(Grip::Bar { left: (sb.bar, sb.flex), right, sys: (sys.b0, sys.b1) })
    }
    pub fn grip_edge(&self, b0: usize, left: bool) -> Option<Grip> {
        if self.strip {
            return None;
        }
        let l = &self.layout;
        let (pg, sys, _) = l.find(b0)?;
        let su = self.setup();
        let e = su.edges.get(&sys.b0).copied().unwrap_or_default();
        let last = sys.b1 >= self.s().bars.len();
        let margin = if left { su.margins[3] } else { su.margins[1] };
        // A short last line ends before the margin on its own.
        let gap = if last { ((l.pages[pg].w - su.margins[1] - sys.x1) / l.sp).max(0.0) } else { 0.0 };
        let now = if left { e.left } else { e.right.unwrap_or(gap) };
        let hi = now + ((sys.x1 - sys.x0) / l.sp - 20.0).max(0.0);
        Some(Grip::Edge { b0: sys.b0, left, now, lo: (1.0 - margin / l.sp).min(0.0), hi, last })
    }
    /// Take hold of a staff in the system of a bar, or of the whole selection it is part of.
    pub fn grip_staff(&self, staff: usize, bar: usize) -> Option<Grip> {
        let l = &self.layout;
        let here = |r: &Range, y: &Sys| y.b0 <= r.b.0 && r.b > (y.b0, 0) && y.b1 > r.a.0;
        let sel = match &self.sel {
            Sel::Range(r) if (r.s0..=r.s1).contains(&staff) && l.find(bar).is_some_and(|f| here(r, f.1)) => Some(r),
            _ => None,
        };
        let su = self.setup();
        let all: Vec<(usize, &Sys)> = l.pages.iter().enumerate().flat_map(|(i, p)| p.systems.iter().map(move |s| (i, s))).collect();
        let gap = |sys: &Sys, ix: usize| {
            let staff = self.s().staves[ix].id;
            let now = if self.strip { su.gaps_strip.get(&staff).copied().unwrap_or(0.0) } else { su.gap(sys.b0, sys.b1, staff) };
            Gap { bars: (sys.b0, sys.b1), staff, now }
        };
        let mut up = f32::MAX;
        let mut at = None;
        let mut rows = vec![];
        for (k, (page, sys)) in all.iter().enumerate() {
            let r = match sel {
                Some(r) if here(r, sys) => sys.staves.iter().position(|q| (r.s0..=r.s1).contains(&q.ix)),
                None if (sys.b0..sys.b1).contains(&bar) => sys.staves.iter().position(|q| q.ix == staff),
                _ => None,
            };
            let Some(r) = r else { continue };
            let end = |s: &Sys| s.staves.last().map_or(0.0, |q| q.y + q.height());
            let before = if r > 0 {
                sys.staves[r - 1].y + sys.staves[r - 1].height() + l.sp
            } else if k > 0 && all[k - 1].0 == *page {
                end(all[k - 1].1) + l.sp
            } else {
                4.0 * l.sp
            };
            up = up.min((sys.staves[r].y - before) / l.sp);
            let next = match sys.staves.get(r + 1) {
                Some(q) => Some(gap(sys, q.ix)),
                None => all.get(k + 1).filter(|n| n.0 == *page).map(|n| gap(n.1, n.1.staves[0].ix)),
            };
            at = at.or(Some((sys.b0, sys.staves[r].ix, *page, sys.staves[r].y)));
            rows.push(Row { this: gap(sys, sys.staves[r].ix), next });
        }
        Some(Grip::Staff { rows, up: up.max(0.0), at: at? })
    }
    /// Move what was taken hold of, `d` spaces from where it stood in `base`.
    pub fn pull(&mut self, base: &Arc<Score>, g: &Grip, d: [f32; 2], alone: bool) {
        let (sh, strip, sp) = (self.showing, self.strip, self.layout.sp);
        match g.clone() {
            Grip::Bar { left, right, sys } => {
                let (l, r) = (base.bars[left.0].stretch, right.map(|r| base.bars[r.0].stretch));
                // How far each bar can give before it reaches its limits.
                let lim = |st: f32, flex: f32| ((STRETCH.0 / st - 1.0) * flex, (STRETCH.1 / st - 1.0) * flex);
                let (mut lo, mut hi) = lim(l, left.1);
                if let (Some(r), Some(st)) = (right, r) {
                    let (a, b) = lim(st, r.1);
                    (lo, hi) = (lo.max(-b), hi.min(-a));
                }
                let mm = (d[0] * sp).clamp(lo.min(0.0), hi.max(0.0));
                let go = move |s: &mut Score, pin: bool| {
                    s.bar_mut(left.0).stretch = l * (1.0 + mm / left.1.max(0.01));
                    if let (Some(q), Some(st)) = (right, r) {
                        s.bar_mut(q.0).stretch = st * (1.0 - mm / q.1.max(0.01));
                    }
                    if pin {
                        let b = &mut setup_of(s, sh).breaks;
                        if sys.0 > 0 {
                            b.entry(sys.0 - 1).or_insert(Break::System);
                        }
                        b.entry(sys.1 - 1).or_insert(Break::System);
                    }
                };
                self.drag_from(base, "Move bar line", |s| go(s, false));
                self.ensure_layout();
                // The same bars stay together on this line.
                if !strip && self.layout.find(left.0).is_some_and(|f| (f.1.b0, f.1.b1) != sys) {
                    self.drag_from(base, "Move bar line", |s| go(s, true));
                }
            }
            Grip::Edge { b0, left, now, lo, hi, last } => {
                let mut v = (now + if left { d[0] } else { -d[0] }).clamp(lo, hi.max(lo));
                if v.abs() < 0.6 {
                    v = 0.0; // the margin holds on to it
                }
                let go = move |s: &mut Score, pin: bool| {
                    let p = setup_of(s, sh);
                    let mut e = p.edges.remove(&b0).unwrap_or_default();
                    if left {
                        e.left = v;
                    } else {
                        e.right = (v != 0.0 || last).then_some(v);
                    }
                    if e != Edges::default() {
                        p.edges.insert(b0, e);
                    }
                    if pin {
                        p.breaks.entry(b0 - 1).or_insert(Break::System);
                    }
                };
                self.drag_from(base, "Move end of system", |s| go(s, false));
                self.ensure_layout();
                if b0 > 0 && self.layout.find(b0).is_some_and(|f| f.1.b0 != b0) {
                    self.drag_from(base, "Move end of system", |s| go(s, true));
                }
            }
            Grip::Staff { rows, up, at } => {
                let dy = d[1].max(-up);
                let go = |s: &mut Score, dy: f32| {
                    let p = setup_of(s, sh);
                    for r in &rows {
                        set_gap(p, strip, &r.this, dy);
                        if let (true, Some(n)) = (alone, &r.next) {
                            set_gap(p, strip, n, -dy);
                        }
                    }
                };
                self.drag_from(base, "Move staves", |s| go(s, dy));
                self.ensure_layout();
                // On a full page the other staves close up a little, and this one with them.
                let now = self.layout.find(at.0).filter(|f| f.0 == at.2).and_then(|f| f.1.staves.iter().find(|q| q.ix == at.1).map(|q| (q.y - at.3) / sp));
                if let Some(now) = now.filter(|n| (n - dy).abs() > 0.05 && n / dy > 0.4) {
                    self.drag_from(base, "Move staves", |s| go(s, (dy * dy / now).max(-up)));
                }
            }
        }
    }
    /// The same from the keyboard, as one step.
    pub fn pull_once(&mut self, g: Option<Grip>, d: [f32; 2]) {
        if let (Some(g), Some(base)) = (g, self.score.clone()) {
            self.pull(&base, &g, d, false);
            self.drag_done(&base);
        }
    }
    pub fn move_staves(&mut self, down: f32) {
        self.ensure_layout();
        let Sel::Range(r) = &self.sel else { return };
        let g = self.grip_staff(r.s0, r.a.0);
        self.pull_once(g, [0.0, down]);
    }
    /// Put hand-moved things back where VillaWolf would place them.
    pub fn reset_position(&mut self) {
        let (sh, strip) = (self.showing, self.strip);
        self.ensure_layout();
        match self.sel.clone() {
            Sel::None => self.warn("Select what should go back to its place."),
            Sel::Items(v) => {
                // The last bar line of a line carries the ends of that system.
                let ends: Vec<usize> = v.iter().filter_map(|e| if let Elem::Barline { bar } = e { self.layout.find(*bar).filter(|f| f.1.b1 == bar + 1).map(|f| f.1.b0) } else { None }).collect();
                self.edit("Reset position", |s| {
                    s.put_back(&v);
                    ends.iter().for_each(|b| {
                        setup_of(s, sh).edges.remove(b);
                    });
                });
            }
            Sel::Range(r) => {
                let all = self.takes_all(&r);
                let systems: Vec<(usize, usize)> = self.layout.pages.iter().flat_map(|p| &p.systems).filter(|y| y.b0 <= r.b.0 && y.b1 > r.a.0).map(|y| (y.b0, y.b1)).collect();
                self.edit("Reset position", |s| {
                    let v = contents(s, &r, all);
                    s.put_back(&v);
                    let ids: Vec<Id> = s.staves[r.s0..=r.s1].iter().map(|x| x.id).collect();
                    let p = setup_of(s, sh);
                    for b in systems {
                        clear_gaps(p, b, &|id| ids.contains(&id));
                        if all {
                            p.edges.remove(&b.0);
                        }
                    }
                    if strip {
                        p.gaps_strip.retain(|id, _| !ids.contains(id));
                    }
                });
            }
        }
    }
}
