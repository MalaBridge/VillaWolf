//! Open strings, capo and transposition of fretted instruments: common tunings, retuning with or
//! without the fingering, the line over the first staff, and the window to change it all.

use crate::app::App;
use crate::look::{chip, narrow, Chip, Icon, Theme};
use crate::model::*;
use crate::panes::number;
use crate::staffdraw::tab_frets;
use crate::model::Id;
use eframe::egui::{Id as Id2, *};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// What stands over the first staff.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum TuneText {
    /// Only when the strings differ from the usual: the changed ones for classical guitar,
    /// all of them for the others.
    #[default]
    Auto,
    /// The changed strings, each by its number.
    Changed,
    /// Every open string from the lowest.
    All,
    Hidden,
}
const TEXTS: [(TuneText, &str); 4] = [(TuneText::Auto, "When it isn't the usual tuning"), (TuneText::Changed, "The changed strings"), (TuneText::All, "All strings"), (TuneText::Hidden, "Nothing")];

/// (instruments it is for, name, strings from the lowest). Bass is "b", ukulele "u", else guitar.
const PRESETS: &[(&str, &str, &[u8])] = &[
    ("g", "Standard", &[40, 45, 50, 55, 59, 64]),
    ("g", "Drop D", &[38, 45, 50, 55, 59, 64]),
    ("g", "Double drop D", &[38, 45, 50, 55, 59, 62]),
    ("g", "6th to D, 5th to G", &[38, 43, 50, 55, 59, 64]),
    ("g", "3rd to F# (lute)", &[40, 45, 50, 54, 59, 64]),
    ("g", "DADGAD", &[38, 45, 50, 55, 57, 62]),
    ("g", "Open D", &[38, 45, 50, 54, 57, 62]),
    ("g", "Open E", &[40, 47, 52, 56, 59, 64]),
    ("g", "Open G", &[38, 43, 50, 55, 59, 62]),
    ("g", "Open A", &[40, 45, 52, 57, 61, 64]),
    ("g", "Open C", &[36, 43, 48, 55, 60, 64]),
    ("g", "Half step down", &[39, 44, 49, 54, 58, 63]),
    ("g", "Whole step down", &[38, 43, 48, 53, 57, 62]),
    ("g", "Drop C#", &[37, 44, 49, 54, 58, 63]),
    ("g", "Drop C", &[36, 43, 48, 53, 57, 62]),
    ("g", "Drop B", &[35, 42, 47, 52, 56, 61]),
    ("g", "Baritone, B to B", &[35, 40, 45, 50, 54, 59]),
    ("g", "Seven strings", &[35, 40, 45, 50, 55, 59, 64]),
    ("g", "Seven strings, drop A", &[33, 40, 45, 50, 55, 59, 64]),
    ("g", "Eight strings", &[30, 35, 40, 45, 50, 55, 59, 64]),
    ("b", "Standard", &[28, 33, 38, 43]),
    ("b", "Drop D", &[26, 33, 38, 43]),
    ("b", "Half step down", &[27, 32, 37, 42]),
    ("b", "Whole step down", &[26, 31, 36, 41]),
    ("b", "Five strings, low B", &[23, 28, 33, 38, 43]),
    ("b", "Five strings, high C", &[28, 33, 38, 43, 48]),
    ("b", "Six strings", &[23, 28, 33, 38, 43, 48]),
    ("u", "Standard, high G", &[67, 60, 64, 69]),
    ("u", "Low G", &[55, 60, 64, 69]),
    ("u", "D tuning", &[69, 62, 66, 71]),
    ("u", "Baritone", &[50, 55, 59, 64]),
];
fn group(key: &str) -> &'static str {
    match key {
        "bass-guitar" => "b",
        "ukulele" => "u",
        _ => "g",
    }
}
fn preset(key: &str, open: &[u8]) -> Option<&'static str> {
    PRESETS.iter().find(|p| p.0 == group(key) && p.2.iter().rev().eq(open)).map(|p| p.1)
}

/// Staff steps for a number of semitones, the plain way.
pub fn steps(semis: i32) -> i32 {
    semis.div_euclid(12) * 7 + [0, 1, 1, 2, 2, 3, 3, 4, 5, 5, 6, 6][semis.rem_euclid(12) as usize]
}
/// "E", "B♭"
pub fn note_name(m: u8) -> String {
    // Players say F# and C#, but B♭, E♭ and A♭.
    ["C", "C♯", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B"][m as usize % 12].into()
}
const ROMAN: [&str; 25] = ["0", "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII", "XIII", "XIV", "XV", "XVI", "XVII", "XVIII", "XIX", "XX", "XXI", "XXII", "XXIII", "XXIV"];
pub fn roman(n: u8) -> &'static str {
    ROMAN[(n as usize).min(24)]
}

/// A piece of the tuning line: words, or the number of a string in its circle.
#[derive(Clone, PartialEq, Debug)]
pub enum Piece {
    Word(String),
    Circle(u8),
}

impl Staff {
    /// What the open strings sound with the capo on; frets count from there.
    pub fn open(&self) -> Vec<u8> {
        self.tuning.iter().map(|t| t + self.capo).collect()
    }
    fn cent(&self, string: usize) -> i16 {
        self.cents.get(string).copied().unwrap_or(0)
    }
}
impl Score {
    /// The tablature staff with this staff's strings: itself, or the one beside it.
    pub fn tab_of(&self, staff: usize) -> Option<usize> {
        if self.staves[staff].kind == StaffKind::Tab {
            return Some(staff);
        }
        let p = self.staves[staff].player;
        self.staves.iter().position(|x| x.player == p && x.kind == StaffKind::Tab)
    }
    pub fn capo_of(&self, staff: usize) -> u8 {
        self.tab_of(staff).map_or(0, |t| self.staves[t].capo)
    }
    /// The instrument as its player reads it. With a capo they read the shapes they finger, so
    /// the notes stand lower than they sound; in a score at concert pitch they stay.
    pub fn read_as(&self, staff: usize, instr: &Instrument) -> Instrument {
        let mut i = instr.clone();
        let capo = if self.concert { 0 } else { self.capo_of(staff) as i32 };
        if capo > 0 {
            i.trans = (i.trans.0 + steps(capo) as i8, i.trans.1 + capo as i8);
        }
        i
    }
    /// The words over the first staff of a fretted instrument.
    pub fn tuning_line(&self, tab: usize) -> Vec<Piece> {
        let st = &self.staves[tab];
        let key = self.player_of(tab).instr.key.as_str();
        let usual: Vec<u8> = open_strings(key).unwrap_or(&GUITAR_TUNING).to_vec();
        let same = st.tuning == usual && st.cents.iter().all(|c| *c == 0);
        let show = match st.tune_text {
            TuneText::Hidden => return vec![],
            TuneText::Auto if same => None,
            TuneText::Auto if key == "guitar" && st.tuning.len() == usual.len() => Some(TuneText::Changed),
            TuneText::Auto => Some(TuneText::All),
            x => Some(x),
        };
        let mut out = vec![];
        let word = |out: &mut Vec<Piece>, w: String| match out.last_mut() {
            Some(Piece::Word(x)) => x.push_str(&w),
            _ => out.push(Piece::Word(w)),
        };
        match show {
            Some(TuneText::Changed) => {
                // From the lowest string, as players tune.
                for i in (0..st.tuning.len()).rev() {
                    let c = st.cent(i);
                    if usual.get(i) == Some(&st.tuning[i]) && c == 0 {
                        continue;
                    }
                    if !out.is_empty() {
                        word(&mut out, "   ".into());
                    }
                    if c != 0 {
                        word(&mut out, "tune ".into());
                    }
                    out.push(Piece::Circle(i as u8 + 1));
                    word(&mut out, format!(" to {}{}", note_name(st.tuning[i]), micro(c)));
                }
            }
            Some(_) => {
                let names: Vec<String> = (0..st.tuning.len()).rev().map(|i| note_name(st.tuning[i]) + &micro(st.cent(i))).collect();
                word(&mut out, format!("Tuning: {}", names.join(if st.cents.iter().any(|c| *c != 0) { ", " } else { " " })));
            }
            None => {}
        }
        if st.capo > 0 {
            if !out.is_empty() {
                word(&mut out, "   ".into());
            }
            word(&mut out, format!("Capo {}", roman(st.capo)));
        }
        out
    }
    /// Give a fretted instrument other strings. Either the music stays and moves to other frets,
    /// or the frets stay and the music sounds different.
    pub fn retune(&mut self, tab: usize, tuning: &[u8], cents: &[i16], capo: u8, keep_frets: bool) {
        let old = self.staves[tab].open();
        let st = &mut self.staves[tab];
        st.tuning = tuning.to_vec();
        st.lines = tuning.len() as u8;
        st.capo = capo;
        st.cents = if cents.iter().all(|c| *c == 0) { vec![] } else { (0..tuning.len()).map(|i| cents.get(i).copied().unwrap_or(0)).collect() };
        let new = st.open();
        if new == old {
            return;
        }
        let src = self.source(tab);
        for b in 0..self.bars.len() {
            let key = self.key_at(b);
            if self.staves[src].cells[b].voices.iter().all(|v| v.iter().all(|e| e.notes.is_empty())) {
                continue;
            }
            let cell = Arc::make_mut(&mut self.staves[src].cells[b]);
            for e in cell.voices.iter_mut().flatten() {
                if keep_frets {
                    let set = |notes: &mut Vec<Note>| {
                        for (n, string, fret) in tab_frets(notes, &old) {
                            if let (Some(o), true) = (new.get(string as usize), fret >= 0) {
                                let m = *o as i32 + fret;
                                if notes[n].pitch.midi() != m {
                                    notes[n].pitch = Pitch::from_midi(m, key);
                                }
                                notes[n].string = Some(string);
                            }
                        }
                    };
                    set(&mut e.notes);
                    e.grace.iter_mut().for_each(|g| set(&mut g.notes));
                    e.notes.sort_by_key(|n| n.pitch.midi());
                } else {
                    // A string that can't reach the note any more lets go of it.
                    for n in e.notes.iter_mut().chain(e.grace.iter_mut().flat_map(|g| g.notes.iter_mut())) {
                        if n.string.is_some_and(|s| new.get(s as usize).map_or(true, |o| !(0..=24).contains(&(n.pitch.midi() - *o as i32)))) {
                            n.string = None;
                        }
                    }
                }
            }
        }
    }
}
/// " ¼-tone sharp"
fn micro(c: i16) -> String {
    if c == 0 {
        return String::new();
    }
    let way = if c > 0 { "sharp" } else { "flat" };
    match c.abs() {
        50 => format!(" ¼-tone {way}"),
        25 => format!(" ⅛-tone {way}"),
        n => format!(" {n} cents {way}"),
    }
}

impl App {
    pub fn tuning_name(&self) -> Option<String> {
        let s = self.score.as_ref()?;
        let p = self.fret_player()?;
        let t = s.staves.iter().find(|x| x.player == p && x.kind == StaffKind::Tab)?;
        let names: Vec<String> = t.tuning.iter().rev().map(|m| note_name(*m)).collect();
        let capo = if t.capo > 0 { format!(" · capo {}", t.capo) } else { String::new() };
        Some(format!("{}{capo}", names.join(" ")))
    }
}

/// The window. Every change is applied at once.
pub fn window(ui: &mut Ui, app: &mut App, t: &Theme) {
    let list: Vec<(Id, String)> = app.s().players.iter().filter(|p| app.s().fret_view(p.id).is_some()).map(|p| (p.id, p.instr.name.clone())).collect();
    let salt = Id2::new("tuning player");
    let mut who: Id = ui.data(|d| d.get_temp(salt)).filter(|w| list.iter().any(|l| l.0 == *w)).or_else(|| app.fret_player()).or(list.first().map(|l| l.0)).unwrap_or(0);
    let say = |ui: &mut Ui, s: &str| {
        ui.add(Label::new(RichText::new(s).font(narrow(13.5)).color(t.dim)).wrap());
    };
    if list.is_empty() {
        return say(ui, "Tunings are for guitars, basses and ukuleles. Add one in the Players window first.");
    }
    if list.len() > 1 {
        let name = list.iter().find(|l| l.0 == who).map_or("", |l| l.1.as_str()).to_string();
        crate::panes::row(ui, t, "Instrument", |ui| {
            ComboBox::from_id_salt("who").selected_text(name).width(190.0).show_ui(ui, |ui| {
                for (id, n) in &list {
                    ui.selectable_value(&mut who, *id, n);
                }
            });
        });
    }
    ui.data_mut(|d| d.insert_temp(salt, who));
    let Some(ix) = app.s().staves.iter().position(|x| x.player == who && x.kind == StaffKind::Tab) else {
        say(ui, "This instrument has no tablature staff yet.");
        if ui.button("Add one").clicked() {
            app.edit("Add tablature", |s| s.set_fret_view(who, FretView::Both));
        }
        return;
    };
    let st = app.s().staves[ix].clone();
    let key = app.s().player_of(ix).instr.key.clone();
    let (mut open, mut cents, mut capo) = (st.tuning.clone(), st.cents.clone(), st.capo as f32);
    cents.resize(open.len(), 0);
    let keep_id = Id2::new("tuning keeps frets");
    let mut keep: bool = ui.data(|d| d.get_temp(keep_id)).unwrap_or(false);

    crate::panes::row(ui, t, "Tuning", |ui| {
        ComboBox::from_id_salt("preset").selected_text(preset(&key, &open).unwrap_or("Own tuning")).width(190.0).height(320.0).show_ui(ui, |ui| {
            for p in PRESETS.iter().filter(|p| p.0 == group(&key)) {
                let on = p.2.iter().rev().eq(&open);
                if ui.selectable_label(on, p.1).clicked() {
                    open = p.2.iter().rev().copied().collect();
                    cents = vec![0; open.len()];
                }
            }
        });
    });
    ui.add_space(4.0);
    for i in 0..open.len() {
        ui.horizontal(|ui| {
            ui.add_sized([58.0, 22.0], Label::new(RichText::new(format!("String {}", i + 1)).font(narrow(14.0)).color(t.dim)));
            for (icon, by) in [("down", -1i32), ("up", 1)] {
                let name = format!("String {} a half step {}", i + 1, if by > 0 { "up" } else { "down" });
                if chip(ui, t, Chip { icon: Icon::Line(icon), label: "", name: &name, tip: name.clone(), on: false, enabled: true, size: vec2(24.0, 22.0) }).clicked() {
                    open[i] = (open[i] as i32 + by).clamp(12, 96) as u8;
                }
            }
            ui.add_sized([44.0, 22.0], Label::new(RichText::new(format!("{}{}", note_name(open[i]), open[i] as i32 / 12 - 1)).color(t.text)));
            let mut c = cents[i] as f32;
            if number(ui, &format!("Cents on string {}", i + 1), &mut c, -99.0..=99.0, 1.0, " cents") {
                cents[i] = c.round() as i16;
            }
        });
    }
    ui.horizontal(|ui| {
        if ui.add_enabled(open.len() < 10, Button::new("Add a low string")).clicked() {
            open.push(open.last().map_or(40, |o| o.saturating_sub(5).max(12)));
            cents.push(0);
        }
        if ui.add_enabled(open.len() > 3, Button::new("Remove the lowest")).clicked() {
            open.pop();
            cents.pop();
        }
    });
    ui.add_space(4.0);
    crate::panes::row(ui, t, "Capo at fret", |ui| number(ui, "Capo at fret", &mut capo, 0.0..=12.0, 0.05, ""));
    crate::panes::row(ui, t, "When I retune", |ui| {
        ui.radio_value(&mut keep, false, "keep the notes");
        ui.radio_value(&mut keep, true, "keep the frets");
    });
    ui.data_mut(|d| d.insert_temp(keep_id, keep));
    let capo = capo.round() as u8;
    if open != st.tuning || capo != st.capo || cents.iter().enumerate().any(|(i, c)| *c != st.cent(i)) {
        app.edit_smooth("Tuning", |s| s.retune(ix, &open, &cents, capo, keep));
    }
    crate::panes::row(ui, t, "On the page", |ui| {
        let now = TEXTS.iter().find(|x| x.0 == st.tune_text).unwrap().1;
        ComboBox::from_id_salt("line").selected_text(now).width(210.0).show_ui(ui, |ui| {
            for (v, name) in TEXTS {
                if ui.selectable_label(v == st.tune_text, name).clicked() {
                    app.edit("Tuning line", |s| s.staves[ix].tune_text = v);
                }
            }
        });
    });
    ui.add_space(6.0);
    crate::panes::row(ui, t, "Sounds", |ui| {
        let mut semis = app.s().player_of(ix).instr.trans.1 as f32;
        if number(ui, "Half steps from written to sounding", &mut semis, -36.0..=36.0, 0.1, " half steps") {
            let c = semis.round() as i32;
            app.edit_smooth("Transposition", |s| s.players.iter_mut().filter(|p| p.id == who).for_each(|p| p.instr.trans = (steps(c) as i8, c as i8)));
        }
        ui.label(RichText::new("from what is written").color(t.dim));
    });
    let mut concert = app.s().concert;
    if ui.checkbox(&mut concert, "Show the whole score at concert pitch").changed() {
        app.run("players.concert");
    }
    say(ui, "With a capo, notation shows the shapes you finger; concert pitch shows the sound. Frets count from the capo.");
}



#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Prefs;
    use crate::edit::blank;

    fn piece(key: &str) -> App {
        let mut a = App::new(Prefs::default(), true);
        a.open_score(blank("t", "", &[key], 2, TimeSig::new(4, 4), 0, 100.0), None, true);
        a.caret = Some(crate::app::Caret { staff: 1, bar: 0, tick: 0, string: 5.min(a.s().staves[1].tuning.len() as u8 - 1) });
        a.fret(3);
        a.caret = None;
        a
    }
    fn first(a: &App) -> (i32, i32) {
        let n = a.s().cell(0, 0).voices[0][0].notes.clone();
        (n[0].pitch.midi(), tab_frets(&n, &a.s().staves[1].open())[0].2)
    }
    #[test]
    fn retuning_keeps_the_notes_or_the_frets() {
        let drop_d = [64, 59, 55, 50, 45, 38];
        let mut a = piece("guitar");
        assert_eq!(first(&a), (43, 3));
        a.edit("x", |s| s.retune(1, &drop_d, &[], 0, false));
        assert_eq!(first(&a), (43, 5));
        a.undo();
        a.edit("x", |s| s.retune(1, &drop_d, &[], 0, true));
        assert_eq!(first(&a), (41, 3));
        a.edit("x", |s| s.retune(1, &drop_d, &[], 2, true));
        assert_eq!(first(&a), (43, 3), "a capo raises what the same fret sounds");
        // Read a tone lower than it sounds, on top of the guitar's octave.
        assert_eq!(a.s().shift_at(0, 0).1, 10);
        a.run("players.concert");
        assert_eq!(a.s().shift_at(0, 0).1, 12);
    }
    #[test]
    fn the_line_names_what_changed() {
        let text = |a: &App| a.s().tuning_line(1).iter().map(|p| match p { Piece::Word(w) => w.clone(), Piece::Circle(n) => format!("({n})") }).collect::<String>();
        let mut a = piece("guitar");
        assert_eq!(text(&a), "");
        a.edit("x", |s| s.retune(1, &[64, 59, 55, 50, 45, 38], &[], 0, false));
        assert_eq!(text(&a), "(6) to D");
        a.edit("x", |s| s.retune(1, &GUITAR_TUNING, &[0, 0, 50], 3, false));
        assert_eq!(text(&a), "tune (3) to G ¼-tone sharp   Capo III");
        let mut a = piece("electric-guitar");
        a.edit("x", |s| s.retune(1, &[62, 57, 53, 48, 43, 36], &[], 0, false));
        assert_eq!(text(&a), "Tuning: C G C F A D");
        assert_eq!(crate::files::from_text(&crate::files::to_text(a.s())).unwrap().staves, a.s().staves);
    }
    #[test]
    fn a_quarter_tone_is_heard() {
        let mut a = piece("guitar");
        a.edit("x", |s| s.retune(1, &GUITAR_TUNING, &[0, 0, 0, 0, 0, 50], 0, false));
        let p = crate::perform::perform(a.s());
        assert_eq!(p.hits[0].curve, [(0.0, 0.5)]);
    }
    #[test]
    fn a_capo_survives_musicxml() {
        let mut a = piece("guitar");
        a.edit("x", |s| s.retune(1, &GUITAR_TUNING, &[], 3, true));
        let s = crate::musicxml::import(crate::musicxml::export(a.s()).0.as_bytes()).unwrap().0;
        assert_eq!((s.staves[1].capo, s.players[0].instr.trans), (3, (-7, -12)));
        assert_eq!(s.cell(0, 0).voices[0][0].notes[0].pitch.midi(), 46);
    }
    #[test]
    fn a_duplet_of_the_shortest_notes_still_adds_up() {
        let mut a = piece("guitar");
        let id = a.s().cell(0, 0).voices[0][0].id;
        a.select(crate::app::Sel::Items(vec![crate::draw::Elem::Note { staff: 0, bar: 0, voice: 0, ev: id, n: 0 }]));
        a.set_dur(1);
        a.dot(1);
        a.tuplet(2, 3);
        a.set_dur(7);
        assert!(a.s().cell(0, 0).voices[0].iter().any(|e| e.tup.is_some()));
        crate::edit::check_sums(a.s()).unwrap();
    }
    #[test]
    fn steps_are_the_plain_intervals() {
        assert_eq!([0, 2, 7, 12, 14, -12, -2].map(steps), [0, 1, 4, 7, 8, -7, -1]);
    }
}
