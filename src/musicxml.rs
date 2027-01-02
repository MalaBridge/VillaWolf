//! MusicXML 4.0 in and out. Anything that can't make the trip is listed in a report.

use crate::edit::*;
use crate::model::*;
use crate::staffdraw::tab_frets;
use crate::xmllook;
use roxmltree::{Document, Node};
use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::sync::Arc;

const DIV: i64 = 10080;
const TYPES: [&str; 9] = ["breve", "whole", "half", "quarter", "eighth", "16th", "32nd", "64th", "128th"];

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
fn dv(t: Tick) -> i64 {
    (t * DIV + Q / 2) / Q
}
fn head_name(h: Head) -> Option<&'static str> {
    Some(match h {
        Head::Normal => return None,
        Head::Cross => "x",
        Head::Diamond => "diamond",
        Head::Slash => "slash",
        Head::Triangle => "triangle",
        Head::CircleX => "circle-x",
        Head::Headless => "none",
        Head::TriangleDown => "inverted triangle",
        Head::Square => "square",
        Head::Plus => "cross",
        Head::Moon => "other",
        Head::Circled => "circled",
        Head::ArrowUp => "arrow up",
        Head::ArrowDown => "arrow down",
        Head::Cluster | Head::ClusterWhite | Head::ClusterBlack => "cluster",
    })
}
fn clef_xml(c: Clef) -> (&'static str, i32, i32) {
    match c {
        Clef::Treble => ("G", 2, 0),
        Clef::Treble8vb => ("G", 2, -1),
        Clef::Treble8va => ("G", 2, 1),
        Clef::Soprano => ("C", 1, 0),
        Clef::Alto => ("C", 3, 0),
        Clef::Tenor => ("C", 4, 0),
        Clef::Bass => ("F", 4, 0),
        Clef::Bass8vb => ("F", 4, -1),
        Clef::Percussion => ("percussion", 3, 0),
        Clef::Tab => ("TAB", 5, 0),
    }
}
/// Chord text to root, alteration, kind and bass.
fn harmony(t: &str) -> Option<String> {
    if t.contains('|') {
        // One chord over another: several roots in one harmony, the top one first.
        let all: Option<Vec<String>> = t.split('|').map(harmony).collect();
        return Some(all?.join("").replace("<harmony>", "")).map(|h| format!("<harmony arrangement=\"vertical\">{h}"));
    }
    let (body, bass) = t.split_once('/').map_or((t, None), |(a, b)| (a, Some(b)));
    let root = |s: &str| -> Option<(char, i32, usize)> {
        let c = s.chars().next().filter(|c| ('A'..='G').contains(c))?;
        Some(match s.chars().nth(1) {
            Some('#') => (c, 1, 2),
            Some('b') => (c, -1, 2),
            _ => (c, 0, 1),
        })
    };
    let (c, a, n) = root(body)?;
    let kind = &body[n..];
    let name = match kind {
        "" => "major",
        "m" | "min" => "minor",
        "7" => "dominant",
        "maj7" => "major-seventh",
        "m7" => "minor-seventh",
        "dim" => "diminished",
        "dim7" => "diminished-seventh",
        "m7b5" => "half-diminished",
        "aug" | "+" => "augmented",
        "6" => "major-sixth",
        "m6" => "minor-sixth",
        "9" => "dominant-ninth",
        "sus4" | "sus" => "suspended-fourth",
        "sus2" => "suspended-second",
        _ => "other",
    };
    let alt = |a: i32, t: &str| if a != 0 { format!("<{t}-alter>{a}</{t}-alter>") } else { String::new() };
    let b = bass.and_then(root).map_or(String::new(), |(c, a, _)| format!("<bass><bass-step>{c}</bass-step>{}</bass>", alt(a, "bass")));
    Some(format!("<harmony><root><root-step>{c}</root-step>{}</root><kind text=\"{}\">{name}</kind>{b}", alt(a, "root"), esc(kind)))
}

pub fn export(s: &Score) -> (String, Vec<String>) {
    let mut lost: Vec<String> = vec!["Other programs lay the music out again, so page layout and hand-made placement arrive only roughly, and beam choices not at all.".into()];
    if s.staves.iter().any(|x| x.ossia.is_some()) {
        lost.push("Ossia staves were left out: MusicXML has no reliable way to show them.".into());
    }
    if s.staves.iter().flat_map(|x| &x.cells).flat_map(|c| &c.marks).any(|m| matches!(&m.kind, MarkKind::Symbol(x) if x.svg.is_some())) {
        lost.push("Your own symbols are only named, not drawn: MusicXML has no room for drawings.".into());
    }
    if s.spans.iter().any(|x| matches!(x.kind, SpanKind::PressMore | SpanKind::PressLess | SpanKind::Band)) {
        lost.push("Wedges of bow pressure and cluster bands were left out.".into());
    }
    if s.staves.iter().flat_map(|x| &x.cells).flat_map(|c| c.voices.iter().flatten()).any(|e| e.notes.iter().any(|n| n.head.cluster())) {
        lost.push("Clusters are marked on their outer notes. Most programs draw those as ordinary notes.".into());
    }
    if s.uses_fonts() {
        lost.push("The fonts you chose were left out. Other programs use their own.".into());
    }
    if s.parts.len() > 1 {
        lost.push("Linked parts are not stored. Other programs make their own parts from the full score.".into());
    }
    let mut o = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE score-partwise PUBLIC \"-//Recordare//DTD MusicXML 4.0 Partwise//EN\" \"http://www.musicxml.org/dtds/partwise.dtd\">\n<score-partwise version=\"4.0\">\n");
    let m = &s.meta;
    o += &format!("<work><work-title>{}</work-title></work>\n<identification>", esc(&m.title));
    for (k, v) in [("composer", &m.composer), ("lyricist", &m.lyricist)] {
        if !v.is_empty() {
            o += &format!("<creator type=\"{k}\">{}</creator>", esc(v));
        }
    }
    if !m.copyright.is_empty() {
        o += &format!("<rights>{}</rights>", esc(&m.copyright));
    }
    o += "<encoding><software>VillaWolf</software></encoding></identification>\n";
    let su = &s.setup;
    let t = |mm: f32| (mm / su.staff_mm * 40.0 * 100.0).round() / 100.0;
    let ten = |spaces: f32| (spaces * 1000.0).round() / 100.0;
    let y = &s.style;
    let widths: String = [("stem", y.stem_w), ("staff", y.staff_line_w), ("light barline", y.barline_w), ("beam", y.beam_w), ("slur middle", y.slur_w)].iter().map(|(k, w)| format!("<line-width type=\"{k}\">{}</line-width>", ten(*w))).collect();
    o += &format!(
        "<defaults><scaling><millimeters>{}</millimeters><tenths>40</tenths></scaling><page-layout><page-height>{}</page-height><page-width>{}</page-width><page-margins type=\"both\"><left-margin>{}</left-margin><right-margin>{}</right-margin><top-margin>{}</top-margin><bottom-margin>{}</bottom-margin></page-margins></page-layout><system-layout><system-distance>{}</system-distance></system-layout><staff-layout><staff-distance>{}</staff-distance></staff-layout><appearance>{widths}</appearance></defaults>\n",
        su.staff_mm, t(su.h), t(su.w), t(su.margins[3]), t(su.margins[1]), t(su.margins[0]), t(su.margins[2]), ten(su.system_gap), ten(su.staff_gap)
    );
    if !m.subtitle.is_empty() {
        o += &format!("<credit page=\"1\"><credit-type>subtitle</credit-type><credit-words>{}</credit-words></credit>\n", esc(&m.subtitle));
    }
    o += "<part-list>\n";
    for (i, p) in s.players.iter().enumerate() {
        let ch = if p.instr.program >= 128 { 10 } else { [1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 12, 13, 14, 15, 16][i % 15] };
        o += &format!(
            "<score-part id=\"P{0}\"><part-name>{1}</part-name><part-abbreviation>{2}</part-abbreviation><score-instrument id=\"P{0}-I1\"><instrument-name>{1}</instrument-name><instrument-sound>villawolf.{3}</instrument-sound></score-instrument><midi-instrument id=\"P{0}-I1\"><midi-channel>{4}</midi-channel><midi-program>{5}</midi-program><volume>{6}</volume><pan>{7}</pan></midi-instrument></score-part>\n",
            i + 1, esc(&p.instr.name), esc(&p.instr.abbr), esc(&p.instr.key), ch, p.instr.program.min(127) as i32 + 1, (p.volume * 78.0).round().clamp(0.0, 100.0), (p.pan * 90.0).round()
        );
    }
    o += "</part-list>\n";
    let nums = line_numbers(s);
    for (pi, p) in s.players.iter().enumerate() {
        let staves: Vec<usize> = s.staves_of(&[p.id]).into_iter().filter(|&i| s.staves[i].ossia.is_none()).collect();
        o += &format!("<part id=\"P{}\">\n", pi + 1);
        for b in 0..s.bars.len() {
            bar_out(s, &staves, b, pi == 0, &nums, &mut o);
        }
        o += "</part>\n";
    }
    o += "</score-partwise>\n";
    (o, lost)
}

/// Lines open at the same time need different numbers, or a reader ends the wrong one.
fn line_numbers(s: &Score) -> HashMap<Id, u8> {
    let mut order: Vec<&Span> = s.spans.iter().collect();
    order.sort_by_key(|x| (x.b0, x.t0, x.id));
    let mut busy: HashMap<Id, Vec<(usize, Tick)>> = HashMap::new();
    let mut out = HashMap::new();
    for x in order {
        let player = s.staves.iter().find(|t| t.id == x.staff).map_or(0, |t| t.player);
        let slots = busy.entry(player).or_default();
        let free = slots.iter().position(|e| *e < (x.b0, x.t0)).unwrap_or(slots.len());
        let end = (x.b1 + 1, 0);
        if free < slots.len() {
            slots[free] = end;
        } else {
            slots.push(end);
        }
        out.insert(x.id, (free % 16) as u8 + 1);
    }
    out
}

fn bar_out(s: &Score, staves: &[usize], b: usize, first: bool, lines: &HashMap<Id, u8>, o: &mut String) {
    let bar = &s.bars[b];
    let len = s.bar_len(b);
    let pick = b == 0 && bar.len.map_or(false, |l| l < s.time_at(0).ticks());
    *o += &format!("<measure number=\"{}\"{}>\n", crate::staffdraw::bar_number(s, b), if pick { " implicit=\"yes\"" } else { "" });
    // Staves with room of their own say so once, at the start.
    let ten = |spaces: f32| (spaces * 1000.0).round() / 100.0;
    let gaps: String = staves.iter().enumerate().filter(|(_, &i)| b == 0 && s.staves[i].extra_gap != 0.0).map(|(k, &i)| format!("<staff-layout number=\"{}\"><staff-distance>{}</staff-distance></staff-layout>", k + 1, ten(s.setup.staff_gap + s.staves[i].extra_gap))).collect();
    if !gaps.is_empty() {
        *o += &format!("<print>{gaps}</print>");
    }
    match b.checked_sub(1).and_then(|x| s.setup.breaks.get(&x)) {
        Some(Break::System) => *o += "<print new-system=\"yes\"/>",
        Some(Break::Page) => *o += "<print new-page=\"yes\"/>",
        None => {}
    }
    let voltas = || s.spans.iter().filter(|x| x.kind == SpanKind::Volta);
    let starts: String = voltas().filter(|x| x.b0 == b).map(|x| format!("<ending number=\"{0}\" type=\"start\">{0}</ending>", esc(&nums(&x.text)))).collect();
    if bar.repeat_start || !starts.is_empty() {
        *o += &format!("<barline location=\"left\">{}{starts}{}</barline>", if bar.repeat_start { "<bar-style>heavy-light</bar-style>" } else { "" }, if bar.repeat_start { "<repeat direction=\"forward\"/>" } else { "" });
    }
    // Attributes.
    let mut a = String::new();
    if b == 0 {
        a += &format!("<divisions>{DIV}</divisions>");
    }
    let main = staves[0];
    let shift = |s: &Score, b: usize| if s.staves[main].kind == StaffKind::Standard { Score::written_shift(&s.read_as(main, s.instr_at(main, b)), s.key_at(b)) } else { (0, 0, s.key_at(b)) };
    let changed = staves.iter().any(|&i| s.cell(i, b).instr.is_some());
    if b == 0 || bar.key.is_some() || changed {
        a += &format!("<key><fifths>{}</fifths></key>", shift(s, b).2);
    }
    if let Some(t) = bar.time {
        let sym = if t.symbol && t.num == 4 { " symbol=\"common\"" } else if t.symbol { " symbol=\"cut\"" } else { "" };
        a += &format!("<time{sym}><beats>{}</beats><beat-type>{}</beat-type></time>", t.num, t.den);
    }
    if b == 0 && staves.len() > 1 {
        a += &format!("<staves>{}</staves>", staves.len());
    }
    for (k, &i) in staves.iter().enumerate() {
        let c = if b == 0 { Some(s.clef_at(i, 0, 0)) } else if s.staves[i].kind != StaffKind::Tab { s.cell(i, b).clefs.iter().find(|c| c.tick == 0).map(|c| c.clef) } else { None };
        if let Some(c) = c {
            let (g, l, oct) = clef_xml(c);
            a += &format!("<clef number=\"{}\"><sign>{g}</sign><line>{l}</line>{}</clef>", k + 1, if oct != 0 { format!("<clef-octave-change>{oct}</clef-octave-change>") } else { String::new() });
        }
    }
    if b == 0 {
        for (k, &i) in staves.iter().enumerate() {
            let st = &s.staves[i];
            if st.kind == StaffKind::Tab {
                a += &format!("<staff-details number=\"{}\"><staff-lines>{}</staff-lines>", k + 1, st.lines);
                for (n, t) in st.tuning.iter().rev().enumerate() {
                    let p = Pitch::from_midi(*t as i32, 0);
                    a += &format!("<staff-tuning line=\"{}\"><tuning-step>{}</tuning-step>{}<tuning-octave>{}</tuning-octave></staff-tuning>", n + 1, STEP_NAMES[p.step as usize], if p.alter != 0 { format!("<tuning-alter>{}</tuning-alter>", p.alter) } else { String::new() }, p.octave);
                }
                if st.capo > 0 {
                    a += &format!("<capo>{}</capo>", st.capo);
                }
                a += "</staff-details>";
            } else if st.lines != 5 {
                a += &format!("<staff-details number=\"{}\"><staff-lines>{}</staff-lines></staff-details>", k + 1, st.lines);
            }
        }
    }
    let (d, c, _) = shift(s, b);
    if (b == 0 || changed || bar.key.is_some()) && (d, c) != (0, 0) {
        let (oc, d, c) = { let oc = -c / 12; (oc, -d - oc * 7, -c - oc * 12) };
        a += &format!("<transpose><diatonic>{d}</diatonic><chromatic>{c}</chromatic>{}</transpose>", if oc != 0 { format!("<octave-change>{oc}</octave-change>") } else { String::new() });
    } else if changed && b > 0 {
        a += "<transpose><diatonic>0</diatonic><chromatic>0</chromatic></transpose>";
    }
    if !a.is_empty() {
        *o += &format!("<attributes>{a}</attributes>\n");
    }
    if first {
        for j in &bar.jumps {
            *o += &match j {
                Jump::Segno => "<direction placement=\"above\"><direction-type><segno/></direction-type><sound segno=\"1\"/></direction>".to_string(),
                Jump::Coda => "<direction placement=\"above\"><direction-type><coda/></direction-type><sound coda=\"1\"/></direction>".to_string(),
                _ => String::new(),
            };
        }
    }
    let mut pos = 0i64;
    let mut seek = |o: &mut String, to: i64| {
        if to < pos {
            *o += &format!("<backup><duration>{}</duration></backup>", pos - to);
        } else if to > pos {
            *o += &format!("<forward><duration>{}</duration></forward>", to - pos);
        }
        pos = to;
    };
    for (k, &i) in staves.iter().enumerate() {
        let st = &s.staves[i];
        let cell = s.cell(i, b);
        let own = st.mirror.is_none();
        let sid = s.staves[s.source(i)].id;
        // Everything attached to a moment, written as directions.
        let mut dirs: Vec<(Tick, u8, String)> = vec![];
        let dir = |t: &str, above: bool, k: usize, extra: &str| format!("<direction placement=\"{}\"><direction-type>{t}</direction-type><staff>{}</staff>{extra}</direction>", if above { "above" } else { "below" }, k + 1);
        if first && k == 0 {
            for t in &bar.tempos {
                let mut d = String::new();
                if !t.text.is_empty() {
                    d += &format!("<direction-type><words font-weight=\"bold\"{}>{}</words></direction-type>", if t.capsule { " enclosure=\"bracket\"" } else { "" }, esc(&t.text));
                }
                if t.show_bpm {
                    d += &format!("<direction-type><metronome><beat-unit>{}</beat-unit>{}<per-minute>{}</per-minute></metronome></direction-type>", TYPES[(t.beat.base + 1) as usize], "<beat-unit-dot/>".repeat(t.beat.dots as usize), t.bpm);
                }
                if d.is_empty() {
                    d = "<direction-type><words/></direction-type>".into();
                }
                dirs.push((t.tick, 0, format!("<direction placement=\"above\">{d}<staff>1</staff><sound tempo=\"{}\"/></direction>", t.quarter_bpm())));
            }
            if let Some(r) = &bar.rehearsal {
                dirs.push((0, 0, dir(&format!("<rehearsal>{}</rehearsal>", esc(&r.text)), true, k, "")));
            }
            for j in &bar.jumps {
                let snd = match j {
                    Jump::Fine => "fine=\"yes\"",
                    Jump::ToCoda => "tocoda=\"1\"",
                    Jump::DaCapo | Jump::DaCapoFine | Jump::DaCapoCoda => "dacapo=\"yes\"",
                    Jump::DalSegno | Jump::DalSegnoFine | Jump::DalSegnoCoda => "dalsegno=\"1\"",
                    _ => continue,
                };
                dirs.push((len, 5, dir(&format!("<words>{}</words>", j.text()), true, k, &format!("<sound {snd}/>"))));
            }
        }
        if own {
            for m in &cell.marks {
                let x = match &m.kind {
                    MarkKind::Dynamic(t) if ["pppp", "ppp", "pp", "p", "mp", "mf", "f", "ff", "fff", "ffff", "sf", "sfz", "fz", "fp", "rf", "rfz", "sffz", "n"].contains(&t.as_str()) => dir(&format!("<dynamics><{t}/></dynamics>"), false, k, ""),
                    MarkKind::Dynamic(t) => dir(&format!("<dynamics><other-dynamics>{}</other-dynamics></dynamics>", esc(t)), false, k, ""),
                    MarkKind::Text(t, TextStyle::Expression) => dir(&format!("<words font-style=\"italic\">{}</words>", esc(t)), false, k, ""),
                    MarkKind::Text(t, TextStyle::Boxed) => dir(&format!("<words enclosure=\"rectangle\">{}</words>", esc(t)), true, k, ""),
                    MarkKind::Text(t, TextStyle::Capsule) => dir(&format!("<words font-weight=\"bold\" enclosure=\"bracket\">{}</words>", esc(t)), true, k, ""),
                    MarkKind::Text(t, _) => dir(&format!("<words>{}</words>", esc(t)), true, k, ""),
                    MarkKind::Chord(t) => match harmony(t) {
                        Some(h) => format!("{h}<staff>{}</staff></harmony>", k + 1),
                        None => dir(&format!("<words>{}</words>", esc(t)), true, k, ""),
                    },
                    MarkKind::Symbol(x) => {
                        let id = if x.svg.is_none() { format!(" smufl=\"{}\"", esc(&x.id)) } else { String::new() };
                        dir(&format!("<other-direction{id}>{}</other-direction>", esc(x.name())), x.stand != Stand::Below, k, "")
                    }
                    MarkKind::Figures(t) => format!("{}</figured-bass>", crate::figbass::to_xml(t)),
                    MarkKind::Frets(f) => {
                        let max = *f.iter().max().unwrap_or(&0);
                        let base = if max > 4 { *f.iter().filter(|x| **x > 0).min().unwrap_or(&1) } else { 1 };
                        let notes: String = f.iter().enumerate().filter(|x| *x.1 >= 0).map(|(q, v)| format!("<frame-note><string>{}</string><fret>{v}</fret></frame-note>", f.len() - q)).collect();
                        format!("<harmony><root><root-step>C</root-step></root><kind text=\"\">none</kind><frame><frame-strings>{}</frame-strings><frame-frets>4</frame-frets><first-fret>{base}</first-fret>{notes}</frame><staff>{}</staff></harmony>", f.len(), k + 1)
                    }
                };
                let at = xmllook::moved_out(m.dx, m.dy);
                let x = if at.is_empty() { x } else {
                    ["<harmony", "<words", "<dynamics", "<other-direction"].iter().find(|t| x.contains(**t)).map_or(x.clone(), |t| x.replacen(t, &format!("{t}{at}"), 1))
                };
                dirs.push((m.tick, 2, x));
            }
            // End of the note a line finishes on.
            let stop = |x: &Span| -> Tick {
                let c = s.cell(i, x.b1);
                let mut best = s.bar_len(x.b1);
                for v in &c.voices {
                    let mut t = 0;
                    for e in v {
                        if t == x.t1 {
                            best = best.min(t + e.ticks());
                        }
                        t += e.ticks();
                    }
                }
                best
            };
            for x in s.spans.iter().filter(|x| if x.kind.system() { first && k == 0 } else { x.staff == sid }) {
                let n = lines[&x.id];
                let (a, z, above) = match x.kind {
                    SpanKind::Cresc if x.niente() => (format!("<wedge type=\"crescendo\" number=\"{n}\" niente=\"yes\"/>"), format!("<wedge type=\"stop\" number=\"{n}\"/>"), false),
                    SpanKind::Dim if x.niente() => (format!("<wedge type=\"diminuendo\" number=\"{n}\"/>"), format!("<wedge type=\"stop\" number=\"{n}\" niente=\"yes\"/>"), false),
                    SpanKind::Cresc => (format!("<wedge type=\"crescendo\" number=\"{n}\"/>"), format!("<wedge type=\"stop\" number=\"{n}\"/>"), false),
                    SpanKind::Dim => (format!("<wedge type=\"diminuendo\" number=\"{n}\"/>"), format!("<wedge type=\"stop\" number=\"{n}\"/>"), false),
                    SpanKind::Oct8va | SpanKind::Oct15ma => {
                        let z = if x.kind == SpanKind::Oct8va { 8 } else { 15 };
                        (format!("<octave-shift type=\"down\" size=\"{z}\" number=\"{n}\"/>"), format!("<octave-shift type=\"stop\" size=\"{z}\" number=\"{n}\"/>"), true)
                    }
                    SpanKind::Oct8vb | SpanKind::Oct15mb => {
                        let z = if x.kind == SpanKind::Oct8vb { 8 } else { 15 };
                        (format!("<octave-shift type=\"up\" size=\"{z}\" number=\"{n}\"/>"), format!("<octave-shift type=\"stop\" size=\"{z}\" number=\"{n}\"/>"), false)
                    }
                    SpanKind::Pedal => (format!("<pedal type=\"start\" line=\"{0}\" sign=\"yes\"/>", if x.text == "star" { "no" } else { "yes" }), "<pedal type=\"stop\"/>".into(), false),
                    SpanKind::Rit | SpanKind::Accel | SpanKind::PalmMute | SpanKind::LetRing | SpanKind::Words | SpanKind::Barre => {
                        let w = match x.kind {
                            SpanKind::Rit => "rit.",
                            SpanKind::Accel => "accel.",
                            SpanKind::PalmMute => "P.M.",
                            SpanKind::Words | SpanKind::Barre => &esc(&x.text),
                            _ => "let ring",
                        };
                        (format!("<words>{w}</words></direction-type><direction-type><dashes type=\"start\" number=\"{n}\"/>"), format!("<dashes type=\"stop\" number=\"{n}\"/>"), true)
                    }
                    SpanKind::Change => {
                        let (p, q) = x.text.split_once('|').unwrap_or((&x.text, ""));
                        (format!("<words>{}</words></direction-type><direction-type><bracket type=\"start\" number=\"{n}\" line-end=\"none\"/>", esc(p)), format!("<bracket type=\"stop\" number=\"{n}\" line-end=\"arrow\"/></direction-type><direction-type><words>{}</words>", esc(q)), true)
                    }
                    SpanKind::Hold | SpanKind::Wave => (format!("<bracket type=\"start\" number=\"{n}\" line-end=\"none\" line-type=\"{}\"/>", if x.kind == SpanKind::Wave { "wavy" } else { "solid" }), format!("<bracket type=\"stop\" number=\"{n}\" line-end=\"arrow\"/>"), true),
                    _ => continue,
                };
                if x.b0 == b {
                    dirs.push((x.t0, 3, dir(&a, above, k, "")));
                }
                if x.b1 == b {
                    dirs.push((stop(x), 1, dir(&z, above, k, "")));
                }
            }
        }
        for c in cell.clefs.iter().filter(|c| c.tick > 0 && st.kind != StaffKind::Tab) {
            let (g, l, oct) = clef_xml(c.clef);
            dirs.push((c.tick, 4, format!("<attributes><clef number=\"{}\"><sign>{g}</sign><line>{l}</line>{}</clef></attributes>", k + 1, if oct != 0 { format!("<clef-octave-change>{oct}</clef-octave-change>") } else { String::new() })));
        }
        dirs.sort_by_key(|d| (d.0, d.1));
        for (t, _, x) in &dirs {
            seek(o, dv(*t));
            *o += x;
            *o += "\n";
        }
        if let (true, Some(_)) = (own, &cell.instr) {
            seek(o, 0);
            *o += &dir(&format!("<words>To {}</words>", esc(&s.instr_at(i, b).name)), true, k, "");
        }
        let empty = cell.voices.iter().all(|v| v.is_empty());
        for (v, evs) in cell.voices.iter().enumerate() {
            if evs.is_empty() {
                if v == 0 && empty {
                    seek(o, 0);
                    *o += &format!("<note><rest measure=\"yes\"/><duration>{}</duration><voice>{}</voice><staff>{}</staff></note>\n", dv(len), k * 4 + 1, k + 1);
                    seek_to(&mut seek, len);
                }
                continue;
            }
            let mut t = 0;
            let mut into: Vec<i32> = b.checked_sub(1).and_then(|p| s.cell(i, p).voices[v].last()).map_or(vec![], tied);
            for (q, e) in evs.iter().enumerate() {
                seek(o, dv(t));
                let dur = dv(t + e.ticks()) - dv(t);
                note_out(s, lines, i, k, b, v, t, e, dur, &into, evs.get(q.wrapping_sub(1)), evs.get(q + 1), o);
                into = tied(e);
                t += e.ticks();
                seek_to(&mut seek, t);
            }
        }
    }
    seek(o, dv(len));
    let stops: String = voltas().filter(|x| x.b1 == b).map(|x| format!("<ending number=\"{}\" type=\"{}\"/>", esc(&nums(&x.text)), if bar.repeat_end > 0 { "stop" } else { "discontinue" })).collect();
    let style = match bar.barline {
        _ if bar.repeat_end > 0 => "light-heavy",
        Barline::Normal => "",
        Barline::Double => "light-light",
        Barline::Final => "light-heavy",
        Barline::Dashed => "dashed",
        Barline::Tick => "tick",
        Barline::Short => "short",
        Barline::Invisible => "none",
    };
    if !style.is_empty() || !stops.is_empty() {
        let r = match bar.repeat_end {
            0 => String::new(),
            2 => "<repeat direction=\"backward\"/>".into(),
            n => format!("<repeat direction=\"backward\" times=\"{n}\"/>"),
        };
        *o += &format!("<barline location=\"right\">{}{stops}{r}</barline>", if style.is_empty() { String::new() } else { format!("<bar-style>{style}</bar-style>") });
    }
    *o += "</measure>\n";
}
/// Move the writer's idea of "now" without writing anything: the notes already did.
fn seek_to(seek: &mut impl FnMut(&mut String, i64), t: Tick) {
    seek(&mut String::new(), dv(t));
}
fn tied(e: &Event) -> Vec<i32> {
    e.notes.iter().filter(|n| n.tie).map(|n| n.pitch.tone()).collect()
}
fn nums(t: &str) -> String {
    let v: Vec<&str> = t.split(|c: char| !c.is_ascii_digit()).filter(|x| !x.is_empty()).collect();
    if v.is_empty() { "1".into() } else { v.join(",") }
}

#[allow(clippy::too_many_arguments)]
fn note_out(s: &Score, lines: &HashMap<Id, u8>, staff: usize, k: usize, bar: usize, v: usize, t: Tick, e: &Event, dur: i64, into: &[i32], prev: Option<&Event>, next: Option<&Event>, o: &mut String) {
    let st = &s.staves[staff];
    let sid = s.staves[s.source(staff)].id;
    let ins = s.instr_at(staff, bar);
    let (d, c, _) = if st.kind == StaffKind::Percussion { (0, 0, 0) } else { Score::written_shift(&s.read_as(staff, ins), s.key_at(bar)) };
    let voice = k * 4 + v + 1;
    let pitch = |n: &Note| {
        if st.kind == StaffKind::Percussion {
            format!("<unpitched><display-step>{}</display-step><display-octave>{}</display-octave></unpitched>", STEP_NAMES[n.pitch.step as usize], n.pitch.octave)
        } else {
            let p = n.pitch.transpose(d, c);
            format!("<pitch><step>{}</step>{}<octave>{}</octave></pitch>", STEP_NAMES[p.step as usize], if p.alt() != Alt::default() { format!("<alter>{}</alter>", p.alt().total() as f32 / 100.0) } else { String::new() }, p.octave)
        }
    };
    for g in &e.grace {
        for (j, n) in g.notes.iter().enumerate() {
            *o += &format!("<note><grace{}/>{}{}<voice>{voice}</voice><type>{}</type><staff>{}</staff></note>", if g.slash { " slash=\"yes\"" } else { "" }, if j > 0 { "<chord/>" } else { "" }, pitch(n), TYPES[(g.dur.base + 1) as usize], k + 1);
        }
    }
    let tail = {
        let mut x = format!("<voice>{voice}</voice><type>{}</type>{}", TYPES[(e.dur.base + 1) as usize], "<dot/>".repeat(e.dur.dots as usize));
        if let Some(u) = e.tup {
            x += &format!("@ACC@<time-modification><actual-notes>{}</actual-notes><normal-notes>{}</normal-notes><normal-type>{}</normal-type></time-modification>", u.n, u.m, TYPES[(u.base + 1) as usize]);
        } else {
            x += "@ACC@";
        }
        x
    };
    let tup_notes = {
        let id = |e: Option<&Event>| e.and_then(|e| e.tup).map(|t| t.id);
        let mut x = String::new();
        if let Some(u) = e.tup {
            if id(prev) != Some(u.id) {
                x += "<tuplet type=\"start\" number=\"1\"/>";
            }
            if id(next) != Some(u.id) {
                x += "<tuplet type=\"stop\" number=\"1\"/>";
            }
        }
        x
    };
    let arp = ["<arpeggiate direction=\"down\"/>", "<arpeggiate/>", "<arpeggiate direction=\"up\"/>"][(e.arp_dir.signum() + 1) as usize];
    if e.is_rest() {
        let ferm = if e.art & art::FERMATA != 0 { "<fermata/>" } else { "" };
        let n = if tup_notes.is_empty() && ferm.is_empty() { String::new() } else { format!("<notations>{tup_notes}{ferm}</notations>") };
        *o += &format!("<note{}><rest/><duration>{dur}</duration>{}<staff>{}</staff>{n}</note>\n", if e.hidden { " print-object=\"no\"" } else { "" }, tail.replace("@ACC@", ""), k + 1);
        return;
    }
    let frets = if st.kind == StaffKind::Tab { tab_frets(&e.notes, &st.open()) } else { vec![] };
    let ink = e.color.map_or(String::new(), |c| format!(" color=\"#{:02X}{:02X}{:02X}\"", c[0], c[1], c[2]));
    for (j, n) in e.notes.iter().enumerate() {
        let from = into.contains(&n.pitch.tone());
        let ties = format!("{}{}", if from { "<tie type=\"stop\"/>" } else { "" }, if n.tie { "<tie type=\"start\"/>" } else { "" });
        // Other programs round a microtone that has no sign of its own, so that is always written.
        let fine = n.pitch.cents != 0 && !from;
        let acc = match n.acc {
            AccMode::Show | AccMode::Paren | AccMode::Auto if fine || n.acc != AccMode::Auto => {
                let a = n.pitch.transpose(d, c).alt();
                let arrow = format!(" smufl=\"accidental{}{}{}\"", ["DoubleFlat", "Flat", "Natural", "Sharp", "DoubleSharp"][(a.half + 2).clamp(0, 4) as usize], if a.cents.unsigned_abs() > 29 { "TwoArrows" } else { "OneArrow" }, if a.cents > 0 { "Up" } else { "Down" });
                let (name, smufl) = match a.total() {
                    -200 => ("flat-flat", ""),
                    -150 => ("three-quarters-flat", ""),
                    -100 => ("flat", ""),
                    -50 => ("quarter-flat", ""),
                    0 => ("natural", ""),
                    50 => ("quarter-sharp", ""),
                    100 => ("sharp", ""),
                    150 => ("three-quarters-sharp", ""),
                    200 => ("double-sharp", ""),
                    _ => ("other", arrow.as_str()),
                };
                let how = match n.acc {
                    AccMode::Paren => " parentheses=\"yes\"",
                    AccMode::Show => " cautionary=\"yes\"",
                    _ => "",
                };
                format!("<accidental{how}{smufl}>{name}</accidental>")
            }
            _ => String::new(),
        };
        *o += &format!("<note{ink}{}>{}{}{}<duration>{dur}</duration>{ties}{}", if e.hidden { " print-object=\"no\"" } else { "" }, if e.cue || e.slash == Slash::Kick { "<cue/>" } else { "" }, if j > 0 { "<chord/>" } else { "" }, pitch(n), if e.cue { tail.replace("@ACC@", &format!("{acc}")).replacen("</type>", "</type>", 1) } else { tail.replace("@ACC@", &acc) });
        *o += match (e.slash, e.stem) {
            (Slash::Time, _) => "<stem>none</stem>",
            (Slash::Kick, _) | (_, 1) => "<stem>up</stem>",
            (Slash::Rhythm, _) | (_, -1) => "<stem>down</stem>",
            _ => "",
        };
        let h = head_name(n.head);
        if h.is_some() || n.paren {
            *o += &format!("<notehead{}{}>{}</notehead>", if n.paren { " parentheses=\"yes\"" } else { "" }, if n.head == Head::Moon { " smufl=\"noteheadMoonBlack\"" } else { "" }, h.unwrap_or("normal"));
        }
        *o += &format!("<staff>{}</staff>", k + 1);
        let mut nt = String::new();
        if from {
            nt += "<tied type=\"stop\"/>";
        }
        if n.tie {
            nt += "<tied type=\"start\"/>";
        }
        let mut tech = String::new();
        if let Some(f) = frets.iter().find(|f| f.0 == j) {
            tech += &format!("<string>{}</string><fret>{}</fret>", f.1 + 1, f.2);
        } else if let Some(x) = n.string {
            tech += &format!("<string>{}</string>", x + 1);
        }
        if let Some(f) = n.lh {
            tech += &format!("<fingering>{}</fingering>", if f == 5 { "T".into() } else { f.to_string() });
        }
        if let Some(f) = n.rh {
            tech += &format!("<pluck>{}</pluck>", ["p", "i", "m", "a", "c"][f.min(4) as usize]);
        }
        if !n.bend.is_empty() {
            tech += &bend_xml(&n.bend, "");
        }
        if j == 0 && !e.play.whammy.is_empty() {
            tech += &bend_xml(&e.play.whammy, "<with-bar/>");
        }
        let before = event_before(s, staff, bar, v, t);
        if before.is_some_and(|b| b.notes.iter().any(|x| x.hopo && x.string == n.string)) {
            tech += "<hammer-on type=\"stop\" number=\"1\"/>";
        }
        if n.hopo {
            tech += "<hammer-on type=\"start\" number=\"1\">H</hammer-on>";
        }
        match n.harm.kind {
            HarmKind::Natural => tech += &format!("<harmonic><natural/><touching-pitch/></harmonic><other-technical>touched at fret {}</other-technical>", n.harm.node),
            HarmKind::Artificial => tech += "<harmonic><artificial/><base-pitch/></harmonic>",
            _ => {}
        }
        let play = if j == 0 { e.play.clone() } else { Play::default() };
        for x in crate::fretcmd::SAID.iter().filter(|x| (x.1)(n, &play)) {
            tech += &format!("<other-technical>{}</other-technical>", x.0);
        }
        if before.is_some_and(|b| b.notes.iter().any(|x| x.slide != Slide::No && x.string == n.string)) {
            nt += "<slide type=\"stop\" number=\"6\"/>";
        }
        if n.slide != Slide::No {
            nt += "<slide type=\"start\" number=\"6\"/>";
        }
        if e.art & art::LV != 0 {
            nt += "<tied type=\"let-ring\"/>";
        }
        let mut waves: Vec<(bool, String)> = vec![];
        if j == 0 {
            nt += &tup_notes;
            if st.mirror.is_none() {
                for x in s.spans.iter().filter(|x| x.staff == sid && (x.kind == SpanKind::Slur && x.voice as usize == v || matches!(x.kind, SpanKind::GlissLine | SpanKind::GlissWavy | SpanKind::Trill))) {
                    let id = lines[&x.id];
                    let (a, z) = ((x.b0, x.t0) == (bar, t), (x.b1, x.t1) == (bar, t));
                    for (on, ty) in [(z, "stop"), (a, "start")] {
                        if on {
                            match x.kind {
                                SpanKind::Slur => nt += &format!("<slur type=\"{ty}\" number=\"{id}\"/>"),
                                SpanKind::Trill => waves.push((ty == "stop", format!("<wavy-line type=\"{ty}\" number=\"{id}\"/>"))),
                                k => nt += &format!("<glissando type=\"{ty}\" number=\"{id}\" line-type=\"{}\">{}</glissando>", if k == SpanKind::GlissWavy { "wavy" } else { "solid" }, if ty == "start" { esc(&x.text) } else { String::new() }),
                            }
                        }
                    }
                }
            }
            let mut arts = String::new();
            let mut orns = String::new();
            waves.sort();
            for (stop, w) in &waves {
                if !stop && e.art & art::TRILL == 0 {
                    orns += "<trill-mark/>";
                }
                orns += w;
            }
            for (bit, _, x) in art::ALL {
                if e.art & bit == 0 {
                    continue;
                }
                match bit {
                    art::FERMATA => nt += "<fermata/>",
                    art::TRILL | art::MORDENT | art::PRALL | art::TURN | art::TURN_INV => orns += &format!("<{x}/>"),
                    art::LV => {}
                    art::DAMP => arts += "<other-articulation>damp all strings</other-articulation>",
                    art::UPBOW | art::DOWNBOW | art::HARMONIC | art::PIZZ_LH | art::SNAP | art::GOLPE => tech = format!("<{x}/>{tech}"),
                    art::MARCATO => arts += "<strong-accent type=\"up\"/>",
                    _ => arts += &format!("<{x}/>"),
                }
            }
            if e.trem > 0 {
                orns += &if e.trem > 5 { "<tremolo type=\"unmeasured\">0</tremolo>".to_string() } else { format!("<tremolo type=\"single\">{}</tremolo>", e.trem) };
            }
            if !e.finger.is_empty() {
                tech += &format!("<fingering>{}</fingering>", esc(&e.finger));
            }
            if e.arpeggio {
                nt += arp;
            }
            if !orns.is_empty() {
                nt += &format!("<ornaments>{orns}</ornaments>");
            }
            if !arts.is_empty() {
                nt += &format!("<articulations>{arts}</articulations>");
            }
        } else if e.arpeggio {
            nt += arp;
        }
        if !tech.is_empty() {
            nt += &format!("<technical>{tech}</technical>");
        }
        if !nt.is_empty() {
            *o += &format!("<notations>{nt}</notations>");
        }
        if j == 0 && st.mirror.is_none() {
            // "Middle" of a word when the syllable before also had a hyphen.
            for l in &e.lyrics {
                let mid = prev_syllable(s, staff, bar, v, t, l.verse);
                let syl = match (mid, l.hyphen) {
                    (false, false) => "single",
                    (false, true) => "begin",
                    (true, true) => "middle",
                    (true, false) => "end",
                };
                *o += &format!("<lyric number=\"{}\"><syllabic>{syl}</syllabic><text>{}</text></lyric>", l.verse + 1, esc(&l.text));
            }
        }
        *o += "</note>\n";
    }
}
fn bend_xml(c: &Curve, more: &str) -> String {
    let v = c.peak();
    let pre = c.0[0].1.abs() > 0.05;
    let back = c.0.last().unwrap().1.abs() < v.abs() - 0.05;
    let mut o = format!("<bend><bend-alter>{v}</bend-alter>{}{more}</bend>", if pre { "<pre-bend/>" } else { "" });
    if back {
        o += &format!("<bend><bend-alter>{}</bend-alter><release/>{more}</bend>", -v);
    }
    o
}
/// The notes just before, also across a barline.
fn event_before(s: &Score, staff: usize, bar: usize, v: usize, t: Tick) -> Option<&Event> {
    let mut p = 0;
    let mut last = None;
    for e in &s.cell(staff, bar).voices[v] {
        if p >= t {
            break;
        }
        p += e.ticks();
        last = Some(e);
    }
    last.or_else(|| if bar > 0 { s.cell(staff, bar - 1).voices[v].last() } else { None })
}
fn prev_syllable(s: &Score, staff: usize, bar: usize, v: usize, t: Tick, verse: u8) -> bool {
    for b in (bar.saturating_sub(4)..=bar).rev() {
        let mut p = 0;
        let mut found = None;
        for e in &s.cell(staff, b).voices[v] {
            if b == bar && p >= t {
                break;
            }
            if let Some(l) = e.lyrics.iter().find(|l| l.verse == verse) {
                found = Some(l.hyphen);
            }
            p += e.ticks();
        }
        if let Some(f) = found {
            return f;
        }
    }
    false
}

// ---------------------------------------------------------------- reading

/// Read .musicxml, .xml or compressed .mxl bytes.
pub fn import(data: &[u8]) -> Result<(Score, Vec<String>), String> {
    let text = if data.starts_with(b"PK") {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(data)).map_err(|_| "This compressed MusicXML file is damaged.")?;
        let mut read = |n: &str| -> Option<String> {
            let mut s = String::new();
            z.by_name(n).ok()?.take(300_000_000).read_to_string(&mut s).ok()?;
            Some(s)
        };
        let root = read("META-INF/container.xml").and_then(|c| Document::parse(&c).ok().and_then(|d| d.descendants().find(|n| n.has_tag_name("rootfile")).and_then(|n| n.attribute("full-path")).map(String::from)));
        match root.and_then(|r| read(&r)) {
            Some(t) => t,
            None => return Err("This compressed file has no score inside.".into()),
        }
    } else if data.starts_with(&[0xFF, 0xFE]) || data.starts_with(&[0xFE, 0xFF]) {
        let le = data[0] == 0xFF;
        let u: Vec<u16> = data[2..].chunks_exact(2).map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) }).collect();
        String::from_utf16_lossy(&u)
    } else {
        String::from_utf8_lossy(data).trim_start_matches('\u{feff}').to_string()
    };
    let opt = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    let doc = Document::parse_with_options(&text, opt).map_err(|e| format!("This file isn't valid MusicXML: {e}."))?;
    let root = doc.root_element();
    if root.has_tag_name("score-timewise") {
        return Err("This MusicXML file is arranged by time instead of by part, which is rare and not supported yet. Export it again as a partwise score.".into());
    }
    if !root.has_tag_name("score-partwise") {
        return Err("This is an XML file, but not a MusicXML score.".into());
    }
    read_score(root)
}

fn kid<'a, 'i>(n: Node<'a, 'i>, t: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.has_tag_name(t))
}
fn txt<'a>(n: Node<'a, '_>, t: &str) -> Option<&'a str> {
    kid(n, t).and_then(|c| c.text()).map(|t| t.trim())
}
fn num<T: std::str::FromStr>(n: Node, t: &str) -> Option<T> {
    txt(n, t)?.parse().ok()
}

/// The verse is a number, or a name that ends in one.
fn verse_no(l: Node) -> usize {
    let no = l.attribute("number").unwrap_or("1");
    let digits = no.chars().rev().take_while(char::is_ascii_digit).count();
    no[no.len() - digits..].parse::<usize>().unwrap_or(1).max(1)
}

/// Some fonts draw figured bass with ordinary letters, so its text means nothing without them.
fn figures(l: Node) -> bool {
    l.children().filter(|c| c.has_tag_name("text")).filter_map(|t| t.attribute("font-family")).any(|f| {
        let f = f.to_lowercase();
        ["eisenach", "figured", "numerus"].iter().any(|x| f.contains(x))
    })
}

/// A long work often gives each movement verse numbers of its own. A number past the fourth moves to a
/// line whose words are all in other bars.
fn verse_lines(part: Node) -> BTreeMap<usize, usize> {
    let mut span: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
    for (b, m) in part.children().filter(|c| c.has_tag_name("measure")).enumerate() {
        for l in m.descendants().filter(|n| n.has_tag_name("lyric") && !figures(*n)) {
            span.entry(verse_no(l)).or_insert((b, b)).1 = b;
        }
    }
    let mut taken: Vec<(usize, (usize, usize))> = span.iter().filter(|(n, _)| **n <= 4).map(|(n, s)| (*n, *s)).collect();
    let mut out = BTreeMap::new();
    for (n, s) in span.into_iter().filter(|(n, _)| *n > 4) {
        if let Some(line) = (1..=4).find(|k| taken.iter().all(|(t, o)| t != k || o.1 < s.0 || s.1 < o.0)) {
            taken.push((line, s));
            out.insert(n, line);
        }
    }
    out
}

/// How long the music in every bar is, in whichever part has the most of it.
fn lengths(parts: &[Node], bars: usize) -> Vec<Tick> {
    let mut out = vec![0; bars];
    for p in parts {
        let mut div = 1.0;
        for (b, m) in p.children().filter(|c| c.has_tag_name("measure")).enumerate() {
            let mut pos = 0.0f64;
            for n in m.children().filter(|n| n.is_element()) {
                if let Some(d) = (n.has_tag_name("attributes")).then(|| num::<f64>(n, "divisions")).flatten() {
                    div = d.round().max(1.0);
                }
                let d = num::<f64>(n, "duration").unwrap_or(0.0) / div * Q as f64;
                match n.tag_name().name() {
                    "note" if kid(n, "chord").is_none() && kid(n, "grace").is_none() => pos += d,
                    "forward" => pos += d,
                    "backup" => pos = (pos - d).max(0.0),
                    _ => {}
                }
                out[b] = out[b].max(pos.round() as Tick);
            }
        }
    }
    out
}

#[derive(Default)]
struct Voice {
    evs: Vec<(Tick, Event)>,
}

fn read_score(root: Node) -> Result<(Score, Vec<String>), String> {
    let mut said: BTreeMap<&'static str, usize> = BTreeMap::new();
    let title = kid(root, "work").and_then(|w| txt(w, "work-title")).or_else(|| txt(root, "movement-title")).unwrap_or("Imported score").to_string();
    let mut s = blank(&title, "", &[], 1, TimeSig::new(4, 4), 0, 120.0);
    s.bar_mut(0).tempos.clear();
    let mut arranger = String::new();
    if let Some(id) = kid(root, "identification") {
        for c in id.children().filter(|c| c.has_tag_name("creator")) {
            let t = c.text().unwrap_or("").trim().to_string();
            match c.attribute("type") {
                Some("lyricist") | Some("poet") => s.meta.lyricist = t,
                Some("composer") | None => s.meta.composer = t,
                Some("arranger") if !t.is_empty() => arranger = t,
                _ => {}
            }
        }
        s.meta.copyright = txt(id, "rights").unwrap_or("").into();
    }
    if let Some(c) = root.children().find(|c| c.has_tag_name("credit") && txt(*c, "credit-type") == Some("subtitle")) {
        // One text block can hold the title and the subtitle together.
        let t = c.children().filter(|w| w.has_tag_name("credit-words")).filter_map(|w| w.text()).map(str::trim).find(|t| !t.is_empty() && *t != s.meta.title);
        s.meta.subtitle = t.unwrap_or("").into();
    }
    credits(root, &mut s);
    let loose = typed_on_page(root, &mut s);
    if s.meta.title.is_empty() {
        s.meta.title = "Imported score".into();
    }
    if !arranger.is_empty() && !s.meta.composer.contains(&arranger) {
        let own = arranger.to_lowercase().starts_with("arr");
        s.meta.composer = [s.meta.composer.clone(), if own { arranger } else { format!("arr. {arranger}") }].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ");
    }
    let parts: Vec<Node> = root.children().filter(|c| c.has_tag_name("part")).collect();
    let bars = parts.iter().map(|p| p.children().filter(|c| c.has_tag_name("measure")).count()).max().unwrap_or(0);
    if bars == 0 {
        return Err("The score in this file has no bars.".into());
    }
    s.insert_bars(1, bars - 1);
    let list = kid(root, "part-list");
    let mut metro = false;
    let mut hints = xmllook::Hints::default();
    let mut firsts: Vec<(usize, usize)> = vec![];
    let beams = root.descendants().any(|n| n.has_tag_name("beam"));
    let lens = lengths(&parts, bars);
    for (pi, part) in parts.iter().enumerate() {
        let id = part.attribute("id").unwrap_or("");
        let sp = list.and_then(|l| l.children().find(|c| c.has_tag_name("score-part") && c.attribute("id") == Some(id)));
        let name = sp.and_then(|x| txt(x, "part-name")).unwrap_or("").replace('♭', "b").replace('♯', "#");
        let abbr = sp.and_then(|x| txt(x, "part-abbreviation")).unwrap_or("").to_string();
        let midi = sp.and_then(|x| kid(x, "midi-instrument"));
        let program: Option<u8> = midi.and_then(|m| num::<u8>(m, "midi-program")).map(|p| p.saturating_sub(1));
        let sound = sp.and_then(|x| kid(x, "score-instrument")).and_then(|x| txt(x, "instrument-sound"));
        let base = s.staves.len();
        read_part(&mut s, *part, pi, &name, &abbr, program, sound, midi, sp, beams, &lens, &mut hints, &mut said, &mut metro)?;
        firsts.push((base, s.staves.len() - base));
    }
    for i in 0..s.staves.len() {
        s.fix_ties(i);
    }
    // Page set-up, when the file describes one.
    if let Some(d) = kid(root, "defaults") {
        let sc = kid(d, "scaling");
        let mm = sc.and_then(|x| num::<f32>(x, "millimeters"));
        let te = sc.and_then(|x| num::<f32>(x, "tenths"));
        if let (Some(mm), Some(te)) = (mm, te) {
            let k = mm / te;
            s.setup.staff_mm = (k * 40.0).clamp(2.0, 14.0);
            if let Some(p) = kid(d, "page-layout") {
                let get = |t: &str| num::<f32>(p, t).map(|v| (v * k * 10.0).round() / 10.0);
                if let (Some(h), Some(w)) = (get("page-height"), get("page-width")) {
                    if (80.0..900.0).contains(&h) && (80.0..900.0).contains(&w) {
                        (s.setup.h, s.setup.w) = (h, w);
                    }
                }
                if let Some(m) = kid(p, "page-margins") {
                    for (i, t) in ["top-margin", "right-margin", "bottom-margin", "left-margin"].iter().enumerate() {
                        if let Some(v) = num::<f32>(m, t) {
                            s.setup.margins[i] = (v * k).clamp(3.0, 60.0);
                        }
                    }
                    // Some programs keep a narrow margin and start the first system lower. The page number needs that room.
                    if let Some(v) = kid(d, "system-layout").and_then(|l| num::<f32>(l, "top-system-distance")).filter(|v| *v > 0.0) {
                        let top = s.setup.margins[0];
                        s.setup.margins[0] = top.max((top + v * k).min(10.0));
                    }
                }
            }
        }
    } else {
        s.setup.staff_mm = staff_size_for(s.staves.len());
    }
    xmllook::layout(&mut s, root, &parts, &firsts, &mut said);
    if !metro {
        s.bar_mut(0).tempos.push(Tempo { id: new_id(), tick: 0, text: String::new(), bpm: 120.0, beat: Dur::new(2, 0), show_bpm: false, capsule: false, dx: 0.0, dy: 0.0, look: Default::default() });
    }
    // "To Piccolo" and the like name a change of instrument.
    for st in 0..s.staves.len() {
        for b in 1..s.bars.len() {
            let cell = &s.staves[st].cells[b];
            let Some((ix, d)) = cell.marks.iter().enumerate().find_map(|(i, m)| match &m.kind {
                MarkKind::Text(t, _) => t.strip_prefix("To ").and_then(|n| CATALOG.iter().find(|d| d.name == n)).map(|d| (i, d)),
                _ => None,
            }) else {
                continue;
            };
            let c = s.cell_mut(st, b);
            c.marks.remove(ix);
            let trans = c.instr.as_ref().map(|i| i.trans);
            c.instr = Some(Instrument { trans: trans.unwrap_or(d.trans), ..d.instrument() });
        }
    }
    check_sums(&s).map_err(|e| format!("The file could be read, but its bars don't add up ({e})."))?;
    xmllook::apply(&mut s, &hints.looks, &mut said);
    let mut report: Vec<String> = said.into_iter().map(|(k, n)| if n > 1 { format!("{k} ({n} times)") } else { k.to_string() }).collect();
    if let Some(l) = hints.missing(&s) {
        // Missing notes matter most.
        report.insert(0, l);
    }
    if !loose.is_empty() {
        let t = loose.iter().map(|t| format!("“{}”", t.chars().take(60).collect::<String>())).collect::<Vec<_>>().join(", ");
        report.push(format!("Text on the first page that was left out: {t}"));
    }
    Ok((s, report))
}

/// Some programs write the title and names only as text on the first page.
fn credits(root: Node, s: &mut Score) {
    let of = |k: &str| {
        let c = root.children().find(|c| c.has_tag_name("credit") && txt(*c, "credit-type") == Some(k))?;
        let t = c.children().filter(|w| w.has_tag_name("credit-words")).filter_map(|w| w.text()).collect::<Vec<_>>().concat();
        Some(t.trim().to_string()).filter(|t| !t.is_empty())
    };
    if s.meta.title == "Imported score" {
        if let Some(t) = of("title") {
            s.meta.title = t;
        }
    }
    for (k, m) in [("composer", &mut s.meta.composer), ("lyricist", &mut s.meta.lyricist), ("rights", &mut s.meta.copyright)] {
        if m.is_empty() {
            *m = of(k).unwrap_or_default();
        }
    }
}

/// Whether this is just the name of a well-known composer.
fn is_composer(t: &str) -> bool {
    const KNOWN: &str = " albéniz bach barber barrios bartók beethoven berlioz bizet boccherini brahms britten bruckner buxtehude byrd carulli chopin corelli couperin debussy dowland dvořák elgar ellington fauré franck gershwin giuliani granados grieg handel händel haydn holst ives janáček liszt lully mahler mendelssohn monteverdi mozart mussorgsky pachelbel paganini palestrina piazzolla poulenc prokofiev puccini purcell rachmaninoff rachmaninov rameau ravel rossini saint-saëns satie scarlatti schoenberg schubert schumann schütz shostakovich sibelius smetana sor strauss stravinsky tárrega tchaikovsky telemann verdi victoria villa-lobos vivaldi wagner weber weiss ";
    let w: Vec<&str> = t.split_whitespace().collect();
    (1..=5).contains(&w.len()) && w.iter().all(|x| x.chars().next().is_some_and(char::is_alphabetic)) && w.last().is_some_and(|x| KNOWN.contains(&format!(" {} ", x.to_lowercase())))
}

/// Text typed straight on the first page, which the file doesn't call a title or anything else.
/// Its place and size say what it is; what stays unclear is returned, so it can be reported.
fn typed_on_page(root: Node, s: &mut Score) -> Vec<String> {
    struct T {
        text: String,
        x: f32,
        y: f32,
        size: f32,
    }
    let Some(page) = kid(root, "defaults").and_then(|d| kid(d, "page-layout")) else { return vec![] };
    let (Some(w), Some(h)) = (num::<f32>(page, "page-width"), num::<f32>(page, "page-height")) else { return vec![] };
    let mut all: Vec<T> = vec![];
    for c in root.children().filter(|c| c.has_tag_name("credit") && c.attribute("page").unwrap_or("1") == "1" && kid(*c, "credit-type").is_none()) {
        let words: Vec<Node> = c.children().filter(|w| w.has_tag_name("credit-words")).collect();
        let text = words.iter().filter_map(|w| w.text()).collect::<Vec<_>>().concat().trim().to_string();
        let at = |k: &str| words.iter().find_map(|w| w.attribute(k)).and_then(|v| v.parse::<f32>().ok());
        // Numbers alone are page numbers.
        if let (Some(x), Some(y), true) = (at("default-x"), at("default-y"), text.chars().any(char::is_alphabetic)) {
            let size = words.iter().filter_map(|w| w.attribute("font-size")?.parse::<f32>().ok()).fold(0.0, f32::max);
            all.push(T { text, x: x / w, y: y / h, size });
        }
    }
    // From the top of the page down.
    all.sort_by(|a, b| b.y.total_cmp(&a.y));
    let middle = |t: &T| t.y > 0.7 && (t.x - 0.5).abs() < 0.12;
    if s.meta.title.is_empty() || s.meta.title == "Imported score" {
        let big = all.iter().filter(|t| middle(t)).map(|t| t.size).fold(0.0, f32::max);
        if let Some(i) = all.iter().position(|t| middle(t) && t.size == big) {
            let t = all.remove(i).text;
            let (mut first, mut rest) = t.split_once('\n').unwrap_or((&t, ""));
            let all_of_it = rest.split_whitespace().collect::<Vec<_>>().join(" ");
            if is_composer(first) && !all_of_it.is_empty() {
                // The composer above the name of the piece, as on many title pages.
                if s.meta.composer.is_empty() {
                    s.meta.composer = first.trim().into();
                }
                (first, rest) = (&all_of_it, "");
            }
            s.meta.title = first.trim().into();
            if s.meta.subtitle.is_empty() {
                s.meta.subtitle = rest.split_whitespace().collect::<Vec<_>>().join(" ");
            }
            if s.meta.subtitle.is_empty() {
                if let Some(j) = (i..all.len()).find(|&j| middle(&all[j])) {
                    s.meta.subtitle = all.remove(j).text.split_whitespace().collect::<Vec<_>>().join(" ");
                }
            }
        }
    }
    if s.meta.composer.is_empty() {
        if let Some(i) = all.iter().position(|t| t.y > 0.7 && t.x > 0.7) {
            s.meta.composer = all.remove(i).text.split_whitespace().collect::<Vec<_>>().join(" ");
        }
    }
    if s.meta.copyright.is_empty() {
        let own = |t: &T| t.y < 0.3 && (t.text.contains('©') || t.text.to_lowercase().contains("copyright") || t.text.to_lowercase().contains("(c)"));
        if let Some(i) = all.iter().position(own) {
            s.meta.copyright = all.remove(i).text;
        }
    }
    all.into_iter().map(|t| t.text.split_whitespace().collect::<Vec<_>>().join(" ")).collect()
}

/// The clef, and whether VillaWolf has exactly that one.
fn read_clef(c: Node, said: &mut BTreeMap<&'static str, usize>) -> Clef {
    let k = clef_of(c);
    let (sign, line, oct) = clef_xml(k);
    let same = txt(c, "sign").unwrap_or("G") == sign && (matches!(sign, "percussion" | "TAB") || num::<i32>(c, "line").map_or(true, |l| l == line) && num::<i32>(c, "clef-octave-change").unwrap_or(0) == oct);
    if !same {
        *said.entry("A clef that isn't available here was replaced by the nearest one; the pitches are unchanged").or_default() += 1;
    }
    k
}
fn clef_of(c: Node) -> Clef {
    let oct = num::<i32>(c, "clef-octave-change").unwrap_or(0);
    match (txt(c, "sign").unwrap_or("G"), num::<i32>(c, "line").unwrap_or(0), oct) {
        ("G", _, -1) => Clef::Treble8vb,
        ("G", _, 1) => Clef::Treble8va,
        ("G", ..) => Clef::Treble,
        ("F", _, -1) => Clef::Bass8vb,
        ("F", ..) => Clef::Bass,
        ("C", 1, _) => Clef::Soprano,
        ("C", 4, _) => Clef::Tenor,
        ("C", ..) => Clef::Alto,
        ("TAB", ..) => Clef::Tab,
        ("percussion", ..) => Clef::Percussion,
        _ => Clef::Treble,
    }
}

#[allow(clippy::too_many_arguments)]
fn read_part(s: &mut Score, part: Node, pi: usize, name: &str, abbr: &str, program: Option<u8>, sound: Option<&str>, midi: Option<Node>, sp: Option<Node>, beams: bool, lens: &[Tick], hints: &mut xmllook::Hints, said: &mut BTreeMap<&'static str, usize>, metro: &mut bool) -> Result<(), String> {
    let attrs: Vec<Node> = part.descendants().filter(|n| n.has_tag_name("attributes")).collect();
    let nst = attrs.iter().filter_map(|a| num::<usize>(*a, "staves")).max().unwrap_or(1).clamp(1, 8);
    let first = part.children().find(|c| c.has_tag_name("measure")).and_then(|m| kid(m, "attributes"));
    let mut clef0 = |k: usize| -> Clef {
        let all: Vec<Node> = first.into_iter().flat_map(|a| a.children().filter(|c| c.has_tag_name("clef"))).collect();
        all.iter().find(|c| c.attribute("number").unwrap_or("1") == (k + 1).to_string()).map_or(if k == 1 && nst == 2 { Clef::Bass } else { Clef::Treble }, |c| read_clef(*c, said))
    };
    let clefs: Vec<Clef> = (0..nst).map(&mut clef0).collect();
    let trans = first.and_then(|a| kid(a, "transpose")).map_or((0, 0), |t| {
        let o: i32 = num(t, "octave-change").unwrap_or(0);
        let c = num::<f32>(t, "chromatic").unwrap_or(0.0) as i32;
        let d = num::<i32>(t, "diatonic").unwrap_or_else(|| (c as f32 * 7.0 / 12.0).round() as i32);
        ((d + o * 7) as i8, (c + o * 12) as i8)
    });
    let key = sound.and_then(|x| x.strip_prefix("villawolf."));
    let low = name.to_lowercase();
    // Our own files name the instrument exactly; otherwise match by name, then by sound.
    let def = key.and_then(def).or_else(|| CATALOG.iter().filter(|d| !d.abbr.is_empty()).find(|d| low == d.name.to_lowercase())).or_else(|| sound.and_then(|x| xmllook::by_sound(x, trans))).or_else(|| CATALOG.iter().filter(|d| low.contains(&d.name.split(" in ").next().unwrap().to_lowercase())).max_by_key(|d| d.name.len())).or_else(|| if clefs[0] == Clef::Percussion { def("percussion") } else { program.and_then(|p| CATALOG.iter().find(|d| d.program == p)) }).unwrap_or_else(|| crate::model::def(if nst == 2 { "piano" } else { "flute" }).unwrap());
    let pid = new_id();
    let mut ins = def.instrument();
    if !name.is_empty() {
        ins.name = name.into();
    }
    if !abbr.is_empty() {
        ins.abbr = abbr.into();
    }
    if let (Some(p), true) = (program, key.is_none() && clefs[0] != Clef::Percussion) {
        ins.program = p;
    }
    ins.trans = trans;
    // With a capo the file's transposition holds the capo too; the staff brings it back.
    let capo = first.into_iter().flat_map(|a| a.children()).filter(|c| c.has_tag_name("staff-details")).find_map(|d| num::<i32>(d, "capo")).unwrap_or(0).min(12);
    if capo > 0 && (trans.1 as i32 - capo) % 12 == 0 {
        ins.trans = (trans.0 - crate::tunings::steps(capo) as i8, trans.1 - capo as i8);
    }
    let vol = midi.and_then(|m| num::<f32>(m, "volume")).map_or(1.0, |v| (v / 78.0).clamp(0.0, 1.25));
    let pan = midi.and_then(|m| num::<f32>(m, "pan")).map_or(0.0, |v| (v / 90.0).clamp(-1.0, 1.0));
    s.players.push(Player { id: pid, instr: ins.clone(), family: def.family.into(), volume: if vol == 0.0 { 1.0 } else { vol }, pan, mute: false, solo: false, loba: String::new() });
    let base = s.staves.len();
    let sids: Vec<Id> = (0..nst).map(|_| new_id()).collect();
    for k in 0..nst {
        let det = first.into_iter().flat_map(|a| a.children()).find(|c| c.has_tag_name("staff-details") && c.attribute("number").unwrap_or("1") == (k + 1).to_string());
        let lines = det.and_then(|d| num::<u8>(d, "staff-lines"));
        let mut tuning: Vec<u8> = vec![];
        let capo = det.and_then(|d| num::<u8>(d, "capo")).unwrap_or(0).min(12);
        if clefs[k] == Clef::Tab {
            for t in det.into_iter().flat_map(|d| d.children().filter(|c| c.has_tag_name("staff-tuning"))) {
                let step = txt(t, "tuning-step").and_then(|x| STEP_NAMES.iter().position(|n| *n == x)).unwrap_or(0) as i8;
                let p = Pitch::new(step, num::<f32>(t, "tuning-alter").unwrap_or(0.0) as i8, num(t, "tuning-octave").unwrap_or(3));
                tuning.push(p.midi().clamp(0, 127) as u8);
            }
            tuning.reverse();
            if tuning.is_empty() {
                tuning = if lines == Some(4) { BASS_TUNING.to_vec() } else { GUITAR_TUNING.to_vec() };
            }
        }
        let kind = match clefs[k] {
            Clef::Tab => StaffKind::Tab,
            Clef::Percussion => StaffKind::Percussion,
            _ => StaffKind::Standard,
        };
        let lines = if kind == StaffKind::Tab { tuning.len() as u8 } else { lines.unwrap_or(5).clamp(1, 5) };
        s.staves.push(Staff { id: sids[k], player: pid, kind, lines, clef: clefs[k], tuning, cents: vec![], capo, ring: false, tune_text: Default::default(), mirror: None, size: 1.0, ossia: None, hidden: false, extra_gap: 0.0, cells: vec![Arc::new(Cell::default()); s.bars.len()] });
    }
    // Players who change instrument name each one in the part list.
    let doubles: HashMap<&str, &str> = sp.into_iter().flat_map(|x| x.children()).filter(|c| c.has_tag_name("score-instrument")).filter_map(|c| Some((c.attribute("id")?, txt(c, "instrument-name").unwrap_or("")))).collect();
    let sounds: HashMap<&str, &str> = sp.into_iter().flat_map(|x| x.children()).filter(|c| c.has_tag_name("score-instrument")).filter_map(|c| Some((c.attribute("id")?, txt(c, "instrument-sound")?))).collect();
    let mut playing: Vec<Option<&str>> = vec![sp.and_then(|x| kid(x, "score-instrument")).and_then(|x| x.attribute("id")); nst];
    let (mut div, mut ts) = (1i64, TimeSig::new(4, 4));
    let mut open: HashMap<(String, String), Span> = HashMap::new();
    let mut shift = (-(trans.0 as i32), -(trans.1 as i32));
    let lines = verse_lines(part);
    for (b, meas) in part.children().filter(|c| c.has_tag_name("measure")).enumerate() {
        let mut pos: Tick = 0;
        let mut far: Tick = 0;
        let mut voices: BTreeMap<(usize, String), Voice> = BTreeMap::new();
        let mut last_start = 0;
    // Time already filled by figured bass under the next note.
    let mut figured = 0;
        // Where the notes of a chord go: with its first note.
        let mut lead: Option<(usize, String)> = None;
        let mut grace: Vec<Grace> = vec![];
        if pi > 0 {
            ts = s.time_at(b);
        }
        let mut nominal = s.bars[b].len.unwrap_or(ts.ticks());
        let implicit = meas.attribute("implicit") == Some("yes");
        for n in meas.children().filter(|n| n.is_element()) {
            let tk = |d: f64, div: i64| (d * Q as f64 / div as f64).round() as Tick;
            match n.tag_name().name() {
                "attributes" => {
                    if let Some(d) = num::<f64>(n, "divisions") {
                        div = (d.round() as i64).max(1);
                    }
                    if let Some(f) = kid(n, "key").and_then(|k| num::<i32>(k, "fifths")) {
                        // Stored in sounding pitch.
                        let t = kid(n, "transpose").map_or(shift, |t| {
                            let o: i32 = num(t, "octave-change").unwrap_or(0);
                            let c = num::<f32>(t, "chromatic").unwrap_or(0.0) as i32;
                            (-(num::<i32>(t, "diatonic").unwrap_or(0) + o * 7), -(c + o * 12))
                        });
                        let mut k = f - (t.1 * 7 - t.0 * 12);
                        if k > 7 { k -= 12 }
                        if k < -7 { k += 12 }
                        if (pi == 0 || s.bars[b].key.is_none()) && (b == 0 || s.key_at(b) != k as i8) {
                            s.bar_mut(b).key = Some(k as i8);
                        }
                    }
                    if let Some(t) = kid(n, "time").filter(|_| pi > 0) {
                        if xmllook::metre(t, &mut BTreeMap::new()).map_or(false, |m| m.0 as i64 * ts.den as i64 != ts.num as i64 * m.1 as i64) {
                            *said.entry("Parts with a time signature of their own were given the main one").or_default() += 1;
                        }
                    }
                    if let Some(t) = kid(n, "time").filter(|_| pi == 0) {
                        if let Some((n, d)) = xmllook::metre(t, said) {
                            ts = TimeSig { num: n, den: d, symbol: matches!(t.attribute("symbol"), Some("common" | "cut")) };
                        } else {
                            *said.entry("A time signature that can't be shown here was left as it was before").or_default() += 1;
                        }
                        s.bar_mut(b).time = Some(ts);
                        nominal = s.bars[b].len.unwrap_or(ts.ticks());
                    }
                    if let Some(t) = kid(n, "transpose") {
                        let o: i32 = num(t, "octave-change").unwrap_or(0);
                        let c = num::<f32>(t, "chromatic").unwrap_or(0.0) as i32;
                        let d = num::<i32>(t, "diatonic").unwrap_or_else(|| (c as f32 * 7.0 / 12.0).round() as i32);
                        let new = (-(d + o * 7), -(c + o * 12));
                        if b > 0 && new != shift {
                            let i2 = Instrument { trans: (-new.0 as i8, -new.1 as i8), ..ins.clone() };
                            s.cell_mut(base, b).instr = Some(i2);
                        }
                        shift = new;
                    }
                    for c in n.children().filter(|c| c.has_tag_name("clef")) {
                        let k = c.attribute("number").and_then(|x| x.parse::<usize>().ok()).unwrap_or(1) - 1;
                        if (b > 0 || pos > 0) && k < nst && clefs[k] != Clef::Tab {
                            let cl = read_clef(c, said);
                            s.cell_mut(base + k, b).clefs.push(ClefChange { tick: pos, clef: cl });
                        }
                    }
                }
                "backup" => pos = (pos - tk(num(n, "duration").unwrap_or(0.0), div)).max(0),
                "forward" => {
                    pos += tk(num(n, "duration").unwrap_or(0.0), div);
                    far = far.max(pos);
                }
                "print" => {
                    if b > 0 && pi == 0 {
                        if n.attribute("new-page") == Some("yes") {
                            s.setup.breaks.insert(b - 1, Break::Page);
                        } else if n.attribute("new-system") == Some("yes") {
                            s.setup.breaks.insert(b - 1, Break::System);
                        }
                    }
                }
                "barline" => {
                    let right = n.attribute("location").unwrap_or("right") == "right";
                    if let (true, Some(st)) = (right, txt(n, "bar-style")) {
                        s.bar_mut(b).barline = match st {
                            "light-light" => Barline::Double,
                            "light-heavy" if kid(n, "repeat").is_none() => Barline::Final,
                            "dashed" | "dotted" => Barline::Dashed,
                            "tick" => Barline::Tick,
                            "short" => Barline::Short,
                            "none" => Barline::Invisible,
                            _ => Barline::Normal,
                        };
                    }
                    if let Some(r) = kid(n, "repeat") {
                        if r.attribute("direction") == Some("forward") {
                            s.bar_mut(b).repeat_start = true;
                        } else {
                            s.bar_mut(b).repeat_end = r.attribute("times").and_then(|t| t.parse().ok()).unwrap_or(2).max(2);
                        }
                    }
                    if let (0, Some(e)) = (pi, kid(n, "ending")) {
                        let k = ("ending".to_string(), String::new());
                        if e.attribute("type") == Some("start") {
                            let t = e.text().map(|t| t.trim()).filter(|t| !t.is_empty()).or(e.attribute("number")).unwrap_or("1");
                            let t = if t.ends_with('.') { t.to_string() } else { format!("{t}.") };
                            open.insert(k, Span { id: new_id(), kind: SpanKind::Volta, staff: sids[0], b0: b, t0: 0, b1: b, t1: 0, voice: 0, text: t, side: 0, dx: 0.0, dy: 0.0, bend: Bend::default() });
                        } else if let Some(mut x) = open.remove(&k) {
                            x.b1 = b;
                            s.spans.push(x);
                        }
                    }
                }
                "figured-bass" => {
                    // It belongs to the note that follows; a second one stands later under the same note.
                    let k = n.next_siblings().find(|x| x.has_tag_name("note")).and_then(|x| num::<usize>(x, "staff")).unwrap_or(1).clamp(1, nst) - 1;
                    let t: Vec<String> = n.children().filter(|c| c.has_tag_name("figure")).map(|f| crate::figbass::from_xml(txt(f, "prefix"), txt(f, "figure-number"), txt(f, "suffix"))).filter(|x| !x.is_empty()).collect();
                    let at = pos + figured;
                    figured += tk(num(n, "duration").unwrap_or(0.0), div);
                    if !t.is_empty() {
                        s.cell_mut(base + k, b).marks.push(Mark { id: new_id(), tick: at, kind: MarkKind::Figures(crate::figbass::tidy(&t.join("/"))), dx: 0.0, dy: 0.0, look: Default::default() });
                    }
                }
                "harmony" => {
                    let (dx, dy) = xmllook::moved(n);
                    let k = num::<usize>(n, "staff").unwrap_or(1).clamp(1, nst) - 1;
                    let at = (pos + num::<f64>(n, "offset").map_or(0, |o| tk(o, div))).max(0);
                    let kind = kid(n, "kind");
                    let none = kind.and_then(|x| x.text()) == Some("none");
                    let r = kid(n, "root");
                    let acc = |a: f32| if a > 0.0 { "#" } else if a < 0.0 { "b" } else { "" };
                    if let (Some(_), false) = (r, none) {
                        // Several roots in one harmony are a polychord, the top chord first.
                        let mut names: Vec<String> = vec![];
                        for r in n.children().filter(|c| c.has_tag_name("root")) {
                        let after = |tag: &str| r.next_siblings().skip(1).take_while(|c| !c.has_tag_name("root")).find(|c| c.has_tag_name(tag));
                        let kind = after("kind");
                        let mut t = format!("{}{}", txt(r, "root-step").unwrap_or("C"), acc(num(r, "root-alter").unwrap_or(0.0)));
                        t += &match kind.and_then(|k| k.attribute("text")) {
                            Some(x) => x.to_string(),
                            None => match kind.and_then(|k| k.text()).unwrap_or("major") {
                                "minor" => "m",
                                "dominant" => "7",
                                "major-seventh" => "maj7",
                                "minor-seventh" => "m7",
                                "diminished" => "dim",
                                "diminished-seventh" => "dim7",
                                "half-diminished" => "m7b5",
                                "augmented" => "aug",
                                "major-sixth" => "6",
                                "minor-sixth" => "m6",
                                "dominant-ninth" => "9",
                                "major-ninth" => "maj9",
                                "minor-ninth" => "m9",
                                "suspended-fourth" => "sus4",
                                "suspended-second" => "sus2",
                                _ => "",
                            }
                            .to_string(),
                        };
                        // Added and altered notes follow the name, as in 7(b9,#11).
                        let more: Vec<String> = r.next_siblings().skip(1).take_while(|c| !c.has_tag_name("root")).filter(|c| c.has_tag_name("degree") && c.attribute("print-object") != Some("no")).filter_map(|c| {
                            let v = txt(c, "degree-value")?;
                            let a = acc(num(c, "degree-alter").unwrap_or(0.0));
                            Some(match txt(c, "degree-type") {
                                Some("subtract") => format!("no{v}"),
                                Some("add") if a.is_empty() => format!("add{v}"),
                                _ => format!("{a}{v}"),
                            })
                        }).filter(|x| !t.contains(x.as_str())).collect();
                        if !more.is_empty() {
                            t += &format!("({})", more.join(","));
                        }
                        if let Some(x) = after("bass") {
                            t += &format!("/{}{}", txt(x, "bass-step").unwrap_or("C"), acc(num(x, "bass-alter").unwrap_or(0.0)));
                        }
                        names.push(t);
                        }
                        s.cell_mut(base + k, b).marks.push(Mark { id: new_id(), tick: at, kind: MarkKind::Chord(names.join("|")), dx, dy, look: Default::default() });
                    }
                    if let Some(f) = kid(n, "frame") {
                        let c = num::<usize>(f, "frame-strings").unwrap_or(6).clamp(3, 10);
                        let mut v = vec![-1i8; c];
                        for x in f.children().filter(|x| x.has_tag_name("frame-note")) {
                            if let (Some(q), Some(fr)) = (num::<usize>(x, "string"), num::<i8>(x, "fret")) {
                                if q >= 1 && q <= c {
                                    v[c - q] = fr;
                                }
                            }
                        }
                        s.cell_mut(base + k, b).marks.push(Mark { id: new_id(), tick: at, kind: MarkKind::Frets(v), dx, dy, look: Default::default() });
                    }
                }
                "direction" => direction(s, n, b, (pos + num::<f64>(n, "offset").map_or(0, |o| tk(o, div))).max(0), base, nst, &sids, pi, &mut open, metro, said),
                "note" => {
                    let dur = tk(num(n, "duration").unwrap_or(0.0), div);
                    let chord = kid(n, "chord").is_some();
                    let k = num::<usize>(n, "staff").unwrap_or(1).clamp(1, nst) - 1;
                    let voice = txt(n, "voice").unwrap_or("1").to_string();
                    let perc = clefs[k] == Clef::Percussion;
                    let note = read_note(n, shift, perc, clefs[k] == Clef::Tab, said);
                    let base_t = txt(n, "type").and_then(|t| TYPES.iter().position(|x| *x == t)).map(|i| i as i8 - 1);
                    let dots = n.children().filter(|c| c.has_tag_name("dot")).count() as u8;
                    if kid(n, "grace").is_some() {
                        if let Some(x) = note {
                            if chord {
                                if let Some(g) = grace.last_mut() {
                                    g.notes.push(x);
                                }
                            } else {
                                grace.push(Grace { notes: vec![x], dur: Dur::new(base_t.unwrap_or(3), 0), slash: kid(n, "grace").unwrap().attribute("slash") == Some("yes") });
                            }
                        }
                        continue;
                    }
                    if chord {
                        let main = lead.clone().unwrap_or((k, voice));
                        if main.0 != k {
                            *said.entry("Chords spread over two staves were written on the staff of their first note").or_default() += 1;
                        }
                        if let (Some(x), Some(v)) = (note, voices.get_mut(&main)) {
                            if let Some(e) = v.evs.last_mut() {
                                e.1.notes.push(x);
                                e.1.notes.sort_by_key(|n| (n.pitch.tone(), n.pitch.diatonic()));
                            }
                        }
                        continue;
                    }
                    if let Some(id) = kid(n, "instrument").and_then(|x| x.attribute("id")).filter(|_| !perc && clefs[k] != Clef::Tab) {
                        if playing[k].map_or(false, |p| p != id) {
                            let label = doubles.get(id).copied().unwrap_or("");
                            let now = (-shift.0 as i8, -shift.1 as i8);
                            let to = CATALOG.iter().find(|d| d.name.eq_ignore_ascii_case(label)).or_else(|| sounds.get(id).and_then(|x| x.strip_prefix("villawolf.").map_or_else(|| xmllook::by_sound(x, now), crate::model::def)));
                            if let Some(d) = to {
                                if pos > 0 {
                                    *said.entry("A change of instrument inside a bar was moved to the start of that bar").or_default() += 1;
                                }
                                s.cell_mut(base + k, b).instr = Some(Instrument { trans: now, ..d.instrument() });
                            } else {
                                *said.entry("A change to an instrument that isn't in the list here was skipped").or_default() += 1;
                            }
                        }
                        playing[k] = Some(id);
                    }
                    lead = Some((k, voice.clone()));
                    last_start = pos;
                    let start = pos;
                    figured = 0;
                    pos += dur;
                    far = far.max(pos);
                    let whole = kid(n, "rest").map_or(false, |r| r.attribute("measure") == Some("yes")) || (note.is_none() && base_t.is_none());
                    if whole && dur >= nominal.min(far) {
                        continue;
                    }
                    let mut e = Event::new(Dur::new(base_t.unwrap_or(2), dots.min(3)), note.into_iter().collect());
                    if base_t.is_none() {
                        match (-1..=7).flat_map(|b| [1u8, 0].map(|d| Dur::new(b, d))).find(|d| d.ticks() == dur) {
                            Some(d) => e.dur = d,
                            None => {
                                if !e.is_rest() {
                                    hints.lost.push((name.to_string(), b + 1));
                                }
                                continue;
                            }
                        }
                    }
                    if let Some(t) = kid(n, "time-modification") {
                        let (a, m) = (num::<u16>(t, "actual-notes").unwrap_or(3), num::<u16>(t, "normal-notes").unwrap_or(2));
                        let nb = txt(t, "normal-type").and_then(|t| TYPES.iter().position(|x| *x == t)).map(|i| i as i8 - 1).unwrap_or(e.dur.base);
                        if a > 0 && m > 0 && a != m {
                            e.tup = Some(Tup { id: 0, n: a, m, base: nb });
                        }
                    }
                    // Two notes trembling into each other are written with double their length.
                    let pair = n.descendants().find(|c| c.has_tag_name("tremolo") && matches!(c.attribute("type"), Some("start" | "stop")));
                    if let (Some(p), Some(2)) = (pair, e.tup.filter(|u| u.m == 1).map(|u| u.n)) {
                        e.tup = None;
                        e.dur.base += 1;
                        e.trem = p.text().and_then(|t| t.trim().parse().ok()).unwrap_or(3);
                        *said.entry("Tremolos between two notes became a tremolo on each note").or_default() += 1;
                    }
                    e.cue = kid(n, "cue").is_some() || kid(n, "type").and_then(|t| t.attribute("size")) == Some("cue");
                    e.color = xmllook::color(n).or_else(|| kid(n, "notehead").and_then(xmllook::color));
                    if txt(n, "stem") == Some("none") && matches!(&e.notes[..], [n] if n.head == Head::Slash) {
                        e.slash = Slash::Time;
                    }
                    e.hidden = n.attribute("print-object") == Some("no");
                    e.grace = std::mem::take(&mut grace);
                    if !e.notes.is_empty() {
                        hints.looks.insert(e.id, xmllook::hint(n, beams));
                    }
                    for l in n.children().filter(|c| c.has_tag_name("lyric")) {
                        // Two syllables sung on one note come as several texts with a sign between.
                        let t = l.children().filter(|c| c.has_tag_name("text") || c.has_tag_name("elision")).map(|c| if c.has_tag_name("elision") { c.text().unwrap_or("‿") } else { c.text().unwrap_or("").trim() }).collect::<String>();
                        if t.is_empty() {
                            continue;
                        }
                        // The verse is a number, or a name that ends in one.
                        let no = verse_no(l);
                        let no = lines.get(&no).copied().unwrap_or(no);
                        if figures(l) {
                            // Fonts made for figured bass draw it with ordinary letters. Eisenach's are known.
                            let known = l.descendants().filter_map(|x| x.attribute("font-family")).any(|f| f.to_lowercase().contains("eisenach"));
                            for c in t.chars().filter(|c| !c.is_whitespace()) {
                                match crate::figbass::from_eisenach(c).filter(|_| known) {
                                    Some(f) => {
                                        let v = &mut s.cell_mut(base + k, b).marks;
                                        if !v.iter().any(|m| m.tick == start && matches!(m.kind, MarkKind::Figures(_))) {
                                            v.push(Mark { id: new_id(), tick: start, kind: MarkKind::Figures(f.into()), dx: 0.0, dy: 0.0, look: Default::default() });
                                        }
                                    }
                                    None => *said.entry("Signs of a figured bass font that aren't known here were left out").or_default() += 1,
                                }
                            }
                            continue;
                        }
                        if no > 4 {
                            *said.entry("Verses after the fourth were left out").or_default() += 1;
                            continue;
                        }
                        let syl = l.children().filter(|c| c.has_tag_name("syllabic")).last().and_then(|c| c.text()).map(|t| t.trim());
                        e.lyrics.push(Lyric { text: t, hyphen: matches!(syl, Some("begin" | "middle")), verse: no as u8 - 1, look: Default::default() });
                    }
                    let mut tup_end = false;
                    let v_ix = voice.parse::<usize>().map_or(0, |v| (v.max(1) - 1) % 4) as u8;
                    for nt in n.children().filter(|c| c.has_tag_name("notations")) {
                        for x in nt.children().filter(|c| c.is_element()) {
                            let no = x.attribute("number").unwrap_or("1").to_string();
                            let kind = match x.tag_name().name() {
                                "slur" => Some(SpanKind::Slur),
                                "glissando" if x.attribute("line-type") != Some("wavy") => Some(SpanKind::GlissLine),
                                "glissando" => Some(SpanKind::GlissWavy),
                                "slide" if n.children().any(|q| q.has_tag_name("notations")) && x.attribute("number") != Some("6") => Some(SpanKind::GlissLine),
                                _ => None,
                            };
                            if let Some(kind) = kind {
                                let key = (x.tag_name().name().to_string(), format!("{k}/{no}"));
                                match x.attribute("type") {
                                    Some("start") => {
                                        // A stop on this very note may still be open under the same number.
                                        open.insert(key, Span { id: new_id(), kind, staff: sids[k], b0: b, t0: start, b1: b, t1: start, voice: v_ix, text: if kind == SpanKind::GlissLine { x.text().unwrap_or("").trim().into() } else { String::new() }, side: 0, dx: 0.0, dy: 0.0, bend: Bend::default() });
                                    }
                                    Some("stop") => {
                                        if let Some(mut z) = open.remove(&key) {
                                            (z.b1, z.t1) = (b, start);
                                            if (z.b0, z.t0) < (z.b1, z.t1) {
                                                s.spans.push(z);
                                            }
                                        }
                                    }
                                    _ => {}
                                }
                                continue;
                            }
                            match x.tag_name().name() {
                                "tuplet" if x.attribute("type") == Some("stop") => tup_end = true,
                                "tuplet" if x.attribute("show-number") == Some("none") => *said.entry("Tuplet numbers that were hidden are shown").or_default() += 1,
                                "fermata" => e.art |= art::FERMATA,
                                "arpeggiate" => {
                                    e.arpeggio = true;
                                    e.arp_dir = match x.attribute("direction") {
                                        Some("up") => 1,
                                        Some("down") => -1,
                                        _ => 0,
                                    };
                                }
                                "articulations" | "ornaments" | "technical" => {
                                    let wave = x.children().any(|c| c.has_tag_name("wavy-line") && c.attribute("type") == Some("start"));
                                    for a in x.children().filter(|c| c.is_element()) {
                                        let t = a.tag_name().name();
                                        if t == "trill-mark" && wave {
                                            continue; // the line draws its own sign
                                        }
                                        if t == "wavy-line" {
                                            let key = ("wavy-line".to_string(), format!("{k}/{}", a.attribute("number").unwrap_or("1")));
                                            match a.attribute("type") {
                                                Some("start") => {
                                                    open.insert(key, Span { id: new_id(), kind: SpanKind::Trill, staff: sids[k], b0: b, t0: start, b1: b, t1: start, voice: v_ix, text: String::new(), side: 0, dx: 0.0, dy: 0.0, bend: Bend::default() });
                                                }
                                                Some("stop") => {
                                                    if let Some(mut z) = open.remove(&key) {
                                                        (z.b1, z.t1) = (b, start);
                                                        s.spans.push(z);
                                                    }
                                                }
                                                _ => {}
                                            }
                                            continue;
                                        }
                                        if t == "harmonic" && a.children().any(|c| c.has_tag_name("natural") || c.has_tag_name("artificial")) {
                                            continue; // read with the note
                                        }
                                        if t == "other-articulation" && a.text() == Some("damp all strings") {
                                            e.art |= art::DAMP;
                                            continue;
                                        }
                                        if t == "bend" && kid(a, "with-bar").is_some() {
                                            let v = num::<f32>(a, "bend-alter").unwrap_or(0.0);
                                            if kid(a, "release").is_some() {
                                                e.play.whammy.0.push((1.0, 0.0));
                                            } else if kid(a, "pre-bend").is_some() {
                                                e.play.whammy = Curve(vec![(0.0, v)]);
                                            } else {
                                                e.play.whammy = Curve(vec![(0.0, 0.0), (0.5, v)]);
                                            }
                                            continue;
                                        }
                                        if a.text().is_some_and(|t| t.starts_with("touched at fret ")) {
                                            continue;
                                        }
                                        if t == "tap" {
                                            e.play.strike = Strike::Tap;
                                            continue;
                                        }
                                        if let Some(x) = (t == "other-technical").then(|| crate::fretcmd::SAID.iter().find(|x| Some(x.0) == a.text())).flatten() {
                                            // The note has it already; here is what belongs to the chord.
                                            (x.2)(&mut Note::new(Pitch::new(0, 0, 4)), &mut e.play);
                                            continue;
                                        }
                                        if let Some(f) = art::ALL.iter().find(|f| f.2 == t) {
                                            e.art |= f.0;
                                        } else {
                                            match t {
                                                "tremolo" if a.attribute("type") == Some("unmeasured") => e.trem = 6,
                                                "tremolo" => e.trem = a.text().and_then(|t| t.trim().parse().ok()).unwrap_or(3),
                                                // On strings each note has its own.
                                                "fingering" if kid(x, "string").is_some() && left_hand(a.text().unwrap_or("")).is_some() => {}
                                                "fingering" => e.finger = a.text().unwrap_or("").trim().into(),
                                                "pluck" | "string" | "fret" | "bend" | "hammer-on" | "pull-off" => {}
                                                _ => *said.entry("Some rarely used playing marks have no equivalent here yet and were skipped").or_default() += 1,
                                            }
                                        }
                                    }
                                }
                                "tied" if x.attribute("type") == Some("let-ring") => e.art |= art::LV,
                                "tuplet" | "tied" | "slide" => {}
                                _ => *said.entry("Some rarely used playing marks have no equivalent here yet and were skipped").or_default() += 1,
                            }
                        }
                    }
                    if tup_end {
                        // Marker for the grouping pass below.
                        if let Some(t) = &mut e.tup {
                            t.id = 1;
                        }
                    }
                    voices.entry((k, voice)).or_default().evs.push((start, e));
                }
                "sound" => {
                    if let (Some(t), false) = (n.attribute("tempo").and_then(|t| t.parse::<f32>().ok()), *metro) {
                        *metro = true;
                        s.bar_mut(b).tempos.push(Tempo { id: new_id(), tick: pos, text: String::new(), bpm: t, beat: Dur::new(2, 0), show_bpm: false, capsule: false, dx: 0.0, dy: 0.0, look: Default::default() });
                    }
                }
                _ => {}
            }
            let _ = last_start;
        }
        // Irregular bars take the length of what is in them.
        let real = {
            // The file's own time units may not divide evenly.
            let (l, grid) = (lens[b], Q / 32);
            if (l - ts.ticks()).abs() < Q / 64 { ts.ticks() } else { (l + grid / 2) / grid * grid }
        };
        let len = if pi == 0 && real > 0 && real != ts.ticks() && (implicit || real > ts.ticks() || b == 0) {
            s.bar_mut(b).len = Some(real);
            real
        } else {
            s.bars[b].len.unwrap_or(ts.ticks())
        };
        // Number the voices of each staff in the order they came.
        let mut slot: HashMap<usize, usize> = HashMap::new();
        let crowd: Vec<usize> = (0..nst).map(|k| voices.keys().filter(|x| x.0 == k).count()).collect();
        for ((k, _), v) in voices {
            let i = slot.entry(k).or_insert(0);
            if *i > 3 {
                *said.entry("Bars with more than four voices on one staff kept the first four").or_default() += 1;
                continue;
            }
            let (evs, whole) = settle(v.evs, len, ts, crowd[k] > 1);
            if let Some(evs) = evs {
                if evs.iter().any(|e| !e.is_rest() || e.art != 0 || e.hidden) {
                    s.cell_mut(base + k, b).voices[*i] = evs;
                }
            }
            if !whole {
                hints.lost.push((name.to_string(), b + 1));
            }
            *i += 1;
        }
    }
    (0..nst).for_each(|k| s.spot_slashes(base + k));
    // Tablature that repeats the staff above becomes linked again.
    for k in 1..nst {
        if clefs[k] == Clef::Tab && clefs[k - 1] != Clef::Tab {
            let sound = |i: usize| -> Vec<Vec<i32>> { s.staves[i].cells.iter().flat_map(|c| c.voices.iter().flatten().map(|e| e.notes.iter().map(|n| n.pitch.midi()).collect())).collect() };
            if sound(base + k) == sound(base + k - 1) {
                // Strings chosen on the tablature are worth keeping.
                for b in 0..s.bars.len() {
                    let tab = s.staves[base + k].cells[b].clone();
                    for v in 0..4 {
                        for (q, e) in tab.voices[v].iter().enumerate() {
                            for (j, n) in e.notes.iter().enumerate() {
                                let auto = tab_frets(&e.notes.iter().map(|n| Note { string: None, ..n.clone() }).collect::<Vec<_>>(), &s.staves[base + k].open());
                                let chosen = n.string.filter(|x| !auto.iter().any(|a| a.0 == j && a.1 == *x));
                                if chosen.is_some() || !n.bend.is_empty() || n.slide != Slide::No {
                                    if let Some(t) = s.cell_mut(base + k - 1, b).voices[v].get_mut(q).and_then(|e| e.notes.get_mut(j)) {
                                        t.string = chosen;
                                        if t.bend.is_empty() {
                                            t.bend = n.bend.clone();
                                        }
                                        if t.slide == Slide::No {
                                            t.slide = n.slide;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                s.staves[base + k].mirror = Some(sids[k - 1]);
                s.staves[base + k].cells = vec![Arc::new(Cell::default()); s.bars.len()];
            }
        }
    }
    let name = s.player(pid).unwrap().instr.name.clone();
    let setup = part_setup(&s.setup);
    s.parts.push(Part { id: new_id(), name, players: vec![pid], setup, own: Default::default() });
    Ok(())
}

/// Turn loose events into a voice that fills its bar: group tuplets, fill holes with rests.
/// Holes stay unprinted when another voice shares the staff, as they were in the file.
/// Also says whether every note found its place.
fn settle(evs: Vec<(Tick, Event)>, len: Tick, ts: TimeSig, hide: bool) -> (Option<Vec<Event>>, bool) {
    // Rounding in the file's own time units can leave tiny differences.
    let slack = Q / 64;
    let near = |a: Tick, b: Tick| (a - b).abs() <= slack;
    let quiet = |v: Vec<Event>| v.into_iter().map(move |e| Event { hidden: hide, ..e });
    let sum = |v: &[Event]| v.iter().map(|e| e.ticks()).sum::<Tick>();
    let mut out: Vec<Event> = vec![];
    let mut whole = true;
    let mut i = 0;
    while i < evs.len() {
        let (at, e) = &evs[i];
        let pos = sum(&out);
        if *at + slack < pos {
            whole &= e.is_rest();
            i += 1;
            continue;
        }
        let gap = |to: Tick| -> Vec<Event> { if to > pos + slack { quiet(fill_rests(pos, (to + Q / 64) / (Q / 32) * (Q / 32), ts)).collect() } else { vec![] } };
        let Some(t) = e.tup else {
            out.extend(gap(*at));
            out.push(e.clone());
            i += 1;
            continue;
        };
        // The usual case: the group is complete, one note after another.
        let mut j = i;
        let mut run = 0;
        let mut shut = false;
        while j < evs.len() && !shut && near(evs[j].0, at + run) {
            let Some(u) = evs[j].1.tup.filter(|u| (u.n, u.m) == (t.n, t.m)) else { break };
            run += evs[j].1.ticks();
            shut = u.id == 1 || run == t.total();
            j += 1;
        }
        // Find the unit that makes the written notes a complete group.
        let full = (0..=7).find(|b| Dur::new(*b, 0).ticks() * t.m as i64 == run);
        // Long enough, but the file does not end a group there and it starts off the beat:
        // the voice came in halfway through one group and ran on into the next.
        let astray = run == t.total() && evs[j - 1].1.tup.map_or(false, |u| u.id != 1) && !near(at % run, 0) && !near(at % run, run);
        let group = |out: &mut Vec<Event>, base: i8| {
            let id = new_id();
            out.extend(gap(*at));
            out.extend(evs[i..j].iter().map(|x| Event { tup: Some(Tup { id, base, ..t }), ..x.1.clone() }));
        };
        if let Some(base) = full.filter(|_| !astray) {
            group(&mut out, base);
            i = j;
            continue;
        }
        // A voice that enters or stops inside a group: rebuild the group around it.
        let mut found = None;
        for base in [t.base, t.base - 1, t.base + 1, t.base - 2, t.base + 2].into_iter().filter(|b| (0..=7).contains(b)) {
            let g = Tup { id: new_id(), base, ..t };
            let from = (at + slack) / g.total() * g.total();
            let to = from + g.total();
            if from < pos || to > len {
                continue;
            }
            let end = i + evs[i..].iter().take_while(|x| x.0 + slack < to).count();
            if evs[i..end].iter().any(|x| x.1.tup.map(|u| (u.n, u.m)) != Some((t.n, t.m)) || x.0 + x.1.ticks() > to + slack) {
                continue;
            }
            let mut v: Vec<Event> = vec![];
            for (a, x) in &evs[i..end] {
                let grid = Q / 32;
                let written = ((a - from) * t.n as i64 / t.m as i64 + grid / 2) / grid * grid;
                let now = from + sum(&v);
                v.extend(quiet(fill_tup(now, from + written * t.m as i64 / t.n as i64, from, g)));
                v.push(Event { tup: Some(g), ..x.clone() });
            }
            let now = from + sum(&v);
            v.extend(quiet(fill_tup(now, to, from, g)));
            if sum(&v) == g.total() {
                found = Some((from, end, v));
                break;
            }
        }
        if let Some((from, end, v)) = found {
            out.extend(gap(from));
            out.extend(v);
            i = end;
        } else if let Some(base) = full {
            group(&mut out, base);
            i = j;
        } else {
            whole &= e.is_rest();
            i += 1;
        }
    }
    let pos = sum(&out);
    if pos < len {
        out.extend(quiet(fill_rests(pos, len, ts)));
    }
    let fits = sum(&out) == len;
    (fits.then_some(out), whole && fits)
}

fn read_note(n: Node, shift: (i32, i32), perc: bool, tab: bool, said: &mut BTreeMap<&'static str, usize>) -> Option<Note> {
    let step = |t: &str| STEP_NAMES.iter().position(|x| *x == t).map(|x| x as i8);
    let head = match txt(n, "notehead") {
        Some("x") => Head::Cross,
        Some("cross") => Head::Plus,
        Some("diamond") => Head::Diamond,
        Some("slash") => Head::Slash,
        Some("triangle") => Head::Triangle,
        Some("circle-x") => Head::CircleX,
        Some("none") => Head::Headless,
        Some("inverted triangle") => Head::TriangleDown,
        Some("square") => Head::Square,
        Some("circled") => Head::Circled,
        Some("arrow up") => Head::ArrowUp,
        Some("arrow down") => Head::ArrowDown,
        Some("cluster") => Head::Cluster,
        Some("other") if kid(n, "notehead").and_then(|h| h.attribute("smufl")) == Some("noteheadMoonBlack") => Head::Moon,
        None | Some("normal") => Head::Normal,
        Some(_) => {
            *said.entry("Unusual notehead shapes were changed to round ones").or_default() += 1;
            Head::Normal
        }
    };
    let mut note = if let Some(p) = kid(n, "pitch") {
        let a = num::<f32>(p, "alter").unwrap_or(0.0);
        let w = Pitch::new(step(txt(p, "step")?)?, 0, num(p, "octave")?).with(Alt::of((a * 100.0).round() as i32));
        Note::new(if perc { w } else { w.transpose(-shift.0, -shift.1) })
    } else if let Some(u) = kid(n, "unpitched") {
        Note::new(Pitch::new(txt(u, "display-step").and_then(step).unwrap_or(0), 0, num(u, "display-octave").unwrap_or(5)))
    } else {
        return None;
    };
    note.head = head;
    note.paren = kid(n, "notehead").and_then(|h| h.attribute("parentheses")) == Some("yes");
    note.tie = n.children().any(|c| c.has_tag_name("tie") && c.attribute("type") == Some("start"));
    if let Some(a) = kid(n, "accidental") {
        if a.attribute("parentheses") == Some("yes") {
            note.acc = AccMode::Paren;
        } else if a.attribute("cautionary") == Some("yes") {
            note.acc = AccMode::Show;
        }
    }
    for nt in n.children().filter(|c| c.has_tag_name("notations")) {
        if let Some(t) = kid(nt, "technical") {
            note.string = num::<u8>(t, "string").map(|s| s.saturating_sub(1)).filter(|_| tab || kid(t, "fret").is_none());
            let bends: Vec<Node> = t.children().filter(|c| c.has_tag_name("bend") && kid(*c, "with-bar").is_none()).collect();
            if let Some(b) = bends.first() {
                let is = |name: &str| bends.iter().any(|b| kid(*b, name).is_some());
                note.bend = crate::fretcmd::bend_like(is("pre-bend"), is("release"), num::<f32>(*b, "bend-alter").unwrap_or(0.0).abs());
            }
            if kid(t, "string").is_some() {
                note.lh = txt(t, "fingering").and_then(left_hand);
            }
            note.rh = txt(t, "pluck").and_then(|p| ["p", "i", "m", "a", "c"].iter().position(|x| *x == p.trim())).map(|f| f as u8);
            note.hopo = t.children().any(|c| matches!(c.tag_name().name(), "hammer-on" | "pull-off") && c.attribute("type") == Some("start"));
            let said = |w: &str| t.children().filter(|c| c.has_tag_name("other-technical")).find_map(|c| c.text()?.strip_prefix(w)?.parse::<f32>().ok());
            if let Some(h) = kid(t, "harmonic") {
                if kid(h, "natural").is_some() {
                    note.harm = Harm { kind: HarmKind::Natural, node: said("touched at fret ").or(num::<f32>(t, "fret").filter(|f| *f > 0.0)).unwrap_or(12.0) };
                } else if kid(h, "artificial").is_some() {
                    note.harm = Harm { kind: HarmKind::Artificial, node: 12.0 };
                }
            }
            for x in t.children().filter(|c| c.has_tag_name("other-technical")) {
                if let Some(x) = crate::fretcmd::SAID.iter().find(|q| Some(q.0) == x.text()) {
                    (x.2)(&mut note, &mut Play::default());
                }
            }
        }
        if note.slide == Slide::No && nt.children().any(|c| c.has_tag_name("slide") && c.attribute("type") == Some("start") && c.attribute("number") == Some("6")) {
            note.slide = Slide::Shift;
        }
    }
    Some(note)
}

fn left_hand(t: &str) -> Option<u8> {
    ["0", "1", "2", "3", "4", "T"].iter().position(|x| *x == t.trim()).map(|f| f as u8)
}

/// A tempo written as text with a note symbol in it, like "Lively (♩ = 120)": the words, the note and the number.
fn drawn_tempo(types: &[Node]) -> Option<(String, Dur, f32)> {
    let at = types.iter().position(|t| t.has_tag_name("symbol"))?;
    let name = types[at].text()?.trim().strip_prefix("metNote")?;
    let base = ["Whole", "Half", "Quarter", "8th", "16th"].iter().position(|x| name.trim_end_matches("Up").trim_end_matches("Down") == *x)? as i8;
    let mut rest = &types[at + 1..];
    let dot = rest.first().map_or(false, |t| t.has_tag_name("symbol") && t.text().map(str::trim) == Some("metAugmentationDot"));
    if dot {
        rest = &rest[1..];
    }
    let words = |v: &[Node]| -> Option<String> { v.iter().map(|t| t.text().filter(|_| t.has_tag_name("words"))).collect() };
    let n = words(rest)?.trim().strip_prefix('=')?.trim_matches(|c: char| c == ')' || c.is_whitespace()).parse::<f32>().ok()?;
    let before = words(&types[..at])?.trim().trim_end_matches('(').trim().to_string();
    Some((before, Dur::new(base, dot as u8), n))
}

#[allow(clippy::too_many_arguments)]
fn direction(s: &mut Score, n: Node, b: usize, at: Tick, base: usize, nst: usize, sids: &[Id], pi: usize, open: &mut HashMap<(String, String), Span>, metro: &mut bool, said: &mut BTreeMap<&'static str, usize>) {
    let k = num::<usize>(n, "staff").unwrap_or(1).clamp(1, nst) - 1;
    let types: Vec<Node> = n.children().filter(|c| c.has_tag_name("direction-type")).flat_map(|d| d.children().filter(|c| c.is_element())).collect();
    let sound = kid(n, "sound");
    let bpm = sound.and_then(|x| x.attribute("tempo")).and_then(|t| t.parse::<f32>().ok());
    let met = types.iter().find(|t| t.has_tag_name("metronome"));
    let words: Vec<&Node> = types.iter().filter(|t| t.has_tag_name("words")).collect();
    let text = words.iter().filter_map(|w| w.text()).collect::<Vec<_>>().join(" ").trim().to_string();
    let mark = |s: &mut Score, kind: MarkKind, from: Node| {
        let (dx, dy) = xmllook::moved(from);
        s.cell_mut(base + k, b).marks.push(Mark { id: new_id(), tick: at, kind, dx, dy, look: Default::default() });
    };
    let mut span = |s: &mut Score, kind: Option<SpanKind>, tag: &str, no: &str, ty: Option<&str>, extra: &str| {
        let key = (tag.to_string(), format!("{k}/{no}"));
        match (ty, kind) {
            (Some("stop"), _) => {
                if let Some(mut x) = open.remove(&key) {
                    // Lines end on the last note that starts before the stop.
                    let (mut bb, mut t1) = (b, at);
                    if t1 == 0 && bb > x.b0 {
                        bb -= 1;
                        t1 = s.bar_len(bb);
                    }
                    let mut best = if bb == x.b0 { x.t0 } else { 0 };
                    if bb < b {
                        for v in &s.cell(base + k, bb).voices {
                            let mut p = 0;
                            for e in v {
                                if p < t1 && p > best {
                                    best = p;
                                }
                                p += e.ticks();
                            }
                        }
                    } else {
                        // The bar isn't assembled yet; settle for the last beat before the stop.
                        best = best.max((t1 - 1).max(0) / Q * Q);
                    }
                    (x.b1, x.t1) = (bb, best);
                    if tag == "wedge" && !extra.is_empty() {
                        x.text = extra.into();
                    }
                    s.spans.push(x);
                }
            }
            (Some(_), Some(kind)) => {
                open.insert(key, Span { id: new_id(), kind, staff: sids[k], b0: b, t0: at.min(s.bar_len(b) - 1), b1: b, t1: at, voice: 0, text: extra.into(), side: 0, dx: 0.0, dy: 0.0, bend: Bend::default() });
            }
            _ => {}
        }
    };
    let dashes = types.iter().find(|t| t.has_tag_name("dashes"));
    if let Some(d) = dashes {
        let kind = match text.trim_end_matches('.').to_lowercase().as_str() {
            "rit" | "rall" | "ritardando" | "rallentando" => Some(SpanKind::Rit),
            "accel" | "accelerando" => Some(SpanKind::Accel),
            "p.m" => Some(SpanKind::PalmMute),
            "let ring" => Some(SpanKind::LetRing),
            t if t.is_empty() || ["cresc", "decresc", "dim"].iter().any(|w| t.starts_with(w)) => None,
            _ if text.contains(['I', 'V', 'X']) && text.trim().trim_start_matches('½').trim_start_matches('C').chars().all(|c| "IVX".contains(c)) => Some(SpanKind::Barre),
            _ => Some(SpanKind::Words),
        };
        if kind.is_some() || d.attribute("type") == Some("stop") {
            span(s, kind, "dashes", d.attribute("number").unwrap_or("1"), d.attribute("type"), if matches!(kind, Some(SpanKind::Words | SpanKind::Barre)) { text.trim() } else { "" });
            return;
        }
    }
    // Lines with an arrow at the end: notes held on, and changes from one way of playing to another.
    if let Some(d) = types.iter().find(|t| t.has_tag_name("bracket")) {
        let no = d.attribute("number").unwrap_or("1");
        let arrow = d.attribute("line-end") == Some("arrow");
        match d.attribute("type") {
            Some("start") if d.attribute("line-end") == Some("none") => {
                let kind = match d.attribute("line-type") {
                    _ if !text.is_empty() => SpanKind::Change,
                    Some("wavy") => SpanKind::Wave,
                    _ => SpanKind::Hold,
                };
                span(s, Some(kind), "bracket", no, Some("start"), &text);
                return;
            }
            Some("stop") => {
                let n = s.spans.len();
                span(s, None, "bracket", no, Some("stop"), "");
                if s.spans.len() > n {
                    let x = s.spans.last_mut().unwrap();
                    if x.kind == SpanKind::Change || !text.is_empty() {
                        x.kind = SpanKind::Change;
                        x.text = format!("{}|{text}", x.text);
                        return;
                    } else if arrow {
                        return;
                    }
                    s.spans.pop();
                }
            }
            _ => {}
        }
    }
    let jump = sound.and_then(|x| {
        let low = text.to_lowercase();
        let (fine, coda) = (low.contains("fine"), low.contains("coda"));
        if x.attribute("dacapo").is_some() {
            Some(if fine { Jump::DaCapoFine } else if coda { Jump::DaCapoCoda } else { Jump::DaCapo })
        } else if x.attribute("dalsegno").is_some() {
            Some(if fine { Jump::DalSegnoFine } else if coda { Jump::DalSegnoCoda } else { Jump::DalSegno })
        } else if x.attribute("tocoda").is_some() {
            Some(Jump::ToCoda)
        } else if x.attribute("fine").is_some() {
            Some(Jump::Fine)
        } else {
            None
        }
    });
    if let Some(j) = jump {
        if !s.bars[b].jumps.contains(&j) {
            s.bar_mut(b).jumps.push(j);
        }
        return;
    }
    let drawn = if met.is_none() { drawn_tempo(&types) } else { None };
    if bpm.is_some() || met.is_some() || drawn.is_some() {
        if pi == 0 || !*metro {
            *metro = true;
            let mut beat = Dur::new(2, 0);
            let mut n = bpm.unwrap_or(120.0);
            if let Some(m) = met {
                let b0 = txt(*m, "beat-unit").and_then(|t| TYPES.iter().position(|x| *x == t)).unwrap_or(3) as i8 - 1;
                beat = Dur::new(b0, kid(*m, "beat-unit-dot").is_some() as u8);
                let per = txt(*m, "per-minute").and_then(|t| t.trim_matches(|c: char| !c.is_ascii_digit()).parse::<f32>().ok());
                n = per.unwrap_or_else(|| bpm.map_or(120.0, |q| q * Q as f32 / beat.ticks() as f32));
            }
            let shown = met.is_some() || drawn.is_some();
            let mut text = text.clone();
            if let Some((t, d, x)) = drawn {
                (text, beat, n) = (t, d, x);
            }
            let place = words.first().copied().or(met).map_or((0.0, 0.0), |w| xmllook::moved(*w));
            s.bar_mut(b).tempos.push(Tempo { id: new_id(), tick: at, text, bpm: n.clamp(5.0, 999.0), beat, show_bpm: shown, capsule: words.iter().any(|w| w.attribute("enclosure") == Some("bracket")), dx: place.0, dy: place.1, look: Default::default() });
        }
        return;
    }
    if text == crate::staffdraw::SAME {
        mark(s, MarkKind::Chord(text), *words[0]);
    } else if !text.is_empty() {
        let w = words[0];
        let style = if w.attribute("enclosure") == Some("bracket") {
            TextStyle::Capsule
        } else if w.attribute("enclosure").map_or(false, |e| e != "none") {
            TextStyle::Boxed
        } else if w.attribute("font-style") == Some("italic") || n.attribute("placement") == Some("below") {
            TextStyle::Expression
        } else {
            TextStyle::Technique
        };
        mark(s, MarkKind::Text(text, style), *w);
    }
    for t in types {
        let ty = t.attribute("type");
        let no = t.attribute("number").unwrap_or("1");
        match t.tag_name().name() {
            "dynamics" => {
                for d in t.children().filter(|c| c.is_element()) {
                    let v = if d.has_tag_name("other-dynamics") { d.text().unwrap_or("").to_string() } else { d.tag_name().name().to_string() };
                    if !v.is_empty() {
                        mark(s, MarkKind::Dynamic(v), t);
                    }
                }
            }
            "other-direction" => {
                let id = t.attribute("smufl").unwrap_or("");
                if let Some(x) = crate::signs::sign(id) {
                    mark(s, MarkKind::Symbol(Sym { id: id.into(), stand: x.stand, ..Default::default() }), t);
                }
            }
            "wedge" => span(s, Some(if ty == Some("diminuendo") { SpanKind::Dim } else { SpanKind::Cresc }), "wedge", no, ty, if t.attribute("niente") == Some("yes") { NIENTE } else { "" }),
            "octave-shift" => {
                let big = t.attribute("size") == Some("15");
                let kind = match (ty, big) {
                    (Some("down"), false) => SpanKind::Oct8va,
                    (Some("down"), true) => SpanKind::Oct15ma,
                    (_, false) => SpanKind::Oct8vb,
                    _ => SpanKind::Oct15mb,
                };
                span(s, Some(kind), "octave", no, ty, "");
            }
            "pedal" if ty == Some("change") || ty == Some("continue") => {}
            "pedal" => span(s, Some(SpanKind::Pedal), "pedal", "1", ty, if t.attribute("line") == Some("yes") { "" } else { "star" }),
            "rehearsal" => {
                if pi == 0 || s.bars[b].rehearsal.is_none() {
                    s.bar_mut(b).rehearsal = Some(Rehearsal { text: t.text().unwrap_or("").trim().into(), dx: xmllook::moved(t).0, dy: xmllook::moved(t).1, look: Default::default() });
                }
            }
            "segno" | "coda" => {
                let j = if t.has_tag_name("segno") { Jump::Segno } else { Jump::Coda };
                if !s.bars[b].jumps.contains(&j) {
                    s.bar_mut(b).jumps.push(j);
                }
            }
            "words" | "metronome" | "dashes" => {}
            _ => *said.entry("Some directions have no equivalent here yet and were skipped").or_default() += 1,
        }
    }
}
