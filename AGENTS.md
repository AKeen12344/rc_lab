# AGENTS.md

Guidance for AI coding agents (and people) working in this repository. See `README.md` for
what the program does and how to build it for the first time.

## What this is

RC Filter Lab: a Rust desktop app (Iced 0.14, crate `rc_filter_lab`) for a robotics course.
It has calculators (RC, RL, LCR, AC+DC, XC, XL, XLCR, capacitor and inductor networks,
transformer, power supply, transistor switch, capacitor charge and discharge, resistor color
code), generated and graded practice worksheets, and quizzes.
It can also run a calculator's circuit in QSPICE (Windows only).

## Commands

Run these before every commit. CI runs the same four and fails on any warning
(`RUSTFLAGS=-D warnings`).

```sh
cargo fmt --all -- --check                  # max_width = 100 (rustfmt.toml)
cargo clippy --all-targets -- -D warnings   # Ubuntu and Windows in CI
cargo test --all-targets                    # Ubuntu, Windows and macOS in CI
cargo run --bin schematic_tool -- check     # every schematic drawing must load
cargo run --release                         # the app
```

`cargo fmt --all` fixes formatting. The schematic tool renders a drawing to SVG or PNG:
`schematic_tool render FILE.qsch --theme Light --value c1=1u -o out.svg`. `cargo run --manifest-path vendor/qs-viewer/Cargo.toml`
opens a `.qsch` or `.qsym` file in a window (open, export, pan and zoom).

## Layout

| Path | What lives there |
| --- | --- |
| `src/lib.rs` | The library: `model`, `practice`, `drawings` and `schematic`. None of them can use the app (`pages`, `ui`, `plot`, `registry`); the compiler enforces it. |
| `src/model/` | Pure electrical maths: no Iced, no plotting. One module per circuit family (`rc`, `rl`, `lcr`, `reactance`, `capnet`, `indnet`, `transformer`, `supply`, `transistor`, `charge`, ...). `units.rs` parses and formats SI prefixes and voltage kinds (`si`). |
| `src/drawings.rs` | Which drawing and subtitle each circuit uses, shared by its page and its worksheet. |
| `src/plot/` | The canvas plots. `bode.rs` is the Bode magnitude and phase plot, `plane.rs` the impedance plane, `wave.rs` the voltage-against-time plot. All three have a cursor or readout, zoom and pan; `input.rs` reads the mouse for them and `mod.rs` holds what else they share. `model.rs` is the `Model` enum (`Copy`) that says what to draw. |
| `src/pages/` | Screens. `calc_page/` is the generic calculator page; every `*_page.rs` calculator only describes its fields and results. `worksheet_page.rs` shows practice worksheets. `quiz_page.rs` is the quiz (setup, answering, results); while one is being answered, `App::calculate_locked` makes `main.rs` refuse navigation to the Calculate pages. |
| `src/practice/` | Worksheet generators (`*_problem.rs`), the shared helpers in `mod.rs`, and `problem_set/` (CSV import and export, see `problem_sets.md`). `worksheet_id.rs` lists the worksheets. `quiz.rs` is the quiz engine: it cuts one row section out of generated worksheets, then scores and times them. |
| `src/registry.rs` | The one list of calculators and worksheets. |
| `src/netlist.rs` | SPICE decks for QSPICE, plus a tiny test-only solver (R, C, L and V only). |
| `src/simulator/netlister.rs` | Has QSPICE netlist the filled-in drawing (`QUX.exe -Netlist`), falling back to the deck above. A page says when its drawing is incomplete with `Circuit::drawing_gap`. |
| `src/schematic/` | Loads the QSpice drawings (`assets/schematics/*.qsch`) and renders them with the page's values and theme. |
| `vendor/qs-viewer/` | A submodule (its own repository). The QSpice file reader and renderer: parse, scene, SVG/PNG export, the embedded font, and the iced viewer component. |
| `assets/` | The QSpice drawings. See `assets/assets_README.md`. |

## Conventions

- **Model code stays pure.** Put maths in `src/model/` with unit tests next to it. Pages
  and plots call it; it never imports Iced.
- **Ideal reactive networks are pure reactance.** Current leads by 90° in capacitor
  networks and lags by 90° in inductor networks. Tests check KVL and KCL, and check the
  SPICE netlist against the model for every topology and part count.
- **US English spelling** in code, comments, docs and user-visible text (color, center,
  canceled, modeled). Legacy input aliases such as `colour` and `grey` are accepted on import
  on purpose; keep them.
- **No `unwrap` on user input.** Bad text is reported through the page's error line.
- Comments say why, not what. Keep functions small enough that clippy's
  `cognitive-complexity-threshold = 40` and `too-many-arguments-threshold = 8` stay quiet.
- Don't add `#[allow(...)]` to silence clippy; fix the code.

## Recipes

### Add a calculator

1. Write the maths in `src/model/<name>.rs`, with tests.
2. Add `src/pages/<name>_page.rs` implementing `Circuit` (see `caps_page.rs` for a small
   one): a `FIELDS` table, `OUTPUTS`, `build`, `operating_point`, `model`, `netlist` and
   `result_lines`. The field table drives the inputs, the schematic placeholders and the
   defaults.
3. Add a `Model` variant in `src/plot/model.rs` and a netlist in `src/netlist.rs`.
   A page with no Bode curve returns `None` from `model` and can set `WAVEFORM = true` and
   `waveform` to plot time-domain traces instead (`supply_page.rs`), and `AC_SWEEP = false` to
   hide the AC sweep button when the sweep means nothing. An output made of two choices
   (the supply page's rectifier and filter) lists every combination in `OUTPUTS`, offers one
   dropdown each through `pickers`, and hides unused inputs with `shows_field`.
4. Add a QSpice drawing in `assets/schematics/` and list the page in `calculators!` in
   `src/registry.rs`. `main.rs` does not change.

### Add a practice worksheet

Add `src/practice/<name>_problem.rs` with `setup(rng)` and `sheet(&setup)`, then one line in
`src/practice/worksheet_id.rs` (the tests walk that list) and one in `worksheets!` in
`src/registry.rs`. Every worksheet needs a calculator of the same name. A drawing and
subtitle the calculator page also uses belong in `src/drawings.rs`. A question
label is at most 13 characters (a test enforces it) and its answer is looked up with
`answer_of(label)`, so labels in one worksheet must be unique.

### Add a circuit to problem sets

Implement `SetProblem` for the worksheet's `Setup` in a new file in
`src/practice/problem_set/circuits/`, then add one line to `circuits!` in its `mod.rs`.
Add its givens to the table in `problem_sets.md`.

### Networks with an adjustable number of parts

`capnet.rs` and `indnet.rs` hold up to `MAX_CAPS` / `MAX_INDS` (6) parts in a fixed-size
array, so `Model` stays `Copy`. The calculator framework supports this through three
optional `Circuit` hooks: `part_limits` (min, max, start; shows the Add and Remove
buttons), `used_fields` (how many input boxes are shown) and `schematic_for` (the drawing
for a part count). Hidden boxes keep their text but are not parsed.

Raising the maximum means adding drawings: `cap_series_N.qsch`, `cap_parallel_N.qsch` and
`cap_bank_N.qsch` (and the `ind_` equivalents) for every count, or the `healthy` test in
`calc_page/` fails. Two of the four wirings have a fixed size on purpose: pair + C3 is
always three parts.

### Schematics

Each drawing is a QSpice `.qsch` file in `assets/schematics/`, compiled into the program.
Its text can hold `{placeholders}` filled from the page's field keys plus extras the page
supplies, and QSPICE's own stand-ins (`<val>`, `SIN Vdc Vamp Freq`) are filled by the part's
name (`src/schematic/parts.rs`). See `assets/assets_README.md`. On screen, labels that
follow the inputs are hidden; a rolled file has them filled in.

`Schematic::load` finds a file by name. `RC_LAB_SCHEMATICS` points the program at a real
folder while editing, instead of the compiled-in copy. After changing a drawing,
`touch src/schematic/mod.rs` if the build does not pick it up, run `schematic_tool check`
and look at a render: a passing check does not mean the drawing is readable.

## Gotchas

- `calc_page/` is generic over `Circuit`. A new method on the trait needs a default, or
  every page breaks.
- Reactance and network plots show |Z| in dB re 1 Ω (dBΩ), centered on the frequency where
  the reactance is 1 kΩ.
- The QSPICE decks measure current with a 1 mΩ sense resistor, so 1 mV on `Vout` means
  1 A. At very low reactance it shifts the phase slightly; tests allow 0.5°.
- The README documents a SHA-256 Git repository. Some GUI Git clients do not support it.

## Git

- Work on a branch and open a pull request; do not commit to `main`.
- Keep a refactor (a pure move of code) in its own commit, separate from behavior changes.
- `vendor/qs-viewer` is a submodule. Change drawing or rendering code in the qs-viewer repository,
  then commit the new submodule revision here. It is a submodule and not a Cargo Git dependency
  because Cargo cannot fetch SHA-256 repositories.
