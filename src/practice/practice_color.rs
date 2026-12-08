//! Resistor colour-code practice: read one resistor's bands, then choose the bands for a value.
//!
//! The same flow as the other practice pages: questions open one at a time, and answering one
//! (Enter on a number, or picking a colour) grades it and opens the next. Check grades every
//! open question. What to ask lives in `practice/color.rs`.
use super::colorcode::resistor;
use super::worksheet::{unit_width, verdict_style, AMBER, FAIL, GREEN, PASS};
use crate::colorcode::{BandColor, Bands};
use crate::practice::color::{describe, generate, read_questions, Problem};
use crate::practice::{Question, Rng, Verdict};
use crate::ui::{page_shell, side_panel, ERROR_RED, LABEL_WIDTH};
use crate::{Message, Page};
use iced::{
    widget::{button, column, container, pick_list, row, text, text_input, Space},
    Alignment, Element, Fill, Length,
};

/// Boxes 0 to 3 are typed answers about the resistor shown; boxes 4 to 7 are the four bands to
/// choose for the value shown.
const READ: usize = 4;
const COUNT: usize = 8;

const BAND_LABELS: [&str; 4] = ["Band 1", "Band 2", "Band 3 (×)", "Band 4 (tol.)"];

#[derive(Debug, Clone)]
pub enum Msg {
    Answer(usize, String),
    /// Enter pressed in a number box.
    Submit(usize),
    /// A colour chosen for band `n` (0 to 3) of the resistor to build. Picking grades it.
    Pick(usize, BandColor),
    /// Grade every open question. Allowed at any time.
    Check,
    NewProblem,
}

pub struct State {
    rng: Rng,
    problem: Problem,
    questions: [Question; READ],
    answers: [String; READ],
    picks: [Option<BandColor>; 4],
    verdicts: [Verdict; COUNT],
    /// How many of the eight boxes are open, counting from the first. Only ever grows.
    unlocked: usize,
}

impl State {
    pub fn new() -> Self {
        Self::with(Rng::from_clock())
    }

    fn with(mut rng: Rng) -> Self {
        let problem = generate(&mut rng);
        Self {
            rng,
            questions: read_questions(problem.read),
            problem,
            answers: Default::default(),
            picks: [None; 4],
            verdicts: [Verdict::Blank; COUNT],
            unlocked: 1,
        }
    }

    fn is_open(&self, i: usize) -> bool {
        i < self.unlocked
    }

    /// Grade one open box. An answer, right or wrong, opens the next box; a blank or
    /// non-numeric one does not.
    fn submit(&mut self, i: usize) {
        if !self.is_open(i) {
            return;
        }
        self.verdicts[i] = if i < READ {
            self.questions[i].grade(&self.answers[i])
        } else {
            match self.picks[i - READ] {
                None => Verdict::Blank,
                Some(c) if c == self.problem.choose.as_array()[i - READ] => Verdict::Correct,
                Some(_) => Verdict::Incorrect,
            }
        };
        let answered = matches!(self.verdicts[i], Verdict::Correct | Verdict::Incorrect);
        if answered && i + 1 == self.unlocked && self.unlocked < COUNT {
            self.unlocked += 1;
        }
    }

    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Answer(i, text) => {
                if i < READ && self.is_open(i) {
                    self.answers[i] = text;
                    self.verdicts[i] = Verdict::Blank;
                }
            }
            Msg::Submit(i) => {
                if i < READ {
                    self.submit(i);
                }
            }
            Msg::Pick(band, color) => {
                let i = READ + band;
                if self.is_open(i) {
                    self.picks[band] = Some(color);
                    self.submit(i);
                }
            }
            Msg::Check => {
                let mut i = 0;
                while i < self.unlocked {
                    self.submit(i);
                    i += 1;
                }
            }
            Msg::NewProblem => {
                let rng = std::mem::replace(&mut self.rng, Rng::from_clock());
                *self = Self::with(rng);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// View
// ---------------------------------------------------------------------------

fn mark(verdict: Verdict) -> (&'static str, iced::Color) {
    match verdict {
        Verdict::Blank => ("", GREEN),
        Verdict::Correct => (PASS, GREEN),
        Verdict::Incorrect => (FAIL, ERROR_RED),
        Verdict::Invalid => ("Not a number", AMBER),
    }
}

fn label<'a>(s: &'static str, open: bool) -> Element<'a, Message> {
    container(text(s).size(12).style(if open { text::base } else { text::secondary }))
        .width(Length::Fixed(LABEL_WIDTH - 12.0))
        .into()
}

fn number_row<'a>(state: &'a State, i: usize) -> Element<'a, Message> {
    let q = &state.questions[i];
    let open = state.is_open(i);
    let (symbol, color) = mark(state.verdicts[i]);
    row![
        label(q.label, open),
        text_input("", &state.answers[i])
            .on_input_maybe(open.then(|| move |v: String| Message::PracticeColor(Msg::Answer(i, v))))
            .on_submit_maybe(open.then(|| Message::PracticeColor(Msg::Submit(i))))
            .padding(6)
            .size(13)
            .width(Fill)
            .style(verdict_style(state.verdicts[i])),
        container(text(q.unit).size(12)).width(Length::Fixed(unit_width(q.unit))),
        container(text(symbol).size(12).color(color)).width(Length::Fixed(74.0)),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

/// A locked picker is plain text: a drop-down cannot be greyed out.
fn pick_row<'a>(state: &'a State, band: usize) -> Element<'a, Message> {
    let i = READ + band;
    let open = state.is_open(i);
    let (symbol, color) = mark(state.verdicts[i]);
    let options: &'static [BandColor] = match band {
        0 => BandColor::FIRST_DIGITS,
        1 => BandColor::DIGITS,
        2 => BandColor::MULTIPLIERS,
        _ => BandColor::TOLERANCES,
    };
    let control: Element<'a, Message> = if open {
        pick_list(options, state.picks[band], move |c| {
            Message::PracticeColor(Msg::Pick(band, c))
        })
        .placeholder("Choose…")
        .text_size(13)
        .padding(6)
        .width(Fill)
        .into()
    } else {
        container(text("locked").size(12).style(text::secondary))
            .padding(6)
            .width(Fill)
            .into()
    };
    row![
        label(BAND_LABELS[band], open),
        control,
        container(text(symbol).size(12).color(color)).width(Length::Fixed(74.0)),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

fn names(b: Bands) -> String {
    b.as_array().map(|c| c.name()).join(", ")
}

pub fn view<'a>(state: &'a State) -> Element<'a, Message> {
    let caption = |s: &'static str| text(s).size(14);
    let main = container(
        column![
            caption("Resistor A: the one to read"),
            resistor(state.problem.read.as_array().map(Some)),
            Space::new().height(30),
            caption("Resistor B: your bands"),
            resistor(state.picks),
        ]
        .spacing(14)
        .align_x(Alignment::Center),
    )
    .padding(12)
    .center_x(Fill)
    .center_y(Fill)
    .width(Fill)
    .height(Fill);

    let mut side = column![
        text("1 · READ THE BANDS").size(17),
        text(format!("GIVEN  Resistor A: {}", names(state.problem.read))).size(14),
        text("Tolerance is ± percent. Minimum and maximum are the limits it allows.")
            .size(12)
            .style(text::secondary),
    ]
    .spacing(8)
    .width(Fill);
    for i in 0..READ {
        side = side.push(number_row(state, i));
    }
    side = side
        .push(text("2 · CHOOSE THE BANDS").size(17))
        .push(text(format!("GIVEN  Resistor B: {}", describe(state.problem.choose))).size(14))
        .push(
            text("Pick the four bands, left to right. The drawing follows your choices.")
                .size(12)
                .style(text::secondary),
        );
    for band in 0..4 {
        side = side.push(pick_row(state, band));
    }

    side = side
        .push(
            row![
                button("Check answers").on_press(Message::PracticeColor(Msg::Check)),
                button("New problem")
                    .style(button::secondary)
                    .on_press(Message::PracticeColor(Msg::NewProblem)),
                button("Back")
                    .style(button::secondary)
                    .on_press(Message::Navigate(Page::PracticeMenu)),
            ]
            .spacing(8),
        )
        .push(
            text("Press Enter to check a number. The next question opens once you've answered.")
                .size(12)
                .style(text::secondary),
        );
    let graded: Vec<Verdict> = state
        .verdicts
        .iter()
        .copied()
        .filter(|v| *v != Verdict::Blank)
        .collect();
    if !graded.is_empty() {
        let right = graded.iter().filter(|v| **v == Verdict::Correct).count();
        side = side.push(text(format!("{right} of {} checked answers correct", graded.len())).size(13));
    }

    page_shell(
        "RC FILTER LAB / PRACTICE / COLOR CODE",
        "4-band resistors",
        Message::Navigate(Page::PracticeMenu),
        main.into(),
        side_panel(side),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> State {
        State::with(Rng::from_seed(9))
    }

    fn type_and_submit(s: &mut State, i: usize, text: &str) {
        s.update(Msg::Answer(i, text.into()));
        s.update(Msg::Submit(i));
    }

    fn exact(s: &State, i: usize) -> String {
        format!("{}", s.questions[i].answer)
    }

    #[test]
    fn only_the_first_box_starts_open() {
        let mut s = state();
        assert_eq!(s.unlocked, 1);
        s.update(Msg::Answer(1, "5".into()));
        assert!(s.answers[1].is_empty());
        // A locked band cannot be picked either.
        s.update(Msg::Pick(0, BandColor::Red));
        assert_eq!(s.picks[0], None);
        assert_eq!(s.unlocked, 1);
    }

    #[test]
    fn answering_grades_and_opens_the_next_box() {
        let mut s = state();
        let right = exact(&s, 0);
        type_and_submit(&mut s, 0, &right);
        assert_eq!(s.verdicts[0], Verdict::Correct);
        assert_eq!(s.unlocked, 2);
        type_and_submit(&mut s, 1, "999");
        assert_eq!(s.verdicts[1], Verdict::Incorrect);
        assert_eq!(s.unlocked, 3);
    }

    #[test]
    fn blank_or_junk_does_not_open_the_next_box() {
        let mut s = state();
        s.update(Msg::Submit(0));
        assert_eq!(s.unlocked, 1);
        type_and_submit(&mut s, 0, "abc");
        assert_eq!(s.verdicts[0], Verdict::Invalid);
        assert_eq!(s.unlocked, 1);
    }

    #[test]
    fn the_whole_worksheet_can_be_answered_correctly() {
        let mut s = state();
        for i in 0..READ {
            assert!(s.is_open(i));
            let right = exact(&s, i);
            type_and_submit(&mut s, i, &right);
            assert_eq!(s.verdicts[i], Verdict::Correct, "{i}");
        }
        let target = s.problem.choose.as_array();
        for band in 0..4 {
            assert!(s.is_open(READ + band));
            s.update(Msg::Pick(band, target[band]));
            assert_eq!(s.verdicts[READ + band], Verdict::Correct, "band {band}");
        }
        assert_eq!(s.unlocked, COUNT);
        assert_eq!(s.picks.map(|c| c.unwrap()), target);
    }

    #[test]
    fn a_wrong_colour_is_marked_wrong_and_can_be_repicked() {
        let mut s = state();
        for i in 0..READ {
            type_and_submit(&mut s, i, "1");
        }
        let right = s.problem.choose.as_array()[0];
        let wrong = *BandColor::FIRST_DIGITS.iter().find(|c| **c != right).unwrap();
        s.update(Msg::Pick(0, wrong));
        assert_eq!(s.verdicts[READ], Verdict::Incorrect);
        assert_eq!(s.unlocked, READ + 2);
        s.update(Msg::Pick(0, right));
        assert_eq!(s.verdicts[READ], Verdict::Correct);
        assert_eq!(s.unlocked, READ + 2); // re-picking never relocks or opens more
    }

    #[test]
    fn check_grades_open_boxes_and_opens_exactly_one_more() {
        let mut s = state();
        let right = exact(&s, 0);
        s.update(Msg::Answer(0, right));
        s.update(Msg::Check);
        assert_eq!(s.verdicts[0], Verdict::Correct);
        assert_eq!(s.unlocked, 2);
        s.update(Msg::Check);
        assert_eq!(s.unlocked, 2);
    }

    #[test]
    fn editing_clears_the_mark_but_keeps_later_boxes_open() {
        let mut s = state();
        type_and_submit(&mut s, 0, "1");
        s.update(Msg::Answer(0, "2".into()));
        assert_eq!(s.verdicts[0], Verdict::Blank);
        assert_eq!(s.unlocked, 2);
    }

    #[test]
    fn new_problem_clears_everything_and_changes_the_resistors() {
        let mut s = state();
        let before = (s.problem.read, s.problem.choose);
        type_and_submit(&mut s, 0, "1");
        s.update(Msg::NewProblem);
        assert!(s.answers.iter().all(String::is_empty));
        assert!(s.picks.iter().all(Option::is_none));
        assert!(s.verdicts.iter().all(|v| *v == Verdict::Blank));
        assert_eq!(s.unlocked, 1);
        assert_ne!(before, (s.problem.read, s.problem.choose));
    }

    #[test]
    fn the_given_text_names_the_colours() {
        let b = Bands::new(BandColor::Yellow, BandColor::Violet, BandColor::Red, BandColor::Gold)
            .unwrap();
        assert_eq!(names(b), "Yellow, Violet, Red, Gold");
    }
}
