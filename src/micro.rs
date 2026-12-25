//! Micro-rhythm: where the notes inside a beat really fall when the score is played.
//! The page keeps its even sixteenths and triplets; only the sound moves.

use crate::app::*;
use crate::look::{self, bold, chip, narrow, Chip, Icon, Theme};
use crate::model::*;
use crate::staffdraw::bar_number;
use eframe::egui::{self, *};
use serde::{Deserialize, Serialize};

/// The setting that holds from one bar until the next bar that has one.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Micro {
    /// 3 (triplets), 4 (sixteenths), or 0: play as written, with the swing of the score's style.
    pub split: u8,
    /// Long to short, for 3. Between 2 and 3.
    pub ratio: f32,
    /// How much of the style, for 4. 0 is even, 1 is all of it.
    pub amount: f32,
    /// A name from [`STYLES`], for 4.
    pub style: String,
}
impl Default for Micro {
    fn default() -> Self {
        Micro { split: 0, ratio: 2.0, amount: 1.0, style: "Samba".into() }
    }
}

/// How long each sixteenth of a beat lasts, as shares of the beat.
pub const STYLES: [(&str, [f64; 4]); 2] = [
    ("Samba", [0.2911, 0.1918, 0.2386, 0.2785]),
    ("Straight", [0.25; 4]),
];

impl Micro {
    /// The two notes of a long–short pair, as shares of the beat.
    pub fn pair(&self) -> [f64; 2] {
        let r = (self.ratio as f64).clamp(2.0, 3.0);
        [r / (r + 1.0), 1.0 / (r + 1.0)]
    }
    /// Three triplet notes: the first two share the long part, the third is the short one.
    pub fn triplet(&self) -> [f64; 3] {
        let [long, short] = self.pair();
        [long / 2.0, long / 2.0, short]
    }
    pub fn sixteenths(&self) -> [f64; 4] {
        // A style this version doesn't know plays evenly.
        let full = STYLES.iter().find(|s| s.0 == self.style).map_or([0.25; 4], |s| s.1);
        let k = (self.amount as f64).clamp(0.0, 1.0);
        full.map(|d| 0.25 + k * (d - 0.25))
    }
    fn same(&self, o: &Micro) -> bool {
        self == o || self.split == 0 && o.split == 0
    }
    pub fn words(&self) -> String {
        match self.split {
            3 => format!("triplets, {:.2} : 1", self.ratio),
            4 => format!("sixteenths, {} {:.0} %", self.style, self.amount * 100.0),
            _ => "as written".into(),
        }
    }
}

/// What the notes of one voice divide a beat into.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Grid {
    /// Halves, quarters and so on.
    Even,
    /// Thirds.
    Three,
    /// Quintuplets and mixtures stay as written.
    Other,
}

/// A [`Micro`] made ready for one bar.
#[derive(Clone, Debug)]
pub struct Feel {
    beat: Tick,
    /// Where in its beat the bar begins; only a pickup starts inside one.
    shift: Tick,
    end: Tick,
    even: [f64; 4],
    three: Option<[f64; 3]>,
}
impl Feel {
    /// None when the setting doesn't touch this bar: it is off, or the metre has no such beats.
    pub fn new(m: &Micro, ts: TimeSig, len: Tick, pickup: bool) -> Option<Feel> {
        let threes = ts.den >= 8 && ts.num % 3 == 0;
        let beat = match m.split {
            // Three eighths make the beat of 3/8, 6/8, 9/8 and 12/8.
            3 if threes => 4 * Q / ts.den as i64 * 3,
            3 | 4 if !threes && ts.ticks() % Q == 0 => Q,
            _ => return None,
        };
        let shift = if pickup { (beat - len % beat) % beat } else { 0 };
        let (even, three) = if m.split == 3 {
            let [l, s] = m.pair();
            ([l / 2.0, l / 2.0, s / 2.0, s / 2.0], Some(m.triplet()))
        } else {
            (m.sixteenths(), None)
        };
        Some(Feel { beat, shift, end: len + shift, even, three })
    }
    /// What each beat holds, going by where the notes of a voice begin.
    pub fn grids(&self, starts: impl Iterator<Item = Tick>) -> Vec<Grid> {
        // (all on halves, all on thirds)
        let mut fits = vec![(true, true); (self.end / self.beat + 1) as usize];
        for t in starts {
            let x = t + self.shift;
            if let (true, Some(f)) = (x >= 0, fits.get_mut((x / self.beat) as usize)) {
                let p = x % self.beat;
                f.0 &= p * 64 % self.beat == 0;
                f.1 &= p * 96 % self.beat == 0;
            }
        }
        fits.iter().map(|f| match f { (true, _) => Grid::Even, (_, true) => Grid::Three, _ => Grid::Other }).collect()
    }
    /// Where a written position in the bar is played, in ticks from the start of the bar.
    pub fn at(&self, t: Tick, grids: &[Grid]) -> Tick {
        let x = t + self.shift;
        let k = x.div_euclid(self.beat);
        // A beat cut short by the end of the bar has nothing to divide.
        if x < 0 || (k + 1) * self.beat > self.end {
            return t;
        }
        let part = x.rem_euclid(self.beat) as f64 / self.beat as f64;
        let p = match (grids.get(k as usize), self.three) {
            (Some(Grid::Even), _) => warp(&self.even, part),
            (Some(Grid::Three), Some(d)) => warp(&d, part),
            _ => return t,
        };
        k * self.beat + (p * self.beat as f64).round() as Tick - self.shift
    }
    /// A time that is never after a note written at `t`, so playing from there includes it.
    pub fn early(&self, t: Tick) -> Tick {
        t.min(self.at(t, &vec![Grid::Even; (self.end / self.beat + 1) as usize]))
    }
}
/// Position in a beat whose equal parts were given the lengths `d`.
fn warp(d: &[f64], part: f64) -> f64 {
    let x = part * d.len() as f64;
    let i = (x as usize).min(d.len() - 1);
    d[..i].iter().sum::<f64>() + d[i] * (x - i as f64)
}

impl Score {
    pub fn micro_at(&self, bar: usize) -> Micro {
        self.bars[..=bar].iter().rev().find_map(|b| b.micro.clone()).unwrap_or_default()
    }
    /// Give bars `a` up to, not including, `b` a setting. The bars after them keep theirs.
    pub fn set_micro(&mut self, a: usize, b: usize, m: &Micro) {
        let after = (b < self.bars.len()).then(|| self.micro_at(b));
        for i in a..b {
            if self.bars[i].micro.is_some() {
                self.bar_mut(i).micro = None;
            }
        }
        self.start_micro(a, m);
        if let Some(x) = after {
            self.start_micro(b, &x);
        }
    }
    /// From `bar` on; written down only when it differs from what already holds there.
    pub fn start_micro(&mut self, bar: usize, m: &Micro) {
        let before = if bar > 0 { self.micro_at(bar - 1) } else { Micro::default() };
        let v = (!before.same(m)).then(|| m.clone());
        if self.bars[bar].micro != v {
            self.bar_mut(bar).micro = v;
        }
    }
    /// Stretches of bars that have a micro-rhythm: first bar, bar after the last, setting.
    pub fn micros(&self) -> Vec<(usize, usize, Micro)> {
        let mut out: Vec<(usize, usize, Micro)> = vec![];
        let mut now = Micro::default();
        for (b, x) in self.bars.iter().enumerate() {
            if let Some(m) = &x.micro {
                now = m.clone();
            }
            if now.split == 0 {
                continue;
            }
            match out.last_mut() {
                Some(l) if l.1 == b && l.2 == now => l.1 = b + 1,
                _ => out.push((b, b + 1, now.clone())),
            }
        }
        out
    }
}

// ---------------------------------------------------------------- the panel

/// One beat as a row of blocks, each as wide as the note is long.
fn row(ui: &mut Ui, t: &Theme, name: &str, d: &[f64], strong: bool) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(92.0, 28.0), Sense::hover());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, name, narrow(14.5), t.dim);
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
        let list = d.iter().map(|x| format!("{:.1} %", x * 100.0)).collect::<Vec<_>>();
        resp.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, format!("{name}: {}", list.join(", "))));
        let mut x = r.left();
        for (d, s) in d.iter().zip(&list) {
            let w = r.width() * *d as f32;
            let b = Rect::from_min_size(pos2(x, r.top() + 2.0), vec2(w - 2.0, 24.0));
            ui.painter().rect_filled(b, 0.0, if strong { t.red } else { t.raised });
            ui.painter().text(b.center(), Align2::CENTER_CENTER, s, bold(13.0), if strong { t.on_red } else { t.dim });
            x += w;
        }
    });
}
fn words(ui: &mut Ui, t: &Theme, s: &str) {
    ui.add(Label::new(RichText::new(s).font(narrow(13.5)).color(t.dim)).wrap());
}
fn pick(ui: &mut Ui, t: &Theme, label: &str, on: bool) -> bool {
    chip(ui, t, Chip { icon: Icon::None, label, name: label, tip: String::new(), on, enabled: true, size: vec2(30.0, 26.0) }).clicked()
}

/// The Micro-Rhythm window. `whole`: the setting is for the whole score, not the selection.
pub fn window(ui: &mut Ui, app: &mut App, t: &Theme, whole: &mut bool) {
    let n = app.s().bars.len();
    let num = |app: &App, b: usize| bar_number(app.s(), b);
    // A passage is meant as it is; one note or the caret means from here on.
    let passage = app.bar_range().map(|(a, b)| if matches!(app.sel, Sel::Range(_)) && app.caret.is_none() { (a, b + 1) } else { (a, n) });
    let (a, b) = if *whole { (0, n) } else { passage.unwrap_or((0, n)) };
    words(ui, t, "Changes when the notes sound, never how they are written. Everyone in the score plays it.");
    ui.add_space(4.0);
    look::caption(ui, t, "Where");
    ui.horizontal(|ui| {
        if pick(ui, t, "Whole score", *whole || passage.is_none()) {
            *whole = true;
        }
        if let Some((a, b)) = passage {
            let s = if b == n && !matches!(app.sel, Sel::Range(_)) { format!("From bar {} on", num(app, a)) } else if b == a + 1 { format!("Bar {}", num(app, a)) } else { format!("Bars {}–{}", num(app, a), num(app, b - 1)) };
            if pick(ui, t, &s, !*whole) {
                *whole = false;
            }
        }
    });
    if passage.is_none() {
        words(ui, t, "To set only some bars, close this window, select them and open it again.");
    }
    let old = app.s().micro_at(a);
    let mut m = old.clone();
    // Several settings inside the chosen bars: choosing one replaces them all.
    let mixed = (a + 1..b).any(|i| app.s().bars[i].micro.is_some());
    ui.add_space(4.0);
    look::caption(ui, t, "Divide the beat into");
    ui.horizontal(|ui| {
        for (k, s) in [(0, "As written"), (3, "3 (triplets)"), (4, "4 (sixteenths)")] {
            if pick(ui, t, s, m.split == k) {
                m.split = k;
            }
        }
    });
    ui.add_space(4.0);
    let mut touched = false;
    ui.spacing_mut().slider_width = (ui.available_width() - 190.0).max(120.0);
    let slider = |ui: &mut Ui, name: &str, v: &mut f32, r: std::ops::RangeInclusive<f32>, shown: String| {
        ui.horizontal(|ui| {
            let (q, _) = ui.allocate_exact_size(vec2(92.0, 24.0), Sense::hover());
            ui.painter().text(q.left_center(), Align2::LEFT_CENTER, name, narrow(14.5), t.dim);
            let r = ui.add(Slider::new(v, r).step_by(0.01).show_value(false));
            r.widget_info(|| WidgetInfo::slider(true, *v as f64, name));
            ui.label(RichText::new(shown).font(bold(15.0)));
            r.changed()
        }).inner
    };
    match m.split {
        3 => {
            let s = format!("{:.2} : 1", m.ratio);
            touched |= slider(ui, "Long : short", &mut m.ratio, 2.0..=3.0, s);
            ui.add_space(4.0);
            row(ui, t, "Eighths", &m.pair(), true);
            row(ui, t, "Triplet", &m.triplet(), true);
            words(ui, t, "In a full triplet the first two notes share the long part equally. 2 : 1 is an even triplet.");
        }
        4 => {
            ui.horizontal(|ui| {
                let (q, _) = ui.allocate_exact_size(vec2(92.0, 24.0), Sense::hover());
                ui.painter().text(q.left_center(), Align2::LEFT_CENTER, "Style", narrow(14.5), t.dim);
                let r = ComboBox::from_id_salt("micro style").selected_text(&m.style).width(170.0).show_ui(ui, |ui| {
                    for (n, _) in STYLES {
                        ui.selectable_value(&mut m.style, n.to_string(), n);
                    }
                });
                r.response.widget_info(|| WidgetInfo::labeled(WidgetType::ComboBox, true, format!("Style: {}", m.style)));
            });
            let s = format!("{:.2}", m.amount);
            touched |= slider(ui, "Amount", &mut m.amount, 0.0..=1.0, s);
            ui.add_space(4.0);
            row(ui, t, "Written", &[0.25; 4], false);
            row(ui, t, "Played", &m.sixteenths(), true);
            words(ui, t, "0 is even, 1 is the whole style. Triplets in these bars stay even.");
        }
        _ => words(ui, t, "Notes sound where they are written. Swing styles still swing their eighths."),
    }
    if m != old || touched {
        app.edit_smooth("Micro-rhythm", |s| s.set_micro(a, b, &m));
    }
    let list = app.s().micros();
    if mixed || list.len() > 1 || list.first().is_some_and(|x| (x.0, x.1) != (0, n)) {
        ui.add_space(4.0);
        look::caption(ui, t, "In this score");
        egui::ScrollArea::vertical().max_height(90.0).show(ui, |ui| {
            for (a, b, m) in list {
                ui.label(format!("{} {}: {}", if b == a + 1 { "Bar" } else { "Bars" }, if b == a + 1 { num(app, a) } else { format!("{}–{}", num(app, a), num(app, b - 1)) }, m.words()));
            }
        });
        if mixed {
            words(ui, t, "The bars chosen above have more than one setting. A change here replaces them all.");
        }
    }
    ui.add_space(8.0);
    let on = app.speaker.playing();
    if chip(ui, t, Chip { icon: Icon::Line(if on { "stop" } else { "play" }), label: if on { "Stop" } else { "Listen" }, name: if on { "Stop" } else { "Listen from the first of these bars" }, tip: String::new(), on, enabled: true, size: vec2(80.0, 28.0) }).clicked() {
        if on {
            app.speaker.stop();
        } else {
            app.refresh_sound();
            let at = app.perf.time_of(a, 0);
            app.play_at(at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perform::perform;

    fn samba(amount: f32) -> Micro {
        Micro { split: 4, amount, ..Default::default() }
    }
    fn swing(ratio: f32) -> Micro {
        Micro { split: 3, ratio, ..Default::default() }
    }
    fn near(a: &[f64], b: &[f64]) {
        assert!(a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-4), "{a:?} is not {b:?}");
    }
    /// One staff at 60 to the quarter, so seconds are beats. Each bar holds the given notes.
    fn score(ts: TimeSig, bars: &[Vec<(Dur, Option<(u16, u16, i8)>)>]) -> Score {
        let mut s = crate::edit::blank("t", "", &["violin"], bars.len(), ts, 0, 60.0);
        for (b, v) in bars.iter().enumerate() {
            s.cell_mut(0, b).voices[0] = v.iter().map(|(d, tup)| {
                let mut e = crate::model::Event::new(*d, vec![Note::new(Pitch::new(0, 0, 5))]);
                e.tup = tup.map(|(n, m, base)| Tup { id: 1, n, m, base });
                e
            }).collect();
        }
        s
    }
    fn at(s: &Score) -> Vec<f64> {
        perform(s).hits.iter().map(|h| h.at).collect()
    }
    const S16: (Dur, Option<(u16, u16, i8)>) = (Dur::new(4, 0), None);
    const E8: (Dur, Option<(u16, u16, i8)>) = (Dur::new(3, 0), None);
    const T8: (Dur, Option<(u16, u16, i8)>) = (Dur::new(3, 0), Some((3, 2, 3)));

    #[test]
    fn the_sums_are_right() {
        near(&swing(2.0).pair(), &[2.0 / 3.0, 1.0 / 3.0]);
        near(&swing(3.0).pair(), &[0.75, 0.25]);
        near(&swing(2.0).triplet(), &[1.0 / 3.0; 3]);
        near(&swing(3.0).triplet(), &[0.375, 0.375, 0.25]);
        near(&samba(1.0).sixteenths(), &[0.2911, 0.1918, 0.2386, 0.2785]);
        near(&samba(0.0).sixteenths(), &[0.25; 4]);
        near(&samba(0.5).sixteenths(), &[0.27055, 0.2209, 0.2443, 0.26425]);
        for k in [0.0, 0.3, 1.0, 7.0] {
            assert!((samba(k).sixteenths().iter().sum::<f64>() - 1.0).abs() < 1e-9);
        }
    }
    #[test]
    fn samba_moves_the_sound_and_not_the_score() {
        let mut s = score(TimeSig::new(2, 4), &[vec![S16; 8], vec![S16; 8]]);
        let (cells, even) = (s.staves.clone(), perform(&s));
        s.set_micro(0, 1, &samba(1.0));
        assert_eq!(s.staves, cells);
        let p = perform(&s);
        let v: Vec<f64> = p.hits.iter().map(|h| h.at).collect();
        near(&v[..8], &[0.0, 0.2911, 0.4829, 0.7215, 1.0, 1.2911, 1.4829, 1.7215]);
        // The bar after it is even again.
        near(&v[8..], &[2.0, 2.25, 2.5, 2.75, 3.0, 3.25, 3.5, 3.75]);
        // Lengths follow: a plain note sounds for 92 % of its time.
        let d: Vec<f64> = p.hits[..4].iter().map(|h| h.dur / 0.92).collect();
        near(&d, &[0.2911, 0.1918, 0.2386, 0.2785]);
        assert_eq!((p.len, p.clicks.clone()), (even.len, even.clicks.clone()), "the beat stays where it is");
        // Playing from a note never skips it.
        for (i, h) in p.hits[..4].iter().enumerate() {
            let from = p.time_of(0, i as i64 * Q / 4);
            assert!(from <= h.at + 1e-6 && (i == 0 || from > p.hits[i - 1].at + 1e-6));
        }
    }
    #[test]
    fn three_swings_pairs_and_triplets() {
        let mut s = score(TimeSig::new(3, 4), &[vec![E8, E8, T8, T8, T8, S16, S16, S16, S16]]);
        s.set_micro(0, 1, &swing(3.0));
        near(&at(&s), &[0.0, 0.75, 1.0, 1.375, 1.75, 2.0, 2.375, 2.75, 2.875]);
        s.set_micro(0, 1, &swing(2.0));
        near(&at(&s)[2..5], &[1.0, 1.0 + 1.0 / 3.0, 1.0 + 2.0 / 3.0]);
    }
    #[test]
    fn six_eight_has_threes_already() {
        let mut s = score(TimeSig::new(6, 8), &[vec![E8; 6]]);
        s.set_micro(0, 1, &swing(3.0));
        // 60 to the dotted quarter here, so again seconds are beats.
        near(&at(&s), &[0.0, 0.375, 0.75, 1.0, 1.375, 1.75]);
        s.set_micro(0, 1, &samba(1.0));
        let e = 1.0 / 3.0;
        near(&at(&s), &[0.0, e, 2.0 * e, 1.0, 1.0 + e, 1.0 + 2.0 * e]);
    }
    #[test]
    fn odd_groups_stay_as_written() {
        let q5 = (Dur::new(4, 0), Some((5, 4, 4)));
        let mut s = score(TimeSig::new(2, 4), &[vec![q5, q5, q5, q5, q5, T8, T8, T8]]);
        let even = at(&s);
        s.set_micro(0, 1, &samba(1.0));
        near(&at(&s), &even);
    }
    #[test]
    fn a_pickup_counts_from_its_end() {
        let mut s = score(TimeSig::new(2, 4), &[vec![S16, S16], vec![S16; 8]]);
        s.bar_mut(0).len = Some(Q / 2);
        s.set_micro(0, 2, &samba(1.0));
        let v = at(&s);
        // The third sixteenth would come before the sound begins, so it starts with it.
        near(&v[..4], &[0.0, 0.2215, 0.5, 0.7911]);
    }
    #[test]
    fn it_takes_the_place_of_swing() {
        let mut s = score(TimeSig::new(2, 4), &[vec![E8; 4]]);
        s.bar_mut(0).tempos[0].text = "Swing".into();
        near(&at(&s)[..2], &[0.0, 2.0 / 3.0]);
        s.set_micro(0, 1, &Micro { split: 4, style: "Straight".into(), ..Default::default() });
        near(&at(&s)[..2], &[0.0, 0.5]);
    }
    #[test]
    fn regions_hold_together() {
        let mut s = score(TimeSig::new(1, 4), &vec![vec![S16; 4]; 8]);
        let (x, y) = (samba(1.0), swing(2.5));
        s.set_micro(2, 6, &x);
        assert_eq!(s.micros(), vec![(2, 6, x.clone())]);
        s.set_micro(4, 5, &y);
        assert_eq!(s.micros(), vec![(2, 4, x.clone()), (4, 5, y.clone()), (5, 6, x.clone())]);
        // Saved and opened again.
        let back = crate::files::from_text(&crate::files::to_text(&s)).unwrap();
        assert_eq!(back.micros(), s.micros());
        // Bars put in belong to what surrounds them; taking out the first leaves the rest alone.
        s.insert_bars(3, 1);
        assert_eq!(s.micros()[0], (2, 5, x.clone()));
        s.delete_bars(2, 3);
        assert_eq!(s.micros(), vec![(2, 4, x.clone()), (4, 5, y), (5, 6, x.clone())]);
        s.set_micro(0, 8, &Micro::default());
        assert!(s.bars.iter().all(|b| b.micro.is_none()), "nothing is left behind");
        s.set_micro(0, 8, &x);
        s.insert_bars(0, 1);
        assert_eq!(s.micros(), vec![(0, 9, x)]);
    }
    #[test]
    fn files_without_it_open_and_strange_values_are_harmless() {
        let s = score(TimeSig::new(1, 4), &[vec![S16; 4]]);
        let t = crate::files::to_text(&s);
        assert!(!t.contains("micro"));
        let m: Micro = serde_json::from_str(r#"{"split":4,"style":"Maracatu","new":1}"#).unwrap();
        near(&m.sixteenths(), &[0.25; 4]);
        near(&swing(9.0).pair(), &[0.75, 0.25]);
        assert!(Feel::new(&Micro { split: 7, ..Default::default() }, TimeSig::new(4, 4), 4 * Q, false).is_none());
    }
    #[test]
    fn the_panel_works_with_the_mouse() {
        let mut a = App::new(Prefs::default(), true);
        a.open_score(crate::sample::sample(), None, true);
        a.run("play.micro");
        assert_eq!(a.dialog, Some(Dialog::MicroRhythm));
        a.select(Sel::Range(Range { s0: 0, s1: 0, a: (4, 0), b: (7, 4 * Q) }));
        let ctx = Context::default();
        look::install_fonts(&ctx);
        let mut whole = false;
        let mut frame = |a: &mut App, events: Vec<egui::Event>| -> Vec<(String, Rect)> {
            let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(560.0, 700.0))), events, ..Default::default() };
            let out = ctx.run(raw, |ctx| {
                CentralPanel::default().show(ctx, |ui| window(ui, a, &Theme::NIGHT, &mut whole));
            });
            out.shapes.iter().filter_map(|s| if let epaint::Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.visual_bounding_rect())) } else { None }).collect()
        };
        let find = |v: &[(String, Rect)], w: &str| v.iter().find(|x| x.0.starts_with(w)).unwrap_or_else(|| panic!("{w} is not there: {v:?}")).1;
        let press = |pos: Pos2, pressed: bool| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        (0..3).for_each(|_| drop(frame(&mut a, vec![])));
        for (word, slider, split) in [("4 (sixteenths)", "Amount", 4), ("3 (triplets)", "Long : short", 3)] {
            let v = frame(&mut a, vec![]);
            let p = find(&v, word).center();
            frame(&mut a, vec![egui::Event::PointerMoved(p)]);
            frame(&mut a, vec![press(p, true)]);
            frame(&mut a, vec![press(p, false)]);
            frame(&mut a, vec![]);
            let v = frame(&mut a, vec![]);
            let m = a.s().micros();
            assert_eq!((m.len(), m[0].0, m[0].1, m[0].2.split), (1, 4, 8, split));
            // Drag from the left end of the slider to about the middle.
            let y = find(&v, slider).center().y;
            let (p, q) = (pos2(112.0, y), pos2(240.0, y));
            frame(&mut a, vec![egui::Event::PointerMoved(p)]);
            frame(&mut a, vec![press(p, true)]);
            frame(&mut a, vec![egui::Event::PointerMoved(q)]);
            frame(&mut a, vec![press(q, false)]);
            let m = a.s().micros()[0].2.clone();
            let x = if split == 4 { m.amount } else { m.ratio - 2.0 };
            assert!(x > 0.15 && x < 0.85, "{slider} is at {x}");
        }
    }
    #[test]
    fn one_slider_drag_is_one_undo() {
        let mut a = App::new(Prefs::default(), true);
        a.open_score(crate::sample::sample(), None, true);
        let before = a.undo.len();
        for i in 0..5 {
            let m = samba(i as f32 / 5.0);
            let n = a.s().bars.len();
            a.edit_smooth("Micro-rhythm", |s| s.set_micro(0, n, &m));
        }
        assert_eq!(a.undo.len(), before + 1);
        a.undo();
        assert!(a.s().micros().is_empty());
    }
}
