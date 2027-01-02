//! Every action has one entry here. The ribbon, the keypad, the shortcuts, the command search
//! and the help all read this list, so they can never disagree.

use crate::app::*;
use crate::draw::Elem;
use crate::edit::part_setup;
use crate::files;
use crate::look::Icon::{self, *};
use crate::model::*;
use eframe::egui::{Key, Modifiers};
use std::collections::HashMap;
use std::sync::OnceLock;

pub struct Command {
    pub id: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    /// Default shortcuts, separated by a space.
    pub key: &'static str,
    pub icon: Icon,
    /// Short text beside the icon in the ribbon, or empty.
    pub label: &'static str,
    /// Other words people search for.
    pub words: &'static str,
}

/// (note value, music symbol) for the keypad.
pub const NOTE_CHARS: [char; 9] = ['\u{E1D0}', '\u{E1D2}', '\u{E1D3}', '\u{E1D5}', '\u{E1D7}', '\u{E1D9}', '\u{E1DB}', '\u{E1DD}', '\u{E1DF}'];

const fn k(id: &'static str, name: &'static str, group: &'static str, key: &'static str, icon: Icon, label: &'static str, words: &'static str) -> Command {
    Command { id, name, group, key, icon, label, words }
}
pub static LIST: &[Command] = &[
    // file
    k("file.new", "New score", "File", "Ctrl+N", Line("new"), "New", "create start blank template"),
    k("file.open", "Open or import a file", "File", "Ctrl+O", Line("open"), "Open", "load musicxml midi mxl musescore mscz import"),
    k("file.save", "Save", "File", "Ctrl+S", Line("save"), "Save", ""),
    k("file.saveas", "Save as", "File", "Ctrl+Shift+S", Line("save-as"), "Save as", "copy rename"),
    k("file.export", "Export", "File", "Ctrl+P", Line("export"), "Export", "pdf print png svg musicxml midi wav audio picture"),
    k("file.backups", "Restore a backup", "File", "", Line("backup"), "Backups", "recover lost version"),
    k("file.sample", "Open the sample score", "File", "", Line("page"), "Sample", "example demo night march"),
    k("file.close", "Close score", "File", "Ctrl+W", Line("close"), "Close", ""),
    k("file.quit", "Quit VillaWolf", "File", "Ctrl+Q", None, "Quit", "exit leave"),
    // edit
    k("edit.undo", "Undo", "Edit", "Ctrl+Z", Line("undo"), "", "back"),
    k("edit.redo", "Redo", "Edit", "Ctrl+Y Ctrl+Shift+Z", Line("redo"), "", "forward"),
    k("edit.cut", "Cut", "Edit", "Ctrl+X", Line("cut"), "", ""),
    k("edit.copy", "Copy", "Edit", "Ctrl+C", Line("copy"), "", ""),
    k("edit.paste", "Paste", "Edit", "Ctrl+V", Line("paste"), "", ""),
    k("edit.cue", "Paste as cue notes", "Edit", "Ctrl+Alt+Shift+V", Line("cue"), "Cue", "small notes another player"),
    k("edit.repeat", "Repeat the selection after itself", "Edit", "R", Line("again"), "Repeat", "duplicate again"),
    k("edit.delete", "Delete", "Edit", "Delete Backspace", Line("clear"), "", "remove erase"),
    k("edit.all", "Select everything", "Edit", "Ctrl+A", Line("select"), "All", ""),
    k("edit.escape", "Stop writing, or clear the selection", "Edit", "Escape Ctrl+Period", None, "", "cancel"),
    k("edit.enter", "Change text, respell a note, or break the line after a bar", "Edit", "Enter", None, "", "enharmonic system break edit"),
    k("edit.text", "Change the selected text", "Edit", "F2", None, "", "edit rename"),
    // moving
    k("go.left", "Previous note", "Move", "Left", None, "", ""),
    k("go.right", "Next note", "Move", "Right", None, "", ""),
    k("go.bar.left", "Previous bar", "Move", "Ctrl+Left", None, "", ""),
    k("go.bar.right", "Next bar", "Move", "Ctrl+Right", None, "", ""),
    k("go.up", "Staff above", "Move", "Alt+PageUp", None, "", ""),
    k("go.down", "Staff below", "Move", "Alt+PageDown", None, "", ""),
    k("go.tobar", "Go to a bar", "Move", "Ctrl+Alt+G", None, "", "jump number measure"),
    k("go.topage", "Go to a page", "Move", "Ctrl+Shift+G", None, "", "jump number"),
    k("go.home", "Beginning of the score", "Move", "Home Ctrl+Home", None, "", "start"),
    k("go.end", "End of the score", "Move", "End Ctrl+End", None, "", ""),
    k("extend.left", "Select less", "Move", "Shift+Left", None, "", "shrink selection"),
    k("extend.right", "Select more", "Move", "Shift+Right", None, "", "extend selection"),
    k("extend.bar.left", "Select a bar less", "Move", "Ctrl+Shift+Left", None, "", ""),
    k("extend.bar.right", "Select a bar more", "Move", "Ctrl+Shift+Right", None, "", ""),
    k("extend.up", "Extend the selection to the staff above", "Move", "Shift+Up", None, "", ""),
    k("extend.down", "Extend the selection to the staff below", "Move", "Shift+Down", None, "", ""),
    k("extend.system", "Select these bars in every staff", "Move", "Alt+Shift+A", None, "", "system passage"),
    // pitch
    k("pitch.up", "Up one step", "Pitch", "Up", Line("up"), "", "higher"),
    k("pitch.down", "Down one step", "Pitch", "Down", Line("down"), "", "lower"),
    k("pitch.oct.up", "Up an octave", "Pitch", "Ctrl+Up", Line("octave-up"), "8", ""),
    k("pitch.oct.down", "Down an octave", "Pitch", "Ctrl+Down", Line("octave-down"), "8", ""),
    k("pitch.semi.up", "Up a semitone", "Pitch", "Shift+PageUp Alt+Up", Line("semi-up"), "½", "chromatic"),
    k("pitch.semi.down", "Down a semitone", "Pitch", "Shift+PageDown Alt+Down", Line("semi-down"), "½", "chromatic"),
    k("pitch.quarter.up", "Up a quarter tone", "Pitch", "", Line("semi-up"), "¼", "microtone"),
    k("pitch.quarter.down", "Down a quarter tone", "Pitch", "", Line("semi-down"), "¼", "microtone"),
    k("pitch.sixth.up", "Up a sixth of a tone", "Pitch", "", Line("semi-up"), "1/6", "microtone"),
    k("pitch.sixth.down", "Down a sixth of a tone", "Pitch", "", Line("semi-down"), "1/6", "microtone"),
    k("pitch.eighth.up", "Up an eighth of a tone", "Pitch", "", Line("semi-up"), "1/8", "microtone arrow"),
    k("pitch.eighth.down", "Down an eighth of a tone", "Pitch", "", Line("semi-down"), "1/8", "microtone arrow"),
    k("pitch.transpose", "Transpose by an interval", "Pitch", "Shift+T", Line("transpose"), "Transpose", "key interval"),
    k("pitch.respell", "Respell the accidental", "Pitch", "Alt+E", Line("respell"), "Respell", "enharmonic"),
    // writing
    k("write.toggle", "Write notes", "Write", "N", Line("write"), "Write", "input enter caret"),
    k("write.rest", "Rest", "Write", "0 Shift+0", Music('\u{E4E5}'), "", "silence"),
    k("note.0", "Write C", "Write", "C", None, "", ""),
    k("note.1", "Write D", "Write", "D", None, "", ""),
    k("note.2", "Write E", "Write", "E", None, "", ""),
    k("note.3", "Write F", "Write", "F", None, "", ""),
    k("note.4", "Write G", "Write", "G", None, "", ""),
    k("note.5", "Write A", "Write", "A", None, "", ""),
    k("note.6", "Write B", "Write", "B", None, "", ""),
    k("add.0", "Add C to the chord", "Write", "Shift+C", None, "", ""),
    k("add.1", "Add D to the chord", "Write", "Shift+D", None, "", ""),
    k("add.2", "Add E to the chord", "Write", "Shift+E", None, "", ""),
    k("add.3", "Add F to the chord", "Write", "Shift+F", None, "", ""),
    k("add.4", "Add G to the chord", "Write", "Shift+G", None, "", ""),
    k("add.5", "Add A to the chord", "Write", "Shift+A", None, "", ""),
    k("add.6", "Add B to the chord", "Write", "Shift+B", None, "", ""),
    k("int.1", "Add a unison above", "Intervals", "1", None, "", "interval chord harmony"),
    k("int.2", "Add a second above", "Intervals", "2", None, "", "interval chord harmony"),
    k("int.3", "Add a third above", "Intervals", "3", None, "", "interval chord harmony"),
    k("int.4", "Add a fourth above", "Intervals", "4", None, "", "interval chord harmony"),
    k("int.5", "Add a fifth above", "Intervals", "5", None, "", "interval chord harmony"),
    k("int.6", "Add a sixth above", "Intervals", "6", None, "", "interval chord harmony"),
    k("int.7", "Add a seventh above", "Intervals", "7", None, "", "interval chord harmony"),
    k("int.8", "Add an octave above", "Intervals", "8", None, "", "interval chord harmony"),
    k("int.9", "Add a ninth above", "Intervals", "9", None, "", "interval chord harmony"),
    k("int.-1", "Add a unison below", "Intervals", "Shift+1", None, "", "interval chord harmony"),
    k("int.-2", "Add a second below", "Intervals", "Shift+2", None, "", "interval chord harmony"),
    k("int.-3", "Add a third below", "Intervals", "Shift+3", None, "", "interval chord harmony"),
    k("int.-4", "Add a fourth below", "Intervals", "Shift+4", None, "", "interval chord harmony"),
    k("int.-5", "Add a fifth below", "Intervals", "Shift+5", None, "", "interval chord harmony"),
    k("int.-6", "Add a sixth below", "Intervals", "Shift+6", None, "", "interval chord harmony"),
    k("int.-7", "Add a seventh below", "Intervals", "Shift+7", None, "", "interval chord harmony"),
    k("int.-8", "Add an octave below", "Intervals", "Shift+8", None, "", "interval chord harmony"),
    k("int.-9", "Add a ninth below", "Intervals", "Shift+9", None, "", "interval chord harmony"),
    k("write.barrest", "Bar rest", "Write", "", Music('\u{E4E3}'), "", "whole empty silence measure"),
    k("dur.-1", "Breve", "Note values", "", Music(NOTE_CHARS[0]), "", "double whole"),
    k("dur.0", "Whole note", "Note values", "", Music(NOTE_CHARS[1]), "", "semibreve"),
    k("dur.1", "Half note", "Note values", "", Music(NOTE_CHARS[2]), "", "minim"),
    k("dur.2", "Quarter note", "Note values", "", Music(NOTE_CHARS[3]), "", "crotchet"),
    k("dur.3", "Eighth note", "Note values", "", Music(NOTE_CHARS[4]), "", "quaver"),
    k("dur.4", "16th note", "Note values", "", Music(NOTE_CHARS[5]), "", "semiquaver"),
    k("dur.5", "32nd note", "Note values", "", Music(NOTE_CHARS[6]), "", "demisemiquaver"),
    k("dur.6", "64th note", "Note values", "", Music(NOTE_CHARS[7]), "", ""),
    k("dur.7", "128th note", "Note values", "", Music(NOTE_CHARS[8]), "", ""),
    k("dur.dot", "Dot", "Note values", ".", Music('\u{E1E7}'), "", "dotted augmentation"),
    k("dur.dots2", "Double dot", "Note values", "", Line("dots-2"), "", "dotted augmentation"),
    k("dur.dots3", "Triple dot", "Note values", "", Line("dots-3"), "", "dotted augmentation"),
    k("acc.-2", "Double flat", "Accidentals", "", Music('\u{E264}'), "", ""),
    k("acc.-1", "Flat", "Accidentals", "[", Music('\u{E260}'), "", "bemol"),
    k("acc.0", "Natural", "Accidentals", "\\", Music('\u{E261}'), "", ""),
    k("acc.1", "Sharp", "Accidentals", "]", Music('\u{E262}'), "", ""),
    k("acc.2", "Double sharp", "Accidentals", "", Music('\u{E263}'), "", ""),
    k("acc.q1", "Quarter tone sharp", "Accidentals", "", Music('\u{E282}'), "", "microtone quarter-tone half sharp stein"),
    k("acc.q-1", "Quarter tone flat", "Accidentals", "", Music('\u{E280}'), "", "microtone quarter-tone half flat"),
    k("acc.q3", "Three quarter tones sharp", "Accidentals", "", Music('\u{E283}'), "", "microtone three-quarter sesquisharp stein"),
    k("acc.q-3", "Three quarter tones flat", "Accidentals", "", Music('\u{E281}'), "", "microtone three-quarter sesquiflat zimmermann"),
    k("acc.paren", "Bracketed accidental", "Accidentals", "", Line("paren-acc"), "", "courtesy cautionary parentheses"),
    k("acc.hide", "Hide or show the accidental", "Accidentals", "", Line("hide"), "", ""),
    k("note.tie", "Tie", "Write", "Alt+T", Line("tie"), "", "hold"),
    k("tup.3", "Triplet", "Tuplets", "Ctrl+3", Word("3"), "", ""),
    k("tup.2", "Duplet", "Tuplets", "Ctrl+2", Word("2"), "", ""),
    k("tup.5", "Quintuplet", "Tuplets", "Ctrl+5", Word("5"), "", ""),
    k("tup.6", "Sextuplet", "Tuplets", "Ctrl+6", Word("6"), "", ""),
    k("tup.7", "Septuplet", "Tuplets", "Ctrl+7", Word("7"), "", ""),
    k("tup.other", "Other tuplet", "Tuplets", "", Word("n:m"), "Other", "ratio nonuplet"),
    k("grace.1", "Grace notes with a slash", "Write", "Alt+J", Music('\u{E560}'), "", "acciaccatura ornament"),
    k("grace.2", "Grace notes without a slash", "Write", "Alt+Shift+J", Music('\u{E562}'), "", "appoggiatura"),
    k("voice.0", "Voice 1", "Voices", "Alt+1", Word("1"), "", "layer"),
    k("voice.1", "Voice 2", "Voices", "Alt+2", Word("2"), "", "layer"),
    k("voice.2", "Voice 3", "Voices", "Alt+3", Word("3"), "", "layer"),
    k("voice.3", "Voice 4", "Voices", "Alt+4", Word("4"), "", "layer"),
    k("voice.next", "Next voice", "Voices", "V", Line("next-voice"), "", "layer"),
    k("voice.swap", "Swap voices 1 and 2 in these bars", "Voices", "Shift+V", Line("next-voice"), "Swap", "exchange layer"),
    k("stem.flip", "Flip stems, or a slur's side", "Beams and stems", "X", Line("flip"), "Flip", "direction"),
    k("beam.auto", "Automatic beams", "Beams and stems", "", Word("Auto"), "", ""),
    k("beam.break", "Start a new beam here", "Beams and stems", "", Line("beam-start"), "", "break"),
    k("beam.join", "Join to the beam before", "Beams and stems", "", Line("beam-mid"), "", ""),
    k("beam.none", "No beam", "Beams and stems", "", Music('\u{E1D7}'), "", "flag"),
    k("beam.end", "End the beam here", "Beams and stems", "", Line("beam-end"), "", "last"),
    k("beam.sub", "Split the inner beams here", "Beams and stems", "", Line("beam-sub"), "", "secondary break"),
    k("note.cue", "Cue size", "Write", "", Music('\u{E1D5}'), "Cue", "small"),
    k("note.hide", "Hide or show notes and rests", "Write", "Ctrl+Shift+H", Line("hide"), "Hide", "invisible"),
    // marks
    k("pick.line", "Choose a line", "Lines", "L", Line("line"), "Lines", "gallery slur hairpin octave pedal trill"),
    k("pick.clef", "Choose a clef", "Clefs", "Q", Music('\u{E050}'), "Clefs", "gallery treble bass"),
    k("pick.symbol", "Choose a symbol", "Articulation", "Z", Music('\u{E566}'), "Symbols", "gallery ornament articulation new music extended technique svg own"),
    k("sym.draw", "Draw a symbol", "Articulation", "", Line("write"), "Draw", "new music own svg graphic sketch"),
    k("sym.fingers", "Fingering chart", "Articulation", "", Line("fingers"), "Fingering", "new music wind keys holes flute oboe clarinet saxophone bassoon recorder valves multiphonic diagram woodwind"),
    k("art.0", "Staccato", "Articulation", "Alt+Comma", Music('\u{E4A2}'), "", "short dot"),
    k("art.1", "Tenuto", "Articulation", "'", Music('\u{E4A4}'), "", "long line"),
    k("art.2", "Accent", "Articulation", ";", Music('\u{E4A0}'), "", ""),
    k("art.3", "Marcato", "Articulation", "/", Music('\u{E4AC}'), "", "hat"),
    k("art.4", "Staccatissimo", "Articulation", "", Music('\u{E4A8}'), "", "wedge"),
    k("art.5", "Fermata", "Articulation", "Alt+F", Music('\u{E4C0}'), "", "pause hold"),
    k("art.6", "Up bow", "Articulation", "", Music('\u{E612}'), "", "strings"),
    k("art.7", "Down bow", "Articulation", "", Music('\u{E610}'), "", "strings"),
    k("art.8", "Harmonic", "Articulation", "", Music('\u{E614}'), "", "open"),
    k("art.9", "Left-hand pizzicato, or stopped", "Articulation", "", Music('\u{E633}'), "", "plus"),
    k("art.10", "Trill", "Ornaments", "", Music('\u{E566}'), "", ""),
    k("art.11", "Mordent", "Ornaments", "", Music('\u{E56D}'), "", ""),
    k("art.12", "Short trill", "Ornaments", "", Music('\u{E56C}'), "", "upper mordent prall"),
    k("art.13", "Turn", "Ornaments", "", Music('\u{E567}'), "", ""),
    k("art.14", "Inverted turn", "Ornaments", "", Music('\u{E568}'), "", ""),
    k("art.15", "Breath mark", "Articulation", "", Music('\u{E4CE}'), "", "comma"),
    k("art.16", "Caesura", "Articulation", "", Music('\u{E4D1}'), "", "railroad"),
    k("art.17", "Snap pizzicato", "Articulation", "", Music('\u{E631}'), "", "bartok"),
    k("art.18", "Scoop", "Jazz", "", Line("scoop"), "", "slide into"),
    k("art.19", "Plop", "Jazz", "", Line("plop"), "", "slide into"),
    k("art.20", "Fall", "Jazz", "", Line("fall"), "", "drop falloff"),
    k("art.22", "Golpe, a knock on the body", "Articulation", "", Word("golpe"), "", "guitar percussion"),
    k("art.23", "Damp all strings", "Articulation", "", Line("damp-all"), "", "guitar harp stop"),
    k("art.24", "Let vibrate (open ties)", "Articulation", "", Word("l.v."), "", "laissez vibrer guitar harp ring"),
    k("art.21", "Doit", "Jazz", "", Line("doit"), "", "lift rise"),
    k("mark.arpup", "Arpeggio upwards", "Ornaments", "", Music('\u{E634}'), "", "roll spread arrow"),
    k("mark.arpdown", "Arpeggio downwards", "Ornaments", "", Music('\u{E635}'), "", "roll spread arrow"),
    k("mark.arpeggio", "Arpeggio", "Ornaments", "", Music('\u{E63C}'), "", "roll spread"),
    k("trem.1", "Tremolo, one stroke", "Ornaments", "", Music('\u{E220}'), "", ""),
    k("trem.2", "Tremolo, two strokes", "Ornaments", "", Music('\u{E221}'), "", ""),
    k("trem.3", "Tremolo, three strokes", "Ornaments", "", Music('\u{E222}'), "", ""),
    k("trem.4", "Tremolo, four strokes", "Ornaments", "", Music('\u{E223}'), "", ""),
    k("trem.5", "Tremolo, five strokes", "Ornaments", "", Music('\u{E224}'), "", ""),
    k("trem.6", "Buzz roll", "Ornaments", "", Music('\u{E22A}'), "", "tremolo z drum"),
    k("dyn.ppp", "ppp", "Dynamics", "", Music('\u{E52A}'), "", "dynamic softest"),
    k("dyn.pp", "pp", "Dynamics", "", Music('\u{E52B}'), "", "dynamic pianissimo"),
    k("dyn.p", "p", "Dynamics", "", Music('\u{E520}'), "", "dynamic piano soft"),
    k("dyn.mp", "mp", "Dynamics", "", Music('\u{E52C}'), "", "dynamic mezzopiano"),
    k("dyn.mf", "mf", "Dynamics", "", Music('\u{E52D}'), "", "dynamic mezzoforte"),
    k("dyn.f", "f", "Dynamics", "", Music('\u{E522}'), "", "dynamic forte loud"),
    k("dyn.ff", "ff", "Dynamics", "", Music('\u{E52F}'), "", "dynamic fortissimo"),
    k("dyn.fff", "fff", "Dynamics", "", Music('\u{E530}'), "", "dynamic loudest"),
    k("dyn.sfz", "sfz", "Dynamics", "", Music('\u{E539}'), "", "dynamic sforzando"),
    k("dyn.fp", "fp", "Dynamics", "", Music('\u{E534}'), "", "dynamic fortepiano"),
    k("span.0", "Slur", "Lines", "S", Line("tie"), "Slur", "legato phrase"),
    k("span.1", "Crescendo", "Lines", "H", Music('\u{E53E}'), "", "hairpin louder"),
    k("span.2", "Diminuendo", "Lines", "Shift+H", Music('\u{E53F}'), "", "hairpin softer decrescendo"),
    k("span.3", "Octave up line", "Lines", "", Word("8va"), "", "ottava"),
    k("span.4", "Octave down line", "Lines", "", Word("8vb"), "", "ottava bassa"),
    k("span.5", "Two octaves up line", "Lines", "", Word("15ma"), "", ""),
    k("span.6", "Two octaves down line", "Lines", "", Word("15mb"), "", ""),
    k("span.7", "Pedal line", "Lines", "", Music('\u{E650}'), "", "sustain"),
    k("span.8", "Trill line", "Lines", "", Word("tr~"), "", ""),
    k("span.9", "Glissando, wavy", "Lines", "", Line("gliss-wavy"), "", "slide"),
    k("span.10", "Glissando, straight", "Lines", "", Line("line"), "", "portamento slide"),
    k("gliss.text", "Glissando with the word", "Lines", "", Word("gliss."), "", "portamento slide straight line text"),
    k("niente.in", "Crescendo from nothing", "Lines", "", Line("niente-in"), "", "niente silence al dal hairpin circle"),
    k("niente.out", "Diminuendo to nothing", "Lines", "", Line("niente-out"), "", "niente silence al dal hairpin circle"),
    k("span.11", "Ritardando", "Lines", "", Word("rit."), "", "slow down"),
    k("span.12", "Accelerando", "Lines", "", Word("accel."), "", "speed up"),
    k("span.18", "Change of sound, with an arrow", "Lines", "", Line("change-line"), "Change", "new music sul ponticello tasto ordinario transition gradual bow arrow"),
    k("span.19", "Held note line", "Lines", "", Line("hold-line"), "Hold", "new music sustain arrow extension time space duration"),
    k("span.20", "Held note line, wavy", "Lines", "", Line("wave-line"), "Wave", "new music sustain arrow vibrato extension"),
    k("span.21", "More bow pressure", "Lines", "", Line("press-more"), "More", "new music overpressure wedge scratch strings"),
    k("span.22", "Less bow pressure", "Lines", "", Line("press-less"), "Less", "new music overpressure wedge scratch strings"),
    k("span.23", "Cluster band to the next chord", "Lines", "", Line("band"), "Band", "new music sliding cluster glissando penderecki"),
    k("span.13", "Palm mute", "Guitar", "Alt+Shift+U", Word("P.M."), "", ""),
    k("span.14", "Let ring", "Guitar", "", Word("ring"), "", ""),
    k("volta.1", "First ending", "Repeats", "", Word("1."), "", "volta"),
    k("volta.2", "Second ending", "Repeats", "", Word("2."), "", "volta"),
    k("clef.0", "Treble clef", "Clefs", "", Music('\u{E050}'), "", ""),
    k("clef.1", "Bass clef", "Clefs", "", Music('\u{E062}'), "", ""),
    k("clef.2", "Alto clef", "Clefs", "", Music('\u{E05C}'), "A", "viola"),
    k("clef.3", "Tenor clef", "Clefs", "", Music('\u{E05C}'), "T", ""),
    k("clef.4", "Treble clef, octave down", "Clefs", "", Music('\u{E052}'), "", "tenor voice guitar"),
    k("clef.5", "Treble clef, octave up", "Clefs", "", Music('\u{E053}'), "", ""),
    k("clef.6", "Bass clef, octave down", "Clefs", "", Music('\u{E064}'), "", ""),
    k("clef.7", "Soprano clef", "Clefs", "", Music('\u{E05C}'), "S", ""),
    k("clef.8", "Percussion clef", "Clefs", "", Music('\u{E069}'), "", "drum"),
    k("bar.key", "Key signature", "Signatures", "K", Music('\u{E262}'), "Key", "sharps flats"),
    k("bar.time", "Time signature", "Signatures", "T", Word("4/4"), "Time", "meter metre pickup"),
    k("line.0", "Single barline", "Barlines", "", Music('\u{E030}'), "", ""),
    k("line.1", "Double barline", "Barlines", "", Music('\u{E031}'), "", ""),
    k("line.2", "Final barline", "Barlines", "", Music('\u{E032}'), "", "end"),
    k("line.3", "Dashed barline", "Barlines", "", Music('\u{E036}'), "", ""),
    k("line.4", "Tick barline", "Barlines", "", Music('\u{E039}'), "", ""),
    k("line.5", "Short barline", "Barlines", "", Music('\u{E038}'), "", ""),
    k("line.6", "Invisible barline", "Barlines", "", Line("hide"), "", "hidden"),
    k("rep.start", "Start repeat", "Repeats", "", Music('\u{E040}'), "", ""),
    k("rep.end", "End repeat", "Repeats", "", Music('\u{E041}'), "", ""),
    k("rep.simile", "Repeat the bar before", "Repeats", "", Music('\u{E500}'), "", "percent simile one bar"),
    k("jump.0", "Segno", "Repeats", "", Music('\u{E047}'), "", ""),
    k("jump.1", "Coda", "Repeats", "", Music('\u{E048}'), "", ""),
    k("jump.2", "To Coda", "Repeats", "", Word("To Coda"), "", ""),
    k("jump.3", "Fine", "Repeats", "", Word("Fine"), "", ""),
    k("jump.4", "D.C.", "Repeats", "", Word("D.C."), "", "da capo"),
    k("jump.5", "D.C. al Fine", "Repeats", "", Word("D.C. Fine"), "", "da capo"),
    k("jump.6", "D.C. al Coda", "Repeats", "", Word("D.C. Coda"), "", "da capo"),
    k("jump.7", "D.S.", "Repeats", "", Word("D.S."), "", "dal segno"),
    k("jump.8", "D.S. al Fine", "Repeats", "", Word("D.S. Fine"), "", "dal segno"),
    k("jump.9", "D.S. al Coda", "Repeats", "", Word("D.S. Coda"), "", "dal segno"),
    k("head.0", "Round notehead", "Noteheads", "Alt+Shift+0", Music('\u{E0A4}'), "", "normal"),
    k("head.1", "Cross notehead", "Noteheads", "Alt+Shift+1", Music('\u{E0A9}'), "", "x"),
    k("head.2", "Diamond notehead", "Noteheads", "Alt+Shift+2", Music('\u{E0DB}'), "", "harmonic"),
    k("head.3", "Slash notehead", "Noteheads", "Alt+Shift+4", Music('\u{E101}'), "", "rhythm"),
    k("head.4", "Triangle notehead", "Noteheads", "", Music('\u{E0BE}'), "", ""),
    k("head.5", "Circled cross notehead", "Noteheads", "", Music('\u{E0B3}'), "", ""),
    k("head.6", "No notehead", "Noteheads", "Alt+Shift+7", Line("hide"), "", "stem only"),
    k("head.7", "Triangle notehead pointing down", "Noteheads", "", Music('\u{E0C7}'), "", "lowest note possible new music"),
    k("head.8", "Square notehead", "Noteheads", "", Music('\u{E0B9}'), "", "new music"),
    k("head.9", "Plus notehead", "Noteheads", "", Music('\u{E0AF}'), "", "new music slap key click"),
    k("head.10", "Half moon notehead", "Noteheads", "", Music('\u{E0CB}'), "", "new music"),
    k("head.11", "Circled notehead", "Noteheads", "", Music('\u{E0E4}'), "", "new music"),
    k("head.12", "Arrow notehead pointing up", "Noteheads", "", Music('\u{E0F0}'), "", "highest note possible new music"),
    k("head.13", "Arrow notehead pointing down", "Noteheads", "", Music('\u{E0F4}'), "", "lowest note possible new music"),
    k("head.14", "Cluster", "Noteheads", "", Line("cluster"), "Cluster", "new music tone cluster block chromatic all notes between"),
    k("head.15", "Cluster of white keys", "Noteheads", "", Line("cluster-white"), "", "new music piano palm cowell"),
    k("head.16", "Cluster of black keys", "Noteheads", "", Line("cluster-black"), "", "new music piano palm cowell"),
    k("head.ghost", "Ghost note, a damped string", "Guitar", "", Music('\u{E0A9}'), "", "dead muted x cross notehead percussive"),
    k("drum.hat", "Hi-hat, closed", "Drums", "", Music('\u{E0A9}'), "Closed hat", "hihat cymbal cross"),
    k("drum.open", "Hi-hat, open", "Drums", "", Music('\u{E0B3}'), "Open hat", "hihat cymbal cross in a circle"),
    k("drum.groove", "Sample drum groove", "Drums", "", Line("drum"), "Sample groove", "beat pattern samba bossa nova funk jazz rock shuffle blues pop drum kit"),
    k("head.paren", "Bracketed notehead", "Noteheads", "", Music('\u{E0CE}'), "", "ghost note parentheses"),
    // words
    k("type.lyric.0", "Lyrics, verse 1", "Words", "Ctrl+L", Line("lyric"), "Verse 1", "text sing words"),
    k("type.lyric.1", "Lyrics, verse 2", "Words", "Ctrl+Alt+L", Line("lyric"), "Verse 2", "text sing words"),
    k("type.lyric.2", "Lyrics, verse 3", "Words", "", Line("lyric"), "Verse 3", "text sing words"),
    k("type.chord", "Chord symbol", "Words", "Ctrl+K", Word("C7"), "Chord", "harmony"),
    k("chord.same", "Repeat the chord before", "Words", "", Line("chord-repeat"), "Same chord", "percent simile harmony lead sheet symbol"),
    k("jazz.poly", "Polychord, one chord over another", "Jazz", "", Line("polychord"), "Polychord", "stacked upper structure harmony F C"),
    k("jazz.slashes", "Fill selection with slashes", "Jazz", "", Line("slashes"), "Fill with slashes", "stemless slash notation comping rhythm section time"),
    k("jazz.kicks", "Kicks over time", "Jazz", "", Line("kicks"), "Kicks over time", "drums hits small notes cues above slashes"),
    k("jazz.stop", "Stop time", "Jazz", "", Line("stop-time"), "Stop time", "square rhythmic notation slashes with stems melody"),
    k("feel.0", "Style: Ballad", "Jazz", "", Line("capsule"), "Ballad", "jazz"),
    k("feel.1", "Style: Medium Swing", "Jazz", "", Line("capsule"), "Medium Swing", "jazz"),
    k("feel.2", "Style: Up Swing", "Jazz", "", Line("capsule"), "Up Swing", "jazz fast"),
    k("feel.3", "Style: Bossa", "Jazz", "", Line("capsule"), "Bossa", "jazz nova"),
    k("feel.4", "Style: Latin", "Jazz", "", Line("capsule"), "Latin", "jazz"),
    k("feel.5", "Style: Funk", "Jazz", "", Line("capsule"), "Funk", "jazz"),
    k("feel.6", "Style: Straight", "Jazz", "", Line("capsule"), "Straight", "jazz even eighths"),
    k("type.capsule", "Text in a rounded bracket", "Jazz", "", Line("capsule"), "Own words", "style capsule time fill solo"),
    k("type.diagram", "Chord diagram", "Guitar", "Shift+K", Music('\u{E856}'), "Diagram", "fretboard grid shape"),
    k("type.technique", "Technique text", "Words", "Ctrl+T", Line("technique"), "Technique", "pizz arco mute"),
    k("type.expression", "Expression text", "Words", "Ctrl+E", Icon::Word("dolce"), "", "italic"),
    k("type.plain", "Plain text", "Words", "", Line("text"), "Plain", ""),
    k("type.boxed", "Boxed text", "Words", "", Line("boxed"), "Boxed", "frame"),
    k("type.figures", "Figured bass", "Words", "", Music('\u{EA5B}'), "Figures", "continuo thoroughbass basso baroque numbers"),
    k("type.dynamic", "Type a dynamic", "Words", "Alt+D", Music('\u{E52D}'), "Type", ""),
    k("type.tempo", "Tempo mark", "Words", "Ctrl+Alt+T", Music('\u{E1D5}'), "Tempo", "speed bpm metronome"),
    k("type.rehearsal", "Rehearsal mark", "Words", "Ctrl+R", Line("rehearsal"), "Rehearsal", "letter section"),
    k("type.finger", "Fingering", "Words", "Alt+G", Icon::Word("1 2"), "Finger", "fingers"),
    k("score.meta", "Title, composer and credits", "Words", "", Line("titles"), "Titles", "subtitle lyricist copyright"),
    // sound
    k("play.toggle", "Play or stop", "Sound", "Space", Line("play"), "Play", "listen playback"),
    k("play.start", "Play from the beginning", "Sound", "Ctrl+Shift+Space", Line("start"), "", "rewind"),
    k("play.from", "Play from the selection", "Sound", "P", Line("play"), "From here", "listen playback"),
    k("play.replay", "Play again from where it last began", "Sound", "Ctrl+Space", Line("reset"), "Replay", "listen playback"),
    k("play.loop", "Loop the selection", "Sound", "Alt+L", Line("loop"), "Loop", "practice repeat"),
    k("play.metro", "Metronome", "Sound", "Alt+M", Line("metro"), "Click", ""),
    k("play.slower", "Slower", "Sound", "Alt+Minus", Word("−"), "", "speed tempo"),
    k("play.faster", "Faster", "Sound", "Alt+Equals", Word("+"), "", "speed tempo"),
    k("play.micro", "Micro-Rhythm", "Sound", "", Line("micro"), "Micro-Rhythm", "groove swing samba feel humanize timing triplets sixteenths playback"),
    k("play.hear", "Hear notes while writing", "Sound", "", Line("hear"), "Hear notes", ""),
    k("play.midi", "MIDI keyboard", "Sound", "", Line("keys"), "MIDI input", "controller device"),
    // guitar
    k("gtr.bend.1", "Bend, half step", "Guitar", "", Word("½"), "", "string pull"),
    k("gtr.bend.3", "Bend, one and a half steps", "Guitar", "", Word("1½"), "", "string pull"),
    k("gtr.bend.release", "Bend and release", "Guitar", "Alt+Shift+R", Line("bend-rel"), "", "string pull back"),
    k("gtr.bend.pre", "Pre-bend", "Guitar", "", Line("bend-pre"), "", "string prebend"),
    k("gtr.bend.prerel", "Pre-bend and release", "Guitar", "", Line("bend-prerel"), "", "string prebend"),
    k("gtr.curve", "Draw a bend or the whammy bar", "Guitar", "Alt+Shift+B", Line("curve"), "Draw", "curve points tremolo bar editor"),
    k("gtr.hopo", "Hammer-on or pull-off to the next note", "Guitar", "Alt+Shift+H", Word("H/P"), "", "ligado legato left hand"),
    k("gtr.slide.legato", "Slide, next note not struck", "Guitar", "Alt+Shift+L", Line("slide-leg"), "", "legato gliss portamento"),
    k("gtr.slide.finger", "Shift of the hand, next note not struck", "Guitar", "", Line("slide-finger"), "", "silent slur shift"),
    k("gtr.slide.in", "Slide in from below, then from above", "Guitar", "", Line("slide-in"), "", "scoop"),
    k("gtr.slide.out", "Slide out downwards, then upwards", "Guitar", "", Line("slide-out"), "", "fall"),
    k("gtr.vib.1", "Vibrato", "Guitar", "Alt+Shift+V", Line("vib"), "", "narrow shake"),
    k("gtr.vib.2", "Wide vibrato", "Guitar", "Alt+Shift+W", Line("vib-wide"), "", "shake strong"),
    k("gtr.tap", "Tapping", "Guitar", "Alt+Shift+T", Word("T"), "", "right hand"),
    k("gtr.slap", "Slap", "Guitar", "", Word("S"), "", "bass thumb"),
    k("gtr.pop", "Pop", "Guitar", "", Word("P"), "", "bass pull"),
    k("gtr.brush.up", "Strum from the lowest string", "Guitar", "", Line("brush-up"), "", "brush stroke"),
    k("gtr.brush.down", "Strum from the highest string", "Guitar", "", Line("brush-down"), "", "brush stroke"),
    k("gtr.rasg", "Rasgueado", "Guitar", "", Word("rasg."), "", "flamenco strum"),
    k("gtr.harm.nat", "Natural harmonic", "Guitar", "Alt+Shift+N", Word("N.H."), "", "flageolet"),
    k("gtr.harm.12", "Artificial harmonic, octave", "Guitar", "Alt+Shift+O", Word("A.H."), "", "flageolet 12"),
    k("gtr.harm.7", "Artificial harmonic, touched a fifth above", "Guitar", "", Word("+7"), "", "flageolet 7"),
    k("gtr.harm.5", "Artificial harmonic, touched a fourth above", "Guitar", "", Word("+5"), "", "flageolet 5"),
    k("gtr.harm.4", "Artificial harmonic, touched a third above", "Guitar", "", Word("+4"), "", "flageolet 4"),
    k("gtr.harm.pinch", "Pinch harmonic", "Guitar", "", Word("P.H."), "", "squeal"),
    k("gtr.harm.tap", "Tapped harmonic", "Guitar", "", Word("T.H."), "", ""),
    k("gtr.bar.dip", "Whammy bar, dip", "Guitar", "Alt+Shift+Z", Line("bar-dip"), "", "tremolo bar"),
    k("gtr.bar.dive", "Whammy bar, dive bomb", "Guitar", "", Line("bar-dive"), "", "tremolo bar"),
    k("gtr.bar.up", "Whammy bar, up from below", "Guitar", "", Line("bar-up"), "", "tremolo bar scoop"),
    k("gtr.fade.in", "Fade in", "Guitar", "", Line("fade-in"), "", "volume swell"),
    k("gtr.fade.out", "Fade out", "Guitar", "", Line("fade-out"), "", "volume"),
    k("gtr.fade.swell", "Volume swell", "Guitar", "", Line("swell"), "", "fade in and out"),
    k("gtr.wah.open", "Wah pedal open", "Guitar", "", Word("wah o"), "", "effect"),
    k("gtr.wah.closed", "Wah pedal closed", "Guitar", "", Word("wah +"), "", "effect"),
    k("gtr.scrape", "Pick scrape down, then up", "Guitar", "", Word("P.S."), "", "plectrum noise"),
    k("gtr.ring", "Let every string ring", "Guitar", "Alt+Shift+G", Line("ring"), "Ring on", "automatic let ring track"),
    k("gtr.lh.0", "Left hand: open string", "Guitar", "", Word("0"), "", "finger fingering"),
    k("gtr.lh.1", "Left hand: first finger", "Guitar", "", Word("1"), "", "index fingering"),
    k("gtr.lh.2", "Left hand: second finger", "Guitar", "", Word("2"), "", "middle fingering"),
    k("gtr.lh.3", "Left hand: third finger", "Guitar", "", Word("3"), "", "ring fingering"),
    k("gtr.lh.4", "Left hand: fourth finger", "Guitar", "", Word("4"), "", "little fingering"),
    k("gtr.lh.5", "Left hand: thumb", "Guitar", "", Word("T"), "", "fingering"),
    k("gtr.rh.0", "Right hand: p, thumb", "Guitar", "", Word("p"), "", "pulgar fingering"),
    k("gtr.rh.1", "Right hand: i, index finger", "Guitar", "", Word("i"), "", "indice fingering"),
    k("gtr.rh.2", "Right hand: m, middle finger", "Guitar", "", Word("m"), "", "medio fingering"),
    k("gtr.rh.3", "Right hand: a, ring finger", "Guitar", "", Word("a"), "", "anular fingering"),
    k("gtr.rh.4", "Right hand: c, little finger", "Guitar", "", Word("c"), "", "chico fingering"),
    k("gtr.circled", "String number", "Guitar", "Alt+Shift+C", Line("string-number"), "", "circled fingering"),
    k("gtr.guide", "Same finger moves on: line, short line, none", "Guitar", "Alt+Shift+E", Line("guide-finger"), "", "shift guide fingering"),
    k("gtr.barre", "Barré", "Guitar", "Alt+Shift+Q", Word("CIII"), "", "barre bar grand capo cejilla"),
    k("gtr.barre.half", "Half barré", "Guitar", "", Word("½C"), "", "barre bar"),
    k("gtr.pos", "Position of the hand", "Guitar", "", Word("VII"), "", "roman fret number"),
    k("gtr.finger.left", "Suggest left-hand fingers", "Guitar", "", Word("1 2 4"), "Left hand", "fingering automatic"),
    k("gtr.finger.right", "Suggest right-hand fingers", "Guitar", "", Word("p i m"), "Right hand", "fingering automatic"),
    k("gtr.finger.strings", "Easiest strings for the selection", "Guitar", "", Line("string-number"), "Strings", "position place fingering automatic"),
    k("gtr.finger.clear", "Clear the fingering", "Guitar", "", Line("hide"), "Clear", "remove fingers"),
    k("gtr.lesson", "Lesson layout: both staves, diagrams, fretboard", "Guitar", "", Line("guitar"), "Lesson", "education teaching pupil"),
    k("gtr.say.pont", "Sul ponticello", "Guitar", "", Word("pont."), "", "bridge metallico"),
    k("gtr.say.tasto", "Sul tasto", "Guitar", "", Word("tasto"), "", "fingerboard"),
    k("gtr.say.flaut", "Flautando", "Guitar", "", Word("flaut."), "", ""),
    k("gtr.say.pizz", "Pizzicato (muted with the hand)", "Guitar", "", Word("pizz."), "", ""),
    k("gtr.say.tambora", "Tambora", "Guitar", "", Word("tamb."), "", "thumb bridge"),
    k("gtr.say.tamburo", "Tamburo", "Guitar", "", Word("tbro"), "", "snare crossed strings"),
    k("gtr.say.secco", "Secco", "Guitar", "", Word("sec."), "", "dry short"),
    k("gtr.say.gliss", "Gliss.", "Guitar", "", Word("gliss."), "", "word"),
    k("gtr.say.ord", "Ordinary playing again", "Guitar", "", Word("ord."), "", "nat. norm. reset"),
    k("gtr.bend.2", "Bend, whole step", "Guitar", "J", Word("full"), "", ""),
    k("gtr.view.both", "Show notation and tab", "Guitar", "Ctrl+Alt+Shift+G", Word("Both"), "Notation + tab", "tablature staves view switch"),
    k("gtr.view.tab", "Show tab only", "Guitar", "Ctrl+Alt+Shift+F", Word("TAB"), "Tab only", "tablature staves view switch"),
    k("gtr.view.notation", "Show notation only", "Guitar", "Ctrl+Alt+Shift+O", Music('\u{E050}'), "Notation only", "standard staves hide tablature view switch"),
    k("gtr.tuning", "Tuning and capo", "Guitar", "Ctrl+Alt+Shift+U", Line("tuning"), "Tuning", "scordatura strings drop open capo transposition cents"),
    k("gtr.slide", "Slide to the next note", "Guitar", "Alt+Shift+S", Word("sl."), "", ""),
    k("gtr.string.up", "Move to the string above", "Guitar", "Alt+Shift+Up", Line("up"), "String", "tab fret"),
    k("gtr.string.down", "Move to the string below", "Guitar", "Alt+Shift+Down", Line("down"), "String", "tab fret"),
    // bars
    k("bars.add", "Add a bar at the end", "Bars", "Ctrl+B", Line("bar-add"), "Add", "measure"),
    k("bars.insert", "Insert a bar before", "Bars", "Ctrl+Shift+B", Line("bar-insert"), "Insert", "measure"),
    k("bars.many", "Add several bars", "Bars", "", Line("bars"), "Several", "measures"),
    k("bars.delete", "Delete bars", "Bars", "Ctrl+Delete", Line("bar-del"), "Delete", "measures remove"),
    // page
    k("view.pages", "Page view", "View", "", Line("pages"), "Pages", ""),
    k("view.strip", "Continuous scroll view", "View", "Shift+P", Line("strip"), "Scroll", "galley strip panorama"),
    k("view.vertical", "Stack pages downwards", "View", "", Line("stack"), "Stack", "vertical"),
    k("page.setup", "Page set-up", "Page", "Ctrl+D", Line("margins"), "Page set-up", "size margins paper a4 letter"),
    k("page.landscape", "Turn the page", "Page", "", Line("landscape"), "Turn", "landscape portrait orientation"),
    k("page.bigger", "Larger staves", "Page", "", Line("staff-up"), "+", "staff size"),
    k("page.smaller", "Smaller staves", "Page", "", Line("staff-down"), "−", "staff size"),
    k("page.system", "System break after this bar", "Page", "", Line("break"), "Line break", "new line"),
    k("page.page", "Page break after this bar", "Page", "Ctrl+Enter", Line("page-break"), "Page break", ""),
    k("page.organise", "Organise layout", "Page", "", Line("organise"), "Organise layout", "professional engraving tidy clean up spacing align automatic beautify"),
    k("page.copy", "Copy the layout of a page to other pages", "Page", "", Line("copy-layout"), "Copy page layout", "transfer same format apply"),
    k("page.four", "Organise bars in groups of 4", "Page", "", Line("groups"), "Groups of 4", "auto breaks system every four bars layout"),
    k("page.makesystem", "Make selection into a system", "Page", "Alt+Shift+M", Line("into-system"), "Into system", "one line together"),
    k("page.makepage", "Make selection into a page", "Page", "Ctrl+Alt+Shift+M", Line("into-page"), "Into page", "together"),
    k("page.lock", "Lock the line breaks as they are", "Page", "Ctrl+Shift+L", Line("lock"), "Lock", "freeze layout format"),
    k("page.unlock", "Remove all breaks", "Page", "Ctrl+Shift+U", Line("unlock"), "Unlock", "automatic layout"),
    k("page.wider", "More room in these bars", "Page", "Alt+Shift+Right", Line("wider"), "Wider", "stretch spacing move right"),
    k("page.narrower", "Less room in these bars", "Page", "Alt+Shift+Left", Line("tighter"), "Tighter", "spacing move left"),
    k("align.row", "Align in a row", "Page", "Ctrl+Shift+R", Line("align-row"), "In a row", "line up same height horizontal dynamics"),
    k("align.column", "Align in a column", "Page", "Ctrl+Shift+C", Line("align-column"), "In a column", "line up under each other vertical"),
    k("page.reset", "Put moved objects back", "Page", "Ctrl+Shift+P", Line("reset"), "Reset", "position default"),
    k("page.respace", "Put note spacing back", "Page", "Ctrl+Shift+N", Line("reset"), "Reset spacing", "width default"),
    k("page.empty", "Hide empty staves", "Page", "Ctrl+Alt+Shift+H", Line("hide"), "Hide empty", ""),
    k("page.showempty", "Show empty staves", "Page", "Ctrl+Alt+Shift+S", None, "", "unhide"),
    k("page.multirest", "Join empty bars into long rests", "Page", "Ctrl+Shift+M", Word("H"), "Long rests", "multirest"),
    // house style
    k("style.open", "House style", "House style", "Ctrl+Shift+E", Line("palette"), "All settings", "engraving rules thickness"),
    k("style.collide", "Avoid collisions", "House style", "", Line("magnet"), "Avoid collisions", "magnetic"),
    k("style.numbers", "Bar numbers", "House style", "", Word("12"), "Bar numbers", ""),
    k("style.tighter", "Tighter note spacing", "House style", "", Word("−"), "Spacing", ""),
    k("style.looser", "Looser note spacing", "House style", "", Word("+"), "Spacing", ""),
    k("style.fonts", "Fonts", "House style", "", Line("font"), "Fonts", "typeface text size bold italic lyrics title"),
    k("style.font", "Next text font", "House style", "", None, "", "typeface"),
    // players
    k("players.open", "Players", "Players", "I", Line("players"), "Players", "instruments add remove staves"),
    k("players.change", "Change instrument from here", "Players", "Ctrl+Alt+Shift+I", Line("change"), "Change", "double switch"),
    k("players.concert", "Show concert pitch", "Players", "Ctrl+Shift+T", Word("C"), "Concert pitch", "transposing sounding"),
    k("players.ossia", "Add an ossia above", "Players", "", Line("ossia"), "Ossia", "alternative staff"),
    k("parts.make", "Make a part for every player", "Players", "", Line("part"), "Make parts", "linked"),
    k("parts.copy", "Copy the layout of a part to other parts", "Players", "", Line("copy-layout"), "Copy part layout", "transfer same format page set-up"),
    k("parts.extract", "Save this part as its own score", "Players", "", Line("extract"), "Extract", ""),
    k("parts.own", "Changes in a part: for the score too, or for this part only", "Players", "", Line("unlink"), "This part only", "independent override link unlink"),
    k("parts.follow", "Let the part follow the score again", "Players", "", Line("link"), "Follow the score", "reset relink part"),
    k("parts.next", "Next part", "Players", "Ctrl+Alt+Period Ctrl+' Alt+W", Line("next-part"), "", "switch"),
    k("arr.explode", "Spread chords over the staves below", "Arrange", "", Line("explode"), "Spread", "explode"),
    k("arr.reduce", "Gather staves into chords", "Arrange", "", Line("reduce"), "Gather", "reduce"),
    k("arr.double", "Double the note values", "Arrange", "", Word("×2"), "Double", "augment"),
    k("arr.halve", "Halve the note values", "Arrange", "", Word("÷2"), "Halve", "diminish"),
    k("arr.retro", "Reverse the order of notes", "Arrange", "", Line("retro"), "Reverse", "retrograde"),
    k("arr.invert", "Mirror the melody", "Arrange", "", Line("invert"), "Mirror", "inversion"),
    k("parts.prev", "Previous part", "Players", "Ctrl+Alt+Comma Ctrl+Shift+'", None, "", "switch"),
    k("parts.switch", "Switch between score and part", "Players", "W Ctrl+Alt+/", Line("part"), "Score or part", "toggle"),
    // workspaces
    k("tab.1", "Workspace: Write", "Workspaces", "Ctrl+Shift+1", None, "", "ribbon tab"),
    k("tab.2", "Workspace: Marks", "Workspaces", "Ctrl+Shift+2", None, "", "ribbon tab"),
    k("tab.3", "Workspace: Words", "Workspaces", "Ctrl+Shift+3", None, "", "ribbon tab"),
    k("tab.4", "Workspace: Sound", "Workspaces", "Ctrl+Shift+4", None, "", "ribbon tab"),
    k("tab.5", "Workspace: Page", "Workspaces", "Ctrl+Shift+5", None, "", "ribbon tab"),
    k("tab.6", "Workspace: House", "Workspaces", "Ctrl+Shift+6", None, "", "ribbon tab"),
    k("tab.7", "Workspace: Players", "Workspaces", "Ctrl+Shift+7", None, "", "ribbon tab"),
    k("tab.8", "Workspace: Review", "Workspaces", "Ctrl+Shift+8", None, "", "ribbon tab"),
    k("tab.9", "Workspace: Jazz", "Workspaces", "Ctrl+Shift+9", None, "", "ribbon tab"),
    // panes and app
    k("pad.0", "Keypad: common notes", "Keypad", "F7", None, "", "page"),
    k("pad.1", "Keypad: more notes", "Keypad", "F8", None, "", "page"),
    k("pad.2", "Keypad: beams and tremolos", "Keypad", "F9", None, "", "page"),
    k("pad.3", "Keypad: articulations", "Keypad", "F10", None, "", "page"),
    k("pad.4", "Keypad: jazz articulations", "Keypad", "F11", None, "", "page"),
    k("pad.5", "Keypad: accidentals", "Keypad", "F12", None, "", "page"),
    k("fpad.0", "Fretted instruments: left hand", "Fretted instruments", "Shift+F7", None, "", "page guitar panel"),
    k("fpad.1", "Fretted instruments: right hand", "Fretted instruments", "Shift+F8", None, "", "page guitar panel"),
    k("fpad.2", "Fretted instruments: harmonics and effects", "Fretted instruments", "Shift+F9", None, "", "page guitar panel"),
    k("fpad.3", "Fretted instruments: sound and words", "Fretted instruments", "Shift+F10", None, "", "page guitar panel"),
    k("fpad.4", "Fretted instruments: fingering", "Fretted instruments", "Shift+F11", None, "", "page guitar panel"),
    k("fpad.5", "Fretted instruments: staves and chords", "Fretted instruments", "Shift+F12", None, "", "page guitar panel"),
    k("pad.next", "Next keypad page", "Keypad", "", None, "", "layout"),
    k("pane.keypad", "Show or hide the keypad", "Panels", "Ctrl+Alt+K Alt+K", Line("keypad"), "Keypad", "panel"),
    k("pane.float", "Float the keypad over the score, or dock it", "Panels", "Alt+Shift+K", Line("float"), "Float keypad", "undock detach move window"),
    k("pane.floatinsp", "Float the inspector over the score, or dock it", "Panels", "Alt+Shift+I", Line("float"), "Float inspector", "undock detach move window properties"),
    k("pane.inspector", "Show or hide the inspector", "Panels", "Ctrl+Shift+I Alt+I", Line("inspector"), "Inspector", "properties panel"),
    k("pane.fretted", "Show or hide the fretted instruments", "Panels", "Ctrl+Alt+Shift+P", Line("guitar"), "Fretted instruments", "guitar bass ukulele tab panel"),
    k("pane.neck", "Show or hide the fretboard", "Panels", "Ctrl+Alt+Shift+N", Line("neck"), "Fretboard", "neck scale chord guitar panel"),
    k("pane.floatneck", "Float the fretboard over the score, or dock it", "Panels", "", Line("float"), "Float fretboard", "undock detach move window neck"),
    k("pane.practice", "Show or hide practice and tuner", "Panels", "Ctrl+Alt+Shift+T", Line("practice"), "Practice", "loop speed trainer count recording backing youtube tuner panel"),
    k("pane.floatpractice", "Float the practice panel over the score, or dock it", "Panels", "", Line("float"), "Float practice", "undock detach move window"),
    k("pane.floatfretted", "Float the fretted instruments over the score, or dock them", "Panels", "Alt+Shift+P", Line("float"), "Float fretted", "undock detach move window guitar"),
    k("pane.mixer", "Show or hide the mixer", "Panels", "M Ctrl+Alt+M", Line("mixer"), "Mixer", "volume sounds panel"),
    k("pane.filter", "Show or hide the filters", "Panels", "Ctrl+Alt+F", Line("filter"), "Filter", "select only copy kind panel"),
    k("pane.floatfilter", "Float the filters over the score, or dock them", "Panels", "Alt+Shift+F", Line("float"), "Float filters", "undock detach move window select"),
    k("pane.parts", "Show or hide the parts list", "Panels", "", Line("part"), "Parts", "panel"),
    k("pane.history", "Show or hide the history", "Panels", "", Line("history"), "History", "undo list panel"),
    k("pane.checks", "Show or hide the score check", "Panels", "", Line("checks"), "Check score", "proofread validate errors panel"),
    k("app.palette", "Find a command", "VillaWolf", "Comma Alt+0", Line("search"), "", "search palette"),
    k("app.help", "Help", "VillaWolf", "F1", Line("help"), "Help", "manual shortcuts keys"),
    k("app.tour", "Show the first steps again", "VillaWolf", "", Line("tour"), "First steps", "tour onboarding tutorial"),
    k("app.status", "What works and what is planned", "VillaWolf", "", Line("status"), "Feature status", "prototype roadmap"),
    k("app.prefs", "Preferences", "VillaWolf", "Ctrl+Comma", Line("gear"), "Preferences", "settings options shortcuts autosave"),
    k("app.keys", "Customise keyboard shortcuts", "VillaWolf", "", Line("keys"), "Shortcuts", "customize hotkeys remap keyboard bindings"),
    k("app.theme", "Day or night colours", "VillaWolf", "", Line("light"), "", "dark light theme"),
    k("app.paper", "Dark paper on screen", "VillaWolf", "", Line("paper"), "Dark paper", "theme night"),
    k("app.ribbon", "Fold the ribbon", "VillaWolf", "Ctrl+F1", Line("panels"), "", "hide toolbar"),
    k("app.focus", "Next area of the window", "VillaWolf", "F6", None, "", "keyboard"),
    k("zoom.in", "Zoom in", "View", "Ctrl+Equals Ctrl+Plus Ctrl+Shift+Plus Ctrl+Shift+Equals", Line("zoom-in"), "+", "larger"),
    k("zoom.out", "Zoom out", "View", "Ctrl+Minus", Line("zoom-out"), "−", "smaller"),
    k("zoom.fit", "Fit the page", "View", "Ctrl+0", Line("fit"), "Fit", "whole"),
    k("zoom.width", "Fit the width", "View", "Ctrl+9", Line("width"), "Width", ""),
    k("filter.off", "Select the whole passage again", "Filter", "", Line("filter-off"), "Whole passage", "unfilter clear"),
    k("filter.chords", "Keep only: chord symbols", "Filter", "", None, "Chord symbols", "filter select harmony"),
    k("filter.dynamics", "Keep only: dynamics", "Filter", "Alt+Shift+D", None, "Dynamics", "filter select hairpins loud soft"),
    k("filter.expression", "Keep only: expression text", "Filter", "", None, "Expression text", "filter select "),
    k("filter.lyrics", "Keep only: lyrics", "Filter", "", None, "Lyrics", "filter select words syllables"),
    k("filter.rehearsal", "Keep only: rehearsal marks", "Filter", "", None, "Rehearsal marks", "filter select "),
    k("filter.staff", "Keep only: staff text", "Filter", "", None, "Staff text", "filter select plain boxed"),
    k("filter.system", "Keep only: system text", "Filter", "", None, "System text", "filter select tempo segno coda jumps"),
    k("filter.technique", "Keep only: technique text", "Filter", "", None, "Technique text", "filter select "),
    k("filter.hairpins", "Keep only: hairpins", "Filter", "", None, "Hairpins", "filter select crescendo diminuendo"),
    k("filter.octaves", "Keep only: octave lines", "Filter", "", None, "Octave lines", "filter select 8va 8vb"),
    k("filter.pedal", "Keep only: pedal lines", "Filter", "", None, "Pedal lines", "filter select "),
    k("filter.slurs", "Keep only: slurs", "Filter", "", None, "Slurs", "filter select phrase"),
    k("filter.lines", "Keep only: other lines", "Filter", "", None, "Other lines", "filter select trill glissando rit accel palm mute"),
    k("filter.grace", "Keep only: grace notes", "Filter", "", None, "Grace notes", "filter select ornament"),
    k("filter.notes", "Keep only: notes and chords", "Filter", "", None, "Notes and chords", "filter select "),
    k("filter.rests", "Keep only: rests", "Filter", "", None, "Rests", "filter select "),
    k("filter.tuplets", "Keep only: tuplets", "Filter", "", None, "Tuplets", "filter select triplets"),
    k("filter.untied", "Keep only: non-tied notes", "Filter", "", None, "Non-tied notes", "filter select "),
    k("filter.c1", "Keep only: top note of chords, to copy", "Filter", "", None, "Top note", "filter select chord melody"),
    k("filter.c2", "Keep only: 2nd note of chords, to copy", "Filter", "", None, "2nd note", "filter select chord melody"),
    k("filter.c3", "Keep only: 3rd note of chords, to copy", "Filter", "", None, "3rd note", "filter select chord melody"),
    k("filter.cb", "Keep only: bottom note of chords, to copy", "Filter", "", None, "Bottom note", "filter select chord melody"),
    k("filter.s1", "Keep only: top note or single notes, to copy", "Filter", "Ctrl+Alt+1", None, "Top note or single notes", "filter select chord melody"),
    k("filter.s2", "Keep only: 2nd note or single notes, to copy", "Filter", "Ctrl+Alt+2", None, "2nd note or single notes", "filter select chord melody"),
    k("filter.s3", "Keep only: 3rd note or single notes, to copy", "Filter", "Ctrl+Alt+3", None, "3rd note or single notes", "filter select chord melody"),
    k("filter.sb", "Keep only: bottom note or single notes, to copy", "Filter", "Ctrl+Alt+Shift+B", None, "Bottom note or single notes", "filter select chord melody"),
    k("filter.d1", "Keep only: top note of chords, to delete", "Filter", "", None, "Top note", "filter select chord remove"),
    k("filter.d2", "Keep only: 2nd note of chords, to delete", "Filter", "", None, "2nd note", "filter select chord remove"),
    k("filter.d3", "Keep only: 3rd note of chords, to delete", "Filter", "", None, "3rd note", "filter select chord remove"),
    k("filter.db", "Keep only: bottom note of chords, to delete", "Filter", "", None, "Bottom note", "filter select chord remove"),
    k("filter.e1", "Keep only: top note or single notes, to delete", "Filter", "", None, "Top note or single notes", "filter select chord remove"),
    k("filter.e2", "Keep only: 2nd note or single notes, to delete", "Filter", "", None, "2nd note or single notes", "filter select chord remove"),
    k("filter.e3", "Keep only: 3rd note or single notes, to delete", "Filter", "", None, "3rd note or single notes", "filter select chord remove"),
    k("filter.eb", "Keep only: bottom note or single notes, to delete", "Filter", "", None, "Bottom note or single notes", "filter select chord remove"),
    k("filter.v1", "Keep only: voice 1", "Filter", "Ctrl+Alt+Shift+1", None, "Voice 1", "filter select "),
    k("filter.v2", "Keep only: voice 2", "Filter", "Ctrl+Alt+Shift+2", None, "Voice 2", "filter select "),
    k("filter.v3", "Keep only: voice 3", "Filter", "Ctrl+Alt+Shift+3", None, "Voice 3", "filter select "),
    k("filter.v4", "Keep only: voice 4", "Filter", "Ctrl+Alt+Shift+4", None, "Voice 4", "filter select "),
    k("filter.o1", "Keep only: voice 1 only", "Filter", "", None, "Voice 1 only", "filter select "),
    k("filter.o2", "Keep only: voice 2 only", "Filter", "", None, "Voice 2 only", "filter select "),
    k("filter.o3", "Keep only: voice 3 only", "Filter", "", None, "Voice 3 only", "filter select "),
    k("filter.o4", "Keep only: voice 4 only", "Filter", "", None, "Voice 4 only", "filter select "),
    k("filter.p1", "Keep only: player 1, to delete", "Filter", "", None, "Player 1", "filter select divisi split"),
    k("filter.p2", "Keep only: player 2, to delete", "Filter", "", None, "Player 2", "filter select divisi split"),
    k("filter.bars", "Keep only: all barlines", "Filter", "", None, "All barlines", "filter select "),
    k("filter.special", "Keep only: special barlines", "Filter", "", None, "Special barlines", "filter select double repeat final"),
    k("filter.plain", "Keep only: non-special barlines", "Filter", "", None, "Non-special barlines", "filter select normal single"),
    k("filter.figures", "Keep only: figured bass", "Filter", "", None, "Figured bass", "filter select continuo thoroughbass"),
    k("filter.diagrams", "Keep only: chord diagrams", "Filter", "", None, "Chord diagrams", "filter select guitar frets"),
    k("filter.hidden", "Keep only: hidden objects", "Filter", "", None, "Hidden objects", "filter select invisible"),
    k("filter.simile", "Keep only: repeat bars", "Filter", "", None, "Repeat bars", "filter select simile percent"),
];

pub fn all() -> &'static [Command] {
    LIST
}
pub fn get(id: &str) -> Option<&'static Command> {
    static M: OnceLock<HashMap<&'static str, usize>> = OnceLock::new();
    M.get_or_init(|| LIST.iter().enumerate().map(|(i, c)| (c.id, i)).collect()).get(id).map(|i| &LIST[*i])
}

/// The workspaces and what their ribbon holds: (caption, command ids).
pub const TABS: &[(&str, &[(&str, &[&str])])] = &[
    (
        "WRITE",
        &[
            ("Clipboard", &["edit.copy", "edit.cut", "edit.paste", "edit.cue", "edit.repeat", "edit.delete", "pane.filter"]),
            ("Notes", &["write.toggle", "note.tie", "grace.1", "grace.2", "note.cue", "note.hide"]),
            ("Tuplets", &["tup.3", "tup.2", "tup.5", "tup.6", "tup.7", "tup.other"]),
            ("Pitch", &["pitch.up", "pitch.down", "pitch.oct.up", "pitch.oct.down", "pitch.semi.up", "pitch.semi.down", "pitch.transpose", "pitch.respell"]),
            ("Microtones", &["acc.q-3", "acc.q-1", "acc.q1", "acc.q3", "pitch.quarter.up", "pitch.quarter.down", "pitch.sixth.up", "pitch.sixth.down", "pitch.eighth.up", "pitch.eighth.down"]),
            ("Beams and stems", &["beam.auto", "beam.break", "beam.join", "beam.end", "beam.sub", "beam.none", "stem.flip"]),
            ("Bars", &["bars.add", "bars.insert", "bars.many", "bars.delete"]),
            ("Signatures", &["bar.key", "bar.time"]),
        ],
    ),
    (
        "MARKS",
        &[
            ("Dynamics", &["dyn.pp", "dyn.p", "dyn.mp", "dyn.mf", "dyn.f", "dyn.ff", "dyn.sfz", "dyn.fp", "span.1", "span.2", "niente.in", "niente.out"]),
            ("Lines", &["span.0", "span.7", "span.3", "span.4", "span.8", "span.10", "gliss.text", "span.9", "span.11", "span.12"]),
            ("Articulation", &["art.0", "art.1", "art.2", "art.3", "art.4", "art.5", "art.6", "art.7", "art.8", "art.9", "art.17", "art.15", "art.16"]),
            ("Ornaments", &["art.10", "art.11", "art.12", "art.13", "art.14", "mark.arpeggio", "mark.arpup", "mark.arpdown", "trem.1", "trem.2", "trem.3", "trem.6"]),
            ("Clefs", &["clef.0", "clef.1", "clef.2", "clef.3", "clef.4", "clef.8"]),
            ("Barlines", &["line.0", "line.1", "line.2", "line.3", "rep.start", "rep.end", "rep.simile", "volta.1", "volta.2"]),
            ("Jumps", &["jump.0", "jump.1", "jump.2", "jump.3", "jump.4", "jump.5", "jump.7", "jump.9"]),
            ("Noteheads", &["head.0", "head.1", "head.2", "head.3", "head.4", "head.5", "head.paren"]),
            ("New music", &["pick.symbol", "sym.draw", "sym.fingers", "head.14", "head.15", "head.16", "span.18", "span.19", "span.20", "span.21", "span.22", "span.23", "head.7", "head.8", "head.9", "head.10", "head.11", "head.12", "head.13"]),
        ],
    ),
    (
        "WORDS",
        &[
            ("Lyrics", &["type.lyric.0", "type.lyric.1", "type.lyric.2"]),
            ("Harmony", &["type.chord", "chord.same", "jazz.poly", "type.diagram", "type.figures"]),
            ("Text", &["type.technique", "type.expression", "type.plain", "type.boxed", "type.dynamic", "type.finger"]),
            ("For everyone", &["type.tempo", "type.rehearsal"]),
            ("Front page", &["score.meta"]),
            ("Look", &["style.fonts"]),
        ],
    ),
    (
        "SOUND",
        &[
            ("Transport", &["play.toggle", "play.start", "play.loop", "play.metro", "pane.practice"]),
            ("Speed", &["play.slower", "play.faster"]),
            ("Feel", &["play.micro"]),
            ("Balance", &["pane.mixer"]),
            ("Writing", &["play.hear", "play.midi"]),
            ("Sound files", &["file.export"]),
        ],
    ),
    (
        "PAGE",
        &[
            ("View", &["view.pages", "view.strip", "view.vertical", "zoom.fit", "zoom.width"]),
            ("Paper", &["page.setup", "page.landscape"]),
            ("Staff size", &["page.bigger", "page.smaller"]),
            ("Layout", &["page.organise", "page.copy"]),
            ("Breaks", &["page.four", "page.makesystem", "page.makepage", "page.system", "page.page", "page.lock", "page.unlock"]),
            ("Spacing", &["page.wider", "page.narrower", "page.reset"]),
            ("Align", &["align.row", "align.column"]),
            ("Staves", &["page.empty", "page.multirest"]),
        ],
    ),
    (
        "HOUSE",
        &[
            ("House style", &["style.open", "style.fonts"]),
            ("Spacing", &["style.tighter", "style.looser"]),
            ("Rules", &["style.collide", "style.numbers"]),
            ("Front page", &["score.meta"]),
        ],
    ),
    (
        "PLAYERS",
        &[
            ("Players", &["players.open", "players.change", "players.ossia", "players.concert"]),
            ("Guitar shows", &["gtr.view.both", "gtr.view.tab", "gtr.view.notation", "gtr.tuning", "gtr.ring"]),
            ("Teach", &["gtr.lesson", "gtr.finger.left", "gtr.finger.right", "gtr.finger.strings", "gtr.finger.clear"]),
            ("Linked parts", &["pane.parts", "parts.make", "parts.copy", "parts.next", "parts.own", "parts.follow", "parts.extract"]),
            ("Arrange", &["arr.explode", "arr.reduce", "arr.double", "arr.halve", "arr.retro", "arr.invert"]),
        ],
    ),
    (
        "REVIEW",
        &[
            ("Proof", &["pane.checks", "pane.history"]),
            ("Safety", &["file.backups"]),
            ("Panels", &["pane.keypad", "pane.float", "pane.inspector", "pane.floatinsp", "pane.filter", "pane.floatfilter", "pane.fretted", "pane.floatfretted", "pane.neck", "pane.floatneck", "pane.practice", "pane.floatpractice", "pane.mixer", "pane.parts"]),
            ("Look", &["app.theme", "app.paper", "app.ribbon"]),
            ("VillaWolf", &["app.help", "app.tour", "app.status", "app.keys", "app.prefs"]),
        ],
    ),
    (
        "JAZZ",
        &[
            ("Rhythm section", &["jazz.slashes", "jazz.kicks", "jazz.stop"]),
            ("Drums", &["drum.hat", "drum.open", "drum.groove"]),
            ("Style", &["feel.0", "feel.1", "feel.2", "feel.3", "feel.4", "feel.5", "feel.6", "type.capsule"]),
            ("Slides", &["art.18", "art.19", "art.20", "art.21"]),
            ("Noteheads", &["head.0", "head.1", "head.3", "head.paren"]),
        ],
    ),
];

// ---------------------------------------------------------------- shortcuts

/// "Ctrl+Shift+K" in one fixed order and spelling, or None when it isn't a key.
pub fn normal(t: &str) -> Option<String> {
    let mut m = Modifiers::NONE;
    let mut rest = t.trim();
    loop {
        if let Some(r) = rest.strip_prefix("Ctrl+") {
            m.ctrl = true;
            rest = r;
        } else if let Some(r) = rest.strip_prefix("Alt+") {
            m.alt = true;
            rest = r;
        } else if let Some(r) = rest.strip_prefix("Shift+") {
            m.shift = true;
            rest = r;
        } else {
            break;
        }
    }
    let key = match rest {
        "'" => Key::Quote,
        "/" => Key::Slash,
        "Up" => Key::ArrowUp,
        "Down" => Key::ArrowDown,
        "Left" => Key::ArrowLeft,
        "Right" => Key::ArrowRight,
        r => Key::from_name(r)?,
    };
    Some(spell(m, key))
}
pub fn spell(m: Modifiers, k: Key) -> String {
    let n = match k {
        Key::ArrowUp => "Up",
        Key::ArrowDown => "Down",
        Key::ArrowLeft => "Left",
        Key::ArrowRight => "Right",
        Key::OpenBracket => "[",
        Key::CloseBracket => "]",
        Key::Backslash => "\\",
        Key::Comma => ",",
        Key::Period => ".",
        Key::Semicolon => ";",
        Key::Quote => "'",
        Key::Slash => "/",
        Key::Minus => "-",
        Key::Equals => "=",
        k => k.name(),
    };
    format!("{}{}{}{n}", if m.ctrl || m.command { "Ctrl+" } else { "" }, if m.alt { "Alt+" } else { "" }, if m.shift { "Shift+" } else { "" })
}
/// The shortcuts in force for a command.
pub fn keys_of(p: &Prefs, c: &Command) -> Vec<String> {
    let t = p.keys.get(c.id).map_or(c.key, |s| s.as_str());
    t.split(' ').filter(|x| !x.is_empty()).filter_map(normal).collect()
}
pub fn keymap(p: &Prefs) -> HashMap<String, &'static str> {
    // Keys the person chose win over the ones that came with VillaWolf.
    let (own, given): (Vec<&Command>, Vec<&Command>) = LIST.iter().partition(|c| p.keys.contains_key(c.id));
    given.into_iter().chain(own).flat_map(|c| keys_of(p, c).into_iter().map(|k| (k, c.id))).collect()
}
/// Fuzzy search: every typed word must appear somewhere.
pub fn search(q: &str) -> Vec<&'static Command> {
    let q = q.to_lowercase();
    let ws: Vec<&str> = q.split_whitespace().collect();
    let mut v: Vec<(i32, &Command)> = LIST
        .iter()
        .filter_map(|c| {
            let name = c.name.to_lowercase();
            let more = format!("{} {}", c.group.to_lowercase(), c.words);
            let mut sc = 0;
            for w in &ws {
                sc += if name == *w {
                    0
                } else if name.starts_with(w) {
                    1
                } else if name.split(' ').any(|x| x.starts_with(w)) {
                    2
                } else if name.contains(w) {
                    4
                } else if more.split(' ').any(|x| x.starts_with(w)) {
                    5
                } else {
                    return Option::None;
                };
            }
            Some((sc, c))
        })
        .collect();
    v.sort_by_key(|x| x.0);
    v.into_iter().map(|x| x.1).collect()
}

// ---------------------------------------------------------------- running them

/// Things only the window can do; the rest is done right here.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ask {
    ZoomIn,
    ZoomOut,
    Fit,
    Width,
    NextArea,
}

fn tail<T: std::str::FromStr>(id: &str) -> Option<T> {
    id.rsplit('.').next()?.parse().ok()
}
/// The sign an accidental's command writes: `acc.1` a sharp, `acc.q3` three quarter tones up.
fn written(id: &str) -> Option<Alt> {
    let a = id.strip_prefix("acc.")?;
    match a.strip_prefix('q') {
        Some(q) => q.parse::<i32>().ok().map(|q| Alt::of(q * 50)),
        Option::None => a.parse::<i8>().ok().map(Alt::from),
    }
}
/// Commands that make sense without an open score.
pub fn always(id: &str) -> bool {
    id.starts_with("app.") || id.starts_with("pad.") || id.starts_with("tab.") || matches!(id, "file.new" | "file.open" | "file.sample" | "file.backups" | "file.quit" | "play.midi" | "play.hear")
}

impl App {
    pub fn can(&self, id: &str) -> bool {
        if self.score.is_none() {
            return always(id);
        }
        match id {
            "edit.undo" => !self.undo.is_empty(),
            "edit.redo" => !self.redo.is_empty(),
            "filter.off" => self.filter_active(),
            "edit.paste" | "edit.cue" => self.clip.is_some(),
            "parts.extract" | "parts.own" => matches!(self.showing, Showing::Part(_)),
            "parts.follow" => self.own_count() > 0,
            "parts.next" | "parts.prev" | "parts.switch" => !self.s().parts.is_empty(),
            _ => true,
        }
    }
    /// Lit up in the ribbon and keypad.
    pub fn is_on(&self, id: &str) -> bool {
        match id {
            "app.paper" => return self.prefs.dark_paper,
            "play.hear" => return self.prefs.hear_notes,
            "parts.own" => return self.part_only && matches!(self.showing, Showing::Part(_)),
            "play.midi" => return self.midi_in.open.is_some(),
            _ => {}
        }
        if id.starts_with("filter.") {
            return self.filter_on(id);
        }
        if let Some(p) = crate::float::pane_for(id) {
            return self.prefs.float_of(p).is_some_and(|f| f.on);
        }
        if let Some(p) = pane_of(id) {
            if let Some(f) = self.prefs.float_of(p).filter(|f| f.on) {
                return f.open;
            }
            return self.prefs.left.contains(&p) || self.prefs.right.contains(&p);
        }
        let Some(s) = &self.score else { return false };
        if id == "gtr.ring" {
            return self.fret_player().is_some_and(|p| s.staves.iter().any(|x| x.player == p && x.ring));
        }
        if id.starts_with("gtr.view.") {
            return self.fret_player().and_then(|p| s.fret_view(p)) == Some(fret_view_of(id));
        }
        match id {
            "write.toggle" => return self.caret.is_some(),
            "play.toggle" => return self.speaker.playing(),
            "play.loop" => return self.looping,
            "play.metro" => return self.metro,
            "view.pages" => return !self.strip,
            "view.strip" => return self.strip,
            "view.vertical" => return self.prefs.vertical,
            "page.empty" => return self.setup().hide_empty,
            "page.multirest" => return self.setup().multirest,
            "page.landscape" => return self.setup().w > self.setup().h,
            "style.collide" => return s.style.avoid_collisions,
            "style.numbers" => return s.style.bar_numbers,
            "players.concert" => return s.concert,
            _ => {}
        }
        let head = |h: Option<(Head, AccMode, Alt)>, id: &str| -> bool {
            let Some((hd, m, a)) = h else { return false };
            match id {
                "acc.paren" => m == AccMode::Paren,
                "acc.hide" => m == AccMode::Hide,
                _ if id.starts_with("acc.") => a != Alt::default() && written(id) == Some(a),
                _ => Head::ALL.get(tail::<usize>(id).unwrap_or(9)).map_or(false, |x| x.0 == hd),
            }
        };
        if self.caret.is_some() {
            let p = &self.pen;
            let m = &p.more;
            return match id {
                "dur.dot" => p.dur.dots == 1,
                "dur.dots2" => p.dur.dots == 2,
                "dur.dots3" => p.dur.dots == 3,
                "note.tie" => p.tie.is_some() || self.prev_event().and_then(|x| s.find_event(x.0, x.1, x.2, x.3)).map_or(false, |e| !e.1.is_rest() && e.1.notes.iter().all(|n| n.tie)),
                "note.cue" => m.cue,
                "head.paren" => m.paren,
                "head.ghost" => p.head == Some(Head::Cross),
                "acc.paren" => m.acc == AccMode::Paren,
                "acc.hide" => m.acc == AccMode::Hide,
                "mark.arpeggio" => m.arpeggio == Some(0),
                "mark.arpup" => m.arpeggio == Some(1),
                "mark.arpdown" => m.arpeggio == Some(-1),
                "beam.sub" => m.sub,
                _ if id.starts_with("beam.") => beam_mode(id) == Some(m.beam),
                _ if id.starts_with("trem.") => tail(id) == Some(m.trem),
                _ if id.starts_with("dur.") => tail(id) == Some(p.dur.base),
                _ if id.starts_with("acc.") => p.acc.is_some() && written(id) == p.acc,
                _ if id.starts_with("voice.") => tail(id) == Some(p.voice),
                _ if id.starts_with("grace.") => tail(id) == Some(p.grace),
                _ if id.starts_with("art.") => tail::<u32>(id).map_or(false, |b| p.art >> b & 1 == 1),
                _ if id.starts_with("head.") => p.head.map_or(false, |h| head(Some((h, AccMode::Auto, Alt::default())), id)),
                _ => false,
            };
        }
        // The first selected note speaks for the selection.
        let Some(t) = self.first_target() else { return false };
        let Some((_, e)) = s.find_event(t.0, t.1, t.2, t.3) else { return false };
        let n = match &self.sel {
            Sel::Items(v) => v.iter().find_map(|x| if let Elem::Note { n, .. } = x { e.notes.get(*n) } else { Option::None }),
            _ => e.notes.first(),
        };
        match id {
            "dur.dot" => e.dur.dots == 1,
            "dur.dots2" => e.dur.dots == 2,
            "dur.dots3" => e.dur.dots == 3,
            "head.paren" => n.map_or(false, |n| n.paren),
            "head.ghost" => n.map_or(false, |n| n.head == Head::Cross),
            "drum.hat" | "drum.open" => s.staves[t.0].kind == StaffKind::Percussion && n.map_or(false, |n| n.pitch.diatonic() == HAT && n.head == if id == "drum.hat" { Head::Cross } else { Head::CircleX }),
            "write.rest" => e.is_rest(),
            "note.tie" => n.map_or(false, |n| n.tie),
            "note.cue" => e.cue,
            "note.hide" => e.hidden,
            "mark.arpeggio" => e.arpeggio && e.arp_dir == 0,
            "mark.arpup" => e.arpeggio && e.arp_dir > 0,
            "mark.arpdown" => e.arpeggio && e.arp_dir < 0,
            "beam.sub" => e.sub,
            _ if id.starts_with("beam.") => beam_mode(id) == Some(e.beam),
            _ if id.starts_with("gtr.") => crate::fretcmd::has(id, e, n).unwrap_or(false),
            _ if id.starts_with("dur.") => tail(id) == Some(e.dur.base),
            _ if id.starts_with("voice.") => tail(id) == Some(t.2),
            _ if id.starts_with("trem.") => tail(id) == Some(e.trem),
            _ if id.starts_with("tup.") => e.tup.map_or(false, |u| tail(id) == Some(u.n)),
            _ if id.starts_with("art.") => tail::<u32>(id).map_or(false, |b| e.art >> b & 1 == 1),
            _ if id.starts_with("acc.") || id.starts_with("head.") => {
                let (d, c, _) = s.shift_at(t.0, t.1);
                head(n.map(|n| (n.head, n.acc, n.pitch.transpose(d, c).alt())), id)
            }
            _ => false,
        }
    }
    /// Cheap version of `targets().first()` for the ribbon, asked many times a frame.
    pub fn first_target(&self) -> Option<Target> {
        match &self.sel {
            Sel::Items(v) if v.len() == 1 => self.targets().first().copied(),
            Sel::Items(_) => self.targets().first().copied(),
            Sel::Range(r) => {
                let s = self.s();
                let c = s.cell(r.s0, r.a.0);
                c.voices.iter().enumerate().find_map(|(v, evs)| {
                    let mut t = 0;
                    evs.iter().find_map(|e| {
                        t += e.ticks();
                        (t > r.a.1).then_some((r.s0, r.a.0, v, e.id, t - e.ticks()))
                    })
                })
            }
            Sel::None => Option::None,
        }
    }

    /// Do it. Returns a wish when the window itself has to act.
    pub fn run(&mut self, id: &'static str) -> Option<Ask> {
        if !self.can(id) {
            return Option::None;
        }
        let n: Option<i64> = tail(id);
        let head = id.split('.').next().unwrap();
        match (head, n) {
            ("filter", _) if id == "filter.off" => self.unfilter(),
            ("filter", _) => self.apply_filter(id, false),
            ("note", Some(n)) => self.letter(n as i8, false),
            ("add", Some(n)) => self.letter(n as i8, true),
            ("int", Some(n)) => self.interval(n as i32),
            ("fpad", Some(n)) => self.fret_page(n as usize),
            ("pad", Some(n)) => {
                (self.keypad_page, self.fret_pad) = (n as usize, false);
                self.name_page();
            }
            ("tab", Some(n)) => {
                self.tab = n as usize - 1;
                self.prefs.ribbon = true;
            }
            ("dur", Some(n)) => self.set_dur(n as i8),
            ("acc", _) if written(id).is_some() => self.accidental(written(id).unwrap()),
            ("tup", Some(n)) => {
                let compound = self.anchor().map_or(false, |a| self.s().time_at(a.1).compound());
                let m = match n {
                    2 => 3,
                    3 => 2,
                    5 | 6 | 7 => 4,
                    _ => 8,
                };
                // A duplet fills the time of three in compound time.
                let _ = compound;
                self.tuplet(n as u16, m)
            }
            ("grace", Some(n)) => {
                if self.caret.is_none() {
                    self.start_input();
                }
                self.pen.grace = if self.pen.grace == n as u8 { 0 } else { n as u8 };
            }
            ("voice", Some(n)) => self.voice(n as usize),
            ("art", Some(n)) => self.toggle_art(1 << n),
            ("trem", Some(n)) => self.tremolo(n as u8),
            ("head", Some(n)) => self.head(Head::ALL[n as usize].0),
            ("span", Some(n)) => self.add_span(SpanKind::ALL[n as usize].0, ""),
            ("gliss", _) => self.add_span(SpanKind::GlissLine, "gliss."),
            ("niente", _) => self.niente(if id == "niente.in" { SpanKind::Cresc } else { SpanKind::Dim }),
            ("volta", Some(n)) => self.add_span(SpanKind::Volta, &format!("{n}.")),
            ("clef", Some(n)) => self.set_clef(Clef::PICK[n as usize].0),
            ("line", Some(n)) => self.bar_edit("Barline", true, |b| (b.barline, b.repeat_end) = (Barline::ALL[n as usize].0, 0)),
            ("jump", Some(n)) => {
                let j = Jump::ALL[n as usize].0;
                self.bar_edit(j.text(), !matches!(j, Jump::Segno | Jump::Coda), |b| {
                    if b.jumps.contains(&j) {
                        b.jumps.retain(|x| *x != j)
                    } else {
                        b.jumps.push(j)
                    }
                })
            }
            ("feel", Some(n)) => self.style_mark(crate::jazz::STYLES[n as usize]),
            ("dyn", _) => self.add_mark(MarkKind::Dynamic(id[4..].into())),
            ("beam", _) => self.note_opt(id),
            _ => return self.run_named(id),
        }
        Option::None
    }
    fn run_named(&mut self, id: &'static str) -> Option<Ask> {
        if let Some(p) = crate::float::pane_for(id) {
            let on = self.prefs.float_of(p).is_some_and(|f| f.on);
            self.prefs.float_pane(p, !on);
            self.prefs.save();
            return Option::None;
        }
        if let Some(p) = pane_of(id) {
            if let Some(f) = self.prefs.float_mut(p).filter(|f| f.on) {
                f.open = !f.open;
                self.prefs.save();
                return Option::None;
            }
            let (l, r) = (&mut self.prefs.left, &mut self.prefs.right);
            if l.contains(&p) || r.contains(&p) {
                l.retain(|x| *x != p);
                r.retain(|x| *x != p);
            } else if matches!(p, Pane::Keypad | Pane::Fretted) {
                l.push(p);
            } else if p == Pane::Filter {
                // On top, where it can be seen beside the inspector.
                r.insert(0, p);
            } else {
                r.push(p);
            }
            self.prefs.save();
            return Option::None;
        }
        let words = match id {
            "type.lyric.0" => Some(Words::Lyric(0)),
            "type.lyric.1" => Some(Words::Lyric(1)),
            "type.lyric.2" => Some(Words::Lyric(2)),
            "type.chord" => Some(Words::Chord),
            "type.diagram" => Some(Words::Diagram),
            "type.figures" => Some(Words::Figures),
            "type.capsule" => Some(Words::Text(TextStyle::Capsule)),
            "type.technique" => Some(Words::Text(TextStyle::Technique)),
            "type.expression" => Some(Words::Text(TextStyle::Expression)),
            "type.plain" => Some(Words::Text(TextStyle::Plain)),
            "type.boxed" => Some(Words::Text(TextStyle::Boxed)),
            "type.dynamic" => Some(Words::Dynamic),
            "type.tempo" => Some(Words::Tempo),
            "type.rehearsal" => Some(Words::Rehearsal),
            "type.finger" => Some(Words::Finger),
            _ => Option::None,
        };
        if let Some(w) = words {
            self.start_typing(w);
            return Option::None;
        }
        match id {
            "jazz.poly" => self.polychord(),
            "jazz.slashes" => self.slashes(),
            "head.ghost" => self.ghost(),
            "drum.hat" => self.hat(false),
            "drum.open" => self.hat(true),
            "drum.groove" => self.dialog = Some(Dialog::Groove),
            "jazz.kicks" => self.kicks(),
            "jazz.stop" => self.stop_time(),
            "file.new" | "file.open" | "file.sample" | "file.close" | "file.quit" if self.dirty() => self.dialog = Some(Dialog::Unsaved(id)),
            "file.new" | "file.open" | "file.sample" | "file.close" | "file.quit" => self.go_on(id),
            "file.save" => {
                self.save();
            }
            "file.saveas" => {
                self.save_as();
            }
            "file.export" => self.dialog = Some(Dialog::Export),
            "file.backups" => self.dialog = Some(Dialog::Backups),
            "edit.undo" => self.undo(),
            "edit.redo" => self.redo(),
            "edit.copy" => {
                if self.copy() {
                    let what = self.filter_name().map_or("Copied".into(), |n| format!("Copied: {n}"));
                    self.say(&what);
                }
            }
            "edit.cut" => {
                if self.copy() {
                    self.delete();
                }
            }
            "edit.paste" => self.paste(false),
            "edit.cue" => self.paste(true),
            "edit.repeat" => self.repeat(),
            "edit.delete" if self.caret.is_some() => self.rub_out(),
            "edit.delete" => self.delete(),
            "edit.all" => self.select_all(),
            "edit.escape" if self.speaker.playing() => self.speaker.stop(),
            "edit.escape" if self.caret.is_some() => self.leave_writing(),
            "edit.escape" => self.select(Sel::None),
            "edit.enter" => self.enter(),
            "edit.text" => {
                let e = match &self.sel {
                    Sel::Items(v) if v.len() == 1 => Some(v[0]),
                    _ => Option::None,
                };
                if let Some(e) = e {
                    self.retype(e);
                }
            }
            "go.tobar" => self.dialog = Some(Dialog::GoTo(false)),
            "go.topage" => self.dialog = Some(Dialog::GoTo(true)),
            "pick.line" => self.dialog = Some(Dialog::Pick("Lines")),
            "pick.clef" => self.dialog = Some(Dialog::Pick("Clefs")),
            "sym.draw" => self.dialog = Some(Dialog::Sketch),
            "sym.fingers" => self.dialog = Some(Dialog::Fingers),
            "pick.symbol" => self.dialog = Some(Dialog::Pick("Symbols")),
            "go.left" => self.go(false, false),
            "go.right" => self.go(true, false),
            "go.bar.left" => self.go(false, true),
            "go.bar.right" => self.go(true, true),
            "go.up" => self.go_staff(false),
            "go.down" => self.go_staff(true),
            "go.home" | "go.end" => {
                let staff = self.anchor().map_or(self.view().staves[0], |a| a.0);
                let bar = if id == "go.home" { 0 } else { self.s().bars.len() - 1 };
                if let Some(c) = &mut self.caret {
                    (c.bar, c.tick) = (bar, 0);
                } else {
                    self.select(Sel::Items(vec![Elem::BarRest { staff, bar }]));
                    let e = self.events(staff, bar, 0);
                    if let Some(e) = if bar == 0 { e.first() } else { e.last() } {
                        let el = self.elem_at(staff, bar, 0, &e.1);
                        self.select(Sel::Items(vec![el]));
                    }
                }
                self.reveal = true;
            }
            "extend.left" => self.extend(-1, 0, false),
            "extend.right" => self.extend(1, 0, false),
            "extend.bar.left" => self.extend(-1, 0, true),
            "extend.bar.right" => self.extend(1, 0, true),
            "extend.up" => self.extend(0, -1, false),
            "extend.down" => self.extend(0, 1, false),
            "extend.system" => {
                self.leave_writing();
                if let (Some((a, b)), Some((s0, s1))) = (self.bar_range(), self.view().staves.iter().copied().fold(Option::None, |r: Option<(usize, usize)>, i| Some(r.map_or((i, i), |r| (r.0.min(i), r.1.max(i)))))) {
                    let end = (b, self.s().bar_len(b));
                    self.select(Sel::Range(Range { s0, s1, a: (a, 0), b: end }));
                }
            }
            // On tablature the octave keys move a note to another string.
            "pitch.oct.up" | "pitch.oct.down" if self.caret.is_none() && self.first_target().is_some_and(|t| self.s().staves[t.0].kind == StaffKind::Tab) => self.move_string(if id == "pitch.oct.up" { -1 } else { 1 }),
            "pitch.up" => self.nudge(true, 0),
            "pitch.down" => self.nudge(false, 0),
            "pitch.oct.up" => self.nudge(true, 1),
            "pitch.oct.down" => self.nudge(false, 1),
            "pitch.semi.up" => self.nudge(true, 2),
            "pitch.semi.down" => self.nudge(false, 2),
            "pitch.quarter.up" => self.nudge(true, 3),
            "pitch.quarter.down" => self.nudge(false, 3),
            "pitch.sixth.up" => self.nudge(true, 4),
            "pitch.sixth.down" => self.nudge(false, 4),
            "pitch.eighth.up" => self.nudge(true, 5),
            "pitch.eighth.down" => self.nudge(false, 5),
            "pitch.transpose" => self.dialog = Some(Dialog::Transpose),
            "pitch.respell" => self.respell(),
            "chord.same" => self.add_mark(MarkKind::Chord(crate::staffdraw::SAME.into())),
            "write.toggle" if self.caret.is_some() => return self.run_named("edit.escape"),
            "write.toggle" => self.start_input(),
            "write.rest" => self.write_rest(),
            "write.barrest" => self.bar_rest(),
            "pad.next" => {
                self.keypad_page = (self.keypad_page + 1) % crate::keypad::PAGES.len();
                self.name_page();
            }
            "dur.dot" => self.dot(1),
            "dur.dots2" => self.dot(2),
            "dur.dots3" => self.dot(3),
            "head.paren" | "mark.arpup" | "mark.arpdown" => self.note_opt(id),
            "acc.paren" | "acc.hide" | "stem.flip" => self.note_opt(id),
            "note.tie" => self.tie(),
            "tup.other" => self.dialog = Some(Dialog::Tuplet),
            "voice.swap" => self.swap_voices(),
            "voice.next" => {
                let v = (self.pen.voice + 1) % 4;
                self.voice(v);
                self.say(&format!("Voice {}", v + 1));
            }
            "note.cue" => self.note_opt("cue.toggle"),
            "note.hide" => self.note_opt("hide"),
            "mark.arpeggio" => self.note_opt("arpeggio"),
            "bar.key" => self.dialog = Some(Dialog::Key),
            "bar.time" => self.dialog = Some(Dialog::Time),
            "rep.start" => self.repeat_line(false),
            "rep.end" => self.repeat_line(true),
            "rep.simile" => {
                if let Some((st, bar, _)) = self.need_anchor() {
                    if bar == 0 {
                        self.warn("There is no bar before this one to repeat.");
                    } else {
                        self.edit("Repeat-bar sign", |s| {
                            let c = s.cell_mut(st, bar);
                            c.simile = !c.simile;
                            c.voices = Default::default();
                        });
                    }
                }
            }
            "score.meta" => self.dialog = Some(Dialog::Meta),
            "play.toggle" => self.play(false),
            "play.start" => {
                self.speaker.stop();
                self.play(true)
            }
            "play.from" => {
                self.speaker.stop();
                self.play(false)
            }
            "play.replay" => {
                self.speaker.stop();
                self.play_at(self.began)
            }
            "play.loop" => {
                self.looping = !self.looping;
                self.refresh_sound();
                self.play_changed();
            }
            "play.metro" => {
                self.metro = !self.metro;
                self.play_changed();
            }
            "play.slower" | "play.faster" => {
                self.speed = (self.speed + if id == "play.slower" { -0.1 } else { 0.1 }).clamp(0.2, 2.0);
                self.play_changed();
                self.say(&format!("Playing at {:.0} % speed", self.speed * 100.0));
            }
            "play.micro" => self.dialog = Some(Dialog::MicroRhythm),
            "play.hear" => {
                self.prefs.hear_notes = !self.prefs.hear_notes;
                self.prefs.save();
            }
            "play.midi" | "app.prefs" => self.dialog = Some(Dialog::Prefs),
            "gtr.curve" => self.dialog = Some(Dialog::Curve),
            "gtr.ring" => self.auto_ring(),
            "gtr.lesson" => self.lesson(),
            "gtr.finger.left" | "gtr.finger.right" | "gtr.finger.strings" | "gtr.finger.clear" => self.suggest(id),
            "gtr.barre" | "gtr.barre.half" | "gtr.pos" => self.position(id),
            "gtr.tuning" => self.dialog = Some(Dialog::Tuning),
            "gtr.view.both" | "gtr.view.tab" | "gtr.view.notation" => match self.fret_player() {
                Some(p) => self.set_fret_view(p, fret_view_of(id)),
                _ => self.warn("Select a guitar, bass or ukulele first."),
            },
            // With bars selected these keys move the staves, as in Sibelius.
            "gtr.string.up" | "gtr.string.down" if matches!(&self.sel, Sel::Range(r) if self.s().staves[r.s0].kind != StaffKind::Tab) => self.move_staves(if id == "gtr.string.up" { -1.0 } else { 1.0 }),
            "gtr.string.up" => self.move_string(-1),
            "gtr.string.down" => self.move_string(1),
            "bars.add" => self.insert_bars(1, true),
            "bars.insert" => self.insert_bars(1, false),
            "bars.many" => self.dialog = Some(Dialog::AddBars),
            "bars.delete" => self.delete_bars(),
            "view.pages" => self.strip = false,
            "view.strip" => self.strip = !self.strip,
            "view.vertical" => {
                self.prefs.vertical = !self.prefs.vertical;
                self.prefs.save();
                self.reveal = true;
            }
            "page.setup" => self.dialog = Some(Dialog::PageSetup),
            "page.landscape" => self.edit_setup("Turn the page", |p| std::mem::swap(&mut p.w, &mut p.h)),
            "page.bigger" => self.edit_setup("Staff size", |p| p.staff_mm = (p.staff_mm + 0.25).min(12.0)),
            "page.smaller" => self.edit_setup("Staff size", |p| p.staff_mm = (p.staff_mm - 0.25).max(2.5)),
            "page.system" => self.toggle_break(Break::System),
            "page.page" => self.toggle_break(Break::Page),
            "page.lock" => self.lock_breaks(),
            "page.unlock" => self.edit_setup("Remove all breaks", |p| {
                p.breaks.clear();
                p.whole.clear();
            }),
            "page.organise" => self.organise(),
            "page.copy" => {
                self.ensure_layout();
                self.dialog = Some(Dialog::CopyPage);
            }
            "parts.copy" if self.s().parts.len() < 2 => self.warn("Make parts first. Then one can take over the layout of another."),
            "parts.copy" => self.dialog = Some(Dialog::CopyPart(Option::None)),
            "page.four" => self.group_bars(4),
            "page.makesystem" => self.make_into(Break::System),
            "page.makepage" => self.make_into(Break::Page),
            "align.row" | "align.column" => self.align(id == "align.row"),
            "page.wider" | "page.narrower" if self.caret.is_none() && matches!(&self.sel, Sel::Items(v) if !v.iter().any(|e| matches!(e, Elem::Note { .. } | Elem::Rest { .. } | Elem::BarRest { .. }))) => {
                // A single thing moves sideways; a bar line gives room to one bar and takes it from the other.
                let by = if id == "page.wider" { 1.0 } else { -1.0 };
                self.ensure_layout();
                match &self.sel {
                    Sel::Items(v) => match v[0] {
                        Elem::Barline { bar } => self.pull_once(self.grip_bar(bar), [by, 0.0]),
                        _ => self.shift_items(by, 0.0),
                    },
                    _ => {}
                }
            }
            "page.wider" | "page.narrower" => {
                let Some((a, b)) = self.bar_range() else {
                    self.warn("Select the bars to change.");
                    return Option::None;
                };
                let f = if id == "page.wider" { 1.1 } else { 1.0 / 1.1 };
                self.edit("Bar width", |s| (a..=b).for_each(|i| s.bar_mut(i).stretch = (s.bars[i].stretch * f).clamp(STRETCH.0, STRETCH.1)));
            }
            "page.reset" => self.reset_position(),
            "page.respace" => {
                let Some((a, b)) = self.bar_range() else {
                    self.warn("Select the bars to change.");
                    return Option::None;
                };
                self.edit("Reset note spacing", |s| (a..=b).for_each(|i| s.bar_mut(i).stretch = 1.0));
            }
            "page.showempty" => self.edit_setup("Show empty staves", |p| p.hide_empty = false),
            "page.empty" => self.edit_setup("Hide empty staves", |p| p.hide_empty = !p.hide_empty),
            "page.multirest" => self.edit_setup("Long rests", |p| p.multirest = !p.multirest),
            "style.open" => self.dialog = Some(Dialog::Style),
            "style.fonts" => self.dialog = Some(Dialog::Fonts),
            "style.collide" => self.edit("Avoid collisions", |s| s.style.avoid_collisions = !s.style.avoid_collisions),
            "style.numbers" => self.edit("Bar numbers", |s| s.style.bar_numbers = !s.style.bar_numbers),
            "style.tighter" => self.edit_smooth("Note spacing", |s| s.style.spacing = (s.style.spacing - 0.05).max(0.5)),
            "style.looser" => self.edit_smooth("Note spacing", |s| s.style.spacing = (s.style.spacing + 0.05).min(2.5)),
            "style.font" => {
                let f = crate::fonts::BUILT_IN;
                let i = f.iter().position(|x| x.0 == self.s().style.text_font).unwrap_or(0);
                self.edit("Text font", |s| s.style.text_font = f[(i + 1) % f.len()].0.into());
            }
            "players.open" => self.dialog = Some(Dialog::Players),
            "players.change" => {
                if self.need_anchor().is_some() {
                    self.dialog = Some(Dialog::ChangeInstrument);
                }
            }
            "players.concert" => self.edit("Concert pitch", |s| s.concert = !s.concert),
            "players.ossia" => match (self.anchor(), self.bar_range()) {
                (Some(a), Some((x, y))) => {
                    self.edit("Add ossia", |s| s.add_ossia(a.0, x, y + 1));
                    self.select(Sel::None);
                    self.caret = Option::None;
                }
                _ => self.warn("Select the bars that need an alternative."),
            },
            "parts.make" => {
                let n = self.s().parts.len();
                self.edit("Make parts", |s| {
                    let mut seen: HashMap<String, usize> = HashMap::new();
                    for p in s.players.clone() {
                        let c = seen.entry(p.instr.name.clone()).or_default();
                        *c += 1;
                        if s.parts.iter().any(|x| x.players == [p.id]) {
                            continue;
                        }
                        let same = s.players.iter().filter(|x| x.instr.name == p.instr.name).count();
                        let name = if same > 1 { format!("{} {}", p.instr.name, c) } else { p.instr.name.clone() };
                        let setup = part_setup(&s.setup);
                        s.parts.push(Part { id: new_id(), name, players: vec![p.id], setup, own: Default::default() });
                    }
                });
                if self.s().parts.len() == n {
                    self.never_mind();
                    self.say("Every player already has a part.");
                } else {
                    self.say("Parts are ready. They follow every change in the full score.");
                    if !self.is_on("pane.parts") {
                        self.run_named("pane.parts");
                    }
                }
            }
            "parts.own" => {
                self.part_only = !self.part_only;
                self.say(if self.part_only { "Changes you make in a part now stay in that part." } else { "Changes you make in a part now go to the score too." });
            }
            "parts.follow" => self.follow_score(),
            "parts.next" | "parts.prev" => {
                // The full score is number 0, the parts follow.
                let p = &self.s().parts;
                let i = match self.showing {
                    Showing::Full => 0,
                    Showing::Part(id) => p.iter().position(|x| x.id == id).map_or(0, |i| i + 1),
                };
                let n = p.len() + 1;
                let i = (i + if id == "parts.next" { 1 } else { n - 1 }) % n;
                let to = i.checked_sub(1).map_or(Showing::Full, |i| Showing::Part(p[i].id));
                self.show(to);
            }
            "parts.switch" => {
                let to = match self.showing {
                    Showing::Part(_) => Showing::Full,
                    Showing::Full => {
                        // The part of the selected staff.
                        let p = &self.s().parts;
                        let own = self.anchor().map(|a| self.s().staves[a.0].player);
                        let x = p.iter().find(|x| own.is_some_and(|o| x.players.contains(&o))).unwrap_or(&p[0]);
                        Showing::Part(x.id)
                    }
                };
                self.show(to);
            }
            "parts.extract" => {
                if let Showing::Part(pid) = self.showing {
                    let part = self.s().parts.iter().find(|x| x.id == pid).cloned().unwrap();
                    let sc = self.s().placed_for(Some(pid)).extract(&part);
                    let name = format!("{} - {}", self.title(), part.name);
                    if let Some(p) = pick_save(&name, files::EXT, "VillaWolf score") {
                        match files::write_safely(&p, files::to_text(&sc).as_bytes()) {
                            Ok(()) => self.say(&format!("Saved the {} part as its own score.", part.name)),
                            Err(e) => self.warn(&e),
                        }
                    }
                }
            }
            "arr.explode" => self.arrange(true),
            "arr.reduce" => self.arrange(false),
            "arr.double" => self.transform("double"),
            "arr.halve" => self.transform("halve"),
            "arr.retro" => self.transform("retro"),
            "arr.invert" => self.transform("invert"),
            "app.palette" => {
                self.palette = Some(String::new());
                self.palette_ix = 0;
            }
            "app.help" => self.dialog = Some(Dialog::Help),
            "app.keys" => self.dialog = Some(Dialog::Keys),
            "app.tour" => self.prefs.toured = false,
            "app.status" => self.dialog = Some(Dialog::Status),
            "app.theme" => {
                self.prefs.dark = !self.prefs.dark;
                self.prefs.save();
            }
            "app.paper" => {
                self.prefs.dark_paper = !self.prefs.dark_paper;
                self.prefs.save();
            }
            "app.ribbon" => {
                self.prefs.ribbon = !self.prefs.ribbon;
                self.prefs.save();
            }
            "app.focus" => return Some(Ask::NextArea),
            "zoom.in" => return Some(Ask::ZoomIn),
            "zoom.out" => return Some(Ask::ZoomOut),
            "zoom.fit" => return Some(Ask::Fit),
            "zoom.width" => return Some(Ask::Width),
            _ if self.technique(id, get(id).map_or("", |c| c.name)) => {}
            _ => debug_assert!(false, "no action for {id}"),
        }
        Option::None
    }
    /// Say which keypad page is on when the pane isn't there to show it.
    fn name_page(&mut self) {
        if !self.is_on("pane.keypad") {
            self.say(&format!("Keypad: {}", crate::keypad::PAGES[self.keypad_page].name));
        }
    }
    pub fn show(&mut self, to: Showing) {
        self.showing = to;
        self.place_own();
        self.caret = Option::None;
        self.typing = Option::None;
        // Keep the selection only where it can be seen.
        let v = self.view().staves;
        let ok = match &self.sel {
            Sel::Range(r) => v.contains(&r.s0) && v.contains(&r.s1),
            Sel::Items(_) => self.targets().iter().all(|t| v.contains(&t.0)),
            Sel::None => true,
        };
        if !ok {
            self.select(Sel::None);
        }
        self.reveal = true;
    }
    /// The part of new/open/close/quit that comes after unsaved work is dealt with.
    pub fn go_on(&mut self, id: &'static str) {
        match id {
            "file.new" => self.dialog = Some(Dialog::New),
            "file.open" => {
                if let Some(p) = rfd::FileDialog::new().add_filter("Music", &[files::EXT, "musicxml", "xml", "mxl", "mus", "musx", "gp", "gpx", "gp5", "gp4", "gp3", "gtp", "mscz", "mscx", "mid", "midi"]).add_filter("VillaWolf score", &[files::EXT]).add_filter("MusicXML", &["musicxml", "xml", "mxl"]).add_filter("Finale", &["mus", "musx"]).add_filter("MuseScore", &["mscz", "mscx"]).add_filter("Guitar Pro", &["gp", "gpx", "gp5", "gp4", "gp3", "gtp"]).add_filter("MIDI", &["mid", "midi"]).pick_file() {
                    self.open_path(p);
                }
            }
            "file.sample" => self.open_score(crate::sample::sample(), Option::None, true),
            "file.close" => self.close_score(),
            "file.backups.open" => self.dialog = Some(Dialog::Backups),
            "file.quit" => {
                if let Some(s) = &self.session {
                    s.clear();
                }
                self.quit = true;
            }
            _ => {}
        }
    }
    pub fn save(&mut self) -> bool {
        match self.path.clone() {
            Some(p) => self.save_to(p),
            Option::None => self.save_as(),
        }
    }
    pub fn save_as(&mut self) -> bool {
        match pick_save(&self.title(), files::EXT, "VillaWolf score") {
            Some(p) => self.save_to(p),
            Option::None => false,
        }
    }
    /// Play the selected notes on the next string up or down, at the same pitch.
    fn move_string(&mut self, by: i32) {
        let Some(t) = self.first_target() else { return self.warn("Select a note on a guitar staff first.") };
        let tuning = self.tuning_for(t.0);
        let has_tab = {
            let s = self.s();
            let p = s.staves[t.0].player;
            s.staves.iter().any(|x| x.player == p && x.kind == StaffKind::Tab)
        };
        if !has_tab {
            return self.warn("Only players with tablature have strings to choose from.");
        }
        self.each("Change string", |e, h| {
            let fr = crate::staffdraw::tab_frets(&e.notes, &tuning);
            for (n, st, _) in &fr {
                if h.map_or(false, |h| h != *n) {
                    continue;
                }
                let to = *st as i32 + by;
                if to < 0 || to as usize >= tuning.len() || fr.iter().any(|f| f.1 as i32 == to) {
                    continue;
                }
                let f = e.notes[*n].pitch.midi() - tuning[to as usize] as i32;
                if (0..=24).contains(&f) {
                    e.notes[*n].string = Some(to as u8);
                }
            }
        });
    }
}
pub fn beam_mode(id: &str) -> Option<BeamMode> {
    Some(match id {
        "beam.auto" => BeamMode::Auto,
        "beam.break" => BeamMode::Break,
        "beam.join" => BeamMode::Join,
        "beam.end" => BeamMode::End,
        "beam.none" => BeamMode::None,
        _ => return Option::None,
    })
}
fn fret_view_of(id: &str) -> FretView {
    match id {
        "gtr.view.both" => FretView::Both,
        "gtr.view.tab" => FretView::Tab,
        _ => FretView::Notation,
    }
}
fn pane_of(id: &str) -> Option<Pane> {
    Some(match id {
        "pane.keypad" => Pane::Keypad,
        "pane.inspector" => Pane::Inspector,
        "pane.mixer" => Pane::Mixer,
        "pane.filter" => Pane::Filter,
        "pane.fretted" => Pane::Fretted,
        "pane.neck" => Pane::Neck,
        "pane.practice" => Pane::Practice,
        "pane.parts" => Pane::Parts,
        "pane.history" => Pane::History,
        "pane.checks" => Pane::Checks,
        _ => return Option::None,
    })
}
/// Ask where to save. The name is made safe for any file system.
pub fn pick_save(name: &str, ext: &str, kind: &str) -> Option<std::path::PathBuf> {
    let safe: String = name.chars().map(|c| if "/\\:*?\"<>|".contains(c) { '-' } else { c }).collect();
    let p = rfd::FileDialog::new().set_file_name(format!("{safe}.{ext}")).add_filter(kind, &[ext]).save_file()?;
    Some(if p.extension().is_some() { p } else { p.with_extension(ext) })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ids_and_keys_are_sound() {
        let mut ids = std::collections::HashSet::new();
        let mut keys: HashMap<String, &str> = HashMap::new();
        for c in LIST {
            assert!(ids.insert(c.id), "{} listed twice", c.id);
            for t in c.key.split(' ').filter(|t| !t.is_empty()) {
                let n = normal(t).unwrap_or_else(|| panic!("{}: {t} is not a key", c.id));
                if let Some(o) = keys.insert(n, c.id) {
                    panic!("{t} belongs to both {o} and {}", c.id);
                }
            }
        }
        for (tab, groups) in TABS {
            for (g, v) in *groups {
                v.iter().for_each(|i| assert!(get(i).is_some(), "{tab}/{g}: no command {i}"));
            }
        }
    }
    /// Read off the list of Sibelius shortcuts.
    #[test]
    fn keys_match_sibelius() {
        let m = keymap(&Prefs::default());
        for (k, id) in [
            ("N", "write.toggle"), ("Ctrl+3", "tup.3"), ("Ctrl+B", "bars.add"), ("Ctrl+Shift+B", "bars.insert"), ("I", "players.open"), ("Ctrl+Alt+Shift+I", "players.change"),
            ("Q", "pick.clef"), ("K", "bar.key"), ("T", "bar.time"), ("Z", "pick.symbol"), ("Ctrl+R", "type.rehearsal"), ("L", "pick.line"), ("S", "span.0"), ("H", "span.1"), ("Shift+H", "span.2"), ("J", "gtr.bend.2"),
            ("Enter", "edit.enter"), ("F2", "edit.text"), ("Ctrl+E", "type.expression"), ("Ctrl+T", "type.technique"), ("Ctrl+Alt+T", "type.tempo"), ("Ctrl+K", "type.chord"), ("Ctrl+L", "type.lyric.0"), ("Ctrl+Alt+L", "type.lyric.1"),
            ("Ctrl+Z", "edit.undo"), ("Ctrl+Y", "edit.redo"), ("Ctrl+Alt+Shift+V", "edit.cue"), ("R", "edit.repeat"), ("X", "stem.flip"), ("Ctrl+Shift+H", "note.hide"), ("Ctrl+Shift+N", "page.respace"), ("Ctrl+Shift+P", "page.reset"), ("Ctrl+Shift+E", "style.open"),
            ("Shift+PageUp", "pitch.semi.up"), ("Shift+T", "pitch.transpose"), ("Alt+Shift+0", "head.0"), ("Shift+V", "voice.swap"), ("Alt+1", "voice.0"), ("Alt+4", "voice.3"),
            ("Space", "play.toggle"), ("Ctrl+Space", "play.replay"), ("P", "play.from"), ("Ctrl+A", "edit.all"), ("Escape", "edit.escape"), ("Ctrl+.", "edit.escape"), ("Alt+Shift+A", "extend.system"),
            ("Ctrl+Alt+G", "go.tobar"), ("Ctrl+Shift+G", "go.topage"), ("Ctrl+Left", "go.bar.left"), ("Ctrl+D", "page.setup"), ("Ctrl+Enter", "page.page"), ("Ctrl+Shift+L", "page.lock"), ("Ctrl+Shift+U", "page.unlock"),
            ("Alt+Shift+M", "page.makesystem"), ("Ctrl+Alt+Shift+M", "page.makepage"), ("Ctrl+Shift+M", "page.multirest"), ("Ctrl+Alt+Shift+H", "page.empty"), ("Ctrl+Alt+Shift+S", "page.showempty"),
            ("Ctrl+Shift+R", "align.row"), ("Ctrl+Shift+C", "align.column"), ("Alt+Shift+Right", "page.wider"), ("Alt+Shift+Left", "page.narrower"),
            ("Ctrl+Alt+K", "pane.keypad"), ("Ctrl+Shift+I", "pane.inspector"), ("M", "pane.mixer"), ("Ctrl+Alt+M", "pane.mixer"), ("Shift+P", "view.strip"), ("Ctrl+Shift+T", "players.concert"),
            ("W", "parts.switch"), ("Ctrl+Alt+/", "parts.switch"), ("Ctrl+Alt+.", "parts.next"), ("Ctrl+'", "parts.next"), ("Ctrl+Alt+,", "parts.prev"), ("Ctrl+Shift+'", "parts.prev"), ("Ctrl+,", "app.prefs"), ("F1", "app.help"), (",", "app.palette"), ("Alt+0", "app.palette"),
        ] {
            assert_eq!(m.get(k), Some(&id), "{k}");
        }
        // Whatever can be pressed can be stored and read back.
        for key in Key::ALL {
            let s = spell(Modifiers { ctrl: true, shift: true, ..Modifiers::NONE }, *key);
            assert_eq!(normal(&s), Some(s.clone()), "{key:?}");
        }
    }
    #[test]
    fn search_finds_by_other_words() {
        assert_eq!(search("crotchet")[0].id, "dur.2");
        assert_eq!(search("triplet")[0].id, "tup.3");
        assert!(search("pdf").iter().any(|c| c.id == "file.export"));
    }
    /// Every command, run on a real selection, must leave a score that adds up.
    /// In four parts, so that they run side by side.
    #[test]
    fn every_command_keeps_the_score_whole_0() {
        keeps_the_score_whole(0);
    }
    #[test]
    fn every_command_keeps_the_score_whole_1() {
        keeps_the_score_whole(1);
    }
    #[test]
    fn every_command_keeps_the_score_whole_2() {
        keeps_the_score_whole(2);
    }
    #[test]
    fn every_command_keeps_the_score_whole_3() {
        keeps_the_score_whole(3);
    }
    fn keeps_the_score_whole(part: usize) {
        for c in LIST.iter().skip(part).step_by(4) {
            // These open a system window.
            if matches!(c.id, "file.open" | "file.save" | "file.saveas" | "parts.extract") {
                continue;
            }
            for how in 0..5 {
                let mut a = App::new(Prefs::default(), true);
                a.open_score(crate::sample::sample(), Option::None, true);
                a.clip = Some(a.s().copy(0, 1, (2, 0), (3, 0)));
                match how {
                    0 => a.select(Sel::Range(Range { s0: 0, s1: 2, a: (8, 0), b: (10, 4 * Q) })),
                    1 => {
                        let e = a.events(0, 5, 0)[1].1.clone();
                        let el = a.elem_at(0, 5, 0, &e);
                        a.select(Sel::Items(vec![el]));
                    }
                    2 => {
                        a.select(Sel::Range(Range { s0: 1, s1: 1, a: (4, 0), b: (4, 4 * Q) }));
                        a.start_input();
                    }
                    3 => {
                        // A number on the guitar's tablature.
                        let tab = a.s().staves.iter().position(|x| x.kind == StaffKind::Tab).unwrap();
                        let e = a.events(tab, 0, 0).into_iter().find(|e| !e.1.is_rest()).unwrap().1;
                        a.select(Sel::Items(vec![Elem::Note { staff: tab, bar: 0, voice: 0, ev: e.id, n: 0 }]));
                    }
                    _ => {}
                }
                a.run(c.id);
                if a.score.is_some() {
                    crate::edit::check_sums(a.s()).unwrap_or_else(|e| panic!("{} ({how}): {e}", c.id));
                    a.ensure_layout();
                    while !a.undo.is_empty() {
                        a.undo();
                    }
                }
            }
        }
    }
}
