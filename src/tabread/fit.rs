//! Makes the lengths fill their bars. A bar that adds up as read is left alone. Otherwise the
//! smallest change that makes it add up is taken, and the bar is marked as not certain.

use super::found::*;

/// One way to read the lengths of a bar: from the tablature's own stems or from the notation.
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub x: f32,
    pub len: Option<Len>,
    /// The beat of the bar with numbers in it, or none for a rest or a held note.
    pub beat: Option<usize>,
    pub held: bool,
}

/// Parts of a quarter note; every usual length is a whole number of them.
const Q: f64 = 480.0;
fn ticks(l: Len) -> f64 {
    l.quarters() * Q
}
fn whole(t: f64) -> Option<usize> {
    (t > 0.5 && (t - t.round()).abs() < 0.01).then_some(t.round() as usize)
}

/// What a step does with the slots it covers.
#[derive(Clone, Debug)]
enum Act {
    Set(Vec<Len>),
    Drop,
}

/// The cheapest way to fill `full` ticks. Gives the lengths (None drops the slot), silence to add
/// at the end, and what it cost.
fn fill(slots: &[Slot], full: usize, right: f32) -> Option<(Vec<Option<Len>>, usize, f32)> {
    let n = slots.len();
    let wide: Vec<f32> = (0..n).map(|i| (slots.get(i + 1).map_or(right, |s| s.x) - slots[i].x).max(0.5).powf(1.6)).collect();
    let all: f32 = wide.iter().sum::<f32>().max(1e-3);
    let mut cost = vec![vec![f32::MAX; full + 1]; n + 1];
    let mut from: Vec<Vec<Option<(usize, usize, Act)>>> = vec![vec![None; full + 1]; n + 1];
    cost[0][0] = 0.0;
    for i in 0..n {
        let s = &slots[i];
        let guess = (wide[i] / all * full as f32).max(1.0);
        let mut steps: Vec<(usize, usize, f32, Act)> = vec![]; // slots, ticks, cost, what
        let plain = s.len.map(|l| Len { tup: None, ..l });
        for base in 0..=5i8 {
            for dots in 0..=2u8 {
                let l = Len::new(base, dots);
                let Some(t) = whole(ticks(l)) else { continue };
                let space = (t as f32 / guess).log2().abs();
                let c = match plain {
                    Some(p) if p == l => 0.0,
                    Some(p) => 1.0 * (p.dots as f32 - dots as f32).abs() + 1.7 * (p.base - base).abs() as f32 + 0.35 * space,
                    None => 0.15 + space + 0.35 * dots as f32,
                } + if s.len.is_some_and(|l| l.tup.is_some()) { 0.7 } else { 0.0 };
                steps.push((1, t, c, Act::Set(vec![l])));
            }
        }
        // A tuplet as it was read, up to where it comes out even.
        if let Some(tup) = s.len.and_then(|l| l.tup) {
            let (mut sum, mut set) = (0.0, vec![]);
            for t in &slots[i..] {
                let Some(l) = t.len.filter(|l| l.tup == Some(tup)) else { break };
                sum += ticks(l);
                set.push(l);
                if (sum / 30.0 - (sum / 30.0).round()).abs() < 0.001 {
                    steps.push((set.len(), sum.round() as usize, 0.0, Act::Set(set)));
                    break;
                }
            }
        } else if s.len.is_some() {
            // Three in the time of two, without a number on the page.
            let (mut sum, mut set, mut long) = (0.0, vec![], 0.0f64);
            for t in slots[i..].iter().take(6) {
                let Some(l) = t.len.filter(|l| l.tup.is_none() && l.base >= 2) else { break };
                sum += ticks(l);
                long = long.max(ticks(Len::new(l.base, 0)));
                set.push(Len { tup: Some((3, 2)), ..l });
                if set.len() > 1 && (sum - 3.0 * long).abs() < 0.01 {
                    steps.push((set.len(), (2.0 * long).round() as usize, 1.5, Act::Set(set.clone())));
                }
            }
        }
        if s.beat.is_none() {
            steps.push((1, 0, if s.held { 0.8 } else { 1.7 }, Act::Drop));
        }
        for t in 0..=full {
            let c = cost[i][t];
            if c == f32::MAX {
                continue;
            }
            for (k, d, e, act) in &steps {
                if t + d <= full && c + e < cost[i + k][t + d] {
                    cost[i + k][t + d] = c + e;
                    from[i + k][t + d] = Some((i, t, act.clone()));
                }
            }
        }
    }
    // Silence at the end of the bar that the page leaves out.
    let mut last = (cost[n][full], full);
    for t in 0..full {
        if cost[n][t] < f32::MAX && (full - t) % 60 == 0 {
            let c = cost[n][t] + 2.2 + 0.001 * (full - t) as f32;
            if c < last.0 {
                last = (c, t);
            }
        }
    }
    if last.0 == f32::MAX {
        return None;
    }
    let mut out = vec![None; n];
    let (mut i, mut t) = (n, last.1);
    while i > 0 {
        let (a, b, act) = from[i][t].clone()?;
        match act {
            Act::Set(v) => v.into_iter().enumerate().for_each(|(k, l)| out[a + k] = Some(l)),
            Act::Drop => {}
        }
        (i, t) = (a, b);
    }
    Some((out, full - last.1, last.0))
}

/// Silence of so many ticks, longest first.
pub fn silence(mut t: usize) -> Vec<Len> {
    let mut v = vec![];
    for base in 0..=5i8 {
        let l = Len::new(base, 0);
        while t as f64 >= ticks(l) - 0.01 {
            v.push(l);
            t -= ticks(l) as usize;
        }
    }
    v.reverse();
    v
}

fn sum(slots: &[Slot]) -> Option<f64> {
    slots.iter().map(|s| s.len.map(|l| l.quarters())).sum()
}

/// Settle the time signature and the lengths of every bar.
pub fn fit(f: &mut Found) {
    // A few systems without tablature belong to the piece. If most are, only the tablature counts.
    let blank = f.measures.iter().filter(|m| m.blank).count();
    if blank > 2 * (f.measures.len() - blank) {
        f.measures.retain(|m| !m.blank);
    } else if blank > 0 {
        f.notes.push(format!("{blank} bars have no tablature on the page and were left empty."));
    }
    if f.measures.iter().all(|m| m.time.is_none()) {
        // Nothing printed: what most bars add up to.
        let mut votes = [(4u8, 0), (3, 0), (2, 0), (5, 0), (6, 0)];
        for s in f.measures.iter().flat_map(|m| &m.readings).filter_map(|r| sum(r)) {
            votes.iter_mut().filter(|v| (v.0 as f64 - s).abs() < 0.01).for_each(|v| v.1 += 1);
        }
        let mut n = votes[0];
        votes.iter().for_each(|v| if v.1 > n.1 { n = *v });
        if n.1 > 0 {
            if let Some(m) = f.measures.first_mut() {
                m.time = Some((n.0, 4));
            }
        }
    }
    // Where notes have stems, a single one without is as long as its bar.
    let stems = f.measures.iter().flat_map(|m| &m.beats).count() > 0 && f.measures.iter().flat_map(|m| &m.readings).flatten().any(|s| s.len.is_some() && s.beat.is_some());
    let mut time = (4u8, 4u8);
    for (i, m) in f.measures.iter_mut().enumerate() {
        time = m.time.unwrap_or(time);
        let full = (time.0 as f64 * 4.0 / time.1 as f64 * Q).round() as usize;
        let right = m.bb[2];
        let mut best: Option<(usize, Vec<Option<Len>>, usize, f32)> = None;
        for (k, r) in m.readings.iter().enumerate().filter(|r| !r.1.is_empty()) {
            // An upbeat is a clean first bar that is too short.
            if let (0, Some(s)) = (i, sum(r)) {
                let t = s * Q;
                if t < full as f64 - 1.0 && t <= 0.76 * full as f64 && whole(t).is_some_and(|t| t % 60 == 0) {
                    m.upbeat = true;
                    best = Some((k, r.iter().map(|s| s.len).collect(), 0, 0.0));
                    break;
                }
            }
            if let Some((l, rest, c)) = fill(r, full, right) {
                let c = c + 0.1 * k as f32;
                if best.as_ref().is_none_or(|b| c < b.3) {
                    best = Some((k, l, rest, c));
                }
            }
        }
        let Some((k, lens, rest, cost)) = best else {
            m.rhythm_sure = m.beats.is_empty();
            continue;
        };
        let slots = m.readings[k].clone();
        for (s, l) in slots.iter().zip(&lens) {
            match (s.beat, l) {
                (Some(b), l) => m.beats[b].len = *l,
                (None, Some(l)) => m.beats.push(Beat { x: s.x, len: Some(*l), held: s.held, ..Default::default() }),
                _ => {}
            }
        }
        let end = m.beats.iter().map(|b| b.x).fold(m.bb[0], f32::max);
        let more = silence(rest);
        for (j, l) in more.iter().enumerate() {
            m.beats.push(Beat { x: end + (right - end) * (j + 1) as f32 / (more.len() + 1) as f32, len: Some(*l), ..Default::default() });
        }
        m.beats.sort_by(|a, b| a.x.total_cmp(&b.x));
        m.rhythm_sure = cost < 0.5;
        // Numbers without any stems on the page have lengths from the spacing alone.
        if slots.iter().all(|s| s.len.is_none()) {
            m.rhythm_sure = stems && slots.len() == 1 && rest == 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(l: &[(i8, u8)]) -> Vec<Slot> {
        l.iter().enumerate().map(|(i, l)| Slot { x: 10.0 * i as f32, len: Some(Len::new(l.0, l.1)), beat: Some(i), held: false }).collect()
    }
    #[test]
    fn a_bar_is_filled_with_the_smallest_change() {
        // As read.
        let (l, rest, c) = fill(&row(&[(2, 1), (3, 0), (1, 0)]), 1920, 60.0).unwrap();
        assert!((l[0], rest, c) == (Some(Len::new(2, 1)), 0, 0.0));
        // Three eighths in one beat: a triplet without its number.
        let (l, _, c) = fill(&row(&[(3, 0), (3, 0), (3, 0), (2, 0), (1, 0)]), 1920, 60.0).unwrap();
        assert!(l[..3].iter().all(|l| l.unwrap().tup == Some((3, 2))) && c > 0.0);
        // A held note too many is dropped.
        let mut r = row(&[(1, 0), (2, 0), (1, 0)]);
        (r[1].beat, r[1].held) = (None, true);
        assert!(fill(&r, 1920, 60.0).unwrap().0[1].is_none());
        // Too short: longer notes or silence at the end, but the bar is full.
        let (l, rest, c) = fill(&row(&[(2, 0), (2, 0), (2, 0)]), 1920, 60.0).unwrap();
        assert!(rest + l.iter().flatten().map(|l| ticks(*l)).sum::<f64>().round() as usize == 1920 && c > 0.0);
        // No lengths at all: even spacing gives even notes.
        let mut r = row(&[(2, 0); 4]);
        r.iter_mut().for_each(|s| s.len = None);
        assert!(fill(&r, 1920, 40.0).unwrap().0.iter().all(|l| *l == Some(Len::new(2, 0))));
    }
}
