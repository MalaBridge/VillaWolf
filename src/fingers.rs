//! The fingering builder: key charts for wind instruments, drawn from scratch. A chart is a symbol
//! like any other. What was pressed is written into its SVG, so it can be opened and changed again.

use crate::app::*;
use crate::art;
use crate::draw::{glyph, raster, Cmd, Font, Paint};
use crate::look::{bold, caption, narrow, Theme};
use crate::model::{MarkKind, Stand, Sym};
use eframe::egui::*;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum At {
    /// A finger hole: part of the column of the short form.
    Hole,
    /// Written as a letter on the right, on the left or on top in the short form.
    R,
    L,
    T,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum When {
    Always,
    Usual,
    Rare,
}
use When::*;
/// One key, seen from the front: what the player's left hand reaches sideways is on the right.
struct Key {
    id: &'static str,
    name: &'static str,
    label: &'static str,
    at: At,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    when: When,
}
const fn hole(id: &'static str, name: &'static str, label: &'static str, x: f32, y: f32) -> Key {
    Key { id, name, label, at: At::Hole, x, y, w: 0.84, h: 0.84, when: Always }
}
#[allow(clippy::too_many_arguments)]
const fn key(id: &'static str, name: &'static str, label: &'static str, at: At, x: f32, y: f32, w: f32, h: f32, when: When) -> Key {
    Key { id, name, label, at, x, y, w, h, when }
}
struct Wind {
    id: &'static str,
    name: &'static str,
    keys: &'static [Key],
    more: &'static [Key],
    /// How many holes belong to the left hand, for the line between the hands.
    left: usize,
    /// Instruments of the score that use it, by the start of their name.
    of: &'static [&'static str],
}
use At::{L, R, T};

const FLUTE: &[Key] = &[
    hole("l1", "Left hand 1", "1", 0.0, 0.0),
    key("th", "Left thumb, B natural", "T", L, -1.0, 0.55, 0.84, 0.84, Always),
    key("tb", "Left thumb, B flat", "B♭", L, -1.75, 0.55, 0.46, 0.84, Rare),
    hole("l2", "Left hand 2", "2", 0.0, 1.05),
    hole("l3", "Left hand 3", "3", 0.0, 2.1),
    key("gs", "G sharp, left little finger", "G♯", R, 0.95, 2.75, 0.95, 0.46, Usual),
    key("bb", "B flat lever, right index", "B♭", L, -0.75, 3.05, 0.6, 0.34, Rare),
    hole("r1", "Right hand 1", "4", 0.0, 3.75),
    key("dt", "D trill key", "D", L, -0.72, 4.28, 0.5, 0.34, Usual),
    hole("r2", "Right hand 2", "5", 0.0, 4.8),
    key("et", "D sharp trill key", "D♯", L, -0.72, 5.33, 0.5, 0.34, Usual),
    hole("r3", "Right hand 3", "6", 0.0, 5.85),
    key("eb", "E flat, right little finger", "E♭", L, -0.45, 6.85, 1.1, 0.56, Usual),
    key("cs", "C sharp foot key", "C♯", L, -0.45, 7.5, 1.1, 0.46, Usual),
    key("c", "C foot roller", "C", L, -0.45, 8.05, 1.1, 0.4, Usual),
    key("b", "Low B foot roller", "B", L, -0.45, 8.55, 1.1, 0.34, Rare),
    key("gz", "Gizmo key", "gz", L, 0.55, 8.55, 0.36, 0.36, Rare),
];
const OBOE: &[Key] = &[
    key("o3", "Third octave key", "3", T, -1.05, -1.1, 0.8, 0.4, Rare),
    key("o1", "First octave key, left thumb", "1", T, -1.05, -0.5, 0.8, 0.4, Usual),
    key("o2", "Second octave key, side of the left index", "2", T, -1.05, 0.1, 0.8, 0.4, Usual),
    hole("l1", "Left hand 1", "1", 0.0, 0.0),
    key("dl", "Left trill key, D", "tr D", R, 0.75, 0.52, 0.5, 0.34, Rare),
    hole("l2", "Left hand 2", "2", 0.0, 1.05),
    key("cl", "Left trill key, C sharp to D sharp", "tr D♯", R, 0.75, 1.57, 0.5, 0.34, Rare),
    hole("l3", "Left hand 3", "3", 0.0, 2.1),
    key("ab", "A flat or G sharp, left little finger", "A♭", R, 1.0, 2.5, 0.95, 0.42, Usual),
    key("b", "Low B", "B", R, 1.0, 3.02, 0.95, 0.42, Usual),
    key("bb", "Low B flat", "B♭", R, 1.0, 3.54, 0.95, 0.42, Usual),
    key("el", "Left E flat", "E♭", R, 2.02, 2.76, 0.85, 0.42, Rare),
    key("fl", "Left F", "F", R, 2.02, 3.28, 0.85, 0.42, Rare),
    key("at", "A flat to B flat trill, right index", "tr B♭", L, -0.85, 3.1, 0.6, 0.34, Rare),
    hole("r1", "Right hand 1", "4", 0.0, 3.75),
    key("dt", "Right trill key, C to D", "tr D", L, -0.8, 4.27, 0.5, 0.34, Rare),
    hole("r2", "Right hand 2", "5", 0.0, 4.8),
    key("f", "Forked F, right ring finger", "F", L, -0.8, 5.33, 0.6, 0.38, Usual),
    hole("r3", "Right hand 3", "6", 0.0, 5.85),
    key("bn", "Banana key, D", "D", L, -0.95, 6.07, 0.34, 0.66, Rare),
    key("c", "Low C", "C", L, -0.85, 6.85, 0.9, 0.44, Usual),
    key("cs", "C sharp", "C♯", L, -0.85, 7.4, 0.9, 0.44, Usual),
    key("eb", "E flat, right little finger", "E♭", L, 0.1, 7.12, 0.8, 0.5, Usual),
];
const PLATE: &[Key] = &[key("tp", "Thumb plate", "T", L, -1.05, 0.72, 0.8, 0.5, Usual)];
const CLARINET: &[Key] = &[
    key("a", "Throat A, left index", "A", R, 0.0, -0.95, 0.42, 0.7, Usual),
    key("gs", "Throat G sharp, left index", "G♯", R, 0.8, -0.35, 0.75, 0.38, Usual),
    key("rg", "Register key, left thumb", "R", L, -1.0, -0.75, 0.42, 0.8, Usual),
    key("th", "Left thumb hole", "T", L, -1.0, 0.25, 0.84, 0.84, Always),
    hole("l1", "Left hand 1", "1", 0.0, 0.0),
    hole("l2", "Left hand 2", "2", 0.0, 1.05),
    key("ls", "E flat or B flat key between 2 and 3", "E♭", R, 0.72, 1.57, 0.5, 0.34, Usual),
    hole("l3", "Left hand 3", "3", 0.0, 2.1),
    key("cs", "C sharp or G sharp, left little finger", "C♯", R, 0.95, 2.1, 0.7, 0.38, Usual),
    key("le", "Left E or B", "E", R, 0.95, 2.72, 0.9, 0.38, Usual),
    key("lf", "Left F sharp or C sharp", "F♯", R, 0.95, 3.2, 0.9, 0.38, Usual),
    key("lc", "Left F or C", "F", R, 0.95, 3.68, 0.9, 0.38, Usual),
    key("la", "Left A flat or E flat", "A♭", R, 1.9, 2.96, 0.8, 0.38, Rare),
    key("s4", "Side key 4, the highest", "4", L, -0.95, 1.5, 0.34, 0.62, Usual),
    key("s3", "Side key 3", "3", L, -0.95, 2.2, 0.34, 0.62, Usual),
    key("s2", "Side key 2, F sharp", "2", L, -0.95, 2.9, 0.34, 0.62, Usual),
    key("s1", "Side key 1, E flat or B flat", "1", L, -0.95, 3.6, 0.34, 0.62, Usual),
    hole("r1", "Right hand 1", "4", 0.0, 3.75),
    hole("r2", "Right hand 2", "5", 0.0, 4.8),
    key("rb", "B natural or F sharp key between 2 and 3", "B", L, -0.72, 5.33, 0.5, 0.34, Usual),
    hole("r3", "Right hand 3", "6", 0.0, 5.85),
    key("ab", "A flat or E flat, right little finger", "A♭", L, -0.95, 6.75, 0.85, 0.42, Usual),
    key("fs", "F sharp or C sharp, right little finger", "F♯", L, 0.0, 6.75, 0.85, 0.42, Usual),
    key("e", "E or B, right little finger", "E", L, -0.95, 7.3, 0.85, 0.42, Usual),
    key("f", "F or C, right little finger", "F", L, 0.0, 7.3, 0.85, 0.42, Usual),
];
const BASS: &[Key] = &[
    key("xe", "Low E flat, right little finger", "low E♭", L, -0.95, 7.85, 0.85, 0.42, Usual),
    key("xd", "Low D", "low D", L, 0.0, 7.85, 0.85, 0.42, Rare),
    key("xs", "Low C sharp, right thumb", "low C♯", L, -2.0, 5.1, 0.7, 0.4, Rare),
    key("xc", "Low C, right thumb", "low C", L, -2.0, 5.6, 0.7, 0.4, Rare),
    key("xt", "Low D, right thumb", "th D", L, -2.0, 4.6, 0.7, 0.4, Rare),
];
const SAX: &[Key] = &[
    key("oc", "Octave key, left thumb", "8", T, -1.0, -0.3, 0.42, 0.8, Usual),
    key("ff", "Front F, left index", "fF", R, 0.0, -0.85, 0.5, 0.5, Usual),
    hole("l1", "Left hand 1", "1", 0.0, 0.0),
    key("bi", "Bis key, B flat", "bis", R, 0.5, 0.52, 0.4, 0.4, Usual),
    hole("l2", "Left hand 2", "2", 0.0, 1.05),
    hole("l3", "Left hand 3", "3", 0.0, 2.1),
    key("pf", "Palm F", "F", R, 1.25, -0.95, 0.42, 0.7, Usual),
    key("pe", "Palm E flat", "E♭", R, 1.75, -0.35, 0.42, 0.7, Usual),
    key("pd", "Palm D", "D", R, 1.25, 0.25, 0.42, 0.7, Usual),
    key("gs", "G sharp, left little finger", "G♯", R, 1.25, 2.4, 1.3, 0.38, Usual),
    key("cs", "Low C sharp", "C♯", R, 0.92, 2.88, 0.62, 0.42, Usual),
    key("b", "Low B", "B", R, 1.58, 2.88, 0.62, 0.42, Usual),
    key("bb", "Low B flat", "B♭", R, 1.25, 3.38, 1.3, 0.38, Usual),
    key("he", "Side high E", "E", L, -0.95, 1.7, 0.36, 0.7, Usual),
    key("sc", "Side C", "C", L, -0.95, 2.5, 0.36, 0.7, Usual),
    key("sb", "Side B flat", "B♭", L, -0.95, 3.3, 0.36, 0.7, Usual),
    key("hf", "High F sharp", "F♯", L, -0.72, 4.27, 0.5, 0.34, Rare),
    key("hg", "High G", "G", L, -1.4, 4.27, 0.5, 0.34, Rare),
    hole("r1", "Right hand 1", "4", 0.0, 3.75),
    hole("r2", "Right hand 2", "5", 0.0, 4.8),
    key("fk", "Side F sharp, right ring finger", "fork", L, -0.72, 5.33, 0.5, 0.34, Usual),
    hole("r3", "Right hand 3", "6", 0.0, 5.85),
    key("eb", "E flat, right little finger", "E♭", L, -0.5, 6.8, 1.1, 0.46, Usual),
    key("c", "Low C", "C", L, -0.5, 7.35, 1.1, 0.46, Usual),
    key("la", "Low A, left thumb (baritone)", "A", L, -1.6, 0.6, 0.42, 0.7, Rare),
];
const BASSOON: &[Key] = &[
    key("td", "Left thumb, high D", "d", L, -1.15, -1.55, 0.42, 0.6, Rare),
    key("tc", "Left thumb, high C", "c", L, -1.15, -0.85, 0.42, 0.6, Usual),
    key("ta", "Left thumb, high A", "a", L, -1.15, -0.15, 0.42, 0.6, Usual),
    key("w", "Whisper key, left thumb", "w", L, -1.15, 0.6, 0.5, 0.7, Usual),
    key("ts", "Left thumb, C sharp", "C♯", L, -1.85, 0.35, 0.5, 0.6, Usual),
    key("ld", "Left thumb, low D", "D", L, -1.15, 1.35, 0.6, 0.5, Usual),
    key("lc", "Left thumb, low C", "C", L, -1.15, 1.93, 0.6, 0.5, Usual),
    key("lb", "Left thumb, low B", "B", L, -1.85, 1.35, 0.6, 0.5, Usual),
    key("bb", "Left thumb, low B flat", "B♭", L, -1.85, 1.93, 0.6, 0.5, Usual),
    hole("l1", "Left hand 1", "1", 0.0, 0.0),
    hole("l2", "Left hand 2", "2", 0.0, 1.05),
    hole("l3", "Left hand 3", "3", 0.0, 2.1),
    key("ds", "D sharp, left little finger", "D♯", R, 0.95, 2.35, 0.8, 0.42, Usual),
    key("cs", "Low C sharp, left little finger", "C♯", R, 0.95, 2.87, 0.8, 0.42, Usual),
    key("rc", "C sharp trill key, right index", "tr C♯", R, 0.75, 3.75, 0.45, 0.34, Rare),
    key("rb", "Right thumb, B flat", "B♭", L, -1.15, 3.35, 0.5, 0.5, Usual),
    key("re", "Right thumb, E (pancake)", "E", L, -1.15, 4.05, 0.72, 0.72, Usual),
    key("rf", "Right thumb, F sharp", "F♯", L, -1.15, 4.75, 0.5, 0.5, Usual),
    key("ra", "Right thumb, A flat", "A♭", L, -1.15, 5.35, 0.5, 0.5, Usual),
    hole("r1", "Right hand 1", "4", 0.0, 3.75),
    hole("r2", "Right hand 2", "5", 0.0, 4.8),
    hole("r3", "Right hand 3, G", "6", 0.0, 5.85),
    key("sb", "B flat, right ring finger", "b♭", R, 0.75, 5.33, 0.5, 0.34, Usual),
    key("f", "F, right little finger", "F", R, 0.75, 6.5, 0.72, 0.72, Usual),
    key("fs", "F sharp, right little finger", "F♯", R, 0.35, 7.2, 0.72, 0.42, Usual),
    key("ab", "A flat, right little finger", "A♭", R, 1.2, 7.2, 0.72, 0.42, Usual),
];
const RECORDER: &[Key] = &[
    key("th", "Left thumb", "T", At::Hole, -1.0, 0.0, 0.84, 0.84, Always),
    hole("l1", "Left hand 1", "1", 0.0, 0.0),
    hole("l2", "Left hand 2", "2", 0.0, 1.05),
    hole("l3", "Left hand 3", "3", 0.0, 2.1),
    hole("r1", "Right hand 1", "4", 0.0, 3.45),
    hole("r2", "Right hand 2", "5", 0.0, 4.5),
    key("6a", "Right hand 3, larger hole", "6", At::Hole, -0.16, 5.55, 0.56, 0.56, Always),
    key("6b", "Right hand 3, smaller hole", "6", At::Hole, 0.46, 5.55, 0.42, 0.42, Always),
    key("7a", "Right little finger, larger hole", "7", At::Hole, -0.16, 6.5, 0.56, 0.56, Always),
    key("7b", "Right little finger, smaller hole", "7", At::Hole, 0.46, 6.5, 0.42, 0.42, Always),
];
const WHISTLE: &[Key] = &[
    hole("l1", "Left hand 1", "1", 0.0, 0.0),
    hole("l2", "Left hand 2", "2", 0.0, 1.05),
    hole("l3", "Left hand 3", "3", 0.0, 2.1),
    hole("r1", "Right hand 1", "4", 0.0, 3.45),
    hole("r2", "Right hand 2", "5", 0.0, 4.5),
    hole("r3", "Right hand 3", "6", 0.0, 5.55),
];
const VALVES: &[Key] = &[
    hole("v1", "Valve 1", "1", -1.05, 0.0),
    hole("v2", "Valve 2", "2", 0.0, 0.0),
    hole("v3", "Valve 3", "3", 1.05, 0.0),
];
const FOURTH: &[Key] = &[hole("v4", "Valve 4", "4", 2.1, 0.0)];
const TRIGGER: &[Key] = &[key("tr", "Thumb valve, B flat side", "T", At::Hole, -1.05, 1.0, 0.84, 0.5, Always)];

static WINDS: &[Wind] = &[
    Wind { id: "flute", name: "Flute", keys: FLUTE, more: &[], left: 3, of: &["flute", "piccolo", "alto-flute"] },
    Wind { id: "oboe", name: "Oboe, Conservatoire", keys: OBOE, more: &[], left: 3, of: &["oboe", "cor-anglais"] },
    Wind { id: "oboe-plate", name: "Oboe, English thumb-plate", keys: OBOE, more: PLATE, left: 3, of: &[] },
    Wind { id: "clarinet", name: "Clarinet", keys: CLARINET, more: &[], left: 3, of: &["clarinet"] },
    Wind { id: "bass-clarinet", name: "Bass clarinet", keys: CLARINET, more: BASS, left: 3, of: &["bass-clarinet"] },
    Wind { id: "sax", name: "Saxophone", keys: SAX, more: &[], left: 3, of: &["soprano-sax", "alto-sax", "tenor-sax", "baritone-sax"] },
    Wind { id: "bassoon", name: "Bassoon", keys: BASSOON, more: &[], left: 3, of: &["bassoon", "contrabassoon"] },
    Wind { id: "recorder", name: "Recorder", keys: RECORDER, more: &[], left: 0, of: &["recorder"] },
    Wind { id: "whistle", name: "Six holes", keys: WHISTLE, more: &[], left: 0, of: &[] },
    Wind { id: "valves", name: "Three valves", keys: VALVES, more: &[], left: 0, of: &["trumpet", "soprano-cornet", "cornet", "flugelhorn", "tenor-horn", "baritone-horn"] },
    Wind { id: "valves4", name: "Four valves", keys: VALVES, more: FOURTH, left: 0, of: &["euphonium", "tuba"] },
    Wind { id: "horn", name: "Horn, valves and thumb", keys: VALVES, more: TRIGGER, left: 0, of: &["horn"] },
];
fn wind(id: &str) -> &'static Wind {
    WINDS.iter().find(|w| w.id == id).unwrap_or(&WINDS[0])
}
impl Wind {
    fn all(&self) -> impl Iterator<Item = &'static Key> {
        self.keys.iter().chain(self.more)
    }
}

/// Open is what a key is when nothing else is said.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Press {
    Closed,
    Half,
    /// Only the rim of an open hole is covered.
    Rim,
    Trill,
}
const PRESSES: [(Press, char, &str); 4] = [(Press::Closed, 'c', "Closed"), (Press::Half, 'h', "Half closed"), (Press::Rim, 'r', "Rim only"), (Press::Trill, 't', "Trilled")];
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Show {
    /// The finger holes and whatever is pressed.
    Used,
    Usual,
    All,
}
const SHOWS: [(Show, char, &str, &str); 3] = [
    (Show::Used, 'u', "Only what is used", "The finger holes, and the other keys that are pressed."),
    (Show::Usual, 's', "Usual keys", "The keys most players have and need."),
    (Show::All, 'a', "All keys", "Every key the instrument may have."),
];

#[derive(Clone, PartialEq, Debug)]
pub struct Chart {
    pub wind: String,
    pub keys: BTreeMap<String, Press>,
    pub show: Show,
    /// Keys to show always (true) or never (false), whatever `show` says.
    pub force: BTreeMap<String, bool>,
    /// The short form: a column of dots with letters for the other keys.
    pub letters: bool,
    /// As the player sees it, left and right changed over.
    pub mirror: bool,
}
impl Chart {
    fn new(wind: &str) -> Self {
        Chart { wind: wind.into(), keys: BTreeMap::new(), show: Show::Usual, force: BTreeMap::new(), letters: false, mirror: false }
    }
    /// As it is written into the SVG.
    fn text(&self) -> String {
        let code = |p: Press| PRESSES.iter().find(|x| x.0 == p).unwrap().1;
        let mut o = format!("{} {}{}{}", self.wind, SHOWS.iter().find(|x| x.0 == self.show).unwrap().1, if self.letters { "l" } else { "" }, if self.mirror { "m" } else { "" });
        self.keys.iter().for_each(|(k, p)| o += &format!(" {k}:{}", code(*p)));
        self.force.iter().for_each(|(k, v)| o += &format!(" {}{k}", if *v { '+' } else { '-' }));
        o
    }
    fn parse(t: &str) -> Option<Chart> {
        let mut w = t.split_whitespace();
        let mut c = Chart::new(WINDS.iter().find(|x| Some(x.id) == w.clone().next())?.id);
        w.next();
        let how = w.next()?;
        c.show = SHOWS.iter().find(|x| how.starts_with(x.1))?.0;
        (c.letters, c.mirror) = (how[1..].contains('l'), how[1..].contains('m'));
        for x in w {
            if let Some(k) = x.strip_prefix('+') {
                c.force.insert(k.into(), true);
            } else if let Some(k) = x.strip_prefix('-') {
                c.force.insert(k.into(), false);
            } else if let Some((k, p)) = x.split_once(':') {
                c.keys.insert(k.into(), PRESSES.iter().find(|q| p.starts_with(q.1))?.0);
            }
        }
        Some(c)
    }
    /// The chart a symbol was made from.
    pub fn of(svg: &str) -> Option<Chart> {
        Chart::parse(svg.split_once("data-fingering=\"")?.1.split('"').next()?)
    }
    fn seen(&self, k: &Key) -> bool {
        if let Some(v) = self.force.get(k.id) {
            return *v;
        }
        k.when == Always || self.keys.contains_key(k.id) || match self.show {
            Show::Used => false,
            Show::Usual => k.when == Usual,
            Show::All => true,
        }
    }
    fn short(&self) -> bool {
        self.letters && wind(&self.wind).left > 0
    }
    /// The picture, a hundred units to a staff space.
    pub fn svg(&self) -> String {
        let w = wind(&self.wind);
        let mut o = String::new();
        let side = if self.mirror { -1.0 } else { 1.0 };
        if self.short() {
            let holes: Vec<&Key> = w.all().filter(|k| k.at == At::Hole).collect();
            const STEP: f32 = 0.95;
            let at = |i: usize| i as f32 * STEP + if i >= w.left { 0.55 } else { 0.0 };
            for (i, k) in holes.iter().enumerate() {
                o += &dot(0.0, at(i), 0.66, 0.66, self.keys.get(k.id).copied());
                if self.keys.get(k.id) == Some(&Press::Trill) {
                    o += &words("tr", 0.45 * side, at(i) + 0.22, 0.75, if self.mirror { -1.0 } else { 0.0 }, true);
                }
            }
            let y = (at(w.left - 1) + at(w.left)) / 2.0;
            o += &format!("<path d=\"M-55 {0}H55\" fill=\"none\" stroke=\"#000\" stroke-width=\"9\"/>", f(y));
            // The other keys stand about where they are on the instrument.
            let place = |y: f32| {
                let i = holes.iter().rposition(|h| h.y <= y).unwrap_or(0);
                match holes.get(i + 1) {
                    Some(n) => at(i) + ((y - holes[i].y) / (n.y - holes[i].y)).max(0.0) * (at(i + 1) - at(i)),
                    None => at(i) + 0.5,
                }
            };
            let mut top = vec![];
            for a in [R, L] {
                let mut v: Vec<(f32, String)> = w.all().filter(|k| k.at == a).filter_map(|k| Some((place(k.y), said(k, *self.keys.get(k.id)?)))).collect();
                v.sort_by(|p, q| p.0.total_cmp(&q.0));
                let mut last = f32::MIN;
                let right = (a == R) != self.mirror;
                for (y, t) in v {
                    last = y.max(last + 0.82);
                    o += &words(&t, if right { 0.62 } else { -0.62 }, last + 0.28, 0.85, if right { 0.0 } else { -1.0 }, false);
                }
            }
            for k in w.all().filter(|k| k.at == T) {
                if let Some(p) = self.keys.get(k.id) {
                    top.push(said(k, *p));
                }
            }
            if !top.is_empty() {
                top.sort();
                o += &words(&top.join("+"), 0.0, -0.62, 0.9, -0.5, false);
            }
        } else {
            for k in w.all().filter(|k| self.seen(k)) {
                let p = self.keys.get(k.id).copied();
                o += &dot(k.x * side, k.y, k.w, k.h, p);
                if p == Some(Press::Trill) {
                    let right = (k.x >= 0.0) != self.mirror;
                    let x = k.x * side + if right { 0.5 * k.w + 0.1 } else { -0.5 * k.w - 0.1 };
                    o += &words("tr", x, k.y + 0.22, 0.8, if right { 0.0 } else { -1.0 }, true);
                }
            }
        }
        format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"2000\" height=\"2000\" viewBox=\"0 0 2000 2000\" data-staff-space=\"100\" data-axis=\"1000 500\" data-fingering=\"{}\"><g transform=\"translate(1000 500)\">{o}</g></svg>", self.text())
    }
    pub fn clean(&self) -> Result<Arc<str>, String> {
        art::import(&self.svg()).map(|r| r.0)
    }
    /// What is pressed, in words.
    fn spoken(&self) -> String {
        let v: Vec<String> = wind(&self.wind).all().filter_map(|k| Some(match self.keys.get(k.id)? { Press::Closed => k.name.to_string(), p => format!("{} ({})", k.name, PRESSES.iter().find(|x| x.0 == *p).unwrap().2.to_lowercase()) })).collect();
        if v.is_empty() { "Nothing pressed".into() } else { v.join(", ") }
    }
}
fn said(k: &Key, p: Press) -> String {
    match p {
        Press::Closed => k.label.into(),
        Press::Half | Press::Rim => format!("½{}", k.label),
        Press::Trill if k.label.starts_with("tr") => k.label.into(),
        Press::Trill => format!("tr {}", k.label),
    }
}
fn f(v: f32) -> f32 {
    (v * 1000.0).round() / 10.0
}
/// One key: a circle, or an oblong with round ends.
fn dot(x: f32, y: f32, w: f32, h: f32, p: Option<Press>) -> String {
    let shape = |w: f32, h: f32, look: &str| format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" {look}/>", f(x - w / 2.0), f(y - h / 2.0), f(w), f(h), f(w.min(h) / 2.0));
    let line = "stroke=\"#000\" stroke-width=\"7.5\"";
    match p {
        None => shape(w, h, &format!("fill=\"#fff\" {line}")),
        Some(Press::Closed | Press::Trill) => shape(w, h, &format!("fill=\"#000\" {line}")),
        Some(Press::Rim) => shape(w, h, &format!("fill=\"#000\" {line}")) + &shape(w * 0.46, h * 0.46, "fill=\"#fff\""),
        Some(Press::Half) => {
            let r = w.min(h) / 2.0;
            let (x0, y0, y1) = (x - w / 2.0, y - h / 2.0, y + h / 2.0);
            shape(w, h, &format!("fill=\"#fff\" {line}")) + &format!("<path d=\"M{} {}H{}A{r} {r} 0 0 0 {} {}V{}A{r} {r} 0 0 0 {} {}H{}Z\" fill=\"#000\"/>", f(x), f(y0), f(x0 + r), f(x0), f(y0 + r), f(y1 - r), f(x0 + r), f(y1), f(x), r = f(r))
        }
    }
}
/// Words as outlines. `hang` is 0 to begin at x, -0.5 to stand in the middle and -1 to end there.
fn words(t: &str, x: f32, y: f32, size: f32, hang: f32, slant: bool) -> String {
    let (mut at, mut v) = (0.0, vec![]);
    for c in t.chars() {
        let (font, c, k, up) = match c {
            '♭' => (Font::Music, '\u{E260}', 1.5, 0.2),
            '♯' => (Font::Music, '\u{E262}', 1.15, 0.33),
            c if slant => (Font::SerifBI, c, 1.0, 0.0),
            c => (Font::SansB, c, 1.0, 0.0),
        };
        let g = glyph(font, c);
        v.push((g.clone(), size * k, at, -up * size));
        at += g.adv * size * k + if font == Font::Music { 0.05 * size } else { 0.0 };
    }
    let (dx, mut d) = (x + at * hang, String::new());
    for (g, s, gx, gy) in v {
        let p = |a: f32, b: f32| format!("{} {}", f(a * s + gx + dx), f(b * s + gy + y));
        for c in &g.path {
            d += &match *c {
                Cmd::M(a, b) => format!("M{}", p(a, b)),
                Cmd::L(a, b) => format!("L{}", p(a, b)),
                Cmd::Q(a, b, c, e) => format!("Q{} {}", p(a, b), p(c, e)),
                Cmd::C(a, b, c, e, g, h) => format!("C{} {} {}", p(a, b), p(c, e), p(g, h)),
                Cmd::Z => "Z".into(),
            };
        }
    }
    format!("<path d=\"{d}\" fill=\"#000\"/>")
}

pub struct Fingers {
    chart: Chart,
    /// The window has been set up for what was selected when it opened.
    pub open: bool,
    /// A chart in the score that is being changed.
    editing: bool,
    name: String,
    saved: Vec<(String, Arc<str>)>,
    doomed: Option<String>,
    problem: String,
}
impl Default for Fingers {
    fn default() -> Self {
        Fingers { chart: Chart::new("flute"), open: false, editing: false, name: String::new(), saved: vec![], doomed: None, problem: String::new() }
    }
}
impl Fingers {
    fn begin(&mut self, app: &App) {
        (self.open, self.doomed) = (true, None);
        self.problem.clear();
        self.saved = art::kept().into_iter().filter(|x| Chart::of(&x.1).is_some()).collect();
        self.editing = false;
        if let Some(x) = app.chosen_chart() {
            (self.chart, self.editing) = (Chart::of(x.svg.as_ref().unwrap()).unwrap(), true);
            self.name = if x.id == PLAIN { String::new() } else { x.id };
        } else if let Some((st, bar, _)) = app.anchor() {
            // The last chart stays, as long as it is for the same instrument.
            self.name.clear();
            let key = &app.s().instr_at(st, bar).key;
            if let Some(w) = WINDS.iter().find(|w| w.of.iter().any(|o| key.starts_with(o))) {
                if !wind(&self.chart.wind).of.iter().any(|o| key.starts_with(o)) && !(w.id == "oboe" && self.chart.wind == "oboe-plate") {
                    self.turn(w.id);
                }
            }
        }
    }
    /// Another instrument; how charts look stays as it was.
    fn turn(&mut self, id: &str) {
        self.chart = Chart { show: self.chart.show, letters: self.chart.letters, mirror: self.chart.mirror, ..Chart::new(id) };
    }
    fn sym(&self) -> Result<Sym, String> {
        let name = self.name.trim();
        Ok(Sym { id: if name.is_empty() { PLAIN.into() } else { name.into() }, svg: Some(self.chart.clean()?), stand: Stand::Below, ..Default::default() })
    }
}
/// What a chart without a name of its own is called.
const PLAIN: &str = "Fingering";

impl App {
    /// The only thing selected is a fingering chart.
    pub fn chosen_chart(&self) -> Option<Sym> {
        let Sel::Items(v) = &self.sel else { return None };
        let [crate::draw::Elem::Mark { staff, bar, id }] = v[..] else { return None };
        match &self.s().cell(staff, bar).marks.iter().find(|m| m.id == id)?.kind {
            MarkKind::Symbol(x) if x.svg.as_ref().is_some_and(|s| Chart::of(s).is_some()) => Some(x.clone()),
            _ => None,
        }
    }
}

/// The instrument with all its keys, to click on.
fn board(ui: &mut Ui, t: &Theme, c: &mut Chart, sp: f32) {
    let w = wind(&c.wind);
    let side = if c.mirror { -1.0 } else { 1.0 };
    let b = w.all().fold([0.0f32, 0.0f32, 0.0f32, 0.0f32], |b, k| [b[0].min(k.x * side - k.w / 2.0), b[1].min(k.y - k.h / 2.0), b[2].max(k.x * side + k.w / 2.0), b[3].max(k.y + k.h / 2.0)]);
    let (area, _) = ui.allocate_exact_size(vec2(b[2] - b[0] + 0.5, b[3] - b[1] + 0.5) * sp, Sense::hover());
    let (paper, ink) = (Color32::from_rgb(252, 249, 240), Color32::from_rgb(20, 18, 16));
    ui.painter().rect_filled(area, 0.0, paper);
    let o = area.min + vec2(0.25 - b[0], 0.25 - b[1]) * sp;
    for k in w.all() {
        let r = Rect::from_center_size(o + vec2(k.x * side, k.y) * sp, vec2(k.w, k.h) * sp);
        let resp = ui.interact(r.expand(1.0), ui.id().with(("finger", &c.wind, k.id)), Sense::click());
        let now = c.keys.get(k.id).copied();
        let state = now.map_or("open", |p| PRESSES.iter().find(|x| x.0 == p).unwrap().2);
        resp.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, now.is_some(), format!("{}, {}", k.name, state.to_lowercase())));
        let round = k.w == k.h;
        if resp.clicked() {
            match now {
                None => _ = c.keys.insert(k.id.into(), Press::Closed),
                Some(Press::Closed) if round => _ = c.keys.insert(k.id.into(), Press::Half),
                _ => _ = c.keys.remove(k.id),
            }
        }
        resp.context_menu(|ui| {
            caption(ui, t, k.name);
            if ui.radio(now.is_none(), "Open").clicked() {
                c.keys.remove(k.id);
                ui.close_menu();
            }
            for (p, _, name) in PRESSES {
                if (p != Press::Rim || round) && ui.radio(now == Some(p), name).clicked() {
                    c.keys.insert(k.id.into(), p);
                    ui.close_menu();
                }
            }
            ui.separator();
            let force = c.force.get(k.id).copied();
            for (v, name) in [(Some(true), "Always show this key"), (None, "Show it as the others"), (Some(false), "Never show it")] {
                if ui.radio(force == v, name).clicked() {
                    match v {
                        Some(v) => _ = c.force.insert(k.id.into(), v),
                        None => _ = c.force.remove(k.id),
                    }
                    ui.close_menu();
                }
            }
        });
        // Keys that the picture leaves out are pale.
        let line = if c.seen(k) { ink } else { Color32::from_rgb(196, 190, 176) };
        let g = ui.painter();
        let round_by = r.width().min(r.height()) / 2.0;
        g.rect_filled(r, round_by, if resp.hovered() { Color32::from_rgb(240, 214, 200) } else { paper });
        match now {
            Some(Press::Closed | Press::Trill) => _ = g.rect_filled(r, round_by, ink),
            Some(Press::Half) => _ = g.with_clip_rect(Rect::from_min_max(r.min, pos2(r.center().x, r.max.y))).rect_filled(r, round_by, ink),
            Some(Press::Rim) => {
                g.rect_filled(r, round_by, ink);
                g.circle_filled(r.center(), round_by * 0.46, paper);
            }
            None => {}
        }
        g.rect_stroke(r, round_by, Stroke::new(if resp.has_focus() { 3.0_f32 } else { 1.6 }, if resp.has_focus() { t.red } else { line }), StrokeKind::Middle);
        if now == Some(Press::Trill) {
            g.text(r.center(), Align2::CENTER_CENTER, "tr", narrow(0.5 * sp), paper);
        }
        resp.on_hover_text(format!("{}: {}", k.name, state.to_lowercase()));
    }
}

/// The builder; true closes it.
pub fn window(ui: &mut Ui, app: &mut App, t: &Theme, k: &mut Fingers) -> bool {
    if !k.open {
        k.begin(app);
    }
    let high = (ui.ctx().screen_rect().height() - 290.0).clamp(220.0, 430.0);
    ui.horizontal_wrapped(|ui| {
        ui.label("Instrument");
        let mut to = None;
        ComboBox::from_id_salt("wind").selected_text(wind(&k.chart.wind).name).width(210.0).height(400.0).show_ui(ui, |ui| {
            for w in WINDS {
                if ui.selectable_label(w.id == k.chart.wind, w.name).clicked() {
                    to = Some(w.id);
                }
            }
        });
        if let Some(id) = to.filter(|id| *id != k.chart.wind) {
            k.turn(id);
        }
        if ui.add_enabled(!k.chart.keys.is_empty(), Button::new("Open all")).on_hover_text("Lift every finger").clicked() {
            k.chart.keys.clear();
        }
        if ui.button("Close the holes").on_hover_text("Put down every finger that has a hole of its own").clicked() {
            for q in wind(&k.chart.wind).all().filter(|q| q.when == Always) {
                k.chart.keys.insert(q.id.into(), Press::Closed);
            }
        }
    });
    ui.add_space(4.0);
    ui.horizontal_top(|ui| {
        let tall = ui.vertical(|ui| {
            ui.set_width(200.0);
            board(ui, t, &mut k.chart, (high / 10.7).min(40.0));
        }).response.rect.height().max(120.0);
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            caption(ui, t, "Keys in the picture");
            for (v, _, name, tip) in SHOWS {
                if ui.add_enabled(!k.chart.short(), RadioButton::new(k.chart.show == v, name)).on_hover_text(tip).clicked() {
                    k.chart.show = v;
                }
            }
            if wind(&k.chart.wind).left > 0 {
                ui.checkbox(&mut k.chart.letters, "Short form: dots and letters").on_hover_text("A column of six dots, with letters for the other keys that are pressed.");
            }
            ui.checkbox(&mut k.chart.mirror, "As the player sees it").on_hover_text("Changes left and right over.");
            ui.add_space(6.0);
            let mine: Vec<(String, Arc<str>)> = k.saved.iter().filter(|x| Chart::of(&x.1).is_some_and(|c| c.wind == k.chart.wind)).cloned().collect();
            if !mine.is_empty() {
                caption(ui, t, "Your fingerings");
                ScrollArea::vertical().id_salt("fingerings").max_height(high - 210.0).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for (n, svg) in mine {
                        let r = ui.add(SelectableLabel::new(k.name == n, n.as_str())).on_hover_text("Click to use it. Right-click to remove it.");
                        if r.clicked() {
                            k.chart = Chart::of(&svg).unwrap();
                            k.name = n.clone();
                        }
                        r.context_menu(|ui| {
                            if ui.button("Remove from your fingerings").clicked() {
                                k.doomed = Some(n.clone());
                                ui.close_menu();
                            }
                        });
                    }
                });
            }
        });
        // What goes into the score.
        if let Ok(x) = k.sym() {
            let r = Rect::from_min_max(pos2(ui.max_rect().right() - 130.0, ui.max_rect().top()), pos2(ui.max_rect().right(), ui.max_rect().top() + tall));
            ui.painter().rect_filled(r, 0.0, Color32::from_rgb(252, 249, 240));
            crate::symbols::paint_up_to(ui, &x, r.shrink(12.0), Color32::from_rgb(20, 18, 16), 26.0);
            ui.interact(r, ui.id().with("fingering-picture"), Sense::hover()).on_hover_text(format!("This goes into the score. {}", k.chart.spoken()));
        }
    });
    ui.label(RichText::new("Click a key to close it, and a round one again to half close it. Right-click for the rim, a trill, or to hide the key.").font(narrow(13.5)).color(t.dim));
    if let Some(n) = k.doomed.clone() {
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("Remove “{n}” from your fingerings? Scores that use it keep it."));
            if ui.button("Remove").clicked() {
                k.problem = art::forget(&n).err().unwrap_or_default();
                k.saved.retain(|x| x.0 != n);
                k.doomed = None;
            }
            if ui.button("Keep").clicked() {
                k.doomed = None;
            }
        });
    }
    if !k.problem.is_empty() {
        ui.label(RichText::new(&k.problem).color(t.red));
    }
    ui.horizontal_wrapped(|ui| {
        let r = ui.add(TextEdit::singleline(&mut k.name).hint_text("Name, if you like").desired_width(170.0));
        r.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, "Name of the fingering"));
        if ui.button(RichText::new(if k.editing { "Change it in the score" } else { "Place in the score" }).font(bold(14.0))).clicked() {
            match k.sym() {
                Ok(x) => {
                    app.dialog = None;
                    if k.editing {
                        app.change_symbols("Change fingering", |s, _| (s.id, s.svg) = (x.id.clone(), x.svg.clone()));
                    } else {
                        app.add_symbol(x);
                    }
                }
                Err(e) => k.problem = e,
            }
        }
        if ui.button("Save for later").on_hover_text("Keeps it in this window and among your own symbols, for every score").clicked() {
            let name = if k.name.trim().is_empty() { format!("{} fingering", wind(&k.chart.wind).name) } else { k.name.trim().to_string() };
            match k.chart.clean().and_then(|s| Ok((art::keep(&name, &s)?, s))) {
                Ok(x) => {
                    app.say(&format!("Saved {}", x.0));
                    k.name = x.0.clone();
                    k.saved.retain(|y| y.0 != x.0);
                    k.saved.push(x);
                    k.saved.sort_by_key(|x| x.0.to_lowercase());
                }
                Err(e) => k.problem = e,
            }
        }
        for (ext, label) in [("svg", "SVG…"), ("png", "PNG…")] {
            if ui.button(label).on_hover_text("Save the picture as a file").clicked() {
                let name = if k.name.trim().is_empty() { PLAIN } else { k.name.trim() };
                if let Some(p) = crate::commands::pick_save(name, ext, &ext.to_uppercase()) {
                    let r = k.sym().and_then(|x| if ext == "svg" { Ok(x.svg.unwrap().as_bytes().to_vec()) } else { png(&x) }).and_then(|d| crate::files::write_safely(&p, &d));
                    match r {
                        Ok(()) => app.say(&format!("Saved {}", p.display())),
                        Err(e) => k.problem = e,
                    }
                }
            }
        }
    });
    false
}
/// A sharp picture on white, for worksheets.
fn png(x: &Sym) -> Result<Vec<u8>, String> {
    const S: f32 = 60.0;
    let (items, [w, h]) = crate::symbols::outlines(x, 1.0, None);
    let p = Paint { ink: [0, 0, 0], paper: Some([255, 255, 255]), mark: &|_| None };
    raster(&items, S, -0.25, -0.25, ((w + 0.5) * S) as u32, ((h + 0.5) * S) as u32, &p).encode_png().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn chart(t: &str) -> Chart {
        Chart::parse(t).unwrap()
    }
    #[test]
    fn keys_have_names_of_their_own_and_dont_touch() {
        for w in WINDS {
            let v: Vec<&Key> = w.all().collect();
            for (i, a) in v.iter().enumerate() {
                assert!(a.id.chars().all(|c| c.is_ascii_alphanumeric()));
                for b in &v[i + 1..] {
                    assert!(a.id != b.id && a.name != b.name, "{} {}", w.id, a.id);
                    let (dx, dy) = ((a.x - b.x).abs() - (a.w + b.w) / 2.0, (a.y - b.y).abs() - (a.h + b.h) / 2.0);
                    // Round ends leave room at the corners.
                    assert!(dx > 0.04 || dy > 0.04 || (a.x - b.x).hypot(a.y - b.y) > (a.w.max(a.h) + b.w.max(b.h)) / 2.0 + 0.04, "{}: {} touches {}", w.id, a.name, b.name);
                }
            }
        }
    }
    #[test]
    fn a_chart_can_be_opened_again() {
        for w in WINDS {
            for short in [false, true] {
                let mut c = Chart::new(w.id);
                (c.letters, c.mirror, c.show) = (short, short, Show::All);
                for (k, p) in w.all().zip(PRESSES.iter().cycle()) {
                    c.keys.insert(k.id.into(), p.0);
                }
                c.force.insert(w.keys[0].id.into(), false);
                let svg = c.clean().unwrap();
                assert_eq!(Chart::of(&svg), Some(c), "{}", w.id);
                // Nothing is lost when it goes through a file.
                assert_eq!(art::import(&svg).unwrap().0, svg);
            }
        }
        assert!(Chart::of("<svg/>").is_none() && Chart::parse("kazoo s").is_none());
    }
    #[test]
    fn pictures_for_the_eye() {
        let Ok(dir) = std::env::var("FINGERS") else { return };
        let mut all: Vec<Chart> = WINDS.iter().map(|w| Chart { show: Show::All, ..Chart::new(w.id) }).collect();
        all.extend(["flute s th:c l1:c l2:c l3:c r1:c dt:c", "oboe ul o3:c o1:c l1:c l2:c l3:c b:c r1:c r2:c r3:h c:c f:c", "oboe u o3:c l1:h l2:c l3:c bb:c r1:c r2:r r3:h c:c", "clarinet slm rg:c th:c l1:c l2:t l3:c gs:t s1:c f:c", "sax s oc:c l1:c l2:c l3:c gs:t r1:c r2:t"].map(chart));
        for (i, c) in all.iter().enumerate() {
            std::fs::write(format!("{dir}/{i:02}.png"), png(&Sym { svg: Some(c.clean().unwrap()), ..Default::default() }).unwrap()).unwrap();
        }
        // A score with everyday fingerings, in several forms.
        use crate::model::*;
        let mut s = crate::edit::blank("Fingering charts", "", &["flute", "oboe", "clarinet-bb", "alto-sax"], 2, TimeSig::new(4, 4), 0, 60.0);
        for (st, music, charts) in [
            (0, "c5:h d5:h | g5:w", ["flute s l1:c eb:c", "flute s th:c l2:c l3:c r1:c r2:c r3:c", "flute s th:c l1:c l2:c l3:c eb:c"]),
            (1, "d5:h a5:h | b3:w", ["oboe ul l1:h l2:c l3:c r1:c r2:c r3:c", "oboe ul o2:c l1:c l2:c", "oboe ul l1:c l2:c l3:c r1:c r2:c r3:c b:c"]),
            (2, "a4:h bb4:h | d5:w", ["clarinet s rg:c th:c l1:c l2:c l3:c r1:c r2:c r3:c e:c", "clarinet s rg:c th:c l1:c l2:c l3:c r1:c r2:c r3:c f:c", "clarinet s rg:c th:c l1:c l2:c l3:c r1:c r2:c"]),
            (3, "f4:h g4:h | bb4:w", ["sax s oc:c l1:c l2:c l3:c r1:c r2:c r3:c", "sax u oc:c l1:c l2:c l3:c r1:c r2:c", "sax ul oc:c l1:c l2:c l3:c"]),
        ] {
            crate::sample::put_bars(&mut s, st, 0, 0, music);
            for ((bar, tick), c) in [(0, 0), (0, 2 * Q), (1, 0)].into_iter().zip(charts) {
                let x = Sym { id: PLAIN.into(), svg: Some(chart(c).clean().unwrap()), stand: Stand::Below, ..Default::default() };
                crate::act::put_mark(&mut s, st, bar, Mark { id: new_id(), tick, kind: MarkKind::Symbol(x), dx: 0.0, dy: 0.0, look: Default::default() });
            }
        }
        std::fs::write(format!("{dir}/Fingering charts.vwolf"), crate::files::to_text(&s)).unwrap();
    }
    #[test]
    fn charts_hang_under_their_notes_and_can_be_changed() {
        use crate::model::*;
        let mut s = crate::edit::blank("New", "", &["flute", "oboe"], 2, TimeSig::new(4, 4), 0, 60.0);
        crate::sample::put_bars(&mut s, 1, 0, 0, "c5+a5:h b3+f5+d6:h | c5:w");
        let mut a = App::new(Prefs::default(), true);
        a.open_score(s, None, true);
        let note = |a: &App, i: usize| crate::draw::Elem::Note { staff: 1, bar: 0, voice: 0, ev: a.s().cell(1, 0).voices[0][i].id, n: 0 };
        let mut k = Fingers::default();
        for (i, t) in ["oboe s l1:c l2:h", "oboe s o1:c l1:c ab:c c:c"].iter().enumerate() {
            a.select(Sel::Items(vec![note(&a, i)]));
            k.begin(&a);
            assert_eq!((k.chart.wind.as_str(), k.editing), ("oboe", false), "the instrument of the staff");
            k.chart = chart(t);
            a.add_symbol(k.sym().unwrap());
        }
        a.ensure_layout();
        // Both first holes are on one height, each under its own note, clear of the low B.
        let holes: Vec<[f32; 4]> = a.s().cell(1, 0).marks.iter().map(|m| {
            let MarkKind::Symbol(x) = &m.kind else { panic!() };
            let pic = crate::art::art(x.svg.as_ref().unwrap()).unwrap();
            let items: Vec<[f32; 4]> = a.layout.pages[0].items.iter().filter(|i| i.elem == Some(crate::draw::Elem::Mark { staff: 1, bar: 0, id: m.id })).map(|i| i.bb).collect();
            let sp = (items.iter().map(|b| b[3]).fold(f32::MIN, f32::max) - items.iter().map(|b| b[1]).fold(f32::MAX, f32::min)) / pic.h;
            let (x0, y0) = (items.iter().map(|b| b[0]).fold(f32::MAX, f32::min), items.iter().map(|b| b[1]).fold(f32::MAX, f32::min));
            let p = pic.axis.unwrap();
            [x0 + p[0] * sp, y0 + p[1] * sp, y0, sp]
        }).collect();
        assert!((holes[0][1] - holes[1][1]).abs() < 0.01, "{holes:?}");
        let low = a.layout.pages[0].items.iter().filter(|i| i.elem == Some(note(&a, 1))).map(|i| i.bb).fold([f32::MAX, 0.0, 0.0, 0.0], |m, b| [m[0].min(b[0]), 0.0, m[2].max(b[2]), m[3].max(b[3])]);
        assert!(holes[1][2] > low[3] && holes[1][0] > low[0] - 0.5 && holes[1][0] < low[2] + 0.5, "{holes:?} {low:?}");
        // A chart in the score opens as it is.
        assert!(a.chosen_chart().is_some());
        k.begin(&a);
        assert!(k.editing);
        assert_eq!(k.chart, chart("oboe s o1:c l1:c ab:c c:c"));
        let e = if let Sel::Items(v) = &a.sel { v[0] } else { panic!() };
        a.retype(e);
        assert_eq!(a.dialog, Some(Dialog::Fingers));
        let back = crate::files::from_text(&crate::files::to_text(a.s())).unwrap();
        assert_eq!(back.cell(1, 0).marks, a.s().cell(1, 0).marks);
    }
}
