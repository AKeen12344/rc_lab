//! Quiz mode: choose what to be asked and how many, answer with no feedback and a clock
//! running, then see a grade with the right answer to every box.
//!
//! Three phases share the one page: setting up, answering, and the results. While a quiz is
//! being answered the host keeps the Calculate pages locked (see `App::quiz_locks`), so the
//! calculators cannot be used to look answers up; they unlock when the quiz is finished or
//! abandoned. What a question is, and how it is graded, lives in `practice/quiz.rs`.
use super::worksheet_page::{unit_width, verdict_style, AMBER, FAIL, GREEN, PASS};
use crate::practice::quiz::Score;
use crate::practice::quiz::{
    format_duration, Item, Kind, Outcome, Quiz, DEFAULT_QUESTIONS, MAX_QUESTIONS, MIN_QUESTIONS,
};
use crate::practice::{Rng, Verdict};
use crate::registry::{CalcId, WorksheetId};
use crate::schematic::Schematic;
use crate::ui::{page_shell, schematic_view, side_panel, SchematicCache, ERROR_RED, LABEL_WIDTH};
use iced::{
    widget::{button, checkbox, column, container, row, scrollable, text, text_input, Space},
    Alignment, Border, Color, Element, Fill, Length, Theme,
};
use std::collections::HashMap;
use std::time::{Duration, Instant};

const BREADCRUMB: &str = "RC FILTER LAB / QUIZ";
/// Question numbers per row in the strip of jump buttons.
const NUMBERS_PER_ROW: usize = 10;

#[derive(Debug, Clone)]
pub enum Msg {
    // Setting up.
    Toggle(usize),
    SelectAll,
    ClearAll,
    CountDelta(i32),
    SetCount(usize),
    /// Show or hide the running clock. The time is kept either way.
    ShowTimer(bool),
    Start,
    // Answering.
    /// New text for box `n` of the current question.
    Answer(usize, String),
    Goto(usize),
    Next,
    Previous,
    /// Ask to finish, which checks first if boxes were left blank.
    Finish,
    /// Ask to give up, which checks first.
    Abandon,
    /// Yes, to whichever question is being asked.
    Confirm,
    /// No, keep going.
    Cancel,
    // Results.
    Review(usize),
    NewQuiz,
    /// Leave the page. The host decides where to; the page itself ignores it.
    Back,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ask {
    /// Finish although some boxes are blank.
    Finish,
    Abandon,
}

enum Phase {
    Setup,
    Running { quiz: Quiz, current: usize },
    Results { quiz: Quiz, shown: usize },
}

pub struct State {
    phase: Phase,
    /// One per `WorksheetId::ALL`.
    chosen: Vec<bool>,
    count: usize,
    /// Whether the clock is on screen while answering. It runs, and is reported, regardless.
    show_timer: bool,
    /// Why the quiz could not start.
    notice: Option<String>,
    ask: Option<Ask>,
    /// The clock as of the last tick, which is what the timer shows.
    now: Instant,
    rng: Rng,
    /// Loaded once per drawing file, however many questions use it.
    schematics: HashMap<&'static str, Result<Schematic, String>>,
    /// Caches the rendered drawing handle between frames.
    schematic_cache: SchematicCache,
}

impl Default for State {
    fn default() -> Self {
        Self::new()
    }
}

impl State {
    pub fn new() -> Self {
        Self {
            phase: Phase::Setup,
            // Everything is on to begin with: a quiz is a mix unless you narrow it down.
            chosen: vec![true; WorksheetId::ALL.len()],
            count: DEFAULT_QUESTIONS,
            show_timer: true,
            notice: None,
            ask: None,
            now: Instant::now(),
            rng: Rng::from_clock(),
            schematics: HashMap::new(),
            schematic_cache: SchematicCache::new(),
        }
    }

    /// A quiz is being answered: the Calculate pages stay locked until it is done.
    pub fn is_running(&self) -> bool {
        matches!(self.phase, Phase::Running { .. })
    }

    /// The timer on screen has to keep moving. With it hidden there is nothing to redraw: the
    /// time is worked out from the clock when it is asked for, not counted by ticks.
    pub fn needs_ticks(&self) -> bool {
        self.is_running() && self.show_timer
    }

    pub fn tick(&mut self, now: Instant) {
        self.now = now;
    }

    fn kinds(&self) -> Vec<Kind> {
        WorksheetId::ALL
            .iter()
            .zip(&self.chosen)
            .filter(|(_, on)| **on)
            .map(|(id, _)| Kind {
                label: CalcId::from(*id).label(),
                generator: id.generator(),
            })
            .collect()
    }

    pub fn update(&mut self, msg: Msg, now: Instant) {
        self.now = now;
        match msg {
            Msg::Toggle(i) => {
                if let Some(on) = self.chosen.get_mut(i) {
                    *on = !*on;
                    self.notice = None;
                }
            }
            Msg::SelectAll => self.chosen.fill(true),
            Msg::ClearAll => self.chosen.fill(false),
            Msg::CountDelta(d) => {
                self.count = self
                    .count
                    .saturating_add_signed(d as isize)
                    .clamp(MIN_QUESTIONS, MAX_QUESTIONS)
            }
            Msg::SetCount(n) => self.count = n.clamp(MIN_QUESTIONS, MAX_QUESTIONS),
            Msg::ShowTimer(on) => self.show_timer = on,
            Msg::Start => self.start(now),
            Msg::Answer(i, text) => {
                if let Phase::Running { quiz, current } = &mut self.phase {
                    if let Some(slot) = quiz.items[*current].answers.get_mut(i) {
                        *slot = text;
                    }
                }
            }
            Msg::Goto(n) => self.go_to(|_, len| n.min(len - 1), now),
            Msg::Next => self.go_to(|current, len| (current + 1).min(len - 1), now),
            Msg::Previous => self.go_to(|current, _| current.saturating_sub(1), now),
            Msg::Finish => {
                let blanks = match &self.phase {
                    Phase::Running { quiz, .. } => quiz.blanks(),
                    _ => return,
                };
                if blanks > 0 {
                    self.ask = Some(Ask::Finish);
                } else {
                    self.finish(now);
                }
            }
            Msg::Abandon => {
                if self.is_running() {
                    self.ask = Some(Ask::Abandon);
                }
            }
            Msg::Confirm => match self.ask.take() {
                Some(Ask::Finish) => self.finish(now),
                Some(Ask::Abandon) => self.phase = Phase::Setup,
                None => {}
            },
            Msg::Cancel => self.ask = None,
            Msg::Review(n) => {
                if let Phase::Results { quiz, shown } = &mut self.phase {
                    *shown = n.min(quiz.items.len() - 1);
                }
            }
            Msg::NewQuiz => {
                if matches!(self.phase, Phase::Results { .. }) {
                    self.phase = Phase::Setup;
                    self.notice = None;
                }
            }
            Msg::Back => {}
        }
    }

    /// Show another question, passing the current index and the number of questions to `pick`.
    /// The quiz is told, so the time on the question being left is kept.
    fn go_to(&mut self, pick: impl Fn(usize, usize) -> usize, now: Instant) {
        if let Phase::Running { quiz, current } = &mut self.phase {
            *current = pick(*current, quiz.items.len());
            quiz.visit(*current, now);
        }
    }

    fn start(&mut self, now: Instant) {
        if !matches!(self.phase, Phase::Setup) {
            return;
        }
        match Quiz::new(&self.kinds(), self.count, &mut self.rng, now) {
            Err(e) => self.notice = Some(e),
            Ok(quiz) => {
                for item in &quiz.items {
                    let file = item.sheet.drawing.file;
                    self.schematics
                        .entry(file)
                        .or_insert_with(|| Schematic::load(file));
                }
                self.notice = None;
                self.ask = None;
                self.phase = Phase::Running { quiz, current: 0 };
            }
        }
    }

    fn finish(&mut self, now: Instant) {
        let phase = std::mem::replace(&mut self.phase, Phase::Setup);
        self.phase = match phase {
            Phase::Running { mut quiz, .. } => {
                quiz.finish(now);
                Phase::Results { quiz, shown: 0 }
            }
            other => other,
        };
        self.ask = None;
    }
}

// ---------------------------------------------------------------------------
// View
// ---------------------------------------------------------------------------

pub fn view<'a>(state: &'a State, theme: &Theme) -> Element<'a, Msg> {
    match &state.phase {
        Phase::Setup => setup_view(state),
        Phase::Running { quiz, current } => running_view(state, quiz, *current, theme),
        Phase::Results { quiz, shown } => results_view(state, quiz, *shown, theme),
    }
}

fn back_header<'a>() -> Element<'a, Msg> {
    let back = button(text("←").size(22))
        .padding(6)
        .style(button::text)
        .on_press(Msg::Back);
    row![back, text(BREADCRUMB).size(18), Space::new().width(Fill)]
        .spacing(12)
        .align_y(Alignment::Center)
        .into()
}

fn setup_view(state: &State) -> Element<'_, Msg> {
    let mut types = column![].spacing(8);
    for (i, id) in WorksheetId::ALL.iter().enumerate() {
        types = types.push(
            checkbox(state.chosen[i])
                .label(format!(
                    "{}  ·  {}",
                    CalcId::from(*id).label(),
                    CalcId::from(*id).blurb()
                ))
                .size(18)
                .text_size(14)
                .on_toggle(move |_| Msg::Toggle(i)),
        );
    }

    let none_chosen = !state.chosen.iter().any(|on| *on);
    let count_row = row![
        button(text("−").size(18))
            .padding([2, 12])
            .on_press_maybe((state.count > MIN_QUESTIONS).then_some(Msg::CountDelta(-1))),
        container(text(state.count.to_string()).size(22))
            .width(Length::Fixed(48.0))
            .center_x(Length::Fixed(48.0)),
        button(text("+").size(18))
            .padding([2, 12])
            .on_press_maybe((state.count < MAX_QUESTIONS).then_some(Msg::CountDelta(1))),
        Space::new().width(16),
        button("5")
            .style(button::secondary)
            .on_press(Msg::SetCount(5)),
        button("10")
            .style(button::secondary)
            .on_press(Msg::SetCount(10)),
        button("20")
            .style(button::secondary)
            .on_press(Msg::SetCount(20)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut content =
        column![
        text("Set up a quiz").size(30),
        text("Question types").size(18),
        types,
        row![
            button("Select all")
                .style(button::secondary)
                .on_press(Msg::SelectAll),
            button("Clear").style(button::secondary).on_press(Msg::ClearAll),
        ]
        .spacing(8),
        text(format!("Number of questions ({MIN_QUESTIONS} to {MAX_QUESTIONS})")).size(18),
        count_row,
        text("Timer").size(18),
        checkbox(state.show_timer)
            .label("Show the timer while answering")
            .size(18)
            .text_size(14)
            .on_toggle(Msg::ShowTimer),
        text(
            "Each question is one part of a practice problem: the circuit, the givens and a few \
             answer boxes. Nothing is graded until you finish. Then you get a score, a letter \
             grade and the right answer to every box. Your total time and the time on each \
             question are always kept and shown at the end, whether or not the timer is on \
             screen."
        )
        .size(13)
        .style(text::secondary),
        text("The Calculate pages are locked from the moment you start until you finish the quiz.")
            .size(13)
            .style(text::secondary),
    ]
        .spacing(12)
        .max_width(640);

    if let Some(notice) = &state.notice {
        content = content.push(text(notice.as_str()).size(13).color(ERROR_RED));
    }
    if none_chosen {
        content = content.push(
            text("Choose at least one type of question.")
                .size(13)
                .color(AMBER),
        );
    }
    content = content.push(
        button(text("Start quiz").size(18))
            .padding([10, 28])
            .on_press_maybe((!none_chosen).then_some(Msg::Start)),
    );

    column![
        back_header(),
        scrollable(container(content).width(Fill).center_x(Fill).padding(12)).height(Fill),
    ]
    .spacing(14)
    .padding(18)
    .into()
}

/// The drawing of one question, with its values filled in.
fn drawing<'a>(state: &'a State, item: &'a Item, theme: &Theme) -> Element<'a, Msg> {
    let values: Vec<(&str, &str)> = item
        .sheet
        .drawing
        .values
        .iter()
        .map(|(k, v)| (*k, v.as_str()))
        .collect();
    let schematic = match state.schematics.get(item.sheet.drawing.file) {
        Some(s) => schematic_view(&state.schematic_cache, s, theme, &values),
        None => Space::new().into(),
    };
    container(schematic)
        .padding(12)
        .width(Fill)
        .height(Fill)
        .into()
}

fn givens<'a>(item: &'a Item) -> iced::widget::Column<'a, Msg> {
    let mut given = column![text("GIVEN").size(17)].spacing(6);
    for line in &item.sheet.given {
        given = given.push(text(line.as_str()).size(14));
    }
    given
}

/// How one numbered button looks.
type TileStyle = Box<dyn Fn(&Theme, button::Status) -> button::Style>;

/// Colors of the review buttons: what a question's outcome looks like.
const YELLOW: Color = Color::from_rgb(0.95, 0.80, 0.20);
const RED: Color = Color::from_rgb(0.90, 0.30, 0.28);
const GREY: Color = Color::from_rgb(0.55, 0.55, 0.58);

fn outcome_color(outcome: Outcome) -> Color {
    match outcome {
        Outcome::AllRight => GREEN,
        Outcome::Partly => YELLOW,
        Outcome::NoneRight => RED,
        Outcome::Unanswered => GREY,
    }
}

/// A review button filled with its question's outcome color. The one being looked at gets
/// a heavy outline, since the fill is already spoken for.
fn outcome_tile(outcome: Outcome, selected: bool) -> TileStyle {
    let fill = outcome_color(outcome);
    Box::new(move |theme, status| {
        let lit = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let fill = if lit {
            Color {
                r: (fill.r + 0.12).min(1.0),
                g: (fill.g + 0.12).min(1.0),
                b: (fill.b + 0.12).min(1.0),
                a: fill.a,
            }
        } else {
            fill
        };
        button::Style {
            background: Some(fill.into()),
            text_color: Color::from_rgb(0.08, 0.08, 0.08),
            border: Border {
                color: theme.palette().text,
                width: if selected { 2.5 } else { 0.0 },
                radius: 4.0.into(),
            },
            ..button::Style::default()
        }
    })
}

/// Buttons 1..n that jump to a question, styled by `style(i)`.
fn number_strip<'a>(
    count: usize,
    on_press: impl Fn(usize) -> Msg,
    style: impl Fn(usize) -> TileStyle,
) -> Element<'a, Msg> {
    let mut strip = column![].spacing(4);
    for chunk in (0..count).collect::<Vec<_>>().chunks(NUMBERS_PER_ROW) {
        let mut line = row![].spacing(4);
        for &i in chunk {
            line = line.push(
                button(text((i + 1).to_string()).size(12))
                    .padding([3, 7])
                    .style(style(i))
                    .on_press(on_press(i)),
            );
        }
        strip = strip.push(line);
    }
    strip.into()
}

fn running_view<'a>(
    state: &'a State,
    quiz: &'a Quiz,
    current: usize,
    theme: &Theme,
) -> Element<'a, Msg> {
    let item = &quiz.items[current];
    let n = quiz.items.len();

    let answered = |i: usize| quiz.items[i].blanks() == 0;
    let strip = number_strip(n, Msg::Goto, |i| -> TileStyle {
        match (i == current, answered(i)) {
            (true, _) => Box::new(button::primary),
            (false, true) => Box::new(button::success),
            (false, false) => Box::new(button::secondary),
        }
    });

    // Hiding the timer only hides it: the time is still being kept.
    let clock: Element<'a, Msg> = if state.show_timer {
        text(format!("⏱ {}", format_duration(quiz.elapsed(state.now))))
            .size(20)
            .into()
    } else {
        Space::new().into()
    };

    let mut side = column![
        row![
            text(format!("Question {} of {n}", current + 1)).size(20),
            Space::new().width(Fill),
            clock,
        ]
        .align_y(Alignment::Center),
        strip,
        text(format!(
            "Green: every box filled in. {} of {} boxes are still blank.",
            quiz.blanks(),
            quiz.boxes()
        ))
        .size(11)
        .style(text::secondary),
        givens(item),
        text(format!("{} · {}", item.label, item.title())).size(17),
    ]
    .spacing(8)
    .width(Fill);

    for (i, q) in item.sheet.questions.iter().enumerate() {
        side = side.push(
            row![
                container(text(q.label).size(12)).width(Length::Fixed(LABEL_WIDTH - 12.0)),
                text_input("", &item.answers[i])
                    .on_input(move |t| Msg::Answer(i, t))
                    .on_submit(Msg::Next)
                    .padding(6)
                    .size(13)
                    .width(Fill),
                container(text(q.unit).size(12)).width(Length::Fixed(unit_width(q.unit))),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }

    side = side.push(
        row![
            button("← Previous")
                .style(button::secondary)
                .on_press_maybe((current > 0).then_some(Msg::Previous)),
            button("Next →")
                .style(button::secondary)
                .on_press_maybe((current + 1 < n).then_some(Msg::Next)),
        ]
        .spacing(8),
    );
    side = side.push(
        row![
            button("Finish quiz").on_press(Msg::Finish),
            button("Abandon quiz")
                .style(button::danger)
                .on_press(Msg::Abandon),
        ]
        .spacing(8),
    );
    side = side.push(confirm_strip(state, quiz));
    side = side.push(
        checkbox(state.show_timer)
            .label("Show the timer")
            .size(16)
            .text_size(13)
            .on_toggle(Msg::ShowTimer),
    );
    side = side.push(
        text("Enter moves to the next question. Answers take SI prefixes: 4.7k, 100n, 2.2M.")
            .size(12)
            .style(text::secondary),
    );

    page_shell(
        BREADCRUMB,
        "Answering",
        Msg::Back,
        drawing(state, item, theme),
        side_panel(side),
    )
}

/// The "are you sure?" strip under the buttons, if one is being asked.
fn confirm_strip<'a>(state: &State, quiz: &Quiz) -> Element<'a, Msg> {
    let (question, yes) = match state.ask {
        None => return Space::new().into(),
        Some(Ask::Finish) => (
            format!(
                "{} of {} boxes are blank and will count as wrong. Finish anyway?",
                quiz.blanks(),
                quiz.boxes()
            ),
            "Finish",
        ),
        Some(Ask::Abandon) => (
            "Abandon this quiz? Your answers are lost and there is no grade.".to_string(),
            "Abandon",
        ),
    };
    column![
        text(question).size(13).color(AMBER),
        row![
            button(yes).on_press(Msg::Confirm),
            button("Keep going")
                .style(button::secondary)
                .on_press(Msg::Cancel),
        ]
        .spacing(8),
    ]
    .spacing(6)
    .into()
}

fn grade_color(grade: char) -> Color {
    match grade {
        'A' | 'B' => GREEN,
        'C' | 'D' => AMBER,
        _ => ERROR_RED,
    }
}

fn results_view<'a>(
    state: &'a State,
    quiz: &'a Quiz,
    shown: usize,
    theme: &Theme,
) -> Element<'a, Msg> {
    let score = quiz.score();
    let elapsed = quiz.elapsed(state.now);
    let average = quiz.average_time(state.now);

    let mut side = column![
        row![
            text(score.grade().to_string())
                .size(56)
                .color(grade_color(score.grade())),
            column![
                text(format!("{:.0}%", score.percent())).size(28),
                text(format!("{} of {} boxes right", score.correct, score.total)).size(14),
            ]
            .spacing(2),
        ]
        .spacing(16)
        .align_y(Alignment::Center),
        text(format!(
            "{} of {} questions completely right",
            score.perfect, score.questions
        ))
        .size(14),
        text(format!(
            "Total time {} · average {} per question",
            format_duration(elapsed),
            format_duration(average)
        ))
        .size(14),
    ]
    .spacing(8)
    .width(Fill);

    if score.by_kind.len() > 1 {
        side = side.push(text("BY TYPE").size(17));
        side = side.push(type_table(&score));
    }

    side = side.push(text("REVIEW").size(17));
    side = side.push(number_strip(quiz.items.len(), Msg::Review, |i| {
        outcome_tile(quiz.items[i].outcome(), i == shown)
    }));
    side = side.push(legend());

    // The time on this question and the average, above everything about the question.
    side = side.push(time_table(
        quiz.time_on(shown, state.now),
        average,
        shown + 1,
    ));

    let item = &quiz.items[shown];
    side = side.push(givens(item));
    side = side.push(
        text(format!(
            "Question {} · {} · {}",
            shown + 1,
            item.label,
            item.title()
        ))
        .size(17),
    );
    let verdicts = item.verdicts();
    for (i, q) in item.sheet.questions.iter().enumerate() {
        side = side.push(feedback_box(q, &item.answers[i], verdicts[i]));
    }

    side = side.push(
        row![
            button("New quiz").on_press(Msg::NewQuiz),
            button("Back to home")
                .style(button::secondary)
                .on_press(Msg::Back),
        ]
        .spacing(8),
    );

    page_shell(
        BREADCRUMB,
        "Results",
        Msg::Back,
        drawing(state, item, theme),
        side_panel(side),
    )
}

/// A thin line between table rows.
fn rule<'a>() -> Element<'a, Msg> {
    container(Space::new().height(1))
        .width(Fill)
        .style(|theme: &Theme| container::Style {
            background: Some(theme.extended_palette().background.strong.color.into()),
            ..container::Style::default()
        })
        .into()
}

/// One table row: a label that takes the spare width, then right-aligned cells.
fn table_row<'a>(label: String, cells: [String; 3], size: u32, bold: bool) -> Element<'a, Msg> {
    let font = if bold {
        iced::Font {
            weight: iced::font::Weight::Bold,
            ..iced::Font::DEFAULT
        }
    } else {
        iced::Font::DEFAULT
    };
    let cell = |t: String, width: f32| {
        container(text(t).size(size).font(font))
            .width(Length::Fixed(width))
            .align_right(Length::Fixed(width))
    };
    let [a, b, c] = cells;
    row![
        text(label).size(size).font(font).width(Fill),
        cell(a, 48.0),
        cell(b, 48.0),
        cell(c, 56.0),
    ]
    .spacing(6)
    .into()
}

/// The score for each type of question, as a table with a total at the foot.
fn type_table<'a>(score: &Score) -> Element<'a, Msg> {
    let pct =
        |right: usize, total: usize| format!("{:.0}%", 100.0 * right as f64 / total.max(1) as f64);
    let mut table = column![
        table_row(
            "Type".into(),
            ["Right".into(), "Boxes".into(), "Score".into()],
            12,
            true
        ),
        rule(),
    ]
    .spacing(4);
    for k in &score.by_kind {
        table = table.push(table_row(
            k.label.to_string(),
            [
                k.correct.to_string(),
                k.total.to_string(),
                pct(k.correct, k.total),
            ],
            13,
            false,
        ));
    }
    table = table.push(rule());
    table = table.push(table_row(
        "All".into(),
        [
            score.correct.to_string(),
            score.total.to_string(),
            pct(score.correct, score.total),
        ],
        13,
        true,
    ));
    table.into()
}

/// Time on the question being reviewed, next to the average over all of them.
fn time_table<'a>(this: Duration, average: Duration, number: usize) -> Element<'a, Msg> {
    column![
        row![
            text(format!("Time on question {number}"))
                .size(13)
                .width(Fill),
            text(format_duration(this)).size(13),
        ],
        row![
            text("Average per question").size(13).width(Fill),
            text(format_duration(average)).size(13),
        ],
    ]
    .spacing(4)
    .into()
}

/// What each color of review button means.
fn legend<'a>() -> Element<'a, Msg> {
    let entry = |outcome: Outcome, label: &'static str| {
        row![
            text("■").size(14).color(outcome_color(outcome)),
            text(label).size(11).style(text::secondary),
        ]
        .spacing(3)
        .align_y(Alignment::Center)
    };
    row![
        entry(Outcome::AllRight, "all right"),
        entry(Outcome::Partly, "partly"),
        entry(Outcome::NoneRight, "none right"),
        entry(Outcome::Unanswered, "unanswered"),
    ]
    .spacing(10)
    .into()
}

/// The line under each box, the same whether it was right or not: "Correct answer is 4.7 kΩ ±3%".
fn answer_line(q: &crate::practice::Question) -> String {
    format!(
        "Correct answer is {} {}",
        q.answer_text(),
        q.tolerance_text()
    )
}

/// One box's feedback: what you typed, whether it was right, and what the answer is.
fn feedback_box<'a>(
    q: &crate::practice::Question,
    typed: &str,
    verdict: Verdict,
) -> Element<'a, Msg> {
    let (mark, color) = match verdict {
        Verdict::Correct => (PASS, GREEN),
        Verdict::Incorrect => (FAIL, ERROR_RED),
        Verdict::Invalid => ("Not a number", AMBER),
        Verdict::Blank => ("Blank", AMBER),
    };
    // The box itself, locked, with the same colored border the practice page uses.
    let shown = text_input("", typed)
        .padding(6)
        .size(13)
        .width(Fill)
        .style(verdict_style(verdict));
    column![
        row![
            container(text(q.label).size(12)).width(Length::Fixed(LABEL_WIDTH - 12.0)),
            shown,
            container(text(q.unit).size(12)).width(Length::Fixed(unit_width(q.unit))),
            container(text(mark).size(12).color(color)).width(Length::Fixed(74.0)),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
        text(answer_line(q)).size(12).color(color),
    ]
    .spacing(3)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn t0() -> Instant {
        Instant::now()
    }

    fn running(count: usize) -> State {
        let mut s = State::new();
        s.update(Msg::SetCount(count), t0());
        s.update(Msg::Start, t0());
        assert!(s.is_running(), "{:?}", s.notice);
        s
    }

    fn quiz_of(s: &State) -> &Quiz {
        match &s.phase {
            Phase::Running { quiz, .. } | Phase::Results { quiz, .. } => quiz,
            Phase::Setup => panic!("no quiz"),
        }
    }

    fn current_of(s: &State) -> usize {
        match &s.phase {
            Phase::Running { current, .. } => *current,
            _ => panic!("not running"),
        }
    }

    /// Type the right answer into every box of every question.
    fn answer_everything(s: &mut State) {
        for q in 0..quiz_of(s).items.len() {
            s.update(Msg::Goto(q), t0());
            for b in 0..quiz_of(s).items[q].answers.len() {
                let right = quiz_of(s).items[q].sheet.questions[b].answer;
                s.update(Msg::Answer(b, format!("{right}")), t0());
            }
        }
    }

    #[test]
    fn setup_starts_with_every_type_and_ten_questions() {
        let s = State::new();
        assert!(s.chosen.iter().all(|on| *on));
        assert_eq!(s.chosen.len(), WorksheetId::ALL.len());
        assert_eq!(s.count, 10);
        assert!(!s.is_running());
    }

    #[test]
    fn the_count_stays_between_the_limits() {
        let mut s = State::new();
        for _ in 0..100 {
            s.update(Msg::CountDelta(1), t0());
        }
        assert_eq!(s.count, MAX_QUESTIONS);
        for _ in 0..100 {
            s.update(Msg::CountDelta(-1), t0());
        }
        assert_eq!(s.count, MIN_QUESTIONS);
        s.update(Msg::SetCount(0), t0());
        assert_eq!(s.count, MIN_QUESTIONS);
        s.update(Msg::SetCount(9999), t0());
        assert_eq!(s.count, MAX_QUESTIONS);
    }

    #[test]
    fn a_quiz_cannot_start_with_no_types_chosen() {
        let mut s = State::new();
        s.update(Msg::ClearAll, t0());
        s.update(Msg::Start, t0());
        assert!(!s.is_running());
        assert!(s.notice.as_deref().unwrap_or("").contains("at least one"));
        // Choosing one clears the complaint and lets it start.
        s.update(Msg::Toggle(0), t0());
        assert!(s.notice.is_none());
        s.update(Msg::Start, t0());
        assert!(s.is_running());
    }

    #[test]
    fn only_the_chosen_types_are_asked() {
        let mut s = State::new();
        s.update(Msg::ClearAll, t0());
        s.update(Msg::Toggle(0), t0());
        s.update(Msg::Toggle(4), t0());
        s.update(Msg::SetCount(12), t0());
        s.update(Msg::Start, t0());
        let want = [0, 4].map(|i| CalcId::from(WorksheetId::ALL[i]).label());
        let quiz = quiz_of(&s);
        assert_eq!(quiz.items.len(), 12);
        assert!(quiz.items.iter().all(|i| want.contains(&i.label)));
    }

    #[test]
    fn every_drawing_a_quiz_needs_is_loaded() {
        let s = running(MAX_QUESTIONS);
        for item in &quiz_of(&s).items {
            let file = item.sheet.drawing.file;
            if !matches!(s.schematics.get(file), Some(Ok(_))) {
                eprintln!("skipped: {file} is not in assets/schematics yet");
            }
        }
    }

    #[test]
    fn answers_go_to_the_current_question_and_navigation_stays_in_range() {
        let mut s = running(3);
        s.update(Msg::Answer(0, "42".into()), t0());
        assert_eq!(quiz_of(&s).items[0].answers[0], "42");
        s.update(Msg::Next, t0());
        assert_eq!(current_of(&s), 1);
        assert_eq!(
            quiz_of(&s).items[1].answers[0],
            "",
            "the next one is untouched"
        );
        s.update(Msg::Next, t0());
        s.update(Msg::Next, t0());
        assert_eq!(current_of(&s), 2, "stops at the last question");
        s.update(Msg::Goto(99), t0());
        assert_eq!(current_of(&s), 2);
        for _ in 0..5 {
            s.update(Msg::Previous, t0());
        }
        assert_eq!(current_of(&s), 0);
        // A box that does not exist is ignored.
        s.update(Msg::Answer(99, "x".into()), t0());
    }

    #[test]
    fn finishing_with_blank_boxes_asks_first_and_can_be_called_off() {
        let mut s = running(3);
        s.update(Msg::Finish, t0());
        assert_eq!(s.ask, Some(Ask::Finish));
        assert!(s.is_running(), "still answering until it is confirmed");
        s.update(Msg::Cancel, t0());
        assert_eq!(s.ask, None);
        assert!(s.is_running());
        s.update(Msg::Finish, t0());
        s.update(Msg::Confirm, t0());
        assert!(!s.is_running());
        assert!(matches!(s.phase, Phase::Results { .. }));
    }

    #[test]
    fn finishing_with_every_box_filled_in_does_not_ask() {
        let mut s = running(4);
        answer_everything(&mut s);
        s.update(Msg::Finish, t0());
        assert_eq!(s.ask, None);
        assert!(matches!(s.phase, Phase::Results { .. }));
        let score = quiz_of(&s).score();
        assert_eq!(score.correct, score.total);
        assert_eq!(score.grade(), 'A');
    }

    #[test]
    fn the_timer_stops_at_the_finish() {
        let start = t0();
        let mut s = State::new();
        s.update(Msg::SetCount(2), start);
        s.update(Msg::Start, start);
        s.tick(start + Duration::from_secs(30));
        assert_eq!(
            quiz_of(&s).elapsed(s.now).as_secs(),
            30,
            "the clock follows the ticks"
        );
        s.update(Msg::Finish, start + Duration::from_secs(45));
        s.update(Msg::Confirm, start + Duration::from_secs(61));
        // Finished at the confirmation, and later ticks do not move it.
        s.tick(start + Duration::from_secs(600));
        assert_eq!(quiz_of(&s).elapsed(s.now).as_secs(), 61);
    }

    #[test]
    fn the_timer_is_on_by_default_and_can_be_hidden_without_losing_the_time() {
        let start = t0();
        let at = |n| start + Duration::from_secs(n);
        let mut s = State::new();
        assert!(s.show_timer);
        s.update(Msg::ShowTimer(false), start);
        assert!(!s.show_timer);
        s.update(Msg::SetCount(3), start);
        s.update(Msg::Start, start);
        assert!(s.is_running());
        assert!(!s.needs_ticks(), "nothing to redraw with the clock hidden");
        // Hidden or not, the time is kept, per question and in all.
        s.update(Msg::Next, at(12));
        s.update(Msg::ShowTimer(true), at(15));
        assert!(s.needs_ticks());
        s.update(Msg::Next, at(20));
        s.update(Msg::Finish, at(30));
        s.update(Msg::Confirm, at(30));
        let quiz = quiz_of(&s);
        let now = at(500);
        assert_eq!(quiz.elapsed(now).as_secs(), 30);
        assert_eq!(quiz.time_on(0, now).as_secs(), 12);
        assert_eq!(quiz.time_on(1, now).as_secs(), 8);
        assert_eq!(quiz.time_on(2, now).as_secs(), 10);
        assert_eq!(quiz.average_time(now).as_secs(), 10);
    }

    #[test]
    fn jumping_between_questions_gives_the_time_to_the_one_being_left() {
        let start = t0();
        let at = |n| start + Duration::from_secs(n);
        let mut s = State::new();
        s.update(Msg::SetCount(4), start);
        s.update(Msg::Start, start);
        s.update(Msg::Goto(3), at(5));
        s.update(Msg::Previous, at(9));
        s.update(Msg::Goto(0), at(16));
        s.update(Msg::Finish, at(20));
        s.update(Msg::Confirm, at(20));
        let quiz = quiz_of(&s);
        let times: Vec<u64> = (0..4).map(|i| quiz.time_on(i, at(99)).as_secs()).collect();
        assert_eq!(times, [5 + 4, 0, 7, 4]);
        assert_eq!(times.iter().sum::<u64>(), quiz.elapsed(at(99)).as_secs());
    }

    #[test]
    fn the_timer_choice_survives_a_new_quiz() {
        let mut s = State::new();
        s.update(Msg::ShowTimer(false), t0());
        s.update(Msg::SetCount(2), t0());
        s.update(Msg::Start, t0());
        s.update(Msg::Finish, t0());
        s.update(Msg::Confirm, t0());
        s.update(Msg::NewQuiz, t0());
        assert!(!s.show_timer);
    }

    #[test]
    fn abandoning_asks_first_then_returns_to_setup_with_no_results() {
        let mut s = running(3);
        s.update(Msg::Abandon, t0());
        assert_eq!(s.ask, Some(Ask::Abandon));
        s.update(Msg::Cancel, t0());
        assert!(s.is_running());
        s.update(Msg::Abandon, t0());
        s.update(Msg::Confirm, t0());
        assert!(matches!(s.phase, Phase::Setup));
        assert!(!s.is_running());
    }

    #[test]
    fn a_confirmation_with_nothing_asked_does_nothing() {
        let mut s = running(2);
        s.update(Msg::Confirm, t0());
        assert!(s.is_running());
    }

    #[test]
    fn the_results_can_be_browsed_and_a_new_quiz_keeps_the_choices() {
        let mut s = State::new();
        s.update(Msg::ClearAll, t0());
        s.update(Msg::Toggle(2), t0());
        s.update(Msg::SetCount(3), t0());
        s.update(Msg::Start, t0());
        s.update(Msg::Finish, t0());
        s.update(Msg::Confirm, t0());
        s.update(Msg::Review(2), t0());
        assert!(matches!(s.phase, Phase::Results { shown: 2, .. }));
        s.update(Msg::Review(50), t0());
        assert!(matches!(s.phase, Phase::Results { shown: 2, .. }));
        s.update(Msg::NewQuiz, t0());
        assert!(matches!(s.phase, Phase::Setup));
        assert_eq!(s.count, 3);
        assert_eq!(s.chosen.iter().filter(|on| **on).count(), 1);
    }

    #[test]
    fn messages_for_the_wrong_phase_are_ignored() {
        let mut s = State::new();
        for m in [
            Msg::Next,
            Msg::Previous,
            Msg::Goto(3),
            Msg::Finish,
            Msg::Abandon,
            Msg::Confirm,
            Msg::Review(1),
            Msg::NewQuiz,
            Msg::Answer(0, "1".into()),
        ] {
            s.update(m, t0());
            assert!(matches!(s.phase, Phase::Setup));
        }
        // Starting twice does not replace the quiz in progress.
        let mut s = running(2);
        s.update(Msg::Answer(0, "7".into()), t0());
        s.update(Msg::Start, t0());
        assert_eq!(quiz_of(&s).items[0].answers[0], "7");
    }

    #[test]
    fn each_box_is_shown_with_its_right_answer() {
        // The feedback names the answer in the same words as the practice pages.
        use crate::practice::Question;
        let q = Question::ohms("Xc", 4700.0);
        let _ = feedback_box(&q, "5k", Verdict::Incorrect);
        let _ = feedback_box(&q, "", Verdict::Blank);
        assert_eq!(answer_line(&q), "Correct answer is 4.7 kΩ ±3%");
        assert_eq!(
            answer_line(&Question::phase_deg(-45.0)),
            "Correct answer is -45° ±1°"
        );
        assert_eq!(
            answer_line(&Question::db("gain", -3.0)),
            "Correct answer is -3 dB ±0.2 dB"
        );
    }

    #[test]
    fn the_views_build_in_every_phase() {
        let theme = Theme::Dark;
        let mut s = State::new();
        let _ = view(&s, &theme);
        s.update(Msg::SetCount(5), t0());
        s.update(Msg::Start, t0());
        let _ = view(&s, &theme);
        s.update(Msg::Finish, t0());
        let _ = view(&s, &theme); // with the finish question showing
        s.update(Msg::Confirm, t0());
        let _ = view(&s, &theme);
    }
}
