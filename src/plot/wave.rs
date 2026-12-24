//! A plain voltage-against-time plot for the pages whose answer is a waveform rather than a
//! response over frequency. It has the Bode plot's controls, along the time axis: the cursor
//! reads the traces, the wheel zooms, dragging pans and a double-click shows it all again.
use super::ticks::{fmt_tick, linear_ticks};
use super::{fade, label, plot_area, Colors, Drag, PlotEvent, PlotState};
use crate::model::units::engineering_parts;
use iced::{
    alignment, mouse,
    widget::canvas::{self, Frame, Geometry, LineDash, Path, Stroke},
    Point, Rectangle, Renderer, Size, Theme,
};
use std::time::{Duration, Instant};

/// The furthest in the wheel goes, as a share of the whole duration.
const MIN_SHARE: f64 = 0.01;

/// What a trace is, which decides its color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TraceRole {
    /// What goes in: the transformer's secondary.
    Source,
    /// What comes out, across the load.
    Output,
}

#[derive(Debug, Clone)]
pub struct WaveTrace {
    pub name: &'static str,
    pub role: TraceRole,
    /// (seconds, volts), in time order.
    pub points: Vec<(f64, f64)>,
}

/// Everything the plot needs to draw one picture.
#[derive(Debug, Clone)]
pub struct Wave {
    pub duration_s: f64,
    pub traces: Vec<WaveTrace>,
    /// Dashed horizontal lines across the plot, as (volts, label).
    pub levels: Vec<(f64, String)>,
    /// The circuit's time constant. When there is one, the bottom axis counts time constants
    /// and the time scale moves to the top.
    pub tau_s: Option<f64>,
}

impl Wave {
    /// The vertical range worth drawing: all the data and all the levels, with zero in it and
    /// a little air above and below.
    fn y_range(&self) -> (f64, f64) {
        let values = self
            .traces
            .iter()
            .flat_map(|t| t.points.iter().map(|p| p.1))
            .chain(self.levels.iter().map(|l| l.0))
            .filter(|v| v.is_finite());
        let (lo, hi) = values.fold((0.0f64, 0.0f64), |(lo, hi), v| (lo.min(v), hi.max(v)));
        let span = (hi - lo).max(1e-9);
        (
            if lo < 0.0 { lo - 0.06 * span } else { 0.0 },
            hi + 0.1 * span,
        )
    }

    /// Round times in view, as (seconds, label in [`Wave::time_unit`]s).
    fn time_ticks(&self, (lo, hi): (f64, f64)) -> Vec<(f64, String)> {
        let (unit_s, _) = self.time_unit();
        // A hair past the end: 5τ can come out as 4.999999999999999 and lose its last tick.
        linear_ticks(lo / unit_s, hi / unit_s * (1.0 + 1e-9), 8.0)
            .into_iter()
            .map(|t| (t * unit_s, fmt_tick(t)))
            .collect()
    }

    /// The bottom axis of a plot with a time constant, as (seconds, "2τ"), for the times in
    /// view.
    fn tau_ticks(&self, (lo, hi): (f64, f64)) -> Vec<(f64, String)> {
        let Some(tau) = self.tau_s.filter(|t| t.is_finite() && *t > 0.0) else {
            return Vec::new();
        };
        linear_ticks(lo / tau, hi / tau * (1.0 + 1e-9), 6.0)
            .into_iter()
            .map(|n| {
                // Rounded so that a step like 0.2 never prints as 0.6000000000000001.
                let shown = (n * 1000.0).round() / 1000.0;
                let text = if shown == 0.0 {
                    "0".into()
                } else {
                    format!("{shown}τ")
                };
                (n * tau, text)
            })
            .collect()
    }

    /// The time axis as (seconds per label unit, unit name), so a 33 ms plot reads in ms.
    /// `view` kept inside the duration, or all of it.
    fn range(&self, view: Option<(f64, f64)>) -> (f64, f64) {
        match view {
            Some((lo, hi)) if lo.is_finite() && hi > lo => {
                let span = (hi - lo).min(self.duration_s);
                let lo = lo.clamp(0.0, self.duration_s - span);
                (lo, lo + span)
            }
            _ => (0.0, self.duration_s),
        }
    }

    /// The range after `notches` of the wheel, keeping the time `at` (0 to 1 across the
    /// plot) where it is.
    fn zoomed(&self, (lo, hi): (f64, f64), at: f64, notches: f64) -> (f64, f64) {
        let whole = self.duration_s;
        let span = ((hi - lo) * 0.8f64.powf(notches)).clamp(whole * MIN_SHARE, whole);
        let lo = lo + at * (hi - lo) - at * span;
        self.range(Some((lo, lo + span)))
    }

    fn time_unit(&self) -> (f64, &'static str) {
        match self.duration_s {
            d if d >= 1.0 => (1.0, "s"),
            d if d >= 1e-3 => (1e-3, "ms"),
            d if d >= 1e-6 => (1e-6, "µs"),
            _ => (1e-9, "ns"),
        }
    }
}

impl WaveTrace {
    /// The value at `t`, on the straight line between the samples either side of it.
    fn value_at(&self, t: f64) -> Option<f64> {
        let after = self.points.iter().position(|p| p.0 >= t)?;
        let (t1, v1) = self.points[after];
        if t1 == t {
            return Some(v1);
        }
        let (t0, v0) = *self.points.get(after.checked_sub(1)?)?;
        Some(v0 + (v1 - v0) * (t - t0) / (t1 - t0))
    }

    /// The samples between `lo` and `hi`, with one at each edge, so a zoomed trace runs
    /// right up to the frame and not past it.
    fn within(&self, lo: f64, hi: f64) -> Vec<(f64, f64)> {
        let mut points: Vec<(f64, f64)> = self.value_at(lo).map(|v| (lo, v)).into_iter().collect();
        points.extend(self.points.iter().filter(|p| p.0 > lo && p.0 < hi));
        points.extend(self.value_at(hi).map(|v| (hi, v)));
        points
    }
}

pub struct WavePlot<M> {
    pub wave: Option<Wave>,
    /// The times in view, or `None` for all of them.
    pub view: Option<(f64, f64)>,
    /// The time under the cursor.
    pub hover: Option<f64>,
    pub on_event: fn(PlotEvent) -> M,
}

impl<M> canvas::Program<M> for WavePlot<M> {
    type State = PlotState;

    fn update(
        &self,
        state: &mut PlotState,
        event: &iced::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<iced::widget::Action<M>> {
        let wave = self.wave.as_ref().filter(|w| w.duration_s > 0.0)?;
        let area = plot_area(bounds.size());
        let (lo, hi) = wave.range(self.view);
        let rel = cursor
            .position()
            .map(|p| Point::new(p.x - bounds.x, p.y - bounds.y));
        let inside = rel.filter(|p| area.contains(*p));
        let across = |p: Point| ((p.x - area.x) / area.width) as f64;
        let emit = |e: PlotEvent| iced::widget::Action::publish((self.on_event)(e));
        let canvas::Event::Mouse(mouse_event) = event else {
            return None;
        };

        match mouse_event {
            mouse::Event::WheelScrolled { delta } => {
                let p = inside?;
                let notches = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => *y / 40.0,
                } as f64;
                if notches == 0.0 {
                    return None;
                }
                let view = wave.zoomed((lo, hi), across(p), notches);
                Some(emit(PlotEvent::View(Some(view))).and_capture())
            }
            mouse::Event::ButtonPressed(mouse::Button::Left) => {
                let p = inside?;
                let now = Instant::now();
                let double = state
                    .last_click
                    .is_some_and(|t| now.saturating_duration_since(t) < Duration::from_millis(350));
                if double {
                    state.last_click = None;
                    state.drag = None;
                    return Some(emit(PlotEvent::View(None)).and_capture());
                }
                state.last_click = Some(now);
                state.drag = Some(Drag {
                    start_x: p.x,
                    start_y: p.y,
                    range: (lo, hi),
                });
                Some(iced::widget::Action::capture())
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) => {
                state.drag = None;
                None
            }
            mouse::Event::CursorMoved { .. } => {
                if let Some(drag) = state.drag {
                    let span = drag.range.1 - drag.range.0;
                    let dx = ((rel?.x - drag.start_x) / area.width) as f64;
                    let from = drag.range.0 - dx * span;
                    let view = wave.range(Some((from, from + span)));
                    return Some(emit(PlotEvent::View(Some(view))).and_capture());
                }
                match inside {
                    Some(p) => {
                        state.hovering = true;
                        Some(emit(PlotEvent::Hover(Some(lo + across(p) * (hi - lo)))))
                    }
                    None if state.hovering => {
                        state.hovering = false;
                        Some(emit(PlotEvent::Hover(None)))
                    }
                    None => None,
                }
            }
            mouse::Event::CursorLeft if state.hovering => {
                state.hovering = false;
                Some(emit(PlotEvent::Hover(None)))
            }
            _ => None,
        }
    }

    fn mouse_interaction(
        &self,
        state: &PlotState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.drag.is_some() {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(bounds) {
            mouse::Interaction::Crosshair
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        state: &PlotState,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        use alignment::{Horizontal as H, Vertical as V};

        let c = Colors::from_theme(theme);
        let size = bounds.size();
        if size.width < 200.0 || size.height < 140.0 {
            return Vec::new();
        }
        let mut frame = Frame::new(renderer, size);
        frame.fill_rectangle(Point::ORIGIN, size, c.bg);
        let area = plot_area(size);
        let right = area.x + area.width;
        let bottom = area.y + area.height;
        frame.fill_rectangle(area.position(), area.size(), c.panel);

        let valid = self
            .wave
            .as_ref()
            .filter(|w| w.duration_s.is_finite() && w.duration_s > 0.0);
        let Some(wave) = valid else {
            frame.stroke(
                &Path::rectangle(area.position(), area.size()),
                Stroke::default().with_color(c.frame).with_width(1.0),
            );
            label(
                &mut frame,
                "Enter valid values to see the waveforms".into(),
                Point::new(area.x + area.width / 2.0, area.y + area.height / 2.0),
                c.dim,
                14.0,
                H::Center,
                V::Center,
            );
            return vec![frame.into_geometry()];
        };

        let (_, unit_name) = wave.time_unit();
        let (y_lo, y_hi) = wave.y_range();
        let (lo, hi) = wave.range(self.view);
        let x_of = |t: f64| area.x + ((t - lo) / (hi - lo)) as f32 * area.width;
        let y_of = |v: f64| area.y + ((y_hi - v) / (y_hi - y_lo)) as f32 * area.height;
        let role_color = |role: TraceRole| match role {
            TraceRole::Source => c.phase,
            TraceRole::Output => c.gain,
        };

        // ---- grid and tick labels ----
        for v in linear_ticks(y_lo, y_hi, 8.0) {
            let y = y_of(v);
            let strong = v == 0.0;
            frame.stroke(
                &Path::line(Point::new(area.x, y), Point::new(right, y)),
                Stroke::default()
                    .with_color(if strong { c.grid_major } else { c.grid })
                    .with_width(1.0),
            );
            label(
                &mut frame,
                fmt_tick(v),
                Point::new(area.x - 8.0, y),
                c.dim,
                11.0,
                H::Right,
                V::Center,
            );
        }
        // The grid follows the bottom axis: time constants if there is one, else time.
        let tau_ticks = wave.tau_ticks((lo, hi));
        let time_ticks = wave.time_ticks((lo, hi));
        let has_tau = !tau_ticks.is_empty();
        for (t, text) in if has_tau { &tau_ticks } else { &time_ticks } {
            let x = x_of(*t);
            frame.stroke(
                &Path::line(Point::new(x, area.y), Point::new(x, bottom)),
                Stroke::default().with_color(c.grid).with_width(1.0),
            );
            label(
                &mut frame,
                text.clone(),
                Point::new(x, bottom + 6.0),
                c.dim,
                11.0,
                H::Center,
                V::Top,
            );
        }
        if has_tau {
            // The time scale along the top, with its own marks: it need not line up with τ.
            for (t, text) in &time_ticks {
                let x = x_of(*t);
                frame.stroke(
                    &Path::line(Point::new(x, area.y), Point::new(x, area.y + 5.0)),
                    Stroke::default().with_color(c.frame).with_width(1.0),
                );
                label(
                    &mut frame,
                    text.clone(),
                    Point::new(x, area.y - 3.0),
                    c.dim,
                    11.0,
                    H::Center,
                    V::Bottom,
                );
            }
        }

        // ---- reference levels, dashed, labeled at the right edge ----
        for (value, name) in &wave.levels {
            if !(*value > y_lo && *value < y_hi) {
                continue;
            }
            let y = y_of(*value);
            frame.stroke(
                &Path::line(Point::new(area.x, y), Point::new(right, y)),
                Stroke {
                    line_dash: LineDash {
                        segments: &[6.0, 4.0],
                        offset: 0,
                    },
                    ..Stroke::default()
                        .with_color(fade(c.text, 0.55))
                        .with_width(1.0)
                },
            );
            label(
                &mut frame,
                name.clone(),
                Point::new(right + 6.0, y),
                c.dim,
                11.0,
                H::Left,
                V::Center,
            );
        }

        // ---- the traces, clipped to the plot by the frame's own bounds ----
        for trace in &wave.traces {
            let path = Path::new(|b| {
                let mut started = false;
                for (t, v) in &trace.within(lo, hi) {
                    let p = Point::new(x_of(*t), y_of(*v));
                    if !(p.x.is_finite() && p.y.is_finite()) {
                        continue;
                    }
                    if started {
                        b.line_to(p);
                    } else {
                        b.move_to(p);
                        started = true;
                    }
                }
            });
            frame.stroke(
                &path,
                Stroke::default()
                    .with_color(role_color(trace.role))
                    .with_width(2.0),
            );
        }

        // ---- frame, axis titles and the legend ----
        frame.stroke(
            &Path::rectangle(area.position(), area.size()),
            Stroke::default().with_color(c.frame).with_width(1.0),
        );
        label(
            &mut frame,
            "Voltage (V)".into(),
            Point::new(10.0, if has_tau { 10.0 } else { 16.0 }),
            c.dim,
            12.0,
            H::Left,
            V::Center,
        );
        let bottom_title = match wave.tau_s.filter(|_| has_tau) {
            Some(tau) => {
                let (mantissa, prefix) = engineering_parts(tau, 3);
                format!("Time constants (τ = {mantissa} {prefix}s)")
            }
            None => format!("Time ({unit_name})"),
        };
        if has_tau {
            label(
                &mut frame,
                format!("Time ({unit_name})"),
                Point::new(right, 10.0),
                c.dim,
                12.0,
                H::Right,
                V::Center,
            );
        }
        label(
            &mut frame,
            bottom_title,
            Point::new(area.x + area.width / 2.0, size.height - 10.0),
            c.dim,
            12.0,
            H::Center,
            V::Center,
        );
        // The legend sits just above the plot, or higher to leave room for a top scale.
        let (mut x, y) = if has_tau {
            (area.x + 30.0, 10.0)
        } else {
            (area.x + 10.0, area.y - 16.0)
        };
        for trace in &wave.traces {
            frame.stroke(
                &Path::line(Point::new(x, y), Point::new(x + 22.0, y)),
                Stroke::default()
                    .with_color(role_color(trace.role))
                    .with_width(3.0),
            );
            label(
                &mut frame,
                trace.name.to_string(),
                Point::new(x + 28.0, y),
                c.text,
                12.0,
                H::Left,
                V::Center,
            );
            x += 28.0 + 7.0 * trace.name.chars().count() as f32 + 24.0;
        }
        // ---- the cursor: a line, a dot on each trace and what they read there ----
        let hover = self.hover.filter(|t| *t >= lo && *t <= hi);
        if let Some(at) = hover.filter(|_| state.drag.is_none()) {
            let x = x_of(at);
            frame.stroke(
                &Path::line(Point::new(x, area.y), Point::new(x, bottom)),
                Stroke::default()
                    .with_color(fade(c.text, 0.8))
                    .with_width(1.0),
            );
            let mut readout = vec![format!("t = {}", with_unit(at, "s"))];
            if let Some(tau) = wave.tau_s.filter(|_| has_tau) {
                readout.push(format!("{:.2}τ", at / tau));
            }
            for trace in &wave.traces {
                let Some(v) = trace.value_at(at) else {
                    continue;
                };
                let dot = Path::circle(Point::new(x, y_of(v)), 5.0);
                frame.fill(&dot, role_color(trace.role));
                frame.stroke(&dot, Stroke::default().with_color(c.frame).with_width(1.5));
                readout.push(format!("{} {}", trace.name, with_unit(v, "V")));
            }
            let readout = readout.join("   |   ");
            // Along the bottom edge, clear of the top scale and of most curves' starts.
            let width = (7.0 * readout.chars().count() as f32 + 16.0).min(area.width - 12.0);
            frame.fill_rectangle(
                Point::new(area.x + 6.0, bottom - 28.0),
                Size::new(width, 22.0),
                c.hover_bg,
            );
            label(
                &mut frame,
                readout,
                Point::new(area.x + 14.0, bottom - 17.0),
                c.text,
                12.0,
                H::Left,
                V::Center,
            );
        }
        vec![frame.into_geometry()]
    }
}

/// `value` with an SI prefix on its unit: "7.59 V", "1.39 s".
fn with_unit(value: f64, unit: &str) -> String {
    let (mantissa, prefix) = engineering_parts(value, 3);
    format!("{mantissa} {prefix}{unit}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wave(points: Vec<(f64, f64)>, levels: Vec<(f64, String)>, duration_s: f64) -> Wave {
        Wave {
            duration_s,
            traces: vec![WaveTrace {
                name: "x",
                role: TraceRole::Output,
                points,
            }],
            levels,
            tau_s: None,
        }
    }

    #[test]
    fn the_vertical_range_holds_zero_the_data_and_the_levels() {
        let w = wave(
            vec![(0.0, 2.0), (1.0, 10.0)],
            vec![(12.0, "peak".into())],
            1.0,
        );
        let (lo, hi) = w.y_range();
        assert_eq!(lo, 0.0, "all-positive data starts at zero");
        assert!(hi > 12.0, "{hi}");
        let w = wave(vec![(0.0, -17.0), (1.0, 17.0)], vec![], 1.0);
        let (lo, hi) = w.y_range();
        assert!(lo < -17.0 && hi > 17.0, "{lo} {hi}");
    }

    #[test]
    fn an_empty_or_flat_wave_still_has_a_usable_range() {
        let (lo, hi) = wave(vec![], vec![], 1.0).y_range();
        assert!(hi > lo, "{lo} {hi}");
        let (lo, hi) = wave(vec![(0.0, 0.0), (1.0, 0.0)], vec![], 1.0).y_range();
        assert!(hi > lo, "{lo} {hi}");
    }

    #[test]
    fn a_time_constant_labels_the_bottom_axis_in_tau() {
        let mut w = wave(vec![], vec![], 5.0);
        assert!(w.tau_ticks((0.0, w.duration_s)).is_empty());
        w.tau_s = Some(1.0);
        let labels: Vec<String> = w
            .tau_ticks((0.0, w.duration_s))
            .into_iter()
            .map(|t| t.1)
            .collect();
        assert_eq!(labels, ["0", "1τ", "2τ", "3τ", "4τ", "5τ"]);
        // The ticks are placed in seconds, whatever τ is.
        w.duration_s = 0.01;
        w.tau_s = Some(0.002);
        let (at, text) = w.tau_ticks((0.0, w.duration_s)).pop().unwrap();
        assert!((at - 0.01).abs() < 1e-12 && text == "5τ", "{at} {text}");
    }

    #[test]
    fn rounding_does_not_drop_the_last_tick_of_either_axis() {
        // 10 kΩ × 100 µF, as the input boxes parse it, is a hair under 1 s.
        let tau = 10e3 * (100.0 * 1e-6);
        let mut w = wave(vec![], vec![], 5.0 * tau);
        w.tau_s = Some(tau);
        assert_eq!(w.tau_ticks((0.0, w.duration_s)).last().unwrap().1, "5τ");
        assert_eq!(w.time_ticks((0.0, w.duration_s)).last().unwrap().1, "5");
    }

    #[test]
    fn zooming_and_panning_stay_inside_the_duration() {
        let w = wave(vec![], vec![], 10.0);
        assert_eq!(w.range(None), (0.0, 10.0));
        assert_eq!(w.range(Some((-3.0, 1.0))), (0.0, 4.0));
        assert_eq!(w.range(Some((8.0, 12.0))), (6.0, 10.0));
        // Zooming about the middle leaves the middle where it is.
        let (lo, hi) = w.zoomed((0.0, 10.0), 0.5, 1.0);
        assert!(
            (lo - 1.0).abs() < 1e-9 && (hi - 9.0).abs() < 1e-9,
            "{lo} {hi}"
        );
        let (lo, hi) = w.zoomed((0.0, 10.0), 0.5, 100.0);
        assert!((hi - lo - 0.1).abs() < 1e-9, "{lo} {hi}");
        assert_eq!(w.zoomed((2.0, 4.0), 0.5, -100.0), (0.0, 10.0));
    }

    #[test]
    fn the_cursor_reads_between_samples_and_a_zoomed_trace_reaches_both_edges() {
        let trace = &wave(vec![(0.0, 0.0), (1.0, 10.0), (2.0, 20.0)], vec![], 2.0).traces[0];
        assert_eq!(trace.value_at(0.0), Some(0.0));
        assert_eq!(trace.value_at(1.5), Some(15.0));
        assert_eq!(trace.value_at(3.0), None);
        assert_eq!(
            trace.within(0.5, 1.5),
            [(0.5, 5.0), (1.0, 10.0), (1.5, 15.0)]
        );
    }

    #[test]
    fn the_time_axis_reads_in_the_unit_that_fits() {
        let unit = |d| wave(vec![], vec![], d).time_unit().1;
        assert_eq!(unit(2.0), "s");
        assert_eq!(unit(0.0333), "ms");
        assert_eq!(unit(2.0e-5), "µs");
        assert_eq!(unit(2.0e-9), "ns");
    }
}
