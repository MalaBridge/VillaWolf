//! Checks across modules: whatever is done to a score, it must stay whole and come back from
//! disk unchanged.
use crate::app::*;
use crate::edit::*;
use crate::draw::{raster, Elem, Paint};
use crate::engrave::*;
use crate::model::*;
use crate::{commands, files, musicxml, perform, sample};
use std::sync::Arc;
use std::time::Instant;

/// Small repeatable random numbers.
struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n.max(1)
    }
}
fn own_folder() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let dir = std::env::temp_dir().join(format!("villawolf-tests-{}", std::process::id()));
        // An older run may have had the same number and left its recovery copies.
        let _ = std::fs::remove_dir_all(&dir);
        std::env::set_var("VILLAWOLF_DATA", dir);
    });
}
fn shot(name: &str, s: &Score, v: &View, pages: usize) -> Layout {
    let l = layout(s, v);
    std::fs::create_dir_all("shots").unwrap();
    for (i, p) in l.pages.iter().enumerate().take(pages) {
        std::fs::write(format!("shots/{name}-{}.png", i + 1), files::png(p, 110.0).unwrap()).unwrap();
    }
    l
}
/// A score that uses nearly everything at once.
pub fn busy() -> Score {
    let mut s = sample::sample();
    let v = s.staves.iter().position(|x| s.player(x.player).unwrap().family == "Voice").unwrap();
    sample::put_bars(&mut s, v, 4, 1, "r:h d4+f#4:q.~ d4+f#4:e");
    sample::put_bars(&mut s, v, 12, 0, "{5:4:s c5 d5 e5 f5 g5} a5:e. b5:s!> r:h");
    for st in 0..s.staves.len() {
        s.fix_ties(st);
    }
    let bits: Vec<u32> = art::ALL.iter().map(|a| a.0).collect();
    for (i, b) in bits.iter().enumerate() {
        let bar = i % 15;
        if let Some(e) = s.cell_mut(0, bar).voices[0].iter_mut().find(|e| !e.is_rest()) {
            e.art |= b;
        }
    }
    let e = &mut s.cell_mut(v, 1).voices[0][0];
    e.grace = vec![Grace { notes: vec![Note::new(Pitch::new(3, 1, 4))], dur: Dur::new(3, 0), slash: true }];
    e.finger = "3".into();
    e.lyrics.push(Lyric { text: "Lu".into(), hyphen: true, verse: 1, look: Default::default() });
    s.cell_mut(v, 1).voices[0][2].trem = 3;
    s.cell_mut(v, 4).voices[0].iter_mut().filter(|e| !e.is_rest()).for_each(|e| {
        (e.trem, e.arpeggio, e.arp_dir) = (6, true, -1);
        e.notes[0].paren = true;
    });
    s.cell_mut(v, 2).voices[0][1].stem = -1;
    s.cell_mut(v, 9).clefs.push(ClefChange { tick: 0, clef: Clef::Alto });
    s.cell_mut(v, 11).clefs.push(ClefChange { tick: 2 * Q, clef: Clef::Treble });
    s.cell_mut(0, 10).instr = Some(def("alto-sax").unwrap().instrument());
    s.bar_mut(8).repeat_start = true;
    s.bar_mut(11).repeat_end = 2;
    s.bar_mut(8).key = Some(2);
    s.bar_mut(0).jumps.push(Jump::Segno);
    s.bar_mut(13).jumps.push(Jump::DalSegnoFine);
    s.bar_mut(6).jumps.push(Jump::Fine);
    s.cell_mut(v, 3).marks.push(Mark { id: new_id(), tick: 0, kind: MarkKind::Frets(vec![-1, 0, 2, 2, 1, 0]), dx: 0.0, dy: 0.0, look: Default::default() });
    s.cell_mut(v, 3).marks.push(Mark { id: new_id(), tick: 0, kind: MarkKind::Text("Café & <co>".into(), TextStyle::Boxed), dx: 1.0, dy: -0.5, look: Default::default() });
    for (i, (k, _)) in SpanKind::ALL.iter().enumerate() {
        let st = s.staves[if i % 2 == 0 { v } else { 0 }].id;
        s.spans.push(Span { id: new_id(), kind: *k, staff: st, b0: 4 + i % 8, t0: 0, b1: 5 + i % 8, t1: 0, voice: 0, text: if *k == SpanKind::Volta { "1.".into() } else if *k == SpanKind::Words { "sul tasto".into() } else if *k == SpanKind::Change { "|flaut.".into() } else if *k == SpanKind::Barre { "CIII".into() } else { String::new() }, side: 0, dx: 0.0, dy: 0.0, bend: Bend::default() });
    }
    s.setup.breaks.insert(5, Break::System);
    check_sums(&s).unwrap();
    s
}

#[test]
fn pictures_of_the_sample() {
    let s = sample::sample();
    check_sums(&s).unwrap();
    shot("sample", &s, &View::full(&s), 2);
    shot("busy", &busy(), &View::full(&s), 3);
}
#[test]
fn drawing_works_at_every_zoom() {
    let s = busy();
    let l = layout(&s, &View::full(&s));
    let none = |_: &Elem| None;
    parallel(3, |w| {
        let mut r = Rng(77 + w as u64);
        for i in 0..150 {
            let p = &l.pages[i % l.pages.len()];
            let z = 0.8 + r.below(3000) as f32 / 150.0;
            let (ox, oy) = (r.below((p.w * z) as usize + 1) as f32 - 40.0, r.below((p.h * z) as usize + 1) as f32 - 40.0);
            raster(&p.items, z, ox + 0.37 * w as f32, oy, 256, 256, &Paint { ink: [0; 3], paper: Some([255; 3]), mark: &none });
        }
    });
}
#[test]
fn every_template_fits_its_paper() {
    for t in sample::TEMPLATES {
        let s = blank(t.name, "Test", t.players, 40, TimeSig::new(4, 4), -3, 100.0);
        check_sums(&s).unwrap();
        let mut views = vec![View::full(&s)];
        views.extend(s.parts.iter().map(|p| View::part(&s, p)));
        for v in views {
            let l = layout(&s, &v);
            let seen: usize = l.pages.iter().flat_map(|p| p.systems.iter()).map(|y| y.b1 - y.b0).sum();
            assert_eq!(seen, 40, "{}: every bar appears once", t.name);
            for p in &l.pages {
                for y in &p.systems {
                    let q = y.staves.last().unwrap();
                    assert!(q.y + q.height() <= p.h - 4.0, "{} {}: a system runs off the page", t.name, v.part);
                    assert!(y.x1 <= p.w - 2.0);
                }
            }
        }
        if ["Orchestra", "Brass band", "Guitar"].contains(&t.name) {
            shot(&t.name.replace(' ', "-").to_lowercase(), &s, &View::full(&s), 1);
        }
    }
}
/// A flute with `n` bars of quarter notes, or of sixteenths.
fn plain(n: usize, dense: bool) -> App {
    let mut s = blank("t", "", &["flute"], n, TimeSig::new(4, 4), 0, 100.0);
    let bar = if dense { "c5:s ".repeat(16) } else { "c5:q ".repeat(4) };
    (0..n).for_each(|b| sample::put_bars(&mut s, 0, b, 0, bar.trim()));
    let mut a = App::new(Prefs::default(), true);
    a.open_score(s, None, true);
    a.ensure_layout();
    a
}
/// Bars on each line, page by page.
fn lines(a: &App) -> Vec<Vec<usize>> {
    a.layout.pages.iter().map(|p| p.systems.iter().map(|y| y.b1 - y.b0).collect()).collect()
}
fn choose(a: &mut App, b0: usize, b1: usize) {
    let end = (b1, a.s().bar_len(b1));
    a.select(Sel::Range(Range { s0: 0, s1: 0, a: (b0, 0), b: end }));
}
#[test]
fn bars_go_in_groups_of_four() {
    for (n, want) in [(16, vec![4; 4]), (17, vec![4, 4, 4, 5]), (18, vec![4, 4, 4, 3, 3]), (19, vec![4, 4, 4, 4, 3]), (5, vec![5]), (3, vec![3])] {
        let mut a = plain(n, false);
        a.run("page.four");
        a.ensure_layout();
        assert_eq!(lines(&a).concat(), want, "{n} bars");
        a.undo();
        assert!(a.setup().breaks.is_empty(), "one step to undo");
    }
    // Bars too wide for four go two and two, never three and one.
    let mut a = plain(17, true);
    a.run("page.four");
    a.ensure_layout();
    let l = lines(&a).concat();
    assert!(l.iter().all(|x| *x >= 2) && l[..2] == [2, 2], "{l:?}");
    // A pickup isn't counted.
    let mut a = plain(9, false);
    a.edit("pickup", |s| { s.bar_mut(0).len = Some(Q); s.cell_mut(0, 0).voices[0].truncate(1) });
    a.run("page.four");
    a.ensure_layout();
    assert_eq!(lines(&a).concat(), [5, 4]);
}
#[test]
fn a_selection_becomes_a_system_or_a_page() {
    for (b0, b1) in [(2, 3), (3, 9), (0, 5), (18, 23), (7, 7)] {
        let mut a = plain(24, false);
        choose(&mut a, b0, b1);
        a.run("page.makesystem");
        a.ensure_layout();
        let y = a.layout.find(b0).unwrap().1;
        assert_eq!((y.b0, y.b1), (b0, b1 + 1), "{:?}", lines(&a));
        let r = a.layout.pages[0].w - a.setup().margins[1];
        assert!(a.layout.pages.iter().flat_map(|p| &p.systems).all(|y| y.x1 <= r + 0.5), "nothing runs into the margin");
    }
    let mut a = plain(120, false);
    choose(&mut a, 30, 49);
    a.run("page.makepage");
    a.ensure_layout();
    let p = &a.layout.pages[a.layout.find(30).unwrap().0];
    assert_eq!((p.systems[0].b0, p.systems.last().unwrap().b1), (30, 50));
    assert!(p.systems.len() > 1, "a page isn't one line");
    // Too much for one line: it says so.
    choose(&mut a, 60, 90);
    a.run("page.makesystem");
    assert!(a.toasts.iter().any(|t| t.bad));
}
#[test]
fn the_last_bars_are_not_left_alone() {
    for dense in [false, true] {
        for n in 2..90 {
            let l = lines(&plain(n, dense));
            let all = l.concat();
            assert_eq!(all.iter().sum::<usize>(), n);
            assert!(all.len() == 1 || all[all.len() - 1] > 1 || all[0] == 1, "{n} bars: {l:?}");
            assert!(l.len() == 1 || l[l.len() - 1].len() > 1, "{n} bars: {l:?}");
        }
    }
}
#[test]
fn chord_names_keep_clear_of_boxed_text() {
    let mut a = plain(4, false);
    let (c, t) = (new_id(), new_id());
    a.edit("marks", |s| {
        let m = &mut s.cell_mut(0, 1).marks;
        m.push(Mark { id: c, tick: 0, kind: MarkKind::Chord("Dm7".into()), dx: 0.0, dy: 0.0, look: Default::default() });
        m.push(Mark { id: t, tick: 2 * Q, kind: MarkKind::Text("Verse".into(), TextStyle::Boxed), dx: 0.0, dy: 0.0, look: Default::default() });
    });
    let at = |a: &mut App, id: Id| {
        a.ensure_layout();
        let none = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        let y = a.layout.pages[0].systems[0].staves[0].y;
        a.layout.pages[0].items.iter().filter(|i| matches!(i.elem, Some(Elem::Mark { id: x, .. }) if x == id)).fold(none, |r, i| [r[0].min(i.bb[0]), r[1].min(i.bb[1] - y), r[2].max(i.bb[2]), r[3].max(i.bb[3] - y)])
    };
    let apart = |p: [f32; 4], q: [f32; 4]| p[2] <= q[0] || q[2] <= p[0] || p[3] <= q[1] || q[3] <= p[1];
    let home = at(&mut a, c);
    // Drag the chord right through the box, then the box over the chord.
    for (who, step) in [(c, 0.5f32), (t, -0.5)] {
        a.select(Sel::Items(vec![Elem::Mark { staff: 0, bar: 1, id: who }]));
        for i in 0..60 {
            a.shift_items(step, 0.0);
            let (p, q) = (at(&mut a, c), at(&mut a, t));
            assert!(apart(p, q), "{who} step {i}: {p:?} {q:?}");
            assert!((p[1] - home[1]).abs() < 0.01, "the chord stays at its height, step {i}: {home:?} {p:?}");
        }
        a.undo();
    }
    // On the same beat the box stands over the chord name.
    a.edit("same beat", |s| s.cell_mut(0, 1).marks.iter_mut().for_each(|m| (m.tick, m.dx, m.dy) = (0, 0.0, 0.0)));
    let (p, q) = (at(&mut a, c), at(&mut a, t));
    assert!(q[3] <= p[1] && (p[1] - home[1]).abs() < 0.01, "{p:?} {q:?}");
    // Put above the box by hand, it stays above.
    a.select(Sel::Items(vec![Elem::Mark { staff: 0, bar: 1, id: c }]));
    a.shift_items(0.0, -6.0);
    let (p, q) = (at(&mut a, c), at(&mut a, t));
    assert!(apart(p, q) && p[3] <= q[1], "{p:?} {q:?}");
}
#[test]
fn project_file_round_trip() {
    let s = busy();
    let t = files::to_text(&s);
    let back = files::from_text(&t).unwrap();
    assert!(back == s, "the file reads back exactly");
    assert_eq!(files::to_text(&back), t);
}
#[test]
fn damaged_files_are_refused_politely() {
    let s = busy();
    let mut r = Rng(77);
    let txt = files::to_text(&s).into_bytes();
    let (xml, _) = musicxml::export(&s);
    let xml = xml.into_bytes();
    let mid = files::midi(&s);
    let (mut ok, mut bad) = (0, 0);
    for round in 0..60 {
        for (kind, src) in [&txt, &xml, &mid].into_iter().enumerate() {
            let mut d = src.clone();
            if round % 3 == 0 {
                d.truncate(r.below(d.len()));
            }
            for _ in 0..1 + r.below(6) {
                let i = r.below(d.len());
                if let Some(b) = d.get_mut(i) {
                    *b = if kind == 2 { r.below(256) as u8 } else { b"0123456789\"{}[]<>/a "[r.below(20)] };
                }
            }
            let res = match kind {
                0 => String::from_utf8(d).map_err(|e| e.to_string()).and_then(|t| files::from_text(&t)),
                1 => musicxml::import(&d).map(|x| x.0),
                _ => files::midi_import(&d, "x").map(|x| x.0),
            };
            match res {
                // Whatever is accepted must be usable.
                Ok(s) => {
                    ok += 1;
                    check_sums(&s).unwrap();
                    if round % 4 == 0 {
                        layout(&s, &View::full(&s));
                        perform::perform(&s);
                    }
                }
                Err(e) => {
                    bad += 1;
                    assert!(e.len() > 10, "an explanation, not just: {e}");
                }
            }
        }
    }
    println!("{ok} damaged files still opened, {bad} were refused");
    for junk in [&b""[..], b"hello", b"{}", b"<score-partwise/>", b"MThd"] {
        assert!(files::from_text(&String::from_utf8_lossy(junk)).is_err());
        assert!(musicxml::import(junk).is_err());
        assert!(files::midi_import(junk, "x").is_err());
    }
}
/// (staff, bar, tick, written length, midi, tie) for every note.
fn notes(s: &Score) -> Vec<(usize, usize, usize, Tick, Tick, i32, i32, bool)> {
    let mut v = vec![];
    for (i, st) in s.staves.iter().enumerate() {
        for b in 0..s.bars.len() {
            for (vo, evs) in s.cell(i, b).voices.iter().enumerate() {
                let mut t = 0;
                for e in evs {
                    for n in &e.notes {
                        let _ = st;
                        v.push((i, b, vo, t, e.ticks(), n.pitch.midi(), n.pitch.diatonic(), n.tie));
                    }
                    t += e.ticks();
                }
            }
        }
    }
    v.sort();
    v
}
#[test]
fn musicxml_round_trip() {
    let s = busy();
    let (x, lost) = musicxml::export(&s);
    std::fs::create_dir_all("shots").unwrap();
    std::fs::write("shots/busy.musicxml", &x).unwrap();
    println!("said to be left out: {lost:#?}");
    let (b, notes_in) = musicxml::import(x.as_bytes()).unwrap();
    println!("said on import: {notes_in:#?}");
    check_sums(&b).unwrap();
    assert_eq!(b.bars.len(), s.bars.len());
    assert_eq!(b.staves.len(), s.staves.len());
    let (p, q) = (notes(&s), notes(&b));
    let miss: Vec<_> = p.iter().filter(|x| !q.contains(x)).take(8).collect();
    let more: Vec<_> = q.iter().filter(|x| !p.contains(x)).take(8).collect();
    assert!(miss.is_empty() && more.is_empty(), "missing {miss:?}\nadded {more:?}");
    assert_eq!(b.meta.title, s.meta.title);
    assert_eq!(b.meta.composer, s.meta.composer);
    for i in 0..s.bars.len() {
        assert_eq!(b.key_at(i), s.key_at(i), "key in bar {i}");
        assert_eq!(b.time_at(i).ticks(), s.time_at(i).ticks());
        assert_eq!(b.bars[i].repeat_start, s.bars[i].repeat_start, "repeat start {i}");
        assert_eq!(b.bars[i].repeat_end, s.bars[i].repeat_end, "repeat end {i}");
        assert_eq!(b.bars[i].jumps, s.bars[i].jumps, "jumps {i}");
        assert_eq!(b.bars[i].rehearsal.as_ref().map(|r| &r.text), s.bars[i].rehearsal.as_ref().map(|r| &r.text));
    }
    for st in 0..s.staves.len() {
        assert_eq!(b.staves[st].kind, s.staves[st].kind);
        for i in 0..s.bars.len() {
            assert_eq!(b.instr_at(st, i).trans, s.instr_at(st, i).trans, "transposition {st} {i}");
            let (c, d) = (s.cell(st, i), b.cell(st, i));
            assert_eq!(s.clef_at(st, i, 0), b.clef_at(st, i, 0), "clef {st} {i}");
            let ly = |c: &Cell| c.voices.iter().flatten().flat_map(|e| e.lyrics.iter().map(|l| (l.text.clone(), l.hyphen, l.verse))).collect::<Vec<_>>();
            assert_eq!(ly(c), ly(d), "lyrics {st} {i}");
            let ar = |c: &Cell| c.voices.iter().flatten().filter(|e| !e.is_rest()).map(|e| (e.art, e.trem, e.grace.len(), e.arpeggio, e.arp_dir, e.notes.iter().map(|n| n.paren).collect::<Vec<_>>())).collect::<Vec<_>>();
            assert_eq!(ar(c), ar(d), "articulations {st} {i}");
            let mk = |c: &Cell| {
                let mut v: Vec<String> = c.marks.iter().map(|m| match &m.kind {
                    MarkKind::Text(t, _) => format!("{} text {t}", m.tick),
                    k => format!("{} {k:?}", m.tick),
                }).collect();
                v.sort();
                v
            };
            assert_eq!(mk(c), mk(d), "marks {st} {i}");
        }
    }
    let kinds = |s: &Score| {
        let mut v: Vec<String> = s.spans.iter().map(|x| format!("{:?} {} {}", x.kind, x.b0, x.b1)).collect();
        v.sort();
        v
    };
    // These have no place in the format, and that is said.
    assert!(lost.iter().any(|l| l.contains("bow pressure")));
    let kept: Vec<String> = kinds(&s).into_iter().filter(|k| !["PressMore", "PressLess", "Band"].iter().any(|x| k.starts_with(x))).collect();
    assert_eq!(kept, kinds(&b));
}
#[test]
fn midi_round_trip() {
    let mut s = sample::sample();
    // Gradual tempo changes shift nothing in ticks, but keep the comparison plain.
    s.spans.retain(|x| x.kind != SpanKind::Rit);
    let perf = perform::perform(&s);
    let (b, _) = files::midi_import(&files::midi(&s), "back").unwrap();
    check_sums(&b).unwrap();
    let sound = |s: &Score| {
        let mut v: Vec<(i64, u8)> = perform::perform(s).hits.iter().map(|h| ((h.tick as f64 / Q as f64 * 24.0).round() as i64, h.key)).collect();
        v.sort();
        v.dedup();
        v
    };
    let (p, q) = (sound(&s), sound(&b));
    let same = p.iter().filter(|x| q.contains(x)).count();
    println!("{} hits, {} of {} starts and pitches kept", perf.hits.len(), same, p.len());
    assert!(same as f64 > p.len() as f64 * 0.97);
}
/// Thousands of random actions on random selections. After each the bars must add up, and
/// undoing everything must give back the very same score.
#[test]
fn random_editing() {
    let skip = ["file.", "app.", "pane.", "zoom.", "play.", "parts.extract", "view."];
    let list: Vec<&'static str> = commands::all().iter().map(|c| c.id).filter(|i| !skip.iter().any(|s| i.starts_with(s))).collect();
    let results = parallel(2, |w| {
        let mut done = 0;
        for seed in 0..5u64 {
            let mut r = Rng(1 + seed * 7919 + w as u64 * 104729);
            let mut a = App::new(Prefs::default(), true);
            a.open_score(if seed % 2 == 0 { sample::sample() } else { busy() }, None, true);
            let first = a.score.clone().unwrap();
            let mut trail: Vec<String> = vec![];
            for step in 0..260 {
                let s = a.s();
                let (ns, nb) = (s.staves.len(), s.bars.len());
                let label;
                match r.below(12) {
                    0 | 1 => {
                        let (x, y) = (r.below(ns), r.below(nb));
                        let v = r.below(4);
                        let ev = a.events(x, y, v);
                        if !ev.is_empty() {
                            let e = ev[r.below(ev.len())].1.clone();
                            let el = a.elem_at(x, y, v, &e);
                            a.select(Sel::Items(vec![el]));
                        }
                        label = format!("pick {x} {y} {v}");
                    }
                    2 => {
                        let (x, y) = (r.below(ns), r.below(nb));
                        let e = (y + r.below(3)).min(nb - 1);
                        let len = a.s().bar_len(e);
                        a.caret = None;
                        a.select(Sel::Range(Range { s0: x, s1: (x + r.below(3)).min(ns - 1), a: (y, 0), b: (e, len) }));
                        label = format!("range {x} {y} {e}");
                    }
                    3 => {
                        let (n, m) = [(3, 2), (5, 4), (7, 8), (2, 3), (9, 8)][r.below(5)];
                        a.tuplet(n, m);
                        label = format!("tuplet {n} {m}");
                    }
                    4 if step % 7 == 0 => {
                        let b = r.below(nb);
                        let ts = [TimeSig::new(3, 4), TimeSig::new(6, 8), TimeSig::new(5, 4), TimeSig::new(4, 4), TimeSig::new(7, 8), TimeSig::new(2, 2)][r.below(6)];
                        a.edit("time", |s| s.set_time(b, ts));
                        label = format!("time {b} {ts:?}");
                    }
                    5 if step % 9 == 0 => {
                        if r.below(2) == 0 || a.s().players.len() < 3 {
                            let d = &CATALOG[r.below(CATALOG.len())];
                            a.edit("add", |s| {
                                s.add_player(d);
                            });
                            label = format!("add {}", d.key);
                        } else {
                            let i = r.below(a.s().players.len());
                            let id = a.s().players[i].id;
                            a.select(Sel::None);
                            a.caret = None;
                            a.edit("remove", |s| s.remove_player(id));
                            label = format!("remove {i}");
                        }
                    }
                    6 if step % 3 == 0 => {
                        let (d, c) = [(2, 4), (-1, -2), (7, 12), (4, 7), (-3, -5)][r.below(5)];
                        a.transpose(d, c, r.below(2) == 0);
                        label = format!("transpose {d} {c}");
                    }
                    _ => {
                        let id = list[r.below(list.len())];
                        a.run(id);
                        if a.typing.is_some() {
                            a.typing.as_mut().unwrap().text = ["Am7", "la", "mf", "q = 90", "", "x02210"][r.below(6)].into();
                            a.commit_typing(if r.below(2) == 0 { Some(' ') } else { None });
                            a.typing = None;
                        }
                        label = id.into();
                    }
                }
                a.dialog = None;

                trail.push(label);
                if trail.len() > 12 {
                    trail.remove(0);
                }
                if let Err(e) = check_sums(a.s()) {
                    panic!("seed {seed}/{w}, step {step}: {e}\nafter {trail:?}");
                }
                if step % 26 == 0 {
                    a.ensure_layout();
                    perform::perform(a.s());
                    let whole = a.whole();
                    let t = files::to_text(&whole);
                    assert!(files::from_text(&t).map_or(false, |x| x == *whole), "file round trip after {trail:?}");
                }
                done += 1;
            }
            let last = a.score.clone().unwrap();
            let n = a.undo.len();
            while !a.undo.is_empty() {
                a.undo();
            }
            if n < 400 {
                assert!(Arc::ptr_eq(a.score.as_ref().unwrap(), &first), "undo leads back to the start");
            }
            // Only as far as was undone here: a random undo may have left more to redo.
            for _ in 0..n {
                a.redo();
            }
            assert!(Arc::ptr_eq(a.score.as_ref().unwrap(), &last), "redo leads forward again");
        }
        done
    });
    println!("{} random actions", results.iter().sum::<i32>());
}
#[test]
fn work_survives_a_crash() {
    own_folder();
    let s = busy();
    let a = files::Session::start();
    a.autosave(&files::to_text(&s)).unwrap();
    let b = files::Session::start();
    assert!(b.orphans().is_empty(), "a running neighbour isn't a crash");
    // A crash: the lock goes away without the goodbye.
    let dir = files::data_dir().join("autosave");
    std::mem::forget(a);
    let copy = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().map_or(false, |x| x == files::EXT)).unwrap();
    let other = dir.join("1-1.vwolf");
    std::fs::copy(&copy, &other).unwrap();
    let o = b.orphans();
    assert_eq!(o, [other.clone()]);
    assert!(files::load(&o[0]).unwrap() == s);
    files::Session::forget(&other);
    assert!(b.orphans().is_empty());
}
#[test]
fn saving_keeps_backups_and_never_half_a_file() {
    own_folder();
    let mut a = App::new(Prefs::default(), true);
    a.open_score(sample::sample(), None, false);
    let p = files::data_dir().join("safe").join("My song.vwolf");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    assert!(a.save_to(p.clone()) && !a.dirty());
    a.select_all();
    a.run("pitch.up");
    assert!(a.dirty());
    assert!(a.save_to(p.clone()));
    assert!(files::load(&p).unwrap() == *a.s());
    assert!(files::backups().iter().any(|b| b.name == "My song"));
    // A folder that isn't there: an explanation, and the score stays unsaved.
    a.run("pitch.up");
    assert!(!a.save_to(p.join("nowhere").join("x.vwolf")) && a.dirty() && matches!(a.dialog, Some(Dialog::Report { .. })));
}
#[test]
fn speed_on_long_scores() {
    let keys = ["flute", "oboe", "clarinet-bb", "bassoon", "horn-f", "trumpet-c", "trombone", "tuba", "timpani", "harp", "violin-1", "violin-2", "viola", "cello", "double-bass"];
    for (bars, k) in [(120, &keys[..]), (300, &["piano"][..])] {
        let s = sample::stress(bars, k);
        let t = Instant::now();
        let l = layout(&s, &View::full(&s));
        let lay = t.elapsed();
        let t = Instant::now();
        let p = perform::perform(&s);
        let per = t.elapsed();
        let t = Instant::now();
        let txt = files::to_text(&s);
        let sav = t.elapsed();
        let t = Instant::now();
        files::from_text(&txt).unwrap();
        let loa = t.elapsed();
        let mut a = App::new(Prefs::default(), true);
        a.open_score(s, None, true);
        let t = Instant::now();
        for i in 0..200 {
            a.edit("x", |s| s.cell_mut(0, i % 100).voices[0][0].stem = 1);
        }
        println!("{} bars, {} staves, {} notes, {} pages: layout {lay:?}, playback {per:?} ({} hits), file {} kB in {sav:?} / {loa:?}, one edit {:?}", bars, a.s().staves.len(), a.s().note_count(), l.pages.len(), p.hits.len(), txt.len() / 1024, t.elapsed() / 200);
    }
}
#[test]
fn fretted_instruments_switch_views() {
    for key in ["guitar", "guitar-tab", "electric-guitar", "bass-guitar", "ukulele"] {
        let mut a = App::new(Prefs::default(), true);
        a.open_score(blank("t", "", &["flute", key, "cello"], 4, TimeSig::new(4, 4), 0, 100.0), None, true);
        let p = a.s().players[1].id;
        assert_eq!(a.s().fret_view(p), Some(FretView::Both), "{key}");
        assert_eq!(a.s().staves[2].tuning, open_strings(key).unwrap());
        a.caret = Some(Caret { staff: 2, bar: 0, tick: 0, string: 1 });
        a.fret(3);
        a.caret = None;
        let ev = a.s().cell(1, 0).voices[0][0].id;
        a.select(Sel::Items(vec![Elem::Note { staff: 2, bar: 0, voice: 0, ev, n: 0 }]));
        a.fret_typed = None;
        a.refret(1);
        a.refret(2);
        let open = open_strings(key).unwrap()[1] as i32;
        assert_eq!(a.s().cell(1, 0).voices[0][0].notes[0].pitch.midi(), open + 12, "the notation follows the tab");
        a.run("gtr.view.notation");
        assert_eq!((a.view().staves, a.anchor().unwrap().0), (vec![0, 1, 3], 1), "the selection moves to the staff in sight");
        a.run("gtr.view.tab");
        assert_eq!((a.view().staves, a.anchor().unwrap().0), (vec![0, 2, 3], 2));
        a.undo();
        a.undo();
        assert_eq!(a.view().staves.len(), 4);
        assert_eq!(files::from_text(&files::to_text(a.s())).unwrap().staves, a.s().staves);
    }
}
#[test]
fn old_guitars_gain_the_other_staff() {
    // A tablature staff on its own, from before the views.
    let mut a = App::new(Prefs::default(), true);
    a.open_score(blank("t", "", &["tab-only"], 2, TimeSig::new(4, 4), 0, 100.0), None, true);
    a.caret = Some(Caret { staff: 0, bar: 0, tick: 0, string: 0 });
    a.fret(5);
    let p = a.s().players[0].id;
    assert_eq!(a.s().fret_view(p), Some(FretView::Tab));
    a.set_fret_view(p, FretView::Both);
    assert_eq!((a.s().staves[0].kind, a.s().source(1)), (StaffKind::Standard, 0));
    assert_eq!(a.s().cell(1, 0).voices[0][0].notes[0].pitch.midi(), 69);
    // Notation on its own.
    a.edit("x", |s| {
        s.staves.remove(1);
    });
    a.set_fret_view(p, FretView::Tab);
    assert_eq!((a.view().staves, a.s().source(1)), (vec![1], 0));
}
#[test]
fn microtones_are_written_heard_and_kept() {
    use crate::engrave::{analyse, sign, small_print};
    let mut s = blank("t", "", &["violin", "clarinet-bb"], 2, TimeSig::new(4, 4), 0, 60.0);
    for st in 0..2 {
        sample::put_bars(&mut s, st, 0, 0, "c5:q c5:q c5:q c5+e5:q | g4:h a4:h");
        for (i, n, t) in [(0, 0, 50), (1, 0, 50), (2, 0, -33), (3, 1, -150)] {
            let p = &mut s.cell_mut(st, 0).voices[0][i].notes[n].pitch;
            *p = p.with(Alt::of(t));
        }
    }
    // The sign holds for the bar, and a changed one or a natural is written again.
    let signs = |st: usize| analyse(&s, st)[0].chords.iter().map(|c| c.heads.iter().map(|h| h.acc.map(|a| a.0.total())).collect::<Vec<_>>()).collect::<Vec<_>>();
    let (cl, vn) = (s.staves.iter().position(|x| x.player == s.players.iter().find(|p| p.instr.trans != (0, 0)).unwrap().id).unwrap(), s.players.iter().position(|p| p.instr.trans == (0, 0)).unwrap());
    assert_eq!(signs(vn), [vec![Some(50)], vec![None], vec![Some(-33)], vec![Some(0), Some(-150)]]);
    assert_eq!(signs(cl)[3], [Some(0), Some(-50)], "what sounds three quarters under E is written a quarter under F");
    assert_eq!((sign(Alt::of(50), &s.style), sign(Alt::of(-33), &s.style)), ('\u{E282}', '\u{E2CC}'));
    assert_eq!(small_print(Alt::of(25), &s.style).as_deref(), Some("+25"));
    assert_eq!(small_print(Alt::of(50), &s.style), None);
    // Heard: each note of a chord has its own pitch.
    for full in [false, true] {
        let p = crate::perform::perform_as(&s, full);
        let at = |t: f64| {
            let mut v: Vec<i32> = p.hits.iter().filter(|h| h.player == 0 && (h.at - t).abs() < 0.05).map(|h| h.key as i32 * 100 + h.curve.first().map_or(0, |c| (c.1 * 100.0).round() as i32)).collect();
            v.sort();
            v
        };
        assert_eq!([at(0.0), at(1.0), at(2.0), at(3.0)], [vec![7250], vec![7250], vec![7167], vec![7200, 7450]], "full: {full}");
    }
    // Kept in files.
    let json = serde_json::to_string(&s).unwrap();
    let back: Score = serde_json::from_str(&json).unwrap();
    assert_eq!(back, s);
    let (xml, _) = crate::musicxml::import(crate::musicxml::export(&s).0.as_bytes()).unwrap();
    for st in 0..2 {
        let tones = |s: &Score| s.cell(st, 0).voices[0].iter().flat_map(|e| e.notes.iter().map(|n| (n.pitch.diatonic(), n.pitch.tone()))).collect::<Vec<_>>();
        assert_eq!(tones(&xml), tones(&s));
    }
    // In MIDI the two notes of the chord stand on channels of their own.
    let data = crate::files::midi(&s);
    let smf = midly::Smf::parse(&data).unwrap();
    let (mut t, mut wheel, mut heard) = (0, [0.0f32; 16], vec![]);
    for e in &smf.tracks[1] {
        t += e.delta.as_int();
        if let midly::TrackEventKind::Midi { channel, message } = e.kind {
            match message {
                midly::MidiMessage::PitchBend { bend } => wheel[channel.as_int() as usize] = bend.as_f32() * 2.0,
                midly::MidiMessage::NoteOn { key, .. } => heard.push((t / 480, ((key.as_int() as f32 + wheel[channel.as_int() as usize]) * 100.0).round() as i32)),
                _ => {}
            }
        }
    }
    heard.sort();
    assert_eq!(heard, [(0, 7250), (1, 7250), (2, 7167), (3, 7200), (3, 7450), (4, 6700), (6, 6900)]);
}
#[test]
fn guitar_and_transposing_entry() {
    let mut a = App::new(Prefs::default(), true);
    a.open_score(blank("t", "", &["guitar-tab", "clarinet-bb"], 4, TimeSig::new(4, 4), 0, 100.0), None, true);
    let tab = a.s().staves.iter().position(|s| s.kind == StaffKind::Tab).unwrap();
    a.caret = Some(Caret { staff: tab, bar: 0, tick: 0, string: 1 });
    a.fret(1);
    a.fret(2);
    let p = a.s().cell(tab, 0).voices[0][0].notes[0].clone();
    assert_eq!((p.pitch.midi(), p.string), (59 + 12, Some(1)), "two digits make one fret");
    a.nudge(false, 0);
    a.fret_typed = None;
    a.fret(0);
    assert_eq!(a.s().cell(tab, 0).voices[0][0].notes.len(), 2, "another string joins the chord");
    // In the clarinet's own key of D, a written G sounds F.
    let cl = a.s().staves.iter().position(|s| a.s().player_of(a.s().staff_ix(s.id).unwrap()).instr.key == "clarinet-bb").unwrap();
    a.caret = Some(Caret { staff: cl, bar: 0, tick: 0, string: 0 });
    a.letter(4, false);
    assert_eq!(a.s().cell(cl, 0).voices[0][0].notes[0].pitch.midi() % 12, 5);
    // From a MIDI keyboard, the sounding key is kept; a second key joins the chord.
    a.midi_note(60, false);
    a.midi_note(64, true);
    let c = &a.s().cell(cl, 0).voices[0][1];
    assert_eq!(c.notes.iter().map(|n| n.pitch.midi()).collect::<Vec<_>>(), [60, 64]);
}
