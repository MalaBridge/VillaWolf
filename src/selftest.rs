//! `--self-test file.json`: opens the app as a person would, presses real keys and moves the
//! mouse through the normal input path, then reads the results from the app's own state.

use crate::app::*;
use crate::draw::Elem;
use crate::files;
use crate::model::*;
use crate::shell::Shell;
use eframe::egui::{Event, *};
use std::path::PathBuf;
use std::sync::Arc;

pub struct SelfTest {
    out: PathBuf,
    frame: u32,
    stage: usize,
    /// Frames since the stage began.
    at: u32,
    steps: Vec<serde_json::Value>,
    trail: Vec<String>,
    count: usize,
    before: Option<Arc<Score>>,
    keep: String,
    pub finished: bool,
}

fn key(k: Key, m: Modifiers) -> Vec<Event> {
    let e = |pressed| Event::Key { key: k, physical_key: Some(k), pressed, repeat: false, modifiers: m };
    let mut v = vec![e(true)];
    // Plain keys also arrive as text, exactly as from the system.
    if !m.ctrl && !m.alt && k.name().len() == 1 {
        let c = k.name().to_string();
        v.push(Event::Text(if m.shift { c } else { c.to_lowercase() }));
    }
    v.push(e(false));
    v
}
/// A key on the number pad: the same key, from another place.
fn pad(k: Key, place: Key) -> Vec<Event> {
    let mut v = key(k, Modifiers::NONE);
    for e in &mut v {
        if let Event::Key { physical_key, .. } = e {
            *physical_key = Some(place);
        }
    }
    v
}
const CTRL: Modifiers = Modifiers { alt: false, ctrl: true, shift: false, mac_cmd: false, command: true };

impl SelfTest {
    pub fn new(out: PathBuf) -> SelfTest {
        SelfTest { out, frame: 0, stage: 0, at: 0, steps: vec![], trail: vec![], count: 0, before: None, keep: String::new(), finished: false }
    }
    fn step(&mut self, name: &str, passed: bool, detail: String) {
        self.steps.push(serde_json::json!({"step": name, "passed": passed, "detail": detail}));
        self.stage += 1;
        self.at = 0;
        self.trail.clear();
    }
    /// Called before every frame with the input about to be handled.
    pub fn feed(&mut self, sh: &mut Shell, raw: &mut RawInput) {
        // The person's own mouse and keyboard stay out of the test.
        raw.events.retain(|e| matches!(e, Event::Screenshot { .. }));
        raw.focused = true;
        self.frame += 1;
        self.at += 1;
        if self.finished || self.frame < 20 {
            self.at = 0;
            return;
        }
        let at = self.at;
        let mut press = |k: Key, m: Modifiers| {
            raw.modifiers = m;
            raw.events.extend(key(k, m));
        };
        let a = &mut sh.app;
        match self.stage {
            0 => {
                let ok = sh.seen.canvas && sh.seen.ribbon > 20 && sh.seen.docks == 2 && !sh.seen.status.is_empty() && a.layout.pages.len() >= 2;
                let d = format!("score page, {} ribbon buttons, {} side panes and the status line “{}” were drawn", sh.seen.ribbon, sh.seen.docks, sh.seen.status);
                self.step("hud", ok, d);
            }
            // Walk through the melody.
            1 => match at {
                1 => press(Key::Home, Modifiers::NONE),
                5 | 9 | 13 | 17 => {
                    self.trail.push(a.describe());
                    press(Key::ArrowRight, Modifiers::NONE);
                }
                21 => press(Key::PageDown, Modifiers::ALT),
                25 => {
                    self.trail.push(a.describe());
                    let mut t = self.trail.clone();
                    t.dedup();
                    let ok = t.len() == 5;
                    let d = format!("the selection went: {}", self.trail.join(" → "));
                    self.step("move", ok, d);
                }
                _ => {}
            },
            // Write four notes with the keyboard.
            2 => match at {
                1 => press(Key::Escape, Modifiers::NONE),
                3 => press(Key::Home, Modifiers::NONE),
                5 => {
                    self.before = a.score.clone();
                    self.count = a.s().note_count();
                    press(Key::N, Modifiers::NONE);
                }
                8 => raw.events.extend(pad(Key::Num3, Key::F23)),
                11 => press(Key::C, Modifiers::NONE),
                14 => press(Key::D, Modifiers::NONE),
                17 => press(Key::E, Modifiers::NONE),
                20 => press(Key::F, Modifiers::NONE),
                23 => press(Key::A, Modifiers::SHIFT),
                // The same digit above the letters adds a third.
                25 => press(Key::Num3, Modifiers::NONE),
                28 => {
                    let staff = a.caret.map_or(0, |c| c.staff);
                    let got: Vec<String> = a.events(staff, 0, 0).iter().take(4).map(|(_, e)| format!("{} {}", e.dur.name(), e.notes.iter().map(|n| n.pitch.transpose(a.s().shift_at(staff, 0).0, a.s().shift_at(staff, 0).1).name()).collect::<Vec<_>>().join("+"))).collect();
                    let ok = got.len() == 4 && got.iter().all(|g| g.starts_with("eighth")) && got[0].contains('C') && got[1].contains('D') && got[2].contains('E') && got[3].contains('F') && got[3].contains('A') && got[3].contains('C') && crate::edit::check_sums(a.s()).is_ok();
                    let d = format!("3 on the number pad, then C, D, E, F, Shift+A and 3 above the letters wrote: {}; the score went from {} to {} notes", got.join(", "), self.count, a.s().note_count());
                    self.step("act", ok, d);
                }
                _ => {}
            },
            3 => match at {
                1 => press(Key::Escape, Modifiers::NONE),
                4..=20 if at % 2 == 0 && !a.undo.is_empty() => press(Key::Z, CTRL),
                24 => {
                    let ok = a.undo.is_empty() && self.before.as_ref().zip(a.score.as_ref()).map_or(false, |(x, y)| Arc::ptr_eq(x, y));
                    let d = format!("Ctrl+Z took back {} steps and the score is exactly as it was", a.redo.len());
                    self.step("undo", ok, d);
                }
                _ => {}
            },
            // Click a note, then drag it up two steps.
            4 => {
                let find = |sh: &Shell| {
                    let s = sh.app.s();
                    // First note of the first staff that has one in bar 1.
                    (0..s.staves.len()).find_map(|st| s.cell(st, 0).voices[0].iter().find(|e| !e.is_rest()).map(|e| (st, e.id, e.notes[0].pitch))).unwrap()
                };
                match at {
                    1 => {
                        let (st, id, _) = find(sh);
                        let e = Elem::Note { staff: st, bar: 0, voice: 0, ev: id, n: 0 };
                        if let Some(p) = sh.canvas.screen_of(&sh.app, &e) {
                            raw.events.push(Event::PointerMoved(p));
                            self.trail.push(format!("{} {}", p.x, p.y));
                        }
                    }
                    2 | 3 | 5..=7 | 8 | 9 if !self.trail.is_empty() => {
                        if at <= 5 {
                            // The desktop may resize the window at any time; look again.
                            let (st, id, _) = find(sh);
                            if let Some(p) = sh.canvas.screen_of(&sh.app, &Elem::Note { staff: st, bar: 0, voice: 0, ev: id, n: 0 }) {
                                self.trail[0] = format!("{} {}", p.x, p.y);
                            }
                        }
                        let v: Vec<f32> = self.trail[0].split(' ').map(|x| x.parse().unwrap()).collect();
                        let p = pos2(v[0], v[1]);
                        let b = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
                        let sp = sh.canvas.space(&sh.app);
                        match at {
                            2 => raw.events.push(b(p, true)),
                            3 => {
                                raw.events.push(b(p, false));
                            }
                            5 => {
                                self.keep = sh.app.describe();
                                raw.events.push(b(p, true));
                            }
                            // Far enough to count as a drag on a small page too, then to the place.
                            6 => raw.events.push(Event::PointerMoved(p - vec2(0.0, (sp * 0.7).max(12.0)))),
                            7 => raw.events.push(Event::PointerMoved(p - vec2(0.0, sp * 1.02))),
                            8 => raw.events.push(b(p - vec2(0.0, sp * 1.02), false)),
                            _ => raw.events.push(Event::PointerGone),
                        }
                    }
                    12 => {
                        let was = self.before.as_ref().unwrap();
                        let (st, id, now) = find(sh);
                        let old = was.find_event(st, 0, 0, id).unwrap().1.notes[0].pitch;
                        let ok = !self.keep.is_empty() && self.keep != "Nothing selected" && now.diatonic() - old.diatonic() == 2;
                        let d = format!("a click selected “{}”; dragging moved it from {} to {}", self.keep, old.name(), now.name());
                        self.step("mouse", ok, d);
                    }
                    _ => {}
                }
            }
            5 => match at {
                1 => press(Key::Comma, Modifiers::NONE),
                4 => raw.events.push(Event::Text("triplet".into())),
                8 => {
                    let ok = sh.seen.found.first() == Some(&"tup.3");
                    self.keep = format!("typing “triplet” into the command search found {:?} first", sh.seen.found.first().and_then(|i| crate::commands::get(i)).map(|c| c.name));
                    self.trail.push(ok.to_string());
                    press(Key::Escape, Modifiers::NONE);
                }
                12 => {
                    let ok = self.trail[0] == "true" && a.palette.is_none();
                    let d = self.keep.clone();
                    self.step("search", ok, d);
                }
                _ => {}
            },
            // Typing words on the page.
            6 => match at {
                1 => {
                    let st = (0..a.s().staves.len()).find(|&i| a.s().player_of(i).family == "Voice").unwrap_or(0);
                    let e = a.events(st, 0, 0)[0].1.clone();
                    let e = a.elem_at(st, 0, 0, &e);
                    a.select(Sel::Items(vec![e]));
                }
                3 => press(Key::L, Modifiers { alt: true, ..CTRL }),
                7 => raw.events.push(Event::Text("Wolf".into())),
                9 => raw.events.push(Event::Text(" ".into())),
                12 => raw.events.push(Event::Text("song".into())),
                14 => press(Key::Enter, Modifiers::NONE),
                18 => {
                    let w: Vec<String> = a.s().staves.iter().flat_map(|s| s.cells[0].voices[0].iter()).flat_map(|e| e.lyrics.iter()).filter(|l| l.verse == 1).map(|l| l.text.clone()).collect();
                    self.step("words", w == ["Wolf", "song"], format!("verse 2 now reads: {}", w.join(" ")));
                }
                _ => {}
            },
            7 => {
                let p = files::data_dir().join("self-test.vwolf");
                let saved = a.save_to(p.clone());
                let same = files::load(&p).map_or(false, |s| s == *a.s());
                self.step("save", saved && same && !a.dirty(), format!("saved and read back {} notes; the copy is {}", a.s().note_count(), if same { "identical" } else { "different" }));
            }
            8 => {
                let perf = Arc::new(crate::perform::perform(a.s()));
                let mut e = crate::sound::Engine::new(22050.0);
                let mut tabs = Default::default();
                crate::sound::tables(&perf, 22050.0, &mut tabs);
                e.handle(crate::sound::Msg::Load(perf.clone(), tabs));
                e.handle(crate::sound::Msg::Mix(a.channels(), 0.8));
                e.handle(crate::sound::Msg::Play(0.0));
                let mut buf = vec![0.0f32; 22050 * 4];
                buf.chunks_mut(512).for_each(|c| e.render(c));
                let peak = buf.iter().fold(0.0f32, |m, x| m.max(x.abs()));
                self.step("sound", peak > 0.02 && peak <= 1.0, format!("the first two seconds of playback hold {} notes, peak level {peak:.2}", perf.hits.iter().filter(|h| h.at < 2.0).count()));
            }
            _ => {
                let t = serde_json::json!({"version": 1, "steps": self.steps});
                if let Err(e) = files::write_safely(&self.out, serde_json::to_string_pretty(&t).unwrap().as_bytes()) {
                    eprintln!("{e}");
                }
                self.finished = true;
            }
        }
    }
}
