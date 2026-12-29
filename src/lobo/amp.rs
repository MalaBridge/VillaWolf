//! A guitar amplifier that is turned up too far. All strings of a player go through it together:
//! chords growl because their tones beat against each other inside the valve, which a distortion
//! of every note by itself would never do. The curve is averaged between samples (antiderivative
//! antialiasing, Parker and others 2016), so that high notes don't whistle.

use super::room::Biquad;

/// How strong an electric guitar is at mf before the amplifier.
const USUAL: f32 = 0.0235;

pub struct Amp {
    pub player: usize,
    /// What the player's strings give in this block.
    pub bus: [f32; 64],
    /// How far it is turned up, and how loud the score wants the player to be.
    pub drive: f32,
    pub force: f32,
    /// A string sounds in this block.
    pub on: bool,
    now: f32,
    /// Before the valve: no mud, more of the middle. After it: the loudspeaker.
    pre: [Biquad; 3],
    mid: Biquad,
    cab: [Biquad; 4],
    bite: Biquad,
    was: f32,
    quiet: u32,
}
/// Integral of tanh.
fn sum(x: f32) -> f32 {
    x.abs() + (-2.0 * x.abs()).exp().ln_1p()
}
impl Amp {
    pub fn new(player: usize, rate: f32) -> Amp {
        Amp {
            player,
            bus: [0.0; 64],
            drive: 0.0,
            force: 0.0,
            on: false,
            now: 0.0,
            pre: [Biquad::high(105.0, 0.7, rate), Biquad::low(5200.0, 0.6, rate), Biquad::low(9000.0, 0.7, rate)],
            mid: Biquad::band(720.0, 0.6, rate),
            // Nothing below, nothing above: twelve-inch paper.
            cab: [Biquad::high(82.0, 0.9, rate), Biquad::low(5000.0, 0.8, rate), Biquad::low(6800.0, 0.6, rate), Biquad::high(25.0, 0.7, rate)],
            bite: Biquad::band(2500.0, 1.1, rate),
            was: 0.0,
            quiet: 0,
        }
    }
    /// Plays the block in `bus`. False when nothing is left to hear.
    pub fn run(&mut self, n: usize, rate: f32) -> bool {
        if self.on {
            // Louder at once, softer slowly, as the strings that ring on are.
            let k = 1.0 - (-(n as f32) / (rate * if self.force > self.now { 0.002 } else { 0.08 })).exp();
            self.now = if self.now == 0.0 { self.force } else { self.now + (self.force - self.now) * k };
        }
        // A soft touch cleans the tone, a hard one roughens it, but less than it changes the loudness.
        let up = (15.0 * 60f32.powf(self.drive)) * (USUAL / self.now.max(1e-4)).sqrt();
        let out = self.now * (1.25 - 0.25 * self.drive);
        let lean = 0.22 * self.drive.min(0.6);
        let mut most = 0.0f32;
        for o in &mut self.bus[..n] {
            let mut x = *o + 1e-18;
            for f in &mut self.pre {
                x = f.run(x);
            }
            x = (x + self.mid.run(x) * 0.8) * up + lean;
            let d = x - self.was;
            let y = if d.abs() > 0.02 { (sum(x) - sum(self.was)) / d } else { (0.5 * (x + self.was)).tanh() };
            self.was = x;
            let mut y = y;
            for f in &mut self.cab {
                y = f.run(y);
            }
            *o = (y + self.bite.run(y) * 1.1) * out;
            most = most.max(o.abs());
        }
        self.quiet = if self.on || most > 1e-5 { 0 } else { self.quiet + 1 };
        self.quiet < 20
    }
    pub fn clear(&mut self) {
        self.bus = [0.0; 64];
        (self.on, self.force, self.drive) = (false, 0.0, 0.0);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn play(f: &[f32], strong: f32, drive: f32) -> Vec<f32> {
        let rate = 48000.0;
        let mut a = Amp::new(0, rate);
        let mut o = vec![];
        for b in 0..750 {
            a.clear();
            (a.on, a.force, a.drive) = (true, strong, drive);
            for i in 0..64 {
                let t = (b * 64 + i) as f32 / rate;
                a.bus[i] = f.iter().map(|f| (t * f * std::f32::consts::TAU).sin()).sum::<f32>() * strong * 1.4;
            }
            a.run(64, rate);
            o.extend(a.bus);
        }
        o[24000..].to_vec()
    }
    fn at(x: &[f32], f: f32) -> f32 {
        let (mut a, mut b) = (0.0, 0.0);
        for (i, v) in x.iter().enumerate() {
            let p = std::f32::consts::TAU * (f as f64 * i as f64 / 48000.0).fract() as f32;
            (a, b) = (a + v * p.cos(), b + v * p.sin());
        }
        (a * a + b * b).sqrt() * 2.0 / x.len() as f32
    }
    #[test]
    fn a_driven_amplifier_adds_harmonics_and_growls_but_keeps_the_dynamics() {
        let x = play(&[220.0], USUAL, 0.5);
        assert!(at(&x, 660.0) > at(&x, 220.0) * 0.1, "a third harmonic: {} {}", at(&x, 660.0), at(&x, 220.0));
        let c = play(&[220.0, 330.0], USUAL, 0.5);
        assert!(at(&c, 110.0) > at(&c, 220.0) * 0.03, "the difference of two tones");
        let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
        let (p, f) = (rms(&play(&[220.0], USUAL * 0.4, 0.5)), rms(&play(&[220.0], USUAL * 1.7, 0.5)));
        assert!(f / p > 2.5 && f < 0.15, "{p} {f}");
        // A high note folds back only very little.
        let h = play(&[2093.0], USUAL, 1.0);
        assert!(at(&h, 48000.0 - 2093.0 * 23.0 + 0.0) < at(&h, 2093.0) * 0.01);
    }
}
