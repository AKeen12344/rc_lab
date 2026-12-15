# Schematic assets

The drawings next to the calculators, worksheets and quizzes are QSpice schematic files,
assembled at run time by `qsch`:

```
assets/
├── DejaVuSans.ttf        the embedded font text is drawn with (see DejaVuSans.LICENSE.txt)
├── schematics/           the drawings: one QSpice .qsch per picture (rc_lowpass.qsch, ...)
└── assets_README.md      this file
```

A **drawing** is a QSpice `.qsch` file. It carries everything the picture needs — symbols,
wires, nets and text — so there is no separate component artwork to keep in step. The
program reads the drawing named by the page (for example `rc_lowpass.qsch`, see
`schematics/README.md`), parses it with `src/qsch/`, and renders it to SVG in the current
theme's colors. The `qsch-view` binary opens the same files in a window, with SVG and PNG
export:

```
cargo run --bin qsch-view FILE.qsch
cargo run --bin qsch-view FILE.qsch --export out.png --dpi 300
```

## Where drawings live

The shipped drawings are compiled in from `assets/schematics/`. While editing,
`RC_LAB_SCHEMATICS` points the program and the tool at a real folder instead:

```sh
RC_LAB_SCHEMATICS=/somewhere/else cargo run --release
```

## Text and placeholders

Text in a drawing may hold `{placeholders}`: `{name}` is replaced at render time with what
is currently on the page — the number as typed, in the input box's own unit, cut to 14
characters (longer text ends in `…`). An empty box shows `?`. The page does not add units,
so write them in the drawing (`{resistance} Ω`).

Which names a drawing may use depends on its page's input table (`Circuit::FIELDS` in
`src/pages/`), plus `voltage_kind`, which is `RMS`, `Peak` or the like, to follow the
voltage box. A test loads every drawing and fails if a drawing shows a `{name}` its page
does not supply, so a stray placeholder cannot reach the screen.

## Themes

Colors with a fixed meaning in QSpice (tap errors, block fills) are drawn as the format
reference gives them. Everything else — symbols, wires, labels, comments — follows the
app's theme: the theme's text color for ink, its background color for the paper, comments
at 65% opacity. See `qsch_theme` in `src/schematic/mod.rs`.

## The editing tool

```
cargo run --bin schematic_tool -- check               # load every drawing
cargo run --bin schematic_tool -- check rc_lowpass.qsch lcr_bandpass.qsch
cargo run --bin schematic_tool -- render rc_lowpass.qsch --theme "Nord" -o out.svg
cargo run --bin schematic_tool -- render rc_lowpass.qsch -o out.png --dpi 300 --value resistance=10k
```

`check` loads each drawing the way the program does and prints every problem it finds; the
exit code is 1 if any drawing fails, so it can run before a commit. `render` writes one
drawing to SVG or PNG, with sample values from `--value name=text` (repeatable).
