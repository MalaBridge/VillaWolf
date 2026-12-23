//! Optional MIDI keyboard. Keys arrive on a channel; the app reads them once per frame.

#[cfg(feature = "midi-input")]
use std::sync::mpsc::channel;
use std::sync::mpsc::Receiver;
use std::time::Instant;

pub struct MidiIn {
    pub ports: Vec<String>,
    pub open: Option<String>,
    pub problem: Option<String>,
    rx: Option<Receiver<(u8, bool)>>,
    down: Vec<u8>,
    last: Option<Instant>,
    #[cfg(feature = "midi-input")]
    conn: Option<midir::MidiInputConnection<()>>,
}

impl MidiIn {
    pub fn new(want: &str, quiet: bool) -> MidiIn {
        let mut m = MidiIn {
            ports: vec![],
            open: None,
            problem: None,
            rx: None,
            down: vec![],
            last: None,
            #[cfg(feature = "midi-input")]
            conn: None,
        };
        if !quiet {
            m.scan();
            if !want.is_empty() && m.ports.iter().any(|p| p == want) {
                m.connect(want, None);
            }
        }
        m
    }
    #[cfg(not(feature = "midi-input"))]
    pub fn scan(&mut self) {
        self.problem = Some("This build has no MIDI input.".into());
    }
    #[cfg(not(feature = "midi-input"))]
    pub fn connect(&mut self, _: &str, _: Option<eframe::egui::Context>) {}

    #[cfg(feature = "midi-input")]
    pub fn scan(&mut self) {
        match midir::MidiInput::new("VillaWolf") {
            Ok(i) => {
                self.ports = i.ports().iter().filter_map(|p| i.port_name(p).ok()).collect();
                self.problem = None;
            }
            Err(e) => self.problem = Some(format!("MIDI input isn't available: {e}.")),
        }
    }
    #[cfg(feature = "midi-input")]
    pub fn connect(&mut self, name: &str, ctx: Option<eframe::egui::Context>) {
        self.conn = None;
        self.open = None;
        self.rx = None;
        if name.is_empty() {
            return;
        }
        let (tx, rx) = channel();
        let r = midir::MidiInput::new("VillaWolf").map_err(|e| e.to_string()).and_then(|i| {
            let port = i.ports().into_iter().find(|p| i.port_name(p).ok().as_deref() == Some(name)).ok_or("it isn't connected any more")?;
            i.connect(
                &port,
                "villawolf-in",
                move |_, m, _| {
                    if let [st, key, vel, ..] = *m {
                        let on = st & 0xF0 == 0x90 && vel > 0;
                        if on || st & 0xF0 == 0x80 || st & 0xF0 == 0x90 {
                            let _ = tx.send((key & 127, on));
                            if let Some(c) = &ctx {
                                c.request_repaint();
                            }
                        }
                    }
                },
                (),
            )
            .map_err(|e| e.to_string())
        });
        match r {
            Ok(c) => {
                self.conn = Some(c);
                self.rx = Some(rx);
                self.open = Some(name.into());
                self.problem = None;
            }
            Err(e) => self.problem = Some(format!("Couldn't use {name}: {e}.")),
        }
    }
    /// Keys pressed since last time, and whether each joins the chord before it.
    pub fn take(&mut self) -> Vec<(u8, bool)> {
        let mut out = vec![];
        let got: Vec<(u8, bool)> = self.rx.iter().flat_map(|r| r.try_iter()).collect();
        for (k, on) in got {
            self.down.retain(|d| *d != k);
            if on {
                let chord = !self.down.is_empty() && self.last.map_or(false, |t| t.elapsed().as_millis() < 60);
                self.down.push(k);
                self.last = Some(Instant::now());
                out.push((k, chord));
            }
        }
        out
    }
}
