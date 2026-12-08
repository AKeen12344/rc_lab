//! RC practice page: a random circuit and a queue of questions about it.
//!
//! Questions open one at a time. Submitting an answer (Enter, or the Check button) grades it
//! on the spot and unlocks the next question. The last section is a grid: capacitor reactance,
//! gain and phase at 1, 2 and 3 octaves (or decades) either side of the cutoff. The grid never
//! shows its frequencies, which would hand over the cutoff. Problem generation and grading
//! live in `practice.rs`.
use super::calc::Circuit;
use super::rc::RcPage;
use crate::calculator::RcOutput;
use crate::practice::{grid_label, si, Field, Metric, Problem, Rng, Verdict, COUNT, GRID_ROWS};
use crate::schematic::Schematic;
use crate::ui::{page_shell, schematic_view, side_panel, ERROR_RED, LABEL_WIDTH};
use crate::units::format_value;
use crate::{Message, Page};
use iced::{
    widget::{button, column, container, row, text, text_input, Space, TextInput},
    Alignment, Color, Element, Fill, Length, Theme,
};

#[derive(Debug, Clone)]
pub enum Msg {
    Answer(Field, String),
    /// Enter pressed in a question's box: grade it and open the next one.
    Submit(Field),
    /// Grade every open question. Allowed at any time.
    Check,
    NewProblem,
}

pub struct State {
    rng: Rng,
    problem: Problem,
    answers: [String; COUNT],
    verdicts: [Verdict; COUNT],
    /// How many questions are open, counting from the first. Only ever grows within a problem,
    /// so editing an earlier answer never re-locks a later one.
    unlocked: usize,
    /// One per entry of `RcOutput::ALL`.
    schematics: Vec<Result<Schematic, String>>,
}

impl State {
    pub fn new() -> Self {
        let mut rng = Rng::from_clock();
        let problem = Problem::generate(&mut rng);
        Self::with(rng, problem)
    }

    fn with(rng: Rng, problem: Problem) -> Self {
        Self {
            rng,
            problem,
            answers: Default::default(),
            verdicts: [Verdict::Blank; COUNT],
            unlocked: 1,
            schematics: RcOutput::ALL
                .iter()
                .map(|o| Schematic::load(RcPage::schematic_file(*o)))
                .collect(),
        }
    }

    fn is_open(&self, field: Field) -> bool {
        field.index() < self.unlocked
    }

    /// Grade one open question. A real number, right or wrong, counts as answering it and
    /// opens the next question; a blank or non-numeric box does not.
    fn submit(&mut self, field: Field) {
        if !self.is_open(field) {
            return;
        }
        let i = field.index();
        let verdict = self.problem.solution().grade(field, &self.answers[i]);
        self.verdicts[i] = verdict;
        let answered = matches!(verdict, Verdict::Correct | Verdict::Incorrect);
        if answered && i + 1 == self.unlocked && self.unlocked < COUNT {
            self.unlocked += 1;
        }
    }

    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Answer(field, text) => {
                if self.is_open(field) {
                    self.answers[field.index()] = text;
                    // The old mark no longer describes what is in the box.
                    self.verdicts[field.index()] = Verdict::Blank;
                }
            }
            Msg::Submit(field) => self.submit(field),
            Msg::Check => {
                // `unlocked` can grow as we go; the newly opened question is still empty.
                let mut i = 0;
                while i < self.unlocked {
                    self.submit(Field::from_index(i));
                    i += 1;
                }
            }
            Msg::NewProblem => {
                self.problem = Problem::generate(&mut self.rng);
                self.answers = Default::default();
                self.verdicts = [Verdict::Blank; COUNT];
                self.unlocked = 1;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// View
// ---------------------------------------------------------------------------

const PASS: &str = "✅";
const FAIL: &str = "❌";

const GREEN: Color = Color::from_rgb(0.30, 0.80, 0.40);
const AMBER: Color = Color::from_rgb(1.0, 0.70, 0.25);

fn verdict_color(v: Verdict) -> Option<Color> {
    match v {
        Verdict::Blank => None,
        Verdict::Correct => Some(GREEN),
        Verdict::Incorrect => Some(ERROR_RED),
        Verdict::Invalid => Some(AMBER),
    }
}

/// One answer box. A locked box has no handlers, which makes iced draw it disabled. A graded
/// box gets a coloured border; the words next to it say the same thing.
fn answer_input<'a>(
    field: Field,
    value: &'a str,
    verdict: Verdict,
    open: bool,
) -> TextInput<'a, Message> {
    text_input("", value)
        .on_input_maybe(open.then(|| move |v: String| Message::PracticeRc(Msg::Answer(field, v))))
        .on_submit_maybe(open.then(|| Message::PracticeRc(Msg::Submit(field))))
        .padding(6)
        .size(13)
        .width(Fill)
        .style(move |theme: &Theme, status| {
            let mut style = text_input::default(theme, status);
            if let Some(color) = verdict_color(verdict) {
                style.border.color = color;
                style.border.width = 2.0;
            }
            style
        })
}

fn answer_row<'a>(
    field: Field,
    value: &'a str,
    verdict: Verdict,
    open: bool,
) -> Element<'a, Message> {
    let (mark, color) = match verdict {
        Verdict::Blank => ("", GREEN),
        Verdict::Correct => (PASS, GREEN),
        Verdict::Incorrect => (FAIL, ERROR_RED),
        Verdict::Invalid => ("Not a number", AMBER),
    };
    row![
        container(
            text(field.label())
                .size(12)
                .style(if open { text::base } else { text::secondary })
        )
        .width(Length::Fixed(LABEL_WIDTH - 32.0)),
        answer_input(field, value, verdict, open),
        container(text(field.unit()).size(12)).width(Length::Fixed(22.0)),
        container(text(mark).size(12).color(color)).width(Length::Fixed(74.0)),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

/// The marks for one grid row, per answer: "Xc ✅  Gain ❌  Phase ✅". Only graded boxes get a
/// mark. A box that isn't a number turns the whole line into an amber warning instead.
fn row_mark(verdicts: [Verdict; 3]) -> (String, Option<Color>) {
    if verdicts.contains(&Verdict::Invalid) {
        return ("Not a number".into(), Some(AMBER));
    }
    let marks: Vec<String> = ["Xc", "Gain", "Phase"]
        .iter()
        .zip(verdicts)
        .filter_map(|(name, v)| match v {
            Verdict::Correct => Some(format!("{name} {PASS}")),
            Verdict::Incorrect => Some(format!("{name} {FAIL}")),
            Verdict::Blank | Verdict::Invalid => None,
        })
        .collect();
    (marks.join("  "), None)
}

/// One grid row. The row is named by its distance from the cutoff ("2 decades below fc"), never
/// by its frequency, so the student has to work out fc first.
fn grid_row<'a>(state: &'a State, r: usize) -> Element<'a, Message> {
    let point = state.problem.grid[r];
    let span = state.problem.span;
    let fields = [Metric::Reactance, Metric::Gain, Metric::Phase].map(|m| Field::Grid(r, m));
    let cell = |f: Field| {
        answer_input(
            f,
            &state.answers[f.index()],
            state.verdicts[f.index()],
            state.is_open(f),
        )
    };
    let unit = |f: Field, width: f32| container(text(f.unit()).size(12)).width(Length::Fixed(width));
    let (mark, color) = row_mark(fields.map(|f| state.verdicts[f.index()]));

    column![
        row![
            text(grid_label(span, point.steps))
                .size(12)
                .style(if state.is_open(fields[0]) {
                    text::base
                } else {
                    text::secondary
                }),
            Space::new().width(Fill),
            match color {
                Some(color) => text(mark).size(12).color(color),
                None => text(mark).size(12),
            },
        ],
        row![
            cell(fields[0]),
            unit(fields[0], 16.0),
            cell(fields[1]),
            unit(fields[1], 22.0),
            cell(fields[2]),
            unit(fields[2], 14.0),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    ]
    .spacing(4)
    .into()
}

pub fn view<'a>(state: &'a State, theme: &Theme) -> Element<'a, Message> {
    let p = &state.problem;
    let input = p.input;

    // The circuit, drawn with this problem's values filled in.
    let idx = RcOutput::ALL
        .iter()
        .position(|o| *o == input.output)
        .unwrap_or(0);
    let values = [
        ("frequency", format_value(p.frequency_hz)),
        ("voltage", format_value(input.voltage_rms)),
        ("resistance", format_value(input.resistance_ohm)),
        ("capacitance", format_value(input.capacitance_f / 1.0e-6)),
    ];
    let mut schematic_values: Vec<(&str, &str)> =
        values.iter().map(|(k, v)| (*k, v.as_str())).collect();
    schematic_values.push(("voltage_kind", "RMS"));
    let schematic = schematic_view(&state.schematics[idx], theme, &schematic_values);

    let main = container(schematic)
        .padding(12)
        .width(Fill)
        .height(Fill);

    // The givens come first, above the questions.
    let given = column![
        text("GIVEN").size(17),
        text(format!("Filter: {}", input.output)).size(14),
        text(format!(
            "R = {}   ·   C = {}",
            si(input.resistance_ohm, "Ω"),
            si(input.capacitance_f, "F")
        ))
        .size(14),
        text(format!("Vin = {} RMS", si(input.voltage_rms, "V"))).size(14),
    ]
    .spacing(6);

    let answer = |f: Field| {
        answer_row(
            f,
            &state.answers[f.index()],
            state.verdicts[f.index()],
            state.is_open(f),
        )
    };

    let graded: Vec<Verdict> = state
        .verdicts
        .iter()
        .copied()
        .filter(|v| *v != Verdict::Blank)
        .collect();

    let mut side = column![
        given,
        text("1 · CUTOFF").size(17),
        answer(Field::Cutoff),
        answer(Field::CutoffXc),
        text("Xc is the capacitor's reactance, as a magnitude in ohms.")
            .size(12)
            .style(text::secondary),
        text(format!("2 · AT f = {}", si(p.frequency_hz, "Hz"))).size(17),
        answer(Field::Gain),
        answer(Field::Phase),
        answer(Field::Vout),
        text(format!("3 · {} FROM CUTOFF", p.span.label().to_uppercase())).size(17),
        text(format!(
            "Each row is that many {} from fc, so f = fc × {}^k.",
            p.span.label(),
            p.span.base() as u32
        ))
        .size(12)
        .style(text::secondary),
    ]
    .spacing(8)
    .width(Fill);

    for r in 0..GRID_ROWS {
        side = side.push(grid_row(state, r));
    }

    side = side
        .push(
            row![
                button("Check answers").on_press(Message::PracticeRc(Msg::Check)),
                button("New problem")
                    .style(button::secondary)
                    .on_press(Message::PracticeRc(Msg::NewProblem)),
                button("Back")
                    .style(button::secondary)
                    .on_press(Message::Navigate(Page::PracticeMenu)),
            ]
            .spacing(8),
        )
        .push(
            text("Press Enter to check an answer. The next question opens once you've answered.")
                .size(12)
                .style(text::secondary),
        );
    if !graded.is_empty() {
        let right = graded.iter().filter(|v| **v == Verdict::Correct).count();
        side = side.push(text(format!("{right} of {} checked answers correct", graded.len())).size(13));
    }

    page_shell(
        "RC FILTER LAB / PRACTICE / RC",
        input.output.subtitle(),
        Message::Navigate(Page::PracticeMenu),
        main.into(),
        side_panel(side),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> State {
        State::with(
            Rng::from_seed(1),
            Problem::generate(&mut Rng::from_seed(99)),
        )
    }

    fn answer(s: &mut State, f: Field, text: &str) {
        s.update(Msg::Answer(f, text.into()));
    }

    fn exact(s: &State, f: Field) -> String {
        format!("{}", s.problem.solution().value(f))
    }

    #[test]
    fn only_the_first_question_starts_open() {
        let mut s = state();
        assert_eq!(s.unlocked, 1);
        // Typing into a locked question does nothing.
        answer(&mut s, Field::Gain, "5");
        assert!(s.answers[Field::Gain.index()].is_empty());
        s.update(Msg::Submit(Field::Gain));
        assert_eq!(s.unlocked, 1);
        assert_eq!(s.verdicts[Field::Gain.index()], Verdict::Blank);
    }

    #[test]
    fn a_correct_answer_is_graded_and_opens_the_next_question() {
        let mut s = state();
        let right = exact(&s, Field::Cutoff);
        answer(&mut s, Field::Cutoff, &right);
        s.update(Msg::Submit(Field::Cutoff));
        assert_eq!(s.verdicts[Field::Cutoff.index()], Verdict::Correct);
        assert_eq!(s.unlocked, 2);
    }

    #[test]
    fn a_wrong_answer_also_opens_the_next_question() {
        let mut s = state();
        answer(&mut s, Field::Cutoff, "1");
        s.update(Msg::Submit(Field::Cutoff));
        assert_eq!(s.verdicts[Field::Cutoff.index()], Verdict::Incorrect);
        assert_eq!(s.unlocked, 2);
    }

    #[test]
    fn blank_or_junk_does_not_count_as_answering() {
        let mut s = state();
        s.update(Msg::Submit(Field::Cutoff));
        assert_eq!(s.unlocked, 1);
        answer(&mut s, Field::Cutoff, "abc");
        s.update(Msg::Submit(Field::Cutoff));
        assert_eq!(s.verdicts[Field::Cutoff.index()], Verdict::Invalid);
        assert_eq!(s.unlocked, 1);
    }

    #[test]
    fn check_grades_open_questions_and_opens_exactly_one_more() {
        let mut s = state();
        let right = exact(&s, Field::Cutoff);
        answer(&mut s, Field::Cutoff, &right);
        s.update(Msg::Check);
        assert_eq!(s.verdicts[Field::Cutoff.index()], Verdict::Correct);
        assert_eq!(s.unlocked, 2);
        assert_eq!(s.verdicts[Field::Gain.index()], Verdict::Blank);
        // Checking again with the new question still empty changes nothing.
        s.update(Msg::Check);
        assert_eq!(s.unlocked, 2);
    }

    #[test]
    fn working_through_every_question_including_the_grid() {
        let mut s = state();
        for f in Field::all() {
            assert!(s.is_open(f), "{f:?} should be open by now");
            let right = exact(&s, f);
            answer(&mut s, f, &right);
            s.update(Msg::Submit(f));
            assert_eq!(s.verdicts[f.index()], Verdict::Correct, "{f:?}");
        }
        assert_eq!(s.unlocked, COUNT);
    }

    #[test]
    fn the_grid_opens_after_the_operating_point_questions_in_row_order() {
        let mut s = state();
        for f in [Field::Cutoff, Field::CutoffXc, Field::Gain, Field::Phase, Field::Vout] {
            answer(&mut s, f, "1");
            s.update(Msg::Submit(f));
        }
        let cell = |m| Field::Grid(0, m);
        assert!(s.is_open(cell(Metric::Reactance)));
        assert!(!s.is_open(cell(Metric::Gain)));
        for m in [Metric::Reactance, Metric::Gain] {
            answer(&mut s, cell(m), "1");
            s.update(Msg::Submit(cell(m)));
        }
        assert!(s.is_open(cell(Metric::Phase)));
        assert!(!s.is_open(Field::Grid(1, Metric::Reactance)));
    }

    #[test]
    fn editing_an_answer_clears_its_mark_but_keeps_later_questions_open() {
        let mut s = state();
        answer(&mut s, Field::Cutoff, "1");
        s.update(Msg::Submit(Field::Cutoff));
        answer(&mut s, Field::Cutoff, "2");
        assert_eq!(s.verdicts[Field::Cutoff.index()], Verdict::Blank);
        assert_eq!(s.unlocked, 2);
    }

    #[test]
    fn new_problem_clears_the_form_and_relocks() {
        let mut s = state();
        answer(&mut s, Field::Cutoff, "1");
        s.update(Msg::Submit(Field::Cutoff));
        s.update(Msg::NewProblem);
        assert!(s.answers.iter().all(String::is_empty));
        assert!(s.verdicts.iter().all(|v| *v == Verdict::Blank));
        assert_eq!(s.unlocked, 1);
    }

    #[test]
    fn row_marks_show_a_tick_or_cross_per_answer() {
        use Verdict::*;
        let m = |v| row_mark(v).0;
        assert_eq!(m([Correct, Correct, Correct]), "Xc ✅  Gain ✅  Phase ✅");
        assert_eq!(m([Correct, Incorrect, Correct]), "Xc ✅  Gain ❌  Phase ✅");
        assert_eq!(m([Incorrect, Blank, Blank]), "Xc ❌");
        assert_eq!(m([Blank, Blank, Blank]), "");
        assert_eq!(row_mark([Invalid, Correct, Blank]).0, "Not a number");
        assert!(row_mark([Invalid, Correct, Blank]).1.is_some());
        assert!(row_mark([Correct, Incorrect, Blank]).1.is_none());
    }
}