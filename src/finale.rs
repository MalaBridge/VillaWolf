//! Finale scores, `.mus` and `.musx`. The open-source converter denigma, a small program that ships
//! beside VillaWolf, turns them into MusicXML, and the usual import does the rest. Finale itself
//! isn't needed. See `tools/denigma/README.md` for how the converter is built.

use crate::model::Score;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

#[cfg(test)]
const EXTS: [&str; 2] = ["mus", "musx"];
const TOOL: &str = if cfg!(windows) { "denigma.exe" } else { "denigma" };
const PATIENCE: Duration = Duration::from_secs(90);

/// Next to the program, or in `../lib/villawolf`, where the Linux packages put it.
fn tool() -> Option<PathBuf> {
    let set = std::env::var_os("VILLAWOLF_DENIGMA").map(PathBuf::from);
    let exe = std::env::current_exe().ok().and_then(|p| p.canonicalize().ok());
    let dir = exe.as_deref().and_then(Path::parent);
    // Tests run one folder further down than the program.
    let near = dir.into_iter().flat_map(|d| [d.join(TOOL), d.join("../lib/villawolf").join(TOOL), d.join("..").join(TOOL)]);
    set.into_iter().chain(near).find(|p| p.is_file())
}

/// A folder of its own for one conversion, removed again whatever happens.
struct Desk(PathBuf);
impl Desk {
    fn new() -> std::io::Result<Desk> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let d = std::env::temp_dir().join(format!("villawolf-finale-{}-{n}-{}", std::process::id(), crate::files::now()));
        fs::create_dir(&d)?;
        Ok(Desk(d))
    }
}
impl Drop for Desk {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn import(data: &[u8], ext: &str) -> Result<(Score, Vec<String>), String> {
    let tool = tool().ok_or("The part of VillaWolf that reads Finale files is missing. It is a file called denigma that belongs beside the program; installing VillaWolf again brings it back.")?;
    let xml = convert(&tool, data, ext)?;
    let (s, mut lines) = crate::musicxml::import(&xml)?;
    lines.push("Finale's fretboard diagrams, guitar bends, slash notation and playback channels don't come across yet. If the score uses them, compare it with a printed copy.".into());
    if ext == "mus" {
        lines.push("This is one of Finale's older files, whose format was never published. Check the result against a printed copy.".into());
    }
    Ok((s, lines))
}

fn convert(tool: &Path, data: &[u8], ext: &str) -> Result<Vec<u8>, String> {
    let io = |e: std::io::Error| format!("The Finale file couldn't be prepared for reading: {e}.");
    let desk = Desk::new().map_err(io)?;
    // Plain names of our own, so nothing in the original name can be taken for an option or a pattern.
    let (from, to, log) = (desk.0.join(format!("score.{ext}")), desk.0.join("score.musicxml"), desk.0.join("log.txt"));
    fs::write(&from, data).map_err(io)?;
    let mut c = Command::new(tool);
    c.arg("export").arg(&from).arg("--musicxml").arg(&to).current_dir(&desk.0);
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(fs::File::create(&log).map_err(io)?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    let mut run = c.spawn().map_err(|e| format!("The Finale reader couldn't be started: {e}."))?;
    let start = Instant::now();
    let done = loop {
        if let Some(st) = run.try_wait().map_err(io)? {
            break Some(st);
        }
        if start.elapsed() > PATIENCE {
            let _ = run.kill();
            let _ = run.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(15));
    };
    if done.is_none() {
        return Err("Reading this Finale file took too long, so it was stopped. The file may be damaged.".into());
    }
    match fs::read(&to) {
        Ok(x) if !x.is_empty() => Ok(x),
        _ => {
            let said = String::from_utf8_lossy(&fs::read(&log).unwrap_or_default()).lines().map(str::trim).filter(|l| !l.is_empty()).last().unwrap_or("").replace(&*desk.0.to_string_lossy(), "").chars().take(300).collect::<String>();
            Err(format!("This doesn't look like a Finale score VillaWolf can read, or it is damaged. If you still have Finale, export it as MusicXML and open that.{}", if said.is_empty() { String::new() } else { format!("\nThe reader said: {said}") }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::check_sums;
    use crate::engrave::{layout, View};

    /// Point `VILLAWOLF_FINALE_TESTS` at a folder of Finale or MusicXML files to try them all.
    #[test]
    fn a_folder_of_real_files() {
        let Some(dir) = std::env::var_os("VILLAWOLF_FINALE_TESTS") else { return };
        let mut files: Vec<PathBuf> = fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).collect();
        files.sort();
        let mut bad = vec![];
        for p in files {
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
            let data = fs::read(&p).unwrap_or_default();
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            let r = std::panic::catch_unwind(|| {
                let xml = match ext.as_str() {
                    "mus" | "musx" => convert(&tool().ok_or("no reader")?, &data, &ext)?,
                    "musicxml" | "mxl" => data.clone(),
                    _ => return Ok(None),
                };
                let (s, mut l) = crate::musicxml::import(&xml)?;
                // Every note with a length of its own has to arrive.
                let text = String::from_utf8_lossy(&xml);
                let had = text.split("<note").skip(1).map(|n| n.split("</note>").next().unwrap()).filter(|n| (n.contains("<pitch>") || n.contains("<unpitched>")) && !n.contains("<grace")).count();
                if ext != "mxl" && had != s.note_count() {
                    l.insert(0, format!("COUNT {had} notes in the file, {} here", s.note_count()));
                }
                check_sums(&s)?;
                layout(&s, &View::full(&s));
                Ok::<_, String>(Some((s.bars.len(), s.staves.len(), s.note_count(), l)))
            });
            match r {
                Ok(Ok(None)) => {}
                Ok(Ok(Some((b, st, n, l)))) => println!("ok   {name}: {b} bars, {st} staves, {n} notes; {}", l.join(" | ")),
                Ok(Err(e)) => bad.push(format!("{name}: {e}")),
                Err(_) => bad.push(format!("{name}: crashed")),
            }
        }
        println!("{} refused or crashed:\n{}", bad.len(), bad.join("\n"));
        assert!(!bad.iter().any(|b| b.ends_with("crashed")), "{bad:#?}");
    }
    #[test]
    fn junk_is_refused_politely() {
        if tool().is_none() {
            return;
        }
        for e in EXTS {
            let r = import(b"not a score at all", e);
            assert!(r.is_err_and(|m| m.contains("Finale")));
        }
    }
}
