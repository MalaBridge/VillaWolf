//! VillaWolf: music notation for Linux and Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod act;
mod align;
mod app;
mod canvas;
mod check;
mod commands;
mod dialogs;
mod draw;
mod edit;
mod engrave;
mod figbass;
mod files;
mod filter;
mod finale;
mod float;
mod fonts;
mod fontui;
mod fretpad;
mod guitar;
#[cfg(test)]
mod handtests;
mod guitarpro;
mod help;
mod icons;
mod jazz;
mod keypad;
mod look;
mod midi_in;
mod model;
mod musicxml;
mod xmllook;
mod panes;
mod perform;
mod place;
mod sample;
mod selftest;
mod shell;
mod sound;
mod staffdraw;
mod tabread;
mod tabreview;
mod tabscore;
#[cfg(test)]
mod tests;
mod technique;
mod texts;
mod tunings;

use eframe::egui::{ViewportBuilder, WindowLevel};
use std::path::PathBuf;

const HELP: &str = "VillaWolf, music notation

  villawolf [file]                  open a score, Finale, Guitar Pro, MusicXML or MIDI file,
                                    or a tablature as PDF or picture
  villawolf --export out.ext file   convert without a window (pdf png svg musicxml mid wav vwolf)
  villawolf --screenshot out.png    draw the window, save a picture of it and leave
  villawolf --self-test out.json    drive the app with scripted input and write the results
";

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |n: &str| args.iter().position(|a| a == n).and_then(|i| args.get(i + 1)).cloned();
    let taken: Vec<usize> = args.iter().enumerate().filter(|a| a.1.starts_with("--")).flat_map(|(i, a)| if a == "--day" { vec![i] } else { vec![i, i + 1] }).collect();
    let file = args.iter().enumerate().find(|(i, _)| !taken.contains(i)).map(|a| PathBuf::from(a.1));
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{HELP}");
        return Ok(());
    }
    if let Some(out) = value("--export") {
        std::process::exit(convert(PathBuf::from(out), file));
    }
    let shot = value("--screenshot").map(|p| shell::Shot { path: p.into(), frames: 0, asked: false, steps: value("--do").map_or(vec![], |s| s.split(';').map(String::from).collect()) });
    let test = value("--self-test").map(|p| selftest::SelfTest::new(p.into()));
    let quiet = shot.is_some() || test.is_some();
    if quiet && std::env::var_os("VILLAWOLF_DATA").is_none() {
        // Checks never touch the person's settings, backups or recovery copies.
        std::env::set_var("VILLAWOLF_DATA", std::env::temp_dir().join(format!("villawolf-check-{}", std::process::id())));
    }
    let mut prefs = app::Prefs::load();
    if args.iter().any(|a| a == "--day") {
        prefs.dark = false;
    }
    let first = !prefs.toured && prefs.recent.is_empty();
    let mut a = app::App::new(prefs, quiet);
    if let Some(f) = file {
        a.open_path(f);
    } else if first || test.is_some() {
        // The very first start shows a score, not an empty desk. The self-test needs one too.
        a.open_score(sample::sample(), None, true);
    }

    let size = value("--size").and_then(|s| s.split_once('x').and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]))).unwrap_or([1340.0, 700.0]);
    let mut v = ViewportBuilder::default().with_title("VillaWolf").with_app_id("villawolf").with_inner_size(size).with_min_inner_size([760.0, 480.0]).with_icon(look::app_icon());
    if quiet {
        v = v.with_active(false);
        if cfg!(windows) {
            v = v.with_window_level(WindowLevel::AlwaysOnBottom);
        }
    } else {
        v = v.with_maximized(true);
    }
    let opt = eframe::NativeOptions { viewport: v, persist_window: false, ..Default::default() };
    eframe::run_native("VillaWolf", opt, Box::new(move |cc| Ok(Box::new(shell::Shell::new(cc, a, shot, test)))))
}

/// Convert a file on the command line.
fn convert(out: PathBuf, file: Option<PathBuf>) -> i32 {
    let mut a = app::App::new(app::Prefs::default(), true);
    match file {
        Some(f) if tabread::load::is_page(&f) => match tabread::load::open(vec![f], &Default::default()) {
            Ok(r) => {
                eprintln!("{} fret numbers in {} bars, {} in doubt. Check the result against the page.", r.count(), r.measures.len(), r.doubts());
                a.open_score(tabscore::build(&r), None, false);
            }
            Err(e) => {
                eprintln!("{e}");
                return 1;
            }
        },
        Some(f) => a.open_path(f),
        None => a.open_score(sample::sample(), None, true),
    }
    if a.score.is_none() {
        if let Some(app::Dialog::Report { lines, .. }) = &a.dialog {
            eprintln!("{}", lines.join("\n"));
        }
        return 1;
    }
    let ext = out.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let r = match ["pdf", "png", "svg", "musicxml", "mid", "wav", "gp"].iter().position(|x| *x == ext) {
        Some(i) => dialogs::run_export(&mut a, i, &out, false, 200.0),
        None if ext == files::EXT => files::write_safely(&out, files::to_text(a.s()).as_bytes()).map(|_| vec![]),
        None => Err("Choose pdf, png, svg, musicxml, mid, wav, gp or vwolf as the ending.".into()),
    };
    match r {
        Ok(l) => {
            l.iter().for_each(|x| println!("{x}"));
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}
