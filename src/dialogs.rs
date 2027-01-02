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
    whammy: bool,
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
    /// The shortcut the new one takes the place of; none when it joins the others.
    instead: Option<String>,
    /// Show only the shortcuts that were changed.
    changed: bool,
    /// What the last change did to other commands.
    notice: String,
    /// Micro-Rhythm: for the whole score rather than the selection.
    whole: bool,
    copy: Copying,
    shelf: crate::symbols::Shelf,
}
/// What to copy a layout from and to.
#[derive(Default)]
struct Copying {
    /// Page numbers as people count them.
    page: f32,
    other: f32,
    pages: usize,
    from: Option<Id>,
    to: std::collections::BTreeSet<Id>,
    breaks: bool,
}
impl Form {
    /// An SVG file dropped on the window becomes a symbol, and the collection opens.
    pub fn add_svg(&mut self, app: &mut App, p: std::path::PathBuf) {
        app.dialog = Some(Dialog::Pick("Symbols"));
        self.open = app.dialog.clone();
        self.query.clear();
        self.shelf.reopen();
        self.shelf.bring(app, &[p]);
    }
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
            instead: None,
            changed: false,
            notice: String::new(),
            whole: true,
            copy: Copying::default(),
            shelf: Default::default(),
            whammy: false,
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
            let v: Vec<&Def> = CATALOG.iter().filter(|d| d.family == f && d.key != "tab-only" && (q.is_empty() || d.name.to_lowercase().contains(&q) || f.to_lowercase().contains(&q))).collect();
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
        let mut keep = Form { dpi: f.dpi, what: f.what, article: f.article, page: f.page, shelf: std::mem::take(&mut f.shelf), ..Default::default() };
        keep.shelf.reopen();
        *f = keep;
        f.open = Some(d.clone());
        f.whole = !matches!(app.sel, Sel::Range(_)) || app.caret.is_some();
        if d == Dialog::CopyPage {
            let page = app.page_here() as f32 + 1.0;
            f.copy = Copying { page, other: page + 1.0, ..Default::default() };
        }
        if let Dialog::CopyPart(id) = d {
            let s = app.s();
            let here = if let Showing::Part(p) = app.showing { Some(p) } else { None };
            let from = id.or(here).or(s.parts.first().map(|p| p.id));
            f.copy = Copying { from, to: s.parts.iter().map(|p| p.id).collect(), breaks: true, ..Default::default() };
        }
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
        Dialog::Fonts => ("Fonts", 780.0),
        Dialog::Meta => ("Titles and credits", 500.0),
        Dialog::Export => ("Export", 560.0),
        Dialog::Prefs => ("Preferences", 640.0),
        Dialog::Help => ("Help", 760.0),
        Dialog::Transpose => ("Transpose", 420.0),
        Dialog::Tuning => ("Tuning and capo", 430.0),
        Dialog::Curve => ("Bend and whammy bar", 520.0),
        Dialog::Strings => ("Choose the string", 460.0),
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
        Dialog::Keys => ("Keyboard shortcuts", 720.0),
        Dialog::Pick("Symbols") => ("Symbols", 760.0),
        Dialog::Pick(what) => (*what, 640.0),
        Dialog::Sketch => ("Draw a symbol", 640.0),
        Dialog::Fingers => ("Fingering chart", 640.0),
        Dialog::CopyPage => ("Copy page layout", 420.0),
        Dialog::CopyPart(_) => ("Copy part layout", 420.0),
        Dialog::GoTo(page) => (if *page { "Go to page" } else { "Go to bar" }, 320.0),
        Dialog::MicroRhythm => ("Micro-Rhythm", 520.0),
        Dialog::Groove => ("Sample drum groove", 520.0),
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
            Dialog::Fonts => {
                crate::fontui::window(ui, app, t);
                false
            }
            Dialog::Keys => {
                shortcuts(ui, app, f, t);
                false
            }
            Dialog::Pick("Symbols") => crate::symbols::window(ui, app, t, &mut f.shelf, &mut f.query),
            Dialog::Sketch => crate::sketch::window(ui, app, t, &mut f.shelf.sketch),
            Dialog::Fingers => crate::fingers::window(ui, app, t, &mut f.shelf.fingers),
            Dialog::Pick(what) => pick(ui, app, t, what),
            Dialog::CopyPage => copy_page(ui, app, f, t),
            Dialog::CopyPart(_) => copy_part(ui, app, f, t),
            Dialog::GoTo(page) => go_to(ui, app, f, t, *page),
            Dialog::MicroRhythm => {
                crate::micro::window(ui, app, t, &mut f.whole);
                false
            }
            Dialog::Groove => {
                crate::groove::window(ui, app, t);
                false
            }
            Dialog::Meta => meta(ui, app, t),
            Dialog::Export => export(ui, app, f, t),
            Dialog::Prefs => prefs(ui, app, f, t),
            Dialog::Help => help(ui, app, f, t),
            Dialog::Transpose => transpose(ui, app, f, t),
            Dialog::Tuning => {
                crate::tunings::window(ui, app, t);
                false
            }
            Dialog::Curve => {
                crate::fretcmd::window(ui, app, t, &mut f.whammy);
                false
            }
            Dialog::Strings => crate::strpick::window(ui, app, t),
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
                        if let (0, Some(open)) = (bar, open_strings(def.key)) {
                            let had = s.fret_view(id).unwrap_or(FretView::Both);
                            for q in s.staves.iter_mut().filter(|q| q.player == id && q.kind == StaffKind::Tab) {
                                (q.tuning, q.lines) = (open.to_vec(), open.len() as u8);
                            }
                            s.set_fret_view(id, had);
                        }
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

/// A gallery of buttons. The arrow keys move between them, Enter presses one.
fn pick(ui: &mut Ui, app: &mut App, t: &Theme, what: &str) -> bool {
    let ids: &[&str] = match what {
        "Lines" => &["span.0", "span.1", "span.2", "span.3", "span.4", "span.5", "span.6", "span.7", "span.8", "span.9", "span.10", "gliss.text", "niente.in", "niente.out", "span.11", "span.12", "span.13", "span.14", "volta.1", "volta.2", "span.18", "span.19", "span.20", "span.21", "span.22", "span.23"],
        "Clefs" => &["clef.0", "clef.1", "clef.2", "clef.3", "clef.4", "clef.5", "clef.6", "clef.7", "clef.8"],
        _ => &[],
    };
    let mut run = None;
    let w = (ui.available_width() - 12.0) / 3.0;
    let (mut first, mut focused) = (None, false);
    for row in ids.chunks(3) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for id in row {
                let c = commands::get(id).unwrap();
                let key = keys_of(&app.prefs, c).join(" or ");
                let tip = if key.is_empty() { c.name.to_string() } else { format!("{}   [{key}]", c.name) };
                let (area, resp) = ui.allocate_exact_size(vec2(w, 34.0), Sense::click());
                resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, c.name));
                ui.painter().rect_filled(area, 0.0, if resp.hovered() { t.hover } else { t.raised });
                // Signs written as words already say it all.
                if !matches!(c.icon, Icon::Word(_)) {
                    look::paint_icon(ui, c.icon, Rect::from_center_size(pos2(area.left() + 20.0, area.center().y), Vec2::splat(22.0)), t.text);
                }
                ui.painter_at(area).text(pos2(area.left() + 40.0, area.center().y), Align2::LEFT_CENTER, c.name, narrow(14.5), t.text);
                if resp.has_focus() {
                    ui.painter().rect_stroke(area, 0.0, Stroke::new(2.0_f32, t.red), StrokeKind::Inside);
                }
                focused |= resp.has_focus();
                first.get_or_insert(resp.id);
                if resp.clicked() {
                    run = Some(c.id);
                }
                resp.on_hover_text(tip);
            }
        });
        ui.add_space(3.0);
    }
    // The keyboard starts at the first one.
    let elsewhere = ui.memory(|m| m.focused()).is_some_and(|f| f != crate::canvas::canvas_id());
    if let (Some(id), false, false) = (first, focused, elsewhere) {
        ui.memory_mut(|m| m.request_focus(id));
    }
    if let Some(id) = run {
        app.dialog = None;
        app.run(id);
    }
    false
}
fn copy_page(ui: &mut Ui, app: &mut App, f: &mut Form, t: &Theme) -> bool {
    use crate::copylayout::Pages;
    // Counting pages takes a layout; the one on screen does unless it is one long line.
    app.ensure_layout();
    if app.strip {
        note(ui, t, "Switch to page view first, so that there are pages to copy.");
        return false;
    }
    let n = app.layout.pages.len();
    note(ui, t, "Other pages get as many lines, as many bars on each line and the same distances between staves. The page itself doesn't change.");
    if n < 2 {
        note(ui, t, "There is only one page here.");
        return false;
    }
    let c = &mut f.copy;
    line(ui, t, "Copy from page", |ui| number(ui, "Copy from page", &mut c.page, 1.0..=n as f32, 0.05, ""));
    c.page = c.page.round();
    ui.radio_value(&mut c.pages, 0, "To every page after it");
    ui.radio_value(&mut c.pages, 1, "To all other pages");
    ui.horizontal(|ui| {
        ui.radio_value(&mut c.pages, 2, "Only to page");
        if number(ui, "Only to page", &mut c.other, 1.0..=n as f32, 0.05, "") {
            c.pages = 2;
        }
    });
    c.other = c.other.round().clamp(1.0, n as f32);
    ui.add_space(8.0);
    let to = match c.pages {
        0 => Pages::After,
        1 => Pages::Others,
        _ => Pages::One(c.other as usize - 1),
    };
    let from = c.page as usize - 1;
    let ok = match to {
        Pages::After => from + 1 < n,
        Pages::Others => true,
        Pages::One(p) => p != from,
    };
    let go = main_button(ui, t, "Copy layout", ok);
    if go {
        app.copy_page(from, to);
    }
    go
}
fn copy_part(ui: &mut Ui, app: &mut App, f: &mut Form, t: &Theme) -> bool {
    note(ui, t, "The parts you tick get the same paper, margins, staff size and spacing.");
    let parts: Vec<(Id, String)> = app.s().parts.iter().map(|p| (p.id, p.name.clone())).collect();
    let c = &mut f.copy;
    line(ui, t, "Copy from", |ui| {
        let now = parts.iter().find(|p| Some(p.0) == c.from).map_or("", |p| &p.1);
        ComboBox::from_id_salt("copy-from").selected_text(now).width(210.0).show_ui(ui, |ui| {
            for (id, name) in &parts {
                ui.selectable_value(&mut c.from, Some(*id), name);
            }
        });
    });
    ui.horizontal(|ui| {
        look::caption(ui, t, "To");
        if ui.button("All").clicked() {
            c.to = parts.iter().map(|p| p.0).collect();
        }
        if ui.button("None").clicked() {
            c.to.clear();
        }
    });
    ScrollArea::vertical().max_height(260.0).auto_shrink([false, true]).show(ui, |ui| {
        for (id, name) in parts.iter().filter(|p| Some(p.0) != c.from) {
            let mut on = c.to.contains(id);
            if ui.checkbox(&mut on, name).changed() {
                if on { c.to.insert(*id) } else { c.to.remove(id) };
            }
        }
    });
    ui.checkbox(&mut c.breaks, "Also its breaks and staves moved by hand");
    ui.add_space(8.0);
    let ok = c.from.is_some() && c.to.iter().any(|id| Some(*id) != c.from);
    let go = main_button(ui, t, "Copy layout", ok);
    if let (true, Some(from)) = (go, c.from) {
        app.copy_part(from, &c.to, c.breaks);
    }
    go
}
fn go_to(ui: &mut Ui, app: &mut App, f: &mut Form, t: &Theme, page: bool) -> bool {
    app.ensure_layout();
    let last = if page { app.layout.pages.len() } else { app.s().bars.len() };
    let r = ui.add(TextEdit::singleline(&mut f.query).hint_text(if page { "Page number" } else { "Bar number" }).desired_width(120.0));
    r.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, if page { "Page number" } else { "Bar number" }));
    if !r.lost_focus() {
        r.request_focus();
    }
    ui.add_space(8.0);
    let n = f.query.trim().parse::<i64>().ok();
    let bar = n.and_then(|n| {
        if page {
            app.layout.pages.get((n - 1).try_into().unwrap_or(usize::MAX)).and_then(|p| p.systems.first()).map(|s| s.b0)
        } else {
            (0..last).find(|&b| crate::staffdraw::bar_number(app.s(), b).to_string() == n.to_string())
        }
    });
    let go = main_button(ui, t, "Go", bar.is_some()) || ui.input(|i| i.key_pressed(Key::Enter));
    if let (true, Some(b)) = (go, bar) {
        let staff = app.anchor().map_or(app.view().staves[0], |a| a.0);
        app.leave_writing();
        app.pick_edge(staff, b, 0, true);
        app.reveal = true;
        return true;
    }
    false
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
                    if let Some(now) = app.s().fret_view(p.id) {
                        ui.horizontal(|ui| {
                            ui.add_space(14.0);
                            for (v, name) in [(FretView::Both, "Notation + tab"), (FretView::Tab, "Tab only"), (FretView::Notation, "Notation only")] {
                                if ui.selectable_label(now == v, name).clicked() {
                                    app.set_fret_view(p.id, v);
                                }
                            }
                        });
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
                            } else if app.s().fret_view(p.id).is_none() {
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
    let bars = app.s().bars.len();
    let mut neat = p.neat.len() >= bars;
    if ui.checkbox(&mut neat, "Keep the layout organised").on_hover_text("As after Organise layout: comfortable lines, more air between families and systems, level dynamics.").changed() {
        p.neat = if neat { (0..bars).collect() } else { Default::default() };
    }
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
            ui.label(&s.text_font);
            if ui.button("Fonts…").clicked() {
                app.dialog = Some(Dialog::Fonts);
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
        ui.checkbox(&mut s.quarter_arrows, "Write quarter tones with arrows");
        ui.checkbox(&mut s.cents, "Say the cents of smaller microtones over their arrows");
        ui.checkbox(&mut s.hp_letters, "H and P over hammer-ons and pull-offs on tablature");
        ui.checkbox(&mut s.harm_touch, "Write natural harmonics where the string is touched, not where they sound");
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

const EXPORTS: [(&str, &str, &str); 7] = [
    ("PDF", "pdf", "For printing and sharing. Exact page size, sharp at any zoom. Text in the file can't be searched."),
    ("PNG pictures", "png", "One picture per page, for slides, web pages and messages."),
    ("SVG drawings", "svg", "One vector drawing per page, for design programs."),
    ("MusicXML", "musicxml", "For other notation programs. Notes, words, most marks and the page layout travel; ossia staves and linked parts don't. A list of what was left out appears afterwards."),
    ("MIDI", "mid", "For sequencers. Holds the performance, not the notation."),
    ("Sound (WAV)", "wav", "The built-in instruments as a sound file, with your mixer settings."),
    ("Guitar Pro", "gp", "For Guitar Pro 7 and 8. Frets, tunings and techniques travel; the page layout doesn't. A list of what was left out appears afterwards."),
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
    let (s, shown) = (app.whole(), app.score.clone().expect("a score is open"));
    let with = |tail: &str| {
        let stem = path.file_stem().and_then(|x| x.to_str()).unwrap_or("score").to_string();
        let safe: String = tail.chars().map(|c| if "/\\:*?\"<>|".contains(c) { '-' } else { c }).collect();
        path.with_file_name(format!("{stem}{safe}.{}", EXPORTS[what].1))
    };
    match what {
        0..=2 => {
            let mut jobs: Vec<(String, std::sync::Arc<Score>, View)> = vec![];
            if all_parts {
                jobs.push((String::new(), s.clone(), View::full(&s)));
                jobs.extend(s.parts.iter().map(|p| (format!(" - {}", p.name), std::sync::Arc::new(s.placed_for(Some(p.id))), View::part(&s, p))));
            } else {
                jobs.push((String::new(), shown.clone(), View { strip: false, ..app.view() }));
            }
            let mut n = 0;
            for (tail, s, v) in &jobs {
                let l = layout(s, v);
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
        6 => {
            let (x, notes) = crate::guitarpro::export(&s);
            files::write_safely(path, &x)?;
            Ok(std::iter::once("The file is ready. These things have no place in Guitar Pro or were simplified:".to_string()).chain(notes).collect())
        }
        _ => {
            let p = std::sync::Arc::new(crate::perform::perform_as(&shown, app.prefs.lobo));
            files::write_safely(path, &crate::sound::wav(p, app.channels(), app.prefs.volume, app.prefs.lobo_room()))?;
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
        _ => shortcuts(ui, app, f, t),
    }
    false
}
/// All shortcuts: find one by its name or its keys, change it, add another, take it away.
fn shortcuts(ui: &mut Ui, app: &mut App, f: &mut Form, t: &Theme) {
    note(ui, t, "The shortcuts follow Sibelius. Click one and press the keys you want instead, + adds another, × takes one away. The number pad always follows the keypad.");
    ui.horizontal(|ui| {
        let r = ui.add(TextEdit::singleline(&mut f.query).hint_text("Find a command or a key, such as Ctrl+K").desired_width(280.0));
        r.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, "Find a command or a key"));
        ui.selectable_value(&mut f.changed, false, "All");
        ui.selectable_value(&mut f.changed, true, format!("Changed ({})", app.prefs.keys.len()));
        if ui.add_enabled(!app.prefs.keys.is_empty(), Button::new("Restore all")).clicked() {
            app.prefs.keys.clear();
            app.prefs.save();
            f.notice = "Every shortcut is back to the way it came.".into();
        }
    });
    match f.catching {
        Some(c) => ui.label(RichText::new(format!("Press the new keys for “{}”, or Escape to leave it.", commands::get(c).unwrap().name)).color(t.red)),
        None => ui.label(RichText::new(if f.notice.is_empty() { " " } else { &f.notice }).color(t.ochre)),
    };
    // Typed keys are looked up as keys, in any order of Ctrl, Alt and Shift.
    let q = f.query.trim().to_lowercase();
    let mut list = commands::search(&f.query);
    let by_key: Vec<_> = commands::all().iter().filter(|c| !q.is_empty() && keys_of(&app.prefs, c).iter().any(|k| k.to_lowercase() == q)).collect();
    list.retain(|c| !by_key.iter().any(|x| x.id == c.id));
    list.splice(0..0, by_key);
    if q.is_empty() {
        // Kinds of command stay together.
        let mut seen: Vec<&str> = vec![];
        commands::all().iter().for_each(|c| if !seen.contains(&c.group) { seen.push(c.group) });
        list.sort_by_key(|c| seen.iter().position(|g| *g == c.group));
    }
    let own = |app: &App, id: &str| app.prefs.keys.contains_key(id);
    list.retain(|c| !f.changed || own(app, c.id));
    let h = (ui.ctx().screen_rect().height() - 260.0).clamp(160.0, 460.0);
    ScrollArea::vertical().max_height(h).auto_shrink([false, false]).show(ui, |ui| {
        if list.is_empty() {
            note(ui, t, if f.changed { "Nothing has been changed yet." } else { "No command matches." });
        }
        let names = (ui.available_width() * 0.46).min(330.0);
        let mut group = "";
        for c in list {
            if q.is_empty() && group != c.group {
                group = c.group;
                ui.add_space(6.0);
                look::caption(ui, t, group);
            }
            ui.push_id(c.id, |ui| {
                ui.horizontal_top(|ui| {
                    // Every row has the same two columns, however narrow the window.
                    ui.allocate_ui_with_layout(vec2(names, 24.0), egui::Layout::left_to_right(Align::Center), |ui| {
                        ui.set_min_size(vec2(names, 24.0));
                        ui.add(egui::Label::new(c.name).truncate())
                    });
                    ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    let now = keys_of(&app.prefs, c);
                    let wait = f.catching == Some(c.id);
                    for k in &now {
                        let r = ui.button(RichText::new(k).font(mono(12.5)));
                        r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, format!("{}: {k}. Change it", c.name)));
                        if r.clicked() {
                            (f.catching, f.instead, f.notice) = (Some(c.id), Some(k.clone()), String::new());
                        }
                        let r = ui.small_button("×").on_hover_text(format!("Take {k} away"));
                        r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, format!("{}: take {k} away", c.name)));
                        if r.clicked() {
                            let rest: Vec<String> = now.iter().filter(|x| *x != k).cloned().collect();
                            set_keys(app, c, &rest);
                        }
                    }
                    let r = ui.small_button(if wait { "press keys…" } else { "+" }).on_hover_text("Add a shortcut");
                    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, format!("{}: add a shortcut", c.name)));
                    if r.clicked() {
                        (f.catching, f.instead, f.notice) = (Some(c.id), None, String::new());
                    }
                    if own(app, c.id) && ui.small_button("Restore").clicked() {
                        // Its first keys may have gone to another command meanwhile.
                        app.prefs.keys.remove(c.id);
                        let back = keys_of(&app.prefs, c);
                        f.notice = take_from_others(app, c.id, &back);
                        app.prefs.save();
                    }
                    });
                });
            });
        }
    });
}
/// Keep the keys of a command; the ones it came with need no note.
fn set_keys(app: &mut App, c: &commands::Command, keys: &[String]) {
    app.prefs.keys.insert(c.id.into(), keys.join(" "));
    if keys_of(&Prefs::default(), c) == keys {
        app.prefs.keys.remove(c.id);
    }
    app.prefs.save();
}
/// One key, one command: whoever else has one of these gives it up. Says who did.
fn take_from_others(app: &mut App, id: &str, keys: &[String]) -> String {
    let mut said = vec![];
    for c in commands::all().iter().filter(|c| c.id != id) {
        let v = keys_of(&app.prefs, c);
        let rest: Vec<String> = v.iter().filter(|x| !keys.contains(x)).cloned().collect();
        if rest.len() < v.len() {
            set_keys(app, c, &rest);
            said.push(format!("“{}” gave up {}.", c.name, v.into_iter().filter(|x| keys.contains(x)).collect::<Vec<_>>().join(" and ")));
        }
    }
    said.join(" ")
}
/// A key was pressed while a shortcut waits for one.
pub fn caught(app: &mut App, f: &mut Form, key: Option<String>) {
    let Some(id) = f.catching.take() else { return };
    let Some(k) = key else { return };
    let c = commands::get(id).unwrap();
    if k.ends_with("Tab") || commands::normal(&k).as_ref() != Some(&k) {
        f.notice = format!("{k} can't be a shortcut. Tab moves between the buttons of a window.");
        return;
    }
    let mut keys = keys_of(&app.prefs, c);
    keys.retain(|x| *x != k);
    match keys.iter().position(|x| Some(x) == f.instead.as_ref()) {
        Some(i) => keys[i] = k.clone(),
        None => keys.push(k.clone()),
    }
    f.notice = take_from_others(app, id, &[k]);
    set_keys(app, c, &keys);
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Galleries and “Go to bar” work from the keyboard alone.
    #[test]
    fn small_windows_answer_the_keyboard() {
        let mut a = App::new(Prefs::default(), true);
        a.open_score(crate::sample::sample(), None, true);
        let mut f = Form::default();
        let ctx = Context::default();
        look::install_fonts(&ctx);
        let mut frame = |a: &mut App, events: Vec<egui::Event>| {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 700.0))), events, ..Default::default() };
            let _ = ctx.run(raw, |ctx| show(ctx, a, &mut f, &Theme::NIGHT));
        };
        let key = |key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        a.run("go.tobar");
        (0..3).for_each(|_| frame(&mut a, vec![]));
        frame(&mut a, vec![egui::Event::Text("6".into())]);
        frame(&mut a, vec![key(Key::Enter)]);
        assert!(a.dialog.is_none());
        assert_eq!(a.anchor().map(|x| x.1), Some(5));
        // The second gallery button is the crescendo.
        a.select(Sel::Range(Range { s0: 0, s1: 0, a: (4, 0), b: (5, a.s().bar_len(5)) }));
        let n = a.s().spans.len();
        a.run("pick.line");
        (0..3).for_each(|_| frame(&mut a, vec![]));
        frame(&mut a, vec![key(Key::ArrowRight)]);
        frame(&mut a, vec![]);
        frame(&mut a, vec![key(Key::Enter)]);
        assert!(a.dialog.is_none());
        assert_eq!((a.s().spans.len(), a.s().spans.last().map(|x| x.kind)), (n + 1, Some(SpanKind::Cresc)));
        a.run("pick.clef");
        (0..3).for_each(|_| frame(&mut a, vec![]));
        frame(&mut a, vec![key(Key::Escape)]);
        assert!(a.dialog.is_none());
    }
    #[test]
    fn shortcuts_can_be_changed_added_and_restored() {
        let mut a = App::new(Prefs::default(), true);
        let mut f = Form::default();
        let of = |a: &App, id: &str| keys_of(&a.prefs, commands::get(id).unwrap());
        let map = |a: &App, k: &str| commands::keymap(&a.prefs).get(k).copied();
        // Change one of two, with a key that belongs to somebody else.
        (f.catching, f.instead) = (Some("pane.mixer"), Some("M".into()));
        caught(&mut a, &mut f, Some("K".into()));
        assert_eq!(of(&a, "pane.mixer"), ["K", "Ctrl+Alt+M"]);
        assert!(of(&a, "bar.key").is_empty() && f.notice.contains("Key signature"), "{}", f.notice);
        assert_eq!((map(&a, "K"), map(&a, "M")), (Some("pane.mixer"), None));
        // Add one; Escape leaves things alone; Tab is refused.
        (f.catching, f.instead) = (Some("bar.key"), None);
        caught(&mut a, &mut f, Some("Ctrl+Alt+Shift+K".into()));
        f.catching = Some("bar.key");
        caught(&mut a, &mut f, None);
        f.catching = Some("bar.key");
        caught(&mut a, &mut f, Some("Tab".into()));
        assert_eq!(of(&a, "bar.key"), ["Ctrl+Alt+Shift+K"]);
        // Back to the key it came with: no longer a change, and the other one gives it up.
        a.prefs.keys.remove("bar.key");
        let back = of(&a, "bar.key");
        take_from_others(&mut a, "bar.key", &back);
        assert_eq!((map(&a, "K"), of(&a, "pane.mixer")), (Some("bar.key"), vec!["Ctrl+Alt+M".to_string()]));
        set_keys(&mut a, commands::get("pane.mixer").unwrap(), &["M".into(), "Ctrl+Alt+M".into()]);
        assert!(a.prefs.keys.is_empty(), "{:?}", a.prefs.keys);
    }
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
