//! The look of an imported MusicXML score: distances, line thickness, stems, beams, colours and
//! moved objects. Notes and rhythm are read in `musicxml`; this keeps what the engraver decided.

use crate::engrave::{analyse, StaffBar};
use crate::model::*;
use roxmltree::Node;
use std::collections::{BTreeMap, HashMap};

pub type Said = BTreeMap<&'static str, usize>;
pub fn say(said: &mut Said, what: &'static str) {
    *said.entry(what).or_default() += 1;
}

fn kid<'a, 'i>(n: Node<'a, 'i>, t: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.has_tag_name(t))
}
fn value(n: Node) -> Option<f32> {
    n.text()?.trim().parse::<f32>().ok().filter(|v| v.is_finite())
}
fn attr(n: Node, a: &str) -> Option<f32> {
    n.attribute(a)?.trim().parse::<f32>().ok().filter(|v| v.is_finite())
}

/// How far something was moved by hand, in staff spaces, down being positive.
pub fn moved(n: Node) -> (f32, f32) {
    let get = |a: &str| (attr(n, a).unwrap_or(0.0) / 10.0).clamp(-60.0, 60.0);
    (get("relative-x"), 0.0 - get("relative-y"))
}
/// The same, written out again.
pub fn moved_out(dx: f32, dy: f32) -> String {
    let one = |a: &str, v: f32| if v == 0.0 { String::new() } else { format!(" {a}=\"{}\"", (v * 1000.0).round() / 100.0) };
    one("relative-x", dx) + &one("relative-y", 0.0 - dy)
}

/// "#RRGGBB", or "#AARRGGBB". Black is the ordinary ink.
pub fn color(n: Node) -> Option<[u8; 3]> {
    let h = n.attribute("color")?.trim().strip_prefix('#')?;
    if !h.is_ascii() {
        return None;
    }
    let h = match h.len() {
        6 => h,
        8 => &h[2..],
        _ => return None,
    };
    let v = u32::from_str_radix(h, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8]).filter(|c| *c != [0; 3])
}

// ---------------------------------------------------------------- stems and beams

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Beam {
    /// First of its group.
    Start,
    /// Joined to the note before.
    On,
    /// No beam at all.
    Off,
}
#[derive(Clone, Copy, Default, Debug)]
pub struct Hint {
    pub stem: i8,
    pub beam: Option<Beam>,
}
#[derive(Default)]
pub struct Hints {
    pub looks: HashMap<Id, Hint>,
    /// Parts and bars where some notes found no place.
    pub lost: Vec<(String, usize)>,
}
impl Hints {
    /// One sentence that says where to look.
    pub fn missing(&self, s: &Score) -> Option<String> {
        let mut by: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (p, b) in &self.lost {
            let v = by.entry(p).or_default();
            if !v.contains(b) {
                v.push(*b);
            }
        }
        let list: Vec<String> = by.iter().map(|(p, b)| {
            let nums = b.iter().take(12).map(|x| crate::staffdraw::bar_number(s, x - 1)).collect::<Vec<_>>().join(", ");
            format!("{} bar {nums}{}", if p.is_empty() { "a part without a name," } else { p }, if b.len() > 12 { " and more" } else { "" })
        }).collect();
        (!list.is_empty()).then(|| format!("Some notes are missing because their rhythm can't be written here yet. Compare these with the original: {}.", list.join("; ")))
    }
}

pub fn hint(n: Node, beams: bool) -> Hint {
    let stem = match kid(n, "stem").and_then(|x| x.text()).map(|t| t.trim()) {
        Some("up") => 1,
        Some("down") => -1,
        _ => 0,
    };
    let first = n.children().find(|c| c.has_tag_name("beam") && c.attribute("number").unwrap_or("1") == "1");
    let beam = beams.then(|| match first.and_then(|b| b.text()).map(|t| t.trim()) {
        Some("begin") => Beam::Start,
        Some("continue" | "end") => Beam::On,
        _ => Beam::Off,
    });
    Hint { stem, beam }
}

/// Every chord of a voice in a bar: its id, whether it joins the one before, and whether it has a beam.
fn beamed(b: &StaffBar, v: usize) -> Vec<(Id, i8, bool, bool)> {
    let row: Vec<_> = b.chords.iter().filter(|c| c.v == v).collect();
    row.iter()
        .enumerate()
        .filter(|(_, c)| !c.ev.is_rest())
        .map(|(i, c)| (c.ev.id, c.ev.dur.base, c.beam.is_some() && i > 0 && row[i - 1].beam == c.beam, c.beam.is_some()))
        .collect()
}

/// Writers of MusicXML spell out every stem and beam. Only the ones that differ from what
/// VillaWolf would draw are kept as choices, so the rest still follows later edits.
pub fn apply(s: &mut Score, hints: &HashMap<Id, Hint>, said: &mut Said) {
    let staves: Vec<usize> = (0..s.staves.len()).filter(|&i| s.staves[i].kind != StaffKind::Tab && s.staves[i].mirror.is_none()).collect();
    for &st in &staves {
        // One change can regroup the notes after it, so look again until nothing moves.
        for _ in 0..4 {
            let mut todo: Vec<(usize, usize, Id, BeamMode)> = vec![];
            for (b, bar) in analyse(s, st).iter().enumerate() {
                for v in 0..4 {
                    for (id, base, joined, has) in beamed(bar, v) {
                        let Some(want) = hints.get(&id).and_then(|h| h.beam).filter(|_| base >= 3) else { continue };
                        let mode = match want {
                            Beam::Start if joined => BeamMode::Break,
                            Beam::On if !joined => BeamMode::Join,
                            Beam::Off if has => BeamMode::None,
                            _ => continue,
                        };
                        todo.push((b, v, id, mode));
                    }
                }
            }
            let mut moved = false;
            for (b, v, id, mode) in todo {
                if let Some(e) = s.event_mut(st, b, v, id).filter(|e| e.beam != mode) {
                    e.beam = mode;
                    moved = true;
                }
            }
            if !moved {
                break;
            }
        }
        // A join that can't be drawn, over a rest or a bar line, is no use as a setting.
        let mut undo: Vec<(usize, usize, Id)> = vec![];
        let mut stems: Vec<(usize, usize, Id, i8)> = vec![];
        for (b, bar) in analyse(s, st).iter().enumerate() {
            for v in 0..4 {
                undo.extend(beamed(bar, v).into_iter().filter(|x| x.1 >= 3 && !x.2 && hints.get(&x.0).and_then(|h| h.beam) == Some(Beam::On)).map(|x| (b, v, x.0)));
                let row: Vec<_> = bar.chords.iter().filter(|c| c.v == v && !c.ev.is_rest() && c.ev.slash == Slash::No && c.ev.dur.base >= 1).collect();
                let want = |id: Id| hints.get(&id).map_or(0, |h| h.stem);
                for c in &row {
                    let w = want(c.ev.id);
                    if w == 0 || (w > 0) == c.up {
                        continue;
                    }
                    // A beam has one side here; stems on both sides of it can't be kept.
                    if c.beam.is_some() && row.iter().any(|x| x.beam == c.beam && want(x.ev.id) != w) {
                        say(said, "Beams with stems on both sides were drawn on one side");
                        continue;
                    }
                    stems.push((b, v, c.ev.id, w));
                }
            }
        }
        for (b, v, id) in undo {
            say(said, "Beams that run over a rest or a bar line were divided");
            if let Some(e) = s.event_mut(st, b, v, id) {
                e.beam = BeamMode::Auto;
            }
        }
        for (b, v, id, w) in stems {
            if let Some(e) = s.event_mut(st, b, v, id) {
                e.stem = w;
            }
        }
    }
}

// ---------------------------------------------------------------- distances and thickness

/// The value that most of the systems use; the first one wins a draw.
fn usual(v: &[f32]) -> Option<f32> {
    let n = |x: f32| v.iter().filter(|y| (**y - x).abs() < 0.5).count();
    let most = v.iter().map(|x| n(*x)).max()?;
    v.iter().copied().find(|x| n(*x) == most)
}

/// Distances between staves and systems, staff sizes and line thickness.
/// `firsts` holds the first staff of every part and how many staves it has.
pub fn layout(s: &mut Score, root: Node, parts: &[Node], firsts: &[(usize, usize)], said: &mut Said) {
    let defaults = kid(root, "defaults");
    let scale = defaults.and_then(|d| kid(d, "scaling"));
    let mm = scale.and_then(|x| kid(x, "millimeters")).and_then(value);
    let te = scale.and_then(|x| kid(x, "tenths")).and_then(value);
    // Tenths to staff spaces: ten to a space, unless the staff had to be resized on the way in.
    let k = match (mm, te) {
        (Some(mm), Some(te)) if mm > 0.0 && te > 0.0 => mm / te / (s.setup.staff_mm / 4.0),
        _ => 0.1,
    };
    let prints: Vec<Vec<Node>> = parts.iter().map(|p| p.children().filter(|m| m.has_tag_name("measure")).flat_map(|m| m.children().filter(|c| c.has_tag_name("print"))).collect()).collect();
    let dist = |n: Node| kid(n, "staff-distance").and_then(value);
    let common: Option<f32> = defaults.and_then(|d| d.children().find(|c| c.has_tag_name("staff-layout"))).and_then(dist);

    let mut gaps: Vec<Option<f32>> = vec![None; s.staves.len()];
    let mut uneven = false;
    for (p, &(base, n)) in prints.iter().zip(firsts) {
        for q in 0..n {
            if base + q == 0 {
                continue;
            }
            let is = |c: &Node| c.has_tag_name("staff-layout") && c.attribute("number").unwrap_or("1") == (q + 1).to_string();
            let all: Vec<f32> = p.iter().flat_map(|x| x.children().filter(is)).filter_map(dist).collect();
            uneven |= all.iter().any(|x| (x - all[0]).abs() > 1.0);
            let own = defaults.and_then(|d| d.children().find(is)).and_then(dist);
            gaps[base + q] = usual(&all).or(own).or(common);
        }
    }
    let known: Vec<f32> = gaps.iter().flatten().copied().collect();
    if let Some(u) = usual(&known) {
        s.setup.staff_gap = (u * k).clamp(1.0, 30.0);
        for (i, g) in gaps.iter().enumerate() {
            if let Some(g) = g {
                let extra = (g * k).clamp(1.0, 60.0) - s.setup.staff_gap;
                s.staves[i].extra_gap = if extra.abs() < 0.05 { 0.0 } else { extra };
            }
        }
    }
    let sys = |n: Node| kid(n, "system-layout").and_then(|x| kid(x, "system-distance")).and_then(value);
    let all: Vec<f32> = prints.first().into_iter().flatten().filter_map(|n| sys(*n)).collect();
    uneven |= all.iter().any(|x| (x - all[0]).abs() > 1.0);
    if let Some(v) = usual(&all).or_else(|| defaults.and_then(sys)) {
        s.setup.system_gap = (v * k).clamp(1.0, 60.0);
    }
    if uneven {
        say(said, "Distances between staves or systems that differ from page to page were set to the most common one");
    }

    for (part, &(base, n)) in parts.iter().zip(firsts) {
        for d in part.descendants().filter(|c| c.has_tag_name("staff-details")) {
            let q = d.attribute("number").and_then(|x| x.parse::<usize>().ok()).unwrap_or(1).max(1) - 1;
            if q >= n {
                continue;
            }
            if let Some(z) = kid(d, "staff-size") {
                let v = attr(z, "scaling").or_else(|| value(z)).unwrap_or(100.0);
                if s.staves[base + q].size == 1.0 && v > 0.0 {
                    s.staves[base + q].size = (v / 100.0).clamp(0.4, 1.6);
                }
            }
            // Writers mark a staff like this on the systems where it is empty and left out.
            if d.attribute("print-object") == Some("no") {
                s.setup.hide_empty = true;
            }
        }
    }
    if parts.iter().any(|p| p.descendants().any(|c| c.has_tag_name("multiple-rest"))) {
        s.setup.multirest = true;
    }
    for l in defaults.and_then(|d| kid(d, "appearance")).into_iter().flat_map(|a| a.children().filter(|c| c.has_tag_name("line-width"))) {
        let Some(w) = value(l).filter(|w| *w > 0.0) else { continue };
        let w = w / 10.0;
        let y = &mut s.style;
        match l.attribute("type") {
            Some("stem") => y.stem_w = w.clamp(0.04, 0.4),
            Some("staff") => y.staff_line_w = w.clamp(0.04, 0.3),
            Some("light barline") => y.barline_w = w.clamp(0.04, 0.5),
            Some("beam") => y.beam_w = w.clamp(0.2, 0.9),
            Some("slur middle") => y.slur_w = w.clamp(0.08, 0.5),
            _ => {}
        }
    }
}

// ---------------------------------------------------------------- instruments

/// MusicXML's own names for sounds, and the instruments here that play them.
const SOUNDS: &[(&str, &[&str])] = &[
    ("wind.flutes.flute.piccolo", &["piccolo"]),
    ("wind.flutes.flute.alto", &["alto-flute"]),
    ("wind.flutes.flute", &["flute"]),
    ("wind.flutes.recorder", &["recorder"]),
    ("wind.reed.oboe", &["oboe"]),
    ("wind.reed.english-horn", &["cor-anglais"]),
    ("wind.reed.clarinet.bass", &["bass-clarinet"]),
    ("wind.reed.clarinet.bflat", &["clarinet-bb"]),
    ("wind.reed.clarinet.a", &["clarinet-a"]),
    ("wind.reed.clarinet.eflat", &["clarinet-eb"]),
    ("wind.reed.clarinet", &["clarinet-bb", "clarinet-a", "clarinet-eb"]),
    ("wind.reed.bassoon", &["bassoon"]),
    ("wind.reed.contrabassoon", &["contrabassoon"]),
    ("wind.reed.saxophone.soprano", &["soprano-sax"]),
    ("wind.reed.saxophone.alto", &["alto-sax"]),
    ("wind.reed.saxophone.tenor", &["tenor-sax"]),
    ("wind.reed.saxophone.baritone", &["baritone-sax"]),
    ("brass.french-horn", &["horn-f"]),
    ("brass.trumpet", &["trumpet-bb", "trumpet-c"]),
    ("brass.cornet.soprano", &["soprano-cornet"]),
    ("brass.cornet", &["cornet-bb"]),
    ("brass.flugelhorn", &["flugelhorn"]),
    ("brass.alto-horn", &["tenor-horn"]),
    ("brass.baritone-horn", &["baritone-horn"]),
    ("brass.trombone.bass", &["bass-trombone"]),
    ("brass.trombone", &["trombone"]),
    ("brass.euphonium", &["euphonium"]),
    ("brass.tuba", &["tuba"]),
    ("drum.timpani", &["timpani"]),
    ("drum.group.set", &["drum-kit"]),
    ("drum.snare-drum", &["snare"]),
    ("pitched-percussion.glockenspiel", &["glockenspiel"]),
    ("pitched-percussion.xylophone", &["xylophone"]),
    ("pitched-percussion.vibraphone", &["vibraphone"]),
    ("pitched-percussion.marimba", &["marimba"]),
    ("pitched-percussion.tubular-bells", &["tubular-bells"]),
    ("pluck.guitar.electric", &["electric-guitar"]),
    ("pluck.guitar", &["guitar"]),
    ("pluck.bass.electric", &["bass-guitar"]),
    ("pluck.bass.acoustic", &["upright-bass"]),
    ("pluck.ukulele", &["ukulele"]),
    ("pluck.banjo", &["banjo"]),
    ("pluck.mandolin", &["mandolin"]),
    ("pluck.harp", &["harp"]),
    ("voice.soprano", &["soprano"]),
    ("voice.mezzo-soprano", &["mezzo"]),
    ("voice.alto", &["alto"]),
    ("voice.tenor", &["tenor"]),
    ("voice.baritone", &["baritone"]),
    ("voice.bass", &["bass"]),
    ("voice.vocals", &["solo-voice"]),
    ("keyboard.piano.electric", &["electric-piano"]),
    ("keyboard.piano", &["piano"]),
    ("keyboard.harpsichord", &["harpsichord"]),
    ("keyboard.celesta", &["celesta"]),
    ("keyboard.organ", &["organ"]),
    ("keyboard.accordion", &["accordion"]),
    ("strings.violin", &["violin"]),
    ("strings.viola", &["viola"]),
    ("strings.cello", &["cello"]),
    ("strings.contrabass", &["double-bass"]),
    ("wind.pipes.bagpipes", &["bagpipe"]),
];

/// The instrument for a sound name, preferring the one that transposes the same way.
/// Names work in any language this way: "Flauta" and "Flöte" both say `wind.flutes.flute`.
pub fn by_sound(id: &str, trans: (i8, i8)) -> Option<&'static Def> {
    let id = id.trim();
    let within = |k: &str| id == k || id.strip_prefix(k).map_or(false, |r| r.starts_with('.'));
    let (_, keys) = SOUNDS.iter().filter(|(k, _)| within(k)).max_by_key(|(k, _)| k.len())?;
    keys.iter().filter_map(|k| def(k)).find(|d| d.trans == trans).or_else(|| keys.first().and_then(|k| def(k)))
}

// ---------------------------------------------------------------- metre

/// Beats of a time signature; "3+2" and several fractions in a row are added up.
pub fn metre(t: Node, said: &mut Said) -> Option<(u8, u8)> {
    let mut all: Vec<(u32, u32)> = vec![];
    let mut beats: Option<u32> = None;
    let mut sums = false;
    for c in t.children().filter(|c| c.is_element()) {
        let text = c.text().unwrap_or("").trim();
        if c.has_tag_name("beats") {
            sums |= text.contains('+');
            beats = Some(text.split('+').filter_map(|x| x.trim().parse::<u32>().ok()).filter(|x| *x < 200).sum());
        } else if c.has_tag_name("beat-type") {
            if let (Some(b), Ok(d)) = (beats.take(), text.parse::<u32>()) {
                if [1, 2, 4, 8, 16, 32].contains(&d) && b > 0 {
                    all.push((b, d));
                }
            }
        }
    }
    let den = all.iter().map(|x| x.1).max()?;
    let num: u32 = all.iter().map(|x| x.0 * (den / x.1)).sum();
    if sums || all.len() > 1 {
        say(said, "Time signatures made of several groups, such as 3+2, are shown as their sum");
    }
    (num < 100).then_some((num as u8, den as u8))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::musicxml;

    fn wrap(list: &str, defaults: &str, parts: &str) -> String {
        format!("<score-partwise version=\"4.0\">{defaults}<part-list>{list}</part-list>{parts}</score-partwise>")
    }
    fn part(name: &str, sound: &str) -> String {
        format!("<score-part id=\"P1\"><part-name>{name}</part-name><score-instrument id=\"I1\"><instrument-name>{name}</instrument-name><instrument-sound>{sound}</instrument-sound></score-instrument></score-part>")
    }
    fn eighth(step: &str, oct: u8, more: &str) -> String {
        format!("<note><pitch><step>{step}</step><octave>{oct}</octave></pitch><duration>1</duration><voice>1</voice><type>eighth</type>{more}</note>")
    }
    const HEAD: &str = "<attributes><divisions>2</divisions><key><fifths>0</fifths></key><time><beats>4</beats><beat-type>4</beat-type></time><clef><sign>G</sign><line>2</line></clef></attributes>";

    #[test]
    fn stems_and_beams_keep_only_real_choices() {
        // Beamed 3+3+2, against the usual 4+4; the last pair has its stems turned over.
        let kinds = ["begin", "continue", "end", "begin", "continue", "end", "begin", "end"];
        let notes: String = kinds.iter().enumerate().map(|(i, k)| eighth("E", 4, &format!("<stem>{}</stem><beam number=\"1\">{k}</beam>", if i > 5 { "down" } else { "up" }))).collect();
        let x = wrap(&part("Flute", "wind.flutes.flute"), "", &format!("<part id=\"P1\"><measure number=\"1\">{HEAD}{notes}</measure></part>"));
        let (s, _) = musicxml::import(x.as_bytes()).unwrap();
        let a = analyse(&s, 0);
        let g: Vec<_> = a[0].chords.iter().map(|c| c.beam).collect();
        assert_eq!(g, [0, 0, 0, 1, 1, 1, 2, 2].map(Some).to_vec());
        assert_eq!(a[0].chords.iter().map(|c| c.up).collect::<Vec<_>>(), [true, true, true, true, true, true, false, false]);
        let e = &s.cell(0, 0).voices[0];
        assert!(e[..6].iter().all(|e| e.stem == 0), "ordinary stems stay automatic");
        assert!(e[0].beam == BeamMode::Auto && e[1].beam == BeamMode::Auto);
    }
    #[test]
    fn a_file_without_beams_is_beamed_as_usual() {
        let notes = eighth("E", 4, "").repeat(8);
        let x = wrap(&part("Flute", ""), "", &format!("<part id=\"P1\"><measure number=\"1\">{HEAD}{notes}</measure></part>"));
        let (s, _) = musicxml::import(x.as_bytes()).unwrap();
        assert!(s.cell(0, 0).voices[0].iter().all(|e| e.beam == BeamMode::Auto && e.stem == 0));
    }
    #[test]
    fn page_layout_and_thickness_arrive() {
        let d = "<defaults><scaling><millimeters>6</millimeters><tenths>40</tenths></scaling><system-layout><system-distance>150</system-distance></system-layout><staff-layout><staff-distance>70</staff-distance></staff-layout><appearance><line-width type=\"stem\">1.5</line-width></appearance></defaults>";
        let at = HEAD.replace("<clef>", "<staves>2</staves><clef>");
        let body = format!("<part id=\"P1\"><measure number=\"1\"><print><staff-layout number=\"2\"><staff-distance>90</staff-distance></staff-layout></print>{at}</measure></part>");
        let (s, _) = musicxml::import(wrap(&part("Piano", "keyboard.piano"), d, &body).as_bytes()).unwrap();
        assert_eq!(s.setup.staff_mm, 6.0);
        assert!((s.setup.staff_gap - 9.0).abs() < 0.01 && (s.setup.system_gap - 15.0).abs() < 0.01);
        assert!((s.style.stem_w - 0.15).abs() < 0.001);
    }
    #[test]
    fn instruments_are_known_by_sound_in_any_language() {
        assert_eq!(by_sound("wind.reed.clarinet", (-2, -3)).unwrap().key, "clarinet-a");
        assert_eq!(by_sound("wind.reed.clarinetto", (0, 0)).map(|d| d.key), None);
        for (_, keys) in SOUNDS {
            assert!(keys.iter().all(|k| def(k).is_some()), "{keys:?}");
        }
        let x = wrap(&part("Contrabaixo", "strings.contrabass"), "", &format!("<part id=\"P1\"><measure number=\"1\">{HEAD}</measure></part>"));
        let (s, _) = musicxml::import(x.as_bytes()).unwrap();
        assert_eq!((s.players[0].instr.key.as_str(), s.players[0].instr.name.as_str()), ("double-bass", "Contrabaixo"));
    }
    #[test]
    fn an_instrument_change_in_the_middle_is_kept() {
        let list = "<score-part id=\"P1\"><part-name>Reed</part-name><score-instrument id=\"I1\"><instrument-name>Flute</instrument-name><instrument-sound>wind.flutes.flute</instrument-sound></score-instrument><score-instrument id=\"I2\"><instrument-name>Oboe</instrument-name><instrument-sound>wind.reed.oboe</instrument-sound></score-instrument></score-part>";
        let note = |i: &str| eighth("E", 5, "").replace("<voice>", &format!("<instrument id=\"{i}\"/><voice>")).repeat(8);
        let x = wrap(list, "", &format!("<part id=\"P1\"><measure number=\"1\">{HEAD}{}</measure><measure number=\"2\">{}</measure><measure number=\"3\">{}</measure></part>", note("I1"), note("I2"), note("I2")));
        let (s, _) = musicxml::import(x.as_bytes()).unwrap();
        assert_eq!((0..3).map(|b| s.instr_at(0, b).key.as_str()).collect::<Vec<_>>(), ["flute", "oboe", "oboe"]);
        assert!(s.cell(0, 2).instr.is_none(), "written once");
    }
    #[test]
    fn colour_place_and_metre() {
        let n = eighth("E", 5, "").replace("<note>", "<note color=\"#FFCC0000\">").repeat(5);
        let at = HEAD.replace("<beats>4</beats><beat-type>4</beat-type>", "<beats>3+2</beats><beat-type>8</beat-type>");
        let w = "<direction placement=\"above\"><direction-type><words relative-x=\"12\" relative-y=\"-25\">dolce</words></direction-type></direction>";
        let x = wrap(&part("Flute", ""), "", &format!("<part id=\"P1\"><measure number=\"1\">{at}{w}{n}</measure></part>"));
        let (s, notes) = musicxml::import(x.as_bytes()).unwrap();
        assert_eq!((s.time_at(0).num, s.time_at(0).den), (5, 8));
        assert!(notes.iter().any(|l| l.contains("3+2")), "{notes:?}");
        let c = s.cell(0, 0);
        assert!(c.voices[0].iter().all(|e| e.color == Some([0xCC, 0, 0])));
        assert!((c.marks[0].dx - 1.2).abs() < 0.001 && (c.marks[0].dy - 2.5).abs() < 0.001);
        // And out and in again.
        let (y, _) = musicxml::export(&s);
        let (t, _) = musicxml::import(y.as_bytes()).unwrap();
        assert!((t.cell(0, 0).marks[0].dy - 2.5).abs() < 0.001 && t.cell(0, 0).voices[0][0].color == Some([0xCC, 0, 0]));
        assert!((t.setup.staff_gap - s.setup.staff_gap).abs() < 0.01 && (t.setup.system_gap - s.setup.system_gap).abs() < 0.01);
    }
    #[test]
    fn voices_that_enter_inside_a_triplet_are_kept() {
        let n = |v: u8, step: &str| format!("<note><pitch><step>{step}</step><octave>4</octave></pitch><duration>2</duration><voice>{v}</voice><type>eighth</type><time-modification><actual-notes>3</actual-notes><normal-notes>2</normal-notes></time-modification></note>");
        let q = "<note><pitch><step>A</step><octave>4</octave></pitch><duration>6</duration><voice>1</voice><type>quarter</type></note>";
        let at = HEAD.replace("<divisions>2", "<divisions>6");
        let body = format!("{at}{}{}<forward><duration>2</duration></forward>{q}{q}{q}<backup><duration>20</duration></backup>{}", n(1, "G"), n(1, "A"), n(2, "C"));
        let x = wrap(&part("Flute", ""), "", &format!("<part id=\"P1\"><measure number=\"1\">{body}</measure></part>"));
        let (s, notes) = musicxml::import(x.as_bytes()).unwrap();
        assert_eq!(s.note_count(), 6, "{notes:?}");
        crate::edit::check_sums(&s).unwrap();
    }
    #[test]
    fn a_voice_that_enters_inside_a_group_keeps_its_last_note() {
        // Two groups of three written as one: the bass has the first two notes, this staff the other four.
        let n = |staff: u8, step: &str, end: &str| format!("<note><pitch><step>{step}</step><octave>4</octave></pitch><duration>1</duration><voice>1</voice><type>16th</type><time-modification><actual-notes>3</actual-notes><normal-notes>2</normal-notes></time-modification><staff>{staff}</staff>{end}</note>");
        let six = [n(2, "C", ""), n(2, "D", ""), n(1, "E", ""), n(1, "F", ""), n(1, "G", ""), n(1, "A", "<notations><tuplet type=\"stop\"/></notations>")].concat();
        let short = "<note><rest/><duration>6</duration><voice>1</voice><type>quarter</type><staff>1</staff></note>";
        let head = |len: &str| format!("<attributes><divisions>6</divisions><time><beats>{len}</beats><beat-type>4</beat-type></time><staves>2</staves></attributes>");
        let x = wrap(&part("Piano", ""), "", &format!("<part id=\"P1\"><measure number=\"0\" implicit=\"yes\">{}{short}</measure><measure number=\"1\">{six}{six}{six}{six}</measure></part>", head("4")));
        let (s, notes) = musicxml::import(x.as_bytes()).unwrap();
        assert_eq!(s.note_count(), 24, "{notes:?}");
        crate::edit::check_sums(&s).unwrap();
        // The report names bars as the page does, with a pickup bar left out of the count.
        let l = Hints { lost: vec![(String::new(), 2)], ..Default::default() };
        assert!(l.missing(&s).unwrap().contains("bar 1."));
    }
    #[test]
    fn a_tempo_written_with_a_note_symbol_is_a_tempo() {
        let d = |end: &str| format!("<direction><direction-type><words>Lively (</words><symbol>metNoteQuarterUp</symbol><symbol>metAugmentationDot</symbol><words>= 90{end}</words></direction-type></direction>");
        let read = |end: &str| {
            let x = wrap(&part("Flute", ""), "", &format!("<part id=\"P1\"><measure number=\"1\">{HEAD}{}{}</measure></part>", d(end), eighth("E", 5, "").repeat(8)));
            musicxml::import(x.as_bytes()).unwrap().0
        };
        let s = read(")");
        let t = &s.bars[0].tempos[0];
        assert_eq!((t.text.as_str(), t.beat, t.bpm, t.show_bpm), ("Lively", Dur::new(2, 1), 90.0, true));
        // Anything more than a plain number stays as text.
        assert!(read(" or so)").bars[0].tempos.iter().all(|t| !t.show_bpm));
    }
    #[test]
    fn words_typed_on_the_page_become_the_title_and_names() {
        let c = |x: i32, y: i32, size: i32, t: &str| format!("<credit page=\"1\"><credit-words default-x=\"{x}\" default-y=\"{y}\" font-size=\"{size}\">{t}</credit-words></credit>");
        let page = "<defaults><scaling><millimeters>7</millimeters><tenths>40</tenths></scaling><page-layout><page-height>1600</page-height><page-width>1200</page-width></page-layout></defaults>";
        let read = |typed: String| {
            let x = wrap(&part("Flute", ""), &format!("{page}{typed}"), &format!("<part id=\"P1\"><measure number=\"1\">{HEAD}{}</measure></part>", eighth("E", 5, "").repeat(8)));
            musicxml::import(x.as_bytes()).unwrap()
        };
        let all = [c(1100, 1550, 11, "1"), c(600, 1450, 14, "Aria"), c(600, 1520, 24, "Ich habe genug"), c(1100, 1400, 12, "J. S. Bach"), c(100, 1400, 12, "Oboe"), c(100, 60, 9, "© 1999 Someone")].concat();
        let (s, notes) = read(all.clone());
        let m = &s.meta;
        assert_eq!((&*m.title, &*m.subtitle, &*m.composer, &*m.copyright), ("Ich habe genug", "Aria", "J. S. Bach", "© 1999 Someone"));
        // Nothing is dropped in silence, and page numbers aren't worth a word.
        assert!(notes.iter().any(|l| l.contains("“Oboe”") && !l.contains("“1”")), "{notes:?}");
        // A title the file names itself wins.
        let (s, _) = read(format!("<credit page=\"1\"><credit-type>title</credit-type><credit-words>Named</credit-words></credit>{all}"));
        assert_eq!(s.meta.title, "Named");
        // Both on one text block.
        let (s, _) = read(c(600, 1520, 24, "Cantata 82\nIch habe genug"));
        assert_eq!((&*s.meta.title, &*s.meta.subtitle), ("Cantata 82", "Ich habe genug"));
        // The composer on the top line.
        let (s, _) = read(c(600, 1520, 24, "Johann Sebastian Bach\n\nCantata\n\nIch habe genug"));
        assert_eq!((&*s.meta.title, &*s.meta.composer), ("Cantata Ich habe genug", "Johann Sebastian Bach"));
    }
    #[test]
    fn later_movements_keep_their_words() {
        let bar = |n: i32, head: &str, v: &[(i32, &str)]| {
            let l: String = v.iter().map(|(k, f)| format!("<lyric number=\"{k}\"><text font-family=\"{f}\">v{k}</text></lyric>")).collect();
            format!("<measure number=\"{n}\">{head}{}</measure>", eighth("E", 5, &l).repeat(8))
        };
        let t = "Times";
        let bars = [bar(1, HEAD, &[(1, t), (2, t)]), bar(2, "", &[(6, t), (7, t), (40, "Eisenach-l, text")]), bar(3, "", &[(1, t), (2, t), (3, t), (4, t), (9, t)])].concat();
        let (s, notes) = musicxml::import(wrap(&part("Flute", ""), "", &format!("<part id=\"P1\">{bars}</part>")).as_bytes()).unwrap();
        let words = |b: usize| s.cell(0, b).voices[0][0].lyrics.iter().map(|l| (l.verse, l.text.clone())).collect::<Vec<_>>();
        // Lines 1 and 2 also have words later on, so 6 and 7 go below them.
        assert_eq!(words(0), [(0, "v1".into()), (1, "v2".into())]);
        assert_eq!(words(1), [(2, "v6".into()), (3, "v7".into())]);
        // A real fifth verse still has no line, and that is said.
        assert_eq!(words(2).len(), 4);
        assert!(notes.iter().any(|l| l.contains("Verses after the fourth")) && notes.iter().any(|l| l.contains("figured bass font")), "{notes:?}");
        // Eisenach's letters turn into figures; what isn't known in it is said.
        assert!(s.cell(0, 1).marks.iter().any(|m| m.kind == MarkKind::Figures("4".into())));
    }
    #[test]
    fn what_cannot_be_shown_is_said() {
        let at = HEAD.replace("<sign>G</sign><line>2</line>", "<sign>G</sign><line>1</line>");
        let n = eighth("E", 5, "<notehead>left triangle</notehead><notations><non-arpeggiate type=\"bottom\"/></notations><lyric number=\"part1verse2\"><text>a</text><elision>_</elision><text>o</text></lyric>").repeat(8);
        let x = wrap(&part("Flute", ""), "", &format!("<part id=\"P1\"><measure number=\"1\">{at}{n}</measure></part>"));
        let (s, notes) = musicxml::import(x.as_bytes()).unwrap();
        for w in ["clef", "notehead", "playing marks"] {
            assert!(notes.iter().any(|l| l.to_lowercase().contains(w)), "{w}: {notes:?}");
        }
        let l = &s.cell(0, 0).voices[0][0].lyrics[0];
        assert_eq!((l.text.as_str(), l.verse), ("a_o", 1));
    }
}
