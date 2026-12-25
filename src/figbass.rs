//! Figured bass: numbers and accidentals under a bass note that say which chord to play.
//! Kept as text, from top to bottom with "/" between: "6/4/2", "7/n", "6\/b5", "4-3".
//! b, #, n and x are accidentals, a backslash after a number raises it with a stroke, "-" is a
//! line to the next number.

use crate::draw::{glyph, Font};

/// One thing in a line of figures.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sign {
    Glyph(char),
    Dash,
}
/// The size next to Bravura's own, and the distance between lines in staff spaces.
pub const SCALE: f32 = 1.35;
pub const LINE: f32 = 1.75;
pub const HEIGHT: f32 = 1.45;
const DASH: f32 = 0.8;

fn digit(c: char, raised: bool) -> Option<char> {
    Some(match (c, raised) {
        ('2', true) => '\u{EA53}',
        ('4', true) => '\u{EA56}',
        ('5', true) => '\u{EA58}',
        ('6', true) => '\u{EA5C}',
        ('7', true) => '\u{EA5E}',
        ('9', true) => '\u{EA62}',
        ('0', _) => '\u{EA50}',
        ('1', _) => '\u{EA51}',
        ('2', _) => '\u{EA52}',
        ('3', _) => '\u{EA54}',
        ('4', _) => '\u{EA55}',
        ('5', _) => '\u{EA57}',
        ('6', _) => '\u{EA5B}',
        ('7', _) => '\u{EA5D}',
        ('8', _) => '\u{EA60}',
        ('9', _) => '\u{EA61}',
        _ => return None,
    })
}
/// The signs of one line with their places in staff spaces, where its number begins, and its width.
pub fn line(t: &str) -> (Vec<(f32, Sign)>, f32, f32) {
    let cs: Vec<char> = t.chars().collect();
    let (mut out, mut x, mut lead) = (vec![], 0.0f32, None);
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        i += 1;
        if c == '-' {
            out.push((x + 0.2, Sign::Dash));
            x += DASH + 0.4;
            continue;
        }
        let g = if c.is_ascii_digit() {
            lead.get_or_insert(x);
            let up = cs.get(i) == Some(&'\\');
            i += up as usize;
            digit(c, up)
        } else {
            match c {
                'b' if cs.get(i) == Some(&'b') => {
                    i += 1;
                    Some('\u{EA63}')
                }
                'b' => Some('\u{EA64}'),
                'n' => Some('\u{EA65}'),
                '#' => Some('\u{EA66}'),
                'x' => Some('\u{EA67}'),
                '[' => Some('\u{EA68}'),
                ']' => Some('\u{EA69}'),
                '(' => Some('\u{EA6A}'),
                ')' => Some('\u{EA6B}'),
                '+' => Some('\u{EA6C}'),
                _ => None,
            }
        };
        if let Some(g) = g {
            out.push((x, Sign::Glyph(g)));
            x += glyph(Font::Music, g).adv * 4.0 * SCALE + 0.06;
        }
    }
    (out, lead.unwrap_or(0.0), x)
}
/// How far the lines reach left and right of where the numbers begin.
pub fn reach(t: &str) -> (f32, f32) {
    t.split('/').map(line).fold((0.0, 0.0), |r: (f32, f32), l| (r.0.max(l.1), r.1.max(l.2 - l.1)))
}
/// What was typed, one number to a line. "642" is three lines; a "/" makes lines by hand.
pub fn tidy(t: &str) -> String {
    let t: String = t.replace('♭', "b").replace('♯', "#").replace('♮', "n").replace(['–', '—', '_'], "-").replace([',', '|'], "/").to_lowercase();
    let t: String = t.chars().filter(|c| c.is_ascii_digit() || "bn#x+-()[]\\/".contains(*c)).collect();
    if t.contains('/') {
        return t.split('/').filter(|x| !x.is_empty()).collect::<Vec<_>>().join("/");
    }
    let mut out = String::new();
    // Whether the line has its number, and whether a new number belongs to it.
    let (mut has, mut joined) = (false, false);
    let mut open = 0;
    for c in t.chars() {
        let starts = c.is_ascii_digit() || "bn#x+([".contains(c);
        if starts && has && !joined && open == 0 {
            out.push('/');
            has = false;
        }
        match c {
            '(' | '[' => open += 1,
            ')' | ']' => open -= 1,
            _ => {}
        }
        joined = c == '-';
        has |= c.is_ascii_digit() || c == ')' || c == ']';
        out.push(c);
    }
    out
}
/// In words, for screen readers and the Inspector.
pub fn spoken(t: &str) -> String {
    t.replace("bb", " double flat ").replace('b', " flat ").replace('#', " sharp ").replace('n', " natural ").replace('x', " double sharp ").replace('\\', " raised").replace('-', " to ").replace('/', ", ").split_whitespace().collect::<Vec<_>>().join(" ").replace(" ,", ",")
}
/// The letters of the font Eisenach, compared with scores printed in it.
pub fn from_eisenach(c: char) -> Option<&'static str> {
    Some(match c {
        '0' => "0",
        '1' => "1",
        '2' => "2",
        '3' => "3",
        '4' => "4",
        '5' => "5",
        '6' => "6",
        '7' => "7",
        '8' => "8",
        '9' => "9",
        '#' => "#",
        'a' => "6/5",
        't' => "5/3",
        'y' => "6/4",
        'u' => "7/5",
        'j' => "7/5/3",
        'H' => "6/4/2",
        'D' => "6/4/3",
        'p' => "7/n",
        'n' => "n",
        ';' => "n6",
        'm' => "b6",
        'o' => "6/b",
        ']' => "b7",
        '[' => "b7/5",
        'r' => "4-3",
        'h' => "n6/4/2",
        '|' => "8/5/3",
        'T' => "6\\/b5",
        'Ð' => "6/4-3",
        'Î' => "9/b4",
        'Í' => "n7/4/2",
        _ => return None,
    })
}

const ACCIDENTALS: [(&str, &str); 5] = [("bb", "flat-flat"), ("b", "flat"), ("#", "sharp"), ("n", "natural"), ("x", "double-sharp")];
/// As MusicXML. A line such as 4-3 becomes two groups of figures; the second is not at the note.
pub fn to_xml(t: &str) -> String {
    let mut o = String::new();
    for l in t.split('/') {
        let bare = l.trim_matches(['(', ')', '[', ']']);
        let digits: String = bare.chars().filter(|c| c.is_ascii_digit()).collect();
        let at = bare.find(|c: char| c.is_ascii_digit()).unwrap_or(bare.len());
        let name = |s: &str| {
            let s = s.trim_matches('-');
            if s.contains('\\') { Some("backslash") } else if s.contains('+') { Some("plus") } else { ACCIDENTALS.iter().find(|a| s.contains(a.0)).map(|a| a.1) }
        };
        let (before, after) = (name(&bare[..at]), name(&bare[at..]));
        o += "<figure>";
        if let Some(p) = before {
            o += &format!("<prefix>{p}</prefix>");
        }
        if !digits.is_empty() {
            // The dash has no place of its own in a figure.
            let n = if bare.contains('-') { bare[at..].trim_end_matches('-').replace('-', "–") } else { digits };
            o += &format!("<figure-number>{n}</figure-number>");
        }
        if let Some(p) = after {
            o += &format!("<suffix>{p}</suffix>");
        }
        o += "</figure>";
    }
    if t.contains(['(', '[']) { format!("<figured-bass parentheses=\"yes\">{o}") } else { format!("<figured-bass>{o}") }
}
/// One MusicXML figure as text.
pub fn from_xml(prefix: Option<&str>, number: Option<&str>, suffix: Option<&str>) -> String {
    let sign = |s: Option<&str>| match s.map(str::trim) {
        Some("plus") => "+",
        Some("backslash" | "slash" | "vertical") => "\\",
        Some("sharp-sharp") => "x",
        Some("flat-flat") => "bb",
        Some(s) => ACCIDENTALS.iter().find(|a| a.1 == s).map_or("", |a| a.0),
        None => "",
    };
    let n = number.unwrap_or("").trim().replace('–', "-");
    match sign(prefix) {
        // A stroke through the number, wherever it is written.
        "\\" => format!("{n}\\{}", sign(suffix)),
        p => format!("{p}{n}{}", sign(suffix)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::*;
    use crate::draw::*;
    use crate::model::*;

    #[test]
    fn typed_figures_become_lines() {
        for (t, want) in [("642", "6/4/2"), ("6", "6"), ("b7", "b7"), ("6b5", "6/b5"), ("7n", "7/n"), ("#", "#"), ("4-3", "4-3"), ("64-3", "6/4-3"), ("6\\b5", "6\\/b5"), ("6/4/2", "6/4/2"), ("n642", "n6/4/2"), ("6#", "6/#"), ("(6)", "(6)"), ("♭7", "b7"), ("hello", "")] {
            assert_eq!(tidy(t), want, "{t}");
            assert_eq!(tidy(want), want, "typed again: {want}");
        }
        assert_eq!(spoken("6\\/b5"), "6 raised, flat 5");
    }
    #[test]
    fn every_sign_is_in_the_music_font() {
        for c in "0123456789bn#x+()[]".chars() {
            assert!(matches!(line(&c.to_string()).0[..], [(_, Sign::Glyph(g))] if glyph(Font::Music, g).skia.is_some()), "{c}");
        }
        for c in (0x21u32..0x100).filter_map(char::from_u32) {
            if let Some(t) = from_eisenach(c) {
                assert_eq!(tidy(t), t, "{c}");
            }
        }
    }
    #[test]
    fn figures_are_written_and_kept() {
        let mut a = App::new(Prefs::default(), true);
        a.open_score(crate::sample::sample(), None, true);
        a.ensure_layout();
        let bass = a.s().staves.len() - 1;
        let at = (0..a.s().staves.len()).find(|&i| a.s().clef_at(i, 0, 0) == Clef::Bass).unwrap_or(bass);
        let e = a.events(at, 0, 0)[0].1.clone();
        let el = a.elem_at(at, 0, 0, &e);
        a.select(Sel::Items(vec![el]));
        a.run("type.figures");
        a.typing.as_mut().unwrap().text = "642".into();
        a.commit_typing(Some(' '));
        let t = a.typing.clone().expect("goes on to the next note");
        assert_eq!((t.bar, t.what), (0, Words::Figures));
        assert!(t.tick > 0);
        a.typing.as_mut().unwrap().text = "7n".into();
        a.commit_typing(None);
        let of = |s: &Score| s.cell(at, 0).marks.iter().filter_map(|m| if let MarkKind::Figures(t) = &m.kind { Some((m.tick, t.clone())) } else { None }).collect::<Vec<_>>();
        assert_eq!(of(a.s()), [(0, "6/4/2".to_string()), (t.tick, "7/n".to_string())]);
        // Drawn below the staff, the lines under each other.
        a.ensure_layout();
        let id = a.s().cell(at, 0).marks.iter().find(|m| m.kind == MarkKind::Figures("6/4/2".into())).unwrap().id;
        let ys: Vec<f32> = a.layout.pages[0].items.iter().filter(|i| i.elem == Some(Elem::Mark { staff: at, bar: 0, id })).map(|i| i.bb[3]).collect();
        assert!(ys.len() == 3 && ys[0] < ys[1] && ys[1] < ys[2], "{ys:?}");
        // VillaWolf's own file and MusicXML both keep them.
        assert_eq!(&crate::files::from_text(&crate::files::to_text(a.s())).unwrap(), a.s());
        let (x, _) = crate::musicxml::export(a.s());
        assert!(x.contains("<figure><suffix>natural</suffix></figure>") || x.contains("<figure><prefix>natural</prefix></figure>"));
        let (back, _) = crate::musicxml::import(x.as_bytes()).unwrap();
        assert!((0..back.staves.len()).any(|i| {
            let v: Vec<String> = back.cell(i, 0).marks.iter().filter_map(|m| if let MarkKind::Figures(t) = &m.kind { Some(t.clone()) } else { None }).collect();
            v == ["6/4/2", "7/n"]
        }));
    }
    #[test]
    fn musicxml_figures_come_back() {
        for t in ["6", "6/4/2", "b7", "6\\/b5", "4-3", "7/n", "#", "n7/4/2", "6+"] {
            let x = format!("{}</figured-bass>", to_xml(t));
            let d = roxmltree::Document::parse(&x).unwrap();
            let g = |n: roxmltree::Node, k: &str| n.children().find(|c| c.has_tag_name(k)).and_then(|c| c.text()).map(String::from);
            let back: Vec<String> = d.root_element().children().map(|f| from_xml(g(f, "prefix").as_deref(), g(f, "figure-number").as_deref(), g(f, "suffix").as_deref())).collect();
            assert_eq!(back.join("/"), t);
        }
    }
}
