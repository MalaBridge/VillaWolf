# How VillaWolf is put together

Music flows one way: **score → layout → drawing list → screen, PNG, SVG or PDF**. The screen and the
printed page use the same list, so they agree.

| Files in `src/` | Job |
| --- | --- |
| `model` | the score, instrument catalogue, page set-up and style; no drawing or window code |
| `edit` | changes to a score that keep every bar full |
| `engrave`, `staffdraw`, `draw` | spacing and breaks; each staff's symbols; outlines and pixels |
| `perform`, `sound` | repeats, tempo and dynamics turned into timed notes; the synthesizer |
| `lobo/` | Lobo Sounds: `read` how a note is played; `bank` the sound file; `book` prepares what a score needs; `voice`, `string` play it; `amp` a player's overdriven amplifier; `room` the reverb. `tools/lobo` makes the sound file from recordings |
| `clap`, `loba` | opening an installed CLAP plugin without a window; Loba Cero: its cards, which instrument suits a player, notes turned into keys and settings. One copy for each player and, for pitches off the keys, up to four more that are played back faster or slower. Real checks: `LOBA=/path/to/loba-cero.clap cargo test real_ -- --nocapture` |
| `files`, `musicxml`, `midi_in` | projects, backups, recovery, PDF, SVG, PNG, MIDI and WAV; MusicXML; MIDI keyboards |
| `finale`, `xmllook` | Finale files, through the program in `tools/denigma`; the look of imported MusicXML: distances, stems, beams, colours |
| `musescore` | MuseScore files, versions 1 to 4: the notes go through `musicxml::import`, lines, words, keys and repeats straight into the score |
| `organise`, `copylayout` | Organise layout; copying the layout of a page or a part. Organising marks bars (`PageSetup.neat`) and clears what was moved by hand; `engrave` then lays those bars out by stricter rules, so no breaks are written and the page stays tidy when the music changes |
| `guitar`, `check`, `sample` | chord shapes; score checks; sample score and templates |
| `app`, `act`, `commands` | open score, undo and selection; what each command does; the command list |
| `keypad` | the six pages, tied to the places of the number pad; `vendor/egui-winit` tells that pad from the top row |
| `fretpad`, `fretcmd`, `fretdraw`, `handdraw` | the fretted instruments panel; its commands; techniques and tablature signs; fingerings |
| `neck`, `scales`, `fingering` | the fretboard; scales and chord names; suggested fingers and strings |
| `practice`, `backing`, `tuner` | the practice panel; a recording that follows the score; the tuner |
| `jazz` | time slashes, kicks over time, stop time, polychords and styles |
| `place`, `align` | what a passage holds; moving things, bar lines, staves and system ends by hand; resizing and lining up |
| `filter` | narrowing a selection to one kind of thing, and copying only that |
| `icons` | the SVG icons in `assets/icons`, each drawn at exactly its size on the screen |
| `shell`, `canvas`, `panes`, `dialogs`, `look`, `help` | the window |
| `selftest`, `tests` | scripted use of the real window; automatic tests |

## Decisions

- **Rust with egui.** One program without a browser inside. egui gives labels to screen readers through AccessKit and
  supports Wayland, X11 and Windows. A game library would have been simpler, but has no screen-reader support.
- **Undo keeps snapshots.** Bars and cells are shared (`Arc`), so a snapshot costs only what changed.
- **Sounding pitch is stored.** Changing an instrument or viewing at concert pitch never alters the music.
- **Parts are views.** A part has page settings and a list of players, not a copy of the notes.
- **Manual adjustments belong to their object**, in staff spaces, so they survive re-spacing and a new page size.
- **A drag is worked out from its beginning.** Each moment starts again from the score as it was when the button went
  down, so a drag is one step to undo and never adds up rounding.
- **Every command is in one list** (`commands.rs`). Ribbon, search, shortcuts and tests all read it.
- **Lobo Sounds plays recordings where the player is heard**, and rebuilt tones elsewhere. Winds, brass, piano, bowed strings, guitars,
  bass and drums (sets that begin with `real.`) are recordings of whole notes: the real attack, the player's own vibrato (except the solo violin and double bass:
  the tool takes theirs out, and `hand` in `voice.rs` gives every note one that goes slowly, faster and slowly again), short notes played
  short, and an end that goes round. Loudness inside a note changes their level and brightness, never the recording.
  How a held note
  begins is evened out and shaped by `rises` in `voice.rs` (seconds from a tenth to nine tenths, per instrument); `habit` says how
  it ends. `staccato` gives dotted notes their own beginning, length and weight, whatever the recording did. Other bowing (muted, near the bridge, without vibrato) is rebuilt from the strength of the harmonics over time. No two
  players ever sound from the same recording or the same wave at once (`Manner::chair`): copies that drift against each
  other sweep like a flanger. All strings of an overdriven guitar go through one amplifier together (`Engine::amps`), since
  that is what makes chords growl. Drum strokes are chosen lighter than the dynamic mark says (`vel^1.6`).
  Drums with brushes have their own set (`real.brush`); long notes and rolls on the snare
  are `Way::Stir`, swirls whose loudness follows the beat. `lobo <recordings> <bank> set,set*` renews only those sets. Only what a
  score needs is prepared, on a thread of its own, in the order in which it is played.
- **MIDI sounds stay as they were.** `perform` gives them and the MIDI file separate notes for slides and swells;
  `perform_as(…, true)` keeps those inside the note for Lobo Sounds.
- **Pages are drawn in tiles** of 512 pixels by the processor, so the graphics chip only has to show pictures.

## Assumptions

- A working OpenGL driver. File windows on Linux need a desktop portal.
- MIDI import fits rhythms to sixteenths and triplets; it can't recover the original spelling.
- MusicXML is read in its common "partwise" form.
- A long score is laid out again as a whole after an edit. With 19,200 notes on 16 staves this took 0.15 to 0.25
  seconds in the development build on the test computer.
