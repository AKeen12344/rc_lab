# RC_LAB
## A collection of utilities for calculating, practicing, and quizzing lesson modules for Robotics.

Installation is only with compilation at the moment. 

Github repository is SHA-256
SHA-256 support was added in Git 2.30
VSCode GUI support for SHA-256 was added in 1.150

macOS Xcode users may not support this repo in GUI

For a copy of Git visit: https://git-scm.com/

'git clone <repository-url>.git' to clone this repository

---

Installing the Qspice circuit simulator is optional at the moment. 

A copy may be installed from: https://www.qorvo.com/design-hub/calculators-simulation/qspice

As of December 2026, Qspice is strictly 64 bit Windows only software.

---

For a Rust installation visit: https://rust-lang.org/tools/install/

macOS users may need to run 'xcode-select --install' or install Xcode for a full compilation environment

__This repo does not support distro specific Rust toolchains that deviate heavily from upstream__

Tested Rust requirements:
Rust 1.100
iced 0.14.0
serde 1.0
serde_json 1.0.157
rfd 0.18
open 5

The schematic drawings are assembled from the artwork and JSON layouts in `assets/`, which are compiled into the program. `cargo run --bin schematic_tool` is a live editor, checker and SVG exporter for those layouts (see [assets/assets_README.md](assets/assets_README.md)).

## Features

- Landing page with Practice, Quiz and Calculate navigation.
- Calculators for a first-order RC filter, a first-order RL filter (with optional winding resistance), a series LCR network, an AC-coupled DC-biased resistor network, and the resistor colour code.
- RC calculator: frequency (Hz), input voltage (V RMS), resistance (Ω) and capacitance (µF) in; cutoff frequency, gain (linear and dB), phase and output voltage out.
- Interactive logarithmic Bode magnitude and phase plots (wheel to zoom, drag to pan, double-click to reset).
- Practice pages with generated, graded questions, and problem sets that can be saved to and opened from CSV: see [problem_sets.md](problem_sets.md).
- Pure calculation modules, independent of Iced.
- Run any calculator circuit in QSPICE, with its waveform viewer (Windows).

## Run

```sh
cargo run --release
```

Run the tests:

```sh
cargo test
```

## Project structure

```text
src/
  main.rs         Iced app state, navigation and message routing
  lib.rs          Library half of the package (the schematic assembler)
  model/          Pure circuit maths: rc, rl, lcr, coupled, colorcode, units
  plot/           Interactive Bode plot: model.rs (what is evaluated), ticks.rs, canvas in mod.rs
  registry.rs     The one list of circuits (calculators, worksheets, menu tiles)
  schematic/      Builds schematic SVGs from component artwork and a JSON layout
                  (assets, config, svg, geometry); one implementation, used by the app
                  and by schematic_tool
  netlist.rs      SPICE netlists built from the calculator values
  simulator/      QSPICE link: protocol session, and the Windows message window
  qspice.rs       Detects a local QSPICE install
  ui.rs           Widgets shared by every page
  pages/          One *_page.rs module per screen (calculators, practice, problem sets, home)
  practice/       Pure practice logic: *_problem.rs generators, grading, CSV (csv.rs,
                  problem_set/ for the problem set file format)
  bin/            schematic_tool: live editor, checker and SVG export for the layouts
assets/
  components/     Component SVG artwork, see components/README.md (compiled in)
  schematics/     JSON schematic layouts (compiled in)
  assets_README.md
problem_sets.md   Problem set CSV format
```

Links: [assets/assets_README.md](assets/assets_README.md), [assets/components/README.md](assets/components/README.md), [problem_sets.md](problem_sets.md).

## Model and assumptions

The RC calculator is a passive first-order high-pass network by default: a series capacitor followed by a resistor to ground, with output measured across the resistor.

- `fc = 1 / (2πRC)`
- `|H| = ωRC / sqrt(1 + (ωRC)²)`
- `phase = 90° - atan(ωRC)`
- `Vout = Vin × |H|`

The frequency entry is the marker/operating frequency. The plotted sweep spans two decades below to two decades above the cutoff frequency. Voltage is interpreted as RMS. Capacitance is entered in microfarads.

## QSPICE integration

Each calculator page (RC, RL, LCR, AC+DC) has a **QSPICE** box with two buttons, **AC sweep** and **Waveform**. They build a SPICE netlist from the values currently typed on the page and run it in QSPICE, with QSPICE's own waveform viewer opening beside the app.

* **AC sweep**: the Bode response over the span the plot shows, with the source set to the entered voltage (RMS).
* **Waveform**: ten cycles of the entered frequency, as a sine of the entered voltage, so the viewer shows the circuit in the time domain.

Pressing a button again with new values reuses the open viewer. The viewer's own *Rerun*, *Abort*, pause and resume buttons work too.

This follows QSPICE's "Appendix I: Inter-Process Communication". The app plays the schematic-editor role: it starts `QSPICE64.exe -pipe -QUX -Op "<schematic>" -r "<waveform>" -hWnd=<window>` and pipes the netlist to it, then starts `QUX.exe -viewer <window> l,t,r,b "<waveform>" -simProcessID <pid>` once the waveform file has data, and exchanges window messages with both. By default the viewer is opened on the finished waveform file (as `QUX.exe "<waveform>"`), and each new run closes it and opens another. Set `RC_LAB_VIEWER_IPC=1` to start it with `-viewer` and the window messages instead (live rerun, abort, pause); that mode is still being debugged. Set `RC_LAB_QSPICE_LOG=<file>` to record every command line and message.

It needs Windows and a QSPICE install; elsewhere the buttons are disabled.

Where things are:

* `src/netlist.rs`: netlists for each circuit. Its tests solve every netlist as an AC circuit and check it against the calculator models, for every output type.
* `src/simulator/mod.rs`: the protocol (message numbers, command lines, the session state machine), tested with a fake operating system.
* `src/simulator/win.rs`: the Windows part: a hidden message window and the processes.

### Next implementation steps

* Overlay measured/simulated points on the analytical Bode curves (read the `.qraw` file).
* Replace the schematic placeholder with a circuit drawing.
* Implement Quiz pages.

## TODO:
* __Global__:
 * Simulation of circuits
   * Integration testing
 * Add graphing for e.g. filters
 * Built in Calculator?
* __AC module__:
  * Transformers
  * Capacitive Reactance -- Parallel & Series
  * Inductive Reactance -- Parallel & Series
   * With or without winding resistance
  * Power supplies
   * Types of rectification
     * None
     * Half Wave
     * Full Wave
     * Bridge
   * Filtered (likely incomplete)
     * None
     * Pi filtered
     * Full
  
Probably other than AC or DC module:
 * Relay
 * Transistor
 * Vacuum tube (bonus)

#### DC Module:
* Parallel Resistors
* Series Resistors
* Resistor Divider
* Series Parallel Resistor
* Potentiometer
* Wheatstone bridge
* Mesh analysis
* DC Diodes
* Capacitor charge (Tau, etc)

#### Quiz:
* Add quiz section
    * __Features__:
      * Mostly the same as practice
      * Countdown timer. Probably with negative time
      * No checking answers until everything is done
      * Possibly curated questions that are not in practice
     
#### Practice:
* Add in composite circuits, likely curated
* Optional timer for problems
