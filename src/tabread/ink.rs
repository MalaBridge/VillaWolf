//! Scans and pictures. The page is made black and white and turned straight, staff lines and stems
//! are taken out, and what is left falls apart into single signs, each named by its shape. The
//! result is the same kind of `Sheet` a PDF with real text gives, so one reader serves both.

use super::read::{combs, staves, Staff};
use super::shape::{self, Look};
use super::sheet::{Box4, Curve, Picture, Seg, Sheet, Sign};

/// Width a page is given in the units of the reader, as an A4 page has in a PDF.
const WIDE: f32 = 595.0;

/// Black dots of a page.
struct Ink {
    w: usize,
    h: usize,
    on: Vec<bool>,
}

pub fn resize(p: &Picture, k: f32) -> Picture {
    let (w, h) = (((p.w as f32 * k).round() as usize).max(1), ((p.h as f32 * k).round() as usize).max(1));
    let mut px = vec![255u8; w * h];
    if k < 1.0 {
        // Every new dot is the mean of the ones it covers.
        let s = sums(p);
        for y in 0..h {
            let (y0, y1) = ((y as f32 / k) as usize, (((y + 1) as f32 / k) as usize).clamp(1, p.h));
            for x in 0..w {
                let (x0, x1) = ((x as f32 / k) as usize, (((x + 1) as f32 / k) as usize).clamp(1, p.w));
                let (y0, x0) = (y0.min(y1 - 1), x0.min(x1 - 1));
                px[y * w + x] = (area(&s, p.w, x0, y0, x1, y1) / ((x1 - x0) * (y1 - y0)) as u64) as u8;
            }
        }
    } else {
        for y in 0..h {
            for x in 0..w {
                px[y * w + x] = between(p, (x as f32 + 0.5) / k - 0.5, (y as f32 + 0.5) / k - 0.5);
            }
        }
    }
    Picture { w, h, px }
}
fn between(p: &Picture, x: f32, y: f32) -> u8 {
    if x < -1.0 || y < -1.0 || x > p.w as f32 || y > p.h as f32 {
        return 255;
    }
    let (x, y) = (x.clamp(0.0, (p.w - 1) as f32), y.clamp(0.0, (p.h - 1) as f32));
    let (i, j) = (x as usize, y as usize);
    let (fx, fy) = (x - i as f32, y - j as f32);
    let (i2, j2) = ((i + 1).min(p.w - 1), (j + 1).min(p.h - 1));
    let v = |a: usize, b: usize| p.px[b * p.w + a] as f32;
    ((v(i, j) * (1.0 - fx) + v(i2, j) * fx) * (1.0 - fy) + (v(i, j2) * (1.0 - fx) + v(i2, j2) * fx) * fy) as u8
}
/// Sums over all rectangles from the corner, to get means of any rectangle at once.
fn sums(p: &Picture) -> Vec<u64> {
    let mut s = vec![0u64; (p.w + 1) * (p.h + 1)];
    for y in 0..p.h {
        let mut row = 0u64;
        for x in 0..p.w {
            row += p.px[y * p.w + x] as u64;
            s[(y + 1) * (p.w + 1) + x + 1] = s[y * (p.w + 1) + x + 1] + row;
        }
    }
    s
}
fn area(s: &[u64], w: usize, x0: usize, y0: usize, x1: usize, y1: usize) -> u64 {
    let i = w + 1;
    s[y1 * i + x1] + s[y0 * i + x0] - s[y0 * i + x1] - s[y1 * i + x0]
}

/// Ink is what is darker than its surroundings, so shadows on a photo don't matter.
fn ink(p: &Picture) -> Ink {
    let s = sums(p);
    let r = (p.w / 45).max(12);
    let mut on = vec![false; p.w * p.h];
    for y in 0..p.h {
        let (y0, y1) = (y.saturating_sub(r), (y + r + 1).min(p.h));
        for x in 0..p.w {
            let (x0, x1) = (x.saturating_sub(r), (x + r + 1).min(p.w));
            let mean = area(&s, p.w, x0, y0, x1, y1) as f32 / ((x1 - x0) * (y1 - y0)) as f32;
            let v = p.px[y * p.w + x] as f32;
            on[y * p.w + x] = v < mean - (0.16 * mean).max(14.0) || v < 60.0;
        }
    }
    Ink { w: p.w, h: p.h, on }
}

/// How far the page is turned, as height over width.
fn slope(m: &Ink) -> f32 {
    let mut dots: Vec<(f32, f32)> = vec![];
    // Upper edges of the ink say as much as all of it.
    for y in 1..m.h {
        for x in 0..m.w {
            if m.on[y * m.w + x] && !m.on[(y - 1) * m.w + x] {
                dots.push((x as f32, y as f32));
            }
        }
    }
    let step = dots.len() / 120_000 + 1;
    let dots: Vec<(f32, f32)> = dots.into_iter().step_by(step).collect();
    let score = |t: f32| {
        let mut rows = vec![0u32; m.h + 2 * m.w / 10 + 8];
        let off = m.w as f32 / 10.0;
        for (x, y) in &dots {
            let i = (y - x * t + off).max(0.0) as usize;
            if let Some(r) = rows.get_mut(i) {
                *r += 1;
            }
        }
        rows.iter().map(|r| (*r as f64).powi(2)).sum::<f64>()
    };
    let mut best = (0.0f32, score(0.0) * 1.01);
    for (step, n) in [(0.004f32, 22), (0.001, 4), (0.0003, 4)] {
        let from = best.0;
        for i in -n..=n {
            let t = from + i as f32 * step;
            let s = score(t);
            if s > best.1 {
                best = (t, s);
            }
        }
    }
    best.0
}
fn turn(p: &Picture, t: f32) -> Picture {
    let (cx, cy) = (p.w as f32 / 2.0, p.h as f32 / 2.0);
    let a = t.atan();
    let (s, c) = a.sin_cos();
    let mut px = vec![255u8; p.w * p.h];
    for y in 0..p.h {
        for x in 0..p.w {
            let (dx, dy) = (x as f32 - cx, y as f32 - cy);
            px[y * p.w + x] = between(p, cx + dx * c - dy * s, cy + dx * s + dy * c);
        }
    }
    Picture { w: p.w, h: p.h, px }
}

/// For every dot of ink, how long the unbroken ink through it is, across or down.
fn runs(on: &[bool], w: usize, h: usize, down: bool) -> Vec<u16> {
    let mut v = vec![0u16; w * h];
    let (n, len) = if down { (w, h) } else { (h, w) };
    let at = |i: usize, j: usize| if down { j * w + i } else { i * w + j };
    for i in 0..n {
        let mut j = 0;
        while j < len {
            if !on[at(i, j)] {
                j += 1;
                continue;
            }
            let from = j;
            while j < len && on[at(i, j)] {
                j += 1;
            }
            let l = (j - from).min(u16::MAX as usize) as u16;
            (from..j).for_each(|k| v[at(i, k)] = l);
        }
    }
    v
}

/// A long thin stroke: where it begins and ends, and how thick it is, in dots.
struct Stroke {
    a: [f32; 2],
    b: [f32; 2],
    w: f32,
}
/// Strokes made of the dots `thin` allows, at least `least` long, forgiving holes of `hole` dots.
/// The dots used are given too.
fn strokes(thin: &[bool], w: usize, h: usize, down: bool, least: usize, hole: usize) -> Vec<(Stroke, Vec<usize>)> {
    let (n, len) = if down { (w, h) } else { (h, w) };
    let at = |i: usize, j: usize| if down { j * w + i } else { i * w + j };
    // Pieces as (row, from, to), then joined with the ones next to them.
    let mut v: Vec<(usize, usize, usize)> = vec![];
    for i in 0..n {
        let mut j = 0;
        while j < len {
            if !thin[at(i, j)] {
                j += 1;
                continue;
            }
            let from = j;
            let mut to = j;
            while j < len && (thin[at(i, j)] || j - to <= hole) {
                if thin[at(i, j)] {
                    to = j;
                }
                j += 1;
            }
            // Pieces of a slanted line are shorter than the whole.
            if to + 1 - from >= (least / 3).max(4) {
                v.push((i, from, to + 1));
            }
        }
    }
    let mut set: Vec<usize> = (0..v.len()).collect();
    fn root(s: &mut [usize], mut i: usize) -> usize {
        while s[i] != i {
            s[i] = s[s[i]];
            i = s[i];
        }
        i
    }
    let mut first = 0;
    for k in 0..v.len() {
        while v[first].0 + 1 < v[k].0 {
            first += 1;
        }
        for j in first..k {
            if v[j].0 + 1 == v[k].0 && v[j].1 <= v[k].2 + 1 && v[k].1 <= v[j].2 + 1 {
                let (a, b) = (root(&mut set, j), root(&mut set, k));
                set[b] = a;
            }
        }
    }
    let mut groups: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    for k in 0..v.len() {
        groups.entry(root(&mut set, k)).or_default().push(k);
    }
    let mut out = vec![];
    for g in groups.into_values() {
        let (from, to) = (g.iter().map(|&k| v[k].1).min().unwrap(), g.iter().map(|&k| v[k].2).max().unwrap());
        if to - from < least {
            continue;
        }
        let dots: Vec<usize> = g.iter().flat_map(|&k| (v[k].1..v[k].2).map(move |j| (k, j))).filter(|(k, j)| thin[at(v[*k].0, *j)]).map(|(k, j)| at(v[k].0, j)).collect();
        // A straight line through all of its dots.
        let (mut sx, mut sy, mut sxx, mut sxy) = (0f64, 0f64, 0f64, 0f64);
        for &d in &dots {
            let (i, j) = if down { (d % w, d / w) } else { (d / w, d % w) };
            let (x, y) = (j as f64, i as f64);
            (sx, sy, sxx, sxy) = (sx + x, sy + y, sxx + x * x, sxy + x * y);
        }
        let c = dots.len() as f64;
        let k = (c * sxy - sx * sy) / (c * sxx - sx * sx).max(1.0);
        let y = |x: f64| (sy / c + k * (x - sx / c)) as f32 + 0.5;
        let (a, b) = ([from as f32, y(from as f64)], [to as f32, y(to as f64)]);
        let t = dots.len() as f32 / (to - from) as f32;
        let flip = |p: [f32; 2]| if down { [p[1], p[0]] } else { p };
        out.push((Stroke { a: flip(a), b: flip(b), w: t }, dots));
    }
    out
}

/// A connected piece of ink.
struct Blob {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    dots: Vec<u32>,
}
impl Blob {
    fn of(dots: Vec<u32>, w: usize) -> Option<Blob> {
        let y = |d: &u32| *d as usize / w;
        let x = |d: &u32| *d as usize % w;
        Some(Blob { x0: dots.iter().map(x).min()?, x1: dots.iter().map(x).max()? + 1, y0: dots.iter().map(y).min()?, y1: dots.iter().map(y).max()? + 1, dots })
    }
    fn join(&mut self, o: Blob) {
        (self.x0, self.y0, self.x1, self.y1) = (self.x0.min(o.x0), self.y0.min(o.y0), self.x1.max(o.x1), self.y1.max(o.y1));
        self.dots.extend(o.dots);
    }
    fn look(&self, w: usize) -> Look {
        let (bw, bh) = (self.x1 - self.x0, self.y1 - self.y0);
        let mut m = vec![false; bw * bh];
        for d in &self.dots {
            let (x, y) = (*d as usize % w - self.x0, *d as usize / w - self.y0);
            m[y * bw + x] = true;
        }
        Look::from_ink(bw, bh, |x, y| m[y * bw + x] as u8 as f32)
    }
}
fn blobs(on: &[bool], w: usize, h: usize) -> Vec<Blob> {
    let mut seen = vec![false; w * h];
    let mut out = vec![];
    let mut todo: Vec<usize> = vec![];
    for i in 0..w * h {
        if !on[i] || seen[i] {
            continue;
        }
        seen[i] = true;
        todo.push(i);
        let mut b = Blob { x0: i % w, y0: i / w, x1: i % w + 1, y1: i / w + 1, dots: vec![] };
        while let Some(d) = todo.pop() {
            let (x, y) = (d % w, d / w);
            (b.x0, b.y0, b.x1, b.y1) = (b.x0.min(x), b.y0.min(y), b.x1.max(x + 1), b.y1.max(y + 1));
            b.dots.push(d as u32);
            for ny in y.saturating_sub(1)..(y + 2).min(h) {
                for nx in x.saturating_sub(1)..(x + 2).min(w) {
                    let n = ny * w + nx;
                    if on[n] && !seen[n] {
                        seen[n] = true;
                        todo.push(n);
                    }
                }
            }
        }
        out.push(b);
    }
    out
}

/// Thin flat lines of the page, in dots, and the staves they make in units of the reader.
fn find_lines(m: &Ink) -> (Vec<(Stroke, Vec<usize>)>, Vec<Staff>, f32) {
    let down = runs(&m.on, m.w, m.h, true);
    let most = (m.w as f32 / 240.0).max(4.0) as u16;
    let thin: Vec<bool> = m.on.iter().zip(&down).map(|(o, d)| *o && *d <= most).collect();
    let v = strokes(&thin, m.w, m.h, false, m.w / 60, (m.w / 200).max(7));
    // A cut-out of a page is measured with another ruler than a whole one.
    for wide in [WIDE, WIDE / 2.0, WIDE / 4.0, WIDE * 2.0] {
        let k = wide / m.w as f32;
        let s = Sheet { scanned: true, segs: v.iter().map(|s| seg(&s.0, k)).collect(), ..Default::default() };
        // Row by row works where beams lie on the lines, stroke by stroke where the paper is not flat.
        let (a, b) = (combs(&rows(m, k), true), staves(&s));
        let mut st = a;
        for s in b {
            match st.iter().position(|o| o.x0 < s.x1 && s.x0 < o.x1 && o.top() < s.foot() + 0.5 * s.gap && s.top() < o.foot() + 0.5 * s.gap) {
                Some(i) if st[i].y.len() < s.y.len() => st[i] = s,
                Some(_) => {}
                None => st.push(s),
            }
        }
        // Lines of different staves that happen to lie evenly.
        let g = usual(&st);
        st.retain(|s| (0.5 * g..1.75 * g).contains(&s.gap));
        // Chord diagrams side by side line up like a staff, but all their lines stop at once.
        st.retain(|s| {
            let (x0, x1) = ((s.x0 / k) as usize, ((s.x1 / k) as usize).min(m.w));
            let ink = |x: usize| s.y.iter().any(|y| { let y = (y / k) as usize; (y.saturating_sub(2)..(y + 3).min(m.h)).any(|y| m.on[y * m.w + x]) });
            (x0..x1).filter(|&x| !ink(x)).count() as f32 <= 0.06 * (x1 - x0) as f32
        });
        st.sort_by(|a, b| a.top().total_cmp(&b.top()));
        if !st.is_empty() {
            return (v, st, k);
        }
    }
    (v, vec![], WIDE / m.w as f32)
}
/// Rows of dots that are mostly ink over a long way: height, begin and end in units of the reader.
fn rows(m: &Ink, k: f32) -> Vec<(f32, f32, f32)> {
    let hole = (48.0 / k) as usize;
    let mut v: Vec<(f32, f32, f32, f32)> = vec![];
    for y in 0..m.h - 1 {
        let on = |x: usize| m.on[y * m.w + x] || m.on[(y + 1) * m.w + x];
        let mut close = |from: usize, to: usize, ink: usize| {
            let (n, ink) = ((to - from) as f32, ink as f32);
            if n * k > 45.0 && ink > 0.6 * n {
                v.push((y as f32 + 1.0, from as f32, to as f32, ink));
            }
        };
        // Names in front of a staff are ink too, but in short pieces.
        let first = |v: &mut dyn Iterator<Item = usize>| {
            let (mut n, mut gap) = (0, 0);
            for x in v {
                // Grain makes tiny holes.
                gap = if on(x) { 0 } else { gap + 1 };
                n = if gap > 2 { 0 } else { n + 1 };
                if n as f32 * k > 6.0 {
                    return Some((x, n));
                }
            }
            None
        };
        let Some((a, n)) = first(&mut (0..m.w)) else { continue };
        let Some((z, q)) = first(&mut (0..m.w).rev()) else { continue };
        let (mut from, mut to, mut ink) = (0, 0, 0);
        for x in a + 1 - n..z + q {
            if on(x) {
                if ink > 0 && x - to > hole {
                    close(from, to, ink);
                    ink = 0;
                }
                if ink == 0 {
                    from = x;
                }
                ink += 1;
                to = x + 1;
            }
        }
        if ink > 0 {
            close(from, to, ink);
        }
    }
    // Neighbouring rows are one line; its height is where most of the ink is.
    let mut out: Vec<(f32, f32, f32)> = vec![];
    let mut used = vec![false; v.len()];
    for i in 0..v.len() {
        if used[i] {
            continue;
        }
        let mut g = vec![i];
        for j in i + 1..v.len() {
            let l = v[*g.last().unwrap()];
            if v[j].0 - l.0 > 1.5 {
                break;
            }
            if !used[j] && v[j].0 > l.0 && v[j].1 < l.2 && l.1 < v[j].2 {
                used[j] = true;
                g.push(j);
            }
        }
        let most = g.iter().map(|&i| v[i].3).fold(0.0, f32::max);
        let g: Vec<usize> = g.into_iter().filter(|&i| v[i].3 > 0.85 * most).collect();
        let n = g.len() as f32;
        out.push((g.iter().map(|&i| v[i].0).sum::<f32>() / n * k, g.iter().map(|&i| v[i].1).fold(f32::MAX, f32::min) * k, g.iter().map(|&i| v[i].2).fold(0.0, f32::max) * k));
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}
/// The middle one of the gaps of all staves.
fn usual(st: &[Staff]) -> f32 {
    let mut v: Vec<f32> = st.iter().map(|s| s.gap).collect();
    v.sort_by(f32::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(7.0)
}
fn seg(s: &Stroke, k: f32) -> Seg {
    Seg { a: s.a.map(|x| x * k), b: s.b.map(|x| x * k), w: s.w * k }
}

/// Height of a letter's font from the height of its ink.
fn em(c: char, h: f32) -> f32 {
    h / match c {
        'a' | 'c' | 'e' | 'm' | 'n' | 'o' | 'r' | 's' | 'u' | 'v' | 'w' | 'x' | 'z' => 0.52,
        't' => 0.64,
        '(' | ')' | '/' | '&' => 0.85,
        _ => 0.72,
    }
}

/// Read a picture of a page.
pub fn page(p: &Picture) -> Sheet {
    let mut p = Picture { w: p.w, h: p.h, px: p.px.clone() };
    if p.w < 8 || p.h < 8 {
        return Sheet { w: WIDE, h: WIDE, picture: p, scanned: true, ..Default::default() };
    }
    // White music on black paper.
    if p.px.iter().map(|x| *x as u64).sum::<u64>() / (p.px.len() as u64) < 90 {
        p.px.iter_mut().for_each(|x| *x = 255 - *x);
    }
    let k = if p.w > 2700 { 2500.0 / p.w as f32 } else if p.w < 1100 { (1400.0 / p.w as f32).min(2.5) } else { 1.0 };
    if k != 1.0 {
        p = resize(&p, k);
    }
    let mut m = ink(&p);
    let t = slope(&m);
    if t.abs() > 0.0007 {
        p = turn(&p, t);
        m = ink(&p);
    }
    let (mut long, mut st, mut k) = find_lines(&m);
    // The distance between the lines decides how many dots are needed.
    if let Some(g) = st.iter().map(|s| s.gap / k).reduce(f32::max) {
        let want = if g < 13.0 { 17.0 / g } else if g > 34.0 { 22.0 / g } else { 1.0 };
        if want != 1.0 && (p.w as f32 * want) < 6000.0 {
            p = resize(&p, want);
            m = ink(&p);
            (long, st, k) = find_lines(&m);
        }
    }
    // Staves are read best when their gap is near the one of a printed page.
    if let Some(g) = Some(usual(&st)).filter(|g| !(4.5..11.0).contains(g)) {
        let by = 7.0 / g;
        k *= by;
        st.iter_mut().for_each(|s| {
            s.y.iter_mut().for_each(|y| *y *= by);
            (s.x0, s.x1, s.gap) = (s.x0 * by, s.x1 * by, s.gap * by);
        });
    }
    let (w, h) = (m.w, m.h);
    let mut out = Sheet { w: w as f32 * k, h: h as f32 * k, scanned: true, ..Default::default() };
    out.segs = long.iter().map(|s| seg(&s.0, k)).collect();
    if st.is_empty() {
        out.picture = p;
        return out;
    }
    // The reader gets the lines of the staves whole.
    out.segs.retain(|l| !st.iter().any(|s| l.b[0] > s.x0 - s.gap && l.a[0] < s.x1 + s.gap && (s.y.iter().any(|y| (y - l.y()).abs() < 0.2 * s.gap) || l.w > 0.22 * s.gap && l.y() > s.top() - 8.0 * s.gap && l.y() < s.foot() + 8.0 * s.gap)));
    for s in &st {
        out.segs.extend(s.y.iter().map(|y| Seg { a: [s.x0, *y], b: [s.x1, *y], w: 0.05 * s.gap }));
    }
    let big = st.iter().map(|s| s.gap).fold(0.0, f32::max) / k; // dots
    let near = |x: f32, y: f32| -> Option<(&Staff, f32)> {
        // The staff nearest to a place, in dots, and how many gaps it is away.
        let (x, y) = (x * k, y * k);
        st.iter().filter(|s| x > s.x0 - 3.0 * s.gap && x < s.x1 + 3.0 * s.gap).map(|s| (s, (s.top() - y).max(y - s.foot()).max(0.0) / s.gap)).min_by(|a, b| a.1.total_cmp(&b.1))
    };

    // Take the staff lines out where nothing else crosses them.
    let down = runs(&m.on, w, h, true);
    let across = runs(&m.on, w, h, false);
    let mut on = m.on.clone();
    for s in &st {
        let g = s.gap / k;
        let own: Vec<&(Stroke, Vec<usize>)> = long.iter().filter(|l| { let y = (l.0.a[1] + l.0.b[1]) / 2.0 * k; l.0.b[0] * k > s.x0 - s.gap && l.0.a[0] * k < s.x1 + s.gap && s.y.iter().any(|q| (q - y).abs() < 0.2 * s.gap) }).collect();
        // Usual thickness, long pieces counting for more than specks.
        let mut deep: Vec<u16> = own.iter().flat_map(|l| l.1.iter().map(|d| down[*d])).collect();
        deep.sort_unstable();
        let th = deep.get(deep.len() / 2).map_or(2.0, |d| *d as f32);
        let most = (1.6 * th + 1.5) as u16;
        // The bar of a "4" may lie on its string: short, by itself, with the tall stroke of the figure in it.
        let figure = |d: usize| {
            if s.y.len() == 5 || across[d] as f32 > 1.15 * g {
                return false;
            }
            let row = d / w * w;
            let mut a = d;
            while a > row && m.on[a - 1] {
                a -= 1;
            }
            (a..a + across[d] as usize).any(|q| down[q] as f32 > 0.8 * g)
        };
        for l in &own {
            l.1.iter().filter(|&&d| down[d] <= most && across[d] as f32 > 0.72 * g && !figure(d)).for_each(|&d| on[d] = false);
        }
        // Short pieces between numbers. The strokes of a number are shorter still.
        for y in &s.y {
            let y = y / k;
            let r = (0.12 * g).max(2.0);
            for yy in (y - r).max(0.0) as usize..=((y + r) as usize).min(h - 1) {
                for xx in (s.x0 / k).max(0.0) as usize..((s.x1 / k) as usize).min(w) {
                    let d = yy * w + xx;
                    if on[d] && down[d] <= most && across[d] as f32 > 0.72 * g && !figure(d) {
                        on[d] = false;
                    }
                }
            }
        }
    }

    // Ledger lines stick out of the noteheads.
    for d in 0..w * h {
        if on[d] && down[d] as f32 <= 0.2 * big && across[d] as f32 > 0.9 * big * 0.66 {
            if let Some((s, far)) = near((d % w) as f32, (d / w) as f32) {
                let g = s.gap / k;
                if s.y.len() == 5 && far > 0.3 && far < 6.0 && (1.35 * g..3.2 * g).contains(&(across[d] as f32)) {
                    on[d] = false;
                }
            }
        }
    }
    // Stems, bar lines and the sides of brackets.
    let across = runs(&on, w, h, false);
    let slim = (0.3 * big).max(4.0) as u16;
    let thin: Vec<bool> = (0..w * h).map(|i| on[i] && across[i] <= slim).collect();
    // Time signatures: two numbers that fill a staff together. They come first, as a "4" has a stem too.
    let whole = blobs(&on, w, h);
    for s in &st {
        let g = s.gap / k;
        let five = s.y.len() == 5;
        let (top, foot) = (s.top() / k, s.foot() / k);
        let mut part: Vec<&Blob> = whole.iter().filter(|b| b.y0 as f32 > top - 0.45 * g && (b.y1 as f32) < foot + 0.45 * g && b.x0 as f32 > s.x0 / k + if five { 0.3 } else { 1.95 } * g && (b.x1 as f32) < s.x1 / k && ((b.x1 - b.x0) as f32) < 3.4 * g && b.dots.len() as f32 > 0.02 * g * g).collect();
        part.sort_by_key(|b| b.x0);
        let mut i = 0;
        while i < part.len() {
            let (mut to, mut j) = (part[i].x1, i + 1);
            while j < part.len() && part[j].x0 < to {
                to = to.max(part[j].x1);
                j += 1;
            }
            let set = &part[i..j];
            i = j;
            let (y0, y1) = (set.iter().map(|b| b.y0).min().unwrap() as f32, set.iter().map(|b| b.y1).max().unwrap() as f32);
            let wide = (to - set[0].x0) as f32;
            // Frets on top of each other are smaller.
            if !five && (set[0].x0 as f32 > s.x0 / k + 5.0 * g || !set.iter().any(|b| (b.y1 - b.y0) as f32 > 1.3 * g) || (y0 + y1 - top - foot).abs() > g || !(2.2 * g..3.7 * g).contains(&(y1 - y0)) || wide < 0.6 * g || wide > 2.4 * g) {
                continue;
            }
            if five && y1 - y0 < 3.5 * g || five && !(0.9 * g..3.4 * g).contains(&wide) {
                continue;
            }
            let mid = if five { (top + foot) / 2.0 } else { (y0 + y1) / 2.0 } as usize;
            let (a, z): (Vec<u32>, Vec<u32>) = set.iter().flat_map(|b| b.dots.iter().copied()).partition(|d| (*d as usize / w) < mid);
            let read = |d: &[u32]| -> Option<Vec<(char, f32, Blob)>> {
                let one = |b: Blob| shape::music(&b.look(w), if five { (b.y1 - b.y0) as f32 / g } else { 2.0 }).filter(|m| ('\u{E080}'..='\u{E089}').contains(&m.0) && m.1 > if five { 0.62 } else { 0.55 }).map(|m| (m.0, m.1, b));
                let all = Blob::of(d.to_vec(), w)?;
                let (x0, n) = (all.x0, all.x1 - all.x0);
                if (n as f32) < 2.1 * g {
                    return Some(vec![one(all)?]);
                }
                let mut col = vec![0usize; n];
                d.iter().for_each(|d| col[*d as usize % w - x0] += 1);
                let cut = (n / 4..n * 3 / 4).min_by_key(|&i| (col[i], i.abs_diff(n / 2)))?;
                let (l, r): (Vec<u32>, Vec<u32>) = d.iter().copied().partition(|d| *d as usize % w - x0 < cut);
                Some(vec![one(Blob::of(l, w)?)?, one(Blob::of(r, w)?)?])
            };
            if let (Some(a), Some(z)) = (read(&a), read(&z)) {
                for (c, sure, b) in a.into_iter().chain(z) {
                    b.dots.iter().for_each(|d| on[*d as usize] = false);
                    let bb = [b.x0 as f32 * k, b.y0 as f32 * k, b.x1 as f32 * k, b.y1 as f32 * k];
                    out.signs.push(Sign { text: c.into(), bb, em: 4.0 * s.gap, sure, look: None });
                }
            }
        }
    }
    for s in st.iter().filter(|s| s.y.len() != 5) {
        let g = s.gap / k;
        let mid = (s.top() + s.foot()) / 2.0 / k;
        let mut own: Vec<(&Blob, char, f32)> = whole.iter().filter(|b| b.y0 as f32 > s.top() / k - 0.5 * g && (b.y1 as f32) < s.foot() / k + 0.5 * g && (0.95 * g..3.0 * g).contains(&((b.y1 - b.y0) as f32)) && (0.4 * g..2.6 * g).contains(&((b.x1 - b.x0) as f32))).filter_map(|b| shape::music(&b.look(w), 2.0).filter(|m| ('\u{E080}'..='\u{E089}').contains(&m.0) && m.1 > 0.5).map(|m| (b, m.0, m.1))).collect();
        // The letters TAB are three on top of each other.
        let tall: Vec<&Blob> = whole.iter().filter(|b| b.y0 as f32 > s.top() / k - 0.5 * g && (b.y1 as f32) < s.foot() / k + 0.5 * g && (b.y1 - b.y0) as f32 > 0.95 * g).collect();
        // The upper number loses its head to the string it stands under.
        let more: Vec<(&Blob, char, f32)> = own.iter().filter(|z| z.1 == '\u{E084}' && z.2 > 0.7).flat_map(|z| tall.iter().filter(|b| b.y0 < z.0.y0 && !own.iter().any(|o| std::ptr::eq(o.0, **b))).map(|b| (*b, '\u{E084}', 0.5)).collect::<Vec<_>>()).collect();
        own.extend(more);
        for a in &own {
            for z in &own {
                if a.2.max(z.2) < 0.7 || (a.0.y1 - a.0.y0).max(z.0.y1 - z.0.y0) as f32 <= 1.3 * g {
                    continue;
                }
                if ((a.0.x0 + a.0.x1) as f32) < 2.0 * (s.x0 / k + 1.95 * g) || a.1 == '\u{E081}' || tall.iter().filter(|b| b.x0 < a.0.x1 && a.0.x0 < b.x1).count() != 2 || !['\u{E082}', '\u{E084}', '\u{E088}'].contains(&z.1) {
                    continue;
                }
                let ((ax, zx), gap) = (((a.0.x0 + a.0.x1) as f32 / 2.0, (z.0.x0 + z.0.x1) as f32 / 2.0), z.0.y0 as f32 - a.0.y1 as f32);
                if (ax - zx).abs() < 0.35 * g && (-0.3 * g..0.8 * g).contains(&gap) && ((a.0.y0 + z.0.y1) as f32 / 2.0 - mid).abs() < 0.6 * g {
                    for (b, c, sure) in [a, z] {
                        b.dots.iter().for_each(|d| on[*d as usize] = false);
                        let bb = [b.x0 as f32 * k, b.y0 as f32 * k, b.x1 as f32 * k, b.y1 as f32 * k];
                        out.signs.push(Sign { text: (*c).into(), bb, em: 4.0 * s.gap, sure: *sure, look: None });
                    }
                }
            }
        }
    }
    drop(whole);
    // A short one must hang on something taller than a letter.
    let small = st.iter().map(|s| s.gap).fold(f32::MAX, f32::min) / k;
    let mut tall = vec![false; w * h];
    let deep = runs(&on, w, h, true);
    let mut block = vec![false; w * h];
    for s in &st {
        let g = s.gap / k;
        let fits: Vec<bool> = (0..w * h).map(|d| on[d] && (0.26 * g..0.72 * g).contains(&(deep[d] as f32))).collect();
        for (l, dots) in strokes(&fits, w, h, false, (1.3 * g) as usize, 5) {
            if near(l.a[0], l.a[1]).is_some_and(|n| n.1 < 8.0 && n.0.y[0] == s.y[0]) && (0.24 * g..0.75 * g).contains(&l.w) {
                dots.iter().for_each(|d| block[*d] = true);
            }
        }
    }
    let mut beamed = vec![false; w * h];
    for b in blobs(&on, w, h) {
        let beam = b.dots.iter().filter(|d| block[**d as usize]).count() as f32 > 0.4 * b.dots.len() as f32;
        if beam || (b.y1 - b.y0) as f32 > 2.7 * small {
            b.dots.iter().for_each(|d| (tall[*d as usize], beamed[*d as usize]) = (true, beam));
        }
    }
    // Under a number on a string only a small gap comes before its stem.
    let tab: Vec<bool> = (0..h).map(|y| st.iter().map(|s| (s.y.len() != 5, (s.top() / k - y as f32).max(y as f32 - s.foot() / k).max(0.0))).min_by(|a, b| a.1.total_cmp(&b.1)).is_some_and(|s| s.0)).collect();
    let part = |t: bool| -> Vec<bool> { thin.iter().enumerate().map(|(i, v)| *v && tab[i / w] == t).collect() };
    let least = (1.45 * big).min(0.95 * small) as usize;
    let mut ups = strokes(&part(false), w, h, true, least, (0.55 * big) as usize);
    ups.extend(strokes(&part(true), w, h, true, least, (0.25 * big) as usize));
    for (s, dots) in ups {
        let long = s.b[1] - s.a[1];
        if long < 1.45 * big && !dots.iter().any(|d| tall[*d]) || long < 1.7 * small && !dots.iter().any(|d| beamed[*d]) {
            continue;
        }
        let (x, y) = ((s.a[0] + s.b[0]) / 2.0, (s.a[1] + s.b[1]) / 2.0);
        if s.w > 0.32 * big || near(x, y).is_none_or(|n| n.1 > 9.0) {
            continue;
        }
        let mut v = seg(&s, k);
        if !v.upright() && (v.a[0] - v.b[0]).abs() > 0.12 * big * k {
            continue;
        }
        // The beginning of a flag must not make the stem lean.
        let mut xs: Vec<usize> = dots.iter().map(|d| d % w).collect();
        xs.sort_unstable();
        let x0 = (xs[xs.len() / 2] as f32 + 0.5) * k;
        (v.a[0], v.b[0]) = (x0, x0);
        // Numbers on neighbouring strings can look like one broken stroke.
        let tab = near(x, y).is_some_and(|n| n.1 == 0.0 && n.0.y.len() != 5);
        if tab {
            let mut rows: Vec<usize> = dots.iter().map(|d| d / w).collect();
            rows.dedup();
            rows.sort_unstable();
            rows.dedup();
            if (rows.len() as f32) < 0.9 * (s.b[1] - s.a[1]) {
                continue;
            }
        }
        dots.iter().for_each(|d| on[*d] = false);
        out.segs.push(v);
    }

    // A line that runs from one staff to the next is one again.
    let mut i = 0;
    while i < out.segs.len() {
        let (a, up) = (out.segs[i].clone(), out.segs[i].upright());
        let cut = |y: f32| { let r = (y / k) as usize; (r.saturating_sub(2)..(r + 3).min(h)).any(|r| r > 0 && tab[r] != tab[r - 1]) };
        let hit = if up && cut(a.b[1]) { out.segs.iter().position(|b| b.upright() && cut(b.a[1]) && (b.x() - a.x()).abs() < 0.12 * big * k && (b.a[1] - a.b[1]).abs() < 0.3 * big * k && b.b[1] > a.b[1]) } else { None };
        match hit {
            Some(j) => {
                out.segs[i].b[1] = out.segs[j].b[1];
                out.segs.remove(j);
                i -= (j < i) as usize;
            }
            None => i += 1,
        }
    }

    // Beams and rests that are blocks: ink of an even height over a good length. What hangs on them, and
    // the lines they lie on, is thinner or taller.
    let down = runs(&on, w, h, true);
    let mut sizes: Vec<f32> = st.iter().map(|s| s.gap / k).collect();
    sizes.sort_by(f32::total_cmp);
    sizes.dedup_by(|a, b| (*a / *b - 1.0).abs() < 0.1);
    for size in sizes {
        let fits = |d: usize| on[d] && (0.26 * size..0.84 * size).contains(&(down[d] as f32));
        let block: Vec<bool> = (0..w * h).map(fits).collect();
        for (s, dots) in strokes(&block, w, h, false, (0.85 * size) as usize, 1) {
            let (x, y) = ((s.a[0] + s.b[0]) / 2.0, (s.a[1] + s.b[1]) / 2.0);
            let Some((staff, far)) = near(x, y).filter(|n| n.1 < 8.0 && (n.0.gap / k / size - 1.0).abs() < 0.12) else { continue };
            let long = s.b[0] - s.a[0];
            // Dots far from the middle line mean it is no block.
            let off = dots.iter().map(|d| { let (x, y) = ((d % w) as f32, (d / w) as f32 + 0.5); (y - s.a[1] - (s.b[1] - s.a[1]) * (x - s.a[0]) / long).abs() }).sum::<f32>() / dots.len() as f32;
            if staff.y.len() == 5 && s.w < 0.36 * size && long < 1.2 * size {
                continue;
            }
            if !(0.24 * size..0.86 * size).contains(&s.w) || off > 0.32 * s.w || long < 1.5 * s.w || (s.b[1] - s.a[1]).abs() > 0.6 * long {
                continue;
            }
            let g = staff.gap;
            let v = seg(&s, k);
            let held = out.segs.iter().any(|l| l.upright() && l.w < 0.3 * g && l.x() > v.a[0] - 0.3 * g && l.x() < v.b[0] + 0.3 * g && l.a[1].min(l.b[1]) < v.y() + 0.6 * g && l.a[1].max(l.b[1]) > v.y() - 0.6 * g);
            if !held {
                // A whole rest hangs from a line, a half rest sits on one.
                if long > 1.9 * size || far > 0.0 || (s.b[1] - s.a[1]).abs() > 0.15 * size {
                    continue;
                }
                let to = |y: f32| staff.y.iter().map(|l| (l - y).abs()).fold(f32::MAX, f32::min);
                let (top, foot) = (v.y() - v.w / 2.0, v.y() + v.w / 2.0);
                let c = if to(top) < to(foot) { "\u{E4E3}" } else { "\u{E4E4}" };
                out.signs.push(Sign { text: c.into(), bb: [v.a[0], top, v.b[0], foot], em: 4.0 * g, sure: 0.85, look: None });
            } else {
                out.segs.push(v);
            }
            dots.iter().for_each(|d| on[*d] = false);
        }
    }

    // What is left are signs, beams and slurs.
    let mut all: Vec<Blob> = blobs(&on, w, h).into_iter().filter(|b| b.dots.len() as f32 > 0.012 * big * big).collect();
    // The dot of an "i" belongs to it.
    all.sort_by_key(|b| b.y0);
    let mut i = 0;
    while i < all.len() {
        let b = &all[i];
        let (bw, bh) = ((b.x1 - b.x0) as f32, (b.y1 - b.y0) as f32);
        let free = near((b.x0 + b.x1) as f32 / 2.0, b.y1 as f32).is_none_or(|n| n.1 > 1.0);
        if free && bh < 0.4 * big && bw < 0.5 * big {
            let hit = (i + 1..all.len()).find(|&j| {
                let o = &all[j];
                let (ow, oh) = ((o.x1 - o.x0) as f32, (o.y1 - o.y0) as f32);
                let mid = (b.x0 + b.x1) as f32 / 2.0;
                oh > 1.8 * bh && oh < 14.0 * bh && ow < 0.75 * oh && mid > o.x0 as f32 - 0.3 * bw && mid < o.x1 as f32 + 0.6 * bw && o.y0 >= b.y1 && ((o.y0 - b.y1) as f32) < 0.4 * oh
            });
            if let Some(j) = hit {
                let b = all.remove(i);
                all[j - 1].join(b);
                continue;
            }
        }
        i += 1;
    }
    let mut dashes: Vec<Seg> = vec![];
    for b in all {
        let bb: Box4 = [b.x0 as f32 * k, b.y0 as f32 * k, b.x1 as f32 * k, b.y1 as f32 * k];
        let at = near((b.x0 + b.x1) as f32 / 2.0, (b.y0 + b.y1) as f32 / 2.0);
        let g = at.map_or(big * k, |n| n.0.gap);
        let (bw, bh) = (bb[2] - bb[0], bb[3] - bb[1]);
        let fill = b.dots.len() as f32 * k * k / (bw * bh);
        if bh < 0.28 * g && bw > 2.3 * bh && fill > 0.6 {
            dashes.push(Seg { a: [bb[0], (bb[1] + bb[3]) / 2.0], b: [bb[2], (bb[1] + bb[3]) / 2.0], w: bh });
            continue;
        }
        let bar = |up: bool| if up { Seg { a: [(bb[0] + bb[2]) / 2.0, bb[1]], b: [(bb[0] + bb[2]) / 2.0, bb[3]], w: bw } } else { Seg { a: [bb[0], (bb[1] + bb[3]) / 2.0], b: [bb[2], (bb[1] + bb[3]) / 2.0], w: bh } };
        if bh > 0.75 * g && bh > 5.5 * bw && fill > 0.75 || bh > 2.4 * g && bw < g && fill > 0.8 {
            out.segs.push(bar(true));
            continue;
        }
        // Heights of the ink column by column tell a slanted beam from a slur.
        if bw > 0.45 * g && bh < 6.0 * g && (bw > 1.35 * bh || bw > 2.5 * g) {
            let n = b.x1 - b.x0;
            let mut col = vec![(usize::MAX, 0usize, 0usize); n];
            for d in &b.dots {
                let (x, y) = (*d as usize % w - b.x0, *d as usize / w);
                let c = &mut col[x];
                *c = (c.0.min(y), c.1.max(y + 1), c.2 + 1);
            }
            let col: Vec<(f32, f32, f32)> = col.into_iter().filter(|c| c.2 > 0).map(|c| (c.0 as f32 * k, c.1 as f32 * k, c.2 as f32 * k)).collect();
            let q = (col.len() / 8).max(1);
            let mid = |r: &[(f32, f32, f32)]| r.iter().map(|c| (c.0 + c.1) / 2.0).sum::<f32>() / r.len() as f32;
            let c = col.len();
            let (l, m, r) = (mid(&col[..q]), mid(&col[c / 2 - c.min(q) / 2..(c / 2 + q).min(c)]), mid(&col[c - q..]));
            let mut t: Vec<f32> = col.iter().map(|c| c.2).collect();
            t.sort_by(f32::total_cmp);
            let (thick, low, top) = (t[c / 2], t[c / 10], t[c - 1 - c / 10]);
            let solid = col.iter().map(|c| c.2 / (c.1 - c.0)).sum::<f32>() / c as f32 > 0.93;
            if solid && (0.25..1.0).contains(&(thick / g)) && low > 0.6 * thick && top < 1.5 * thick && (m - (l + r) / 2.0).abs() < 0.25 * thick && bw > 1.6 * thick && at.is_some_and(|a| a.1 < 9.0) {
                out.segs.push(Seg { a: [bb[0], l], b: [bb[2], r], w: thick });
                continue;
            }
            if solid && thick < 0.3 * g && bw > 0.9 * g && bw > 2.0 * bh {
                let straight = (m - (l + r) / 2.0).abs() < 0.07 * g;
                if straight {
                    out.segs.push(Seg { a: [bb[0], l], b: [bb[2], r], w: thick });
                } else {
                    out.curves.push(Curve { bb, at: [[bb[0], l], [(bb[0] + bb[2]) / 2.0, m], [bb[2], r]] });
                }
                continue;
            }
        }
        let inside = at.is_some_and(|a| a.1 == 0.0);
        let mut put = |b: &Blob, look: Look| {
            let bb: Box4 = [b.x0 as f32 * k, b.y0 as f32 * k, b.x1 as f32 * k, b.y1 as f32 * k];
            let tall = bb[3] - bb[1];
            let (mut text, mut sure) = (String::new(), 0.0);
            if !inside {
                // Outside the staves it may be a letter, if no music sign fits better.
                let music = shape::music(&look, tall / g).filter(|_| at.is_some_and(|a| a.1 < 6.0)).map_or(0.0, |m| m.1);
                if let Some((c, s)) = shape::letter(&look).filter(|l| l.1 > 0.62 && l.1 > music) {
                    (text, sure) = (c.to_string(), s);
                }
            }
            let em = text.chars().next().map_or(tall, |c| em(c, tall));
            out.signs.push(Sign { text, bb, em, sure, look: Some(look) });
        };
        // Black noteheads, also several on top of each other.
        let whole = {
            let mut row = vec![(usize::MAX, 0usize); b.y1 - b.y0];
            b.dots.iter().for_each(|d| { let (x, y) = (*d as usize % w, *d as usize / w - b.y0); row[y] = (row[y].0.min(x), row[y].1.max(x + 1)); });
            b.dots.len() as f32 / row.iter().map(|r| r.1.saturating_sub(r.0)).sum::<usize>().max(1) as f32
        };
        if whole > 0.94 && at.is_some_and(|a| a.0.y.len() == 5 && a.1 < 7.0) && (0.95..1.75).contains(&(bw / g)) && (0.75..7.4).contains(&(bh / g)) && fill > 0.6 {
            let n = (bh / g).round().max(1.0);
            for i in 0..n as usize {
                let y = bb[1] + bh / n * i as f32;
                out.signs.push(Sign { text: "\u{E0A4}".into(), bb: [bb[0], y, bb[2], y + bh / n], em: 4.0 * g, sure: 0.85, look: None });
            }
            continue;
        }
        // Noteheads of a chord still held together by a rest of the stem.
        if at.is_some_and(|a| a.0.y.len() == 5 && a.1 < 7.0) && (1.08..2.6).contains(&(bw / g)) && (0.8..8.5).contains(&(bh / g)) {
            let mut row = vec![0usize; b.y1 - b.y0];
            b.dots.iter().for_each(|d| row[*d as usize / w - b.y0] += 1);
            let wide = |i: usize| row[i] as f32 > 0.6 * g / k;
            let (mut i, mut heads) = (0, vec![]);
            while i < row.len() {
                let from = i;
                while i < row.len() && wide(i) {
                    i += 1;
                }
                if (i - from) as f32 * k > 0.62 * g {
                    heads.push((from, i));
                }
                i += 1;
            }
            let part: usize = heads.iter().map(|h| h.1 - h.0).sum();
            let ink: usize = heads.iter().flat_map(|h| row[h.0..h.1].iter()).sum();
            if (heads.len() > 1 || heads.len() == 1 && bw > 1.45 * g) && ink as f32 > 0.68 * part as f32 * (bw / k).min(1.35 * g / k) && ink as f32 > 0.7 * b.dots.len() as f32 {
                for (from, to) in heads {
                    let (a, z) = (bb[1] + from as f32 * k, bb[1] + to as f32 * k);
                    let n = ((z - a) / g).round().max(1.0);
                    for i in 0..n as usize {
                        let y = a + (z - a) / n * i as f32;
                        out.signs.push(Sign { text: "\u{E0A4}".into(), bb: [bb[0], y, bb[2], y + (z - a) / n], em: 4.0 * g, sure: 0.85, look: None });
                    }
                }
                continue;
            }
        }
        let look = b.look(w);
        // Flags are known by where they hang, as every font draws them its own way.
        if (0.45 * g..1.6 * g).contains(&bw) && (1.3 * g..4.2 * g).contains(&bh) && at.is_some_and(|a| a.1 < 8.0) {
            let tip = out.segs.iter().filter(|l| l.upright() && l.w < 0.35 * g).find_map(|l| {
                let (a, z) = (l.a[1].min(l.b[1]), l.a[1].max(l.b[1]));
                let by = (l.x() - bb[0]).abs() < 0.35 * g && z - a > 1.4 * g;
                if by && (bb[1] - a).abs() < 0.8 * g && bb[3] < z + 0.5 * g { Some(true) } else if by && (bb[3] - z).abs() < 0.8 * g && bb[1] > a - 0.5 * g { Some(false) } else { None }
            });
            let m = shape::music(&look, bh / g);
            if let Some(up) = tip.filter(|_| m.is_none_or(|m| m.1 < 0.62 || ('\u{E240}'..='\u{E245}').contains(&m.0)) && fill < 0.62) {
                let n = match m { Some((c, s)) if s > 0.5 && ('\u{E240}'..='\u{E245}').contains(&c) => (c as u32 - 0xE240) / 2, _ => 0 };
                out.signs.push(Sign { text: char::from_u32(0xE240 + 2 * n + !up as u32).unwrap().into(), bb, em: 4.0 * g, sure: 0.8, look: None });
                continue;
            }
        }
        // Numbers on neighbouring strings that touch.
        if let Some(s) = at.filter(|a| a.1 == 0.0 && a.0.y.len() != 5).map(|a| a.0).filter(|_| bh > 1.45 * g && bw < 2.4 * g) {
            let mut row = vec![0usize; b.y1 - b.y0];
            b.dots.iter().for_each(|d| row[*d as usize / w - b.y0] += 1);
            let r = (0.2 * g / k) as usize;
            let mut cuts = vec![0usize];
            for p in s.y.windows(2) {
                let y = ((p[0] + p[1]) / 2.0 / k) as isize - b.y0 as isize;
                if y > 2 * r as isize && y < row.len() as isize - 2 * r as isize {
                    let y = y as usize;
                    cuts.push((y - r..=y + r).min_by_key(|&i| (row[i], i.abs_diff(y))).unwrap());
                }
            }
            cuts.push(row.len());
            let slice = |from: usize, to: usize| Blob::of(b.dots.iter().copied().filter(|d| (from..to).contains(&(*d as usize / w - b.y0))).collect(), w).map(|b| { let l = b.look(w); (b, l) });
            let like = |p: &(Blob, Look)| shape::digit(&p.1).map_or(0.0, |d| d.1);
            // Large figures reach into the next one: each may be a little taller than its share.
            let tall = (0.12 * g / k).max(1.0) as usize;
            let parts: Vec<(Blob, Look)> = cuts.windows(2).filter_map(|c| {
                let plain = slice(c[0], c[1])?;
                let more = [(1, 0), (0, 1), (1, 1), (2, 0), (0, 2), (2, 2), (3, 0), (0, 3)].into_iter().filter(|_| like(&plain) < 0.9).filter_map(|(a, b)| slice(c[0].saturating_sub(a * tall), c[1] + b * tall)).max_by(|a, b| like(a).total_cmp(&like(b)));
                Some(match more { Some(m) if like(&m) > like(&plain) + 0.03 => m, _ => plain })
            }).collect();
            if parts.len() > 1 && parts.iter().filter(|p| shape::digit(&p.1).is_some_and(|d| d.1 > 0.6)).count() * 2 >= parts.len() {
                parts.into_iter().for_each(|(b, l)| put(&b, l));
                continue;
            }
        }
        // A number caught in the brackets around it.
        if inside && at.is_some_and(|a| a.0.y.len() != 5) && (0.6 * g..1.8 * g).contains(&bh) && (0.95 * g..2.8 * g).contains(&bw) && at.is_some_and(|a| bb[0] > a.0.x0 + 1.95 * g) && shape::digit(&look).is_none_or(|d| d.1 < 0.62) {
            let n = b.x1 - b.x0;
            let core = [0.17, 0.23, 0.3].iter().filter_map(|c| {
                let (l, r) = (b.x0 + (c * n as f32) as usize, b.x1 - (c * n as f32) as usize);
                let mut on = vec![false; n * (b.y1 - b.y0)];
                b.dots.iter().filter(|d| (l..r).contains(&(**d as usize % w))).for_each(|d| on[(*d as usize / w - b.y0) * n + *d as usize % w - b.x0] = true);
                let big = blobs(&on, n, b.y1 - b.y0).into_iter().max_by_key(|b| b.dots.len())?;
                let part = Blob::of(big.dots.iter().map(|d| ((*d as usize / n + b.y0) * w + *d as usize % n + b.x0) as u32).collect(), w)?;
                let l = part.look(w);
                let s = shape::digit(&l)?.1;
                Some((s, part, l))
            }).max_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, part, l)) = core.filter(|c| c.0 > 0.7) {
                put(&part, l);
                continue;
            }
        }
        // The two numbers of a time signature that touch.
        if inside && (3.3..4.5).contains(&(bh / g)) && (0.9..3.2).contains(&(bw / g)) {
            let mut row = vec![0usize; b.y1 - b.y0];
            b.dots.iter().for_each(|d| row[*d as usize / w - b.y0] += 1);
            let n = row.len();
            let cut = (n * 4 / 10..n * 6 / 10).min_by_key(|&i| (row[i], i.abs_diff(n / 2))).unwrap_or(n / 2);
            let (a, z): (Vec<u32>, Vec<u32>) = b.dots.iter().copied().partition(|d| *d as usize / w - b.y0 < cut);
            if let (Some(a), Some(z)) = (Blob::of(a, w), Blob::of(z, w)) {
                let good = |b: &Blob| { let l = b.look(w); shape::digit(&l).map_or(0.0, |d| d.1).max(shape::music(&l, 2.0).filter(|m| ('\u{E080}'..='\u{E089}').contains(&m.0)).map_or(0.0, |m| m.1)) };
                if good(&a).min(good(&z)) > 0.6 {
                    let (la, lz) = (a.look(w), z.look(w));
                    put(&a, la);
                    put(&z, lz);
                    continue;
                }
            }
        }
        // Two digits that touch.
        if inside && bh > 0.6 * g && bh < 1.5 * g && bw > 0.95 * bh && bw < 2.3 * bh {
            let whole = shape::digit(&look).map_or(0.0, |d| d.1).max(shape::music(&look, bh / g).map_or(0.0, |m| m.1));
            let n = b.x1 - b.x0;
            let mut col = vec![0usize; n];
            b.dots.iter().for_each(|d| col[*d as usize % w - b.x0] += 1);
            if let Some(cut) = (n * 3 / 10..n * 7 / 10).min_by_key(|&i| (col[i], i.abs_diff(n / 2))).filter(|_| whole < 0.8) {
                let part = |a: usize, z: usize| Blob::of(b.dots.iter().copied().filter(|d| (a..z).contains(&(*d as usize % w - b.x0))).collect(), w);
                if let (Some(l), Some(r)) = (part(0, cut), part(cut, n)) {
                    let (a, z) = (l.look(w), r.look(w));
                    let least = shape::digit(&a).map_or(0.0, |d| d.1).min(shape::digit(&z).map_or(0.0, |d| d.1));
                    if least > whole.max(0.55) {
                        put(&l, a);
                        put(&r, z);
                        continue;
                    }
                }
            }
        }
        put(&b, look);
    }
    // The letters TAB, whatever is left of them, are no numbers.
    for s in st.iter().filter(|s| s.y.len() != 5) {
        let mut v: Vec<usize> = (0..out.signs.len()).filter(|&i| { let b = &out.signs[i].bb; let (x, y) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0); x > s.x0 && x < s.x0 + 1.95 * s.gap && y > s.top() && y < s.foot() && b[3] - b[1] > 0.7 * s.gap }).collect();
        v.sort_by(|a, b| out.signs[*a].bb[1].total_cmp(&out.signs[*b].bb[1]));
        for (n, i) in v.iter().enumerate() {
            let q = &mut out.signs[*i];
            q.text = if v.len() == 3 { ["T", "A", "B"][n].into() } else { "T".into() };
            (q.sure, q.look) = (0.8, None);
        }
    }
    // Two dashes on top of each other are an equals sign.
    let mut used = vec![false; dashes.len()];
    for i in 0..dashes.len() {
        for j in 0..dashes.len() {
            let (a, b) = (&dashes[i], &dashes[j]);
            let (la, lb) = (a.b[0] - a.a[0], b.b[0] - b.a[0]);
            let d = b.y() - a.y();
            if !used[i] && !used[j] && d > 0.1 * la && d < 0.8 * la && (la / lb - 1.0).abs() < 0.2 && (a.x() - b.x()).abs() < 0.2 * la {
                (used[i], used[j]) = (true, true);
                out.signs.push(Sign { text: "=".into(), bb: [a.a[0], a.y() - a.w / 2.0, a.b[0], b.y() + b.w / 2.0], em: 1.7 * la, sure: 0.9, look: None });
            }
        }
    }
    out.segs.extend(dashes.into_iter().zip(used).filter(|x| !x.1).map(|x| x.0));
    out.picture = p;
    out
}
