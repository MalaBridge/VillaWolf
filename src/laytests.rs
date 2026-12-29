//! Checks of "Organise layout" and of copying layouts.
use crate::app::*;
use crate::copylayout::Pages;
use crate::draw::Elem;
use crate::edit::*;
use crate::engrave::*;
use crate::model::*;
use crate::{files, sample};

fn app(s: Score) -> App {
    let mut a = App::new(Prefs::default(), true);
    a.open_score(s, None, true);
    a.ensure_layout();
    a
}
fn quarters(players: &[&'static str], n: usize, bar: &str) -> Score {
    let mut s = blank("t", "", players, n, TimeSig::new(4, 4), 0, 100.0);
    let staves = s.staves.len();
    (0..staves).for_each(|st| (0..n).for_each(|b| {
        // Something that sits inside the staff in either clef.
        let bar = if s.staves[st].clef == Clef::Bass { bar.replace('5', "3") } else { bar.into() };
        sample::put_bars(&mut s, st, b, 0, &bar)
    }));
    s
}
fn lines(a: &mut App) -> Vec<usize> {
    a.ensure_layout();
    a.layout.pages.iter().flat_map(|p| &p.systems).map(|y| y.b1 - y.b0).collect()
}
fn per_page(a: &mut App) -> Vec<Vec<usize>> {
    a.ensure_layout();
    a.layout.pages.iter().map(|p| p.systems.iter().map(|y| y.b1 - y.b0).collect()).collect()
}
fn dynamic(s: &mut Score, staff: usize, bar: usize, dy: f32) -> Id {
    let id = new_id();
    s.cell_mut(staff, bar).marks.push(Mark { id, tick: 0, kind: MarkKind::Dynamic("mf".into()), dx: 0.0, dy, look: Default::default() });
    id
}
fn gaps(y: &Sys) -> Vec<f32> {
    y.staves.windows(2).map(|w| (w[1].y - w[0].y - w[0].height()) / w[0].sp).collect()
}

#[test]
fn organise_gives_whole_phrases_and_undoes_in_one_step() {
    let mut a = app(quarters(&["flute"], 32, "c5:q d5:q e5:q f5:q"));
    let was = lines(&mut a);
    a.edit("w", |s| (3..7).for_each(|b| s.bar_mut(b).stretch = 3.0));
    a.select(Sel::None);
    a.run("page.organise");
    let now = lines(&mut a);
    assert!(now.iter().all(|n| *n == 4), "{was:?} became {now:?}");
    assert!(a.s().bars.iter().all(|b| b.stretch == 1.0));
    a.undo();
    assert_eq!(a.s().bars[4].stretch, 3.0);
    assert!(a.setup().neat.is_empty());
}
#[test]
fn organise_keeps_locked_lines() {
    let mut a = app(quarters(&["flute"], 24, "c5:q d5:q e5:q f5:q"));
    a.edit_setup("b", |p| p.breaks.extend([(4, Break::System), (9, Break::System)]));
    a.edit("w", |s| (s.bar_mut(6).stretch, s.bar_mut(15).stretch) = (1.3, 1.3));
    a.run("page.organise");
    let now = lines(&mut a);
    assert_eq!(now[..2], [5, 5], "{now:?}");
    assert_eq!((a.s().bars[6].stretch, a.s().bars[15].stretch), (1.3, 1.0));
}
#[test]
fn organise_a_passage_leaves_the_rest() {
    let mut a = app(quarters(&["flute"], 60, "c5:e d5:e e5:e f5:e c5:e d5:e e5:e f5:e"));
    let was = lines(&mut a);
    let (b0, b1) = (was[0], was[0] + was[1] + was[2]);
    a.select(Sel::Range(Range { s0: 0, s1: 0, a: (b0 + 1, 0), b: (b1 - 1, 0) }));
    a.run("page.organise");
    let now = lines(&mut a);
    assert_eq!(now[0], was[0], "{was:?} became {now:?}");
    assert!((b0..b1).all(|b| a.setup().neat.contains(&b)) && a.setup().neat.len() == b1 - b0);
    let mut at = 0;
    assert!(now.iter().any(|n| { at += n; at == b1 }), "the passage ends where a line ends: {now:?}");
}
#[test]
fn organised_air_goes_between_families_and_systems() {
    let mut a = app(quarters(&["violin", "piano"], 16, "c5:q d5:q e5:q f5:q"));
    a.run("page.organise");
    a.ensure_layout();
    let l = a.layout.clone();
    let y = &l.pages[0].systems[0];
    // The piano stands above the violin.
    let g = gaps(y);
    assert!(g[1] > g[0] + 1.5, "inside the piano {} and from piano to violin {}", g[0], g[1]);
    if let Some(z) = l.pages[0].systems.get(1) {
        let q = y.staves.last().unwrap();
        assert!((z.staves[0].y - q.y - q.height()) / l.sp > g[1] + 2.0);
    }
}
#[test]
fn organised_dynamics_stand_between_the_staves_of_a_piano() {
    let mut s = quarters(&["piano"], 8, "c5:q d5:q e5:q f5:q");
    let ids = [dynamic(&mut s, 0, 0, 3.0), dynamic(&mut s, 0, 1, 0.0), dynamic(&mut s, 0, 2, -1.0)];
    let mut a = app(s);
    a.run("page.organise");
    a.ensure_layout();
    let l = a.layout.clone();
    let y = &l.pages[0].systems[0];
    let at: Vec<f32> = ids.iter().zip(0..).map(|(id, bar)| {
        let e = Elem::Mark { staff: 0, bar, id: *id };
        let i = l.pages[0].items.iter().find(|i| i.elem == Some(e)).unwrap();
        (i.bb[1] + i.bb[3]) / 2.0
    }).collect();
    assert!((at[0] - at[1]).abs() < 0.05 && (at[1] - at[2]).abs() < 0.05, "{at:?}");
    let (up, low) = (y.staves[0].y + y.staves[0].height(), y.staves[1].y);
    assert!((at[0] - (up + low) / 2.0).abs() < l.sp * 0.8, "{at:?} between {up} and {low}");
}
#[test]
fn a_page_hands_its_lines_on() {
    let mut a = app(quarters(&["flute", "cello"], 120, "c5:q d5:q e5:q f5:q"));
    a.edit_setup("b", |p| p.breaks.extend([(2, Break::System), (6, Break::System), (9, Break::System), (13, Break::Page)]));
    let id = a.s().staves[1].id;
    a.edit_setup("g", |p| { p.gaps.insert(3, [(id, 4.0)].into()); });
    let was = per_page(&mut a);
    assert_eq!(was[0], [3, 4, 3, 4]);
    a.copy_page(0, Pages::After);
    let now = per_page(&mut a);
    assert!(now[1..now.len() - 1].iter().all(|p| *p == [3, 4, 3, 4]), "{now:?}");
    a.ensure_layout();
    let g: Vec<f32> = a.layout.pages[1].systems.iter().map(|y| gaps(y)[0]).collect();
    assert!((g[1] - g[0] - 4.0).abs() < 0.3, "{g:?}");
    a.undo();
    assert_eq!(per_page(&mut a), was);
    a.copy_page(0, Pages::One(2));
    let one = per_page(&mut a);
    assert_eq!((&one[0], &one[2][..]), (&was[0], &[3, 4, 3, 4][..]), "{one:?}");
    assert_eq!(one[1], was[1], "{one:?}");
}
#[test]
fn a_copied_page_stays_as_it_is() {
    let mut a = app(quarters(&["violin", "piano"], 90, "c5:e d5:e e5:e f5:e c5:e d5:e e5:e f5:e"));
    a.run("page.organise");
    a.ensure_layout();
    assert!(a.layout.pages.len() > 3);
    let look = |a: &App| -> Vec<(usize, usize, i32)> { a.layout.pages[1].systems.iter().map(|y| (y.b0, y.b1, (y.staves[0].y * 10.0) as i32)).collect() };
    let was = look(&a);
    for to in [Pages::After, Pages::Others] {
        a.copy_page(1, to);
        a.ensure_layout();
        assert_eq!(look(&a), was, "{to:?}");
        assert_eq!(lines(&mut a).iter().sum::<usize>(), 90);
        a.undo();
        a.ensure_layout();
    }
}
#[test]
fn denser_music_takes_fewer_bars_from_a_copied_page() {
    let mut s = quarters(&["flute"], 100, "c5:h d5:h");
    (50..100).for_each(|b| sample::put_bars(&mut s, 0, b, 0, "c5:s ".repeat(16).trim()));
    let mut a = app(s);
    a.copy_page(0, Pages::After);
    let l = lines(&mut a);
    assert_eq!(l.iter().sum::<usize>(), 100);
    assert!(*l.last().unwrap() < l[0], "{l:?}");
    a.ensure_layout();
    assert!(a.layout.pages.iter().flat_map(|p| &p.systems).all(|y| y.x1 <= a.setup().w - a.setup().margins[1] + 0.5));
}
#[test]
fn a_part_hands_its_layout_on() {
    let mut a = app(quarters(&["flute", "cello", "piano"], 40, "c5:q d5:q e5:q f5:q"));
    if a.s().parts.is_empty() {
        a.run("parts.make");
    }
    let ids: Vec<Id> = a.s().parts.iter().map(|p| p.id).collect();
    a.show(Showing::Part(ids[0]));
    a.edit_setup("x", |p| {
        (p.staff_mm, p.margins) = (7.6, [20.0; 4]);
        p.breaks.insert(5, Break::System);
    });
    a.copy_part(ids[0], &[ids[1]].into(), true);
    let part = |a: &App, i: usize| a.s().parts[i].setup.clone();
    assert_eq!((part(&a, 1).staff_mm, part(&a, 1).margins, part(&a, 1).breaks.len()), (7.6, [20.0; 4], 1));
    assert_ne!(part(&a, 2).staff_mm, 7.6);
    a.copy_part(ids[0], &[ids[2]].into(), false);
    assert_eq!((part(&a, 2).staff_mm, part(&a, 2).breaks.len()), (7.6, 0));
}
#[test]
fn new_bars_stay_organised_and_come_back_from_disk() {
    let mut a = app(quarters(&["flute"], 20, "c5:q d5:q e5:q f5:q"));
    a.run("page.organise");
    a.edit("i", |s| s.insert_bars(5, 3));
    assert_eq!(a.setup().neat.len(), 23);
    a.edit("d", |s| s.delete_bars(0, 4));
    assert_eq!(a.setup().neat.len(), 19);
    let dir = std::env::temp_dir().join(format!("villawolf-lay-{}.vwolf", std::process::id()));
    std::fs::write(&dir, files::to_text(a.s())).unwrap();
    assert_eq!(files::load(&dir).unwrap().setup, a.s().setup);
    let _ = std::fs::remove_file(dir);
}
/// Before and after, on scores that are not in the repository:
/// `VILLAWOLF_SCORES=folder cargo test before_and_after -- --ignored`
#[test]
#[ignore]
fn before_and_after() {
    std::fs::create_dir_all("shots").unwrap();
    let dir = std::env::var("VILLAWOLF_SCORES").expect("a folder of scores");
    let mut all: Vec<(String, Score)> = vec![("sample".into(), sample::sample())];
    for f in std::fs::read_dir(dir).unwrap().flatten().map(|f| f.path()) {
        if matches!(f.extension().and_then(|e| e.to_str()), Some("musicxml" | "vwolf")) {
            match files::load(&f).or_else(|e| crate::musicxml::import(&std::fs::read(&f).unwrap()).map(|x| x.0).map_err(|_| e)) {
                Ok(s) => all.push((f.file_name().unwrap().to_string_lossy().replace([' ', '.'], "-"), s)),
                Err(e) => println!("{}: {e}", f.display()),
            }
        }
    }
    parallel(all.len(), |i| {
        let (name, s) = &all[i];
        let mut a = app(s.clone());
        for step in ["before", "after", "free"] {
            if step == "free" {
                a.run("page.unlock");
            }
            if step == "after" {
                a.run("page.organise");
            }
            println!("{name} {step}: {:?} {}", per_page(&mut a), a.layout.sp * 4.0);
            for (k, p) in a.layout.pages.iter().enumerate().take(3) {
                std::fs::write(format!("shots/org-{name}-{}-{step}.png", k + 1), files::png(p, 80.0).unwrap()).unwrap();
            }
        }
    });
}
