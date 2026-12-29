//! Sounds made from a formula, for the instruments nobody recorded for us: voices, accordion,
//! bagpipe, synthesizer, electric piano, celesta.

use super::bank::{Frame, Tone, BANDS, FLOOR, ONSET};
use super::read::Inst;
use std::f32::consts::TAU;

fn hz(key: f32) -> f32 {
    440.0 * 2f32.powf((key - 69.0) / 12.0)
}
/// Resonances of the vowel "a": frequency, level in dB, width. From published tables of sung vowels.
const VOWELS: [[(f32, f32, f32); 5]; 4] = [
    [(600.0, 0.0, 60.0), (1040.0, -7.0, 70.0), (2250.0, -9.0, 110.0), (2450.0, -9.0, 120.0), (2750.0, -20.0, 130.0)],
    [(650.0, 0.0, 80.0), (1080.0, -6.0, 90.0), (2650.0, -7.0, 120.0), (2900.0, -8.0, 130.0), (3250.0, -22.0, 140.0)],
    [(800.0, 0.0, 80.0), (1150.0, -4.0, 90.0), (2800.0, -20.0, 120.0), (3500.0, -30.0, 130.0), (4950.0, -50.0, 140.0)],
    [(800.0, 0.0, 80.0), (1150.0, -6.0, 90.0), (2900.0, -26.0, 120.0), (3900.0, -24.0, 130.0), (4950.0, -50.0, 140.0)],
];
fn voice(f: f32, k: usize, key: f32, loud: f32, choir: bool) -> f32 {
    // Bass, tenor, alto, soprano melt into one another.
    let at = ((key - 48.0) / 8.0).clamp(0.0, 3.0);
    let (a, r) = ((at as usize).min(2), at - (at as usize).min(2) as f32);
    let x = f * k as f32;
    let mut p = 1e-6f32;
    for (u, v) in VOWELS[a].iter().zip(&VOWELS[a + 1]) {
        let mix = |a: f32, b: f32| a + (b - a) * r;
        // High voices open the mouth until the lowest resonance reaches the note.
        let c = mix(u.0, v.0).max(if u.0 < 900.0 { f } else { 0.0 });
        let w = mix(u.2, v.2) * if choir { 1.7 } else { 1.2 };
        p += 10f32.powf(mix(u.1, v.1) / 10.0) / (1.0 + ((x - c) / w).powi(2));
    }
    let source = -(12.0 - 5.0 * loud) * (k as f32).log2();
    10.0 * p.log10() + source * 0.75
}
pub fn tone(i: Inst, key: f32, loud: f32) -> Tone {
    let f = hz(key);
    let n = ((14500.0 / f) as usize).clamp(1, 110);
    let (attack, breath): (f32, f32) = match i {
        Inst::Singer => (0.07, -44.0),
        Inst::Choir => (0.13, -36.0),
        Inst::Accordion => (0.05, -50.0),
        Inst::Bagpipe => (0.015, -60.0),
        _ => (0.012, -90.0),
    };
    let harm: Vec<f32> = (1..=n)
        .map(|k| {
            let (o, x) = ((k as f32).log2(), f * k as f32);
            match i {
                Inst::Singer | Inst::Choir => voice(f, k, key, loud, i == Inst::Choir),
                // Free reeds: many harmonics, damped by the box.
                Inst::Accordion => -5.0 * o - if k % 2 == 0 { 3.0 } else { 0.0 } - (x / 5200.0).powi(2) * 9.0 + 5.0 * (-((x - 1300.0) / 700.0).powi(2)).exp(),
                // A conical double reed: the fundamental is weak.
                Inst::Bagpipe => -(1.0 - (x / 1100.0).min(1.0)) * 12.0 - (x / 1400.0).max(1.0).log2() * 9.0,
                _ => -6.0 * o - (x / (1500.0 + 5000.0 * loud)).max(1.0).log2() * 10.0,
            }
        })
        .collect();
    let top = harm.iter().copied().fold(-200.0, f32::max);
    let harm: Vec<f32> = harm.iter().map(|v| (v - top).max(FLOOR)).collect();
    let mut noise = [FLOOR; BANDS.len()];
    noise.iter_mut().enumerate().for_each(|(b, v)| *v = (breath - if b < 3 { 10.0f32 } else { 0.0 }).max(FLOOR));
    let onset = (0..30)
        .map(|j| {
            let t = j as f32 * ONSET;
            let on = 1.0 - (-t / attack).exp();
            let g = |k: usize| 20.0 * on.max(1e-4).log10() * (1.0 + 0.25 * (k as f32).ln());
            Frame { harm: harm.iter().enumerate().map(|(k, v)| (v + g(k + 1)).max(FLOOR)).collect(), noise: noise.map(|v| (v + 6.0 * (-t / 0.05).exp()).max(FLOOR)) }
        })
        .collect();
    Tone { onset, hold: vec![Frame { harm, noise }; 24] }
}
/// A struck bar or reed: partials that die away one by one.
pub fn struck(i: Inst, key: f32, loud: f32, rate: f32) -> Vec<f32> {
    let f = hz(key);
    // Partial, level, seconds to fade by 60 dB.
    let parts: &[(f32, f32, f32)] = match i {
        // A steel bar over a wooden box.
        Inst::Celesta => &[(1.0, 1.0, 2.6), (2.0, 0.05, 1.2), (4.0, 0.16, 0.7), (6.3, 0.05, 0.25), (10.1, 0.03, 0.12)],
        // A tine and its heavy tone bar, heard by a magnet: harmonics from the magnet, a ping from the tine.
        _ => &[(1.0, 1.0, 5.0), (2.0, 0.42, 3.4), (3.0, 0.13, 2.0), (4.0, 0.06, 1.4), (5.0, 0.03, 1.0), (7.1, 0.12, 0.28), (20.3, 0.03, 0.1)],
    };
    let hold = (1.0 - (key - 60.0) / 55.0).clamp(0.3, 1.8);
    let n = (rate * (3.0 * hold).min(4.0)) as usize;
    let mut x = vec![0.0f32; n];
    for (j, p) in parts.iter().enumerate().filter(|p| f * p.1 .0 < rate * 0.45) {
        let bright = if j == 0 { 1.0 } else { (0.25 + 1.1 * loud).powf(1.0 + 0.2 * j as f32) };
        let (w, d) = (TAU * f * p.0 / rate, (-6.9 / (p.2 * hold * rate)).exp());
        // Resonator recursion instead of a sine for every sample.
        let (c, mut a, mut b) = (2.0 * w.cos(), 0.0f32, -w.sin());
        let mut g = p.1 * bright;
        for v in &mut x {
            *v += a * g;
            g *= d;
            (a, b) = (c * a - b, a);
        }
    }
    let ramp = (rate * 0.0015) as usize;
    (0..ramp).for_each(|k| x[k] *= k as f32 / ramp as f32);
    let end = (rate * 0.1) as usize;
    (0..end).for_each(|k| x[n - 1 - k] *= k as f32 / end as f32);
    let top = x.iter().fold(1e-6f32, |a, v| a.max(v.abs()));
    x.iter_mut().for_each(|v| *v *= 0.9 / top);
    x
}
