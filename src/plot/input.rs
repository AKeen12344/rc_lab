//! Mouse handling shared by the interactive plots. [`PlotState::gesture`] turns raw events
//! into what they mean on a plot; [`AlongX`] then handles the whole set for the plots that
//! zoom and pan sideways. The impedance plane, which moves up and down, reads the gestures
//! itself.
use super::{plot_area, PlotEvent};
use iced::{
    mouse,
    widget::{canvas, Action},
    Point, Rectangle, Vector,
};
use std::time::{Duration, Instant};

/// Two presses closer together than this are a double-click.
const DOUBLE_CLICK: Duration = Duration::from_millis(350);

#[derive(Default)]
pub struct PlotState {
    drag: Option<Drag>,
    last_click: Option<Instant>,
    hovering: bool,
}

#[derive(Clone, Copy)]
struct Drag {
    from: Point,
    /// The range on show when the button went down.
    range: (f64, f64),
}

/// What a mouse event means on a plot.
pub(super) enum Gesture {
    /// The wheel turned over the plot.
    Wheel {
        at: Point,
        notches: f64,
    },
    /// The button went down on the plot: a drag may follow.
    Press,
    DoubleClick,
    /// Moved with the button held: the range at the press, and how far the cursor has gone.
    Drag {
        range: (f64, f64),
        by: Vector,
    },
    /// Moved with the button up: where, if over the plot.
    Move(Option<Point>),
    /// The cursor left the canvas.
    Left,
}

impl PlotState {
    /// Reads `event` and keeps track of the drag. `range` is what the plot shows now.
    pub(super) fn gesture(
        &mut self,
        event: &iced::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
        range: (f64, f64),
    ) -> Option<Gesture> {
        let canvas::Event::Mouse(mouse_event) = event else {
            return None;
        };
        let area = plot_area(bounds.size());
        let rel = cursor
            .position()
            .map(|p| Point::new(p.x - bounds.x, p.y - bounds.y));
        let inside = rel.filter(|p| area.contains(*p));

        match mouse_event {
            mouse::Event::WheelScrolled { delta } => {
                let at = inside?;
                let notches = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => *y / 40.0,
                } as f64;
                (notches != 0.0).then_some(Gesture::Wheel { at, notches })
            }
            mouse::Event::ButtonPressed(mouse::Button::Left) => {
                let from = inside?;
                let now = Instant::now();
                let double = self
                    .last_click
                    .is_some_and(|t| now.saturating_duration_since(t) < DOUBLE_CLICK);
                if double {
                    self.last_click = None;
                    self.drag = None;
                    return Some(Gesture::DoubleClick);
                }
                self.last_click = Some(now);
                self.drag = Some(Drag { from, range });
                Some(Gesture::Press)
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) => {
                self.drag = None;
                None
            }
            mouse::Event::CursorMoved { .. } => match self.drag {
                Some(drag) => Some(Gesture::Drag {
                    range: drag.range,
                    by: rel? - drag.from,
                }),
                None => Some(Gesture::Move(inside)),
            },
            mouse::Event::CursorLeft => Some(Gesture::Left),
            _ => None,
        }
    }

    pub(super) fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// The hover to publish now that the cursor reads `at`: `Some(None)` once, on leaving.
    fn hover(&mut self, at: Option<f64>) -> Option<Option<f64>> {
        let was = std::mem::replace(&mut self.hovering, at.is_some());
        (was || at.is_some()).then_some(at)
    }

    pub(super) fn interaction(
        &self,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if self.dragging() {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(bounds) {
            mouse::Interaction::Crosshair
        } else {
            mouse::Interaction::default()
        }
    }
}

/// A plot that zooms and pans along its x axis, and reads out the value under the cursor.
pub(super) trait AlongX<M> {
    /// The x range on show, or `None` when there is nothing to interact with.
    fn x_range(&self) -> Option<(f64, f64)>;
    /// The range after `notches` of the wheel at `at`, 0 to 1 across the plot.
    fn zoomed(&self, range: (f64, f64), at: f64, notches: f64) -> (f64, f64);
    /// A range `span` wide starting as near `from` as the plot allows.
    fn panned(&self, from: f64, span: f64) -> (f64, f64);
    fn publish(&self, event: PlotEvent) -> M;

    fn handle(
        &self,
        state: &mut PlotState,
        event: &iced::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<M>> {
        let (lo, hi) = self.x_range()?;
        let area = plot_area(bounds.size());
        let across = |p: Point| ((p.x - area.x) / area.width) as f64;
        let emit = |e: PlotEvent| Action::publish(self.publish(e));
        let view = |range| Some(emit(PlotEvent::View(range)).and_capture());

        match state.gesture(event, bounds, cursor, (lo, hi))? {
            Gesture::Wheel { at, notches } => {
                view(Some(self.zoomed((lo, hi), across(at), notches)))
            }
            Gesture::Press => Some(Action::capture()),
            Gesture::DoubleClick => view(None),
            Gesture::Drag { range, by } => {
                let span = range.1 - range.0;
                let from = range.0 - (by.x / area.width) as f64 * span;
                view(Some(self.panned(from, span)))
            }
            Gesture::Move(at) => state
                .hover(at.map(|p| lo + across(p) * (hi - lo)))
                .map(|h| emit(PlotEvent::Hover(h))),
            Gesture::Left => state.hover(None).map(|h| emit(PlotEvent::Hover(h))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaving_the_plot_is_published_once() {
        let mut state = PlotState::default();
        assert_eq!(state.hover(None), None);
        assert_eq!(state.hover(Some(1.0)), Some(Some(1.0)));
        assert_eq!(state.hover(None), Some(None));
        assert_eq!(state.hover(None), None);
    }
}
