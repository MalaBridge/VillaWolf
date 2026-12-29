//! Draws what a player does to the strings: on tablature, on the notation staff, or on the one of
//! the two that is in view. Part of `staffdraw.rs`, called once the notes have their places.

use super::*;

/// One sounding string of a chord.
struct Spot {
    string: u8,
    n: usize,
    /// Left and right edge of the number or the notehead, and its height.
    a: f32,
    b: f32,
    y: f32,
}

/// The amount of a bend in words: whole tones, as guitarists count.
pub fn bend_label(half_steps: f32) -> String {
    let q = (half_steps.abs() * 2.0).round() as i32;
    let part = ["", "¼", "½", "¾"][(q % 4) as usize];
    match q / 4 {
        0 if q == 0 => "0".into(),
        0 => part.into(),
        1 if part.is_empty() => "full".into(),
        n => format!("{n}{part}"),
    }
}

/// What a string shows on tablature.
pub fn fret_text(note: &Note, fret: i32, tied: bool) -> String {
    let t = match (note.head, note.harm.kind) {
        (Head::Cross, _) => "x".to_string(),
        (Head::Diamond, _) | (_, HarmKind::Natural) => format!("<{fret}>"),
        (_, HarmKind::Artificial | HarmKind::Tapped) => format!("{fret}<{}>", fret + note.harm.node.round() as i32),
        _ if tied => return format!("({fret})"),
        _ => fret.to_string(),
    };
    if note.paren { format!("({t})") } else { t }
}

fn harm_label(k: HarmKind) -> Option<&'static str> {
    Some(match k {
        HarmKind::No => return None,
        HarmKind::Natural => "N.H.",
        HarmKind::Artificial => "A.H.",
        HarmKind::Pinch => "P.H.",
        HarmKind::Tapped => "T.H.",
        HarmKind::Semi => "S.H.",
        HarmKind::Feedback => "fdbk.",
    })
}

impl D<'_> {
    fn arc(&mut self, a: [f32; 2], b: [f32; 2], up: bool, dotted: bool, e: Option<Elem>) {
        let sp = self.sp;
        let len = (b[0] - a[0]) / sp;
        if len < 0.3 {
            return;
        }
        let h = (0.35 + len * 0.07).clamp(0.4, 1.4) * 1.33 * sp * if up { -1.0 } else { 1.0 };
        let q = (b[0] - a[0]) * 0.24;
        let c = [a, [a[0] + q, a[1] + h], [b[0] - q, b[1] + h], b];
        if !dotted {
            self.push(Shape::Curve(c, self.s.style.slur_w * 0.8 * sp), e, true);
            return;
        }
        let n = ((len / 0.62).round() as usize).max(2);
        for i in 0..n {
            let t = |k: f32| bezier(&c, ((i as f32 + k) / (n as f32 - 0.45)).min(1.0));
            self.line(t(0.0), t(0.55), 0.13, e);
        }
    }
    fn tip(&mut self, x: f32, y: f32, up: bool, e: Option<Elem>) {
        let (sp, s) = (self.sp, if up { 1.0 } else { -1.0 });
        self.push(Shape::Poly(vec![[x, y], [x + 0.32 * sp, y + 0.8 * s * sp], [x - 0.32 * sp, y + 0.8 * s * sp]]), e, true);
    }
    fn small(&mut self, t: &str, x: f32, y: f32, e: Option<Elem>) {
        let (f, size) = (text_font("PT Sans", false, false), 1.5 * self.sp);
        self.text(f, t, size, x - text_width(f, t, size) / 2.0, y, e);
    }
    /// A curve of the string from the number or note outwards. `tied`: it goes on from the note before.
    /// `pull`: how far its beginning and its end were pulled by hand.
    fn bend(&mut self, c: &Curve, s: &Spot, limit: f32, top: f32, tied: bool, pull: [[f32; 2]; 2], e: Option<Elem>) {
        let sp = self.sp;
        // It can be made small, but not turned inside out.
        let top = (top.min(s.y - 1.4 * sp) + pull[1][1]).min(s.y - 1.1 * sp);
        let peak = c.peak();
        let height = |v: f32| if v.abs() < 0.05 { s.y } else if v < peak - 0.05 { top + 1.0 * sp } else { top };
        let x0 = s.b + 0.15 * sp + pull[0][0];
        // How far along the last thing is that shows, so that it follows the mouse exactly.
        let last = c.0.windows(2).filter(|w| w[0].1.max(w[1].1).abs() >= 0.05).map(|w| w[1].0).fold(0.0, f32::max);
        let last = if last > 0.1 { last } else { 1.0 };
        let wide = ((limit - s.b - 0.65 * sp).clamp(1.4 * sp, 7.0 * sp) + (pull[1][0] - pull[0][0]) / last).max(0.9 * sp);
        let first = c.0[0];
        let mut at = [x0, height(first.1) + if first.1.abs() < 0.05 { pull[0][1] } else { 0.0 }];
        if first.1.abs() >= 0.05 && !tied {
            let x = (s.a + s.b) / 2.0 + pull[0][0];
            self.line([x, s.y - 0.55 * sp], [x, top + 0.5 * sp], 0.13, e);
            self.tip(x, top - 0.3 * sp, true, e);
            self.small(&bend_label(first.1), x, top - 0.6 * sp, e);
            at = [x + 0.3 * sp, top];
        }
        for w in c.0.windows(2) {
            let (p, q) = (w[0], w[1]);
            let to = [(x0 + wide * q.0).max(at[0] + if p.1 == q.1 { 0.0 } else { 0.9 * sp }), height(q.1)];
            if (p.1 - q.1).abs() < 0.05 {
                if p.1.abs() >= 0.05 && to[0] - at[0] > 0.5 * sp {
                    self.dashes(at[0], to[0], at[1], 0.0, e.expect("bends belong to notes"));
                }
                at[0] = to[0];
                continue;
            }
            let up = q.1 > p.1;
            let end = to[1] + if up { 0.4 } else if q.1.abs() < 0.05 { -1.1 } else { -0.4 } * sp;
            self.push(Shape::Curve([at, [to[0], at[1]], [to[0], at[1] + (end - at[1]) * 0.3], [to[0], end]], 0.13 * sp), e, true);
            self.tip(to[0], end + if up { -0.7 } else { 0.7 } * sp, up, e);
            if q.1.abs() >= 0.05 {
                self.small(&bend_label(q.1), to[0], to[1] - 0.6 * sp, e);
            }
            at = [to[0] + 0.1 * sp, to[1]];
        }
    }
    /// The circle with a string number, centred on a point.
    pub(super) fn circle(&mut self, n: u8, x: f32, y: f32, e: Option<Elem>) -> [f32; 4] {
        let g = char::from_u32(0xE833 + n.min(9) as u32).unwrap();
        let (bb, k) = (glyph(Font::Music, g).bb, 0.75);
        self.g(g, x - (bb[0] + bb[2]) * 2.0 * self.sp * k, y - (bb[1] + bb[3]) * 2.0 * self.sp * k, k, e)
    }
}

/// Everything that belongs to single notes. `linked` tablature stands next to its notation staff;
/// `alone` is a staff whose partner isn't in view, so it has to say everything.
pub(super) fn notes(d: &mut D, ix: usize, ps: &[P], linked: bool, alone: bool, bars: &[&SysBar]) {
    let sp = d.sp;
    let end = bars.last().map_or(0.0, |b| b.x1) - 0.3 * sp;
    let tab = d.st.kind == StaffKind::Tab;
    let open = d.s.tab_of(ix).map(|t| d.s.staves[t].open()).unwrap_or_default();
    // What belongs to playing is said on the tablature, what belongs to reading on the notation.
    let (hands, reads) = (tab || alone, !linked);
    let spots = |d: &D, p: &P| -> Vec<Spot> {
        if p.c.ev.is_rest() {
            return vec![];
        }
        let mut list = tab_frets(&p.c.ev.notes, &open);
        if open.is_empty() {
            list = (0..p.c.ev.notes.len()).map(|i| (i, i as u8, 0)).collect();
        }
        list.into_iter()
            .filter_map(|(n, string, fret)| {
                if tab {
                    let w = text_width(text_font("PT Sans", true, false), &fret_text(&p.c.ev.notes[n], fret, false), 1.75 * sp);
                    return Some(Spot { string, n, a: p.x + 0.6 * sp - w / 2.0, b: p.x + 0.6 * sp + w / 2.0, y: string as f32 * sp * d.gap });
                }
                let h = p.c.heads.iter().find(|h| h.n == n && h.head != Some(crate::engrave::TOUCH))?;
                Some(Spot { string, n, a: p.x + h.x * sp, b: p.x + h.x * sp + p.w, y: d.y(h.pos) })
            })
            .collect()
    };
    let all: Vec<Vec<Spot>> = ps.iter().map(|p| spots(d, p)).collect();
    let next: Vec<Option<usize>> = (0..ps.len()).map(|i| (i + 1..ps.len()).find(|&j| ps[j].c.v == ps[i].c.v)).collect();
    let prev: Vec<Option<usize>> = (0..ps.len()).map(|i| (0..i).rev().find(|&j| ps[j].c.v == ps[i].c.v)).collect();
    let el = |p: &P, n: usize| Some(Elem::Note { staff: ix, bar: p.bar, voice: p.c.v, ev: p.c.ev.id, n });
    let limit = |i: usize| next[i].map_or(end, |j| ps[j].x - ps[j].c.left * sp);
    // The same, but not beyond the barline.
    let inside = |i: usize| limit(i).min(bars.iter().find(|b| b.bar == ps[i].bar).map_or(end, |b| b.x1 - 0.2 * sp));

    let mut letters = vec![];
    for (i, p) in ps.iter().enumerate() {
        let ev = p.c.ev;
        d.ink = ev.color.map_or(Ink::Ink, Ink::Rgb);
        let up = tab || if p.c.multi { p.c.high() } else { !p.c.up };
        let from = |j: usize, string: u8, f: &dyn Fn(&Note) -> bool| all[j].iter().any(|s| s.string == string && f(&ps[j].c.ev.notes[s.n]));
        let mut slurred = false;
        // The note where the slur over this one begins.
        let slur_of = |i: usize, s: &Spot| {
            let (mut k, mut n) = (i, s.n);
            while let Some(j) = prev[k].filter(|&j| from(j, s.string, &|n| n.hopo)) {
                let Some(x) = all[j].iter().find(|x| x.string == s.string) else { break };
                (k, n) = (j, x.n);
            }
            ps[k].part(ix, What::Hopo { n: n as u8, tab })
        };
        for s in &all[i] {
            let note = &ev.notes[s.n];
            let to = next[i].and_then(|j| all[j].iter().find(|x| x.string == s.string).map(|x| (j, x)));
            // Hammer-ons and pull-offs: one slur over as many notes as the left hand plays by itself.
            // Dotted next to the notes, so that a plain slur keeps meaning a phrase.
            let by = |d: &D, what: What| (d.by(&ev.moved, &what.key()), d.by(&ev.moved, &format!("{}a", what.key())), d.by(&ev.moved, &format!("{}b", what.key())));
            let begins = note.hopo && !prev[i].is_some_and(|j| from(j, s.string, &|n| n.hopo));
            if let (true, Some((j, x))) = (note.hopo && tab && d.s.style.hp_letters, to) {
                letters.push(((s.b + x.a) / 2.0, if ps[j].c.ev.notes[x.n].pitch.midi() > note.pitch.midi() { "H" } else { "P" }, slur_of(i, s)));
            }
            let side = if up { -0.75 } else { 0.75 } * sp;
            if begins && (tab || !slurred) {
                let (mut k, mut last) = (i, None);
                while let Some(j) = next[k].filter(|_| from(k, s.string, &|n| n.hopo)) {
                    let Some(x) = all[j].iter().find(|x| x.string == s.string) else { break };
                    (k, last) = (j, Some([(x.a + x.b) / 2.0, x.y]));
                }
                let z = last.unwrap_or([end, s.y]);
                let what = What::Hopo { n: s.n as u8, tab };
                let (all, u, v) = by(d, what);
                d.arc([(s.a + s.b) / 2.0 + all[0] + u[0], s.y + side + all[1] + u[1]], [z[0] + all[0] + v[0], z[1] + side + all[1] + v[1]], up, !tab, p.part(ix, what));
                slurred = true;
            }
            // Slides.
            // The line from one point to another, as far as it wasn't moved or pulled by hand.
            let draw = |d: &mut D, kind: u8, a: [f32; 2], b: [f32; 2]| {
                let what = What::Slide { n: s.n as u8, kind, tab };
                let (all, u, v) = by(d, what);
                let (a, b) = ([a[0] + all[0] + u[0], a[1] + all[1] + u[1]], [b[0] + all[0] + v[0], b[1] + all[1] + v[1]]);
                d.line(a, b, 0.13, p.part(ix, what));
                (a, b)
            };
            // The note it goes to may be on another string after all.
            let goal = to.or_else(|| next[i].and_then(|j| crate::strings::goal(&ev.notes, s.n, &ps[j].c.ev.notes).and_then(|n| all[j].iter().find(|x| x.n == n)).map(|x| (j, x))));
            if note.slide != Slide::No {
                let e = p.part(ix, What::Slide { n: s.n as u8, kind: 0, tab });
                let (b, y) = match (goal, next[i]) {
                    (Some((j, x)), _) => (x.a - if tab { 0.25 } else { ps[j].c.left + 0.15 } * sp, x.y),
                    (None, Some(j)) => ((ps[j].x - 0.5 * sp).min(s.b + 3.0 * sp), s.y),
                    (None, None) => (end, s.y),
                };
                let a = s.b + if tab { 0.25 } else if ev.dur.dots > 0 { 0.9 } else { 0.2 } * sp;
                if b > a + 0.3 * sp {
                    let slope = if tab {
                        let rises = goal.is_none_or(|(j, x)| ps[j].c.ev.notes[x.n].pitch.midi() > note.pitch.midi());
                        if rises { 0.35 } else { -0.35 }
                    } else if goal.is_some() && (y - s.y).abs() < 0.1 * sp {
                        0.3
                    } else {
                        0.0
                    } * sp;
                    let ([a, _], [b, _]) = draw(d, 0, [a, s.y + slope], [b, y - slope]);
                    // The word sets a slide that is heard apart from a silent shift of the finger.
                    if note.slide != Slide::Finger && b - a > 3.4 * sp && !slurred && !tab {
                        let f = text_font(d.font, false, true);
                        let m = (a + b) / 2.0 - text_width(f, "gliss.", 1.5 * sp) / 2.0;
                        let y = d.above(m, m + 3.0 * sp, 0.3, 0.6);
                        d.text(f, "gliss.", 1.5 * sp, m, y, e);
                    }
                }
            }
            if let (Slide::Legato | Slide::Finger, Some((_, x))) = (note.slide, goal) {
                if tab || !slurred {
                    let what = What::Slide { n: s.n as u8, kind: 0, tab };
                    let by = d.by(&ev.moved, &what.key());
                    d.arc([(s.a + s.b) / 2.0 + by[0], s.y + side + by[1]], [(x.a + x.b) / 2.0 + by[0], x.y + side + by[1]], up, false, p.part(ix, what));
                    slurred = true;
                }
            }
            let short = |d: &mut D, kind: u8, x: f32, rises: bool| {
                let k = if rises { 0.4 } else { -0.4 } * sp;
                draw(d, kind, [x, s.y + k], [x + 1.1 * sp, s.y - k]);
            };
            if note.slide_in != 0 {
                let acc = if tab { 0.0 } else { p.c.left * sp };
                short(d, 1, s.a - acc - 1.25 * sp, note.slide_in > 0);
            }
            if note.slide_out != 0 {
                short(d, 2, s.b + 0.15 * sp, note.slide_out > 0);
            }
            // Left to ring.
            if ev.art & art::LV != 0 && reads {
                let what = What::Art(art::LV.trailing_zeros() as u8);
                let by = d.by(&ev.moved, &what.key());
                let a = s.b + 0.12 * sp + by[0];
                let y = s.y + if up { -0.35 } else { 0.35 } * sp + by[1];
                d.arc([a, y], [a + 1.7 * sp, y], up, false, p.part(ix, what));
            }
        }
        // Bends reach one height, above whatever is there.
        let bent: Vec<&Spot> = all[i].iter().filter(|s| !ev.notes[s.n].bend.is_empty()).collect();
        if !bent.is_empty() {
            let right = limit(i);
            let top = if tab { -1.4 * sp } else { d.above(p.x, right.min(p.x + 7.0 * sp), 0.4, 0.9) };
            for s in bent {
                let note = &ev.notes[s.n];
                let tied = prev[i].is_some_and(|j| from(j, s.string, &|n| n.tie && n.pitch == note.pitch));
                let what = What::Bend { n: s.n as u8, tab };
                let [all, u, v] = ["", "a", "b"].map(|k| d.by(&ev.moved, &format!("{}{k}", what.key())));
                let at = Spot { a: s.a + all[0], b: s.b + all[0], y: s.y + all[1], ..*s };
                d.bend(&note.bend, &at, right + all[0], top + all[1], tied, [u, v], p.part(ix, what));
            }
        }
        d.ink = Ink::Ink;
    }

    // Over the slurs, once those are there.
    for (x, t, e) in letters {
        let y = d.above(x - 0.5 * sp, x + 0.5 * sp, 0.2, 0.8);
        d.small(t, x, y, e);
    }

    // Strum arrows: through the strings on tablature, above the notation.
    for (i, p) in ps.iter().enumerate().filter(|x| hands && x.1.c.ev.play.brush != 0 && !x.1.c.ev.is_rest()) {
        // `brush` 1 goes from the lowest string to the highest.
        let to_top = p.c.ev.play.brush > 0;
        let e = el(p, 0);
        let (x, y0, y1) = if tab {
            let x = all[i].iter().map(|s| s.a).fold(f32::MAX, f32::min) - 0.55 * sp;
            (x, all[i].iter().map(|s| s.y).fold(f32::MAX, f32::min) - 0.5 * sp, all[i].iter().map(|s| s.y).fold(0.0, f32::max) + 0.5 * sp)
        } else {
            let y = d.above(p.x, p.x + p.w, 0.5, 0.8);
            (p.mid(), y - 2.2 * sp, y)
        };
        d.line([x, y0 + 0.4 * sp], [x, y1 - 0.4 * sp], 0.13, e);
        d.tip(x, if to_top { y0 } else { y1 }, to_top, e);
    }

    // Knocks on the body, with the word where a group of them begins.
    if reads {
        for (i, p) in ps.iter().enumerate().filter(|x| x.1.c.ev.art & art::GOLPE != 0) {
            let e = p.part(ix, What::Art(art::GOLPE.trailing_zeros() as u8));
            let by = d.by(&p.c.ev.moved, &What::Art(art::GOLPE.trailing_zeros() as u8).key());
            let g = '\u{E0A9}';
            let w = gw(g) * sp;
            let y = d.above(p.mid() - w / 2.0, p.mid() + w / 2.0, 0.3, 0.8) - 0.5 * sp;
            d.g(g, p.mid() - w / 2.0 + by[0], y + by[1], 1.0, e);
            if !prev[i].is_some_and(|j| ps[j].c.ev.art & art::GOLPE != 0) {
                let set = d.s.style.plain_set(Kind::Technique);
                let tw = text_width(set.font, "golpe", set.size * sp);
                let y = d.above(p.x, p.x + tw, 0.3, 1.0);
                d.text(set.font, "golpe", set.size * sp, p.x + by[0], y + by[1], e);
            }
        }
    }

    if hands {
        // One letter for each note that is struck in another way.
        for p in ps {
            let y = &p.c.ev.play;
            let e = el(p, 0);
            let letter = match y.strike {
                Strike::No => None,
                Strike::Tap => Some("T"),
                Strike::Slap => Some("S"),
                Strike::Pop => Some("P"),
            };
            if let Some(t) = letter {
                let f = text_font("PT Sans", true, false);
                let w = text_width(f, t, 1.6 * sp);
                let m = if tab { p.x + 0.6 * sp } else { p.mid() };
                let q = d.above(m - w / 2.0, m + w / 2.0, 0.35, 0.8);
                d.text(f, t, 1.6 * sp, m - w / 2.0, q, e);
            }
            let sign = [(y.fade == 1, '\u{E843}'), (y.fade == -1, '\u{E844}'), (y.fade == 2, '\u{E845}'), (y.wah > 0, '\u{E83D}'), (y.wah < 0, '\u{E83F}')];
            for (_, g) in sign.into_iter().filter(|s| s.0) {
                let bb = glyph(Font::Music, g).bb.map(|v| v * 4.0 * sp);
                let q = d.above(p.x, p.x + bb[2] - bb[0], 0.4, 0.8);
                d.g(g, p.x - bb[0], q - bb[3], 1.0, e);
            }
            if y.scrape != 0 {
                let q = d.above(p.x, p.x + 3.0 * sp, 0.4, 0.8);
                let r = d.text(text_font("PT Sans", false, false), "P.S.", 1.5 * sp, p.x, q, e);
                d.line([r[2] + 0.4 * sp, if y.scrape > 0 { q } else { q - 1.1 * sp }], [r[2] + 1.8 * sp, if y.scrape > 0 { q - 1.1 * sp } else { q }], 0.13, e);
            }
        }
        // Wavy lines, thin for a narrow vibrato and heavy for a wide one.
        for (i, p) in ps.iter().enumerate() {
            let vib = p.c.ev.notes.iter().map(|n| n.vib).max().unwrap_or(0);
            if vib == 0 {
                continue;
            }
            let g = if vib > 1 { '\u{EAB3}' } else { '\u{EAB2}' };
            let bb = glyph(Font::Music, g).bb.map(|v| v * 4.0 * sp);
            let step = (glyph(Font::Music, g).adv * 4.0 * sp).max(0.3 * sp);
            let (a, b) = (p.x, (inside(i) - 0.3 * sp).max(p.x + 1.5 * sp));
            let y = d.above(a, b, 0.5, 0.8) - bb[3].max(0.0);
            let mut x = a;
            while x + step * 0.5 < b {
                d.g(g, x, y, 1.0, el(p, 0));
                x += step;
            }
        }
        whammy(d, ps, &next, &inside, &el);
    }

    // Kinds of harmonics and strumming, once for each group.
    let mut done: Vec<usize> = vec![];
    for i in 0..ps.len() {
        if done.contains(&i) || ps[i].c.ev.is_rest() {
            continue;
        }
        let kind = |j: usize| ps[j].c.ev.notes.iter().map(|n| n.harm.kind).find(|k| *k != HarmKind::No).unwrap_or(HarmKind::No);
        let group = |f: &dyn Fn(usize) -> bool| {
            let mut v = vec![i];
            while let Some(j) = next[*v.last().unwrap()].filter(|&j| !ps[j].c.ev.is_rest() && f(j)) {
                v.push(j);
            }
            v
        };
        let k = kind(i);
        if k != HarmKind::No {
            let g = group(&|j| kind(j) == k);
            let word = match k {
                _ if hands && tab => harm_label(k),
                HarmKind::Artificial if reads => Some("art. harm."),
                HarmKind::Natural => None,
                _ if alone => harm_label(k),
                _ => None,
            };
            if let Some(w) = word {
                label(d, w, ps[g[0]].x, limit(*g.last().unwrap()) - 0.4 * sp, g.len() > 1, el(&ps[i], 0));
            }
            done.extend(g);
        }
        if ps[i].c.ev.play.rasg && hands && !prev[i].is_some_and(|j| ps[j].c.ev.play.rasg) {
            let g = group(&|j| ps[j].c.ev.play.rasg);
            label(d, "rasg.", ps[i].x, limit(*g.last().unwrap()) - 0.4 * sp, g.len() > 1, el(&ps[i], 0));
        }
    }
    // A natural harmonic is written where it sounds, so without tablature the player has to be
    // told the fret and the string.
    if !tab && alone && !d.s.style.harm_touch {
        for (i, p) in ps.iter().enumerate() {
            for s in all[i].iter().filter(|s| p.c.ev.notes[s.n].harm.kind == HarmKind::Natural) {
                let h = p.c.ev.notes[s.n].harm;
                let e = el(p, s.n);
                if !open.is_empty() && h.node.round() != 12.0 {
                    let y = d.above(p.mid() - 0.8 * sp, p.mid() + 0.8 * sp, 0.3, 0.7) - 0.8 * sp;
                    d.circle(s.string + 1, p.mid(), y, e);
                }
                let t = crate::tunings::roman(h.node.round() as u8);
                let f = text_font(d.font, false, false);
                let w = text_width(f, &t, 1.6 * sp);
                let y = d.above(p.mid() - w / 2.0, p.mid() + w / 2.0, 0.35, 0.8);
                d.text(f, &t, 1.6 * sp, p.mid() - w / 2.0, y, e);
            }
        }
    }
}

/// A word above the staff, with a dashed line as far as it holds.
fn label(d: &mut D, t: &str, a: f32, b: f32, line: bool, e: Option<Elem>) {
    let sp = d.sp;
    let set = d.s.style.plain_set(Kind::Guitar);
    let w = text_width(set.font, t, set.size * sp);
    let y = d.above(a, if line { b.max(a + w) } else { a + w }, 0.5, 0.9);
    let r = d.text(set.font, t, set.size * sp, a, y, e);
    if line && b > r[2] + 0.8 * sp {
        d.dashes(r[2] + 0.4 * sp, b, y - 0.5 * sp, 1.0, e.expect("words belong to something"));
    }
}

/// The whammy bar as a line that goes down and up with it.
fn whammy(d: &mut D, ps: &[P], next: &[Option<usize>], limit: &dyn Fn(usize) -> f32, el: &dyn Fn(&P, usize) -> Option<Elem>) {
    let sp = d.sp;
    let mut done = vec![false; ps.len()];
    for i in 0..ps.len() {
        if done[i] || ps[i].c.ev.play.whammy.is_empty() {
            continue;
        }
        // Neighbours share one height.
        let mut run = vec![i];
        while let Some(j) = next[*run.last().unwrap()].filter(|&j| !ps[j].c.ev.play.whammy.is_empty()) {
            run.push(j);
        }
        let points = run.iter().flat_map(|&j| ps[j].c.ev.play.whammy.0.iter());
        let (hi, lo) = points.fold((0.0f32, 0.0f32), |a, q| (a.0.max(q.1), a.1.min(q.1)));
        let k = (2.4 / (hi - lo).max(0.5)).min(0.5) * sp;
        let right = |j: usize| (limit(j) - 0.4 * sp).max(ps[j].x + 2.0 * sp);
        // Room for the numbers on both sides.
        let floor = d.above(ps[i].x, right(*run.last().unwrap()), 0.4, 0.8) - if lo < 0.0 { 1.3 } else { 0.0 } * sp;
        let y = |v: f32| floor - (v - lo) * k;
        for j in run {
            done[j] = true;
            let p = &ps[j];
            let (c, e) = (&p.c.ev.play.whammy, el(p, 0));
            let (a, b) = (p.x, right(j));
            let x = |t: f32| a + (b - a) * t;
            let mut line: Vec<[f32; 2]> = c.0.iter().map(|q| [x(q.0), y(q.1)]).collect();
            line.push([b, line.last().unwrap()[1]]);
            for w in line.windows(2).filter(|w| w[0] != w[1]) {
                d.line(w[0], w[1], 0.13, e);
            }
            for (n, q) in c.0.iter().enumerate() {
                // Where the line turns or comes to rest away from the note.
                if q.1.abs() < 0.05 || n > 0 && (c.0[n - 1].1 - q.1).abs() < 0.05 {
                    continue;
                }
                let t = format!("{}{}", if q.1 < 0.0 { "−" } else { "" }, bend_label(q.1).replace("full", "1"));
                d.small(&t, x(q.0), if q.1 < 0.0 { y(q.1) + 1.25 * sp } else { y(q.1) - 0.3 * sp }, e);
            }
        }
        let f = text_font("PT Sans", false, true);
        let (a, e) = (ps[i].x, el(&ps[i], 0));
        let q = d.above(a, a + 3.0 * sp, 0.3, 0.8);
        d.text(f, "w/bar", 1.4 * sp, a, q, e);
    }
}
fn bezier(p: &[[f32; 2]; 4], t: f32) -> [f32; 2] {
    let u = 1.0 - t;
    [0, 1].map(|k| u * u * u * p[0][k] + 3.0 * u * u * t * p[1][k] + 3.0 * u * t * t * p[2][k] + t * t * t * p[3][k])
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::edit::blank;
    use crate::engrave::{layout, View};

    /// One of everything, four quarters to the bar.
    pub fn study(key: &str) -> Score {
        let mut s = blank("Study", "", &[key], 9, TimeSig::new(4, 4), 0, 90.0);
        let open = s.staves[1].open();
        let q = |list: &[(u8, u8)], f: &dyn Fn(&mut Event)| {
            let mut e = Event::new(Dur::new(2, 0), list.iter().map(|&(st, fr)| Note { string: Some(st), ..Note::new(Pitch::from_midi((open[st as usize] + fr) as i32, 0)) }).collect());
            f(&mut e);
            e
        };
        let n = |f: fn(&mut Note)| move |e: &mut Event| e.notes.iter_mut().for_each(f);
        let c = |p: &[(f32, f32)]| Curve(p.to_vec());
        let bars = vec![
            vec![q(&[(1, 5)], &n(|n| n.bend = Curve::up(2.0))), q(&[(2, 7)], &|e| e.notes[0].bend = c(&[(0.0, 0.0), (0.3, 1.0), (0.6, 1.0), (0.9, 0.0)])), q(&[(1, 7)], &|e| e.notes[0].bend = c(&[(0.0, 2.0), (0.4, 2.0), (0.8, 0.0)])), q(&[(0, 5)], &|e| e.notes[0].bend = c(&[(0.0, 0.0), (0.5, 0.5)]))],
            vec![q(&[(2, 5)], &n(|n| n.hopo = true)), q(&[(2, 7)], &n(|n| n.hopo = true)), q(&[(2, 5)], &|_| ()), q(&[(3, 7)], &n(|n| n.vib = 1))],
            vec![q(&[(1, 5)], &n(|n| n.slide = Slide::Shift)), q(&[(1, 8)], &n(|n| n.slide = Slide::Legato)), q(&[(1, 5)], &n(|n| n.slide_out = -1)), q(&[(1, 10)], &n(|n| (n.slide_in, n.vib) = (1, 2)))],
            vec![q(&[(3, 12)], &n(|n| n.harm = Harm { kind: HarmKind::Natural, node: 12.0 })), q(&[(3, 7)], &n(|n| n.harm = Harm { kind: HarmKind::Natural, node: 7.0 })), q(&[(2, 2)], &n(|n| n.harm = Harm { kind: HarmKind::Artificial, node: 12.0 })), q(&[(2, 2)], &n(|n| n.harm = Harm { kind: HarmKind::Artificial, node: 5.0 }))],
            vec![q(&[(3, 0)], &|e| e.play.whammy = c(&[(0.0, 0.0), (0.5, -4.0), (1.0, 0.0)])), q(&[(3, 0)], &|e| e.play.whammy = c(&[(0.0, 0.0), (1.0, -12.0)])), q(&[(2, 5)], &n(|n| n.harm = Harm { kind: HarmKind::Pinch, node: 12.0 })), q(&[(2, 5)], &|e| e.play.scrape = -1)],
            vec![q(&[(0, 12)], &|e| e.play.strike = Strike::Tap), q(&[(5, 3)], &|e| e.play.strike = Strike::Slap), q(&[(3, 5)], &|e| e.play.strike = Strike::Pop), q(&[(4, 0), (3, 2)], &n(|n| n.head = Head::Cross))],
            vec![q(&[(4, 3), (3, 2), (2, 0), (1, 1), (0, 0)], &|e| e.play.brush = 1), q(&[(4, 3), (3, 2), (2, 0), (1, 1), (0, 0)], &|e| e.play.brush = -1), q(&[(4, 3), (3, 2), (2, 0), (1, 1)], &|e| e.play.rasg = true), q(&[(4, 3), (3, 2), (2, 0), (1, 1)], &|e| e.play.rasg = true)],
            vec![q(&[(4, 0)], &|e| e.art = art::LV), q(&[(4, 0)], &|e| e.art = art::GOLPE), q(&[(4, 0)], &|e| e.art = art::DAMP), q(&[(2, 0)], &|e| e.art = art::SNAP)],
            vec![q(&[(3, 0)], &|e| e.play.fade = 1), q(&[(3, 2)], &|e| e.play.fade = -1), q(&[(3, 0)], &|e| e.play.fade = 2), q(&[(3, 0)], &n(|n| n.paren = true))],
        ];
        for (b, evs) in bars.into_iter().enumerate() {
            s.cell_mut(0, b).voices[0] = evs;
        }
        let staff = s.staves[0].id;
        for (kind, b, text) in [(SpanKind::PalmMute, 1, ""), (SpanKind::LetRing, 6, ""), (SpanKind::Words, 7, "sul pont.")] {
            s.spans.push(Span { id: new_id(), kind, staff, b0: b, t0: 0, b1: b, t1: 3 * Q, voice: 0, text: text.into(), side: 0, dx: 0.0, dy: 0.0, bend: Bend::default() });
        }
        s
    }
    /// What MusicXML can carry comes back from it.
    #[test]
    fn techniques_survive_musicxml() {
        let s = study("electric-guitar");
        let (b, said) = crate::musicxml::import(crate::musicxml::export(&s).0.as_bytes()).unwrap();
        assert!(said.is_empty(), "{said:?}");
        for i in 0..s.bars.len() {
            let list = |s: &Score| s.cell(0, i).voices[0].iter().map(|e| {
                let mut play = e.play.clone();
                // Of the bar, only how far it goes and whether it comes back.
                play.whammy = Curve(if play.whammy.is_empty() { vec![] } else { vec![(play.whammy.peak(), play.whammy.0.last().unwrap().1)] });
                (e.art, play, tab_frets(&e.notes, &s.staves[1].open()), e.notes.iter().map(|n| (n.pitch, n.head, n.hopo, n.slide, n.slide_in, n.slide_out, (n.harm, n.vib, n.paren), (n.bend.peak(), n.bend.0.last().map(|p| p.1), n.bend.0.first().map(|p| p.1)))).collect::<Vec<_>>())
            }).collect::<Vec<_>>();
            assert_eq!(format!("{:#?}", list(&b)), format!("{:#?}", list(&s)), "bar {i}");
        }
        assert!(b.spans.iter().any(|x| x.kind == SpanKind::Words && x.text == "sul pont."));
    }
    #[test]
    fn amounts_are_named_in_whole_tones() {
        let t: Vec<String> = [0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 4.0, -4.0].into_iter().map(bend_label).collect();
        assert_eq!(t, ["¼", "½", "¾", "full", "1¼", "1½", "2", "2"]);
    }
    #[test]
    fn everything_is_drawn_in_every_view() {
        for (i, view) in [FretView::Both, FretView::Tab, FretView::Notation].into_iter().enumerate() {
            let mut s = study("electric-guitar");
            let p = s.players[0].id;
            s.set_fret_view(p, view);
            crate::edit::check_sums(&s).unwrap();
            let l = layout(&s, &View::full(&s));
            assert!(l.pages.iter().all(|p| p.items.iter().all(|i| i.bb.iter().all(|v| v.is_finite()))));
            if let Some(d) = std::env::var_os("VILLAWOLF_DEMO") {
                std::fs::write(std::path::Path::new(&d).join(format!("study{i}.vwolf")), crate::files::to_text(&s)).unwrap();
            }
        }
    }
}
