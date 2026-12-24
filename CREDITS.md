# Credits

This build uses none of the original game's own files.

VillaWolf's name, wolf mark, icons, wording, colours, sample score "Night March" and synthesized
sounds were made for this project.

## Fonts (all under the SIL Open Font License 1.1)

| Font | Used for | Made by |
| --- | --- | --- |
| Bravura | music symbols | Steinberg Media Technologies |
| Russo One | headings and the title poster | Jovanny Lemonad |
| PT Serif, PT Sans, PT Sans Narrow | words on the page and in the window | ParaType |
| Old Standard | an alternative page font | Alexey Kryukov |
| JetBrains Mono | numbers and shortcuts | JetBrains |

Each font's copyright notice and license text is in `assets/fonts/licenses` (`licenses` in the release downloads).
Keep them with the fonts when you redistribute them.

`vendor/egui-winit` is egui-winit by Emil Ernerfeldt and contributors (MIT or Apache-2.0) with one small change, described
in its `VILLAWOLF.md`.

## Libraries

eframe/egui, tiny-skia, ttf-parser, serde, serde_json, roxmltree, zip, midly, pdf-writer,
miniz_oxide, rfd, cpal and midir. All are open source; `cargo tree --format "{p} {l}"` lists every
version with its license.
