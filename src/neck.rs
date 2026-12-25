//! The fretboard of the instrument, in its own tuning: the notes selected or sounding, scales, and
//! ways to hold a chord.

use crate::app::{App, Sel};
use crate::look::{bold, narrow, Theme};
use crate::model::*;
use crate::scales::*;
use crate::staffdraw::tab_frets;
use eframe::egui::*;

#[derive(Clone, Copy, PartialEq)]
enum Show {
    Notes,
    Scale,
    Chord,
}
pub struct Neck {
    show: Show,
    root: i32,
    scale: usize,
    /// Note names on the dots, else steps of the scale.
    names: bool,
    chord: String,
    shape: usize,
    /// The shapes found last, for this name and tuning.
    shapes: (String, Vec<u8>, Vec<Vec<i8>>),
}
impl Default for Neck {
    fn default() -> Self {
        Neck { show: Show::Notes, root: 9, scale: 5, names: true, chord: "Am".into(), shape: 0, shapes: Default::default() }
    }
}
struct Dot {
    string: u8,
    fret: i32,
    label: String,
    strong: bool,
}

impl App {
    /// The tablature and the notation staff the fretboard belongs to.
    fn neck_staves(&self) -> Option<(usize, usize)> {
        let p = self.fret_player()?;
        let s = self.s();
        let tab = s.staves.iter().position(|x| x.player == p && x.kind == StaffKind::Tab)?;
        Some((tab, s.source(tab)))
    }
    /// The chord sounding now, or the notes selected.
    fn neck_notes(&self, staff: usize) -> Vec<Vec<Note>> {
        if self.speaker.playing() {
            let Some((bar, tick)) = self.perf.place(self.speaker.at()) else { return vec![] };
            let on = (0..4).flat_map(|v| self.events(staff, bar, v)).filter(|(t, e)| *t <= tick && tick < t + e.ticks()).flat_map(|(_, e)| e.notes.clone());
            return vec![on.collect()];
        }
        let s = self.s();
        self.targets().iter().filter(|t| s.source(t.0) == staff).filter_map(|t| s.find_event(t.0, t.1, t.2, t.3)).map(|e| e.1.notes.clone()).filter(|n| !n.is_empty()).collect()
    }
    /// A fret pressed on the picture: heard, and written when writing.
    fn press_fret(&mut self, tab: usize, string: u8, fret: i32) {
        let open = self.s().staves[tab].open();
        let Some(o) = open.get(string as usize) else { return };
        let bar = self.anchor().map_or(0, |a| a.1);
        let note = Note { string: Some(string), ..Note::new(Pitch::from_midi(*o as i32 + fret, self.s().key_at(bar))) };
        let player = self.s().staves[tab].player;
        if self.caret.is_none_or(|c| self.s().staves[c.staff].player != player) {
            return self.hear(tab, bar, &[note]);
        }
        // Like a digit typed on the tablature: more strings make a chord, the arrow goes on.
        if let Some(c) = &mut self.caret {
            (c.staff, c.string) = (tab, string);
        }
        self.fret_typed = None;
        self.write_fret(fret as u8, self.pen.dur.dots);
    }
}

fn say(ui: &mut Ui, t: &Theme, s: impl Into<String>) {
    ui.add(Label::new(RichText::new(s).font(narrow(13.0)).color(t.dim)).wrap());
}

pub fn show(ui: &mut Ui, app: &mut App, t: &Theme) {
    let Some((tab, staff)) = app.score.as_ref().and_then(|_| app.neck_staves()) else {
        return say(ui, t, "Select a guitar, bass or ukulele to see its fretboard.");
    };
    let open = app.s().staves[tab].open();
    let chords = app.neck_notes(staff);
    let now: Vec<(u8, i32, i32)> = chords.iter().flat_map(|c| tab_frets(c, &open).into_iter().map(|f| (f.1, f.2, c[f.0].pitch.midi()))).collect();

    ui.horizontal_wrapped(|ui| {
        for (v, name) in [(Show::Notes, "Notes"), (Show::Scale, "Scale"), (Show::Chord, "Chord")] {
            if ui.selectable_label(app.neck.show == v, name).clicked() {
                app.neck.show = v;
            }
        }
    });
    let mut dots: Vec<Dot> = vec![];
    let mut base = 0;
    match app.neck.show {
        Show::Notes => {
            let mut one: Vec<i32> = now.iter().map(|n| n.2).collect();
            one.sort();
            one.dedup();
            let words = match (chords.len(), chord_name(&one)) {
                (0, _) => "Select notes, or play, to see where they lie. Click a fret to hear it, or to write it while writing.".into(),
                (_, Some(n)) if one.len() > 1 && one.len() < 8 => format!("Together these notes are {n}"),
                (1, _) => one.iter().map(|m| note_name(*m, false)).collect::<Vec<_>>().join(" "),
                (n, _) => format!("{n} chords or notes selected"),
            };
            say(ui, t, words);
        }
        Show::Scale => {
            let n = &mut app.neck;
            ui.horizontal_wrapped(|ui| {
                ComboBox::from_id_salt("root").width(52.0).selected_text(note_name(n.root, flats(n.root, is_minor(n.scale)))).show_ui(ui, |ui| {
                    for r in 0..12 {
                        ui.selectable_value(&mut n.root, r, note_name(r, flats(r, is_minor(n.scale))));
                    }
                });
                ComboBox::from_id_salt("scale").width(130f32.min(ui.available_width() - 70.0).max(80.0)).truncate().selected_text(SCALES[n.scale].0).show_ui(ui, |ui| {
                    for (i, s) in SCALES.iter().enumerate() {
                        ui.selectable_value(&mut n.scale, i, s.0);
                    }
                });
                if ui.selectable_label(n.names, "Names").clicked() {
                    n.names = true;
                }
                if ui.selectable_label(!n.names, "Steps").clicked() {
                    n.names = false;
                }
            });
            // Which scales the selected music is in.
            let mut weight = [0.0; 12];
            let mut last = None;
            if !app.speaker.playing() && !matches!(app.sel, Sel::None) {
                for x in app.targets().iter().filter(|x| app.s().source(x.0) == staff) {
                    if let Some((_, e)) = app.s().find_event(x.0, x.1, x.2, x.3) {
                        e.notes.iter().for_each(|n| weight[n.pitch.midi().rem_euclid(12) as usize] += e.ticks() as f32 / Q as f32);
                        last = e.notes.iter().map(|n| n.pitch.midi()).min().map(|m| m.rem_euclid(12)).or(last);
                    }
                }
            }
            if weight.iter().filter(|w| **w > 0.0).count() >= 4 {
                say(ui, t, "The selection fits:");
                ui.horizontal_wrapped(|ui| {
                    for (r, s) in fits(&weight, last) {
                        let on = (app.neck.root, app.neck.scale) == (r, s);
                        if ui.selectable_label(on, format!("{} {}", note_name(r, flats(r, is_minor(s))), SCALES[s].0.to_lowercase())).clicked() {
                            (app.neck.root, app.neck.scale) = (r, s);
                        }
                    }
                });
            } else {
                say(ui, t, "Select a passage to see which scales it fits.");
            }
            let n = &app.neck;
            let fl = flats(n.root, is_minor(n.scale));
            for (s, o) in open.iter().enumerate() {
                for fret in 0..=24 {
                    let pc = *o as i32 + fret;
                    let step = (pc - n.root).rem_euclid(12);
                    if SCALES[n.scale].1.contains(&step) {
                        dots.push(Dot { string: s as u8, fret, label: if n.names { note_name(pc, fl) } else { DEGREES[step as usize] }.into(), strong: step == 0 });
                    }
                }
            }
        }
        Show::Chord => {
            let e = ui.add(TextEdit::singleline(&mut app.neck.chord).hint_text("Am7, F#m, C/G").desired_width(100.0));
            e.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, "Name of the chord"));
            if e.changed() {
                app.neck.shape = 0;
            }
            let name = app.neck.chord.trim().to_string();
            if (&app.neck.shapes.0, &app.neck.shapes.1) != (&name, &open) {
                app.neck.shapes = (name.clone(), open.clone(), crate::guitar::shapes(&name, &open));
            }
            let list = app.neck.shapes.2.clone();
            if list.is_empty() {
                say(ui, t, if name.is_empty() { "Type the name of a chord." } else { "No shape found for this name in this tuning." });
            } else {
                let k = app.neck.shape.min(list.len() - 1);
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(k > 0, Button::new("◀")).on_hover_text("Shape before").clicked() {
                        app.neck.shape = k - 1;
                    }
                    ui.label(format!("{} of {}", k + 1, list.len()));
                    if ui.add_enabled(k + 1 < list.len(), Button::new("▶")).on_hover_text("Next shape").clicked() {
                        app.neck.shape = k + 1;
                    }
                    let shape = &list[k];
                    let notes: Vec<Note> = shape.iter().rev().enumerate().filter(|f| *f.1 >= 0).map(|(s, f)| Note { string: Some(s as u8), ..Note::new(Pitch::from_midi(open[s] as i32 + *f as i32, 0)) }).collect();
                    if ui.button("Hear").clicked() {
                        app.hear(tab, 0, &notes);
                    }
                    if ui.button("Add diagram").on_hover_text("Puts the diagram over the selected note").clicked() {
                        app.add_mark(MarkKind::Frets(shape.clone()));
                    }
                });
                let root = crate::guitar::tones(&name).map(|x| x.1[0]);
                let shape = &list[k];
                base = shape.iter().filter(|f| **f > 0).min().map_or(0, |f| *f as i32);
                for (s, f) in shape.iter().rev().enumerate().filter(|f| *f.1 >= 0) {
                    let m = open[s] as i32 + *f as i32;
                    dots.push(Dot { string: s as u8, fret: *f as i32, label: note_name(m, flats(root.unwrap_or(0), name.contains('m'))).into(), strong: root == Some(m.rem_euclid(12)) });
                }
            }
        }
    }
    let focus = now.iter().map(|n| n.1).filter(|f| *f > 0).min().unwrap_or(base);
    if let Some((s, f)) = board(ui, t, &open, &dots, &now, focus) {
        app.press_fret(tab, s, f);
    }
    if app.speaker.playing() {
        ui.ctx().request_repaint();
    }
}

/// The picture. Lying down where there is room, else upright like a chord diagram. Returns the
/// string and fret clicked.
fn board(ui: &mut Ui, t: &Theme, open: &[u8], dots: &[Dot], now: &[(u8, i32, i32)], focus: i32) -> Option<(u8, i32)> {
    let w = ui.available_width() - 2.0;
    let n = open.len().max(2);
    let flat = w > 420.0;
    let (gap, frets) = if flat { (24.0, ((w - 60.0) / 38.0).clamp(12.0, 24.0) as i32) } else { (((w - 40.0) / (n - 1) as f32).min(30.0), 12) };
    // Upright there is room for twelve frets; higher places move into view.
    let from = if focus + 3 > frets { (focus - 2).min(24 - frets).max(0) } else { 0 };
    let long = if flat { (w - 60.0) / frets as f32 } else { 30.0 };
    let across = gap * (n - 1) as f32;
    let size = if flat { vec2(w, across + 44.0) } else { vec2(w, long * frets as f32 + 48.0) };
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, format!("Fretboard, {} notes shown", dots.len() + now.len())));
    let o = if flat { rect.min + vec2(38.0, 14.0) } else { rect.min + vec2((w - across) / 2.0 + 6.0, 34.0) };
    // From the nut `a` frets along, and `s` strings across from the highest.
    let at = |a: f32, s: f32| if flat { o + vec2(a * long, s * gap) } else { o + vec2(across - s * gap, a * long) };
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, t.raised);
    for f in 0..=frets {
        let nut = f == 0 && from == 0;
        p.line_segment([at(f as f32, 0.0), at(f as f32, (n - 1) as f32)], Stroke::new(if nut { 4.0_f32 } else { 1.0 }, if nut { t.text } else { t.edge }));
        let fret = f + from;
        if f > 0 {
            let mid = f as f32 - 0.5;
            let m = (n - 1) as f32 / 2.0;
            let inlay: &[f32] = match fret % 12 {
                3 | 5 | 7 | 9 => &[0.0],
                0 => &[-1.0, 1.0],
                _ => &[],
            };
            for d in inlay {
                p.circle_filled(at(mid, m + d), 4.0, t.edge);
            }
            if !inlay.is_empty() {
                let q = if flat { at(mid, (n - 1) as f32) + vec2(0.0, 20.0) } else { at(mid, (n - 1) as f32) - vec2(20.0, 0.0) };
                p.text(q, Align2::CENTER_CENTER, fret, narrow(12.0), t.dim);
            }
        }
    }
    for s in 0..n {
        p.line_segment([at(0.0, s as f32), at(frets as f32, s as f32)], Stroke::new(1.0 + s as f32 * 0.25, t.dim));
    }
    let place = |s: u8, f: i32| -> Option<Pos2> {
        match f - from {
            _ if f == 0 => Some(at(0.0, s as f32) - if flat { vec2(16.0, 0.0) } else { vec2(0.0, 16.0) }),
            k if (1..=frets).contains(&k) => Some(at(k as f32 - 0.5, s as f32)),
            _ => None,
        }
    };
    for d in dots {
        let Some(c) = place(d.string, d.fret) else { continue };
        p.circle(c, 9.5, if d.strong { t.ochre } else { t.pane }, Stroke::new(1.5_f32, t.ochre));
        p.text(c, Align2::CENTER_CENTER, &d.label, narrow(12.0), if d.strong { t.ground } else { t.text });
    }
    for (s, f, m) in now {
        let Some(c) = place(*s, *f) else { continue };
        p.circle_filled(c, 10.0, t.red);
        p.text(c, Align2::CENTER_CENTER, note_name(*m, false), bold(12.0), t.on_red);
    }
    let q = resp.interact_pointer_pos().filter(|_| resp.clicked())?;
    let d = q - o;
    let (along, side) = if flat { (d.x / long, d.y / gap) } else { (d.y / long, (across - d.x) / gap) };
    let string = side.round().clamp(0.0, (n - 1) as f32) as u8;
    let fret = if along < 0.0 { 0 } else { (along.floor() as i32 + 1).min(frets) + from };
    Some((string, fret))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Prefs;
    #[test]
    fn a_fret_pressed_while_writing_is_written_on_that_string() {
        let mut a = App::new(Prefs::default(), true);
        a.open_score(crate::edit::blank("", "", &["guitar"], 4, TimeSig::new(4, 4), 0, 90.0), None, true);
        let tab = a.neck_staves().unwrap().0;
        a.caret = Some(crate::app::Caret { staff: tab, bar: 0, tick: 0, string: 0 });
        a.press_fret(tab, 1, 5);
        a.press_fret(tab, 2, 0);
        let e = &a.s().cell(0, 0).voices[0][0];
        assert_eq!(e.notes.iter().map(|n| (n.pitch.midi(), n.string)).collect::<Vec<_>>(), [(55, Some(2)), (64, Some(1))]);
    }
    #[test]
    fn every_page_is_drawn_narrow_and_wide() {
        let mut a = App::new(Prefs::default(), true);
        a.open_score(crate::staffdraw::fretdraw::tests::study("electric-guitar"), None, true);
        a.select_all();
        for show in [Show::Notes, Show::Scale, Show::Chord] {
            a.neck.show = show;
            for w in [170.0, 700.0] {
                let ctx = Context::default();
                crate::look::install_fonts(&ctx);
                let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, 900.0))), ..Default::default() };
                let _ = ctx.run(input, |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        super::show(ui, &mut a, &Theme::NIGHT);
                        assert!(ui.min_rect().width() <= w + 1.0, "{} wide in {w}, page {}", ui.min_rect().width(), show as u8);
                    });
                });
            }
        }
    }
}
