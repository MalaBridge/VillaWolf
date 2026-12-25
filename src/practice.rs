//! The practice panel: a passage to repeat, speed, counting in, a recording to play along with,
//! and the tuner.

use crate::app::App;
use crate::backing::{Backing, Sync, Track};
use crate::look::{bold, mono, narrow, Theme};
use crate::model::*;
use crate::panes::{number, row};
use crate::sound::Msg;
use crate::tuner::{hertz, Tuner};
use eframe::egui::{self, *};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

type Place = (usize, Tick);

pub struct Practice {
    /// The passage to repeat, whatever is selected.
    pub ab: Option<(Place, Place)>,
    pub count_bars: u8,
    pub count_every: bool,
    pub train: bool,
    /// Per cent faster, after so many rounds, up to.
    pub step: f32,
    pub rounds: f32,
    pub goal: f32,
    track: Option<Arc<Track>>,
    /// The file that is open, or that couldn't be opened.
    from: Option<PathBuf>,
    loading: Option<Receiver<Result<Track, String>>>,
    problem: Option<String>,
    gain: f32,
    own: f32,
    /// While tapping: the first bar in playing order, and the time of each tap.
    taps: Option<(usize, Vec<f64>)>,
    link: String,
    pub tuner: Tuner,
    a4: f32,
}
impl Default for Practice {
    fn default() -> Self {
        Practice { ab: None, count_bars: 0, count_every: false, train: false, step: 5.0, rounds: 2.0, goal: 100.0, track: None, from: None, loading: None, problem: None, gain: 0.8, own: 0.6, taps: None, link: String::new(), tuner: Tuner::default(), a4: 440.0 }
    }
}

impl Practice {
    /// Another score has other bars.
    pub fn new_score(&mut self) {
        (self.ab, self.taps) = (None, None);
        // Its recording is opened when the panel is shown.
        (self.track, self.from, self.loading, self.problem) = (None, None, None, None);
        self.link.clear();
    }
}

impl App {
    /// Clicks before the music that begins at `at`: how long before, and whether a bar begins.
    fn count_in(&self, at: f64) -> Vec<(f64, bool)> {
        let Some((bar, tick)) = self.perf.place(at) else { return vec![] };
        let Some(p) = self.perf.passes.iter().find(|p| p.bar == bar && p.at <= at + 1e-6 && at < p.end) else { return vec![] };
        let beat = self.s().time_at(bar).beat().max(1);
        let beats = (self.s().time_at(bar).ticks() / beat).max(1);
        let secs = (p.end - p.at) * beat as f64 / p.len.max(1) as f64;
        let here = tick / beat;
        (1..=self.practice.count_bars as Tick * beats).rev().map(|k| (k as f64 * secs, (here - k).rem_euclid(beats) == 0)).collect()
    }
    /// Pass on what the practice panel is set to.
    pub fn send_practice(&mut self, at: f64) {
        let p = &self.practice;
        self.speaker.send(Msg::CountIn(self.count_in(at), p.count_every));
        self.speaker.send(Msg::Train(p.train.then_some((p.step as f64 / 100.0, p.rounds.max(1.0) as u32, p.goal as f64 / 100.0))));
        self.send_backing();
    }
    fn sync(&self) -> Sync {
        let list: Vec<(f64, f64)> = self.s().recording.marks.iter().filter_map(|m| Some((self.perf.passes.get(m.0)?.at, m.1))).collect();
        Sync::new(list)
    }
    fn send_backing(&self) {
        let p = &self.practice;
        let b = p.track.clone().map(|track| Backing { track, sync: self.sync(), gain: p.gain });
        self.speaker.send(Msg::Own(if b.is_some() { p.own } else { 1.0 }));
        self.speaker.send(Msg::Backing(b));
    }
    /// Open the recording of this score when it isn't yet, away from the window's own work.
    pub fn fetch_recording(&mut self, ctx: &Context) {
        if let Some(r) = self.practice.loading.as_ref().and_then(|l| l.try_recv().ok()) {
            self.practice.loading = None;
            match r {
                Ok(t) => self.practice.track = Some(Arc::new(t)),
                Err(e) => self.practice.problem = Some(format!("The recording can't be used: {e}")),
            }
            self.send_backing();
        }
        let want = self.score.as_ref().map(|s| s.recording.path.clone()).filter(|p| !p.is_empty()).map(|p| {
            // A name alone is a file beside the score.
            self.path.as_ref().and_then(|s| s.parent()).map_or(PathBuf::from(&p), |d| d.join(&p))
        });
        if want == self.practice.from {
            return;
        }
        let p = &mut self.practice;
        (p.track, p.problem, p.loading, p.from) = (None, None, None, want.clone());
        if let Some(path) = want {
            let (tx, rx) = channel();
            let (rate, ctx) = (self.speaker.rate, ctx.clone());
            std::thread::spawn(move || {
                let _ = tx.send(crate::backing::read(&path, rate));
                ctx.request_repaint();
            });
            self.practice.loading = Some(rx);
        }
        self.send_backing();
    }
    fn set_recording(&mut self, path: PathBuf) {
        let beside = self.path.as_ref().and_then(|s| s.parent()).is_some_and(|d| path.parent() == Some(d));
        let name = if beside { path.file_name().unwrap_or_default().to_string_lossy() } else { path.to_string_lossy() }.to_string();
        self.edit("Recording", |s| (s.recording.path, s.recording.marks) = (name.clone(), vec![]));
    }
    /// The pass of a bar in playing order: the one playing now, else the first time through the
    /// selected bar.
    fn pass_here(&self) -> usize {
        let i = if self.speaker.playing() {
            self.perf.passes.iter().position(|p| self.speaker.at() < p.end)
        } else {
            let b = self.anchor().map_or(0, |a| a.1);
            self.perf.passes.iter().position(|p| p.bar == b)
        };
        i.unwrap_or(0)
    }
    /// Loop the selection, whatever is selected later. None: loop follows the selection again.
    pub fn set_ab(&mut self, a: Option<Place>, b: Option<Place>) {
        let old = self.practice.ab;
        let end = self.s().bars.len() - 1;
        self.practice.ab = match (a, b) {
            (None, None) => None,
            (a, b) => {
                let a = a.or(old.map(|x| x.0)).unwrap_or((0, 0));
                let b = b.or(old.map(|x| x.1)).filter(|b| *b > a).unwrap_or((end, self.s().bar_len(end)));
                Some((a, b))
            }
        };
        self.looping = self.practice.ab.is_some();
        self.play_changed();
    }
    /// Where playback stands, else the selection.
    fn mark_place(&self, end: bool) -> Option<Place> {
        if self.speaker.playing() {
            return self.perf.place(self.speaker.at());
        }
        match self.as_range() {
            Some(r) if r.a != r.b => Some(if end { r.b } else { r.a }),
            _ => self.anchor().map(|a| (a.1, a.2)),
        }
    }
}

fn head(ui: &mut Ui, t: &Theme, s: &str) {
    ui.add_space(4.0);
    ui.separator();
    ui.label(RichText::new(s).font(bold(14.5)).color(t.text));
}
fn say(ui: &mut Ui, t: &Theme, s: impl Into<String>) {
    ui.add(Label::new(RichText::new(s).font(narrow(13.0)).color(t.dim)).wrap());
}
fn slider(ui: &mut Ui, t: &Theme, name: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>) -> bool {
    let r = row(ui, t, name, |ui| ui.add(Slider::new(v, range).show_value(false)));
    r.widget_info(|| WidgetInfo::slider(true, *v as f64, name));
    r.changed()
}
pub fn clock(s: f64) -> String {
    format!("{}{}:{:04.1}", if s < 0.0 { "−" } else { "" }, (s.abs() / 60.0) as u32, s.abs() % 60.0)
}
/// The address of a video at a time. None: this isn't a web address.
pub fn at_time(link: &str, secs: f64) -> Option<String> {
    let link = link.trim();
    if !link.starts_with("https://") || link.contains(char::is_whitespace) {
        return None;
    }
    let (page, query) = link.split_once('?').unwrap_or((link, ""));
    let mut q: Vec<String> = query.split('&').filter(|x| !x.is_empty() && !x.starts_with("t=") && !x.starts_with("start=")).map(String::from).collect();
    q.push(format!("t={}", secs.max(0.0) as u32));
    Some(format!("{page}?{}", q.join("&")))
}

pub fn show(ui: &mut Ui, app: &mut App, t: &Theme) {
    if app.score.is_none() {
        return say(ui, t, "Open a score to practise it.");
    }
    app.refresh_perf();
    let ctx = ui.ctx().clone();
    app.fetch_recording(&ctx);
    let mut changed = false;

    ui.label(RichText::new("Repeat a passage").font(bold(14.5)).color(t.text));
    let bar = |app: &App, b: usize| crate::staffdraw::bar_number(app.s(), b);
    let words = match app.practice.ab {
        Some((a, b)) => {
            let last = if b.1 == 0 && b.0 > a.0 { b.0 - 1 } else { b.0 };
            format!("Bars {} to {}", bar(app, a.0), bar(app, last))
        }
        None if app.looping => "The selection, or everything".into(),
        None => "Off".into(),
    };
    say(ui, t, words);
    ui.horizontal_wrapped(|ui| {
        if ui.button("A here").on_hover_text("Begin at the selection, or where it is playing now").clicked() {
            let p = app.mark_place(false);
            app.set_ab(p, None);
        }
        if ui.button("B here").on_hover_text("End at the end of the selection, or where it is playing now").clicked() {
            let p = app.mark_place(true);
            app.set_ab(None, p);
        }
        if ui.button("Selection").clicked() {
            match app.as_range().filter(|r| r.a != r.b) {
                Some(r) => app.set_ab(Some(r.a), Some(r.b)),
                None => app.warn("Select the notes or bars to repeat first."),
            }
        }
        if ui.add_enabled(app.looping, Button::new("Off")).clicked() {
            app.set_ab(None, None);
        }
    });

    head(ui, t, "Speed");
    let live = app.speaker.speed().map_or(app.speed, |v| v as f32);
    let mut v = live * 100.0;
    let mut pick = None;
    ui.horizontal_wrapped(|ui| {
        if number(ui, "Speed", &mut v, 20.0..=200.0, 0.5, " %") {
            pick = Some(v);
        }
        for p in [50.0, 70.0, 85.0, 100.0] {
            if ui.selectable_label((v - p).abs() < 0.5, format!("{p:.0}")).clicked() {
                pick = Some(p);
            }
        }
    });
    if let Some(p) = pick {
        app.speed = p / 100.0;
        app.play_changed();
    }
    changed |= ui.checkbox(&mut app.practice.train, "Get faster while repeating").changed();
    if app.practice.train {
        let p = &mut app.practice;
        changed |= row(ui, t, "Faster by", |ui| number(ui, "Faster by", &mut p.step, 1.0..=50.0, 0.2, " %"));
        changed |= row(ui, t, "After", |ui| number(ui, "After so many rounds", &mut p.rounds, 1.0..=50.0, 0.1, " rounds"));
        p.rounds = p.rounds.round();
        changed |= row(ui, t, "Up to", |ui| number(ui, "Up to", &mut p.goal, 20.0..=200.0, 0.5, " %"));
        if !app.looping {
            say(ui, t, "Choose a passage to repeat above.");
        }
    }

    head(ui, t, "Count and click");
    ui.horizontal_wrapped(|ui| {
        for (n, name) in [(0, "No count"), (1, "1 bar"), (2, "2 bars")] {
            if ui.selectable_label(app.practice.count_bars == n, name).clicked() {
                app.practice.count_bars = n;
                changed = true;
            }
        }
    });
    if app.practice.count_bars > 0 {
        changed |= ui.checkbox(&mut app.practice.count_every, "Before every round").changed();
    }
    let mut on = app.metro;
    if ui.checkbox(&mut on, "Metronome").changed() {
        app.run("play.metro");
    }
    if changed {
        let at = app.practice.ab.map_or(app.began, |x| app.perf.time_of(x.0 .0, x.0 .1));
        app.send_practice(at);
    }

    recording(ui, app, t);
    tuner(ui, app, t);
}

fn recording(ui: &mut Ui, app: &mut App, t: &Theme) {
    head(ui, t, "Recording");
    let r = app.s().recording.clone();
    if r.path.is_empty() {
        say(ui, t, "Play along with a sound file: WAV, MP3, M4A, OGG or FLAC.");
    } else {
        ui.add(Label::new(RichText::new(std::path::Path::new(&r.path).file_name().unwrap_or_default().to_string_lossy()).font(narrow(14.0))).truncate());
    }
    ui.horizontal_wrapped(|ui| {
        if ui.button(if r.path.is_empty() { "Open a recording…" } else { "Another…" }).clicked() {
            if let Some(p) = rfd::FileDialog::new().add_filter("Sound", &["wav", "mp3", "m4a", "mp4", "aac", "ogg", "flac"]).pick_file() {
                app.set_recording(p);
            }
        }
        if !r.path.is_empty() && ui.button("Remove").clicked() {
            app.edit("Remove recording", |s| (s.recording.path, s.recording.marks) = (String::new(), vec![]));
        }
    });
    if let Some(p) = &app.practice.problem {
        ui.add(Label::new(RichText::new(p).font(narrow(13.0)).color(t.red)).wrap());
    }
    if app.practice.loading.is_some() {
        say(ui, t, "Reading the file…");
    }
    if let Some(track) = app.practice.track.clone() {
        let p = &mut app.practice;
        let a = slider(ui, t, "Recording", &mut p.gain, 0.0..=1.5);
        let b = slider(ui, t, "Score", &mut p.own, 0.0..=1.0);
        if a || b {
            app.send_backing();
        }
        say(ui, t, format!("{} long. Tell it where bars begin, and both stay together.", clock(track.secs())));
        let mut new = None;
        let passes = app.perf.passes.len();
        for (i, m) in r.marks.iter().enumerate().take(if r.marks.len() > 8 { 4 } else { 8 }) {
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    ui.add_sized([58.0, 20.0], Label::new(RichText::new(app.perf.passes.get(m.0).map_or("–".into(), |p| format!("Bar {}", crate::staffdraw::bar_number(app.s(), p.bar)))).font(narrow(14.0))));
                    let mut s = m.1 as f32;
                    if number(ui, "Begins at, in seconds", &mut s, -60.0..=track.secs() as f32, 0.02, " s") {
                        let mut v = r.marks.clone();
                        v[i].1 = s as f64;
                        new = Some(v);
                    }
                    if ui.small_button("×").on_hover_text("Remove this point").clicked() {
                        let mut v = r.marks.clone();
                        v.remove(i);
                        new = Some(v);
                    }
                });
            });
        }
        if r.marks.len() > 8 {
            say(ui, t, format!("and {} more bars", r.marks.len() - 4));
        }
        let taps = app.practice.taps.clone();
        if let Some((from, list)) = taps {
            let next = from + list.len();
            let name = app.perf.passes.get(next).map(|p| format!("Bar {} begins now", crate::staffdraw::bar_number(app.s(), p.bar)));
            ui.horizontal_wrapped(|ui| {
                if let Some(name) = &name {
                    if ui.add_enabled(app.speaker.playing(), Button::new(RichText::new(name).font(bold(15.0))).min_size(vec2(130.0, 40.0))).clicked() {
                        let at = app.sync().recording(app.speaker.at());
                        app.practice.taps.as_mut().unwrap().1.push(at);
                    }
                }
                if name.is_none() || ui.button("Done").clicked() {
                    let mut v: Vec<(usize, f64)> = r.marks.iter().copied().filter(|m| m.0 < from || m.0 >= next).collect();
                    v.extend(list.iter().enumerate().map(|(i, s)| (from + i, *s)));
                    v.sort_by_key(|m| m.0);
                    if !list.is_empty() {
                        new = Some(v);
                    }
                    app.practice.taps = None;
                    app.speaker.stop();
                }
            });
            say(ui, t, "Click at the first beat of each bar you hear. A few bars are enough when the tempo is steady.");
        } else {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Tap the bars").on_hover_text("Plays the recording from the selected bar; click along at each first beat").clicked() {
                    let i = app.pass_here();
                    app.practice.taps = Some((i, vec![]));
                    app.looping = false;
                    app.speed = 1.0;
                    let at = app.perf.passes.get(i).map_or(0.0, |p| p.at);
                    // One bar earlier, or from the start of the recording for the first one.
                    let at = if i == 0 { app.sync().score(0.0) } else { app.perf.passes[i - 1].at.min(at) };
                    app.play_at(at);
                }
                if ui.button("Set the selected bar").on_hover_text("Adds a point for the selected bar, or the one playing, that you can move").clicked() {
                    let i = app.pass_here().min(passes.saturating_sub(1));
                    let s = app.perf.passes.get(i).map_or(0.0, |p| app.sync().recording(p.at));
                    let mut v: Vec<_> = r.marks.iter().copied().filter(|m| m.0 != i).collect();
                    v.push((i, (s * 100.0).round() / 100.0));
                    v.sort_by_key(|m| m.0);
                    new = Some(v);
                }
            });
        }
        if let Some(v) = new {
            app.edit_smooth("Recording in time", |s| s.recording.marks = v.clone());
            app.refresh_perf();
            app.send_backing();
        }
    }
    // Videos play in the browser, from the bar chosen here.
    let mut link = if app.practice.link.is_empty() { r.link.clone() } else { app.practice.link.clone() };
    let e = ui.add(TextEdit::singleline(&mut link).hint_text("Link to a video, https://…").desired_width(ui.available_width() - 8.0));
    if e.changed() {
        app.practice.link = link.clone();
    }
    if e.lost_focus() && link != r.link {
        app.edit("Link to a video", |s| s.recording.link = link.trim().to_string());
        app.practice.link.clear();
    }
    if !r.link.is_empty() {
        let secs = app.perf.passes.get(app.pass_here()).map_or(0.0, |p| app.sync().recording(p.at));
        match at_time(&r.link, secs) {
            Some(u) => {
                if ui.button(format!("Watch from {}", clock(secs))).on_hover_text("Opens the video in your browser at the selected bar").clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(u));
                }
            }
            None => say(ui, t, "A link begins with https://"),
        }
    }
}

fn tuner(ui: &mut Ui, app: &mut App, t: &Theme) {
    head(ui, t, "Tuner");
    let staff = app.fret_player().and_then(|p| app.s().staves.iter().position(|x| x.player == p && x.kind == StaffKind::Tab));
    let (open, cents): (Vec<u8>, Vec<i16>) = match staff {
        Some(i) => {
            let st = &app.s().staves[i];
            // As the strings are without the capo.
            (st.tuning.clone(), (0..st.tuning.len()).map(|k| st.cents.get(k).copied().unwrap_or(0)).collect())
        }
        None => (GUITAR_TUNING.to_vec(), vec![0; 6]),
    };
    let on = app.practice.tuner.on();
    if ui.button(if on { "Stop listening" } else { "Listen" }).clicked() {
        if on {
            app.practice.tuner.stop();
        } else {
            app.practice.tuner.start();
        }
    }
    if let Some(p) = &app.practice.tuner.problem {
        ui.add(Label::new(RichText::new(p).font(narrow(13.0)).color(t.red)).wrap());
    }
    row(ui, t, "A is", |ui| number(ui, "A above middle C, in hertz", &mut app.practice.a4, 400.0..=480.0, 0.2, " Hz"));
    if !on {
        return say(ui, t, "Play all the open strings, or one. Each shows how far it is from the tuning of this instrument.");
    }
    let k = app.practice.a4 / 440.0;
    let want: Vec<f32> = open.iter().zip(&cents).map(|(o, c)| hertz(*o as f32 + *c as f32 / 100.0) * k).collect();
    app.practice.tuner.update(&want);
    for (i, o) in open.iter().enumerate() {
        let r = app.practice.tuner.now.get(i).copied().flatten();
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, 0.0, t.raised);
        let name = Pitch::from_midi(*o as i32, 0).name();
        p.text(rect.left_center() + vec2(6.0, 0.0), Align2::LEFT_CENTER, format!("{} {name}", i + 1), bold(14.0), if r.is_some() { t.text } else { t.dim });
        let line = Rect::from_min_max(rect.min + vec2(52.0, 4.0), rect.max - vec2(48.0, 4.0));
        p.vline(line.center().x, line.y_range(), Stroke::new(2.0_f32, t.edge));
        let mut words = "–".to_string();
        if let Some(r) = r {
            let fine = r.cents.abs() < 3.0;
            let x = line.center().x + (r.cents / 50.0).clamp(-1.0, 1.0) * line.width() / 2.0;
            let c = if fine { t.ochre } else { t.red };
            p.rect_filled(Rect::from_center_size(pos2(x, line.center().y), vec2(5.0, line.height())), 0.0, c);
            words = if fine { "✓".into() } else { format!("{:+.0}", r.cents) };
        }
        p.text(rect.right_center() - vec2(6.0, 0.0), Align2::RIGHT_CENTER, &words, mono(13.0), t.text);
        resp.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, format!("String {}, {name}: {words}", i + 1)));
    }
    say(ui, t, "Left is too low, right too high, in hundredths of a half step.");
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Prefs;
    #[test]
    fn a_video_opens_at_the_bar() {
        assert_eq!(at_time("https://youtu.be/abc?si=x&t=4", 61.7).as_deref(), Some("https://youtu.be/abc?si=x&t=61"));
        assert_eq!(at_time("https://www.youtube.com/watch?v=abc", 3.0).as_deref(), Some("https://www.youtube.com/watch?v=abc&t=3"));
        assert_eq!(at_time("file:///c:/x", 3.0), None);
    }
    #[test]
    fn the_count_falls_on_the_beats() {
        let mut a = App::new(Prefs::default(), true);
        a.open_score(crate::edit::blank("", "", &["guitar"], 4, TimeSig::new(3, 4), 0, 60.0), None, true);
        a.refresh_perf();
        a.practice.count_bars = 1;
        let at = a.perf.time_of(1, 0);
        assert_eq!(a.count_in(at).iter().map(|c| ((c.0 * 100.0).round() as i32, c.1)).collect::<Vec<_>>(), [(300, true), (200, false), (100, false)]);
        // From the second beat the count begins there too.
        assert_eq!(a.count_in(a.perf.time_of(1, Q)).iter().map(|c| c.1).collect::<Vec<_>>(), [false, false, true]);
    }
    #[test]
    fn the_panel_fits_and_another_score_drops_the_recording() {
        let mut a = App::new(Prefs::default(), true);
        a.open_score(crate::staffdraw::fretdraw::tests::study("electric-guitar"), None, true);
        a.edit("r", |s| s.recording = Recording { path: "x.wav".into(), link: "https://youtu.be/abc".into(), marks: (0..5).map(|i| (i, i as f64 * 2.0)).collect() });
        a.practice.track = Some(Arc::new(Track { samples: vec![[0, 0]; 48000], rate: 48000.0 }));
        a.practice.from = Some("x.wav".into());
        (a.practice.train, a.practice.count_bars) = (true, 1);
        for tapping in [false, true] {
            a.practice.taps = tapping.then(|| (1, vec![2.0]));
            let ctx = Context::default();
            crate::look::install_fonts(&ctx);
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(190.0, 1500.0))), ..Default::default() };
            let _ = ctx.run(input, |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    super::show(ui, &mut a, &Theme::NIGHT);
                    assert!(ui.min_rect().width() <= 191.0, "{} wide", ui.min_rect().width());
                });
            });
        }
        assert!(a.practice.track.is_some());
        a.open_score(crate::sample::sample(), None, true);
        assert!(a.practice.track.is_none() && a.s().recording == Recording::default());
    }
    #[test]
    fn a_passage_is_kept_when_something_else_is_selected() {
        let mut a = App::new(Prefs::default(), true);
        a.open_score(crate::sample::sample(), None, true);
        a.set_ab(Some((2, 0)), Some((4, 0)));
        assert!(a.looping);
        a.select_all();
        assert_eq!(a.practice.ab, Some(((2, 0), (4, 0))));
        a.set_ab(None, Some((1, 0)));
        assert!(a.practice.ab.unwrap().1 > (2, 0), "an end before the beginning isn't taken");
        a.set_ab(None, None);
        assert!(!a.looping && a.practice.ab.is_none());
    }
}
