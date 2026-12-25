//! Finds tablature on a page and reads it: strings, bars, fret numbers, lengths, playing signs.
//! All distances are measured against the gap between two strings, so the size of the print
//! doesn't matter. The reader works the same for a PDF with real text and for a scan.

use super::fit::Slot;
use super::found::*;
use super::shape;
use super::sheet::{Box4, Curve, Seg, Sheet, Sign};
use super::words::{self, Words};

/// A group of evenly spaced long lines.
#[derive(Clone, Debug)]
pub struct Staff {
    pub y: Vec<f32>,
    pub x0: f32,
    pub x1: f32,
    pub gap: f32,
}
impl Staff {
    pub fn top(&self) -> f32 {
        self.y[0]
    }
    pub fn foot(&self) -> f32 {
        *self.y.last().unwrap()
    }
    fn covers(&self, x: f32) -> bool {
        x > self.x0 - self.gap && x < self.x1 + self.gap
    }
}

pub fn staves(s: &Sheet) -> Vec<Staff> {
    // In a scan the line is lost wherever something lies on it.
    let hole = if s.scanned { 48.0 } else { 22.0 };
    let mut flat: Vec<&Seg> = s.segs.iter().filter(|l| l.flat() && l.w < 2.2 && l.b[0] - l.a[0] > 1.0).collect();
    flat.sort_by(|a, b| a.y().total_cmp(&b.y()));
    // Pieces at one height make a run, over the holes left for the numbers.
    let mut runs: Vec<(f32, f32, f32)> = vec![];
    let mut i = 0;
    while i < flat.len() {
        let mut j = i + 1;
        while j < flat.len() && flat[j].y() - flat[j - 1].y() < 0.25 && flat[j].y() - flat[i].y() < 0.8 {
            j += 1;
        }
        let y = flat[i..j].iter().map(|l| l.y() * (l.b[0] - l.a[0])).sum::<f32>() / flat[i..j].iter().map(|l| l.b[0] - l.a[0]).sum::<f32>();
        let mut x: Vec<(f32, f32)> = flat[i..j].iter().map(|l| (l.a[0], l.b[0])).collect();
        x.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut from, mut to, mut ink) = (x[0].0, x[0].1, x[0].1 - x[0].0);
        let mut close = |from: f32, to: f32, ink: f32| {
            if to - from > 45.0 && ink > 0.45 * (to - from) {
                runs.push((y, from, to));
            }
        };
        for (a, b) in x.into_iter().skip(1) {
            if a - to > hole {
                close(from, to, ink);
                (from, to, ink) = (a, b, b - a);
            } else {
                ink += (b - to.max(a)).max(0.0);
                to = to.max(b);
            }
        }
        close(from, to, ink);
        i = j;
    }
    combs(&runs, false)
}

/// Staves among long flat lines, given as height, begin and end, from the top down.
/// With `loose` one line in between may be missing.
pub fn combs(runs: &[(f32, f32, f32)], loose: bool) -> Vec<Staff> {
    let mut used = vec![false; runs.len()];
    let mut out = vec![];
    for i in 0..runs.len() {
        if used[i] {
            continue;
        }
        let same = |a: &(f32, f32, f32), b: &(f32, f32, f32)| (a.1 - b.1).abs() < 14.0 && (a.2 - b.2).abs() < 14.0;
        let next = |from: usize, want: Option<f32>| {
            (from + 1..runs.len()).filter(|&k| !used[k] && same(&runs[from], &runs[k])).find(|&k| {
                let d = runs[k].0 - runs[from].0;
                match want {
                    Some(g) => (d - g).abs() < 0.14 * g,
                    None => d > 2.2,
                }
            })
        };
        let Some(second) = next(i, None) else { continue };
        let gap = runs[second].0 - runs[i].0;
        if gap > 18.0 {
            continue;
        }
        let mut set = vec![i, second];
        let mut lost: Option<f32> = None;
        loop {
            let l = *set.last().unwrap();
            if let Some(n) = next(l, Some(gap)) {
                set.push(n);
            } else if let Some(n) = next(l, Some(2.0 * gap)).filter(|_| loose && lost.is_none() && set.len() > 1) {
                lost = Some((runs[l].0 + runs[n].0) / 2.0);
                set.push(n);
            } else {
                break;
            }
        }
        if (4..=8).contains(&(set.len() + lost.is_some() as usize)) {
            set.iter().for_each(|&k| used[k] = true);
            let mut y: Vec<f32> = set.iter().map(|&k| runs[k].0).chain(lost).collect();
            y.sort_by(f32::total_cmp);
            let gap = (y[y.len() - 1] - y[0]) / (y.len() - 1) as f32;
            let mid = |f: fn(&(f32, f32, f32)) -> f32| { let mut v: Vec<f32> = set.iter().map(|&k| f(&runs[k])).collect(); v.sort_by(f32::total_cmp); v[v.len() / 2] };
            out.push(Staff { y, x0: mid(|r| r.1), x1: mid(|r| r.2), gap });
        }
    }
    out
}

/// A sign in a tablature staff that stands for a fret: number, "x", brackets around it.
#[derive(Clone, Debug)]
struct Num {
    text: String,
    bb: Box4,
    sure: f32,
    string: usize,
}
impl Num {
    fn x(&self) -> f32 {
        (self.bb[0] + self.bb[2]) / 2.0
    }
}
fn mid(b: &Box4) -> (f32, f32) {
    ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0)
}
fn near_line(st: &Staff, y: f32) -> Option<usize> {
    let i = ((y - st.top()) / st.gap).round();
    (i >= 0.0 && (i as usize) < st.y.len() && (y - st.y[i as usize]).abs() < 0.36 * st.gap).then_some(i as usize)
}

fn numbers(s: &Sheet, st: &Staff) -> Vec<Num> {
    let g = st.gap;
    let mut v: Vec<Num> = vec![];
    for q in &s.signs {
        let (x, y) = mid(&q.bb);
        let h = q.bb[3] - q.bb[1];
        if x < st.x0 || x > st.x1 || h > 1.7 * g || h < 0.3 * g {
            continue;
        }
        let t = q.text.trim();
        let good = !t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || "xX()<>[]×✕".contains(c)) && t.len() <= 4;
        if let (true, Some(string)) = (good, near_line(st, y)) {
            v.push(Num { text: t.into(), bb: q.bb, sure: q.sure, string });
        }
    }
    // Digits side by side on a string are one number.
    v.sort_by(|a, b| a.string.cmp(&b.string).then(a.bb[0].total_cmp(&b.bb[0])));
    let mut out: Vec<Num> = vec![];
    for n in v {
        if let Some(l) = out.last_mut() {
            let h = (n.bb[3] - n.bb[1]).max(l.bb[3] - l.bb[1]);
            let bracket = l.text.ends_with(['(', '<', '[']) || n.text.starts_with([')', '>', ']']);
            let like = (n.bb[3] - n.bb[1]) / (l.bb[3] - l.bb[1]);
            let both = l.text.ends_with(|c: char| c.is_ascii_digit()) && n.text.starts_with(|c: char| c.is_ascii_digit());
            let one = format!("{}{}", l.text, n.text).chars().filter(|c| c.is_ascii_digit()).collect::<String>();
            if l.string == n.string && (n.bb[0] - l.bb[2] < if bracket { 0.5 } else { 0.32 } * h || both && l.text.len() == 1 && l.text == "1" && n.x() - l.x() < 0.98 * h) && (bracket || both && (0.8..1.25).contains(&like) && one.parse::<u32>().is_ok_and(|x| x <= 36) && !one.starts_with('0')) {
                l.text.push_str(&n.text);
                l.bb = [l.bb[0].min(n.bb[0]), l.bb[1].min(n.bb[1]), l.bb[2].max(n.bb[2]), l.bb[3].max(n.bb[3])];
                l.sure = l.sure.min(n.sure);
                continue;
            }
        }
        out.push(n);
    }
    // A time signature stands on the strings too, in larger figures.
    let mut hs: Vec<f32> = out.iter().map(|n| n.bb[3] - n.bb[1]).collect();
    hs.sort_by(f32::total_cmp);
    if let Some(usual) = hs.get(hs.len() / 2).copied() {
        out.retain(|n| n.bb[3] - n.bb[1] < 1.28 * usual || !n.text.chars().all(|c| c.is_ascii_digit()));
    }
    // Brackets with nothing in them are not notes.
    out.retain(|n| n.text.chars().any(|c| c.is_ascii_digit() || "xX×✕".contains(c)));
    out
}
fn fret(n: &Num) -> Fret {
    let digits: String = n.text.chars().filter(|c| c.is_ascii_digit()).collect();
    let dead = digits.is_empty();
    let fret = digits.parse::<u32>().unwrap_or(0).min(36) as u8;
    Fret { string: n.string as u8, fret, bb: n.bb, sure: if fret > 24 { n.sure.min(0.5) } else { n.sure }, dead, ghost: n.text.contains('('), harmonic: n.text.contains('<'), ..Default::default() }
}

#[derive(Clone, Copy, Debug, Default)]
struct Wall {
    x0: f32,
    x1: f32,
    double: bool,
    thick: bool,
    dots_left: bool,
    dots_right: bool,
}
fn walls(s: &Sheet, st: &Staff, nums: &[Num], over: Option<f32>) -> Vec<Wall> {
    let g = st.gap;
    // Pieces of upright strokes at one place, with how much of the staff they cover.
    let mut up: Vec<&Seg> = s.segs.iter().filter(|l| l.upright() && l.b[1] - l.a[1] > 0.3 * g && l.w < 1.2 * g && l.b[1].max(l.a[1]) > st.top() && l.b[1].min(l.a[1]) < st.foot() && st.covers(l.x())).collect();
    up.sort_by(|a, b| a.x().total_cmp(&b.x()));
    let mut cols: Vec<(f32, f32, Vec<(f32, f32)>)> = vec![];
    for l in up {
        // The arrow of a strum stands out of the staff.
        let (a, b) = (l.a[1].min(l.b[1]), l.a[1].max(l.b[1]));
        if over.is_none_or(|y| a > y + 0.5 * g) && (st.top() - a > 0.4 * g || b - st.foot() > 0.4 * g) && nums.iter().any(|n| n.bb[0] > l.x() && n.bb[0] - l.x() < 1.2 * g) {
            continue;
        }
        let y = (l.a[1].min(l.b[1]).max(st.top()), l.a[1].max(l.b[1]).min(st.foot()));
        match cols.last_mut() {
            Some(c) if (l.x() - c.0).abs() < 0.12 * g => {
                c.1 = c.1.max(l.w);
                c.2.push(y);
            }
            _ => cols.push((l.x(), l.w, vec![y])),
        }
    }
    let full = |v: &[(f32, f32)]| {
        let mut v = v.to_vec();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut sum, mut to) = (0.0, st.top());
        for (a, b) in v {
            sum += (b - a.max(to)).max(0.0);
            to = to.max(b);
        }
        sum > 0.93 * (st.foot() - st.top())
    };
    let mut out: Vec<Wall> = vec![];
    for (x, w, _) in cols.iter().filter(|c| full(&c.2)) {
        // A stem drawn through the staff has a number on it.
        if nums.iter().any(|n| n.bb[0] - 0.1 * g < *x && n.bb[2] + 0.1 * g > *x) {
            continue;
        }
        let thick = *w > 0.28 * g;
        match out.last_mut() {
            Some(l) if x - l.x1 < 1.0 * g => {
                l.x1 = x + w / 2.0;
                l.double = true;
                l.thick |= thick;
            }
            _ => out.push(Wall { x0: x - w / 2.0, x1: x + w / 2.0, thick, ..Default::default() }),
        }
    }
    // Music fonts can hold the whole repeat sign.
    for q in &s.signs {
        let Some(c) = q.text.chars().next() else { continue };
        let (x, y) = mid(&q.bb);
        if !(st.covers(x) && y > st.top() && y < st.foot()) {
            continue;
        }
        let (l, r) = match c { '\u{E040}' => (false, true), '\u{E041}' => (true, false), '\u{E042}' => (true, true), _ => continue };
        out.retain(|w| w.x1 < q.bb[0] || w.x0 > q.bb[2]);
        out.push(Wall { x0: q.bb[0], x1: q.bb[2], double: true, thick: true, dots_left: l, dots_right: r });
    }
    out.sort_by(|a, b| a.x0.total_cmp(&b.x0));
    // Two dots, one above the other, between the strings.
    let dots: Vec<(f32, f32)> = s.signs.iter().filter(|q| { let (w, h) = (q.bb[2] - q.bb[0], q.bb[3] - q.bb[1]); w < 0.75 * g && h < 0.75 * g && w > 0.12 * g && (0.6..1.6).contains(&(w / h)) && (q.text.is_empty() || ".•·●\u{E044}\u{E1E7}".contains(q.text.trim())) }).map(|q| mid(&q.bb)).filter(|p| p.1 > st.top() && p.1 < st.foot()).collect();
    let pair = |x0: f32, x1: f32| {
        let v: Vec<_> = dots.iter().filter(|p| p.0 > x0 && p.0 < x1).collect();
        v.iter().any(|a| v.iter().any(|b| b.1 - a.1 > 0.7 * g && (a.0 - b.0).abs() < 0.3 * g)) || s.signs.iter().any(|q| q.text.starts_with('\u{E043}') && mid(&q.bb).0 > x0 && mid(&q.bb).0 < x1 && mid(&q.bb).1 > st.top() && mid(&q.bb).1 < st.foot())
    };
    for w in out.iter_mut().filter(|w| w.double || w.thick) {
        w.dots_left |= pair(w.x0 - 1.5 * g, w.x0);
        w.dots_right |= pair(w.x1, w.x1 + 1.5 * g);
    }
    out
}

/// The stem, flags and beams of one column.
#[derive(Clone, Copy, Debug)]
struct Stem {
    len: f32,
    beams: usize,
}
fn stem_at(s: &Sheet, x0: f32, x1: f32, from: f32, to: f32, down: bool, g: f32) -> Option<Stem> {
    // `from` is the end at the notes, `to` as far as a stem can go.
    let (lo, hi) = (from.min(to), from.max(to));
    let near = |l: &&Seg| l.upright() && l.w < 0.35 * g && l.x() > x0 && l.x() < x1 && {
        let (a, b) = (l.a[1].min(l.b[1]), l.a[1].max(l.b[1]));
        // It may run on through the staff to its number, but must stand out of it.
        b - a > 0.5 * g && if down { b < hi + 0.6 * g && b > lo + 0.5 * g && a > lo - 8.0 * g } else { a > lo - 0.6 * g && a < hi - 0.5 * g && b < hi + 8.0 * g }
    };
    let mut parts: Vec<&Seg> = s.segs.iter().filter(near).collect();
    if parts.is_empty() {
        return None;
    }
    let m = (x0 + x1) / 2.0;
    parts.sort_by(|a, b| (b.b[1] - b.a[1]).abs().total_cmp(&(a.b[1] - a.a[1]).abs()).then((a.x() - m).abs().total_cmp(&(b.x() - m).abs())));
    let x = parts[0].x();
    let on: Vec<&&Seg> = parts.iter().filter(|l| (l.x() - x).abs() < 0.15 * g).collect();
    let top = on.iter().map(|l| l.a[1].min(l.b[1])).fold(f32::MAX, f32::min);
    let foot = on.iter().map(|l| l.a[1].max(l.b[1])).fold(f32::MIN, f32::max);
    let tip = if down { foot } else { top };
    let len = if down { foot - top.max(from) } else { foot.min(from) - top };
    let near_tip = |y: f32| if down { y > tip - 3.2 * g.min(len) && y < tip + 0.8 * g } else { y < tip + 3.2 * g.min(len) && y > tip - 0.8 * g };
    // Beams: thick strokes over the stem, counted on each side of it.
    let (mut left, mut right) = (vec![], vec![]);
    for b in s.segs.iter().filter(|b| b.w > 0.28 * g && b.w < 1.1 * g && b.b[0] - b.a[0] > 0.45 * g && (b.b[1] - b.a[1]).abs() < 0.6 * (b.b[0] - b.a[0])) {
        if b.a[0] > x + 0.25 * g || b.b[0] < x - 0.25 * g {
            continue;
        }
        let y = b.a[1] + (b.b[1] - b.a[1]) * ((x - b.a[0]) / (b.b[0] - b.a[0])).clamp(0.0, 1.0);
        if !near_tip(y) {
            continue;
        }
        if b.a[0] < x - 0.3 * g {
            left.push(y);
        }
        if b.b[0] > x + 0.3 * g {
            right.push(y);
        }
    }
    let count = |v: &mut Vec<f32>| {
        v.sort_by(f32::total_cmp);
        v.dedup_by(|a, b| (*a - *b).abs() < 0.12 * g);
        v.len()
    };
    let beams = count(&mut left).max(count(&mut right));
    if beams > 0 {
        return Some(Stem { len, beams });
    }
    let mut flags = 0;
    for q in &s.signs {
        let (cx, cy) = mid(&q.bb);
        if q.bb[0] > x + 0.35 * g || q.bb[2] < x - 0.35 * g || cx < x - 0.8 * g || cx > x + 1.6 * g || !(near_tip(cy) || near_tip(if down { q.bb[3] } else { q.bb[1] })) {
            continue;
        }
        flags = flags.max(match shape::kind(&q.text) {
            shape::Kind::Flag(n) => n as usize,
            _ => 0,
        });
    }
    Some(Stem { len, beams: flags })
}

/// Music fonts often hide behind letters that mean nothing. Near a staff the shape decides.
pub fn named(s: &Sheet, all: &[Staff]) -> Sheet {
    let mut s = Sheet { signs: s.signs.clone(), segs: s.segs.clone(), curves: s.curves.clone(), w: s.w, h: s.h, scanned: s.scanned, picture: Default::default() };
    for q in &mut s.signs {
        let (x, y) = mid(&q.bb);
        // Older music fonts have their signs on accented letters, always the same ones.
        if let Some(st) = all.iter().find(|t| t.covers(x) && y > t.top() - 4.0 * t.gap && y < t.foot() + 4.0 * t.gap).filter(|t| q.em > 2.4 * t.gap) {
            let within = y > st.top() - 0.6 * st.gap && y < st.foot() + 0.6 * st.gap;
            let new = match q.text.trim() { "Œ" => '\u{E4E5}', "‰" => '\u{E4E6}', "≈" => '\u{E4E7}', "®" => '\u{E4E8}', "∑" => '\u{E4E3}', "Ó" => '\u{E4E4}', "œ" => '\u{E0A4}', "˙" => '\u{E0A3}', _ => ' ' };
            if new != ' ' && (within || "œ˙".contains(q.text.trim())) {
                (q.text, q.sure) = (new.into(), 0.95);
                continue;
            }
        }
        let far = |t: &Staff| (t.top() - y).max(y - t.foot()).max(0.0) / t.gap;
        let Some(st) = all.iter().filter(|t| t.covers(x)).min_by(|a, b| far(a).total_cmp(&far(b))).filter(|t| far(t) < 9.0) else { continue };
        let Some(l) = &q.look else { continue };
        let g = st.gap;
        let near = |y: f32| st.y.iter().map(|l| (l - y).abs() / g).fold(f32::MAX, f32::min);
        if let Some((c, sure)) = shape::name(&q.text, l, (q.bb[2] - q.bb[0]) / g, (q.bb[3] - q.bb[1]) / g, (near(q.bb[1]), near(q.bb[3]))) {
            (q.text, q.sure) = (c.into(), sure);
        }
    }
    s
}

/// Read one page after another into the same music.
pub fn page(s: &Sheet, ix: usize, f: &mut Found) {
    let all = staves(s);
    let s = &named(s, &all);
    let mut tabs: Vec<(Staff, Vec<Num>, bool)> = vec![];
    let mut plain: Vec<Staff> = vec![];
    for st in all {
        let n = numbers(s, &st);
        let letters = ["T", "A", "B"].iter().all(|l| s.signs.iter().any(|q| q.text.trim().eq_ignore_ascii_case(l) && mid(&q.bb).0 < st.x0 + 6.0 * st.gap && mid(&q.bb).0 > st.x0 && mid(&q.bb).1 > st.top() - st.gap && mid(&q.bb).1 < st.foot() + st.gap)) || s.signs.iter().any(|q| ["\u{E06D}", "\u{E06E}", "TAB"].contains(&q.text.trim()) && st.covers(mid(&q.bb).0) && mid(&q.bb).1 > st.top() && mid(&q.bb).1 < st.foot());
        if st.y.len() != 5 || letters {
            tabs.push((st, n, letters));
        } else {
            plain.push(st);
        }
    }
    // Chord diagrams side by side look like a small tablature.
    if tabs.iter().any(|t| t.2) {
        tabs.retain(|t| t.2 || !t.1.is_empty());
    }
    let mut tabs: Vec<(Staff, Vec<Num>)> = tabs.into_iter().map(|t| (t.0, t.1)).collect();
    let large = tabs.iter().filter(|t| t.0.x1 - t.0.x0 > 7.0 * t.0.gap).map(|t| t.0.gap).fold(0.0, f32::max);
    tabs.retain(|t| t.0.gap > 0.62 * large && (large == 0.0 || t.0.x1 - t.0.x0 > 7.0 * t.0.gap));
    let used_top = tabs.iter().map(|t| t.0.top()).chain(plain.iter().map(|t| t.top())).fold(f32::MAX, f32::min);
    let every: Vec<&Sign> = s.signs.iter().collect();
    let text = words::lines(&every, 0.9);
    let single = words::lines(&every, 0.3);
    head(s, ix, &text, used_top, tabs.first().map_or(6, |t| t.0.y.len()), f);
    let strings = f.measures.iter().find(|m| !m.blank).map(|m| m.lines.len()).or(tabs.iter().find(|t| !t.1.is_empty()).map(|t| t.0.y.len()));
    let tops: Vec<f32> = tabs.iter().map(|t| t.0.top()).collect();
    // Systems written without tablature keep their place as empty bars.
    let mut order: Vec<(f32, usize, bool)> = tabs.iter().enumerate().map(|(i, t)| (t.0.top(), i, true)).collect();
    let mut any: Vec<(f32, f32, f32, bool)> = tabs.iter().map(|t| (t.0.top(), t.0.foot(), t.0.x0, true)).chain(plain.iter().map(|p| (p.top(), p.foot(), p.x0, false))).collect();
    any.sort_by(|a, b| a.0.total_cmp(&b.0));
    let joined = |i: usize| { let (a, b) = (any[i], any[i + 1]); s.segs.iter().any(|l| l.upright() && (l.x() - a.2).abs() < 14.0 && l.a[1].min(l.b[1]) < a.1 + 2.0 && l.a[1].max(l.b[1]) > b.0 - 2.0) };
    let mut i = 0;
    // Which instrument of its system every tablature is.
    let mut part = vec![(0u8, 0u8); tabs.len()];
    while i < any.len() {
        let mut j = i;
        while j + 1 < any.len() && joined(j) {
            j += 1;
        }
        let mut seen: Vec<u8> = vec![];
        for a in any[i..=j].iter().filter(|a| a.3) {
            if let Some(k) = tabs.iter().position(|t| t.0.top() == a.0) {
                let n = tabs[k].0.y.len() as u8;
                part[k] = (n, seen.iter().filter(|x| **x == n).count() as u8);
                seen.push(n);
            }
        }
        if !any[i..=j].iter().any(|a| a.3) {
            if let Some(p) = plain.iter().position(|p| p.top() == any[i].0) {
                order.push((plain[p].top(), p, false));
            }
        }
        i = j + 1;
    }
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, k, tab) in order {
        if !tab {
            let st = &plain[k];
            let ceiling = plain.iter().map(|p| p.foot()).chain(tabs.iter().map(|t| t.0.foot())).filter(|y| *y < st.top()).fold(0.0, f32::max);
            let from = f.measures.len();
            System { s, st, nums: &[], notes: None, ceiling, floor: st.foot() + 1.0, single: &single, text: &text, page: ix }.read(f);
            f.measures[from..].iter_mut().for_each(|m| {
                m.blank = true;
                m.beats.clear();
                m.readings.clear();
            });
            continue;
        }
        let (st, nums) = &tabs[k];
        // The notation staff that belongs to it is the nearest one above.
        let from = f.measures.len();
        let above = if k > 0 { tabs[k - 1].0.foot() } else { 0.0 };
        let notes = plain.iter().filter(|p| p.foot() < st.top() && p.top() > above && st.top() - p.foot() < 16.0 * st.gap && (p.x0 - st.x0).abs() < 3.0 * st.gap).max_by(|a, b| a.top().total_cmp(&b.top()));
        let ceiling = above.max(notes.map_or(0.0, |n| plain.iter().filter(|p| p.foot() < n.top()).map(|p| p.foot()).fold(0.0, f32::max)));
        let floor = plain.iter().map(|p| p.top()).chain(tops.iter().copied()).filter(|t| *t > st.foot()).fold(s.h, f32::min);
        System { s, st, nums, notes, ceiling, floor, single: &single, text: &text, page: ix }.read(f);
        f.measures[from..].iter_mut().for_each(|m| m.part = part[k]);
    }
}

/// Title, composer, tuning, capo and speed from the words above the first staff.
fn head(s: &Sheet, ix: usize, text: &[Words], top: f32, strings: usize, f: &mut Found) {
    for w in text {
        if !f.tuning_read {
            if let Some(t) = words::tuning(&w.text, strings).filter(|_| w.bb[3] < top + 2.0 || w.text.to_lowercase().contains("tun")) {
                (f.tuning, f.tuning_read) = (t, true);
            }
        }
        if f.tempo.is_none() && ix == 0 && w.bb[3] < top + 2.0 {
            f.tempo = words::tempo(&w.text);
        }
        if f.capo == 0 {
            f.capo = words::capo(&w.text).unwrap_or(0);
        }
    }
    if !f.tuning_read {
        // Named one by one, "(6) = D", or as letters in front of the strings.
        let mut std = words::standard(strings);
        let mut any = false;
        for w in text.iter().filter(|w| w.bb[3] < top + 2.0) {
            let t: String = w.text.chars().map(|c| match c { '①'..='⑧' => char::from_digit(c as u32 - '①' as u32 + 1, 10).unwrap(), c => c }).collect();
            for part in t.split([' ', ',', ';']).filter(|p| p.contains('=')).map(String::from).chain(std::iter::once(t.replace(' ', "").replace("to", "="))) {
                let Some((a, b)) = part.split_once('=') else { continue };
                let n = a.trim_matches(|c: char| !c.is_ascii_digit()).parse::<usize>().unwrap_or(0);
                if (1..=strings).contains(&n) && a.len() < 7 && b.len() <= 2 {
                    if let Some(p) = words::tuning(&vec![b; strings].join(" "), strings) {
                        std[n - 1] = p[n - 1];
                        any = true;
                    }
                }
            }
        }
        if any {
            (f.tuning, f.tuning_read) = (std, true);
        }
    }
    // What the player holds is often named next to the staff or in the heading.
    if f.instr.is_empty() {
        let all = text.iter().map(|w| w.text.to_lowercase()).collect::<Vec<_>>().join(" ");
        f.instr = match strings {
            4 if all.contains("uke") || all.contains("ukulele") => "ukulele",
            4 => "bass-guitar",
            5 if all.contains("bass") => "bass-guitar",
            _ if ["classical", "nylon", "violão"].iter().any(|k| all.contains(k)) => "guitar",
            _ if ["acoustic", "steel", "ac.guit"].iter().any(|k| all.contains(k)) => "guitar-tab",
            _ => "electric-guitar",
        }.into();
    }
    if ix > 0 || !f.measures.is_empty() {
        return;
    }
    let plain = |w: &&Words| w.bb[3] < top.min(0.45 * s.h) && w.text.chars().filter(|c| c.is_alphabetic()).count() >= 2 && words::tempo(&w.text).is_none() && words::capo(&w.text).is_none() && words::tuning(&w.text, strings).is_none() && !words::section(&w.text) && !words::chord(&w.text);
    let Some(t) = text.iter().filter(plain).max_by(|a, b| a.em.total_cmp(&b.em).then(b.bb[1].total_cmp(&a.bb[1]))) else { return };
    f.title = t.text.clone();
    let rest: Vec<&Words> = text.iter().filter(plain).filter(|w| w.text != t.text).collect();
    let by = |w: &&&Words| { let l = w.text.to_lowercase(); ["music by", "words and music", "words & music", "composed", "written by", "by "].iter().any(|p| l.starts_with(p)) };
    if let Some(w) = rest.iter().find(by).or_else(|| rest.iter().find(|w| w.bb[1] > t.bb[3] && w.em > 0.4 * t.em && (w.x() - t.x()).abs() < 0.2 * s.w)).or_else(|| rest.iter().find(|w| w.bb[2] > 0.8 * s.w)) {
        let l = w.text.to_lowercase();
        let cut = ["words and music by", "words & music by", "music by", "composed by", "written by", "by"].iter().find(|p| l.starts_with(**p)).map_or(0, |p| p.len());
        f.composer = w.text.get(cut..).unwrap_or(&w.text).trim().trim_start_matches(':').trim().into();
    }
}

struct System<'a> {
    s: &'a Sheet,
    st: &'a Staff,
    nums: &'a [Num],
    notes: Option<&'a Staff>,
    ceiling: f32,
    floor: f32,
    single: &'a [Words],
    text: &'a [Words],
    page: usize,
}
impl System<'_> {
    fn read(&self, f: &mut Found) {
        let (s, st, g) = (self.s, self.st, self.st.gap);
        let mut w = walls(s, st, self.nums, self.notes.map(|n| n.foot()));
        // The system may begin without a line, and must end somewhere.
        if w.first().is_none_or(|x| x.x0 > st.x0 + 1.2 * g) {
            w.insert(0, Wall { x0: st.x0, x1: st.x0, ..Default::default() });
        }
        if w.last().is_none_or(|x| x.x1 < st.x1 - 1.5 * g && self.nums.iter().any(|n| n.x() > x.x1)) {
            w.push(Wall { x0: st.x1, x1: st.x1, ..Default::default() });
        }
        // A stem is as long as most: shorter ones are half notes in Guitar Pro's style.
        let first = f.measures.len();
        for p in w.windows(2) {
            let (a, b) = (p[0], p[1]);
            let inside: Vec<&Num> = self.nums.iter().filter(|n| n.x() > a.x1 && n.x() < b.x0).collect();
            if b.x0 - a.x1 < 2.0 * g && inside.is_empty() {
                // The repeat sign behind a clef, or a double line drawn apart.
                continue;
            }
            // Clef, key and time in front of a repeat sign look like an empty bar.
            if inside.is_empty() && a.x0 < st.x0 + 1.2 * g && b.dots_right && !b.dots_left && b.x0 - a.x1 < 14.0 * g {
                continue;
            }
            let mut m = Measure { page: self.page, bb: [a.x1, st.top(), b.x0, st.foot()], lines: st.y.clone(), repeat_start: a.dots_right, repeat_end: if b.dots_left { 2 } else { 0 }, ..Default::default() };
            m.end = if b.thick && !b.dots_left && !b.dots_right { End::Final } else if b.double && !b.dots_left && !b.dots_right { End::Double } else { End::Single };
            m.time = self.time(a.x1, b.x0);
            if f.key.is_none() && f.measures.len() == first {
                f.key = self.key();
            }
            self.columns(&mut m, inside);
            f.measures.push(m);
        }
        let new = &mut f.measures[first..];
        if new.is_empty() {
            return;
        }
        self.marks(new);
        self.above(new, &mut f.tempo);
    }

    /// The key signature at the start of the notation staff.
    fn key(&self) -> Option<i8> {
        let n = self.notes?;
        let g = n.gap;
        let head = self.s.signs.iter().filter(|q| matches!(shape::kind(&q.text), shape::Kind::Head(_)) && mid(&q.bb).0 > n.x0 && mid(&q.bb).1 > n.top() - 4.0 * g && mid(&q.bb).1 < n.foot() + 4.0 * g).map(|q| q.bb[0]).fold(n.x1, f32::min);
        let mut v: Vec<(f32, i8)> = self.s.signs.iter().filter_map(|q| {
            let (x, y) = mid(&q.bb);
            let tall = (q.bb[3] - q.bb[1]) / g;
            let k = match q.text.trim() { "\u{E260}" | "\u{266D}" => -1, "\u{E262}" | "\u{266F}" => 1, "b" if q.em > 3.4 * g => -1, "#" if q.em > 3.4 * g => 1, _ => return None };
            (tall > 1.6 && x > n.x0 && x < head && y > n.top() - 1.5 * g && y < n.foot() + 0.8 * g).then_some((x, k))
        }).collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        // They stand close together behind the clef; one next to a note belongs to that note.
        let mut to = n.x0 + 6.5 * g;
        let mut sum = 0i8;
        for (x, k) in v {
            if x < to && head - x > 1.6 * g && (sum == 0 || (sum > 0) == (k > 0)) {
                sum += k;
                to = x + 1.7 * g;
            }
        }
        Some(sum.clamp(-7, 7))
    }

    /// Two numbers on top of each other, too large for frets, in the tablature or the notation.
    fn time(&self, x0: f32, x1: f32) -> Option<(u8, u8)> {
        for st in self.notes.into_iter().chain([self.st]) {
            let g = st.gap;
            let mid_y = (st.top() + st.foot()) / 2.0;
            let mut hs: Vec<f32> = self.nums.iter().map(|n| n.bb[3] - n.bb[1]).collect();
            hs.sort_by(f32::total_cmp);
            let usual = hs.get(hs.len() / 2).copied().unwrap_or(1.2 * g);
            let mut v: Vec<(f32, bool, u8)> = vec![];
            for q in &self.s.signs {
                let (x, y) = mid(&q.bb);
                if x < x0 || x > x1 || y < st.top() - 0.5 * g || y > st.foot() + 0.5 * g {
                    continue;
                }
                let c = q.text.chars().next().unwrap_or(' ');
                match c {
                    '\u{E08A}' => return Some((4, 4)),
                    '\u{E08B}' => return Some((2, 2)),
                    _ => {}
                }
                let d = match c { '\u{E080}'..='\u{E089}' => Some((c as u32 - 0xE080) as u8), '0'..='9' if q.bb[3] - q.bb[1] > 1.45 * g || st.y == self.st.y && q.bb[3] - q.bb[1] > 1.28 * usual => Some(c as u8 - b'0'), _ => None };
                if let Some(d) = d {
                    v.push((x, y < mid_y, d));
                }
            }
            v.sort_by(|a, b| a.0.total_cmp(&b.0));
            let Some(x) = v.first().map(|a| a.0) else { continue };
            let num = |up: bool| v.iter().filter(|a| a.1 == up && a.0 < x + 3.2 * g).fold(0u32, |n, a| n * 10 + a.2 as u32);
            let (n, d) = (num(true), num(false));
            if (1..=32).contains(&n) && [1, 2, 4, 8, 16, 32].contains(&d) {
                return Some((n as u8, d as u8));
            }
        }
        None
    }

    fn columns(&self, m: &mut Measure, nums: Vec<&Num>) {
        let (s, st, g) = (self.s, self.st, self.st.gap);
        let mut hs: Vec<f32> = self.nums.iter().map(|n| n.bb[3] - n.bb[1]).collect();
        hs.sort_by(f32::total_cmp);
        let usual = hs.get(hs.len() / 2).copied().unwrap_or(g);
        let small = |n: &Num| n.bb[3] - n.bb[1] < 0.78 * usual;
        let mut v: Vec<&Num> = nums.iter().copied().filter(|n| !small(n)).collect();
        v.sort_by(|a, b| a.x().total_cmp(&b.x()));
        for n in v {
            match m.beats.last_mut() {
                Some(b) if (n.x() - b.x).abs() < 0.75 * g && !b.notes.iter().any(|o| o.string == n.string as u8) => {
                    b.notes.push(fret(n));
                    let k = b.notes.len() as f32;
                    b.x += (n.x() - b.x) / k;
                }
                _ => m.beats.push(Beat { x: n.x(), notes: vec![fret(n)], ..Default::default() }),
            }
        }
        for n in nums.iter().filter(|n| small(n)) {
            if let Some(b) = m.beats.iter_mut().filter(|b| b.x > n.x()).min_by(|a, b| a.x.total_cmp(&b.x)) {
                b.grace.push(fret(n));
            }
        }
        // Lengths: from stems at the tablature and from the notation above it. `fit` takes the
        // reading that fills the bar.
        let bare = m.beats.clone();
        let below = self.floor.min(st.foot() + 9.0 * g);
        let over = self.ceiling.max(st.top() - 8.0 * g).max(self.notes.map_or(0.0, |n| n.foot()));
        let side = |b: &Beat, down: bool| {
            let half = b.notes.iter().map(|n| (n.bb[2] - n.bb[0]) / 2.0).fold(0.35 * g, f32::max) + 0.25 * g;
            stem_at(s, b.x - half, b.x + half, if down { st.foot() } else { st.top() }, if down { below } else { over }, down, g)
        };
        let at = |down: bool| m.beats.iter().filter(|b| side(b, down).is_some()).count();
        let (d, u) = (at(true), at(false));
        let own = d.max(u) > 0 && 2 * d.max(u) >= m.beats.len();
        if own {
            let down = d >= u;
            let found: Vec<Option<Stem>> = m.beats.iter().map(|b| side(b, down)).collect();
            let long = found.iter().flatten().map(|t| t.len).fold(0.0, f32::max);
            for (b, t) in m.beats.iter_mut().zip(&found) {
                let base = match t {
                    Some(t) if t.beams > 0 => 2 + t.beams as i8,
                    Some(t) if t.len < 0.55 * long.max(2.2 * g) => 1,
                    Some(_) => 2,
                    None => 0,
                };
                b.len = Some(Len::new(base, 0));
            }
            // Dots stand beside the stem or beside the number.
            let band = if down { (st.top() - 0.5 * g, below) } else { (over, st.foot() + 0.5 * g) };
            let xs: Vec<f32> = m.beats.iter().map(|b| b.x).collect();
            for (i, b) in m.beats.iter_mut().enumerate() {
                let to = xs.get(i + 1).copied().unwrap_or(m.bb[2]);
                let k = self.dots(b.x + 0.15 * g, to.min(b.x + 2.0 * g), band);
                if let Some(l) = &mut b.len {
                    l.dots = k;
                }
            }
            self.rests(m, st, 0.0);
            // A stem without a number: the notes before it go on.
            let far = if down { below } else { over };
            let edge = if down { st.foot() } else { st.top() };
            let mut bare_stems: Vec<f32> = s.segs.iter().filter(|l| {
                let (a, b) = (l.a[1].min(l.b[1]), l.a[1].max(l.b[1]));
                l.upright() && l.w < 0.35 * g && l.x() > m.bb[0] + 0.5 * g && l.x() < m.bb[2] - 0.3 * g && b - a > 0.8 * g && if down { a > edge - 0.2 * g && b < far } else { b < edge + 0.2 * g && a > far }
            }).map(|l| l.x()).filter(|x| !m.beats.iter().any(|b| (b.x - x).abs() < 1.0 * g)).collect();
            bare_stems.sort_by(f32::total_cmp);
            bare_stems.dedup_by(|a, b| *a - *b < 0.8 * g);
            for x in bare_stems.into_iter().filter(|_| self.notes.is_none()) {
                let Some(t) = stem_at(s, x - 0.3 * g, x + 0.3 * g, edge, far, down, g) else { continue };
                let base = if t.beams > 0 { 2 + t.beams as i8 } else if t.len < 0.55 * long.max(2.2 * g) { 1 } else { 2 };
                let dots = self.dots(x + 0.15 * g, x + 1.6 * g, band);
                m.beats.push(Beat { x, len: Some(Len::new(base, dots)), held: true, ..Default::default() });
            }
            self.tuplets(m, if down { (st.foot(), below) } else { (over, st.top()) });
            self.keep(m, &bare);
        }
        if let Some(n) = self.notes {
            self.from_notation(m, n);
            self.keep(m, &bare);
        }
        if m.readings.is_empty() || m.readings.iter().all(|r| r.iter().all(|s| s.len.is_none())) {
            self.rests(m, st, 0.0);
            self.keep(m, &bare);
        }
    }
    /// Put a reading of the lengths aside and go back to the bare numbers.
    fn keep(&self, m: &mut Measure, bare: &[Beat]) {
        m.beats.sort_by(|a, b| a.x.total_cmp(&b.x));
        let mut n = 0;
        let r = m.beats.iter().map(|b| {
            let beat = (!b.notes.is_empty()).then(|| { n += 1; n - 1 });
            Slot { x: b.x, len: b.len, beat, held: b.held }
        }).collect();
        m.readings.push(r);
        m.beats = bare.to_vec();
    }
    fn dots(&self, x0: f32, x1: f32, y: (f32, f32)) -> u8 {
        let g = self.st.gap;
        let mut v: Vec<f32> = self.s.signs.iter().filter(|q| {
            let (w, h) = (q.bb[2] - q.bb[0], q.bb[3] - q.bb[1]);
            let (x, cy) = mid(&q.bb);
            matches!(shape::kind(&q.text), shape::Kind::Dot) && w < 0.6 * g && h < 0.6 * g && x > x0 && x < x1 && cy > y.0 && cy < y.1
        }).map(|q| mid(&q.bb).0).collect();
        v.sort_by(f32::total_cmp);
        v.dedup_by(|a, b| (*a - *b).abs() < 0.25 * g);
        v.len().min(2) as u8
    }
    fn rests(&self, m: &mut Measure, st: &Staff, slack: f32) {
        let g = st.gap;
        for q in &self.s.signs {
            let shape::Kind::Rest(base) = shape::kind(&q.text) else { continue };
            let (x, y) = mid(&q.bb);
            if x < m.bb[0] || x > m.bb[2] || y < st.top() - (0.6 + slack) * g || y > st.foot() + (0.6 + slack) * g {
                continue;
            }
            // Another voice may play while this one rests.
            if m.beats.iter().any(|b| (b.x - x).abs() < 0.8 * g) {
                continue;
            }
            let dots = self.dots(q.bb[2], q.bb[2] + 1.2 * g, (st.top() - g, st.foot() + g));
            m.beats.push(Beat { x, len: Some(Len::new(base, dots)), ..Default::default() });
        }
        m.beats.sort_by(|a, b| a.x.total_cmp(&b.x));
    }
    /// A small number between the notes it belongs to.
    fn tuplets(&self, m: &mut Measure, band: (f32, f32)) {
        let g = self.st.gap;
        for q in &self.s.signs {
            let (x, y) = mid(&q.bb);
            if x < m.bb[0] || x > m.bb[2] || y < band.0 || y > band.1 || q.bb[3] - q.bb[1] > 1.6 * g || self.nums.iter().any(|n| x > n.bb[0] && x < n.bb[2] && y > n.bb[1] && y < n.bb[3]) {
                continue;
            }
            // Part of a longer number, such as that of the bar.
            if self.single.iter().any(|w| w.text.len() > 1 && w.text != "3:2" && x > w.bb[0] && x < w.bb[2] && y > w.bb[1] && y < w.bb[3]) {
                continue;
            }
            let c = q.text.trim().chars().next().unwrap_or(' ');
            let n = match c { '\u{E880}'..='\u{E889}' => c as u32 - 0xE880, '3' | '5' | '6' | '7' | '9' if q.text.trim().len() == 1 => c as u32 - 48, _ => continue } as u8;
            let of = match n { 3 => 2, 5 | 6 | 7 => 4, 9 => 8, _ => continue };
            // The group of notes whose middle is nearest to the number.
            let mut best: Option<(f32, usize, usize)> = None;
            for i in 0..m.beats.len() {
                let mut sum = 0.0;
                let unit = m.beats[i..].iter().take(n as usize).filter_map(|b| b.len).map(|l| l.base).max().unwrap_or(3);
                for j in i..m.beats.len() {
                    let Some(l) = m.beats[j].len else { break };
                    if l.tup.is_some() {
                        break;
                    }
                    sum += l.quarters() * 2f64.powi(unit as i32 - 2);
                    if (sum - n as f64).abs() < 0.01 && j > i {
                        let d = ((m.beats[i].x + m.beats[j].x) / 2.0 - x).abs();
                        if best.is_none_or(|b| d < b.0) {
                            best = Some((d, i, j));
                        }
                    }
                    if sum > n as f64 {
                        break;
                    }
                }
            }
            if let Some((_, i, j)) = best.filter(|b| b.0 < 2.0 * g) {
                m.beats[i..=j].iter_mut().filter_map(|b| b.len.as_mut()).for_each(|l| l.tup = Some((n, of)));
            }
        }
    }
    /// Heads, stems and rests on the staff above give the lengths.
    fn from_notation(&self, m: &mut Measure, n: &Staff) {
        let (s, g) = (self.s, n.gap);
        let below = (n.foot() + 7.0 * g).min(self.st.top());
        let over = self.ceiling.max(n.top() - 8.0 * g);
        let mut cols: Vec<(f32, Vec<(Box4, i8)>)> = vec![];
        let mut heads: Vec<(Box4, i8)> = s.signs.iter().filter_map(|q| match shape::kind(&q.text) {
            shape::Kind::Head(h) => Some((q.bb, h)),
            _ => None,
        }).filter(|(b, _)| { let (x, y) = mid(b); x > m.bb[0] && x < m.bb[2] && y > over && y < below && b[3] - b[1] > 0.7 * g }).collect();
        // Smaller heads are grace notes, which take no time.
        let mut hs: Vec<f32> = heads.iter().filter(|h| h.1 == 2).map(|h| h.0[3] - h.0[1]).collect();
        hs.sort_by(f32::total_cmp);
        if let Some(usual) = hs.get(hs.len() * 3 / 4).copied() {
            heads.retain(|h| h.0[3] - h.0[1] > 0.8 * usual);
        }
        heads.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
        for h in heads {
            let x = mid(&h.0).0;
            match cols.last_mut() {
                Some(c) if x - c.0 < 1.3 * g => c.1.push(h),
                _ => cols.push((x, vec![h])),
            }
        }
        let mut lens: Vec<(f32, Len)> = vec![];
        for (x, h) in &cols {
            let (x0, x1) = (h.iter().map(|q| q.0[0]).fold(f32::MAX, f32::min), h.iter().map(|q| q.0[2]).fold(f32::MIN, f32::max));
            let (y0, y1) = (h.iter().map(|q| mid(&q.0).1).fold(f32::MAX, f32::min), h.iter().map(|q| mid(&q.0).1).fold(f32::MIN, f32::max));
            let black = h.iter().map(|q| q.1).max().unwrap_or(2);
            let base = if black < 2 {
                black
            } else {
                let a = stem_at(s, x0 - 0.3 * g, x1 + 0.3 * g, y1 + 0.3 * g, over, false, g).filter(|t| t.len > 1.6 * g);
                let b = stem_at(s, x0 - 0.3 * g, x1 + 0.3 * g, y0 - 0.3 * g, below, true, g).filter(|t| t.len > 1.6 * g);
                let long = |t: &Option<Stem>| t.map_or(0.0, |t| t.len);
                let beams = match (a, b) {
                    (Some(p), Some(q)) if long(&a) == long(&b) => p.beams.max(q.beams),
                    _ => a.into_iter().chain(b).map(|t| t.beams).max().unwrap_or(0),
                };
                2 + beams as i8
            };
            let dots = self.dots(x1, x1 + 1.3 * g, (y0 - 0.9 * g, y1 + 0.9 * g));
            lens.push((*x, Len::new(base, dots)));
        }
        // Match columns with the numbers below; a head without a number is held over.
        for b in &mut m.beats {
            b.len = lens.iter().filter(|l| (l.0 - b.x).abs() < 1.25 * g).min_by(|p, q| (p.0 - b.x).abs().total_cmp(&(q.0 - b.x).abs())).map(|l| l.1);
        }
        for (x, l) in &lens {
            if !m.beats.iter().any(|b| (b.x - x).abs() < 1.25 * g) {
                m.beats.push(Beat { x: *x, len: Some(*l), held: true, ..Default::default() });
            }
        }
        self.rests(m, n, 0.0);
        self.tuplets(m, (over, below));
    }

    /// Slurs, slides, brackets, palm mutes: what belongs to notes of this system.
    fn marks(&self, ms: &mut [Measure]) {
        let (s, st, g) = (self.s, self.st, self.st.gap);
        // (measure, beat, note) by string, from left to right.
        let mut at: Vec<Vec<(usize, usize, usize, Box4, u8)>> = vec![vec![]; st.y.len()];
        for (i, m) in ms.iter().enumerate() {
            for (j, b) in m.beats.iter().enumerate() {
                for (k, n) in b.notes.iter().enumerate() {
                    at[n.string as usize].push((i, j, k, n.bb, n.fret));
                }
            }
        }
        let pair = |x0: f32, x1: f32, y: f32, reach: f32| {
            // Neighbours on one string whose places fit the ends of the sign.
            let mut best = None;
            for v in &at {
                for w in v.windows(2) {
                    let (a, b) = (&w[0], &w[1]);
                    let d = ((a.3[0] + a.3[2]) / 2.0 - x0).abs().min((a.3[2] - x0).abs()) + ((b.3[0] + b.3[2]) / 2.0 - x1).abs().min((b.3[0] - x1).abs());
                    let dy = (mid(&a.3).1 - y).abs();
                    if d < 1.6 * g && dy < reach {
                        let c = d + dy;
                        if best.as_ref().is_none_or(|(o, _, _)| c < *o) {
                            best = Some((c, (a.0, a.1, a.2, a.4), (b.0, b.1, b.2, b.4)));
                        }
                    }
                }
            }
            best.map(|b| (b.1, b.2))
        };
        let slurs: Vec<&Curve> = s.curves.iter().filter(|c| c.bb[2] - c.bb[0] > 0.8 * g && c.bb[3] - c.bb[1] < 2.5 * g && c.bb[3] > st.top() - 2.2 * g && c.bb[1] < st.foot() + 1.5 * g).collect();
        for c in slurs {
            let y = (c.at[0][1] + c.at[2][1]) / 2.0;
            if (c.at[1][1] - y).abs() < 0.08 * g {
                continue;
            }
            if let Some((a, b)) = pair(c.at[0][0], c.at[2][0], y, 1.6 * g) {
                if a.3 == b.3 {
                    ms[b.0].beats[b.1].notes[b.2].tied = true;
                } else {
                    ms[a.0].beats[a.1].notes[a.2].legato = true;
                }
            }
        }
        for l in s.segs.iter().filter(|l| l.w < 0.3 * g && l.b[0] - l.a[0] > 0.35 * g && l.b[0] - l.a[0] < 14.0 * g && (l.a[1] - l.b[1]).abs() > 0.12 * g && (l.a[1] - l.b[1]).abs() < 1.1 * g) {
            if near_line(st, l.y()).is_some() {
                if let Some((a, _)) = pair(l.a[0], l.b[0], l.y(), 0.5 * g) {
                    ms[a.0].beats[a.1].notes[a.2].slide = true;
                }
            }
        }
        // "/" and "\" typed between two numbers.
        for q in s.signs.iter().filter(|q| ["/", "\\"].contains(&q.text.trim())) {
            let (x, y) = mid(&q.bb);
            if let Some(line) = near_line(st, y) {
                if let Some(a) = at[line].iter().filter(|a| a.3[2] < x + 0.2 * g && x - a.3[2] < 3.0 * g).last() {
                    ms[a.0].beats[a.1].notes[a.2].slide = true;
                }
            }
        }
        // A number in brackets that repeats the one before is the same sound going on.
        for v in &at {
            for w in v.windows(2) {
                let same = w[0].4 == w[1].4;
                let next = w[0].0 == w[1].0 && w[0].1 + 1 == w[1].1 || w[0].0 + 1 == w[1].0 && w[1].1 == 0 && w[0].1 + 1 == ms[w[0].0].beats.len();
                let n = &ms[w[1].0].beats[w[1].1].notes[w[1].2];
                if same && next && n.ghost && !n.dead {
                    let n = &mut ms[w[1].0].beats[w[1].1].notes[w[1].2];
                    (n.tied, n.ghost) = (true, false);
                }
            }
        }
        let each = |ms: &mut [Measure], x0: f32, x1: f32, f: &dyn Fn(&mut Beat)| ms.iter_mut().flat_map(|m| &mut m.beats).filter(|b| b.x > x0 && b.x < x1 && !b.notes.is_empty()).for_each(f);
        let (lo, hi) = (self.notes.map_or(self.ceiling, |n| n.foot()), self.floor);
        for (i, w) in self.single.iter().enumerate() {
            let near = w.bb[3] < st.top() + 0.3 * g && w.bb[1] > lo.max(st.top() - 8.0 * g) || w.bb[1] > st.foot() - 0.3 * g && w.bb[3] < hi && w.bb[1] < st.foot() + 8.0 * g;
            if !near || w.x() < st.x0 - 2.0 * g {
                continue;
            }
            let low = w.text.to_lowercase();
            let palm = low.starts_with("p.m") || low == "pm" || low.starts_with("pm-");
            let ring = low.starts_with("let") || low.starts_with("l.r") || low.starts_with("l.v");
            if palm || ring {
                let end = self.reach(w, i);
                each(ms, w.bb[0] - 1.2 * g, end + 0.4 * g, &|b| if palm { b.palm = true } else { b.ring = true });
                continue;
            }
            if w.bb[3] < st.top() + 0.3 * g {
                if let Some(up) = words::bend(&w.text) {
                    // The arrow stands a little to the right of its note.
                    let hit = ms.iter_mut().flat_map(|m| &mut m.beats).filter(|b| !b.notes.is_empty() && b.x < w.x() + 0.6 * g && w.x() - b.x < 5.0 * g).last();
                    let arrow = self.text.iter().all(|t| !(t.text != w.text && t.text.contains(&w.text) && (t.y() - w.y()).abs() < 0.5 * g && t.bb[0] <= w.bb[0] && t.bb[2] >= w.bb[2] && t.text.split(' ').count() > 1 && words::bend(&t.text).is_none()));
                    if let (Some(b), true) = (hit, arrow) {
                        if let Some(n) = b.notes.iter_mut().min_by_key(|n| n.string) {
                            n.bend = up;
                        }
                    }
                } else if ["harm.", "harm", "n.h.", "nh", "a.h.", "ah", "p.h."].contains(&low.as_str()) {
                    each(ms, w.x() - 1.2 * g, w.x() + 1.2 * g, &|b| b.notes.iter_mut().for_each(|n| n.harmonic = true));
                }
            }
        }
        // Wavy lines: a sign of the music font, repeated.
        for q in &s.signs {
            if matches!(shape::kind(&q.text), shape::Kind::Wave) && mid(&q.bb).1 < st.top() + 0.5 * g && mid(&q.bb).1 > lo.max(st.top() - 7.0 * g) {
                let hit = ms.iter_mut().flat_map(|m| &mut m.beats).filter(|b| !b.notes.is_empty() && b.x < q.bb[2] + 0.2 * g && q.bb[0] - b.x < 1.5 * g).last();
                if let Some(b) = hit {
                    b.notes.iter_mut().for_each(|n| n.vibrato = true);
                }
            }
        }
    }
    /// Where the dashes behind a word end.
    fn reach(&self, w: &Words, _i: usize) -> f32 {
        let g = self.st.gap;
        let mut end = w.bb[2];
        let mut bits: Vec<(f32, f32)> = self.s.segs.iter().filter(|l| l.flat() && l.w < 0.3 * g && l.b[0] - l.a[0] < 60.0 * g && l.y() > w.bb[1] - 0.2 * g && l.y() < w.bb[3] + 0.3 * g).map(|l| (l.a[0], l.b[0])).collect();
        bits.extend(self.s.signs.iter().filter(|q| ["-", "–", "—", "_", "⁃", "|", "┤", "¬"].contains(&q.text.trim()) && mid(&q.bb).1 > w.bb[1] - 0.2 * g && mid(&q.bb).1 < w.bb[3] + 0.4 * g).map(|q| (q.bb[0], q.bb[2])));
        bits.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (a, b) in bits {
            if b > end && a - end < 1.8 * g && a > w.bb[0] {
                end = b;
            }
        }
        end
    }

    /// Words above the system: speed, section names, chord names and endings; lyrics below it.
    fn above(&self, ms: &mut [Measure], tempo: &mut Option<f32>) {
        let (st, g) = (self.st, self.st.gap);
        let top = self.notes.map_or(st.top(), |n| n.top());
        let lo = self.ceiling.max(top - 13.0 * g);
        let holds = |m: &Measure, x: f32| x >= m.bb[0] - 1.5 * g && x < m.bb[2] - 0.5 * g;
        // The speed of the first system can stand well above it.
        let far = if self.ceiling == 0.0 { 0.0 } else { lo };
        for w in self.text.iter().filter(|w| w.y() > far && w.y() < top) {
            if let Some(t) = words::tempo(&w.text) {
                if let Some(m) = ms.iter_mut().rev().find(|m| w.bb[0] >= m.bb[0] - 9.0 * g) {
                    m.tempo = Some(t);
                    tempo.get_or_insert(t);
                }
            } else if w.y() > lo && words::section(&w.text) {
                let last = ms.len() - 1;
                if let Some(m) = ms.iter().position(|m| holds(m, w.bb[0].max(st.x0))).or(Some(last)) {
                    ms[m].section = Some(w.text.trim().trim_matches(['[', ']', ':']).trim().to_string());
                }
            }
        }
        for w in self.single.iter().filter(|w| w.y() > lo && w.y() < st.top()) {
            let t = w.text.trim();
            let below_notes = self.notes.is_some_and(|n| w.y() > n.top() && w.y() < n.foot());
            if below_notes {
                continue;
            }
            // "T", "H", "P" and "A.H." are playing signs, a lone letter in a frame is a section.
            let inside = self.text.iter().any(|l| l.text.split(' ').count() > 1 && l.bb[0] <= w.bb[0] + 0.1 && l.bb[2] >= w.bb[2] - 0.1 && (l.y() - w.y()).abs() < 0.4 * g && !l.text.split(' ').all(words::chord));
            let level = self.single.iter().filter(|o| (o.y() - w.y()).abs() < 0.5 * g && words::chord(&o.text)).count();
            if words::chord(t) && !inside && (t.chars().count() > 1 || level > 1) {
                let hit = ms.iter_mut().flat_map(|m| &mut m.beats).min_by(|a, b| (a.x - w.bb[0]).abs().min((a.x - w.x()).abs()).total_cmp(&(b.x - w.bb[0]).abs().min((b.x - w.x()).abs())));
                if let Some(b) = hit.filter(|b| (b.x - w.bb[0]).abs() < 4.0 * g) {
                    b.chord = Some(words::tidy(t));
                }
            } else if t.len() <= 6 && t.starts_with(|c: char| ('1'..='9').contains(&c)) && t.trim_end_matches(|c: char| c.is_ascii_digit() || ",. -–".contains(c)).is_empty() && t.contains('.') {
                // An ending has its line above the number.
                let line = self.s.segs.iter().any(|l| l.flat() && l.b[0] - l.a[0] > 4.0 * g && l.a[0] < w.bb[0] + 0.5 * g && l.b[0] > w.bb[2] + g && l.y() < w.bb[1] + 0.3 * g && w.bb[1] - l.y() < 2.5 * g);
                if let (true, Some(m)) = (line, ms.iter_mut().find(|m| holds(m, w.bb[0]))) {
                    m.ending = Some(t.into());
                }
            } else if let Some(n) = t.strip_prefix(['x', 'X', '×']).or(t.strip_suffix(['x', 'X', '×'])).and_then(|n| n.trim().parse::<u8>().ok()).filter(|n| (2..=32).contains(n)) {
                if let Some(m) = ms.iter_mut().filter(|m| m.repeat_end > 0).min_by(|a, b| (a.bb[2] - w.x()).abs().total_cmp(&(b.bb[2] - w.x()).abs())) {
                    m.repeat_end = n;
                }
            }
        }
        // Lyrics: a row of words under the staff that has more letters than the playing signs do.
        let mut rows: Vec<Vec<&Words>> = vec![];
        for w in self.single.iter().filter(|w| w.bb[1] > st.foot() && w.bb[3] < self.floor && w.bb[1] < st.foot() + 14.0 * g && w.x() > st.x0) {
            match rows.iter_mut().find(|r| (r[0].bb[3] - w.bb[3]).abs() < 0.35 * r[0].em) {
                Some(r) => r.push(w),
                None => rows.push(vec![w]),
            }
        }
        let wordy = |r: &&Vec<&Words>| r.iter().filter(|w| w.text.chars().filter(|c| c.is_alphabetic()).count() >= 2 && !w.text.to_lowercase().starts_with("p.m") && w.text.to_lowercase() != "let" && w.text.to_lowercase() != "ring").count() >= 3;
        if let Some(r) = rows.iter().find(wordy) {
            for w in r.iter().filter(|w| w.text.chars().any(|c| c.is_alphabetic())) {
                let hit = ms.iter_mut().flat_map(|m| &mut m.beats).filter(|b| !b.notes.is_empty() && b.lyric.is_none()).min_by(|a, b| (a.x - w.x()).abs().total_cmp(&(b.x - w.x()).abs()));
                if let Some(b) = hit.filter(|b| (b.x - w.x()).abs() < 3.0 * g) {
                    b.lyric = Some(w.text.clone());
                }
            }
        }
    }
}
