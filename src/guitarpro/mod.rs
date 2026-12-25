//! Guitar Pro files, every version from 1 to 8. The readers (`old.rs` for the binary files up to
//! version 5, `gpif.rs` for the newer ones) only collect what the file says in a [`Song`];
//! this module turns that into a score. Written from the formats themselves, by looking at files.

mod gpif;
mod old;
mod write;
pub use write::export;

use crate::edit::{blank, decompose, fill_rests};
use crate::model::*;
use std::collections::HashMap;
use std::sync::Arc;

/// What a file holds, before it is a score.
#[derive(Default)]
pub struct Song {
    title: String,
    subtitle: String,
    artist: String,
    words: String,
    music: String,
    copyright: String,
    bars: Vec<Head>,
    tracks: Vec<Track>,
    tempos: Vec<Speed>,
    /// Track, and lines of (first bar, words).
    lyrics: Option<(usize, Vec<(usize, String)>)>,
    pickup: bool,
    notes: Vec<String>,
}
struct Speed {
    bar: usize,
    /// Part of the bar.
    at: f64,
    bpm: f32,
    beat: Dur,
    text: String,
}
/// What all tracks share in a bar.
#[derive(Clone, Default)]
struct Head {
    time: (u8, u8),
    key: i8,
    start: bool,
    /// How many times the passage is played, 0 for no repeat.
    end: u8,
    /// Endings, one bit each.
    endings: u32,
    section: String,
    double: bool,
    /// Eighths or sixteenths are played unevenly.
    swing: bool,
    jumps: Vec<Jump>,
}
#[derive(Default)]
struct Track {
    name: String,
    abbr: String,
    program: u8,
    drums: bool,
    /// Open strings from the highest.
    tuning: Vec<u8>,
    capo: u8,
    volume: f32,
    pan: f32,
    mute: bool,
    solo: bool,
    /// Staves, bars, voices, beats.
    staves: Vec<Vec<Vec<Vec<Beat>>>>,
}
struct Beat {
    ev: Event,
    tup: (u16, u16),
    notes: Vec<Tone>,
    /// Takes no time of its own and leads into the next beat.
    grace: bool,
    /// Such a note starts on the beat, not before it.
    on_beat: bool,
    text: String,
    chord: Option<(String, Vec<i8>)>,
    dynamic: &'static str,
    /// 1 while it gets louder, -1 softer.
    hairpin: i8,
    octave: i8,
    /// The fret of a barré, and whether it is a half one.
    barre: Option<(u8, bool)>,
    lyrics: Vec<String>,
}
impl Beat {
    fn new(dur: Dur) -> Beat {
        Beat { ev: Event::new(dur, vec![]), tup: (1, 1), notes: vec![], grace: false, on_beat: false, text: String::new(), chord: None, dynamic: "", hairpin: 0, octave: 0, barre: None, lyrics: vec![] }
    }
}
struct Tone {
    /// 0 is the highest.
    string: u8,
    fret: i32,
    /// The sound goes on from the note before.
    tied: bool,
    dead: bool,
    mute: bool,
    ring: bool,
    /// The key on a drum map.
    drum: Option<u8>,
    spelled: Option<Pitch>,
    /// Everything else is set here already.
    note: Note,
    lead: Option<Grace>,
}
impl Tone {
    fn new(string: u8, fret: i32) -> Tone {
        Tone { string, fret, tied: false, dead: false, mute: false, ring: false, drum: None, spelled: None, note: Note::new(Pitch::new(0, 0, 4)), lead: None }
    }
}
/// Loudness steps, softest first.
const DYNAMICS: [&str; 8] = ["ppp", "pp", "p", "mp", "mf", "f", "ff", "fff"];

pub fn import(data: &[u8]) -> Result<(Score, Vec<String>), String> {
    let song = if data.starts_with(b"PK") || data.starts_with(b"BCF") { gpif::read(data)? } else { old::read(data)? };
    if song.bars.is_empty() || song.tracks.is_empty() {
        return Err("This Guitar Pro file has no music in it.".into());
    }
    Ok(build(song))
}

/// The nearest thing in the catalog.
fn instrument(t: &Track) -> &'static Def {
    let p = t.program;
    let strings = t.tuning.len();
    let key = if t.drums {
        "drum-kit"
    } else if (32..40).contains(&p) || (strings > 0 && t.tuning.iter().max() < Some(&50) && (24..40).contains(&p)) {
        "bass-guitar"
    } else if strings == 4 && t.tuning.iter().min() >= Some(&53) && matches!(p, 24 | 25) {
        "ukulele"
    } else {
        match p {
            24 => "guitar",
            25 => "guitar-tab",
            26..=31 => "electric-guitar",
            0..=3 => "piano",
            4 | 5 | 7 => "electric-piano",
            16..=20 => "organ",
            21..=23 => "accordion",
            44 | 45 | 48..=51 => "violin",
            52..=54 | 85 | 91 => "solo-voice",
            55..=56 | 59 | 61..=63 => "trumpet-c",
            60 => "horn-f",
            64 => "soprano-sax",
            65 => "alto-sax",
            66 => "tenor-sax",
            67 => "baritone-sax",
            75..=79 => "flute",
            80..=103 | 118..=127 => "synth",
            _ => CATALOG.iter().find(|d| d.program == p).map_or("synth", |d| d.key),
        }
    };
    def(key).unwrap()
}

/// Lengths that fit the bar: tuplets grouped, holes filled, what sticks out cut off.
fn fit(beats: Vec<(Event, (u16, u16))>, len: Tick, ts: TimeSig) -> (Vec<Event>, bool) {
    let mut out: Vec<Event> = vec![];
    let mut it = beats.into_iter().peekable();
    while let Some((first, r)) = it.next() {
        if r.0 == r.1 || r.0 == 0 || r.1 == 0 {
            out.push(first);
            continue;
        }
        // A group is whole when it holds `n` of its smallest value, or a multiple of that.
        let plain = |e: &Event| Dur::new(e.dur.base + e.dur.dots as i8, 0).ticks();
        let (mut sum, mut unit) = (first.dur.ticks(), plain(&first));
        let mut group = vec![first];
        let whole = |sum: Tick, unit: Tick, k: usize| sum % (unit * r.0 as i64) == 0 && k > 1;
        while !whole(sum, unit, group.len()) {
            let Some((e, _)) = it.next_if(|x| x.1 == r) else { break };
            sum += e.dur.ticks();
            unit = unit.min(plain(&e));
            group.push(e);
        }
        let lack = (-sum).rem_euclid(unit * r.0 as i64);
        group.extend(decompose(0, lack, TimeSig::new(4, 4), false).into_iter().map(Event::rest));
        sum += lack;
        while sum % (2 * unit * r.0 as i64) == 0 {
            unit *= 2;
        }
        let Some(base) = (-1..=7).find(|b| Dur::new(*b, 0).ticks() == unit) else { continue };
        let k = (sum / (unit * r.0 as i64)) as u16;
        let t = Tup { id: new_id(), n: r.0 * k, m: r.1 * k, base };
        out.extend(group.into_iter().map(|e| Event { tup: Some(t), ..e }));
    }
    let mut cut = false;
    let mut pos: Tick = 0;
    let mut keep = vec![];
    for e in out {
        let t = e.ticks();
        if pos + t > len {
            cut |= !e.is_rest();
            let room = len - pos;
            if e.tup.is_none() && room > 0 {
                if let [d] = decompose(pos, len, ts, true)[..] {
                    keep.push(Event { dur: d, ..e });
                    pos += d.ticks();
                }
            }
            break;
        }
        pos += t;
        keep.push(e);
    }
    // What is left becomes rests. A torn tuplet goes with them.
    loop {
        let rests = fill_rests(pos, len, ts);
        if pos + rests.iter().map(|r| r.ticks()).sum::<Tick>() == len {
            keep.extend(rests);
            return (keep, cut);
        }
        let Some(t) = keep.pop() else { return (fill_rests(0, len, ts), true) };
        pos -= t.ticks();
        cut |= !t.is_rest();
        while let Some(last) = keep.last().filter(|l| t.tup.is_some() && l.tup.map(|x| x.id) == t.tup.map(|x| x.id)) {
            pos -= last.ticks();
            keep.pop();
        }
    }
}

fn mark(tick: Tick, kind: MarkKind) -> Mark {
    Mark { id: new_id(), tick, kind, dx: 0.0, dy: 0.0, look: Default::default() }
}
/// Join neighbours with the same sign into lines.
fn lines<T: Copy + PartialEq>(at: &[((usize, Tick), Option<T>, bool)], mut line: impl FnMut(T, (usize, Tick), (usize, Tick))) {
    let mut open: Option<(T, (usize, Tick), (usize, Tick))> = None;
    for (p, v, rest) in at {
        match (&mut open, v) {
            (Some(o), Some(v)) if o.0 == *v => o.2 = *p,
            (_, None) if *rest => {}
            _ => {
                if let Some((v, a, b)) = open.take() {
                    line(v, a, b);
                }
                open = v.map(|v| (v, *p, *p));
            }
        }
    }
    if let Some((v, a, b)) = open {
        line(v, a, b);
    }
}

fn build(mut song: Song) -> (Score, Vec<String>) {
    let n = song.bars.len();
    let sig = |h: &Head| TimeSig::new(h.time.0.clamp(1, 32), if h.time.1.is_power_of_two() && h.time.1 <= 32 { h.time.1 } else { 4 });
    let by = match (song.words.trim(), song.music.trim()) {
        ("", "") => song.artist.clone(),
        ("", m) | (m, "") => m.to_string(),
        (w, m) if w == m => m.to_string(),
        (_, m) => m.to_string(),
    };
    let mut s = blank(&song.title, &by, &[], n, sig(&song.bars[0]), song.bars[0].key.clamp(-7, 7), 120.0);
    s.meta.subtitle = song.subtitle.clone();
    if by != song.artist && s.meta.subtitle.is_empty() {
        s.meta.subtitle = song.artist.clone();
    }
    if !song.words.is_empty() && song.words != by {
        s.meta.lyricist = song.words.clone();
    }
    s.meta.copyright = song.copyright.clone();

    // What all staves share.
    let mut swing = false;
    for i in 0..n {
        let h = song.bars[i].clone();
        let was = i.checked_sub(1).map(|i| song.bars[i].clone());
        let b = s.bar_mut(i);
        if was.as_ref().is_some_and(|w| sig(w) != sig(&h)) {
            b.time = Some(sig(&h));
        }
        if was.as_ref().is_some_and(|w| w.key != h.key) {
            b.key = Some(h.key.clamp(-7, 7));
        }
        b.repeat_start = h.start;
        b.repeat_end = h.end;
        if h.double && i + 1 < n {
            b.barline = Barline::Double;
        }
        if !h.section.is_empty() {
            b.rehearsal = Some(Rehearsal { text: h.section.clone(), ..Default::default() });
        }
        b.jumps = h.jumps.clone();
        if h.swing != swing {
            swing = h.swing;
            let (bpm, beat) = song.tempos.iter().rev().find(|t| t.bar <= i).map_or((120.0, Dur::new(2, 0)), |t| (t.bpm, t.beat));
            if !song.tempos.iter().any(|t| t.bar == i && t.at == 0.0) || i == 0 {
                b.tempos.push(Tempo { id: new_id(), tick: 0, text: if swing { "Swing" } else { "Straight" }.into(), bpm, beat, show_bpm: false, capsule: true, dx: 0.0, dy: 0.0, look: Default::default() });
            }
        }
    }
    for t in &song.tempos {
        if t.bar >= n || t.bpm < 1.0 {
            continue;
        }
        let tick = ((t.at * s.bar_len(t.bar) as f64 / (Q / 4) as f64).round() as Tick * (Q / 4)).min(s.bar_len(t.bar) - 1);
        let new = Tempo { id: new_id(), tick, text: t.text.clone(), bpm: t.bpm.clamp(10.0, 600.0), beat: t.beat, show_bpm: true, capsule: false, dx: 0.0, dy: 0.0, look: Default::default() };
        let b = s.bar_mut(t.bar);
        b.tempos.retain(|x| x.tick != tick || x.capsule);
        b.tempos.push(new);
        b.tempos.sort_by_key(|t| t.tick);
    }
    let mut i = 0;
    let mut endings = vec![];
    while i < n {
        let e = song.bars[i].endings;
        let mut j = i;
        while e != 0 && j + 1 < n && song.bars[j + 1].endings == e && song.bars[j].end == 0 {
            j += 1;
        }
        // The sign goes on to the end of the passage.
        if e != 0 && song.bars[j].end == 0 {
            if let Some(z) = (j + 1..n).find(|&z| song.bars[z].end > 0 || song.bars[z].start || song.bars[z].endings != 0).filter(|&z| song.bars[z].end > 0 && !song.bars[z].start && song.bars[z].endings == 0) {
                j = z;
            }
        }
        if e != 0 {
            endings.push((i, j, (0..32).filter(|k| e >> k & 1 == 1).map(|k| format!("{}.", k + 1)).collect::<Vec<_>>().join(", ")));
        }
        i = j + 1;
    }

    let lyrics = song.lyrics.take();
    let mut cut = 0;
    let mut order = vec![];
    for (ti, t) in song.tracks.iter_mut().enumerate() {
        let d = instrument(t);
        let pid = s.add_player(d);
        order.push(pid);
        let program = t.program;
        let strings = t.tuning.clone();
        let p = s.players.iter_mut().find(|p| p.id == pid).unwrap();
        if !t.name.trim().is_empty() {
            p.instr.name = t.name.trim().into();
            if !t.abbr.trim().is_empty() {
                p.instr.abbr = t.abbr.trim().into();
            }
        }
        if !t.drums {
            p.instr.program = program.min(127);
        }
        (p.volume, p.pan, p.mute, p.solo) = (t.volume.clamp(0.0, 1.25), t.pan.clamp(-1.0, 1.0), t.mute, t.solo);
        let name = p.instr.name.clone();
        s.parts.iter_mut().filter(|x| x.players == [pid]).for_each(|x| x.name = name.clone());
        let mine: Vec<usize> = (0..s.staves.len()).filter(|&i| s.staves[i].player == pid).collect();
        if let Some(&tab) = mine.iter().find(|&&i| s.staves[i].kind == StaffKind::Tab) {
            if (3..=10).contains(&strings.len()) {
                let st = &mut s.staves[tab];
                (st.tuning, st.lines, st.capo) = (strings.clone(), strings.len() as u8, t.capo.min(12));
            }
        }
        let notation: Vec<usize> = mine.into_iter().filter(|&i| s.staves[i].mirror.is_none()).collect();
        let open: Vec<i32> = strings.iter().map(|x| *x as i32 + t.capo as i32).collect();
        for (k, bars) in std::mem::take(&mut t.staves).into_iter().enumerate() {
            let Some(&staff) = notation.get(k) else {
                if bars.iter().flatten().flatten().any(|b| !b.notes.is_empty()) {
                    song.notes.push(format!("{name}: a further staff was left out."));
                }
                continue;
            };
            let words = lyrics.as_ref().filter(|l| l.0 == ti && k == 0).map(|l| l.1.as_slice()).unwrap_or(&[]);
            cut += put_staff(&mut s, staff, bars, &open, t.drums, words);
            if s.tab_of(staff).is_none() {
                // A piano or a voice: the strings of the file mean nothing here.
                for c in &mut s.staves[staff].cells {
                    let c = Arc::make_mut(c);
                    for e in c.voices.iter_mut().flatten() {
                        e.notes.iter_mut().chain(e.grace.iter_mut().flat_map(|g| &mut g.notes)).for_each(|n| n.string = None);
                        // Two strings may have sounded one key.
                        e.notes.dedup_by(|a, b| a.pitch == b.pitch && a.head == b.head);
                    }
                }
            }
        }
    }
    // The order of the tracks is the order of the file.
    let at = |id: Id| order.iter().position(|o| *o == id).unwrap_or(0);
    s.players.sort_by_key(|p| at(p.id));
    s.staves.sort_by_key(|x| at(x.player));
    s.parts.sort_by_key(|p| p.players.first().map_or(0, |x| at(*x)));
    for (b0, b1, text) in endings {
        let staff = s.staves[0].id;
        s.spans.push(Span { id: new_id(), kind: SpanKind::Volta, staff, b0, t0: 0, b1, t1: 0, voice: 0, text, side: 0, dx: 0.0, dy: 0.0, bend: Bend::default() });
    }
    if song.pickup {
        pickup(&mut s);
    }
    s.setup.staff_mm = crate::edit::staff_size_for(s.staves.len());
    if cut > 0 {
        song.notes.push(format!("{cut} {} held more notes than fit the time signature. What was too long is left out.", if cut == 1 { "bar" } else { "bars" }));
    }
    (s, song.notes)
}

/// An upbeat: the first bar is only as long as what is played in it.
fn pickup(s: &mut Score) {
    let full = s.bar_len(0);
    let mut len = 0;
    for st in &s.staves {
        for v in &st.cells[0].voices {
            let mut p = 0;
            for e in v {
                p += e.ticks();
                if !e.is_rest() {
                    len = len.max(p);
                }
            }
        }
    }
    if len <= 0 || len >= full || len % (Q / 32) != 0 {
        return;
    }
    s.bar_mut(0).len = Some(len);
    let ts = s.time_at(0);
    for st in &mut s.staves {
        let c = Arc::make_mut(&mut st.cells[0]);
        for v in c.voices.iter_mut().filter(|v| !v.is_empty()) {
            let evs = std::mem::take(v).into_iter().map(|e| (Event { tup: None, ..e.clone() }, e.tup.map_or((1, 1), |t| (t.n, t.m)))).collect();
            *v = fit(evs, len, ts).0;
        }
        c.marks.retain(|m| m.tick < len);
    }
}

/// Write one staff. Returns how many bars were too full.
fn put_staff(s: &mut Score, staff: usize, mut bars: Vec<Vec<Vec<Beat>>>, open: &[i32], drums: bool, words: &[(usize, String)]) -> usize {
    let n = s.bars.len();
    bars.truncate(n);
    let sid = s.staves[staff].id;
    let mut spans: Vec<Span> = vec![];
    let mut cut = 0;
    let mut loud = "";
    let mut shapes: Vec<String> = vec![];
    let varied = {
        let mut d = bars.iter().flatten().flatten().filter(|b| !b.notes.is_empty()).map(|b| b.dynamic).filter(|d| !d.is_empty());
        let first = d.next();
        d.any(|x| Some(x) != first)
    };
    let mut verses: Vec<(usize, Vec<Lyric>)> = words.iter().map(|w| (w.0, syllables(&w.1))).collect();
    verses.iter_mut().for_each(|v| v.1.reverse());
    let voices = bars.iter().map(|b| b.len()).max().unwrap_or(0).min(4);
    for v in 0..voices {
        // Frets the strings are held at, and where: bar, beat in that voice, note.
        let mut held: HashMap<u8, (usize, usize, usize, i32)> = HashMap::new();
        let mut before: Option<(usize, usize)> = None;
        let mut done: Vec<Vec<(Event, (u16, u16))>> = vec![];
        let mut side: HashMap<Id, Beat> = HashMap::new();
        let mut leads: Vec<Grace> = vec![];
        for b in 0..n {
            let key = s.key_at(b);
            let mut out: Vec<(Event, (u16, u16))> = vec![];
            for mut beat in bars.get_mut(b).and_then(|x| x.get_mut(v)).map(std::mem::take).unwrap_or_default() {
                let mut ev = std::mem::replace(&mut beat.ev, Event::rest(Dur::new(2, 0)));
                let mut ties = vec![];
                for t in &mut beat.notes {
                    let last = held.get(&t.string).copied();
                    if let (true, Some(l)) = (t.tied, last) {
                        t.fret = l.3;
                    }
                    let mut x = std::mem::replace(&mut t.note, Note::new(Pitch::new(0, 0, 4)));
                    let place = |fret: i32, spelled: Option<Pitch>| {
                        let m = open.get(t.string as usize).copied().unwrap_or(40) + fret;
                        spelled.filter(|p| p.midi() == m).unwrap_or(Pitch::from_midi(m.clamp(0, 127), key))
                    };
                    if drums {
                        let (p, h) = drum_from_midi(t.drum.unwrap_or(t.fret.clamp(0, 127) as u8));
                        x = Note { head: h, paren: x.paren, ..Note::new(p) };
                    } else {
                        x.pitch = place(t.fret, t.spelled);
                        x.string = Some(t.string);
                        if t.dead {
                            x.head = crate::model::Head::Cross;
                        }
                    }
                    if let Some(mut g) = t.lead.take() {
                        for q in &mut g.notes {
                            if drums {
                                let (p, h) = drum_from_midi(q.pitch.midi().clamp(0, 127) as u8);
                                (q.pitch, q.head) = (p, h);
                            } else {
                                // The reader left the fret in place of the pitch.
                                q.pitch = place(q.pitch.midi(), None);
                                q.string = Some(t.string);
                            }
                        }
                        match ev.grace.first_mut() {
                            Some(first) => first.notes.append(&mut g.notes),
                            None => ev.grace.push(g),
                        }
                    }
                    if t.tied {
                        ties.push((t.string, last));
                    }
                    ev.notes.push(x);
                }
                if beat.grace {
                    leads.push(Grace { notes: ev.notes, dur: ev.dur, slash: !beat.on_beat });
                    continue;
                }
                // Two notes can't have the same place on a drum staff.
                ev.notes.sort_by_key(|n| (n.pitch.midi(), n.string));
                ev.notes.dedup_by(|a, b| a.pitch == b.pitch && a.head == b.head && (drums || a.string == b.string));
                if !ev.notes.is_empty() {
                    ev.grace.splice(0..0, leads.drain(..));
                } else {
                    leads.clear();
                }
                for (string, last) in ties {
                    // Only the note right before can be held into this one.
                    if let Some(l) = last.filter(|l| before == Some((l.0, l.1))) {
                        let e: &mut Event = if l.0 == b { &mut out[l.1].0 } else { &mut done[l.0][l.1].0 };
                        e.notes.iter_mut().filter(|x| x.string == Some(string) || drums).for_each(|x| x.tie = true);
                    }
                }
                let here = (b, out.len());
                for (k, t) in beat.notes.iter().enumerate() {
                    held.insert(t.string, (b, out.len(), k, t.fret));
                }
                if v == 0 && !ev.notes.is_empty() && !beat.notes.iter().all(|t| t.tied) {
                    for (i, (from, list)) in verses.iter_mut().enumerate() {
                        if b >= *from {
                            if let Some(l) = list.pop().filter(|l| !l.text.is_empty()) {
                                ev.lyrics.push(Lyric { verse: i as u8, ..l });
                            }
                        }
                    }
                }
                for (i, l) in beat.lyrics.iter().enumerate().filter(|l| !l.1.trim().is_empty()) {
                    let l = l.trim();
                    ev.lyrics.push(Lyric { text: l.trim_end_matches('-').into(), hyphen: l.ends_with('-'), verse: i as u8, look: Default::default() });
                }
                before = Some(here);
                let ratio = beat.tup;
                side.insert(ev.id, beat);
                out.push((ev, ratio));
            }
            done.push(out);
        }
        // Into the score, and then the signs that need to know where each beat stands.
        type At<T> = Vec<((usize, Tick), Option<T>, bool)>;
        let mut barres: At<(u8, bool)> = vec![];
        let (mut mutes, mut rings, mut pins, mut octs): (At<()>, At<()>, At<i8>, At<i8>) = (vec![], vec![], vec![], vec![]);
        for (b, evs) in done.into_iter().enumerate() {
            let something = evs.iter().any(|e| !e.0.notes.is_empty());
            let marks = |k: &Beat| !k.text.is_empty() || k.chord.is_some();
            if !something && !evs.iter().any(|e| side.get(&e.0.id).is_some_and(marks)) {
                continue;
            }
            let (evs, over) = fit(evs, s.bar_len(b), s.time_at(b));
            cut += over as usize;
            let mut t: Tick = 0;
            let mut extra = vec![];
            for e in &evs {
                if let Some(k) = side.get(&e.id) {
                    let (at, rest) = ((b, t), e.is_rest());
                    let has = |x: bool| x.then_some(());
                    mutes.push((at, has(k.notes.iter().any(|n| n.mute)), rest));
                    rings.push((at, has(k.notes.iter().any(|n| n.ring)), rest));
                    barres.push((at, k.barre, rest));
                    pins.push((at, Some(k.hairpin).filter(|h| *h != 0), rest));
                    octs.push((at, Some(k.octave).filter(|h| *h != 0), rest));
                    if let Some((name, frets)) = &k.chord {
                        if !name.is_empty() {
                            extra.push(mark(t, MarkKind::Chord(name.clone())));
                        }
                        let shape = format!("{name}{frets:?}");
                        if frets.iter().any(|f| *f >= 0) && !drums && !shapes.contains(&shape) {
                            shapes.push(shape);
                            extra.push(mark(t, MarkKind::Frets(frets.clone())));
                        }
                    }
                    if !k.text.trim().is_empty() {
                        extra.push(mark(t, MarkKind::Text(k.text.trim().into(), TextStyle::Technique)));
                    }
                    if varied && v == 0 && !rest && !k.dynamic.is_empty() && k.dynamic != loud {
                        loud = k.dynamic;
                        extra.push(mark(t, MarkKind::Dynamic(loud.into())));
                    }
                }
                t += e.ticks();
            }
            let c = s.cell_mut(staff, b);
            c.marks.extend(extra);
            if something {
                c.voices[v] = evs;
            }
        }
        let mut span = |kind: SpanKind, a: (usize, Tick), b: (usize, Tick)| spans.push(Span { id: new_id(), kind, staff: sid, b0: a.0, t0: a.1, b1: b.0, t1: b.1, voice: v as u8, text: String::new(), side: 0, dx: 0.0, dy: 0.0, bend: Bend::default() });
        lines(&mutes, |_, a, b| span(SpanKind::PalmMute, a, b));
        lines(&rings, |_, a, b| span(SpanKind::LetRing, a, b));
        let last = spans.len();
        let mut span = |kind: SpanKind, a: (usize, Tick), b: (usize, Tick)| spans.push(Span { id: new_id(), kind, staff: sid, b0: a.0, t0: a.1, b1: b.0, t1: b.1, voice: v as u8, text: String::new(), side: 0, dx: 0.0, dy: 0.0, bend: Bend::default() });
        let mut names = vec![];
        lines(&barres, |(fret, half), a, b| {
            names.push(format!("{}C{}", if half { "½" } else { "" }, crate::tunings::roman(fret)));
            span(SpanKind::Barre, a, b);
        });
        spans[last..].iter_mut().zip(names).for_each(|(x, n)| x.text = n);
        let mut span = |kind: SpanKind, a: (usize, Tick), b: (usize, Tick)| spans.push(Span { id: new_id(), kind, staff: sid, b0: a.0, t0: a.1, b1: b.0, t1: b.1, voice: v as u8, text: String::new(), side: 0, dx: 0.0, dy: 0.0, bend: Bend::default() });
        lines(&pins, |h, a, b| span(if h > 0 { SpanKind::Cresc } else { SpanKind::Dim }, a, b));
        lines(&octs, |h, a, b| {
            span(
                match h {
                    1 => SpanKind::Oct8va,
                    -1 => SpanKind::Oct8vb,
                    2 => SpanKind::Oct15ma,
                    _ => SpanKind::Oct15mb,
                },
                a,
                b,
            )
        });
    }
    // Only a second voice sounds in this bar: it stands alone.
    for b in 0..n {
        let c = &s.staves[staff].cells[b];
        if c.voices[0].is_empty() && c.voices.iter().any(|v| !v.is_empty()) {
            let c = s.cell_mut(staff, b);
            let k = c.voices.iter().position(|v| !v.is_empty()).unwrap();
            c.voices.swap(0, k);
        }
    }
    s.spans.extend(spans);
    s.fix_ties(staff);
    cut
}
/// "Hel-lo wor-ld" as syllables. `+` joins words on one note, brackets hold remarks.
fn syllables(t: &str) -> Vec<Lyric> {
    let mut out = vec![];
    let mut now = String::new();
    let mut remark = 0;
    let mut push = |now: &mut String, hyphen: bool| {
        out.push(Lyric { text: std::mem::take(now).replace('+', " "), hyphen, verse: 0, look: Default::default() });
    };
    for c in t.replace("\r\n", "\n").chars() {
        match c {
            '[' => remark += 1,
            ']' => remark -= 1,
            _ if remark > 0 => {}
            ' ' | '\n' | '\r' | '\t' => push(&mut now, false),
            '-' => push(&mut now, true),
            c => now.push(c),
        }
    }
    push(&mut now, false);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::check_sums;
    use crate::engrave::{layout, View};

    /// Where two scores hold other notes.
    fn differences(a: &Score, b: &Score) -> Vec<String> {
        if (a.bars.len(), a.staves.len()) != (b.bars.len(), b.staves.len()) {
            return vec![format!("{} bars and {} staves became {} and {}", a.bars.len(), a.staves.len(), b.bars.len(), b.staves.len())];
        }
        let mut out = vec![];
        // Names of events are new each time, and small fractions are rounded.
        let show = |e: &Event| {
            let mut e = e.clone();
            e.id = 0;
            if let Some(t) = &mut e.tup {
                t.id = 0;
            }
            for c in e.notes.iter_mut().map(|n| &mut n.bend).chain([&mut e.play.whammy]) {
                c.0.iter_mut().for_each(|p| *p = ((p.0 * 100.0).round() / 100.0, (p.1 * 100.0).round() / 100.0));
            }
            serde_json::to_string(&e).unwrap()
        };
        for x in 0..a.staves.len() {
            if (&a.staves[x].tuning, a.staves[x].capo) != (&b.staves[x].tuning, b.staves[x].capo) {
                out.push(format!("staff {x}: tuning"));
            }
            for n in 0..a.bars.len() {
                for v in 0..4 {
                    let (p, q) = (&a.cell(x, n).voices[v], &b.cell(x, n).voices[v]);
                    if p.len() != q.len() {
                        out.push(format!("staff {x} bar {} voice {v}: {} beats became {}", n + 1, p.len(), q.len()));
                    } else if let Some((e, f)) = p.iter().zip(q.iter()).find(|(e, f)| show(e) != show(f)) {
                        out.push(format!("staff {x} bar {} voice {v}: {} became {}", n + 1, show(e), show(f)));
                    }
                }
            }
        }
        out
    }

    /// A score of my own with every technique, written and read again.
    #[test]
    fn everything_comes_back() {
        let mut s = blank("Study", "Someone", &["guitar", "bass-guitar", "drum-kit", "piano"], 3, TimeSig::new(3, 4), -1, 96.0);
        // Players stand in score order, whatever order they were asked for.
        let tab = s.staves.iter().position(|x| x.tuning.len() == 6).unwrap();
        let guitar = s.source(tab);
        let drums = s.staves.iter().position(|x| x.kind == StaffKind::Percussion).unwrap();
        s.retune(tab, &[64, 59, 55, 50, 45, 38], &[], 2, false);
        let quarter = || Dur::new(2, 0);
        let tone = |m: i32, string: u8, f: &dyn Fn(&mut Note)| {
            let mut n = Note { string: Some(string), ..Note::new(Pitch::from_midi(m, -1)) };
            f(&mut n);
            n
        };
        let harm = |kind, node| move |n: &mut Note| n.harm = Harm { kind, node };
        let up = Curve::up(2.0);
        let dive = Curve(vec![(0.0, 0.0), (0.5, -4.0), (1.0, 0.0)]);
        let bars: [Vec<Event>; 3] = [
            vec![
                Event { play: Play { strike: Strike::Tap, whammy: dive, ..Default::default() }, ..Event::new(quarter(), vec![tone(57, 3, &|n| (n.bend, n.vib, n.lh, n.circled) = (up.clone(), 2, Some(3), true))]) },
                Event { grace: vec![Grace { notes: vec![tone(66, 0, &|n| n.hopo = true)], dur: Dur::new(3, 0), slash: false }], ..Event::new(quarter(), vec![tone(68, 0, &|n| (n.slide, n.rh) = (Slide::Legato, Some(2)))]) },
                Event { art: art::STACCATO | art::ACCENT, play: Play { brush: 1, fade: 1, wah: 1, ..Default::default() }, ..Event::new(quarter(), vec![tone(61, 1, &|n| (n.slide_in, n.slide_out) = (1, -1)), tone(66, 0, &|n| n.head = crate::model::Head::Cross)]) },
            ],
            vec![
                Event::new(quarter(), vec![tone(64, 3, &harm(HarmKind::Natural, 12.0))]),
                Event::new(quarter(), vec![tone(55, 3, &harm(HarmKind::Artificial, 12.0))]),
                Event { trem: 3, play: Play { strike: Strike::Pop, rasg: true, scrape: 1, ..Default::default() }, ..Event::new(quarter(), vec![tone(62, 1, &|n| (n.paren, n.tie) = (true, true))]) },
            ],
            vec![Event::new(Dur::new(1, 1), vec![tone(62, 1, &|n| n.hopo = true)])],
        ];
        for (b, evs) in bars.into_iter().enumerate() {
            s.cell_mut(guitar, b).voices[0] = evs;
        }
        s.cell_mut(drums, 0).voices[0] = vec![Event::new(Dur::new(1, 1), vec![{
            let (p, h) = drum_from_midi(42);
            Note { head: h, ..Note::new(p) }
        }])];
        check_sums(&s).unwrap();
        let (again, notes) = import(&export(&s).0).unwrap();
        check_sums(&again).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        let d = differences(&s, &again);
        assert!(d.is_empty(), "{}", d.join("\n"));
        assert_eq!((again.meta.title.as_str(), again.meta.composer.as_str(), again.time_at(0), again.key_at(0)), ("Study", "Someone", TimeSig::new(3, 4), -1));
    }
    #[test]
    fn broken_files_are_refused() {
        let good = export(&blank("t", "", &["guitar"], 2, TimeSig::new(4, 4), 0, 100.0)).0;
        for n in [0, 1, 10, good.len() / 2, good.len() - 5] {
            assert!(import(&good[..n]).is_err());
        }
        let mut old = vec![30u8];
        old.extend(b"FICHIER GUITAR PRO v5.10");
        for n in [0usize, 5, 40, 400, 4000] {
            let mut x = old.clone();
            x.extend(std::iter::repeat_n(0xff, n));
            assert!(import(&x).is_err());
        }
    }

    /// `VILLAWOLF_GP_TESTS=folder` reads everything in a folder and says how it went.
    #[test]
    fn a_folder_of_real_files() {
        let Some(dir) = std::env::var_os("VILLAWOLF_GP_TESTS") else { return };
        let mut files: Vec<std::path::PathBuf> = vec![];
        for d in [std::path::PathBuf::from(&dir), std::path::PathBuf::from(&dir).join("RIFFS")] {
            files.extend(std::fs::read_dir(d).unwrap().flatten().map(|e| e.path()));
        }
        files.retain(|p| p.extension().is_some_and(|e| e.to_string_lossy().starts_with('g')));
        files.sort();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let bad = std::sync::Mutex::new(vec![]);
        std::thread::scope(|x| {
            for _ in 0..4 {
                x.spawn(|| loop {
                    let Some(p) = files.get(next.fetch_add(1, std::sync::atomic::Ordering::SeqCst)) else { return };
                    let name = p.file_name().unwrap().to_string_lossy().to_string();
                    let r = std::panic::catch_unwind(|| {
                        let (s, l) = import(&std::fs::read(p).unwrap())?;
                        check_sums(&s)?;
                        layout(&s, &View::full(&s));
                        let (again, _) = import(&export(&s).0).map_err(|e| format!("written and read again: {e}"))?;
                        check_sums(&again)?;
                        let d = differences(&s, &again);
                        if !d.is_empty() {
                            println!("{name}: AGAIN {} differences: {}", d.len(), d[..d.len().min(4)].join("\n   "));
                        }
                        Ok::<_, String>(format!("{} bars, {} staves, {} notes, {} spans; {l:?}", s.bars.len(), s.staves.len(), s.note_count(), s.spans.len()))
                    });
                    match r {
                        Ok(Ok(t)) => println!("{name}: {t}"),
                        Ok(Err(e)) => bad.lock().unwrap().push(format!("{name}: {e}")),
                        Err(_) => bad.lock().unwrap().push(format!("{name}: CRASH")),
                    }
                });
            }
        });
        let bad = bad.into_inner().unwrap();
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}
