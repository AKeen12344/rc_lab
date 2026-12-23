# Drawings

The QSpice schematic files (`.qsch`) the app shows next to the calculators, worksheets and
quizzes. Each file name here (for example `rc_lowpass.qsch`) is what the pages load; the
compiled-in copies are what an installed build uses. Text inside a drawing may hold
`{placeholders}` — see `assets/assets_README.md`.

`placeholders.txt` lists the placeholders each drawing shows, so
`schematic_tool -- reapply` can put them back after a QSpice re-export wipes them; the
format is described in `assets/assets_README.md`. When you add a drawing or move a text
record, add or move its rule there.

## Parts left as QSPICE saves them

A value left as `<val>`, or a source left as `SIN Vdc Vamp Freq`, needs no editing: the program
fills it by the part's name (`C2` takes the `C2` box, `V1` the source). Where a name does not
match its box, the page lists it in `part_keys`. Netlisting from a drawing also needs a net
named `Vout`; without one the program's own netlist is run.
