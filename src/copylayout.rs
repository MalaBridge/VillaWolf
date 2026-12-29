//! Carrying a layout over: from one page to others of the same score or part, and from one part to
//! other parts. A page hands on how many bars stand on each line, how many lines on the page, and
//! what was moved by hand; a part hands on its whole page set-up.

use crate::app::{App, Showing};
use crate::engrave::{layout, Page, View};
use crate::model::*;
use crate::place::setup_of;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Which pages take over the layout.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pages {
    After,
    Others,
    One(usize),
}
/// The layout of one page.
struct Plan {
    /// Bars on each line. A long rest counts as one.
    lines: Vec<usize>,
    gaps: Vec<BTreeMap<Id, f32>>,
    edges: Vec<Option<Edges>>,
    neat: bool,
}
impl Plan {
    fn of(p: &Page, su: &PageSetup, staves: &[Id]) -> Plan {
        let gaps = p.systems.iter().map(|y| staves.iter().map(|id| (*id, su.gap(y.b0, y.b1, *id))).filter(|g| g.1 != 0.0).collect()).collect();
        Plan {
            lines: p.systems.iter().map(|y| y.bars.len()).collect(),
            gaps,
            edges: p.systems.iter().map(|y| su.edges.get(&y.b0).copied()).collect(),
            neat: p.systems.iter().any(|y| su.is_neat(y.b0, y.b1)),
        }
    }
}
/// Lines and pages that had to be shorter than planned, by their first bar.
#[derive(Default)]
struct Caps {
    lines: HashMap<usize, usize>,
    pages: HashMap<usize, usize>,
}
/// First bar, the bar after the last, and the place on the page.
type Line = (usize, usize, usize);

/// Share out the bars from `a` to `z` in pages like the plan.
fn share(units: &[(usize, usize)], (a, z): (usize, usize), plan: &Plan, caps: &Caps, once: bool) -> Vec<Vec<Line>> {
    let us: Vec<(usize, usize)> = units.iter().copied().filter(|u| u.0 >= a && u.0 < z).collect();
    let mut out: Vec<Vec<Line>> = vec![];
    let mut i = 0;
    while i < us.len() && !(once && !out.is_empty()) {
        let most = caps.pages.get(&us[i].0).copied().unwrap_or(usize::MAX);
        let mut page = vec![];
        for (k, want) in plan.lines.iter().enumerate().take(most) {
            let left = us.len() - i;
            if left == 0 {
                break;
            }
            let cap = caps.lines.get(&us[i].0).copied().unwrap_or(usize::MAX);
            // The last two lines share what would leave the very last one nearly empty.
            let n = if !once && left > *want && 2 * left < 3 * want { left.div_ceil(2) } else { *want };
            let n = n.min(cap).clamp(1, left);
            let end = us[i + n - 1];
            page.push((us[i].0, end.0 + end.1, k));
            i += n;
        }
        out.push(page);
    }
    out
}

impl App {
    /// The page the selection is on.
    pub fn page_here(&mut self) -> usize {
        self.ensure_layout();
        self.bar_range().and_then(|r| self.layout.find(r.0)).map_or(0, |f| f.0)
    }
    /// The layout of what is on screen, in pages even while it scrolls in one line.
    pub fn in_pages(&self) -> crate::engrave::Layout {
        layout(self.s(), &View { strip: false, ..self.view() })
    }
    pub fn copy_page(&mut self, from: usize, to: Pages) {
        let l = self.in_pages();
        let count = self.s().bars.len();
        let Some(page) = l.pages.get(from).filter(|p| !p.systems.is_empty()) else { return self.warn("There is no such page.") };
        let ends = |p: &Page| (p.systems[0].b0, p.systems.last().unwrap().b1);
        let (f0, f1) = ends(page);
        let areas = match to {
            Pages::After => vec![(f1, count)],
            Pages::Others => vec![(0, f0), (f1, count)],
            Pages::One(p) => match l.pages.get(p).filter(|q| !q.systems.is_empty()) {
                Some(_) if p == from => return self.warn("Choose another page than the one to copy."),
                Some(q) => {
                    let a = ends(q).0;
                    vec![(a, if a < f0 { f0 } else { count })]
                }
                None => return self.warn("There is no such page."),
            },
        };
        let areas: Vec<_> = areas.into_iter().filter(|a| a.0 < a.1).collect();
        if areas.is_empty() {
            return self.warn("There are no other pages to copy it to.");
        }
        let once = matches!(to, Pages::One(_));
        let mut v = View { strip: false, ..self.view() };
        let ids: Vec<Id> = v.staves.iter().map(|i| self.s().staves[*i].id).collect();
        let old = v.setup.clone();
        let plan = Plan::of(page, &old, &ids);
        // Bars, with long rests as they fall without any breaks.
        v.setup.breaks.clear();
        let units: Vec<(usize, usize)> = layout(self.s(), &v).pages.iter().flat_map(|p| &p.systems).flat_map(|y| &y.bars).map(|b| (b.bar, b.n)).collect();
        let own: Vec<Line> = page.systems.iter().enumerate().map(|(k, y)| (y.b0, y.b1, k)).collect();
        let mut caps = Caps::default();
        let mut short = false;
        for _ in 0..100 {
            let made: Vec<Vec<Line>> = areas.iter().flat_map(|a| share(&units, *a, &plan, &caps, once)).collect();
            let mut p = old.clone();
            for g in &made {
                let (a, b) = (g[0].0, g.last().unwrap().1);
                let out = |i: &usize| *i < a || *i >= b;
                p.breaks.retain(|i, _| out(i));
                p.whole.retain(|i, _| out(i));
                p.gaps.retain(|i, _| out(i));
                p.edges.retain(|i, _| out(i));
                p.neat.retain(out);
                for &(x, y, k) in g {
                    if !plan.gaps[k].is_empty() {
                        p.gaps.insert(x, plan.gaps[k].clone());
                    }
                    if let Some(e) = plan.edges[k] {
                        p.edges.insert(x, e);
                    }
                    if plan.neat {
                        p.neat.extend(x..y);
                    }
                }
            }
            // The page that was copied stays exactly as it is.
            for g in made.iter().chain([&own]) {
                for (k, line) in g.iter().enumerate() {
                    if line.1 < count {
                        p.breaks.insert(line.1 - 1, if k + 1 == g.len() { Break::Page } else { Break::System });
                    }
                }
                p.spread.insert(g.last().unwrap().1 - 1);
                if g[0].0 > 0 {
                    p.breaks.insert(g[0].0 - 1, Break::Page);
                    p.spread.insert(g[0].0 - 1);
                }
            }
            v.setup = p;
            // Music that is denser than on the copied page gets fewer bars on a line, or lines on a page.
            let l = layout(self.s(), &v);
            let mut fine = true;
            'look: for g in &made {
                for line in g {
                    let Some((_, y, _)) = l.find(line.0) else { continue };
                    if y.b1 < line.1 {
                        caps.lines.insert(line.0, y.bars.len());
                        fine = false;
                        break 'look;
                    }
                }
                let at = l.find(g[0].0).map(|f| f.0);
                let fit = g.iter().filter(|x| l.find(x.0).map(|f| f.0) == at).count();
                if fit < g.len() {
                    caps.pages.insert(g[0].0, fit.max(1));
                    fine = false;
                    break 'look;
                }
            }
            if fine {
                break;
            }
            short = true;
        }
        let new = v.setup;
        self.edit_setup("Copy page layout", |p| *p = new);
        self.reveal = true;
        let n = from + 1;
        let mut t = match to {
            Pages::After => format!("The pages after page {n} have its layout now."),
            Pages::Others => format!("The other pages have the layout of page {n} now."),
            Pages::One(p) => format!("Page {} has the layout of page {n} now.", p + 1),
        };
        if short {
            t += " Where the music is denser, fewer bars or lines fit.";
        }
        self.say(&t);
    }
    /// Give parts the page set-up of another one. `breaks`: with its breaks and what was moved by hand.
    pub fn copy_part(&mut self, from: Id, to: &BTreeSet<Id>, breaks: bool) {
        let s = self.s();
        let Some(src) = s.parts.iter().find(|p| p.id == from) else { return };
        let ids = |p: &Part| -> Vec<Id> { s.staves_of(&p.players).into_iter().map(|i| s.staves[i].id).collect() };
        let (setup, mine, name) = (src.setup.clone(), ids(src), src.name.clone());
        let mut new: Vec<(Id, PageSetup)> = vec![];
        for p in s.parts.iter().filter(|p| p.id != from && to.contains(&p.id)) {
            let staves = s.staves_of(&p.players);
            let mut q = setup.clone();
            if breaks {
                // Staves answer to each other by their place in the part.
                let theirs = ids(p);
                let other = |id: &Id| mine.iter().position(|m| m == id).and_then(|i| theirs.get(i)).copied();
                q.gaps.values_mut().for_each(|g| *g = g.iter().filter_map(|(id, v)| Some((other(id)?, *v))).collect());
                q.gaps.retain(|_, g| !g.is_empty());
                q.gaps_strip = q.gaps_strip.iter().filter_map(|(id, v)| Some((other(id)?, *v))).collect();
                // A break in the middle of a long rest would cut it in two.
                let blank = |b: usize| b < s.bars.len() && staves.iter().all(|&i| s.cell(i, b).is_blank());
                let cuts = |b: &usize| q.multirest && blank(*b) && blank(b + 1);
                q.breaks.retain(|b, _| !cuts(b));
                q.whole.retain(|b, _| !cuts(b));
            } else {
                let o = p.setup.clone();
                (q.breaks, q.whole, q.gaps, q.gaps_strip, q.edges, q.spread) = (o.breaks, o.whole, o.gaps, o.gaps_strip, o.edges, o.spread);
            }
            new.push((p.id, q));
        }
        if new.is_empty() {
            return self.warn("Choose the parts that should look the same.");
        }
        let n = new.len();
        self.edit("Copy part layout", |s| {
            for (id, q) in new {
                *setup_of(s, Showing::Part(id)) = q;
            }
        });
        self.say(&format!("{n} part{} now ha{} the layout of {name}.", if n == 1 { "" } else { "s" }, if n == 1 { "s" } else { "ve" }));
    }
}
