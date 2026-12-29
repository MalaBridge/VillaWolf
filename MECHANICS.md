# Mechanics

Every value that shapes how VillaWolf behaves. `mechanics.json` holds the same values for tools.

**Sources.** "Picture N" is the setting read from `reference/picture-N` of the studied program. "Standard" is a public
convention or file standard. "Estimated" means VillaWolf's own choice, tuned by eye or ear; the studied program's value
isn't known. VillaWolf is an original design, so its look, words and layout were not taken from the studied program.

## Page

| Value | Setting | Source |
| --- | --- | --- |
| Staff height | 7 mm | picture 16 |
| Space between staves | 5 spaces | picture 10 |
| Space between systems | 12 spaces | picture 10 |
| Page | A4, 210 × 297 mm | standard |
| Margins (top, right, bottom, left) | 15, 13, 15, 15 mm | estimated |
| Clear room kept between neighbouring staves' symbols | 1 space | estimated |
| Largest stretch between staves when filling a page | 6 spaces | estimated |
| Last line is spread to the margin when filled to | 50 % | Sibelius Auto Breaks picture |
| Title size | 22 pt | estimated |

## Notes and lines (staff spaces)

| Value | Setting | Source |
| --- | --- | --- |
| Gap between accidentals | 0.13 | picture 12 |
| Gap between accidental and note | 0.28 | picture 12 |
| Dot after a note / after a rest / between dots | 0.5 / 0.25 / 0.6 | picture 12 |
| Reminder accidentals | on | picture 12 |
| Stem length | 3.5 | standard |
| Beam thickness | 0.5 | standard |
| Stem / staff line / bar line thickness | 0.12 / 0.13 / 0.16 | estimated |
| Slur thickness at the middle | 0.22 | estimated |
| Room after a note | 3.4 × (length in quarters)^0.58 | estimated |
| Cue note size | 70 % | estimated |

## Editing

| Value | Setting | Source |
| --- | --- | --- |
| Time resolution | 1,441,440 ticks per quarter | estimated |
| Voices per staff | 4 | picture 1, bottom row of the keypad |
| Zoom step / smallest / largest | 1.2× / 12 % / 800 % | estimated |
| Recovery copy | every 20 seconds when something changed | estimated |
| Backups per score | 15 | estimated |
| Messages stay | 2.6 seconds; problems 6 seconds | estimated |

## Playback

| Value | Setting | Source |
| --- | --- | --- |
| Tempo with no mark | ♩ = 120 | standard (MIDI) |
| Loudness, pppp to ffff | .10 .17 .27 .39 .51 .63 .76 .88 .95 1 | estimated |
| Loudness with no mark | 0.6 | estimated |
| Hairpin with no goal | ± 0.16 | estimated |
| Hairpin from or to nothing | 0 at the ring; the dynamic before it holds again afterwards | standard (niente) |
| Sounding share of a note: plain / slurred | 92 % / 102 % | estimated |
| Staccato / staccatissimo / marcato / tenuto / palm mute | 50 / 28 / 75 / 100 / 35 % | estimated |
| Ritardando / accelerando ends at | 72 % / 130 % of the tempo | estimated |
| Fermata | 1.8 × longer | estimated |
| Rolled chord, per note | 0.035 seconds | estimated |
| Grace note / trill note | 0.075 seconds | estimated |
| Micro-rhythm, 3: long to short | 1 : 1 to 3 : 1 | as specified |
| Micro-rhythm, 4, Samba: share of the beat | 29.11 / 19.18 / 23.86 / 27.85 % | measured samba, as specified |
| Early funk: sixteenths / loose / backbeat | 1.2 : 1 / ± 15 ms / 5 ms late | plausible middle of studied recordings, as specified |
| Modern funk | 1.05 : 1 / ± 8 ms / 0 | no measured study, as specified |
| Straight rock | 1 : 1 / ± 10 ms / 5 ms late | estimated |
| Shuffle: eighths / loose | 1.79 : 1 / ± 20 ms | as specified |
| Blues: eighths / loose | 1.7 : 1 / ± 20 ms | as specified |
| Gnawa: krakebs / guembri | even, ± 10 ms / 1 : 1 to 2 : 1 and back in 8 bars, ± 15 ms | as specified; the 8 bars are estimated |
| Ghost note in brackets | half as loud | estimated |
| Drum kit in the mix, before the mixer | Lobo Sounds − 7 dB (brushes − 3), MIDI sounds − 4 dB: rock groove just under a saxophone at the same dynamic | measured (BS.1770), estimated target |
| Master level | 80 % | estimated |

## Files

| Value | Setting | Source |
| --- | --- | --- |
| MIDI export resolution | 480 per quarter | standard practice |
| MusicXML divisions | 10,080 per quarter | estimated |
