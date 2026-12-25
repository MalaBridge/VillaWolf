//! Fingerings of plucked strings: numbers of the left hand, letters of the right, string numbers,
//! positions and barrés. From the note outwards: left hand, right hand, strings, positions.
//! Part of `staffdraw.rs`.

use super::*;

const LH: [&str; 6] = ["0", "1", "2", "3", "4", "T"];
const RH: [&str; 5] = ["p", "i", "m", "a", "c"];
const LH_SIZE: f32 = 1.5;
const RH_SIZE: f32 = 1.8;
/// An open string, where others have the number of their string.
const OPEN: u8 = 99;

/// Move heights apart until none is nearer to the next than `least`; they come in from top to bottom.
fn spread(ys: &mut [f32], least: f32) {
    for _ in 0..30 {
        for i in 1..ys.len() {
            let short = least - (ys[i] - ys[i - 1]);
            if short > 0.001 {
                ys[i - 1] -= short / 2.0;
                ys[i] += short / 2.0;
            }
        }
    }
}
/// The notes of a chord that share a finger: (finger, lowest, highest), as places in `heads`.
fn fingers(c: &Ch, left: bool) -> Vec<(u8, usize, usize)> {
    let mut out: Vec<(u8, usize, usize)> = vec![];
    for (i, h) in c.heads.iter().enumerate().filter(|h| h.1.head != Some(TOUCH)) {
        let Some(f) = c.ev.notes.get(h.n).and_then(|n| if left { n.lh } else { n.rh }) else { continue };
        match out.last_mut().filter(|o| o.0 == f && o.2 + 1 == i && !(left && f == 0)) {
            Some(o) => o.2 = i,
            None => out.push((f, i, i)),
        }
    }
    out
}
fn letter(d: &D) -> Font {
    text_font(d.font, false, true)
}

impl D<'_> {
    /// An upright bracket in front of notes, open towards them.
    fn upright(&mut self, x: f32, a: f32, b: f32, top: bool, e: Option<Elem>) {
        let h = 0.35 * self.sp;
        self.line([x, a], [x, b], 0.12, e);
        self.line([x, b], [x + h, b], 0.12, e);
        if top {
            self.line([x, a], [x + h, a], 0.12, e);
        }
    }
    /// Fingers in a column in front of a chord.
    fn column(&mut self, p: &P, ix: usize, at: f32, left: bool) {
        let (sp, c) = (self.sp, p.c);
        let mut list = fingers(c, left);
        list.reverse();
        let (f, size) = if left { (text_font("PT Sans", true, false), LH_SIZE) } else { (letter(self), RH_SIZE) };
        // Middle of a figure over its baseline.
        let half = if left { 0.52 } else { 0.42 } * sp;
        let mut ys: Vec<f32> = list.iter().map(|g| (self.y(c.heads[g.1].pos) + self.y(c.heads[g.2].pos)) / 2.0).collect();
        spread(&mut ys, 1.15 * sp);
        let x = p.x - at * sp;
        for (g, y) in list.iter().zip(ys) {
            let n = c.heads[g.2].n as u8;
            let what = if left { What::Lh(n) } else { What::Rh(n) };
            let (e, by) = (p.part(ix, what), self.by(&c.ev.moved, &what.key()));
            let t = if left { LH[g.0.min(5) as usize] } else { RH[g.0.min(4) as usize] };
            let w = text_width(f, t, size * sp);
            self.text(f, t, size * sp, x - w / 2.0 + by[0], y + half + by[1], e);
            if g.1 != g.2 {
                let (a, b) = (self.y(c.heads[g.2].pos) - 0.4 * sp, self.y(c.heads[g.1].pos) + 0.4 * sp);
                self.upright(x + 0.6 * sp + by[0], a + by[1], b + by[1], true, e);
            }
        }
    }
}

/// What stands in front of the notes; `engrave::finish_chord` has kept room for it.
pub(super) fn before(d: &mut D, ix: usize, ps: &[P], spans: &[&Span], open: &[u8]) {
    let sp = d.sp;
    for (i, p) in ps.iter().enumerate() {
        let c = p.c;
        if c.ev.is_rest() {
            continue;
        }
        d.ink = c.ev.color.map_or(Ink::Ink, Ink::Rgb);
        for (k, left) in [(0, true), (1, false)] {
            if c.hands[k] > 0.0 {
                d.column(p, ix, c.hands[k], left);
            }
        }
        if let (true, Some(x)) = (c.hands[2] > 0.0, spans.iter().find(|x| x.kind == SpanKind::Barre && (x.b0, x.t0) == (p.bar, c.t))) {
            let frets = tab_frets(&c.ev.notes, open);
            let low = frets.iter().map(|f| f.2).filter(|f| *f > 0).min();
            let from = c.heads.iter().filter(|h| frets.iter().any(|f| f.0 == h.n && Some(f.2) == low)).map(|h| h.pos).min().unwrap_or(c.heads[0].pos);
            let (a, b) = (d.y(c.heads.last().unwrap().pos) - 0.6 * sp, d.y(from) + 0.6 * sp);
            d.upright(p.x - c.hands[2] * sp, a, b, false, Some(Elem::Span { id: x.id }));
        }
        // The same finger moves on along its string.
        for (n, note) in c.ev.notes.iter().enumerate().filter(|n| n.1.guide > 0) {
            let string = |c: &Ch, n: usize| tab_frets(&c.ev.notes, open).iter().find(|f| f.0 == n).map(|f| f.1);
            let Some(q) = ps[i + 1..].iter().find(|q| q.c.v == c.v && !q.c.ev.is_rest()) else { continue };
            let Some(to) = (0..q.c.ev.notes.len()).find(|&m| string(q.c, m) == string(c, n) && string(c, n).is_some()) else { continue };
            let head = |p: &P, n: usize| p.c.heads.iter().find(|h| h.n == n).map(|h| (p.x + h.x * sp, d.y(h.pos)));
            let (Some(a), Some(b)) = (head(p, n), head(q, to)) else { continue };
            let far = if q.c.hands[0] > 0.0 { q.c.hands[0] + 0.55 } else { q.c.left + 0.2 };
            let end = [b.0 - far * sp, b.1];
            let start = [a.0 + p.w + 0.25 * sp + if c.ev.dur.dots > 0 { 0.8 * sp } else { 0.0 }, a.1];
            let e = Some(Elem::Note { staff: ix, bar: p.bar, voice: c.v, ev: c.ev.id, n });
            if note.guide > 1 || end[0] - start[0] < 0.8 * sp {
                let k = (start[1] - end[1]).signum() * 0.12 * sp;
                d.line([end[0] - 0.8 * sp, end[1] + k], [end[0], end[1] - k], 0.16, e);
            } else {
                // Never flat, so that it can't be taken for a line of the staff.
                let slope = (end[1] - start[1]).signum() * 0.35 * sp;
                let k = if start[1] == end[1] { 0.0 } else { slope };
                d.line([start[0], start[1] + k], [end[0], end[1] - k], 0.12, e);
            }
        }
    }
    d.ink = Ink::Ink;
}

/// What stands over or under the staff.
pub(super) fn over(d: &mut D, ix: usize, ps: &[P], open: &[u8]) {
    let sp = d.sp;
    let tab = d.st.kind == StaffKind::Tab;
    let f = letter(d);
    for v in 0..4 {
        let line: Vec<&P> = ps.iter().filter(|p| p.c.v == v && !p.c.ev.is_rest()).collect();
        if line.is_empty() {
            continue;
        }
        // Layers: left hand (tablature only), right hand, strings.
        for layer in 0..3 {
            let of = |p: &P| -> Vec<(u8, usize)> {
                let notes = &p.c.ev.notes;
                let frets = tab_frets(notes, open);
                let mut list: Vec<(u8, usize)> = match layer {
                    0 if tab => notes.iter().enumerate().filter_map(|(i, n)| Some((n.lh?, i))).collect(),
                    1 if tab || p.c.hands[1] == 0.0 => notes.iter().enumerate().filter_map(|(i, n)| Some((n.rh?, i))).collect(),
                    2 if !tab => notes.iter().enumerate().filter(|n| n.1.circled && n.1.lh != Some(0)).filter_map(|(i, _)| frets.iter().find(|f| f.0 == i).map(|f| (if f.2 == 0 { OPEN } else { f.1 + 1 }, i))).collect(),
                    _ => vec![],
                };
                // The highest string on top.
                let string = |i: usize| frets.iter().find(|f| f.0 == i).map_or(9, |f| f.1);
                list.sort_by_key(|x| string(x.1));
                if layer < 2 {
                    list.dedup_by_key(|x| x.0);
                }
                list
            };
            let mut i = 0;
            let mut items: Vec<(usize, usize, Vec<(u8, usize)>)> = vec![];
            while i < line.len() {
                let list = of(line[i]);
                let mut z = i;
                if let [(x, _)] = list[..] {
                    while layer > 0 && x != OPEN && z + 1 < line.len() && matches!(of(line[z + 1])[..], [(y, _)] if y == x) {
                        z += 1;
                    }
                    // Twice the same finger is written twice.
                    if layer == 1 && z < i + 2 {
                        z = i;
                    }
                }
                if !list.is_empty() {
                    items.push((i, z, list));
                }
                i = z + 1;
            }
            // What belongs to one bar stands on one height.
            let mut from = 0;
            while from < items.len() {
                let bar = line[items[from].0].bar;
                let to = (from..items.len()).find(|&k| line[items[k].0].bar != bar).unwrap_or(items.len());
                let group = &items[from..to];
                from = to;
                let up = tab || !line[group[0].0].c.multi || line[group[0].0].c.high();
                let right = |z: usize| line[z].x + line[z].w + 0.3 * sp;
                let wide: Vec<(f32, f32)> = group.iter().map(|g| (line[g.0].mid() - 0.75 * sp, if g.1 > g.0 { right(g.1) } else { line[g.0].mid() + 0.75 * sp })).collect();
                let ys = d.row(&wide, up, 0.4, 0.7);
                for (g, y) in group.iter().zip(ys) {
                    let p = line[g.0];
                    d.ink = p.c.ev.color.map_or(Ink::Ink, Ink::Rgb);
                    let step = 1.6 * sp;
                    let mut end = p.mid() + 0.9 * sp;
                    let mut mid = y;
                    let mut part = None;
                    for (k, (x, n)) in g.2.iter().enumerate() {
                        let k = if up { g.2.len() - 1 - k } else { k } as f32 * step;
                        let what = [What::Lh(*n as u8), What::Rh(*n as u8), What::Str(*n as u8)][layer];
                        let (e, by) = (p.part(ix, what), d.by(&p.c.ev.moved, &what.key()));
                        let (cx, cy) = (p.mid() + by[0], if up { y - 0.75 * sp - k } else { y + 0.75 * sp + k } + by[1]);
                        match (layer, *x) {
                            (0, x) | (2, x @ OPEN) => {
                                let t = LH[if x == OPEN { 0 } else { x.min(5) as usize }];
                                let b = text_font("PT Sans", true, false);
                                d.text(b, t, LH_SIZE * sp, cx - text_width(b, t, LH_SIZE * sp) / 2.0, cy + 0.52 * sp, e);
                            }
                            (1, x) => {
                                let t = RH[x.min(4) as usize];
                                d.text(f, t, RH_SIZE * sp, cx - text_width(f, t, RH_SIZE * sp) / 2.0, cy + 0.42 * sp, e);
                            }
                            (_, x) => {
                                d.circle(x, cx, cy, e);
                            }
                        }
                        (end, mid, part) = (cx + 0.95 * sp, cy, e);
                    }
                    if g.1 > g.0 {
                        let b = right(g.1);
                        if layer == 1 {
                            d.line([end, mid], [b, mid], 0.12, part);
                        } else if let Some(e) = part {
                            d.dashes(end, b, mid, if up { 0.7 } else { -0.7 }, e);
                        }
                    }
                }
            }
        }
    }
    d.ink = Ink::Ink;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::blank;
    use crate::engrave::{layout, View};

    fn score() -> Score {
        let mut s = blank("Fingers", "", &["guitar"], 5, TimeSig::new(4, 4), 0, 90.0);
        let n = |midi: i32, string: u8, f: &dyn Fn(&mut Note)| {
            let mut n = Note::new(Pitch::from_midi(midi, 0));
            n.string = Some(string);
            f(&mut n);
            n
        };
        let q = |notes: Vec<Note>| Event::new(Dur::new(2, 0), notes);
        let one = |midi, string, lh, rh| q(vec![n(midi, string, &|n| (n.lh, n.rh) = (lh, rh))]);
        let bars = [
            vec![one(60, 1, Some(1), Some(1)), one(62, 1, Some(3), Some(2)), one(64, 0, Some(0), Some(3)), one(48, 4, Some(3), Some(0))],
            vec![q(vec![n(60, 1, &|n| (n.lh, n.guide) = (Some(1), 1))]), q(vec![n(64, 1, &|n| (n.lh, n.guide) = (Some(1), 2))]), one(65, 1, Some(1), None), one(67, 1, None, None)],
            vec![
                q(vec![n(41, 5, &|n| (n.lh, n.rh) = (Some(1), Some(0))), n(48, 4, &|n| (n.lh, n.rh) = (Some(3), Some(0))), n(57, 2, &|n| (n.lh, n.rh) = (Some(2), Some(1))), n(60, 1, &|n| (n.lh, n.rh) = (Some(1), Some(2))), n(65, 0, &|n| (n.lh, n.rh) = (Some(1), Some(3)))]),
                q(vec![n(61, 1, &|n| (n.lh, n.circled) = (Some(2), true)), n(57, 2, &|n| (n.lh, n.circled) = (Some(2), true)), n(52, 3, &|n| (n.lh, n.circled) = (Some(2), true))]),
                q(vec![n(64, 0, &|n| n.circled = true)]),
                q(vec![n(59, 1, &|n| n.lh = Some(0))]),
            ],
            (0..4).map(|i| q(vec![n(57 + i, 3, &|n| (n.circled, n.rh) = (true, Some(0)))])).collect(),
            vec![one(67, 0, Some(1), None), one(69, 0, Some(3), None), one(66, 0, Some(1), None), one(67, 0, Some(2), None)],
        ];
        for (b, evs) in bars.into_iter().enumerate() {
            let mut evs = evs;
            evs.iter_mut().for_each(|e| e.notes.sort_by_key(|n| n.pitch.midi()));
            s.cell_mut(0, b).voices[0] = evs;
        }
        let staff = s.staves[0].id;
        for (b, t1, text) in [(2, 0, "CI"), (4, 2 * Q, "½CIII"), (1, 0, "I")] {
            s.spans.push(Span { id: new_id(), kind: SpanKind::Barre, staff, b0: b, t0: 0, b1: b, t1, voice: 0, text: text.into(), side: 0, dx: 0.0, dy: 0.0, bend: Bend::default() });
        }
        s
    }
    #[test]
    fn fingerings_are_drawn_and_keep_clear_of_the_notes() {
        for (i, view) in [FretView::Both, FretView::Tab, FretView::Notation].into_iter().enumerate() {
            let mut s = score();
            let p = s.players[0].id;
            s.set_fret_view(p, view);
            crate::edit::check_sums(&s).unwrap();
            let l = layout(&s, &View::full(&s));
            let items: Vec<_> = l.pages.iter().flat_map(|p| &p.items).collect();
            let of = |f: &dyn Fn(What) -> bool| items.iter().filter(|i| matches!(i.elem, Some(Elem::Extra { what, .. }) if f(what))).collect::<Vec<_>>();
            assert!(!of(&|w| matches!(w, What::Rh(_))).is_empty(), "{view:?}");
            let numbers = of(&|w| matches!(w, What::Lh(_)));
            assert!(numbers.len() >= 10, "{view:?}");
            let heads: Vec<_> = items.iter().filter(|i| matches!(i.elem, Some(Elem::Note { .. })) && matches!(i.shape, Shape::Glyph { c: '\u{E0A4}', .. })).collect();
            for (a, b) in numbers.iter().flat_map(|a| heads.iter().map(move |b| (a, b))) {
                assert!(a.bb[2] <= b.bb[0] + 0.05 || b.bb[2] <= a.bb[0] + 0.05 || a.bb[3] <= b.bb[1] + 0.05 || b.bb[3] <= a.bb[1] + 0.05, "{view:?}: a number lies on a notehead");
            }
            if let Some(d) = std::env::var_os("VILLAWOLF_DEMO") {
                std::fs::write(std::path::Path::new(&d).join(format!("fingers{i}.vwolf")), crate::files::to_text(&s)).unwrap();
            }
        }
    }
    #[test]
    fn fingerings_survive_musicxml() {
        let s = score();
        let (b, said) = crate::musicxml::import(crate::musicxml::export(&s).0.as_bytes()).unwrap();
        assert!(said.is_empty(), "{said:?}");
        for i in 0..s.bars.len() {
            let list = |s: &Score| s.cell(0, i).voices[0].iter().map(|e| e.notes.iter().map(|n| (n.pitch.midi(), n.lh, n.rh, n.circled, n.guide)).collect::<Vec<_>>()).collect::<Vec<_>>();
            assert_eq!(list(&b), list(&s), "bar {i}");
        }
        let spans = |s: &Score| {
            let mut v: Vec<_> = s.spans.iter().filter(|x| x.kind == SpanKind::Barre).map(|x| (x.b0, x.t0, x.b1, x.t1, x.text.clone())).collect();
            v.sort();
            v
        };
        assert_eq!(spans(&b), spans(&s));
    }
    #[test]
    fn numbers_keep_their_distance() {
        let mut y = [0.0, 0.5, 1.0];
        spread(&mut y, 1.0);
        assert!(y[1] - y[0] > 0.98 && y[2] - y[1] > 0.98 && (y[1] - 0.5).abs() < 0.01);
    }
}
