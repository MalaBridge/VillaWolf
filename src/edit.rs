//! Every change to the music goes through here. The one rule all of these keep: a voice is
//! either empty or its events exactly fill the bar.

use crate::model::*;
use std::sync::Arc;

/// Split `[from, to)` into note values. Positions count from the bar start, so rests line up
/// with the beats. `notes` allows dotted values and longer steps.
pub fn decompose(from: Tick, to: Tick, ts: TimeSig, notes: bool) -> Vec<Dur> {
    let mut out = vec![];
    let mut p = from;
    let beat = ts.beat();
    while p < to {
        let room = to - p;
        let mut pick = None;
        'find: for b in -1..=7i8 {
            for dots in [1u8, 0] {
                let d = Dur::new(b, dots);
                let t = d.ticks();
                if t > room || (dots == 1 && b >= 7) {
                    continue;
                }
                let ok = if dots == 1 {
                    // Dotted rests only for a compound beat; dotted notes when they finish on a beat.
                    if notes {
                        p % (t / 3 * 2) == 0 || (p + t) % beat == 0
                    } else {
                        ts.compound() && t == beat && p % beat == 0
                    }
                } else if ts.compound() && t > beat / 3 && t < beat * 2 && !notes {
                    p % beat == 0 && t < beat
                } else {
                    p % t == 0
                };
                if ok {
                    pick = Some(d);
                    break 'find;
                }
            }
        }
        // Off the grid: take the largest plain value that fits.
        let d = pick.or_else(|| (0..=7).map(|b| Dur::new(b, 0)).find(|d| d.ticks() <= room));
        match d {
            Some(d) => {
                p += d.ticks();
                out.push(d);
            }
            None => break,
        }
    }
    out
}

pub fn fill_rests(from: Tick, to: Tick, ts: TimeSig) -> Vec<Event> {
    decompose(from, to, ts, false).into_iter().map(Event::rest).collect()
}
/// Rests inside a tuplet, where written time runs `n/m` times faster.
pub fn fill_tup(from: Tick, to: Tick, start: Tick, t: Tup) -> Vec<Event> {
    let f = |x: Tick| (x - start) * t.n as i64 / t.m as i64;
    decompose(f(from), f(to), TimeSig::new(4, 4), false).into_iter().map(|d| Event { tup: Some(t), ..Event::rest(d) }).collect()
}

/// Repeat `e` over several note values, tied together.
pub fn pieces(e: &Event, durs: Vec<Dur>, tie_last: bool) -> Vec<Event> {
    let n = durs.len();
    durs.into_iter()
        .enumerate()
        .map(|(i, dur)| {
            let mut p = e.clone();
            p.dur = dur;
            if i > 0 {
                p.id = new_id();
                p.lyrics.clear();
                p.grace.clear();
                p.art &= art::AT_END;
                p.finger.clear();
                p.arpeggio = false;
            }
            if i + 1 < n {
                p.art &= !art::AT_END;
            }
            for (k, x) in p.notes.iter_mut().enumerate() {
                x.tie = i + 1 < n || (tie_last && e.notes[k].tie);
            }
            p
        })
        .collect()
}

/// Smallest written step outside tuplets, a 128th.
const GRID: Tick = Q / 32;
/// Silence `[a, z)` of a voice. A tuplet that is only partly inside stays, with rests in it.
fn clear_part(ev: &mut Vec<Event>, len: Tick, ts: TimeSig, a: Tick, z: Tick) {
    let (mut a, mut z) = (a, z);
    let mut p = 0;
    let mut i = 0;
    while i < ev.len() {
        let t = ev[i].tup.map(|t| t.id);
        let gs = p;
        let mut j = i;
        while j < ev.len() && (j == i || (t.is_some() && ev[j].tup.map(|x| x.id) == t)) {
            p += ev[j].ticks();
            j += 1;
        }
        if t.is_some() && gs < z && p > a && !(a <= gs && p <= z) {
            let mut q = gs;
            for e in &mut ev[i..j] {
                if q >= a && q < z {
                    *e = Event { id: e.id, tup: e.tup, ..Event::rest(e.dur) };
                }
                q += e.ticks();
            }
            if gs < a {
                a = p.min(z);
            } else {
                z = gs;
            }
        }
        i = j;
    }
    // Edges that come from a tuplet in another voice move to where notes can be written.
    let up = |x: Tick| if x % GRID == 0 { x } else { ((x / (Q / 4) + 1) * (Q / 4)).min(len) };
    let (a, z) = (up(a), up(z));
    if a < z {
        splice(ev, len, ts, a, z, fill_rests(a, z, ts));
    }
}

/// Replace `[a, b)` of a voice with `insert`, which must be exactly that long. Notes that stick
/// out are shortened, holes become rests, and a tuplet is only kept if `insert` belongs to it.
pub fn splice(ev: &mut Vec<Event>, len: Tick, ts: TimeSig, a: Tick, b: Tick, insert: Vec<Event>) {
    if ev.is_empty() {
        *ev = fill_rests(0, len, ts);
    }
    let ins_tup = insert.first().and_then(|e| e.tup).map(|t| t.id).filter(|id| insert.iter().all(|e| e.tup.map(|t| t.id) == Some(*id)));
    let old = std::mem::take(ev);
    let mut before = vec![];
    let mut after = vec![];
    let mut pos = 0;
    let mut i = 0;
    while i < old.len() {
        let mut j = i + 1;
        if let Some(t) = old[i].tup {
            while j < old.len() && old[j].tup.map(|x| x.id) == Some(t.id) {
                j += 1;
            }
        }
        let gs = pos;
        let ge = gs + old[i..j].iter().map(|e| e.ticks()).sum::<Tick>();
        let own = old[i].tup.filter(|t| Some(t.id) == ins_tup);
        if ge <= a {
            before.extend_from_slice(&old[i..j]);
        } else if gs >= b {
            after.extend_from_slice(&old[i..j]);
        } else if let (Some(_), None) = (old[i].tup, own) {
            before.extend(fill_rests(gs, a.max(gs), ts));
            after.extend(fill_rests(b.min(ge), ge, ts));
        } else {
            let mut p = gs;
            for e in &old[i..j] {
                let q = p + e.ticks();
                if q <= a {
                    before.push(e.clone());
                } else if p >= b {
                    after.push(e.clone());
                } else {
                    if p < a {
                        let durs = match own {
                            Some(t) => {
                                let f = |x: Tick| (x - gs) * t.n as i64 / t.m as i64;
                                decompose(f(p), f(a), TimeSig::new(4, 4), true)
                            }
                            None => decompose(p, a, ts, true),
                        };
                        before.extend(pieces(e, durs, false));
                    }
                    if q > b {
                        after.extend(match own {
                            Some(t) => fill_tup(b, q, gs, t),
                            None => fill_rests(b, q, ts),
                        });
                    }
                }
                p = q;
            }
        }
        pos = ge;
        i = j;
    }
    before.extend(insert);
    before.extend(after);
    *ev = before;
}

impl Score {
    /// Turn an absolute position into bar and tick; past the end gives None.
    pub fn locate(&self, abs: Tick) -> Option<(usize, Tick)> {
        let mut t = 0;
        let mut ts = TimeSig::new(4, 4);
        for (i, b) in self.bars.iter().enumerate() {
            if let Some(n) = b.time {
                ts = n;
            }
            let l = b.len.unwrap_or(ts.ticks());
            if abs < t + l {
                return Some((i, abs - t));
            }
            t += l;
        }
        None
    }

    /// The tuplet at a position, with its start and end.
    pub fn tup_at(&self, staff: usize, bar: usize, voice: usize, tick: Tick) -> Option<(Tup, Tick, Tick)> {
        let mut p = 0;
        let v = &self.cell(staff, bar).voices[voice];
        let mut i = 0;
        while i < v.len() {
            let s = p;
            let tup = v[i].tup;
            let mut j = i;
            while j < v.len() && (j == i || (tup.is_some() && v[j].tup.map(|t| t.id) == tup.map(|t| t.id))) {
                p += v[j].ticks();
                j += 1;
            }
            if tick >= s && tick < p {
                return tup.map(|t| (t, s, p));
            }
            i = j;
        }
        None
    }

    /// Write an event at a position, tying over barlines and adding bars at the end if needed.
    /// Returns where it ends and the ids written as (bar, id).
    pub fn put(&mut self, staff: usize, bar: usize, tick: Tick, voice: usize, mut e: Event) -> ((usize, Tick), Vec<(usize, Id)>) {
        // Writing after the last bar adds one.
        if bar >= self.bars.len() {
            self.insert_bars(self.bars.len(), 1);
        }
        let ts = self.time_at(bar);
        let len = self.bar_len(bar);
        if let Some(t) = e.tup {
            // The very shortest values have no exact length in some tuplets, as two 128ths in the
            // time of three. The next longer one that has takes their place.
            while e.dur.ticks() * t.m as i64 % t.n as i64 != 0 && e.dur.base > 0 {
                e.dur = Dur::new(e.dur.base - (e.dur.dots == 0) as i8, 0);
            }
            if let Some((_, gs, ge)) = self.tup_at(staff, bar, voice, tick).filter(|x| x.0.id == t.id) {
                let end = (tick + e.ticks()).min(ge);
                let f = |x: Tick| (x - gs) * t.n as i64 / t.m as i64;
                let evs = if tick + e.ticks() <= ge { vec![e.clone()] } else { pieces(&e, decompose(f(tick), f(end), TimeSig::new(4, 4), true), true) };
                let ids = evs.iter().map(|x| (bar, x.id)).collect();
                splice(&mut self.cell_mut(staff, bar).voices[voice], len, ts, tick, end, evs);
                return (if end >= len { (bar + 1, 0) } else { (bar, end) }, ids);
            }
        }
        // A place that only exists inside a tuplet of another voice.
        let tick = if tick % GRID == 0 { tick } else { tick / (Q / 4) * (Q / 4) };
        let mut e = Event { tup: None, ..e };
        let mut left = e.dur.ticks();
        let (mut bar, mut tick) = (bar, tick);
        let mut ids: Vec<(usize, Id)> = vec![];
        loop {
            if bar >= self.bars.len() {
                self.insert_bars(bar, 1);
            }
            let ts = self.time_at(bar);
            let len = self.bar_len(bar);
            let room = (len - tick).max(0);
            let whole = left <= room;
            let take = left.min(room);
            let evs = if whole && ids.is_empty() {
                vec![e.clone()]
            } else {
                let mut evs = pieces(&e, decompose(tick, tick + take, ts, true), whole);
                if !whole {
                    if let Some(l) = evs.last_mut() {
                        l.notes.iter_mut().for_each(|n| n.tie = true);
                    }
                }
                evs
            };
            ids.extend(evs.iter().map(|x| (bar, x.id)));
            splice(&mut self.cell_mut(staff, bar).voices[voice], len, ts, tick, tick + take, evs);
            left -= take;
            if left <= 0 {
                let end = tick + take;
                return (if end >= len { (bar + 1, 0) } else { (bar, end) }, ids);
            }
            e.id = new_id();
            e.lyrics.clear();
            e.grace.clear();
            e.art = 0;
            e.finger.clear();
            e.moved.clear();
            bar += 1;
            tick = 0;
        }
    }

    /// Start an empty tuplet of `n` × `base` in the time of `m`. Must fit the bar.
    pub fn put_tuplet(&mut self, staff: usize, bar: usize, tick: Tick, voice: usize, n: u16, m: u16, base: i8) -> Result<Tup, String> {
        let t = Tup { id: new_id(), n, m, base };
        let len = self.bar_len(bar);
        if tick + t.total() > len {
            return Err("That tuplet would cross the barline. Start it earlier or pick a shorter note value.".into());
        }
        if self.tup_at(staff, bar, voice, tick).is_some() {
            return Err("There is already a tuplet here. Tuplets inside tuplets aren't supported yet.".into());
        }
        if tick % GRID != 0 {
            return Err("A tuplet can't start between beats here. Move the caret to a beat first.".into());
        }
        let ts = self.time_at(bar);
        let evs = (0..n).map(|_| Event { tup: Some(t), ..Event::rest(Dur::new(base, 0)) }).collect();
        splice(&mut self.cell_mut(staff, bar).voices[voice], len, ts, tick, tick + t.total(), evs);
        Ok(t)
    }

    /// Turn a note into a rest of the same length.
    pub fn silence(&mut self, staff: usize, bar: usize, voice: usize, id: Id) {
        self.hush(staff, bar, voice, id);
        let cell = self.cell_mut(staff, bar);
        if cell.voices[voice].iter().all(|e| e.is_rest() && e.tup.is_none()) {
            cell.voices[voice].clear();
        }
        self.fix_ties(staff);
    }

    /// A rest of the same length, even when it leaves nothing but rests.
    pub fn hush(&mut self, staff: usize, bar: usize, voice: usize, id: Id) {
        if let Some(e) = self.cell_mut(staff, bar).voices[voice].iter_mut().find(|e| e.id == id) {
            *e = Event { id: e.id, tup: e.tup, ..Event::rest(e.dur) };
        }
        self.fix_ties(staff);
    }
    /// Drop ties whose next note no longer has the same pitch.
    pub fn fix_ties(&mut self, staff: usize) {
        let s = self.source(staff);
        for v in 0..4 {
            let mut next: Vec<i32> = vec![];
            for b in (0..self.bars.len()).rev() {
                let evs = &self.staves[s].cells[b].voices[v];
                if evs.is_empty() {
                    next.clear();
                    continue;
                }
                let mut bad = false;
                let mut nx = next.clone();
                for e in evs.iter().rev() {
                    bad |= e.notes.iter().any(|n| n.tie && !nx.contains(&n.pitch.tone()));
                    nx = e.notes.iter().map(|n| n.pitch.tone()).collect();
                }
                if bad {
                    let mut nx = next.clone();
                    for e in Arc::make_mut(&mut self.staves[s].cells[b]).voices[v].iter_mut().rev() {
                        for n in e.notes.iter_mut() {
                            n.tie &= nx.contains(&n.pitch.tone());
                        }
                        nx = e.notes.iter().map(|n| n.pitch.tone()).collect();
                    }
                }
                next = nx;
            }
        }
    }

    // ------------------------------------------------------------ bars

    pub fn insert_bars(&mut self, at: usize, n: usize) {
        let at = at.min(self.bars.len());
        for s in &mut self.staves {
            s.cells.splice(at..at, (0..n).map(|_| Arc::new(Cell::default())));
            if let Some((a, b)) = &mut s.ossia {
                if *a >= at {
                    *a += n;
                }
                if *b > at {
                    *b += n;
                }
            }
        }
        let was_end = at == self.bars.len() && at > 0;
        self.bars.splice(at..at, (0..n).map(|_| Arc::new(Bar::default())));
        if at == 0 && self.bars.len() > n {
            // The opening signatures belong to the first bar.
            let (t, k, m) = (self.bars[n].time, self.bars[n].key, self.bars[n].micro.clone());
            let first = self.bar_mut(0);
            (first.time, first.key, first.micro) = (t, k, m);
            let old = self.bar_mut(n);
            (old.time, old.key, old.micro) = (None, None, None);
        }
        if was_end && self.bars[at - 1].barline == Barline::Final {
            self.bar_mut(at - 1).barline = Barline::Normal;
            self.bar_mut(at + n - 1).barline = Barline::Final;
        }
        for s in &mut self.spans {
            if s.b0 >= at {
                s.b0 += n;
            }
            if s.b1 >= at {
                s.b1 += n;
            }
        }
        self.shift_own(|k| Some(if k >= at { k + n } else { k }));
        for p in self.setups() {
            let to = |k: usize| if k >= at { k + n } else { k };
            for m in [&mut p.breaks, &mut p.whole] {
                *m = std::mem::take(m).into_iter().map(|(k, v)| (to(k), v)).collect();
            }
            p.gaps = std::mem::take(&mut p.gaps).into_iter().map(|(k, v)| (to(k), v)).collect();
            p.edges = std::mem::take(&mut p.edges).into_iter().map(|(k, v)| (to(k), v)).collect();
            p.spread = std::mem::take(&mut p.spread).into_iter().map(to).collect();
            // New bars join the organised ones they are put next to.
            let joins = p.neat.contains(&at) || at > 0 && p.neat.contains(&(at - 1));
            p.neat = std::mem::take(&mut p.neat).into_iter().map(to).chain((at..at + n).filter(|_| joins)).collect();
        }
    }

    fn setups(&mut self) -> impl Iterator<Item = &mut PageSetup> {
        std::iter::once(&mut self.setup).chain(self.parts.iter_mut().map(|p| &mut p.setup))
    }

    pub fn delete_bars(&mut self, a: usize, b: usize) {
        let b = b.min(self.bars.len());
        if a >= b {
            return;
        }
        if b - a == self.bars.len() {
            // Never leave a score without bars.
            self.insert_bars(self.bars.len(), 1);
        }
        let n = b - a;
        let after = b.min(self.bars.len() - 1);
        let (time, key, micro) = (self.time_at(after), self.key_at(after), self.micro_at(after));
        let clefs: Vec<Clef> = (0..self.staves.len()).map(|s| self.clef_at(s, after, 0)).collect();
        let last = b == self.bars.len();
        let last_line = self.bars[b - 1].barline;
        self.bars.drain(a..b);
        for (i, s) in self.staves.iter_mut().enumerate() {
            s.cells.drain(a..b);
            if a == 0 && s.kind != StaffKind::Tab {
                s.clef = clefs[i];
            }
            if let Some((x, y)) = s.ossia {
                let f = |v: usize| if v <= a { v } else { v.saturating_sub(n).max(a) };
                s.ossia = Some((f(x), f(y)));
            }
        }
        self.staves.retain(|s| s.ossia.map_or(true, |(x, y)| x < y));
        if a < self.bars.len() {
            if self.time_at(a) != time || a == 0 {
                self.bar_mut(a).time = Some(time);
            }
            if self.key_at(a) != key || a == 0 {
                self.bar_mut(a).key = Some(key);
            }
            self.start_micro(a, &micro);
        }
        if last && a > 0 {
            self.bar_mut(a - 1).barline = last_line;
        }
        self.spans.retain_mut(|s| {
            if s.b0 >= a && s.b1 < b {
                return false;
            }
            if s.b0 >= a && s.b0 < b {
                (s.b0, s.t0) = (a, 0);
            } else if s.b0 >= b {
                s.b0 -= n;
            }
            if s.b1 >= a && s.b1 < b {
                (s.b1, s.t1) = (a.saturating_sub(1), 0);
            } else if s.b1 >= b {
                s.b1 -= n;
            }
            (s.b0, s.t0) <= (s.b1, s.t1)
        });
        let count = self.bars.len();
        self.spans.retain(|s| s.b0 < count && s.b1 < count);
        self.shift_own(|k| if k < a { Some(k) } else if k >= b { Some(k - n) } else { None });
        for p in self.setups() {
            let to = |k: usize| if k < a { Some(k) } else if k >= b { Some(k - n) } else { None };
            for m in [&mut p.breaks, &mut p.whole] {
                *m = std::mem::take(m).into_iter().filter_map(|(k, v)| Some((to(k)?, v))).collect();
            }
            p.gaps = std::mem::take(&mut p.gaps).into_iter().filter_map(|(k, v)| Some((to(k)?, v))).collect();
            p.edges = std::mem::take(&mut p.edges).into_iter().filter_map(|(k, v)| Some((to(k)?, v))).collect();
            p.neat = std::mem::take(&mut p.neat).into_iter().filter_map(to).collect();
            p.spread = std::mem::take(&mut p.spread).into_iter().filter_map(to).collect();
        }
        for s in 0..self.staves.len() {
            self.fix_ties(s);
        }
    }

    /// Change the metre from `bar` to the next metre change, re-barring the music in between.
    pub fn set_time(&mut self, bar: usize, ts: TimeSig) {
        let end = (bar + 1..self.bars.len()).find(|&b| self.bars[b].time.is_some()).unwrap_or(self.bars.len());
        let old = self.time_at(bar);
        let same = old.ticks() == ts.ticks();
        let empty = (bar..end).all(|b| self.staves.iter().all(|s| s.cells[b].is_blank()));
        if same || empty {
            self.bar_mut(bar).time = Some(ts);
            return;
        }
        let clip = self.copy(0, self.staves.len() - 1, (bar, 0), (end - 1, self.bar_len(end - 1)));
        // Clef and instrument changes stay in the bar they were in.
        for s in &mut self.staves {
            for b in bar..end {
                let c = Arc::make_mut(&mut s.cells[b]);
                c.voices = Default::default();
                c.marks.clear();
                c.clefs.retain(|c| c.tick < ts.ticks());
            }
        }
        self.spans.retain(|s| s.kind.system() || !(s.b0 >= bar && s.b1 < end));
        self.bar_mut(bar).time = Some(ts);
        for b in bar + 1..end {
            if self.bars[b].len.is_some() {
                self.bar_mut(b).len = None;
            }
        }
        let first = self.bar_len(bar);
        let need = 1 + ((clip.len - first).max(0) as usize).div_ceil(ts.ticks() as usize);
        if need > end - bar {
            self.insert_bars(end, need - (end - bar));
        } else if need < end - bar {
            self.delete_bars(bar + need, end);
        }
        self.paste(&clip, 0, bar, 0, false);
    }

    // ------------------------------------------------------------ passages

    /// Copy staves `s0..=s1` between two positions.
    pub fn copy(&self, s0: usize, s1: usize, from: (usize, Tick), to: (usize, Tick)) -> Clip {
        let start = self.bar_start(from.0) + from.1;
        let end = self.bar_start(to.0) + to.1;
        let mut clip = Clip { len: end - start, staves: vec![], from: self.instr_at(s0, from.0).abbr.clone(), picked: None, shared: Default::default() };
        for s in s0..=s1.min(self.staves.len() - 1) {
            let mut cs = ClipStaff::default();
            let mut base = self.bar_start(from.0);
            for b in from.0..=to.0.min(self.bars.len() - 1) {
                // Linked tablature shares its music, so copying it too would double everything.
                if self.staves[s].mirror.is_some() && s > s0 {
                    break;
                }
                let cell = self.cell(s, b);
                for (v, evs) in cell.voices.iter().enumerate() {
                    let mut p = base;
                    for e in evs {
                        if p >= start && p < end {
                            cs.events.push((v, p - start, e.clone()));
                        }
                        p += e.ticks();
                    }
                }
                for m in &cell.marks {
                    let p = base + m.tick;
                    if p >= start && p < end {
                        cs.marks.push((p - start, m.clone()));
                    }
                }
                base += self.bar_len(b);
            }
            cs.linked = self.staves[s].mirror.is_some() && s > s0;
            // Keep each voice together so tuplets stay whole.
            cs.events.sort_by_key(|e| (e.0, e.1));
            let id = self.staves[self.source(s)].id;
            for sp in self.spans.iter().filter(|x| x.staff == id && !x.kind.system() && !cs.linked) {
                let (a, b) = (self.bar_start(sp.b0) + sp.t0, self.bar_start(sp.b1) + sp.t1);
                if a >= start && b < end {
                    cs.spans.push((a - start, b - start, sp.clone()));
                }
            }
            clip.staves.push(cs);
        }
        clip
    }

    /// Paste at a position; music under it is replaced. `cue` pastes small, silent notes.
    pub fn paste(&mut self, clip: &Clip, staff: usize, bar: usize, tick: Tick, cue: bool) {
        if clip.len <= 0 {
            return;
        }
        let at = self.bar_start(bar) + tick;
        while self.locate(at + clip.len - 1).is_none() {
            self.insert_bars(self.bars.len(), 1);
        }
        for (k, cs) in clip.staves.iter().enumerate() {
            let s = staff + k;
            if s >= self.staves.len() {
                break;
            }
            if cs.linked {
                continue;
            }
            // Single things join what is there; a passage takes its place.
            if clip.picked.is_none() {
                self.clear_range(s, (at, at + clip.len), None);
            }
            let mut i = 0;
            while i < cs.events.len() {
                let (v, p, e) = &cs.events[i];
                let mut j = i + 1;
                if let Some(t) = e.tup {
                    while j < cs.events.len() && cs.events[j].0 == *v && cs.events[j].2.tup.map(|x| x.id) == Some(t.id) {
                        j += 1;
                    }
                }
                let Some((b, tk)) = self.locate(at + p) else { break };
                let prep = |e: &Event, tup| Event { id: new_id(), tup, cue: e.cue || cue, ..e.clone() };
                if let Some(t) = e.tup {
                    let nt = Tup { id: new_id(), ..t };
                    let total: Tick = cs.events[i..j].iter().map(|x| x.2.ticks()).sum();
                    let len = self.bar_len(b);
                    // A whole tuplet can't begin at a place that only exists inside another one.
                    let on = if tk % GRID == 0 { tk } else { tk / (Q / 4) * (Q / 4) };
                    if on + total <= len && total == t.total() {
                        let tk = on;
                        let evs = cs.events[i..j].iter().map(|x| prep(&x.2, Some(nt))).collect();
                        let ts = self.time_at(b);
                        splice(&mut self.cell_mut(s, b).voices[*v], len, ts, tk, tk + total, evs);
                    } else {
                        // Part of a tuplet: into a matching one if there is one, else as plain notes.
                        let mut plain = at + p;
                        for x in &cs.events[i..j] {
                            let Some((b, tk)) = self.locate(at + x.1) else { break };
                            match self.tup_at(s, b, *v, tk) {
                                Some((u, ..)) if (u.n, u.m, u.base) == (t.n, t.m, t.base) => {
                                    self.put(s, b, tk, *v, prep(&x.2, Some(u)));
                                }
                                _ => {
                                    if let Some((b, tk)) = self.locate(plain) {
                                        self.put(s, b, tk, *v, prep(&x.2, None));
                                    }
                                    plain += x.2.dur.ticks();
                                }
                            }
                        }
                    }
                } else if !(e.is_rest() && self.cell(s, b).voices[*v].is_empty()) {
                    self.put(s, b, tk, *v, prep(e, None));
                }
                i = j;
            }
            for (p, m) in &cs.marks {
                if let Some((b, tk)) = self.locate(at + p) {
                    crate::act::put_mark(self, s, b, Mark { id: new_id(), tick: tk, ..m.clone() });
                }
            }
            let id = self.staves[self.source(s)].id;
            for (a, b, sp) in &cs.spans {
                if let (Some(x), Some(y)) = (self.locate(at + a), self.locate(at + b)) {
                    if clip.picked.is_some() {
                        self.spans.retain(|o| (o.staff, o.kind, o.voice, o.b0, o.t0) != (id, sp.kind, sp.voice, x.0, x.1));
                    }
                    self.spans.push(Span { id: new_id(), staff: id, b0: x.0, t0: x.1, b1: y.0, t1: y.1, ..sp.clone() });
                }
            }
            self.tidy(s, at, at + clip.len);
            self.fix_ties(s);
        }
        if cue && !clip.from.is_empty() {
            let m = Mark { id: new_id(), tick, kind: MarkKind::Text(format!("({})", clip.from), TextStyle::Technique), dx: 0.0, dy: 0.0, look: Default::default() };
            self.cell_mut(staff, bar).marks.push(m);
        }
    }

    /// Voices that hold nothing but rests go back to being empty.
    fn tidy(&mut self, staff: usize, a: Tick, b: Tick) {
        let Some(x) = self.locate(a) else { return };
        let end = self.locate(b - 1).map_or(self.bars.len() - 1, |y| y.0);
        for bar in x.0..=end {
            for v in 0..4 {
                let evs = &self.cell(staff, bar).voices[v];
                if !evs.is_empty() && evs.iter().all(|e| e.is_rest() && e.art == 0 && !e.hidden) {
                    self.cell_mut(staff, bar).voices[v].clear();
                }
            }
        }
    }

    /// Clear music, marks and lines in an absolute range of one staff.
    pub fn clear_range(&mut self, staff: usize, r: (Tick, Tick), voices: Option<&[usize]>) {
        let mut base = 0;
        let mut starts = Vec::with_capacity(self.bars.len());
        for b in 0..self.bars.len() {
            starts.push(base);
            let len = self.bar_len(b);
            let (a, z) = ((r.0 - base).max(0), (r.1 - base).min(len));
            base += len;
            if a >= z {
                continue;
            }
            let ts = self.time_at(b);
            let cell = self.cell(staff, b);
            if cell.voices.iter().all(|v| v.is_empty()) && cell.marks.is_empty() && !cell.simile {
                continue;
            }
            let cell = self.cell_mut(staff, b);
            for v in 0..4 {
                if cell.voices[v].is_empty() || voices.map_or(false, |vs| !vs.contains(&v)) {
                    continue;
                }
                if a == 0 && z == len {
                    cell.voices[v].clear();
                } else {
                    clear_part(&mut cell.voices[v], len, ts, a, z);
                }
            }
            cell.marks.retain(|m| m.tick < a || m.tick >= z);
            cell.simile = false;
        }
        let id = self.staves[self.source(staff)].id;
        self.spans.retain(|s| s.staff != id || s.kind.system() || !(starts[s.b0] + s.t0 >= r.0 && starts[s.b1] + s.t1 < r.1));
        self.tidy(staff, r.0, r.1);
        self.fix_ties(staff);
    }

    // ------------------------------------------------------------ players

    /// Add a player with its staves, in family order. Returns the player's id.
    pub fn add_player(&mut self, def: &Def) -> Id {
        let id = new_id();
        let fam = |f: &str| FAMILIES.iter().position(|x| *x == f).unwrap_or(99);
        let at = self.players.iter().position(|p| fam(&p.family) > fam(def.family)).unwrap_or(self.players.len());
        let staff_at = self.players.get(at).and_then(|p| self.staves.iter().position(|s| s.player == p.id)).unwrap_or(self.staves.len());
        self.players.insert(at, Player { id, instr: def.instrument(), family: def.family.into(), volume: 1.0, pan: 0.0, mute: false, solo: false, loba: String::new() });
        let blank = Arc::new(Cell::default());
        let mut first = None;
        for (i, c) in def.clefs.iter().enumerate() {
            let sid = new_id();
            let kind = match c {
                Clef::Tab => StaffKind::Tab,
                Clef::Percussion => StaffKind::Percussion,
                _ => StaffKind::Standard,
            };
            let tuning = match kind {
                StaffKind::Tab => open_strings(def.key).unwrap_or(&GUITAR_TUNING).to_vec(),
                _ => vec![],
            };
            let lines = match kind {
                StaffKind::Tab => tuning.len() as u8,
                _ if def.key == "snare" => 1,
                _ => 5,
            };
            let mirror = if kind == StaffKind::Tab { first } else { None };
            let st = Staff { id: sid, player: id, kind, lines, clef: *c, tuning, cents: vec![], capo: 0, ring: false, tune_text: Default::default(), mirror, size: 1.0, ossia: None, hidden: false, extra_gap: 0.0, cells: vec![blank.clone(); self.bars.len()] };
            first = first.or(Some(sid));
            self.staves.insert(staff_at + i, st);
        }
        let name = def.instrument().name;
        let same = self.parts.iter().filter(|p| p.name.starts_with(&name)).count();
        let name = if same > 0 { format!("{name} {}", same + 1) } else { name };
        self.parts.push(Part { id: new_id(), name, players: vec![id], setup: part_setup(&self.setup), own: Default::default() });
        let order: Vec<Id> = self.players.iter().map(|p| p.id).collect();
        self.parts.sort_by_key(|p| p.players.first().and_then(|x| order.iter().position(|o| o == x)));
        id
    }

    /// The notation staff and the tablature staff of a player with frets.
    fn fret_staves(&self, player: Id) -> (Option<usize>, Option<usize>) {
        let find = |k: StaffKind| self.staves.iter().position(|s| s.player == player && s.kind == k && s.ossia.is_none());
        (find(StaffKind::Standard), find(StaffKind::Tab))
    }
    /// What a fretted instrument shows now; none for other instruments.
    pub fn fret_view(&self, player: Id) -> Option<FretView> {
        let shown = |i: Option<usize>| i.is_some_and(|i| !self.staves[i].hidden);
        let (n, t) = self.fret_staves(player);
        if t.is_none() && open_strings(&self.player(player)?.instr.key).is_none() {
            return None;
        }
        Some(match (shown(n), shown(t)) {
            (true, true) => FretView::Both,
            (false, true) => FretView::Tab,
            _ => FretView::Notation,
        })
    }
    /// Show notation, tablature or both. A staff that isn't there yet is made, linked to the other.
    pub fn set_fret_view(&mut self, player: Id, v: FretView) {
        if self.fret_view(player).is_none() {
            return;
        }
        let (mut n, mut t) = self.fret_staves(player);
        if let (Some(i), None, true) = (n, t, v != FretView::Notation) {
            let key = &self.player(player).expect("asked above").instr.key;
            let tuning = open_strings(key).unwrap_or(&GUITAR_TUNING).to_vec();
            let st = Staff { id: new_id(), kind: StaffKind::Tab, lines: tuning.len() as u8, clef: Clef::Tab, tuning, mirror: Some(self.staves[i].id), hidden: false, extra_gap: 0.0, cells: vec![Arc::new(Cell::default()); self.bars.len()], ..self.staves[i].clone() };
            self.staves.insert(i + 1, st);
            t = Some(i + 1);
        }
        if let (None, Some(i), true) = (n, t, v != FretView::Tab) {
            // The music moves to the new staff, and the tablature mirrors it from now on.
            let bass = self.staves[i].tuning.iter().min().is_some_and(|m| *m < 36);
            let id = new_id();
            let old = self.staves[i].id;
            let cells = std::mem::replace(&mut self.staves[i].cells, vec![Arc::new(Cell::default()); self.bars.len()]);
            let st = Staff { id, kind: StaffKind::Standard, lines: 5, clef: if bass { Clef::Bass } else { Clef::Treble }, tuning: vec![], mirror: None, hidden: false, cells, ..self.staves[i].clone() };
            self.staves[i].mirror = Some(id);
            self.staves.insert(i, st);
            self.spans.iter_mut().filter(|x| x.staff == old).for_each(|x| x.staff = id);
            // Guitar and bass are written an octave above their sound.
            let p = self.players.iter_mut().find(|p| p.id == player).expect("asked above");
            if p.instr.trans == (0, 0) && p.instr.key != "ukulele" {
                p.instr.trans = (-7, -12);
            }
            (n, t) = (Some(i), Some(i + 1));
        }
        if let Some(i) = n {
            self.staves[i].hidden = v == FretView::Tab;
        }
        if let Some(i) = t {
            self.staves[i].hidden = v == FretView::Notation;
        }
    }

    pub fn remove_player(&mut self, id: Id) {
        let gone: Vec<Id> = self.staves.iter().filter(|s| s.player == id).map(|s| s.id).collect();
        self.staves.retain(|s| s.player != id);
        self.players.retain(|p| p.id != id);
        self.spans.retain(|s| s.kind.system() || !gone.contains(&s.staff));
        if let Some(first) = self.staves.first().map(|s| s.id) {
            for s in self.spans.iter_mut().filter(|s| gone.contains(&s.staff)) {
                s.staff = first;
            }
        }
        for p in &mut self.parts {
            p.players.retain(|x| *x != id);
        }
        self.parts.retain(|p| !p.players.is_empty());
    }

    pub fn move_player(&mut self, id: Id, up: bool) {
        let Some(i) = self.players.iter().position(|p| p.id == id) else { return };
        let j = if up { i.wrapping_sub(1) } else { i + 1 };
        if j >= self.players.len() {
            return;
        }
        self.players.swap(i, j);
        let order: Vec<Id> = self.players.iter().map(|p| p.id).collect();
        self.staves.sort_by_key(|s| order.iter().position(|o| *o == s.player));
    }

    /// Add a small staff above `staff` for an alternative version of some bars, starting with a
    /// copy of the music that is there.
    pub fn add_ossia(&mut self, staff: usize, a: usize, b: usize) {
        let src = self.source(staff);
        let mut st = self.staves[src].clone();
        st.id = new_id();
        st.size = 0.72;
        st.ossia = Some((a, b));
        st.clef = self.clef_at(src, a, 0);
        for (i, c) in st.cells.iter_mut().enumerate() {
            if i < a || i >= b {
                *c = Arc::new(Cell::default());
            } else {
                let c = Arc::make_mut(c);
                c.instr = None;
                for e in c.voices.iter_mut().flatten() {
                    e.id = new_id();
                    e.lyrics.clear();
                }
                c.marks.iter_mut().for_each(|m| m.id = new_id());
            }
        }
        self.staves.insert(src, st);
    }

    /// Transpose every note in an absolute range by staff steps and semitones.
    pub fn transpose_range(&mut self, staves: &[usize], from: Tick, to: Tick, d: i32, c: i32) {
        let mut done = vec![];
        for &s in staves {
            let src = self.source(s);
            if done.contains(&src) || self.staves[src].kind == StaffKind::Percussion {
                continue;
            }
            done.push(src);
            let mut base = 0;
            for b in 0..self.bars.len() {
                let len = self.bar_len(b);
                if base < to && base + len > from && !self.staves[src].cells[b].is_silent() {
                    for v in &mut self.cell_mut(src, b).voices {
                        let mut p = base;
                        for e in v {
                            if p >= from && p < to {
                                for n in e.notes.iter_mut().chain(e.grace.iter_mut().flat_map(|g| g.notes.iter_mut())) {
                                    n.pitch = n.pitch.transpose(d, c);
                                    n.string = None;
                                }
                            }
                            p += e.ticks();
                        }
                    }
                }
                base += len;
            }
            self.fix_ties(src);
        }
    }

    /// Make a stand-alone score from one part.
    pub fn extract(&self, part: &Part) -> Score {
        let mut s = self.clone();
        s.players.retain(|p| part.players.contains(&p.id));
        let ids: Vec<Id> = s.players.iter().map(|p| p.id).collect();
        s.staves.retain(|x| ids.contains(&x.player));
        let keep: Vec<Id> = s.staves.iter().map(|x| x.id).collect();
        let first = keep.first().copied().unwrap_or(0);
        s.spans.retain(|x| x.kind.system() || keep.contains(&x.staff));
        s.spans.iter_mut().filter(|x| !keep.contains(&x.staff)).for_each(|x| x.staff = first);
        s.setup = part.setup.clone();
        s.parts = vec![Part { own: Default::default(), ..part.clone() }];
        s.placed = None;
        if s.meta.subtitle.is_empty() {
            s.meta.subtitle = part.name.clone();
        }
        s
    }
}

/// How a new part is set up: no staff names, rests gathered into multi-bar rests.
pub fn part_setup(full: &PageSetup) -> PageSetup {
    PageSetup { names_first: Names::None, names_next: Names::None, multirest: true, w: full.w.min(full.h), h: full.w.max(full.h), ..PageSetup::default() }
}

#[derive(Clone, Default)]
pub struct ClipStaff {
    pub events: Vec<(usize, Tick, Event)>,
    pub marks: Vec<(Tick, Mark)>,
    pub spans: Vec<(Tick, Tick, Span)>,
    /// A linked tablature row: its music travels with the staff it mirrors.
    pub linked: bool,
}
/// A copied passage.
#[derive(Clone, Default)]
pub struct Clip {
    pub len: Tick,
    pub staves: Vec<ClipStaff>,
    pub from: String,
    /// Set when single things were copied instead of a whole passage.
    pub picked: Option<crate::filter::Picked>,
    /// What belongs to the whole system, when the passage took in every staff.
    pub shared: crate::filter::Picked,
}

/// New blank score.
pub fn blank(title: &str, composer: &str, players: &[&str], bars: usize, ts: TimeSig, key: i8, bpm: f32) -> Score {
    let mut s = Score {
        recording: Default::default(),
        meta: Meta { title: title.into(), composer: composer.into(), ..Default::default() },
        players: vec![],
        staves: vec![],
        bars: (0..bars.max(1)).map(|_| Arc::new(Bar::default())).collect(),
        spans: vec![],
        setup: PageSetup::default(),
        style: Style::default(),
        parts: vec![],
        concert: false,
        placed: None,
    };
    let b = s.bar_mut(0);
    b.time = Some(ts);
    b.key = Some(key);
    b.tempos.push(Tempo { id: new_id(), tick: 0, text: String::new(), bpm, beat: Dur::new(2, ts.compound() as u8), show_bpm: true, capsule: false, dx: 0.0, dy: 0.0, look: Default::default() });
    let n = s.bars.len();
    s.bar_mut(n - 1).barline = Barline::Final;
    for p in players {
        if let Some(d) = def(p) {
            s.add_player(d);
        }
    }
    // "Cornet in Bb 1", "Cornet in Bb 2" when several players share an instrument.
    let names: Vec<String> = s.players.iter().map(|p| p.instr.name.clone()).collect();
    for i in 0..names.len() {
        if names.iter().filter(|n| **n == names[i]).count() < 2 {
            continue;
        }
        let nth = names[..=i].iter().filter(|n| **n == names[i]).count();
        let p = &mut s.players[i];
        p.instr.name = format!("{} {nth}", p.instr.name);
        p.instr.abbr = format!("{} {nth}", p.instr.abbr);
        let (id, name) = (p.id, p.instr.name.clone());
        s.parts.iter_mut().filter(|x| x.players == [id]).for_each(|x| x.name = name.clone());
    }
    s.setup.staff_mm = staff_size_for(s.staves.len());
    s
}
/// A staff height, in mm, that keeps a score of this many staves on the page.
pub fn staff_size_for(staves: usize) -> f32 {
    match staves {
        0..=4 => 7.0,
        5..=8 => 6.0,
        9..=14 => 5.0,
        15..=20 => 4.2,
        _ => 3.6,
    }
}

/// Every note, rest and tuplet must add up. Returns the first problem, in plain words.
pub fn check_sums(s: &Score) -> Result<(), String> {
    for (i, st) in s.staves.iter().enumerate() {
        if st.cells.len() != s.bars.len() {
            return Err(format!("staff {} has {} bars, the score has {}", i + 1, st.cells.len(), s.bars.len()));
        }
        for (b, c) in st.cells.iter().enumerate() {
            for (v, evs) in c.voices.iter().enumerate() {
                let sum: Tick = evs.iter().map(|e| e.ticks()).sum();
                if !evs.is_empty() && sum != s.bar_len(b) {
                    return Err(format!("staff {}, bar {}, voice {}: {:.3} beats instead of {:.3}", i + 1, b + 1, v + 1, sum as f64 / Q as f64, s.bar_len(b) as f64 / Q as f64));
                }
            }
        }
    }
    Ok(())
}
