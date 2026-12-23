//! Widgets and layout pieces shared by every page. Nothing in here knows about a particular
//! circuit and nothing about the application's own `M` type: every widget is generic
//! over the message `M` its caller wants back.
use std::cell::RefCell;

use crate::model::supply::DiodeKind;
use crate::model::units::VoltageKind;
use crate::plot::{BodePlot, Model, PlanePlot, PlotEvent, PlotView, Wave, WavePlot};
use crate::practice::si;
use crate::schematic::Schematic;
use iced::{
    widget::{
        button, canvas::Canvas, center, column, container, mouse_area, opaque, pick_list, row,
        scrollable, stack, svg, text, text_input, Column, Space,
    },
    Background, Color, Element, Fill, Length, Padding, Theme,
};

pub const ERROR_RED: iced::Color = iced::Color::from_rgb(1.0, 0.35, 0.3);

/// Width of the label column in a settings row.
pub const LABEL_WIDTH: f32 = 112.0;

// Progressive refinement: the plot starts crude and sharpens over a few frames.
pub const MAX_STEP: u8 = 6;

pub fn points_for(step: u8) -> usize {
    24usize << step // 24, 48, ... 1536
}

/// Draw `content` as a window over `base`, dimming everything behind it. Clicking the dimmed
/// area sends `on_blur`; clicks never fall through to the page underneath.
pub fn modal<'a, M: Clone + 'a>(
    base: Element<'a, M>,
    content: Element<'a, M>,
    on_blur: M,
) -> Element<'a, M> {
    stack![
        base,
        opaque(
            mouse_area(center(opaque(content)).style(|_theme| container::Style {
                background: Some(Background::Color(Color {
                    a: 0.7,
                    ..Color::BLACK
                })),
                ..container::Style::default()
            }))
            .on_press(on_blur)
        )
    ]
    .into()
}

pub fn plot_canvas<M: 'static>(
    model: Option<Model>,
    marker_hz: Option<f64>,
    ui: PlotView,
    step: u8,
    on_event: fn(PlotEvent) -> M,
) -> Element<'static, M> {
    // Z(f) = Rw + j·XL, Z(f) = ESR - j·Xc and Z(f) = R + j(XL - Xc) are each a single
    // line on the complex plane, so the reactance pages draw that phasor directly
    // instead of the magnitude/angle Bode pair.
    match model {
        Some(Model::Xl(_) | Model::Xc(_) | Model::Xlcr(_)) => Canvas::new(PlanePlot {
            model,
            marker_hz,
            view: ui.view,
            on_event,
        })
        .width(Fill)
        .height(Fill)
        .into(),
        _ => Canvas::new(BodePlot {
            model,
            marker_hz,
            view: ui.view,
            hover: ui.hover,
            points: points_for(step),
            on_event,
        })
        .width(Fill)
        .height(Fill)
        .into(),
    }
}

pub fn plot_panel<M: Clone + 'static>(
    canvas: Element<'static, M>,
    title: &'static str,
    ui: PlotView,
    step: u8,
    reset: M,
) -> Element<'static, M> {
    let status = if step < MAX_STEP {
        format!("Refining… {} points", points_for(step))
    } else {
        "Scroll to zoom · drag to pan · double-click to reset".to_string()
    };

    container(
        column![
            row![
                text(title).size(18),
                Space::new().width(Fill),
                text(status).size(13),
                button(text("Reset view").size(13)).on_press_maybe(ui.view.map(|_| reset)),
            ]
            .spacing(10)
            .align_y(iced::Alignment::Center),
            canvas,
        ]
        .spacing(8)
        .width(Fill)
        .height(Fill),
    )
    .padding(12)
    .width(Fill)
    .height(Fill)
    .into()
}

/// The panel that hosts a waveform plot: a title and the picture, with nothing to zoom or pan.
pub fn wave_panel<M: 'static>(wave: Option<Wave>) -> Element<'static, M> {
    container(
        column![
            text("WAVEFORMS").size(18),
            Canvas::new(WavePlot {
                wave,
                message: std::marker::PhantomData::<M>,
            })
            .width(Fill)
            .height(Fill),
        ]
        .spacing(8)
        .width(Fill)
        .height(Fill),
    )
    .padding(12)
    .width(Fill)
    .height(Fill)
    .into()
}

/// Room kept at the right of the panel's content for the scrollbar, which is drawn over the
/// content and would otherwise cover whatever is at the edge: numbers, clocks, text.
const SCROLLBAR_ROOM: f32 = 16.0;

pub fn side_panel<'a, M: 'a>(content: Column<'a, M>) -> Element<'a, M> {
    let content = container(content).width(Fill).padding(Padding {
        right: SCROLLBAR_ROOM,
        ..Padding::ZERO
    });
    container(scrollable(content).height(Fill))
        .width(Length::Fixed(380.0))
        .height(Fill)
        .padding(12)
        .into()
}

pub fn page_shell<'a, M: Clone + 'a>(
    title: &'a str,
    subtitle: &'a str,
    back: M,
    plot: Element<'a, M>,
    side: Element<'a, M>,
) -> Element<'a, M> {
    let back_button = button(text("←").size(22))
        .padding(6)
        .style(button::text)
        .on_press(back);

    let header = row![
        back_button,
        text(title).size(21),
        Space::new().width(Fill),
        text(subtitle).size(13),
    ]
    .spacing(12)
    .align_y(iced::Alignment::Center);

    let body = row![plot, side].spacing(12).width(Fill).height(Fill);

    container(column![header, body].spacing(12).width(Fill).height(Fill))
        .padding(18)
        .width(Fill)
        .height(Fill)
        .into()
}

pub fn inline_field<'a, M: Clone + 'a>(
    label: &'a str,
    value: &'a str,
    on_change: impl Fn(String) -> M + 'a,
) -> Element<'a, M> {
    row![
        container(text(label).size(12)).width(Length::Fixed(LABEL_WIDTH)),
        text_input("", value)
            .on_input(on_change)
            .padding(6)
            .size(13)
            .width(Fill),
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center)
    .into()
}

pub fn voltage_row<'a, M: Clone + 'a>(
    value: &'a str,
    kind: VoltageKind,
    on_change: impl Fn(String) -> M + 'a,
    on_kind: impl Fn(VoltageKind) -> M + 'a,
) -> Element<'a, M> {
    row![
        container(text("Voltage (V)").size(12)).width(Length::Fixed(LABEL_WIDTH)),
        text_input("", value)
            .on_input(on_change)
            .padding(6)
            .size(13)
            .width(Fill),
        pick_list(VoltageKind::ALL, Some(kind), on_kind)
            .text_size(13)
            .padding(6)
            .width(Length::Fixed(124.0)),
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center)
    .into()
}

/// The diode type as a dropdown: picking a type fills the field with its drop.
pub fn diode_row<'a, M: Clone + 'a>(
    kind: DiodeKind,
    on_kind: impl Fn(DiodeKind) -> M + 'a,
) -> Element<'a, M> {
    row![
        container(text("Diode").size(12)).width(Length::Fixed(LABEL_WIDTH)),
        pick_list(DiodeKind::ALL, Some(kind), on_kind)
            .text_size(13)
            .padding(6)
            .width(Fill),
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center)
    .into()
}

/// Vout in the chosen unit, then all four representations.
pub fn push_vout_lines<'a, M: 'a>(
    content: Column<'a, M>,
    vout_rms: f64,
    kind: VoltageKind,
) -> Column<'a, M> {
    content
        .push(
            text(format!(
                "Vout: {} {}",
                si(kind.rms_into(vout_rms), "V"),
                kind.short()
            ))
            .size(12),
        )
        .push(
            text(format!(
                "RMS {} · Peak {}",
                si(VoltageKind::Rms.rms_into(vout_rms), "V"),
                si(VoltageKind::Peak.rms_into(vout_rms), "V")
            ))
            .size(11),
        )
        .push(
            text(format!(
                "Pk-Pk {} · Avg {}",
                si(VoltageKind::PeakToPeak.rms_into(vout_rms), "V"),
                si(VoltageKind::Average.rms_into(vout_rms), "V")
            ))
            .size(11),
        )
}

/// How many rendered schematic handles the cache keeps. Typing produces a new value per
/// edit and the quiz results browse one question at a time, so a few entries cover both
/// without growing without bound.
const SCHEMATIC_CACHE_ENTRIES: usize = 8;

/// One cached render: the theme and values it was made from, and the handle.
type CachedSchematic = (Theme, Vec<(String, String)>, svg::Handle);

/// Caches rendered schematic SVG handles, so an unchanged page does not rebuild the
/// scene and re-serialize the drawing on every frame.
///
/// A handle's id is a hash of its bytes, so while the theme and values are unchanged
/// iced's own cache skips re-rasterizing the picture as well.
#[derive(Default)]
pub struct SchematicCache {
    entries: RefCell<Vec<CachedSchematic>>,
}

impl SchematicCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// The handle of `schematic` filled with `values` under `theme`, reusing the previous
    /// render while the theme and values are unchanged.
    pub fn handle(
        &self,
        schematic: &Schematic,
        theme: &Theme,
        values: &[(&str, &str)],
    ) -> svg::Handle {
        let mut entries = self.entries.borrow_mut();
        if let Some((_, _, handle)) = entries
            .iter()
            .find(|(t, v, _)| t == theme && same_values(v, values))
        {
            return handle.clone();
        }
        let handle = svg::Handle::from_memory(schematic.render(theme, values).into_bytes());
        entries.insert(0, (theme.clone(), owned_values(values), handle.clone()));
        entries.truncate(SCHEMATIC_CACHE_ENTRIES);
        handle
    }
}

/// Whether a stored value list is exactly the given one.
fn same_values(stored: &[(String, String)], values: &[(&str, &str)]) -> bool {
    stored.len() == values.len()
        && stored
            .iter()
            .zip(values)
            .all(|((sk, sv), (k, v))| sk.as_str() == *k && sv.as_str() == *v)
}

fn owned_values(values: &[(&str, &str)]) -> Vec<(String, String)> {
    values
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// The schematic panel, with the rendered handle cached so an unchanged page does no
/// drawing work per frame. Shows the error text when the drawing cannot be loaded.
pub fn schematic_view<'a, M: 'a>(
    cache: &SchematicCache,
    s: &'a Result<Schematic, String>,
    theme: &Theme,
    values: &[(&str, &str)],
) -> Element<'a, M> {
    match s {
        Err(e) => schematic_error(e),
        Ok(s) => schematic_handle(cache.handle(s, theme, values)),
    }
}

/// The panel shown when a drawing cannot be loaded.
pub fn schematic_error<'a, M: 'a>(e: &'a str) -> Element<'a, M> {
    container(text(e).size(12).color(ERROR_RED))
        .padding(12)
        .into()
}

/// The schematic panel from an already-rendered SVG handle.
pub fn schematic_handle<'a, M: 'a>(handle: svg::Handle) -> Element<'a, M> {
    container(svg(handle).width(Fill))
        .padding(12)
        .width(Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loading() -> Schematic {
        Schematic::load("rc_lowpass.qsch").unwrap()
    }

    #[test]
    fn the_handle_is_reused_while_the_theme_and_values_are_unchanged() {
        let cache = SchematicCache::new();
        let schematic = loading();
        let values = [("r", "1k")];
        let first = cache.handle(&schematic, &Theme::Dark, &values);
        let second = cache.handle(&schematic, &Theme::Dark, &values);
        assert!(
            std::ptr::eq(first.data(), second.data()),
            "the cached handle is reused instead of re-rendered"
        );
    }

    #[test]
    fn changed_values_or_theme_render_a_fresh_handle() {
        let cache = SchematicCache::new();
        let schematic = loading();
        let first = cache.handle(&schematic, &Theme::Dark, &[("r", "1k")]);
        let new_values = cache.handle(&schematic, &Theme::Dark, &[("r", "2k")]);
        assert!(!std::ptr::eq(first.data(), new_values.data()));
        let new_theme = cache.handle(&schematic, &Theme::Light, &[("r", "2k")]);
        assert!(!std::ptr::eq(new_values.data(), new_theme.data()));
    }

    #[test]
    fn the_cache_keeps_a_bounded_number_of_entries() {
        let cache = SchematicCache::new();
        let schematic = loading();
        for i in 1..20 {
            let value = format!("{i}k");
            let _ = cache.handle(&schematic, &Theme::Dark, &[("r", value.as_str())]);
        }
        assert!(cache.entries.borrow().len() <= SCHEMATIC_CACHE_ENTRIES);
    }
}
