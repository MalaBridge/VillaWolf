//! MuseScore scores, `.mscz` and `.mscx`, versions 1 to 4. Written from the files themselves.
//!
//! The notes are rewritten as MusicXML and go through `musicxml::import`, which fills bars, groups
//! tuplets and finds instruments. Everything that doesn't hang on the rhythm (lines, words, keys,
//! repeats) is then put straight into the score.

use crate::model::*;
use roxmltree::{Document, Node};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::io::Read;

type N<'a> = Node<'a, 'a>;
type Said = BTreeMap<&'static str, usize>;
const WHOLE: i64 = 4 * Q;
const SIGNS: &str = "Some rarely used signs have no equivalent here yet and were skipped";

fn kid<'a>(n: N<'a>, t: &str) -> Option<N<'a>> {
    n.children().find(|c| c.has_tag_name(t))
}
fn kids<'a>(n: N<'a>, t: &'static str) -> impl Iterator<Item = N<'a>> {
    n.children().filter(move |c| c.has_tag_name(t))
}
fn txt<'a>(n: N<'a>, t: &str) -> Option<&'a str> {
    kid(n, t).and_then(|c| c.text()).map(str::trim).filter(|t| !t.is_empty())
}
fn num<T: std::str::FromStr>(n: N, t: &str) -> Option<T> {
    txt(n, t).and_then(|t| t.parse().ok())
}
fn say(said: &mut Said, what: &'static str) {
    *said.entry(what).or_default() += 1;
}
/// "3/8" of a whole note, in ticks.
fn frac(t: &str) -> Option<i64> {
    let (a, b) = t.trim().split_once('/')?;
    let (a, b): (i64, i64) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
    (b > 0 && b < 1_000_000 && a.abs() < 100_000_000).then(|| (a as i128 * WHOLE as i128 / b as i128) as i64)
}
fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o += "&amp;",
            '<' => o += "&lt;",
            '>' => o += "&gt;",
            '"' => o += "&quot;",
            c if (c as u32) < 32 => o.push(' '),
            c => o.push(c),
        }
    }
    o
}

// ---------------------------------------------------------------- words

/// Notes inside a text, as signs of our own until the metronome mark is understood.
const NOTE_SIGN: u32 = 0xF000;

fn sym(name: &str) -> String {
    let base = [("DoubleWhole", -1), ("Whole", 0), ("Half", 1), ("Quarter", 2), ("8th", 3), ("16th", 4), ("32nd", 5)];
    if name.starts_with("metNote") || name.starts_with("note") || name.starts_with("unicodeNote") {
        return base.iter().find(|b| name.contains(b.0)).and_then(|b| char::from_u32((NOTE_SIGN as i32 + b.1 + 1) as u32)).map_or(String::new(), String::from);
    }
    match name {
        "metAugmentationDot" | "augmentationDot" | "unicodeAugmentationDot" => ".",
        "accidentalFlat" => "♭",
        "accidentalSharp" => "♯",
        "accidentalNatural" => "♮",
        "space" => " ",
        "lyricsElision" | "lyricsElisionNarrow" | "lyricsElisionWide" => "‿",
        _ => "",
    }
    .into()
}
/// Notes typed as letters of a music font; other letters of such fonts mean nothing elsewhere.
fn letter(c: char) -> Option<char> {
    let base = match c as u32 {
        0x1D15D | 0xE1D2 | 0xECA2 => 0,
        0x1D15E | 0xE1D3 | 0xECA3 => 1,
        0x1D15F | 0xE1D5 | 0xECA5 => 2,
        0x1D160 | 0xE1D7 | 0xECA7 => 3,
        0x1D161 | 0xE1D9 | 0xECA9 => 4,
        0x1D162 | 0xE1DB | 0xECAB => 5,
        0x1D16D | 0xE1E7 | 0xECB7 => return Some('.'),
        0xE000..=0xF8FF => return None,
        _ => return Some(c),
    };
    char::from_u32(NOTE_SIGN + base + 1)
}
/// Text of lines, where version 3 keeps the formatting as written-out code.
fn line_text(n: N) -> String {
    let t = raw(n);
    if !t.contains('<') {
        return tidy(&t);
    }
    let t = format!("<text>{t}</text>");
    Document::parse(&t).map_or_else(|_| {
        let mut inside = false;
        tidy(&t.chars().filter(|c| { let was = inside; inside = (inside || *c == '<') && *c != '>'; !was && !inside }).collect::<String>())
    }, |d| tidy(&raw(d.root_element())))
}
/// Kinds of chords the way they are written here: m, maj7, dim.
fn chord_kind(t: &str) -> String {
    let t = t.replace('♭', "b").replace('♯', "#").replace(['Δ', '△'], "t");
    let (p, rest) = t.split_at(t.find(|c: char| !c.is_alphabetic() && c != '^' && c != '-').unwrap_or(t.len()));
    let p = match p {
        "mi" | "min" | "-" | "Min" | "Mi" => "m",
        "ma" | "Ma" | "MA" | "Maj" | "M" => "maj",
        "t" | "^" => if rest.starts_with(|c: char| c.is_ascii_digit()) { "maj" } else { "maj7" },
        "o" => "dim",
        p => p,
    };
    if p.is_empty() && rest.starts_with('0') {
        return "m7b5".into();
    }
    let rest = rest.replace("ma7", "maj7").replace("Ma7", "maj7").replace("Maj7", "maj7");
    format!("{p}{rest}")
}
/// The words in an element, without their looks.
fn raw(n: N) -> String {
    let n = n.descendants().find(|c| c.has_tag_name("html-data")).map_or(n, |h| h.descendants().find(|c| c.tag_name().name() == "body").unwrap_or(h));
    let mut o = String::new();
    for c in n.descendants() {
        if c.is_element() && matches!(c.tag_name().name(), "br" | "p") {
            o.push(' ');
        }
        if c.is_text() {
            let t = c.text().unwrap_or("");
            if c.parent().is_some_and(|p| p.has_tag_name("sym")) {
                o += &sym(t.trim());
            } else {
                o.extend(t.chars().filter_map(letter));
            }
        }
    }
    o
}
fn tidy(s: &str) -> String {
    let s: String = s.chars().filter(|c| !('\u{E000}'..='\u{F8FF}').contains(c)).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn raw_text(n: N) -> String {
    kid(n, "text").or_else(|| kid(n, "html-data")).map(raw).unwrap_or_default()
}
fn text_of(n: N) -> String {
    tidy(&raw_text(n))
}
/// Words, beat and number of "Allegro (♩ = 120)".
fn metronome(t: &str) -> Option<(String, Dur, f32)> {
    let v: Vec<char> = t.chars().map(|c| match c { '♩' => '\u{F003}', '♪' => '\u{F004}', c => c }).collect();
    let at = v.iter().position(|c| (NOTE_SIGN..NOTE_SIGN + 8).contains(&(*c as u32)))?;
    let mut i = at + 1;
    let mut dots = 0;
    while i < v.len() && (v[i] == '.' || v[i] == ' ') {
        dots += (v[i] == '.') as u8;
        i += 1;
    }
    if v.get(i) != Some(&'=') {
        return None;
    }
    let rest: String = v[i + 1..].iter().collect();
    let from = rest.find(|c: char| c.is_ascii_digit())?;
    let n: String = rest[from..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let bpm: f32 = n.trim_end_matches('.').parse().ok().filter(|b| *b > 0.0)?;
    let after = rest[from + n.len()..].trim_start_matches([')', ']', ' ']).to_string();
    let before: String = v[..at].iter().collect();
    let words = tidy(&format!("{} {after}", before.trim_end().trim_end_matches(['(', '['])));
    Some((words, Dur::new((v[at] as u32 - NOTE_SIGN) as i8 - 1, dots.min(2)), bpm))
}

// ---------------------------------------------------------------- what is kept while reading

#[derive(Default, Clone)]
struct Tone {
    /// As it sounds, without the octave lines.
    midi: i32,
    /// Spelling as written for the player, in fifths from C.
    spell: Option<i32>,
    /// Percussion: half spaces under the top line.
    line: i32,
    head: &'static str,
    paren: bool,
    acc: &'static str,
    /// Hundredths of a half step from the plain letter, where a sign asks for a microtone.
    fine: Option<i32>,
    /// It has a sign of its own in front of it.
    signed: bool,
    tie: bool,
    hidden: bool,
    string: Option<u8>,
    fret: Option<i32>,
    tech: String,
    /// A bend to the note that starts there.
    bend_to: Option<i64>,
}
#[derive(Default, Clone)]
struct Item {
    st: usize,
    shown: usize,
    bar: usize,
    at: i64,
    dur: i64,
    voice: usize,
    ty: String,
    dots: usize,
    ratio: (i64, i64),
    base: String,
    stop: bool,
    tones: Vec<Tone>,
    whole_bar: bool,
    small: bool,
    hidden: bool,
    stem: &'static str,
    beam: Option<BeamMode>,
    sub: bool,
    lyrics: String,
    arts: String,
    notat: String,
    /// Steps down the players' parts from written to sounding.
    grace: Vec<(Vec<Tone>, String, bool)>,
}
#[derive(Clone)]
struct Line {
    kind: SpanKind,
    st: usize,
    st1: usize,
    from: i64,
    to: i64,
    voice: usize,
    text: String,
}
#[derive(Default, Clone)]
struct Drum {
    line: i32,
    head: &'static str,
}
#[derive(Default)]
struct StaffInfo {
    clef: String,
    lines: usize,
    small: bool,
}
#[derive(Default)]
struct PartInfo {
    first: usize,
    staves: Vec<StaffInfo>,
    name: String,
    abbr: String,
    sound: String,
    program: Option<i32>,
    volume: f32,
    pan: f32,
    trans: (i32, i32),
    tuning: Vec<i32>,
    drums: HashMap<i32, Drum>,
}
struct BarInfo {
    start: i64,
    len: i64,
    ts: (i64, i64),
    sign: Option<&'static str>,
    shown: bool,
}
#[derive(Default)]
struct Found {
    items: Vec<Item>,
    lines: Vec<Line>,
    marks: Vec<(usize, i64, MarkKind)>,
    /// Staff, place, how far it was moved to the side, and the name.
    chords: Vec<(usize, i64, f32, String)>,
    clefs: Vec<(usize, i64, Clef)>,
    keys: Vec<(usize, usize, i32)>,
    tempos: Vec<(i64, String, Dur, f32, bool)>,
    rehearsals: Vec<(usize, String)>,
    jumps: Vec<(usize, Jump)>,
    barlines: Vec<(usize, Barline)>,
    repeats: Vec<(usize, bool, u8)>,
    breaks: Vec<(usize, Break)>,
    /// Staff, first bar, how many bars are repeated.
    similes: Vec<(usize, usize, usize)>,
    instr: Vec<(usize, usize, Instrument)>,
    /// Places of the things that lines are tied to: start and end.
    ids: HashMap<String, (usize, i64, i64, usize)>,
    frames: Vec<(String, String)>,
}

fn clef_of(name: &str) -> (Clef, bool) {
    match name {
        "G" | "G2" | "0" => (Clef::Treble, true),
        "G8va" | "1" => (Clef::Treble8va, true),
        "G15ma" | "2" => (Clef::Treble8va, false),
        "G8vb" | "3" => (Clef::Treble8vb, true),
        "G8vbo" | "G8vbp" | "G8vbc" | "G15mb" => (Clef::Treble8vb, name != "G15mb"),
        "G1" | "16" => (Clef::Treble, false),
        "C1" | "9" => (Clef::Soprano, true),
        "C2" | "10" | "C1_F18C" => (Clef::Alto, false),
        "C3" | "11" | "C3_F18C" => (Clef::Alto, true),
        "C4" | "12" | "C4_F18C" => (Clef::Tenor, true),
        "C5" | "15" => (Clef::Tenor, false),
        "F" | "F4" | "4" | "F_F18C" => (Clef::Bass, true),
        "F8vb" | "5" => (Clef::Bass8vb, true),
        "F8va" | "F15ma" | "F15mb" | "F3" | "F5" | "17" | "18" | "6" | "7" | "8" => (Clef::Bass, false),
        n if n.starts_with("PERC") || n == "14" => (Clef::Percussion, true),
        n if n.starts_with("TAB") || n == "13" => (Clef::Tab, true),
        _ => (Clef::Treble, false),
    }
}
fn head_of(name: &str, said: &mut Said) -> &'static str {
    match name {
        "" | "normal" | "0" | "custom" => "",
        "cross" | "plus" | "heavy-cross" | "heavy-cross-hat" | "1" => "x",
        "diamond" | "diamond-old" | "2" => "diamond",
        "triangle-up" | "triangle-down" | "triangle" | "3" => "triangle",
        "slash" | "5" => "slash",
        "xcircle" | "withx" | "6" => "circle-x",
        _ => {
            say(said, "Unusual notehead shapes were changed to round ones");
            ""
        }
    }
}
/// The names MusicXML has for playing signs of any version.
fn signs(name: &str, said: &mut Said) -> String {
    let n = name.to_lowercase();
    let mut v: Vec<&str> = vec![];
    if let Some(k) = n.strip_prefix("ornament") {
        v.push(match k {
            "trill" => "trill-mark",
            "mordent" => "mordent",
            "shorttrill" | "tremblement" => "inverted-mordent",
            "turn" => "turn",
            "turninverted" | "turnslash" => "inverted-turn",
            _ => "",
        });
    } else {
        match n.as_str() {
            "trill" => v.push("trill-mark"),
            "prall" => v.push("inverted-mordent"),
            "mordent" => v.push("mordent"),
            "turn" => v.push("turn"),
            "reverseturn" => v.push("inverted-turn"),
            "upbow" | "stringsupbow" => v.push("up-bow"),
            "downbow" | "stringsdownbow" => v.push("down-bow"),
            "plusstop" | "brassmuteclosed" | "pluckedlefthandpizzicato" => v.push("stopped"),
            "ouvert" | "stringsharmonic" | "brassmuteopen" => v.push("harmonic"),
            "snappizzicato" => v.push("snap-pizzicato"),
            "guitargolpe" => v.push("golpe"),
            _ if n.starts_with("pluckedsnappizzicato") => v.push("snap-pizzicato"),
            _ if n.contains("fermata") => v.push("fermata"),
            _ => {
                if n.contains("staccatissimo") {
                    v.push("staccatissimo");
                } else if n.contains("staccato") || n.contains("portato") {
                    v.push("staccato");
                }
                if n.contains("tenuto") || n.contains("portato") {
                    v.push("tenuto");
                }
                if (n.contains("accent") && !n.contains("soft")) || n.contains("sforzato") {
                    v.push("accent");
                }
                if n.contains("marcato") {
                    v.push("strong-accent");
                }
            }
        }
    }
    v.retain(|x| !x.is_empty());
    if v.is_empty() {
        say(said, SIGNS);
    }
    v.iter().map(|x| format!("<{x}/>")).collect()
}
fn type_of(t: &str) -> Option<(&'static str, i8)> {
    Some(match t {
        "breve" => ("breve", -1),
        "whole" | "measure" => ("whole", 0),
        "half" => ("half", 1),
        "quarter" => ("quarter", 2),
        "eighth" => ("eighth", 3),
        "16th" => ("16th", 4),
        "32nd" => ("32nd", 5),
        "64th" => ("64th", 6),
        "128th" => ("128th", 7),
        _ => return None,
    })
}
fn pc(fifths: i32) -> i32 {
    (fifths * 7).rem_euclid(12)
}
fn spelled(midi: i32, fifths: i32) -> Pitch {
    let step = (fifths * 4).rem_euclid(7);
    let alter = (fifths + 1).div_euclid(7);
    let octave = (midi - alter - STEP_SEMI[step as usize]).div_euclid(12) - 1;
    Pitch::new(step as i8, alter as i8, octave as i8)
}

/// What a microtone sign means, in hundredths of a half step from the plain letter, and whether it
/// is a quarter tone drawn with an arrow. Version 1 and 2 had their own names, later ones use SMuFL's.
fn microtone(name: &str) -> Option<(i32, bool)> {
    let old = match name {
        "sharp-slash" => 50,
        "sharp-slash4" => 150,
        "mirrored-flat" => -50,
        "mirrored-flat2" => -150,
        "flat-slash" | "accidentalBakiyeFlat" => -44,
        "flat-slash2" | "accidentalBuyukMucennebFlat" => -89,
        "sharp-slash2" | "accidentalBuyukMucennebSharp" => 89,
        "sharp-slash3" | "accidentalKucukMucennebSharp" => 56,
        "sori" | "accidentalSori" => 33,
        "koron" | "accidentalKoron" => -67,
        "sharp arrow up" => return Some((150, true)),
        "sharp arrow down" | "natural arrow up" => return Some((50, true)),
        "flat arrow up" | "natural arrow down" => return Some((-50, true)),
        "flat arrow down" => return Some((-150, true)),
        _ => 0,
    };
    if old != 0 {
        return Some((old, false));
    }
    // accidentalQuarterToneSharpStein, accidentalThreeQuarterTonesFlatArrowDown …
    let t = name.strip_prefix("accidental")?;
    let (size, t) = [("QuarterTone", 50), ("ThreeQuarterTones", 150), ("FiveQuarterTones", 250)].iter().find_map(|(p, n)| Some((*n, t.strip_prefix(p)?)))?;
    let up = t.starts_with("Sharp");
    (up || t.starts_with("Flat")).then_some((if up { size } else { -size }, t.contains("Arrow")))
}

// ---------------------------------------------------------------- reading

struct Reader<'a> {
    said: Said,
    version: u32,
    division: i64,
    concert: bool,
    bars: Vec<BarInfo>,
    parts: Vec<PartInfo>,
    f: Found,
    /// Quarter-tone signs: how many without an arrow and how many with one.
    quarters: [usize; 2],
    /// Lines of versions 1 and 2, from where they begin until their end comes.
    open: HashMap<String, (N<'a>, usize, i64, usize)>,
}
/// Where the reader is.
#[derive(Clone, Copy)]
struct Here {
    part: usize,
    st: usize,
    bar: usize,
    at: i64,
    voice: usize,
}

impl<'a> Reader<'a> {
    fn bar_at(&self, at: i64) -> usize {
        self.bars.partition_point(|b| b.start <= at).max(1) - 1
    }
    fn end(&self) -> i64 {
        self.bars.last().map_or(0, |b| b.start + b.len)
    }
    fn part_of(&self, st: usize) -> usize {
        self.parts.partition_point(|p| p.first <= st).max(1) - 1
    }
    /// The bars, from the first staff: everyone shares them.
    fn measure(&mut self, staff: N<'a>) {
        let mut ts = (4, 4);
        let mut start = 0;
        for m in measures(staff) {
            let sig = m.descendants().find(|c| c.has_tag_name("TimeSig"));
            if let Some(t) = sig.and_then(time_of) {
                ts = t;
            }
            let usual = ts.0 * WHOLE / ts.1;
            let len = m.attribute("len").and_then(frac).filter(|l| *l > 0 && *l < 64 * WHOLE).unwrap_or(usual);
            let cut = sig.and_then(|s| txt(s, "subtype"));
            let sign = match (cut, ts) {
                (Some("1"), (4, 4)) => Some("common"),
                (Some("2"), (2, 2)) => Some("cut"),
                _ => None,
            };
            self.bars.push(BarInfo { start, len, ts, sign, shown: sig.is_some() });
            start += len;
        }
    }

    fn part(&mut self, p: N<'a>, first: usize) {
        let mut info = PartInfo { first, volume: 78.0, ..Default::default() };
        let ins = kid(p, "Instrument");
        let label = ins.and_then(|i| kid(i, "InstrumentLabel"));
        let name = |t: &str| label.and_then(|l| kid(l, t)).or_else(|| ins.and_then(|i| kid(i, t))).map(|n| tidy(&raw(n))).filter(|t| !t.is_empty());
        let track = txt(p, "trackName").map(tidy);
        info.name = name("longName").or_else(|| kid(p, "name").map(|n| tidy(&raw(n)))).filter(|n| !n.is_empty()).or_else(|| ins.and_then(|i| txt(i, "trackName")).map(tidy)).or(track).unwrap_or_default();
        info.abbr = name("shortName").or_else(|| kid(p, "shortName").map(|n| tidy(&raw(n)))).unwrap_or_default();
        let mut kit = false;
        if let Some(i) = ins {
            info.sound = txt(i, "instrumentId").unwrap_or("").into();
            info.trans = (num(i, "transposeDiatonic").unwrap_or(0i32).clamp(-35, 35), num(i, "transposeChromatic").unwrap_or(0i32).clamp(-60, 60));
            kit = matches!(txt(i, "useDrumset"), Some("1"));
            for d in kids(i, "Drum") {
                if let Some(k) = d.attribute("pitch").and_then(|p| p.parse().ok()) {
                    let head = head_of(txt(d, "head").unwrap_or(""), &mut Said::new());
                    info.drums.insert(k, Drum { line: num(d, "line").unwrap_or(4), head });
                }
            }
            if let Some(s) = kid(i, "StringData") {
                info.tuning = kids(s, "string").filter_map(|x| x.text()?.trim().parse().ok()).filter(|x| (1..127).contains(x)).collect();
            }
            if let Some(c) = kid(i, "Channel") {
                info.program = kid(c, "program").and_then(|x| x.attribute("value").or(x.text())).and_then(|x| x.trim().parse().ok());
                for x in kids(c, "controller") {
                    let v = x.attribute("value").and_then(|v| v.parse::<f32>().ok());
                    match (x.attribute("ctrl"), v) {
                        (Some("7"), Some(v)) => info.volume = v / 127.0 * 99.0,
                        (Some("10"), Some(v)) => info.pan = (v - 64.0) / 64.0 * 90.0,
                        _ => {}
                    }
                }
            }
        }
        if txt(p, "show") == Some("0") {
            say(&mut self.said, "Instruments hidden in MuseScore are shown");
        }
        for (k, s) in kids(p, "Staff").take(8).enumerate() {
            let ty = kid(s, "StaffType");
            let group = ty.and_then(|t| t.attribute("group")).unwrap_or("");
            let named = |tag: &'static str| {
                ins.and_then(|i| kids(i, tag).find(|c| c.attribute("staff").unwrap_or("1") == (k + 1).to_string())).and_then(|c| c.text()).map(|t| t.trim().to_string())
            };
            let old = kid(s, "cleflist").and_then(|l| kid(l, "clef")).and_then(|c| c.attribute("idx")).map(String::from);
            let tab = group == "tablature" || old.as_deref() == Some("13");
            let clef = if tab {
                "TAB".into()
            } else if group == "percussion" || kit {
                "PERC".into()
            } else {
                txt(s, "defaultClef").map(String::from).or(old).or_else(|| named("clef")).or_else(|| named("transposingClef")).or_else(|| named("concertClef")).unwrap_or("G".into())
            };
            let small = ty.is_some_and(|t| txt(t, "small") == Some("1")) || txt(s, "small") == Some("1");
            info.staves.push(StaffInfo { clef, lines: ty.and_then(|t| num(t, "lines")).unwrap_or(if tab { info.tuning.len() } else { 5 }).clamp(1, 12), small });
        }
        if kids(p, "Staff").count() > 8 {
            say(&mut self.said, "Instruments with more than eight staves kept the first eight");
        }
        self.parts.push(info);
    }

    fn staff(&mut self, staff: N<'a>, part: usize, st: usize) {
        let mut before: [Vec<(Vec<Tone>, String, bool)>; 4] = Default::default();
        let mut stretch = (1, 1);
        // The written pitch follows a player who changes instruments.
        let mut trans = self.parts[part].trans;
        for (bar, m) in measures(staff).take(self.bars.len()).enumerate() {
            let start = self.bars[bar].start;
            let mut h = Here { part, st, bar, at: start, voice: 0 };
            if let Some(id) = txt(m, "eid") {
                self.f.ids.insert(id.into(), (st, start, start + self.bars[bar].len, 0));
            }
            if st == 0 {
                for c in kids(m, "LayoutBreak") {
                    match txt(c, "subtype") {
                        Some("line" | "section" | "1") => self.f.breaks.push((bar, Break::System)),
                        Some("page" | "0") => self.f.breaks.push((bar, Break::Page)),
                        _ => {}
                    }
                }
                let old_start = m.descendants().any(|c| c.has_tag_name("BarLine") && matches!(txt(c, "subtype"), Some("start-repeat")));
                let times = kid(m, "endRepeat").map(|e| e.text().and_then(|t| t.trim().parse::<u8>().ok()).unwrap_or(2).clamp(2, 50));
                if kid(m, "startRepeat").is_some() || times.is_some() || old_start {
                    self.f.repeats.push((bar, kid(m, "startRepeat").is_some() || old_start, times.unwrap_or(0)));
                }
            }
            let count = num::<usize>(m, "measureRepeatCount").unwrap_or(1).max(1);
            let voices: Vec<N> = kids(m, "voice").collect();
            if voices.is_empty() {
                self.run(m, &mut h, &mut before, &mut stretch, &mut trans, count, true);
            } else {
                for c in m.children().filter(|c| matches!(c.tag_name().name(), "Marker" | "Jump")) {
                    self.jump(c, bar);
                }
                for (v, x) in voices.into_iter().take(4).enumerate() {
                    h.at = start;
                    h.voice = v;
                    self.run(x, &mut h, &mut before, &mut stretch, &mut trans, count, false);
                }
            }
        }
        if before.iter().any(|b| !b.is_empty()) {
            say(&mut self.said, "Grace notes after the last note of an instrument were left out");
        }
    }

    /// Everything in a voice, or in a bar of versions 1 and 2.
    #[allow(clippy::too_many_arguments)]
    fn run(&mut self, x: N<'a>, h: &mut Here, before: &mut [Vec<(Vec<Tone>, String, bool)>; 4], stretch: &mut (i64, i64), trans: &mut (i32, i32), count: usize, old: bool) {
        let start = self.bars[h.bar].start;
        let len = self.bars[h.bar].len;
        // Tuplets that are open, and those with a number in old files.
        let mut stack: Vec<(i64, i64, String)> = vec![];
        let mut named: HashMap<&str, (i64, i64, String)> = HashMap::new();
        let mut member: HashMap<&str, usize> = HashMap::new();
        let mut fermata: Option<i64> = None;
        let mut graces: Vec<(Vec<Tone>, String, bool)> = vec![];
        let mut after: Vec<(Vec<Tone>, String, bool)> = vec![];
        for c in x.children().filter(|c| c.is_element()) {
            let tag = c.tag_name().name();
            if old {
                let tick = if tag == "tick" { c.text().and_then(|t| t.trim().parse::<i64>().ok()) } else { num::<i64>(c, "tick") };
                if let Some(t) = tick.filter(|t| (0..1_000_000_000).contains(t)) {
                    h.at = (t as i128 * Q as i128 / self.division as i128) as i64;
                    h.at = h.at.clamp(start, start + len);
                }
                if tag != "tick" {
                    h.voice = num::<usize>(c, "track").unwrap_or(0) % 4;
                }
            }
            match tag {
                "location" => h.at += kid(c, "fractions").and_then(|f| frac(f.text()?)).unwrap_or(0),
                "Tuplet" => {
                    let inside = txt(c, "Tuplet").and_then(|i| named.get(i).cloned());
                    let (mut a, mut b) = (num::<i64>(c, "actualNotes").unwrap_or(3).clamp(1, 999), num::<i64>(c, "normalNotes").unwrap_or(2).clamp(1, 999));
                    if let Some(o) = stack.last().cloned().or(inside) {
                        (a, b) = reduced(a * o.0, b * o.1);
                        say(&mut self.said, "Tuplets inside tuplets were joined into one");
                    }
                    let t = (a, b, type_of(txt(c, "baseNote").unwrap_or("eighth")).map_or("eighth", |t| t.0).to_string());
                    match c.attribute("id") {
                        Some(i) if old => {
                            named.insert(i, t);
                        }
                        _ => stack.push(t),
                    }
                }
                "endTuplet" => {
                    stack.pop();
                    if let Some(i) = self.f.items.last_mut().filter(|i| i.bar == h.bar && i.st == h.st && i.voice == h.voice) {
                        i.stop = true;
                    }
                }
                "TimeSig" => {
                    *stretch = reduced(num(c, "stretchN").unwrap_or(1i64).clamp(1, 999), num(c, "stretchD").unwrap_or(1i64).clamp(1, 999));
                    if *stretch != (1, 1) {
                        say(&mut self.said, "Staves with a time signature of their own were given the main one, with their notes as tuplets");
                    }
                }
                "Chord" | "Rest" => {
                    let kind = ["acciaccatura", "appoggiatura", "grace4", "grace8", "grace16", "grace32", "grace64", "grace8after", "grace16after", "grace32after"].iter().find(|g| kid(c, g).is_some());
                    if let Some(g) = kind {
                        let tones = self.tones(c, h, *trans);
                        let ty = type_of(txt(c, "durationType").unwrap_or("eighth")).map_or("eighth", |t| t.0).to_string();
                        if !tones.is_empty() {
                            if g.ends_with("after") { &mut after } else { &mut graces }.push((tones, ty, *g == "acciaccatura"));
                        }
                        self.lines_in(c, h);
                        continue;
                    }
                    let tup = if old { txt(c, "Tuplet").and_then(|i| named.get(i).cloned()) } else { stack.last().cloned() };
                    let mut i = self.item(c, h, tup, *stretch, *trans);
                    i.grace = std::mem::take(&mut before[h.voice]);
                    i.grace.append(&mut graces);
                    if i.tones.is_empty() && !i.grace.is_empty() {
                        before[h.voice] = std::mem::take(&mut i.grace);
                    }
                    if !after.is_empty() {
                        say(&mut self.said, "Grace notes after a note were joined to the next note");
                        before[h.voice].append(&mut after);
                    }
                    if fermata == Some(h.at) {
                        i.notat += "<fermata/>";
                        fermata = None;
                    }
                    if let Some(id) = txt(c, "eid") {
                        self.f.ids.insert(id.into(), (h.st, h.at, h.at + i.dur, h.voice));
                    }
                    self.lines_in(c, h);
                    let gap = txt(c, "gap") == Some("1");
                    h.at += i.dur;
                    if let Some(t) = txt(c, "Tuplet").filter(|_| old) {
                        member.insert(t, self.f.items.len());
                    }
                    if !gap {
                        self.f.items.push(i);
                    }
                }
                "Fermata" => fermata = Some(h.at),
                "Breath" => {
                    let s = txt(c, "symbol").or(txt(c, "subtype")).unwrap_or("").to_lowercase();
                    let t = if s.contains("caesura") || s == "2" || s == "3" { "<caesura/>" } else { "<breath-mark/>" };
                    match self.f.items.iter_mut().rev().find(|i| i.bar == h.bar && i.st == h.st && i.at + i.dur <= h.at && !i.tones.is_empty()) {
                        Some(i) => i.arts += t,
                        None => say(&mut self.said, "Breath marks without a note before them were left out"),
                    }
                }
                "MeasureRepeat" | "RepeatMeasure" => {
                    let n = num::<usize>(c, "subtype").filter(|n| [1, 2, 4].contains(n)).unwrap_or(1);
                    let b0 = h.bar.saturating_sub(count - 1);
                    if b0 >= n {
                        self.f.similes.push((h.st, b0, n));
                    }
                    h.at = start + len;
                }
                "InstrumentChange" => {
                    if let Some(i) = kid(c, "Instrument") {
                        *trans = (num(i, "transposeDiatonic").unwrap_or(0i32).clamp(-35, 35), num(i, "transposeChromatic").unwrap_or(0i32).clamp(-60, 60));
                        let t = (trans.0 as i8, trans.1 as i8);
                        if let Some(d) = crate::xmllook::by_sound(txt(i, "instrumentId").unwrap_or(""), t) {
                            let mut ins = Instrument { trans: t, ..d.instrument() };
                            if let Some(n) = kid(i, "InstrumentLabel").and_then(|l| kid(l, "longName")).or_else(|| kid(i, "longName")) {
                                ins.name = tidy(&raw(n)).replace('♭', "b").replace('♯', "#");
                            }
                            if h.at > start {
                                say(&mut self.said, "A change of instrument inside a bar was moved to the start of that bar");
                            }
                            self.f.instr.push((h.st, h.bar, ins));
                        } else {
                            say(&mut self.said, "A change to an instrument that isn't in the list here was skipped");
                        }
                    }
                }
                _ => self.other(c, h),
            }
        }
        for i in member.into_values() {
            if let Some(i) = self.f.items.get_mut(i) {
                i.stop = true;
            }
        }
        if !graces.is_empty() || !after.is_empty() {
            before[h.voice].append(&mut graces);
            before[h.voice].append(&mut after);
        }
    }

    fn item(&mut self, c: N<'a>, h: &Here, tup: Option<(i64, i64, String)>, stretch: (i64, i64), trans: (i32, i32)) -> Item {
        let len = self.bars[h.bar].len;
        let mut i = Item { st: h.st, shown: h.st, bar: h.bar, at: h.at, voice: h.voice, ratio: (1, 1), ..Default::default() };
        let ty = txt(c, "durationType").unwrap_or("quarter");
        i.dots = num::<usize>(c, "dots").unwrap_or(0).min(3);
        i.hidden = txt(c, "visible") == Some("0");
        if ty == "measure" {
            let own = kid(c, "duration").and_then(|d| {
                d.text().and_then(frac).or_else(|| frac(&format!("{}/{}", d.attribute("z")?, d.attribute("n")?)))
            });
            i.dur = if stretch == (1, 1) { own.filter(|d| *d > 0 && *d <= len).unwrap_or(len) } else { len };
            i.whole_bar = true;
            return i;
        }
        let (name, base) = type_of(ty).unwrap_or_else(|| {
            say(&mut self.said, "Notes shorter than a 128th or longer than a double whole were changed");
            if ty == "long" { ("breve", -1) } else { ("128th", 7) }
        });
        i.ty = name.into();
        i.dur = Dur::new(base, i.dots as u8).ticks();
        let (mut a, mut b) = tup.as_ref().map_or((1, 1), |t| (t.0, t.1));
        if let Some(t) = tup {
            i.base = t.2;
        }
        if stretch != (1, 1) {
            (a, b) = reduced(a * stretch.0, b * stretch.1);
        }
        i.ratio = (a, b);
        i.dur = (i.dur as i128 * b as i128 / a.max(1) as i128) as i64;
        if c.has_tag_name("Rest") {
            return i;
        }
        // Two notes trembling into each other are written with double their length.
        let strokes = |t: &str| match t.trim_start_matches(['r', 'c']) { "8" => 1, "16" => 2, "32" => 3, "64" => 4, "128" => 5, _ => 0 };
        let trem = c.children().find(|x| matches!(x.tag_name().name(), "Tremolo" | "TremoloSingleChord" | "TremoloTwoChord" | "TwoNoteTremolo")).and_then(|t| txt(t, "subtype"));
        let prev = self.f.items.last().filter(|p| p.bar == h.bar && p.st == h.st && p.voice == h.voice && p.arts.contains("type=\"start\"") && !p.arts.contains("half"));
        if let Some(p) = prev {
            let n = p.arts.split("type=\"start\">").nth(1).and_then(|t| t.chars().next()).unwrap_or('3');
            i.arts += &format!("<tremolo type=\"stop\">{n}</tremolo>");
            i.dur /= 2;
            if let Some(p) = self.f.items.last_mut() {
                p.arts += "<!--half-->";
            }
        }
        match trem {
            Some("buzzroll") => i.arts += "<tremolo type=\"unmeasured\">0</tremolo>",
            Some(t) if t.starts_with('c') => {
                i.arts += &format!("<tremolo type=\"start\">{}</tremolo>", strokes(t).max(1));
                i.dur /= 2;
            }
            Some(t) if t.starts_with('r') => i.arts += &format!("<tremolo type=\"single\">{}</tremolo>", strokes(t).max(1)),
            // Version 1: three kinds on one chord, then the same three between two chords, on the second.
            Some(t) => match t.parse::<i64>() {
                Ok(n @ 0..=2) => i.arts += &format!("<tremolo type=\"single\">{}</tremolo>", n + 1),
                Ok(n @ 3..=5) => {
                    i.dur /= 2;
                    i.arts += &format!("<tremolo type=\"stop\">{}</tremolo>", n - 2);
                    if let Some(p) = self.f.items.last_mut().filter(|p| p.bar == h.bar && p.st == h.st && p.voice == h.voice) {
                        p.dur /= 2;
                        p.arts += &format!("<tremolo type=\"start\">{}</tremolo><!--half-->", n - 2);
                    }
                }
                _ => {}
            },
            None => {}
        }
        i.tones = self.tones(c, h, trans);
        i.hidden |= !i.tones.is_empty() && i.tones.iter().all(|t| t.hidden);
        let many = self.parts[h.part].staves.len();
        let first = self.parts[h.part].first;
        let away = num::<i64>(c, "staffMove").or(num(c, "move")).unwrap_or(0);
        i.shown = (h.st as i64 + away).clamp(first as i64, (first + many) as i64 - 1) as usize;
        i.small = txt(c, "small") == Some("1") || (!i.tones.is_empty() && kids(c, "Note").all(|n| txt(n, "small") == Some("1")));
        i.stem = match txt(c, "StemDirection").or(txt(c, "stemDirection")) {
            Some("up") => "up",
            Some("down") => "down",
            _ => "",
        };
        if txt(c, "noStem") == Some("1") {
            i.stem = "none";
        }
        match txt(c, "BeamMode") {
            Some("begin") => i.beam = Some(BeamMode::Break),
            Some("mid") => i.beam = Some(BeamMode::Join),
            Some("end") => i.beam = Some(BeamMode::End),
            Some("no") => i.beam = Some(BeamMode::None),
            Some("begin16") => i.sub = true,
            _ => {}
        }
        for x in c.children().filter(|x| x.is_element()) {
            match x.tag_name().name() {
                "Articulation" | "Ornament" => {
                    let t = signs(txt(x, "subtype").unwrap_or(""), &mut self.said);
                    if t == "<fermata/>" {
                        i.notat += &t;
                    } else {
                        i.arts += &t;
                    }
                }
                "Arpeggio" => match txt(x, "subtype") {
                    Some("1" | "4") => i.notat += "<arpeggiate direction=\"up\"/>",
                    Some("2" | "5") => i.notat += "<arpeggiate direction=\"down\"/>",
                    Some("3") => say(&mut self.said, SIGNS),
                    _ => i.notat += "<arpeggiate/>",
                },
                "ChordLine" => i.arts += match txt(x, "subtype") {
                    Some("2" | "doit") => "<doit/>",
                    Some("3" | "plop") => "<plop/>",
                    Some("4" | "scoop") => "<scoop/>",
                    _ => "<falloff/>",
                },
                "Lyrics" => {
                    let t = text_of(x);
                    if !t.is_empty() {
                        let s = txt(x, "syllabic").filter(|s| ["begin", "middle", "end"].contains(s)).unwrap_or("single");
                        let _ = write!(i.lyrics, "<lyric number=\"{}\"><syllabic>{s}</syllabic><text>{}</text></lyric>", num::<u32>(x, "no").unwrap_or(0).min(98) + 1, esc(&t));
                    }
                }
                _ => {}
            }
        }
        i
    }

    fn tones(&mut self, c: N<'a>, h: &Here, trans: (i32, i32)) -> Vec<Tone> {
        let v2 = self.version >= 200;
        kids(c, "Note").map(|n| {
            let mut t = Tone { midi: num::<i32>(n, "pitch").unwrap_or(60).clamp(0, 127), ..Default::default() };
            let drum = self.parts[h.part].drums.get(&t.midi).cloned();
            t.line = drum.as_ref().map_or(4, |d| d.line).clamp(-20, 30);
            t.head = drum.map_or("", |d| d.head);
            if let Some(x) = txt(n, "head") {
                t.head = head_of(x, &mut self.said);
            }
            if txt(n, "dead") == Some("1") {
                t.head = "x";
            }
            if let (Some("1"), Some(l)) = (txt(n, "fixed"), num::<i32>(n, "fixedLine")) {
                t.line = l.clamp(-20, 30);
            }
            // The written name, as long as it fits the sound.
            let sounds = num::<i32>(n, "tpc").map(|t| (t - 14).clamp(-15, 19));
            let reads = num::<i32>(n, "tpc2").map(|t| (t - 14).clamp(-15, 19));
            let low = t.midi - trans.1;
            let fits = |f: &i32| pc(*f) == low.rem_euclid(12);
            let turned = || sounds.filter(|f| pc(*f) == t.midi.rem_euclid(12)).map(|f| f - (trans.1 * 7 - trans.0 * 12)).filter(|f| fits(f) && (-15..=19).contains(f));
            t.spell = if v2 { reads.filter(fits).or_else(turned) } else if self.concert { turned() } else { sounds.filter(fits).or_else(turned) };
            t.hidden = txt(n, "visible") == Some("0");
            t.string = num::<u8>(n, "string").filter(|s| *s < 12);
            t.fret = num(n, "fret");
            t.paren = n.descendants().any(|x| x.has_tag_name("Symbol") && txt(x, "name").is_some_and(|t| t.starts_with("noteheadParenthesis"))) || txt(n, "ghost") == Some("1") || txt(n, "headHasParentheses") == Some("1");
            let tuning = num::<f32>(n, "tuning").map(|c| c.round() as i32).filter(|c| *c != 0 && c.abs() <= 200);
            if let Some(a) = kid(n, "Accidental") {
                let s = txt(a, "subtype").unwrap_or("");
                if matches!(txt(a, "bracket"), Some("1" | "2")) || s.starts_with('(') {
                    t.acc = "parentheses";
                } else if txt(a, "role") == Some("1") {
                    t.acc = "cautionary";
                }
                let usual = ["", "sharp", "flat", "natural", "double sharp", "double flat", "accidentalSharp", "accidentalFlat", "accidentalNatural", "accidentalDoubleSharp", "accidentalDoubleFlat"];
                let s = s.trim_matches(['(', ')']);
                t.signed = true;
                if let Some((cents, arrow)) = microtone(s) {
                    t.fine = Some(cents);
                    if cents % 50 == 0 {
                        self.quarters[arrow as usize] += 1;
                    }
                } else if s.parse::<i32>().is_err() && !usual.contains(&s) {
                    // Only the tuning typed for the note can say what an unknown sign means.
                    match (tuning, t.spell) {
                        (Some(c), Some(f)) => t.fine = Some((f + 1).div_euclid(7) * 100 + c),
                        _ => say(&mut self.said, "Microtone signs that VillaWolf doesn't know were left out"),
                    }
                }
            }
            if tuning.is_some() && t.fine.is_none() {
                say(&mut self.said, "Tuning that was heard but not written at the notes was left out");
            }
            for x in n.children().filter(|x| x.is_element()) {
                match x.tag_name().name() {
                    "Tie" => {
                        let me = txt(n, "eid");
                        t.tie |= txt(x, "startElement").map_or(true, |s| me.map_or(true, |m| m == s));
                    }
                    "Spanner" if kid(x, "next").is_some() => match x.attribute("type") {
                        Some("Tie") => t.tie = true,
                        Some("GuitarBend") => self.bend(kid(x, "GuitarBend"), self.target(kid(x, "next"), h.at), h.at, &mut t),
                        _ => {}
                    },
                    "GuitarBend" => {
                        let to = txt(x, "endElement").map(|e| e.to_string());
                        // The other end is looked up once everything is read.
                        if to.is_some() && txt(x, "startElement").zip(txt(n, "eid")).is_some_and(|(a, b)| a == b) {
                            say(&mut self.said, "Bends were left out");
                        }
                    }
                    "Bend" => {
                        let p: Vec<f32> = kids(x, "point").filter_map(|p| p.attribute("pitch")?.parse().ok()).collect();
                        let most = p.iter().copied().fold(0.0, f32::max);
                        if most > 0.0 {
                            let pre = if p[0] > 0.0 { "<pre-bend/>" } else { "" };
                            let back = if *p.last().unwrap() < most { "<release/>" } else { "" };
                            let _ = write!(t.tech, "<bend><bend-alter>{}</bend-alter>{pre}{back}</bend>", (most / 50.0).min(8.0));
                        }
                    }
                    "LaissezVib" => t.tech += "<!--lv-->",
                    "Fingering" => {
                        let (f, style) = (text_of(x), txt(x, "style").or(txt(x, "subtype")).unwrap_or("").to_lowercase());
                        let f = f.trim();
                        if style.contains("string") {
                            if let Some(s) = f.parse::<u8>().ok().filter(|s| (1..=12).contains(s)) {
                                t.string = Some(s - 1);
                                t.tech += "<other-technical>string number</other-technical>";
                            }
                        } else if style.contains("rh") && ["p", "i", "m", "a", "c"].contains(&f.to_lowercase().as_str()) {
                            let _ = write!(t.tech, "<pluck>{}</pluck>", f.to_lowercase());
                        } else if !f.is_empty() {
                            let _ = write!(t.tech, "<fingering>{}</fingering>", esc(f));
                        }
                    }
                    "Glissando" if kid(x, "startElement").is_some() => {
                        if let Some(e) = txt(x, "endElement") {
                            self.late(x, SpanKind::GlissLine, h, e);
                        }
                    }
                    _ => {}
                }
            }
            if let Some(id) = txt(n, "eid") {
                self.f.ids.insert(id.into(), (h.st, h.at, h.at, h.voice));
            }
            t
        })
        .collect()
    }
    fn bend(&mut self, g: Option<N<'a>>, to: i64, at: i64, t: &mut Tone) {
        match g.and_then(|g| txt(g, "guitarBendType")) {
            Some("3" | "slight-bend") => t.tech += "<bend><bend-alter>0.5</bend-alter></bend>",
            Some("0" | "bend") | None if to > at => t.bend_to = Some(to),
            _ => say(&mut self.said, "Bends from a grace note and with the tremolo arm were left out"),
        }
    }
    /// A line whose end is an element that may not have been read yet.
    fn late(&mut self, x: N<'a>, kind: SpanKind, h: &Here, end: &str) {
        let kind = if kind == SpanKind::GlissLine && matches!(txt(x, "subtype"), Some("1" | "wavy")) { SpanKind::GlissWavy } else { kind };
        let text = if kind == SpanKind::GlissLine { text_of(x) } else { String::new() };
        // The end stands in the words until `settle_late`.
        self.f.lines.push(Line { kind, st: h.st, st1: usize::MAX, from: h.at, to: h.at, voice: h.voice, text: format!("{end}\n{text}") });
    }
    fn settle_late(&mut self) {
        let ids = std::mem::take(&mut self.f.ids);
        for l in self.f.lines.iter_mut().filter(|l| l.st1 == usize::MAX) {
            let (end, text) = l.text.split_once('\n').unwrap_or((&l.text, ""));
            match ids.get(end) {
                Some(e) => (l.st1, l.to) = (e.0, e.1),
                None => l.st1 = l.st,
            }
            l.text = text.to_string();
        }
        self.f.ids = ids;
    }

    /// Where a `next` points to.
    fn target(&self, next: Option<N<'a>>, at: i64) -> i64 {
        let Some(l) = next.and_then(|n| kid(n, "location")) else { return at };
        let m = num::<i64>(l, "measures").unwrap_or(0).clamp(-100_000, 100_000);
        let f = txt(l, "fractions").and_then(frac).unwrap_or(0);
        let b = self.bar_at(at);
        let to = (b as i64 + m).clamp(0, self.bars.len() as i64) as usize;
        let start = self.bars.get(to).map_or(self.end(), |b| b.start);
        (start + at - self.bars[b].start + f).clamp(0, self.end())
    }

    /// Slurs, trills and glissandos that are kept inside a chord.
    fn lines_in(&mut self, c: N<'a>, h: &Here) {
        for s in kids(c, "Spanner") {
            self.spanner(s, h);
        }
        for s in kids(c, "Slur") {
            if let (Some(t), Some(id)) = (s.attribute("type"), s.attribute("id").or(s.attribute("number"))) {
                let key = format!("slur {id}");
                if t == "start" {
                    self.open.insert(key, (s, h.st, h.at, h.voice));
                } else if let Some((_, st, from, voice)) = self.open.remove(&key) {
                    self.f.lines.push(Line { kind: SpanKind::Slur, st, st1: h.st, from, to: h.at, voice, text: String::new() });
                }
            } else if let Some(e) = txt(s, "endElement") {
                self.late(s, SpanKind::Slur, h, e);
            }
        }
        for n in kids(c, "Note") {
            for s in n.children() {
                match s.tag_name().name() {
                    "Spanner" => self.spanner(s, h),
                    "Glissando" if s.attribute("id").is_some() => {
                        self.open.insert(s.attribute("id").unwrap().into(), (s, h.st, h.at, h.voice));
                    }
                    "endSpanner" => self.close(s, h),
                    "LaissezVib" => {}
                    _ => {}
                }
            }
        }
    }
    fn spanner(&mut self, s: N<'a>, h: &Here) {
        let Some(next) = kid(s, "next") else { return };
        let Some(x) = s.children().find(|c| c.is_element() && !matches!(c.tag_name().name(), "next" | "prev")) else { return };
        let to = self.target(Some(next), h.at);
        let away = kid(next, "location").and_then(|l| num::<i64>(l, "staves")).unwrap_or(0);
        let st1 = (h.st as i64 + away).max(0) as usize;
        self.line(x, h.st, st1, h.at, to, h.voice);
    }
    fn close(&mut self, e: N<'a>, h: &Here) {
        if let Some((x, st, from, voice)) = e.attribute("id").and_then(|i| self.open.remove(i)) {
            self.line(x, st, h.st, from, h.at, voice);
        }
    }

    /// Any line, once both of its ends are known.
    fn line(&mut self, x: N<'a>, st: usize, st1: usize, from: i64, to: i64, voice: usize) {
        if to <= from {
            return; // from a grace note to its own note
        }
        let sub = txt(x, "subtype").unwrap_or("");
        let words = kid(x, "beginText").map(line_text).unwrap_or_default();
        let low = words.trim_end_matches('.').to_lowercase();
        let by_words = match low.as_str() {
            "rit" | "rall" | "ritardando" | "rallentando" | "ritard" => Some(SpanKind::Rit),
            "accel" | "accelerando" => Some(SpanKind::Accel),
            "p.m" | "pm" => Some(SpanKind::PalmMute),
            "let ring" => Some(SpanKind::LetRing),
            _ => None,
        };
        let mut text = String::new();
        let kind = match x.tag_name().name() {
            "Slur" => SpanKind::Slur,
            "HairPin" => match sub {
                "2" | "3" => {
                    text = if words.is_empty() { if sub == "2" { "cresc." } else { "dim." }.into() } else { words };
                    SpanKind::Words
                }
                _ => {
                    if txt(x, "hairpinCircledTip") == Some("1") {
                        text = NIENTE.into();
                    }
                    if sub == "1" { SpanKind::Dim } else { SpanKind::Cresc }
                }
            },
            "Ottava" => match sub {
                "8va" | "0" | "" => SpanKind::Oct8va,
                "15ma" | "1" => SpanKind::Oct15ma,
                "8vb" | "2" => SpanKind::Oct8vb,
                "15mb" | "3" => SpanKind::Oct15mb,
                _ => {
                    say(&mut self.said, "Lines for three octaves are shown as two");
                    if sub.ends_with("mb") { SpanKind::Oct15mb } else { SpanKind::Oct15ma }
                }
            },
            "Pedal" => {
                let hook = txt(x, "endHookType").or(txt(x, "endHook")).is_some_and(|h| h != "0");
                if !hook {
                    text = "star".into();
                }
                SpanKind::Pedal
            }
            "Trill" => {
                if !matches!(sub, "" | "trill" | "0") {
                    say(&mut self.said, "Special trill lines became ordinary ones");
                }
                SpanKind::Trill
            }
            "Glissando" if matches!(sub, "1" | "wavy") => SpanKind::GlissWavy,
            "Glissando" => {
                text = text_of(x);
                SpanKind::GlissLine
            }
            "Volta" => {
                text = if words.is_empty() { txt(x, "endings").unwrap_or("1").to_string() } else { words };
                if !text.ends_with('.') && text.ends_with(|c: char| c.is_ascii_digit()) {
                    text.push('.');
                }
                SpanKind::Volta
            }
            "PalmMute" => SpanKind::PalmMute,
            "LetRing" => SpanKind::LetRing,
            "GradualTempoChange" => by_words.unwrap_or(match txt(x, "tempoChangeType") {
                Some("accelerando" | "stringendo" | "sostenuto-accel") => SpanKind::Accel,
                _ => SpanKind::Rit,
            }),
            "TextLine" | "Vibrato" | "Rasgueado" | "HarmonicMark" | "PickScrape" | "WhammyBar" => match by_words {
                Some(k) => k,
                None if !words.is_empty() => {
                    text = words;
                    SpanKind::Words
                }
                None => {
                    say(&mut self.said, "Lines without words were left out");
                    return;
                }
            },
            "Tie" | "GuitarBend" | "LyricsLine" | "PartialLyricsLine" => return,
            _ => {
                say(&mut self.said, SIGNS);
                return;
            }
        };
        self.f.lines.push(Line { kind, st, st1, from, to, voice, text });
    }

    /// Lines that newer versions keep together after the music, and version 1 before it.
    fn lines_apart(&mut self, map: N<'a>, old: bool) {
        for x in map.children().filter(|x| x.is_element()) {
            let name = x.tag_name().name();
            if !["Slur", "HairPin", "Ottava", "Pedal", "Trill", "TextLine", "Volta", "Glissando", "PalmMute", "LetRing", "GradualTempoChange", "Vibrato"].contains(&name) {
                continue;
            }
            let st = num::<usize>(x, "track").unwrap_or(0) / 4;
            let voice = num::<usize>(x, "track").unwrap_or(0) % 4;
            if old {
                let tick = |t: &str| num::<i64>(x, t).filter(|t| (0..1_000_000_000).contains(t)).map(|t| (t as i128 * Q as i128 / self.division as i128) as i64);
                if let Some(to) = tick("tick2") {
                    self.line(x, st, st, tick("tick").unwrap_or(0).min(self.end()), to.min(self.end()), voice);
                }
                continue;
            }
            let (a, b) = (txt(x, "startElement").and_then(|i| self.f.ids.get(i)).copied(), txt(x, "endElement").and_then(|i| self.f.ids.get(i)).copied());
            if let (Some(a), Some(b)) = (a, b) {
                let to = if name == "Volta" { b.2 } else { b.1 };
                self.line(x, a.0, b.0, a.1, to, a.3);
            } else if let Some(from) = txt(x, "startTick").and_then(frac) {
                let to = from + txt(x, "ticks").and_then(frac).unwrap_or(0);
                self.line(x, st, num::<usize>(x, "track2").map_or(st, |t| t / 4), from.clamp(0, self.end()), to.clamp(0, self.end()), voice);
            } else {
                say(&mut self.said, "Lines whose ends could not be found were left out");
            }
        }
    }

    fn jump(&mut self, c: N<'a>, bar: usize) {
        let j = if c.has_tag_name("Marker") {
            match txt(c, "markerType").or(txt(c, "label")).unwrap_or("").to_lowercase().as_str() {
                "segno" | "varsegno" => Some(Jump::Segno),
                "codab" | "varcoda" | "codetta" => Some(Jump::Coda),
                "fine" => Some(Jump::Fine),
                "coda" | "tocoda" | "tocodasym" => Some(Jump::ToCoda),
                _ => None,
            }
        } else {
            let (to, until) = (txt(c, "jumpTo").unwrap_or(""), txt(c, "playUntil").unwrap_or(""));
            Some(match (to.contains("egno"), until) {
                (false, "fine") => Jump::DaCapoFine,
                (false, "coda" | "varcoda") => Jump::DaCapoCoda,
                (false, _) => Jump::DaCapo,
                (_, "fine") => Jump::DalSegnoFine,
                (_, "coda" | "varcoda") => Jump::DalSegnoCoda,
                _ => Jump::DalSegno,
            })
        };
        match j {
            Some(j) => self.f.jumps.push((bar, j)),
            // An empty sign shows nothing in MuseScore either.
            None if text_of(c).is_empty() => {}
            None => say(&mut self.said, SIGNS),
        }
    }

    /// Everything in a bar that has no length.
    fn other(&mut self, c: N<'a>, h: &Here) {
        let hidden = txt(c, "visible") == Some("0");
        let tag = c.tag_name().name();
        let clean = h.at.min(self.end());
        match tag {
            "Clef" => {
                let name = if self.concert { txt(c, "concertClefType").or(txt(c, "transposingClefType")) } else { txt(c, "transposingClefType").or(txt(c, "concertClefType")) }.or(txt(c, "subtype")).unwrap_or("G");
                let (k, same) = clef_of(name);
                if !same {
                    say(&mut self.said, "A clef that isn't available here was replaced by the nearest one; the pitches are unchanged");
                }
                self.f.clefs.push((h.st, h.at, k));
            }
            "KeySig" => {
                let trans = self.parts[h.part].trans;
                let turn = if self.concert { 0 } else { trans.1 * 7 - trans.0 * 12 };
                let k = match (num::<i32>(c, "concertKey"), num::<i32>(c, "accidental"), num::<i32>(c, "subtype")) {
                    (Some(k), ..) => Some(k),
                    (_, Some(k), _) => Some(k + turn),
                    // Version 1 keeps the naturals of the key before in the same number.
                    (_, _, Some(k)) => Some(((k & 15) ^ 8) - 8 + turn),
                    _ if kid(c, "custom").is_some() || matches!(txt(c, "mode"), Some("none")) => None,
                    _ => Some(0),
                };
                if kids(c, "KeySym").next().is_some() && self.version >= 200 || k.is_none() {
                    say(&mut self.said, "Key signatures of a special kind were left out");
                }
                if let Some(mut k) = k {
                    while k > 7 { k -= 12 }
                    while k < -7 { k += 12 }
                    self.f.keys.push((h.st, h.bar, k));
                }
            }
            "BarLine" if h.st == 0 && h.at == self.bars[h.bar].start + self.bars[h.bar].len => {
                let b = match txt(c, "subtype").unwrap_or("") {
                    _ if hidden => Barline::Invisible,
                    "double" | "1" => Barline::Double,
                    "end" | "5" => Barline::Final,
                    "dashed" | "dotted" | "broken" | "4" | "7" => Barline::Dashed,
                    "tick" | "tick2" => Barline::Tick,
                    "short" | "short2" => Barline::Short,
                    _ => return,
                };
                self.f.barlines.push((h.bar, b));
            }
            "Tempo" => {
                let t = raw_text(c);
                let quarter = num::<f32>(c, "tempo").filter(|t| *t > 0.0).map_or(120.0, |t| t * 60.0);
                // A note in a font of its own may be lost; the tempo itself says which one it was.
                let lost = t.trim_start().strip_prefix('=').and_then(|n| n.trim().parse::<f32>().ok()).filter(|n| *n > 0.0);
                let beat = lost.and_then(|n| [(2, 0), (2, 1), (1, 0), (3, 0), (1, 1)].into_iter().map(|(b, d)| Dur::new(b, d)).find(|d| (d.ticks() as f32 / Q as f32 * n - quarter).abs() < 1.0));
                let (text, beat, bpm, shown) = match metronome(&t).or(lost.zip(beat).map(|(n, d)| (String::new(), d, n))) {
                    Some((w, d, n)) => (w, d, n, true),
                    None => (tidy(&t), Dur::new(2, 0), quarter, false),
                };
                self.f.tempos.push((clean, if hidden { String::new() } else { text }, beat, bpm.clamp(5.0, 999.0), shown && !hidden));
            }
            "RehearsalMark" => {
                let t = text_of(c);
                if !t.is_empty() && !hidden {
                    self.f.rehearsals.push((h.bar, t));
                }
            }
            "Dynamic" if !hidden => {
                let t = txt(c, "subtype").filter(|t| *t != "other-dynamics").map(String::from).unwrap_or_else(|| text_of(c));
                if !t.is_empty() {
                    self.f.marks.push((h.st, clean, MarkKind::Dynamic(t)));
                }
            }
            "StaffText" | "SystemText" | "Text" | "Expression" | "PlayTechAnnotation" | "Sticking" | "Capo" | "StringTunings" | "TripletFeel" => {
                let t = text_of(c);
                if !t.is_empty() && !hidden {
                    let style = if tag == "Expression" || txt(c, "style").is_some_and(|s| s.eq_ignore_ascii_case("expression")) {
                        TextStyle::Expression
                    } else if txt(c, "frameType").is_some_and(|f| f != "0") || txt(c, "frame") == Some("1") {
                        TextStyle::Boxed
                    } else {
                        TextStyle::Technique
                    };
                    self.f.marks.push((h.st, clean, MarkKind::Text(t, style)));
                }
            }
            "Harmony" if !hidden => self.harmony(c, h.st, clean),
            "FretDiagram" => {
                if let Some(x) = kid(c, "Harmony") {
                    self.harmony(x, h.st, clean);
                }
                if let Some(f) = frets(c).filter(|_| !hidden) {
                    self.f.marks.push((h.st, clean, MarkKind::Frets(f)));
                }
            }
            "FiguredBass" => {
                let sign = |x: N, t: &str| match num::<i32>(x, t) { Some(1) => "bb", Some(2) => "b", Some(3) => "n", Some(4) => "#", Some(5) => "x", Some(6) => "+", Some(7 | 8) => "\\", _ => "" };
                let t: Vec<String> = kids(c, "FiguredBassItem").map(|x| format!("{}{}{}", sign(x, "prefix"), txt(x, "digit").unwrap_or(""), sign(x, "suffix"))).filter(|t| !t.is_empty()).collect();
                let t = if t.is_empty() { text_of(c) } else { t.join("/") };
                if !t.is_empty() {
                    self.f.marks.push((h.st, clean, MarkKind::Figures(t)));
                }
            }
            "Marker" | "Jump" => self.jump(c, h.bar),
            "Spanner" => self.spanner(c, h),
            "endSpanner" => self.close(c, h),
            "HairPin" | "Ottava" | "Pedal" | "Trill" | "TextLine" | "Volta" | "PalmMute" | "LetRing" | "Vibrato" | "Glissando" => {
                if let Some(i) = c.attribute("id") {
                    self.open.insert(i.into(), (c, h.st, h.at, h.voice));
                }
            }
            "Symbol" | "HarpPedalDiagram" | "Image" | "FSymbol" | "Ambitus" | "SoundFlag" => say(&mut self.said, SIGNS),
            _ => {}
        }
    }

    fn harmony(&mut self, c: N<'a>, st: usize, at: i64) {
        let name = |t: Option<i32>| t.filter(|t| (-8..=40).contains(t)).map(|t| {
            let p = spelled(60, t - 14);
            format!("{}{}", STEP_NAMES[p.step as usize], match p.alter { -2 => "bb", -1 => "b", 1 => "#", 2 => "x", _ => "" })
        });
        let one = |n: N, said: &mut Said| {
            let kind = kid(n, "name").map(|x| chord_kind(&tidy(&raw(x)))).unwrap_or_else(|| match num::<i32>(n, "extension") {
                None | Some(1) => String::new(),
                Some(16) => "m".into(),
                Some(64) => "7".into(),
                Some(_) => {
                    say(said, "Kinds of chords in files of MuseScore 1 were left out; only the letter was kept");
                    String::new()
                }
            });
            let bass = name(num(n, "base").or(num(n, "bass"))).map_or(String::new(), |b| format!("/{b}"));
            format!("{}{kind}{bass}", name(num(n, "root")).unwrap_or_default())
        };
        let many: Vec<N> = kids(c, "harmonyInfo").collect();
        let t = if many.is_empty() { one(c, &mut self.said) } else { many.iter().map(|n| one(*n, &mut self.said)).collect::<Vec<_>>().join("|") };
        let t = if t.is_empty() { text_of(c) } else { t };
        if !t.is_empty() {
            let x = kid(c, "offset").or(kid(c, "pos")).and_then(|o| o.attribute("x")).and_then(|x| x.parse().ok()).filter(|x: &f32| x.is_finite()).unwrap_or(0.0);
            self.f.chords.push((st, at, x, t));
        }
    }
}

fn reduced(a: i64, b: i64) -> (i64, i64) {
    let (mut x, mut y) = (a.max(1), b.max(1));
    while y != 0 {
        (x, y) = (y, x % y);
    }
    (a.max(1) / x, b.max(1) / x)
}
/// Bars of a staff. A rest of many bars is also kept as one long extra bar, which goes.
fn measures(staff: N) -> impl Iterator<Item = N> {
    staff.children().filter(|m| m.has_tag_name("Measure") && num::<i32>(*m, "multiMeasureRest").unwrap_or(0) <= 0)
}
fn time_of(t: N) -> Option<(i64, i64)> {
    let (n, d) = match (num::<i64>(t, "sigN"), num::<i64>(t, "sigD")) {
        (Some(n), Some(d)) => (n, d),
        _ => (["nom1", "nom2", "nom3", "nom4"].iter().filter_map(|k| num::<i64>(t, k)).filter(|x| (0..100).contains(x)).sum(), num(t, "den")?),
    };
    ((1..100).contains(&n) && [1, 2, 4, 8, 16, 32].contains(&d)).then_some((n, d))
}
/// A chord diagram, lowest string first.
fn frets(c: N) -> Option<Vec<i8>> {
    let inner = kid(c, "fretDiagram").unwrap_or(c);
    let n = num::<usize>(c, "strings").unwrap_or(6).clamp(3, 10);
    let offset = num::<i32>(c, "fretOffset").unwrap_or(0).clamp(0, 24);
    let mut v = vec![-1i8; n];
    let fret = |f: i32| (f + offset).clamp(0, 30) as i8;
    for b in kids(inner, "barre") {
        let f = b.text().and_then(|t| t.trim().parse::<i32>().ok()).unwrap_or(1);
        let (a, z) = (b.attribute("start").and_then(|x| x.parse().ok()).unwrap_or(0usize), b.attribute("end").and_then(|x| x.parse::<i64>().ok()).filter(|e| *e >= 0).map_or(n - 1, |e| e as usize));
        for x in v.iter_mut().take(z.min(n - 1) + 1).skip(a) {
            *x = fret(f);
        }
    }
    for s in kids(inner, "string") {
        let Some(i) = s.attribute("no").and_then(|x| x.parse::<usize>().ok()).filter(|i| *i < n) else { continue };
        if let Some(m) = txt(s, "marker") {
            v[i] = if matches!(m, "circle" | "79") { 0 } else { -1 };
        }
        for d in kids(s, "dot") {
            if let Some(f) = d.attribute("fret").or(d.text()).and_then(|x| x.trim().parse::<i32>().ok()).filter(|f| *f > 0) {
                v[i] = v[i].max(fret(f));
            }
        }
    }
    v.iter().any(|f| *f >= 0).then_some(v)
}

// ---------------------------------------------------------------- the page

struct Page {
    w: f32,
    h: f32,
    /// top, right, bottom, left
    margins: [f32; 4],
    space: f32,
    multirest: bool,
    hide_empty: bool,
    names: bool,
}
fn page(score: N, style: Option<N>, version: u32) -> Page {
    let mut p = Page { w: 210.0, h: 297.0, margins: if version < 400 { [10.0, 10.0, 20.0, 10.0] } else { [15.0; 4] }, space: 1.75, multirest: false, hide_empty: false, names: false };
    let good = |v: f32| v.is_finite() && v > 0.0 && v < 2000.0;
    for s in style.into_iter().chain(kid(score, "Style")) {
        let get = |t: &str| num::<f32>(s, t).filter(|v| good(*v)).map(|v| v * 25.4);
        p.w = get("pageWidth").unwrap_or(p.w);
        p.h = get("pageHeight").unwrap_or(p.h);
        p.margins[0] = get("pageOddTopMargin").unwrap_or(p.margins[0]);
        p.margins[2] = get("pageOddBottomMargin").unwrap_or(p.margins[2]);
        p.margins[3] = get("pageOddLeftMargin").unwrap_or(p.margins[3]);
        p.margins[1] = get("pagePrintableWidth").map_or(p.margins[1], |w| p.w - w - p.margins[3]);
        p.space = num(s, "Spatium").or(num(s, "spatium")).filter(|v| good(*v)).unwrap_or(p.space);
        p.names |= txt(s, "hideInstrumentNameIfOneInstrument") == Some("0");
        p.multirest |= txt(s, "createMultiMeasureRests") == Some("1");
        p.hide_empty |= txt(s, "hideEmptyStaves") == Some("1");
    }
    p.space = num(score, "Spatium").filter(|v| good(*v)).unwrap_or(p.space);
    let layout = score.children().chain(kid(score, "Style").into_iter().flat_map(|s| s.children())).find(|c| c.has_tag_name("page-layout"));
    if let Some(l) = layout {
        // Versions 1 and 2 count in 144ths of an inch.
        let get = |n: N, t: &str| num::<f32>(n, t).filter(|v| good(v / 5.0)).map(|v| v * 25.4 / 144.0);
        if txt(l, "pageFormat") == Some("Letter") {
            (p.w, p.h) = (215.9, 279.4);
        }
        p.w = get(l, "page-width").unwrap_or(p.w);
        p.h = get(l, "page-height").unwrap_or(p.h);
        if let Some(m) = kids(l, "page-margins").find(|m| m.attribute("type") != Some("even")) {
            for (i, t) in ["top-margin", "right-margin", "bottom-margin", "left-margin"].iter().enumerate() {
                p.margins[i] = get(m, t).unwrap_or(p.margins[i]);
            }
        }
    }
    p
}

// ---------------------------------------------------------------- the notes as MusicXML

impl Reader<'_> {
    /// Octave lines are silent in the file: the notes under them are kept as they look.
    fn octaves(&self, st: usize, at: i64) -> i32 {
        self.f.lines.iter().filter(|l| l.st == st && l.from <= at && at < l.to).map(|l| match l.kind {
            SpanKind::Oct8va => 1,
            SpanKind::Oct8vb => -1,
            SpanKind::Oct15ma => 2,
            SpanKind::Oct15mb => -2,
            _ => 0,
        }).sum()
    }
    /// A microtone sign holds for the same note until the barline, and over a tie, as on paper.
    /// The file only has it at the note where it is drawn.
    fn settle_signs(&mut self) {
        let mut order: Vec<usize> = (0..self.f.items.len()).collect();
        order.sort_by_key(|x| (self.f.items[*x].shown, self.f.items[*x].at));
        type Name = (i32, Option<i32>);
        let mut here = (usize::MAX, 0);
        let mut bar: HashMap<Name, i32> = HashMap::new();
        let mut held: HashMap<(usize, usize, Name), i32> = HashMap::new();
        let tab: Vec<bool> = self.parts.iter().flat_map(|p| p.staves.iter().enumerate().map(|(k, s)| k > 0 && s.clef.starts_with("TAB"))).collect();
        // What each staff holds, for the tablature under it: that has no signs of its own.
        let mut drawn: HashMap<(usize, i64, i32), i32> = HashMap::new();
        for x in order {
            let i = &mut self.f.items[x];
            let (shown, at) = (i.shown, i.at);
            if here != (i.shown, i.bar) {
                here = (i.shown, i.bar);
                bar.clear();
            }
            let (st, voice) = (i.st, i.voice);
            for t in i.grace.iter_mut().flat_map(|g| g.0.iter_mut()).chain(i.tones.iter_mut()) {
                let name = (t.midi, t.spell);
                let tied = held.remove(&(st, voice, name));
                if tab.get(shown) == Some(&true) {
                    t.fine = drawn.get(&(shown - 1, at, t.midi)).copied();
                } else if t.signed {
                    // A sign that only repeats what holds already was asked for.
                    if t.fine.is_some() && t.acc == "cautionary" && bar.get(&name) != t.fine.as_ref() {
                        t.acc = "";
                    }
                    match t.fine {
                        Some(c) => bar.insert(name, c),
                        None => bar.remove(&name),
                    };
                } else {
                    t.fine = tied.or(bar.get(&name).copied());
                }
                if let Some(c) = t.fine {
                    drawn.insert((shown, at, t.midi), c);
                }
                if let Some(c) = t.fine.filter(|_| t.tie) {
                    held.insert((st, voice, name), c);
                }
            }
        }
    }
    fn note(&self, o: &mut String, t: &Tone, i: &Item, part: &PartInfo, first: bool, grace: Option<(&str, bool)>) {
        let local = i.shown - part.first;
        let clef = part.staves[local].clef.as_str();
        let (perc, tab) = (clef.starts_with("PERC"), clef.starts_with("TAB"));
        *o += if i.hidden { "<note print-object=\"no\">" } else { "<note>" };
        if let Some((_, slash)) = grace {
            *o += if slash { "<grace slash=\"yes\"/>" } else { "<grace/>" };
        }
        if !first {
            *o += "<chord/>";
        }
        if perc {
            let d = 38 - t.line;
            let _ = write!(o, "<unpitched><display-step>{}</display-step><display-octave>{}</display-octave></unpitched>", STEP_NAMES[d.rem_euclid(7) as usize], d.div_euclid(7));
        } else {
            let low = t.midi - part.trans.1;
            let p = match t.spell.filter(|f| pc(*f) == low.rem_euclid(12)) {
                Some(f) => spelled(low, f),
                None => Pitch::from_midi(low, 0),
            };
            let alter = t.fine.map_or(p.alter as f32, |c| c as f32 / 100.0);
            let _ = write!(o, "<pitch><step>{}</step><alter>{}</alter><octave>{}</octave></pitch>", STEP_NAMES[p.step as usize], alter, p.octave as i32 + self.octaves(i.st, i.at));
        }
        if grace.is_none() {
            let _ = write!(o, "<duration>{}</duration>", i.dur);
        }
        if t.tie {
            *o += "<tie type=\"start\"/>";
        }
        let _ = write!(o, "<voice>{}</voice>", self.voice(i, part));
        let _ = write!(o, "<type>{}</type>", grace.map_or(i.ty.as_str(), |g| g.0));
        if grace.is_none() {
            self.rhythm(o, i);
        }
        if !t.acc.is_empty() {
            let _ = write!(o, "<accidental {}=\"yes\">natural</accidental>", t.acc);
        }
        if !i.stem.is_empty() && grace.is_none() {
            let _ = write!(o, "<stem>{}</stem>", i.stem);
        }
        if !t.head.is_empty() || t.paren {
            let _ = write!(o, "<notehead{}>{}</notehead>", if t.paren { " parentheses=\"yes\"" } else { "" }, if t.head.is_empty() { "normal" } else { t.head });
        }
        let _ = write!(o, "<staff>{}</staff>", local + 1);
        let mut tech = t.tech.clone();
        if let Some(to) = t.bend_to {
            let there = self.f.items.iter().filter(|x| x.st == i.st && x.at == to && !x.tones.is_empty()).min_by_key(|x| x.voice != i.voice);
            let goal = there.and_then(|x| x.tones.iter().find(|y| y.string.is_some() && y.string == t.string).or(x.tones.first()));
            if let Some(g) = goal.filter(|g| g.midi > t.midi) {
                let _ = write!(tech, "<bend><bend-alter>{}</bend-alter></bend>", g.midi - t.midi);
            }
        }
        // On a staff with notes, strings only matter where a finger or a number names them.
        if let Some(s) = t.string.filter(|_| tab || t.tech.contains("string number") || t.tech.contains("<fingering>")) {
            let _ = write!(tech, "<string>{}</string>", s + 1);
            if let (true, Some(f)) = (tab, t.fret) {
                let _ = write!(tech, "<fret>{f}</fret>");
            }
        }
        if t.tech.contains("<!--lv-->") && grace.is_none() {
            *o += "<notations><tied type=\"let-ring\"/></notations>";
        }
        if grace.is_none() && first {
            if i.small {
                *o += "<cue/>";
            }
            *o += &i.lyrics;
            self.signs(o, i);
        }
        if !tech.is_empty() {
            let _ = write!(o, "<notations><technical>{tech}</technical></notations>");
        }
        *o += "</note>";
    }
    fn voice(&self, i: &Item, part: &PartInfo) -> String {
        // A guest from the other staff gets a voice of its own there.
        format!("{:02}", if i.shown == i.st { i.voice + 1 } else { 5 + 4 * (i.st - part.first) + i.voice })
    }
    fn rhythm(&self, o: &mut String, i: &Item) {
        *o += &"<dot/>".repeat(i.dots);
        let pair = i.arts.contains("type=\"start\"") || i.arts.contains("type=\"stop\"");
        if pair && i.ratio == (1, 1) {
            *o += "<time-modification><actual-notes>2</actual-notes><normal-notes>1</normal-notes></time-modification>";
        } else if i.ratio != (1, 1) {
            let _ = write!(o, "<time-modification><actual-notes>{}</actual-notes><normal-notes>{}</normal-notes>", i.ratio.0, i.ratio.1);
            if !i.base.is_empty() {
                let _ = write!(o, "<normal-type>{}</normal-type>", i.base);
            }
            *o += "</time-modification>";
        }
    }
    fn signs(&self, o: &mut String, i: &Item) {
        if i.stop || !i.arts.is_empty() || !i.notat.is_empty() {
            *o += "<notations>";
            if i.stop {
                *o += "<tuplet type=\"stop\"/>";
            }
            *o += &i.notat;
            if !i.arts.is_empty() {
                let _ = write!(o, "<articulations>{}</articulations>", i.arts);
            }
            *o += "</notations>";
        }
    }

    fn to_xml(&self, title: &str, page: &Page) -> String {
        let mut o = String::from("<?xml version=\"1.0\"?><score-partwise version=\"4.0\">");
        let _ = write!(o, "<work><work-title>{}</work-title></work>", esc(title));
        let k = page.space.clamp(0.5, 3.5) / 10.0;
        let _ = write!(o, "<defaults><scaling><millimeters>{}</millimeters><tenths>40</tenths></scaling><page-layout><page-height>{}</page-height><page-width>{}</page-width><page-margins type=\"both\">", k * 40.0, page.h / k, page.w / k);
        for (t, v) in ["top-margin", "right-margin", "bottom-margin", "left-margin"].iter().zip(page.margins) {
            let _ = write!(o, "<{t}>{}</{t}>", v.max(0.0) / k);
        }
        o += "</page-margins></page-layout></defaults><part-list>";
        for (i, p) in self.parts.iter().enumerate() {
            let _ = write!(o, "<score-part id=\"P{i}\"><part-name>{0}</part-name><part-abbreviation>{1}</part-abbreviation><score-instrument id=\"I{i}\"><instrument-name>{0}</instrument-name>", esc(&p.name), esc(&p.abbr));
            if !p.sound.is_empty() {
                let _ = write!(o, "<instrument-sound>{}</instrument-sound>", esc(&p.sound));
            }
            let _ = write!(o, "</score-instrument><midi-instrument id=\"I{i}\">");
            if let Some(g) = p.program.filter(|g| (0..128).contains(g)) {
                let _ = write!(o, "<midi-program>{}</midi-program>", g + 1);
            }
            let _ = write!(o, "<volume>{}</volume><pan>{}</pan></midi-instrument></score-part>", p.volume, p.pan);
        }
        o += "</part-list>";
        // Every bar of every staff, and the visitors from other staves.
        let mut by: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
        for (x, i) in self.f.items.iter().enumerate() {
            by.entry((self.part_of(i.st), i.bar)).or_default().push(x);
        }
        for (pi, p) in self.parts.iter().enumerate() {
            let _ = write!(o, "<part id=\"P{pi}\">");
            for (b, bar) in self.bars.iter().enumerate() {
                let usual = bar.ts.0 * WHOLE / bar.ts.1;
                let _ = write!(o, "<measure number=\"{}\"{}>", b + 1, if bar.len != usual { " implicit=\"yes\"" } else { "" });
                if b == 0 || bar.shown {
                    o += "<attributes>";
                    if b == 0 {
                        let _ = write!(o, "<divisions>{Q}</divisions>");
                    }
                    let _ = write!(o, "<time{}><beats>{}</beats><beat-type>{}</beat-type></time>", bar.sign.map_or(String::new(), |s| format!(" symbol=\"{s}\"")), bar.ts.0, bar.ts.1);
                    if b == 0 {
                        self.attributes(&mut o, p);
                    }
                    o += "</attributes>";
                }
                let mut at = bar.start;
                let mut go = |o: &mut String, to: i64| {
                    if to > at {
                        let _ = write!(o, "<forward><duration>{}</duration></forward>", to - at);
                    } else if to < at {
                        let _ = write!(o, "<backup><duration>{}</duration></backup>", at - to);
                    }
                    at = to;
                };
                let mut v: Vec<&Item> = by.get(&(pi, b)).into_iter().flatten().map(|x| &self.f.items[*x]).collect();
                v.sort_by_key(|i| (i.st, i.voice, i.at));
                for i in v {
                    go(&mut o, i.at);
                    if i.tones.is_empty() {
                        o += if i.hidden { "<note print-object=\"no\">" } else { "<note>" };
                        let _ = write!(o, "<rest{}/><duration>{}</duration><voice>{}</voice>", if i.whole_bar { " measure=\"yes\"" } else { "" }, i.dur, self.voice(i, p));
                        if !i.whole_bar {
                            let _ = write!(o, "<type>{}</type>", i.ty);
                            self.rhythm(&mut o, i);
                        }
                        let _ = write!(o, "<staff>{}</staff>", i.shown - p.first + 1);
                        self.signs(&mut o, i);
                        o += "</note>";
                    } else {
                        for (tones, ty, slash) in &i.grace {
                            for (k, t) in tones.iter().enumerate() {
                                self.note(&mut o, t, i, p, k == 0, Some((ty, *slash)));
                            }
                        }
                        for (k, t) in i.tones.iter().enumerate() {
                            self.note(&mut o, t, i, p, k == 0, None);
                        }
                    }
                    go(&mut String::new(), i.at + i.dur);
                }
                go(&mut o, bar.start + bar.len);
                o += "</measure>";
            }
            o += "</part>";
        }
        o + "</score-partwise>"
    }
    fn attributes(&self, o: &mut String, p: &PartInfo) {
        let _ = write!(o, "<staves>{}</staves>", p.staves.len());
        for (k, s) in p.staves.iter().enumerate() {
            // A clef at the very start wins over the usual one of the instrument.
            let c = clef_of(&s.clef).0;
            let set = self.f.clefs.iter().find(|x| x.0 == p.first + k && x.1 == 0).map(|x| x.2);
            let c = if matches!(c, Clef::Tab | Clef::Percussion) { c } else { set.filter(|x| !matches!(x, Clef::Tab | Clef::Percussion)).unwrap_or(c) };
            let (sign, line, oct) = match c {
                Clef::Treble => ("G", 2, 0),
                Clef::Treble8vb => ("G", 2, -1),
                Clef::Treble8va => ("G", 2, 1),
                Clef::Soprano => ("C", 1, 0),
                Clef::Alto => ("C", 3, 0),
                Clef::Tenor => ("C", 4, 0),
                Clef::Bass => ("F", 4, 0),
                Clef::Bass8vb => ("F", 4, -1),
                Clef::Percussion => ("percussion", 3, 0),
                Clef::Tab => ("TAB", 5, 0),
            };
            let _ = write!(o, "<clef number=\"{}\"><sign>{sign}</sign><line>{line}</line><clef-octave-change>{oct}</clef-octave-change></clef>", k + 1);
            if c == Clef::Tab || s.lines != 5 {
                let _ = write!(o, "<staff-details number=\"{}\"><staff-lines>{}</staff-lines>", k + 1, s.lines);
                if c == Clef::Tab && p.tuning.len() >= 3 {
                    for (i, m) in p.tuning.iter().take(10).enumerate() {
                        let t = Pitch::from_midi(*m, 0);
                        let _ = write!(o, "<staff-tuning line=\"{}\"><tuning-step>{}</tuning-step><tuning-alter>{}</tuning-alter><tuning-octave>{}</tuning-octave></staff-tuning>", i + 1, STEP_NAMES[t.step as usize], t.alter, t.octave);
                    }
                }
                *o += "</staff-details>";
            }
        }
        if p.trans != (0, 0) {
            let _ = write!(o, "<transpose><diatonic>{}</diatonic><chromatic>{}</chromatic></transpose>", p.trans.0, p.trans.1);
        }
    }

    // ------------------------------------------------------------ everything else, straight into the score

    fn place(&self, at: i64) -> (usize, i64) {
        let b = self.bar_at(at);
        (b, at - self.bars[b].start)
    }
    fn finish(mut self, s: &mut Score) -> Said {
        let n = s.staves.len();
        let f = std::mem::take(&mut self.f);
        let mut said = std::mem::take(&mut self.said);
        let near = |a: Tick, b: Tick| (a - b).abs() <= Q / 64;
        // The event of a staff that starts at a place, its own voice first.
        let find = |s: &Score, st: usize, at: i64, voice: usize| -> Option<(usize, usize, usize, Tick)> {
            let (b, t) = self.place(at);
            let cell = s.staves.get(st)?.cells.get(b)?;
            [voice, 0, 1, 2, 3].into_iter().find_map(|v| {
                let mut p = 0;
                for (i, e) in cell.voices[v.min(3)].iter().enumerate() {
                    if near(p, t) && !e.is_rest() {
                        return Some((b, v.min(3), i, p));
                    }
                    p += e.ticks();
                }
                None
            })
        };
        let mirrored = |s: &Score, st: usize| s.staves.get(st).map_or(true, |x| x.mirror.is_some());
        let mut shown: HashMap<(usize, i64, usize), usize> = HashMap::new();
        let mut moved = false;
        for i in f.items.iter().filter(|i| !i.tones.is_empty()) {
            if i.shown != i.st {
                shown.insert((i.st, i.at, i.voice), i.shown);
                moved = true;
            }
        }
        if moved {
            say(&mut said, "Notes that cross to the other staff were written there, and their beams divided");
        }
        let seat = |st: usize, at: i64, v: usize| shown.get(&(st, at, v)).copied().unwrap_or(st);
        // Beams chosen by hand.
        let mut prev: Option<&Item> = None;
        for i in &f.items {
            let follows = prev.is_some_and(|p| p.st == i.st && p.bar == i.bar && p.voice == i.voice && !p.tones.is_empty() && p.at + p.dur == i.at && p.shown == i.shown);
            prev = Some(i);
            let mode = i.beam.filter(|m| follows || *m == BeamMode::None);
            if (mode.is_none() && !i.sub) || i.tones.is_empty() || !["eighth", "16th", "32nd", "64th", "128th"].contains(&i.ty.as_str()) {
                continue;
            }
            if let Some((b, v, x, _)) = find(s, i.shown, i.at, i.voice) {
                let e = &mut s.cell_mut(i.shown, b).voices[v][x];
                e.beam = mode.unwrap_or_default();
                e.sub = i.sub;
            }
        }
        // The importer writes C major where it was told nothing.
        s.bar_mut(0).key = None;
        for &(st, bar, k) in &f.keys {
            if st >= n || s.staves[st].kind != StaffKind::Standard {
                continue;
            }
            let k = k as i8;
            match s.bars[bar].key {
                None if bar == 0 || s.key_at(bar) != k => s.bar_mut(bar).key = Some(k),
                Some(old) if (old - k) % 12 != 0 => say(&mut said, "Instruments with a key signature of their own were given the main one"),
                _ => {}
            }
        }
        s.bar_mut(0).key.get_or_insert(0);
        for (st, at, c) in f.clefs {
            if at > 0 && at < self.end() && st < n && !matches!(s.staves[st].kind, StaffKind::Tab | StaffKind::Percussion) && !matches!(c, Clef::Tab | Clef::Percussion) {
                let (b, tick) = self.place(at);
                if s.clef_at(st, b, tick) != c {
                    let v = &mut s.cell_mut(st, b).clefs;
                    v.retain(|x| x.tick != tick);
                    v.push(ClefChange { tick, clef: c });
                    v.sort_by_key(|x| x.tick);
                }
            }
        }
        for (b, j) in f.barlines {
            s.bar_mut(b).barline = j;
        }
        for (b, start, end) in f.repeats {
            let x = s.bar_mut(b);
            x.repeat_start |= start;
            x.repeat_end = x.repeat_end.max(end);
        }
        for (b, j) in f.jumps {
            if !s.bars[b].jumps.contains(&j) {
                s.bar_mut(b).jumps.push(j);
            }
        }
        for (b, t) in f.rehearsals {
            if s.bars[b].rehearsal.is_none() {
                s.bar_mut(b).rehearsal = Some(Rehearsal { text: t, ..Default::default() });
            }
        }
        for (b, k) in f.breaks {
            if b + 1 < self.bars.len() {
                s.setup.breaks.insert(b, k);
            }
        }
        if f.tempos.iter().any(|t| t.0 == 0) {
            s.bar_mut(0).tempos.clear();
        }
        for (at, text, beat, bpm, show_bpm) in f.tempos {
            let (b, tick) = self.place(at.min(self.end() - 1));
            let v = &mut s.bar_mut(b).tempos;
            if !v.iter().any(|t| t.tick == tick) {
                v.push(Tempo { id: new_id(), tick, text, bpm, beat, show_bpm, capsule: false, dx: 0.0, dy: 0.0, look: Default::default() });
                v.sort_by_key(|t| t.tick);
            }
        }
        for (st, b, i) in f.instr {
            if st < n && b > 0 {
                s.cell_mut(st, b).instr = Some(i);
            }
        }
        // Two chords at one place were set side by side by hand: they share the time there.
        let mut chords = f.chords;
        chords.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)).then(a.2.total_cmp(&b.2)));
        let mut marks = f.marks;
        let mut i = 0;
        while i < chords.len() {
            let (st, at) = (chords[i].0, chords[i].1);
            let n = chords[i..].iter().take_while(|c| (c.0, c.1) == (st, at)).count();
            let bar = &self.bars[self.bar_at(at)];
            let until = chords.get(i + n).filter(|c| c.0 == st).map_or(i64::MAX, |c| c.1).min(bar.start + bar.len);
            if n > 1 {
                say(&mut said, "Chord symbols that stood at the same note were spread over its time");
            }
            for (k, c) in chords[i..i + n].iter().enumerate() {
                marks.push((st, at + (until - at).max(0) * k as i64 / n as i64, MarkKind::Chord(c.3.clone())));
            }
            i += n;
        }
        for (st, at, kind) in marks {
            if mirrored(s, st) {
                continue;
            }
            let (b, tick) = self.place(at.min(self.end() - 1));
            let v = &mut s.cell_mut(st, b).marks;
            if !v.iter().any(|m| m.tick == tick && m.kind == kind) {
                v.push(Mark { id: new_id(), tick, kind, dx: 0.0, dy: 0.0, look: Default::default() });
            }
        }
        for (st, b0, k) in f.similes {
            if mirrored(s, st) {
                continue;
            }
            if k == 1 {
                let c = s.cell_mut(st, b0);
                c.simile = true;
                c.voices = Default::default();
                continue;
            }
            say(&mut said, "Signs that repeat two or four bars were written out");
            for b in b0..(b0 + k).min(self.bars.len()) {
                if self.bars[b].len == self.bars[b - k].len {
                    let mut v = s.staves[st].cells[b - k].voices.clone();
                    v.iter_mut().flatten().for_each(|e| e.id = new_id());
                    s.cell_mut(st, b).voices = v;
                }
            }
        }
        for l in f.lines {
            let whole = l.kind.system();
            let st = if whole { 0 } else { seat(l.st, l.from, l.voice) };
            if !whole && mirrored(s, st) || st >= n {
                continue;
            }
            let on_notes = matches!(l.kind, SpanKind::Slur | SpanKind::GlissLine | SpanKind::GlissWavy);
            let (b0, t0, b1, t1, voice);
            if on_notes {
                if seat(l.st1, l.to, l.voice) != st {
                    say(&mut said, "Slurs and glissandos between two staves were left out");
                    continue;
                }
                let (Some(a), Some(z)) = (find(s, st, l.from, l.voice), find(s, st, l.to, l.voice)) else {
                    say(&mut said, "Lines whose ends could not be found were left out");
                    continue;
                };
                (b0, t0, b1, t1, voice) = (a.0, a.3, z.0, z.3, a.1);
            } else {
                (b0, t0) = self.place(l.from);
                // The last note that starts before the line stops.
                let bar = self.bar_at(l.to - 1);
                let stop = l.to - self.bars[bar].start;
                let mut last = if bar == b0 { t0 } else { 0 };
                if !matches!(l.kind, SpanKind::Volta) {
                    for v in &s.cell(st, bar).voices {
                        let mut p = 0;
                        for e in v {
                            if p < stop - Q / 64 && p > last {
                                last = p;
                            }
                            p += e.ticks();
                        }
                    }
                }
                (b1, t1, voice) = (bar, last, if l.kind == SpanKind::Trill { l.voice } else { 0 });
            }
            let t0 = if l.kind == SpanKind::Volta { 0 } else { t0 };
            s.spans.push(Span { id: new_id(), kind: l.kind, staff: s.staves[st].id, b0, t0, b1, t1, voice: voice as u8, text: l.text, side: 0, dx: 0.0, dy: 0.0, bend: Bend::default() });
        }
        for p in &self.parts {
            for (k, _) in p.staves.iter().enumerate().filter(|x| x.1.small) {
                if let Some(t) = s.staves.get_mut(p.first + k) {
                    t.size = 0.7;
                }
            }
        }
        said
    }
}

// ---------------------------------------------------------------- the file

const DAMAGED: &str = "This MuseScore file is damaged and can't be opened.";

/// The score and, in version 4, its style.
fn unpack(data: &[u8]) -> Result<(String, Option<String>), String> {
    if !data.starts_with(b"PK") {
        return Ok((String::from_utf8_lossy(data).trim_start_matches('\u{feff}').to_string(), None));
    }
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(data)).map_err(|_| DAMAGED)?;
    let names: Vec<String> = z.file_names().map(String::from).collect();
    let mut read = |n: &str| -> Option<String> {
        let mut v = vec![];
        z.by_name(n).ok()?.take(300_000_000).read_to_end(&mut v).ok()?;
        Some(String::from_utf8_lossy(&v).trim_start_matches('\u{feff}').to_string())
    };
    let listed = read("META-INF/container.xml").and_then(|c| {
        let d = Document::parse(&c).ok()?;
        let n = d.descendants().filter(|n| n.has_tag_name("rootfile")).filter_map(|n| n.attribute("full-path")).find(|p| p.ends_with(".mscx"))?;
        Some(n.to_string())
    });
    let main = listed.filter(|n| names.contains(n)).or_else(|| names.iter().find(|n| n.ends_with(".mscx") && !n.contains('/')).cloned());
    let text = main.and_then(|n| read(&n)).ok_or("This MuseScore file has no score inside.")?;
    Ok((text, read("score_style.mss")))
}

/// Read `.mscz` or `.mscx` bytes.
pub fn import(data: &[u8]) -> Result<(Score, Vec<String>), String> {
    let (text, style) = unpack(data)?;
    let opt = || roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    let doc = Document::parse_with_options(&text, opt()).map_err(|e| format!("This isn't a MuseScore score, or it is damaged: {e}."))?;
    let style = style.as_ref().and_then(|s| Document::parse_with_options(s, opt()).ok());
    let root = doc.root_element();
    if !root.has_tag_name("museScore") {
        return Err("This is an XML file, but not a MuseScore score.".into());
    }
    let v: Vec<u32> = root.attribute("version").unwrap_or("3.0").split('.').map(|x| x.parse().unwrap_or(0)).collect();
    let version = v[0].min(1000) * 100 + v.get(1).copied().unwrap_or(0).min(99);
    // Version 1 has no element around the score.
    let score = kid(root, "Score").unwrap_or(root);
    let styles = style.as_ref().and_then(|d| d.root_element().children().find(|c| c.has_tag_name("Style")));
    let setting = |t: &str| styles.into_iter().chain(kid(score, "Style")).any(|s| txt(s, t) == Some("1"));
    let mut r = Reader { said: Said::new(), version, division: num(score, "Division").filter(|d| (1..100_000).contains(d)).unwrap_or(480), concert: setting("concertPitch"), bars: vec![], parts: vec![], f: Found::default(), quarters: [0; 2], open: HashMap::new() };
    let staves: Vec<N> = kids(score, "Staff").collect();
    let Some(first) = staves.first() else { return Err("This MuseScore file has no music in it.".into()) };
    r.measure(*first);
    if r.bars.is_empty() {
        return Err("The score in this MuseScore file has no bars.".into());
    }
    let mut seats: Vec<(N, usize, usize)> = vec![];
    let (mut next, mut st) = (0, 0);
    for p in kids(score, "Part") {
        let all = kids(p, "Staff").count();
        if all == 0 {
            continue;
        }
        r.part(p, st);
        for k in 0..all {
            if let Some(x) = staves.get(next).filter(|_| k < 8) {
                seats.push((*x, r.parts.len() - 1, st + k));
            }
            next += 1;
        }
        st += all.min(8);
    }
    if seats.is_empty() {
        return Err("This MuseScore file has no instruments in it.".into());
    }
    if version < 200 {
        r.lines_apart(score, true);
    }
    for (x, part, st) in seats {
        r.open.clear();
        r.staff(x, part, st);
    }
    r.settle_late();
    r.settle_signs();
    if let Some(m) = kid(score, "SpannerMap") {
        r.lines_apart(m, false);
    }
    for b in staves.iter().flat_map(|s| s.children()).filter(|c| matches!(c.tag_name().name(), "VBox" | "TBox" | "HBox" | "FBox")) {
        for t in b.descendants().filter(|c| c.has_tag_name("Text")) {
            let style = txt(t, "style").filter(|s| s.parse::<i32>().is_err()).or(txt(t, "subtype")).unwrap_or("").to_lowercase();
            let w = text_of(t);
            if !w.is_empty() {
                r.f.frames.push((style, w));
            }
        }
    }
    let tag = |name: &str| kids(score, "metaTag").find(|t| t.attribute("name") == Some(name)).map(|t| tidy(&raw(t))).filter(|t| !t.is_empty());
    let mut frames = std::mem::take(&mut r.f.frames);
    let mut framed = |names: &[&str]| frames.iter().position(|f| names.contains(&f.0.as_str())).map(|i| frames.remove(i).1);
    let title = framed(&["title"]).or_else(|| tag("workTitle")).or_else(|| tag("movementTitle")).unwrap_or("Imported score".into());
    let subtitle = framed(&["subtitle"]).or_else(|| tag("subtitle")).unwrap_or_default();
    let composer = framed(&["composer"]).or_else(|| tag("composer")).unwrap_or_default();
    let lyricist = framed(&["lyricist", "poet"]).or_else(|| tag("lyricist")).or_else(|| tag("poet")).unwrap_or_default();
    let arranger = tag("arranger").filter(|a| !composer.contains(a.as_str()));
    let page = page(score, styles, version);

    let xml = r.to_xml(&title, &page);
    let (mut s, mut report) = crate::musicxml::import(xml.as_bytes())?;
    s.style.quarter_arrows = r.quarters[1] > r.quarters[0];
    s.meta.subtitle = subtitle;
    s.meta.composer = match arranger {
        Some(a) if composer.is_empty() => format!("arr. {a}"),
        Some(a) => format!("{composer}, arr. {a}"),
        None => composer,
    };
    s.meta.lyricist = lyricist;
    s.meta.copyright = tag("copyright").unwrap_or_default();
    s.concert = r.concert;
    s.setup.multirest = page.multirest;
    s.setup.hide_empty = page.hide_empty;
    if s.parts.len() == 1 && !page.names {
        (s.setup.names_first, s.setup.names_next) = (Names::None, Names::None);
    }
    let said = r.finish(&mut s);
    crate::edit::check_sums(&s).map_err(|e| format!("The file could be read, but its bars don't add up ({e})."))?;
    report.extend(said.into_iter().map(|(k, n)| if n > 1 { format!("{k} ({n} times)") } else { k.to_string() }));
    if !frames.is_empty() {
        let t = frames.iter().take(12).map(|f| format!("“{}”", f.1.chars().take(60).collect::<String>())).collect::<Vec<_>>().join(", ");
        report.push(format!("Text in frames that was left out: {t}"));
    }
    report.dedup();
    Ok((s, report))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::check_sums;
    use crate::engrave::{layout, View};

    /// A chord: length, and for every note its sound and spelling.
    fn ch(ty: &str, notes: &[(i32, i32)], more: &str) -> String {
        let n: String = notes.iter().map(|(p, t)| format!("<Note><pitch>{p}</pitch><tpc>{t}</tpc></Note>")).collect();
        format!("<Chord>{more}<durationType>{ty}</durationType>{n}</Chord>")
    }
    fn part(staves: usize, ins: &str) -> String {
        let s: String = (0..staves).map(|i| format!("<Staff id=\"{}\"><StaffType group=\"pitched\"><name>stdNormal</name></StaffType></Staff>", i + 1)).collect();
        format!("<Part>{s}<trackName>x</trackName>{ins}</Part>")
    }
    fn wrap(version: &str, inner: &str) -> String {
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<museScore version=\"{version}\"><Score><Division>480</Division>{inner}</Score></museScore>")
    }
    fn zipped(files: &[(&str, &str)]) -> Vec<u8> {
        use std::io::Write as _;
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        for (n, t) in files {
            z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(t.as_bytes()).unwrap();
        }
        z.finish().unwrap().into_inner()
    }
    fn open(t: &str) -> (Score, Vec<String>) {
        let (s, l) = import(t.as_bytes()).unwrap();
        check_sums(&s).unwrap();
        layout(&s, &View::full(&s));
        crate::perform::perform(&s);
        (s, l)
    }
    fn sounds(s: &Score, st: usize, b: usize, v: usize) -> Vec<Vec<i32>> {
        s.staves[st].cells[b].voices[v].iter().map(|e| e.notes.iter().map(|n| n.pitch.midi() as i32).collect()).collect()
    }

    /// A piano score as versions 3 and 4 write it.
    fn piano() -> String {
        let ins = "<Instrument id=\"piano\"><longName>Piano</longName><shortName>Pno.</shortName><instrumentId>keyboard.piano</instrumentId><clef staff=\"2\">F</clef><Channel><program value=\"0\"/></Channel></Instrument>";
        let q = |p, t| ch("quarter", &[(p, t)], "");
        let one = format!(
            "<VBox><Text><style>title</style><text>My <b>Waltz</b></text></Text><Text><style>composer</style><text>Me</text></Text></VBox>\
             <Measure><startRepeat/><voice><KeySig><concertKey>-3</concertKey></KeySig><TimeSig><sigN>3</sigN><sigD>4</sigD></TimeSig>\
             <Tempo><tempo>2.5</tempo><text><b>Allegro</b> <sym>metNoteQuarterUp</sym> = 150</text></Tempo><Dynamic><subtype>mf</subtype></Dynamic>\
             <Spanner type=\"HairPin\"><HairPin><subtype>0</subtype></HairPin><next><location><measures>1</measures></location></next></Spanner>\
             {}{}{}</voice><voice><location><fractions>1/4</fractions></location>{}</voice></Measure>",
            ch("quarter", &[(63, 11), (67, 15)], "<Lyrics><syllabic>begin</syllabic><text>La</text></Lyrics><Spanner type=\"Slur\"><Slur/><next><location><fractions>1/2</fractions></location></next></Spanner>"),
            q(70, 12),
            q(72, 14),
            ch("half", &[(60, 14)], ""),
        );
        let two = format!(
            "<Measure><endRepeat>2</endRepeat><voice><Spanner type=\"Volta\"><Volta><beginText>1.</beginText><endings>1</endings></Volta><next><location><measures>1</measures></location></next></Spanner>\
             <Tuplet><normalNotes>2</normalNotes><actualNotes>3</actualNotes><baseNote>eighth</baseNote></Tuplet>{0}{0}{0}<endTuplet/>{1}{1}</voice></Measure>",
            ch("eighth", &[(75, 11)], ""),
            q(74, 16)
        );
        let three = "<Measure><voice><Rest><durationType>measure</durationType><duration>3/4</duration></Rest><BarLine><subtype>end</subtype></BarLine></voice></Measure>";
        let low = format!("<Measure><voice><KeySig><concertKey>-3</concertKey></KeySig><TimeSig><sigN>3</sigN><sigD>4</sigD></TimeSig>{}</voice></Measure><Measure><voice>{}<Clef><concertClefType>G</concertClefType></Clef>{}</voice></Measure>{three}", ch("half", &[(48, 14)], "<dots>1</dots>"), ch("half", &[(51, 11)], ""), q(60, 14));
        wrap("3.02", &format!("<Style><pageWidth>8.27</pageWidth><pageHeight>11.69</pageHeight><Spatium>1.5</Spatium></Style><metaTag name=\"copyright\">Mine &amp; yours</metaTag>{}<Staff id=\"1\">{one}{two}{three}</Staff><Staff id=\"2\">{low}</Staff>", part(2, ins)))
    }
    fn is_piano(s: &Score) {
        assert_eq!((s.bars.len(), s.staves.len()), (3, 2));
        assert_eq!((s.meta.title.as_str(), s.meta.composer.as_str(), s.meta.copyright.as_str()), ("My Waltz", "Me", "Mine & yours"));
        assert_eq!(sounds(s, 0, 0, 0), [vec![63, 67], vec![70], vec![72]]);
        assert_eq!(s.staves[0].cells[0].voices[0][0].notes[0].pitch, Pitch::new(2, -1, 4), "E flat, not D sharp");
        assert_eq!(sounds(s, 0, 0, 1).concat(), [60]);
        assert_eq!(sounds(s, 0, 1, 0).concat(), [75, 75, 75, 74, 74]);
        assert_eq!(sounds(s, 1, 1, 0).concat(), [51, 60]);
        assert_eq!((s.bars[0].key, s.time_at(0).num, s.time_at(0).den), (Some(-3), 3, 4));
        assert_eq!((s.clef_at(1, 0, 0), s.clef_at(1, 1, 2 * Q), s.clef_at(1, 2, 0)), (Clef::Bass, Clef::Treble, Clef::Treble));
        assert!(s.bars[0].repeat_start && s.bars[1].repeat_end == 2 && s.bars[2].barline == Barline::Final);
        let t = &s.bars[0].tempos;
        assert!(t.len() == 1 && t[0].text == "Allegro" && t[0].bpm == 150.0 && t[0].show_bpm, "{t:?}");
        let has = |k: SpanKind, b0, t0, b1, t1| s.spans.iter().any(|x| x.kind == k && (x.b0, x.t0, x.b1, x.t1) == (b0, t0, b1, t1));
        assert!(has(SpanKind::Slur, 0, 0, 0, 2 * Q), "{:?}", s.spans);
        assert!(has(SpanKind::Cresc, 0, 0, 0, 2 * Q), "{:?}", s.spans);
        assert!(s.spans.iter().any(|x| x.kind == SpanKind::Volta && x.text == "1." && (x.b0, x.b1) == (1, 1)));
        assert!(s.staves[0].cells[0].marks.iter().any(|m| m.kind == MarkKind::Dynamic("mf".into())));
        assert_eq!(s.staves[0].cells[0].voices[0][0].lyrics.len(), 1);
    }
    #[test]
    fn a_piano_score_arrives() {
        let (s, l) = open(&piano());
        is_piano(&s);
        assert!(l.is_empty(), "nothing to report: {l:?}");
        assert!((s.setup.staff_mm - 6.0).abs() < 0.01, "{}", s.setup.staff_mm);
    }
    #[test]
    fn a_packed_score_reads_the_same() {
        let c = "<container><rootfiles><rootfile full-path=\"a.mscx\"/><rootfile full-path=\"Pictures/x.png\"/></rootfiles></container>";
        let other = wrap("3.02", "");
        for f in [&[("Excerpts/1_x/x.mscx", other.as_str()), ("META-INF/container.xml", c), ("a.mscx", &piano())][..], &[("Excerpts/x.mscx", &other), ("b.mscx", &piano())]] {
            is_piano(&import(&zipped(f)).unwrap().0);
        }
        let style = "<museScore version=\"4.40\"><Style><hideEmptyStaves>1</hideEmptyStaves></Style></museScore>";
        assert!(import(&zipped(&[("a.mscx", &piano()), ("score_style.mss", style)])).unwrap().0.setup.hide_empty);
        assert!(import(&zipped(&[("readme.txt", "hi")])).is_err());
    }
    #[test]
    fn versions_one_and_two() {
        // No voices: places are ticks, and lines and tuplets have numbers.
        let note = |ty: &str, p: i32, t: i32, more: &str| ch(ty, &[(p, t)], more);
        let trip = note("eighth", 62, 16, "<Tuplet>7</Tuplet>");
        let body = format!(
            "<Staff id=\"1\"><Measure number=\"1\"><KeySig><accidental>1</accidental></KeySig><TimeSig><sigN>4</sigN><sigD>4</sigD></TimeSig>\
             <HairPin id=\"2\"><subtype>1</subtype></HairPin>{}<Tuplet id=\"7\"><normalNotes>2</normalNotes><actualNotes>3</actualNotes><baseNote>eighth</baseNote></Tuplet>{trip}{trip}{trip}<endSpanner id=\"2\"/>{}\
             <tick>480</tick><Chord><track>1</track><durationType>quarter</durationType><Note><track>1</track><pitch>55</pitch><tpc>15</tpc></Note></Chord></Measure>\
             <Measure number=\"2\"><Rest><durationType>measure</durationType><duration z=\"4\" n=\"4\"/></Rest></Measure></Staff>",
            note("quarter", 60, 14, "<Slur type=\"start\" id=\"3\"/>"),
            note("half", 64, 18, "<Slur type=\"stop\" id=\"3\"/>")
        );
        let (s, l) = open(&wrap("2.06", &format!("{}{body}", part(1, "<Instrument><longName>Flute</longName></Instrument>"))));
        assert_eq!(sounds(&s, 0, 0, 0).concat(), [60, 62, 62, 62, 64], "{l:?}");
        assert_eq!(sounds(&s, 0, 0, 1).concat(), [55]);
        assert_eq!(s.bars[0].key, Some(1));
        let has = |s: &Score, k: SpanKind, t1: Tick| s.spans.iter().any(|x| x.kind == k && x.b0 == 0 && x.t0 == 0 && (x.t1 - t1).abs() < Q / 64);
        assert!(has(&s, SpanKind::Slur, 2 * Q) && has(&s, SpanKind::Dim, Q + 2 * Q / 3), "{:?}", s.spans);

        // Version 1: nothing around the score, lines before the music, two sharps with a natural.
        let one = format!(
            "<museScore version=\"1.14\"><Division>480</Division><HairPin><track>0</track><subtype>0</subtype><tick2>1920</tick2></HairPin>\
             <Part><Staff><cleflist><clef tick=\"0\" idx=\"4\"/></cleflist></Staff><name><html-data><html><head><style>p</style></head><body><p>Cello</p></body></html></name></Part>"
        )
        .replace("</html></name>", "</html></html-data></name>")
            + &format!(
                "<Staff id=\"1\"><Measure number=\"1\"><KeySig><tick>0</tick><subtype>18</subtype></KeySig><TimeSig><tick>0</tick><den>4</den><nom1>4</nom1></TimeSig>{}{}</Measure></Staff></museScore>",
                note("half", 50, 16, ""),
                note("half", 54, 20, "<Tremolo><subtype>4</subtype></Tremolo>")
            );
        // Two half notes that tremble into each other fill half the bar.
        let (s, l) = open(&one);
        assert_eq!(s.bars[0].key, Some(2), "{l:?}");
        assert_eq!(s.clef_at(0, 0, 0), Clef::Bass);
        assert_eq!(sounds(&s, 0, 0, 0).concat()[..2], [50, 54]);
        assert!(s.spans.iter().any(|x| x.kind == SpanKind::Cresc));
        assert!(s.parts[0].name.contains("Cello") || s.staves.len() == 1);
    }
    #[test]
    fn newest_lines_have_names_for_their_ends() {
        let n = |id: &str, p: i32, t: i32, tie: &str| format!("<Chord><eid>c{id}</eid><durationType>half</durationType><Note><eid>n{id}</eid>{tie}<pitch>{p}</pitch><tpc>{t}</tpc></Note></Chord>");
        let time = "<TimeSig><sigN>4</sigN><sigD>4</sigD></TimeSig>";
        let body = format!(
            "{}<Staff id=\"1\"><Measure><eid>m1</eid><voice>{time}{}{}</voice></Measure><Measure><eid>m2</eid><voice>{}{}</voice></Measure></Staff>\
             <SpannerMap><Slur><eid>s</eid><startElement>ca</startElement><endElement>cc</endElement></Slur><Volta><endings>1, 2</endings><beginText>1.-2.</beginText><startElement>m1</startElement><endElement>m2</endElement></Volta>\
             <Ottava><subtype>8va</subtype><startTick>1/2</startTick><ticks>1/1</ticks><track>0</track><track2>0</track2></Ottava></SpannerMap>",
            part(1, "<Instrument><InstrumentLabel><longName>Violin</longName></InstrumentLabel><instrumentId>strings.violin</instrumentId></Instrument>"),
            n("a", 60, 14, ""),
            n("b", 62, 16, "<Tie><startElement>nb</startElement><endElement>nc</endElement></Tie>"),
            n("c", 62, 16, ""),
            n("d", 64, 18, "")
        );
        let (s, l) = open(&wrap("4.60", &body));
        assert!(s.spans.iter().any(|x| x.kind == SpanKind::Slur && (x.b0, x.t0, x.b1, x.t1) == (0, 0, 1, 0)), "{:?} {l:?}", s.spans);
        assert!(s.spans.iter().any(|x| x.kind == SpanKind::Volta && x.text == "1.-2." && (x.b0, x.b1) == (0, 1)));
        assert!(s.staves[0].cells[0].voices[0][1].notes[0].tie);
        // The octave line lifts only what is under it.
        assert!(s.spans.iter().any(|x| x.kind == SpanKind::Oct8va && (x.b0, x.t0, x.b1, x.t1) == (0, 2 * Q, 1, 0)));
        assert_eq!(sounds(&s, 0, 0, 0).concat(), [60, 74]);
        assert_eq!(sounds(&s, 0, 1, 0).concat(), [74, 64]);
    }
    #[test]
    fn transposing_players_keep_their_sound() {
        let ins = "<Instrument><longName>B♭ Clarinet</longName><instrumentId>wind.reed.clarinet.bflat</instrumentId><transposeDiatonic>-1</transposeDiatonic><transposeChromatic>-2</transposeChromatic></Instrument>";
        // Sounding B flat, written C; the key is C for the audience and D for the player.
        let m = |key: &str| format!("<Staff id=\"1\"><Measure><voice><KeySig>{key}</KeySig><TimeSig><sigN>2</sigN><sigD>4</sigD></TimeSig><Chord><durationType>half</durationType><Note><pitch>70</pitch><tpc>12</tpc><tpc2>14</tpc2></Note></Chord></voice></Measure></Staff>");
        for (v, k) in [("4.20", "<concertKey>0</concertKey><actualKey>2</actualKey>"), ("3.02", "<accidental>2</accidental>")] {
            let (s, _) = open(&wrap(v, &format!("{}{}", part(1, ins), m(k))));
            assert_eq!(s.staves[0].cells[0].voices[0][0].notes[0].pitch, Pitch::new(6, -1, 4));
            assert_eq!(s.key_at(0), 0, "version {v}");
        }
    }
    #[test]
    fn guitar_tab_graces_tremolo_and_pickup() {
        let p = "<Part><Staff id=\"1\"><StaffType group=\"tablature\"><name>tab6StrCommon</name><lines>6</lines></StaffType></Staff><Instrument><longName>Guitar</longName><instrumentId>pluck.guitar</instrumentId><StringData><frets>24</frets><string>40</string><string>45</string><string>50</string><string>55</string><string>59</string><string>64</string></StringData></Instrument></Part>";
        let n = |p: i32, t: i32, s: i32, f: i32| format!("<Note><pitch>{p}</pitch><tpc>{t}</tpc><fret>{f}</fret><string>{s}</string></Note>");
        let body = format!(
            "{p}<Staff id=\"1\"><Measure len=\"1/4\"><voice><TimeSig><sigN>4</sigN><sigD>4</sigD></TimeSig><Chord><durationType>quarter</durationType>{}</Chord></voice></Measure>\
             <Measure><voice><Harmony><root>14</root><name>m7</name><base>15</base></Harmony><Chord><durationType>eighth</durationType><acciaccatura/>{}</Chord><Chord><durationType>half</durationType><Tremolo><subtype>c16</subtype></Tremolo>{}</Chord><Chord><durationType>half</durationType>{}</Chord><Chord><durationType>half</durationType><Articulation><subtype>articStaccatoAbove</subtype></Articulation>{}</Chord></voice></Measure></Staff>",
            n(64, 18, 0, 0), n(65, 13, 0, 1), n(67, 15, 0, 3), n(69, 17, 0, 5), n(45, 17, 4, 0)
        );
        let (s, l) = open(&wrap("4.20", &body));
        assert_eq!(s.bar_len(0), Q, "{l:?}");
        assert_eq!(s.staves[0].kind, StaffKind::Tab);
        assert_eq!(sounds(&s, 0, 1, 0).concat(), [67, 69, 45]);
        let v = &s.staves[0].cells[1].voices[0];
        assert!(v[0].ticks() == Q && v[1].ticks() == Q && v[2].ticks() == 2 * Q);
        assert!(!v[0].grace.is_empty() && s.staves[0].cells[1].marks.iter().any(|m| m.kind == MarkKind::Chord("Cm7/G".into())), "{:?}", s.staves[0].cells[1].marks);
    }
    #[test]
    fn drums_keep_their_lines() {
        let p = "<Part><Staff id=\"1\"><StaffType group=\"percussion\"><name>perc5Line</name></StaffType></Staff><Instrument><longName>Drumset</longName><instrumentId>drum.group.set</instrumentId><useDrumset>1</useDrumset><Drum pitch=\"38\"><head>normal</head><line>3</line><voice>0</voice><name>Snare</name><stem>1</stem></Drum><Drum pitch=\"42\"><head>cross</head><line>-1</line></Drum></Instrument></Part>";
        let (s, l) = open(&wrap("4.20", &format!("{p}<Staff id=\"1\"><Measure><voice><TimeSig><sigN>2</sigN><sigD>4</sigD></TimeSig>{}{}</voice></Measure></Staff>", ch("quarter", &[(38, 16)], ""), ch("quarter", &[(42, 20)], ""))));
        let v = &s.staves[0].cells[0].voices[0];
        assert_eq!((v.len(), s.staves[0].kind), (2, StaffKind::Percussion), "{l:?}");
        // C5 is the third space, half a step above the middle line; G5 sits on top of the staff.
        assert_eq!((v[0].notes[0].pitch.diatonic(), v[1].notes[0].pitch.diatonic()), (35, 39));
    }
    #[test]
    fn metronome_marks_are_understood() {
        let q = char::from_u32(NOTE_SIGN + 3).unwrap();
        assert_eq!(metronome(&format!("Fast ({q}. = 92.5)")), Some(("Fast".into(), Dur::new(2, 1), 92.5)));
        assert_eq!(metronome(&format!("{q} = 80 dolce")).unwrap().0, "dolce");
        assert_eq!(metronome("Lento"), None);
    }
    #[test]
    fn quarter_tones_are_kept() {
        let n = |p: i32, t: i32, sign: &str, more: &str| {
            let a = if sign.is_empty() { String::new() } else { format!("<Accidental><role>1</role><subtype>{sign}</subtype></Accidental>") };
            format!("<Chord><durationType>quarter</durationType><Note>{a}<pitch>{p}</pitch><tpc>{t}</tpc>{more}</Note></Chord>")
        };
        let tie = "<Spanner type=\"Tie\"><Tie/><next><location><fractions>1/4</fractions></location></next></Spanner>";
        let (half, three, low) = ("accidentalQuarterToneSharpStein", "accidentalThreeQuarterTonesSharpStein", "accidentalThreeQuarterTonesFlatZimmermann");
        let bars = [
            // The second C stands under the sign of the first; the one an octave higher doesn't.
            n(60, 14, half, "") + &n(60, 14, "", "") + &n(72, 14, "", "") + &n(60, 14, "accidentalNatural", ""),
            n(65, 13, three, "") + &n(71, 19, low, "") + &n(69, 17, "accidentalKoron", "") + &n(60, 14, half, tie),
            // Tied over the barline, and then plain again.
            n(60, 14, "", "") + &n(60, 14, "", "") + &n(67, 15, "accidentalOdd", "<tuning>-20</tuning>") + &n(67, 15, "accidentalNatural", ""),
        ];
        let score = |ins: &str, bars: &[String]| {
            let m: String = bars.iter().map(|b| format!("<Measure><voice>{b}</voice></Measure>")).collect();
            wrap("4.20", &format!("{}<Staff id=\"1\">{m}</Staff>", part(1, ins)))
        };
        let tones = |s: &Score| -> Vec<Vec<i32>> { s.staves[0].cells.iter().map(|c| c.voices[0].iter().flat_map(|e| &e.notes).map(|n| n.pitch.tone()).collect()).collect() };
        let ins = "<Instrument><longName>Flute</longName><clef>G</clef></Instrument>";
        let (s, l) = open(&score(ins, &bars));
        assert_eq!(tones(&s), [[6050, 6050, 7200, 6000], [6650, 6950, 6833, 6050], [6050, 6000, 6680, 6700]]);
        assert!(!s.style.quarter_arrows && l.is_empty(), "{l:?}");
        // The letters stay as written.
        assert_eq!(s.staves[0].cells[1].voices[0].iter().map(|e| e.notes[0].pitch.step).collect::<Vec<_>>(), [3, 6, 5, 0]);

        // A clarinet in B flat: the written D sounds a tone lower, the quarter tone included.
        let b = "<Instrument><longName>Clarinet</longName><transposeDiatonic>-1</transposeDiatonic><transposeChromatic>-2</transposeChromatic></Instrument>";
        let (s, _) = open(&score(b, &[n(60, 14, half, "<tpc2>16</tpc2>") + &n(60, 14, "", "<tpc2>16</tpc2>")]));
        assert_eq!(tones(&s)[0][..2], [6050, 6050]);

        // Tablature under a staff takes the signs from it, and stays linked.
        let g = "<Part><Staff id=\"1\"><StaffType group=\"pitched\"><name>stdNormal</name></StaffType></Staff><Staff id=\"2\"><StaffType group=\"tablature\"><name>tab6StrCommon</name><lines>6</lines></StaffType></Staff><Instrument><longName>Guitar</longName><instrumentId>pluck.guitar</instrumentId><StringData><frets>24</frets><string>40</string><string>45</string><string>50</string><string>55</string><string>59</string><string>64</string></StringData></Instrument></Part>";
        let m = |sign: &str| format!("<Measure><voice>{}{}</voice></Measure>", n(65, 13, sign, ""), n(67, 15, "", ""));
        let (s, _) = open(&wrap("4.20", &format!("{g}<Staff id=\"1\">{}</Staff><Staff id=\"2\">{}</Staff>", m(three), m(""))));
        assert_eq!(tones(&s)[0], [6650, 6700]);
        assert!(s.staves[1].mirror.is_some());

        // The names of version 2, with arrows, and tuning that no sign shows.
        let (s, l) = open(&score(ins, &[n(60, 14, "natural arrow up", "") + &n(62, 16, "flat arrow down", "") + &n(64, 18, "", "<tuning>50</tuning>")]));
        assert_eq!(tones(&s)[0][..3], [6050, 6050, 6400]);
        assert!(s.style.quarter_arrows && l.iter().any(|x| x.starts_with("Tuning")), "{l:?}");
        assert_eq!([microtone("accidentalFiveQuarterTonesFlatArrowDown"), microtone("accidentalSharp"), microtone("accidentalWrong")], [Some((-250, true)), None, None]);
    }
    #[test]
    fn what_real_lead_sheets_taught() {
        let bar = "<Harmony><root>17</root><name>7</name><offset x=\"4.7\" y=\"0\"/></Harmony><Harmony><root>14</root><name>ma7</name></Harmony>";
        let body = format!(
            "{}<Staff id=\"1\"><Measure><Marker><text></text><label>Repeat</label></Marker><voice><TimeSig><sigN>4</sigN><sigD>4</sigD></TimeSig><Tempo><tempo>2.5</tempo><text><b></b><font face=\"ScoreText\"/><b> = 150</b></text></Tempo>{bar}\
             <Spanner type=\"Volta\"><Volta><beginText>&lt;font size=&quot;9.7&quot;/&gt;&lt;b&gt;1.&lt;/b&gt;</beginText></Volta><next><location><measures>1</measures></location></next></Spanner>{}</voice></Measure></Staff>",
            part(1, "<Instrument><longName>Piano</longName></Instrument>"),
            ch("whole", &[(60, 14)], "")
        );
        let (s, l) = open(&wrap("3.01", &body));
        let m: Vec<_> = s.staves[0].cells[0].marks.iter().map(|m| (m.tick, m.kind.clone())).collect();
        assert_eq!(m, [(0, MarkKind::Chord("Cmaj7".into())), (2 * Q, MarkKind::Chord("A7".into()))]);
        let t = &s.bars[0].tempos[0];
        assert!(t.show_bpm && t.text.is_empty() && t.bpm == 150.0 && t.beat == Dur::new(2, 0));
        assert!(s.spans.iter().any(|x| x.kind == SpanKind::Volta && x.text == "1."));
        assert_eq!(s.setup.names_first, Names::None);
        assert_eq!(l.len(), 1, "{l:?}");
        for (a, b) in [("mi7", "m7"), ("min7b5", "m7b5"), ("Maj9", "maj9"), ("t7", "maj7"), ("o7", "dim7"), ("m7", "m7"), ("sus4", "sus4"), ("mi(ma7)", "m(maj7)"), ("°", "°"), ("maj7", "maj7"), ("", "")] {
            assert_eq!(chord_kind(a), b);
        }
    }
    #[test]
    fn damage_is_refused_politely() {
        for junk in [&b""[..], b"hello", b"PK\x03\x04nothing", b"<score-partwise/>", b"<museScore version=\"3.0\"/>", b"<museScore version=\"3.0\"><Score><Staff/></Score></museScore>"] {
            assert!(import(junk).is_err_and(|e| e.len() > 10));
        }
        let src = piano().into_bytes();
        let mut x = 77u64;
        let mut below = |n: usize| {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (x >> 33) as usize % n
        };
        let mut ok = 0;
        for round in 0..400 {
            let mut d = src.clone();
            for _ in 0..1 + below(5) {
                // Mostly numbers, so that the file stays readable but makes no sense.
                let i = below(d.len());
                match (i..d.len()).find(|i| d[*i].is_ascii_digit()) {
                    Some(i) if round % 4 > 0 => d[i] = b"0123456789-/"[below(12)],
                    _ => d[i] = b"0123456789\"<>/a "[below(16)],
                }
            }
            if let Ok((s, _)) = import(&d) {
                ok += 1;
                check_sums(&s).unwrap();
                layout(&s, &View::full(&s));
                crate::perform::perform(&s);
            }
        }
        println!("{ok} of 400 damaged files still opened");
        assert!(ok > 50);
    }
    /// A folder of real scores, kept outside the repository.
    #[test]
    fn a_folder_of_real_files() {
        let Some(dir) = std::env::var_os("VILLAWOLF_MUSESCORE_TESTS") else { return };
        let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "mscz" || e == "mscx")).collect();
        files.sort();
        let mut crashed = 0;
        for p in files {
            let data = std::fs::read(&p).unwrap_or_default();
            let r = std::panic::catch_unwind(|| {
                let (s, l) = import(&data)?;
                check_sums(&s)?;
                layout(&s, &View::full(&s));
                Ok::<_, String>(format!("{} bars, {} staves, {} notes; {}", s.bars.len(), s.staves.len(), s.note_count(), l.join(" | ")))
            });
            crashed += r.is_err() as usize;
            println!("{}: {}", p.file_name().unwrap().to_string_lossy(), r.map_or("CRASHED".to_string(), |r| r.unwrap_or_else(|e| format!("refused, {e}"))));
        }
        assert_eq!(crashed, 0);
    }
}
