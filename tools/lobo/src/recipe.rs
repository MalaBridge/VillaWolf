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
    /// Other microphones that heard the same stroke: folder and beginning of the name instead of those of `mid`, how much of it.
    pub also: &'static [(&'static str, &'static str, f32)],
}
/// Recordings that don't sound like their neighbours. The two of this note are nearly as pure as a
/// flute, which stands out in a quartet.
pub const SKIP: &[(&str, &str)] = &[("real.violin", "_C5_")];
/// One player whose vibrato is taken out, because the engine lets it go slowly, faster and slowly again.
pub const STEADY: &[&str] = &["real.violin", "real.contrabass"];
/// Sets that get a stronger ground tone: a small string moves too little air for the lowest notes.
pub const DEEP: &[&str] = &["real.bass"];
fn tom(more: bool) -> Vec<(&'static str, f32)> {
    let top = if more { [("_vl12_rr1", 0.9), ("_vl12_rr2", 0.9)] } else { [("_vl9_rr1", 0.9), ("_vl9_rr2", 0.9)] };
    [("_vl5_rr1", 0.2), ("_vl5_rr2", 0.2), ("_vl7_rr1", 0.5), ("_vl7_rr2", 0.5)].into_iter().chain(top).collect()
}
pub fn recipes() -> Vec<Recipe> {
    let mut o = vec![];
    let v3 = || vec![("_v1", 0.25), ("_v2", 0.6), ("_v3", 0.92), ("_v4", 1.0)];
    let v2 = || vec![("_v1", 0.35), ("_v2", 0.9), ("_v3", 1.0)];
    let mut tone = |set, dir, layers, spread| o.push(Recipe { set, dir, layers, make: Make::Tone, spread, turns: false, every: 0.0, octave: None, peak: None, wide: false, also: &[] });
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
    let mut shot = |set, dir, layers, secs, rate, turns, every| o.push(Recipe { set, dir, layers, make: Make::Shot { secs, rate }, spread: 0.0, turns, every, octave: None, peak: None, wide: set == "real.piano", also: &[] });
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
        // Strings, with the vibrato and the bow noise of the players themselves.
        ("real.violin", "VSCO-2-CE/Strings/Solo Violin/Arco Vib", vec![("_p.", 0.35), ("_f.", 0.9)], 0.0),
        ("real.violins", "VSCO-2-CE/Strings/Violin Section/susVib", v2(), 0.0),
        ("real.violas", "VSCO-2-CE/Strings/Viola Section/susvib", v2(), 0.0),
        ("real.cellos", "VSCO-2-CE/Strings/Cello Section/susvib", vec![("_v1", 0.35), ("_v3", 0.9)], 0.0),
        ("real.contrabass", "VSCO-2-CE/Strings/Solo Contrabass/SusVib", vec![("_v1", 0.35), ("_v3", 0.9)], 0.0),
    ] {
        o.push(Recipe { set, dir, layers, make: Make::Held { secs: 3.4, rate: 32000.0 }, spread: 0.0, turns: true, every, octave: None, peak: None, wide: false, also: &[] });
    }
    // Guitars, note by note.
    for (set, dir, layers, secs, every) in [
        ("real.guitar.steel", "Shinyguitar/Samples/acoustic", vec![("_vl1_rr1", 0.25), ("_vl1_rr2", 0.25), ("_vl2_rr1", 0.5), ("_vl2_rr2", 0.5), ("_vl3_rr1", 0.75), ("_vl3_rr2", 0.75), ("_vl4_rr1", 1.0)], 3.6, 0.0),
        ("real.guitar.electric", "BlackGreen/Samples/green/ord", vec![("_p_rr1", 0.3), ("_mf_rr1", 0.6), ("_f_rr1", 0.95)], 3.6, 2.0),
        ("real.guitar.nylon", "SpanishGuitar/samples", vec![(".flac", 0.7)], 3.0, 0.0),
        // Old flat strings, heard at the neck: round and without frets.
        ("real.bass", "Swagbass/notes", vec![("_p_rr1", 0.4), ("_p_rr2", 0.4), ("_f_rr1", 0.7), ("_f_rr2", 0.7), ("_fff_rr1", 0.95), ("_fff_rr2", 0.95)], 3.0, 0.0),
        ("real.upright", "Meatbass/Samples/pizz", vec![("_vl1_rr1", 0.3), ("_vl1_rr2", 0.3), ("_vl2_rr1", 0.55), ("_vl2_rr2", 0.55), ("_vl3_rr1", 0.78), ("_vl3_rr2", 0.78), ("_vl4_rr1", 1.0), ("_vl4_rr2", 1.0)], 2.6, 0.0),
    ] {
        o.push(Recipe { set, dir, layers, make: Make::Shot { secs, rate: 32000.0 }, spread: 0.0, turns: true, every, octave: None, peak: None, wide: false, also: &[] });
    }
    // Drums, by their General MIDI key.
    let mut kit = |keys: f32, dir: &'static str, layers, secs| o.push(Recipe {
        set: "real.kit",
        dir,
        layers,
        make: Make::Kit { keys, secs, rate: 32000.0 },
        spread: 0.0,
        turns: false,
        every: 0.0,
        octave: None,
        peak: None,
        wide: true,
        also: if dir.starts_with("Virt") { &[("oh", "oh_", 0.8), ("kickmic", "kickmic_", 0.7), ("snaremic", "snaremic_", 0.5)] } else { &[] },
    });
    // Strokes of growing strength, two or three of about the same.
    kit(36.0, "Virtuosity/Samples/mid/kick", vec![("snoff_vl1_rr1", 0.25), ("snoff_vl1_rr2", 0.25), ("snoff_vl2_rr1", 0.5), ("snoff_vl2_rr2", 0.5), ("snoff_vl3_rr1", 0.75), ("snoff_vl3_rr2", 0.75), ("snoff_vl3_rr3", 0.75), ("snoff_vl4_rr1", 1.0), ("snoff_vl4_rr2", 1.0)], 0.9);
    kit(37.0, "Virtuosity/Samples/mid/snare", vec![("crossstick_vl4.", 0.4), ("crossstick_vl5.", 0.4), ("crossstick_vl9.", 0.7), ("crossstick_vl10.", 0.7), ("crossstick_vl14.", 1.0), ("crossstick_vl15.", 1.0)], 0.5);
    kit(38.0, "Virtuosity/Samples/mid/snare", vec![
        ("center_vl3.", 0.1), ("center_vl4.", 0.1), ("center_vl9.", 0.28), ("center_vl10.", 0.28), ("center_vl11.", 0.28), ("center_vl16.", 0.48), ("center_vl17.", 0.48), ("center_vl18.", 0.48),
        ("center_vl23.", 0.68), ("center_vl24.", 0.68), ("center_vl25.", 0.68), ("center_vl29.", 0.85), ("center_vl30.", 0.85), ("center_vl31.", 0.85), ("center_vl35.", 1.0), ("center_vl36.", 1.0),
    ], 0.8);
    kit(40.0, "Virtuosity/Samples/mid/snare", vec![("rimshot_vl4.", 0.4), ("rimshot_vl5.", 0.4), ("rimshot_vl8.", 0.7), ("rimshot_vl9.", 0.7), ("rimshot_vl11.", 1.0), ("rimshot_vl12.", 1.0)], 0.8);
    for (k, dir) in [(41.0, "Virtuosity/Samples/mid/ltom"), (48.0, "Virtuosity/Samples/mid/htom")] {
        kit(k, dir, vec![("center_vl3.", 0.25), ("center_vl4.", 0.25), ("center_vl8.", 0.55), ("center_vl9.", 0.55), ("center_vl12.", 0.78), ("center_vl13.", 0.78), ("center_vl15.", 1.0), ("center_vl16.", 1.0)], 1.5);
    }
    kit(42.0, "Virtuosity/Samples/mid/hh", vec![("closed_vl1_rr1", 0.25), ("closed_vl1_rr2", 0.25), ("closed_vl1_rr3", 0.25), ("closed_vl2_rr1", 0.5), ("closed_vl2_rr2", 0.5), ("closed_vl2_rr3", 0.5), ("closed_vl3", 0.75), ("closed_vl4_rr1", 1.0), ("closed_vl4_rr2", 1.0)], 0.4);
    kit(44.0, "Virtuosity/Samples/mid/hh", vec![("pedal_vl1_rr1", 0.4), ("pedal_vl2_rr1", 0.7), ("pedal_vl2_rr2", 0.7), ("pedal_vl3_rr1", 1.0)], 0.5);
    kit(46.0, "Virtuosity/Samples/mid/hh", vec![("open_vl1_rr1", 0.3), ("open_vl2_rr1", 0.55), ("open_vl2_rr2", 0.55), ("open_vl3_rr1", 0.8), ("open_vl3_rr2", 0.8), ("open_vl4_rr1", 1.0)], 2.6);
    kit(49.0, "Virtuosity/Samples/mid/crash", vec![("crash_vl1_rr1", 0.4), ("crash_vl2_rr1", 0.7), ("crash_vl2_rr2", 0.7), ("crash_vl3_rr1", 1.0), ("crash_vl3_rr2", 1.0)], 4.5);
    kit(51.0, "Virtuosity/Samples/mid/ride", vec![("ride_ride_vl1_rr1", 0.35), ("ride_ride_vl1_rr2", 0.35), ("ride_ride_vl1_rr3", 0.35), ("ride_ride_vl2_rr1", 0.65), ("ride_ride_vl2_rr2", 0.65), ("ride_ride_vl2_rr3", 0.65), ("ride_ride_vl3_rr1", 1.0), ("ride_ride_vl3_rr2", 1.0)], 3.2);
    kit(53.0, "Virtuosity/Samples/mid/ride", vec![("bell_vl1_rr1", 0.4), ("bell_vl2_rr1", 0.7), ("bell_vl2_rr2", 0.7), ("bell_vl3_rr1", 1.0)], 3.2);
    kit(55.0, "Virtuosity/Samples/mid/hh", vec![("splash_rr1", 0.8), ("splash_rr2", 0.8)], 2.0);
    kit(54.0, "Virtuosity/Samples/perc/mid/tambourine", vec![("Shake_rr1", 0.7), ("Shake_rr2", 0.7), ("Shake_rr3", 0.7)], 0.6);
    kit(56.0, "Virtuosity/Samples/perc/mid/cowbell", vec![("v1_rr1", 0.4), ("v2_rr1", 0.7), ("v2_rr2", 0.7), ("v3_rr1", 1.0), ("v3_rr2", 1.0)], 0.7);
    for (k, dir) in [(60.0, "Virtuosity/Samples/perc/mid/bongoh"), (61.0, "Virtuosity/Samples/perc/mid/bongol")] {
        kit(k, dir, vec![("v1_rr1", 0.35), ("v1_rr2", 0.35), ("v2_rr1", 0.65), ("v2_rr2", 0.65), ("v3_rr1", 1.0), ("v3_rr2", 1.0)], 0.5);
    }
    kit(62.0, "Virtuosity/Samples/perc/mid/conga", vec![("HitHM1_1_70_rr1", 0.4), ("HitHM1_1_70_rr2", 0.4), ("HitHM1_71_127_rr1", 0.9), ("HitHM1_71_127_rr2", 0.9)], 0.4);
    kit(63.0, "Virtuosity/Samples/perc/mid/conga", vec![("HitN_1_50_rr1", 0.35), ("HitN_1_50_rr2", 0.35), ("HitN_51_100_rr1", 0.65), ("HitN_51_100_rr2", 0.65), ("HitN_101_127_rr1", 1.0), ("HitN_101_127_rr2", 1.0)], 0.7);
    kit(64.0, "Virtuosity/Samples/perc/mid/tumba", vec![("HitN_1_40_rr1", 0.3), ("HitN_41_70_rr1", 0.55), ("HitN_41_70_rr2", 0.55), ("HitN_71_100_rr1", 0.78), ("HitN_71_100_rr2", 0.78), ("HitN_101_127_rr1", 1.0)], 0.8);
    kit(65.0, "Virtuosity/Samples/perc/oh/timbales", vec![("timb13_vl2_rr1", 0.4), ("timb13_vl3_rr1", 0.7), ("timb13_vl3_rr2", 0.7), ("timb13_vl5_rr1", 1.0)], 0.9);
    kit(66.0, "Virtuosity/Samples/perc/oh/timbales", vec![("timb14_vl1_rr1", 0.4), ("timb14_vl2_rr1", 0.7), ("timb14_vl2_rr2", 0.7), ("timb14_vl4_rr1", 1.0)], 0.9);
    kit(67.0, "Virtuosity/Samples/perc/mid/agogo", vec![("High_v1_rr1", 0.4), ("High_v2_rr1", 0.7), ("High_v3_rr1", 1.0)], 0.9);
    kit(68.0, "Virtuosity/Samples/perc/mid/agogo", vec![("Low_v1_rr1", 0.5), ("Low_v2_rr1", 0.9), ("Low_v2_rr2", 0.9)], 0.9);
    kit(69.0, "Virtuosity/Samples/perc/mid/cabasa", vec![("v1_rr1", 0.4), ("v2_rr1", 0.9), ("v2_rr2", 0.9)], 0.4);
    kit(70.0, "Virtuosity/Samples/perc/mid/shaker", vec![("Shake1D_rr1", 0.7), ("Shake1U_rr1", 0.7), ("Shake1D_rr2", 0.7), ("Shake1U_rr2", 0.7)], 0.3);
    kit(71.0, "Virtuosity/Samples/perc/mid/whistle", vec![("Short-001", 0.8), ("Short-002", 0.8)], 0.5);
    kit(72.0, "Virtuosity/Samples/perc/mid/whistle", vec![("Long-001", 0.8)], 1.4);
    kit(73.0, "Virtuosity/Samples/perc/mid/guiro", vec![("Fast_rr1", 0.8), ("Fast_rr2", 0.8)], 0.5);
    kit(74.0, "Virtuosity/Samples/perc/mid/guiro", vec![("Med_rr1", 0.8), ("Med_rr2", 0.8)], 1.0);
    kit(75.0, "Virtuosity/Samples/perc/mid/claves", vec![("v1_rr1", 0.4), ("v2_rr1", 0.7), ("v2_rr2", 0.7), ("v3_rr1", 1.0)], 0.3);
    kit(76.0, "Virtuosity/Samples/perc/oh/woodblock", vec![("hi_vl2_rr1", 0.4), ("hi_vl4_rr1", 0.7), ("hi_vl4_rr2", 0.7), ("hi_vl6_rr1", 1.0)], 0.3);
    kit(77.0, "Virtuosity/Samples/perc/oh/woodblock", vec![("lo_vl2_rr1", 0.4), ("lo_vl4_rr1", 0.7), ("lo_vl4_rr2", 0.7), ("lo_vl6_rr1", 1.0)], 0.3);
    kit(58.0, "Virtuosity/Samples/perc/mid/vibraslap", vec![("Hit_1_70_rr1", 0.5), ("Hit_71_127_rr1", 1.0)], 1.8);
    kit(80.0, "Virtuosity/Samples/perc/mid/triangle", vec![("HitM_v1_rr1", 0.8), ("HitM_v1_rr2", 0.8)], 0.5);
    kit(81.0, "Virtuosity/Samples/perc/mid/triangle", vec![("Hit_v1_rr1", 0.5), ("Hit_v2_rr1", 1.0), ("Hit_v2_rr2", 1.0)], 3.0);
    kit(39.0, "VCSL/Idiophones/Struck Idiophones/Claps", vec![("Clap_rr1", 0.9), ("Clap_rr2", 0.9)], 0.35);
    kit(57.0, "VCSL/Idiophones/Struck Idiophones/Clash Cymbals 1", vec![("mp1", 0.4), ("ff2", 0.95)], 3.5);
    // The same kit with brushes. The very softest strokes are left out: turned up, they hiss.
    // Key 1 is the brush going round on the snare.
    for (keys, dir, layers, secs) in [
        (36.0, "kick_buzz", vec![("_vl4_rr1", 0.15), ("_vl4_rr2", 0.15), ("_vl6_rr1", 0.35), ("_vl6_rr2", 0.35), ("_vl8_rr1", 0.6), ("_vl8_rr2", 0.6), ("_vl10_rr1", 0.85), ("_vl10_rr2", 0.85)], 0.5),
        (38.0, "snare_main", vec![
            ("_vl3_rr1_top", 0.1), ("_vl3_rr2_top", 0.1), ("_vl5_rr1_top", 0.25), ("_vl5_rr2_top", 0.25), ("_vl5_rr3_top", 0.25), ("_vl7_rr1_top", 0.42), ("_vl7_rr2_top", 0.42), ("_vl7_rr3_top", 0.42),
            ("_vl9_rr1_top", 0.6), ("_vl9_rr2_top", 0.6), ("_vl9_rr3_top", 0.6), ("_vl11_rr1_top", 0.78), ("_vl11_rr2_top", 0.78), ("_vl12_rr1_top", 0.95), ("_vl12_rr2_top", 0.95),
        ], 0.9),
        (37.0, "snare_edge", vec![("_vl4_rr1_top", 0.2), ("_vl4_rr2_top", 0.2), ("_vl7_rr1_top", 0.5), ("_vl7_rr2_top", 0.5), ("_vl10_rr1_top", 0.85), ("_vl10_rr2_top", 0.85)], 0.8),
        (40.0, "snare_dig", vec![("_vl4_rr1_top", 0.2), ("_vl4_rr2_top", 0.2), ("_vl6_rr1_top", 0.5), ("_vl6_rr2_top", 0.5), ("_vl10_rr1_top", 0.9), ("_vl10_rr2_top", 0.9)], 1.2),
        (42.0, "hat_closed", vec![("_vl6_rr1", 0.15), ("_vl6_rr2", 0.15), ("_vl8_rr1", 0.35), ("_vl8_rr2", 0.35), ("_vl8_rr3", 0.35), ("_vl10_rr1", 0.6), ("_vl10_rr2", 0.6), ("_vl10_rr3", 0.6), ("_vl12_rr1", 0.9), ("_vl12_rr2", 0.9)], 0.4),
        (44.0, "hat_foot", vec![("_vl3_rr1", 0.2), ("_vl3_rr2", 0.2), ("_vl6_rr1", 0.5), ("_vl6_rr2", 0.5), ("_vl9_rr1", 0.85), ("_vl9_rr2", 0.85)], 0.45),
        (46.0, "hat_open", vec![("_vl6_rr1", 0.2), ("_vl9_rr1", 0.45), ("_vl9_rr2", 0.45), ("_vl12_rr1", 0.75), ("_vl12_rr2", 0.75)], 2.4),
        (49.0, "crash", vec![("_vl6_rr1", 0.2), ("_vl9_rr1", 0.5), ("_vl9_rr2", 0.5), ("_vl12_rr1", 0.85), ("_vl12_rr2", 0.85)], 3.6),
        (51.0, "ride", vec![("_vl5_rr1", 0.15), ("_vl5_rr2", 0.15), ("_vl8_rr1", 0.35), ("_vl8_rr2", 0.35), ("_vl8_rr3", 0.35), ("_vl11_rr1", 0.6), ("_vl11_rr2", 0.6), ("_vl11_rr3", 0.6), ("_vl14_rr1", 0.9), ("_vl14_rr2", 0.9)], 3.2),
        (41.0, "tom_floor", tom(true), 1.4),
        (45.0, "tom_mlow", tom(true), 1.3),
        (47.0, "tom_xmed", tom(false), 1.2),
        (48.0, "tom_mhi", tom(false), 1.2),
        (50.0, "tom_vhi", tom(false), 1.0),
        (1.0, "snare_stir", vec![("stir_dl1_rr1", 0.15), ("stir_dl1_rr2", 0.15), ("stir_dl2_rr1", 0.4), ("stir_dl2_rr2", 0.4), ("stir_dl3_rr1", 0.7), ("stir_dl3_rr2", 0.7)], 7.0),
        (2.0, "snare_flutter", vec![("flutter_rr1", 0.5), ("flutter_rr2", 0.5)], 6.0),
    ] {
        o.push(Recipe { set: "real.brush", dir: Box::leak(format!("SwirlyDrums/Samples/{dir}").into_boxed_str()), layers, make: Make::Kit { keys, secs, rate: 32000.0 }, spread: 0.0, turns: keys < 3.0, every: 0.0, octave: None, peak: None, wide: false, also: &[("_top.", "_btm.", 0.5)] });
    }
    o
}
