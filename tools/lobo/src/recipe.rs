//! Which recordings become which sound.

#[derive(Clone, Copy)]
pub enum Make {
    Tone,
    Shot { secs: f32, rate: f32 },
    /// A wind or brass player who holds the note; goes round without end.
    Held { secs: f32, rate: f32 },
    /// Drums: the key of the kit it is played with.
    Kit { keys: f32, secs: f32, rate: f32 },
}
pub struct Recipe {
    pub set: &'static str,
    pub dir: &'static str,
    /// Part of the file name → how loud it was played. The first that fits counts.
    pub layers: Vec<(&'static str, f32)>,
    pub make: Make,
    /// How far harmonics wander: vibrato, several players. Part of their frequency.
    pub spread: f64,
    pub turns: bool,
    /// Take a recording every so many keys.
    pub every: f32,
    /// How far off the names are, where listening alone may mistake the octave.
    pub octave: Option<i32>,
    /// Bars and drums: the tone that tells the pitch lies so many keys above it.
    pub peak: Option<f32>,
    /// Keep left and right.
    pub wide: bool,
}
pub fn recipes() -> Vec<Recipe> {
    let mut o = vec![];
    let v3 = || vec![("_v1", 0.25), ("_v2", 0.6), ("_v3", 0.92), ("_v4", 1.0)];
    let v2 = || vec![("_v1", 0.35), ("_v2", 0.9), ("_v3", 1.0)];
    let mut tone = |set, dir, layers, spread| o.push(Recipe { set, dir, layers, make: Make::Tone, spread, turns: false, every: 0.0, octave: None, peak: None, wide: false });
    const S: &str = "VSCO-2-CE/Strings/";
    let _ = S;
    tone("violin", "VSCO-2-CE/Strings/Solo Violin/Arco Vib", vec![("_p.", 0.35), ("_f.", 0.9)], 0.018);
    tone("violins", "VSCO-2-CE/Strings/Violin Section/susVib", v2(), 0.02);
    tone("violas", "VSCO-2-CE/Strings/Viola Section/susvib", v2(), 0.02);
    tone("cellos", "VSCO-2-CE/Strings/Cello Section/susvib", v3(), 0.02);
    tone("contrabass", "VSCO-2-CE/Strings/Solo Contrabass/SusNV", v3(), 0.008);
    tone("horn", "VSCO-2-CE/Brass/F Horn/sus", v3(), 0.006);
    tone("horn.stopped", "VSCO-2-CE/Brass/F Horn/mute", v3(), 0.006);
    tone("trumpet", "VSCO-2-CE/Brass/Trumpet/sus", v3(), 0.006);
    tone("trumpet.sord", "VSCO-2-CE/Brass/Trumpet/straightM-sus", v3(), 0.006);
    tone("trumpet.harmon", "VSCO-2-CE/Brass/Trumpet/harmonM-sus", v3(), 0.006);
    tone("trombone", "VSCO-2-CE/Brass/Tenor Trombone/sus", v3(), 0.006);
    tone("tuba", "VSCO-2-CE/Brass/Tuba/sus", v3(), 0.006);
    tone("organ", "VCSL/Aerophones/Edge-blown Aerophones/Pipe Organ/Loud", vec![("Man3Open", 1.0)], 0.004);
    tone("organ", "VCSL/Aerophones/Edge-blown Aerophones/Pipe Organ/Quiet", vec![("Man3Quiet", 0.3)], 0.004);
    let mut shot = |set, dir, layers, secs, rate, turns, every| o.push(Recipe { set, dir, layers, make: Make::Shot { secs, rate }, spread: 0.0, turns, every, octave: None, peak: None, wide: set == "real.piano" });
    shot("real.piano", "VCSL/Chordophones/Zithers/Grand Piano, Steinway B/Sus", vec![("vl2", 0.35), ("vl3", 0.65), ("vl4", 0.95)], 4.2, 32000.0, true, 2.0);
    for (set, dir, layers) in [
        ("real.flute.short", "VSCO-2-CE/Woodwinds/Flute/stac", v3()),
        ("real.piccolo.short", "VSCO-2-CE/Woodwinds/Piccolo/Stac", vec![("staccato", 0.8)]),
        ("real.oboe.short", "VSCO-2-CE/Woodwinds/Oboe/Stacc", v3()),
        ("real.clarinet.short", "VSCO-2-CE/Woodwinds/Clarinet/stac", v3()),
        ("real.bassoon.short", "VSCO-2-CE/Woodwinds/Bassoon/stac", v2()),
        ("real.sax.tenor.short", "VCSL/Aerophones/Reed Aerophones/Tenor Saxophone/Staccato", vec![("vl1", 0.4), ("vl2", 0.9)]),
        ("real.recorder.short", "VCSL/Aerophones/Edge-blown Aerophones/Baroque Alto Recorder/Staccato", vec![("_", 0.8)]),
        ("real.recorder.short", "VCSL/Aerophones/Edge-blown Aerophones/Baroque Soprano Recorder/Staccato", vec![("_", 0.8)]),
        ("real.horn.short", "VSCO-2-CE/Brass/F Horn/stac", v3()),
        ("real.trumpet.short", "VSCO-2-CE/Brass/Trumpet/stac", v3()),
        ("real.trombone.short", "VSCO-2-CE/Brass/Tenor Trombone/stac", v3()),
        ("real.tuba.short", "VSCO-2-CE/Brass/Tuba/stac", v2()),
    ] {
        shot(set, dir, layers, 0.6, 32000.0, false, 0.0);
    }
    shot("harpsichord", "VCSL/Chordophones/Zithers/Harpsichord, French/Sustains", vec![("Normal", 0.8)], 1.6, 32000.0, true, 4.0);
    shot("harp", "VSCO-2-CE/Strings/Harp", vec![("KSHarp", 0.7)], 1.7, 32000.0, true, 5.0);
    shot("vibraphone.hard", "VCSL/Idiophones/Struck Idiophones/Vibraphone/Hard Mallets", vec![("_v3", 0.95)], 1.8, 32000.0, true, 5.0);
    shot("vibraphone", "VCSL/Idiophones/Struck Idiophones/Vibraphone/Soft Mallets", vec![("_v2", 0.6)], 1.8, 24000.0, true, 5.0);
    shot("marimba", "VSCO-2-CE/Percussion/Marimba", vec![("loud", 0.9)], 0.9, 24000.0, false, 0.0);
    shot("xylophone", "VSCO-2-CE/Percussion/Xylo", vec![("_ff_", 0.9)], 0.7, 32000.0, false, 0.0);
    shot("glockenspiel", "VSCO-2-CE/Percussion/Glock", vec![("medium", 0.7)], 2.2, 32000.0, true, 0.0);
    shot("bells", "VCSL/Idiophones/Struck Idiophones/Tubular Bells 1", vec![("_ff", 0.9), ("_f_", 0.85), ("_C4_p_", 0.85), ("_D4_p_", 0.85), ("E3_pp", 0.85)], 2.6, 32000.0, true, 0.0);
    shot("timpani", "VSCO-2-CE/Percussion/Timpani", vec![("Hit_v1", 0.3), ("Hit_v3", 0.7), ("Hit_v4", 1.0)], 1.2, 22050.0, false, 0.0);
    shot("violin.short", "VSCO-2-CE/Strings/Solo Violin/spic", v2(), 0.45, 32000.0, false, 4.0);
    shot("violins.short", "VSCO-2-CE/Strings/Violin Section/Spic", v2(), 0.45, 32000.0, false, 4.0);
    shot("violas.short", "VSCO-2-CE/Strings/Viola Section/spic", v2(), 0.45, 32000.0, false, 4.0);
    shot("cellos.short", "VSCO-2-CE/Strings/Cello Section/spic", v2(), 0.45, 32000.0, false, 4.0);
    shot("contrabass.short", "VSCO-2-CE/Strings/Solo Contrabass/Spic", v3(), 0.45, 32000.0, false, 4.0);
    shot("violin.pizz", "VSCO-2-CE/Strings/Solo Violin/Pizz", vec![("_p", 0.35), ("_f", 0.9)], 0.9, 32000.0, false, 4.0);
    shot("violins.pizz", "VSCO-2-CE/Strings/Violin Section/Pizz", v2(), 0.9, 32000.0, false, 4.0);
    shot("violas.pizz", "VSCO-2-CE/Strings/Viola Section/pizz", v2(), 0.9, 32000.0, false, 4.0);
    shot("cellos.pizz", "VSCO-2-CE/Strings/Cello Section/pizzT", v2(), 0.9, 32000.0, false, 4.0);
    shot("contrabass.pizz", "VSCO-2-CE/Strings/Solo Contrabass/Pizz", v3(), 1.1, 24000.0, false, 4.0);
    for r in &mut o {
        r.peak = match r.set {
            "vibraphone" | "vibraphone.hard" | "marimba" | "xylophone" | "glockenspiel" | "timpani" => Some(0.0),
            "bells" => Some(12.0),
            _ => None,
        };
    }
    // Winds and brass as they were played.
    for (set, dir, layers, every) in [
        ("real.flute", "VSCO-2-CE/Woodwinds/Flute/susNV", v3(), 0.0),
        ("real.flute.vib", "VSCO-2-CE/Woodwinds/Flute/susvib", vec![("_v1", 0.65)], 0.0),
        ("real.piccolo", "VSCO-2-CE/Woodwinds/Piccolo/Sus", vec![("sustain", 0.8)], 0.0),
        ("real.oboe", "VSCO-2-CE/Woodwinds/Oboe/Sus", v3(), 0.0),
        ("real.oboe.vib", "VSCO-2-CE/Woodwinds/Oboe/Vib", v3(), 0.0),
        ("real.clarinet", "VSCO-2-CE/Woodwinds/Clarinet/susLong", v3(), 0.0),
        ("real.bassoon", "VSCO-2-CE/Woodwinds/Bassoon/sus", v2(), 0.0),
        ("real.bassoon.vib", "VSCO-2-CE/Woodwinds/Bassoon/vib", v2(), 0.0),
        ("real.sax.soprano", "VCSL/Aerophones/Reed Aerophones/Saxello/Non-Vibrato", vec![("vl", 0.8)], 0.0),
        ("real.sax.soprano.vib", "VCSL/Aerophones/Reed Aerophones/Saxello/Vibrato", vec![("vl", 0.7)], 0.0),
        ("real.sax.tenor", "VCSL/Aerophones/Reed Aerophones/Tenor Saxophone/Non-Vibrato", vec![("vl1", 0.25), ("vl2", 0.6), ("vl3", 0.95)], 2.0),
        ("real.sax.tenor.vib", "VCSL/Aerophones/Reed Aerophones/Tenor Saxophone/Vibrato", vec![("_var", 0.7)], 2.0),
        ("real.recorder", "VCSL/Aerophones/Edge-blown Aerophones/Baroque Alto Recorder/Sustain", vec![("Sus", 0.8)], 0.0),
        ("real.recorder", "VCSL/Aerophones/Edge-blown Aerophones/Baroque Soprano Recorder/Sustain", vec![("A#5", 0.8), ("G5", 0.8), ("C6", 0.8)], 0.0),
        ("real.horn", "VSCO-2-CE/Brass/F Horn/sus", v3(), 0.0),
        ("real.horn.stopped", "VSCO-2-CE/Brass/F Horn/mute", v3(), 0.0),
        ("real.trumpet", "VSCO-2-CE/Brass/Trumpet/sus", v3(), 0.0),
        ("real.trumpet.vib", "VSCO-2-CE/Brass/Trumpet/susvib", v2(), 0.0),
        ("real.trumpet.sord", "VSCO-2-CE/Brass/Trumpet/straightM-sus", v3(), 0.0),
        ("real.trumpet.harmon", "VSCO-2-CE/Brass/Trumpet/harmonM-sus", v3(), 0.0),
        ("real.trombone", "VSCO-2-CE/Brass/Tenor Trombone/sus", v3(), 0.0),
        ("real.tuba", "VSCO-2-CE/Brass/Tuba/sus", v3(), 0.0),
    ] {
        o.push(Recipe { set, dir, layers, make: Make::Held { secs: 3.4, rate: 32000.0 }, spread: 0.0, turns: true, every, octave: None, peak: None, wide: false });
    }
    // Drums, by their General MIDI key.
    let mut kit = |keys: f32, dir, layers, secs| o.push(Recipe { set: "kit", dir, layers, make: Make::Kit { keys, secs, rate: 32000.0 }, spread: 0.0, turns: false, every: 0.0, octave: None, peak: None, wide: false });
    const M: &str = "VCSL/Membranophones/Struck Membranophones/";
    const I: &str = "VCSL/Idiophones/Struck Idiophones/";
    macro_rules! at { ($a:expr, $b:literal) => { Box::leak(format!("{}{}", $a, $b).into_boxed_str()) as &'static str } }
    kit(36.0, at!(M, "Bass Drum 1"), vec![("_v2", 0.3), ("_v5", 0.75), ("_v7", 1.0)], 0.9);
    kit(37.0, at!(M, "Tom 1"), vec![("TomH_rimS_v4", 0.9)], 0.3);
    kit(38.0, at!(M, "Snare Drum, Modern 1"), vec![("HitSN_v3", 0.25), ("HitSN_v6", 0.65), ("HitSN_v9", 1.0)], 0.5);
    kit(40.0, at!(M, "Snare Drum, Modern 1"), vec![("HitNS_v6", 1.0), ("HitNS_v4", 0.6)], 0.5);
    kit(39.0, at!(I, "Claps"), vec![("Clap_rr1", 0.9)], 0.35);
    kit(41.0, at!(M, "Tom 2/Stick"), vec![("HitS_v2", 0.4), ("HitS_v4", 0.95)], 0.9);
    kit(48.0, at!(M, "Tom 1/Stick"), vec![("HitS_v2", 0.4), ("HitS_v4", 0.95)], 0.8);
    kit(42.0, at!(I, "Hi-Hat Cymbal"), vec![("HitC_v1", 0.25), ("HitC_v3", 0.7), ("HitC_v4", 1.0)], 0.25);
    kit(44.0, at!(I, "Hi-Hat Cymbal"), vec![("HiHat_Close", 0.7)], 0.3);
    kit(46.0, at!(I, "Hi-Hat Cymbal"), vec![("HitO", 0.8)], 1.3);
    kit(49.0, at!(I, "Suspended Cymbal 1"), vec![("hit_f1", 0.7), ("hit_fff1", 1.0)], 2.6);
    kit(51.0, at!(I, "Suspended Cymbal 1"), vec![("stick_mp1", 0.4), ("stick_f1", 0.9)], 1.6);
    kit(53.0, at!(I, "Suspended Cymbal 1"), vec![("bell_mf1", 0.7)], 1.6);
    kit(57.0, at!(I, "Clash Cymbals 1"), vec![("mp1", 0.4), ("ff2", 0.95)], 2.6);
    kit(54.0, at!(I, "Tambourine 1"), vec![("Hit_v2", 0.8)], 0.5);
    kit(56.0, at!(I, "Cowbells"), vec![("Cowbell1_Normal_v3", 0.9)], 0.6);
    kit(60.0, at!(M, "Bongos"), vec![("BongoH_Hit1_v3", 0.9), ("BongoH_Hit1_v1", 0.35)], 0.45);
    kit(61.0, at!(M, "Bongos"), vec![("BongoL_Hit1_v3", 0.9), ("BongoL_Hit1_v1", 0.35)], 0.5);
    kit(62.0, at!(M, "Bongos"), vec![("BongoH_HitMuted1_v3", 0.9)], 0.3);
    kit(63.0, at!(M, "Conga"), vec![("Conga_HitN_v3", 0.9), ("Conga_HitN_v1", 0.35)], 0.6);
    kit(64.0, at!(M, "Conga"), vec![("Tumba_HitN_v4", 0.9), ("Tumba_HitN_v1", 0.35)], 0.7);
    kit(67.0, at!(I, "Agogo Bells"), vec![("Agogo_High_v3", 0.9)], 0.6);
    kit(68.0, at!(I, "Agogo Bells"), vec![("Agogo_Low_v2", 0.9)], 0.6);
    kit(70.0, at!(I, "Shaker, Small"), vec![("ShakerDouble_Down", 0.7)], 0.25);
    kit(75.0, at!(I, "Claves"), vec![("Claves1_Hit_v3", 0.9)], 0.25);
    kit(76.0, at!(I, "Woodblock"), vec![("click_ff", 0.95)], 0.25);
    kit(77.0, at!(I, "Woodblock"), vec![("click3_vl2", 0.9)], 0.3);
    kit(80.0, at!(I, "Triangles"), vec![("Triangle1_HitM", 0.8), ("Triangle3_HitM_v2", 0.8)], 0.4);
    kit(81.0, at!(I, "Triangles"), vec![("Triangle3_Hit_v2", 0.8)], 2.2);
    o
}
