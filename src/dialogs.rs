//! Windows that open over the workspace.

use crate::app::*;
use crate::commands::{self, keys_of, pick_save};
use crate::edit::blank;
use crate::engrave::{layout, View};
use crate::files;
use crate::help::{ARTICLES, STATUS};
use crate::look::{self, bold, chip, mono, narrow, poster, Chip, Icon, Theme};
use crate::model::{Id, Style};
use crate::model::*;
use crate::panes::number;
use crate::sample::TEMPLATES;
use eframe::egui::{self, *};

/// What has been filled in so far.
pub struct Form {
    open: Option<Dialog>,
    title: String,
    composer: String,
    template: usize,
    players: Vec<&'static str>,
    num: f32,
    den: u8,
    symbol: bool,
    pickup: f32,
    key: i8,
    bpm: f32,
    bars: f32,
    pub query: String,
    article: usize,
    up: bool,
    interval: usize,
    octaves: f32,
    key_too: bool,
    n: f32,
    m: f32,
    at_end: bool,
    what: usize,
    every_part: bool,
    dpi: f32,
    page: usize,
    /// Command waiting for a new shortcut.
    pub catching: Option<&'static str>,
}
impl Default for Form {
    fn default() -> Self {
        Form {
            open: None,
            title: String::new(),
            composer: String::new(),
            template: 0,
            players: TEMPLATES[0].players.to_vec(),
            num: 4.0,
            den: 4,
            symbol: false,
            pickup: 0.0,
            key: 0,
            bpm: 100.0,
            bars: 16.0,
            query: String::new(),
            article: 0,
            up: true,
            interval: 2,
            octaves: 0.0,
            key_too: false,
            n: 9.0,
            m: 8.0,
            at_end: true,
            what: 0,
            every_part: false,
            dpi: 300.0,
            page: 0,
            catching: None,
        }
    }
}

/// name, staff steps, semitones
const INTERVALS: [(&str, i32, i32); 13] = [
    ("Unison", 0, 0),
    ("Minor second", 1, 1),
    ("Major second", 1, 2),
    ("Minor third", 2, 3),
    ("Major third", 2, 4),
    ("Perfect fourth", 3, 5),
    ("Augmented fourth", 3, 6),
    ("Diminished fifth", 4, 6),
    ("Perfect fifth", 4, 7),
    ("Minor sixth", 5, 8),
    ("Major sixth", 5, 9),
    ("Minor seventh", 6, 10),
    ("Major seventh", 6, 11),
];
const PAPERS: [(&str, f32, f32); 7] = [("A4", 210.0, 297.0), ("A3", 297.0, 420.0), ("A5", 148.0, 210.0), ("B4", 250.0, 353.0), ("Letter", 215.9, 279.4), ("Legal", 215.9, 355.6), ("Tabloid", 279.4, 431.8)];

fn field(ui: &mut Ui, t: &Theme, name: &str, v: &mut String) -> bool {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(86.0, 24.0), Sense::hover());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, name, narrow(14.5), t.dim);
        let r = ui.add(TextEdit::singleline(v).desired_width(ui.available_width().min(360.0)));
        r.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, name));
        r.changed()
    })
    .inner
}
fn line<R>(ui: &mut Ui, t: &Theme, name: &str, f: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(150.0, 24.0), Sense::hover());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, name, narrow(14.5), t.dim);
        f(ui)
    })
    .inner
}
/// The one button the window is about.
fn main_button(ui: &mut Ui, t: &Theme, s: &str, enabled: bool) -> bool {
    let w = ui.painter().layout_no_wrap(s.into(), bold(16.0), t.on_red).size().x + 34.0;
    let (r, resp) = ui.allocate_exact_size(vec2(w, 32.0), if enabled { Sense::click() } else { Sense::hover() });
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, s));
    let c = if !enabled { t.edge } else if resp.hovered() { t.red.gamma_multiply(0.85) } else { t.red };
    // Cut corner: the poster edge again.
    let p = vec![r.left_top(), r.right_top(), r.right_bottom() - vec2(0.0, 10.0), r.right_bottom() - vec2(10.0, 0.0), r.left_bottom()];
    ui.painter().add(Shape::convex_polygon(p, c, Stroke::NONE));
    ui.painter().text(r.center(), Align2::CENTER_CENTER, s, bold(16.0), t.on_red);
    if resp.has_focus() {
        ui.painter().rect_stroke(r.expand(2.0), 0.0, Stroke::new(2.0_f32, t.text), StrokeKind::Outside);
    }
    resp.clicked()
}
fn note(ui: &mut Ui, t: &Theme, s: &str) {
    ui.add(Label::new(RichText::new(s).font(narrow(13.5)).color(t.dim)).wrap());
}
fn picker(ui: &mut Ui, t: &Theme, query: &mut String, h: f32) -> Option<&'static Def> {
    let mut out = None;
    let r = ui.add(TextEdit::singleline(query).hint_text("Find an instrument").desired_width(f32::INFINITY));
    r.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, "Find an instrument"));
    let q = query.to_lowercase();
    ScrollArea::vertical().id_salt("instruments").max_height(h).auto_shrink([false, false]).show(ui, |ui| {
        for f in FAMILIES {
            let v: Vec<&Def> = CATALOG.iter().filter(|d| d.family == f && (q.is_empty() || d.name.to_lowercase().contains(&q) || f.to_lowercase().contains(&q))).collect();
            if v.is_empty() {
                continue;
            }
            look::caption(ui, t, f);
            for d in v {
                if ui.add(Button::new(crate::staffdraw::pretty(d.name)).frame(false)).clicked() {
                    out = Some(d);
                }
            }
        }
    });
    out
}
fn time_picker(ui: &mut Ui, f: &mut Form) {
    number(ui, "Beats in a bar", &mut f.num, 1.0..=32.0, 0.06, "");
    f.num = f.num.round();
    ui.label("over");
    for d in [2u8, 4, 8, 16] {
        if ui.selectable_label(f.den == d, d.to_string()).clicked() {
            f.den = d;
        }
    }
}
fn key_picker(ui: &mut Ui, f: &mut Form) {
    ComboBox::from_id_salt("key").selected_text(key_label(f.key)).width(210.0).show_ui(ui, |ui| {
        for k in -7..=7i8 {
            ui.selectable_value(&mut f.key, k, key_label(k));
        }
    });
}
fn key_label(k: i8) -> String {
    let n = match k {
        0 => "no sharps or flats".into(),
        1 | -1 => format!("1 {}", if k > 0 { "sharp" } else { "flat" }),
        _ => format!("{} {}", k.abs(), if k > 0 { "sharps" } else { "flats" }),
    };
    format!("{}  ({n})", key_name(k))
}

pub fn show(ctx: &Context, app: &mut App, f: &mut Form, t: &Theme) {
    let Some(d) = app.dialog.clone() else {
        f.open = None;
        return;
    };
    if f.open.as_ref() != Some(&d) {
        // Start from what the score says now.
        let keep = Form { dpi: f.dpi, what: f.what, article: f.article, page: f.page, ..Default::default() };
        *f = keep;
        f.open = Some(d.clone());
        if let (Some(b), true) = (app.score.as_ref().and_then(|_| app.bar_range()), matches!(d, Dialog::Time | Dialog::Key)) {
            let ts = app.s().time_at(b.0);
            (f.num, f.den, f.symbol, f.key) = (ts.num as f32, ts.den, ts.symbol, app.s().key_at(b.0));
        }
    }
    let (title, w): (&str, f32) = match &d {
        Dialog::New => ("New score", 700.0),
        Dialog::Players => ("Players", 700.0),
        Dialog::PageSetup => ("Page set-up", 460.0),
        Dialog::Style => ("House style", 480.0),
        Dialog::Meta => ("Titles and credits", 500.0),
        Dialog::Export => ("Export", 560.0),
        Dialog::Prefs => ("Preferences", 640.0),
        Dialog::Help => ("Help", 760.0),
        Dialog::Transpose => ("Transpose", 420.0),
        Dialog::Tuplet => ("Other tuplet", 360.0),
        Dialog::Time => ("Time signature", 440.0),
        Dialog::Key => ("Key signature", 440.0),
        Dialog::Backups => ("Backups", 560.0),
        Dialog::AddBars => ("Add bars", 360.0),
        Dialog::Report { title, .. } => (title.as_str(), 560.0),
        Dialog::Unsaved(_) => ("Save your changes?", 420.0),
        Dialog::ChangeInstrument => ("Change instrument", 460.0),
        Dialog::Status => ("What works today", 640.0),
        Dialog::Recover(_) => ("Recovered work", 540.0),
    };
    let w = w.min(ctx.screen_rect().width() - 40.0);
    let mut close = false;
    let r = Modal::new(egui::Id::new("dialog")).frame(Frame::new().fill(t.pane).stroke(Stroke::new(2.0_f32, t.red)).inner_margin(16)).show(ctx, |ui| {
        ui.set_width(w);
        ui.set_max_height(ctx.screen_rect().height() - 80.0);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
            let c = r.left_top();
            ui.painter().add(Shape::convex_polygon(vec![c, c + vec2(24.0, 0.0), c + vec2(0.0, 24.0)], t.red, Stroke::NONE));
            ui.label(RichText::new(title.to_uppercase()).font(poster(20.0)).color(t.text));
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                close |= chip(ui, t, Chip { icon: Icon::Line("close"), label: "", name: "Close this window", tip: "Close   [Escape]".into(), on: false, enabled: true, size: vec2(28.0, 26.0) }).clicked();
            });
        });
        ui.add_space(6.0);
        close |= match &d {
            Dialog::New => new(ui, app, f, t),
            Dialog::Players => players(ui, app, f, t),
            Dialog::PageSetup => page(ui, app, t),
            Dialog::Style => style(ui, app, t),
            Dialog::Meta => meta(ui, app, t),
            Dialog::Export => export(ui, app, f, t),
            Dialog::Prefs => prefs(ui, app, f, t),
            Dialog::Help => help(ui, app, f, t),
            Dialog::Transpose => transpose(ui, app, f, t),
            Dialog::Tuplet => {
                ui.horizontal(|ui| {
                    number(ui, "Notes", &mut f.n, 2.0..=64.0, 0.08, "");
                    ui.label("notes in the time of");
                    number(ui, "In the time of", &mut f.m, 1.0..=64.0, 0.08, "");
                });
                note(ui, t, "Select a note to divide it, or start writing and choose the value of one note first.");
                ui.add_space(8.0);
                let ok = main_button(ui, t, "Write tuplet", true);
                if ok {
                    app.dialog = None;
                    app.tuplet(f.n.round() as u16, f.m.round() as u16);
                }
                false
            }
            Dialog::Time => time(ui, app, f, t),
            Dialog::Key => key(ui, app, f, t),
            Dialog::Backups => backups(ui, app, t),
            Dialog::AddBars => {
                line(ui, t, "How many", |ui| number(ui, "How many bars", &mut f.bars, 1.0..=500.0, 0.2, ""));
                ui.radio_value(&mut f.at_end, true, "At the end of the score");
                ui.radio_value(&mut f.at_end, false, "Before the selected bar");
                ui.add_space(8.0);
                let ok = main_button(ui, t, "Add bars", true);
                if ok {
                    app.insert_bars(f.bars.round() as usize, f.at_end);
                }
                ok
            }
            Dialog::Report { lines, .. } => {
                ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    for l in lines {
                        ui.horizontal_top(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(8.0, 16.0), Sense::hover());
                            ui.painter().rect_filled(Rect::from_center_size(r.center(), vec2(5.0, 5.0)), 0.0, t.red);
                            ui.add(Label::new(l).wrap());
                        });
                    }
                });
                ui.add_space(8.0);
                main_button(ui, t, "Continue", true)
            }
            Dialog::Unsaved(next) => {
                ui.label(format!("“{}” has changes that aren't saved.", app.title()));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if main_button(ui, t, "Save", true) && app.save() {
                        app.dialog = None;
                        app.go_on(next);
                    }
                    if ui.button("Don't save").clicked() {
                        app.dialog = None;
                        app.saved = app.score.clone();
                        app.go_on(next);
                    }
                    if ui.button("Cancel").clicked() {
                        app.dialog = None;
                    }
                });
                false
            }
            Dialog::ChangeInstrument => {
                note(ui, t, "The player changes from the selected bar onwards. The key and the written notes follow the new instrument.");
                let mut done = false;
                if let (Some(def), Some((st, bar, _))) = (picker(ui, t, &mut f.query, 300.0), app.anchor()) {
                    app.edit("Change instrument", |s| {
                        let same = bar > 0 && s.instr_at(st, bar - 1).key == def.key;
                        if bar == 0 {
                            let id = s.staves[st].player;
                            let i = def.instrument();
                            s.players.iter_mut().filter(|p| p.id == id).for_each(|p| p.instr = i.clone());
                        }
                        // Every staff of the player changes together.
                        let id = s.staves[st].player;
                        for q in 0..s.staves.len() {
                            if s.staves[q].player == id && s.staves[q].mirror.is_none() {
                                s.cell_mut(q, bar).instr = (bar > 0 && !same).then(|| def.instrument());
                            }
                        }
                    });
                    done = true;
                }
                if let Some((st, bar, _)) = app.anchor() {
                    if app.s().cell(st, bar).instr.is_some() && ui.button("Remove the change in this bar").clicked() {
                        app.edit("Remove instrument change", |s| s.cell_mut(st, bar).instr = None);
                        done = true;
                    }
                }
                done
            }
            Dialog::Status => {
                note(ui, t, "“Basic” means it works within the limits described. “Planned” means it isn't there yet.");
                ScrollArea::vertical().max_height((ui.ctx().screen_rect().height() - 200.0).min(430.0)).show(ui, |ui| {
                    for (st, name, about) in STATUS {
                        ui.horizontal_top(|ui| {
                            let (c, fg) = match *st {
                                "Works" => (t.text, t.pane),
                                "Basic" => (t.ochre, t.pane),
                                _ => (t.red, t.on_red),
                            };
                            let (r, _) = ui.allocate_exact_size(vec2(58.0, 18.0), Sense::hover());
                            ui.painter().rect_filled(r, 0.0, c);
                            ui.painter().text(r.center(), Align2::CENTER_CENTER, st, bold(12.5), fg);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(format!("{name} ({})", st.to_lowercase())).font(bold(14.5)));
                                note(ui, t, about);
                            });
                        });
                    }
                });
                false
            }
            Dialog::Recover(list) => {
                ui.label("VillaWolf didn't close properly last time. These copies were kept for you:");
                for p in list {
                    let s = files::load(p);
                    let name = s.as_ref().map(|s| if s.meta.title.is_empty() { "Untitled".to_string() } else { s.meta.title.clone() });
                    ui.horizontal(|ui| match (s.clone(), name) {
                        (Ok(s), Ok(n)) => {
                            ui.label(RichText::new(&n).font(bold(15.0)));
                            if ui.button("Open").clicked() {
                                app.open_score(s, None, false);
                                // It stays on disk until this session has its own copy.
                                files::Session::forget(p);
                                app.say("Recovered. Save it to keep it.");
                            }
                            if ui.button("Discard").clicked() {
                                files::Session::forget(p);
                                let rest: Vec<_> = list.iter().filter(|x| *x != p).cloned().collect();
                                app.dialog = (!rest.is_empty()).then_some(Dialog::Recover(rest));
                            }
                        }
                        _ => {
                            ui.label("One copy can't be read.");
                            if ui.button("Discard").clicked() {
                                files::Session::forget(p);
                                app.dialog = None;
                            }
                        }
                    });
                }
                note(ui, t, "Closing this window keeps the copies for next time.");
                false
            }
        };
    });
    // Escape belongs to the shortcut catcher while it waits.
    let out = r.should_close() && f.catching.is_none() && !matches!(d, Dialog::Unsaved(_));
    if (close || out) && app.dialog.as_ref() == Some(&d) {
        if d == Dialog::Prefs {
            app.prefs.save();
        }
        app.dialog = None;
    }
}

fn new(ui: &mut Ui, app: &mut App, f: &mut Form, t: &Theme) -> bool {
    let mut made = false;
    ui.columns(2, |c| {
        let ui = &mut c[0];
        look::caption(ui, t, "Start from");
        ScrollArea::vertical().max_height(330.0).auto_shrink([false, false]).show(ui, |ui| {
            for (i, x) in TEMPLATES.iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
                let on = f.template == i;
                resp.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, on, format!("{}: {}", x.name, x.about)));
                let (bg, fg, dim) = if on { (t.red, t.on_red, t.on_red) } else if resp.hovered() { (t.hover, t.text, t.dim) } else { (t.raised, t.text, t.dim) };
                ui.painter().rect_filled(r, 0.0, bg);
                ui.painter().text(r.left_top() + vec2(10.0, 4.0), Align2::LEFT_TOP, x.name, bold(16.0), fg);
                ui.painter().text(r.left_top() + vec2(10.0, 23.0), Align2::LEFT_TOP, x.about, narrow(13.5), dim);
                if resp.has_focus() {
                    ui.painter().rect_stroke(r, 0.0, Stroke::new(2.0_f32, t.text), StrokeKind::Inside);
                }
                if resp.clicked() {
                    f.template = i;
                    f.players = x.players.to_vec();
                }
            }
        });
        let ui = &mut c[1];
        field(ui, t, "Title", &mut f.title);
        field(ui, t, "Composer", &mut f.composer);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label("Time");
            time_picker(ui, f);
        });
        ui.horizontal(|ui| {
            ui.label("Key");
            key_picker(ui, f);
        });
        ui.horizontal(|ui| {
            ui.label("Tempo");
            number(ui, "Beats per minute", &mut f.bpm, 20.0..=400.0, 0.5, "");
            ui.label("beats a minute");
        });
        ui.horizontal(|ui| {
            number(ui, "Number of bars", &mut f.bars, 1.0..=999.0, 0.2, "");
            ui.label("bars, starting with");
            number(ui, "Pickup in quarter notes", &mut f.pickup, 0.0..=8.0, 0.03, "");
            f.pickup = (f.pickup * 2.0).round() / 2.0;
            ui.label("beats of pickup");
        });
        ui.add_space(4.0);
        look::caption(ui, t, &format!("Players ({})", f.players.len()));
        ScrollArea::vertical().id_salt("chosen").max_height(96.0).auto_shrink([false, true]).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let mut gone = None;
                for (i, k) in f.players.iter().enumerate() {
                    let n = def(k).map_or(*k, |d| d.name);
                    if ui.push_id(i, |ui| ui.small_button(format!("{} ×", crate::staffdraw::pretty(n)))).inner.on_hover_text("Leave out").clicked() {
                        gone = Some(i);
                    }
                }
                if let Some(i) = gone {
                    f.players.remove(i);
                }
            });
        });
        ui.menu_button("Add a player", |ui| {
            ui.set_width(230.0);
            if let Some(d) = picker(ui, t, &mut f.query, 220.0) {
                f.players.push(d.key);
            }
        });
        ui.add_space(8.0);
        if main_button(ui, t, "Create score", !f.players.is_empty()) {
            let ts = TimeSig { num: f.num as u8, den: f.den, symbol: false };
            let mut s = blank(f.title.trim(), f.composer.trim(), &f.players, f.bars.round() as usize, ts, f.key, f.bpm.round());
            let p = (f.pickup as f64 * Q as f64) as Tick;
            if p > 0 && p < ts.ticks() {
                s.bar_mut(0).len = Some(p);
            }
            app.open_score(s, None, false);
            app.start_input();
            made = true;
        }
    });
    made
}

fn players(ui: &mut Ui, app: &mut App, f: &mut Form, t: &Theme) -> bool {
    ui.columns(2, |c| {
        let ui = &mut c[0];
        look::caption(ui, t, "In this score");
        ScrollArea::vertical().id_salt("have").max_height(400.0).auto_shrink([false, false]).show(ui, |ui| {
            let list = app.s().players.clone();
            for (i, p) in list.iter().enumerate() {
                ui.push_id(p.id, |ui| {
                    ui.horizontal(|ui| {
                        let mut name = p.instr.name.clone();
                        let r = ui.add(TextEdit::singleline(&mut name).desired_width(150.0));
                        r.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, "Name of the player"));
                        let mut ab = p.instr.abbr.clone();
                        let r2 = ui.add(TextEdit::singleline(&mut ab).desired_width(48.0));
                        r2.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, "Short name"));
                        if r.changed() || r2.changed() {
                            app.edit_smooth("Rename player", |s| s.players.iter_mut().filter(|q| q.id == p.id).for_each(|q| (q.instr.name, q.instr.abbr) = (name.clone(), ab.clone())));
                        }
                        for (icon, name, ok) in [("up", "Move up", i > 0), ("down", "Move down", i + 1 < list.len()), ("clear", "Remove", list.len() > 1)] {
                            if chip(ui, t, Chip { icon: Icon::Line(icon), label: "", name: &format!("{name}: {}", p.instr.name), tip: name.into(), on: false, enabled: ok, size: vec2(24.0, 22.0) }).clicked() {
                                app.select(Sel::None);
                                app.caret = None;
                                match icon {
                                    "clear" => {
                                        app.edit("Remove player", |s| s.remove_player(p.id));
                                        app.say(&format!("Removed {}. Undo brings the music back.", p.instr.name));
                                    }
                                    _ => app.edit("Move player", |s| s.move_player(p.id, icon == "up")),
                                }
                            }
                        }
                    });
                    if app.score.as_ref().map_or(true, |s| s.player(p.id).is_none()) {
                        return;
                    }
                    let st: Vec<(Id, f32, bool, Option<(usize, usize)>)> = app.s().staves.iter().filter(|s| s.player == p.id).map(|s| (s.id, s.size, s.hidden, s.ossia)).collect();
                    for (k, (id, size, hidden, ossia)) in st.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.add_space(14.0);
                            note_inline(ui, t, &ossia.map_or(format!("Staff {}", k + 1), |o| format!("Ossia, bars {}–{}", o.0 + 1, o.1)));
                            let mut pc = size * 100.0;
                            if number(ui, "Staff size", &mut pc, 40.0..=130.0, 0.5, " %") {
                                app.edit_smooth("Staff size", |s| s.staves.iter_mut().filter(|x| x.id == *id).for_each(|x| x.size = pc / 100.0));
                            }
                            if ossia.is_some() {
                                if ui.small_button("Remove").clicked() {
                                    app.select(Sel::None);
                                    app.edit("Remove ossia", |s| {
                                        s.staves.retain(|x| x.id != *id);
                                        s.spans.retain(|x| x.staff != *id);
                                    });
                                }
                            } else {
                                let mut show = !hidden;
                                if ui.checkbox(&mut show, "Shown").changed() {
                                    app.edit("Show or hide staff", |s| s.staves.iter_mut().filter(|x| x.id == *id).for_each(|x| x.hidden = !show));
                                }
                            }
                        });
                    }
                });
            }
        });
        let ui = &mut c[1];
        look::caption(ui, t, "Add a player");
        if let Some(d) = picker(ui, t, &mut f.query, 360.0) {
            app.edit(&format!("Add {}", d.name), |s| {
                s.add_player(d);
            });
            app.select(Sel::None);
            app.caret = None;
            app.say(&format!("Added {}", d.name));
        }
    });
    false
}
fn note_inline(ui: &mut Ui, t: &Theme, s: &str) {
    ui.label(RichText::new(s).font(narrow(13.5)).color(t.dim));
}

fn page(ui: &mut Ui, app: &mut App, t: &Theme) -> bool {
    let who = match app.showing {
        Showing::Full => "the full score".to_string(),
        Showing::Part(id) => app.s().parts.iter().find(|p| p.id == id).map_or(String::new(), |p| format!("the {} part", p.name)),
    };
    note(ui, t, &format!("For {who}. Changes show on the page at once."));
    let mut p = app.setup().clone();
    let old = p.clone();
    line(ui, t, "Paper", |ui| {
        let now = PAPERS.iter().find(|x| (x.1 - p.w.min(p.h)).abs() < 0.6 && (x.2 - p.w.max(p.h)).abs() < 0.6).map_or("Custom", |x| x.0);
        ComboBox::from_id_salt("paper").selected_text(now).show_ui(ui, |ui| {
            for (n, a, b) in PAPERS {
                if ui.selectable_label(n == now, n).clicked() {
                    (p.w, p.h) = if p.w > p.h { (b, a) } else { (a, b) };
                }
            }
        });
        let mut land = p.w > p.h;
        if ui.checkbox(&mut land, "Landscape").changed() {
            std::mem::swap(&mut p.w, &mut p.h);
        }
    });
    line(ui, t, "Width and height", |ui| {
        number(ui, "Paper width", &mut p.w, 90.0..=900.0, 0.5, " mm");
        number(ui, "Paper height", &mut p.h, 90.0..=1200.0, 0.5, " mm");
    });
    line(ui, t, "Margins", |ui| {
        ui.spacing_mut().interact_size.x = 48.0;
        for (i, n) in ["Top", "Right", "Bottom", "Left"].iter().enumerate() {
            number(ui, &format!("{n} margin"), &mut p.margins[i], 0.0..=60.0, 0.2, "");
        }
        note_inline(ui, t, "mm: top, right, bottom, left");
    });
    line(ui, t, "Staff height", |ui| number(ui, "Staff height", &mut p.staff_mm, 2.0..=14.0, 0.05, " mm"));
    line(ui, t, "Between staves", |ui| number(ui, "Between staves", &mut p.staff_gap, 1.0..=30.0, 0.05, " spaces"));
    line(ui, t, "Between systems", |ui| number(ui, "Between systems", &mut p.system_gap, 1.0..=60.0, 0.1, " spaces"));
    for (label, v) in [("Names, first line", &mut p.names_first), ("Names, later lines", &mut p.names_next)] {
        line(ui, t, label, |ui| {
            for (n, s) in [(Names::Full, "Full"), (Names::Short, "Short"), (Names::None, "None")] {
                ui.selectable_value(v, n, s);
            }
        });
    }
    ui.checkbox(&mut p.justify, "Spread systems to fill each page");
    ui.checkbox(&mut p.hide_empty, "Hide staves that are empty for a whole line");
    ui.checkbox(&mut p.multirest, "Join empty bars into long rests");
    if p != old {
        app.edit_setup("Page set-up", |x| *x = p);
    }
    if let (Showing::Full, false) = (app.showing, app.s().parts.is_empty()) {
        ui.add_space(6.0);
        if ui.button("Give every part this paper and these margins").clicked() {
            app.edit("Page set-up of parts", |s| {
                let f = s.setup.clone();
                s.parts.iter_mut().for_each(|p| (p.setup.w, p.setup.h, p.setup.margins) = (f.w, f.h, f.margins));
            });
        }
    }
    false
}
fn style(ui: &mut Ui, app: &mut App, t: &Theme) -> bool {
    note(ui, t, "The look of the whole score and its parts. Distances are in staff spaces, the gap between two staff lines.");
    let mut s = app.s().style.clone();
    let old = s.clone();
    ScrollArea::vertical().max_height((ui.ctx().screen_rect().height() - 250.0).min(430.0)).auto_shrink([false, true]).show(ui, |ui| {
        line(ui, t, "Text font", |ui| {
            for f in crate::draw::TEXT_FONTS {
                if ui.selectable_label(s.text_font == f, f).clicked() {
                    s.text_font = f.into();
                }
            }
        });
        let n = |ui: &mut Ui, name: &str, v: &mut f32, a: f32, b: f32, u: &str| {
            line(ui, t, name, |ui| number(ui, name, v, a..=b, (b - a) / 300.0, u));
        };
        n(ui, "Title size", &mut s.title_pt, 8.0, 60.0, " pt");
        n(ui, "Text size", &mut s.text_scale, 0.5, 2.0, " ×");
        n(ui, "Note spacing", &mut s.spacing, 0.5, 2.5, " ×");
        n(ui, "Stem length", &mut s.stem_len, 2.0, 5.0, "");
        n(ui, "Stem thickness", &mut s.stem_w, 0.04, 0.4, "");
        n(ui, "Staff line thickness", &mut s.staff_line_w, 0.04, 0.3, "");
        n(ui, "Barline thickness", &mut s.barline_w, 0.04, 0.5, "");
        n(ui, "Beam thickness", &mut s.beam_w, 0.2, 0.9, "");
        n(ui, "Slur thickness", &mut s.slur_w, 0.08, 0.5, "");
        n(ui, "Between accidentals", &mut s.acc_gap, 0.0, 1.0, "");
        n(ui, "Accidental to note", &mut s.acc_note_gap, 0.0, 1.0, "");
        n(ui, "Note to dot", &mut s.dot_gap, 0.1, 1.5, "");
        n(ui, "Rest to dot", &mut s.dot_rest_gap, 0.1, 1.5, "");
        n(ui, "Between dots", &mut s.dot_between, 0.2, 1.5, "");
        ui.checkbox(&mut s.avoid_collisions, "Move marks apart when they would collide");
        ui.checkbox(&mut s.bar_numbers, "Number the first bar of each line");
        ui.checkbox(&mut s.cautionary, "Remind of accidentals from the bar before");
    });
    if ui.button("Back to the VillaWolf style").clicked() {
        s = Style::default();
    }
    if s != old {
        app.edit_smooth("House style", |x| x.style = s);
    }
    false
}
fn meta(ui: &mut Ui, app: &mut App, t: &Theme) -> bool {
    let mut m = app.s().meta.clone();
    let mut c = false;
    for (n, v) in [("Title", &mut m.title), ("Subtitle", &mut m.subtitle), ("Composer", &mut m.composer), ("Words by", &mut m.lyricist), ("Copyright", &mut m.copyright)] {
        c |= field(ui, t, n, v);
    }
    if c {
        app.edit_smooth("Titles and credits", |s| s.meta = m);
    }
    ui.add_space(8.0);
    main_button(ui, t, "Done", true)
}

const EXPORTS: [(&str, &str, &str); 6] = [
    ("PDF", "pdf", "For printing and sharing. Exact page size, sharp at any zoom. Text in the file can't be searched."),
    ("PNG pictures", "png", "One picture per page, for slides, web pages and messages."),
    ("SVG drawings", "svg", "One vector drawing per page, for design programs."),
    ("MusicXML", "musicxml", "For other notation programs. Notes, words and most marks travel; hand-made placement, ossia staves and house style don't. A list of what was left out appears afterwards."),
    ("MIDI", "mid", "For sequencers. Holds the performance, not the notation."),
    ("Sound (WAV)", "wav", "The built-in instruments as a sound file, with your mixer settings."),
];
fn export(ui: &mut Ui, app: &mut App, f: &mut Form, t: &Theme) -> bool {
    for (i, (name, _, about)) in EXPORTS.iter().enumerate() {
        ui.radio_value(&mut f.what, i, RichText::new(*name).font(bold(15.5)));
        if f.what == i {
            ui.horizontal_top(|ui| {
                ui.add_space(22.0);
                ui.vertical(|ui| {
                    note(ui, t, about);
                    if i == 1 {
                        line(ui, t, "Resolution", |ui| number(ui, "Dots per inch", &mut f.dpi, 72.0..=1200.0, 2.0, " dpi"));
                    }
                });
            });
        }
    }
    ui.add_space(4.0);
    let parts = app.s().parts.len();
    if f.what < 3 {
        let now = match app.showing {
            Showing::Full => "Full score".to_string(),
            Showing::Part(id) => app.s().parts.iter().find(|p| p.id == id).map_or(String::new(), |p| format!("{} part", p.name)),
        };
        ui.radio_value(&mut f.every_part, false, format!("What is open now: {now}"));
        ui.add_enabled_ui(parts > 0, |ui| ui.radio_value(&mut f.every_part, true, format!("Full score and all {parts} parts, as separate files")));
    }
    ui.add_space(8.0);
    if main_button(ui, t, "Export…", true) {
        let ext = EXPORTS[f.what].1;
        if let Some(p) = pick_save(&app.title(), ext, EXPORTS[f.what].0) {
            let all = f.every_part && f.what < 3 && parts > 0;
            match run_export(app, f.what, &p, all, f.dpi) {
                Ok(lines) if lines.is_empty() => {
                    app.say("Exported");
                    return true;
                }
                Ok(lines) => app.dialog = Some(Dialog::Report { title: "Exported".into(), lines }),
                Err(e) => app.dialog = Some(Dialog::Report { title: "The export didn't finish".into(), lines: vec![e] }),
            }
        }
    }
    false
}
/// Write the chosen kind of file. Returns remarks for the person.
pub fn run_export(app: &mut App, what: usize, path: &std::path::Path, all_parts: bool, dpi: f32) -> Result<Vec<String>, String> {
    let s = app.s().clone();
    let with = |tail: &str| {
        let stem = path.file_stem().and_then(|x| x.to_str()).unwrap_or("score").to_string();
        let safe: String = tail.chars().map(|c| if "/\\:*?\"<>|".contains(c) { '-' } else { c }).collect();
        path.with_file_name(format!("{stem}{safe}.{}", EXPORTS[what].1))
    };
    match what {
        0..=2 => {
            let mut jobs: Vec<(String, View)> = vec![];
            if all_parts {
                jobs.push((String::new(), View::full(&s)));
                jobs.extend(s.parts.iter().map(|p| (format!(" - {}", p.name), View::part(&s, p))));
            } else {
                jobs.push((String::new(), View { strip: false, ..app.view() }));
            }
            let mut n = 0;
            for (tail, v) in &jobs {
                let l = layout(&s, v);
                if what == 0 {
                    files::write_safely(&with(tail), &files::pdf(&l, &s.meta.title, &s.meta.composer))?;
                    n += 1;
                    continue;
                }
                for (i, pg) in l.pages.iter().enumerate() {
                    let t = if l.pages.len() > 1 { format!("{tail} {}", i + 1) } else { tail.clone() };
                    let data = if what == 1 { files::png(pg, dpi)? } else { files::svg(pg).into_bytes() };
                    files::write_safely(&with(&t), &data)?;
                    n += 1;
                }
            }
            Ok(if n > 1 { vec![format!("{n} files were written next to each other.")] } else { vec![] })
        }
        3 => {
            let (x, notes) = crate::musicxml::export(&s);
            files::write_safely(path, x.as_bytes())?;
            Ok(if notes.is_empty() { vec![] } else { std::iter::once("The file is ready. These things have no place in MusicXML or were simplified:".to_string()).chain(notes).collect() })
        }
        4 => {
            files::write_safely(path, &files::midi(&s))?;
            Ok(files::midi_limits())
        }
        _ => {
            let p = std::sync::Arc::new(crate::perform::perform(&s));
            files::write_safely(path, &crate::sound::wav(p, app.channels(), app.prefs.volume))?;
            Ok(vec![])
        }
    }
}

fn transpose(ui: &mut Ui, app: &mut App, f: &mut Form, t: &Theme) -> bool {
    let all = app.as_range().is_none();
    note(ui, t, if all { "Nothing is selected, so the whole score will move." } else { "The selected passage will move." });
    ui.horizontal(|ui| {
        ui.selectable_value(&mut f.up, true, "Up");
        ui.selectable_value(&mut f.up, false, "Down");
    });
    line(ui, t, "Interval", |ui| {
        ComboBox::from_id_salt("int").selected_text(INTERVALS[f.interval].0).width(170.0).show_ui(ui, |ui| {
            for (i, x) in INTERVALS.iter().enumerate() {
                ui.selectable_value(&mut f.interval, i, x.0);
            }
        });
    });
    line(ui, t, "And octaves", |ui| number(ui, "Octaves", &mut f.octaves, 0.0..=4.0, 0.02, ""));
    f.octaves = f.octaves.round();
    ui.checkbox(&mut f.key_too, "Change the key signature too");
    ui.add_space(8.0);
    let ok = main_button(ui, t, "Transpose", f.interval > 0 || f.octaves > 0.0);
    if ok {
        let (_, d, c) = INTERVALS[f.interval];
        let k = if f.up { 1 } else { -1 };
        let o = f.octaves as i32;
        app.transpose(k * (d + 7 * o), k * (c + 12 * o), f.key_too);
    }
    ok
}
fn time(ui: &mut Ui, app: &mut App, f: &mut Form, t: &Theme) -> bool {
    let bar = app.bar_range().map_or(0, |r| r.0);
    note(ui, t, &format!("From bar {} to the next time signature. Notes keep their values and are re-barred; ties are added where they cross a barline.", bar + 1));
    ui.horizontal(|ui| time_picker(ui, f));
    let sym = matches!((f.num as u8, f.den), (4, 4) | (2, 2));
    if sym {
        ui.checkbox(&mut f.symbol, "Show as C or cut C");
    }
    if bar == 0 {
        line(ui, t, "Pickup bar", |ui| number(ui, "Pickup in quarter notes", &mut f.pickup, 0.0..=8.0, 0.03, " quarter notes"));
        f.pickup = (f.pickup * 2.0).round() / 2.0;
    }
    ui.add_space(8.0);
    let ok = main_button(ui, t, "Set time signature", true);
    if ok {
        let ts = TimeSig { num: f.num as u8, den: f.den, symbol: f.symbol && sym };
        let p = (f.pickup as f64 * Q as f64) as Tick;
        let empty = app.s().staves.iter().all(|s| s.cells[0].is_silent());
        app.edit("Time signature", |s| {
            s.set_time(bar, ts);
            if bar == 0 && p > 0 && p < ts.ticks() && empty {
                s.staves.iter_mut().for_each(|x| std::sync::Arc::make_mut(&mut x.cells[0]).voices = Default::default());
                s.bar_mut(0).len = Some(p);
            }
        });
        if p > 0 && !empty {
            app.warn("The pickup was left out: the first bar already holds notes. Insert an empty bar before it first.");
        }
    }
    ok
}
fn key(ui: &mut Ui, app: &mut App, f: &mut Form, t: &Theme) -> bool {
    let bar = app.bar_range().map_or(0, |r| r.0);
    note(ui, t, &format!("From bar {} to the next key signature. The notes keep their sound. Transposing players get their own key.", bar + 1));
    line(ui, t, "Key", |ui| key_picker(ui, f));
    ui.add_space(8.0);
    let ok = main_button(ui, t, "Set key signature", true);
    if ok {
        let k = f.key;
        app.edit("Key signature", |s| s.bar_mut(bar).key = Some(k));
    }
    ok
}
fn backups(ui: &mut Ui, app: &mut App, t: &Theme) -> bool {
    note(ui, t, "Each time you save, a copy is kept here, up to fifteen for every score. Opening one never touches your saved file.");
    let all = files::backups();
    if all.is_empty() {
        ui.label("There are no backups yet. The first appears when you save.");
    }
    ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
        for b in all {
            ui.push_id(&b.path, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Open").clicked() {
                        if app.dirty() {
                            app.dialog = Some(Dialog::Unsaved("file.backups.open"));
                            return;
                        }
                        match files::load(&b.path) {
                            Ok(s) => {
                                app.open_score(s, None, false);
                                app.say("This is a copy. Save it under a name to keep it.");
                            }
                            Err(e) => app.warn(&e),
                        }
                    }
                    ui.label(RichText::new(&b.name).font(bold(14.5)));
                    note_inline(ui, t, &files::date(b.when));
                });
            });
        }
    });
    false
}

fn prefs(ui: &mut Ui, app: &mut App, f: &mut Form, t: &Theme) -> bool {
    ui.horizontal(|ui| {
        for (i, n) in ["General", "Sound and MIDI", "Shortcuts"].iter().enumerate() {
            ui.selectable_value(&mut f.page, i, *n);
        }
    });
    ui.separator();
    match f.page {
        0 => {
            line(ui, t, "Colours", |ui| {
                ui.selectable_value(&mut app.prefs.dark, true, "Night");
                ui.selectable_value(&mut app.prefs.dark, false, "Day");
            });
            ui.checkbox(&mut app.prefs.dark_paper, "Dark paper on screen (print stays white)");
            line(ui, t, "Size of the interface", |ui| {
                for v in [0.8, 0.9, 1.0, 1.15, 1.3, 1.5, 1.75, 2.0] {
                    if ui.selectable_label((app.prefs.scale - v).abs() < 0.01, format!("{:.0} %", v * 100.0)).clicked() {
                        app.prefs.scale = v;
                    }
                }
            });
            ui.checkbox(&mut app.prefs.vertical, "Stack pages downwards");
            ui.separator();
            line(ui, t, "Recovery copy", |ui| {
                let mut v = app.prefs.autosave_secs as f32;
                number(ui, "Seconds between recovery copies", &mut v, 5.0..=600.0, 0.5, " seconds after a change");
                app.prefs.autosave_secs = v as u32;
            });
            ui.checkbox(&mut app.prefs.backups, "Keep the last fifteen versions of every score I save");
            note(ui, t, &format!("Settings, recovery copies and backups are in {}", files::data_dir().display()));
        }
        1 => {
            ui.checkbox(&mut app.prefs.hear_notes, "Hear notes as I write or select them");
            if let Some(p) = &app.speaker.problem {
                ui.label(RichText::new(p).color(t.ochre));
            }
            ui.separator();
            line(ui, t, "MIDI keyboard", |ui| {
                let now = app.midi_in.open.clone().unwrap_or("None".into());
                let ports = app.midi_in.ports.clone();
                ComboBox::from_id_salt("midi").selected_text(now).width(240.0).show_ui(ui, |ui| {
                    for p in std::iter::once(String::new()).chain(ports) {
                        if ui.selectable_label(app.prefs.midi_port == p, if p.is_empty() { "None" } else { &p }).clicked() {
                            app.midi_in.connect(&p, Some(ui.ctx().clone()));
                            app.prefs.midi_port = p;
                        }
                    }
                });
                if ui.button("Look again").clicked() {
                    app.midi_in.scan();
                }
            });
            if let Some(p) = &app.midi_in.problem {
                ui.label(RichText::new(p).color(t.ochre));
            } else if app.midi_in.ports.is_empty() {
                note(ui, t, "No MIDI keyboard was found. Connect one, then choose Look again.");
            }
            note(ui, t, "Press N to start writing, choose a note value, and play. Keys struck together become a chord.");
        }
        _ => {
            ui.horizontal(|ui| {
                let r = ui.add(TextEdit::singleline(&mut f.query).hint_text("Find a command").desired_width(260.0));
                r.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, "Find a command"));
                if ui.button("Restore all").clicked() {
                    app.prefs.keys.clear();
                }
                if let Some(c) = f.catching {
                    ui.label(RichText::new(format!("Press the new keys for “{}”, or Escape", commands::get(c).unwrap().name)).color(t.red));
                }
            });
            ScrollArea::vertical().max_height(360.0).auto_shrink([false, false]).show(ui, |ui| {
                Grid::new("keys").num_columns(4).striped(true).show(ui, |ui| {
                    for c in commands::search(&f.query) {
                        ui.label(c.group);
                        ui.label(c.name);
                        let now = keys_of(&app.prefs, c).join("  ");
                        let r = ui.push_id(c.id, |ui| ui.button(RichText::new(if now.is_empty() { "—" } else { &now }).font(mono(12.5)))).inner;
                        r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, format!("Shortcut for {}: {now}", c.name)));
                        if r.clicked() {
                            f.catching = Some(c.id);
                        }
                        if app.prefs.keys.contains_key(c.id) {
                            if ui.push_id((c.id, 1), |ui| ui.small_button("Restore")).inner.clicked() {
                                app.prefs.keys.remove(c.id);
                            }
                        } else if !now.is_empty() && ui.push_id((c.id, 2), |ui| ui.small_button("None")).inner.clicked() {
                            app.prefs.keys.insert(c.id.into(), String::new());
                        } else {
                            ui.label("");
                        }
                        ui.end_row();
                    }
                });
            });
        }
    }
    false
}
/// A key was pressed while a shortcut waits for one.
pub fn caught(app: &mut App, f: &mut Form, key: Option<String>) {
    let Some(id) = f.catching.take() else { return };
    let Some(k) = key else { return };
    // One key, one command: whoever had it gives it up.
    for c in commands::all() {
        let v = keys_of(&app.prefs, c);
        if c.id != id && v.contains(&k) {
            app.prefs.keys.insert(c.id.into(), v.into_iter().filter(|x| *x != k).collect::<Vec<_>>().join(" "));
            app.warn(&format!("{k} was taken from “{}”.", c.name));
        }
    }
    app.prefs.keys.insert(id.into(), k);
    app.prefs.save();
}

fn help(ui: &mut Ui, app: &mut App, f: &mut Form, t: &Theme) -> bool {
    let r = ui.add(TextEdit::singleline(&mut f.query).hint_text("Search the help and all commands").desired_width(f32::INFINITY));
    r.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, "Search the help"));
    ui.add_space(4.0);
    let q = f.query.to_lowercase();
    let hits: Vec<usize> = (0..ARTICLES.len()).filter(|&i| q.split_whitespace().all(|w| ARTICLES[i].0.to_lowercase().contains(w) || ARTICLES[i].1.to_lowercase().contains(w))).collect();
    let mut run = None;
    let h = (ui.ctx().screen_rect().height() - 220.0).min(430.0);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(180.0);
            ScrollArea::vertical().id_salt("topics").max_height(h).show(ui, |ui| {
                for &i in &hits {
                    if ui.selectable_label(f.article == i, ARTICLES[i].0).clicked() {
                        f.article = i;
                    }
                }
                if hits.is_empty() {
                    note(ui, t, "No topic mentions that. The commands on the right may help.");
                }
            });
        });
        ui.separator();
        ui.vertical(|ui| {
            ScrollArea::vertical().id_salt("text").max_height(h).auto_shrink([false, false]).show(ui, |ui| {
                let i = if hits.contains(&f.article) { Some(f.article) } else { hits.first().copied() };
                if let Some(i) = i {
                    ui.label(RichText::new(ARTICLES[i].0).font(bold(19.0)));
                    for p in ARTICLES[i].1.split('\n') {
                        ui.add(Label::new(RichText::new(p).font(narrow(15.0))).wrap());
                    }
                }
                ui.add_space(8.0);
                look::caption(ui, t, if q.is_empty() { "Every command" } else { "Commands" });
                Grid::new("cmds").num_columns(2).striped(true).show(ui, |ui| {
                    for c in commands::search(&q) {
                        if ui.add_enabled(app.can(c.id), Button::new(c.name).frame(false)).clicked() {
                            run = Some(c.id);
                        }
                        ui.label(RichText::new(keys_of(&app.prefs, c).join("  ")).font(mono(12.5)).color(t.dim));
                        ui.end_row();
                    }
                });
            });
        });
    });
    if let Some(id) = run {
        app.dialog = None;
        app.run(id);
    }
    false
}
