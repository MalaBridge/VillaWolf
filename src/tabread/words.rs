//! Words on the page: letters joined into lines, and what a line says about the music.

use super::sheet::{Box4, Sign};

#[derive(Clone, Debug)]
pub struct Words {
    pub text: String,
    pub bb: Box4,
    pub em: f32,
}
impl Words {
    pub fn x(&self) -> f32 {
        (self.bb[0] + self.bb[2]) / 2.0
    }
    pub fn y(&self) -> f32 {
        (self.bb[1] + self.bb[3]) / 2.0
    }
}
fn join(a: Box4, b: Box4) -> Box4 {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

/// Join letters that stand side by side. `wide` is the largest gap inside a line, in letter heights:
/// about 0.25 keeps single words apart, 1 joins sentences.
pub fn lines(signs: &[&Sign], wide: f32) -> Vec<Words> {
    // A foot-line is shared by a line of text, whatever the height of its letters.
    let mut v: Vec<&&Sign> = signs.iter().filter(|s| !s.text.trim().is_empty() && s.em > 1.0 && s.text.chars().all(|c| !('\u{E000}'..='\u{F8FF}').contains(&c))).collect();
    v.sort_by(|a, b| a.bb[0].total_cmp(&b.bb[0]));
    let mut out: Vec<(Words, f32, f32)> = vec![]; // with foot and right edge of the last letter
    for s in v {
        // A note in front of "= 120" is a tall "q" in many fonts, standing on the line.
        let hang = s.bb[3] - s.bb[1] < 0.95 * s.em && s.text.chars().any(|c| "gjpqy,;Q()[]{}|".contains(c));
        let high = s.text.chars().any(|c| "'\"-–—~=^*°′″".contains(c));
        let foot = s.bb[3];
        let hit = out.iter_mut().filter(|(w, f, r)| {
            let k = w.em.max(s.em);
            let close = s.bb[0] - *r < wide * k && s.bb[0] - *r > -0.35 * k;
            let level = if hang || high { s.bb[1] < *f && s.bb[3] > *f - 0.8 * k } else { (foot - *f).abs() < 0.16 * k };
            close && level && (w.em / s.em).max(s.em / w.em) < 1.25
        }).min_by(|a, b| (s.bb[0] - a.2).abs().total_cmp(&(s.bb[0] - b.2).abs()));
        match hit {
            Some((w, f, r)) => {
                if s.bb[0] - *r > 0.17 * s.em {
                    w.text.push(' ');
                }
                w.text.push_str(&s.text);
                w.bb = join(w.bb, s.bb);
                if !hang && !high {
                    *f = foot;
                }
                *r = s.bb[2];
            }
            None => {
                let f = if hang { s.bb[3] - 0.2 * s.em } else if high { s.bb[3] + if s.text == "=" { 0.15 } else { 0.25 } * s.em } else { foot };
                out.push((Words { text: s.text.clone(), bb: s.bb, em: s.em }, f, s.bb[2]))
            }
        }
    }
    let mut out: Vec<Words> = out.into_iter().map(|x| x.0).collect();
    out.iter_mut().for_each(|w| w.text = w.text.trim().replace(['\u{a0}', '\u{ad}'], " "));
    out.retain(|w| !w.text.is_empty());
    out.sort_by(|a, b| a.bb[1].total_cmp(&b.bb[1]).then(a.bb[0].total_cmp(&b.bb[0])));
    out
}

/// A note name to a pitch class.
fn class(s: &str) -> Option<i32> {
    let mut c = s.chars();
    let i = "CDEFGAB".find(c.next()?.to_ascii_uppercase())?;
    let k = [0, 2, 4, 5, 7, 9, 11][i];
    match c.as_str() {
        "" => Some(k),
        "#" | "♯" => Some((k + 1) % 12),
        "b" | "♭" => Some((k + 11) % 12),
        _ => None,
    }
}
pub const GUITAR: [u8; 6] = [64, 59, 55, 50, 45, 40];
pub fn standard(strings: usize) -> Vec<u8> {
    match strings {
        4 => vec![43, 38, 33, 28],
        5 => vec![43, 38, 33, 28, 23],
        7 => vec![64, 59, 55, 50, 45, 40, 35],
        8 => vec![64, 59, 55, 50, 45, 40, 35, 30],
        _ => GUITAR.to_vec(),
    }
}
/// Named strings, given from the highest, as the pitches nearest to the usual ones.
pub fn near_standard(names: &[i32]) -> Vec<u8> {
    let std = standard(names.len());
    names.iter().zip(std).map(|(n, s)| {
        let d = (n - s as i32).rem_euclid(12);
        (s as i32 + if d > 6 { d - 12 } else { d }) as u8
    }).collect()
}
/// "Drop D", "E A D G B E", "Standard tuning", "Half-step down".
pub fn tuning(t: &str, strings: usize) -> Option<Vec<u8>> {
    let low = t.to_lowercase();
    let mut std = standard(strings);
    let about = low.contains("tun") || low.contains("afina") || low.contains("stimm") || low.contains("accord");
    if low.contains("drop d") && !low.contains("drop db") {
        *std.last_mut()? -= 2;
        return Some(std);
    }
    if low.contains("drop c#") || low.contains("drop db") {
        std.iter_mut().for_each(|x| *x -= 1);
        *std.last_mut()? -= 2;
        return Some(std);
    }
    if low.contains("drop c") {
        std.iter_mut().for_each(|x| *x -= 2);
        *std.last_mut()? -= 2;
        return Some(std);
    }
    for (words, by) in [(["half step down", "half-step down", "1/2 step down"], 1), (["whole step down", "whole-step down", "full step down"], 2)] {
        if words.iter().any(|w| low.contains(w)) {
            std.iter_mut().for_each(|x| *x -= by);
            return Some(std);
        }
    }
    if low.contains("standard") && (about || low.trim() == "standard" || low.contains("e standard")) {
        return Some(std);
    }
    // Names written one after the other, from the lowest string.
    let rest = match low.rfind([':', '=']) {
        Some(i) if about && t.is_char_boundary(i) => &t[i + 1..],
        _ => t,
    };
    let names: Vec<&str> = rest.split(|c: char| c.is_whitespace() || "-,/".contains(c)).filter(|x| !x.is_empty()).collect();
    let mut found: Vec<i32> = if names.len() == strings { names.iter().filter_map(|n| class(n)).collect() } else { vec![] };
    if found.len() != strings && about && names.len() == 1 {
        // "EADGBE" in one word.
        let mut parts: Vec<String> = vec![];
        for c in names[0].chars() {
            match (c, parts.last_mut()) {
                ('#' | 'b' | '♯' | '♭', Some(l)) if l.len() == 1 => l.push(c),
                _ => parts.push(c.to_string()),
            }
        }
        found = parts.iter().filter_map(|n| class(n)).collect();
    }
    if found.len() == strings {
        found.reverse();
        return Some(near_standard(&found));
    }
    None
}
/// "Capo fret 2", "Capo. 3", "Capo II".
pub fn capo(t: &str) -> Option<u8> {
    let low = t.to_lowercase();
    let rest = &low[low.find("capo")? + 4..];
    let word = rest.split(|c: char| !c.is_alphanumeric()).find(|w| !w.is_empty() && !["fret", "on", "at", "traste", "the"].contains(w))?;
    let n = word.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse::<u8>().ok().or_else(|| ["i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x"].iter().position(|r| *r == word).map(|i| i as u8 + 1))?;
    (1..=12).contains(&n).then_some(n)
}
/// The number after "=" in a metronome mark.
pub fn tempo(t: &str) -> Option<f32> {
    let low = t.to_lowercase();
    let after = match low.find('=') {
        Some(i) => low[i + 1..].trim_start().trim_start_matches(['c', 'a', '.', ' ', '~']),
        None => {
            let i = low.find("bpm")?;
            let head = low[..i].trim_end();
            let s = head.rfind(|c: char| !c.is_ascii_digit() && c != '.').map_or(0, |i| i + head[i..].chars().next().map_or(1, char::len_utf8));
            &low[s..i]
        }
    };
    let n: f32 = after.trim().chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<String>().trim_end_matches('.').parse().ok()?;
    (20.0..=400.0).contains(&n).then_some(n)
}
/// How far a bend goes, in semitones.
pub fn bend(t: &str) -> Option<u8> {
    let t = t.trim().to_lowercase().replace(' ', "");
    Some(match t.as_str() {
        "full" | "1" => 2,
        "1/2" | "½" | "1⁄2" => 1,
        "1/4" | "¼" | "1⁄4" => 1,
        "11/2" | "1½" | "11⁄2" => 3,
        "2" => 4,
        _ => return None,
    })
}
/// "Intro", "Verse 2", "[Chorus]", "A" in a box is not decided here.
pub fn section(t: &str) -> bool {
    let low = t.trim().trim_matches(['[', ']', '(', ')', ':', '.']).to_lowercase();
    let first = low.split([' ', '-']).next().unwrap_or("");
    let first = first.trim_end_matches(|c: char| c.is_ascii_digit());
    low.chars().count() <= 32
        && ["intro", "verse", "chorus", "refrain", "bridge", "solo", "outro", "coda", "interlude", "pre", "prechorus", "riff", "ending", "breakdown", "theme", "verso", "refrão", "refrao", "ponte", "estrofe", "introdução", "introduction", "main", "hook", "instrumental", "fill"].contains(&first)
}
/// Old chord fonts keep the flat and the sharp on other signs.
pub fn tidy(t: &str) -> String {
    t.replace("¨", "♭").replace("©", "♯")
}
/// Reads like a chord name: "Am7", "F#m7b5/E", "N.C.".
pub fn chord(t: &str) -> bool {
    let t = &tidy(t.trim());
    if t == "N.C." || t == "NC" {
        return true;
    }
    if t.is_empty() || t.chars().count() > 14 || !t.starts_with(|c: char| ('A'..='G').contains(&c)) {
        return false;
    }
    let mut s = t[1..].trim_start_matches(['#', 'b', '♯', '♭']);
    if let Some((a, b)) = s.rsplit_once('/') {
        if b.starts_with(|c: char| ('A'..='G').contains(&c)) && b.chars().count() <= 2 {
            s = a;
        }
    }
    while !s.is_empty() {
        let n = s.len();
        for p in ["maj", "Maj", "min", "dim", "aug", "sus", "add", "no", "omit", "alt", "M", "m", "Δ", "°", "ø", "+", "-", "(", ")", ",", "#", "b", "♯", "♭", "/", "5"] {
            s = s.strip_prefix(p).unwrap_or(s);
        }
        s = s.trim_start_matches(|c: char| c.is_ascii_digit());
        if s.len() == n {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn words_are_understood() {
        assert_eq!(tuning("Drop D", 6).unwrap()[5], 38);
        assert_eq!(tuning("Tuning: E A D G B E", 6).unwrap(), GUITAR);
        assert_eq!(tuning("D A D G A D", 6).unwrap(), [62, 57, 55, 50, 45, 38]);
        assert_eq!(tuning("Tuning: EbAbDbGbBbEb", 6).unwrap(), [63, 58, 54, 49, 44, 39]);
        assert!(tuning("Standard Oil", 6).is_none());
        assert_eq!((capo("Capo fret 2"), capo("CAPO: 3rd fret"), capo("Capo VII"), capo("no idea")), (Some(2), Some(3), Some(7), None));
        assert_eq!((tempo("= 120"), tempo("Moderate 96 bpm"), tempo("q = 72.5"), tempo("6=D")), (Some(120.0), Some(96.0), Some(72.5), None));
        assert!(["Am7", "F#m7b5/E", "C", "Gsus4", "Bbmaj7", "E7(#9)", "D/F#"].iter().all(|c| chord(c)));
        assert!(!["Add", "Ballad", "Chorus", "Edition", "Bass"].iter().any(|c| chord(c)));
        assert!(section("[Verse 2]") && section("Pre-chorus") && section("Solo") && !section("Copyright 1999"));
    }
}
