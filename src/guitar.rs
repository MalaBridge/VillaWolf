//! Finds a playable shape for a chord name on any tuning.

use crate::model::STEP_SEMI;

fn root(t: &str) -> Option<(i32, &str)> {
    let mut c = t.chars();
    let i = "CDEFGAB".find(c.next()?.to_ascii_uppercase())?;
    let rest = c.as_str();
    Some(match rest.chars().next() {
        Some('b') => ((STEP_SEMI[i] + 11) % 12, &rest[1..]),
        Some('#') => ((STEP_SEMI[i] + 1) % 12, &rest[1..]),
        _ => (STEP_SEMI[i], rest),
    })
}
/// Pitch classes of a chord: (lowest note, essential notes, notes that may be left out).
pub fn tones(name: &str) -> Option<(i32, Vec<i32>, Vec<i32>)> {
    let name = name.trim().replace('♭', "b").replace('♯', "#");
    let (body, bass) = match name.split_once('/') {
        // "6/9" is a chord, not a bass note.
        Some((a, b)) if root(b).is_some() => (a.to_string(), root(b).map(|r| r.0)),
        _ => (name.replace("6/9", "69"), None),
    };
    let (r, q) = root(&body)?;
    let q = q.replace(['(', ')', ' ', ','], "").replace("maj", "M").replace("Maj", "M").replace("min", "m").replace('Δ', "M7").replace('-', "m");
    // third, fifth, seventh, extras; the fifth is optional when it is perfect
    let (mut third, mut fifth, mut sev, mut add) = (Some(4), 7, None, vec![]);
    let mut s = q.as_str();
    let mut major7 = false;
    let take = |s: &mut &str, p: &str| -> bool {
        match s.strip_prefix(p) {
            Some(x) => {
                *s = Box::leak(x.to_string().into_boxed_str());
                true
            }
            None => false,
        }
    };
    if take(&mut s, "dim") || take(&mut s, "°") || take(&mut s, "o") {
        (third, fifth) = (Some(3), 6);
        if take(&mut s, "7") {
            sev = Some(9);
        }
    } else if take(&mut s, "ø") {
        take(&mut s, "7");
        (third, fifth, sev) = (Some(3), 6, Some(10));
    } else if take(&mut s, "aug") || take(&mut s, "+") {
        fifth = 8;
    } else if take(&mut s, "m") {
        third = Some(3);
    }
    if take(&mut s, "M") {
        major7 = true;
    }
    while !s.is_empty() {
        if take(&mut s, "13") {
            sev = Some(if major7 { 11 } else { 10 });
            add.push(9);
        } else if take(&mut s, "11") {
            sev = Some(if major7 { 11 } else { 10 });
            add.push(5);
        } else if take(&mut s, "add9") || take(&mut s, "add2") {
            add.push(2);
        } else if take(&mut s, "add4") || take(&mut s, "add11") {
            add.push(5);
        } else if take(&mut s, "69") {
            add.extend([9, 2]);
        } else if take(&mut s, "9") {
            sev = Some(if major7 { 11 } else { 10 });
            add.push(2);
        } else if take(&mut s, "7") {
            sev = Some(if major7 { 11 } else { 10 });
        } else if take(&mut s, "6") {
            add.push(9);
        } else if take(&mut s, "sus2") {
            third = Some(2);
        } else if take(&mut s, "sus4") || take(&mut s, "sus") {
            third = Some(5);
        } else if take(&mut s, "M") {
            major7 = true;
        } else if take(&mut s, "b5") {
            fifth = 6;
        } else if take(&mut s, "#5") {
            fifth = 8;
        } else if take(&mut s, "b9") {
            add.push(1);
        } else if take(&mut s, "#9") {
            add.push(3);
        } else if take(&mut s, "#11") {
            add.push(6);
        } else if take(&mut s, "b13") {
            add.push(8);
        } else if take(&mut s, "5") {
            third = None;
        } else {
            return None;
        }
    }
    let pc = |x: i32| (r + x).rem_euclid(12);
    let many = sev.is_some() as usize + add.len();
    let mut need = vec![pc(0)];
    let mut may = vec![];
    need.extend(third.map(pc));
    if fifth == 7 && many > 0 { may.push(pc(7)) } else { need.push(pc(fifth)) }
    need.extend(sev.map(pc));
    need.extend(add.into_iter().map(pc));
    need.dedup();
    Some((bass.unwrap_or(r), need, may))
}

/// Fret per string from the lowest string, -1 for strings left out. `tuning` is highest first.
pub fn voicing(name: &str, tuning: &[u8]) -> Option<Vec<i8>> {
    ranked(name, tuning)?.into_iter().min_by_key(|b| b.0).map(|b| b.1)
}
/// The best shape at each place of the neck, the easiest first.
pub fn shapes(name: &str, tuning: &[u8]) -> Vec<Vec<i8>> {
    let mut v = ranked(name, tuning).unwrap_or_default();
    let easiest = v.iter().map(|b| b.0).min();
    // The rest in the order of the neck.
    v.sort_by_key(|b| (Some(b.0) != easiest, b.1.iter().filter(|f| **f > 0).min().copied()));
    let mut out: Vec<Vec<i8>> = vec![];
    for (_, f) in v {
        if !out.contains(&f) {
            out.push(f);
        }
    }
    out
}
/// The best shape for each place of the hand, and how hard it is.
fn ranked(name: &str, tuning: &[u8]) -> Option<Vec<(i32, Vec<i8>)>> {
    let (bass, need, may) = tones(name)?;
    let open: Vec<i32> = tuning.iter().rev().map(|x| *x as i32).collect();
    let n = open.len();
    if n < 3 || need.len() > n {
        return None;
    }
    let mut all = vec![];
    for pos in 0..10i32 {
        let mut best: Option<(i32, Vec<i8>)> = None;
        // Candidates per string: open, or within reach of four frets.
        let cand: Vec<Vec<i8>> = open
            .iter()
            .map(|o| {
                let mut v = vec![-1i8];
                for f in std::iter::once(0).chain(pos.max(1)..pos.max(1) + 4) {
                    let pc = (o + f).rem_euclid(12);
                    if (need.contains(&pc) || may.contains(&pc) || pc == bass) && !v.contains(&(f as i8)) {
                        v.push(f as i8);
                    }
                }
                v
            })
            .collect();
        let mut cur = vec![-1i8; n];
        search(0, &cand, &mut cur, &mut |f| {
            if let Some(sc) = score(f, &open, bass, &need) {
                if best.as_ref().map_or(true, |b| sc < b.0) {
                    best = Some((sc, f.to_vec()));
                }
            }
        });
        all.extend(best);
    }
    Some(all)
}
fn search(i: usize, cand: &[Vec<i8>], cur: &mut Vec<i8>, f: &mut impl FnMut(&[i8])) {
    if i == cand.len() {
        return f(cur);
    }
    for &c in &cand[i] {
        // Strings are only left out below the bass note, never between sounding ones.
        if c < 0 && cur[..i].iter().any(|x| *x >= 0) {
            continue;
        }
        cur[i] = c;
        search(i + 1, cand, cur, f);
    }
    cur[i] = -1;
}
/// Lower is easier; None is unplayable or incomplete.
fn score(f: &[i8], open: &[i32], bass: i32, need: &[i32]) -> Option<i32> {
    let first = f.iter().position(|x| *x >= 0)?;
    let on: Vec<(usize, i32)> = f.iter().enumerate().filter(|x| *x.1 >= 0).map(|(i, x)| (i, *x as i32)).collect();
    if (open[first] + f[first] as i32).rem_euclid(12) != bass || on.len() < 3 {
        return None;
    }
    if !need.iter().all(|p| on.iter().any(|(i, x)| (open[*i] + x).rem_euclid(12) == *p)) {
        return None;
    }
    let held: Vec<i32> = on.iter().map(|x| x.1).filter(|x| *x > 0).collect();
    let lo = held.iter().copied().min().unwrap_or(0);
    let hi = held.iter().copied().max().unwrap_or(0);
    // A barre lets one finger hold the lowest fret, unless open strings are needed.
    let opens = on.iter().any(|x| x.1 == 0);
    let low = held.iter().filter(|x| **x == lo).count() as i32;
    let fingers = if opens { held.len() as i32 } else { held.len() as i32 - low + 1 };
    if hi - lo > 3 || fingers > 4 {
        return None;
    }
    let barre = !opens && low > 1;
    Some(lo * 6 + (hi - lo) * 3 + fingers * 3 + barre as i32 * 8 + first as i32 * 4 + if opens && lo > 4 { 30 } else { 0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::GUITAR_TUNING;
    #[test]
    fn familiar_shapes() {
        let v = |n: &str| voicing(n, &GUITAR_TUNING).unwrap_or_else(|| panic!("no shape for {n}"));
        assert_eq!(v("Em"), [0, 2, 2, 0, 0, 0]);
        assert_eq!(v("Am"), [-1, 0, 2, 2, 1, 0]);
        assert_eq!(v("C"), [-1, 3, 2, 0, 1, 0]);
        assert_eq!(v("D"), [-1, -1, 0, 2, 3, 2]);
        for n in ["F", "Bb", "F#m7", "Cmaj7", "G7", "Bm7b5", "Dsus4", "E7#9", "C6/9", "D/F#", "Gdim7", "Aadd9", "A5"] {
            v(n);
        }
        assert!(voicing("hello", &GUITAR_TUNING).is_none());
    }
}
