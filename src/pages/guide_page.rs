//! The input guide: a window drawn over a calculator page (see `ui::modal`).
use crate::ui::LABEL_WIDTH;
use iced::{
    widget::{button, column, container, row, text, Space},
    Element, Fill, Length,
};

const PREFIXES: [(&str, &str, &str); 8] = [
    ("p", "pico", "1e-12"),
    ("n", "nano", "1e-9"),
    ("u or µ", "micro", "1e-6"),
    ("m", "milli", "1e-3"),
    ("k", "kilo", "1e3"),
    ("M or meg", "mega", "1e6"),
    ("G", "giga", "1e9"),
    ("T", "tera", "1e12"),
];

const EXAMPLES: [(&str, &str); 6] = [
    ("4.7k", "4.7 kΩ, which is 4700 Ω"),
    ("100n", "100 nF, in a capacitance box"),
    ("2.2u  or  2.2µ", "2.2 µF"),
    ("10m", "10 mH in an inductance box, 10 mV in a voltage box"),
    ("1meg", "1 MΩ"),
    ("1e-7", "scientific notation works too"),
];

fn table_row<'a, M: 'a>(a: &'a str, b: &'a str, c: Option<&'a str>) -> Element<'a, M> {
    let mut r = row![
        container(text(a).size(14)).width(Length::Fixed(LABEL_WIDTH)),
        text(b).size(14).width(if c.is_some() {
            Length::Fixed(80.0)
        } else {
            Fill
        }),
    ]
    .spacing(8);
    if let Some(c) = c {
        r = r.push(text(c).size(14));
    }
    r.into()
}

/// The guide as a window; `on_close` is what its Close button sends.
pub fn window<'a, M: Clone + 'a>(on_close: M) -> Element<'a, M> {
    let mut prefixes = column![text("SI PREFIXES").size(15)].spacing(4);
    for (symbol, name, multiplier) in PREFIXES {
        prefixes = prefixes.push(table_row(symbol, name, Some(multiplier)));
    }

    let mut examples = column![text("EXAMPLES").size(15)].spacing(4);
    for (typed, meaning) in EXAMPLES {
        examples = examples.push(table_row(typed, meaning, None));
    }

    let card = column![
        row![
            text("INPUT GUIDE").size(22),
            Space::new().width(Fill),
            button("Close").on_press(on_close),
        ]
        .align_y(iced::Alignment::Center),
        text("A plain number is read in the unit shown next to the box, so 100 in a box marked (F) is 100 farads.")
            .size(14),
        text("Add an SI prefix and the value is read directly in base units, whatever unit the box shows.")
            .size(14),
        prefixes,
        text("m is milli and M is mega. Units may follow the number (4.7kΩ, 100nF, 1.2kHz) but are never required.")
            .size(13)
            .style(text::secondary),
        examples,
    ]
    .spacing(14);

    container(card)
        .padding(22)
        .width(Length::Fixed(520.0))
        .style(container::rounded_box)
        .into()
}
