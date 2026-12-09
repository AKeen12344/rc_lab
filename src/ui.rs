//! Widgets and layout pieces shared by every page. Nothing in here knows about a particular
//! circuit; the calculator pages are assembled from these.
use crate::model::units::VoltageKind;
use crate::plot::{BodePlot, Model, PlotEvent, PlotView};
use crate::schematic::Schematic;
use crate::Message;
use iced::{
    widget::{
        button, canvas::Canvas, center, column, container, mouse_area, opaque, pick_list, row,
        scrollable, stack, svg, text, text_input, Column, Space,
    },
    Background, Color, Element, Fill, Length, Theme,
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
pub fn modal<'a>(
    base: Element<'a, Message>,
    content: Element<'a, Message>,
    on_blur: Message,
) -> Element<'a, Message> {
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

pub fn plot_canvas(
    model: Option<Model>,
    marker_hz: Option<f64>,
    ui: PlotView,
    step: u8,
    on_event: fn(PlotEvent) -> Message,
) -> Element<'static, Message> {
    Canvas::new(BodePlot {
        model,
        marker_hz,
        view: ui.view,
        hover: ui.hover,
        points: points_for(step),
        on_event,
    })
    .width(Fill)
    .height(Fill)
    .into()
}

pub fn plot_panel(
    canvas: Element<'static, Message>,
    ui: PlotView,
    step: u8,
    reset: Message,
) -> Element<'static, Message> {
    let status = if step < MAX_STEP {
        format!("Refining… {} points", points_for(step))
    } else {
        "Scroll to zoom · drag to pan · double-click to reset".to_string()
    };

    container(
        column![
            row![
                text("BODE RESPONSE").size(18),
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

pub fn side_panel<'a>(content: Column<'a, Message>) -> Element<'a, Message> {
    container(scrollable(content).height(Fill))
        .width(Length::Fixed(380.0))
        .height(Fill)
        .padding(12)
        .into()
}

pub fn page_shell<'a>(
    title: &'a str,
    subtitle: &'a str,
    back: Message,
    plot: Element<'a, Message>,
    side: Element<'a, Message>,
) -> Element<'a, Message> {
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

pub fn inline_field<'a>(
    label: &'a str,
    value: &'a str,
    on_change: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message> {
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

pub fn voltage_row<'a>(
    value: &'a str,
    kind: VoltageKind,
    on_change: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message> {
    row![
        container(text("Voltage (V)").size(12)).width(Length::Fixed(LABEL_WIDTH)),
        text_input("", value)
            .on_input(on_change)
            .padding(6)
            .size(13)
            .width(Fill),
        pick_list(VoltageKind::ALL, Some(kind), Message::VoltageKind)
            .text_size(13)
            .padding(6)
            .width(Length::Fixed(124.0)),
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center)
    .into()
}

/// Vout in the chosen unit, then all four representations.
pub fn push_vout_lines<'a>(
    content: Column<'a, Message>,
    vout_rms: f64,
    kind: VoltageKind,
) -> Column<'a, Message> {
    content
        .push(
            text(format!(
                "Vout: {:.4} V {}",
                kind.rms_into(vout_rms),
                kind.short()
            ))
            .size(12),
        )
        .push(
            text(format!(
                "RMS {:.4} · Peak {:.4}",
                VoltageKind::Rms.rms_into(vout_rms),
                VoltageKind::Peak.rms_into(vout_rms)
            ))
            .size(11),
        )
        .push(
            text(format!(
                "Pk-Pk {:.4} · Avg {:.4}",
                VoltageKind::PeakToPeak.rms_into(vout_rms),
                VoltageKind::Average.rms_into(vout_rms)
            ))
            .size(11),
        )
}

pub fn schematic_view<'a>(
    s: &'a Result<Schematic, String>,
    theme: &Theme,
    values: &[(&str, &str)],
) -> Element<'a, Message> {
    match s {
        Err(e) => container(text(e.as_str()).size(12).color(ERROR_RED))
            .padding(12)
            .into(),
        Ok(s) => {
            let doc = s.render(theme, values);
            container(svg(svg::Handle::from_memory(doc.into_bytes())).width(Fill))
                .padding(12)
                .width(Fill)
                .into()
        }
    }
}
