//! Which drawing stands for each circuit, what it is called, and which value each of its parts
//! shows. The calculator pages and the worksheet generators both need this, so it sits below
//! them and knows nothing about either.

pub mod rc {
    use crate::model::rc::RcOutput;

    pub fn schematic_file(output: RcOutput) -> &'static str {
        match output {
            RcOutput::HighPass => "rc_highpass.qsch",
            RcOutput::LowPass => "rc_lowpass.qsch",
        }
    }

    pub fn subtitle(output: RcOutput) -> &'static str {
        output.subtitle()
    }
}

pub mod rl {
    use crate::model::rl::RlOutput;

    pub fn schematic_file(output: RlOutput) -> &'static str {
        match output {
            RlOutput::LowPass => "rl_lowpass.qsch",
            RlOutput::HighPass => "rl_highpass.qsch",
        }
    }

    pub fn subtitle(output: RlOutput) -> &'static str {
        output.subtitle()
    }

    pub fn part_keys(output: RlOutput) -> &'static [(&'static str, &'static str)] {
        match output {
            RlOutput::LowPass => &[("R1", "winding"), ("R2", "resistance")],
            RlOutput::HighPass => &[("R1", "resistance"), ("R2", "winding")],
        }
    }
}

pub mod lcr {
    use crate::model::lcr::LcrOutput;

    pub fn schematic_file(output: LcrOutput) -> &'static str {
        match output {
            LcrOutput::BandPass => "lcr_bandpass.qsch",
            LcrOutput::LowPass => "lcr_lowpass.qsch",
            LcrOutput::HighPass => "lcr_highpass.qsch",
            LcrOutput::BandStop => "lcr_bandstop.qsch",
        }
    }

    pub fn subtitle() -> &'static str {
        "Series LCR filter"
    }

    pub fn part_keys(output: LcrOutput) -> &'static [(&'static str, &'static str)] {
        match output {
            LcrOutput::BandPass => &[("R1", "winding"), ("R2", "resistance")],
            LcrOutput::LowPass => &[("R1", "resistance"), ("R2", "winding")],
            LcrOutput::HighPass | LcrOutput::BandStop => &[("R1", "winding"), ("R2", "resistance")],
        }
    }
}

pub mod coupled {
    pub fn schematic_file() -> &'static str {
        "coupled.qsch"
    }

    pub fn subtitle() -> &'static str {
        "AC-coupled bias network"
    }

    pub fn part_keys() -> &'static [(&'static str, &'static str)] {
        &[("R3", "r5"), ("R4", "r3"), ("R5", "r4"), ("V2", "vdc")]
    }
}

pub mod divider {
    pub fn schematic_file() -> &'static str {
        "divider.qsch"
    }

    pub fn subtitle() -> &'static str {
        "DC voltage divider"
    }

    pub fn part_keys() -> &'static [(&'static str, &'static str)] {
        &[("V1", "vin"), ("R1", "r1"), ("R2", "r2")]
    }
}

pub mod xc {
    pub fn schematic_file() -> &'static str {
        "xc.qsch"
    }

    pub fn subtitle() -> &'static str {
        "Capacitive reactance"
    }

    pub fn part_keys() -> &'static [(&'static str, &'static str)] {
        &[("R1", "esr")]
    }
}

pub mod xl {
    pub fn schematic_file() -> &'static str {
        "xl.qsch"
    }

    pub fn subtitle() -> &'static str {
        "Inductive reactance"
    }

    pub fn part_keys() -> &'static [(&'static str, &'static str)] {
        &[("R1", "winding")]
    }
}

pub mod transformer {
    use crate::model::transformer::TransformerMode;

    pub fn schematic_file(output: TransformerMode) -> &'static str {
        match output {
            TransformerMode::CentreTap => "transformer.qsch",
            TransformerMode::Simple => "transformer_simple.qsch",
        }
    }

    pub fn subtitle(output: TransformerMode) -> &'static str {
        match output {
            TransformerMode::CentreTap => "Centre-tapped transformer",
            TransformerMode::Simple => "Transformer, single load",
        }
    }

    pub fn part_keys() -> &'static [(&'static str, &'static str)] {
        &[("RL", "load"), ("RL1", "load"), ("RL2", "load")]
    }
}

pub mod caps {
    use crate::model::capnet::CapTopology;

    /// One drawing per part count, 2 to [`MAX_CAPS`]. Index 0 is for two parts.
    const SERIES_DRAWINGS: [&str; 5] = [
        "cap_series_2.qsch",
        "cap_series_3.qsch",
        "cap_series_4.qsch",
        "cap_series_5.qsch",
        "cap_series_6.qsch",
    ];

    const PARALLEL_DRAWINGS: [&str; 5] = [
        "cap_parallel_2.qsch",
        "cap_parallel_3.qsch",
        "cap_parallel_4.qsch",
        "cap_parallel_5.qsch",
        "cap_parallel_6.qsch",
    ];

    /// C1 and a bank of at least two, so three parts to [`MAX_CAPS`]. Index 0 is for three parts.
    const BANK_DRAWINGS: [&str; 4] = [
        "cap_bank_3.qsch",
        "cap_bank_4.qsch",
        "cap_bank_5.qsch",
        "cap_bank_6.qsch",
    ];

    pub fn schematic_for(output: CapTopology, parts: usize) -> &'static str {
        let (min, max) = output.limits();
        let n = parts.clamp(min, max);
        match output {
            CapTopology::Series => SERIES_DRAWINGS[n - 2],
            CapTopology::Parallel => PARALLEL_DRAWINGS[n - 2],
            CapTopology::SeriesPair => "cap_series_parallel.qsch",
            CapTopology::SeriesBank => BANK_DRAWINGS[n - 3],
        }
    }

    pub fn subtitle(output: CapTopology) -> &'static str {
        match output {
            CapTopology::Series => "Capacitors in series",
            CapTopology::Parallel => "Capacitors in parallel",
            CapTopology::SeriesPair => "Series pair, parallel third",
            CapTopology::SeriesBank => "C1 in series with a parallel bank",
        }
    }

    pub fn part_keys(output: CapTopology) -> &'static [(&'static str, &'static str)] {
        match output {
            CapTopology::SeriesPair => &[("C1", "c3"), ("C2", "c1"), ("C3", "c2")],
            _ => &[],
        }
    }
}

pub mod inds {
    use crate::model::indnet::IndTopology;

    /// One drawing per part count, 2 to [`MAX_INDS`]. Index 0 is for two parts.
    const SERIES_DRAWINGS: [&str; 5] = [
        "ind_series_2.qsch",
        "ind_series_3.qsch",
        "ind_series_4.qsch",
        "ind_series_5.qsch",
        "ind_series_6.qsch",
    ];

    const PARALLEL_DRAWINGS: [&str; 5] = [
        "ind_parallel_2.qsch",
        "ind_parallel_3.qsch",
        "ind_parallel_4.qsch",
        "ind_parallel_5.qsch",
        "ind_parallel_6.qsch",
    ];

    /// L1 and a bank of at least two, so three parts to [`MAX_INDS`]. Index 0 is for three parts.
    const BANK_DRAWINGS: [&str; 4] = [
        "ind_bank_3.qsch",
        "ind_bank_4.qsch",
        "ind_bank_5.qsch",
        "ind_bank_6.qsch",
    ];

    pub fn schematic_for(output: IndTopology, parts: usize) -> &'static str {
        let (min, max) = output.limits();
        let n = parts.clamp(min, max);
        match output {
            IndTopology::Series => SERIES_DRAWINGS[n - 2],
            IndTopology::Parallel => PARALLEL_DRAWINGS[n - 2],
            IndTopology::SeriesPair => "ind_series_parallel.qsch",
            IndTopology::SeriesBank => BANK_DRAWINGS[n - 3],
        }
    }

    pub fn subtitle(output: IndTopology) -> &'static str {
        match output {
            IndTopology::Series => "Inductors in series",
            IndTopology::Parallel => "Inductors in parallel",
            IndTopology::SeriesPair => "Series pair, parallel third",
            IndTopology::SeriesBank => "L1 in series with a parallel bank",
        }
    }

    pub fn part_keys(output: IndTopology) -> &'static [(&'static str, &'static str)] {
        match output {
            IndTopology::SeriesPair => &[("L1", "l3"), ("L2", "l1"), ("L3", "l2")],
            _ => &[],
        }
    }
}

pub mod supply {
    use crate::model::supply::{Filter, Rectifier};

    pub fn schematic_file(rectifier: Rectifier, filter: Filter) -> &'static str {
        use Filter as F;
        use Rectifier as R;
        match (rectifier, filter) {
            (R::HalfWave, F::None) => "supply_half.qsch",
            (R::HalfWave, F::Capacitor) => "supply_half_c.qsch",
            (R::HalfWave, F::Inductor) => "supply_half_l.qsch",
            (R::HalfWave, F::Pi) => "supply_half_pi.qsch",
            (R::HalfWave, F::PiRc) => "supply_half_rc.qsch",
            (R::HalfWave, F::Zener) => "supply_half_zener.qsch",
            (R::CenterTap, F::None) => "supply_center_tap.qsch",
            (R::CenterTap, F::Capacitor) => "supply_center_tap_c.qsch",
            (R::CenterTap, F::Inductor) => "supply_center_tap_l.qsch",
            (R::CenterTap, F::Pi) => "supply_center_tap_pi.qsch",
            (R::CenterTap, F::PiRc) => "supply_center_tap_rc.qsch",
            (R::CenterTap, F::Zener) => "supply_center_tap_zener.qsch",
            (R::Bridge, F::None) => "supply_bridge.qsch",
            (R::Bridge, F::Capacitor) => "supply_bridge_c.qsch",
            (R::Bridge, F::Inductor) => "supply_bridge_l.qsch",
            (R::Bridge, F::Pi) => "supply_bridge_pi.qsch",
            (R::Bridge, F::PiRc) => "supply_bridge_rc.qsch",
            (R::Bridge, F::Zener) => "supply_bridge_zener.qsch",
        }
    }

    pub fn subtitle(rectifier: Rectifier) -> &'static str {
        match rectifier {
            Rectifier::HalfWave => "Half wave rectifier",
            Rectifier::CenterTap => "Full wave rectifier, center-tapped transformer",
            Rectifier::Bridge => "Full wave rectifier, bridge",
        }
    }
}

pub mod bjt {
    use crate::model::transistor::Polarity;

    pub fn schematic_file(polarity: Polarity) -> &'static str {
        match polarity {
            Polarity::Npn => "bjt_switch.qsch",
            Polarity::Pnp => "bjt_switch_pnp.qsch",
        }
    }

    pub fn subtitle(polarity: Polarity) -> &'static str {
        match polarity {
            Polarity::Npn => "NPN transistor as a low-side switch",
            Polarity::Pnp => "PNP transistor as a high-side switch (draft)",
        }
    }
}

pub mod charge {
    use crate::model::charge::Mode;
    use crate::model::transistor::short;

    pub fn schematic_file(mode: Mode) -> &'static str {
        match mode {
            Mode::Charge => "cap_charge.qsch",
            Mode::Discharge => "cap_discharge.qsch",
        }
    }

    pub fn subtitle(mode: Mode) -> &'static str {
        match mode {
            Mode::Charge => "Capacitor charging through a resistor",
            Mode::Discharge => "Capacitor discharging through a resistor",
        }
    }

    /// The `.tran` length the drawing's directives use. Micro is written `u`.
    pub fn drawing_timing(span_s: Option<f64>) -> [(&'static str, String); 1] {
        let stop = span_s.map_or_else(|| "?".into(), |s| short(s).replace('µ', "u"));
        [("stop", stop)]
    }
}
