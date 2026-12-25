//! What was read from the pages: bars of tablature with frets, lengths and playing signs, each with
//! its place on the page and how certain it is. The review window changes this, `build.rs` turns it
//! into a score.

use super::sheet::{Box4, Picture};

/// Below this a number is shown as uncertain.
pub const DOUBT: f32 = 0.82;

/// A length: -1 breve, 0 whole, 1 half, 2 quarter and on, dots, and a tuplet as "n in the time of m".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Len {
    pub base: i8,
    pub dots: u8,
    pub tup: Option<(u8, u8)>,
}
impl Len {
    pub fn new(base: i8, dots: u8) -> Len {
        Len { base, dots, tup: None }
    }
    /// In quarter notes.
    pub fn quarters(&self) -> f64 {
        let b = 4.0 / 2f64.powi(self.base as i32);
        let d = b * (2.0 - 0.5f64.powi(self.dots as i32));
        self.tup.map_or(d, |(n, m)| d * m as f64 / n as f64)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fret {
    /// 0 is the highest string.
    pub string: u8,
    pub fret: u8,
    pub bb: Box4,
    pub sure: f32,
    pub dead: bool,
    pub ghost: bool,
    pub harmonic: bool,
    /// Goes on from the note before without being played again.
    pub tied: bool,
    /// In semitones.
    pub bend: u8,
    pub slide: bool,
    /// Hammer-on or pull-off into the next note of the string.
    pub legato: bool,
    pub vibrato: bool,
    /// The person looked at it.
    pub checked: bool,
}
impl Fret {
    pub fn doubtful(&self) -> bool {
        !self.checked && self.sure < DOUBT
    }
}
#[derive(Clone, Debug, Default)]
pub struct Beat {
    pub x: f32,
    pub notes: Vec<Fret>,
    pub grace: Vec<Fret>,
    pub len: Option<Len>,
    /// The beat shows no number because the one before is still held.
    pub held: bool,
    pub palm: bool,
    pub ring: bool,
    pub chord: Option<String>,
    pub words: Option<String>,
    pub lyric: Option<String>,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum End {
    #[default]
    Single,
    Double,
    Final,
}
#[derive(Clone, Debug, Default)]
pub struct Measure {
    /// Whose bar it is where several play together: the strings of the instrument, and the how
    /// manieth such instrument of its system it is. Bars without tablature have (0, 0).
    pub part: (u8, u8),
    pub page: usize,
    pub bb: Box4,
    /// The strings, from the highest, as heights on the page.
    pub lines: Vec<f32>,
    pub time: Option<(u8, u8)>,
    pub tempo: Option<f32>,
    pub repeat_start: bool,
    /// How many times the passage is played, 0 without a repeat.
    pub repeat_end: u8,
    pub end: End,
    pub ending: Option<String>,
    pub section: Option<String>,
    pub beats: Vec<Beat>,
    /// The lengths were read, not worked out from the spacing.
    pub rhythm_sure: bool,
    /// A first bar that is too short on purpose.
    pub upbeat: bool,
    /// A bar the page gives without tablature.
    pub blank: bool,
    /// The lengths as read, before `fit` chooses.
    pub readings: Vec<Vec<super::fit::Slot>>,
}
#[derive(Clone, Default)]
pub struct Leaf {
    pub w: f32,
    pub h: f32,
    pub picture: Picture,
}
#[derive(Clone, Default)]
pub struct Found {
    pub title: String,
    pub composer: String,
    /// Open strings from the highest, as MIDI numbers.
    pub tuning: Vec<u8>,
    pub tuning_read: bool,
    pub capo: u8,
    /// Sharps, or flats below zero, where a notation staff shows them.
    pub key: Option<i8>,
    /// The instrument, by its key in the catalog.
    pub instr: String,
    pub tempo: Option<f32>,
    pub measures: Vec<Measure>,
    pub pages: Vec<Leaf>,
    /// Some page was read from a picture.
    pub scanned: bool,
    pub notes: Vec<String>,
    /// The other instruments on the same pages, each without the pictures.
    pub others: Vec<Found>,
}
impl Found {
    /// Each instrument for itself, the one with the most notes first in `self`.
    pub fn split(&mut self) {
        let mut parts: Vec<(u8, u8)> = vec![];
        for m in self.measures.iter().filter(|m| m.beats.iter().any(|b| !b.notes.is_empty())) {
            if !parts.contains(&m.part) {
                parts.push(m.part);
            }
        }
        let own = |p: (u8, u8), all: &[Measure]| all.iter().filter(|m| m.part == p || m.part == (0, 0)).cloned().collect::<Vec<_>>();
        let Some(&first) = parts.first() else { return };
        let all = std::mem::take(&mut self.measures);
        for p in &parts[1..] {
            let same = p.0 == first.0;
            self.others.push(Found { measures: own(*p, &all), pages: vec![], others: vec![], tuning: if same { self.tuning.clone() } else { vec![] }, tuning_read: same && self.tuning_read, instr: if same { self.instr.clone() } else { String::new() }, notes: vec![], ..self.clone() });
        }
        self.measures = own(first, &all);
    }
    /// Take another instrument of the pages to the front.
    pub fn swap(&mut self, i: usize) {
        let Some(o) = self.others.get_mut(i) else { return };
        std::mem::swap(&mut self.measures, &mut o.measures);
        std::mem::swap(&mut self.tuning, &mut o.tuning);
        std::mem::swap(&mut self.tuning_read, &mut o.tuning_read);
        std::mem::swap(&mut self.instr, &mut o.instr);
        std::mem::swap(&mut self.notes, &mut o.notes);
    }
    pub fn count(&self) -> usize {
        self.measures.iter().flat_map(|m| &m.beats).map(|b| b.notes.len()).sum()
    }
    pub fn doubts(&self) -> usize {
        self.measures.iter().flat_map(|m| &m.beats).flat_map(|b| b.notes.iter().chain(&b.grace)).filter(|n| n.doubtful()).count()
    }
}
