//! Interactive Bode plot drawn on an Iced canvas (vector graphics, so it stays sharp).
//! Wheel = zoom at cursor, drag = pan, double-click = reset, hover = readout.
use crate::calculator::{FilterInput, RcOutput};
use crate::coupled::CoupledInput;
use crate::lcr::{LcrInput, LcrOutput};
use crate::rl::{RlInput, RlOutput};
use iced::{
    alignment, event, mouse,
    widget::canvas::{self, Frame, Geometry, LineDash, Path, Stroke, Text},
    Color, Point, Rectangle, Renderer, Size, Theme,
};
use std::time::{Duration, Instant};

const MIN_LOG: f64 = -6.0;
const MAX_LOG: f64 = 12.0;
const MIN_SPAN: f64 = 0.02; // decades

const ML: f32 = 66.0;
const MR: f32 = 66.0;
const MT: f32 = 36.0;
const MB: f32 = 46.0;
/// Plot colours derived from the active theme, so light and dark themes both work.
#[derive(Clone, Copy)]
struct Colors {
    bg: Color,
    panel: Color,
    text: Color,
    dim: Color,
    grid: Color,
    grid_major: Color,
    frame: Color,
    guide: Color,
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
            guide: fade(text, 0.35),
            hover_bg: fade(bg, 0.85),
            // "strong" shades stay readable on both light and dark backgrounds.
            gain: ext.success.strong.color,
            phase: ext.warning.strong.color,
            mid: ext.primary.strong.color,
        }
    }
}

// ---------------------------------------------------------------------------
// Model: what the plot knows how to evaluate
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub enum Model {
    Rc(FilterInput),
    Lcr(LcrInput),
    Coupled(CoupledInput),
    Rl(RlInput),
}

impl Model {
    fn gain_db(self, f: f64) -> f64 {
        let mag = match self {
            Model::Rc(m) => m.magnitude(f),
            Model::Lcr(m) => m.magnitude(f),
            Model::Coupled(m) => m.magnitude(f),
            Model::Rl(m) => m.magnitude(f),
        };
        20.0 * mag.max(1e-12).log10()
    }

    fn phase_deg(self, f: f64) -> f64 {
        match self {
            Model::Rc(m) => m.phase_deg(f),
            Model::Lcr(m) => m.phase_deg(f),
            Model::Coupled(m) => m.phase_deg(f),
            Model::Rl(m) => m.phase_deg(f),
        }
    }

    /// Cutoff (RC) or resonance (LCR), with its label.
    /// Cutoff (RC) or resonance (LCR), with its label. Always finite and inside the plot limits.
    fn key_freq(self) -> (f64, &'static str) {
        let (f, name) = match self {
            Model::Rc(m) => (m.cutoff_hz(), "fc"),
            Model::Lcr(m) => (m.resonant_hz(), "f0"),
            Model::Coupled(m) => (m.high_pass_hz(), "fHP"),
            Model::Rl(m) => (m.pole_hz(), "fp"),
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
    fn key_freqs(self) -> Vec<(f64, &'static str)> {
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
            _ => vec![self.key_freq()],
        }
    }

    /// Frequency span in Hz that covers the default view and the marker: what QSPICE sweeps.
    pub fn sweep_hz(self, marker_hz: f64) -> (f64, f64) {
        let (lo, hi) = self.auto_range(Some(marker_hz));
        (10f64.powf(lo), 10f64.powf(hi))
    }

    /// Default view as a log10(frequency) range.
    fn auto_range(self, marker_hz: Option<f64>) -> (f64, f64) {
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
        };
        if let Some(mf) = marker_hz.filter(|f| *f > 0.0) {
            let l = mf.log10();
            lo = lo.min(l - 0.5);
            hi = hi.max(l + 0.5);
        }
        let lo = lo.max(MIN_LOG);
        (lo, hi.min(MAX_LOG).max(lo + MIN_SPAN))
    }

    fn gain_range(self) -> (f64, f64) {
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
        }
    }

    fn phase_range(self) -> (f64, f64) {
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
        }
    }

}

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
    start_x: f32,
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
                let Some(p) = inside else {
                    return None;
                };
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
                let Some(p) = inside else {
                    return None;
                };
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
                    let Some(p) = rel else {
                        return None;
                    };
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
            "Gain (dB)".into(),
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

            let text = format!("{kname} = {} · {:.1} dB", fmt_hz(*kf), model.gain_db(*kf));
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
                        "{}   |   {:.2} dB   |   {:.1}°",
                        fmt_hz(f),
                        model.gain_db(f),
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
// Helpers
// ---------------------------------------------------------------------------------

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
        align_y: v.into(),
        ..Text::default()
    });
}

fn pick_step(range: f64, steps: &[f64], max_ticks: f64) -> f64 {
    steps
        .iter()
        .copied()
        .find(|s| range / s <= max_ticks)
        .unwrap_or(*steps.last().unwrap_or(&1.0))
}

fn ticks(lo: f64, hi: f64, step: f64) -> impl Iterator<Item = f64> {
    let first = (lo / step).ceil() as i64;
    let last = (hi / step).floor() as i64;
    (first..=last).map(move |i| i as f64 * step)
}

/// (frequency, is_major, has_label) for the vertical grid.
fn freq_ticks(lo: f64, hi: f64) -> Vec<(f64, bool, bool)> {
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

fn trim_num(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

fn fmt_tick(f: f64) -> String {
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

fn fmt_hz(f: f64) -> String {
    let (v, unit) = if f >= 1e6 {
        (f / 1e6, "MHz")
    } else if f >= 1e3 {
        (f / 1e3, "kHz")
    } else {
        (f, "Hz")
    };
    format!("{} {}", trim_num(v, 3), unit)
}
