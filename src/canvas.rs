//! The desk with the pages on it: drawing, scrolling, the mouse, the caret, the playback
//! line, and typing words straight onto the music.

use crate::align::Handle;
use crate::app::*;
use crate::commands::Ask;
use crate::draw::*;
use crate::engrave::*;
use crate::lobo::read::{Family, Inst};
use crate::look::{self, narrow, Theme};
use crate::model::*;
use crate::place::{self, Grip};
use crate::draw::Shape;
use crate::engrave::Layout;
use crate::model::TextStyle;
use eframe::egui::Id;
use eframe::egui::{self, *};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

/// Points per millimetre at 100 %.
const PT_MM: f32 = 96.0 / 25.4;
/// Tile edge in device pixels.
const TILE: i32 = 512;
/// Room between pages, in mm.
const GAP: f32 = 7.0;
pub const PAPER: [u8; 3] = [0xFC, 0xF9, 0xF1];
pub const INK: [u8; 3] = [0x14, 0x11, 0x0F];
const NIGHT_PAPER: [u8; 3] = [0x1B, 0x19, 0x17];
const NIGHT_INK: [u8; 3] = [0xEE, 0xE5, 0xD4];

struct Tile {
    hash: u64,
    tex: TextureHandle,
    used: u64,
}
#[derive(Clone)]
enum Drag {
    No,
    Pan,
    /// Passage select from this place.
    Lasso(usize, usize, Tick),
    /// A note was taken: up and down is its pitch, sideways its place.
    Note(Arc<Score>, Pos2),
    /// Selected things follow the pointer, from the score and the place where that began.
    Move(Arc<Score>, Pos2),
    /// Notes change pitch: height where it began, steps so far, what was selected then.
    Pitch(f32, i32, Sel),
    /// A bar line, the end of a system or a staff. The last one: leave everything else in place.
    Grip(Arc<Score>, Grip, Pos2, bool),
    /// The end of a line, in the layout it was taken from, and how far beside it the pointer was.
    End(Arc<Score>, Arc<Layout>, Handle, [f32; 2]),
}
/// A place on a page, in musical terms.
#[derive(Clone, Copy)]
pub struct Spot {
    pub staff: usize,
    pub bar: usize,
    pub tick: Tick,
    pub x: f32,
    /// Written pitch at this height, as staff steps.
    pub diat: i32,
    /// Distance outside the staff in spaces, 0 when on it.
    pub off: f32,
}

pub struct Canvas {
    pub zoom: f32,
    /// The last automatic fit: which, in what space, and where it put the page.
    fitted: Option<(Ask, Vec2, Vec2, f32)>,
    /// Page coordinate at the top left of the view, in mm.
    pub pan: Vec2,
    pub fit: Option<Ask>,
    pub rect: Rect,
    tiles: HashMap<(usize, i32, i32), Tile>,
    frame: u64,
    chosen: HashSet<Elem>,
    chosen_for: Option<u64>,
    drag: Drag,
    opened: u64,
    pub draw_ms: f32,
    pub tiles_drawn: usize,
    /// Set while the pointer writes notes: ghost position.
    ghost: Option<Spot>,
}
pub fn canvas_id() -> Id {
    Id::new("score canvas")
}

impl Canvas {
    pub fn new() -> Canvas {
        Canvas { fitted: None, zoom: 1.0, pan: Vec2::ZERO, fit: Some(Ask::Width), rect: Rect::NOTHING, tiles: HashMap::new(), frame: 0, chosen: HashSet::new(), chosen_for: None, drag: Drag::No, opened: 0, draw_ms: 0.0, tiles_drawn: 0, ghost: None }
    }
    fn k(&self) -> f32 {
        PT_MM * self.zoom
    }
    /// Top left of every page, in mm.
    fn spots(&self, l: &Layout, vertical: bool) -> Vec<Vec2> {
        let mut at = Vec2::ZERO;
        l.pages
            .iter()
            .map(|p| {
                let r = at;
                if vertical {
                    at.y += p.h + GAP;
                } else {
                    at.x += p.w + GAP;
                }
                r
            })
            .collect()
    }
    fn to_screen(&self, o: Vec2, x: f32, y: f32) -> Pos2 {
        self.rect.min + (o + vec2(x, y) - self.pan) * self.k()
    }
    pub fn act(&mut self, a: Ask) {
        let mid = self.rect.center();
        match a {
            Ask::ZoomIn => self.zoom_at(1.2, mid),
            Ask::ZoomOut => self.zoom_at(1.0 / 1.2, mid),
            Ask::Fit | Ask::Width => self.fit = Some(a),
            Ask::NextArea => {}
        }
    }
    pub fn zoom_by(&mut self, f: f32) {
        self.zoom_at(f, self.rect.center());
    }
    /// Page in the middle of the view, and how many there are.
    pub fn page_seen(&self, app: &App) -> (usize, usize) {
        let l = &app.layout;
        let mid = self.pan + self.rect.size() / self.k() / 2.0;
        let at = self.spots(l, app.prefs.vertical);
        let i = at.iter().zip(&l.pages).position(|(o, p)| if app.prefs.vertical { mid.y < o.y + p.h } else { mid.x < o.x + p.w }).unwrap_or(l.pages.len().max(1) - 1);
        (i + 1, l.pages.len())
    }
    /// Where an object is on the screen now.
    pub fn screen_of(&self, app: &App, e: &Elem) -> Option<Pos2> {
        let l = &app.layout;
        let at = self.spots(l, app.prefs.vertical);
        l.pages.iter().zip(&at).find_map(|(p, o)| {
            let b = p.items.iter().find(|i| i.elem.as_ref() == Some(e) && matches!(i.shape, Shape::Glyph { .. }))?.bb;
            Some(self.to_screen(*o, (b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0))
        })
    }
    /// One staff space in points.
    pub fn space(&self, app: &App) -> f32 {
        app.layout.sp * self.k()
    }
    fn zoom_at(&mut self, f: f32, at: Pos2) {
        let old = self.k();
        self.zoom = (self.zoom * f).clamp(0.12, 8.0);
        let d = at - self.rect.min;
        self.pan += d / old - d / self.k();
    }

    /// Everything about the score area for one frame.
    pub fn show(&mut self, ui: &mut Ui, app: &mut App, t: &Theme) {
        let (mut rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        // The scroll bar keeps its edge: below pages in a row, at the side of pages in a column.
        let upright = app.prefs.vertical && !app.strip;
        let mut edge = rect;
        if upright {
            rect.max.x -= crate::bar::THICK;
            edge.min.x = rect.max.x;
        } else {
            rect.max.y -= crate::bar::THICK;
            edge.min.y = rect.max.y;
        }
        // One stable identity, so keyboard focus and screen readers can find it again.
        let resp = ui.interact(rect, canvas_id(), Sense::click_and_drag()).union(resp);
        self.rect = rect;
        self.frame += 1;
        app.ensure_layout();
        let l = app.layout.clone();
        let at = self.spots(&l, app.prefs.vertical);
        if self.opened != app.opened {
            self.opened = app.opened;
            self.fit = Some(Ask::Width);
            self.pan = Vec2::ZERO;
            self.tiles.clear();
        }
        let mut moved = None;
        // A page that was fitted and not touched since follows the window as it changes size.
        if let (None, Some((f, size, pan, zoom))) = (self.fit, self.fitted) {
            if size != rect.size() && zoom == self.zoom && matches!(self.drag, Drag::No) {
                self.fit = Some(f);
                moved = (pan != self.pan && !app.strip).then_some(self.pan.y);
            }
        }
        if let Some(f) = self.fit.take() {
            if let Some(p) = l.pages.first() {
                let w = (rect.width() - 24.0) / PT_MM / p.w;
                let h = (rect.height() - 16.0) / PT_MM / p.h;
                self.zoom = if app.strip { 1.0 } else if f == Ask::Fit { w.min(h) } else { w }.clamp(0.12, 2.2);
                let page = self.page_at(&at, app, &l);
                self.pan = at[page.min(at.len() - 1)] - vec2(((rect.width() / self.k() - p.w) / 2.0).max(3.0), 3.0);
                if app.strip {
                    self.pan = vec2(-4.0, -((rect.height() / self.k() - p.h) / 2.0).max(3.0));
                }
                self.fitted = Some((f, rect.size(), self.pan, self.zoom));
                if let Some(y) = moved {
                    self.pan.y = y; // keep the line that was being read
                }
            }
        }
        if app.reveal {
            app.reveal = false;
            self.reveal(app, &l, &at);
        }
        self.pointer(ui, &resp, app, &l, &at);
        if let Some(p) = l.pages.first() {
            let starts: Vec<f32> = at.iter().map(|o| if upright { o.y } else { o.x }).collect();
            let (pan, view, size) = if upright { (self.pan.y, rect.height(), p.h) } else { (self.pan.x, rect.width(), l.pages.last().map_or(p.w, |q| q.w)) };
            if let Some(to) = crate::bar::show(ui, t, edge, upright, pan, view / self.k(), &starts, size) {
                *(if upright { &mut self.pan.y } else { &mut self.pan.x }) = to;
                ui.ctx().request_repaint();
            }
        }
        app.ensure_layout();
        let l = app.layout.clone();
        let at = self.spots(&l, app.prefs.vertical);
        self.keep_near(&l, &at);
        self.paint(ui, app, t, &l, &at);
        self.overlays(ui, app, t, &l, &at);
        self.typing(ui, app, t, &l, &at);

        if resp.has_focus() {
            ui.painter().rect_stroke(rect, 0.0, Stroke::new(2.0_f32, t.red), StrokeKind::Inside);
        }
        let words = format!("{}. {}", app.title(), app.describe());
        ui.ctx().accesskit_node_builder(canvas_id(), |b| {
            b.set_role(accesskit::Role::Document);
            b.set_label(words);
            b.set_live(accesskit::Live::Polite);
        });
        resp.context_menu(|ui| {
            for id in ["edit.copy", "edit.cut", "edit.paste", "edit.cue", "edit.repeat", "edit.delete", "pitch.transpose", "note.hide", "page.reset", "align.row", "align.column", "page.system", "bars.insert", "bars.delete"] {
                let c = crate::commands::get(id).unwrap();
                let key = crate::commands::keys_of(&app.prefs, c).into_iter().next().unwrap_or_default();
                if ui.add_enabled(app.can(id), Button::new(c.name).shortcut_text(key).frame(false)).clicked() {
                    app.run(c.id);
                    ui.close_menu();
                }
            }
        });
    }

    /// Page holding the caret or selection, for "fit".
    fn page_at(&self, _: &[Vec2], app: &App, l: &Layout) -> usize {
        app.anchor().and_then(|a| l.find(a.1)).map_or(0, |f| f.0)
    }
    /// Pages can't be scrolled out of sight.
    fn keep_near(&mut self, l: &Layout, at: &[Vec2]) {
        let (Some(p), Some(o)) = (l.pages.last(), at.last()) else { return };
        let end = *o + vec2(p.w.max(l.pages[0].w), p.h);
        let view = self.rect.size() / self.k();
        let lo = -view * 0.6;
        self.pan = self.pan.clamp(lo, (end - view * 0.4).max(lo));
    }
    /// Move the view so a place in the music can be seen.
    fn bring(&mut self, l: &Layout, at: &[Vec2], bar: usize, tick: Tick, staff: Option<usize>) {
        let Some((p, sys, sb)) = l.find(bar) else { return };
        let x = sb.x_at(tick);
        let st = staff.and_then(|s| sys.staves.iter().find(|q| q.ix == s));
        let (y0, y1) = match st {
            Some(q) => (q.y - 9.0, q.y + q.height() + 9.0),
            None => (sys.staves[0].y - 6.0, sys.staves.last().map_or(0.0, |q| q.y + q.height() + 6.0)),
        };
        let view = self.rect.size() / self.k();
        let o = at[p];
        let (a, b) = (o + vec2(x - 12.0, y0), o + vec2(x + 22.0, y1));
        if a.x < self.pan.x || b.x > self.pan.x + view.x {
            // Show the whole line when it fits, otherwise start a little before the place.
            let l0 = o.x + sys.x0 - 14.0;
            self.pan.x = if x - sys.x0 + 40.0 < view.x { l0 } else { a.x - view.x * 0.15 };
        }
        if a.y < self.pan.y {
            self.pan.y = a.y - 4.0;
        } else if b.y > self.pan.y + view.y {
            self.pan.y = (b.y - view.y + 4.0).min(a.y - 2.0);
        }
    }
    fn reveal(&mut self, app: &App, l: &Layout, at: &[Vec2]) {
        if let Some(ty) = &app.typing {
            return self.bring(l, at, ty.bar, ty.tick, Some(ty.staff));
        }
        let end = match &app.sel {
            // Growing a passage: follow its far end.
            Sel::Range(r) if app.caret.is_none() => Some((r.s1, r.b.0, (r.b.1 - 1).max(0))),
            _ => app.anchor(),
        };
        if let Some((s, b, t)) = end {
            self.bring(l, at, b, t, Some(s));
        }
    }

    // ------------------------------------------------------------ finding things

    fn to_page(&self, l: &Layout, at: &[Vec2], p: Pos2) -> Option<(usize, f32, f32)> {
        let w = self.pan + (p - self.rect.min) / self.k();
        at.iter().zip(&l.pages).position(|(o, pg)| w.x >= o.x && w.x < o.x + pg.w && w.y >= o.y && w.y < o.y + pg.h).map(|i| (i, w.x - at[i].x, w.y - at[i].y))
    }
    /// The handle of the selected line under the pointer.
    fn handle(&self, app: &App, at: &[Vec2], p: Pos2) -> Option<Handle> {
        let far = |h: &Handle| self.to_screen(at[h.page], h.at[0], h.at[1]).distance(p);
        app.handles().into_iter().filter(|h| far(h) < 8.0).min_by(|a, b| far(a).total_cmp(&far(b)))
    }
    /// The system whose left edge is under the pointer, by its first bar.
    fn edge(&self, l: &Layout, at: &[Vec2], p: Pos2) -> Option<usize> {
        let (page, x, y) = self.to_page(l, at, p)?;
        let tol = 4.0 / self.k();
        let on = |s: &&Sys| (x - s.x0).abs() < tol && y > s.staves[0].y - tol && s.staves.last().is_some_and(|q| y < q.y + q.height() + tol);
        l.pages[page].systems.iter().find(on).map(|s| s.b0)
    }
    /// What is under the pointer. A click on the rest of an empty bar is meant for the bar.
    fn hit(&self, pg: &Page, x: f32, y: f32) -> Option<Elem> {
        self.hit_any(pg, x, y).filter(|e| !matches!(e, Elem::BarRest { .. }))
    }
    /// What is under the pointer; the smallest thing wins.
    fn hit_any(&self, pg: &Page, x: f32, y: f32) -> Option<Elem> {
        let tol = (3.5 / self.k()).clamp(0.25, 1.2);
        let mut best: Option<(f32, Elem)> = None;
        for it in &pg.items {
            let Some(e) = it.elem else { continue };
            let b = it.bb;
            if x < b[0] - tol || x > b[2] + tol || y < b[1] - tol || y > b[3] + tol {
                continue;
            }
            let seg = |a: [f32; 2], c: [f32; 2]| {
                let (dx, dy) = (c[0] - a[0], c[1] - a[1]);
                let u = (((x - a[0]) * dx + (y - a[1]) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
                (x - a[0] - u * dx).hypot(y - a[1] - u * dy)
            };
            let score = match &it.shape {
                Shape::Line { a, b, .. } => {
                    let d = seg(*a, *b);
                    if d > tol {
                        continue;
                    }
                    if matches!(e, Elem::Repeat { .. }) { 50.0 } else if matches!(e, Elem::Barline { .. }) { 60.0 } else { 6.0 + d }
                }
                Shape::Curve(p, _) => {
                    let pts: Vec<[f32; 2]> = (0..=12).map(|i| bezier(p, i as f32 / 12.0)).collect();
                    let d = pts.windows(2).map(|w| seg(w[0], w[1])).fold(f32::MAX, f32::min);
                    if d > tol {
                        continue;
                    }
                    7.0 + d
                }
                _ => {
                    // Distance from the middle decides between neighbours in a tight chord.
                    let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
                    let away = (x - cx).hypot(y - cy);
                    if matches!(e, Elem::Note { .. }) { away } else { ((b[2] - b[0]) * (b[3] - b[1])).min(40.0) * 0.2 + away * 0.3 }
                }
            };
            if best.as_ref().map_or(true, |q| score < q.0) {
                best = Some((score, e));
            }
        }
        best.map(|b| b.1)
    }
    pub fn spot(&self, app: &App, l: &Layout, at: &[Vec2], p: Pos2) -> Option<Spot> {
        let (page, x, y) = self.to_page(l, at, p)?;
        let far = |q: &SysStaff| if y < q.y { q.y - y } else { (y - q.y - q.height()).max(0.0) };
        let (sys, st) = l.pages[page].systems.iter().flat_map(|s| s.staves.iter().map(move |q| (s, q))).min_by(|a, b| far(a.1).total_cmp(&far(b.1)))?;
        let off = far(st) / st.sp;
        if x < sys.x0 || x > sys.x1 + 2.0 || off > 9.0 {
            return None;
        }
        let sb = sys.bars.iter().find(|b| x < b.x1).or(sys.bars.last())?;
        let bar = sb.bar + if sb.n > 1 { (((x - sb.x0) / (sb.x1 - sb.x0) * sb.n as f32) as usize).min(sb.n - 1) } else { 0 };
        let tick = if sb.n > 1 { 0 } else { sb.tick_at(x) };
        let mid = st.y + st.height() / 2.0;
        let clef = app.s().clef_at(st.ix, bar, tick);
        let diat = clef.middle() + ((mid - y) / (st.sp / 2.0)).round() as i32;
        Some(Spot { staff: st.ix, bar, tick, x, diat, off })
    }
    /// Nearest sensible place to write: where notes begin, or the grid of the note value.
    fn snap(&self, app: &App, l: &Layout, s: Spot) -> Spot {
        let Some((_, _, sb)) = l.find(s.bar) else { return s };
        let len = app.s().bar_len(s.bar);
        let mut c: Vec<Tick> = app.events(s.staff, s.bar, app.pen.voice).iter().map(|e| e.0).collect();
        let step = app.pen.dur.ticks().min(app.s().time_at(s.bar).beat());
        if app.s().tup_at(s.staff, s.bar, app.pen.voice, s.tick).is_none() {
            c.extend((0..(len / step).max(1)).map(|i| i * step));
        }
        let tick = c.into_iter().filter(|t| *t < len).min_by(|a, b| (sb.x_at(*a) - s.x).abs().total_cmp(&(sb.x_at(*b) - s.x).abs())).unwrap_or(0);
        Spot { tick, ..s }
    }

    // ------------------------------------------------------------ the mouse

    fn pointer(&mut self, ui: &mut Ui, resp: &Response, app: &mut App, l: &Layout, at: &[Vec2]) {
        self.ghost = None;
        let (zoom, mut scroll, mods) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta, i.modifiers));
        if resp.contains_pointer() {
            let p = ui.input(|i| i.pointer.hover_pos()).unwrap_or(self.rect.center());
            if zoom != 1.0 {
                self.zoom_at(zoom, p);
            } else if scroll != Vec2::ZERO {
                // The plain wheel moves along when the whole height is already visible.
                let fits = l.pages.first().map_or(false, |p| p.h * self.k() < self.rect.height() + 40.0);
                if scroll.x == 0.0 && fits && !app.prefs.vertical {
                    scroll = vec2(scroll.y, 0.0);
                }
                self.pan -= scroll / self.k();
            }
        }
        let Some(pos) = resp.interact_pointer_pos().or(resp.hover_pos()) else { return };
        let find = |c: &Canvas, p: Pos2| c.to_page(l, at, p).and_then(|(i, x, y)| c.hit(&l.pages[i], x, y));
        if resp.clicked() || resp.secondary_clicked() || resp.drag_started() {
            ui.memory_mut(|m| m.request_focus(canvas_id()));
        }

        // Dragging.
        if resp.drag_started() {
            let from = ui.input(|i| i.pointer.press_origin()).unwrap_or(pos);
            let middle = ui.input(|i| i.pointer.middle_down());
            self.drag = if middle { Drag::Pan } else { self.take(app, l, at, from, pos, mods) };
        }
        if resp.dragged() {
            let d = resp.drag_delta() / self.k();
            match self.drag.clone() {
                Drag::Pan => {
                    self.pan -= d;
                    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                }
                Drag::Lasso(s, b, t) => {
                    if let Some(e) = self.spot(app, l, at, pos) {
                        let (a, z) = if (b, t) <= (e.bar, e.tick) { ((b, t), (e.bar, e.tick)) } else { ((e.bar, e.tick), (b, t)) };
                        app.select(Sel::Range(Range { s0: s.min(e.staff), s1: s.max(e.staff), a: snap_down(app, s, a), b: snap_up(app, s, z) }));
                    }
                }
                Drag::Note(base, from) => {
                    // Wait until it is clear which way the hand goes; up and down is the usual one.
                    let d = pos - from;
                    if d.y.abs() >= d.x.abs() {
                        self.drag = Drag::Pitch(from.y, 0, app.sel.clone());
                        ui.ctx().request_repaint();
                    } else if d.x.abs() > 8.0 {
                        self.drag = Drag::Move(base, from);
                    }
                }
                Drag::Move(base, from) => {
                    if let Sel::Items(v) = app.sel.clone() {
                        let d = (pos - from) / self.k() / l.sp;
                        app.drag_from(&base, "Move by hand", |s| s.shift(&v, d.x, d.y));
                    }
                }
                Drag::Grip(base, g, from, alone) => {
                    let d = (pos - from) / self.k() / l.sp;
                    app.pull(&base, &g, [d.x, d.y], alone);
                    ui.ctx().set_cursor_icon(if matches!(g, Grip::Staff { .. }) { CursorIcon::ResizeVertical } else { CursorIcon::ResizeHorizontal });
                }
                Drag::End(base, was, h, off) => {
                    if let Some((page, x, y)) = self.to_page(l, at, pos) {
                        app.pull_end(&base, &was, &h, page, [x - off[0], y - off[1]]);
                    }
                }
                Drag::Pitch(y0, was, sel) => {
                    let sp = app.first_target().and_then(|t| l.find(t.1).and_then(|f| f.1.staves.iter().find(|s| s.ix == t.0).map(|s| s.sp))).unwrap_or(l.sp);
                    let k = ((y0 - pos.y) / self.k() / (sp / 2.0)).round() as i32;
                    if k != was {
                        // Always measured from the start, as one undoable step.
                        if was != 0 {
                            app.never_mind();
                        }
                        app.select(sel.clone());
                        if k != 0 {
                            app.nudge_sel(k, 0);
                        }
                        self.drag = Drag::Pitch(y0, k, sel);
                    }
                }
                _ => {}
            }
        }
        if resp.drag_stopped() {
            if let Drag::Note(base, _) | Drag::Move(base, _) | Drag::Grip(base, ..) | Drag::End(base, ..) = std::mem::replace(&mut self.drag, Drag::No) {
                app.drag_done(&base);
            }
        }

        // Writing with the mouse.
        if app.caret.is_some() {
            if let Some(s) = self.spot(app, l, at, pos).filter(|s| s.off < 7.0).map(|s| self.snap(app, l, s)) {
                if resp.clicked() {
                    self.write_at(app, s, mods);
                } else if resp.hovered() {
                    self.ghost = Some(s);
                }
            } else if resp.clicked() {
                app.run("edit.escape");
            }
            return;
        }
        let all_staves = app.view().staves;
        // Ctrl takes in every staff.
        let tall = |st: usize| if mods.command || mods.ctrl { (*all_staves.iter().min().unwrap_or(&st), *all_staves.iter().max().unwrap_or(&st)) } else { (st, st) };
        if resp.triple_clicked() {
            if let Some(s) = self.spot(app, l, at, pos).filter(|_| find(self, pos).is_none()) {
                let b = app.s().bars.len() - 1;
                let (s0, s1) = tall(s.staff);
                app.select(Sel::Range(Range { s0, s1, a: (0, 0), b: (b, app.s().bar_len(b)) }));
            }
        } else if resp.double_clicked() {
            if let Some(e) = find(self, pos) {
                return app.retype(e);
            }
            // A second click takes the whole line of this staff.
            if let Some(s) = self.spot(app, l, at, pos) {
                if let Some((_, sys, _)) = l.find(s.bar) {
                    let b = sys.b1 - 1;
                    let len = app.s().bar_len(b);
                    let (s0, s1) = tall(s.staff);
                    app.select(Sel::Range(Range { s0, s1, a: (sys.b0, 0), b: (b, len) }));
                }
            }
        } else if resp.clicked() || resp.secondary_clicked() {
            match find(self, pos) {
                Some(e) => {
                    // A right click on a selected thing keeps the selection.
                    if !(resp.secondary_clicked() && self.chosen.contains(&e)) {
                        // Ctrl adds one thing at a time, with Shift or without.
                        let one = mods.command || mods.ctrl;
                        if mods.shift && !one && self.stretch(app, e) {
                            return;
                        }
                        self.pick(app, e, one);
                    }
                }
                None => {
                    let Some(s) = self.spot(app, l, at, pos).filter(|s| s.off < 2.5) else {
                        if resp.clicked() {
                            app.select(Sel::None);
                        }
                        return;
                    };
                    let end = (s.bar, app.s().bar_len(s.bar));
                    let (s0, s1) = tall(s.staff);
                    let new = Range { s0, s1, a: (s.bar, 0), b: end };
                    let inside = matches!(&app.sel, Sel::Range(r) if r.s0 <= s.staff && s.staff <= r.s1 && r.a <= (s.bar, s.tick) && (s.bar, s.tick) < r.b);
                    if resp.secondary_clicked() && inside {
                        return;
                    }
                    app.select(match (mods.shift, app.as_range()) {
                        (true, Some(r)) => Sel::Range(Range { s0: r.s0.min(s.staff), s1: r.s1.max(s.staff), a: r.a.min(new.a), b: r.b.max(new.b) }),
                        _ => Sel::Range(new),
                    });
                }
            }
        } else if resp.hovered() && matches!(self.drag, Drag::No) {
            let icon = if self.handle(app, at, pos).is_some() {
                Some(CursorIcon::Crosshair)
            } else if let Some(e) = find(self, pos) {
                Some(match e {
                    Elem::Note { .. } | Elem::Rest { .. } => CursorIcon::PointingHand,
                    Elem::Barline { .. } => CursorIcon::ResizeHorizontal,
                    Elem::Extra { what: What::Stem, .. } => CursorIcon::ResizeVertical,
                    _ => CursorIcon::Grab,
                })
            } else {
                self.edge(l, at, pos).filter(|_| !app.strip).map(|_| CursorIcon::ResizeHorizontal)
            };
            icon.into_iter().for_each(|i| ui.ctx().set_cursor_icon(i));
        }
    }
    /// What a drag that begins here takes hold of.
    fn take(&mut self, app: &mut App, l: &Layout, at: &[Vec2], from: Pos2, pos: Pos2, mods: Modifiers) -> Drag {
        let Some(base) = app.score.clone() else { return Drag::Pan };
        let d = pos - from;
        let writing = app.caret.is_some();
        let page = self.to_page(l, at, from);
        if let (Some(h), Some((_, x, y)), false) = (self.handle(app, at, from), page, writing) {
            return Drag::End(base, app.layout.clone(), h, [x - h.at[0], y - h.at[1]]);
        }
        let spot = self.spot(app, l, at, from);
        let blank = spot.filter(|s| s.off <= 0.5 && d.y.abs() > d.x.abs());
        if mods.shift {
            // In a selected passage, up and down moves its staff and leaves the others in place.
            let inside = |s: &Spot| matches!(&app.sel, Sel::Range(r) if (r.s0..=r.s1).contains(&s.staff) && r.a <= (s.bar, s.tick) && (s.bar, s.tick) < r.b);
            if let Some(g) = blank.filter(|s| inside(s) && !writing).and_then(|s| app.grip_staff(s.staff, s.bar)) {
                return Drag::Grip(base, g, from, true);
            }
            return spot.map_or(Drag::Pan, |s| Drag::Lasso(s.staff, s.bar, s.tick));
        }
        if writing {
            return Drag::Pan;
        }
        if let Some(e) = page.and_then(|(i, x, y)| self.hit_any(&l.pages[i], x, y)) {
            self.pick(app, e, false);
            return match e {
                Elem::Note { .. } | Elem::Rest { .. } => Drag::Note(base, from),
                Elem::Barline { bar } => app.grip_bar(bar).map_or(Drag::Pan, |g| Drag::Grip(base, g, from, false)),
                Elem::Repeat { bar } => bar.checked_sub(1).and_then(|b| app.grip_bar(b)).map_or(Drag::Pan, |g| Drag::Grip(base, g, from, false)),
                _ => Drag::Move(base, from),
            };
        }
        let grip = match self.edge(l, at, from) {
            Some(b) => app.grip_edge(b, true),
            None => blank.and_then(|s| app.grip_staff(s.staff, s.bar)),
        };
        grip.map_or(Drag::Pan, |g| Drag::Grip(base, g, from, false))
    }
    fn pick(&mut self, app: &mut App, e: Elem, add: bool) {
        let mut v = match &app.sel {
            Sel::Items(v) => v.clone(),
            // A passage becomes the things in it, so one more can join or leave.
            Sel::Range(r) if add => place::contents(app.s(), r, app.takes_all(r)),
            _ => vec![],
        };
        if add {
            if let Some(i) = v.iter().position(|x| *x == e) {
                v.remove(i);
            } else {
                v.push(e);
            }
            app.select(if v.is_empty() { Sel::None } else { Sel::Items(v) });
        } else if !(v.len() > 1 && v.contains(&e)) {
            app.select(Sel::Items(vec![e]));
            if let Elem::Note { staff, bar, voice, ev, n } = e {
                let note = app.s().find_event(staff, bar, voice, ev).map(|x| x.1.notes[n].clone());
                if let Some(n) = note {
                    app.hear(staff, bar, &[n]);
                }
            }
        }
    }
    /// Shift-click: everything from the selection to this note.
    fn stretch(&mut self, app: &mut App, e: Elem) -> bool {
        let (Some(r), Elem::Note { staff, bar, voice, ev, .. } | Elem::Rest { staff, bar, voice, ev }) = (app.as_range(), e) else { return false };
        let Some((t, len)) = app.s().find_event(staff, bar, voice, ev).map(|x| (x.0, x.1.ticks())) else { return false };
        app.select(Sel::Range(Range { s0: r.s0.min(staff), s1: r.s1.max(staff), a: r.a.min((bar, t)), b: r.b.max((bar, t + len)) }));
        true
    }
    fn write_at(&mut self, app: &mut App, s: Spot, mods: Modifiers) {
        let there = app.events(s.staff, s.bar, app.pen.voice).into_iter().find(|e| e.0 == s.tick && !e.1.is_rest());
        let c = app.caret.unwrap();
        app.caret = Some(Caret { staff: s.staff, bar: s.bar, tick: s.tick, string: c.string });
        let (d, cc, key) = app.s().shift_at(s.staff, s.bar);
        let kind = app.s().staves[s.staff].kind;
        if kind == StaffKind::Tab {
            // On tablature a click only picks the string; frets are typed.
            let lines = app.s().staves[s.staff].lines as i32;
            let line = ((lines - 1) as f32 / 2.0 - (s.diat - Clef::Tab.middle()) as f32 / 2.0 / crate::engrave::line_gap(kind)).round() as i32;
            app.caret = Some(Caret { string: line.clamp(0, lines - 1) as u8, ..app.caret.unwrap() });
            return;
        }
        let alter = if kind == StaffKind::Percussion { Alt::default() } else { app.pen.acc.unwrap_or(key_alter(key, s.diat.rem_euclid(7) as i8).into()) };
        let w = Pitch::from_diatonic(s.diat, 0).with(alter);
        match there {
            // Clicking over a chord adds to it; Alt starts afresh.
            Some((_, e)) if !mods.alt => {
                let mut n = Note::new(w.transpose(-d, -cc));
                if kind == StaffKind::Percussion {
                    n.head = drum_head(s.diat);
                }
                if e.notes.iter().any(|x| x.pitch == n.pitch) {
                    return;
                }
                let v = app.pen.voice;
                app.hear(s.staff, s.bar, std::slice::from_ref(&n));
                app.edit("Add note to chord", |sc| {
                    if let Some(x) = sc.event_mut(s.staff, s.bar, v, e.id) {
                        x.notes.push(n);
                        x.notes.sort_by_key(|n| (n.pitch.tone(), n.pitch.diatonic()));
                    }
                });
                app.caret = Some(Caret { staff: s.staff, bar: s.bar, tick: s.tick, string: 0 });
                app.go(true, false);
            }
            _ => app.write(w),
        }
        app.reveal = false;
    }

    // ------------------------------------------------------------ drawing

    fn paint(&mut self, ui: &mut Ui, app: &App, t: &Theme, l: &Layout, at: &[Vec2]) {
        let clock = std::time::Instant::now();
        let p = ui.painter_at(self.rect);
        p.rect_filled(self.rect, 0.0, t.desk);
        // A quiet diagonal grid, so the desk reads as a surface.
        let step = 46.0;
        let mut x = self.rect.left() - self.rect.height();
        while x < self.rect.right() {
            p.line_segment([pos2(x, self.rect.bottom()), pos2(x + self.rect.height(), self.rect.top())], Stroke::new(1.0_f32, t.edge.gamma_multiply(0.18)));
            x += step;
        }
        if self.chosen_for != Some(app.sel_rev) {
            self.chosen_for = Some(app.sel_rev);
            self.chosen = match &app.sel {
                Sel::Items(v) => place::with_parts(app.s(), v),
                Sel::Range(r) => place::contents(app.s(), r, app.takes_all(r)).into_iter().collect(),
                Sel::None => HashSet::new(),
            };
        }
        let ppp = ui.ctx().pixels_per_point();
        // Device pixels per mm.
        let s = self.k() * ppp;
        let (paper, ink) = if app.prefs.dark_paper { (NIGHT_PAPER, NIGHT_INK) } else { (PAPER, INK) };
        let red = if app.prefs.dark_paper { [0xFF, 0x5A, 0x4A] } else { [0xD8, 0x1E, 0x14] };
        struct Need {
            key: (usize, i32, i32),
            hash: u64,
            size: (u32, u32),
        }
        let mut need: Vec<Need> = vec![];
        let mut place: Vec<((usize, i32, i32), Rect)> = vec![];
        for (i, pg) in l.pages.iter().enumerate() {
            // Whole device pixels keep staff lines crisp while scrolling.
            let o = self.to_screen(at[i], 0.0, 0.0);
            let (ox, oy) = ((o.x * ppp).round(), (o.y * ppp).round());
            let (w, h) = ((pg.w * s).ceil() as i32, (pg.h * s).ceil() as i32);
            let full = Rect::from_min_size(pos2(ox / ppp, oy / ppp), vec2(w as f32 / ppp, h as f32 / ppp));
            if !full.intersects(self.rect) {
                continue;
            }
            if !app.strip {
                p.rect_filled(full.translate(vec2(5.0, 5.0)), 0.0, Color32::from_black_alpha(if t.dark { 110 } else { 60 }));
            }
            p.rect_filled(full, 0.0, Color32::from_rgb(paper[0], paper[1], paper[2]));
            let marked: Vec<(&Item, Elem)> = if self.chosen.is_empty() { vec![] } else { pg.items.iter().filter_map(|it| it.elem.filter(|e| self.chosen.contains(e)).map(|e| (it, e))).collect() };
            for ty in 0..=(h - 1) / TILE {
                for tx in 0..=(w - 1) / TILE {
                    let (px, py) = (tx * TILE, ty * TILE);
                    let size = ((w - px).min(TILE) as u32, (h - py).min(TILE) as u32);
                    let r = Rect::from_min_size(pos2((ox + px as f32) / ppp, (oy + py as f32) / ppp), vec2(size.0 as f32, size.1 as f32) / ppp);
                    if !r.intersects(self.rect) {
                        continue;
                    }
                    let mut hs = DefaultHasher::new();
                    (pg.hash, s.to_bits(), app.prefs.dark_paper).hash(&mut hs);
                    let win = [px as f32 / s, py as f32 / s, (px + TILE) as f32 / s, (py + TILE) as f32 / s];
                    for (it, e) in &marked {
                        if it.bb[2] >= win[0] && it.bb[0] <= win[2] && it.bb[3] >= win[1] && it.bb[1] <= win[3] {
                            e.hash(&mut hs);
                        }
                    }
                    let key = (i, tx, ty);
                    let hash = hs.finish();
                    if self.tiles.get(&key).map_or(true, |x| x.hash != hash) {
                        need.push(Need { key, hash, size });
                    }
                    place.push((key, r));
                }
            }
        }
        let chosen = &self.chosen;
        let mark = |e: &Elem| chosen.contains(e).then_some(red);
        let pics = parallel(need.len(), |i| {
            let n = &need[i];
            let pm = raster(&l.pages[n.key.0].items, s, (n.key.1 * TILE) as f32, (n.key.2 * TILE) as f32, n.size.0, n.size.1, &Paint { ink, paper: Some(paper), mark: &mark });
            look::to_image(&pm)
        });
        self.tiles_drawn = need.len();
        for (n, pic) in need.iter().zip(pics) {
            match self.tiles.get_mut(&n.key) {
                Some(x) => {
                    x.tex.set(pic, TextureOptions::LINEAR);
                    x.hash = n.hash;
                }
                None => {
                    let tex = ui.ctx().load_texture("page", pic, TextureOptions::LINEAR);
                    self.tiles.insert(n.key, Tile { hash: n.hash, tex, used: 0 });
                }
            }
        }
        for (key, r) in place {
            if let Some(x) = self.tiles.get_mut(&key) {
                x.used = self.frame;
                p.image(x.tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
        }
        if self.tiles.len() > 64 {
            let old = self.frame.saturating_sub(120);
            self.tiles.retain(|_, x| x.used >= old);
        }
        if !need.is_empty() {
            self.draw_ms = clock.elapsed().as_secs_f32() * 1000.0;
        }
    }

    fn overlays(&mut self, ui: &mut Ui, app: &App, t: &Theme, l: &Layout, at: &[Vec2]) {
        let p = ui.painter_at(self.rect);
        let red = t.red;
        // A selected passage.
        if let Sel::Range(r) = &app.sel {
            for (i, pg) in l.pages.iter().enumerate() {
                for sys in pg.systems.iter().filter(|s| s.b0 <= r.b.0 && s.b1 > r.a.0) {
                    let rows: Vec<&SysStaff> = sys.staves.iter().filter(|q| q.ix >= r.s0 && q.ix <= r.s1).collect();
                    let (Some(a), Some(b)) = (rows.first(), rows.last()) else { continue };
                    let inside: Vec<&SysBar> = sys.bars.iter().filter(|b| b.bar + b.n > r.a.0 && (b.bar, 0) < r.b).collect();
                    let (Some(f), Some(z)) = (inside.first(), inside.last()) else { continue };
                    let x0 = if r.a.0 >= f.bar && r.a.1 > 0 { f.x_at(r.a.1) - 0.5 * l.sp } else { f.x0 };
                    let x1 = if r.b.0 == z.bar && r.b.1 < z.len { z.x_at(r.b.1) - 0.5 * l.sp } else { z.x1 };
                    let rect = Rect::from_min_max(self.to_screen(at[i], x0, a.y - 1.6 * a.sp), self.to_screen(at[i], x1, b.y + b.height() + 1.6 * b.sp));
                    p.rect_filled(rect, 0.0, red.gamma_multiply(0.13));
                    p.rect_stroke(rect, 0.0, Stroke::new(1.5_f32, red), StrokeKind::Inside);
                    // Corner wedge, like a proof mark.
                    let c = rect.left_top();
                    p.add(egui::Shape::convex_polygon(vec![c, c + vec2(9.0, 0.0), c + vec2(0.0, 9.0)], red, Stroke::NONE));
                }
            }
        }
        // The ends of a selected line can be dragged.
        if app.caret.is_none() {
            for h in app.handles() {
                let r = Rect::from_center_size(self.to_screen(at[h.page], h.at[0], h.at[1]), Vec2::splat(7.0));
                p.rect_filled(r, 0.0, Color32::WHITE);
                p.rect_stroke(r, 0.0, Stroke::new(1.5_f32, red), StrokeKind::Inside);
            }
        }
        // A small ochre square shows where a line was broken by hand.
        for b in app.setup().breaks.keys() {
            if let Some((i, sys, sb)) = l.find(*b).filter(|f| !app.strip && f.1.b1 == b + 1) {
                let c = self.to_screen(at[i], sb.x1 + 1.2, sys.staves[0].y - 2.5);
                let r = Rect::from_center_size(c, vec2(9.0, 9.0));
                p.rect_filled(r, 0.0, t.ochre);
            }
        }
        // The caret.
        if let Some(c) = app.caret {
            if let Some((i, sys, sb)) = l.find(c.bar) {
                if let Some(q) = sys.staves.iter().find(|q| q.ix == c.staff) {
                    let x = sb.x_at(c.tick) - 0.2 * q.sp;
                    let (a, b) = (self.to_screen(at[i], x, q.y - 2.0 * q.sp), self.to_screen(at[i], x, q.y + q.height() + 2.0 * q.sp));
                    p.line_segment([a, b], Stroke::new(2.0_f32, red));
                    p.add(egui::Shape::convex_polygon(vec![a + vec2(-6.0, -7.0), a + vec2(6.0, -7.0), a], red, Stroke::NONE));
                    p.text(a + vec2(9.0, -10.0), Align2::LEFT_CENTER, format!("{}{}", app.pen.voice + 1, if app.pen.grace > 0 { " grace" } else { "" }), look::bold(12.0), red);
                    if app.s().staves[c.staff].kind == StaffKind::Tab {
                        let y = q.y + c.string as f32 * q.sp * q.gap;
                        p.rect_stroke(Rect::from_center_size(self.to_screen(at[i], x + 0.7 * q.sp, y), Vec2::splat(1.5 * q.sp * self.k())), 0.0, Stroke::new(2.0_f32, red), StrokeKind::Outside);
                    }
                }
            }
        }
        // What a click would write.
        if let Some(g) = self.ghost {
            if let Some((i, sys, sb)) = l.find(g.bar) {
                if let Some(q) = sys.staves.iter().find(|q| q.ix == g.staff) {
                    let st = &app.s().staves[g.staff];
                    let mid = q.y + q.height() / 2.0;
                    let x = sb.x_at(g.tick) + 0.6 * q.sp;
                    let y = mid - (g.diat - app.s().clef_at(g.staff, g.bar, g.tick).middle()) as f32 * q.sp / 2.0;
                    if st.kind != StaffKind::Tab {
                        let r = q.sp * self.k();
                        let faint = Stroke::new(1.2_f32, red.gamma_multiply(0.6));
                        let mut ly = if y < q.y { q.y - q.sp } else { q.y + q.height() + q.sp };
                        while (y < q.y && ly >= y - 0.1) || (y > q.y + q.height() && ly <= y + 0.1) {
                            p.line_segment([self.to_screen(at[i], x - q.sp, ly), self.to_screen(at[i], x + q.sp, ly)], faint);
                            ly += if y < q.y { -q.sp } else { q.sp };
                        }
                        let c = self.to_screen(at[i], x, y);
                        let pts: Vec<Pos2> = (0..20).map(|k| k as f32 * std::f32::consts::TAU / 20.0).map(|a| emath::Rot2::from_angle(-0.35) * vec2(a.cos() * r * 0.62, a.sin() * r * 0.43)).map(|v| c + v).collect();
                        p.add(egui::Shape::convex_polygon(pts, if app.pen.dur.base < 2 { Color32::TRANSPARENT } else { red.gamma_multiply(0.6) }, Stroke::new(1.5_f32, red)));
                        let (d, cc, key) = app.s().shift_at(g.staff, g.bar);
                        let w = Pitch::from_diatonic(g.diat, 0).with(if st.kind == StaffKind::Percussion { Alt::default() } else { app.pen.acc.unwrap_or(key_alter(key, g.diat.rem_euclid(7) as i8).into()) });
                        let name = if st.kind == StaffKind::Percussion {
                            let q = w.transpose(-d, -cc);
                            let m = drum_midi(&q, drum_head(g.diat));
                            DRUMS.iter().find(|x| x.2 == m).map_or("", |x| x.3).to_string()
                        } else {
                            w.name()
                        };
                        p.text(c + vec2(r + 6.0, 0.0), Align2::LEFT_CENTER, name, look::bold(13.0), red);
                    }
                }
            }
        }
        // Playback line; the view follows it.
        if app.speaker.playing() {
            ui.ctx().request_repaint();
            if let Some((bar, tick)) = app.perf.place(app.speaker.at()) {
                if let Some((i, sys, sb)) = l.find(bar) {
                    let x = sb.x_at(tick);
                    let last = sys.staves.last().unwrap();
                    let (a, b) = (self.to_screen(at[i], x, sys.staves[0].y - 3.0), self.to_screen(at[i], x, last.y + last.height() + 3.0));
                    p.line_segment([a, b], Stroke::new(3.0_f32, t.ochre.gamma_multiply(0.75)));
                    p.add(egui::Shape::convex_polygon(vec![a + vec2(-6.0, -2.0), a + vec2(8.0, 4.0), a + vec2(-6.0, 10.0)], t.ochre, Stroke::NONE));
                    if matches!(self.drag, Drag::No) && !ui.input(|i| i.pointer.any_down()) {
                        self.bring(l, at, bar, tick, None);
                    }
                }
            }
        }
        if app.s().note_count() == 0 && app.caret.is_none() && app.typing.is_none() {
            let r = Rect::from_center_size(pos2(self.rect.center().x, self.rect.bottom() - 34.0), vec2(520.0, 34.0));
            p.rect_filled(r, 0.0, t.red);
            p.text(r.center(), Align2::CENTER_CENTER, "Press N, then type letters A to G. The number pad sets the note value.", look::bold(16.0), t.on_red);
        }
    }

    // ------------------------------------------------------------ words on the page

    fn typing(&mut self, ui: &mut Ui, app: &mut App, t: &Theme, l: &Layout, at: &[Vec2]) {
        let Some(mut ty) = app.typing.clone() else { return };
        let Some((i, sys, sb)) = l.find(ty.bar) else {
            app.typing = None;
            return;
        };
        let q = sys.staves.iter().find(|q| q.ix == ty.staff).copied().unwrap_or(sys.staves[0]);
        let below = matches!(ty.what, Words::Lyric(_) | Words::Dynamic | Words::Figures | Words::Text(TextStyle::Expression));
        let (mut tick, mut bar_x) = (ty.tick, sb);
        if let Words::Lyric(_) = ty.what {
            // Words follow the selected note.
            if let Some(x) = app.first_target() {
                tick = x.4;
                if let Some(f) = l.find(x.1) {
                    bar_x = f.2;
                }
            }
        }
        let y = if below { q.y + q.height() + 2.0 * q.sp } else { q.y - 3.0 * q.sp };
        let mut pos = self.to_screen(at[i], bar_x.x_at(tick), y);
        if !below {
            pos.y -= 26.0;
        }
        // As wide as the words, up to the width of the page view.
        let most = (self.rect.width() - 24.0).max(160.0);
        let words = ui.fonts(|f| f.layout_no_wrap(ty.text.clone(), narrow(17.0), t.text).size().x);
        let hint = ui.fonts(|f| f.layout_no_wrap("Polychord, such as F/C and more".into(), narrow(17.0), t.text).size().x);
        let w = (words + 40.0).max(hint).min(most);
        pos.x = pos.x.clamp(self.rect.left() + 4.0, (self.rect.right() - (w + 20.0).max(230.0)).max(self.rect.left() + 4.0));
        pos.y = pos.y.clamp(self.rect.top() + 4.0, (self.rect.bottom() - 64.0).max(self.rect.top() + 4.0));
        let (title, hints): (&str, &[&str]) = match ty.what {
            Words::Lyric(v) => (["Verse 1", "Verse 2", "Verse 3", "Verse 4"][v.min(3) as usize], &[]),
            Words::Chord => ("Chord, such as Am7 or C/G", &[]),
            Words::Poly => ("Polychord, such as F/C", &[]),
            Words::Figures => ("Figures, such as 6, 642, b7, 4-3 or 6\\", &[]),
            Words::Diagram => ("Chord name, or frets such as x02210", &[]),
            Words::Finger => ("Fingering", &[]),
            Words::Rehearsal => ("Rehearsal mark", &[]),
            Words::Tempo => ("Tempo, such as Allegro q = 132", &["Largo", "Adagio", "Andante", "Moderato", "Allegro", "Presto"]),
            Words::Dynamic => ("Dynamic", &["pp", "p", "mp", "mf", "f", "ff", "sfz"]),
            Words::Text(TextStyle::Technique) => ("Technique", match app.score.as_ref().and_then(|s| s.player(s.staves.get(ty.staff)?.player)).map(|p| Inst::of(&p.instr)).map(|i| (i, i.family())) {
                Some((Inst::ElectricGuitar | Inst::ElectricBass, _)) => &["overdrive", "dist.", "crunch", "clean", "sul pont.", "sul tasto", "ord."],
                Some((Inst::Drums, _)) => &["brushes", "sticks"],
                Some((_, Family::Fretted)) => &["sul pont.", "sul tasto", "dolce", "pizz.", "ord."],
                Some((Inst::SopranoSax | Inst::AltoSax | Inst::TenorSax | Inst::BaritoneSax, _)) => &["jazz", "classical", "flutter", "non vib.", "ord."],
                Some((_, Family::Wind)) => &["flutter", "non vib.", "ord."],
                Some((_, Family::Brass)) => &["con sord.", "open", "flutter", "ord."],
                Some((_, Family::Voice)) => &["non vib.", "solo", "tutti", "ord."],
                _ => &["pizz.", "arco", "con sord.", "senza sord.", "solo", "tutti"],
            }),
            Words::Text(TextStyle::Expression) => ("Expression", &["dolce", "cantabile", "espressivo", "leggiero", "marcato"]),
            Words::Text(TextStyle::Capsule) => ("Style or cue", &["SWING", "LATIN", "FUNK", "TIME", "FILL", "SOLO"]),
            Words::Text(_) => ("Text", &[]),
        };
        let id = Id::new("typing on the page");
        // What to do afterwards: Some(None) commits, Some(Some(c)) commits and goes on.
        let mut done: Option<Option<char>> = None;
        let mut cancel = false;
        Area::new(id.with("area")).order(Order::Foreground).fixed_pos(pos).show(ui.ctx(), |ui| {
            Frame::new().fill(t.pane).stroke(Stroke::new(2.0_f32, t.red)).inner_margin(4).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                // Backspace in an empty box goes back a beat.
                let back = matches!(ty.what, Words::Chord | Words::Figures) && !ty.fresh && ty.text.is_empty() && ui.input(|i| i.key_pressed(Key::Backspace));
                // Otherwise the box would stay as narrow as it was when it opened.
                ui.set_max_width(most.max(430.0));
                let r = ui.add(TextEdit::singleline(&mut ty.text).id(id).font(narrow(17.0)).desired_width(w).hint_text(title));
                r.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, title));
                if ty.fresh {
                    r.request_focus();
                    let mut st = text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
                    st.cursor.set_char_range(Some(text::CCursorRange::two(text::CCursor::new(0), text::CCursor::new(ty.text.chars().count()))));
                    st.store(ui.ctx(), id);
                    ty.fresh = false;
                }
                let moves_on = matches!(ty.what, Words::Lyric(_) | Words::Chord | Words::Figures);
                if back {
                    done = Some(Some(crate::act::BACK));
                }
                if moves_on && r.changed() {
                    if let Some(c) = ty.text.chars().last().filter(|c| *c == ' ' || (*c == '-' && matches!(ty.what, Words::Lyric(_)))) {
                        ty.text.pop();
                        done = Some(Some(c));
                    }
                }
                if !hints.is_empty() {
                    ui.horizontal(|ui| {
                        for h in hints {
                            if ui.add(Button::new(*h).small()).clicked() {
                                ty.text = h.to_string();
                                done = Some(None);
                            }
                        }
                    });
                } else if moves_on {
                    ui.label(RichText::new(if ty.what == Words::Figures { "Space: next note or beat   Backspace: the one before   Enter: done" } else if ty.what == Words::Chord { "Space: next beat   Backspace: beat before   Enter: done" } else { "Space: next note   -: next syllable   Enter: done" }).font(narrow(12.5)).color(t.dim));
                }
                let (enter, esc) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
                if esc {
                    cancel = true;
                } else if enter {
                    done = Some(None);
                } else if r.lost_focus() && done.is_none() && ui.input(|i| i.pointer.any_pressed()) && !ui.ui_contains_pointer() {
                    done = Some(None);
                }
            });
        });
        app.typing = Some(ty);
        if cancel {
            app.typing = None;
        } else if let Some(next) = done {
            app.commit_typing(next);
        }
        if app.typing.is_none() {
            ui.memory_mut(|m| m.request_focus(canvas_id()));
        }
    }
}
/// Passage ends fall between notes, never inside one.
fn snap_down(app: &App, staff: usize, a: (usize, Tick)) -> (usize, Tick) {
    let evs = app.events(staff, a.0, 0);
    (a.0, evs.iter().rev().find(|e| e.0 <= a.1).map_or(0, |e| e.0))
}
fn snap_up(app: &App, staff: usize, b: (usize, Tick)) -> (usize, Tick) {
    let evs = app.events(staff, b.0, 0);
    let len = app.s().bar_len(b.0);
    (b.0, evs.iter().map(|e| e.0 + e.1.ticks()).find(|t| *t > b.1).unwrap_or(len))
}
