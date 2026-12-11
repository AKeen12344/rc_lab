//! Landing page, calculator menu, placeholder screens and the QSPICE status button.
use crate::registry::{CalcId, WorksheetId};
use crate::{App, Message, Page};
use iced::{
    widget::{
        button, column, container, pick_list, row, scrollable, stack, text, tooltip, Column, Row,
        Space,
    },
    Alignment, Element, Fill, Length, Theme,
};

fn landing_content(theme: &Theme) -> Element<'static, Message> {
    let content = column![
        text("RC FILTER LAB").size(18),
        text("Explore circuits. Understand frequency response.").size(34),
        text("A focused workspace for first-order RC filter analysis.").size(16),
        Space::new().height(24),
        button(text("PRACTICE").size(18))
            .width(260)
            .padding(18)
            .on_press(Message::Navigate(Page::PracticeMenu)),
        button(text("QUIZ").size(18))
            .width(260)
            .padding(18)
            .on_press(Message::Navigate(Page::Quiz)),
        button(text("CALCULATE").size(18))
            .width(260)
            .padding(18)
            .on_press(Message::Navigate(Page::CalculateMenu)),
        pick_list(Theme::ALL, Some(theme.clone()), Message::Theme).width(260),
    ]
    .spacing(18)
    .align_x(Alignment::Center);

    container(content)
        .width(Fill)
        .height(Fill)
        .center_x(Fill)
        .center_y(Fill)
        .into()
}

/// The landing content with the QSPICE icon layered in the top-right corner.
pub fn landing_page(app: &App) -> Element<'_, Message> {
    let corner = container(qspice_button(app.qspice.as_deref()))
        .align_right(Fill)
        .align_top(Fill)
        .padding(16);

    stack![landing_content(&app.theme), corner].into()
}

/// A "coming soon" screen. `back` is where the button leads.
pub fn placeholder_page<'a>(
    title: &'a str,
    description: &'a str,
    back_label: &'a str,
    back: Message,
) -> Element<'a, Message> {
    container(
        column![
            text(title).size(32),
            text(description),
            button(back_label).on_press(back)
        ]
        .spacing(20)
        .align_x(Alignment::Center),
    )
    .width(Fill)
    .height(Fill)
    .center_x(Fill)
    .center_y(Fill)
    .into()
}

// ----- Calculate and Practice menus: the same grid of fixed-size squares -----

const TILE: f32 = 180.0;
// Three across: four rows of tiles fit the 600 px minimum window height, and anything
// past that scrolls (the registry keeps growing).
const MENU_COLUMNS: usize = 3;

type MenuItem = (&'static str, &'static str, Page);

/// One tile per calculator in the registry, then the colour code.
fn calculate_items() -> Vec<MenuItem> {
    let mut items: Vec<MenuItem> = CalcId::ALL
        .iter()
        .map(|&id| (id.label(), id.blurb(), Page::Calculate(id)))
        .collect();
    items.push(("Bands", "Resistor color code", Page::CalculateColor));
    items
}

/// One tile per worksheet in the registry, then the colour code and problem sets.
fn practice_items() -> Vec<MenuItem> {
    let mut items: Vec<MenuItem> = WorksheetId::ALL
        .iter()
        .map(|&id| (id.label(), id.blurb(), Page::Practice(id)))
        .collect();
    items.push(("Bands", "Resistor color code", Page::PracticeColor));
    items.push(("Sets", "Open, make and save batches", Page::PracticeSet));
    items
}

fn menu_tile(
    title: &'static str,
    subtitle: &'static str,
    target: Page,
) -> Element<'static, Message> {
    let label = column![text(title).size(34), text(subtitle).size(13)]
        .spacing(8)
        .align_x(Alignment::Center)
        .width(Fill);

    button(container(label).center_x(Fill).center_y(Fill))
        .width(Length::Fixed(TILE))
        .height(Length::Fixed(TILE))
        .padding(12)
        .on_press(Message::Navigate(target))
        .into()
}

fn menu_page(
    breadcrumb: &'static str,
    heading: &'static str,
    items: &[MenuItem],
) -> Element<'static, Message> {
    let mut grid: Column<'static, Message> = column![].spacing(18).align_x(Alignment::Center);
    for chunk in items.chunks(MENU_COLUMNS) {
        let mut tiles: Row<'static, Message> = row![].spacing(18);
        for &(title, subtitle, target) in chunk {
            tiles = tiles.push(menu_tile(title, subtitle, target));
        }
        grid = grid.push(tiles);
    }

    // The same header arrow every other page uses; the tile grid scrolls, so every tile
    // stays reachable no matter how many rows the menu grows to.
    let back_button = button(text("←").size(22))
        .padding(6)
        .style(button::text)
        .on_press(Message::Back);
    let header = row![
        back_button,
        text(breadcrumb).size(18),
        Space::new().width(Fill)
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    let content = column![
        header,
        text(heading).size(30),
        scrollable(container(grid).width(Fill).center_x(Fill)).height(Fill),
    ]
    .spacing(14)
    .width(Fill);

    container(content)
        .width(Fill)
        .height(Fill)
        .padding(18)
        .into()
}

pub fn calculate_menu_page() -> Element<'static, Message> {
    menu_page(
        "RC FILTER LAB / CALCULATE",
        "Choose a calculator",
        &calculate_items(),
    )
}

pub fn practice_menu_page() -> Element<'static, Message> {
    menu_page(
        "RC FILTER LAB / PRACTICE",
        "Choose a practice set",
        &practice_items(),
    )
}

fn qspice_button(found: Option<&std::path::Path>) -> Element<'_, Message> {
    let green = iced::Color::from_rgb(0.30, 0.80, 0.40);
    let amber = iced::Color::from_rgb(1.0, 0.70, 0.25);
    let (dot, tip) = match found {
        Some(p) => (green, format!("QSPICE found: {}", p.display())),
        None => (
            amber,
            "QSPICE not found. Click to open the download page.".to_string(),
        ),
    };

    let icon = button(
        row![text("Q").size(16), text("●").size(10).color(dot)]
            .spacing(6)
            .align_y(Alignment::Center),
    )
    .padding([4, 10])
    .style(button::secondary)
    .on_press_maybe(found.is_none().then_some(Message::QspiceClicked));

    tooltip(icon, text(tip).size(12), tooltip::Position::Bottom)
        .gap(6)
        .style(container::rounded_box)
        .into()
}
