//! What a part has for itself. Parts are views of the score, so by default every change goes both
//! ways. A bar or a line that was changed for one part only is kept beside the part, and changes
//! places with the score's version while the part is on the page.

use crate::app::{App, Sel, Showing};
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Own {
    #[serde(skip_serializing_if = "is_def")]
    pub cells: Vec<OwnCell>,
    #[serde(skip_serializing_if = "is_def")]
    pub spans: Vec<OwnSpan>,
}
/// While the part is on the page this holds the score's version, otherwise the part's.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct OwnCell {
    pub staff: Id,
    pub bar: usize,
    pub cell: Arc<Cell>,
}
/// None: the line isn't there at all.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct OwnSpan {
    pub id: Id,
    pub span: Option<Span>,
}
impl Own {
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty() && self.spans.is_empty()
    }
}

fn lengths(c: &Cell) -> Vec<Tick> {
    c.voices.iter().filter(|v| !v.is_empty()).map(|v| v.iter().map(|e| e.ticks()).sum()).collect()
}
/// The part's version of a bar after the score's version changed from `old` to `new`: what only
/// the part had stays, and where both changed the same thing the score is followed.
fn merge(own: &Cell, old: &Cell, new: &Cell) -> Cell {
    let mut out = new.clone();
    for v in 0..4 {
        let (o, a, z) = (&own.voices[v], &old.voices[v], &new.voices[v]);
        let same = |x: &[Event], y: &[Event]| x.len() == y.len() && x.iter().zip(y).all(|(p, q)| p.id == q.id && p.ticks() == q.ticks());
        if a == z {
            out.voices[v] = o.clone();
        } else if same(o, a) && same(a, z) {
            out.voices[v] = (0..z.len()).map(|i| if a[i] == z[i] { o[i].clone() } else { z[i].clone() }).collect();
        }
    }
    let by = |c: &Cell, id: Id| c.marks.iter().find(|m| m.id == id).cloned();
    out.marks = new
        .marks
        .iter()
        .filter_map(|m| if by(old, m.id).as_ref() == Some(m) { by(own, m.id) } else { Some(m.clone()) })
        .chain(own.marks.iter().filter(|m| by(old, m.id).is_none() && by(new, m.id).is_none()).cloned())
        .collect();
    if old.clefs == new.clefs {
        out.clefs = own.clefs.clone();
    }
    if old.simile == new.simile {
        out.simile = own.simile;
    }
    if old.moved == new.moved {
        out.moved = own.moved.clone();
    }
    out
}

impl Score {
    /// Give the bars and lines of one part's own their place, or put the score's back.
    fn trade(&mut self, part: Id) {
        let Some(p) = self.parts.iter().position(|p| p.id == part) else { return };
        let mut own = std::mem::take(&mut self.parts[p].own);
        own.cells.retain_mut(|c| {
            let Some(there) = self.staves.iter_mut().find(|s| s.id == c.staff).and_then(|s| s.cells.get_mut(c.bar)) else { return false };
            std::mem::swap(there, &mut c.cell);
            true
        });
        for x in &mut own.spans {
            let at = self.spans.iter().position(|s| s.id == x.id);
            let theirs = x.span.take();
            x.span = match (at, theirs) {
                (Some(i), Some(s)) => Some(std::mem::replace(&mut self.spans[i], s)),
                (Some(i), None) => Some(self.spans.remove(i)),
                (None, Some(s)) => {
                    self.spans.push(s);
                    None
                }
                (None, None) => None,
            };
        }
        self.parts[p].own = own;
    }
    /// The music as this part has it, or as the score has it.
    pub fn placed_for(&self, part: Option<Id>) -> Score {
        let mut s = self.clone();
        if s.placed != part {
            if let Some(p) = s.placed.take() {
                s.trade(p);
            }
            if let Some(p) = part.filter(|id| s.parts.iter().any(|p| p.id == *id && !p.own.is_empty())) {
                s.trade(p);
                s.placed = Some(p);
            }
        }
        s
    }
    /// Work out who gets what was just changed. Returns whether something went to everyone
    /// although it was meant for the part alone.
    fn settle(&mut self, old: &Score, part: Option<Id>, alone: bool) -> bool {
        let alone = alone && part.is_some();
        // The part on the page was taken away: its own bars must not stay in the score.
        if let Some(p) = self.placed.filter(|id| !self.parts.iter().any(|p| p.id == *id)) {
            self.placed = None;
            if let Some(q) = old.parts.iter().find(|q| q.id == p) {
                self.parts.push(q.clone());
                self.trade(p);
                self.parts.pop();
            }
            return false;
        }
        if !alone && self.parts.iter().all(|p| p.own.is_empty()) {
            return false;
        }
        let meters = |s: &Score| (0..s.bars.len()).map(|b| s.bar_len(b)).collect::<Vec<_>>();
        let len = meters(self);
        // Bars came, went or got another metre: that is always for everyone.
        let shape = len != meters(old) || self.staves.len() != old.staves.len();
        let keep = alone && !shape;
        let here = part.and_then(|id| self.parts.iter().position(|p| p.id == id));
        let mine: Vec<Id> = here.map_or(vec![], |p| self.staves_of(&self.parts[p].players).into_iter().map(|i| self.staves[i].id).collect());
        if shape {
            let known: Vec<Id> = self.staves.iter().map(|s| s.id).collect();
            for (i, p) in self.parts.iter_mut().enumerate() {
                p.own.cells.retain(|c| known.contains(&c.staff) && c.bar < len.len() && (Some(i) == here || lengths(&c.cell).iter().all(|l| *l == len[c.bar])));
                p.own.spans.retain(|x| x.span.as_ref().map_or(true, |s| known.contains(&s.staff)));
            }
        }
        if len.len() == old.bars.len() {
            for si in 0..self.staves.len() {
                let id = self.staves[si].id;
                let Some(was) = old.staves.iter().find(|s| s.id == id && s.mirror.is_none()) else { continue };
                for b in 0..len.len() {
                    let (a, z) = (was.cells[b].clone(), self.staves[si].cells[b].clone());
                    if Arc::ptr_eq(&a, &z) || a == z {
                        continue;
                    }
                    let mut score_had = a.clone();
                    if let Some(p) = here.filter(|_| mine.contains(&id)) {
                        let own = &mut self.parts[p].own.cells;
                        let at = own.iter().position(|c| c.staff == id && c.bar == b);
                        if keep {
                            match at {
                                Some(i) if own[i].cell == z => drop(own.remove(i)),
                                Some(_) => {}
                                None => own.push(OwnCell { staff: id, bar: b, cell: a }),
                            }
                            continue;
                        }
                        // The score takes over the bar as it stands here.
                        if let Some(i) = at {
                            score_had = own.remove(i).cell;
                        }
                    }
                    for (_, q) in self.parts.iter_mut().enumerate().filter(|q| Some(q.0) != here) {
                        q.own.cells.retain_mut(|c| {
                            if c.staff != id || c.bar != b {
                                return true;
                            }
                            let m = merge(&c.cell, &score_had, &z);
                            let fits = lengths(&m).iter().all(|l| *l == len[b]);
                            c.cell = Arc::new(m);
                            fits && c.cell != z
                        });
                    }
                }
            }
            let mut ids: Vec<Id> = old.spans.iter().chain(&self.spans).filter(|x| !x.kind.system()).map(|x| x.id).collect();
            ids.sort();
            ids.dedup();
            for id in ids {
                let find = |v: &[Span]| v.iter().find(|x| x.id == id).cloned();
                let (a, z) = (find(&old.spans), find(&self.spans));
                if a == z {
                    continue;
                }
                let on = a.as_ref().or(z.as_ref()).unwrap().staff;
                if let Some(p) = here.filter(|_| mine.contains(&on)) {
                    let own = &mut self.parts[p].own.spans;
                    let at = own.iter().position(|x| x.id == id);
                    match (keep, at) {
                        (true, Some(i)) if own[i].span == z => drop(own.remove(i)),
                        (true, None) => own.push(OwnSpan { id, span: a.clone() }),
                        (true, _) => {}
                        (false, Some(i)) => drop(own.remove(i)),
                        (false, None) => {}
                    }
                    if keep {
                        continue;
                    }
                }
                // A line hidden in a part stays hidden, any other follows the score.
                for (_, q) in self.parts.iter_mut().enumerate().filter(|q| Some(q.0) != here) {
                    q.own.spans.retain(|x| x.id != id || x.span.is_none());
                }
            }
        }
        // A kept bar that the new metre doesn't fit, such as one the part shows as empty: the score
        // has it as it stands here from now on.
        if let Some(p) = here.filter(|_| shape) {
            self.parts[p].own.cells.retain(|c| lengths(&c.cell).iter().all(|l| *l == len[c.bar]));
        }
        if let Some(p) = here.filter(|&p| !self.parts[p].own.is_empty()) {
            self.placed = Some(self.parts[p].id);
        }
        alone && (shape || self.bars != old.bars || self.players != old.players || self.meta != old.meta)
    }
    /// Bars moved along: `to` says where each one is now.
    pub fn shift_own(&mut self, to: impl Fn(usize) -> Option<usize>) {
        for p in &mut self.parts {
            p.own.cells.retain_mut(|c| to(c.bar).map(|b| c.bar = b).is_some());
            p.own.spans.retain_mut(|x| match &mut x.span {
                Some(s) => to(s.b0).zip(to(s.b1)).map(|(a, z)| (s.b0, s.b1) = (a, z)).is_some(),
                None => true,
            });
        }
    }
}

impl App {
    fn part_shown(&self) -> Option<Id> {
        match self.showing {
            Showing::Part(id) => Some(id),
            Showing::Full => None,
        }
    }
    /// After every edit, before the new score is put in place.
    pub fn settle(&mut self, old: &Score, new: &mut Score) {
        let (part, alone) = (self.part_shown(), self.part_only);
        if new.settle(old, part, alone) && !self.toasts.iter().any(|t| t.text.starts_with("Bar lines, keys")) {
            self.say("Bar lines, keys, meters, tempos and players are the same for everyone, so this changed the score too.");
        }
    }
    /// The score's own version goes back in place when the full score is shown, the part's when
    /// the part is.
    pub fn place_own(&mut self) {
        let Some(s) = self.score.clone() else { return };
        let to = self.part_shown().filter(|id| s.parts.iter().any(|p| p.id == *id && !p.own.is_empty()));
        if s.placed == to {
            return;
        }
        let clean = !self.dirty();
        let new = Arc::new(s.placed_for(to));
        if clean {
            self.saved = Some(new.clone());
        }
        self.score = Some(new);
        self.changed();
    }
    /// The score for files: nothing of a part's own in the place of the score's.
    pub fn whole(&self) -> Arc<Score> {
        let s = self.score.as_ref().expect("a score is open");
        if s.placed.is_none() { s.clone() } else { Arc::new(s.placed_for(None)) }
    }
    /// How many bars and lines the part on the page has for itself.
    pub fn own_count(&self) -> usize {
        let Some(id) = self.part_shown() else { return 0 };
        self.s().parts.iter().find(|p| p.id == id).map_or(0, |p| p.own.cells.len() + p.own.spans.len())
    }
    /// Let the selected bars of the part, or all of it, be as in the score again.
    pub fn follow_score(&mut self) {
        let Some(id) = self.part_shown() else { return self.warn("Open the part first.") };
        let bars = match self.sel {
            Sel::Range(_) => self.bar_range(),
            _ => None,
        };
        let n = self.own_count();
        let was = std::mem::replace(&mut self.part_only, false);
        let inside = |b: usize| bars.map_or(true, |r| r.0 <= b && b <= r.1);
        self.edit("Follow the score", |s| {
            let Some(p) = s.parts.iter().position(|p| p.id == id) else { return };
            // Take everything out, forget what was asked for, and put the rest back.
            if s.placed == Some(id) {
                s.trade(id);
            }
            s.placed = None;
            let own = &mut s.parts[p].own;
            own.cells.retain(|c| !inside(c.bar));
            own.spans.retain(|x| x.span.as_ref().map_or(bars.is_some(), |x| !inside(x.b0)));
            if !own.is_empty() {
                s.trade(id);
                s.placed = Some(id);
            }
        });
        self.part_only = was;
        if self.own_count() == n {
            self.never_mind();
            return self.say("Nothing here differs from the score.");
        }
        self.say(if self.own_count() == 0 { "The part is as in the score again." } else { "These bars are as in the score again." });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{Prefs, Range, Words};
    use crate::draw::Elem;
    use crate::edit::{blank, check_sums};

    fn trio() -> App {
        let mut a = App::new(Prefs::default(), true);
        let mut s = blank("t", "", &["flute", "trumpet-bb", "double-bass"], 8, TimeSig::new(4, 4), 0, 100.0);
        for i in 0..3 {
            crate::sample::put_bars(&mut s, i, 0, 0, "c4:q d4:q e4:q f4:q | r:w | r:w | g4:h g4:h");
        }
        a.open_score(s, None, true);
        if a.s().parts.is_empty() {
            a.run("parts.make");
        }
        assert_eq!(a.s().parts.len(), 3);
        a
    }
    fn go(a: &mut App, part: Option<usize>) {
        let to = part.map_or(Showing::Full, |i| Showing::Part(a.s().parts[i].id));
        a.show(to);
        a.ensure_layout();
    }
    /// The part shows a bar as empty that the score has music in, and the metre changes there.
    #[test]
    fn a_new_metre_leaves_a_file_that_opens() {
        let mut a = trio();
        go(&mut a, Some(0));
        a.part_only = true;
        a.edit("clear", |s| {
            let c = s.cell_mut(0, 3);
            c.voices = Default::default();
        });
        a.edit("time", |s| s.set_time(3, TimeSig::new(7, 8)));
        check_sums(a.s()).unwrap();
        check_sums(&a.whole()).unwrap();
        assert!(crate::files::from_text(&crate::files::to_text(&a.whole())).is_ok());
    }
    fn drawn(a: &App, f: impl Fn(&Elem) -> bool) -> bool {
        a.layout.pages.iter().flat_map(|p| &p.items).any(|i| i.elem.as_ref().is_some_and(&f))
    }
    fn bar(a: &mut App, staff: usize, bar: usize) {
        let end = a.s().bar_len(bar);
        a.select(Sel::Range(Range { s0: staff, s1: staff, a: (bar, 0), b: (bar, end) }));
    }
    fn dynamics(a: &App, staff: usize, bar: usize) -> usize {
        a.s().cell(staff, bar).marks.len()
    }

    #[test]
    fn a_style_reaches_every_part() {
        // From the buttons and typed by hand, also where the parts rest.
        for (typed, at) in [(false, 0), (true, 0), (false, 2), (true, 2)] {
            let mut a = trio();
            bar(&mut a, 0, at);
            if typed {
                a.start_typing(Words::Text(TextStyle::Capsule));
                a.typing.as_mut().unwrap().text = "Medium swing".into();
                a.commit_typing(None);
            } else {
                a.run("feel.1");
            }
            let id = a.s().bars[at].tempos.iter().find(|t| t.capsule).expect("a style of the bar").id;
            for p in 0..3 {
                go(&mut a, Some(p));
                assert!(drawn(&a, |e| *e == Elem::Tempo { bar: at, id }), "part {p}, bar {at}, typed: {typed}");
            }
        }
        // A cue is for one player.
        let mut a = trio();
        bar(&mut a, 0, 0);
        a.start_typing(Words::Text(TextStyle::Capsule));
        a.typing.as_mut().unwrap().text = "fill".into();
        a.commit_typing(None);
        assert_eq!((dynamics(&a, 0, 0), a.s().bars[0].tempos.iter().any(|t| t.capsule)), (1, false));
    }
    #[test]
    fn a_part_can_have_something_for_itself() {
        let mut a = trio();
        go(&mut a, Some(1));
        bar(&mut a, 1, 0);
        a.run("dyn.p");
        assert_eq!(a.own_count(), 0, "as always: for both");
        a.run("parts.own");
        bar(&mut a, 1, 3);
        a.run("dyn.ff");
        a.run("pitch.up");
        let high = a.s().cell(1, 3).voices[0][0].notes[0].pitch;
        a.run("span.0");
        assert_eq!((a.own_count(), dynamics(&a, 1, 3), a.s().spans.len()), (2, 1, 1));
        go(&mut a, None);
        assert_eq!((dynamics(&a, 1, 0), dynamics(&a, 1, 3), a.s().spans.len()), (1, 0, 0), "the score has only what was for both");
        assert_ne!(a.s().cell(1, 3).voices[0][0].notes[0].pitch, high);
        // What is saved is the score, with the part's bars beside it.
        go(&mut a, Some(1));
        let text = crate::files::to_text(&a.whole());
        let back = crate::files::from_text(&text).unwrap();
        assert!(back.cell(1, 3).marks.is_empty() && back.parts[1].own.cells.len() == 1);
        assert_eq!(back.placed_for(Some(back.parts[1].id)).cell(1, 3).marks.len(), 1);
        // The score goes on changing the part.
        go(&mut a, None);
        bar(&mut a, 1, 3);
        a.run("dyn.mf");
        let e = a.s().cell(1, 3).voices[0][1].id;
        a.edit("second note", |s| s.event_mut(1, 3, 0, e).unwrap().art |= art::ACCENT);
        go(&mut a, Some(1));
        let c = a.s().cell(1, 3).clone();
        assert_eq!((c.marks.len(), c.voices[0][0].notes[0].pitch, c.voices[0][1].art & art::ACCENT != 0), (2, high, true), "both the part's own and the score's news");
        // Bars that move take it along; undo works across the views.
        go(&mut a, None);
        a.select(Sel::Range(Range { s0: 0, s1: 0, a: (0, 0), b: (0, 4 * Q) }));
        a.run("bars.insert");
        go(&mut a, Some(1));
        assert_eq!(dynamics(&a, 1, 4), 2);
        a.run("edit.undo");
        assert_eq!(dynamics(&a, 1, 3), 2);
        go(&mut a, None);
        assert_eq!(dynamics(&a, 1, 3), 1);
        go(&mut a, Some(1));
        a.run("parts.follow");
        assert_eq!((a.own_count(), dynamics(&a, 1, 3), a.s().spans.len()), (0, 1, 0));
        check_sums(a.s()).unwrap();
    }
    #[test]
    fn leaving_a_part_is_no_change_and_a_removed_part_leaves_nothing() {
        let mut a = trio();
        go(&mut a, Some(0));
        a.run("parts.own");
        bar(&mut a, 0, 0);
        a.run("dyn.p");
        a.saved = a.score.clone();
        go(&mut a, None);
        assert!(!a.dirty());
        go(&mut a, Some(0));
        assert!(!a.dirty() && dynamics(&a, 0, 0) == 1);
        let id = a.s().parts[0].id;
        a.edit("Remove part", |s| s.parts.retain(|p| p.id != id));
        a.ensure_layout();
        assert_eq!((a.showing, dynamics(&a, 0, 0)), (Showing::Full, 0));
    }
}
