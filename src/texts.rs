//! The kinds of text in a score, and how each of them looks.

use crate::draw::{Elem, Font};
use crate::model::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Title,
    Subtitle,
    Composer,
    Lyricist,
    Copyright,
    Pages,
    Names,
    Lyrics,
    Chords,
    Tempo,
    Gradual,
    Rehearsal,
    Capsule,
    Technique,
    Expression,
    Plain,
    Boxed,
    Changes,
    Jumps,
    Endings,
    Octaves,
    Guitar,
    Numbers,
}
use Kind::*;
pub struct About {
    pub kind: Kind,
    /// Its name in the file.
    pub key: &'static str,
    pub name: &'static str,
    /// Words to show it with.
    pub sample: &'static str,
    pub bold: bool,
    pub italic: bool,
}
const fn a(kind: Kind, key: &'static str, name: &'static str, sample: &'static str, bold: bool, italic: bool) -> About {
    About { kind, key, name, sample, bold, italic }
}
pub const KINDS: [About; 23] = [
    a(Title, "title", "Title", "Night March", true, false),
    a(Subtitle, "subtitle", "Subtitle", "for small orchestra", false, true),
    a(Composer, "composer", "Composer", "Clara Schumann", true, false),
    a(Lyricist, "lyricist", "Words by", "Words by the composer", false, false),
    a(Copyright, "copyright", "Copyright", "© 2026", false, false),
    a(Pages, "pages", "Page numbers and headings", "Violin, page 12", false, false),
    a(Names, "names", "Instrument names", "Clarinet in B♭", false, false),
    a(Lyrics, "lyrics", "Lyrics", "Wie schön leuchtet", false, false),
    a(Chords, "chords", "Chord symbols", "E♭maj7", true, false),
    a(Tempo, "tempo", "Tempo", "Allegro moderato", true, false),
    a(Gradual, "gradual", "rit. and accel.", "rit.", true, true),
    a(Rehearsal, "rehearsal", "Rehearsal marks", "A", true, false),
    a(Capsule, "capsule", "Drum part labels", "FILL", true, false),
    a(Technique, "technique", "Technique", "pizz.", false, false),
    a(Expression, "expression", "Expression", "dolce", false, true),
    a(Plain, "plain", "Plain text", "Play second time only", false, false),
    a(Boxed, "boxed", "Text in a box", "Solo", false, false),
    a(Changes, "changes", "Instrument changes", "To Flute", true, false),
    a(Jumps, "jumps", "D.C., D.S. and Fine", "D.S. al Coda", true, false),
    a(Endings, "endings", "Repeat endings", "1.", true, false),
    a(Octaves, "octaves", "Octave lines", "8va", true, true),
    a(Guitar, "guitar", "Guitar lines", "let ring", false, true),
    a(Numbers, "numbers", "Bar numbers", "17", false, true),
];
impl Kind {
    pub fn about(self) -> &'static About {
        KINDS.iter().find(|k| k.kind == self).expect("every kind is listed")
    }
    pub fn of(t: TextStyle) -> Kind {
        match t {
            TextStyle::Technique => Technique,
            TextStyle::Expression => Expression,
            TextStyle::Plain => Plain,
            TextStyle::Boxed => Boxed,
            TextStyle::Capsule => Capsule,
        }
    }
    /// These are measured on the paper; the others grow with the staff.
    pub fn on_paper(self) -> bool {
        matches!(self, Title | Subtitle | Composer | Lyricist | Copyright | Pages)
    }
}
pub const PT: f32 = 0.3528;

/// Ready to draw: the face, its size, and how much larger than usual that is.
#[derive(Clone, Copy)]
pub struct Set {
    pub font: Font,
    /// In staff spaces, or in millimetres for what is measured on the paper.
    pub size: f32,
    pub k: f32,
}
impl Style {
    /// The size a kind has when nobody changed it.
    pub fn usual_size(&self, k: Kind) -> f32 {
        let (t, ts) = (self.title_pt * PT, self.text_scale);
        match k {
            Title => t,
            Subtitle => t * 0.55,
            Composer | Lyricist => t * 0.48,
            Copyright => 2.8,
            Pages => 3.6,
            Names => 2.3,
            Lyrics | Expression => 2.3 * ts,
            Chords | Tempo => 2.5 * ts,
            Gradual => 2.4 * ts,
            Rehearsal => 3.0 * ts,
            Capsule | Technique | Plain | Boxed | Changes | Jumps => 2.2 * ts,
            Endings => 2.1,
            Octaves => 2.0,
            Guitar | Numbers => 1.9,
        }
    }
    /// How some words look: what was chosen for them, else for their kind, else the usual.
    pub fn look(&self, kind: Kind, own: &Look) -> Look {
        let (b, of) = (kind.about(), self.fonts.get(kind.about().key));
        let of = |f: &dyn Fn(&Look) -> bool| if f(own) { Some(own) } else { of.filter(|l| f(l)) };
        Look {
            family: Some(of(&|l| l.family.is_some()).and_then(|l| l.family.clone()).unwrap_or_else(|| self.text_font.clone())),
            size: Some(of(&|l| l.size.is_some()).and_then(|l| l.size).unwrap_or(1.0)),
            bold: Some(of(&|l| l.bold.is_some()).and_then(|l| l.bold).unwrap_or(b.bold)),
            italic: Some(of(&|l| l.italic.is_some()).and_then(|l| l.italic).unwrap_or(b.italic)),
        }
    }
    pub fn set(&self, kind: Kind, own: &Look) -> Set {
        let l = self.look(kind, own);
        let k = l.size.unwrap_or(1.0).clamp(0.2, 6.0);
        let font = crate::fonts::face(l.family.as_deref().unwrap_or(""), l.bold == Some(true), l.italic == Some(true));
        Set { font, size: self.usual_size(kind) * k, k }
    }
    pub fn plain_set(&self, kind: Kind) -> Set {
        self.set(kind, &Look::default())
    }
    /// Change how a kind looks. What is back to the usual isn't kept.
    pub fn change_look(&mut self, kind: Kind, f: impl FnOnce(&mut Look)) {
        let key = kind.about().key;
        let mut l = self.fonts.remove(key).unwrap_or_default();
        f(&mut l);
        if l != Look::default() {
            self.fonts.insert(key.into(), l);
        }
    }
}
impl Score {
    pub fn kind_of(&self, e: Elem) -> Option<Kind> {
        Some(match e {
            Elem::Meta(i) => [Title, Subtitle, Composer, Lyricist, Copyright][i.min(4) as usize],
            Elem::Name { .. } => Names,
            Elem::Number { .. } => Numbers,
            Elem::Lyric { .. } => Lyrics,
            Elem::Tempo { .. } => Tempo,
            Elem::Rehearsal { .. } => Rehearsal,
            Elem::Change { .. } => Changes,
            Elem::Tuning { .. } => Technique,
            Elem::Jump { bar, ix } => match self.bars.get(bar)?.jumps.get(ix)? {
                Jump::Segno | Jump::Coda => return None,
                _ => Jumps,
            },
            Elem::Span { id } => match self.spans.iter().find(|x| x.id == id)?.kind {
                SpanKind::Volta => Endings,
                SpanKind::Rit | SpanKind::Accel => Gradual,
                SpanKind::Oct8va | SpanKind::Oct8vb | SpanKind::Oct15ma | SpanKind::Oct15mb => Octaves,
                SpanKind::PalmMute | SpanKind::LetRing | SpanKind::Words | SpanKind::Barre => Guitar,
                SpanKind::Change => Technique,
                _ => return None,
            },
            Elem::Mark { staff, bar, id } => match &self.cell(staff, bar).marks.iter().find(|m| m.id == id)?.kind {
                MarkKind::Text(_, t) => Kind::of(*t),
                MarkKind::Chord(_) => Chords,
                _ => return None,
            },
            _ => return None,
        })
    }
    /// The look given to these very words. None when they only have the look of their kind.
    pub fn own_look(&self, e: Elem) -> Option<&Look> {
        self.kind_of(e)?;
        match e {
            Elem::Mark { staff, bar, id } => self.cell(staff, bar).marks.iter().find(|m| m.id == id).map(|m| &m.look),
            Elem::Tempo { bar, id } => self.bars[bar].tempos.iter().find(|m| m.id == id).map(|m| &m.look),
            Elem::Rehearsal { bar } => self.bars[bar].rehearsal.as_ref().map(|m| &m.look),
            Elem::Lyric { staff, bar, voice, ev, verse } => self.find_event(staff, bar, voice, ev)?.1.lyrics.iter().find(|l| l.verse == verse).map(|l| &l.look),
            _ => None,
        }
    }
    /// Change the look of chosen words. Those without a look of their own change with their kind.
    pub fn change_looks(&mut self, v: &[Elem], f: impl Fn(&mut Look)) {
        let mut kinds: Vec<Kind> = vec![];
        for &e in v {
            let Some(kind) = self.kind_of(e) else { continue };
            if self.own_look(e).is_none() {
                if !kinds.contains(&kind) {
                    kinds.push(kind);
                    self.style.change_look(kind, &f);
                }
                continue;
            }
            match e {
                Elem::Mark { staff, bar, id } => self.cell_mut(staff, bar).marks.iter_mut().filter(|m| m.id == id).for_each(|m| f(&mut m.look)),
                Elem::Tempo { bar, id } => self.bar_mut(bar).tempos.iter_mut().filter(|m| m.id == id).for_each(|m| f(&mut m.look)),
                Elem::Rehearsal { bar } => self.bar_mut(bar).rehearsal.iter_mut().for_each(|m| f(&mut m.look)),
                Elem::Lyric { staff, bar, voice, ev, verse } => {
                    if let Some(x) = self.event_mut(staff, bar, voice, ev) {
                        x.lyrics.iter_mut().filter(|l| l.verse == verse).for_each(|l| f(&mut l.look));
                    }
                }
                _ => {}
            }
        }
    }
    /// Every look given to words one by one.
    fn own_looks(&self) -> impl Iterator<Item = &Look> {
        let bars = self.bars.iter().flat_map(|b| b.tempos.iter().map(|t| &t.look).chain(b.rehearsal.iter().map(|r| &r.look)));
        let cells = (0..self.staves.len()).flat_map(move |i| (0..self.bars.len()).map(move |b| self.cell(i, b)));
        bars.chain(cells.flat_map(|c| c.marks.iter().map(|m| &m.look).chain(c.voices.iter().flatten().flat_map(|e| e.lyrics.iter().map(|l| &l.look)))))
    }
    pub fn uses_fonts(&self) -> bool {
        !self.style.fonts.is_empty() || self.own_looks().any(|l| *l != Look::default())
    }
    /// Families the score asks for that this computer doesn't have, with what is shown instead.
    pub fn missing_fonts(&self) -> Vec<(String, &'static str)> {
        let mut v: Vec<&str> = self.style.fonts.values().chain(self.own_looks()).filter_map(|l| l.family.as_deref()).chain([self.style.text_font.as_str()]).filter(|f| !crate::fonts::is_built_in(f)).collect();
        v.sort();
        v.dedup();
        v.into_iter().filter(|f| !crate::fonts::is_here(f)).map(|f| (f.to_string(), crate::fonts::stand_in(f))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::draw::{glyph, Shape};
    use crate::fonts::{face, is_built_in, stand_in, BUILT_IN};

    fn open() -> App {
        let mut a = App::new(crate::app::Prefs::default(), true);
        a.open_score(crate::sample::sample(), None, true);
        a.ensure_layout();
        a
    }
    /// Change something and lay the pages out again.
    fn set(a: &mut App, f: impl FnOnce(&mut Score)) {
        a.edit("Fonts", f);
        a.ensure_layout();
    }
    fn faces(a: &App, want: impl Fn(Elem) -> bool) -> Vec<(Font, f32)> {
        a.layout.pages.iter().flat_map(|p| &p.items).filter(|i| i.elem.is_some_and(&want)).filter_map(|i| if let Shape::Text { font, size, .. } = &i.shape { Some((*font, *size)) } else { None }).collect()
    }
    #[test]
    fn built_in_fonts_can_write() {
        for (f, _) in BUILT_IN {
            for (b, i) in [(false, false), (false, true), (true, false), (true, true)] {
                let x = face(f, b, i);
                for c in "aZ09éäñøßŒ©“”–♭♯".chars() {
                    assert!(glyph(x, c).skia.is_some(), "{f} {b} {i} {c}");
                }
            }
        }
        assert_ne!(face("Edwin", true, false), face("Edwin", false, false));
        assert_eq!(glyph(face("Petaluma Script", true, true), 'a').adv, glyph(face("Petaluma Script", false, false), 'a').adv, "no bold: the nearest face");
    }
    #[test]
    fn a_kind_changes_everywhere_and_nothing_else_does() {
        let mut a = open();
        let kinds = |a: &App| a.layout.pages.iter().flat_map(|p| &p.items).filter_map(|i| i.elem).filter_map(|e| a.s().kind_of(e)).fold(vec![], |mut v, k| {
            if !v.contains(&k) {
                v.push(k);
            }
            v
        });
        let seen = kinds(&a);
        assert!(seen.len() >= 8, "{seen:?}");
        for k in seen {
            let of = |a: &App, same: bool| faces(a, |e| a.s().kind_of(e).is_some_and(|x| (x == k) == same));
            let (before, others) = (of(&a, true), of(&a, false));
            set(&mut a, |s| s.style.change_look(k, |l| (l.family, l.bold, l.italic, l.size) = (Some("Domitian".into()), Some(true), Some(true), Some(1.25))));
            let now = of(&a, true);
            assert!(!now.is_empty() && now.iter().any(|x| x.0 == face("Domitian", true, true)), "{k:?}");
            assert!((now[0].1 / before[0].1 - 1.25).abs() < 0.01, "{k:?}");
            // Larger names can move bars to the next line, which repeats bar numbers; the faces stay.
            let which = |v: &[(Font, f32)]| v.iter().map(|x| format!("{:?}", x.0)).collect::<std::collections::BTreeSet<_>>();
            assert_eq!(which(&others), which(&of(&a, false)), "{k:?}");
            a.run("edit.undo");
            a.ensure_layout();
        }
    }
    #[test]
    fn only_the_selected_words_change() {
        let mut a = open();
        let words: Vec<Elem> = a.layout.pages[0].items.iter().filter_map(|i| i.elem).filter(|e| matches!(e, Elem::Lyric { .. })).fold(vec![], |mut v, e| {
            if !v.contains(&e) {
                v.push(e);
            }
            v
        });
        let (one, two) = (words[0], words[1]);
        set(&mut a, |s| s.change_looks(&[one], |l| (l.family, l.size) = (Some("Edwin".into()), Some(1.5))));
        assert!(faces(&a, |e| e == one).iter().all(|x| x.0 == face("Edwin", false, false)));
        assert!(faces(&a, |e| e == two).iter().all(|x| x.0 == Font::Serif));
        // It is in the file, and untouched words take no room there.
        let text = crate::files::to_text(a.s());
        assert_eq!(text.matches("Edwin").count(), 1);
        assert_eq!(text.matches("\"look\"").count(), 1);
        assert_eq!(&crate::files::from_text(&text).unwrap(), a.s());
        // The title has no look of its own; its kind changes.
        set(&mut a, |s| s.change_looks(&[Elem::Meta(0)], |l| l.bold = Some(false)));
        assert_eq!(faces(&a, |e| e == Elem::Meta(0))[0].0, Font::Serif);
        set(&mut a, |s| s.change_looks(&[Elem::Meta(0)], |l| l.bold = None));
        assert!(a.s().style.fonts.is_empty());
    }
    #[test]
    fn a_missing_font_has_a_stand_in() {
        for (f, want) in [("Palatino No Such Font", "Domitian"), ("Times No Such Font", "Liberation Serif"), ("No Such Font", "PT Serif"), ("Impact No Such Font", "Anton"), ("Jazz No Such Font", "Petaluma Script")] {
            assert!(!is_built_in(f));
            assert_eq!(stand_in(f), want);
            assert_eq!(face(f, false, false), face(want, false, false));
        }
        let mut s = crate::sample::sample();
        s.style.change_look(Kind::Lyrics, |l| l.family = Some("Palatino No Such Font".into()));
        let mut a = open();
        a.open_score(s, None, true);
        assert_eq!(a.s().missing_fonts(), vec![("Palatino No Such Font".to_string(), "Domitian")]);
        assert!(a.toasts.iter().any(|t| t.text.contains("Domitian")));
    }
    #[test]
    fn larger_words_get_more_room() {
        let mut a = open();
        let h = |a: &App| crate::staffdraw::title_height(a.s(), &a.view());
        let was = h(&a);
        set(&mut a, |s| s.style.change_look(Kind::Title, |l| l.size = Some(2.0)));
        assert!(h(&a) > was + 5.0);
    }
}
