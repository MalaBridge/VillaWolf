//! The window of symbols: the everyday ones, those of new music, and the user's own.

use crate::app::*;
use crate::art;
use crate::commands::{self, keys_of};
use crate::draw::{raster, Elem, Item, Paint, Font, Ink, Shape as Drawn};
use crate::look::{self, bold, narrow, Icon, Theme};
use crate::model::*;
use crate::signs::{self, GROUPS};
use crate::sketch::Sketch;
use eframe::egui::{self, *};
use std::sync::Arc;

const EVERYDAY: &str = "Everyday";
const OWN: &str = "Your own";
const USUAL: [&str; 23] = ["art.10", "art.11", "art.12", "art.13", "art.14", "art.5", "art.15", "art.16", "art.6", "art.7", "art.8", "art.9", "art.17", "mark.arpeggio", "mark.arpup", "mark.arpdown", "trem.1", "trem.2", "trem.3", "trem.6", "jump.0", "jump.1", "rep.simile"];

/// What the notes under a symbol may sound like, for Lobo Sounds.
pub const SOUNDS: [(&str, &str); 29] = [
    ("", "As written"),
    ("tremolo", "Tremolo"),
    ("sul pont.", "Near the bridge"),
    ("sul tasto", "Over the fingerboard"),
    ("flautando", "Flautando"),
    ("pizz.", "Pizzicato"),
    ("col legno", "Wood of the bow"),
    ("flutter", "Flutter-tongue"),
    ("con sord.", "Muted"),
    ("stopped", "Stopped or closed"),
    ("senza vibr.", "Without vibrato"),
    ("molto vibr.", "Wide vibrato"),
    ("secco", "Short"),
    // Only Loba Cero has these.
    ("air", "Air (Loba Cero)"),
    ("air and tone", "Half air, half note (Loba Cero)"),
    ("breathe in", "Breathe in (Loba Cero)"),
    ("multiphonic", "Multiphonic (Loba Cero)"),
    ("sing", "Sing and play (Loba Cero)"),
    ("growl", "Growl (Loba Cero)"),
    ("teeth on reed", "As high as it goes (Loba Cero)"),
    ("slap tongue", "Slap tongue (Loba Cero)"),
    ("tongue ram", "Tongue ram (Loba Cero)"),
    ("key clicks", "Keys or valves (Loba Cero)"),
    ("kiss", "Kiss the reed (Loba Cero)"),
    ("hand on the strings", "Piano: hand on the strings (Loba Cero)"),
    ("sweep the strings", "Piano: sweep the strings (Loba Cero)"),
    ("frame", "Piano: strike the frame (Loba Cero)"),
    ("e-bow", "E-bow (Loba Cero)"),
    ("scrape", "Scrape the strings (Loba Cero)"),
];

#[derive(Default)]
pub struct Shelf {
    group: Option<&'static str>,
    own: Option<Vec<(String, Arc<str>)>>,
    /// A symbol about to be removed from the collection.
    doomed: Option<String>,
    problem: String,
    asked: bool,
    pub sketch: Sketch,
    pub fingers: crate::fingers::Fingers,
}

/// The outlines of a symbol, for a staff space of `sp`, with its top left corner at the origin.
pub fn outlines(x: &Sym, sp: f32, e: Option<Elem>) -> (Vec<Item>, [f32; 2]) {
    if let Some(svg) = &x.svg {
        let Some(a) = art::art(svg) else { return (vec![], [0.0; 2]) };
        let items = a.parts.iter().map(|p| {
            let mut it = Item::new(Drawn::Art { part: p.clone(), size: sp, x: 0.0, y: 0.0 }, e);
            it.ink = match p.tint {
                art::Tint::Ink => Ink::Ink,
                art::Tint::Paper => Ink::Paper,
                art::Tint::Rgb(c) => Ink::Rgb(c),
            };
            it
        }).collect();
        return (items, [a.w * sp, a.h * sp]);
    }
    let Some(s) = signs::sign(&x.id) else {
        // From a newer version of the app: its name keeps the place.
        let it = Item::new(Drawn::Text { font: Font::Sans, s: x.id.clone(), size: 1.6 * sp, x: 0.0, y: 1.6 * sp }, e);
        let b = it.bb;
        return (vec![it], [b[2], b[3]]);
    };
    let mut it = Item::new(Drawn::Glyph { c: s.c, size: 4.0 * sp, x: 0.0, y: 0.0 }, e);
    let b = it.bb;
    it.shift(-b[0], -b[1]);
    (vec![it], [b[2] - b[0], b[3] - b[1]])
}

/// Paint a symbol in the middle of a place, as large as fits but not out of proportion.
fn paint(ui: &Ui, x: &Sym, r: Rect, color: Color32) {
    paint_up_to(ui, x, r, color, 10.0);
}
/// `most` is the largest staff space it may have.
pub fn paint_up_to(ui: &Ui, x: &Sym, r: Rect, color: Color32, most: f32) {
    let (_, [w, h]) = outlines(x, 1.0, None);
    if w.max(h) <= 0.0 {
        return;
    }
    let sp = (r.width() / w).min(r.height() / h).min(most);
    let k = ui.ctx().pixels_per_point();
    let (pw, ph) = ((w * sp * k).ceil() as u32 + 2, (h * sp * k).ceil() as u32 + 2);
    // The name and the outline together, as somebody may give a new drawing an old name.
    let id = egui::Id::new(("symbol", &x.id, x.svg.as_ref(), pw, ph, color));
    let tex = ui.ctx().data(|d| d.get_temp::<TextureHandle>(id)).unwrap_or_else(|| {
        let (items, _) = outlines(x, sp, None);
        let c = [color.r(), color.g(), color.b()];
        let pm = raster(&items, k, -1.0, -1.0, pw, ph, &Paint { ink: c, paper: None, mark: &|_| None });
        let px = pm.data().chunks_exact(4).map(|p| Color32::from_rgba_premultiplied(p[0], p[1], p[2], p[3])).collect();
        let t = ui.ctx().load_texture("symbol", ColorImage { size: [pw as usize, ph as usize], pixels: px }, TextureOptions::LINEAR);
        ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
        t
    });
    let size = vec2(pw as f32, ph as f32) / k;
    ui.painter().image(tex.id(), Rect::from_center_size(r.center(), size), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
}

enum Pick {
    Run(&'static str),
    Place(Sym),
}
enum Face {
    Run(&'static str, Icon),
    Sym(Sym),
}
/// One button of the gallery.
fn tile(ui: &mut Ui, t: &Theme, w: f32, face: &Face, name: &str, tip: &str) -> Response {
    let (area, resp) = ui.allocate_exact_size(vec2(w, 46.0), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, name));
    if ui.is_rect_visible(area) {
        ui.painter().rect_filled(area, 0.0, if resp.hovered() { t.hover } else { t.raised });
        let at = Rect::from_center_size(pos2(area.left() + 27.0, area.center().y), vec2(40.0, 36.0));
        match face {
            // Signs written as words already say it all.
            Face::Run(_, Icon::Word(_)) => {}
            Face::Run(_, i) => look::paint_icon(ui, *i, Rect::from_center_size(at.center(), Vec2::splat(24.0)), t.text),
            Face::Sym(s) => paint(ui, s, at, t.text),
        }
        let g = ui.painter().layout(name.into(), narrow(14.0), t.text, w - 62.0);
        ui.painter_at(area).galley(pos2(area.left() + 54.0, area.center().y - g.size().y / 2.0), g, t.text);
        if resp.has_focus() {
            ui.painter().rect_stroke(area, 0.0, Stroke::new(2.0_f32, t.red), StrokeKind::Inside);
        }
    }
    resp.on_hover_text(tip)
}

/// Draw the window; true closes it.
pub fn window(ui: &mut Ui, app: &mut App, t: &Theme, shelf: &mut Shelf, query: &mut String) -> bool {
    if shelf.own.is_none() {
        shelf.own = Some(art::kept());
    }
    let mut pick: Option<Pick> = None;
    let r = ui.add(TextEdit::singleline(query).hint_text("Find a symbol: bow pressure, whisper, superball…").desired_width(f32::INFINITY));
    r.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, "Find a symbol"));
    if !std::mem::replace(&mut shelf.asked, true) {
        r.request_focus();
    }
    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    ui.add_space(6.0);
    let words: Vec<String> = query.to_lowercase().split_whitespace().map(String::from).collect();
    let fits = |text: &str| { let l = text.to_lowercase(); words.iter().all(|w| l.contains(w.as_str())) };
    let group = shelf.group.unwrap_or(EVERYDAY);
    let all = !words.is_empty();
    let high = (ui.ctx().screen_rect().height() - 250.0).clamp(160.0, 430.0);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(138.0);
            ScrollArea::vertical().id_salt("symbol-groups").max_height(high).show(ui, |ui| {
                for g in [EVERYDAY, OWN].into_iter().chain(GROUPS.iter().map(|g| g.0)) {
                    if ui.add(SelectableLabel::new(!all && g == group, RichText::new(g).font(narrow(15.0)))).clicked() {
                        shelf.group = Some(g);
                        query.clear();
                    }
                }
            });
        });
        ui.vertical(|ui| {
            let w = (ui.available_width() - 24.0) / 3.0;
            if !all && group == OWN {
                own_tools(ui, app, t, shelf);
            }
            let mut n = 0;
            ScrollArea::vertical().id_salt("symbols").max_height(high).auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                let mut show = |ui: &mut Ui, title: &str, list: Vec<(Face, String, String)>, pick: &mut Option<Pick>| {
                    if list.is_empty() {
                        return;
                    }
                    if all {
                        look::caption(ui, t, title);
                    }
                    for row in list.chunks(3) {
                        ui.horizontal(|ui| {
                            for (f, name, tip) in row {
                                let r = tile(ui, t, w, f, name, tip);
                                // Enter in the search line takes the first one found.
                                if r.clicked() || enter && all && n == 0 {
                                    *pick = Some(match f {
                                        Face::Run(id, _) => Pick::Run(id),
                                        Face::Sym(s) => Pick::Place(s.clone()),
                                    });
                                }
                                n += 1;
                                if title == OWN {
                                    r.context_menu(|ui| {
                                        if ui.button("Remove from your symbols").clicked() {
                                            shelf.doomed = Some(name.clone());
                                            ui.close_menu();
                                        }
                                    });
                                }
                            }
                        });
                    }
                };
                if all || group == EVERYDAY {
                    let v = USUAL.iter().filter_map(|id| commands::get(id)).filter(|c| fits(&format!("{} {}", c.name, c.words))).map(|c| {
                        let key = keys_of(&app.prefs, c).join(" or ");
                        (Face::Run(c.id, c.icon), c.name.to_string(), if key.is_empty() { c.name.to_string() } else { format!("{}   [{key}]", c.name) })
                    }).collect();
                    show(ui, EVERYDAY, v, &mut pick);
                }
                if all || group == OWN {
                    let v = shelf.own.iter().flatten().filter(|o| fits(&o.0)).map(|(n, svg)| (Face::Sym(Sym { id: n.clone(), svg: Some(svg.clone()), stand: if crate::fingers::Chart::of(svg).is_some() { Stand::Below } else { Stand::Above }, ..Default::default() }), n.clone(), format!("{n}. Right-click to remove it."))).collect();
                    show(ui, OWN, v, &mut pick);
                }
                for (g, list) in GROUPS {
                    if all || group == *g {
                        let v = list.iter().filter(|s| fits(&format!("{} {} {g}", s.name, s.words))).map(|s| (Face::Sym(Sym { id: s.id.into(), stand: s.stand, ..Default::default() }), s.name.to_string(), s.name.to_string())).collect();
                        show(ui, g, v, &mut pick);
                    }
                }
                if n == 0 && all {
                    ui.label(RichText::new("Nothing has that name. Try one plain word, such as bow, air, click or arrow.").color(t.dim));
                }
            });
        });
    });
    match pick {
        Some(Pick::Run(id)) => {
            app.dialog = None;
            app.run(id);
        }
        Some(Pick::Place(s)) => {
            app.dialog = None;
            app.add_symbol(s);
        }
        None => {}
    }
    false
}
fn own_tools(ui: &mut Ui, app: &mut App, t: &Theme, shelf: &mut Shelf) {
    ui.horizontal(|ui| {
        if ui.button(RichText::new("Add SVG files…").font(bold(14.0))).clicked() {
            if let Some(v) = rfd::FileDialog::new().add_filter("SVG", &["svg"]).pick_files() {
                shelf.bring(app, &v);
            }
        }
        if ui.button(RichText::new("Draw one…").font(bold(14.0))).clicked() {
            shelf.sketch = Sketch::default();
            app.dialog = Some(Dialog::Sketch);
        }
    });
    if let Some(n) = shelf.doomed.clone() {
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("Remove “{n}” from your symbols? Scores that use it keep it."));
            if ui.button("Remove").clicked() {
                shelf.problem = art::forget(&n).err().unwrap_or_default();
                (shelf.own, shelf.doomed) = (None, None);
            }
            if ui.button("Keep").clicked() {
                shelf.doomed = None;
            }
        });
    }
    if !shelf.problem.is_empty() {
        ui.add(Label::new(RichText::new(&shelf.problem).color(t.red)).wrap());
    }
    if shelf.own.as_ref().is_some_and(|o| o.is_empty()) {
        ui.add(Label::new(RichText::new("Your symbols stay here for every score. A score also carries the ones it uses, so others see them too.").color(t.dim)).wrap());
    }
    ui.add_space(4.0);
}
impl Shelf {
    /// Take SVG files into the collection.
    pub fn bring(&mut self, app: &mut App, files: &[std::path::PathBuf]) {
        self.problem.clear();
        let mut lost: Vec<&str> = vec![];
        let mut names = vec![];
        for p in files {
            let name = p.file_stem().and_then(|n| n.to_str()).unwrap_or("Symbol").to_string();
            let done = std::fs::read_to_string(p).map_err(|e| format!("it couldn't be read ({e})")).and_then(|s| art::import(&s)).and_then(|(svg, l)| Ok((art::keep(&name, &svg)?, l)));
            match done {
                Ok((n, l)) => {
                    names.push(n);
                    lost.extend(l);
                }
                Err(e) => self.problem += &format!("{name}: {e} "),
            }
        }
        lost.sort();
        lost.dedup();
        if !lost.is_empty() {
            self.problem += &format!("Simplified or left out: {}.", lost.join(", "));
        }
        if !names.is_empty() {
            app.say(&format!("Added {}", names.join(", ")));
        }
        (self.own, self.group) = (None, Some(OWN));
    }
    /// The window opens again: look at the collection afresh and wait for typing.
    pub fn reopen(&mut self) {
        (self.own, self.asked, self.doomed) = (None, false, None);
        self.fingers.open = false;
        self.problem.clear();
    }
}

impl App {
    /// Put a symbol on everything selected: on every note, or once in every bar where a passage of
    /// whole bars gets a chart, a drawing or a sign that holds for a while.
    pub fn add_symbol(&mut self, x: Sym) {
        if self.need_anchor().is_none() {
            return;
        }
        let whole = matches!(&self.sel, Sel::Range(r) if r.a.1 == 0 && (r.b.1 == 0 || r.b.1 >= self.s().bar_len(r.b.0.min(self.s().bars.len() - 1))));
        let at = self.places(if x.svg.is_some() { whole } else { signs::once(&x.id) });
        let name = x.name().to_lowercase();
        let marks: Vec<_> = at.into_iter().map(|(st, bar, tick)| (st, bar, Mark { id: new_id(), tick, kind: MarkKind::Symbol(x.clone()), dx: 0.0, dy: 0.0, look: Default::default() })).collect();
        let now = marks.iter().map(|(staff, bar, m)| Elem::Mark { staff: *staff, bar: *bar, id: m.id }).collect();
        self.edit(&format!("Add {name}"), |s| marks.into_iter().for_each(|(st, bar, m)| crate::act::put_mark(s, st, bar, m)));
        if self.caret.is_none() {
            self.select(Sel::Items(now));
        }
    }
    /// Change the selected symbols.
    pub fn change_symbols(&mut self, label: &str, f: impl Fn(&mut Sym, &mut Look)) {
        let Sel::Items(v) = self.sel.clone() else { return };
        self.edit_smooth(label, |s| {
            for e in v {
                if let Elem::Mark { staff, bar, id } = e {
                    for m in s.cell_mut(staff, bar).marks.iter_mut().filter(|m| m.id == id) {
                        if let MarkKind::Symbol(x) = &mut m.kind {
                            f(x, &mut m.look);
                        }
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn score() -> App {
        let mut s = crate::edit::blank("New", "", &["violin"], 3, TimeSig::new(4, 4), 0, 60.0);
        crate::sample::put_bars(&mut s, 0, 0, 0, "c5:q d5:q e5:q f5:q | c4+g4:h g4+b4:q r:q | c5:q r:h r:q");
        let mut a = App::new(Prefs::default(), true);
        a.open_score(s, None, true);
        a
    }
    fn note(a: &App, bar: usize, i: usize) -> Elem {
        Elem::Note { staff: 0, bar, voice: 0, ev: a.s().cell(0, bar).voices[0][i].id, n: 0 }
    }
    const DROP: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 20\"><path d=\"M0 0L10 0L5 20Z\" fill=\"#c00\"/></svg>";

    #[test]
    fn symbols_are_placed_kept_and_exported() {
        let mut a = score();
        a.select(Sel::Items(vec![note(&a, 0, 0), note(&a, 0, 2)]));
        a.add_symbol(Sym { id: "stringsBowBehindBridge".into(), ..Default::default() });
        assert_eq!(a.s().cell(0, 0).marks.iter().map(|m| m.tick).collect::<Vec<_>>(), [0, 2 * Q]);
        a.change_symbols("Size", |_, l| l.size = Some(2.0));
        assert!(a.s().cell(0, 0).marks.iter().all(|m| m.look.size == Some(2.0)));
        let (svg, _) = art::import(DROP).unwrap();
        a.select(Sel::Items(vec![note(&a, 0, 0)]));
        a.add_symbol(Sym { id: "Drop".into(), svg: Some(svg), stand: Stand::Below, ..Default::default() });
        // A second symbol doesn't push the first one out.
        assert_eq!(a.s().cell(0, 0).marks.len(), 3);
        let back = crate::files::from_text(&crate::files::to_text(a.s())).unwrap();
        assert_eq!(back.cell(0, 0).marks, a.s().cell(0, 0).marks);
        a.ensure_layout();
        let pages = crate::files::svg(&a.layout.pages[0]);
        assert!(pages.contains("#cc0000"), "the drawing is on the page in its own colour");
        let (xml, lost) = crate::musicxml::export(a.s());
        assert!(lost.iter().any(|l| l.contains("own symbols")));
        let read = crate::musicxml::import(xml.as_bytes()).unwrap().0;
        let names: Vec<String> = read.cell(0, 0).marks.iter().filter_map(|m| if let MarkKind::Symbol(x) = &m.kind { Some(x.id.clone()) } else { None }).collect();
        assert_eq!(names, ["stringsBowBehindBridge", "stringsBowBehindBridge"]);
        a.undo();
        assert_eq!(a.s().cell(0, 0).marks.len(), 2);
    }
    #[test]
    fn noteheads_and_lines_reach_musicxml() {
        let mut a = score();
        for h in [Head::TriangleDown, Head::Square, Head::Plus, Head::Moon, Head::Circled, Head::ArrowUp, Head::ArrowDown, Head::Cluster, Head::Cross] {
            a.edit("h", |s| s.cell_mut(0, 0).voices[0][0].notes[0].head = h);
            let (xml, _) = crate::musicxml::export(a.s());
            assert_eq!(crate::musicxml::import(xml.as_bytes()).unwrap().0.cell(0, 0).voices[0][0].notes[0].head, h);
        }
        a.select(Sel::Items(vec![note(&a, 0, 0), note(&a, 0, 2)]));
        a.run("span.18");
        a.select(Sel::Items(vec![note(&a, 1, 0)]));
        a.run("span.20");
        let (xml, _) = crate::musicxml::export(a.s());
        let back = crate::musicxml::import(xml.as_bytes()).unwrap().0;
        let lines: Vec<_> = back.spans.iter().map(|x| (x.kind, x.b0, x.text.as_str())).collect();
        assert_eq!(lines, [(SpanKind::Change, 0, "ord.|sul pont."), (SpanKind::Wave, 1, "")]);
    }
    #[test]
    fn clusters_and_held_lines_sound() {
        let mut a = score();
        a.select(Sel::Items(vec![note(&a, 1, 0)]));
        a.edit("c", |s| s.cell_mut(0, 1).voices[0].iter_mut().take(2).flat_map(|e| &mut e.notes).for_each(|n| n.head = Head::ClusterWhite));
        let keys = |a: &App, lobo: bool| { let p = crate::perform::perform_as(a.s(), lobo); let mut v: Vec<u8> = p.hits.iter().filter(|h| (h.at - 4.0).abs() < 0.1).map(|h| h.key).collect(); v.sort(); v };
        assert_eq!(keys(&a, false), [60, 62, 64, 65, 67]);
        a.edit("c", |s| s.cell_mut(0, 1).voices[0][0].notes.iter_mut().for_each(|n| n.head = Head::Cluster));
        assert_eq!(keys(&a, true), (60..=67).collect::<Vec<u8>>());
        // A band takes the lowest note to the lowest and the highest to the highest.
        a.run("span.23");
        assert_eq!(a.s().spans.last().map(|x| x.kind), Some(SpanKind::Band));
        let p = crate::perform::perform_as(a.s(), true);
        let goes = |k: u8| p.hits.iter().find(|h| h.key == k && (h.at - 4.0).abs() < 0.1).unwrap().curve.last().unwrap().1;
        assert!((goes(60) - 7.0).abs() < 0.01 && (goes(67) - 4.0).abs() < 0.01, "{} {}", goes(60), goes(67));
        // The line makes a quarter note last through the rest after it.
        a.select(Sel::Items(vec![note(&a, 2, 0)]));
        let dur = |a: &App| crate::perform::perform_as(a.s(), false).hits.iter().find(|h| (h.at - 8.0).abs() < 0.1).unwrap().dur;
        let short = dur(&a);
        a.run("span.20");
        assert!(short < 1.1 && dur(&a) > 3.8, "{short} {}", dur(&a));
    }
    #[test]
    fn symbols_change_the_sound_of_their_note() {
        use crate::lobo::read::{Place, Way};
        let mut a = score();
        a.select(Sel::Items(vec![note(&a, 0, 1)]));
        a.add_symbol(Sym { id: "stringsBowOnBridge".into(), ..Default::default() });
        let p = crate::perform::perform_as(a.s(), true);
        assert_eq!(p.hits[..4].iter().map(|h| h.manner.place).collect::<Vec<_>>(), [Place::Ord, Place::Bridge, Place::Ord, Place::Ord]);
        a.change_symbols("s", |x, _| x.sounds = "pizz.".into());
        let p = crate::perform::perform_as(a.s(), true);
        assert_eq!(p.hits[..4].iter().map(|h| h.manner.way == Way::Pizz).collect::<Vec<_>>(), [false, true, false, false]);
        // Repeated strokes for the sign of a fast tremolo.
        a.change_symbols("s", |x, _| (x.id, x.sounds) = ("pendereckiTremolo".into(), String::new()));
        assert!(crate::perform::perform_as(a.s(), true).hits.iter().filter(|h| (1.0..1.99).contains(&h.at)).count() > 4);
        // An arrow reaches the new way of playing at its end, and that stays.
        a.run("edit.delete");
        a.select(Sel::Range(Range { s0: 0, s1: 0, a: (0, 0), b: (0, 4 * Q) }));
        a.run("span.18");
        let p = crate::perform::perform_as(a.s(), true);
        assert_eq!(p.hits[..5].iter().map(|h| h.manner.place == Place::Bridge).collect::<Vec<_>>(), [false, false, false, true, true]);
    }
    /// What is placed lands on the whole selection, and one undo takes it back.
    #[test]
    fn everything_selected_gets_it() {
        let mut s = crate::edit::blank("New", "", &["violin", "cello"], 4, TimeSig::new(4, 4), 0, 60.0);
        for st in 0..2 {
            crate::sample::put_bars(&mut s, st, 0, 0, "c4:q d4:q e4:h | r:h c4:h | r:w | d4:w");
        }
        // A tie into the last note of the first bar: it isn't struck again.
        let v = &mut s.cell_mut(0, 0).voices[0];
        v[2].notes[0].pitch = v[1].notes[0].pitch;
        v[1].notes[0].tie = true;
        let mut a = App::new(Prefs::default(), true);
        a.open_score(s, None, true);
        let all = || Sel::Range(crate::app::Range { s0: 0, s1: 1, a: (0, 0), b: (3, 4 * Q) });
        let sign = |id: &str| Sym { id: id.into(), ..Default::default() };
        let at = |a: &App| -> Vec<(usize, usize, Tick)> {
            let mut v = vec![];
            for st in 0..2 {
                for b in 0..4 {
                    v.extend(a.s().cell(st, b).marks.iter().map(|m| (st, b, m.tick)));
                }
            }
            v
        };
        let bars = vec![(0, 0, 0), (0, 1, 2 * Q), (0, 3, 0), (1, 0, 0), (1, 1, 2 * Q), (1, 3, 0)];
        let mut go = |sel: Sel, f: &dyn Fn(&mut App), want: Vec<(usize, usize, Tick)>| {
            a.select(sel);
            f(&mut a);
            assert_eq!(at(&a), want);
            a.undo();
            assert_eq!(at(&a), []);
        };
        let notes = vec![(0, 0, 0), (0, 0, Q), (0, 1, 2 * Q), (0, 3, 0), (1, 0, 0), (1, 0, Q), (1, 0, 2 * Q), (1, 1, 2 * Q), (1, 3, 0)];
        go(all(), &|a| a.add_symbol(sign("stringsBowOnBridge")), notes);
        go(all(), &|a| a.add_symbol(sign("stringsMuteOn")), bars.clone());
        go(all(), &|a| a.add_symbol(Sym { svg: Some(art::import(DROP).unwrap().0), ..sign("Drop") }), bars.clone());
        let words = |w: &'static str| move |a: &mut App| {
            a.start_typing(crate::app::Words::Text(crate::model::TextStyle::Technique));
            a.typing.as_mut().unwrap().text = w.into();
            a.commit_typing(None);
        };
        go(all(), &words("sul pont."), bars);
        go(all(), &words("ord."), vec![(0, 0, 0), (1, 0, 0)]);
        // Part of a bar is a choice of notes; empty bars count when there is nothing else.
        let some = Sel::Range(crate::app::Range { s0: 1, s1: 1, a: (0, Q), b: (0, 4 * Q) });
        go(some, &|a| a.add_symbol(Sym { svg: Some(art::import(DROP).unwrap().0), ..sign("Drop") }), vec![(1, 0, Q), (1, 0, 2 * Q)]);
        go(Sel::Range(crate::app::Range { s0: 0, s1: 1, a: (2, 0), b: (2, 4 * Q) }), &|a| a.add_symbol(sign("stringsBowOnBridge")), vec![(0, 2, 0), (1, 2, 0)]);
        // A second symbol goes where the first ones are.
        a.select(all());
        a.add_symbol(sign("stringsMuteOn"));
        a.add_symbol(sign("stringsMuteOff"));
        assert_eq!(at(&a).len(), 12);
        // Slides run from note to note, and stop at a rest.
        a.select(Sel::Range(crate::app::Range { s0: 1, s1: 1, a: (0, 0), b: (3, 4 * Q) }));
        a.run("span.9");
        assert_eq!(a.s().spans.iter().map(|x| (x.b0, x.t0, x.b1, x.t1)).collect::<Vec<_>>(), [(0, 0, 0, Q), (0, Q, 0, 2 * Q)]);
    }
    /// Typing finds a symbol, and Enter takes it.
    #[test]
    fn the_window_works_from_the_keyboard() {
        let mut a = score();
        a.select(Sel::Items(vec![note(&a, 0, 1)]));
        let mut f = crate::dialogs::Form::default();
        let ctx = Context::default();
        look::install_fonts(&ctx);
        let mut frame = |a: &mut App, events: Vec<egui::Event>| {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 700.0))), events, ..Default::default() };
            let _ = ctx.run(raw, |ctx| crate::dialogs::show(ctx, a, &mut f, &Theme::NIGHT));
        };
        a.run("pick.symbol");
        (0..3).for_each(|_| frame(&mut a, vec![]));
        frame(&mut a, vec![egui::Event::Text("superball".into())]);
        frame(&mut a, vec![egui::Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }]);
        assert!(a.dialog.is_none());
        assert!(matches!(&a.s().cell(0, 0).marks[..], [Mark { tick: Q, kind: MarkKind::Symbol(x), .. }] if x.id == "pictBeaterSuperballUp"));
    }
    #[test]
    fn every_sign_is_in_the_music_font() {
        let mut ids = std::collections::HashSet::new();
        for s in GROUPS.iter().flat_map(|g| g.1) {
            assert!(ids.insert(s.id), "{} is there twice", s.id);
            let (v, [w, h]) = outlines(&Sym { id: s.id.into(), ..Default::default() }, 1.0, None);
            assert!(w > 0.05 && h > 0.05 && !crate::draw::glyph(Font::Music, s.c).path.is_empty(), "{} is empty", s.id);
            assert!(v[0].bb[0].abs() < 1e-3 && v[0].bb[1].abs() < 1e-3);
        }
    }
}
