//! Loba Cero, the instrument library of the VillaWolf Suite, playing the score. It is installed by
//! itself; here it is found, every player gets one of its instruments, and the notes of a
//! performance become keys and settings for it. What it can't play goes to Lobo Sounds.

use crate::clap::{Ev, Module, Plug, BLOCK};
use crate::lobo::read::{Ext, Family, Inst, Manner, Mute, Place, Way};
use crate::model::Score;
use crate::perform::{Hit, Performance};
use crate::strings::{Join, Tone};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const FILE: &str = "loba-cero.clap";
const ID: &str = "org.villawolf.loba-cero";
/// A player's choice in the mixer that means Lobo Sounds.
pub const NOT: &str = "-";

// Its settings, by number.
const TECHNIQUE: u32 = 10;
const BASS_WAY: u32 = 179;
const GUITAR_WAY: u32 = 191;
const WHO: u32 = 215;
const WAY: u32 = 216;
const JOINED: u32 = 220;
const VIBRATO: u32 = 222;
const BOW: u32 = 225;
const MUTE: u32 = 226;

/// Where music programs look for CLAP plugins.
fn places() -> Vec<PathBuf> {
    let var = |n: &str| std::env::var_os(n).map(PathBuf::from);
    let mut v: Vec<PathBuf> = std::env::var_os("CLAP_PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    if cfg!(windows) {
        v.extend(var("LOCALAPPDATA").map(|p| p.join("Programs").join("Common").join("CLAP")));
        v.extend(var("COMMONPROGRAMFILES").map(|p| p.join("CLAP")));
    } else {
        v.extend(var("HOME").map(|p| p.join(".clap")));
        v.extend(["/usr/lib/clap".into(), "/usr/local/lib/clap".into()]);
    }
    v
}
fn within(dir: &Path, deep: u8) -> Option<PathBuf> {
    let file = dir.join(FILE);
    if file.is_file() {
        return Some(file);
    }
    let list = std::fs::read_dir(dir).ok()?;
    let mut dirs: Vec<PathBuf> = list.flatten().map(|e| e.path()).filter(|p| deep > 0 && p.is_dir()).collect();
    dirs.sort();
    dirs.iter().find_map(|d| within(d, deep - 1))
}
/// The plugin on this computer: where the user says, or else where it is usually installed.
pub fn find(told: &str) -> Option<PathBuf> {
    if !told.is_empty() && Path::new(told).is_file() {
        return Some(told.into());
    }
    places().iter().find_map(|d| within(d, 2))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Engine {
    Players,
    Bass,
    Guitar,
    Drums,
    Other,
}
/// Somebody an instrument can be, and the keys they reach.
#[derive(Clone, Debug)]
pub struct Who {
    pub name: String,
    lo: u8,
    hi: u8,
    /// One person, who can join notes.
    alone: bool,
}
/// One instrument of the library, from its `card.txt`.
#[derive(Clone, Debug)]
pub struct Card {
    pub folder: String,
    pub name: String,
    pub about: String,
    pub kind: String,
    engine: Engine,
    pub who: Vec<Who>,
    /// In the order of their numbers, in small letters.
    ways: Vec<String>,
    /// Drums: the keys that have one.
    keys: Vec<u8>,
    /// Instruments of extended techniques: which keys have which, by its name.
    zones: Vec<(u8, u8, String)>,
}
impl Card {
    fn read(dir: &Path) -> Option<Card> {
        let text = std::fs::read_to_string(dir.join("card.txt")).ok()?;
        let all = |k: &str| -> Vec<String> { text.lines().filter_map(|l| l.split_once('=')).filter(|x| x.0.trim() == k).map(|x| x.1.trim().to_string()).collect() };
        let one = |k: &str| all(k).into_iter().next().unwrap_or_default();
        let engine = match one("engine").as_str() {
            "players" => Engine::Players,
            "bass" => Engine::Bass,
            "guitar" | "nylon" => Engine::Guitar,
            "drums" => Engine::Drums,
            _ => Engine::Other,
        };
        let range: Vec<u8> = one("keys").split_whitespace().filter_map(|n| n.parse().ok()).collect();
        let (lo, hi) = if let [a, b] = range[..] { (a, b) } else { (0, 127) };
        let mut who = vec![];
        if engine == Engine::Players {
            let from = one("from");
            let home = if from.is_empty() || from.contains(['/', '\\', ':', '.']) { dir.to_path_buf() } else { dir.with_file_name(from) };
            let list = std::fs::read_to_string(home.join("players.txt")).unwrap_or_default();
            let reach: Vec<(u8, u8)> = list.lines().filter_map(|l| l.strip_prefix("player ")).filter_map(|l| {
                let mut w = l.split_whitespace().map(|n| n.parse::<f32>().unwrap_or(0.0) as u8);
                Some((w.next()?, w.next()?))
            }).collect();
            for w in all("who") {
                let Some((name, list)) = w.split_once(':') else { continue };
                let who_in: Vec<(u8, u8)> = list.split_whitespace().filter_map(|n| reach.get(n.parse::<usize>().ok()?)).copied().collect();
                let low = who_in.iter().map(|r| r.0).min().unwrap_or(lo).max(lo);
                let high = who_in.iter().map(|r| r.1).max().unwrap_or(hi).min(hi);
                who.push(Who { name: name.trim().into(), lo: low, hi: high, alone: list.split_whitespace().count() == 1 });
            }
        }
        if who.is_empty() {
            who.push(Who { name: String::new(), lo, hi, alone: false });
        }
        let first = |s: &String| s.split_whitespace().next().unwrap_or_default().to_lowercase();
        let keys = if engine == Engine::Drums {
            let kit = std::fs::read_to_string(dir.join("kit.txt")).unwrap_or_default();
            kit.lines().filter_map(|l| l.strip_prefix("hit ")).flat_map(|l| l.split_whitespace().skip(7).filter_map(|n| n.parse().ok()).collect::<Vec<u8>>()).collect()
        } else {
            vec![]
        };
        let zones = all("zone").iter().filter_map(|z| {
            let (keys, rest) = z.split_once('|')?;
            let mut k = keys.split_whitespace().filter_map(|n| n.parse::<u8>().ok());
            Some((k.next()?, k.next()?, rest.split('|').next()?.trim().to_string()))
        }).filter(|z| z.0 <= z.1).collect();
        Some(Card { zones, folder: dir.file_name()?.to_str()?.into(), name: one("name"), about: one("about"), kind: one("kind"), engine, who, ways: all("way").iter().chain(&all("made")).map(first).collect(), keys })
    }
    fn way(&self, names: &[&str]) -> Option<usize> {
        names.iter().find_map(|n| self.ways.iter().position(|w| w == n))
    }
    fn reaches(&self, who: usize, key: u8) -> bool {
        match self.engine {
            Engine::Drums => self.keys.is_empty() || self.keys.contains(&key),
            _ => self.who.get(who).is_some_and(|w| (w.lo..=w.hi).contains(&key)),
        }
    }
}

/// An instrument, and who of its people: places in the library.
pub type Seat = (usize, usize);
/// The installed plugin and its instruments.
pub struct Library {
    /// None only in tests.
    module: Option<Arc<Module>>,
    pub cards: Vec<Card>,
}
/// Opens it once; later calls get the same.
pub fn library(path: &Path) -> Result<Arc<Library>, String> {
    static OPEN: Mutex<Option<(PathBuf, Arc<Library>)>> = Mutex::new(None);
    let mut open = OPEN.lock().map_err(|_| "it has stopped working")?;
    if let Some((_, l)) = open.as_ref().filter(|o| o.0 == path) {
        return Ok(l.clone());
    }
    let dir = path.parent().unwrap_or(Path::new(".")).join("instruments");
    let list = std::fs::read_dir(&dir).map_err(|_| "the instruments folder isn't next to it".to_string())?;
    let mut cards: Vec<Card> = list.flatten().filter_map(|e| Card::read(&e.path())).collect();
    cards.sort_by(|a, b| (&a.kind, &a.name, &a.folder).cmp(&(&b.kind, &b.name, &b.folder)));
    if cards.is_empty() {
        return Err("there are no instruments in its folder".into());
    }
    let l = Arc::new(Library { module: Some(Arc::new(Module::open(path, ID)?)), cards });
    *open = Some((path.to_path_buf(), l.clone()));
    Ok(l)
}
impl Library {
    /// What the mixer saves for a seat.
    pub fn code(&self, (c, w): Seat) -> String {
        let card = &self.cards[c];
        if card.who[w].name.is_empty() { card.folder.clone() } else { format!("{}|{}", card.folder, card.who[w].name) }
    }
    pub fn seat(&self, code: &str) -> Option<Seat> {
        let (folder, who) = code.split_once('|').unwrap_or((code, ""));
        let c = self.cards.iter().position(|c| c.folder == folder)?;
        Some((c, self.cards[c].who.iter().position(|w| w.name == who).unwrap_or(0)))
    }
    pub fn name(&self, (c, w): Seat) -> String {
        let card = &self.cards[c];
        if card.who[w].name.is_empty() { card.name.clone() } else { format!("{}: {}", card.name, card.who[w].name) }
    }
    /// The instruments that suit a player, best first.
    pub fn suit(&self, inst: Inst, m: &Manner, chair: u8) -> Vec<Seat> {
        use Inst::*;
        let second = chair % 2 == 1;
        let pick = |a: &'static str, b: &'static str| if second { b } else { a };
        let list: Vec<&str> = match inst {
            Piano => vec!["grand-piano", "upright-piano"],
            ElectricPiano => vec!["tine-piano", "reed-piano"],
            Celesta => vec!["snow-paws|Celesta"],
            Glockenspiel => vec!["dem-bones|Glocken"],
            Vibraphone => vec!["dem-bones|Vibes"],
            Marimba => vec!["dem-bones|Marimba"],
            Xylophone => vec!["dem-bones|Xylophone"],
            TubularBells => vec!["dem-bones|Chimes"],
            Harp => vec!["moon-harp|Harp"],
            Timpani => vec!["the-hunters|Timpani"],
            Violin => vec![pick("pack-of-four|Violin 1", "pack-of-four|Violin 2")],
            Viola => vec!["pack-of-four|Viola"],
            Cello => vec!["pack-of-four|Cello"],
            Contrabass if m.jazz => vec!["walkin-wolf", "low-growl|Solo bass"],
            Contrabass => vec!["low-growl|Solo bass", "walkin-wolf"],
            Violins => vec!["howlharmonic-2-strings|Violins"],
            Violas => vec!["howlharmonic-2-strings|Violas"],
            Cellos => vec!["howlharmonic-2-strings|Cellos"],
            Contrabasses => vec!["howlharmonic-2-strings|Basses"],
            Flute => vec![pick("small-bird|Flute", "small-bird|Flute 2")],
            Piccolo => vec!["small-bird|Piccolo"],
            Oboe => vec![pick("sitting-duck|Oboe", "sitting-duck|Oboe 2")],
            CorAnglais => vec!["sitting-duck|Cor anglais"],
            Clarinet => vec![pick("cool-cat|Clarinet", "cool-cat|Clarinet 2")],
            BassClarinet => vec!["cool-cat|Bass clarinet"],
            Bassoon => vec![pick("grumpy-grandpa|Bassoon", "grumpy-grandpa|Bassoon 2")],
            Contrabassoon => vec!["grumpy-grandpa|Contra"],
            AltoSax => vec!["horn-to-be-wild|Alto sax"],
            TenorSax => vec!["horn-to-be-wild|Tenor sax"],
            BaritoneSax => vec!["horn-to-be-wild|Baritone"],
            Horn => vec![pick("wolf-call|Solo horn", "wolf-call|Horn 2")],
            Trumpet if m.jazz => vec!["horn-to-be-wild|Trumpet"],
            Trumpet => vec![["top-dog|Trumpet", "top-dog|Trumpet 2", "top-dog|Trumpet 3"][chair as usize % 3]],
            Trombone if m.jazz => vec!["horn-to-be-wild|Trombone"],
            Trombone => vec!["heavy-breather|Trombone"],
            Tuba => vec!["heavy-breather|Tuba"],
            Organ => vec!["holy-howler|Full organ"],
            NylonGuitar => vec!["wolfgang"],
            SteelGuitar => vec!["timber-wolf"],
            ElectricGuitar if m.drive > 0.35 => vec!["rock-and-howl"],
            ElectricGuitar if m.jazz => vec!["after-howlers", "cry-wolf"],
            ElectricGuitar => vec!["cry-wolf"],
            ElectricBass => vec!["black-sheep", "pick-of-the-litter", "finger-bass-yr"],
            Drums if m.brush => vec!["brush-wolf"],
            Drums => vec!["howlitzer", "mangy-mutt"],
            // It has none of these.
            Harpsichord | SopranoSax | Recorder | Flugelhorn | Euphonium | Singer | Choir | Accordion | Bagpipe | Synth | Ukulele | Banjo | Mandolin => vec![],
        };
        // A name it doesn't know stands for an instrument that isn't there.
        list.into_iter().filter_map(|c| self.seat(c).filter(|s| self.code(*s) == c)).collect()
    }
    /// Its saved settings, as its own project files have them, with everything else as it comes.
    fn state(&self, (c, w): Seat) -> Vec<u8> {
        let card = &self.cards[c];
        let set: &[(u32, f64)] = if card.engine == Engine::Players { &[(WHO, w as f64)] } else { &[] };
        let mut b = b"LOBA".to_vec();
        b.extend(6u32.to_le_bytes());
        b.extend((set.len() as u32).to_le_bytes());
        for (id, v) in set {
            b.extend(id.to_le_bytes());
            b.extend(v.to_le_bytes());
        }
        b.extend((0..128u8).map(|n| match n {
            14..=21 => 226 + n,
            1 | 11 => 254,
            _ => 255,
        }));
        b.extend(card.folder.as_bytes());
        b.extend((card.folder.len() as u32).to_le_bytes());
        b
    }
    pub fn lane(&self, seat: Seat, rate: f32) -> Result<Box<Lane>, String> {
        let mut l = Lane::new(Plug::new(self.module.as_ref().ok_or("it isn't open")?, &self.state(seat), rate as f64)?);
        l.trim = 10f32.powf(trim(&self.code(seat)) / 20.0);
        Ok(Box::new(l))
    }
}

/// Decibels that bring an instrument to the loudness of the same one in Lobo Sounds, where the
/// difference is easy to hear. Measured with `real_loudness_of_instruments`.
fn trim(code: &str) -> f32 {
    match code.split('|').next().unwrap_or(code) {
        _ if code == "small-bird|Piccolo" => -10.0,
        "tine-piano" => 9.0,
        "reed-piano" => 10.0,
        "finger-bass-yr" => 3.0,
        "grand-piano" => 7.0,
        _ if code == "dem-bones|Vibes" => 11.0,
        _ if code == "howlharmonic-2-strings|Cellos" => 5.5,
        "cool-cat" | "small-bird" | "sitting-duck" => -6.0,
        "grumpy-grandpa" => -5.0,
        "heavy-breather" => 7.0,
        _ => 0.0,
    }
}

/// A player of the score, as far as choosing an instrument goes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub inst: Inst,
    pub chair: u8,
    /// The choice in the mixer: empty for an instrument that suits.
    pub choice: String,
}

/// The players of a score, in its order. Those of the same kind sit side by side.
pub fn parts(s: &Score) -> Vec<Part> {
    let all = crate::lobo::read::sections(s);
    let kinds: Vec<Inst> = s.players.iter().map(|p| Inst::of(&p.instr)).collect();
    s.players.iter().zip(&kinds).enumerate().map(|(i, (p, k))| {
        let chair = kinds[..i].iter().filter(|x| x.tutti() == k.tutti()).count() as u8;
        Part { inst: if all { k.tutti() } else { *k }, chair, choice: p.loba.clone() }
    }).collect()
}

/// One copy of an instrument: for a player, an instrument, and 0 for what is in tune with the
/// keys, else one of those that are turned to another pitch.
pub type LaneKey = (usize, Seat, u8);
/// Copies for one player that can be off the keys at once.
const OFF: u8 = 4;

/// What becomes of a note.
#[derive(Clone, Debug, PartialEq)]
pub enum Fate {
    /// Lobo Sounds plays it.
    Lobo,
    /// Part of the tremolo before it.
    Within,
    Play(Play),
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Play {
    pub lane: u16,
    pub key: u8,
    pub vel: f32,
    pub dur: f64,
    pub sets: Vec<(u32, f64)>,
    /// Half steps off the key, by part of the length.
    pub curve: Vec<(f32, f32)>,
    /// Loudness by part of the length, in decibels under the loudest.
    pub swell: Vec<(f32, f32)>,
    pub fade: i8,
}
/// How a performance is given to the instruments.
#[derive(Default, Debug)]
pub struct Plan {
    pub perf: Arc<Performance>,
    pub fates: Vec<Fate>,
}

/// The recording of an extended technique for this note: who has it, its key, and whether that is
/// the written one. Most are as they were recorded, so a higher note takes one further up.
fn special(lib: &Library, h: &Hit) -> Option<(Seat, u8, bool)> {
    use Ext::*;
    let m = &h.manner;
    // The instrument, and the lowest and highest note it is usually written for.
    let (folder, lo, hi) = match m.inst {
        Inst::Clarinet | Inst::BassClarinet => ("reed-between-the-howls", 50, 91),
        Inst::Oboe | Inst::CorAnglais => ("oh-boy", 52, 91),
        Inst::SopranoSax | Inst::AltoSax | Inst::TenorSax | Inst::BaritoneSax => ("sax-and-violence", 44, 86),
        Inst::Trombone => ("slide-show", 40, 74),
        Inst::Horn => ("horns-of-a-dilemma", 41, 77),
        Inst::Piano => ("grandmamas-insides", 21, 108),
        Inst::SteelGuitar | Inst::NylonGuitar | Inst::ElectricGuitar => ("skinned-steel", 40, 84),
        Inst::Banjo => ("banjo-unstrung", 48, 84),
        _ => return None,
    };
    let names: &[&str] = match m.ext {
        // A growl is the note itself, played another way.
        No | Growl => return None,
        Air => &["Only air", "Long wind", "Wind and tone", "Whistling wind"],
        AirIn => &["Breathe in", "Only air", "Long wind"],
        HalfAir => &["Wind and tone", "Only air"],
        Whistle => &["Whistling wind", "Top of the tree", "As high as it goes"],
        AirFlutter => &["Flutter, no reed", "Flutter of air", "Only air"],
        Sing => &["Sing and play", "Two at once", "Hum in the neck"],
        Multiphonic => &["Low multiphonic", "Buzzing", "Wavering chord", "Two at once"],
        Split => &["Split tone", "Between octaves", "Wavering chord"],
        Beating => &["Beating", "Wavering chord"],
        Highest => &["As high as it goes", "Top of the tree", "Squeals"],
        Slap => &["Slap tongue", "Mouthpiece pops"],
        Pop => &["Hand pop", "Mouthpiece pops"],
        Kiss => &["Kiss the reed", "Kisses"],
        Keys => &["Key thuds", "Just the valves"],
        Ram => &["Tongue thuds"],
        Speak => &["Talk into it", "It speaks"],
        Damped => &["Hand on the strings"],
        Sweep => &["Sweep the strings"],
        Frame => &["Boom"],
        Ebow => &["Magnet"],
        Scrape => &["Scrape with a card"],
        Nut => &["Above the nut"],
        Rub => &["Rub the body", "Rub the skin"],
        Tap => &["Ring the pot", "Tap"],
    };
    let c = lib.cards.iter().position(|c| c.folder == folder)?;
    let zones = &lib.cards[c].zones;
    let (a, b, _) = names.iter().find_map(|n| zones.iter().find(|z| z.2 == *n))?;
    // In these the keys are notes.
    if matches!(m.ext, Damped | Ebow) {
        return (*a..=*b).contains(&h.key).then_some(((c, 0), h.key, true));
    }
    let up = (h.key.clamp(lo, hi) - lo) as u32 * (b - a) as u32 / (hi - lo) as u32;
    Some(((c, 0), a + up as u8, false))
}
/// Where a note goes: its player's choice, or the first that suits, is there and has the key.
fn seat_of(lib: &Library, part: &Part, h: &Hit, gone: &HashSet<Seat>) -> Option<Seat> {
    if part.choice == NOT {
        return None;
    }
    let m = &h.manner;
    let fits = |s: &Seat| !gone.contains(s) && lib.cards[s.0].reaches(s.1, h.key);
    match lib.seat(&part.choice).filter(|_| !part.choice.is_empty()) {
        Some(s) => Some(s).filter(fits),
        None => lib.suit(m.inst, m, m.chair).into_iter().find(|s| fits(s)),
    }
}
/// Its settings for this note. `long`: a whole tremolo is one note.
fn sets(card: &Card, m: &Manner, tone: Tone, long: bool, joined: bool) -> Vec<(u32, f64)> {
    let way = |names: &[&str]| card.way(names).unwrap_or(0) as f64;
    match card.engine {
        Engine::Players => {
            let muted = m.mute != Mute::No && m.inst.family() != Family::Bowed;
            let w = match m.way {
                Way::Harm => way(&["chime"]),
                Way::Pizz | Way::Snap => way(&["pluck"]),
                Way::Short | Way::Legno => way(&["short"]),
                Way::Stroke if long => way(&["shiver"]),
                Way::Stroke => way(&["short"]),
                Way::Flutter => way(&["flutter"]),
                _ if m.ext == Ext::Growl => way(&["growl"]),
                _ if muted => way(&["cone"]),
                _ => way(&["long"]),
            };
            let mut v = vec![(WAY, w), (JOINED, joined as u8 as f64)];
            if m.inst.family() == Family::Bowed {
                v.push((BOW, match m.place { Place::Ord => 0.5, Place::Bridge => 0.95, Place::Board => 0.1, Place::Flaut => 0.0 }));
                v.push((MUTE, (m.mute != Mute::No) as u8 as f64));
            }
            if m.inst.sustains() {
                v.push((VIBRATO, (0.6 * m.vib as f64).clamp(0.0, 1.0)));
            }
            v
        }
        Engine::Bass | Engine::Guitar => {
            let w = match (tone, m.way) {
                (Tone::Harmonic, _) | (_, Way::Harm) => way(&["chime"]),
                (Tone::Mute | Tone::Dead | Tone::Knock, _) => way(&["mute", "chug", "ghost"]),
                (_, Way::Stroke) if long => way(&["tremolo", "flutter", "shiver"]),
                // A double bass is bowed unless the score says otherwise.
                (_, Way::Ord | Way::Flutter | Way::Stroke) if m.inst.family() == Family::Bowed => way(&["bow"]),
                (_, Way::Short) => way(&["short"]),
                (Tone::Bright, _) => way(&["bridge"]),
                _ => 0.0,
            };
            vec![(if card.engine == Engine::Bass { BASS_WAY } else { GUITAR_WAY }, w)]
        }
        Engine::Other if card.folder == "vsco-strings" => vec![(TECHNIQUE, match m.way {
            Way::Short | Way::Legno => 2.0,
            Way::Pizz | Way::Snap => 3.0,
            Way::Stroke if long => 4.0,
            _ => 0.0,
        })],
        _ => vec![],
    }
}
/// Decibels between two strengths of a note, from 0 to 1.
fn under(level: f32, top: f32) -> f32 {
    (36.0 * (level - top)).min(0.0)
}

/// Gives every note an instrument. `id` turns a copy into its number, and is asked for every copy
/// that is needed, also for players who have nothing to play yet.
pub fn plan(lib: &Library, perf: &Arc<Performance>, gone: &HashSet<Seat>, mut id: impl FnMut(LaneKey) -> u16) -> Plan {
    let hits = &perf.hits;
    let none = Part::default();
    // A player who was given to Lobo Sounds stays there.
    let ext: Vec<Option<(Seat, u8, bool)>> = hits.iter().map(|h| special(lib, h).filter(|x| !gone.contains(&x.0) && perf.parts.get(h.player).is_none_or(|p| p.choice != NOT))).collect();
    let seats: Vec<Option<Seat>> = hits.iter().zip(&ext).map(|(h, x)| if let Some(x) = x { Some(x.0) } else { seat_of(lib, perf.parts.get(h.player).unwrap_or(&none), h, gone) }).collect();
    for (i, p) in perf.parts.iter().enumerate() {
        let h = Hit { key: 60, manner: Manner { inst: p.inst, chair: p.chair, ..Default::default() }, ..Default::default() };
        let quiet = !hits.iter().any(|h| h.player == i);
        // Middle C may be out of reach, which doesn't matter here.
        let s = if p.choice == NOT { None } else { lib.seat(&p.choice).filter(|_| !p.choice.is_empty()).or_else(|| lib.suit(p.inst, &h.manner, p.chair).into_iter().find(|s| !gone.contains(s))) };
        if let Some(s) = s.filter(|s| quiet && !gone.contains(s)) {
            id((i, s, 0));
        }
    }
    let mut fates: Vec<Fate> = vec![Fate::Lobo; hits.len()];
    // The last stroke of a tremolo on each key, and where its one long note began.
    let mut rolls: HashMap<(usize, u16, u8), (f64, usize)> = HashMap::new();
    let mut before: HashMap<(usize, u16), usize> = HashMap::new();
    let mut lanes: HashMap<(usize, Seat), Vec<(f32, bool, f64)>> = HashMap::new();
    for (i, h) in hits.iter().enumerate() {
        let (Some(seat), m) = (seats[i], &h.manner) else { continue };
        let card = &lib.cards[seat.0];
        if let Some((_, key, false)) = ext[i] {
            // A chord of them is one sound.
            let same = hits[..i].iter().enumerate().rev().take_while(|o| h.at - o.1.at < 0.004).any(|(j, o)| (o.player, o.manner.line / 16) == (h.player, m.line / 16) && matches!(ext[j], Some((s, _, false)) if s == seat));
            fates[i] = if same { Fate::Within } else { Fate::Play(Play { lane: id((h.player, seat, 0)), key, vel: h.vel.clamp(0.02, 1.0), dur: h.dur, fade: h.fade, ..Default::default() }) };
            continue;
        }
        let rolled = m.way == Way::Stroke && card.way(&["shiver", "tremolo", "flutter"]).is_some();
        let mine = (h.player, m.line, h.key);
        if let Some((last, first)) = rolls.get_mut(&mine).filter(|r| rolled && h.at - r.0 < 0.14) {
            *last = h.at;
            let start = hits[*first].at;
            if let Fate::Play(p) = &mut fates[*first] {
                // Its strength is written down by the second here; parts of the length come later.
                p.swell.push(((h.at - start) as f32, h.vel));
                p.dur = h.at + h.dur - start;
            }
            fates[i] = Fate::Within;
            continue;
        }
        // Fast enough to be one?
        let long = rolled && hits[i + 1..].iter().take_while(|n| n.at - h.at < 0.14).any(|n| n.at > h.at && (n.player, n.manner.line, n.key) == mine && n.manner.way == Way::Stroke);
        let alone = !hits[..i].iter().rev().take_while(|o| h.at - o.at < 0.004).chain(hits[i + 1..].iter().take_while(|o| o.at - h.at < 0.004)).any(|o| o.player == h.player);
        let joined = m.legato && alone && card.who[seat.1].alone;
        let moves = h.curve.iter().any(|c| (c.1 - h.curve[0].1).abs() > 0.01);
        let off = h.curve.first().map_or(0.0, |c| c.1);
        let voice = (h.player, m.line / 16);
        // A slurred note goes on where the one before it ends.
        if let Some(o) = before.get(&voice).copied().filter(|_| m.legato && m.inst.sustains()) {
            if let Fate::Play(p) = &mut fates[o] {
                let gap = h.at - hits[o].at - p.dur;
                if gap.abs() < 0.2 && h.at > hits[o].at {
                    p.dur = h.at - hits[o].at + 0.03;
                }
            }
        }
        let extra = if !moves && off.abs() < 0.005 {
            0
        } else {
            let list = lanes.entry((h.player, seat)).or_default();
            // One that is at this pitch already, one that has been still for a moment, or a new one.
            let free = list.iter().position(|l| !moves && !l.1 && (l.0 - off).abs() < 0.005);
            let free = free.or_else(|| list.iter().position(|l| l.2 + 0.5 < h.at)).or_else(|| {
                (list.len() < OFF as usize).then(|| {
                    list.push((0.0, false, 0.0));
                    list.len() - 1
                })
            }).or_else(|| {
                let first = (0..list.len()).min_by(|a, b| list[*a].2.total_cmp(&list[*b].2))?;
                (list[first].2 < h.at + 0.03).then_some(first)
            });
            // So many pitches at once: Lobo Sounds has them all.
            let Some(n) = free else { continue };
            list[n] = (off, moves, list[n].2.max(h.at + h.dur));
            n as u8 + 1
        };
        let top = m.swell.iter().map(|s| s.1).fold(0.0, f32::max);
        let vel = if m.swell.is_empty() { h.vel } else { top };
        // A hammered or slid note is softer than a plucked one.
        let vel = vel * if h.join == Join::No { 1.0 } else { 0.7 };
        let swell = if long { vec![(0.0, h.vel)] } else if m.inst.sustains() { m.swell.iter().map(|s| (s.0, under(s.1, top))).collect() } else { vec![] };
        fates[i] = Fate::Play(Play { lane: id((h.player, seat, extra)), key: h.key, vel: vel.clamp(0.02, 1.0), dur: h.dur, sets: sets(card, m, h.tone, long, joined), curve: if extra == 0 { vec![] } else { h.curve.clone() }, swell, fade: h.fade });
        if long {
            rolls.insert(mine, (h.at, i));
        }
        before.insert(voice, i);
    }
    for (_, i) in rolls.into_values() {
        rolled(&mut fates[i]);
    }
    // Tremolos that were followed by another on the same key.
    for f in &mut fates {
        rolled(f);
    }
    Plan { perf: perf.clone(), fates }
}
/// Strokes by the second become one swell.
fn rolled(f: &mut Fate) {
    if let Fate::Play(p) = f {
        if p.swell.first().is_some_and(|s| s.1 > 0.0) {
            let top = p.swell.iter().map(|s| s.1).fold(0.0, f32::max);
            p.vel = top;
            let dur = p.dur as f32;
            p.swell.iter_mut().for_each(|s| *s = ((s.0 / dur).min(1.0), under(s.1, top)));
        }
    }
}

fn line_at(c: &[(f32, f32)], x: f32) -> f32 {
    let i = c.partition_point(|p| p.0 <= x);
    match (i.checked_sub(1).map(|i| c[i]), c.get(i)) {
        (Some(a), Some(b)) => a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0).max(1e-6),
        (Some(a), None) => a.1,
        (None, b) => b.map_or(0.0, |b| b.1),
    }
}

/// A copy of an instrument with the keys that are down.
pub struct Lane {
    plug: Plug,
    evs: Vec<Ev>,
    held: Vec<(u8, f64)>,
    sets: Vec<(u32, f64)>,
    curve: Vec<(f32, f32)>,
    swell: Vec<(f32, f32)>,
    fade: i8,
    /// The newest note: how long it has lasted, and how long it will.
    t: f64,
    len: f64,
    wheel: u16,
    gain: f32,
    trim: f32,
    /// Going silent: seconds left.
    stop: Option<f32>,
    /// Seconds without a sound.
    quiet: f32,
    dead: bool,
    /// What it has played ahead while it is turned to another pitch.
    ahead: Vec<[f32; 2]>,
    pos: f64,
}
const MIDDLE: u16 = 8192;
/// How far its Dynamics wheel goes down, in decibels.
const DOWN: f32 = 14.0;
/// Seconds until everything is still after a stop.
const STOP: f32 = 0.4;

impl Lane {
    fn new(plug: Plug) -> Lane {
        Lane { plug, evs: Vec::with_capacity(64), held: Vec::with_capacity(64), sets: Vec::with_capacity(8), curve: vec![], swell: vec![], fade: 0, t: 0.0, len: 0.0, wheel: MIDDLE, gain: 1.0, trim: 1.0, stop: None, quiet: 1.0, dead: false, ahead: Vec::with_capacity(BLOCK * 20), pos: 0.0 }
    }
    /// Press a key for so many seconds.
    pub fn note(&mut self, p: &Play, dur: f64) {
        if self.stop.is_some() {
            self.clear();
        }
        if let Some(i) = self.held.iter().position(|h| h.0 == p.key) {
            self.held.swap_remove(i);
            self.evs.push(Ev::Off(p.key));
        }
        for s in &p.sets {
            match self.sets.iter_mut().find(|x| x.0 == s.0) {
                Some(x) if x.1 == s.1 => continue,
                Some(x) => x.1 = s.1,
                None => self.sets.push(*s),
            }
            self.evs.push(Ev::Set(s.0, s.1));
        }
        self.evs.push(Ev::On(p.key, p.vel));
        self.held.push((p.key, dur));
        self.curve.clone_from(&p.curve);
        self.swell.clone_from(&p.swell);
        (self.fade, self.t, self.len) = (p.fade, 0.0, dur.max(0.01));
        // The note before may have ended in silence.
        self.gain = self.level().1;
    }
    /// The wheel and our own loudness for this moment.
    fn level(&self) -> (u16, f32) {
        let x = (self.t / self.len).min(1.0) as f32;
        let db = if self.swell.is_empty() { 0.0 } else { line_at(&self.swell, x) };
        let fade = match self.fade {
            0 => 1.0,
            1 => x,
            -1 => 1.0 - x,
            _ => 1.0 - (x * 2.0 - 1.0).abs(),
        };
        let stop = self.stop.map_or(1.0, |s| (s / STOP).clamp(0.0, 1.0));
        let wheel = MIDDLE as f32 * (1.0 + db.max(-DOWN) / DOWN);
        (wheel as u16, 10f32.powf((db + DOWN).min(0.0) / 20.0) * fade * stop)
    }
    /// Silence at once.
    pub fn clear(&mut self) {
        self.evs.clear();
        self.evs.push(Ev::Hush);
        self.held.clear();
        self.ahead.clear();
        (self.pos, self.stop, self.fade) = (0.0, None, 0);
        self.swell.clear();
    }
    /// Let go of everything.
    pub fn stop(&mut self) {
        self.evs.extend(self.held.drain(..).map(|h| Ev::Off(h.0)));
        self.stop.get_or_insert(STOP);
    }
    /// Adds up to `BLOCK` frames to `out`, this loud on the left and the right.
    pub fn render(&mut self, out: &mut [[f32; 2]], (l, r): (f32, f32), rate: f32) {
        let (l, r) = (l * self.trim, r * self.trim);
        let n = out.len().min(BLOCK);
        let secs = n as f32 / rate;
        let evs = &mut self.evs;
        self.held.retain_mut(|h| {
            h.1 -= secs as f64;
            if h.1 <= 0.0 {
                evs.push(Ev::Off(h.0));
            }
            h.1 > 0.0
        });
        if self.dead || self.evs.is_empty() && self.held.is_empty() && self.quiet > 0.5 {
            self.evs.clear();
            self.stop = None;
            return;
        }
        self.t += secs as f64;
        let was = self.gain;
        let (wheel, gain) = self.level();
        self.gain = gain;
        if wheel != self.wheel {
            self.wheel = wheel;
            self.evs.push(Ev::Midi([0xE0, (wheel & 127) as u8, (wheel >> 7) as u8]));
        }
        let mut most = 0.0f32;
        let mut put = |i: usize, x: [f32; 2]| {
            let g = was + (gain - was) * (i + 1) as f32 / n as f32;
            most = most.max(x[0].abs()).max(x[1].abs());
            out[i][0] += x[0] * g * l;
            out[i][1] += x[1] * g * r;
        };
        if self.curve.is_empty() && self.ahead.is_empty() {
            self.dead = !self.plug.run(&self.evs, n);
            self.evs.clear();
            for i in 0..n {
                put(i, [self.plug.left()[i], self.plug.right()[i]]);
            }
        } else {
            let bend = if self.curve.is_empty() { 0.0 } else { line_at(&self.curve, (self.t / self.len).min(1.0) as f32) };
            let step = 2f64.powf(bend as f64 / 12.0);
            for i in 0..n {
                let at = self.pos as usize;
                while self.ahead.len() < at + 4 && !self.dead {
                    self.dead = !self.plug.run(&self.evs, BLOCK);
                    self.evs.clear();
                    self.ahead.extend(self.plug.left().iter().zip(self.plug.right()).map(|x| [*x.0, *x.1]));
                }
                let Some(p) = self.ahead.get(at..at + 4) else { break };
                let x = (self.pos - at as f64) as f32;
                put(i, [0, 1].map(|s| {
                    let (a, b, c, d) = (p[0][s], p[1][s], p[2][s], p[3][s]);
                    b + 0.5 * x * (c - a + x * (2.0 * a - 5.0 * b + 4.0 * c - d + x * (3.0 * (b - c) + d - a)))
                }));
                self.pos += step;
            }
            let done = (self.pos as usize).min(self.ahead.len());
            self.ahead.drain(..done);
            self.pos -= done as f64;
        }
        self.quiet = if most < 1e-5 { self.quiet + secs } else { 0.0 };
        if let Some(s) = &mut self.stop {
            *s -= secs;
            if *s <= 0.0 {
                self.clear();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A library with these cards, as the real one has them, without a plugin.
    fn shelf() -> Library {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("villawolf-loba-{}-{n}", std::process::id()));
        let put = |folder: &str, file: &str, text: &str| {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
            std::fs::write(dir.join(folder).join(file), text).unwrap();
        };
        put("pack-of-four", "card.txt", "name = Pack of Four\nkind = Strings\nengine = players\nkeys = 36 96\nwho = Quartet: 0 1\nwho = Violin 1: 1\nwho = Cello: 0\nway = long Long\nway = short Short\nway = pluck Pluck\nway = shiver Shiver\nmade = chime Chime\n");
        put("pack-of-four", "players.txt", "set x\nplayer 36 81 0.3 1 0\nplayer 55 100 0 1 0\n");
        put("small-bird", "card.txt", "name = Small Bird\nkind = Orchestra\nengine = players\nfrom = winds\nkeys = 48 108\nwho = Flute: 0\nway = long Long\nway = short Short\nmade = flutter Flutter\n");
        put("winds", "players.txt", "player 59 98 0 0 3\n");
        put("reed-between-the-howls", "card.txt", "name = Reed Between the Howls\nkind = Techniques\nkeys = 36 95\nzone = 36 47 | Only air | How. | Sign.\nzone = 72 83 | Slap tongue | How. | Sign.\n");
        put("grandmamas-insides", "card.txt", "name = Grandmama's Insides\nkind = Techniques\nkeys = 33 93\nzone = 46 78 | Hand on the strings | How. | Sign.\n");
        put("howlitzer", "card.txt", "name = Howlitzer\nkind = Drums\nengine = drums\n");
        put("howlitzer", "kit.txt", "hit kick 0 0 0.006 0 0.00 0 36 35\nhit snare 1 0 0.006 0 0 0 38\n");
        let mut cards: Vec<Card> = std::fs::read_dir(&dir).unwrap().flatten().filter_map(|e| Card::read(&e.path())).collect();
        cards.sort_by(|a, b| a.name.cmp(&b.name));
        std::fs::remove_dir_all(&dir).unwrap();
        Library { module: None, cards }
    }
    fn plan_of(lib: &Library, hits: Vec<Hit>, parts: Vec<Part>) -> (Vec<Fate>, Vec<LaneKey>) {
        let mut keys = vec![];
        let p = Performance { hits, parts, ..Default::default() };
        let f = plan(lib, &Arc::new(p), &HashSet::new(), |k| {
            keys.iter().position(|x| *x == k).unwrap_or_else(|| {
                keys.push(k);
                keys.len() - 1
            }) as u16
        }).fates;
        (f, keys)
    }
    fn violin(at: f64, dur: f64, key: u8) -> Hit {
        Hit { at, dur, key, vel: 0.5, manner: Manner { inst: Inst::Violin, vib: 1.0, ..Default::default() }, ..Default::default() }
    }
    fn part(inst: Inst, choice: &str) -> Vec<Part> {
        vec![Part { inst, chair: 0, choice: choice.into() }]
    }
    fn played(f: &Fate) -> &Play {
        match f {
            Fate::Play(p) => p,
            f => panic!("{f:?}"),
        }
    }
    fn set(p: &Play, id: u32) -> Option<f64> {
        p.sets.iter().find(|s| s.0 == id).map(|s| s.1)
    }

    #[test]
    fn cards_are_read() {
        let l = shelf();
        assert_eq!(l.cards.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Grandmama's Insides", "Howlitzer", "Pack of Four", "Reed Between the Howls", "Small Bird"]);
        let s = l.seat("pack-of-four|Violin 1").unwrap();
        assert_eq!((l.code(s), l.name(s)), ("pack-of-four|Violin 1".into(), "Pack of Four: Violin 1".into()));
        let c = &l.cards[s.0];
        assert!(c.reaches(s.1, 55) && !c.reaches(s.1, 54) && c.who[s.1].alone && !c.who[0].alone);
        // Who plays comes from the folder the card names.
        let f = l.seat("small-bird|Flute").unwrap();
        assert!(l.cards[f.0].reaches(0, 59) && !l.cards[f.0].reaches(0, 58));
        assert!(l.cards[1].reaches(0, 36) && l.cards[1].reaches(0, 35) && !l.cards[1].reaches(0, 49));
    }
    #[test]
    fn players_get_what_suits_or_what_they_choose() {
        let l = shelf();
        let (f, k) = plan_of(&l, vec![violin(0.0, 1.0, 60), violin(1.0, 1.0, 50)], part(Inst::Violin, ""));
        assert_eq!(k, [(0, l.seat("pack-of-four|Violin 1").unwrap(), 0)]);
        assert!(matches!(f[0], Fate::Play(_)) && f[1] == Fate::Lobo, "a note below the violin");
        let (f, k) = plan_of(&l, vec![violin(0.0, 1.0, 60)], part(Inst::Violin, NOT));
        assert!(f[0] == Fate::Lobo && k.is_empty());
        let (_, k) = plan_of(&l, vec![violin(0.0, 1.0, 60)], part(Inst::Violin, "small-bird|Flute"));
        assert_eq!(k[0].1, l.seat("small-bird|Flute").unwrap());
        // Nobody here sings; a player without notes still gets an instrument for writing some.
        let (_, k) = plan_of(&l, vec![], vec![Part { inst: Inst::Singer, ..Default::default() }, Part { inst: Inst::Flute, ..Default::default() }]);
        assert_eq!(k, [(1, l.seat("small-bird|Flute").unwrap(), 0)]);
    }
    #[test]
    fn techniques_become_ways() {
        let l = shelf();
        let with = |f: &dyn Fn(&mut Manner)| {
            let mut h = violin(0.0, 1.0, 72);
            f(&mut h.manner);
            played(&plan_of(&l, vec![h], part(Inst::Violin, "")).0[0]).clone()
        };
        assert_eq!(set(&with(&|_| {}), WAY), Some(0.0));
        assert_eq!(set(&with(&|m| m.way = Way::Short), WAY), Some(1.0));
        assert_eq!(set(&with(&|m| m.way = Way::Pizz), WAY), Some(2.0));
        assert_eq!(set(&with(&|m| m.way = Way::Harm), WAY), Some(4.0));
        assert_eq!(set(&with(&|m| m.place = Place::Bridge), BOW), Some(0.95));
        assert_eq!(set(&with(&|m| m.mute = Mute::Sord), MUTE), Some(1.0));
        assert_eq!(set(&with(&|m| m.vib = 0.0), VIBRATO), Some(0.0));
    }
    #[test]
    fn extended_techniques_take_their_recordings() {
        let l = shelf();
        let hit = |inst, ext, key| Hit { key, dur: 1.0, vel: 0.5, manner: Manner { inst, ext, ..Default::default() }, ..Default::default() };
        let key = |inst, ext, key| match &plan_of(&l, vec![hit(inst, ext, key)], part(inst, "")).0[0] {
            Fate::Play(p) => Some(p.key),
            _ => None,
        };
        // Low notes take the first of their recordings and high ones the last.
        assert_eq!([50, 70, 91].map(|k| key(Inst::Clarinet, Ext::Air, k)), [Some(36), Some(41), Some(47)]);
        assert_eq!(key(Inst::Clarinet, Ext::Slap, 91), Some(83));
        assert_eq!(key(Inst::Clarinet, Ext::Kiss, 60), None, "not recorded");
        // Here every key is its own note, as far as they go.
        assert_eq!([60, 90].map(|k| key(Inst::Piano, Ext::Damped, k)), [Some(60), None]);
        // A chord is one sound, and a player given to Lobo Sounds stays there.
        let two = || vec![hit(Inst::Clarinet, Ext::Air, 60), hit(Inst::Clarinet, Ext::Air, 67)];
        let (f, k) = plan_of(&l, two(), part(Inst::Clarinet, ""));
        assert!(matches!(f[0], Fate::Play(_)) && f[1] == Fate::Within && k.len() == 1);
        assert_eq!(plan_of(&l, two(), part(Inst::Clarinet, NOT)).0, [Fate::Lobo, Fate::Lobo]);
    }
    #[test]
    fn a_tremolo_is_one_note_and_slow_strokes_are_not() {
        let l = shelf();
        let strokes = |gap: f64| (0..8).map(|i| {
            let mut h = violin(i as f64 * gap, gap, 64);
            (h.manner.way, h.vel) = (Way::Stroke, 0.3 + i as f32 * 0.05);
            h
        }).collect::<Vec<_>>();
        let (f, _) = plan_of(&l, strokes(0.06), part(Inst::Violin, ""));
        let p = played(&f[0]);
        assert!(f[1..].iter().all(|f| *f == Fate::Within));
        assert!((p.dur - 0.48).abs() < 1e-6 && set(p, WAY) == Some(3.0) && (p.vel - 0.65).abs() < 1e-6);
        assert!(p.swell[0].1 < -10.0 && p.swell.last().unwrap().1 == 0.0, "{:?}", p.swell);
        let (f, _) = plan_of(&l, strokes(0.25), part(Inst::Violin, ""));
        assert!(f.iter().all(|f| matches!(f, Fate::Play(p) if set(p, WAY) == Some(1.0))));
    }
    #[test]
    fn slurs_join_and_microtones_get_copies_of_their_own() {
        let l = shelf();
        let mut b = violin(1.0, 0.9, 62);
        b.manner.legato = true;
        let (f, _) = plan_of(&l, vec![violin(0.0, 0.92, 60), b], part(Inst::Violin, ""));
        assert!((played(&f[0]).dur - 1.03).abs() < 1e-6 && set(played(&f[1]), JOINED) == Some(1.0));
        let at = |at: f64, c: f32| Hit { curve: if c == 0.0 { vec![] } else { vec![(0.0, c)] }, ..violin(at, 1.0, 60) };
        let (f, k) = plan_of(&l, vec![at(0.0, 0.0), at(0.0, 0.5), at(1.0, 0.5), at(1.0, -0.5), at(5.0, 0.25)], part(Inst::Violin, ""));
        let lanes: Vec<u16> = f.iter().map(|f| played(f).lane).collect();
        assert_eq!(lanes, [0, 1, 1, 2, 1], "the same pitch shares a copy, and one that is still is turned again");
        assert_eq!(k.iter().map(|k| k.2).collect::<Vec<_>>(), [0, 1, 2]);
        // More pitches at once than there are copies.
        let (f, _) = plan_of(&l, (1..7).map(|i| at(0.0, i as f32 / 10.0)).collect(), part(Inst::Violin, ""));
        assert_eq!(f.iter().filter(|f| **f == Fate::Lobo).count(), 2);
    }

    fn loud(x: &[f32]) -> f32 {
        10.0 * (x.iter().map(|x| x * x).sum::<f32>() / x.len() as f32 + 1e-12).log10()
    }
    /// With the real plugin: LOBA=/path/to/loba-cero.clap cargo test real_ -- --nocapture.
    /// PICTURES of it: LOBA_OUT=dir writes what was heard as WAV.
    fn heard(seat: &str, play: &[(f64, Play)], secs: f32) -> Option<Vec<f32>> {
        let l = library(Path::new(&std::env::var("LOBA").ok()?)).unwrap();
        let rate = 48000.0;
        let mut lane = l.lane(l.seat(seat).unwrap(), rate).unwrap();
        let mut out = vec![];
        let mut next = play.iter().peekable();
        while (out.len() as f32) < secs * rate {
            while let Some(p) = next.next_if(|p| p.0 <= out.len() as f64 / rate as f64) {
                lane.note(&p.1, p.1.dur);
            }
            let mut b = [[0.0; 2]; BLOCK];
            lane.render(&mut b, (0.5, 0.5), rate);
            out.extend(b.iter().map(|x| x[0] + x[1]));
        }
        Some(out)
    }
    /// How far a sound is from a key, in cents: the time after which it repeats itself best, looked
    /// for within half an octave. Strong overtones don't mislead this.
    fn cents(x: &[f32], key: f32) -> f32 {
        let want = 48000.0 / (440.0 * 2f32.powf((key - 69.0) / 12.0));
        let (lo, hi) = ((want / 1.4) as usize, (want * 1.4) as usize + 2);
        let n = (x.len() - hi).min(24000);
        let like = |lag: usize| {
            let (mut a, mut b, mut c) = (0.0f64, 1e-12f64, 1e-12f64);
            for (p, q) in x[..n].iter().zip(&x[lag..]) {
                a += (p * q) as f64;
                b += (p * p) as f64;
                c += (q * q) as f64;
            }
            (a / (b * c).sqrt()) as f32
        };
        let l: Vec<f32> = (lo..=hi).map(like).collect();
        let i = (1..l.len() - 1).max_by(|a, b| l[*a].total_cmp(&l[*b])).unwrap();
        // The top of the curve through the best and its neighbours.
        let part = 0.5 * (l[i - 1] - l[i + 1]) / (l[i - 1] - 2.0 * l[i] + l[i + 1]);
        1200.0 * (want / ((lo + i) as f32 + part)).log2()
    }
    #[test]
    fn pitch_is_measured_through_overtones() {
        for key in [45.0f32, 69.3, 88.0] {
            let hz = 440.0 * 2f32.powf((key - 69.0) / 12.0);
            let x: Vec<f32> = (0..30000).map(|i| (1..6).map(|h| [0.2, 0.5, 0.9, 0.4, 0.3][h - 1] * (std::f32::consts::TAU * (hz * h as f32 * i as f32 / 48000.0).fract()).sin()).sum()).collect();
            assert!(cents(&x, key).abs() < 3.0, "{key}: {}", cents(&x, key));
        }
    }
    #[test]
    fn real_notes_are_in_tune_and_follow_the_score() {
        let p = |key, curve: Vec<(f32, f32)>| Play { key, vel: 0.7, dur: 1.5, curve, ..Default::default() };
        let part = |x: &[f32], a: f32, b: f32| x[(a * 48000.0) as usize..(b * 48000.0) as usize].to_vec();
        // Quarter tones, and silence afterwards.
        for c in [0.0, 0.5, -0.25] {
            let Some(x) = heard("finger-bass-yr", &[(0.0, p(45, if c == 0.0 { vec![] } else { vec![(0.0, c)] }))], 3.5) else { return };
            let (off, on, after) = (cents(&part(&x, 0.4, 1.4), 45.0 + c), loud(&part(&x, 0.2, 1.4)), loud(&part(&x, 3.0, 3.4)));
            println!("bass {c}: {off:.1} cents off, {on:.1} dB, afterwards {after:.1} dB");
            assert!(off.abs() < 12.0 && on > -50.0 && after < -75.0);
        }
        // A real violin needs its recordings, or something in their place.
        let l = library(Path::new(&std::env::var("LOBA").unwrap())).unwrap();
        if l.lane(l.seat("pack-of-four|Violin 1").unwrap(), 48000.0).is_err() {
            return println!("no violin here");
        }
        let v = |play: &[(f64, Play)], secs| heard("pack-of-four|Violin 1", play, secs).unwrap();
        let x = v(&[(0.0, Play { dur: 3.0, ..p(69, vec![(0.0, 0.0), (0.33, 0.0), (0.66, 7.0), (1.0, 7.0)]) })], 3.5);
        let (a, b) = (cents(&part(&x, 0.3, 0.95), 69.0), cents(&part(&x, 2.1, 2.9), 76.0));
        println!("slide: begins {a:.1} and ends {b:.1} cents off");
        assert!(a.abs() < 15.0 && b.abs() < 15.0);
        let soft = loud(&part(&v(&[(0.0, Play { vel: 0.2, ..p(69, vec![]) })], 2.0), 0.3, 1.3));
        let hard = loud(&part(&v(&[(0.0, Play { vel: 0.9, ..p(69, vec![]) })], 2.0), 0.3, 1.3));
        let x = v(&[(0.0, Play { vel: 0.9, dur: 3.0, swell: vec![(0.0, -24.0), (1.0, 0.0)], ..p(69, vec![]) })], 3.5);
        let (c0, c1) = (loud(&part(&x, 0.2, 0.5)), loud(&part(&x, 2.5, 2.9)));
        println!("p {soft:.1}, f {hard:.1} dB; crescendo from {c0:.1} to {c1:.1} dB");
        assert!(hard > soft + 6.0 && c1 > c0 + 12.0);
        // Two slurred notes: no gap between them.
        let tied = [(0.0, Play { dur: 1.03, sets: vec![(JOINED, 1.0)], ..p(69, vec![]) }), (1.0, Play { dur: 1.0, sets: vec![(JOINED, 1.0)], ..p(71, vec![]) })];
        let x = v(&tied, 2.5);
        let least = (0..20).map(|i| loud(&part(&x, 0.9 + i as f32 * 0.02, 0.92 + i as f32 * 0.02))).fold(0.0, f32::min);
        println!("slur: {:.1} dB, at the join at least {least:.1} dB", loud(&part(&x, 0.3, 0.8)));
        assert!(least > loud(&part(&x, 0.3, 0.8)) - 7.0);
        for (n, name) in ["long", "short", "pluck", "shiver", "chime"].iter().enumerate() {
            let x = v(&[(0.0, Play { sets: vec![(WAY, n as f64)], ..p(74, vec![]) })], 2.0);
            println!("{name}: {:.1} dB, then {:.1} dB", loud(&part(&x, 0.05, 0.25)), loud(&part(&x, 1.0, 1.4)));
        }
    }
    /// Whole scores through both, so that changing from one to the other changes little in loudness.
    /// LOBA_OUT=dir also writes them.
    #[test]
    fn real_scores_are_as_loud_as_with_lobo_sounds() {
        use crate::{lobo::room::Room, perform::perform_as, sound::{wav, Channel, Choice}};
        let Ok(at) = std::env::var("LOBA") else { return };
        // LOBA_SCORE: another score, as MusicXML.
        let s = std::env::var("LOBA_SCORE").map_or_else(|_| crate::sample::sample(), |f| crate::musicxml::import(&std::fs::read(f).unwrap()).unwrap().0);
        let p = Arc::new(perform_as(&s, true));
        let mix = || vec![Channel { gain: 1.0, pan: 0.0 }; s.players.len()];
        for (name, with) in [("lobo", Choice { lobo: Some(Room::default()), loba: None }), ("loba", Choice { lobo: Some(Room::default()), loba: Some(at.into()) })] {
            let t = std::time::Instant::now();
            let w = wav(p.clone(), mix(), 0.8, with.clone());
            let took = t.elapsed();
            let x: Vec<f32> = w[44..].chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
            println!("{name}: {:?}, {:.1} dB, {:.1} s of music, {:?}", s.players.iter().map(|p| p.instr.name.clone()).collect::<Vec<_>>(), loud(&x), p.len, took);
            if let Ok(d) = std::env::var("LOBA_OUT") {
                std::fs::write(Path::new(&d).join(format!("{name}.wav")), &w).unwrap();
            }
            assert!(loud(&x) > -50.0);
            // Each player alone: where a difference comes from.
            for (i, q) in s.players.iter().enumerate() {
                let solo = (0..s.players.len()).map(|k| Channel { gain: (k == i) as u8 as f32, pan: 0.0 }).collect();
                let w = wav(p.clone(), solo, 0.8, with.clone());
                let x: Vec<f32> = w[44..].chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
                println!("  {} alone: {:.1} dB", q.instr.name, loud(&x));
            }
        }
    }
    /// One instrument after the other, to find how much louder or softer it is than in Lobo Sounds.
    /// Where the two engines differ: by key, and by how loud a held note is.
    #[test]
    fn real_levels_by_register_and_dynamic() {
        use crate::{lobo::room::Room, sound::{wav, Channel, Choice}};
        let Ok(at) = std::env::var("LOBA") else { return };
        for (inst, keys) in [(Inst::Cello, [38u8, 43, 48, 50, 52, 57, 64]), (Inst::Trombone, [41, 45, 48, 50, 52, 57, 62]), (Inst::Violin, [57, 62, 67, 72, 76, 81, 88]), (Inst::Piano, [36, 48, 55, 60, 67, 76, 88]), (Inst::Cellos, [38, 43, 48, 50, 52, 57, 64]), (Inst::Vibraphone, [53, 57, 60, 65, 70, 76, 84])] {
            for vel in [0.3f32, 0.55, 0.8] {
                let db = |loba: Option<PathBuf>| -> Vec<f32> {
                    keys.iter().map(|&key| {
                        let hits = vec![Hit { dur: 2.0, key, vel, manner: Manner { inst, vib: 1.0, ..Default::default() }, ..Default::default() }];
                        let p = Arc::new(Performance { hits, parts: part(inst, ""), len: 2.0, ..Default::default() });
                        let w = wav(p, vec![Channel { gain: 1.0, pan: 0.0 }], 0.8, Choice { lobo: Some(Room::default()), loba: loba.clone() });
                        loud(&w[44 + 17640 * 4..44 + 79380 * 4].chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect::<Vec<_>>())
                    }).collect()
                };
                let (a, b) = (db(None), db(Some(at.clone().into())));
                println!("{inst:?} {vel}: keys {keys:?}\n   Lobo Sounds {a:.1?}\n   Loba Cero   {b:.1?}");
            }
        }
    }
    /// A hairpin in a score that gets softer, on one held note, all the way to the sound of the plugin.
    #[test]
    fn real_decrescendos_fall() {
        use crate::model::{new_id, Bend, Span, SpanKind, TimeSig};
        use crate::{lobo::room::Room, perform::perform_as, sound::{wav, Channel, Choice}};
        let Ok(at) = std::env::var("LOBA") else { return };
        for who in ["violin", "cello", "flute", "clarinet-bb", "trumpet-bb", "trombone"] {
            let mut s = crate::edit::blank("t", "", &[who], 1, TimeSig::new(4, 4), 0, 80.0);
            crate::sample::put_bars(&mut s, 0, 0, 0, if matches!(who, "cello" | "trombone") { "c3:w" } else { "c5:w" });
            let staff = s.staves[0].id;
            s.spans.push(Span { id: new_id(), kind: SpanKind::Dim, staff, b0: 0, t0: 0, b1: 0, t1: 0, voice: 0, text: String::new(), side: 0, dx: 0.0, dy: 0.0, bend: Bend::default() });
            let p = Arc::new(perform_as(&s, true));
            for (name, loba) in [("Lobo Sounds", None), ("Loba Cero", Some(at.clone().into()))] {
                let w = wav(p.clone(), vec![Channel { gain: 1.0, pan: 0.0 }], 0.8, Choice { lobo: Some(Room::default()), loba });
                let x: Vec<f32> = w[44..].chunks(4).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
                let part = |t: f32| loud(&x[(t * 44100.0) as usize..((t + 0.4) * 44100.0) as usize]);
                println!("{who} in {name}: {:.1} dB, then {:.1} dB", part(0.4), part(2.3));
                assert!(part(0.4) - part(2.3) > 2.0, "{who} in {name}");
            }
        }
    }
    /// A glissando line in a score, all the way to the sound of the plugin.
    #[test]
    fn real_glissandos_slide() {
        use crate::model::{new_id, Bend, Span, SpanKind, TimeSig};
        use crate::{lobo::room::Room, perform::perform_as, sound::{wav, Channel, Choice}};
        let Ok(at) = std::env::var("LOBA") else { return };
        for (who, bars) in [("violin", "c4:w | g4:w"), ("cello", "c3:w | g3:w"), ("flute", "c5:w | g5:w"), ("clarinet-bb", "c4:w | g4:w"), ("trombone", "c3:w | g3:w"), ("electric-guitar", "c3:w | g3:w"), ("bass-guitar", "c2:w | g2:w")] {
            let mut s = crate::edit::blank("t", "", &[who], 2, TimeSig::new(4, 4), 0, 80.0);
            crate::sample::put_bars(&mut s, 0, 0, 0, bars);
            let staff = s.staves[0].id;
            s.spans.push(Span { id: new_id(), kind: SpanKind::GlissLine, staff, b0: 0, t0: 0, b1: 1, t1: 0, voice: 0, text: String::new(), side: 0, dx: 0.0, dy: 0.0, bend: Bend::default() });
            let p = Arc::new(perform_as(&s, true));
            let (key, moved) = (p.hits[0].key as f32, p.hits[0].curve.last().map_or(0.0, |c| c.1));
            assert!((moved - 7.0).abs() < 0.01, "{who}");
            for (name, loba) in [("Lobo Sounds", None), ("Loba Cero", Some(at.clone().into()))] {
                let w = wav(p.clone(), vec![Channel { gain: 1.0, pan: 0.0 }], 0.8, Choice { lobo: Some(Room::default()), loba });
                let x: Vec<f32> = w[44..].chunks(4).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
                // `cents` counts on 48 kHz; the file has 44.1.
                let off: Vec<f32> = [0.35f32, 0.6, 0.85].iter().map(|q| {
                    let want = key + 7.0 * (q - 0.2) / 0.77;
                    let from = ((q * 3.0 - 0.06) * 44100.0) as usize;
                    cents(&x[from..from + 5300 + 1100], want - 12.0 * (44100.0f32 / 48000.0).log2())
                }).collect();
                println!("{who} in {name}: {off:.0?} cents off the line");
            }
        }
    }
    #[test]
    fn real_loudness_of_instruments() {
        use crate::{lobo::room::Room, sound::{wav, Channel, Choice}};
        let Ok(at) = std::env::var("LOBA") else { return };
        let list = [(Inst::Violin, 69u8, "pack-of-four|Violin 1"), (Inst::Viola, 60, "pack-of-four|Viola"), (Inst::Cello, 50, "pack-of-four|Cello"), (Inst::Horn, 60, "wolf-call|Solo horn"), (Inst::Clarinet, 65, ""), (Inst::BassClarinet, 50, ""), (Inst::Flute, 74, ""), (Inst::Oboe, 69, ""), (Inst::Bassoon, 48, ""), (Inst::Trumpet, 65, ""), (Inst::Trombone, 50, ""), (Inst::Tuba, 36, ""), (Inst::Piccolo, 81, ""), (Inst::CorAnglais, 60, ""), (Inst::ElectricBass, 40, "pick-of-the-litter"), (Inst::ElectricBass, 40, "finger-bass-yr"), (Inst::Organ, 60, "drawbar-organ"), (Inst::Drums, 38, "big-bad-boom"), (Inst::Drums, 38, "howlitzer"), (Inst::Drums, 36, "howlitzer"), (Inst::Piano, 60, ""), (Inst::SteelGuitar, 52, ""), (Inst::NylonGuitar, 52, ""), (Inst::ElectricGuitar, 52, ""), (Inst::Violins, 69, ""), (Inst::Cellos, 50, ""), (Inst::Harp, 60, ""), (Inst::Vibraphone, 65, ""), (Inst::ElectricPiano, 60, "tine-piano"), (Inst::ElectricPiano, 60, "reed-piano")];
        for (inst, key, choice) in list {
            let hits: Vec<Hit> = (0..4).map(|i| Hit { at: i as f64, dur: 0.9, key: key + [0, 2, 4, 0][if inst == Inst::Drums { 0 } else { i }], vel: 0.55, manner: Manner { inst, vib: 1.0, ..Default::default() }, ..Default::default() }).collect();
            let p = Arc::new(Performance { hits, parts: part(inst, choice), len: 4.0, ..Default::default() });
            let db: Vec<f32> = [None, Some(at.clone().into())].into_iter().map(|loba| {
                let w = wav(p.clone(), vec![Channel { gain: 1.0, pan: 0.0 }], 0.8, Choice { lobo: Some(Room::default()), loba });
                loud(&w[44..44 + 4 * 176400].chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect::<Vec<_>>())
            }).collect();
            println!("{inst:?} {choice}: {:.1} dB, in Lobo Sounds {:.1} dB, {:+.1}", db[1], db[0], db[1] - db[0]);
        }
    }
}
