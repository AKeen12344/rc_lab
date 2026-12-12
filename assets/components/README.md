# Schematic artwork

This folder holds the component SVGs and the layout configs that the app assembles into
schematics. The files are compiled into the program, so an installed build needs no `assets/`
folder. While editing, set `RC_LAB_COMPONENTS` and `RC_LAB_SCHEMATICS` to real folders to use
them instead of the built-in copies without rebuilding.

## Files the RC high-pass layout expects

`rc_highpass.json` refers to these four files. Add them here:

| File             | Used for                          |
|------------------|-----------------------------------|
| `terminal.svg`   | Vin and Vout connection points    |
| `capacitor.svg`  | C1, series element                |
| `resistor.svg`   | R1, shunt element                 |
| `ground.svg`     | Ground symbol                     |

## Artwork conventions

1. The root `<svg>` needs a `viewBox` (or `width` and `height`).
2. Pins are the middle of each viewBox edge: `left`, `right`, `top`, `bottom`. Draw the
   component's leads so they touch those edge midpoints, with the lead running along the
   horizontal center line (for left/right) or vertical center line (for top/bottom).
3. Draw everything with `currentColor` for stroke and fill. The app replaces it with the
   theme's text color, so the part is visible on light and dark themes.
4. Use no hard-coded colors and no `<text>` that should change with input. Labels belong
   in the layout config.
5. Parts are drawn in their natural, unrotated orientation. The config rotates them.
   A pin name always refers to the unrotated frame (`left` of a 90° rotated part ends up
   at the top).
6. Artwork shared by several parts lives in one file and is stamped in with
   `<use href="circle.svg" x="48" y="32"/>`. The assembler inlines the named file's drawing,
   centered on (`x`, `y`); the fragment does not show when the file is previewed outside
   the program. The round meters and sources share `circle.svg` and one `symbol-*.svg`
   glyph each.

## Layout config (JSON)

```json
{
  "width": 420, "height": 300, "stroke": 2,
  "components": [
    { "id": "c1", "file": "capacitor.svg", "at": [140, 90], "rotate": 0, "scale": 1,
      "texts": [ { "at": [0, 52], "text": "{capacitance} µF", "role": "accent" } ] }
  ],
  "wires": [ { "from": "c1.right", "to": [260, 90], "via": [] } ],
  "junctions": [ [260, 90] ],
  "texts": [ { "at": [20, 276], "text": "f = {frequency} Hz", "anchor": "start", "role": "dim" } ]
}
```

- `at` on a component is its center on the canvas. `at` on a text inside a component is an
  offset from that center; top-level texts use absolute positions. `y` is the baseline.
- Wire ends are `"id.pin"` or an absolute `[x, y]`. Diagonal segments are routed
  horizontally first.
- `role` is `text`, `dim` or `accent`. `anchor` is `start`, `middle` or `end`.
- `{placeholders}` are replaced with what is currently typed on the page. Available on the
  RC page: `frequency`, `voltage`, `voltage_kind`, `resistance`, `capacitance`.
  Empty fields show `?`, and long entries are shortened.
- A bad pin name, unknown component id or missing file is reported when the schematic
  loads, and the page shows that message instead of the drawing.