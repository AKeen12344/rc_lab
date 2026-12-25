//! The Bode plot: gain and phase against log frequency, drawn on an Iced canvas.
//! Wheel = zoom at cursor, drag = pan, double-click = reset, hover = readout.
use super::input::AlongX;
use super::ticks::{fmt_hz, fmt_tick, freq_ticks, pick_step, ticks};
use super::{
    dashed, dot, fade, label, plot_area, Colors, Model, PlotEvent, PlotState, MAX_LOG, MIN_LOG,
    MIN_SPAN,
};
use iced::{
    alignment::{Horizontal as H, Vertical as V},
    mouse,
    widget::canvas::{self, Frame, Geometry, Path, Stroke},
    Color, Point, Rectangle, Renderer, Size, Theme,
};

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

/// The x axis is log10 of the frequency.
impl<M> AlongX<M> for BodePlot<M> {
    fn x_range(&self) -> Option<(f64, f64)> {
        Some(self.range())
    }

    fn zoomed(&self, (lo, hi): (f64, f64), at: f64, notches: f64) -> (f64, f64) {
        let span = hi - lo;
        let new_span = (span * 0.8f64.powf(notches)).clamp(MIN_SPAN, MAX_LOG - MIN_LOG - 0.1);
        let anchor = lo + at * span;
        let new_lo = (anchor - at * new_span).clamp(MIN_LOG, MAX_LOG - new_span);
        (new_lo, new_lo + new_span)
    }

    fn panned(&self, from: f64, span: f64) -> (f64, f64) {
        let lo = from.clamp(MIN_LOG, MAX_LOG - span);
        (lo, lo + span)
    }

    fn publish(&self, event: PlotEvent) -> M {
        (self.on_event)(event)
    }
}

/// The panel being drawn: its pixel area, the ranges of its three axes and the colors.
/// Frequencies along x are log10 of Hz.
struct Chart {
    c: Colors,
    area: Rectangle,
    lo: f64,
    hi: f64,
    g_lo: f64,
    g_hi: f64,
    p_lo: f64,
    p_hi: f64,
}

impl Chart {
    fn x_of(&self, lf: f64) -> f32 {
        self.area.x + (((lf - self.lo) / (self.hi - self.lo)) as f32) * self.area.width
    }

    fn gain_y(&self, g: f64) -> f32 {
        self.area.y + (((self.g_hi - g) / (self.g_hi - self.g_lo)) as f32) * self.area.height
    }

    fn phase_y(&self, p: f64) -> f32 {
        self.area.y + (((self.p_hi - p) / (self.p_hi - self.p_lo)) as f32) * self.area.height
    }

    fn right(&self) -> f32 {
        self.area.x + self.area.width
    }

    fn bottom(&self) -> f32 {
        self.area.y + self.area.height
    }

    /// The point on the gain curve at `lf`, held inside the panel.
    fn gain_point(&self, model: Model, lf: f64) -> Point {
        let g = model.gain_db(10f64.powf(lf));
        let g = if g.is_finite() {
            g.clamp(self.g_lo, self.g_hi)
        } else {
            self.g_lo
        };
        Point::new(self.x_of(lf), self.gain_y(g))
    }

    /// The point on the phase curve at `lf`, held inside the panel.
    fn phase_point(&self, model: Model, lf: f64) -> Point {
        let p = model.phase_deg(10f64.powf(lf));
        let p = if p.is_finite() {
            p.clamp(self.p_lo, self.p_hi)
        } else {
            self.p_lo
        };
        Point::new(self.x_of(lf), self.phase_y(p))
    }

    /// A line down the whole panel at `x`.
    fn vertical(&self, x: f32) -> Path {
        Path::line(Point::new(x, self.area.y), Point::new(x, self.bottom()))
    }

    /// Both curves' points at `lf`, as dots.
    fn dots(&self, frame: &mut Frame, model: Model, lf: f64) {
        dot(frame, self.gain_point(model, lf), self.c.gain, self.c.frame);
        dot(
            frame,
            self.phase_point(model, lf),
            self.c.phase,
            self.c.frame,
        );
    }

    /// The gain grid and its labels on the left.
    fn gain_grid(&self, frame: &mut Frame) {
        let step = pick_step(self.g_hi - self.g_lo, &[5.0, 10.0, 20.0, 25.0, 50.0], 9.0);
        for g in ticks(self.g_lo, self.g_hi, step) {
            let y = self.gain_y(g);
            frame.stroke(
                &Path::line(Point::new(self.area.x, y), Point::new(self.right(), y)),
                Stroke::default().with_color(self.c.grid).with_width(1.0),
            );
            label(
                frame,
                format!("{g:.0}"),
                Point::new(self.area.x - 8.0, y),
                self.c.gain,
                11.0,
                H::Right,
                V::Center,
            );
        }
    }

    /// The phase ticks and labels on the right.
    fn phase_labels(&self, frame: &mut Frame) {
        let step = pick_step(
            self.p_hi - self.p_lo,
            &[5.0, 10.0, 15.0, 30.0, 45.0, 90.0],
            8.0,
        );
        for p in ticks(self.p_lo, self.p_hi, step) {
            let y = self.phase_y(p);
            frame.stroke(
                &Path::line(
                    Point::new(self.right(), y),
                    Point::new(self.right() + 4.0, y),
                ),
                Stroke::default().with_color(self.c.phase).with_width(1.0),
            );
            label(
                frame,
                format!("{p:.0}°"),
                Point::new(self.right() + 8.0, y),
                self.c.phase,
                11.0,
                H::Left,
                V::Center,
            );
        }
    }

    /// The frequency grid and its labels along the bottom.
    fn frequency_grid(&self, frame: &mut Frame) {
        for (f, major, labeled) in freq_ticks(self.lo, self.hi) {
            let x = self.x_of(f.log10());
            let color = if major {
                self.c.grid_major
            } else {
                self.c.grid
            };
            frame.stroke(
                &self.vertical(x),
                Stroke::default().with_color(color).with_width(1.0),
            );
            if labeled {
                label(
                    frame,
                    fmt_tick(f),
                    Point::new(x, self.bottom() + 6.0),
                    self.c.dim,
                    11.0,
                    H::Center,
                    V::Top,
                );
            }
        }
    }

    /// The border round the panel and the three axis titles.
    fn axes(&self, frame: &mut Frame, size: Size, y_title: &str) {
        frame.stroke(
            &Path::rectangle(self.area.position(), self.area.size()),
            Stroke::default().with_color(self.c.frame).with_width(1.0),
        );
        label(
            frame,
            y_title.into(),
            Point::new(10.0, 16.0),
            self.c.gain,
            12.0,
            H::Left,
            V::Center,
        );
        label(
            frame,
            "Phase (°)".into(),
            Point::new(size.width - 10.0, 16.0),
            self.c.phase,
            12.0,
            H::Right,
            V::Center,
        );
        label(
            frame,
            "Frequency (Hz)".into(),
            Point::new(self.area.x + self.area.width / 2.0, size.height - 10.0),
            self.c.dim,
            12.0,
            H::Center,
            V::Center,
        );
    }

    /// The gain and phase curves, from `n` even steps plus the exact critical points.
    fn curves(&self, frame: &mut Frame, model: Model, keys: &[(f64, &str)], n: usize) {
        let (lo, hi) = (self.lo, self.hi);
        let mut logs: Vec<f64> = (0..n)
            .map(|i| lo + (hi - lo) * i as f64 / (n - 1) as f64)
            .collect();
        for (kf, _) in keys {
            let kl = kf.log10();
            if kl > lo && kl < hi {
                logs.push(kl);
            }
        }
        logs.sort_by(|a, b| a.total_cmp(b));

        let build_path = |point_at: &dyn Fn(f64) -> Point| {
            Path::new(|b| {
                let mut started = false;
                for &l in &logs {
                    let p = point_at(l);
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
        let gain_path = build_path(&|l| self.gain_point(model, l));
        let phase_path = build_path(&|l| self.phase_point(model, l));

        frame.stroke(
            &phase_path,
            Stroke::default().with_color(self.c.phase).with_width(2.0),
        );
        frame.stroke(
            &gain_path,
            Stroke::default().with_color(self.c.gain).with_width(2.0),
        );
    }

    /// A dashed line, ringed dots and a named value at each critical frequency in view.
    fn corners(&self, frame: &mut Frame, model: Model, keys: &[(f64, &str)]) {
        // Clear of the hover readout.
        let base_y = if keys.len() > 1 { 40.0 } else { 12.0 };
        for (i, (kf, kname)) in keys.iter().enumerate() {
            let kl = kf.log10();
            if kl < self.lo || kl > self.hi {
                continue;
            }
            let is_mid = *kname == "fMid";
            let tint = if is_mid { self.c.mid } else { self.c.dim };
            let line_color = if is_mid {
                Color::from_rgba(0.75, 0.55, 1.0, 0.6)
            } else {
                self.c.frame
            };
            let x = self.x_of(kl);
            frame.stroke(&self.vertical(x), dashed(line_color));
            for (center, color) in [
                (self.gain_point(model, kl), self.c.gain),
                (self.phase_point(model, kl), self.c.phase),
            ] {
                dot(frame, center, color, self.c.frame);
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
            let y = self.area.y + base_y + 14.0 * i as f32;
            let (at_x, side) = if x > self.right() - 190.0 {
                (x - 5.0, H::Right)
            } else {
                (x + 5.0, H::Left)
            };
            label(
                frame,
                text,
                Point::new(at_x, y),
                tint,
                11.0,
                side,
                V::Center,
            );
        }
    }

    /// The line and dots at the operating frequency.
    fn operating_marker(&self, frame: &mut Frame, model: Model, mf: f64) {
        let l = mf.log10();
        if l >= self.lo && l <= self.hi {
            frame.stroke(
                &self.vertical(self.x_of(l)),
                dashed(fade(self.c.phase, 0.6)),
            );
            self.dots(frame, model, l);
        }
    }

    /// The crosshair at the hovered frequency and what both curves read there.
    fn readout(&self, frame: &mut Frame, model: Model, hl: f64) {
        frame.stroke(
            &self.vertical(self.x_of(hl)),
            Stroke::default().with_color(self.c.bg).with_width(1.0),
        );
        self.dots(frame, model, hl);

        let f = 10f64.powf(hl);
        frame.fill_rectangle(
            Point::new(self.area.x + 6.0, self.area.y + 4.0),
            Size::new(310.0, 22.0),
            self.c.hover_bg,
        );
        label(
            frame,
            format!(
                "{}   |   {:.2} {}   |   {:.1}°",
                fmt_hz(f),
                model.gain_db(f),
                model.y_unit(),
                model.phase_deg(f)
            ),
            Point::new(self.area.x + 14.0, self.area.y + 15.0),
            self.c.text,
            12.0,
            H::Left,
            V::Center,
        );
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
        self.handle(state, event, bounds, cursor)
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
        let chart = Chart {
            c,
            area,
            lo,
            hi,
            g_lo,
            g_hi,
            p_lo,
            p_hi,
        };
        chart.gain_grid(&mut frame);
        chart.phase_labels(&mut frame);
        chart.frequency_grid(&mut frame);
        let y_title = self.model.map_or("Gain (dB)", |m| m.y_title());
        chart.axes(&mut frame, size, y_title);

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

        let keys = model.key_freqs();
        chart.curves(&mut frame, model, &keys, self.points.max(8));
        chart.corners(&mut frame, model, &keys);
        if let Some(mf) = self.marker_hz.filter(|f| *f > 0.0) {
            chart.operating_marker(&mut frame, model, mf);
        }
        // The crosshair and readout are hidden while dragging.
        if !state.dragging() {
            if let Some(hl) = self.hover.filter(|h| *h >= lo && *h <= hi) {
                chart.readout(&mut frame, model, hl);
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
        state.interaction(bounds, cursor)
    }
}
