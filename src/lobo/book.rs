//! Prepares the sounds a score needs, away from the thread that plays them. A held sound becomes a
//! short beginning and a stretch that goes round without a seam, at three strengths. All harmonics
//! keep their phase from one strength to the next, so a player can move between them inside a note.

use super::bank::{self, heard, Body, Entry, Frame, Tone, BANDS, FLOOR, HOLD, ONSET};
use super::read::{Family, Inst, Manner, Mute, Place, Way};
use super::forms;
use crate::perform::Hit;
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::{Arc, OnceLock};

/// Samples a second of a prepared held sound.
pub const RATE: f32 = 32000.0;
/// How strongly each of the three layers is played.
pub const LAYERS: [f32; 3] = [0.3, 0.62, 0.92];
/// A held sound is prepared for every third key.
const STEP: i32 = 3;

static FILE: &[u8] = include_bytes!("../../assets/lobo/lobo.bank");
fn library() -> &'static HashMap<String, Vec<Entry<'static>>> {
    static L: OnceLock<HashMap<String, Vec<Entry<'static>>>> = OnceLock::new();
    L.get_or_init(|| {
        let mut m: HashMap<String, Vec<Entry>> = HashMap::new();
        for e in bank::read(FILE).unwrap_or_default() {
            m.entry(e.set.clone()).or_default().push(e);
        }
        m.values_mut().for_each(|l| l.sort_by(|a, b| a.key.total_cmp(&b.key).then(a.loud.total_cmp(&b.loud))));
        m
    })
}

/// A sound ready to be played.
pub struct Buf {
    pub x: Vec<i16>,
    /// Half the difference between left and right; empty for one microphone.
    pub y: Vec<i16>,
    /// Key it sounds at when read at its own rate.
    pub key: f32,
    pub rate: f32,
    /// Where the part begins that goes round; the length when it doesn't.
    pub turn: usize,
    /// How the part that goes round dies away, in dB a second.
    pub fall: f32,
    pub gain: f32,
    /// Where the sound has nearly reached its strength.
    pub quick: usize,
    /// How strongly it was played.
    pub loud: f32,
    /// How it begins: its strength every 4 ms, where 1 is the strength it settles at.
    pub rise: Vec<f32>,
    /// Where it first has half of its greatest strength: a short note begins here.
    pub hit: usize,
    /// Where it is at its strongest, near the beginning.
    pub peak: usize,
}
/// Everything that gives a held sound its colour.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Look {
    pub inst: Inst,
    mute: Mute,
    place: Place,
    harm: bool,
    still: bool,
    /// Two players never have the very same sound: they would cancel each other here and there.
    chair: u8,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Id {
    Held(Look, i32),
    /// Set and place in it.
    Once(&'static str, usize),
    Struck(Inst, i32, u8),
}
pub enum Sound {
    Held([Buf; 3]),
    Once(Buf),
}
/// What a note is played with.
pub enum Plan {
    Held(Id),
    /// The sound, how many half steps to move it, and how strong it is.
    /// `tint`: struck nearer to the bridge (up to 1) or over the fingerboard (down to -1); `damp`:
    /// how much faster it dies away, dB a second.
    Once { id: Id, up: f32, gain: f32, tint: f32, damp: f32 },
    /// A recorded player who holds the note: how many half steps to move it, how much duller the
    /// instrument is than the recorded one, whether the player's own vibrato is in it.
    Blown { id: Id, up: f32, dark: f32, alive: bool },
    String,
}

fn look(m: &Manner) -> Look {
    let f = m.inst.family();
    let bowed = f == Family::Bowed;
    Look {
        inst: m.inst,
        mute: if bowed || f == Family::Brass { m.mute } else { Mute::No },
        place: if bowed { m.place } else { Place::Ord },
        harm: bowed && m.way == Way::Harm,
        still: m.vib < 0.25 && crowd(m.inst) > 2,
        chair: m.chair % 3,
    }
}
/// Players that sit together.
fn crowd(i: Inst) -> usize {
    match i {
        Inst::Violins => 8,
        Inst::Violas | Inst::Choir => 7,
        Inst::Cellos => 6,
        Inst::Contrabasses => 4,
        Inst::Accordion | Inst::Synth => 2,
        _ => 1,
    }
}
/// The recordings behind an instrument: set, how many keys higher to look, share.
fn sources(i: Inst) -> &'static [(&'static str, f32, f32)] {
    use Inst::*;
    match i {
        Violin => &[("violin", 0.0, 1.0)],
        // A viola is a violin a fifth lower that is too small for its strings.
        Viola => &[("violin", 7.0, 0.35), ("violas", 0.0, 0.65)],
        Violins => &[("violins", 0.0, 1.0)],
        Violas => &[("violas", 0.0, 1.0)],
        Cello | Cellos => &[("cellos", 0.0, 1.0)],
        Contrabass | Contrabasses => &[("contrabass", 0.0, 1.0)],
        // Only with a mute: without one, `player` has recordings.
        Trombone => &[("trombone", 0.0, 1.0)],
        Euphonium => &[("tuba", -7.0, 0.5), ("horn", 0.0, 0.5)],
        Tuba => &[("tuba", 0.0, 1.0)],
        Organ => &[("organ", 0.0, 1.0)],
        _ => &[],
    }
}
/// Recorded notes that end by themselves: the set for a way of playing.
fn short(i: Inst, way: Way) -> Option<&'static str> {
    use Inst::*;
    let pizz = matches!(way, Way::Pizz | Way::Snap);
    if !pizz && !matches!(way, Way::Short | Way::Legno) {
        return None;
    }
    Some(match (i, pizz) {
        (Violin, true) => "violin.pizz",
        (Violin, false) => "violin.short",
        (Violins, true) => "violins.pizz",
        (Violins, false) => "violins.short",
        (Viola | Violas, true) => "violas.pizz",
        (Viola | Violas, false) => "violas.short",
        (Cello | Cellos, true) => "cellos.pizz",
        (Cello | Cellos, false) => "cellos.short",
        (Contrabass | Contrabasses, true) => "contrabass.pizz",
        (Contrabass | Contrabasses, false) => "contrabass.short",
        _ => return None,
    })
}
/// The recorded drum for a key of the drum kit, how much higher or lower, how strong.
fn drum(key: u8) -> (f32, f32, f32) {
    let k = key as f32;
    match key {
        27..=34 => (37.0, 3.0, 0.7),
        35 => (36.0, -2.0, 1.0),
        41 => (41.0, 0.0, 1.3),
        43 => (41.0, 1.5, 1.3),
        45 => (41.0, 3.5, 1.3),
        47 => (48.0, -2.0, 1.4),
        48 => (48.0, 0.0, 1.4),
        // Crashes are meant to be heard over everything.
        49 => (49.0, 0.0, 1.8),
        55 => (55.0, 0.0, 1.5),
        57 => (57.0, 0.0, 1.4),
        50 => (48.0, 2.5, 1.4),
        52 => (57.0, 2.0, 1.3),
        59 => (51.0, -1.0, 1.0),
        82 => (70.0, 1.0, 0.8),
        78 | 79 => (62.0, 5.0, 0.8),
        83..=87 => (81.0, 5.0, 0.6),
        36..=40 | 42 | 44 | 46 | 51 | 53 | 54 | 56 | 58 | 60..=77 | 80 | 81 => (k, 0.0, 1.0),
        _ => (37.0, 0.0, 0.7),
    }
}
/// The same for brushes. What nobody played with them is taken from the other kit.
fn brushed(key: u8, way: Way) -> Option<(f32, f32, f32)> {
    Some(match key {
        _ if way == Way::Stir => (1.0, 0.0, 0.8),
        35 | 36 => (36.0, 0.0, 0.8),
        37 | 38 | 40 => (key as f32, 0.0, 0.9),
        41 | 43 => (41.0, (key - 41) as f32, 1.0),
        45 | 47 | 48 | 50 => (key as f32, 0.0, 1.0),
        42 | 46 => (key as f32, 0.0, 0.8),
        44 => (44.0, 0.0, 0.7),
        49 | 55 | 57 => (49.0, if key == 55 { 4.0 } else if key == 57 { 1.5 } else { 0.0 }, 1.2),
        51 | 53 | 59 => (51.0, if key == 59 { 1.5 } else { 0.0 }, 0.9),
        _ => return None,
    })
}
/// The recording nearest to a key and a strength. A note that comes again (`take`) gets another
/// recording, or that of a neighbour, because nobody plays a note twice in exactly the same way.
fn nearest(set: &str, key: f32, loud: f32, take: u8, chair: u8) -> Option<(usize, f32)> {
    let l = library().get(set)?;
    if chair > 0 {
        // The first player has the two best; the others share what is left close by.
        let first = [first(set, key, loud, 0)?.0, first(set, key, loud, 1)?.0];
        let cost = |i: &usize| (l[*i].key - key).abs() + 5.0 * (l[*i].loud - loud).abs();
        let mut rest: Vec<usize> = (0..l.len()).filter(|i| !first.contains(i) && (l[*i].key - key).abs() < 4.6).collect();
        rest.sort_by(|a, b| cost(a).total_cmp(&cost(b)));
        rest.truncate(4);
        if !rest.is_empty() {
            let i = rest[((chair as usize - 1) * 2 + take as usize % 2) % rest.len()];
            return Some((i, l[i].key));
        }
    }
    first(set, key, loud, take.wrapping_add(chair % 2))
}
fn first(set: &str, key: f32, loud: f32, take: u8) -> Option<(usize, f32)> {
    let l = library().get(set)?;
    let mut near = l.iter().map(|e| (e.key - key).abs()).fold(f32::MAX, f32::min);
    let best = |near: f32| -> Vec<usize> {
        let same: Vec<usize> = (0..l.len()).filter(|i| ((l[*i].key - key).abs() - near).abs() < 0.3).collect();
        let d = same.iter().map(|i| (l[*i].loud - loud).abs()).fold(f32::MAX, f32::min);
        same.into_iter().filter(|i| (l[*i].loud - loud).abs() < d + 0.001).collect()
    };
    let mut takes = best(near);
    if takes.len() == 1 && take % 2 == 1 && near + 0.3 < REACH && set != "real.kit" && set != "real.brush" {
        let other = l.iter().map(|e| (e.key - key).abs()).filter(|d| *d > near + 0.3).fold(f32::MAX, f32::min);
        if other <= REACH {
            near = other;
            takes = best(near);
        }
    }
    let i = *takes.get(take as usize % takes.len().max(1))?;
    Some((i, l[i].key))
}
/// Half steps a recording may be moved only to get some change.
const REACH: f32 = 2.6;
/// A set's name for as long as the program runs.
fn set(name: &str) -> Option<&'static str> {
    library().get_key_value(name).map(|k| k.0.as_str())
}
/// Players that were recorded: the set, how many keys lower to look, how dull it
/// is next to the recorded instrument.
fn player(i: Inst) -> Option<(&'static str, f32, f32)> {
    use Inst::*;
    Some(match i {
        Violin => ("violin", 0.0, 1.0),
        // A violin a fourth lower: its body is bigger by as much.
        Viola => ("violin", -5.0, 1.0),
        Violins => ("violins", 0.0, 1.0),
        Violas => ("violas", 0.0, 1.0),
        Cellos => ("cellos", 0.0, 1.0),
        Contrabass | Contrabasses => ("contrabass", 0.0, 1.0),
        Flute => ("flute", 0.0, 1.0),
        Piccolo => ("piccolo", 0.0, 1.0),
        Oboe => ("oboe", 0.0, 1.0),
        // The bigger brothers are the same instrument played more slowly.
        CorAnglais => ("oboe", -5.0, 1.0),
        Clarinet => ("clarinet", 0.0, 1.0),
        BassClarinet => ("clarinet", -9.0, 1.0),
        Bassoon => ("bassoon", 0.0, 1.0),
        Contrabassoon => ("bassoon", -10.0, 1.0),
        SopranoSax => ("sax.soprano", 0.0, 1.0),
        AltoSax => ("sax.tenor", 5.0, 1.0),
        TenorSax => ("sax.tenor", 0.0, 1.0),
        BaritoneSax => ("sax.tenor", -6.0, 1.0),
        Recorder => ("recorder", 0.0, 1.0),
        Horn => ("horn", 0.0, 1.0),
        Trumpet => ("trumpet", 0.0, 1.0),
        Flugelhorn => ("trumpet", -2.0, 0.3),
        Trombone => ("trombone", 0.0, 1.0),
        Euphonium => ("tuba", 5.0, 0.6),
        Tuba => ("tuba", 0.0, 1.0),
        _ => return None,
    })
}
/// The strongest moment of a note.
fn top(h: &Hit) -> f32 {
    h.manner.swell.iter().map(|s| s.1).fold(if h.manner.swell.is_empty() { h.vel } else { 0.0 }, f32::max)
}
fn blown(h: &Hit) -> Option<Plan> {
    let m = &h.manner;
    let (name, down, mut dark) = player(m.inst)?;
    let key = h.key as f32 - down;
    let bowed = m.inst.family() == Family::Bowed;
    if bowed && (m.mute != Mute::No || m.place != Place::Ord || m.vib < 0.25 || !matches!(m.way, Way::Ord | Way::Stroke | Way::Short)) {
        return None;
    }
    let mut base = format!("real.{name}");
    if m.mute != Mute::No && m.inst.family() == Family::Brass {
        base = match (m.inst, m.mute) {
            (Inst::Horn, _) => "real.horn.stopped",
            (Inst::Trumpet | Inst::Flugelhorn, Mute::Harmon) => "real.trumpet.harmon",
            (Inst::Trumpet | Inst::Flugelhorn, _) => "real.trumpet.sord",
            // Nobody recorded the others with a mute.
            _ => return None,
        }.into();
        if m.mute == Mute::Cup {
            dark = 0.25;
        }
    }
    let find = |s: String, far: f32| -> Option<(Id, f32)> {
        let s = set(&s)?;
        let (i, k) = nearest(s, key, top(h), m.take, m.chair)?;
        ((key - k).abs() < far).then_some((Id::Once(s, i), h.key as f32 - k))
    };
    if !bowed && m.way != Way::Flutter && (m.way == Way::Short || !m.legato && h.dur < 0.2) {
        if let Some((id, up)) = find(format!("{base}.short"), 4.5) {
            return Some(Plan::Once { id, up, gain: 1.0, tint: 0.0, damp: 0.0 });
        }
    }
    // A jazz player begins without vibrato.
    if m.vib > 0.5 && h.dur > 0.45 && !(m.jazz && name.starts_with("sax")) {
        if let Some((id, up)) = find(format!("{base}.vib"), 4.5) {
            return Some(Plan::Blown { id, up, dark, alive: true });
        }
    }
    find(base, if bowed { 4.5 } else { 12.0 }).map(|(id, up)| Plan::Blown { id, up, dark, alive: bowed && !matches!(name, "violin" | "contrabass") })
}
/// The recorded guitar for a way of touching the string.
fn guitar(h: &Hit) -> Option<Plan> {
    use crate::strings::Tone;
    // The small ones are a guitar that is played faster than it was recorded.
    let (name, down) = match h.manner.inst {
        Inst::NylonGuitar => ("real.guitar.nylon", 0.0),
        Inst::Ukulele => ("real.guitar.nylon", 5.0),
        Inst::SteelGuitar => ("real.guitar.steel", 0.0),
        Inst::Mandolin => ("real.guitar.steel", 7.0),
        Inst::ElectricGuitar => ("real.guitar.electric", 0.0),
        Inst::ElectricBass => ("real.bass", 0.0),
        _ => return None,
    };
    // The hand on the bridge takes the top away and lets nothing ring.
    let (tint, damp, gain) = match h.tone {
        Tone::Plain => (0.0, 0.0, 1.0),
        Tone::Bright => (1.0, 4.0, 0.9),
        Tone::Dark => (-0.6, 0.0, 1.1),
        Tone::Mute => (-1.0, 38.0 + (h.key as f32 - 40.0).max(0.0) * 0.8, 1.3),
        // A ghost note: fingers lie on the string, so there is the stroke and next to no tone.
        Tone::Dead => (-0.35, 480.0, 1.5),
        _ => return None,
    };
    let s = set(name)?;
    let (i, k) = nearest(s, h.key as f32 - down, h.vel, h.manner.take, h.manner.chair)?;
    Some(Plan::Once { id: Id::Once(s, i), up: h.key as f32 - k, gain, tint, damp })
}

pub fn plan(h: &Hit) -> Plan {
    let m = &h.manner;
    let key = h.key as f32;
    // Loud drums that are turned down still sound loud: a soft stroke is a much lighter one.
    let touch = if m.inst == Inst::Drums { h.vel.powf(1.6) } else { h.vel };
    let once = |set, key: f32, gain| nearest(set, key, h.vel, m.take, m.chair).map(|n| Plan::Once { id: Id::Once(set, n.0), up: key - n.1, gain, tint: 0.0, damp: 0.0 });
    let jazz = m.jazz && m.inst == Inst::Contrabass && matches!(m.way, Way::Pizz | Way::Snap);
    if let Some(p) = jazz.then(|| once("real.upright", key, 1.0)).flatten() {
        return p;
    }
    if let Some(p) = short(m.inst, m.way).and_then(|s| once(s, key, 1.0)).or_else(|| blown(h)) {
        return p;
    }
    match m.inst.family() {
        Family::Fretted => return guitar(h).unwrap_or(Plan::String),
        Family::Drums => {
            let brush = brushed(h.key, m.way).filter(|_| m.brush);
            let (set, (k, up, gain)) = brush.map_or_else(|| ("real.kit", drum(h.key)), |b| ("real.brush", b));
            if let Some((i, _)) = nearest(set, k, touch, m.take, 0) {
                return Plan::Once { id: Id::Once(set, i), up, gain, tint: 0.0, damp: 0.0 };
            }
        }
        Family::Struck => {
            let set = match m.inst {
                Inst::Piano => "real.piano",
                Inst::Harpsichord => "harpsichord",
                Inst::Glockenspiel => "glockenspiel",
                Inst::Vibraphone if h.vel > 0.7 => "vibraphone.hard",
                Inst::Vibraphone => "vibraphone",
                Inst::Marimba => "marimba",
                Inst::Xylophone => "xylophone",
                Inst::TubularBells => "bells",
                Inst::Harp => "harp",
                Inst::Timpani => "timpani",
                _ => "",
            };
            if let Some(p) = once(set, key, 1.0) {
                return p;
            }
            let k = (h.key as i32 + STEP / 2).div_euclid(STEP) * STEP;
            let layer = (h.vel * 2.99) as u8;
            return Plan::Once { id: Id::Struck(m.inst, k, layer), up: key - k as f32, gain: 1.0, tint: 0.0, damp: 0.0 };
        }
        _ => {}
    }
    Plan::Held(Id::Held(look(m), (h.key as i32 + STEP / 2).div_euclid(STEP) * STEP))
}

/// The prepared sounds of one performance. A sound that isn't there yet is skipped.
#[derive(Default, Clone)]
pub struct Book(HashMap<Id, Arc<OnceLock<Sound>>>);
impl Book {
    /// Places for everything a list of notes needs, in the order of the notes. What `old` has
    /// already is kept.
    pub fn plan<'a>(hits: impl Iterator<Item = &'a Hit>, old: &Book) -> (Book, Vec<Id>) {
        let (mut b, mut todo) = (Book::default(), vec![]);
        for h in hits {
            if let Plan::Held(id) | Plan::Once { id, .. } | Plan::Blown { id, .. } = plan(h) {
                b.0.entry(id.clone()).or_insert_with(|| {
                    let x = old.0.get(&id).cloned().unwrap_or_default();
                    if x.get().is_none() {
                        todo.push(id);
                    }
                    x
                });
            }
        }
        (b, todo)
    }
    pub fn fill(&self, id: &Id) {
        if let Some(x) = self.0.get(id) {
            x.get_or_init(|| make(id));
        }
    }
    pub fn whole(hits: &[Hit]) -> Book {
        let (b, todo) = Book::plan(hits.iter(), &Book::default());
        b.fill_all(&todo);
        b
    }
    /// Prepares a list on all processors but one.
    pub fn fill_all(&self, todo: &[Id]) {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let n = std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(1)).clamp(1, 6).min(todo.len().max(1));
        std::thread::scope(|s| {
            for _ in 0..n {
                s.spawn(|| while let Some(id) = todo.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    self.fill(id);
                });
            }
        });
    }
    pub fn get(&self, id: &Id) -> Option<Arc<OnceLock<Sound>>> {
        self.0.get(id).filter(|s| s.get().is_some()).cloned()
    }
    /// Adds what another book has.
    pub fn join(&mut self, b: &Book) {
        for (k, v) in &b.0 {
            self.0.entry(k.clone()).or_insert_with(|| v.clone());
        }
    }
    #[cfg(test)]
    pub fn bytes(&self) -> usize {
        self.0.values().filter_map(|s| s.get()).map(|s| match s {
            Sound::Held(l) => l.iter().map(|b| b.x.len() * 2).sum(),
            Sound::Once(b) => (b.x.len() + b.y.len()) * 2,
        }).sum()
    }
}

fn make(id: &Id) -> Sound {
    match id {
        Id::Held(l, key) => Sound::Held(held(*l, *key as f32)),
        Id::Once(set, i) => {
            let e = &library()[*set][*i];
            let Body::Shot(s) = &e.body else { unreachable!("{set} is a recording") };
            let x = bank::unpack(&s.data, s.len as usize);
            let mut b = once(x, e.key, s.rate as f32, s.turn as usize, s.fall, e.loud);
            if !s.side.is_empty() {
                b.y = whole(&bank::unpack(&s.side, s.len as usize));
            }
            if set.starts_with("real.") {
                b.gain = 0.1 / s.level.max(0.005);
                b.quick = quick(&b);
            }
            (b.rise, b.hit, b.peak) = rise(&b);
            Sound::Once(b)
        }
        Id::Struck(i, key, layer) => {
            let loud = 0.2 + 0.33 * *layer as f32;
            let x = forms::struck(*i, *key as f32, loud, RATE);
            let n = x.len();
            Sound::Once(once(x, *key as f32, RATE, n, 0.0, loud))
        }
    }
}
fn whole(x: &[f32]) -> Vec<i16> {
    x.iter().map(|v| (v * 32767.0).clamp(-32767.0, 32767.0) as i16).collect()
}
fn once(x: Vec<f32>, key: f32, rate: f32, turn: usize, fall: f32, loud: f32) -> Buf {
    Buf { key, rate, turn, fall, gain: 1.0, quick: 0, loud, x: whole(&x), y: vec![], rise: vec![], hit: 0, peak: 0 }
}
/// Strength at the beginning, over at least two waves.
fn rise(b: &Buf) -> (Vec<f32>, usize, usize) {
    let hop = (0.004 * b.rate) as usize;
    let win = ((0.008 * b.rate) as usize).max((2.0 * b.rate / hz(b.key)) as usize);
    let sum: Vec<f64> = std::iter::once(0.0).chain(b.x.iter().take((1.2 * b.rate) as usize + win).scan(0.0, |s, v| { *s += (*v as f64).powi(2); Some(*s) })).collect();
    let e: Vec<f32> = (0..(1.2 * b.rate) as usize / hop).map(|i| {
        let (a, z) = ((i * hop).saturating_sub(win / 2).min(sum.len() - 1), (i * hop + win / 2).min(sum.len() - 1));
        ((sum[z] - sum[a]) / (z - a).max(1) as f64).sqrt() as f32
    }).collect();
    let top = e.iter().take(150).fold(0.0f32, |a, v| a.max(*v));
    let peak = e.iter().position(|v| *v >= top).unwrap_or(0) * hop;
    let hit = e.iter().position(|v| *v > top * 0.5).unwrap_or(0) * hop;
    let mut s = e[e.len() / 3..].to_vec();
    s.sort_by(f32::total_cmp);
    let full = s[s.len() / 2].max(1.0);
    (e.into_iter().map(|v| v / full).collect(), hit, peak)
}
/// Where a recording reaches two thirds of its strength.
fn quick(b: &Buf) -> usize {
    let win = (0.008 * b.rate) as usize;
    let e: Vec<f32> = b.x.chunks(win).take(120).map(|c| c.iter().map(|v| (*v as f32).powi(2)).sum::<f32>().sqrt()).collect();
    let mut s = e.clone();
    s.sort_by(f32::total_cmp);
    let full = s[s.len() * 3 / 4];
    e.iter().position(|v| *v > full * 0.66).unwrap_or(0) * win
}

// ------------------------------------------------------------ held sounds

fn mix(a: f32, b: f32, r: f32) -> f32 {
    a + (b - a) * r
}
fn mix_frames(a: &Frame, b: &Frame, r: f32) -> Frame {
    let mut noise = [0.0; BANDS.len()];
    noise.iter_mut().enumerate().for_each(|(i, v)| *v = mix(a.noise[i], b.noise[i], r));
    // Where one has no harmonic, the other keeps falling.
    let at = |f: &Frame, i: usize| f.harm.get(i).copied().unwrap_or_else(|| (f.harm.last().unwrap_or(&FLOOR) - 1.5 * (i + 1 - f.harm.len()) as f32).max(FLOOR));
    Frame { harm: (0..a.harm.len().max(b.harm.len())).map(|i| mix(at(a, i), at(b, i), r)).collect(), noise }
}
fn mix_tones(a: &Tone, b: &Tone, r: f32) -> Tone {
    let go = |a: &[Frame], b: &[Frame]| -> Vec<Frame> { (0..a.len().min(b.len())).map(|i| mix_frames(&a[i], &b[i], r)).collect() };
    Tone { onset: go(&a.onset, &b.onset), hold: go(&a.hold, &b.hold) }
}
/// Changes every harmonic (number from 1) and the noise.
fn shape(t: &mut Tone, harm: impl Fn(usize) -> f32, noise: impl Fn(f32) -> f32) {
    for f in t.onset.iter_mut().chain(&mut t.hold) {
        f.harm.iter_mut().enumerate().for_each(|(i, v)| *v = (*v + harm(i + 1)).max(FLOOR));
        f.noise.iter_mut().zip(BANDS).for_each(|(v, b)| *v = (*v + noise(b)).max(FLOOR));
    }
}
/// One recorded set at a strength, for a key: between strengths and between recorded keys.
fn recorded(set: &str, key: f32, loud: f32) -> Option<Tone> {
    let l = library().get(set)?;
    let mut keys: Vec<f32> = vec![];
    for e in l {
        if keys.last().map_or(true, |k| e.key - k > 0.6) {
            keys.push(e.key);
        }
    }
    let at = |k: f32| -> Option<Tone> {
        let takes: Vec<(&Tone, f32)> = l.iter().filter(|e| (e.key - k).abs() < 0.6).filter_map(|e| if let Body::Tone(t) = &e.body { Some((t, e.loud)) } else { None }).collect();
        let hi = takes.iter().position(|t| t.1 >= loud);
        Some(match hi {
            Some(i) if i > 0 => mix_tones(takes[i - 1].0, takes[i].0, (loud - takes[i - 1].1) / (takes[i].1 - takes[i - 1].1).max(0.01)),
            _ => {
                // Softer or louder than anything recorded: duller or brighter.
                let (t, have) = if hi.is_some() { takes[0] } else { *takes.last()? };
                let (mut t, d) = (t.clone(), if set == "organ" || set == "recorder" { 0.0 } else { (loud - have) * 9.0 });
                shape(&mut t, |n| d * (n as f32).log2().min(4.0), |_| 0.0);
                t
            }
        })
    };
    let i = keys.partition_point(|k| *k <= key);
    let (lo, hi) = (keys[i.saturating_sub(1)], keys[i.min(keys.len() - 1)]);
    if hi - lo < 0.01 {
        return at(lo);
    }
    Some(mix_tones(&at(lo)?, &at(hi)?, ((key - lo) / (hi - lo)).clamp(0.0, 1.0)))
}
fn hz(key: f32) -> f32 {
    440.0 * 2f32.powf((key - 69.0) / 12.0)
}
/// The tone of an instrument with its mute, place of the bow and so on.
fn tone(l: Look, key: f32, loud: f32) -> Tone {
    let mut t: Option<(Tone, f32)> = None;
    for (set, up, share) in sources(l.inst) {
        if let Some(x) = recorded(set, key + up, loud) {
            t = Some(match t {
                None => (x, *share),
                Some((y, s)) => (mix_tones(&y, &x, share / (s + share)), s + share),
            });
        }
    }
    let mut t = t.map_or_else(|| forms::tone(l.inst, key, loud), |t| t.0);
    let f = hz(key);
    let bowed = l.inst.family() == Family::Bowed;
    let oct = |x: f32, from: f32| (x / from).max(1.0).log2();

    if bowed && l.mute != Mute::No {
        // A mute weighs down the bridge: it moves less the faster it should.
        let c = match l.inst { Inst::Cello | Inst::Cellos => 600.0, Inst::Contrabass | Inst::Contrabasses => 450.0, _ => 900.0 };
        shape(&mut t, |n| -6.5 * oct(f * n as f32, c).min(2.2), |b| -6.0 * oct(b, c).min(2.0));
    } else if l.mute != Mute::No {
        let (open, shut, up) = if l.mute == Mute::Stopped { ("horn", "horn.stopped", 0.0) } else {
            let up = match l.inst { Inst::Trombone | Inst::Euphonium => 12.0, Inst::Tuba => 24.0, _ => 0.0 };
            ("trumpet", if l.mute == Mute::Harmon { "trumpet.harmon" } else { "trumpet.sord" }, up)
        };
        if let (Some(a), Some(b)) = (recorded(open, key + up, loud), recorded(shut, key + up, loud)) {
            // What the mute did to the recorded instrument, it does to this one.
            let mean = |t: &Tone, i: usize| t.hold.iter().map(|f| f.harm.get(i).copied().unwrap_or(FLOOR)).sum::<f32>() / t.hold.len() as f32;
            let d: Vec<f32> = (0..110).map(|i| if a.hold[0].harm.len() > i && b.hold[0].harm.len() > i { mean(&b, i) - mean(&a, i) } else { 0.0 }).collect();
            shape(&mut t, |n| d[(n - 1).min(109)].clamp(-30.0, 26.0), |_| 2.0);
            if l.mute == Mute::Cup {
                shape(&mut t, |n| -7.0 * oct(f * n as f32, 1300.0), |_| -3.0);
            }
        }
    }
    match l.place {
        Place::Ord => {}
        // Close to the bridge the fundamental gets lost and the top comes out, with a lot of hair.
        Place::Bridge => shape(&mut t, |n| (-9.0 + 3.6 * (n as f32).log2()).min(8.0), |b| if b > 1500.0 { 9.0 } else { 3.0 }),
        Place::Board => shape(&mut t, |n| -3.2 * (n as f32).log2() - if n % 5 == 0 { 6.0 } else { 0.0 }, |b| if b > 2000.0 { -3.0 } else { 0.0 }),
        Place::Flaut => shape(&mut t, |n| -5.0 * (n as f32).log2(), |b| if b > 900.0 { 5.0 } else { 2.0 }),
    }
    if l.harm {
        shape(&mut t, |n| -11.0 * (n as f32).log2(), |b| if b > 900.0 { 3.0 } else { 0.0 });
    }
    t
}
struct Rng(u32);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32
    }
}
const TABLE: usize = 1024;
/// Rushing noise of strength 1 in each band, `NOISE` long, going round.
const NOISE: usize = 1 << 15;
fn rush() -> &'static [Vec<f32>] {
    static N: OnceLock<Vec<Vec<f32>>> = OnceLock::new();
    N.get_or_init(|| {
        let mut r = Rng(0x2545_F491);
        let df = RATE / NOISE as f32;
        let mut lo = 60.0;
        BANDS
            .iter()
            .map(|hi| {
                let (a, b) = ((lo / df) as usize, ((hi / df) as usize).min(NOISE / 2 - 1));
                lo = *hi;
                let (mut re, mut im) = (vec![0.0f32; NOISE], vec![0.0f32; NOISE]);
                let g = 1.0 / ((b.max(a + 1) - a) as f32 / 2.0).sqrt();
                for k in a..b.max(a + 1) {
                    let p = r.next() * TAU;
                    (re[k], im[k]) = (g * p.cos(), g * p.sin());
                }
                fft(&mut re, &mut im);
                re
            })
            .collect()
    })
}
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut b = n >> 1;
        while j & b != 0 {
            j ^= b;
            b >>= 1;
        }
        j |= b;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let w: Vec<(f32, f32)> = (0..n / 2).map(|k| (TAU * k as f32 / n as f32).sin_cos()).collect();
    let mut len = 2;
    while len <= n {
        let (h, st) = (len / 2, n / len);
        for s in (0..n).step_by(len) {
            for k in 0..h {
                let (wi, wr) = w[k * st];
                let (a, b) = (s + k, s + k + h);
                let (xr, xi) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                (re[b], im[b]) = (re[a] - xr, im[a] - xi);
                re[a] += xr;
                im[a] += xi;
            }
        }
        len *= 2;
    }
}

fn held(l: Look, key: f32) -> [Buf; 3] {
    LAYERS.map(|v| render(l, &tone(l, key, v), key, v))
}
fn amp(db: f32) -> f32 {
    if db <= FLOOR + 1.0 { 0.0 } else { 10f32.powf(db / 20.0) }
}
/// Frames to sound: one wave for every frame, gliding from one to the next.
fn render(l: Look, t: &Tone, key: f32, loud: f32) -> Buf {
    let players = crowd(l.inst);
    let secs = if players > 1 { 1.8 } else { 1.15 };
    let start = (t.onset.len() as f32 * ONSET * RATE) as usize + (HOLD * RATE) as usize;
    let round = (secs * RATE) as usize;
    // A whole number of waves goes round.
    let f = (hz(key) * round as f32 / RATE).round().max(1.0) * RATE / round as f32;
    let most = ((RATE * 0.46 / f) as usize).clamp(1, TABLE / 2 - 1);
    // The same phases at every strength, scattered so that the peaks stay low.
    let mut r = Rng(0x9E37_79B9 ^ (key as u32).wrapping_mul(7919) ^ ((l.inst as u32) << 9) ^ (l.chair as u32).wrapping_mul(0x5BD1_E995));
    let wave = |f: &Frame, phases: &[f32]| -> Vec<f32> {
        let (mut re, mut im) = (vec![0.0f32; TABLE], vec![0.0f32; TABLE]);
        for (k, v) in f.harm.iter().enumerate().take(most) {
            let a = amp(*v);
            (re[k + 1], im[k + 1]) = (a * phases[k].cos(), a * phases[k].sin());
        }
        fft(&mut re, &mut im);
        re.push(re[0]);
        re
    };
    let frames: Vec<&Frame> = t.onset.iter().chain(&t.hold).collect();
    let (on, all) = (t.onset.len(), frames.len());
    // Which two frames sound at a moment.
    let hold = t.hold.len();
    let at = |i: usize| -> (usize, usize, f32) {
        let s = i as f32 / RATE;
        let z = on as f32 * ONSET;
        if s < z {
            let q = s / ONSET;
            return (q as usize, (q as usize + 1).min(all - 1), q.fract());
        }
        // There and back again, so that the end meets the beginning.
        let q = (s - z) / HOLD;
        if i < start {
            return (on, on + 1.min(hold - 1), q.min(1.0));
        }
        let half = (hold - 2).max(1).min((secs / HOLD / 2.0) as usize) as f32;
        let u = (i - start) as f32 / round as f32;
        let q = 1.0 + half * (1.0 - (u * 2.0 - 1.0).abs());
        let k = (q as usize).min(hold - 1);
        (on + k, on + (k + 1).min(hold - 1), q - k as f32)
    };
    let total = start + round;
    // One player, and the breath or the hair apart from the tone. Every player has phases of his
    // own: copies of one wave that drift against each other would sweep like a flanger.
    let step = f as f64 / RATE as f64;
    let mut one = || -> Vec<f32> {
        let phases: Vec<f32> = (0..TABLE / 2).map(|_| r.next() * TAU).collect();
        let waves: Vec<Vec<f32>> = frames.iter().map(|f| wave(f, &phases)).collect();
        (0..total).map(|i| {
            let (a, b, r) = at(i);
            let q = (i as f64 * step).fract() as f32 * TABLE as f32;
            let (k, p) = (q as usize, q.fract());
            let v = |w: &Vec<f32>| w[k] + (w[k + 1] - w[k]) * p;
            v(&waves[a]) * (1.0 - r) + v(&waves[b]) * r
        }).collect()
    };
    let xs: Vec<Vec<f32>> = (0..players).map(|_| one()).collect();
    let shift = r.next();
    let (mut o, turn) = if players == 1 { (xs.into_iter().next().unwrap(), start) } else { together(&xs, start, round, l, f, &mut r) };
    // The hiss of one player must not be that of another either.
    let shift = (shift * NOISE as f32) as usize;
    // Loudness of the tone when it has settled.
    let w: f32 = {
        let h = t.hold.iter().map(|f| f.harm.iter().enumerate().map(|(k, v)| amp(*v).powi(2) * 0.5 * heard(hz(key) * (k + 1) as f32)).sum::<f32>()).sum::<f32>() / hold as f32;
        (h * players as f32).sqrt().max(1e-6)
    };
    let rush = rush();
    let own = (players as f32).sqrt() / 2f32.sqrt();
    let len = o.len();
    let blocks: Vec<[f32; BANDS.len()]> = (0..=len / 64 + 1).map(|b| {
        let (i, j, r) = at((b * 64).min(total - 1));
        std::array::from_fn(|n| mix(amp(frames[i].noise[n]), amp(frames[j].noise[n]), r) * own)
    }).collect();
    let lap = (0.05 * RATE) as usize;
    for (n, band) in rush.iter().enumerate() {
        if blocks.iter().all(|b| b[n] < 1e-4) {
            continue;
        }
        for (i, o) in o.iter_mut().enumerate() {
            let (a, b, r) = (blocks[i / 64][n], blocks[i / 64 + 1][n], (i % 64) as f32 / 64.0);
            let mut v = band[(i + 977 * n + shift) % NOISE];
            // The end of the round melts into what came before it.
            if i + lap >= len {
                let q = (i + lap - len) as f32 / lap as f32 * std::f32::consts::FRAC_PI_2;
                v = v * q.cos() + band[(i + 977 * n + shift + NOISE * 8 - (len - turn)) % NOISE] * q.sin();
            }
            *o += v * (a + (b - a) * r);
        }
    }
    let peak = o.iter().fold(1e-6f32, |a, v| a.max(v.abs()));
    let full = 0.95 / peak;
    // Where it reaches two thirds of its strength.
    let win = (0.006 * RATE) as usize;
    let e = |a: usize| o[a..(a + win).min(len)].iter().map(|v| v * v).sum::<f32>();
    let settled = (turn..turn + round / 2).step_by(win).map(e).sum::<f32>() / (round / 2 / win) as f32;
    let quick = (0..turn).step_by(win).find(|a| e(*a) > settled * 0.42).unwrap_or(0);
    let mut b = Buf { rise: vec![], hit: 0, peak: 0, y: vec![], x: o.iter().map(|v| (v * full * 32767.0) as i16).collect(), key: 69.0 + 12.0 * (f / 440.0).log2(), rate: RATE, turn, fall: 0.0, gain: 0.1 / w / full, quick, loud };
    (b.rise, b.hit, b.peak) = rise(&b);
    b
}
/// Several players: each comes in a little apart, wavers in its own way and has its own vibrato.
fn together(xs: &[Vec<f32>], start: usize, round: usize, l: Look, f: f32, r: &mut Rng) -> (Vec<f32>, usize) {
    let late = (0.03 * RATE) as usize;
    let turn = start + late;
    let mut o = vec![0.0f32; turn + round];
    let reeds = matches!(l.inst, Inst::Accordion | Inst::Synth);
    let secs = round as f32 / RATE;
    for (p, x) in xs.iter().enumerate() {
        let lag = if reeds { 0.0 } else { r.next() * late as f32 * 0.8 };
        // Shifts in time: slow wandering, and vibrato at a rate that fits into the round.
        let cents = |c: f32, k: f32| c / 1731.0 * secs * RATE / (TAU * k);
        let (a1, p1) = (cents(if reeds { 0.0 } else { 3.0 + 4.0 * r.next() }, 1.0), r.next() * TAU);
        let (a2, p2) = (cents(if reeds { 0.0 } else { 3.0 + 3.0 * r.next() }, 2.0), r.next() * TAU);
        let rate = (secs * (5.0 + 1.5 * r.next())).round();
        let deep = match l.inst { _ if l.still || reeds => 0.0, Inst::Choir => 20.0, Inst::Contrabasses => 6.0, Inst::Cellos => 9.0, _ => 11.0 };
        let (av, pv) = (cents(deep * (0.6 + 0.8 * r.next()), rate), r.next() * TAU);
        // Reeds are tuned apart: a whole wave more in every so many rounds would click, so one more in each.
        let slip = if reeds && p == 1 { 2.0 * RATE / f } else { 0.0 };

        let mut shift = 0.0;
        let mut next = 0.0;
        for i in 0..o.len() {
            if i % 32 == 0 {
                let at = |i: usize| {
                    let u = (i as f32 - turn as f32) / round as f32 * TAU;
                    let grow = ((i as f32 / RATE - 0.08) / 0.25).clamp(0.0, 1.0);
                    a1 * (u + p1).sin() + a2 * (2.0 * u + p2).sin() + av * grow * (rate * u + pv).sin() + slip * (i as f32 - turn as f32) / round as f32
                };
                shift = at(i);
                next = at(i + 32);
            }
            let s = shift + (next - shift) * (i % 32) as f32 / 32.0;
            let q = i as f32 - lag - (a1 + a2 + av) + s;
            if q < 0.0 {
                continue;
            }
            let (k, r) = (q as usize, q.fract());
            let v = |k: usize| x[if k >= start + round { k - round } else { k }];
            o[i] += v(k) + (v(k + 1) - v(k)) * r;
        }
    }
    (o, turn)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    #[test]
    fn the_sound_file_has_everything() {
        let l = library();

        for set in ["violins.short", "violins.pizz", "real.piano", "real.horn", "real.flute.short", "real.oboe.vib", "real.violins", "real.guitar.steel", "real.guitar.nylon", "real.guitar.electric", "real.bass", "real.kit", "real.brush", "real.upright", "timpani", "bells", "trumpet.harmon", "horn.stopped"] {
            assert!(l.get(set).is_some_and(|l| l.len() >= 3), "{set}");
        }
        for k in 27..88 {
            let (key, _, _) = drum(k);
            assert!(l["real.kit"].iter().any(|e| e.key == key), "drum {k} → {key}");
        }
    }
}
