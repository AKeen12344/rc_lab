//! Interactive Bode plot drawn on an Iced canvas (vector graphics, so it stays sharp).
//! Wheel = zoom at cursor, drag = pan, double-click = reset, hover = readout.
use iced::{
    alignment, mouse,
    widget::canvas::{self, Frame, Geometry, LineDash, Path, Stroke, Text},
    Color, Point, Rectangle, Renderer, Size, Theme,
};
use std::time::{Duration, Instant};

pub(super) const MIN_LOG: f64 = -6.0;
pub(super) const MAX_LOG: f64 = 12.0;
pub(super) const MIN_SPAN: f64 = 0.02; // decades

const ML: f32 = 66.0;
const MR: f32 = 66.0;
const MT: f32 = 36.0;
const MB: f32 = 46.0;
/// Plot colors derived from the active theme, so light and dark themes both work.
#[derive(Clone, Copy)]
struct Colors {
    bg: Color,
    panel: Color,
    text: Color,
    dim: Color,
    grid: Color,
    grid_major: Color,
    frame: Color,
    hover_bg: Color,
    gain: Color,
    phase: Color,
    mid: Color,
}

fn fade(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

impl Colors {
    fn from_theme(theme: &Theme) -> Self {
        let ext = theme.extended_palette();
        let bg = ext.background.base.color;
        let text = ext.background.base.text;
        Self {
            bg,
            panel: ext.background.weak.color,
            text,
            dim: fade(text, 0.7),
            grid: fade(text, 0.14),
            grid_major: fade(text, 0.28),
            frame: fade(text, 0.5),
            hover_bg: fade(bg, 0.85),
            // "strong" shades stay readable on both light and dark backgrounds.
            gain: ext.success.strong.color,
            phase: ext.warning.strong.color,
            mid: ext.primary.strong.color,
        }
    }
}

mod model;
mod ticks;

use crate::model::units::engineering_parts;
use crate::practice::si;
pub use model::Model;
use ticks::{fmt_hz, fmt_tick, freq_ticks, linear_ticks, pick_step, ticks};

// ---------------------------------------------------------------------------
// Events and persistent view state (owned by the app)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub enum PlotEvent {
    /// New zoom range as log10(Hz), or `None` to return to the automatic range.
    View(Option<(f64, f64)>),
    /// Cursor position as log10(Hz), or `None` when the cursor leaves the plot.
    Hover(Option<f64>),
}

#[derive(Debug, Clone, Copy, Default)]
pub struct PlotView {
    pub view: Option<(f64, f64)>,
    pub hover: Option<f64>,
}

impl PlotView {
    pub fn apply(&mut self, event: PlotEvent) {
        match event {
            PlotEvent::View(v) => self.view = v,
            PlotEvent::Hover(h) => self.hover = h,
        }
    }
}

// ---------------------------------------------------------------------------
// The canvas program
// ---------------------------------------------------------------------------

pub struct BodePlot<M> {
    pub model: Option<Model>,
    pub marker_hz: Option<f64>,
    pub view: Option<(f64, f64)>,
    pub hover: Option<f64>,
    pub points: usize,
    pub on_event: fn(PlotEvent) -> M,
}

#[derive(Default)]
pub struct PlotState {
    drag: Option<Drag>,
    last_click: Option<Instant>,
    hovering: bool,
}

#[derive(Clone, Copy)]
struct Drag {
    // The Bode plot pans horizontally, the impedance plane vertically; each program
    // reads only the axis it pans, so both fields are always written but one is idle.
    start_x: f32,
    start_y: f32,
    range: (f64, f64),
}

fn plot_area(size: Size) -> Rectangle {
    Rectangle::new(
        Point::new(ML, MT),
        Size::new(
            (size.width - ML - MR).max(1.0),
            (size.height - MT - MB).max(1.0),
        ),
    )
}

impl<M> BodePlot<M> {
    fn range(&self) -> (f64, f64) {
        if let Some(v) = self.view {
            return v;
        }
        match self.model {
            Some(m) => m.auto_range(self.marker_hz),
            None => (0.0, 4.0),
        }
    }

    fn y_ranges(&self) -> ((f64, f64), (f64, f64)) {
        match self.model {
            Some(m) => (m.gain_range(), m.phase_range()),
            None => ((-60.0, 5.0), (0.0, 90.0)),
        }
    }
}

impl<M> canvas::Program<M> for BodePlot<M> {
    type State = PlotState;

    fn update(
        &self,
        state: &mut PlotState,
        event: &iced::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<iced::widget::Action<M>> {
        let area = plot_area(bounds.size());
        let (lo, hi) = self.range();
        let span = hi - lo;
        let rel = cursor
            .position()
            .map(|p| Point::new(p.x - bounds.x, p.y - bounds.y));
        let inside = rel.filter(|p| area.contains(*p));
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
                let t = ((p.x - area.x) / area.width) as f64;
                let new_span =
                    (span * 0.8f64.powf(notches)).clamp(MIN_SPAN, MAX_LOG - MIN_LOG - 0.1);
                let anchor = lo + t * span;
                let new_lo = (anchor - t * new_span).clamp(MIN_LOG, MAX_LOG - new_span);
                Some(emit(PlotEvent::View(Some((new_lo, new_lo + new_span)))).and_capture())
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
                    let p = rel?;
                    let s = drag.range.1 - drag.range.0;
                    let dx = ((p.x - drag.start_x) / area.width) as f64;
                    let new_lo = (drag.range.0 - dx * s).clamp(MIN_LOG, MAX_LOG - s);
                    return Some(emit(PlotEvent::View(Some((new_lo, new_lo + s)))).and_capture());
                }
                match inside {
                    Some(p) => {
                        state.hovering = true;
                        let t = ((p.x - area.x) / area.width) as f64;
                        Some(emit(PlotEvent::Hover(Some(lo + t * span))))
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

    fn draw(
        &self,
        state: &PlotState,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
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

        let (lo, hi) = self.range();
        let ((g_lo, g_hi), (p_lo, p_hi)) = self.y_ranges();
        if !(lo.is_finite()
            && hi.is_finite()
            && hi - lo > 1e-9
            && g_lo.is_finite()
            && g_hi.is_finite()
            && g_hi - g_lo > 1e-9
            && p_lo.is_finite()
            && p_hi.is_finite()
            && p_hi - p_lo > 1e-9)
        {
            return vec![frame.into_geometry()];
        }
        let x_of = |lf: f64| area.x + (((lf - lo) / (hi - lo)) as f32) * area.width;
        let yg = |g: f64| area.y + (((g_hi - g) / (g_hi - g_lo)) as f32) * area.height;
        let yp = |p: f64| area.y + (((p_hi - p) / (p_hi - p_lo)) as f32) * area.height;

        use alignment::{Horizontal as H, Vertical as V};

        // ---- gain grid + left labels ----
        let g_step = pick_step(g_hi - g_lo, &[5.0, 10.0, 20.0, 25.0, 50.0], 9.0);
        for g in ticks(g_lo, g_hi, g_step) {
            let y = yg(g);
            frame.stroke(
                &Path::line(Point::new(area.x, y), Point::new(right, y)),
                Stroke::default().with_color(c.grid).with_width(1.0),
            );
            label(
                &mut frame,
                format!("{g:.0}"),
                Point::new(area.x - 8.0, y),
                c.gain,
                11.0,
                H::Right,
                V::Center,
            );
        }

        // ---- phase labels on the right ----
        let p_step = pick_step(p_hi - p_lo, &[5.0, 10.0, 15.0, 30.0, 45.0, 90.0], 8.0);
        for p in ticks(p_lo, p_hi, p_step) {
            let y = yp(p);
            frame.stroke(
                &Path::line(Point::new(right, y), Point::new(right + 4.0, y)),
                Stroke::default().with_color(c.phase).with_width(1.0),
            );
            label(
                &mut frame,
                format!("{p:.0}°"),
                Point::new(right + 8.0, y),
                c.phase,
                11.0,
                H::Left,
                V::Center,
            );
        }

        // ---- frequency grid + bottom labels ----
        for (f, major, labeled) in freq_ticks(lo, hi) {
            let x = x_of(f.log10());
            let color = if major { c.grid_major } else { c.grid };
            frame.stroke(
                &Path::line(Point::new(x, area.y), Point::new(x, bottom)),
                Stroke::default().with_color(color).with_width(1.0),
            );
            if labeled {
                label(
                    &mut frame,
                    fmt_tick(f),
                    Point::new(x, bottom + 6.0),
                    c.dim,
                    11.0,
                    H::Center,
                    V::Top,
                );
            }
        }

        // ---- frame + axis titles ----
        frame.stroke(
            &Path::rectangle(area.position(), area.size()),
            Stroke::default().with_color(c.frame).with_width(1.0),
        );
        label(
            &mut frame,
            self.model.map_or("Gain (dB)", |m| m.y_title()).into(),
            Point::new(10.0, 16.0),
            c.gain,
            12.0,
            H::Left,
            V::Center,
        );
        label(
            &mut frame,
            "Phase (°)".into(),
            Point::new(size.width - 10.0, 16.0),
            c.phase,
            12.0,
            H::Right,
            V::Center,
        );
        label(
            &mut frame,
            "Frequency (Hz)".into(),
            Point::new(area.x + area.width / 2.0, size.height - 10.0),
            c.dim,
            12.0,
            H::Center,
            V::Center,
        );

        let Some(model) = self.model else {
            label(
                &mut frame,
                "Enter valid values to see the response".into(),
                Point::new(area.x + area.width / 2.0, area.y + area.height / 2.0),
                c.dim,
                14.0,
                H::Center,
                V::Center,
            );
            return vec![frame.into_geometry()];
        };

        // ---- curves ----
        let n = self.points.max(8);
        let mut logs: Vec<f64> = (0..n)
            .map(|i| lo + (hi - lo) * i as f64 / (n - 1) as f64)
            .collect();

        let keys = model.key_freqs();
        for (kf, _) in &keys {
            let kl = kf.log10();
            if kl > lo && kl < hi {
                logs.push(kl); // always sample the exact critical points
            }
        }
        logs.sort_by(|a, b| a.total_cmp(b));

        let gain_at = |l: f64| {
            let g = model.gain_db(10f64.powf(l));
            if g.is_finite() {
                g.clamp(g_lo, g_hi)
            } else {
                g_lo
            }
        };
        let phase_at = |l: f64| {
            let p = model.phase_deg(10f64.powf(l));
            if p.is_finite() {
                p.clamp(p_lo, p_hi)
            } else {
                p_lo
            }
        };

        let build_path = |y_of: &dyn Fn(f64) -> f32| {
            Path::new(|b| {
                let mut started = false;
                for &l in &logs {
                    let p = Point::new(x_of(l), y_of(l));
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
            })
        };
        let gain_path = build_path(&|l| yg(gain_at(l)));
        let phase_path = build_path(&|l| yp(phase_at(l)));

        frame.stroke(
            &phase_path,
            Stroke::default().with_color(c.phase).with_width(2.0),
        );
        frame.stroke(
            &gain_path,
            Stroke::default().with_color(c.gain).with_width(2.0),
        );

        let dashed = |c: Color| Stroke {
            line_dash: LineDash {
                segments: &[6.0, 4.0],
                offset: 0,
            },
            ..Stroke::default().with_color(c).with_width(1.0)
        };
        let dot = |frame: &mut Frame, center: Point, color: Color| {
            frame.fill(&Path::circle(center, 5.0), color);
            frame.stroke(
                &Path::circle(center, 5.0),
                Stroke::default().with_color(c.frame).with_width(1.5),
            );
        };
        // ---- critical-frequency markers ----
        let base_y = if keys.len() > 1 { 40.0 } else { 12.0 }; // clear of the hover readout
        for (i, (kf, kname)) in keys.iter().enumerate() {
            let kl = kf.log10();
            if kl < lo || kl > hi {
                continue;
            }
            let is_mid = *kname == "fMid";
            let tint = if is_mid { c.mid } else { c.dim };
            let line_color = if is_mid {
                Color::from_rgba(0.75, 0.55, 1.0, 0.6)
            } else {
                Color::from_rgba(c.frame.r, c.frame.g, c.frame.b, c.frame.a)
            };
            let x = x_of(kl);
            frame.stroke(
                &Path::line(Point::new(x, area.y), Point::new(x, bottom)),
                dashed(line_color),
            );
            for (center, color) in [
                (Point::new(x, yg(gain_at(kl))), c.gain),
                (Point::new(x, yp(phase_at(kl))), c.phase),
            ] {
                dot(&mut frame, center, color);
                frame.stroke(
                    &Path::circle(center, 8.0),
                    Stroke::default().with_color(tint).with_width(1.5),
                );
            }

            let text = format!(
                "{kname} = {} · {:.1} {}",
                fmt_hz(*kf),
                model.gain_db(*kf),
                model.y_unit()
            );
            let y = area.y + base_y + 14.0 * i as f32;
            if x > right - 190.0 {
                label(
                    &mut frame,
                    text,
                    Point::new(x - 5.0, y),
                    tint,
                    11.0,
                    H::Right,
                    V::Center,
                );
            } else {
                label(
                    &mut frame,
                    text,
                    Point::new(x + 5.0, y),
                    tint,
                    11.0,
                    H::Left,
                    V::Center,
                );
            }
        }

        // ---- operating-frequency marker ----
        if let Some(mf) = self.marker_hz.filter(|f| *f > 0.0) {
            let l = mf.log10();
            if l >= lo && l <= hi {
                let x = x_of(l);
                frame.stroke(
                    &Path::line(Point::new(x, area.y), Point::new(x, bottom)),
                    dashed(fade(c.phase, 0.6)),
                );
                dot(&mut frame, Point::new(x, yg(gain_at(l))), c.gain);
                dot(&mut frame, Point::new(x, yp(phase_at(l))), c.phase);
            }
        }

        // ---- hover crosshair + readout (hidden while dragging) ----
        if state.drag.is_none() {
            if let Some(hl) = self.hover.filter(|h| *h >= lo && *h <= hi) {
                let x = x_of(hl);
                frame.stroke(
                    &Path::line(Point::new(x, area.y), Point::new(x, bottom)),
                    Stroke::default().with_color(c.bg).with_width(1.0),
                );
                dot(&mut frame, Point::new(x, yg(gain_at(hl))), c.gain);
                dot(&mut frame, Point::new(x, yp(phase_at(hl))), c.phase);

                let f = 10f64.powf(hl);
                frame.fill_rectangle(
                    Point::new(area.x + 6.0, area.y + 4.0),
                    Size::new(310.0, 22.0),
                    c.hover_bg,
                );
                label(
                    &mut frame,
                    format!(
                        "{}   |   {:.2} {}   |   {:.1}°",
                        fmt_hz(f),
                        model.gain_db(f),
                        model.y_unit(),
                        model.phase_deg(f)
                    ),
                    Point::new(area.x + 14.0, area.y + 15.0),
                    c.text,
                    12.0,
                    H::Left,
                    V::Center,
                );
            }
        }

        vec![frame.into_geometry()]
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
}

// ---------------------------------------------------------------------------
// The impedance-plane program (inductor page only)
// ---------------------------------------------------------------------------

/// Draws Z = R + jX as a phasor from the origin on the impedance plane, instead of the
/// Bode pair. The plane itself is sign-agnostic — a capacitive locus (Z = R − jX) would
/// live below the real axis and the window would follow it — but the inductor model
/// only ever produces +X, so its page offers the positive imaginary half. The axes
/// share one ohms-per-pixel scale, so the drawn angle is the true ∠Z at every zoom
/// level. The shared `view` window is reinterpreted as the X axis range in ohms:
/// nothing to zoom or pan on the x axis. `hover` stays log10(frequency) as the internal
/// cursor-to-phasor mapping, so the `PlotView` plumbing that the page already owns keeps
/// working unchanged.
pub struct PlanePlot<M> {
    pub model: Option<Model>,
    pub marker_hz: Option<f64>,
    pub view: Option<(f64, f64)>,
    pub hover: Option<f64>,
    pub points: usize,
    pub on_event: fn(PlotEvent) -> M,
}

/// Smallest 1-2-5 value at or above `v`, for an axis ceiling that reads cleanly.
fn nice_ceiling(v: f64) -> f64 {
    if !(v.is_finite() && v > 0.0) {
        return 1.0;
    }
    let mag = 10f64.powf(v.log10().floor());
    for m in [1.0, 2.0, 5.0, 10.0] {
        let c = m * mag;
        if c >= v {
            return c;
        }
    }
    10.0 * mag
}

/// Stretch whichever side of a window carries the data until its span satisfies the
/// horizontal fit, then snap the occupied sides outward to clean 1-2-5 values. The
/// real axis (0) is always kept inside the window; a negative locus extends it
/// downward exactly as a positive one extends it upward.
fn snap_window(mut lo: f64, mut hi: f64, span_need: f64) -> (f64, f64) {
    let span = hi - lo;
    if span_need > span {
        if hi >= -lo {
            hi += span_need - span;
        } else {
            lo -= span_need - span;
        }
    }
    if hi > 0.0 {
        hi = nice_ceiling(hi);
    }
    if lo < 0.0 {
        lo = -nice_ceiling(-lo);
    }
    (lo, hi)
}

/// Imaginary-axis values read as signed multiples of j: "+62.8j", "-50j", "0".
fn fmt_im(v: f64) -> String {
    if v == 0.0 {
        return "0".to_string();
    }
    let (mantissa, prefix) = engineering_parts(v.abs(), 3);
    format!("{}{mantissa}{prefix}j", if v > 0.0 { '+' } else { '-' })
}

/// A reactance as a labelled multiple of j with its sign on the j, not buried inside
/// the number: "j63.8 Ω" above the real axis, "-j63.8 Ω" below it.
fn fmt_j(im: f64, unit: &str) -> String {
    if im < 0.0 {
        format!("-j{}", si(-im, unit))
    } else {
        format!("j{}", si(im, unit))
    }
}

/// Z in rectangular form with the j term's sign spelled out: "8 + j63.8 Ω" or
/// "8 - j63.8 Ω" — never "8 + j-63.8 Ω". A purely reactive Z drops the resistance
/// term entirely ("j63.8 Ω", "-j63.8 Ω").
fn fmt_z_rect(re: f64, im: f64, unit: &str) -> String {
    if re.abs() < 1e-9 * (1.0 + im.abs()) {
        return fmt_j(im, unit);
    }
    if im < 0.0 {
        format!("{} - j{}", si(re, unit), si(-im, unit))
    } else {
        format!("{} + j{}", si(re, unit), si(im, unit))
    }
}

impl<M> PlanePlot<M> {
    fn sweep(&self) -> (f64, f64) {
        match self.model {
            Some(m) => m.auto_range(self.marker_hz),
            None => (0.0, 4.0),
        }
    }

    /// The automatic X window, lifted to clean 1-2-5 values. The plane is
    /// sign-agnostic — a capacitive locus lives below the real axis — so the window
    /// always includes the real axis and simply grows toward whichever side the data
    /// occupies; an inductor's positive-only reactance is a property of its model,
    /// not of this code. Two fits, whichever demands more headroom:
    ///
    /// 1. *Vertical fit* — the operating point and the X = R corner sit inside the
    ///    window with 1.3× to spare on their side of the axis.
    /// 2. *Horizontal fit* — the axes share one ohms-per-pixel scale (`aspect` is the
    ///    plot area's width over height), so the window's span must reach at least
    ///    |R|/aspect for the R coordinate to fit the width at all; without this, a
    ///    resistive point (X tiny, R large) squeezed the phasor out past the edge.
    ///
    /// The sweep's high end is deliberately ignored: fitting two decades past the
    /// reference would flatten everything near the operating point into a pixel row.
    fn auto_window(&self, aspect: f64) -> (f64, f64) {
        let Some(model) = self.model else {
            return (0.0, 1.0);
        };
        let (mut lo, mut hi) = (0.0f64, 0.0f64);
        let mut span_need: f64 = 0.0;
        let mut consider = |re: f64, im: f64| {
            if im >= 0.0 {
                hi = hi.max(im * 1.3);
            } else {
                lo = lo.min(im * 1.3);
            }
            span_need = span_need.max(re.abs() * 1.15 / aspect);
        };
        if let Some(mf) = self.marker_hz.filter(|f| *f > 0.0) {
            let (re, im) = model.impedance(mf);
            consider(re, im);
        }
        for (kf, _) in model.key_freqs() {
            let (re, im) = model.impedance(kf);
            consider(re, im);
        }
        snap_window(lo, hi, span_need)
    }

    /// X axis in ohms: the user's zoom window when set, otherwise the automatic
    /// window (which always includes the real axis, and reaches only as far as the
    /// data does in either direction).
    fn im_range(&self, aspect: f64) -> (f64, f64) {
        if let Some(v) = self.view {
            return v;
        }
        self.auto_window(aspect)
    }

    /// Re axis in ohms, spanning exactly what equal aspect demands: `aspect` is the
    /// plot area's width over height, so one ohm covers the same pixel distance on
    /// both axes. The phasor's on-screen angle therefore always equals the true angle
    /// of Z, at every zoom level, instead of stretching whenever the X window changes.
    /// Only the first quadrant is drawn — resistance is never negative.
    fn re_range(&self, im_span: f64, aspect: f64) -> (f64, f64) {
        (0.0, im_span * aspect)
    }

    /// Points along the sweep as (log10 f, R, X), with key frequencies and the operating
    /// point inserted, so hover snaps to exact interesting points on the phasor's track.
    fn samples(&self) -> Vec<(f64, f64, f64)> {
        let Some(model) = self.model else {
            return Vec::new();
        };
        let (lo, hi) = self.sweep();
        let n = self.points.max(8);
        let mut logs: Vec<f64> = (0..n)
            .map(|i| lo + (hi - lo) * i as f64 / (n - 1) as f64)
            .collect();
        for (kf, _) in model.key_freqs() {
            let kl = kf.log10();
            if kl > lo && kl < hi {
                logs.push(kl);
            }
        }
        if let Some(mf) = self.marker_hz.filter(|f| *f > 0.0) {
            let l = mf.log10();
            if l > lo && l < hi {
                logs.push(l);
            }
        }
        logs.sort_by(|a, b| a.total_cmp(b));
        logs.iter()
            .map(|&l| {
                let (re, im) = model.impedance(10f64.powf(l));
                (l, re, im)
            })
            .collect()
    }
}

impl<M> canvas::Program<M> for PlanePlot<M> {
    type State = PlotState;

    fn update(
        &self,
        state: &mut PlotState,
        event: &iced::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<iced::widget::Action<M>> {
        let area = plot_area(bounds.size());
        let aspect = (area.width / area.height) as f64;
        let (lo, hi) = self.im_range(aspect);
        let span = hi - lo;
        if !(span.is_finite() && span > 1e-12) {
            return None;
        }
        // Both the zoom and the pan floor are relative to the automatic window, so
        // it is computed once here for every arm.
        let (auto_lo, auto_hi) = self.auto_window(aspect);
        let auto_span = auto_hi - auto_lo;
        let rel = cursor
            .position()
            .map(|p| Point::new(p.x - bounds.x, p.y - bounds.y));
        let inside = rel.filter(|p| area.contains(*p));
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
                // Span limits are relative to the automatic window, so a coil in the
                // milliohms and one in the megohms both get a usable zoom range. The
                // pan floor is the automatic window's lower edge (the real axis when
                // the data is positive-only, deeper when it is not).
                let new_span =
                    (span * 0.8f64.powf(notches)).clamp(auto_span * 1e-4, auto_span * 1000.0);
                // The cursor anchors the Im value under it; y grows downward, so the
                // fraction from the top maps to Im from the top.
                let t = ((p.y - area.y) / area.height) as f64;
                let anchor = hi - t * span;
                let new_lo = (anchor - (1.0 - t) * new_span).max(auto_lo.min(0.0));
                Some(emit(PlotEvent::View(Some((new_lo, new_lo + new_span)))).and_capture())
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
                    let p = rel?;
                    let s = drag.range.1 - drag.range.0;
                    let dy = ((p.y - drag.start_y) / area.height) as f64;
                    let new_lo = (drag.range.0 + dy * s).max(auto_lo.min(0.0));
                    return Some(emit(PlotEvent::View(Some((new_lo, new_lo + s)))).and_capture());
                }
                match inside {
                    Some(p) => {
                        // Models that opt out of the cursor readout never emit hover
                        // events at all, so nothing downstream can react to one.
                        if !self.model.is_some_and(|m| m.tracks_hover()) {
                            return None;
                        }
                        state.hovering = true;
                        // The cursor no longer maps to a curve point by x alone (the
                        // locus is a vertical line), so hover means the nearest sample
                        // within ~30 px.
                        let samples = self.samples();
                        let (re_lo, re_hi) = self.re_range(span, aspect);
                        if !(re_hi - re_lo).is_finite() || re_hi - re_lo <= 1e-12 {
                            return Some(emit(PlotEvent::Hover(None)).and_capture());
                        }
                        let x_of = |re: f64| {
                            area.x + (((re - re_lo) / (re_hi - re_lo)) as f32) * area.width
                        };
                        let y_of = |im: f64| area.y + (((hi - im) / span) as f32) * area.height;
                        let mut best: Option<(f32, f64)> = None;
                        for &(l, re, im) in &samples {
                            let dx = x_of(re) - p.x;
                            let dy = y_of(im) - p.y;
                            let d2 = dx * dx + dy * dy;
                            if d2 < 900.0 && best.is_none_or(|(bd, _)| d2 < bd) {
                                best = Some((d2, l));
                            }
                        }
                        Some(emit(PlotEvent::Hover(best.map(|(_, l)| l))))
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

    fn draw(
        &self,
        state: &PlotState,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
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

        let aspect = (area.width / area.height) as f64;
        let (im_lo, im_hi) = self.im_range(aspect);
        let (re_lo, re_hi) = self.re_range(im_hi - im_lo, aspect);
        if !(im_lo.is_finite()
            && im_hi.is_finite()
            && im_hi - im_lo > 1e-12
            && re_lo.is_finite()
            && re_hi.is_finite()
            && re_hi - re_lo > 1e-12)
        {
            return vec![frame.into_geometry()];
        }
        let x_of = |re: f64| area.x + (((re - re_lo) / (re_hi - re_lo)) as f32) * area.width;
        let y_of = |im: f64| area.y + (((im_hi - im) / (im_hi - im_lo)) as f32) * area.height;

        use alignment::{Horizontal as H, Vertical as V};

        let dashed = |c: Color| Stroke {
            line_dash: LineDash {
                segments: &[6.0, 4.0],
                offset: 0,
            },
            ..Stroke::default().with_color(c).with_width(1.0)
        };
        let dot = |frame: &mut Frame, center: Point, color: Color| {
            frame.fill(&Path::circle(center, 5.0), color);
            frame.stroke(
                &Path::circle(center, 5.0),
                Stroke::default().with_color(c.frame).with_width(1.5),
            );
        };
        // Labels hug the locus, flipping to its left when there is no room on the right.
        let beside = |frame: &mut Frame, text: String, p: Point, color: Color, size: f32| {
            if p.x < right - 90.0 {
                label(
                    frame,
                    text,
                    Point::new(p.x + 6.0, p.y),
                    color,
                    size,
                    H::Left,
                    V::Center,
                );
            } else {
                label(
                    frame,
                    text,
                    Point::new(p.x - 6.0, p.y),
                    color,
                    size,
                    H::Right,
                    V::Center,
                );
            }
        };

        // ---- Im grid + left labels, read as signed multiples of j ----
        for im in linear_ticks(im_lo, im_hi, 8.0) {
            let y = y_of(im);
            frame.stroke(
                &Path::line(Point::new(area.x, y), Point::new(right, y)),
                Stroke::default().with_color(c.grid).with_width(1.0),
            );
            label(
                &mut frame,
                fmt_im(im),
                Point::new(area.x - 8.0, y),
                c.dim,
                11.0,
                H::Right,
                V::Center,
            );
        }

        // ---- Re grid + bottom labels ----
        for re in linear_ticks(re_lo, re_hi, 6.0) {
            let x = x_of(re);
            frame.stroke(
                &Path::line(Point::new(x, area.y), Point::new(x, bottom)),
                Stroke::default().with_color(c.grid).with_width(1.0),
            );
            label(
                &mut frame,
                fmt_tick(re),
                Point::new(x, bottom + 6.0),
                c.dim,
                11.0,
                H::Center,
                V::Top,
            );
        }

        // ---- frame + axis titles ----
        frame.stroke(
            &Path::rectangle(area.position(), area.size()),
            Stroke::default().with_color(c.frame).with_width(1.0),
        );
        label(
            &mut frame,
            "X (Ω)".into(),
            Point::new(10.0, 16.0),
            c.gain,
            12.0,
            H::Left,
            V::Center,
        );
        label(
            &mut frame,
            "R (Ω)".into(),
            Point::new(area.x + area.width / 2.0, size.height - 10.0),
            c.dim,
            12.0,
            H::Center,
            V::Center,
        );

        let Some(model) = self.model else {
            label(
                &mut frame,
                "Enter valid values to see the response".into(),
                Point::new(area.x + area.width / 2.0, area.y + area.height / 2.0),
                c.dim,
                14.0,
                H::Center,
                V::Center,
            );
            return vec![frame.into_geometry()];
        };

        // ---- Z itself: the green phasor from the origin (0, 0) to the operating
        // point, clipped to the visible window in data space. The phasor is the ray
        // t·(R, X) for t in [0, 1]; each window edge cuts a t range, and what survives
        // is drawn — so the line stays partly visible whenever any of it is on screen,
        // and never paints outside the panel, while keeping its true angle. ----
        if let Some(mf) = self.marker_hz.filter(|f| *f > 0.0) {
            let (re_op, im_op) = model.impedance(mf);
            let (mut t0, mut t1) = (0.0f64, 1.0f64);
            if re_op > 1e-12 {
                t1 = t1.min(re_hi / re_op); // right edge
            }
            if im_op > 1e-12 {
                t0 = t0.max(im_lo / im_op); // bottom edge
                t1 = t1.min(im_hi / im_op); // top edge
            } else if im_op < -1e-12 {
                // Below the real axis the reactance is negative, so each division by
                // it flips which window edge is near and which is far.
                t0 = t0.max(im_hi / im_op); // top edge (the real axis side)
                t1 = t1.min(im_lo / im_op); // bottom edge
            }
            if t0 <= t1 {
                let tip = Point::new(x_of(re_op * t1), y_of(im_op * t1));
                let start = Point::new(x_of(re_op * t0), y_of(im_op * t0));
                frame.stroke(
                    &Path::line(start, tip),
                    Stroke::default().with_color(c.gain).with_width(2.0),
                );

                let dx = tip.x - start.x;
                let dy = tip.y - start.y;
                let len = (dx * dx + dy * dy).sqrt();
                // Arrowhead only when the true tip is on screen (the clip left t = 1
                // intact); a phasor poking in from an edge has no tip to decorate.
                if len > 40.0 && t1 >= 1.0 {
                    // Two wings swept back 25° from the direction of travel, so the
                    // phasor reads as a directed vector out of the origin.
                    let (ux, uy) = (dx / len, dy / len);
                    let wing = |sweep: f32| {
                        let (s, c_a) = sweep.to_radians().sin_cos();
                        let (rx, ry) = (ux * c_a - uy * s, ux * s + uy * c_a);
                        Point::new(tip.x - 10.0 * rx, tip.y - 10.0 * ry)
                    };
                    for sweep in [25.0, -25.0] {
                        frame.stroke(
                            &Path::line(tip, wing(sweep)),
                            Stroke::default().with_color(c.gain).with_width(2.0),
                        );
                    }
                }

                // The phasor's value in polar form at the midpoint of its visible
                // part, offset perpendicular to the line on whichever side has room —
                // it rides whatever segment is on panel, so it survives the tip or
                // the origin leaving the window. The rectangular coordinates live at
                // the point itself, where the drop lines are pointing.
                if len > 40.0 {
                    let z_polar = format!(
                        "Z = {} ∠ {:.1}°",
                        si(re_op.hypot(im_op), "Ω"),
                        model.phase_deg(mf)
                    );
                    let mid = Point::new((start.x + tip.x) / 2.0, (start.y + tip.y) / 2.0);
                    // The perpendicular of the travel direction; (uy, -ux) is the
                    // upper-left side of an up-right phasor in screen coordinates (y
                    // grows downward). Flip it when there is no room on that side: a
                    // phasor hugging the left edge labels itself on the right, on
                    // either side of the real axis — below the axis the travel is
                    // reversed, so the same flip mirrors.
                    let (ux, uy) = (dx / len, dy / len);
                    let above = im_op >= 0.0;
                    let (nx, ny) = match (mid.x - area.x > 150.0, above) {
                        (true, true) | (false, false) => (uy, -ux),
                        (false, true) | (true, false) => (-uy, ux),
                    };
                    let at = Point::new(mid.x + 14.0 * nx, mid.y + 14.0 * ny);
                    label(
                        &mut frame,
                        z_polar,
                        at,
                        c.gain,
                        12.0,
                        if nx < 0.0 { H::Right } else { H::Left },
                        V::Center,
                    );
                }
            }
        }

        // ---- the point where the locus crosses X = R (the corner the Bode plot calls
        // fRw), named by its geometry rather than by a frequency. Models whose corners
        // say nothing opt out; their key frequencies still fit the window. ----
        if model.marks_corners() {
            for (kf, _) in model.key_freqs() {
                let (re, im) = model.impedance(kf);
                if im < im_lo || im > im_hi {
                    continue;
                }
                let p = Point::new(x_of(re.clamp(re_lo, re_hi)), y_of(im));
                dot(&mut frame, p, c.gain);
                beside(&mut frame, "X = R".to_string(), p, c.dim, 11.0);
            }
        }

        // ---- operating-point marker: dashed projections onto both axes so the phasor
        // can be read straight off the grid. Each projection is clipped to the window,
        // so its on-panel remainder stays visible when the point itself is not. No
        // frequency text: the plane shows where Z sits, and the operating frequency
        // lives in the inputs and results panel. ----
        if let Some(mf) = self.marker_hz.filter(|f| *f > 0.0) {
            let (re_op, im_op) = model.impedance(mf);
            // The two reactance parts that make up X, for a loop with both an L and a
            // C: each gets its own dim dashed line at its own height, above the axis
            // for XL and below it for Xc, so the net X reads as the space between
            // them. Each exists on panel only while its height is in the window.
            if let Some((xl, xc)) = model.reactance_parts(mf) {
                for (x_part, name) in [(xl, "XL"), (-xc, "Xc")] {
                    if x_part < im_lo || x_part > im_hi {
                        continue;
                    }
                    let y = y_of(x_part);
                    let x_end = x_of(re_op.clamp(re_lo, re_hi));
                    frame.stroke(
                        &Path::line(Point::new(area.x, y), Point::new(x_end, y)),
                        dashed(fade(c.dim, 0.8)),
                    );
                    // Named just inside the left end of its line, above it when the
                    // part is inductive and below it when capacitive, so the name
                    // never sits on the line itself.
                    let dy = if x_part >= 0.0 { -9.0 } else { 9.0 };
                    label(
                        &mut frame,
                        name.to_string(),
                        Point::new(area.x + 6.0, y + dy),
                        c.dim,
                        11.0,
                        H::Left,
                        V::Center,
                    );
                }
            }
            // Horizontal projection at height X, onto the imaginary axis: labelled
            // with the X coordinate where it meets that axis (the left edge). It runs
            // parallel to the R axis, so it exists on panel only while that height is
            // in the window; it ends at the point, or at the right edge when R is
            // beyond the window.
            if im_op >= im_lo && im_op <= im_hi {
                let y = y_of(im_op);
                let x_end = x_of(re_op.clamp(re_lo, re_hi));
                frame.stroke(
                    &Path::line(Point::new(area.x, y), Point::new(x_end, y)),
                    dashed(fade(c.phase, 0.6)),
                );
                // On the tick-label side of the axis, in the dim tick color and the
                // same signed-j style: it is an axis reading, not part of the dashed
                // projection itself.
                label(
                    &mut frame,
                    fmt_im(im_op),
                    Point::new(area.x - 8.0, y),
                    c.dim,
                    11.0,
                    H::Right,
                    V::Center,
                );
            }
            // Vertical projection at R: it spans between the point and the real axis
            // (which side of the axis that is depends on the sign of X), so whatever
            // intersects the window is drawn — a point outside the view still leaves
            // its full-height guide, on either side of the axis. Its foot is labelled
            // with the R coordinate in the tick-label row, whether that foot is the
            // real axis itself or just the window's edge while the axis is scrolled
            // out of view.
            let seg_lo = im_op.min(0.0).max(im_lo);
            let seg_hi = im_op.max(0.0).min(im_hi);
            if re_op <= re_hi && seg_lo < seg_hi {
                let x = x_of(re_op);
                frame.stroke(
                    &Path::line(Point::new(x, y_of(seg_hi)), Point::new(x, y_of(seg_lo))),
                    dashed(fade(c.phase, 0.6)),
                );
                // Below the axis, in the row the R tick labels live in, dim like
                // them — it is an axis reading, not part of the projection.
                label(
                    &mut frame,
                    fmt_tick(re_op),
                    Point::new(x, bottom + 6.0),
                    c.dim,
                    11.0,
                    H::Center,
                    V::Top,
                );
            }
            // The point itself, only when it is actually on the panel, marked with its
            // rectangular coordinates just below the horizontal projection.
            if im_op >= im_lo && im_op <= im_hi && re_op <= re_hi {
                let p = Point::new(x_of(re_op), y_of(im_op));
                dot(&mut frame, p, c.gain);
                let rect = fmt_z_rect(re_op, im_op, "Ω");
                if p.x < right - 130.0 {
                    label(
                        &mut frame,
                        rect,
                        Point::new(p.x + 10.0, p.y + 14.0),
                        c.gain,
                        11.0,
                        H::Left,
                        V::Center,
                    );
                } else {
                    label(
                        &mut frame,
                        rect,
                        Point::new(p.x - 10.0, p.y + 14.0),
                        c.gain,
                        11.0,
                        H::Right,
                        V::Center,
                    );
                }
            }
        }

        // ---- hover readout (hidden while dragging): the phasor under the cursor in
        // rectangular coordinates, with the polar form underneath. Hover is still
        // tracked as log10(f) internally, but the plane never shows a frequency. ----
        if state.drag.is_none() && model.tracks_hover() {
            let (slo, shi) = self.sweep();
            if let Some(hl) = self.hover.filter(|h| *h >= slo && *h <= shi) {
                let f = 10f64.powf(hl);
                let (re, im) = model.impedance(f);
                let p = Point::new(x_of(re.clamp(re_lo, re_hi)), y_of(im.clamp(im_lo, im_hi)));
                dot(&mut frame, p, c.gain);

                // A pure part reads cleaner as "j1.59 kΩ" than as "0 + j1.59 kΩ".
                let z_rect = format!("Z = {}", fmt_z_rect(re, im, "Ω"));
                let z_polar = format!("  = {} ∠ {:.1}°", si(re.hypot(im), "Ω"), model.phase_deg(f));
                frame.fill_rectangle(
                    Point::new(area.x + 6.0, area.y + 4.0),
                    Size::new(340.0, 40.0),
                    c.hover_bg,
                );
                label(
                    &mut frame,
                    z_rect,
                    Point::new(area.x + 14.0, area.y + 15.0),
                    c.text,
                    12.0,
                    H::Left,
                    V::Center,
                );
                label(
                    &mut frame,
                    z_polar,
                    Point::new(area.x + 14.0, area.y + 33.0),
                    c.text,
                    12.0,
                    H::Left,
                    V::Center,
                );
            }
        }

        vec![frame.into_geometry()]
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
}

fn label(
    frame: &mut Frame,
    content: String,
    position: Point,
    color: Color,
    size: f32,
    h: alignment::Horizontal,
    v: alignment::Vertical,
) {
    if !position.x.is_finite() || !position.y.is_finite() {
        return;
    }
    frame.fill_text(Text {
        content,
        position,
        color,
        size: size.into(),
        align_x: h.into(),
        align_y: v,
        ..Text::default()
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::reactance::{CapacitorInput, InductorInput};
    use std::f64::consts::PI;

    fn plane(coil: InductorInput, marker_hz: f64) -> PlanePlot<()> {
        PlanePlot {
            model: Some(Model::Xl(coil)),
            marker_hz: Some(marker_hz),
            view: None,
            hover: None,
            points: 24,
            on_event: |_| (),
        }
    }

    fn cap_plane(cap: CapacitorInput, marker_hz: f64) -> PlanePlot<()> {
        PlanePlot {
            model: Some(Model::Xc(cap)),
            marker_hz: Some(marker_hz),
            view: None,
            hover: None,
            points: 24,
            on_event: |_| (),
        }
    }

    #[test]
    fn the_default_window_fits_the_operating_point_not_the_sweep_end() {
        // The sweep runs two decades past the reference, reaching XL ≈ 100 kΩ for the
        // default coil; fitting that left the 1 kHz operating point (XL ≈ 63 Ω) a
        // fraction of a pixel tall. The window now comes from the marker itself.
        let coil = InductorInput {
            voltage_rms: 1.0,
            inductance_h: 0.01,
            winding_ohm: 8.0,
        };
        let (lo, top) = plane(coil, 1_000.0).auto_window(1.0);
        let xl = 2.0 * PI * 1_000.0 * 0.01;
        // 1.3× headroom over the point dominates the equal-aspect R fit here
        // (8 Ω needs only 8/1.0 of window).
        assert_eq!(lo, 0.0, "inductor data never goes negative");
        assert!((top - nice_ceiling(xl * 1.3)).abs() < 1e-9, "top = {top}");
        assert!(
            top < 10.0 * xl,
            "window must stay near the operating point, got {top}"
        );
    }

    #[test]
    fn the_default_window_always_leaves_headroom_over_the_marker() {
        // Whatever the coil and frequency, the operating point sits below the ceiling
        // (1.3× headroom, snapped up to a 1-2-5 value).
        for (henry, hz) in [(0.01, 1.0e3), (1.0e-3, 50.0), (10.0, 1.0e6)] {
            let coil = InductorInput {
                voltage_rms: 1.0,
                inductance_h: henry,
                winding_ohm: 0.0,
            };
            let (_, top) = plane(coil, hz).auto_window(1.0);
            let xl = 2.0 * PI * hz * henry;
            assert!(
                xl > 0.0 && top >= xl,
                "f = {hz}: ceiling {top} below XL {xl}"
            );
        }
    }

    #[test]
    fn the_default_window_also_fits_a_resistive_point_horizontally() {
        // At 5 Hz the coil is almost pure resistance (XL ≈ 0.31 Ω against Rw = 8 Ω).
        // The equal-aspect width is im_span × aspect, so the window must stretch to
        // Rw/aspect instead of hugging the tiny reactance — otherwise the phasor is
        // pushed past the right edge and pokes in clipped.
        let coil = InductorInput {
            voltage_rms: 1.0,
            inductance_h: 0.01,
            winding_ohm: 8.0,
        };
        let aspect = 1.0;
        let (_, top) = plane(coil, 5.0).auto_window(aspect);
        assert!(
            top * aspect >= 8.0 * 1.15,
            "ceiling {top} leaves no width for Rw = 8"
        );
    }

    #[test]
    fn imaginary_axis_values_read_as_signed_multiples_of_j() {
        assert_eq!(fmt_im(62.831), "+62.831j");
        assert_eq!(fmt_im(-50.0), "-50j");
        assert_eq!(fmt_im(1_500.0), "+1.5kj");
        assert_eq!(fmt_im(0.0), "0");
    }

    #[test]
    fn the_window_follows_a_negative_locus_below_the_real_axis() {
        // A capacitive locus (all X negative) must push the window below the real
        // axis while keeping it anchored there, with the headroom and horizontal-fit
        // rules mirrored.
        assert_eq!(snap_window(-65.0, 0.0, 0.0), (-100.0, 0.0));
        // A resistive negative point stretches the window deeper, never upward past
        // the real axis.
        let (lo, hi) = snap_window(-0.5, 0.0, 9.2);
        assert_eq!(hi, 0.0);
        assert!(lo <= -9.2, "span must reach the horizontal fit, got {lo}");
    }

    #[test]
    fn the_capacitors_default_window_mirrors_the_inductors_below_the_axis() {
        // The default 1 µF cap at 1 kHz sits at X = -159 Ω; the automatic window must
        // reach 1.3× below the real axis and never above it, exactly as the coil's
        // window reaches above.
        let cap = CapacitorInput::default();
        let (lo, hi) = cap_plane(cap, 1_000.0).auto_window(1.0);
        let xc = 1.0 / (2.0 * PI * 1_000.0 * 1.0e-6);
        assert_eq!(hi, 0.0, "capacitor data never goes positive");
        assert!((lo + nice_ceiling(xc * 1.3)).abs() < 1e-9, "lo = {lo}");
        assert!(lo > -10.0 * xc, "window must stay near the point, got {lo}");
    }

    #[test]
    fn rectangular_labels_put_the_sign_on_the_j_not_the_number() {
        // "8 + j-63.8Ω" is unreadable; the j term carries its own sign, and a purely
        // reactive Z drops the (zero) resistance term.
        assert_eq!(fmt_z_rect(8.0, 62.8, "Ω"), "8 Ω + j62.8 Ω");
        assert_eq!(fmt_z_rect(8.0, -62.8, "Ω"), "8 Ω - j62.8 Ω");
        assert_eq!(fmt_z_rect(0.0, 62.8, "Ω"), "j62.8 Ω");
        assert_eq!(fmt_z_rect(0.0, -62.8, "Ω"), "-j62.8 Ω");
        // Resistance indistinguishable from zero (the round trip leaves ~1e-17)
        // still reads as pure reactance.
        assert_eq!(fmt_z_rect(1e-15, -62.8, "Ω"), "-j62.8 Ω");
    }

    #[test]
    fn nice_ceiling_snaps_up_to_a_one_two_five_value() {
        assert_eq!(nice_ceiling(189.5), 200.0);
        assert_eq!(nice_ceiling(1.0), 1.0);
        assert_eq!(nice_ceiling(0.0), 1.0);
        assert_eq!(nice_ceiling(f64::NAN), 1.0);
    }
}
