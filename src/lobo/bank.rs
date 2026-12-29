//! The sound file of Lobo Sounds: what `tools/lobo` measured in recordings of real instruments.
//! Two kinds of entry. A *tone* is the strength of every harmonic over time, for instruments that
//! keep sounding; the engine builds the sound from it anew. A *shot* is a short recording, for
//! everything that is struck or plucked, packed with linear prediction and four bits a sample.
//!
//! This file is shared with `tools/lobo`, so it uses nothing from the rest of VillaWolf.
#![allow(dead_code)]

use std::borrow::Cow;

/// Lowest level a tone knows, in dB below its loudest harmonic.
pub const FLOOR: f32 = -90.0;
/// Bands of the noise in a tone: breath, bow hair. Upper edges in Hz.
pub const BANDS: [f32; 10] = [250.0, 500.0, 900.0, 1500.0, 2300.0, 3400.0, 5000.0, 7500.0, 11000.0, 16000.0];

/// One moment of a tone, in dB.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    pub harm: Vec<f32>,
    pub noise: [f32; BANDS.len()],
}
#[derive(Clone, Debug, Default)]
pub struct Tone {
    /// The beginning, one frame every `ONSET` seconds.
    pub onset: Vec<Frame>,
    /// The rest, one every `HOLD` seconds.
    pub hold: Vec<Frame>,
}
pub const ONSET: f32 = 0.012;
pub const HOLD: f32 = 0.05;

#[derive(Clone, Debug, Default)]
pub struct Shot<'a> {
    pub rate: u32,
    pub len: u32,
    /// Where the end goes round again; `len` when it doesn't.
    pub turn: u32,
    /// How fast the round part dies away, in dB a second.
    pub fall: f32,
    /// How loud it seems as it is stored, see `heard`.
    pub level: f32,
    pub data: Cow<'a, [u8]>,
    /// Half the difference between left and right; empty for one microphone.
    pub side: Cow<'a, [u8]>,
}
/// How loud a frequency seems next to 1 kHz, halfway to the A curve: a tuba isn't as soft as that says.
pub fn heard(f: f32) -> f32 {
    let q = (f * f) as f64;
    let a = 12194f64.powi(2) * q * q / ((q + 20.6f64.powi(2)) * ((q + 107.7f64.powi(2)) * (q + 737.9f64.powi(2))).sqrt() * (q + 12194f64.powi(2)));
    ((a * 1.2589) as f32).max(1e-4)
}
#[derive(Clone, Debug)]
pub enum Body<'a> {
    Tone(Tone),
    Shot(Shot<'a>),
}
#[derive(Clone, Debug)]
pub struct Entry<'a> {
    /// Which instrument and way of playing, as in "trumpet.harmon".
    pub set: String,
    /// MIDI key, with the recording's own tuning; the drum's number in a kit.
    pub key: f32,
    /// How loud it was played, 0–1.
    pub loud: f32,
    pub body: Body<'a>,
}

// ------------------------------------------------------------ reading and writing

struct Out(Vec<u8>);
impl Out {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u32(&mut self, v: u32) {
        self.0.extend(v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.0.extend(v.to_le_bytes());
    }
    fn frames(&mut self, f: &[Frame]) {
        let n = f.iter().map(|f| f.harm.len()).max().unwrap_or(0);
        self.u8(f.len() as u8);
        self.u8(n as u8);
        let db = |v: f32| ((v.clamp(FLOOR, 12.0) - FLOOR) / (12.0 - FLOOR) * 255.0).round() as u8;
        for x in f {
            for i in 0..n {
                self.u8(db(x.harm.get(i).copied().unwrap_or(FLOOR)));
            }
            x.noise.iter().for_each(|v| self.u8(db(*v)));
        }
    }
}
pub fn write(list: &[Entry]) -> Vec<u8> {
    let mut o = Out(b"LOBO2\0".to_vec());
    o.u32(list.len() as u32);
    for e in list {
        o.u8(e.set.len() as u8);
        o.0.extend(e.set.bytes());
        o.f32(e.key);
        o.f32(e.loud);
        match &e.body {
            Body::Tone(t) => {
                o.u8(0);
                o.frames(&t.onset);
                o.frames(&t.hold);
            }
            Body::Shot(s) => {
                o.u8(1);
                for v in [s.rate, s.len, s.turn, s.data.len() as u32, s.side.len() as u32] {
                    o.u32(v);
                }
                o.f32(s.fall);
                o.f32(s.level);
                o.0.extend(s.data.iter());
                o.0.extend(s.side.iter());
            }
        }
    }
    o.0
}
struct In<'a>(&'a [u8]);
impl<'a> In<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if n > self.0.len() {
            return None;
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Some(a)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn f32(&mut self) -> Option<f32> {
        Some(f32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn frames(&mut self) -> Option<Vec<Frame>> {
        let (k, n) = (self.u8()? as usize, self.u8()? as usize);
        let db = |v: u8| v as f32 / 255.0 * (12.0 - FLOOR) + FLOOR;
        (0..k)
            .map(|_| {
                let harm = self.take(n)?.iter().map(|v| db(*v)).collect();
                let mut noise = [0.0; BANDS.len()];
                for (a, b) in noise.iter_mut().zip(self.take(BANDS.len())?) {
                    *a = db(*b);
                }
                Some(Frame { harm, noise })
            })
            .collect()
    }
}
pub fn read(b: &[u8]) -> Option<Vec<Entry<'_>>> {
    let mut i = In(b);
    if i.take(6)? != b"LOBO2\0" {
        return None;
    }
    (0..i.u32()?)
        .map(|_| {
            let n = i.u8()? as usize;
            let set = String::from_utf8(i.take(n)?.to_vec()).ok()?;
            let (key, loud) = (i.f32()?, i.f32()?);
            let body = if i.u8()? == 0 {
                Body::Tone(Tone { onset: i.frames()?, hold: i.frames()? })
            } else {
                let [rate, len, turn, size, side] = [i.u32()?, i.u32()?, i.u32()?, i.u32()?, i.u32()?];
                Body::Shot(Shot { rate, len, turn, fall: i.f32()?, level: i.f32()?, data: i.take(size as usize)?.into(), side: i.take(side as usize)?.into() })
            };
            Some(Entry { set, key, loud, body })
        })
        .collect()
}

// ------------------------------------------------------------ packing sound

/// Samples that share one set of prediction coefficients, and those that share one step size.
const BLOCK: usize = 1024;
const SUB: usize = 32;
const ORDER: usize = 8;
const COEF: f32 = 4096.0;
fn step(code: u8) -> f32 {
    // Sixth roots of two: 1 dB apart, from far below 16 bits up to full scale.
    2f32.powf(code as f32 / 6.0) / 65536.0
}
/// Coefficients that predict a sample from those before it (Levinson and Durbin's recursion).
fn predictor(x: &[f32]) -> [i16; ORDER] {
    let n = x.len();
    let w: Vec<f64> = x.iter().enumerate().map(|(i, v)| *v as f64 * (0.5 - 0.5 * (std::f64::consts::TAU * (i as f64 + 0.5) / n as f64).cos())).collect();
    let mut r = [0.0f64; ORDER + 1];
    for (k, r) in r.iter_mut().enumerate() {
        *r = w.iter().skip(k).zip(&w).map(|(a, b)| a * b).sum();
    }
    r[0] = r[0] * 1.00002 + 1e-9;
    let mut a = [0.0f64; ORDER + 1];
    let mut e = r[0];
    for i in 1..=ORDER {
        let k = (r[i] - (1..i).map(|j| a[j] * r[i - j]).sum::<f64>()) / e;
        let old = a;
        a[i] = k;
        for j in 1..i {
            a[j] = old[j] - k * old[i - j];
        }
        e *= 1.0 - k * k;
    }
    let mut o = [0i16; ORDER];
    for (o, a) in o.iter_mut().zip(&a[1..]) {
        *o = (a * COEF as f64).round().clamp(-32768.0, 32767.0) as i16;
    }
    o
}
fn predict(c: &[f32; ORDER], past: &[f32; ORDER]) -> f32 {
    c.iter().zip(past).map(|(a, b)| a * b).sum()
}
fn push(past: &mut [f32; ORDER], v: f32) {
    past.copy_within(0..ORDER - 1, 1);
    past[0] = v;
}
pub fn pack(x: &[f32]) -> Vec<u8> {
    let mut o = vec![];
    let mut past = [0.0f32; ORDER];
    for (b, block) in x.chunks(BLOCK).enumerate() {
        let from = (b * BLOCK).saturating_sub(256);
        let q = predictor(&x[from..(b * BLOCK + BLOCK + 256).min(x.len())]);
        q.iter().for_each(|v| o.extend(v.to_le_bytes()));
        let c = q.map(|v| v as f32 / COEF);
        for sub in block.chunks(SUB) {
            // Try the steps around the likely one and keep the best.
            let mut p = past;
            let mut top = 1e-6f32;
            for &v in sub {
                top = top.max((v - predict(&c, &p)).abs());
                push(&mut p, v);
            }
            let guess = ((top / 7.0 * 65536.0).max(1.0).log2() * 6.0).round() as i32;
            let mut best = (f32::MAX, 0u8, vec![], past);
            for s in (guess - 6).max(0)..=(guess + 6).clamp(0, 127) {
                let d = step(s as u8);
                let (mut p, mut err, mut out) = (past, 0.0, Vec::with_capacity(SUB));
                for &v in sub {
                    let g = predict(&c, &p);
                    let k = ((v - g) / d).round().clamp(-8.0, 7.0);
                    let y = g + k * d;
                    err += (y - v) * (y - v);
                    out.push(k as i8);
                    push(&mut p, y);
                }
                if err < best.0 {
                    best = (err, s as u8, out, p);
                }
            }
            o.push(best.1);
            for two in best.2.chunks(2) {
                o.push((two[0] as u8 & 15) | (two.get(1).map_or(0, |v| *v as u8 & 15) << 4));
            }
            past = best.3;
        }
    }
    o
}
pub fn unpack(d: &[u8], len: usize) -> Vec<f32> {
    let mut i = In(d);
    let mut x = Vec::with_capacity(len);
    let mut past = [0.0f32; ORDER];
    'all: while x.len() < len {
        let Some(q) = i.take(ORDER * 2) else { break };
        let mut c = [0.0; ORDER];
        c.iter_mut().zip(q.chunks(2)).for_each(|(c, b)| *c = i16::from_le_bytes([b[0], b[1]]) as f32 / COEF);
        let end = (x.len() + BLOCK).min(len);
        while x.len() < end {
            let n = SUB.min(end - x.len());
            let (Some(s), Some(b)) = (i.u8(), i.take((n + 1) / 2)) else { break 'all };
            let d = step(s);
            for k in 0..n {
                let v = (b[k / 2] >> (k % 2 * 4)) & 15;
                let v = ((v << 4) as i8 >> 4) as f32;
                let y = predict(&c, &past) + v * d;
                push(&mut past, y);
                x.push(y);
            }
        }
    }
    x.resize(len, 0.0);
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_comes_back_from_the_file() {
        let x: Vec<f32> = (0..20000).map(|i| {
            let t = i as f32 / 32000.0;
            (-3.0 * t).exp() * 0.5 * ((t * 1382.0).sin() + 0.5 * (t * 2764.0).sin() + 0.2 * (t * 9000.0).sin())
        }).collect();
        let d = pack(&x);
        assert!(d.len() < x.len() * 6 / 10, "{} bytes", d.len());
        let y = unpack(&d, x.len());
        let (s, e) = x.iter().zip(&y).fold((0.0, 0.0), |a, (x, y)| (a.0 + x * x, a.1 + (x - y) * (x - y)));
        assert!(10.0 * (s / e).log10() > 45.0, "noise only {} dB below", 10.0 * (s / e).log10());
        let f = Frame { harm: vec![0.0, -20.0, -47.0], noise: [-60.0; BANDS.len()] };
        let list = vec![
            Entry { set: "flute".into(), key: 60.1, loud: 0.5, body: Body::Tone(Tone { onset: vec![f.clone()], hold: vec![f.clone(), f] }) },
            Entry { set: "harp".into(), key: 40.0, loud: 1.0, body: Body::Shot(Shot { rate: 32000, len: 20000, turn: 20000, fall: 0.0, level: 0.4, data: d.clone().into(), side: d[..500].to_vec().into() }) },
        ];
        let file = write(&list);
        let back = read(&file).unwrap();
        assert_eq!(back.len(), 2);
        let Body::Tone(t) = &back[0].body else { panic!() };
        assert!((t.hold[1].harm[2] + 47.0).abs() < 0.3 && t.onset.len() == 1);
        let Body::Shot(s) = &back[1].body else { panic!() };
        assert_eq!((s.data == d, *s.side == d[..500], s.len), (true, true, 20000));
        assert!(read(&write(&list)[..100]).is_none(), "a broken file isn't read");
    }
}
