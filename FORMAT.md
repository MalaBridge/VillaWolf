# The .vwolf project format, version 1

One UTF-8 JSON object. Most fields at their default value are left out. Unknown fields are ignored.

    {"format":"villawolf-score","version":1,"app":"0.2.0","ticks_per_quarter":1441440,"score":{…}}

A reader refuses a `version` above the one it knows.

## Units

- **Time** is counted in ticks, 1,441,440 to a quarter note. That number divides evenly by every number from 1 to 16, so
  common tuplets are exact.
- **Pitch** is stored as it *sounds*: `step` (0 = C … 6 = B), `alter` (−2 … 2) and `octave` (4 holds middle C).
  Written pitch is worked out from the instrument's `trans` (staff steps, semitones).
- **Page sizes** are millimetres. **Style and nudges** (`dx`, `dy`, `moved`, `bend`, `gaps`, `edges`) are staff spaces, to the right and down.
- **Bars** are numbered from 0. **Ids** are unique whole numbers within a file.

## score

| Field | Holds |
| --- | --- |
| `meta` | `title`, `subtitle`, `composer`, `lyricist`, `copyright` |
| `players` | who plays: `instr`, `family`, `volume`, `pan`, `mute`, `solo` |
| `staves` | staves in score order; `cells` has one entry per bar |
| `bars` | what all staves share: `time`, `key`, `len` (pickup), `barline`, `repeat_start`, `repeat_end` (times played), `tempos`, `rehearsal`, `jumps`, `stretch` |
| `spans` | slurs, hairpins, octave lines, pedal, endings and so on, from `b0`/`t0` to the start of the last note, `b1`/`t1` |
| `setup`, `style` | page set-up and house style of the full score |
| `parts` | linked parts: `name`, `players`, and their own `setup`. They hold no music, so they can't drift from the score |
| `concert` | show sounding pitch |

**Instrument:** `key`, `name`, `abbr`, `program` (General MIDI, from 0; 128 = drum kit), `trans`, `lo`, `hi`.

**Staff:** `player`, `kind` (`Standard`, `Percussion`, `Tab`), `lines`, `clef`, `tuning` (highest string first),
`mirror` (id of the staff a linked tablature shows), `size`, `ossia` (first bar, end bar), `hidden`, `extra_gap`.

**Cell** (one staff, one bar): `voices` (four lists of events), `marks`, `clefs`, and `instr` when the player changes
instrument. A voice is empty or fills its bar exactly.

**Event** (a chord, or a rest when `notes` is empty): `dur` (`base` 0 = whole, 2 = quarter, −1 = breve; `dots`),
`tup` (`n` notes in the time of `m`, of length `base`), `notes`, `art` (bit set), `trem` (6 = buzz roll), `arpeggio`,
`arp_dir` (1 up, −1 down), `grace`, `stem`, `beam`, `sub` (inner beams split here), `lyrics`, `finger`, `cue`,
`slash` (`Time` = stemless slash, `Rhythm` = slash with a stem, `Kick` = small note above the staff; drawn at a fixed height), `hidden`, `dx`, `dy`, `color`.

`art` bits, from 1 upwards: staccato, tenuto, accent, marcato, staccatissimo, fermata, up-bow, down-bow, harmonic,
left-hand pizzicato, trill, mordent, short trill, turn, inverted turn, breath mark, caesura, snap pizzicato, scoop,
plop, fall, doit.

`moved` holds the shift of small things that have no entry of their own, by name, as `[right, down]`:

| In | Names |
| --- | --- |
| an event | `art0` (by bit number) and on, `acc0`, `tie0` (by note, low to high), `tup`, `finger`, `stem`, `arp`, `grace`, `lyric0` (by verse) |
| a cell | `rest`, `clef0` (by tick), `change` |
| a bar | `key`, `time`, `number`, `jump0` (by place in `jumps`) |
| `meta` | `0` title to `4` copyright, `name` and a staff's id |

**Span** ends that were dragged: `bend` has `a` and `b`, each `[right, down]`, and `arc`, how much further a slur bulges.

**Page set-up**, moved by hand: `gaps` maps a bar to staff ids and the room added above them in the system holding that
bar; `gaps_strip` does the same for the continuous view; `edges` maps the first bar of a system to how far its `left`
and `right` ends stand in from the margins.

A tempo with `capsule` shows its text as a jazz style, under a rounded bracket.

**Mark kinds:** `Dynamic`, `Text` (with style; `Capsule` = under a rounded bracket),
`Chord` (`C/G` = C with G in the bass, `F|C` = the polychord F over C), `Frets` (lowest string first, −1 = not played).

## Safety

A save writes a temporary file beside the target, flushes it, then swaps it in, so an interrupted save leaves the
old file whole.
