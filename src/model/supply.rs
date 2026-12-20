//! Pure model of a transformer-fed rectifier power supply, in three wirings: half wave, full wave
//! with a center-tapped transformer, and full wave with a bridge. An optional filter capacitor
//! across the load smooths the output. No Iced or plotting dependencies.
//!
//! The transformer is the ideal one of `transformer.rs`: Vs = Vp / ratio, and a center tap
//! halves the winding. The numbers are the usual textbook ones, for a diode with a constant
//! forward drop Vf:
//!
//! * Peak into the rectifier, Vpk: the whole secondary's peak for half wave and the bridge, half
//!   of it for each side of a center tap.
//! * Peak at the load, Vp(out) = Vpk - k·Vf, with k = 2 for the bridge (two diodes in the
//!   path) and 1 otherwise.
//! * Without a filter: Vdc = Vp(out) / π (half wave) or 2·Vp(out) / π (full wave), and the
//!   ripple factor is 1.21 or 0.48.
//! * With a filter capacitor C: the ripple is Vr(pp) = Vp(out) / (fr · R · C), where fr is the
//!   ripple frequency (f for half wave, 2f for full wave), and Vdc = Vp(out) - Vr / 2. This
//!   is the small-ripple estimate: when it says the ripple is as big as the peak, the output
//!   sags to zero between peaks and `sags_to_zero` is set.
//! * Peak inverse voltage: Vpk for half wave without a filter and twice that with one (the
//!   capacitor holds the cathode at the peak while the secondary swings the other way),
//!   2·Vpk - Vf for a center tap and Vpk - Vf for the bridge.
//!
//! [`PowerSupply::waveforms`] does not use those estimates: it steps the circuit through time
//! (the capacitor charges to every peak and discharges into the load between them), so the
//! drawn ripple is the real one, a little smaller than the estimate when the ripple is large.
use std::f64::consts::{PI, SQRT_2};
use std::fmt;

/// How the secondary is rectified.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rectifier {
    /// One diode: only one half of every cycle reaches the load.
    HalfWave,
    /// Two diodes on a center-tapped secondary: each half of the winding takes one half-cycle.
    CenterTap,
    /// Four diodes across the whole secondary: both half-cycles, through two diodes each.
    Bridge,
}

/// The diode types the supply page offers, with the textbook forward drop of each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiodeKind {
    Silicon,
    Germanium,
    Schottky,
}

impl DiodeKind {
    pub const ALL: [DiodeKind; 3] = [Self::Silicon, Self::Germanium, Self::Schottky];

    /// Forward drop in volts, as the textbooks give it.
    pub fn drop(self) -> f64 {
        match self {
            Self::Silicon => 0.7,
            Self::Germanium => 0.3,
            Self::Schottky => 0.2,
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Self::Silicon => "Si",
            Self::Germanium => "Ge",
            Self::Schottky => "Schottky",
        }
    }

    /// The kind whose drop is `drop`, for reading the field box back.
    pub fn from_drop(drop: f64) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|k| (k.drop() - drop).abs() < 1e-9)
    }
}

impl fmt::Display for DiodeKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Silicon => "Silicon",
            Self::Germanium => "Germanium",
            Self::Schottky => "Schottky",
        })
    }
}

impl Rectifier {
    pub const ALL: [Rectifier; 3] = [Self::HalfWave, Self::CenterTap, Self::Bridge];

    pub fn label(self) -> &'static str {
        match self {
            Self::HalfWave => "Half wave",
            Self::CenterTap => "Full wave, center tap",
            Self::Bridge => "Full wave, bridge",
        }
    }

    /// Diodes in the current path, so how many forward drops come off the peak.
    pub fn diodes_in_path(self) -> f64 {
        match self {
            Self::HalfWave | Self::CenterTap => 1.0,
            Self::Bridge => 2.0,
        }
    }

    /// Output pulses per cycle of the mains, which is the ripple frequency over it.
    pub fn pulses_per_cycle(self) -> f64 {
        match self {
            Self::HalfWave => 1.0,
            Self::CenterTap | Self::Bridge => 2.0,
        }
    }

    pub fn is_full_wave(self) -> bool {
        self != Self::HalfWave
    }

    /// The share of the secondary's peak that reaches each diode.
    fn section_share(self) -> f64 {
        match self {
            Self::CenterTap => 0.5,
            Self::HalfWave | Self::Bridge => 1.0,
        }
    }
}

impl fmt::Display for Rectifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SupplyInput {
    /// Mains (primary) voltage, RMS.
    pub primary_rms: f64,
    /// Whole-winding turns ratio Np:Ns, as on the transformer page.
    pub ratio: f64,
    /// Mains frequency.
    pub frequency_hz: f64,
    /// Forward drop of one diode, in volts.
    pub diode_drop_v: f64,
    /// The load across the output, in ohms.
    pub load_ohm: f64,
    /// Filter capacitor across the load, in farads. 0 means no filter.
    pub filter_f: f64,
}

impl Default for SupplyInput {
    fn default() -> Self {
        Self {
            primary_rms: 120.0,
            ratio: 10.0,
            frequency_hz: 60.0,
            diode_drop_v: 0.7,
            load_ohm: 220.0,
            filter_f: 1.0e-3,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PowerSupply {
    pub input: SupplyInput,
    pub rectifier: Rectifier,
}

/// The ripple a filter capacitor leaves, from the small-ripple estimate.
#[derive(Debug, Clone, Copy)]
pub struct Ripple {
    /// Peak to peak, in volts. Never more than the peak itself.
    pub peak_to_peak: f64,
    /// RMS of the triangle that the estimate treats it as: Vr(pp) / (2√3).
    pub rms: f64,
    /// Ripple RMS over the DC level.
    pub factor: f64,
    /// The estimate wants more droop than there is peak, so the output falls to zero between
    /// pulses and the numbers are only a bound.
    pub sags_to_zero: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct SupplyOperatingPoint {
    pub rectifier: Rectifier,
    /// Across the whole secondary, RMS.
    pub secondary_rms: f64,
    /// Peak across the whole secondary.
    pub secondary_peak: f64,
    /// Peak across the part of the winding that feeds each diode: the whole secondary, or half
    /// of it for a center tap.
    pub section_peak: f64,
    /// Peak at the load, after the diode drop(s).
    pub peak_out: f64,
    /// How often the output pulses.
    pub ripple_hz: f64,
    /// Average of the rectified output with no filter.
    pub unfiltered_dc: f64,
    /// RMS of the rectified output with no filter.
    pub unfiltered_rms: f64,
    /// Ripple factor with no filter: 1.21 for half wave, 0.48 for full wave when Vf is small.
    pub unfiltered_ripple_factor: f64,
    /// `None` when there is no filter capacitor.
    pub ripple: Option<Ripple>,
    /// The DC level at the load: filtered when there is a filter, the plain average otherwise.
    pub dc_out: f64,
    pub load_current: f64,
    pub dc_power: f64,
    /// Peak inverse voltage across each diode.
    pub piv: f64,
    /// The mains current for the DC power out, with an ideal transformer and no losses.
    pub primary_current_rms: f64,
}

/// One trace of a waveform: (time in seconds, volts).
pub type Trace = Vec<(f64, f64)>;

/// Two cycles of the secondary and of the output, in steady state.
#[derive(Debug, Clone)]
pub struct SupplyWaveforms {
    pub duration_s: f64,
    /// Across the whole secondary.
    pub secondary: Trace,
    pub output: Trace,
}

/// Samples per cycle of the mains in [`PowerSupply::waveforms`].
const SAMPLES_PER_CYCLE: usize = 400;
/// Cycles shown.
const CYCLES_SHOWN: usize = 2;

impl PowerSupply {
    pub fn validate(&self) -> Result<(), String> {
        let i = &self.input;
        let positive = |v: f64, what: &str| {
            if v.is_finite() && v > 0.0 {
                Ok(())
            } else {
                Err(format!("{what} must be finite and greater than zero."))
            }
        };
        positive(i.primary_rms, "Primary voltage")?;
        positive(i.ratio, "Turns ratio")?;
        positive(i.frequency_hz, "Frequency")?;
        positive(i.load_ohm, "Load")?;
        if !i.diode_drop_v.is_finite() || i.diode_drop_v < 0.0 {
            return Err("Diode drop must be finite and not negative.".into());
        }
        if !i.filter_f.is_finite() || i.filter_f < 0.0 {
            return Err("Filter capacitor must be finite and not negative (0 for none).".into());
        }
        let peak_out = self.peak_out();
        if peak_out <= 0.0 {
            return Err(format!(
                "The diode drop ({:.3} V in all) is as large as the peak the rectifier sees, \
                 so nothing conducts.",
                self.input.diode_drop_v * self.rectifier.diodes_in_path()
            ));
        }
        Ok(())
    }

    /// Across the whole secondary, RMS.
    pub fn secondary_rms(&self) -> f64 {
        self.input.primary_rms / self.input.ratio
    }

    pub fn secondary_peak(&self) -> f64 {
        self.secondary_rms() * SQRT_2
    }

    /// Peak at the load, after the diode drop(s). Can come out zero or negative for a drop that
    /// is too big, which [`validate`](Self::validate) rejects.
    pub fn peak_out(&self) -> f64 {
        self.secondary_peak() * self.rectifier.section_share()
            - self.rectifier.diodes_in_path() * self.input.diode_drop_v
    }

    pub fn ripple_hz(&self) -> f64 {
        self.input.frequency_hz * self.rectifier.pulses_per_cycle()
    }

    /// The filter capacitor that leaves `ripple_pp` volts peak to peak, from
    /// C = Vp(out) / (fr · R · Vr).
    pub fn capacitor_for_ripple(&self, ripple_pp: f64) -> f64 {
        self.peak_out() / (self.ripple_hz() * self.input.load_ohm * ripple_pp)
    }

    pub fn operating_point(&self) -> Result<SupplyOperatingPoint, String> {
        self.validate()?;
        let r = self.rectifier;
        let i = &self.input;
        let secondary_rms = self.secondary_rms();
        let secondary_peak = self.secondary_peak();
        let section_peak = secondary_peak * r.section_share();
        let peak_out = self.peak_out();

        let (unfiltered_dc, unfiltered_rms) = if r.is_full_wave() {
            (2.0 * peak_out / PI, peak_out / SQRT_2)
        } else {
            (peak_out / PI, peak_out / 2.0)
        };
        let unfiltered_ripple_factor = ((unfiltered_rms / unfiltered_dc).powi(2) - 1.0)
            .max(0.0)
            .sqrt();

        let ripple_hz = self.ripple_hz();
        let ripple = (i.filter_f > 0.0).then(|| {
            let droop = 1.0 / (ripple_hz * i.load_ohm * i.filter_f);
            let peak_to_peak = peak_out * droop.min(1.0);
            let dc = peak_out - peak_to_peak / 2.0;
            let rms = peak_to_peak / (2.0 * 3f64.sqrt());
            Ripple {
                peak_to_peak,
                rms,
                factor: rms / dc,
                sags_to_zero: droop >= 1.0,
            }
        });
        let dc_out = match ripple {
            Some(rp) => peak_out - rp.peak_to_peak / 2.0,
            None => unfiltered_dc,
        };
        let load_current = dc_out / i.load_ohm;
        let dc_power = dc_out * load_current;

        let piv = match r {
            Rectifier::HalfWave if i.filter_f > 0.0 => 2.0 * section_peak,
            Rectifier::HalfWave => section_peak,
            Rectifier::CenterTap => 2.0 * section_peak - i.diode_drop_v,
            Rectifier::Bridge => section_peak - i.diode_drop_v,
        };

        Ok(SupplyOperatingPoint {
            rectifier: r,
            secondary_rms,
            secondary_peak,
            section_peak,
            peak_out,
            ripple_hz,
            unfiltered_dc,
            unfiltered_rms,
            unfiltered_ripple_factor,
            ripple,
            dc_out,
            load_current,
            dc_power,
            piv,
            primary_current_rms: dc_power / i.primary_rms,
        })
    }

    /// The rectified voltage at an instant with no filter: what the diodes pass.
    fn rectified(&self, secondary_v: f64) -> f64 {
        let drop = self.rectifier.diodes_in_path() * self.input.diode_drop_v;
        let v = match self.rectifier {
            Rectifier::HalfWave => secondary_v,
            Rectifier::CenterTap => secondary_v.abs() * 0.5,
            Rectifier::Bridge => secondary_v.abs(),
        };
        (v - drop).max(0.0)
    }

    /// Two cycles in steady state: the secondary, and the output across the load. With a
    /// filter the capacitor charges to whatever the rectifier offers and, when it offers less,
    /// discharges into the load with the time constant R·C.
    pub fn waveforms(&self) -> Result<SupplyWaveforms, String> {
        self.validate()?;
        let i = &self.input;
        let period = 1.0 / i.frequency_hz;
        let dt = period / SAMPLES_PER_CYCLE as f64;
        let peak = self.secondary_peak();
        let decay = (i.filter_f > 0.0).then(|| (-dt / (i.load_ohm * i.filter_f)).exp());
        let at = |step: usize| peak * (2.0 * PI * i.frequency_hz * step as f64 * dt).sin();

        // The capacitor charges to each peak, so it is in steady state after the first one.
        let mut held = 0.0;
        let warm_up = 2 * SAMPLES_PER_CYCLE;
        let mut step_cap = |step: usize| {
            let rect = self.rectified(at(step));
            held = match decay {
                Some(k) => rect.max(held * k),
                None => rect,
            };
            held
        };
        for step in 0..warm_up {
            step_cap(step);
        }
        let steps = CYCLES_SHOWN * SAMPLES_PER_CYCLE;
        let mut secondary = Vec::with_capacity(steps + 1);
        let mut output = Vec::with_capacity(steps + 1);
        for step in 0..=steps {
            // The warm-up is whole cycles, so the phase carries on from where it stopped.
            let t = step as f64 * dt;
            secondary.push((t, at(warm_up + step)));
            output.push((t, step_cap(warm_up + step)));
        }
        Ok(SupplyWaveforms {
            duration_s: steps as f64 * dt,
            secondary,
            output,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn supply(rectifier: Rectifier, tweak: impl FnOnce(&mut SupplyInput)) -> PowerSupply {
        let mut input = SupplyInput::default(); // 120 V, 10:1, 60 Hz, 0.7 V, 220 Ω, 1000 µF
        tweak(&mut input);
        PowerSupply { input, rectifier }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-9 * b.abs().max(1.0)
    }

    #[test]
    fn the_transformer_steps_the_mains_down_and_a_center_tap_halves_it_again() {
        let hw = supply(Rectifier::HalfWave, |_| {})
            .operating_point()
            .unwrap();
        assert!(close(hw.secondary_rms, 12.0));
        assert!(close(hw.secondary_peak, 12.0 * SQRT_2));
        assert!(close(hw.section_peak, 12.0 * SQRT_2));
        let ct = supply(Rectifier::CenterTap, |_| {})
            .operating_point()
            .unwrap();
        assert!(close(ct.section_peak, 6.0 * SQRT_2));
        assert!(close(ct.secondary_peak, 12.0 * SQRT_2));
    }

    #[test]
    fn the_peak_at_the_load_loses_one_drop_or_two_for_the_bridge() {
        let vpk = 12.0 * SQRT_2;
        let hw = supply(Rectifier::HalfWave, |_| {})
            .operating_point()
            .unwrap();
        assert!(close(hw.peak_out, vpk - 0.7));
        let ct = supply(Rectifier::CenterTap, |_| {})
            .operating_point()
            .unwrap();
        assert!(close(ct.peak_out, vpk / 2.0 - 0.7));
        let br = supply(Rectifier::Bridge, |_| {}).operating_point().unwrap();
        assert!(close(br.peak_out, vpk - 1.4));
    }

    #[test]
    fn without_a_filter_the_average_is_vp_over_pi_or_twice_that() {
        let none = |t: &mut SupplyInput| t.filter_f = 0.0;
        let hw = supply(Rectifier::HalfWave, none).operating_point().unwrap();
        assert!(hw.ripple.is_none());
        assert!(close(hw.unfiltered_dc, hw.peak_out / PI));
        assert!(close(hw.dc_out, hw.unfiltered_dc));
        assert!((hw.unfiltered_ripple_factor - 1.211).abs() < 1e-3);
        assert!(close(hw.ripple_hz, 60.0));
        let br = supply(Rectifier::Bridge, none).operating_point().unwrap();
        assert!(close(br.unfiltered_dc, 2.0 * br.peak_out / PI));
        assert!((br.unfiltered_ripple_factor - 0.483).abs() < 1e-3);
        assert!(close(br.ripple_hz, 120.0));
    }

    #[test]
    fn a_filter_capacitor_leaves_vp_over_fr_r_c_of_ripple() {
        // Half wave: fr = 60 Hz, so Vr = Vp / (60 · 220 · 1 mF) = Vp · 0.07576.
        let hw = supply(Rectifier::HalfWave, |_| {})
            .operating_point()
            .unwrap();
        let r = hw.ripple.unwrap();
        assert!(close(r.peak_to_peak, hw.peak_out / (60.0 * 220.0 * 1.0e-3)));
        assert!(close(hw.dc_out, hw.peak_out - r.peak_to_peak / 2.0));
        assert!(close(r.rms, r.peak_to_peak / (2.0 * 3f64.sqrt())));
        assert!(close(r.factor, r.rms / hw.dc_out));
        assert!(!r.sags_to_zero);
        // Full wave doubles the ripple frequency, which halves the ripple for the same peak.
        let br = supply(Rectifier::Bridge, |_| {}).operating_point().unwrap();
        let rb = br.ripple.unwrap();
        assert!(close(
            rb.peak_to_peak,
            br.peak_out / (120.0 * 220.0 * 1.0e-3)
        ));
    }

    #[test]
    fn load_current_power_and_the_primary_follow_from_the_dc_level() {
        let op = supply(Rectifier::Bridge, |_| {}).operating_point().unwrap();
        assert!(close(op.load_current, op.dc_out / 220.0));
        assert!(close(op.dc_power, op.dc_out * op.load_current));
        assert!(close(op.primary_current_rms * 120.0, op.dc_power));
    }

    #[test]
    fn peak_inverse_voltage_depends_on_the_wiring_and_on_the_filter() {
        let vpk = 12.0 * SQRT_2;
        let filtered = |rect| supply(rect, |_| {}).operating_point().unwrap().piv;
        let bare = |rect| {
            supply(rect, |t| t.filter_f = 0.0)
                .operating_point()
                .unwrap()
                .piv
        };
        assert!(close(bare(Rectifier::HalfWave), vpk));
        assert!(close(filtered(Rectifier::HalfWave), 2.0 * vpk));
        // 2·(Vpk/2) - Vf for a center tap, whatever the filter does.
        assert!(close(bare(Rectifier::CenterTap), vpk - 0.7));
        assert!(close(filtered(Rectifier::CenterTap), vpk - 0.7));
        assert!(close(bare(Rectifier::Bridge), vpk - 0.7));
    }

    #[test]
    fn a_capacitor_too_small_for_the_load_is_flagged_and_the_ripple_is_capped() {
        let op = supply(Rectifier::HalfWave, |t| t.filter_f = 1.0e-5)
            .operating_point()
            .unwrap();
        let r = op.ripple.unwrap();
        assert!(r.sags_to_zero);
        assert!(close(r.peak_to_peak, op.peak_out));
        assert!(op.dc_out > 0.0);
    }

    #[test]
    fn the_capacitor_for_a_ripple_target_gives_that_ripple_back() {
        let s = supply(Rectifier::CenterTap, |_| {});
        let c = s.capacitor_for_ripple(0.5);
        let again = supply(Rectifier::CenterTap, |t| t.filter_f = c);
        let got = again
            .operating_point()
            .unwrap()
            .ripple
            .unwrap()
            .peak_to_peak;
        assert!(close(got, 0.5));
    }

    #[test]
    fn bad_values_are_rejected() {
        for rect in Rectifier::ALL {
            let bad = |tweak: fn(&mut SupplyInput)| supply(rect, tweak).operating_point();
            assert!(bad(|t| t.primary_rms = 0.0).is_err());
            assert!(bad(|t| t.ratio = -1.0).is_err());
            assert!(bad(|t| t.frequency_hz = 0.0).is_err());
            assert!(bad(|t| t.load_ohm = 0.0).is_err());
            assert!(bad(|t| t.diode_drop_v = -0.1).is_err());
            assert!(bad(|t| t.filter_f = -1.0e-6).is_err());
            assert!(bad(|t| t.primary_rms = f64::NAN).is_err());
            // A drop bigger than the peak: 12 V secondary, 100:1 gives 0.17 V RMS.
            assert!(bad(|t| t.ratio = 1000.0).is_err());
        }
    }

    #[test]
    fn an_unfiltered_half_wave_output_is_zero_for_the_whole_negative_half() {
        let w = supply(Rectifier::HalfWave, |t| t.filter_f = 0.0)
            .waveforms()
            .unwrap();
        assert!((w.duration_s - 2.0 / 60.0).abs() < 1e-12);
        assert_eq!(w.secondary.len(), w.output.len());
        for ((_, vs), (_, vo)) in w.secondary.iter().zip(&w.output) {
            if *vs < 0.0 {
                assert_eq!(*vo, 0.0);
            } else {
                assert!(*vo <= *vs + 1e-9);
            }
        }
        let top = w.output.iter().map(|p| p.1).fold(0.0, f64::max);
        assert!((top - (12.0 * SQRT_2 - 0.7)).abs() < 0.05, "{top}");
    }

    #[test]
    fn an_unfiltered_full_wave_output_has_a_pulse_for_every_half_cycle() {
        for rect in [Rectifier::CenterTap, Rectifier::Bridge] {
            let w = supply(rect, |t| t.filter_f = 0.0).waveforms().unwrap();
            let op = supply(rect, |t| t.filter_f = 0.0)
                .operating_point()
                .unwrap();
            // Four pulses in two cycles: count the rising edges through a small level.
            let level = op.peak_out / 2.0;
            let rises = w
                .output
                .windows(2)
                .filter(|p| p[0].1 < level && p[1].1 >= level)
                .count();
            assert_eq!(rises, 4, "{rect}");
            let top = w.output.iter().map(|p| p.1).fold(0.0, f64::max);
            assert!((top - op.peak_out).abs() < 0.05, "{rect}: {top}");
        }
    }

    #[test]
    fn the_filtered_output_ripples_by_about_the_estimate_and_never_falls_to_the_load_alone() {
        for rect in Rectifier::ALL {
            let s = supply(rect, |_| {});
            let op = s.operating_point().unwrap();
            let est = op.ripple.unwrap().peak_to_peak;
            let w = s.waveforms().unwrap();
            let top = w.output.iter().map(|p| p.1).fold(f64::MIN, f64::max);
            let bottom = w.output.iter().map(|p| p.1).fold(f64::MAX, f64::min);
            assert!((top - op.peak_out).abs() < 0.05, "{rect}: {top}");
            // The stepped circuit droops exponentially, a few percent under the linear estimate.
            let got = top - bottom;
            assert!(
                got < est * 1.02 && got > est * 0.85,
                "{rect}: {got} vs {est}"
            );
            // The mean of the waveform is the DC level, within the estimate's accuracy.
            let mean = w.output.iter().map(|p| p.1).sum::<f64>() / w.output.len() as f64;
            assert!(
                (mean - op.dc_out).abs() < est * 0.2,
                "{rect}: {mean} vs {}",
                op.dc_out
            );
        }
    }

    #[test]
    fn the_secondary_waveform_is_a_sine_of_the_secondary_peak() {
        let w = supply(Rectifier::Bridge, |_| {}).waveforms().unwrap();
        assert!(
            w.secondary[0].1.abs() < 1e-9,
            "starts at a zero crossing, rising"
        );
        let top = w.secondary.iter().map(|p| p.1).fold(f64::MIN, f64::max);
        assert!((top - 12.0 * SQRT_2).abs() < 0.01);
        assert!(
            w.secondary.last().unwrap().1.abs() < 1e-6,
            "two whole cycles"
        );
    }
}
