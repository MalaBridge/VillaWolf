//! Text fonts for scores: the ones that come with VillaWolf and the ones on this computer.
//! A font is only read when a score uses it.

use crate::draw::{text_font, Font, Loaded};
use fontdb::{Database, Family, Query, Style, Weight};
use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};
use ttf_parser::Face;

/// Families every copy of VillaWolf has, and what they are like.
pub const BUILT_IN: [(&str, &str); 9] = [
    ("PT Serif", "VillaWolf's own look"),
    ("Edwin", "made for scores, like New Century Schoolbook"),
    ("Domitian", "like Palatino"),
    ("Liberation Serif", "like Times New Roman"),
    ("Old Standard", "like books from 1900"),
    ("PT Sans", "plain, without serifs"),
    ("Quicksand", "modern and round"),
    ("Anton", "tall and heavy like Impact, for titles"),
    ("Petaluma Script", "handwritten, for jazz"),
];
/// family, bold, italic
const FILES: [(&str, bool, bool, &[u8]); 16] = [
    ("Quicksand", false, false, include_bytes!("../assets/fonts/Quicksand-Regular.ttf")),
    ("Quicksand", true, false, include_bytes!("../assets/fonts/Quicksand-Bold.ttf")),
    ("Anton", false, false, include_bytes!("../assets/fonts/Anton-Regular.ttf")),
    ("Edwin", false, false, include_bytes!("../assets/fonts/Edwin-Roman.otf")),
    ("Edwin", false, true, include_bytes!("../assets/fonts/Edwin-Italic.otf")),
    ("Edwin", true, false, include_bytes!("../assets/fonts/Edwin-Bold.otf")),
    ("Edwin", true, true, include_bytes!("../assets/fonts/Edwin-BdIta.otf")),
    ("Domitian", false, false, include_bytes!("../assets/fonts/Domitian-Roman.otf")),
    ("Domitian", false, true, include_bytes!("../assets/fonts/Domitian-Italic.otf")),
    ("Domitian", true, false, include_bytes!("../assets/fonts/Domitian-Bold.otf")),
    ("Domitian", true, true, include_bytes!("../assets/fonts/Domitian-BoldItalic.otf")),
    ("Liberation Serif", false, false, include_bytes!("../assets/fonts/LiberationSerif-Regular.ttf")),
    ("Liberation Serif", false, true, include_bytes!("../assets/fonts/LiberationSerif-Italic.ttf")),
    ("Liberation Serif", true, false, include_bytes!("../assets/fonts/LiberationSerif-Bold.ttf")),
    ("Liberation Serif", true, true, include_bytes!("../assets/fonts/LiberationSerif-BoldItalic.ttf")),
    ("Petaluma Script", false, false, include_bytes!("../assets/fonts/PetalumaScript.otf")),
];

/// Faces in use beyond the first few: where `Font::Extra(n)` points.
#[derive(Default)]
struct Used {
    faces: Vec<&'static Loaded>,
    /// By family: regular, italic, bold, bold italic.
    by: HashMap<String, [Option<Font>; 4]>,
}
static USED: RwLock<Option<Used>> = RwLock::new(None);

pub(crate) fn extra(n: u16) -> &'static Loaded {
    USED.read().unwrap().as_ref().expect("a face in use").faces[n as usize]
}
pub fn is_built_in(family: &str) -> bool {
    BUILT_IN.iter().any(|f| f.0 == family)
}
/// The face for some words. A style the family doesn't have becomes the nearest one it has, and a
/// family this computer doesn't have becomes the built-in one most like it.
pub fn face(family: &str, bold: bool, italic: bool) -> Font {
    if crate::draw::TEXT_FONTS.contains(&family) {
        return text_font(family, bold, italic);
    }
    let i = bold as usize * 2 + italic as usize;
    if let Some(f) = USED.read().unwrap().as_ref().and_then(|u| u.by.get(family)?[i]) {
        return f;
    }
    let data = FILES.iter().filter(|f| f.0 == family).min_by_key(|f| (f.1 != bold) as u8 * 2 + (f.2 != italic) as u8).map(|f| (f.3, 0));
    let found = data.or_else(|| system().read(family, bold, italic)).and_then(|(d, n)| Face::parse(d, n).ok());
    let new = match found {
        Some(f) => Ok(Loaded::new(f)),
        None => Err(face(stand_in(family), bold, italic)),
    };
    let mut w = USED.write().unwrap();
    let u = w.get_or_insert_with(Used::default);
    // Another thread may have been here in the meantime.
    if let Some(f) = u.by.get(family).and_then(|x| x[i]) {
        return f;
    }
    let f = match new {
        Ok(l) => {
            u.faces.push(Box::leak(Box::new(l)));
            Font::Extra(u.faces.len() as u16 - 1)
        }
        Err(f) => f,
    };
    u.by.entry(family.into()).or_default()[i] = Some(f);
    f
}
/// Whether a family has a bold and an italic of its own.
pub fn styles(family: &str) -> (bool, bool) {
    match family {
        "PT Serif" | "Old Standard" => (true, true),
        "PT Sans" => (true, false),
        _ if is_built_in(family) => (FILES.iter().any(|f| f.0 == family && f.1), FILES.iter().any(|f| f.0 == family && f.2)),
        _ => {
            let of = || system().db.faces().filter(|f| f.families.iter().any(|n| n.0 == family));
            if of().next().is_none() {
                return styles(stand_in(family));
            }
            (of().any(|f| f.weight.0 >= 600), of().any(|f| f.style != Style::Normal))
        }
    }
}
/// The built-in family most like one that is missing.
pub fn stand_in(family: &str) -> &'static str {
    let f = family.to_lowercase();
    let has = |v: &[&str]| v.iter().any(|x| f.contains(x));
    if has(&["palatino", "palladio", "antiqua", "pagella"]) {
        "Domitian"
    } else if has(&["script", "hand", "jazz", "inkpen", "reprise", "chalk", "comic", "marker"]) {
        "Petaluma Script"
    } else if has(&["impact", "haettenschweiler"]) {
        "Anton"
    } else if has(&["times", "tinos", "termes", "opus", "nimbus roman"]) {
        "Liberation Serif"
    } else if has(&["schoolbook", "century", "schola"]) {
        "Edwin"
    } else if has(&["arial", "helvetica", "sans", "calibri", "verdana", "tahoma", "segoe", "futura", "gothic"]) {
        "PT Sans"
    } else {
        "PT Serif"
    }
}
pub fn is_here(family: &str) -> bool {
    is_built_in(family) || system().db.faces().any(|f| f.families.iter().any(|n| n.0 == family))
}

struct System {
    db: Database,
    /// Families that can write words, by name.
    names: Vec<String>,
}
static SYSTEM: OnceLock<System> = OnceLock::new();
fn system() -> &'static System {
    SYSTEM.get_or_init(|| {
        let mut db = Database::new();
        db.load_system_fonts();
        let mut names: Vec<String> = db.faces().filter_map(|f| f.families.first().map(|n| (n.0.clone(), f.id))).fold(HashMap::new(), |mut m, (n, id)| {
            m.entry(n).or_insert(id);
            m
        })
        .into_iter()
        // Fonts of pictures and of notes have no letters.
        .filter(|(n, id)| !n.starts_with(['@', '.']) && !is_built_in(n) && db.with_face_data(*id, writes).unwrap_or(false))
        .map(|x| x.0)
        .collect();
        names.sort_by_key(|n| n.to_lowercase());
        System { db, names }
    })
}
fn writes(d: &[u8], n: u32) -> bool {
    struct Any;
    impl ttf_parser::OutlineBuilder for Any {
        fn move_to(&mut self, _: f32, _: f32) {}
        fn line_to(&mut self, _: f32, _: f32) {}
        fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {}
        fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {}
        fn close(&mut self) {}
    }
    Face::parse(d, n).map_or(false, |f| ['a', 'M', '1'].iter().all(|c| f.glyph_index(*c).and_then(|g| f.outline_glyph(g, &mut Any)).is_some()))
}
impl System {
    fn read(&self, family: &str, bold: bool, italic: bool) -> Option<(&'static [u8], u32)> {
        let id = self.db.query(&Query {
            families: &[Family::Name(family)],
            weight: if bold { Weight::BOLD } else { Weight::NORMAL },
            style: if italic { Style::Italic } else { Style::Normal },
            ..Default::default()
        })?;
        // Kept until VillaWolf closes: it is in use on the page.
        self.db.with_face_data(id, |d, n| writes(d, n).then(|| (&*Box::leak(d.to_vec().into_boxed_slice()), n)))?
    }
}
/// The computer's own families, once they have been looked up. The first call starts looking.
pub fn on_this_computer() -> Option<&'static [String]> {
    static ASKED: OnceLock<()> = OnceLock::new();
    if SYSTEM.get().is_none() {
        ASKED.get_or_init(|| {
            std::thread::spawn(system);
        });
    }
    SYSTEM.get().map(|s| &s.names[..])
}
