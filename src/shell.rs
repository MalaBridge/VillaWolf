//! The window: top bar, ribbon, docks, tabs, status line, command search, welcome poster,
//! messages, and the keyboard.

use crate::app::*;
use crate::canvas::{canvas_id, Canvas};
use crate::commands::{self, Ask, TABS};
use crate::dialogs::{self, Form};
use crate::draw::Elem;
use crate::files;
use crate::float;
use crate::keypad;
use crate::look::{self, bold, chip, mono, narrow, poster, Chip, Icon, Theme};
use crate::model::*;
use crate::panes::{self, button};
use crate::selftest::SelfTest;
use eframe::egui::{self, Event, Id, *};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

/// What was on screen in the last frame, for the self-test.
#[derive(Default, Clone)]
pub struct Seen {
    pub ribbon: usize,
    pub status: String,
    pub canvas: bool,
    pub docks: usize,
    pub found: Vec<&'static str>,
}
/// Take a picture of the window and leave.
pub struct Shot {
    pub path: PathBuf,
    pub frames: u32,
    pub asked: bool,
    /// Commands to run first, for looking at particular states.
    pub steps: Vec<String>,
}

pub struct Shell {
    pub app: App,
    pub canvas: Canvas,
    /// The groups didn't fit last time, so the ribbon has a scroll bar.
    ribbon_scrolls: bool,
    pub form: Form,
    pub seen: Seen,
    pub shot: Option<Shot>,
    pub test: Option<SelfTest>,
    looks: Option<(bool, f32)>,
    keymap: HashMap<String, &'static str>,
    keymap_for: Option<BTreeMap<String, String>>,
    /// First control of each region, for F6.
    areas: Vec<Id>,
    area: usize,
    tour: usize,
    title: String,
    saw_context: bool,
}

type Groups = &'static [(&'static str, &'static [&'static str])];
const ON_NOTE: Groups = &[
    ("Pitch", &["pitch.up", "pitch.down", "pitch.oct.up", "pitch.oct.down", "acc.-1", "acc.0", "acc.1", "acc.q-1", "acc.q1", "pitch.respell"]),
    ("Value", &["dur.1", "dur.2", "dur.3", "dur.4", "dur.dot", "tup.3", "note.tie", "write.rest"]),
    ("Articulation", &["art.0", "art.1", "art.2", "art.3", "art.5", "art.10", "span.0", "mark.arpeggio"]),
    ("Appearance", &["stem.flip", "note.cue", "acc.paren", "acc.hide", "note.hide", "page.reset"]),
    ("Notehead", &["head.0", "head.1", "head.2", "head.3", "head.4", "head.5"]),
    ("Words", &["type.lyric.0", "type.chord", "type.finger", "type.expression"]),
];
const ON_GUITAR: Groups = &[
    ("Techniques", &["pane.fretted"]),
    ("String", &["gtr.string.up", "gtr.string.down", "gtr.ring"]),
    ("Value", &["dur.1", "dur.2", "dur.3", "dur.4", "dur.dot", "tup.3", "note.tie", "write.rest"]),
    ("Appearance", &["stem.flip", "head.1", "head.2", "note.hide"]),
];
const ON_DRUMS: Groups = &[
    ("Drums", &["drum.hat", "drum.open", "drum.groove"]),
    ("Value", &["dur.1", "dur.2", "dur.3", "dur.4", "dur.dot", "tup.3", "note.tie", "write.rest"]),
    ("Pitch", &["pitch.up", "pitch.down"]),
    ("Notehead", &["head.0", "head.1", "head.2", "head.4", "head.5", "head.paren"]),
    ("Articulation", &["art.0", "art.1", "art.2", "art.3", "trem.3"]),
    ("Appearance", &["stem.flip", "note.cue", "note.hide", "page.reset"]),
];
const ON_DRUM_CARET: Groups = &[
    ("Drums", &["drum.hat", "drum.open", "drum.groove"]),
    ("Next note", &["dur.0", "dur.1", "dur.2", "dur.3", "dur.4", "dur.5", "dur.dot", "write.rest"]),
    ("Groups", &["tup.3", "tup.5", "tup.6", "tup.other", "grace.1", "grace.2"]),
    ("Voice", &["voice.0", "voice.1", "voice.2", "voice.3"]),
    ("With every note", &["art.0", "art.1", "art.2", "art.3"]),
    ("Notehead", &["head.0", "head.1", "head.2", "head.4", "head.5", "head.paren"]),
    ("Done", &["write.toggle"]),
];
const ON_BARS: Groups = &[
    ("Passage", &["edit.copy", "edit.paste", "edit.repeat", "edit.delete", "pitch.transpose", "play.loop"]),
    ("Bars", &["bars.insert", "bars.delete", "bar.time", "bar.key"]),
    ("Layout", &["page.makesystem", "page.makepage", "page.four", "page.system", "page.page", "page.wider", "page.narrower", "page.reset", "align.row", "align.column"]),
    ("Arrange", &["arr.explode", "arr.reduce", "arr.double", "arr.halve", "arr.retro", "arr.invert"]),
    ("More staves", &["players.ossia", "players.change"]),
];
const ON_MARK: Groups = &[("This mark", &["edit.delete", "stem.flip", "page.reset"]), ("Align", &["align.row", "align.column"])];
const ON_CARET: Groups = &[
    ("Next note", &["dur.0", "dur.1", "dur.2", "dur.3", "dur.4", "dur.5", "dur.dot", "write.rest"]),
    ("Accidental", &["acc.-2", "acc.-1", "acc.0", "acc.1", "acc.2", "acc.q-1", "acc.q1", "note.tie"]),
    ("Groups", &["tup.3", "tup.5", "tup.6", "tup.other", "grace.1", "grace.2"]),
    ("Voice", &["voice.0", "voice.1", "voice.2", "voice.3"]),
    ("With every note", &["art.0", "art.1", "art.2", "art.3"]),
    ("Notehead", &["head.0", "head.1", "head.2", "head.3"]),
    ("Done", &["write.toggle"]),
];

/// The spelling of a pressed key. Shift, Alt and AltGr turn a digit into another sign, a
/// different one in every country, so digits go by their place on the keyboard.
fn key_name(key: Key, physical: Option<Key>, m: Modifiers) -> String {
    let row = physical.filter(|k| (m.shift || m.alt) && k.name().len() == 1 && k.name().parse::<u8>().is_ok());
    commands::spell(m, row.unwrap_or(key))
}
/// Cut, copy and paste arrive under their own names, whatever else was held down.
fn clip_name(m: Modifiers, key: Key) -> String {
    commands::spell(if m.ctrl || m.command { m } else { Modifiers::CTRL }, key)
}

const TOUR: [(&str, &str); 5] = [
    ("This is a real score", "“Night March” is yours to take apart. Click any note, then try the up and down keys. Undo is Ctrl+Z."),
    ("Write something", "Press N. Pick a value on the number pad, 4 for a quarter note, then type letters: C D E F. Escape stops."),
    ("Find any command", "The comma key opens the command search. Type what you want in plain words, such as “triplet” or “pdf”."),
    ("Listen", "Space plays from where you are. The Sound workspace has the mixer, loop and metronome."),
    ("Start your own", "File, New score has starting points from piano to orchestra. Help is on F1. That's all you need."),
];

impl Shell {
    pub fn new(cc: &eframe::CreationContext, app: App, shot: Option<Shot>, test: Option<SelfTest>) -> Shell {
        look::install_fonts(&cc.egui_ctx);
        cc.egui_ctx.options_mut(|o| {
            o.zoom_with_keyboard = false;
            // On a small page one staff line is only a few points away; the usual 6 would swallow the drag.
            o.input_options.max_click_dist = 3.0;
        });
        let mut app = app;
        if !app.prefs.midi_port.is_empty() {
            let p = app.prefs.midi_port.clone();
            if app.midi_in.ports.contains(&p) {
                app.midi_in.connect(&p, Some(cc.egui_ctx.clone()));
            }
        }
        if let Some(s) = &app.session {
            let o = s.orphans();
            if !o.is_empty() {
                app.dialog = Some(Dialog::Recover(o));
            }
        }
        Shell { app, canvas: Canvas::new(), ribbon_scrolls: false, form: Form::default(), seen: Seen::default(), shot, test, looks: None, keymap: HashMap::new(), keymap_for: None, areas: vec![], area: 0, tour: 0, title: String::new(), saw_context: false }
    }
    pub fn theme(&self) -> Theme {
        if self.app.prefs.dark { Theme::NIGHT } else { Theme::DAY }
    }
    pub fn run(&mut self, ctx: &Context, id: &str) {
        let Some(c) = commands::get(id) else { return };
        if matches!(c.id, "edit.copy" | "edit.cut") {
            // Something must be on the system clipboard, or Ctrl+V sends nothing back.
            ctx.copy_text("VillaWolf music".into());
        }
        match self.app.run(c.id) {
            Some(Ask::NextArea) => {
                if !self.areas.is_empty() {
                    let now = ctx.memory(|m| m.focused());
                    let at = self.areas.iter().position(|a| Some(*a) == now).unwrap_or(self.area);
                    self.area = (at + 1) % self.areas.len();
                    ctx.memory_mut(|m| m.request_focus(self.areas[self.area]));
                }
            }
            Some(a) => self.canvas.act(a),
            None => {}
        }
    }
    fn context(&self) -> Option<(&'static str, Groups)> {
        let a = &self.app;
        let s = a.score.as_ref()?;
        if a.caret.is_some() {
            let c = self.app.caret.filter(|c| self.app.score.as_ref().is_some_and(|s| s.staves[c.staff].kind == StaffKind::Percussion));
            return Some(("WRITING", if c.is_some() { ON_DRUM_CARET } else { ON_CARET }));
        }
        match &a.sel {
            Sel::None => None,
            Sel::Range(_) => Some(("BARS", ON_BARS)),
            Sel::Items(v) => match v[0] {
                Elem::Note { staff, .. } | Elem::Rest { staff, .. } if s.staves[staff].kind == StaffKind::Tab => Some(("GUITAR", ON_GUITAR)),
                Elem::Note { staff, .. } | Elem::Rest { staff, .. } if s.staves[staff].kind == StaffKind::Percussion => Some(("DRUMS", ON_DRUMS)),
                Elem::Note { .. } | Elem::Rest { .. } => Some(("NOTE", ON_NOTE)),
                Elem::Mark { .. } | Elem::Span { .. } | Elem::Tempo { .. } | Elem::Rehearsal { .. } | Elem::Lyric { .. } | Elem::Extra { .. } | Elem::Jump { .. } | Elem::Number { .. } | Elem::Change { .. } | Elem::Tuning { .. } | Elem::Meta(_) | Elem::Name { .. } => Some(("MARK", ON_MARK)),
                _ => Some(("BARS", ON_BARS)),
            },
        }
    }

    // ------------------------------------------------------------ keyboard

    fn keys(&mut self, ctx: &Context) {
        if self.keymap_for.as_ref() != Some(&self.app.prefs.keys) {
            self.keymap = commands::keymap(&self.app.prefs);
            self.keymap_for = Some(self.app.prefs.keys.clone());
        }
        let (events, held) = ctx.input(|i| (i.events.clone(), i.modifiers));
        if self.form.catching.is_some() && self.app.dialog.is_some() {
            for e in &events {
                match e {
                    // Stand-ins for number-pad keys can't be shortcuts.
                    Event::Key { key: Key::F25 | Key::F31, .. } => continue,
                    Event::Key { key, physical_key, pressed: true, modifiers, .. } => dialogs::caught(&mut self.app, &mut self.form, (*key != Key::Escape).then(|| key_name(*key, *physical_key, *modifiers))),
                    Event::Copy => dialogs::caught(&mut self.app, &mut self.form, Some(clip_name(held, Key::C))),
                    Event::Cut => dialogs::caught(&mut self.app, &mut self.form, Some(clip_name(held, Key::X))),
                    Event::Paste(_) => dialogs::caught(&mut self.app, &mut self.form, Some(clip_name(held, Key::V))),
                    _ => continue,
                }
                break;
            }
            ctx.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Key { .. } | Event::Text(_))));
            return;
        }
        if self.app.dialog.is_some() || self.app.palette.is_some() || self.app.typing.is_some() || ctx.memory(|m| m.any_popup_open()) {
            return;
        }
        let focus = ctx.memory(|m| m.focused());
        let on_canvas = focus.is_none() || focus == Some(canvas_id());
        if !on_canvas && focus.map_or(false, |f| text_edit::TextEditState::load(ctx, f).is_some()) {
            return;
        }
        let mut done = false;
        for e in events {
            let name = match &e {
                Event::Key { key, physical_key, pressed: true, modifiers, repeat } => {
                    // The number pad is the keypad, key for key. Ctrl and Alt keep their own meaning.
                    if let (Some(p), true) = (keypad::pressed(*key, *physical_key), modifiers.is_none()) {
                        if !repeat {
                            self.app.pad(p);
                        }
                        done = true;
                        continue;
                    }
                    // Digits are frets while the caret stands on tablature.
                    let tab = self.app.caret.map_or(false, |c| self.app.s().staves[c.staff].kind == StaffKind::Tab);
                    let digit = key.name().parse::<u8>().ok().filter(|_| key.name().len() == 1);
                    if let (true, Some(d), true) = (tab, digit, modifiers.is_none()) {
                        self.app.fret(d);
                        done = true;
                        continue;
                    }
                    if let (Some(d), true, true) = (digit, modifiers.is_none() && self.app.score.is_some(), self.app.tab_note().is_some()) {
                        self.app.refret(d);
                        done = true;
                        continue;
                    }
                    if *key == Key::Tab {
                        continue;
                    }
                    if !on_canvas {
                        let own = matches!(key, Key::Space | Key::Enter | Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight);
                        if own {
                            continue;
                        }
                        if *key == Key::Escape {
                            ctx.memory_mut(|m| m.request_focus(canvas_id()));
                            done = true;
                            continue;
                        }
                    }
                    key_name(*key, *physical_key, *modifiers)
                }
                Event::Copy => clip_name(held, Key::C),
                Event::Cut => clip_name(held, Key::X),
                Event::Paste(_) => clip_name(held, Key::V),
                _ => continue,
            };
            if let Some(id) = self.keymap.get(&name).copied() {
                self.run(ctx, id);
                done = true;
                if self.app.typing.is_some() || self.app.palette.is_some() || self.app.dialog.is_some() {
                    break;
                }
            }
        }
        if done {
            // The letter that opened a text field shouldn't also land in it.
            ctx.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Text(_) | Event::Key { .. } | Event::Copy | Event::Cut | Event::Paste(_))));
        }
    }

    // ------------------------------------------------------------ bars

    fn top_bar(&mut self, ctx: &Context, t: &Theme) {
        TopBottomPanel::top("top").exact_height(38.0).frame(Frame::new().fill(t.ground).inner_margin(Margin::symmetric(8, 0))).show_separator_line(false).show(ctx, |ui| {
            let wide = ui.available_width() > 1180.0;
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let (r, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
                look::paint_wolf(ui, r, t.text, t.red);
                if wide {
                    ui.add_space(3.0);
                    ui.label(RichText::new("VILLAWOLF").font(poster(17.0)).color(t.text));
                }
                ui.add_space(6.0);
                ui.menu_button(RichText::new("File").font(bold(15.0)), |ui| {
                    ui.set_min_width(230.0);
                    for id in ["file.new", "file.open", "file.sample", "file.save", "file.saveas", "file.export", "file.backups", "app.prefs", "app.keys", "file.close", "file.quit"] {
                        let c = commands::get(id).unwrap();
                        let key = commands::keys_of(&self.app.prefs, c).into_iter().next().unwrap_or_default();
                        if ui.add_enabled(self.app.can(id), Button::new(c.name).shortcut_text(key).frame(false)).clicked() {
                            ui.close_menu();
                            self.run(ctx, id);
                        }
                        if matches!(id, "file.sample" | "file.saveas" | "file.backups") {
                            ui.separator();
                        }
                    }
                    if !self.app.prefs.recent.is_empty() {
                        ui.separator();
                        for p in self.app.prefs.recent.clone() {
                            let n = p.file_name().and_then(|x| x.to_str()).unwrap_or("?").to_string();
                            if ui.add(Button::new(n).frame(false)).clicked() {
                                ui.close_menu();
                                self.open_recent(p);
                            }
                        }
                    }
                });
                ui.add_space(4.0);
                let cx = self.context();
                let tight = ctx.screen_rect().width() < 940.0;
                let pad = if tight { 4.5 } else { 8.0 };
                let names = TABS.iter().map(|x| x.0).chain(cx.map(|c| c.0));
                for (i, n) in names.enumerate() {
                    let on = self.app.tab == i;
                    let extra = i == TABS.len();
                    let num = if extra { "◆".to_string() } else { (i + 1).to_string() };
                    let g = ui.painter().layout_no_wrap(n.into(), poster(if tight { 11.0 } else { 13.0 }), t.text);
                    let nw = if wide || extra { 13.0 } else { 0.0 };
                    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + nw + 2.0 * pad, 38.0), Sense::click());
                    resp.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, on, format!("{n} workspace")));
                    let fg = if on { t.on_red } else if extra { t.ochre } else { t.text };
                    if on {
                        // The active workspace is a red flag with a cut corner.
                        let q = r.shrink2(vec2(0.0, 4.0));
                        ui.painter().add(Shape::convex_polygon(vec![q.left_top(), q.right_top() - vec2(8.0, 0.0), q.right_top() + vec2(0.0, 8.0), q.right_bottom(), q.left_bottom()], t.red, Stroke::NONE));
                    } else if resp.hovered() {
                        ui.painter().rect_filled(r.shrink2(vec2(0.0, 4.0)), 0.0, t.raised);
                    }
                    if nw > 0.0 {
                        ui.painter().text(pos2(r.left() + 7.0, r.center().y), Align2::LEFT_CENTER, num, mono(10.5), if on { t.on_red } else { t.dim });
                    }
                    ui.painter().galley_with_override_text_color(pos2(r.left() + pad - 1.0 + nw, r.center().y - g.size().y / 2.0), g, fg);
                    if resp.has_focus() {
                        ui.painter().rect_stroke(r.shrink(3.0), 0.0, Stroke::new(2.0_f32, if on { t.text } else { t.red }), StrokeKind::Inside);
                    }
                    if resp.clicked() {
                        if on {
                            self.app.prefs.ribbon = !self.app.prefs.ribbon;
                        } else {
                            self.app.prefs.ribbon = true;
                        }
                        self.app.tab = i;
                    }
                    if !extra {
                        let c = commands::get(&format!("tab.{}", i + 1)).unwrap();
                        resp.on_hover_text(format!("{n}   [{}]", commands::keys_of(&self.app.prefs, c).join(" or ")));
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    for id in ["app.help", "app.theme", "edit.redo", "edit.undo", "file.save"] {
                        if button(ui, &self.app, t, id, vec2(30.0, 28.0), false).clicked() {
                            self.run(ctx, id);
                        }
                    }
                    let w = (ui.available_width() - 8.0).min(190.0);
                    if w > 60.0 {
                        let (r, resp) = ui.allocate_exact_size(vec2(w, 26.0), Sense::click());
                        resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Find a command"));
                        ui.painter().rect(r, 0.0, t.pane, Stroke::new(if resp.has_focus() { 2.0 } else { 1.0_f32 }, if resp.has_focus() || resp.hovered() { t.red } else { t.edge }), StrokeKind::Inside);
                        look::paint_icon(ui, Icon::Line("search"), Rect::from_center_size(pos2(r.left() + 15.0, r.center().y), vec2(14.0, 14.0)), t.dim);
                        let p = ui.painter_at(r);
                        p.text(pos2(r.left() + 28.0, r.center().y), Align2::LEFT_CENTER, "Find a command", narrow(14.0), t.dim);
                        if w > 182.0 {
                            let key = commands::keys_of(&self.app.prefs, commands::get("app.palette").unwrap()).into_iter().next().unwrap_or_default();
                            p.text(pos2(r.right() - 7.0, r.center().y), Align2::RIGHT_CENTER, key, mono(12.0), t.dim);
                        }
                        if resp.clicked() {
                            self.run(ctx, "app.palette");
                        }
                    } else if ui.available_width() > 30.0 && button(ui, &self.app, t, "app.palette", vec2(30.0, 28.0), false).clicked() {
                        self.run(ctx, "app.palette");
                    }
                });
            });
        });
    }
    fn ribbon(&mut self, ctx: &Context, t: &Theme) {
        self.seen.ribbon = 0;
        let groups: Groups = match TABS.get(self.app.tab) {
            Some(x) => x.1,
            None => self.context().map_or(&[], |c| c.1),
        };
        if !self.app.prefs.ribbon {
            return;
        }
        let mut go = None;
        // Room for the scroll bar when the groups don't all fit.
        TopBottomPanel::top("ribbon").exact_height(if self.ribbon_scrolls { 94.0 } else { 80.0 }).frame(Frame::new().fill(t.pane).inner_margin(Margin { left: 8, right: 8, top: 5, bottom: 2 }).stroke(Stroke::NONE)).show_separator_line(false).show(ctx, |ui| {
            let r = ui.max_rect().expand2(vec2(8.0, 5.0));
            ui.painter().hline(r.x_range(), r.top() + 0.5, Stroke::new(2.0_f32, t.red));
            let out = ScrollArea::horizontal().auto_shrink([false, false]).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
                    for (i, (name, ids)) in groups.iter().enumerate() {
                        if i > 0 {
                            let (r, _) = ui.allocate_exact_size(vec2(9.0, 66.0), Sense::hover());
                            ui.painter().vline(r.center().x, r.y_range(), Stroke::new(1.0_f32, t.edge));
                        }
                        ui.push_id((self.app.tab, i), |ui| {
                            ui.vertical(|ui| {
                                look::caption(ui, t, name);
                                let half = if ids.len() < 3 { 1.max(ids.len().div_ceil(2)) } else { ids.len().div_ceil(2) };
                                for r in ids.chunks(half) {
                                    ui.horizontal(|ui| {
                                        for id in r {
                                            self.seen.ribbon += 1;
                                            let b = button(ui, &self.app, t, id, vec2(28.0, 24.0), true);
                                            if self.areas.len() == 1 {
                                                self.areas.push(b.id);
                                            }
                                            if b.clicked() {
                                                go = Some(*id);
                                            }
                                        }
                                    });
                                }
                            });
                        });
                    }
                });
            });
            let wide = out.content_size.x > out.inner_rect.width() + 0.5;
            if wide != self.ribbon_scrolls {
                self.ribbon_scrolls = wide;
                ctx.request_repaint();
            }
        });
        if let Some(id) = go {
            self.run(ctx, id);
        }
    }
    fn status(&mut self, ctx: &Context, t: &Theme) {
        TopBottomPanel::bottom("status").exact_height(28.0).frame(Frame::new().fill(t.ground).inner_margin(Margin::symmetric(0, 0))).show_separator_line(false).show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (mode, c) = match (&self.app.score, self.app.caret, self.app.pen.grace) {
                    (None, ..) => ("READY", t.edge),
                    (_, Some(_), 0) => ("WRITE", t.red),
                    (_, Some(_), _) => ("GRACE", t.red),
                    _ if self.app.speaker.playing() => ("PLAY", t.ochre),
                    _ => ("SELECT", t.edge),
                };
                let (r, _) = ui.allocate_exact_size(vec2(70.0, 28.0), Sense::hover());
                ui.painter().add(Shape::convex_polygon(vec![r.left_top(), r.right_top() - vec2(9.0, 0.0), r.right_bottom(), r.left_bottom()], c, Stroke::NONE));
                ui.painter().text(r.center() - vec2(4.0, 0.0), Align2::CENTER_CENTER, mode, poster(12.5), if c == t.ochre { t.ground } else if c == t.red { t.on_red } else { t.text });
                if self.app.score.is_none() {
                    ui.label(RichText::new("Open a score or start a new one").color(t.dim));
                    self.seen.status = mode.into();
                    return;
                }
                let words = self.app.describe();
                let (pg, n) = self.canvas.page_seen(&self.app);
                if !self.app.strip {
                    ui.label(RichText::new(format!("page {pg}/{n}")).font(mono(11.5)).color(t.dim));
                }
                let room = ui.available_width() - 520.0;
                ui.scope(|ui| {
                    ui.set_max_width(room.max(120.0));
                    ui.add(Label::new(RichText::new(&words).font(narrow(14.5)).color(t.text)).truncate());
                });
                self.seen.status = format!("{mode}: {words}");
                let mut go = None;
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.spacing_mut().slider_width = 74.0;
                    ui.add_space(8.0);
                    let mut z = self.canvas.zoom * 100.0;
                    ui.add_sized([40.0, 20.0], Label::new(RichText::new(format!("{z:.0}%")).font(mono(11.5)).color(t.dim)));
                    let r = ui.add(Slider::new(&mut z, 20.0..=400.0).logarithmic(true).show_value(false));
                    r.widget_info(|| WidgetInfo::slider(true, z as f64, "Zoom"));
                    if r.changed() {
                        let f = z / 100.0 / self.canvas.zoom;
                        self.canvas.zoom_by(f);
                    }
                    if button(ui, &self.app, t, "zoom.fit", vec2(24.0, 22.0), false).clicked() {
                        go = Some("zoom.fit");
                    }
                    ui.separator();
                    let mut sp = self.app.speed * 100.0;
                    ui.add_sized([40.0, 20.0], Label::new(RichText::new(format!("{sp:.0}%")).font(mono(11.5)).color(t.dim)));
                    let r = ui.add(Slider::new(&mut sp, 25.0..=200.0).step_by(5.0).show_value(false));
                    r.widget_info(|| WidgetInfo::slider(true, sp as f64, "Playback speed"));
                    let r = r.on_hover_text("Playback speed");
                    if r.changed() {
                        self.app.speed = sp / 100.0;
                        self.app.play_changed();
                    }
                    for id in ["play.metro", "play.loop", "play.toggle", "play.start"] {
                        if button(ui, &self.app, t, id, vec2(24.0, 22.0), false).clicked() {
                            go = Some(id);
                        }
                    }
                    if self.app.speaker.playing() {
                        let s = self.app.speaker.at();
                        ui.label(RichText::new(format!("{}:{:02}", s as u32 / 60, s as u32 % 60)).font(mono(12.0)).color(t.ochre));
                        if s <= self.app.began && self.app.speaker.busy() {
                            ui.label(RichText::new("Preparing Lobo Sounds…").color(t.dim));
                        }
                    }
                });
                if let Some(id) = go {
                    self.run(ctx, id);
                }
            });
        });
    }
    /// Full score and parts, as tabs over the page.
    fn part_tabs(&mut self, ui: &mut Ui, t: &Theme) {
        let list: Vec<(Showing, String)> = std::iter::once((Showing::Full, "Full score".to_string())).chain(self.app.s().parts.iter().map(|p| (Showing::Part(p.id), p.name.clone()))).collect();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let name = format!("{}{}", self.app.title(), if self.app.dirty() { " •" } else { "" });
            ui.label(RichText::new(name).font(bold(14.0)).color(t.text)).on_hover_text(if self.app.dirty() { "Has changes that aren't saved" } else { "Saved" });
            ui.add_space(8.0);
            // How the guitar is tuned, one click away.
            if let Some(n) = self.app.tuning_name() {
                let tip = "Tuning and capo of the selected or first fretted instrument. Click to change it.".to_string();
                if chip(ui, t, Chip { icon: Icon::Line("tuning"), label: &n, name: "Tuning and capo", tip, on: false, enabled: true, size: vec2(30.0, 20.0) }).clicked() {
                    self.app.dialog = Some(Dialog::Tuning);
                }
                ui.add_space(8.0);
            }
            // Whether a change in a part is for everyone.
            if let Showing::Part(_) = self.app.showing {
                let (only, n) = (self.app.part_only, self.app.own_count());
                let mut tip = if only { "What you change now stays in this part. Click to change the score too." } else { "What you change now changes the score too. Click to change only this part." }.to_string();
                if n > 0 {
                    tip += &format!(" {n} bars or lines of this part differ from the score. PLAYERS > Follow the score makes them the same again.");
                }
                let label = if only { "Changes: this part only" } else { "Changes: score and part" };
                if chip(ui, t, Chip { icon: Icon::Line(if only { "unlink" } else { "link" }), label, name: "Changes go to the score", tip, on: only, enabled: true, size: vec2(30.0, 20.0) }).clicked() {
                    self.app.run("parts.own");
                }
                ui.add_space(8.0);
            }
            let mut to = None;
            ScrollArea::horizontal().id_salt("parts").scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
                for (s, n) in &list {
                    let on = self.app.showing == *s;
                    let r = chip(ui, t, Chip { icon: Icon::None, label: n, name: n, tip: String::new(), on, enabled: true, size: vec2(30.0, 20.0) });
                    if r.clicked() {
                        to = Some(*s);
                    }
                }
            });
            if let Some(s) = to {
                self.app.show(s);
            }
        });
    }

    // ------------------------------------------------------------ over the page

    fn palette(&mut self, ctx: &Context, t: &Theme) {
        self.seen.found.clear();
        let Some(mut q) = self.app.palette.clone() else { return };
        let hits: Vec<_> = commands::search(&q).into_iter().filter(|c| !c.id.starts_with("app.palette")).take(60).collect();
        self.seen.found = hits.iter().map(|c| c.id).collect();
        let (up, down, enter, esc) = ctx.input_mut(|i| (i.consume_key(Modifiers::NONE, Key::ArrowUp), i.consume_key(Modifiers::NONE, Key::ArrowDown), i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
        let n = hits.len().max(1);
        if down {
            self.app.palette_ix = (self.app.palette_ix + 1) % n;
        }
        if up {
            self.app.palette_ix = (self.app.palette_ix + n - 1) % n;
        }
        let mut run = if enter { hits.get(self.app.palette_ix).map(|c| c.id) } else { None };
        let mut close = esc || enter;
        let w = 540.0f32.min(ctx.screen_rect().width() - 40.0);
        let r = Area::new(Id::new("palette")).order(Order::Foreground).anchor(Align2::CENTER_TOP, vec2(0.0, 74.0)).show(ctx, |ui| {
            Frame::new().fill(t.pane).stroke(Stroke::new(2.0_f32, t.red)).inner_margin(10).show(ui, |ui| {
                ui.set_width(w);
                let r = ui.add(TextEdit::singleline(&mut q).id(Id::new("palette text")).font(narrow(19.0)).desired_width(f32::INFINITY).hint_text("What do you want to do?"));
                r.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, format!("Find a command. {}", hits.get(self.app.palette_ix).map_or("Nothing found", |c| c.name))));
                r.request_focus();
                if r.changed() {
                    self.app.palette_ix = 0;
                }
                ui.add_space(4.0);
                ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    for (i, c) in hits.iter().enumerate() {
                        let can = self.app.can(c.id);
                        let on = i == self.app.palette_ix;
                        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), if can { Sense::click() } else { Sense::hover() });
                        resp.widget_info(|| WidgetInfo::selected(WidgetType::Button, can, on, c.name));
                        if on {
                            ui.painter().rect_filled(r, 0.0, t.red);
                            if up || down {
                                ui.scroll_to_rect(r, None);
                            }
                        } else if resp.hovered() {
                            ui.painter().rect_filled(r, 0.0, t.hover);
                        }
                        let fg = if on { t.on_red } else if can { t.text } else { t.dim.gamma_multiply(0.6) };
                        look::paint_icon(ui, if matches!(c.icon, Icon::Word(w) if w.chars().count() > 3) { Icon::None } else { c.icon }, Rect::from_center_size(pos2(r.left() + 18.0, r.center().y), vec2(16.0, 16.0)), fg);
                        ui.painter().text(pos2(r.left() + 40.0, r.center().y), Align2::LEFT_CENTER, c.name, narrow(16.0), fg);
                        let key = commands::keys_of(&self.app.prefs, c).into_iter().next().unwrap_or_default();
                        ui.painter().text(pos2(r.right() - 8.0, r.center().y), Align2::RIGHT_CENTER, if key.is_empty() { c.group.to_string() } else { key }, mono(11.5), if on { t.on_red } else { t.dim });
                        if resp.clicked() {
                            run = Some(c.id);
                            close = true;
                        }
                    }
                    if hits.is_empty() {
                        ui.label(RichText::new("No command matches. Try one plain word, such as “chord” or “print”.").color(t.dim));
                    }
                });
            });
        });
        if ctx.input(|i| i.pointer.any_pressed()) && !r.response.contains_pointer() {
            close = true;
        }
        self.app.palette = (!close).then_some(q);
        if close {
            ctx.memory_mut(|m| m.request_focus(canvas_id()));
        }
        if let Some(id) = run {
            self.run(ctx, id);
        }
    }
    fn toasts(&mut self, ctx: &Context, t: &Theme) {
        self.app.toasts.retain(|x| x.at.elapsed().as_secs_f32() < (if x.bad { 6.0_f32 } else { 2.6 }).max(x.text.len() as f32 / 16.0));
        if self.app.toasts.is_empty() {
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(200));
        Area::new(Id::new("toasts")).order(Order::Tooltip).interactable(false).anchor(Align2::CENTER_BOTTOM, vec2(0.0, -44.0)).show(ctx, |ui| {
            // Otherwise the room would stay as narrow as the first message needed.
            ui.set_max_width((ctx.screen_rect().width() - 60.0).clamp(200.0, 760.0));
            for x in self.app.toasts.iter().rev().take(3).rev() {
                Frame::new().fill(if x.bad { t.red } else { t.text }).inner_margin(Margin::symmetric(14, 7)).show(ui, |ui| {
                    let r = ui.label(RichText::new(&x.text).font(bold(15.0)).color(if x.bad { t.on_red } else { t.ground }));
                    ctx.accesskit_node_builder(r.id, |b| b.set_live(accesskit::Live::Assertive));
                });
            }
        });
    }
    fn tour(&mut self, ctx: &Context, t: &Theme) {
        if self.app.prefs.toured || self.app.score.is_none() || self.app.dialog.is_some() {
            return;
        }
        let (h, b) = TOUR[self.tour.min(TOUR.len() - 1)];
        let mut end = false;
        let w = if self.app.prefs.right.is_empty() { 330.0 } else { 260.0 };
        Area::new(Id::new("tour")).order(Order::Middle).anchor(Align2::RIGHT_BOTTOM, vec2(-7.0, -34.0)).show(ctx, |ui| {
            Frame::new().fill(t.pane).stroke(Stroke::new(1.0_f32, t.edge)).inner_margin(12).show(ui, |ui| {
                ui.set_width(w);
                let r = ui.max_rect();
                ui.painter().rect_filled(Rect::from_min_size(r.left_top() - vec2(12.0, 12.0), vec2(5.0, 40.0)), 0.0, t.red);
                ui.label(RichText::new(format!("{} / {}", self.tour + 1, TOUR.len())).font(mono(11.0)).color(t.dim));
                ui.label(RichText::new(h.to_uppercase()).font(poster(14.5)));
                ui.add(Label::new(RichText::new(b).font(narrow(14.5))).wrap());
                ui.horizontal(|ui| {
                    if self.tour + 1 < TOUR.len() {
                        if ui.button("Next").clicked() {
                            self.tour += 1;
                        }
                        end |= ui.button("Skip").clicked();
                    } else {
                        end |= ui.button("Done").clicked();
                    }
                });
            });
        });
        if end {
            self.tour = 0;
            self.app.prefs.toured = true;
            self.app.prefs.save();
        }
    }
    fn open_recent(&mut self, p: PathBuf) {
        if !p.exists() {
            self.app.warn("That file has moved or been deleted, so it was taken off the list.");
            self.app.prefs.recent.retain(|x| *x != p);
            self.app.prefs.save();
        } else if self.app.dirty() {
            self.app.dialog = Some(Dialog::Unsaved("file.open"));
        } else {
            self.app.open_path(p);
        }
    }
    /// Nothing is open: a poster with the ways in.
    fn welcome(&mut self, ctx: &Context, t: &Theme) {
        CentralPanel::default().frame(Frame::new().fill(t.ground)).show(ctx, |ui| {
            let r = ui.max_rect();
            let p = ui.painter().clone();
            let (w, h) = (r.width(), r.height());
            let at = |x: f32, y: f32| pos2(r.left() + x * w, r.top() + y * h);
            // Diagonals first, then the head.
            p.add(Shape::convex_polygon(vec![at(0.0, 0.0), at(0.40, 0.0), at(0.20, 1.0), at(0.0, 1.0)], t.red, Stroke::NONE));
            p.add(Shape::convex_polygon(vec![at(0.42, 0.0), at(0.435, 0.0), at(0.235, 1.0), at(0.22, 1.0)], t.text, Stroke::NONE));
            p.add(Shape::convex_polygon(vec![at(0.0, 0.80), at(0.33, 0.58), at(0.33, 0.61), at(0.0, 0.86)], t.ground.gamma_multiply(0.35), Stroke::NONE));
            for i in 0..5 {
                let y = 0.10 + i as f32 * 0.022;
                p.line_segment([at(0.0, y + 0.16), at(0.36, y)], Stroke::new(1.5_f32, t.on_red.gamma_multiply(0.55)));
            }
            let s = (w * 0.27).min(h * 0.56);
            let ink = if t.dark { t.text } else { t.on_red };
            look::paint_wolf(ui, Rect::from_center_size(at(0.165, 0.52), vec2(s, s)), ink, Theme::NIGHT.ground);
            let x = r.left() + w * 0.47;
            let col = Rect::from_min_max(pos2(x, r.top() + (h * 0.5 - 235.0).max(16.0)), r.right_bottom() - vec2(30.0, 16.0));
            ui.allocate_new_ui(UiBuilder::new().max_rect(col), |ui| {
                ui.label(RichText::new("VILLAWOLF").font(poster((w * 0.055).clamp(34.0, 72.0))).color(t.text));
                ui.label(RichText::new("Music on paper. Yours, offline, for good.").font(narrow(20.0)).color(t.dim));
                ui.add_space(16.0);
                let mut go = None;
                for (n, id, about) in [("1", "file.new", "Piano, band, choir, orchestra, guitar or your own mix"), ("2", "file.open", "VillaWolf, Finale, MuseScore, MusicXML or MIDI"), ("3", "file.sample", "“Night March”, five players, two pages"), ("4", "file.backups", "Earlier versions of what you saved")] {
                    let c = commands::get(id).unwrap();
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width().min(440.0), 50.0), Sense::click());
                    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, c.name));
                    let on = resp.hovered() || resp.has_focus();
                    ui.painter().rect_filled(r, 0.0, if on { t.red } else { t.pane });
                    ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(42.0, 50.0)), 0.0, if on { t.text } else { t.raised });
                    ui.painter().text(r.left_center() + vec2(21.0, 0.0), Align2::CENTER_CENTER, n, poster(19.0), if on { t.ground } else { t.red });
                    ui.painter().text(r.left_top() + vec2(54.0, 7.0), Align2::LEFT_TOP, c.name, bold(17.0), if on { t.on_red } else { t.text });
                    ui.painter().text(r.left_top() + vec2(54.0, 28.0), Align2::LEFT_TOP, about, narrow(13.5), if on { t.on_red } else { t.dim });
                    if resp.clicked() || (self.app.dialog.is_none() && self.app.palette.is_none() && ui.input(|i| i.modifiers.is_none() && i.key_pressed(Key::from_name(n).unwrap()))) {
                        go = Some(id);
                    }
                }
                if let Some(id) = go {
                    self.run(ctx, id);
                }
                if !self.app.prefs.recent.is_empty() {
                    ui.add_space(12.0);
                    look::caption(ui, t, "Recent");
                    for p in self.app.prefs.recent.clone().into_iter().take(5) {
                        let n = p.file_stem().and_then(|x| x.to_str()).unwrap_or("?").to_string();
                        if ui.add(Button::new(RichText::new(n).font(narrow(16.0))).frame(false)).on_hover_text(p.display().to_string()).clicked() {
                            self.open_recent(p);
                        }
                    }
                }
            });
        });
    }
}

impl eframe::App for Shell {
    fn raw_input_hook(&mut self, _: &Context, raw: &mut RawInput) {
        if let Some(mut x) = self.test.take() {
            x.feed(self, raw);
            self.test = Some(x);
        }
    }
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        self.theme().ground.to_normalized_gamma_f32()
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        let looks = (self.app.prefs.dark, self.app.prefs.scale);
        let t = self.theme();
        if self.looks != Some(looks) {
            look::apply(ctx, &t);
            ctx.set_zoom_factor(self.app.prefs.scale);
            self.looks = Some(looks);
        }
        look::grab(ctx, &t, ctx.input(|i| i.pointer.primary_down()));
        for (k, chord) in self.app.midi_in.take() {
            self.app.midi_note(k, chord);
        }
        for f in ctx.input(|i| i.raw.dropped_files.clone()) {
            if let Some(p) = f.path {
                if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("svg")) {
                    // Becomes one of the user's own symbols.
                    self.form.add_svg(&mut self.app, p);
                    continue;
                }
                self.open_recent(p);
            }
        }
        self.keys(ctx);
        // The caret or a selection opens its own workspace; it closes when that ends.
        let cx = self.context().is_some();
        if !cx && self.app.tab >= TABS.len() {
            self.app.tab = 0;
        }
        self.saw_context = cx;

        self.areas = vec![canvas_id()];
        self.seen.canvas = false;
        self.seen.docks = 0;
        self.top_bar(ctx, &t);
        self.ribbon(ctx, &t);
        self.status(ctx, &t);
        // Decided before the docks are drawn: a pane's title may only appear once a frame.
        let floating = float::open(&self.app);
        if self.app.score.is_some() {
            for left in [true, false] {
                if let Some(id) = panes::side(ctx, &mut self.app, &t, left) {
                    self.seen.docks += 1;
                    self.areas.extend(id);
                }
            }
            CentralPanel::default().frame(Frame::new().fill(t.ground).inner_margin(Margin { left: 0, right: 0, top: 5, bottom: 4 })).show(ctx, |ui| {
                self.part_tabs(ui, &t);
                self.canvas.show(ui, &mut self.app, &t);
                self.seen.canvas = true;
            });
            for p in floating {
                let over = self.canvas.rect.union(ctx.available_rect());
                self.areas.extend(float::show(ctx, &mut self.app, &t, p, over));
            }
            // Arrow keys belong to the music while the page has the focus.
            ctx.memory_mut(|m| {
                if m.focused().is_none() && self.app.dialog.is_none() && self.app.palette.is_none() {
                    m.request_focus(canvas_id());
                }
                if m.has_focus(canvas_id()) {
                    m.set_focus_lock_filter(canvas_id(), EventFilter { tab: false, horizontal_arrows: true, vertical_arrows: true, escape: true });
                }
            });
        } else {
            self.welcome(ctx, &t);
        }
        self.palette(ctx, &t);
        dialogs::show(ctx, &mut self.app, &mut self.form, &t);
        self.tour(ctx, &t);
        self.toasts(ctx, &t);
        self.app.run_checks_if_shown();
        self.app.autosave_tick();
        if self.app.dirty() {
            ctx.request_repaint_after(std::time::Duration::from_secs(5));
        }

        // Leaving.
        if ctx.input(|i| i.viewport().close_requested()) && !self.app.quit {
            if self.app.dirty() && self.shot.is_none() && self.test.is_none() {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.app.dialog = Some(Dialog::Unsaved("file.quit"));
            } else if let Some(s) = &self.app.session {
                s.clear();
            }
        }
        if self.app.quit {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        let title = match &self.app.score {
            Some(_) => format!("{}{} – VillaWolf", if self.app.dirty() { "• " } else { "" }, self.app.title()),
            None => "VillaWolf".into(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        self.picture(ctx);
        if self.test.is_some() {
            ctx.request_repaint();
            if self.test.as_ref().unwrap().finished {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.app.speaker.stop();
        if self.shot.is_none() && self.test.is_none() {
            self.app.prefs.save();
        }
    }
}
impl Shell {
    fn picture(&mut self, ctx: &Context) {
        let Some(mut s) = self.shot.take() else { return };
        ctx.request_repaint();
        s.frames += 1;
        if s.frames == 20 {
            for c in s.steps.clone() {
                // "id", "tab=3", "note=staff,bar,index", "bars=staff,first,last", "zoom=1.5", "find=text", "write=file.vwolf", "groove=0", "clear" closes a window
                let nums = |v: &str| v.split(',').filter_map(|x| x.parse::<usize>().ok()).collect::<Vec<_>>();
                match c.split_once('=') {
                    Some(("tab", v)) => self.app.tab = v.parse().unwrap_or(0),
                    Some(("zoom", v)) => self.canvas.zoom_by(v.parse::<f32>().unwrap_or(1.0) / self.canvas.zoom),
                    Some(("find", v)) => self.app.palette = Some(v.into()),
                    Some(("write", v)) => std::fs::write(v, crate::files::to_text(self.app.s())).unwrap_or_default(),
                    Some(("note", v)) => {
                        let v = nums(v);
                        let e = self.app.events(v[0], v[1], 0)[v[2]].1.clone();
                        let e = self.app.elem_at(v[0], v[1], 0, &e);
                        self.app.select(Sel::Items(vec![e]));
                        self.app.reveal = true;
                    }
                    Some(("bars", v)) => {
                        let v = nums(v);
                        let end = (v[2], self.app.s().bar_len(v[2]));
                        self.app.select(Sel::Range(Range { s0: v[0], s1: v[0], a: (v[1], 0), b: end }));
                        self.app.reveal = true;
                    }
                    Some(("groove", v)) => self.app.groove(&crate::groove::GROOVES[v.parse::<usize>().unwrap_or(0)]),
                    Some(("meta", v)) => self.app.select(Sel::Items(vec![crate::draw::Elem::Meta(v.parse().unwrap_or(0))])),
                    _ if c == "clear" => self.app.dialog = None,
                    _ => self.run(ctx, &c),
                }
            }
        }
        if s.frames >= 120 && !s.asked {
            s.asked = true;
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(UserData::default()));
        }
        let img = ctx.input(|i| i.events.iter().find_map(|e| if let Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
        if let Some(i) = img {
            let mut pm = tiny_skia::Pixmap::new(i.width() as u32, i.height() as u32).expect("a picture has a size");
            pm.data_mut().copy_from_slice(i.as_raw());
            let r = pm.encode_png().map_err(|e| e.to_string()).and_then(|d| files::write_safely(&s.path, &d));
            if let Err(e) = r {
                eprintln!("{e}");
                std::process::exit(1);
            }
            ctx.send_viewport_cmd(ViewportCommand::Close);
            self.app.quit = true;
        }
        self.shot = Some(s);
    }
}
