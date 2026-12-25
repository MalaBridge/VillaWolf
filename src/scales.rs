//! Scales and chords by their notes: which scale fits some music, what a handful of notes is
//! called, and every way to hold a chord on a tuning.

use crate::guitar::tones;

/// Name and steps above the first note.
pub const SCALES: [(&str, &[i32]); 22] = [
    ("Major", &[0, 2, 4, 5, 7, 9, 11]),
    ("Natural minor", &[0, 2, 3, 5, 7, 8, 10]),
    ("Harmonic minor", &[0, 2, 3, 5, 7, 8, 11]),
    ("Melodic minor", &[0, 2, 3, 5, 7, 9, 11]),
    ("Major pentatonic", &[0, 2, 4, 7, 9]),
    ("Minor pentatonic", &[0, 3, 5, 7, 10]),
    ("Blues", &[0, 3, 5, 6, 7, 10]),
    ("Major blues", &[0, 2, 3, 4, 7, 9]),
    ("Dorian", &[0, 2, 3, 5, 7, 9, 10]),
    ("Phrygian", &[0, 1, 3, 5, 7, 8, 10]),
    ("Lydian", &[0, 2, 4, 6, 7, 9, 11]),
    ("Mixolydian", &[0, 2, 4, 5, 7, 9, 10]),
    ("Locrian", &[0, 1, 3, 5, 6, 8, 10]),
    ("Phrygian dominant", &[0, 1, 4, 5, 7, 8, 10]),
    ("Lydian dominant", &[0, 2, 4, 6, 7, 9, 10]),
    ("Altered", &[0, 1, 3, 4, 6, 8, 10]),
    ("Bebop dominant", &[0, 2, 4, 5, 7, 9, 10, 11]),
    ("Double harmonic", &[0, 1, 4, 5, 7, 8, 11]),
    ("Whole tone", &[0, 2, 4, 6, 8, 10]),
    ("Diminished, half–whole", &[0, 1, 3, 4, 6, 7, 9, 10]),
    ("Diminished, whole–half", &[0, 2, 3, 5, 6, 8, 9, 11]),
    ("Chromatic", &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]),
];
pub const DEGREES: [&str; 12] = ["1", "♭2", "2", "♭3", "3", "4", "♭5", "5", "♭6", "6", "♭7", "7"];

/// A name for each of the twelve notes, with flats or sharps.
pub fn note_name(pc: i32, flats: bool) -> &'static str {
    let i = pc.rem_euclid(12) as usize;
    if flats {
        ["C", "D♭", "D", "E♭", "E", "F", "G♭", "G", "A♭", "A", "B♭", "B"][i]
    } else {
        ["C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B"][i]
    }
}
/// Whether names around this first note are usually written with flats.
pub fn flats(root: i32, minor: bool) -> bool {
    matches!((root - if minor { 9 } else { 0 }).rem_euclid(12), 1 | 3 | 5 | 8 | 10)
}
pub fn is_minor(scale: usize) -> bool {
    SCALES[scale].1.contains(&3) && !SCALES[scale].1.contains(&4)
}

/// Scales for some notes, best first: (first note, scale). `weight`: how long each of the twelve
/// notes sounds; `last`: the lowest note at the end.
pub fn fits(weight: &[f32; 12], last: Option<i32>) -> Vec<(i32, usize)> {
    let all: f32 = weight.iter().sum();
    if all <= 0.0 {
        return vec![];
    }
    let mut out: Vec<(f32, i32, usize)> = vec![];
    for root in 0..12 {
        // The chromatic scale fits everything and says nothing.
        for (i, (_, steps)) in SCALES.iter().enumerate().take(SCALES.len() - 1) {
            let of = |s: i32| weight[(root + s).rem_euclid(12) as usize] / all;
            let inside: f32 = steps.iter().map(|s| of(*s)).sum();
            let unused = steps.iter().filter(|s| of(**s) == 0.0).count() as f32;
            let third = if steps.contains(&4) { of(4) } else { of(3) };
            let mut v = inside * 6.0 + of(0) * 1.2 + of(7) * 0.5 + third * 0.4 - unused * 0.12 - i as f32 * 0.015 - (steps.len() as f32 - 7.0).max(0.0) * 0.25;
            if last == Some(root) {
                v += 0.45;
            }
            out.push((v, root, i));
        }
    }
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.into_iter().take(4).map(|x| (x.1, x.2)).collect()
}

/// What notes sounding together are called; the first is the lowest.
pub fn chord_name(midi: &[i32]) -> Option<String> {
    const KINDS: [&str; 30] = ["", "m", "7", "m7", "maj7", "m7b5", "dim7", "dim", "aug", "sus4", "sus2", "6", "m6", "7sus4", "mM7", "add9", "madd9", "9", "m9", "maj9", "7b9", "7#9", "69", "7#5", "7b5", "11", "m11", "13", "maj7#11", "5"];
    let bass = midi.iter().min()?.rem_euclid(12);
    let mut have: Vec<i32> = midi.iter().map(|m| m.rem_euclid(12)).collect();
    have.sort();
    have.dedup();
    if have.len() < 2 {
        return None;
    }
    let mut best: Option<(i32, String)> = None;
    for root in have.iter().copied() {
        for (i, k) in KINDS.iter().enumerate() {
            let name = note_name(root, flats(root, k.starts_with('m') && !k.starts_with("maj")));
            let Some((_, need, may)) = tones(&format!("{name}{k}")) else { continue };
            if !need.iter().all(|n| have.contains(n)) || !have.iter().all(|h| need.contains(h) || may.contains(h)) {
                continue;
            }
            let left = may.iter().filter(|m| !have.contains(m)).count() as i32;
            let cost = i as i32 + left * 4 + if root == bass { 0 } else { 14 };
            if best.as_ref().is_none_or(|b| cost < b.0) {
                let over = if root == bass { String::new() } else { format!("/{}", note_name(bass, flats(root, k.starts_with('m')))) };
                best = Some((cost, format!("{name}{k}{over}")));
            }
        }
    }
    best.map(|b| b.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chords_get_their_names() {
        for (notes, name) in [
            (&[48, 52, 55][..], "C"),
            (&[45, 52, 57, 60, 64], "Am"),
            (&[43, 47, 50, 53], "G7"),
            (&[52, 55, 60], "C/E"),
            (&[50, 57, 60, 65], "Dm7"),
            (&[41, 48, 52, 57], "Fmaj7"),
            (&[46, 53, 58, 62, 65], "B♭"),
            (&[40, 47, 52], "E5"),
            (&[47, 50, 53, 57], "Bm7b5"),
        ] {
            assert_eq!(chord_name(notes).as_deref(), Some(name), "{notes:?}");
        }
        assert_eq!(chord_name(&[60, 72]), None);
        assert_eq!(chord_name(&[60, 61, 62, 63]), None);
    }
    #[test]
    fn scales_are_recognised() {
        let of = |notes: &[i32], last| {
            let mut w = [0.0; 12];
            notes.iter().for_each(|n| w[*n as usize % 12] += 1.0);
            fits(&w, last)[0]
        };
        let name = |(r, s): (i32, usize)| format!("{} {}", note_name(r, false), SCALES[s].0);
        assert_eq!(name(of(&[0, 2, 4, 5, 7, 9, 11, 0], Some(0))), "C Major");
        assert_eq!(name(of(&[9, 11, 0, 2, 4, 5, 8, 9], Some(9))), "A Harmonic minor");
        assert_eq!(name(of(&[4, 7, 9, 11, 2, 4], Some(4))), "E Minor pentatonic");
        assert!(fits(&[0.0; 12], None).is_empty());
    }
}
