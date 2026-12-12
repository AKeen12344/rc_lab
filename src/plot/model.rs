//! What the plot knows how to evaluate: each circuit's response over frequency, and the
//! frequency range worth drawing. No drawing code in here.
use super::{MAX_LOG, MIN_LOG, MIN_SPAN};
use crate::model::capnet::CapacitorNetwork;
use crate::model::coupled::CoupledInput;
use crate::model::indnet::InductorNetwork;
use crate::model::lcr::{LcrInput, LcrOutput};
use crate::model::rc::{FilterInput, RcOutput};
use crate::model::reactance::{CapacitorInput, InductorInput};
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
    /// A network of three capacitors: |Z| in dB re 1 Ω, Xc of the equivalent part.
    CapCombo(CapacitorNetwork),
    /// A network of three inductors: |Z| in dB re 1 Ω, XL of the equivalent part.
    IndCombo(InductorNetwork),
    /// An ideal centre-tapped transformer: the reflected load, flat in frequency.
    Transformer(TransformerNetwork),
}

impl Model {
    /// Title of the left axis.
    pub(super) fn y_title(self) -> &'static str {
        match self {
            Model::Xc(_)
            | Model::Xl(_)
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
            Model::Xc(_) | Model::CapCombo(_) | Model::IndCombo(_) | Model::Transformer(_) => {
                Vec::new()
            }
            // With winding resistance the curve bends where XL = Rw.
            Model::Xl(m) => m
                .corner_hz()
                .map(|f| vec![(safe(f), "fRw")])
                .unwrap_or_default(),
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
            Model::Xc(_) | Model::Xl(_) | Model::CapCombo(_) | Model::IndCombo(_) => {
                (kf.log10() - 2.0, kf.log10() + 2.0)
            }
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
            Model::Xc(_) | Model::Xl(_) | Model::CapCombo(_) | Model::IndCombo(_) => (-20.0, 120.0),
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
            Model::Transformer(_) => (-45.0, 45.0),
        }
    }
}
