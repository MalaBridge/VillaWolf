//! Breath that can be heard: air rushing through a mouth and an instrument. Hiss is even; breath
//! is not. It has the vowel of the lips, the resonances of the tube behind them, every part of it
//! flutters on its own, and it begins with a puff.

use super::room::Biquad;

struct Band {
    shape: Biquad,
    gain: f32,
    /// How strong the band is now: a slow walk by chance.
    walk: [f32; 2],
    was: f32,
}
pub struct Breath {
    bands: Vec<Band>,
    /// A mouth is soft: "hhh", not "sss".
    soft: Biquad,
    sway: f32,
    t: f32,
    seed: u32,
}
/// Lips and mouth: Hz, sharpness, dB. Little is left at the top, unlike in white noise.
const MOUTH: [(f32, f32, f32); 4] = [(620.0, 1.3, -3.0), (1500.0, 1.7, -5.0), (3100.0, 1.6, -17.0), (6200.0, 1.2, -27.0)];

impl Breath {
    /// `odd`: a tube closed at one end, which has every second resonance only.
    pub fn new(f: f32, odd: bool, rate: f32, seed: u32) -> Breath {
        let tube = (0..7).map(|i| (f * if odd { 2 * i + 1 } else { i + 1 } as f32, 11.0 + 2.0 * i as f32, -1.0 - 2.6 * i as f32));
        let bands = tube
            .chain(MOUTH)
            .filter(|b| b.0 < rate * 0.42 && b.0 > 90.0)
            // White noise leaves a band with a strength that grows with its width.
            .map(|(f, q, db)| Band { shape: Biquad::band(f, q, rate), gain: 10f32.powf(db / 20.0) / (std::f32::consts::PI * f / q / rate).sqrt(), walk: [0.0; 2], was: 0.0 })
            .collect();
        Breath { bands, soft: Biquad::low(3600.0, 0.6, rate), sway: 0.0, t: 0.0, seed: seed | 1 }
    }
    fn chance(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
    /// Adds breath with a strength of about `much`.
    pub fn run(&mut self, out: &mut [f32], much: f32, rate: f32) {
        let n = out.len();
        let secs = n as f32 / rate;
        self.t += secs;
        // Noise of strength 1.
        let mut air = [0.0f32; 64];
        for a in &mut air[..n] {
            *a = self.chance() * 1.732;
            *a = self.soft.run(*a);
        }
        // The chest: slow, and the same for everything. The lips: quick, and different for every band.
        let (slow, quick) = (1.0 - (-secs * 9.0).exp(), 1.0 - (-secs * 45.0).exp());
        self.sway += (self.chance() * 9.0 - self.sway) * slow;
        let puff = 1.0 + 0.8 * (-self.t / 0.09).exp();
        for i in 0..self.bands.len() {
            let c = self.chance();
            let b = &mut self.bands[i];
            b.walk[0] += (c * 6.0 - b.walk[0]) * quick;
            b.walk[1] += (b.walk[0] - b.walk[1]) * quick;
            let to = b.gain * much * 0.45 * (self.sway * 0.45 + b.walk[1] * 0.7).clamp(-1.6, 1.0).exp() * puff;
            let d = (to - b.was) / n as f32;
            for (o, a) in out.iter_mut().zip(&air) {
                b.was += d;
                *o += b.shape.run(*a) * b.was;
            }
            b.was = to;
        }
    }
}
