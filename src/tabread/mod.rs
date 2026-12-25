//! Tablature on paper, turned back into music: PDFs, scans and pictures.

pub mod fit;
pub mod found;
pub mod ink;
pub mod load;
pub mod read;
pub mod shape;
pub mod sheet;
pub mod words;

/// After the last page: settle lengths, tuning and instrument.
pub fn finish(f: &mut found::Found) {
    fit::fit(f);
    let strings = f.measures.iter().find(|m| !m.blank).map_or(6, |m| m.lines.len());
    if f.instr.is_empty() {
        f.instr = "electric-guitar".into();
    }
    if f.tuning.len() != strings {
        f.tuning = match f.instr.as_str() {
            "ukulele" if strings == 4 => vec![69, 64, 60, 67],
            _ => words::standard(strings),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Point `VILLAWOLF_TAB_LOOK` at a PDF to see what is on its pages.
    #[test]
    fn look() {
        let Some(f) = std::env::var_os("VILLAWOLF_TAB_LOOK") else { return };
        for (i, s) in sheet::pdf(std::fs::read(f).unwrap(), 2.0).unwrap().iter().enumerate() {
            println!("page {i} {}x{} signs {} (nameless {}) segs {} curves {}", s.w, s.h, s.signs.len(), s.signs.iter().filter(|x| x.text.is_empty()).count(), s.segs.len(), s.curves.len());
            if i == 0 {
                for x in s.signs.iter().take(60) {
                    print!("{:?}@{:.0},{:.0} {:.1}x{:.1}/{:.0} ", x.text, x.bb[0], x.bb[1], x.bb[2] - x.bb[0], x.bb[3] - x.bb[1], x.em);
                }
                println!();
                for x in s.segs.iter().take(25) {
                    print!("[{:.0},{:.1} {:.0},{:.1} w{:.2}] ", x.a[0], x.a[1], x.b[0], x.b[1], x.w);
                }
                println!();
            }
        }
    }
}
