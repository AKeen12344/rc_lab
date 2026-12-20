# Drawings

The QSpice schematic files (`.qsch`) the app shows next to the calculators, worksheets and
quizzes. Each file name here (for example `rc_lowpass.qsch`) is what the pages load; the
compiled-in copies are what an installed build uses. Text inside a drawing may hold
`{placeholders}` — see `assets/assets_README.md`.

`placeholders.txt` lists the placeholders each drawing shows, so
`schematic_tool -- reapply` can put them back after a QSpice re-export wipes them; the
format is described in `assets/assets_README.md`. When you add a drawing or move a text
record, add or move its rule there.
