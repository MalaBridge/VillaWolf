//! Notes that change their pitch: every selected head, together with the ones tied to it.

use crate::app::{App, Sel};
use crate::draw::Elem;
use crate::model::*;
use std::collections::{BTreeMap, HashMap};

/// One head: staff, bar, voice, event, and which note of the chord.
type Head = (usize, usize, usize, Id, usize);

/// What a staff does to its notes: transposition, key, drums.
#[derive(Clone, Copy)]
pub struct Ground {
    d: i32,
    c: i32,
    key: i8,
    drums: bool,
}

/// Small steps, by how many of them make a whole tone: quarter, sixth and eighth tones.
pub const GRIDS: [i32; 3] = [4, 6, 8];

impl Score {
    /// All notes one sound is written with, `h` among them.
    pub fn tied(&self, h: Head) -> Vec<Head> {
        let (staff, voice) = (h.0, h.2);
        let evs = |bar: usize| self.cell(staff, bar).voices[voice].as_slice();
        let Some(at) = evs(h.1).iter().position(|e| e.id == h.3) else { return vec![] };
        let Some(key) = evs(h.1)[at].notes.get(h.4).map(|n| n.pitch.tone()) else { return vec![] };
        let same = |e: &Event| e.notes.iter().position(|n| n.pitch.tone() == key);
        let mut out = vec![h];
        let (mut bar, mut i, mut n) = (h.1, at, h.4);
        while evs(bar)[i].notes[n].tie {
            (bar, i) = if i + 1 < evs(bar).len() { (bar, i + 1) } else { (bar + 1, 0) };
            let Some((e, k)) = (bar < self.bars.len()).then(|| evs(bar).get(i)).flatten().and_then(|e| Some((e, same(e)?))) else { break };
            n = k;
            out.push((staff, bar, voice, e.id, n));
        }
        (bar, i) = (h.1, at);
        while i > 0 || bar > 0 {
            if i > 0 {
                i -= 1;
            } else {
                bar -= 1;
                let Some(last) = evs(bar).len().checked_sub(1) else { break };
                i = last;
            }
            let e = &evs(bar)[i];
            let Some(k) = same(e).filter(|k| e.notes[*k].tie) else { break };
            out.push((staff, bar, voice, e.id, k));
        }
        out
    }
}

impl App {
    /// The selected heads; a chord taken as a whole gives all of its own.
    fn heads_taken(&self) -> Vec<Head> {
        let mut out: Vec<Head> = vec![];
        if let Sel::Items(v) = &self.sel {
            for e in v {
                match *e {
                    Elem::Note { staff, bar, voice, ev, n } => out.push((staff, bar, voice, ev, n)),
                    Elem::Extra { staff, bar, voice, ev, what } => out.extend(what.head().map(|n| (staff, bar, voice, ev, n))),
                    _ => {}
                }
            }
        }
        for t in self.targets() {
            if !out.iter().any(|h| h.3 == t.3) {
                let n = self.s().find_event(t.0, t.1, t.2, t.3).map_or(0, |e| e.1.notes.len());
                out.extend((0..n).map(|i| (t.0, t.1, t.2, t.3, i)));
            }
        }
        out
    }
    /// Change the pitch of every selected note and of those tied to it. The function is told
    /// whether a note was selected itself. The selection stays on the notes it was on.
    fn repitch(&mut self, label: &str, f: impl Fn(&mut Note, Ground, bool)) {
        let own = self.heads_taken();
        let s = self.s();
        let mut by: BTreeMap<(usize, usize, usize, Id), BTreeMap<usize, bool>> = BTreeMap::new();
        for h in &own {
            for x in s.tied(*h) {
                *by.entry((x.0, x.1, x.2, x.3)).or_default().entry(x.4).or_default() |= x == *h;
            }
        }
        let ground: HashMap<(usize, usize), Ground> = by
            .keys()
            .map(|k| {
                let (d, c, key) = s.shift_at(k.0, k.1);
                ((k.0, k.1), Ground { d, c, key, drums: s.staves[k.0].kind == StaffKind::Percussion })
            })
            .collect();
        let rests: Vec<_> = self.targets().into_iter().filter(|t| !own.iter().any(|h| h.3 == t.3)).collect();
        if by.is_empty() {
            if rests.is_empty() {
                self.warn("Select one or more notes first.");
            }
            return;
        }
        let mut went: HashMap<(Id, usize), usize> = HashMap::new();
        self.edit(label, |s| {
            for (k, heads) in &by {
                let Some(e) = s.event_mut(k.0, k.1, k.2, k.3) else { continue };
                for (n, own) in heads {
                    let old = e.notes[*n].pitch;
                    f(&mut e.notes[*n], ground[&(k.0, k.1)], *own);
                    e.notes[*n].string = None;
                    if !(0..=127).contains(&e.notes[*n].pitch.midi()) {
                        e.notes[*n].pitch = old;
                    }
                }
                let mut order: Vec<usize> = (0..e.notes.len()).collect();
                order.sort_by_key(|i| (e.notes[*i].pitch.tone(), e.notes[*i].pitch.diatonic()));
                e.notes = order.iter().map(|i| e.notes[*i].clone()).collect();
                went.extend(order.iter().enumerate().map(|(to, from)| ((k.3, *from), to)));
            }
            let mut staves: Vec<usize> = by.keys().map(|k| k.0).collect();
            staves.dedup();
            staves.into_iter().for_each(|i| s.fix_ties(i));
        });
        if let Sel::Items(mut v) = self.sel.clone() {
            for e in &mut v {
                match e {
                    Elem::Note { ev, n, .. } => *n = went.get(&(*ev, *n)).copied().unwrap_or(*n),
                    Elem::Extra { ev, what, .. } => {
                        if let Some(n) = what.head_mut() {
                            *n = went.get(&(*ev, *n as usize)).map_or(*n, |x| *x as u8);
                        }
                    }
                    _ => {}
                }
            }
            self.sel = Sel::Items(v);
        }
        // What moved is heard, not the whole chord around it.
        if let Some(first) = own.first() {
            let mine: Vec<usize> = own.iter().filter(|h| h.3 == first.3).filter_map(|h| went.get(&(h.3, h.4)).copied()).collect();
            let notes = self.s().find_event(first.0, first.1, first.2, first.3).map(|e| mine.iter().filter_map(|n| e.1.notes.get(*n).cloned()).collect::<Vec<_>>()).unwrap_or_default();
            self.hear(first.0, first.1, &notes);
        }
    }
    /// Move the selected notes: 0 = staff steps, 1 = octaves, 2 = semitones,
    /// from 3 on the small steps of [`GRIDS`]. Rests move on the page.
    pub fn nudge_sel(&mut self, k: i32, how: u8) {
        let t = self.targets();
        if t.is_empty() {
            return;
        }
        let rests: Vec<_> = t.into_iter().filter(|x| self.s().find_event(x.0, x.1, x.2, x.3).is_some_and(|e| e.1.is_rest())).collect();
        let before = self.undo.len();
        if !rests.is_empty() {
            self.edit("Move notes", |s| {
                for x in &rests {
                    if let Some(e) = s.event_mut(x.0, x.1, x.2, x.3) {
                        e.dy -= k as f32;
                    }
                }
            });
        }
        if self.heads_taken().is_empty() {
            return;
        }
        self.repitch("Move notes", |n, g, _| {
            let old = n.pitch;
            n.pitch = match how {
                1 if !g.drums => old.transpose(7 * k, 12 * k),
                2 if !g.drums => {
                    // Raise or lower the same letter when that ends on a natural.
                    let plain = Pitch { alter: 0, ..old };
                    if old.midi() + k == plain.midi() {
                        plain
                    } else {
                        Pitch::from_midi_dir(old.midi() + k, k > 0).off(old.cents)
                    }
                }
                3.. if !g.drums => {
                    // From one step of the grid to the next, with the nearest letter once the sign gets heavy.
                    let n = GRIDS[how as usize - 3];
                    let to = |t: i32| (((t * n) as f32 / 200.0).round() as i32 + k) as f32 * 200.0 / n as f32;
                    let (d, a) = (old.diatonic(), to(old.alt().total()).round() as i32);
                    let near = [d, d + a.signum()].into_iter().map(|q| (q, a + Pitch::from_diatonic(d, 0).tone() - Pitch::from_diatonic(q, 0).tone())).find(|x| x.1.abs() <= 150);
                    near.map_or(old, |(q, a)| Pitch::from_diatonic(q, 0).with(Alt::of(a)))
                }
                _ => {
                    let nd = old.transpose(g.d, g.c).diatonic() + k;
                    if g.drums {
                        n.head = drum_head(nd);
                    }
                    Pitch::from_diatonic(nd, if g.drums { 0 } else { key_alter(g.key, nd.rem_euclid(7) as i8) }).transpose(-g.d, -g.c)
                }
            };
        });
        // Rests and notes together are one step back.
        while self.undo.len() > before + 1 {
            self.undo.pop();
        }
    }
    pub fn set_alter(&mut self, a: Alt) {
        self.repitch("Change accidental", |n, g, own| {
            let w = n.pitch.transpose(g.d, g.c);
            n.pitch = w.with(a).transpose(-g.d, -g.c);
            n.acc = if own && a == w.alt() && n.acc == AccMode::Auto { AccMode::Show } else { AccMode::Auto };
        });
    }
    /// So many cents above or below the sign that is written.
    pub fn set_cents(&mut self, cents: i32) {
        self.repitch("Fine tuning", |n, g, _| {
            if !g.drums {
                let w = n.pitch.transpose(g.d, g.c);
                n.pitch = w.with(Alt::of(w.alter as i32 * 100 + cents)).transpose(-g.d, -g.c);
            }
        });
    }
    /// Sharper or flatter by so many half steps, on the same line or space.
    pub fn bend_alter(&mut self, by: i32) {
        self.repitch("Move notes", |n, g, _| {
            let w = n.pitch.transpose(g.d, g.c);
            n.pitch = Pitch { alter: (w.alter as i32 + by).clamp(-2, 2) as i8, ..w }.transpose(-g.d, -g.c);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Prefs;
    use crate::edit::blank;
    use crate::sample::put_bars;

    fn app(bars: &str) -> App {
        let mut a = App::new(Prefs::default(), true);
        let mut s = blank("t", "", &["piano"], 4, TimeSig::new(4, 4), 0, 100.0);
        put_bars(&mut s, 0, 0, 0, bars);
        a.open_score(s, None, true);
        a
    }
    fn take(a: &mut App, at: &[(usize, usize, usize)]) {
        let v = at.iter().map(|&(bar, i, n)| Elem::Note { staff: 0, bar, voice: 0, ev: a.s().cell(0, bar).voices[0][i].id, n }).collect();
        a.select(Sel::Items(v));
    }
    fn keys(a: &App, bar: usize) -> Vec<Vec<i32>> {
        a.s().cell(0, bar).voices[0].iter().map(|e| e.notes.iter().map(|n| n.pitch.midi()).collect()).collect()
    }
    fn tie(a: &mut App, at: &[(usize, usize, usize)]) {
        a.edit("tie", |s| at.iter().for_each(|&(b, i, n)| s.cell_mut(0, b).voices[0][i].notes[n].tie = true));
    }

    #[test]
    fn a_note_can_pass_the_others_of_its_chord() {
        let mut a = app("c4+e4+g4:w");
        take(&mut a, &[(0, 0, 0)]);
        for want in [vec![62, 64, 67], vec![64, 64, 67], vec![64, 65, 67], vec![64, 67, 67], vec![64, 67, 69]] {
            a.nudge_sel(1, 0);
            assert_eq!(keys(&a, 0), [want]);
        }
        let Sel::Items(v) = &a.sel else { panic!() };
        assert!(matches!(v[..], [Elem::Note { n: 2, .. }]), "the same note is still the selected one");
    }
    #[test]
    fn tied_notes_go_together() {
        let mut a = app("c4+e4:h c4+e4:h | c4+e4:q c4:q r:h");
        tie(&mut a, &[(0, 0, 0), (0, 1, 0), (1, 0, 0)]);
        for from in [(0, 0, 0), (0, 1, 0), (1, 0, 0), (1, 1, 0)] {
            let was = a.score.clone();
            take(&mut a, &[from]);
            a.nudge_sel(-1, 1);
            assert_eq!((keys(&a, 0), keys(&a, 1)), (vec![vec![48, 64]; 2], vec![vec![48, 64], vec![48], vec![]]), "{from:?}");
            assert!(a.s().cell(0, 0).voices[0][1].notes[0].tie);
            a.accidental(1.into());
            assert_eq!(keys(&a, 1)[1], [49]);
            a.undo();
            a.undo();
            assert_eq!(a.score, was, "one step each");
        }
        // Without the tie, the neighbour stays.
        take(&mut a, &[(0, 0, 1)]);
        a.nudge_sel(1, 2);
        assert_eq!(keys(&a, 0), [[60, 65], [60, 64]]);
    }
    #[test]
    fn small_steps_and_signs() {
        let mut a = app("c4:q f#4:q b3+c4:h");
        let tones = |a: &App, i: usize| a.s().cell(0, 0).voices[0][i].notes.iter().map(|n| (n.pitch.step, n.pitch.alt().total())).collect::<Vec<_>>();
        take(&mut a, &[(0, 0, 0)]);
        a.run("acc.q1");
        assert_eq!(tones(&a, 0), [(0, 50)]);
        assert!(a.is_on("acc.q1") && !a.is_on("acc.q-1"));
        // Up by quarter tones, and on to the next letter when the sign would get too heavy.
        for want in [(0, 100), (0, 150), (1, 0), (1, 50)] {
            a.run("pitch.quarter.up");
            assert_eq!(tones(&a, 0), [want]);
        }
        a.run("acc.0");
        for want in [(1, -33), (1, -67), (1, -100)] {
            a.run("pitch.sixth.down");
            assert_eq!(tones(&a, 0), [want], "sixths of a tone add up");
        }
        // Another name for the same sound.
        take(&mut a, &[(0, 1, 0)]);
        a.run("acc.q3");
        a.run("pitch.respell");
        assert_eq!(tones(&a, 1), [(4, -50)]);
        // Other changes keep what is between the keys.
        a.run("pitch.semi.up");
        a.run("pitch.oct.up");
        assert_eq!(a.s().cell(0, 0).voices[0][1].notes[0].pitch.tone(), 7950);
        a.set_cents(10);
        assert_eq!(a.s().cell(0, 0).voices[0][1].notes[0].pitch.cents, 10);
        a.undo();
        a.undo();
        a.undo();
        // Lower notes stay lower in a chord, by sound and not by key.
        take(&mut a, &[(0, 2, 0)]);
        a.set_cents(30);
        assert_eq!(tones(&a, 2), [(6, 30), (0, 0)]);
    }
    #[test]
    fn a_quarter_tone_isnt_tied_to_its_neighbour() {
        let mut a = app("c4:h c4:h");
        tie(&mut a, &[(0, 0, 0)]);
        take(&mut a, &[(0, 1, 0)]);
        a.set_cents(50);
        assert_eq!(a.s().cell(0, 0).voices[0].iter().map(|e| e.notes[0].pitch.cents).collect::<Vec<_>>(), [50, 50], "tied notes go together");
        a.edit("one", |s| s.cell_mut(0, 0).voices[0][1].notes[0].pitch.cents = 0);
        a.edit("ties", |s| s.fix_ties(0));
        assert!(!a.s().cell(0, 0).voices[0][0].notes[0].tie);
    }
    #[test]
    fn two_notes_of_a_chord_move_at_once() {
        let mut a = app("c4+e4+g4:w");
        take(&mut a, &[(0, 0, 0), (0, 0, 2)]);
        a.nudge_sel(1, 0);
        assert_eq!(keys(&a, 0), [[62, 64, 69]]);
    }
}
