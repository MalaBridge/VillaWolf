//! The notation model. Everything the user writes lives in a [`Score`]; pages, sound and
//! exports are all derived from it. Pitches are stored as *sounding* pitch, and transposing
//! instruments are shifted only when drawn. Cells and bars are reference counted, so an undo
//! snapshot costs a few pointer copies, not a copy of the music.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

pub use crate::technique::*;

/// Ticks per quarter note: divisible by 3, 5, 7, 9, 11 and 13 so those tuplets are exact.
pub const Q: i64 = 1_441_440;
pub type Tick = i64;
pub type Id = u64;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
pub fn new_id() -> Id {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}
pub fn reserve_ids(max: Id) {
    NEXT_ID.fetch_max(max + 1, Ordering::Relaxed);
}

pub fn is_def<T: Default + PartialEq>(t: &T) -> bool {
    *t == T::default()
}
fn one() -> f32 {
    1.0
}
fn is_one(v: &f32) -> bool {
    *v == 1.0
}
/// How far small things were moved by hand, by name: sideways and down, in staff spaces.
pub type Moved = BTreeMap<String, [f32; 2]>;
pub fn moved(m: &Moved, key: &str) -> [f32; 2] {
    m.get(key).copied().unwrap_or_default()
}
/// The room a bar can be given, as a factor.
pub const STRETCH: (f32, f32) = (0.1, 10.0);

// ---------------------------------------------------------------- pitch

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Pitch {
    /// 0 = C … 6 = B
    pub step: i8,
    pub alter: i8,
    /// Scientific octave, 4 holds middle C.
    pub octave: i8,
    /// Hundredths of a half step above (or below) what `alter` says, -50 to 50.
    #[serde(default, skip_serializing_if = "is_def")]
    pub cents: i8,
}
/// How far a note is from its plain letter: half steps, and hundredths of them. Every distance has
/// one way to be written down, so two of them can be compared: see [`Alt::of`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Alt {
    pub half: i8,
    pub cents: i8,
}
impl From<i8> for Alt {
    fn from(half: i8) -> Alt {
        Alt { half, cents: 0 }
    }
}
impl Alt {
    /// From hundredths of a half step. A quarter tone leans on the sign nearer to the plain note:
    /// 50 is a raised natural, 150 a raised sharp.
    pub fn of(total: i32) -> Alt {
        let t = total.clamp(-250, 250);
        let half = t.signum() * ((t.abs() + 49) / 100);
        Alt { half: half as i8, cents: (t - half * 100) as i8 }
    }
    pub fn total(self) -> i32 {
        self.half as i32 * 100 + self.cents as i32
    }
}
pub const STEP_SEMI: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
pub const STEP_NAMES: [&str; 7] = ["C", "D", "E", "F", "G", "A", "B"];
/// Order in which sharps enter a key signature, as steps.
pub const SHARP_ORDER: [i8; 7] = [3, 0, 4, 1, 5, 2, 6];

impl Pitch {
    pub fn new(step: i8, alter: i8, octave: i8) -> Self {
        Pitch { step, alter, octave, cents: 0 }
    }
    pub fn midi(&self) -> i32 {
        (self.octave as i32 + 1) * 12 + STEP_SEMI[self.step as usize] + self.alter as i32
    }
    /// The sound itself, in hundredths of a half step.
    pub fn tone(&self) -> i32 {
        self.midi() * 100 + self.cents as i32
    }
    pub fn alt(&self) -> Alt {
        Alt { half: self.alter, cents: self.cents }
    }
    /// So many cents higher.
    pub fn off(self, cents: i8) -> Self {
        self.with(Alt::of(self.alt().total() + cents as i32))
    }
    /// The same letter with another sign.
    pub fn with(self, a: Alt) -> Self {
        Pitch { alter: a.half, cents: a.cents, ..self }
    }
    pub fn diatonic(&self) -> i32 {
        self.octave as i32 * 7 + self.step as i32
    }
    pub fn from_diatonic(d: i32, alter: i8) -> Self {
        Pitch { step: d.rem_euclid(7) as i8, octave: d.div_euclid(7) as i8, alter, cents: 0 }
    }
    /// Spell a MIDI number for a key: its own notes, then the chromatic ones nearest to it on
    /// the circle of fifths, so D minor gets C# and E minor gets D#.
    pub fn from_midi(m: i32, fifths: i8) -> Self {
        let p = (fifths as i32 - 3..=fifths as i32 + 8).find(|p| (p * 7 - m).rem_euclid(12) == 0).unwrap();
        Self::on_fifths(m, p)
    }
    /// Chromatic motion: sharps on the way up, flats on the way down.
    pub fn from_midi_dir(m: i32, up: bool) -> Self {
        let r = if up { -1..=10 } else { -6..=5 };
        Self::on_fifths(m, r.into_iter().find(|p| (p * 7 - m).rem_euclid(12) == 0).unwrap())
    }
    /// `p` counts fifths from C: -1 F, 0 C, 1 G …
    fn on_fifths(m: i32, p: i32) -> Self {
        let step = (p * 4).rem_euclid(7);
        let alter = (p + 1).div_euclid(7);
        let octave = (m - alter - STEP_SEMI[step as usize]).div_euclid(12) - 1;
        Pitch { step: step as i8, alter: alter as i8, octave: octave as i8, cents: 0 }
    }
    /// Move by `d` staff steps and `c` semitones, respelling when it would need a triple accidental.
    pub fn transpose(&self, d: i32, c: i32) -> Self {
        let target = self.midi() + c;
        let p = Pitch::from_diatonic(self.diatonic() + d, 0);
        let alt = target - p.midi();
        if alt.abs() <= 2 {
            p.with(Alt::of(alt * 100 + self.cents as i32))
        } else {
            Pitch::from_midi(target, 0).off(self.cents)
        }
    }
    pub fn name(&self) -> String {
        let a = match self.alter {
            -2 => "bb",
            -1 => "b",
            1 => "#",
            2 => "x",
            _ => "",
        };
        let fine = if self.cents == 0 { String::new() } else { format!(" {:+} cents", self.cents) };
        format!("{}{}{}{fine}", STEP_NAMES[self.step as usize], a, self.octave)
    }
}

/// The accidental a key signature gives a step.
pub fn key_alter(fifths: i8, step: i8) -> i8 {
    if fifths > 0 {
        SHARP_ORDER[..fifths.min(7) as usize].contains(&step) as i8
    } else if fifths < 0 {
        -(SHARP_ORDER[(7 + fifths.max(-7)) as usize..].contains(&step) as i8)
    } else {
        0
    }
}
pub fn key_name(f: i8) -> String {
    const MAJ: [&str; 15] = ["Cb", "Gb", "Db", "Ab", "Eb", "Bb", "F", "C", "G", "D", "A", "E", "B", "F#", "C#"];
    const MIN: [&str; 15] = ["Ab", "Eb", "Bb", "F", "C", "G", "D", "A", "E", "B", "F#", "C#", "G#", "D#", "A#"];
    let i = (f + 7).clamp(0, 14) as usize;
    format!("{} major / {} minor", MAJ[i], MIN[i])
}

// ---------------------------------------------------------------- rhythm

/// A written note value. `base`: -1 breve, 0 whole, 1 half, 2 quarter … 7 = 128th.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Dur {
    pub base: i8,
    #[serde(default, skip_serializing_if = "is_def")]
    pub dots: u8,
}
impl Dur {
    pub const fn new(base: i8, dots: u8) -> Self {
        Dur { base, dots }
    }
    pub fn ticks(&self) -> Tick {
        let b = if self.base < 0 { 8 * Q } else { (4 * Q) >> self.base };
        let mut t = b;
        let mut h = b;
        for _ in 0..self.dots {
            h /= 2;
            t += h;
        }
        t
    }
    pub fn name(&self) -> String {
        let n = ["breve", "whole", "half", "quarter", "eighth", "16th", "32nd", "64th", "128th"][(self.base + 1).clamp(0, 8) as usize];
        match self.dots {
            0 => n.into(),
            1 => format!("dotted {n}"),
            2 => format!("double-dotted {n}"),
            _ => format!("triple-dotted {n}"),
        }
    }
}

/// Membership of a tuplet: `n` notes of `base` in the time of `m`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Tup {
    pub id: Id,
    pub n: u16,
    pub m: u16,
    pub base: i8,
}
impl Tup {
    pub fn total(&self) -> Tick {
        Dur::new(self.base, 0).ticks() * self.m as i64
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct TimeSig {
    pub num: u8,
    pub den: u8,
    /// Draw as the C / cut-C symbol.
    #[serde(default, skip_serializing_if = "is_def")]
    pub symbol: bool,
}
impl TimeSig {
    pub fn new(num: u8, den: u8) -> Self {
        TimeSig { num, den, symbol: false }
    }
    pub fn ticks(&self) -> Tick {
        4 * Q / self.den as i64 * self.num as i64
    }
    pub fn compound(&self) -> bool {
        self.num % 3 == 0 && self.num > 3 && self.den >= 8
    }
    /// The felt beat, used by beaming, rests, the metronome and caret movement.
    pub fn beat(&self) -> Tick {
        let u = 4 * Q / self.den as i64;
        if self.compound() {
            u * 3
        } else {
            u
        }
    }
}

// ---------------------------------------------------------------- notes

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub enum AccMode {
    #[default]
    Auto,
    Show,
    Hide,
    Paren,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub enum Head {
    #[default]
    Normal,
    Cross,
    Diamond,
    Slash,
    Triangle,
    CircleX,
    Headless,
    /// Pointing down: as a rule the lowest note there is, as `Triangle` is the highest.
    TriangleDown,
    Square,
    Plus,
    Moon,
    Circled,
    ArrowUp,
    ArrowDown,
    /// Everything between the lowest and the highest note of the chord, drawn as one block.
    Cluster,
    /// The same with only the white keys, or only the black ones.
    ClusterWhite,
    ClusterBlack,
}
impl Head {
    pub const ALL: [(Head, &'static str); 17] = [
        (Head::Normal, "Round"),
        (Head::Cross, "Cross"),
        (Head::Diamond, "Diamond"),
        (Head::Slash, "Slash"),
        (Head::Triangle, "Triangle"),
        (Head::CircleX, "Circled cross"),
        (Head::Headless, "No head"),
        (Head::TriangleDown, "Triangle down"),
        (Head::Square, "Square"),
        (Head::Plus, "Plus"),
        (Head::Moon, "Half moon"),
        (Head::Circled, "Circled"),
        (Head::ArrowUp, "Arrow up"),
        (Head::ArrowDown, "Arrow down"),
        (Head::Cluster, "Cluster"),
        (Head::ClusterWhite, "Cluster, white keys"),
        (Head::ClusterBlack, "Cluster, black keys"),
    ];
    pub fn cluster(self) -> bool {
        matches!(self, Head::Cluster | Head::ClusterWhite | Head::ClusterBlack)
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Note {
    pub pitch: Pitch,
    /// Tied to the same pitch in the next event of the voice.
    #[serde(default, skip_serializing_if = "is_def")]
    pub tie: bool,
    #[serde(default, skip_serializing_if = "is_def")]
    pub acc: AccMode,
    #[serde(default, skip_serializing_if = "is_def")]
    pub head: Head,
    /// Tablature string, 0 = highest. None lets VillaWolf choose.
    #[serde(default, skip_serializing_if = "is_def")]
    pub string: Option<u8>,
    /// The string is bent while it sounds.
    #[serde(default, skip_serializing_if = "is_def")]
    pub bend: Curve,
    #[serde(default, skip_serializing_if = "is_def")]
    pub slide: Slide,
    /// Slides in from nowhere: 1 from below, -1 from above.
    #[serde(default, skip_serializing_if = "is_def")]
    pub slide_in: i8,
    /// Slides away at the end: 1 up, -1 down.
    #[serde(default, skip_serializing_if = "is_def")]
    pub slide_out: i8,
    /// The left hand alone sounds the next note of this string: hammer-on or pull-off.
    #[serde(default, skip_serializing_if = "is_def")]
    pub hopo: bool,
    #[serde(default, skip_serializing_if = "is_def")]
    pub harm: Harm,
    /// 1 narrow, 2 wide.
    #[serde(default, skip_serializing_if = "is_def")]
    pub vib: u8,
    /// Left-hand finger, 0 for an open string to 4; 5 is the thumb.
    #[serde(default, skip_serializing_if = "is_def")]
    pub lh: Option<u8>,
    /// Right-hand finger: 0 p, 1 i, 2 m, 3 a, 4 c.
    #[serde(default, skip_serializing_if = "is_def")]
    pub rh: Option<u8>,
    /// Its string number stands with the note.
    #[serde(default, skip_serializing_if = "is_def")]
    pub circled: bool,
    /// The finger stays on the string on the way to the next note: 1 a line between the numbers, 2 a
    /// short one.
    #[serde(default, skip_serializing_if = "is_def")]
    pub guide: u8,
    /// The notehead stands in brackets.
    #[serde(default, skip_serializing_if = "is_def")]
    pub paren: bool,
}
impl Note {
    pub fn new(pitch: Pitch) -> Self {
        Note { pitch, tie: false, acc: AccMode::Auto, head: Head::Normal, string: None, bend: Curve::default(), slide: Slide::No, slide_in: 0, slide_out: 0, hopo: false, harm: Harm::default(), vib: 0, lh: None, rh: None, circled: false, guide: 0, paren: false }
    }
}

/// Articulation bits.
pub mod art {
    pub const STACCATO: u32 = 1;
    pub const TENUTO: u32 = 2;
    pub const ACCENT: u32 = 4;
    pub const MARCATO: u32 = 8;
    pub const STACCATISSIMO: u32 = 16;
    pub const FERMATA: u32 = 32;
    pub const UPBOW: u32 = 64;
    pub const DOWNBOW: u32 = 128;
    pub const HARMONIC: u32 = 256;
    pub const PIZZ_LH: u32 = 512;
    pub const TRILL: u32 = 1 << 10;
    pub const MORDENT: u32 = 1 << 11;
    pub const PRALL: u32 = 1 << 12;
    pub const TURN: u32 = 1 << 13;
    pub const TURN_INV: u32 = 1 << 14;
    pub const BREATH: u32 = 1 << 15;
    pub const CAESURA: u32 = 1 << 16;
    pub const SNAP: u32 = 1 << 17;
    pub const SCOOP: u32 = 1 << 18;
    pub const PLOP: u32 = 1 << 19;
    pub const FALL: u32 = 1 << 20;
    pub const DOIT: u32 = 1 << 21;
    /// A knock on the body of a guitar.
    pub const GOLPE: u32 = 1 << 22;
    /// All strings are stopped with the hand.
    pub const DAMP: u32 = 1 << 23;
    /// Left to ring: open ties.
    pub const LV: u32 = 1 << 24;
    /// Marks that belong to the end of a note: the last one, when it is split over a barline.
    pub const AT_END: u32 = FERMATA | FALL | DOIT;
    /// (bit, name, MusicXML element)
    pub const ALL: [(u32, &str, &str); 25] = [
        (STACCATO, "Staccato", "staccato"),
        (TENUTO, "Tenuto", "tenuto"),
        (ACCENT, "Accent", "accent"),
        (MARCATO, "Marcato", "strong-accent"),
        (STACCATISSIMO, "Staccatissimo", "staccatissimo"),
        (FERMATA, "Fermata", "fermata"),
        (UPBOW, "Up bow", "up-bow"),
        (DOWNBOW, "Down bow", "down-bow"),
        (HARMONIC, "Harmonic", "harmonic"),
        (PIZZ_LH, "Left-hand pizzicato", "stopped"),
        (TRILL, "Trill", "trill-mark"),
        (MORDENT, "Mordent", "mordent"),
        (PRALL, "Short trill", "inverted-mordent"),
        (TURN, "Turn", "turn"),
        (TURN_INV, "Inverted turn", "inverted-turn"),
        (BREATH, "Breath mark", "breath-mark"),
        (CAESURA, "Caesura", "caesura"),
        (SNAP, "Snap pizzicato", "snap-pizzicato"),
        (SCOOP, "Scoop", "scoop"),
        (PLOP, "Plop", "plop"),
        (FALL, "Fall", "falloff"),
        (DOIT, "Doit", "doit"),
        (GOLPE, "Golpe", "golpe"),
        (DAMP, "Damp all strings", "damp-all"),
        (LV, "Let vibrate", "laissez-vibrer"),
    ];
}

/// A chosen look of words. What isn't set follows their kind, then the house style.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Look {
    #[serde(default, skip_serializing_if = "is_def")]
    pub family: Option<String>,
    /// Times the usual size.
    #[serde(default, skip_serializing_if = "is_def")]
    pub size: Option<f32>,
    #[serde(default, skip_serializing_if = "is_def")]
    pub bold: Option<bool>,
    #[serde(default, skip_serializing_if = "is_def")]
    pub italic: Option<bool>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Lyric {
    pub text: String,
    /// The word goes on in the next syllable.
    #[serde(default, skip_serializing_if = "is_def")]
    pub hyphen: bool,
    #[serde(default, skip_serializing_if = "is_def")]
    pub verse: u8,
    #[serde(default, skip_serializing_if = "is_def")]
    pub look: Look,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Grace {
    pub notes: Vec<Note>,
    pub dur: Dur,
    /// Slashed (acciaccatura).
    #[serde(default, skip_serializing_if = "is_def")]
    pub slash: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub enum BeamMode {
    #[default]
    Auto,
    /// Start a new beam here.
    Break,
    /// Join to the previous note.
    Join,
    /// Join to the previous note and close the beam.
    End,
    /// Never beam.
    None,
}

/// One chord or rest (a rest has no notes).
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Event {
    pub id: Id,
    pub dur: Dur,
    #[serde(default, skip_serializing_if = "is_def")]
    pub tup: Option<Tup>,
    #[serde(default, skip_serializing_if = "is_def")]
    pub notes: Vec<Note>,
    #[serde(default, skip_serializing_if = "is_def")]
    pub art: u32,
    /// Tremolo strokes through the stem. 6 is a buzz roll.
    #[serde(default, skip_serializing_if = "is_def")]
    pub trem: u8,
    #[serde(default, skip_serializing_if = "is_def")]
    pub arpeggio: bool,
    /// Arrow on the arpeggio: 1 up, -1 down, 0 none.
    #[serde(default, skip_serializing_if = "is_def")]
    pub arp_dir: i8,
    #[serde(default, skip_serializing_if = "is_def")]
    pub grace: Vec<Grace>,
    /// 1 up, -1 down, 0 automatic.
    #[serde(default, skip_serializing_if = "is_def")]
    pub stem: i8,
    #[serde(default, skip_serializing_if = "is_def")]
    pub beam: BeamMode,
    /// Only the outermost beam reaches this note from the one before.
    #[serde(default, skip_serializing_if = "is_def")]
    pub sub: bool,
    #[serde(default, skip_serializing_if = "is_def")]
    pub lyrics: Vec<Lyric>,
    #[serde(default, skip_serializing_if = "is_def")]
    pub finger: String,
    /// What a guitarist does with the whole chord.
    #[serde(default, skip_serializing_if = "is_def")]
    pub play: Play,
    #[serde(default, skip_serializing_if = "is_def")]
    pub cue: bool,
    #[serde(default, skip_serializing_if = "is_def")]
    pub slash: Slash,
    #[serde(default, skip_serializing_if = "is_def")]
    pub hidden: bool,
    /// Manual shift in staff spaces.
    #[serde(default, skip_serializing_if = "is_def")]
    pub dx: f32,
    #[serde(default, skip_serializing_if = "is_def")]
    pub dy: f32,
    #[serde(default, skip_serializing_if = "is_def")]
    pub color: Option<[u8; 3]>,
    /// Its small parts: `art0` and on, `acc0`, `tie0`, `tup`, `finger`, `stem`, `arp`, `grace`, `lyric0`.
    #[serde(default, skip_serializing_if = "is_def")]
    pub moved: Moved,
}
/// Rhythm-section notation. These stay at a fixed height whatever pitch is stored.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub enum Slash {
    #[default]
    No,
    /// A stemless slash: keep time, any voicing and any rhythm in the style.
    Time,
    /// A slash with a stem: exactly this rhythm.
    Rhythm,
    /// A small note above the staff: a hit to catch while keeping time.
    Kick,
}
impl Event {
    pub fn new(dur: Dur, notes: Vec<Note>) -> Self {
        Event {
            id: new_id(),
            dur,
            tup: None,
            notes,
            art: 0,
            trem: 0,
            arpeggio: false,
            arp_dir: 0,
            grace: vec![],
            stem: 0,
            beam: BeamMode::Auto,
            sub: false,
            lyrics: vec![],
            finger: String::new(),
            play: Play::default(),
            cue: false,
            slash: Slash::No,
            hidden: false,
            dx: 0.0,
            dy: 0.0,
            color: None,
            moved: Moved::new(),
        }
    }
    pub fn rest(dur: Dur) -> Self {
        Event::new(dur, vec![])
    }
    pub fn is_rest(&self) -> bool {
        self.notes.is_empty()
    }
    /// Length in real time, tuplets included.
    pub fn ticks(&self) -> Tick {
        let t = self.dur.ticks();
        match self.tup {
            Some(u) => t * u.m as i64 / u.n as i64,
            None => t,
        }
    }
}

// ---------------------------------------------------------------- marks

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum TextStyle {
    Technique,
    Expression,
    Plain,
    Boxed,
    /// Bold, under a rounded bracket, like TIME or FILL in a drum part.
    Capsule,
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum MarkKind {
    Dynamic(String),
    Text(String, TextStyle),
    Chord(String),
    /// Chord diagram: fret per string from the lowest string, -1 = not played.
    Frets(Vec<i8>),
    /// Figured bass, one line of figures after the other: "6/4/2". See `figbass.rs`.
    Figures(String),
    Symbol(Sym),
}
/// Where a symbol stands.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub enum Stand {
    #[default]
    Above,
    Below,
    /// On the middle of the stem.
    Stem,
    /// Over the notehead itself.
    Note,
}
impl Stand {
    pub const ALL: [(Stand, &'static str); 4] = [(Stand::Above, "Above the staff"), (Stand::Below, "Below the staff"), (Stand::Stem, "On the stem"), (Stand::Note, "On the note")];
}
/// A sign from `signs.rs`, or one of the user's own.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Sym {
    /// Its name in the SMuFL standard; for the user's own, the name they gave it.
    pub id: String,
    /// The outlines of the user's own symbol, as `art.rs` writes them.
    #[serde(default, skip_serializing_if = "is_def")]
    pub svg: Option<Arc<str>>,
    #[serde(default, skip_serializing_if = "is_def")]
    pub stand: Stand,
    /// Words that say how the notes here are played because of it, as they might stand in a score.
    #[serde(default, skip_serializing_if = "is_def")]
    pub sounds: String,
}
impl Sym {
    /// What it says about the sound, and whether that holds until something else is said.
    pub fn says(&self) -> Option<(&str, bool)> {
        if self.sounds.is_empty() && self.svg.is_none() { crate::signs::says(&self.id) } else { Some((self.sounds.as_str(), false)).filter(|x| !x.0.is_empty()) }
    }
    pub fn name(&self) -> &str {
        if self.svg.is_some() { &self.id } else { crate::signs::sign(&self.id).map_or(&self.id, |s| s.name) }
    }
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Mark {
    pub id: Id,
    pub tick: Tick,
    pub kind: MarkKind,
    #[serde(default, skip_serializing_if = "is_def")]
    pub dx: f32,
    #[serde(default, skip_serializing_if = "is_def")]
    pub dy: f32,
    #[serde(default, skip_serializing_if = "is_def")]
    pub look: Look,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Clef {
    Treble,
    Treble8vb,
    Treble8va,
    Soprano,
    Alto,
    Tenor,
    Bass,
    Bass8vb,
    Percussion,
    Tab,
}
impl Clef {
    pub const PICK: [(Clef, &'static str); 9] = [
        (Clef::Treble, "Treble"),
        (Clef::Bass, "Bass"),
        (Clef::Alto, "Alto"),
        (Clef::Tenor, "Tenor"),
        (Clef::Treble8vb, "Treble, octave down"),
        (Clef::Treble8va, "Treble, octave up"),
        (Clef::Bass8vb, "Bass, octave down"),
        (Clef::Soprano, "Soprano"),
        (Clef::Percussion, "Percussion"),
    ];
    /// Diatonic number of the note on the middle line.
    pub fn middle(&self) -> i32 {
        match self {
            Clef::Treble | Clef::Percussion | Clef::Tab => 34, // B4
            Clef::Treble8vb => 27,
            Clef::Treble8va => 41,
            Clef::Soprano => 32,
            Clef::Alto => 28,
            Clef::Tenor => 26,
            Clef::Bass => 22,
            Clef::Bass8vb => 15,
        }
    }
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct ClefChange {
    pub tick: Tick,
    pub clef: Clef,
}

/// One staff in one bar.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Cell {
    /// Up to four voices. A voice is either empty or exactly fills its bar.
    #[serde(default, skip_serializing_if = "is_def")]
    pub voices: [Vec<Event>; 4],
    #[serde(default, skip_serializing_if = "is_def")]
    pub marks: Vec<Mark>,
    #[serde(default, skip_serializing_if = "is_def")]
    pub clefs: Vec<ClefChange>,
    /// The player changes instrument at the start of this bar.
    #[serde(default, skip_serializing_if = "is_def")]
    pub instr: Option<Instrument>,
    /// Drawn as a one-bar repeat sign.
    #[serde(default, skip_serializing_if = "is_def")]
    pub simile: bool,
    /// `rest`, `change` (the words for a new instrument) and clefs by their tick, as `clef0`.
    #[serde(default, skip_serializing_if = "is_def")]
    pub moved: Moved,
}
impl Cell {
    pub fn is_silent(&self) -> bool {
        self.voices.iter().all(|v| v.iter().all(|e| e.is_rest())) && !self.simile
    }
    pub fn is_blank(&self) -> bool {
        self.is_silent() && self.marks.is_empty() && self.clefs.is_empty() && self.instr.is_none()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub enum Barline {
    #[default]
    Normal,
    Double,
    Final,
    Dashed,
    Tick,
    Short,
    Invisible,
}
impl Barline {
    pub const ALL: [(Barline, &'static str); 7] = [
        (Barline::Normal, "Single"),
        (Barline::Double, "Double"),
        (Barline::Final, "Final"),
        (Barline::Dashed, "Dashed"),
        (Barline::Tick, "Tick"),
        (Barline::Short, "Short"),
        (Barline::Invisible, "Invisible"),
    ];
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Jump {
    Segno,
    Coda,
    ToCoda,
    Fine,
    DaCapo,
    DaCapoFine,
    DaCapoCoda,
    DalSegno,
    DalSegnoFine,
    DalSegnoCoda,
}
impl Jump {
    pub const ALL: [(Jump, &'static str); 10] = [
        (Jump::Segno, "Segno"),
        (Jump::Coda, "Coda"),
        (Jump::ToCoda, "To Coda"),
        (Jump::Fine, "Fine"),
        (Jump::DaCapo, "D.C."),
        (Jump::DaCapoFine, "D.C. al Fine"),
        (Jump::DaCapoCoda, "D.C. al Coda"),
        (Jump::DalSegno, "D.S."),
        (Jump::DalSegnoFine, "D.S. al Fine"),
        (Jump::DalSegnoCoda, "D.S. al Coda"),
    ];
    pub fn text(&self) -> &'static str {
        Self::ALL.iter().find(|x| x.0 == *self).unwrap().1
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Tempo {
    pub id: Id,
    pub tick: Tick,
    pub text: String,
    /// Beats per minute of `beat`.
    pub bpm: f32,
    pub beat: Dur,
    pub show_bpm: bool,
    /// A jazz style, drawn under a rounded bracket.
    #[serde(default, skip_serializing_if = "is_def")]
    pub capsule: bool,
    #[serde(default, skip_serializing_if = "is_def")]
    pub dx: f32,
    #[serde(default, skip_serializing_if = "is_def")]
    pub dy: f32,
    #[serde(default, skip_serializing_if = "is_def")]
    pub look: Look,
}
impl Tempo {
    pub fn quarter_bpm(&self) -> f64 {
        self.bpm as f64 * self.beat.ticks() as f64 / Q as f64
    }
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Rehearsal {
    pub text: String,
    #[serde(default, skip_serializing_if = "is_def")]
    pub dx: f32,
    #[serde(default, skip_serializing_if = "is_def")]
    pub dy: f32,
    #[serde(default, skip_serializing_if = "is_def")]
    pub look: Look,
}

/// What every staff shares in one bar.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Bar {
    #[serde(default, skip_serializing_if = "is_def")]
    pub time: Option<TimeSig>,
    #[serde(default, skip_serializing_if = "is_def")]
    pub key: Option<i8>,
    /// Length of an irregular bar such as a pickup.
    #[serde(default, skip_serializing_if = "is_def")]
    pub len: Option<Tick>,
    #[serde(default, skip_serializing_if = "is_def")]
    pub barline: Barline,
    #[serde(default, skip_serializing_if = "is_def")]
    pub repeat_start: bool,
    /// 0 = no repeat, otherwise how many times the passage is played.
    #[serde(default, skip_serializing_if = "is_def")]
    pub repeat_end: u8,
    #[serde(default, skip_serializing_if = "is_def")]
    pub tempos: Vec<Tempo>,
    #[serde(default, skip_serializing_if = "is_def")]
    pub rehearsal: Option<Rehearsal>,
    #[serde(default, skip_serializing_if = "is_def")]
    pub jumps: Vec<Jump>,
    /// Playback timing inside the beats, from this bar on.
    #[serde(default, skip_serializing_if = "is_def")]
    pub micro: Option<crate::micro::Micro>,
    /// Manual width factor.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub stretch: f32,
    /// `key`, `time`, `number` and jumps by their place in the list, as `jump0`.
    #[serde(default, skip_serializing_if = "is_def")]
    pub moved: Moved,
}
impl Default for Bar {
    fn default() -> Self {
        Bar { time: None, key: None, len: None, barline: Barline::Normal, repeat_start: false, repeat_end: 0, tempos: vec![], rehearsal: None, jumps: vec![], micro: None, stretch: 1.0, moved: Moved::new() }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum SpanKind {
    Slur,
    Cresc,
    Dim,
    Oct8va,
    Oct8vb,
    Oct15ma,
    Oct15mb,
    Pedal,
    Trill,
    GlissWavy,
    GlissLine,
    Rit,
    Accel,
    PalmMute,
    LetRing,
    Volta,
    /// Any words that hold for a while: sul pont., pizz., rasg. …
    Words,
    /// Where the first finger stands, in roman numbers, with C or ½C when it holds down several strings.
    Barre,
    /// An arrow from one way of playing to another: "ord.|sul pont.".
    Change,
    /// A thick line that holds a note for as long as it goes on, with an arrowhead.
    Hold,
    /// The same as a wave.
    Wave,
    /// A wedge that fills up: more and more pressure of the bow, and less and less.
    PressMore,
    PressLess,
    /// A black band from one chord to the next, for clusters that move.
    Band,
}
impl Span {
    /// A hairpin that begins or ends in silence.
    pub fn niente(&self) -> bool {
        matches!(self.kind, SpanKind::Cresc | SpanKind::Dim) && self.text == NIENTE
    }
}
/// The words of a hairpin from or to nothing: the small ring at its point.
pub const NIENTE: &str = "o";
impl SpanKind {
    pub const ALL: [(SpanKind, &'static str); 24] = [
        (SpanKind::Slur, "Slur"),
        (SpanKind::Cresc, "Crescendo"),
        (SpanKind::Dim, "Diminuendo"),
        (SpanKind::Oct8va, "Octave up"),
        (SpanKind::Oct8vb, "Octave down"),
        (SpanKind::Oct15ma, "Two octaves up"),
        (SpanKind::Oct15mb, "Two octaves down"),
        (SpanKind::Pedal, "Pedal"),
        (SpanKind::Trill, "Trill line"),
        (SpanKind::GlissWavy, "Glissando, wavy"),
        (SpanKind::GlissLine, "Glissando, straight"),
        (SpanKind::Rit, "Ritardando"),
        (SpanKind::Accel, "Accelerando"),
        (SpanKind::PalmMute, "Palm mute"),
        (SpanKind::LetRing, "Let ring"),
        (SpanKind::Volta, "Ending"),
        (SpanKind::Words, "Words with a line"),
        (SpanKind::Barre, "Position or barré"),
        (SpanKind::Change, "Change of sound"),
        (SpanKind::Hold, "Held note line"),
        (SpanKind::Wave, "Wavy held line"),
        (SpanKind::PressMore, "More bow pressure"),
        (SpanKind::PressLess, "Less bow pressure"),
        (SpanKind::Band, "Cluster band"),
    ];
    pub fn name(&self) -> &'static str {
        Self::ALL.iter().find(|x| x.0 == *self).unwrap().1
    }
    /// Joins one note to another, and needs both.
    pub fn joins(&self) -> bool {
        matches!(self, SpanKind::Slur | SpanKind::GlissLine | SpanKind::GlissWavy | SpanKind::Band)
    }
    /// Shown once for the whole system, whichever part is being looked at.
    pub fn system(&self) -> bool {
        matches!(self, SpanKind::Volta | SpanKind::Rit | SpanKind::Accel)
    }
}
/// The shape given to a line by dragging its ends, in staff spaces.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Bend {
    /// Sideways and down, for the beginning and the end.
    pub a: [f32; 2],
    pub b: [f32; 2],
    /// How much further a slur bulges.
    pub arc: f32,
    /// The two ends of a glissando where it stands on tablature.
    #[serde(skip_serializing_if = "is_def")]
    pub tab: [[f32; 2]; 2],
}
/// A line between two positions. `t1` is the start of the last note covered.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Span {
    pub id: Id,
    pub kind: SpanKind,
    pub staff: Id,
    pub b0: usize,
    pub t0: Tick,
    pub b1: usize,
    pub t1: Tick,
    #[serde(default, skip_serializing_if = "is_def")]
    pub voice: u8,
    #[serde(default, skip_serializing_if = "is_def")]
    pub text: String,
    /// 1 above, -1 below, 0 automatic.
    #[serde(default, skip_serializing_if = "is_def")]
    pub side: i8,
    #[serde(default, skip_serializing_if = "is_def")]
    pub dx: f32,
    #[serde(default, skip_serializing_if = "is_def")]
    pub dy: f32,
    #[serde(default, skip_serializing_if = "is_def")]
    pub bend: Bend,
}

// ---------------------------------------------------------------- players and staves

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Instrument {
    pub key: String,
    pub name: String,
    pub abbr: String,
    /// General MIDI program, 0-based. 128 means the drum kit.
    pub program: u8,
    /// Written pitch to sounding pitch: staff steps, semitones.
    pub trans: (i8, i8),
    pub lo: u8,
    pub hi: u8,
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Player {
    pub id: Id,
    pub instr: Instrument,
    pub family: String,
    #[serde(default = "one")]
    pub volume: f32,
    #[serde(default, skip_serializing_if = "is_def")]
    pub pan: f32,
    #[serde(default, skip_serializing_if = "is_def")]
    pub mute: bool,
    #[serde(default, skip_serializing_if = "is_def")]
    pub solo: bool,
    /// The instrument of Loba Cero that plays this: empty for one that suits, `-` for Lobo Sounds,
    /// else its folder, and after a bar who of its people.
    #[serde(default, skip_serializing_if = "is_def")]
    pub loba: String,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum StaffKind {
    Standard,
    Percussion,
    Tab,
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Staff {
    pub id: Id,
    pub player: Id,
    pub kind: StaffKind,
    pub lines: u8,
    pub clef: Clef,
    /// Open strings from the highest, as MIDI numbers.
    #[serde(default, skip_serializing_if = "is_def")]
    pub tuning: Vec<u8>,
    /// Fine tuning of each string in hundredths of a half step; empty when there is none.
    #[serde(default, skip_serializing_if = "is_def")]
    pub cents: Vec<i16>,
    /// Fret the capo sits on, 0 for none. Not counted in `tuning`.
    #[serde(default, skip_serializing_if = "is_def")]
    pub capo: u8,
    /// Every string sounds until it is played again.
    #[serde(default, skip_serializing_if = "is_def")]
    pub ring: bool,
    /// What the page says about the tuning.
    #[serde(default, skip_serializing_if = "is_def")]
    pub tune_text: crate::tunings::TuneText,
    /// Shows the music of another staff (linked tablature).
    #[serde(default, skip_serializing_if = "is_def")]
    pub mirror: Option<Id>,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub size: f32,
    /// An ossia is only visible in this range of bars, end excluded.
    #[serde(default, skip_serializing_if = "is_def")]
    pub ossia: Option<(usize, usize)>,
    #[serde(default, skip_serializing_if = "is_def")]
    pub hidden: bool,
    /// Extra room above, in staff spaces.
    #[serde(default, skip_serializing_if = "is_def")]
    pub extra_gap: f32,
    pub cells: Vec<Arc<Cell>>,
}

// ---------------------------------------------------------------- layout settings

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Break {
    System,
    Page,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Names {
    Full,
    Short,
    None,
}
/// Page set-up. The full score and every part own one, which is why a part can be laid out
/// differently while its music stays shared.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PageSetup {
    pub w: f32,
    pub h: f32,
    /// top, right, bottom, left in mm
    pub margins: [f32; 4],
    /// Height of a five-line staff in mm.
    pub staff_mm: f32,
    /// Between staves, in spaces.
    pub staff_gap: f32,
    /// Between systems, in spaces.
    pub system_gap: f32,
    pub names_first: Names,
    pub names_next: Names,
    pub hide_empty: bool,
    pub multirest: bool,
    pub justify: bool,
    /// Breaks after a bar.
    pub breaks: BTreeMap<usize, Break>,
    /// Last bar of a passage made into one system or one page: it is squeezed rather than split.
    #[serde(skip_serializing_if = "is_def")]
    pub whole: BTreeMap<usize, Break>,
    /// Room added above staves by hand, in spaces: a bar of the system, then the staff.
    #[serde(skip_serializing_if = "is_def")]
    pub gaps: BTreeMap<usize, BTreeMap<Id, f32>>,
    /// The same in the continuous view, which is one long system.
    #[serde(skip_serializing_if = "is_def")]
    pub gaps_strip: BTreeMap<Id, f32>,
    /// Edges of systems moved by hand, by their first bar.
    #[serde(skip_serializing_if = "is_def")]
    pub edges: BTreeMap<usize, Edges>,
    /// Bars laid out with extra care by "Organise layout": comfortable lines, air between families
    /// and between systems, dynamics on one level.
    #[serde(skip_serializing_if = "is_def")]
    pub neat: BTreeSet<usize>,
    /// Last bars of pages that end at a break and still spread their systems, as a full page does.
    #[serde(skip_serializing_if = "is_def")]
    pub spread: BTreeSet<usize>,
}
/// How far the ends of a system stand in from the margins, in spaces.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Edges {
    pub left: f32,
    /// None while the right end was not touched.
    pub right: Option<f32>,
}
impl PageSetup {
    /// Whether any of these bars were organised.
    pub fn is_neat(&self, b0: usize, b1: usize) -> bool {
        self.neat.range(b0..b1.max(b0)).next().is_some()
    }
    /// Room added by hand above a staff in the system of these bars.
    pub fn gap(&self, b0: usize, b1: usize, staff: Id) -> f32 {
        self.gaps.range(b0..b1.max(b0)).find_map(|g| g.1.get(&staff)).copied().unwrap_or(0.0)
    }
}
impl Default for PageSetup {
    fn default() -> Self {
        PageSetup {
            w: 210.0,
            h: 297.0,
            margins: [15.0, 13.0, 15.0, 15.0],
            staff_mm: 7.0,
            staff_gap: 5.0,
            system_gap: 12.0,
            names_first: Names::Full,
            names_next: Names::Short,
            hide_empty: false,
            multirest: false,
            justify: true,
            breaks: BTreeMap::new(),
            whole: BTreeMap::new(),
            gaps: BTreeMap::new(),
            gaps_strip: BTreeMap::new(),
            edges: BTreeMap::new(),
            neat: BTreeSet::new(),
            spread: BTreeSet::new(),
        }
    }
}

/// House style, in staff spaces unless noted.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    pub text_font: String,
    /// Looks chosen for whole kinds of text, by the names in `texts.rs`.
    #[serde(skip_serializing_if = "is_def")]
    pub fonts: BTreeMap<String, Look>,
    pub spacing: f32,
    pub acc_gap: f32,
    pub acc_note_gap: f32,
    pub dot_gap: f32,
    pub dot_rest_gap: f32,
    pub dot_between: f32,
    pub stem_len: f32,
    pub stem_w: f32,
    pub staff_line_w: f32,
    pub beam_w: f32,
    pub barline_w: f32,
    pub slur_w: f32,
    pub title_pt: f32,
    pub text_scale: f32,
    pub avoid_collisions: bool,
    pub bar_numbers: bool,
    pub cautionary: bool,
    /// Quarter tones are written with arrows instead of the signs of Stein and Zimmermann.
    #[serde(skip_serializing_if = "is_def")]
    pub quarter_arrows: bool,
    /// Intervals smaller than a quarter tone say their cents over the sign.
    pub cents: bool,
    /// H and P over hammer-ons and pull-offs on tablature.
    pub hp_letters: bool,
    /// Natural harmonics are written where the string is touched, not where they sound.
    pub harm_touch: bool,
}
impl Default for Style {
    fn default() -> Self {
        Style {
            text_font: "PT Serif".into(),
            fonts: BTreeMap::new(),
            spacing: 1.0,
            acc_gap: 0.13,
            acc_note_gap: 0.28,
            dot_gap: 0.5,
            dot_rest_gap: 0.25,
            dot_between: 0.6,
            stem_len: 3.5,
            stem_w: 0.12,
            staff_line_w: 0.13,
            beam_w: 0.5,
            barline_w: 0.16,
            slur_w: 0.22,
            title_pt: 22.0,
            text_scale: 1.0,
            avoid_collisions: true,
            bar_numbers: true,
            cautionary: true,
            quarter_arrows: false,
            cents: true,
            hp_letters: true,
            harm_touch: false,
        }
    }
}

/// A linked part: a window onto some players of the score with its own page set-up.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Part {
    pub id: Id,
    pub name: String,
    pub players: Vec<Id>,
    pub setup: PageSetup,
    #[serde(default, skip_serializing_if = "is_def")]
    pub own: crate::own::Own,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Meta {
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default)]
    pub composer: String,
    #[serde(default)]
    pub lyricist: String,
    #[serde(default)]
    pub copyright: String,
    /// Title and the like by number, `0` to `4`, and names of staves as `name` and the staff's id.
    #[serde(default, skip_serializing_if = "is_def")]
    pub moved: Moved,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Score {
    /// Sound or video of this music, to practise with.
    #[serde(default, skip_serializing_if = "is_def")]
    pub recording: Recording,
    pub meta: Meta,
    pub players: Vec<Player>,
    pub staves: Vec<Staff>,
    pub bars: Vec<Arc<Bar>>,
    #[serde(default)]
    pub spans: Vec<Span>,
    #[serde(default)]
    pub setup: PageSetup,
    #[serde(default)]
    pub style: Style,
    #[serde(default)]
    pub parts: Vec<Part>,
    /// Show sounding pitch instead of what transposing players read.
    #[serde(default)]
    pub concert: bool,
    /// The part whose own bars and lines stand in the staves at the moment. Never in a file.
    #[serde(skip)]
    pub placed: Option<Id>,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Recording {
    /// The sound file; a name alone is beside the score.
    pub path: String,
    /// Address of a video.
    pub link: String,
    /// Where bars begin in it: the place of the bar in playing order, and seconds.
    pub marks: Vec<(usize, f64)>,
}

impl Score {
    pub fn staff_ix(&self, id: Id) -> Option<usize> {
        self.staves.iter().position(|s| s.id == id)
    }
    pub fn player(&self, id: Id) -> Option<&Player> {
        self.players.iter().find(|p| p.id == id)
    }
    pub fn player_of(&self, staff: usize) -> &Player {
        let id = self.staves[staff].player;
        self.players.iter().find(|p| p.id == id).expect("every staff belongs to a player")
    }
    /// The staff that owns the music shown on `staff`.
    pub fn source(&self, staff: usize) -> usize {
        self.staves[staff].mirror.and_then(|id| self.staff_ix(id)).unwrap_or(staff)
    }
    pub fn cell(&self, staff: usize, bar: usize) -> &Cell {
        &self.staves[self.source(staff)].cells[bar]
    }
    pub fn cell_mut(&mut self, staff: usize, bar: usize) -> &mut Cell {
        let s = self.source(staff);
        Arc::make_mut(&mut self.staves[s].cells[bar])
    }
    pub fn bar_mut(&mut self, bar: usize) -> &mut Bar {
        Arc::make_mut(&mut self.bars[bar])
    }
    pub fn time_at(&self, bar: usize) -> TimeSig {
        self.bars[..=bar.min(self.bars.len() - 1)].iter().rev().find_map(|b| b.time).unwrap_or(TimeSig::new(4, 4))
    }
    pub fn key_at(&self, bar: usize) -> i8 {
        self.bars[..=bar.min(self.bars.len() - 1)].iter().rev().find_map(|b| b.key).unwrap_or(0)
    }
    pub fn bar_len(&self, bar: usize) -> Tick {
        self.bars[bar].len.unwrap_or_else(|| self.time_at(bar).ticks())
    }
    pub fn clef_at(&self, staff: usize, bar: usize, tick: Tick) -> Clef {
        let st = &self.staves[self.source(staff)];
        if self.staves[staff].kind == StaffKind::Tab {
            return Clef::Tab;
        }
        for b in (0..=bar).rev() {
            for c in st.cells[b].clefs.iter().rev() {
                if b < bar || c.tick <= tick {
                    return c.clef;
                }
            }
        }
        st.clef
    }
    pub fn instr_at(&self, staff: usize, bar: usize) -> &Instrument {
        let st = &self.staves[self.source(staff)];
        st.cells[..=bar].iter().rev().find_map(|c| c.instr.as_ref()).unwrap_or(&self.player_of(staff).instr)
    }
    /// Sounding→written shift for an instrument in a concert key, and the written key.
    pub fn written_shift(instr: &Instrument, key: i8) -> (i32, i32, i8) {
        let (mut d, c) = (-(instr.trans.0 as i32), -(instr.trans.1 as i32));
        let mut k = key as i32 + c * 7 - d * 12;
        while k > 7 {
            k -= 12;
            d += 1;
        }
        while k < -7 {
            k += 12;
            d -= 1;
        }
        (d, c, k as i8)
    }
    /// Shift in force on a staff, honouring the concert-pitch switch. Percussion never shifts.
    pub fn shift_at(&self, staff: usize, bar: usize) -> (i32, i32, i8) {
        let key = self.key_at(bar);
        if self.concert || self.staves[staff].kind != StaffKind::Standard {
            // Octave instruments keep their octave even in a concert-pitch score.
            let t = self.instr_at(staff, bar).trans;
            if self.staves[staff].kind == StaffKind::Standard && t.0 % 7 == 0 {
                return (-(t.0 as i32), -(t.1 as i32), key);
            }
            return (0, 0, key);
        }
        Self::written_shift(&self.read_as(staff, self.instr_at(staff, bar)), key)
    }
    pub fn staves_of(&self, players: &[Id]) -> Vec<usize> {
        (0..self.staves.len()).filter(|&i| players.contains(&self.staves[i].player)).collect()
    }
    /// Absolute position of a bar in ticks from the start of the score.
    pub fn bar_start(&self, bar: usize) -> Tick {
        let mut t = 0;
        let mut ts = TimeSig::new(4, 4);
        for b in &self.bars[..bar] {
            if let Some(n) = b.time {
                ts = n;
            }
            t += b.len.unwrap_or(ts.ticks());
        }
        t
    }
    pub fn find_event(&self, staff: usize, bar: usize, voice: usize, id: Id) -> Option<(Tick, &Event)> {
        let mut t = 0;
        for e in self.cell(staff, bar).voices.get(voice)? {
            if e.id == id {
                return Some((t, e));
            }
            t += e.ticks();
        }
        None
    }
    pub fn event_mut(&mut self, staff: usize, bar: usize, voice: usize, id: Id) -> Option<&mut Event> {
        self.cell_mut(staff, bar).voices.get_mut(voice)?.iter_mut().find(|e| e.id == id)
    }
    pub fn note_count(&self) -> usize {
        self.staves.iter().flat_map(|s| s.cells.iter()).flat_map(|c| c.voices.iter()).flatten().map(|e| e.notes.len()).sum()
    }
}

// ---------------------------------------------------------------- instrument catalogue

pub struct Def {
    pub key: &'static str,
    pub name: &'static str,
    pub abbr: &'static str,
    pub family: &'static str,
    pub program: u8,
    pub trans: (i8, i8),
    pub clefs: &'static [Clef],
    pub lo: u8,
    pub hi: u8,
}
use Clef::*;
const fn d(key: &'static str, name: &'static str, abbr: &'static str, family: &'static str, program: u8, trans: (i8, i8), clefs: &'static [Clef], lo: u8, hi: u8) -> Def {
    Def { key, name, abbr, family, program, trans, clefs, lo, hi }
}
/// Families in score order.
pub const FAMILIES: [&str; 9] = ["Woodwind", "Brass", "Percussion", "Tuned percussion", "Guitar", "Voice", "Keyboard", "Strings", "Other"];
pub static CATALOG: &[Def] = &[
    d("piccolo", "Piccolo", "Picc.", "Woodwind", 72, (7, 12), &[Treble], 74, 108),
    d("flute", "Flute", "Fl.", "Woodwind", 73, (0, 0), &[Treble], 60, 98),
    d("alto-flute", "Alto Flute", "A. Fl.", "Woodwind", 73, (-3, -5), &[Treble], 55, 91),
    d("oboe", "Oboe", "Ob.", "Woodwind", 68, (0, 0), &[Treble], 58, 91),
    d("cor-anglais", "Cor Anglais", "C. A.", "Woodwind", 69, (-4, -7), &[Treble], 52, 81),
    d("clarinet-bb", "Clarinet in Bb", "Cl.", "Woodwind", 71, (-1, -2), &[Treble], 50, 94),
    d("clarinet-a", "Clarinet in A", "Cl.", "Woodwind", 71, (-2, -3), &[Treble], 49, 93),
    d("clarinet-eb", "Clarinet in Eb", "Eb Cl.", "Woodwind", 71, (2, 3), &[Treble], 55, 99),
    d("bass-clarinet", "Bass Clarinet", "B. Cl.", "Woodwind", 71, (-8, -14), &[Treble], 38, 77),
    d("bassoon", "Bassoon", "Bsn.", "Woodwind", 70, (0, 0), &[Bass], 34, 75),
    d("contrabassoon", "Contrabassoon", "Cbsn.", "Woodwind", 70, (-7, -12), &[Bass], 22, 53),
    d("soprano-sax", "Soprano Saxophone", "S. Sax.", "Woodwind", 64, (-1, -2), &[Treble], 56, 88),
    d("alto-sax", "Alto Saxophone", "A. Sax.", "Woodwind", 65, (-5, -9), &[Treble], 49, 81),
    d("tenor-sax", "Tenor Saxophone", "T. Sax.", "Woodwind", 66, (-8, -14), &[Treble], 44, 76),
    d("baritone-sax", "Baritone Saxophone", "B. Sax.", "Woodwind", 67, (-12, -21), &[Treble], 36, 69),
    d("recorder", "Recorder", "Rec.", "Woodwind", 74, (0, 0), &[Treble], 72, 98),
    d("horn-f", "Horn in F", "Hn.", "Brass", 60, (-4, -7), &[Treble], 34, 77),
    d("trumpet-bb", "Trumpet in Bb", "Tpt.", "Brass", 56, (-1, -2), &[Treble], 52, 82),
    d("trumpet-c", "Trumpet in C", "Tpt.", "Brass", 56, (0, 0), &[Treble], 54, 84),
    d("soprano-cornet", "Soprano Cornet in Eb", "Sop. Cor.", "Brass", 56, (2, 3), &[Treble], 57, 87),
    d("cornet-bb", "Cornet in Bb", "Cor.", "Brass", 56, (-1, -2), &[Treble], 52, 82),
    d("flugelhorn", "Flugelhorn", "Flug.", "Brass", 56, (-1, -2), &[Treble], 52, 80),
    d("tenor-horn", "Tenor Horn in Eb", "T. Hn.", "Brass", 60, (-5, -9), &[Treble], 45, 75),
    d("baritone-horn", "Baritone in Bb", "Bar.", "Brass", 58, (-8, -14), &[Treble], 40, 70),
    d("trombone", "Trombone", "Tbn.", "Brass", 57, (0, 0), &[Bass], 40, 72),
    d("bass-trombone", "Bass Trombone", "B. Tbn.", "Brass", 57, (0, 0), &[Bass], 34, 67),
    d("euphonium", "Euphonium", "Euph.", "Brass", 58, (0, 0), &[Bass], 34, 70),
    d("tuba", "Tuba", "Tba.", "Brass", 58, (0, 0), &[Bass], 26, 65),
    d("timpani", "Timpani", "Timp.", "Percussion", 47, (0, 0), &[Bass], 38, 57),
    d("drum-kit", "Drum Kit", "Dr.", "Percussion", 128, (0, 0), &[Percussion], 35, 81),
    d("snare", "Snare Drum", "S. D.", "Percussion", 128, (0, 0), &[Percussion], 35, 81),
    d("percussion", "Percussion", "Perc.", "Percussion", 128, (0, 0), &[Percussion], 35, 81),
    d("glockenspiel", "Glockenspiel", "Glock.", "Tuned percussion", 9, (14, 24), &[Treble], 79, 108),
    d("xylophone", "Xylophone", "Xyl.", "Tuned percussion", 13, (7, 12), &[Treble], 65, 108),
    d("vibraphone", "Vibraphone", "Vib.", "Tuned percussion", 11, (0, 0), &[Treble], 53, 89),
    d("marimba", "Marimba", "Mar.", "Tuned percussion", 12, (0, 0), &[Treble, Bass], 36, 96),
    d("tubular-bells", "Tubular Bells", "T. B.", "Tuned percussion", 14, (0, 0), &[Treble], 60, 77),
    d("guitar", "Classical Guitar", "Gtr.", "Guitar", 24, (-7, -12), &[Treble, Tab], 40, 83),
    d("guitar-tab", "Acoustic Guitar", "Gtr.", "Guitar", 25, (-7, -12), &[Treble, Tab], 40, 86),
    d("electric-guitar", "Electric Guitar", "E. Gtr.", "Guitar", 27, (-7, -12), &[Treble, Tab], 40, 88),
    d("tab-only", "Guitar, tablature only", "Tab", "Guitar", 25, (0, 0), &[Tab], 40, 86),
    d("bass-guitar", "Electric Bass", "Bass", "Guitar", 33, (-7, -12), &[Bass, Tab], 28, 67),
    d("ukulele", "Ukulele", "Uke.", "Guitar", 24, (0, 0), &[Treble, Tab], 60, 84),
    d("banjo", "Banjo", "Bjo.", "Guitar", 105, (0, 0), &[Treble], 48, 84),
    d("mandolin", "Mandolin", "Mdn.", "Guitar", 25, (0, 0), &[Treble], 55, 93),
    d("soprano", "Soprano", "S.", "Voice", 52, (0, 0), &[Treble], 60, 84),
    d("mezzo", "Mezzo-soprano", "M.", "Voice", 52, (0, 0), &[Treble], 57, 81),
    d("alto", "Alto", "A.", "Voice", 52, (0, 0), &[Treble], 53, 77),
    d("tenor", "Tenor", "T.", "Voice", 52, (0, 0), &[Treble8vb], 47, 72),
    d("baritone", "Baritone", "Bar.", "Voice", 52, (0, 0), &[Bass], 43, 67),
    d("bass", "Bass", "B.", "Voice", 52, (0, 0), &[Bass], 40, 64),
    d("solo-voice", "Voice", "V.", "Voice", 53, (0, 0), &[Treble], 53, 84),
    d("piano", "Piano", "Pno.", "Keyboard", 0, (0, 0), &[Treble, Bass], 21, 108),
    d("electric-piano", "Electric Piano", "E. Pno.", "Keyboard", 4, (0, 0), &[Treble, Bass], 28, 103),
    d("harpsichord", "Harpsichord", "Hpsd.", "Keyboard", 6, (0, 0), &[Treble, Bass], 29, 89),
    d("celesta", "Celesta", "Cel.", "Keyboard", 8, (7, 12), &[Treble, Bass], 60, 108),
    d("organ", "Organ", "Org.", "Keyboard", 19, (0, 0), &[Treble, Bass, Bass], 36, 96),
    d("accordion", "Accordion", "Acc.", "Keyboard", 21, (0, 0), &[Treble, Bass], 41, 93),
    d("synth", "Synthesizer", "Syn.", "Keyboard", 81, (0, 0), &[Treble, Bass], 21, 108),
    d("violin-1", "Violin I", "Vln. I", "Strings", 48, (0, 0), &[Treble], 55, 100),
    d("violin-2", "Violin II", "Vln. II", "Strings", 48, (0, 0), &[Treble], 55, 96),
    d("violin", "Violin", "Vln.", "Strings", 40, (0, 0), &[Treble], 55, 103),
    d("viola", "Viola", "Vla.", "Strings", 41, (0, 0), &[Alto], 48, 91),
    d("cello", "Cello", "Vc.", "Strings", 42, (0, 0), &[Bass], 36, 81),
    d("double-bass", "Double Bass", "Db.", "Strings", 43, (-7, -12), &[Bass], 28, 67),
    d("upright-bass", "Upright Bass", "Bass", "Strings", 32, (-7, -12), &[Bass], 28, 67),
    d("harp", "Harp", "Hp.", "Strings", 46, (0, 0), &[Treble, Bass], 24, 103),
    d("lead", "Lead sheet", "", "Other", 0, (0, 0), &[Treble], 48, 96),
    d("bagpipe", "Bagpipe", "Bag.", "Other", 109, (0, 0), &[Treble], 67, 81),
];
pub fn def(key: &str) -> Option<&'static Def> {
    CATALOG.iter().find(|x| x.key == key)
}
impl Def {
    pub fn instrument(&self) -> Instrument {
        Instrument { key: self.key.into(), name: self.name.replace(" with tablature", "").replace(", tablature only", ""), abbr: self.abbr.into(), program: self.program, trans: self.trans, lo: self.lo, hi: self.hi }
    }
}
pub const GUITAR_TUNING: [u8; 6] = [64, 59, 55, 50, 45, 40];
pub const BASS_TUNING: [u8; 4] = [43, 38, 33, 28];
/// The fourth string of a ukulele is higher than the third.
pub const UKULELE_TUNING: [u8; 4] = [69, 64, 60, 67];
/// The open strings an instrument starts with, or none when it has no frets VillaWolf knows.
pub fn open_strings(key: &str) -> Option<&'static [u8]> {
    Some(match key {
        "guitar" | "guitar-tab" | "electric-guitar" | "tab-only" => &GUITAR_TUNING,
        "bass-guitar" => &BASS_TUNING,
        "ukulele" => &UKULELE_TUNING,
        _ => return None,
    })
}
/// Which staves a fretted instrument shows. The music is the same in all three.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FretView {
    Both,
    Tab,
    Notation,
}

/// Named sounds the built-in synthesizer offers, as General MIDI programs.
pub const SOUNDS: &[(u8, &str)] = &[
    (0, "Piano"), (4, "Electric piano"), (6, "Harpsichord"), (8, "Celesta"), (9, "Glockenspiel"), (11, "Vibraphone"), (12, "Marimba"), (13, "Xylophone"), (14, "Tubular bells"),
    (19, "Church organ"), (21, "Accordion"), (24, "Nylon guitar"), (25, "Steel guitar"), (27, "Electric guitar"), (29, "Overdriven guitar"), (32, "Upright bass"), (33, "Electric bass"), (40, "Violin"), (41, "Viola"), (42, "Cello"),
    (43, "Double bass"), (45, "Pizzicato strings"), (46, "Harp"), (47, "Timpani"), (48, "String section"), (52, "Choir"), (53, "Solo voice"), (56, "Trumpet"), (57, "Trombone"), (58, "Tuba"), (60, "Horn"),
    (64, "Soprano sax"), (65, "Alto sax"), (66, "Tenor sax"), (67, "Baritone sax"), (68, "Oboe"), (69, "Cor anglais"), (70, "Bassoon"), (71, "Clarinet"), (72, "Piccolo"), (73, "Flute"), (74, "Recorder"),
    (81, "Synth lead"), (105, "Banjo"), (109, "Bagpipe"), (128, "Drum kit"),
];

/// Where the hi-hat stands on a drum staff.
pub const HAT: i32 = 39;
/// Percussion map: written pitch (diatonic number) and head → General MIDI drum.
pub const DRUMS: &[(i32, Head, u8, &str)] = &[
    (29, Head::Cross, 44, "Hi-hat, foot"),
    (31, Head::Normal, 36, "Bass drum"),
    (32, Head::Normal, 41, "Floor tom, low"),
    (33, Head::Normal, 43, "Floor tom"),
    (34, Head::Normal, 47, "Low tom"),
    (35, Head::Normal, 38, "Snare"),
    (35, Head::Cross, 37, "Side stick"),
    (36, Head::Normal, 48, "Mid tom"),
    (37, Head::Normal, 50, "High tom"),
    (38, Head::Cross, 51, "Ride"),
    (38, Head::Diamond, 53, "Ride bell"),
    (39, Head::Cross, 42, "Hi-hat, closed"),
    (39, Head::CircleX, 46, "Hi-hat, open"),
    (40, Head::Cross, 49, "Crash"),
    (41, Head::Cross, 55, "Splash"),
    (37, Head::Triangle, 56, "Cowbell"),
    (41, Head::Triangle, 81, "Triangle"),
];
pub fn drum_midi(p: &Pitch, h: Head) -> u8 {
    let d = p.diatonic();
    DRUMS.iter().find(|x| x.0 == d && x.1 == h).or_else(|| DRUMS.iter().min_by_key(|x| ((x.0 - d).abs(), (x.1 != h) as i32))).unwrap().2
}
/// The usual notehead for a line or space of a drum staff.
pub fn drum_head(d: i32) -> Head {
    DRUMS.iter().find(|x| x.0 == d).map(|x| x.1).unwrap_or(if d >= 38 { Head::Cross } else { Head::Normal })
}
pub fn drum_from_midi(m: u8) -> (Pitch, Head) {
    let alias = match m { 35 => 36, 40 => 38, 45 => 47, 52 | 57 => 49, 59 => 51, x => x };
    let x = DRUMS.iter().find(|x| x.2 == alias).unwrap_or(&DRUMS[5]);
    (Pitch::from_diatonic(x.0, 0), x.1)
}
