//! The VillaWolf identity: a constructivist poster palette on a keyboard-first, tiled desktop.
//! Square corners, hard red, bone paper, and a wolf cut from a few straight lines.

use crate::draw::{to_skia, Cmd, Font, FONT_FILES};
use eframe::egui::*;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq)]
pub struct Theme {
    pub dark: bool,
    /// Behind the panes.
    pub ground: Color32,
    pub pane: Color32,
    /// Raised things: buttons, fields.
    pub raised: Color32,
    pub hover: Color32,
    pub edge: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub red: Color32,
    /// Text on red.
    pub on_red: Color32,
    pub ochre: Color32,
    pub desk: Color32,
}
const fn c(h: u32) -> Color32 {
    Color32::from_rgb((h >> 16) as u8, (h >> 8) as u8, h as u8)
}
impl Theme {
    pub const NIGHT: Theme = Theme {
        dark: true,
        ground: c(0x100F0E),
        pane: c(0x1A1816),
        raised: c(0x282420),
        hover: c(0x38322C),
        edge: c(0x453E36),
        text: c(0xF0E7D6),
        dim: c(0xB3A793),
        red: c(0xE5352B),
        on_red: c(0xFFFFFF),
        ochre: c(0xE3A83B),
        desk: c(0x22201E),
    };
    pub const DAY: Theme = Theme {
        dark: false,
        ground: c(0xD9CDB6),
        pane: c(0xF1E8D6),
        raised: c(0xE4D8C0),
        hover: c(0xD6C7A9),
        edge: c(0xA89A80),
        text: c(0x1A1512),
        dim: c(0x5C5143),
        red: c(0xC21F18),
        on_red: c(0xFFFFFF),
        ochre: c(0x8A5A00),
        desk: c(0xBFB298),
    };
    /// Text fields and the tracks of scroll bars.
    pub fn track(&self) -> Color32 {
        if self.dark { c(0x0C0B0A) } else { c(0xFBF6EA) }
    }
}

pub fn poster(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("poster".into()))
}
pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}
pub fn narrow(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn install_fonts(ctx: &Context) {
    let mut f = FontDefinitions::default();
    let data = |k: Font| FONT_FILES.iter().find(|x| x.0 == k).unwrap().1;
    for (n, k) in [("narrow", Font::Narrow), ("narrowb", Font::NarrowB), ("jb", Font::Mono), ("russo", Font::Poster)] {
        f.font_data.insert(n.into(), Arc::new(FontData::from_static(data(k))));
    }
    // Flats and sharps inside words come from the music font, enlarged to match.
    let mut signs = FontData::from_static(data(Font::Music));
    signs.tweak = FontTweak { scale: 1.45, ..Default::default() };
    f.font_data.insert("signs".into(), Arc::new(signs));
    let mut rest = f.families[&FontFamily::Proportional].clone();
    rest.insert(0, "signs".into());
    let with = |n: &str| std::iter::once(n.to_string()).chain(rest.iter().cloned()).collect::<Vec<_>>();
    f.families.insert(FontFamily::Proportional, with("narrow"));
    f.families.insert(FontFamily::Monospace, with("jb"));
    f.families.insert(FontFamily::Name("poster".into()), with("russo"));
    f.families.insert(FontFamily::Name("bold".into()), with("narrowb"));
    ctx.set_fonts(f);
}

/// While the button is down, what it holds is red: the handle of any scroll bar, like that of the score.
pub fn grab(ctx: &Context, t: &Theme, down: bool) {
    let ink = if down { t.red } else { t.text };
    if ctx.style().visuals.widgets.active.fg_stroke.color != ink {
        ctx.all_styles_mut(|s| s.visuals.widgets.active.fg_stroke.color = ink);
    }
}
pub fn apply(ctx: &Context, t: &Theme) {
    let t = *t;
    ctx.all_styles_mut(move |s| {
        let mut v = if t.dark { Visuals::dark() } else { Visuals::light() };
        let sq = CornerRadius::ZERO;
        let wv = |fill: Color32, edge: Color32, w: f32, fg: Color32| style::WidgetVisuals { bg_fill: fill, weak_bg_fill: fill, bg_stroke: Stroke::new(w, edge), corner_radius: sq, fg_stroke: Stroke::new(1.0_f32, fg), expansion: 0.0 };
        v.widgets.noninteractive = wv(t.pane, t.edge, 1.0, t.text);
        v.widgets.inactive = wv(t.raised, t.edge, 1.0, t.text);
        v.widgets.hovered = wv(t.hover, t.text, 1.0, t.text);
        // "Active" is also what a focused control looks like.
        v.widgets.active = wv(t.hover, t.red, 2.0, t.text);
        v.widgets.open = wv(t.hover, t.red, 1.0, t.text);
        v.selection.bg_fill = if t.dark { c(0x7E1F19) } else { c(0xF0B5AC) };
        v.selection.stroke = Stroke::new(1.0_f32, t.text);
        v.window_fill = t.pane;
        v.panel_fill = t.pane;
        v.window_stroke = Stroke::new(2.0_f32, t.red);
        v.window_corner_radius = sq;
        v.menu_corner_radius = sq;
        v.window_shadow = Shadow { offset: [8, 8], blur: 0, spread: 0, color: Color32::from_black_alpha(if t.dark { 150 } else { 70 }) };
        v.popup_shadow = Shadow { offset: [5, 5], blur: 0, spread: 0, color: Color32::from_black_alpha(if t.dark { 150 } else { 70 }) };
        v.extreme_bg_color = t.track();
        v.faint_bg_color = t.raised;
        v.hyperlink_color = t.red;
        v.warn_fg_color = t.ochre;
        v.error_fg_color = t.red;
        v.slider_trailing_fill = true;
        v.handle_shape = style::HandleShape::Rect { aspect_ratio: 0.45 };
        s.visuals = v;
        s.spacing.item_spacing = vec2(5.0, 5.0);
        s.spacing.button_padding = vec2(8.0, 3.0);
        s.spacing.interact_size.y = 22.0;
        // The handle has the colour of the text, on a track of its own: it must be seen at once.
        s.spacing.scroll.bar_width = 11.0;
        s.spacing.scroll.floating = false;
        s.spacing.scroll.foreground_color = true;
        s.interaction.tooltip_delay = 0.35;
        s.text_styles = [(TextStyle::Body, narrow(14.5)), (TextStyle::Button, narrow(14.5)), (TextStyle::Small, narrow(12.0)), (TextStyle::Monospace, mono(12.0)), (TextStyle::Heading, poster(18.0))].into();
    });
}

// ---------------------------------------------------------------- the wolf

/// Straight-cut wolf's head on a 100 × 100 field. Two halves: one ink, one red.
const LEFT: &[(f32, f32)] = &[(10., 3.), (36., 26.), (48.5, 22.), (48.5, 97.), (37., 77.), (19., 63.), (6., 43.)];
const RIGHT: &[(f32, f32)] = &[(90., 3.), (64., 26.), (51.5, 22.), (51.5, 97.), (63., 77.), (81., 63.), (94., 43.)];
/// Eyes, inner ears, and the wedge of the muzzle, all cut away.
const CUTS: &[&[(f32, f32)]] = &[
    &[(22., 44.), (41., 53.), (38., 59.), (27., 54.)],
    &[(78., 44.), (59., 53.), (62., 59.), (73., 54.)],
    &[(15., 14.), (28., 28.), (15., 36.)],
    &[(85., 14.), (72., 28.), (85., 36.)],
    &[(39., 70.), (48.5, 62.), (48.5, 65.5), (41.5, 72.5)],
    &[(61., 70.), (51.5, 62.), (51.5, 65.5), (58.5, 72.5)],
];
fn cmds(p: &[(f32, f32)]) -> Vec<Cmd> {
    let mut v: Vec<Cmd> = p.iter().enumerate().map(|(i, p)| if i == 0 { Cmd::M(p.0, p.1) } else { Cmd::L(p.0, p.1) }).collect();
    v.push(Cmd::Z);
    v
}
/// The mark at any size. Give both halves one colour for the monochrome version.
pub fn wolf(px: u32, left: Color32, right: Color32, plate: Option<Color32>) -> tiny_skia::Pixmap {
    use tiny_skia::*;
    let mut pm = Pixmap::new(px, px).unwrap();
    let paint = |c: Color32| {
        let mut p = Paint { anti_alias: true, ..Default::default() };
        p.set_color_rgba8(c.r(), c.g(), c.b(), c.a());
        p
    };
    let k = px as f32 / 100.0;
    let (s, o) = if plate.is_some() { (k * 0.74, k * 13.0) } else { (k, 0.0) };
    if let Some(c) = plate {
        pm.fill(Color::from_rgba8(c.r(), c.g(), c.b(), 255));
        // The red wedge behind the head.
        let w = cmds(&[(100., 0.), (100., 62.), (30., 0.)]);
        pm.fill_path(&to_skia(&w).unwrap(), &paint(right), FillRule::Winding, Transform::from_scale(k, k), None);
    }
    let right = if plate.is_some() { left } else { right };
    let t = Transform::from_row(s, 0.0, 0.0, s, o, o);
    let mut mask = Mask::new(px, px).unwrap();
    mask.fill_path(&PathBuilder::from_rect(Rect::from_xywh(0.0, 0.0, px as f32, px as f32).unwrap()), FillRule::Winding, true, Transform::identity());
    let mut cut = Mask::new(px, px).unwrap();
    for p in CUTS {
        cut.fill_path(&to_skia(&cmds(p)).unwrap(), FillRule::Winding, true, t);
    }
    mask.data_mut().iter_mut().zip(cut.data()).for_each(|(m, c)| *m -= *c);
    for (p, c) in [(LEFT, left), (RIGHT, right)] {
        pm.fill_path(&to_skia(&cmds(p)).unwrap(), &paint(c), FillRule::Winding, t, Some(&mask));
    }
    pm
}
pub fn app_icon() -> IconData {
    let n = 128;
    let pm = wolf(n, c(0xF0E7D6), c(0xE5352B), Some(c(0x161412)));
    IconData { rgba: pm.data().to_vec(), width: n, height: n }
}

// ---------------------------------------------------------------- icons

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Icon {
    None,
    /// From the outline set, by VillaWolf's name for it.
    Line(&'static str),
    /// A music symbol, by its SMuFL code.
    Music(char),
    /// A short word or number.
    Word(&'static str),
}

pub fn to_image(pm: &tiny_skia::Pixmap) -> ColorImage {
    ColorImage::from_rgba_premultiplied([pm.width() as usize, pm.height() as usize], pm.data())
}
/// Whole screen pixels keep pictures sharp: they are drawn at their own size, never between pixels.
fn on_pixels(ui: &Ui, rect: Rect) -> (Rect, u32) {
    let ppp = ui.ctx().pixels_per_point();
    let px = (rect.width() * ppp).round().max(8.0);
    let at = ((rect.center() - Vec2::splat(px / ppp / 2.0)).to_vec2() * ppp).round() / ppp;
    (Rect::from_min_size(at.to_pos2(), Vec2::splat(px / ppp)), px as u32)
}
pub fn paint_icon(ui: &Ui, icon: Icon, rect: Rect, color: Color32) {
    if let Icon::Word(w) = icon {
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, w, bold(word_size(rect.height())), color);
        return;
    }
    if icon == Icon::None {
        return;
    }
    let (rect, px) = on_pixels(ui, rect);
    let id = Id::new("icons");
    let tex = ui.ctx().data(|d| d.get_temp::<Arc<HashMap<(Icon, u32), TextureHandle>>>(id)).and_then(|m| m.get(&(icon, px)).cloned());
    let tex = tex.or_else(|| {
        let image = crate::icons::pixels(icon, px, rect.width())?;
        let t = ui.ctx().load_texture(format!("{icon:?}"), image, TextureOptions::NEAREST);
        ui.ctx().data_mut(|d| {
            let m = d.get_temp_mut_or_default::<Arc<HashMap<(Icon, u32), TextureHandle>>>(id);
            Arc::make_mut(m).insert((icon, px), t.clone());
        });
        Some(t)
    });
    if let Some(t) = tex {
        ui.painter().image(t.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), color);
    }
}
/// Words among the icons, as tall as the symbols beside them.
fn word_size(side: f32) -> f32 {
    side * 0.76
}
/// The mark in the interface, coloured for the theme.
pub fn paint_wolf(ui: &Ui, rect: Rect, left: Color32, right: Color32) {
    let (rect, px) = on_pixels(ui, rect);
    let id = Id::new(("wolf", px, left, right));
    let tex = ui.ctx().data(|d| d.get_temp::<TextureHandle>(id)).unwrap_or_else(|| {
        let t = ui.ctx().load_texture("wolf", to_image(&wolf(px, left, right, None)), TextureOptions::NEAREST);
        ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
        t
    });
    ui.painter().image(tex.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
}

// ---------------------------------------------------------------- controls

pub struct Chip<'a> {
    pub icon: Icon,
    pub label: &'a str,
    pub name: &'a str,
    pub tip: String,
    pub on: bool,
    pub enabled: bool,
    pub size: Vec2,
}
/// The basic VillaWolf button: icon, optional label, red when on, red outline with focus.
pub fn chip(ui: &mut Ui, t: &Theme, k: Chip) -> Response {
    let sense = if k.enabled { Sense::click() } else { Sense::hover() };
    let font = narrow(14.0);
    let text = (!k.label.is_empty()).then(|| ui.painter().layout_no_wrap(k.label.into(), font, t.text));
    let isz = (k.size.y - 7.0).min(20.0);
    let has_icon = k.icon != Icon::None;
    let word = if let Icon::Word(w) = k.icon { ui.painter().layout_no_wrap(w.into(), bold(word_size(isz)), t.text).size().x } else { isz };
    let need = text.as_ref().map_or(0.0, |g| g.size().x + 6.0) + if has_icon { word.max(isz) + 8.0 } else { 6.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(k.size.x.max(need), k.size.y), sense);
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Button, k.enabled, k.on, k.name));
    if ui.is_rect_visible(rect) {
        let (fill, fg) = if !k.enabled {
            (Color32::TRANSPARENT, t.dim.gamma_multiply(0.5))
        } else if k.on {
            (t.red, t.on_red)
        } else if resp.is_pointer_button_down_on() {
            (t.edge, t.text)
        } else if resp.hovered() {
            (t.hover, t.text)
        } else {
            (Color32::TRANSPARENT, t.text)
        };
        ui.painter().rect_filled(rect, 0.0, fill);
        let mut x = rect.left() + 4.0;
        if has_icon {
            let w = word.max(isz);
            let r = if text.is_some() { Rect::from_min_size(pos2(x, rect.center().y - isz / 2.0), vec2(w, isz)) } else { Rect::from_center_size(rect.center(), vec2(w, isz)) };
            let sq = Rect::from_center_size(r.center(), Vec2::splat(isz));
            paint_icon(ui, k.icon, sq, fg);
            x += w + 4.0;
        }
        if let Some(g) = text {
            ui.painter().galley_with_override_text_color(pos2(if has_icon { x } else { rect.center().x - g.size().x / 2.0 }, rect.center().y - g.size().y / 2.0), g, fg);
        }
        if resp.has_focus() {
            ui.painter().rect_stroke(rect, 0.0, Stroke::new(2.0_f32, if k.on { t.text } else { t.red }), StrokeKind::Inside);
        }
    }
    if k.tip.is_empty() { resp } else { resp.on_hover_text(k.tip) }
}

/// Small numbered caption, the way a poster credits its parts.
pub fn caption(ui: &mut Ui, t: &Theme, s: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(5.0, 10.0), Sense::hover());
        ui.painter().rect_filled(r, 0.0, t.red);
        ui.label(RichText::new(s).font(bold(13.0)).color(t.dim));
    });
}
pub fn pane(t: &Theme, focus: bool) -> Frame {
    Frame::new().fill(t.pane).stroke(Stroke::new(1.0_f32, if focus { t.red } else { t.edge })).inner_margin(Margin::same(6))
}
