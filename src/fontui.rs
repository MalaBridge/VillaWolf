//! Choosing fonts: the Fonts window and the font lines in the Inspector.

use crate::app::*;
use crate::draw::{raster, Item, Paint, Shape as Ink};
use crate::fonts;
use crate::look::{bold, narrow, to_image, Theme};
use crate::model::*;

use crate::texts::{Kind, KINDS, PT};
use eframe::egui::{Id, *};
use std::collections::HashMap;
use std::sync::Arc;

/// One thing changed about a look. None goes back to the usual.
#[derive(Clone, PartialEq, Debug)]
pub enum Change {
    Family(Option<String>),
    Size(f32),
    Bold(bool),
    Italic(bool),
    Back,
}
impl Change {
    pub fn on(&self, l: &mut Look) {
        match self {
            Change::Family(f) => l.family = f.clone(),
            Change::Size(k) => l.size = ((k - 1.0).abs() > 0.004).then_some(*k),
            Change::Bold(b) => l.bold = Some(*b),
            Change::Italic(b) => l.italic = Some(*b),
            Change::Back => *l = Look::default(),
        }
    }
}

/// A list of fonts to choose from. `usual` names the first entry, which takes the choice back.
fn family(ui: &mut Ui, t: &Theme, name: &str, now: &str, w: f32, usual: Option<&str>) -> Option<Option<String>> {
    let mut out = None;
    let find = ui.id().with(("find font", name));
    let r = ComboBox::from_id_salt(("font", name)).selected_text(now).width(w).height(340.0).truncate().close_behavior(PopupCloseBehavior::CloseOnClickOutside).show_ui(ui, |ui| {
        ui.set_min_width(300.0);
        // Freshly opened: an empty search field, ready to type in.
        let (pass, seen) = (ui.ctx().cumulative_pass_nr(), find.with("seen"));
        let fresh = ui.data(|d| d.get_temp::<u64>(seen)).is_none_or(|p| p + 1 < pass);
        ui.data_mut(|d| d.insert_temp(seen, pass));
        let mut q: String = if fresh { String::new() } else { ui.data(|d| d.get_temp(find)).unwrap_or_default() };
        let r = ui.add(TextEdit::singleline(&mut q).hint_text("Find a font").desired_width(f32::INFINITY));
        r.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, "Find a font"));
        if fresh {
            r.request_focus();
        }
        if r.changed() || fresh {
            ui.data_mut(|d| d.insert_temp(find, q.clone()));
        }
        let q = q.trim().to_lowercase();
        let fits = |n: &str| q.is_empty() || n.to_lowercase().contains(&q);
        let head = |ui: &mut Ui, s: &str| {
            ui.add_space(4.0);
            ui.label(RichText::new(s).font(bold(13.5)).color(t.dim));
        };
        if let Some(u) = usual.filter(|_| q.is_empty()) {
            if ui.selectable_label(false, u).clicked() {
                out = Some(None);
            }
        }
        head(ui, "In every VillaWolf");
        for (f, about) in fonts::BUILT_IN.iter().filter(|f| fits(f.0) || fits(f.1)) {
            if ui.selectable_label(now == *f, format!("{f}, {about}")).clicked() {
                out = Some(Some(f.to_string()));
            }
        }
        head(ui, "On this computer");
        match fonts::on_this_computer() {
            Some(v) => {
                for f in v.iter().filter(|f| fits(f)) {
                    if ui.selectable_label(now == f, f).clicked() {
                        out = Some(Some(f.clone()));
                    }
                }
            }
            None => {
                ui.label(RichText::new("Looking for fonts…").color(t.dim));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        if out.is_some() {
            ui.memory_mut(|m| m.close_popup());

        }
    });
    r.response.widget_info(|| WidgetInfo::labeled(WidgetType::ComboBox, true, format!("{name}, font: {now}")));
    out
}
/// Bold and italic. Greyed out when the font has no such letters.
fn weight(ui: &mut Ui, name: &str, l: &Look) -> Option<Change> {
    let has = fonts::styles(l.family.as_deref().unwrap_or(""));
    let mut out = None;
    for (on, can, text, word) in [(l.bold == Some(true), has.0, RichText::new("B").font(bold(16.0)), "bold"), (l.italic == Some(true), has.1, RichText::new(" I ").font(bold(16.0)).italics(), "italic")] {
        let r = ui.add_enabled(can, SelectableLabel::new(on && can, text));
        r.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, can, on, format!("{name}, {word}")));
        if r.on_hover_text(if word == "bold" { "Bold" } else { "Italic" }).on_disabled_hover_text(format!("This font has no {word}.")).clicked() {
            out = Some(if word == "bold" { Change::Bold(!on) } else { Change::Italic(!on) });
        }
    }
    out
}
/// The size in points, for a usual size in millimetres.
fn size(ui: &mut Ui, name: &str, l: &Look, usual: f32) -> Option<Change> {
    let usual = (usual / PT).max(0.1);
    let mut pt = usual * l.size.unwrap_or(1.0);
    let r = ui.add(DragValue::new(&mut pt).range(usual * 0.3..=usual * 5.0).speed(0.1).fixed_decimals(1).suffix(" pt"));
    r.widget_info(|| WidgetInfo::labeled(WidgetType::DragValue, true, format!("{name}, size in points")));
    r.changed().then(|| Change::Size(pt / usual))
}
/// Words in their own font, as they come out on paper.
fn sample(ui: &mut Ui, t: &Theme, l: &Look, text: &str, w: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(w, 24.0), Sense::hover());
    let ppp = ui.ctx().pixels_per_point();
    let c = t.text;
    let key = format!("{l:?}{text}{ppp}{c:?}");
    let id = Id::new("font samples");
    let tex = ui.ctx().data(|d| d.get_temp::<Arc<HashMap<String, TextureHandle>>>(id)).and_then(|m| m.get(&key).cloned()).unwrap_or_else(|| {
        let f = fonts::face(l.family.as_deref().unwrap_or(""), l.bold == Some(true), l.italic == Some(true));
        let item = Item::new(Ink::Text { font: f, s: text.into(), size: 17.0, x: 2.0, y: 17.5 }, None);
        let pm = raster(&[item], ppp, 0.0, 0.0, (w * ppp) as u32, (24.0 * ppp) as u32, &Paint { ink: [c.r(), c.g(), c.b()], paper: None, mark: &|_| None });
        let h = ui.ctx().load_texture("font sample", to_image(&pm), TextureOptions::LINEAR);
        ui.ctx().data_mut(|d| {
            let m = Arc::make_mut(d.get_temp_mut_or_default::<Arc<HashMap<String, TextureHandle>>>(id));
            if m.len() > 200 {
                m.clear();
            }
            m.insert(key, h.clone());
        });
        h
    });
    ui.painter().image(tex.id(), Rect::from_min_size(rect.min, tex.size_vec2() / ppp), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
}

pub fn window(ui: &mut Ui, app: &mut App, t: &Theme) {
    ui.add(Label::new(RichText::new("These fonts are for the whole score and its parts. To change only some words, select them on the page and use the Inspector.").font(narrow(13.5)).color(t.dim)).wrap());
    ui.add_space(6.0);
    let name = |ui: &mut Ui, s: &str| {
        let (r, _) = ui.allocate_exact_size(vec2(158.0, 24.0), Sense::hover());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, s, narrow(14.5), t.dim);
    };
    let st = app.s().style.clone();
    let sp = app.setup().staff_mm / 4.0;
    ui.horizontal(|ui| {
        name(ui, "All text");
        if let Some(Some(f)) = family(ui, t, "All text", &st.text_font, 170.0, None) {
            app.edit("Text font", |s| s.style.text_font = f);
        }
        ui.label(RichText::new("The font for everything that has none of its own.").font(narrow(13.5)).color(t.dim));
    });
    ui.separator();
    let mut change: Option<(Kind, Change)> = None;
    let h = (ui.ctx().screen_rect().height() - 330.0).clamp(120.0, 520.0);
    ScrollArea::vertical().max_height(h).auto_shrink([false, true]).show(ui, |ui| {
        for k in &KINDS {
            ui.horizontal(|ui| {
                let l = st.look(k.kind, &Look::default());
                name(ui, k.name);
                let own = st.fonts.get(k.key);
                let c = family(ui, t, k.name, l.family.as_deref().unwrap_or(""), 170.0, own.and_then(|o| o.family.as_ref()).map(|_| "The font for all text")).map(Change::Family);
                let mm = st.usual_size(k.kind) * if k.kind.on_paper() { 1.0 } else { sp };
                let c = ui.allocate_ui(vec2(66.0, 24.0), |ui| { ui.set_min_width(66.0); size(ui, k.name, &l, mm) }).inner.or(c);
                let c = weight(ui, k.name, &l).or(c);
                let w = (ui.available_width() - 64.0).max(60.0);
                sample(ui, t, &l, k.sample, w);
                let r = ui.add_visible(own.is_some(), Button::new("Reset"));
                r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, own.is_some(), format!("Reset {}", k.name)));
                let c = if r.clicked() { Some(Change::Back) } else { c };
                if let Some(c) = c {
                    change = Some((k.kind, c));
                }
            });
        }
    });
    if let Some((k, c)) = change {
        app.edit_smooth(&format!("Font of {}", k.about().name), |s| s.style.change_look(k, |l| c.on(l)));
    }
    let missing = missing(app);
    if !missing.is_empty() {
        ui.add_space(4.0);
        ui.add(Label::new(RichText::new(missing).color(t.ochre)).wrap());
    }
    ui.add_space(4.0);
    if ui.add_enabled(!st.fonts.is_empty(), Button::new("Put every kind of text back")).clicked() {
        app.edit("Fonts back to usual", |s| s.style.fonts.clear());
    }
}
/// A sentence about fonts that aren't here, or nothing.
pub fn missing(app: &App) -> String {
    app.s().missing_fonts().iter().map(|(f, i)| format!("This computer doesn't have {f}, so {i} is shown instead.")).collect::<Vec<_>>().join(" ")
}

/// Font lines for what is selected.
pub fn inspector(ui: &mut Ui, app: &mut App, t: &Theme) {
    let Sel::Items(v) = &app.sel else { return };
    let v: Vec<_> = v.iter().copied().filter(|e| app.s().kind_of(*e).is_some()).collect();
    let Some(&first) = v.first() else { return };
    let s = app.s();
    let kind = s.kind_of(first).unwrap();
    let own = s.own_look(first).cloned();
    let l = s.style.look(kind, own.as_ref().unwrap_or(&Look::default()));
    let mm = s.style.usual_size(kind) * if kind.on_paper() { 1.0 } else { app.setup().staff_mm / 4.0 };
    ui.separator();
    let word = kind.about().name;
    let mut c = None;
    let given = own.clone().unwrap_or_else(|| s.style.fonts.get(kind.about().key).cloned().unwrap_or_default());
    crate::panes::row(ui, t, "Font", |ui| {
        let w = 130.0_f32.min(ui.available_width());
        c = family(ui, t, "Selected words", l.family.as_deref().unwrap_or(""), w, given.family.as_ref().map(|_| "The usual font")).map(Change::Family);
    });
    crate::panes::row(ui, t, "Size", |ui| {
        c = size(ui, "Selected words", &l, mm).or(c.take());
        c = weight(ui, "Selected words", &l).or(c.take());
    });
    ui.horizontal_wrapped(|ui| {
        if given != Look::default() && ui.button("Usual look").clicked() {
            c = Some(Change::Back);
        }
        if ui.button("All fonts…").clicked() {
            app.dialog = Some(Dialog::Fonts);
        }
    });
    if own.is_none() && !matches!(kind, Kind::Title | Kind::Subtitle | Kind::Composer | Kind::Lyricist | Kind::Copyright) {
        ui.label(RichText::new(format!("This changes all of these: {word}.")).font(narrow(13.0)).color(t.dim));
    }
    if let Some(c) = c {
        app.edit_smooth("Font of selected text", |s| s.change_looks(&v, |l| c.on(l)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::Font;
    use eframe::egui::Event;

    struct Screen {
        ctx: Context,
        words: Vec<(String, Rect)>,
    }
    impl Screen {
        fn frame(&mut self, a: &mut App, events: Vec<Event>, inspect: bool) {
            let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 800.0))), events, ..Default::default() };
            let out = self.ctx.run(raw, |ctx| {
                CentralPanel::default().show(ctx, |ui| if inspect { inspector(ui, a, &Theme::NIGHT) } else { window(ui, a, &Theme::NIGHT) });
            });
            self.words = out.shapes.iter().filter_map(|s| if let epaint::Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.visual_bounding_rect())) } else { None }).collect();
        }
        /// Click on the `n`th place where these words stand.
        fn click(&mut self, a: &mut App, word: &str, n: usize, inspect: bool) {
            let p = self.words.iter().filter(|w| w.0.starts_with(word)).nth(n).unwrap_or_else(|| panic!("{word} isn't there: {:?}", self.words)).1.center();
            self.frame(a, vec![Event::PointerMoved(p)], inspect);
            for pressed in [true, false] {
                self.frame(a, vec![Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }], inspect);
            }
            self.frame(a, vec![], inspect);
        }
    }
    #[test]
    fn fonts_are_chosen_with_the_mouse() {
        let mut a = App::new(Prefs::default(), true);
        a.open_score(crate::sample::sample(), None, true);
        let ctx = Context::default();
        crate::look::install_fonts(&ctx);
        let mut s = Screen { ctx, words: vec![] };
        (0..3).for_each(|_| s.frame(&mut a, vec![], false));
        // The first list is for all text, the second for the title.
        s.click(&mut a, "PT Serif", 1, false);
        s.frame(&mut a, vec![Event::Text("pala".into())], false);
        s.frame(&mut a, vec![], false);
        s.click(&mut a, "Domitian, like Palatino", 0, false);
        let title = a.s().style.look(Kind::Title, &Look::default());
        assert_eq!((title.family.as_deref(), title.bold), (Some("Domitian"), Some(true)));
        assert_eq!(a.s().style.fonts.len(), 1);
        s.frame(&mut a, vec![], false);
        s.click(&mut a, "B", 0, false);
        assert_eq!(a.s().style.look(Kind::Title, &Look::default()).bold, Some(false));
        s.click(&mut a, "Reset", 0, false);
        assert!(a.s().style.fonts.is_empty());
        // One tempo mark, from the Inspector.
        let id = a.s().bars[0].tempos[0].id;
        a.select(Sel::Items(vec![crate::draw::Elem::Tempo { bar: 0, id }]));
        (0..3).for_each(|_| s.frame(&mut a, vec![], true));
        s.click(&mut a, "PT Serif", 0, true);
        s.click(&mut a, "Edwin", 0, true);
        assert_eq!(a.s().bars[0].tempos[0].look.family.as_deref(), Some("Edwin"));
        assert!(a.s().style.fonts.is_empty() && fonts::face("Edwin", true, false) != Font::SerifB);
        s.click(&mut a, "Usual look", 0, true);
        assert_eq!(a.s().bars[0].tempos[0].look, Look::default());
    }
}
