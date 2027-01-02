//! Editing actions: writing notes, changing them, adding marks, working on passages and
//! typing words. Each is one undoable step.

use crate::app::*;
use crate::commands::beam_mode;
use crate::draw::{Elem, What};
use crate::edit::*;
use crate::engrave::{analyse, grouped};
use crate::model::*;
use crate::perform::GHOST;
use crate::strings::Tone;
use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

impl App {
    // ------------------------------------------------------------ writing notes

    /// Letter keys: C–B as step 0–6. `add` stacks onto a chord instead.
    pub fn letter(&mut self, step: i8, add: bool) {
        let Some((staff, bar, _)) = self.anchor() else {
            return self.warn("Press N to start writing, or select a note to change it.");
        };
        let s = self.s();
        let (_, _, key) = s.shift_at(staff, bar);
        let perc = s.staves[staff].kind == StaffKind::Percussion;
        let last = self.last_pitch;
        // Nearest octave to the note before.
        let near = |from: i32| {
            let base = from - from.rem_euclid(7) + step as i32;
            [base - 7, base, base + 7].into_iter().min_by_key(|d| ((d - from).abs(), *d)).unwrap()
        };
        let alter: Alt = if perc { Alt::default() } else { self.pen.acc.unwrap_or(key_alter(key, step).into()) };
        if !add && self.caret.is_some() {
            return self.write(Pitch::from_diatonic(near(last.diatonic()), 0).with(alter));
        }
        let tg: Vec<Target> = if self.caret.is_some() { self.prev_event().into_iter().collect() } else { self.targets() };
        if tg.is_empty() {
            return self.warn("Write a note first, then add to it.");
        }
        let mut heard = None;
        let sel = self.sel.clone();
        let new_sel = self.edit(if add { "Add note to chord" } else { "Change pitch" }, |s| {
            let mut out = vec![];
            for &(staff, bar, voice, id, _) in &tg {
                let (d, c, _) = s.shift_at(staff, bar);
                let perc = s.staves[staff].kind == StaffKind::Percussion;
                let Some(e) = s.event_mut(staff, bar, voice, id) else { continue };
                // Which head of the chord is meant.
                let n = match &sel {
                    Sel::Items(v) => v.iter().find_map(|x| match x {
                        Elem::Note { ev, n, .. } if *ev == id => Some(*n),
                        _ => None,
                    }),
                    _ => None,
                }
                .unwrap_or(0);
                let from = if e.is_rest() {
                    last
                } else if add {
                    e.notes.last().unwrap().pitch.transpose(d, c)
                } else {
                    e.notes[n.min(e.notes.len() - 1)].pitch.transpose(d, c)
                };
                let mut di = near(from.diatonic());
                if add && !e.is_rest() {
                    di = from.diatonic() - from.diatonic().rem_euclid(7) + step as i32;
                    if di <= from.diatonic() {
                        di += 7;
                    }
                }
                let p = Pitch::from_diatonic(di, 0).with(alter).transpose(-d, -c);
                let mut note = Note::new(p);
                if perc {
                    note.head = drum_head(di);
                }
                heard = Some(note.clone());
                let at = if add || e.is_rest() {
                    e.notes.push(note);
                    e.notes.sort_by_key(|n| (n.pitch.tone(), n.pitch.diatonic()));
                    e.notes.iter().position(|n| n.pitch == p).unwrap_or(0)
                } else {
                    let n = n.min(e.notes.len() - 1);
                    e.notes[n] = Note { pitch: p, string: None, tie: false, ..e.notes[n].clone() };
                    n
                };
                out.push(Elem::Note { staff, bar, voice, ev: id, n: at });
                s.fix_ties(staff);
            }
            out
        });
        if self.caret.is_none() && !new_sel.is_empty() {
            self.select(Sel::Items(new_sel));
        }
        if let Some(n) = heard {
            let (d, c, _) = self.s().shift_at(staff, bar);
            self.last_pitch = n.pitch.transpose(d, c);
            self.hear(staff, bar, &[n]);
        }
    }
    /// The event that ends at the caret.
    pub fn prev_event(&self) -> Option<Target> {
        let c = self.caret?;
        for b in (c.bar.saturating_sub(1)..=c.bar).rev() {
            if let Some((t, e)) = self.events(c.staff, b, self.pen.voice).iter().rev().find(|(t, _)| (b, *t) < (c.bar, c.tick)) {
                return Some((c.staff, b, self.pen.voice, e.id, *t));
            }
        }
        None
    }
    /// Write a note, given as written pitch, at the caret and move on.
    pub fn write(&mut self, written: Pitch) {
        let Some(c) = self.caret else { return };
        let (d, cc, _) = self.s().shift_at(c.staff, c.bar);
        let p = written.transpose(-d, -cc);
        let mut n = Note::new(p);
        if self.s().staves[c.staff].kind == StaffKind::Percussion {
            n.head = drum_head(p.diatonic());
        }
        if let Some(h) = self.pen.head {
            n.head = h;
        }
        self.last_pitch = written;
        self.write_notes(vec![n], true);
    }
    /// Write a chord, or a rest when there are no notes.
    pub fn write_notes(&mut self, notes: Vec<Note>, advance: bool) {
        let Some(c) = self.caret else { return };
        let pen = self.pen.clone();
        let mut notes = notes;
        // A tie asked for after the last note, now that its second note is here.
        let held = pen.tie.and_then(|id| self.prev_event().filter(|p| p.3 == id));
        let more = &pen.more;
        for n in &mut notes {
            n.paren |= more.paren;
            if more.acc != AccMode::Auto {
                n.acc = more.acc;
            }
        }
        self.hear(c.staff, c.bar, &notes);
        if pen.grace > 0 {
            // Grace notes hang on the note at the caret.
            let ok = self.edit("Write grace note", |s| {
                let mut t = 0;
                for e in &mut s.cell_mut(c.staff, c.bar).voices[pen.voice] {
                    if t == c.tick && !e.is_rest() {
                        e.grace.push(Grace { notes, dur: Dur::new(3, 0), slash: pen.grace == 1 });
                        return true;
                    }
                    t += e.ticks();
                }
                false
            });
            if !ok {
                self.never_mind();
                self.warn("Grace notes lead into a note. Move the caret onto one first.");
            }
            return;
        }
        let before = self.prev_event();
        let end = self.edit(if notes.is_empty() { "Write rest" } else { "Write note" }, |s| {
            let mut e = Event::new(pen.dur, notes);
            e.tup = s.tup_at(c.staff, c.bar, pen.voice, c.tick).map(|t| t.0);
            e.art = pen.art;
            e.cue = more.cue;
            if !e.is_rest() {
                (e.trem, e.beam, e.sub) = (more.trem, more.beam, more.sub);
                (e.arpeggio, e.arp_dir) = (more.arpeggio.is_some(), more.arpeggio.unwrap_or(0));
            }
            let r = s.put(c.staff, c.bar, c.tick, pen.voice, e);
            if let Some(x) = held.and_then(|p| s.event_mut(p.0, p.1, p.2, p.3)) {
                x.notes.iter_mut().for_each(|n| n.tie = true);
            }
            s.fix_ties(c.staff);
            // The note before slides into this one.
            if let Some(p) = before {
                s.same_string((p.0, p.1, p.2, p.3));
            }
            // Always leave a fresh bar to write into.
            if advance && r.0 .0 >= s.bars.len() {
                s.insert_bars(s.bars.len(), 1);
            }
            r.0
        });
        if advance {
            self.caret = Some(Caret { bar: end.0, tick: end.1, ..c });
        }
        if let Some(p) = held {
            if !self.s().find_event(p.0, p.1, p.2, p.3).map_or(false, |e| e.1.notes.iter().any(|n| n.tie)) {
                self.warn("A tie needs the same pitch again, so it was left out.");
            }
        }
        self.pen.tie = None;
        self.pen.acc = None;
        // A dot counts for one note, like an accidental.
        self.pen.dur.dots = 0;
        self.pen.more.acc = AccMode::Auto;
        self.reveal = true;
    }
    /// Empty the whole bar in the voice being written, or in the bars of the selected notes.
    pub fn bar_rest(&mut self) {
        let mut at: Vec<(usize, usize, usize)> = match self.caret {
            Some(c) => vec![(c.staff, c.bar, self.pen.voice)],
            None => self.targets().iter().map(|t| (t.0, t.1, t.2)).collect(),
        };
        at.dedup();
        if at.is_empty() {
            return self.warn("Select a note in the bar that should rest.");
        }
        let caret = self.caret;
        self.edit("Bar rest", |s| {
            for &(st, b, v) in &at {
                let c = s.cell_mut(st, b);
                c.voices[v].clear();
                c.simile = false;
                s.fix_ties(st);
            }
            if caret.map_or(false, |c| c.bar + 1 >= s.bars.len()) {
                s.insert_bars(s.bars.len(), 1);
            }
        });
        if let Some(c) = &mut self.caret {
            (c.bar, c.tick) = (c.bar + 1, 0);
            self.reveal = true;
        } else if !matches!(self.sel, Sel::Range(_)) {
            self.select(Sel::Items(vec![Elem::BarRest { staff: at[0].0, bar: at[0].1 }]));
        }
    }
    /// Add the note `n` steps of the scale away, counted as musicians do: 3 is a third above,
    /// -3 a third below. Starts from the chosen head, else from the top or bottom of the chord.
    pub fn interval(&mut self, n: i32) {
        let by = n.signum() * (n.abs() - 1);
        let writing = self.caret.is_some();
        if let (Some(c), 1..) = (self.caret, self.pen.grace) {
            // The last grace note before the note at the caret.
            let v = self.pen.voice;
            let Some(id) = self.events(c.staff, c.bar, v).iter().find(|e| e.0 == c.tick && !e.1.grace.is_empty()).map(|e| e.1.id) else {
                return self.warn("Write a grace note first, then add to it.");
            };
            let (d, cc, key) = self.s().shift_at(c.staff, c.bar);
            return self.edit("Add interval", |s| {
                if let Some(g) = s.event_mut(c.staff, c.bar, v, id).and_then(|e| e.grace.last_mut()) {
                    add_interval(&mut g.notes, None, by, n > 0, (d, cc, key), false);
                }
            });
        }
        let tg: Vec<Target> = if writing { self.prev_event().into_iter().collect() } else { self.targets() };
        let s = self.s();
        let sound: Vec<Target> = tg.into_iter().filter(|t| s.find_event(t.0, t.1, t.2, t.3).map_or(false, |e| !e.1.is_rest())).collect();
        if sound.is_empty() {
            return self.warn(if writing { "Write a note first. A digit then adds an interval to it." } else { "Select a note first. A digit then adds an interval to it." });
        }
        if !writing && sound.iter().all(|t| s.staves[t.0].kind == StaffKind::Tab) {
            return self.warn("On tablature the digits are frets. Press N first, then type them.");
        }
        // With several heads of one chord chosen, the outermost counts.
        let from: Vec<Option<usize>> = sound
            .iter()
            .map(|t| match &self.sel {
                Sel::Items(v) if !writing => {
                    let hs = v.iter().filter_map(|x| if let Elem::Note { ev, n, .. } = x { (*ev == t.3).then_some(*n) } else { None });
                    if n > 0 { hs.max() } else { hs.min() }
                }
                _ => None,
            })
            .collect();
        let items = matches!(self.sel, Sel::Items(_));
        let new = self.edit("Add interval", |s| {
            let mut new = vec![];
            for (&(staff, bar, voice, ev, _), h) in sound.iter().zip(from) {
                let shift = s.shift_at(staff, bar);
                let perc = s.staves[staff].kind == StaffKind::Percussion;
                if let Some(e) = s.event_mut(staff, bar, voice, ev) {
                    new.push(Elem::Note { staff, bar, voice, ev, n: add_interval(&mut e.notes, h, by, n > 0, shift, perc) });
                }
                s.fix_ties(staff);
            }
            new
        });
        if !writing && items {
            self.select(Sel::Items(new));
        }
        let t = sound[0];
        let ns = self.s().find_event(t.0, t.1, t.2, t.3).map(|e| e.1.notes.clone()).unwrap_or_default();
        self.hear(t.0, t.1, &ns);
    }
    /// The pitch tools of the keypad: move by staff steps, then flatten or sharpen. `again` goes
    /// on with the same drag, as one undo step.
    pub fn correct(&mut self, steps: i32, acc: i32, again: bool) {
        let was = self.sel.clone();
        if self.caret.is_some() {
            let el = self.prev_event().and_then(|p| self.s().find_event(p.0, p.1, p.2, p.3).map(|e| self.elem_at(p.0, p.1, p.2, e.1)));
            self.sel = Sel::Items(el.into_iter().collect());
        }
        let base = self.undo.len() + !again as usize;
        if self.targets().is_empty() {
            self.warn("Write or select a note first.");
        } else {
            if steps != 0 {
                self.nudge_sel(steps, 0);
            }
            if acc != 0 {
                self.bend_alter(acc);
            }
            while self.undo.len() > base {
                self.undo.pop();
            }
        }
        if let Some(c) = self.caret {
            self.sel = was;
            self.last_pitch = self.near_pitch(c.staff, c.bar, c.tick);
        }
    }
    pub fn write_rest(&mut self) {
        if self.caret.is_some() {
            return self.write_notes(vec![], true);
        }
        let t = self.targets();
        if t.is_empty() {
            return;
        }
        // The rests stay selected, so their value can be changed next.
        let sel = match self.sel {
            Sel::Items(_) => Sel::Items(t.iter().map(|x| Elem::Rest { staff: x.0, bar: x.1, voice: x.2, ev: x.3 }).collect()),
            _ => self.sel.clone(),
        };
        self.edit("Turn into rests", |s| t.iter().for_each(|x| s.hush(x.0, x.1, x.2, x.3)));
        self.select(sel);
    }
    /// What a fretted instrument shows: the selected one, or the first in the score.
    pub fn fret_player(&self) -> Option<Id> {
        let s = self.score.as_ref()?;
        let here = self.anchor().map(|a| s.staves[a.0].player);
        match here.filter(|_| !matches!(self.sel, Sel::None) || self.caret.is_some()) {
            Some(p) => s.fret_view(p).map(|_| p),
            None => self.view().staves.iter().map(|&i| s.staves[i].player).find(|p| s.fret_view(*p).is_some()),
        }
    }
    pub fn set_fret_view(&mut self, player: Id, v: FretView) {
        if self.s().fret_view(player) == Some(v) {
            return;
        }
        let n = self.s().staves.len();
        self.edit(
            match v {
                FretView::Both => "Show notation and tab",
                FretView::Tab => "Show tab only",
                FretView::Notation => "Show notation only",
            },
            |s| s.set_fret_view(player, v),
        );
        if self.s().staves.len() != n {
            // A new staff moved the others along.
            self.select(Sel::None);
            self.caret = None;
        }
    }
    /// The selected note, when it is a number on a tablature staff.
    pub fn tab_note(&self) -> Option<(Target, usize)> {
        let (None, Sel::Items(v)) = (self.caret, &self.sel) else { return None };
        let [Elem::Note { staff, n, .. }] = v[..] else { return None };
        (self.s().staves[staff].kind == StaffKind::Tab).then(|| self.first_target().map(|t| (t, n)))?
    }
    /// A digit typed with a number on the tablature selected: the note moves to that fret.
    pub fn refret(&mut self, digit: u8) {
        let Some((t, n)) = self.tab_note() else { return };
        let tuning = self.s().staves[t.0].open();
        let Some(e) = self.s().find_event(t.0, t.1, t.2, t.3).map(|e| e.1.clone()) else { return };
        let fr = crate::staffdraw::tab_frets(&e.notes, &tuning);
        let Some(string) = fr.iter().find(|f| f.0 == n).map(|f| f.1) else {
            return self.warn("This note has no place on the strings.");
        };
        let two = self.fret_typed.filter(|(at, last)| at.elapsed().as_millis() < 900 && *last > 0 && last * 10 + digit <= 24);
        let f = two.map_or(digit, |x| x.1 * 10 + digit);
        let p = Pitch::from_midi((tuning[string as usize] + f) as i32, self.s().key_at(t.1));
        self.edit_smooth("Change fret", |s| {
            if let Some(x) = s.event_mut(t.0, t.1, t.2, t.3) {
                fr.iter().for_each(|f| x.notes[f.0].string = Some(f.1));
                x.notes[n].pitch = p;
                x.notes.sort_by_key(|n| n.pitch.tone());
            }
            s.fix_ties(t.0);
        });
        self.fret_typed = Some((Instant::now(), f));
        let now = self.s().find_event(t.0, t.1, t.2, t.3).map(|e| e.1.notes.clone()).unwrap_or_default();
        if let Some(n) = now.iter().position(|x| x.string == Some(string)) {
            self.select(Sel::Items(vec![Elem::Note { staff: t.0, bar: t.1, voice: t.2, ev: t.3, n }]));
            self.hear(t.0, t.1, &now[n..n + 1]);
        }
    }
    /// A digit typed on a tablature staff.
    pub fn fret(&mut self, digit: u8) {
        let Some(c) = self.caret else { return };
        let mut f = digit;
        let mut dots = self.pen.dur.dots;
        if let Some((t, last)) = self.fret_typed {
            // Two digits in quick succession make one fret.
            if t.elapsed().as_millis() < 900 && last > 0 && last * 10 + digit <= 24 {
                f = last * 10 + digit;
                // The first digit used up the dot; the whole number gets it back.
                dots = self.events(c.staff, c.bar, self.pen.voice).iter().find(|e| e.0 == c.tick).map_or(dots, |e| e.1.dur.dots);
                self.never_mind();
                self.caret = Some(c);
            }
        }
        self.fret_typed = Some((Instant::now(), f));
        self.write_fret(f, dots);
    }
    /// A fret on the string at the caret. Other strings already there stay.
    pub fn write_fret(&mut self, f: u8, dots: u8) {
        let Some(c) = self.caret else { return };
        let tuning = self.s().staves[c.staff].open();
        let Some(open) = tuning.get(c.string as usize) else { return };
        let p = Pitch::from_midi((*open + f) as i32, self.s().key_at(c.bar));
        let note = Note { string: Some(c.string), ..Note::new(p) };
        let have = self.events(c.staff, c.bar, self.pen.voice).into_iter().find(|e| e.0 == c.tick && !e.1.is_rest());
        let Some((_, e)) = have else {
            self.pen.dur.dots = dots;
            return self.write_notes(vec![note], false);
        };
        // Other strings already sounding here stay in the chord.
        self.hear(c.staff, c.bar, std::slice::from_ref(&note));
        let v = self.pen.voice;
        self.edit("Write fret", |s| {
            if let Some(x) = s.event_mut(c.staff, c.bar, v, e.id) {
                let fr = crate::staffdraw::tab_frets(&x.notes, &tuning);
                // Pin the others to the strings they are shown on.
                fr.iter().for_each(|f| x.notes[f.0].string = Some(f.1));
                x.notes.retain(|n| n.string != Some(c.string));
                x.notes.push(note);
                x.notes.sort_by_key(|n| n.pitch.tone());
            }
        });
    }
    /// Backspace while writing.
    pub fn rub_out(&mut self) {
        let Some(p) = self.prev_event() else { return };
        self.edit("Delete note", |s| s.silence(p.0, p.1, p.2, p.3));
        if let Some(c) = &mut self.caret {
            (c.bar, c.tick) = (p.1, p.4);
        }
        self.reveal = true;
    }
    pub fn hear(&mut self, staff: usize, bar: usize, notes: &[Note]) {
        if !self.prefs.hear_notes || self.speaker.playing() {
            return;
        }
        let s = self.s();
        let instr = s.instr_at(staff, bar);
        let drums = s.staves[staff].kind == StaffKind::Percussion;
        for n in notes.iter().take(6) {
            let key = if drums { drum_midi(&n.pitch, n.head) } else { n.pitch.midi().clamp(0, 127) as u8 };
            // On strings a cross is a damped note, a diamond a harmonic.
            let tone = match n.head {
                _ if s.tab_of(staff).is_none() => Tone::Plain,
                Head::Cross => Tone::Dead,
                Head::Diamond => Tone::Harmonic,
                _ if n.harm.kind != HarmKind::No => Tone::Harmonic,
                _ => Tone::Plain,
            };
            let soft = drums && n.paren || tone == Tone::Dead && n.paren;
            self.tap_as(instr.program, Some(instr), key, if drums { 0.0 } else { n.pitch.cents as f32 / 100.0 }, if soft { 0.65 * GHOST } else { 0.65 }, 0.35, tone);
        }
    }
    /// A key pressed on a MIDI keyboard.
    pub fn midi_note(&mut self, key: u8, chord: bool) {
        if self.score.is_none() {
            return;
        }
        let Some(c) = self.caret else {
            self.tap(0, None, key, 0.6, 0.3);
            return;
        };
        let p = Pitch::from_midi(key as i32, self.s().key_at(c.bar));
        if let (true, Some(x)) = (chord, self.prev_event()) {
            // Keys struck together build one chord.
            return self.edit("Add note to chord", |s| {
                if let Some(e) = s.event_mut(x.0, x.1, x.2, x.3) {
                    if !e.notes.iter().any(|n| n.pitch.midi() == key as i32) {
                        e.notes.push(Note::new(p));
                        e.notes.sort_by_key(|n| n.pitch.tone());
                    }
                }
            });
        }
        if self.s().staves[c.staff].kind == StaffKind::Percussion {
            let (p, h) = drum_from_midi(key);
            self.write_notes(vec![Note { head: h, ..Note::new(p) }], true);
        } else {
            let (d, cc, _) = self.s().shift_at(c.staff, c.bar);
            self.last_pitch = p.transpose(d, cc);
            self.write_notes(vec![Note::new(p)], true);
        }
    }

    // ------------------------------------------------------------ changing notes

    /// Change each selected chord. The second argument names a head if single heads are chosen.
    pub fn each(&mut self, label: &str, f: impl Fn(&mut Event, Option<usize>)) {
        let t = self.targets();
        if t.is_empty() {
            return self.warn("Select one or more notes first.");
        }
        let one: Vec<(Id, usize)> = match &self.sel {
            Sel::Items(v) => v.iter().filter_map(|e| match e {
                Elem::Note { ev, n, .. } => Some((*ev, *n)),
                Elem::Extra { ev, what, .. } => what.head().map(|n| (*ev, n)),
                _ => None,
            }).collect(),
            _ => vec![],
        };
        self.edit(label, |s| {
            for x in &t {
                if let Some(e) = s.event_mut(x.0, x.1, x.2, x.3) {
                    f(e, one.iter().find(|o| o.0 == x.3).map(|o| o.1));
                }
            }
            let mut st: Vec<usize> = t.iter().map(|x| x.0).collect();
            st.dedup();
            st.into_iter().for_each(|i| s.fix_ties(i));
        });
    }
    /// Apply to the chosen head, or to the whole chord when a passage is selected.
    pub fn heads(&mut self, label: &str, f: impl Fn(&mut Note)) {
        self.each(label, |e, h| match h {
            Some(i) => {
                if let Some(n) = e.notes.get_mut(i) {
                    f(n)
                }
            }
            None => e.notes.iter_mut().for_each(&f),
        });
    }
    pub fn set_dur(&mut self, base: i8) {
        self.pen.dur = Dur::new(base, 0);
        if self.caret.is_none() && self.has_notes() {
            self.redur(|d| Dur::new(base, if d.base == base { d.dots } else { 0 }));
        }
    }
    /// Switch one, two or three dots on or off.
    pub fn dot(&mut self, n: u8) {
        // The smallest dot must still fit the smallest step, a 128th.
        let fits = |d: Dur| d.base + n as i8 <= 7;
        let to = |d: Dur| Dur::new(d.base, if d.dots == n { 0 } else { n });
        if self.caret.is_none() && self.has_notes() {
            let s = self.s();
            let evs: Vec<Dur> = self.targets().iter().filter_map(|t| s.find_event(t.0, t.1, t.2, t.3)).map(|e| e.1.dur).collect();
            if evs.iter().any(|d| !fits(*d)) {
                return self.warn("These notes are too short for that many dots.");
            }
            // A mixed selection gets the dots; a second press takes them all off.
            let off = evs.iter().all(|d| d.dots == n);
            self.redur(|d| Dur::new(d.base, if off { 0 } else { n }));
        } else if !fits(self.pen.dur) {
            self.warn("This note value is too short for that many dots.");
        } else {
            self.pen.dur = to(self.pen.dur);
        }
    }
    /// In a passage the notes take the new value and the rests after them make room or fill up,
    /// so four eighths with rests become four quarters and the other way round. No note grows
    /// over the next one of the passage. What follows becomes shorter where that is possible, see
    /// `rhythm.rs`, and otherwise goes.
    fn redur(&mut self, f: impl Fn(Dur) -> Dur) {
        let mut t = self.targets();
        let mut room: HashMap<Id, Tick> = HashMap::new();
        let s = self.s();
        if let Sel::Range(r) = self.sel.clone() {
            let notes: Vec<Target> = t.iter().copied().filter(|x| s.find_event(x.0, x.1, x.2, x.3).is_some_and(|e| !e.1.is_rest())).collect();
            if !notes.is_empty() {
                t = notes;
            }
            for x in &t {
                let line: Vec<&Target> = t.iter().filter(|y| (y.0, y.2) == (x.0, x.2)).collect();
                if line.len() > 1 {
                    let at = |b: usize, k: Tick| s.bar_start(b) + k;
                    let next = line.iter().map(|y| at(y.1, y.4)).filter(|y| *y > at(x.1, x.4)).min().unwrap_or(at(r.b.0, r.b.1));
                    room.insert(x.3, next - at(x.1, x.4));
                }
            }
        }
        let mut short = false;
        let mut kept = vec![];
        let mut want: Vec<(Target, Dur)> = vec![];
        for x in &t {
            let Some(e) = s.find_event(x.0, x.1, x.2, x.3).map(|e| e.1.clone()) else { continue };
            let rest = e.is_rest();
            let mut e = Event { dur: f(e.dur), ..e };
            if let Some(&most) = room.get(&x.3).filter(|m| e.ticks() > **m) {
                short = true;
                let longest = (0..=7).flat_map(|b| (0..=1).map(move |d| Dur::new(b, d))).filter(|d| Event { dur: *d, ..e.clone() }.ticks() <= most).max_by_key(|d| d.ticks());
                e.dur = longest.unwrap_or(e.dur);
            }
            want.push((*x, e.dur));
            kept.push(if rest { Elem::Rest { staff: x.0, bar: x.1, voice: x.2, ev: x.3 } } else { Elem::Note { staff: x.0, bar: x.1, voice: x.2, ev: x.3, n: 0 } });
        }
        let fits = self.edit("Change note value", |s| {
            let mut bars: Vec<(usize, usize, usize)> = want.iter().map(|w| (w.0 .0, w.0 .1, w.0 .2)).collect();
            bars.sort();
            bars.dedup();
            // Back to front, so that a bar isn't changed again before its own turn.
            bars.iter().rev().fold(true, |all, &(st, b, v)| {
                let own: Vec<(Target, Dur)> = want.iter().filter(|w| (w.0 .0, w.0 .1, w.0 .2) == (st, b, v)).copied().collect();
                if s.revalue(st, b, v, &own) {
                    return all;
                }
                s.revalue_over(st, b, v, &own);
                false
            })
        });
        if !matches!(self.sel, Sel::Range(_)) {
            self.select(Sel::Items(kept));
            self.prune();
        }
        if !fits {
            self.say("There was no room for everything, so the longer note took the place of what followed.");
        } else if short {
            self.say("Some notes only grew as far as the next note.");
        }
    }
    pub fn accidental(&mut self, a: Alt) {
        if self.caret.is_some() {
            self.pen.acc = if self.pen.acc == Some(a) { None } else { Some(a) };
            return;
        }
        self.set_alter(a);
    }
    /// Up and down: 0 = staff steps, 1 = octaves, 2 = semitones.
    pub fn nudge(&mut self, up: bool, how: u8) {
        let k = if up { 1 } else { -1 };
        if let Some(c) = &mut self.caret {
            let st = &self.score.as_ref().unwrap().staves[c.staff];
            if st.kind == StaffKind::Tab && how == 0 {
                c.string = if up { c.string.saturating_sub(1) } else { (c.string + 1).min(st.lines - 1) };
                return;
            }
        }
        if let Some(c) = self.caret {
            // While writing, the arrows correct the note just written.
            if let Some(p) = self.prev_event() {
                let el = self.s().find_event(p.0, p.1, p.2, p.3).map(|e| self.elem_at(p.0, p.1, p.2, e.1));
                let was = std::mem::replace(&mut self.sel, Sel::Items(el.into_iter().collect()));
                self.nudge_sel(k, how);
                self.sel = was;
                self.last_pitch = self.near_pitch(c.staff, c.bar, c.tick);
            }
            return;
        }
        match &self.sel {
            Sel::Items(v) if !v.iter().any(|e| matches!(e, Elem::Note { .. } | Elem::Rest { .. })) => self.shift_items(0.0, -k as f32 * if how == 1 { 2.0 } else { 0.5 }),
            _ => self.nudge_sel(k, how),
        }
    }
    /// Move marks, lines and words by hand; the shift is kept with the object.
    pub fn shift_items(&mut self, dx: f32, dy: f32) {
        let Sel::Items(v) = self.sel.clone() else { return };
        self.edit_smooth("Move by hand", |s| s.shift(&v, dx, dy));
    }
    pub fn toggle_art(&mut self, bit: u32) {
        if self.caret.is_some() {
            self.pen.art ^= bit;
            return;
        }
        let t = self.targets();
        let s = self.s();
        let all = !t.is_empty() && t.iter().filter_map(|x| s.find_event(x.0, x.1, x.2, x.3)).filter(|e| !e.1.is_rest()).all(|e| e.1.art & bit != 0);
        self.each("Change articulation", |e, _| {
            if !e.is_rest() || bit & (art::FERMATA | art::DAMP) != 0 {
                if all {
                    e.art &= !bit
                } else {
                    e.art |= bit
                }
            }
        });
    }
    pub fn tie(&mut self) {
        if self.caret.is_some() {
            // While writing, the tie waits for the next note, which is typed as usual.
            let Some(p) = self.prev_event() else { return self.warn("Write the first of the two notes, then tie it.") };
            let Some(e) = self.s().find_event(p.0, p.1, p.2, p.3).map(|e| e.1.clone()) else { return };
            if e.is_rest() {
                return self.warn("A rest can't be tied.");
            }
            if self.pen.tie == Some(p.3) {
                self.pen.tie = None;
            } else if e.notes.iter().any(|n| n.tie) {
                self.edit("Remove tie", |s| s.event_mut(p.0, p.1, p.2, p.3).into_iter().flat_map(|e| e.notes.iter_mut()).for_each(|n| n.tie = false));
            } else {
                self.pen.tie = Some(p.3);
            }
            return;
        }
        let t = self.targets();
        if t.is_empty() {
            return self.warn("Select the first of the two notes to tie.");
        }
        // Tie, writing the second note if the space after the first is free.
        self.edit("Tie", |s| {
            for x in &t {
                let Some((tick, e)) = s.find_event(x.0, x.1, x.2, x.3).map(|e| (e.0, e.1.clone())) else { continue };
                if e.is_rest() {
                    continue;
                }
                let on = !e.notes.iter().all(|n| n.tie);
                let stop = tick + e.ticks();
                let (b, tk) = if stop >= s.bar_len(x.1) { (x.1 + 1, 0) } else { (x.1, stop) };
                let mut free = b >= s.bars.len();
                if !free {
                    let evs = &s.cell(x.0, b).voices[x.2];
                    let mut p = 0;
                    free = evs.is_empty() || evs.iter().any(|e| {
                        p += e.ticks();
                        p - e.ticks() == tk && e.is_rest()
                    });
                }
                if on && free {
                    let next = Event { id: new_id(), lyrics: vec![], grace: vec![], art: 0, tup: None, ..e.clone() };
                    s.put(x.0, b, tk, x.2, next);
                }
                if let Some(e) = s.event_mut(x.0, x.1, x.2, x.3) {
                    e.notes.iter_mut().for_each(|n| n.tie = on);
                }
                s.fix_ties(x.0);
            }
        });
    }
    /// `n` in the time of `m`: at the caret, or by dividing the selected note.
    pub fn tuplet(&mut self, n: u16, m: u16) {
        if let Some(c) = self.caret {
            let (v, base) = (self.pen.voice, self.pen.dur.base);
            self.pen.dur.dots = 0;
            if let Err(e) = self.edit("Start tuplet", |s| s.put_tuplet(c.staff, c.bar, c.tick, v, n, m, base)) {
                self.never_mind();
                self.warn(&e);
            }
            return;
        }
        let Some(x) = self.targets().first().copied() else {
            return self.warn("Select the note to divide, or press N and choose a note value first.");
        };
        let Some((tick, e)) = self.s().find_event(x.0, x.1, x.2, x.3).map(|e| (e.0, e.1.clone())) else { return };
        if e.tup.is_some() {
            return self.warn("Tuplets inside tuplets aren't supported yet.");
        }
        // The chosen note's length becomes the length of the group.
        let Some(b) = (0..=7).find(|b| Dur::new(*b, 0).ticks() * m as i64 == e.dur.ticks()) else {
            return self.warn(&format!("A {} can't be divided into {n}. Pick another note value.", e.dur.name()));
        };
        let id = new_id();
        let r = self.edit("Make tuplet", |s| {
            let t = s.put_tuplet(x.0, x.1, tick, x.2, n, m, b)?;
            s.put(x.0, x.1, tick, x.2, Event { id, dur: Dur::new(b, 0), tup: Some(t), ..e });
            Ok::<_, String>(())
        });
        if let Err(e) = r {
            self.never_mind();
            return self.warn(&e);
        }
        self.pen.dur = Dur::new(b, 0);
        self.pen.voice = x.2;
        self.select(Sel::Items(vec![Elem::Note { staff: x.0, bar: x.1, voice: x.2, ev: id, n: 0 }, Elem::Rest { staff: x.0, bar: x.1, voice: x.2, ev: id }]));
        self.prune();
    }
    /// Write in another voice, or move the selected notes there.
    pub fn voice(&mut self, v: usize) {
        self.pen.voice = v;
        let t = self.targets();
        if self.caret.is_some() || t.is_empty() {
            return;
        }
        let out = self.edit("Move to voice", |s| {
            let mut out = vec![];
            for x in t.iter().filter(|x| x.2 != v) {
                let Some((tick, e)) = s.find_event(x.0, x.1, x.2, x.3).map(|e| (e.0, e.1.clone())) else { continue };
                if e.is_rest() || e.tup.is_some() {
                    continue;
                }
                s.silence(x.0, x.1, x.2, x.3);
                let id = new_id();
                s.put(x.0, x.1, tick, v, Event { id, ..e });
                s.fix_ties(x.0);
                out.push(Elem::Note { staff: x.0, bar: x.1, voice: v, ev: id, n: 0 });
            }
            out
        });
        if out.is_empty() {
            self.never_mind();
        } else {
            self.select(Sel::Items(out));
        }
    }
    pub fn note_opt(&mut self, id: &str) {
        if self.caret.is_some() {
            // While writing, these go onto the next notes.
            let m = &mut self.pen.more;
            let acc = |now: AccMode, to: AccMode| if now == to { AccMode::Auto } else { to };
            match id {
                "arpeggio" | "mark.arpup" | "mark.arpdown" => m.arpeggio = Some(arp_dir(id)).filter(|d| m.arpeggio != Some(*d)),
                "cue.toggle" => m.cue = !m.cue,
                "head.paren" => m.paren = !m.paren,
                "acc.paren" => m.acc = acc(m.acc, AccMode::Paren),
                "acc.hide" => m.acc = acc(m.acc, AccMode::Hide),
                "beam.sub" => m.sub = !m.sub,
                _ => match beam_mode(id) {
                    Some(b) => m.beam = if m.beam == b { BeamMode::Auto } else { b },
                    None => self.warn("Press Escape to stop writing, then select the notes to change."),
                },
            }
            return;
        }
        if let Some(b) = beam_mode(id) {
            // Pressing it again gives the beam back to VillaWolf.
            let to = if self.is_on(id) { BeamMode::Auto } else { b };
            return self.each("Change beam", |e, _| e.beam = to);
        }
        match id {
            "arpeggio" | "mark.arpup" | "mark.arpdown" => {
                let d = arp_dir(id);
                self.each("Arpeggio", |e, _| (e.arpeggio, e.arp_dir) = if e.is_rest() || (e.arpeggio && e.arp_dir == d) { (false, 0) } else { (true, d) })
            }
            "head.paren" => self.heads("Bracketed notehead", |n| n.paren = !n.paren),
            "beam.sub" => self.each("Split inner beams", |e, _| e.sub = !e.sub && !e.is_rest()),
            "stem.flip" => {
                if let Sel::Items(v) = &self.sel {
                    if let Some(Elem::Span { id }) = v.first().copied() {
                        return self.edit("Flip line", |s| s.spans.iter_mut().filter(|x| x.id == id).for_each(|x| x.side = if x.side == 1 { -1 } else { 1 }));
                    }
                }
                // Flip against what is on the page now.
                let mut up: BTreeMap<Id, bool> = BTreeMap::new();
                for x in self.targets() {
                    if let Some(c) = analyse(self.s(), x.0).get(x.1).and_then(|b| b.chords.iter().find(|c| c.ev.id == x.3)) {
                        up.insert(x.3, c.up);
                    }
                }
                self.each("Flip stems", |e, _| e.stem = if up.get(&e.id).copied().unwrap_or(true) { -1 } else { 1 })
            }
            "cue.toggle" => self.each("Cue size", |e, _| e.cue = !e.cue),
            "hide" => self.each("Hide or show", |e, _| e.hidden = !e.hidden),
            "acc.paren" => self.heads("Bracketed accidental", |n| n.acc = if n.acc == AccMode::Paren { AccMode::Auto } else { AccMode::Paren }),
            "acc.hide" => self.heads("Hide accidental", |n| n.acc = if n.acc == AccMode::Hide { AccMode::Auto } else { AccMode::Hide }),
            "respell" => self.heads("Respell", |n| {
                let (m, d) = (n.pitch.tone(), n.pitch.diatonic());
                // Prefer the direction the accidental already leans.
                let ways = if n.pitch.alt().total() > 0 { [d + 1, d - 1] } else { [d - 1, d + 1] };
                for q in ways {
                    let a = m - Pitch::from_diatonic(q, 0).tone();
                    if a.abs() <= 150 {
                        n.pitch = Pitch::from_diatonic(q, 0).with(Alt::of(a));
                        return;
                    }
                }
            }),
            _ => {}
        }
    }
    /// Enter: what it means depends on what is selected.
    pub fn enter(&mut self) {
        if let Some(c) = self.caret {
            // The note just written gets its other name.
            let Some(p) = self.prev_event() else { return };
            let el = self.s().find_event(p.0, p.1, p.2, p.3).map(|e| self.elem_at(p.0, p.1, p.2, e.1));
            let was = std::mem::replace(&mut self.sel, Sel::Items(el.into_iter().collect()));
            self.caret = None;
            self.note_opt("respell");
            self.caret = Some(c);
            self.sel = was;
            self.last_pitch = self.near_pitch(c.staff, c.bar, c.tick);
            return;
        }
        match &self.sel {
            Sel::Items(v) => match v.first().copied() {
                Some(Elem::Note { .. }) => self.respell(),
                Some(Elem::Barline { .. } | Elem::Repeat { .. } | Elem::BarRest { .. } | Elem::Rest { .. }) => self.toggle_break(Break::System),
                Some(e) if v.len() == 1 => self.retype(e),
                _ => {}
            },
            Sel::Range(_) => self.toggle_break(Break::System),
            Sel::None => {}
        }
    }
    /// Voices 1 and 2 change places in the selected bars, in every selected staff.
    pub fn swap_voices(&mut self) {
        let (Some((a, b)), Some(r)) = (self.bar_range(), self.as_range()) else { return self.warn("Select the bars whose voices should change places.") };
        self.edit("Swap voices 1 and 2", |s| {
            // Linked staves share their music: once is enough.
            let staves: std::collections::BTreeSet<usize> = (r.s0..=r.s1).map(|i| s.source(i)).collect();
            for st in staves {
                for i in a..=b {
                    s.cell_mut(st, i).voices.swap(0, 1);
                }
                s.fix_ties(st);
            }
        });
        if !matches!(self.sel, Sel::Range(_)) {
            let end = (b, self.s().bar_len(b));
            self.select(Sel::Range(Range { s0: r.s0, s1: r.s1, a: (a, 0), b: end }));
        }
    }
    pub fn tremolo(&mut self, n: u8) {
        if self.caret.is_some() {
            self.pen.more.trem = if self.pen.more.trem == n { 0 } else { n };
            return;
        }
        self.each("Tremolo", |e, _| e.trem = if e.trem == n || e.is_rest() { 0 } else { n });
    }
    pub fn head(&mut self, h: Head) {
        if self.caret.is_some() {
            self.pen.head = if self.pen.head == Some(h) { None } else { Some(h) };
        } else {
            // Rhythm notation becomes ordinary notes again; a kick keeps its place above the staff.
            self.each("Change notehead", |e, one| {
                if h != Head::Slash && e.slash != Slash::Kick {
                    e.slash = Slash::No;
                }
                e.notes.iter_mut().enumerate().filter(|(i, _)| one.map_or(true, |o| o == *i)).for_each(|(_, n)| n.head = h);
            });
        }
    }

    /// The cross of a fretted instrument, on and off.
    pub fn ghost(&mut self) {
        let on = self.is_on("head.ghost");
        self.head(if on && self.caret.is_none() { Head::Normal } else { Head::Cross });
        self.hear_picked();
    }
    fn hear_picked(&mut self) {
        if let (None, Some(t)) = (self.caret, self.targets().first().copied()) {
            let now = self.s().find_event(t.0, t.1, t.2, t.3).map(|e| e.1.notes.clone()).unwrap_or_default();
            self.hear(t.0, t.1, &now);
        }
    }
    /// An open or closed hi-hat: the next note, or the selected ones.
    pub fn hat(&mut self, open: bool) {
        let note = Note { head: if open { Head::CircleX } else { Head::Cross }, ..Note::new(Pitch::from_diatonic(HAT, 0)) };
        let drums = |a: &App, st: usize| a.s().staves[st].kind == StaffKind::Percussion;
        if let Some(c) = self.caret {
            return if drums(self, c.staff) { self.write_notes(vec![note], true) } else { self.warn("The hi-hat goes on a drum staff.") };
        }
        let t = self.targets();
        if t.is_empty() || t.iter().any(|t| !drums(self, t.0)) {
            return self.warn("Select notes on a drum staff, or press N to write there.");
        }
        self.each("Hi-hat", |e, one| {
            let hats = e.notes.iter().any(|n| n.pitch.diatonic() == HAT);
            // A chosen note becomes a hi-hat; in a passage only the hi-hats change.
            for (i, n) in e.notes.iter_mut().enumerate() {
                if n.pitch.diatonic() == HAT || !hats && one == Some(i) {
                    (n.head, n.pitch) = (note.head, note.pitch);
                }
            }
            e.notes.sort_by_key(|n| n.pitch.diatonic());
        });
        self.hear_picked();
    }

    pub fn delete(&mut self) {
        match self.sel.clone() {
            Sel::None => {}
            Sel::Range(r) => {
                let s = self.s();
                let span = (s.bar_start(r.a.0) + r.a.1, s.bar_start(r.b.0) + r.b.1);
                let all = self.takes_all(&r);
                self.edit("Delete passage", |s| {
                    (r.s0..=r.s1).for_each(|i| s.clear_range(i, span, None));
                    if all {
                        clear_system(s, &r);
                    }
                });
            }
            Sel::Items(v) => {
                let hides = v.iter().any(|e| matches!(e, Elem::Extra { what: What::Acc(_), .. }));
                let mut why = None;
                let mut keep = vec![];
                let mut done = false;
                self.edit("Delete", |s| {
                    let mut v = v.clone();
                    // Heads from the top down, so indexes stay right.
                    v.sort_by_key(|e| std::cmp::Reverse(if let Elem::Note { n, .. } = e { *n } else { 0 }));
                    for e in v {
                        done |= delete_one(s, e, &mut why, &mut keep);
                    }
                });
                if !done {
                    self.never_mind();
                }
                if let (Some(w), false) = (why, done) {
                    self.warn(w);
                }
                if hides && done {
                    self.say("The accidental is hidden. The note still sounds the same.");
                }
                if !keep.is_empty() {
                    self.select(Sel::Items(keep));
                    self.prune();
                }
            }
        }
    }

    // ------------------------------------------------------------ passages

    pub fn copy(&mut self) -> bool {
        if let Some(c) = self.picked() {
            self.clip = Some(c);
            return true;
        }
        let Some(r) = self.as_range() else {
            self.warn("Select a passage to copy.");
            return false;
        };
        let s = self.s();
        let mut clip = s.copy(r.s0, r.s1, r.a, r.b);
        if matches!(self.sel, Sel::Range(_)) && self.takes_all(&r) {
            clip.shared = s.shared_in(&r);
        }
        self.clip = Some(clip);
        true
    }
    /// Only the selected things, when single ones are selected and not a passage.
    fn picked(&self) -> Option<Clip> {
        let Sel::Items(v) = &self.sel else { return None };
        self.s().copy_items(v)
    }
    pub fn paste(&mut self, cue: bool) {
        let Some(clip) = self.clip.clone() else { return self.warn("Nothing has been copied yet.") };
        let Some((st, bar, tick)) = self.need_anchor() else { return };
        if let Some(p) = clip.picked.clone() {
            let places = self.picked_places(&clip, &p, (st, bar, tick));
            return self.paste_items(&clip, &p, &places, cue);
        }
        let places = self.paste_places(&clip);
        if places.len() > 1 {
            // One copy for each of the selected bars.
            self.edit(if cue { "Paste as cue" } else { "Paste into every bar" }, |s| {
                for &(st, b, t) in &places {
                    s.paste(&clip, st, b, t, cue);
                }
                if !cue {
                    s.paste_picked(&clip.shared.clone().without_bars(), st, bar, s.bar_start(bar) + tick);
                }
            });
            return self.prune();
        }
        self.edit(if cue { "Paste as cue" } else { "Paste" }, |s| {
            s.paste(&clip, st, bar, tick, cue);
            if !cue {
                let p = if tick == 0 { clip.shared.clone() } else { clip.shared.clone().without_bars() };
                s.paste_picked(&p, st, bar, s.bar_start(bar) + tick);
            }
        });
        let s = self.s();
        if let Some((b, t)) = s.locate(s.bar_start(bar) + tick + clip.len - 1) {
            let s1 = (st + clip.staves.len() - 1).min(s.staves.len() - 1);
            self.caret = None;
            self.select(Sel::Range(Range { s0: st, s1, a: (bar, tick), b: (b, t + 1) }));
        }
    }
    /// Where copies of a passage go when more is selected than was copied: one after the other
    /// through all the selected bars, and in all the selected staves.
    fn paste_places(&self, clip: &Clip) -> Vec<(usize, usize, Tick)> {
        let s = self.s();
        if self.caret.is_some() || clip.len <= 0 {
            return vec![];
        }
        let own = |st: usize| s.staves[st].mirror.is_none();
        match &self.sel {
            Sel::Items(v) if v.len() > 1 => {
                let mut bars: Vec<(usize, usize, Tick)> = v.iter().filter_map(|e| if let Elem::BarRest { staff, bar } = *e { Some((staff, bar, 0)) } else { None }).collect();
                if bars.len() < v.len() || clip.staves.len() > 1 || bars.iter().any(|b| s.bar_len(b.1) != clip.len) {
                    return vec![];
                }
                bars.sort();
                bars
            }
            Sel::Range(r) => {
                let (from, to) = (s.bar_start(r.a.0) + r.a.1, s.bar_start(r.b.0) + r.b.1);
                let mut at = vec![];
                if r.a.1 == 0 && (r.a.0..=r.b.0).any(|b| s.bar_len(b) == clip.len) {
                    // Whole bars go into whole bars, also when others have another length.
                    at.extend((r.a.0..=r.b.0).filter(|&b| s.bar_len(b) == clip.len && s.bar_start(b) + clip.len <= to).map(|b| (b, 0)));
                } else {
                    let n = (to - from) / clip.len;
                    at.extend((0..n).filter_map(|i| s.locate(from + i * clip.len)));
                }
                let n = clip.staves.len().max(1);
                let staves = (r.s0..=r.s1.min(s.staves.len() - 1)).step_by(n).filter(|&st| st == r.s0 || (st + n - 1 <= r.s1 && own(st)));
                staves.flat_map(|st| at.iter().map(move |&(b, t)| (st, b, t))).collect()
            }
            _ => vec![],
        }
    }
    /// Where single things go: on every selected staff, and in every selected bar, or every so many
    /// bars when they take up more than one. Over a whole bar they go to the beat they came from; at
    /// a note, right there.
    fn picked_places(&self, clip: &Clip, p: &crate::filter::Picked, first: (usize, usize, Tick)) -> Vec<(usize, usize, Tick)> {
        let s = self.s();
        let end = s.bars.len() - 1;
        let n = clip.staves.len().max(1);
        let lead = |bar: usize| if p.lead < s.bar_len(bar) { p.lead } else { 0 };
        let mut out: Vec<(usize, usize, Tick)> = vec![];
        match &self.sel {
            _ if self.caret.is_some() => {}
            Sel::Range(r) => {
                let whole = r.a.1 == 0 && r.b >= (r.a.0, s.bar_len(r.a.0));
                let last = if r.b.1 > 0 { r.b.0.min(end) } else { r.b.0.saturating_sub(1) };
                let mut bars = vec![];
                if whole {
                    let mut b = r.a.0;
                    while b <= last {
                        bars.push(b);
                        // As many bars as it covers.
                        let mut left = lead(b) + clip.len;
                        while left > 0 && b <= last {
                            left -= s.bar_len(b);
                            b += 1;
                        }
                        // One that would run out of the selection stays away.
                        if left > 0 && bars.len() > 1 {
                            bars.pop();
                        }
                    }
                }
                let shown = self.view().staves;
                let mut from: Vec<usize> = vec![];
                for st in r.s0..=r.s1.min(s.staves.len() - 1) {
                    let src = s.source(st);
                    if !from.contains(&src) && shown.iter().any(|&i| s.source(i) == src) {
                        from.push(src);
                    }
                }
                for (i, &st) in from.iter().enumerate().step_by(n) {
                    if i > 0 && i + n > from.len() {
                        break;
                    }
                    if whole {
                        out.extend(bars.iter().map(|&b| (st, b, lead(b))));
                    } else {
                        let t = self.targets().into_iter().find(|x| s.source(x.0) == st);
                        out.push(t.map_or((st, r.a.0, r.a.1), |x| (st, x.1, x.4)));
                    }
                }
            }
            Sel::Items(v) if v.len() > 1 && n == 1 => {
                // Bars picked one by one get one each, and so does every note for a single mark.
                // Anything longer goes once on each staff.
                let bare = v.iter().all(|e| matches!(e, Elem::BarRest { .. }));
                let short = clip.len == 1 && clip.staves[0].events.is_empty() && clip.staves[0].spans.is_empty();
                out = self.places(false);
                if bare {
                    out.iter_mut().for_each(|x| x.2 = lead(x.1));
                } else if !short {
                    let mut seen = vec![];
                    out.retain(|x| !seen.contains(&x.0) && { seen.push(x.0); true });
                }
            }
            Sel::Items(v) if matches!(v[..], [Elem::BarRest { .. }]) => out.push((first.0, first.1, lead(first.1))),
            _ => {}
        }
        if out.is_empty() {
            out.push(first);
        }
        out
    }
    fn paste_items(&mut self, clip: &Clip, p: &crate::filter::Picked, places: &[(usize, usize, Tick)], cue: bool) {
        let ids = |s: &Score| -> std::collections::HashSet<Id> {
            let cells = s.staves.iter().flat_map(|x| x.cells.iter());
            let own = cells.flat_map(|c| c.voices.iter().flatten().map(|e| e.id).chain(c.marks.iter().map(|m| m.id)));
            own.chain(s.spans.iter().map(|x| x.id)).collect()
        };
        let old = ids(self.s());
        let bar = places.iter().map(|x| x.1).min().unwrap_or(0);
        let (mut now, mut lost) = (vec![], 0);
        self.edit(if cue { "Paste as cue" } else { "Paste" }, |s| {
            let mut done = vec![];
            for &(st, bar, tick) in places {
                s.paste(clip, st, bar, tick, cue);
                // What belongs to every staff goes in once for each bar.
                let mut p = p.clone();
                if done.contains(&(bar, tick)) {
                    p = p.only_staff();
                }
                done.push((bar, tick));
                let x = s.paste_picked(&p, st, bar, s.bar_start(bar) + tick);
                now.extend(x.0);
                lost += x.1;
            }
        });
        if now.is_empty() && lost > 0 && clip.staves.iter().all(|x| x.events.is_empty() && x.marks.is_empty() && x.spans.is_empty()) {
            self.never_mind();
        }
        // Select what is new.
        let s = self.s();
        for (staff, x) in s.staves.iter().enumerate().filter(|x| x.1.mirror.is_none()) {
            for (bar, c) in x.cells.iter().enumerate().skip(bar) {
                for (voice, evs) in c.voices.iter().enumerate() {
                    for e in evs.iter().filter(|e| !old.contains(&e.id)) {
                        now.extend((0..e.notes.len()).map(|n| Elem::Note { staff, bar, voice, ev: e.id, n }));
                    }
                }
                now.extend(c.marks.iter().filter(|m| !old.contains(&m.id)).map(|m| Elem::Mark { staff, bar, id: m.id }));
            }
        }
        for x in s.spans.iter().filter(|x| !old.contains(&x.id)) {
            let e = Elem::Span { id: x.id };
            if !now.contains(&e) {
                now.push(e);
            }
        }
        self.caret = None;
        if !now.is_empty() {
            self.select(Sel::Items(now));
        }
        if lost > 0 {
            self.warn(&format!("{lost} of them found no note to go with. Lyrics and grace notes need a note on the same beat."));
        }
    }
    /// Copy the selection right after itself.
    pub fn repeat(&mut self) {
        let Some(r) = self.as_range() else { return self.warn("Select what you want to repeat.") };
        let s = self.s();
        let clip = self.picked().unwrap_or_else(|| s.copy(r.s0, r.s1, r.a, r.b));
        let mut end = r.b.1;
        if clip.picked.is_some() {
            // A tuplet is copied whole, so the copy comes after all of it.
            for (staff, v) in (r.s0..=r.s1).flat_map(|i| (0..4).map(move |v| (i, v))) {
                if let Some((.., z)) = s.tup_at(staff, r.b.0, v, r.b.1).filter(|t| r.b.1 > t.1) {
                    end = end.max(z);
                }
            }
        }
        let at = s.bar_start(r.b.0) + end;
        let (bar, tick) = s.locate(at).unwrap_or((s.bars.len(), 0));
        self.edit("Repeat", |s| {
            if bar >= s.bars.len() {
                s.insert_bars(bar, 1);
            }
            s.paste(&clip, r.s0, bar, tick, false);
            if let Some(p) = &clip.picked {
                s.paste_picked(p, r.s0, bar, at);
            }
        });
        if let Some((b, t)) = self.s().locate(at + clip.len - 1) {
            self.select(Sel::Range(Range { a: (bar, tick), b: (b, t + 1), ..r }));
        }
        self.reveal = true;
    }
    pub fn transform(&mut self, id: &str) {
        let Some(r) = self.as_range() else { return self.warn("Select a passage first.") };
        let s = self.s();
        let mut clip = s.copy(r.s0, r.s1, r.a, r.b);
        let key = s.key_at(r.a.0);
        let len = clip.len;
        let evs = || clip.staves.iter().flat_map(|x| x.events.iter());
        let k = if id == "double" { -1 } else { 1 };
        if matches!(id, "double" | "halve") && evs().any(|e| !(-1..=7).contains(&(e.2.dur.base + k)) || e.2.dur.base + k + e.2.dur.dots as i8 > 7) {
            return self.warn("Some notes are already as long or as short as they can be.");
        }
        if id == "retro" && evs().any(|e| e.2.tup.is_some()) {
            return self.warn("Reversing a passage with tuplets isn't supported yet.");
        }
        for st in &mut clip.staves {
            match id {
                "double" | "halve" => {
                    let f = |t: Tick| if k < 0 { t * 2 } else { t / 2 };
                    for (_, t, e) in &mut st.events {
                        *t = f(*t);
                        e.dur.base += k;
                        if let Some(u) = &mut e.tup {
                            u.base += k;
                        }
                    }
                    st.marks.iter_mut().for_each(|m| m.0 = f(m.0));
                    st.spans.iter_mut().for_each(|m| (m.0, m.1) = (f(m.0), f(m.1)));
                }
                "retro" => {
                    for (_, t, e) in &mut st.events {
                        *t = len - *t - e.ticks();
                        e.notes.iter_mut().for_each(|n| n.tie = false);
                    }
                    st.events.sort_by_key(|e| (e.0, e.1));
                    st.spans.clear();
                    st.marks.clear();
                }
                "invert" => {
                    // Mirror around the first note, staying in the key.
                    let Some(axis) = st.events.iter().find_map(|e| e.2.notes.first().map(|n| n.pitch.diatonic())) else { continue };
                    for e in &mut st.events {
                        for n in &mut e.2.notes {
                            let d = 2 * axis - n.pitch.diatonic();
                            n.pitch = Pitch::from_diatonic(d, key_alter(key, d.rem_euclid(7) as i8));
                            n.string = None;
                        }
                        e.2.notes.sort_by_key(|n| n.pitch.tone());
                    }
                }
                _ => {}
            }
        }
        match id {
            "double" => clip.len *= 2,
            "halve" => clip.len /= 2,
            _ => {}
        }
        let at = s.bar_start(r.a.0) + r.a.1;
        self.edit("Transform passage", |s| {
            (r.s0..=r.s1).for_each(|i| s.clear_range(i, (at, at + len), None));
            s.paste(&clip, r.s0, r.a.0, r.a.1, false);
        });
    }
    /// Spread chords over the staves below, or gather staves into chords.
    pub fn arrange(&mut self, explode: bool) {
        let Some(r) = self.as_range() else { return self.warn("Select a passage first.") };
        let s = self.s();
        let from = s.copy(r.s0, r.s1, r.a, r.b);
        let mut one = Clip { staves: vec![from.staves[0].clone()], ..from.clone() };
        if explode {
            let n = from.staves[0].events.iter().map(|e| e.2.notes.len()).max().unwrap_or(0);
            let to: Vec<usize> = (r.s0..s.staves.len()).filter(|&i| s.staves[i].mirror.is_none() && s.staves[i].ossia.is_none()).take(n).collect();
            if to.len() < n || n < 2 {
                return self.warn("Select chords on one staff, with enough staves below to take their notes.");
            }
            return self.edit("Spread chords", |s| {
                for (k, &st) in to.iter().enumerate() {
                    one.staves[0] = from.staves[0].clone();
                    for e in &mut one.staves[0].events {
                        // Top note to the top staff; thin chords double their lowest note.
                        let m = e.2.notes.len();
                        if m > 0 {
                            e.2.notes = vec![e.2.notes[m - 1 - k.min(m - 1)].clone()];
                        }
                    }
                    s.paste(&one, st, r.a.0, r.a.1, false);
                }
            });
        }
        if r.s0 == r.s1 {
            return self.warn("Select the same bars on two or more staves to gather them.");
        }
        for (_, t, e) in from.staves[1..].iter().flat_map(|o| o.events.iter()) {
            if let Some(x) = one.staves[0].events.iter_mut().find(|x| x.1 == *t && x.0 == 0) {
                for n in &e.notes {
                    if !x.2.notes.iter().any(|m| m.pitch.tone() == n.pitch.tone()) {
                        x.2.notes.push(Note { tie: false, ..n.clone() });
                    }
                }
                x.2.notes.sort_by_key(|n| n.pitch.tone());
            }
        }
        self.edit("Gather into chords", |s| s.paste(&one, r.s0, r.a.0, r.a.1, false));
    }
    pub fn transpose(&mut self, d: i32, c: i32, key_too: bool) {
        if self.as_range().is_none() {
            self.select_all();
        }
        let r = self.as_range().unwrap();
        let s = self.s();
        let (a, b) = (s.bar_start(r.a.0) + r.a.1, s.bar_start(r.b.0) + r.b.1);
        let staves: Vec<usize> = (r.s0..=r.s1).collect();
        let last = if r.b.1 == 0 && r.b.0 > r.a.0 { r.b.0 - 1 } else { r.b.0 };
        self.edit("Transpose", |s| {
            s.transpose_range(&staves, a, b, d, c);
            if key_too {
                let move_key = |k: i8| {
                    let mut f = k as i32 + c * 7 - d * 12;
                    while f > 7 {
                        f -= 12;
                    }
                    while f < -7 {
                        f += 12;
                    }
                    f as i8
                };
                let (first, after) = (s.key_at(r.a.0), (last + 1 < s.bars.len()).then(|| s.key_at(last + 1)));
                for i in r.a.0..=last {
                    if let Some(k) = s.bars[i].key {
                        s.bar_mut(i).key = Some(move_key(k));
                    }
                }
                s.bar_mut(r.a.0).key = Some(move_key(first));
                if let Some(k) = after {
                    s.bar_mut(last + 1).key = Some(k);
                }
            }
        });
    }

    // ------------------------------------------------------------ marks and bars

    /// Everywhere a mark goes, over the whole selection. What was chosen one by one gets one each.
    /// In a passage it is every note that is struck, or, with `bars`, the first note of every bar.
    /// Rests and empty bars only count when nothing else is selected.
    pub fn places(&self, bars: bool) -> Vec<(usize, usize, Tick)> {
        let (s, shown) = (self.s(), self.view().staves);
        let mut out: Vec<(usize, usize, Tick)> = vec![];
        let mut put = |staff: usize, bar: usize, tick: Tick| {
            let p = (s.source(staff), bar, tick);
            if !out.contains(&p) && shown.iter().any(|&i| s.source(i) == p.0) {
                out.push(p);
            }
        };
        let t = self.targets();
        match &self.sel {
            _ if self.caret.is_some() => {}
            Sel::None => {}
            Sel::Items(v) => {
                t.iter().for_each(|x| put(x.0, x.1, x.4));
                for e in v {
                    match *e {
                        Elem::BarRest { staff, bar } => put(staff, bar, 0),
                        Elem::Mark { staff, bar, id } => {
                            if let Some(m) = s.cell(staff, bar).marks.iter().find(|m| m.id == id) {
                                put(staff, bar, m.tick);
                            }
                        }
                        _ => {}
                    }
                }
            }
            Sel::Range(r) => {
                let (mut last, mut held) = (None, false);
                let mut struck: Vec<Target> = vec![];
                let mut by_voice = t.clone();
                by_voice.sort_by_key(|x| (x.0, x.2, x.1, x.4));
                for x in by_voice {
                    let Some((_, e)) = s.find_event(x.0, x.1, x.2, x.3) else { continue };
                    let joined = last == Some((x.0, x.2)) && held;
                    last = Some((x.0, x.2));
                    held = !e.is_rest() && e.notes.iter().all(|n| n.tie);
                    if !e.is_rest() && (bars || !joined) {
                        struck.push(x);
                    }
                }
                struck.sort_by_key(|x| (x.0, x.1, x.4));
                if bars {
                    struck.dedup_by_key(|x| (x.0, x.1));
                }
                struck.iter().for_each(|x| put(x.0, x.1, x.4));
                if struck.is_empty() {
                    for staff in r.s0..=r.s1 {
                        for bar in (r.a.0..=r.b.0.min(s.bars.len() - 1)).filter(|b| (*b, 0) < r.b) {
                            put(staff, bar, if bar == r.a.0 { r.a.1 } else { 0 });
                        }
                    }
                }
            }
        }
        if out.is_empty() {
            out.extend(self.anchor());
        }
        out
    }
    /// Where a mark of this kind goes. Words stand in every bar of a passage. A dynamic, and the
    /// word that ends a way of playing, hold for all of it: one on each staff.
    fn places_for(&self, kind: &MarkKind) -> Vec<(usize, usize, Tick)> {
        let mut at = self.places(true);
        let holds = match kind {
            MarkKind::Dynamic(_) => true,
            MarkKind::Text(w, _) => matches!(w.trim().trim_end_matches('.').to_lowercase().as_str(), "ord" | "nat" | "norm"),
            _ => return self.anchor().into_iter().collect(),
        };
        if holds && matches!(self.sel, Sel::Range(_)) {
            at.dedup_by_key(|p| p.0);
        }
        at
    }
    pub fn add_mark(&mut self, kind: MarkKind) {
        let Some((st, bar, _)) = self.need_anchor() else { return };
        let at = self.places_for(&kind);
        if at.len() > 1 {
            return self.edit(if matches!(kind, MarkKind::Dynamic(_)) { "Add dynamics" } else { "Add text" }, |s| put_marks(s, &at, &kind));
        }
        let (st, bar, tick) = at.first().copied().unwrap_or((st, bar, 0));
        let id = new_id();
        self.edit("Add mark", |s| put_mark(s, st, bar, Mark { id, tick, kind, dx: 0.0, dy: 0.0, look: Default::default() }));
        if self.caret.is_none() && self.targets().is_empty() && !matches!(self.sel, Sel::Range(_)) {
            self.select(Sel::Items(vec![Elem::Mark { staff: st, bar, id }]));
        }
    }
    pub fn add_span(&mut self, kind: SpanKind, text: &str) {
        let text = if kind == SpanKind::Change && text.is_empty() { "ord.|sul pont." } else { text };
        let Some(r) = self.as_range() else { return self.warn("Select the notes the line should cover.") };
        let t = self.targets();
        let s = self.s();
        let make = |staff: Id, a: (usize, Tick), b: (usize, Tick), voice: usize| Span { id: new_id(), kind, staff, b0: a.0, t0: a.1, b1: b.0, t1: b.1, voice: voice as u8, text: text.into(), side: 0, dx: 0.0, dy: 0.0, bend: Bend::default() };
        if kind == SpanKind::Volta {
            let x = make(s.staves[0].id, (r.a.0, 0), (self.bar_range().unwrap().1, 0), 0);
            return self.edit("Add ending", |s| s.spans.push(x));
        }
        let reach = kind.joins();
        let mut staves: Vec<usize> = t.iter().map(|x| x.0).collect();
        staves.dedup();
        if staves.is_empty() {
            staves.push(r.s0);
        }
        let mut new = vec![];
        for st in staves {
            let mine: Vec<&Target> = t.iter().filter(|x| x.0 == st && s.find_event(x.0, x.1, x.2, x.3).map_or(false, |e| !e.1.is_rest())).collect();
            let voice = mine.first().map_or(0, |x| x.2);
            let mut a = mine.first().map_or(r.a, |x| (x.1, x.4));
            if reach && mine.is_empty() {
                return self.warn("Select the notes the line should join first.");
            }
            let mut b = mine.last().map_or((a.0, (s.bar_len(a.0) - 1) / Q * Q), |x| (x.1, x.4));
            if a == b && !matches!(kind, SpanKind::Trill | SpanKind::Barre) {
                // One note chosen: slurs reach for the next note, other lines for the bar's end.
                let later = (a.0..(a.0 + 2).min(s.bars.len())).flat_map(|q| self.events(st, q, voice).into_iter().map(move |e| (q, e.0, e.1.is_rest()))).find(|e| (e.0, e.1) > a && !e.2);
                if reach {
                    let Some(n) = later else { return self.warn("There is no later note for the line to reach.") };
                    b = (n.0, n.1);
                } else if let Some(e) = self.events(st, a.0, voice).last() {
                    b = (a.0, e.0.max(a.1));
                }
            } else if kind != SpanKind::Slur && reach {
                // From each note to the next, unless a rest or a tie is between them.
                let mut from: Option<&Target> = None;
                let mut pairs = vec![];
                for x in t.iter().filter(|x| x.0 == st && x.2 == voice) {
                    let Some((_, e)) = s.find_event(x.0, x.1, x.2, x.3) else { continue };
                    if let (Some(f), false) = (from, e.is_rest()) {
                        let tied = s.find_event(f.0, f.1, f.2, f.3).is_some_and(|q| q.1.notes.iter().all(|n| n.tie));
                        if !tied || mine.len() == 2 {
                            pairs.push(((f.1, f.4), (x.1, x.4)));
                        }
                    }
                    from = (!e.is_rest()).then_some(x);
                }
                if let Some((last, rest)) = pairs.split_last() {
                    new.extend(rest.iter().map(|p| make(s.staves[s.source(st)].id, p.0, p.1, voice)));
                    a = last.0;
                    b = last.1;
                } else {
                    b = (mine[1].1, mine[1].4);
                }
            }
            new.push(make(s.staves[s.source(st)].id, a, b, voice));
            if kind.system() {
                break;
            }
        }
        let sel: Vec<Elem> = new.iter().map(|x| Elem::Span { id: x.id }).collect();
        self.edit(&format!("Add {}", kind.name().to_lowercase()), |s| s.spans.extend(new));
        self.select(Sel::Items(sel));
    }
    /// A hairpin from or to silence: a new one, or the ring at the point of the selected ones.
    pub fn niente(&mut self, kind: SpanKind) {
        let ids: Vec<Id> = match &self.sel {
            Sel::Items(v) => v.iter().filter_map(|e| if let Elem::Span { id } = e { Some(*id) } else { None }).collect(),
            _ => vec![],
        };
        let mine: Vec<Id> = self.s().spans.iter().filter(|x| x.kind == kind && ids.contains(&x.id)).map(|x| x.id).collect();
        if mine.is_empty() {
            return self.add_span(kind, NIENTE);
        }
        self.edit("Change hairpin", |s| {
            for x in s.spans.iter_mut().filter(|x| mine.contains(&x.id)) {
                x.text = if x.niente() { String::new() } else { NIENTE.into() };
            }
        });
    }
    pub fn set_clef(&mut self, clef: Clef) {
        let Some((st, bar, tick)) = self.need_anchor() else { return };
        if self.s().staves[st].kind == StaffKind::Tab {
            return self.warn("Tablature has no other clef. Select the notation staff instead.");
        }
        self.edit("Change clef", |s| {
            let src = s.source(st);
            if bar == 0 && tick == 0 {
                s.staves[src].clef = clef;
            } else {
                let c = &mut s.cell_mut(st, bar).clefs;
                c.retain(|c| c.tick != tick);
                c.push(ClefChange { tick, clef });
                c.sort_by_key(|c| c.tick);
            }
        });
    }
    pub fn bar_edit(&mut self, label: &str, last: bool, f: impl FnOnce(&mut Bar)) {
        let line = match &self.sel {
            Sel::Items(v) => v.iter().find_map(|e| if let Elem::Barline { bar } = e { Some(*bar) } else { None }),
            _ => None,
        };
        let n = self.score.as_ref().map_or(1, |s| s.bars.len());
        let bar = match line {
            // A barline closes one bar and opens the next.
            Some(b) => Some(if last { b } else { (b + 1).min(n - 1) }),
            None => self.bar_range().map(|r| if last { r.1 } else { r.0 }),
        };
        let Some(b) = bar else { return self.warn("Select a bar or a barline first.") };
        self.edit(label, |s| f(s.bar_mut(b)));
    }
    /// Repeat barlines. A selected passage gets one at each end, or loses both when it has them.
    pub fn repeat_line(&mut self, last: bool) {
        let around = self.bar_range().filter(|r| self.caret.is_none() && (matches!(self.sel, Sel::Range(_)) || r.0 < r.1));
        let Some((a, b)) = around else {
            return if last {
                self.bar_edit("End repeat", true, |b| b.repeat_end = if b.repeat_end > 0 { 0 } else { 2 })
            } else {
                self.bar_edit("Start repeat", false, |b| b.repeat_start = !b.repeat_start)
            };
        };
        let both = self.s().bars[a].repeat_start && self.s().bars[b].repeat_end > 0;
        self.edit(if both { "Remove repeat" } else { "Repeat the selection" }, |s| {
            s.bar_mut(a).repeat_start = !both;
            let z = s.bar_mut(b);
            z.repeat_end = if both { 0 } else { z.repeat_end.max(2) };
        });
    }
    pub fn insert_bars(&mut self, n: usize, end: bool) {
        let len = self.s().bars.len();
        let at = if end { len } else { self.bar_range().map_or(len, |r| r.0) };
        self.edit(&format!("Add {n} bar{}", if n == 1 { "" } else { "s" }), |s| s.insert_bars(at, n));
        if let (false, Some(c)) = (end, &mut self.caret) {
            (c.bar, c.tick) = (at, 0);
        }
    }
    pub fn delete_bars(&mut self) {
        let Some((a, b)) = self.bar_range() else { return self.warn("Select the bars to delete.") };
        let what = format!("{} bar{}", b - a + 1, if a == b { "" } else { "s" });
        self.edit(&format!("Delete {what}"), |s| s.delete_bars(a, b + 1));
        self.caret = None;
        let n = self.s().bars.len();
        let staff = self.view().staves[0];
        self.select(Sel::Items(vec![Elem::BarRest { staff, bar: a.min(n - 1) }]));
        self.say(&format!("Deleted {what} in every staff. Undo brings them back."));
    }
    pub fn toggle_break(&mut self, k: Break) {
        let line = match &self.sel {
            Sel::Items(v) if self.caret.is_none() => v.iter().find_map(|e| match *e {
                Elem::Barline { bar } => Some(bar),
                Elem::Repeat { bar } => bar.checked_sub(1),
                _ => None,
            }),
            _ => None,
        };
        let Some(b) = line.or(self.bar_range().map(|r| r.1)) else { return self.warn("Select the bar that should end the line.") };
        self.edit_setup(if k == Break::Page { "Page break" } else { "System break" }, |p| {
            p.whole.remove(&b);
            if p.breaks.get(&b) == Some(&k) {
                p.breaks.remove(&b);
            } else {
                p.breaks.insert(b, k);
            }
        });
    }
    /// The selected bars, and only they, become one system or one page.
    pub fn make_into(&mut self, k: Break) {
        let Some((a, b)) = self.bar_range() else { return self.warn("Select the bars that belong together first.") };
        let last = self.s().bars.len() - 1;
        let page = k == Break::Page;
        self.edit_setup(if page { "Make into a page" } else { "Make into a system" }, |p| {
            // Lines chosen earlier stay inside a page.
            p.breaks.retain(|i, x| *i < a || *i >= b || (page && *x == Break::System));
            p.whole.retain(|i, x| *i < a || *i > b || (page && *x == Break::System));
            for i in a.checked_sub(1).into_iter().chain((b < last).then_some(b)) {
                if page || !p.breaks.contains_key(&i) {
                    p.breaks.insert(i, k);
                }
            }
            p.whole.insert(b, k);
        });
        self.reveal = true;
        if self.strip {
            return self.say("Done. You will see it in page view.");
        }
        self.ensure_layout();
        let l = self.layout.clone();
        let (Some(x), Some(y)) = (l.find(a), l.find(b)) else { return };
        if x.0 != y.0 || (!page && x.1.b0 != y.1.b0) {
            self.warn(if page { "These bars don't fit on one page, so they take more. Smaller staves or fewer bars would do it." } else { "These bars don't fit on one line, so they take more. Smaller staves or fewer bars would do it." });
        }
    }
    /// Every line gets four bars, or the nearest number that fits.
    pub fn group_bars(&mut self, n: usize) {
        // A passage of several bars is grouped by itself, and the lines around it stay.
        let last = self.s().bars.len() - 1;
        let (a, z) = match self.sel {
            Sel::Range(_) => self.bar_range().map(|r| (r.0, r.1.min(last))).filter(|r| r.1 > r.0).unwrap_or((0, last)),
            _ => (0, last),
        };
        let mut v = self.view();
        let edges: Vec<usize> = a.checked_sub(1).into_iter().chain((z < last).then_some(z)).collect();
        v.setup.breaks.extend(edges.iter().map(|b| (*b, Break::Page)));
        let ends: Vec<usize> = grouped(self.s(), &v, n).into_iter().filter(|b| (a..z).contains(b)).chain(edges).collect();
        self.edit_setup(&format!("Bars in groups of {n}"), |p| {
            let kept = |b: usize, x: Break| x == Break::Page || b + 1 < a || b > z;
            p.breaks.retain(|b, x| kept(*b, *x));
            p.whole.retain(|b, x| kept(*b, *x));
            for b in ends {
                p.breaks.entry(b).or_insert(Break::System);
            }
        });
        self.reveal = true;
        if self.strip {
            return self.say("Done. You will see it in page view.");
        }
        self.ensure_layout();
        let br = &self.setup().breaks;
        let split = self.layout.pages.iter().flat_map(|p| &p.systems).filter(|y| y.b1 > a && y.b1 <= z && !br.contains_key(&(y.b1 - 1))).count();
        if split > 0 {
            self.say(&format!("Some bars are too wide for {n} on a line, so {split} of the groups went onto two lines or more."));
        }
    }
    /// Freeze the line breaks that are on the page now.
    pub fn lock_breaks(&mut self) {
        if self.strip {
            return self.warn("Switch to page view first, so there are line breaks to lock.");
        }
        self.ensure_layout();
        let l = self.layout.clone();
        let mut br = BTreeMap::new();
        for p in &l.pages {
            for (i, s) in p.systems.iter().enumerate() {
                br.insert(s.b1 - 1, if i + 1 == p.systems.len() { Break::Page } else { Break::System });
            }
        }
        br.pop_last();
        self.edit_setup("Lock line breaks", |p| p.breaks = br);
    }

    // ------------------------------------------------------------ typing on the page

    pub fn start_typing(&mut self, what: Words) {
        let Some((staff, bar, tick)) = self.need_anchor() else { return };
        let mut ty = Typing { what, staff, bar, tick, text: String::new(), edit: None, fresh: true };
        match what {
            Words::Lyric(v) => {
                let Some(t) = self.targets().first().copied() else { return self.warn("Select the note where the words begin.") };
                if let Some((_, e)) = self.s().find_event(t.0, t.1, t.2, t.3) {
                    ty.text = e.lyrics.iter().find(|l| l.verse == v).map_or(String::new(), |l| l.text.clone());
                }
            }
            Words::Finger if self.targets().is_empty() => return self.warn("Select a note to finger."),
            Words::Rehearsal => {
                // Offer the next letter or number.
                let last = self.s().bars[..bar].iter().rev().find_map(|b| b.rehearsal.as_ref()).map(|r| r.text.clone());
                ty.text = match last {
                    None => "A".into(),
                    Some(t) => match (t.parse::<u32>(), t.chars().next()) {
                        (Ok(n), _) => (n + 1).to_string(),
                        (_, Some(c)) if c.is_ascii_uppercase() && c < 'Z' => ((c as u8 + 1) as char).to_string(),
                        _ => String::new(),
                    },
                };
            }
            _ => {}
        }
        self.typing = Some(ty);
        self.reveal = true;
    }
    /// Double-click on words opens them again.
    pub fn retype(&mut self, e: Elem) {
        let s = self.s();
        let top = self.view().staves[0];
        let ty = |what, staff, bar, tick, text: String| Some(Typing { what, staff, bar, tick, text, edit: Some(e), fresh: true });
        let dialog = match e {
            Elem::Meta(_) => Some(Dialog::Meta),
            Elem::Key { .. } => Some(Dialog::Key),
            Elem::Time { .. } => Some(Dialog::Time),
            Elem::Name { .. } => Some(Dialog::Players),
            Elem::Tuning { .. } => Some(Dialog::Tuning),
            Elem::Mark { .. } if self.chosen_chart().is_some() => Some(Dialog::Fingers),
            _ => None,
        };
        let typing = match e {
            Elem::Mark { staff, bar, id } => s.cell(staff, bar).marks.iter().find(|m| m.id == id).and_then(|m| match &m.kind {
                MarkKind::Dynamic(t) => ty(Words::Dynamic, staff, bar, m.tick, t.clone()),
                MarkKind::Text(t, st) => ty(Words::Text(*st), staff, bar, m.tick, t.clone()),
                MarkKind::Chord(t) => ty(Words::Chord, staff, bar, m.tick, t.clone()),
                MarkKind::Figures(t) => ty(Words::Figures, staff, bar, m.tick, t.clone()),
                MarkKind::Symbol(_) => None,
                MarkKind::Frets(f) => ty(Words::Diagram, staff, bar, m.tick, f.iter().map(|x| if *x < 0 { "x".into() } else { x.to_string() }).collect::<Vec<_>>().join(" ")),
            }),
            Elem::Tempo { bar, id } => s.bars[bar].tempos.iter().find(|t| t.id == id).and_then(|t| ty(Words::Tempo, top, bar, t.tick, tempo_text(t))),
            Elem::Rehearsal { bar } => s.bars[bar].rehearsal.as_ref().and_then(|r| ty(Words::Rehearsal, top, bar, 0, r.text.clone())),
            Elem::Lyric { staff, bar, voice, ev, verse } => {
                self.select(Sel::Items(vec![Elem::Note { staff, bar, voice, ev, n: 0 }]));
                return self.start_typing(Words::Lyric(verse));
            }
            _ => None,
        };
        if dialog.is_some() {
            self.dialog = dialog;
        }
        self.typing = typing;
    }
    /// Store what was typed. `next` says how to go on: ' ' or '-' for lyrics and chords.
    pub fn commit_typing(&mut self, next: Option<char>) {
        let Some(t) = self.typing.take() else { return };
        let text = t.text.trim().to_string();
        match t.what {
            Words::Lyric(v) => self.commit_lyric(v, text, next),
            Words::Finger => self.each("Fingering", |e, _| e.finger = text.clone()),
            Words::Tempo => {
                let (bar, id) = if let Some(Elem::Tempo { bar, id }) = t.edit { (bar, Some(id)) } else { (t.bar, None) };
                if text.is_empty() {
                    if let Some(id) = id {
                        self.edit("Delete tempo", |s| s.bar_mut(bar).tempos.retain(|x| x.id != id));
                    }
                    return;
                }
                let now = self.s().bars[..=bar].iter().flat_map(|b| b.tempos.iter()).last().map_or(120.0, |x| x.quarter_bpm() as f32);
                let mut new = parse_tempo(&text, now);
                new.tick = t.tick;
                self.edit("Tempo", |s| {
                    let v = &mut s.bar_mut(bar).tempos;
                    if let Some(old) = id.and_then(|id| v.iter().find(|x| x.id == id)) {
                        (new.id, new.dx, new.dy, new.capsule) = (old.id, old.dx, old.dy, old.capsule && !new.text.is_empty());
                        new.look = old.look.clone();
                    }
                    v.retain(|x| Some(x.id) != id && x.tick != new.tick);
                    v.push(new);
                    v.sort_by_key(|x| x.tick);
                });
            }
            Words::Rehearsal => {
                let old = self.s().bars[t.bar].rehearsal.clone().unwrap_or_default();
                self.edit("Rehearsal mark", |s| s.bar_mut(t.bar).rehearsal = (!text.is_empty()).then(|| Rehearsal { text, ..old }));
            }
            // The name of a style is for everyone, a cue such as FILL for the player who reads it.
            Words::Text(TextStyle::Capsule) if t.edit.is_none() && !text.is_empty() && !crate::jazz::cue(&text) && !(self.part_only && matches!(self.showing, Showing::Part(_))) => {
                self.put_style(t.bar, t.tick, &text.to_uppercase());
            }
            Words::Dynamic | Words::Text(_) | Words::Chord | Words::Poly | Words::Diagram | Words::Figures => {
                let typed = !text.is_empty();
                let text = if t.what == Words::Figures { crate::figbass::tidy(&text) } else { text };
                if typed && text.is_empty() {
                    return self.warn("Type figures such as 6, 642, b7 or 4-3.");
                }
                let kind = match t.what {
                    Words::Dynamic => MarkKind::Dynamic(text.clone()),
                    Words::Figures => MarkKind::Figures(text.clone()),
                    Words::Text(TextStyle::Capsule) => MarkKind::Text(text.to_uppercase(), TextStyle::Capsule),
                    Words::Text(st) => MarkKind::Text(text.clone(), st),
                    Words::Poly => MarkKind::Chord(tidy_chord(&crate::jazz::stack(&text))),
                    Words::Chord => MarkKind::Chord(tidy_chord(&text)),
                    _ => {
                        let tuning = self.tuning_for(t.staff);
                        match parse_frets(&text, tuning.len()).or_else(|| crate::guitar::voicing(&text, &tuning)) {
                            Some(f) => MarkKind::Frets(f),
                            None if text.is_empty() => MarkKind::Frets(vec![]),
                            None => return self.warn("Type a chord such as Am7, or one fret per string such as x 0 2 2 1 0."),
                        }
                    }
                };
                let at = if t.edit.is_none() { self.places_for(&kind) } else { vec![] };
                match t.edit {
                    // Going past a chord without changing it is no step.
                    Some(Elem::Mark { staff, bar, id }) if self.s().cell(staff, bar).marks.iter().any(|m| m.id == id && m.kind == kind) => {}
                    Some(Elem::Mark { staff, bar, id }) => self.edit("Change text", |s| {
                        let v = &mut s.cell_mut(staff, bar).marks;
                        if text.is_empty() {
                            v.retain(|m| m.id != id);
                        } else if let Some(m) = v.iter_mut().find(|m| m.id == id) {
                            m.kind = kind;
                        }
                    }),
                    _ if !text.is_empty() && at.len() > 1 => self.edit("Add text", |s| put_marks(s, &at, &kind)),
                    _ if !text.is_empty() => self.edit("Add text", |s| put_mark(s, t.staff, t.bar, Mark { id: new_id(), tick: t.tick, kind, dx: 0.0, dy: 0.0, look: Default::default() })),
                    _ => {}
                }
                if let (Words::Chord | Words::Figures, Some(way)) = (t.what, next) {
                    let to = if way == BACK {
                        self.stops(t.what, t.staff, t.bar).into_iter().rev().find(|x| *x < t.tick).map(|x| (t.bar, x)).or_else(|| {
                            let b = t.bar.checked_sub(1)?;
                            Some((b, self.stops(t.what, t.staff, b).pop()?))
                        })
                    } else {
                        self.stops(t.what, t.staff, t.bar).into_iter().find(|x| *x > t.tick).map(|x| (t.bar, x)).or((t.bar + 1 < self.s().bars.len()).then_some((t.bar + 1, 0)))
                    };
                    // At the very beginning the box stays where it is.
                    if let Some((bar, tick)) = to.or((way == BACK).then_some((t.bar, t.tick))) {
                        let there = self.s().cell(t.staff, bar).marks.iter().find(|m| m.tick == tick && walks(t.what, &m.kind));
                        let (text, edit) = match there {
                            Some(Mark { id, kind: MarkKind::Chord(x) | MarkKind::Figures(x), .. }) => (x.clone(), Some(Elem::Mark { staff: t.staff, bar, id: *id })),
                            _ => (String::new(), None),
                        };
                        self.typing = Some(Typing { bar, tick, text, edit, fresh: true, ..t });
                        self.reveal = true;
                    }
                }
            }
        }
    }
    /// Where the box for chord names stops in a bar: on the beats and at the names already there.
    /// Figures also stop at notes between the beats.
    fn stops(&self, what: Words, staff: usize, bar: usize) -> Vec<Tick> {
        let s = self.s();
        let mut v: Vec<Tick> = (0..s.bar_len(bar)).step_by(s.time_at(bar).beat().max(1) as usize).collect();
        v.extend(s.cell(staff, bar).marks.iter().filter(|m| walks(what, &m.kind)).map(|m| m.tick));
        if what == Words::Figures {
            v.extend(self.events(staff, bar, 0).iter().map(|e| e.0));
        }
        v.sort();
        v.dedup();
        v
    }
    fn commit_lyric(&mut self, v: u8, text: String, next: Option<char>) {
        let Some(x) = self.targets().first().copied() else { return };
        let old = self.s().find_event(x.0, x.1, x.2, x.3).and_then(|e| e.1.lyrics.iter().find(|l| l.verse == v).cloned());
        let hyphen = next == Some('-') || (next.is_none() && old.as_ref().map_or(false, |o| o.hyphen));
        let new = (!text.is_empty()).then(|| Lyric { text, hyphen, verse: v, look: old.as_ref().map(|o| o.look.clone()).unwrap_or_default() });
        if new != old {
            self.edit("Lyrics", |s| {
                if let Some(e) = s.event_mut(x.0, x.1, x.2, x.3) {
                    e.lyrics.retain(|l| l.verse != v);
                    e.lyrics.extend(new);
                }
            });
        }
        if next.is_none() {
            return;
        }
        // On to the next note that isn't tied to this one.
        loop {
            let held = self.targets().first().and_then(|x| self.s().find_event(x.0, x.1, x.2, x.3)).map_or(false, |e| !e.1.is_rest() && e.1.notes.iter().all(|n| n.tie));
            let was = self.sel.clone();
            self.go(true, false);
            if self.sel == was {
                return;
            }
            let note = matches!(&self.sel, Sel::Items(v) if matches!(v[0], Elem::Note { .. }));
            if !held && note {
                break;
            }
        }
        self.start_typing(Words::Lyric(v));
    }
    pub fn tuning_for(&self, staff: usize) -> Vec<u8> {
        let s = self.s();
        s.tab_of(staff).map_or(GUITAR_TUNING.to_vec(), |t| s.staves[t].open())
    }
}

/// Backspace in an empty box: on to the beat before.
pub const BACK: char = '\u{8}';
/// Whether the box for these words stops at a mark.
fn walks(what: Words, k: &MarkKind) -> bool {
    matches!((what, k), (Words::Chord, MarkKind::Chord(_)) | (Words::Figures, MarkKind::Figures(_)))
}
fn arp_dir(id: &str) -> i8 {
    match id {
        "mark.arpup" => 1,
        "mark.arpdown" => -1,
        _ => 0,
    }
}
/// Add a note `by` staff steps from head `from`, or from the outside of the chord, in the key.
/// Returns where the new head ends up. A pitch that is there already isn't doubled, except by a
/// unison.
fn add_interval(notes: &mut Vec<Note>, from: Option<usize>, by: i32, up: bool, (d, c, key): (i32, i32, i8), perc: bool) -> usize {
    let i = from.unwrap_or(if up { notes.len() - 1 } else { 0 }).min(notes.len() - 1);
    let di = notes[i].pitch.transpose(d, c).diatonic() + by;
    if by != 0 {
        if let Some(i) = notes.iter().position(|n| n.pitch.transpose(d, c).diatonic() == di) {
            return i;
        }
    }
    let p = match by {
        0 => notes[i].pitch,
        _ => Pitch::from_diatonic(di, if perc { 0 } else { key_alter(key, di.rem_euclid(7) as i8) }).transpose(-d, -c),
    };
    if !(0..=127).contains(&p.midi()) {
        return i;
    }
    notes.push(Note { head: if perc { drum_head(di) } else { notes[i].head }, ..Note::new(p) });
    notes.sort_by_key(|n| (n.pitch.tone(), n.pitch.diatonic()));
    let at = |n: &Note| n.pitch == p;
    if up { notes.iter().rposition(at) } else { notes.iter().position(at) }.unwrap_or(0)
}

/// Add a mark; a second dynamic, chord or diagram in the same place replaces the first.
fn put_marks(s: &mut Score, at: &[(usize, usize, Tick)], kind: &MarkKind) {
    for &(st, bar, tick) in at {
        put_mark(s, st, bar, Mark { id: new_id(), tick, kind: kind.clone(), dx: 0.0, dy: 0.0, look: Default::default() });
    }
}
pub fn put_mark(s: &mut Score, staff: usize, bar: usize, m: Mark) {
    let c = s.cell_mut(staff, bar);
    if !matches!(m.kind, MarkKind::Text(..) | MarkKind::Symbol(_)) {
        c.marks.retain(|x| !(x.tick == m.tick && std::mem::discriminant(&x.kind) == std::mem::discriminant(&m.kind)));
    }
    c.marks.push(m);
}

/// Clear what belongs to the whole system in a passage. Bar lines, signatures and clefs stay:
/// the music after the passage depends on them.
fn clear_system(s: &mut Score, r: &Range) {
    for bar in r.a.0..=r.b.0.min(s.bars.len() - 1) {
        let inside = |t: Tick| (bar, t) >= r.a && (bar, t) < r.b;
        let b = &s.bars[bar];
        if b.tempos.iter().any(|t| inside(t.tick)) {
            s.bar_mut(bar).tempos.retain(|t| !inside(t.tick));
        }
        if inside(0) && (s.bars[bar].rehearsal.is_some() || !s.bars[bar].jumps.is_empty()) {
            let b = s.bar_mut(bar);
            b.rehearsal = None;
            b.jumps.clear();
            b.moved.retain(|k, _| !k.starts_with("jump"));
        }
    }
    s.spans.retain(|x| !(x.kind.system() && (x.b0, x.t0) >= r.a && (x.b1, x.t1) < r.b));
}

fn delete_one(s: &mut Score, e: Elem, why: &mut Option<&'static str>, keep: &mut Vec<Elem>) -> bool {
    match e {
        Elem::Extra { staff, bar, voice, ev, what } => {
            if let What::Hopo { n, tab } = what {
                return s.unslur((staff, bar, voice, ev), n as usize, tab);
            }
            let Some(e) = s.event_mut(staff, bar, voice, ev) else { return false };
            let moved = e.moved.remove(&what.key()).is_some();
            if what.pulls() {
                e.moved.retain(|k, _| k.trim_end_matches(['a', 'b']) != what.key());
            }
            match what {
                What::Art(b) => e.art &= !(1 << b),
                What::Acc(n) => e.notes.iter_mut().skip(n as usize).take(1).for_each(|n| n.acc = AccMode::Hide),
                What::Tie(n) => e.notes.iter_mut().skip(n as usize).take(1).for_each(|n| n.tie = false),
                What::Finger => e.finger.clear(),
                What::Lh(n) => e.notes.iter_mut().skip(n as usize).take(1).for_each(|n| (n.lh, n.guide) = (None, 0)),
                What::Rh(n) => e.notes.iter_mut().skip(n as usize).take(1).for_each(|n| n.rh = None),
                What::Str(n) => e.notes.iter_mut().skip(n as usize).take(1).for_each(|n| n.circled = false),
                What::Arp => (e.arpeggio, e.arp_dir) = (false, 0),
                What::Bend { n, .. } => e.notes.iter_mut().skip(n as usize).take(1).for_each(|n| n.bend = Curve::default()),
                What::Hopo { .. } => {}
                What::Slide { n, kind, .. } => {
                    e.notes.iter_mut().skip(n as usize).take(1).for_each(|n| match kind {
                        0 => n.slide = Slide::No,
                        1 => n.slide_in = 0,
                        _ => n.slide_out = 0,
                    });
                }
                What::Stem | What::Tup => {
                    *why = Some(if what == What::Tup { "The number belongs to the tuplet. Select its notes to change them." } else { "Stems and beams belong to their notes." });
                    return moved;
                }
            }
        }
        Elem::Number { .. } => {
            *why = Some("Bar numbers are switched on and off in the House workspace.");
            return false;
        }
        Elem::Tuning { staff } => {
            if let Some(t) = s.tab_of(staff) {
                s.staves[t].tune_text = crate::tunings::TuneText::Hidden;
            }
        }
        Elem::Change { .. } => {
            *why = Some("Use Change instrument to go back to the instrument before.");
            return false;
        }
        Elem::Note { staff, bar, voice, ev, n } => {
            let k = s.find_event(staff, bar, voice, ev).map_or(0, |e| e.1.notes.len());
            if k > 1 {
                let e = s.event_mut(staff, bar, voice, ev).unwrap();
                e.notes.remove(n.min(k - 1));
                e.moved.retain(|k, _| !k.starts_with("acc") && !k.starts_with("tie"));
                s.fix_ties(staff);
            } else {
                s.silence(staff, bar, voice, ev);
                keep.push(Elem::Rest { staff, bar, voice, ev });
            }
        }
        Elem::Rest { staff, bar, voice, ev } => {
            // A rest in an extra voice may simply disappear from view.
            if voice == 0 {
                *why = Some("Rests keep the bar complete. Write over them, or use Hide in the Write ribbon.");
                return false;
            }
            if let Some(e) = s.event_mut(staff, bar, voice, ev) {
                e.hidden = true;
            }
        }
        Elem::Lyric { staff, bar, voice, ev, verse } => {
            if let Some(e) = s.event_mut(staff, bar, voice, ev) {
                e.lyrics.retain(|l| l.verse != verse);
            }
        }
        Elem::Grace { staff, bar, voice, ev } => {
            if let Some(e) = s.event_mut(staff, bar, voice, ev) {
                e.grace.clear();
            }
        }
        Elem::Mark { staff, bar, id } => s.cell_mut(staff, bar).marks.retain(|m| m.id != id),
        Elem::Span { id } => s.spans.retain(|x| x.id != id),
        Elem::Tempo { bar, id } => s.bar_mut(bar).tempos.retain(|t| t.id != id),
        Elem::Rehearsal { bar } => s.bar_mut(bar).rehearsal = None,
        Elem::Jump { bar, ix } => {
            if ix < s.bars[bar].jumps.len() {
                let b = s.bar_mut(bar);
                b.jumps.remove(ix);
                b.moved.retain(|k, _| !k.starts_with("jump"));
            }
        }
        Elem::Barline { bar } => {
            let plain = s.bars[bar].barline == Barline::Normal && s.bars[bar].repeat_end == 0;
            if plain && s.bars.get(bar + 1).is_some_and(|b| b.repeat_start) {
                s.bar_mut(bar + 1).repeat_start = false;
            }
            let b = s.bar_mut(bar);
            (b.barline, b.repeat_end) = (Barline::Normal, 0);
        }
        Elem::Repeat { bar } => {
            s.bar_mut(bar).repeat_start = false;
            // Where it stood between two bars, their barline stays.
            if bar > 0 {
                keep.push(Elem::Barline { bar: bar - 1 });
            }
        }
        Elem::Key { bar } if bar > 0 => s.bar_mut(bar).key = None,
        Elem::Time { bar } if bar > 0 => {
            let before = s.time_at(bar - 1);
            s.set_time(bar, before);
            s.bar_mut(bar).time = None;
        }
        Elem::Clef { staff, bar, tick } => {
            if !s.cell(staff, bar).clefs.iter().any(|c| c.tick == tick) {
                *why = Some("The first clef can be changed but not removed.");
                return false;
            }
            s.cell_mut(staff, bar).clefs.retain(|c| c.tick != tick);
        }
        Elem::Key { .. } | Elem::Time { .. } => {
            *why = Some("The opening signature can be changed but not removed.");
            return false;
        }
        Elem::BarRest { staff, bar } => {
            if !s.cell(staff, bar).simile {
                return false;
            }
            s.cell_mut(staff, bar).simile = false;
        }
        Elem::Meta(i) => *[&mut s.meta.title, &mut s.meta.subtitle, &mut s.meta.composer, &mut s.meta.lyricist, &mut s.meta.copyright][i as usize] = String::new(),
        Elem::Name { .. } => {
            *why = Some("Players are removed in the Players window.");
            return false;
        }
    }
    true
}

/// Capital roots, plain b and #, whatever was typed.
pub fn tidy_chord(t: &str) -> String {
    if t.contains('|') {
        // A polychord; a side left empty is no chord at all.
        return t.split('|').map(str::trim).filter(|x| !x.is_empty()).map(tidy_chord).collect::<Vec<_>>().join("|");
    }
    let mut c: Vec<char> = t.replace('♭', "b").replace('♯', "#").chars().collect();
    if let Some(x) = c.first_mut() {
        *x = x.to_ascii_uppercase();
    }
    if let Some(i) = c.iter().position(|x| *x == '/') {
        if let Some(x) = c.get_mut(i + 1) {
            *x = x.to_ascii_uppercase();
        }
    }
    c.into_iter().collect()
}
/// "x02210" or "x 10 12 12 11 10", lowest string first.
pub fn parse_frets(t: &str, n: usize) -> Option<Vec<i8>> {
    let parts: Vec<String> = if t.contains([' ', ',']) { t.split([' ', ',']).filter(|x| !x.is_empty()).map(String::from).collect() } else { t.chars().map(String::from).collect() };
    let v: Option<Vec<i8>> = parts.iter().map(|p| if p.eq_ignore_ascii_case("x") { Some(-1) } else { p.parse::<i8>().ok().filter(|f| (0..=24).contains(f)) }).collect();
    v.filter(|v| v.len() == n)
}
pub fn tempo_text(t: &Tempo) -> String {
    if !t.show_bpm {
        return t.text.clone();
    }
    let u = ["b", "w", "h", "q", "e", "s"][(t.beat.base + 1).clamp(0, 5) as usize];
    format!("{} {}{} = {}", t.text, u, ".".repeat(t.beat.dots as usize), t.bpm).trim().into()
}
/// "Allegro q = 132", "q. = 60", "Adagio".
pub fn parse_tempo(t: &str, now: f32) -> Tempo {
    let mut out = Tempo { id: new_id(), tick: 0, text: t.trim().into(), bpm: now, beat: Dur::new(2, 0), show_bpm: false, capsule: false, dx: 0.0, dy: 0.0, look: Default::default() };
    if let Some((a, b)) = t.rsplit_once('=') {
        if let Ok(n) = b.trim().trim_end_matches(')').parse::<f32>() {
            let a = a.trim_end();
            let dots = a.chars().rev().take_while(|c| *c == '.').count();
            let mut words: Vec<char> = a.trim_end_matches('.').chars().collect();
            let base = match words.pop() {
                Some('w') => 0,
                Some('h') => 1,
                Some('e' | '♪') => 3,
                Some('s') => 4,
                _ => 2,
            };
            out.beat = Dur::new(base, dots.min(2) as u8);
            out.bpm = n.clamp(5.0, 999.0);
            out.show_bpm = true;
            out.text = words.into_iter().collect::<String>().trim_end_matches(['(', ' ']).trim().into();
        }
        return out;
    }
    // Words alone set a sensible speed.
    let low = t.to_lowercase();
    let speeds = [("largo", 50.0), ("lento", 54.0), ("adagio", 66.0), ("andante", 82.0), ("moderato", 104.0), ("allegretto", 114.0), ("allegro", 132.0), ("vivace", 150.0), ("presto", 176.0), ("ballad", 66.0), ("swing", 140.0), ("grave", 42.0)];
    if let Some(x) = speeds.iter().find(|x| low.contains(x.0)) {
        out.bpm = x.1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keypad::Pad;

    /// Writing at the first bar of the voice staff of the sample, in C.
    fn writing() -> App {
        let mut a = App::new(Prefs::default(), true);
        a.open_score(crate::sample::sample(), None, true);
        let st = a.s().staves.iter().position(|x| a.s().player(x.player).unwrap().family == "Voice").unwrap();
        a.edit("key", |s| s.bar_mut(0).key = Some(0));
        a.select(Sel::Items(vec![Elem::BarRest { staff: st, bar: 0 }]));
        a.start_input();
        a.pad(Pad::K4);
        a
    }
    fn first(a: &App) -> Event {
        let st = a.caret.map_or_else(|| a.targets()[0].0, |c| c.staff);
        first_in(a, st)
    }
    fn first_in(a: &App, st: usize) -> Event {
        a.events(st, 0, 0)[0].1.clone()
    }
    fn names(e: &Event) -> String {
        e.notes.iter().map(|n| n.pitch.name()).collect::<Vec<_>>().join(" ")
    }
    #[test]
    fn digits_stack_intervals() {
        let mut a = writing();
        let st = a.caret.unwrap().staff;
        a.run("note.0");
        let c = first(&a).notes[0].pitch;
        a.run("int.3");
        a.run("int.3");
        a.run("int.-8");
        let d: Vec<i32> = first(&a).notes.iter().map(|n| n.pitch.diatonic() - c.diatonic()).collect();
        assert_eq!(d, [-7, 0, 2, 4], "{}", names(&first(&a)));
        // The same on a selected note, always from the note added last.
        a.run("edit.escape");
        (0..3).for_each(|_| a.undo());
        let (e, t) = (first_in(&a, st), st);
        a.select(Sel::Items(vec![Elem::Note { staff: t, bar: 0, voice: 0, ev: e.id, n: 0 }]));
        a.run("int.3");
        a.run("int.3");
        let d: Vec<i32> = first(&a).notes.iter().map(|n| n.pitch.diatonic() - c.diatonic()).collect();
        assert_eq!(d, [0, 2, 4]);
        a.run("int.1");
        assert_eq!(first(&a).notes.len(), 4, "a unison doubles the note");
        crate::edit::check_sums(a.s()).unwrap();
        a.ensure_layout();
    }
    #[test]
    fn tie_waits_for_the_next_note() {
        let mut a = writing();
        a.run("note.0");
        a.pad(Pad::Enter);
        assert!(a.is_on("note.tie"));
        let n = a.s().note_count();
        a.run("note.0");
        assert!(first(&a).notes[0].tie && !a.is_on("note.tie"));
        assert!(a.s().note_count() <= n + 1);
        a.pad(Pad::Enter);
        a.run("note.2");
        assert!(!a.events(a.caret.unwrap().staff, 0, 0)[1].1.notes[0].tie, "another pitch can't be tied");
    }
    #[test]
    fn keypad_settings_reach_the_next_note() {
        let mut a = writing();
        a.pad(Pad::Decimal);
        a.pad(Pad::Multiply);
        a.run("pad.4");
        a.pad(Pad::K8);
        a.pad(Pad::Multiply);
        a.run("pad.2");
        a.pad(Pad::K6);
        a.run("pad.1");
        a.pad(Pad::Subtract);
        a.run("note.4");
        let e = first(&a);
        assert_eq!((e.dur, e.trem, e.arpeggio, e.arp_dir, e.notes[0].paren), (Dur::new(2, 1), 6, true, 1, true));
        assert_eq!(e.art, art::STACCATO | art::FALL);
        // The page turns with plus, and comes round again.
        (0..5).for_each(|_| a.pad(Pad::Add));
        assert_eq!(a.keypad_page, 0);
        // A bar rest empties the bar and moves on.
        a.caret.as_mut().unwrap().bar = 0;
        a.run("write.barrest");
        let c = a.caret.unwrap();
        assert_eq!((c.bar, c.tick), (1, 0));
        assert!(a.s().cell(c.staff, 0).voices[0].is_empty());
    }
    #[test]
    fn a_dot_counts_for_one_note() {
        let mut a = writing();
        let st = a.caret.unwrap().staff;
        a.pad(Pad::Decimal);
        a.run("note.0");
        assert!(!a.is_on("dur.dot"));
        a.run("note.1");
        assert_eq!(a.events(st, 0, 0).iter().take(2).map(|e| e.1.dur).collect::<Vec<_>>(), [Dur::new(2, 1), Dur::new(2, 0)]);
        // Rests use it up too, and starting on a dotted note doesn't bring one along.
        a.pad(Pad::Decimal);
        a.pad(Pad::K0);
        assert!(!a.is_on("dur.dot"));
        a.run("edit.escape");
        let e = first_in(&a, st);
        a.select(Sel::Items(vec![Elem::Note { staff: st, bar: 0, voice: 0, ev: e.id, n: 0 }]));
        a.start_input();
        assert_eq!(a.pen.dur, Dur::new(2, 0));
    }
    #[test]
    fn a_two_digit_fret_keeps_its_dot() {
        let mut a = App::new(Prefs::default(), true);
        a.open_score(crate::edit::blank("t", "", &["guitar-tab"], 4, TimeSig::new(4, 4), 0, 100.0), None, true);
        let st = a.s().staves.iter().position(|s| s.kind == StaffKind::Tab).unwrap();
        a.select(Sel::Items(vec![Elem::BarRest { staff: st, bar: 0 }]));
        a.start_input();
        a.run("dur.2");
        a.run("dur.dot");
        a.fret(1);
        a.fret(2);
        let e = first_in(&a, st);
        assert_eq!((e.dur, e.notes.len(), a.pen.dur.dots), (Dur::new(2, 1), 1, 0));
    }
    #[test]
    fn ctrl_and_an_arrow_leave_writing_with_a_selection() {
        for (id, bar) in [("go.bar.right", 1), ("go.bar.left", 0)] {
            let mut a = writing();
            a.run("note.0");
            a.run("note.1");
            a.run(id);
            assert!(a.caret.is_none() && matches!(a.sel, Sel::Items(_)), "{id}");
            assert_eq!(a.anchor().map(|x| (x.1, x.2)), Some((bar, 0)), "{id}");
        }
        for id in ["extend.right", "extend.bar.right", "extend.bar.left"] {
            let mut a = writing();
            a.run("note.0");
            a.run("note.1");
            a.run(id);
            assert!(a.caret.is_none() && a.sel != Sel::None, "{id}");
        }
    }
    #[test]
    fn repeats_go_round_the_selection() {
        let mut a = writing();
        a.stop_input();
        for id in ["rep.start", "rep.end"] {
            a.select(Sel::Range(Range { s0: 0, s1: 0, a: (2, 0), b: (4, Q) }));
            let n = a.undo.len();
            a.run(id);
            let on = |a: &App| (0..a.s().bars.len()).filter(|&i| a.s().bars[i].repeat_start || a.s().bars[i].repeat_end > 0).collect::<Vec<_>>();
            assert_eq!((on(&a), a.undo.len()), (vec![2, 4], n + 1));
            assert!(a.s().bars[2].repeat_start && a.s().bars[4].repeat_end == 2 && a.s().bars[2].repeat_end == 0);
            a.run(id);
            assert!(on(&a).is_empty(), "a second press takes both away");
        }
        a.select(Sel::Items(vec![Elem::Barline { bar: 5 }]));
        a.run("rep.end");
        assert!(a.s().bars[5].repeat_end == 2 && a.s().bars.iter().all(|b| !b.repeat_start), "a single barline stays single");
    }
    #[test]
    fn a_copied_bar_goes_into_every_selected_bar() {
        let mut a = with("c4:q d4:q e4:h | r:w | g4:w | r:w");
        whole_bar(&mut a, 0);
        a.run("edit.copy");
        let end = a.s().bar_len(3);
        a.select(Sel::Range(Range { s0: 0, s1: 0, a: (1, 0), b: (3, end) }));
        let n = a.undo.len();
        a.run("edit.paste");
        assert_eq!((0..4).map(|b| values(&a, b)).collect::<Vec<_>>(), ["4 4 2"; 4]);
        assert_eq!(a.undo.len(), n + 1, "one step");
        assert!(matches!(&a.sel, Sel::Range(r) if (r.a.0, r.b.0) == (1, 3)));
        let mut ids: Vec<Id> = (0..4).flat_map(|b| a.s().cell(0, b).voices[0].iter().map(|e| e.id).collect::<Vec<_>>()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 12);
        // Two bars into four, and one bar into a single place as before.
        let mut a = with("c4:w | d4:h e4:h | r:w | r:w");
        let end = a.s().bar_len(1);
        a.select(Sel::Range(Range { s0: 0, s1: 0, a: (0, 0), b: (1, end) }));
        a.run("edit.copy");
        a.select(Sel::Range(Range { s0: 0, s1: 1, a: (0, 0), b: (3, end) }));
        a.run("edit.paste");
        assert_eq!((0..4).map(|b| values(&a, b)).collect::<Vec<_>>(), ["1", "2 2", "1", "2 2"]);
        assert_eq!(a.s().cell(1, 3).voices[0].len(), 2, "the other staff too");
        // Empty bars picked one by one.
        let mut a = with("c4:h d4:h");
        whole_bar(&mut a, 0);
        a.run("edit.copy");
        a.select(Sel::Items([1, 3].map(|bar| Elem::BarRest { staff: 0, bar }).to_vec()));
        a.run("edit.paste");
        assert_eq!((0..4).map(|b| values(&a, b)).collect::<Vec<_>>(), ["2 2", "2 2", "", "2 2"]);
    }
    #[test]
    fn dots_switch_on_and_off() {
        let mut a = writing();
        a.run("note.0");
        a.run("edit.escape");
        for (id, n) in [("dur.dot", 1), ("dur.dots2", 2), ("dur.dots3", 3), ("dur.dots3", 0), ("dur.dot", 1), ("dur.dot", 0)] {
            a.run(id);
            assert_eq!(first(&a).dur, Dur::new(2, n), "{id}");
            crate::edit::check_sums(a.s()).unwrap();
        }
        a.run("dur.7");
        a.run("dur.dot");
        assert_eq!(first(&a).dur, Dur::new(7, 0), "no room for a dot");
    }
    fn with(bars: &str) -> App {
        let mut a = App::new(Prefs::default(), true);
        let mut s = crate::edit::blank("t", "", &["piano"], 4, TimeSig::new(4, 4), 0, 100.0);
        crate::sample::put_bars(&mut s, 0, 0, 0, bars);
        a.open_score(s, None, true);
        a
    }
    fn whole_bar(a: &mut App, b: usize) {
        let end = a.s().bar_len(b);
        a.select(Sel::Range(Range { s0: 0, s1: 0, a: (b, 0), b: (b, end) }));
    }
    /// The first bars as text: note values, rests with an r.
    fn values(a: &App, bar: usize) -> String {
        a.s().cell(0, bar).voices[0].iter().map(|e| format!("{}{}{}", if e.is_rest() { "r" } else { "" }, 1 << e.dur.base, ".".repeat(e.dur.dots as usize))).collect::<Vec<_>>().join(" ")
    }
    #[test]
    fn notes_and_rests_become_one_value_and_back() {
        for (bars, id, want, back) in [
            ("c4:e r:e d4:e r:e e4:e r:e f4:e r:e", "dur.2", "4 4 4 4", "dur.3"),
            ("c4:s r:s d4:s r:s e4:s r:s f4:s r:s c4:s r:s d4:s r:s e4:s r:s f4:s r:s", "dur.3", "8 8 8 8 8 8 8 8", "dur.4"),
            ("c4:q r:q d4:q r:q", "dur.1", "2 2", "dur.2"),
            ("c4:h r:h", "dur.0", "1", "dur.1"),
        ] {
            let mut a = with(&format!("{bars} | c4:w"));
            let was = values(&a, 0);
            whole_bar(&mut a, 0);
            a.run(id);
            assert_eq!(values(&a, 0), want);
            a.run(back);
            assert_eq!(values(&a, 0), was, "note and rest again");
            assert_eq!(values(&a, 1), "1", "the next bar is left alone");
            crate::edit::check_sums(a.s()).unwrap();
        }
        // No note is lost when the value is too long for all of them.
        let mut a = with("c4:e r:e d4:e r:e e4:e r:e f4:e r:e | c4:w");
        whole_bar(&mut a, 0);
        a.run("dur.1");
        assert_eq!((values(&a, 0), values(&a, 1)), ("4 4 4 4".into(), "1".into()));
        // One note alone still takes what it needs.
        let mut a = with("c4:q d4:q e4:q f4:q");
        a.select(Sel::Items(vec![Elem::Note { staff: 0, bar: 0, voice: 0, ev: a.s().cell(0, 0).voices[0][0].id, n: 0 }]));
        a.run("dur.1");
        assert_eq!(values(&a, 0), "2 8 8 4", "and the notes after it are still there");
    }
    #[test]
    fn zero_makes_a_rest_that_stays_selected() {
        let mut a = with("c4:q r:q r:h");
        a.select(Sel::Items(vec![Elem::Note { staff: 0, bar: 0, voice: 0, ev: a.s().cell(0, 0).voices[0][0].id, n: 0 }]));
        a.pad(Pad::K0);
        assert_eq!(values(&a, 0), "r4 r4 r2");
        assert!(matches!(&a.sel, Sel::Items(v) if matches!(v[..], [Elem::Rest { .. }])));
        a.pad(Pad::K3);
        assert_eq!(values(&a, 0), "r8 r8 r4 r2");
        let mut a = with("c4:q d4:q e4:q f4:q");
        whole_bar(&mut a, 0);
        a.pad(Pad::K0);
        assert_eq!(values(&a, 0), "r4 r4 r4 r4");
    }
    #[test]
    fn each_side_of_a_repeat_can_be_deleted() {
        let mut a = writing();
        a.stop_input();
        for bar in [0, 2] {
            a.edit("r", |s| s.bar_mut(bar).repeat_start = true);
            a.ensure_layout();
            assert!(a.layout.pages[0].items.iter().any(|i| i.elem == Some(Elem::Repeat { bar })), "drawn as a thing of its own");
            a.select(Sel::Items(vec![Elem::Repeat { bar }]));
            a.run("edit.delete");
            assert!(!a.s().bars[bar].repeat_start);
        }
        a.edit("r", |s| (s.bar_mut(1).repeat_end, s.bar_mut(2).repeat_start) = (2, true));
        a.select(Sel::Items(vec![Elem::Barline { bar: 1 }]));
        a.run("edit.delete");
        assert!(a.s().bars[1].repeat_end == 0 && a.s().bars[2].repeat_start);
        a.run("edit.delete");
        assert!(!a.s().bars[2].repeat_start, "and then the other side");
    }
    #[test]
    fn dynamics_go_on_every_selected_staff() {
        let mut a = with("r:q c4:q d4:h | c4:w");
        a.edit("left hand", |s| crate::sample::put_bars(s, 1, 0, 0, "c3:w"));
        a.select(Sel::Range(Range { s0: 0, s1: 1, a: (0, 0), b: (1, 0) }));
        let ticks = |a: &App| (0..2).map(|i| a.s().cell(i, 0).marks.iter().map(|m| m.tick).collect::<Vec<_>>()).collect::<Vec<_>>();
        a.run("dyn.ff");
        assert_eq!(ticks(&a), [vec![Q], vec![0]], "on the first note of each");
        a.run("edit.undo");
        a.start_typing(Words::Dynamic);
        a.typing.as_mut().unwrap().text = "sfz".into();
        a.commit_typing(None);
        assert_eq!(ticks(&a), [vec![Q], vec![0]]);
    }
    #[test]
    fn the_chord_box_goes_both_ways() {
        let mut a = with("c4:q d4:q e4:q f4:q | c4:w");
        whole_bar(&mut a, 0);
        a.start_typing(Words::Chord);
        for (t, next) in [("C", ' '), ("", ' '), ("G7", ' '), ("", ' ')] {
            a.typing.as_mut().unwrap().text = t.into();
            a.commit_typing(Some(next));
        }
        let at = |a: &App| a.typing.as_ref().map(|t| (t.bar, t.tick / Q, t.text.clone())).unwrap();
        assert_eq!(at(&a), (1, 0, "".into()));
        let steps = a.undo.len();
        for want in [(0, 3, ""), (0, 2, "G7"), (0, 1, ""), (0, 0, "C"), (0, 0, "C")] {
            a.commit_typing(Some(BACK));
            assert_eq!(at(&a), (want.0, want.1, want.2.to_string()));
        }
        assert_eq!(a.undo.len(), steps, "only looking changes nothing");
    }
    #[test]
    fn groups_of_four_can_be_for_a_passage_only() {
        let mut a = App::new(Prefs::default(), true);
        a.open_score(crate::edit::blank("t", "", &["flute"], 24, TimeSig::new(4, 4), 0, 100.0), None, true);
        a.edit_setup("b", |p| { p.breaks.insert(1, Break::System); p.breaks.insert(20, Break::System); });
        a.select(Sel::Range(Range { s0: 0, s1: 0, a: (4, 0), b: (15, 100) }));
        a.run("page.four");
        assert_eq!(a.setup().breaks.keys().copied().collect::<Vec<_>>(), [1, 3, 7, 11, 15, 20]);
        a.select(Sel::None);
        a.run("page.four");
        assert_eq!(a.setup().breaks.keys().copied().collect::<Vec<_>>(), [3, 7, 11, 15, 19]);
    }
    #[test]
    fn dragging_a_pitch_is_one_step() {
        let mut a = writing();
        a.run("note.0");
        let (was, n) = (first(&a).notes[0].pitch, a.undo.len());
        a.correct(2, 0, false);
        a.correct(1, -1, true);
        let now = first(&a).notes[0].pitch;
        assert_eq!((now.diatonic() - was.diatonic(), now.alter, a.undo.len()), (3, -1, n + 1));
        a.undo();
        assert_eq!(first(&a).notes[0].pitch, was);
    }
}
