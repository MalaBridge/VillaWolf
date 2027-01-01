//! The keypad: six pages laid out like the number pad on the keyboard, key for key, in the
//! order Sibelius users know. A button on screen and the key in the same place do the same.

use crate::app::App;
use crate::commands::get;
use crate::look::{self, narrow, Icon, Theme};
use crate::panes::grid;
use eframe::egui::{self, *};

/// What one key of a page does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cell {
    Do(&'static str),
    /// Part of the Sibelius page, but VillaWolf can't write it yet. Says so when pressed.
    Soon(&'static str, Icon),
    Blank,
}
use Cell::*;

/// Keys that carry a function, in the order the pages list them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pad {
    Divide,
    Multiply,
    Subtract,
    K7,
    K8,
    K9,
    K4,
    K5,
    K6,
    K1,
    K2,
    K3,
    K0,
    Decimal,
    Enter,
    /// Turns the page; the same on every page.
    Add,
}
/// (key, its name, column, row, columns wide, rows high). `Add` and Num Lock are drawn apart.
const PLACES: [(Pad, &str, u8, u8, u8, u8); 15] = [
    (Pad::Divide, "/", 1, 0, 1, 1),
    (Pad::Multiply, "*", 2, 0, 1, 1),
    (Pad::Subtract, "-", 3, 0, 1, 1),
    (Pad::K7, "7", 0, 1, 1, 1),
    (Pad::K8, "8", 1, 1, 1, 1),
    (Pad::K9, "9", 2, 1, 1, 1),
    (Pad::K4, "4", 0, 2, 1, 1),
    (Pad::K5, "5", 1, 2, 1, 1),
    (Pad::K6, "6", 2, 2, 1, 1),
    (Pad::K1, "1", 0, 3, 1, 1),
    (Pad::K2, "2", 1, 3, 1, 1),
    (Pad::K3, "3", 2, 3, 1, 1),
    (Pad::K0, "0", 0, 4, 2, 1),
    (Pad::Decimal, ".", 2, 4, 1, 1),
    (Pad::Enter, "Enter", 3, 3, 1, 2),
];

pub struct Page {
    pub name: &'static str,
    pub icon: Icon,
    pub cells: [Cell; 15],
}
/// Pages 1, 2, 3 and 5 follow pictures of Sibelius. No picture of 4 and 6 was at hand, so
/// the places on those two are VillaWolf's own.
#[rustfmt::skip]
pub const PAGES: [Page; 6] = [
    Page { name: "Common notes", icon: Icon::Music('\u{E0A2}'), cells: [
        Do("art.2"), Do("art.0"), Do("art.1"),
        Do("acc.0"), Do("acc.1"), Do("acc.-1"),
        Do("dur.2"), Do("dur.1"), Do("dur.0"),
        Do("dur.5"), Do("dur.4"), Do("dur.3"),
        Do("write.rest"), Do("dur.dot"), Do("note.tie"),
    ] },
    Page { name: "More notes", icon: Icon::Music('\u{E4F4}'), cells: [
        Do("grace.2"), Do("grace.1"), Do("head.paren"),
        Soon("A 512th note", Icon::Music('\u{E1E3}')), Do("dur.-1"), Soon("A longa", Icon::Music('\u{E937}')),
        Do("dur.6"), Do("dur.7"), Soon("A 256th note", Icon::Music('\u{E1E1}')),
        Do("acc.paren"), Do("dur.dots2"), Do("dur.dots3"),
        Do("write.barrest"), Soon("A slash that repeats a beat", Icon::Music('\u{E504}')), Do("note.cue"),
    ] },
    Page { name: "Beams and tremolos", icon: Icon::Music('♫'), cells: [
        Do("beam.sub"), Do("beam.none"), Soon("A beam over rests", Icon::Line("beam-rest")),
        Do("beam.break"), Do("beam.join"), Do("beam.end"),
        Do("trem.4"), Do("trem.5"), Do("trem.6"),
        Do("trem.1"), Do("trem.2"), Do("trem.3"),
        Soon("A feathered beam, speeding up", Icon::Line("feather-in")), Soon("A feathered beam, slowing down", Icon::Line("feather-out")), Soon("A tremolo between two notes", Icon::Line("trem-two")),
    ] },
    Page { name: "Articulations", icon: Icon::Music('\u{E4C0}'), cells: [
        Blank, Blank, Blank,
        Do("art.4"), Do("art.3"), Do("art.5"),
        Do("art.6"), Do("art.7"), Do("art.8"),
        Do("art.9"), Do("art.17"), Do("art.15"),
        Blank, Do("art.16"), Blank,
    ] },
    Page { name: "Jazz articulations", icon: Icon::Music('\u{E500}'), cells: [
        Do("mark.arpeggio"), Do("mark.arpup"), Do("mark.arpdown"),
        Do("art.18"), Do("art.20"), Do("art.21"),
        Soon("A four-bar repeat", Icon::Music('\u{E502}')), Do("art.19"), Blank,
        Do("rep.simile"), Soon("A two-bar repeat", Icon::Music('\u{E501}')), Blank,
        Blank, Blank, Blank,
    ] },
    Page { name: "Accidentals", icon: Icon::Music('\u{E264}'), cells: [
        Do("acc.q3"), Do("acc.q-3"), Blank,
        Do("acc.0"), Do("acc.2"), Do("acc.-2"),
        Blank, Do("acc.q1"), Do("acc.q-1"),
        Do("acc.paren"), Do("acc.hide"), Blank,
        Do("pitch.eighth.up"), Do("pitch.eighth.down"), Blank,
    ] },
];

/// Which number-pad key an event came from. egui has no names for them, so the vendored
/// `egui-winit` sends F20 to F35 as the physical key. Num Lock makes no difference here; in text
/// fields, which never come this way, the pad types or moves as Num Lock says.
pub fn pressed(key: Key, physical: Option<Key>) -> Option<Pad> {
    let p = physical?;
    // A real F20 says so twice. Only the star, and the 5 without Num Lock, have no other name.
    if key == p && !matches!(p, Key::F25 | Key::F31) {
        return None;
    }
    Some(match p {
        Key::F20 => Pad::K0,
        Key::F21 => Pad::K1,
        Key::F22 => Pad::K2,
        Key::F23 => Pad::K3,
        Key::F24 => Pad::K4,
        Key::F25 => Pad::K5,
        Key::F26 => Pad::K6,
        Key::F27 => Pad::K7,
        Key::F28 => Pad::K8,
        Key::F29 => Pad::K9,
        Key::F30 => Pad::Divide,
        Key::F31 => Pad::Multiply,
        Key::F32 => Pad::Subtract,
        Key::F33 => Pad::Add,
        Key::F34 => Pad::Decimal,
        Key::F35 => Pad::Enter,
        _ => return None,
    })
}
pub fn cell(page: &Page, p: Pad) -> Cell {
    PLACES.iter().position(|x| x.0 == p).map_or(Blank, |i| page.cells[i])
}

impl App {
    /// A key on the number pad, or the button in its place.
    pub fn pad(&mut self, p: Pad) {
        if self.fret_pad() {
            return if p == Pad::Add { self.next_fret_page() } else { self.press(&crate::fretpad::PAGES[self.fretted_page], p) };
        }
        if p == Pad::Add {
            self.run("pad.next");
            return;
        }
        self.press(&PAGES[self.keypad_page], p);
    }
    /// One key of a page.
    pub fn press(&mut self, page: &Page, p: Pad) {
        match cell(page, p) {
            Do(id) => {
                self.run(id);
            }
            Soon(what, _) => self.warn(&format!("{what} can't be written in VillaWolf yet.")),
            Blank => {}
        }
    }
}

pub const GAP: f32 = 3.0;

pub struct Key1<'a> {
    pub icon: Icon,
    pub name: &'a str,
    pub key: &'a str,
    pub on: bool,
    /// Faded: there, but not ready to use.
    pub dim: bool,
}
pub fn key(ui: &mut Ui, t: &Theme, r: Rect, id: egui::Id, sense: Sense, k: Key1) -> Response {
    let resp = ui.interact(r, id, sense);
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Button, !k.dim, k.on, if k.dim { format!("{}, not available yet", k.name) } else { k.name.to_string() }));
    let fill = if k.on {
        t.red
    } else if resp.is_pointer_button_down_on() {
        t.edge
    } else if resp.hovered() {
        t.hover
    } else {
        t.raised
    };
    let ink = if k.on { t.on_red } else if k.dim { t.dim.gamma_multiply(0.45) } else { t.text };
    ui.painter().rect_filled(r, 0.0, fill);
    let s = (r.height().min(r.width()) * 0.72).max(10.0);
    look::paint_icon(ui, k.icon, Rect::from_center_size(r.center(), Vec2::splat(s)), ink);
    if resp.has_focus() {
        ui.painter().rect_stroke(r, 0.0, Stroke::new(2.0_f32, if k.on { t.text } else { t.red }), StrokeKind::Inside);
    }
    let mut tip = k.name.to_string();
    if k.dim {
        tip += " (not available yet)";
    }
    if !k.key.is_empty() {
        tip += &format!("   [{}]", k.key);
    }
    resp.on_hover_text(tip)
}

/// Dragging one of the two pitch tools: whole steps moved so far, accidentals so far, and
/// whether an undo step is already open.
fn drag_tool(app: &mut App, resp: &Response) {
    let id = resp.id.with("drag");
    if resp.drag_started() {
        resp.ctx.data_mut(|d| d.insert_temp(id, (0i32, 0i32)));
    }
    if !resp.dragged() {
        return;
    }
    let (Some(from), Some(now)) = resp.ctx.input(|i| (i.pointer.press_origin(), i.pointer.interact_pos())) else { return };
    let was: (i32, i32) = resp.ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    let by = now - from;
    let to = ((-by.y / 8.0).round() as i32, ((by.x / 22.0).round() as i32).clamp(-4, 4));
    if to != was {
        app.correct(to.0 - was.0, to.1 - was.1, was != (0, 0));
        resp.ctx.data_mut(|d| d.insert_temp(id, to));
    }
}

/// Everything grows with the width.
fn row_height(full: f32) -> f32 {
    (24.0 * full / 160.0).max(20.0)
}
/// The pages side by side. Returns the one that was clicked.
pub fn tabs(ui: &mut Ui, t: &Theme, pages: &[Page], now: usize, keys: &[&str]) -> Option<usize> {
    let full = ui.available_width();
    let row = row_height(full);
    let (bar, _) = ui.allocate_exact_size(vec2(full, row), Sense::hover());
    let w = (full - (pages.len() - 1) as f32 * GAP) / pages.len() as f32;
    let mut hit = None;
    for (i, p) in pages.iter().enumerate() {
        let r = Rect::from_min_size(bar.min + vec2(i as f32 * (w + GAP), 0.0), vec2(w, row));
        if key(ui, t, r, ui.id().with(("page", i)), Sense::click(), Key1 { icon: p.icon, name: p.name, key: keys[i], on: now == i, dim: false }).clicked() {
            hit = Some(i);
        }
    }
    hit
}
/// The keys, five rows of four, where the number pad has them. Returns the one that was clicked
/// and the two places on the right that aren't part of a page.
pub fn keys(ui: &mut Ui, app: &mut App, t: &Theme, page: &Page) -> (Option<Pad>, Rect, Rect) {
    let full = ui.available_width();
    let mut pressed = None;
    let w = (full - 3.0 * GAP) / 4.0;
    let h = w.max(26.0);
    let (area, _) = ui.allocate_exact_size(vec2(full, 5.0 * h + 4.0 * GAP), Sense::hover());
    let place = |c: u8, r: u8, cw: u8, rh: u8| {
        let at = area.min + vec2(c as f32 * (w + GAP), r as f32 * (h + GAP));
        Rect::from_min_size(at, vec2(cw as f32 * (w + GAP) - GAP, rh as f32 * (h + GAP) - GAP))
    };
    let base = ui.id().with("keys");
    let k = Key1 { icon: Icon::Line("cancel"), name: "Stop writing, or clear the selection", key: "Escape", on: false, dim: false };
    if key(ui, t, place(0, 0, 1, 1), base.with("cancel"), Sense::click(), k).clicked() {
        app.run("edit.escape");
    }
    for (i, (pad, label, c, r, cw, rh)) in PLACES.iter().enumerate() {
        let r = place(*c, *r, *cw, *rh);
        let hint = format!("number pad {label}");
        let id = base.with(i);
        let hit = match page.cells[i] {
            Do(cmd) => {
                let c = get(cmd).expect("keypad commands exist");
                key(ui, t, r, id, Sense::click(), Key1 { icon: c.icon, name: c.name, key: &hint, on: app.is_on(cmd), dim: !app.can(cmd) }).clicked()
            }
            Soon(what, icon) => key(ui, t, r, id, Sense::click(), Key1 { icon, name: what, key: &hint, on: false, dim: true }).clicked(),
            Blank => {
                ui.painter().rect_filled(r, 0.0, t.raised.gamma_multiply(0.5));
                false
            }
        };
        if hit {
            pressed = Some(*pad);
        }
    }
    (pressed, place(3, 1, 1, 1), place(3, 2, 1, 1))
}

pub fn show(ui: &mut Ui, app: &mut App, t: &Theme) {
    ui.spacing_mut().item_spacing = vec2(GAP, GAP);
    let full = ui.available_width();
    let row = row_height(full);
    if let Some(i) = tabs(ui, t, &PAGES, app.keypad_page, &["F7", "F8", "F9", "F10", "F11", "F12"]) {
        (app.keypad_page, app.fret_pad) = (i, false);
    }
    ui.add_space(2.0);
    let page = app.keypad_page;
    let (hit, top, low) = keys(ui, app, t, &PAGES[page]);
    if let Some(p) = hit {
        app.press(&PAGES[page], p);
    }
    let base = ui.id().with("tools");
    if page < 2 {
        let k = Key1 { icon: Icon::Line("pitch-tool"), name: "Correct the pitch: drag up or down, left for flat, right for sharp", key: "", on: false, dim: false };
        let r = key(ui, t, top, base.with("pitch"), Sense::click_and_drag(), k);
        if r.clicked() {
            app.say("Hold this button and drag: up or down moves the note, left flattens, right sharpens.");
        }
        drag_tool(app, &r);
        let k = Key1 { icon: Icon::Line("chord-tool"), name: "Add a note a third above; drag to choose another", key: "", on: false, dim: false };
        let r = key(ui, t, low, base.with("chord"), Sense::click_and_drag(), k);
        if r.clicked() || r.drag_started() {
            app.interval(3);
        }
        drag_tool(app, &r);
    } else {
        let k = Key1 { icon: Icon::Line("page-first"), name: "First keypad page", key: "F7", on: false, dim: false };
        if key(ui, t, top, base.with("first"), Sense::click(), k).clicked() {
            app.keypad_page = 0;
        }
        let k = Key1 { icon: Icon::Line("page-next"), name: "Next keypad page", key: "number pad +", on: false, dim: false };
        if key(ui, t, low, base.with("next"), Sense::click(), k).clicked() {
            app.run("pad.next");
        }
    }
    ui.add_space(2.0);

    // Voices.
    let (bar, _) = ui.allocate_exact_size(vec2(full, row), Sense::hover());
    let w = (full - 4.0 * GAP) / 5.0;
    for (i, id) in ["voice.0", "voice.1", "voice.2", "voice.3", ""].into_iter().enumerate() {
        let r = Rect::from_min_size(bar.min + vec2(i as f32 * (w + GAP), 0.0), vec2(w, row));
        let at = ui.id().with(("voice", i));
        if let Some(c) = get(id) {
            if key(ui, t, r, at, Sense::click(), Key1 { icon: c.icon, name: c.name, key: "", on: app.is_on(id), dim: !app.can(id) }).clicked() {
                app.run(c.id);
            }
        } else if key(ui, t, r, at, Sense::click(), Key1 { icon: Icon::Word("All"), name: "All voices at once", key: "", on: false, dim: true }).clicked() {
            app.warn("Putting something in all voices at once isn't possible in VillaWolf yet.");
        }
    }

    // What VillaWolf has beyond the six pages.
    CollapsingHeader::new("Extras").id_salt("extras").show_unindented(ui, |ui| {
        grid(ui, app, t, 4, 30.0, &["tup.3", "art.10", "art.11", "art.12", "art.13", "art.14", "art.17", "span.0"]);
        grid(ui, app, t, 4, 30.0, &["dyn.pp", "dyn.p", "dyn.mp", "dyn.mf", "dyn.f", "dyn.ff", "span.1", "span.2"]);
        ui.label(RichText::new("With the caret on tablature, the digits above the letters write frets. The number pad sets the note value.").font(narrow(13.0)).color(t.dim));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_key_has_a_command() {
        for p in &PAGES {
            for c in &p.cells {
                if let Do(id) = c {
                    assert!(get(id).is_some(), "{}: no command {id}", p.name);
                }
            }
        }
    }
    /// The first page, read off the picture of Sibelius: 7 8 9, 4 5 6, 1 2 3, 0 . Enter.
    #[test]
    fn first_page_matches_the_number_pad() {
        let want = [(Pad::K7, "acc.0"), (Pad::K8, "acc.1"), (Pad::K9, "acc.-1"), (Pad::K4, "dur.2"), (Pad::K5, "dur.1"), (Pad::K6, "dur.0"), (Pad::K1, "dur.5"), (Pad::K2, "dur.4"), (Pad::K3, "dur.3"), (Pad::K0, "write.rest"), (Pad::Decimal, "dur.dot"), (Pad::Enter, "note.tie"), (Pad::Divide, "art.2"), (Pad::Multiply, "art.0"), (Pad::Subtract, "art.1")];
        want.iter().for_each(|(p, id)| assert_eq!(cell(&PAGES[0], *p), Do(id), "{p:?}"));
    }
    #[test]
    fn number_pad_is_told_from_the_top_row() {
        assert_eq!(pressed(Key::Num4, Some(Key::Num4)), None);
        assert_eq!(pressed(Key::Num4, Some(Key::F24)), Some(Pad::K4));
        assert_eq!(pressed(Key::ArrowLeft, Some(Key::F24)), Some(Pad::K4), "Num Lock is off");
        assert_eq!(pressed(Key::ArrowLeft, Some(Key::ArrowLeft)), None);
        assert_eq!(pressed(Key::F24, Some(Key::F24)), None);
        assert_eq!(pressed(Key::F31, Some(Key::F31)), Some(Pad::Multiply));
        assert_eq!(pressed(Key::Enter, Some(Key::Enter)), None);
    }
    /// Clicks and drags on the drawn keypad, found by where the number pad has its keys.
    #[test]
    fn buttons_answer_the_mouse() {
        let mut a = App::new(crate::app::Prefs::default(), true);
        a.open_score(crate::sample::sample(), None, true);
        a.start_input();
        a.run("dur.0");
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let frame = |a: &mut App, events: Vec<Event>| {
            let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(160.0, 500.0))), events, ..Default::default() };
            let _ = ctx.run(raw, |ctx| {
                CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| show(ui, a, &Theme::NIGHT));
            });
        };
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        // Centre of a key, by column and row.
        let at = |c: f32, r: f32| pos2(19.0 + 40.75 * c, 51.0 + 40.75 * r);
        let click = |a: &mut App, p: Pos2, to: Pos2| {
            frame(a, vec![Event::PointerMoved(p)]);
            frame(a, vec![button(p, true)]);
            if to != p {
                frame(a, vec![Event::PointerMoved(p + (to - p) / 2.0)]);
                frame(a, vec![Event::PointerMoved(to)]);
            }
            frame(a, vec![button(to, false)]);
            frame(a, vec![]);
        };
        click(&mut a, at(0.0, 2.0), at(0.0, 2.0));
        assert!(a.is_on("dur.2"), "4 is a quarter note");
        click(&mut a, at(2.0, 3.0), at(2.0, 3.0));
        assert!(a.is_on("dur.3"), "3 is an eighth note");
        a.run("note.0");
        let last = |a: &App| {
            let p = a.prev_event().unwrap();
            a.s().find_event(p.0, p.1, p.2, p.3).unwrap().1.notes.iter().map(|n| n.pitch.diatonic()).collect::<Vec<_>>()
        };
        let was = last(&a);
        click(&mut a, at(3.0, 1.0), at(3.0, 1.0) - vec2(0.0, 16.0));
        assert_eq!(last(&a), [was[0] + 2], "dragging the pitch tool up two steps");
        click(&mut a, at(3.0, 2.0), at(3.0, 2.0));
        assert_eq!(last(&a), [was[0] + 2, was[0] + 4], "the chord tool adds a third");
        let n = a.s().note_count();
        a.run("pad.2");
        click(&mut a, at(3.0, 0.0), at(3.0, 0.0));
        assert!(a.toasts.iter().any(|t| t.bad) && a.s().note_count() == n, "a faded button says why");
    }
    /// The whole way: lift out of the dock in one drag, move, resize, dock again.
    #[test]
    fn floats_moves_resizes_and_docks() {
        let mut a = App::new(crate::app::Prefs { right: vec![], ..Default::default() }, true);
        a.open_score(crate::sample::sample(), None, true);
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let spot = |id: &str| ctx.read_response(crate::float::id(crate::app::Pane::Keypad, id)).map(|r| r.rect);
        let frame = |a: &mut App, events: Vec<Event>| {
            let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 800.0))), events, ..Default::default() };
            let _ = ctx.run(raw, |ctx| {
                let floating = crate::float::open(a);
                crate::panes::side(ctx, a, &Theme::NIGHT, true);
                crate::panes::side(ctx, a, &Theme::NIGHT, false);
                CentralPanel::default().show(ctx, |_| {});
                for p in floating {
                    crate::float::show(ctx, a, &Theme::NIGHT, p, ctx.screen_rect());
                }
            });
        };
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        let drag = |a: &mut App, from: Pos2, by: Vec2| {
            frame(a, vec![Event::PointerMoved(from)]);
            frame(a, vec![button(from, true)]);
            for i in 1..=8 {
                frame(a, vec![Event::PointerMoved(from + by * i as f32 / 8.0)]);
            }
            frame(a, vec![button(from + by, false)]);
            frame(a, vec![]);
            frame(a, vec![]);
        };
        (0..3).for_each(|_| frame(&mut a, vec![]));
        // The dock itself still takes a new width, both ways.
        let wide = || egui::containers::panel::PanelState::load(&ctx, egui::Id::new("left")).unwrap().rect.width();
        assert_eq!(wide(), 178.0);
        drag(&mut a, pos2(178.0, 400.0), vec2(100.0, 0.0));
        assert!((wide() - 278.0).abs() < 2.0, "wider: {}", wide());
        drag(&mut a, pos2(278.0, 400.0), vec2(-90.0, 0.0));
        assert!((wide() - 188.0).abs() < 2.0, "narrower: {}", wide());

        let from = spot("title").unwrap().center();
        drag(&mut a, from, vec2(400.0, 200.0));
        assert!(a.prefs.float.on && a.prefs.left.is_empty());
        let one = spot("title").unwrap();
        assert!(one.contains(from + vec2(400.0, 200.0)), "it follows the pointer in one go: {from:?} {one:?}");
        drag(&mut a, one.center(), vec2(-150.0, -60.0));
        let two = spot("title").unwrap();
        assert!((two.min - one.min - vec2(-150.0, -60.0)).length() < 8.0, "{one:?} {two:?}");
        let w = a.prefs.float.w;
        let size = spot("size").unwrap();
        drag(&mut a, size.center(), vec2(120.0, 0.0));
        assert!((a.prefs.float.w - w - 120.0).abs() < 10.0, "{w} {}", a.prefs.float.w);
        assert!(spot("size").unwrap().bottom() > size.bottom() + 80.0, "the keys grow too");
        assert_eq!(spot("title").unwrap().min, two.min, "the corner stays");
        // Off the edge it stays in sight.
        drag(&mut a, two.center(), vec2(2000.0, 0.0));
        assert!(spot("size").unwrap().right() <= 1000.0);
        a.run("pane.keypad");
        assert!(!a.is_on("pane.keypad"));
        a.run("pane.keypad");
        assert!(a.is_on("pane.keypad") && a.prefs.float.on);
        a.run("pane.float");
        assert!(a.prefs.left == [crate::app::Pane::Keypad] && a.is_on("pane.keypad"));
        // On the right, above the inspector, it can be made wider and narrower as well.
        a.prefs.left.clear();
        a.prefs.right = vec![crate::app::Pane::Keypad, crate::app::Pane::Inspector];
        (0..3).for_each(|_| frame(&mut a, vec![]));
        let wide = || egui::containers::panel::PanelState::load(&ctx, egui::Id::new("right")).unwrap().rect.width();
        let now = wide();
        drag(&mut a, pos2(1000.0 - now, 700.0), vec2(-100.0, 0.0));
        assert!((wide() - now - 100.0).abs() < 2.0, "{now} {}", wide());
        drag(&mut a, pos2(1000.0 - wide(), 700.0), vec2(120.0, 0.0));
        assert!((wide() - now + 20.0).abs() < 2.0, "{now} {}", wide());
    }
    /// The inspector goes the same way; it also takes a height, and the side gets narrow and wide.
    #[test]
    fn inspector_floats_and_the_side_resizes() {
        use crate::app::Pane;
        let mut a = App::new(crate::app::Prefs { left: vec![], ..Default::default() }, true);
        a.open_score(crate::sample::sample(), None, true);
        let x = {
            let s = a.s();
            (0..s.bars.len()).flat_map(|b| s.cell(0, b).voices[0].iter().map(move |e| (b, e.clone()))).find(|x| !x.1.is_rest()).map(|(b, e)| crate::draw::Elem::Note { staff: 0, bar: b, voice: 0, ev: e.id, n: 0 }).unwrap()
        };
        a.sel = crate::app::Sel::Items(vec![x]);
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let spot = |id: &str| ctx.read_response(crate::float::id(Pane::Inspector, id)).map(|r| r.rect).unwrap();
        let frame = |a: &mut App, events: Vec<Event>| {
            let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))), events, ..Default::default() };
            let _ = ctx.run(raw, |ctx| {
                let floating = crate::float::open(a);
                crate::panes::side(ctx, a, &Theme::NIGHT, true);
                crate::panes::side(ctx, a, &Theme::NIGHT, false);
                CentralPanel::default().show(ctx, |_| {});
                for p in floating {
                    crate::float::show(ctx, a, &Theme::NIGHT, p, ctx.screen_rect());
                }
            });
        };
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        let drag = |a: &mut App, from: Pos2, by: Vec2| {
            frame(a, vec![Event::PointerMoved(from)]);
            frame(a, vec![button(from, true)]);
            (1..=8).for_each(|i| frame(a, vec![Event::PointerMoved(from + by * i as f32 / 8.0)]));
            frame(a, vec![button(from + by, false)]);
            (0..2).for_each(|_| frame(a, vec![]));
        };
        let wide = || egui::containers::panel::PanelState::load(&ctx, egui::Id::new("right")).unwrap().rect.width();
        (0..3).for_each(|_| frame(&mut a, vec![]));
        // A selected note's rows no longer hold the side open.
        for p in Pane::ALL {
            a.prefs.right = vec![p.0];
            (0..3).for_each(|_| frame(&mut a, vec![]));
            let w = wide();
            drag(&mut a, pos2(1200.0 - w, 700.0), vec2(w - 20.0, 0.0));
            assert!((wide() - if matches!(p.0, Pane::Keypad | Pane::Fretted) { 140.0 } else { 170.0 }).abs() < 2.0, "{} narrow: {}", p.1, wide());
            assert!((a.prefs.right_w - wide()).abs() < 0.1, "the width is kept");
        }
        a.prefs.right = vec![Pane::Keypad, Pane::Inspector];
        (0..3).for_each(|_| frame(&mut a, vec![]));
        drag(&mut a, pos2(1200.0 - wide(), 700.0), vec2(-400.0, 0.0));
        assert!((wide() - 570.0).abs() < 2.0, "wide: {}", wide());

        let from = spot("title").center();
        drag(&mut a, from, vec2(-500.0, -200.0));
        assert!(a.prefs.right == [Pane::Keypad] && a.is_on("pane.floatinsp") && !a.prefs.float.on);
        assert!(spot("title").contains(from + vec2(-500.0, -200.0)));
        let (w, size, top) = (a.prefs.float_inspector.w, spot("size"), spot("title").min);
        drag(&mut a, size.center(), vec2(-150.0, 0.0));
        assert!((a.prefs.float_inspector.w - w + 150.0).abs() < 10.0 && a.prefs.float_inspector.h == 0.0);
        let size = spot("size");
        drag(&mut a, size.center(), vec2(0.0, -90.0));
        assert!((spot("size").bottom() - size.bottom() + 90.0).abs() < 10.0, "lower: {size:?} {:?}", spot("size"));
        drag(&mut a, spot("size").center(), vec2(0.0, 190.0));
        assert!((spot("size").bottom() - size.bottom() - 100.0).abs() < 12.0, "higher: {size:?} {:?}", spot("size"));
        assert_eq!(spot("title").min, top);
        a.run("pane.inspector");
        assert!(!a.is_on("pane.inspector"));
        a.run("pane.inspector");
        a.run("pane.floatinsp");
        assert!(a.prefs.right == [Pane::Keypad, Pane::Inspector] && a.is_on("pane.inspector"));
    }
}
