//! A recording that plays along with the score: reading the file, keeping the two together, and
//! playing it slower or faster at the same pitch.

use std::path::Path;
use std::sync::Arc;

/// Stereo sound at the rate of the sound card.
pub struct Track {
    pub samples: Vec<[i16; 2]>,
    pub rate: f32,
}
impl Track {
    pub fn secs(&self) -> f64 {
        self.samples.len() as f64 / self.rate as f64
    }
}

/// Read WAV, MP3, M4A, OGG or FLAC.
pub fn read(path: &Path, rate: f32) -> Result<Track, String> {
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::errors::Error;
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hint = symphonia::core::probe::Hint::new();
    if let Some(x) = path.extension().and_then(|x| x.to_str()) {
        hint.with_extension(x);
    }
    let src = symphonia::core::io::MediaSourceStream::new(Box::new(file), Default::default());
    let unknown = |_| "this kind of sound file can't be read. WAV, MP3, M4A, OGG and FLAC can.".to_string();
    let mut form = symphonia::default::get_probe().format(&hint, src, &Default::default(), &Default::default()).map_err(unknown)?.format;
    let t = form.default_track().ok_or("there is no sound in it")?;
    let id = t.id;
    let mut dec = symphonia::default::get_codecs().make(&t.codec_params, &Default::default()).map_err(unknown)?;
    let mut from = t.codec_params.sample_rate.unwrap_or(44100) as f32;
    let mut raw: Vec<[i16; 2]> = vec![];
    // Ends with an error at the end of the file; what was read until then is the recording.
    while let Ok(p) = form.next_packet() {
        if p.track_id() != id {
            continue;
        }
        match dec.decode(&p) {
            Ok(a) => {
                let (spec, n) = (*a.spec(), a.spec().channels.count().max(1));
                from = spec.rate as f32;
                let mut b = SampleBuffer::<i16>::new(a.capacity() as u64, spec);
                b.copy_interleaved_ref(a);
                raw.extend(b.samples().chunks_exact(n).map(|c| [c[0], c[1.min(n - 1)]]));
            }
            Err(Error::DecodeError(_)) => {}
            Err(_) => break,
        }
    }
    if raw.is_empty() {
        return Err("there is no sound in it".into());
    }
    if (from - rate).abs() > 0.5 {
        let k = from as f64 / rate as f64;
        let n = (raw.len() as f64 / k) as usize;
        raw = (0..n)
            .map(|i| {
                let x = i as f64 * k;
                let (a, f) = (x as usize, x.fract() as f32);
                let b = (a + 1).min(raw.len() - 1);
                [0, 1].map(|c| (raw[a][c] as f32 * (1.0 - f) + raw[b][c] as f32 * f) as i16)
            })
            .collect();
    }
    Ok(Track { samples: raw, rate })
}

/// Which second of the recording belongs to which second of the score.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Sync(Vec<(f64, f64)>);
impl Sync {
    /// Pairs (score, recording). What doesn't go forward in both is left out.
    pub fn new(mut p: Vec<(f64, f64)>) -> Sync {
        p.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut out: Vec<(f64, f64)> = vec![];
        for x in p {
            if out.last().is_none_or(|l| x.0 > l.0 + 0.01 && x.1 > l.1 + 0.01) {
                out.push(x);
            }
        }
        Sync(out)
    }
    /// The two points around `v` and how much `b` grows for each `a`.
    fn piece(&self, v: f64, a: fn(&(f64, f64)) -> f64, b: fn(&(f64, f64)) -> f64) -> (f64, f64, f64) {
        let p = &self.0;
        match p.len() {
            0 => (0.0, 0.0, 1.0),
            1 => (a(&p[0]), b(&p[0]), 1.0),
            n => {
                let i = p.partition_point(|x| a(x) <= v).clamp(1, n - 1);
                (a(&p[i - 1]), b(&p[i - 1]), (b(&p[i]) - b(&p[i - 1])) / (a(&p[i]) - a(&p[i - 1])))
            }
        }
    }
    pub fn recording(&self, score: f64) -> f64 {
        let (a, b, k) = self.piece(score, |x| x.0, |x| x.1);
        b + (score - a) * k
    }
    pub fn score(&self, recording: f64) -> f64 {
        let (a, b, k) = self.piece(recording, |x| x.1, |x| x.0);
        b + (recording - a) * k
    }
    /// Seconds of score that go by in a second of the recording.
    pub fn pace(&self, score: f64) -> f64 {
        1.0 / self.piece(score, |x| x.0, |x| x.1).2
    }
}

/// Plays short overlapping pieces, each chosen to continue the wave of the one before. At full
/// speed the pieces join up to the recording itself.
pub struct Stretch {
    hop: usize,
    /// Where the piece fading out and the one fading in began.
    old: i64,
    new: i64,
    i: usize,
}
impl Stretch {
    pub fn new(rate: f32) -> Stretch {
        Stretch { hop: (rate * 0.03) as usize, old: i64::MIN / 2, new: i64::MIN / 2, i: usize::MAX }
    }
    pub fn restart(&mut self) {
        *self = Stretch { hop: self.hop, old: i64::MIN / 2, new: i64::MIN / 2, i: usize::MAX };
    }
    /// The next sample, when the recording should be at sample `want` by now.
    pub fn next(&mut self, t: &Track, want: f64) -> [f32; 2] {
        let get = |i: i64| usize::try_from(i).ok().and_then(|i| t.samples.get(i)).copied().unwrap_or([0; 2]);
        if self.i >= self.hop {
            self.i = 0;
            self.old = self.new;
            let (want, go) = (want as i64, self.old + self.hop as i64);
            let reach = self.hop as i64 / 2;
            self.new = if (want - go).abs() < 3 {
                go
            } else if (want - go).abs() > 8 * self.hop as i64 {
                want
            } else {
                // Look for the place that looks most like what would have come next.
                let mono = |i: i64| get(i).iter().map(|v| *v as f32).sum::<f32>() / 65536.0;
                let next: Vec<f32> = (0..self.hop as i64).step_by(6).map(|i| mono(go + i)).collect();
                let fit = |d: i64| {
                    let (mut same, mut all) = (0.0, 1e-3);
                    for (k, x) in next.iter().enumerate() {
                        let y = mono(want + d + k as i64 * 6);
                        same += x * y;
                        all += y * y;
                    }
                    same / f32::sqrt(all)
                };
                let near = (-reach..=reach).step_by(8).map(|d| (fit(d), d)).max_by(|a, b| a.0.total_cmp(&b.0)).map_or(0, |x| x.1);
                want + (near - 7..=near + 7).map(|d| (fit(d), d)).max_by(|a, b| a.0.total_cmp(&b.0)).map_or(0, |x| x.1)
            };
        }
        let k = 0.5 - 0.5 * (self.i as f32 / self.hop as f32 * std::f32::consts::PI).cos();
        let (a, b) = (get(self.old + self.hop as i64 + self.i as i64), get(self.new + self.i as i64));
        self.i += 1;
        [0, 1].map(|c| (a[c] as f32 * (1.0 - k) + b[c] as f32 * k) / 32768.0)
    }
}

/// The recording as the sound engine uses it.
#[derive(Clone)]
pub struct Backing {
    pub track: Arc<Track>,
    pub sync: Sync,
    pub gain: f32,
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tone(rate: f32) -> Track {
        Track { samples: (0..rate as usize * 3).map(|i| [((i as f32 / rate * 440.0 * std::f32::consts::TAU).sin() * 16000.0) as i16; 2]).collect(), rate }
    }
    fn crossings(x: &[f32]) -> usize {
        x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count()
    }
    #[test]
    fn slow_playing_keeps_the_pitch() {
        let t = tone(48000.0);
        for speed in [0.5, 0.75, 1.0, 1.3] {
            let mut s = Stretch::new(t.rate);
            let out: Vec<f32> = (0..72000).map(|i| s.next(&t, i as f64 * speed)[0]).skip(6000).take(48000).collect();
            let n = crossings(&out) as i32;
            assert!((n - 440).abs() <= 3, "{speed}: {n}");
            assert!(out.iter().fold(0.0f32, |a, b| a.max(b.abs())) < 0.55);
        }
    }
    #[test]
    fn full_speed_is_the_recording_itself() {
        let t = tone(48000.0);
        let mut s = Stretch::new(t.rate);
        for i in 0..20000 {
            let x = s.next(&t, i as f64)[0];
            if i > 3000 {
                assert!((x - t.samples[i][0] as f32 / 32768.0).abs() < 0.001);
            }
        }
    }
    #[test]
    fn score_and_recording_find_each_other() {
        let s = Sync::new(vec![(4.0, 7.0), (0.0, 2.0), (8.0, 11.0), (6.0, 6.5)]);
        for v in [-1.0, 0.0, 3.0, 5.0, 12.0] {
            assert!((s.score(s.recording(v)) - v).abs() < 1e-9);
        }
        assert_eq!((s.recording(4.0), s.recording(6.0)), (7.0, 9.0));
        assert!((s.pace(2.0) - 0.8).abs() < 1e-9);
        assert_eq!(Sync::default().recording(3.0), 3.0);
    }
    #[test]
    fn a_wav_file_is_read() {
        let p = std::env::temp_dir().join(format!("villawolf-backing-{}.wav", std::process::id()));
        std::fs::write(&p, crate::sound::wav(Default::default(), vec![], 0.8, None::<crate::lobo::room::Room>)).unwrap();
        let t = read(&p, 48000.0);
        let _ = std::fs::remove_file(&p);
        assert!((t.unwrap().secs() - 2.0).abs() < 0.05);
    }
}
