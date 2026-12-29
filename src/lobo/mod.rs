//! Lobo Sounds: VillaWolf's own orchestra. It plays what the notation asks for: articulations,
//! mutes, bowings, slurs, swells. See docs/ARCHITECTURE.md.

pub mod bank;
pub mod book;
pub mod amp;
pub mod breath;
pub mod forms;
pub mod read;
pub mod room;
pub mod string;
pub mod voice;

#[cfg(test)]
mod tests {
    use super::book::Book;
    use super::read::*;
    use super::voice::Voice;
    use crate::perform::{perform_as, Hit};
    use crate::sample::{put_bars, sample};
    use crate::model::*;
    use crate::sound::{Channel, Engine, Msg};
    use std::sync::Arc;

    pub const ALL: [Inst; 53] = {
        use Inst::*;
        [Piano, Violin, Viola, Cello, Contrabass, Violins, Violas, Cellos, Contrabasses, Flute, Piccolo, Oboe, CorAnglais, Clarinet, BassClarinet, Bassoon, Contrabassoon, SopranoSax, AltoSax, TenorSax, BaritoneSax, Recorder, Horn, Trumpet, Flugelhorn, Trombone, Euphonium, Tuba, Singer, Choir, Organ, Accordion, Bagpipe, Synth, ElectricPiano, Harpsichord, Celesta, Glockenspiel, Vibraphone, Marimba, Xylophone, TubularBells, Harp, Timpani, NylonGuitar, SteelGuitar, ElectricGuitar, ElectricBass, Ukulele, Banjo, Mandolin, Drums, Piano]
    };
    /// Lowest and highest key it is asked for here.
    fn range(i: Inst) -> (u8, u8) {
        use Inst::*;
        match i {
            Violin | Violins => (55, 96),
            Viola | Violas => (48, 84),
            Cello | Cellos | Bassoon => (36, 72),
            Contrabass | Contrabasses | ElectricBass | Contrabassoon | Tuba => (28, 58),
            Flute | Oboe => (60, 93),
            Piccolo | Glockenspiel => (76, 103),
            CorAnglais | AltoSax | Horn => (52, 77),
            Clarinet | Trumpet | Flugelhorn | SopranoSax | Mandolin => (56, 84),
            BassClarinet | BaritoneSax | Trombone | Euphonium | Timpani => (40, 65),
            TenorSax => (45, 76),
            Recorder => (67, 96),
            Singer | Choir | TubularBells | Vibraphone | Ukulele => (60, 79),
            NylonGuitar | SteelGuitar | ElectricGuitar | Banjo => (40, 76),
            Xylophone | Celesta => (67, 100),
            _ => (40, 84),
        }
    }
    fn hit(inst: Inst, key: u8, vel: f32, dur: f64) -> Hit {
        Hit { dur, key, vel, manner: Manner { inst, vib: 1.0, ..Default::default() }, ..Default::default() }
    }
    #[test]
    fn a_ghost_note_is_a_short_knock_with_no_ring() {
        for i in [Inst::NylonGuitar, Inst::SteelGuitar, Inst::ElectricGuitar, Inst::ElectricBass] {
            let k = if i == Inst::ElectricBass { 33 } else { 52 };
            let as_tone = |tone| alone(&Hit { tone, ..hit(i, k, 0.65, 1.0) }, 0.6, 48000.0);
            let (dead, plain) = (as_tone(crate::strings::Tone::Dead), as_tone(crate::strings::Tone::Plain));
            let (knock, ring) = (rms(&dead[..2400]), rms(&dead[9600..14400]));
            assert!(knock > 0.15 * rms(&plain[..2400]), "{i:?} is heard: {knock}");
            assert!(ring < 0.05 * knock, "{i:?} doesn't ring: {ring} after {knock}");
            assert!(ring < 0.1 * rms(&plain[9600..14400]), "{i:?}");
        }
    }
    /// One note alone, without a room.
    fn alone(h: &Hit, secs: f32, rate: f32) -> Vec<f32> {
        let book = Book::whole(std::slice::from_ref(h));
        let mut v = Voice::new(h, &book, rate, 5, None).expect("a voice");
        let mut o = vec![0.0; (secs * rate) as usize / 64 * 64];
        for b in o.chunks_mut(64) {
            if !v.render(b, &mut [0.0; 64], rate) {
                break;
            }
        }
        o
    }
    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }
    fn hz(key: f64) -> f64 {
        440.0 * 2f64.powf((key - 69.0) / 12.0)
    }
    /// How strong a frequency is.
    fn bin(x: &[f32], f: f64, rate: f64) -> f64 {
        let (n, w) = (x.len() as f64, std::f64::consts::TAU);
        let (a, b) = x.iter().enumerate().fold((0.0, 0.0), |(a, b), (i, v)| {
            let v = *v as f64 * (0.5 - 0.5 * (w * i as f64 / n).cos());
            let (s, c) = (w * f * i as f64 / rate).sin_cos();
            (a + v * c, b + v * s)
        });
        (a * a + b * b).sqrt()
    }
    /// How far the strongest of the first three harmonics is from where it should be, in half steps.
    fn off(x: &[f32], key: f64, rate: f64) -> f64 {
        let n = (1..=3).map(|n| (n, bin(x, hz(key) * n as f64, rate))).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0 as f64;
        let near = |d: f64| bin(x, hz(key + d) * n, rate);
        (-12..=12).map(|i| i as f64 * 0.05).max_by(|a, b| near(*a).total_cmp(&near(*b))).unwrap()
    }
    #[test]
    fn every_instrument_sounds_in_tune_and_at_its_loudness() {
        for i in ALL.into_iter().filter(|i| *i != Inst::Drums) {
            let (lo, hi) = range(i);
            for k in [lo + 2, hi - 3] {
                let mut h = hit(i, k, 0.63, 1.5);
                h.manner.vib = 0.0;
                let x = alone(&h, 0.8, 24000.0);
                let d = off(&x[4800..16800], k as f64, 24000.0);
                assert!(d.abs() < 0.13, "{i:?} {k} is {d:+.2} half steps out");
                let db = 20.0 * rms(&x[..12000]).log10();
                assert!((-45.0..-18.0).contains(&db), "{i:?} {k}: {db:.0} dB");
            }
        }
    }
    #[test]
    fn louder_marks_are_louder_and_brighter() {
        for i in [Inst::Violin, Inst::Cellos, Inst::Flute, Inst::Horn, Inst::Trumpet, Inst::Piano] {
            let k = (range(i).0 + range(i).1) / 2;
            let l: Vec<(f32, f64)> = [0.27, 0.51, 0.76, 0.95]
                .iter()
                .map(|v| {
                    let x = alone(&hit(i, k, *v, 1.0), 0.6, 32000.0);
                    // The part above the third harmonic. Single harmonics of a section swell and fade by chance.
                    let mut cut = [0; 2].map(|_| super::room::Biquad::high(hz(k as f64) as f32 * 3.5, 0.7, 32000.0));
                    let top: Vec<f32> = x.iter().map(|x| cut.iter_mut().fold(*x, |x, c| c.run(x))).collect();
                    (rms(&x), (rms(&top) / rms(&x)) as f64)
                })
                .collect();
            println!("{i:?} {k} {l:.3?}");
            assert!(l.windows(2).all(|w| w[1].0 > w[0].0 * 1.3), "{i:?} {l:?}");
            assert!(l[3].1 > l[0].1, "{i:?} {l:?}");
        }
    }
    /// Seconds from a tenth to nine tenths of the held loudness, and seconds to a tenth after the end.
    fn shape(x: &[f32], rate: f32, end: f32, period: f32) -> (f32, f32) {
        let hop = (rate * 0.002) as usize;
        let win = ((rate * period * 2.0) as usize).max(hop * 2);
        let e: Vec<f32> = (0..(x.len() - win) / hop).map(|i| rms(&x[i * hop..i * hop + win])).collect();
        let at = |s: f32| (s / 0.002) as usize;
        let held = { let mut l = e[at(0.3)..at(end - 0.1)].to_vec(); l.sort_by(f32::total_cmp); l[l.len() / 2] };
        let ten = e.iter().position(|v| *v > held * 0.1).unwrap();
        let ninety = e.iter().position(|v| *v > held * 0.9).unwrap();
        let last = e[at(end - 0.05)];
        let gone = e[at(end)..].iter().position(|v| *v < last * 0.1).unwrap_or(9999);
        ((ninety - ten) as f32 * 0.002, gone as f32 * 0.002)
    }
    /// A short note: seconds until it is at its strongest, how long it stays within 10 and 20 dB of that, and
    /// how much stronger than a long one it is, in dB.
    fn punch(i: Inst, k: u8, dur: f64) -> (f32, f32, f32, f32) {
        let mut h = hit(i, k, 0.63, dur);
        let env = |x: &[f32]| -> Vec<f32> { let w = (32.0 * 1000.0 / hz(k as f64) as f32).max(320.0) as usize; x.windows(w).step_by(64).map(rms).collect() };
        let long = { h.dur = 1.2; let mut e = env(&alone(&h, 1.3, 32000.0))[150..550].to_vec(); e.sort_by(f32::total_cmp); e[200] };
        (h.dur, h.manner.way) = (dur, Way::Short);
        let e = env(&alone(&h, 3.0, 32000.0));
        let (at, top) = e.iter().enumerate().fold((0, 0.0), |a, (i, v)| if *v > a.1 { (i, *v) } else { a });
        let far = |db: f32| e.iter().rposition(|v| *v > top * 10f32.powf(-db / 20.0)).unwrap() as f32 * 0.002;
        (at as f32 * 0.002, far(10.0), far(20.0), 20.0 * (top / long).log10())
    }
    #[test]
    #[ignore]
    fn staccato_now() {
        for i in ALL_HELD {
            let r = range(i);
            let l: Vec<String> = [0.12, 0.25, 0.5].iter().flat_map(|d| [r.0 + (r.1 - r.0) / 4, (r.0 + r.1) / 2].map(|k| { let p = punch(i, k, *d); format!("{:3.0}/{:3.0}/{:3.0}/{:+.0}", p.0 * 1e3, p.1 * 1e3, p.2 * 1e3, p.3) })).collect();
            println!("short {:<14} {}", format!("{i:?}"), l.join("  "));
        }
    }
    /// Dots are short and hit at once, whatever the recording was like.
    #[test]
    fn staccato_is_short_and_punchy() {
        for i in ALL_HELD.into_iter().filter(|i| i.sustains()) {
            let r = range(i);
            for k in [r.0 + (r.1 - r.0) / 4, (r.0 + r.1) / 2] {
                let (quick, long) = (punch(i, k, 0.12), punch(i, k, 0.5));
                assert!(quick.0 < 0.045 && long.0 < 0.045, "{i:?} {k} is late: {quick:?} {long:?}");
                assert!(quick.1 < 0.13 && long.1 < 0.2, "{i:?} {k} is long: {quick:?} {long:?}");
                assert!(quick.1 < long.1 && long.3 > 1.0, "{i:?} {k} has no punch: {quick:?} {long:?}");
            }
        }
    }
    const ALL_HELD: [Inst; 34] = [Inst::Violin, Inst::Viola, Inst::Cello, Inst::Contrabass, Inst::Violins, Inst::Violas, Inst::Cellos, Inst::Contrabasses, Inst::Flute, Inst::Piccolo, Inst::Recorder, Inst::Oboe, Inst::CorAnglais, Inst::Clarinet, Inst::BassClarinet, Inst::Bassoon, Inst::Contrabassoon, Inst::SopranoSax, Inst::AltoSax, Inst::TenorSax, Inst::BaritoneSax, Inst::Horn, Inst::Trumpet, Inst::Flugelhorn, Inst::Trombone, Inst::Euphonium, Inst::Tuba, Inst::Singer, Inst::Choir, Inst::Organ, Inst::Accordion, Inst::Bagpipe, Inst::Piano, Inst::NylonGuitar];
    /// Harmonics over time, in dB: one line for every harmonic, a value every 50 ms.
    fn harmonics(x: &[f32], key: u8, rate: f32, most: usize) -> Vec<Vec<f32>> {
        let n = (rate * 0.05) as usize;
        (1..=most).map(|h| x.windows(n * 2).step_by(n).map(|w| {
            let f = hz(key as f64) * h as f64;
            // The vibrato moves it a little, so its neighbours count too.
            (-2..=2).map(|d| bin(w, f + d as f64 * 8.0, rate as f64)).fold(1e-9, f64::max).log10() as f32 * 20.0
        }).collect()).collect()
    }
    #[test]
    fn colours_move() {
        for (i, k) in [(Inst::Violin, 62), (Inst::Violin, 74), (Inst::Viola, 57), (Inst::Cello, 45), (Inst::Cello, 57)] {
            let h = harmonics(&alone(&hit(i, k, 0.63, 2.6), 2.5, 32000.0), k, 32000.0, 10);
            let l: Vec<String> = h.iter().map(|v| { let v = &v[12..v.len() - 6]; let m = v.iter().sum::<f32>() / v.len() as f32; format!("{:.1}", (v.iter().map(|x| (x - m) * (x - m)).sum::<f32>() / v.len() as f32).sqrt()) }).collect();
            println!("{i:?} {k}: swing of the harmonics in dB {}", l.join(" "));
        }
        for i in [Inst::Piano, Inst::NylonGuitar, Inst::SteelGuitar, Inst::ElectricGuitar] {
            for k in [48, 60] {
                let h = harmonics(&alone(&hit(i, k, 0.63, 7.0), 7.0, 32000.0), k, 32000.0, 12);
                // The straight line that fits best from 0.1 to 3.6 s, or as long as it sounds: strings beat against each other,
                // so two moments say little.
                let fall = |a: usize, z: usize| {
                    let sounds = (2..72).take_while(|t| h[0][*t] > -60.0).count();
                    let l: Vec<f32> = (2..2 + sounds).map(|t| h[a..z].iter().map(|v| v[t]).sum::<f32>() / (z - a) as f32).collect();
                    let (mid, mean) = ((sounds - 1) as f32 / 2.0, l.iter().sum::<f32>() / sounds as f32);
                    let (up, down) = l.iter().enumerate().fold((0.0, 0.0), |s, (t, v)| (s.0 + (t as f32 - mid) * (v - mean), s.1 + (t as f32 - mid).powi(2)));
                    up / down / 0.05
                };
                let (low, high) = (fall(0, 3), fall(6, 12));
                println!("{i:?} {k}: dB a second, harmonics 1-3 {low:.1}, 7-12 {high:.1}");
                assert!(low < 0.0 && high < low * 1.15, "{i:?} {k}: high harmonics die away sooner");
            }
        }
    }
    /// How notes begin and end, next to published measurements.
    #[test]
    fn envelopes() {
        let of = |i: Inst| {
            let k = (range(i).0 + range(i).1) / 2;
            let s = shape(&alone(&hit(i, k, 0.63, 1.2), 2.4, 32000.0), 32000.0, 1.2, 1.0 / hz(k as f64) as f32);
            println!("{i:?} {s:?}");
            s
        };
        for i in [Inst::Violin, Inst::Viola, Inst::Cello] {
            assert!((0.09..0.2).contains(&of(i).0), "{i:?}");
        }
        for i in [Inst::Flute, Inst::Clarinet] {
            let s = of(i);
            assert!((0.08..0.12).contains(&s.0) && (0.14..0.24).contains(&s.1), "{i:?}");
        }
        for i in [Inst::Oboe, Inst::Bassoon] {
            assert!((0.01..0.03).contains(&of(i).0), "{i:?}");
        }
        let trumpet = of(Inst::Trumpet).0;
        assert!(trumpet < 0.02 && of(Inst::Trombone).0 > 3.0 * trumpet);
        for i in [Inst::Piano, Inst::NylonGuitar, Inst::SteelGuitar, Inst::ElectricGuitar] {
            assert!(of(i).0 < 0.02, "{i:?}");
        }
    }
    /// String players begin a vibrato slowly, get faster and calm down again.
    #[test]
    fn vibrato_goes_slow_fast_slow() {
        let rate = 32000.0;
        for (i, key) in [(Inst::Violin, 74), (Inst::Violin, 81), (Inst::Viola, 65), (Inst::Cello, 57)] {
            let mut h = hit(i, key, 0.63, 3.0);
            h.manner.vib = 1.8;
            let x = alone(&h, 3.0, rate);
            // The ground tone alone, and how high it is from wave to wave.
            let mut cut = [0; 4].map(|_| super::room::Biquad::low(hz(key as f64) as f32 * 1.1, 0.7, rate));
            let y: Vec<f32> = x.iter().map(|x| cut.iter_mut().fold(*x, |x, c| c.run(x))).collect();
            let cross: Vec<f32> = (1..y.len()).filter(|i| y[i - 1] < 0.0 && y[*i] >= 0.0).map(|i| i as f32 - y[i] / (y[i] - y[i - 1])).collect();
            let m = (hz(key as f64) * 0.02) as usize;
            let high: Vec<(f32, f32)> = (0..cross.len() - m).map(|i| ((cross[i] + cross[i + m]) * 0.5 / rate, rate * m as f32 / (cross[i + m] - cross[i]))).collect();
            let high: Vec<(f32, f32)> = (0..high.len()).map(|i| { let w = &high[i.saturating_sub(m)..(i + m).min(high.len())]; (high[i].0, w.iter().map(|h| h.1).sum::<f32>() / w.len() as f32) }).collect();
            let (mut ups, mut down) = (vec![], false);
            for i in 0..high.len() {
                let near = &high[i.saturating_sub(16 * m)..(i + 16 * m).min(high.len())];
                let mid = near.iter().map(|h| h.1).sum::<f32>() / near.len() as f32;
                // A quarter of a usual swing: smaller ones are not the hand.
                let least = mid * 0.0025;
                if high[i].1 < mid - least {
                    down = true;
                } else if high[i].1 > mid + least && down {
                    down = false;
                    ups.push(high[i].0);
                }
            }
            let speeds: Vec<(f32, f32)> = ups.windows(2).map(|w| (w[0], 1.0 / (w[1] - w[0]))).collect();
            println!("{i:?} {key} {speeds:.2?}");
            let of = |a: f32, z: f32| { let l: Vec<f32> = speeds.iter().filter(|s| (a..z).contains(&s.0)).map(|s| 1.0 / s.1).collect(); l.len() as f32 / l.iter().sum::<f32>() };
            let (a, b, c) = (of(0.4, 0.8), of(1.1, 1.9), of(2.3, 3.0));
            assert!(b > a * 1.15 && b > c * 1.15, "{i:?} {key}: {a} {b} {c}");
        }
    }
    #[test]
    fn jazz_words_change_the_player() {
        let l = solos();
        let of = |n: &str| perform_as(&l.iter().find(|x| x.0 == n).unwrap().1, true).hits;
        assert!(of("upright bass").iter().all(|h| h.manner.way == super::read::Way::Pizz && h.manner.jazz && h.manner.inst == Inst::Contrabass));
        assert!(of("jazz tenor sax").iter().all(|h| h.manner.jazz) && of("alto sax").iter().all(|h| !h.manner.jazz));
        let b = of("jazz brushes");
        assert!(b.iter().all(|h| h.manner.brush) && b.iter().filter(|h| h.manner.way == super::read::Way::Stir).count() == 7);
        assert!(of("drums").iter().all(|h| !h.manner.brush && h.manner.way != super::read::Way::Stir));
        assert!(of("overdrive guitar").iter().all(|h| h.manner.drive > 0.5) && of("electric guitar").iter().all(|h| h.manner.drive == 0.0));
    }
    #[test]
    fn a_long_note_has_no_seam() {
        for i in [Inst::Violin, Inst::Violins, Inst::Cello, Inst::Horn, Inst::Organ, Inst::Accordion, Inst::Choir] {
            let x = alone(&hit(i, 60, 0.63, 6.0), 5.5, 32000.0);
            // A click stands out in how sharply the wave bends.
            let bend: Vec<f32> = x.windows(3).map(|w| (w[0] - 2.0 * w[1] + w[2]).abs()).collect();
            let top: Vec<f32> = bend[16000..].chunks(1600).map(|c| c.iter().copied().fold(0.0, f32::max)).collect();
            let mut sorted = top.clone();
            sorted.sort_by(f32::total_cmp);
            assert!(top.iter().all(|t| *t < sorted[sorted.len() / 2] * 2.2), "{i:?} {top:?}");
        }
    }
    fn strings() -> Score {
        let mut s = crate::edit::blank("Wolves at the Ford", "VillaWolf", &["flute", "oboe", "horn-f", "trumpet-c", "timpani", "violin", "violin", "viola", "cello", "double-bass"], 20, TimeSig::new(4, 4), -1, 92.0);
        let at = |k: &str, n: usize| s.staves.iter().enumerate().filter(|x| s.player(x.1.player).unwrap().instr.key == k).nth(n).unwrap().0;
        let (fl, ob, hn, tp, ti, v1, v2, va, vc, db) = (at("flute", 0), at("oboe", 0), at("horn-f", 0), at("trumpet-c", 0), at("timpani", 0), at("violin", 0), at("violin", 1), at("viola", 0), at("cello", 0), at("double-bass", 0));
        let bars: [(usize, &str); 10] = [
            (fl, "r:w | r:w | r:w | r:w | a5:q. g5:e f5:q e5 | f5:q d5 a5:h | bb5:q. a5:e g5:q f5 | e5:h. r:q | d6:q! d6:e! e6:! f6:q! d6:! | c6:q! c6:e! d6:! e6:q! c6:! | bb5:q! bb5:e! c6:! d6:q! bb5:! | a5:h. r:q | r:w | r:w | r:w | r:w | d6:h.> c6:q | bb5:h a5 | g5:h e5 | d5:w"),
            (ob, "r:w | r:w | r:w | r:w | r:w | r:w | d5:h. c5:q | c#5:h. r:q | f5:q! f5:e! g5:! a5:q! f5:! | e5:q! e5:e! f5:! g5:q! e5:! | d5:q! d5:e! e5:! f5:q! d5:! | c#5:h. r:q | r:w | r:w | r:w | r:w | f5:h.> f5:q | g5:h f5 | d5:h c#5 | a4:w"),
            (hn, "d4:w | f4:w | bb3:w | a3:w | r:w | r:w | r:w | r:w | r:w | r:w | r:w | a3:h. r:q | d4:q.> e4:e f4:h | g4:q.> a4:e bb4:h | c5:h bb4:q g4 | a4:w | a4:h.> a4:q | d4:h c4 | bb3:h a3 | f3:w"),
            (tp, "r:w | r:w | r:w | r:w | r:w | r:w | r:w | r:w | r:w | r:w | r:w | r:w | r:h d5:q. e5:e | f5:h. e5:q | d5:q. e5:e f5:q g5 | a5:w | d5:h.> f5:q | g5:h f5 | e5:h a4 | d5:w"),
            (ti, "r:w | r:w | r:w | r:w | r:w | r:w | r:w | r:w | d3:q r:q r:h | a2:q r:q r:h | r:w | a2:q a2 a2 a2 | d3:q r:q r:h | r:w | r:w | a2:h a2:e a2 a2 a2 | d3:h> d3:q d3 | r:w | r:h a2:h | d3:w"),
            (v1, "r:w | r:w | a4:w | a4:h c#5 | d5:w | d5:h f5 | g5:h. f5:q | e5:h. r:q | a4:e a4 a4 a4 a4 a4 a4 a4 | g4:e g4 g4 g4 g4 g4 g4 g4 | f4:e f4 f4 f4 f4 f4 f4 f4 | e4:h. r:q | d5:q. e5:e f5:q a5 | g5:q. f5:e d5:h | e5:q g5 c6 bb5 | a5:h. a5:q | d6:h.> c6:q | bb5:h a5 | g5:h e5 | d5:w"),
            (v2, "r:w | r:w | f4:w | e4:w | a4:w | a4:h d5 | d5:h. d5:q | c#5:h. r:q | f4:e f4 f4 f4 f4 f4 f4 f4 | e4:e e4 e4 e4 e4 e4 e4 e4 | d4:e d4 d4 d4 d4 d4 d4 d4 | c#4:h. r:q | f4:q. g4:e a4:q d5 | d5:q. c5:e bb4:h | c5:q e5 g5 e5 | e5:h. e5:q | f5:h.> f5:q | d5:h d5 | d5:h c#5 | a4:w"),
            (va, "r:w | d4:w | d4:w | c#4:w | f4:w | f4:h a4 | bb4:h. a4:q | a4:h. r:q | d4:e d4 d4 d4 d4 d4 d4 d4 | c4:e c4 c4 c4 c4 c4 c4 c4 | bb3:e bb3 bb3 bb3 bb3 bb3 bb3 bb3 | a3:h. r:q | a3:h d4 | d4:h g4 | g4:h g4 | a4:h. a4:q | a4:h.> a4:q | g4:h f4 | bb4:h a4 | f4:w"),
            (vc, "d3:w | a3:h. g3:q | f3:h g3 | a3:h a2 | d3:q a3 f3 a3 | d3:q f3 d3 c3 | bb2:q d3 g3 bb3 | a3:h. r:q | d3:e d3 d3 d3 d3 d3 d3 d3 | c3:e c3 c3 c3 c3 c3 c3 c3 | bb2:e bb2 bb2 bb2 bb2 bb2 bb2 bb2 | a2:h. r:q | d3:h d3 | bb2:h g2 | c3:h c3 | a2:h. a2:q | d3:h.> f3:q | g3:h a3 | bb3:h a3 | d3:w"),
            (db, "r:w | r:w | r:w | a2:w | d2:q r:q d3 r:q | d2:q r:q d3 r:q | g2:q r:q g2 r:q | a2:h. r:q | d2:q r:q d2 r:q | c3:q r:q c3 r:q | bb2:q r:q bb2 r:q | a2:h. r:q | d2:h d2 | g2:h g2 | c3:h c3 | a2:h. a2:q | d2:h.> d2:q | g2:h d2 | g2:h a2 | d2:w"),
        ];
        for (st, t) in bars {
            put_bars(&mut s, st, 0, 0, t);
        }
        let mut mark = |st: usize, b: usize, kind: MarkKind| s.cell_mut(st, b).marks.push(Mark { id: new_id(), tick: 0, kind, dx: 0.0, dy: 0.0, look: Default::default() });
        let text = |t: &str| MarkKind::Text(t.into(), TextStyle::Technique);
        for st in [fl, ob, hn, tp, ti, v1, v2, va, vc, db] {
            for (b, d) in [(0, "p"), (4, if st == fl { "mf" } else { "p" }), (8, "mp"), (12, "mf"), (16, "ff"), (19, "p")] {
                mark(st, b, MarkKind::Dynamic(d.into()));
            }
        }
        for st in [v1, v2, va, vc] {
            mark(st, 8, text("pizz."));
            mark(st, 10, text("arco spiccato"));
            mark(st, 11, text("ord."));
        }
        mark(db, 4, text("pizz."));
        mark(db, 11, text("arco"));
        let slurs = [(v1, 2, 3), (v2, 2, 3), (va, 1, 3), (v1, 4, 6), (v2, 4, 6), (va, 4, 6), (vc, 0, 3), (fl, 4, 5), (fl, 6, 7), (ob, 6, 7), (hn, 0, 3), (v1, 12, 13), (v1, 17, 19), (v2, 17, 19), (fl, 17, 19), (ob, 17, 19)];
        for (kind, st, a, b) in slurs.map(|x| (SpanKind::Slur, x.0, x.1, x.2)).into_iter().chain([v1, v2, va, vc, db, hn, tp].map(|st| (SpanKind::Cresc, st, 14, 15))).chain([v1, v2, va, vc, fl, ob, hn, tp].map(|st| (SpanKind::Dim, st, 17, 18))) {
            let id = s.staves[st].id;
            let last = s.cell(st, b).voices[0].iter().map(|e| e.ticks()).collect::<Vec<_>>();
            let t1 = if kind == SpanKind::Slur { last[..last.len() - 1].iter().sum() } else { s.bar_len(b) };
            s.spans.push(Span { id: new_id(), kind, staff: id, b0: a, t0: 0, b1: b, t1, voice: 0, text: String::new(), side: 0, dx: 0.0, dy: 0.0, bend: Bend::default() });
        }
        s
    }
    fn mix(s: &Score) -> Vec<Channel> {
        s.players.iter().map(|p| Channel { gain: p.volume, pan: p.pan }).collect()
    }
    /// The whole piece at 48 kHz: sound, seconds it took to play, bytes of prepared sound.
    fn whole(s: &Score) -> (Vec<f32>, f32, usize) {
        let p = Arc::new(perform_as(s, true));
        let t = std::time::Instant::now();
        let book = Book::whole(&p.hits);
        let bytes = book.bytes();
        println!("prepared {:.1} MB in {:.1} s", bytes as f32 / 1e6, t.elapsed().as_secs_f32());
        let mut e = Engine::new(48000.0);
        e.handle(Msg::Lobo(Some(Arc::new(book))));
        e.handle(Msg::Load(p.clone(), Default::default()));
        e.handle(Msg::Mix(mix(s), 0.8));
        e.handle(Msg::Play(0.0));
        let mut o = vec![0.0f32; ((p.len + 2.0) * 48000.0) as usize * 2];
        let t = std::time::Instant::now();
        o.chunks_mut(1024).for_each(|c| e.render(c));
        let took = t.elapsed().as_secs_f32();
        println!("{:.1} s of music took {took:.2} s", p.len);
        (o, took, bytes)
    }
    /// Loudness as broadcasters measure it (K-weighted, BS.1770), in dB, of stereo at 48 kHz.
    fn loudness(x: &[f32]) -> f64 {
        let mut sum = 0.0;
        for ch in 0..2 {
            let mut z = [[0.0f64; 2]; 2];
            let c = [([1.53512485958697, -2.69169618940638, 1.19839281085285], [-1.69065929318241, 0.73248077421585]), ([1.0, -2.0, 1.0], [-1.99004745483398, 0.99007225036621])];
            for v in x.iter().skip(ch).step_by(2) {
                let mut v = *v as f64;
                for (z, (b, a)) in z.iter_mut().zip(&c) {
                    let y = b[0] * v + z[0];
                    *z = [b[1] * v - a[0] * y + z[1], b[2] * v - a[1] * y];
                    v = y;
                }
                sum += v * v;
            }
        }
        10.0 * (sum / (x.len() / 2) as f64).max(1e-12).log10() - 0.691
    }
    /// A band of eight, each heard alone: how loud, for one dynamic.
    /// `hear`: which of them, everyone when empty.
    fn band(groove: usize, dynamic: &str, words: &str, lobo: bool, hear: &[&str]) -> Vec<(String, f64)> {
        use crate::app::*;
        let keys = ["drum-kit", "bass-guitar", "electric-guitar", "guitar", "piano", "tenor-sax", "trumpet-bb", "violin"];
        let mut a = App::new(Prefs::default(), true);
        a.open_score(crate::edit::blank("", "", &keys, 4, TimeSig::new(4, 4), 0, 112.0), None, true);
        a.groove(&crate::groove::GROOVES[groove]);
        let mut s = a.s().clone();
        for (k, t) in [
            ("bass-guitar", "c3:q c3:e e3 g3:q a3 | f3:q f3:e a3 c4:q a3 | c3:q c3:e e3 g3:q a3 | g3:q g3:e f3 e3:q d3"),
            ("electric-guitar", "e4:e g4 c5 g4 e4 g4 c5 g4 | f4:e a4 c5 a4 f4 a4 c5 a4 | e4:e g4 c5 g4 e4 g4 c5 g4 | d4:e g4 b4 g4 d4 g4 b4 g4"),
            ("guitar", "e4:e g4 c5 g4 e4 g4 c5 g4 | f4:e a4 c5 a4 f4 a4 c5 a4 | e4:e g4 c5 g4 e4 g4 c5 g4 | d4:e g4 b4 g4 d4 g4 b4 g4"),
            ("piano", "e4+g4+c5:q e4+g4+c5 e4+g4+c5 e4+g4+c5 | f4+a4+c5:q f4+a4+c5 f4+a4+c5 f4+a4+c5 | e4+g4+c5:q e4+g4+c5 e4+g4+c5 e4+g4+c5 | d4+g4+b4:q d4+g4+b4 d4+g4+b4 d4+g4+b4"),
            ("tenor-sax", "g4:q e4:e g4 c5:h | a4:q f4:e a4 c5:h | g4:q e4:e g4 c5:h | b4:q g4:e a4 b4:h"),
            ("trumpet-bb", "g4:q e4:e g4 c5:h | a4:q f4:e a4 c5:h | g4:q e4:e g4 c5:h | b4:q g4:e a4 b4:h"),
            ("violin", "g4:q e4:e g4 c5:h | a4:q f4:e a4 c5:h | g4:q e4:e g4 c5:h | b4:q g4:e a4 b4:h"),
        ] {
            let st = s.staves.iter().position(|x| s.player(x.player).unwrap().instr.key == k).unwrap();
            put_bars(&mut s, st, 0, 0, t);
        }
        for st in 0..s.staves.len() {
            let mut m = vec![MarkKind::Dynamic(dynamic.into())];
            if s.staves[st].kind == StaffKind::Percussion && !words.is_empty() {
                m.push(MarkKind::Text(words.into(), TextStyle::Technique));
            }
            s.cell_mut(st, 0).marks.extend(m.into_iter().map(|kind| Mark { id: new_id(), tick: 0, kind, dx: 0.0, dy: 0.0, look: Default::default() }));
        }
        let p = Arc::new(perform_as(&s, lobo));
        let book = lobo.then(|| Arc::new(Book::whole(&p.hits)));
        let mut tabs = Default::default();
        if !lobo {
            crate::sound::tables(&p, 48000.0, &mut tabs);
        }
        s.players.iter().enumerate().filter(|p| hear.is_empty() || hear.contains(&p.1.instr.key.as_str())).map(|(i, one)| {
            let mut e = Engine::new(48000.0);
            e.handle(Msg::Lobo(book.clone()));
            e.handle(Msg::Load(p.clone(), tabs.clone()));
            e.handle(Msg::Mix(s.players.iter().enumerate().map(|(j, _)| Channel { gain: if i == j { 0.5 } else { 0.0 }, pan: 0.0 }).collect(), 0.8));
            e.handle(Msg::Play(0.0));
            let mut o = vec![0.0f32; (p.len * 48000.0) as usize * 2];
            o.chunks_mut(1024).for_each(|c| e.render(c));
            (one.instr.key.clone(), loudness(&o))
        }).collect()
    }
    #[test]
    fn a_drum_kit_stays_under_the_tune() {
        for (lobo, d) in [(true, "p"), (true, "mf"), (true, "ff"), (false, "mf")] {
            let v = band(0, d, "", lobo, &["drum-kit", "tenor-sax"]);
            let of = |k: &str| v.iter().find(|x| x.0 == k).unwrap().1;
            let over = of("drum-kit") - of("tenor-sax");
            assert!((-6.0..0.0).contains(&over), "{lobo} {d}: {over}");
        }
    }
    /// Prints the balance.
    #[test]
    #[ignore]
    fn balance() {
        for lobo in [true, false] {
            for (g, d, w) in [(0, "p", ""), (0, "mf", ""), (0, "ff", ""), (2, "mf", ""), (3, "mf", ""), (3, "mf", "brushes"), (6, "mf", "")] {
                let v = band(g, d, w, lobo, &[]);
                println!("{} {} {d} {w}: {}", if lobo { "lobo" } else { "midi" }, crate::groove::GROOVES[g].name, v.iter().map(|x| format!("{} {:.1}", x.0, x.1)).collect::<Vec<_>>().join(", "));
            }
        }
    }
    #[test]
    fn whole_pieces_play_without_distortion() {
        for s in [sample(), strings()] {
            let (x, _, bytes) = whole(&s);
            let peak = x.iter().fold(0.0f32, |a, v| a.max(v.abs()));
            assert!(x.iter().all(|v| v.is_finite()) && peak > 0.1 && peak <= 1.0, "peak {peak}");
            assert!(bytes < 120_000_000, "{bytes}");
            println!("peak {peak:.2} rms {:.1} dB", 20.0 * rms(&x).log10());
        }
    }
    fn quartet() -> Score {
        let mut s = crate::edit::blank("", "VillaWolf", &["violin", "violin", "viola", "cello"], 8, TimeSig::new(4, 4), -1, 72.0);
        for (st, t) in [
            "a4:h d5 | c#5:h. d5:q | f5:h e5:q d5 | c#5:w | d5:q. e5:e f5:q a5 | g5:q. f5:e d5:h | e5:h c#5 | d5:w",
            "f4:h a4 | a4:h. a4:q | d5:h a4:q a4 | a4:w | d5:q. c5:e a4:q f5 | d5:q. d5:e bb4:h | bb4:h a4 | a4:w",
            "d4:h f4 | e4:h. f4:q | a4:h g4:q f4 | e4:w | f4:h a4 | bb4:h g4 | g4:h e4 | f#4:w",
            "d3:h d3 | a2:h. d3:q | d3:h e3:q f3 | a2:w | bb2:h f3 | g2:h g3 | a2:h a2 | d3:w",
        ].iter().enumerate() {
            put_bars(&mut s, st, 0, 0, t);
            let id = s.staves[st].id;
            for (a, b) in [(0, 1), (2, 3), (4, 5), (6, 7)] {
                let last: Vec<Tick> = s.cell(st, b).voices[0].iter().map(|e| e.ticks()).collect();
                let t1 = last[..last.len() - 1].iter().sum();
                s.spans.push(Span { id: new_id(), kind: SpanKind::Slur, staff: id, b0: a, t0: 0, b1: b, t1, voice: 0, text: String::new(), side: 0, dx: 0.0, dy: 0.0, bend: Bend::default() });
            }
        }
        s
    }
    /// Instruments one after another, each alone.
    fn solos() -> Vec<(&'static str, Score)> {
        let one = |key: &str, key_sig: i8, bpm: f32, slur: &[(usize, usize)], hands: &[&str]| {
            let n = hands[0].split('|').count();
            let mut s = crate::edit::blank("", "VillaWolf", &[key], n, TimeSig::new(4, 4), key_sig, bpm);
            for (st, t) in hands.iter().enumerate() {
                put_bars(&mut s, st, 0, 0, t);
            }
            for (b, d) in [(0, "p"), (2, "mf"), (4, "mf"), (6, "f")] {
                if b < n {
                    s.cell_mut(0, b).marks.push(Mark { id: new_id(), tick: 0, kind: MarkKind::Dynamic(d.into()), dx: 0.0, dy: 0.0, look: Default::default() });
                }
            }
            for &(a, b) in slur {
                let last: Vec<Tick> = s.cell(0, b).voices[0].iter().map(|e| e.ticks()).collect();
                let (id, t1) = (s.staves[0].id, last[..last.len() - 1].iter().sum());
                s.spans.push(Span { id: new_id(), kind: SpanKind::Slur, staff: id, b0: a, t0: 0, b1: b, t1, voice: 0, text: String::new(), side: 0, dx: 0.0, dy: 0.0, bend: Bend::default() });
            }
            s
        };
        let w = &[(0, 1), (2, 3), (6, 7)];
        let say = |mut s: Score, l: &[(usize, &str)]| {
            for (b, t) in l {
                s.cell_mut(0, *b).marks.push(Mark { id: new_id(), tick: 0, kind: MarkKind::Text((*t).into(), TextStyle::Technique), dx: 0.0, dy: 0.0, look: Default::default() });
            }
            s
        };
        // Other dynamics than the usual ones.
        let loud = |mut s: Score, l: &[(usize, &str)]| {
            for b in 0..s.bars.len() {
                s.cell_mut(0, b).marks.retain(|m| !matches!(m.kind, MarkKind::Dynamic(_)));
            }
            for (b, t) in l {
                s.cell_mut(0, *b).marks.push(Mark { id: new_id(), tick: 0, kind: MarkKind::Dynamic((*t).into()), dx: 0.0, dy: 0.0, look: Default::default() });
            }
            s
        };
        let swing = |mut s: Score| {
            let bpm = s.bars[0].tempos[0].bpm;
            s.bar_mut(0).tempos[0] = Tempo { id: new_id(), tick: 0, text: "MEDIUM SWING".into(), bpm, beat: Dur::new(2, 0), show_bpm: true, capsule: true, dx: 0.0, dy: 0.0, look: Default::default() };
            s
        };
        let drums = {
            use crate::model::Pitch;
            let mut s = crate::edit::blank("", "VillaWolf", &["drum-kit"], 8, TimeSig::new(4, 4), 0, 104.0);
            let hit = |base: i8, dots: u8, d: &[(i32, Head)], stem: i8, art: u32| Event { stem, art, ..Event::new(Dur::new(base, dots), d.iter().map(|d| Note { head: d.1, ..Note::new(Pitch::from_diatonic(d.0, 0)) }).collect()) };
            for b in 0..8 {
                let c = s.cell_mut(0, b);
                // Hats, later the ride; the last bar a fill on snare and toms that ends on the crash.
                if b == 3 || b == 7 {
                    c.voices[0] = [35, 35, 35, 35, 37, 37, 34, 34].iter().map(|d| hit(3, 0, &[(*d, Head::default())], 1, if d % 2 == 0 { 0 } else { art::ACCENT })).collect();
                } else {
                    let top = if b < 4 { 39 } else { 38 };
                    c.voices[0] = (0..8).map(|i| hit(3, 0, &[(if b % 4 == 0 && i == 0 { 40 } else { top }, Head::Cross)], 1, if i % 2 == 0 { art::ACCENT } else { 0 })).collect();
                    let n = Head::default();
                    c.voices[1] = vec![hit(2, 0, &[(31, n)], -1, 0), hit(2, 0, &[(35, n)], -1, 0), hit(3, 0, &[(31, n)], -1, 0), hit(3, 0, &[(31, n)], -1, 0), hit(2, 0, &[(35, n)], -1, 0)];
                }
            }
            for (b, d) in [(0, "p"), (3, "mf"), (4, "f"), (7, "ff")] {
                s.cell_mut(0, b).marks.push(Mark { id: new_id(), tick: 0, kind: MarkKind::Dynamic(d.into()), dx: 0.0, dy: 0.0, look: Default::default() });
            }
            s
        };
        // Brushes: the ride with swirls under it, then taps, and swirls alone at the end.
        let brushes = {
            use crate::model::Pitch;
            let mut s = swing(crate::edit::blank("", "VillaWolf", &["drum-kit"], 8, TimeSig::new(4, 4), 0, 116.0));
            let hit = |base: i8, d: &[(i32, Head)], stem: i8, art: u32| Event { stem, art, ..Event::new(Dur::new(base, 0), d.iter().map(|d| Note { head: d.1, ..Note::new(Pitch::from_diatonic(d.0, 0)) }).collect()) };
            let n = Head::default();
            for b in 0..8 {
                let c = s.cell_mut(0, b);
                if b == 7 {
                    c.voices[0] = vec![hit(0, &[(35, n)], 1, 0)];
                    continue;
                }
                if b == 3 {
                    c.voices[0] = [35, 35, 37, 37, 34, 34, 35, 35].iter().enumerate().map(|(i, d)| hit(3, &[(*d, n)], 1, if i % 2 == 0 { 0 } else { art::ACCENT })).collect();
                    continue;
                }
                let x = Head::Cross;
                c.voices[0] = vec![hit(2, &[(38, x)], 1, 0), hit(3, &[(38, x)], 1, art::ACCENT), hit(3, &[(38, x)], 1, 0), hit(2, &[(38, x)], 1, 0), hit(3, &[(38, x)], 1, art::ACCENT), hit(3, &[(38, x)], 1, 0)];
                c.voices[1] = if b < 3 { vec![hit(1, &[(35, n)], -1, 0), hit(1, &[(35, n)], -1, 0)] } else { vec![hit(2, &[(31, n)], -1, 0), hit(2, &[(35, n)], -1, 0), hit(2, &[(31, n)], -1, 0), hit(3, &[(35, n)], -1, 0), hit(3, &[(35, n)], -1, 0)] };
            }
            for (b, d) in [(0, "p"), (3, "mf"), (7, "mp")] {
                s.cell_mut(0, b).marks.push(Mark { id: new_id(), tick: 0, kind: MarkKind::Dynamic(d.into()), dx: 0.0, dy: 0.0, look: Default::default() });
            }
            say(s, &[(0, "brushes")])
        };
        let picking = "a2:e e3 a3 c4 e4 c4 a3 e3 | f2:e c3 f3 a3 c4 a3 f3 c3 | c3:e g3 c4 e4 g4 e4 c4 g3 | g2:e d3 g3 b3 d4 b3 g3 d3 | a2+e3+a3+c4+e4:h g2+d3+g3+b3+d4 | f2+c3+f3+a3+c4:h g2+d3+g3+b3+d4 | a4:q g4:e e4 d4:q c4:e a3 | a2+e3+a3+c4+e4:w";
        // One after another, two bars each: eighths, quarters, and long notes with a dot.
        let dots = |l: &[(&str, &str)]| {
            let keys: Vec<&str> = l.iter().map(|x| x.0).collect();
            let mut s = crate::edit::blank("", "VillaWolf", &keys, l.len() * 2, TimeSig::new(4, 4), 0, 104.0);
            for (i, (_, t)) in l.iter().enumerate() {
                put_bars(&mut s, i, i * 2, 0, t);
                s.cell_mut(i, i * 2).marks.push(Mark { id: new_id(), tick: 0, kind: MarkKind::Dynamic("mf".into()), dx: 0.0, dy: 0.0, look: Default::default() });
            }
            s
        };
        vec![
            ("staccato strings", dots(&[("violin", "a4:e! b4:! c5:! e5:! a5:q! e5:! | d5:e! c5:! b4:! g4:! a4:h!"), ("viola", "a3:e! b3:! c4:! e4:! a4:q! e4:! | d4:e! c4:! b3:! g3:! a3:h!"), ("cello", "a2:e! b2:! c3:! e3:! a3:q! e3:! | d3:e! c3:! b2:! g2:! a2:h!"), ("double-bass", "a1:e! b1:! c2:! e2:! a2:q! e2:! | d2:e! c2:! b1:! g1:! a1:h!")])),
            ("staccato winds", dots(&[("flute", "a4:e! b4:! c5:! e5:! a5:q! e5:! | d5:e! c5:! b4:! g4:! a4:h!"), ("oboe", "a4:e! b4:! c5:! e5:! a5:q! e5:! | d5:e! c5:! b4:! g4:! a4:h!"), ("clarinet-bb", "a4:e! b4:! c5:! e5:! a5:q! e5:! | d5:e! c5:! b4:! g4:! a4:h!"), ("bassoon", "a2:e! b2:! c3:! e3:! a3:q! e3:! | d3:e! c3:! b2:! g2:! a2:h!"), ("alto-sax", "a3:e! b3:! c4:! e4:! a4:q! e4:! | d4:e! c4:! b3:! g3:! a3:h!")])),
            ("staccato brass", dots(&[("trumpet-c", "a4:e! b4:! c5:! e5:! a5:q! e5:! | d5:e! c5:! b4:! g4:! a4:h!"), ("horn-f", "a3:e! b3:! c4:! e4:! a4:q! e4:! | d4:e! c4:! b3:! g3:! a3:h!"), ("trombone", "a2:e! b2:! c3:! e3:! a3:q! e3:! | d3:e! c3:! b2:! g2:! a2:h!")])),
            ("drums", drums),
            ("jazz brushes", brushes),
            ("classical guitar", one("guitar", 0, 88.0, &[], &[picking])),
            ("acoustic guitar", one("guitar-tab", 0, 100.0, &[], &[picking])),
            ("electric guitar", one("electric-guitar", 0, 92.0, &[], &[picking])),
            ("electric bass", one("bass-guitar", 0, 100.0, &[], &["a1:q. a1:e c2:q e2 | f1:q. f1:e a1:q c2 | c2:q. c2:e e2:q g2 | g1:q. g1:e b1:q d2 | a1:e a1:! a2 a1:! g1 g1:! g2 g1:! | f1:e f1:! f2 f1:! g1 g1:! g2 g1:! | a1:q g1:e e1 d2:q c2:e b1 | a1:w"])),
            ("overdrive guitar", loud(say(one("electric-guitar", 0, 112.0, &[], &["a2+e3+a3:q. a2+e3+a3:e r:q c3+g3+c4 | d3+a3+d4:q. d3+a3+d4:e r:q c3+g3 | a2+e3+a3:q. a2+e3+a3:e r:q c3+g3+c4 | g2+d3+g3:h a2+e3+a3 | a4:q. c5:e d5:q e5 | g5:e e5 d5 c5 a4:h | c5:q d5:e c5 a4:q g4 | a4:w"]), &[(0, "overdrive"), (4, "dist.")]), &[(0, "mf"), (4, "f")])),
            ("jazz tenor sax", swing(loud(one("tenor-sax", 0, 112.0, &[], &["r:e d3 f3 a3 c4:q. a3:e | b3:e d4 a3 f3 g3:h | r:e e3 g3 b3 d4:q bb3:e g3 | e3:h. r:q | a3:e c4 e4 g4 f4:q d4 | b3:e g3 ab3 a3 b3:q d4 | c4:h. a3:q | g3:w"]), &[(0, "p"), (2, "mf"), (4, "f"), (6, "p")]))),
            ("upright bass", swing(loud(one("upright-bass", 0, 120.0, &[], &["d2:q f2 a2 ab2 | g2:q b2 d3 db3 | c3:q g2 e2 g2 | a2:q g2 f2 e2 | d2:q e2 f2 a2 | g2:q f2 d2 db2 | c2:q e2 g2 b2 | c3:h c2"]), &[(0, "mf"), (6, "f")]))),
            ("violin vibrato", one("violin", 0, 66.0, w, &["a4:w | d5:w | f5:h e5 | d5:h a4 | bb4:w | a5:w | g5:h e5 | d5:w"])),
            ("cello vibrato", one("cello", 0, 66.0, w, &["a2:w | d3:w | f3:h e3 | d3:h a2 | bb2:w | a3:w | g3:h e3 | d3:w"])),
            ("string quartet", quartet()),
            ("flute", one("flute", 0, 88.0, w, &["a4:q. b4:e c5:q e5 | d5:h. b4:q | e5:q. f5:e g5:q a5 | e5:w | a5:e! g5:! e5:! c5:! a4:q! c5:! | b4:e! b4:! d5:! e5:! g5:q! e5:! | c6:q b5 a5 e5 | a5:w"])),
            ("oboe", one("oboe", 0, 76.0, w, &["e4:q. f4:e g4:q b4 | a4:h. e4:q | c5:q. b4:e a4:q d5 | b4:w | e5:e! d5:! c5:! b4:! a4:q! e4:! | f4:e! f4:! a4:! c5:! b4:q! g4:! | c5:q e5 d5 b4 | a4:w"])),
            ("clarinet", one("clarinet-bb", 0, 84.0, w, &["d4:q. e4:e f4:q a4 | g4:h. e4:q | a4:q. bb4:e c5:q f5 | e5:w | d5:e! c5:! a4:! f4:! d4:q! f4:! | e4:e! e4:! g4:! bb4:! a4:q! e4:! | f4:q a4 g4 e4 | d4:w"])),
            ("bassoon", one("bassoon", 0, 80.0, w, &["a2:q. b2:e c3:q e3 | d3:h. b2:q | c3:q. d3:e e3:q g3 | e3:w | a2:e! a2:! c3:! e3:! a3:q! e3:! | g2:e! g2:! b2:! d3:! g3:q! d3:! | f3:q e3 d3 b2 | a2:w"])),
            ("alto sax", one("alto-sax", 0, 92.0, w, &["c4:q. d4:e eb4:q g4 | f4:h. d4:q | g4:q. ab4:e bb4:q c5 | g4:w | c5:e! bb4:! g4:! eb4:! c4:q! g4:! | f4:e! f4:! ab4:! c5:! bb4:q! g4:! | c5:q bb4 g4 d4 | c4:w"])),
            ("horn", one("horn-f", 0, 76.0, w, &["c4:h g4:h | f4:h. e4:q | g4:h c5 | b4:w | c4:q! c4:e! c4:! g4:q! g4:! | e4:q! e4:e! e4:! c5:q! g4:! | c5:h b4:q g4 | c4:w"])),
            ("trumpet", one("trumpet-c", 0, 96.0, w, &["g4:h c5:h | e5:h. d5:q | c5:h e5 | g5:w | c5:q! c5:e! c5:! e5:q! c5:! | g4:q! g4:e! g4:! g5:q! e5:! | a5:h g5:q e5 | c5:w"])),
            ("trombone", one("trombone", 0, 80.0, w, &["c3:h g3:h | f3:h. d3:q | g3:h bb3 | a3:w | f3:q! f3:e! f3:! a3:q! f3:! | c3:q! c3:e! c3:! c4:q! a3:! | bb3:h a3:q g3 | f3:w"])),
            ("piano", one("piano", 0, 80.0, &[], &["e5:q. d5:e c5:q g4 | a4:h. b4:q | c5:q. d5:e e5:q g5 | d5:w | c5:e e5 g5 c6 b5:q g5 | a5:e g5 f5 e5 d5:h | c6:q b5 a5 e5 | c5:w", "c3:e g3 c4 g3 c3 g3 c4 g3 | f2:e c3 a3 c3 f2 c3 a3 c3 | a2:e e3 a3 e3 a2 e3 a3 e3 | g2:e d3 b3 d3 g2 d3 b3 d3 | c3:e g3 c4 g3 e3 g3 c4 g3 | f2:e c3 a3 c3 g2 d3 b3 d3 | a2:e e3 a3 e3 f2 c3 a3 c3 | c2:w"])),
        ]
    }
    #[test]
    #[ignore = "writes sound files into the folder LOBO_DEMO"]
    fn demo() {
        let dir = std::path::PathBuf::from(std::env::var("LOBO_DEMO").unwrap());
        for (name, s) in [("night-march", sample()), ("wolves-at-the-ford", strings())] {
            let p = Arc::new(perform_as(&s, true));
            std::fs::write(dir.join(format!("{name}-lobo.wav")), crate::sound::wav(p, mix(&s), 0.8, Some(Default::default()))).unwrap();
            std::fs::write(dir.join(format!("{name}.vwolf")), crate::files::to_text(&s)).unwrap();
            let p = Arc::new(perform_as(&s, false));
            std::fs::write(dir.join(format!("{name}-midi.wav")), crate::sound::wav(p, mix(&s), 0.8, None)).unwrap();
        }
        // LOBO_ONLY: some of the solos, separated by commas.
        let only = std::env::var("LOBO_ONLY").unwrap_or_default();
        std::thread::scope(|t| {
            for (name, s) in solos().into_iter().filter(|x| only.is_empty() || only.split(',').any(|o| o == x.0)) {
                let dir = &dir;
                t.spawn(move || {
                    let m = vec![Channel { gain: 2.2, pan: 0.0 }; if name.starts_with("staccato") { s.staves.len() } else { 1 }];
                    std::fs::write(dir.join(format!("solo {name}.wav")), crate::sound::wav(Arc::new(perform_as(&s, true)), m, 0.8, Some(Default::default()))).unwrap();
                });
            }
        });
    }
}
