//! Quiz mode: a batch of practice-style questions with no feedback until the end.
//!
//! One quiz question is one answered section of a generated practice worksheet: the same
//! circuit, the same givens and the same answer boxes as the practice pages, minus the grids
//! (a grid is a drill of a dozen boxes, too long to be one question). The questions are asked
//! in a shuffled order, spread evenly over the kinds the person chose. Nothing is graded until
//! the quiz is finished; then every box gets a verdict, the quiz a score and a letter grade,
//! and the clock stops.
//!
//! Pure logic: no Iced and no file dialogs. The page lives in `pages/quiz_page.rs`.
use super::*;
use std::time::{Duration, Instant};

pub const MIN_QUESTIONS: usize = 1;
pub const MAX_QUESTIONS: usize = 50;
pub const DEFAULT_QUESTIONS: usize = 10;

/// A kind of question the quiz can draw from: a practice worksheet.
#[derive(Clone, Copy)]
pub struct Kind {
    pub label: &'static str,
    pub generator: Generator,
}

/// One quiz question: a single section of a generated worksheet, and what was typed into it.
#[derive(Debug, Clone)]
pub struct Item {
    pub label: &'static str,
    /// The worksheet cut down to its one answered section.
    pub sheet: Worksheet,
    /// One entry per `sheet.questions`, as typed.
    pub answers: Vec<String>,
}

/// How a question went, for the review buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Every box right.
    AllRight,
    /// Some boxes right, some not.
    Partly,
    /// Something was answered, and none of it was right.
    NoneRight,
    /// Every box was left blank.
    Unanswered,
}

impl Item {
    /// A question left completely blank is `Unanswered`, whatever else is true of it; after
    /// that it is all, some or none of the boxes right.
    pub fn outcome(&self) -> Outcome {
        let verdicts = self.verdicts();
        let right = verdicts.iter().filter(|v| **v == Verdict::Correct).count();
        if self.blanks() == self.answers.len() {
            Outcome::Unanswered
        } else if right == verdicts.len() {
            Outcome::AllRight
        } else if right == 0 {
            Outcome::NoneRight
        } else {
            Outcome::Partly
        }
    }

    pub fn verdicts(&self) -> Vec<Verdict> {
        self.sheet
            .questions
            .iter()
            .zip(&self.answers)
            .map(|(q, a)| q.grade(a))
            .collect()
    }

    /// Boxes with nothing in them.
    pub fn blanks(&self) -> usize {
        self.answers.iter().filter(|a| a.trim().is_empty()).count()
    }

    /// The title of the one section, which names what is being asked.
    pub fn title(&self) -> &str {
        self.sheet.sections.first().map_or("", |s| s.title.as_str())
    }
}

/// `sheet` with only section `n` kept, its questions renumbered from zero. Everything else
/// (the drawing, the givens) stays, so the question reads as it does on the practice page.
fn single_section(sheet: &Worksheet, n: usize) -> Worksheet {
    let section = &sheet.sections[n];
    let Body::Rows(old) = &section.body else {
        unreachable!("only row sections are asked in a quiz");
    };
    Worksheet {
        sections: vec![Section {
            title: section.title.clone(),
            // A quiz gives no hints on how to work a question out.
            hint: None,
            body: Body::Rows((0..old.len()).collect()),
        }],
        questions: old.iter().map(|&i| sheet.questions[i]).collect(),
        ..sheet.clone()
    }
}

/// The sections of `sheet` a quiz can ask: the ones with one box per line.
fn row_sections(sheet: &Worksheet) -> Vec<usize> {
    sheet
        .sections
        .iter()
        .enumerate()
        .filter(|(_, s)| matches!(s.body, Body::Rows(_)))
        .map(|(i, _)| i)
        .collect()
}

#[derive(Debug, Clone)]
pub struct Quiz {
    pub items: Vec<Item>,
    started: Instant,
    ended: Option<Instant>,
    /// Time already spent on each question, from visits that are over.
    spent: Vec<Duration>,
    /// The question on screen and when it came up; `None` once the quiz is finished.
    viewing: Option<(usize, Instant)>,
}

impl Quiz {
    /// `count` questions drawn from `kinds`, evenly and in a random order.
    pub fn new(kinds: &[Kind], count: usize, rng: &mut Rng, now: Instant) -> Result<Self, String> {
        if kinds.is_empty() {
            return Err("Choose at least one type of question.".into());
        }
        let count = count.clamp(MIN_QUESTIONS, MAX_QUESTIONS);

        // Every kind comes up about equally often, starting from a random one.
        let first = rng.below(kinds.len());
        let mut order: Vec<usize> = (0..count).map(|i| (first + i) % kinds.len()).collect();
        // Fisher-Yates.
        for i in (1..order.len()).rev() {
            order.swap(i, rng.below(i + 1));
        }

        let items = order
            .into_iter()
            .map(|kind| {
                // Every worksheet has at least one row section; the retry is belt and braces.
                let (sheet, sections) = (0..20)
                    .map(|_| (kinds[kind].generator)(rng))
                    .map(|s| {
                        let rows = row_sections(&s);
                        (s, rows)
                    })
                    .find(|(_, rows)| !rows.is_empty())
                    .ok_or_else(|| format!("{} has no question to ask.", kinds[kind].label))?;
                let section = sections[rng.below(sections.len())];
                let sheet = single_section(&sheet, section);
                Ok(Item {
                    label: kinds[kind].label,
                    answers: vec![String::new(); sheet.questions.len()],
                    sheet,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;

        Ok(Self {
            spent: vec![Duration::ZERO; items.len()],
            items,
            started: now,
            ended: None,
            // The first question is on screen from the start.
            viewing: Some((0, now)),
        })
    }

    #[cfg(test)]
    pub fn is_finished(&self) -> bool {
        self.ended.is_some()
    }

    /// Move to question `index`: the time since the last move goes to the question that was
    /// on screen. Going to the question already shown just banks its time so far. Ignored once
    /// the quiz is finished, and an index past the end goes to the last question.
    pub fn visit(&mut self, index: usize, now: Instant) {
        let Some((shown, since)) = self.viewing else {
            return;
        };
        self.spent[shown] += now.saturating_duration_since(since);
        self.viewing = Some((index.min(self.items.len() - 1), now));
    }

    /// Stop the clock, and bank the time on the question that was on screen. A second call
    /// changes nothing, so the times are the first finish's.
    pub fn finish(&mut self, now: Instant) {
        if self.ended.is_some() {
            return;
        }
        if let Some((shown, since)) = self.viewing.take() {
            self.spent[shown] += now.saturating_duration_since(since);
        }
        self.ended = Some(now);
    }

    /// Time spent on question `index` so far, over all the times it was on screen. It keeps
    /// growing while the question is shown, and stops at the finish.
    pub fn time_on(&self, index: usize, now: Instant) -> Duration {
        let live = match self.viewing {
            Some((shown, since)) if shown == index => now.saturating_duration_since(since),
            _ => Duration::ZERO,
        };
        self.spent.get(index).copied().unwrap_or_default() + live
    }

    /// The mean of the times spent on each question.
    pub fn average_time(&self, now: Instant) -> Duration {
        let total: Duration = (0..self.items.len()).map(|i| self.time_on(i, now)).sum();
        total / self.items.len().max(1) as u32
    }

    /// Time on the clock: running until the quiz is finished, then frozen.
    pub fn elapsed(&self, now: Instant) -> Duration {
        self.ended
            .unwrap_or(now)
            .saturating_duration_since(self.started)
    }

    /// Boxes with nothing in them, over the whole quiz.
    pub fn blanks(&self) -> usize {
        self.items.iter().map(Item::blanks).sum()
    }

    /// Every box in the quiz.
    pub fn boxes(&self) -> usize {
        self.items.iter().map(|i| i.answers.len()).sum()
    }

    pub fn score(&self) -> Score {
        let mut by_kind: Vec<KindScore> = Vec::new();
        let (mut correct, mut total, mut perfect) = (0, 0, 0);
        for item in &self.items {
            let verdicts = item.verdicts();
            let right = verdicts.iter().filter(|v| **v == Verdict::Correct).count();
            correct += right;
            total += verdicts.len();
            perfect += usize::from(right == verdicts.len());
            match by_kind.iter_mut().find(|k| k.label == item.label) {
                Some(k) => {
                    k.correct += right;
                    k.total += verdicts.len();
                }
                None => by_kind.push(KindScore {
                    label: item.label,
                    correct: right,
                    total: verdicts.len(),
                }),
            }
        }
        Score {
            correct,
            total,
            perfect,
            questions: self.items.len(),
            by_kind,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KindScore {
    pub label: &'static str,
    pub correct: usize,
    pub total: usize,
}

/// How the quiz went. Every box counts the same, so a question with four boxes is worth four
/// times one with a single box, and a half-right question earns half.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Score {
    pub correct: usize,
    pub total: usize,
    /// Questions with every box right.
    pub perfect: usize,
    pub questions: usize,
    pub by_kind: Vec<KindScore>,
}

impl Score {
    pub fn percent(&self) -> f64 {
        if self.total == 0 {
            0.0
        } else {
            100.0 * self.correct as f64 / self.total as f64
        }
    }

    /// A on 90 and up, then B, C and D at 80, 70 and 60.
    pub fn grade(&self) -> char {
        match self.percent() {
            p if p >= 90.0 => 'A',
            p if p >= 80.0 => 'B',
            p if p >= 70.0 => 'C',
            p if p >= 60.0 => 'D',
            _ => 'F',
        }
    }
}

/// "04:07", or "1:02:09" from an hour up.
pub fn format_duration(d: Duration) -> String {
    let secs = d.as_secs();
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::super::WorksheetId;
    use super::*;
    use std::collections::HashSet;

    /// Every worksheet the practice pages have.
    fn kinds() -> Vec<Kind> {
        WorksheetId::ALL
            .iter()
            .map(|id| Kind {
                label: id.name(),
                generator: id.generator(),
            })
            .collect()
    }

    fn quiz(count: usize, seed: u64) -> Quiz {
        Quiz::new(&kinds(), count, &mut Rng::from_seed(seed), Instant::now()).unwrap()
    }

    /// Type every box's right answer, exactly.
    fn answer_all_right(q: &mut Quiz) {
        for item in &mut q.items {
            item.answers = item
                .sheet
                .questions
                .iter()
                .map(|question| format!("{}", question.answer))
                .collect();
        }
    }

    #[test]
    fn a_quiz_has_the_number_of_questions_asked_for() {
        for n in [1, 5, 10, 33, MAX_QUESTIONS] {
            assert_eq!(quiz(n, 3).items.len(), n);
        }
        // Out of range counts are pulled in, not refused.
        assert_eq!(quiz(0, 3).items.len(), MIN_QUESTIONS);
        assert_eq!(quiz(500, 3).items.len(), MAX_QUESTIONS);
    }

    #[test]
    fn nothing_to_choose_from_is_an_error() {
        let err = Quiz::new(&[], 5, &mut Rng::from_seed(1), Instant::now()).unwrap_err();
        assert!(err.contains("at least one"), "{err}");
    }

    #[test]
    fn every_chosen_kind_comes_up_and_no_other() {
        let all = kinds();
        // Three kinds, ten questions: each appears three or four times.
        let chosen = vec![all[0], all[4], all[7]];
        let q = Quiz::new(&chosen, 10, &mut Rng::from_seed(9), Instant::now()).unwrap();
        for kind in &chosen {
            let n = q.items.iter().filter(|i| i.label == kind.label).count();
            assert!((3..=4).contains(&n), "{} came up {n} times", kind.label);
        }
        let labels: HashSet<&str> = q.items.iter().map(|i| i.label).collect();
        let expected: HashSet<&str> = chosen.iter().map(|k| k.label).collect();
        assert_eq!(labels, expected);
    }

    #[test]
    fn the_order_is_shuffled() {
        // 30 questions over 3 kinds in a fixed cycle would repeat with period 3.
        let all = kinds();
        let chosen = vec![all[0], all[1], all[2]];
        let q = Quiz::new(&chosen, 30, &mut Rng::from_seed(4), Instant::now()).unwrap();
        let kinds_in_order: Vec<usize> = q
            .items
            .iter()
            .filter_map(|i| chosen.iter().position(|k| k.label == i.label))
            .collect();
        let cyclic = kinds_in_order.windows(2).all(|w| (w[0] + 1) % 3 == w[1]);
        assert!(!cyclic, "{kinds_in_order:?}");
    }

    #[test]
    fn a_question_is_one_row_section_of_a_worksheet() {
        for seed in 0..20 {
            for item in quiz(20, seed).items {
                assert_eq!(item.sheet.sections.len(), 1);
                let Body::Rows(rows) = &item.sheet.sections[0].body else {
                    panic!("{}: a grid was asked", item.label);
                };
                // Renumbered from zero, and every question is in it exactly once.
                assert_eq!(rows, &(0..item.sheet.questions.len()).collect::<Vec<_>>());
                assert!(!item.sheet.questions.is_empty());
                assert_eq!(item.answers.len(), item.sheet.questions.len());
                // What a question needs to be read is still there.
                assert!(!item.sheet.given.is_empty());
                assert!(!item.title().is_empty());
            }
        }
    }

    #[test]
    fn cutting_a_section_keeps_its_questions_and_their_answers() {
        let mut rng = Rng::from_seed(11);
        for generate in WorksheetId::ALL.iter().map(|id| id.generator()) {
            let sheet = generate(&mut rng);
            for n in row_sections(&sheet) {
                let cut = single_section(&sheet, n);
                let Body::Rows(old) = &sheet.sections[n].body else {
                    unreachable!()
                };
                assert_eq!(cut.questions.len(), old.len());
                for (new, &i) in cut.questions.iter().zip(old) {
                    assert_eq!(new.label, sheet.questions[i].label);
                    assert_eq!(new.answer, sheet.questions[i].answer);
                }
                assert_eq!(cut.drawing.file, sheet.drawing.file);
                assert_eq!(cut.given, sheet.given);
            }
        }
    }

    #[test]
    fn exact_answers_score_full_marks() {
        let mut q = quiz(12, 5);
        answer_all_right(&mut q);
        let s = q.score();
        assert_eq!(s.correct, s.total);
        assert_eq!((s.perfect, s.questions), (12, 12));
        assert_eq!(s.percent(), 100.0);
        assert_eq!(s.grade(), 'A');
        assert_eq!(q.blanks(), 0);
    }

    #[test]
    fn a_blank_quiz_scores_zero() {
        let q = quiz(8, 5);
        let s = q.score();
        assert_eq!((s.correct, s.perfect), (0, 0));
        assert_eq!(s.percent(), 0.0);
        assert_eq!(s.grade(), 'F');
        assert_eq!(q.blanks(), q.boxes());
        assert!(q.boxes() >= 8);
    }

    #[test]
    fn partial_credit_is_per_box() {
        let mut q = quiz(1, 8);
        answer_all_right(&mut q);
        let boxes = q.items[0].answers.len();
        // One wrong box: the question is not perfect, the rest still count.
        // No answer is negative and this large; a small number could be a real time constant.
        q.items[0].answers[0] = "-123456789".into();
        let s = q.score();
        assert_eq!(s.total, boxes);
        assert_eq!(s.correct, boxes - 1);
        assert_eq!(s.perfect, 0);
    }

    #[test]
    fn a_word_in_a_box_is_wrong_not_a_crash() {
        let mut q = quiz(1, 2);
        q.items[0].answers[0] = "lots".into();
        assert_eq!(q.items[0].verdicts()[0], Verdict::Invalid);
        assert_eq!(q.score().correct, 0);
    }

    #[test]
    fn the_breakdown_by_kind_adds_up_to_the_total() {
        let mut q = quiz(20, 6);
        answer_all_right(&mut q);
        let s = q.score();
        assert_eq!(s.by_kind.iter().map(|k| k.total).sum::<usize>(), s.total);
        assert_eq!(
            s.by_kind.iter().map(|k| k.correct).sum::<usize>(),
            s.correct
        );
        let labels: HashSet<&str> = s.by_kind.iter().map(|k| k.label).collect();
        assert_eq!(labels.len(), s.by_kind.len(), "a kind is listed once");
    }

    #[test]
    fn letter_grades_change_at_90_80_70_and_60_percent() {
        let score = |correct| Score {
            correct,
            total: 100,
            perfect: 0,
            questions: 1,
            by_kind: vec![],
        };
        let grades: Vec<char> = [100, 90, 89, 80, 79, 70, 69, 60, 59, 0]
            .into_iter()
            .map(|c| score(c).grade())
            .collect();
        assert_eq!(grades, ['A', 'A', 'B', 'B', 'C', 'C', 'D', 'D', 'F', 'F']);
        // Nothing asked is not a pass.
        assert_eq!(score(0).percent(), 0.0);
        assert_eq!(
            Score {
                total: 0,
                ..score(0)
            }
            .grade(),
            'F'
        );
    }

    #[test]
    fn the_clock_runs_until_the_quiz_is_finished_and_then_stops() {
        let t0 = Instant::now();
        let mut q = Quiz::new(&kinds(), 3, &mut Rng::from_seed(1), t0).unwrap();
        assert!(!q.is_finished());
        assert_eq!(q.elapsed(t0 + Duration::from_secs(65)).as_secs(), 65);
        // A clock that reads before the start does not underflow.
        if let Some(before) = t0.checked_sub(Duration::from_secs(1)) {
            assert_eq!(q.elapsed(before).as_secs(), 0);
        }
        q.finish(t0 + Duration::from_secs(90));
        assert!(q.is_finished());
        // Frozen at the moment of finishing, however late it is asked.
        assert_eq!(q.elapsed(t0 + Duration::from_secs(500)).as_secs(), 90);
        // Finishing again does not move it.
        q.finish(t0 + Duration::from_secs(200));
        assert_eq!(q.elapsed(t0 + Duration::from_secs(500)).as_secs(), 90);
    }

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    /// A question with `n` boxes, answered by `typed(box)`: `Some(right)` fills in the right
    /// answer (`true`) or a wrong one, and `None` leaves it blank.
    fn outcome_of(typed: &[Option<bool>]) -> Outcome {
        let mut item = quiz(1, 3).items.remove(0);
        // As many boxes as asked for, each with the first question's answer.
        let first = item.sheet.questions[0];
        item.sheet.questions = vec![first; typed.len()];
        let right = first.answer;
        item.answers = typed
            .iter()
            .map(|t| match t {
                Some(true) => format!("{right}"),
                Some(false) => format!("{}", right * 100.0 + 1.0),
                None => String::new(),
            })
            .collect();
        item.outcome()
    }

    #[test]
    fn a_question_carries_no_hint_on_how_to_work_it_out() {
        for seed in 0..20 {
            for item in quiz(20, seed).items {
                assert!(
                    item.sheet.sections.iter().all(|s| s.hint.is_none()),
                    "{}",
                    item.label
                );
            }
        }
    }

    #[test]
    fn each_question_is_all_right_partly_right_none_right_or_unanswered() {
        assert_eq!(outcome_of(&[Some(true), Some(true)]), Outcome::AllRight);
        assert_eq!(outcome_of(&[Some(true), Some(false)]), Outcome::Partly);
        assert_eq!(outcome_of(&[Some(true), None]), Outcome::Partly);
        assert_eq!(outcome_of(&[Some(false), Some(false)]), Outcome::NoneRight);
        // Something typed and wrong, with the rest blank, is wrong rather than unanswered.
        assert_eq!(outcome_of(&[Some(false), None]), Outcome::NoneRight);
        assert_eq!(outcome_of(&[None, None]), Outcome::Unanswered);
        assert_eq!(outcome_of(&[None]), Outcome::Unanswered);
        assert_eq!(outcome_of(&[Some(true)]), Outcome::AllRight);
    }

    #[test]
    fn time_is_kept_for_each_question_and_adds_up_to_the_total() {
        let t0 = Instant::now();
        let mut q = Quiz::new(&kinds(), 3, &mut Rng::from_seed(1), t0).unwrap();
        // Question 1 for 10 s, question 2 for 20 s, back to question 1 for 5 s, then 3 for 15 s.
        assert_eq!(q.time_on(0, t0 + secs(4)), secs(4), "grows while on screen");
        assert_eq!(q.time_on(1, t0 + secs(4)), secs(0));
        q.visit(1, t0 + secs(10));
        q.visit(0, t0 + secs(30));
        q.visit(2, t0 + secs(35));
        q.finish(t0 + secs(50));
        let now = t0 + secs(999);
        assert_eq!(q.time_on(0, now), secs(15), "both visits to question 1");
        assert_eq!(q.time_on(1, now), secs(20));
        assert_eq!(q.time_on(2, now), secs(15));
        let sum: Duration = (0..3).map(|i| q.time_on(i, now)).sum();
        assert_eq!(sum, q.elapsed(now), "nothing is lost between questions");
        assert_eq!(q.average_time(now), secs(50) / 3);
    }

    #[test]
    fn question_times_stop_at_the_finish_and_later_moves_do_nothing() {
        let t0 = Instant::now();
        let mut q = Quiz::new(&kinds(), 2, &mut Rng::from_seed(2), t0).unwrap();
        q.finish(t0 + secs(8));
        q.visit(1, t0 + secs(20));
        q.finish(t0 + secs(30));
        assert_eq!(q.time_on(0, t0 + secs(100)), secs(8));
        assert_eq!(q.time_on(1, t0 + secs(100)), secs(0));
    }

    #[test]
    fn staying_on_a_question_and_going_past_the_end_are_handled() {
        let t0 = Instant::now();
        let mut q = Quiz::new(&kinds(), 2, &mut Rng::from_seed(3), t0).unwrap();
        q.visit(0, t0 + secs(5)); // the same question: its time so far is banked
        q.visit(99, t0 + secs(9)); // past the end is the last question
        assert_eq!(q.time_on(0, t0 + secs(9)), secs(9));
        assert_eq!(q.time_on(1, t0 + secs(12)), secs(3));
        assert_eq!(q.time_on(7, t0 + secs(12)), secs(0), "no such question");
    }

    #[test]
    fn durations_read_as_clock_times() {
        let f = |s| format_duration(Duration::from_secs(s));
        assert_eq!(f(0), "00:00");
        assert_eq!(f(7), "00:07");
        assert_eq!(f(247), "04:07");
        assert_eq!(f(3599), "59:59");
        assert_eq!(f(3600), "1:00:00");
        assert_eq!(f(3729), "1:02:09");
    }

    #[test]
    fn answers_and_tolerances_read_naturally() {
        assert_eq!(Question::ohms("R", 4700.0).answer_text(), "4.7 kΩ");
        assert_eq!(Question::hz("f", 1591.5).answer_text(), "1.591 kHz");
        assert_eq!(Question::phase_deg(-45.0).answer_text(), "-45°");
        assert_eq!(Question::phase_deg(0.5).answer_text(), "0.5°");
        assert_eq!(Question::gain_db(-3.01).answer_text(), "-3.01 dB");
        assert_eq!(Question::ratio("Q", 12.5).answer_text(), "12.5");
        assert_eq!(Question::ohms("R", 4700.0).tolerance_text(), "±3%");
        assert_eq!(Question::phase_deg(1.0).tolerance_text(), "±1°");
        assert_eq!(Question::db("g", 1.0).tolerance_text(), "±0.2 dB");
    }
}
