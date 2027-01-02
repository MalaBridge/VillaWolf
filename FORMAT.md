# The .vwolf project format, version 1

One UTF-8 JSON object. Most fields at their default value are left out. Unknown fields are ignored.

    {"format":"villawolf-score","version":1,"app":"0.3.0","ticks_per_quarter":1441440,"score":{…}}

A reader refuses a `version` above the one it knows.

## Units

- **Time** is counted in ticks, 1,441,440 to a quarter note. That number divides evenly by every number from 1 to 16, so
  common tuplets are exact.
- **Pitch** is stored as it *sounds*: `step` (0 = C … 6 = B), `alter` (−2 … 2) `octave` (4 holds middle C)
  and, for microtones, `cents`: hundredths of a half step above `alter` (−50 … 50, left out when 0).
  Written pitch is worked out from the instrument's `trans` (staff steps, semitones).
- **Page sizes** are millimetres. **Style and nudges** (`dx`, `dy`, `moved`, `bend`, `gaps`, `edges`) are staff spaces, to the right and down.
- **Bars** are numbered from 0. **Ids** are unique whole numbers within a file.

## score

| Field | Holds |
| --- | --- |
| `meta` | `title`, `subtitle`, `composer`, `lyricist`, `copyright` |
| `players` | who plays: `instr`, `family`, `volume`, `pan`, `mute`, `solo`, `loba` (its instrument in Loba Cero: left out for one that suits, `-` for Lobo Sounds, else `folder\|who`) |
| `staves` | staves in score order; `cells` has one entry per bar |
| `bars` | what all staves share: `time`, `key`, `len` (pickup), `barline`, `repeat_start`, `repeat_end` (times played), `tempos`, `rehearsal`, `jumps`, `micro`, `stretch` |
| `spans` | slurs, hairpins, octave lines, pedal, endings and so on, from `b0`/`t0` to the start of the last note, `b1`/`t1` |
| `setup`, `style` | page set-up and house style of the full score |
| `parts` | linked parts: `name`, `players`, and their own `setup`. They hold no music, except in `own`: `cells` (`staff`, `bar`, `cell`) and `spans` (`id`, `span`, null where the line is left out) that were changed for that part only |
| `concert` | show sounding pitch |
| `recording` | sound to practise with: `path` (a name alone = beside the score), `link` (a video), `marks` (`[place of the bar in playing order, seconds]`) |

**Instrument:** `key`, `name`, `abbr`, `program` (General MIDI, from 0; 128 = drum kit), `trans`, `lo`, `hi`.

**Staff:** `player`, `kind` (`Standard`, `Percussion`, `Tab`), `lines`, `clef`, `tuning` (highest string first), `cents`
(fine tuning of each string), `capo` (its fret; not counted in `tuning`), `ring` (every string sounds until it is played again), `tune_text` (`Auto`, `Changed`, `All`, `Hidden`),
`mirror` (id of the staff a linked tablature shows), `size`, `ossia` (first bar, end bar), `hidden`, `extra_gap`.

**Cell** (one staff, one bar): `voices` (four lists of events), `marks`, `clefs`, and `instr` when the player changes
instrument. A voice is empty or fills its bar exactly.

**Event** (a chord, or a rest when `notes` is empty): `dur` (`base` 0 = whole, 2 = quarter, −1 = breve; `dots`),
`tup` (`n` notes in the time of `m`, of length `base`), `notes`, `art` (bit set), `trem` (6 = buzz roll), `arpeggio`,
`arp_dir` (1 up, −1 down), `grace`, `stem`, `beam`, `sub` (inner beams split here), `lyrics`, `finger`, `cue`,
`slash` (`Time` = stemless slash, `Rhythm` = slash with a stem, `Kick` = small note above the staff; drawn at a fixed height), `hidden`, `dx`, `dy`, `color`.

An event's `play` says how the hands sound it: `strike` (`Tap`, `Slap`, `Pop`), `whammy` (a curve, see below), `brush` and
`rasg` (strums), `fade`, `wah`, `scrape`.

**Note**, what a player of a fretted instrument does to it: `string` (0 = highest), `bend` (a curve: a list of
`[part of the length, half steps]`), `slide` (`Legato`: the next note isn't struck again, `Shift`: it is, `Finger`: not struck and the slide isn't heard), `slide_in` and
`slide_out` (from or to nowhere in particular: 1 from below or upwards, −1 the other way), `hopo` (hammer-on or pull-off to
the next note), `harm` (`kind` and `node`, the frets from the end of the string to where it is touched), `vib` (1 narrow,
2 wide), `lh` (0 to 4, 5 = thumb), `rh` (0 to 4 = p i m a c), `circled` (show the string number),
`guide` (the finger moves on along the string: 1 a line to the next number, 2 a short one).

`art` bits, from 1 upwards: staccato, tenuto, accent, marcato, staccatissimo, fermata, up-bow, down-bow, harmonic,
left-hand pizzicato, trill, mordent, short trill, turn, inverted turn, breath mark, caesura, snap pizzicato, scoop,
plop, fall, doit, golpe, damp all strings, let vibrate.

`moved` holds the shift of small things that have no entry of their own, by name, as `[right, down]`:

| In | Names |
| --- | --- |
| an event | `art0` (by bit number) and on, `acc0`, `tie0` (by note, low to high), `tup`, `finger`, `lh0`, `rh0`, `str0` (by note), `stem`, `arp`, `grace`, `lyric0` (by verse), `bend0` and `hopo0` (by note; `t` before the number on tablature), `slide00a` (kind, note, end: kind 0 to the next note, 1 in, 2 out; `t` after the kind on tablature; end `a` or `b`) |
| a cell | `rest`, `clef0` (by tick), `change` |
| a bar | `key`, `time`, `number`, `jump0` (by place in `jumps`) |
| `meta` | `0` title to `4` copyright, `name` and a staff's id |

A `Words` **span** holds its words in `text`; a `Barre` span its roman number, with `C` or `½C` for a barré. A hairpin with the text `o` comes from nothing or goes there. A glissando's `text` is written over its line.
A `Change` span holds the two ways of playing with `|` between them (`ord.|sul pont.`). `Hold` and `Wave` are held lines, `PressMore` and `PressLess` wedges of bow pressure, `Band` a filled band between two clusters.

**Span** ends that were dragged: `bend` has `a` and `b`, each `[right, down]`, and `arc`, how much further a slur bulges. `tab` holds the two ends of a glissando where it stands on tablature.

**Micro-rhythm** (`micro` of a bar) changes playback only, from that bar until the next one that has it. `split` is 3, 4 or 0 (off);
`ratio` (1 to 3) is long to short for 3; `amount` (0 to 1) and `style` (`Samba`, `Straight`) are for 4. The style `Swung` takes
`ratio` instead of `amount`, for pairs of sixteenths. `loose` is how many milliseconds a stroke may come early or late, `back` how
many the snare is late on 2 and 4, `drift` how many beats a minute the tempo wanders, and `layers` keeps percussion even while
everyone else slides between even and `ratio`.

**Page set-up**, moved by hand: `gaps` maps a bar to staff ids and the room added above them in the system holding that
bar; `gaps_strip` does the same for the continuous view; `edges` maps the first bar of a system to how far its `left`
and `right` ends stand in from the margins.

`neat` lists the bars that Organise layout looks after: their lines and distances follow stricter rules. `spread` lists the last
bars of pages that end at a break and still fill the page.

A tempo with `capsule` shows its text as a jazz style, under a rounded bracket.

**Fonts.** `style.text_font` is the family for all text. `style.fonts` holds looks for whole kinds of text by name
(`title`, `subtitle`, `composer`, `lyricist`, `copyright`, `pages`, `names`, `lyrics`, `chords`, `tempo`, `gradual`,
`rehearsal`, `capsule`, `technique`, `expression`, `plain`, `boxed`, `changes`, `jumps`, `endings`, `octaves`, `guitar`,
`numbers`). A mark, tempo, rehearsal mark or lyric can have a `look` of its own. A look has any of `family`,
`size` (times the usual size), `bold` and `italic`; what is missing follows the kind, then the house style.

**Mark kinds:** `Dynamic`, `Text` (with style; `Capsule` = under a rounded bracket),
`Chord` (`C/G` = C with G in the bass, `F|C` = the polychord F over C, `%` = the chord before again), `Frets` (lowest string first, −1 = not played), `Figures` (figured bass, lines from top to bottom with `/` between;
`b`, `#`, `n`, `x` accidentals, `\` after a number = raised with a stroke, `-` = a line to the next number),
`Symbol` (a sign of new music: `id` is its name in the SMuFL standard, or the name of a symbol of one's own, whose drawing
is then in `svg`, where 100 units are one staff space; a fingering chart is such a drawing with what is pressed in
`data-fingering` and the place of its first hole in `data-axis`; `stand` is its place at the staff, and `sounds` the words that say how
the notes under it are played, left out when the sign decides).

## Safety

A save writes a temporary file beside the target, flushes it, then swaps it in, so an interrupted save leaves the
old file whole.
