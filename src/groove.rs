//! Sample drum grooves: the plainest pattern of a style, written out on a drum staff as ordinary
//! notes. Hands are voice 1, feet are voice 2.

use crate::app::*;
use crate::edit::{decompose, fill_rests};
use crate::look::{self, chip, narrow, Chip, Icon, Theme};
use crate::model::*;
use crate::staffdraw::bar_number;
use eframe::egui::{RichText, Ui, vec2, Label};

/// A line of the pattern: place on the staff, notehead, foot or hand, and the strokes. Four
/// quarters are 16 letters, or 12 when the beats swing. x is a stroke, o one on the open hi-hat,
/// g a ghost note, - nothing.
type Lane = (i32, Head, bool, &'static str);
pub struct Groove {
    pub name: &'static str,
    pub words: &'static str,
    /// Three parts to a beat instead of four.
    swung: bool,
    lanes: &'static [Lane],
}
const HANDS: bool = false;
const FEET: bool = true;
use Head::{Cross, Normal};

pub const GROOVES: [Groove; 7] = [
    Groove { name: "Rock", words: "Eighths on the hi-hat, bass drum on 1 and 3, snare on 2 and 4.", swung: false, lanes: &[
        (HAT, Cross, HANDS, "x-x-x-x-x-x-x-x-"),
        (35, Normal, HANDS, "----x-------x---"),
        (31, Normal, FEET, "x-------x-x-----"),
    ] },
    Groove { name: "Pop", words: "Bass drum on every beat, the hi-hat opens between them.", swung: false, lanes: &[
        (HAT, Cross, HANDS, "x-o-x-o-x-o-x-o-"),
        (35, Normal, HANDS, "----x-------x---"),
        (31, Normal, FEET, "x---x---x---x---"),
    ] },
    Groove { name: "Funk", words: "Two bars. The bass drum plays around the beat, with ghost notes on the snare.", swung: false, lanes: &[
        (HAT, Cross, HANDS, "x-x-x-x-x-x-x-x-|x-x-x-x-x-x-x-o-"),
        (35, Normal, HANDS, "----x--g-g--x--g|----x--g-g--x---"),
        (31, Normal, FEET, "x-x-------x--x--|x-----x---x-----"),
    ] },
    Groove { name: "Jazz", words: "The swing pattern on the ride, hi-hat with the foot on 2 and 4.", swung: true, lanes: &[
        (38, Cross, HANDS, "x--x-xx--x-x"),
        (29, Cross, FEET, "---x-----x--"),
    ] },
    Groove { name: "Shuffle blues", words: "Long and short on the hi-hat, snare on 2 and 4.", swung: true, lanes: &[
        (HAT, Cross, HANDS, "x-xx-xx-xx-x"),
        (35, Normal, HANDS, "---x-----x--"),
        (31, Normal, FEET, "x----xx-----"),
    ] },
    Groove { name: "Bossa nova", words: "Two bars. The rim of the snare plays the bossa clave over a steady bass drum.", swung: false, lanes: &[
        (HAT, Cross, HANDS, "x-x-x-x-x-x-x-x-|x-x-x-x-x-x-x-x-"),
        (35, Cross, HANDS, "x-----x-----x---|----x-----x-----"),
        (31, Normal, FEET, "x-----x-x-----x-|x-----x-x-----x-"),
        (29, Cross, FEET, "----x-------x---|----x-------x---"),
    ] },
    Groove { name: "Samba", words: "Sixteenths on the hi-hat, the feet keep the samba going, accents on the rim.", swung: false, lanes: &[
        (HAT, Cross, HANDS, "xxxxxxxxxxxxxxxx"),
        (35, Cross, HANDS, "x--x--x---x--x--"),
        (31, Normal, FEET, "x--xx--xx--xx--x"),
        (29, Cross, FEET, "--x---x---x---x-"),
    ] },
];

impl Groove {
    /// One bar. `from`: where in the pattern it begins. None: the metre doesn't go with it.
    fn bar(&self, ts: TimeSig, len: Tick, from: Tick) -> Option<[Vec<Event>; 2]> {
        let threes = ts.compound();
        let beat = if threes { 4 * Q / ts.den as i64 * 3 } else { Q };
        if threes && !self.swung || !threes && ts.ticks() % Q != 0 {
            return None;
        }
        let n = if self.swung { 3 } else { 4 };
        let step = beat / n;
        let total = self.lanes[0].3.chars().filter(|c| *c != '|').count() as i64;
        let notes = |t: Tick, feet: bool| -> Vec<Note> {
            let i = (from + t / step) % total;
            let mut v: Vec<Note> = self.lanes.iter().filter(|l| l.2 == feet).filter_map(|l| {
                let c = l.3.chars().filter(|c| *c != '|').nth(i as usize).unwrap_or('-');
                let head = if c == 'o' { Head::CircleX } else { l.1 };
                (c != '-').then(|| Note { head, paren: c == 'g', ..Note::new(Pitch::from_diatonic(l.0, 0)) })
            }).collect();
            v.sort_by_key(|n| n.pitch.diatonic());
            v
        };
        Some([HANDS, FEET].map(|feet| {
            let mut out: Vec<Event> = vec![];
            let event = |dur: Dur, notes: Vec<Note>, tup: Option<Tup>| Event { tup, stem: if feet { -1 } else { 1 }, ..Event::new(dur, notes) };
            let mut t = 0;
            // Silence that isn't written yet begins here.
            let mut quiet = 0;
            while t < len {
                let end = (t + beat).min(len);
                let hits: Vec<Tick> = (0..n).map(|i| t + i * step).filter(|x| *x < end && !notes(*x, feet).is_empty()).collect();
                if hits.is_empty() {
                    t = end;
                    continue;
                }
                if quiet < t {
                    out.extend(fill_rests(quiet, t, ts));
                }
                if self.swung && !threes && hits != [t] && end - t == beat {
                    // A triplet; a stroke lasts until the next one.
                    let tup = Some(Tup { id: new_id(), n: 3, m: 2, base: 3 });
                    let value = |k: i64| Dur::new(if k == 2 { 2 } else { 3 }, 0);
                    let at: Vec<i64> = hits.iter().map(|h| (h - t) / step).collect();
                    if at[0] > 0 {
                        out.push(event(value(at[0]), vec![], tup));
                    }
                    for (i, &a) in at.iter().enumerate() {
                        out.push(event(value(at.get(i + 1).unwrap_or(&3) - a), notes(t + a * step, feet), tup));
                    }
                } else {
                    if hits[0] > t {
                        out.extend(fill_rests(t, hits[0], ts));
                    }
                    for (i, &h) in hits.iter().enumerate() {
                        let z = hits.get(i + 1).copied().unwrap_or(end);
                        let values = decompose(h, z, ts, true);
                        // No ties on a drum: a stroke, and rests for what is left.
                        let first = values.first().map_or(0, |d| d.ticks());
                        out.extend(values.first().map(|d| event(*d, notes(h, feet), None)));
                        out.extend(fill_rests(h + first, z, ts));
                    }
                }
                t = end;
                quiet = end;
            }
            if !out.is_empty() && quiet < len {
                out.extend(fill_rests(quiet, len, ts));
            }
            out
        }))
    }
}

impl App {
    /// Drum staff and bars for a groove. A single place means four bars from there, as far as
    /// they are empty.
    fn groove_place(&self) -> (Option<usize>, usize, usize) {
        let s = self.s();
        let drums = |i: usize| s.staves[i].kind == StaffKind::Percussion && s.staves[i].ossia.is_none();
        let here = match &self.sel {
            Sel::Range(r) if self.caret.is_none() => (r.s0..=r.s1.min(s.staves.len() - 1)).find(|i| drums(*i)),
            _ => self.anchor().map(|a| a.0).filter(|i| drums(*i)),
        };
        let staff = here.or_else(|| (0..s.staves.len()).find(|i| drums(*i)));
        let (a, b) = self.bar_range().unwrap_or((0, 0));
        if matches!(self.sel, Sel::Range(_)) && self.caret.is_none() {
            return (staff, a, b);
        }
        let more = (a + 1..s.bars.len().min(a + 4)).take_while(|&b| staff.is_none_or(|i| s.cell(i, b).is_silent())).count();
        (staff, a, a + more)
    }
    pub fn groove(&mut self, g: &Groove) {
        let (staff, a, b) = self.groove_place();
        let mut made = 0;
        let staff = self.edit("Sample drum groove", |s| {
            let staff = staff.unwrap_or_else(|| {
                let id = s.add_player(def("drum-kit").expect("a drum kit"));
                s.staves.iter().position(|x| x.player == id).unwrap_or(0)
            });
            let total = g.lanes[0].3.chars().filter(|c| *c != '|').count() as i64;
            let mut from = 0;
            for i in a..=b {
                let (ts, len) = (s.time_at(i), s.bar_len(i));
                let Some(v) = g.bar(ts, len, from) else { continue };
                let c = s.cell_mut(staff, i);
                c.simile = false;
                let [hands, feet] = v;
                c.voices = Default::default();
                (c.voices[0], c.voices[1]) = (hands, feet);
                made += 1;
                // 2/4 takes the pattern in halves; other metres begin it anew in every bar.
                let step = if ts.compound() { 4 * Q / ts.den as i64 } else if g.swung { Q / 3 } else { Q / 4 };
                let bar = if g.swung { 12 } else { 16 };
                let n = len / step;
                from = if n % bar == 0 || bar % n == 0 { (from + n) % total } else { 0 };
            }
            s.fix_ties(staff);
            staff
        });
        if made == 0 {
            self.never_mind();
            return self.warn(&format!("{} goes with 4/4, 3/4 and other metres in quarters{}.", g.name, if g.swung { ", or with 12/8" } else { "" }));
        }
        self.caret = None;
        let end = self.s().bar_len(b);
        self.select(Sel::Range(Range { s0: staff, s1: staff, a: (a, 0), b: (b, end) }));
        self.say(&format!("{} on the drums. The notes are ordinary notes: change whatever you like.", g.name));
    }
}

pub fn window(ui: &mut Ui, app: &mut App, t: &Theme) {
    let words = |ui: &mut Ui, s: &str| ui.add(Label::new(RichText::new(s).font(narrow(13.5)).color(t.dim)).wrap());
    let (staff, a, b) = app.groove_place();
    let num = |b: usize| bar_number(app.s(), b);
    let bars = if a == b { format!("Bar {}", num(a)) } else { format!("Bars {}–{}", num(a), num(b)) };
    let kit = staff.map_or("a new drum kit".to_string(), |i| app.s().player_of(i).instr.name.clone());
    words(ui, &format!("{bars}, {kit}. Select other bars first to fill those; what is in them is replaced."));
    ui.add_space(6.0);
    for g in &GROOVES {
        ui.horizontal(|ui| {
            if chip(ui, t, Chip { icon: Icon::Line("drum"), label: g.name, name: g.name, tip: String::new(), on: false, enabled: true, size: vec2(150.0, 30.0) }).clicked() {
                app.speaker.stop();
                app.groove(g);
            }
            words(ui, g.words);
        });
    }
    ui.add_space(8.0);
    look::caption(ui, t, "Listen");
    let on = app.speaker.playing();
    if chip(ui, t, Chip { icon: Icon::Line(if on { "stop" } else { "play" }), label: if on { "Stop" } else { "Listen" }, name: if on { "Stop" } else { "Listen from the first of these bars" }, tip: String::new(), on, enabled: true, size: vec2(80.0, 28.0) }).clicked() {
        if on {
            app.speaker.stop();
        } else {
            app.refresh_sound();
            let at = app.perf.time_of(a, 0);
            app.play_at(at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perform::perform;

    fn open(keys: &[&str], ts: TimeSig) -> App {
        let mut a = App::new(Prefs::default(), true);
        a.open_score(crate::edit::blank("t", "", keys, 6, ts, 0, 60.0), None, true);
        a
    }
    fn bars(a: &mut App, staff: usize, x: usize, y: usize) {
        let end = a.s().bar_len(y);
        a.select(Sel::Range(Range { s0: staff, s1: staff, a: (x, 0), b: (y, end) }));
    }
    #[test]
    fn every_groove_is_what_its_pattern_says() {
        for g in &GROOVES {
            let n = if g.swung { 12 } else { 16 };
            assert!(g.lanes.iter().all(|l| l.3.split('|').all(|b| b.len() == n) && l.3.len() == g.lanes[0].3.len()), "{}", g.name);
            for ts in [TimeSig::new(4, 4), TimeSig::new(2, 4), TimeSig::new(3, 4), TimeSig::new(5, 4)] {
                let mut a = open(&["drum-kit"], ts);
                bars(&mut a, 0, 0, 3);
                a.groove(g);
                crate::edit::check_sums(a.s()).unwrap();
                let p = perform(a.s());
                // Seconds are beats. In 4/4 every stroke is where the pattern has it.
                let mut want: Vec<(i64, u8)> = vec![];
                if ts.num == 4 {
                    for l in g.lanes {
                        let v: Vec<char> = l.3.chars().filter(|c| *c != '|').collect();
                        for i in 0..4 * n {
                            let c = v[i % v.len()];
                            if c != '-' {
                                let head = if c == 'o' { Head::CircleX } else { l.1 };
                                want.push(((i as f64 / n as f64 * 4000.0).round() as i64, drum_midi(&Pitch::from_diatonic(l.0, 0), head)));
                            }
                        }
                    }
                    let mut now: Vec<(i64, u8)> = p.hits.iter().map(|h| ((h.at * 1000.0).round() as i64, h.key)).collect();
                    now.sort();
                    want.sort();
                    assert_eq!(now, want, "{}", g.name);
                }
                assert!(p.hits.iter().any(|h| h.at >= 3.0 * ts.num as f64), "all four bars");
            }
        }
    }
    #[test]
    fn a_single_place_takes_four_bars_and_spares_other_music() {
        let mut a = open(&["violin", "drum-kit"], TimeSig::new(4, 4));
        let d = (0..2).find(|i| a.s().staves[*i].kind == StaffKind::Percussion).unwrap();
        a.edit("x", |s| s.cell_mut(d, 3).voices[0] = vec![Event::new(Dur::new(0, 0), vec![Note::new(Pitch::from_diatonic(35, 0))])]);
        a.select(Sel::Items(vec![crate::draw::Elem::BarRest { staff: d, bar: 1 }]));
        a.groove(&GROOVES[0]);
        let full = |a: &App| (0..6).map(|b| a.s().cell(d, b).voices[1].len()).collect::<Vec<_>>();
        assert!(matches!(full(&a)[..], [0, x, y, 0, 0, 0] if x > 0 && y > 0));
        assert!(matches!(&a.sel, Sel::Range(r) if (r.a.0, r.b.0, r.s0) == (1, 2, d)));
        a.groove(&GROOVES[2]);
        assert!(a.s().cell(d, 1).voices[0].iter().flat_map(|e| &e.notes).any(|n| n.paren), "another one takes its place");
        a.run("edit.undo");
        a.run("edit.undo");
        assert_eq!(full(&a), [0; 6]);
    }
    #[test]
    fn a_score_without_drums_gets_a_kit_and_other_metres_are_told() {
        let mut a = open(&["guitar"], TimeSig::new(4, 4));
        let n = a.s().players.len();
        a.groove(&GROOVES[4]);
        assert_eq!(a.s().players.len(), n + 1);
        let mut a = open(&["drum-kit"], TimeSig::new(12, 8));
        bars(&mut a, 0, 0, 1);
        a.groove(&GROOVES[4]);
        assert!(a.s().cell(0, 1).voices[0].iter().all(|e| e.tup.is_none()));
        crate::edit::check_sums(a.s()).unwrap();
        let n = a.undo.len();
        a.groove(&GROOVES[0]);
        assert_eq!(a.undo.len(), n, "rock isn't in 12/8");
    }
    #[test]
    fn hi_hats_open_and_close() {
        let mut a = open(&["drum-kit"], TimeSig::new(4, 4));
        a.select(Sel::Items(vec![crate::draw::Elem::BarRest { staff: 0, bar: 0 }]));
        a.start_input();
        a.run("dur.3");
        a.run("drum.hat");
        a.run("drum.open");
        a.run("edit.escape");
        let keys = |a: &App| perform(a.s()).hits.iter().map(|h| h.key).collect::<Vec<_>>();
        assert_eq!(keys(&a), [42, 46]);
        bars(&mut a, 0, 0, 0);
        a.run("drum.open");
        assert_eq!(keys(&a), [46, 46]);
        assert!(a.is_on("drum.open") && !a.is_on("drum.hat"));
        a.run("drum.hat");
        assert_eq!(keys(&a), [42, 42]);
        // Brackets make a ghost note, which is softer.
        let loud = perform(a.s()).hits[1].vel;
        a.edit("g", |s| s.cell_mut(0, 0).voices[0][1].notes[0].paren = true);
        assert!(perform(a.s()).hits[1].vel < loud * 0.6);
    }
    #[test]
    fn a_ghost_note_on_strings_is_damped() {
        let mut a = open(&["guitar-tab"], TimeSig::new(4, 4));
        crate::sample::put_bars(std::sync::Arc::make_mut(a.score.as_mut().unwrap()), 0, 0, 0, "e4:q e4:q e4:h");
        let e = a.s().cell(0, 0).voices[0][1].id;
        a.select(Sel::Items(vec![crate::draw::Elem::Note { staff: 0, bar: 0, voice: 0, ev: e, n: 0 }]));
        a.run("head.ghost");
        assert!(a.is_on("head.ghost"));
        let tones = |a: &App| perform(a.s()).hits.iter().map(|h| h.tone).collect::<Vec<_>>();
        use crate::strings::Tone;
        assert_eq!(tones(&a), [Tone::Plain, Tone::Dead, Tone::Plain]);
        a.run("head.ghost");
        assert_eq!(tones(&a)[1], Tone::Plain);
    }
}
