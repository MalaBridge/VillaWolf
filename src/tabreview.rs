//! Checking a tablature read from a PDF or a picture before it becomes a score: the page, every
//! number as it was understood, the uncertain ones marked, and the tools to put them right.

use crate::app::App;
use crate::look::{bold, chip, narrow, Chip, Icon, Theme};
use crate::tabread::found::{Beat, Found, Fret, Len};
use crate::tabread::load::{self, Progress};
use eframe::egui::*;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

/// (page, beat of the bar, note of the beat)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Pick {
    bar: usize,
    beat: usize,
    note: Option<usize>,
}
enum Stage {
    Reading(Receiver<Result<Found, String>>),
    Failed(String),
    Ready(Box<Found>),
}
pub struct Review {
    name: String,
    files: Vec<PathBuf>,
    progress: Arc<Progress>,
    stage: Stage,
    page: usize,
    zoom: f32,
    pick: Option<Pick>,
    /// Digits typed one after the other make one number.
    typed: Option<(f64, u8)>,
    all: bool,
    tex: Option<(usize, TextureHandle)>,
    /// Bring the picked number into view.
    show: bool,
}
impl Drop for Review {
    fn drop(&mut self) {
        self.progress.stop.store(true, Relaxed);
    }
}

impl Review {
    /// Start reading in the background.
    pub fn start(files: Vec<PathBuf>) -> Review {
        let progress = Arc::new(Progress::default());
        let (tx, rx) = channel();
        let (p, f) = (progress.clone(), files.clone());
        std::thread::spawn(move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| load::open(f, &p))).unwrap_or_else(|_| Err("Something on these pages stopped the reading. Please send the file along with a report, so it can be fixed.".into()));
            let _ = tx.send(r);
        });
        let name = files.first().and_then(|f| f.file_stem()).and_then(|n| n.to_str()).unwrap_or("Tablature").to_string();
        Review { name, files, progress, stage: Stage::Reading(rx), page: 0, zoom: 1.0, pick: None, typed: None, all: true, tex: None, show: false }
    }
    #[cfg(test)]
    fn with(f: Found) -> Review {
        Review { name: "Test".into(), files: vec![], progress: Default::default(), stage: Stage::Ready(Box::new(f)), page: 0, zoom: 1.0, pick: None, typed: None, all: true, tex: None, show: false }
    }
    /// Wait for the reading: for pictures of the window.
    pub fn wait(&mut self) {
        if let Stage::Reading(rx) = &self.stage {
            let r = rx.recv().unwrap_or_else(|_| Err("The reading stopped.".into()));
            self.settle(r);
        }
    }
    fn settle(&mut self, r: Result<Found, String>) {
        self.stage = match r {
            Ok(mut f) => {
                if f.title.is_empty() {
                    f.title = self.name.clone();
                }
                Stage::Ready(Box::new(f))
            }
            Err(e) => Stage::Failed(e),
        };
        self.next(1);
    }
    /// The next number to check, forwards or backwards.
    fn next(&mut self, way: i32) {
        let Stage::Ready(f) = &self.stage else { return };
        let v: Vec<Pick> = doubts(f);
        let at = self.pick.map(|p| (p.bar, p.beat, p.note));
        let hit = match (at, way > 0) {
            (None, _) => v.first(),
            (Some(a), true) => v.iter().find(|p| (p.bar, p.beat, p.note) > a).or(v.first()),
            (Some(a), false) => v.iter().rev().find(|p| (p.bar, p.beat, p.note) < a).or(v.last()),
        };
        if let Some(p) = hit.copied() {
            self.page = f.measures[p.bar].page;
            (self.pick, self.typed, self.show) = (Some(p), None, true);
        }
    }
}
fn doubts(f: &Found) -> Vec<Pick> {
    let mut v = vec![];
    for (bar, m) in f.measures.iter().enumerate() {
        for (beat, b) in m.beats.iter().enumerate() {
            v.extend(b.notes.iter().enumerate().filter(|n| n.1.doubtful()).map(|(n, _)| Pick { bar, beat, note: Some(n) }));
        }
    }
    v
}

/// Put a fret on a string where nothing was read: on the nearest beat, or a beat of its own.
fn add(f: &mut Found, bar: usize, string: u8, x: f32) -> Pick {
    let m = &mut f.measures[bar];
    let gap = m.lines.windows(2).map(|w| w[1] - w[0]).next().unwrap_or(6.0);
    let y = m.lines.get(string as usize).copied().unwrap_or(0.0);
    let new = |x: f32| Fret { string, bb: [x - 0.35 * gap, y - 0.45 * gap, x + 0.35 * gap, y + 0.45 * gap], sure: 1.0, checked: true, ..Default::default() };
    let near = m.beats.iter().enumerate().map(|(i, b)| (i, (b.x - x).abs())).min_by(|a, b| a.1.total_cmp(&b.1)).filter(|b| b.1 < 1.1 * gap).map(|b| b.0);
    let beat = near.unwrap_or_else(|| {
        let i = m.beats.iter().position(|b| b.x > x).unwrap_or(m.beats.len());
        let len = m.beats.get(i.saturating_sub(1)).and_then(|b| b.len).unwrap_or(Len::new(3, 0));
        m.beats.insert(i, Beat { x, len: Some(len), ..Default::default() });
        i
    });
    let b = &mut m.beats[beat];
    b.held = false;
    if let Some(n) = b.notes.iter().position(|n| n.string == string) {
        return Pick { bar, beat, note: Some(n) };
    }
    b.notes.push(new(b.x));
    Pick { bar, beat, note: Some(b.notes.len() - 1) }
}
/// How much of the bar its beats fill, in quarter notes, and how long the bar is.
fn filled(f: &Found, bar: usize) -> (f64, f64) {
    let t = f.measures[..=bar].iter().rev().find_map(|m| m.time).unwrap_or((4, 4));
    (f.measures[bar].beats.iter().filter_map(|b| b.len).map(|l| l.quarters()).sum(), t.0 as f64 * 4.0 / t.1 as f64)
}
fn beats(x: f64) -> String {
    let (n, r) = (x.floor(), x.fract());
    let part = [(0.0, ""), (0.25, "¼"), (0.5, "½"), (0.75, "¾")].iter().find(|p| (p.0 - r).abs() < 0.01).map(|p| p.1);
    match part {
        Some("") => format!("{n}"),
        Some(p) if n == 0.0 => p.into(),
        Some(p) => format!("{n}{p}"),
        None => format!("{x:.2}"),
    }
}

const NAMES: [&str; 6] = ["Whole", "Half", "Quarter", "Eighth", "16th", "32nd"];
const INSTRUMENTS: [(&str, &str, usize); 5] = [("guitar", "Classical guitar", 6), ("guitar-tab", "Acoustic guitar", 6), ("electric-guitar", "Electric guitar", 6), ("bass-guitar", "Electric bass", 4), ("ukulele", "Ukulele", 4)];

/// The window. True closes it.
pub fn window(ui: &mut Ui, app: &mut App, t: &Theme) -> bool {
    let Some(mut r) = app.reading.take() else { return true };
    if let Stage::Reading(rx) = &r.stage {
        if let Ok(x) = rx.try_recv() {
            r.settle(x);
        }
    }
    let mut open = false;
    let close = match &r.stage {
        Stage::Reading(_) => {
            let (done, all) = (r.progress.done.load(Relaxed), r.progress.all.load(Relaxed).max(1));
            ui.label(format!("Reading page {} of {}", (done + 1).min(all), all));
            ui.add(ProgressBar::new(done as f32 / all as f32).fill(t.red).desired_height(10.0));
            ui.label(RichText::new("Everything happens on this computer; nothing is sent anywhere.").font(narrow(13.5)).color(t.dim));
            ui.add_space(8.0);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(150));
            ui.button("Cancel").clicked()
        }
        Stage::Failed(e) => {
            ui.add(Label::new(e).wrap());
            ui.add_space(8.0);
            ui.button("Close").clicked()
        }
        Stage::Ready(_) => {
            check(ui, &mut r, t, &mut open)
        }
    };
    if open {
        if let Stage::Ready(f) = &r.stage {
            let s = crate::tabscore::build(f);
            app.open_score(s, None, false);
            if let Some(p) = r.files.first().filter(|_| r.files.len() == 1) {
                app.remember(p.clone());
            }
            app.say("The tablature is open as a new score. The original file was not changed.");
        }
        return true;
    }
    if !close {
        app.reading = Some(r);
    }
    close
}

fn check(ui: &mut Ui, r: &mut Review, t: &Theme, open: &mut bool) -> bool {
    let Stage::Ready(f) = &r.stage else { return true };
    let (left, count, bars, pages) = (f.doubts(), f.count(), f.measures.len(), f.pages.len());
    let odd = f.measures.iter().filter(|m| !m.rhythm_sure && !m.blank).count();
    let mut s = format!("{count} fret numbers in {bars} bars. ");
    s += &match left { 0 => "None of them is in doubt.".to_string(), 1 => "One should be checked: it is marked in yellow.".into(), n => format!("{n} should be checked: they are marked in yellow.") };
    if odd > 0 {
        s += &format!(" In {odd} {} the note lengths are partly a guess: look for the yellow line above.", if odd == 1 { "bar" } else { "bars" });
    }
    f.notes.iter().for_each(|n| s += &format!(" {n}"));
    ui.add(Label::new(s).wrap());
    if f.scanned {
        ui.add(Label::new(RichText::new("Reading from a picture is experimental: compare the whole result with the page. Handwriting can't be read, and small, blurred or strongly compressed pictures give more mistakes.").font(narrow(13.5)).color(t.dim)).wrap());
    }
    ui.add_space(4.0);
    let mut way = 0;
    let mut close = false;
    ui.horizontal(|ui| {
        let b = |ui: &mut Ui, label: &str, name: &str, tip: &str, enabled: bool| chip(ui, t, Chip { icon: Icon::None, label, name, tip: tip.into(), on: false, enabled, size: vec2(30.0, 28.0) }).clicked();
        if b(ui, "‹", "Previous page", "Previous page", r.page > 0) {
            (r.page, r.pick) = (r.page - 1, None);
        }
        ui.label(format!("Page {} of {pages}", r.page + 1));
        if b(ui, "›", "Next page", "Next page", r.page + 1 < pages) {
            (r.page, r.pick) = (r.page + 1, None);
        }
        ui.add_space(8.0);
        if b(ui, "−", "Smaller", "Smaller", r.zoom > 0.7) {
            r.zoom /= 1.25;
        }
        if b(ui, "+", "Larger", "Larger", r.zoom < 3.0) {
            r.zoom *= 1.25;
        }
        ui.add_space(8.0);
        if b(ui, "Previous to check", "Previous number to check", "Go back to the last number in doubt   [Shift+Tab]", left > 0) {
            way = -1;
        }
        if b(ui, "Next to check", "Next number to check", "Go on to the next number in doubt   [Tab]", left > 0) {
            way = 1;
        }
        ui.add_space(8.0);
        ui.checkbox(&mut r.all, "Show what was read").on_hover_text("Writes every number over the page as it was understood");
    });
    // The window has the keyboard: digits write, Delete removes, Tab goes on, Enter agrees.
    let focus = ui.memory(|m| m.focused());
    let free = focus.is_none_or(|id| text_edit::TextEditState::load(ui.ctx(), id).is_none());
    if free && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        r.pick = None;
    }
    if free {
        ui.input_mut(|i| {
            if i.consume_key(Modifiers::SHIFT, Key::Tab) {
                way = -1;
            } else if i.consume_key(Modifiers::NONE, Key::Tab) {
                way = 1;
            }
        });
        keys(ui, r, &mut way);
    }
    if way != 0 {
        r.next(way);
    }
    ui.add_space(4.0);
    let h = (ui.ctx().screen_rect().height() - 80.0 - (ui.cursor().top() - ui.min_rect().top()) - 60.0).max(160.0);
    ui.horizontal_top(|ui| {
        let w = ui.available_width() - 216.0;
        ui.allocate_ui(vec2(w, h), |ui| page(ui, r, t));
        ui.add_space(8.0);
        ui.vertical(|ui| ScrollArea::vertical().id_salt("tab side").max_height(h).auto_shrink([false, false]).show(ui, |ui| side(ui, r, t)));
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        *open = crate::dialogs::main_button(ui, t, "Open as a score", true);
        close = ui.button("Cancel").clicked();
        ui.label(RichText::new("Everything can still be changed in the score.").font(narrow(13.5)).color(t.dim));
    });
    close
}

fn keys(ui: &mut Ui, r: &mut Review, way: &mut i32) {
    let Some(p) = r.pick else { return };
    let now = ui.input(|i| i.time);
    let mut digit = None;
    let (mut kill, mut agree) = (false, false);
    ui.input_mut(|i| {
        i.events.retain(|e| match e {
            Event::Text(s) if s.len() == 1 && s.as_bytes()[0].is_ascii_digit() => {
                digit = Some(s.as_bytes()[0] - b'0');
                false
            }
            _ => true,
        });
        kill = i.consume_key(Modifiers::NONE, Key::Delete) || i.consume_key(Modifiers::NONE, Key::Backspace);
        agree = i.consume_key(Modifiers::NONE, Key::Enter);
    });
    let Stage::Ready(f) = &mut r.stage else { return };
    let Some(b) = f.measures.get_mut(p.bar).and_then(|m| m.beats.get_mut(p.beat)) else { return };
    let Some(ix) = p.note.filter(|n| *n < b.notes.len()) else { return };
    if let Some(d) = digit {
        let n = &mut b.notes[ix];
        let v = r.typed.filter(|t| now - t.0 < 1.2 && t.1 * 10 + d <= 36).map_or(d, |t| t.1 * 10 + d);
        (n.fret, n.dead, n.checked) = (v, false, true);
        r.typed = Some((now, v));
    } else if kill {
        b.notes.remove(ix);
        r.pick = Some(Pick { note: None, ..p });
        r.typed = None;
    } else if agree {
        b.notes[ix].checked = true;
        *way = 1;
    }
}

fn page(ui: &mut Ui, r: &mut Review, t: &Theme) {
    let Stage::Ready(f) = &mut r.stage else { return };
    let Some(leaf) = f.pages.get(r.page) else { return };
    if r.tex.as_ref().is_none_or(|x| x.0 != r.page) {
        let p = &leaf.picture;
        let img = ColorImage::from_gray([p.w, p.h], &p.px);
        r.tex = Some((r.page, ui.ctx().load_texture("tablature page", img, TextureOptions::LINEAR)));
    }
    let size = ui.available_size();
    let k = (size.x - 14.0) / leaf.w.max(1.0) * r.zoom;
    let whole = vec2(leaf.w, leaf.h) * k;
    // The paper stays white in both themes: it is a picture of paper.
    let (ink, doubt, red) = (Color32::from_rgb(0, 96, 120), Color32::from_rgb(255, 205, 40), t.red);
    ScrollArea::both().id_salt(("tab page", r.page)).max_height(size.y).max_width(size.x).auto_shrink([false, false]).show(ui, |ui| {
        let (rect, resp) = ui.allocate_exact_size(whole, Sense::click());
        resp.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, format!("Page {} with the numbers as they were read", r.page + 1)));
        let p = ui.painter_at(rect.intersect(ui.clip_rect()));
        if let Some((_, x)) = &r.tex {
            p.image(x.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        let to = |x: f32, y: f32| rect.min + vec2(x, y) * k;
        let hover = resp.hover_pos();
        let mut under: Option<Pick> = None;
        let mut spot: Option<(usize, u8, f32)> = None;
        for (bar, m) in f.measures.iter().enumerate().filter(|m| m.1.page == r.page) {
            let box_ = Rect::from_min_max(to(m.bb[0], m.bb[1]), to(m.bb[2], m.bb[3]));
            if !m.rhythm_sure && !m.blank {
                p.line_segment([box_.left_top() + vec2(4.0, -5.0), box_.right_top() + vec2(-4.0, -5.0)], Stroke::new(4.0_f32, doubt));
            }
            let gap = m.lines.windows(2).map(|w| (w[1] - w[0]) * k).next().unwrap_or(10.0);
            for (beat, b) in m.beats.iter().enumerate() {
                if r.pick.is_some_and(|x| (x.bar, x.beat) == (bar, beat)) {
                    p.rect_filled(Rect::from_x_y_ranges(to(b.x, 0.0).x - 0.55 * gap..=to(b.x, 0.0).x + 0.55 * gap, box_.y_range()).expand2(vec2(0.0, 0.5 * gap)), 2.0, red.gamma_multiply(0.14));
                }
                for (i, n) in b.notes.iter().enumerate() {
                    let q = Rect::from_min_max(to(n.bb[0], n.bb[1]), to(n.bb[2], n.bb[3])).expand(2.0);
                    let on = r.pick == Some(Pick { bar, beat, note: Some(i) });
                    if hover.is_some_and(|h| q.expand(2.0).contains(h)) {
                        under = Some(Pick { bar, beat, note: Some(i) });
                    }
                    if on && r.show {
                        ui.scroll_to_rect(q.expand(60.0), Some(Align::Center));
                    }
                    let text = if n.dead { "x".into() } else { n.fret.to_string() };
                    let font = FontId::proportional((q.height() * 0.95).clamp(9.0, 40.0));
                    if n.doubtful() {
                        p.rect_filled(q, 2.0, doubt);
                    } else if r.all || n.checked || on {
                        p.rect_filled(q, 2.0, Color32::from_rgb(222, 240, 244));
                    }
                    if n.doubtful() || r.all || n.checked || on {
                        p.text(q.center(), Align2::CENTER_CENTER, text, font, if n.doubtful() { Color32::BLACK } else { ink });
                    }
                    if on {
                        p.rect_stroke(q.expand(2.0), 2.0, Stroke::new(2.0_f32, red), StrokeKind::Outside);
                    }
                }
            }
            // An empty place on a string can take a number that was missed.
            if let Some(h) = hover.filter(|h| box_.expand2(vec2(0.0, 0.5 * gap)).contains(*h)) {
                let string = m.lines.iter().enumerate().map(|(i, y)| (i, (to(0.0, *y).y - h.y).abs())).min_by(|a, b| a.1.total_cmp(&b.1));
                if let Some((s, _)) = string.filter(|s| s.1 < 0.5 * gap) {
                    spot = Some((bar, s as u8, (h.x - rect.left()) / k));
                }
            }
        }
        r.show = false;
        if let (None, Some((bar, s, x))) = (under, spot) {
            let c = to(x, f.measures[bar].lines[s as usize]);
            p.circle_stroke(c, 6.0, Stroke::new(1.5_f32, red));
            p.text(c + vec2(10.0, -10.0), Align2::LEFT_BOTTOM, "+", bold(18.0), red);
        }
        if resp.clicked() {
            r.typed = None;
            r.pick = match (under, spot) {
                (Some(u), _) => Some(u),
                (_, Some((bar, s, x))) => Some(add(f, bar, s, x)),
                _ => None,
            };
        }
        if under.is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
    });
}

fn side(ui: &mut Ui, r: &mut Review, t: &Theme) {
    ui.set_width(200.0);
    let mut way = 0;
    let Stage::Ready(f) = &mut r.stage else { return };
    let head = |ui: &mut Ui, s: &str| {
        ui.label(RichText::new(s).font(bold(15.0)).color(t.text));
    };
    match r.pick.filter(|p| f.measures.get(p.bar).is_some_and(|m| p.beat < m.beats.len())) {
        Some(p) => {
            let (sum, full) = filled(f, p.bar);
            head(ui, &format!("Bar {}", p.bar + 1));
            let b = &mut f.measures[p.bar].beats[p.beat];
            if let Some(ix) = p.note.filter(|n| *n < b.notes.len()) {
                let mut gone = false;
                let n = &mut b.notes[ix];
                ui.label(format!("String {}", n.string + 1));
                ui.horizontal(|ui| {
                    ui.label("Fret");
                    let mut v = n.fret as f32;
                    if crate::panes::number(ui, "Fret", &mut v, 0.0..=36.0, 0.1, "") {
                        (n.fret, n.dead, n.checked) = (v.round() as u8, false, true);
                    }
                    if ui.checkbox(&mut n.dead, "Muted (x)").changed() {
                        n.checked = true;
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button("It is right").on_hover_text("Take the mark off and go on   [Enter]").clicked() {
                        n.checked = true;
                        way = 1;
                    }
                    gone = ui.button("Delete").on_hover_text("Remove this number   [Delete]").clicked();
                });
                if gone {
                    b.notes.remove(ix);
                    r.pick = Some(Pick { note: None, ..p });
                }
            } else {
                ui.label("A rest, or a note held from before.");
            }
            ui.add_space(6.0);
            head(ui, "Length");
            let mut l = b.len.unwrap_or(Len::new(2, 0));
            let was = l;
            ComboBox::from_id_salt("tab length").selected_text(NAMES[l.base.clamp(0, 5) as usize]).width(100.0).show_ui(ui, |ui| {
                NAMES.iter().enumerate().for_each(|(i, n)| {
                    ui.selectable_value(&mut l.base, i as i8, *n);
                });
            });
            ui.horizontal(|ui| {
                let (mut dot, mut three) = (l.dots > 0, l.tup == Some((3, 2)));
                if ui.checkbox(&mut dot, "Dotted").changed() {
                    l.dots = dot as u8;
                }
                if ui.checkbox(&mut three, "Triplet").changed() {
                    l.tup = three.then_some((3, 2));
                }
            });
            if l != was {
                b.len = Some(l);
                let (sum, full) = filled(f, p.bar);
                f.measures[p.bar].rhythm_sure |= (sum - full).abs() < 0.01;
            }
            if ui.button("Remove this beat").clicked() {
                f.measures[p.bar].beats.remove(p.beat);
                r.pick = None;
            }
            if (sum - full).abs() > 0.01 && !f.measures[p.bar].upbeat {
                ui.add(Label::new(RichText::new(format!("This bar holds {} quarter notes of {}. VillaWolf evens it out with rests or shorter notes when you open the score.", beats(sum), beats(full))).font(narrow(13.5)).color(t.dim)).wrap());
            }
        }
        None => {
            head(ui, "Correcting");
            ui.add(Label::new(RichText::new("Click a number to change or delete it, or type the fret. Click an empty place on a string to add a number that was missed.").font(narrow(13.5)).color(t.dim)).wrap());
        }
    }
    if !f.others.is_empty() {
        ui.add_space(12.0);
        head(ui, "Instrument on the page");
        let label = |f: &Found, i: usize| format!("{}{}: {} strings, {} notes", if i == 0 { "This one" } else { "Other " }, if i == 0 { String::new() } else { i.to_string() }, f.tuning.len(), f.count());
        let mut to = None;
        ComboBox::from_id_salt("tab part").selected_text(label(f, 0)).width(190.0).show_ui(ui, |ui| {
            for (i, o) in f.others.iter().enumerate() {
                if ui.selectable_label(false, label(o, i + 1)).clicked() {
                    to = Some(i);
                }
            }
        });
        ui.add(Label::new(RichText::new("Several instruments play together here. The score gets the one you choose.").font(narrow(13.5)).color(t.dim)).wrap());
        if let Some(i) = to {
            f.swap(i);
            r.pick = None;
        }
    }
    ui.add_space(12.0);
    head(ui, "Title");
    let e = ui.add(TextEdit::singleline(&mut f.title).desired_width(190.0));
    e.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, "Title"));
    ui.add_space(6.0);
    head(ui, "Instrument");
    let strings = f.tuning.len();
    let now = INSTRUMENTS.iter().find(|i| i.0 == f.instr).map_or("Electric guitar", |i| i.1);
    let was = f.instr.clone();
    ComboBox::from_id_salt("tab instrument").selected_text(now).width(180.0).show_ui(ui, |ui| {
        for (k, name, n) in INSTRUMENTS.iter().filter(|i| i.2 == 4 && strings <= 5 || i.2 == 6 && strings > 5) {
            let _ = n;
            ui.selectable_value(&mut f.instr, k.to_string(), *name);
        }
    });
    if f.instr != was && !f.tuning_read && strings == 4 {
        f.tuning = if f.instr == "ukulele" { vec![69, 64, 60, 67] } else { vec![43, 38, 33, 28] };
    }
    let names: Vec<&str> = f.tuning.iter().rev().map(|n| ["C", "C♯", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B"][*n as usize % 12]).collect();
    let mut s = format!("Strings {}", names.join(" "));
    if f.capo > 0 {
        s += &format!(", capo {}", f.capo);
    }
    ui.label(s);
    if !f.tuning_read {
        ui.add(Label::new(RichText::new("The page names no tuning, so this is the usual one. Tuning and capo changes it later.").font(narrow(13.5)).color(t.dim)).wrap());
    }
    if way != 0 {
        r.next(way);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tabread::found::{Leaf, Measure};
    use crate::tabread::sheet::Picture;

    fn made() -> Found {
        let n = |string, fret, sure, x: f32| Fret { string, fret, sure, bb: [x - 3.0, 97.0 + 10.0 * string as f32, x + 3.0, 103.0 + 10.0 * string as f32], ..Default::default() };
        let b = |x, notes| Beat { x, len: Some(Len::new(1, 0)), notes, ..Default::default() };
        let m = Measure { bb: [50.0, 100.0, 250.0, 150.0], lines: (0..6).map(|i| 100.0 + 10.0 * i as f32).collect(), time: Some((4, 4)), rhythm_sure: true, beats: vec![b(80.0, vec![n(0, 1, 0.5, 80.0), n(2, 2, 1.0, 80.0)]), b(160.0, vec![n(1, 3, 0.5, 160.0)])], ..Default::default() };
        Found { tuning: vec![64, 59, 55, 50, 45, 40], instr: "guitar".into(), measures: vec![m], pages: vec![Leaf { w: 300.0, h: 400.0, picture: Picture { w: 300, h: 400, px: vec![255; 120000] } }], ..Default::default() }
    }
    fn frame(a: &mut App, ctx: &Context, events: Vec<Event>) -> bool {
        let mut closed = false;
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))), events, ..Default::default() };
        let _ = ctx.run(input, |ctx| {
            CentralPanel::default().show(ctx, |ui| closed = window(ui, a, &Theme::DAY));
        });
        closed
    }
    fn key(key: Key) -> Event {
        Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }
    }
    fn fret(a: &App, beat: usize, n: usize) -> Fret {
        let Some(Review { stage: Stage::Ready(f), .. }) = &a.reading else { panic!() };
        f.measures[0].beats[beat].notes[n].clone()
    }
    #[test]
    fn doubtful_numbers_are_checked_with_the_keyboard() {
        let mut a = App::new(Default::default(), true);
        let ctx = Context::default();
        crate::look::install_fonts(&ctx);
        let mut r = Review::with(made());
        r.next(1);
        assert_eq!(r.pick, Some(Pick { bar: 0, beat: 0, note: Some(0) }));
        a.reading = Some(r);
        assert!(!frame(&mut a, &ctx, vec![]));
        // Two digits make one number; Enter agrees and goes on.
        frame(&mut a, &ctx, vec![Event::Text("1".into())]);
        frame(&mut a, &ctx, vec![Event::Text("2".into())]);
        assert_eq!((fret(&a, 0, 0).fret, fret(&a, 0, 0).doubtful()), (12, false));
        frame(&mut a, &ctx, vec![key(Key::Tab)]);
        assert_eq!(a.reading.as_ref().unwrap().pick, Some(Pick { bar: 0, beat: 1, note: Some(0) }));
        frame(&mut a, &ctx, vec![key(Key::Enter)]);
        assert!(!fret(&a, 1, 0).doubtful());
        frame(&mut a, &ctx, vec![key(Key::Delete)]);
        let Stage::Ready(f) = &a.reading.as_ref().unwrap().stage else { panic!() };
        assert_eq!((f.count(), f.doubts()), (2, 0));
    }
    #[test]
    fn the_button_opens_the_score() {
        let mut a = App::new(Default::default(), true);
        let ctx = Context::default();
        crate::look::install_fonts(&ctx);
        a.reading = Some(Review::with(made()));
        frame(&mut a, &ctx, vec![]);
        // Down the left side, where the page ends and the button is.
        for y in (0..160).map(|i| 799.0 - 5.0 * i as f32) {
            let at = pos2(40.0, y);
            let press = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            frame(&mut a, &ctx, vec![Event::PointerMoved(at)]);
            frame(&mut a, &ctx, vec![press(true)]);
            if frame(&mut a, &ctx, vec![press(false)]) {
                break;
            }
        }
        assert!(a.reading.is_none());
        let s = a.score.as_ref().expect("the score is open");
        crate::edit::check_sums(s).unwrap();
        assert!(a.dirty() && s.bars.len() == 1);
    }
    #[test]
    fn a_missed_number_is_added() {
        let mut f = made();
        // On the beat that is there, and on one of its own.
        assert_eq!(add(&mut f, 0, 4, 82.0), Pick { bar: 0, beat: 0, note: Some(2) });
        assert_eq!(add(&mut f, 0, 4, 120.0), Pick { bar: 0, beat: 1, note: Some(0) });
        assert_eq!((f.measures[0].beats.len(), f.count()), (3, 5));
        assert_eq!(filled(&f, 0), (6.0, 4.0));
        crate::edit::check_sums(&crate::tabscore::build(&f)).unwrap();
    }
}
