//! What a player does to a string: bends, slides, harmonics, vibrato and the rest. Kept with the
//! note or the chord it belongs to, so notation, tablature and playback read the same thing.

use serde::{Deserialize, Serialize};

/// How far the string is bent while it sounds: (part of the length, half steps), in order.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(from = "CurveFile")]
pub struct Curve(pub Vec<(f32, f32)>);
/// VillaWolf 0.4 kept only the half steps.
#[derive(Deserialize)]
#[serde(untagged)]
enum CurveFile {
    Old(u8),
    Points(Vec<(f32, f32)>),
}
impl From<CurveFile> for Curve {
    fn from(f: CurveFile) -> Curve {
        match f {
            CurveFile::Old(n) => Curve::up(n as f32),
            CurveFile::Points(p) => Curve(p),
        }
    }
}
impl Curve {
    /// An ordinary bend: struck, then pushed up.
    pub fn up(half_steps: f32) -> Curve {
        if half_steps == 0.0 {
            return Curve::default();
        }
        Curve(vec![(0.0, 0.0), (0.5, half_steps)])
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// The point furthest from the plain note.
    pub fn peak(&self) -> f32 {
        self.0.iter().map(|p| p.1).fold(0.0, |a, b| if b.abs() > a.abs() { b } else { a })
    }
    /// In order, without steps that change nothing.
    pub fn tidy(mut self) -> Curve {
        self.0.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.0.dedup();
        // A point on the straight way between its neighbours says nothing.
        let mut i = 1;
        while i + 1 < self.0.len() {
            let (a, p, b) = (self.0[i - 1], self.0[i], self.0[i + 1]);
            if b.0 > a.0 && (a.1 + (b.1 - a.1) * (p.0 - a.0) / (b.0 - a.0) - p.1).abs() < 0.01 {
                self.0.remove(i);
            } else {
                i += 1;
            }
        }
        while self.0.len() > 1 && self.0[self.0.len() - 2].1 == self.0[self.0.len() - 1].1 {
            self.0.pop();
        }
        if self.0.iter().all(|p| p.1.abs() < 0.01) {
            self.0.clear();
        }
        self
    }
}

/// A slide into the next note.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
#[serde(from = "SlideFile")]
pub enum Slide {
    #[default]
    No,
    /// The second note isn't struck again.
    Legato,
    /// It is.
    Shift,
    /// Like `Legato`, but the finger moves without being heard.
    Finger,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum SlideFile {
    Old(bool),
    Name(String),
}
impl From<SlideFile> for Slide {
    fn from(f: SlideFile) -> Slide {
        match f {
            SlideFile::Old(false) => Slide::No,
            SlideFile::Old(true) => Slide::Shift,
            SlideFile::Name(n) if n == "Legato" => Slide::Legato,
            SlideFile::Name(n) if n == "Shift" => Slide::Shift,
            SlideFile::Name(n) if n == "Finger" => Slide::Finger,
            SlideFile::Name(_) => Slide::No,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub enum HarmKind {
    #[default]
    No,
    /// An open string touched at `node`. The note is the one at that fret.
    Natural,
    /// The note is stopped and touched `node` frets above.
    Artificial,
    Pinch,
    /// The finger taps the string `node` frets above.
    Tapped,
    Semi,
    Feedback,
}
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Harm {
    pub kind: HarmKind,
    /// Frets from the open or stopped string to where it is touched.
    pub node: f32,
}
/// (frets above the string's end, half steps the harmonic lies above it)
pub const NODES: [(f32, i32); 13] = [(12.0, 12), (7.0, 19), (19.0, 19), (5.0, 24), (24.0, 24), (4.0, 28), (9.0, 28), (16.0, 28), (3.2, 31), (2.7, 34), (2.3, 36), (15.0, 31), (28.0, 28)];
impl Harm {
    /// Half steps from the note as written to the sound.
    pub fn lift(&self) -> i32 {
        if self.node == 0.0 {
            return if self.kind == HarmKind::No || self.kind == HarmKind::Semi { 0 } else { 12 };
        }
        let over = NODES.iter().min_by(|a, b| (a.0 - self.node).abs().total_cmp(&(b.0 - self.node).abs())).unwrap().1;
        match self.kind {
            HarmKind::No | HarmKind::Semi => 0,
            HarmKind::Natural => over - self.node.round() as i32,
            _ => over,
        }
    }
}

/// How the right hand sets the string going, where it isn't plain plucking.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub enum Strike {
    #[default]
    No,
    Tap,
    Slap,
    Pop,
}
/// What belongs to a whole chord.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Play {
    #[serde(skip_serializing_if = "same")]
    pub strike: Strike,
    /// The whammy bar.
    #[serde(skip_serializing_if = "same")]
    pub whammy: Curve,
    /// Strummed: 1 from the lowest string up, -1 from the highest down.
    #[serde(skip_serializing_if = "same")]
    pub brush: i8,
    #[serde(skip_serializing_if = "same")]
    pub rasg: bool,
    /// Volume swell: 1 in, -1 out, 2 in and out.
    #[serde(skip_serializing_if = "same")]
    pub fade: i8,
    /// Wah pedal: 1 open, -1 closed.
    #[serde(skip_serializing_if = "same")]
    pub wah: i8,
    /// Pick scrape: 1 up, -1 down.
    #[serde(skip_serializing_if = "same")]
    pub scrape: i8,
}
fn same<T: Default + PartialEq>(t: &T) -> bool {
    *t == T::default()
}
