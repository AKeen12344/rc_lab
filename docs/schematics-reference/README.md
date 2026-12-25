# Schematic reference renders

Pictures of the first QSpice drawings, for reference.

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
