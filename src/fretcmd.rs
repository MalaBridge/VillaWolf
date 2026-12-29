//! The commands of the fretted instruments: what they do to a note or chord, and the window where
//! bends and the whammy bar are drawn.

use crate::draw::Elem;
use crate::app::{App, Sel};
use crate::look::{chip, narrow, Chip, Icon, Theme};
use crate::model::{Event, TextStyle};
use crate::model::*;
use eframe::egui::*;

/// Words the player reads, by command.
pub const WORDS: [(&str, &str); 9] = [
    ("gtr.say.pont", "sul pont."),
    ("gtr.say.tasto", "sul tasto"),
    ("gtr.say.flaut", "flautando"),
    ("gtr.say.pizz", "pizz."),
    ("gtr.say.tambora", "tambora"),
    ("gtr.say.tamburo", "tamburo"),
    ("gtr.say.secco", "secco"),
    ("gtr.say.gliss", "gliss."),
    ("gtr.say.ord", "ord."),
];

fn last(id: &str) -> f32 {
    id.rsplit('.').next().and_then(|t| t.parse().ok()).unwrap_or(0.0)
}
/// Ready-made curves for a bend of so many half steps.
fn shape(id: &str, v: f32) -> Option<Curve> {
    Some(Curve(match id {
        "gtr.bend.up" => return Some(Curve::up(v)),
        "gtr.bend.release" => vec![(0.0, 0.0), (0.25, v), (0.55, v), (0.8, 0.0)],
        "gtr.bend.pre" => vec![(0.0, v)],
        "gtr.bend.prerel" => vec![(0.0, v), (0.4, v), (0.75, 0.0)],
        _ => return None,
    }))
}
fn bar(id: &str) -> Option<Curve> {
    Some(Curve(match id {
        "gtr.bar.dip" => vec![(0.0, 0.0), (0.2, -2.0), (0.4, 0.0)],
        "gtr.bar.dive" => vec![(0.0, 0.0), (1.0, -12.0)],
        "gtr.bar.up" => vec![(0.0, -4.0), (0.35, 0.0)],
        _ => return None,
    }))
}
fn harm(id: &str) -> Option<HarmKind> {
    Some(match id {
        "gtr.harm.nat" => HarmKind::Natural,
        "gtr.harm.pinch" => HarmKind::Pinch,
        "gtr.harm.tap" => HarmKind::Tapped,
        _ if id.starts_with("gtr.harm.") => HarmKind::Artificial,
        _ => return None,
    })
}

/// The curve for a bend described in words.
pub fn bend_like(pre: bool, release: bool, v: f32) -> Curve {
    let id = match (pre, release) {
        (false, false) => "gtr.bend.up",
        (false, true) => "gtr.bend.release",
        (true, false) => "gtr.bend.pre",
        _ => "gtr.bend.prerel",
    };
    if v == 0.0 { Curve::default() } else { shape(id, v).unwrap() }
}
type Said = (&'static str, fn(&Note, &Play) -> bool, fn(&mut Note, &mut Play));
/// Techniques MusicXML has no sign of its own for, in the words that go in their place.
#[rustfmt::skip]
pub const SAID: [Said; 31] = [
    ("string number", |n, _| n.circled, |n, _| n.circled = true),
    ("same finger moves on", |n, _| n.guide == 1, |n, _| n.guide = 1),
    ("same finger, short line", |n, _| n.guide == 2, |n, _| n.guide = 2),
    ("vibrato", |n, _| n.vib == 1, |n, _| n.vib = 1),
    ("wide vibrato", |n, _| n.vib == 2, |n, _| n.vib = 2),
    ("legato slide", |n, _| n.slide == Slide::Legato, |n, _| n.slide = Slide::Legato),
    ("finger slide", |n, _| n.slide == Slide::Finger, |n, _| n.slide = Slide::Finger),
    ("slide in from below", |n, _| n.slide_in > 0, |n, _| n.slide_in = 1),
    ("slide in from above", |n, _| n.slide_in < 0, |n, _| n.slide_in = -1),
    ("slide out downwards", |n, _| n.slide_out < 0, |n, _| n.slide_out = -1),
    ("slide out upwards", |n, _| n.slide_out > 0, |n, _| n.slide_out = 1),
    ("artificial harmonic, 7 frets above", |n, _| art_at(n, 7), |n, _| n.harm = Harm { kind: HarmKind::Artificial, node: 7.0 }),
    ("artificial harmonic, 5 frets above", |n, _| art_at(n, 5), |n, _| n.harm = Harm { kind: HarmKind::Artificial, node: 5.0 }),
    ("artificial harmonic, 4 frets above", |n, _| art_at(n, 4), |n, _| n.harm = Harm { kind: HarmKind::Artificial, node: 4.0 }),
    ("pinch harmonic", |n, _| n.harm.kind == HarmKind::Pinch, |n, _| n.harm = Harm { kind: HarmKind::Pinch, node: 12.0 }),
    ("tapped harmonic", |n, _| n.harm.kind == HarmKind::Tapped, |n, _| n.harm = Harm { kind: HarmKind::Tapped, node: 12.0 }),
    ("semi harmonic", |n, _| n.harm.kind == HarmKind::Semi, |n, _| n.harm = Harm { kind: HarmKind::Semi, node: 12.0 }),
    ("feedback", |n, _| n.harm.kind == HarmKind::Feedback, |n, _| n.harm = Harm { kind: HarmKind::Feedback, node: 12.0 }),
    ("slap", |_, p| p.strike == Strike::Slap, |_, p| p.strike = Strike::Slap),
    ("pop", |_, p| p.strike == Strike::Pop, |_, p| p.strike = Strike::Pop),
    ("strum from the lowest string", |_, p| p.brush > 0, |_, p| p.brush = 1),
    ("strum from the highest string", |_, p| p.brush < 0, |_, p| p.brush = -1),
    ("rasgueado", |_, p| p.rasg, |_, p| p.rasg = true),
    ("fade in", |_, p| p.fade == 1, |_, p| p.fade = 1),
    ("fade out", |_, p| p.fade == -1, |_, p| p.fade = -1),
    ("volume swell", |_, p| p.fade == 2, |_, p| p.fade = 2),
    ("wah open", |_, p| p.wah > 0, |_, p| p.wah = 1),
    ("wah closed", |_, p| p.wah < 0, |_, p| p.wah = -1),
    ("pick scrape down", |_, p| p.scrape < 0, |_, p| p.scrape = -1),
    ("pick scrape up", |_, p| p.scrape > 0, |_, p| p.scrape = 1),
    ("tapping", |_, p| p.strike == Strike::Tap, |_, p| p.strike = Strike::Tap),
];
fn art_at(n: &Note, node: i32) -> bool {
    n.harm.kind == HarmKind::Artificial && n.harm.node.round() as i32 == node
}

/// Whether a note or its chord already has it. None: not one of these commands.
pub fn has(id: &str, e: &Event, n: Option<&Note>) -> Option<bool> {
    let of = |f: &dyn Fn(&Note) -> bool| Some(n.is_some_and(f));
    let p = &e.play;
    match id {
        "gtr.bend.1" | "gtr.bend.2" | "gtr.bend.3" => of(&|n| n.bend.peak() == last(id)),
        "gtr.bend.release" | "gtr.bend.pre" | "gtr.bend.prerel" => of(&|n| !n.bend.is_empty() && shape(id, n.bend.peak()).as_ref() == Some(&n.bend)),
        "gtr.slide" => of(&|n| n.slide == Slide::Shift),
        "gtr.slide.legato" => of(&|n| n.slide == Slide::Legato),
        "gtr.slide.finger" => of(&|n| n.slide == Slide::Finger),
        "gtr.slide.in" => of(&|n| n.slide_in != 0),
        "gtr.slide.out" => of(&|n| n.slide_out != 0),
        "gtr.hopo" => of(&|n| n.hopo),
        "gtr.vib.1" | "gtr.vib.2" => of(&|n| n.vib as f32 == last(id)),
        "gtr.harm.nat" | "gtr.harm.pinch" => of(&|n| Some(n.harm.kind) == harm(id)),
        _ if id.starts_with("gtr.harm.") => of(&|n| Some(n.harm.kind) == harm(id) && (id == "gtr.harm.tap" || n.harm.node.round() == last(id))),
        "gtr.bar.dip" | "gtr.bar.dive" | "gtr.bar.up" => Some(bar(id).as_ref() == Some(&p.whammy)),
        "gtr.tap" => Some(p.strike == Strike::Tap),
        "gtr.slap" => Some(p.strike == Strike::Slap),
        "gtr.pop" => Some(p.strike == Strike::Pop),
        "gtr.brush.up" => Some(p.brush > 0),
        "gtr.brush.down" => Some(p.brush < 0),
        "gtr.rasg" => Some(p.rasg),
        "gtr.fade.in" => Some(p.fade == 1),
        "gtr.fade.out" => Some(p.fade == -1),
        "gtr.fade.swell" => Some(p.fade == 2),
        "gtr.wah.open" => Some(p.wah > 0),
        "gtr.wah.closed" => Some(p.wah < 0),
        "gtr.scrape" => Some(p.scrape != 0),
        "gtr.circled" => of(&|n| n.circled),
        "gtr.guide" => of(&|n| n.guide > 0),
        _ if id.starts_with("gtr.lh.") => of(&|n| n.lh.map(f32::from) == Some(last(id))),
        _ if id.starts_with("gtr.rh.") => of(&|n| n.rh.map(f32::from) == Some(last(id))),
        _ => None,
    }
}

/// Give it to the chord (`one`: to a single note of it), or take it away.
fn set(id: &str, on: bool, e: &mut Event, one: Option<usize>, open: &[u8]) {
    if e.is_rest() {
        return;
    }
    let pick = |a: i8| if on { a } else { 0 };
    match id {
        "gtr.tap" | "gtr.slap" | "gtr.pop" => {
            e.play.strike = match id {
                _ if !on => Strike::No,
                "gtr.tap" => Strike::Tap,
                "gtr.slap" => Strike::Slap,
                _ => Strike::Pop,
            }
        }
        "gtr.brush.up" => (e.play.brush, e.play.rasg) = (pick(1), false),
        "gtr.brush.down" => (e.play.brush, e.play.rasg) = (pick(-1), false),
        "gtr.rasg" => (e.play.rasg, e.play.brush) = (on, 0),
        "gtr.fade.in" => e.play.fade = pick(1),
        "gtr.fade.out" => e.play.fade = pick(-1),
        "gtr.fade.swell" => e.play.fade = pick(2),
        "gtr.wah.open" => e.play.wah = pick(1),
        "gtr.wah.closed" => e.play.wah = pick(-1),
        // Down first, then up, then none.
        "gtr.scrape" => e.play.scrape = match e.play.scrape { 0 => -1, -1 => 1, _ => 0 },
        _ if id.starts_with("gtr.bar.") => e.play.whammy = bar(id).filter(|_| on).unwrap_or_default(),
        _ => {
            let frets = crate::staffdraw::tab_frets(&e.notes, open);
            for (i, n) in e.notes.iter_mut().enumerate().filter(|(i, _)| one.is_none_or(|o| o == *i)) {
                match id {
                    "gtr.bend.1" | "gtr.bend.2" | "gtr.bend.3" => {
                        let (was, to) = (n.bend.peak(), last(id));
                        n.bend = match (on, was != 0.0) {
                            (false, _) => Curve::default(),
                            // Another height for the same curve.
                            (_, true) => Curve(n.bend.0.iter().map(|p| (p.0, p.1 * to / was)).collect()),
                            _ => Curve::up(to),
                        };
                    }
                    "gtr.bend.release" | "gtr.bend.pre" | "gtr.bend.prerel" => {
                        let v = if n.bend.is_empty() { 2.0 } else { n.bend.peak() };
                        n.bend = if on { shape(id, v).unwrap() } else { Curve::up(v) };
                    }
                    "gtr.slide" => n.slide = if on { Slide::Shift } else { Slide::No },
                    "gtr.slide.legato" => n.slide = if on { Slide::Legato } else { Slide::No },
                    "gtr.slide.finger" => n.slide = if on { Slide::Finger } else { Slide::No },
                    "gtr.slide.in" => n.slide_in = match n.slide_in { 0 => 1, 1 => -1, _ => 0 },
                    "gtr.slide.out" => n.slide_out = match n.slide_out { 0 => -1, -1 => 1, _ => 0 },
                    "gtr.hopo" => n.hopo = on,
                    "gtr.circled" => n.circled = on,
                    // A line, a short one, none.
                    "gtr.guide" => n.guide = (n.guide + 1) % 3,
                    _ if id.starts_with("gtr.lh.") => n.lh = on.then_some(last(id) as u8),
                    _ if id.starts_with("gtr.rh.") => n.rh = on.then_some(last(id) as u8),
                    "gtr.vib.1" | "gtr.vib.2" => n.vib = if on { last(id) as u8 } else { 0 },
                    "gtr.harm.nat" if on => {
                        if let Some((string, pitch, node)) = natural(n, frets.iter().find(|f| f.0 == i).map(|f| (f.1, f.2)), open) {
                            (n.string, n.pitch) = (Some(string), pitch);
                            n.harm = Harm { kind: HarmKind::Natural, node };
                        }
                    }
                    _ if id.starts_with("gtr.harm.") => {
                        let node = if last(id) > 0.0 { last(id) } else { 12.0 };
                        n.harm = if on { Harm { kind: harm(id).unwrap(), node } } else { Harm::default() };
                    }
                    _ => {}
                }
            }
        }
    }
}
/// Where to touch which string for a natural harmonic: at the fret the note stands on when there
/// is one, otherwise wherever an open string gives this very sound.
fn natural(n: &Note, at: Option<(u8, i32)>, open: &[u8]) -> Option<(u8, Pitch, f32)> {
    let nodes = || crate::technique::NODES.iter().filter(|x| x.0.fract() == 0.0);
    if let Some((s, f)) = at.filter(|a| nodes().any(|x| x.0 == a.1 as f32)) {
        return Some((s, n.pitch, f as f32));
    }
    let m = n.pitch.midi();
    let mut found: Vec<(u8, i32)> = open.iter().enumerate().flat_map(|(s, o)| nodes().filter(move |x| *o as i32 + x.1 == m).map(move |x| (s as u8, x.0 as i32))).collect();
    // The twelfth fret speaks best, then the seventh, the fifth …
    found.sort_by_key(|f| [12, 7, 5, 19, 4, 9, 16, 24].iter().position(|x| *x == f.1).unwrap_or(9));
    let (s, f) = *found.first()?;
    Some((s, Pitch::from_midi(open[s as usize] as i32 + f, 0), f as f32))
}

impl App {
    /// While writing, these go onto the note written last.
    fn with_strings(&mut self, label: &str, f: impl Fn(&mut Event, Option<usize>, &[u8])) {
        let at = match self.caret {
            Some(_) => self.prev_event(),
            None => self.targets().first().copied(),
        };
        let Some(p) = at else { return self.warn("Select one or more notes first.") };
        let open = self.tuning_for(p.0);
        if self.caret.is_some() {
            self.edit(label, |s| {
                if let Some(e) = s.event_mut(p.0, p.1, p.2, p.3) {
                    f(e, None, &open);
                }
            });
        } else {
            self.each(label, |e, one| f(e, one, &open));
        }
    }
    /// One of the commands above. False: it isn't one.
    pub fn technique(&mut self, id: &'static str, name: &str) -> bool {
        if let Some(w) = WORDS.iter().find(|w| w.0 == id) {
            self.say_strings(w.1);
            return true;
        }
        if has(id, &Event::new(Dur::new(2, 0), vec![]), None).is_none() {
            return false;
        }
        let on = !self.is_on(id);
        if matches!(id, "gtr.slide" | "gtr.slide.legato" | "gtr.slide.finger") {
            self.slides(id, on, name);
            return true;
        }
        self.with_strings(name, |e, one, open| set(id, on, e, one, open));
        if id == "gtr.harm.nat" && on && !self.is_on(id) && self.caret.is_none() && !self.targets().is_empty() {
            self.warn("No open string gives this note as a harmonic. Try the frets 12, 7, 5, 4 or 9.");
        }
        true
    }
    /// Slides from each selected note to the next. The last of several is where they arrive.
    fn slides(&mut self, id: &str, on: bool, name: &str) {
        let at = match self.caret {
            Some(_) => self.prev_event().into_iter().collect(),
            None => self.targets(),
        };
        if at.is_empty() {
            return self.warn("Select one or more notes first.");
        }
        let heads: Vec<(crate::model::Id, usize)> = match (&self.caret, &self.sel) {
            (None, Sel::Items(v)) => v.iter().filter_map(|e| match *e {
                Elem::Note { ev, n, .. } => Some((ev, n)),
                Elem::Extra { ev, what, .. } => what.head().map(|n| (ev, n)),
                _ => None,
            }).collect(),
            _ => vec![],
        };
        self.edit(name, |s| {
            for (i, t) in at.iter().enumerate() {
                let line = |x: &&crate::app::Target| (x.0, x.2) == (t.0, t.2);
                if on && at[..i].iter().any(|x| line(&x)) && !at[i + 1..].iter().any(|x| line(&x)) {
                    continue;
                }
                let mut mine: Vec<Option<usize>> = heads.iter().filter(|h| h.0 == t.3).map(|h| Some(h.1)).collect();
                if mine.is_empty() {
                    mine.push(None);
                }
                for one in mine {
                    if let Some(e) = s.event_mut(t.0, t.1, t.2, t.3) {
                        set(id, on, e, one, &[]);
                    }
                }
                if on {
                    s.same_string((t.0, t.1, t.2, t.3));
                }
            }
        });
    }
    /// A word for the player; over several notes it gets a line as far as it holds.
    fn say_strings(&mut self, w: &str) {
        let n = self.targets().len();
        if n > 1 && !matches!(w, "ord." | "gliss." | "secco") && !matches!(self.sel, Sel::None) {
            self.add_span(SpanKind::Words, w);
        } else {
            self.add_mark(MarkKind::Text(w.into(), TextStyle::Technique));
        }
    }
    /// The position of the hand, or a barré, at the fret the selected notes ask for.
    pub fn position(&mut self, id: &str) {
        if self.caret.is_some() || self.targets().is_empty() {
            return self.warn("Select the notes it holds for first.");
        }
        let mut frets: Vec<(i32, Option<u8>)> = vec![];
        for t in self.targets() {
            let open = self.tuning_for(t.0);
            if let Some((_, e)) = self.s().find_event(t.0, t.1, t.2, t.3) {
                frets.extend(crate::staffdraw::tab_frets(&e.notes, &open).into_iter().filter(|f| f.2 > 0).map(|f| (f.2, e.notes[f.0].lh)));
            }
        }
        // A fingered note says where the first finger is; otherwise it is at the lowest fret.
        let first = frets.iter().find(|f| f.1 == Some(1)).map(|f| f.0);
        let by_hand = || frets.iter().filter_map(|f| f.1.filter(|n| (2..=4).contains(n)).map(|n| f.0 - n as i32 + 1)).min().filter(|f| *f > 0 && id == "gtr.pos");
        let Some(fret) = first.or_else(by_hand).or(frets.iter().map(|f| f.0).min()) else { return self.warn("These notes are all open strings.") };
        let sign = match id {
            "gtr.barre" => "C",
            "gtr.barre.half" => "½C",
            _ => "",
        };
        self.add_span(SpanKind::Barre, &format!("{sign}{}", crate::tunings::roman(fret as u8)));
    }
    /// Switch between strings that ring on by themselves and strings that stop.
    pub fn auto_ring(&mut self) {
        let Some(tab) = self.fret_player().and_then(|p| self.s().staves.iter().position(|x| x.player == p && x.kind == StaffKind::Tab)) else {
            return self.warn("Select a guitar, bass or ukulele first.");
        };
        let on = !self.s().staves[tab].ring;
        self.edit("Let every string ring", |s| s.staves[tab].ring = on);
        self.say(if on { "Every string now rings until it is played again" } else { "Notes stop at their written length again" });
    }
}

/// The curve of a bend or of the whammy bar, drawn with the mouse.
pub fn window(ui: &mut Ui, app: &mut App, t: &Theme, whammy: &mut bool) {
    let say = |ui: &mut Ui, s: &str| {
        ui.add(Label::new(RichText::new(s).font(narrow(13.5)).color(t.dim)).wrap());
    };
    ui.horizontal(|ui| {
        for (v, name) in [(false, "Bend of the string"), (true, "Whammy bar")] {
            if ui.selectable_label(*whammy == v, name).clicked() {
                *whammy = v;
            }
        }
    });
    let Some(x) = app.first_target() else { return say(ui, "Select a note first, then draw its bend here.") };
    let n = if let Sel::Items(v) = &app.sel { v.iter().find_map(|e| match e {
        Elem::Note { n, .. } => Some(*n),
        Elem::Extra { what, .. } => what.head(),
        _ => None,
    }).unwrap_or(0) } else { 0 };
    let Some(e) = app.s().find_event(x.0, x.1, x.2, x.3).map(|e| e.1.clone()).filter(|e| !e.is_rest()) else { return say(ui, "Select a note first, then draw its bend here.") };
    let now = if *whammy { e.play.whammy.clone() } else { e.notes.get(n).map(|n| n.bend.clone()).unwrap_or_default() };
    let mut new = now.clone();
    let whole = *whammy;

    let ready: &[(&str, Curve)] = &if whole {
        vec![("None", Curve::default()), ("Dip", bar("gtr.bar.dip").unwrap()), ("Dive", bar("gtr.bar.dive").unwrap()), ("From below", bar("gtr.bar.up").unwrap()), ("Hold", Curve(vec![(0.0, -4.0)])), ("Down and back", Curve(vec![(0.0, 0.0), (0.4, -5.0), (0.9, 0.0)]))]
    } else {
        let v = if now.is_empty() { 2.0 } else { now.peak() };
        vec![("None", Curve::default()), ("Bend", Curve::up(v)), ("Bend, release", shape("gtr.bend.release", v).unwrap()), ("Pre-bend", shape("gtr.bend.pre", v).unwrap()), ("Pre-bend, release", shape("gtr.bend.prerel", v).unwrap())]
    };
    ui.horizontal_wrapped(|ui| {
        for (name, c) in ready {
            let w = 16.0 + 7.0 * name.chars().count() as f32;
            if chip(ui, t, Chip { icon: Icon::None, label: name, name, tip: name.to_string(), on: *c == now, enabled: true, size: vec2(w, 24.0) }).clicked() {
                new = c.clone();
            }
        }
    });
    ui.add_space(4.0);

    let (lo, hi) = if whole { (-14.0f32, 7.0f32) } else { (0.0, 8.0) };
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 230.0), Sense::click_and_drag());
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, "Curve over the length of the note"));
    let g = Rect::from_min_max(r.min + vec2(44.0, 10.0), r.max - vec2(12.0, 22.0));
    let to = |p: (f32, f32)| pos2(g.left() + g.width() * p.0, g.bottom() - g.height() * (p.1 - lo) / (hi - lo));
    let snap = |q: Pos2| {
        let x = ((q.x - g.left()) / g.width() * 20.0).round() / 20.0;
        let y = (((g.bottom() - q.y) / g.height() * (hi - lo) + lo) * 2.0).round() / 2.0;
        (x.clamp(0.0, 1.0), y.clamp(lo, hi))
    };
    let p = ui.painter();
    p.rect_filled(r, 0.0, t.raised);
    for i in 0..=8 {
        let x = g.left() + g.width() * i as f32 / 8.0;
        p.line_segment([pos2(x, g.top()), pos2(x, g.bottom())], Stroke::new(1.0_f32, t.edge));
    }
    let step = if whole { 2.0 } else { 1.0 };
    let mut v = (lo / step).ceil() * step;
    while v <= hi {
        let y = to((0.0, v)).y;
        p.line_segment([pos2(g.left(), y), pos2(g.right(), y)], Stroke::new(if v == 0.0 { 2.0_f32 } else { 1.0 }, t.edge));
        let label = if v == 0.0 { "0".into() } else { format!("{}{}", if v < 0.0 { "−" } else { "" }, crate::staffdraw::fretdraw::bend_label(v)) };
        if !whole || v % 4.0 == 0.0 {
            p.text(pos2(g.left() - 6.0, y), Align2::RIGHT_CENTER, label, narrow(13.0), t.dim);
        }
        v += step;
    }
    p.text(pos2(g.left(), r.bottom() - 3.0), Align2::LEFT_BOTTOM, "Start of the note", narrow(12.5), t.dim);
    p.text(pos2(g.right(), r.bottom() - 3.0), Align2::RIGHT_BOTTOM, "End", narrow(12.5), t.dim);

    let held = ui.id().with("held point");
    let near = |c: &Curve, q: Pos2| c.0.iter().enumerate().map(|(i, p)| (i, to(*p).distance(q))).filter(|x| x.1 < 14.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0);
    if let Some(q) = resp.interact_pointer_pos() {
        if resp.secondary_clicked() || resp.double_clicked() {
            if let Some(i) = near(&new, q) {
                new.0.remove(i);
            }
        } else if resp.drag_started() || resp.clicked() {
            let q = ui.input(|i| i.pointer.press_origin()).unwrap_or(q);
            let i = near(&new, q).unwrap_or_else(|| {
                if new.0.is_empty() && !whole {
                    new.0.push((0.0, 0.0));
                }
                let at = snap(q);
                let i = new.0.iter().position(|p| p.0 > at.0).unwrap_or(new.0.len());
                new.0.insert(i, at);
                i
            });
            ui.data_mut(|d| d.insert_temp(held, i));
        } else if resp.dragged() {
            if let Some(i) = ui.data(|d| d.get_temp::<usize>(held)).filter(|i| *i < new.0.len()) {
                let mut at = snap(q);
                // Points keep their order.
                if i > 0 {
                    at.0 = at.0.max(new.0[i - 1].0);
                }
                if i + 1 < new.0.len() {
                    at.0 = at.0.min(new.0[i + 1].0);
                }
                new.0[i] = at;
            }
        }
    }
    let p = ui.painter();
    let mut line: Vec<Pos2> = new.0.iter().map(|q| to(*q)).collect();
    if let (Some(a), Some(b)) = (new.0.first(), new.0.last()) {
        line.insert(0, to((0.0, a.1)));
        line.push(to((1.0, b.1)));
        p.add(Shape::line(line, Stroke::new(2.5_f32, t.red)));
    }
    for q in &new.0 {
        p.circle(to(*q), 5.5, t.red, Stroke::new(1.5_f32, t.text));
    }
    ui.add_space(4.0);
    say(ui, "Click to add a point, drag to move it, double-click to take it away. The height is counted in whole tones.");
    if new != now {
        let c = new;
        let label = if whole { "Whammy bar" } else { "Bend" };
        let targets = app.targets();
        let one = matches!(app.sel, Sel::Items(_)).then_some(n);
        app.edit_smooth(label, |s| {
            for x in targets {
                if let Some(e) = s.event_mut(x.0, x.1, x.2, x.3).filter(|e| !e.is_rest()) {
                    if whole {
                        e.play.whammy = c.clone();
                    } else {
                        e.notes.iter_mut().enumerate().filter(|(i, _)| one.is_none_or(|o| o == *i)).for_each(|(_, n)| n.bend = c.clone());
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Prefs;
    use crate::commands::LIST;
    use crate::draw::Elem;

    #[test]
    fn every_technique_goes_on_and_off() {
        let mut a = App::new(Prefs::default(), true);
        let mut s = crate::edit::blank("t", "", &["guitar"], 2, TimeSig::new(4, 4), 0, 100.0);
        let e = Event::new(Dur::new(0, 0), vec![Note { string: Some(3), ..Note::new(Pitch::from_midi(57, 0)) }]);
        let id = e.id;
        s.cell_mut(0, 0).voices[0] = vec![e];
        a.open_score(s, None, true);
        a.select(Sel::Items(vec![Elem::Note { staff: 0, bar: 0, voice: 0, ev: id, n: 0 }]));
        let plain = serde_json::to_string(&a.s().cell(0, 0).voices[0]).unwrap();
        let mut n = 0;
        for c in LIST.iter().filter(|c| has(c.id, &Event::new(Dur::new(2, 0), vec![]), None).is_some()) {
            assert!(!a.is_on(c.id), "{} is on at first", c.id);
            a.run(c.id);
            assert!(a.is_on(c.id), "{} doesn't come on", c.id);
            // Those that turn through several states need more than one press; a shaped bend first becomes a plain one.
            for _ in 0..2 {
                if a.is_on(c.id) {
                    a.run(c.id);
                }
            }
            a.edit("clear", |s| s.cell_mut(0, 0).voices[0][0].notes[0].bend = Curve::default());
            assert_eq!(serde_json::to_string(&a.s().cell(0, 0).voices[0]).unwrap(), plain, "{}", c.id);
            n += 1;
        }
        assert!(n > 35, "{n}");
    }
    #[test]
    fn a_sound_becomes_the_harmonic_that_makes_it() {
        // E5 is the seventh fret of the fifth string, sounding an octave and a fifth above A.
        let open = [64, 59, 55, 50, 45, 40];
        let n = Note::new(Pitch::from_midi(64, 0));
        let (s, p, node) = natural(&n, Some((1, 5)), &open).unwrap();
        assert_eq!((s, p.midi(), node), (1, 64, 5.0), "a note on a node stays where it is");
        let (s, p, node) = natural(&n, Some((2, 9 - 1)), &open).unwrap();
        assert_eq!((s, p.midi(), node), (4, 52, 7.0));
        assert!(natural(&Note::new(Pitch::from_midi(41, 0)), None, &open).is_none());
    }
}
