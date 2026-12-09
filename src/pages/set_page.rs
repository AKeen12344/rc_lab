//! Problem sets: a batch of problems worked one after another, opened from a CSV file or made
//! on the spot, and saved again blank (to hand out), with answers (to keep or hand in) or with
//! the answer key. The file format and all its rules live in `practice/problem_set/`; each problem
//! is drawn and graded by the same pages as single practice (`worksheet`, `color_practice_page`).
use super::worksheet_page::{Tally, GREEN};
use super::{color_practice_page, worksheet_page as worksheet};
use crate::practice::problem_set::{self, Circuit, Entry, Export, Problem};
use crate::practice::{csv, Rng};
use crate::ui::ERROR_RED;
use crate::{Message, Page};
use iced::{
    widget::{button, column, container, pick_list, row, scrollable, text, Space},
    Alignment, Element, Fill, Font, Length, Task, Theme,
};
use std::fmt;

/// Which circuits a new set draws from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Mixed,
    Only(Circuit),
}

impl Scope {
    const ALL: [Scope; 6] = [
        Self::Mixed,
        Self::Only(Circuit::Rc),
        Self::Only(Circuit::Rl),
        Self::Only(Circuit::Lcr),
        Self::Only(Circuit::Coupled),
        Self::Only(Circuit::Color),
    ];
}

impl fmt::Display for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Mixed => f.write_str("Every circuit, in turn"),
            Self::Only(c) => f.write_str(c.name()),
        }
    }
}

const COUNTS: [usize; 6] = [5, 10, 15, 20, 30, 50];

/// One entry of the jump list.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Jump {
    index: usize,
    label: String,
}

impl fmt::Display for Jump {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label)
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// For the problem on screen.
    Sheet(worksheet::Msg),
    Color(color_practice_page::Msg),
    Go(usize),
    Prev,
    Next,
    Scope(Scope),
    Count(usize),
    Make,
    Open,
    /// The file chosen in the Open window, as (name without extension, text), or `None` if the
    /// window was cancelled.
    Opened(Result<Option<(String, String)>, String>),
    Save(Export),
    /// Where the file went, or `None` if the Save window was cancelled.
    Saved(Result<Option<String>, String>),
    Close,
}

fn sheet_msg(m: worksheet::Msg) -> Message {
    Message::Set(Msg::Sheet(m))
}

fn color_msg(m: color_practice_page::Msg) -> Message {
    Message::Set(Msg::Color(m))
}

enum Ui {
    Sheet(worksheet::State),
    Color(color_practice_page::State),
}

struct Slot {
    problem: Problem,
    ui: Ui,
}

impl Slot {
    fn new(entry: Entry) -> Self {
        let ui = match entry.problem.worksheet() {
            Some(sheet) => {
                let mut s = worksheet::State::for_problem(sheet, sheet_msg);
                s.restore(&entry.answers);
                Ui::Sheet(s)
            }
            None => {
                let Problem::Color(p) = entry.problem else {
                    unreachable!("only colour problems have no worksheet")
                };
                let mut s = color_practice_page::State::for_problem(p, color_msg);
                s.restore(&entry.answers);
                Ui::Color(s)
            }
        };
        Self {
            problem: entry.problem,
            ui,
        }
    }

    fn entry(&self) -> Entry {
        let answers = match &self.ui {
            Ui::Sheet(s) => s.answers().to_vec(),
            Ui::Color(s) => s.answers(),
        };
        Entry {
            problem: self.problem,
            answers,
        }
    }

    fn tally(&self) -> Tally {
        match &self.ui {
            Ui::Sheet(s) => s.tally(),
            Ui::Color(s) => s.tally(),
        }
    }
}

/// What the last Open, Make or Save did, shown above the problem.
struct Status {
    headline: String,
    lines: Vec<String>,
    error: bool,
}

pub struct State {
    slots: Vec<Slot>,
    current: usize,
    /// The file's name without its extension, to suggest names when saving.
    name: String,
    scope: Scope,
    count: usize,
    rng: Rng,
    status: Option<Status>,
}

/// Longest list of notes or problems shown; the rest are counted.
const SHOWN: usize = 10;

impl State {
    pub fn new() -> Self {
        Self {
            slots: Vec::new(),
            current: 0,
            name: "problem-set".into(),
            scope: Scope::Mixed,
            count: 10,
            rng: Rng::from_clock(),
            status: None,
        }
    }

    fn load(&mut self, entries: Vec<Entry>, name: &str) {
        self.slots = entries.into_iter().map(Slot::new).collect();
        self.current = 0;
        self.name = name.to_owned();
    }

    fn entries(&self) -> Vec<Entry> {
        self.slots.iter().map(Slot::entry).collect()
    }

    fn say(&mut self, headline: String, lines: Vec<String>, error: bool) {
        let more = lines.len().saturating_sub(SHOWN);
        let mut lines: Vec<String> = lines.into_iter().take(SHOWN).collect();
        if more > 0 {
            lines.push(format!("…and {more} more."));
        }
        self.status = Some(Status {
            headline,
            lines,
            error,
        });
    }

    pub fn update(&mut self, msg: Msg) -> Task<Message> {
        match msg {
            Msg::Sheet(m) => {
                if let Some(Slot {
                    ui: Ui::Sheet(s), ..
                }) = self.slots.get_mut(self.current)
                {
                    s.update(m);
                }
            }
            Msg::Color(m) => {
                if let Some(Slot {
                    ui: Ui::Color(s), ..
                }) = self.slots.get_mut(self.current)
                {
                    s.update(m);
                }
            }
            Msg::Go(i) => self.current = i.min(self.slots.len().saturating_sub(1)),
            Msg::Prev => self.current = self.current.saturating_sub(1),
            Msg::Next => self.current = (self.current + 1).min(self.slots.len().saturating_sub(1)),
            Msg::Scope(scope) => self.scope = scope,
            Msg::Count(n) => self.count = n,
            Msg::Make => {
                let only = match self.scope {
                    Scope::Mixed => None,
                    Scope::Only(c) => Some(c),
                };
                let entries = problem_set::generate(only, self.count, &mut self.rng);
                let n = entries.len();
                self.load(entries, "problem-set");
                self.say(format!("Made {n} new problems."), vec![], false);
            }
            Msg::Open => {
                return Task::perform(open_dialog(), |r| Message::Set(Msg::Opened(r)));
            }
            Msg::Opened(Ok(None)) | Msg::Saved(Ok(None)) => {}
            Msg::Opened(Err(e)) => self.say("The file could not be opened.".into(), vec![e], true),
            Msg::Opened(Ok(Some((name, text)))) => match problem_set::import(&text) {
                Ok(done) => {
                    let n = done.entries.len();
                    let notes: Vec<String> = done.warnings.iter().map(|w| w.to_string()).collect();
                    self.load(done.entries, &name);
                    let headline = match notes.len() {
                        0 => format!("Opened {n} problems from {name}."),
                        k => format!("Opened {n} problems from {name}, skipping {k} things:"),
                    };
                    self.say(headline, notes, false);
                }
                Err(issues) => {
                    let lines: Vec<String> = issues.iter().map(|i| i.to_string()).collect();
                    let headline = format!("{name} can't be opened yet. Please fix these first:");
                    self.say(headline, lines, true);
                }
            },
            Msg::Save(opts) => {
                if self.slots.is_empty() {
                    return Task::none();
                }
                let suffix = match (opts.answers, opts.key) {
                    (_, true) => "-key",
                    (true, _) => "-answers",
                    _ => "-to-solve",
                };
                let file = format!("{}{suffix}.csv", self.name.trim_end_matches(suffix));
                let text = problem_set::export(&self.entries(), opts);
                return Task::perform(save_dialog(file, text), |r| Message::Set(Msg::Saved(r)));
            }
            Msg::Saved(Ok(Some(path))) => self.say(format!("Saved to {path}."), vec![], false),
            Msg::Saved(Err(e)) => self.say("The file could not be saved.".into(), vec![e], true),
            Msg::Close => {
                self.slots.clear();
                self.current = 0;
                self.status = None;
            }
        }
        Task::none()
    }
}

// ---------------------------------------------------------------------------
// File windows
// ---------------------------------------------------------------------------

async fn open_dialog() -> Result<Option<(String, String)>, String> {
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_title("Open a problem set")
        .add_filter("Problem sets (CSV)", &["csv", "txt"])
        .pick_file()
        .await
    else {
        return Ok(None);
    };
    let name = file.file_name();
    let stem = name
        .rsplit_once('.')
        .map_or(name.as_str(), |(stem, _)| stem)
        .to_owned();
    Ok(Some((stem, csv::decode(&file.read().await))))
}

async fn save_dialog(file_name: String, text: String) -> Result<Option<String>, String> {
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_title("Save the problem set")
        .set_file_name(file_name)
        .add_filter("CSV (opens in Excel)", &["csv"])
        .save_file()
        .await
    else {
        return Ok(None);
    };
    file.write(text.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    Ok(Some(file.path().display().to_string()))
}

// ---------------------------------------------------------------------------
// View
// ---------------------------------------------------------------------------

fn status_view<'a>(status: &'a Status) -> Element<'a, Message> {
    let color = if status.error { ERROR_RED } else { GREEN };
    let mut c = column![text(&status.headline).size(13).color(color)].spacing(3);
    for line in &status.lines {
        c = c.push(text(line).size(12));
    }
    c.into()
}

const EXAMPLE: &str = "Problem,Circuit,Item,Given,Unit\n\
1,RC,Filter,Low-pass,\n\
1,RC,R,4.7,kΩ\n\
1,RC,C,100,nF\n\
1,RC,Vin (RMS),5,V\n\
1,RC,Frequency,1.2,kHz";

fn setup_view<'a>(state: &'a State) -> Element<'a, Message> {
    let secondary = |s: &'static str| text(s).size(13).style(text::secondary);
    let mut c = column![
        text("RC FILTER LAB / PRACTICE / SETS").size(18),
        text("Problem sets").size(30),
        secondary("Work a batch of problems, or save one to hand out or to keep your answers."),
        Space::new().height(6),
        text("Open a set").size(17),
        row![
            button("Open a file…").on_press(Message::Set(Msg::Open)),
            secondary("A CSV saved from here, or one you wrote in Excel."),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
        Space::new().height(6),
        text("Make a new set").size(17),
        row![
            pick_list(Scope::ALL, Some(state.scope), |s| Message::Set(Msg::Scope(
                s
            )))
            .width(Length::Fixed(200.0)),
            pick_list(COUNTS, Some(state.count), |n| Message::Set(Msg::Count(n)))
                .width(Length::Fixed(70.0)),
            text("problems").size(13),
            button("Make").on_press(Message::Set(Msg::Make)),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    ]
    .spacing(8)
    .width(Length::Fixed(620.0));
    if let Some(status) = &state.status {
        c = c.push(Space::new().height(4)).push(status_view(status));
    }
    c = c
        .push(Space::new().height(6))
        .push(text("What a file looks like").size(17))
        .push(secondary(
            "One row per line. Give the circuit's values and the program works out the questions. \
             Save a blank set, fill the Your answer column in Excel, and open it again to see it graded.",
        ))
        .push(container(text(EXAMPLE).font(Font::MONOSPACE).size(12)).padding(8).style(container::rounded_box))
        .push(Space::new().height(6))
        .push(button("Back").style(button::secondary).on_press(Message::Navigate(Page::PracticeMenu)));

    container(scrollable(container(c).padding(24).center_x(Fill)))
        .width(Fill)
        .height(Fill)
        .into()
}

fn nav<'a>(state: &'a State) -> Element<'a, Message> {
    let n = state.slots.len();
    let jumps: Vec<Jump> = state
        .slots
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let t = s.tally();
            let progress = if t.graded == 0 {
                String::new()
            } else {
                format!(" · {}/{}", t.correct, t.total)
            };
            Jump {
                index: i,
                label: format!("{} · {}{progress}", i + 1, s.problem.circuit().name()),
            }
        })
        .collect();
    let here = jumps[state.current].clone();

    let all = state
        .slots
        .iter()
        .map(Slot::tally)
        .fold(Tally::default(), |a, t| Tally {
            correct: a.correct + t.correct,
            graded: a.graded + t.graded,
            total: a.total + t.total,
        });

    let mut c = column![
        row![
            button("◀")
                .style(button::secondary)
                .on_press_maybe((state.current > 0).then_some(Message::Set(Msg::Prev))),
            pick_list(jumps, Some(here), |j| Message::Set(Msg::Go(j.index))).width(Fill),
            button("▶")
                .style(button::secondary)
                .on_press_maybe((state.current + 1 < n).then_some(Message::Set(Msg::Next))),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
        text(format!(
            "Problem {} of {n}  ·  {} of {} boxes checked, {} right",
            state.current + 1,
            all.graded,
            all.total,
            all.correct
        ))
        .size(12)
        .style(text::secondary),
    ]
    .spacing(6);
    if let Some(status) = &state.status {
        c = c.push(status_view(status));
    }
    c.into()
}

fn controls<'a>(state: &'a State) -> Element<'a, Message> {
    let check = match &state.slots[state.current].ui {
        Ui::Sheet(_) => Message::Set(Msg::Sheet(worksheet::Msg::Check)),
        Ui::Color(_) => Message::Set(Msg::Color(color_practice_page::Msg::Check)),
    };
    let small = |label: &'static str, opts: Export| {
        button(text(label).size(12))
            .style(button::secondary)
            .on_press(Message::Set(Msg::Save(opts)))
    };
    column![
        row![
            button("Check answers").on_press(check),
            button("Close set")
                .style(button::secondary)
                .on_press(Message::Set(Msg::Close)),
            button("Back")
                .style(button::secondary)
                .on_press(Message::Navigate(Page::PracticeMenu)),
        ]
        .spacing(8),
        text("Save this set as a CSV file:")
            .size(12)
            .style(text::secondary),
        row![
            small("To solve", Export::BLANK),
            small("With my answers", Export::WITH_ANSWERS),
            small("Answer key", Export::KEY),
        ]
        .spacing(6),
    ]
    .spacing(8)
    .into()
}

pub fn view<'a>(state: &'a State, theme: &Theme) -> Element<'a, Message> {
    let Some(slot) = state.slots.get(state.current) else {
        return setup_view(state);
    };
    let (top, bottom) = (Some(nav(state)), Some(controls(state)));
    match &slot.ui {
        Ui::Sheet(s) => worksheet::view_with(s, theme, top, bottom),
        Ui::Color(s) => color_practice_page::view_with(s, top, bottom),
    }
}

#[cfg(test)]
#[allow(unused_must_use)] // the tests call `update` and ignore the file-window Task
mod tests {
    use super::*;
    use crate::practice::problem_set::Kind;

    fn made(n: usize, scope: Scope) -> State {
        let mut s = State::new();
        s.rng = Rng::from_seed(77);
        s.update(Msg::Scope(scope));
        s.update(Msg::Count(n));
        s.update(Msg::Make);
        s
    }

    fn type_into(s: &mut State, text: &str) {
        s.update(Msg::Sheet(worksheet::Msg::Answer(0, text.into())));
        s.update(Msg::Sheet(worksheet::Msg::Submit(0)));
    }

    #[test]
    fn making_a_set_fills_it_and_says_so() {
        let s = made(10, Scope::Mixed);
        assert_eq!(s.slots.len(), 10);
        assert_eq!(s.current, 0);
        assert!(s.status.as_ref().unwrap().headline.contains("10"));
        let only = made(5, Scope::Only(Circuit::Color));
        assert!(only.slots.iter().all(|s| matches!(s.ui, Ui::Color(_))));
    }

    #[test]
    fn navigation_stays_inside_the_set() {
        let mut s = made(3, Scope::Only(Circuit::Rc));
        s.update(Msg::Prev);
        assert_eq!(s.current, 0);
        s.update(Msg::Next);
        s.update(Msg::Next);
        s.update(Msg::Next);
        assert_eq!(s.current, 2);
        s.update(Msg::Go(0));
        assert_eq!(s.current, 0);
        s.update(Msg::Go(99));
        assert_eq!(s.current, 2);
    }

    #[test]
    fn each_problem_keeps_its_own_answers_while_you_move_around() {
        let mut s = made(3, Scope::Only(Circuit::Rc));
        type_into(&mut s, "123");
        s.update(Msg::Next);
        assert!(s.entries()[1].answers[0].is_empty());
        type_into(&mut s, "456");
        s.update(Msg::Go(0));
        let e = s.entries();
        assert_eq!(e[0].answers[0], "123");
        assert_eq!(e[1].answers[0], "456");
        assert_eq!(s.slots[0].tally().graded, 1);
    }

    #[test]
    fn messages_for_the_wrong_kind_of_page_are_ignored() {
        let mut s = made(1, Scope::Only(Circuit::Rc));
        s.update(Msg::Color(color_practice_page::Msg::Answer(0, "5".into())));
        assert!(s.entries()[0].answers.iter().all(String::is_empty));
        let mut s = made(1, Scope::Only(Circuit::Color));
        s.update(Msg::Sheet(worksheet::Msg::Answer(0, "5".into())));
        assert!(s.entries()[0].answers.iter().all(String::is_empty));
    }

    #[test]
    fn a_saved_file_opens_with_every_answer_and_mark_back() {
        let mut s = made(10, Scope::Mixed);
        // Answer the first box of every problem rightly (numbers) or by colour name.
        for i in 0..10 {
            s.update(Msg::Go(i));
            let line = s.slots[i].problem.lines().remove(0);
            match s.slots[i].ui {
                Ui::Sheet(_) => type_into(&mut s, &line.key()),
                Ui::Color(_) => {
                    let _ = s.update(Msg::Color(color_practice_page::Msg::Answer(0, line.key())));
                }
            }
            if matches!(s.slots[i].ui, Ui::Color(_)) {
                s.update(Msg::Color(color_practice_page::Msg::Submit(0)));
            }
        }
        let text = problem_set::export(&s.entries(), Export::WITH_ANSWERS);
        assert_eq!(text.matches(",correct").count(), 10);

        let mut t = State::new();
        t.update(Msg::Opened(Ok(Some(("week3".into(), text)))));
        assert_eq!(t.slots.len(), 10);
        assert_eq!(t.name, "week3");
        for slot in &t.slots {
            assert_eq!(slot.tally().correct, 1);
            assert_eq!(slot.tally().graded, 1);
        }
        assert!(t
            .status
            .as_ref()
            .unwrap()
            .headline
            .contains("Opened 10 problems from week3"));
        assert!(!t.status.as_ref().unwrap().error);
    }

    #[test]
    fn colour_answers_are_restored_into_the_pickers() {
        let mut s = made(1, Scope::Only(Circuit::Color));
        let lines = s.slots[0].problem.lines();
        let right = lines[4].key(); // band 1 of the resistor to build
        s.update(Msg::Color(color_practice_page::Msg::Answer(0, "1".into())));
        s.update(Msg::Color(color_practice_page::Msg::Submit(0)));
        for i in 1..4 {
            s.update(Msg::Color(color_practice_page::Msg::Answer(i, "1".into())));
            s.update(Msg::Color(color_practice_page::Msg::Submit(i)));
        }
        let Kind::Band(c) = lines[4].kind else {
            panic!()
        };
        s.update(Msg::Color(color_practice_page::Msg::Pick(0, c)));
        let e = s.entries();
        assert_eq!(e[0].answers[4], right);
        let mut t = State::new();
        t.update(Msg::Opened(Ok(Some((
            "c".into(),
            problem_set::export(&e, Export::WITH_ANSWERS),
        )))));
        assert_eq!(t.entries()[0].answers, e[0].answers);
        assert_eq!(t.slots[0].tally().correct, 1);
    }

    #[test]
    fn a_bad_file_leaves_the_current_set_alone_and_lists_every_problem() {
        let mut s = made(4, Scope::Only(Circuit::Rl));
        s.update(Msg::Go(2));
        let bad = "Problem,Circuit,Item,Given\n1,RC,R,abc\n2,ZZ,R,1\n";
        s.update(Msg::Opened(Ok(Some(("oops".into(), bad.into())))));
        assert_eq!(s.slots.len(), 4);
        assert_eq!(s.current, 2);
        let st = s.status.as_ref().unwrap();
        assert!(st.error && st.headline.contains("oops"));
        assert!(st.lines.len() >= 3, "{:?}", st.lines);
    }

    #[test]
    fn long_problem_lists_are_cut_short_and_counted() {
        let mut s = State::new();
        let mut text = String::from("Problem,Circuit,Item,Given\n");
        for n in 0..40 {
            text.push_str(&format!("{n},QQ,R,1\n"));
        }
        s.update(Msg::Opened(Ok(Some(("many".into(), text)))));
        let st = s.status.unwrap();
        assert_eq!(st.lines.len(), SHOWN + 1);
        assert!(st.lines.last().unwrap().contains("30 more"));
    }

    #[test]
    fn cancelling_a_window_changes_nothing_and_close_empties_the_set() {
        let mut s = made(2, Scope::Mixed);
        s.update(Msg::Opened(Ok(None)));
        s.update(Msg::Saved(Ok(None)));
        assert_eq!(s.slots.len(), 2);
        s.update(Msg::Saved(Ok(Some("C:\\x\\a.csv".into()))));
        assert!(s.status.as_ref().unwrap().headline.contains("a.csv"));
        s.update(Msg::Close);
        assert!(s.slots.is_empty() && s.status.is_none());
        // With nothing loaded there is nothing to save or navigate.
        s.update(Msg::Next);
        s.update(Msg::Go(3));
        assert_eq!(s.current, 0);
    }
}
