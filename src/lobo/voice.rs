//! One note while it sounds.

use super::breath::Breath;
use super::room::Biquad;
use super::book::{plan, Book, Buf, Plan, Sound, LAYERS};
use super::read::{Family, Inst, Manner, Way};
use super::string::Plucked;
use crate::perform::Hit;
use std::f32::consts::TAU;
use std::sync::{Arc, OnceLock};

enum Kind {
    Nothing,
    /// Keeps sounding; the place is the same in all three layers.
    Held { s: Arc<OnceLock<Sound>>, at: f64, deep: f32, speed: f32 },
    Once { s: Arc<OnceLock<Sound>>, at: f64, up: f32, fell: f32, lp: [f32; 2], cut: f32, tint: f32, damp: f32, low: f32 },
    /// A recorded player; `alive` when the vibrato is the player's own.
    Blown { s: Arc<OnceLock<Sound>>, at: f64, up: f32, lp: [f32; 2], dark: f32, deep: f32, speed: f32, alive: bool },
    String(Box<Plucked>),
}
pub struct Voice {
    pub player: usize,
    pub lane: u8,
    pub line: u16,
    /// Key of the drum kit, 0 for anything else.
    pub drum: u8,
    pub inst: Inst,
    kind: Kind,
    key: f32,
    t: u32,
    end: u32,
    /// 0–1: coming in and going out.
    env: f32,
    attack: f32,
    release: f32,
    off: bool,
    /// Ends by itself, whatever is written.
    rings: bool,
    gain: f32,
    vel: f32,
    accent: f32,
    manner: Manner,
    curve: Vec<(f32, f32)>,
    fade: i8,
    /// Comes from the note before by so many half steps.
    glide: f32,
    was: f32,
    step: f64,
    vib: f32,
    /// Chance, a little different for every note.
    luck: [f32; 3],
    /// Noise of a struck wood or a string that hits the fingerboard.
    tick: f32,
    tick_lp: f32,
    seed: u32,
    /// Samples to wait: no two players, and no two fingers, begin at the very same moment.
    wait: u32,
    /// The little air in the soft tones of a jazz saxophone, and how much of it in the scale of the sound.
    breath: Option<(Breath, f32)>,
    /// The amplifier it goes through, and how strong the score wants it there.
    pub drive: f32,
    pub force: f32,
    /// Seconds a glide takes.
    slow: f32,
    body: Vec<(Biquad, f32)>,
    /// Seconds from nothing to full strength; 0 when the beginning stays as it was recorded.
    rise: f32,
    /// How much stronger the first moment is.
    punch: f32,
    /// Seconds since the recording began to go round, and a filter that closes from then on.
    round: f32,
    shade: [f32; 2],
    /// Where a recording from one microphone sits: left above 0.
    lean: f32,
}
/// How much of the breath a loudness lets through: all of it at p, none at mp. Who blows harder
/// has a full tone again.
fn hush(level: f32) -> f32 {
    ((0.48 - level) / 0.07).clamp(0.0, 1.0)
}
/// How much of a jazz saxophone's soft tone is air.
const AIR: f32 = 0.24;
fn line_at(c: &[(f32, f32)], t: f32) -> f32 {
    let i = c.partition_point(|p| p.0 <= t);
    match (i.checked_sub(1).map(|i| c[i]), c.get(i)) {
        (Some(a), Some(b)) => a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0).max(1e-6),
        (Some(a), None) => a.1,
        (None, b) => b.map_or(0.0, |b| b.1),
    }
}
/// Vibrato: half steps to each side, times a second, seconds before it begins.
fn vibrato(i: Inst) -> (f32, f32) {
    use Inst::*;
    match i {
        Violin => (0.17, 5.9),
        Viola => (0.15, 5.6),
        Cello => (0.14, 5.3),
        Contrabass | Contrabasses => (0.07, 4.8),
        Flute => (0.08, 5.2),
        Piccolo => (0.06, 5.6),
        Oboe | CorAnglais => (0.08, 5.4),
        Bassoon | Contrabassoon => (0.06, 5.0),
        SopranoSax | AltoSax | TenorSax | BaritoneSax => (0.1, 5.1),
        Recorder => (0.03, 4.8),
        Trumpet | Flugelhorn => (0.06, 5.2),
        Trombone | Euphonium => (0.06, 5.0),
        Singer => (0.4, 5.6),
        _ => (0.0, 5.0),
    }
}
/// The left hand of a string player: how fast and how wide the vibrato is at a place in the note,
/// next to its usual self. It begins slowly, gets faster and wider and calms down again. A short
/// note has no time for that.
fn hand(along: f32, secs: f32, luck: f32) -> (f32, f32) {
    let top = 0.44 + 0.16 * luck;
    let u = along.clamp(0.0, 1.0);
    let s = if u < top { u / top } else { (1.0 - u) / (1.0 - top) };
    let s = s * s * (3.0 - 2.0 * s);
    let much = ((secs - 0.3) / 0.7).clamp(0.0, 1.0);
    (1.0 + much * (0.47 * s - 0.32), 1.0 + much * (0.55 * s - 0.5))
}
/// The body of a string instrument answers some tones more than others. The vibrato moves the
/// harmonics across these places, and that makes it shimmer.
fn body(i: Inst, rate: f32) -> Vec<(Biquad, f32)> {
    let size = match i {
        Inst::Violin => 1.0,
        Inst::Viola => 0.78,
        _ => 0.36,
    };
    // A cello's vibrato is narrow, so its places are closer and stronger.
    let (sharp, much) = if i == Inst::Cello { (40.0, 1.8) } else { (28.0, 1.0) };
    let places = [1050.0, 1390.0, 1830.0, 2400.0, 3100.0, 4000.0, 5300.0, 6900.0];
    places.iter().zip([0.4, -0.3].iter().cycle()).take(if i == Inst::Cello { 8 } else { 6 }).map(|(f, g)| (Biquad::band(f * size, sharp, rate), g * much)).collect()
}
/// The longest a staccato note is held, seconds to die away after it, and how much stronger it begins.
/// Big instruments need a little longer to be heard as a note.
fn staccato(i: Inst) -> Option<(f32, f32, f32)> {
    use Inst::*;
    Some(match i {
        Violin | Viola => (0.1, 0.09, 0.7),
        Cello => (0.12, 0.1, 0.7),
        Violins | Violas => (0.11, 0.11, 0.7),
        Cellos => (0.13, 0.12, 0.7),
        Contrabass | Contrabasses => (0.15, 0.14, 0.7),
        Flute | Piccolo | Recorder | Clarinet | Oboe | CorAnglais => (0.1, 0.07, 0.6),
        SopranoSax | AltoSax | TenorSax | Bagpipe | Accordion => (0.11, 0.07, 0.6),
        Bassoon | BassClarinet | BaritoneSax => (0.12, 0.08, 0.6),
        Contrabassoon => (0.15, 0.1, 0.6),
        Trumpet | Flugelhorn => (0.1, 0.07, 0.7),
        Horn | Trombone => (0.12, 0.09, 0.7),
        Euphonium | Tuba => (0.14, 0.1, 0.7),
        Singer => (0.14, 0.1, 0.5),
        Choir => (0.16, 0.14, 0.5),
        Organ => (0.14, 0.08, 0.2),
        // What is struck or plucked has its strength at the beginning already.
        Piano | ElectricPiano | Harpsichord | Synth | NylonGuitar | SteelGuitar | ElectricGuitar | ElectricBass | Ukulele | Banjo | Mandolin => (0.17, 0.1, 0.0),
        _ => return None,
    })
}
/// Seconds in which a held tone rises from a tenth to nine tenths of its strength. Woodwinds, brass
/// and solo strings follow published measurements: long for bows, S-shaped and near 0.1 s for flute
/// and clarinet, very short for double reeds and the trumpet, much longer for the trombone.
fn rises(i: Inst) -> Option<f32> {
    use Inst::*;
    Some(match i {
        Violin => 0.12,
        Viola => 0.135,
        Cello => 0.15,
        Contrabass => 0.17,
        Violins | Violas => 0.15,
        Cellos | Contrabasses => 0.18,
        Flute | Clarinet => 0.1,
        Piccolo | Recorder => 0.08,
        BassClarinet => 0.11,
        Oboe | CorAnglais | Bassoon => 0.02,
        Contrabassoon => 0.035,
        SopranoSax | AltoSax | TenorSax => 0.045,
        BaritoneSax => 0.055,
        Trumpet => 0.012,
        Flugelhorn => 0.02,
        Horn => 0.05,
        Trombone => 0.075,
        Euphonium => 0.07,
        Tuba => 0.08,
        Singer => 0.13,
        Choir => 0.18,
        Organ => 0.05,
        Accordion => 0.06,
        Bagpipe => 0.03,
        _ => return None,
    })
}
/// Seconds to die away after the end, and the loudness in the orchestra in dB.
fn habit(i: Inst) -> (f32, f32) {
    use Inst::*;
    match i {
        Violin => (0.16, 0.0),
        Viola => (0.17, 0.0),
        Cello => (0.19, 0.0),
        Contrabass => (0.22, 1.0),
        Violins | Violas => (0.24, 2.0),
        Cellos | Contrabasses => (0.28, 3.0),
        Flute => (0.34, -1.0),
        Recorder => (0.2, -1.0),
        Piccolo => (0.26, -2.0),
        Oboe | CorAnglais => (0.09, -1.0),
        Clarinet | BassClarinet => (0.34, -1.0),
        Bassoon | Contrabassoon => (0.1, 0.0),
        SopranoSax | AltoSax | TenorSax | BaritoneSax => (0.1, 1.0),
        Horn => (0.15, 2.0),
        Trumpet | Flugelhorn => (0.11, 2.0),
        Trombone => (0.12, 3.0),
        Euphonium | Tuba => (0.15, 3.0),
        Singer => (0.16, 1.0),
        Choir => (0.32, 1.0),
        Organ => (0.12, 0.0),
        Accordion | Bagpipe => (0.07, -1.0),
        Synth => (0.12, -2.0),
        Piano => (0.2, 3.0),
        ElectricPiano => (0.15, 0.0),
        Harpsichord => (0.09, -5.0),
        Celesta => (0.4, -4.0),
        Vibraphone => (0.6, -3.0),
        Harp => (1.6, 0.0),
        Timpani => (1.0, 3.0),
        // A kit sits under the tune, not over it; `balance` measures it.
        Drums => (0.12, -7.0),
        _ => (0.12, 0.0),
    }
}
impl Voice {
    /// `before`: the key of the note this one grows out of.
    pub fn new(h: &Hit, book: &Book, rate: f32, seed: u32, before: Option<f32>) -> Option<Voice> {
        let m = &h.manner;
        let mut seed = seed.wrapping_mul(2654435761).wrapping_add(h.key as u32 * 77) | 1;
        let mut luck = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f32 / u32::MAX as f32
        };
        let luck = [luck(), luck(), luck()];
        let (release, db) = habit(m.inst);
        // Brushes are soft already.
        let db = if m.brush && m.inst == Inst::Drums { db + 4.0 } else { db };
        let family = m.inst.family();
        let legato = m.legato && before.is_some() && m.way != Way::Short;
        let secs = h.dur as f32;
        let mut v = Voice {
            player: h.player,
            lane: h.lane,
            line: m.line,
            drum: if m.inst == Inst::Drums { h.key } else { 0 },
            inst: m.inst,
            kind: Kind::Nothing,
            key: h.key as f32,
            t: 0,
            end: (secs * rate) as u32,
            env: 0.0,
            attack: 1.0 / (rate * if legato { 0.045 } else { 0.004 }),
            release: (-4.6 / (release * rate)).exp(),
            off: false,
            rings: false,
            gain: 10f32.powf((db + (luck[0] - 0.5) * 1.2) / 20.0),
            vel: (h.vel - m.accent).max(0.01),
            accent: m.accent,
            manner: m.clone(),
            curve: h.curve.clone(),
            fade: h.fade,
            glide: before.map_or(0.0, |b| if legato { (b - h.key as f32).clamp(-2.0, 2.0) * 0.6 } else { 0.0 }),
            was: 0.0,
            step: 0.0,
            vib: 0.0,
            luck,
            tick: 0.0,
            tick_lp: 0.0,
            seed,
            wait: match family {
                _ if legato => 0,
                Family::Struck | Family::Fretted | Family::Wind | Family::Brass => (luck[1] * 0.009 * rate) as u32,
                Family::Drums => (luck[1] * 0.004 * rate) as u32,
                _ => 0,
            },
            breath: None,
            drive: m.drive,
            force: 0.1 * 10f32.powf((h.vel - 1.0) * 1.7),
            slow: 0.022,
            body: vec![],
            rise: 0.0,
            punch: 0.0,
            round: 0.0,
            shade: [0.0; 2],
            lean: 0.0,
        };
        let sax = matches!(m.inst, Inst::SopranoSax | Inst::AltoSax | Inst::TenorSax | Inst::BaritoneSax);
        let mut scale = 1.0;
        match plan(h) {
            Plan::String => {
                v.kind = Kind::String(Box::new(Plucked::new(m.inst, h.key, h.vel, h.tone, seed, rate)));
                v.gain *= 10f32.powf((h.vel - 1.0) * 1.3);
                (v.attack, v.vel, v.accent) = (1.0, 1.0, 0.0);
            }
            Plan::Once { id, up, gain, tint, damp } => {
                let s = book.get(&id)?;
                let Some(Sound::Once(b)) = s.get() else { return None };
                // Softer than it was recorded is duller too.
                let d = if family == Family::Drums { h.vel.powf(1.6) } else { h.vel } - b.loud;
                // A light stroke has less of a click and less sizzle than the same drum turned down.
                // Brushes are light by themselves.
                let light = if family == Family::Drums && !m.brush { (0.62 - h.vel).max(0.0) } else { 0.0 };
                let d = d - light * 1.4;
                let cut = if d < -0.02 { 1.0 - (-TAU * (15000.0 * 2f32.powf(d * 5.0)) / rate).exp() } else { 1.0 };
                let bowed = family == Family::Bowed;
                let blown = matches!(family, Family::Wind | Family::Brass);
                v.gain *= gain * b.gain * 10f32.powf((h.vel - 1.0) * if bowed { 1.35 } else { 1.7 }) * match m.way {
                    _ if b.gain != 1.0 => 1.0,
                    _ if !bowed => 0.8,
                    Way::Short => 0.36,
                    _ => 0.48,
                };
                v.rings = bowed || blown || matches!(m.inst, Inst::Drums | Inst::Marimba | Inst::Xylophone | Inst::Glockenspiel | Inst::TubularBells) || m.inst == Inst::Piano && h.key > 88;
                (v.attack, v.vel, v.accent) = (1.0, 1.0, 0.0);
                if light > 0.0 {
                    v.attack = 1.0 / (1.0 + rate * 0.008 * light);
                    v.gain *= 10f32.powf(-light * 0.5);
                }
                if m.jazz && m.inst == Inst::Contrabass && matches!(m.way, Way::Pizz | Way::Snap) {
                    // The string sounds until the finger goes to the next note.
                    (v.rings, v.end, v.release) = (false, (secs * 1.06 * rate) as u32, (-4.6 / (0.14 * rate)).exp());
                }
                if m.brush && b.y.is_empty() {
                    v.lean = match h.key {
                        42 | 44 | 46 => 0.3,
                        49 | 55 | 57 => 0.35,
                        51 | 53 | 59 => -0.35,
                        41 | 43 => -0.3,
                        45 | 47 => -0.1,
                        48 | 50 => 0.12,
                        _ => 0.0,
                    };
                }
                match m.way {
                    Way::Stir => {
                        // Nobody hears where the brush begins, only that it goes round.
                        (v.rings, v.attack, v.release) = (false, 1.0 / (0.03 * rate), (-4.6 / (0.16 * rate)).exp());
                        v.gain /= 10f32.powf((h.vel - 1.0) * 1.7);
                    }
                    Way::Snap => v.tick = 0.9,
                    Way::Legno => {
                        v.tick = 0.5;
                        v.gain *= 1.3;
                        (v.rings, v.end, v.release) = (false, (0.02 * rate) as u32, (-4.6 / (0.12 * rate)).exp());
                    }
                    _ => {}
                }
                // A short note is felt where it is loudest, so the breath before it is cut down.
                let at = if blown { b.quick as f64 - 0.02 * b.rate as f64 } else { 0.0 }.max(0.0);
                if at > 0.0 {
                    v.attack = 1.0 / (rate * 0.006);
                }
                v.kind = Kind::Once { s: s.clone(), at, up, fell: 1.0, lp: [0.0; 2], cut, tint, damp, low: 0.0 };
                scale = b.gain;
            }
            Plan::Blown { id, up, dark, alive } => {
                let s = book.get(&id)?;
                let Some(Sound::Once(b)) = s.get() else { return None };
                let (quick, r) = (b.quick as f64, b.rate as f64);
                let at = if m.way == Way::Stroke && family == Family::Bowed {
                    // Every stroke of a tremolo is another one.
                    quick + luck[2] as f64 * 0.8 * r
                } else if legato {
                    // Somewhere in the held part, never twice the same.
                    (quick + (0.12 + 0.25 * luck[2] as f64) * r).min(b.turn as f64)
                } else if m.way == Way::Stroke {
                    quick * 0.9
                } else if secs < 0.3 || m.accent > 0.08 || m.way == Way::Short {
                    quick - 0.025 * r
                } else {
                    quick - 0.055 * r
                };
                v.attack = 1.0 / (rate * if legato && family == Family::Bowed { 0.05 } else if legato { 0.035 } else { 0.008 });
                if m.way == Way::Stroke {
                    (v.attack, v.release) = (1.0 / (rate * 0.012), (-4.6 / (0.07 * rate)).exp());
                }
                // Keys and valves change the note at once; only a slide has to travel.
                if m.inst != Inst::Trombone && family != Family::Bowed {
                    v.glide = 0.0;
                }
                let (mut deep, speed) = vibrato(m.inst);
                if m.jazz && sax {
                    deep = 0.26;
                    // The longer notes are reached from below.
                    if !legato && secs > 0.32 && m.way == Way::Ord && luck[1] > 0.3 {
                        (v.glide, v.slow) = (-0.5 - 0.7 * luck[1], 0.05);
                    }
                }
                v.gain *= b.gain;
                scale = b.gain;
                if family == Family::Bowed && !alive {
                    v.body = body(m.inst, rate);
                }
                v.kind = Kind::Blown { s: s.clone(), at: at.max(0.0), up, lp: [0.0; 2], dark, deep: if alive { 0.0 } else { deep * m.vib * (0.85 + 0.3 * luck[1]) }, speed: speed * (0.95 + 0.1 * luck[2]), alive };
            }
            Plan::Held(id) => {
                let s = book.get(&id)?;
                let Some(Sound::Held(l)) = s.get() else { return None };
                // A note that goes on from another has no beginning of its own; short ones speak at once.
                let quick = l[1].quick as f64;
                let at = if legato {
                    l[1].turn as f64 * 0.8
                } else if m.way == Way::Stroke {
                    quick * 0.9
                } else if secs < 0.3 || m.accent > 0.08 || m.way == Way::Short {
                    quick * (0.75 * (1.0 - (secs - 0.1) * 1.5).clamp(0.3, 1.0)) as f64
                } else {
                    0.0
                };
                if m.way == Way::Stroke {
                    v.attack = 1.0 / (rate * 0.012);
                    v.release = (-4.6 / (0.07 * rate)).exp();
                }
                let (deep, speed) = vibrato(m.inst);
                if m.inst == Inst::Cello {
                    v.body = body(m.inst, rate);
                }
                v.kind = Kind::Held { s: s.clone(), at, deep: deep * m.vib * (0.85 + 0.3 * luck[1]), speed: speed * (0.95 + 0.1 * luck[2]) };
            }
        }
        // ---- the way into the note
        if let (Some(r), false, Way::Ord | Way::Harm | Way::Flutter) = (rises(m.inst), legato, m.way) {
            if let Kind::Held { s, at, .. } | Kind::Blown { s, at, .. } = &mut v.kind {
                let b = match s.get() {
                    Some(Sound::Held(l)) => &l[1],
                    Some(Sound::Once(b)) => b,
                    None => return None,
                };
                // Louder and accented notes speak sooner, and a short note has to.
                let r = (r * (1.25 - 0.45 * h.vel) * if m.accent > 0.08 { 0.6 } else { 1.0 }).min(secs * 0.28);
                // From a tenth to nine tenths is 0.59 of a cosine's way.
                v.rise = r / 0.59;
                let from = b.rise.iter().position(|e| *e > 0.2).unwrap_or(0) as f64 * 0.004 - 0.004;
                *at = (from * b.rate as f64).max(0.0);
                v.attack = 1.0 / (rate * 0.004);
            }
        }
        let blown = matches!(family, Family::Wind | Family::Brass);
        if let (Way::Short, Some((most, gone, punch))) = (m.way, staccato(m.inst)) {
            // Longer written notes give longer dots, but never more than a touch.
            let hold = (most * (1.0 - (-secs / (most * 1.2)).exp())).max(0.045);
            (v.end, v.rings, v.release, v.punch) = ((hold * rate) as u32, false, (-4.6 / (gone * rate)).exp(), punch);
            // Some were recorded louder than their long notes: a dot stands out, but doesn't jump out.
            v.gain *= 10f32.powf(match m.inst {
                Inst::Violins => -5.0,
                Inst::Flute | Inst::SopranoSax => -4.0,
                Inst::Violin | Inst::Viola | Inst::Violas | Inst::Choir => -3.0,
                _ => 0.0,
            } / 20.0);
            // At once: from where the recording has got going, with just enough before it for the tongue or the bow.
            if let (true, Kind::Held { s, at, .. } | Kind::Blown { s, at, .. } | Kind::Once { s, at, .. }) = (punch > 0.0, &mut v.kind) {
                let b = match s.get() {
                    Some(Sound::Held(l)) => &l[1],
                    Some(Sound::Once(b)) => b,
                    None => return None,
                };
                *at = (b.hit as f64 - 0.012 * b.rate as f64).max(0.0);
                v.attack = 1.0 / (rate * 0.005);
            }
        } else if blown && v.rings && matches!(v.kind, Kind::Once { .. }) {
            // A quick note stops for the next one, however long the recorded one was.
            (v.rings, v.end) = (false, (secs.max(0.06) * rate) as u32);
        }
        // A short note has no time to die away slowly either.
        if matches!(family, Family::Wind) && !v.rings {
            v.release = v.release.min((-4.6 / ((0.08 + 0.6 * secs) * rate)).exp());
        }
        // A jazz saxophone always has some air in its soft tones.
        if m.jazz && sax {
            let f = 440.0 * 2f32.powf((h.key as f32 - 69.0) / 12.0);
            v.breath = Some((Breath::new(f, rate, seed ^ 0x6D2B_79F5), 0.1 * AIR.powf(1.3) / scale));
        }
        Some(v)
    }
    /// How much of it the room hears. A jazz bass is recorded close by.
    pub fn far(&self) -> f32 {
        if self.manner.jazz && self.manner.inst == Inst::Contrabass { 0.3 } else { 1.0 }
    }
    /// The left hand goes on with a string that sounds already.
    pub fn carry(&mut self, h: &Hit, rate: f32) {
        let up = h.key as f32 - self.key;
        self.curve = h.curve.iter().map(|c| (c.0, c.1 + up)).collect();
        if self.curve.is_empty() {
            self.curve.push((0.0, up));
        }
        (self.t, self.end, self.fade) = (0, (h.dur as f32 * rate) as u32, h.fade);
        if let Kind::String(s) = &mut self.kind {
            s.carry(h.join, h.vel);
        } else if h.join == crate::strings::Join::Hammer {
            // The finger falling on the fret gives it a little new life.
            (self.tick, self.gain) = (0.05, self.gain * 1.1);
        }
    }
    pub fn sounds_on(&self) -> bool {
        !self.off
    }
    /// The key it has reached.
    pub fn now(&self) -> f32 {
        self.key + self.curve.last().map_or(0.0, |c| c.1)
    }
    /// Ends it now; `secs` says how fast.
    pub fn stop(&mut self, secs: f32, rate: f32) {
        (self.end, self.rings) = (self.t, false);
        self.release = self.release.min((-4.6 / (secs * rate)).exp());
    }
    /// Adds a block to `out`, and to `side` half the difference between left and right. False when
    /// the note is over.
    pub fn render(&mut self, out: &mut [f32], side: &mut [f32], rate: f32) -> bool {
        let n = out.len();
        if self.wait > 0 {
            self.wait = self.wait.saturating_sub(n as u32);
            return true;
        }
        let secs = self.t as f32 / rate;
        let along = (self.t + n as u32) as f32 / self.end.max(1) as f32;
        let over = self.t >= self.end && !self.rings;
        if over && !self.off {
            self.off = true;
            if let Kind::String(s) = &mut self.kind {
                s.damp(0.12);
            }
        }
        // ---- loudness
        let level = if self.manner.swell.is_empty() { self.vel } else { line_at(&self.manner.swell, along.min(1.0)) };
        let hush = if self.breath.is_some() { hush(level) } else { 0.0 };
        let level = (level + self.accent * (0.35 + 0.65 * (-secs / 0.14).exp())).clamp(0.0, 1.0);
        let swell = match self.fade {
            0 => 1.0,
            1 => along.min(1.0),
            -1 => (1.0 - along).max(0.0),
            _ => (1.0 - (along * 2.0 - 1.0).abs()).max(0.0),
        };
        // ---- pitch
        let mut bend = if self.curve.is_empty() { 0.0 } else { line_at(&self.curve, along) };
        if self.glide != 0.0 {
            self.glide *= (-(n as f32) / (self.slow * rate)).exp();
            bend += self.glide;
        }
        let bowed = self.inst.family() == Family::Bowed;
        let (quick, far) = if bowed { hand(along, self.end as f32 / rate, self.luck[0]) } else { (1.0, 1.0) };
        let mut wobble = 1.0;
        let mut alive = true;
        let mut block = [0.0f32; 64];
        let block = &mut block[..n];
        let mut wide = [0.0f32; 64];
        let mut is_wide = false;
        match &mut self.kind {
            Kind::Held { s, at, deep, speed } => {
                let Some(Sound::Held(l)) = s.get() else { return false };
                let from = if self.manner.legato { 0.05 } else { 0.16 };
                let grow = ((secs - from) / 0.35).clamp(0.0, 1.0) * far;
                self.vib = (self.vib + *speed * quick * n as f32 / rate).fract();
                let wave = (self.vib * TAU).sin() * grow;
                // Nobody holds a tone quite still.
                let drift = 0.018 * ((secs * 0.9 + self.luck[0] * 6.0).sin() + (secs * 2.3 + self.luck[1] * 6.0).sin()) + (self.luck[2] - 0.5) * 0.03;
                bend += wave * *deep + if self.inst.family() == Family::Bellows { 0.0 } else { drift };
                wobble += wave * *deep * 0.45;
                if self.manner.way == Way::Flutter {
                    wobble *= 0.68 + 0.42 * (secs * 25.0 * TAU).sin();
                }
                // ---- between the layers
                let q = level + wave * *deep * 0.12;
                let (i, r) = if q < LAYERS[1] { (0, ((q - LAYERS[0]) / (LAYERS[1] - LAYERS[0])).clamp(0.0, 1.0)) } else { (1, ((q - LAYERS[1]) / (LAYERS[2] - LAYERS[1])).clamp(0.0, 1.0)) };
                let (a, b) = (&l[i], &l[i + 1]);
                let (ga, gb) = (a.gain * (1.0 - r) / 32768.0, b.gain * r / 32768.0);
                let to = (a.rate / rate * 2f32.powf((self.key + bend - a.key) / 12.0)) as f64;
                if self.step == 0.0 {
                    self.step = to;
                }
                let mut run = Run::new(*at, self.step, to, a, n);
                for o in block.iter_mut() {
                    let (k, w) = run.next();
                    *o = 0.0;
                    if ga > 0.0 {
                        *o += pick(a, &a.x, k, w) * ga;
                    }
                    if gb > 0.0 {
                        *o += pick(b, &b.x, k, w) * gb;
                    }
                }
                *at = run.at();
                self.step = to;
            }
            Kind::Once { s, at, up, fell, lp, cut, tint, damp, low } => {
                let Some(Sound::Once(b)) = s.get() else { return false };
                let step = (b.rate / rate * 2f32.powf((*up + bend) / 12.0)) as f64;
                let round = b.turn < b.x.len();
                let falls = *fell < 1.0 || round && *at > b.turn as f64;
                let fall = if falls { 10f32.powf(b.fall * step as f32 / b.rate / 20.0) } else { 1.0 } * if *damp > 0.0 { 10f32.powf(-*damp / rate / 20.0) } else { 1.0 };
                let edge = 1.0 - (-TAU * 900.0 / rate).exp();
                let mut run = Run::new(*at, step, step, b, n);
                is_wide = !b.y.is_empty() || self.lean != 0.0;
                for (o, y) in block.iter_mut().zip(&mut wide) {
                    let (k, w) = run.next();
                    if !round && k >= b.x.len() {
                        alive = false;
                        break;
                    }
                    lp[0] += (pick(b, &b.x, k, w) * (*fell / 32768.0) - lp[0]) * *cut + 1e-18;
                    *o = lp[0];
                    if *tint != 0.0 {
                        // More or less of what lies above the ground of the tone.
                        *low += (*o - *low) * edge;
                        *o = *low * (1.0 - 0.45 * tint.max(0.0)) + (*o - *low) * if *tint > 0.0 { 1.0 + 0.6 * *tint } else { 1.0 + 0.8 * *tint };
                    }
                    if self.lean != 0.0 {
                        *y = *o * self.lean;
                    } else if is_wide {
                        lp[1] += (pick(b, &b.y, k, w) * (*fell / 32768.0) - lp[1]) * *cut + 1e-18;
                        *y = lp[1];
                    }
                    *fell *= fall;
                }
                *at = run.at();
                alive &= *fell > 0.0006;
                // High harmonics die away sooner. The part that goes round has all of them fall at the
                // same speed, so a filter closes meanwhile.
                if falls && round && self.inst.family() == Family::Struck {
                    self.round += n as f32 / rate;
                    let ground = 440.0 * 2f32.powf((self.key - 69.0) / 12.0);
                    let c = 1.0 - (-TAU * (15000.0 * 2f32.powf(-1.6 * self.round)).max(ground * 2.5) / rate).exp();
                    for (o, y) in block.iter_mut().zip(&mut wide) {
                        self.shade[0] += (*o - self.shade[0]) * c + 1e-18;
                        self.shade[1] += (*y - self.shade[1]) * c + 1e-18;
                        (*o, *y) = (self.shade[0], self.shade[1]);
                    }
                }
            }
            Kind::Blown { s, at, up, lp, dark, deep, speed, alive: own } => {
                let Some(Sound::Once(b)) = s.get() else { return false };
                // In jazz it comes late, at the end of the longer notes, and goes further.
                let from = if self.manner.jazz && !*own && !bowed { (self.end as f32 / rate * 0.45).max(0.35) } else if bowed { if self.manner.legato { 0.05 } else { 0.14 } } else if self.manner.legato { 0.1 } else { 0.25 };
                let grow = ((secs - from) / if bowed { 0.3 } else { 0.5 }).clamp(0.0, 1.0) * far;
                self.vib = (self.vib + *speed * quick * n as f32 / rate).fract();
                let wave = (self.vib * TAU).sin() * grow;
                // The recorded player wavers already.
                bend += wave * *deep + (self.luck[2] - 0.5) * if *own || bowed { 0.03 } else { 0.05 };
                if bowed && !*own {
                    // Nobody holds a tone quite still.
                    bend += 0.012 * ((secs * 0.9 + self.luck[0] * 6.0).sin() + (secs * 2.3 + self.luck[1] * 6.0).sin());
                }
                wobble += wave * *deep * 0.6;
                if self.manner.way == Way::Flutter {
                    wobble *= 0.68 + 0.42 * (secs * 25.0 * TAU).sin();
                }
                let to = (b.rate / rate * 2f32.powf((*up + bend) / 12.0)) as f64;
                if self.step == 0.0 {
                    self.step = to;
                }
                // Softer than recorded is duller, louder is brighter.
                let d = level * swell.max(0.3) - b.loud - AIR * hush * 0.25;
                let (cut, more) = if d < 0.0 { (15000.0 * 2f32.powf(d * 4.5) * *dark, 0.0) } else if *dark < 1.0 { (15000.0 * *dark, 0.0) } else { (2000.0, (d * 1.5).min(0.8)) };
                let cut = 1.0 - (-TAU * cut / rate).exp();
                let mut run = Run::new(*at, self.step, to, b, n);
                for o in block.iter_mut() {
                    let (k, w) = run.next();
                    let x = pick(b, &b.x, k, w) / 32768.0;
                    lp[0] += (x - lp[0]) * cut + 1e-18;
                    *o = if d < 0.0 || *dark < 1.0 { lp[0] } else { x + (x - lp[0]) * more };
                }
                *at = run.at();
                self.step = to;
            }
            Kind::Nothing => alive = false,
            Kind::String(s) => {
                s.render(block, bend);
                alive = !s.silent();
            }
        }
        for (b, g) in &mut self.body {
            // Side by side: each hears the tone nearly as it was.
            block.iter_mut().for_each(|o| *o += b.run(*o) * *g);
        }
        if self.tick > 0.0005 {
            let d = (-1.0 / (0.006 * rate)).exp();
            for o in block.iter_mut() {
                self.seed ^= self.seed << 13;
                self.seed ^= self.seed >> 17;
                self.seed ^= self.seed << 5;
                let v = self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
                self.tick_lp += (v - self.tick_lp) * 0.3;
                *o += self.tick_lp * self.tick;
                self.tick *= d;
            }
        }
        if let Some((b, much)) = &mut self.breath {
            let tone = 1.0 - 0.95 * AIR.powf(1.5) * hush;
            block.iter_mut().for_each(|o| *o *= tone);
            if hush > 0.0 {
                b.run(block, *much * hush, rate);
            }
        }
        // ---- the beginning: the player's own strength is evened out and rises as it should
        let rise = if self.rise > 0.0 && secs < self.rise + 0.35 {
            let e = match &self.kind {
                Kind::Held { s, at, .. } | Kind::Blown { s, at, .. } => match s.get() {
                    Some(Sound::Held(l)) => Some((&l[1], *at)),
                    Some(Sound::Once(b)) => Some((b, *at)),
                    None => None,
                },
                _ => None,
            };
            let e = e.map_or(1.0, |(b, at)| {
                let p = at as f32 / b.rate / 0.004;
                let of = |i: usize| b.rise.get(i).copied().unwrap_or(1.0);
                of(p as usize) + (of(p as usize + 1) - of(p as usize)) * p.fract()
            });
            let t = secs + n as f32 / rate;
            let s = if t < self.rise { 0.5 - 0.5 * (std::f32::consts::PI * t / self.rise).cos() } else { 1.0 };
            let let_go = ((t - self.rise) / 0.35).clamp(0.0, 1.0);
            s * (1.0 / e.max(0.05)).clamp(0.3, 5.0).powf(1.0 - let_go)
        } else {
            1.0
        };
        // A short note doesn't bloom: it is as strong at once as the recorded one would be later.
        let rise = if self.punch > 0.0 {
            let b = match &self.kind {
                Kind::Held { s, at, .. } | Kind::Blown { s, at, .. } | Kind::Once { s, at, .. } => match s.get() {
                    Some(Sound::Held(l)) => Some((&l[1], *at as usize)),
                    Some(Sound::Once(b)) => Some((b, *at as usize)),
                    None => None,
                },
                _ => None,
            };
            b.filter(|(b, at)| *at < b.peak).map_or(1.0, |(b, at)| {
                let hop = (0.004 * b.rate) as usize;
                let of = |i: usize| b.rise.get(i / hop).copied().unwrap_or(1.0).max(0.01);
                (of(b.peak) / of(at)).clamp(1.0, 2.5)
            })
        } else {
            rise
        };
        // ---- together
        let loud = if matches!(self.kind, Kind::Held { .. } | Kind::Blown { .. }) || self.manner.way == Way::Stir { 10f32.powf((level - 1.0) * 1.7) * (level / 0.08).min(1.0) } else { 1.0 };
        let to = loud * swell * wobble * self.gain * rise * (1.0 + self.punch * (-secs / 0.035).exp());
        if self.t == 0 {
            self.was = if self.rise > 0.0 { 0.0 } else { to };
        }
        let d = (to - self.was) / n as f32;
        for (i, (o, x)) in out.iter_mut().zip(block.iter()).enumerate() {
            self.was += d;
            if over {
                self.env *= self.release;
            } else {
                self.env = (self.env + self.attack).min(1.0);
            }
            *o += x * self.env * self.was;
            if is_wide {
                side[i] += wide[i] * self.env * self.was;
            }
        }
        self.was = to;
        self.t += n as u32;
        alive && !(over && self.env < 0.001)
    }
}
/// Goes through a sound at a changing speed. Places are whole numbers, 32 bits of them behind the
/// point, which old processors handle much faster than rounding.
struct Run {
    at: i64,
    step: i64,
    more: i64,
    end: i64,
    back: i64,
}
const ONE: f64 = 4294967296.0;
impl Run {
    fn new(at: f64, step: f64, to: f64, b: &Buf, n: usize) -> Run {
        let (len, back) = (b.x.len() as i64, (b.x.len() - b.turn) as i64);
        Run { at: (at * ONE) as i64, step: (step * ONE) as i64, more: ((to - step) / n as f64 * ONE) as i64, end: if back > 0 { len << 32 } else { i64::MAX }, back: back << 32 }
    }
    /// The place and how much of each of the four samples around it (Hermite's curve).
    #[inline]
    fn next(&mut self) -> (usize, [f32; 4]) {
        let k = (self.at >> 32) as usize;
        let r = (self.at as u32 >> 8) as f32 * (1.0 / 16777216.0);
        self.step += self.more;
        self.at += self.step;
        if self.at >= self.end {
            self.at -= self.back;
        }
        let (r2, r3) = (r * r, r * r * r);
        (k, [r2 - 0.5 * (r + r3), 1.0 - 2.5 * r2 + 1.5 * r3, 0.5 * r + 2.0 * r2 - 1.5 * r3, 0.5 * (r3 - r2)])
    }
    fn at(&self) -> f64 {
        self.at as f64 / ONE
    }
}
#[inline]
fn pick(b: &Buf, x: &[i16], k: usize, w: [f32; 4]) -> f32 {
    if k > 0 {
        if let Some(&[m, p, q, z]) = x.get(k - 1..k + 3) {
            return m as f32 * w[0] + p as f32 * w[1] + q as f32 * w[2] + z as f32 * w[3];
        }
    }
    let (n, back) = (x.len(), x.len() - b.turn);
    let at = |i: usize| if i < n { x[i] as f32 } else if back > 0 { x[i - back] as f32 } else { 0.0 };
    (if k > 0 { at(k - 1) } else { 0.0 }) * w[0] + at(k) * w[1] + at(k + 1) * w[2] + at(k + 2) * w[3]
}
