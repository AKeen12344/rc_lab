//! Pure model of a transformer-fed rectifier power supply, in three wirings: half wave, full wave
//! with a center-tapped transformer, and full wave with a bridge, followed by one of the
//! [`Filter`]s: none, a capacitor, a series inductor, a Pi (C-L-C or C-R-C) or a capacitor
//! with a Zener regulator. No Iced or plotting dependencies.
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
//! * With a series inductor L: full wave has Vdc = 2·Vp(out) / π and a ripple whose main
//!   component, at fr, is 4·Vp(out) / (3π) · R / |R + j2π·fr·L|. Half wave has no such
//!   formula (the diode conducts past the half cycle), so it is stepped through time.
//! * Pi: C1 sees Vr1 = Vp(out) / (fr · R · C1), and Vdc = Vp(out) - Vr1 / 2. The main
//!   component of that ripple, Vr1 / π, is divided by L and C2 ∥ R before the load.
//! * C-R-C Pi: C1 is discharged by Rs + R, the DC is divided by R / (R + Rs), and the ripple's
//!   main component by |1 + Rs/R + j2π·fr·Rs·C2|.
//! * Zener: C1 feeds the load through Rs. Vr = (Vp(out) - Vz) / (fr · Rs · C1), and the output
//!   holds at Vz while the current through Rs at the trough still covers the load's.
//! * Peak inverse voltage: Vpk for half wave without a capacitor and twice that with one (the
//!   capacitor holds the cathode at the peak while the secondary swings the other way),
//!   2·Vpk - Vf for a center tap and Vpk - Vf for the bridge.
//!
//! [`PowerSupply::waveforms`] does not use those estimates: it steps the circuit through time
//! (the capacitor charges to every peak and discharges into the load between them), so the
//! drawn ripple is the real one, a little smaller than the estimate when the ripple is large.
use std::f64::consts::{PI, SQRT_2};
use std::fmt;
use uom::si::{
    capacitance::farad,
    electric_potential::volt,
    electrical_resistance::ohm,
    f64::{Capacitance, ElectricPotential, ElectricalResistance, Frequency, Inductance, Ratio},
    frequency::hertz,
    inductance::henry,
    ratio::ratio as ratio_unit,
};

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

/// What sits between the rectifier and the load.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    None,
    /// C1 across the load.
    Capacitor,
    /// L in series with the load.
    Inductor,
    /// C1, then L in series, then C2 across the load.
    Pi,
    /// C1, then Rs in series, then C2 across the load.
    PiRc,
    /// C1, then Rs in series, then a Zener diode across the load.
    Zener,
}

impl Filter {
    pub const ALL: [Filter; 6] = [
        Self::None,
        Self::Capacitor,
        Self::Inductor,
        Self::Pi,
        Self::PiRc,
        Self::Zener,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Capacitor => "Capacitor",
            Self::Inductor => "Inductor",
            Self::Pi => "Pi (C-L-C)",
            Self::PiRc => "Pi (C-R-C)",
            Self::Zener => "Zener regulated",
        }
    }

    /// Whether a capacitor sits right after the rectifier and holds its peak.
    pub fn has_input_capacitor(self) -> bool {
        matches!(self, Self::Capacitor | Self::Pi | Self::PiRc | Self::Zener)
    }

    pub fn has_inductor(self) -> bool {
        matches!(self, Self::Inductor | Self::Pi)
    }
}

impl fmt::Display for Filter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SupplyInput {
    /// Mains (primary) voltage, RMS.
    primary_rms: ElectricPotential,
    /// Whole-winding turns ratio Np:Ns, as on the transformer page.
    ratio: Ratio,
    /// Mains frequency.
    frequency_hz: Frequency,
    /// Forward drop of one diode, in volts.
    diode_drop_v: ElectricPotential,
    /// The load across the output, in ohms.
    load_ohm: ElectricalResistance,
    /// The capacitor after the rectifier (C1), in farads.
    filter_f: Capacitance,
    /// The series inductor, in henries.
    inductance_h: Inductance,
    /// The Pi filters' second capacitor (C2), in farads.
    filter2_f: Capacitance,
    /// The series resistor of the C-R-C Pi or the Zener regulator, in ohms.
    series_ohm: ElectricalResistance,
    /// The Zener voltage.
    zener_v: ElectricPotential,
}

impl Default for SupplyInput {
    fn default() -> Self {
        Self::new(
            120.0,
            10.0,
            60.0,
            0.7,
            220.0,
            [1.0e-3, 100.0e-3, 470.0e-6, 47.0, 5.1],
        )
    }
}

impl SupplyInput {
    /// Builds an input from base-SI numbers. `aux` is C1, L, C2, Rs and the Zener voltage.
    pub fn new(
        primary_rms: f64,
        ratio: f64,
        frequency_hz: f64,
        diode_drop_v: f64,
        load_ohm: f64,
        aux: [f64; 5],
    ) -> Self {
        Self {
            primary_rms: ElectricPotential::new::<volt>(primary_rms),
            ratio: Ratio::new::<ratio_unit>(ratio),
            frequency_hz: Frequency::new::<hertz>(frequency_hz),
            diode_drop_v: ElectricPotential::new::<volt>(diode_drop_v),
            load_ohm: ElectricalResistance::new::<ohm>(load_ohm),
            filter_f: Capacitance::new::<farad>(aux[0]),
            inductance_h: Inductance::new::<henry>(aux[1]),
            filter2_f: Capacitance::new::<farad>(aux[2]),
            series_ohm: ElectricalResistance::new::<ohm>(aux[3]),
            zener_v: ElectricPotential::new::<volt>(aux[4]),
        }
    }

    pub fn with_primary_rms(mut self, primary_rms: f64) -> Self {
        self.primary_rms = ElectricPotential::new::<volt>(primary_rms);
        self
    }

    pub fn with_ratio(mut self, ratio: f64) -> Self {
        self.ratio = Ratio::new::<ratio_unit>(ratio);
        self
    }

    pub fn with_frequency_hz(mut self, frequency_hz: f64) -> Self {
        self.frequency_hz = Frequency::new::<hertz>(frequency_hz);
        self
    }

    pub fn with_diode_drop_v(mut self, diode_drop_v: f64) -> Self {
        self.diode_drop_v = ElectricPotential::new::<volt>(diode_drop_v);
        self
    }

    pub fn with_load_ohm(mut self, load_ohm: f64) -> Self {
        self.load_ohm = ElectricalResistance::new::<ohm>(load_ohm);
        self
    }

    pub fn with_filter_f(mut self, filter_f: f64) -> Self {
        self.filter_f = Capacitance::new::<farad>(filter_f);
        self
    }

    pub fn with_inductance_h(mut self, inductance_h: f64) -> Self {
        self.inductance_h = Inductance::new::<henry>(inductance_h);
        self
    }

    pub fn with_filter2_f(mut self, filter2_f: f64) -> Self {
        self.filter2_f = Capacitance::new::<farad>(filter2_f);
        self
    }

    pub fn with_series_ohm(mut self, series_ohm: f64) -> Self {
        self.series_ohm = ElectricalResistance::new::<ohm>(series_ohm);
        self
    }

    pub fn with_zener_v(mut self, zener_v: f64) -> Self {
        self.zener_v = ElectricPotential::new::<volt>(zener_v);
        self
    }

    pub fn set_primary_rms(&mut self, primary_rms: f64) {
        self.primary_rms = ElectricPotential::new::<volt>(primary_rms);
    }

    pub fn set_ratio(&mut self, ratio: f64) {
        self.ratio = Ratio::new::<ratio_unit>(ratio);
    }

    pub fn set_frequency_hz(&mut self, frequency_hz: f64) {
        self.frequency_hz = Frequency::new::<hertz>(frequency_hz);
    }

    pub fn set_diode_drop_v(&mut self, diode_drop_v: f64) {
        self.diode_drop_v = ElectricPotential::new::<volt>(diode_drop_v);
    }

    pub fn set_load_ohm(&mut self, load_ohm: f64) {
        self.load_ohm = ElectricalResistance::new::<ohm>(load_ohm);
    }

    pub fn set_filter_f(&mut self, filter_f: f64) {
        self.filter_f = Capacitance::new::<farad>(filter_f);
    }

    pub fn set_inductance_h(&mut self, inductance_h: f64) {
        self.inductance_h = Inductance::new::<henry>(inductance_h);
    }

    pub fn set_filter2_f(&mut self, filter2_f: f64) {
        self.filter2_f = Capacitance::new::<farad>(filter2_f);
    }

    pub fn set_series_ohm(&mut self, series_ohm: f64) {
        self.series_ohm = ElectricalResistance::new::<ohm>(series_ohm);
    }

    pub fn set_zener_v(&mut self, zener_v: f64) {
        self.zener_v = ElectricPotential::new::<volt>(zener_v);
    }

    pub fn primary_rms(&self) -> f64 {
        self.primary_rms.get::<volt>()
    }

    pub fn ratio(&self) -> f64 {
        self.ratio.get::<ratio_unit>()
    }

    pub fn frequency_hz(&self) -> f64 {
        self.frequency_hz.get::<hertz>()
    }

    pub fn diode_drop_v(&self) -> f64 {
        self.diode_drop_v.get::<volt>()
    }

    pub fn load_ohm(&self) -> f64 {
        self.load_ohm.get::<ohm>()
    }

    pub fn filter_f(&self) -> f64 {
        self.filter_f.get::<farad>()
    }

    pub fn inductance_h(&self) -> f64 {
        self.inductance_h.get::<henry>()
    }

    pub fn filter2_f(&self) -> f64 {
        self.filter2_f.get::<farad>()
    }

    pub fn series_ohm(&self) -> f64 {
        self.series_ohm.get::<ohm>()
    }

    pub fn zener_v(&self) -> f64 {
        self.zener_v.get::<volt>()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PowerSupply {
    pub input: SupplyInput,
    pub rectifier: Rectifier,
    pub filter: Filter,
}

/// The Zener regulator's currents and powers.
#[derive(Debug, Clone, Copy)]
pub struct Regulator {
    /// The average across C1, ahead of the series resistor.
    pub input_dc: f64,
    /// Through the series resistor.
    pub series_current: f64,
    /// What the load does not take goes through the Zener.
    pub zener_current: f64,
    pub zener_power: f64,
    pub series_power: f64,
    /// False when the trough of C1's ripple cannot hold the Zener in breakdown.
    pub regulating: bool,
}

/// The ripple left at the load.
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
    /// The DC lost across the C-R-C Pi's series resistor.
    pub series_drop_v: Option<f64>,
    pub rectifier: Rectifier,
    pub filter: Filter,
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
    /// The ripple at the load; `None` with no filter.
    pub ripple: Option<Ripple>,
    /// The ripple on C1, peak to peak, for the filters that have one.
    pub input_ripple_pp: Option<f64>,
    pub regulator: Option<Regulator>,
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

struct Filtered {
    dc: f64,
    ripple: Option<Ripple>,
    input_ripple_pp: Option<f64>,
    regulator: Option<Regulator>,
}

impl Ripple {
    fn new(peak_to_peak: f64, rms: f64, dc: f64, sags_to_zero: bool) -> Self {
        Self {
            peak_to_peak,
            rms,
            factor: rms / dc,
            sags_to_zero,
        }
    }
}

/// Cycles stepped before the ones shown, to reach steady state.
const WARM_UP_CYCLES: usize = 60;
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
        positive(i.primary_rms(), "Primary voltage")?;
        positive(i.ratio(), "Turns ratio")?;
        positive(i.frequency_hz(), "Frequency")?;
        positive(i.load_ohm(), "Load")?;
        if !i.diode_drop_v().is_finite() || i.diode_drop_v() < 0.0 {
            return Err("Diode drop must be finite and not negative.".into());
        }
        if self.filter.has_input_capacitor() {
            positive(i.filter_f(), "Filter capacitor")?;
        }
        if self.filter.has_inductor() {
            positive(i.inductance_h(), "Inductance")?;
        }
        if matches!(self.filter, Filter::Pi | Filter::PiRc) {
            positive(i.filter2_f(), "Second capacitor")?;
        }
        if matches!(self.filter, Filter::PiRc | Filter::Zener) {
            positive(i.series_ohm(), "Series resistor")?;
        }
        if self.filter == Filter::Zener {
            positive(i.zener_v(), "Zener voltage")?;
        }
        let peak_out = self.peak_out();
        if peak_out <= 0.0 {
            return Err(format!(
                "The diode drop ({:.3} V in all) is as large as the peak the rectifier sees, \
                 so nothing conducts.",
                self.input.diode_drop_v() * self.rectifier.diodes_in_path()
            ));
        }
        if self.filter == Filter::Zener && i.zener_v() >= peak_out {
            return Err(format!(
                "The Zener voltage must be below the rectified peak ({peak_out:.3} V)."
            ));
        }
        Ok(())
    }

    /// Across the whole secondary, RMS.
    pub fn secondary_rms(&self) -> f64 {
        self.input.primary_rms() / self.input.ratio()
    }

    pub fn secondary_peak(&self) -> f64 {
        self.secondary_rms() * SQRT_2
    }

    /// Peak at the load, after the diode drop(s). Can come out zero or negative for a drop that
    /// is too big, which [`validate`](Self::validate) rejects.
    pub fn peak_out(&self) -> f64 {
        self.secondary_peak() * self.rectifier.section_share()
            - self.rectifier.diodes_in_path() * self.input.diode_drop_v()
    }

    pub fn ripple_hz(&self) -> f64 {
        self.input.frequency_hz() * self.rectifier.pulses_per_cycle()
    }

    /// What drives a series inductor while its diodes conduct: unlike
    /// [`rectified`](Self::rectified), it may go below zero.
    fn source(&self, secondary_v: f64) -> f64 {
        let drop = self.rectifier.diodes_in_path() * self.input.diode_drop_v();
        let v = match self.rectifier {
            Rectifier::HalfWave => secondary_v,
            Rectifier::CenterTap => secondary_v.abs() * 0.5,
            Rectifier::Bridge => secondary_v.abs(),
        };
        v - drop
    }

    /// The inductor that brings a full wave supply's ripple factor down to `factor`, from
    /// factor = (√2 / 3) / √(1 + (2π·fr·L / R)²). `None` if it is already below that.
    pub fn inductance_for_ripple_factor(&self, factor: f64) -> Option<f64> {
        let ratio = SQRT_2 / 3.0 / factor;
        (ratio > 1.0).then(|| {
            self.input.load_ohm() * (ratio * ratio - 1.0).sqrt() / (2.0 * PI * self.ripple_hz())
        })
    }

    /// The filter capacitor that leaves `ripple_pp` volts peak to peak, from
    /// C = Vp(out) / (fr · R · Vr).
    pub fn capacitor_for_ripple(&self, ripple_pp: f64) -> f64 {
        self.peak_out() / (self.ripple_hz() * self.input.load_ohm() * ripple_pp)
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
        let out = self.filtered(unfiltered_dc)?;
        let dc_out = out.dc;
        let load_current = dc_out / i.load_ohm();
        let dc_power = dc_out * load_current;
        let series_drop_v = (self.filter == Filter::PiRc).then_some(load_current * i.series_ohm());
        // A series resistor or a regulator draws more than the load gets.
        let input_power = out.regulator.map_or(
            (dc_out + series_drop_v.unwrap_or(0.0)) * load_current,
            |z| z.input_dc * z.series_current,
        );

        let piv = match r {
            Rectifier::HalfWave if self.filter.has_input_capacitor() => 2.0 * section_peak,
            Rectifier::HalfWave => section_peak,
            Rectifier::CenterTap => 2.0 * section_peak - i.diode_drop_v(),
            Rectifier::Bridge => section_peak - i.diode_drop_v(),
        };

        Ok(SupplyOperatingPoint {
            rectifier: r,
            filter: self.filter,
            secondary_rms,
            secondary_peak,
            section_peak,
            peak_out,
            ripple_hz,
            unfiltered_dc,
            unfiltered_rms,
            unfiltered_ripple_factor,
            ripple: out.ripple,
            input_ripple_pp: out.input_ripple_pp,
            regulator: out.regulator,
            series_drop_v,
            dc_out,
            load_current,
            dc_power,
            piv,
            primary_current_rms: input_power / i.primary_rms(),
        })
    }

    /// How far C1 droops between peaks as a share of the peak, when `load_ohm` discharges it.
    fn droop(&self, load_ohm: f64) -> f64 {
        1.0 / (self.ripple_hz() * load_ohm * self.input.filter_f())
    }

    /// The output of the chosen filter.
    fn filtered(&self, unfiltered_dc: f64) -> Result<Filtered, String> {
        let i = &self.input;
        let peak = self.peak_out();
        Ok(match self.filter {
            Filter::None => Filtered {
                dc: unfiltered_dc,
                ripple: None,
                input_ripple_pp: None,
                regulator: None,
            },
            Filter::Capacitor => {
                let droop = self.droop(i.load_ohm());
                let pp = peak * droop.min(1.0);
                let dc = peak - pp / 2.0;
                Filtered {
                    dc,
                    ripple: Some(Ripple::new(pp, pp / (2.0 * 3f64.sqrt()), dc, droop >= 1.0)),
                    input_ripple_pp: Some(pp),
                    regulator: None,
                }
            }
            Filter::Inductor => self.choke(unfiltered_dc)?,
            Filter::Pi => self.pi_filter(),
            Filter::PiRc => self.rc_pi_filter(),
            Filter::Zener => self.zener(),
        })
    }

    fn choke(&self, unfiltered_dc: f64) -> Result<Filtered, String> {
        let i = &self.input;
        let (dc, ripple) = if self.rectifier.is_full_wave() {
            let reactance = 2.0 * PI * self.ripple_hz() * i.inductance_h();
            let amplitude =
                4.0 * self.peak_out() / (3.0 * PI) * i.load_ohm() / i.load_ohm().hypot(reactance);
            let ripple = Ripple::new(2.0 * amplitude, amplitude / SQRT_2, unfiltered_dc, false);
            (unfiltered_dc, ripple)
        } else {
            // No closed form: measure the stepped circuit.
            let out = self.simulate().output;
            let n = out.len() as f64;
            let dc = out.iter().map(|p| p.1).sum::<f64>() / n;
            let rms = (out.iter().map(|p| (p.1 - dc).powi(2)).sum::<f64>() / n).sqrt();
            let top = out.iter().map(|p| p.1).fold(f64::MIN, f64::max);
            let bottom = out.iter().map(|p| p.1).fold(f64::MAX, f64::min);
            (dc, Ripple::new(top - bottom, rms, dc, false))
        };
        Ok(Filtered {
            dc,
            ripple: Some(ripple),
            input_ripple_pp: None,
            regulator: None,
        })
    }

    fn pi_filter(&self) -> Filtered {
        let i = &self.input;
        let droop = self.droop(i.load_ohm());
        let input_pp = self.peak_out() * droop.min(1.0);
        let dc = self.peak_out() - input_pp / 2.0;
        let w = 2.0 * PI * self.ripple_hz();
        // |1 / (1 - w²LC2 + jwL/R)|, the L and C2 ∥ R divider.
        let divider = 1.0
            / (1.0 - w * w * i.inductance_h() * i.filter2_f())
                .hypot(w * i.inductance_h() / i.load_ohm());
        let amplitude = input_pp / PI * divider;
        Filtered {
            dc,
            ripple: Some(Ripple::new(
                2.0 * amplitude,
                amplitude / SQRT_2,
                dc,
                droop >= 1.0,
            )),
            input_ripple_pp: Some(input_pp),
            regulator: None,
        }
    }

    fn rc_pi_filter(&self) -> Filtered {
        let i = &self.input;
        let droop = self.droop(i.load_ohm() + i.series_ohm());
        let input_pp = self.peak_out() * droop.min(1.0);
        let input_dc = self.peak_out() - input_pp / 2.0;
        let dc = input_dc * i.load_ohm() / (i.load_ohm() + i.series_ohm());
        let w = 2.0 * PI * self.ripple_hz();
        let divider =
            1.0 / (1.0 + i.series_ohm() / i.load_ohm()).hypot(w * i.series_ohm() * i.filter2_f());
        let amplitude = input_pp / PI * divider;
        Filtered {
            dc,
            ripple: Some(Ripple::new(
                2.0 * amplitude,
                amplitude / SQRT_2,
                dc,
                droop >= 1.0,
            )),
            input_ripple_pp: Some(input_pp),
            regulator: None,
        }
    }

    fn zener(&self) -> Filtered {
        let i = &self.input;
        let peak = self.peak_out();
        let droop = self.droop(i.series_ohm());
        let input_pp = ((peak - i.zener_v()) * droop).min(peak);
        let input_dc = peak - input_pp / 2.0;
        let load_at_vz = i.zener_v() / i.load_ohm();
        let regulating = (peak - input_pp - i.zener_v()) / i.series_ohm() >= load_at_vz;
        let divider = i.load_ohm() / (i.load_ohm() + i.series_ohm());
        let (dc, output_pp) = if regulating {
            (i.zener_v(), 0.0)
        } else {
            // The Zener drops out, leaving Rs and the load as a divider.
            ((input_dc * divider).min(i.zener_v()), input_pp * divider)
        };
        let series_current = (input_dc - dc) / i.series_ohm();
        let zener_current = (series_current - dc / i.load_ohm()).max(0.0);
        Filtered {
            dc,
            ripple: Some(Ripple::new(
                output_pp,
                output_pp / (2.0 * 3f64.sqrt()),
                dc,
                droop >= 1.0,
            )),
            input_ripple_pp: Some(input_pp),
            regulator: Some(Regulator {
                input_dc,
                series_current,
                zener_current,
                zener_power: dc * zener_current,
                series_power: series_current * series_current * i.series_ohm(),
                regulating,
            }),
        }
    }

    /// The rectified voltage at an instant with no filter: what the diodes pass.
    fn rectified(&self, secondary_v: f64) -> f64 {
        let drop = self.rectifier.diodes_in_path() * self.input.diode_drop_v();
        let v = match self.rectifier {
            Rectifier::HalfWave => secondary_v,
            Rectifier::CenterTap => secondary_v.abs() * 0.5,
            Rectifier::Bridge => secondary_v.abs(),
        };
        (v - drop).max(0.0)
    }

    /// Two cycles in steady state: the secondary, and the output across the load, from
    /// stepping the circuit through time with ideal parts.
    pub fn waveforms(&self) -> Result<SupplyWaveforms, String> {
        self.validate()?;
        Ok(self.simulate())
    }

    fn simulate(&self) -> SupplyWaveforms {
        let i = &self.input;
        let dt = 1.0 / i.frequency_hz() / SAMPLES_PER_CYCLE as f64;
        let peak = self.secondary_peak();
        let at = |step: usize| peak * (2.0 * PI * i.frequency_hz() * step as f64 * dt).sin();
        let mut circuit = Stepper::new(self, dt);
        let warm_up = WARM_UP_CYCLES * SAMPLES_PER_CYCLE;
        for step in 0..warm_up {
            circuit.step(self, at(step));
        }
        let steps = CYCLES_SHOWN * SAMPLES_PER_CYCLE;
        let mut secondary = Vec::with_capacity(steps + 1);
        let mut output = Vec::with_capacity(steps + 1);
        for step in 0..=steps {
            // The warm-up is whole cycles, so the phase carries on from where it stopped.
            let t = step as f64 * dt;
            secondary.push((t, at(warm_up + step)));
            output.push((t, circuit.step(self, at(warm_up + step))));
        }
        SupplyWaveforms {
            duration_s: steps as f64 * dt,
            secondary,
            output,
        }
    }
}

/// The state of the filter as it is stepped through time.
struct Stepper {
    /// Sub-steps per sample, so a fast L-C is still followed.
    substeps: usize,
    h: f64,
    /// Across C1.
    v1: f64,
    /// Through the inductor.
    current: f64,
    /// Across C2.
    v2: f64,
}

impl Stepper {
    fn new(supply: &PowerSupply, dt: f64) -> Self {
        let i = &supply.input;
        let substeps = if supply.filter == Filter::Pi {
            let natural = (i.inductance_h() * i.filter_f().min(i.filter2_f())).sqrt();
            (dt / (0.1 * natural)).ceil().clamp(1.0, 50.0) as usize
        } else {
            1
        };
        // Start near where the Pi settles, so its slow ringing has died by the time it shows.
        let start = if matches!(supply.filter, Filter::Pi | Filter::PiRc) {
            supply.peak_out() * (1.0 - 0.5 * supply.droop(i.load_ohm()).min(1.0))
        } else {
            0.0
        };
        // C2 sits below C1 by what the series resistor drops.
        let second = if supply.filter == Filter::PiRc {
            start * i.load_ohm() / (i.load_ohm() + i.series_ohm())
        } else {
            start
        };
        Self {
            substeps,
            h: dt / substeps as f64,
            v1: start,
            current: start / i.load_ohm(),
            v2: second,
        }
    }

    /// Advances one sample with the secondary at `secondary_v`; returns the load voltage.
    fn step(&mut self, supply: &PowerSupply, secondary_v: f64) -> f64 {
        let i = &supply.input;
        let rect = supply.rectified(secondary_v);
        let h = self.h;
        match supply.filter {
            Filter::None => rect,
            Filter::Capacitor => {
                self.v1 = rect.max(self.v1 * (-h / (i.load_ohm() * i.filter_f())).exp());
                self.v1
            }
            Filter::Inductor => {
                // The inductor keeps the diode on into the negative half, until its current
                // runs out: the source is then the secondary less the drop, not clamped.
                let source = supply.source(secondary_v);
                self.current = ((self.current + h * source / i.inductance_h())
                    / (1.0 + h * i.load_ohm() / i.inductance_h()))
                .max(0.0);
                self.current * i.load_ohm()
            }
            Filter::Pi => {
                for _ in 0..self.substeps {
                    // Backward Euler: stable however small L and C are.
                    self.v1 = rect.max(self.v1 - h * self.current / i.filter_f());
                    let lc = h * h / (i.inductance_h() * i.filter2_f());
                    self.v2 = (self.v2 + h / i.filter2_f() * self.current + lc * self.v1)
                        / (1.0 + h / (i.load_ohm() * i.filter2_f()) + lc);
                    self.current += h * (self.v1 - self.v2) / i.inductance_h();
                }
                self.v2
            }
            Filter::PiRc => {
                // Backward Euler on both capacitors at once: stable for any Rs.
                let a = h / (i.series_ohm() * i.filter_f());
                let b = h / (i.series_ohm() * i.filter2_f());
                let c = h / (i.load_ohm() * i.filter2_f());
                let det = (1.0 + a) * (1.0 + b + c) - a * b;
                let free = (self.v1 * (1.0 + b + c) + a * self.v2) / det;
                (self.v1, self.v2) = if free >= rect {
                    (free, (b * self.v1 + (1.0 + a) * self.v2) / det)
                } else {
                    // The diodes are on and hold C1.
                    (rect, (self.v2 + b * rect) / (1.0 + b + c))
                };
                self.v2
            }
            Filter::Zener => {
                let divider = i.load_ohm() / (i.load_ohm() + i.series_ohm());
                let out = (self.v1 * divider).min(i.zener_v());
                let drawn = (self.v1 - out) / i.series_ohm();
                self.v1 = rect.max(self.v1 - h * drawn / i.filter_f());
                (self.v1 * divider).min(i.zener_v())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn supply(rectifier: Rectifier, tweak: impl FnOnce(&mut SupplyInput)) -> PowerSupply {
        with(rectifier, Filter::Capacitor, tweak)
    }

    fn with(
        rectifier: Rectifier,
        filter: Filter,
        tweak: impl FnOnce(&mut SupplyInput),
    ) -> PowerSupply {
        let mut input = SupplyInput::default(); // 120 V, 10:1, 60 Hz, 0.7 V, 220 Ω, 1000 µF
        tweak(&mut input);
        PowerSupply {
            input,
            rectifier,
            filter,
        }
    }

    /// Mean and peak to peak of a waveform.
    fn measured(s: &PowerSupply) -> (f64, f64) {
        let out = s.waveforms().unwrap().output;
        let mean = out.iter().map(|p| p.1).sum::<f64>() / out.len() as f64;
        let top = out.iter().map(|p| p.1).fold(f64::MIN, f64::max);
        let bottom = out.iter().map(|p| p.1).fold(f64::MAX, f64::min);
        (mean, top - bottom)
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
        let hw = with(Rectifier::HalfWave, Filter::None, |_| {})
            .operating_point()
            .unwrap();
        assert!(hw.ripple.is_none());
        assert!(close(hw.unfiltered_dc, hw.peak_out / PI));
        assert!(close(hw.dc_out, hw.unfiltered_dc));
        assert!((hw.unfiltered_ripple_factor - 1.211).abs() < 1e-3);
        assert!(close(hw.ripple_hz, 60.0));
        let br = with(Rectifier::Bridge, Filter::None, |_| {})
            .operating_point()
            .unwrap();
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
            with(rect, Filter::None, |_| {})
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
        let op = supply(Rectifier::HalfWave, |t| t.set_filter_f(1.0e-5))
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
        let again = supply(Rectifier::CenterTap, |t| t.set_filter_f(c));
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
            assert!(bad(|t| t.set_primary_rms(0.0)).is_err());
            assert!(bad(|t| t.set_ratio(-1.0)).is_err());
            assert!(bad(|t| t.set_frequency_hz(0.0)).is_err());
            assert!(bad(|t| t.set_load_ohm(0.0)).is_err());
            assert!(bad(|t| t.set_diode_drop_v(-0.1)).is_err());
            assert!(bad(|t| t.set_filter_f(0.0)).is_err());
            assert!(bad(|t| t.set_primary_rms(f64::NAN)).is_err());
            // A drop bigger than the peak: 12 V secondary, 100:1 gives 0.17 V RMS.
            assert!(bad(|t| t.set_ratio(1000.0)).is_err());
        }
    }

    #[test]
    fn an_unfiltered_half_wave_output_is_zero_for_the_whole_negative_half() {
        let w = with(Rectifier::HalfWave, Filter::None, |_| {})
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
            let w = with(rect, Filter::None, |_| {}).waveforms().unwrap();
            let op = with(rect, Filter::None, |_| {}).operating_point().unwrap();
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

    #[test]
    fn a_choke_keeps_the_average_and_cuts_the_ripple_as_the_formula_says() {
        for rect in [Rectifier::CenterTap, Rectifier::Bridge] {
            let s = with(rect, Filter::Inductor, |t| t.set_load_ohm(47.0));
            let op = s.operating_point().unwrap();
            assert!(close(op.dc_out, 2.0 * op.peak_out / PI));
            let (mean, pp) = measured(&s);
            let r = op.ripple.unwrap();
            assert!((mean / op.dc_out - 1.0).abs() < 0.06, "{rect}: {mean}");
            assert!((pp / r.peak_to_peak - 1.0).abs() < 0.2, "{rect}: {pp}");
            let l = s.inductance_for_ripple_factor(r.factor).unwrap();
            assert!((l / s.input.inductance_h() - 1.0).abs() < 1e-9);
        }
        let s = with(Rectifier::Bridge, Filter::Inductor, |_| {});
        assert!(s.inductance_for_ripple_factor(0.9).is_none());
    }

    #[test]
    fn a_half_wave_choke_lowers_the_average_below_the_resistive_one() {
        let s = with(Rectifier::HalfWave, Filter::Inductor, |_| {});
        let op = s.operating_point().unwrap();
        assert!(op.dc_out > 0.0 && op.dc_out < op.unfiltered_dc, "{op:?}");
        assert!(close(op.piv, op.section_peak));
    }

    #[test]
    fn a_pi_filter_has_far_less_ripple_than_its_first_capacitor() {
        for rect in Rectifier::ALL {
            let s = with(rect, Filter::Pi, |_| {});
            let op = s.operating_point().unwrap();
            let out = op.ripple.unwrap().peak_to_peak;
            let first = op.input_ripple_pp.unwrap();
            assert!(out < first / 5.0, "{rect}: {out} vs {first}");
            let (mean, pp) = measured(&s);
            assert!(
                (mean / op.dc_out - 1.0).abs() < 0.08,
                "{rect}: {mean} {op:?}"
            );
            assert!(pp < first / 3.0 && pp > out / 3.0, "{rect}: {pp} vs {out}");
        }
    }

    #[test]
    fn a_tiny_inductor_and_capacitors_still_step_stably() {
        let s = with(Rectifier::Bridge, Filter::Pi, |t| {
            t.set_inductance_h(1.0e-6);
            t.set_filter_f(1.0e-6);
            t.set_filter2_f(1.0e-6);
        });
        let out = s.waveforms().unwrap().output;
        let top = s.secondary_peak() * 2.0;
        assert!(out.iter().all(|p| p.1.is_finite() && p.1.abs() < top));
    }

    #[test]
    fn an_rc_pi_drops_dc_across_rs_and_smooths_the_ripple() {
        for rect in Rectifier::ALL {
            let s = with(rect, Filter::PiRc, |t| t.set_series_ohm(22.0));
            let op = s.operating_point().unwrap();
            let first = op.input_ripple_pp.unwrap();
            let drop = op.series_drop_v.unwrap();
            assert!(close(drop, op.load_current * 22.0));
            assert!(close(op.dc_out + drop, op.peak_out - first / 2.0));
            assert!(close(
                op.primary_current_rms * 120.0,
                (op.dc_out + drop) * op.load_current
            ));
            let out = op.ripple.unwrap().peak_to_peak;
            assert!(out < first / 4.0, "{rect}: {out} vs {first}");
            let (mean, pp) = measured(&s);
            assert!(
                (mean / op.dc_out - 1.0).abs() < 0.08,
                "{rect}: {mean} {op:?}"
            );
            assert!(pp < first / 2.0 && pp > out / 3.0, "{rect}: {pp} vs {out}");
        }
        let none = with(Rectifier::Bridge, Filter::Pi, |_| {});
        assert!(none.operating_point().unwrap().series_drop_v.is_none());
    }

    #[test]
    fn a_zener_holds_the_output_and_splits_the_current_with_the_load() {
        for rect in Rectifier::ALL {
            let s = with(rect, Filter::Zener, |_| {});
            let op = s.operating_point().unwrap();
            let z = op.regulator.unwrap();
            assert!(z.regulating, "{rect}: {op:?}");
            assert!(close(op.dc_out, 5.1));
            assert!(close(z.series_current, (z.input_dc - 5.1) / 47.0));
            assert!(close(z.series_current, z.zener_current + op.load_current));
            assert!(close(z.zener_power, 5.1 * z.zener_current));
            let (mean, pp) = measured(&s);
            assert!(
                (mean - 5.1).abs() < 1e-6 && pp < 1e-6,
                "{rect}: {mean} {pp}"
            );
        }
    }

    #[test]
    fn a_zener_with_too_big_a_series_resistor_drops_out() {
        let s = with(Rectifier::Bridge, Filter::Zener, |t| {
            t.set_series_ohm(2000.0)
        });
        let op = s.operating_point().unwrap();
        let z = op.regulator.unwrap();
        assert!(!z.regulating);
        assert!(op.dc_out < 5.1);
        assert!(z.zener_current.abs() < 1e-12);
        assert!(
            with(Rectifier::Bridge, Filter::Zener, |t| t.set_zener_v(100.0))
                .validate()
                .is_err()
        );
    }
}
