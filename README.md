# RC_LAB
## A collection of utilities for calculating, practicing, and quizzing lesson modules for Robotics.

Installation is only with compilation at the moment. 

Github repository is SHA-256. Minimum version is Git 2.30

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

schematic_tool.py in assets/ is for editing the custom JSON format used for rendering schematic diagrams.

## Features

- Landing page with Practice, Quiz and Calculate navigation.
- Calculators for a first-order RC filter, a first-order RL filter (with optional winding resistance), a series LCR network, an AC-coupled DC-biased resistor network, and the resistor colour code.
- RC calculator: frequency (Hz), input voltage (V RMS), resistance (Ω) and capacitance (µF) in; cutoff frequency, gain (linear and dB), phase and output voltage out.
- Interactive logarithmic Bode magnitude and phase plots (wheel to zoom, drag to pan, double-click to reset).
- Practice pages with generated, graded questions, and problem sets that can be saved to and opened from CSV: see [problem_sets.md](problem_sets.md).
- Pure calculation modules, independent of Iced.
- Optional Berkeley-socket TCP simulator bridge client.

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
  calculator.rs   Pure RC filter mathematics and validation
  rl.rs           Pure RL filter model
  lcr.rs          Pure series LCR model
  coupled.rs      Pure AC-coupled, DC-biased network model
  colorcode.rs    Four-band resistor colour code
  units.rs        Voltage representations and number parsing
  plot.rs         Interactive Bode plot (canvas)
  schematic.rs    Builds schematic SVGs from component artwork and a JSON layout
  simulator.rs    Optional TCP socket transport for external simulator data
  qspice.rs       Detects a local QSPICE install
  ui.rs           Widgets shared by every page
  pages/          One module per screen (calculators, practice, problem sets, home)
  practice/       Pure practice logic: generators, grading, CSV problem sets
assets/
  components/     Component SVG artwork, see components/README.md
  schematics/     JSON schematic layouts
  schematic_tool.py   Editor for the schematic JSON format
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

## External simulator integration

`simulator.rs` uses `std::net::TcpStream` (the operating system's Berkeley-socket interface) and a newline-delimited JSON protocol. This is an adapter contract, not a claim that QSPICE natively listens on this protocol.

A local bridge should:
1. Listen on a TCP address such as `127.0.0.1:5555`.
2. Read one JSON request per line.
3. Run the simulator's AC analysis using the supplied R and C values.
4. Return one JSON response line containing frequency, gain in dB, and phase in degrees.

Example request:

```json
{
  "command": "ac_sweep",
  "frequency_start_hz": 1.0,
  "frequency_stop_hz": 100000.0,
  "points_per_decade": 100,
  "resistance_ohm": 1000.0,
  "capacitance_f": 0.0001,
  "input_voltage_rms": 1.0
}
```

Example response:

```json
{
  "status": "ok",
  "points": [
    {"frequency_hz": 10.0, "gain_db": -24.07, "phase_deg": 89.64},
    {"frequency_hz": 100.0, "gain_db": -4.11, "phase_deg": 81.03}
  ]
}
```

The bridge must return actual simulator output, not the analytical values above, if simulation comparison is intended. Do not connect an untrusted network interface; keep the bridge bound to loopback unless remote access is deliberately configured.

### QSPICE note

QSPICE can be used as the circuit simulator, but its automation/export mechanism must be connected to a small adapter that implements the JSON-lines contract. The Rust client deliberately does not invent a QSPICE-specific socket command/API. Until that adapter is implemented and configured, the GUI uses its validated analytical model and the simulator client is an optional integration point.

### Next implementation steps

* Add a QSPICE-specific adapter using the supported QSPICE scripting/automation or batch-export workflow available in the installed QSPICE version.
* Add a background task for socket requests so long AC sweeps never block the UI thread.
* Overlay measured/simulated points on the analytical Bode curves.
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
