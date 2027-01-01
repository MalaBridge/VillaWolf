//! Rhythm-section writing: slashes, kicks over time, stop time, polychords and styles.

use crate::act::put_mark;
use crate::app::{App, Range, Sel, Words};
use crate::draw::Elem;
use crate::edit::decompose;
use crate::model::*;
use std::collections::HashSet;

/// The styles with a button of their own.
pub const STYLES: [&str; 7] = ["BALLAD", "MEDIUM SWING", "UP SWING", "BOSSA", "LATIN", "FUNK", "STRAIGHT"];

/// Whether a style swings its eighths. None when it leaves that open, as a ballad does.
pub fn swings(t: &str) -> Option<bool> {
    let low = t.to_lowercase();
    if low.contains("swing") {
        Some(true)
    } else if ["straight", "bossa", "latin", "funk", "samba", "rock"].iter().any(|w| low.contains(w)) {
        Some(false)
    } else {
        None
    }
}
/// Words for one player, as opposed to the name of a style.
pub fn cue(t: &str) -> bool {
    let cues = ["time", "fill", "solo", "soli", "break", "kick", "hit", "stop", "play", "comp", "cue", "tacet", "tutti", "walk", "pizz", "arco", "brush", "stick", "enter", "out", "in", "lay", "open", "mute", "with", "follow", "ad"];
    t.to_lowercase().split(|c: char| !c.is_alphabetic()).any(|w| cues.iter().any(|c| w == *c || c.len() > 3 && w.strip_prefix(c).is_some_and(|r| matches!(r, "s" | "es" | "ing"))))
}
/// "F/C" typed as a polychord becomes "F|C"; a bass note after that stays a bass note.
pub fn stack(t: &str) -> String {
    let t: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    if t.contains('|') {
        return t;
    }
    match t.char_indices().find(|&(i, c)| c == '/' && t[i + 1..].starts_with(|c: char| ('A'..='G').contains(&c.to_ascii_uppercase()))) {
        Some((i, _)) => format!("{}|{}", &t[..i], &t[i + 1..]),
        None => t,
    }
}

fn is_time(e: &Event) -> bool {
    e.slash == Slash::Time
}
fn sounds(e: &Event) -> bool {
    !e.is_rest() && !is_time(e)
}

impl Score {
    /// A note `pos` steps from the middle line, as it sounds and in the key.
    fn fixed_pitch(&self, staff: usize, bar: usize, tick: Tick, pos: i32) -> Pitch {
        let (d, c, key) = self.shift_at(staff, bar);
        let diat = self.clef_at(staff, bar, tick).middle() + pos;
        let p = Pitch::from_diatonic(diat, 0);
        if self.staves[staff].kind != StaffKind::Standard {
            return p;
        }
        Pitch { alter: key_alter(key, p.step), ..p }.transpose(-d, -c)
    }
    /// How far apart time slashes stand.
    fn slash_unit(&self, bar: usize) -> Tick {
        let ts = self.time_at(bar);
        if ts.compound() { ts.beat() } else { ts.beat().min(Q) }
    }
    fn time_slashes(&self, staff: usize, bar: usize, from: Tick, to: Tick) -> Vec<Event> {
        let (unit, ts) = (self.slash_unit(bar), self.time_at(bar));
        let mut out = vec![];
        let mut t = from;
        while t < to {
            let end = ((t / unit + 1) * unit).min(to);
            let mut at = t;
            for dur in decompose(t, end, ts, true) {
                let note = Note { head: Head::Slash, ..Note::new(self.fixed_pitch(staff, bar, at, 0)) };
                at += dur.ticks();
                out.push(Event { slash: Slash::Time, ..Event::new(dur, vec![note]) });
            }
            t = end;
        }
        out
    }
    /// Empty some voices, keeping chord names, dynamics and lines that don't hang on notes.
    fn clear_notes(&mut self, staff: usize, bar: usize, r: (Tick, Tick), voices: &[usize]) {
        let (spans, marks) = (self.spans.clone(), self.cell(staff, bar).marks.clone());
        let at = self.bar_start(bar);
        self.clear_range(staff, (at + r.0, at + r.1), Some(voices));
        self.spans = spans;
        if !marks.is_empty() || !self.cell(staff, bar).marks.is_empty() {
            self.cell_mut(staff, bar).marks = marks;
        }
    }
    /// Slurs, slides and trills mean nothing once the melody is gone.
    fn drop_note_lines(&mut self, staff: usize, a: (usize, Tick), z: (usize, Tick)) {
        let id = self.staves[staff].id;
        self.spans.retain(|x| {
            let on_notes = matches!(x.kind, SpanKind::Slur | SpanKind::GlissLine | SpanKind::GlissWavy | SpanKind::Trill);
            !(on_notes && x.staff == id && (x.b0, x.t0) < z && (x.b1, x.t1) >= a)
        });
    }
    /// Events held into the next one of their voice, note for note.
    fn held(&self, staff: usize, bars: std::ops::RangeInclusive<usize>) -> HashSet<Id> {
        let mut out = HashSet::new();
        let end = (*bars.end() + 1).min(self.bars.len() - 1);
        for v in 0..4 {
            let mut last: Option<&Event> = None;
            for b in *bars.start()..=end {
                let evs = &self.cell(staff, b).voices[v];
                if evs.is_empty() {
                    last = None;
                }
                for e in evs {
                    if let Some(l) = last.filter(|l| !l.is_rest() && !e.is_rest()) {
                        if e.notes.iter().all(|n| l.notes.iter().any(|m| m.tie && m.pitch.tone() == n.pitch.tone())) {
                            out.insert(l.id);
                        }
                    }
                    last = Some(e);
                }
            }
        }
        out
    }
    /// The same rhythm on one fixed note.
    fn flatten(&self, e: &Event, staff: usize, bar: usize, tick: Tick, held: &HashSet<Id>, to: Slash) -> Event {
        let keep = art::STACCATO | art::TENUTO | art::ACCENT | art::MARCATO | art::STACCATISSIMO | art::FERMATA | art::BREATH | art::CAESURA;
        let mut out = Event { id: e.id, tup: e.tup, art: e.art & keep, beam: e.beam, sub: e.sub, hidden: e.hidden, color: e.color, ..Event::new(e.dur, vec![]) };
        if to == Slash::Kick || !e.is_rest() {
            out.slash = to;
        }
        if !e.is_rest() {
            out.trem = e.trem;
            let (pos, head) = if to == Slash::Kick { (self.staves[staff].lines.max(1) as i32 + 1, Head::Normal) } else { (0, Head::Slash) };
            let tie = held.contains(&e.id);
            out.notes = vec![Note { tie, head, ..Note::new(self.fixed_pitch(staff, bar, tick, pos)) }];
        }
        out
    }

    /// Fill a passage with stemless slashes, whole beats at a time.
    pub fn fill_slashes(&mut self, staff: usize, a: (usize, Tick), z: (usize, Tick)) {
        let staff = self.source(staff);
        for bar in a.0..=z.0.min(self.bars.len() - 1) {
            let (len, unit) = (self.bar_len(bar), self.slash_unit(bar));
            let from = if bar == a.0 { a.1 / unit * unit } else { 0 };
            let to = if bar == z.0 { ((z.1 + unit - 1) / unit * unit).min(len) } else { len };
            if from >= to {
                continue;
            }
            self.cell_mut(staff, bar).simile = false;
            self.clear_notes(staff, bar, (from, to), &[0, 1, 2, 3]);
            let evs = self.time_slashes(staff, bar, from, to);
            if (from, to) == (0, len) {
                self.cell_mut(staff, bar).voices = [evs, vec![], vec![], vec![]];
            } else {
                let mut t = from;
                for e in evs {
                    let d = e.ticks();
                    self.put(staff, bar, t, 0, e);
                    t += d;
                }
            }
        }
        self.drop_note_lines(staff, a, z);
        self.fix_ties(staff);
    }

    /// Slashes in the staff, with the rhythm that was there as small notes above it.
    /// Works on whole bars. Returns whether there was any rhythm to follow.
    pub fn kicks_over_time(&mut self, staff: usize, b0: usize, b1: usize) -> bool {
        let staff = self.source(staff);
        let held = self.held(staff, b0..=b1);
        let mut found = false;
        for bar in b0..=b1 {
            let from = self.cell(staff, bar).voices.iter().find(|v| v.iter().any(sounds)).cloned().unwrap_or_default();
            let mut t = 0;
            let mut hits = vec![];
            for e in &from {
                hits.push(if e.slash == Slash::Kick { e.clone() } else { self.flatten(e, staff, bar, t, &held, Slash::Kick) });
                t += e.ticks();
            }
            found |= !hits.is_empty();
            let time = self.time_slashes(staff, bar, 0, self.bar_len(bar));
            let cell = self.cell_mut(staff, bar);
            cell.simile = false;
            cell.voices = [time, hits, vec![], vec![]];
        }
        self.drop_note_lines(staff, (b0, 0), (b1 + 1, 0));
        self.fix_ties(staff);
        found
    }

    /// Turn a passage into slashes with stems: the same rhythm at one height.
    pub fn stop_time(&mut self, staff: usize, a: (usize, Tick), z: (usize, Tick)) -> bool {
        let staff = self.source(staff);
        let last = z.0.min(self.bars.len() - 1);
        let held = self.held(staff, a.0..=last);
        let mut found = false;
        for bar in a.0..=last {
            let len = self.bar_len(bar);
            let (from, to) = (if bar == a.0 { a.1 } else { 0 }, if bar == z.0 { z.1.min(len) } else { len });
            let inside = |evs: &[Event]| {
                let mut t = 0;
                evs.iter().any(|e| {
                    t += e.ticks();
                    sounds(e) && t - e.ticks() >= from && t - e.ticks() < to
                })
            };
            let Some(v) = self.cell(staff, bar).voices.iter().position(|v| inside(v)) else { continue };
            found = true;
            let mut t = 0;
            let mut evs = vec![];
            for e in &self.cell(staff, bar).voices[v] {
                evs.push(if t >= from && t < to && !is_time(e) { self.flatten(e, staff, bar, t, &held, Slash::Rhythm) } else { e.clone() });
                t += e.ticks();
            }
            if (from, to) == (0, len) {
                self.cell_mut(staff, bar).voices = [evs, vec![], vec![], vec![]];
            } else {
                self.cell_mut(staff, bar).voices[v] = evs;
                let others: Vec<usize> = (0..4).filter(|x| *x != v).collect();
                self.clear_notes(staff, bar, (from, to), &others);
            }
        }
        if found {
            self.drop_note_lines(staff, a, z);
            self.fix_ties(staff);
        }
        found
    }

    /// Tell rhythm notation apart from ordinary notes after reading MusicXML.
    pub fn spot_slashes(&mut self, staff: usize) {
        for bar in 0..self.bars.len() {
            let cell = self.cell(staff, bar);
            if !cell.voices.iter().flatten().any(|e| e.notes.iter().any(|n| n.head == Head::Slash)) {
                continue;
            }
            let (d, c, _) = self.shift_at(staff, bar);
            let mut voices = cell.voices.clone();
            let time = voices[0].iter().any(is_time);
            for (v, evs) in voices.iter_mut().enumerate() {
                let kicks = time && v > 0 && evs.iter().any(|e| e.cue);
                let mut t = 0;
                for e in evs {
                    if kicks {
                        (e.slash, e.cue) = (Slash::Kick, false);
                    } else if let (Slash::No, [n]) = (e.slash, &e.notes[..]) {
                        let p = if self.staves[staff].kind == StaffKind::Standard { n.pitch.transpose(d, c) } else { n.pitch };
                        if n.head == Head::Slash && p.diatonic() == self.clef_at(staff, bar, t).middle() {
                            e.slash = Slash::Rhythm;
                        }
                    }
                    t += e.ticks();
                }
            }
            self.cell_mut(staff, bar).voices = voices;
        }
    }
}

impl App {
    /// The passage to convert: the selection, or the bar the caret is in.
    fn passage(&mut self) -> Option<Range> {
        if let Some(r) = self.as_range() {
            return Some(r);
        }
        let (staff, bar, _) = self.need_anchor()?;
        Some(Range { s0: staff, s1: staff, a: (bar, 0), b: (bar, self.s().bar_len(bar)) })
    }
    /// Each staff of a passage once, linked tablature with the staff it follows.
    fn sources(&self, r: &Range) -> Vec<usize> {
        let mut v: Vec<usize> = (r.s0..=r.s1).map(|i| self.s().source(i)).collect();
        v.sort();
        v.dedup();
        v
    }
    pub fn slashes(&mut self) {
        let Some(r) = self.passage() else { return };
        let staves = self.sources(&r);
        self.edit("Fill with slashes", |s| staves.iter().for_each(|&i| s.fill_slashes(i, r.a, r.b)));
        self.show_passage(r);
    }
    pub fn kicks(&mut self) {
        let Some(r) = self.passage() else { return };
        let staves = self.sources(&r);
        if staves.iter().any(|&i| self.s().staves[i].kind == StaffKind::Tab) {
            return self.warn("Kicks over time need a drum staff or an ordinary staff, not tablature.");
        }
        let last = if r.b.1 == 0 && r.b.0 > r.a.0 { r.b.0 - 1 } else { r.b.0 }.min(self.s().bars.len() - 1);
        let found = self.edit("Kicks over time", |s| staves.iter().fold(false, |f, &i| s.kicks_over_time(i, r.a.0, last) | f));
        let end = self.s().bar_len(last);
        self.show_passage(Range { a: (r.a.0, 0), b: (last, end), ..r });
        if !found {
            self.warn("There were no notes here, so only the slashes were written. Paste a part first, then press Kicks over time.");
        }
    }
    pub fn stop_time(&mut self) {
        let Some(r) = self.passage() else { return };
        let staves = self.sources(&r);
        let mut trial = self.s().clone();
        if !staves.iter().fold(false, |f, &i| trial.stop_time(i, r.a, r.b) | f) {
            return self.warn("There are no notes here to turn into stop time. Paste a part first.");
        }
        self.edit("Stop time", |s| *s = trial);
        self.show_passage(r);
    }
    /// Keep the passage selected, so another button can follow. With the caret on, leave it.
    fn show_passage(&mut self, r: Range) {
        if self.caret.is_none() {
            self.select(Sel::Range(r));
        }
    }

    /// A style over the score and every part. Pressing the same one again takes it away.
    pub fn style_mark(&mut self, text: &str) {
        let Some((_, bar, tick)) = self.need_anchor() else { return };
        self.put_style(bar, tick, text);
    }
    pub fn put_style(&mut self, bar: usize, tick: Tick, text: &str) {
        let now = self.s().bars[..=bar].iter().flat_map(|b| b.tempos.iter()).last().map_or(120.0, |x| x.quarter_bpm() as f32);
        self.edit("Style", |s| {
            let v = &mut s.bar_mut(bar).tempos;
            match v.iter_mut().find(|t| t.tick == tick) {
                Some(t) if t.capsule && t.text == text => (t.text, t.capsule) = (String::new(), false),
                Some(t) => (t.text, t.capsule) = (text.into(), true),
                None => v.push(Tempo { id: new_id(), tick, text: text.into(), bpm: now, beat: Dur::new(2, 0), show_bpm: false, capsule: true, dx: 0.0, dy: 0.0, look: Default::default() }),
            }
            v.retain(|t| t.show_bpm || !t.text.is_empty());
            v.sort_by_key(|t| t.tick);
        });
    }

    /// Turn the selected slash chord into a polychord and back, or type a new one.
    pub fn polychord(&mut self) {
        let picked = match &self.sel {
            Sel::Items(v) => v.iter().find_map(|e| if let Elem::Mark { staff, bar, id } = *e { Some((staff, bar, id)) } else { None }),
            _ => None,
        };
        let old = picked.and_then(|(staff, bar, id)| self.s().cell(staff, bar).marks.iter().find(|m| m.id == id).cloned().map(|m| (staff, bar, m)));
        if let Some((staff, bar, m)) = old {
            if let MarkKind::Chord(t) = &m.kind {
                let new = if t.contains('|') { t.replacen('|', "/", 1) } else { stack(t) };
                if new != *t {
                    return self.edit("Polychord", |s| put_mark(s, staff, bar, Mark { kind: MarkKind::Chord(new), ..m }));
                }
            }
        }
        self.start_typing(Words::Poly);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Prefs;
    use crate::edit::{blank, check_sums};

    fn app(names: &[&str], ts: TimeSig) -> App {
        let mut a = App::new(Prefs::default(), true);
        a.open_score(blank("t", "", names, 4, ts, 2, 120.0), None, true);
        a
    }
    fn bars(a: &mut App, staff: usize, b0: usize, b1: usize) {
        let end = a.s().bar_len(b1);
        a.select(Sel::Range(Range { s0: staff, s1: staff, a: (b0, 0), b: (b1, end) }));
    }
    fn ev(base: i8, dots: u8, midi: &[i32], tie: bool) -> Event {
        Event::new(Dur::new(base, dots), midi.iter().map(|m| Note { tie, ..Note::new(Pitch::from_midi(*m, 0)) }).collect())
    }
    /// Bar 1: a dotted quarter chord, an eighth tied to a half. Bar 2: half held over, rest.
    fn melody(a: &mut App, staff: usize) {
        a.edit("m", |s| {
            s.cell_mut(staff, 0).voices[0] = vec![Event { art: art::ACCENT | art::TRILL, ..ev(2, 1, &[60, 64], false) }, ev(3, 0, &[67], true), ev(1, 0, &[67], true)];
            s.cell_mut(staff, 1).voices[0] = vec![ev(1, 0, &[67], false), ev(1, 0, &[], false)];
            s.cell_mut(staff, 0).marks.push(Mark { id: new_id(), tick: 0, kind: MarkKind::Chord("C7".into()), dx: 0.0, dy: 0.0, look: Default::default() });
        });
    }
    fn there_and_back(s: &Score) -> Score {
        let file = crate::files::from_text(&crate::files::to_text(s)).unwrap();
        assert_eq!(file.staves, s.staves, "a saved score opens the same");
        crate::musicxml::import(&crate::musicxml::export(s).0.as_bytes()).unwrap().0
    }

    #[test]
    fn slashes_fill_beats_and_keep_chords() {
        for (ts, n) in [(TimeSig::new(4, 4), 4), (TimeSig::new(3, 4), 3), (TimeSig::new(2, 2), 4), (TimeSig::new(6, 8), 2), (TimeSig::new(7, 8), 7)] {
            let mut a = app(&["trumpet-bb"], ts);
            a.edit("c", |s| s.cell_mut(0, 0).marks.push(Mark { id: new_id(), tick: 0, kind: MarkKind::Chord("C7".into()), dx: 0.0, dy: 0.0, look: Default::default() }));
            bars(&mut a, 0, 0, 1);
            a.run("jazz.slashes");
            let c = a.s().cell(0, 0);
            assert_eq!(c.voices[0].len(), n, "{ts:?}");
            assert_eq!(c.marks.len(), 1);
            assert!(check_sums(a.s()).is_ok());
            let an = crate::engrave::analyse(a.s(), 0);
            assert!(an[0].chords.iter().all(|c| c.heads[0].pos == 0 && c.heads[0].acc.is_none() && c.beam.is_none()));
            assert!(crate::perform::perform(a.s()).hits.is_empty(), "free slashes make no sound");
        }
    }
    #[test]
    fn part_of_a_bar_can_be_filled() {
        let mut a = app(&["flute"], TimeSig::new(4, 4));
        melody(&mut a, 0);
        a.select(Sel::Range(Range { s0: 0, s1: 0, a: (0, 2 * Q), b: (0, 4 * Q) }));
        a.run("jazz.slashes");
        let v = &a.s().cell(0, 0).voices[0];
        assert_eq!(v.iter().filter(|e| is_time(e)).count(), 2);
        assert_eq!(v[0].notes.len(), 2, "the first chord stays");
        assert!(check_sums(a.s()).is_ok());
    }
    #[test]
    fn kicks_go_over_the_slashes() {
        let mut a = app(&["drum-kit"], TimeSig::new(4, 4));
        melody(&mut a, 0);
        bars(&mut a, 0, 0, 2);
        a.run("jazz.kicks");
        let look = |s: &Score| {
            let c = s.cell(0, 0);
            assert!(c.voices[0].len() == 4 && c.voices[0].iter().all(is_time));
            assert_eq!(c.voices[1].iter().map(|e| (e.dur.base, e.dur.dots, e.notes.len(), e.slash)).collect::<Vec<_>>(), [(2, 1, 1, Slash::Kick), (3, 0, 1, Slash::Kick), (1, 0, 1, Slash::Kick)]);
            assert_eq!(c.voices[1].iter().map(|e| e.notes[0].tie).collect::<Vec<_>>(), [false, true, true]);
            assert!(s.cell(0, 1).voices[1].iter().all(|e| e.slash == Slash::Kick), "rests too");
            assert!(s.cell(0, 2).voices[1].is_empty() && s.cell(0, 2).voices[0].len() == 4);
            let an = crate::engrave::analyse(s, 0);
            assert!(an[0].chords.iter().filter(|c| c.v == 1).all(|c| c.up && c.k < 1.0 && c.heads[0].pos == 6));
        };
        look(a.s());
        assert!(check_sums(a.s()).is_ok());
        assert_eq!(a.s().cell(0, 0).voices[1][0].art, art::ACCENT);
        assert_eq!(crate::perform::perform(a.s()).hits.len(), 2, "the drummer plays the hits");
        look(&there_and_back(a.s()));
        // Pressing it again changes nothing.
        let was = a.s().cell(0, 0).voices[1].clone();
        bars(&mut a, 0, 0, 2);
        a.run("jazz.kicks");
        assert_eq!(a.s().cell(0, 0).voices[1], was);
    }
    #[test]
    fn stop_time_keeps_only_the_rhythm() {
        for name in ["piano", "bass-guitar", "trumpet-bb", "drum-kit", "guitar-tab"] {
            let mut a = app(&[name], TimeSig::new(4, 4));
            melody(&mut a, 0);
            bars(&mut a, 0, 0, 1);
            a.run("jazz.stop");
            let look = |s: &Score| {
                let v = &s.cell(0, 0).voices[0];
                assert_eq!(v.iter().map(|e| (e.dur.base, e.dur.dots, e.notes.len(), e.slash)).collect::<Vec<_>>(), [(2, 1, 1, Slash::Rhythm), (3, 0, 1, Slash::Rhythm), (1, 0, 1, Slash::Rhythm)], "{name}");
                assert_eq!(v.iter().map(|e| e.notes[0].tie).collect::<Vec<_>>(), [false, true, true], "{name}");
                assert!(s.cell(0, 1).voices[0][1].is_rest());
            };
            look(a.s());
            assert_eq!(a.s().cell(0, 0).marks.len(), 1);
            let an = crate::engrave::analyse(a.s(), 0);
            assert!(an[0].chords.iter().all(|c| !c.up && c.heads[0].pos == 0));
            if name != "guitar-tab" {
                look(&there_and_back(a.s()));
            }
        }
    }
    #[test]
    fn polychords_are_not_slash_chords() {
        let mut a = app(&["piano"], TimeSig::new(4, 4));
        for (i, (cmd, typed, want)) in [("jazz.poly", "f / c", "F|C"), ("type.chord", "c/g", "C/G"), ("jazz.poly", "Ebmaj7/C7", "Ebmaj7|C7"), ("type.chord", "D|C7/G", "D|C7/G")].into_iter().enumerate() {
            a.select(Sel::Items(vec![Elem::BarRest { staff: 0, bar: i }]));
            a.run(cmd);
            a.typing.as_mut().unwrap().text = typed.into();
            a.commit_typing(None);
            assert_eq!(a.s().cell(0, i).marks[0].kind, MarkKind::Chord(want.into()));
        }
        let back = there_and_back(a.s());
        for i in 0..4 {
            assert_eq!(back.cell(0, i).marks[0].kind, a.s().cell(0, i).marks[0].kind);
        }
        // The button turns a selected slash chord into a polychord and back.
        let id = a.s().cell(0, 1).marks[0].id;
        for want in ["C|G", "C/G"] {
            a.select(Sel::Items(vec![Elem::Mark { staff: 0, bar: 1, id }]));
            a.run("jazz.poly");
            assert_eq!(a.s().cell(0, 1).marks[0].kind, MarkKind::Chord(want.into()));
        }
    }
    #[test]
    fn styles_sit_with_the_tempo_and_swing() {
        let mut a = app(&["piano"], TimeSig::new(4, 4));
        a.edit("m", |s| s.cell_mut(0, 0).voices[0] = (0..8).map(|_| ev(3, 0, &[60], false)).collect());
        let off = |a: &App| crate::perform::perform(a.s()).hits[1].at;
        a.select(Sel::Items(vec![Elem::BarRest { staff: 0, bar: 0 }]));
        a.run("feel.1");
        let t = a.s().bars[0].tempos.clone();
        assert_eq!((t.len(), t[0].text.as_str(), t[0].capsule), (1, "MEDIUM SWING", true));
        assert!((t[0].quarter_bpm() - 120.0).abs() < 0.01, "the speed stays");
        assert!((off(&a) - 1.0 / 3.0).abs() < 0.01);
        let back = there_and_back(a.s());
        assert_eq!((back.bars[0].tempos[0].text.as_str(), back.bars[0].tempos[0].capsule), ("MEDIUM SWING", true));
        a.run("feel.6");
        assert!((off(&a) - 0.25).abs() < 0.01);
        a.run("feel.6");
        assert!(a.s().bars[0].tempos.iter().all(|t| !t.capsule), "the same button takes it away");
    }
}
