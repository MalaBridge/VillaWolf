//! Tests for moving, resizing, selecting and lining up things by hand.

use crate::align::Handle;
use crate::app::*;
use crate::draw::*;
use crate::edit::check_sums;
use crate::model::*;
use crate::place::{contents, free, Grip};
use crate::{files, sample};
use std::collections::BTreeSet;

fn open(s: Score) -> App {
    let mut a = App::new(Prefs::default(), true);
    a.open_score(s, None, true);
    a.ensure_layout();
    a
}
/// Left, base height and right of a thing on the first page that shows it.
fn spot(a: &App, e: Elem) -> Option<[f32; 4]> {
    let mine: Vec<&Item> = a.layout.pages.iter().find(|p| p.items.iter().any(|i| i.elem == Some(e)))?.items.iter().filter(|i| i.elem == Some(e)).collect();
    Some(mine.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, i| [b[0].min(i.bb[0]), b[1].min(i.bb[1]), b[2].max(i.bb[2]), b[3].max(i.bb[3])]))
}
fn near(a: f32, b: f32, tol: f32) -> bool {
    (a - b).abs() <= tol
}
fn bars(a: &mut App, s0: usize, s1: usize, b0: usize, b1: usize) {
    let end = (b1, a.s().bar_len(b1));
    a.caret = None;
    a.select(Sel::Range(Range { s0, s1, a: (b0, 0), b: end }));
}
/// Every kind of thing on the page answers to a drag, and goes back when asked.
#[test]
fn everything_on_the_page_moves() {
    let mut s = crate::tests::busy();
    let last = s.bars.len() - 1;
    s.cell_mut(0, last).voices = Default::default();
    let mut a = open(s);
    let mut one: Vec<(String, Elem)> = vec![];
    let mut names = BTreeSet::new();
    for e in a.layout.pages.iter().flat_map(|p| p.items.iter()).filter_map(|i| i.elem) {
        let d = format!("{e:?}");
        let mut name = d.split([' ', '(']).next().unwrap().to_string();
        if let Elem::Extra { what, .. } = e {
            name = format!("{what:?}");
        }
        if let Elem::Span { id } = e {
            name = format!("{:?}", a.s().spans.iter().find(|x| x.id == id).unwrap().kind);
        }
        if names.insert(name.clone()) {
            one.push((name, e));
        }
    }
    println!("{names:?}");
    for n in ["Clef", "Key", "Time", "Number", "Jump", "Lyric", "Grace", "Tempo", "Name", "Meta", "Stem", "Tup", "Finger", "Arp", "Acc(0)", "Tie(0)", "BarRest", "Change", "Slur", "Volta", "GlissLine", "Cresc", "Pedal"] {
        assert!(names.contains(n), "the test score shows no {n}");
    }
    let sp = a.layout.sp;
    let mut bad = vec![];
    for (name, e) in one {
        if matches!(e, Elem::Barline { .. }) {
            continue;
        }
        let first = a.score.clone().unwrap();
        let was = spot(&a, e).unwrap();
        a.select(Sel::Items(vec![e]));
        a.shift_items(1.0, 1.0);
        a.ensure_layout();
        let now = spot(&a, e).unwrap();
        let (h, v) = free(e);
        let volta = name == "Volta";
        let (dx, dy) = ((now[0] - was[0]) / sp, (now[1] - was[1]) / sp);
        if (h && !volta && dx.abs() < 0.3) || (v && dy.abs() < 0.3 && !matches!(e, Elem::Extra { what: What::Stem, .. })) {
            bad.push(format!("{name}: moved by {dx:.2}, {dy:.2}"));
        }
        if matches!(e, Elem::Extra { what: What::Stem, .. }) && was == now {
            bad.push(format!("{name}: stem stayed"));
        }
        // The file keeps it.
        let back = files::from_text(&files::to_text(a.s())).unwrap();
        assert!(back == *a.s(), "{name} is kept in the file");
        a.undo();
        assert!(a.score.as_ref().is_some_and(|s| std::sync::Arc::ptr_eq(s, &first)));
        a.ensure_layout();
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
#[test]
fn moved_things_go_back() {
    let mut a = open(crate::tests::busy());
    let clean = a.s().clone();
    let all: Vec<Elem> = a.layout.pages.iter().flat_map(|p| p.items.iter()).filter_map(|i| i.elem).collect::<std::collections::HashSet<_>>().into_iter().filter(|e| !matches!(e, Elem::Note { .. } | Elem::Rest { .. } | Elem::Mark { .. } | Elem::Name { .. } | Elem::Meta(_))).collect();
    a.edit("test", |s| s.shift(&all, 2.0, -1.0));
    let (n, last) = (a.s().staves.len(), a.s().bars.len() - 1);
    bars(&mut a, 0, n - 1, 0, last);
    a.run("page.reset");
    let left = |s: &Score| s.staves.iter().flat_map(|x| x.cells.iter()).map(|c| c.moved.len() + c.voices.iter().flatten().map(|e| e.moved.len()).sum::<usize>()).sum::<usize>() + s.bars.iter().map(|b| b.moved.len()).sum::<usize>() + s.spans.iter().filter(|x| (x.dx, x.dy) != (0.0, 0.0)).count();
    assert_eq!(left(&clean), 0);
    assert_eq!(left(a.s()), 0);
}
fn quartet(n: usize) -> App {
    let mut s = crate::edit::blank("t", "", &["flute", "oboe", "clarinet-bb", "bassoon"], n, TimeSig::new(4, 4), 0, 100.0);
    for st in 0..4 {
        (0..n).for_each(|b| sample::put_bars(&mut s, st, b, 0, "c4:q d4:q e4:q f4:q"));
    }
    open(s)
}
/// The middle bar lines, the last one of a line and the left edge follow the pointer.
#[test]
fn bar_lines_and_systems_follow_the_hand() {
    let mut a = quartet(24);
    let sp = a.layout.sp;
    let base = a.score.clone().unwrap();
    let steps = a.undo.len();
    let ends = |a: &App| a.layout.pages.iter().flat_map(|p| p.systems.iter()).map(|y| y.b1).collect::<Vec<_>>();
    let was_ends = ends(&a);
    let x1 = |a: &App, b: usize| a.layout.find(b).unwrap().2.x1;
    assert!(was_ends[0] > 2);
    for d in [3.0f32, -3.0, 6.0] {
        let g = a.grip_bar(0).unwrap();
        let (was, next, end) = (x1(&a, 0), x1(&a, 1), a.layout.find(0).unwrap().1.x1);
        a.pull(&base, &g, [d / 2.0, 0.0], false);
        a.ensure_layout();
        a.pull(&base, &g, [d, 0.0], false);
        a.ensure_layout();
        assert!(near(x1(&a, 0) - was, d * sp, 0.25 * sp), "bar line went {} for {d}", (x1(&a, 0) - was) / sp);
        assert!(near(x1(&a, 1), next, 0.25 * sp), "the next bar line stays");
        assert!(near(a.layout.find(0).unwrap().1.x1, end, 0.05), "the line keeps its length");
        assert_eq!(ends(&a), was_ends);
        assert_eq!(a.undo.len(), steps + 1, "one step");
        // Back to the start leaves nothing.
        a.pull(&base, &g, [0.0, 0.0], false);
        a.drag_done(&base);
        assert_eq!(a.undo.len(), steps);
        a.ensure_layout();
    }
    // The end of the second system, and its beginning.
    let b0 = was_ends[0];
    let y = |a: &App| {
        let s = a.layout.find(b0).unwrap().1;
        (s.x0, s.x1)
    };
    let was = y(&a);
    let g = a.grip_bar(was_ends[1] - 1).unwrap();
    assert!(matches!(g, Grip::Edge { left: false, .. }));
    a.pull(&base, &g, [-8.0, 0.0], false);
    a.ensure_layout();
    assert!(near(y(&a).1, was.1 - 8.0 * sp, 0.1) && near(y(&a).0, was.0, 0.01), "{:?} {:?}", was, y(&a));
    let g = a.grip_edge(b0, true).unwrap();
    let b2 = a.score.clone().unwrap();
    a.pull(&b2, &g, [5.0, 0.0], false);
    a.ensure_layout();
    assert!(near(y(&a).0, was.0 + 5.0 * sp, 0.1));
    let e = a.layout.find(b0).unwrap().1.b1 - 1;
    a.select(Sel::Items(vec![Elem::Barline { bar: e }]));
    a.run("page.reset");
    a.ensure_layout();
    assert_eq!(y(&a), was);
}
#[test]
fn staves_and_systems_move() {
    let mut a = quartet(24);
    let sp = a.layout.sp;
    let ys = |a: &App| a.layout.pages[0].systems.iter().map(|s| s.staves.iter().map(|q| q.y).collect::<Vec<_>>()).collect::<Vec<_>>();
    let was = ys(&a);
    println!("{} systems", was.len());
    let base = a.score.clone().unwrap();
    // The third staff goes down, and the one under it goes along.
    let g = a.grip_staff(2, 0).unwrap();
    a.pull(&base, &g, [0.0, 2.0], false);
    a.ensure_layout();
    let now = ys(&a);
    assert!(near(now[0][1], was[0][1], 0.3 * sp) && near(now[0][2], was[0][2] + 2.0 * sp, 0.3 * sp) && near(now[0][3], was[0][3] + 2.0 * sp, 0.3 * sp), "{was:?} {now:?}");
    // With Shift only that one.
    a.pull(&base, &g, [0.0, 2.0], true);
    a.ensure_layout();
    let now = ys(&a);
    assert!(near(now[0][2], was[0][2] + 2.0 * sp, 0.1) && near(now[0][3], was[0][3], 0.1), "{was:?} {now:?}");
    // Several selected systems keep their staves together.
    bars(&mut a, 1, 3, 0, 23);
    a.run("gtr.string.down");
    a.ensure_layout();
    assert!(a.s().setup.gaps.len() >= was.len(), "{:?}", a.s().setup.gaps);
    a.run("page.reset");
    a.ensure_layout();
    assert_eq!(ys(&a), was);
    // The top staff takes the whole system along; never into the one before or off the paper.
    let g = a.grip_staff(0, 0).unwrap();
    let base = a.score.clone().unwrap();
    a.pull(&base, &g, [0.0, -500.0], false);
    a.ensure_layout();
    assert!(ys(&a)[0][0] > 0.0);
    a.pull(&base, &g, [0.0, 3.0], false);
    a.ensure_layout();
    let now = ys(&a);
    let (d0, d3) = (now[0][0] - was[0][0], now[0][3] - was[0][3]);
    assert!(near(d0, 3.0 * sp, 0.3 * sp) && near(d3, d0, 1.0 * sp), "{d0} {d3} {sp}");
    // New bars in front move the setting with its music.
    a.edit("bars", |s| s.insert_bars(0, 2));
    assert!(a.s().setup.gaps.contains_key(&2));
    a.edit("bars", |s| s.delete_bars(0, 2));
    assert!(a.s().setup.gaps.contains_key(&0));
}
fn line(a: &mut App, kind: SpanKind, from: (usize, Tick), to: (usize, Tick)) -> Id {
    let (id, staff) = (new_id(), a.s().staves[0].id);
    a.edit("line", |s| s.spans.push(Span { id, kind, staff, b0: from.0, t0: from.1, b1: to.0, t1: to.1, voice: 0, text: "1.".into(), side: 0, dx: 0.0, dy: 0.0, bend: Bend::default() }));
    a.select(Sel::Items(vec![Elem::Span { id }]));
    a.ensure_layout();
    id
}
fn pull(a: &mut App, which: u8, d: [f32; 2]) {
    let (base, l) = (a.score.clone().unwrap(), a.layout.clone());
    let h: Handle = a.handles().into_iter().find(|h| h.which == which).expect("a handle");
    a.pull_end(&base, &l, &h, h.page, [h.at[0] + d[0], h.at[1] + d[1]]);
    a.drag_done(&base);
    a.ensure_layout();
}
#[test]
fn lines_are_resized_by_their_ends() {
    let mut a = quartet(12);
    let sp = a.layout.sp;
    for (kind, _) in SpanKind::ALL {
        let id = line(&mut a, kind, (0, 0), (0, 2 * Q));
        let n = a.handles().len();
        assert_eq!(n, if kind == SpanKind::Slur { 3 } else { 2 }, "{kind:?}");
        let get = |a: &App| a.s().spans.iter().find(|x| x.id == id).unwrap().clone();
        // Two bars further on.
        let sb = |a: &App, b: usize| a.layout.find(b).unwrap().2.clone();
        let d = sb(&a, 1).x_at(2 * Q) - sb(&a, 0).x_at(2 * Q);
        pull(&mut a, 1, [d, 0.0]);
        let x = get(&a);
        assert_eq!((x.b1, x.t1), (1, 2 * Q), "{kind:?}");
        let d = sb(&a, 0).x_at(Q) - sb(&a, 0).x_at(0);
        pull(&mut a, 0, [d, 0.0]);
        let x = get(&a);
        assert_eq!((x.b0, x.t0), if kind == SpanKind::Volta { (0, 0) } else { (0, Q) }, "{kind:?}");
        // It can't be turned inside out.
        pull(&mut a, 0, [500.0, 0.0]);
        let x = get(&a);
        assert!((x.b0, x.t0) <= (x.b1, x.t1), "{kind:?}");
        a.edit("gone", |s| s.spans.retain(|x| x.id != id));
    }
    // A hairpin can be tilted, a slur made rounder.
    let id = line(&mut a, SpanKind::Cresc, (0, 0), (1, 0));
    pull(&mut a, 1, [0.0, 2.0 * sp]);
    assert!(a.s().spans.iter().any(|x| x.id == id && near(x.bend.b[1], 2.0, 0.01)));
    line(&mut a, SpanKind::Slur, (0, 0), (0, 3 * Q));
    let mid = |a: &App| a.handles().into_iter().find(|h| h.which == 2).unwrap().at;
    let was = mid(&a);
    let out = if was[1] < a.handles()[0].at[1] { -1.0 } else { 1.0 };
    pull(&mut a, 2, [0.0, out * 1.5 * sp]);
    assert!(near(mid(&a)[1] - was[1], out * 1.5 * sp, 0.2 * sp), "{:?} {:?}", was, mid(&a));
    a.run("page.reset");
    a.ensure_layout();
    assert_eq!(mid(&a), was);
}
/// Repeating one note of a tuplet repeats the group, after the group.
#[test]
fn a_tuplet_repeats_whole() {
    let mut a = quartet(4);
    a.edit("t", |s| sample::put_bars(s, 0, 1, 0, "{3:2:e c4 d4 e4} f4:q g4:h"));
    let c = a.s().cell(0, 1).voices[0].clone();
    a.caret = None;
    a.select(Sel::Items(vec![Elem::Note { staff: 0, bar: 1, voice: 0, ev: c[0].id, n: 0 }]));
    a.run("edit.repeat");
    check_sums(a.s()).unwrap();
    let c = &a.s().cell(0, 1).voices[0];
    assert!(c[0].tup.is_some() && c[..3].iter().all(|e| e.tup.map(|t| t.id) == c[0].tup.map(|t| t.id) && !e.is_rest()), "the first group stays whole");
    assert!(c[3..6].iter().all(|e| e.tup.is_some()) && !c[3].is_rest() && !c[6].is_rest());
}
/// What a selected bar takes with it.
#[test]
fn bars_take_everything_along() {
    let mut a = quartet(12);
    a.edit("fill", |s| {
        s.cell_mut(0, 2).marks.push(Mark { id: new_id(), tick: Q, kind: MarkKind::Dynamic("mf".into()), dx: 0.0, dy: 0.0, look: Default::default() });
        s.cell_mut(0, 2).voices[0][0].art |= art::STACCATO;
        let b = s.bar_mut(2);
        b.rehearsal = Some(Rehearsal { text: "A".into(), ..Default::default() });
        b.jumps.push(Jump::Segno);
        b.repeat_end = 3;
        b.barline = Barline::Double;
        b.tempos.push(crate::act::parse_tempo("Allegro q = 140", 100.0));
    });
    let staff = a.s().staves[0].id;
    a.edit("lines", |s| {
        for (kind, t1) in [(SpanKind::Slur, 2 * Q), (SpanKind::Volta, 3 * Q), (SpanKind::Rit, 2 * Q)] {
            s.spans.push(Span { id: new_id(), kind, staff, b0: 2, t0: 0, b1: 2, t1, voice: 0, text: "1.".into(), side: 0, dx: 0.0, dy: 0.0, bend: Bend::default() });
        }
    });
    let kinds = |v: Vec<Elem>| v.iter().map(|e| if let Elem::Extra { what, .. } = e { format!("{what:?}") } else { format!("{e:?}").split([' ', '(']).next().unwrap().to_string() }).collect::<BTreeSet<_>>();
    // One staff: all that is its own. Every staff: all there is.
    bars(&mut a, 0, 0, 2, 2);
    let Sel::Range(r) = a.sel.clone() else { panic!() };
    let one = kinds(contents(a.s(), &r, a.takes_all(&r)));
    for k in ["Note", "Mark", "Span", "Art(0)", "Stem", "Clef"] {
        assert!(one.contains(k), "{k} in {one:?}");
    }
    assert!(!one.contains("Tempo") && !one.contains("Barline") && !one.contains("Rehearsal"));
    bars(&mut a, 0, 3, 2, 2);
    let Sel::Range(r) = a.sel.clone() else { panic!() };
    let all = kinds(contents(a.s(), &r, a.takes_all(&r)));
    for k in ["Tempo", "Barline", "Rehearsal", "Jump", "Key", "Time", "Number"] {
        assert!(all.contains(k), "{k} in {all:?}");
    }
    // They travel to another bar.
    a.run("edit.copy");
    bars(&mut a, 0, 3, 7, 7);
    a.run("edit.paste");
    let s = a.s();
    let b = &s.bars[7];
    assert_eq!((b.rehearsal.as_ref().map(|r| r.text.as_str()), b.jumps.len(), b.repeat_end, b.barline, b.tempos.len()), (Some("A"), 1, 3, Barline::Double, 1));
    assert_eq!(s.spans.iter().filter(|x| x.b0 == 7 && x.b1 == 7).count(), 3);
    assert_eq!(s.cell(0, 7).marks.len(), 1);
    check_sums(s).unwrap();
    // Deleting clears them; the signature and the bar line stay.
    a.run("edit.delete");
    let s = a.s();
    let b = &s.bars[7];
    assert!(b.rehearsal.is_none() && b.jumps.is_empty() && b.tempos.is_empty() && s.cell(0, 7).marks.is_empty());
    assert_eq!((b.repeat_end, b.barline), (3, Barline::Double));
    assert_eq!(s.spans.iter().filter(|x| x.b0 == 7).count(), 0);
    // A single staff leaves the tempo alone.
    bars(&mut a, 0, 0, 2, 2);
    a.run("edit.delete");
    assert!(a.s().bars[2].rehearsal.is_some() && a.s().cell(0, 2).marks.is_empty());
}
#[test]
fn marks_line_up() {
    let mut a = quartet(12);
    let mut ids = vec![];
    a.edit("marks", |s| {
        for (t, dy, dx) in [(0, 0.0, 0.0), (Q, 3.0, 0.7), (2 * Q, -0.5, 0.0), (3 * Q, 1.0, -0.4)] {
            let id = new_id();
            ids.push(id);
            s.cell_mut(1, 0).marks.push(Mark { id, tick: t, kind: MarkKind::Dynamic("mp".into()), dx, dy, look: Default::default() });
        }
    });
    a.ensure_layout();
    let base = |a: &App, staff: usize, id: Id| a.layout.pages[0].items.iter().find(|i| i.elem == Some(Elem::Mark { staff, bar: 0, id })).map(|i| if let Shape::Text { x, y, .. } | Shape::Glyph { x, y, .. } = &i.shape { [*x, *y] } else { panic!() }).unwrap();
    let ys = |a: &App, ids: &[Id]| ids.iter().map(|i| base(a, 1, *i)[1]).collect::<Vec<_>>();
    let flat = |v: &[f32], tol: f32| v.iter().all(|y| near(*y, v[0], tol));
    assert!(!flat(&ys(&a, &ids), 0.1));
    let most = ys(&a, &ids).into_iter().fold(f32::MIN, f32::max);
    let steps = a.undo.len();
    a.select(Sel::Items(ids.iter().map(|id| Elem::Mark { staff: 1, bar: 0, id: *id }).collect()));
    a.run("align.row");
    a.ensure_layout();
    assert!(flat(&ys(&a, &ids), 0.05), "{:?}", ys(&a, &ids));
    assert!(near(ys(&a, &ids)[0], most, 0.6), "the lowest one decides");
    assert_eq!(a.undo.len(), steps + 1);
    a.undo();
    a.ensure_layout();
    // The same from the bar.
    bars(&mut a, 1, 1, 0, 0);
    a.run("align.row");
    a.ensure_layout();
    assert!(flat(&ys(&a, &ids), 0.05));
    // Column: over several staves.
    let mut col = vec![];
    a.edit("words", |s| {
        for st in 0..4 {
            let id = new_id();
            col.push(Elem::Mark { staff: st, bar: 0, id });
            s.cell_mut(st, 0).marks.push(Mark { id, tick: 0, kind: MarkKind::Text("dolce".into(), TextStyle::Technique), dx: st as f32 * 0.9, dy: 0.0, look: Default::default() });
        }
    });
    a.select(Sel::Items(col.clone()));
    a.run("align.column");
    a.ensure_layout();
    let xs: Vec<f32> = col.iter().map(|e| spot(&a, *e).unwrap()[0]).collect();
    assert!(flat(&xs, 0.05), "{xs:?}");
    // One thing alone has nothing to line up with.
    a.select(Sel::Items(vec![col[0]]));
    let n = a.undo.len();
    a.run("align.row");
    assert_eq!(a.undo.len(), n);
    assert!(a.toasts.iter().any(|t| t.bad));
}
/// Tying the very last note writes the second one into a new bar.
#[test]
fn the_last_note_can_be_tied() {
    let mut a = open(crate::sample::sample());
    let bars = a.s().bars.len();
    a.edit("test", |s| {
        s.put(0, bars - 1, 0, 0, Event::new(Dur::new(0, 0), vec![Note::new(Pitch::from_midi(67, 0))]));
    });
    let e = a.events(0, bars - 1, 0)[0].1.clone();
    let el = a.elem_at(0, bars - 1, 0, &e);
    a.select(Sel::Items(vec![el]));
    a.tie();
    assert_eq!(a.s().bars.len(), bars + 1);
    assert!(a.events(0, bars - 1, 0)[0].1.notes[0].tie);
    assert!(!a.events(0, bars, 0)[0].1.is_rest());
}
