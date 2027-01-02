//! Saving, autosave and recovery, and every export that isn't MusicXML.
//! The project format is plain JSON; FORMAT.md documents it.

use crate::draw::*;
use crate::edit::*;
use crate::engrave::{Layout, Page};
use crate::model::*;
use crate::perform::*;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const EXT: &str = "vwolf";

#[derive(Serialize, Deserialize)]
struct File<S> {
    format: String,
    version: u32,
    app: String,
    ticks_per_quarter: i64,
    score: S,
}

pub fn to_text(s: &Score) -> String {
    serde_json::to_string(&File { format: "villawolf-score".into(), version: 1, app: env!("CARGO_PKG_VERSION").into(), ticks_per_quarter: Q, score: s }).expect("a score is always serialisable")
}

pub fn from_text(t: &str) -> Result<Score, String> {
    #[derive(Deserialize)]
    struct Head {
        format: String,
        version: u32,
    }
    let head: Head = serde_json::from_str(t).map_err(|e| {
        if t.trim().is_empty() {
            "The file is empty. A backup may still be there: see File, then Backups.".to_string()
        } else {
            format!("This isn't a VillaWolf project, or it is damaged near line {}. A backup may still be there: see File, then Backups.", e.line())
        }
    })?;
    if head.format != "villawolf-score" {
        return Err("This is a different kind of file. VillaWolf projects end in .vwolf; use Import for MusicXML and MIDI.".into());
    }
    if head.version > 1 {
        return Err("This project was saved by a newer VillaWolf. Update the app to open it; nothing was changed.".into());
    }
    let f: File<Score> = serde_json::from_str(t).map_err(|e| format!("The project is damaged ({e}). A backup may still be there: see File, then Backups."))?;
    let s = f.score;
    if s.bars.is_empty() || s.players.is_empty() || s.staves.is_empty() {
        return Err("The project has no bars or no players in it.".into());
    }
    if s.staves.iter().any(|x| s.player(x.player).is_none()) || s.spans.iter().any(|x| x.b0 >= s.bars.len() || x.b1 >= s.bars.len()) {
        return Err("The project refers to staves or bars that aren't there. Try a backup from File, then Backups.".into());
    }
    check_sums(&s).map_err(|e| format!("The project doesn't add up: {e}. Try a backup from File, then Backups."))?;
    reserve_ids(max_id(&s));
    Ok(s)
}
fn max_id(s: &Score) -> Id {
    let mut m = 0;
    let mut see = |i: Id| m = m.max(i);
    s.players.iter().for_each(|p| see(p.id));
    s.parts.iter().for_each(|p| see(p.id));
    s.spans.iter().for_each(|p| see(p.id));
    s.bars.iter().flat_map(|b| b.tempos.iter()).for_each(|t| see(t.id));
    for st in &s.staves {
        see(st.id);
        for c in &st.cells {
            c.marks.iter().for_each(|x| see(x.id));
            for e in c.voices.iter().flatten() {
                see(e.id);
                if let Some(t) = e.tup {
                    see(t.id);
                }
            }
        }
    }
    m
}

/// Write next to the target first and then swap, so a crash can't leave half a file.
pub fn write_safely(path: &Path, data: &[u8]) -> Result<(), String> {
    let say = |e: std::io::Error| {
        let why = match e.kind() {
            std::io::ErrorKind::PermissionDenied => "you don't have permission to write there. Try another folder".to_string(),
            std::io::ErrorKind::NotFound => "that folder doesn't exist any more".to_string(),
            _ => e.to_string(),
        };
        format!("Couldn't save {}: {why}. Your score is still open and unchanged.", path.display())
    };
    let tmp = path.with_extension("part");
    let mut f = fs::File::create(&tmp).map_err(say)?;
    f.write_all(data).and_then(|_| f.sync_all()).map_err(say)?;
    drop(f);
    fs::rename(&tmp, path).map_err(say)
}

pub fn load(path: &Path) -> Result<Score, String> {
    let t = fs::read_to_string(path).map_err(|e| format!("Couldn't open {}: {e}.", path.display()))?;
    from_text(&t)
}

pub fn data_dir() -> PathBuf {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    // Tests and checks point this somewhere harmless.
    let d = var("VILLAWOLF_DATA").unwrap_or_else(|| {
        if cfg!(windows) {
            var("APPDATA").unwrap_or_else(|| ".".into()).join("VillaWolf")
        } else {
            var("XDG_DATA_HOME").or_else(|| var("HOME").map(|h| h.join(".local/share"))).unwrap_or_else(|| ".".into()).join("villawolf")
        }
    });
    let _ = fs::create_dir_all(&d);
    d
}
pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
/// "2026-12-23 14:05", in UTC.
pub fn date(secs: u64) -> String {
    let days = (secs / 86400) as i64;
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!("{y}-{m:02}-{d:02} {:02}:{:02}", secs / 3600 % 24, secs / 60 % 60)
}

fn stem(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { '_' }).take(60).collect();
    if s.trim().is_empty() { "Untitled".into() } else { s.trim().into() }
}
/// Keep the last 15 saved states of every project.
pub fn backup(name: &str, s: &Score) {
    let dir = data_dir().join("backups");
    let _ = fs::create_dir_all(&dir);
    let base = stem(name);
    let _ = write_safely(&dir.join(format!("{base}~{}.{EXT}", now())), to_text(s).as_bytes());
    let old: Vec<_> = backups().into_iter().filter(|b| b.name == base).skip(15).collect();
    for b in old {
        let _ = fs::remove_file(b.path);
    }
}
pub struct Backup {
    pub name: String,
    pub when: u64,
    pub path: PathBuf,
}
/// Newest first.
pub fn backups() -> Vec<Backup> {
    let mut v: Vec<Backup> = fs::read_dir(data_dir().join("backups"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let (name, when) = path.file_stem()?.to_str()?.rsplit_once('~')?;
            Some(Backup { name: name.into(), when: when.parse().ok()?, path: path.clone() })
        })
        .collect();
    v.sort_by_key(|b| std::cmp::Reverse(b.when));
    v
}

/// One running window. It holds a lock, so a later start can tell a crash from a neighbour.
pub struct Session {
    id: String,
    lock: Option<fs::File>,
}
impl Session {
    pub fn start() -> Session {
        let dir = data_dir().join("autosave");
        let _ = fs::create_dir_all(&dir);
        // The count tells apart sessions begun by one program within a second.
        static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let id = format!("{}-{}-{}", now(), std::process::id(), COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
        let lock = fs::File::create(dir.join(format!("{id}.lock"))).ok();
        if let Some(f) = &lock {
            let _ = f.try_lock();
        }
        Session { id, lock }
    }
    fn file(&self, id: &str) -> PathBuf {
        data_dir().join("autosave").join(format!("{id}.{EXT}"))
    }
    /// Write a recovery copy; the title travels in the score itself.
    pub fn autosave(&self, text: &str) -> Result<(), String> {
        write_safely(&self.file(&self.id), text.as_bytes())
    }
    /// Everything is saved: no recovery copy needed.
    pub fn clear(&self) {
        let _ = fs::remove_file(self.file(&self.id));
    }
    /// Recovery copies left by sessions that ended without saying goodbye.
    pub fn orphans(&self) -> Vec<PathBuf> {
        let dir = data_dir().join("autosave");
        let mut out = vec![];
        for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let p = e.path();
            let Some(id) = p.file_stem().and_then(|x| x.to_str()).map(String::from) else { continue };
            if id == self.id || p.extension().map_or(true, |x| x != EXT) {
                continue;
            }
            let lock = dir.join(format!("{id}.lock"));
            let alive = fs::File::open(&lock).map_or(false, |f| f.try_lock().is_err());
            if !alive {
                out.push(p);
            }
        }
        out
    }
    pub fn forget(p: &Path) {
        let _ = fs::remove_file(p);
        let _ = fs::remove_file(p.with_extension("lock"));
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.lock = None;
        let _ = fs::remove_file(data_dir().join("autosave").join(format!("{}.lock", self.id)));
    }
}

// ---------------------------------------------------------------- pictures

pub fn png(pg: &Page, dpi: f32) -> Result<Vec<u8>, String> {
    let s = dpi / 25.4;
    let (w, h) = ((pg.w * s).round() as u32, (pg.h * s).round() as u32);
    if w as u64 * h as u64 > 250_000_000 {
        return Err("That picture would be enormous. Choose a lower resolution.".into());
    }
    let p = Paint { ink: [0; 3], paper: Some([255; 3]), mark: &|_| None };
    raster(&pg.items, s, 0.0, 0.0, w, h, &p).encode_png().map_err(|e| e.to_string())
}

fn hex(i: Ink) -> String {
    match i {
        Ink::Ink => "#000000".into(),
        Ink::Paper => "#ffffff".into(),
        Ink::Rgb(c) => format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]),
    }
}
pub fn svg(pg: &Page) -> String {
    let mut o = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{0}mm\" height=\"{1}mm\" viewBox=\"0 0 {0} {1}\">\n<rect width=\"100%\" height=\"100%\" fill=\"#ffffff\"/>\n", pg.w, pg.h);
    let r = |v: f32| (v * 1000.0).round() / 1000.0;
    for it in &pg.items {
        o.push_str(&format!("<path fill=\"{}\"{} d=\"", hex(it.ink), if it.shape.even() { " fill-rule=\"evenodd\"" } else { "" }));
        for c in it.shape.outline() {
            match c {
                Cmd::M(x, y) => o.push_str(&format!("M{} {}", r(x), r(y))),
                Cmd::L(x, y) => o.push_str(&format!("L{} {}", r(x), r(y))),
                Cmd::Q(a, b, x, y) => o.push_str(&format!("Q{} {} {} {}", r(a), r(b), r(x), r(y))),
                Cmd::C(a, b, c, d, x, y) => o.push_str(&format!("C{} {} {} {} {} {}", r(a), r(b), r(c), r(d), r(x), r(y))),
                Cmd::Z => o.push('Z'),
            }
        }
        o.push_str("\"/>\n");
    }
    o + "</svg>\n"
}

/// Vector PDF at exact page size. Letters are outlines, so it prints the same everywhere.
pub fn pdf(l: &Layout, title: &str, author: &str) -> Vec<u8> {
    use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, TextStr};
    let mm = 72.0 / 25.4;
    let mut pdf = Pdf::new();
    let (cat, tree, info) = (Ref::new(1), Ref::new(2), Ref::new(3));
    pdf.catalog(cat).pages(tree);
    let ids: Vec<Ref> = (0..l.pages.len()).map(|i| Ref::new(10 + i as i32 * 2)).collect();
    pdf.pages(tree).kids(ids.iter().copied()).count(ids.len() as i32);
    let mut inf = pdf.document_info(info);
    inf.title(TextStr(title)).author(TextStr(author)).creator(TextStr("VillaWolf"));
    inf.finish();
    for (pg, id) in l.pages.iter().zip(&ids) {
        let body = Ref::new(id.get() + 1);
        let mut p = pdf.page(*id);
        p.media_box(Rect::new(0.0, 0.0, pg.w * mm, pg.h * mm)).parent(tree).contents(body);
        p.resources().finish();
        p.finish();
        let mut c = Content::new();
        c.transform([mm, 0.0, 0.0, -mm, 0.0, pg.h * mm]);
        let mut ink = Ink::Ink;
        for it in &pg.items {
            if it.ink != ink {
                ink = it.ink;
                let rgb = match ink {
                    Ink::Ink => [0u8; 3],
                    Ink::Paper => [255; 3],
                    Ink::Rgb(c) => c,
                };
                if rgb == [0; 3] {
                    c.set_fill_gray(0.0);
                } else {
                    c.set_fill_rgb(rgb[0] as f32 / 255.0, rgb[1] as f32 / 255.0, rgb[2] as f32 / 255.0);
                }
            }
            let mut at = (0.0f32, 0.0f32);
            let path = it.shape.outline();
            if path.is_empty() {
                continue;
            }
            for k in path {
                match k {
                    Cmd::M(x, y) => {
                        c.move_to(x, y);
                        at = (x, y);
                    }
                    Cmd::L(x, y) => {
                        c.line_to(x, y);
                        at = (x, y);
                    }
                    Cmd::Q(a, b, x, y) => {
                        // PDF only knows cubics.
                        c.cubic_to(at.0 + (a - at.0) * 2.0 / 3.0, at.1 + (b - at.1) * 2.0 / 3.0, x + (a - x) * 2.0 / 3.0, y + (b - y) * 2.0 / 3.0, x, y);
                        at = (x, y);
                    }
                    Cmd::C(a, b, d, e, x, y) => {
                        c.cubic_to(a, b, d, e, x, y);
                        at = (x, y);
                    }
                    Cmd::Z => {
                        c.close_path();
                    }
                }
            }
            if it.shape.even() {
                c.fill_even_odd();
            } else {
                c.fill_nonzero();
            }
        }
        let raw = c.finish();
        let raw: &[u8] = raw.as_ref();
        pdf.stream(body, &miniz_oxide::deflate::compress_to_vec_zlib(raw, 6)).filter(Filter::FlateDecode);
    }
    let _ = Name(b"");
    pdf.finish()
}

// ---------------------------------------------------------------- MIDI

const PPQ: i64 = 480;
fn midi_channels(s: &Score) -> Vec<u8> {
    let mut next = 0u8;
    s.players
        .iter()
        .map(|p| {
            if p.instr.program >= 128 {
                return 9;
            }
            let c = next;
            next = (next + 1) % 16;
            if next == 9 {
                next = 10;
            }
            c
        })
        .collect()
}
pub fn midi(s: &Score) -> Vec<u8> {
    use midly::{num::*, *};
    let p = perform(s);
    let f = |t: Tick| t * PPQ / Q;
    let chans = midi_channels(s);
    let mut head: Vec<(i64, TrackEventKind)> = vec![(0, TrackEventKind::Meta(MetaMessage::TrackName(s.meta.title.as_bytes())))];
    for (t, bpm) in &p.tempo {
        head.push((f(*t), TrackEventKind::Meta(MetaMessage::Tempo(u24::new((60_000_000.0 / bpm) as u32)))));
    }
    let (mut ts, mut key) = (None, None);
    for x in &p.passes {
        let t = s.time_at(x.bar);
        if ts != Some(t) {
            ts = Some(t);
            head.push((f(x.tick), TrackEventKind::Meta(MetaMessage::TimeSignature(t.num, t.den.trailing_zeros() as u8, 24, 8))));
        }
        let k = s.key_at(x.bar);
        if key != Some(k) {
            key = Some(k);
            head.push((f(x.tick), TrackEventKind::Meta(MetaMessage::KeySignature(k, false))));
        }
    }
    fn track<'a>(mut v: Vec<(i64, TrackEventKind<'a>)>) -> Vec<TrackEvent<'a>> {
        // Offs before ons at the same moment.
        v.sort_by_key(|e| (e.0, !matches!(e.1, TrackEventKind::Meta(_)) as u8, matches!(e.1, TrackEventKind::Midi { message: MidiMessage::NoteOn { .. }, .. }) as u8));
        let mut last = 0;
        let mut out: Vec<TrackEvent> = v
            .into_iter()
            .map(|(t, kind)| {
                let d = (t - last).max(0);
                last = last.max(t);
                TrackEvent { delta: u28::new(d as u32), kind }
            })
            .collect();
        out.push(TrackEvent { delta: u28::new(0), kind: TrackEventKind::Meta(MetaMessage::EndOfTrack) });
        out
    }
    let mut tracks = vec![track(head)];
    // Microtones need the pitch wheel, which moves a whole channel, so notes that are off by
    // different amounts at once go to channels nobody else uses.
    let mut free: Vec<u8> = (0..16).rev().filter(|c| *c != 9 && !chans.contains(c)).collect();
    for (i, pl) in s.players.iter().enumerate() {
        let mut v = vec![(0, TrackEventKind::Meta(MetaMessage::TrackName(pl.instr.name.as_bytes())))];
        let cc = |ch: u8, c: u8, x: f32| TrackEventKind::Midi { channel: u4::new(ch), message: MidiMessage::Controller { controller: u7::new(c), value: u7::new((x * 127.0).clamp(0.0, 127.0) as u8) } };
        let begin = |v: &mut Vec<(i64, TrackEventKind)>, ch: u8| {
            v.push((0, cc(ch, 7, pl.volume * 0.8)));
            v.push((0, cc(ch, 10, (pl.pan + 1.0) / 2.0)));
        };
        begin(&mut v, chans[i]);
        // Channel, sound, where the wheel stands, and when its last note ends.
        let mut lanes: Vec<(u8, Option<u8>, f32, i64)> = vec![(chans[i], None, 0.0, 0)];
        for h in p.hits.iter().filter(|h| h.player == i && h.tone != crate::strings::Tone::Knock) {
            let key = u7::new(h.key.min(127));
            let (a, b) = (f(h.tick), f(h.tick + h.ticks).max(f(h.tick) + 1));
            let k = lanes.iter().position(|l| l.2 == h.fine).or_else(|| lanes.iter().position(|l| l.3 <= a)).unwrap_or_else(|| {
                free.pop().map_or(0, |c| {
                    begin(&mut v, c);
                    lanes.push((c, None, 0.0, 0));
                    lanes.len() - 1
                })
            });
            let l = &mut lanes[k];
            let ch = u4::new(l.0);
            if l.1 != Some(h.program) && h.program < 128 {
                l.1 = Some(h.program);
                v.push((a, TrackEventKind::Midi { channel: ch, message: MidiMessage::ProgramChange { program: u7::new(h.program) } }));
            }
            if l.2 != h.fine {
                l.2 = h.fine;
                // The wheel reaches a whole tone either way unless a player says otherwise.
                v.push((a, TrackEventKind::Midi { channel: ch, message: MidiMessage::PitchBend { bend: PitchBend::from_f32(h.fine / 2.0) } }));
            }
            l.3 = l.3.max(b);
            v.push((a, TrackEventKind::Midi { channel: ch, message: MidiMessage::NoteOn { key, vel: u7::new((h.vel * 127.0).clamp(1.0, 127.0) as u8) } }));
            v.push((b, TrackEventKind::Midi { channel: ch, message: MidiMessage::NoteOff { key, vel: u7::new(0) } }));
        }
        tracks.push(track(v));
    }
    let smf = Smf { header: Header::new(Format::Parallel, Timing::Metrical(u15::new(PPQ as u16))), tracks };
    let mut out = vec![];
    smf.write_std(&mut out).expect("writing to memory");
    out
}

/// Read a MIDI file. Performances carry no spelling or note values, so they are fitted to a
/// grid of sixteenths and eighth triplets.
pub fn midi_import(data: &[u8], name: &str) -> Result<(Score, Vec<String>), String> {
    use midly::*;
    let smf = Smf::parse(data).map_err(|e| format!("This MIDI file can't be read: {e}."))?;
    let Timing::Metrical(ppq) = smf.header.timing else {
        return Err("This MIDI file counts in film frames instead of beats, so there are no bars to rebuild.".into());
    };
    let ppq = ppq.as_int() as i64;
    let f = |t: i64| t * Q / ppq;
    struct Tr {
        name: String,
        program: u8,
        drums: bool,
        notes: Vec<(i64, i64, u8)>,
    }
    let mut trs: Vec<Tr> = vec![];
    let mut times: Vec<(i64, TimeSig)> = vec![];
    let mut keys: Vec<(i64, i8)> = vec![];
    let mut tempi: Vec<(i64, f32)> = vec![];
    let mut end = 0;
    for tr in &smf.tracks {
        let mut t = 0;
        let mut label = String::new();
        let mut by: std::collections::BTreeMap<u8, Tr> = Default::default();
        let mut on: std::collections::HashMap<(u8, u8), i64> = Default::default();
        for e in tr {
            t += e.delta.as_int() as i64;
            match e.kind {
                TrackEventKind::Meta(MetaMessage::TrackName(n)) => label = String::from_utf8_lossy(n).trim().to_string(),
                TrackEventKind::Meta(MetaMessage::Tempo(u)) => tempi.push((f(t), (60_000_000.0 / u.as_int() as f32).round())),
                TrackEventKind::Meta(MetaMessage::TimeSignature(n, d, ..)) if n > 0 && d <= 5 => times.push((f(t), TimeSig::new(n, 1 << d))),
                TrackEventKind::Meta(MetaMessage::KeySignature(k, _)) => keys.push((f(t), k.clamp(-7, 7))),
                TrackEventKind::Midi { channel, message } => {
                    let ch = channel.as_int();
                    let tr = by.entry(ch).or_insert_with(|| Tr { name: String::new(), program: 0, drums: ch == 9, notes: vec![] });
                    match message {
                        MidiMessage::ProgramChange { program } if tr.notes.is_empty() => tr.program = program.as_int(),
                        MidiMessage::NoteOn { key, vel } if vel > 0 => {
                            on.insert((ch, key.as_int()), t);
                        }
                        MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                            if let Some(a) = on.remove(&(ch, key.as_int())) {
                                tr.notes.push((f(a), f(t), key.as_int()));
                                end = end.max(f(t));
                            }
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        for (_, mut x) in by {
            if !x.notes.is_empty() {
                x.name = label.clone();
                trs.push(x);
            }
        }
    }
    if trs.is_empty() {
        return Err("There are no notes in this MIDI file.".into());
    }
    times.sort_by_key(|x| x.0);
    let first = times.first().map_or(TimeSig::new(4, 4), |t| t.1);
    let key = keys.first().map_or(0, |k| k.1);
    let bpm = tempi.first().map_or(120.0, |t| t.1);
    let mut s = blank(name, "", &[], 1, first, key, bpm);
    while s.bar_start(s.bars.len() - 1) + s.bar_len(s.bars.len() - 1) < end {
        let at = s.bars.len();
        s.insert_bars(at, 1);
        let start = s.bar_start(at);
        if let Some(t) = times.iter().find(|t| t.0 == start) {
            s.bar_mut(at).time = Some(t.1);
        }
        if let Some(k) = keys.iter().find(|k| k.0 == start) {
            s.bar_mut(at).key = Some(k.1);
        }
    }
    for (t, b) in tempi.iter().skip(1).take(200) {
        if let Some((bar, tick)) = s.locate(*t) {
            let have = s.bars[..=bar].iter().flat_map(|x| x.tempos.iter()).last().map(|x| x.bpm);
            if have != Some(*b) {
                s.bar_mut(bar).tempos.push(Tempo { id: new_id(), tick, text: String::new(), bpm: *b, beat: Dur::new(2, 0), show_bpm: true, capsule: false, dx: 0.0, dy: 0.0, look: Default::default() });
            }
        }
    }
    let mut notes_lost = 0;
    let grid = Q / 4;
    let third = Q / 3;
    for tr in &trs {
        let piano = tr.program < 8 && !tr.drums;
        let def = if tr.drums {
            def("drum-kit")
        } else if piano {
            def("piano")
        } else {
            CATALOG.iter().filter(|d| d.program < 128 && (d.clefs.len() == 1 || d.clefs[1] == Clef::Tab) && d.clefs[0] != Clef::Tab).min_by_key(|d| ((d.program as i32 - tr.program as i32).abs(), d.trans != (0, 0)))
        }
        .unwrap();
        let pid = s.add_player(def);
        let pl = s.players.iter_mut().find(|p| p.id == pid).unwrap();
        if !tr.drums {
            pl.instr.program = tr.program;
        }
        if !tr.name.is_empty() {
            pl.instr.name = tr.name.clone();
            pl.instr.abbr = tr.name.chars().take(5).collect();
            if let Some(p) = s.parts.iter_mut().find(|p| p.players == [pid]) {
                p.name = tr.name.clone();
            }
        }
        let staves: Vec<usize> = s.staves_of(&[pid]).into_iter().filter(|&i| s.staves[i].mirror.is_none()).collect();
        for (hand, &si) in staves.iter().enumerate() {
            let mine: Vec<_> = tr.notes.iter().filter(|n| staves.len() == 1 || (n.2 >= 60) == (hand == 0)).collect();
            let mut on: std::collections::BTreeMap<i64, (i64, Vec<u8>)> = Default::default();
            for n in mine {
                // Snap to whichever grid is nearer inside the beat.
                let snap = |t: i64, g: i64| (t + g / 2) / g * g;
                let (a, b) = (snap(n.0, grid), snap(n.0, third));
                let at = if (n.0 - b).abs() * 3 < (n.0 - a).abs() { b } else { a };
                let g = if at % grid == 0 { grid } else { third };
                let e = on.entry(at).or_insert((0, vec![]));
                e.0 = e.0.max(snap(n.1 - n.0, g).max(g));
                if e.1.contains(&n.2) { notes_lost += 1 } else { e.1.push(n.2) }
            }
            let starts: Vec<i64> = on.keys().copied().collect();
            let mut covered = -1i64;
            for (i, (at, (len, keys))) in on.iter().enumerate() {
                if *at < covered {
                    continue;
                }
                let next = starts.get(i + 1).copied().unwrap_or(i64::MAX);
                let Some((bar, tick)) = s.locate(*at) else { continue };
                let k = s.key_at(bar);
                let mut notes: Vec<Note> = keys
                    .iter()
                    .map(|&m| {
                        if tr.drums {
                            let (p, h) = drum_from_midi(m);
                            Note { head: h, ..Note::new(p) }
                        } else {
                            Note::new(Pitch::from_midi(m as i32, k))
                        }
                    })
                    .collect();
                notes.sort_by_key(|n| n.pitch.midi());
                notes.dedup_by_key(|n| (n.pitch, n.head));
                let beat = at / Q * Q;
                let thirds = [beat + third, beat + 2 * third].iter().any(|t| on.contains_key(t));
                if thirds {
                    // A whole beat of triplets at once.
                    let bt = tick - (at - beat);
                    if let Ok(t) = s.put_tuplet(si, bar, bt, 0, 3, 2, 3) {
                        for j in 0..3 {
                            if let Some((_, ks)) = on.get(&(beat + j * third)) {
                                let notes = ks.iter().map(|&m| if tr.drums { let (p, h) = drum_from_midi(m); Note { head: h, ..Note::new(p) } } else { Note::new(Pitch::from_midi(m as i32, k)) }).collect();
                                s.put(si, bar, bt + j * third, 0, Event { tup: Some(t), ..Event::new(Dur::new(3, 0), notes) });
                            }
                        }
                    }
                    covered = beat + Q;
                    continue;
                }
                let mut left = (*len).min(next - at).max(grid);
                // Fill small gaps, so detached playing doesn't turn into a thicket of rests.
                if next < i64::MAX && next - at - left <= grid && next - at <= 2 * Q {
                    left = next - at;
                }
                let ds = decompose(0, left, TimeSig::new(4, 4), true);
                let (mut b, mut t) = (bar, tick);
                let n = ds.len();
                for (q, d) in ds.into_iter().enumerate() {
                    let ns = notes.iter().map(|x| Note { tie: q + 1 < n, ..x.clone() }).collect();
                    let r = s.put(si, b, t, 0, Event::new(d, ns));
                    (b, t) = r.0;
                    if b >= s.bars.len() {
                        break;
                    }
                }
            }
            s.fix_ties(si);
        }
    }
    s.setup.staff_mm = staff_size_for(s.staves.len());
    let mut notes = vec!["MIDI files hold a performance, not notation. Rhythms were fitted to sixteenths and eighth-note triplets, and overlapping parts were gathered into chords.".to_string(), "Slurs, dynamics, articulations and lyrics aren't stored in MIDI, so there are none.".into()];
    if notes_lost > 0 {
        notes.push(format!("{notes_lost} repeated notes were too close together to write separately."));
    }
    check_sums(&s).map_err(|e| format!("The MIDI file couldn't be turned into complete bars ({e})."))?;
    Ok((s, notes))
}

/// What can be lost on the way out, for the export report.
pub fn midi_limits() -> Vec<String> {
    vec!["MIDI keeps the performance: notes, tempo, loudness and instruments. Page layout, slurs, text and lyrics stay behind, so keep the VillaWolf project too.".into(), "Repeats are written out in full.".into(), "Bends, slides, vibrato and the whammy bar are left out; the notes they start from are kept.".into(), "Microtones move the pitch wheel, up to a whole tone. A program that gives the wheel another job plays the nearest key instead. VillaWolf reads MIDI files in half steps.".into()]
}
