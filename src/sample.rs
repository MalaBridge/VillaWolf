//! The sample score, the starting templates, and a small text notation for writing music in
//! code (used here and by the tests).

use crate::edit::blank;
use crate::model::*;

/// "d4:q. e4:e f4+a4:h~ r:q {3:2:e a4 g4 f4}" — pitch and octave, `+` for chords, then the
/// note value (b w h q e s t), dots, and signs: ~ tie, > accent, ! staccato, - tenuto,
/// ^ fermata. A value stays in force until the next one.
pub fn parse(t: &str) -> Vec<Event> {
    let mut out = vec![];
    let mut dur = Dur::new(2, 0);
    let mut tup: Option<Tup> = None;
    let base = |c: char| "bwhqest".find(c).map(|i| i as i8 - 1).unwrap_or(2);
    for tok in t.split_whitespace() {
        if let Some(h) = tok.strip_prefix('{') {
            let p: Vec<&str> = h.split(':').collect();
            let b = base(p[2].chars().next().unwrap());
            tup = Some(Tup { id: new_id(), n: p[0].parse().unwrap(), m: p[1].parse().unwrap(), base: b });
            dur = Dur::new(b, 0);
            continue;
        }
        let end = tok.ends_with('}');
        let tok = tok.trim_end_matches('}');
        let (ps, v) = tok.split_once(':').unwrap_or((tok, ""));
        let mut a = 0;
        let mut tie = false;
        for c in v.chars() {
            match c {
                '.' => dur.dots += 1,
                '~' => tie = true,
                '>' => a |= art::ACCENT,
                '!' => a |= art::STACCATO,
                '-' => a |= art::TENUTO,
                '^' => a |= art::FERMATA,
                c => dur = Dur::new(base(c), 0),
            }
        }
        let notes = if ps == "r" { vec![] } else { ps.split('+').map(|p| Note { tie, ..Note::new(pitch(p)) }).collect() };
        out.push(Event { tup, art: a, ..Event::new(dur, notes) });
        if end {
            tup = None;
        }
    }
    out
}
pub fn pitch(p: &str) -> Pitch {
    let mut c = p.chars();
    let step = "cdefgab".find(c.next().unwrap()).unwrap() as i8;
    let rest = c.as_str();
    let alter = rest.matches('#').count() as i8 - rest.matches('b').count() as i8;
    Pitch::new(step, alter, rest.trim_matches(['#', 'b']).parse().unwrap())
}
/// Fill bars of one voice from text, bars divided by `|`.
pub fn put_bars(s: &mut Score, staff: usize, bar: usize, voice: usize, t: &str) {
    for (i, b) in t.split('|').enumerate() {
        let ev = parse(b);
        let sum: Tick = ev.iter().map(|e| e.ticks()).sum();
        assert_eq!(sum, s.bar_len(bar + i), "bar {} of staff {staff} doesn't add up: {b}", bar + i + 1);
        s.cell_mut(staff, bar + i).voices[voice] = ev;
    }
}
fn mark(s: &mut Score, staff: usize, bar: usize, tick: Tick, kind: MarkKind) {
    s.cell_mut(staff, bar).marks.push(Mark { id: new_id(), tick, kind, dx: 0.0, dy: 0.0, look: Default::default() });
}
fn span(s: &mut Score, kind: SpanKind, staff: usize, a: (usize, Tick), b: (usize, Tick)) {
    let id = s.staves[staff].id;
    s.spans.push(Span { id: new_id(), kind, staff: id, b0: a.0, t0: a.1, b1: b.0, t1: b.1, voice: 0, text: String::new(), side: 0, dx: 0.0, dy: 0.0, bend: Bend::default() });
}

/// "Night March", written for this app: voice, clarinet, guitar with tablature, piano, drums.
pub fn sample() -> Score {
    let mut s = blank("Night March", "VillaWolf", &["solo-voice", "clarinet-bb", "guitar-tab", "piano", "drum-kit"], 16, TimeSig::new(4, 4), -1, 112.0);
    s.meta.subtitle = "A sample score to take apart".into();
    s.meta.lyricist = "Words and music: the VillaWolf project".into();
    s.meta.copyright = "Free to use, change and share".into();
    // Staff order follows the catalogue, so ask for each by name.
    let find = |s: &Score, k: &str| s.staves.iter().position(|x| s.player(x.player).unwrap().instr.key == k).unwrap();
    let (voice, cl, gtr, pno, dr) = (find(&s, "solo-voice"), find(&s, "clarinet-bb"), find(&s, "guitar-tab"), find(&s, "piano"), find(&s, "drum-kit"));
    let who = s.staves[gtr].player;
    s.players.iter_mut().filter(|p| p.id == who).for_each(|p| p.instr.name = "Guitar".into());
    s.parts.iter_mut().filter(|p| p.players == [who]).for_each(|p| p.name = "Guitar".into());

    put_bars(
        &mut s,
        voice,
        0,
        0,
        "d4:q. e4:e f4:q a4 | g4:q. f4:e e4:h | f4:q. g4:e a4:q c5 | a4:h. r:q |
         bb4:q. a4:e g4:q bb4 | a4:q. g4:e f4:h | e4:q f4:e g4 a4:q e4 | d4:h. r:q |
         d5:q. c5:e a4:q f4 | c5:q. bb4:e g4:h | bb4:q a4:e g4 f4:q d4 | e4:h. r:q |
         d5:q. e5:e f5:q d5 | c5:q. a4:e f4:h | g4:q {3:2:e a4 g4 f4} e4:q c#4 | d4:w^",
    );
    let words = "Run- ning by moon- light the wolves cross the wide white snow, \
                 Sing- ing their old an- swer to all the north winds that blow. \
                 High on the hill one lamp burns red in the dark of night, \
                 Call- ing them on, call- ing them home be- fore the morn- ing light.";
    let mut w = words.split_whitespace();
    for b in 0..16 {
        for e in s.cell_mut(voice, b).voices[0].iter_mut().filter(|e| !e.is_rest()) {
            if let Some(t) = w.next() {
                let hyphen = t.ends_with('-');
                e.lyrics.push(Lyric { text: t.trim_end_matches('-').into(), hyphen, verse: 0, look: Default::default() });
            }
        }
    }
    put_bars(
        &mut s,
        cl,
        0,
        0,
        "r:w | r:w | r:w | r:h r:e a4 bb4 c5 | d5:h. c5:e bb4 | c5:h a4 | c#5:q. d5:e e5:h | d5:q a4:e! f4:! d4:h |
         f5:h. e5:q | e5:h g5 | d5:h bb4 | c#5:h. r:q | f5:h. g5:e f5 | a5:h c5 | g5:h e5:q c#5 | d5:w^",
    );
    let chords = ["Dm", "C", "F", "Dm/A", "Gm", "F", "A7", "Dm", "Dm", "C7", "Gm", "A", "Bb", "F", "Em7b5", "Dm"];
    // Guitar: broken chords on the shapes the chord finder picks.
    for (b, name) in chords.iter().enumerate() {
        mark(&mut s, voice, b, 0, MarkKind::Chord(name.to_string()));
        let shape = crate::guitar::voicing(name, &GUITAR_TUNING).unwrap();
        let on: Vec<(u8, i8)> = shape.iter().enumerate().filter(|x| *x.1 >= 0).map(|(i, f)| (5 - i as u8, *f)).collect();
        let n = on.len();
        let order = [0, n - 3, n - 2, n - 1, n - 2, n - 3, n - 2, n - 3];
        let key = s.key_at(b);
        let note = |i: usize| {
            let (st, f) = on[i];
            Note { string: Some(st), ..Note::new(Pitch::from_midi(GUITAR_TUNING[st as usize] as i32 + f as i32, key)) }
        };
        s.cell_mut(gtr, b).voices[0] = if b == 15 {
            let mut e = Event::new(Dur::new(0, 0), (0..n).map(note).collect());
            e.arpeggio = true;
            e.art = art::FERMATA;
            vec![e]
        } else {
            order.iter().map(|i| Event::new(Dur::new(3, 0), vec![note(*i)])).collect()
        };
    }
    mark(&mut s, voice, 14, 2 * Q, MarkKind::Chord("A7".into()));
    put_bars(
        &mut s,
        pno,
        0,
        0,
        "r:q f4+a4:! r f4+a4:! | r:q e4+g4:! r e4+g4:! | r:q f4+a4:! r f4+a4:! | r:q f4+a4:! r:h |
         r:q g4+bb4:! r g4+bb4:! | r:q f4+a4:! r f4+a4:! | r:q g4+a4+c#5:! r g4+a4+c#5:! | f4+a4+d5:h. r:q |
         f4+a4+d5:q f4+a4+d5:h f4+a4+d5:q | e4+g4+c5:q e4+g4+c5:h e4+g4+bb4:q | d4+g4+bb4:q d4+g4+bb4:h d4+g4+bb4:q | c#4+e4+a4:h. r:q |
         f4+bb4+d5:q> f4+bb4+d5:h f4+bb4+d5:q | f4+a4+c5:q> f4+a4+c5:h f4+a4+c5:q | g4+bb4+d5:h g4+a4+c#5 | f4+a4+d5:w^",
    );
    put_bars(
        &mut s,
        pno + 1,
        0,
        0,
        "d3:q r a2 r | c3:q r g2 r | f2:q r c3 r | a2:q r a2:e b2 c#3 e3 | g2:q r d3 r | f2:q r c3 r | a2:q r e3 r | d3:q a2 d2:h |
         d2+d3:h a2 | c2+c3:h g2 | g2:h d3 | a2:q b2 c#3 a2 | bb1+bb2:h f2 | f2:h c3 | e3:h a2 | d2+a2+d3:w^",
    );
    // Drums: cross heads for the hats, above bass and snare in one voice each.
    for b in 0..16 {
        let hats: Vec<Event> = (0..8).map(|i| Event { stem: 1, art: if i == 0 && b % 4 == 0 { art::ACCENT } else { 0 }, ..Event::new(Dur::new(3, 0), vec![Note { head: Head::Cross, ..Note::new(Pitch::from_diatonic(39, 0)) }]) }).collect();
        let k = |d: i32| Event { stem: -1, ..Event::new(Dur::new(2, 0), vec![Note::new(Pitch::from_diatonic(d, 0))]) };
        let c = s.cell_mut(dr, b);
        if b == 15 {
            let mut e = Event::new(Dur::new(0, 0), vec![Note { head: Head::Cross, ..Note::new(Pitch::from_diatonic(40, 0)) }]);
            e.art = art::FERMATA;
            c.voices[0] = vec![e];
        } else {
            c.voices[0] = hats;
            c.voices[1] = vec![k(31), k(35), k(31), k(35)];
        }
    }
    let t = &mut s.bar_mut(0).tempos[0];
    t.text = "Marching, unhurried".into();
    s.bar_mut(0).rehearsal = Some(Rehearsal { text: "A".into(), ..Default::default() });
    s.bar_mut(8).rehearsal = Some(Rehearsal { text: "B".into(), ..Default::default() });
    s.bar_mut(7).barline = Barline::Double;
    let dy = |s: &str| MarkKind::Dynamic(s.into());
    for (st, b, t, d) in [(voice, 0, 0, "mp"), (cl, 3, 5 * Q / 2, "p"), (gtr, 0, 0, "mp"), (pno, 0, 0, "p"), (dr, 0, 0, "pp"), (voice, 8, 0, "f"), (cl, 8, 0, "mf"), (pno, 8, 0, "f"), (dr, 8, 0, "mp"), (gtr, 8, 0, "mf"), (cl, 15, 0, "p"), (pno, 15, 0, "p")] {
        mark(&mut s, st, b, t, dy(d));
    }
    mark(&mut s, gtr, 0, 0, MarkKind::Text("let it ring".into(), TextStyle::Technique));
    mark(&mut s, cl, 3, 5 * Q / 2, MarkKind::Text("dolce".into(), TextStyle::Expression));
    span(&mut s, SpanKind::Slur, cl, (3, 5 * Q / 2), (4, 0));
    span(&mut s, SpanKind::Slur, cl, (4, 3 * Q), (5, 2 * Q));
    span(&mut s, SpanKind::Slur, cl, (8, 0), (9, 2 * Q));
    span(&mut s, SpanKind::Slur, cl, (12, 0), (13, 2 * Q));
    span(&mut s, SpanKind::Slur, pno + 1, (3, 2 * Q), (4, 0));
    span(&mut s, SpanKind::Cresc, cl, (6, 0), (7, Q));
    span(&mut s, SpanKind::Cresc, pno, (6, Q), (7, 0));
    span(&mut s, SpanKind::Dim, cl, (14, 0), (14, 3 * Q));
    span(&mut s, SpanKind::Dim, pno, (14, 0), (14, 2 * Q));
    let top = 0;
    span(&mut s, SpanKind::Rit, top, (14, 0), (15, 0));
    s
}

pub struct Template {
    pub name: &'static str,
    pub about: &'static str,
    pub players: &'static [&'static str],
}
pub const TEMPLATES: &[Template] = &[
    Template { name: "Piano", about: "Two staves", players: &["piano"] },
    Template { name: "Lead sheet", about: "Melody, chords and words", players: &["lead"] },
    Template { name: "Voice and piano", about: "A song", players: &["solo-voice", "piano"] },
    Template { name: "Guitar", about: "Notation with linked tablature", players: &["guitar-tab"] },
    Template { name: "Rock band", about: "Voice, guitar, bass, keys, drums", players: &["solo-voice", "electric-guitar", "bass-guitar", "electric-piano", "drum-kit"] },
    Template { name: "Drum kit", about: "One percussion staff", players: &["drum-kit"] },
    Template { name: "Choir", about: "SATB with piano", players: &["soprano", "alto", "tenor", "bass", "piano"] },
    Template { name: "String quartet", about: "Two violins, viola, cello", players: &["violin-1", "violin-2", "viola", "cello"] },
    Template { name: "Wind quintet", about: "Flute, oboe, clarinet, horn, bassoon", players: &["flute", "oboe", "clarinet-bb", "horn-f", "bassoon"] },
    Template { name: "Brass quintet", about: "Trumpets, horn, trombone, tuba", players: &["trumpet-bb", "trumpet-bb", "horn-f", "trombone", "tuba"] },
    Template { name: "Jazz band", about: "Saxes, brass, rhythm section", players: &["alto-sax", "alto-sax", "tenor-sax", "tenor-sax", "baritone-sax", "trumpet-bb", "trumpet-bb", "trombone", "trombone", "electric-guitar", "piano", "double-bass", "drum-kit"] },
    Template {
        name: "Brass band",
        about: "Cornets to tubas",
        players: &["soprano-cornet", "cornet-bb", "cornet-bb", "cornet-bb", "flugelhorn", "tenor-horn", "tenor-horn", "baritone-horn", "trombone", "trombone", "bass-trombone", "euphonium", "tuba", "tuba", "percussion"],
    },
    Template {
        name: "Wind band",
        about: "Woodwind, brass, percussion",
        players: &["piccolo", "flute", "oboe", "clarinet-bb", "clarinet-bb", "bass-clarinet", "bassoon", "alto-sax", "tenor-sax", "baritone-sax", "trumpet-bb", "trumpet-bb", "horn-f", "trombone", "euphonium", "tuba", "timpani", "snare", "glockenspiel"],
    },
    Template {
        name: "Orchestra",
        about: "Classical forces in score order",
        players: &["flute", "oboe", "clarinet-bb", "bassoon", "horn-f", "trumpet-c", "trombone", "tuba", "timpani", "harp", "violin-1", "violin-2", "viola", "cello", "double-bass"],
    },
];

#[cfg(test)]
/// A long, busy score for measuring speed.
pub fn stress(bars: usize, keys: &[&str]) -> Score {
    let mut s = blank("Stress", "Nobody", keys, bars, TimeSig::new(4, 4), 2, 120.0);
    for st in 0..s.staves.len() {
        let mid = s.staves[st].clef.middle();
        for b in 0..bars {
            let mut v = vec![];
            for i in 0..8usize {
                let d = mid + ((i * 5 + b * 3 + st * 2) % 9) as i32 - 4;
                let p = Pitch::from_diatonic(d, key_alter(2, d.rem_euclid(7) as i8));
                if (b + st + i) % 4 == 0 {
                    v.push(Event::new(Dur::new(4, 0), vec![Note::new(p)]));
                    v.push(Event::new(Dur::new(4, 0), vec![Note::new(Pitch::from_diatonic(d + 1, 0))]));
                } else {
                    v.push(Event::new(Dur::new(3, 0), vec![Note::new(p)]));
                }
            }
            s.cell_mut(st, b).voices[0] = v;
            if b % 8 == 0 {
                mark(&mut s, st, b, 0, MarkKind::Dynamic("mf".into()));
                span(&mut s, SpanKind::Slur, st, (b, 0), (b, 3 * Q));
            }
        }
    }
    s
}
