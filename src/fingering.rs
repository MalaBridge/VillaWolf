//! Suggests fingers and strings for a passage. The left hand is one position and up to four frets;
//! what costs least over the whole passage wins: few shifts, little stretching.

use crate::app::{App, Target};
use crate::model::*;
use crate::staffdraw::tab_frets;

/// A note on the strings: its place in the chord, string (0 = highest) and fret.
type Held = (usize, u8, i32);

/// Fingers for notes held at a position (the fret of the first finger), and what that costs.
fn grip(held: &[Held], pos: i32) -> Option<(Vec<(usize, u8)>, f32)> {
    let mut on: Vec<Held> = held.iter().copied().filter(|h| h.2 > 0).collect();
    // From low frets to high ones, and from the low strings to the high ones.
    on.sort_by_key(|h| (h.2, -(h.1 as i32)));
    let mut out: Vec<(usize, u8)> = held.iter().filter(|h| h.2 == 0).map(|h| (h.0, 0)).collect();
    let (mut cost, mut last): (f32, Option<(u8, i32)>) = (0.0, None);
    for (k, h) in on.iter().enumerate() {
        let plain = h.2 - pos + 1;
        if !(1..=5).contains(&plain) {
            return None;
        }
        if plain == 5 {
            cost += 3.0;
        }
        let f = match last {
            // Several strings at one fret: one finger lies across them, or each gets its own.
            Some((f, fret)) if fret == h.2 => {
                let left = on.len() - k;
                let open = held.iter().any(|x| x.2 == 0);
                if f == 1 && !open || f as usize + left > 4 {
                    cost += if f == 1 { 1.0 } else { 2.5 };
                    f
                } else {
                    f + 1
                }
            }
            Some((f, _)) => (f as i32 + 1).max(plain) as u8,
            None => plain as u8,
        };
        if f as i32 > plain {
            cost += 0.6;
        }
        let f = if f == 5 && plain == 5 { 4 } else { f };
        if f > 4 || last.is_some_and(|l| l.1 != h.2 && l.0 >= f) {
            return None;
        }
        cost += if f == 4 { 0.25 } else { 0.0 };
        last = Some((f, h.2));
        out.push((h.0, f));
    }
    Some((out, cost))
}

/// One way to play a chord: where the hand is, and each note's place.
#[derive(Clone)]
struct Way {
    pos: i32,
    held: Vec<Held>,
    fingers: Vec<(usize, u8)>,
    cost: f32,
}
/// The cheapest way through. `tied`: chords that hold notes over from the one before.
fn path(ways: &[Vec<Way>], tied: &[bool]) -> Vec<usize> {
    let mut best: Vec<Vec<(f32, usize)>> = vec![];
    for (i, list) in ways.iter().enumerate() {
        let row = list
            .iter()
            .map(|w| {
                if i == 0 {
                    return (w.cost + w.pos as f32 * 0.06, 0);
                }
                let step = |k: usize| {
                    let a = &ways[i - 1][k];
                    let far = (w.pos - a.pos).abs() as f32;
                    let mut c = best[i - 1][k].0 + if far > 0.0 { 1.2 + far * 0.45 } else { 0.0 };
                    let one = |w: &Way| if let [(_, f)] = w.fingers[..] { Some((f, w.held[0].1, w.held[0].2)) } else { None };
                    if let (Some(p), Some(q)) = (one(a), one(w)) {
                        // The same finger can't be in two places without a jump.
                        if p.0 == q.0 && p.0 > 0 && (p.1, p.2) != (q.1, q.2) && far == 0.0 {
                            c += 1.5;
                        }
                        c += (p.1 as f32 - q.1 as f32).abs() * 0.12;
                    }
                    if tied[i] && w.held.iter().any(|h| a.held.iter().all(|x| (x.1, x.2) != (h.1, h.2))) {
                        c += 50.0;
                    }
                    c
                };
                let k = (0..ways[i - 1].len()).min_by(|a, b| step(*a).total_cmp(&step(*b))).unwrap_or(0);
                (step(k) + w.cost + w.pos as f32 * 0.06, k)
            })
            .collect();
        best.push(row);
    }
    let mut out = vec![0; ways.len()];
    if let Some(l) = best.last() {
        let mut k = (0..l.len()).min_by(|a, b| l[*a].0.total_cmp(&l[*b].0)).unwrap_or(0);
        for i in (0..ways.len()).rev() {
            out[i] = k;
            k = best[i][k].1;
        }
    }
    out
}
fn ways(held: &[Held]) -> Vec<Way> {
    let mut v: Vec<Way> = (1..=21).filter_map(|pos| grip(held, pos).map(|(fingers, cost)| Way { pos, held: held.to_vec(), fingers, cost })).collect();
    if v.is_empty() {
        // Too wide for one hand: leave it as it is.
        let low = held.iter().map(|h| h.2).filter(|f| *f > 0).min().unwrap_or(1);
        v.push(Way { pos: low, held: held.to_vec(), fingers: vec![], cost: 10.0 });
    }
    v
}

/// Right-hand fingers for a passage, by string (0 = highest); `strings` is how many there are.
fn right(chords: &[Vec<Held>], strings: usize, bass: bool) -> Vec<Vec<(usize, u8)>> {
    let mut last: Option<(u8, u8)> = None;
    let low = |s: u8| strings >= 6 && s >= 3;
    chords
        .iter()
        .map(|c| {
            let mut c = c.clone();
            c.sort_by_key(|h| std::cmp::Reverse(h.1));
            let mut out = vec![];
            match c[..] {
                [] => {}
                [(n, s, _)] => {
                    let f = match last {
                        _ if low(s) && !bass => 0,
                        // Two fingers take turns on one string.
                        Some((f, old)) if (old == s || bass) && f > 0 => if f == 1 { 2 } else { 1 },
                        _ if bass => 1,
                        _ => {
                            let f = 3 - s.min(2);
                            if last.is_some_and(|l| l.0 == f) { if f == 1 { 2 } else { f - 1 } } else { f }
                        }
                    };
                    out.push((n, f));
                    last = Some((f, s));
                }
                _ => {
                    // The thumb takes the low strings and whatever three fingers can't.
                    let n = c.len();
                    let thumb = c.iter().filter(|h| low(h.1)).count().max(n.saturating_sub(3)).min(n - 1).max((n > 2) as usize);
                    let thumb = if n - thumb > 3 { n - 3 } else { thumb };
                    for (k, h) in c.iter().enumerate() {
                        out.push((h.0, if k < thumb { 0 } else { (k - thumb + 1) as u8 }));
                    }
                    last = None;
                }
            }
            out
        })
        .collect()
}

impl App {
    /// The selected chords of each voice, in order.
    fn lines_to_finger(&mut self) -> Vec<(Vec<u8>, Vec<(Target, Event)>)> {
        let mut out: Vec<((usize, usize), Vec<u8>, Vec<(Target, Event)>)> = vec![];
        for t in self.targets() {
            let staff = self.s().source(t.0);
            if self.s().tab_of(staff).is_none() {
                continue;
            }
            let Some(e) = self.s().find_event(t.0, t.1, t.2, t.3).map(|e| e.1.clone()).filter(|e| !e.is_rest()) else { continue };
            let key = (staff, t.2);
            if !out.iter().any(|x| x.0 == key) {
                out.push((key, self.tuning_for(t.0), vec![]));
            }
            out.iter_mut().find(|x| x.0 == key).unwrap().2.push((t, e));
        }
        if out.is_empty() {
            self.warn("Select notes of a guitar, bass or ukulele first.");
        }
        out.into_iter().map(|x| (x.1, x.2)).collect()
    }
    pub fn suggest(&mut self, id: &str) {
        let lines = self.lines_to_finger();
        if lines.is_empty() {
            return;
        }
        let mut new: Vec<(Target, Event)> = vec![];
        for (open, list) in lines {
            let held: Vec<Vec<Held>> = list.iter().map(|(_, e)| tab_frets(&e.notes, &open)).collect();
            let tied: Vec<bool> = (0..list.len()).map(|i| i > 0 && list[i - 1].1.notes.iter().any(|n| n.tie && list[i].1.notes.iter().any(|m| m.pitch == n.pitch))).collect();
            let mut evs = list.clone();
            match id {
                "gtr.finger.right" => {
                    let bass = open.first().is_some_and(|o| *o < 50);
                    for (x, f) in evs.iter_mut().zip(right(&held, open.len(), bass)) {
                        f.into_iter().for_each(|(n, f)| x.1.notes[n].rh = Some(f));
                    }
                }
                "gtr.finger.clear" => evs.iter_mut().flat_map(|x| x.1.notes.iter_mut()).for_each(|n| (n.lh, n.rh, n.circled, n.guide) = (None, None, false, 0)),
                _ => {
                    let strings = id == "gtr.finger.strings";
                    let all: Vec<Vec<Way>> = held
                        .iter()
                        .zip(&list)
                        .map(|(h, (_, e))| match &e.notes[..] {
                            [n] if strings => open.iter().enumerate().map(|(s, o)| (0, s as u8, n.pitch.midi() - *o as i32)).filter(|h| (0..=19).contains(&h.2)).flat_map(|h| ways(&[h])).collect(),
                            _ => ways(h),
                        })
                        .map(|w: Vec<Way>| if w.is_empty() { ways(&[]) } else { w })
                        .collect();
                    for ((x, k), w) in evs.iter_mut().zip(path(&all, &tied)).zip(&all) {
                        let w = &w[k];
                        if strings {
                            w.held.iter().for_each(|h| x.1.notes[h.0].string = Some(h.1));
                        } else {
                            x.1.notes.iter_mut().for_each(|n| (n.lh, n.guide) = (None, 0));
                            w.fingers.iter().for_each(|f| x.1.notes[f.0].lh = Some(f.1));
                        }
                    }
                }
            }
            new.extend(evs);
        }
        let name = match id {
            "gtr.finger.right" => "Suggest right hand",
            "gtr.finger.strings" => "Easiest strings",
            "gtr.finger.clear" => "Clear fingering",
            _ => "Suggest left hand",
        };
        self.edit(name, |s| {
            for (t, e) in new {
                if let Some(x) = s.event_mut(t.0, t.1, t.2, t.3) {
                    *x = e;
                }
            }
        });
    }
    /// What a pupil needs on the page: both staves, a diagram over every chord name, the fretboard.
    pub fn lesson(&mut self) {
        let Some(p) = self.fret_player() else { return self.warn("Add a guitar, bass or ukulele first.") };
        let Some(staff) = self.s().staves.iter().position(|x| x.player == p && x.kind != StaffKind::Tab) else { return };
        let open = self.tuning_for(staff);
        let mut seen: Vec<String> = vec![];
        let mut add: Vec<(usize, Mark)> = vec![];
        // Chord names may stand over another instrument.
        for b in 0..self.s().bars.len() {
            for ix in 0..self.s().staves.len() {
                for m in &self.s().staves[ix].cells[b].marks {
                    let MarkKind::Chord(name) = &m.kind else { continue };
                    let there = self.s().cell(staff, b).marks.iter().any(|x| x.tick == m.tick && matches!(x.kind, MarkKind::Frets(_)));
                    // Each chord once, where it comes first.
                    if there || seen.contains(name) {
                        seen.push(name.clone());
                        continue;
                    }
                    seen.push(name.clone());
                    if let Some(f) = crate::guitar::voicing(name, &open) {
                        add.push((b, Mark { id: new_id(), tick: m.tick, kind: MarkKind::Frets(f), dx: 0.0, dy: 0.0, look: Default::default() }));
                    }
                }
            }
        }
        let n = add.len();
        if self.s().fret_view(p) != Some(FretView::Both) {
            self.set_fret_view(p, FretView::Both);
        }
        if n > 0 {
            self.edit("Lesson layout", |s| {
                for (b, m) in add {
                    s.cell_mut(staff, b).marks.push(m);
                }
            });
        }
        if !self.is_on("pane.neck") {
            self.run("pane.neck");
        }
        self.say(&match n {
            0 => "Both staves and the fretboard are shown. Chord names get a diagram when there are any".into(),
            1 => "Added 1 chord diagram. Text for the pupil: Words, then Text".into(),
            n => format!("Added {n} chord diagrams. Text for the pupil: Words, then Text"),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Prefs;
    fn fingers(h: &[(u8, i32)]) -> Vec<u8> {
        let held: Vec<Held> = h.iter().enumerate().map(|(i, h)| (i, h.0, h.1)).collect();
        let w = vec![ways(&held)];
        let mut f = w[0][path(&w, &[false])[0]].fingers.clone();
        f.sort();
        f.into_iter().map(|f| f.1).collect()
    }
    #[test]
    fn common_chords_are_held_as_usual() {
        // From the lowest string to the highest.
        assert_eq!(fingers(&[(4, 3), (3, 2), (2, 0), (1, 1), (0, 0)]), [3, 2, 0, 1, 0], "C");
        assert_eq!(fingers(&[(4, 0), (3, 2), (2, 2), (1, 1), (0, 0)]), [0, 2, 3, 1, 0], "Am");
        assert_eq!(fingers(&[(5, 1), (4, 3), (3, 3), (2, 2), (1, 1), (0, 1)]), [1, 3, 4, 2, 1, 1], "F, barré");
    }
    #[test]
    fn a_scale_stays_in_one_position() {
        let line: Vec<Vec<Held>> = [(5, 8), (5, 10), (4, 7), (4, 8), (4, 10), (3, 7), (3, 9), (3, 10)].iter().map(|h| vec![(0, h.0, h.1)]).collect();
        let w: Vec<_> = line.iter().map(|h| ways(h)).collect();
        let f: Vec<u8> = path(&w, &[false; 8]).iter().zip(&w).map(|(k, w)| w[*k].fingers[0].1).collect();
        assert_eq!(f, [2, 4, 1, 2, 4, 1, 3, 4], "C major from the second finger");
    }
    #[test]
    fn the_right_hand_takes_turns() {
        let one = |s: u8| vec![(0, s, 5)];
        assert_eq!(right(&[one(4), one(2), one(1), one(0)], 6, false).concat().iter().map(|f| f.1).collect::<Vec<_>>(), [0, 1, 2, 3]);
        let same = right(&[one(1), one(1), one(1), one(1)], 6, false).concat();
        assert!(same.windows(2).all(|w| w[0].1 != w[1].1));
        assert_eq!(right(&[vec![(0, 4, 0), (1, 2, 0), (2, 1, 0), (3, 0, 0)]], 6, false)[0], [(0, 0), (1, 1), (2, 2), (3, 3)]);
    }
    #[test]
    fn suggestions_can_be_undone_and_keep_the_music() {
        let mut a = App::new(Prefs::default(), true);
        a.open_score(crate::staffdraw::fretdraw::tests::study("electric-guitar"), None, true);
        let before = a.s().clone();
        a.select_all();
        for id in ["gtr.finger.strings", "gtr.finger.left", "gtr.finger.right"] {
            a.run(id);
            crate::edit::check_sums(a.s()).unwrap();
        }
        let notes = |s: &Score| (0..s.bars.len()).flat_map(|b| s.cell(0, b).voices[0].iter().flat_map(|e| e.notes.iter().map(|n| n.pitch))).collect::<Vec<_>>();
        assert_eq!(notes(a.s()), notes(&before));
        assert!(a.s().cell(0, 0).voices[0].iter().all(|e| e.notes.iter().all(|n| n.lh.is_some() && n.rh.is_some())));
        a.run("gtr.finger.clear");
        assert!(a.s().cell(0, 0).voices[0].iter().all(|e| e.notes.iter().all(|n| n.lh.is_none() && n.rh.is_none())));
    }
    #[test]
    fn a_lesson_has_diagrams() {
        let mut a = App::new(Prefs::default(), true);
        a.open_score(crate::edit::blank("", "", &["guitar"], 4, TimeSig::new(4, 4), 0, 90.0), None, true);
        a.edit("chords", |s| {
            for (b, n) in ["Am", "F", "Am", "C"].iter().enumerate() {
                s.cell_mut(0, b).marks.push(Mark { id: new_id(), tick: 0, kind: MarkKind::Chord(n.to_string()), dx: 0.0, dy: 0.0, look: Default::default() });
            }
        });
        a.run("gtr.lesson");
        let n = (0..4).flat_map(|b| a.s().cell(0, b).marks.clone()).filter(|m| matches!(m.kind, MarkKind::Frets(_))).count();
        assert_eq!(n, 3, "each chord once");
        assert!(a.is_on("pane.neck"));
    }
}
