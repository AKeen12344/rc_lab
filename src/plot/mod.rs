//! Plots drawn on an Iced canvas (vector graphics, so they stay sharp): the Bode plot in
//! `bode`, the impedance plane in `plane` (both interactive) and the plain voltage-against-time
//! waveforms in `wave`. This module holds what they share: the theme colors, the plot margins,
//! and the events and view state the app owns. The mouse handling is in `input`.
use iced::{
    alignment,
    widget::canvas::{Frame, LineDash, Path, Stroke, Text},
    Color, Point, Rectangle, Size, Theme,
};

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

mod bode;
mod input;
mod model;
mod plane;
mod ticks;
mod wave;

pub use bode::BodePlot;
pub use input::PlotState;
pub use model::Model;
pub use plane::PlanePlot;
pub use wave::{TraceRole, Wave, WavePlot, WaveTrace};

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

fn plot_area(size: Size) -> Rectangle {
    Rectangle::new(
        Point::new(ML, MT),
        Size::new(
            (size.width - ML - MR).max(1.0),
            (size.height - MT - MB).max(1.0),
        ),
    )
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

fn dashed(color: Color) -> Stroke<'static> {
    Stroke {
        line_dash: LineDash {
            segments: &[6.0, 4.0],
            offset: 0,
        },
        ..Stroke::default().with_color(color).with_width(1.0)
    }
}

/// A point marked on a curve: a filled circle with a ring in the frame color.
fn dot(frame: &mut Frame, center: Point, color: Color, ring: Color) {
    frame.fill(&Path::circle(center, 5.0), color);
    frame.stroke(
        &Path::circle(center, 5.0),
        Stroke::default().with_color(ring).with_width(1.5),
    );
}
