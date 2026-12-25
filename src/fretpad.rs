//! The fretted instruments panel: pages of keys laid out like the number pad, as on the keypad,
//! for guitar, bass and ukulele. Either of the two can have the number pad.

use crate::app::App;
use crate::keypad::{self, key, Cell::*, Key1, Page, GAP};
use crate::look::{narrow, Icon, Theme};
use eframe::egui::*;

#[rustfmt::skip]
pub const PAGES: [Page; 3] = [
    Page { name: "Techniques", icon: Icon::Word("H P"), cells: [
        Do("gtr.bend.1"), Do("gtr.bend.2"), Do("gtr.slide"),
        Do("span.13"), Do("span.14"), Do("art.8"),
        Do("head.1"), Do("head.paren"), Do("art.17"),
        Do("mark.arpeggio"), Do("mark.arpup"), Do("mark.arpdown"),
        Blank, Blank, Do("note.tie"),
    ] },
    Page { name: "Fingering and chords", icon: Icon::Music('\u{E856}'), cells: [
        Do("type.diagram"), Do("type.finger"), Blank,
        Blank, Blank, Blank,
        Blank, Blank, Blank,
        Blank, Blank, Blank,
        Blank, Blank, Blank,
    ] },
    Page { name: "Staves", icon: Icon::Word("TAB"), cells: [
        Do("gtr.view.both"), Do("gtr.view.tab"), Do("gtr.view.notation"),
        Do("gtr.tuning"), Blank, Blank,
        Blank, Blank, Blank,
        Blank, Blank, Blank,
        Blank, Blank, Blank,
    ] },
];
pub const KEYS: [&str; 6] = ["Shift+F7", "Shift+F8", "Shift+F9", "Shift+F10", "Shift+F11", "Shift+F12"];

impl App {
    /// The number pad plays the fretted instruments panel: it was given the pad and is in sight.
    pub fn fret_pad(&self) -> bool {
        self.fret_pad && self.is_on("pane.fretted")
    }
    /// Turn to a page of the panel, which takes the number pad; opens the panel when it is hidden.
    pub fn fret_page(&mut self, n: usize) {
        self.fretted_page = n.min(PAGES.len() - 1);
        self.fret_pad = true;
        if !self.is_on("pane.fretted") {
            self.run("pane.fretted");
        }
    }
    pub fn next_fret_page(&mut self) {
        self.fret_page((self.fretted_page + 1) % PAGES.len());
    }
}

pub fn show(ui: &mut Ui, app: &mut App, t: &Theme) {
    ui.spacing_mut().item_spacing = vec2(GAP, GAP);
    let full = ui.available_width();
    if let Some(i) = keypad::tabs(ui, t, &PAGES, app.fretted_page, &KEYS) {
        app.fret_page(i);
    }
    ui.add_space(2.0);
    let (hit, top, low) = keypad::keys(ui, app, t, &PAGES[app.fretted_page]);
    if let Some(p) = hit {
        app.fret_pad = true;
        app.press(&PAGES[app.fretted_page], p);
    }
    for (r, id) in [(top, "gtr.string.up"), (low, "gtr.string.down")] {
        let c = crate::commands::get(id).expect("a command");
        let k = crate::commands::keys_of(&app.prefs, c).into_iter().next().unwrap_or_default();
        if key(ui, t, r, ui.id().with(id), Sense::click(), Key1 { icon: c.icon, name: c.name, key: &k, on: false, dim: !app.can(id) }).clicked() {
            app.run(c.id);
        }
    }
    ui.add_space(2.0);
    let (r, _) = ui.allocate_exact_size(vec2(full, 22.0), Sense::hover());
    let here = app.fret_pad();
    let words = if here { "Number pad: this panel" } else { "Number pad: keypad" };
    let resp = ui.interact(r, ui.id().with("who"), Sense::click()).on_hover_text("Click to give the number pad to the other one. Shift+F7 gives it to this panel, F7 to the keypad.");
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, here, words));
    ui.painter().rect_filled(r, 0.0, if resp.hovered() { t.hover } else { t.raised });
    ui.painter().text(r.center(), Align2::CENTER_CENTER, words, narrow(13.0), if here { t.text } else { t.dim });
    if resp.clicked() {
        app.fret_pad = !here;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{Pane, Prefs};
    use crate::keypad::{Cell, Pad};
    #[test]
    fn the_number_pad_goes_where_it_was_sent() {
        for p in &PAGES {
            for c in &p.cells {
                if let Cell::Do(id) = c {
                    assert!(crate::commands::get(id).is_some(), "{id}");
                }
            }
        }
        let mut a = App::new(Prefs::default(), true);
        a.open_score(crate::sample::sample(), None, true);
        assert!(!a.fret_pad());
        a.run("fpad.0");
        assert!(a.fret_pad() && a.is_on("pane.fretted"));
        let page = a.keypad_page;
        a.pad(Pad::Add);
        assert_eq!((a.fretted_page, a.keypad_page), (1, page), "+ turns the page of the one that has the pad");
        a.run("pad.1");
        assert_eq!((a.fret_pad(), a.keypad_page), (false, 1));
        a.run("fpad.0");
        a.run("pane.fretted");
        assert!(!a.fret_pad(), "a hidden panel can't keep the pad");
        assert!(a.prefs.left.contains(&Pane::Keypad));
    }
}
