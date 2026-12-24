//! Reads the score the way a copyist would and lists what a player might stumble over.
//! Findings are advice: nothing is ever changed or blocked.

use crate::draw::Elem;
use crate::model::*;
use crate::staffdraw::{bar_number, tab_frets};
use std::collections::BTreeMap;

/// Words, place, and whether it is likely a real mistake.
pub fn check(s: &Score) -> Vec<(String, Elem, bool)> {
    let mut out = vec![];
    let start = |b: usize| bar_number(s, b);
    for (staff, st) in s.staves.iter().enumerate() {
        if st.mirror.is_some() {
            continue;
        }
        let who = &s.player_of(staff).instr.name;
        // One line per bar and kind is enough; a wall of findings helps nobody.
        let mut range: BTreeMap<bool, (usize, Elem, usize)> = BTreeMap::new();
        let mut ins = &s.player_of(staff).instr;
        let mut open_word: Option<(usize, Elem)> = None;
        for bar in 0..s.bars.len() {
            let c = &st.cells[bar];
            if let Some(i) = &c.instr {
                ins = i;
            }
            let len = s.bar_len(bar);
            let place = |t: Tick| format!("bar {}, beat {}", start(bar), crate::app::fmt_beat(t, s.time_at(bar)));
            for (voice, evs) in c.voices.iter().enumerate() {
                let mut t = 0;
                for e in evs {
                    let el = |n: usize| if e.is_rest() { Elem::Rest { staff, bar, voice, ev: e.id } } else { Elem::Note { staff, bar, voice, ev: e.id, n } };
                    if ins.program != 128 {
                        // Rhythm notation has no pitch that could be out of range.
                        for (n, x) in e.notes.iter().enumerate().filter(|_| e.slash == Slash::No) {
                            let m = x.pitch.midi();
                            let high = m > ins.hi as i32;
                            if high || m < ins.lo as i32 {
                                let r = range.entry(high).or_insert((0, el(n), bar));
                                r.0 += 1;
                            }
                        }
                    }
                    for w in e.notes.windows(2) {
                        if w[0].pitch == w[1].pitch && w[0].head == w[1].head {
                            out.push((format!("{who}, {}: the same note appears twice in one chord.", place(t)), el(1), true));
                        }
                    }
                    if voice == 0 {
                        for l in e.lyrics.iter().filter(|l| l.verse == 0) {
                            open_word = l.hyphen.then(|| (bar, el(0)));
                        }
                    }
                    if st.kind == StaffKind::Tab || s.staves.iter().any(|x| x.mirror == Some(st.id) && x.kind == StaffKind::Tab) {
                        let tuning = s.staves.iter().find(|x| x.kind == StaffKind::Tab && (x.id == st.id || x.mirror == Some(st.id))).unwrap().tuning.clone();
                        let fr = tab_frets(&e.notes, &tuning);
                        let held: Vec<i32> = fr.iter().map(|f| f.2).filter(|f| *f > 0).collect();
                        let span = held.iter().max().unwrap_or(&0) - held.iter().min().unwrap_or(&0);
                        if e.notes.len() > tuning.len() || fr.iter().any(|f| f.2 < 0) {
                            out.push((format!("{who}, {}: this chord can't be played on {} strings.", place(t), tuning.len()), el(0), true));
                        } else if span > 5 {
                            out.push((format!("{who}, {}: a stretch of {span} frets. Try other strings.", place(t)), el(0), false));
                        }
                    }
                    t += e.ticks();
                }
                if !evs.is_empty() && t != len {
                    out.push((format!("{who}, bar {}: the note values don't fill the bar.", start(bar)), Elem::BarRest { staff, bar }, true));
                }
            }
        }
        for (high, (n, e, bar)) in range {
            let much = if n == 1 { "a note is".into() } else { format!("{n} notes are") };
            out.push((format!("{who}: {much} {} the usual range, first in bar {}.", if high { "above" } else { "below" }, start(bar)), e, false));
        }
        if let Some((bar, e)) = open_word {
            out.push((format!("{who}, bar {}: the last word ends with a hyphen.", start(bar)), e, false));
        }
    }
    for x in &s.spans {
        if (x.b1, x.t1) < (x.b0, x.t0) {
            out.push((format!("Bar {}: a line ends before it begins.", start(x.b0)), Elem::Span { id: x.id }, true));
        }
    }
    // Repeats and jumps that lead nowhere.
    let has = |j: Jump| s.bars.iter().any(|b| b.jumps.contains(&j));
    let mut open = false;
    for (bar, b) in s.bars.iter().enumerate() {
        if b.repeat_start && open {
            out.push((format!("Bar {}: a repeat starts before the one before it has ended.", start(bar)), Elem::Barline { bar: bar.max(1) - 1 }, true));
        }
        open |= b.repeat_start;
        if b.repeat_end > 0 {
            open = false;
        }
        for (ix, j) in b.jumps.iter().enumerate() {
            let lost = match j {
                Jump::DalSegno | Jump::DalSegnoFine | Jump::DalSegnoCoda if !has(Jump::Segno) => "there is no Segno to go back to",
                Jump::DaCapoCoda | Jump::DalSegnoCoda if !has(Jump::ToCoda) => "nothing says “To Coda”",
                Jump::DaCapoFine | Jump::DalSegnoFine if !has(Jump::Fine) => "there is no Fine to stop at",
                Jump::ToCoda if !has(Jump::Coda) => "there is no Coda sign",
                _ => continue,
            };
            out.push((format!("Bar {}: {}, but {lost}.", start(bar), j.text()), Elem::Jump { bar, ix }, true));
        }
    }
    if open {
        let bar = s.bars.iter().rposition(|b| b.repeat_start).unwrap();
        out.push((format!("Bar {}: this repeat is never closed.", start(bar)), Elem::Barline { bar: bar.max(1) - 1 }, true));
    }
    out.sort_by_key(|o| !o.2);
    out
}
