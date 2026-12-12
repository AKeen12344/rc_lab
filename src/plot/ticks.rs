//! Axis tick placement and number formatting for the log-frequency and dB/phase axes.

use crate::model::units::engineering_parts;

pub(super) fn pick_step(range: f64, steps: &[f64], max_ticks: f64) -> f64 {
    steps
        .iter()
        .copied()
        .find(|s| range / s <= max_ticks)
        .unwrap_or(*steps.last().unwrap_or(&1.0))
}

pub(super) fn ticks(lo: f64, hi: f64, step: f64) -> impl Iterator<Item = f64> {
    let first = (lo / step).ceil() as i64;
    let last = (hi / step).floor() as i64;
    (first..=last).map(move |i| i as f64 * step)
}

/// Evenly spaced ticks on a linear axis, snapped to a 1-2-5 ladder so the labels read
/// like a person chose them (the ohm axes of the impedance-plane plot use this; the
/// decade ladder of [`freq_ticks`] only makes sense on a log frequency axis).
pub(super) fn linear_ticks(lo: f64, hi: f64, max_ticks: f64) -> Vec<f64> {
    let span = hi - lo;
    if !(span.is_finite() && span > 0.0) {
        return Vec::new();
    }
    let rough = span / max_ticks;
    let mag = 10f64.powf(rough.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0]
        .iter()
        .map(|m| m * mag)
        .find(|s| span / s <= max_ticks)
        .unwrap_or(10.0 * mag);
    ticks(lo, hi, step).collect()
}

/// (frequency, is_major, has_label) for the vertical grid.
pub(super) fn freq_ticks(lo: f64, hi: f64) -> Vec<(f64, bool, bool)> {
    let span = hi - lo;
    let mut out = Vec::new();

    // Deeply zoomed in: switch from decade lines to evenly spaced linear ticks.
    if span < 0.3 {
        let (a, b) = (10f64.powf(lo), 10f64.powf(hi));
        let raw = (b - a) / 6.0;
        if !(raw.is_finite() && raw > 0.0) {
            return out;
        }
        let mag = 10f64.powf(raw.log10().floor());
        let step = [1.0, 2.0, 5.0, 10.0]
            .iter()
            .map(|m| m * mag)
            .find(|s| *s >= raw)
            .unwrap_or(10.0 * mag);
        let mut f = (a / step).ceil() * step;
        let mut guard = 0;
        while f <= b && guard < 40 {
            out.push((f, true, true));
            f += step;
            guard += 1;
        }
        return out;
    }

    for d in (lo.floor() as i32)..=(hi.ceil() as i32) {
        let base = 10f64.powi(d);
        for k in 1..=9 {
            let f = base * k as f64;
            let x = f.log10();
            if x < lo || x > hi {
                continue;
            }
            let major = k == 1;
            if !major && span > 4.0 {
                continue;
            }
            let labeled = major || span < 1.0 || (span < 2.0 && (k == 2 || k == 5));
            out.push((f, major, labeled));
        }
    }
    out
}

// Axis labels and hover readouts use the same engineering ladder as everything else
// (`src/model/units.rs`), so a marker at 1.59 kHz reads the same on the plot as in the
// result panel.

pub(super) fn fmt_tick(f: f64) -> String {
    let (mantissa, prefix) = engineering_parts(f, 3);
    format!("{mantissa}{prefix}")
}

pub(super) fn fmt_hz(f: f64) -> String {
    let (mantissa, prefix) = engineering_parts(f, 3);
    format!("{mantissa} {prefix}Hz")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_ticks_snap_to_a_one_two_five_ladder() {
        // 100 / 6 ≈ 16.7 per tick, so the ladder picks 20 and lands exactly on both ends.
        assert_eq!(
            linear_ticks(0.0, 100.0, 6.0),
            vec![0.0, 20.0, 40.0, 60.0, 80.0, 100.0]
        );
    }

    #[test]
    fn linear_ticks_stay_inside_the_axis_range() {
        // Neither end is a multiple of the step, so the first tick starts above `lo`
        // and the last stops below `hi` instead of drawing outside the panel.
        assert_eq!(linear_ticks(3.0, 97.0, 6.0), vec![20.0, 40.0, 60.0, 80.0]);
    }

    #[test]
    fn linear_ticks_of_a_degenerate_range_are_empty() {
        assert!(linear_ticks(5.0, 5.0, 6.0).is_empty());
        assert!(linear_ticks(5.0, f64::NAN, 6.0).is_empty());
    }
}
