//! The newer files: .gpx (version 6) and .gp (7 and 8). Both hold the same kind of XML, where
//! bars, voices, beats, notes and rhythms are lists that point at each other by number.

use super::*;
use roxmltree::{Document, Node as X};
use std::io::Read;

pub fn read(d: &[u8]) -> Result<Song, String> {
    let xml = if d.starts_with(b"PK") {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(d)).map_err(|e| format!("This Guitar Pro file can't be opened: {e}."))?;
        let name = z.file_names().find(|n| n.ends_with("score.gpif")).ok_or("There is no score in this Guitar Pro file.")?.to_string();
        let mut out = vec![];
        let f = z.by_name(&name).map_err(|e| e.to_string())?;
        f.take(200_000_000).read_to_end(&mut out).map_err(|e| format!("The score in this file is damaged: {e}."))?;
        out
    } else {
        let whole = unpack(d)?;
        file_in(&whole, "score.gpif").ok_or("There is no score in this Guitar Pro file.")?
    };
    let text = String::from_utf8_lossy(&xml);
    let doc = Document::parse(text.trim_start_matches('\u{feff}').trim_end_matches('\0')).map_err(|e| format!("The score in this file is damaged: {e}."))?;
    song(doc.root_element())
}

/// Undo the packing of .gpx: single bytes, or "copy so many from so far back".
fn unpack(d: &[u8]) -> Result<Vec<u8>, String> {
    if d.starts_with(b"BCFS") {
        return Ok(d[4..].to_vec());
    }
    let bad = || "This Guitar Pro file is damaged.".to_string();
    let size = u32::from_le_bytes(d.get(4..8).ok_or_else(bad)?.try_into().unwrap()) as usize;
    if size > 400_000_000 {
        return Err(bad());
    }
    let d = &d[8..];
    let mut at = 0usize;
    let mut bit = || {
        let b = d.get(at / 8).map(|b| b >> (7 - at % 8) & 1);
        at += 1;
        b.map(|b| b as usize)
    };
    // Numbers come with the highest bit first, or last.
    let mut out: Vec<u8> = vec![];
    'all: while out.len() < size {
        let mut high = |n: usize| (0..n).try_fold(0, |a, _| Some(a << 1 | bit()?));
        let Some(kind) = high(1) else { break };
        if kind == 1 {
            let Some(n) = high(4) else { break };
            let mut low = || (0..n).try_fold(0, |a, i| Some(a | bit()? << i));
            let (Some(back), Some(len)) = (low(), low()) else { break };
            let from = out.len().checked_sub(back).ok_or_else(bad)?;
            for i in 0..len.min(back) {
                let b = out[from + i];
                out.push(b);
            }
            if len == 0 && back == 0 {
                break;
            }
        } else {
            let mut low = |n: usize| (0..n).try_fold(0, |a, i| Some(a | bit()? << i));
            let Some(n) = low(2) else { break };
            for _ in 0..n {
                let Some(b) = (0..8).try_fold(0, |a, _| Some(a << 1 | bit()?)) else { break 'all };
                out.push(b as u8);
            }
        }
    }
    if !out.starts_with(b"BCFS") {
        return Err(bad());
    }
    Ok(out[4..].to_vec())
}
/// The unpacked .gpx is a small disk of 4096-byte sectors.
fn file_in(d: &[u8], name: &str) -> Option<Vec<u8>> {
    const S: usize = 4096;
    let int = |p: usize| Some(u32::from_le_bytes(d.get(p..p + 4)?.try_into().unwrap()) as usize);
    for k in 1..=d.len() / S {
        let p = k * S;
        if int(p) != Some(2) {
            continue;
        }
        let n = d.get(p + 4..p + 4 + 127)?;
        let n = &n[..n.iter().position(|b| *b == 0).unwrap_or(n.len())];
        if n != name.as_bytes() {
            continue;
        }
        let size = int(p + 0x8c)?;
        let mut out = vec![];
        let mut q = p + 0x94;
        while let Some(b) = int(q).filter(|b| *b != 0) {
            out.extend_from_slice(d.get(b * S..).map(|x| &x[..x.len().min(S)])?);
            q += 4;
        }
        out.truncate(size);
        return Some(out);
    }
    None
}

fn kid<'a>(n: X<'a, 'a>, name: &str) -> Option<X<'a, 'a>> {
    n.children().find(|c| c.has_tag_name(name))
}
fn txt<'a>(n: X<'a, 'a>, name: &str) -> Option<&'a str> {
    kid(n, name).and_then(|c| c.text()).map(|t| t.trim())
}
fn num<T: std::str::FromStr>(n: X, name: &str) -> Option<T> {
    txt(n, name)?.parse().ok()
}
fn ids(t: Option<&str>) -> Vec<i64> {
    t.unwrap_or("").split_whitespace().filter_map(|x| x.parse().ok()).collect()
}
/// The named value among a thing's properties.
fn prop<'a>(n: X<'a, 'a>, name: &str) -> Option<X<'a, 'a>> {
    kid(n, "Properties")?.children().find(|c| c.has_tag_name("Property") && c.attribute("name") == Some(name))
}
fn float(n: X, name: &str) -> Option<f32> {
    num(prop(n, name)?, "Float")
}
fn on(n: X, name: &str) -> bool {
    prop(n, name).is_some_and(|p| kid(p, "Enable").is_some())
}

type Table<'a> = HashMap<i64, X<'a, 'a>>;
fn table<'a>(root: X<'a, 'a>, group: &str) -> Table<'a> {
    kid(root, group).into_iter().flat_map(|g| g.children().filter(|c| c.is_element())).filter_map(|c| Some((c.attribute("id")?.parse().ok()?, c))).collect()
}

fn song(root: X) -> Result<Song, String> {
    let mut s = Song::default();
    if let Some(m) = kid(root, "Score") {
        let t = |n: &str| txt(m, n).unwrap_or("").to_string();
        (s.title, s.subtitle, s.artist, s.words, s.music, s.copyright) = (t("Title"), t("SubTitle"), t("Artist"), t("Words"), t("Music"), t("Copyright"));
        let both = t("WordsAndMusic");
        if s.words.is_empty() && s.music.is_empty() && !both.is_empty() {
            (s.words, s.music) = (both.clone(), both);
        }
    }
    let (bars, voices, beats, notes, rhythms) = (table(root, "Bars"), table(root, "Voices"), table(root, "Beats"), table(root, "Notes"), table(root, "Rhythms"));
    let mut speeds = vec![];
    if let Some(m) = kid(root, "MasterTrack") {
        s.pickup = kid(m, "Anacrusis").is_some();
        for a in kid(m, "Automations").into_iter().flat_map(|a| a.children().filter(|c| c.has_tag_name("Automation"))) {
            if txt(a, "Type") != Some("Tempo") {
                continue;
            }
            let v = txt(a, "Value").unwrap_or("120 2");
            let mut v = v.split_whitespace();
            let bpm = v.next().and_then(|x| x.parse().ok()).unwrap_or(120.0);
            let beat = match v.next() {
                Some("1") => Dur::new(3, 0),
                Some("3") => Dur::new(2, 1),
                Some("4") => Dur::new(1, 0),
                Some("5") => Dur::new(1, 1),
                _ => Dur::new(2, 0),
            };
            let bar = num(a, "Bar").unwrap_or(0);
            speeds.push(Speed { bar, at: num(a, "Position").unwrap_or(0.0), bpm, beat, text: txt(a, "Text").unwrap_or("").into() });
        }
    }
    s.tempos = speeds;

    // Bars are listed for one staff after the other.
    let masters: Vec<X> = kid(root, "MasterBars").into_iter().flat_map(|m| m.children().filter(|c| c.has_tag_name("MasterBar"))).collect();
    for m in &masters {
        s.bars.push(head(*m));
    }
    let mut column = 0;
    for t in kid(root, "Tracks").into_iter().flat_map(|t| t.children().filter(|c| c.has_tag_name("Track"))) {
        let staves: Vec<X> = kid(t, "Staves").into_iter().flat_map(|s| s.children().filter(|c| c.has_tag_name("Staff"))).collect();
        let mut tr = track(t, staves.first().copied().unwrap_or(t));
        let chords = chords(t, staves.first().copied().unwrap_or(t));
        let keys = drum_keys(t);
        for _ in 0..staves.len().max(1) {
            let mut out = vec![];
            for m in &masters {
                let id = ids(txt(*m, "Bars")).get(column).copied().unwrap_or(-1);
                let mut vs = vec![];
                for v in ids(bars.get(&id).and_then(|b| txt(*b, "Voices"))) {
                    let list = voices.get(&v).map(|v| ids(txt(*v, "Beats"))).unwrap_or_default();
                    vs.push(list.iter().filter_map(|b| beats.get(b)).map(|b| beat(*b, &notes, &rhythms, &tr, &chords, &keys)).collect());
                }
                out.push(vs);
            }
            tr.staves.push(out);
            column += 1;
        }
        s.tracks.push(tr);
    }
    Ok(s)
}

fn head(m: X) -> Head {
    let mut h = Head { time: (4, 4), ..Default::default() };
    if let Some((a, b)) = txt(m, "Time").and_then(|t| t.split_once('/')) {
        h.time = (a.trim().parse().unwrap_or(4), b.trim().parse().unwrap_or(4));
    }
    h.key = kid(m, "Key").and_then(|k| num(k, "AccidentalCount")).unwrap_or(0);
    if let Some(r) = kid(m, "Repeat") {
        h.start = r.attribute("start") == Some("true");
        if r.attribute("end") == Some("true") {
            h.end = r.attribute("count").and_then(|c| c.parse().ok()).unwrap_or(2).max(2);
        }
    }
    h.endings = ids(txt(m, "AlternateEndings")).iter().filter(|e| (1..=32).contains(*e)).map(|e| 1u32 << (e - 1)).sum();
    if let Some(x) = kid(m, "Section") {
        h.section = [txt(x, "Letter"), txt(x, "Text")].into_iter().flatten().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
    }
    h.double = kid(m, "DoubleBar").is_some();
    h.swing = txt(m, "TripletFeel").is_some_and(|t| t != "NoTripletFeel");
    if let Some(d) = kid(m, "Directions") {
        for x in d.children().filter(|c| c.is_element()) {
            h.jumps.extend(match x.text().unwrap_or("").trim() {
                "Coda" => Some(Jump::Coda),
                "Segno" => Some(Jump::Segno),
                "Fine" => Some(Jump::Fine),
                "DaCapo" => Some(Jump::DaCapo),
                "DaCapoAlCoda" => Some(Jump::DaCapoCoda),
                "DaCapoAlFine" => Some(Jump::DaCapoFine),
                "DaSegno" => Some(Jump::DalSegno),
                "DaSegnoAlCoda" => Some(Jump::DalSegnoCoda),
                "DaSegnoAlFine" => Some(Jump::DalSegnoFine),
                "DaCoda" => Some(Jump::ToCoda),
                _ => None,
            });
        }
    }
    h
}

fn track(t: X, staff: X) -> Track {
    let find = |n: &str| prop(staff, n).or_else(|| prop(t, n));
    let mut tuning: Vec<u8> = ids(find("Tuning").and_then(|p| txt(p, "Pitches"))).iter().map(|x| *x as u8).collect();
    tuning.reverse();
    let kind = kid(t, "InstrumentSet").and_then(|i| txt(i, "Type")).unwrap_or("").to_lowercase();
    let midi = kid(t, "GeneralMidi");
    let drums = kind.contains("drum") || kind.contains("percussion") || midi.and_then(|m| m.attribute("table")) == Some("Percussion") || kid(t, "Instrument").and_then(|i| i.attribute("ref")).is_some_and(|r| r == "drmkt" || r.contains("perc"));
    let program = t.descendants().find(|n| n.has_tag_name("Sound")).and_then(|s| kid(s, "MIDI")).and_then(|m| num(m, "Program")).or_else(|| midi.and_then(|m| num(m, "Program"))).unwrap_or(25);
    // Where the strip keeps the balance and the volume.
    let strip: Vec<f32> = t.descendants().find(|n| n.has_tag_name("ChannelStrip")).and_then(|c| txt(c, "Parameters")).unwrap_or("").split_whitespace().filter_map(|x| x.parse().ok()).collect();
    let state = txt(t, "PlaybackState").unwrap_or("");
    Track {
        name: txt(t, "Name").unwrap_or("").into(),
        abbr: txt(t, "ShortName").unwrap_or("").into(),
        program,
        drums,
        tuning: if drums { vec![] } else { tuning },
        capo: find("CapoFret").and_then(|p| num(p, "Fret")).unwrap_or(0),
        volume: strip.get(12).map_or(1.0, |v| v / 0.8),
        pan: strip.get(11).map_or(0.0, |v| v * 2.0 - 1.0),
        mute: state == "Mute",
        solo: state == "Solo",
        staves: vec![],
    }
}

/// Chord names and shapes by number.
fn chords(t: X, staff: X) -> HashMap<String, (String, Vec<i8>)> {
    let mut out = HashMap::new();
    for of in [t, staff] {
        for p in ["DiagramCollection", "DiagramWorkingSet", "ChordCollection", "ChordWorkingSet"] {
            for i in prop(of, p).and_then(|p| kid(p, "Items")).into_iter().flat_map(|x| x.children().filter(|c| c.has_tag_name("Item"))) {
                let Some(id) = i.attribute("id") else { continue };
                let mut frets = vec![];
                if let Some(d) = kid(i, "Diagram") {
                    let base: i8 = d.attribute("baseFret").and_then(|b| b.parse().ok()).unwrap_or(0);
                    frets = vec![-1i8; d.attribute("stringCount").and_then(|b| b.parse().ok()).unwrap_or(6usize).min(10)];
                    for f in d.children().filter(|c| c.has_tag_name("Fret")) {
                        let get = |n: &str| f.attribute(n).and_then(|v| v.parse::<i8>().ok());
                        if let (Some(st), Some(fr)) = (get("string"), get("fret")) {
                            if let Some(x) = frets.get_mut(st.max(0) as usize) {
                                *x = if fr > 0 { fr + base } else { fr };
                            }
                        }
                    }
                }
                out.entry(id.to_string()).or_insert((i.attribute("name").unwrap_or("").trim().to_string(), frets));
            }
        }
    }
    out
}
/// What each line of a drum track's own list plays.
fn drum_keys(t: X) -> Vec<u8> {
    kid(t, "InstrumentSet").into_iter().flat_map(|i| i.descendants().filter(|n| n.has_tag_name("Articulation"))).map(|a| num(a, "OutputMidiNumber").unwrap_or(38)).collect()
}
/// Drums of version 6: element and variation.
fn drum_of(element: usize, variation: usize) -> u8 {
    const E: [[u8; 3]; 17] = [
        [35, 35, 35], [38, 37, 40], [56, 56, 56], [56, 56, 56], [56, 56, 56], [41, 41, 41], [43, 43, 43], [45, 45, 45], [47, 47, 47], [48, 48, 48], [42, 46, 46], [44, 44, 44], [57, 57, 57], [49, 49, 49], [55, 55, 55], [51, 53, 59], [52, 52, 52],
    ];
    E.get(element).map_or(38, |e| e[variation.min(2)])
}

fn points(n: X, a: &str) -> Curve {
    // "BendOriginValue" … on notes, "WhammyBarOriginValue" … on beats.
    let v = |k: &str| float(n, &format!("{a}{k}"));
    let (from, to) = (v("OriginValue").unwrap_or(0.0), v("DestinationValue").unwrap_or(0.0));
    let mid = v("MiddleValue");
    let (m1, m2) = (v("MiddleOffset1").unwrap_or(50.0), v("MiddleOffset2").unwrap_or(50.0));
    let (o, d) = (v("OriginOffset").unwrap_or(0.0), v("DestinationOffset").unwrap_or(100.0));
    curve(from, mid, to, o, m1, m2, d)
}
fn curve(from: f32, mid: Option<f32>, to: f32, o: f32, m1: f32, m2: f32, d: f32) -> Curve {
    let mut p = vec![(0.0, from), (o, from)];
    if let Some(m) = mid {
        p.extend([(m1, m), (m2.max(m1), m)]);
    }
    p.push((d.max(p.last().unwrap().0), to));
    Curve(p.into_iter().map(|(a, b)| (a / 100.0, b / 50.0)).collect()).tidy()
}

fn beat(x: X, notes: &Table, rhythms: &Table, t: &Track, chords: &HashMap<String, (String, Vec<i8>)>, keys: &[u8]) -> Beat {
    let r = kid(x, "Rhythm").and_then(|r| r.attribute("ref")).and_then(|r| r.parse().ok()).and_then(|r: i64| rhythms.get(&r));
    let base = match r.and_then(|r| txt(*r, "NoteValue")) {
        Some("Long" | "DoubleWhole") => -1,
        Some("Whole") => 0,
        Some("Half") => 1,
        Some("Eighth") => 3,
        Some("16th") => 4,
        Some("32nd") => 5,
        Some("64th") => 6,
        Some("128th" | "256th") => 7,
        _ => 2,
    };
    let dots = r.and_then(|r| kid(*r, "AugmentationDot")).and_then(|d| d.attribute("count")).and_then(|c| c.parse().ok()).unwrap_or(0u8).min(3);
    let mut b = Beat::new(Dur::new(base, if base + dots as i8 > 7 { 0 } else { dots }));
    if let Some(p) = r.and_then(|r| kid(*r, "PrimaryTuplet")) {
        let g = |n: &str| p.attribute(n.to_lowercase().as_str()).and_then(|v| v.parse().ok()).or_else(|| num(p, n)).unwrap_or(1u16);
        b.tup = (g("Num"), g("Den"));
    }
    b.grace = kid(x, "GraceNotes").is_some();
    b.on_beat = txt(x, "GraceNotes") == Some("OnBeat");
    b.text = txt(x, "FreeText").unwrap_or("").into();
    b.chord = txt(x, "Chord").and_then(|c| chords.get(c)).cloned();
    b.dynamic = txt(x, "Dynamic").and_then(|d| DYNAMICS.iter().find(|n| n.eq_ignore_ascii_case(d))).copied().unwrap_or("");
    b.hairpin = match txt(x, "Hairpin") {
        Some("Crescendo") => 1,
        Some(_) => -1,
        _ => 0,
    };
    b.octave = match txt(x, "Ottavia") {
        Some("8va") => 1,
        Some("8vb") => -1,
        Some("15ma") => 2,
        Some("15mb") => -2,
        _ => 0,
    };
    b.lyrics = kid(x, "Lyrics").into_iter().flat_map(|l| l.children().filter(|c| c.has_tag_name("Line"))).map(|l| l.text().unwrap_or("").to_string()).collect();
    b.ev.trem = match txt(x, "Tremolo") {
        Some("1/2") => 1,
        Some("1/4") => 2,
        Some(_) => 3,
        _ => 0,
    };
    let play = &mut b.ev.play;
    play.fade = match txt(x, "Fadding") {
        Some("FadeIn") => 1,
        Some("FadeOut") => -1,
        Some(_) => 2,
        _ => 0,
    };
    play.wah = match txt(x, "Wah") {
        Some("Open") => 1,
        Some("Closed") => -1,
        _ => 0,
    };
    let way = |v: Option<&str>| match v {
        Some("Up") => 1i8,
        Some("Down") => -1,
        _ => 0,
    };
    match way(txt(x, "Arpeggio")) {
        0 => {}
        // The arrow of the file points along the page of tablature: down is towards the lowest line.
        d => (b.ev.arpeggio, b.ev.arp_dir) = (true, d),
    }
    let dir = |n: &str| way(prop(x, n).and_then(|p| txt(p, "Direction")));
    play.brush = -dir("Brush");
    b.ev.art |= match dir("PickStroke") {
        1 => art::UPBOW,
        -1 => art::DOWNBOW,
        _ => 0,
    };
    play.scrape = dir("PickScrape");
    b.barre = prop(x, "BarreFret").and_then(|p| num::<u8>(p, "Fret")).filter(|f| *f > 0).map(|f| (f, prop(x, "BarreString").and_then(|p| num::<i32>(p, "String")) == Some(1)));
    play.rasg = prop(x, "Rasgueado").is_some();
    if on(x, "Slapped") {
        play.strike = Strike::Slap;
    }
    if on(x, "Popped") {
        play.strike = Strike::Pop;
    }
    if let Some(w) = kid(x, "Whammy") {
        let v = |n: &str| w.attribute(n).and_then(|v| v.parse::<f32>().ok());
        play.whammy = curve(v("originValue").unwrap_or(0.0), v("middleValue"), v("destinationValue").unwrap_or(0.0), v("originOffset").unwrap_or(0.0), v("middleOffset1").unwrap_or(50.0), v("middleOffset2").unwrap_or(50.0), v("destinationOffset").unwrap_or(100.0));
    } else if on(x, "WhammyBar") {
        play.whammy = points(x, "WhammyBar");
    }
    let shake = match prop(x, "VibratoWTremBar").and_then(|p| txt(p, "Strength")) {
        Some("Wide") => 2,
        Some(_) => 1,
        _ => 0,
    };
    for n in ids(txt(x, "Notes")) {
        if let Some(n) = notes.get(&n) {
            let mut t = tone(*n, t, keys, &mut b.ev);
            t.note.vib = t.note.vib.max(shake);
            b.notes.push(t);
        }
    }
    b
}

fn tone(x: X, t: &Track, keys: &[u8], ev: &mut Event) -> Tone {
    let int = |n: &str, c: &str| prop(x, n).and_then(|p| num::<i32>(p, c));
    let strings = t.tuning.len() as i32;
    let midi = int("Midi", "Number");
    let string = int("String", "String").map_or(0, |s| (strings - 1 - s).clamp(0, 15));
    let mut n = Tone::new(string as u8, int("Fret", "Fret").unwrap_or(0));
    if t.drums {
        let own = num::<usize>(x, "InstrumentArticulation").and_then(|i| keys.get(i)).copied();
        let old = int("Element", "Element").map(|e| drum_of(e.max(0) as usize, int("Variation", "Variation").unwrap_or(0).max(0) as usize));
        n.drum = own.filter(|k| *k > 0).or(old).or(midi.map(|m| m.clamp(0, 127) as u8));
        // Ties hold a drum by its key.
        n.string = n.drum.unwrap_or(0);
    } else if prop(x, "Fret").is_none() {
        // Written on an instrument without strings: only the pitch is there.
        let m = midi.or_else(|| Some(int("Octave", "Number")? * 12 + int("Tone", "Step")?)).unwrap_or(60);
        n.fret = m - t.tuning.first().map_or(40, |o| *o as i32 + t.capo as i32);
        n.string = if t.tuning.is_empty() { m.clamp(0, 127) as u8 } else { 0 };
        if t.tuning.is_empty() {
            n.fret = m - 40;
        }
    }
    if let Some(p) = prop(x, "ConcertPitch").and_then(|p| kid(p, "Pitch")) {
        let step = txt(p, "Step").and_then(|s| STEP_NAMES.iter().position(|n| *n == s));
        let alter = match txt(p, "Accidental") {
            Some("#") => 1,
            Some("b") => -1,
            Some("x" | "##") => 2,
            Some("bb") => -2,
            _ => 0,
        };
        // Its octaves are numbered one higher.
        n.spelled = step.zip(num::<i8>(p, "Octave")).map(|(s, o)| Pitch::new(s as i8, alter, o - 1));
    }
    n.tied = kid(x, "Tie").is_some_and(|t| t.attribute("destination") == Some("true"));
    n.dead = on(x, "Muted");
    n.mute = on(x, "PalmMuted");
    n.ring = kid(x, "LetRing").is_some();
    n.note.paren = kid(x, "AntiAccent").is_some();
    n.note.hopo = on(x, "HopoOrigin");
    n.note.vib = match txt(x, "Vibrato") {
        Some("Wide") => 2,
        Some(_) => 1,
        _ => 0,
    };
    let k: u32 = num(x, "Accent").unwrap_or(0);
    ev.art |= [(1, art::STACCATO), (4, art::MARCATO), (8, art::ACCENT), (16, art::TENUTO)].iter().filter(|a| k & a.0 != 0).map(|a| a.1).sum::<u32>();
    if kid(x, "Trill").is_some() {
        ev.art |= art::TRILL;
    }
    ev.art |= match txt(x, "Ornament") {
        Some("Turn") => art::TURN,
        Some("InvertedTurn") => art::TURN_INV,
        Some("UpperMordent") => art::PRALL,
        Some("LowerMordent") => art::MORDENT,
        _ => 0,
    };
    if on(x, "Tapped") || on(x, "LeftHandTapped") {
        ev.play.strike = Strike::Tap;
    }
    if let Some(f) = prop(x, "Slide").and_then(|p| num(p, "Flags")) {
        super::old::slides(&mut n.note, f);
        if f & 0xc0 != 0 {
            ev.play.scrape = if f & 0x40 != 0 { -1 } else { 1 };
        }
    }
    if on(x, "Bended") {
        n.note.bend = points(x, "Bend");
    }
    let node = prop(x, "HarmonicFret").and_then(|p| num(p, "HFret")).unwrap_or(12.0);
    n.note.harm = match prop(x, "HarmonicType").and_then(|p| txt(p, "HType")) {
        Some("Natural") => Harm { kind: HarmKind::Natural, node: if n.fret > 0 { n.fret as f32 } else { node } },
        Some("Artificial") => Harm { kind: HarmKind::Artificial, node },
        Some("Pinch") => Harm { kind: HarmKind::Pinch, node },
        Some("Tap") => Harm { kind: HarmKind::Tapped, node },
        Some("Semi") => Harm { kind: HarmKind::Semi, node },
        Some("Feedback") => Harm { kind: HarmKind::Feedback, node },
        _ => Harm::default(),
    };
    if n.note.harm.kind == HarmKind::Natural && n.fret == 0 {
        n.fret = node.round() as i32;
    }
    n.note.lh = match txt(x, "LeftFingering") {
        Some("Open") => Some(0),
        Some("I") => Some(1),
        Some("M") => Some(2),
        Some("A") => Some(3),
        Some("C") => Some(4),
        Some("P") => Some(5),
        _ => None,
    };
    n.note.rh = txt(x, "RightFingering").and_then(|f| ["P", "I", "M", "A", "C"].iter().position(|x| *x == f)).map(|x| x as u8);
    n.note.circled = on(x, "ShowStringNumber");
    n
}
