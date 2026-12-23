//! The practice page for any circuit: a worksheet of questions drawn and graded generically.
//!
//! Questions open one at a time. Submitting an answer (Enter, or the Check button) grades it
//! on the spot and unlocks the next question. Grid sections show only each row's distance from
//! the reference frequency, never the frequency, which would hand over the answer to the first
//! question. What to ask, and the right answers, live in `practice/`.
use crate::practice::{Body, Generator, GridRow, Rng, Verdict, Worksheet};
use crate::schematic::Schematic;
use crate::ui::{page_shell, schematic_view, side_panel, SchematicCache, ERROR_RED, LABEL_WIDTH};
use iced::{
    widget::{button, column, container, row, text, text_input, Space, TextInput},
    Alignment, Color, Element, Fill, Length, Theme,
};
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub enum Msg {
    /// New text for question `n`.
    Answer(usize, String),
    /// Enter pressed in question `n`'s box: grade it and open the next one.
    Submit(usize),
    /// Grade every open question. Allowed at any time.
    Check,
    NewProblem,
    /// Leave the page. The host decides where to; the page itself ignores it.
    Back,
}

pub struct State {
    rng: Rng,
    /// `None` for a problem that came from a problem set: there is no "next one" to make.
    generate: Option<Generator>,
    sheet: Worksheet,
    answers: Vec<String>,
    verdicts: Vec<Verdict>,
    /// How many questions are open, counting from the first. Only ever grows within a problem,
    /// so editing an earlier answer never re-locks a later one.
    unlocked: usize,
    /// Loaded once per drawing file, however many problems use it.
    schematics: HashMap<&'static str, Result<Schematic, String>>,
    /// Caches the rendered drawing handle between frames.
    schematic_cache: SchematicCache,
}

impl State {
    pub fn new(generate: Generator) -> Self {
        Self::with(Rng::from_clock(), generate)
    }

    /// A given problem, for a problem set.
    pub fn for_problem(sheet: Worksheet) -> Self {
        Self::build(Rng::from_clock(), sheet, None)
    }

    fn with(mut rng: Rng, generate: Generator) -> Self {
        let sheet = generate(&mut rng);
        Self::build(rng, sheet, Some(generate))
    }

    fn build(rng: Rng, sheet: Worksheet, generate: Option<Generator>) -> Self {
        let mut state = Self {
            rng,
            generate,
            sheet,
            answers: Vec::new(),
            verdicts: Vec::new(),
            unlocked: 1,
            schematics: HashMap::new(),
            schematic_cache: SchematicCache::new(),
        };
        state.prepare();
        state
    }

    /// Reset the form for `self.sheet`.
    fn prepare(&mut self) {
        let n = self.sheet.questions.len();
        self.answers = vec![String::new(); n];
        self.verdicts = vec![Verdict::Blank; n];
        self.unlocked = 1;
        let file = self.sheet.drawing.file;
        self.schematics
            .entry(file)
            .or_insert_with(|| Schematic::load(file));
    }

    fn is_open(&self, i: usize) -> bool {
        i < self.unlocked
    }

    /// What is typed in each box, in question order.
    pub fn answers(&self) -> &[String] {
        &self.answers
    }

    /// Fill the boxes from saved answers and grade them. Every box up to the last one with
    /// an answer, and the one after it, is open, so nothing typed is ever hidden.
    pub fn restore(&mut self, saved: &[String]) {
        for (slot, text) in self.answers.iter_mut().zip(saved) {
            *slot = text.clone();
        }
        let n = self.answers.len();
        let last = self.answers.iter().rposition(|a| !a.trim().is_empty());
        self.unlocked = last.map_or(1, |i| (i + 2).min(n)).max(1);
        for i in 0..n {
            if !self.answers[i].trim().is_empty() {
                self.verdicts[i] = self.sheet.grade(i, &self.answers[i]);
            }
        }
    }

    pub fn tally(&self) -> Tally {
        Tally::of(&self.verdicts)
    }

    /// Grade one open question. A real number, right or wrong, counts as answering it and
    /// opens the next question; a blank or non-numeric box does not.
    fn submit(&mut self, i: usize) {
        if !self.is_open(i) {
            return;
        }
        let verdict = self.sheet.grade(i, &self.answers[i]);
        self.verdicts[i] = verdict;
        let answered = matches!(verdict, Verdict::Correct | Verdict::Incorrect);
        if answered && i + 1 == self.unlocked && self.unlocked < self.answers.len() {
            self.unlocked += 1;
        }
    }

    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Answer(i, text) => {
                if self.is_open(i) {
                    self.answers[i] = text;
                    // The old mark no longer describes what is in the box.
                    self.verdicts[i] = Verdict::Blank;
                }
            }
            Msg::Submit(i) => self.submit(i),
            Msg::Check => {
                // `unlocked` can grow as we go; the newly opened question is still empty.
                let mut i = 0;
                while i < self.unlocked {
                    self.submit(i);
                    i += 1;
                }
            }
            Msg::Back => {}
            Msg::NewProblem => {
                if let Some(generate) = self.generate {
                    self.sheet = generate(&mut self.rng);
                    self.prepare();
                }
            }
        }
    }
}

/// How far along a problem is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Tally {
    pub correct: usize,
    /// Boxes graded, right or wrong. A box that is not a number is not graded.
    pub graded: usize,
    pub total: usize,
}

impl Tally {
    pub(super) fn of(verdicts: &[Verdict]) -> Self {
        let correct = verdicts.iter().filter(|v| **v == Verdict::Correct).count();
        let wrong = verdicts
            .iter()
            .filter(|v| **v == Verdict::Incorrect)
            .count();
        Self {
            correct,
            graded: correct + wrong,
            total: verdicts.len(),
        }
    }
}

// ---------------------------------------------------------------------------
// View
// ---------------------------------------------------------------------------

pub(super) const PASS: &str = "✅";
pub(super) const FAIL: &str = "❌";

pub(super) const GREEN: Color = Color::from_rgb(0.30, 0.80, 0.40);
pub(super) const AMBER: Color = Color::from_rgb(1.0, 0.70, 0.25);

fn verdict_color(v: Verdict) -> Option<Color> {
    match v {
        Verdict::Blank => None,
        Verdict::Correct => Some(GREEN),
        Verdict::Incorrect => Some(ERROR_RED),
        Verdict::Invalid => Some(AMBER),
    }
}

/// A text box with a colored border once it has been graded.
pub(super) fn verdict_style(
    verdict: Verdict,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |theme, status| {
        let mut style = text_input::default(theme, status);
        if let Some(color) = verdict_color(verdict) {
            style.border.color = color;
            style.border.width = 2.0;
        }
        style
    }
}

pub(super) fn unit_width(unit: &str) -> f32 {
    8.0 + 7.0 * unit.chars().count() as f32
}

/// One answer box. A locked box has no handlers, which makes iced draw it disabled. A graded
/// box gets a colored border; the words next to it say the same thing.
fn answer_input<'a, M: Clone + 'a>(
    state: &'a State,
    i: usize,
    wrap: fn(Msg) -> M,
) -> TextInput<'a, M> {
    let (open, verdict) = (state.is_open(i), state.verdicts[i]);
    text_input("", &state.answers[i])
        .on_input_maybe(open.then_some(move |v: String| wrap(Msg::Answer(i, v))))
        .on_submit_maybe(open.then_some(wrap(Msg::Submit(i))))
        .padding(6)
        .size(13)
        .width(Fill)
        .style(verdict_style(verdict))
}

fn answer_row<'a, M: Clone + 'a>(state: &'a State, i: usize, wrap: fn(Msg) -> M) -> Element<'a, M> {
    let q = &state.sheet.questions[i];
    let open = state.is_open(i);
    let (mark, color) = match state.verdicts[i] {
        Verdict::Blank => ("", GREEN),
        Verdict::Correct => (PASS, GREEN),
        Verdict::Incorrect => (FAIL, ERROR_RED),
        Verdict::Invalid => ("Not a number", AMBER),
    };
    row![
        container(
            text(q.label)
                .size(12)
                .style(if open { text::base } else { text::secondary })
        )
        .width(Length::Fixed(LABEL_WIDTH - 12.0)),
        answer_input(state, i, wrap),
        container(text(q.unit).size(12)).width(Length::Fixed(unit_width(q.unit))),
        container(text(mark).size(12).color(color)).width(Length::Fixed(74.0)),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

/// The marks for one grid row, per answer: "Xc ✅  Gain ❌  Phase ✅". Only graded boxes get a
/// mark. A box that isn't a number turns the whole line into an amber warning instead.
fn row_mark(names: &[&str], verdicts: &[Verdict]) -> (String, Option<Color>) {
    if verdicts.contains(&Verdict::Invalid) {
        return ("Not a number".into(), Some(AMBER));
    }
    let marks: Vec<String> = names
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

/// One grid row, named by its distance from the reference ("2 decades below fc").
fn grid_row<'a, M: Clone + 'a>(
    state: &'a State,
    grid_row: &'a GridRow,
    wrap: fn(Msg) -> M,
) -> Element<'a, M> {
    let questions = &state.sheet.questions;
    let names: Vec<&str> = grid_row.cells.iter().map(|&i| questions[i].label).collect();
    let verdicts: Vec<Verdict> = grid_row.cells.iter().map(|&i| state.verdicts[i]).collect();
    let (mark, color) = row_mark(&names, &verdicts);
    let open = grid_row.cells.first().is_some_and(|&i| state.is_open(i));

    let mut cells = row![].spacing(6).align_y(Alignment::Center);
    for &i in &grid_row.cells {
        let unit = questions[i].unit;
        cells = cells
            .push(answer_input(state, i, wrap))
            .push(container(text(unit).size(12)).width(Length::Fixed(unit_width(unit))));
    }

    column![
        row![
            text(&grid_row.label)
                .size(12)
                .style(if open { text::base } else { text::secondary }),
            Space::new().width(Fill),
            match color {
                Some(color) => text(mark).size(12).color(color),
                None => text(mark).size(12),
            },
        ],
        cells,
    ]
    .spacing(4)
    .into()
}

pub fn view<'a>(state: &'a State, theme: &Theme) -> Element<'a, Msg> {
    view_with(state, theme, |m| m, Msg::Back, None, None)
}

/// The page, with an optional strip above the givens and optional buttons in place of the
/// usual Check / New problem / Back row (a problem set supplies both).
///
/// `wrap` turns this page's messages into the host's, and `back` is what its back arrow sends.
pub fn view_with<'a, M: Clone + 'a>(
    state: &'a State,
    theme: &Theme,
    wrap: fn(Msg) -> M,
    back: M,
    top: Option<Element<'a, M>>,
    controls: Option<Element<'a, M>>,
) -> Element<'a, M> {
    let sheet = &state.sheet;

    // The circuit, drawn with this problem's values filled in.
    let values: Vec<(&str, &str)> = sheet
        .drawing
        .values
        .iter()
        .map(|(k, v)| (*k, v.as_str()))
        .collect();
    let schematic = match state.schematics.get(sheet.drawing.file) {
        Some(s) => schematic_view(&state.schematic_cache, s, theme, &values),
        None => Space::new().into(),
    };
    let main = container(schematic).padding(12).width(Fill).height(Fill);

    // The givens come first, above the questions.
    let mut given = column![text("GIVEN").size(17)].spacing(6);
    for line in &sheet.given {
        given = given.push(text(line).size(14));
    }

    let mut side = column![].spacing(8).width(Fill);
    if let Some(top) = top {
        side = side.push(top);
    }
    side = side.push(given);
    for (n, section) in sheet.sections.iter().enumerate() {
        side = side.push(text(format!("{} · {}", n + 1, section.title)).size(17));
        if let Some(hint) = &section.hint {
            side = side.push(text(hint).size(12).style(text::secondary));
        }
        match &section.body {
            Body::Rows(rows) => {
                for &i in rows {
                    side = side.push(answer_row(state, i, wrap));
                }
            }
            Body::Grid(rows) => {
                if let Some(first) = rows.first() {
                    let columns: Vec<String> = first
                        .cells
                        .iter()
                        .map(|&i| {
                            let q = &sheet.questions[i];
                            format!("{} ({})", q.label, q.unit)
                        })
                        .collect();
                    side = side.push(
                        text(format!("Columns: {}", columns.join(" · ")))
                            .size(12)
                            .style(text::secondary),
                    );
                }
                for r in rows {
                    side = side.push(grid_row(state, r, wrap));
                }
            }
        }
    }

    let controls = controls.unwrap_or_else(|| {
        row![
            button("Check answers").on_press(wrap(Msg::Check)),
            button("New problem")
                .style(button::secondary)
                .on_press(wrap(Msg::NewProblem)),
            button("Back")
                .style(button::secondary)
                .on_press(back.clone()),
        ]
        .spacing(8)
        .into()
    });
    side = side.push(controls).push(
        text("Press Enter to check an answer. The next question opens once you've answered.")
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
        side = side.push(
            text(format!(
                "{right} of {} checked answers correct",
                graded.len()
            ))
            .size(13),
        );
    }

    page_shell(
        sheet.breadcrumb,
        &sheet.subtitle,
        back,
        main.into(),
        side_panel(side),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::practice::{
        coupled_problem as coupled, lcr_problem as lcr, rc_problem as rc, rl_problem as rl,
        xc_problem as xc, xl_problem as xl,
    };

    const GENERATORS: [Generator; 6] = [
        rc::generate,
        rl::generate,
        lcr::generate,
        coupled::generate,
        xc::generate,
        xl::generate,
    ];

    fn state_for(generate: Generator) -> State {
        State::with(Rng::from_seed(1), generate)
    }

    fn state() -> State {
        State::with(Rng::from_seed(1), rc::generate)
    }

    fn answer(s: &mut State, i: usize, text: &str) {
        s.update(Msg::Answer(i, text.into()));
    }

    fn exact(s: &State, i: usize) -> String {
        format!("{}", s.sheet.questions[i].answer)
    }

    #[test]
    fn only_the_first_question_starts_open() {
        let mut s = state();
        assert_eq!(s.unlocked, 1);
        // Typing into a locked question does nothing.
        answer(&mut s, 2, "5");
        assert!(s.answers[2].is_empty());
        s.update(Msg::Submit(2));
        assert_eq!(s.unlocked, 1);
        assert_eq!(s.verdicts[2], Verdict::Blank);
    }

    #[test]
    fn a_correct_answer_is_graded_and_opens_the_next_question() {
        let mut s = state();
        let right = exact(&s, 0);
        answer(&mut s, 0, &right);
        s.update(Msg::Submit(0));
        assert_eq!(s.verdicts[0], Verdict::Correct);
        assert_eq!(s.unlocked, 2);
    }

    #[test]
    fn a_wrong_answer_also_opens_the_next_question() {
        let mut s = state();
        answer(&mut s, 0, "1");
        s.update(Msg::Submit(0));
        assert_eq!(s.verdicts[0], Verdict::Incorrect);
        assert_eq!(s.unlocked, 2);
    }

    #[test]
    fn blank_or_junk_does_not_count_as_answering() {
        let mut s = state();
        s.update(Msg::Submit(0));
        assert_eq!(s.unlocked, 1);
        answer(&mut s, 0, "abc");
        s.update(Msg::Submit(0));
        assert_eq!(s.verdicts[0], Verdict::Invalid);
        assert_eq!(s.unlocked, 1);
    }

    #[test]
    fn check_grades_open_questions_and_opens_exactly_one_more() {
        let mut s = state();
        let right = exact(&s, 0);
        answer(&mut s, 0, &right);
        s.update(Msg::Check);
        assert_eq!(s.verdicts[0], Verdict::Correct);
        assert_eq!(s.unlocked, 2);
        assert_eq!(s.verdicts[1], Verdict::Blank);
        // Checking again with the new question still empty changes nothing.
        s.update(Msg::Check);
        assert_eq!(s.unlocked, 2);
    }

    #[test]
    fn working_through_every_question_of_every_circuit() {
        for generate in GENERATORS {
            let mut s = state_for(generate);
            for i in 0..s.sheet.questions.len() {
                assert!(s.is_open(i), "{i} should be open by now");
                let right = exact(&s, i);
                answer(&mut s, i, &right);
                s.update(Msg::Submit(i));
                assert_eq!(
                    s.verdicts[i],
                    Verdict::Correct,
                    "{}",
                    s.sheet.questions[i].label
                );
            }
            assert_eq!(s.unlocked, s.sheet.questions.len());
        }
    }

    #[test]
    fn the_grid_opens_one_box_at_a_time_in_row_order() {
        for generate in GENERATORS {
            let mut s = state_for(generate);
            let Some(rows) = s.sheet.sections.iter().find_map(|sec| match &sec.body {
                Body::Grid(rows) => Some(rows.clone()),
                Body::Rows(_) => None,
            }) else {
                panic!("no grid");
            };
            let first = rows[0].cells[0];
            for i in 0..first {
                answer(&mut s, i, "1");
                s.update(Msg::Submit(i));
            }
            assert!(s.is_open(first));
            assert!(!s.is_open(first + 1));
            answer(&mut s, first, "1");
            s.update(Msg::Submit(first));
            assert!(s.is_open(first + 1));
            // The next row stays shut until this row's boxes are done.
            assert!(!s.is_open(rows[1].cells[0]));
        }
    }

    #[test]
    fn editing_an_answer_clears_its_mark_but_keeps_later_questions_open() {
        let mut s = state();
        answer(&mut s, 0, "1");
        s.update(Msg::Submit(0));
        answer(&mut s, 0, "2");
        assert_eq!(s.verdicts[0], Verdict::Blank);
        assert_eq!(s.unlocked, 2);
    }

    #[test]
    fn new_problem_clears_the_form_and_relocks() {
        for generate in GENERATORS {
            let mut s = state_for(generate);
            answer(&mut s, 0, "1");
            s.update(Msg::Submit(0));
            s.update(Msg::NewProblem);
            assert!(s.answers.iter().all(String::is_empty));
            assert!(s.verdicts.iter().all(|v| *v == Verdict::Blank));
            assert_eq!(s.answers.len(), s.sheet.questions.len());
            assert_eq!(s.unlocked, 1);
            assert!(s.schematics.contains_key(s.sheet.drawing.file));
        }
    }

    #[test]
    fn a_saved_set_of_answers_is_restored_graded_and_unlocked() {
        for generate in GENERATORS {
            let mut s = state_for(generate);
            let n = s.sheet.questions.len();
            let mut saved = vec![String::new(); n];
            saved[0] = exact(&s, 0);
            saved[1] = "9999999".into();
            saved[3] = "abc".into();
            s.restore(&saved);
            assert_eq!(s.answers(), &saved[..]);
            assert_eq!(s.verdicts[0], Verdict::Correct);
            assert_eq!(s.verdicts[1], Verdict::Incorrect);
            assert_eq!(s.verdicts[2], Verdict::Blank);
            assert_eq!(s.verdicts[3], Verdict::Invalid);
            // Open through the last answer and one more; later boxes stay locked.
            assert_eq!(s.unlocked, 5);
            assert_eq!(
                s.tally(),
                Tally {
                    correct: 1,
                    graded: 2,
                    total: n
                }
            );
        }
    }

    #[test]
    fn restoring_nothing_leaves_the_first_box_open_and_a_set_problem_has_no_next_one() {
        let sheet = rc::generate(&mut Rng::from_seed(4));
        let mut s = State::for_problem(sheet);
        s.restore(&[]);
        assert_eq!(s.unlocked, 1);
        s.update(Msg::NewProblem); // nothing to generate with: harmless
        assert_eq!(s.answers().len(), s.sheet.questions.len());
        // A fully answered problem opens every box.
        let all: Vec<String> = (0..s.sheet.questions.len()).map(|i| exact(&s, i)).collect();
        s.restore(&all);
        assert_eq!(s.unlocked, all.len());
        assert_eq!(s.tally().correct, all.len());
    }

    #[test]
    fn row_marks_show_a_tick_or_cross_per_answer() {
        use Verdict::*;
        let names = ["Xc", "Gain", "Phase"];
        let m = |v: [Verdict; 3]| row_mark(&names, &v).0;
        assert_eq!(m([Correct, Correct, Correct]), "Xc ✅  Gain ✅  Phase ✅");
        assert_eq!(m([Correct, Incorrect, Correct]), "Xc ✅  Gain ❌  Phase ✅");
        assert_eq!(m([Incorrect, Blank, Blank]), "Xc ❌");
        assert_eq!(m([Blank, Blank, Blank]), "");
        assert_eq!(
            row_mark(&names, &[Invalid, Correct, Blank]).0,
            "Not a number"
        );
        assert!(row_mark(&names, &[Invalid, Correct, Blank]).1.is_some());
        assert!(row_mark(&names, &[Correct, Incorrect, Blank]).1.is_none());
        // Two-cell rows (the AC+DC grid) work the same way.
        assert_eq!(
            row_mark(&["Gain", "Phase"], &[Correct, Incorrect]).0,
            "Gain ✅  Phase ❌"
        );
    }
}
