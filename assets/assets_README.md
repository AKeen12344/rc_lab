# Schematic assets

The drawings next to the calculators, worksheets and quizzes are QSpice schematic files,
assembled at run time by `qs-viewer`:

```
assets/
├── schematics/           the drawings: one QSpice .qsch per picture (rc_lowpass.qsch, ...)
└── assets_README.md      this file
```

A **drawing** is a QSpice `.qsch` file. It carries everything the picture needs — symbols,
wires, nets and text — so there is no separate component artwork to keep in step. The
program reads the drawing named by the page (for example `rc_lowpass.qsch`, see
`schematics/README.md`), parses it with `qs-viewer` (the submodule in `vendor/qs-viewer`), and renders it to SVG in the current
theme's colors. The `qs-viewer` program opens the same files in a window, with SVG and PNG
export:

```
cargo run --manifest-path vendor/qs-viewer/Cargo.toml -- FILE.qsch
cargo run --manifest-path vendor/qs-viewer/Cargo.toml -- FILE.qsch --export out.png --dpi 300
```

## Where drawings live

The shipped drawings are compiled in from `assets/schematics/`. While editing,
`RC_LAB_SCHEMATICS` points the program and the tool at a real folder instead:

```sh
RC_LAB_SCHEMATICS=/somewhere/else cargo run --release
```

## Text and placeholders

Any text record of a drawing may hold `{placeholders}`, which the page fills in before the
drawing is drawn. They work in the schematic's own text records and in the attribute texts
of placed symbols alike, so a resistor's value can read `R = {resistance} Ω` and the title
block `RC lowpass — fc = {frequency} Hz`.

### What a placeholder looks like

- A placeholder is `{` immediately followed by a name immediately followed by `}`, as in
  `{resistance}`. Several may share one text record: `R = {resistance}, C = {capacitance}`.
- The name is any non-empty text with no spaces and no braces. Letters, digits, `_` and `-`
  all work: `{resistance}`, `{load}`, `{voltage_kind}`.
- The name must match exactly — `{resistance}` does not fill `{Resistance}` or
  `{resistance_2}`. The same name may appear in many places; every copy gets the value.
- An unmatched `{`, an empty `{}`, or a nested `{a{b}` is not a placeholder: the text is
  drawn as written. A name whose page supplies no value is also drawn as written — and the
  `check` tool reports it, see below.

### What the page puts in

The value is what the matching input box holds, as typed and in the box's own unit — the
page never adds units, so write them in the drawing (`{resistance} Ω`). Calculator pages
rewrite a parsed number in engineering notation, so typing `1500` draws `1.5k` and `.001`
draws `1m`. An empty box shows `?`. Text longer than 14 characters is cut to 14 and ends
in `…`, so an over-eager paste cannot blow out the drawing.

Which names a drawing may use depends on its page's input table (`Circuit::FIELDS` in
`src/pages/`). The keys in use:

| Key | Page | Meaning |
| --- | --- | --- |
| `frequency` | most calculators | the frequency box |
| `voltage` | most calculators | the input voltage box |
| `resistance` | RC, RL, XC, LCR, XLCR | the resistor box |
| `capacitance` | RC, XC, LCR, XLCR | the capacitor box |
| `inductance` | RL, XL, LCR, XLCR | the inductor box |
| `winding` | coupled, transformer | the winding count box |
| `ratio` | coupled, transformer | the turns-ratio box |
| `load` | LCR, XLCR | the load resistor box |
| `vdc` | supply | the DC output box |
| `esr` | supply | the capacitor ESR box |
| `diode` | supply | the diode drop box |
| `vcc`, `base`, `load`, `beta` | transistor | supply, base resistor, load resistor and current gain |
| `vin` | NPN switch, capacitor charge | the drive's high level, or the supply box |
| `vhigh` | PNP switch | the drive's high level |
| `vlow` | transistor | the drive's low level |
| `edge`, `ton`, `period` | transistor | pulse timing, worked out by the page |
| `stop` | transistor, capacitor | how long to simulate, worked out by the page |
| `v0` | capacitor charge | the capacitor's start voltage |
| `vd`, `vc0` | capacitor discharge | the supply and start voltage boxes |
| `diode_type` | supply | the diode dropdown: `Si`, `Ge` or `Schottky` |
| `source` | RC, RL, supply | the whole source label: human on screen, a `SIN 0 <Vamp> <Freq>` line when rolled |
| `voltage_kind` | most calculators | `RMS`, `Peak`, …, following the voltage box (no drawing uses it now that `{source}` carries the unit) |

Quiz and worksheet pages fill whatever key–value pairs the problem sheet lists, so a
drawing there may use any name its sheet defines. A test loads every drawing and fails if
a drawing shows a `{name}` its page does not supply, so a stray placeholder cannot reach
the screen; `schematic_tool -- check` runs the same rule per drawing, and
`schematic_tool -- render ... --value name=text` tries names without an app.

The source symbols show one `{source}` placeholder, and the page fills it two ways. The
text record is right-aligned beside the symbol (alignment 11), so the label keeps its
place whatever its width — the two on-screen lines and the longer rolled line both end at
the same spot. On
screen it reads like a person wrote it: the voltage with its volt and the kind's suffix
(`1V` for RMS — a bare V is RMS — `1Vpk`, `1Vpp`, `1Vavg`), and the frequency with Hz on
a line of its own. The sine shape is the symbol in the middle, so the text leaves the
waveform out, and the DC offset is zero, so it is left out too. QSPICE itself takes the
whole `SIN Voffset Vamp Freq` line positionally and the peak amplitude only, so the
app's **Roll .qsch** button fills the same placeholder with what QSPICE reads: `SIN 0
7.071068 1k`, the voltage back as the peak in volts whatever the box's unit. Rolling
substitutes on the raw bytes and re-parses the result, so a rolled file is the drawing
QSpice wrote, not a rebuild.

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
cargo run --bin schematic_tool -- reapply             # put the {placeholders} back
```

`check` loads each drawing the way the program does and prints every problem it finds; the
exit code is 1 if any drawing fails, so it can run before a commit. `render` writes one
drawing to SVG or PNG, with sample values from `--value name=text` (repeatable).

`reapply` puts the `{placeholders}` back after a QSpice re-export, which writes the files
out with `<val>` and the source defaults and so wipes them. It reads `placeholders.txt`
next to the drawings (`RC_LAB_SCHEMATICS`, else `assets/schematics`), where each drawing
lists rules of the form `locator | text`: the record whose line contains the locator gets
its quoted text replaced. A locator must match exactly one record and hold no quote, so
the manifest uses the record's position and size (`text (-670,100) 1 75`) — which a
re-export keeps — and never the text being replaced, which is what makes the rules work
twice in a row. After editing a drawing in QSpice, export it into the drawings folder and
run `reapply`; if you moved or resized the record a rule points at, update its locator.
