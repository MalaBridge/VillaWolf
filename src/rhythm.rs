//! Changing note values, without losing a note where that is possible. A note that grows takes its time from what follows
//! it: from rests, otherwise from the next notes, which become shorter. Every pitch stays, and the
//! music comes back to its old beats as soon as it can. A note that shrinks leaves rests behind.

use crate::app::Target;
use crate::edit::{decompose, fill_rests, pieces};
use crate::model::*;
use std::collections::HashMap;

/// Shortest note that a neighbour is squeezed to, a 128th.
const LEAST: Tick = Q / 32;

/// A note, a rest, or a tuplet as a whole.
struct Unit {
    evs: Vec<Event>,
    was: Tick,
    /// Where it stood.
    at: Tick,
    /// The value asked for.
    new: Option<Dur>,
}
impl Unit {
    fn rest(&self) -> bool {
        self.evs[0].tup.is_none() && self.evs[0].is_rest()
    }
}

/// The music of one bar, or of one tuplet, written anew.
struct Laid {
    evs: Vec<Event>,
    /// Old and new places of what isn't a rest.
    moved: Vec<(Tick, Tick)>,
    /// The last note goes on over the barline: the note and where it begins.
    over: Option<(Event, Tick)>,
}

/// Lengths for notes that have to share `room`, each at most as long as it was.
fn squeeze(units: &[&Unit], room: Tick, least: impl Fn(&Unit) -> Tick) -> Option<Vec<Tick>> {
    let whole = |u: &Unit| u.evs[0].tup.is_some();
    if let [u] = units {
        if !whole(u) && room >= LEAST && room <= u.was && room % LEAST == 0 {
            return Some(vec![room]);
        }
    }
    let half = |m: u32| -> Option<Vec<Tick>> {
        units.iter().map(|u| {
            let fits = u.was % (1 << m) == 0 && u.evs.iter().all(|e| e.dur.base + e.dur.dots as i8 + m as i8 <= 7 && (e.dur.ticks() >> m) * e.tup.map_or(0, |t| t.m as i64) % e.tup.map_or(1, |t| t.n as i64) == 0);
            fits.then_some(u.was >> m).filter(|l| *l >= least(u))
        }).collect()
    };
    let mut lens = (0..8).map_while(half).find(|l| l.iter().sum::<Tick>() <= room)?;
    let mut left = room - lens.iter().sum::<Tick>();
    // What is left over goes to the last ones, which so come closest to their old places.
    loop {
        let Some(i) = (0..units.len()).rev().find(|&i| lens[i] <= left && lens[i] * 2 <= units[i].was) else { break };
        left -= lens[i];
        lens[i] *= 2;
    }
    for i in (0..units.len()).rev().filter(|&i| !whole(units[i])) {
        let more = left.min(units[i].was - lens[i]);
        if more % LEAST == 0 {
            lens[i] += more;
            left -= more;
        }
    }
    (left == 0).then_some(lens)
}

/// One written value of this length.
fn exact(len: Tick) -> Option<Dur> {
    (0..=2u8).flat_map(|d| (-1..=7 - d as i8).map(move |b| Dur::new(b, d))).find(|d| d.ticks() == len)
}

/// `debt`: time at the beginning that already belongs to a note from the bar before.
fn relay(evs: &[Event], want: &HashMap<Id, Dur>, debt: Tick, len: Tick, ts: TimeSig, inside: Option<Tup>, quarter: bool) -> Option<Laid> {
    let mut units: Vec<Unit> = vec![];
    let mut at = 0;
    for e in evs {
        let w = if inside.is_some() { e.dur.ticks() } else { e.ticks() };
        match units.last_mut() {
            Some(u) if inside.is_none() && e.tup.is_some() && u.evs[0].tup.map(|t| t.id) == e.tup.map(|t| t.id) => {
                u.evs.push(e.clone());
                u.was += w;
            }
            _ => units.push(Unit { evs: vec![e.clone()], was: w, at, new: want.get(&e.id).copied() }),
        }
        at += w;
    }
    let least = |u: &Unit| if quarter { (u.was / 4).max(LEAST) } else if u.evs[0].tup.is_some() { 1 } else { LEAST };
    let mut lens: Vec<Tick> = units.iter().map(|u| u.was).collect();
    let mut gap = vec![0; units.len()];
    let mut owed = debt;
    // Notes and rests met since time was owed.
    let mut met: Vec<usize> = vec![];
    for i in 0..units.len() {
        if let Some(d) = units[i].new {
            lens[i] = d.ticks();
            let more = lens[i] - units[i].was;
            gap[i] = (-more - owed).max(0);
            owed = (owed + more).max(0);
            if owed == 0 {
                met.clear();
            }
            continue;
        }
        if owed == 0 {
            continue;
        }
        met.push(i);
        let (rests, notes): (Vec<usize>, Vec<usize>) = met.iter().partition(|&&i| units[i].rest());
        let sum = |v: &[usize]| v.iter().map(|&i| units[i].was).sum::<Tick>();
        let free = sum(&rests);
        if free >= owed {
            for i in rests {
                let less = owed.min(units[i].was);
                lens[i] -= less;
                owed -= less;
            }
            met.clear();
            continue;
        }
        // Rather than squeezing several notes, move them on when rests later in the bar allow it.
        let grow: Tick = units[i + 1..].iter().filter_map(|u| u.new.map(|d| (d.ticks() - u.was).max(0))).sum();
        let later: Tick = units[i + 1..].iter().filter(|u| u.new.is_none() && u.rest()).map(|u| u.was).sum();
        if notes.is_empty() || notes.len() > 1 && free + later >= owed + grow {
            continue;
        }
        let own: Vec<&Unit> = notes.iter().map(|&i| &units[i]).collect();
        if let Some(l) = squeeze(&own, free + sum(&notes) - owed, least) {
            rests.iter().for_each(|&i| lens[i] = 0);
            notes.iter().zip(l).for_each(|(&i, l)| lens[i] = l);
            owed = 0;
            met.clear();
        }
    }
    if owed > 0 {
        if inside.is_some() || met.iter().any(|&i| !units[i].rest()) {
            return None;
        }
        met.iter().for_each(|&i| lens[i] = 0);
    }
    let rests = |a: Tick, b: Tick| match inside {
        Some(t) => decompose(a, b, TimeSig::new(4, 4), false).into_iter().map(|d| Event { tup: Some(t), ..Event::rest(d) }).collect(),
        None => fill_rests(a, b, ts),
    };
    let mut out = Laid { evs: rests(0, debt.min(len)), moved: vec![], over: None };
    let mut p = debt;
    for (i, u) in units.into_iter().enumerate() {
        let l = lens[i];
        if u.rest() && u.new.is_none() || inside.is_some() && u.evs[0].is_rest() && u.new.is_none() {
            if (p, l) == (u.at, u.was) {
                out.evs.extend(u.evs);
            } else {
                out.evs.extend(rests(p, p + l));
            }
            p += l;
            continue;
        }
        if p >= len {
            return None;
        }
        if inside.is_some() || u.evs[0].tup.is_none() {
            let mut e = u.evs.into_iter().next().unwrap();
            out.moved.push((u.at, p));
            if p + l > len {
                e.dur = u.new?;
                out.evs.extend(rests(p, len));
                out.over = Some((e, p));
            } else if let Some(d) = u.new.or_else(|| exact(l)) {
                e.dur = d;
                out.evs.push(e);
            } else {
                out.evs.extend(pieces(&e, decompose(p, p + l, if inside.is_some() { TimeSig::new(4, 4) } else { ts }, true), true));
            }
        } else {
            // A tuplet becomes shorter as a whole.
            let m = (u.was / l).trailing_zeros() as i8;
            let mut q = (0, 0);
            for mut e in u.evs {
                out.moved.push((u.at + q.0, p + q.1));
                q.0 += e.ticks();
                e.dur.base += m;
                e.tup = e.tup.map(|t| Tup { base: t.base + m, ..t });
                q.1 += e.ticks();
                out.evs.push(e);
            }
        }
        p += l;
        out.evs.extend(rests(p, p + gap[i]));
        p += gap[i];
    }
    Some(out)
}
fn lay(evs: &[Event], want: &HashMap<Id, Dur>, debt: Tick, len: Tick, ts: TimeSig, inside: Option<Tup>) -> Option<Laid> {
    let sound = |l: &Laid| {
        let w: Tick = l.evs.iter().map(|e| if inside.is_some() { e.dur.ticks() } else { e.ticks() }).sum();
        // Some very short values have no exact length in a tuplet.
        w == len && l.evs.iter().all(|e| e.tup.is_none_or(|t| e.dur.ticks() * t.m as i64 % t.n as i64 == 0))
    };
    [true, false].into_iter().find_map(|q| relay(evs, want, debt, len, ts, inside, q).filter(sound))
}

impl Score {
    /// Give notes and rests of one voice of a bar new values. False: there is no room for them
    /// without losing a note, and nothing has changed.
    pub fn revalue(&mut self, staff: usize, bar: usize, voice: usize, want: &[(Target, Dur)]) -> bool {
        let mut want: HashMap<Id, Dur> = want.iter().map(|w| (w.0 .3, w.1)).collect();
        let (ts, len) = (self.time_at(bar), self.bar_len(bar));
        let mut evs = self.cell(staff, bar).voices[voice].clone();
        let mut moved: Vec<(Tick, Tick)> = vec![];
        // Inside a tuplet the time stays inside it.
        let mut i = 0;
        let mut at = 0;
        while i < evs.len() {
            let Some(t) = evs[i].tup else {
                at += evs[i].ticks();
                i += 1;
                continue;
            };
            let j = evs[i..].iter().position(|e| e.tup.map(|x| x.id) != Some(t.id)).map_or(evs.len(), |k| i + k);
            let real: Tick = evs[i..j].iter().map(|e| e.ticks()).sum();
            let mut k = j;
            if evs[i..j].iter().any(|e| want.contains_key(&e.id)) {
                let whole = evs[i..j].iter().map(|e| e.dur.ticks()).sum();
                let Some(new) = lay(&evs[i..j], &want, 0, whole, ts, Some(t)) else { return false };
                let f = |x: Tick| at + x * t.m as i64 / t.n as i64;
                moved.extend(new.moved.iter().map(|m| (f(m.0), f(m.1))));
                evs[i..j].iter().for_each(|e| {
                    want.remove(&e.id);
                });
                k = i + new.evs.len();
                evs.splice(i..j, new.evs);
            }
            at += real;
            i = k;
        }
        let mut over = None;
        if !want.is_empty() {
            let Some(new) = lay(&evs, &want, 0, len, ts, None) else { return false };
            moved.extend(new.moved);
            (evs, over) = (new.evs, new.over);
        }
        // What goes over the barline makes room in the bars after it in the same way.
        let mut next: Vec<(usize, Vec<Event>, Vec<(Tick, Tick)>)> = vec![];
        if let Some((e, p)) = &over {
            let mut debt = p + e.dur.ticks() - len;
            let mut b = bar + 1;
            while debt > 0 && b < self.bars.len() {
                let (ts, len) = (self.time_at(b), self.bar_len(b));
                let old = &self.cell(staff, b).voices[voice];
                let d = debt.min(len);
                if !old.is_empty() {
                    let Some(new) = lay(old, &HashMap::new(), d, len, ts, None) else { return false };
                    next.push((b, new.evs, new.moved));
                }
                debt -= d;
                b += 1;
            }
        }
        self.cell_mut(staff, bar).voices[voice] = evs;
        self.follow(staff, bar, voice, &moved);
        for (b, evs, moved) in next {
            self.cell_mut(staff, b).voices[voice] = evs;
            self.follow(staff, b, voice, &moved);
        }
        if let Some((e, p)) = over {
            self.put(staff, bar, p, voice, e);
        }
        self.fix_ties(staff);
        true
    }
    /// The same where there isn't room for everything: the last notes of the bar go, one after the
    /// other, until the rest fits. If that isn't enough the new notes are written over what follows.
    pub fn revalue_over(&mut self, staff: usize, bar: usize, voice: usize, want: &[(Target, Dur)]) {
        let old = self.cell(staff, bar).voices[voice].clone();
        let new = |e: &Event| want.iter().any(|w| w.0 .3 == e.id);
        let first = old.iter().position(new).unwrap_or(0);
        for i in (first + 1..old.len()).rev() {
            if new(&old[i]) || old[i].is_rest() {
                continue;
            }
            let e = &mut self.cell_mut(staff, bar).voices[voice][i];
            *e = Event { id: e.id, tup: e.tup, ..Event::rest(e.dur) };
            if self.revalue(staff, bar, voice, want) {
                return;
            }
        }
        self.cell_mut(staff, bar).voices[voice] = old;
        for (t, d) in want {
            // One that another has been written over is gone.
            if let Some((tick, e)) = self.find_event(staff, bar, voice, t.3).map(|x| (x.0, x.1.clone())) {
                self.put(staff, bar, tick, voice, Event { dur: *d, ..e });
            }
        }
        self.fix_ties(staff);
    }
    /// Slurs, lines and dynamics go with the notes they stand at.
    fn follow(&mut self, staff: usize, bar: usize, voice: usize, moved: &[(Tick, Tick)]) {
        let to = |t: Tick| moved.iter().find(|m| m.0 == t).map_or(t, |m| m.1);
        if moved.iter().all(|m| m.0 == m.1) {
            return;
        }
        let id = self.staves[self.source(staff)].id;
        let alone = self.cell(staff, bar).voices.iter().enumerate().all(|(v, x)| v == voice || x.is_empty());
        for x in self.spans.iter_mut().filter(|x| x.staff == id && !x.kind.system()) {
            let own = x.kind.joins() && x.voice as usize == voice;
            if own || alone {
                if x.b0 == bar {
                    x.t0 = to(x.t0);
                }
                if x.b1 == bar {
                    x.t1 = to(x.t1);
                }
            }
        }
        if alone && self.cell(staff, bar).marks.iter().any(|m| matches!(m.kind, MarkKind::Dynamic(_))) {
            for m in self.cell_mut(staff, bar).marks.iter_mut().filter(|m| matches!(m.kind, MarkKind::Dynamic(_))) {
                m.tick = to(m.tick);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::app::{App, Prefs, Range, Sel};
    use crate::draw::Elem;
    use crate::model::*;

    fn open(bars: &str) -> App {
        let mut a = App::new(Prefs::default(), true);
        let mut s = crate::edit::blank("t", "", &["violin"], 4, TimeSig::new(4, 4), 0, 100.0);
        crate::sample::put_bars(&mut s, 0, 0, 0, bars);
        a.open_score(s, None, true);
        a
    }
    fn pick(a: &mut App, bar: usize, list: &[usize]) {
        let v = list.iter().map(|&i| {
            let e = &a.s().cell(0, bar).voices[0][i];
            a.elem_at(0, bar, 0, e)
        }).collect();
        a.select(Sel::Items(v));
    }
    /// Values with pitches; a tie as ~, rests as r.
    fn text(a: &App, bar: usize) -> String {
        a.s().cell(0, bar).voices[0].iter().map(|e| {
            let p = e.notes.first().map_or("r".into(), |n| format!("{}{}", n.pitch.name().to_lowercase().trim_end_matches(char::is_numeric), if n.tie { "~" } else { "" }));
            format!("{p}{}{}{}", 1 << e.dur.base, ".".repeat(e.dur.dots as usize), if e.tup.is_some() { "t" } else { "" })
        }).collect::<Vec<_>>().join(" ")
    }
    #[test]
    fn notes_change_their_length_and_no_pitch_is_lost() {
        for (bars, which, id, want) in [
            // The plainest example.
            ("c4:q d4:q e4:q f4:q", &[0][..], "dur.dot", "c4. d8 e4 f4"),
            ("c4:q d4:q e4:q f4:q", &[1], "dur.dot", "c4 d4. e8 f4"),
            ("c4:q d4:q e4:q f4:q", &[0], "dur.dots2", "c4.. d16 e4 f4"),
            ("c4:q d4:q e4:q f4:q", &[0, 2], "dur.dot", "c4. d8 e4. f8"),
            ("c4:q d4:q e4:q f4:q", &[0, 1], "dur.dot", "c4. d4. e8 f8"),
            ("c4:q d4:q e4:q f4:q", &[0], "dur.1", "c2 d8 e8 f4"),
            ("c4:h d4:h", &[0], "dur.dot", "c2. d4"),
            ("c4:q d4:h e4:q", &[0], "dur.dot", "c4. d4. e4"),
            ("c4:e d4:e e4:q f4:h", &[0], "dur.2", "c4 d8 e8 f2"),
            // Rests give way first.
            ("c4:q r:q d4:q r:q", &[0], "dur.1", "c2 d4 r4"),
            ("c4:q d4:q e4:q r:q", &[0], "dur.1", "c2 d4 e4"),
            ("c4:q r:e d4:e e4:h", &[0], "dur.dot", "c4. d8 e2"),
            // Shorter: rests take the place.
            ("c4:q d4:q e4:q f4:q", &[0], "dur.3", "c8 r8 d4 e4 f4"),
            ("c4:h d4:h", &[1], "dur.3", "c2 d8 r8 r4"),
        ] {
            let mut a = open(bars);
            pick(&mut a, 0, which);
            a.run(id);
            assert_eq!(text(&a, 0), want, "{bars} {which:?} {id}");
            crate::edit::check_sums(a.s()).unwrap();
            assert!(matches!(&a.sel, Sel::Items(v) if v.len() == which.len()), "still selected");
            a.run("edit.undo");
            pick(&mut a, 0, which);
        }
    }
    #[test]
    fn over_the_barline_the_next_bar_makes_room() {
        let mut a = open("c4:q d4:q e4:q f4:q | g4:q a4:q b4:q c5:q");
        pick(&mut a, 0, &[3]);
        a.run("dur.1");
        assert_eq!((text(&a, 0), text(&a, 1)), ("c4 d4 e4 f~4".into(), "f4 g8 a8 b4 c4".into()));
        crate::edit::check_sums(a.s()).unwrap();
    }
    #[test]
    fn what_has_no_room_goes() {
        for (bars, which, id, want, next) in [
            ("c4:q d4:q e4:q f4:q | g4:w", &[0][..], "dur.0", "c1", "g1"),
            ("c4:h d4:h | g4:w", &[0], "dur.0", "c1", "g1"),
            ("c4:h. d4:q | g4:w", &[0], "dur.0", "c1", "g1"),
            ("c4:q d4:e e4:e f4:h | g4:w", &[0, 1], "dur.0", "c1", "g1"),
            // Over the barline only as far as the value asks for.
            ("c4:h d4:q e4:q | g4:h a4:h", &[1], "dur.0", "c2 d~2", "d2 g4 a4"),
        ] {
            let mut a = open(bars);
            let was = (text(&a, 0), text(&a, 1));
            pick(&mut a, 0, which);
            let n = a.undo.len();
            a.run(id);
            assert_eq!((text(&a, 0), text(&a, 1)), (want.into(), next.into()), "{bars} {which:?}");
            crate::edit::check_sums(a.s()).unwrap();
            assert!(a.undo.len() == n + 1 && matches!(&a.sel, Sel::Items(v) if v.len() == 1), "one step, and still selected");
            a.run("edit.undo");
            assert_eq!((text(&a, 0), text(&a, 1)), was);
        }
    }
    #[test]
    fn tuplets_keep_their_own_time() {
        let mut a = open("c4:q d4:q e4:h");
        pick(&mut a, 0, &[0]);
        a.run("tup.3");
        let id = a.s().cell(0, 0).voices[0][0].tup.unwrap();
        a.edit("fill", |s| {
            for (i, e) in s.cell_mut(0, 0).voices[0].iter_mut().take(3).enumerate() {
                e.notes = vec![Note::new(Pitch::from_midi(60 + 2 * i as i32, 0))];
            }
        });
        assert_eq!(text(&a, 0), "c8t d8t e8t d4 e2");
        pick(&mut a, 0, &[0]);
        a.run("dur.dot");
        assert_eq!(text(&a, 0), "c8.t d16t e8t d4 e2");
        crate::edit::check_sums(a.s()).unwrap();
        a.run("edit.undo");
        // A note before a tuplet makes it shorter as a whole.
        let mut a = open("c4:q d4:q e4:h");
        pick(&mut a, 0, &[1]);
        a.run("tup.3");
        a.edit("fill", |s| {
            for (i, e) in s.cell_mut(0, 0).voices[0].iter_mut().skip(1).take(3).enumerate() {
                e.notes = vec![Note::new(Pitch::from_midi(60 + 2 * i as i32, 0))];
            }
        });
        pick(&mut a, 0, &[0]);
        a.run("dur.dot");
        assert_eq!(text(&a, 0), "c4. c16t d16t e16t e2");
        crate::edit::check_sums(a.s()).unwrap();
        assert_ne!(id.id, 0);
    }
    #[test]
    fn slurs_and_dynamics_go_with_their_notes() {
        let mut a = open("c4:q d4:q e4:q f4:q");
        a.edit("d", |s| crate::act::put_mark(s, 0, 0, Mark { id: new_id(), tick: Q, kind: MarkKind::Dynamic("f".into()), dx: 0.0, dy: 0.0, look: Default::default() }));
        pick(&mut a, 0, &[1, 2]);
        a.run("span.0");
        pick(&mut a, 0, &[0]);
        a.run("dur.dot");
        let x = a.s().spans.iter().find(|x| x.kind == SpanKind::Slur).unwrap();
        assert_eq!((x.t0, x.t1, a.s().cell(0, 0).marks[0].tick), (Q * 3 / 2, 2 * Q, Q * 3 / 2));
    }
    /// Many bars, many changes: the notes are always the same and every bar adds up.
    #[test]
    fn any_change_keeps_every_pitch() {
        let mut seed = 7u32;
        let mut dice = |n: u32| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 16) % n
        };
        for round in 0..400 {
            let mut left = 32;
            let mut bar = vec![];
            while left > 0 {
                let (w, n) = [("s", 2), ("e", 4), ("q", 8), ("e.", 6), ("q.", 12), ("h", 16)][dice(6) as usize];
                if n <= left {
                    bar.push(format!("{}:{w}", ["c4", "d4", "e4", "g4", "a4", "r"][dice(6) as usize]));
                    left -= n;
                }
            }
            let mut a = open(&format!("{} | c4:q d4:q e4:h", bar.join(" ")));
            let n = a.s().cell(0, 0).voices[0].len() as u32;
            if n == 0 {
                continue;
            }
            let heard = |a: &App| (0..4).flat_map(|b| a.s().cell(0, b).voices[0].iter().filter(|e| !e.is_rest()).map(|e| (e.notes[0].pitch, e.notes[0].tie)).collect::<Vec<_>>()).collect::<Vec<_>>();
            // Tied pieces count as the one note they are.
            let one = |v: Vec<(Pitch, bool)>| v.iter().enumerate().filter(|(i, _)| *i == 0 || !v[i - 1].1).map(|x| x.1 .0).collect::<Vec<_>>();
            let was = one(heard(&a));
            if dice(3) == 0 {
                a.select(Sel::Range(Range { s0: 0, s1: 0, a: (0, 0), b: (0, 4 * Q) }));
            } else {
                let i = dice(n) as usize;
                pick(&mut a, 0, &[i]);
            }
            let id = ["dur.dot", "dur.dots2", "dur.1", "dur.2", "dur.3", "dur.4", "dur.0"][dice(7) as usize];
            a.run(id);
            crate::edit::check_sums(a.s()).unwrap_or_else(|e| panic!("{round} {bar:?} {id} {e}"));
            let now = one(heard(&a));
            if a.toasts.iter().any(|x| x.text.contains("no room")) {
                let mut all = was.iter();
                assert!(now.iter().all(|p| all.any(|q| q == p)), "{round} {bar:?} {id}: nothing new, and in order");
            } else {
                assert_eq!(now, was, "{round} {bar:?} {id} {} | {}", text(&a, 0), text(&a, 1));
            }
        }
        let _ = Elem::Meta(0);
    }
}
