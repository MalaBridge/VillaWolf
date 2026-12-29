//! The keypad, the inspector and the filters as small windows over the score: lifting them out of the side,
//! moving, resizing and docking.

use crate::app::{App, Pane};
use crate::commands::{get, keys_of};
use crate::keypad::{key, Key1};
use crate::look::{self, Icon, Theme};
use eframe::egui::{self, *};

/// The command that floats or docks each pane that can float, and the one that hides it.
fn ids(p: Pane) -> Option<(&'static str, &'static str)> {
    match p {
        Pane::Keypad => Some(("pane.float", "pane.keypad")),
        Pane::Inspector => Some(("pane.floatinsp", "pane.inspector")),
        Pane::Filter => Some(("pane.floatfilter", "pane.filter")),
        Pane::Fretted => Some(("pane.floatfretted", "pane.fretted")),
        Pane::Neck => Some(("pane.floatneck", "pane.neck")),
        Pane::Practice => Some(("pane.floatpractice", "pane.practice")),
        _ => None,
    }
}
pub fn command(p: Pane) -> Option<&'static str> {
    ids(p).map(|x| x.0)
}
pub fn pane_for(cmd: &str) -> Option<Pane> {
    Pane::ALL.iter().map(|p| p.0).find(|p| command(*p) == Some(cmd))
}
/// The panes floating now, in drawing order.
pub fn open(app: &App) -> Vec<Pane> {
    Pane::ALL.iter().map(|p| p.0).filter(|p| app.prefs.float_of(*p).is_some_and(|f| f.on && f.open)).collect()
}
/// The narrowest and widest a floating pane gets.
fn widths(p: Pane) -> (f32, f32) {
    if matches!(p, Pane::Keypad | Pane::Fretted) { (140.0, 520.0) } else if p == Pane::Neck { (170.0, 1200.0) } else { (170.0, 700.0) }
}
pub fn id(p: Pane, part: &str) -> egui::Id {
    egui::Id::new(("float", p.name(), part))
}
fn shortcut(app: &App, cmd: &str) -> String {
    get(cmd).and_then(|c| keys_of(&app.prefs, c).into_iter().next()).map(|k| k.to_string()).unwrap_or_default()
}
/// The same handle in the dock and afloat, so one drag can carry on from one to the other.
fn handle(ui: &mut Ui, r: Rect, p: Pane) -> Response {
    ui.interact(r, id(p, "title"), Sense::drag()).on_hover_and_drag_cursor(CursorIcon::Grab)
}

/// A small red light before the title: this is the panel the number pad works on now.
pub fn pad_light(ui: &mut Ui, app: &App, t: &Theme, p: Pane, at: Pos2) -> bool {
    let on = match p {
        Pane::Keypad => !app.fret_pad(),
        Pane::Fretted => app.fret_pad(),
        _ => return false,
    };
    let g = ui.painter();
    if on {
        g.circle_filled(at, 7.0, t.red.gamma_multiply(0.3));
        g.circle_filled(at, 4.5, Color32::from_rgb(255, 46, 32));
        g.circle_filled(at - vec2(1.3, 1.3), 1.3, Color32::from_rgb(255, 190, 180));
    } else {
        g.circle_stroke(at, 4.0, Stroke::new(1.2_f32, t.dim.gamma_multiply(0.6)));
    }
    let words = if on { "The number pad works on this panel" } else { "The number pad works on the other panel" };
    let r = ui.interact(Rect::from_center_size(at, vec2(16.0, 18.0)), id(p, "light"), Sense::hover()).on_hover_text(words);
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, words));
    true
}

/// In the docked title: a grip that lifts the pane out when dragged, and a button for the same.
pub fn pull_out(ui: &mut Ui, app: &mut App, t: &Theme, p: Pane) {
    let Some((float, _)) = ids(p) else { return };
    let row = ui.max_rect();
    let done = ui.min_rect();
    let r = Rect::from_min_max(done.min, pos2((row.right() - 62.0).max(done.right()), done.top() + 22.0));
    let resp = handle(ui, r, p).on_hover_text(format!("Drag to float the {} over the score", p.name().to_lowercase()));
    if resp.drag_started() {
        if let Some(now) = resp.interact_pointer_pos() {
            // The title stays under the pointer.
            let from = ui.input(|i| i.pointer.press_origin()).unwrap_or(now);
            let hold = from - resp.rect.min + vec2(7.0, 7.0);
            ui.data_mut(|d| d.insert_temp(id(p, "hold"), hold));
            app.prefs.float_pane(p, true);
            let (lo, hi) = widths(p);
            if let Some(f) = app.prefs.float_mut(p) {
                f.w = (row.width() + 14.0).clamp(lo, hi);
                (f.x, f.y) = (now.x - hold.x, now.y - hold.y);
            }
        }
    }
    let r = Rect::from_min_size(pos2(row.right() - 54.0, done.top()), vec2(24.0, 22.0));
    let k = shortcut(app, float);
    if key(ui, t, r, id(p, "lift"), Sense::click(), Key1 { icon: Icon::Line("float"), name: "Float over the score", key: &k, on: false, dim: false }).clicked() {
        app.run(float);
    }
}

/// One floating pane, kept inside `over`. Returns its first control, for F6.
pub fn show(ctx: &Context, app: &mut App, t: &Theme, p: Pane, over: Rect) -> Option<egui::Id> {
    let f = *app.prefs.float_of(p)?;
    let (float, hide) = ids(p)?;
    let free = app.palette.is_none() && app.dialog.is_none();
    let (lo, hi) = widths(p);
    let mut most = hi.min(over.width() - 8.0);
    if p == Pane::Keypad {
        // As large as wished, while the keys and voices still fit into the height of the score.
        most = most.min((over.height() - 45.0) / 1.78 + 14.0);
    }
    let most = most.max(lo);
    let w = f.w.clamp(lo, most);
    let highest = (over.height() - 50.0).max(80.0);
    let mut first = egui::Id::NULL;
    let area = Area::new(id(p, "area")).order(Order::Middle).interactable(free).fixed_pos(pos2(f.x, f.y)).constrain_to(over);
    let shown = area.show(ctx, |ui| {
        let frame = look::pane(t, false).show(ui, |ui| {
            ui.set_width(w - 14.0);
            // Title: grip, dock, close.
            let (r, _) = ui.allocate_exact_size(vec2(w - 14.0, 22.0), Sense::hover());
            let grip = handle(ui, r.with_max_x(r.right() - 52.0), p);
            let light = pad_light(ui, app, t, p, r.left_center() + vec2(7.0, 0.0));
            if !light {
                ui.painter().rect_filled(Rect::from_min_size(r.min + vec2(0.0, 3.0), vec2(6.0, 16.0)), 0.0, t.red);
            }
            ui.painter().text(r.left_center() + vec2(if light { 18.0 } else { 13.0 }, 0.0), Align2::LEFT_CENTER, crate::panes::title(p, r.width()), look::poster(13.0), t.text);
            let at = |i: f32| Rect::from_min_size(pos2(r.right() - 24.0 - 27.0 * i, r.top()), vec2(24.0, 22.0));
            let k = shortcut(app, float);
            let dock = key(ui, t, at(1.0), id(p, "dock"), Sense::click(), Key1 { icon: Icon::Line("dock"), name: "Dock at the side", key: &k, on: false, dim: false });
            first = dock.id;
            if dock.clicked() {
                app.run(float);
            }
            let k = shortcut(app, hide);
            if key(ui, t, at(0.0), id(p, "close"), Sense::click(), Key1 { icon: Icon::Line("close"), name: "Hide this panel", key: &k, on: false, dim: false }).clicked() {
                app.run(hide);
            }
            // As high as what is in it, unless a height was set by hand. Scrolls when that is too low.
            let set = f.h > 0.0 && p != Pane::Keypad;
            let tall = if set { f.h.clamp(60.0, highest) } else { highest };
            let scroll = ScrollArea::vertical().auto_shrink([false, !set]).max_height(tall).min_scrolled_height(tall);
            // The window remembers its last size; this lets it grow.
            let room = vec2(w - 14.0, tall);
            let out = ui.allocate_ui(room, |ui| scroll.show(ui, |ui| ui.push_id(p.name(), |ui| crate::panes::body(ui, app, t, p)))).inner;
            if set {
                // Room for the corner below the scroll bar, which would take the press.
                ui.add_space(8.0);
            }
            (grip, if set { out.inner_rect.height() } else { out.inner_rect.height().min(out.content_size.y) })
        });
        // The corner that resizes it.
        let r = frame.response.rect;
        let c = Rect::from_min_max(r.max - vec2(14.0, 14.0), r.max);
        let size = ui.interact(c, id(p, "size"), Sense::drag()).on_hover_and_drag_cursor(CursorIcon::ResizeNwSe);
        size.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, format!("Resize the {}", p.name().to_lowercase())));
        let ink = if size.hovered() || size.dragged() { t.red } else { t.dim };
        for k in [4.0, 8.0, 12.0] {
            ui.painter().line_segment([pos2(c.right() - k, c.bottom() - 2.0), pos2(c.right() - 2.0, c.bottom() - k)], Stroke::new(1.5_f32, ink));
        }
        (frame.inner, size, r)
    });
    let ((grip, inside), size, r) = shown.inner;
    let hold = id(p, "hold");
    if grip.drag_started() {
        if let Some(at) = ctx.input(|i| i.pointer.press_origin()) {
            ctx.data_mut(|d| d.insert_temp(hold, at - r.min));
        }
    }
    let held = ctx.data(|d| d.get_temp::<Vec2>(hold));
    let f = app.prefs.float_mut(p)?;
    if let (true, Some(at), Some(h)) = (grip.dragged(), grip.interact_pointer_pos(), held) {
        (f.x, f.y) = (at.x - h.x, at.y - h.y);
    }
    if let (true, Some(at)) = (size.dragged(), size.interact_pointer_pos()) {
        // Hold the upper left corner still, wherever the pane had been pushed to.
        (f.x, f.y) = (r.left(), r.top());
        f.w = (at.x + 5.0 - r.left()).clamp(lo, most.min(over.right() - r.left()).max(lo));
        // Pulling sideways only leaves the height to follow what is shown.
        let h = at.y + 5.0 - r.top() - (r.height() - inside);
        if p != Pane::Keypad && (f.h > 0.0 || (h - inside).abs() > 8.0) {
            f.h = h.clamp(60.0, highest.min(over.bottom() - r.top() - (r.height() - inside)).max(60.0));
        }
    }
    if grip.drag_stopped() || size.drag_stopped() {
        app.prefs.save();
    }
    Some(first)
}
