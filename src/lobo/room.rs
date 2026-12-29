//! The rooms: a network of eight delays that feed one another (Stautner and Puckette 1982, Jot 1991).
//! The lengths of the reverberation follow a published description of a large recording studio.

use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Room {
    Dry,
    /// Small and warm.
    StudioTwo,
    /// Big enough for an orchestra.
    #[default]
    StudioOne,
    /// A tiled room with a loudspeaker and a microphone.
    Chamber,
    /// A steel plate that is shaken.
    Plate,
}
impl Room {
    pub const ALL: [Room; 5] = [Room::StudioOne, Room::StudioTwo, Room::Chamber, Room::Plate, Room::Dry];
    pub fn name(self) -> &'static str {
        match self {
            Room::Dry => "No room",
            Room::StudioTwo => "Small studio",
            Room::StudioOne => "Large studio",
            Room::Chamber => "Echo chamber",
            Room::Plate => "Plate",
        }
    }
    fn spec(self) -> Spec {
        match self {
            Room::Dry => Spec { mid: 0.3, high: 0.2, low: 0.3, size: 0.4, pre: 0.0, cut: None, wet: 0.0, early: 0.0 },
            Room::StudioTwo => Spec { mid: 1.2, high: 0.75, low: 1.15, size: 0.62, pre: 0.012, cut: None, wet: 0.2, early: 0.5 },
            Room::StudioOne => Spec { mid: 2.3, high: 1.15, low: 2.55, size: 1.25, pre: 0.024, cut: None, wet: 0.21, early: 0.5 },
            Room::Chamber => Spec { mid: 1.8, high: 0.9, low: 1.8, size: 0.55, pre: 0.02, cut: Some((600.0, 10000.0)), wet: 0.3, early: 0.0 },
            Room::Plate => Spec { mid: 2.6, high: 1.2, low: 3.2, size: 0.45, pre: 0.0, cut: Some((600.0, 10000.0)), wet: 0.3, early: 0.0 },
        }
    }
}
struct Spec {
    /// Seconds to fade by 60 dB, in the middle, above 5 kHz and below 200 Hz.
    mid: f32,
    high: f32,
    low: f32,
    size: f32,
    pre: f32,
    /// Only this range is sent there, 12 dB an octave.
    cut: Option<(f32, f32)>,
    wet: f32,
    early: f32,
}
/// Second-order filter (Bristow-Johnson's formulas).
#[derive(Clone, Copy, Default)]
pub struct Biquad {
    c: [f32; 5],
    z: [f32; 2],
}
impl Biquad {
    pub fn low(f: f32, q: f32, rate: f32) -> Biquad {
        let (w, a, k) = Biquad::base(f, q, rate);
        Biquad::set((1.0 - w) / 2.0, 1.0 - w, (1.0 - w) / 2.0, k, -2.0 * w, 1.0 - a)
    }
    pub fn high(f: f32, q: f32, rate: f32) -> Biquad {
        let (w, a, k) = Biquad::base(f, q, rate);
        Biquad::set((1.0 + w) / 2.0, -1.0 - w, (1.0 + w) / 2.0, k, -2.0 * w, 1.0 - a)
    }
    /// Lets one frequency through at full strength.
    pub fn band(f: f32, q: f32, rate: f32) -> Biquad {
        let (w, a, k) = Biquad::base(f, q, rate);
        Biquad::set(a, 0.0, -a, k, -2.0 * w, 1.0 - a)
    }
    fn base(f: f32, q: f32, rate: f32) -> (f32, f32, f32) {
        let w = TAU * (f / rate).min(0.49);
        let a = w.sin() / (2.0 * q);
        (w.cos(), a, 1.0 + a)
    }
    fn set(b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) -> Biquad {
        Biquad { c: [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0], z: [0.0; 2] }
    }
    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        let y = self.c[0] * x + self.z[0];
        self.z[0] = self.c[1] * x - self.c[3] * y + self.z[1];
        self.z[1] = self.c[2] * x - self.c[4] * y;
        y
    }
}
struct Line {
    buf: Vec<f32>,
    at: usize,
    /// Two shelving steps give three bands their own time.
    lo: f32,
    hi: f32,
    g: [f32; 3],
}
pub struct Reverb {
    lines: Vec<Line>,
    pre: Vec<f32>,
    at: usize,
    cut: Option<[Biquad; 2]>,
    /// First reflections: delay in samples, left, right.
    taps: Vec<(usize, f32, f32)>,
    wet: f32,
    c: (f32, f32),
}
const LINES: [f32; 8] = [0.0297, 0.0371, 0.0411, 0.0437, 0.0533, 0.0597, 0.0671, 0.0733];
impl Reverb {
    pub fn new(room: Room, rate: f32) -> Reverb {
        let s = room.spec();
        let g = |len: usize, t: f32| 10f32.powf(-3.0 * len as f32 / rate / t);
        let lines = LINES
            .iter()
            .map(|l| {
                let n = ((l * s.size * rate) as usize) | 1;
                Line { buf: vec![0.0; n], at: 0, lo: 0.0, hi: 0.0, g: [g(n, s.low), g(n, s.mid), g(n, s.high)] }
            })
            .collect();
        let early = [(0.011, 0.8, 0.35), (0.017, 0.3, 0.75), (0.023, 0.6, 0.2), (0.031, 0.2, 0.55), (0.041, 0.42, 0.3), (0.053, 0.25, 0.4)];
        let taps = early.iter().filter(|_| s.early > 0.0).map(|t| ((t.0 * s.size.max(0.7) * rate) as usize, t.1 * s.early, t.2 * s.early)).collect();
        let most = (rate * 0.1) as usize;
        let one = |f: f32| 1.0 - (-TAU * f / rate).exp();
        let mut r = Reverb { lines, pre: vec![0.0; most], at: 0, cut: s.cut.map(|c| [Biquad::high(c.0, 0.707, rate), Biquad::low(c.1, 0.707, rate)]), taps, wet: s.wet, c: (one(220.0), one(4500.0)) };
        r.taps.push(((s.pre * rate) as usize, 0.0, 0.0));
        r
    }
    /// Adds the room to a block of stereo sound.
    pub fn run(&mut self, io: &mut [[f32; 2]]) {
        if self.wet == 0.0 {
            return;
        }
        let n = self.pre.len();
        let (c_lo, c_hi) = self.c;
        let first = self.taps.len() - 1;
        for x in io {
            let mut dry = (x[0] + x[1]) * 0.5;
            if let Some(c) = &mut self.cut {
                dry = c[0].run(dry);
                dry = c[1].run(dry);
            }
            self.at = (self.at + 1) % n;
            // A tiny constant keeps the tails out of the numbers that processors are slow with.
            self.pre[self.at] = dry + 1e-18;
            let tap = |d: usize| self.pre[(self.at + n - d) % n];
            let (mut l, mut r) = (0.0, 0.0);
            for t in &self.taps[..first] {
                let v = tap(t.0);
                l += v * t.1;
                r += v * t.2;
            }
            let into = tap(self.taps[first].0);
            let mut o = [0.0f32; 8];
            for (o, d) in o.iter_mut().zip(&mut self.lines) {
                let v = d.buf[d.at];
                d.lo += (v - d.lo) * c_lo;
                d.hi += (v - d.hi) * c_hi;
                *o = d.lo * d.g[0] + (d.hi - d.lo) * d.g[1] + (v - d.hi) * d.g[2];
            }
            // Householder: everything goes everywhere and nothing gets lost.
            let sum = o.iter().sum::<f32>() * 0.25;
            for (i, (o, d)) in o.iter().zip(&mut self.lines).enumerate() {
                let push = if i & 2 == 0 { into } else { -into };
                d.buf[d.at] = o - sum + push * 0.35;
                d.at += 1;
                if d.at == d.buf.len() {
                    d.at = 0;
                }
            }
            l += o[0] - o[2] + o[4] - o[6];
            r += o[1] - o[3] + o[5] - o[7];
            x[0] += l * self.wet;
            x[1] += r * self.wet;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rooms_ring_as_long_as_they_should() {
        for (room, secs) in [(Room::StudioTwo, 1.2), (Room::StudioOne, 2.3), (Room::Chamber, 1.8), (Room::Plate, 2.6)] {
            let rate = 32000.0;
            let mut r = Reverb::new(room, rate);
            let mut band = Biquad::band(1000.0, 1.5, rate);
            let mut x = vec![[0.0f32; 2]; (rate * 3.0) as usize];
            x[0] = [1.0, 1.0];
            r.run(&mut x);
            x[0] = [0.0; 2];
            let y: Vec<f32> = x.iter().map(|v| band.run(v[0])).collect();
            let e = |t: f32| y[(t * rate) as usize..((t + 0.2) * rate) as usize].iter().map(|v| v * v).sum::<f32>();
            let rt = 60.0 * 0.8 / (10.0 * (e(0.2) / e(1.0)).log10());
            assert!((rt / secs - 1.0).abs() < 0.15, "{room:?}: {rt} s instead of {secs}");
        }
    }
    #[test]
    fn no_room_changes_nothing() {
        let mut x = [[0.5, -0.25]; 64];
        Reverb::new(Room::Dry, 44100.0).run(&mut x);
        assert_eq!(x, [[0.5, -0.25]; 64]);
    }
}
