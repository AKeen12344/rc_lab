//! Resistor colour code calculator: pick the four bands to read the value, or type a value to
//! see the bands. Also home to the resistor drawing the practice page reuses.
use crate::model::colorcode::{encode, BandColor, Bands};
use crate::model::units::parse_si;
use crate::practice::si;
use crate::ui::{inline_field, page_shell, side_panel, LABEL_WIDTH};
use crate::Message;
use iced::{
    widget::{button, column, container, pick_list, row, text, Space},
    Alignment, Background, Border, Color, Element, Fill, Length, Theme,
};

#[derive(Debug, Clone)]
pub enum Msg {
    /// Band `n` (0 to 3) set to a colour.
    Pick(usize, BandColor),
    /// New text in the resistance box.
    Text(String),
}

pub struct State {
    bands: [Option<BandColor>; 4],
    text: String,
    /// Something to tell the user about the typed value (rounded, out of range, ...).
    note: Option<String>,
}

impl State {
    pub fn new() -> Self {
        // 4.7 kΩ ±5%: yellow, violet, red, gold.
        let mut state = Self {
            bands: [
                Some(BandColor::Yellow),
                Some(BandColor::Violet),
                Some(BandColor::Red),
                Some(BandColor::Gold),
            ],
            text: String::new(),
            note: None,
        };
        state.text = state.value_text();
        state
    }

    fn complete(&self) -> Option<Bands> {
        let [a, b, c, d] = self.bands;
        Bands::new(a?, b?, c?, d?)
    }

    /// The bands' value the way you would type it: `4.7k`.
    fn value_text(&self) -> String {
        self.complete()
            .map(|b| si(b.resistance_ohm(), "").replace(' ', ""))
            .unwrap_or_default()
    }

    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Pick(i, color) => {
                self.bands[i] = Some(color);
                self.note = None;
                if self.complete().is_some() {
                    self.text = self.value_text();
                }
            }
            Msg::Text(typed) => {
                self.text = typed;
                self.note = None;
                let typed = self.text.trim();
                if typed.is_empty() {
                    return;
                }
                let Some(value) = parse_si(typed).map(|p| p.value) else {
                    self.note = Some("Not a number. Prefixes work: 4.7k, 330, 10M.".into());
                    return;
                };
                let tolerance = self.bands[3].unwrap_or(BandColor::Gold);
                match encode(value, tolerance) {
                    None => {
                        self.note = Some("A four-band resistor covers 0.1 Ω to 99 GΩ.".into());
                    }
                    Some(e) => {
                        let [a, b, c, _] = e.bands.as_array();
                        self.bands = [Some(a), Some(b), Some(c), Some(tolerance)];
                        if !e.exact {
                            self.note = Some(format!(
                                "Four bands only hold two digits. Nearest value: {}.",
                                si(e.bands.resistance_ohm(), "Ω")
                            ));
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The resistor drawing
// ---------------------------------------------------------------------------

pub fn iced_color(c: BandColor) -> Color {
    let (r, g, b) = c.rgb();
    Color::from_rgb(r, g, b)
}

fn block<'a>(color: Color, width: Length, height: Length, outline: bool) -> Element<'a, Message> {
    container(Space::new())
        .width(width)
        .height(height)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(color)),
            border: Border {
                color: Color::from_rgba(0.0, 0.0, 0.0, if outline { 0.45 } else { 0.0 }),
                width: if outline { 1.0 } else { 0.0 },
                radius: 2.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// A resistor with four bands. A band that is `None` is drawn faint, so a half-built resistor
/// still reads as a resistor.
pub fn resistor<'a>(bands: [Option<BandColor>; 4]) -> Element<'a, Message> {
    let band = |c: Option<BandColor>| match c {
        Some(c) => block(iced_color(c), Length::Fixed(18.0), Fill, true),
        None => block(
            Color::from_rgba(0.5, 0.5, 0.5, 0.25),
            Length::Fixed(18.0),
            Fill,
            false,
        ),
    };
    let gap = |w: f32| Space::new().width(Length::Fixed(w));

    let body = container(
        row![
            gap(26.0),
            band(bands[0]),
            gap(16.0),
            band(bands[1]),
            gap(16.0),
            band(bands[2]),
            gap(34.0),
            band(bands[3]),
            gap(26.0)
        ]
        .height(Fill),
    )
    .height(Length::Fixed(100.0))
    .style(|_: &Theme| container::Style {
        background: Some(Background::Color(Color::from_rgb(0.87, 0.78, 0.60))),
        border: Border {
            color: Color::from_rgb(0.55, 0.45, 0.28),
            width: 2.0,
            radius: 30.0.into(),
        },
        ..container::Style::default()
    });

    let lead = || {
        block(
            Color::from_rgb(0.62, 0.62, 0.66),
            Length::Fixed(70.0),
            Length::Fixed(6.0),
            false,
        )
    };
    container(row![lead(), body, lead()].align_y(Alignment::Center))
        .center_x(Fill)
        .into()
}

// ---------------------------------------------------------------------------
// View
// ---------------------------------------------------------------------------

/// "×1k", "×0.1": what a multiplier colour does.
fn multiplier_text(c: BandColor) -> String {
    match c.multiplier_exponent() {
        -1 => "×0.1".into(),
        -2 => "×0.01".into(),
        e => format!("×{}", si(10f64.powi(e), "").replace(' ', "")),
    }
}

fn legend<'a>() -> Element<'a, Message> {
    let cell = |s: String, width: f32| container(text(s).size(13)).width(Length::Fixed(width));
    let mut table = column![row![
        cell(String::new(), 30.0),
        cell("Color".into(), 80.0),
        cell("Digit".into(), 60.0),
        cell("Multiplier".into(), 90.0),
        cell("Tolerance".into(), 80.0),
    ]
    .spacing(6)]
    .spacing(4);
    for c in BandColor::ALL {
        table = table.push(
            row![
                container(block(
                    iced_color(c),
                    Length::Fixed(22.0),
                    Length::Fixed(16.0),
                    true
                ))
                .width(Length::Fixed(30.0)),
                cell(c.name().into(), 80.0),
                cell(c.digit().map_or("–".into(), |d| d.to_string()), 60.0),
                cell(multiplier_text(c), 90.0),
                cell(
                    c.tolerance_percent()
                        .map_or("–".into(), |p| format!("±{p}%")),
                    80.0
                ),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }
    table.into()
}

fn band_row<'a>(
    label: &'static str,
    options: &'static [BandColor],
    state: &State,
    i: usize,
) -> Element<'a, Message> {
    row![
        container(text(label).size(12)).width(Length::Fixed(LABEL_WIDTH)),
        pick_list(options, state.bands[i], move |c| Message::ColorCalc(
            Msg::Pick(i, c)
        ))
        .placeholder("Choose…")
        .text_size(13)
        .padding(6)
        .width(Fill),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

pub fn view<'a>(state: &'a State) -> Element<'a, Message> {
    let main = container(
        column![
            resistor(state.bands),
            text("Read left to right, with the tolerance band (gold or silver) on the right.")
                .size(12)
                .style(text::secondary),
            legend(),
        ]
        .spacing(24)
        .align_x(Alignment::Center),
    )
    .padding(12)
    .center_x(Fill)
    .width(Fill)
    .height(Fill);

    let mut side = column![
        text("BANDS").size(17),
        band_row("Band 1 (digit)", BandColor::FIRST_DIGITS, state, 0),
        band_row("Band 2 (digit)", BandColor::DIGITS, state, 1),
        band_row("Band 3 (multiplier)", BandColor::MULTIPLIERS, state, 2),
        band_row("Band 4 (tolerance)", BandColor::TOLERANCES, state, 3),
        text("VALUE").size(17),
        inline_field("Resistance (Ω)", &state.text, |t| Message::ColorCalc(
            Msg::Text(t)
        )),
        text("Prefixes work: 4.7k, 330, 10M. Typing a value sets bands 1 to 3.")
            .size(12)
            .style(text::secondary),
    ]
    .spacing(8)
    .width(Fill);

    if let Some(note) = &state.note {
        side = side.push(
            text(note)
                .size(12)
                .color(iced::Color::from_rgb(1.0, 0.70, 0.25)),
        );
    }

    if let Some(b) = state.complete() {
        side = side
            .push(text("RESULT").size(17))
            .push(text(format!("Resistance: {}", si(b.resistance_ohm(), "Ω"))).size(13))
            .push(text(format!("Tolerance: ±{}%", b.tolerance_percent())).size(13))
            .push(
                text(format!(
                    "Range: {} to {}",
                    si(b.min_ohm(), "Ω"),
                    si(b.max_ohm(), "Ω")
                ))
                .size(13),
            );
    }

    side = side.push(
        button("Back")
            .style(button::secondary)
            .on_press(Message::BackToMenu),
    );

    page_shell(
        "RC FILTER LAB / CALCULATE / COLOR CODE",
        "4-band resistors",
        Message::BackToMenu,
        main.into(),
        side_panel(side),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_starts_on_a_valid_resistor() {
        let s = State::new();
        let b = s.complete().unwrap();
        assert_eq!(b.resistance_ohm(), 4700.0);
        assert_eq!(s.text, "4.7k");
        assert!(s.note.is_none());
    }

    #[test]
    fn picking_bands_updates_the_value_text() {
        let mut s = State::new();
        s.update(Msg::Pick(2, BandColor::Orange));
        assert_eq!(s.complete().unwrap().resistance_ohm(), 47_000.0);
        assert_eq!(s.text, "47k");
        s.update(Msg::Pick(0, BandColor::Red));
        s.update(Msg::Pick(1, BandColor::Red));
        s.update(Msg::Pick(2, BandColor::Silver));
        assert_eq!(s.text, "220m");
        // The text that was written parses back to the same bands.
        let before = s.bands;
        let t = s.text.clone();
        s.update(Msg::Text(t));
        assert_eq!(s.bands, before);
    }

    #[test]
    fn typing_a_value_sets_the_bands_and_keeps_the_tolerance() {
        let mut s = State::new();
        s.update(Msg::Pick(3, BandColor::Brown));
        s.update(Msg::Text("330".into()));
        let b = s.complete().unwrap();
        assert_eq!(
            b.as_array(),
            [
                BandColor::Orange,
                BandColor::Orange,
                BandColor::Brown,
                BandColor::Brown
            ]
        );
        assert!(s.note.is_none());
        s.update(Msg::Text("1M".into()));
        assert_eq!(s.complete().unwrap().resistance_ohm(), 1.0e6);
        s.update(Msg::Text("2.2kΩ".into()));
        assert_eq!(s.complete().unwrap().resistance_ohm(), 2200.0);
    }

    #[test]
    fn values_that_do_not_fit_two_digits_say_so() {
        let mut s = State::new();
        s.update(Msg::Text("4750".into()));
        assert!(s.note.as_deref().unwrap().contains("Nearest value"));
        assert!(s.complete().is_some());
    }

    #[test]
    fn junk_and_out_of_range_leave_the_bands_alone() {
        let mut s = State::new();
        let before = s.bands;
        s.update(Msg::Text("abc".into()));
        assert!(s.note.is_some());
        assert_eq!(s.bands, before);
        s.update(Msg::Text("0".into()));
        assert!(s.note.is_some());
        s.update(Msg::Text("1e12".into()));
        assert!(s.note.is_some());
        assert_eq!(s.bands, before);
        s.update(Msg::Text(String::new()));
        assert!(s.note.is_none());
    }

    #[test]
    fn multiplier_text_reads_naturally() {
        assert_eq!(multiplier_text(BandColor::Black), "×1");
        assert_eq!(multiplier_text(BandColor::Brown), "×10");
        assert_eq!(multiplier_text(BandColor::Orange), "×1k");
        assert_eq!(multiplier_text(BandColor::Green), "×100k");
        assert_eq!(multiplier_text(BandColor::Blue), "×1M");
        assert_eq!(multiplier_text(BandColor::White), "×1G");
        assert_eq!(multiplier_text(BandColor::Gold), "×0.1");
        assert_eq!(multiplier_text(BandColor::Silver), "×0.01");
    }
}
