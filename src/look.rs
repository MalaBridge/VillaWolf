//! The VillaWolf identity: a constructivist poster palette on a keyboard-first, tiled desktop.
//! Square corners, hard red, bone paper, and a wolf cut from a few straight lines.

use crate::draw::{glyph, to_skia, Cmd, Font, FONT_FILES};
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
        v.extreme_bg_color = if t.dark { c(0x0C0B0A) } else { c(0xFBF6EA) };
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
        s.spacing.scroll.bar_width = 9.0;
        s.spacing.scroll.floating = false;
        s.spacing.scroll.foreground_color = false;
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

/// Line icons on a 24 grid. Commands: M L H V Z as in SVG (absolute), `O x y r` a circle,
/// and a leading `F` fills instead of stroking.
const ICONS: &[(&str, &str)] = &[
    ("bar-single", "M12 4 V20"),
    ("bar-double", "M9.5 4 V20 M14.5 4 V20"),
    ("bar-final", "M8.5 4 V20 M13.5 4 V20 M14.6 4 V20 M15.7 4 V20"),
    ("bar-dashed", "M12 4 V6 M12 10 V12 M12 16 V18"),
    ("bar-tick", "M12 3 V8"),
    ("bar-short", "M12 8 V16"),
    ("new", "M6 3 H14 L19 8 V21 H6 Z M12.5 11 V18 M9 14.5 H16"),
    ("open", "M3 19 V5 H10 L12 8 H20 V11 M3 19 L6 11 H22 L19 19 Z"),
    ("save", "M4 4 H17 L20 7 V20 H4 Z M8 4 V9 H15 V4 M8 20 V14 H16 V20"),
    ("undo", "M9 5 L4 10 L9 15 M4 10 H15 L20 15 V20"),
    ("redo", "M15 5 L20 10 L15 15 M20 10 H9 L4 15 V20"),
    ("cut", "M5 4 L17 17 M19 4 L7 17 O 6 19 2.4 O 18 19 2.4"),
    ("copy", "M8 8 H20 V21 H8 Z M16 8 V3 H4 V16 H8"),
    ("paste", "M5 5 H19 V21 H5 Z M9 3 H15 V7 H9 Z M9 12 H15 M9 16 H15"),
    ("cue", "M5 5 H19 V21 H5 Z M9 3 H15 V7 H9 Z O 11 16 1.8 M12.8 16 V11"),
    ("play", "F M7 4 L20 12 L7 20 Z"),
    ("stop", "F M5 5 H19 V19 H5 Z"),
    ("start", "F M5 4 H8 V20 H5 Z M20 4 L9 12 L20 20 Z"),
    ("loop", "M7 7 H20 V14 M17 4 L20 7 L17 10 M17 18 H4 V11 M7 21 L4 18 L7 15"),
    ("metro", "M8 3 H16 L20 21 H4 Z M12 16 L18 6"),
    ("mixer", "M6 3 V21 M12 3 V21 M18 3 V21 M3 8 H9 M9 15 H15 M15 6 H21"),
    ("search", "O 10 10 6 M14.5 14.5 L21 21"),
    ("help", "M8 8 L10 5 H14 L16 7 V10 L12 13 V16 M12 19 V20.5"),
    ("light", "O 12 12 4 M12 2 V5 M12 19 V22 M2 12 H5 M19 12 H22 M5 5 L7 7 M17 17 L19 19 M19 5 L17 7 M7 17 L5 19"),
    ("bars", "M3 6 H21 M3 10 H21 M3 14 H21 M3 18 H21 M8 6 V18 M16 6 V18"),
    ("bar-add", "M3 6 H13 M3 10 H13 M3 14 H13 M3 18 H13 M8 6 V18 M18 8 V16 M14 12 H22"),
    ("bar-del", "M3 6 H13 M3 10 H13 M3 14 H13 M3 18 H13 M8 6 V18 M15 9 L21 15 M21 9 L15 15"),
    ("page", "M5 3 H19 V21 H5 Z M8 7 H16 M8 11 H16 M8 15 H16"),
    ("strip", "M2 7 H22 M2 12 H22 M2 17 H22 M18 4 L22 7 L18 10"),
    ("landscape", "M3 6 H21 V18 H3 Z M6 10 H18 M6 14 H18"),
    ("margins", "M4 3 H20 V21 H4 Z M8 3 V21 M16 3 V21 M4 7 H20 M4 17 H20"),
    ("staff", "M3 6 H21 M3 9 H21 M3 12 H21 M3 15 H21 M3 18 H21"),
    ("gap", "M3 4 H21 M3 20 H21 M12 7 V17 M9 10 L12 7 L15 10 M9 14 L12 17 L15 14"),
    ("break", "M3 7 H20 V14 H8 M11 10 L7 14 L11 18"),
    ("page-break", "M5 3 H19 V9 M5 3 V9 M5 21 H19 V15 M5 21 V15 M2 12 H22"),
    ("lock", "M6 11 H18 V21 H6 Z M8 11 V5 H16 V11"),
    ("magnet", "M5 4 V12 L9 18 H15 L19 12 V4 H14 V12 L12 13 L10 12 V4 Z M5 8 H10 M14 8 H19"),
    ("style", "M4 20 L8 19 L20 7 L17 4 L5 16 Z M14 7 L17 10"),
    ("font", "M4 20 L11 4 H13 L20 20 M7 14 H17"),
    ("players", "O 8 8 3 O 16 8 3 M3 20 V15 H13 V20 M15 15 H21 V20"),
    ("player-add", "O 9 8 3.5 M3 20 V15 H15 V20 M19 5 V13 M15 9 H23"),
    ("part", "M4 3 H14 V16 H4 Z M10 16 V21 H20 V8 H14"),
    ("extract", "M4 4 H13 V20 H4 Z M10 12 H21 M17 8 L21 12 L17 16"),
    ("ossia", "M3 14 H21 M3 17 H21 M3 20 H21 M7 4 H17 M7 7 H17 M7 10 H17"),
    ("transpose", "M8 20 V5 M4 9 L8 5 L12 9 M16 4 V19 M12 15 L16 19 L20 15"),
    ("up", "M12 20 V5 M6 11 L12 5 L18 11"),
    ("down", "M12 4 V19 M6 13 L12 19 L18 13"),
    ("lyric", "M3 6 H21 M3 10 H21 M3 17 H8 M10 17 H12 M14 17 H21"),
    ("chord", "M9 4 L5 8 V15 L9 19 H13 M16 4 V10 M13 7 H19"),
    ("diagram", "M5 4 H19 V20 H5 Z M9.6 4 V20 M14.3 4 V20 M5 9.3 H19 M5 14.6 H19 O 9.6 12 1.4"),
    ("text", "M5 5 H19 V8 M5 5 V8 M12 5 V20 M9 20 H15"),
    ("boxed", "M3 4 H21 V20 H3 Z M8 17 L12 7 L16 17 M9.5 13.5 H14.5"),
    ("check", "M3 4 H21 V20 H3 Z M7 12 L11 16 L18 8"),
    ("history", "O 12 12 9 M12 6 V12 L16 15"),
    ("export", "M12 3 V14 M7 8 L12 3 L17 8 M4 14 V21 H20 V14"),
    ("import", "M12 14 V3 M7 9 L12 14 L17 9 M4 14 V21 H20 V14"),
    ("print", "M6 9 V3 H18 V9 M3 9 H21 V17 H18 M6 17 H3 V9 M6 14 H18 V21 H6 Z"),
    ("gear", "O 12 12 3.5 O 12 12 8 M12 2 V4 M12 20 V22 M2 12 H4 M20 12 H22"),
    ("keys", "M3 5 H21 V19 H3 Z M9 5 V19 M15 5 V19 M7 5 V12 H11 V5 M13 5 V12 H17 V5"),
    ("info", "O 12 12 9 M12 11 V17 M12 7 V8.5"),
    ("flip", "M12 3 V21 M9 7 L4 12 L9 17 M15 7 L20 12 L15 17"),
    ("hide", "M3 12 L8 7 H16 L21 12 L16 17 H8 Z M4 20 L20 4"),
    ("color", "M12 3 L19 12 V16 L15 20 H9 L5 16 V12 Z"),
    ("select", "M4 8 V4 H8 M16 4 H20 V8 M20 16 V20 H16 M8 20 H4 V16"),
    ("explode", "M12 12 L5 5 M5 9 V5 H9 M12 12 L19 5 M15 5 H19 V9 M12 12 V20"),
    ("reduce", "M4 4 L11 11 M11 7 V11 H7 M20 4 L13 11 M13 7 V11 H17 M12 13 V21"),
    ("mic", "M9 3 H15 V13 H9 Z M5 10 V16 H19 V10 M12 16 V21"),
    ("more", "F M4 10 H8 V14 H4 Z M10 10 H14 V14 H10 Z M16 10 H20 V14 H16 Z"),
    ("close", "M5 5 L19 19 M19 5 L5 19"),
    ("panels", "M3 4 H21 V20 H3 Z M9 4 V20 M9 13 H21"),
    ("tuplet", "M4 9 V5 H9 M15 5 H20 V9 M10.5 3 H13.5 V8 H10.5 M11 5.5 H13.5 O 6 19 2 O 12 19 2 O 18 19 2"),
    ("tie", "M3 9 L7 15 H17 L21 9"),
    ("double", "O 6 18 2.4 M8.4 18 V6 M12 12 H15 O 19 18 2.4"),
    ("halve", "O 5 18 2.4 M9 12 H12 O 16 18 2.4 M18.4 18 V6 L22 10"),
    ("retro", "M20 6 H4 M8 2 L4 6 L8 10 M20 12 V20 M15 15 V20 M10 18 V20"),
    ("invert", "M3 12 H21 M6 9 L10 4 L14 8 L18 3 M6 15 L10 20 L14 16 L18 21"),
    ("swap", "M4 8 H20 L16 4 M20 16 H4 L8 20"),
    ("float", "M3 5 H15 V9 M3 5 V19 H9 M12 12 H21 V20 H12 Z"),
    ("dock", "M3 5 H21 V19 H3 Z M9 5 V19 M18 12 H12 M14.5 9.5 L12 12 L14.5 14.5"),
    ("cancel", "O 12 12 8 M6.5 6.5 L17.5 17.5"),
    ("dots-2", "O 8 12 1.6 O 8 12 0.8 O 16 12 1.6 O 16 12 0.8"),
    ("dots-3", "O 5 12 1.6 O 5 12 0.8 O 12 12 1.6 O 12 12 0.8 O 19 12 1.6 O 19 12 0.8"),
    ("longa", "M5 9 V15 M5 9.5 H18 M5 14.5 H18 M18 9 V22"),
    ("slash", "M6 19 L18 5 M7 19 L19 5 M8 19 L20 5"),
    ("beams", "O 5 19 2 O 17 19 2 M7 19 V5 M19 19 V5 M7 5 H19 M7 6 H19 M7 9.5 H19 M7 10.5 H19"),
    ("beam-start", "O 8 19 2.2 M10.2 19 V5 M10.2 5 H22 M10.2 6 H22 M10.2 7 H22"),
    ("beam-mid", "O 10 19 2.2 M12.2 19 V5 M2 5 H22 M2 6 H22 M2 7 H22"),
    ("beam-end", "O 12 19 2.2 M14.2 19 V5 M2 5 H14.2 M2 6 H14.2 M2 7 H14.2"),
    ("beam-sub", "M4 20 V4 M9 20 V4 M15 20 V4 M20 20 V4 M4 4 H20 M4 5 H20 M4 9 H9 M4 10 H9 M15 9 H20 M15 10 H20"),
    ("beam-rest", "M3 5 H21 M3 6 H21 M3 7 H21 M3 5 V20 M21 5 V20 M10 11 L14 14 L10 17 L13 20"),
    ("feather-in", "M4 20 V9 M20 20 V4 M4 9 L20 4 M4 9 H20 M4 9 L20 14"),
    ("feather-out", "M4 20 V4 M20 20 V9 M20 9 L4 4 M20 9 H4 M20 9 L4 14"),
    ("trem-two", "O 5 19 2.2 O 17 19 2.2 M7.2 19 V5 M19.2 19 V5 M9.5 7 H17 M9.5 10.5 H17 M9.5 14 H17"),
    ("scoop", "O 18 9 2.6 M4 20 L6 15 L10 11 L14 9.5"),
    ("plop", "O 18 15 2.6 M4 4 L6 9 L10 13 L14 14.5"),
    ("fall", "O 6 9 2.6 M10 9.5 L14 11 L18 15 L20 20"),
    ("doit", "O 6 15 2.6 M10 14.5 L14 13 L18 9 L20 4"),
    ("paren-head", "O 12 12 2.8 O 12 12 1.4 M6 5 L4 9 V15 L6 19 M18 5 L20 9 V15 L18 19"),
    ("pitch-tool", "O 12 12 2.8 M12 7 V2 M9 5 L12 2 L15 5 M12 17 V22 M9 19 L12 22 L15 19"),
    ("chord-tool", "O 9 17 2.8 O 9 10 2.8 M11.8 17 V3 M17 9 V15 M14 12 H20"),
    ("page-first", "M12 6 L6 12 L12 18 M19 6 L13 12 L19 18"),
    ("page-next", "M9 5 L16 12 L9 19"),
    ("clear", "M4 6 H20 M9 6 V3 H15 V6 M6 6 L7 21 H17 L18 6 M10 10 V17 M14 10 V17"),
];
fn icon_pixels(name: &str, px: u32) -> Option<tiny_skia::Pixmap> {
    use tiny_skia::*;
    let src = ICONS.iter().find(|i| i.0 == name)?.1;
    let (fill, src) = src.strip_prefix("F ").map_or((false, src), |s| (true, s));
    let mut b = PathBuilder::new();
    let mut it = src.split_whitespace().peekable();
    let (mut x, mut y) = (0.0f32, 0.0f32);
    let mut op = "M";
    while let Some(tok) = it.next() {
        let (o, rest) = tok.split_at(tok.find(|c: char| !c.is_ascii_uppercase()).unwrap_or(tok.len()));
        let mut num = if rest.is_empty() { None } else { rest.parse::<f32>().ok() };
        if !o.is_empty() {
            op = o;
        }
        let mut n = |it: &mut std::iter::Peekable<std::str::SplitWhitespace>| num.take().or_else(|| it.next().and_then(|t| t.parse().ok())).unwrap_or(0.0);
        match op {
            "M" => {
                x = n(&mut it);
                y = n(&mut it);
                b.move_to(x, y);
            }
            "L" => {
                x = n(&mut it);
                y = n(&mut it);
                b.line_to(x, y);
            }
            "H" => {
                x = n(&mut it);
                b.line_to(x, y);
            }
            "V" => {
                y = n(&mut it);
                b.line_to(x, y);
            }
            "O" => {
                let (cx, cy, r) = (n(&mut it), n(&mut it), n(&mut it));
                b.push_circle(cx, cy, r);
            }
            _ => b.close(),
        }
    }
    let path = b.finish()?;
    let mut pm = Pixmap::new(px, px)?;
    let mut p = Paint { anti_alias: true, ..Default::default() };
    p.set_color_rgba8(255, 255, 255, 255);
    let k = px as f32 / 24.0;
    if fill {
        pm.fill_path(&path, &p, FillRule::Winding, Transform::from_scale(k, k), None);
    } else {
        let st = Stroke { width: 1.7, line_cap: LineCap::Square, line_join: LineJoin::Miter, ..Default::default() };
        pm.stroke_path(&path, &p, &st, Transform::from_scale(k, k), None);
    }
    Some(pm)
}
/// A music symbol fitted into a square.
fn glyph_pixels(c: char, px: u32) -> Option<tiny_skia::Pixmap> {
    use tiny_skia::*;
    let g = glyph(Font::Music, c);
    let path = g.skia.as_ref()?;
    let (w, h) = (g.bb[2] - g.bb[0], g.bb[3] - g.bb[1]);
    // Small marks shouldn't be blown up as large as a clef.
    let k = (px as f32 * 0.92 / w.max(h).max(0.42)).min(px as f32 * 2.4);
    let (ox, oy) = (px as f32 / 2.0 - (g.bb[0] + w / 2.0) * k, px as f32 / 2.0 - (g.bb[1] + h / 2.0) * k);
    let mut pm = Pixmap::new(px, px)?;
    let mut p = Paint { anti_alias: true, ..Default::default() };
    p.set_color_rgba8(255, 255, 255, 255);
    pm.fill_path(path, &p, FillRule::Winding, Transform::from_row(k, 0.0, 0.0, k, ox, oy), None);
    Some(pm)
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Icon {
    None,
    /// From the line set above.
    Line(&'static str),
    /// From the music font.
    Music(char),
    /// A short word or number.
    Word(&'static str),
}

pub fn to_image(pm: &tiny_skia::Pixmap) -> ColorImage {
    ColorImage::from_rgba_premultiplied([pm.width() as usize, pm.height() as usize], pm.data())
}
pub fn paint_icon(ui: &Ui, icon: Icon, rect: Rect, color: Color32) {
    if let Icon::Word(w) = icon {
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, w, bold(rect.height() * 0.82), color);
        return;
    }
    if icon == Icon::None {
        return;
    }
    let px = (rect.width() * ui.ctx().pixels_per_point()).round().max(8.0) as u32;
    let id = Id::new("icons");
    let tex = ui.ctx().data(|d| d.get_temp::<Arc<HashMap<(Icon, u32), TextureHandle>>>(id)).and_then(|m| m.get(&(icon, px)).cloned());
    let tex = tex.or_else(|| {
        let pm = match icon {
            Icon::Line(n) => icon_pixels(n, px),
            Icon::Music(c) => glyph_pixels(c, px),
            _ => None,
        }?;
        let t = ui.ctx().load_texture(format!("{icon:?}"), to_image(&pm), TextureOptions::LINEAR);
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
/// The mark in the interface, coloured for the theme.
pub fn paint_wolf(ui: &Ui, rect: Rect, left: Color32, right: Color32) {
    let px = (rect.width() * ui.ctx().pixels_per_point()).round().max(8.0) as u32;
    let id = Id::new(("wolf", px, left, right));
    let tex = ui.ctx().data(|d| d.get_temp::<TextureHandle>(id)).unwrap_or_else(|| {
        let t = ui.ctx().load_texture("wolf", to_image(&wolf(px, left, right, None)), TextureOptions::LINEAR);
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
    let word = if let Icon::Word(w) = k.icon { ui.painter().layout_no_wrap(w.into(), bold(isz * 0.82), t.text).size().x } else { isz };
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
