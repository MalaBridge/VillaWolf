//! A tuner that listens to all the strings at once, or to one, in the tuning of the instrument.

use std::f32::consts::{PI, TAU};
use std::sync::{Arc, Mutex};

const N: usize = 32768;

/// What the microphone heard last, newest at the end.
type Heard = Arc<Mutex<Vec<f32>>>;

/// How one string is doing.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Reading {
    /// Hundredths of a half step, below or above where it should be.
    pub cents: f32,
    pub level: f32,
}

#[derive(Default)]
pub struct Tuner {
    heard: Heard,
    rate: f32,
    pub problem: Option<String>,
    pub now: Vec<Option<Reading>>,
    looked: Option<std::time::Instant>,
    #[cfg(feature = "audio")]
    stream: Option<cpal::Stream>,
}
impl Tuner {
    pub fn on(&self) -> bool {
        #[cfg(feature = "audio")]
        return self.stream.is_some();
        #[cfg(not(feature = "audio"))]
        false
    }
    pub fn stop(&mut self) {
        #[cfg(feature = "audio")]
        {
            self.stream = None;
        }
        self.now.clear();
        self.heard.lock().unwrap().clear();
    }
    #[cfg(not(feature = "audio"))]
    pub fn start(&mut self) {
        self.problem = Some("This build has no sound input.".into());
    }
    #[cfg(feature = "audio")]
    pub fn start(&mut self) {
        match listen(self.heard.clone()) {
            Ok((s, rate)) => (self.stream, self.rate, self.problem) = (Some(s), rate, None),
            Err(e) => self.problem = Some(format!("No microphone: {e}.")),
        }
    }
    /// Look at the newest sound, a few times a second. `strings`: how high each should be, in hertz.
    pub fn update(&mut self, strings: &[f32]) {
        if self.looked.is_some_and(|l| l.elapsed().as_millis() < 90) {
            return;
        }
        self.looked = Some(std::time::Instant::now());
        let x = self.heard.lock().unwrap().clone();
        if x.len() < N {
            return;
        }
        let new = read(&x[x.len() - N..], self.rate, strings);
        self.now.resize(strings.len(), None);
        for (old, new) in self.now.iter_mut().zip(new) {
            // Steady the needle.
            *old = match (*old, new) {
                (Some(o), Some(n)) if (o.cents - n.cents).abs() < 15.0 => Some(Reading { cents: o.cents * 0.6 + n.cents * 0.4, level: n.level }),
                (_, n) => n,
            };
        }
    }
}

#[cfg(feature = "audio")]
fn listen(heard: Heard) -> Result<(cpal::Stream, f32), String> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    let dev = cpal::default_host().default_input_device().ok_or("none was found")?;
    let cfg = dev.default_input_config().map_err(|e| e.to_string())?;
    let (rate, ch) = (cfg.sample_rate().0 as f32, cfg.channels() as usize);
    let put = move |v: &mut dyn Iterator<Item = f32>| {
        let mut h = heard.lock().unwrap();
        h.extend(v);
        let extra = h.len().saturating_sub(N);
        h.drain(..extra);
    };
    let err = |_| {};
    let s = match cfg.sample_format() {
        cpal::SampleFormat::F32 => dev.build_input_stream(&cfg.config(), move |x: &[f32], _: &_| put(&mut x.chunks(ch).map(|c| c.iter().sum())), err, None),
        cpal::SampleFormat::I16 => dev.build_input_stream(&cfg.config(), move |x: &[i16], _: &_| put(&mut x.chunks(ch).map(|c| c.iter().map(|v| *v as f32 / 32768.0).sum())), err, None),
        _ => return Err("it uses an unusual sample format".into()),
    }
    .map_err(|e| e.to_string())?;
    s.play().map_err(|e| e.to_string())?;
    Ok((s, rate))
}

/// In place; the length is a power of two.
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        for k in 0..len / 2 {
            let (s, c) = (-(TAU as f64) * k as f64 / len as f64).sin_cos();
            let (s, c) = (s as f32, c as f32);
            let mut i = k;
            while i < n {
                let q = i + len / 2;
                let (a, b) = (re[q] * c - im[q] * s, re[q] * s + im[q] * c);
                (re[q], im[q]) = (re[i] - a, im[i] - b);
                re[i] += a;
                im[i] += b;
                i += len;
            }
        }
        len *= 2;
    }
}

/// Where each string is, from `N` samples.
fn read(x: &[f32], rate: f32, strings: &[f32]) -> Vec<Option<Reading>> {
    let n = x.len();
    let mut re: Vec<f32> = x.iter().enumerate().map(|(i, v)| v * (0.5 - 0.5 * (i as f32 / n as f32 * 2.0 * PI).cos())).collect();
    let mut im = vec![0.0; n];
    fft(&mut re, &mut im);
    let amp: Vec<f32> = (0..n / 2).map(|i| (re[i] * re[i] + im[i] * im[i]).sqrt() / n as f32).collect();
    // The highest point near `f`, up to `within` half steps away: (hertz, height).
    let peak = |f: f32, within: f32| -> Option<(f32, f32)> {
        let bin = |f: f32| (f * n as f32 / rate) as usize;
        let k = 2f32.powf(within / 12.0);
        let (a, b) = (bin(f / k).max(1), (bin(f * k) + 1).min(n / 2 - 2));
        let i = (a..=b).max_by(|p, q| amp[*p].total_cmp(&amp[*q]))?;
        if amp[i] < amp[i - 1] || amp[i] < amp[i + 1] {
            return None;
        }
        // For this window, a parabola through the logarithms is close to the true top.
        let [l, m, r] = [amp[i - 1], amp[i], amp[i + 1]].map(|v| v.max(1e-9).ln());
        let d = 0.5 * (l - r) / (l - 2.0 * m + r).min(-1e-6);
        Some(((i as f32 + d) * rate / n as f32, amp[i]))
    };
    let found: Vec<Option<(f32, f32)>> = strings
        .iter()
        .enumerate()
        .map(|(i, f)| {
            // Look no further than halfway to the next string.
            let near = strings.iter().enumerate().filter(|s| s.0 != i).map(|s| (s.1 / f).log2().abs() * 12.0).filter(|d| *d > 0.3).fold(5.0f32, f32::min);
            peak(*f, (near * 0.48).min(1.6))
        })
        .collect();
    let most = found.iter().flatten().fold(0.0f32, |a, p| a.max(p.1));
    let loud = |p: &(f32, f32)| p.1 > 0.0004 && p.1 > most * 0.06;
    // One low string alone also has overtones where higher strings are.
    let over = |p: &(f32, f32)| found.iter().flatten().any(|q| loud(q) && q.0 < p.0 * 0.8 && { let k = p.0 / q.0; (k - k.round()).abs() < 0.03 && p.1 < q.1 * 1.5 });
    let strum = found.iter().flatten().filter(|p| loud(p) && !over(p)).count() >= 3;
    let mut out: Vec<Option<Reading>> = vec![None; strings.len()];
    for (i, p) in found.iter().enumerate() {
        let Some(p) = p.filter(loud) else { continue };
        if strum || !over(&p) {
            out[i] = Some(Reading { cents: (p.0 / strings[i]).log2() * 1200.0, level: p.1 });
        }
    }
    out
}

pub fn hertz(midi: f32) -> f32 {
    440.0 * 2f32.powf((midi - 69.0) / 12.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    const OPEN: [f32; 6] = [64.0, 59.0, 55.0, 50.0, 45.0, 40.0];
    /// Strings (which, cents off) with their overtones.
    fn strum(list: &[(usize, f32)]) -> Vec<Option<Reading>> {
        let rate = 48000.0;
        let mut x = vec![0.0f32; N];
        for (s, c) in list {
            let f = hertz(OPEN[*s] + c / 100.0);
            for (k, a) in [(1, 0.1), (2, 0.06), (3, 0.04), (4, 0.02), (5, 0.01)] {
                for (i, v) in x.iter_mut().enumerate() {
                    *v += a * (TAU as f64 * (f as f64 * k as f64 * i as f64 / rate as f64).fract()).sin() as f32;
                }
            }
        }
        read(&x, rate, &OPEN.map(hertz))
    }
    #[test]
    fn single_strings_are_measured() {
        for s in 0..6 {
            for c in [-40.0, -3.0, 0.0, 12.0] {
                let r = strum(&[(s, c)]);
                for (i, x) in r.iter().enumerate() {
                    assert_eq!(x.is_some(), i == s, "string {s} at {c}: {r:?}");
                }
                assert!((r[s].unwrap().cents - c).abs() < 1.5, "string {s} at {c}: {r:?}");
            }
        }
    }
    #[test]
    fn a_strum_shows_every_string() {
        let off = [0.0, -8.0, 5.0, 14.0, -20.0, 3.0];
        let r = strum(&(0..6).map(|i| (i, off[i])).collect::<Vec<_>>());
        for i in 0..6 {
            assert!((r[i].expect("a string").cents - off[i]).abs() < 5.0, "{r:?}");
        }
    }
    #[test]
    fn silence_is_nothing() {
        assert!(read(&vec![0.0; N], 48000.0, &OPEN.map(hertz)).iter().all(|r| r.is_none()));
    }
}
