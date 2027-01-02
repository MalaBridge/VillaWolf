//! Reads the score the way a player would: follows repeats and jumps, shapes dynamics and
//! tempo, realises ornaments. The result feeds the speakers, the MIDI file and the cursor.

use crate::lobo::read::{self, Ext, Family, Inst, Manner, Mute, Place, Say, State, Way};
use crate::micro::{Feel, Micro};
use crate::model::*;
use crate::strings::{tone_of, Join, Tone, Touch};
use std::collections::HashMap;

#[derive(Clone, Debug, Default)]
pub struct Hit {
    /// Seconds from the start at 100 % tempo.
    pub at: f64,
    pub dur: f64,
    /// The same in unrolled ticks, for MIDI files.
    pub tick: Tick,
    pub ticks: Tick,
    pub key: u8,
    /// 0–1
    pub vel: f32,
    pub player: usize,
    pub program: u8,
    /// Pitch over time: (part of the length, half steps away from `key`). Empty stays on the key.
    pub curve: Vec<(f32, f32)>,
    /// Half steps the whole note is off `key`: microtones. Already part of `curve`.
    pub fine: f32,
    pub tone: Tone,
    /// The string it is played on, counted from 1; 0 where that doesn't matter.
    pub lane: u8,
    pub join: Join,
    /// Volume swell: 1 in, -1 out, 2 in and out.
    pub fade: i8,
    /// Everything else Lobo Sounds wants to know. Only filled in by `perform_as(.., true)`.
    pub manner: Manner,
}
/// How much softer a note in brackets is on drums and fretted instruments.
pub const GHOST: f32 = 0.5;
/// One bar as it is played; a repeated bar appears several times.
#[derive(Clone, Debug)]
pub struct Pass {
    pub bar: usize,
    pub tick: Tick,
    pub len: Tick,
    pub at: f64,
    pub end: f64,
    /// Micro-rhythm: how the notes inside its beats are moved.
    pub feel: Option<Feel>,
    /// Seconds a stroke can come early.
    pub early: f64,
}
#[derive(Clone, Default, Debug)]
pub struct Performance {
    pub hits: Vec<Hit>,
    pub passes: Vec<Pass>,
    /// (unrolled tick, quarter notes per minute)
    pub tempo: Vec<(Tick, f64)>,
    /// Metronome clicks: time and whether it starts a bar.
    pub clicks: Vec<(f64, bool)>,
    pub len: f64,
    /// Who plays what, for Loba Cero. Only filled in by `perform_as(.., true)`.
    pub parts: Vec<crate::loba::Part>,
}

/// Order in which bars are played.
pub fn unroll(s: &Score) -> Vec<usize> {
    let n = s.bars.len();
    let voltas: Vec<(usize, usize, Vec<u32>)> = s
        .spans
        .iter()
        .filter(|x| x.kind == SpanKind::Volta)
        .map(|x| (x.b0, x.b1, x.text.split(|c: char| !c.is_ascii_digit()).filter_map(|t| t.parse().ok()).collect()))
        .collect();
    let has = |b: usize, j: Jump| s.bars[b].jumps.contains(&j);
    let find = |j: Jump| (0..n).find(|&b| has(b, j));
    let mut out = vec![];
    let mut b = 0;
    let mut start = 0;
    let mut pass = 1u32;
    let mut jumped = false;
    let (mut to_fine, mut to_coda) = (false, false);
    while b < n && out.len() < 20_000 {
        if s.bars[b].repeat_start && start != b {
            start = b;
            pass = 1;
        }
        // Skip endings that belong to another time through. After a jump, take the last one.
        if let Some(v) = voltas.iter().find(|v| v.0 == b) {
            let max = voltas.iter().flat_map(|v| v.2.iter()).copied().max().unwrap_or(1);
            let now = if jumped { max } else { pass };
            if !v.2.is_empty() && !v.2.contains(&now) {
                b = v.1 + 1;
                continue;
            }
        }
        out.push(b);
        if to_fine && has(b, Jump::Fine) {
            break;
        }
        if to_coda && has(b, Jump::ToCoda) {
            if let Some(c) = (b + 1..n).find(|&c| has(c, Jump::Coda)) {
                b = c;
                to_coda = false;
                continue;
            }
        }
        let bar = &s.bars[b];
        if bar.repeat_end > 0 && !jumped {
            if pass < bar.repeat_end as u32 {
                pass += 1;
                b = start;
                continue;
            }
            start = b + 1;
            pass = 1;
        }
        if !jumped {
            let j = bar.jumps.iter().find(|j| matches!(j, Jump::DaCapo | Jump::DaCapoFine | Jump::DaCapoCoda | Jump::DalSegno | Jump::DalSegnoFine | Jump::DalSegnoCoda));
            if let Some(j) = j {
                jumped = true;
                to_fine = matches!(j, Jump::DaCapoFine | Jump::DalSegnoFine | Jump::DaCapo | Jump::DalSegno);
                to_coda = matches!(j, Jump::DaCapoCoda | Jump::DalSegnoCoda);
                b = if matches!(j, Jump::DalSegno | Jump::DalSegnoFine | Jump::DalSegnoCoda) { find(Jump::Segno).unwrap_or(0) } else { 0 };
                continue;
            }
        }
        b += 1;
    }
    out
}

/// Loudness of a dynamic mark, 0–1.
pub fn dyn_level(t: &str) -> Option<f32> {
    Some(match t {
        "pppp" => 0.10,
        "ppp" => 0.17,
        "pp" => 0.27,
        "p" => 0.39,
        "mp" => 0.51,
        "mf" => 0.63,
        "f" => 0.76,
        "ff" => 0.88,
        "fff" => 0.95,
        "ffff" => 1.0,
        "fp" => 0.39,
        "sf" | "sfz" | "fz" | "sffz" | "rf" | "rfz" => 0.76,
        "n" => 0.02,
        _ => return None,
    })
}

/// Whether words ask for more (1) or less (-1) and more, and whether that begins or ends in silence.
fn louder(words: &str) -> Option<(f32, bool)> {
    let t = words.trim().to_lowercase();
    let has = |l: &[&str]| t.split(|c: char| !c.is_alphabetic()).any(|w| l.iter().any(|p| w.starts_with(p)));
    let nil = has(&["niente"]);
    if has(&["cresc", "rinforz", "louder"]) {
        Some((1.0, nil))
    } else if has(&["decresc", "dimin", "morendo", "perdendo", "smorz", "calando", "softer", "fade", "fading"]) || t.split(|c: char| !c.is_alphabetic()).any(|w| w == "dim") || nil && t.contains("al ") {
        Some((-1.0, nil || has(&["morendo", "perdendo"])))
    } else {
        None
    }
}
/// Loudness over time for one staff, by (bar, tick).
struct Shape {
    points: Vec<((usize, Tick), f32)>,
    ramps: Vec<((usize, Tick), (usize, Tick), f32, f32)>,
}
impl Shape {
    fn new(s: &Score, staff: usize) -> Shape {
        let mut points = vec![((0, 0), 0.6)];
        // A keyboard player's hands share their dynamics.
        let pid = s.staves[staff].player;
        let ids: Vec<usize> = (0..s.staves.len()).filter(|&i| s.staves[i].player == pid && s.staves[i].mirror.is_none() && s.staves[i].ossia.is_none()).collect();
        for &i in &ids {
            for (b, c) in s.staves[i].cells.iter().enumerate() {
                for m in &c.marks {
                    if let MarkKind::Dynamic(t) = &m.kind {
                        if let Some(v) = dyn_level(t) {
                            points.push(((b, m.tick), v));
                        }
                    }
                }
            }
        }
        points.sort_by_key(|p| p.0);
        // Hairpins, and words with or without a line: from where, until where, louder or softer, and
        // whether they come from nothing or go there.
        type Place = (usize, Tick);
        let mut list: Vec<(Place, Option<Place>, f32, bool, usize)> = vec![];
        for x in &s.spans {
            let Some(&on) = ids.iter().find(|&&i| s.staves[i].id == x.staff) else { continue };
            let (up, nil) = match x.kind {
                SpanKind::Cresc => (1.0, x.niente()),
                SpanKind::Dim => (-1.0, x.niente()),
                SpanKind::Words => match louder(&x.text) {
                    Some(w) => w,
                    None => continue,
                },
                _ => continue,
            };
            list.push(((x.b0, x.t0), Some((x.b1, x.t1)), up, nil, on));
        }
        for &i in &ids {
            for (b, c) in s.staves[i].cells.iter().enumerate() {
                for m in &c.marks {
                    if let MarkKind::Text(w, _) | MarkKind::Dynamic(w) = &m.kind {
                        // A word that stands where a hairpin begins says the same as the hairpin.
                        if let Some((up, nil)) = louder(w).filter(|_| !list.iter().any(|x| x.0 == (b, m.tick))) {
                            list.push(((b, m.tick), None, up, nil, i));
                        }
                    }
                }
            }
        }
        list.sort_by_key(|x| x.0);
        let mut shape = Shape { points, ramps: vec![] };
        for (k, &(a, z, up, nil, on)) in list.iter().enumerate() {
            let mark = |from: Place, to: usize| shape.points.iter().find(|p| p.0 > from && p.0 .0 <= to).copied();
            let other = list[k + 1..].iter().map(|x| x.0).find(|x| *x > a);
            // A bare word holds until the next dynamic or the next word, or else for two bars.
            let mut z = z.unwrap_or_else(|| {
                let end = mark(a, a.0 + 8).map(|p| p.0).into_iter().chain(other.filter(|x| x.0 <= a.0 + 8)).min();
                end.unwrap_or_else(|| { let b = (a.0 + 1).min(s.bars.len() - 1); (b, s.bar_len(b)) })
            });
            // It goes on from where the one before it arrived.
            let v0 = shape.level(s, a);
            let abs = |q: Place| s.bar_start(q.0) + q.1;
            if !shape.points.iter().any(|p| p.0 == z && z > a) {
                // The last note is part of it when it goes there to nothing, or when it is a long one.
                let ends = s.cell(on, z.0).voices.iter().filter_map(|v| v.iter().scan(0, |q, e| { let r = *q; *q += e.ticks(); Some((r, *q)) }).find(|q| q.0 == z.1).map(|q| q.1));
                if let Some(end) = ends.max().filter(|e| a == z || nil && up < 0.0 || (e - z.1) * 2 > abs(z) - abs(a)) {
                    z.1 = end;
                } else if a == z || nil && up < 0.0 {
                    z.1 += 1;
                }
            }
            // Aim for the next mark if there is one close by and nothing else comes first, else
            // about two steps, such as from mf to p, and more when it is long.
            let next = mark(a, z.0 + 1).filter(|p| other.is_none_or(|o| o < z || o >= p.0)).map(|p| p.1);
            let step = (0.27 + 0.04 * (z.0 - a.0).saturating_sub(1) as f32).min(0.42);
            let ramp = match (nil, up > 0.0) {
                (true, true) => (a, z, 0.0, next.unwrap_or(v0)),
                (true, false) => (a, z, v0, 0.0),
                _ => (a, z, v0, next.filter(|v| (v - v0) * up > 0.0).unwrap_or((v0 + step * up).clamp(0.1, 1.0))),
            };
            shape.ramps.push(ramp);
        }
        shape
    }
    /// Whether loudness changes gradually somewhere in a stretch.
    fn moves(&self, s: &Score, a: Tick, z: Tick) -> bool {
        self.ramps.iter().any(|r| s.bar_start(r.0 .0) + r.0 .1 < z && s.bar_start(r.1 .0) + r.1 .1 > a)
    }
    /// Whether this is in a hairpin that comes from nothing or goes there.
    fn silent(&self, s: &Score, at: Tick) -> bool {
        self.ramps.iter().any(|r| r.2.min(r.3) == 0.0 && s.bar_start(r.0 .0) + r.0 .1 <= at && at < s.bar_start(r.1 .0) + r.1 .1)
    }
    fn level(&self, s: &Score, p: (usize, Tick)) -> f32 {
        let mark = self.points.iter().rev().find(|x| x.0 <= p);
        let ramp = self.ramps.iter().rev().find(|r| r.0 <= p);
        match (mark, ramp) {
            (Some(m), Some(r)) if r.0 >= m.0 => {
                let abs = |q: (usize, Tick)| s.bar_start(q.0) + q.1;
                let (a, z, x) = (abs(r.0), abs(r.1), abs(p));
                // After silence the music comes back as it was.
                if r.3 == 0.0 && x >= z {
                    return r.2;
                }
                r.2 + (r.3 - r.2) * ((x - a) as f32 / (z - a).max(1) as f32).min(1.0)
            }
            (Some(m), _) => m.1,
            _ => 0.6,
        }
    }
}

pub fn perform(s: &Score) -> Performance {
    perform_as(s, false)
}
/// `full`: for an engine that can slide, swell and change its touch inside a note. Otherwise such
/// things are told with separate notes, which is all that MIDI sounds and MIDI files understand.
pub fn perform_as(s: &Score, full: bool) -> Performance {
    let sections = full && read::sections(s);
    let kit = s.players.iter().any(|p| p.instr.key == "drum-kit");
    let order = unroll(s);
    let starts: Vec<Tick> = {
        let mut t = 0;
        (0..s.bars.len()).map(|b| {
            t += s.bar_len(b);
            t - s.bar_len(b)
        }).collect()
    };
    let mut p = Performance::default();

    // Tempo: marks, gradual changes and fermatas, all by position in the written score.
    let mut bpm = s.bars.iter().flat_map(|b| b.tempos.iter()).next().map_or(120.0, |t| t.quarter_bpm());
    let grad: Vec<(Tick, Tick, f64)> = s
        .spans
        .iter()
        .filter(|x| matches!(x.kind, SpanKind::Rit | SpanKind::Accel))
        .map(|x| (starts[x.b0] + x.t0, starts[x.b1] + x.t1 + Q, if x.kind == SpanKind::Rit { 0.72 } else { 1.3 }))
        .collect();
    let mut holds: Vec<(Tick, Tick)> = vec![];
    for st in s.staves.iter().filter(|x| x.mirror.is_none() && x.ossia.is_none()) {
        for (b, c) in st.cells.iter().enumerate() {
            for v in &c.voices {
                let mut t = starts[b];
                for e in v {
                    if e.art & art::FERMATA != 0 {
                        holds.push((t, t + e.ticks()));
                    }
                    t += e.ticks();
                }
            }
        }
    }
    let micros: Vec<Micro> = s.bars.iter().scan(Micro::default(), |m, b| {
        if let Some(x) = &b.micro {
            *m = x.clone();
        }
        Some(m.clone())
    }).collect();
    let mut swing = false;
    let mut swung: Vec<bool> = vec![];
    let (mut tick, mut at) = (0i64, 0.0f64);
    // Seconds at a fine grid of each pass, so any note can look its time up.
    let mut grids: Vec<Vec<(Tick, f64)>> = vec![];
    for &b in &order {
        let bar = &s.bars[b];
        let len = s.bar_len(b);
        let ts = s.time_at(b);
        let mut cuts: Vec<Tick> = (0..=len / (Q / 4)).map(|i| i * Q / 4).collect();
        cuts.push(len);
        cuts.extend(bar.tempos.iter().map(|t| t.tick));
        cuts.extend(holds.iter().flat_map(|h| [h.0 - starts[b], h.1 - starts[b]]));
        cuts.retain(|t| *t >= 0 && *t <= len);
        cuts.sort();
        cuts.dedup();
        let at0 = at;
        let mut grid = vec![];
        for w in cuts.windows(2) {
            for t in bar.tempos.iter().filter(|t| t.tick == w[0]) {
                bpm = t.quarter_bpm().max(5.0);
                let low = t.text.to_lowercase();
                if let (true, Some(x)) = (t.capsule, crate::jazz::swings(&low)) {
                    swing = x;
                } else if low.contains("swing") {
                    swing = true;
                } else if low.contains("straight") {
                    swing = false;
                }
            }
            let abs = starts[b] + w[0];
            let mut now = bpm;
            // Wandering is for the ear only; tempo marks and MIDI files stay steady.
            let wander = if micros[b].split != 0 && micros[b].drift > 0.0 { micros[b].wander(grids.len() as f64 + w[0] as f64 / len.max(1) as f64) } else { 0.0 };
            if let Some(g) = grad.iter().find(|g| g.0 <= abs && abs < g.1) {
                now *= 1.0 + (g.2 - 1.0) * (abs - g.0) as f64 / (g.1 - g.0) as f64;
            }
            if holds.iter().any(|h| h.0 <= abs && abs < h.1) {
                now /= 1.8;
            }
            if p.tempo.last().map_or(true, |t| (t.1 - now).abs() > 0.01) {
                p.tempo.push((tick + w[0], now));
            }
            grid.push((w[0], at));
            at += (w[1] - w[0]) as f64 / Q as f64 * 60.0 / (now + wander).max(5.0);
        }
        grid.push((len, at));
        // Clicks on the beat.
        let look = |t: Tick| lookup(&grid, t);
        let mut c = 0;
        while c < len {
            p.clicks.push((look(c), c == 0 && bar.len.is_none()));
            c += ts.beat();
        }
        let feel = Feel::new(&micros[b], ts, len, b == 0 && bar.len.is_some());
        p.passes.push(Pass { bar: b, tick, len, at: at0, end: at, feel, early: if micros[b].split != 0 { micros[b].loose.clamp(0.0, 40.0) as f64 / 1000.0 } else { 0.0 } });
        // A micro-rhythm takes the place of the style's swing, also where it leaves the beats even.
        let swing = swing && micros[b].split == 0;
        swung.push(swing);
        grids.push(grid);
        tick += len;
    }
    p.len = at;

    for si in 0..s.staves.len() {
        let st = &s.staves[si];
        if st.mirror.is_some() || st.ossia.is_some() {
            continue;
        }
        let pi = s.players.iter().position(|x| x.id == st.player).unwrap();
        let shape = Shape::new(s, si);
        let pedals: Vec<(Tick, Tick)> = s.spans.iter().filter(|x| (x.kind == SpanKind::Pedal || x.kind == SpanKind::LetRing && s.tab_of(si).is_none()) && s.staff_ix(x.staff).map_or(false, |i| s.staves[i].player == st.player)).map(|x| (starts[x.b0] + x.t0, starts[x.b1] + x.t1 + Q / 2)).collect();
        let slurs: Vec<(Tick, Tick)> = s.spans.iter().filter(|x| x.kind == SpanKind::Slur && x.staff == st.id).map(|x| (starts[x.b0] + x.t0, starts[x.b1] + x.t1)).collect();
        let slides = slides(s, si, &starts);
        // Hits that slide: from when, until when, and how many half steps.
        let mut glides: Vec<(usize, f64, f64, f32)> = vec![];
        // Lines that hold a note: from when, until when, and whether it shakes.
        let holds: Vec<(Tick, Tick, bool)> = s.spans.iter().filter(|x| matches!(x.kind, SpanKind::Hold | SpanKind::Wave) && x.staff == st.id).map(|x| {
            let len = s.cell(si, x.b1).voices[x.voice as usize % 4].iter().scan(0, |q, e| { *q += e.ticks(); Some(*q) }).find(|q| *q > x.t1).unwrap_or(s.bar_len(x.b1));
            (starts[x.b0] + x.t0, starts[x.b1] + len, x.kind == SpanKind::Wave)
        }).collect();
        let trills: Vec<(Tick, Tick)> = s.spans.iter().filter(|x| x.kind == SpanKind::Trill && x.staff == st.id).map(|x| (starts[x.b0] + x.t0, starts[x.b1] + x.t1)).collect();
        let mutes: Vec<(Tick, Tick)> = s.spans.iter().filter(|x| x.kind == SpanKind::PalmMute && x.staff == st.id).map(|x| (starts[x.b0] + x.t0, starts[x.b1] + x.t1)).collect();
        // Fretted instruments: what is done to each string is worked out once all notes are known.
        let tab = s.tab_of(si).map(|t| (s.staves[t].open(), s.staves[t].cents.clone(), s.staves[t].ring));
        let rings: Vec<(Tick, Tick)> = s.spans.iter().filter(|x| x.kind == SpanKind::LetRing && x.staff == st.id).map(|x| (starts[x.b0] + x.t0, starts[x.b1] + x.t1)).collect();
        // Words with a line hold as long as the line, others until the next ones.
        let lined: Vec<(Tick, Tick, Tone)> = s.spans.iter().filter(|x| x.kind == SpanKind::Words && x.staff == st.id).filter_map(|x| Some((starts[x.b0] + x.t0, starts[x.b1] + x.t1, tone_of(&x.text)?))).collect();
        let mut words: Vec<(Tick, Tone)> = st.cells.iter().enumerate().flat_map(|(b, c)| c.marks.iter().map(move |m| (b, m))).filter_map(|(b, m)| if let MarkKind::Text(t, _) = &m.kind { Some((starts[b] + m.tick, tone_of(t)?)) } else { None }).collect();
        words.extend(changes(s, st, &starts).into_iter().filter_map(|x| Some((x.0, tone_of(x.1)?))));
        words.sort_by_key(|w| w.0);
        // Symbols that change the sound of the notes they stand on.
        let signs: Vec<(Tick, &str)> = signs_of(st, &starts).into_iter().filter(|x| !x.2).map(|x| (x.0, x.1)).collect();
        let mut touches: Vec<Touch> = vec![];
        let mut stops: Vec<f64> = vec![];
        let reader = full.then(|| Reader::new(s, si, &starts));
        // Loudness inside notes: hit → moments.
        let mut swells: HashMap<usize, Vec<(f64, f32)>> = HashMap::new();
        // Brushes that go round: the hit, seconds since the beat, seconds of a beat.
        let mut stirs: Vec<(usize, f64, f64)> = vec![];
        for v in 0..4 {
            // Notes still ringing because of a tie: key → index of the hit.
            let mut open: HashMap<(u8, i8), usize> = HashMap::new();
            // Where the last note ended, for slurs, and where a slide arrives.
            let mut was_until: Tick = -1;
            let mut slid: Option<Tick> = None;
            for (k, pass) in p.passes.clone().iter().enumerate() {
                let b = pass.bar;
                let mut b_src = b;
                // One-bar repeats play the last written-out bar.
                while b_src > 0 && st.cells[b_src].simile {
                    b_src -= 1;
                }
                let program = s.instr_at(si, b).program;
                let inst = Inst::of(s.instr_at(si, b));
                // Keys, bars and the strings of a harp can only run through the notes in between.
                let smooth = full && !matches!(inst.family(), Family::Drums) && (inst == Inst::Timpani || inst.family() != Family::Struck) && !matches!(inst, Inst::Organ | Inst::Accordion);
                let grid = &grids[k];
                let drums = st.kind == StaffKind::Percussion;
                let micro = micros[b].layer(drums, k);
                let own = if micros[b].layers { Feel::new(&micro, s.time_at(b), pass.len, b == 0 && s.bars[b].len.is_some()) } else { None };
                let begins: Vec<Tick> = st.cells[b_src].voices[v].iter().scan(0, |t, e| {
                    *t += e.ticks();
                    Some(*t - e.ticks())
                }).chain([pass.len]).collect();
                let feel = if own.is_some() { &own } else { &pass.feel };
                let grids = feel.as_ref().map(|f| (f, f.grids(begins[..begins.len() - 1].iter().copied())));
                let even = |t: Tick| {
                    let t = grids.as_ref().map_or(t, |(f, g)| f.at(t, g));
                    let t = if swung[k] && t % Q == Q / 2 { t + Q / 6 } else { t };
                    if t <= pass.len { lookup(grid, t) } else { pass.end + (t - pass.len) as f64 / Q as f64 * 0.5 }
                };
                // Loose playing: every stroke strays a little, and the note before ends with it.
                let stray: HashMap<Tick, f64> = if micro.split != 0 && micro.loose > 0.0 {
                    begins.iter().enumerate().map(|(i, &t)| {
                        let near = |j: Option<&Tick>| j.map_or(f64::MAX, |j| (even(*j) - even(t)).abs());
                        let room = near(i.checked_sub(1).and_then(|i| begins.get(i))).min(near(begins.get(i + 1)));
                        // The end of this bar is the first stroke of the next one.
                        (t, if t == pass.len { micro.stray(pi, k + 1, 0, room) } else { micro.stray(pi, k, t, room) })
                    }).collect()
                } else {
                    HashMap::new()
                };
                let sec = |t: Tick| even(t) + stray.get(&t).copied().unwrap_or(0.0);
                let mut t = 0;
                if st.cells[b_src].voices[v].is_empty() {
                    open.clear();
                }
                for e in &st.cells[b_src].voices[v] {
                    let len = e.ticks();
                    let end = t + len;
                    if t >= pass.len {
                        break;
                    }
                    // Stemless slashes leave the rhythm to the player, so there is nothing definite to play.
                    let free = e.slash == Slash::Time || e.slash == Slash::Kick && st.kind != StaffKind::Percussion;
                    if e.is_rest() || e.cue || free {
                        if e.is_rest() && e.art & art::DAMP != 0 {
                            stops.push(sec(t));
                        }
                        open.clear();
                        t = end;
                        continue;
                    }
                    let abs = starts[b] + t;
                    let shaken;
                    let e = if e.trem == 0 && signs.iter().any(|x| x.0 == abs && x.1 == "tremolo") {
                        shaken = Event { trem: 4, ..e.clone() };
                        &shaken
                    } else {
                        e
                    };
                    let within = |r: &[(Tick, Tick)]| r.iter().find(|x| x.0 <= abs && abs <= x.1).copied();
                    let mut vel = shape.level(s, (b, t));
                    if !full && shape.silent(s, abs) {
                        // One loudness for the whole note: the one it has halfway.
                        vel = shape.level(s, (b, t + e.ticks() / 2));
                    }
                    if e.art & art::ACCENT != 0 {
                        vel += 0.13;
                    }
                    if e.art & art::MARCATO != 0 {
                        vel += 0.2;
                    }
                    if s.cell(si, b).marks.iter().any(|m| m.tick == t && matches!(&m.kind, MarkKind::Dynamic(d) if d.contains('s') || d.contains("rf") || d == "fz" || d == "fp")) {
                        vel += 0.15;
                    }
                    // A light sense of metre.
                    if t == 0 {
                        vel += 0.03;
                    }
                    let vel = vel.clamp(0.04, 1.0);
                    let slurred = slurs.iter().any(|x| x.0 <= abs && abs < x.1);
                    let mut manner = reader.as_ref().map_or_else(Manner::default, |r| {
                        let program = if inst == Inst::ElectricGuitar || inst == Inst::Contrabass { program } else { 0 };
                        let mut m = r.manner(inst, abs, e, sections && program != 32, program, (swung[k], kit));
                        m.accent = (vel - shape.level(s, (b, t))).max(0.0);
                        m.legato |= slurs.iter().any(|x| x.0 < abs && abs <= x.1);
                        m.line = (si * 4 + v) as u16 * 16;
                        m
                    });
                    let slurred = slurred || full && reader.as_ref().is_some_and(|r| r.state(abs).joined);
                    // A bow or a breath can't go on from a note that has stopped.
                    manner.legato &= was_until == t && t > 0 || was_until == abs - starts[b.saturating_sub(1)] && t == 0;
                    was_until = end;
                    manner.legato |= slid.take() == Some(abs);
                    let mut gate: f64 = if slurred { 1.02 } else { 0.92 };
                    if e.art & art::STACCATO != 0 { gate = 0.5 }
                    if e.art & art::STACCATISSIMO != 0 { gate = 0.28 }
                    if e.art & art::MARCATO != 0 { gate = 0.75 }
                    if e.art & art::TENUTO != 0 { gate = 1.0 }
                    if full && e.art & art::TENUTO != 0 && e.art & art::STACCATO != 0 { gate = 0.75 }
                    if within(&mutes).is_some() { gate = if tab.is_some() { 0.8 } else { 0.35 } }
                    if full && tab.is_none() && manner.way == Way::Short && e.art & art::TENUTO == 0 { gate = gate.min(0.5) }
                    let (a, z) = (sec(t), sec(end));
                    if full && e.art & (art::BREATH | art::CAESURA) != 0 { gate = gate.min(1.0 - 0.22 / (z - a).max(0.44)) }
                    let ring = within(&pedals).map(|x| (x.1 - starts[b]).max(end)).map(|t| sec(t.min(pass.len)));
                    let hold = holds.iter().find(|x| x.0 == abs);
                    // A line of several bars goes on in the bars after this one.
                    let ring = hold.map(|x| {
                        let over = (x.1 - starts[b] - pass.len).max(0);
                        sec((x.1 - starts[b]).clamp(end, pass.len.max(end))) + over as f64 * (pass.end - pass.at) / pass.len.max(1) as f64
                    }).or(ring);
                    let mut keys: Vec<(u8, bool, &Note)> = between(e).into_iter().map(|k| (k, e.notes[0].tie, &e.notes[0])).chain(e.notes.iter().map(|n| (if e.slash != Slash::No && st.kind == StaffKind::Percussion { 38 } else if st.kind == StaffKind::Percussion { drum_midi(&n.pitch, n.head) } else { n.pitch.midi().clamp(0, 127) as u8 }, n.tie, n))).collect();
                    // A cluster is one sound, not that many times as loud.
                    let vel = vel * (4.0 / keys.len().max(4) as f32).powf(0.25);
                    if full && inst.family() == Family::Bowed {
                        // A diamond above a stopped note: the finger that only touches makes no note of its own.
                        let touch = e.notes.iter().position(|n| n.head == Head::Diamond);
                        let low = keys.iter().map(|k| k.0).min().unwrap_or(0);
                        if let (Some(i), 2) = (touch, keys.len()) {
                            if let Some(up) = read::touched(keys[i].0 as i32 - low as i32) {
                                keys.retain(|k| k.0 == low);
                                keys[0].0 = (low as i32 + up).min(120) as u8;
                                manner.way = Way::Harm;
                            }
                        } else if touch.is_some() {
                            manner.way = Way::Harm;
                        }
                    }
                    let around = if tab.is_none() {
                        Tone::Plain
                    } else if within(&mutes).is_some() {
                        Tone::Mute
                    } else {
                        match e.play.strike {
                            Strike::Tap => Tone::Tap,
                            Strike::Slap => Tone::Slap,
                            Strike::Pop => Tone::Pop,
                            Strike::No if e.art & art::SNAP != 0 => Tone::Pop,
                            Strike::No if e.art & art::PIZZ_LH != 0 => Tone::Tap,
                            Strike::No if e.play.wah != 0 => if e.play.wah > 0 { Tone::Bright } else { Tone::Dark },
                            Strike::No if e.play.scrape != 0 => Tone::Dead,
                            Strike::No => signs.iter().filter(|x| x.0 == abs).find_map(|x| tone_of(x.1)).or_else(|| lined.iter().find(|x| x.0 <= abs && abs <= x.1).map(|x| x.2)).or_else(|| words.iter().rev().find(|w| w.0 <= abs).map(|w| w.1)).unwrap_or_default(),
                        }
                    };
                    let tone = |n: &Note| match n.head {
                        _ if tab.is_none() => Tone::Plain,
                        Head::Cross => Tone::Dead,
                        Head::Diamond => Tone::Harmonic,
                        _ if n.harm.kind != HarmKind::No => Tone::Harmonic,
                        _ => around,
                    };
                    let swell: Vec<(f64, f32)> = if inst.sustains() { swell(s, &shape, si, b, abs, (t, end), a, &sec) } else { vec![] };
                    let frets = tab.as_ref().map(|(open, ..)| crate::staffdraw::tab_frets(&e.notes, open)).unwrap_or_default();
                    let push = |p: &mut Performance, at: f64, dur: f64, key: u8, vel: f32, tk: Tick, tks: Tick| {
                        p.hits.push(Hit { at: at.max(0.0), dur: dur.max(0.02), tick: pass.tick + tk, ticks: tks.max(Q / 64), key, vel, player: pi, program, manner: manner.clone(), ..Default::default() });
                        p.hits.len() - 1
                    };
                    // Grace notes steal a little time before the beat.
                    let gn = e.grace.len();
                    for (gi, g) in e.grace.iter().enumerate() {
                        let d = 0.075;
                        let back = d * (gn - gi) as f64;
                        for n in &g.notes {
                            let tk = (t - (gn - gi) as i64 * Q / 8).max(-pass.tick);
                            let h = push(&mut p, a - back, d, n.pitch.midi().clamp(0, 127) as u8, vel * 0.85, tk, Q / 8);
                            p.hits[h].fine = n.pitch.cents as f32 / 100.0;
                        }
                    }
                    // On the snare, brushes go round as long as a note lasts, once every beat.
                    let round = |key: u8, tied: bool| full && manner.brush && matches!(key, 38 | 40) && e.slash == Slash::No && (tied || e.trem > 0 || len >= 2 * Q);
                    let was = std::mem::take(&mut open);
                    let roll = if e.arpeggio { 0.035 } else if e.play.rasg { 0.022 } else if e.play.brush != 0 { 0.012 } else { 0.0 };
                    let mut order: Vec<usize> = (0..keys.len()).collect();
                    order.sort_by_key(|i| keys[*i].0);
                    if e.arpeggio && e.arp_dir < 0 || !e.arpeggio && e.play.brush < 0 {
                        order.reverse();
                    }
                    if e.art & art::GOLPE != 0 {
                        let h = push(&mut p, a, 0.1, 41, vel * 0.7, t, Q / 8);
                        (p.hits[h].program, p.hits[h].tone) = (128, Tone::Knock);
                    }
                    // Where a slide that begins here takes one of the notes, in cents.
                    let dest = slides.get(&(v, abs));
                    let goal = |i: usize, key: u8| -> Option<i32> {
                        // Every note of a chord goes to its own one in the next; inside a cluster they spread evenly.
                        let to = &dest?.notes;
                        if i < e.notes.len() && keys.len() == e.notes.len() {
                            return to.get(crate::strings::goal(&e.notes, i, to)?).map(|n| n.pitch.tone());
                        }
                        let edge = |v: &[Note]| Some((v.iter().map(|n| n.pitch.tone()).min()?, v.iter().map(|n| n.pitch.tone()).max()?));
                        let ((a0, a1), (b0, b1)) = (edge(&e.notes)?, edge(to)?);
                        Some(b0 + (key as i32 * 100 - a0).max(0) * (b1 - b0) / (a1 - a0).max(1))
                    };
                    let touch = |hit: usize, i: usize, a: f64| {
                        let &(_, string, _) = frets.iter().find(|f| f.0 == i)?;
                        let (_, cents, auto) = tab.as_ref()?;
                        let ring = if let Some(r) = within(&rings) {
                            Some(sec((r.1 - starts[b]).max(end).min(pass.len)))
                        } else if *auto || e.art & art::LV != 0 {
                            Some(z + 6.0)
                        } else {
                            None
                        };
                        // A line of several bars goes on in the bars after this one.
                        let ring = ring.map(|x| within(&rings).filter(|r| r.1 > starts[b] + pass.len).map_or(x, |r| pass.end + (r.1 - starts[b] - pass.len) as f64 * (pass.end - pass.at) / pass.len.max(1) as f64));
                        Some(Touch { hit, string, a, z, note: Note { slide: if dest.is_some() && e.notes[i].slide == Slide::No { Slide::Shift } else { e.notes[i].slide }, ..e.notes[i].clone() }, long: dest.is_some(), whammy: e.play.whammy.clone(), damp: e.art & art::DAMP != 0, ring, cents: cents.get(string as usize).copied().unwrap_or(0) })
                    };
                    let beat = s.time_at(b).beat();
                    let back = if drums && micro.split != 0 && s.bars[b].len.is_none() && t % beat == 0 && t / beat % 2 == 1 { micro.back.clamp(0.0, 40.0) as f64 / 1000.0 } else { 0.0 };
                    let scale = s.key_at(b);
                    let mut slide = |p: &mut Performance, h: usize, key: u8, fine: f32, to: i32| {
                        let far = (to - key as i32 * 100) as f32 / 100.0 - fine;
                        if tab.is_some() || far.abs() < 0.01 {
                            return;
                        }
                        if smooth {
                            p.hits[h].dur = z - p.hits[h].at;
                            glides.push((h, a + (z - a) * 0.2, z - (z - a) * 0.03, far));
                            // The note it arrives at grows out of it.
                            slid = Some(starts[b] + end);
                            return;
                        }
                        let (from, to) = (key as i32, (to as f32 / 100.0).round() as i32);
                        let way = (to - from).signum();
                        let all: Vec<i32> = (1..(to - from).abs()).map(|j| from + way * j).collect();
                        let black = |k: i32| matches!(k.rem_euclid(12), 1 | 3 | 6 | 8 | 10);
                        let fits = |k: i32| match inst {
                            _ if !full => true,
                            // The pedals of the harp are set to the key.
                            Inst::Harp => (0..7).any(|d| ([0, 2, 4, 5, 7, 9, 11][d as usize] + key_alter(scale, d) as i32).rem_euclid(12) == k.rem_euclid(12)),
                            _ => black(k) == (black(from) && black(to)),
                        };
                        let mut run: Vec<i32> = all.iter().copied().filter(|k| fits(*k)).collect();
                        if run.is_empty() {
                            run = all;
                        }
                        let n = run.len() as f64 + 1.0;
                        let begin = a + (z - a) * 0.3;
                        let step = (z - begin) / n;
                        if run.is_empty() {
                            return;
                        }
                        p.hits[h].dur = begin + step - p.hits[h].at;
                        for (j, k) in run.into_iter().enumerate() {
                            let x = begin + step * (j + 1) as f64;
                            let at = t + (len as f64 * (x - a) / (z - a)) as Tick;
                            let ring = if full && inst.family() == Family::Struck { 3.0 } else { 1.0 };
                            push(p, x, step * ring, k.clamp(0, 127) as u8, vel * 0.85, at, (len as f64 * 0.7 / n) as Tick);
                        }
                    };
                    for (ord, &i) in order.iter().enumerate() {
                        let (key, tied, note) = keys[i];
                        // The snare leans back on 2 and 4.
                        let a = if matches!(key, 37 | 38 | 40) { a + back } else { a };
                        let ghost = note.paren && (st.kind == StaffKind::Percussion || tab.is_some());
                        let vel = if ghost { vel * GHOST } else { vel };
                        let fine = if st.kind == StaffKind::Percussion { 0 } else { note.pitch.cents };
                        let same = (key, fine);
                        let fine = fine as f32 / 100.0;
                        let stop = if tied { z } else { (a + (z - a) * gate).max(ring.unwrap_or(0.0)) };
                        let tks = if tied { len } else { (len as f64 * gate.min(1.0)) as Tick };
                        if let Some(&h) = was.get(&same) {
                            // Tied over: lengthen what is already sounding.
                            let hit = &mut p.hits[h];
                            hit.dur = stop - hit.at;
                            hit.ticks = pass.tick + t + tks - hit.tick;
                            if !swell.is_empty() || swells.contains_key(&h) {
                                let now = shape.level(s, (b, t));
                                let list = swells.entry(h).or_insert_with(|| vec![(hit.at, hit.vel), (a, now)]);
                                list.extend(if swell.is_empty() { vec![(a, now)] } else { swell.clone() });
                            }
                            touches.extend(touch(h, i, a));
                            if tied {
                                open.insert(same, h);
                            }
                            if let Some(to) = goal(i, key) {
                                slide(&mut p, h, key, fine, to);
                            }
                            continue;
                        }
                        if round(key, tied) {
                            let h = push(&mut p, a, z - a, key, vel, t, tks);
                            p.hits[h].manner.way = Way::Stir;
                            stirs.push((h, a - sec(t - t % Q), sec(t - t % Q + Q) - sec(t - t % Q)));
                            if tied {
                                open.insert(same, h);
                            }
                            continue;
                        }
                        let fig = figure(e, note, s.key_at(b), trills.iter().any(|x| x.0 <= abs && abs <= x.1), z - a);
                        if fig.len() > 1 {
                            let n = fig.len() as i64;
                            let total: f64 = fig.iter().map(|f| f.1).sum();
                            let mut q = 0.0;
                            let far = goal(i, key).map_or(0.0, |to| (to - key as i32 * 100) as f32 / 100.0 - fine);
                            for (j, (off, w)) in fig.iter().enumerate() {
                                let x = a + (z - a) * q / total;
                                q += w;
                                let y = a + (z - a) * q / total;
                                // A slide takes the strokes along.
                                let along = |x: f64| far * (((x - a) / (z - a) - 0.2) / 0.77).clamp(0.0, 1.0) as f32;
                                let step = if smooth { 0 } else { along(x).round() as i32 };
                                let ka = (key as i32 + off + step).clamp(0, 127) as u8;
                                let h = push(&mut p, x, (y - x) * 0.96, ka, vel * if j == 0 { 1.0 } else { 0.9 }, t + len * j as i64 / n, len / n);
                                (p.hits[h].tone, p.hits[h].fine) = (tone(note), fine);
                                if smooth && far != 0.0 {
                                    p.hits[h].curve = vec![(0.0, along(x)), (1.0, along(y))];
                                }
                                if full {
                                    let trem = e.trem > 0 && fig.iter().all(|f| f.0 == 0);
                                    let m = &mut p.hits[h].manner;
                                    m.line += ord as u16;
                                    if trem {
                                        m.way = if matches!(m.way, Way::Pizz | Way::Legno | Way::Snap) { m.way } else { Way::Stroke };
                                        m.legato = false;
                                        p.hits[h].dur = (y - x).max(0.02);
                                        // The strokes follow a swell, and no two are the same.
                                        let now = swell_at(&swell, x).unwrap_or(vel);
                                        p.hits[h].vel = (now * if j % 2 == 0 { 1.0 } else { 0.92 }).clamp(0.03, 1.0);
                                    } else if j > 0 {
                                        (m.legato, m.accent) = (true, 0.0);
                                        p.hits[h].dur = (y - x) * 1.01;
                                    }
                                }
                            }
                            continue;
                        }
                        let h = push(&mut p, a + roll * ord as f64, stop - a, key, vel, t, tks);
                        (p.hits[h].tone, p.hits[h].fade, p.hits[h].fine) = (tone(note), e.play.fade, fine);
                        touches.extend(touch(h, i, a + roll * ord as f64));
                        if tied {
                            open.insert(same, h);
                        }
                        if !swell.is_empty() {
                            swells.insert(h, swell.clone());
                        }
                        if full {
                            p.hits[h].manner.line += ord as u16;
                            if tab.is_none() {
                                p.hits[h].curve = lean(e.art, p.hits[h].dur as f32);
                            }
                        }
                        if hold.is_some_and(|x| x.2) && st.kind != StaffKind::Percussion && tab.is_none() && !matches!(program, 0..=15) {
                            let hit = &mut p.hits[h];
                            let n = ((hit.dur * 12.0) as usize).clamp(8, 600);
                            hit.curve = (0..=n).map(|i| {
                                let at = i as f32 / n as f32;
                                (at, 0.45 * (at * hit.dur as f32 * 1.6 * std::f32::consts::TAU).sin() * (at * hit.dur as f32).min(1.0))
                            }).collect();
                        }
                        if let Some(to) = goal(i, key) {
                            slide(&mut p, h, key, fine, to);
                        }
                    }
                    t = end;
                }
            }
        }
        for (h, into, beat) in stirs {
            // Each time round the brush is quickest shortly after the beat.
            let hit = &mut p.hits[h];
            let mut l = vec![];
            for k in 0..=((hit.dur + into) / beat).ceil() as usize {
                for (x, less) in [(0.0, 0.1), (0.18, 0.0), (0.55, 0.12), (0.9, 0.26)] {
                    let at = ((k as f64 + x) * beat - into) / hit.dur;
                    if (0.0..=1.0).contains(&at) {
                        l.push((at as f32, (hit.vel - less).max(0.03)));
                    }
                }
            }
            hit.manner.swell = l;
        }
        for (h, from, to, far) in glides {
            let hit = &mut p.hits[h];
            let at = |x: f64| ((x - hit.at) / hit.dur) as f32;
            let (from, to) = (at(from), at(to));
            hit.curve.retain(|c| c.0 < from);
            hit.curve.extend([(from, 0.0), (to, far)]);
        }
        for (h, list) in swells {
            let hit = &mut p.hits[h];
            hit.manner.swell = list.iter().map(|x| (((x.0 - hit.at) / hit.dur) as f32, x.1)).filter(|x| x.0 <= 1.001).collect();
        }
        crate::strings::play(&mut p.hits, &mut touches, &stops);
    }
    for h in p.hits.iter_mut().filter(|h| h.fine != 0.0) {
        h.curve.iter_mut().for_each(|c| c.1 += h.fine);
        if h.curve.first().is_none_or(|c| c.0 > 0.0) {
            h.curve.insert(0, (0.0, h.fine));
        }
    }
    p.hits.sort_by(|a, b| a.at.total_cmp(&b.at));
    if full {
        let mut takes: HashMap<(usize, u8), u8> = HashMap::new();
        for h in &mut p.hits {
            let n = takes.entry((h.player, h.key)).or_default();
            (h.manner.take, *n) = (*n, n.wrapping_add(1));
        }
        // Players of the same kind sit side by side.
        let kinds: Vec<Inst> = s.players.iter().map(|p| Inst::of(&p.instr).tutti()).collect();
        for h in &mut p.hits {
            h.manner.chair = kinds.get(h.player).map_or(0, |k| kinds[..h.player].iter().filter(|x| *x == k).count() as u8);
        }
        p.parts = crate::loba::parts(s);
    }
    p
}

/// The notes of a staff that slide, by voice and position, with the note each one goes to. A line
/// takes along every note it passes, and its ends needn't stand exactly at one. The bare word
/// "gliss." above a note means the same as a line to the next.
fn slides<'a>(s: &'a Score, si: usize, starts: &[Tick]) -> HashMap<(usize, Tick), &'a Event> {
    let st = &s.staves[si];
    let mut out = HashMap::new();
    let lines = s.spans.iter().filter(|x| matches!(x.kind, SpanKind::GlissLine | SpanKind::GlissWavy | SpanKind::Band) && x.staff == st.id);
    let lines: Vec<(usize, Tick, Tick)> = lines.map(|x| (x.voice as usize % 4, starts[x.b0] + x.t0, starts[x.b1.min(starts.len() - 1)] + x.t1)).collect();
    let word = |t: &str| {
        let t = t.trim().to_lowercase();
        (t.starts_with("gliss") || matches!(t.as_str(), "port." | "portamento" | "port")) && !t.contains("string")
    };
    let words: Vec<Tick> = st.cells.iter().enumerate().flat_map(|(b, c)| c.marks.iter().filter(|m| matches!(&m.kind, MarkKind::Text(t, _) if word(t))).map(move |m| starts[b] + m.tick)).collect();
    if lines.is_empty() && words.is_empty() {
        return out;
    }
    for v in 0..4 {
        let mut evs: Vec<(Tick, Tick, &Event)> = vec![];
        for (b, c) in st.cells.iter().enumerate() {
            let mut t = starts[b];
            for e in &c.voices[v] {
                evs.push((t, t + e.ticks(), e));
                t += e.ticks();
            }
        }
        let next = |i: usize| evs[i + 1..].iter().position(|e| !e.2.is_rest()).map(|k| i + 1 + k);
        for &(_, a, b) in lines.iter().filter(|l| l.0 == v) {
            let Some(from) = evs.iter().rposition(|e| e.0 <= a && !e.2.is_rest()).or_else(|| evs.iter().position(|e| !e.2.is_rest())) else { continue };
            let to = evs.iter().rposition(|e| e.0 <= b && !e.2.is_rest()).filter(|i| *i > from).or_else(|| next(from));
            for i in from..to.unwrap_or(from) {
                if let Some(j) = next(i).filter(|_| !evs[i].2.is_rest()) {
                    out.insert((v, evs[i].0), evs[j].2);
                }
            }
        }
        for &a in &words {
            if let Some(i) = evs.iter().position(|e| e.0 == a && !e.2.is_rest()) {
                if let Some(j) = next(i).filter(|j| *j == i + 1) {
                    out.entry((v, a)).or_insert(evs[j].2);
                }
            }
        }
    }
    out
}
/// The words at both ends of the arrows from one way of playing to another.
fn changes<'a>(s: &'a Score, st: &Staff, starts: &[Tick]) -> Vec<(Tick, &'a str)> {
    s.spans.iter().filter(|x| x.kind == SpanKind::Change && x.staff == st.id).flat_map(|x| {
        let (a, b) = x.text.split_once('|').unwrap_or((&x.text, ""));
        [(starts[x.b0] + x.t0, a), (starts[x.b1] + x.t1, b)]
    }).collect()
}
/// The notes inside a cluster that aren't written.
fn between(e: &Event) -> Vec<u8> {
    let Some(h) = e.notes.iter().map(|n| n.head).find(|h| h.cluster()) else { return vec![] };
    let own: Vec<i32> = e.notes.iter().map(|n| n.pitch.midi()).collect();
    let (lo, hi) = (own.iter().copied().min().unwrap_or(0).max(0), own.iter().copied().max().unwrap_or(0).min(127));
    let black = |k: i32| matches!(k % 12, 1 | 3 | 6 | 8 | 10);
    (lo..=hi).filter(|k| !own.contains(k) && match h {
        Head::ClusterWhite => !black(*k),
        Head::ClusterBlack => black(*k),
        _ => true,
    }).map(|k| k as u8).collect()
}
/// What the symbols on a staff say about the sound: when, in which words, and whether it holds.
fn signs_of<'a>(st: &'a Staff, starts: &[Tick]) -> Vec<(Tick, &'a str, bool)> {
    st.cells.iter().enumerate().flat_map(|(b, c)| c.marks.iter().map(move |m| (b, m))).filter_map(|(b, m)| if let MarkKind::Symbol(x) = &m.kind { x.says().map(|w| (starts[b] + m.tick, w.0, w.1)) } else { None }).collect()
}
/// Words above one staff, for instruments that change their sound with them.
struct Reader {
    family: Family,
    states: Vec<(Tick, State)>,
    lined: Vec<(Tick, Tick, Vec<Say>)>,
    /// Symbols, which count for the notes they stand on.
    signs: Vec<(Tick, Vec<Say>)>,
    /// Where words about the bow stand, and whether they ask for it.
    arco: Vec<(Tick, bool)>,
}
impl Reader {
    fn new(s: &Score, si: usize, starts: &[Tick]) -> Reader {
        let st = &s.staves[si];
        let family = Inst::of(&s.players.iter().find(|p| p.id == st.player).unwrap().instr).family();
        let mut list: Vec<(Tick, Vec<Say>)> = changes(s, st, starts).into_iter().map(|x| (x.0, read::says(x.1, family))).collect();
        for (b, c) in st.cells.iter().enumerate() {
            for m in &c.marks {
                if let MarkKind::Text(t, _) = &m.kind {
                    let x = read::says(t, family);
                    if !x.is_empty() {
                        list.push((starts[b] + m.tick, x));
                    }
                }
            }
        }
        let (hold, once): (Vec<_>, Vec<_>) = signs_of(st, starts).into_iter().partition(|x| x.2);
        list.extend(hold.into_iter().map(|x| (x.0, read::says(x.1, family))));
        let signs = once.into_iter().map(|x| (x.0, read::says(x.1, family))).collect();
        list.sort_by_key(|x| x.0);
        let mut now = State::default();
        let arco = list.iter().filter_map(|(t, x)| x.iter().rev().find_map(|s| if let Say::Way(w) = s { Some((*t, *w == Way::Ord)) } else { None })).collect();
        let states = list.into_iter().map(|(t, x)| {
            now.hear(&x);
            (t, now)
        }).collect();
        let lined = s.spans.iter().filter(|x| x.kind == SpanKind::Words && x.staff == st.id).map(|x| (starts[x.b0] + x.t0, starts[x.b1] + x.t1, read::says(&x.text, family))).filter(|x| !x.2.is_empty()).collect();
        Reader { family, states, lined, signs, arco }
    }
    /// "arco" was the last word about how to play.
    fn bowed(&self, t: Tick) -> bool {
        self.arco.iter().rev().find(|a| a.0 <= t).is_some_and(|a| a.1)
    }
    fn state(&self, t: Tick) -> State {
        let i = self.states.partition_point(|x| x.0 <= t);
        let mut now = i.checked_sub(1).map_or_else(State::default, |i| self.states[i].1);
        for l in self.lined.iter().filter(|l| l.0 <= t && t <= l.1) {
            now.hear(&l.2);
        }
        for x in self.signs.iter().filter(|x| x.0 == t) {
            now.hear(&x.1);
        }
        now
    }
    /// `program`: the sound chosen in the mixer, where it matters; `style`: the bar swings, and
    /// there is a drum kit.
    fn manner(&self, inst: Inst, t: Tick, e: &Event, sections: bool, program: u8, style: (bool, bool)) -> Manner {
        let mut now = self.state(t);
        let jazz = now.jazz.unwrap_or(style.0 || program == 32);
        // Beside a swinging drum kit nobody takes the bow unasked.
        if inst == Inst::Contrabass && now.way == Way::Ord && !self.bowed(t) && (program == 32 || jazz && style.1) {
            now.way = Way::Pizz;
        }
        let drive = if matches!(inst, Inst::ElectricGuitar | Inst::ElectricBass) { now.drive.unwrap_or(match program { 29 => 0.6, 30 => 0.95, _ => 0.0 }) } else { 0.0 };
        let mut m = Manner { way: now.way, place: now.place, mute: now.mute, vib: now.vib, legato: now.joined, drive, jazz, brush: now.brush, ext: now.ext, ..Default::default() };
        // A choir is a section by its nature; one singer steps out of it with "solo".
        m.inst = match now.tutti.or((inst.family() == Family::Bowed).then_some(sections)) {
            Some(true) => inst.tutti(),
            Some(false) => inst.solo(),
            None => inst,
        };
        if e.art & (art::STACCATO | art::STACCATISSIMO) != 0 && m.way == Way::Ord {
            m.way = Way::Short;
        }
        // A dot under a line: only a little apart.
        if e.art & art::TENUTO != 0 && m.way == Way::Short {
            m.way = Way::Ord;
        }
        // Signs that stand on the note itself.
        let head = |h: Head| !e.notes.is_empty() && e.notes.iter().all(|n| n.head == h);
        let plus = e.art & art::PIZZ_LH != 0;
        if m.ext == Ext::No {
            m.ext = match self.family {
                Family::Wind | Family::Brass if head(Head::Triangle) => Ext::Highest,
                // To a jazz player a cross is a note that is hardly there.
                Family::Wind | Family::Brass if head(Head::Cross) && !jazz => if plus { Ext::Pop } else { Ext::Keys },
                Family::Wind if plus => Ext::Slap,
                Family::Struck if plus => Ext::Damped,
                _ => Ext::No,
            };
        }
        match self.family {
            Family::Bowed => {
                if e.art & art::SNAP != 0 {
                    m.way = Way::Snap;
                } else if e.art & art::PIZZ_LH != 0 {
                    m.way = Way::Pizz;
                } else if e.art & art::HARMONIC != 0 {
                    m.way = Way::Harm;
                }
            }
            Family::Brass if e.art & art::PIZZ_LH != 0 => m.mute = Mute::Stopped,
            _ => {}
        }
        if m.way == Way::Harm && m.place == Place::Ord {
            m.vib = m.vib.min(0.3);
        }
        m
    }
}
/// Loudness at some moments of a note that doesn't stay the same, else nothing.
fn swell(s: &Score, shape: &Shape, si: usize, b: usize, abs: Tick, (t, end): (Tick, Tick), a: f64, sec: &dyn Fn(Tick) -> f64) -> Vec<(f64, f32)> {
    let sudden = s.cell(si, b).marks.iter().find_map(|m| match &m.kind {
        MarkKind::Dynamic(d) if m.tick == t && d.ends_with("fp") => Some(()),
        _ => None,
    });
    if sudden.is_some() {
        let z = sec(end);
        let q = shape.level(s, (b, t));
        return [(a, 0.8), (a + 0.12, 0.78), (a + 0.35, q), (z, q)].into_iter().filter(|x| x.0 <= z).collect();
    }
    let later = s.cell(si, b).marks.iter().any(|m| m.tick > t && m.tick < end && matches!(m.kind, MarkKind::Dynamic(_)));
    if !later && !shape.moves(s, abs, abs + end - t) {
        return vec![];
    }
    let n = ((end - t) / (Q / 4)).clamp(2, 64);
    (0..=n).map(|i| t + (end - t) * i / n).map(|x| (sec(x), shape.level(s, (b, x.min(end - 1))))).collect()
}
fn swell_at(c: &[(f64, f32)], t: f64) -> Option<f32> {
    let i = c.partition_point(|p| p.0 <= t);
    match (i.checked_sub(1).map(|i| c[i]), c.get(i)) {
        (Some(a), Some(b)) => Some(a.1 + (b.1 - a.1) * ((t - a.0) / (b.0 - a.0).max(1e-6)) as f32),
        (Some(a), None) => Some(a.1),
        (None, b) => b.map(|b| b.1),
    }
}
/// Jazz ways into and out of a note.
fn lean(a: u32, dur: f32) -> Vec<(f32, f32)> {
    let part = |secs: f32, most: f32| (secs / dur.max(0.02)).min(most);
    let mut c = vec![];
    if a & art::SCOOP != 0 {
        c.extend([(0.0, -1.6), (part(0.16, 0.45), 0.0)]);
    } else if a & art::PLOP != 0 {
        c.extend([(0.0, 4.0), (part(0.12, 0.4), 0.0)]);
    }
    if a & (art::FALL | art::DOIT) != 0 {
        let to = if a & art::FALL != 0 { -7.0 } else { 7.0 };
        let from = 1.0 - part(0.4, 0.55);
        c.extend([(from, 0.0), (from + (1.0 - from) * 0.4, to * 0.25), (1.0, to)]);
    }
    c
}

fn lookup(grid: &[(Tick, f64)], t: Tick) -> f64 {
    let i = grid.partition_point(|g| g.0 <= t);
    if i == 0 {
        return grid[0].1;
    }
    if i >= grid.len() {
        return grid.last().unwrap().1;
    }
    let (a, b) = (grid[i - 1], grid[i]);
    a.1 + (b.1 - a.1) * (t - a.0) as f64 / (b.0 - a.0) as f64
}

/// Semitone offsets and relative lengths of an ornament; a single entry means a plain note.
fn figure(e: &Event, n: &Note, key: i8, trill_line: bool, secs: f64) -> Vec<(i32, f64)> {
    let up = {
        let s = (n.pitch.step + 1) % 7;
        let q = Pitch::new(s, key_alter(key, s), n.pitch.octave + (n.pitch.step == 6) as i8);
        (q.midi() - n.pitch.midi()).clamp(1, 2)
    };
    let down = {
        let s = (n.pitch.step + 6) % 7;
        let q = Pitch::new(s, key_alter(key, s), n.pitch.octave - (n.pitch.step == 0) as i8);
        (q.midi() - n.pitch.midi()).clamp(-2, -1)
    };
    let short = (0.07 / secs.max(0.1)).min(0.2);
    if e.art & art::TRILL != 0 || trill_line {
        let k = ((secs / 0.075) as usize / 2 * 2 + 1).max(3);
        return (0..k).map(|i| (if i % 2 == 0 { 0 } else { up }, 1.0)).collect();
    }
    if e.trem > 0 {
        // A buzz roll sounds like the closest strokes.
        let per = Dur::new(e.trem.min(4) as i8 + 2 + (e.dur.base - 2).max(0), 0).ticks();
        let k = (e.dur.ticks() / per).clamp(2, 64) as usize;
        return vec![(0, 1.0); k];
    }
    if e.art & art::MORDENT != 0 {
        return vec![(0, short), (down, short), (0, 1.0 - 2.0 * short)];
    }
    if e.art & art::PRALL != 0 {
        return vec![(0, short), (up, short), (0, 1.0 - 2.0 * short)];
    }
    if e.art & art::TURN != 0 {
        return vec![(0, 0.4), (up, short), (0, short), (down, short), (0, 0.6 - 3.0 * short)];
    }
    if e.art & art::TURN_INV != 0 {
        return vec![(0, 0.4), (down, short), (0, short), (up, short), (0, 0.6 - 3.0 * short)];
    }
    vec![(0, 1.0)]
}

impl Performance {
    /// When a written position is first played.
    pub fn time_of(&self, bar: usize, tick: Tick) -> f64 {
        self.passes.iter().find(|p| p.bar == bar).map_or(0.0, |p| {
            let tick = p.feel.as_ref().map_or(tick, |f| f.early(tick));
            (p.at + (p.end - p.at) * tick as f64 / p.len.max(1) as f64 - p.early).max(0.0)
        })
    }
    /// Written position at a time.
    pub fn place(&self, at: f64) -> Option<(usize, Tick)> {
        let i = self.passes.partition_point(|p| p.end <= at);
        let p = self.passes.get(i)?;
        Some((p.bar, ((at - p.at) / (p.end - p.at).max(1e-9) * p.len as f64).max(0.0) as Tick))
    }
}
