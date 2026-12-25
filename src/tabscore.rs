//! Turns what was read from a page into a score: one fretted player, with notation and tablature.

use crate::edit::blank;
use crate::guitarpro::{fit, lines, mark};
use crate::model::*;
use crate::tabread::found::{Beat, End, Found, Fret};
use std::sync::Arc;

/// The key that needs the fewest accidentals, for pages without a key signature.
fn likely_key(pitches: &[i32]) -> i8 {
    let cost = |k: i8| {
        let out = pitches.iter().filter(|p| ![0, 2, 4, 5, 7, 9, 11].contains(&(**p - 7 * k as i32).rem_euclid(12))).count();
        out as f32 + 0.012 * pitches.len() as f32 * k.unsigned_abs() as f32
    };
    [0i8, 1, -1, 2, -2, 3, -3, 4, -4, 5, -5].into_iter().min_by(|a, b| cost(*a).total_cmp(&cost(*b))).unwrap_or(0)
}

pub fn build(f: &Found) -> Score {
    let n = f.measures.len().max(1);
    let open: Vec<i32> = f.tuning.iter().map(|t| *t as i32 + f.capo as i32).collect();
    let midi = |x: &Fret| (open.get(x.string as usize).copied().unwrap_or(40) + x.fret as i32).clamp(0, 127);
    let key = f.key.unwrap_or_else(|| likely_key(&f.measures.iter().flat_map(|m| &m.beats).flat_map(|b| &b.notes).filter(|n| !n.dead).map(midi).collect::<Vec<_>>()));
    let first = f.measures.iter().find_map(|m| m.time).unwrap_or((4, 4));
    let mut s = blank(&f.title, &f.composer, &[&f.instr], n, TimeSig::new(first.0, first.1), key, f.tempo.unwrap_or(120.0));
    if s.staves.is_empty() {
        s.add_player(def("electric-guitar").unwrap());
    }
    let staff = s.staves.iter().position(|x| x.kind != StaffKind::Tab).unwrap_or(0);
    let sid = s.staves[staff].id;
    if let Some(tab) = s.tab_of(staff) {
        let t = &mut s.staves[tab];
        (t.tuning, t.lines, t.capo) = (f.tuning.clone(), f.tuning.len() as u8, f.capo);
    }

    // What the bars themselves carry.
    let (mut time, mut bpm) = (first, f.tempo);
    let mut endings: Vec<(usize, usize, String)> = vec![];
    for (i, m) in f.measures.iter().enumerate() {
        let b = s.bar_mut(i);
        if let Some(t) = m.time.filter(|t| *t != time) {
            b.time = Some(TimeSig::new(t.0, t.1));
            time = t;
        }
        b.repeat_start = m.repeat_start;
        b.repeat_end = m.repeat_end;
        if i + 1 < n {
            b.barline = match m.end { End::Single => Barline::Normal, End::Double => Barline::Double, End::Final => Barline::Final };
        }
        if let Some(t) = m.tempo.filter(|t| Some(*t) != bpm) {
            b.tempos.retain(|x| x.tick > 0);
            b.tempos.push(Tempo { id: new_id(), tick: 0, text: String::new(), bpm: t, beat: Dur::new(2, 0), show_bpm: true, capsule: false, dx: 0.0, dy: 0.0, look: Default::default() });
            bpm = Some(t);
        }
        if let Some(t) = &m.section {
            b.rehearsal = Some(Rehearsal { text: t.clone(), ..Default::default() });
        }
        // An ending goes on until its repeat, the next ending or the next section.
        if let Some(t) = &m.ending {
            endings.push((i, i, t.clone()));
        } else if let Some(e) = endings.last_mut().filter(|e| e.1 + 1 == i && f.measures[e.1].repeat_end == 0 && f.measures[e.1].end == End::Single && f.measures[i..].iter().take(8).take_while(|m| m.ending.is_none()).any(|m| m.repeat_end > 0)) {
            e.1 = i;
        }
        if m.upbeat {
            let len: f64 = m.beats.iter().filter_map(|b| b.len).map(|l| l.quarters()).sum();
            let len = (len * Q as f64).round() as Tick;
            if len > 0 && len < s.bar_len(i) {
                s.bar_mut(i).len = Some(len);
            }
        }
    }
    for (b0, b1, text) in endings {
        s.spans.push(Span { id: new_id(), kind: SpanKind::Volta, staff: sid, b0, t0: 0, b1, t1: 0, voice: 0, text, side: 0, dx: 0.0, dy: 0.0, bend: Bend::default() });
    }

    let note = |x: &Fret, key: i8| {
        let mut n = Note::new(Pitch::from_midi(midi(x), key));
        n.string = Some(x.string);
        if x.dead {
            n.head = Head::Cross;
        }
        n.paren = x.ghost;
        n.bend = Curve::up(x.bend as f32);
        n.slide = if x.slide && x.legato { Slide::Legato } else if x.slide { Slide::Shift } else { Slide::No };
        n.hopo = x.legato && !x.slide;
        n.vib = x.vibrato as u8;
        if x.harmonic {
            n.harm = Harm { kind: HarmKind::Natural, node: x.fret as f32 };
        }
        n
    };
    // Events bar by bar; the beat each one came from is found again by its id.
    let mut from: std::collections::HashMap<Id, &Beat> = Default::default();
    let mut bars: Vec<Vec<(Event, (u16, u16))>> = vec![];
    let mut last: Vec<Fret> = vec![];
    for (i, m) in f.measures.iter().enumerate() {
        let key = s.key_at(i);
        let mut out: Vec<(Event, (u16, u16))> = vec![];
        for b in &m.beats {
            let l = b.len.unwrap_or(crate::tabread::found::Len::new(2, 0));
            let (now, tied): (Vec<Fret>, Vec<u8>) = if b.held {
                (last.iter().map(|x| Fret { bend: 0, slide: false, legato: false, ..x.clone() }).collect(), last.iter().map(|x| x.string).collect())
            } else {
                // Only the same sound can go on.
                let on = |x: &&Fret| x.tied && last.iter().any(|l| l.string == x.string && l.fret == x.fret && l.dead == x.dead);
                (b.notes.clone(), b.notes.iter().filter(on).map(|x| x.string).collect())
            };
            if !tied.is_empty() {
                let e = out.last_mut().or_else(|| bars.last_mut().and_then(|v| v.last_mut()));
                if let Some((e, _)) = e {
                    e.notes.iter_mut().filter(|n| n.string.is_some_and(|s| tied.contains(&s))).for_each(|n| n.tie = true);
                }
            }
            let mut e = Event::new(Dur::new(l.base, l.dots), now.iter().map(|x| note(x, key)).collect());
            e.notes.sort_by_key(|n| (n.pitch.midi(), n.string));
            e.grace = b.grace.iter().filter(|_| !now.is_empty()).map(|g| Grace { notes: vec![note(g, key)], dur: Dur::new(3, 0), slash: true }).collect();
            if let Some(t) = b.lyric.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
                e.lyrics.push(Lyric { text: t.trim_end_matches('-').into(), hyphen: t.ends_with('-'), verse: 0, look: Default::default() });
            }
            last = now;
            from.insert(e.id, b);
            out.push((e, l.tup.map_or((1, 1), |t| (t.0 as u16, t.1 as u16))));
        }
        bars.push(out);
    }
    type At = Vec<((usize, Tick), Option<()>, bool)>;
    let (mut mutes, mut rings): (At, At) = (vec![], vec![]);
    for (i, evs) in bars.into_iter().enumerate() {
        if evs.iter().all(|e| e.0.is_rest()) && !evs.iter().any(|e| from.get(&e.0.id).is_some_and(|b| b.chord.is_some() || b.words.is_some())) {
            continue;
        }
        let evs = fit(evs, s.bar_len(i), s.time_at(i)).0;
        let mut t = 0;
        let mut marks = vec![];
        for e in &evs {
            if let Some(b) = from.get(&e.id) {
                mutes.push(((i, t), b.palm.then_some(()), e.is_rest()));
                rings.push(((i, t), b.ring.then_some(()), e.is_rest()));
                if let Some(c) = &b.chord {
                    marks.push(mark(t, MarkKind::Chord(c.replace('♭', "b").replace('♯', "#"))));
                }
                if let Some(w) = &b.words {
                    marks.push(mark(t, MarkKind::Text(w.clone(), TextStyle::Technique)));
                }
            }
            t += e.ticks();
        }
        let c = Arc::make_mut(&mut s.staves[staff].cells[i]);
        c.voices[0] = evs;
        c.marks.extend(marks);
    }
    for (kind, at) in [(SpanKind::PalmMute, mutes), (SpanKind::LetRing, rings)] {
        lines(&at, |_, a, b| s.spans.push(Span { id: new_id(), kind, staff: sid, b0: a.0, t0: a.1, b1: b.0, t1: b.1, voice: 0, text: String::new(), side: 0, dx: 0.0, dy: 0.0, bend: Bend::default() }));
    }
    s.fix_ties(staff);
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tabread::found::{Len, Measure};
    fn beat(len: Len, notes: &[(u8, u8)]) -> Beat {
        Beat { len: Some(len), notes: notes.iter().map(|n| Fret { string: n.0, fret: n.1, sure: 1.0, ..Default::default() }).collect(), ..Default::default() }
    }
    #[test]
    fn a_reading_becomes_a_score() {
        let q = Len::new(2, 0);
        let t = Len { base: 3, dots: 0, tup: Some((3, 2)) };
        let mut one = Measure { beats: vec![beat(q, &[(0, 3), (1, 0)]), beat(q, &[(2, 2)]), beat(t, &[(2, 2)]), beat(t, &[(2, 4)]), beat(t, &[(2, 5)]), beat(q, &[])], time: Some((4, 4)), ..Default::default() };
        one.beats[1].palm = true;
        one.beats[2].palm = true;
        one.beats[2].notes[0].legato = true;
        one.beats[0].chord = Some("B♭m".into());
        // The same sound held into the next bar, which is too short and gets rests.
        let mut two = Measure { beats: vec![beat(q, &[(2, 7)]), beat(q, &[])], repeat_end: 2, ..Default::default() };
        two.beats[1].held = true;
        let f = Found { title: "Study".into(), tuning: vec![64, 59, 55, 50, 45, 38], capo: 2, instr: "guitar".into(), measures: vec![one, two], ..Default::default() };
        let s = build(&f);
        crate::edit::check_sums(&s).unwrap();
        assert_eq!((s.bars.len(), s.bars[1].repeat_end, s.staves[1].capo, s.staves[1].tuning[5]), (2, 2, 2, 38));
        let v = &s.staves[0].cells[0].voices[0];
        assert_eq!(v[0].notes.iter().map(|n| n.pitch.midi()).collect::<Vec<_>>(), [61, 69]);
        assert!(v[2].notes[0].hopo && v[2].tup.is_some() && v[2].tup == v[4].tup);
        assert_eq!(s.staves[0].cells[0].marks[0].kind, MarkKind::Chord("Bbm".into()));
        assert!(s.spans.iter().any(|x| x.kind == SpanKind::PalmMute && x.t0 == Q && x.t1 == 2 * Q));
        let w = &s.staves[0].cells[1].voices[0];
        assert!(w[0].notes[0].tie && !w[1].is_rest() && w[2].is_rest());
        // Saved and read back without loss.
        assert!(crate::files::from_text(&crate::files::to_text(&s)).unwrap() == s);
    }
    #[test]
    fn a_key_is_guessed() {
        assert_eq!(likely_key(&[62, 64, 66, 67, 69, 71, 73, 74]), 2);
        assert_eq!(likely_key(&[60, 62, 64, 65, 67, 69, 70]), -1);
        assert_eq!(likely_key(&[]), 0);
    }
}
