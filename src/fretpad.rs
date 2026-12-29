//! The fretted instruments panel: pages of keys laid out like the number pad, as on the keypad,
//! for guitar, bass and ukulele. Either of the two can have the number pad.

use crate::app::App;
use crate::keypad::{self, key, Cell::*, Key1, Page, GAP};
use crate::look::{narrow, Icon, Theme};
use eframe::egui::*;

#[rustfmt::skip]
pub const PAGES: [Page; 6] = [
    Page { name: "Left hand: bends, slides, slurs", icon: Icon::Line("bend-rel"), cells: [
        Do("gtr.hopo"), Do("gtr.slide"), Do("gtr.slide.legato"),
        Do("gtr.bend.release"), Do("gtr.bend.pre"), Do("gtr.bend.prerel"),
        Do("gtr.bend.1"), Do("gtr.bend.2"), Do("gtr.bend.3"),
        Do("gtr.slide.finger"), Do("gtr.slide.in"), Do("gtr.slide.out"),
        Do("gtr.vib.1"), Do("gtr.vib.2"), Do("gtr.curve"),
    ] },
    Page { name: "Right hand: striking and damping", icon: Icon::Word("P.M."), cells: [
        Do("span.13"), Do("span.14"), Do("gtr.ring"),
        Do("gtr.tap"), Do("gtr.slap"), Do("gtr.pop"),
        Do("gtr.brush.up"), Do("gtr.brush.down"), Do("gtr.rasg"),
        Do("head.ghost"), Do("head.paren"), Do("art.8"),
        Do("art.24"), Do("art.17"), Do("art.23"),
    ] },
    Page { name: "Harmonics, whammy bar, effects", icon: Icon::Word("N.H."), cells: [
        Do("gtr.harm.nat"), Do("gtr.harm.pinch"), Do("gtr.harm.tap"),
        Do("gtr.harm.12"), Do("gtr.harm.7"), Do("gtr.harm.5"),
        Do("gtr.bar.dip"), Do("gtr.bar.dive"), Do("gtr.bar.up"),
        Do("gtr.fade.in"), Do("gtr.fade.out"), Do("gtr.fade.swell"),
        Do("gtr.wah.open"), Do("gtr.wah.closed"), Do("gtr.scrape"),
    ] },
    Page { name: "Sound and words", icon: Icon::Word("ord."), cells: [
        Do("mark.arpeggio"), Do("mark.arpup"), Do("mark.arpdown"),
        Do("gtr.say.pont"), Do("gtr.say.tasto"), Do("gtr.say.flaut"),
        Do("gtr.say.pizz"), Do("gtr.say.tambora"), Do("gtr.say.tamburo"),
        Do("art.22"), Do("gtr.say.secco"), Do("gtr.say.gliss"),
        Do("gtr.say.ord"), Blank, Do("note.tie"),
    ] },
    Page { name: "Fingering", icon: Icon::Word("p i m"), cells: [
        Do("gtr.barre"), Do("gtr.barre.half"), Do("gtr.pos"),
        Do("gtr.rh.0"), Do("gtr.rh.1"), Do("gtr.rh.2"),
        Do("gtr.lh.4"), Do("gtr.rh.3"), Do("gtr.rh.4"),
        Do("gtr.lh.1"), Do("gtr.lh.2"), Do("gtr.lh.3"),
        Do("gtr.lh.0"), Do("gtr.circled"), Do("gtr.guide"),
    ] },
    Page { name: "Staves and chords", icon: Icon::Word("TAB"), cells: [
        Do("gtr.view.both"), Do("gtr.view.tab"), Do("gtr.view.notation"),
        Do("gtr.tuning"), Do("type.diagram"), Blank,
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
