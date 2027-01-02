//! What is open, what is selected, and how to move around in it. No drawing here; the
//! editing actions are in `act.rs`.

use crate::draw::{Elem, What};
use crate::edit::Clip;
use crate::engrave::*;
use crate::files;
use crate::model::*;
use crate::perform::{perform_as, Performance};
use crate::sound::{Channel, Msg, Player as Speaker};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

#[derive(Clone, PartialEq, Debug)]
pub struct Range {
    /// Indexes into the score's staves, inclusive.
    pub s0: usize,
    pub s1: usize,
    pub a: (usize, Tick),
    /// Exclusive.
    pub b: (usize, Tick),
}
#[derive(Clone, PartialEq, Debug)]
pub enum Sel {
    None,
    Items(Vec<Elem>),
    Range(Range),
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Caret {
    pub staff: usize,
    pub bar: usize,
    pub tick: Tick,
    pub string: u8,
}
/// What the next note will be.
#[derive(Clone, Debug)]
pub struct Pen {
    pub dur: Dur,
    pub acc: Option<Alt>,
    pub art: u32,
    pub voice: usize,
    /// 0 normal, 1 slashed grace, 2 plain grace
    pub grace: u8,
    pub head: Option<Head>,
    /// The note that waits for the next one of the same pitch to be tied to it.
    pub tie: Option<Id>,
    pub more: Extras,
}
/// The rarer things a keypad button can put on the next notes.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Extras {
    pub trem: u8,
    pub beam: BeamMode,
    pub sub: bool,
    pub arpeggio: Option<i8>,
    pub cue: bool,
    pub paren: bool,
    /// For one note only, like the accidental itself.
    pub acc: AccMode,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Showing {
    Full,
    Part(Id),
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Pane {
    Keypad,
    Inspector,
    Mixer,
    Parts,
    History,
    Checks,
    Filter,
    Fretted,
    Neck,
    Practice,
}
impl Pane {
    pub const ALL: [(Pane, &'static str); 10] = [
        (Pane::Keypad, "Keypad"),
        (Pane::Inspector, "Inspector"),
        (Pane::Mixer, "Mixer"),
        (Pane::Parts, "Parts"),
        (Pane::History, "History"),
        (Pane::Checks, "Checks"),
        (Pane::Filter, "Filter"),
        (Pane::Fretted, "Fretted instruments"),
        (Pane::Neck, "Fretboard"),
        (Pane::Practice, "Practice"),
    ];
    pub fn name(&self) -> &'static str {
        Self::ALL.iter().find(|p| p.0 == *self).unwrap().1
    }
}
/// The keypad, the inspector or the filters as a small window over the score.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Float {
    /// It floats; else it sits in a dock like the other panes.
    pub on: bool,
    /// Shown, while it floats.
    pub open: bool,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    /// Height of what is inside, 0 to follow the contents.
    pub h: f32,
    /// The side it goes back to.
    pub left: bool,
}
impl Default for Float {
    fn default() -> Self {
        Float { on: false, open: false, x: 60.0, y: 180.0, w: 190.0, h: 0.0, left: true }
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub dark: bool,
    pub dark_paper: bool,
    pub scale: f32,
    /// Changed shortcuts: command id to key, empty for none.
    pub keys: BTreeMap<String, String>,
    pub left: Vec<Pane>,
    pub right: Vec<Pane>,
    pub float: Float,
    pub float_inspector: Float,
    pub float_filter: Float,
    pub float_fretted: Float,
    pub float_neck: Float,
    pub float_practice: Float,
    /// Widths of the two sides.
    pub left_w: f32,
    pub right_w: f32,
    pub recent: Vec<PathBuf>,
    pub autosave_secs: u32,
    pub backups: bool,
    pub volume: f32,
    pub hear_notes: bool,
    pub midi_port: String,
    pub vertical: bool,
    pub toured: bool,
    pub ribbon: bool,
    /// Play with Lobo Sounds, else with the MIDI sounds.
    pub lobo: bool,
    pub room: crate::lobo::room::Room,
    /// Play with Loba Cero, with Lobo Sounds for what it can't. Only counts when `lobo` is on too.
    pub loba: bool,
    /// Where the user says it is; empty to look for it.
    pub loba_at: String,
}
impl Prefs {
    /// The room for Lobo Sounds, when they are chosen.
    pub fn lobo_room(&self) -> Option<crate::lobo::room::Room> {
        self.lobo.then_some(self.room)
    }
    /// Everything that is chosen to play with.
    pub fn sounds(&self) -> crate::sound::Choice {
        crate::sound::Choice { lobo: self.lobo_room(), loba: (self.lobo && self.loba).then(|| crate::loba::find(&self.loba_at)).flatten() }
    }
}
impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            dark: true,
            dark_paper: false,
            scale: 1.0,
            keys: BTreeMap::new(),
            left: vec![Pane::Keypad],
            right: vec![Pane::Inspector],
            float: Float::default(),
            float_inspector: Float { x: 320.0, w: 290.0, left: false, ..Float::default() },
            float_filter: Float { x: 620.0, w: 260.0, left: false, ..Float::default() },
            float_fretted: Float { x: 260.0, y: 200.0, ..Float::default() },
            float_neck: Float { x: 240.0, y: 520.0, w: 760.0, left: false, ..Float::default() },
            float_practice: Float { x: 700.0, w: 250.0, left: false, ..Float::default() },
            left_w: 178.0,
            right_w: 232.0,
            recent: vec![],
            autosave_secs: 20,
            backups: true,
            volume: 0.8,
            hear_notes: true,
            midi_port: String::new(),
            vertical: false,
            toured: false,
            ribbon: true,
            lobo: false,
            room: Default::default(),
            loba: false,
            loba_at: String::new(),
        }
    }
}
impl Prefs {
    pub fn float_of(&self, p: Pane) -> Option<&Float> {
        match p {
            Pane::Keypad => Some(&self.float),
            Pane::Inspector => Some(&self.float_inspector),
            Pane::Filter => Some(&self.float_filter),
            Pane::Fretted => Some(&self.float_fretted),
            Pane::Neck => Some(&self.float_neck),
            Pane::Practice => Some(&self.float_practice),
            _ => None,
        }
    }
    pub fn float_mut(&mut self, p: Pane) -> Option<&mut Float> {
        match p {
            Pane::Keypad => Some(&mut self.float),
            Pane::Inspector => Some(&mut self.float_inspector),
            Pane::Filter => Some(&mut self.float_filter),
            Pane::Fretted => Some(&mut self.float_fretted),
            Pane::Neck => Some(&mut self.float_neck),
            Pane::Practice => Some(&mut self.float_practice),
            _ => None,
        }
    }
    /// Lift a pane out of its dock, or put it back on the side it came from.
    pub fn float_pane(&mut self, p: Pane, on: bool) {
        let (l, r) = (self.left.contains(&p), self.right.contains(&p));
        let Some(f) = self.float_mut(p) else { return };
        let was = f.on;
        if on && (l || r) {
            f.left = l;
        }
        let left = f.left;
        (f.on, f.open) = (on, on);
        if on || was {
            self.left.retain(|x| *x != p);
            self.right.retain(|x| *x != p);
        }
        if !on && was {
            let side = if left { &mut self.left } else { &mut self.right };
            side.insert(if matches!(p, Pane::Keypad | Pane::Filter) { 0 } else { side.len() }, p);
        }
    }
    fn path() -> PathBuf {
        files::data_dir().join("settings.json")
    }
    pub fn load() -> Prefs {
        std::fs::read_to_string(Self::path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        if let Ok(t) = serde_json::to_string_pretty(self) {
            let _ = files::write_safely(&Self::path(), t.as_bytes());
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Words {
    Lyric(u8),
    Chord,
    Figures,
    /// A polychord, where a slash stands for the line between two chords.
    Poly,
    Text(TextStyle),
    Dynamic,
    Tempo,
    Rehearsal,
    Finger,
    Diagram,
}
/// An open text field on the page.
#[derive(Clone, Debug)]
pub struct Typing {
    pub what: Words,
    pub staff: usize,
    pub bar: usize,
    pub tick: Tick,
    pub text: String,
    /// Existing object being changed.
    pub edit: Option<Elem>,
    pub fresh: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Dialog {
    New,
    Players,
    PageSetup,
    Style,
    Fonts,
    Meta,
    Export,
    Prefs,
    Help,
    Transpose,
    Tuning,
    /// Bends and the whammy bar, drawn as curves.
    Curve,
    /// The strings a note on tablature can be written on.
    Strings,
    Tuplet,
    Time,
    Key,
    Backups,
    AddBars,
    Report { title: String, lines: Vec<String> },
    /// Ask before throwing work away; holds the command to go on with.
    Unsaved(&'static str),
    ChangeInstrument,
    Status,
    Recover(Vec<PathBuf>),
    /// Every shortcut, to look at and change.
    Keys,
    /// A window of buttons: lines, clefs or symbols.
    Pick(&'static str),
    /// Draw a symbol by hand.
    Sketch,
    /// A fingering chart for a wind instrument.
    Fingers,
    /// Go to a page, or else to a bar.
    GoTo(bool),
    MicroRhythm,
    /// Give other pages the layout of one page, or other parts the layout of one part.
    CopyPage,
    CopyPart(Option<Id>),
    /// Ready-made drum patterns.
    Groove,
}

pub struct Toast {
    pub text: String,
    pub bad: bool,
    pub at: Instant,
}
/// A selected chord or rest: staff, bar, voice, id, tick.
pub type Target = (usize, usize, usize, Id, Tick);

pub struct App {
    pub score: Option<Arc<Score>>,
    pub path: Option<PathBuf>,
    pub undo: Vec<(String, Arc<Score>)>,
    pub redo: Vec<(String, Arc<Score>)>,
    pub saved: Option<Arc<Score>>,
    last_edit: Option<(String, Instant)>,
    /// Goes up with every change to the score.
    pub rev: u64,

    pub showing: Showing,
    /// Changes made in a part stay in that part.
    pub part_only: bool,
    pub strip: bool,
    pub layout: Arc<Layout>,
    layout_for: Option<(usize, Showing, bool)>,
    pub layout_ms: f32,

    /// Goes up when another score is opened.
    pub opened: u64,
    pub sel: Sel,
    pub sel_rev: u64,
    pub caret: Option<Caret>,
    pub pen: Pen,
    /// Written pitch the next letter is measured from.
    pub last_pitch: Pitch,
    pub clip: Option<Clip>,
    pub filter: Option<crate::filter::Filter>,
    pub filter_counts: crate::filter::Counts,
    /// What is typed in the search field of the filters.
    pub filter_find: String,
    pub typing: Option<Typing>,
    pub fret_typed: Option<(Instant, u8)>,

    pub tab: usize,
    pub keypad_page: usize,
    pub fretted_page: usize,
    /// The number pad was given to the fretted instruments panel.
    pub fret_pad: bool,
    pub neck: crate::neck::Neck,
    pub practice: crate::practice::Practice,
    pub dialog: Option<Dialog>,
    pub palette: Option<String>,
    pub palette_ix: usize,
    pub toasts: Vec<Toast>,
    pub prefs: Prefs,
    pub quit: bool,
    /// Bring the selection or caret into view on the next frame.
    pub reveal: bool,

    pub speaker: Speaker,
    /// The instruments of Loba Cero, while it is chosen, or why it can't be opened.
    pub cero: Option<Arc<crate::loba::Library>>,
    pub cero_problem: Option<String>,
    pub perf: Arc<Performance>,
    perf_for: usize,
    pub speed: f32,
    /// Where playback last began, in seconds.
    pub began: f64,
    pub looping: bool,
    /// Players that sound on their own because their staves were selected when playback began.
    pub alone: Option<Vec<usize>>,
    pub metro: bool,
    pub midi_in: crate::midi_in::MidiIn,

    pub session: Option<files::Session>,
    autosaved: (u64, Instant),
    /// Findings: words, where, and whether it is serious.
    pub checks: Vec<(String, Elem, bool)>,
    checks_for: u64,
}

pub fn ptr(s: &Arc<Score>) -> usize {
    Arc::as_ptr(s) as usize
}

impl App {
    /// `quiet` opens no sound, no MIDI and no recovery session: for checks and pictures.
    pub fn new(prefs: Prefs, quiet: bool) -> App {
        let mut app = App {
            score: None,
            path: None,
            undo: vec![],
            redo: vec![],
            saved: None,
            last_edit: None,
            rev: 0,
            showing: Showing::Full,
            part_only: false,
            strip: false,
            layout: Default::default(),
            layout_for: None,
            layout_ms: 0.0,
            opened: 0,
            sel: Sel::None,
            sel_rev: 0,
            caret: None,
            pen: Pen { dur: Dur::new(2, 0), acc: None, art: 0, voice: 0, grace: 0, head: None, tie: None, more: Extras::default() },
            last_pitch: Pitch::new(0, 0, 5),
            clip: None,
            filter: None,
            filter_counts: Default::default(),
            filter_find: String::new(),
            typing: None,
            fret_typed: None,
            tab: 0,
            keypad_page: 0,
            fretted_page: 0,
            fret_pad: false,
            neck: Default::default(),
            practice: Default::default(),
            dialog: None,
            palette: None,
            palette_ix: 0,
            toasts: vec![],
            quit: false,
            reveal: false,
            speaker: if quiet { Speaker::silent() } else { Speaker::new() },
            cero: None,
            cero_problem: None,
            perf: Default::default(),
            perf_for: 0,
            speed: 1.0,
            began: 0.0,
            looping: false,
            alone: None,
            metro: false,
            midi_in: crate::midi_in::MidiIn::new(&prefs.midi_port, quiet),
            session: if quiet { None } else { Some(files::Session::start()) },
            autosaved: (0, Instant::now()),
            checks: vec![],
            checks_for: u64::MAX,
            prefs,
        };
        app.choose_sound();
        app
    }

    // ------------------------------------------------------------ document

    pub fn s(&self) -> &Score {
        self.score.as_ref().expect("a score is open")
    }
    pub fn dirty(&self) -> bool {
        match (&self.score, &self.saved) {
            (Some(a), Some(b)) => !Arc::ptr_eq(a, b),
            (Some(_), None) => true,
            _ => false,
        }
    }
    pub fn title(&self) -> String {
        match (&self.path, &self.score) {
            (Some(p), _) => p.file_stem().and_then(|s| s.to_str()).unwrap_or("Score").to_string(),
            (None, Some(s)) if !s.meta.title.is_empty() => s.meta.title.clone(),
            (None, Some(_)) => "Untitled".into(),
            _ => String::new(),
        }
    }
    pub fn open_score(&mut self, s: Score, path: Option<PathBuf>, clean: bool) {
        self.speaker.stop();
        let s = Arc::new(s);
        self.saved = clean.then(|| s.clone());
        self.score = Some(s);
        self.path = path;
        self.undo.clear();
        self.redo.clear();
        self.sel = Sel::None;
        self.caret = None;
        self.typing = None;
        self.showing = Showing::Full;
        self.part_only = false;
        self.dialog = None;
        self.opened += 1;
        self.practice.new_score();
        self.changed();
        self.reveal = true;
        let missing = crate::fontui::missing(self);
        if !missing.is_empty() {
            self.warn(&missing);
        }
    }
    pub fn close_score(&mut self) {
        self.speaker.stop();
        self.score = None;
        self.saved = None;
        self.path = None;
        self.sel = Sel::None;
        self.caret = None;
        self.typing = None;
        if let Some(s) = &self.session {
            s.clear();
        }
    }
    pub fn open_path(&mut self, p: PathBuf) {
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        let name = p.file_stem().and_then(|e| e.to_str()).unwrap_or("Imported").to_string();
        let read = |p: &PathBuf| std::fs::read(p).map_err(|e| format!("Couldn't open {}: {e}.", p.display()));
        let r = match ext.as_str() {
            "musicxml" | "xml" | "mxl" => read(&p).and_then(|d| crate::musicxml::import(&d)).map(|r| (r, None)),
            "mus" | "musx" => read(&p).and_then(|d| crate::finale::import(&d, &ext)).map(|r| (r, None)),
            "mscz" | "mscx" => read(&p).and_then(|d| crate::musescore::import(&d)).map(|r| (r, None)),
            "gp" | "gpx" | "gp5" | "gp4" | "gp3" | "gtp" => read(&p).and_then(|d| crate::guitarpro::import(&d)).map(|r| (r, None)),
            "mid" | "midi" => read(&p).and_then(|d| files::midi_import(&d, &name)).map(|r| (r, None)),
            _ => files::load(&p).map(|s| ((s, vec![]), Some(p.clone()))),
        };
        match r {
            Ok(((s, lines), path)) => {
                let native = path.is_some();
                self.open_score(s, path, native);
                self.remember(p);
                if !native {
                    let mut l = vec!["The music is open as a new VillaWolf score. The original file was not changed.".to_string()];
                    if lines.is_empty() {
                        l.push("Everything in the file was recognised.".into());
                    }
                    l.extend(lines);
                    self.dialog = Some(Dialog::Report { title: format!("Imported {name}"), lines: l });
                }
            }
            Err(e) => self.dialog = Some(Dialog::Report { title: "That file couldn't be opened".into(), lines: vec![e] }),
        }
    }
    fn remember(&mut self, p: PathBuf) {
        self.prefs.recent.retain(|x| *x != p);
        self.prefs.recent.insert(0, p);
        self.prefs.recent.truncate(8);
        self.prefs.save();
    }
    pub fn save_to(&mut self, p: PathBuf) -> bool {
        let Some(s) = self.score.clone() else { return false };
        let p = if p.extension().is_none() { p.with_extension(files::EXT) } else { p };
        if self.prefs.backups {
            files::backup(p.file_stem().and_then(|s| s.to_str()).unwrap_or("Score"), &self.whole());
        }
        match files::write_safely(&p, files::to_text(&self.whole()).as_bytes()) {
            Ok(()) => {
                self.saved = Some(s);
                self.path = Some(p.clone());
                self.remember(p);
                if let Some(s) = &self.session {
                    s.clear();
                }
                self.say("Saved");
                true
            }
            Err(e) => {
                self.dialog = Some(Dialog::Report { title: "The score wasn't saved".into(), lines: vec![e] });
                false
            }
        }
    }
    /// Keep a recovery copy while there are unsaved changes.
    pub fn autosave_tick(&mut self) {
        let every = self.prefs.autosave_secs.max(5) as u64;
        if self.rev == self.autosaved.0 || self.autosaved.1.elapsed().as_secs() < every || !self.dirty() {
            return;
        }
        self.autosaved = (self.rev, Instant::now());
        if let (Some(ss), Some(_)) = (&self.session, &self.score) {
            if let Err(e) = ss.autosave(&files::to_text(&self.whole())) {
                self.warn(&format!("The recovery copy couldn't be written. {e}"));
            }
        }
    }

    pub fn say(&mut self, t: &str) {
        self.toasts.push(Toast { text: t.into(), bad: false, at: Instant::now() });
    }
    pub fn warn(&mut self, t: &str) {
        self.toasts.retain(|x| x.text != t);
        self.toasts.push(Toast { text: t.into(), bad: true, at: Instant::now() });
    }

    pub fn changed(&mut self) {
        self.rev += 1;
        self.sel_rev += 1;
        // A new score can land at the address of one that is gone, so the address alone won't do.
        (self.layout_for, self.perf_for) = (None, 0);
        self.prune();
        if self.speaker.playing() {
            self.refresh_sound();
        }
    }
    /// Change the score as one undoable step.
    pub fn edit<R>(&mut self, label: &str, f: impl FnOnce(&mut Score) -> R) -> R {
        let old = self.score.clone().expect("a score is open");
        let mut s = (*old).clone();
        let r = f(&mut s);
        self.settle(&old, &mut s);
        self.undo.push((label.into(), old));
        if self.undo.len() > 400 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.score = Some(Arc::new(s));
        self.last_edit = None;
        self.changed();
        r
    }
    /// Like `edit`, but quick repeats (dragging, a slider) count as a single step.
    pub fn edit_smooth(&mut self, label: &str, f: impl FnOnce(&mut Score)) {
        let again = self.last_edit.as_ref().map_or(false, |(l, t)| l == label && t.elapsed().as_millis() < 900);
        if again {
            self.edit_quietly(f);
        } else {
            self.edit(label, f);
        }
        self.last_edit = Some((label.into(), Instant::now()));
    }
    /// Part of the step before it: no undo entry of its own.
    pub fn edit_quietly(&mut self, f: impl FnOnce(&mut Score)) {
        let old = self.score.clone().expect("a score is open");
        let mut s = (*old).clone();
        f(&mut s);
        self.settle(&old, &mut s);
        self.score = Some(Arc::new(s));
        self.changed();
    }
    /// One moment of a drag: always worked out from the score as it was when the drag began,
    /// so the whole drag is one step to undo.
    pub fn drag_from(&mut self, base: &Arc<Score>, label: &str, f: impl FnOnce(&mut Score)) {
        let mut s = (**base).clone();
        f(&mut s);
        self.settle(base, &mut s);
        if !self.undo.last().is_some_and(|u| Arc::ptr_eq(&u.1, base)) {
            self.undo.push((label.into(), base.clone()));
            if self.undo.len() > 400 {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
        self.score = Some(Arc::new(s));
        self.last_edit = None;
        self.changed();
    }
    /// The end of a drag. One that came back to where it began leaves no step behind.
    pub fn drag_done(&mut self, base: &Arc<Score>) {
        if self.undo.last().is_some_and(|u| Arc::ptr_eq(&u.1, base)) && self.score.as_deref() == Some(&**base) {
            self.never_mind();
        }
    }
    /// Take back an edit that turned out to do nothing.
    pub fn never_mind(&mut self) {
        if let Some((_, s)) = self.undo.pop() {
            self.score = Some(s);
            self.changed();
        }
    }
    pub fn undo(&mut self) {
        if let Some((l, s)) = self.undo.pop() {
            self.redo.push((l.clone(), self.score.replace(s).unwrap()));
            self.last_edit = None;
            self.place_own();
            self.changed();
            self.say(&format!("Undid: {l}"));
        }
    }
    pub fn redo(&mut self) {
        if let Some((l, s)) = self.redo.pop() {
            self.undo.push((l.clone(), self.score.replace(s).unwrap()));
            self.last_edit = None;
            self.place_own();
            self.changed();
            self.say(&format!("Redid: {l}"));
        }
    }

    // ------------------------------------------------------------ view

    pub fn view(&self) -> View {
        let s = self.s();
        let mut v = match self.showing {
            Showing::Part(id) => s.parts.iter().find(|p| p.id == id).map_or_else(|| View::full(s), |p| View::part(s, p)),
            Showing::Full => View::full(s),
        };
        v.strip = self.strip;
        v
    }
    pub fn setup(&self) -> &PageSetup {
        let s = self.s();
        match self.showing {
            Showing::Part(id) => s.parts.iter().find(|p| p.id == id).map_or(&s.setup, |p| &p.setup),
            Showing::Full => &s.setup,
        }
    }
    /// Change the page set-up of whatever is on screen: the score or this part only.
    pub fn edit_setup(&mut self, label: &str, f: impl FnOnce(&mut PageSetup)) {
        let sh = self.showing;
        self.edit_smooth(label, move |s| match sh {
            Showing::Part(id) if s.parts.iter().any(|p| p.id == id) => f(&mut s.parts.iter_mut().find(|p| p.id == id).unwrap().setup),
            _ => f(&mut s.setup),
        });
    }
    pub fn ensure_layout(&mut self) {
        if let (Showing::Part(id), Some(s)) = (self.showing, &self.score) {
            if !s.parts.iter().any(|p| p.id == id) {
                self.showing = Showing::Full;
                self.place_own();
            }
        }
        let Some(s) = self.score.clone() else { return };
        let key = (ptr(&s), self.showing, self.strip);
        if self.layout_for != Some(key) {
            let t = Instant::now();
            self.layout = Arc::new(layout(&s, &self.view()));
            self.layout_ms = t.elapsed().as_secs_f32() * 1000.0;
            self.layout_for = Some(key);
        }
    }

    // ------------------------------------------------------------ selection

    pub fn select(&mut self, s: Sel) {
        if self.sel != s {
            self.sel = s;
            self.sel_rev += 1;
        }
    }
    /// Forget selected things that no longer exist.
    pub fn prune(&mut self) {
        let Some(s) = self.score.clone() else { return };
        let (nb, ns) = (s.bars.len(), s.staves.len());
        // A guitar staff that went out of sight hands the selection to the staff that shows the same music.
        let seen = |i: usize| match s.staves.get(i) {
            Some(st) if st.hidden => (0..ns).find(|&j| !s.staves[j].hidden && s.source(j) == s.source(i)).unwrap_or(i),
            _ => i,
        };
        match &mut self.sel {
            Sel::Items(v) => v.iter_mut().for_each(|e| {
                if let Elem::Note { staff, .. } | Elem::Rest { staff, .. } | Elem::BarRest { staff, .. } | Elem::Mark { staff, .. } | Elem::Extra { staff, .. } = e {
                    *staff = seen(*staff);
                }
            }),
            Sel::Range(r) if r.s0 < ns && r.s1 < ns => {
                let (a, b) = (seen(r.s0), seen(r.s1));
                // Both staves of a guitar were chosen: only the one in sight is left.
                (r.s0, r.s1) = (a.min(b), a.max(b));
            }
            _ => {}
        }
        if let Some(c) = &mut self.caret {
            c.staff = seen(c.staff);
        }
        let ok = |e: &Elem| match *e {
            Elem::Note { staff, bar, voice, ev, n } => staff < ns && bar < nb && s.find_event(staff, bar, voice, ev).map_or(false, |e| n < e.1.notes.len()),
            Elem::Rest { staff, bar, voice, ev } => staff < ns && bar < nb && s.find_event(staff, bar, voice, ev).map_or(false, |e| e.1.is_rest()),
            Elem::Lyric { staff, bar, voice, ev, verse } => staff < ns && bar < nb && s.find_event(staff, bar, voice, ev).map_or(false, |e| e.1.lyrics.iter().any(|l| l.verse == verse)),
            Elem::Grace { staff, bar, voice, ev } => staff < ns && bar < nb && s.find_event(staff, bar, voice, ev).map_or(false, |e| !e.1.grace.is_empty()),
            Elem::BarRest { staff, bar } => staff < ns && bar < nb,
            Elem::Mark { staff, bar, id } => staff < ns && bar < nb && s.cell(staff, bar).marks.iter().any(|m| m.id == id),
            Elem::Span { id } => s.spans.iter().any(|x| x.id == id),
            Elem::Tempo { bar, id } => bar < nb && s.bars[bar].tempos.iter().any(|t| t.id == id),
            Elem::Rehearsal { bar } => bar < nb && s.bars[bar].rehearsal.is_some(),
            Elem::Jump { bar, ix } => bar < nb && ix < s.bars[bar].jumps.len(),
            Elem::Barline { bar } | Elem::Key { bar } | Elem::Time { bar } => bar < nb,
            Elem::Repeat { bar } => bar < nb && s.bars[bar].repeat_start,
            Elem::Clef { staff, bar, .. } => staff < ns && bar < nb,
            Elem::Name { staff } => staff < ns,
            Elem::Extra { staff, bar, voice, ev, what } => staff < ns && bar < nb && s.find_event(staff, bar, voice, ev).map_or(false, |(_, e)| match what {
                What::Art(b) => e.art & (1 << b) != 0,
                What::Acc(n) => (n as usize) < e.notes.len(),
                What::Tie(n) => e.notes.get(n as usize).is_some_and(|n| n.tie),
                What::Tup => e.tup.is_some(),
                What::Finger => !e.finger.is_empty(),
                What::Lh(n) => e.notes.get(n as usize).is_some_and(|n| n.lh.is_some()),
                What::Rh(n) => e.notes.get(n as usize).is_some_and(|n| n.rh.is_some()),
                What::Str(n) => e.notes.get(n as usize).is_some_and(|n| n.circled),
                What::Stem => !e.is_rest(),
                What::Arp => e.arpeggio,
                What::Bend { n, .. } => e.notes.get(n as usize).is_some_and(|n| !n.bend.is_empty()),
                What::Hopo { n, .. } => e.notes.get(n as usize).is_some_and(|n| n.hopo),
                What::Slide { n, kind, .. } => e.notes.get(n as usize).is_some_and(|n| [n.slide != Slide::No, n.slide_in != 0, n.slide_out != 0][kind as usize]),
            }),
            Elem::Number { bar } => bar < nb,
            Elem::Change { staff, bar } => staff < ns && bar < nb,
            Elem::Tuning { staff } => staff < ns,
            Elem::Meta(_) => true,
        };
        match &mut self.sel {
            Sel::Items(v) => {
                v.retain(ok);
                if v.is_empty() {
                    self.sel = Sel::None;
                }
            }
            Sel::Range(r) => {
                r.s1 = r.s1.min(ns.saturating_sub(1));
                r.s0 = r.s0.min(r.s1);
                if r.a.0 >= nb {
                    self.sel = Sel::None;
                } else if r.b.0 >= nb {
                    r.b = (nb - 1, s.bar_len(nb - 1));
                }
            }
            Sel::None => {}
        }
        if self.caret.map_or(false, |c| c.staff >= ns || c.bar >= nb) {
            self.caret = None;
        }
    }
    /// Every selected chord or rest, in score order.
    pub fn targets(&self) -> Vec<Target> {
        let Some(s) = &self.score else { return vec![] };
        let mut out: Vec<Target> = vec![];
        match &self.sel {
            Sel::None => {}
            Sel::Items(v) => {
                for e in v {
                    if let Elem::Note { staff, bar, voice, ev, .. } | Elem::Rest { staff, bar, voice, ev } | Elem::Lyric { staff, bar, voice, ev, .. } | Elem::Extra { staff, bar, voice, ev, .. } = *e {
                        if let Some((t, _)) = s.find_event(staff, bar, voice, ev) {
                            if !out.iter().any(|o| o.3 == ev) {
                                out.push((staff, bar, voice, ev, t));
                            }
                        }
                    }
                }
            }
            Sel::Range(r) => {
                for staff in r.s0..=r.s1 {
                    if s.staves[staff].mirror.is_some() && s.source(staff) >= r.s0 && s.source(staff) <= r.s1 {
                        continue;
                    }
                    for bar in r.a.0..=r.b.0.min(s.bars.len() - 1) {
                        for (voice, evs) in s.cell(staff, bar).voices.iter().enumerate() {
                            let mut t = 0;
                            for e in evs {
                                if (bar, t) >= r.a && (bar, t) < r.b {
                                    out.push((staff, bar, voice, e.id, t));
                                }
                                t += e.ticks();
                            }
                        }
                    }
                }
            }
        }
        out.sort_by_key(|o| (o.0, o.1, o.4, o.2));
        out
    }
    pub fn has_notes(&self) -> bool {
        match &self.sel {
            Sel::None => false,
            Sel::Items(v) => v.iter().any(|e| matches!(e, Elem::Note { .. } | Elem::Rest { .. })),
            Sel::Range(_) => !self.targets().is_empty(),
        }
    }
    /// Where a new object goes: caret, else selection, else nowhere.
    pub fn anchor(&self) -> Option<(usize, usize, Tick)> {
        if let Some(c) = self.caret {
            return Some((c.staff, c.bar, c.tick));
        }
        if let Some(t) = self.targets().first() {
            return Some((t.0, t.1, t.4));
        }
        let top = || self.view().staves[0];
        match &self.sel {
            Sel::Range(r) => Some((r.s0, r.a.0, r.a.1)),
            Sel::Items(v) => v.iter().find_map(|e| match *e {
                Elem::BarRest { staff, bar } => Some((staff, bar, 0)),
                Elem::Mark { staff, bar, id } => Some((staff, bar, self.s().cell(staff, bar).marks.iter().find(|m| m.id == id).map_or(0, |m| m.tick))),
                Elem::Grace { staff, bar, voice, ev } => Some((staff, bar, self.s().find_event(staff, bar, voice, ev)?.0)),
                Elem::Span { id } => self.s().spans.iter().find(|x| x.id == id).and_then(|x| Some((self.s().staves.iter().position(|y| y.id == x.staff)?, x.b0, x.t0))),
                Elem::Clef { staff, bar, tick } => Some((staff, bar, tick)),
                Elem::Barline { bar } => Some((top(), (bar + 1).min(self.s().bars.len() - 1), 0)),
                Elem::Repeat { bar } | Elem::Key { bar } | Elem::Time { bar } | Elem::Rehearsal { bar } | Elem::Tempo { bar, .. } | Elem::Jump { bar, .. } => Some((top(), bar, 0)),
                _ => None,
            }),
            Sel::None => None,
        }
    }
    pub fn need_anchor(&mut self) -> Option<(usize, usize, Tick)> {
        let a = self.anchor();
        if a.is_none() {
            self.warn("Select a note or a bar first, so VillaWolf knows where to put it.");
        }
        a
    }
    /// The selection as a passage of whole notes.
    pub fn as_range(&self) -> Option<Range> {
        match &self.sel {
            Sel::Range(r) => Some(r.clone()),
            Sel::Items(v) => {
                let t = self.targets();
                let s = self.s();
                if t.is_empty() {
                    return v.iter().find_map(|e| match *e {
                        Elem::BarRest { staff, bar } => Some(Range { s0: staff, s1: staff, a: (bar, 0), b: (bar, s.bar_len(bar)) }),
                        _ => None,
                    });
                }
                let end = |x: &Target| (x.1, x.4 + s.find_event(x.0, x.1, x.2, x.3).map_or(0, |e| e.1.ticks()));
                Some(Range { s0: t.iter().map(|x| x.0).min()?, s1: t.iter().map(|x| x.0).max()?, a: t.iter().map(|x| (x.1, x.4)).min()?, b: t.iter().map(end).max()? })
            }
            Sel::None => None,
        }
    }
    /// First and last bar touched, both included.
    pub fn bar_range(&self) -> Option<(usize, usize)> {
        if let Some(c) = self.caret {
            return Some((c.bar, c.bar));
        }
        if let Some(r) = self.as_range() {
            return Some((r.a.0, if r.b.1 == 0 && r.b.0 > r.a.0 { r.b.0 - 1 } else { r.b.0 }));
        }
        self.anchor().map(|a| (a.1, a.1))
    }
    /// In words, for the status line and for screen readers.
    pub fn describe(&self) -> String {
        let Some(s) = &self.score else { return "No score open".into() };
        let num = |b: usize| crate::staffdraw::bar_number(s, b);
        let place = |b: usize, t: Tick| format!("bar {}, beat {}", num(b), fmt_beat(t, s.time_at(b)));
        match &self.sel {
            Sel::None => match self.caret {
                Some(c) => format!("{}, {}", s.player_of(c.staff).instr.name, place(c.bar, c.tick)),
                None => "Nothing selected".into(),
            },
            Sel::Range(r) => {
                let b1 = if r.b.1 == 0 && r.b.0 > 0 { r.b.0 - 1 } else { r.b.0 };
                let what = format!("Bars {}–{}, {} {}", num(r.a.0), num(b1), r.s1 - r.s0 + 1, if r.s0 == r.s1 { "staff" } else { "staves" });
                if self.takes_all(r) && r.s0 != r.s1 { format!("{what}, with everything above them") } else { what }
            }
            Sel::Items(v) if self.filter_active() => format!("{}: {} selected", self.filter_name().unwrap_or_default(), v.len()),
            Sel::Items(v) if v.len() > 1 => format!("{} things selected", v.len()),
            Sel::Items(v) => match v[0] {
                Elem::Note { staff, bar, voice, ev, n } => match s.find_event(staff, bar, voice, ev) {
                    Some((t, e)) => {
                        let (d, c, _) = s.shift_at(staff, bar);
                        let what = match e.slash {
                            Slash::Time => Some("Stemless slash"),
                            Slash::Rhythm => Some("Rhythm slash"),
                            Slash::Kick => Some("Kick"),
                            Slash::No => None,
                        };
                        if let Some(what) = what {
                            return format!("{what}, {}, {}, {}", e.dur.name(), s.player_of(staff).instr.name, place(bar, t));
                        }
                        let w = e.notes[n].pitch.transpose(d, c);
                        format!("{} {}, {}, {}", w.name(), e.dur.name(), s.player_of(staff).instr.name, place(bar, t))
                    }
                    None => String::new(),
                },
                Elem::Rest { staff, bar, voice, ev } => s.find_event(staff, bar, voice, ev).map_or(String::new(), |(t, e)| format!("{} rest, {}, {}", e.dur.name(), s.player_of(staff).instr.name, place(bar, t))),
                Elem::Grace { staff, bar, voice, ev } => format!("Grace notes, {}, {}", s.player_of(staff).instr.name, place(bar, s.find_event(staff, bar, voice, ev).map_or(0, |e| e.0))),
                Elem::BarRest { staff, bar } if s.cell(staff, bar).simile => format!("Repeat of the bar before, bar {}, {}", num(bar), s.player_of(staff).instr.name),
                Elem::BarRest { staff, bar } => format!("Empty bar {}, {}", num(bar), s.player_of(staff).instr.name),
                Elem::Lyric { staff, bar, voice, ev, verse } => s.find_event(staff, bar, voice, ev).and_then(|e| e.1.lyrics.iter().find(|l| l.verse == verse)).map_or(String::new(), |l| format!("Lyric “{}”", l.text)),
                Elem::Mark { staff, bar, id } => s.cell(staff, bar).marks.iter().find(|m| m.id == id).map_or(String::new(), |m| match &m.kind {
                    MarkKind::Dynamic(t) => format!("Dynamic {t}"),
                    MarkKind::Text(t, _) => format!("Text “{t}”"),
                    MarkKind::Chord(t) if t == crate::staffdraw::SAME => "Repeat of the chord before".into(),
                    MarkKind::Chord(t) if t.contains('|') => format!("Polychord {}", t.replace('|', " over ")),
                    MarkKind::Chord(t) => format!("Chord symbol {t}"),
                    MarkKind::Frets(_) => "Chord diagram".into(),
                    MarkKind::Symbol(x) => format!("Symbol “{}”", x.name()),
                    MarkKind::Figures(t) => format!("Figured bass {}", crate::figbass::spoken(t)),
                }),
                Elem::Span { id } => s.spans.iter().find(|x| x.id == id).map_or(String::new(), |x| x.kind.name().into()),
                Elem::Tempo { bar, id } => match s.bars[bar].tempos.iter().find(|t| t.id == id) {
                    Some(t) if t.capsule => format!("Style {}", t.text),
                    _ => "Tempo mark".into(),
                },
                Elem::Rehearsal { .. } => "Rehearsal mark".into(),
                Elem::Jump { bar, ix } => s.bars[bar].jumps[ix].text().into(),
                Elem::Barline { bar } => format!("Barline after bar {}", num(bar)),
                Elem::Repeat { bar } => format!("Start repeat before bar {}", num(bar)),
                Elem::Clef { .. } => "Clef".into(),
                Elem::Key { bar } => format!("Key signature, {}", key_name(s.key_at(bar))),
                Elem::Time { bar } => format!("Time signature {}/{}", s.time_at(bar).num, s.time_at(bar).den),
                Elem::Name { staff } => format!("Name of {}", s.player_of(staff).instr.name),
                Elem::Extra { staff, bar, voice, ev, what } => {
                    let name = match what {
                        What::Art(b) => art::ALL.iter().find(|a| a.0 == 1 << b).map_or("Articulation", |a| a.1),
                        What::Acc(_) => "Accidental",
                        What::Tie(_) => "Tie",
                        What::Tup => "Tuplet number",
                        What::Finger => "Fingering",
                        What::Lh(_) => "Left-hand finger",
                        What::Rh(_) => "Right-hand finger",
                        What::Str(_) => "String number",
                        What::Stem => "End of the stem",
                        What::Arp => "Arpeggio",
                        What::Slide { .. } => "Slide",
                        What::Bend { .. } => "Bend",
                        What::Hopo { .. } => "Slur of hammer-ons and pull-offs",
                    };
                    format!("{name}, {}, {}", s.player_of(staff).instr.name, place(bar, s.find_event(staff, bar, voice, ev).map_or(0, |e| e.0)))
                }
                Elem::Number { bar } => format!("Bar number {}", num(bar)),
                Elem::Tuning { staff } => format!("Tuning of {}", s.player_of(staff).instr.name),
                Elem::Change { staff, bar } => format!("Change to {}, bar {}", s.instr_at(staff, bar).name, num(bar)),
                Elem::Meta(i) => ["Title", "Subtitle", "Composer", "Lyricist", "Copyright"][i as usize].into(),
            },
        }
    }

    // ------------------------------------------------------------ moving about

    pub fn events(&self, staff: usize, bar: usize, voice: usize) -> Vec<(Tick, Event)> {
        let mut t = 0;
        self.s().cell(staff, bar).voices[voice].iter().map(|e| {
            t += e.ticks();
            (t - e.ticks(), e.clone())
        }).collect()
    }
    pub fn elem_at(&self, staff: usize, bar: usize, voice: usize, e: &Event) -> Elem {
        if e.is_rest() {
            Elem::Rest { staff, bar, voice, ev: e.id }
        } else {
            Elem::Note { staff, bar, voice, ev: e.id, n: e.notes.len() - 1 }
        }
    }
    pub fn start_input(&mut self) {
        let (staff, bar, tick) = self.anchor().unwrap_or((self.view().staves[0], 0, 0));
        if let Some(t) = self.targets().first() {
            self.pen.voice = t.2;
            if let Some((_, e)) = self.s().find_event(t.0, t.1, t.2, t.3) {
                self.pen.dur = Dur { dots: 0, ..e.dur };
            }
        }
        self.caret = Some(Caret { staff, bar, tick, string: 0 });
        self.last_pitch = self.near_pitch(staff, bar, tick);
        self.select(Sel::None);
        self.reveal = true;
    }
    pub fn stop_input(&mut self) {
        self.caret = None;
        self.pen.grace = 0;
        self.pen.art = 0;
        self.pen.tie = None;
        self.pen.more = Extras::default();
    }
    /// Stop writing with the last written note selected, or the bar the caret stood in.
    pub fn leave_writing(&mut self) {
        let Some(c) = self.caret else { return };
        let p = self.prev_event();
        self.stop_input();
        let el = p.and_then(|(st, b, v, i, _)| self.s().find_event(st, b, v, i).map(|e| self.elem_at(st, b, v, e.1)));
        self.select(Sel::Items(vec![el.unwrap_or(Elem::BarRest { staff: c.staff, bar: c.bar })]));
    }
    /// Written pitch to start guessing octaves from.
    pub fn near_pitch(&self, staff: usize, bar: usize, tick: Tick) -> Pitch {
        let s = self.s();
        let (d, c, _) = s.shift_at(staff, bar);
        for b in (bar.saturating_sub(8)..=bar).rev() {
            for (t, e) in self.events(staff, b, self.pen.voice.min(3)).iter().rev() {
                if (b, *t) < (bar, tick) && !e.is_rest() {
                    return e.notes.last().unwrap().pitch.transpose(d, c);
                }
            }
        }
        Pitch::from_diatonic(s.clef_at(staff, bar, tick).middle(), 0)
    }
    /// Arrow keys left and right. `far` moves by bars.
    pub fn go(&mut self, right: bool, far: bool) {
        if self.score.is_none() {
            return;
        }
        let nb = self.s().bars.len();
        self.reveal = true;
        if far {
            // Going by bars is for finding a place, not for writing.
            self.leave_writing();
        }
        if let Sel::Items(v) = &self.sel {
            // Marks and lines move under the arrows, as they do with the mouse.
            if !v.is_empty() && v.iter().all(|e| matches!(e, Elem::Mark { .. } | Elem::Span { .. } | Elem::Tempo { .. } | Elem::Rehearsal { .. } | Elem::Jump { .. } | Elem::Extra { .. } | Elem::Number { .. } | Elem::Change { .. } | Elem::Tuning { .. } | Elem::Name { .. } | Elem::Meta(_))) {
                let by = if far { 2.0 } else { 0.5 };
                return self.shift_items(if right { by } else { -by }, 0.0);
            }
        }
        if let Some(mut c) = self.caret {
            let evs = self.events(c.staff, c.bar, self.pen.voice);
            let len = self.s().bar_len(c.bar);
            let step = self.pen.dur.ticks();
            if right {
                c.tick = evs.iter().find(|e| e.0 > c.tick).map_or(if evs.is_empty() { (c.tick / step + 1) * step } else { len }, |e| e.0);
                if c.tick >= len {
                    if c.bar + 1 >= nb {
                        return;
                    }
                    (c.bar, c.tick) = (c.bar + 1, 0);
                }
            } else if c.tick > 0 {
                c.tick = evs.iter().rev().find(|e| e.0 < c.tick).map_or((c.tick - 1) / step * step, |e| e.0);
            } else if c.bar > 0 {
                c.bar -= 1;
                let l = self.s().bar_len(c.bar);
                c.tick = self.events(c.staff, c.bar, self.pen.voice).last().map_or((l - 1) / step * step, |e| e.0);
            }
            self.caret = Some(c);
            return;
        }
        let ts = self.targets();
        let (staff, bar, voice, tick) = match (if right { ts.last() } else { ts.first() }, self.anchor()) {
            (Some(t), _) => (t.0, t.1, t.2, t.4),
            (None, Some(a)) => (a.0, a.1, 0, a.2),
            _ => {
                let staff = self.view().staves[0];
                self.pick_edge(staff, if right { 0 } else { nb - 1 }, 0, right);
                return;
            }
        };
        if far {
            let b = if right { (bar + 1).min(nb - 1) } else { bar.saturating_sub((tick == 0) as usize) };
            self.pick_edge(staff, b, voice, true);
            return;
        }
        let evs = self.events(staff, bar, voice);
        let next = if right { evs.iter().find(|e| e.0 > tick) } else { evs.iter().rev().find(|e| e.0 < tick) };
        if let Some((_, e)) = next {
            let el = self.elem_at(staff, bar, voice, e);
            self.select(Sel::Items(vec![el]));
        } else if right && bar + 1 < nb {
            self.pick_edge(staff, bar + 1, voice, true);
        } else if !right && bar > 0 {
            self.pick_edge(staff, bar - 1, voice, false);
        }
    }
    pub fn pick_edge(&mut self, staff: usize, bar: usize, voice: usize, first: bool) {
        for v in [voice, 0, 1, 2, 3] {
            let evs = self.events(staff, bar, v);
            if let Some((_, e)) = if first { evs.first() } else { evs.last() } {
                let el = self.elem_at(staff, bar, v, e);
                self.select(Sel::Items(vec![el]));
                return;
            }
        }
        self.select(Sel::Items(vec![Elem::BarRest { staff, bar }]));
    }
    /// Move the caret or selection to the staff above or below.
    pub fn go_staff(&mut self, down: bool) {
        let staves = self.view().staves;
        let step = |st: usize| -> usize {
            let i = staves.iter().position(|x| *x == st).unwrap_or(0);
            staves[if down { (i + 1).min(staves.len() - 1) } else { i.saturating_sub(1) }]
        };
        self.reveal = true;
        if let Some(mut c) = self.caret {
            c.staff = step(c.staff);
            self.caret = Some(c);
            self.last_pitch = self.near_pitch(c.staff, c.bar, c.tick);
        } else if let Some((st, bar, tick)) = self.anchor() {
            let st = step(st);
            let evs = self.events(st, bar, 0);
            let el = match evs.iter().rev().find(|e| e.0 <= tick) {
                Some((_, e)) => self.elem_at(st, bar, 0, e),
                None => Elem::BarRest { staff: st, bar },
            };
            self.select(Sel::Items(vec![el]));
        }
    }
    /// Shift and arrows: grow or shrink a passage. dx in notes or bars, dy in staves.
    pub fn extend(&mut self, dx: i32, dy: i32, far: bool) {
        self.leave_writing();
        let Some(mut r) = self.as_range() else { return };
        let s = self.s();
        let (nb, ns) = (s.bars.len(), s.staves.len());
        if dy > 0 {
            r.s1 = (r.s1 + 1).min(ns - 1);
        } else if dy < 0 && r.s1 > r.s0 {
            r.s1 -= 1;
        } else if dy < 0 {
            r.s0 = r.s0.saturating_sub(1);
        }
        if dx != 0 {
            let (b, t) = if r.b.1 == 0 && r.b.0 > 0 { (r.b.0 - 1, s.bar_len(r.b.0 - 1)) } else { r.b };
            let len = s.bar_len(b);
            // Every place a note ends in this bar.
            let mut edges: Vec<Tick> = vec![len];
            for v in &s.cell(r.s0, b).voices {
                let mut p = 0;
                for e in v {
                    p += e.ticks();
                    edges.push(p);
                }
            }
            edges.sort();
            r.b = if dx > 0 {
                if t < len {
                    (b, if far { len } else { edges.iter().copied().find(|x| *x > t).unwrap_or(len) })
                } else if b + 1 < nb {
                    let first = self.events(r.s0, b + 1, 0).first().map(|e| e.1.ticks()).filter(|_| !far);
                    (b + 1, first.unwrap_or(s.bar_len(b + 1)))
                } else {
                    (b, len)
                }
            } else {
                let p = if far { 0 } else { edges.iter().rev().copied().find(|x| *x < t).unwrap_or(0) };
                if p == 0 && b > 0 {
                    (b - 1, s.bar_len(b - 1))
                } else {
                    (b, p)
                }
            };
            if r.b <= r.a {
                return;
            }
        }
        self.caret = None;
        self.select(Sel::Range(r));
        self.reveal = true;
    }
    pub fn select_all(&mut self) {
        let s = self.s();
        let v = self.view().staves;
        let n = s.bars.len() - 1;
        let r = Range { s0: *v.first().unwrap_or(&0), s1: *v.last().unwrap_or(&0), a: (0, 0), b: (n, s.bar_len(n)) };
        self.caret = None;
        self.select(Sel::Range(r));
    }

    // ------------------------------------------------------------ sound

    pub fn refresh_sound(&mut self) {
        self.refresh_perf();
        if self.score.is_some() {
            self.send_mix();
        }
    }
    pub fn refresh_perf(&mut self) {
        let Some(s) = self.score.clone() else { return };
        if self.perf_for != ptr(&s) {
            self.perf = Arc::new(perform_as(&s, self.prefs.lobo));
            self.perf_for = ptr(&s);
            self.speaker.load(self.perf.clone());
        }
    }
    fn open_cero(&mut self, with: &crate::sound::Choice) {
        (self.cero, self.cero_problem) = match with.loba.as_ref().map(|p| crate::loba::library(p)) {
            Some(Ok(l)) => (Some(l), None),
            Some(Err(e)) => (None, Some(e)),
            None => (None, None),
        };
    }
    /// What plays, and the room, as the settings say.
    pub fn choose_sound(&mut self) {
        let with = self.prefs.sounds();
        self.open_cero(&with);
        self.speaker.choose(with);
        self.perf_for = 0;
        // Loba Cero takes a while to open its instruments, so it may begin.
        if self.speaker.playing() || self.cero.is_some() {
            self.refresh_sound();
        }
    }
    /// One note now, with the sound of this program.
    pub fn tap(&self, program: u8, instr: Option<&Instrument>, key: u8, vel: f32, dur: f64) {
        self.tap_as(program, instr, key, 0.0, vel, dur, Default::default());
    }
    pub fn tap_as(&self, program: u8, instr: Option<&Instrument>, key: u8, fine: f32, vel: f32, dur: f64, tone: crate::strings::Tone) {
        use crate::lobo::read::{Inst, Manner};
        let inst = instr.map_or_else(|| Inst::of_program(program), Inst::of);
        let manner = Manner { inst, vib: 0.6, ..Default::default() };
        self.speaker.send(Msg::Tap(crate::perform::Hit { dur, ticks: Q, key, vel, program, manner, tone, curve: if fine == 0.0 { vec![] } else { vec![(0.0, fine)] }, ..Default::default() }));
    }
    pub fn channels(&self) -> Vec<Channel> {
        let s = self.s();
        let solo = s.players.iter().any(|p| p.solo);
        s.players.iter().map(|p| Channel { gain: if p.mute || (solo && !p.solo) { 0.0 } else { p.volume }, pan: p.pan }).collect()
    }
    /// The players of the selected staves, when that isn't everyone.
    pub fn picked_players(&self) -> Option<Vec<usize>> {
        let (Sel::Range(r), Some(s)) = (&self.sel, &self.score) else { return None };
        let mut v: Vec<usize> = (r.s0..=r.s1).filter_map(|i| s.staves.get(i)).filter_map(|x| s.players.iter().position(|p| p.id == x.player)).collect();
        v.dedup();
        let seen = self.view().staves.iter().filter_map(|i| s.staves.get(*i)).any(|x| !v.iter().any(|p| s.players[*p].id == x.player));
        (seen && !v.is_empty()).then_some(v)
    }
    pub fn send_mix(&self) {
        let mut ch = self.channels();
        if let Some(v) = &self.alone {
            for (i, (c, p)) in ch.iter_mut().zip(&self.s().players).enumerate() {
                c.gain = if v.contains(&i) { p.volume } else { 0.0 };
            }
        }
        self.speaker.send(Msg::Mix(ch, self.prefs.volume));
    }
    /// The time of the end of a passage. The start of a bar after a repeat isn't the end of the one
    /// before, so ends are looked up in the bar they close.
    fn end_of(&self, (bar, tick): (usize, Tick)) -> f64 {
        if tick == 0 && bar > 0 {
            return self.perf.time_of(bar - 1, self.s().bar_len(bar - 1));
        }
        self.perf.time_of(bar, tick)
    }
    fn loop_span(&self) -> Option<(f64, f64)> {
        if !self.looping {
            return None;
        }
        if let Some((a, b)) = self.practice.ab {
            return Some((self.perf.time_of(a.0, a.1), self.end_of(b)));
        }
        match self.as_range().filter(|r| r.a != r.b) {
            Some(r) => Some((self.perf.time_of(r.a.0, r.a.1), self.end_of(r.b))),
            None => Some((0.0, self.perf.len)),
        }
    }
    /// Start from the caret or selection, or from the top; stop if already playing.
    pub fn play(&mut self, from_start: bool) {
        if self.speaker.playing() {
            self.speaker.stop();
            return;
        }
        self.refresh_sound();
        let at = if from_start { 0.0 } else { self.anchor().map_or(0.0, |a| self.perf.time_of(a.1, a.2)) };
        self.play_at(at);
    }
    pub fn play_at(&mut self, at: f64) {
        if let Some(p) = self.speaker.problem.clone() {
            self.warn(&p);
            return;
        }
        self.refresh_sound();
        self.began = at;
        self.alone = self.picked_players();
        self.send_mix();
        if let Some(v) = &self.alone {
            let names: Vec<String> = v.iter().map(|p| self.s().players[*p].instr.name.clone()).collect();
            let names = if names.len() > 3 { format!("{} instruments", names.len()) } else { names.join(", ") };
            self.say(&format!("Playing only the selected staves: {names}. Press Escape first to hear everyone."));
        }
        self.play_changed();
        self.send_practice(at);
        self.speaker.play(at);
    }
    /// Pass on tempo, metronome and loop settings, also while playing.
    pub fn play_changed(&mut self) {
        self.speaker.send(Msg::Speed(self.speed as f64));
        self.speaker.send(Msg::Metronome(self.metro));
        self.speaker.send(Msg::Loop(self.loop_span()));
    }

    pub fn run_checks_if_shown(&mut self) {
        if self.prefs.left.contains(&Pane::Checks) || self.prefs.right.contains(&Pane::Checks) {
            self.run_checks();
        }
    }
    /// Things a copyist would query. Never blocks anything.
    pub fn run_checks(&mut self) {
        if self.checks_for == self.rev || self.score.is_none() {
            return;
        }
        self.checks_for = self.rev;
        self.checks = crate::check::check(self.s());
    }
}

pub fn fmt_beat(t: Tick, ts: TimeSig) -> String {
    let b = t as f64 / ts.beat() as f64 + 1.0;
    if (b - b.round()).abs() < 0.001 {
        format!("{}", b.round())
    } else {
        format!("{b:.2}")
    }
}
