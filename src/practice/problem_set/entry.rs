//! Questions, answers and entries: a problem plus what was typed, and `generate`.
use super::{Circuit, Problem, MAX_PROBLEMS};
use crate::model::colorcode::BandColor;
use crate::practice::{round_sig, Question, Rng, Verdict};

#[derive(Debug, Clone, Copy)]
pub enum Kind {
    Number(Question),
    Band(BandColor),
}

/// One question of a problem: where it sits and what the right answer is.
#[derive(Debug, Clone)]
pub struct Line {
    pub section: String,
    pub item: String,
    pub kind: Kind,
}

impl Line {
    pub fn unit(&self) -> &'static str {
        match self.kind {
            Kind::Number(q) => q.unit,
            Kind::Band(_) => "",
        }
    }

    /// The right answer, as text.
    pub fn key(&self) -> String {
        match self.kind {
            Kind::Number(q) => format!("{}", round_sig(q.answer, 6)),
            Kind::Band(c) => c.name().to_owned(),
        }
    }

    pub fn grade(&self, typed: &str) -> Verdict {
        match self.kind {
            Kind::Number(q) => q.grade(typed),
            Kind::Band(right) => match typed.trim() {
                "" => Verdict::Blank,
                t => match BandColor::from_name(t) {
                    None => Verdict::Invalid,
                    Some(c) if c == right => Verdict::Correct,
                    Some(_) => Verdict::Incorrect,
                },
            },
        }
    }
}

/// A problem and what has been typed so far, one text per [`Problem::lines`] entry.
#[derive(Debug, Clone)]
pub struct Entry {
    pub problem: Problem,
    pub answers: Vec<String>,
}

impl Entry {
    pub fn new(problem: Problem) -> Self {
        let blanks = problem.lines().len();
        Self {
            problem,
            answers: vec![String::new(); blanks],
        }
    }
}

/// `count` fresh problems. One circuit, or `None` for a mix that takes each in turn.
pub fn generate(circuit: Option<Circuit>, count: usize, rng: &mut Rng) -> Vec<Entry> {
    (0..count.min(MAX_PROBLEMS))
        .map(|n| {
            Entry::new(Problem::random(
                circuit.unwrap_or(Circuit::ALL[n % Circuit::ALL.len()]),
                rng,
            ))
        })
        .collect()
}
