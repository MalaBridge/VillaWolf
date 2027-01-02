# Credits

This build uses none of the original game's own files.

VillaWolf's name, wolf mark, wording, colours, sample score "Night March" and synthesized
sounds were made for this project.

## Fonts (all under the SIL Open Font License 1.1)

| Font | Used for | Made by |
| --- | --- | --- |
| Bravura 1.482 | all music symbols in the score | Steinberg Media Technologies |
| Russo One | headings and the title poster | Jovanny Lemonad |
| PT Serif, PT Sans, PT Sans Narrow | words on the page and in the window | ParaType |
| Old Standard | an alternative page font | Alexey Kryukov |
| Edwin | page font for scores | MuseScore BVBA, based on C059 by (URW)++ |
| Domitian 1.0.1 | page font like Palatino, used here under the OFL | Daniel Benjamin Miller, based on Palladio by (URW)++ |
| Liberation Serif 2.1.5 | page font like Times New Roman | Google and Red Hat |
| Quicksand | modern page font | Andrew Paglinawan and the Quicksand Project Authors |
| Anton | heavy page font for titles | Vernon Adams and the Anton Project Authors |
| Petaluma Script | handwritten page font | Steinberg Media Technologies |
| JetBrains Mono | numbers and shortcuts | JetBrains |

Each font's copyright notice and license text is in `assets/fonts/licenses` (`licenses` in the release downloads).
Keep them with the fonts when you redistribute them.

## Icons

| Set | Used for | License |
| --- | --- | --- |
| [MusicGlyphs](https://github.com/thisisfruitgtm/music-glyphs) 0.1.0 (`music-glyphs`), outlines from Bravura | music symbols on buttons, `assets/icons/musicglyphs` | outlines SIL OFL 1.1, the rest MIT |
| Bravura 1.482 outlines saved as SVG | music symbols MusicGlyphs doesn't have, `assets/icons/bravura` | SIL OFL 1.1 |
| [Lucide](https://lucide.dev) 1.96.0, partly from Feather by Cole Bemis | everything else, `assets/icons/lucide` | ISC, the Feather ones MIT |
| VillaWolf's own, in Lucide's style | what neither set has, such as beams, `assets/icons/villawolf`. Note heads and accidentals in them come from Bravura, and `cue` and `bar-del` are changed Lucide icons | as above for those parts |

The license texts are beside the fonts', in `OFL-MusicGlyphs.txt`, `MIT-MusicGlyphs.txt` and `ISC-Lucide.txt`.

`vendor/egui-winit` is egui-winit by Emil Ernerfeldt and contributors (MIT or Apache-2.0) with one small change, described
in its `VILLAWOLF.md`.

## Lobo Sounds

The notes, tones and drums in `assets/lobo/lobo.bank` were measured or cut from these recordings, which their
makers gave to the public domain ([CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/)). Thank you.

| Library | By |
| --- | --- |
| [VSCO 2 Community Edition](https://github.com/sgossner/VSCO-2-CE) | Versilian Studios: recorded by Sam Gossner and Simon Dalzell, cut by Elan Hickler (Soundemote) |
| [Versilian Community Sample Library](https://github.com/sgossner/VCSL) | Versilian Studios and contributors |
| [Shinyguitar](https://github.com/sfzinstruments/karoryfer.shinyguitar) (steel strings) | Karoryfer Samples |
| [Black And Green Guitars](https://github.com/sfzinstruments/karoryfer.black-and-green-guitars) (electric) | Karoryfer Samples |
| [Swagbass](https://github.com/sfzinstruments/karoryfer.swagbass) (electric bass) | Karoryfer Samples: D. Smolken |
| [Meatbass](https://github.com/sfzinstruments/karoryfer.meatbass) (plucked upright bass) | Karoryfer Samples: played by D. Smolken, recorded by Ludwik Zamenhof |
| [Swirly Drums](https://github.com/sfzinstruments/karoryfer.swirly-drums) (drum kit with brushes) | Karoryfer Samples |
| [Spanish Classical Guitar](https://github.com/freepats/spanish-classical-guitar) | roberto.org, for the FreePats project |
| [Virtuosity Drums](https://github.com/sfzinstruments/virtuosity_drums) | Versilian Studios; played by Austin McMahon at Virtuosity Musical Instruments, Boston |

The program that measures them is in `tools/lobo`. The banjo, harmonics, slaps and taps on fretted
instruments, the voices, accordion, bagpipe, celesta and electric piano are calculated, without recordings. The engine is VillaWolf's own code. It
follows published work: Karplus and Strong (1983) and Jaffe and Smith (1983) on plucked strings, Julius O. Smith's digital
waveguides, Robert Bristow-Johnson's filter formulas, Jot and Chaigne (1991) on reverberation, and Parker, Zavalishin and Le Bivic (2016) on distortion without aliasing.

## Finale files

Finale's `.mus` and `.musx` files are read by [denigma](https://github.com/openmusx/denigma) and the openmusx libraries it
uses, by Robert Patterson and contributors (MIT). It ships as a separate program beside VillaWolf, unchanged. Its own
licence and those of the libraries inside it are in `denigma-licenses.txt`. It is not affiliated with Finale.

## Libraries

eframe/egui, tiny-skia, resvg, ttf-parser, serde, serde_json, roxmltree, zip, midly, pdf-writer,
miniz_oxide, rfd, cpal, midir, clap-sys (MIT or Apache 2.0), libloading (ISC) and symphonia (MPL 2.0, unchanged). All are open source; `cargo tree --format "{p} {l}"` lists every
version with its license.
