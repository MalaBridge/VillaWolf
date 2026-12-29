//! Glissandos, slides from note to note and hairpins from silence: joined, drawn, pulled, heard.

use crate::app::{App, Prefs, Sel};
use crate::draw::{Elem, Item, Shape, What};
use crate::model::*;
use crate::strings::Join;

fn open(who: &str, bars: &str) -> App {
    let mut a = App::new(Prefs::default(), true);
    let mut s = crate::edit::blank("t", "", &[who], 3, TimeSig::new(4, 4), 0, 120.0);
    crate::sample::put_bars(&mut s, 0, 0, 0, bars);
    a.open_score(s, None, true);
    a.ensure_layout();
    a
}
fn note(a: &App, bar: usize, i: usize) -> Elem {
    Elem::Note { staff: 0, bar, voice: 0, ev: a.s().cell(0, bar).voices[0][i].id, n: 0 }
}
fn pull(a: &mut App, which: u8, d: [f32; 2]) {
    let (base, l) = (a.score.clone().unwrap(), a.layout.clone());
    let h = a.handles().into_iter().find(|h| h.which == which).expect("a handle");
    a.pull_end(&base, &l, &h, h.page, [h.at[0] + d[0], h.at[1] + d[1]]);
    a.drag_done(&base);
    a.ensure_layout();
}
fn drawn(a: &App, f: impl Fn(&Item) -> bool) -> Vec<Item> {
    a.layout.pages.iter().flat_map(|p| p.items.iter()).filter(|i| f(i)).cloned().collect()
}

#[test]
fn two_notes_are_joined_by_a_glissando() {
    let mut a = open("violin", "c4:q e4:q g4:q c5:q");
    a.select(Sel::Items(vec![note(&a, 0, 1), note(&a, 0, 2)]));
    a.run("gliss.text");
    a.ensure_layout();
    let x = a.s().spans.last().unwrap().clone();
    assert_eq!((x.kind, x.t0, x.t1, x.text.as_str()), (SpanKind::GlissLine, Q, 2 * Q, "gliss."));
    let mine = |i: &Item| i.elem == Some(Elem::Span { id: x.id });
    assert!(drawn(&a, |i| mine(i) && matches!(&i.shape, Shape::Text { s, .. } if s == "gliss.")).len() == 1);
    let l = drawn(&a, |i| mine(i) && matches!(i.shape, Shape::Line { .. }))[0].bb;
    for h in a.handles() {
        assert!(h.at[1] > l[1] - 0.1 && h.at[1] < l[3] + 0.1, "the handles are on the line, not on the word: {h:?} {l:?}");
    }
    // Its ends go where they are pulled, a little further than the note as well.
    let sp = a.layout.sp;
    pull(&mut a, 1, [1.6 * sp, -2.0 * sp]);
    pull(&mut a, 0, [-0.8 * sp, 0.5 * sp]);
    let y = a.s().spans.last().unwrap().clone();
    assert_eq!((y.t0, y.t1), (Q, 2 * Q));
    assert!((y.bend.b[0] - 1.6).abs() < 0.05 && (y.bend.b[1] + 2.0).abs() < 0.05 && (y.bend.a[0] + 0.8).abs() < 0.05, "{:?}", y.bend);
    let t = crate::musicxml::export(a.s()).0;
    assert!(crate::musicxml::import(t.as_bytes()).unwrap().0.spans.iter().any(|x| x.text == "gliss."));
}
#[test]
fn a_slide_keeps_its_string_and_the_next_note_is_not_struck() {
    // From the second string to a note that would lie on the first.
    for (id, join) in [("gtr.slide.legato", Join::Slide), ("gtr.slide", Join::No)] {
        let mut a = open("guitar", "d4:q g4:q r:h");
        a.select(Sel::Items(vec![note(&a, 0, 0), note(&a, 0, 1)]));
        a.run(id);
        let v = a.s().cell(0, 0).voices[0].clone();
        assert!(v[0].notes[0].slide != Slide::No && v[1].notes[0].slide == Slide::No, "only the first of two slides");
        assert!(a.is_on(id));
        assert_eq!(v[0].notes[0].string, v[1].notes[0].string);
        assert!(v[0].notes[0].string.is_some());
        for full in [false, true] {
            let p = crate::perform::perform_as(a.s(), full);
            assert_eq!(p.hits[1].join, join, "{id}");
            assert!(p.hits[0].curve.iter().any(|c| c.1 > 4.9), "{id} {:?}", p.hits[0].curve);
            assert_eq!(p.hits[0].lane, p.hits[1].lane);
        }
        // Even where the tablature says another string.
        a.edit("s", |s| {
            let v = &mut s.cell_mut(0, 0).voices[0];
            (v[0].notes[0].string, v[1].notes[0].string) = (Some(3), Some(0));
        });
        let p = crate::perform::perform_as(a.s(), true);
        assert_eq!((p.hits[1].join, p.hits[1].lane), (join, p.hits[0].lane));
        a.ensure_layout();
        assert!(!drawn(&a, |i| matches!(i.elem, Some(Elem::Extra { what: What::Slide { .. }, .. }))).is_empty());
        a.run(id);
        assert!(!a.is_on(id));
    }
}
#[test]
fn a_note_written_after_a_slide_goes_on_its_string() {
    let mut a = open("guitar", "d4:q r:q r:h");
    a.edit("s", |s| s.cell_mut(0, 0).voices[0][0].notes[0].slide = Slide::Shift);
    a.caret = Some(crate::app::Caret { staff: 0, bar: 0, tick: Q, string: 0 });
    a.pen.dur = Dur::new(2, 0);
    a.write_notes(vec![Note::new(Pitch::from_midi(67, 0))], true);
    let v = &a.s().cell(0, 0).voices[0];
    assert!(v[1].notes[0].string.is_some());
    assert_eq!(v[0].notes[0].string, v[1].notes[0].string);
}
#[test]
fn slides_are_grabbed_and_resized() {
    let mut a = open("guitar", "d4:q g4:q r:h");
    a.edit("s", |s| {
        let n = &mut s.cell_mut(0, 0).voices[0][0].notes[0];
        (n.slide, n.slide_in, n.slide_out) = (Slide::Shift, 1, 0);
        s.cell_mut(0, 0).voices[0][1].notes[0].slide_out = -1;
    });
    a.ensure_layout();
    let sp = a.layout.sp;
    let mut all: Vec<Elem> = drawn(&a, |i| matches!(i.elem, Some(Elem::Extra { what: What::Slide { .. }, .. }))).iter().filter_map(|i| i.elem).collect();
    all.dedup();
    assert!(all.len() >= 3, "{all:?}");
    for e in all {
        a.select(Sel::Items(vec![e]));
        assert_eq!(a.handles().len(), 2, "{e:?}");
        let was = a.handles()[1].at;
        pull(&mut a, 1, [1.0 * sp, 0.5 * sp]);
        let now = a.handles()[1].at;
        assert!((now[0] - was[0] - sp).abs() < 0.3 * sp && now[1] - was[1] > 0.2 * sp, "{e:?} {was:?} {now:?}");
        a.run("page.reset");
        a.ensure_layout();
        assert!((a.handles()[1].at[0] - was[0]).abs() < 0.1 * sp, "{e:?} goes back");
        a.run("edit.delete");
        assert!(a.handles().is_empty(), "{e:?} can be deleted");
        // The same slide stands on the notation and on the tablature: both go, so bring it back.
        a.run("edit.undo");
        a.ensure_layout();
    }
}
#[test]
fn hairpins_come_from_nothing_and_go_there() {
    let mut a = open("violin", "c4:w | c4:q d4:q e4:h | c4:w");
    a.edit("d", |s| crate::act::put_mark(s, 0, 0, Mark { id: new_id(), tick: 0, kind: MarkKind::Dynamic("f".into()), dx: 0.0, dy: 0.0, look: Default::default() }));
    a.select(Sel::Items(vec![note(&a, 0, 0)]));
    a.run("niente.in");
    a.select(Sel::Items(vec![note(&a, 1, 0), note(&a, 1, 1), note(&a, 1, 2)]));
    a.run("niente.out");
    a.ensure_layout();
    assert!(a.s().spans.iter().all(|x| x.niente()) && a.s().spans.len() == 2);
    let p = crate::perform::perform_as(a.s(), true);
    let swell = &p.hits[0].manner.swell;
    assert!(swell[0].1 < 0.01 && swell.last().unwrap().1 > 0.6, "{swell:?}");
    let swell = &p.hits[3].manner.swell;
    assert!(swell[0].1 > 0.1 && swell.last().unwrap().1 < 0.05, "{swell:?}");
    assert!(p.hits[4].vel > 0.6, "after silence it goes on as before");
    // Without swells inside a note it is still heard.
    let p = crate::perform::perform(a.s());
    assert!(p.hits[0].vel > 0.25 && p.hits[3].vel > 0.1);
    let t = crate::musicxml::export(a.s()).0;
    assert!(t.matches("niente=\"yes\"").count() == 2);
    assert_eq!(crate::musicxml::import(t.as_bytes()).unwrap().0.spans.iter().filter(|x| x.niente()).count(), 2);
    let id = a.s().spans[0].id;
    a.select(Sel::Items(vec![Elem::Span { id }]));
    a.run("niente.in");
    assert!(!a.s().spans[0].niente(), "the ring comes off again");
}
#[test]
fn a_sign_stands_for_the_chord_before() {
    let mut a = open("violin", "c4:q e4:q g4:q c5:q");
    for (i, id) in [(0, None), (2, Some("chord.same"))] {
        a.select(Sel::Items(vec![note(&a, 0, i)]));
        match id {
            Some(id) => { a.run(id); }
            None => a.add_mark(MarkKind::Chord("Am7".into()))
        }
    }
    a.ensure_layout();
    let m = a.s().cell(0, 0).marks.iter().find(|m| m.kind == MarkKind::Chord("%".into())).expect("the sign").clone();
    assert_eq!(m.tick, 2 * Q);
    let ink = drawn(&a, |i| i.elem == Some(Elem::Mark { staff: 0, bar: 0, id: m.id }));
    assert_eq!(ink.len(), 3, "a stroke and two dots");
    assert!(ink.iter().all(|i| matches!(i.shape, Shape::Poly(_))));
    a.select(Sel::Items(vec![Elem::Mark { staff: 0, bar: 0, id: m.id }]));
    assert!(a.describe().contains("Repeat of the chord"), "{}", a.describe());
    // It stays what it is when the music moves, and in other programs.
    a.select(Sel::Range(crate::app::Range { s0: 0, s1: 0, a: (0, 0), b: (1, 0) }));
    a.run("pitch.up");
    assert!(a.s().cell(0, 0).marks.iter().any(|m| m.kind == MarkKind::Chord("%".into())));
    let t = crate::musicxml::export(a.s()).0;
    let s = crate::musicxml::import(t.as_bytes()).unwrap().0;
    assert_eq!(s.cell(0, 0).marks.iter().filter(|m| m.kind == MarkKind::Chord("%".into())).count(), 1);
}
#[test]
fn only_the_selected_staves_are_played() {
    let mut a = App::new(Prefs::default(), true);
    a.open_score(crate::edit::blank("t", "", &["violin", "viola", "cello"], 2, TimeSig::new(4, 4), 0, 120.0), None, true);
    let pick = |a: &mut App, s0, s1| {
        a.select(Sel::Range(crate::app::Range { s0, s1, a: (0, 0), b: (1, 0) }));
        a.picked_players()
    };
    assert_eq!(pick(&mut a, 1, 1), Some(vec![1]));
    assert_eq!(pick(&mut a, 1, 2), Some(vec![1, 2]));
    assert_eq!(pick(&mut a, 0, 2), None, "everyone");
    a.select(Sel::None);
    assert_eq!(a.picked_players(), None);
    // The mixer, and so an exported recording, stays as it was.
    pick(&mut a, 1, 1);
    a.play_at(0.0);
    assert!(a.channels().iter().all(|c| c.gain > 0.0));
    assert!(a.s().players.iter().all(|p| !p.solo));
}
#[test]
fn a_glissando_goes_from_number_to_number_on_the_tablature() {
    // From the second string to the first, as in Jessika's picture.
    let mut a = open("guitar", "d5:q a5:q r:h");
    a.edit("s", |s| {
        let v = &mut s.cell_mut(0, 0).voices[0];
        (v[0].notes[0].string, v[1].notes[0].string) = (Some(1), Some(0));
    });
    a.select(Sel::Items(vec![note(&a, 0, 0), note(&a, 0, 1)]));
    a.run("gliss.text");
    a.ensure_layout();
    let id = a.s().spans.last().unwrap().id;
    let st = a.layout.pages[0].systems[0].staves.iter().find(|q| a.s().staves[q.ix].kind == StaffKind::Tab).copied().unwrap();
    let lines = |a: &App| drawn(a, |i| i.elem == Some(Elem::Span { id }) && matches!(i.shape, Shape::Line { .. }) && i.bb[3] > st.y - 1.0);
    let l = lines(&a);
    assert_eq!(l.len(), 1);
    let Shape::Line { a: p, b: q, .. } = l[0].shape else { unreachable!() };
    let string = |n: f32| st.y + n * st.sp * st.gap;
    assert!((p[1] - string(1.0)).abs() < 0.05 && (q[1] - string(0.0)).abs() < 0.05, "{p:?} {q:?}");
    // The word stands once, over the notation and not between the strings.
    let words = drawn(&a, |i| matches!(&i.shape, Shape::Text { s, .. } if s == "gliss."));
    assert!(words.len() == 1 && words[0].bb[3] < st.y);
    // Its ends on the tablature are pulled by themselves.
    assert_eq!(a.handles().len(), 4);
    let sp = a.layout.sp;
    pull(&mut a, 4, [0.5 * sp, 1.0 * sp]);
    let Shape::Line { b: r, .. } = lines(&a)[0].shape else { unreachable!() };
    assert!((r[1] - q[1] - sp).abs() < 0.05 && (r[0] - q[0] - 0.5 * sp).abs() < 0.05);
    assert_eq!(a.s().spans.last().unwrap().bend.b, [0.0; 2]);
    // Without the notation the word stands over the strings.
    let p = a.s().players[0].id;
    a.edit("v", |s| s.set_fret_view(p, FretView::Tab));
    a.ensure_layout();
    let st = a.layout.pages[0].systems[0].staves[0];
    let words = drawn(&a, |i| matches!(&i.shape, Shape::Text { s, .. } if s == "gliss."));
    assert!(words.len() == 1 && words[0].bb[3] < st.y);
}
#[test]
fn bends_and_dotted_slurs_are_things_of_their_own() {
    let mut a = open("guitar", "d5:q a4:q b4:q c5:q");
    a.edit("s", |s| {
        let v = &mut s.cell_mut(0, 0).voices[0];
        v[0].notes[0].bend = Curve::up(2.0);
        for n in &mut v[1..] {
            n.notes[0].string = Some(1);
        }
        (v[1].notes[0].hopo, v[2].notes[0].hopo) = (true, true);
    });
    a.ensure_layout();
    let sp = a.layout.sp;
    let kinds = |a: &App| {
        let mut v: Vec<Elem> = drawn(a, |i| matches!(i.elem, Some(Elem::Extra { what: What::Bend { .. } | What::Hopo { .. }, .. }))).iter().filter_map(|i| i.elem).collect();
        v.sort_by_key(|e| format!("{e:?}"));
        v.dedup();
        v
    };
    let all = kinds(&a);
    assert_eq!(all.len(), 4, "a bend and a slur on the tablature and on the notation: {all:?}");
    for e in all {
        let Elem::Extra { what, ev, .. } = e else { unreachable!() };
        a.select(Sel::Items(vec![e]));
        a.ensure_layout();
        let was = a.handles();
        assert_eq!(was.len(), 2, "{e:?}");
        let bend = matches!(what, What::Bend { .. });
        let d = [0.8 * sp, if bend { -1.0 } else { 0.5 } * sp];
        pull(&mut a, 1, d);
        let now = a.handles();
        for k in 0..2 {
            // A higher bend on the first system moves the staff down.
            let staff = if bend && k == 1 { now[0].at[1] - was[0].at[1] } else { 0.0 };
            assert!((now[1].at[k] - was[1].at[k] - staff - d[k]).abs() < 0.3 * sp, "{e:?} {was:?} {now:?}");
            assert!((now[0].at[k] - was[0].at[k] - staff).abs() < 0.1 * sp, "the other end stays {e:?}");
        }
        a.shift_items(0.7, -0.6);
        a.ensure_layout();
        let far = a.handles();
        assert!((far[0].at[0] - now[0].at[0] - 0.7 * sp).abs() < 0.05 * sp && (far[0].at[1] - now[0].at[1] + 0.6 * sp).abs() < 0.05 * sp, "{e:?}");
        assert!(a.s().cell(0, 0).voices[0].iter().all(|e| (e.dx, e.dy) == (0.0, 0.0)), "the note stays where it is");
        a.run("page.reset");
        a.ensure_layout();
        assert!((a.handles()[1].at[0] - was[1].at[0]).abs() < 0.05 * sp);
        let notes = a.s().cell(0, 0).voices[0].iter().map(|e| e.notes[0].pitch).collect::<Vec<_>>();
        a.run("edit.delete");
        let v = &a.s().cell(0, 0).voices[0];
        assert_eq!(v.iter().filter(|e| !e.is_rest()).map(|e| e.notes[0].pitch).collect::<Vec<_>>(), notes, "the notes are still there");
        assert!(if bend { v.iter().find(|e| e.id == ev).unwrap().notes[0].bend.is_empty() } else { v.iter().all(|e| !e.notes[0].hopo) });
        a.run("edit.undo");
        a.ensure_layout();
    }
}
