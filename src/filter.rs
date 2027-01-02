//! Narrowing a selection to one kind of thing, and copying only what is selected.

use crate::app::{App, Range, Sel};
use crate::draw::Elem;
use crate::edit::{Clip, ClipStaff};
use crate::model::*;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The headings of the filter panel and the commands under them.
pub const GROUPS: &[(&str, &[&str])] = &[
    ("Text", &["filter.chords", "filter.dynamics", "filter.expression", "filter.lyrics", "filter.rehearsal", "filter.staff", "filter.system", "filter.technique"]),
    ("Lines", &["filter.hairpins", "filter.octaves", "filter.pedal", "filter.slurs", "filter.lines"]),
    ("Notes and rests", &["filter.grace", "filter.notes", "filter.rests", "filter.tuplets", "filter.untied"]),
    ("Notes in chords, for copying", &["filter.c1", "filter.c2", "filter.c3", "filter.cb", "filter.s1", "filter.s2", "filter.s3", "filter.sb"]),
    ("Notes in chords, for deletion", &["filter.d1", "filter.d2", "filter.d3", "filter.db", "filter.e1", "filter.e2", "filter.e3", "filter.eb"]),
    ("Voices", &["filter.v1", "filter.v2", "filter.v3", "filter.v4", "filter.o1", "filter.o2", "filter.o3", "filter.o4"]),
    ("Players, for deletion", &["filter.p1", "filter.p2"]),
    ("Barlines", &["filter.bars", "filter.special", "filter.plain"]),
    ("Other", &["filter.diagrams", "filter.figures", "filter.hidden", "filter.simile"]),
];

/// A filter in use: the passage it started from, what it left, and what was asked for.
#[derive(Clone, Debug)]
pub struct Filter {
    from: Sel,
    got: Sel,
    /// A voice narrows the other filters instead of replacing them.
    voice: Option<&'static str>,
    kinds: Vec<&'static str>,
}

/// How many things each filter would leave, for one passage and voice.
#[derive(Default)]
pub struct Counts {
    key: Option<(usize, u64, Option<&'static str>)>,
    pub by: HashMap<&'static str, usize>,
}

/// What the filters need to know about one thing in the score.
#[derive(Default)]
struct Facts {
    voice: Option<usize>,
    /// Shared by the whole score rather than one staff.
    system: bool,
    /// Counted from the top of the chord, and how many notes it has.
    nth: usize,
    of: usize,
    rest: bool,
    tup: bool,
    tied: bool,
    hidden: bool,
    /// More than one voice sounds in this bar.
    multi: bool,
    mark: Option<MarkKind>,
    line: Option<SpanKind>,
    special: bool,
}

fn event_facts(s: &Score, staff: usize, bar: usize, voice: usize, ev: Id) -> Option<(Facts, &Event)> {
    let cell = s.cell(staff, bar);
    let e = cell.voices.get(voice)?.iter().find(|e| e.id == ev)?;
    let multi = cell.voices.iter().filter(|v| v.iter().any(|e| !e.is_rest())).count() > 1;
    Some((Facts { voice: Some(voice), tup: e.tup.is_some(), hidden: e.hidden, multi, of: e.notes.len(), ..Default::default() }, e))
}
fn facts(s: &Score, e: Elem) -> Option<Facts> {
    Some(match e {
        Elem::Note { staff, bar, voice, ev, n } => {
            let (f, e) = event_facts(s, staff, bar, voice, ev)?;
            let note = e.notes.get(n)?;
            // Tied to the next note, or from the one before.
            let evs = &s.cell(staff, bar).voices[voice];
            let i = evs.iter().position(|x| x.id == ev)?;
            let before = if i > 0 { evs.get(i - 1) } else if bar > 0 { s.cell(staff, bar - 1).voices[voice].last() } else { None };
            let into = before.is_some_and(|b| b.notes.iter().any(|x| x.tie && x.pitch.tone() == note.pitch.tone()));
            Facts { nth: e.notes.len() - 1 - n, tied: note.tie || into, ..f }
        }
        Elem::Rest { staff, bar, voice, ev } => Facts { rest: true, ..event_facts(s, staff, bar, voice, ev)?.0 },
        Elem::Lyric { staff, bar, voice, ev, .. } | Elem::Grace { staff, bar, voice, ev } => Facts { voice: Some(voice), hidden: event_facts(s, staff, bar, voice, ev)?.0.hidden, ..Default::default() },
        Elem::Mark { staff, bar, id } => Facts { mark: Some(s.cell(staff, bar).marks.iter().find(|m| m.id == id)?.kind.clone()), ..Default::default() },
        Elem::Span { id } => {
            let x = s.spans.iter().find(|x| x.id == id)?;
            // Only slurs belong to one voice; hairpins and the like are for the whole staff.
            Facts { line: Some(x.kind), voice: (x.kind == SpanKind::Slur).then_some(x.voice as usize), system: x.kind.system(), ..Default::default() }
        }
        Elem::Barline { bar } => {
            let b = s.bars.get(bar)?;
            Facts { system: true, special: b.barline != Barline::Normal || b.repeat_end > 0 || s.bars.get(bar + 1).is_some_and(|b| b.repeat_start), ..Default::default() }
        }
        Elem::Tempo { .. } | Elem::Rehearsal { .. } | Elem::Jump { .. } => Facts { system: true, ..Default::default() },
        Elem::BarRest { .. } => Facts::default(),
        _ => return None,
    })
}

/// Whether a filter keeps this thing.
fn keeps(id: &str, e: &Elem, f: &Facts) -> bool {
    use SpanKind::*;
    let note = matches!(e, Elem::Note { .. });
    let text = |t: &[TextStyle]| matches!(&f.mark, Some(MarkKind::Text(_, x)) if t.contains(x));
    let hairpin = matches!(f.line, Some(Cresc | Dim));
    let octave = matches!(f.line, Some(Oct8va | Oct8vb | Oct15ma | Oct15mb));
    let what = id.strip_prefix("filter.").unwrap_or(id);
    match what {
        "chords" => return matches!(f.mark, Some(MarkKind::Chord(_))),
        "dynamics" => return hairpin || matches!(f.mark, Some(MarkKind::Dynamic(_))),
        "expression" => return text(&[TextStyle::Expression]),
        "lyrics" => return matches!(e, Elem::Lyric { .. }),
        "rehearsal" => return matches!(e, Elem::Rehearsal { .. }),
        "staff" => return text(&[TextStyle::Plain, TextStyle::Boxed, TextStyle::Capsule]),
        "system" => return matches!(e, Elem::Tempo { .. } | Elem::Jump { .. }),
        "technique" => return text(&[TextStyle::Technique]),
        "hairpins" => return hairpin,
        "octaves" => return octave,
        "pedal" => return f.line == Some(Pedal),
        "slurs" => return f.line == Some(Slur),
        "lines" => return f.line.is_some() && !hairpin && !octave && !matches!(f.line, Some(Pedal | Slur)),
        "grace" => return matches!(e, Elem::Grace { .. }),
        "notes" => return note,
        "rests" => return f.rest,
        "tuplets" => return f.tup && (note || f.rest),
        "untied" => return note && !f.tied,
        "p1" | "p2" => {
            // Two voices are two players; else the top note of a chord is the first one's.
            // A single note belongs to both, so it stays.
            let second = if f.multi { f.voice.unwrap_or(0) % 2 == 1 } else { f.nth > 0 };
            return note && (f.multi || f.of > 1) && second == (what == "p2");
        }
        "bars" => return matches!(e, Elem::Barline { .. }),
        "special" => return matches!(e, Elem::Barline { .. }) && f.special,
        "plain" => return matches!(e, Elem::Barline { .. }) && !f.special,
        "figures" => return matches!(f.mark, Some(MarkKind::Figures(_))),
        "diagrams" => return matches!(f.mark, Some(MarkKind::Frets(_))),
        "hidden" => return f.hidden && (note || f.rest),
        "simile" => return matches!(e, Elem::BarRest { .. }),
        _ => {}
    }
    let (kind, which) = what.split_at(1);
    let voice = which.parse::<usize>().map_or(0, |n| n.saturating_sub(1));
    match kind {
        // What all voices share comes along with a voice, unless only that voice is wanted.
        "v" => f.voice == Some(voice) || (f.voice.is_none() && !f.system && !matches!(e, Elem::BarRest { .. })),
        "o" => f.voice == Some(voice),
        // c and d want chords, s and e single notes too. A copied line needs its rests.
        "c" | "d" | "s" | "e" => {
            let single = matches!(kind, "s" | "e");
            (kind == "s" && f.rest) || note && if f.of == 1 { single } else if which == "b" { f.nth + 1 == f.of } else { f.nth == voice }
        }
        _ => false,
    }
}
fn is_voice(id: &str) -> bool {
    id.starts_with("filter.v") || id.starts_with("filter.o") && id[8..].parse::<u8>().is_ok()
}

/// Everything in a passage that a filter can pick.
pub fn everything(s: &Score, r: &Range) -> Vec<Elem> {
    let mut out = vec![];
    let last = r.b.0.min(s.bars.len() - 1);
    let inside = |at: (usize, Tick)| at >= r.a && at < r.b;
    // Linked tablature shares its music with the staff it follows.
    let staves: Vec<usize> = (r.s0..=r.s1.min(s.staves.len() - 1)).filter(|x| s.staves[*x].mirror.is_none() || !(r.s0..=r.s1).contains(&s.source(*x))).collect();
    for &staff in &staves {
        for bar in r.a.0..=last {
            let cell = s.cell(staff, bar);
            if cell.simile && inside((bar, 0)) {
                out.push(Elem::BarRest { staff, bar });
            }
            for (voice, evs) in cell.voices.iter().enumerate() {
                let mut t = 0;
                for e in evs {
                    let ev = e.id;
                    if inside((bar, t)) {
                        if e.is_rest() {
                            out.push(Elem::Rest { staff, bar, voice, ev });
                        }
                        out.extend((0..e.notes.len()).map(|n| Elem::Note { staff, bar, voice, ev, n }));
                        out.extend(e.lyrics.iter().map(|l| Elem::Lyric { staff, bar, voice, ev, verse: l.verse }));
                        if !e.grace.is_empty() {
                            out.push(Elem::Grace { staff, bar, voice, ev });
                        }
                    }
                    t += e.ticks();
                }
            }
            out.extend(cell.marks.iter().filter(|m| inside((bar, m.tick))).map(|m| Elem::Mark { staff, bar, id: m.id }));
        }
    }
    let ids: Vec<Id> = staves.iter().map(|x| s.staves[s.source(*x)].id).collect();
    out.extend(s.spans.iter().filter(|x| inside((x.b0, x.t0)) && x.kind != SpanKind::Volta && (x.kind.system() || ids.contains(&x.staff))).map(|x| Elem::Span { id: x.id }));
    for bar in r.a.0..=last {
        let b = &s.bars[bar];
        out.extend(b.tempos.iter().filter(|t| inside((bar, t.tick))).map(|t| Elem::Tempo { bar, id: t.id }));
        if inside((bar, 0)) {
            out.extend(b.rehearsal.iter().map(|_| Elem::Rehearsal { bar }));
            out.extend((0..b.jumps.len()).map(|ix| Elem::Jump { bar, ix }));
        }
        if (bar, s.bar_len(bar)) <= r.b {
            out.push(Elem::Barline { bar });
        }
    }
    out
}

/// Something of the whole score, copied by itself.
#[derive(Clone)]
pub enum Shared {
    Tempo(Tempo),
    Rehearsal(Rehearsal),
    Jump(Jump),
    /// Kind, repeats before it, and whether a repeat starts after it.
    Barline(Barline, u8, bool),
}
/// The parts of a clip that only exist when single things were copied.
#[derive(Clone, Default)]
pub struct Picked {
    /// Where the first thing stood in its bar.
    pub lead: Tick,
    /// Staff in the clip, voice, position.
    lyrics: Vec<(usize, usize, Tick, Lyric)>,
    graces: Vec<(usize, usize, Tick, Vec<Grace>)>,
    similes: Vec<(usize, Tick)>,
    /// Bars after the first one, and the position in the bar.
    shared: Vec<(usize, Tick, Shared)>,
    /// Lines for the whole score.
    lines: Vec<(Tick, Tick, Span)>,
}

impl Picked {
    /// Without what belongs to every staff.
    pub fn only_staff(mut self) -> Picked {
        self.shared.clear();
        self.lines.clear();
        self
    }
    /// For a place inside a bar, where bar lines and endings make no sense.
    pub fn without_bars(mut self) -> Picked {
        self.shared.retain(|x| !matches!(x.2, Shared::Barline(..)));
        self.lines.retain(|x| x.2.kind != SpanKind::Volta);
        self
    }
}

impl Score {
    /// Copy these things and nothing else.
    pub fn copy_items(&self, items: &[Elem]) -> Option<Clip> {
        // Where each bar starts, so long scores stay quick.
        let mut starts = vec![0];
        for b in 0..self.bars.len() {
            starts.push(starts[b] + self.bar_len(b));
        }
        let staff_of = |id: Id| self.staves.iter().position(|x| x.id == id);
        let mut chords: BTreeMap<(usize, usize, usize), HashMap<Id, Vec<usize>>> = BTreeMap::new();
        let mut marks = vec![];
        let mut spans = vec![];
        let mut lines = vec![];
        let (mut lyrics, mut graces, mut similes, mut shared) = (vec![], vec![], vec![], vec![]);
        for e in items {
            match *e {
                Elem::Note { staff, bar, voice, ev, n } => chords.entry((staff, voice, bar)).or_default().entry(ev).or_default().push(n),
                Elem::Rest { staff, bar, voice, ev } => {
                    chords.entry((staff, voice, bar)).or_default().entry(ev).or_default();
                }
                Elem::Lyric { staff, bar, voice, ev, verse } => {
                    if let Some((t, e)) = self.find_event(staff, bar, voice, ev) {
                        lyrics.extend(e.lyrics.iter().filter(|l| l.verse == verse).map(|l| (staff, voice, starts[bar] + t, l.clone())));
                    }
                }
                Elem::Grace { staff, bar, voice, ev } => {
                    if let Some((t, e)) = self.find_event(staff, bar, voice, ev) {
                        graces.push((staff, voice, starts[bar] + t, e.grace.clone()));
                    }
                }
                Elem::Mark { staff, bar, id } => marks.extend(self.cell(staff, bar).marks.iter().filter(|m| m.id == id).map(|m| (staff, starts[bar] + m.tick, m.clone()))),
                Elem::Span { id } => {
                    for x in self.spans.iter().filter(|x| x.id == id && x.kind != SpanKind::Volta && x.b1 < self.bars.len()) {
                        let (a, b) = (starts[x.b0] + x.t0, starts[x.b1] + x.t1);
                        match staff_of(x.staff) {
                            _ if x.kind.system() => lines.push((a, b, x.clone())),
                            Some(st) => spans.push((st, a, b, x.clone())),
                            None => {}
                        }
                    }
                }
                Elem::BarRest { staff, bar } if self.cell(staff, bar).simile => similes.push((staff, starts[bar])),
                Elem::Tempo { bar, id } => shared.extend(self.bars[bar].tempos.iter().filter(|t| t.id == id).map(|t| (bar, t.tick, Shared::Tempo(t.clone())))),
                Elem::Rehearsal { bar } => shared.extend(self.bars[bar].rehearsal.iter().map(|r| (bar, 0, Shared::Rehearsal(r.clone())))),
                Elem::Jump { bar, ix } => shared.extend(self.bars[bar].jumps.get(ix).map(|j| (bar, 0, Shared::Jump(*j)))),
                Elem::Barline { bar } => {
                    let b = &self.bars[bar];
                    shared.push((bar, 0, Shared::Barline(b.barline, b.repeat_end, self.bars.get(bar + 1).is_some_and(|b| b.repeat_start))));
                }
                _ => {}
            }
        }
        // Notes, with only the chosen ones left in each chord. The rest of a tuplet becomes rests, so it stays whole.
        let mut events: Vec<(usize, usize, Tick, Event)> = vec![];
        for ((staff, voice, bar), want) in &chords {
            let evs = &self.cell(*staff, *bar).voices[*voice];
            let tups: HashSet<Id> = evs.iter().filter(|e| want.contains_key(&e.id)).filter_map(|e| e.tup.map(|t| t.id)).collect();
            let mut t = starts[*bar];
            for e in evs {
                if let Some(heads) = want.get(&e.id) {
                    let notes = e.notes.iter().enumerate().filter(|n| heads.contains(&n.0)).map(|n| n.1.clone()).collect();
                    events.push((*staff, *voice, t, Event { notes, lyrics: vec![], ..e.clone() }));
                } else if e.tup.is_some_and(|x| tups.contains(&x.id)) {
                    events.push((*staff, *voice, t, Event { tup: e.tup, ..Event::rest(e.dur) }));
                }
                t += e.ticks();
            }
        }
        // What was copied, from its first position to its last.
        let staves = || events.iter().map(|x| x.0).chain(marks.iter().map(|x| x.0)).chain(spans.iter().map(|x| x.0)).chain(lyrics.iter().map(|x| x.0)).chain(graces.iter().map(|x| x.0)).chain(similes.iter().map(|x| x.0));
        let from = events.iter().map(|x| (x.2, x.2 + x.3.ticks()));
        let from = from.chain(marks.iter().map(|x| (x.1, x.1 + 1))).chain(spans.iter().map(|x| (x.1, x.2 + 1))).chain(lines.iter().map(|x| (x.0, x.1 + 1)));
        let from = from.chain(lyrics.iter().map(|x| (x.2, x.2 + 1))).chain(graces.iter().map(|x| (x.2, x.2 + 1)));
        let from = from.chain(similes.iter().map(|x| (x.1, x.1 + 1))).chain(shared.iter().map(|x| (starts[x.0] + x.1, starts[x.0] + x.1 + 1)));
        let (start, end) = from.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
        let (first, n) = staves().fold((usize::MAX, 0), |a, b| (a.0.min(b), a.1.max(b)));
        let first = first.min(self.staves.len() - 1);
        let (bar, lead) = self.locate(start)?;
        let mut out = vec![ClipStaff::default(); n.saturating_sub(first) + 1];
        events.into_iter().for_each(|(s, v, t, e)| out[s - first].events.push((v, t - start, e)));
        marks.into_iter().for_each(|(s, t, m)| out[s - first].marks.push((t - start, m)));
        spans.into_iter().for_each(|(s, a, b, x)| out[s - first].spans.push((a - start, b - start, x)));
        let picked = Picked {
            lead,
            lyrics: lyrics.into_iter().map(|(s, v, t, l)| (s - first, v, t - start, l)).collect(),
            graces: graces.into_iter().map(|(s, v, t, g)| (s - first, v, t - start, g)).collect(),
            similes: similes.into_iter().map(|(s, t)| (s - first, t - start)).collect(),
            shared: shared.into_iter().map(|(b, t, x)| (b - bar, t, x)).collect(),
            lines: lines.into_iter().map(|(a, b, x)| (a - start, b - start, x)).collect(),
        };
        Some(Clip { len: end - start, staves: out, from: self.instr_at(first, bar).abbr.clone(), picked: Some(picked), shared: Picked::default() })
    }
    /// What belongs to every staff in a passage: tempos, rehearsal marks, jumps, special bar
    /// lines, endings and gradual tempo changes.
    pub fn shared_in(&self, r: &Range) -> Picked {
        let mut p = Picked::default();
        let start = self.bar_start(r.a.0) + r.a.1;
        for bar in r.a.0..=r.b.0.min(self.bars.len() - 1) {
            let b = &self.bars[bar];
            let inside = |t: Tick| (bar, t) >= r.a && (bar, t) < r.b;
            let k = bar - r.a.0;
            p.shared.extend(b.tempos.iter().filter(|t| inside(t.tick)).map(|t| (k, t.tick, Shared::Tempo(t.clone()))));
            if inside(0) {
                p.shared.extend(b.rehearsal.iter().map(|x| (k, 0, Shared::Rehearsal(x.clone()))));
                p.shared.extend(b.jumps.iter().map(|x| (k, 0, Shared::Jump(*x))));
            }
            let start = self.bars.get(bar + 1).is_some_and(|b| b.repeat_start);
            if r.a.1 == 0 && (bar, self.bar_len(bar)) <= r.b && (b.barline != Barline::Normal || b.repeat_end > 0 || start) {
                p.shared.push((k, 0, Shared::Barline(b.barline, b.repeat_end, start)));
            }
        }
        for x in self.spans.iter().filter(|x| x.kind.system() && (x.b0, x.t0) >= r.a && (x.b1, x.t1) < r.b && (x.kind != SpanKind::Volta || r.a.1 == 0)) {
            p.lines.push((self.bar_start(x.b0) + x.t0 - start, self.bar_start(x.b1) + x.t1 - start, x.clone()));
        }
        p
    }

    /// The part of pasting that only single things need. Returns what was written and how many
    /// lyrics and grace notes found no note to go with.
    pub fn paste_picked(&mut self, p: &Picked, staff: usize, bar: usize, at: Tick) -> (Vec<Elem>, usize) {
        let mut done = vec![];
        let mut lost = 0;
        // The note at a position: in its own voice, else in any.
        let host = |s: &Score, k: usize, v: usize, t: Tick| {
            let (staff, (bar, tick)) = (staff + k, s.locate(at + t)?);
            if staff >= s.staves.len() {
                return None;
            }
            [v, 0, 1, 2, 3].into_iter().find_map(|voice| {
                let mut x = 0;
                let e = s.cell(staff, bar).voices[voice].iter().find(|e| {
                    x += e.ticks();
                    x - e.ticks() == tick && !e.is_rest()
                })?;
                Some((staff, bar, voice, e.id))
            })
        };
        for (k, t) in &p.similes {
            let Some((b, _)) = self.locate(at + t).filter(|_| staff + k < self.staves.len()) else { continue };
            let from = self.bar_start(b);
            self.clear_range(staff + k, (from, from + self.bar_len(b)), None);
            self.cell_mut(staff + k, b).simile = true;
            done.push(Elem::BarRest { staff: staff + k, bar: b });
        }
        for (k, v, t, l) in &p.lyrics {
            let Some((staff, bar, voice, ev)) = host(self, *k, *v, *t) else {
                lost += 1;
                continue;
            };
            if let Some(e) = self.event_mut(staff, bar, voice, ev) {
                e.lyrics.retain(|x| x.verse != l.verse);
                e.lyrics.push(l.clone());
                e.lyrics.sort_by_key(|l| l.verse);
                done.push(Elem::Lyric { staff, bar, voice, ev, verse: l.verse });
            }
        }
        for (k, v, t, g) in &p.graces {
            let Some((staff, bar, voice, ev)) = host(self, *k, *v, *t) else {
                lost += 1;
                continue;
            };
            if let Some(e) = self.event_mut(staff, bar, voice, ev) {
                e.grace = g.clone();
                done.push(Elem::Grace { staff, bar, voice, ev });
            }
        }
        let top = self.staves[self.source(staff)].id;
        for (a, b, x) in &p.lines {
            if let (Some(a), Some(b)) = (self.locate(at + a), self.locate(at + b)) {
                let id = new_id();
                self.spans.push(Span { id, staff: top, b0: a.0, t0: a.1, b1: b.0, t1: b.1, ..x.clone() });
                done.push(Elem::Span { id });
            }
        }
        for (b, tick, x) in &p.shared {
            let bar = bar + b;
            if bar >= self.bars.len() {
                self.insert_bars(self.bars.len(), bar + 1 - self.bars.len());
            }
            let len = self.bar_len(bar);
            let to = self.bar_mut(bar);
            match x {
                Shared::Tempo(t) => {
                    let tick = (*tick).min(len - 1);
                    let id = new_id();
                    to.tempos.retain(|x| x.tick != tick);
                    to.tempos.push(Tempo { id, tick, ..t.clone() });
                    to.tempos.sort_by_key(|t| t.tick);
                    done.push(Elem::Tempo { bar, id });
                }
                Shared::Rehearsal(r) => {
                    to.rehearsal = Some(r.clone());
                    done.push(Elem::Rehearsal { bar });
                }
                Shared::Jump(j) => {
                    let ix = to.jumps.iter().position(|x| x == j).unwrap_or_else(|| {
                        to.jumps.push(*j);
                        to.jumps.len() - 1
                    });
                    done.push(Elem::Jump { bar, ix });
                }
                Shared::Barline(line, end, start) => {
                    (to.barline, to.repeat_end) = (*line, *end);
                    if bar + 1 < self.bars.len() && self.bars[bar + 1].repeat_start != *start {
                        self.bar_mut(bar + 1).repeat_start = *start;
                    }
                    done.push(Elem::Barline { bar });
                }
            }
        }
        (done, lost)
    }
}

impl App {
    /// The filter in use, as long as nothing else has been selected since.
    fn filtering(&self) -> Option<&Filter> {
        self.filter.as_ref().filter(|f| f.got == self.sel)
    }
    pub fn filter_on(&self, id: &str) -> bool {
        self.filtering().is_some_and(|f| f.voice == Some(id) || f.kinds.iter().any(|k| *k == id))
    }
    pub fn filter_active(&self) -> bool {
        self.filtering().is_some()
    }
    /// "Slurs, Voice 1", for the status line.
    pub fn filter_name(&self) -> Option<String> {
        let f = self.filtering()?;
        let v: Vec<&str> = f.kinds.iter().chain(&f.voice).filter_map(|k| crate::commands::get(k)).map(|c| c.label).collect();
        Some(v.join(", "))
    }
    /// The passage the filters work on: the selection, or the one before filtering.
    pub fn filter_base(&self) -> &Sel {
        self.filtering().map_or(&self.sel, |f| &f.from)
    }
    /// What a filter can choose from.
    fn choices(&self, from: &Sel) -> Vec<(Elem, Facts)> {
        let Some(s) = &self.score else { return vec![] };
        let v = match from {
            Sel::None => vec![],
            Sel::Range(r) if r.a.0 >= s.bars.len() || r.s0 >= s.staves.len() => vec![],
            Sel::Range(r) => everything(s, r),
            Sel::Items(v) => v.clone(),
        };
        v.into_iter().filter_map(|e| Some((e, facts(s, e)?))).collect()
    }
    /// Refresh how many things each filter would leave.
    pub fn count_filters(&mut self) {
        let voice = self.filtering().and_then(|f| f.voice);
        let score = self.score.as_ref().map_or(0, |s| std::sync::Arc::as_ptr(s) as usize);
        let key = (score, self.sel_rev, voice);
        if self.filter_counts.key == Some(key) {
            return;
        }
        let all = self.choices(self.filter_base());
        let scoped: Vec<&(Elem, Facts)> = all.iter().filter(|x| voice.is_none_or(|v| keeps(v, &x.0, &x.1))).collect();
        let by = GROUPS.iter().flat_map(|g| g.1).map(|id| (*id, if is_voice(id) { all.iter().filter(|x| keeps(id, &x.0, &x.1)).count() } else { scoped.iter().filter(|x| keeps(id, &x.0, &x.1)).count() })).collect();
        self.filter_counts = Counts { key: Some(key), by };
    }
    /// Leave only one kind of thing selected. `add` keeps the kinds chosen before as well.
    /// Choosing one that is on turns it off again.
    pub fn apply_filter(&mut self, id: &'static str, add: bool) {
        self.caret = None;
        let mut f = match self.filtering() {
            Some(f) => f.clone(),
            None => Filter { from: self.sel.clone(), got: Sel::None, voice: None, kinds: vec![] },
        };
        if f.from == Sel::None {
            return self.warn("Select a passage first, then choose what to keep.");
        }
        if is_voice(id) {
            f.voice = if f.voice == Some(id) { None } else { Some(id) };
        } else if f.kinds.contains(&id) {
            f.kinds.retain(|k| *k != id);
        } else {
            if !add {
                f.kinds.clear();
            }
            f.kinds.push(id);
        }
        if f.voice.is_none() && f.kinds.is_empty() {
            return self.unfilter();
        }
        let all = self.choices(&f.from);
        let got: Vec<Elem> = all.iter().filter(|(e, x)| f.voice.is_none_or(|v| keeps(v, e, x)) && (f.kinds.is_empty() || f.kinds.iter().any(|k| keeps(k, e, x)))).map(|x| x.0).collect();
        if got.is_empty() {
            let name = crate::commands::get(id).map_or("", |c| c.label);
            return self.warn(&format!("Nothing to keep here: {name}."));
        }
        f.got = Sel::Items(got);
        self.select(f.got.clone());
        self.filter = Some(f);
    }
    /// Back to the whole passage.
    pub fn unfilter(&mut self) {
        if let Some(f) = self.filtering().cloned() {
            self.filter = None;
            self.select(f.from);
            self.prune();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Prefs;

    fn open() -> App {
        let mut a = App::new(Prefs::default(), true);
        a.open_score(crate::sample::sample(), None, true);
        a
    }
    fn staff(a: &App, family: &str) -> usize {
        a.s().staves.iter().position(|x| a.s().player(x.player).unwrap().family == family).unwrap()
    }
    fn bars(a: &mut App, s0: usize, s1: usize, b0: usize, b1: usize) {
        let end = (b1, a.s().bar_len(b1));
        a.caret = None;
        a.select(Sel::Range(Range { s0, s1, a: (b0, 0), b: end }));
    }
    fn items(a: &App) -> Vec<Elem> {
        if let Sel::Items(v) = &a.sel { v.clone() } else { vec![] }
    }
    /// Four quarters in voice 1 of an otherwise empty bar: a chord of three, a single note, a chord of two, a rest.
    fn chords(a: &mut App, st: usize, bar: usize) {
        a.edit("chords", |s| {
            let at = s.bar_start(bar);
            s.clear_range(st, (at, at + s.bar_len(bar)), None);
            let q = |d: &[i32]| Event::new(Dur::new(2, 0), d.iter().map(|d| Note::new(Pitch::from_diatonic(*d, 0))).collect());
            s.cell_mut(st, bar).voices[0] = vec![q(&[28, 30, 32]), q(&[29]), q(&[30, 33]), Event::rest(Dur::new(2, 0))];
        });
    }
    fn heads(a: &App, st: usize, bar: usize) -> Vec<Vec<i32>> {
        a.events(st, bar, 0).iter().map(|e| e.1.notes.iter().map(|n| n.pitch.diatonic()).collect()).collect()
    }

    #[test]
    fn every_filter_has_a_command_and_a_place() {
        let ids: Vec<&str> = GROUPS.iter().flat_map(|g| g.1).copied().collect();
        ids.iter().for_each(|i| assert!(crate::commands::get(i).is_some_and(|c| !c.label.is_empty()), "{i}"));
        for c in crate::commands::all().iter().filter(|c| c.id.starts_with("filter.") && c.id != "filter.off") {
            assert_eq!(ids.iter().filter(|i| **i == c.id).count(), 1, "{}", c.id);
        }
    }
    /// The Sibelius shortcuts, as the keyboard sends them.
    #[test]
    fn shortcuts_reach_their_filters() {
        use eframe::egui::{Key, Modifiers};
        let map = crate::commands::keymap(&Prefs::default());
        let (ca, cas) = (Modifiers { ctrl: true, alt: true, command: true, ..Modifiers::NONE }, Modifiers { ctrl: true, alt: true, shift: true, command: true, ..Modifiers::NONE });
        for (m, k, id) in [(ca, Key::Num1, "filter.s1"), (ca, Key::Num3, "filter.s3"), (cas, Key::B, "filter.sb"), (cas, Key::Num2, "filter.v2"), (ca, Key::F, "pane.filter")] {
            assert_eq!(map.get(&crate::commands::spell(m, k)).copied(), Some(id));
        }
    }
    #[test]
    fn dynamics_paste_without_touching_notes() {
        let mut a = open();
        let (from, to) = (0, staff(&a, "Voice"));
        a.edit("marks", |s| {
            for (bar, tick, t) in [(4, Q, "p"), (5, 0, "ff")] {
                s.cell_mut(from, bar).marks.retain(|_| false);
                s.cell_mut(from, bar).marks.push(Mark { id: new_id(), tick, kind: MarkKind::Dynamic(t.into()), dx: 0.0, dy: 0.0, look: Default::default() });
            }
            s.spans.clear();
        });
        bars(&mut a, from, from, 4, 5);
        a.run("filter.dynamics");
        assert_eq!(items(&a).len(), 2);
        a.run("edit.copy");
        let was: Vec<_> = (6..8).map(|b| a.s().cell(to, b).voices.clone()).collect();
        bars(&mut a, to, to, 6, 7);
        a.run("edit.paste");
        assert_eq!(was, (6..8).map(|b| a.s().cell(to, b).voices.clone()).collect::<Vec<_>>());
        // The beat it stood on is kept when a whole bar is selected.
        let has = |b: usize, t: Tick, d: &str| a.s().cell(to, b).marks.iter().any(|m| m.tick == t && m.kind == MarkKind::Dynamic(d.into()));
        assert!(has(6, Q, "p") && has(7, 0, "ff"));
        assert_eq!(items(&a).len(), 2, "the pasted marks are selected");
    }
    #[test]
    fn a_line_of_a_chord_copies_with_its_rhythm() {
        let mut a = open();
        let st = staff(&a, "Voice");
        chords(&mut a, st, 2);
        for (id, want) in [
            ("filter.s1", vec![vec![32], vec![29], vec![33], vec![]]),
            ("filter.sb", vec![vec![28], vec![29], vec![30], vec![]]),
            ("filter.s2", vec![vec![30], vec![29], vec![30], vec![]]),
        ] {
            bars(&mut a, st, st, 2, 2);
            a.run(id);
            a.run("edit.copy");
            bars(&mut a, 0, 0, 3, 3);
            a.run("edit.paste");
            assert_eq!(heads(&a, 0, 3), want, "{id}");
        }
        crate::edit::check_sums(a.s()).unwrap();
    }
    #[test]
    fn deleting_a_line_keeps_the_others() {
        let mut a = open();
        let st = staff(&a, "Voice");
        for (id, want) in [
            ("filter.d1", vec![vec![28, 30], vec![29], vec![30], vec![]]),
            ("filter.e1", vec![vec![28, 30], vec![], vec![30], vec![]]),
            ("filter.p2", vec![vec![32], vec![29], vec![33], vec![]]),
        ] {
            chords(&mut a, st, 2);
            bars(&mut a, st, st, 2, 2);
            a.run(id);
            a.run("edit.delete");
            assert_eq!(heads(&a, st, 2), want, "{id}");
        }
    }
    #[test]
    fn lyrics_go_under_the_notes_that_are_there() {
        let mut a = open();
        let st = staff(&a, "Voice");
        chords(&mut a, st, 2);
        chords(&mut a, 0, 3);
        a.edit("words", |s| s.cell_mut(st, 2).voices[0].iter_mut().take(3).for_each(|e| e.lyrics = vec![Lyric { text: "la".into(), hyphen: false, verse: 0, look: Default::default() }]));
        bars(&mut a, st, st, 2, 2);
        a.run("filter.lyrics");
        a.run("edit.copy");
        let was = heads(&a, 0, 3);
        bars(&mut a, 0, 0, 3, 3);
        a.run("edit.paste");
        assert_eq!(heads(&a, 0, 3), was);
        assert_eq!(a.events(0, 3, 0).iter().map(|e| e.1.lyrics.len()).collect::<Vec<_>>(), [1, 1, 1, 0]);
    }
    #[test]
    fn a_voice_narrows_and_other_filters_replace() {
        let mut a = open();
        let st = staff(&a, "Voice");
        chords(&mut a, st, 2);
        a.edit("second voice", |s| s.cell_mut(st, 2).voices[1] = vec![Event::new(Dur::new(0, 0), vec![Note::new(Pitch::from_diatonic(25, 0))])]);
        bars(&mut a, st, st, 2, 2);
        let whole = a.sel.clone();
        a.apply_filter("filter.o2", false);
        assert_eq!(items(&a).len(), 1);
        a.apply_filter("filter.o1", false);
        a.apply_filter("filter.notes", false);
        assert_eq!(items(&a).len(), 6);
        a.apply_filter("filter.rests", false);
        assert_eq!(items(&a).len(), 1);
        a.apply_filter("filter.notes", true);
        assert_eq!(items(&a).len(), 7);
        a.run("filter.off");
        assert!(a.sel == whole && !a.filter_active());
    }
    /// Copying what any filter leaves, and pasting it elsewhere, must leave a score that adds up.
    #[test]
    fn everything_copies_and_pastes() {
        for (_, ids) in GROUPS {
            for id in *ids {
                for at in [(4, 0), (5, Q), (11, 0)] {
                    let mut a = open();
                    let n = a.s().staves.len() - 1;
                    bars(&mut a, 0, n, 0, 9);
                    a.run(id);
                    if !a.filter_active() {
                        continue;
                    }
                    let had = items(&a).len();
                    a.run("edit.copy");
                    let at = (at.0.min(a.s().bars.len() - 1), at.1);
                    a.select(Sel::Range(Range { s0: 0, s1: 0, a: at, b: (at.0, a.s().bar_len(at.0)) }));
                    a.run("edit.paste");
                    crate::edit::check_sums(a.s()).unwrap_or_else(|e| panic!("{id}: {e}"));
                    // Rests pasted into an empty bar leave it empty.
                    assert!(had > 0 && (!items(&a).is_empty() || *id == "filter.rests"), "{id}");
                    a.ensure_layout();
                }
            }
        }
    }
}
