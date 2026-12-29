//! Measures the recordings and writes `assets/lobo/lobo.bank`.
//!
//!     cargo run --release -- <folder with the recordings> <bank file> [part of a set's name]
//!
//! The recordings are listed in CREDITS.md; they are in the public domain (CC0 1.0).
#[path = "../../../src/lobo/bank.rs"]
mod bank;
mod dsp;
mod recipe;
use bank::*;
use dsp::*;
use recipe::*;
use std::path::{Path, PathBuf};

fn db(p: f64) -> f32 {
    (10.0 * p.max(1e-20).log10()) as f32
}
/// "…_A#3_…" or "gb3_…" → the key, where C4 is 60.
fn named(file: &str) -> Option<i32> {
    file.trim_end_matches(".wav").trim_end_matches(".flac").split('_').find_map(|w| {
        let b = w.as_bytes();
        let pc = [9, 11, 0, 2, 4, 5, 7].get(b.first()?.to_ascii_uppercase().checked_sub(b'A')? as usize)?;
        let by = match b.get(1) { Some(b'#') => 1, Some(b'b') => -1, _ => 0 };
        let o: i32 = w[1 + (by != 0) as usize..].parse().ok()?;
        Some(12 * (o + 1) + pc + by)
    })
}
fn sound(p: &Path) -> Option<Wav> {
    let b = std::fs::read(p).ok()?;
    if b.starts_with(b"fLaC") { flac(b) } else { wav(&b) }
}
/// The same stroke through the other microphones, where there were any.
fn mixed(p: &Path, r: &Recipe) -> Option<Wav> {
    let mut w = sound(p)?;
    if w.ch.len() == 1 && r.wide {
        w.ch.push(w.ch[0].clone());
    }
    for (dir, begins, much) in r.also {
        // Above and below the same drum.
        let q = if dir.starts_with('_') { p.to_str()?.replace(dir, begins) } else { p.to_str()?.replace('\\', "/").replace("/mid/", &format!("/{dir}/")).replace("/mid_", &format!("/{begins}")).replace("_Mid.", "_Overhead.") };
        let Some(o) = (Path::new(&q) != p && !q.contains("/mid/")).then(|| sound(Path::new(&q))).flatten().filter(|o| o.rate == w.rate) else { continue };
        if q == p.to_str()?.replace('\\', "/") {
            continue;
        }
        for (i, c) in w.ch.iter_mut().enumerate() {
            c.iter_mut().zip(&o.ch[i % o.ch.len()]).for_each(|(a, b)| *a += b * much);
        }
    }
    Some(w)
}
fn key_of(f: f32) -> f32 {
    69.0 + 12.0 * (f / 440.0).log2()
}
fn hz(k: f32) -> f32 {
    440.0 * 2f32.powf((k - 69.0) / 12.0)
}
fn level(c: &[Vec<f32>], at: usize, n: usize) -> f32 {
    let s: f32 = c.iter().map(|c| c[at.min(c.len())..(at + n).min(c.len())].iter().map(|x| x * x).sum::<f32>()).sum();
    (s / (n * c.len()) as f32).sqrt()
}
/// Where the sound begins and how loud it gets.
fn begin(w: &Wav, below: f32) -> (usize, f32) {
    let n = (w.rate * 0.004) as usize;
    let l: Vec<f32> = (0..w.ch[0].len() / n).map(|i| level(&w.ch, i * n, n)).collect();
    let top = l.iter().copied().fold(0.0, f32::max);
    let i = l.iter().position(|x| *x > top * 10f32.powf(-below / 20.0)).unwrap_or(0);
    (i * n, top)
}
struct Take {
    file: PathBuf,
    loud: f32,
    name: Option<i32>,
    wav: Wav,
    /// Measured key.
    key: f32,
    sure: f32,
}
/// The strongest tone near a key, for bars and drums, whose partials don't form one period.
fn peak_near(w: &Wav, from: usize, key: f32, range: f32) -> f32 {
    let len = ((w.rate * 1.2) as usize).min(w.ch[0].len() - from);
    let (p, df, _) = power(&w.ch, w.rate, from + len / 2, len);
    let (a, b) = ((hz(key - range) as f64 / df) as usize, (hz(key + range) as f64 / df) as usize + 1);
    let i = (a.max(1)..b.min(p.len() - 1)).max_by(|x, y| p[*x].total_cmp(&p[*y])).unwrap();
    let (l, m, r) = (p[i - 1].max(1e-30).ln(), p[i].max(1e-30).ln(), p[i + 1].max(1e-30).ln());
    key_of(((i as f64 + 0.5 * (l - r) / (l - 2.0 * m + r)) * df) as f32)
}
fn measure(w: &Wav, from: usize, name: Option<i32>) -> (f32, f32) {
    let a = (from + (w.rate * 0.15) as usize).min(w.ch[0].len() / 2);
    let b = (a + (w.rate * 0.6) as usize).min(w.ch[0].len());
    let loud = w.ch.iter().max_by(|x, y| x.iter().map(|v| v * v).sum::<f32>().total_cmp(&y.iter().map(|v| v * v).sum())).unwrap();
    let (lo, hi) = name.map_or((30.0, 3000.0), |k| (hz(k as f32 - 14.0).max(24.0), hz(k as f32 + 26.0).min(9000.0)));
    pitch(&loud[a..b], w.rate, lo, hi).map_or((0.0, 0.0), |p| (key_of(p.0), p.1))
}

/// One moment of a tone: harmonics by the power around them, noise by what lies between them.
fn frame(w: &Wav, at: usize, f: f32, cycles: f32, spread: f64) -> Frame {
    let len = ((cycles * w.rate / f) as usize).max((w.rate * 0.012) as usize);
    let (p, df, unit) = power(&w.ch, w.rate, at, len);
    let main = 2.0 * w.rate as f64 / len as f64;
    let f = f as f64;
    let n = ((16500.0f64.min(w.rate as f64 * 0.46) / f) as usize).min(110);
    let mut own = vec![false; p.len()];
    let half = |k: usize| (main + spread * k as f64 * f).min(f * 0.5);
    for k in 1..=n {
        let (c, h) = (k as f64 * f, half(k));
        for b in ((c - h) / df).max(0.0) as usize..=(((c + h) / df) as usize).min(p.len() - 1) {
            own[b] = true;
        }
    }
    // Noise: power per Hz, from the quiet bins of each band.
    let mut dens = [0.0f64; BANDS.len()];
    let mut lo = 40.0;
    for (d, hi) in dens.iter_mut().zip(BANDS) {
        let r = (lo / df) as usize..((hi as f64 / df) as usize).min(p.len() - 1);
        let mut free: Vec<f64> = r.clone().filter(|b| !own[*b]).map(|b| p[b]).collect();
        *d = if free.len() * 6 > r.len() && free.len() > 8 {
            free.sort_by(f64::total_cmp);
            free[free.len() / 2] / 0.69
        } else {
            let mut all: Vec<f64> = p[r].to_vec();
            all.sort_by(f64::total_cmp);
            all.get(all.len() / 12).copied().unwrap_or(0.0) / 0.087
        } / unit;
        lo = hi as f64;
    }
    let harm = (1..=n)
        .map(|k| {
            let (c, h) = (k as f64 * f, half(k));
            let (a, b) = ((c - h) / df, (c + h) / df);
            let bins = a.max(0.0).round() as usize..=(b.round() as usize).min(p.len() - 1);
            let count = bins.clone().count() as f64;
            let band = BANDS.iter().position(|b| (*b as f64) > c).unwrap_or(BANDS.len() - 1);
            db(bins.map(|b| p[b]).sum::<f64>() - dens[band] * unit * count)
        })
        .collect();
    let mut noise = [0.0; BANDS.len()];
    let mut lo = 0.0;
    for ((o, d), hi) in noise.iter_mut().zip(dens).zip(BANDS) {
        // Mean square of the band, in the same scale as A² of a sine.
        *o = db(d * 2.0 * (hi as f64 - lo) );
        lo = hi as f64;
    }
    Frame { harm, noise }
}
fn mean(l: &[Frame]) -> Frame {
    let n = l.iter().map(|f| f.harm.len()).max().unwrap_or(0);
    let avg = |g: &dyn Fn(&Frame) -> f32| db(l.iter().map(|f| 10f64.powf(g(f) as f64 / 10.0)).sum::<f64>() / l.len() as f64);
    let mut noise = [0.0; BANDS.len()];
    noise.iter_mut().enumerate().for_each(|(i, x)| *x = avg(&|f| f.noise[i]));
    Frame { harm: (0..n).map(|i| avg(&|f| f.harm.get(i).copied().unwrap_or(-200.0))).collect(), noise }
}
fn tone(t: &Take, r: &Recipe) -> Tone {
    let w = &t.wav;
    let (from, _) = begin(w, 34.0);
    let f = hz(t.key);
    let s = |x: f32| (x * w.rate) as usize;
    let onset: Vec<Frame> = (0..30).map(|i| frame(w, from + s(i as f32 * ONSET), f, 4.2, r.spread * 0.6)).collect();
    // Vibrato and players who drift apart belong to the engine, so they are averaged out.
    let k = if r.spread > 0.012 { 3i32 } else { 1 };
    let total = (w.ch[0].len() - from) as f32 / w.rate;
    let count = (((total - 0.6) / HOLD) as usize).clamp(4, 26);
    let raw: Vec<Frame> = (0..count).map(|i| frame(w, from + s(0.36 + i as f32 * HOLD), f, 9.0, r.spread)).collect();
    let hold: Vec<Frame> = (0..count as i32).map(|i| mean(&raw[(i - k).max(0) as usize..=((i + k) as usize).min(count - 1)])).collect();
    let all = mean(&hold);
    let top = all.harm.iter().copied().fold(-200.0, f32::max);
    let fit = |l: Vec<Frame>, keep: usize| -> Vec<Frame> {
        l.into_iter()
            .map(|mut f| {
                f.harm.iter_mut().for_each(|v| *v = (*v - top).clamp(FLOOR, 12.0));
                f.noise.iter_mut().for_each(|v| *v = (*v - top).clamp(FLOOR, 12.0));
                f.harm.resize(keep, FLOOR);
                f
            })
            .collect()
    };
    // Harmonics nobody will hear cost space and time.
    let keep = all.harm.iter().rposition(|v| v - top > -78.0).map_or(1, |i| i + 1);
    // Slow swells of the player don't belong to the sound: level them.
    let sum = |f: &Frame| db(f.harm.iter().map(|v| 10f64.powf(*v as f64 / 10.0)).sum());
    let whole = sum(&all);
    let hold = hold.into_iter().map(|mut f| {
        let d = whole - sum(&f);
        f.harm.iter_mut().for_each(|v| *v += d);
        f.noise.iter_mut().for_each(|v| *v += d);
        f
    }).collect();
    Tone { onset: fit(onset, keep), hold: fit(hold, keep) }
}

/// Left and right as what they share and, where wanted, half of what they don't.
fn sides(w: &Wav, wide: bool) -> Vec<Vec<f32>> {
    let e = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| (x * y) as f64).sum::<f64>();
    if w.ch.len() < 2 {
        return vec![w.ch[0].clone()];
    }
    let (a, b) = (&w.ch[0], &w.ch[1]);
    let mix = |s: f32| a.iter().zip(b).map(|(x, y)| (x + y * s) * 0.5).collect::<Vec<f32>>();
    if wide {
        return vec![mix(1.0), mix(-1.0)];
    }
    // Two microphones of one instrument are added only where they agree.
    let (aa, bb) = (e(a, a), e(b, b));
    vec![if e(a, b) > 0.6 * (aa * bb).sqrt() { mix(1.0) } else if aa > bb { a.clone() } else { b.clone() }]
}
/// How loud a stretch seems.
fn seems(x: &[f32], rate: f32, from: usize, to: usize) -> f32 {
    let len = ((0.15 * rate) as usize).min(to.saturating_sub(from)).max(256);
    let mut l: Vec<f64> = (from..=to.saturating_sub(len).max(from)).step_by(len).map(|a| {
        let (p, df, _) = power(&[x[a..(a + len).min(x.len())].to_vec()], rate, len / 2, len);
        p.iter().enumerate().map(|(i, p)| p * 0.5 * heard((i as f64 * df) as f32) as f64).sum()
    }).collect();
    l.sort_by(f64::total_cmp);
    (l[l.len() / 2] as f32).sqrt()
}
fn agree(u: &[f32], v: &[f32]) -> f64 {
    let e = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>() as f64;
    e(u, v) / (e(u, u) * e(v, v)).sqrt().max(1e-12)
}
/// The same from every fifth sample, for a first look.
fn rough(u: &[f32], v: &[f32]) -> f64 {
    let (mut ab, mut aa, mut bb) = (0.0f32, 0.0f32, 0.0f32);
    for i in (0..u.len()).step_by(5) {
        ab += u[i] * v[i];
        aa += u[i] * u[i];
        bb += v[i] * v[i];
    }
    (ab / (aa * bb).sqrt().max(1e-12)) as f64
}
/// Lifts the ground tone, most for the lowest strings.
fn deepen(x: &mut [f32], f: f32, rate: f32) {
    let k = |f: f32| 1.0 - (-std::f32::consts::TAU * f / rate).exp();
    let deep = k(f * 1.3);
    let (mut a, mut b) = (0.0, 0.0);
    let more = 3.6 * (90.0 / f).clamp(0.25, 2.0);
    for v in x {
        a += (*v - a) * deep;
        b += (a - b) * deep;
        *v += more * b;
    }
}
fn shot(t: &Take, r: &Recipe, secs: f32, rate: f32, held: bool) -> Shot<'static> {
    let parts = sides(&t.wav, r.wide);
    let mono = Wav { rate: t.wav.rate, ch: vec![parts[0].clone()] };
    let (from, _) = begin(&mono, 40.0);
    let from = from.saturating_sub((mono.rate * 0.003) as usize);
    let mut xs: Vec<Vec<f32>> = parts.iter().map(|c| {
        let mut x = resample(&c[from..(from + (mono.rate * (secs + 0.1)) as usize).min(c.len())], mono.rate, rate);
        // Rumble below the lowest tone.
        let c = 1.0 - (-std::f32::consts::TAU * 18.0 / rate).exp();
        let mut lp = 0.0;
        x.iter_mut().for_each(|v| { lp += (*v - lp) * c; *v -= lp });
        x.truncate((secs * rate) as usize);
        if recipe::STEADY.contains(&r.set) {
            let size = |x: &[f32]| { let d = wander(x, rate, hz(t.key)); let d = &d[75.min(d.len() / 2)..d.len() * 3 / 4]; let q = |i: usize| { let w = &d[i.saturating_sub(6)..(i + 7).min(d.len())]; d[i] - w.iter().sum::<f32>() / w.len() as f32 }; ((d.iter().map(|v| v * v).sum::<f32>() / d.len() as f32).sqrt() * 1.41, d.iter().fold(0.0f32, |a, v| a.max(v.abs())), ((0..d.len()).map(|i| q(i) * q(i)).sum::<f32>() / d.len() as f32).sqrt()) };
            let was = size(&x);
            let y = steady(&x, rate, hz(t.key));
            // Where the pitch can't be followed well, the recording stays as it was.
            if size(&y).0 < was.0 * 0.5 {
                x = y;
            }
            println!("     {} {:.1}: vibrato (size, most, quick) {was:.3?} half steps, now {:.3?}", r.set, t.key, size(&x));
        }
        if recipe::DEEP.contains(&r.set) {
            deepen(&mut x, hz(t.key), rate);
        }
        let ramp = (0.003 * rate) as usize;
        for i in 0..ramp.min(x.len()) {
            x[i] *= i as f32 / ramp as f32;
        }
        x
    }).collect();
    let win = (0.1 * rate) as usize;
    let rms = |x: &[f32], a: usize| (x[a..(a + win).min(x.len())].iter().map(|v| v * v).sum::<f32>() / win as f32).sqrt().max(1e-7);
    let peak = xs[0].iter().fold(0.0f32, |a, v| a.max(v.abs()));
    let mut z = xs[0].len();
    let mut melt = None;
    if held && z > (rate * 0.9) as usize {
        // Up to where the player stops.
        let l: Vec<f32> = (0..z / win).map(|i| rms(&xs[0], i * win)).collect();
        let mut s = l.clone();
        s.sort_by(f32::total_cmp);
        let mid = s[s.len() / 2];
        let stop = l.iter().rposition(|v| *v > mid * 0.6).unwrap() * win;
        z = stop.saturating_sub(win / 2).max((0.8 * rate) as usize).min(z);
        // Slow swells belong to the piece and not to the sound; everything quicker is the player.
        let l = &l[..(z / win).max(1)];
        let slow: Vec<f32> = (0..l.len()).map(|i| {
            let r = &l[i.saturating_sub(4)..(i + 5).min(l.len())];
            (r.iter().map(|v| v * v).sum::<f32>() / r.len() as f32).sqrt()
        }).collect();
        let to = |i: usize| (mid / slow[i.min(slow.len() - 1)]).clamp(0.45, 2.2);
        for x in &mut xs {
            x.truncate(z);
            for (i, v) in x.iter_mut().enumerate() {
                let p = (i as f32 / win as f32 - 0.5).max(0.0);
                let g = to(p as usize) + (to(p as usize + 1) - to(p as usize)) * p.fract();
                let k = ((i as f32 / rate - 0.15) / 0.35).clamp(0.0, 1.0);
                *v *= 1.0 + (g - 1.0) * k;
            }
        }
        // The best pair of places to go round between.
        let (f, xf) = (hz(t.key), (0.12 * rate) as usize);
        let x = &xs[0];
        let first = (0.45 * rate) as usize;
        let mut best = (-2.0f64, 0usize, 0usize);
        for back in 0..8 {
            let n = z - back * (0.06 * rate) as usize;
            let most = n.saturating_sub(first + xf) as f32 / rate;
            let least = (most * 0.55).min(0.9);
            let u = &x[n - xf..n];
            for p in (least * f) as usize..(most * f) as usize {
                let len = (p as f32 * rate / f).round() as usize;
                // A longer way round is worth a little.
                let c = rough(u, &x[n - xf - len..n - len]) + 0.03 * (len as f32 / rate) as f64;
                if c > best.0 {
                    best = (c, n, len);
                }
            }
        }
        let (_, n, len) = best;
        best.0 = -2.0;
        if len > 0 {
            for l in len.saturating_sub((rate / f * 0.5) as usize).max(1)..=len + (rate / f * 0.5) as usize {
                if l + xf < n {
                    let c = agree(&x[n - xf..n], &x[n - xf - l..n - l]);
                    if c > best.0 {
                        best = (c, n, l);
                    }
                }
            }
            println!("     {} {:.1}: goes round after {:.2} s of {:.2} ({:.3})", r.set, t.key, best.2 as f32 / rate, n as f32 / rate, best.0);
            xs.iter_mut().for_each(|x| x.truncate(n));
            melt = Some((best.2, xf, best.0, 0.0));
        }
    } else {
        // Cut where it has died away.
        while z > win * 2 && rms(&xs[0], z - win) < peak * 10f32.powf(-62.0 / 20.0) {
            z -= win / 2;
        }
        xs.iter_mut().for_each(|x| x.truncate(z));
        let x = &xs[0];
        let n = x.len();
        if r.turns && n > (rate * 1.2) as usize && rms(x, n - win) / peak > 10f32.powf(-50.0 / 20.0) {
            // The end goes round: a stretch made equally loud throughout, melted into what came before it.
            let f = hz(t.key);
            let a = n - (0.6 * rate) as usize - win;
            let fall = (20.0 * (rms(x, n - win) / rms(x, a)).log10() / ((n - win - a) as f32 / rate)).clamp(-40.0, -1.0);
            let xf = (0.2 * rate) as usize;
            let mut best = (-2.0f64, 0usize);
            // The longer the stretch, the less one hears that it comes again.
            let least = if secs > 2.5 { 0.8 } else { 0.35 };
            let periods = (least * f) as usize;
            for p in periods..periods + ((0.12 * f) as usize).max(3) {
                let len = (p as f32 * rate / f).round() as usize;
                for len in len.saturating_sub(2)..=len + 2 {
                    if len + xf + 10 <= n {
                        let c = agree(&x[n - xf..], &x[n - xf - len..n - len]);
                        if c > best.0 {
                            best = (c, len);
                        }
                    }
                }
            }
            if best.1 > 0 {
                melt = Some((best.1, xf, best.0, fall));
            }
        }
    }
    let n = xs[0].len();
    let (mut turn, mut fall) = (n, 0.0);
    if let Some((len, xf, c, down)) = melt {
        (turn, fall) = (n - len, down);
        let g = |i: i64| 10f32.powf(-fall * i as f32 / rate / 20.0);
        for x in &mut xs {
            let flat: Vec<f32> = (0..len).map(|i| x[turn + i] * g(i as i64)).collect();
            for i in 0..len {
                if i + xf < len {
                    x[turn + i] = flat[i];
                    continue;
                }
                let q = (i as i64 - (len - xf.min(len)) as i64).max(0) as f32 / xf as f32;
                let q = 0.5 - 0.5 * (q * std::f32::consts::PI).cos();
                // Power is kept whether the two agree or not.
                let c = c.clamp(0.0, 1.0) as f32;
                let norm = ((1.0 - q) * (1.0 - q) + q * q + 2.0 * q * (1.0 - q) * c).sqrt();
                let before = x[turn + i - len] * g(i as i64 - len as i64);
                x[turn + i] = (flat[i] * (1.0 - q) + before * q) / norm;
            }
        }
    } else {
        let f = ((0.08 * rate) as usize).min(n);
        for x in &mut xs {
            for i in 0..f {
                x[n - 1 - i] *= i as f32 / f as f32;
            }
        }
    }
    let g = 0.9 / xs.iter().flatten().fold(1e-6f32, |a, v| a.max(v.abs()));
    xs.iter_mut().flatten().for_each(|v| *v *= g);
    let s = |x: f32| (x * rate) as usize;
    let level = if held { seems(&xs[0], rate, s(0.3).min(n / 3), n) } else { seems(&xs[0], rate, 0, s(0.3).min(n)) };
    Shot { rate: rate as u32, len: n as u32, turn: turn as u32, fall, level, data: pack(&xs[0]).into(), side: xs.get(1).map_or(vec![], |y| pack(y)).into() }
}

fn list(dir: &Path, o: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() { list(&p, o) } else if p.extension().is_some_and(|x| x == "wav" || x == "flac") { o.push(p) }
    }
}
fn build(r: &Recipe, root: &Path) -> Vec<Entry<'static>> {
    let mut files = vec![];
    list(&root.join(r.dir), &mut files);
    files.sort();
    let mut takes: Vec<Take> = files
        .into_iter()
        .filter_map(|f| {
            let name = f.file_name()?.to_str()?.to_string();
            if recipe::SKIP.iter().any(|s| s.0 == r.set && name.contains(s.1)) {
                return None;
            }
            let loud = r.layers.iter().find(|l| name.contains(l.0))?.1;
            let wav = mixed(&f, r).or_else(|| { println!("! can't read {name}"); None })?;
            Some(Take { file: f, loud, name: named(&name), wav, key: 0.0, sure: 0.0 })
        })
        .collect();
    if let Make::Kit { keys, .. } = r.make {
        takes.iter_mut().for_each(|t| t.key = keys);
    } else if let Some(up) = r.peak {
        for t in &mut takes {
            let f = t.file.file_name().unwrap().to_str().unwrap();
            let drum = f.strip_prefix("Timpani").map(|x| [42.0, 46.5, 49.3, 52.2, 54.3][(x.as_bytes()[0] - b'1') as usize]);
            let n = drum.unwrap_or_else(|| (t.name.unwrap() + 12) as f32);
            t.key = peak_near(&t.wav, begin(&t.wav, 34.0).0 + (t.wav.rate * 0.03) as usize, n + up, 1.3) - up;
            println!("   {f}: {n} is {:.2}", t.key);
        }
    } else {
        for t in &mut takes {
            (t.key, t.sure) = measure(&t.wav, begin(&t.wav, 34.0).0, t.name);
        }
        // The names in one folder may be an octave off, but all in the same way.
        let mut votes = std::collections::BTreeMap::<i32, usize>::new();
        for t in takes.iter().filter(|t| t.sure > 0.6) {
            if let Some(n) = t.name {
                *votes.entry((t.key - n as f32).round() as i32).or_default() += 1;
            }
        }
        let off = r.octave.or(votes.iter().filter(|v| v.0 % 12 == 0).max_by_key(|v| v.1).map(|v| *v.0)).unwrap_or(0);
        println!("{:<16} {} takes, names {off:+} ({votes:?})", r.set, takes.len());
        for t in &mut takes {
            let Some(n) = t.name.map(|n| (n + off) as f32) else {
                println!("   {:?}: key {:.2} ({:.2})", t.file.file_name().unwrap(), t.key, t.sure);
                continue;
            };
            // The player took another note than the label says.
            if (t.key - n).abs() > 0.7 && !((t.key - n).abs() < 1.3 && t.sure > 0.98) {
                // Look again, close to where it should be.
                let a = begin(&t.wav, 34.0).0 + (t.wav.rate * 0.1) as usize;
                let z = (a + (t.wav.rate * 0.6) as usize).min(t.wav.ch[0].len());
                let near = pitch(&t.wav.ch[0][a.min(z)..z], t.wav.rate, hz(n - 0.9), hz(n + 0.9)).map(|p| key_of(p.0)).filter(|k| (k - n).abs() < 0.7);
                println!("   {:?}: heard {:.2} ({:.2}), name says {n}, taken as {:.2}", t.file.file_name().unwrap(), t.key, t.sure, near.unwrap_or(n));
                t.key = near.unwrap_or(n);
            }
        }
    }
    takes.retain(|t| t.wav.ch[0].len() as f32 > t.wav.rate * 0.05);
    let mut o: Vec<Entry<'static>> = takes
        .iter()
        .map(|t| Entry {
            set: r.set.into(),
            key: t.key,
            loud: t.loud,
            body: match r.make {
                Make::Tone => Body::Tone(tone(t, r)),
                Make::Shot { secs, rate } => {
                    // Low strings ring longer than high ones.
                    let k = (1.0 - (t.key - 60.0) / 60.0).clamp(0.45, 1.35);
                    Body::Shot(shot(t, r, secs * k, rate, false))
                }
                Make::Kit { secs, rate, .. } => Body::Shot(shot(t, r, secs, rate, false)),
                Make::Held { secs, rate } => Body::Shot(shot(t, r, secs, rate, true)),
            },
        })
        .collect();
    o.sort_by(|a, b| a.key.total_cmp(&b.key).then(a.loud.total_cmp(&b.loud)));
    // Every so many keys is enough.
    if r.every > 0.0 {
        let mut last = f32::MIN;
        o.retain(|e| {
            let fresh = e.key - last >= r.every - 0.3;
            if fresh { last = e.key }
            fresh || e.key - last < 0.6
        });
    }
    o
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (root, out) = (PathBuf::from(&a[1]), PathBuf::from(&a[2]));
    let only = a.get(3).cloned().unwrap_or_default();
    let list: Vec<Recipe> = recipes().into_iter().filter(|r| only.is_empty() || only.split(',').any(|o| o.strip_suffix('*').map_or(r.set == o, |o| r.set.starts_with(o)))).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done = std::sync::Mutex::new(vec![]);
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let Some(r) = list.get(i) else { break };
                let e = build(r, &root);
                done.lock().unwrap().push((i, e));
            });
        }
    });
    let mut done = done.into_inner().unwrap();
    done.sort_by_key(|d| d.0);
    let mut sizes = vec![];
    for (i, e) in &done {
        let secs: f32 = e.iter().map(|e| if let Body::Shot(s) = &e.body { s.len as f32 / s.rate as f32 } else { 0.0 }).sum();
        sizes.push(format!("{} {}×, {} KB{}", list[*i].set, e.len(), write(e).len() / 1024, if secs > 0.0 { format!(", {secs:.0} s") } else { String::new() }));
    }
    println!("{}", sizes.join("\n"));
    let mut all: Vec<Entry> = done.into_iter().flat_map(|d| d.1).collect();
    // Only some sets, separated by commas: the others stay as they are in the bank that is there.
    let old = if only.is_empty() { vec![] } else { std::fs::read(&out).unwrap_or_default() };
    if let Some(l) = read(&old) {
        let fresh: std::collections::HashSet<String> = all.iter().map(|e| e.set.to_string()).collect();
        all.extend(l.into_iter().filter(|e| !fresh.contains(&*e.set)));
    }
    let b = write(&all);
    assert!(read(&b).is_some_and(|l| l.len() == all.len()));
    println!("{} entries, {:.2} MB", all.len(), b.len() as f32 / 1e6);
    std::fs::write(out, b).unwrap();
}
