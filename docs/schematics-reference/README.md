# Schematic reference renders

Pictures of every schematic the app has shipped, for recreating them in QSpice.

## `qsch-drawings/` — the QSpice drawings

The four `.qsch` drawings as they came from QSpice, before any placeholder work.
Rendered with this branch's `schematic_tool` at 300 dpi, from the commits that
added them:

| File | Source commit |
| --- | --- |
| `rc_highpass.png` | `1d9a4c4` (Redid rc high, low) |
| `rc_lowpass.png` | `1d9a4c4` (Redid rc high, low) |
| `rl_lowpass.png` | `5a6ebd8` (added sample qsch files) |
| `supply_half.png` | `5a6ebd8` (added sample qsch files) |

The text is the original template text (`SIN Vdc Vamp Freq`, `Turns=0.05 1`,
…), not the `{placeholders}` the app fills in. To re-render after an edit:

    RC_LAB_SCHEMATICS=<folder with the .qsch> \
      cargo run --bin schematic_tool -- render <name>.qsch -o out.png --dpi 300

## `main-layouts/` — the JSON layouts on main

All 47 layouts the app draws today, rendered from `main` (`0e99f5d`) with
main's own assembler, so they are exactly what the program shows:

    cargo run --bin schematic_tool -- render <name>.json -o out.svg   # on main

then rasterized at 2×. The `{names}` are filled with the tool's sample values
(`frequency` 1k, `voltage` 1 RMS, `resistance` 100, …), not real worksheet
values.
