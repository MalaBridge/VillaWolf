//! The built-in orchestra: a small synthesizer, so scores sound without any sample library.
//! The same engine drives the speakers and writes WAV files.

use crate::backing::{Backing, Stretch};
use crate::loba::{self, Fate, Lane, LaneKey, Library, Plan, Play, Seat};
use crate::lobo::{amp::Amp, book::{Book, Id}, read::Way, room::{Reverb, Room}, voice::Voice as Lobo};
use crate::perform::{Hit, Performance};
use crate::strings::{Join, Tone};
use std::collections::{HashMap, HashSet, VecDeque};
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const TABLE: usize = 2048;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// Looped tone with an envelope.
    Hold,
    /// Partials that die away by themselves.
    Strike,
    /// Plucked string.
    Pluck,
    Drum,
}
struct Patch {
    kind: Kind,
    /// Harmonic strengths.
    harm: &'static [f32],
    attack: f32,
    release: f32,
    vibrato: f32,
    /// Number of slightly detuned copies.
    crowd: usize,
    gain: f32,
    /// Seconds for a struck or plucked note to fade at middle C.
    decay: f32,
}
const fn patch(kind: Kind, harm: &'static [f32], attack: f32, release: f32, vibrato: f32, crowd: usize, gain: f32, decay: f32) -> Patch {
    Patch { kind, harm, attack, release, vibrato, crowd, gain, decay }
}
fn patch_for(program: u8) -> Patch {
    use Kind::*;
    match program {
        0..=3 => patch(Strike, &[1.0, 0.55, 0.32, 0.22, 0.13, 0.1, 0.06, 0.04], 0.002, 0.18, 0.0, 1, 0.55, 2.6),
        4 | 5 => patch(Strike, &[1.0, 0.18, 0.06, 0.22, 0.02], 0.002, 0.2, 0.0, 1, 0.55, 2.2),
        6 | 7 => patch(Pluck, &[], 0.001, 0.06, 0.0, 1, 0.5, 1.6),
        8..=10 | 14 | 15 => patch(Strike, &[1.0, 0.0, 0.0, 0.35, 0.0, 0.0, 0.12], 0.001, 0.8, 0.0, 1, 0.45, 2.2),
        11 => patch(Strike, &[1.0, 0.0, 0.0, 0.25], 0.001, 0.5, 0.0, 1, 0.5, 2.8),
        12 => patch(Strike, &[1.0, 0.0, 0.0, 0.3, 0.0, 0.0, 0.0, 0.0, 0.08], 0.001, 0.3, 0.0, 1, 0.7, 0.5),
        13 => patch(Strike, &[1.0, 0.0, 0.5, 0.0, 0.0, 0.2], 0.001, 0.2, 0.0, 1, 0.6, 0.28),
        16..=20 => patch(Hold, &[1.0, 0.7, 0.35, 0.5, 0.1, 0.2, 0.0, 0.3], 0.02, 0.09, 0.0, 1, 0.28, 0.0),
        21..=23 | 109 => patch(Hold, &[1.0, 0.8, 0.7, 0.5, 0.45, 0.3, 0.25, 0.2, 0.12, 0.1], 0.04, 0.07, 0.0, 2, 0.24, 0.0),
        24..=31 => patch(Pluck, &[], 0.001, 0.12, 0.0, 1, 0.75, 2.2),
        32..=39 => patch(Pluck, &[], 0.001, 0.1, 0.0, 1, 0.95, 2.4),
        45 => patch(Pluck, &[], 0.001, 0.2, 0.0, 1, 0.8, 0.45),
        46 | 104..=108 => patch(Pluck, &[], 0.001, 0.6, 0.0, 1, 0.8, 2.6),
        47 => patch(Strike, &[1.0, 0.45, 0.3, 0.15], 0.002, 0.5, 0.0, 1, 0.9, 0.9),
        40..=43 => patch(Hold, &[1.0, 0.62, 0.45, 0.42, 0.28, 0.2, 0.16, 0.13, 0.1, 0.07, 0.05, 0.04], 0.06, 0.14, 0.0045, 1, 0.33, 0.0),
        44 | 48..=51 => patch(Hold, &[1.0, 0.6, 0.42, 0.35, 0.22, 0.16, 0.12, 0.09, 0.06, 0.04], 0.09, 0.24, 0.003, 3, 0.32, 0.0),
        52..=54 => patch(Hold, &[1.0, 0.75, 0.3, 0.12, 0.16, 0.08, 0.03], 0.08, 0.2, 0.004, 3, 0.36, 0.0),
        56 | 59 => patch(Hold, &[0.8, 1.0, 0.9, 0.7, 0.55, 0.42, 0.3, 0.2, 0.14, 0.1], 0.025, 0.09, 0.002, 1, 0.24, 0.0),
        57 | 58 | 61..=63 => patch(Hold, &[1.0, 0.95, 0.7, 0.5, 0.32, 0.2, 0.12, 0.08], 0.035, 0.1, 0.001, 1, 0.3, 0.0),
        60 => patch(Hold, &[1.0, 0.7, 0.38, 0.2, 0.1, 0.05], 0.045, 0.12, 0.001, 1, 0.38, 0.0),
        64..=67 => patch(Hold, &[1.0, 0.75, 0.6, 0.35, 0.3, 0.2, 0.12, 0.1, 0.06], 0.03, 0.09, 0.003, 1, 0.29, 0.0),
        68 | 69 => patch(Hold, &[0.6, 0.9, 1.0, 0.6, 0.35, 0.25, 0.18, 0.1], 0.03, 0.08, 0.003, 1, 0.25, 0.0),
        70 => patch(Hold, &[0.6, 1.0, 0.85, 0.6, 0.35, 0.2, 0.12], 0.03, 0.08, 0.001, 1, 0.3, 0.0),
        71 => patch(Hold, &[1.0, 0.05, 0.6, 0.06, 0.35, 0.06, 0.18, 0.05, 0.08], 0.03, 0.08, 0.0, 1, 0.34, 0.0),
        72..=79 => patch(Hold, &[1.0, 0.32, 0.1, 0.04], 0.045, 0.1, 0.0035, 1, 0.42, 0.0),
        128 => patch(Drum, &[], 0.0, 0.0, 0.0, 1, 0.8, 0.0),
        _ => patch(Hold, &[1.0, 0.5, 0.33, 0.25, 0.2, 0.16, 0.14, 0.12], 0.01, 0.1, 0.0, 2, 0.24, 0.0),
    }
}

pub type Tables = HashMap<(u8, u8), Arc<Vec<f32>>>;
/// One cycle of a tone with only the harmonics the pitch leaves room for.
fn table(program: u8, key: u8, rate: f32) -> Arc<Vec<f32>> {
    let p = patch_for(program);
    let f = freq(key);
    let mut t = vec![0.0f32; TABLE];
    let mut norm = 0.0;
    for (i, h) in p.harm.iter().enumerate() {
        let n = (i + 1) as f32;
        if f * n > rate * 0.45 {
            break;
        }
        norm += h;
        for (k, v) in t.iter_mut().enumerate() {
            *v += h * (TAU * n * k as f32 / TABLE as f32 + i as f32 * 0.7).sin();
        }
    }
    t.iter_mut().for_each(|v| *v /= norm.max(0.1) * 0.55);
    Arc::new(t)
}
/// Prepare every tone a performance needs, away from the audio thread.
pub fn tables(p: &Performance, rate: f32, have: &mut Tables) {
    for h in &p.hits {
        if patch_for(h.program).kind == Kind::Hold {
            have.entry((h.program, h.key)).or_insert_with(|| table(h.program, h.key, rate));
        }
    }
}
fn freq(key: u8) -> f32 {
    440.0 * 2f32.powf((key as f32 - 69.0) / 12.0)
}

/// Half steps at a moment, straight from point to point.
fn bend_at(c: &[(f32, f32)], t: f32) -> f32 {
    let i = c.partition_point(|p| p.0 <= t);
    match (i.checked_sub(1).map(|i| c[i]), c.get(i)) {
        (Some(a), Some(b)) => a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0).max(1.0),
        (Some(a), None) => a.1,
        (None, b) => b.map_or(0.0, |b| b.1),
    }
}

struct Voice {
    kind: Kind,
    player: usize,
    f: f32,
    phase: [f32; 3],
    tab: Option<Arc<Vec<f32>>>,
    /// Struck partials: phase step, level, decay per sample.
    parts: Vec<(f32, f32, f32, f32)>,
    line: Vec<f32>,
    pos: usize,
    damp: f32,
    key: u8,
    t: u32,
    end: u32,
    env: f32,
    gain: f32,
    attack: f32,
    release: f32,
    vib: f32,
    crowd: usize,
    lp: f32,
    bright: f32,
    seed: u32,
    /// (sample, half steps) it is bent by, and the speed that makes just now.
    curve: Vec<(f32, f32)>,
    bent: f32,
    /// A plucked string runs a little faster or slower than one step a sample, so that it is in tune.
    tune: f32,
    frac: f32,
    was: f32,
    lane: u8,
    fade: i8,
    /// Loudness next to that of the beginning: (sample, factor), and how loud it is just now.
    swell: Vec<(f32, f32)>,
    loud: f32,
}
/// How strong a note sounds, for a loudness from 0 to 1. Silence is silent.
fn force(level: f32) -> f32 {
    (0.15 * (level * 20.0).min(1.0) + level * 0.95).powf(1.4)
}
impl Voice {
    fn new(h: &Hit, tabs: &Tables, rate: f32, seed: u32) -> Voice {
        let p = patch_for(h.program);
        let f = freq(h.key);
        let mut v = Voice {
            kind: p.kind,
            player: h.player,
            f: f / rate,
            phase: [0.0, 0.31, 0.67],
            tab: None,
            parts: vec![],
            line: vec![],
            pos: 0,
            damp: 0.0,
            key: h.key,
            t: 0,
            end: (h.dur as f32 * rate) as u32,
            env: 0.0,
            gain: p.gain * force(h.vel),
            attack: 1.0 / (p.attack * rate).max(1.0),
            release: (-6.0 / (p.release * rate).max(1.0)).exp(),
            vib: p.vibrato,
            crowd: p.crowd,
            lp: 0.0,
            // Louder notes are brighter, higher notes keep their top.
            bright: ((0.06 + h.vel * 0.5) * (0.6 + f / 900.0)).clamp(0.05, 1.0),
            seed: seed.wrapping_mul(2654435761).wrapping_add(h.key as u32) | 1,
            curve: h.curve.iter().map(|c| (c.0 * h.dur as f32 * rate, c.1)).collect(),
            bent: 1.0,
            tune: 1.0,
            frac: 0.0,
            was: 0.0,
            lane: h.lane,
            fade: h.fade,
            swell: if p.kind == Kind::Hold { h.manner.swell.iter().map(|s| (s.0 * h.dur as f32 * rate, force(s.1) / force(h.vel))).collect() } else { vec![] },
            loud: 1.0,
        };
        match p.kind {
            Kind::Hold => v.tab = Some(tabs.get(&(h.program, h.key)).cloned().unwrap_or_else(|| table(h.program, h.key, rate))),
            Kind::Strike => {
                let life = p.decay * (1.0 - (h.key as f32 - 60.0) / 75.0).clamp(0.25, 2.2);
                let sum: f32 = p.harm.iter().sum();
                for (i, a) in p.harm.iter().enumerate().filter(|x| *x.1 > 0.0) {
                    let n = (i + 1) as f32;
                    // Real strings and bars are a little sharp in their upper partials.
                    let step = v.f * n * (1.0 + 0.0004 * n * n);
                    if step < 0.45 {
                        let soft = if i == 0 { 1.0 } else { 0.35 + 0.65 * h.vel };
                        v.parts.push((0.0, step, a / sum * 1.7 * soft, (-1.0 / (life / (1.0 + 0.45 * i as f32) * rate)).exp()));
                    }
                }
            }
            Kind::Pluck => {
                let n = ((1.0 / v.f) as usize).max(2);
                // Averaging a sample with the next one makes the loop half a sample shorter.
                v.tune = (n as f32 - 0.5) * v.f;
                let mut last = 0.0;
                // How bright the touch is, how long the string sounds, and where along it it is played.
                let hard = 0.25 + 0.6 * h.vel;
                let (hard, long, place) = match h.tone {
                    Tone::Plain | Tone::Knock => (hard, 1.0, 0.0),
                    Tone::Mute => (hard * 0.4, 0.13, 0.0),
                    Tone::Dead => (0.9, 0.02, 0.0),
                    Tone::Harmonic => (hard * 0.3, 1.2, 0.0),
                    Tone::Slap => (0.95, 0.7, 0.06),
                    Tone::Pop => (1.0, 0.5, 0.1),
                    Tone::Tap => (hard * 0.6, 0.8, 0.0),
                    Tone::Bright => (0.95, 0.9, 0.07),
                    Tone::Dark => (hard * 0.35, 1.0, 0.45),
                };
                v.line = (0..n)
                    .map(|_| {
                        let x = v.noise();
                        last += (x - last) * hard;
                        last
                    })
                    .collect();
                // Partials with a node where the string is struck stay silent.
                let gap = (n as f32 * place) as usize;
                if gap > 0 {
                    let from = v.line.clone();
                    v.line.iter_mut().enumerate().for_each(|(i, x)| *x = (*x - from[(i + gap) % n]) * 0.8);
                }
                let mean = v.line.iter().sum::<f32>() / n as f32;
                v.line.iter_mut().for_each(|x| *x -= mean);
                v.damp = (-6.9 / (p.decay * long * f.max(60.0) * (220.0 / f.max(110.0)).sqrt())).exp();
            }
            Kind::Drum => v.end = u32::MAX,
        }
        v
    }
    /// The left hand goes on with a string that sounds already.
    fn carry(&mut self, h: &Hit, rate: f32) {
        let up = h.key as f32 - self.key as f32;
        self.curve = h.curve.iter().map(|c| (c.0 * h.dur as f32 * rate, c.1 + up)).collect();
        if self.curve.is_empty() {
            self.curve.push((0.0, up));
        }
        (self.t, self.end, self.fade) = (0, (h.dur as f32 * rate) as u32, h.fade);
        if h.join == Join::Hammer {
            // The finger falling on the fret gives it a little new life.
            let mut last = 0.0;
            for i in 0..self.line.len() {
                last += (self.noise() - last) * 0.3;
                self.line[i] = self.line[i] * 0.9 + last * 0.3;
            }
        }
    }
    fn noise(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
    /// Next sample, or None when the note is over.
    fn next(&mut self, rate: f32) -> Option<f32> {
        let t = self.t;
        self.t += 1;
        if self.kind == Kind::Drum {
            return self.drum(t as f32 / rate);
        }
        if t >= self.end {
            self.env *= self.release;
            if self.env < 0.0008 {
                return None;
            }
        } else {
            self.env = (self.env + self.attack).min(1.0);
        }
        if !self.curve.is_empty() && t % 32 == 0 {
            self.bent = 2f32.powf(bend_at(&self.curve, t as f32) / 12.0);
        }
        let x = match self.kind {
            Kind::Hold => {
                let tab = self.tab.as_ref().unwrap().clone();
                let s = t as f32 / rate;
                // Vibrato grows in, as a player's does.
                let vib = 1.0 + self.vib * (s * 3.0 - 0.6).clamp(0.0, 1.0) * (TAU * 5.4 * s).sin();
                let mut sum = 0.0;
                for i in 0..self.crowd {
                    let det = 1.0 + (i as f32 - (self.crowd - 1) as f32 / 2.0) * 0.0035;
                    self.phase[i] = (self.phase[i] + self.f * vib * det * self.bent).fract();
                    let q = self.phase[i] * TABLE as f32;
                    let k = q as usize;
                    let r = q - k as f32;
                    sum += tab[k % TABLE] * (1.0 - r) + tab[(k + 1) % TABLE] * r;
                }
                let x = sum / (self.crowd as f32).sqrt();
                self.lp += (x - self.lp) * self.bright.max(0.12);
                self.lp
            }
            Kind::Strike => {
                let mut sum = 0.0;
                for p in &mut self.parts {
                    p.0 = (p.0 + p.1 * self.bent).fract();
                    sum += (p.0 * TAU).sin() * p.2;
                    p.2 *= p.3;
                }
                if self.parts.iter().all(|p| p.2 < 0.0005) {
                    return None;
                }
                sum
            }
            _ => {
                let n = self.line.len();
                self.frac += self.tune * self.bent;
                while self.frac >= 1.0 {
                    self.frac -= 1.0;
                    let a = self.line[self.pos];
                    let b = self.line[(self.pos + 1) % n];
                    self.was = a;
                    self.line[self.pos] = (a + b) * 0.5 * self.damp;
                    self.pos = (self.pos + 1) % n;
                }
                if t % 4096 == 4095 && self.line.iter().all(|x| x.abs() < 0.0006) {
                    return None;
                }
                (self.was + (self.line[self.pos] - self.was) * self.frac) * 1.6
            }
        };
        if !self.swell.is_empty() && t % 32 == 0 {
            let to = bend_at(&self.swell, t as f32);
            self.loud += (to - self.loud) * if t == 0 { 1.0 } else { 0.1 };
        }
        let along = t as f32 / self.end.max(1) as f32;
        let swell = self.loud * match self.fade {
            0 => 1.0,
            1 => along.min(1.0),
            -1 => (1.0 - along).max(0.0),
            _ => (1.0 - (along * 2.0 - 1.0).abs()).max(0.0),
        };
        Some(x * self.env * self.gain * swell)
    }
    fn drum(&mut self, t: f32) -> Option<f32> {
        let n = self.noise();
        let hp = n - self.lp;
        self.lp += (n - self.lp) * 0.35;
        let tone = |f0: f32, f1: f32, d: f32| (TAU * (f1 * t + (f0 - f1) * d * (1.0 - (-t / d).exp()))).sin();
        let e = |d: f32| (-t / d).exp();
        let (x, len) = match self.key {
            35 | 36 => (tone(150.0, 48.0, 0.03) * e(0.16) * 1.3 + n * e(0.004) * 0.3, 0.9),
            37 => (tone(1700.0, 1600.0, 0.01) * e(0.02) * 0.8 + hp * e(0.01) * 0.6, 0.15),
            38 | 40 => (tone(260.0, 185.0, 0.02) * e(0.08) * 0.6 + hp * e(0.11) * 0.8, 0.7),
            42 | 44 => (hp * e(0.035) * 0.5, 0.3),
            46 => (hp * e(0.25) * 0.5, 1.4),
            41 | 43 | 45 | 47 | 48 | 50 => {
                let f = 70.0 * 2f32.powf((self.key as f32 - 41.0) / 9.0);
                (tone(f * 1.6, f, 0.05) * e(0.22) + n * e(0.01) * 0.15, 1.2)
            }
            49 | 55 | 57 | 52 => (hp * e(0.7) * 0.6, 3.0),
            51 | 59 => (hp * e(0.3) * 0.22 + (tone(3300.0, 3300.0, 1.0) + tone(4710.0, 4710.0, 1.0)) * e(0.35) * 0.12, 2.0),
            53 => ((tone(2700.0, 2700.0, 1.0) + tone(4050.0, 4050.0, 1.0)) * e(0.4) * 0.3, 2.0),
            56 => ((tone(560.0, 560.0, 1.0).signum() + tone(845.0, 845.0, 1.0).signum()) * e(0.07) * 0.22, 0.5),
            81 => ((tone(4300.0, 4300.0, 1.0) + tone(6200.0, 6200.0, 1.0)) * e(0.8) * 0.25, 3.0),
            _ => (hp * e(0.08) * 0.5, 0.6),
        };
        // Under the tune, not over it.
        (t < len).then_some(x * self.gain * 0.57)
    }
}

/// Mixer settings for one player.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Channel {
    pub gain: f32,
    pub pan: f32,
}
pub enum Msg {
    Load(Arc<Performance>, Tables),
    Play(f64),
    Stop,
    Speed(f64),
    Loop(Option<(f64, f64)>),
    Metronome(bool),
    /// Metronome clicks before playing starts: how long before, and whether it is a first beat.
    /// `true`: before every round of a loop too.
    CountIn(Vec<(f64, bool)>, bool),
    /// Faster by so much after every so many rounds of the loop, up to a limit.
    Train(Option<(f64, u32, f64)>),
    /// A recording to play along with, and whether the score itself is heard.
    Backing(Option<Backing>),
    Own(f32),
    Mix(Vec<Channel>, f32),
    /// Sound one note now, for note entry.
    Tap(Hit),
    /// Play with Lobo Sounds from this book, or with the small synthesizer.
    Lobo(Option<Arc<Book>>),
    /// What Loba Cero plays, or that it doesn't.
    Loba(Option<Arc<Plan>>),
    /// A copy of one of its instruments takes this place, or leaves it.
    Lane(u16, Option<(usize, Box<Lane>)>),
    /// Sound one note on it now.
    Touch(Play),
    Room(Box<Reverb>),
}

pub struct Engine {
    rate: f32,
    perf: Arc<Performance>,
    tabs: Tables,
    at: f64,
    next: usize,
    next_click: usize,
    playing: bool,
    speed: f64,
    looped: Option<(f64, f64)>,
    metro: bool,
    count_in: (Vec<(f64, bool)>, bool),
    /// Clicks still to come before the music, by their time in the score, and where that begins.
    lead: Vec<(f64, bool)>,
    from: f64,
    train: Option<(f64, u32, f64)>,
    rounds: u32,
    backing: Option<Backing>,
    stretch: Stretch,
    own: f32,
    mix: Vec<Channel>,
    master: f32,
    voices: Vec<Voice>,
    count: u32,
    book: Option<Arc<Book>>,
    lobo: Vec<Lobo>,
    loba: Option<Arc<Plan>>,
    lanes: Vec<Option<(usize, Box<Lane>)>>,
    /// Where copies go that are no longer needed: giving back their memory takes too long here.
    done: Option<Sender<Box<Lane>>>,
    /// The amplifiers of the electric guitars that need one.
    amps: Vec<Amp>,
    room: Box<Reverb>,
    // Room: four combs and two all-passes per side.
    combs: [[(Vec<f32>, usize, f32); 4]; 2],
    alls: [[(Vec<f32>, usize); 2]; 2],
}
impl Engine {
    pub fn new(rate: f32) -> Engine {
        let len = |n: usize, side: usize| ((n + side * 23) as f32 * rate / 44100.0) as usize;
        Engine {
            rate,
            perf: Default::default(),
            tabs: Tables::new(),
            at: 0.0,
            next: 0,
            next_click: 0,
            playing: false,
            speed: 1.0,
            looped: None,
            metro: false,
            count_in: (vec![], false),
            lead: vec![],
            from: 0.0,
            train: None,
            rounds: 0,
            backing: None,
            stretch: Stretch::new(rate),
            own: 1.0,
            mix: vec![],
            master: 0.8,
            voices: vec![],
            count: 0,
            book: None,
            lobo: vec![],
            loba: None,
            lanes: vec![],
            done: None,
            amps: vec![],
            room: Box::new(Reverb::new(Room::default(), rate)),
            combs: [0, 1].map(|s| [1557, 1617, 1491, 1422].map(|n| (vec![0.0; len(n, s)], 0, 0.0))),
            alls: [0, 1].map(|s| [556, 225].map(|n| (vec![0.0; len(n, s)], 0))),
        }
    }
    pub fn handle(&mut self, m: Msg) {
        match m {
            Msg::Load(p, t) => {
                self.perf = p;
                self.tabs = t;
                self.seek(self.at);
            }
            Msg::Lobo(b) => self.book = b,
            Msg::Room(r) => self.room = r,
            Msg::Loba(p) => {
                if p.is_none() {
                    self.lanes.iter_mut().flatten().for_each(|l| l.1.stop());
                }
                self.loba = p;
            }
            Msg::Lane(i, l) => {
                let i = i as usize;
                if self.lanes.len() <= i {
                    self.lanes.resize_with(i + 1, || None);
                }
                let old = std::mem::replace(&mut self.lanes[i], l);
                if let (Some(o), Some(tx)) = (old, &self.done) {
                    let _ = tx.send(o.1);
                }
            }
            Msg::Touch(p) => {
                if let Some(Some(l)) = self.lanes.get_mut(p.lane as usize) {
                    l.1.note(&p, p.dur);
                }
            }
            Msg::Play(at) => {
                self.voices.clear();
                self.lobo.clear();
                self.amps.clear();
                self.lanes.iter_mut().flatten().for_each(|l| l.1.clear());
                self.playing = true;
                self.rounds = 0;
                self.seek(at);
                self.lead_in();
            }
            Msg::Stop => {
                self.playing = false;
                self.hush();
            }
            Msg::Speed(s) => self.speed = s,
            Msg::Loop(l) => self.looped = l,
            Msg::CountIn(c, every) => self.count_in = (c, every),
            Msg::Train(t) => self.train = t,
            Msg::Own(g) => self.own = g,
            Msg::Backing(b) => {
                // While playing, the recording goes on and the score finds its new place.
                if let (true, Some(old), Some(new)) = (self.playing && self.lead.is_empty(), &self.backing, &b) {
                    let at = new.sync.score(old.sync.recording(self.at));
                    if (at - self.at).abs() > 0.02 {
                        self.seek(at);
                    }
                }
                if self.backing.as_ref().map(|b| Arc::as_ptr(&b.track)) != b.as_ref().map(|b| Arc::as_ptr(&b.track)) {
                    self.stretch.restart();
                }
                self.backing = b;
            }
            Msg::Metronome(m) => self.metro = m,
            Msg::Mix(m, g) => {
                self.mix = m;
                self.master = g;
            }
            Msg::Tap(h) if self.book.is_some() => {
                self.lobo.iter_mut().filter(|v| v.player == usize::MAX - 1).for_each(|v| v.stop(0.04, self.rate));
                self.count = self.count.wrapping_add(1);
                let mut v = Lobo::new(&h, self.book.as_ref().unwrap(), self.rate, self.count, None);
                v.iter_mut().for_each(|v| v.player = usize::MAX - 1);
                self.lobo.extend(v);
            }
            Msg::Tap(h) => {
                self.voices.retain(|v| v.player != usize::MAX - 1);
                let mut v = Voice::new(&h, &self.tabs, self.rate, 7);
                v.player = usize::MAX - 1;
                self.voices.push(v);
            }
        }
    }
    fn hush(&mut self) {
        self.voices.iter_mut().for_each(|v| v.end = 0);
        self.lobo.iter_mut().for_each(|v| v.stop(0.15, self.rate));
        self.lanes.iter_mut().flatten().for_each(|l| l.1.stop());
    }
    /// A note for Loba Cero, unless it leaves it to Lobo Sounds.
    fn loba(&mut self, h: &Hit) -> bool {
        let Some(plan) = self.loba.as_ref().filter(|p| Arc::ptr_eq(&p.perf, &self.perf)) else { return false };
        match plan.fates.get(self.next) {
            Some(Fate::Play(p)) => {
                if let Some(Some(l)) = self.lanes.get_mut(p.lane as usize) {
                    // The same change of speed as the note itself has had.
                    l.1.note(p, p.dur * h.dur / self.perf.hits[self.next].dur);
                }
                true
            }
            Some(Fate::Within) => true,
            _ => false,
        }
    }
    /// A note for Lobo Sounds: it may grow out of the one before it, or silence another.
    fn sound(&mut self, h: &Hit) {
        let Some(book) = &self.book else { return };
        let (rate, m) = (self.rate, &h.manner);
        if h.join != Join::No {
            if let Some(v) = self.lobo.iter_mut().rev().find(|v| v.player == h.player && v.lane == h.lane && v.sounds_on()) {
                return v.carry(h, rate);
            }
        }
        let mut before = None;
        if m.inst.sustains() {
            let mine = |v: &Lobo| v.player == h.player && v.line / 16 == m.line / 16 && v.inst == m.inst;
            let i = self.lobo.iter().rposition(|v| mine(v) && v.line == m.line).or_else(|| self.lobo.iter().rposition(mine));
            if let Some(v) = i.map(|i| &mut self.lobo[i]).filter(|_| m.legato || m.way == Way::Stroke) {
                before = Some(v.now());
                v.stop(if m.legato { 0.075 } else { 0.05 }, rate);
            }
        }
        // Closing the hi-hat ends its ringing.
        if matches!(h.key, 42 | 44) && m.inst == crate::lobo::read::Inst::Drums {
            self.lobo.iter_mut().filter(|v| v.player == h.player && v.drum == 46).for_each(|v| v.stop(0.05, rate));
        }
        if self.lobo.len() >= 96 {
            let i = self.lobo.iter().position(|v| !v.sounds_on()).unwrap_or(0);
            self.lobo.remove(i);
        }
        self.lobo.extend(Lobo::new(h, book, rate, self.count, before));
    }
    /// Go back a little for the count before the music.
    fn lead_in(&mut self) {
        let from = self.at;
        self.lead = self.count_in.0.iter().map(|c| (from - c.0, c.1)).collect();
        if let Some(c) = self.lead.first() {
            self.at = c.0;
        }
    }
    fn seek(&mut self, at: f64) {
        self.lead.clear();
        self.from = at;
        self.at = at;
        self.next = self.perf.hits.partition_point(|h| h.at < at - 1e-6);
        self.next_click = self.perf.clicks.partition_point(|c| c.0 < at - 1e-6);
    }
    fn click(&mut self, first: bool) {
        let h = Hit { at: 0.0, dur: 0.03, tick: 0, ticks: 0, key: 37, vel: if first { 1.0 } else { 0.55 }, player: usize::MAX, program: 128, ..Default::default() };
        self.voices.push(Voice::new(&h, &self.tabs, self.rate, 3));
    }
    pub fn playing(&self) -> bool {
        self.playing
    }
    /// Fill interleaved stereo.
    pub fn render(&mut self, out: &mut [f32]) {
        const BLOCK: usize = 64;
        for chunk in out.chunks_mut(BLOCK * 2) {
            let n = chunk.len() / 2;
            if self.playing {
                let waits = !self.lead.is_empty() || self.at < self.from - 1e-6;
                let pace = self.backing.as_ref().filter(|_| !waits).map_or(1.0, |b| b.sync.pace(self.at));
                self.at += n as f64 / self.rate as f64 * self.speed * pace;
                while let Some(c) = self.lead.first().copied().filter(|c| c.0 <= self.at) {
                    self.click(c.1);
                    self.lead.remove(0);
                }
                if let Some((a, b)) = self.looped.filter(|l| l.1 > l.0 + 0.05) {
                    if self.at >= b {
                        self.hush();
                        self.rounds += 1;
                        if let Some((step, _, most)) = self.train.filter(|t| self.rounds % t.1.max(1) == 0) {
                            self.speed = (self.speed + step).min(most.max(self.speed));
                        }
                        self.seek(a);
                        if self.count_in.1 {
                            self.lead_in();
                        }
                    }
                }
                while let Some(h) = self.perf.hits.get(self.next).filter(|h| h.at <= self.at) {
                    self.count = self.count.wrapping_add(1);
                    let h = Hit { dur: h.dur / self.speed / pace, ..h.clone() };
                    if self.loba(&h) {
                        self.next += 1;
                        continue;
                    }
                    if self.book.is_some() {
                        self.sound(&h);
                        self.next += 1;
                        continue;
                    }
                    if h.join != Join::No {
                        if let Some(v) = self.voices.iter_mut().rev().find(|v| v.player == h.player && v.lane == h.lane) {
                            v.carry(&h, self.rate);
                            self.next += 1;
                            continue;
                        }
                    }
                    if self.voices.len() > 160 {
                        self.voices.remove(0);
                    }
                    self.voices.push(Voice::new(&h, &self.tabs, self.rate, self.count));
                    self.next += 1;
                }
                while let Some(c) = self.perf.clicks.get(self.next_click).copied().filter(|c| c.0 <= self.at) {
                    self.next_click += 1;
                    if self.metro {
                        self.click(c.1);
                    }
                }
                let rest = self.backing.as_ref().map_or(0.0, |b| b.sync.score(b.track.secs()));
                if self.at > (self.perf.len + 2.0).max(rest) {
                    self.playing = false;
                }
            }
            let mut dry = [[0.0f32; 2]; BLOCK];
            let (rate, mix, own) = (self.rate, &self.mix, self.own);
            self.voices.retain_mut(|v| {
                let c = mix.get(v.player).copied().unwrap_or(Channel { gain: 1.0, pan: 0.0 });
                let c = Channel { gain: if v.player < usize::MAX - 1 { c.gain * own } else { c.gain }, ..c };
                let a = (c.pan + 1.0) * std::f32::consts::FRAC_PI_4;
                let (l, r) = (a.cos() * c.gain, a.sin() * c.gain);
                for d in dry.iter_mut().take(n) {
                    match v.next(rate) {
                        Some(x) => {
                            d[0] += x * l;
                            d[1] += x * r;
                        }
                        None => return false,
                    }
                }
                true
            });
            let mut lobo = [[0.0f32; 2]; BLOCK];
            // What stands so close to the microphone that less of it reaches the room.
            let mut close = [[0.0f32; 2]; BLOCK];
            self.amps.iter_mut().for_each(Amp::clear);
            let amps = &mut self.amps;
            self.lobo.retain_mut(|v| {
                if v.drive > 0.0 {
                    let i = amps.iter().position(|a| a.player == v.player).unwrap_or_else(|| {
                        amps.push(Amp::new(v.player, rate));
                        amps.len() - 1
                    });
                    let a = &mut amps[i];
                    (a.on, a.drive, a.force) = (true, a.drive.max(v.drive), a.force.max(v.force));
                    return v.render(&mut a.bus[..n], &mut [0.0; BLOCK][..n], rate);
                }
                let c = mix.get(v.player).copied().unwrap_or(Channel { gain: 1.0, pan: 0.0 });
                let a = (c.pan + 1.0) * std::f32::consts::FRAC_PI_4;
                let g = LOBO * c.gain * if v.player < usize::MAX - 1 { own } else { 1.0 };
                let (mut x, mut y) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
                let on = v.render(&mut x[..n], &mut y[..n], rate);
                let (l, r) = (a.cos() * g, a.sin() * g);
                let far = v.far();
                for ((o, c), (x, y)) in lobo.iter_mut().zip(&mut close).zip(x[..n].iter().zip(&y)) {
                    let (l, r) = ((x + y) * l, (x - y) * r);
                    o[0] += l * far;
                    o[1] += r * far;
                    c[0] += l * (1.0 - far);
                    c[1] += r * (1.0 - far);
                }
                on
            });
            self.amps.retain_mut(|v| {
                let on = v.run(n, rate);
                let c = mix.get(v.player).copied().unwrap_or(Channel { gain: 1.0, pan: 0.0 });
                let a = (c.pan + 1.0) * std::f32::consts::FRAC_PI_4;
                let g = LOBO * c.gain * if v.player < usize::MAX - 1 { own } else { 1.0 };
                for (o, x) in lobo.iter_mut().zip(&v.bus[..n]) {
                    o[0] += x * a.cos() * g;
                    o[1] += x * a.sin() * g;
                }
                on
            });
            for (player, l) in self.lanes.iter_mut().flatten() {
                let c = mix.get(*player).copied().unwrap_or(Channel { gain: 1.0, pan: 0.0 });
                let a = (c.pan + 1.0) * std::f32::consts::FRAC_PI_4;
                let g = LOBA * c.gain * own * std::f32::consts::SQRT_2;
                // It brings its own room.
                l.render(&mut close[..n], (a.cos() * g, a.sin() * g), rate);
            }
            if self.book.is_some() || !self.lobo.is_empty() {
                self.room.run(&mut lobo[..n]);
            }
            let mut band = [[0.0f32; 2]; BLOCK];
            if let Some(b) = self.backing.as_ref().filter(|_| self.playing && self.at >= self.from) {
                let to = b.sync.recording(self.at) * self.rate as f64;
                for (i, x) in band.iter_mut().take(n).enumerate() {
                    *x = self.stretch.next(&b.track, to - (n - i) as f64 * self.speed).map(|v| v * b.gain);
                }
            }
            for i in 0..n {
                let send = (dry[i][0] + dry[i][1]) * 0.018;
                for side in 0..2 {
                    let mut wet = 0.0;
                    for (buf, p, lp) in &mut self.combs[side] {
                        let x = buf[*p];
                        *lp = x * 0.72 + *lp * 0.28;
                        buf[*p] = send + *lp * 0.83;
                        *p = (*p + 1) % buf.len();
                        wet += x;
                    }
                    for (buf, p) in &mut self.alls[side] {
                        let x = buf[*p];
                        let y = -wet * 0.5 + x;
                        buf[*p] = wet + x * 0.5;
                        *p = (*p + 1) % buf.len();
                        wet = y;
                    }
                    // Soft ceiling, so big tuttis never crackle.
                    let x = ((dry[i][side] * 0.34 + wet) * 1.4 + lobo[i][side] + close[i][side] + band[i][side]) * self.master;
                    chunk[i * 2 + side] = x / (1.0 + x.abs().max(0.6) - 0.6);
                }
            }
        }
    }
}

/// Brings Lobo Sounds to the loudness of the small synthesizer.
const LOBO: f32 = 1.8;
/// The same for Loba Cero.
const LOBA: f32 = 1.0;

/// What plays the score. Nothing chosen: the small synthesizer.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Choice {
    /// Lobo Sounds, in this room.
    pub lobo: Option<Room>,
    /// The Loba Cero plugin. Lobo Sounds plays what it can't.
    pub loba: Option<PathBuf>,
}
impl From<Option<Room>> for Choice {
    fn from(lobo: Option<Room>) -> Choice {
        Choice { lobo, loba: None }
    }
}

/// How Loba Cero is getting on, for the mixer.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Report {
    /// Instruments ready, and how many there will be.
    pub ready: (usize, usize),
    /// Why it can't play at all.
    pub problem: Option<String>,
    /// Instruments that couldn't be opened, and why.
    pub missing: Vec<(String, String)>,
}

/// Opens the instruments of Loba Cero that a performance needs, one after the other.
struct Band {
    lib: Arc<Library>,
    rate: f32,
    lanes: Vec<Option<LaneKey>>,
    open: HashSet<u16>,
    todo: VecDeque<u16>,
    gone: HashSet<Seat>,
    plan: Arc<Plan>,
    report: Arc<Mutex<Report>>,
}
impl Band {
    fn new(lib: Arc<Library>, rate: f32, report: Arc<Mutex<Report>>) -> Band {
        Band { lib, rate, lanes: vec![], open: HashSet::new(), todo: VecDeque::new(), gone: HashSet::new(), plan: Default::default(), report }
    }
    fn tell(&self, f: impl FnOnce(&mut Report)) {
        if let Ok(mut r) = self.report.lock() {
            f(&mut r);
            r.ready = (self.open.len(), self.open.len() + self.todo.len());
        }
    }
    /// Shares out the notes. Copies that nobody needs any more are closed.
    fn plan(&mut self, p: &Arc<Performance>) -> Vec<Msg> {
        let (lib, gone, lanes) = (self.lib.clone(), &self.gone, &mut self.lanes);
        let mut used = HashSet::new();
        let plan = loba::plan(&lib, p, gone, |k| {
            let i = lanes.iter().position(|l| *l == Some(k)).unwrap_or_else(|| {
                // A new number, so that a copy on its way out is never mistaken for this one.
                lanes.push(Some(k));
                lanes.len() - 1
            }) as u16;
            used.insert(i);
            i
        });
        let mut out = vec![];
        for (i, l) in self.lanes.iter_mut().enumerate().filter(|(i, l)| l.is_some() && !used.contains(&(*i as u16))) {
            *l = None;
            self.open.remove(&(i as u16));
            out.push(Msg::Lane(i as u16, None));
        }
        let mut todo: Vec<u16> = used.into_iter().filter(|i| !self.open.contains(i)).collect();
        todo.sort_unstable();
        self.todo = todo.into();
        self.plan = Arc::new(plan);
        out.push(Msg::Loba(Some(self.plan.clone())));
        self.tell(|_| {});
        out
    }
    /// Opens the next instrument. One that can't be opened is given up, and its notes go elsewhere.
    fn work(&mut self) -> Vec<Msg> {
        let Some(i) = self.todo.pop_front() else { return vec![] };
        let Some(Some((player, seat, _))) = self.lanes.get(i as usize).copied() else { return vec![] };
        match self.lib.lane(seat, self.rate) {
            Ok(l) => {
                self.open.insert(i);
                self.tell(|_| {});
                vec![Msg::Lane(i, Some((player, l)))]
            }
            Err(e) => {
                self.gone.insert(seat);
                let name = self.lib.name(seat);
                self.tell(|r| r.missing.push((name, e)));
                let p = self.plan.perf.clone();
                self.plan(&p)
            }
        }
    }
    /// The notes that are left for Lobo Sounds.
    fn rest<'a>(&'a self, p: &'a Performance) -> impl Iterator<Item = &'a Hit> {
        let mine = std::ptr::eq(p, &*self.plan.perf);
        p.hits.iter().enumerate().filter(move |(i, _)| !mine || matches!(self.plan.fates.get(*i), Some(Fate::Lobo) | None)).map(|h| h.1)
    }
    /// One note to hear now, on a copy that is open.
    fn touch(&self, h: &Hit) -> Option<Play> {
        let m = &h.manner;
        let part = loba::Part { inst: m.inst, ..Default::default() };
        let one = Arc::new(Performance { hits: vec![Hit { player: 0, ..h.clone() }], parts: vec![part], ..Default::default() });
        // The player who has this instrument may have another copy of it, and may have chosen it.
        for choice in self.plan.perf.parts.iter().filter(|p| p.inst.solo() == m.inst.solo()).map(|p| p.choice.clone()).chain([String::new()]) {
            let mut one = Performance::clone(&one);
            one.parts[0].choice = choice;
            let mut key = None;
            let plan = loba::plan(&self.lib, &Arc::new(one), &self.gone, |k| {
                key = Some(k);
                0
            });
            let (Some((_, seat, off)), Some(Fate::Play(p))) = (key, plan.fates.first()) else { continue };
            let found = self.lanes.iter().position(|l| l.is_some_and(|l| l.1 == seat && l.2 == off)).filter(|i| self.open.contains(&(*i as u16)));
            if let Some(i) = found {
                return Some(Play { lane: i as u16, ..p.clone() });
            }
        }
        None
    }
}

/// Render a whole performance to a stereo 16-bit WAV file with these sounds.
pub fn wav(p: Arc<Performance>, mix: Vec<Channel>, master: f32, with: impl Into<Choice>) -> Vec<u8> {
    let Choice { lobo, loba } = with.into();
    let rate = 44100u32;
    let mut e = Engine::new(rate as f32);
    let mut t = Tables::new();
    if let Some(room) = lobo {
        let mut rest = vec![];
        if let Some(lib) = loba.and_then(|l| loba::library(&l).ok()) {
            let mut b = Band::new(lib, rate as f32, Default::default());
            let mut all = b.plan(&p);
            while !b.todo.is_empty() {
                all.extend(b.work());
            }
            all.into_iter().for_each(|m| e.handle(m));
            rest = b.rest(&p).cloned().collect();
        } else {
            rest.clone_from(&p.hits);
        }
        e.handle(Msg::Lobo(Some(Arc::new(Book::whole(&rest)))));
        e.handle(Msg::Room(Box::new(Reverb::new(room, rate as f32))));
    } else {
        tables(&p, rate as f32, &mut t);
    }
    let secs = p.len + if lobo.is_some() { 3.5 } else { 2.0 };
    e.handle(Msg::Mix(mix, master));
    e.handle(Msg::Load(p, t));
    e.handle(Msg::Play(0.0));
    let mut buf = vec![0.0f32; (secs * rate as f64) as usize * 2];
    e.render(&mut buf);
    let bytes = (buf.len() * 2) as u32;
    let mut o = Vec::with_capacity(bytes as usize + 44);
    o.extend(b"RIFF");
    o.extend((36 + bytes).to_le_bytes());
    o.extend(b"WAVEfmt ");
    o.extend(16u32.to_le_bytes());
    for v in [1u16, 2] {
        o.extend(v.to_le_bytes());
    }
    o.extend(rate.to_le_bytes());
    o.extend((rate * 4).to_le_bytes());
    for v in [4u16, 16] {
        o.extend(v.to_le_bytes());
    }
    o.extend(b"data");
    o.extend(bytes.to_le_bytes());
    for x in buf {
        o.extend(((x.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    o
}

/// The connection to the sound card. Without one, everything else keeps working.
/// What the window asks of the thread that prepares sounds.
enum Job {
    Msg(Msg),
    Load(Arc<Performance>, Tables),
    Choose(Choice),
}
/// Prepares Lobo Sounds in the background and passes everything on to the engine in order. A piece
/// starts as soon as its next seconds are ready; the rest follows while it plays.
struct Desk {
    tx: Sender<Msg>,
    rate: f32,
    lobo: bool,
    perf: Arc<Performance>,
    book: Arc<Book>,
    /// The engine's last book, so that nothing large is given back in the middle of a sound.
    last: Option<Arc<Book>>,
    todo: std::collections::VecDeque<Id>,
    /// Waiting to start here, until these are ready.
    start: Option<(f64, Vec<Id>)>,
    busy: Arc<AtomicBool>,
    loba: Option<Band>,
    report: Arc<Mutex<Report>>,
    /// Instruments the engine has given back.
    back: Receiver<Box<Lane>>,
}
/// Seconds that have to be ready before the music starts.
const AHEAD: f64 = 8.0;
impl Desk {
    fn run(mut self, rx: Receiver<Job>) {
        loop {
            self.back.try_iter().for_each(drop);
            let idle = self.todo.is_empty() && self.start.is_none() && self.loba.as_ref().is_none_or(|b| b.todo.is_empty());
            self.busy.store(!idle, Ordering::Relaxed);
            let first = if idle { rx.recv().map_err(|_| true) } else { rx.try_recv().map_err(|e| e == std::sync::mpsc::TryRecvError::Disconnected) };
            match first {
                Err(true) => return,
                Err(false) => self.work(),
                Ok(j) => {
                    // Of several changes in a row only the last matters.
                    let mut jobs = vec![j];
                    jobs.extend(rx.try_iter());
                    let last = jobs.iter().rposition(|j| matches!(j, Job::Load(..)));
                    for (i, j) in jobs.into_iter().enumerate() {
                        if !matches!(j, Job::Load(..)) || Some(i) == last {
                            self.take(j);
                        }
                    }
                }
            }
        }
    }
    fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
    }
    fn take(&mut self, j: Job) {
        match j {
            Job::Choose(Choice { lobo, loba }) => {
                self.lobo = lobo.is_some();
                if let Ok(mut r) = self.report.lock() {
                    *r = Report::default();
                }
                if let Some(b) = self.loba.take() {
                    self.send(Msg::Loba(None));
                    b.lanes.iter().enumerate().filter(|l| l.1.is_some()).for_each(|(i, _)| self.send(Msg::Lane(i as u16, None)));
                }
                match loba.map(|l| loba::library(&l)) {
                    Some(Ok(lib)) => self.loba = Some(Band::new(lib, self.rate, self.report.clone())),
                    Some(Err(e)) => self.report.lock().iter_mut().for_each(|r| r.problem = Some(e.clone())),
                    None => {}
                }
                match lobo {
                    Some(r) => {
                        self.send(Msg::Room(Box::new(Reverb::new(r, self.rate))));
                        self.send(Msg::Lobo(Some(self.book.clone())));
                    }
                    None => {
                        self.todo.clear();
                        self.send(Msg::Lobo(None));
                    }
                }
            }
            Job::Load(p, tabs) => {
                self.perf = p.clone();
                if let Some(mut b) = self.loba.take() {
                    b.plan(&p).into_iter().for_each(|m| self.send(m));
                    self.loba = Some(b);
                }
                self.send(Msg::Load(p, tabs));
                self.book();
            }
            Job::Msg(Msg::Play(at)) if self.lobo => {
                let (_, order) = Book::plan(self.rest().filter(|h| h.at >= at).chain(self.rest()), &self.book);
                self.todo = order.into();
                self.start = Some((at, vec![]));
                self.need();
                self.go();
            }
            Job::Msg(m) => {
                match &m {
                    Msg::Stop => self.start = None,
                    Msg::Tap(h) if self.loba.as_ref().is_some_and(|b| b.touch(h).is_some()) => {
                        let p = self.loba.as_ref().and_then(|b| b.touch(h));
                        return p.into_iter().for_each(|p| self.send(Msg::Touch(p)));
                    }
                    Msg::Tap(h) if self.lobo => {
                        let (b, todo) = Book::plan(std::iter::once(h), &self.book);
                        b.fill_all(&todo);
                        let mut all = Book::clone(&self.book);
                        all.join(&b);
                        self.hand(all);
                    }
                    _ => {}
                }
                self.send(m);
            }
        }
    }
    fn hand(&mut self, b: Book) {
        self.last = Some(std::mem::replace(&mut self.book, Arc::new(b)));
        self.send(Msg::Lobo(Some(self.book.clone())));
    }
    /// The notes Lobo Sounds plays: all of them, or what Loba Cero leaves.
    fn rest(&self) -> Box<dyn Iterator<Item = &Hit> + '_> {
        match &self.loba {
            Some(b) => Box::new(b.rest(&self.perf)),
            None => Box::new(self.perf.hits.iter()),
        }
    }
    fn book(&mut self) {
        if self.lobo {
            let (b, todo) = Book::plan(self.rest(), &self.book);
            self.todo = todo.into();
            self.hand(b);
        }
    }
    /// What has to be ready for the start that is waiting.
    fn need(&mut self) {
        if let Some(at) = self.start.as_ref().map(|s| s.0) {
            let (_, need) = Book::plan(self.rest().filter(|h| h.at + h.dur > at && h.at < at + AHEAD), &self.book);
            self.start = Some((at, need));
        }
    }
    fn work(&mut self) {
        if let Some(b) = self.loba.as_mut().filter(|b| !b.todo.is_empty()) {
            let was = b.gone.len();
            let list = b.work();
            let changed = b.gone.len() != was;
            list.into_iter().for_each(|m| self.send(m));
            if changed {
                self.book();
                self.need();
            }
            return self.go();
        }
        let n = std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(1)).clamp(1, 6);
        let list: Vec<Id> = self.todo.drain(..n.min(self.todo.len())).collect();
        self.book.fill_all(&list);
        self.go();
    }
    /// Starts when enough is ready.
    fn go(&mut self) {
        if let Some((at, need)) = &self.start {
            if self.loba.as_ref().is_some_and(|b| !b.todo.is_empty()) {
                return;
            }
            if self.todo.is_empty() || need.iter().all(|id| self.book.get(id).is_some()) {
                let at = *at;
                self.start = None;
                self.send(Msg::Play(at));
            }
        }
    }
}

pub struct Player {
    tx: Option<Sender<Job>>,
    busy: Arc<AtomicBool>,
    lobo: bool,
    report: Arc<Mutex<Report>>,
    at: Arc<AtomicU64>,
    on: Arc<AtomicBool>,
    pace: Arc<AtomicU64>,
    pub rate: f32,
    tabs: Tables,
    pub problem: Option<String>,
    #[cfg(feature = "audio")]
    _stream: Option<cpal::Stream>,
}
impl Player {
    /// A player that makes no sound, for checks that shouldn't be heard.
    pub fn silent() -> Player {
        Player {
            tx: None,
            busy: Default::default(),
            lobo: false,
            report: Default::default(),
            at: Default::default(),
            on: Default::default(),
            pace: Default::default(),
            rate: 44100.0,
            tabs: Tables::new(),
            problem: Some("Sound is switched off.".into()),
            #[cfg(feature = "audio")]
            _stream: None,
        }
    }
    #[cfg(not(feature = "audio"))]
    pub fn new() -> Player {
        Player::silent()
    }
    #[cfg(feature = "audio")]
    pub fn new() -> Player {
        let mut p = Player::silent();
        let (done, back) = channel();
        match open(p.at.clone(), p.on.clone(), p.pace.clone(), done) {
            Ok((s, tx, rate)) => {
                p._stream = Some(s);
                let (jobs, rx) = channel();
                let desk = Desk { tx, rate, lobo: false, perf: Default::default(), book: Default::default(), last: None, todo: Default::default(), start: None, busy: p.busy.clone(), loba: None, report: p.report.clone(), back };
                if let Err(e) = std::thread::Builder::new().name("sounds".into()).spawn(move || desk.run(rx)) {
                    p.problem = Some(format!("No sound output: {e}."));
                    return p;
                }
                p.tx = Some(jobs);
                p.rate = rate;
                p.problem = None;
            }
            Err(e) => p.problem = Some(format!("No sound output: {e}. Everything else still works; connect a sound device and restart to hear the score.")),
        }
        p
    }
    pub fn send(&self, m: Msg) {
        self.ask(Job::Msg(m));
    }
    fn ask(&self, j: Job) {
        if let Some(t) = &self.tx {
            let _ = t.send(j);
        }
    }
    pub fn load(&mut self, p: Arc<Performance>) {
        if !self.lobo {
            tables(&p, self.rate, &mut self.tabs);
        }
        self.ask(Job::Load(p, self.tabs.clone()));
    }
    pub fn choose(&mut self, with: Choice) {
        self.lobo = with.lobo.is_some();
        self.ask(Job::Choose(with));
    }
    /// How far Loba Cero is with its instruments.
    pub fn report(&self) -> Report {
        self.report.lock().map(|r| r.clone()).unwrap_or_default()
    }
    /// Sounds are still being prepared.
    pub fn busy(&self) -> bool {
        self.lobo && self.busy.load(Ordering::Relaxed)
    }
    pub fn play(&self, at: f64) {
        self.at.store(at.to_bits(), Ordering::Relaxed);
        self.on.store(self.tx.is_some(), Ordering::Relaxed);
        self.send(Msg::Play(at));
    }
    pub fn stop(&self) {
        self.on.store(false, Ordering::Relaxed);
        self.send(Msg::Stop);
    }
    pub fn playing(&self) -> bool {
        self.on.load(Ordering::Relaxed)
    }
    /// The speed right now, which the speed trainer raises while playing.
    pub fn speed(&self) -> Option<f64> {
        Some(f64::from_bits(self.pace.load(Ordering::Relaxed))).filter(|v| *v > 0.0 && self.playing())
    }
    pub fn at(&self) -> f64 {
        f64::from_bits(self.at.load(Ordering::Relaxed))
    }
}

#[cfg(feature = "audio")]
fn open(at: Arc<AtomicU64>, on: Arc<AtomicBool>, pace: Arc<AtomicU64>, done: Sender<Box<Lane>>) -> Result<(cpal::Stream, Sender<Msg>, f32), String> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    let dev = cpal::default_host().default_output_device().ok_or("no output device was found")?;
    let cfg = dev.default_output_config().map_err(|e| e.to_string())?;
    if cfg.sample_format() != cpal::SampleFormat::F32 && cfg.sample_format() != cpal::SampleFormat::I16 {
        return Err("the device uses an unusual sample format".into());
    }
    let rate = cfg.sample_rate().0 as f32;
    let ch = cfg.channels() as usize;
    let (tx, rx) = channel();
    let mut run = runner(rate, rx, at, on, pace, done);
    let err = |_| {};
    let stream = if cfg.sample_format() == cpal::SampleFormat::F32 {
        dev.build_output_stream(&cfg.config(), move |o: &mut [f32], _: &_| run(o.len() / ch, &mut |i, l, r| spread(&mut o[i * ch..(i + 1) * ch], l, r)), err, None)
    } else {
        dev.build_output_stream(&cfg.config(), move |o: &mut [i16], _: &_| run(o.len() / ch, &mut |i, l, r| spread(&mut o[i * ch..(i + 1) * ch], (l * 32767.0) as i16, (r * 32767.0) as i16)), err, None)
    }
    .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok((stream, tx, rate))
}
#[cfg(feature = "audio")]
fn spread<T: Copy + Default>(o: &mut [T], l: T, r: T) {
    for (i, x) in o.iter_mut().enumerate() {
        *x = match i {
            0 => l,
            1 => r,
            _ => T::default(),
        };
    }
}
#[cfg(feature = "audio")]
fn runner(rate: f32, rx: Receiver<Msg>, at: Arc<AtomicU64>, on: Arc<AtomicBool>, pace: Arc<AtomicU64>, done: Sender<Box<Lane>>) -> impl FnMut(usize, &mut dyn FnMut(usize, f32, f32)) + Send {
    let mut e = Engine::new(rate);
    e.done = Some(done);
    let mut buf = vec![];
    move |frames, put| {
        while let Ok(m) = rx.try_recv() {
            e.handle(m);
        }
        buf.resize(frames * 2, 0.0);
        let was = e.playing();
        e.render(&mut buf);
        if e.playing() {
            at.store(e.at.max(e.from).to_bits(), Ordering::Relaxed);
            pace.store(e.speed.to_bits(), Ordering::Relaxed);
        } else if was {
            on.store(false, Ordering::Relaxed);
        }
        for i in 0..frames {
            put(i, buf[i * 2], buf[i * 2 + 1]);
        }
    }
}
#[cfg(not(feature = "audio"))]
#[allow(dead_code)]
fn unused() -> (Sender<Msg>, Receiver<Msg>) {
    channel()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pitch of a voice: how far apart its waves lie, measured over many of them.
    fn heard(program: u8, key: u8, curve: Vec<(f32, f32)>) -> f32 {
        let rate = 48000.0;
        let mut tabs = Tables::new();
        let h = Hit { at: 0.0, dur: 1.0, tick: 0, ticks: 0, key, vel: 0.8, player: 0, program, curve, ..Default::default() };
        tables(&Performance { hits: vec![h.clone()], ..Default::default() }, rate, &mut tabs);
        let mut v = Voice::new(&h, &tabs, rate, 7);
        let x: Vec<f32> = (0..24000).map(|_| v.next(rate).unwrap_or(0.0)).skip(6000).collect();
        let same = |lag: usize| x[..8000].iter().zip(&x[lag..]).map(|(a, b)| a * b).sum::<f32>();
        let guess = rate / freq(key);
        let n = 10.0;
        let best = ((guess * n * 0.96) as usize..(guess * n * 1.04) as usize).max_by(|a, b| same(*a).total_cmp(&same(*b))).unwrap();
        12.0 * (guess * n / best as f32).log2()
    }
    /// Two seconds of clicks once a second and one note at 1 s.
    fn engine() -> Engine {
        let mut e = Engine::new(48000.0);
        let hits = vec![Hit { at: 1.0, dur: 0.2, key: 60, vel: 0.8, ..Default::default() }];
        let p = Arc::new(Performance { hits, clicks: vec![(0.0, true), (1.0, false)], len: 2.0, ..Default::default() });
        let mut t = Tables::new();
        tables(&p, 48000.0, &mut t);
        e.handle(Msg::Load(p, t));
        e
    }
    fn run(e: &mut Engine, secs: f32) -> f32 {
        let mut b = vec![0.0; (secs * 48000.0) as usize * 2];
        e.render(&mut b);
        b.iter().fold(0.0, |a, x| a.max(x.abs()))
    }
    #[test]
    fn music_waits_until_its_lobo_sounds_are_ready() {
        let (tx, heard) = channel();
        let (jobs, rx) = channel();
        let desk = Desk { tx, rate: 48000.0, lobo: false, perf: Default::default(), book: Default::default(), last: None, todo: Default::default(), start: None, busy: Default::default(), loba: None, report: Default::default(), back: channel().1 };
        let run = std::thread::spawn(move || desk.run(rx));
        let p = Arc::new(crate::perform::perform_as(&crate::sample::sample(), true));
        for j in [Job::Choose(Some(Room::default()).into()), Job::Load(p.clone(), Tables::new()), Job::Msg(Msg::Play(0.0))] {
            jobs.send(j).unwrap();
        }
        let mut e = Engine::new(48000.0);
        while !e.playing() {
            e.handle(heard.recv_timeout(std::time::Duration::from_secs(60)).expect("it starts"));
        }
        let b = e.book.clone().unwrap();
        for h in p.hits.iter().filter(|h| h.at < AHEAD) {
            if let crate::lobo::book::Plan::Held(id) | crate::lobo::book::Plan::Once { id, .. } | crate::lobo::book::Plan::Blown { id, .. } = crate::lobo::book::plan(h) {
                assert!(b.get(&id).is_some(), "{id:?}");
            }
        }
        e.handle(Msg::Mix(vec![Channel { gain: 1.0, pan: 0.0 }; 5], 0.8));
        assert!(self::run(&mut e, 2.0) > 0.05);
        // Stopped while it still prepares: nothing starts afterwards.
        for j in [Job::Choose(Choice::default()), Job::Choose(Some(Room::default()).into()), Job::Msg(Msg::Play(0.0)), Job::Msg(Msg::Stop)] {
            jobs.send(j).unwrap();
        }
        drop(jobs);
        run.join().unwrap();
        let last = heard.try_iter().filter(|m| matches!(m, Msg::Play(_) | Msg::Stop)).last();
        assert!(matches!(last, Some(Msg::Stop)));
    }
    #[test]
    fn a_count_comes_before_the_music() {
        let mut e = engine();
        e.handle(Msg::CountIn(vec![(1.0, true), (0.5, false)], false));
        e.handle(Msg::Play(1.0));
        assert!(run(&mut e, 0.1) > 0.01, "the first click");
        assert_eq!((e.lead.len(), e.next), (1, 0));
        run(&mut e, 0.85);
        assert_eq!((e.lead.len(), e.next), (0, 0), "the note waits for its beat");
        run(&mut e, 0.1);
        assert_eq!(e.next, 1);
    }
    #[test]
    fn the_trainer_speeds_up_after_some_rounds() {
        let mut e = engine();
        e.handle(Msg::Speed(0.5));
        e.handle(Msg::Loop(Some((0.0, 0.5))));
        e.handle(Msg::Train(Some((0.25, 2, 0.8))));
        e.handle(Msg::Play(0.0));
        run(&mut e, 1.5);
        assert_eq!((e.rounds, e.speed), (1, 0.5));
        run(&mut e, 0.7);
        assert_eq!((e.rounds, e.speed), (2, 0.75));
        run(&mut e, 5.0);
        assert_eq!(e.speed, 0.8, "never beyond the goal");
    }
    #[test]
    fn the_score_follows_the_recording() {
        let mut e = engine();
        let track = Arc::new(crate::backing::Track { samples: vec![[8000; 2]; 48000 * 6], rate: 48000.0 });
        let sync = |p| crate::backing::Sync::new(p);
        e.handle(Msg::Backing(Some(Backing { track: track.clone(), sync: sync(vec![(0.0, 1.0), (2.0, 5.0)]), gain: 1.0 })));
        e.handle(Msg::Own(0.0));
        e.handle(Msg::Play(0.0));
        assert!(run(&mut e, 1.0) > 0.1, "the recording is heard");
        assert!((e.at - 0.5).abs() < 0.01, "two seconds of recording are one of the score: {}", e.at);
        e.handle(Msg::Backing(Some(Backing { track, sync: sync(vec![(0.0, 0.0), (6.0, 6.0)]), gain: 1.0 })));
        assert!((e.at - 2.0).abs() < 0.01, "the recording stays where it is: {}", e.at);
    }
    #[test]
    fn strings_sound_in_tune_and_bend() {
        for key in [40, 52, 64, 76] {
            assert!(heard(25, key, vec![]).abs() < 0.08, "key {key}: {}", heard(25, key, vec![]));
            let up = heard(25, key, vec![(0.0, 0.5)]);
            assert!((up - 0.5).abs() < 0.08, "key {key}: a quarter tone up is {up}");
        }
        assert!((heard(73, 72, vec![(0.0, -0.5)]) + 0.5).abs() < 0.08);
    }
}
