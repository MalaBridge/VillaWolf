//! How strings behave when they are played: what rings on and until when, which notes the left hand
//! makes by itself, how far the pitch is pulled. Works on the notes `perform` has laid out.

use crate::model::*;
use crate::perform::Hit;

/// Colour of a plucked note.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tone {
    #[default]
    Plain,
    Mute,
    /// No pitch left, only the touch of the string.
    Dead,
    Harmonic,
    Slap,
    Pop,
    Tap,
    /// Near the bridge.
    Bright,
    /// Over the fingerboard.
    Dark,
    /// The wood, not a string.
    Knock,
}
/// How a note begins on a string that already sounds.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Join {
    /// Plucked anew.
    #[default]
    No,
    Hammer,
    Slide,
}

/// One written note on a string. A tied note is another touch of the same hit.
pub struct Touch {
    pub hit: usize,
    pub string: u8,
    pub a: f64,
    pub z: f64,
    pub note: Note,
    /// The slide is a glissando line, which takes most of the note.
    pub long: bool,
    pub whammy: Curve,
    pub damp: bool,
    /// Rings on, at most to here.
    pub ring: Option<f64>,
    pub cents: i16,
}

/// What a word asks for, or `Plain` where it ends such a wish.
pub fn tone_of(words: &str) -> Option<Tone> {
    let t = words.to_lowercase();
    let has = |l: &[&str]| l.iter().any(|w| t.contains(w));
    Some(if has(&["ord.", "ordin", "nat.", "natural", "norm"]) {
        Tone::Plain
    } else if has(&["pont", "metallic"]) {
        Tone::Bright
    } else if has(&["tasto", "flaut", "dolce", "sulla tast"]) {
        Tone::Dark
    } else if has(&["pizz", "tambora"]) {
        Tone::Mute
    } else if has(&["tamburo"]) {
        Tone::Dead
    } else {
        return None;
    })
}

/// The note of the next chord that a sliding note `i` goes to: the same one from below when both
/// chords are as large, else the nearest.
pub fn goal(from: &[Note], i: usize, to: &[Note]) -> Option<usize> {
    if from.len() == to.len() {
        return Some(i);
    }
    let m = from.get(i)?.pitch.midi();
    (0..to.len()).min_by_key(|j| (to[*j].pitch.midi() - m).abs())
}
impl Score {
    /// A slide stays on its string: gives the note it goes to the same one where that can be
    /// played, or finds another string for both.
    pub fn same_string(&mut self, (staff, bar, voice, id): (usize, usize, usize, Id)) {
        let Some(tab) = self.tab_of(staff) else { return };
        let open = self.staves[tab].open();
        let Some((t, e)) = self.find_event(staff, bar, voice, id).map(|x| (x.0, x.1.clone())) else { return };
        if e.notes.iter().all(|n| n.slide == Slide::No) {
            return;
        }
        let mut next = None;
        'all: for b in bar..(bar + 2).min(self.bars.len()) {
            let mut at = 0;
            for x in &self.cell(staff, b).voices[voice] {
                if (b, at) > (bar, t) {
                    next = Some((b, x.clone()));
                    break 'all;
                }
                at += x.ticks();
            }
        }
        let Some((b, x)) = next.filter(|x| !x.1.is_rest()) else { return };
        let (here, there) = (crate::staffdraw::tab_frets(&e.notes, &open), crate::staffdraw::tab_frets(&x.notes, &open));
        let pairs: Vec<(usize, usize)> = (0..e.notes.len()).filter(|i| e.notes[*i].slide != Slide::No).filter_map(|i| Some((i, goal(&e.notes, i, &x.notes)?))).collect();
        // Strings that the rest of the two chords needs.
        let mut used: Vec<u8> = here.iter().filter(|f| !pairs.iter().any(|p| p.0 == f.0)).chain(there.iter().filter(|f| !pairs.iter().any(|p| p.1 == f.0))).map(|f| f.1).collect();
        let mut set = vec![];
        for (i, j) in pairs {
            let frets = |s: u8| [&e.notes[i], &x.notes[j]].map(|n| n.pitch.midi() - open[s as usize] as i32);
            let fits = |s: &u8| !used.contains(s) && frets(*s).iter().all(|f| (0..=24).contains(f));
            let own = here.iter().find(|f| f.0 == i).map(|f| f.1).filter(fits);
            if let Some(s) = own.or_else(|| (0..open.len() as u8).filter(fits).min_by_key(|s| frets(*s).into_iter().max())) {
                used.push(s);
                set.push((i, j, s));
            }
        }
        for (i, j, s) in set {
            if let Some(n) = self.event_mut(staff, bar, voice, id).and_then(|e| e.notes.get_mut(i)) {
                n.string = Some(s);
            }
            if let Some(n) = self.event_mut(staff, b, voice, x.id).and_then(|e| e.notes.get_mut(j)) {
                n.string = Some(s);
            }
        }
    }
    /// Take away the slur of hammer-ons and pull-offs that begins at a note, over all the notes it
    /// covers. On tablature every string has its own slur, on the notation one stands for the chord.
    pub fn unslur(&mut self, (staff, bar, voice, id): (usize, usize, usize, Id), n: usize, tab: bool) -> bool {
        let open = self.tab_of(staff).map(|t| self.staves[t].open()).unwrap_or_default();
        let on = |e: &Event| -> Vec<(usize, u8)> {
            if open.is_empty() { (0..e.notes.len()).map(|i| (i, i as u8)).collect() } else { crate::staffdraw::tab_frets(&e.notes, &open).into_iter().map(|f| (f.0, f.1)).collect() }
        };
        let Some((t, first)) = self.find_event(staff, bar, voice, id) else { return false };
        let mut held: Vec<u8> = on(first).into_iter().filter(|f| first.notes[f.0].hopo && (!tab || f.0 == n)).map(|f| f.1).collect();
        let mut off: Vec<(usize, Id, Vec<usize>)> = vec![];
        for b in bar..self.bars.len() {
            let mut at = 0;
            for e in &self.cell(staff, b).voices[voice] {
                if (b, at) >= (bar, t) && !held.is_empty() {
                    let mine: Vec<(usize, u8)> = on(e).into_iter().filter(|f| held.contains(&f.1) && e.notes[f.0].hopo).collect();
                    held = mine.iter().map(|f| f.1).collect();
                    off.push((b, e.id, mine.into_iter().map(|f| f.0).collect()));
                }
                at += e.ticks();
            }
            if held.is_empty() || at == 0 {
                break;
            }
        }
        let any = off.iter().any(|x| !x.2.is_empty());
        for (b, id, notes) in off {
            if let Some(e) = self.event_mut(staff, b, voice, id) {
                notes.iter().for_each(|i| e.notes[*i].hopo = false);
                if !notes.is_empty() {
                    e.moved.retain(|k, _| !k.starts_with("hopo"));
                }
            }
        }
        any
    }
}

/// Joins, lengthens and bends the notes of one staff.
pub fn play(hits: &mut [Hit], list: &mut [Touch], stops: &[f64]) {
    // A slide takes its string along, wherever the tablature shows the note it goes to.
    list.sort_by(|x, y| x.a.total_cmp(&y.a));
    for i in 0..list.len() {
        let (a, z, string, m) = (list[i].a, list[i].z, list[i].string, list[i].note.pitch.midi());
        if list[i].note.slide == Slide::No {
            continue;
        }
        let after: Vec<usize> = (i + 1..list.len()).filter(|&j| list[j].a > a + 0.01 && list[j].a < z + 0.03).collect();
        if !after.iter().any(|&j| list[j].string == string) {
            if let Some(j) = after.into_iter().min_by_key(|&j| (list[j].note.pitch.midi() - m).abs()) {
                list[j].string = string;
            }
        }
    }
    list.sort_by(|x, y| x.string.cmp(&y.string).then(x.a.total_cmp(&y.a)));
    let damps: Vec<f64> = list.iter().filter(|t| t.damp).map(|t| t.a).chain(stops.iter().copied()).collect();
    // Points of each touch: moment and half steps from the key of its hit.
    let mut bends: Vec<Vec<(f64, f32)>> = vec![];
    for i in 0..list.len() {
        let t = &list[i];
        let next = list.get(i + 1).filter(|n| n.string == t.string);
        // Another voice may play the same string at the same moment; it isn't what comes next.
        let next = next.filter(|n| n.a > t.a + 0.01);
        let joined = next.filter(|n| n.a < t.z + 0.03);
        let mut b: Vec<(f64, f32)> = t.note.bend.0.iter().map(|p| (t.a + (t.z - t.a) * p.0 as f64, p.1)).collect();
        let gap = |n: &Touch| (n.note.pitch.tone() - t.note.pitch.tone()) as f32 / 100.0;
        let level = b.last().map_or(0.0, |p| p.1);
        if t.note.slide_in != 0 {
            b.insert(0, (t.a, -2.0 * t.note.slide_in.signum() as f32));
            b.insert(1, (t.a + ((t.z - t.a) * 0.3).min(0.09), 0.0));
        }
        let glide = if t.long { (t.z - t.a) * 0.8 } else { ((t.z - t.a) * 0.4).min(0.22) };
        let (mut stop, mut join) = (None, Join::No);
        if let Some(n) = joined {
            if t.note.slide != Slide::No {
                if t.note.slide != Slide::Finger {
                    b.push((n.a - glide, level));
                    // A glissando has arrived a moment before the next note.
                    b.push((if t.long { n.a - (t.z - t.a) * 0.03 } else { n.a }, gap(n)));
                }
                join = if t.note.slide == Slide::Shift { Join::No } else { Join::Slide };
                stop = Some(n.a);
            } else if t.note.hopo {
                join = Join::Hammer;
                stop = Some(n.a);
            }
        }
        if t.note.slide_out != 0 {
            b.push((t.z - glide, level));
            b.push((t.z, level + 6.0 * t.note.slide_out.signum() as f32));
            stop = Some(t.z);
        }
        let hit = &mut hits[t.hit];
        if let Some(r) = t.ring {
            let r = damps.iter().copied().filter(|d| *d > t.a + 0.01).fold(r, f64::min);
            stop = stop.or(Some(next.map_or(r, |n| n.a.min(r)).max(t.z.min(r))));
        } else if let Some(n) = next.filter(|n| n.a < hit.at + hit.dur) {
            // A string sounds one note at a time.
            stop = stop.or(Some(n.a));
        }
        if stop.is_none() && !(b.is_empty() && t.whammy.is_empty()) && hit.at + hit.dur < t.z {
            stop = Some(t.z);
        }
        if let Some(s) = stop {
            let was = hit.dur;
            hit.dur = (s - hit.at).max(0.02);
            hit.ticks = ((hit.ticks as f64 * hit.dur / was.max(0.001)) as Tick).max(Q / 64);
        }
        if join != Join::No {
            hits[joined.unwrap().hit].join = join;
        }
        bends.push(b);
    }
    let list = &*list;
    // One curve for each hit, from everything that pulls at it.
    let mut by: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    for (i, t) in list.iter().enumerate() {
        by.entry(t.hit).or_default().push(i);
    }
    for (h, parts) in by {
        let hit = &mut hits[h];
        let first = &list[parts[0]];
        hit.key = (hit.key as i32 + first.note.harm.lift()).clamp(0, 127) as u8;
        hit.lane = first.string + 1;
        let (from, to) = (hit.at, hit.at + hit.dur);
        let pull: Vec<(f64, f32)> = parts.iter().flat_map(|&i| bends[i].iter().copied()).collect();
        let bar: Vec<(f64, f32)> = parts.iter().flat_map(|&i| list[i].whammy.0.iter().map(move |p| (list[i].a + (list[i].z - list[i].a) * p.0 as f64, p.1)).collect::<Vec<_>>()).collect();
        let shakes: Vec<(f64, f64, f32)> = parts.iter().filter(|&&i| list[i].note.vib > 0).map(|&i| (list[i].a, list[i].z.max(if parts.len() == 1 { to } else { 0.0 }), if list[i].note.vib > 1 { 0.75 } else { 0.28 })).collect();
        if pull.is_empty() && bar.is_empty() && shakes.is_empty() && first.cents == 0 {
            continue;
        }
        let mut at: Vec<f64> = pull.iter().chain(&bar).map(|p| p.0).collect();
        for s in &shakes {
            let n = ((s.1 - s.0) / 0.0225).min(4000.0) as usize;
            at.extend((0..=n).map(|k| s.0 + k as f64 * 0.0225));
        }
        at.extend([from, to]);
        at.retain(|t| *t >= from - 1e-6 && *t <= to + 1e-6);
        at.sort_by(f64::total_cmp);
        at.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        let value = |c: &[(f64, f32)], t: f64| {
            let i = c.partition_point(|p| p.0 <= t + 1e-9);
            match (i.checked_sub(1).map(|i| c[i]), c.get(i)) {
                (Some(a), Some(b)) => a.1 + (b.1 - a.1) * ((t - a.0) / (b.0 - a.0).max(1e-6)) as f32,
                (Some(a), None) => a.1,
                (None, b) => b.map_or(0.0, |b| b.1),
            }
        };
        hit.curve = at
            .into_iter()
            .map(|t| {
                // Fingers shake the string upwards from the note, a little after it began.
                let shake: f32 = shakes.iter().filter(|s| s.0 <= t && t <= s.1).map(|s| s.2 * (((t - s.0) as f32 - 0.08) * 6.0).clamp(0.0, 1.0) * (0.5 - 0.5 * (std::f32::consts::TAU * 5.5 * (t - s.0) as f32).cos())).sum();
                (((t - from) / hit.dur) as f32, value(&pull, t) + value(&bar, t) + shake + first.cents as f32 / 100.0)
            })
            .collect();
        if hit.curve.iter().all(|c| c.1 == hit.curve[0].1) {
            hit.curve.truncate(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perform::perform;

    fn heard(bar: usize) -> Vec<Hit> {
        let s = crate::staffdraw::fretdraw::tests::study("electric-guitar");
        let p = perform(&s);
        let x = p.passes[bar].clone();
        p.hits.into_iter().filter(|h| h.at >= x.at - 0.001 && h.at < x.end - 0.001).collect()
    }
    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 0.05, "{a} is not {b}");
    }
    #[test]
    fn bends_and_the_bar_pull_the_pitch() {
        let h = heard(0);
        assert_eq!(h.len(), 4);
        near(h[0].curve.last().unwrap().1, 2.0);
        near(h[2].curve[0].1, 2.0);
        near(h[2].curve.last().unwrap().1, 0.0);
        let h = heard(4);
        near(h[0].curve.iter().map(|c| c.1).fold(0.0, f32::min), -4.0);
        near(h[1].curve.last().unwrap().1, -12.0);
    }
    #[test]
    fn the_left_hand_plays_by_itself() {
        let h = heard(1);
        assert_eq!(h.iter().map(|h| h.join).collect::<Vec<_>>(), [Join::No, Join::Hammer, Join::Hammer, Join::No]);
        assert!((h[0].at + h[0].dur - h[1].at).abs() < 0.001);
        assert!(h.iter().all(|h| h.tone == Tone::Mute));
        // Vibrato only goes up from the note.
        assert!(h[3].curve.iter().all(|c| (-0.001..0.3).contains(&c.1)) && h[3].curve.len() > 10);
        let h = heard(2);
        assert_eq!(h.iter().map(|h| h.join).collect::<Vec<_>>(), [Join::No, Join::No, Join::Slide, Join::No]);
        near(h[0].curve.last().unwrap().1, 3.0);
    }
    #[test]
    fn harmonics_sound_where_the_string_divides() {
        // Fourth string D: twelfth fret an octave, seventh fret a twelfth; third string at A.
        assert_eq!(heard(3).iter().map(|h| h.key).collect::<Vec<_>>(), [62, 69, 69, 81]);
        assert!(heard(3).iter().all(|h| h.tone == Tone::Harmonic));
    }
    #[test]
    fn strings_ring_until_they_are_played_again() {
        let h = heard(6);
        let low: Vec<&Hit> = h.iter().filter(|h| h.lane == 5).collect();
        assert_eq!(low.len(), 4);
        assert!((low[0].at + low[0].dur - low[1].at).abs() < 0.001);
        // The first string isn't played after the second chord, so it goes on.
        let top: Vec<&Hit> = h.iter().filter(|h| h.lane == 1).collect();
        assert!(top[1].dur > low[1].dur * 1.5, "{} {}", top[1].dur, low[1].dur);
        // Down the strings and up again.
        assert!(low[0].at < top[0].at && low[1].at > top[1].at);
    }
    #[test]
    fn words_change_the_tone() {
        assert_eq!(tone_of("sul pont."), Some(Tone::Bright));
        assert_eq!(tone_of("Ord."), Some(Tone::Plain));
        assert_eq!(tone_of("con fuoco"), None);
        let h = heard(7);
        assert!(h.iter().any(|h| h.tone == Tone::Knock) && h.iter().any(|h| h.tone == Tone::Bright));
    }
}
