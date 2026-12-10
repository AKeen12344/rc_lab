//! Axis tick placement and number formatting for the log-frequency and dB/phase axes.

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

pub(super) fn trim_num(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

pub(super) fn fmt_tick(f: f64) -> String {
    if f < 0.01 {
        return format!("{f:.0e}");
    }
    let (v, suffix) = if f >= 1e9 {
        (f / 1e9, "G")
    } else if f >= 1e6 {
        (f / 1e6, "M")
    } else if f >= 1e3 {
        (f / 1e3, "k")
    } else {
        (f, "")
    };
    format!("{}{}", trim_num(v, 3), suffix)
}

pub(super) fn fmt_hz(f: f64) -> String {
    let (v, unit) = if f >= 1e6 {
        (f / 1e6, "MHz")
    } else if f >= 1e3 {
        (f / 1e3, "kHz")
    } else {
        (f, "Hz")
    };
    format!("{} {}", trim_num(v, 3), unit)
}
