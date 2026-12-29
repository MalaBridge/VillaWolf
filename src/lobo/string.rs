//! A plucked string: a wave running to and fro between bridge and finger, losing its top first
//! (Karplus and Strong 1983; Jaffe and Smith 1983; Smith's digital waveguides). The left hand can
//! change its length while it sounds.

use super::read::Inst;
use super::room::Biquad;
use crate::strings::{Join, Tone};
use std::f32::consts::TAU;

/// What an instrument does with its strings.
struct Make {
    /// Seconds to fade by 60 dB: the open low strings, and the top of the sound.
    ring: f32,
    top: f32,
    /// Where it is plucked, as part of the string, and how sharp the pick or finger is.
    place: f32,
    edge: f32,
    /// How far apart the two strings of a pair, or the two directions of one string, are, in cents.
    pair: f32,
    /// Resonances of the body: frequency, width, strength.
    body: &'static [(f32, f32, f32)],
    /// How much of the string itself is heard next to the body.
    own: f32,
    /// Magnets: where they sit, and the frequency they and the cable let through.
    magnet: Option<(f32, f32, f32)>,
    gain: f32,
}
fn make(i: Inst) -> Make {
    match i {
        Inst::NylonGuitar => Make { ring: 5.5, top: 0.5, place: 0.16, edge: 0.34, pair: 0.5, body: &[(98.0, 9.0, 0.55), (198.0, 11.0, 0.8), (285.0, 14.0, 0.35), (415.0, 16.0, 0.4), (560.0, 14.0, 0.25)], own: 0.75, magnet: None, gain: 1.5 },
        Inst::SteelGuitar => Make { ring: 8.0, top: 1.3, place: 0.13, edge: 0.62, pair: 0.7, body: &[(103.0, 9.0, 0.5), (192.0, 11.0, 0.65), (380.0, 14.0, 0.35), (590.0, 14.0, 0.25)], own: 0.8, magnet: None, gain: 1.4 },
        Inst::ElectricBass => Make { ring: 9.0, top: 0.55, place: 0.14, edge: 0.3, pair: 0.2, body: &[], own: 1.0, magnet: Some((0.28, 2600.0, 0.9)), gain: 1.3 },
        Inst::Ukulele => Make { ring: 2.0, top: 0.35, place: 0.2, edge: 0.4, pair: 0.6, body: &[(265.0, 9.0, 0.6), (390.0, 11.0, 0.8), (690.0, 13.0, 0.4)], own: 0.65, magnet: None, gain: 2.0 },
        Inst::Banjo => Make { ring: 1.7, top: 0.7, place: 0.09, edge: 0.85, pair: 0.4, body: &[(330.0, 4.0, 0.5), (620.0, 4.0, 0.8), (1150.0, 4.0, 0.6), (2200.0, 4.0, 0.3)], own: 0.45, magnet: None, gain: 1.6 },
        Inst::Mandolin => Make { ring: 2.6, top: 0.9, place: 0.12, edge: 0.8, pair: 3.2, body: &[(205.0, 8.0, 0.4), (430.0, 9.0, 0.7), (850.0, 10.0, 0.4)], own: 0.7, magnet: None, gain: 1.8 },
        _ => Make { ring: 9.0, top: 1.1, place: 0.12, edge: 0.6, pair: 0.25, body: &[], own: 1.0, magnet: Some((0.17, 3700.0, 1.5)), gain: 1.0 },
    }
}
struct Wire {
    buf: Vec<f32>,
    at: usize,
    lp: f32,
    detune: f32,
    gain: f32,
}
pub struct Plucked {
    wires: [Wire; 2],
    /// Loss each time round, and how much duller.
    g: f32,
    a: f32,
    /// Strike still to be fed into the string.
    push: Vec<f32>,
    fed: usize,
    body: Vec<(Biquad, f32)>,
    own: f32,
    /// Distance between the two ends of the magnet's comb, and its filter.
    magnet: Option<(f32, Biquad)>,
    period: f32,
    was: f32,
    key: f32,
    seed: u32,
    rate: f32,
    make: Make,
    out: f32,
    thump: Option<[Biquad; 2]>,
    dc: f32,
}
fn hz(key: f32) -> f32 {
    440.0 * 2f32.powf((key - 69.0) / 12.0)
}
/// Loss and dullness that give these times to the bottom and at 4 kHz.
fn losses(f: f32, ring: f32, top: f32, rate: f32) -> (f32, f32) {
    let g = 10f32.powf(-3.0 / (f * ring));
    // One-pole filter with the wanted strength at 4 kHz (never above the pitch itself).
    let want = (10f32.powf(-3.0 / (f * top)) / g).min(0.9999);
    let w = TAU * 4000f32.max(f * 2.0).min(rate * 0.3) / rate;
    let (c, h) = (w.cos(), want * want);
    // |H|² = (1-a)² / (1 - 2a cos w + a²) = h
    let b = (1.0 - h * c) / (1.0 - h);
    let a = b - (b * b - 1.0).max(0.0).sqrt();
    (g, a.clamp(0.0, 0.95))
}
impl Plucked {
    pub fn new(i: Inst, key: u8, vel: f32, tone: Tone, seed: u32, rate: f32) -> Plucked {
        let m = make(i);
        let f = hz(key as f32);
        // High strings are short and fade sooner.
        let ring = m.ring * (110.0 / f).powf(0.45).clamp(0.2, 1.5);
        let (ring, top, place, edge) = match tone {
            Tone::Plain => (ring, m.top, m.place, m.edge),
            Tone::Mute => (0.4 * ring.min(1.6), 0.07, m.place * 0.7, m.edge * 0.55),
            Tone::Dead => (0.05, 0.03, m.place, 0.6),
            Tone::Harmonic => (ring * 0.9, m.top * 0.7, 0.42, m.edge * 0.6),
            Tone::Slap => (ring * 0.7, m.top * 1.4, 0.05, 0.95),
            Tone::Pop => (ring * 0.5, m.top * 1.3, 0.07, 1.0),
            Tone::Tap => (ring * 0.8, m.top * 0.8, 0.48, 0.35),
            Tone::Bright => (ring * 0.9, m.top * 1.2, 0.055, (m.edge * 1.3).min(1.0)),
            Tone::Dark => (ring, m.top * 0.8, 0.3, m.edge * 0.55),
            Tone::Knock => (0.02, 0.02, 0.5, 0.2),
        };
        let (g, a) = losses(f, ring, top.min(ring), rate);
        let n = (rate / hz(key as f32 - 14.0)) as usize + 16;
        let wire = |detune: f32, gain: f32| Wire { buf: vec![0.0; n], at: 0, lp: 0.0, detune: 2f32.powf(detune / 1200.0), gain };
        let period = rate / f;
        let mut p = Plucked {
            wires: [wire(-m.pair * 0.5, if m.pair > 2.0 { 0.5 } else { 0.68 }), wire(m.pair * 0.5, if m.pair > 2.0 { 0.5 } else { 0.32 })],
            g,
            a,
            push: vec![],
            fed: 0,
            body: m.body.iter().map(|b| (Biquad::band(b.0, b.1, rate), b.2)).collect(),
            own: m.own,
            magnet: m.magnet.map(|x| (x.0 * 0.65 * rate / 82.4, Biquad::low(x.1, x.2, rate))),
            period,
            was: period,
            key: key as f32,
            seed: seed | 1,
            rate,
            make: m,
            out: 0.0,
            thump: matches!(tone, Tone::Knock | Tone::Slap).then(|| [Biquad::band(115.0, 4.0, rate), Biquad::band(230.0, 5.0, rate)]),
            dc: 0.0,
        };
        p.strike(vel, place, edge, if matches!(tone, Tone::Slap | Tone::Pop) { 0.5 } else { 0.08 });
        p
    }
    fn noise(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
    /// The string is pulled aside and let go: one push at the pick, and its mirror from the bridge.
    fn strike(&mut self, vel: f32, place: f32, edge: f32, rough: f32) {
        let n = self.period.ceil() as usize;
        let gap = (self.period * place).max(1.0);
        // Harder playing makes a sharper corner.
        let cut = (700.0 + 13000.0 * edge * (0.25 + 0.75 * vel)).min(self.rate * 0.4);
        let mut x = vec![0.0f32; n + 40];
        // The corner is a push of the width of the finger, with some skin or plectrum noise.
        let c = 1.0 - (-TAU * cut / self.rate).exp();
        let (mut l1, mut l2) = (0.0, 0.0);
        for i in 0..x.len() {
            let mut v = if i == 0 { 1.0 } else { 0.0 };
            if (i as f32) < gap.max(self.rate * 0.002) {
                v += self.noise() * rough * 0.25;
            }
            l1 += (v - l1) * c;
            l2 += (l1 - l2) * c;
            x[i] = l2;
        }
        let from = x.clone();
        for i in 0..x.len() {
            let p = i as f32 - gap;
            if p >= 0.0 {
                let (k, r) = (p as usize, p.fract());
                x[i] -= 0.96 * (from[k] * (1.0 - r) + if k > 0 { from[k - 1] * r } else { 0.0 });
            }
        }
        // The bridge feels the slope of the string, which stays until the mirror comes: a flat
        // stretch as long as the place is far from the bridge, with nothing left over in the mean.
        let mut sum = 0.0;
        for v in &mut x {
            sum = sum * 0.9995 + *v;
            *v = sum;
        }
        let mean = x[..n].iter().sum::<f32>() / n as f32;
        x.truncate(n);
        x.iter_mut().for_each(|v| *v -= mean);
        // The same loudness whatever the pitch and the touch.
        let e = x.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
        let g = (self.period / 100.0).sqrt() * 0.9 / e;
        x.iter_mut().for_each(|v| *v *= g);
        self.push = x;
        self.fed = 0;
    }
    /// The left hand goes on by itself.
    pub fn carry(&mut self, join: Join, vel: f32) {
        if join == Join::Hammer {
            self.strike(vel * 0.6, 0.45, 0.4, 0.05);
            self.push.iter_mut().for_each(|v| *v *= 0.32);
        }
    }
    /// The hand stops the string.
    pub fn damp(&mut self, secs: f32) {
        (self.g, self.a) = losses(hz(self.key), secs, secs * 0.5, self.rate);
    }
    /// A block, bent by so many half steps at its end.
    pub fn render(&mut self, out: &mut [f32], bend: f32) {
        let period = self.rate / hz(self.key + bend);
        let step = (period - self.was) / out.len() as f32;
        // The filter itself delays a little.
        let own = self.a / (1.0 - self.a);
        let (g, a) = (self.g, self.a);
        for o in out.iter_mut() {
            self.was += step;
            let push = self.push.get(self.fed).copied().unwrap_or(0.0);
            self.fed += 1;
            let mut sum = 0.0;
            for w in &mut self.wires {
                let n = w.buf.len();
                let d = (self.was / w.detune - own - 1.0).clamp(2.0, n as f32 - 4.0);
                let y = read(&w.buf, w.at, d);
                w.lp = y * (1.0 - a) + w.lp * a;
                let x = w.lp * g + push + 1e-18;
                w.at += 1;
                if w.at == n {
                    w.at = 0;
                }
                w.buf[w.at] = x;
                let heard = match self.magnet {
                    // The magnet hears the wave coming and, turned round, going.
                    Some((gap, _)) => x - read(&w.buf, w.at, gap.min(self.was * 0.5)) * 0.9,
                    None => x,
                };
                sum += heard * w.gain;
            }
            let mut y = sum * self.own;
            for (b, k) in &mut self.body {
                y += b.run(sum) * *k * 2.0;
            }
            if let Some((_, f)) = &mut self.magnet {
                y = f.run(y);
            }
            if let Some(t) = &mut self.thump {
                y += (t[0].run(push) + t[1].run(push) * 0.6) * 6.0;
            }
            self.dc += (y - self.dc) * 0.002;
            *o = (y - self.dc) * self.make.gain;
        }
        self.was = period;
        // A low string is quiet for a while within every wave, so its loudness is remembered.
        self.out = out.iter().fold(self.out * 0.93, |a: f32, v| a.max(v.abs()));
    }
    pub fn silent(&self) -> bool {
        self.fed > self.push.len() && self.out < 1e-4
    }
}
/// Four points around a place in a ring, `d` samples back.
#[inline]
fn read(b: &[f32], at: usize, d: f32) -> f32 {
    let n = b.len();
    let k = d as usize;
    let r = d - k as f32;
    let i = |j: usize| {
        let q = at + n - j;
        b[if q >= n { q - n } else { q }]
    };
    let (m, x, y, z) = (i(k.max(1) - 1), i(k), i(k + 1), i(k + 2));
    // Lagrange, third order.
    let (r1, r2, r3) = (r + 1.0, r - 1.0, r - 2.0);
    -m * r * r2 * r3 / 6.0 + x * r1 * r2 * r3 / 2.0 - y * r1 * r * r3 / 2.0 + z * r1 * r * r2 / 6.0
}
