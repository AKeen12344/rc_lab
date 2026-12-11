//! What the plot knows how to evaluate: each circuit's response over frequency, and the
//! frequency range worth drawing. No drawing code in here.
use super::{MAX_LOG, MIN_LOG, MIN_SPAN};
use crate::model::combo::{CapacitorNetwork, InductorNetwork};
use crate::model::coupled::CoupledInput;
use crate::model::lcr::{LcrInput, LcrOutput};
use crate::model::rc::{FilterInput, RcOutput};
use crate::model::reactance::{CapacitorInput, InductorInput, XlcrInput};
use crate::model::rl::{RlInput, RlOutput};
use crate::model::transformer::TransformerNetwork;

#[derive(Debug, Clone, Copy)]
pub enum Model {
    Rc(FilterInput),
    Lcr(LcrInput),
    Coupled(CoupledInput),
    Rl(RlInput),
    /// Capacitor reactance: the curve is |Z| in dB re 1 Ω, not a gain.
    Xc(CapacitorInput),
    /// Inductor reactance with winding resistance: |Z| in dB re 1 Ω.
    Xl(InductorInput),
    /// Series R-L-C impedance: Z = R + j(XL - Xc), drawn on the impedance plane with
    /// its two reactance parts marked separately.
    Xlcr(XlcrInput),
    /// A network of three capacitors: |Z| in dB re 1 Ω, Xc of the equivalent part.
    CapCombo(CapacitorNetwork),
    /// A network of three inductors: |Z| in dB re 1 Ω, XL of the equivalent part.
    IndCombo(InductorNetwork),
    /// An ideal centre-tapped transformer: the reflected load, flat in frequency.
    Transformer(TransformerNetwork),
}

impl Model {
    /// Title of the panel that hosts the plot.
    pub fn panel_title(self) -> &'static str {
        match self {
            // Z(f) = Rw + j·XL for a coil, Z(f) = ESR - j·Xc for a capacitor and
            // Z(f) = R + j(XL - Xc) for the series loop are each one line on the complex
            // plane, and the Bode pair (|Z|, angle) just re-encodes that line twice. The
            // reactance pages draw the phasors where they live instead: above the real
            // axis for the inductor, below it for the capacitor, crossing it at
            // resonance for the series loop.
            Model::Xc(_) | Model::Xl(_) | Model::Xlcr(_) => "IMPEDANCE PLANE",
            _ => "BODE RESPONSE",
        }
    }

    /// The complex impedance at a frequency, as (Re, Im) in ohms, derived from the
    /// magnitude and angle every model already provides.
    pub(super) fn impedance(self, f: f64) -> (f64, f64) {
        let mag = 10f64.powf(self.gain_db(f) / 20.0);
        let angle = self.phase_deg(f).to_radians();
        (mag * angle.cos(), mag * angle.sin())
    }

    /// The two reactance parts at a frequency, (XL, Xc) in ohms, for a model whose
    /// impedance is one coil and one capacitor in series. `None` when there is no
    /// such split to mark on the plane.
    pub(super) fn reactance_parts(self, f: f64) -> Option<(f64, f64)> {
        match self {
            Model::Xlcr(m) => Some((m.xl(f), m.xc(f))),
            _ => None,
        }
    }

    /// Whether the plane decorates the locus's |X| = R corners with dots. For a
    /// single reactive part the corner is where the curve stops being ideal, worth
    /// marking; the series loop's corners are just two points on its straight
    /// vertical locus, where nothing changes character.
    pub(super) fn marks_corners(self) -> bool {
        !matches!(self, Model::Xlcr(_))
    }

    /// Whether the plane shows a coordinate readout of where the cursor sits, as
    /// the Bode plot does. Only the series loop asks for it: a cursor readout of
    /// the locus itself would just re-display the reactance at whatever height the
    /// cursor is, which the plane's own coordinates already state.
    pub(super) fn reads_cursor(self) -> bool {
        matches!(self, Model::Xlcr(_))
    }

    /// Title of the left axis.
    pub(super) fn y_title(self) -> &'static str {
        match self {
            Model::Xc(_)
            | Model::Xl(_)
            | Model::Xlcr(_)
            | Model::CapCombo(_)
            | Model::IndCombo(_)
            | Model::Transformer(_) => "|Z| (dBΩ)",
            _ => "Gain (dB)",
        }
    }

    /// Unit written after the left-axis value in labels and the hover readout.
    pub(super) fn y_unit(self) -> &'static str {
        match self {
            Model::Xc(_)
            | Model::Xl(_)
            | Model::Xlcr(_)
            | Model::CapCombo(_)
            | Model::IndCombo(_)
            | Model::Transformer(_) => "dBΩ",
            _ => "dB",
        }
    }

    pub(super) fn gain_db(self, f: f64) -> f64 {
        let mag = match self {
            Model::Rc(m) => m.magnitude(f),
            Model::Lcr(m) => m.magnitude(f),
            Model::Coupled(m) => m.magnitude(f),
            Model::Rl(m) => m.magnitude(f),
            Model::Xc(m) => m.magnitude(f),
            Model::Xl(m) => m.magnitude(f),
            Model::Xlcr(m) => m.magnitude(f),
            Model::CapCombo(m) => m.magnitude(f),
            Model::IndCombo(m) => m.magnitude(f),
            Model::Transformer(m) => m.magnitude(f),
        };
        20.0 * mag.max(1e-12).log10()
    }

    pub(super) fn phase_deg(self, f: f64) -> f64 {
        match self {
            Model::Rc(m) => m.phase_deg(f),
            Model::Lcr(m) => m.phase_deg(f),
            Model::Coupled(m) => m.phase_deg(f),
            Model::Rl(m) => m.phase_deg(f),
            Model::Xc(m) => m.phase_deg(f),
            Model::Xl(m) => m.phase_deg(f),
            Model::Xlcr(m) => m.phase_deg(f),
            Model::CapCombo(m) => m.phase_deg(f),
            Model::IndCombo(m) => m.phase_deg(f),
            Model::Transformer(m) => m.phase_deg(f),
        }
    }

    /// Cutoff (RC) or resonance (LCR), with its label.
    /// Cutoff (RC) or resonance (LCR), with its label. Always finite and inside the plot limits.
    pub(super) fn key_freq(self) -> (f64, &'static str) {
        let (f, name) = match self {
            Model::Rc(m) => (m.cutoff_hz(), "fc"),
            Model::Lcr(m) => (m.resonant_hz(), "f0"),
            Model::Coupled(m) => (m.high_pass_hz(), "fHP"),
            Model::Rl(m) => (m.pole_hz(), "fp"),
            Model::Xc(m) => (m.reference_hz(), "f1k"),
            Model::Xl(m) => (m.reference_hz(), "f1k"),
            Model::Xlcr(m) => (m.resonant_hz(), "f0"),
            Model::CapCombo(m) => (m.reference_hz(), "f1k"),
            Model::IndCombo(m) => (m.reference_hz(), "f1k"),
            // An ideal transformer has no frequency behaviour; centre the flat line anywhere.
            Model::Transformer(_) => (1e3, "f1k"),
        };
        let f = if f.is_finite() {
            f.clamp(1e-6, 1e12)
        } else {
            1e3
        };
        (f, name)
    }

    /// Every critical frequency to mark on the plot, as (Hz, label).
    /// Every critical frequency to mark on the plot, as (Hz, label).
    pub(super) fn key_freqs(self) -> Vec<(f64, &'static str)> {
        fn safe(f: f64) -> f64 {
            if f.is_finite() {
                f.clamp(1e-6, 1e12)
            } else {
                1e3
            }
        }
        match self {
            Model::Coupled(m) => {
                let hp = safe(m.high_pass_hz());
                let lp = safe(m.low_pass_hz());
                vec![(hp, "fHP"), (lp, "fLP"), ((hp * lp).sqrt(), "fMid")]
            }
            Model::Rl(m) => {
                let fp = safe(m.pole_hz());
                match m.zero_hz() {
                    // High-pass with winding resistance: a zero and a pole, plus their midpoint.
                    Some(fz) => {
                        let fz = safe(fz);
                        vec![(fz, "fz"), (fp, "fp"), ((fz * fp).sqrt(), "fMid")]
                    }
                    // Ideal filters have a single corner, so use the usual one.
                    None => vec![self.key_freq()],
                }
            }
            // The 1 kΩ reference only centres the plot; nothing on the curve is special there.
            Model::CapCombo(_) | Model::IndCombo(_) | Model::Transformer(_) => Vec::new(),
            // With series resistance the curve bends where the reactance equals it:
            // XL = Rw for the coil, Xc = ESR for the capacitor, |XL - Xc| = R on both
            // sides of resonance for the series loop.
            Model::Xl(m) => m
                .corner_hz()
                .map(|f| vec![(safe(f), "fRw")])
                .unwrap_or_default(),
            Model::Xc(m) => m
                .corner_hz()
                .map(|f| vec![(safe(f), "fESR")])
                .unwrap_or_default(),
            Model::Xlcr(m) => m.corner_hz().iter().map(|&f| (safe(f), "f45")).collect(),
            _ => vec![self.key_freq()],
        }
    }

    /// Frequency span in Hz that covers the default view and the marker: what QSPICE sweeps.
    pub fn sweep_hz(self, marker_hz: f64) -> (f64, f64) {
        let (lo, hi) = self.auto_range(Some(marker_hz));
        (10f64.powf(lo), 10f64.powf(hi))
    }

    /// Default view as a log10(frequency) range.
    pub(super) fn auto_range(self, marker_hz: Option<f64>) -> (f64, f64) {
        let (kf, _) = self.key_freq();
        let (mut lo, mut hi) = match self {
            Model::Rc(_) => (kf.log10() - 2.0, kf.log10() + 2.0),
            Model::Rl(m) => {
                // Include the zero too, when winding resistance creates one.
                let low = m.zero_hz().map_or(kf, |z| z.min(kf));
                (low.log10() - 1.5, kf.log10() + 1.5)
            }
            Model::Lcr(m) => {
                let half = if m.q_factor() >= 5.0 { 1.0 } else { 2.0 };
                (kf.log10() - half, kf.log10() + half)
            }
            Model::Coupled(m) => (
                m.high_pass_hz().log10() - 1.5,
                m.low_pass_hz().log10() + 1.5,
            ),
            Model::Xc(_)
            | Model::Xl(_)
            | Model::Xlcr(_)
            | Model::CapCombo(_)
            | Model::IndCombo(_) => (kf.log10() - 2.0, kf.log10() + 2.0),
            Model::Transformer(_) => (0.0, 5.0),
        };
        if let Some(mf) = marker_hz.filter(|f| *f > 0.0) {
            let l = mf.log10();
            lo = lo.min(l - 0.5);
            hi = hi.max(l + 0.5);
        }
        let lo = lo.max(MIN_LOG);
        (lo, hi.min(MAX_LOG).max(lo + MIN_SPAN))
    }

    pub(super) fn gain_range(self) -> (f64, f64) {
        match self {
            Model::Rc(_) => (-60.0, 5.0),
            Model::Rl(m) => {
                // Leave room below the DC floor that winding resistance creates.
                let floor = m
                    .dc_gain_db()
                    .map_or(-60.0, |g| (g - 15.0).min(-60.0))
                    .max(-140.0);
                ((floor / 10.0).floor() * 10.0, 5.0)
            }
            Model::Lcr(m) => {
                let peak = match m.output {
                    LcrOutput::LowPass | LcrOutput::HighPass => {
                        20.0 * m.q_factor().max(1.0).log10()
                    }
                    _ => 0.0,
                };
                (-80.0, (((peak + 5.0) / 10.0).ceil() * 10.0).max(10.0))
            }
            Model::Coupled(m) => {
                let hi = (((m.passband_gain_db() + 5.0) / 10.0).ceil() * 10.0).max(10.0);
                (hi - 80.0, hi)
            }
            // 0.1 Ω to 1 MΩ.
            Model::Xc(_)
            | Model::Xl(_)
            | Model::Xlcr(_)
            | Model::CapCombo(_)
            | Model::IndCombo(_) => (-20.0, 120.0),
            // A reflected resistance sits somewhere between a short and an open; a wide,
            // fixed window keeps the flat line readable without zoom logic of its own.
            Model::Transformer(_) => (-20.0, 80.0),
        }
    }

    pub(super) fn phase_range(self) -> (f64, f64) {
        match self {
            Model::Rc(m) => match m.output {
                RcOutput::HighPass => (0.0, 90.0),
                RcOutput::LowPass => (-90.0, 0.0),
            },
            Model::Rl(m) => match m.output {
                RlOutput::HighPass => (0.0, 90.0),
                RlOutput::LowPass => (-90.0, 0.0),
            },
            Model::Lcr(_) => (-180.0, 180.0),
            Model::Coupled(_) => (-90.0, 90.0),
            // Room either side of the flat -90° line.
            Model::Xc(_) | Model::CapCombo(_) => (-135.0, 45.0),
            Model::Xl(_) | Model::IndCombo(_) => (-45.0, 135.0),
            // The series loop swings both ways around resonance. (It draws on the
            // plane, but the range must still exist.)
            Model::Xlcr(_) => (-135.0, 135.0),
            Model::Transformer(_) => (-45.0, 45.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::reactance::InductorInput;
    use std::f64::consts::PI;

    const COIL: InductorInput = InductorInput {
        voltage_rms: 1.0,
        inductance_h: 0.01,
        winding_ohm: 8.0,
    };

    #[test]
    fn xl_impedance_splits_into_resistance_and_reactance() {
        // Z = Rw + j·2πfL evaluated through the magnitude/angle round trip that the
        // Bode plot already provides.
        let (re, im) = Model::Xl(COIL).impedance(1_000.0);
        assert!((re - 8.0).abs() < 1e-9, "re = {re}");
        assert!((im - 2.0 * PI * 1_000.0 * 0.01).abs() < 1e-9, "im = {im}");
    }

    #[test]
    fn xl_impedance_without_winding_resistance_is_purely_imaginary() {
        let coil = InductorInput {
            winding_ohm: 0.0,
            ..COIL
        };
        let (re, im) = Model::Xl(coil).impedance(1_000.0);
        assert!(re.abs() < 1e-9, "re = {re}");
        assert!((im - 2.0 * PI * 1_000.0 * 0.01).abs() < 1e-6, "im = {im}");
    }

    /// A capacitor with 8 Ω of ESR mirrors the coil: same |Z| curve shape, mirrored
    /// below the real axis.
    const CAP: CapacitorInput = CapacitorInput {
        voltage_rms: 1.0,
        capacitance_f: 1.0e-6,
        esr_ohm: 8.0,
    };

    #[test]
    fn xc_impedance_splits_into_resistance_and_negative_reactance() {
        // Z = ESR - j·Xc evaluated through the magnitude/angle round trip.
        let (re, im) = Model::Xc(CAP).impedance(1_000.0);
        assert!((re - 8.0).abs() < 1e-9, "re = {re}");
        let xc = 1.0 / (2.0 * PI * 1_000.0 * 1.0e-6);
        assert!((im + xc).abs() < 1e-9, "im = {im}");
    }

    /// The default series R-L-C loop: 10 Ω, 10 mH, 1 µF, resonant near 1.59 kHz with
    /// 100 Ω of resonance reactance (Q = 10).
    const LOOP: XlcrInput = XlcrInput {
        voltage_rms: 1.0,
        resistance_ohm: 10.0,
        inductance_h: 10.0e-3,
        capacitance_f: 1.0e-6,
    };

    #[test]
    fn xlcr_impedance_splits_into_resistance_and_net_reactance() {
        // Z = R + j(XL - Xc) through the magnitude/angle round trip: at resonance the
        // loop sits on the real axis at R, above it the phasor leans inductive.
        let f0 = LOOP.resonant_hz();
        let (re, im) = Model::Xlcr(LOOP).impedance(f0);
        assert!((re - 10.0).abs() < 1e-9, "re = {re}");
        assert!(im.abs() < 1e-6, "im = {im}");
        let (re, im) = Model::Xlcr(LOOP).impedance(f0 * 2.0);
        assert!((re - 10.0).abs() < 1e-9, "re = {re}");
        let x = LOOP.xl(f0 * 2.0) - LOOP.xc(f0 * 2.0);
        assert!((im - x).abs() < 1e-9, "im = {im}");
    }

    #[test]
    fn only_the_series_loop_exposes_its_reactance_parts() {
        let f0 = LOOP.resonant_hz();
        let (xl, xc) = Model::Xlcr(LOOP).reactance_parts(f0).unwrap();
        assert!((xl - LOOP.xl(f0)).abs() < 1e-9);
        assert!((xc - LOOP.xc(f0)).abs() < 1e-9);
        assert!(Model::Xl(COIL).reactance_parts(f0).is_none());
    }

    #[test]
    fn the_series_loop_marks_no_corners_but_answers_the_cursor() {
        // Its X = R points are just two spots on a straight locus, so they stay
        // unmarked; its cursor readout is pure coordinates, which the single-part
        // pages do not need (their phasor is the whole story).
        assert!(!Model::Xlcr(LOOP).marks_corners());
        assert!(Model::Xlcr(LOOP).reads_cursor());
        assert!(Model::Xl(COIL).marks_corners() && !Model::Xl(COIL).reads_cursor());
        assert!(Model::Xc(CAP).marks_corners() && !Model::Xc(CAP).reads_cursor());
    }

    #[test]
    fn xc_impedance_without_esr_is_purely_imaginary_below_the_real_axis() {
        let cap = CapacitorInput {
            esr_ohm: 0.0,
            ..CAP
        };
        let (re, im) = Model::Xc(cap).impedance(1_000.0);
        assert!(re.abs() < 1e-9, "re = {re}");
        let xc = 1.0 / (2.0 * PI * 1_000.0 * 1.0e-6);
        assert!((im + xc).abs() < 1e-6, "im = {im}");
    }

    #[test]
    fn the_reactance_pages_rename_the_panel() {
        assert_eq!(Model::Xl(COIL).panel_title(), "IMPEDANCE PLANE");
        assert_eq!(Model::Xc(CAP).panel_title(), "IMPEDANCE PLANE");
        assert_eq!(Model::Xlcr(LOOP).panel_title(), "IMPEDANCE PLANE");
        assert_eq!(Model::Rc(Default::default()).panel_title(), "BODE RESPONSE");
    }

    #[test]
    fn esr_adds_an_fesr_corner_and_zero_esr_has_none() {
        let cap_of = |esr: f64| CapacitorInput {
            esr_ohm: esr,
            ..CAP
        };
        assert_eq!(Model::Xc(CAP).key_freqs().len(), 1);
        assert!(Model::Xc(cap_of(0.0)).key_freqs().is_empty());
    }
}
