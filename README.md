# RC_LAB
## A collection of utilities for calculating, practicing, and quizzing lesson modules for Robotics.

Installation is only with compilation at the moment. 

Github repository is SHA-256
SHA-256 support was added in Git 2.30
VSCode GUI support for SHA-256 was added in 1.150

macOS Xcode users may not support this repo in GUI

For a copy of Git visit: https://git-scm.com/

'git clone --recurse-submodules <repository-url>.git' to clone this repository

The drawing renderer is a submodule. In a copy cloned without it, or after pulling a change to it, run `git submodule update --init`.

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

The schematic drawings are QSpice `.qsch` files in `assets/schematics/`, compiled into the program and rendered by [qs-viewer](https://github.com/AKeen12344/qs-viewer), a submodule in `vendor/qs-viewer`. `cargo run --bin schematic_tool` checks them and exports SVG/PNG; `cargo run --manifest-path vendor/qs-viewer/Cargo.toml` opens one in a window (see [assets/assets_README.md](assets/assets_README.md)).

## Features

- Landing page with Practice, Quiz and Calculate navigation.
- Calculators for a first-order RC filter, a first-order RL filter (with optional winding resistance), a series LCR network, an AC-coupled DC-biased resistor network, the reactance of a capacitor (XC) and of an inductor with winding resistance (XL), a power supply (half wave, center-tap full wave and bridge rectifiers fed by a transformer, with no filter or a capacitor, inductor, C-L-C or C-R-C Pi, or Zener regulator filter), a transistor switch (NPN low-side, or a draft PNP high-side), the resistor color code, and a capacitor charging or discharging through a resistor.
- RC calculator: frequency (Hz), input voltage (V RMS), resistance (Ω) and capacitance (µF) in; cutoff frequency, gain (linear and dB), phase and output voltage out.
- Interactive logarithmic Bode magnitude and phase plots (wheel to zoom, drag to pan, double-click to reset). The power supply page plots the secondary and rectified output against time instead, and the transistor page plots the drive and collector voltages. The time plots have the same controls, with a cursor that reads each trace.
- Practice pages with generated, graded questions (including XC and XL reactance, power supply, transistor switch and capacitor charge worksheets), and problem sets that can be saved to and opened from CSV: see [problem_sets.md](problem_sets.md).
- Quiz mode: choose which kinds of practice questions to be asked and how many (1 to 50), answer with nothing graded, then get a score, a letter grade (A 90%, B 80%, C 70%, D 60%) and the right answer to every box. The running timer is optional, but the total time and the time on each question are always kept and shown at the end, with the average per question. The Calculate pages are locked from the start of a quiz until it is finished or abandoned.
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
  model/          Pure circuit maths: rc, rl, lcr, coupled, reactance, supply, transistor, charge, colorcode, units
  plot/           Interactive plots: bode.rs, plane.rs, wave.rs (time domain), model.rs (what is evaluated), ticks.rs, shared bits in mod.rs
  registry.rs     The one list of circuits (calculators, worksheets, menu tiles)
  schematic/      Loads the QSpice drawings and renders them with the page's values
                  and theme; one implementation, used by the app and by schematic_tool
  netlist.rs      SPICE netlists built from the calculator values (analysis lines, and the
                  whole circuit where no drawing can be used)
  simulator/      QSPICE link: protocol session, and the Windows message window
  qspice.rs       Detects a local QSPICE install
  ui.rs           Widgets shared by every page
  pages/          One *_page.rs module per screen (calculators, practice, problem sets, home)
  practice/       Pure practice logic: *_problem.rs generators, grading, CSV (csv.rs,
                  problem_set/ for the problem set file format)
  bin/            schematic_tool: drawing checker and SVG/PNG export
vendor/
  qs-viewer/      Submodule: QSpice file reader, renderer and viewer
assets/
  components/     Component SVG artwork, see components/README.md (compiled in)
  schematics/     QSpice .qsch drawings (compiled in)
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

### Reactance (XC and XL)

* Capacitor: `Xc = 1 / (2πfC)`, `Z = -jXc`, `I = V / Xc`, `Q = V × I`. The current leads the voltage by 90°.
* Inductor: `XL = 2πfL`, with the winding resistance Rw in series: `Z = Rw + jXL`, `|Z| = sqrt(Rw² + XL²)`, phase = `atan(XL / Rw)`, `Q factor = XL / Rw`, `P = I²Rw`, `Q = I²XL`. With Rw = 0 the coil is ideal (phase 90°).
* The plot shows `|Z|` in dB re 1 Ω (dBΩ) and the phase of Z. A capacitor falls 20 dB per decade, an inductor rises 20 dB per decade once XL is above Rw; the XL plot marks the corner where XL = Rw.
* The worksheets ask for X, current and power at one frequency, the frequency and the component value that give a target reactance (XL also: where XL = Rw), and a grid of octaves or decades from f0 that rewards using Xc ∝ 1/f and XL ∝ f.

### Capacitor networks

The Caps calculator and worksheet handle four wirings. Series and Parallel take two to six capacitors, and the Add and Remove buttons change the count (a box you remove keeps its value for when you add it back).

* Series: `1/Ceq = Σ 1/Ci`; the source divides as `Vi = V × Ceq / Ci`, so the smallest capacitor drops the most.
* Parallel: `Ceq = Σ Ci`; every part sees the whole voltage and the branch currents add.
* Series-parallel (pair + C3): C1 and C2 in series, that pair in parallel with C3. Always three parts.
* Series-parallel (C1 + bank): C1 in series with a parallel bank C2 … Cn, three to six parts. The bank is one capacitor `Cb = C2 + … + Cn`, so `Ceq = C1·Cb / (C1 + Cb)` and C1 and the bank share the source by charge.

The results list `Xc`, `Z`, the current, the reactive power, and the voltage across and current through every part. The worksheets use two to four capacitors. They ask for the equivalent and the reactance at one frequency, the voltage sharing (the branch currents for Parallel), the last capacitor value that gives a target equivalent, and a grid of octaves or decades. To allow more than six capacitors, raise `MAX_CAPS` in `src/model/capnet.rs` and add the matching `cap_series_N.qsch`, `cap_parallel_N.qsch` and `cap_bank_N.qsch` drawings.

### Inductor networks

The Inds calculator and worksheet have the same four wirings and the same Add and Remove buttons, with the rules the other way round (two to six inductors for Series and Parallel, three to six for the bank; the pair + L3 network is always three).

* Series: `Leq = Σ Li`; the source divides in proportion to inductance, `Vi = V × Li / Leq`.
* Parallel: `1/Leq = Σ 1/Li`; every part sees the whole voltage and the branch currents add.
* Series-parallel (pair + L3): L1 and L2 in series, that pair in parallel with L3.
* Series-parallel (L1 + bank): L1 in series with a parallel bank L2 … Ln: `Leq = L1 + Lb` with `1/Lb = 1/L2 + … + 1/Ln`; L1 and the bank divide the source in proportion to inductance.

The worksheets use two to four inductors and ask the same questions as the capacitor ones. To allow more than six, raise `MAX_INDS` in `src/model/indnet.rs` and add the matching `ind_series_N.qsch`, `ind_parallel_N.qsch` and `ind_bank_N.qsch` drawings.

## QSPICE integration

Each calculator page (RC, RL, LCR, AC+DC) has a **QSPICE** box with two buttons, **AC sweep** and **Waveform**. They run the values currently typed on the page in QSPICE, with QSPICE's own waveform viewer opening beside the app.

Where the page's drawing shows the whole circuit, QSPICE makes the netlist from it: the app fills in the drawing and runs `QUX.exe -Netlist`, then adds its own analysis and plot lines. That covers the RC filters, the transistor switch, and the RL low-pass with 0 Ω winding resistance. Other circuits, or a failed netlisting, use the netlist in `netlist.rs`. A line under the buttons says which was used.

* **AC sweep**: the Bode response over the span the plot shows, with the source set to the entered voltage (RMS).
* **Waveform**: ten cycles of the entered frequency, as a sine of the entered voltage, so the viewer shows the circuit in the time domain.

On the XC and XL pages the part sits across the source and `Vout` is the voltage across a 1 mΩ current-sense resistor to ground, so **1 mV on `Vout` is 1 A through the part**.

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

## TODO:
* __Global__:
 * Simulation of circuits
   * Integration testing
 * Add graphing for e.g. filters
 * Built in Calculator?
* __AC module__:
  * Transformers
  * Power supplies (done: half wave, center-tap and bridge rectifiers with capacitor, inductor, C-L-C and C-R-C Pi and Zener filters). Still to do: other regulator stages and real parts (transformer and choke winding resistance, Zener impedance).
  * Capacitive Reactance -- Parallel & Series (done: see Capacitor networks)
  * Inductive Reactance -- Parallel & Series (done: see Inductor networks)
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
* Capacitor charge (Tau, etc): done, see the CHARGE calculator (charge and discharge) and worksheet

#### Quiz:
* Quiz mode is in (see Features). A question is one section of a generated practice worksheet, scored per answer box.
    * __Still to do__:
      * Resistor color code questions (that practice page is not a worksheet)
      * Countdown timer with a time limit, instead of the stopwatch
      * Possibly curated questions that are not in practice
      * Grid sections (octave and decade tables) are never asked
     
#### Practice:
* Add in composite circuits, likely curated
* Optional timer for problems
