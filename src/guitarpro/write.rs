//! Writing .gp, the format of Guitar Pro 7 and 8.

use super::*;
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io::Write as _;

fn cd(t: &str) -> String {
    format!("<![CDATA[{}]]>", t.replace("]]>", "]] >"))
}
fn esc(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;")
}
fn prop(name: &str, tag: &str, v: impl std::fmt::Display) -> String {
    format!("<Property name=\"{name}\"><{tag}>{v}</{tag}></Property>\n")
}
fn on(name: &str) -> String {
    format!("<Property name=\"{name}\"><Enable /></Property>\n")
}
fn pitch(name: &str, p: Pitch, octaves: i8) -> String {
    let a = ["bb", "b", "", "#", "x"][(p.alter + 2).clamp(0, 4) as usize];
    // Its octaves are numbered one higher.
    format!("<Property name=\"{name}\"><Pitch><Step>{}</Step><Accidental>{a}</Accidental><Octave>{}</Octave></Pitch></Property>\n", STEP_NAMES[p.step as usize], p.octave + 1 + octaves)
}
/// Start, middle and end of a curve, as the file wants it: (value, value, value, offsets).
fn three(c: &Curve) -> ([f32; 3], [f32; 4]) {
    let first = c.0.iter().take_while(|p| p.1 == c.0[0].1).last().copied().unwrap();
    let last = *c.0.last().unwrap();
    let inner = &c.0[1.min(c.0.len() - 1)..];
    let far = |p: &(f32, f32)| (p.1 - (first.1 + last.1) / 2.0).abs();
    let mid = inner.iter().max_by(|a, b| far(a).total_cmp(&far(b))).copied().unwrap_or(last);
    let same = |p: &&(f32, f32)| (p.1 - mid.1).abs() < 0.01;
    let (a, b) = (inner.iter().find(same).unwrap_or(&mid).0, inner.iter().rev().find(same).unwrap_or(&mid).0);
    // A bend that only goes up has its middle half way.
    let (mid, a, b) = if mid == last { ((first.1 + last.1) / 2.0, (first.0 + last.0) / 2.0, (first.0 + last.0) / 2.0) } else { (mid.1, a, b) };
    ([first.1 * 50.0, mid * 50.0, last.1 * 50.0], [first.0 * 100.0, a * 100.0, b * 100.0, last.0 * 100.0])
}

#[derive(Default)]
struct Out {
    bars: String,
    voices: String,
    beats: String,
    notes: String,
    rhythms: Vec<String>,
    ids: [usize; 4],
}
impl Out {
    fn id(&mut self, k: usize) -> usize {
        self.ids[k] += 1;
        self.ids[k] - 1
    }
    fn rhythm(&mut self, d: Dur, t: Option<Tup>) -> usize {
        let name = ["DoubleWhole", "Whole", "Half", "Quarter", "Eighth", "16th", "32nd", "64th", "128th"][(d.base + 1).clamp(0, 8) as usize];
        let mut x = format!("<NoteValue>{name}</NoteValue>\n");
        if d.dots > 0 {
            let _ = writeln!(x, "<AugmentationDot count=\"{}\" />", d.dots);
        }
        if let Some(t) = t {
            let _ = writeln!(x, "<PrimaryTuplet num=\"{}\" den=\"{}\" />", t.n, t.m);
        }
        self.rhythms.iter().position(|r| *r == x).unwrap_or_else(|| {
            self.rhythms.push(x);
            self.rhythms.len() - 1
        })
    }
}

/// What a staff needs to write its notes.
struct Desk<'a> {
    s: &'a Score,
    open: Vec<u8>,
    drums: bool,
    octave: i8,
    chords: Vec<(String, Vec<i8>)>,
}
struct Sounds<'a> {
    held: &'a [bool],
    mute: bool,
    ring: bool,
    hopo_in: Vec<u8>,
    barre: Option<(usize, bool)>,
}

fn note(o: &mut Out, k: &Desk, e: &Event, n: &Note, at: usize, frets: &[(usize, u8, i32)], how: &Sounds, inner: bool) -> usize {
    let id = o.id(3);
    let mut x = format!("<Note id=\"{id}\">\n");
    if how.ring {
        x += "<LetRing />\n";
    }
    if n.vib > 0 {
        let _ = writeln!(x, "<Vibrato>{}</Vibrato>", if n.vib > 1 { "Wide" } else { "Slight" });
    }
    if n.paren {
        x += "<AntiAccent>Normal</AntiAccent>\n";
    }
    if !inner {
        let a: u32 = [(art::STACCATO, 1), (art::MARCATO, 4), (art::ACCENT, 8), (art::TENUTO, 16)].iter().filter(|a| e.art & a.0 != 0).map(|a| a.1).sum();
        if a > 0 {
            let _ = writeln!(x, "<Accent>{a}</Accent>");
        }
        let orn = [(art::TURN, "Turn"), (art::TURN_INV, "InvertedTurn"), (art::PRALL, "UpperMordent"), (art::MORDENT, "LowerMordent")];
        if let Some(a) = orn.iter().find(|a| e.art & a.0 != 0) {
            let _ = writeln!(x, "<Ornament>{}</Ornament>", a.1);
        }
    }
    if let Some(f) = n.lh {
        let _ = writeln!(x, "<LeftFingering>{}</LeftFingering>", ["Open", "I", "M", "A", "C", "P"][f.min(5) as usize]);
    }
    if let Some(f) = n.rh {
        let _ = writeln!(x, "<RightFingering>{}</RightFingering>", ["P", "I", "M", "A", "C"][f.min(4) as usize]);
    }
    let held = how.held.get(at).copied().unwrap_or(false);
    if n.tie || held {
        let _ = writeln!(x, "<Tie origin=\"{}\" destination=\"{held}\" />", n.tie);
    }
    let midi = if k.drums { drum_midi(&n.pitch, n.head) as i32 } else { n.pitch.midi() };
    let line = if k.drums { DRUMS.iter().position(|d| d.2 as i32 == midi).unwrap_or(0) } else { 0 };
    let _ = write!(x, "<InstrumentArticulation>{line}</InstrumentArticulation>\n<Properties>\n");
    if !n.bend.is_empty() {
        let (v, p) = three(&n.bend);
        x += &on("Bended");
        for (name, v) in [("BendDestinationOffset", p[3]), ("BendDestinationValue", v[2]), ("BendMiddleOffset1", p[1]), ("BendMiddleOffset2", p[2]), ("BendMiddleValue", v[1]), ("BendOriginOffset", p[0]), ("BendOriginValue", v[0])] {
            x += &prop(name, "Float", format!("{v:.6}"));
        }
    }
    x += &pitch("ConcertPitch", n.pitch, 0);
    let fret = frets.iter().find(|f| f.0 == at && f.2 >= 0);
    let string = fret.map_or(0, |f| f.1);
    if k.drums {
        x += &prop("Fret", "Fret", 0);
    } else if let Some(f) = fret {
        x += &prop("Fret", "Fret", f.2);
    }
    if n.harm.kind != HarmKind::No {
        let name = match n.harm.kind {
            HarmKind::Natural => "Natural",
            HarmKind::Pinch => "Pinch",
            HarmKind::Tapped => "Tap",
            HarmKind::Semi => "Semi",
            HarmKind::Feedback => "Feedback",
            _ => "Artificial",
        };
        x += &on("Harmonic");
        x += &prop("HarmonicFret", "HFret", n.harm.node);
        x += &prop("HarmonicType", "HType", name);
    }
    if fret.is_some() && how.hopo_in.contains(&string) {
        x += &on("HopoDestination");
    }
    if n.hopo {
        x += &on("HopoOrigin");
    }
    x += &prop("Midi", "Number", midi);
    if n.head == crate::model::Head::Cross && !k.drums {
        x += &on("Muted");
    }
    if how.mute {
        x += &on("PalmMuted");
    }
    if n.circled {
        x += &on("ShowStringNumber");
    }
    let slide = match n.slide {
        Slide::No => 0,
        Slide::Shift => 1,
        Slide::Legato | Slide::Finger => 2,
    } + match n.slide_out {
        0 => 0,
        x if x < 0 => 4,
        _ => 8,
    } + match n.slide_in {
        0 => 0,
        x if x > 0 => 16,
        _ => 32,
    };
    if slide > 0 {
        x += &prop("Slide", "Flags", slide);
    }
    if fret.is_some() {
        x += &prop("String", "String", k.open.len() as i32 - 1 - string as i32);
    } else if k.drums {
        x += &prop("String", "String", at.min(5));
    } else {
        // Without strings the tone is given by itself.
        x += &prop("Octave", "Number", midi / 12);
        x += &prop("Tone", "Step", midi % 12);
    }
    if !inner && e.play.strike == Strike::Tap {
        x += &on("Tapped");
    }
    x += &pitch("TransposedPitch", n.pitch, k.octave);
    x += "</Properties>\n</Note>\n";
    o.notes += &x;
    id
}

#[allow(clippy::too_many_arguments)]
fn beat(o: &mut Out, k: &Desk, e: &Event, notes: &[Note], dur: Dur, grace: Option<bool>, loud: &str, marks: &[&Mark], sound: &Sounds, line: i8) -> usize {
    let mut ids = vec![];
    let frets = crate::staffdraw::tab_frets(notes, &k.open);
    for (i, n) in notes.iter().enumerate() {
        ids.push(note(o, k, e, n, i, &frets, sound, grace.is_some()).to_string());
    }
    let r = o.rhythm(dur, if grace.is_some() { None } else { e.tup });
    let id = o.id(2);
    let mut x = format!("<Beat id=\"{id}\">\n");
    if let Some(slash) = grace {
        let _ = writeln!(x, "<GraceNotes>{}</GraceNotes>", if slash { "BeforeBeat" } else { "OnBeat" });
    }
    let _ = write!(x, "<Dynamic>{loud}</Dynamic>\n<Rhythm ref=\"{r}\" />\n<TransposedPitchStemOrientation>Undefined</TransposedPitchStemOrientation>\n<ConcertPitchStemOrientation>Undefined</ConcertPitchStemOrientation>\n");
    let mut p = String::new();
    if grace.is_none() {
        for m in marks {
            match &m.kind {
                MarkKind::Text(t, _) => _ = writeln!(x, "<FreeText>{}</FreeText>", cd(t)),
                MarkKind::Chord(t) => {
                    if let Some(i) = k.chords.iter().position(|c| c.0 == *t) {
                        let _ = writeln!(x, "<Chord>{}</Chord>", cd(&i.to_string()));
                    }
                }
                _ => {}
            }
        }
        if line != 0 {
            let _ = writeln!(x, "<Hairpin>{}</Hairpin>", if line > 0 { "Crescendo" } else { "Decrescendo" });
        }
        if e.trem > 0 {
            let _ = writeln!(x, "<Tremolo>{}</Tremolo>", ["1/2", "1/4", "1/8"][(e.trem.min(3) - 1) as usize]);
        }
        if e.arpeggio {
            let _ = writeln!(x, "<Arpeggio>{}</Arpeggio>", if e.arp_dir < 0 { "Down" } else { "Up" });
        }
        let y = &e.play;
        if y.fade != 0 {
            let _ = writeln!(x, "<Fadding>{}</Fadding>", match y.fade { 1 => "FadeIn", -1 => "FadeOut", _ => "VolumeSwell" });
        }
        if y.wah != 0 {
            let _ = writeln!(x, "<Wah>{}</Wah>", if y.wah > 0 { "Open" } else { "Closed" });
        }
        if !y.whammy.is_empty() {
            let (v, q) = three(&y.whammy);
            let _ = writeln!(x, "<Whammy originValue=\"{:.6}\" middleValue=\"{:.6}\" destinationValue=\"{:.6}\" originOffset=\"{:.6}\" middleOffset1=\"{:.6}\" middleOffset2=\"{:.6}\" destinationOffset=\"{:.6}\" />", v[0], v[1], v[2], q[0], q[1], q[2], q[3]);
        }
        if !e.lyrics.is_empty() {
            x += "<Lyrics>\n";
            for v in 0..=e.lyrics.iter().map(|l| l.verse).max().unwrap() {
                let t = e.lyrics.iter().find(|l| l.verse == v).map_or(String::new(), |l| format!("{}{}", l.text, if l.hyphen { "-" } else { "" }));
                let _ = writeln!(x, "<Line>{}</Line>", cd(&t));
            }
            x += "</Lyrics>\n";
        }
        if let Some((f, half)) = sound.barre {
            p += &prop("BarreFret", "Fret", f);
            p += &prop("BarreString", "String", half as u8);
        }
        if y.brush != 0 {
            p += &prop("Brush", "Direction", if y.brush > 0 { "Down" } else { "Up" });
        }
        if e.art & (art::UPBOW | art::DOWNBOW) != 0 {
            p += &prop("PickStroke", "Direction", if e.art & art::UPBOW != 0 { "Up" } else { "Down" });
        }
        if y.scrape != 0 {
            p += &prop("PickScrape", "Direction", if y.scrape > 0 { "Up" } else { "Down" });
        }
        if y.rasg {
            p += &prop("Rasgueado", "Rasgueado", "ii_1");
        }
        match y.strike {
            Strike::Slap => p += &on("Slapped"),
            Strike::Pop => p += &on("Popped"),
            _ => {}
        }
    }
    if !ids.is_empty() {
        let _ = writeln!(x, "<Notes>{}</Notes>", ids.join(" "));
    }
    let _ = write!(x, "<Properties>\n{p}</Properties>\n</Beat>\n");
    o.beats += &x;
    id
}

fn staff(o: &mut Out, k: &Desk, ix: usize) -> Vec<usize> {
    let s = k.s;
    let sid = s.staves[ix].id;
    let inside = |kinds: &[SpanKind], b: usize, t: Tick| s.spans.iter().find(|x| x.staff == sid && kinds.contains(&x.kind) && (x.b0, x.t0) <= (b, t) && (b, t) <= (x.b1, x.t1)).map(|x| x.kind);
    let mut out = vec![];
    let mut loud = "F".to_string();
    // Notes held into the next beat, and strings the left hand goes on playing, for each voice.
    let mut held: [Vec<Pitch>; 4] = Default::default();
    let mut hopo: [Vec<u8>; 4] = Default::default();
    for b in 0..s.bars.len() {
        let c = s.cell(ix, b);
        let rests = [Event::rest(Dur::new(0, 0))];
        let mut voices = vec!["-1".to_string(); 4];
        for v in 0..4 {
            let whole;
            let evs: &[Event] = if !c.voices[v].is_empty() {
                &c.voices[v]
            } else if v == 0 {
                whole = crate::edit::fill_rests(0, s.bar_len(b), s.time_at(b));
                if s.bar_len(b) >= 4 * Q { &rests } else { &whole }
            } else {
                continue;
            };
            let mut t: Tick = 0;
            let mut list = vec![];
            for (i, e) in evs.iter().enumerate() {
                let end = t + e.ticks();
                let next = if i + 1 == evs.len() { Tick::MAX } else { end };
                let marks: Vec<&Mark> = c.marks.iter().filter(|m| v == 0 && m.tick >= t && m.tick < next).collect();
                for m in &marks {
                    if let MarkKind::Dynamic(d) = &m.kind {
                        if DYNAMICS.contains(&d.as_str()) {
                            loud = d.to_uppercase();
                        }
                    }
                }
                let plain = Sounds { held: &[], mute: false, ring: false, hopo_in: vec![], barre: None };
                for g in &e.grace {
                    list.push(beat(o, k, e, &g.notes, g.dur, Some(g.slash), &loud, &[], &plain, 0).to_string());
                }
                let h: Vec<bool> = e.notes.iter().map(|n| held[v].contains(&n.pitch)).collect();
                let line = match inside(&[SpanKind::Cresc, SpanKind::Dim], b, t) {
                    Some(SpanKind::Cresc) => 1,
                    Some(_) => -1,
                    None => 0,
                };
                let barre = s.spans.iter().find(|x| x.staff == sid && x.kind == SpanKind::Barre && (x.b0, x.t0) <= (b, t) && (b, t) <= (x.b1, x.t1)).and_then(|x| {
                    let (half, n) = x.text.strip_prefix("½").map_or((false, x.text.as_str()), |t| (true, t));
                    let n = n.strip_prefix('C')?;
                    Some(((1..=24).find(|f| crate::tunings::roman(*f) == n)? as usize, half))
                });
                let how = Sounds { held: &h, mute: inside(&[SpanKind::PalmMute], b, t).is_some(), ring: inside(&[SpanKind::LetRing], b, t).is_some(), hopo_in: std::mem::take(&mut hopo[v]), barre };
                list.push(beat(o, k, e, &e.notes, e.dur, None, &loud, &marks, &how, line).to_string());
                held[v] = e.notes.iter().filter(|n| n.tie).map(|n| n.pitch).collect();
                if e.notes.iter().any(|n| n.hopo) {
                    hopo[v] = crate::staffdraw::tab_frets(&e.notes, &k.open).iter().filter(|f| e.notes[f.0].hopo).map(|f| f.1).collect();
                }
                t = end;
            }
            let id = o.id(1);
            let _ = write!(o.voices, "<Voice id=\"{id}\">\n<Beats>{}</Beats>\n</Voice>\n", list.join(" "));
            voices[v] = id.to_string();
        }
        let id = o.id(0);
        let clef = match s.clef_at(ix, b, 0) {
            Clef::Bass | Clef::Bass8vb => "F4",
            Clef::Alto => "C3",
            Clef::Tenor => "C4",
            Clef::Percussion => "Neutral",
            _ => "G2",
        };
        let _ = write!(o.bars, "<Bar id=\"{id}\">\n<Clef>{clef}</Clef>\n<Voices>{}</Voices>\n</Bar>\n", voices.join(" "));
        out.push(id);
    }
    out
}

/// The file, and what doesn't fit into it.
pub fn export(s: &Score) -> (Vec<u8>, Vec<String>) {
    let mut o = Out::default();
    let mut lost: BTreeSet<String> = BTreeSet::new();
    let mut tracks = String::new();
    let mut columns: Vec<Vec<usize>> = vec![];
    let mut count = vec![];
    for (i, p) in s.players.iter().enumerate() {
        let mine: Vec<usize> = (0..s.staves.len()).filter(|&x| s.staves[x].player == p.id).collect();
        if mine.iter().any(|&x| s.staves[x].ossia.is_some()) {
            lost.insert("Ossia staves are left out.".into());
        }
        let own: Vec<usize> = mine.iter().copied().filter(|&x| s.staves[x].ossia.is_none() && s.staves[x].mirror.is_none()).collect();
        let tab = mine.iter().find(|&&x| s.staves[x].kind == StaffKind::Tab).map(|&x| &s.staves[x]);
        let drums = own.first().is_some_and(|&x| s.staves[x].kind == StaffKind::Percussion);
        let mut chords: Vec<(String, Vec<i8>)> = vec![];
        for &x in &own {
            for c in &s.staves[x].cells {
                for m in &c.marks {
                    match &m.kind {
                        MarkKind::Chord(t) if !chords.iter().any(|c| c.0 == *t) => {
                            let f = c.marks.iter().find_map(|q| match &q.kind {
                                MarkKind::Frets(f) if q.tick == m.tick => Some(f.clone()),
                                _ => None,
                            });
                            chords.push((t.clone(), f.unwrap_or_default()));
                        }
                        MarkKind::Figures(_) => _ = lost.insert("Figured bass is left out.".into()),
                        _ => {}
                    }
                }
                let turns = |c: &Curve| c.0.windows(3).filter(|w| (w[1].1 - w[0].1) * (w[2].1 - w[1].1) < 0.0).count();
                if c.voices.iter().flatten().any(|e| turns(&e.play.whammy) > 1 || e.notes.iter().any(|n| turns(&n.bend) > 1)) {
                    lost.insert("Bends that go up and down several times keep only their main shape.".into());
                }
                if c.instr.is_some() {
                    lost.insert("Changes of instrument are left out.".into());
                }
                if c.voices.iter().flatten().any(|e| e.slash != Slash::No) {
                    lost.insert("Slashes become ordinary notes.".into());
                }
            }
        }
        let open = tab.map(|t| t.open()).unwrap_or_default();
        let (oct, chrom) = (p.instr.trans.1.div_euclid(12), p.instr.trans.1.rem_euclid(12));
        let k = Desk { s, open, drums, octave: if p.instr.trans.1 == -12 { 1 } else { 0 }, chords };
        for &x in &own {
            columns.push(staff(&mut o, &k, x));
        }
        count.push(i.to_string());
        let state = if p.mute { "Mute" } else if p.solo { "Solo" } else { "Default" };
        let kind = match p.instr.key.as_str() {
            _ if drums => ("Drums", "drumKit"),
            "bass-guitar" => ("Electric Bass", "electricBass"),
            "guitar" => ("Nylon Guitar", "nylonGuitar"),
            "guitar-tab" | "tab-only" => ("Steel Guitar", "steelGuitar"),
            "electric-guitar" => ("Electric Guitar", "electricGuitar"),
            "ukulele" => ("Ukulele", "ukulele"),
            "piano" => ("Acoustic Piano", "acousticPiano"),
            _ => ("Synthesizer", "leadSynth"),
        };
        let place = |line: i32, heads: &str, midi: String| format!("<Articulation>\n<Name></Name>\n<StaffLine>{line}</StaffLine>\n<Noteheads>{heads}</Noteheads>\n<TechniquePlacement>outside</TechniquePlacement>\n<TechniqueSymbol></TechniqueSymbol>\n<InputMidiNumbers>{midi}</InputMidiNumbers>\n<OutputRSESound></OutputRSESound>\n<OutputMidiNumber>{}</OutputMidiNumber>\n</Articulation>\n", if midi.is_empty() { "0" } else { &midi });
        let round = "noteheadBlack noteheadHalf noteheadWhole";
        let elements = if drums {
            DRUMS
                .iter()
                .map(|d| {
                    let heads = match d.1 {
                        crate::model::Head::Cross => "noteheadXBlack noteheadXBlack noteheadXBlack",
                        crate::model::Head::Diamond => "noteheadDiamondBlack noteheadDiamondBlack noteheadDiamondBlack",
                        crate::model::Head::CircleX => "noteheadCircleX noteheadCircleX noteheadCircleX",
                        crate::model::Head::Triangle => "noteheadTriangleUpBlack noteheadTriangleUpHalf noteheadTriangleUpWhole",
                        _ => round,
                    };
                    format!("<Element>\n<Name>{}</Name>\n<Type>percussion</Type>\n<SoundbankName></SoundbankName>\n<Articulations>\n{}</Articulations>\n</Element>\n", d.3, place(38 - d.0, heads, d.2.to_string()))
                })
                .collect::<String>()
        } else {
            format!("<Element>\n<Name>Pitched</Name>\n<Type>pitched</Type>\n<SoundbankName></SoundbankName>\n<Articulations>\n{}</Articulations>\n</Element>\n", place(0, round, String::new()))
        };
        let _ = write!(
            tracks,
            "<Track id=\"{i}\">\n<Name>{}</Name>\n<ShortName>{}</ShortName>\n<Color>235 152 125</Color>\n<SystemsDefautLayout>3</SystemsDefautLayout>\n<SystemsLayout>3</SystemsLayout>\n<AutoBrush />\n<PalmMute>0.3</PalmMute>\n<AutoAccentuation>0.2</AutoAccentuation>\n<PlayingStyle>{}</PlayingStyle>\n<UseOneChannelPerString />\n<IconId>4</IconId>\n<InstrumentSet>\n<Name>{}</Name>\n<Type>{}</Type>\n<LineCount>5</LineCount>\n<Elements>\n{elements}</Elements>\n</InstrumentSet>\n<Transpose>\n<Chromatic>{chrom}</Chromatic>\n<Octave>{oct}</Octave>\n</Transpose>\n",
            cd(&p.instr.name),
            cd(&p.instr.abbr),
            if tab.is_some() { "StringedPick" } else { "Default" },
            kind.0,
            kind.1
        );
        let (vol, pan) = ((p.volume * 0.8).clamp(0.0, 1.0), (p.pan + 1.0) / 2.0);
        let _ = write!(tracks, "<RSE>\n<ChannelStrip version=\"E56\">\n<Parameters>0.5 0.5 0.5 0.5 0.5 0.5 0.5 0.5 0.5 0 0.5 {pan:.3} {vol:.3} 0.5 0.5 0.5</Parameters>\n</ChannelStrip>\n</RSE>\n<ForcedSound>-1</ForcedSound>\n<Sounds>\n<Sound>\n<Name>{0}</Name>\n<Label>{0}</Label>\n<Path>{1}</Path>\n<Role>Factory</Role>\n<MIDI>\n<LSB>0</LSB>\n<MSB>0</MSB>\n<Program>{2}</Program>\n</MIDI>\n</Sound>\n</Sounds>\n", cd(kind.0), esc(kind.0), if drums { 0 } else { p.instr.program.min(127) });
        let channel = if drums { 9 } else { (i * 2) % 16 + ((i * 2) % 16 >= 9) as usize };
        let _ = write!(tracks, "<MidiConnection>\n<Port>{}</Port>\n<PrimaryChannel>{channel}</PrimaryChannel>\n<SecondaryChannel>{}</SecondaryChannel>\n<ForeOneChannelPerString>false</ForeOneChannelPerString>\n</MidiConnection>\n<PlaybackState>{state}</PlaybackState>\n<AudioEngineState>MIDI</AudioEngineState>\n<Staves>\n", (i * 2 / 16).min(3), (channel + 1).min(15));
        for _ in &own {
            tracks += "<Staff>\n<Properties>\n";
            if let Some(t) = tab {
                let low: Vec<String> = t.tuning.iter().rev().map(|x| x.to_string()).collect();
                tracks += &prop("CapoFret", "Fret", t.capo);
                tracks += &prop("FretCount", "Number", 24);
                tracks += &prop("PartialCapoFret", "Fret", 0);
                tracks += &prop("PartialCapoStringFlags", "Bitset", "0".repeat(low.len()));
                let _ = write!(tracks, "<Property name=\"Tuning\">\n<Pitches>{}</Pitches>\n<Flat></Flat>\n<Instrument>{}</Instrument>\n<Label></Label>\n<LabelVisible>true</LabelVisible>\n</Property>\n", low.join(" "), if p.instr.key == "bass-guitar" { "Bass" } else { "Guitar" });
                if t.cents.iter().any(|c| *c != 0) {
                    lost.insert("Fine tuning in cents is left out.".into());
                }
                if low.len() > 8 {
                    lost.insert(format!("{}: Guitar Pro may not show more than eight strings.", p.instr.name));
                }
            }
            tracks += "<Property name=\"DiagramCollection\">\n<Items>\n";
            for (j, (name, f)) in k.chords.iter().enumerate() {
                let low = f.iter().filter(|x| **x > 0).min().copied().unwrap_or(0);
                let base = if f.iter().max().copied().unwrap_or(0) > 5 { low - 1 } else { 0 };
                let _ = writeln!(tracks, "<Item id=\"{j}\" name=\"{}\">\n<Diagram stringCount=\"{}\" fretCount=\"5\" baseFret=\"{base}\" barsStates=\"1 1 1 1 1\">", esc(name), if f.is_empty() { 6 } else { f.len() });
                for (q, x) in f.iter().enumerate().filter(|x| *x.1 >= 0) {
                    let _ = writeln!(tracks, "<Fret string=\"{q}\" fret=\"{}\" />", if *x > 0 { x - base } else { 0 });
                }
                let _ = write!(tracks, "<Property name=\"ShowName\" type=\"bool\" value=\"true\" />\n<Property name=\"ShowDiagram\" type=\"bool\" value=\"{}\" />\n<Property name=\"ShowFingering\" type=\"bool\" value=\"false\" />\n</Diagram>\n</Item>\n", !f.is_empty());
            }
            tracks += "</Items>\n</Property>\n</Properties>\n</Staff>\n";
        }
        tracks += "</Staves>\n</Track>\n";
    }

    let mut masters = String::new();
    let mut swing = false;
    let voltas: Vec<&Span> = s.spans.iter().filter(|x| x.kind == SpanKind::Volta).collect();
    let mut tempi = String::new();
    for (b, bar) in s.bars.iter().enumerate() {
        let t = s.time_at(b);
        let key = s.key_at(b);
        let _ = write!(masters, "<MasterBar>\n<Key>\n<AccidentalCount>{key}</AccidentalCount>\n<Mode>Major</Mode>\n<TransposeAs>{}</TransposeAs>\n</Key>\n<Time>{}/{}</Time>\n", if key < 0 { "Flats" } else { "Sharps" }, t.num, t.den);
        if bar.repeat_start || bar.repeat_end > 0 {
            let _ = writeln!(masters, "<Repeat start=\"{}\" end=\"{}\" count=\"{}\" />", bar.repeat_start, bar.repeat_end > 0, bar.repeat_end.max(2));
        }
        if bar.barline == Barline::Double {
            masters += "<DoubleBar />\n";
        }
        if let Some(v) = voltas.iter().find(|v| v.b0 <= b && b <= v.b1) {
            let n: Vec<&str> = v.text.split(|c: char| !c.is_ascii_digit()).filter(|t| !t.is_empty()).collect();
            let _ = writeln!(masters, "<AlternateEndings>{}</AlternateEndings>", n.join(" "));
        }
        if let Some(r) = &bar.rehearsal {
            let (a, t) = if r.text.chars().count() <= 2 { (r.text.as_str(), "") } else { ("", r.text.as_str()) };
            let _ = writeln!(masters, "<Section>\n<Letter>{}</Letter>\n<Text>{}</Text>\n</Section>", cd(a), cd(t));
        }
        for t in &bar.tempos {
            if let (true, Some(x)) = (t.capsule, crate::jazz::swings(&t.text.to_lowercase())) {
                swing = x;
            }
            if t.show_bpm || b == 0 {
                let (bpm, unit) = match (t.beat.base, t.beat.dots) {
                    (3, 0) => (t.bpm as f64, 1),
                    (2, 1) => (t.bpm as f64, 3),
                    (1, 0) => (t.bpm as f64, 4),
                    (1, 1) => (t.bpm as f64, 5),
                    _ => (t.quarter_bpm(), 2),
                };
                let _ = write!(tempi, "<Automation>\n<Type>Tempo</Type>\n<Linear>false</Linear>\n<Bar>{b}</Bar>\n<Position>{:.6}</Position>\n<Visible>true</Visible>\n", t.tick as f64 / s.bar_len(b) as f64);
                if !t.text.is_empty() && !t.capsule {
                    let _ = writeln!(tempi, "<Text>{}</Text>", cd(&t.text));
                }
                let _ = write!(tempi, "<Value>{} {unit}</Value>\n</Automation>\n", bpm);
            }
        }
        if swing {
            masters += "<TripletFeel>Triplet8th</TripletFeel>\n";
        }
        if !bar.jumps.is_empty() {
            masters += "<Directions>\n";
            for j in &bar.jumps {
                let (tag, n) = match j {
                    Jump::Coda => ("Target", "Coda"),
                    Jump::Segno => ("Target", "Segno"),
                    Jump::Fine => ("Target", "Fine"),
                    Jump::ToCoda => ("Jump", "DaCoda"),
                    Jump::DaCapo => ("Jump", "DaCapo"),
                    Jump::DaCapoFine => ("Jump", "DaCapoAlFine"),
                    Jump::DaCapoCoda => ("Jump", "DaCapoAlCoda"),
                    Jump::DalSegno => ("Jump", "DaSegno"),
                    Jump::DalSegnoFine => ("Jump", "DaSegnoAlFine"),
                    Jump::DalSegnoCoda => ("Jump", "DaSegnoAlCoda"),
                };
                let _ = writeln!(masters, "<{tag}>{n}</{tag}>");
            }
            masters += "</Directions>\n";
        }
        let ids: Vec<String> = columns.iter().map(|c| c[b].to_string()).collect();
        let _ = write!(masters, "<Bars>{}</Bars>\n</MasterBar>\n", ids.join(" "));
        if b > 0 && bar.len.is_some() {
            lost.insert("Bars of an irregular length look incomplete there.".into());
        }
    }
    if s.spans.iter().any(|x| x.kind == SpanKind::Slur) {
        lost.insert("Slurs are left out; hammer-ons and pull-offs are kept.".into());
    }
    lost.insert("Page layout, fonts and things moved by hand stay in VillaWolf.".into());
    let rhythms: String = o.rhythms.iter().enumerate().map(|(i, r)| format!("<Rhythm id=\"{i}\">\n{r}</Rhythm>\n")).collect();
    let m = &s.meta;
    let head: String = [("Title", &m.title), ("SubTitle", &m.subtitle), ("Artist", &String::new()), ("Album", &String::new()), ("Words", &m.lyricist), ("Music", &m.composer), ("WordsAndMusic", &String::new()), ("Copyright", &m.copyright), ("Tabber", &String::new()), ("Instructions", &String::new()), ("Notices", &String::new())].iter().map(|(t, v)| format!("<{t}>{}</{t}>\n", cd(v))).collect();
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<GPIF>\n<GPVersion>7.6.0</GPVersion>\n<GPRevision required=\"12021\" recommended=\"12023\">12025</GPRevision>\n<Encoding>\n<EncodingDescription>GP7</EncodingDescription>\n</Encoding>\n<Score>\n{head}<ScoreSystemsDefaultLayout>4</ScoreSystemsDefaultLayout>\n<ScoreSystemsLayout>4</ScoreSystemsLayout>\n<ScoreZoomPolicy>Value</ScoreZoomPolicy>\n<ScoreZoom>1</ScoreZoom>\n<MultiVoice>1></MultiVoice>\n</Score>\n<MasterTrack>\n<Tracks>{}</Tracks>\n<Automations>\n{tempi}</Automations>\n{}</MasterTrack>\n<Tracks>\n{tracks}</Tracks>\n<MasterBars>\n{masters}</MasterBars>\n<Bars>\n{}</Bars>\n<Voices>\n{}</Voices>\n<Beats>\n{}</Beats>\n<Notes>\n{}</Notes>\n<Rhythms>\n{rhythms}</Rhythms>\n</GPIF>\n",
        count.join(" "),
        if s.bars[0].len.is_some() { "<Anacrusis />\n" } else { "" },
        o.bars,
        o.voices,
        o.beats,
        o.notes
    );
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let opt = zip::write::SimpleFileOptions::default();
    for (n, d) in [("VERSION", b"7.0".as_slice()), ("Content/score.gpif", xml.as_bytes())] {
        z.start_file(n, opt).expect("writing to memory");
        z.write_all(d).expect("writing to memory");
    }
    (z.finish().expect("writing to memory").into_inner(), lost.into_iter().collect())
}
