//! The binary files: .gtp (version 1), .gp3, .gp4 and .gp5.

use super::*;

struct In<'a> {
    d: &'a [u8],
    p: usize,
    /// 103, 104, 300, 400, 406, 500, 510 …
    v: u32,
    /// The words fields count in more than one byte's worth: codepage 1252.
    notes: Vec<String>,
}
type R<T> = Result<T, String>;
impl In<'_> {
    fn take(&mut self, n: usize) -> R<&[u8]> {
        let s = self.d.get(self.p..self.p.saturating_add(n)).ok_or("The file ends too early.")?;
        self.p += n;
        Ok(s)
    }
    fn skip(&mut self, n: usize) -> R<()> {
        self.take(n).map(|_| ())
    }
    fn u8(&mut self) -> R<u8> {
        Ok(self.take(1)?[0])
    }
    fn i8(&mut self) -> R<i8> {
        Ok(self.u8()? as i8)
    }
    fn int(&mut self) -> R<i32> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn f64(&mut self) -> R<f64> {
        Ok(f64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    /// A length byte and then room for `room` letters.
    fn fixed(&mut self, room: usize) -> R<String> {
        let n = self.u8()? as usize;
        let b = self.take(room)?;
        Ok(latin(&b[..n.min(b.len())]))
    }
    /// The whole size, the length, the letters.
    fn text(&mut self) -> R<String> {
        let size = self.int()?;
        if !(1..100_000).contains(&size) {
            return if size == 0 { Ok(String::new()) } else { Err("The file is damaged: a text has no sensible length.".into()) };
        }
        self.fixed(size as usize - 1)
    }
    /// The same with a small size, as version 1 has it.
    fn small(&mut self) -> R<String> {
        let size = self.u8()? as usize;
        self.fixed(size.saturating_sub(1))
    }
    fn long(&mut self) -> R<String> {
        let n = self.int()?;
        if !(0..1_000_000).contains(&n) {
            return Err("The file is damaged: a text has no sensible length.".into());
        }
        Ok(latin(self.take(n as usize)?))
    }
    fn count(&mut self, most: i32, what: &str) -> R<usize> {
        let n = self.int()?;
        if (0..=most).contains(&n) {
            Ok(n as usize)
        } else {
            Err(format!("The file is damaged, or written by a version VillaWolf doesn't know: {n} {what}."))
        }
    }
}
/// Windows letters.
fn latin(b: &[u8]) -> String {
    const HIGH: [char; 32] = ['€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ'];
    b.iter().map(|&c| if (0x80..0xa0).contains(&c) { HIGH[c as usize - 0x80] } else { c as char }).collect::<String>().trim_end_matches('\0').to_string()
}

pub fn read(d: &[u8]) -> Result<Song, String> {
    let mut f = In { d, p: 0, v: 0, notes: vec![] };
    let name = f.fixed(30)?;
    let number: String = name.rsplit('v').next().unwrap_or("").chars().filter(|c| c.is_ascii_digit()).collect();
    if !name.starts_with("FICHIER GUITAR") {
        return Err("This isn't a Guitar Pro file.".into());
    }
    f.v = number.parse().unwrap_or(0);
    let r = match f.v {
        100..=199 => first(&mut f),
        300..=599 => song(&mut f),
        _ => return Err(format!("Guitar Pro files of this version ({name}) can't be read yet.")),
    };
    let mut s = r.map_err(|e| format!("{e} (at byte {} of {})", f.p, d.len()))?;
    s.notes.append(&mut f.notes);
    Ok(s)
}

fn song(f: &mut In) -> R<Song> {
    let mut s = Song { title: f.text()?, subtitle: f.text()?, artist: f.text()?, ..Default::default() };
    f.text()?; // album
    s.words = f.text()?;
    if f.v >= 500 {
        s.music = f.text()?;
    }
    s.copyright = f.text()?;
    f.text()?; // who wrote the tablature
    f.text()?; // instructions
    for _ in 0..f.count(10_000, "lines of notice")? {
        f.text()?;
    }
    let mut swing = false;
    if f.v < 500 {
        swing = f.u8()? != 0;
    }
    if f.v >= 400 {
        let track = f.int()?;
        let mut lines = vec![];
        for _ in 0..5 {
            let bar = f.int()?;
            let t = f.long()?;
            if !t.trim().is_empty() {
                lines.push(((bar - 1).max(0) as usize, t));
            }
        }
        if track > 0 && !lines.is_empty() {
            s.lyrics = Some((track as usize - 1, lines));
        }
    }
    let mut mood = String::new();
    if f.v >= 500 {
        if f.v > 500 {
            f.skip(19)?;
        }
        f.skip(30)?; // page size and what stands on it
        for _ in 0..10 {
            f.text()?;
        }
        mood = f.text()?;
    }
    let bpm = f.int()?;
    if f.v > 500 {
        f.skip(1)?;
    }
    let key = f.i8()?;
    f.skip(if f.v >= 400 { 4 } else { 3 })?;
    let mut channels = vec![];
    for _ in 0..64 {
        let program = f.int()?;
        let b = f.take(8)?;
        channels.push((program.clamp(0, 127) as u8, b[0] as f32, b[1] as f32));
    }
    let mut jumps = vec![];
    if f.v >= 500 {
        const J: [Option<Jump>; 19] = [
            Some(Jump::Coda), None, Some(Jump::Segno), None, Some(Jump::Fine), Some(Jump::DaCapo), Some(Jump::DaCapoCoda), None, Some(Jump::DaCapoFine), Some(Jump::DalSegno), Some(Jump::DalSegnoCoda), None, Some(Jump::DalSegnoFine), None, None, None, None, Some(Jump::ToCoda), None,
        ];
        for j in J {
            let b = f.take(2)?;
            let bar = i16::from_le_bytes([b[0], b[1]]);
            if let (Some(j), 1..) = (j, bar) {
                jumps.push((bar as usize - 1, j));
            }
        }
        f.skip(4)?;
    }
    let nb = f.count(20_000, "bars")?;
    let nt = f.count(200, "tracks")?;
    s.tempos.push(Speed { bar: 0, at: 0.0, bpm: bpm as f32, beat: Dur::new(2, 0), text: mood });
    let mut was = super::Head { time: (4, 4), key, ..Default::default() };
    for i in 0..nb {
        let h = bar(f, i, &was, swing)?;
        was = h.clone();
        s.bars.push(h);
    }
    for (b, j) in jumps {
        if let Some(h) = s.bars.get_mut(b) {
            h.jumps.push(j);
        }
    }
    for i in 0..nt {
        let t = track(f, i, &channels)?;
        s.tracks.push(t);
    }
    if f.v >= 500 {
        f.skip(if f.v == 500 { 2 } else { 1 })?;
    }
    for b in 0..nb {
        for t in 0..nt {
            let voices = if f.v >= 500 { 2 } else { 1 };
            let mut out = vec![];
            for _ in 0..voices {
                let n = f.count(2000, "beats in a bar")?;
                let mut beats = vec![];
                let mut at: f64 = 0.0;
                for _ in 0..n {
                    let (beat, tempo) = read_beat(f, &s.tracks[t])?;
                    if let Some(v) = tempo {
                        let len = 4.0 * s.bars[b].time.0 as f64 / s.bars[b].time.1.max(1) as f64;
                        let place = (at / len).clamp(0.0, 1.0);
                        if v > 0 && s.tempos.last().map(|t| (t.bar, t.bpm)) != Some((b, v as f32)) && s.tempos.last().map(|t| t.bpm) != Some(v as f32) {
                            s.tempos.push(Speed { bar: b, at: place, bpm: v as f32, beat: Dur::new(2, 0), text: String::new() });
                        }
                    }
                    at += beat.ev.dur.ticks() as f64 / Q as f64 * beat.tup.1 as f64 / beat.tup.0 as f64;
                    beats.push(beat);
                }
                out.push(beats);
            }
            if f.v >= 500 && f.p < f.d.len() {
                f.skip(1)?;
            }
            let st = &mut s.tracks[t].staves;
            if st.is_empty() {
                st.push(vec![]);
            }
            st[0].push(out);
        }
    }
    Ok(s)
}

fn bar(f: &mut In, i: usize, was: &super::Head, swing: bool) -> R<super::Head> {
    if f.v >= 500 && i > 0 {
        f.skip(1)?;
    }
    let mut h = super::Head { time: was.time, key: was.key, swing, ..Default::default() };
    let k = f.u8()?;
    if k & 1 != 0 {
        h.time.0 = f.u8()?;
    }
    if k & 2 != 0 {
        h.time.1 = f.u8()?;
    }
    h.start = k & 4 != 0;
    if k & 8 != 0 {
        // Up to version 4 the first time through isn't counted.
        h.end = f.u8()?.saturating_add((f.v < 500) as u8).max(2);
    }
    if k & 0x10 != 0 && f.v < 500 {
        h.endings = 1 << (f.u8()?.clamp(1, 32) - 1);
    }
    if k & 0x20 != 0 {
        h.section = f.text()?;
        f.skip(4)?;
    }
    if k & 0x40 != 0 {
        h.key = f.i8()?;
        f.skip(1)?;
    }
    h.double = k & 0x80 != 0;
    if f.v >= 500 {
        if k & 3 != 0 {
            f.skip(4)?;
        }
        h.endings = f.u8()? as u32;
        h.swing = f.u8()? != 0;
    }
    Ok(h)
}

fn track(f: &mut In, i: usize, channels: &[(u8, f32, f32)]) -> R<Track> {
    if f.v >= 500 && (i == 0 || f.v == 500) {
        f.skip(1)?;
    }
    let k = f.u8()?;
    let name = f.fixed(40)?;
    let strings = f.count(7, "strings")?;
    let mut tuning = vec![];
    for j in 0..7 {
        let t = f.int()?;
        if j < strings {
            tuning.push(t.clamp(0, 127) as u8);
        }
    }
    let port = f.int()?;
    let channel = f.int()?;
    f.skip(8)?; // second channel, frets
    let capo = f.int()?;
    f.skip(4)?;
    if f.v >= 500 {
        f.skip(if f.v == 500 { 44 } else { 49 })?;
        if f.v > 500 {
            f.text()?;
            f.text()?;
        }
    }
    let c = channels.get(((port - 1) * 16 + channel - 1).max(0) as usize).copied().unwrap_or((25, 13.0, 8.0));
    let drums = k & 1 != 0 || channel == 10;
    Ok(Track { name, program: c.0, drums, tuning: if drums { vec![] } else { tuning }, capo: capo.clamp(0, 24) as u8, volume: c.1 / 13.0, pan: (c.2 - 8.0) / 8.0, ..Default::default() })
}

fn length(b: i8) -> Dur {
    Dur::new((b + 2).clamp(0, 7), 0)
}
fn ratio(n: i32) -> (u16, u16) {
    match n {
        3 => (3, 2),
        5..=7 => (n as u16, 4),
        9..=13 => (n as u16, 8),
        _ => (1, 1),
    }
}

/// A beat, and the new tempo if it sets one.
fn read_beat(f: &mut In, t: &Track) -> R<(Beat, Option<i32>)> {
    let k = f.u8()?;
    if k & 0x40 != 0 {
        f.skip(1)?; // empty or a rest
    }
    let mut b = Beat::new(length(f.i8()?));
    b.ev.dur.dots = k & 1;
    if k & 0x20 != 0 {
        b.tup = ratio(f.int()?);
    }
    if k & 2 != 0 {
        b.chord = chord(f, t)?;
    }
    if k & 4 != 0 {
        b.text = f.text()?;
    }
    let mut vibrato = 0;
    let mut harm = Harm::default();
    if k & 8 != 0 {
        let k1 = f.u8()?;
        let k2 = if f.v >= 400 { f.u8()? } else { 0 };
        vibrato = if k1 & 2 != 0 { 2 } else { k1 & 1 };
        b.ev.play.fade = (k1 & 0x10 != 0) as i8;
        if k1 & 0x20 != 0 {
            let what = f.u8()?;
            b.ev.play.strike = match what {
                1 => Strike::Tap,
                2 => Strike::Slap,
                3 => Strike::Pop,
                _ => Strike::No,
            };
            if f.v < 400 {
                let v = f.int()?;
                if what == 0 {
                    // One number: how far down the bar goes and comes back.
                    b.ev.play.whammy = Curve(vec![(0.0, 0.0), (0.5, -v.abs() as f32 / 50.0), (1.0, 0.0)]).tidy();
                }
            }
        }
        if k2 & 4 != 0 {
            b.ev.play.whammy = curve(f)?;
        }
        if k1 & 0x40 != 0 {
            let (x, y) = (f.u8()?, f.u8()?);
            // The arrow points from the string struck first.
            let (down, up) = if f.v < 500 { (x, y) } else { (y, x) };
            b.ev.play.brush = if up > 0 { -1 } else { (down > 0) as i8 };
        }
        if f.v < 400 {
            let n = |kind| Harm { kind, node: 12.0 };
            harm = if k1 & 4 != 0 { n(HarmKind::Natural) } else if k1 & 8 != 0 { n(HarmKind::Artificial) } else { harm };
        }
        b.ev.play.rasg = k2 & 1 != 0;
        if k2 & 2 != 0 {
            b.ev.art |= match f.u8()? {
                1 => art::UPBOW,
                2 => art::DOWNBOW,
                _ => 0,
            };
        }
    }
    let tempo = if k & 0x10 != 0 { mix(f)? } else { None };
    let strings = f.u8()?;
    for j in 0..7u8 {
        if strings & (0x40 >> j) != 0 {
            let mut n = note(f, j, t, &mut b)?;
            n.note.vib = n.note.vib.max(vibrato);
            if harm.kind != HarmKind::No {
                n.note.harm = harm;
                if harm.kind == HarmKind::Natural {
                    n.note.harm.node = n.fret as f32;
                }
            }
            b.notes.push(n);
        }
    }
    if f.v >= 500 {
        let (x, y) = (f.u8()?, f.u8()?);
        b.octave = if x & 0x10 != 0 { 1 } else if x & 0x20 != 0 { -1 } else if x & 0x40 != 0 { 2 } else if y & 1 != 0 { -2 } else { 0 };
        if y & 8 != 0 {
            f.skip(1)?;
        }
    }
    Ok((b, tempo))
}

fn chord(f: &mut In, t: &Track) -> R<Option<(String, Vec<i8>)>> {
    let shape = |f: &mut In, n: usize| -> R<Vec<i8>> {
        let mut v = vec![];
        for _ in 0..n {
            v.push(f.int()?.clamp(-1, 36) as i8);
        }
        v.truncate(t.tuning.len());
        v.reverse();
        Ok(v)
    };
    let new = if f.v < 500 { f.u8()? & 1 != 0 } else { true };
    let (name, frets);
    if !new {
        name = f.text()?;
        frets = if f.int()? != 0 { shape(f, 6)? } else { vec![] };
    } else if f.v < 400 {
        f.skip(25)?;
        name = f.fixed(34)?;
        f.int()?;
        frets = shape(f, 6)?;
        f.skip(36)?;
    } else {
        f.skip(if f.v >= 500 { 17 } else { 16 })?;
        name = f.fixed(21)?;
        f.skip(4)?;
        f.int()?;
        frets = shape(f, 7)?;
        f.skip(32)?;
    }
    Ok((!name.trim().is_empty() || frets.iter().any(|x| *x >= 0)).then_some((name.trim().into(), frets)))
}

/// A bend or the whammy bar. A whole step is 100.
fn curve(f: &mut In) -> R<Curve> {
    f.skip(5)?;
    let mut v = vec![];
    for _ in 0..f.count(1000, "points in a bend")? {
        let (at, by) = (f.int()?, f.int()?);
        f.skip(1)?;
        v.push((at as f32 / 60.0, by as f32 / 50.0));
    }
    Ok(Curve(v).tidy())
}

/// Changes at the mixer. Only the tempo matters here.
fn mix(f: &mut In) -> R<Option<i32>> {
    f.skip(1)?;
    if f.v >= 500 {
        f.skip(16)?;
    }
    let mut changed = 0;
    for _ in 0..6 {
        changed += (f.i8()? >= 0) as usize;
    }
    if f.v >= 500 {
        f.text()?;
    }
    let tempo = f.int()?;
    f.skip(changed)?;
    if tempo >= 0 {
        f.skip(if f.v > 500 { 2 } else { 1 })?;
    }
    if f.v >= 400 {
        f.skip(1)?;
    }
    if f.v >= 500 {
        f.skip(1)?;
        if f.v > 500 {
            f.text()?;
            f.text()?;
        }
    }
    Ok((tempo >= 0).then_some(tempo))
}

fn note(f: &mut In, string: u8, t: &Track, b: &mut Beat) -> R<Tone> {
    let k = f.u8()?;
    let mut n = Tone::new(string, 0);
    if k & 0x20 != 0 {
        match f.u8()? {
            2 => n.tied = true,
            3 => n.dead = true,
            _ => {}
        }
    }
    if k & 1 != 0 && f.v < 500 {
        f.skip(2)?;
    }
    if k & 0x10 != 0 {
        b.dynamic = DYNAMICS[(f.i8()? - 1).clamp(0, 7) as usize];
    } else {
        b.dynamic = "f";
    }
    if k & 0x20 != 0 {
        n.fret = f.i8()?.max(0) as i32;
    }
    if k & 0x80 != 0 {
        let (l, r) = (f.i8()?, f.i8()?);
        n.note.lh = match l {
            0 => Some(5),
            1..=4 => Some(l as u8),
            _ => None,
        };
        n.note.rh = (0..=4).contains(&r).then_some(r as u8);
    }
    if f.v >= 500 {
        if k & 1 != 0 {
            f.skip(8)?;
        }
        f.skip(1)?;
    }
    n.note.paren = k & 4 != 0;
    b.ev.art |= if k & 0x40 != 0 { art::ACCENT } else { 0 } | if k & 2 != 0 && f.v >= 400 { art::MARCATO } else { 0 };
    if k & 8 == 0 {
        return Ok(n);
    }
    let k1 = f.u8()?;
    let k2 = if f.v >= 400 { f.u8()? } else { 0 };
    if k1 & 1 != 0 {
        n.note.bend = curve(f)?;
    }
    if k1 & 0x10 != 0 {
        let fret = f.u8()?;
        f.skip(1)?;
        let to = f.u8()?;
        let len = f.u8()?;
        let how = if f.v >= 500 { f.u8()? } else { 0 };
        let mut g = Note::new(Pitch::from_midi(fret.min(100) as i32, 0));
        match to {
            1 => g.slide = Slide::Legato,
            2 => g.bend = Curve::up(2.0),
            3 => g.hopo = true,
            _ => {}
        }
        if how & 1 != 0 {
            g.head = crate::model::Head::Cross;
        }
        let dur = Dur::new(if len <= 1 { 5 } else if len == 2 { 4 } else { 3 }, 0);
        n.lead = Some(Grace { notes: vec![g], dur, slash: how & 2 == 0 });
    }
    n.ring = k1 & 8 != 0;
    n.note.hopo = k1 & 2 != 0;
    if f.v < 400 {
        if k1 & 4 != 0 {
            n.note.slide = Slide::Shift;
        }
        return Ok(n);
    }
    b.ev.art |= if k2 & 1 != 0 { art::STACCATO } else { 0 };
    n.mute = k2 & 2 != 0;
    if k2 & 4 != 0 {
        b.ev.trem = f.u8()?.clamp(1, 3);
    }
    if k2 & 8 != 0 {
        let s = f.i8()?;
        let bits = if f.v >= 500 { s as u8 } else { match s { 1 => 1, 2 => 2, 3 => 4, 4 => 8, -1 => 16, -2 => 32, _ => 0 } };
        slides(&mut n.note, bits as u32);
    }
    if k2 & 0x10 != 0 {
        let h = f.i8()?;
        let fret = n.fret as f32;
        n.note.harm = match h {
            1 => Harm { kind: HarmKind::Natural, node: fret },
            2 if f.v >= 500 => {
                let (step, alter, octave) = (f.i8()? as i32, f.i8()? as i32, f.u8()? as i32);
                // The file names the tone that is heard; find the place to touch.
                let open = t.tuning.get(string as usize).copied().unwrap_or(64) as i32 + t.capo as i32;
                let over = (step + alter - (open + n.fret)).rem_euclid(12) + 12 * octave.clamp(1, 3);
                Harm { kind: HarmKind::Artificial, node: NODES.iter().find(|x| x.1 == over).map_or(12.0, |x| x.0) }
            }
            3 if f.v >= 500 => {
                let at = f.u8()? as f32;
                Harm { kind: HarmKind::Tapped, node: if at > fret { at - fret } else { 12.0 } }
            }
            3 => Harm { kind: HarmKind::Tapped, node: 12.0 },
            4 => Harm { kind: HarmKind::Pinch, node: 12.0 },
            5 => Harm { kind: HarmKind::Semi, node: 12.0 },
            15 => Harm { kind: HarmKind::Artificial, node: 5.0 },
            17 => Harm { kind: HarmKind::Artificial, node: 7.0 },
            22 => Harm { kind: HarmKind::Artificial, node: 12.0 },
            _ => Harm::default(),
        };
    }
    if k2 & 0x20 != 0 {
        f.skip(2)?;
        b.ev.art |= art::TRILL;
    }
    n.note.vib = (k2 & 0x40 != 0) as u8;
    Ok(n)
}
/// Bits: 1 shift, 2 legato, 4 out down, 8 out up, 16 in from below, 32 in from above.
pub(super) fn slides(n: &mut Note, k: u32) {
    n.slide = if k & 1 != 0 { Slide::Shift } else if k & 2 != 0 { Slide::Legato } else { Slide::No };
    n.slide_out = if k & 4 != 0 { -1 } else { (k & 8 != 0) as i8 };
    n.slide_in = if k & 16 != 0 { 1 } else { -((k & 32 != 0) as i8) };
}

/// Version 1: eight tracks at most, and every length also in clock ticks, 480 to the quarter.
fn first(f: &mut In) -> R<Song> {
    let mut s = Song { title: f.small()?, artist: f.small()?, ..Default::default() };
    let remark = f.small()?;
    if !remark.trim().is_empty() {
        s.notes.push(format!("The file says: {}", remark.trim()));
    }
    let bpm = f.int()?;
    let swing = f.int()? == 1;
    let nt = if f.v > 102 { 8 } else { 1 };
    let key = if f.v > 102 { f.int()?.clamp(-7, 7) as i8 } else { 0 };
    let mut tunings = vec![];
    for _ in 0..nt {
        let mut t = vec![];
        for _ in 0..if f.v > 101 { f.count(8, "strings")? } else { 6 } {
            t.push(f.int()?.clamp(0, 127) as u8);
        }
        tunings.push(t);
    }
    let nb = f.count(20_000, "bars")?;
    for t in tunings {
        let program = f.int()?;
        let (mut volume, mut pan, mut solo, mut name) = (127, 64, false, String::new());
        if f.v > 102 {
            f.skip(4)?;
            name = f.small()?;
            solo = f.u8()? & 1 != 0;
            volume = f.int()?;
            pan = f.int()?;
            f.skip(8)?;
            f.skip(4)?;
        }
        let drums = t.iter().all(|x| *x == 0);
        s.tracks.push(Track { name, program: program.clamp(0, 127) as u8, drums, tuning: if drums { vec![] } else { t }, capo: 0, volume: volume as f32 / 127.0, pan: (pan as f32 - 64.0) / 64.0, solo, staves: vec![vec![]], ..Default::default() });
    }
    if f.v > 102 {
        f.skip(10)?;
    }
    s.tempos.push(Speed { bar: 0, at: 0.0, bpm: bpm as f32, beat: Dur::new(2, 0), text: String::new() });
    let mut held: Vec<Vec<(u8, i32)>> = vec![vec![]; nt];
    for _ in 0..nb {
        let mut h = super::Head { time: (f.u8()?, f.u8()?), key, swing, ..Default::default() };
        let mut counts = vec![];
        f.skip(8)?;
        for _ in 0..nt {
            counts.push(f.count(2000, "beats in a bar")?);
            f.skip(8)?;
        }
        let k = f.u8()?;
        h.start = k & 1 != 0;
        if k & 2 != 0 {
            h.end = f.u8()?.saturating_add(1).max(2);
        }
        if k & 4 != 0 {
            h.endings = 1 << (f.u8()?.clamp(1, 32) - 1);
        }
        s.bars.push(h);
        for (t, n) in counts.into_iter().enumerate() {
            let mut beats = vec![];
            for _ in 0..n {
                let mut b = first_beat(f, &held[t])?;
                // Six strings are counted, whatever the instrument has.
                let off = 6u8.saturating_sub(s.tracks[t].tuning.len() as u8);
                if !s.tracks[t].drums && !b.notes.iter().any(|n| n.tied) {
                    b.notes.iter_mut().for_each(|n| n.string = n.string.saturating_sub(off));
                }
                let next: Vec<u8> = b.notes.iter().filter(|n| !n.tied).map(|n| n.string).collect();
                if let Some(was) = beats.last_mut() {
                    settle(was, &next);
                }
                held[t] = b.notes.iter().map(|n| (n.string, n.fret)).collect();
                beats.push(b);
            }
            if let Some(was) = beats.last_mut() {
                settle(was, &[]);
            }
            s.tracks[t].staves[0].push(vec![beats]);
        }

    }
    // Unused tracks are always there.
    s.tracks.retain(|t| t.staves[0].iter().flatten().flatten().any(|b| !b.notes.is_empty()));
    Ok(s)
}
/// A slide goes to the next note of its string, or away if there is none.
fn settle(b: &mut Beat, next: &[u8]) {
    for n in b.notes.iter_mut().filter(|n| n.note.slide != Slide::No) {
        if next.contains(&n.string) {
            n.note.slide_out = 0;
        } else {
            n.note.slide = Slide::No;
        }
    }
}
fn first_beat(f: &mut In, held: &[(u8, i32)]) -> R<Beat> {
    let ticks = f.int()?;
    let mut b = Beat::new(length(f.i8()?));
    let k = f.u8()?;
    if k & 0x20 != 0 {
        b.tup = (3, 2);
        f.skip(1)?;
    }
    b.ev.dur.dots = (k & 0x10 != 0) as u8;
    let is = b.ev.dur.ticks() * b.tup.1 as i64 / b.tup.0 as i64 * 480 / Q;
    if is != ticks as i64 {
        return Err(format!("A note is {ticks} ticks long, but its value says {is} (signs {k:02x})."));
    }
    let mut signs = 0;
    if k & 1 != 0 {
        let n = f.u8()? as usize;
        b.text = latin(f.take(n)?);
    }
    if k & 2 != 0 {
        b.chord = Some((f.small()?, vec![]));
    }
    if k & 4 != 0 {
        signs = f.u8()?;
    }
    if k & 8 != 0 {
        return Ok(b);
    }
    if k & 0x40 != 0 {
        // The beat before goes on sounding.
        b.notes = held.iter().map(|h| Tone { tied: true, ..Tone::new(h.0, h.1) }).collect();
        return Ok(b);
    }
    let (strings, effects) = (f.u8()?, f.u8()?);
    for j in 0..8u8 {
        let bit = 0x80u8 >> j;
        if strings & bit == 0 {
            continue;
        }
        // The lowest bit is the sixth string.
        let mut n = Tone::new(5u8.wrapping_sub(7 - j), f.u8()? as i32);
        if effects & bit != 0 {
            let x = f.u8()?;
            let v = if matches!(x, 5 | 6) { f.f64()? } else { 0.0 };
            match x {
                1 | 2 => n.note.hopo = true,
                // Up or down; whether there is a note to go to shows later.
                3 | 4 => (n.note.slide, n.note.slide_out) = (Slide::Shift, if x == 3 { 1 } else { -1 }),
                5 => n.note.bend = Curve::up(v as f32 * 2.0),
                6 => n.note.bend = Curve(vec![(0.0, 0.0), (0.3, v as f32 * 2.0), (0.6, v as f32 * 2.0), (1.0, 0.0)]),
                _ => {}
            }
        }
        n.string = n.string.min(7);
        n.note.vib = if signs & 2 != 0 { 2 } else { signs & 1 };
        if signs & 12 != 0 {
            n.note.harm = if signs & 4 != 0 { Harm { kind: HarmKind::Natural, node: n.fret as f32 } } else { Harm { kind: HarmKind::Artificial, node: 12.0 } };
        }
        b.notes.push(n);
    }
    Ok(b)
}
