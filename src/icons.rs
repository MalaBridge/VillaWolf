//! The icons: SVG files built into the program. Each is drawn from its outline at exactly the
//! size it takes on the screen, so nothing is ever scaled as a picture.

use eframe::egui::{Color32, ColorImage};
use crate::look::Icon;
use resvg::{tiny_skia, usvg};

/// Music symbols by SMuFL code: MusicGlyphs, and Bravura for the ones it leaves out.
const MUSIC: &[(char, &str)] = &[
    ('\u{E030}', include_str!("../assets/icons/musicglyphs/barlineSingle.svg")),
    ('\u{E031}', include_str!("../assets/icons/musicglyphs/barlineDouble.svg")),
    ('\u{E032}', include_str!("../assets/icons/musicglyphs/barlineFinal.svg")),
    ('\u{E036}', include_str!("../assets/icons/musicglyphs/barlineDashed.svg")),
    ('\u{E038}', include_str!("../assets/icons/bravura/barlineShort.svg")),
    ('\u{E039}', include_str!("../assets/icons/bravura/barlineTick.svg")),
    ('\u{E040}', include_str!("../assets/icons/musicglyphs/repeatLeft.svg")),
    ('\u{E041}', include_str!("../assets/icons/musicglyphs/repeatRight.svg")),
    ('\u{E047}', include_str!("../assets/icons/musicglyphs/segno.svg")),
    ('\u{E048}', include_str!("../assets/icons/musicglyphs/coda.svg")),
    ('\u{E050}', include_str!("../assets/icons/musicglyphs/gClef.svg")),
    ('\u{E052}', include_str!("../assets/icons/musicglyphs/gClef8vb.svg")),
    ('\u{E053}', include_str!("../assets/icons/musicglyphs/gClef8va.svg")),
    ('\u{E05C}', include_str!("../assets/icons/musicglyphs/cClef.svg")),
    ('\u{E062}', include_str!("../assets/icons/musicglyphs/fClef.svg")),
    ('\u{E064}', include_str!("../assets/icons/musicglyphs/fClef8vb.svg")),
    ('\u{E069}', include_str!("../assets/icons/musicglyphs/unpitchedPercussionClef1.svg")),
    ('\u{E0A2}', include_str!("../assets/icons/musicglyphs/noteheadWhole.svg")),
    ('\u{E0A4}', include_str!("../assets/icons/musicglyphs/noteheadBlack.svg")),
    ('\u{E0A9}', include_str!("../assets/icons/musicglyphs/noteheadXBlack.svg")),
    ('\u{E0B3}', include_str!("../assets/icons/musicglyphs/noteheadCircleX.svg")),
    ('\u{E0BE}', include_str!("../assets/icons/bravura/noteheadTriangleUpBlack.svg")),
    ('\u{E0C7}', include_str!("../assets/icons/bravura/noteheadTriangleDownBlack.svg")),
    ('\u{E0B9}', include_str!("../assets/icons/bravura/noteheadSquareBlack.svg")),
    ('\u{E0AF}', include_str!("../assets/icons/bravura/noteheadPlusBlack.svg")),
    ('\u{E0CB}', include_str!("../assets/icons/bravura/noteheadMoonBlack.svg")),
    ('\u{E0E4}', include_str!("../assets/icons/bravura/noteheadCircledBlack.svg")),
    ('\u{E0F0}', include_str!("../assets/icons/bravura/noteheadLargeArrowUpBlack.svg")),
    ('\u{E0F4}', include_str!("../assets/icons/bravura/noteheadLargeArrowDownBlack.svg")),
    ('\u{E0CE}', include_str!("../assets/icons/bravura/noteheadParenthesis.svg")),
    ('\u{E0DB}', include_str!("../assets/icons/bravura/noteheadDiamondBlack.svg")),
    ('\u{E101}', include_str!("../assets/icons/musicglyphs/noteheadSlashHorizontalEnds.svg")),
    ('\u{E1D0}', include_str!("../assets/icons/musicglyphs/noteDoubleWhole.svg")),
    ('\u{E1D2}', include_str!("../assets/icons/musicglyphs/noteWhole.svg")),
    ('\u{E1D3}', include_str!("../assets/icons/musicglyphs/noteHalfUp.svg")),
    ('\u{E1D5}', include_str!("../assets/icons/musicglyphs/noteQuarterUp.svg")),
    ('\u{E1D7}', include_str!("../assets/icons/musicglyphs/note8thUp.svg")),
    ('\u{E1D9}', include_str!("../assets/icons/musicglyphs/note16thUp.svg")),
    ('\u{E1DB}', include_str!("../assets/icons/musicglyphs/note32ndUp.svg")),
    ('\u{E1DD}', include_str!("../assets/icons/musicglyphs/note64thUp.svg")),
    ('\u{E1DF}', include_str!("../assets/icons/bravura/note128thUp.svg")),
    ('\u{E1E1}', include_str!("../assets/icons/bravura/note256thUp.svg")),
    ('\u{E1E3}', include_str!("../assets/icons/bravura/note512thUp.svg")),
    ('\u{E1E7}', include_str!("../assets/icons/musicglyphs/augmentationDot.svg")),
    ('\u{E220}', include_str!("../assets/icons/bravura/tremolo1.svg")),
    ('\u{E221}', include_str!("../assets/icons/bravura/tremolo2.svg")),
    ('\u{E222}', include_str!("../assets/icons/bravura/tremolo3.svg")),
    ('\u{E223}', include_str!("../assets/icons/bravura/tremolo4.svg")),
    ('\u{E224}', include_str!("../assets/icons/bravura/tremolo5.svg")),
    ('\u{E22A}', include_str!("../assets/icons/bravura/buzzRoll.svg")),
    ('\u{E260}', include_str!("../assets/icons/musicglyphs/accidentalFlat.svg")),
    ('\u{E261}', include_str!("../assets/icons/musicglyphs/accidentalNatural.svg")),
    ('\u{E262}', include_str!("../assets/icons/musicglyphs/accidentalSharp.svg")),
    ('\u{E263}', include_str!("../assets/icons/musicglyphs/accidentalDoubleSharp.svg")),
    ('\u{E264}', include_str!("../assets/icons/musicglyphs/accidentalDoubleFlat.svg")),
    ('\u{E280}', include_str!("../assets/icons/bravura/accidentalQuarterToneFlatStein.svg")),
    ('\u{E281}', include_str!("../assets/icons/bravura/accidentalThreeQuarterTonesFlatZimmermann.svg")),
    ('\u{E282}', include_str!("../assets/icons/bravura/accidentalQuarterToneSharpStein.svg")),
    ('\u{E283}', include_str!("../assets/icons/bravura/accidentalThreeQuarterTonesSharpStein.svg")),
    ('\u{E4A0}', include_str!("../assets/icons/musicglyphs/articAccentAbove.svg")),
    ('\u{E4A2}', include_str!("../assets/icons/musicglyphs/articStaccatoAbove.svg")),
    ('\u{E4A4}', include_str!("../assets/icons/musicglyphs/articTenutoAbove.svg")),
    ('\u{E4A8}', include_str!("../assets/icons/bravura/articStaccatissimoWedgeAbove.svg")),
    ('\u{E4AC}', include_str!("../assets/icons/musicglyphs/articMarcatoAbove.svg")),
    ('\u{E4C0}', include_str!("../assets/icons/musicglyphs/fermataAbove.svg")),
    ('\u{E4CE}', include_str!("../assets/icons/musicglyphs/breathMarkComma.svg")),
    ('\u{E4D1}', include_str!("../assets/icons/musicglyphs/caesura.svg")),
    ('\u{E4E3}', include_str!("../assets/icons/musicglyphs/restWhole.svg")),
    ('\u{E4E5}', include_str!("../assets/icons/musicglyphs/restQuarter.svg")),
    ('\u{E4F4}', include_str!("../assets/icons/bravura/restWholeLegerLine.svg")),
    ('\u{E500}', include_str!("../assets/icons/musicglyphs/repeat1Bar.svg")),
    ('\u{E501}', include_str!("../assets/icons/musicglyphs/repeat2Bars.svg")),
    ('\u{E502}', include_str!("../assets/icons/bravura/repeat4Bars.svg")),
    ('\u{E504}', include_str!("../assets/icons/bravura/repeatBarSlash.svg")),
    ('\u{E520}', include_str!("../assets/icons/musicglyphs/dynamicPiano.svg")),
    ('\u{E522}', include_str!("../assets/icons/musicglyphs/dynamicForte.svg")),
    ('\u{E52A}', include_str!("../assets/icons/musicglyphs/dynamicPPP.svg")),
    ('\u{E52B}', include_str!("../assets/icons/musicglyphs/dynamicPP.svg")),
    ('\u{E52C}', include_str!("../assets/icons/musicglyphs/dynamicMP.svg")),
    ('\u{E52D}', include_str!("../assets/icons/musicglyphs/dynamicMF.svg")),
    ('\u{E52F}', include_str!("../assets/icons/musicglyphs/dynamicFF.svg")),
    ('\u{E530}', include_str!("../assets/icons/musicglyphs/dynamicFFF.svg")),
    ('\u{E534}', include_str!("../assets/icons/musicglyphs/dynamicFortePiano.svg")),
    ('\u{E539}', include_str!("../assets/icons/musicglyphs/dynamicSforzato.svg")),
    ('\u{E53E}', include_str!("../assets/icons/musicglyphs/dynamicCrescendoHairpin.svg")),
    ('\u{E53F}', include_str!("../assets/icons/musicglyphs/dynamicDiminuendoHairpin.svg")),
    ('\u{E560}', include_str!("../assets/icons/musicglyphs/graceNoteAcciaccaturaStemUp.svg")),
    ('\u{E562}', include_str!("../assets/icons/musicglyphs/graceNoteAppoggiaturaStemUp.svg")),
    ('\u{E566}', include_str!("../assets/icons/musicglyphs/ornamentTrill.svg")),
    ('\u{E567}', include_str!("../assets/icons/musicglyphs/ornamentTurn.svg")),
    ('\u{E568}', include_str!("../assets/icons/musicglyphs/ornamentTurnInverted.svg")),
    ('\u{E56C}', include_str!("../assets/icons/musicglyphs/ornamentShortTrill.svg")),
    ('\u{E56D}', include_str!("../assets/icons/musicglyphs/ornamentMordent.svg")),
    ('\u{E610}', include_str!("../assets/icons/musicglyphs/stringsDownBow.svg")),
    ('\u{E612}', include_str!("../assets/icons/musicglyphs/stringsUpBow.svg")),
    ('\u{E614}', include_str!("../assets/icons/musicglyphs/stringsHarmonic.svg")),
    ('\u{E631}', include_str!("../assets/icons/bravura/pluckedSnapPizzicatoAbove.svg")),
    ('\u{E633}', include_str!("../assets/icons/bravura/pluckedLeftHandPizzicato.svg")),
    ('\u{E634}', include_str!("../assets/icons/bravura/arpeggiatoUp.svg")),
    ('\u{E635}', include_str!("../assets/icons/bravura/arpeggiatoDown.svg")),
    ('\u{E63C}', include_str!("../assets/icons/bravura/arpeggiato.svg")),
    ('\u{E650}', include_str!("../assets/icons/musicglyphs/keyboardPedalPed.svg")),
    ('\u{EA5B}', include_str!("../assets/icons/bravura/figbass65.svg")),
    ('\u{E856}', include_str!("../assets/icons/musicglyphs/fretboard6String.svg")),
    ('\u{E937}', include_str!("../assets/icons/bravura/mensuralNoteheadLongaWhite.svg")),
    ('♫', include_str!("../assets/icons/musicglyphs/beamed8thPair.svg")),
];
/// Everything else: Lucide, and VillaWolf's own in the same style.
const LINE: &[(&str, &str)] = &[
    ("again", include_str!("../assets/icons/lucide/copy-plus.svg")),
    ("backup", include_str!("../assets/icons/lucide/archive-restore.svg")),
    ("bar-add", include_str!("../assets/icons/lucide/columns-2-plus-right.svg")),
    ("bar-del", include_str!("../assets/icons/villawolf/bar-del.svg")),
    ("bar-insert", include_str!("../assets/icons/lucide/columns-2-plus-left.svg")),
    ("bars", include_str!("../assets/icons/lucide/columns-4.svg")),
    ("beam-end", include_str!("../assets/icons/villawolf/beam-end.svg")),
    ("beam-mid", include_str!("../assets/icons/villawolf/beam-mid.svg")),
    ("beam-rest", include_str!("../assets/icons/villawolf/beam-rest.svg")),
    ("beam-start", include_str!("../assets/icons/villawolf/beam-start.svg")),
    ("beam-sub", include_str!("../assets/icons/villawolf/beam-sub.svg")),
    ("boxed", include_str!("../assets/icons/lucide/square-text.svg")),
    ("break", include_str!("../assets/icons/lucide/wrap-text.svg")),
    ("cancel", include_str!("../assets/icons/lucide/ban.svg")),
    ("capsule", include_str!("../assets/icons/villawolf/capsule.svg")),
    ("change", include_str!("../assets/icons/lucide/replace.svg")),
    ("check", include_str!("../assets/icons/lucide/check.svg")),
    ("checks", include_str!("../assets/icons/lucide/list-checks.svg")),
    ("chord-tool", include_str!("../assets/icons/villawolf/chord-tool.svg")),
    ("clear", include_str!("../assets/icons/lucide/trash-2.svg")),
    ("close", include_str!("../assets/icons/lucide/x.svg")),
    ("copy", include_str!("../assets/icons/lucide/copy.svg")),
    ("cue", include_str!("../assets/icons/villawolf/cue.svg")),
    ("cut", include_str!("../assets/icons/lucide/scissors.svg")),
    ("dock", include_str!("../assets/icons/lucide/panel-right.svg")),
    ("doit", include_str!("../assets/icons/villawolf/doit.svg")),
    ("dots-2", include_str!("../assets/icons/villawolf/dots-2.svg")),
    ("dots-3", include_str!("../assets/icons/villawolf/dots-3.svg")),
    ("down", include_str!("../assets/icons/lucide/arrow-down.svg")),
    ("explode", include_str!("../assets/icons/lucide/split.svg")),
    ("export", include_str!("../assets/icons/lucide/upload.svg")),
    ("extract", include_str!("../assets/icons/lucide/file-output.svg")),
    ("fall", include_str!("../assets/icons/villawolf/fall.svg")),
    ("feather-in", include_str!("../assets/icons/villawolf/feather-in.svg")),
    ("feather-out", include_str!("../assets/icons/villawolf/feather-out.svg")),
    ("filter", include_str!("../assets/icons/lucide/funnel.svg")),
    ("filter-off", include_str!("../assets/icons/lucide/funnel-x.svg")),
    ("fit", include_str!("../assets/icons/lucide/maximize.svg")),
    ("flip", include_str!("../assets/icons/lucide/arrow-down-up.svg")),
    ("float", include_str!("../assets/icons/lucide/picture-in-picture-2.svg")),
    ("font", include_str!("../assets/icons/lucide/a-large-small.svg")),
    ("gear", include_str!("../assets/icons/lucide/settings.svg")),
    ("guitar", include_str!("../assets/icons/villawolf/guitar.svg")),
    ("bend-rel", include_str!("../assets/icons/villawolf/bend-rel.svg")),
    ("bend-pre", include_str!("../assets/icons/villawolf/bend-pre.svg")),
    ("bend-prerel", include_str!("../assets/icons/villawolf/bend-prerel.svg")),
    ("curve", include_str!("../assets/icons/villawolf/curve.svg")),
    ("slide-leg", include_str!("../assets/icons/villawolf/slide-leg.svg")),
    ("string-number", include_str!("../assets/icons/villawolf/string-number.svg")),
    ("guide-finger", include_str!("../assets/icons/villawolf/guide-finger.svg")),
    ("slide-finger", include_str!("../assets/icons/villawolf/slide-finger.svg")),
    ("slide-in", include_str!("../assets/icons/villawolf/slide-in.svg")),
    ("slide-out", include_str!("../assets/icons/villawolf/slide-out.svg")),
    ("chord-repeat", include_str!("../assets/icons/villawolf/chord-repeat.svg")),
    ("hold-line", include_str!("../assets/icons/villawolf/hold-line.svg")),
    ("wave-line", include_str!("../assets/icons/villawolf/wave-line.svg")),
    ("press-more", include_str!("../assets/icons/villawolf/press-more.svg")),
    ("press-less", include_str!("../assets/icons/villawolf/press-less.svg")),
    ("band", include_str!("../assets/icons/villawolf/band.svg")),
    ("change-line", include_str!("../assets/icons/villawolf/change-line.svg")),
    ("fingers", include_str!("../assets/icons/villawolf/fingers.svg")),
    ("cluster", include_str!("../assets/icons/villawolf/cluster.svg")),
    ("cluster-white", include_str!("../assets/icons/villawolf/cluster-white.svg")),
    ("cluster-black", include_str!("../assets/icons/villawolf/cluster-black.svg")),
    ("niente-in", include_str!("../assets/icons/villawolf/niente-in.svg")),
    ("niente-out", include_str!("../assets/icons/villawolf/niente-out.svg")),
    ("gliss-wavy", include_str!("../assets/icons/villawolf/gliss-wavy.svg")),
    ("brush-up", include_str!("../assets/icons/villawolf/brush-up.svg")),
    ("brush-down", include_str!("../assets/icons/villawolf/brush-down.svg")),
    ("bar-dip", include_str!("../assets/icons/villawolf/bar-dip.svg")),
    ("bar-dive", include_str!("../assets/icons/villawolf/bar-dive.svg")),
    ("bar-up", include_str!("../assets/icons/villawolf/bar-up.svg")),
    ("ring", include_str!("../assets/icons/villawolf/ring.svg")),
    ("vib", include_str!("../assets/icons/villawolf/vib.svg")),
    ("vib-wide", include_str!("../assets/icons/villawolf/vib-wide.svg")),
    ("fade-in", include_str!("../assets/icons/villawolf/fade-in.svg")),
    ("fade-out", include_str!("../assets/icons/villawolf/fade-out.svg")),
    ("swell", include_str!("../assets/icons/villawolf/swell.svg")),
    ("damp-all", include_str!("../assets/icons/villawolf/damp-all.svg")),
    ("neck", include_str!("../assets/icons/villawolf/neck.svg")),
    ("practice", include_str!("../assets/icons/villawolf/practice.svg")),
    ("tuning", include_str!("../assets/icons/villawolf/tuning.svg")),
    ("groups", include_str!("../assets/icons/villawolf/groups.svg")),
    ("copy-layout", include_str!("../assets/icons/villawolf/copy-layout.svg")),
    ("organise", include_str!("../assets/icons/villawolf/organise.svg")),
    ("hear", include_str!("../assets/icons/lucide/volume-2.svg")),
    ("help", include_str!("../assets/icons/lucide/circle-question-mark.svg")),
    ("hide", include_str!("../assets/icons/lucide/eye-off.svg")),
    ("history", include_str!("../assets/icons/lucide/history.svg")),
    ("inspector", include_str!("../assets/icons/lucide/settings-2.svg")),
    ("into-page", include_str!("../assets/icons/villawolf/into-page.svg")),
    ("into-system", include_str!("../assets/icons/villawolf/into-system.svg")),
    ("invert", include_str!("../assets/icons/lucide/flip-vertical-2.svg")),
    ("keypad", include_str!("../assets/icons/lucide/grid-3x3.svg")),
    ("keys", include_str!("../assets/icons/lucide/keyboard-music.svg")),
    ("kicks", include_str!("../assets/icons/villawolf/kicks.svg")),
    ("landscape", include_str!("../assets/icons/lucide/rotate-cw-square.svg")),
    ("light", include_str!("../assets/icons/lucide/sun-moon.svg")),
    ("line", include_str!("../assets/icons/lucide/slash.svg")),
    ("align-column", include_str!("../assets/icons/villawolf/align-column.svg")),
    ("align-row", include_str!("../assets/icons/villawolf/align-row.svg")),
    ("link", include_str!("../assets/icons/villawolf/link.svg")),
    ("unlink", include_str!("../assets/icons/villawolf/unlink.svg")),
    ("lock", include_str!("../assets/icons/lucide/lock.svg")),
    ("loop", include_str!("../assets/icons/lucide/repeat.svg")),
    ("lyric", include_str!("../assets/icons/lucide/mic-vocal.svg")),
    ("magnet", include_str!("../assets/icons/lucide/magnet.svg")),
    ("margins", include_str!("../assets/icons/lucide/file-cog.svg")),
    ("metro", include_str!("../assets/icons/lucide/metronome.svg")),
    ("drum", include_str!("../assets/icons/villawolf/drum.svg")),
    ("micro", include_str!("../assets/icons/villawolf/micro.svg")),
    ("mixer", include_str!("../assets/icons/lucide/sliders-vertical.svg")),
    ("new", include_str!("../assets/icons/lucide/file-plus.svg")),
    ("next-part", include_str!("../assets/icons/lucide/step-forward.svg")),
    ("next-voice", include_str!("../assets/icons/lucide/arrow-right-left.svg")),
    ("octave-down", include_str!("../assets/icons/lucide/chevrons-down.svg")),
    ("octave-up", include_str!("../assets/icons/lucide/chevrons-up.svg")),
    ("open", include_str!("../assets/icons/lucide/folder-open.svg")),
    ("ossia", include_str!("../assets/icons/lucide/rows-2-plus-top.svg")),
    ("page", include_str!("../assets/icons/lucide/file-music.svg")),
    ("page-break", include_str!("../assets/icons/lucide/separator-horizontal.svg")),
    ("page-first", include_str!("../assets/icons/lucide/chevrons-left.svg")),
    ("page-next", include_str!("../assets/icons/lucide/chevron-right.svg")),
    ("pages", include_str!("../assets/icons/lucide/file-text.svg")),
    ("palette", include_str!("../assets/icons/lucide/palette.svg")),
    ("panels", include_str!("../assets/icons/lucide/panel-top-close.svg")),
    ("paper", include_str!("../assets/icons/lucide/contrast.svg")),
    ("paren-acc", include_str!("../assets/icons/villawolf/paren-acc.svg")),
    ("part", include_str!("../assets/icons/lucide/files.svg")),
    ("paste", include_str!("../assets/icons/lucide/clipboard-paste.svg")),
    ("pitch-tool", include_str!("../assets/icons/villawolf/pitch-tool.svg")),
    ("play", include_str!("../assets/icons/lucide/play.svg")),
    ("players", include_str!("../assets/icons/lucide/users.svg")),
    ("plop", include_str!("../assets/icons/villawolf/plop.svg")),
    ("polychord", include_str!("../assets/icons/villawolf/polychord.svg")),
    ("redo", include_str!("../assets/icons/lucide/redo-2.svg")),
    ("reduce", include_str!("../assets/icons/lucide/merge.svg")),
    ("rehearsal", include_str!("../assets/icons/lucide/square-letter-a.svg")),
    ("reset", include_str!("../assets/icons/lucide/rotate-ccw.svg")),
    ("respell", include_str!("../assets/icons/lucide/arrow-left-right.svg")),
    ("retro", include_str!("../assets/icons/lucide/flip-horizontal-2.svg")),
    ("save", include_str!("../assets/icons/lucide/save.svg")),
    ("save-as", include_str!("../assets/icons/lucide/save-pen.svg")),
    ("scoop", include_str!("../assets/icons/villawolf/scoop.svg")),
    ("search", include_str!("../assets/icons/lucide/search.svg")),
    ("select", include_str!("../assets/icons/lucide/square-dashed.svg")),
    ("semi-down", include_str!("../assets/icons/lucide/chevron-down.svg")),
    ("semi-up", include_str!("../assets/icons/lucide/chevron-up.svg")),
    ("slashes", include_str!("../assets/icons/villawolf/slashes.svg")),
    ("stack", include_str!("../assets/icons/lucide/gallery-vertical.svg")),
    ("staff-down", include_str!("../assets/icons/lucide/fold-vertical.svg")),
    ("staff-up", include_str!("../assets/icons/lucide/unfold-vertical.svg")),
    ("start", include_str!("../assets/icons/lucide/skip-back.svg")),
    ("status", include_str!("../assets/icons/lucide/circle-check.svg")),
    ("stop", include_str!("../assets/icons/lucide/square.svg")),
    ("stop-time", include_str!("../assets/icons/villawolf/stop-time.svg")),
    ("strip", include_str!("../assets/icons/lucide/gallery-horizontal.svg")),
    ("technique", include_str!("../assets/icons/lucide/letter-text.svg")),
    ("text", include_str!("../assets/icons/lucide/type.svg")),
    ("tie", include_str!("../assets/icons/villawolf/tie.svg")),
    ("tighter", include_str!("../assets/icons/lucide/fold-horizontal.svg")),
    ("titles", include_str!("../assets/icons/lucide/heading.svg")),
    ("tour", include_str!("../assets/icons/lucide/graduation-cap.svg")),
    ("transpose", include_str!("../assets/icons/lucide/move-vertical.svg")),
    ("trem-two", include_str!("../assets/icons/villawolf/trem-two.svg")),
    ("undo", include_str!("../assets/icons/lucide/undo-2.svg")),
    ("unlock", include_str!("../assets/icons/lucide/lock-open.svg")),
    ("up", include_str!("../assets/icons/lucide/arrow-up.svg")),
    ("wider", include_str!("../assets/icons/lucide/unfold-horizontal.svg")),
    ("width", include_str!("../assets/icons/lucide/move-horizontal.svg")),
    ("write", include_str!("../assets/icons/lucide/pencil.svg")),
    ("zoom-in", include_str!("../assets/icons/lucide/zoom-in.svg")),
    ("zoom-out", include_str!("../assets/icons/lucide/zoom-out.svg")),
];

fn find(name: Icon) -> Option<&'static str> {
    match name {
        Icon::Music(c) => MUSIC.iter().find(|i| i.0 == c).map(|i| i.1),
        Icon::Line(n) => LINE.iter().find(|i| i.0 == n).map(|i| i.1),
        _ => None,
    }
}
/// How thick the lines of an icon `side` points large are, in points: the same weight all over.
fn weight(side: f32) -> f32 {
    (side / 12.0).clamp(1.5, 2.0)
}
/// An icon in white on nothing, `px` pixels square, for a place `side` points large.
pub fn pixels(icon: Icon, px: u32, side: f32) -> Option<ColorImage> {
    let src = find(icon)?;
    let k = px as f32;
    let per_point = k / side;
    let mut pm = tiny_skia::Pixmap::new(px, px)?;
    if let Icon::Music(c) = icon {
        let size = usvg::Tree::from_str(src, &usvg::Options::default()).ok()?.size();
        let (w, h) = (size.width(), size.height());
        // All symbols share one scale, so a whole note's head is as large as a quarter's.
        // Tall ones shrink to fit, tiny ones grow. The files have 10 units to a staff space.
        let room = k - 1.5 * per_point;
        let base = k * 0.0235;
        let grown = |least: f32, most: f32| (k * least / w.max(h)).min(base * most);
        let small = if matches!(c, '\u{E4A0}'..='\u{E4BF}') { 0.6 } else { 0.5 };
        let z = base.max(grown(small, 2.2)).max(grown(0.74, 1.35)).min(room / w.max(h));
        // Stems and other hairlines are thickened towards the weight of the line icons.
        let extra = 0.035 * side.min(24.0) * per_point / z * 25.0;
        let src = src.replace("fill=\"currentColor\"", &format!("fill=\"currentColor\" stroke=\"currentColor\" stroke-linejoin=\"round\" stroke-width=\"{extra}\""));
        // Room for that outline around the symbol.
        let tree = usvg::Tree::from_str(&grow(&src, extra)?, &usvg::Options::default()).ok()?;
        let s = tree.size();
        let t = tiny_skia::Transform::from_scale(z, z).post_translate((k - s.width() * z) / 2.0, (k - s.height() * z) / 2.0);
        resvg::render(&tree, t, &mut pm.as_mut());
    } else {
        let src = src.replace("stroke-width=\"2\"", &format!("stroke-width=\"{}\"", weight(side) * 24.0 / side));
        let tree = usvg::Tree::from_str(&src, &usvg::Options::default()).ok()?;
        resvg::render(&tree, tiny_skia::Transform::from_scale(k / 24.0, k / 24.0), &mut pm.as_mut());
    }
    // currentColor: only the coverage counts, the theme's colour is put in when painting.
    let px8 = pm.data().chunks_exact(4).map(|p| Color32::from_rgba_premultiplied(p[3], p[3], p[3], p[3])).collect();
    Some(ColorImage { size: [px as usize; 2], pixels: px8 })
}
/// The same symbol file with `by` more units of room all round.
fn grow(src: &str, by: f32) -> Option<String> {
    let at = src.find("viewBox=\"")? + 9;
    let end = at + src[at..].find('"')?;
    let b: Vec<f32> = src[at..end].split_whitespace().filter_map(|n| n.parse().ok()).collect();
    let [x, y, w, h] = b[..] else { return None };
    let (w, h) = (w + by, h + by);
    let path = &src[src.find('>')? + 1..];
    let head = &src[src.find(" fill=")?..src.find('>')?];
    Some(format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{} {} {w} {h}\" width=\"{}\" height=\"{}\"{head}>{path}", x - by / 2.0, y - by / 2.0, w / 25.0, h / 25.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Every icon a command or keypad button names exists, and draws at every screen scale.
    #[test]
    fn every_icon_draws() {
        let pads = crate::keypad::PAGES.iter().chain(crate::fretpad::PAGES.iter()).flat_map(|p| p.cells.iter().filter_map(|c| if let crate::keypad::Cell::Soon(_, i) = c { Some(*i) } else { None }).chain([p.icon]));
        let used = crate::commands::all().iter().map(|c| c.icon).chain(pads).chain(LINE.iter().map(|i| Icon::Line(i.0))).chain(MUSIC.iter().map(|i| Icon::Music(i.0)));
        for i in used.filter(|i| !matches!(i, Icon::None | Icon::Word(_))) {
            for (px, side) in [(14, 14.0), (20, 20.0), (25, 20.0), (30, 20.0), (40, 20.0), (44, 44.0)] {
                let im = pixels(i, px, side).unwrap_or_else(|| panic!("no icon {i:?}"));
                assert!(im.pixels.iter().any(|p| p.a() > 130), "{i:?} is faint at {px}");
                // Nothing is cut off at the edge.
                let n = px as usize;
                let edge = (0..n).flat_map(|a| [a, a * n, a * n + n - 1, (n - 1) * n + a]).filter(|a| im.pixels[*a].a() > 200).count();
                assert!(edge <= 2, "{i:?} touches the edge at {px}: {edge}");
            }
        }
    }
}
