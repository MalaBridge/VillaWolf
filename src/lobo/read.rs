//! What a score tells a player besides pitch and length: which instrument, how it is touched,
//! where, with which mute, and what the words above the staff change until further notice.

use crate::model::{def, Instrument, Score};

/// The instruments Lobo Sounds knows. The order is the order in the sound file: only add at the end.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, PartialOrd, Ord)]
pub enum Inst {
    #[default]
    Piano,
    Violin,
    Viola,
    Cello,
    Contrabass,
    Violins,
    Violas,
    Cellos,
    Contrabasses,
    Flute,
    Piccolo,
    Oboe,
    CorAnglais,
    Clarinet,
    BassClarinet,
    Bassoon,
    Contrabassoon,
    SopranoSax,
    AltoSax,
    TenorSax,
    BaritoneSax,
    Recorder,
    Horn,
    Trumpet,
    Flugelhorn,
    Trombone,
    Euphonium,
    Tuba,
    Singer,
    Choir,
    Organ,
    Accordion,
    Bagpipe,
    Synth,
    ElectricPiano,
    Harpsichord,
    Celesta,
    Glockenspiel,
    Vibraphone,
    Marimba,
    Xylophone,
    TubularBells,
    Harp,
    Timpani,
    NylonGuitar,
    SteelGuitar,
    ElectricGuitar,
    ElectricBass,
    Ukulele,
    Banjo,
    Mandolin,
    Drums,
}
/// How the sound is made, which decides what notation can change about it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Family {
    Bowed,
    Wind,
    Brass,
    Voice,
    /// Keeps sounding by itself, always at the same strength.
    Bellows,
    /// Struck or plucked once.
    Struck,
    Fretted,
    Drums,
}
impl Inst {
    pub fn family(self) -> Family {
        use Inst::*;
        match self {
            Violin | Viola | Cello | Contrabass | Violins | Violas | Cellos | Contrabasses => Family::Bowed,
            Flute | Piccolo | Oboe | CorAnglais | Clarinet | BassClarinet | Bassoon | Contrabassoon | SopranoSax | AltoSax | TenorSax | BaritoneSax | Recorder => Family::Wind,
            Horn | Trumpet | Flugelhorn | Trombone | Euphonium | Tuba => Family::Brass,
            Singer | Choir => Family::Voice,
            Organ | Accordion | Bagpipe | Synth => Family::Bellows,
            Piano | ElectricPiano | Harpsichord | Celesta | Glockenspiel | Vibraphone | Marimba | Xylophone | TubularBells | Harp | Timpani => Family::Struck,
            NylonGuitar | SteelGuitar | ElectricGuitar | ElectricBass | Ukulele | Banjo | Mandolin => Family::Fretted,
            Drums => Family::Drums,
        }
    }
    /// Keeps sounding as long as it is played.
    pub fn sustains(self) -> bool {
        matches!(self.family(), Family::Bowed | Family::Wind | Family::Brass | Family::Voice | Family::Bellows)
    }
    /// The section a string player sits in.
    pub fn tutti(self) -> Inst {
        match self {
            Inst::Violin => Inst::Violins,
            Inst::Viola => Inst::Violas,
            Inst::Cello => Inst::Cellos,
            Inst::Contrabass => Inst::Contrabasses,
            x => x,
        }
    }
    pub fn solo(self) -> Inst {
        match self {
            Inst::Violins => Inst::Violin,
            Inst::Violas => Inst::Viola,
            Inst::Cellos => Inst::Cello,
            Inst::Contrabasses => Inst::Contrabass,
            Inst::Choir => Inst::Singer,
            x => x,
        }
    }
    /// The instrument for a sound chosen in the mixer.
    pub fn of_program(p: u8) -> Inst {
        use Inst::*;
        match p {
            0..=3 => Piano,
            4 | 5 => ElectricPiano,
            6 | 7 => Harpsichord,
            8 | 10 | 15 => Celesta,
            9 => Glockenspiel,
            11 => Vibraphone,
            12 => Marimba,
            13 => Xylophone,
            14 => TubularBells,
            16..=20 => Organ,
            21..=23 => Accordion,
            24 => NylonGuitar,
            25 => SteelGuitar,
            26..=31 => ElectricGuitar,
            33..=39 => ElectricBass,
            // An upright bass; `perform` lets it be plucked.
            32 => Contrabass,
            40 => Violin,
            41 => Viola,
            42 => Cello,
            43 => Contrabass,
            44 | 45 | 48..=51 => Violins,
            46 => Harp,
            47 => Timpani,
            52 | 54 => Choir,
            53 => Singer,
            56 | 59 => Trumpet,
            57 | 61..=63 => Trombone,
            58 => Tuba,
            60 => Horn,
            64 => SopranoSax,
            65 => AltoSax,
            66 => TenorSax,
            67 => BaritoneSax,
            68 => Oboe,
            69 => CorAnglais,
            70 => Bassoon,
            71 => Clarinet,
            72 => Piccolo,
            73 | 75..=79 => Flute,
            74 => Recorder,
            105 => Banjo,
            104 | 106..=108 => Harp,
            109 => Bagpipe,
            128 => Drums,
            _ => Synth,
        }
    }
    /// Instruments that share a sound in the mixer still sound like themselves here.
    pub fn of(i: &Instrument) -> Inst {
        if def(&i.key).map_or(true, |d| d.program != i.program) {
            return Inst::of_program(i.program);
        }
        match i.key.as_str() {
            "bass-clarinet" => Inst::BassClarinet,
            "contrabassoon" => Inst::Contrabassoon,
            "flugelhorn" | "cornet-bb" | "soprano-cornet" => Inst::Flugelhorn,
            "tenor-horn" | "baritone-horn" | "euphonium" => Inst::Euphonium,
            "ukulele" => Inst::Ukulele,
            "mandolin" => Inst::Mandolin,
            _ => Inst::of_program(i.program),
        }
    }
}
/// Strings play as sections in an orchestra and alone in a quartet. "solo" and "tutti" in the
/// score change that for a passage.
pub fn sections(s: &Score) -> bool {
    let list: Vec<Inst> = s.players.iter().map(|p| Inst::of(&p.instr)).collect();
    let bowed: Vec<Inst> = list.iter().filter(|i| i.family() == Family::Bowed).map(|i| i.tutti()).collect();
    let winds = list.iter().filter(|i| matches!(i.family(), Family::Wind | Family::Brass)).count();
    let violins = bowed.iter().filter(|i| **i == Inst::Violins).count();
    winds >= 3 && bowed.len() >= 3 || violins >= 2 && bowed.contains(&Inst::Contrabasses)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Way {
    #[default]
    Ord,
    /// Shorter than written: staccato, tongued or off the string.
    Short,
    Pizz,
    Snap,
    /// Struck with the wood of the bow.
    Legno,
    Harm,
    /// One stroke of a tremolo or roll.
    Stroke,
    Flutter,
    /// A brush going round on the snare drum.
    Stir,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum Place {
    #[default]
    Ord,
    Bridge,
    Board,
    Flaut,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum Mute {
    #[default]
    No,
    /// Strings: the mute on the bridge. Brass: a straight mute.
    Sord,
    Cup,
    Harmon,
    /// Horn: the hand closes the bell.
    Stopped,
}
/// An extended technique. Lobo Sounds plays the written note; Loba Cero has recordings of these.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum Ext {
    #[default]
    No,
    /// Breath without a note, and the same drawn in.
    Air,
    AirIn,
    /// More breath than note.
    HalfAir,
    /// The breath whistles.
    Whistle,
    /// A rolled R without a note.
    AirFlutter,
    Sing,
    Multiphonic,
    /// The note breaks into two.
    Split,
    /// Two notes that throb against each other.
    Beating,
    Growl,
    /// As high as it goes.
    Highest,
    Slap,
    Pop,
    Kiss,
    /// Keys or valves without breath.
    Keys,
    Ram,
    Speak,
    /// Piano: a hand lies on the string, or sweeps over the strings, or a blow to the frame.
    Damped,
    Sweep,
    Frame,
    /// An e-bow or a magnet keeps the string going.
    Ebow,
    Scrape,
    /// Behind the nut.
    Nut,
    Rub,
    Tap,
}
/// How one note is played.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Manner {
    pub inst: Inst,
    pub way: Way,
    pub place: Place,
    pub mute: Mute,
    /// Goes on from the note before without a new attack.
    pub legato: bool,
    /// How much stronger the beginning is than the dynamic mark asks.
    pub accent: f32,
    /// 1 as usual, 0 none.
    pub vib: f32,
    /// Loudness inside the note, by part of its length; empty when it stays.
    pub swell: Vec<(f32, f32)>,
    /// Staff, voice and place in the chord: where the next note of the same line will be.
    pub line: u16,
    /// Counts how often a player has played this key, so that no two notes are quite the same.
    pub take: u8,
    /// Players of the same instrument, counted from 0: no two of them play from the same one.
    pub chair: u8,
    /// Electric guitar and bass: how far the amplifier is turned up, 0 clean.
    pub drive: f32,
    /// The way of a jazz player.
    pub jazz: bool,
    /// Drums played with brushes.
    pub brush: bool,
    pub ext: Ext,
}

/// One thing that words above the staff change.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Say {
    Way(Way),
    Place(Place),
    Mute(Mute),
    Vib(f32),
    Tutti(bool),
    /// Every note slurred to the next, or not.
    Joined(bool),
    /// The amplifier of an electric guitar.
    Drive(f32),
    Jazz(bool),
    Brush(bool),
    Ext(Ext),
}
/// The state that words have brought about.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct State {
    pub way: Way,
    pub place: Place,
    pub mute: Mute,
    pub vib: f32,
    pub tutti: Option<bool>,
    pub joined: bool,
    /// None as long as no words say it.
    pub drive: Option<f32>,
    pub jazz: Option<bool>,
    pub brush: bool,
    pub ext: Ext,
}
impl Default for State {
    fn default() -> State {
        State { way: Way::Ord, place: Place::Ord, mute: Mute::No, vib: 1.0, tutti: None, joined: false, drive: None, jazz: None, brush: false, ext: Ext::No }
    }
}
impl State {
    pub fn hear(&mut self, says: &[Say]) {
        for s in says {
            match *s {
                Say::Way(w) => self.way = w,
                Say::Place(p) => self.place = p,
                Say::Mute(m) => self.mute = m,
                Say::Vib(v) => self.vib = v,
                Say::Tutti(t) => self.tutti = Some(t),
                Say::Joined(j) => self.joined = j,
                Say::Drive(d) => self.drive = Some(d),
                Say::Jazz(j) => self.jazz = Some(j),
                Say::Brush(b) => self.brush = b,
                Say::Ext(e) => self.ext = e,
            }
        }
    }
}
/// What words ask of a player of a bowed, wind or brass instrument or a singer.
pub fn says(words: &str, f: Family) -> Vec<Say> {
    use Say::*;
    let t = words.to_lowercase();
    let tokens: Vec<&str> = t.split(|c: char| !c.is_alphanumeric() && c != '.').map(|w| w.trim_matches('.')).filter(|w| !w.is_empty()).collect();
    let word = |l: &[&str]| tokens.iter().any(|w| l.contains(w));
    let starts = |l: &[&str]| tokens.iter().any(|w| l.iter().any(|p| w.starts_with(p)));
    let mut o = vec![];
    let without = word(&["senza", "without", "ohne", "sans", "via", "off", "non", "no", "remove"]);
    if starts(&["ordin"]) || word(&["ord", "nat", "norm", "normal", "naturale", "modo"]) {
        o.extend([Way(self::Way::Ord), Place(self::Place::Ord), Ext(self::Ext::No)]);
    } else if let Some(e) = special(&t, &tokens, f) {
        // "Without reed" and "without tone" ask for something themselves.
        o.push(Ext(if without && e != self::Ext::AirFlutter { self::Ext::No } else { e }));
        // "slap tongue" or "flutter without tone" says nothing else.
        return o;
    }
    if f == Family::Fretted {
        if starts(&["overdriv", "overdrive", "distort", "verzerr", "satur"]) || word(&["dist", "drive", "crunch", "crunchy", "fuzz", "o.d"]) {
            let much = if word(&["crunch", "crunchy", "light", "slight"]) { 0.3 } else if starts(&["distort", "verzerr"]) || word(&["dist", "fuzz", "heavy"]) { 0.95 } else { 0.6 };
            o.push(Drive(if without { 0.0 } else { much }));
        } else if word(&["clean"]) {
            o.push(Drive(0.0));
        }
    }
    if f == Family::Drums {
        if starts(&["brush", "besen", "jazzbesen", "spazzol", "escobill", "vassour"]) || word(&["balais"]) {
            o.push(Brush(!without));
        } else if starts(&["stick", "stöck", "baguette", "bacchett", "baquet", "mallet"]) {
            o.push(Brush(false));
        }
    }
    if word(&["jazz", "jazzy", "subtone", "sub-tone"]) {
        o.push(Jazz(!without));
    } else if word(&["classical", "klassisch"]) {
        o.push(Jazz(false));
    }
    if starts(&["vibr"]) || word(&["vib"]) {
        let much = word(&["molto", "much", "espr", "wide", "poco"]);
        o.push(Vib(if without { 0.0 } else if word(&["poco"]) { 0.5 } else if much { 1.8 } else { 1.0 }));
    } else if word(&["n.v", "s.v"]) {
        o.push(Vib(0.0));
    }
    let mute = starts(&["sord", "mute", "dämpfer", "sourdine"]);
    if matches!(f, Family::Brass) {
        let kind = if word(&["cup", "bucket"]) {
            Some(self::Mute::Cup)
        } else if word(&["harmon", "wawa", "wah"]) {
            Some(self::Mute::Harmon)
        } else if word(&["stopped", "gestopft", "bouché", "chiuso", "plunger"]) {
            Some(self::Mute::Stopped)
        } else if mute || word(&["straight"]) {
            Some(self::Mute::Sord)
        } else {
            None
        };
        if word(&["open", "offen", "ouvert", "aperto"]) || without && kind.is_some() {
            o.push(Mute(self::Mute::No));
        } else if let Some(k) = kind {
            o.push(Mute(k));
        }
    } else if mute {
        o.push(Mute(if without { self::Mute::No } else { self::Mute::Sord }));
    }
    if matches!(f, Family::Wind | Family::Brass) && (starts(&["flutter", "frull", "flatter"]) || word(&["flz", "flt"])) {
        o.push(Way(self::Way::Flutter));
    }
    if f == Family::Bowed {
        if starts(&["pizz"]) {
            o.push(Way(self::Way::Pizz));
        } else if word(&["legno"]) && !word(&["tratto"]) {
            o.push(Way(self::Way::Legno));
        } else if starts(&["spicc", "saltando", "sautillé"]) {
            o.push(Way(self::Way::Short));
        } else if word(&["arco", "bow"]) {
            o.push(Way(self::Way::Ord));
        }
        if starts(&["pont"]) || word(&["s.p"]) {
            o.push(Place(self::Place::Bridge));
        } else if starts(&["tast"]) || word(&["s.t"]) {
            o.push(Place(self::Place::Board));
        } else if starts(&["flaut"]) {
            o.push(Place(self::Place::Flaut));
        }
    }
    if matches!(f, Family::Bowed | Family::Voice) {
        if word(&["solo", "one"]) {
            o.push(Tutti(false));
        } else if word(&["tutti", "gli", "all", "div", "unis"]) {
            o.push(Tutti(true));
        }
    }
    if word(&["legato"]) {
        o.push(Joined(!without));
    } else if starts(&["stacc", "secco", "marc", "détaché"]) || word(&["non-legato"]) {
        o.push(Joined(false));
        if starts(&["stacc", "secco"]) {
            o.push(Way(self::Way::Short));
        }
    }
    o
}

/// The extended technique that words name. `t` is in small letters.
fn special(t: &str, tokens: &[&str], f: Family) -> Option<Ext> {
    let word = |l: &[&str]| tokens.iter().any(|w| l.contains(w));
    let has = |l: &[&str]| l.iter().any(|w| t.contains(w));
    let air = word(&["air", "aeolian", "äolisch", "eolian", "eolien", "soffio", "souffle", "luft", "hauch"]);
    Some(match f {
        Family::Wind | Family::Brass => {
            if word(&["multiphonic", "multiphonics", "multiphonique", "multiph", "mehrklang", "mehrklänge", "multifonico", "multifonici"]) {
                Ext::Multiphonic
            } else if has(&["key click", "key slap", "key thud", "keyclick", "valve", "clefs", "klappen", "key noise", "pistons"]) && !has(&["trill"]) {
                Ext::Keys
            } else if has(&["tongue ram", "tongue thud", "tongue-ram", "t.r."]) {
                Ext::Ram
            } else if has(&["slap"]) {
                Ext::Slap
            } else if word(&["kiss", "kisses"]) {
                Ext::Kiss
            } else if has(&["hand pop", "mouthpiece pop", "lip pop", "pops"]) {
                Ext::Pop
            } else if word(&["inhale", "inhaling", "aspirer", "einatmen", "inspirare"]) || has(&["breathe in"]) {
                Ext::AirIn
            } else if (air || has(&["no tone", "without tone", "ohne ton", "no reed", "without reed"])) && has(&["flutter", "frull", "flatter", "flz"]) || has(&["without reed", "no reed"]) {
                Ext::AirFlutter
            } else if air && (word(&["half", "tone", "note", "pitch", "ton", "son"]) || has(&["1/2", "½"])) {
                Ext::HalfAir
            } else if air {
                Ext::Air
            } else if word(&["whistle", "whistling", "pfeifen"]) {
                Ext::Whistle
            } else if word(&["sing", "singing", "hum", "chanter", "singen", "cantare"]) {
                Ext::Sing
            } else if has(&["split tone", "split-tone", "overblow"]) {
                Ext::Split
            } else if word(&["beating"]) {
                Ext::Beating
            } else if word(&["growl", "growling"]) {
                Ext::Growl
            } else if has(&["teeth", "squeal", "scream", "as high as possible", "highest note"]) {
                Ext::Highest
            } else if word(&["speak", "speaking", "talk", "parler", "sprechen", "parlando"]) {
                Ext::Speak
            } else {
                return None;
            }
        }
        // A piano, or anything else with strings that are struck.
        Family::Struck => {
            if has(&["hand on", "damped", "étouff", "muted string", "mute string", "stopped", "gedämpft", "inside mute"]) {
                Ext::Damped
            } else if has(&["sweep", "on the strings", "inside the piano", "inside piano", "in the piano", "gliss. strings", "auf den saiten", "sur les cordes", "sulle corde", "nelle corde"]) {
                Ext::Sweep
            } else if word(&["frame", "rahmen", "cadre"]) {
                Ext::Frame
            } else {
                return None;
            }
        }
        Family::Fretted => {
            if has(&["e-bow", "ebow", "magnet"]) {
                Ext::Ebow
            } else if word(&["scrape", "scratch", "raschiare"]) {
                Ext::Scrape
            } else if has(&["behind the nut", "above the nut", "behind nut"]) {
                Ext::Nut
            } else if word(&["rub", "rubbed", "reiben", "frotter"]) {
                Ext::Rub
            } else if has(&["tap the body", "tap the skin", "on the body", "on the skin"]) {
                Ext::Tap
            } else {
                return None;
            }
        }
        _ => return None,
    })
}

/// Harmonics of a string stopped with one finger and touched with another sound far above it:
/// half steps between the fingers → half steps above the stopped note.
pub fn touched(gap: i32) -> Option<i32> {
    Some(match gap {
        12 => 12,
        7 => 19,
        5 => 24,
        4 => 28,
        9 => 28,
        3 => 31,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_understood() {
        use Family::*;
        assert_eq!(says("pizz.", Bowed), [Say::Way(Way::Pizz)]);
        assert_eq!(says("arco, sul pont.", Bowed), [Say::Way(Way::Ord), Say::Place(Place::Bridge)]);
        assert_eq!(says("senza sord.", Bowed), [Say::Mute(Mute::No)]);
        assert_eq!(says("con sord.", Brass), [Say::Mute(Mute::Sord)]);
        assert_eq!(says("Harmon mute", Brass), [Say::Mute(Mute::Harmon)]);
        assert_eq!(says("open", Brass), [Say::Mute(Mute::No)]);
        assert_eq!(says("molto vib.", Wind), [Say::Vib(1.8)]);
        assert_eq!(says("non vib.", Wind), [Say::Vib(0.0)]);
        for (w, f, e) in [("only air", Wind, Ext::Air), ("air + tone", Wind, Ext::HalfAir), ("Slap tongue", Wind, Ext::Slap), ("flutter without tone", Brass, Ext::AirFlutter), ("key clicks", Wind, Ext::Keys), ("no air", Wind, Ext::No), ("e-bow", Fretted, Ext::Ebow), ("étouffé", Struck, Ext::Damped), ("multiphonic", Brass, Ext::Multiphonic)] {
            assert_eq!(says(w, f), [Say::Ext(e)], "{w}");
        }
        for w in ["Pop ballad", "4 beats", "valve trill", "quick breath", "fair", "with the voice"] {
            assert!(!says(w, Wind).iter().any(|s| matches!(s, Say::Ext(_))), "{w}");
        }
        assert!(says("ord.", Wind).contains(&Say::Ext(Ext::No)));
        assert!(says("con fuoco", Bowed).is_empty() && says("Allegro", Wind).is_empty());
        let mut s = State::default();
        s.hear(&says("col legno battuto", Bowed));
        assert_eq!(s.way, Way::Legno);
        s.hear(&says("ord.", Bowed));
        assert_eq!(s.way, Way::Ord);
    }
    #[test]
    fn every_catalogue_instrument_has_a_sound_of_its_family() {
        for d in crate::model::CATALOG {
            let i = Inst::of(&d.instrument());
            let f = match d.family {
                "Woodwind" => i.family() == Family::Wind,
                "Brass" => i.family() == Family::Brass,
                "Guitar" => i.family() == Family::Fretted,
                "Voice" => i.family() == Family::Voice,
                "Strings" => i.family() == Family::Bowed || i == Inst::Harp,
                _ => true,
            };
            assert!(f, "{} became {i:?}", d.key);
        }
    }
}
