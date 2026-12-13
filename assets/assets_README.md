# Schematic assets

The drawings next to the calculators and practice questions are assembled at run time from
two kinds of file:

```
assets/
├── README.md             this file
├── components/           the parts: one small SVG each (terminal.svg, resistor.svg, ...)
└── schematics/           the layouts: one JSON per drawing (rc\_lowpass.json, ...)
```

A **layout** (JSON) says which parts to use, where to put them, how to wire them and what
text to write. A **component** (SVG) is the artwork for one part. The program reads the
layout, loads the parts it names, and builds one SVG in the current theme's colors.

`src/schematic.rs` does the assembly. `schematic\_tool.py` repeats the same steps so you can
edit and preview without building the program (see [The editing tool](#the-editing-tool)).

## Layouts the program uses

|Layout file|Used by|
|-|-|
|`rc\_lowpass.json`, `rc\_highpass.json`|RC calculator and practice|
|`rl\_lowpass.json`, `rl\_highpass.json`|RL calculator and practice|
|`lcr\_bandpass.json`, `lcr\_lowpass.json`, `lcr\_highpass.json`, `lcr\_bandstop.json`|LCR calculator and practice|
|`coupled.json`|AC+DC calculator and practice|
|`xc.json`|XC (capacitive reactance) calculator and practice|
|`xl.json`|XL (inductive reactance) calculator and practice|

## Layout JSON

```json
{
  "width": 600, "height": 240,
  "stroke": 2,
  "pin\_inset": 0,
  "components": \[
    { "id": "r", "file": "resistor.svg", "at": \[230, 100],
      "texts": \[ { "at": \[0, -26], "text": "R = {resistance} Ω" } ] },
    { "id": "c", "file": "capacitor.svg", "at": \[380, 170], "rotate": 90 }
  ],
  "wires": \[
    { "from": "r.right", "to": "c.left", "via": \[\[380, 100]] }
  ],
  "junctions": \[ \[380, 100] ],
  "texts": \[ { "at": \[300, 220], "text": "f = {frequency} Hz", "size": 16 } ]
}
```

The canvas runs from `\[0, 0]` at the top left to `\[width, height]` at the bottom right,
with **y increasing downwards**. Every object rejects keys it does not know, so a typo (say
`"rotation"` for `"rotate"`) is an error, not something silently ignored.

### Top level

|Key|Required|Meaning|
|-|-|-|
|`width`, `height`|yes|Canvas size. Must be greater than zero.|
|`stroke`|no (2)|Wire thickness. Junction dots scale with it.|
|`pin\_inset`|no (0)|Default for every component; see [Pins](#pins).|
|`components`|no|The parts.|
|`wires`|no|Lines between pins or points.|
|`junctions`|no|Filled dots where wires meet. Each is a pin name or `\[x, y]`.|
|`texts`|no|Free text at absolute positions.|

### `components`

|Key|Required|Meaning|
|-|-|-|
|`id`|yes|Unique name, used by wires (`"r.left"`).|
|`file`|yes|SVG file name, looked up in `components/`, then in `schematics/`.|
|`at`|yes|`\[x, y]` of the part's **center** on the canvas.|
|`rotate`|no (0)|Clockwise degrees. Use multiples of 90.|
|`scale`|no (1)|Size multiplier, greater than zero.|
|`pin\_inset`|no|Overrides the layout's `pin\_inset` for this part.|
|`texts`|no|Text placed **relative to the part's center**.|

### `texts` (in a component, or at the top level)

|Key|Required|Meaning|
|-|-|-|
|`at`|yes|`\[x, y]`. Absolute at the top level, an offset from the part's center inside a component. `y` is the text baseline.|
|`text`|yes|The words. `{name}` is replaced by a value from the page; see [Placeholders](#placeholders).|
|`size`|no (14)|Font size.|
|`anchor`|no (`middle`)|`start`, `middle` or `end`: which part of the text sits at `x`.|
|`role`|no (`text`)|`text` (normal), `dim` (65% opacity) or `accent` (the theme's highlight color).|

Text is never rotated, even inside a rotated component.

### `wires`

|Key|Required|Meaning|
|-|-|-|
|`from`, `to`|yes|An end: either `"id.pin"` or an absolute `\[x, y]`.|
|`via`|no|Extra `\[x, y]` points to pass through.|

Wires only run horizontally and vertically. A segment that would be diagonal is drawn
horizontal first, then vertical, with a corner. Wires are drawn **under** the parts, so a
lead covers the end of the wire.

### Pins

A part has four connection points, named in its own, unrotated frame:

|Pin|Where|
|-|-|
|`left`, `right`|the middle of the left and right edges of the part's `viewBox`|
|`top`, `bottom`|the middle of the top and bottom edges|

When a part is rotated or scaled its pins move with it. Rotate a resistor 90° and its
`left` pin ends up at the top.

**Pins sit on the viewBox edge, not where the drawn lead ends.** If a part's leads stop short
of its edge, wires will stop short of the visible lead. Set `pin\_inset` to the gap, in the
part's own units. For example, `terminal.svg` is 96 wide but its leads run from x = 8 to
x = 88, so its pins are 8 units inside:

```json
{ "id": "vin", "file": "terminal.svg", "at": \[60, 100], "pin\_inset": 8 }
```

If you draw every part so its leads touch the viewBox edge, you never need `pin\_inset`.

## Component SVGs

* The root `<svg>` needs a `viewBox` (or `width` and `height`). That box is the part's size.
Keep it tight around the part, and put the leads' ends on the middle of the edges.
* **Colors follow the theme.** `currentColor`, black and near-black (`#000` up to about
`#505050`) become the theme's text color. White and near-white (`#f0f0f0` and up) become
the theme's background color, which is useful for knock-out fills. Every other color is
left as drawn, so it does not change between light and dark themes.
* Every part is drawn inside a group whose `fill` is the text color. **A shape with no
`fill` attribute is filled solid.** Give outlines `fill="none"` (or `fill:none` in the CSS).
* `<style>` blocks are fine. Each part's CSS is scoped to that part, so
`circle { fill: none }` cannot leak onto wires or onto other parts.
* **Parts can share artwork.** A component may stamp another component file with
`<use href="circle.svg" x="48" y="32"/>`: the named file's drawing is inlined with its
center at (`x`, `y`), before theming and style scoping, so shared fragments follow the
theme like any other artwork. The round meters and sources all stamp `circle.svg` plus one
`symbol-*.svg` glyph this way. Includes may nest; a circular include is an error. Because
the inlining happens in the assembler, an included fragment does not show when the file is
opened on its own in a browser or Inkscape.
* Put text in the layout JSON, not in the SVG, so it follows the theme and can hold
placeholders.
* Saved from Inkscape? That works. Inkscape's extra `sodipodi:` and `inkscape:` data is carried
through. File → Save As → **Plain SVG** produces a cleaner file if you want one.

## Placeholders

`{name}` in a text is replaced with what is currently on the page: the number as typed, in
the input box's own unit, cut to 14 characters (longer text ends in `…`). An empty box
shows `?`. The page does not add units, so write them in the layout (`{inductance} mH`).

Which names a layout may use depends on its page's input table (`Circuit::FIELDS` in
`src/pages/`), plus `voltage\_kind`, which is `RMS`, `Peak` or the like, to follow the voltage
box. A unit test loads every drawing and fails if a layout uses a name its page does not
supply, so a stray `{name}` cannot reach the screen.

## The editing tool

```
cargo run --bin schematic\_tool                    live editor and preview in your browser
cargo run --bin schematic\_tool -- serve rc\_lowpass.json
cargo run --bin schematic\_tool -- check              check every layout
cargo run --bin schematic\_tool -- check rc\_lowpass.json lcr\_bandpass.json
cargo run --bin schematic\_tool -- render rc\_lowpass.json --theme "Nord" -o out.svg
```

It is part of this Rust project and uses the same assembler as the program, so the preview
is the program's own drawing. Run it from anywhere inside the repository; it edits the files
in `assets/`. `--schematics DIR` and `--components DIR` (before the command) point it elsewhere.
Rebuild the program after editing: the artwork is compiled in.

### Live editor (`serve`, the default)

It starts a small web server on your own computer (`127.0.0.1`, never reachable from other
machines) and opens your browser. Press Ctrl+C in the terminal to stop it.

* **Left:** the layout's JSON. The drawing on the right updates as you type, before you save.
**Save** (or Ctrl+S) writes the file. Invalid JSON is refused, so a half-typed edit never
overwrites a good file.
* **Right:** the drawing, in any of the 22 themes, using the exact colors the program gets.
If the JSON has errors the last good drawing stays and the problems are listed under the
editor.
* **Placeholder boxes** above the drawing hold sample values (for example `resistance`).
Change them to see how longer values fit.
* **grid + pins** draws a 50-unit grid and every pin (`id.left`, `id.top`, ...) so you can
see exactly where wires will attach. This is only an aid; the program does not draw it.
* **Click the drawing** to copy that position as `\[x, y]`, ready to paste into an `at` or `via`.
* The strip at the bottom lists the available parts and their sizes.
* **Editing in your own editor works too.** The tool watches both folders. When you save a
layout or a component SVG elsewhere, the drawing refreshes within a second. (If you also
have unsaved edits in the browser, it tells you instead of overwriting them.)

### `check`

Loads each layout the way the program does and prints every problem it finds: unknown keys,
missing component files, duplicate ids, pins that do not exist, bad numbers. The program
stops at the first problem; this lists them all. It also warns about parts rotated by something other than a multiple of 90°. The exit
code is 1 if any layout has an error, so it can run before a commit.

### `render`

Writes one layout to a plain SVG file, using sample values. `--theme "Name"` picks the
colors, `--value name=text` overrides a placeholder (repeatable), and `--overlay` adds the
grid and pins.

### Folders and options

The tool looks for `components/` and `schematics/` beside itself. Point it elsewhere with
`--components DIR` and `--schematics DIR`, or the environment variables `RC\_LAB\_COMPONENTS`
and `RC\_LAB\_SCHEMATICS`, which the program reads as well.

## When a drawing does not appear

1. **Nothing at all, and no message.** The assembled SVG was not valid XML, and the program
cannot say so. Run `check`, then look for a component SVG that was saved by another
program with unusual content. `render` writes the file so you can open it in a browser,
which does report XML errors.
2. **Red error text in the drawing area.** The layout could not load. The message names the
file or the key. `check` shows all of them.
3. **A literal `{name}` on screen.** The page does not supply that placeholder. Check the
spelling against the table above.
4. **Wires stop short of a part's lead.** Set `pin\_inset` (see [Pins](#pins)).
5. **A part is black on black, or white on white.** Its colors were not near-black or
near-white, so they were not recolored. Use `currentColor`.
6. **A shape is a solid blob.** It needs `fill="none"`.

