//! The words in the help window and the list of what works.

pub const ARTICLES: &[(&str, &str)] = &[
    (
        "First steps",
        "Choose New, pick a starting point and press Create score. The red caret shows where the next note goes.\nPress 4 on the number pad for a quarter note, then type C D E F. That's all it takes: the number pad sets the note value, letters write the notes, 0 writes a rest.\nPress Escape to stop writing. The arrow keys then walk through the music, and up and down change the pitch.\nPress Space to hear it. Save with Ctrl+S.",
    ),
    (
        "Writing notes",
        "Press N to start or stop. The caret appears at the selected note or bar.\nOn the number pad 6 is a whole note, 5 a half, 4 a quarter, 3 an eighth, 2 a 16th and 1 a 32nd. The full stop adds a dot to the next note only.\nThe digits above the letters add an interval to the note you just wrote, or to the selected ones: 3 adds a third above, 8 an octave. With Shift the new note goes below.\nLetters pick the nearest octave to the last note. Ctrl+Up and Ctrl+Down move the note you just wrote by an octave.\n[ writes a flat, ] a sharp and \\ a natural on the next note. Enter on the number pad, or Alt+T, ties the last note to the next: press it, then type the same letter.\nBackspace takes back the last note. R repeats what is selected. Enter gives the last note its other name, such as G flat for F sharp.\nCtrl with the left or right arrow stops writing at once and selects, and so does Shift with any arrow.\nWith the mouse: click on the staff to write, click above or below a note to build a chord. Hold Alt to replace instead.",
    ),
    (
        "The keypad",
        "The keypad is laid out like the number pad on your keyboard. Pressing a key there and clicking the button in the same place do the same, with Num Lock on or off.\nThe six pages are on F7 to F12: common notes, more notes, beams and tremolos, articulations, jazz articulations, accidentals. The plus key goes to the next page.\nWhile you write, a button sets what the next notes get. With notes selected, it changes them.\nHold the button with the two arrows and drag to correct a pitch: up and down by steps, left for flat, right for sharp. The one below it adds a third above; drag to choose another note.\nDrag the keypad by its title to lift it off the side and put it anywhere over the score; drag its lower right corner to make it larger or smaller. The button in its title docks it again. Alt+K hides it, Alt+Shift+K floats or docks it. The inspector does the same with Alt+I and Alt+Shift+I.\nDrag the edge between a side and the score to make that side wider or narrower.\nFaded buttons are in Sibelius but can't be written in VillaWolf yet.\nWithout a number pad, click the buttons, or give a note value its own shortcut in Preferences.",
    ),
    (
        "Figured bass",
        "Select a bass note and choose Figures on the Words tab. Type the numbers from top to bottom: 642 makes three lines, 65 makes two. Space goes to the next note or beat, Enter finishes.\nb is a flat, # a sharp and n a natural, before the number: b7, n6, or alone for the third: 7n. A backslash after a number draws the stroke that raises it: 6\\. A hyphen joins two numbers on one line: 4-3.\nWhere an accidental should follow its number, put / between the lines yourself: 6#/4.\nClick figures twice to change them, or drag them like any other mark. Figured bass isn't played yet.",
    ),
    (
        "Fonts",
        "Fonts, on the House and Words tabs, sets the font, size, bold and italic for each kind of text: title, composer, lyrics, tempo, chord symbols and the rest. All text at the top is the font for everything that has none of its own.\nTo change only some words, select them on the page and use Font and Size in the Inspector. Ctrl-click adds more words. Titles, instrument names, bar numbers and lines have one look each, so those change together.\nNine fonts come with VillaWolf and look the same on every computer. Below them are the fonts of this computer. If a score uses a font that another computer lacks, VillaWolf shows the closest one it has and says so.",
    ),
    (
        "Chords, voices and grace notes",
        "Hold Shift and type a letter to add a note on top of the last one.\nAlt+1 to Alt+4 choose the voice, V goes to the next one and Shift+V swaps voices 1 and 2. Voice 1 usually has stems up and voice 2 stems down when both are present.\nAlt+J turns on grace notes with a slash, Alt+Shift+J without. Move the caret onto the main note, then type the letters. Press Alt+J again to return to normal notes.",
    ),
    (
        "Tuplets",
        "While writing, choose the value of one note, then Ctrl+3 for a triplet. Three places open up and you simply type into them.\nWith a note selected, Ctrl+3 divides that note into three.\nCtrl+2, 5, 6 and 7 work the same way. “Other tuplet” takes any ratio.\nA tuplet inside another tuplet isn't possible yet.",
    ),
    (
        "Selecting and changing",
        "Click a note to select it, Ctrl+click to add more. Click an empty part of a bar to select the bar; click twice for the whole line and three times for the whole staff. With Ctrl held, every staff is included. Shift+click stretches the selection.\nShift with the arrow keys grows or shrinks a passage in time or over more staves.\nEverything in the ribbon and keypad works on the selection: note values, articulations, dynamics, slurs, transposition.\nSelected bars take everything inside them along: notes, marks, words and lines are copied, moved back and deleted with them. When the selection covers every staff (Ctrl+click), tempos, rehearsal marks, jumps, endings and bar lines belong to it too. Deleting leaves bar lines, clefs and signatures, because the music after them depends on them.\nWith a passage selected, either repeat bar line puts one at each end of it; press it again to take both away.",
    ),
    (
        "Moving things by hand",
        "Almost everything on the page can be dragged: marks, words, lines, articulations, accidentals, ties, fingerings, tuplet numbers, clefs, signatures, names, bar numbers and titles. The arrow keys move a selected mark in small steps.\nDrag a note up or down to change its pitch, or sideways to shift it. Drag the end of a stem or a beam to make it longer or shorter.\nDrag a bar line to give room to one bar and take it from the next. The last bar line of a system and the left edge of its staves move the ends of that system. Alt+Shift with the left and right arrows does the same in steps.\nDrag an empty part of a staff up or down to move it with everything below it. The top staff takes the whole system along. Several selected systems move together. Hold Shift on a selected staff to move only that one. Alt+Shift with the up and down arrows moves the staves of selected bars.\nSelect a slur, hairpin or another line and drag the small squares at its ends to make it longer or shorter. The one in the middle of a slur changes its curve.\nTo line things up, select them and choose “In a row” (Ctrl+Shift+R) or “In a column” (Ctrl+Shift+C). With bars selected, each kind of mark is lined up with its own kind.\n“Put moved objects back” (Ctrl+Shift+P) undoes all of this for the selection.",
    ),
    (
        "Words, lyrics and chords",
        "Select the first note and press Ctrl+L for lyrics. Space goes to the next note, a hyphen joins syllables, Enter finishes. Ctrl+Alt+L is verse 2.\nCtrl+K writes a chord symbol above; Space goes to the next beat and Backspace in an empty box to the one before. Type them as you would say them: Dm7, F#m7b5, C/E, Bb13. Type % (or press Same chord) for the sign that repeats the chord before.\nCtrl+E writes expression, Ctrl+T technique, Ctrl+Alt+T a tempo and Ctrl+R a rehearsal mark. The Words workspace has them all.\nClick any text twice, or select it and press Enter, to change it.\nA chord symbol never lands on text in a box: it stops beside the box, or goes over it when you drag it there.",
    ),
    (
        "Listening",
        "Space plays from the selection and stops again. P starts again from the selection, Ctrl+Space from the place where it last began. The view follows the music.\nWith bars selected on some staves only, just those instruments sound. Press Escape before Space to hear everyone. The mixer isn't changed by it.\nSet the speed in the status line, switch on the metronome with Alt+M, or loop the selection with Alt+L.\nThe mixer changes the sound, loudness and place of every player, also while playing. Edits are heard at once.\nChoose the sounds at the top of the mixer. MIDI sounds come from a small synthesizer that is light on any computer. Lobo Sounds is VillaWolf's own orchestra: it follows slurs, staccato, accents, swells, tremolo, pizz., spiccato, col legno, harmonics, sul pont. and sul tasto, mutes, flutter tongue and vibrato, and you can pick the room.\nFor an electric guitar or bass, write overdrive, dist. or crunch, and clean to end it. In a bar with a swing style, saxophones play the jazz way, and a double bass beside a drum kit is plucked until you write arco. The words jazz and classical decide it yourself. The Upright Bass is always plucked until arco.\nOver a drum staff, write brushes, and sticks to end it. With brushes, snare notes of a half note or longer, tied ones and rolls are swirls that go round once a beat; shorter ones are taps. The first time a score plays, its sounds take a moment to prepare.\nWith Lobo Sounds, strings play as sections in an orchestra and as single players in a small group. Write solo or tutti over a staff to decide yourself.\nWAV files are written with the sounds you chose; MIDI files stay the same.",
    ),
    (
        "Pages and layout",
        "VillaWolf spaces the music, breaks the lines and keeps marks from colliding on its own.\nTo steer it: Enter ends a line after the selected bar, Ctrl+Enter ends a page. “Lock” freezes the lines as they are now.\n“Groups of 4” puts four bars on every line: in the selected bars, or in the whole score when nothing is selected. Where four don't fit it takes two, and it never leaves one bar alone at the end.\n“Into system” makes one line of the selected bars, “Into page” one page.\n“Organise layout” tidies the selected bars, or the whole score when nothing is selected: comfortable lines, sections at the start of a line, more air between players and systems, dynamics in one row. Breaks you made and locked lines stay; Unlock first if you want those lines worked out again. It clears positions moved by hand there, and Undo brings them back. The page keeps itself tidy afterwards; Page set-up has the switch.\n“Copy page layout” gives other pages the same number of lines, bars on each line and distances between staves.\n“Wider” and “Tighter” change the room given to the selected bars.\nThe House workspace sets the style of the whole score: thickness of lines, spacing, fonts.\nShift+P switches to one endless line, handy for writing.\nThe bar under the pages moves quickly through them: drag it, click anywhere on it, or use the arrows at its ends for one page at a time.",
    ),
    (
        "Parts",
        "In the Players workspace choose Make parts. Each player gets their own pages with long rests joined.\nParts and score are the same music: change a note in either and both follow. Page set-up, breaks and staff size belong to each part alone.\nWhile you look at a part, “This part only” keeps what you change there out of the score. “Follow the score” gives those bars back to the score.\n“Copy part layout” gives other parts the paper, staff size, spacing and, if you like, the breaks of one part. “Copy page layout” works inside a part too.\n“Extract” saves a part as a separate score that no longer follows.",
    ),
    (
        "Players and instruments",
        "Press I for the list of players. You can add, rename, reorder and remove them at any time.\nTransposing instruments show their own key and notes; “Concert pitch” shows how they sound.\n“Change instrument” swaps the instrument from a certain bar on, for example from flute to piccolo.\nAn ossia is a small extra staff over the selected bars with an alternative version.\nTo write cue notes, copy a passage from another player and choose “Paste as cue notes”.",
    ),
    (
        "Guitar and tablature",
        "Guitars, electric bass and ukulele open with notation and tablature. Both staves show the same music, so write in either.\nNotation + tab, Tab only and Notation only are in the Players workspace, for each instrument on its own.\nOn the tablature staff, up and down choose the string, the digits above the letters write the fret, and the number pad sets the note value.\nWith a tablature note selected, type a digit to change its fret. Ctrl with up or down moves it to another string at the same pitch, and Respell shows every string it can be written on.\nA slide joins the note to the next one, which goes on the same string. Select a slide and pull its ends to resize it. The red light in the title of a panel shows where the number pad works.\nShift+K draws a chord diagram: type a name such as Am7, or frets such as x02210.\nBends, slides, palm mute, let ring and the rest are in the Fretted instruments panel: Review, then Panels, or Shift+F7. It works like the keypad, and its pages are Shift+F7 onwards. The number pad plays whichever of the two you turned to last; F7 gives it back to the keypad.\nWhile writing, a technique goes onto the note written last; otherwise onto the selected notes. Words such as sul pont. or pizz. get a line when several notes are selected, and playing follows them until ord.\nDraw (Alt+Shift+B) opens the curve of a bend or of the whammy bar.\nA dotted slur is a hammer-on or pull-off, a plain slur is a phrase. H and P on the tablature can be turned off in the house style.\nNatural harmonics are written where they sound; the house style can write them where the string is touched instead.\nRing on lets every string of the instrument sound until it is played again.\nFingering is on Shift+F11: 0 to 4 are the left hand; p i m a c the right hand; then string numbers, barrés and the position of the hand, whose fret is worked out from the selected notes. Repeated string numbers and right-hand fingers turn into a line by themselves, and one finger on neighbouring notes gets a bracket. Every number can be dragged or deleted.\nBends, dotted slurs and slides each have ends to pull once you click them, and Delete takes away only the mark, not the note.\nGhost note on the Right hand page writes a cross: the string is damped and only the stroke is heard.",
    ),
    (
        "Fretboard",
        "The fretboard (Review, then Panels, or Ctrl+Alt+Shift+N) shows the neck of the instrument in its own tuning, with the capo. It stands upright at the side and lies down when it floats and is wide.\nNotes shows what is selected, or what is playing, and names the chord those notes make. Click a fret to hear it; while writing, it is written.\nScale shows a scale over the whole neck, with note names or steps. Select a passage to see which scales it fits.\nChord shows the ways to hold a chord, from the easiest on. Add diagram puts the one shown over the selected note.",
    ),
    (
        "Practice and tuner",
        "Practice (Ctrl+Alt+Shift+T, also in the Sound workspace) repeats a passage from A to B, whatever you select meanwhile. Get faster while repeating raises the speed after some rounds. A count of one or two bars can come before the music.\nOpen a recording to play along with it: WAV, MP3, M4A, OGG or FLAC. Tap the bars, or set where a bar begins in seconds, and score and recording stay together, slower or faster, at the same pitch. The sound file isn't stored in the score, only its name; keep both in one folder.\nA link to a video opens in the browser at the selected bar. The browser plays it, so it doesn't follow the score.\nThe tuner listens through the microphone. Play all open strings or one; it knows the tuning of the instrument, scordatura and cents too. Nothing that it hears is kept.",
    ),
    (
        "Teaching and fingering suggestions",
        "In the Players workspace, Lesson shows both staves, puts a diagram over the first use of every chord name and opens the fretboard. Explanations go into the score with Words, then Text.\nLeft hand and Right hand write fingers for the selected notes; Strings moves single notes to where the hand moves least. They are suggestions: change any number, or use Clear or Ctrl+Z.",
    ),
    (
        "Micro-Rhythm",
        "Micro-Rhythm in the Sound workspace moves the notes a little inside each beat when the score plays. The page never changes.\nSelect some bars first to set only those, or nothing for the whole score. Different passages can have different settings, and they are saved with the score.\nReady-made feels set everything at once: early funk, modern funk, straight rock, shuffle, blues and gnawa. They are starting points; change what you like.\n3 (triplets) makes the first part of the beat longer than the second, from 1 : 1, which is even, over 2 : 1, the triplet, to 3 : 1. Pairs of eighths and the first and last triplet notes follow it; the middle triplet note falls halfway through the long part.\n4 (sixteenths) gives each sixteenth its own length. Choose a style such as Samba and how much of it you want, or Swung for long and short sixteenths by a ratio.\nLike people: Loose lets every note come a few milliseconds early or late, always the same way for the same score. The snare can lean back on 2 and 4, and the tempo can wander a little. Two layers keep percussion even while everyone else slides between even and swung, as in gnawa music.\nWhile a passage has a setting, it takes the place of the swing of a jazz style. Exported sound files have it too; MIDI files stay even.",
    ),
    (
        "Drums",
        "On a percussion staff each line and space is a drum. Move the mouse over the staff while writing to see the names.\nHi-hat and cymbals get cross noteheads by themselves. Use voice 1 for the hands and voice 2 for the feet.\nClosed hat and Open hat, in the Jazz workspace and over the page whenever you are on a drum staff, write a hi-hat, or turn the selected notes into one. The cross in a circle is the open one; the next closed one stops its sound. A snare in brackets is a ghost note and plays softer.\nSample groove writes a plain pattern: rock, pop, funk, jazz, shuffle blues, bossa nova or samba. Select the bars it should fill, or one place for up to four empty bars from there. A score without drums gets a kit. The notes are ordinary notes, so change them as you like.",
    ),
    (
        "Opening and exporting files",
        "Open reads VillaWolf scores, Finale scores (.mus, .musx), MuseScore scores (.mscz, .mscx), MusicXML (.musicxml, .xml, .mxl), Guitar Pro files of every version (.gp, .gpx, .gp5, .gp4, .gp3, .gtp) and MIDI files. Neither Finale nor MuseScore is needed. From Sibelius, export MusicXML and open that. After an import you see what couldn't be read.\nExport writes PDF, PNG, SVG, MusicXML, Guitar Pro (.gp), MIDI and WAV.\nMusicXML carries the notes and most marks to other programs, with the page layout, but not ossia staves or linked parts.\nMIDI carries only the performance. Imported MIDI is fitted to sixteenths and triplets, so expect to tidy it.\nVillaWolf's own files are plain text and their format is documented, so your music is never locked in.",
    ),
    (
        "Jazz charts",
        "The Jazz workspace holds the tools for lead sheets and rhythm-section parts. Select a passage, then press a button.\nFill with slashes writes stemless slashes, one to a beat: any voicing and any rhythm in the style. They make no sound.\nStop time turns the notes into slashes with stems: play exactly this rhythm. Half notes and longer become open diamonds.\nKicks over time is for drums. Paste a part from another instrument and press it: the staff fills with slashes and the rhythm moves above it as small notes, bar by bar.\nPolychord stacks one chord on another. Type F/C there for F over C with a line between. Type C/G in a chord symbol for C with G in the bass. In a chord symbol, F|C is a polychord too. The Polychord button also turns a selected slash chord into a polychord and back.\nStyles sit on top of the score and every part. The swing styles swing the eighths in playback; Bossa, Latin, Funk and Straight play them even.",
    ),
    (
        "If something goes wrong",
        "VillaWolf writes a recovery copy shortly after every change. After a crash or power cut it offers that copy at the next start.\nEvery time you save, the version is also kept as a backup: Review, then Backups.\nSaving writes a new file first and only then replaces the old one, so a full disk can't destroy your score.\nUndo goes back through everything since the score was opened. The History pane jumps to any point.",
    ),
    (
        "Working without a mouse",
        "F6 moves between the score, the ribbon and the panels; Tab moves inside them; Space or Enter presses a button. A red outline shows where you are.\nThe comma key finds any command by name and shows its shortcut. L, Q and Z open the lines, clefs and symbols; K and T the key and time signatures.\nCtrl+Shift+1 to Ctrl+Shift+9 switch workspaces. Ctrl+Alt+G goes to a bar, Ctrl+Shift+G to a page.\nScreen readers hear the name of every control and a description of the selected note. Navigation by note is spoken; the page itself is a picture.\nThe shortcuts follow Sibelius. “Customise keyboard shortcuts” in the File menu shows them all and changes any of them.\nPreferences change the colours and the size of the interface.",
    ),
    (
        "Checking the score",
        "The Check score panel lists notes outside an instrument's range, repeats and jumps that lead nowhere, unplayable tablature and similar things.\nClick a line to go there. These are suggestions. VillaWolf never changes your music by itself.",
    ),
];

/// (state, feature, limits)
pub const STATUS: &[(&str, &str, &str)] = &[
    ("Works", "Writing and editing notes", "Keyboard and mouse, chords, four voices, ties, tuplets, grace notes, copy, repeat, transpose, undo and redo."),
    ("Works", "Marks", "Articulations, ornaments, dynamics, hairpins (also from and to silence), slurs, glissandos, pedal, octave lines, tempo, rehearsal marks, repeats, endings and jumps."),
    ("Works", "Words", "Lyrics in several verses, chord symbols, chord diagrams, technique and expression text, fingering."),
    ("Works", "Jazz notation", "Polychords, stemless slashes, stop time, kicks over time and styles in a rounded bracket. Kicks work in whole bars and follow one voice."),
    ("Works", "Moving by hand", "Marks, words, lines, small signs, stems, beams, bar lines, staves and systems can be dragged, lines resized by their ends, and things lined up in a row or a column. Curves have one handle for their bulge, and brackets can't be moved."),
    ("Works", "Automatic engraving", "Spacing, line and page breaks, stems, beams, accidentals, collision avoidance, multi-bar rests, bars in groups of four, page and staff settings, house style. Organise layout, and copying the layout of a page or a part."),
    ("Works", "Linked parts", "Parts follow the score and have their own page set-up and breaks. Extraction to a separate score."),
    ("Works", "Players", "Sixty-eight instruments with transposition and ranges, instrument changes, ossia staves, hiding empty staves."),
    ("Works", "Guitar tablature", "Linked or on its own, string choice. Hammer-ons, slides, bends drawn as curves, vibrato, whammy bar, tapping, slap and pop, strums, rasgueado, harmonics, golpe, damping: written on both staves and heard."),
    ("Basic", "Guitar sound", "With MIDI sounds, plucked strings are made by the program itself; Lobo Sounds plays recorded guitars and bass. Palm mute, harmonics, slap, sul pont. and the rest change their colour; overdrive, dist., crunch and clean work the amplifier in Lobo Sounds. MIDI files leave out bends and slides."),
    ("Works", "Tunings and capo", "Ready-made and own tunings from three to ten strings, fine tuning in cents that is also heard, capo, and the line over the first staff. Changing them keeps the notes or keeps the frets."),
    ("Works", "Shortcuts", "The Sibelius keys for everything VillaWolf can do, and a window to change them. Not here, because the feature isn't: moving the playback line with Y and the brackets, real-time recording, colouring notes, and Space or Tab on the ends of lines."),
    ("Works", "Filters", "Select a passage and keep only one kind of thing in it, such as lyrics, dynamics or the top note of each chord, then copy, cut or delete just that. Comments, page numbers and instrument changes can't be filtered."),
    ("Works", "Project files", "Documented plain-text format, safe saving, recovery copies, fifteen backups per score."),
    ("Works", "PDF, PNG and SVG", "Exact page sizes and vector outlines."),
    ("Works", "Fonts", "Font, size, bold and italic for each kind of text or for selected words. Nine built-in families and the fonts of your computer. A missing font is named when the score opens. Fonts in MusicXML and Finale files are not read yet."),
    ("Basic", "Figured bass", "Typed under the bass and read from MusicXML and from Finale files written with the font Eisenach. It isn't played yet, and it doesn't change when you transpose."),
    ("Basic", "Playback", "MIDI sounds or Lobo Sounds, with mixer, rooms, loop, metronome, speed, micro-rhythm, repeats, dynamics and gradual tempo changes. No plug-ins."),
    ("Basic", "Finale files", "Reads .mus and .musx through the open-source converter denigma. Fretboard diagrams, guitar bends, slash notation and playback channels don't come across yet."),
    ("Basic", "MuseScore files", "Reads .mscz and .mscx of versions 1 to 4, without MuseScore. What has no equivalent here is listed after opening. Quarter tones are rounded, beams across two staves are divided, and the separate parts inside a file are not read. Tested so far only with small scores written for the purpose."),
    ("Works", "Guitar Pro files", "Reads versions 1 to 8 with tunings, capo, fingerings, techniques, chord diagrams, lyrics and repeats, and writes .gp for versions 7 and 8. Sounds, effects and page layout are not read. Written files were checked by reading them back here, not yet in Guitar Pro itself."),
    ("Basic", "MusicXML", "Reads and writes the common elements and lists what it skips. Page size, staff distances, line thickness, breaks, colours and moved words come along. Files in the rarer “timewise” form are refused with an explanation."),
    ("Basic", "MIDI files", "Export of the full performance. Import fits rhythms to sixteenths and triplets."),
    ("Basic", "MIDI keyboard", "Step entry with chords. Checked with simulated keys only, not yet with real keyboards."),
    ("Basic", "Cue notes", "Pasted in small size. They don't yet carry the name of the other player by themselves."),
    ("Basic", "Screen readers", "Controls are labelled and the selection is described. Not yet tried by daily screen-reader users."),
    ("Basic", "Keypad", "Six pages in the places of the number pad. Not yet: 256th and 512th notes, longa, beat slashes, beams over rests, feathered beams, tremolos between two notes, two- and four-bar repeats, all voices at once."),
    ("Planned", "Tuplets inside tuplets", "One level only for now."),
    ("Planned", "Beams across two staves", "Notes stay on the staff they are written on."),
    ("Planned", "Recording in real time", "MIDI notes are entered one after another, not from a live performance."),
    ("Planned", "Quarter tones and early notation", "Not available."),
    ("Planned", "Sound plug-ins and other sound libraries", "Not available."),
];
