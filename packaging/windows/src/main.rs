//! Installs VillaWolf for the person who runs it, without administrator rights. The same program,
//! kept beside VillaWolf, removes it again. Scores and settings are never touched.
#![windows_subsystem = "windows"]

use std::path::{Path, PathBuf};
use std::{env, fs};
use windows::core::{Interface, Result as Win, HSTRING, PCWSTR};
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const FILES: [(&str, &[u8]); 5] = [
    ("villawolf.exe", include_bytes!("../../../target/release/villawolf.exe")),
    ("denigma.exe", include_bytes!("../../../target/release/denigma.exe")),
    ("denigma-licenses.txt", include_bytes!("../../../target/release/denigma-licenses.txt")),
    ("CREDITS.md", include_bytes!("../../../CREDITS.md")),
    ("villawolf.ico", include_bytes!("../villawolf.ico")),
];
const REMOVER: &str = "uninstall.exe";

/// Where everything goes.
struct Place {
    dir: PathBuf,
    links: Vec<PathBuf>,
    /// Below HKEY_CURRENT_USER.
    classes: String,
    removal: String,
}
impl Place {
    fn usual() -> Option<Place> {
        let var = |k: &str| env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        let desktop = unsafe { SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None).ok().and_then(|p| p.to_string().ok()) };
        Some(Place {
            dir: var("LOCALAPPDATA")?.join("Programs").join("VillaWolf"),
            links: [Some(var("APPDATA")?.join(r"Microsoft\Windows\Start Menu\Programs\VillaWolf.lnk")), desktop.map(|d| PathBuf::from(d).join("VillaWolf.lnk"))].into_iter().flatten().collect(),
            classes: r"Software\Classes".into(),
            removal: r"Software\Microsoft\Windows\CurrentVersion\Uninstall\VillaWolf".into(),
        })
    }
    /// For checks: everything inside one folder and one key.
    fn trial(d: &Path) -> Place {
        let k = r"Software\VillaWolf-setup-check";
        Place { dir: d.join("VillaWolf"), links: vec![d.join("VillaWolf.lnk")], classes: format!(r"{k}\Classes"), removal: format!(r"{k}\Uninstall") }
    }
}

fn set(key: &str, name: &str, value: &str) -> Win<()> {
    let data: Vec<u16> = value.encode_utf16().chain([0]).collect();
    let name = HSTRING::from(name);
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &name, REG_SZ.0, Some(data.as_ptr().cast()), data.len() as u32 * 2).ok() }
}
fn link(at: &Path, dir: &Path) -> Win<()> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(&HSTRING::from(dir.join("villawolf.exe").as_path()))?;
        l.SetWorkingDirectory(&HSTRING::from(dir))?;
        l.SetIconLocation(&HSTRING::from(dir.join("villawolf.ico").as_path()), 0)?;
        l.SetDescription(&HSTRING::from("Write, play and print sheet music"))?;
        l.cast::<IPersistFile>()?.Save(&HSTRING::from(at), true)
    }
}

fn install(p: &Place) -> Result<(), String> {
    fs::create_dir_all(&p.dir).map_err(|e| format!("The folder {} can't be made: {e}", p.dir.display()))?;
    for (name, data) in FILES {
        fs::write(p.dir.join(name), data).map_err(|e| format!("{name} can't be written. If VillaWolf is open, close it and try again.\n\n{e}"))?;
    }
    let me = env::current_exe().map_err(|e| e.to_string())?;
    let remover = p.dir.join(REMOVER);
    if me != remover {
        fs::copy(&me, &remover).map_err(|e| e.to_string())?;
    }
    let exe = p.dir.join("villawolf.exe").display().to_string();
    let icon = p.dir.join("villawolf.ico").display().to_string();
    let c = &p.classes;
    let all = || -> Win<()> {
        set(&format!(r"{c}\VillaWolf.Score"), "", "VillaWolf score")?;
        set(&format!(r"{c}\VillaWolf.Score\DefaultIcon"), "", &icon)?;
        set(&format!(r"{c}\VillaWolf.Score\shell\open\command"), "", &format!("\"{exe}\" \"%1\""))?;
        set(&format!(r"{c}\.vwolf"), "", "VillaWolf.Score")?;
        let r = &p.removal;
        set(r, "DisplayName", "VillaWolf")?;
        set(r, "DisplayVersion", VERSION)?;
        set(r, "Publisher", "VillaWolf")?;
        set(r, "DisplayIcon", &icon)?;
        set(r, "InstallLocation", &p.dir.display().to_string())?;
        set(r, "UninstallString", &format!("\"{}\" --uninstall", remover.display()))?;
        p.links.iter().try_for_each(|l| link(l, &p.dir))
    };
    all().map_err(|e| format!("The files are in {}, but the shortcuts are not complete: {e}", p.dir.display()))
}

fn uninstall(p: &Place) -> Result<(), String> {
    // The program first: while it is open nothing else is taken away.
    let exe = p.dir.join("villawolf.exe");
    if exe.exists() {
        fs::remove_file(&exe).map_err(|e| format!("Close VillaWolf and try again.\n\n{e}"))?;
    }
    for f in FILES.iter().map(|f| p.dir.join(f.0)).chain(p.links.iter().cloned()) {
        let _ = fs::remove_file(f);
    }
    for k in [format!(r"{}\VillaWolf.Score", p.classes), format!(r"{}\.vwolf", p.classes), p.removal.clone()] {
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(k));
        }
    }
    // A running program can't delete itself, but it can be moved out of the way.
    let gone = env::temp_dir().join(format!("villawolf-removed-{}.exe", std::process::id()));
    let _ = fs::rename(p.dir.join(REMOVER), gone);
    let _ = fs::remove_dir(&p.dir);
    Ok(())
}

fn ask(text: &str, kind: MESSAGEBOX_STYLE) -> bool {
    unsafe { MessageBoxW(None, &HSTRING::from(text), PCWSTR(HSTRING::from("VillaWolf").as_ptr()), kind) == IDOK }
}

fn main() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let args: Vec<String> = env::args().skip(1).collect();
    let away = args.iter().any(|a| a == "--uninstall");
    if let Some(i) = args.iter().position(|a| a == "--check") {
        let p = Place::trial(Path::new(&args[i + 1]));
        let r = if away { uninstall(&p) } else { install(&p) };
        if let Err(e) = r {
            let _ = fs::write(Path::new(&args[i + 1]).join("problem.txt"), e);
            std::process::exit(1);
        }
        return;
    }
    let Some(p) = Place::usual() else {
        ask("The folder for programs was not found.", MB_ICONERROR);
        return;
    };
    let question = if away { "Remove VillaWolf from this computer?\n\nYour scores and settings stay.".to_string() } else { format!("Install VillaWolf {VERSION}?\n\nAn older version is replaced. Your scores and settings stay.") };
    if !ask(&question, MB_OKCANCEL | MB_ICONQUESTION) {
        return;
    }
    match if away { uninstall(&p) } else { install(&p) } {
        Ok(()) if away => ask("VillaWolf was removed.", MB_ICONINFORMATION),
        Ok(()) => ask("VillaWolf is installed. Open it from the Start menu or the desktop.", MB_ICONINFORMATION),
        Err(e) => ask(&e, MB_ICONERROR),
    };
}
