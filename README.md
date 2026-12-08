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

(TODO: INSERT INSTRUCTIONS FOR COMPILING RUST FROM HERE)

Tested Rust requirements:
Rust 1.100
iced 0.14.0
serde 1.0
serde_json 1.0.157
rfd 0.18
open 5

schematic_tool.py in assets/ is for editing the custom JSON format used for rendering schematic diagrams.

## TODO:
* Merge README.md and Cargo.toml.md
  * Add links for md files within file structure
add:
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

####Quiz:
* Add quiz section
    * __Features__:
      * Mostly the same as practice
      * Countdown timer. Probably with negative time
      * No checking answers until everything is done
      * Possibly curated questions that are not in practice
     
####Practice:
* Add in composite circuits, likely curated
* Optional timer for problems
