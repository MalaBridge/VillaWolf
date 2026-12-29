//! "Respell" on tablature: the same note on another string.

use crate::app::{App, Dialog, Sel, Target};
use crate::draw::Elem;
use crate::look::{bold, narrow, Theme};
use crate::model::{Note, StaffKind};
use crate::staffdraw::tab_frets;
use eframe::egui::*;

/// The strings a note of a chord can be played on, with the fret. When another note of the chord is
/// there already, that one moves over, as long as every note still has a string.
pub fn ways(notes: &[Note], n: usize, tuning: &[u8]) -> Vec<(u8, i32)> {
    let had = tab_frets(notes, tuning).len();
    (0..tuning.len() as u8)
        .filter_map(|s| {
            let f = notes[n].pitch.midi() - tuning[s as usize] as i32;
            ((0..=24).contains(&f) && tab_frets(&put(notes, n, s), tuning).len() >= had).then_some((s, f))
        })
        .collect()
}
fn put(notes: &[Note], n: usize, s: u8) -> Vec<Note> {
    let mut v = notes.to_vec();
    v.iter_mut().filter(|x| x.string == Some(s)).for_each(|x| x.string = None);
    v[n].string = Some(s);
    v
}

impl App {
    /// The other name of the selected notes, or on tablature the choice of a string.
    pub fn respell(&mut self) {
        let tab = self.caret.is_none() && self.targets().first().is_some_and(|t| self.s().staves[t.0].kind == StaffKind::Tab);
        if !tab {
            return self.note_opt("respell");
        }
        if self.string_notes().is_empty() {
            return self.warn("Select a note first.");
        }
        self.dialog = Some(Dialog::Strings);
    }
    /// The selected notes on tablature, each with its place in the chord.
    pub fn string_notes(&self) -> Vec<(Target, usize)> {
        let s = self.s();
        let picked = |t: &Target, n: usize| match &self.sel {
            Sel::Items(v) => {
                let mine: Vec<usize> = v.iter().filter_map(|e| if let Elem::Note { ev, n, .. } = *e { (ev == t.3).then_some(n) } else { None }).collect();
                mine.is_empty() || mine.contains(&n)
            }
            _ => true,
        };
        self.targets()
            .into_iter()
            .filter(|t| s.staves[t.0].kind == StaffKind::Tab)
            .flat_map(|t| {
                let n = s.find_event(t.0, t.1, t.2, t.3).map_or(0, |e| e.1.notes.len());
                (0..n).filter(|n| picked(&t, *n)).map(|n| (t, n)).collect::<Vec<_>>()
            })
            .collect()
    }
    pub fn put_on_string(&mut self, t: Target, n: usize, string: u8) {
        self.edit("Choose the string", |s| {
            if let Some(e) = s.event_mut(t.0, t.1, t.2, t.3) {
                e.notes = put(&e.notes, n, string);
            }
        });
        if let Some(note) = self.s().find_event(t.0, t.1, t.2, t.3).map(|e| e.1.notes[n].clone()) {
            self.hear(t.0, t.1, &[note]);
        }
    }
}

/// True when the window is done with.
pub fn window(ui: &mut Ui, app: &mut App, t: &Theme) -> bool {
    let all = app.string_notes();
    if all.is_empty() {
        return true;
    }
    ui.add(Label::new(RichText::new("The note sounds the same on each of these strings. Which one should it be written on?").font(narrow(14.5)).color(t.dim)).wrap());
    ui.add_space(6.0);
    let mut hit = None;
    ScrollArea::vertical().max_height((ui.ctx().screen_rect().height() - 220.0).max(80.0)).show(ui, |ui| {
        for &(at, n) in all.iter().take(40) {
            let tuning = app.s().staves[at.0].open();
            let Some(e) = app.s().find_event(at.0, at.1, at.2, at.3).map(|e| e.1.clone()) else { continue };
            let now = tab_frets(&e.notes, &tuning).iter().find(|f| f.0 == n).map(|f| f.1);
            ui.label(RichText::new(format!("{}, bar {}", e.notes[n].pitch.name(), crate::staffdraw::bar_number(app.s(), at.1))).font(bold(15.0)));
            ui.horizontal_wrapped(|ui| {
                for (s, f) in ways(&e.notes, n, &tuning) {
                    let words = if f == 0 { format!("String {}, open", s + 1) } else { format!("String {}, fret {f}", s + 1) };
                    if ui.selectable_label(now == Some(s), words).clicked() {
                        hit = Some((at, n, s));
                    }
                }
            });
            ui.add_space(6.0);
        }
    });
    if all.len() > 40 {
        ui.label(RichText::new("The first 40 notes are shown. Select fewer for the rest.").font(narrow(13.5)).color(t.dim));
    }
    let Some((at, n, s)) = hit else { return false };
    app.put_on_string(at, n, s);
    all.len() == 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Prefs;
    use crate::model::*;

    #[test]
    fn a_note_goes_on_the_string_that_was_chosen() {
        let open = [64, 59, 55, 50, 45, 40];
        let n = |p: i32, s: Option<u8>| Note { string: s, ..Note::new(Pitch::from_midi(p, 0)) };
        assert_eq!(ways(&[n(64, None)], 0, &open), [(0, 0), (1, 5), (2, 9), (3, 14), (4, 19), (5, 24)]);
        // The lowest note of a chord can't push the other off the strings.
        assert_eq!(ways(&[n(40, Some(5)), n(42, Some(4))], 0, &open), [(5, 0)]);
        let mut a = App::new(Prefs::default(), true);
        let mut s = crate::edit::blank("t", "", &["guitar"], 1, TimeSig::new(4, 4), 0, 100.0);
        crate::sample::put_bars(&mut s, 0, 0, 0, "e4:q g4:q r:h");
        a.open_score(s, None, true);
        let p = a.s().staves[0].player;
        a.set_fret_view(p, FretView::Both);
        let tab = a.s().staves.iter().position(|x| x.kind == StaffKind::Tab).expect("tablature");
        let ev = a.s().cell(tab, 0).voices[0][0].id;
        a.select(Sel::Items(vec![Elem::Note { staff: tab, bar: 0, voice: 0, ev, n: 0 }]));
        a.run("pitch.respell");
        assert_eq!(a.dialog, Some(Dialog::Strings));
        let (t, k) = a.string_notes()[0];
        a.put_on_string(t, k, 2);
        let (e, was) = (a.s().cell(tab, 0).voices[0][0].clone(), 64);
        assert_eq!((e.notes[0].string, e.notes[0].pitch.midi()), (Some(2), was));
        // On ordinary notation it is still the accidental.
        a.dialog = None;
        a.select(Sel::Items(vec![Elem::Note { staff: 0, bar: 0, voice: 0, ev: a.s().cell(0, 0).voices[0][0].id, n: 0 }]));
        a.run("pitch.respell");
        assert!(a.dialog.is_none());
    }
}
