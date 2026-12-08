# RC Filter Lab

A modular Rust desktop GUI for a first-order RC capacitive high-pass filter.

## Features

- Landing page with Practice, Quiz, and Calculate navigation.
- Calculator accepts frequency (Hz), input voltage (V RMS), resistance (Ω), and capacitance (µF).
- Logarithmic Bode magnitude and phase plots.
- Live operating-point readout: cutoff frequency, gain, phase, and output voltage.
- Pure calculation module independent of Iced.
- Optional Berkeley-socket TCP simulator bridge client.

## Run

Install a recent stable Rust toolchain, then:

```sh
cargo run --release
```

Run the calculation tests:

```sh
cargo test
```

## Project structure

```text
src/
  main.rs        Iced UI, state, navigation and input handling
  calculator.rs  Pure RC filter mathematics and validation
  plot.rs        Bode plot rendering
  simulator.rs  Optional TCP socket transport for external simulator data
```

## Model and assumptions

This is a passive first-order high-pass network: a series capacitor followed by a resistor to ground, with output measured across the resistor.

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

## Next implementation steps

- Add a QSPICE-specific adapter using the supported QSPICE scripting/automation or batch-export workflow available in the installed QSPICE version.
- Add a background task for socket requests so long AC sweeps never block the UI thread.
- Overlay measured/simulated points on the analytical Bode curves.
- Replace the schematic placeholder with a circuit drawing.
- Implement Practice and Quiz pages.
