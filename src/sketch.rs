//! Drawing a symbol by hand, over the lines of a staff so that its size is clear from the start.

use crate::app::*;
use crate::art;
use crate::look::{bold, narrow, Theme};
use crate::model::Sym;
use eframe::egui::*;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Tool {
    #[default]
    Pencil,
    Line,
    Arrow,
    Oval,
    Box,
}
const TOOLS: [(Tool, &str); 5] = [(Tool::Pencil, "Pencil"), (Tool::Line, "Line"), (Tool::Arrow, "Arrow"), (Tool::Oval, "Oval"), (Tool::Box, "Box")];

/// Points in staff spaces; the first and last ones are enough for everything but the pencil.
#[derive(Clone, PartialEq, Debug)]
pub struct Line {
    pub tool: Tool,
    pub pts: Vec<[f32; 2]>,
    pub w: f32,
    pub fill: bool,
}
pub struct Sketch {
    pub lines: Vec<Line>,
    undone: Vec<Line>,
    tool: Tool,
    w: f32,
    fill: bool,
    straight: bool,
    name: String,
    drawing: bool,
    problem: String,
}
impl Default for Sketch {
    fn default() -> Self {
        Sketch { lines: vec![], undone: vec![], tool: Tool::Pencil, w: 0.18, fill: false, straight: false, name: String::new(), drawing: false, problem: String::new() }
    }
}
/// The head of an arrow: its tip and the two corners.
fn head(l: &Line) -> [[f32; 2]; 3] {
    let (a, b) = (l.pts[0], *l.pts.last().unwrap());
    let d = [b[0] - a[0], b[1] - a[1]];
    let n = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-3);
    let (u, k) = ([d[0] / n, d[1] / n], 0.55 + 2.0 * l.w);
    let base = [b[0] - u[0] * k, b[1] - u[1] * k];
    [b, [base[0] - u[1] * k * 0.5, base[1] + u[0] * k * 0.5], [base[0] + u[1] * k * 0.5, base[1] - u[0] * k * 0.5]]
}
/// The drawing as an SVG file, a hundred units to a staff space.
pub fn svg(lines: &[Line]) -> String {
    let f = |v: f32| (v * 100.0).round();
    let p = |q: [f32; 2]| format!("{} {}", f(q[0]), f(q[1]));
    let mut o = String::from("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"4000\" height=\"4000\" viewBox=\"0 0 4000 4000\" data-staff-space=\"100\">");
    for l in lines {
        let look = format!("fill=\"{}\" stroke=\"#000\" stroke-width=\"{}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"", if l.fill && l.tool != Tool::Line { "#000" } else { "none" }, f(l.w));
        let (a, b) = (l.pts[0], *l.pts.last().unwrap());
        o += &match l.tool {
            Tool::Pencil => {
                // Through the middles between the points, which takes the shake out of the hand.
                let mut d = format!("M{}", p(a));
                for w in l.pts.windows(2).skip(1) {
                    d += &format!("Q{} {}", p(w[0]), p([(w[0][0] + w[1][0]) / 2.0, (w[0][1] + w[1][1]) / 2.0]));
                }
                // A tap leaves a dot.
                d += &format!("L{}", p(if l.pts.len() == 1 { [a[0] + 0.01, a[1]] } else { b }));
                format!("<path d=\"{d}{}\" {look}/>", if l.fill { "Z" } else { "" })
            }
            Tool::Line => format!("<path d=\"M{}L{}\" {look}/>", p(a), p(b)),
            Tool::Arrow => {
                let [t, x, y] = head(l);
                let base = [(x[0] + y[0]) / 2.0, (x[1] + y[1]) / 2.0];
                format!("<path d=\"M{}L{}\" {look}/><path d=\"M{}L{}L{}Z\" fill=\"#000\"/>", p(a), p(base), p(t), p(x), p(y))
            }
            Tool::Oval => format!("<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\" {look}/>", f((a[0] + b[0]) / 2.0), f((a[1] + b[1]) / 2.0), f((a[0] - b[0]).abs() / 2.0).max(1.0), f((a[1] - b[1]).abs() / 2.0).max(1.0)),
            Tool::Box => format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" {look}/>", f(a[0].min(b[0])), f(a[1].min(b[1])), f((a[0] - b[0]).abs()).max(1.0), f((a[1] - b[1]).abs()).max(1.0)),
        };
    }
    o + "</svg>"
}

/// The drawing window; true closes it.
pub fn window(ui: &mut Ui, app: &mut App, t: &Theme, k: &mut Sketch) -> bool {
    ui.horizontal_wrapped(|ui| {
        for (tool, name) in TOOLS {
            if ui.selectable_label(k.tool == tool, name).clicked() {
                k.tool = tool;
            }
        }
        ui.separator();
        ui.checkbox(&mut k.fill, "Filled");
        ui.checkbox(&mut k.straight, "Straight").on_hover_text("Lines go level, upright or at 45 degrees, and ovals are circles. Holding Shift does the same.");
    });
    ui.horizontal_wrapped(|ui| {
        ui.label("Thickness");
        ui.add(Slider::new(&mut k.w, 0.06..=1.0).show_value(false)).widget_info(|| WidgetInfo::slider(true, k.w as f64, "Thickness"));
        if ui.add_enabled(!k.lines.is_empty(), Button::new("Undo")).clicked() {
            k.undone.extend(k.lines.pop());
        }
        if ui.add_enabled(!k.undone.is_empty(), Button::new("Redo")).clicked() {
            k.lines.extend(k.undone.pop());
        }
        if ui.add_enabled(!k.lines.is_empty(), Button::new("Clear")).clicked() {
            k.undone.clear();
            k.lines.clear();
        }
    });
    let size = vec2(ui.available_width(), (ui.ctx().screen_rect().height() - 320.0).clamp(160.0, 320.0));
    let (area, r) = ui.allocate_exact_size(size, Sense::click_and_drag());
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, "Drawing area"));
    let (paper, ink) = (Color32::from_rgb(252, 249, 240), Color32::from_rgb(20, 18, 16));
    let sp = 24.0;
    let to = |p: [f32; 2]| area.left_top() + vec2(p[0], p[1]) * sp;
    let of = |p: Pos2| { let p = (area.shrink(2.0).clamp(p) - area.left_top()) / sp; [p.x, p.y] };
    let g = ui.painter_at(area);
    g.rect_filled(area, 0.0, paper);
    let top = area.center().y - 2.0 * sp;
    for i in 0..5 {
        g.hline(area.x_range(), top + i as f32 * sp, Stroke::new(1.0_f32, Color32::from_rgb(200, 195, 182)));
    }
    if let (true, Some(p)) = (r.drag_started() || r.clicked(), ui.input(|i| i.pointer.press_origin()).or(r.interact_pointer_pos())) {
        k.lines.push(Line { tool: k.tool, pts: vec![of(p)], w: k.w, fill: k.fill });
        k.undone.clear();
        k.drawing = r.drag_started();
        if r.clicked() && k.tool != Tool::Pencil {
            // A shape needs a size.
            k.lines.pop();
        }
    }
    if let (true, true, Some(p)) = (k.drawing, r.dragged(), r.interact_pointer_pos()) {
        let straight = k.straight || ui.input(|i| i.modifiers.shift);
        let mut p = of(p);
        if let Some(l) = k.lines.last_mut() {
            if l.tool == Tool::Pencil {
                let q = l.pts.last().unwrap();
                if (q[0] - p[0]).abs() + (q[1] - p[1]).abs() > 0.08 {
                    l.pts.push(p);
                }
            } else {
                let a = l.pts[0];
                let (x, y) = (p[0] - a[0], p[1] - a[1]);
                if straight {
                    let m = x.abs().max(y.abs());
                    p = match l.tool {
                        Tool::Line | Tool::Arrow if y.abs() < 0.4 * x.abs() => [p[0], a[1]],
                        Tool::Line | Tool::Arrow if x.abs() < 0.4 * y.abs() => [a[0], p[1]],
                        _ => [a[0] + m * x.signum(), a[1] + m * y.signum()],
                    };
                }
                l.pts.truncate(1);
                l.pts.push(p);
            }
        }
    }
    if r.drag_stopped() {
        k.drawing = false;
        if k.lines.last().is_some_and(|l| l.tool != Tool::Pencil && l.pts.len() < 2) {
            k.lines.pop();
        }
    }
    for l in &k.lines {
        let pen = Stroke::new(l.w * sp, ink);
        let (a, b) = (to(l.pts[0]), to(*l.pts.last().unwrap()));
        match l.tool {
            Tool::Pencil => {
                let v: Vec<Pos2> = l.pts.iter().map(|p| to(*p)).collect();
                g.circle_filled(a, pen.width / 2.0, ink);
                g.circle_filled(b, pen.width / 2.0, ink);
                if l.fill && v.len() > 2 {
                    g.add(Shape::Path(epaint::PathShape { points: v.clone(), closed: true, fill: ink.gamma_multiply(0.55), stroke: Stroke::NONE.into() }));
                }
                g.add(if l.fill { Shape::closed_line(v, pen) } else { Shape::line(v, pen) });
            }
            Tool::Line => _ = g.line_segment([a, b], pen),
            Tool::Arrow => {
                let h = head(l).map(to);
                g.line_segment([a, h[1] + (h[2] - h[1]) / 2.0], pen);
                g.add(Shape::convex_polygon(h.to_vec(), ink, Stroke::NONE));
            }
            Tool::Oval => _ = g.add(epaint::EllipseShape { center: a + (b - a) / 2.0, radius: (b - a).abs() / 2.0, fill: if l.fill { ink } else { Color32::TRANSPARENT }, stroke: pen }),
            Tool::Box => _ = g.rect(Rect::from_two_pos(a, b), 0.0, if l.fill { ink } else { Color32::TRANSPARENT }, pen, StrokeKind::Middle),
        }
    }
    ui.label(RichText::new("The lines show the size of a staff. They aren't part of the symbol.").font(narrow(13.5)).color(t.dim));
    if !k.problem.is_empty() {
        ui.label(RichText::new(&k.problem).color(t.red));
    }
    let mut close = false;
    ui.horizontal(|ui| {
        let r = ui.add(TextEdit::singleline(&mut k.name).hint_text("Name of the symbol").desired_width(240.0));
        r.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, "Name of the symbol"));
        for (label, place) in [("Save and place", true), ("Save", false)] {
            if ui.add_enabled(!k.lines.is_empty(), Button::new(RichText::new(label).font(bold(14.0)))).clicked() {
                match k.save() {
                    Ok(x) => {
                        app.dialog = None;
                        if place {
                            app.add_symbol(x);
                        } else {
                            app.say(&format!("Saved {} among your own symbols", x.id));
                            app.dialog = Some(Dialog::Pick("Symbols"));
                        }
                    }
                    Err(e) => k.problem = e,
                }
            }
        }
        if ui.button("Back").clicked() {
            app.dialog = Some(Dialog::Pick("Symbols"));
        }
    });
    close &= app.dialog.is_none();
    close
}
impl Sketch {
    fn save(&self) -> Result<Sym, String> {
        let (clean, _) = art::import(&svg(&self.lines))?;
        let name = art::keep(if self.name.trim().is_empty() { "My symbol" } else { &self.name }, &clean)?;
        Ok(Sym { id: name, svg: Some(clean), ..Default::default() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drawings_keep_their_size() {
        let l = |tool, pts: &[[f32; 2]]| Line { tool, pts: pts.to_vec(), w: 0.2, fill: false };
        let all = [l(Tool::Oval, &[[2.0, 2.0], [6.0, 4.0]]), l(Tool::Pencil, &[[3.0, 3.0]]), l(Tool::Arrow, &[[2.5, 3.0], [5.0, 3.0]]), l(Tool::Box, &[[3.0, 2.5], [4.0, 3.5]]), l(Tool::Pencil, &[[3.0, 3.0], [3.5, 3.2], [4.0, 3.0]])];
        let (clean, lost) = art::import(&svg(&all)).unwrap();
        let a = art::art(&clean).unwrap();
        assert!(lost.is_empty() && a.parts.len() == 6, "{}", a.parts.len());
        assert!((a.w - 4.2).abs() < 0.05 && (a.h - 2.2).abs() < 0.05, "{} {}", a.w, a.h);
    }
}
