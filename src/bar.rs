//! The scroll bar of the score: every page in a row, and the part of them in sight.

use crate::look::{narrow, Theme};
use eframe::egui::*;

pub const THICK: f32 = 16.0;
const ROOM: f32 = 6.0;

/// Where the thumb is along a track of `len` points: its start and length. `pan`, `view` and `end`
/// are in the same unit, the last being where the last page ends.
fn thumb(len: f32, pan: f32, view: f32, end: f32) -> (f32, f32) {
    let whole = (end + 2.0 * ROOM).max(view);
    let size = (len * view / whole).clamp(28.0_f32.min(len), len);
    let most = whole - view;
    (if most > 0.0 { (pan + ROOM).clamp(0.0, most) / most * (len - size) } else { 0.0 }, size)
}
/// The pan that puts the thumb's start at `at`.
fn pan_for(at: f32, len: f32, view: f32, end: f32) -> f32 {
    let size = thumb(len, 0.0, view, end).1;
    let most = (end + 2.0 * ROOM - view).max(0.0);
    if len <= size { -ROOM } else { (at / (len - size)).clamp(0.0, 1.0) * most - ROOM }
}

/// Draws the bar in `r` and returns where to go. `pages` holds where each page starts, `size` a page's length.
pub fn show(ui: &mut Ui, t: &Theme, r: Rect, upright: bool, pan: f32, view: f32, pages: &[f32], size: f32) -> Option<f32> {
    let end = pages.last().copied().unwrap_or(0.0) + size;
    let ax = |p: Pos2| if upright { p.y - r.top() - r.width() } else { p.x - r.left() - r.height() };
    let btn = THICK;
    let len = if upright { r.height() } else { r.width() } - 2.0 * btn;
    if len < 40.0 || pages.is_empty() {
        return None;
    }
    let p = ui.painter().clone();
    p.rect_filled(r, 0.0, t.pane);
    let mid = pan + view / 2.0;
    let now = pages.iter().rposition(|x| *x <= mid).unwrap_or(0);
    let mut go = None;
    // One page back, one page on: what is at the edge of the view goes by whole pages.
    let here = pages.iter().rposition(|x| *x <= pan + ROOM + 1.0);
    for (k, first) in [(0, true), (1, false)] {
        let at = if first { r.min } else if upright { pos2(r.left(), r.bottom() - btn) } else { pos2(r.right() - btn, r.top()) };
        let b = Rect::from_min_size(at, vec2(btn, btn));
        let name = if first { "Page before" } else { "Next page" };
        let resp = ui.interact(b, Id::new(("score bar", k)), Sense::click()).on_hover_text(name);
        resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, name));
        let c = b.center();
        let d = if first { -3.5 } else { 3.5 };
        let tri = if upright { vec![c + vec2(0.0, d), c + vec2(-4.0, -d * 0.6), c + vec2(4.0, -d * 0.6)] } else { vec![c + vec2(d, 0.0), c + vec2(-d * 0.6, -4.0), c + vec2(-d * 0.6, 4.0)] };
        p.add(Shape::convex_polygon(tri, if resp.hovered() { t.red } else { t.dim }, Stroke::NONE));
        if resp.clicked() {
            let to = if first {
                pages.iter().rposition(|x| *x < pan + ROOM - 1.0).unwrap_or(0)
            } else {
                here.map_or(0, |i| i + 1).min(pages.len() - 1)
            };
            go = Some((pages[to] - ROOM).min((end + ROOM - view).max(-ROOM)));
        }
    }
    let track = if upright { Rect::from_min_size(r.min + vec2(0.0, btn), vec2(r.width(), len)) } else { Rect::from_min_size(r.min + vec2(btn, 0.0), vec2(len, r.height())) };
    let resp = ui.interact(track, Id::new("score bar"), Sense::click_and_drag());
    let (a, w) = thumb(len, pan, view, end);
    let place = |a: f32, w: f32, thin: f32| if upright { Rect::from_min_size(track.min + vec2(thin, a), vec2(r.width() - 2.0 * thin, w)) } else { Rect::from_min_size(track.min + vec2(a, thin), vec2(w, r.height() - 2.0 * thin)) };
    if pages.len() > 1 && len / pages.len() as f32 > 5.0 {
        for x in &pages[1..] {
            p.rect_filled(place((x + ROOM) / (end + 2.0 * ROOM) * len, 1.0, 5.0), 0.0, t.edge);
        }
    }
    let held = resp.dragged();
    p.rect_filled(place(a, w, 3.0), 0.0, if held { t.red } else if resp.hovered() { t.text } else { t.dim });
    // Held where it was taken; a press beside the thumb brings its middle there.
    let hold = Id::new("score bar hold");
    if let Some(at) = resp.interact_pointer_pos().map(ax) {
        if resp.drag_started() {
            let from = ui.input(|i| i.pointer.press_origin()).map_or(at, ax);
            let h = if from >= a && from <= a + w { from - a } else { w / 2.0 };
            ui.data_mut(|d| d.insert_temp(hold, h));
        }
        if held {
            let h = ui.data(|d| d.get_temp::<f32>(hold)).unwrap_or(w / 2.0);
            go = Some(pan_for(at - h, len, view, end));
        } else if resp.clicked() && !(at >= a && at <= a + w) {
            go = Some(pan_for(at - w / 2.0, len, view, end));
        }
    }
    let words = format!("Page {} of {}", now + 1, pages.len());
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Slider, true, format!("Move through the pages. {words}")));
    if held && pages.len() > 1 {
        let c = place(a, w, 0.0);
        let at = if upright { c.left_center() - vec2(8.0, 0.0) } else { c.center_top() - vec2(0.0, 8.0) };
        let g = p.layout_no_wrap(words, narrow(15.0), t.on_red);
        let size = g.size();
        let b = if upright { Rect::from_min_size(at - vec2(size.x + 12.0, size.y / 2.0 + 4.0), size + vec2(12.0, 8.0)) } else { Rect::from_min_size(at - vec2(size.x / 2.0 + 6.0, size.y + 8.0), size + vec2(12.0, 8.0)) };
        let top = ui.ctx().layer_painter(LayerId::new(Order::Tooltip, Id::new("score bar page")));
        top.rect_filled(b, 0.0, t.red);
        top.galley(b.min + vec2(6.0, 4.0), g, t.on_red);
    }
    go
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_thumb_and_the_pages_agree() {
        let (len, view, end) = (600.0, 300.0, 2200.0);
        for i in 0..=10 {
            let pan = -ROOM + (end + 2.0 * ROOM - view) * i as f32 / 10.0;
            let (a, w) = thumb(len, pan, view, end);
            assert!(a >= 0.0 && a + w <= len + 0.01);
            assert!((pan_for(a, len, view, end) - pan).abs() < 0.5, "{pan}");
        }
        // Everything in sight: nothing to move.
        assert_eq!(thumb(len, 0.0, 5000.0, end), (0.0, len));
    }
}
