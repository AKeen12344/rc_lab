# Problem sets (CSV)

**Calculate → Problem sets** (at the top of the menu) opens, makes and saves batches of problems. It is locked while a quiz is being answered. A set is a plain CSV file, so it
opens in Excel, Numbers, Google Sheets or Notepad.

## What you can do

| Button | What it does |
|---|---|
| Open a file… | Loads a set. Every problem is shown with any answers already in the file, graded. |
| Make | Makes 5 to 50 new problems: one circuit, or each circuit in turn. |
| Save: To solve | The givens and empty answer cells. Hand this out. |
| Save: With my answers | The same, with what you typed and a Result column (correct / wrong / not a number). |
| Save: Answer key | The givens, empty answer cells and the right answers. |

A student can fill in the **Your answer** column in Excel, save, and open the file in the program
to see it graded. Answers follow the same rules as the boxes: numbers with SI prefixes
(`4.7k`, `100n`), in base units when bare, and colors by name for the color-code bands.

## The columns

```
Problem,Circuit,Section,Item,Given,Your answer,Unit,Result,Answer key
```

Only **Problem, Circuit, Item and Given** are needed to write a set by hand. Column names are
matched loosely (case, spaces and a few synonyms such as `Value`, `Answer`, `Units`).
`Result` and `Answer key` are for people; the program ignores them when it reads a file.

* **Problem**: a number or any label. Rows with the same label are one problem. A blank cell
  means "same as the row above".
* **Circuit**: `RC`, `RL`, `LCR`, `AC+DC` or `Color code`. Blank means "same as above".
* **Section**: `Given` for the values that set the problem up. Every other section is a
  question. Leave Section out and a row with a Given value is a given.
* **Given**: the value. Put the prefix in the **Unit** column (`4.7` and `kΩ`) or in the value
  itself (`4.7k`, `4.7kΩ`, `4700`). `?` for Ω, which Excel's plain CSV writes, is understood.
* Rows whose first cell starts with `#` are comments. Blank rows are ignored.
* Commas, semicolons or tabs may separate the columns, whichever your spreadsheet saves.
  UTF-8, UTF-16 ("Unicode Text") and Excel's plain "CSV (Comma delimited)" files all open.

## Givens

Names are matched loosely too (`R`, `Resistance`; `Vin`, `Vin (RMS)`; `f`, `Frequency`).

| Circuit | Givens |
|---|---|
| RC | Filter (Low-pass or High-pass), R, C, Vin (RMS), Frequency, Grid |
| RL | Filter, R, L, Rw, Vin (RMS), Frequency, Grid |
| LCR | Filter (Band-pass, Low-pass, High-pass or Band-stop), R, L, Rw, C, Vin (RMS), Frequency, Grid |
| AC+DC | V2 (DC), Vin (RMS), R1, R2, R3, R4, R5, C1, C2, Frequency, Grid |
| Color code | Resistor A bands (four colors, such as `Yellow Violet Red Gold`), Resistor B value, Resistor B tolerance (%) |

* **Frequency** is the one used by the "AT f" questions.
* **Grid** is `octaves` or `decades`, and is optional (octaves).
* RL needs a winding resistance Rw above zero for a high-pass; the questions ask for the DC gain.
* A color-code value is shown in four bands, which hold two digits. A third digit is rounded, and
  the program says so. Tolerance must be one of 0.05, 0.1, 0.25, 0.5, 1, 2, 5 or 10.

## Smallest useful file

```
Problem,Circuit,Item,Given,Unit
1,RC,Filter,Low-pass,
1,RC,R,4.7,kΩ
1,RC,C,100,nF
1,RC,Vin (RMS),5,V
1,RC,Frequency,1.2,kHz
```

## When a file will not open

The program checks the whole file and lists **every** problem at once, with its row number, then
leaves the set you were working on alone. Things it skips but still opens the file for (an item it
does not know, an answer for a question that is not there) are listed too.

## Where the code is

* `practice/csv.rs`: reading and writing CSV (quotes, BOM, delimiters, encodings).
* `practice/problem_set/`: everything else about the file format, one module per concern:
  * `circuits/`: one file per circuit (givens, parsing, questions); `circuits/mod.rs` lists them
    and makes `Circuit` and `Problem` from that list.
  * `entry.rs`: a problem plus what was typed (`Entry`, `Line`, `Kind`) and `generate`.
  * `matching.rs`: the loose-matching rules for names, numbers, units and spreadsheet-safe cells.
  * `import.rs`: grouping rows into problems and collecting every issue (`import`, `Issue`).
  * `parse.rs`: reading givens, and the item aliases that circuits share.
  * `export.rs`: writing a set blank, with answers, or with the key (`export`, `Export`).
* `pages/set_page.rs`: the page. Each problem is drawn and graded by the usual
  `worksheet_page` and `color_practice_page` pages.
