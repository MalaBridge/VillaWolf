//! Reading WAV files, Fourier transform, pitch, resampling.
use std::f64::consts::{PI, TAU};

pub struct Wav {
    pub rate: f32,
    pub ch: Vec<Vec<f32>>,
}
pub fn wav(b: &[u8]) -> Option<Wav> {
    if b.get(..4)? != b"RIFF" {
        return None;
    }
    let (mut i, mut fmt) = (12, (0u16, 0usize, 0u32, 0u16));
    while i + 8 <= b.len() {
        let id = &b[i..i + 4];
        let n = u32::from_le_bytes(b[i + 4..i + 8].try_into().ok()?) as usize;
        let d = &b[i + 8..(i + 8 + n).min(b.len())];
        let u16_ = |k: usize| u16::from_le_bytes([d[k], d[k + 1]]);
        if id == b"fmt " {
            let mut kind = u16_(0);
            if kind == 0xFFFE && d.len() >= 26 {
                kind = u16_(24);
            }
            fmt = (kind, u16_(2) as usize, u32::from_le_bytes(d[4..8].try_into().ok()?), u16_(14));
        } else if id == b"data" {
            let (kind, ch, rate, bits) = fmt;
            let w = bits as usize / 8;
            let mut o = vec![vec![]; ch];
            for f in d.chunks_exact(w * ch) {
                for c in 0..ch {
                    let s = &f[c * w..(c + 1) * w];
                    o[c].push(match (kind, bits) {
                        (1, 16) => i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0,
                        (1, 24) => (i32::from_le_bytes([0, s[0], s[1], s[2]]) >> 8) as f32 / 8388608.0,
                        (1, 32) => i32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f32 / 2147483648.0,
                        (3, 32) => f32::from_le_bytes([s[0], s[1], s[2], s[3]]),
                        _ => return None,
                    });
                }
            }
            return Some(Wav { rate: rate as f32, ch: o });
        }
        i += 8 + n + (n & 1);
    }
    None
}
/// Radix-2, in place.
pub fn fft(re: &mut [f64], im: &mut [f64]) {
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
    let mut len = 2;
    while len <= n {
        let w: Vec<(f64, f64)> = (0..len / 2).map(|k| (TAU * k as f64 / len as f64).sin_cos()).collect();
        for s in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (wi, wr) = (-w[k].0, w[k].1);
                let (a, b) = (s + k, s + k + len / 2);
                let (xr, xi) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                (re[b], im[b]) = (re[a] - xr, im[a] - xi);
                re[a] += xr;
                im[a] += xi;
            }
        }
        len *= 2;
    }
}
/// Power per bin of a Hann window around `at`, scaled so that the bins of a sine with amplitude A
/// add up to A². Second value: Hz per bin. Third: what one bin of white noise of power 1 per Hz gives.
pub fn power(ch: &[Vec<f32>], rate: f32, at: usize, len: usize) -> (Vec<f64>, f64, f64) {
    let n = (len * 2).next_power_of_two();
    let mut o = vec![0.0; n / 2];
    let w: Vec<f64> = (0..len).map(|i| 0.5 - 0.5 * (TAU * (i as f64 + 0.5) / len as f64).cos()).collect();
    let sw: f64 = w.iter().map(|w| w * w).sum();
    for c in ch {
        let (mut re, mut im) = (vec![0.0; n], vec![0.0; n]);
        for i in 0..len {
            let k = at as i64 + i as i64 - len as i64 / 2;
            if k >= 0 && (k as usize) < c.len() {
                re[i] = c[k as usize] as f64 * w[i];
            }
        }
        fft(&mut re, &mut im);
        for (o, (r, i)) in o.iter_mut().zip(re.iter().zip(&im)) {
            *o += (r * r + i * i) * 4.0 / (n as f64 * sw) / ch.len() as f64;
        }
    }
    (o, rate as f64 / n as f64, 2.0 * rate as f64 / n as f64)
}
/// How often a second the wave repeats (normalised square difference, McLeod and Wyvill 2005).
pub fn pitch(x: &[f32], rate: f32, lo: f32, hi: f32) -> Option<(f32, f32)> {
    let n = x.len();
    let (a, b) = ((rate / hi) as usize, ((rate / lo) as usize).min(n / 2));
    if b <= a + 2 {
        return None;
    }
    let m = (2 * n).next_power_of_two();
    let (mut re, mut im) = (vec![0.0; m], vec![0.0; m]);
    re.iter_mut().zip(x).for_each(|(r, x)| *r = *x as f64);
    fft(&mut re, &mut im);
    for i in 0..m {
        re[i] = re[i] * re[i] + im[i] * im[i];
        im[i] = 0.0;
    }
    fft(&mut re, &mut im);
    let e: Vec<f64> = std::iter::once(0.0).chain(x.iter().scan(0.0, |s, x| { *s += (*x as f64).powi(2); Some(*s) })).collect();
    let v: Vec<f64> = (0..=b + 1).map(|t| 2.0 * re[t] / m as f64 / (e[n - t] + e[n] - e[t]).max(1e-12)).collect();
    let peaks: Vec<usize> = (a.max(1)..b).filter(|&t| v[t] > v[t - 1] && v[t] >= v[t + 1] && v[t] > 0.0).collect();
    let top = peaks.iter().map(|&t| v[t]).fold(0.0, f64::max);
    let t = *peaks.iter().find(|&&t| v[t] > top * 0.93)?;
    let d = 0.5 * (v[t - 1] - v[t + 1]) / (v[t - 1] - 2.0 * v[t] + v[t + 1]);
    Some((rate / (t as f64 + d) as f32, v[t] as f32))
}
/// Windowed-sinc resampling.
pub fn resample(x: &[f32], from: f32, to: f32) -> Vec<f32> {
    if from == to {
        return x.to_vec();
    }
    let step = from as f64 / to as f64;
    let cut = (1.0 / step).min(1.0) * 0.94;
    let half = (24.0 / cut).ceil() as i64;
    (0..(x.len() as f64 / step) as usize)
        .map(|i| {
            let p = i as f64 * step;
            let k0 = p.floor() as i64;
            let mut s = 0.0;
            for k in k0 - half + 1..=k0 + half {
                if k >= 0 && (k as usize) < x.len() {
                    let d = p - k as f64;
                    let a = d * cut * PI;
                    let sinc = if a.abs() < 1e-9 { 1.0 } else { a.sin() / a };
                    let u = d / half as f64;
                    s += x[k as usize] as f64 * sinc * cut * (0.42 + 0.5 * (PI * u).cos() + 0.08 * (TAU * u).cos());
                }
            }
            s as f32
        })
        .collect()
}
pub fn flac(b: Vec<u8>) -> Option<Wav> {
    use symphonia::core::{audio::SampleBuffer, codecs::DecoderOptions, io::MediaSourceStream, probe::Hint};
    let s = MediaSourceStream::new(Box::new(std::io::Cursor::new(b)), Default::default());
    let mut f = symphonia::default::get_probe().format(&Hint::new(), s, &Default::default(), &Default::default()).ok()?.format;
    let mut d = symphonia::default::get_codecs().make(&f.default_track()?.codec_params, &DecoderOptions::default()).ok()?;
    let mut o: Option<Wav> = None;
    while let Ok(p) = f.next_packet() {
        let a = d.decode(&p).ok()?;
        let spec = *a.spec();
        let n = spec.channels.count();
        let mut b = SampleBuffer::<f32>::new(a.capacity() as u64, spec);
        b.copy_interleaved_ref(a);
        let w = o.get_or_insert_with(|| Wav { rate: spec.rate as f32, ch: vec![vec![]; n] });
        b.samples().chunks(n).for_each(|f| f.iter().zip(&mut w.ch).for_each(|(v, c)| c.push(*v)));
    }
    o
}

/// How far a tone wanders from its middle, in half steps, every 4 ms.
pub fn wander(x: &[f32], rate: f32, f: f32) -> Vec<f32> {
    let hop = (0.004 * rate) as usize;
    let period = rate / f;
    // Several periods together tell more; more than seven could be mistaken for one more or less.
    let m = (0.01 * f).round().clamp(1.0, 7.0);
    let win = ((0.012 * rate) as usize).max((period * 2.0) as usize);
    let (lo, hi) = ((m * period / 1.06) as usize, (m * period * 1.06) as usize + 1);
    let mut l: Vec<(f32, f32)> = (0..x.len() / hop).map(|i| {
        let c = i * hop;
        let at = |lag: usize| -> f32 {
            let a = c.saturating_sub((lag + win) / 2);
            if a + lag + win > x.len() { return 0.0 }
            let (u, v) = (&x[a..a + win], &x[a + lag..a + lag + win]);
            let e = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
            e(u, v) / (e(u, u) * e(v, v)).sqrt().max(1e-9)
        };
        let r: Vec<f32> = (lo - 1..=hi + 1).map(at).collect();
        let k = (1..r.len() - 1).max_by(|a, b| r[*a].total_cmp(&r[*b])).unwrap();
        let (p, q, s) = (r[k - 1], r[k], r[k + 1]);
        let lag = (lo - 1 + k) as f32 + if p - 2.0 * q + s < 0.0 { (0.5 * (p - s) / (p - 2.0 * q + s)).clamp(-0.5, 0.5) } else { 0.0 };
        (12.0 * (m * rate / lag / f).log2(), if k == 1 || k == r.len() - 2 { 0.0 } else { q })
    }).collect();
    let mut s: Vec<f32> = l.iter().filter(|v| v.1 > 0.8).map(|v| v.0).collect();
    s.sort_by(f32::total_cmp);
    let mid = s.get(s.len() / 2).copied().unwrap_or(0.0);
    // Where nothing is sure, a curve through the two sure places before and after it.
    let sure: Vec<usize> = (0..l.len()).filter(|i| l[*i].1 > 0.75).collect();
    for i in 0..l.len() {
        if l[i].1 > 0.75 {
            continue;
        }
        let k = sure.partition_point(|s| *s < i) as i64;
        let p = |k: i64| sure.get(k.clamp(0, sure.len().max(1) as i64 - 1) as usize).map_or((i as f32, mid), |s| (*s as f32, l[*s].0));
        let (a, b, c, d) = (p(k - 2), p(k - 1), p(k), p(k + 1));
        let w = c.0 - b.0;
        l[i].0 = if w <= 0.0 { b.1 } else {
            let slope = |a: (f32, f32), b: (f32, f32)| if b.0 > a.0 { (b.1 - a.1) / (b.0 - a.0) * w } else { 0.0 };
            let (u, m, n) = ((i as f32 - b.0) / w, slope(a, b), slope(c, d));
            let (m, n) = (m.clamp(-0.3, 0.3), n.clamp(-0.3, 0.3));
            let (u2, u3) = (u * u, u * u * u);
            (2.0 * u3 - 3.0 * u2 + 1.0) * b.1 + (u3 - 2.0 * u2 + u) * m + (3.0 * u2 - 2.0 * u3) * c.1 + (u3 - u2) * n
        };
    }
    let three: Vec<f32> = (0..l.len()).map(|i| {
        let mut w = [l[i.saturating_sub(1)].0, l[i].0, l[(i + 1).min(l.len() - 1)].0];
        w.sort_by(f32::total_cmp);
        w[1] - mid
    }).collect();
    (0..three.len()).map(|i| { let w = &three[i.saturating_sub(1)..(i + 2).min(three.len())]; w.iter().sum::<f32>() / w.len() as f32 }).collect()
}
/// Takes the vibrato out of a tone, so that the engine can shape its own. What the first time
/// leaves is small, and the second time finds it better.
pub fn steady(x: &[f32], rate: f32, f: f32) -> Vec<f32> {
    calm(&level_out(&level_out(x, rate, f), rate, f), rate, f)
}
fn level_out(x: &[f32], rate: f32, f: f32) -> Vec<f32> {
    let d = wander(x, rate, f);
    let hop = (0.004 * rate) as usize;
    let (mut o, mut at) = (Vec::with_capacity(x.len()), 0.0f64);
    while (at as usize) + 1 < x.len() {
        let p = at as f32 / hop as f32;
        let i = (p as usize).min(d.len() - 1);
        let dev = d[i] + (d[(i + 1).min(d.len() - 1)] - d[i]) * p.fract();
        // The way into the note stays as it was played.
        let dev = dev * ((at as f32 / rate - 0.06) / 0.08).clamp(0.0, 1.0);
        let (k, w) = (at as i64, at.fract());
        let mut v = 0.0;
        for j in -11i64..=12 {
            let t = (j as f64 - w) * std::f64::consts::PI;
            let s = if t.abs() < 1e-9 { 1.0 } else { t.sin() / t * (0.5 + 0.5 * (t / 12.5).cos()) };
            v += x.get((k + j).max(0) as usize).copied().unwrap_or(0.0) as f64 * s;
        }
        o.push(v as f32);
        at += 2f64.powf(-dev as f64 / 12.0);
    }
    o
}
/// Harmonics that pulsed with the vibrato become even, one by one.
fn calm(x: &[f32], rate: f32, f: f32) -> Vec<f32> {
    let half = (1.6 * rate / f) as usize;
    let low = |cut: f32| -> Vec<f32> {
        let h: Vec<f32> = (0..=2 * half).map(|i| {
            let t = (i as f32 - half as f32) * std::f32::consts::TAU * cut / rate;
            (if t.abs() < 1e-6 { 1.0 } else { t.sin() / t }) * (0.5 - 0.5 * (std::f32::consts::PI * i as f32 / half as f32).cos())
        }).collect();
        let sum: f32 = h.iter().sum();
        (0..x.len()).map(|n| {
            let a = n as i64 - half as i64;
            let from = (-a).max(0) as usize;
            h[from..].iter().zip(&x[(a + from as i64) as usize..]).map(|(h, x)| h * x).sum::<f32>() / sum
        }).collect()
    };
    let cuts: Vec<f32> = [1.5, 2.5, 3.5, 4.5, 5.5, 6.5, 8.5, 11.5, 16.5].iter().map(|k| k * f).filter(|c| *c < rate * 0.4).collect();
    let mut below = vec![0.0; x.len()];
    let mut o = vec![0.0; x.len()];
    for i in 0..=cuts.len() {
        let up = cuts.get(i).map_or_else(|| x.to_vec(), |c| low(*c));
        let band: Vec<f32> = up.iter().zip(&below).map(|(a, b)| a - b).collect();
        below = up;
        let hop = (0.01 * rate) as usize;
        let e: Vec<f32> = band.chunks(hop).map(|c| c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).collect();
        let near = |i: usize, n: usize| { let r = &e[i.saturating_sub(n)..(i + n + 1).min(e.len())]; r.iter().sum::<f32>() / r.len() as f32 + 1e-14 };
        let g: Vec<f32> = (0..e.len()).map(|i| (near(i, 13) / near(i, 1)).sqrt().clamp(0.4, 2.5).powf(0.85)).collect();
        for (n, (o, b)) in o.iter_mut().zip(&band).enumerate() {
            let p = (n as f32 / hop as f32 - 0.5).max(0.0);
            let i = (p as usize).min(g.len() - 1);
            let v = g[i] + (g[(i + 1).min(g.len() - 1)] - g[i]) * p.fract();
            *o += b * (1.0 + (v - 1.0) * ((n as f32 / rate - 0.12) / 0.15).clamp(0.0, 1.0));
        }
    }
    o
}
