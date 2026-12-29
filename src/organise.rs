//! "Organise layout": makes a passage, or the whole score, look like an engraved edition. It
//! clears what was pushed about by hand and marks the bars as organised; the engraver then gives
//! those bars comfortable lines, lets sections and phrases begin on a new line, puts the air
//! between families and systems, and keeps dynamics on one level. Because the engraver does the
//! work, the page stays tidy when notes change later. Line breaks made or locked by hand stay.

use crate::app::{App, Sel, Showing};
use crate::draw::Elem;
use crate::engrave::{layout, Layout};
use crate::model::*;
use crate::place::{contents, setup_of};

/// Things that stand in rows above and below the staff. Notes, slurs and fingerings keep the
/// shape they were given.
fn in_rows(s: &Score, e: &Elem) -> bool {
    match e {
        Elem::Span { id } => s.spans.iter().any(|x| x.id == *id && !matches!(x.kind, SpanKind::Slur | SpanKind::GlissLine | SpanKind::GlissWavy)),
        Elem::Mark { .. } | Elem::Lyric { .. } | Elem::Tempo { .. } | Elem::Rehearsal { .. } | Elem::Jump { .. } | Elem::Number { .. } | Elem::Change { .. } => true,
        _ => false,
    }
}
fn runs_over(l: &Layout, p: &PageSetup) -> bool {
    l.pages.iter().flat_map(|g| &g.systems).any(|y| y.staves.last().is_some_and(|q| q.y + q.height() > p.h - p.margins[2] + 1.0))
}

impl App {
    /// The lines of music the selection touches: first bar and the bar after the last.
    fn touched(&self) -> Option<(usize, usize)> {
        let (a, b) = self.bar_range()?;
        Some((self.layout.find(a)?.1.b0, self.layout.find(b)?.1.b1))
    }
    pub fn organise(&mut self) {
        let sh = self.showing;
        // In the continuous view there are no lines to go by, only the bars themselves.
        self.ensure_layout();
        let count = self.s().bars.len();
        let r = if let Sel::Range(r) = &self.sel { Some(r.clone()) } else { None };
        let some = r.as_ref().and(self.touched()).map(|(a, b)| if self.strip { self.bar_range().map_or((a, b), |r| (r.0, r.1 + 1)) } else { (a, b) }).map(|(a, b)| (a, b.min(count)));
        let (a, b) = some.unwrap_or((0, count));
        let whole = (a, b) == (0, count);
        // A line that begins and ends at a break made by hand is locked: its bars keep their widths.
        let br = &self.setup().breaks;
        let fixed = |i: usize| i == 0 || i == count || br.contains_key(&(i - 1));
        let mut locked = vec![false; count];
        let mut lines = 0;
        if !self.strip && !br.is_empty() {
            for y in self.layout.pages.iter().flat_map(|p| &p.systems).filter(|y| y.b0 >= a && y.b1 <= b && fixed(y.b0) && fixed(y.b1)) {
                locked[y.b0..y.b1].fill(true);
                lines += 1;
            }
        }
        let view = self.view().staves;
        let (s0, s1) = r.as_ref().filter(|_| some.is_some()).map_or((*view.iter().min().unwrap(), *view.iter().max().unwrap()), |r| (r.s0, r.s1));
        let area = crate::app::Range { s0, s1, a: (a, 0), b: (b, 0) };
        let all = r.is_none() || self.takes_all(&area);
        let mine: Vec<Id> = view.iter().map(|i| self.s().staves[*i].id).collect();
        self.edit("Organise layout", |s| {
            for e in contents(s, &area, all).into_iter().filter(|e| (s0..=s1).contains(&staff_of(e).unwrap_or(s0))) {
                if !in_rows(s, &e) {
                    continue;
                }
                if let Some([_, y]) = s.shift_of(e).filter(|d| d[1] != 0.0) {
                    s.shift(&[e], 0.0, -y);
                }
                // A hairpin pulled askew lies flat again.
                if let Elem::Span { id } = e {
                    s.spans.iter_mut().filter(|x| x.id == id).for_each(|x| (x.bend.a[1], x.bend.b[1]) = (0.0, 0.0));
                }
            }
            for i in (a..b).filter(|i| !locked[*i]) {
                if s.bars[i].stretch != 1.0 {
                    s.bar_mut(i).stretch = 1.0;
                }
            }
            if whole {
                s.style.avoid_collisions = true;
                if sh == Showing::Full {
                    s.staves.iter_mut().for_each(|x| x.extra_gap = 0.0);
                }
            }
            let p = setup_of(s, sh);
            p.gaps.range_mut(a..b).for_each(|g| g.1.retain(|id, _| !mine.contains(id)));
            p.gaps.retain(|_, g| !g.is_empty());
            p.edges.retain(|i, _| *i < a || *i >= b);
            p.neat.extend(a..b);
            if whole {
                p.justify = true;
                p.staff_gap = p.staff_gap.clamp(4.5, 7.0);
                p.system_gap = p.system_gap.clamp(9.0, 14.0);
            }
        });
        // A system taller than its page needs smaller staves.
        let mut smaller = None;
        if whole {
            let mut v = self.view();
            v.strip = false;
            let was = v.setup.staff_mm;
            while v.setup.staff_mm > 3.0 && runs_over(&layout(self.s(), &v), &v.setup) {
                v.setup.staff_mm = (v.setup.staff_mm * 0.95).max(3.0);
            }
            if v.setup.staff_mm < was {
                let mm = (v.setup.staff_mm * 10.0).floor() / 10.0;
                self.edit_quietly(|s| setup_of(s, sh).staff_mm = mm);
                smaller = Some(mm);
            }
        }
        self.reveal = true;
        let num = |a: &App, i: usize| crate::staffdraw::bar_number(a.s(), i);
        let mut t = if whole { "The layout is organised.".to_string() } else { format!("Bars {}–{} are organised.", num(self, a), num(self, b - 1)) };
        if lines > 0 {
            t += &format!(" {lines} locked line{} kept {} bars. Unlock frees them.", if lines == 1 { "" } else { "s" }, if lines == 1 { "its" } else { "their" });
        }
        if let Some(mm) = smaller {
            t += &format!(" The staves are {mm} mm now, so that every system fits its page.");
        }
        if self.strip {
            t += " You will see it in page view.";
        }
        self.say(&t);
    }
}
fn staff_of(e: &Elem) -> Option<usize> {
    match *e {
        Elem::Mark { staff, .. } | Elem::Lyric { staff, .. } | Elem::Change { staff, .. } => Some(staff),
        _ => None,
    }
}
