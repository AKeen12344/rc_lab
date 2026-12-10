//! Writing a set back to CSV, blank, with answers, or with the key.
use super::matching::guard;
use super::Entry;
use crate::practice::csv;
use crate::practice::Verdict;

/// What a saved file contains besides the givens and the question list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Export {
    /// Fill in `Your answer`, and mark each one in `Result`.
    pub answers: bool,
    /// Add the right answers in `Answer key`.
    pub key: bool,
}

impl Export {
    /// A set to hand out: the givens and the empty answer cells.
    pub const BLANK: Export = Export {
        answers: false,
        key: false,
    };
    pub const WITH_ANSWERS: Export = Export {
        answers: true,
        key: false,
    };
    pub const KEY: Export = Export {
        answers: false,
        key: true,
    };
}

pub(super) fn result_word(v: Verdict) -> &'static str {
    match v {
        Verdict::Blank => "",
        Verdict::Correct => "correct",
        Verdict::Incorrect => "wrong",
        Verdict::Invalid => "not a number",
    }
}

pub fn export(entries: &[Entry], opts: Export) -> String {
    let mut header: Vec<&str> = vec![
        "Problem",
        "Circuit",
        "Section",
        "Item",
        "Given",
        "Your answer",
        "Unit",
    ];
    if opts.answers {
        header.push("Result");
    }
    if opts.key {
        header.push("Answer key");
    }
    let mut rows: Vec<Vec<String>> = vec![header.iter().map(|h| h.to_string()).collect()];

    for (n, entry) in entries.iter().enumerate() {
        let (num, circuit) = ((n + 1).to_string(), entry.problem.circuit().name());
        let row = |section: &str,
                   item: &str,
                   given: String,
                   answer: String,
                   unit: String,
                   result: String,
                   key: String| {
            let mut r = vec![
                num.clone(),
                circuit.to_owned(),
                section.to_owned(),
                item.to_owned(),
                given,
                answer,
                unit,
            ];
            if opts.answers {
                r.push(result);
            }
            if opts.key {
                r.push(key);
            }
            r
        };
        rows.push(vec![]);
        for g in entry.problem.givens() {
            rows.push(row(
                "Given",
                g.item,
                g.value,
                String::new(),
                g.unit,
                String::new(),
                String::new(),
            ));
        }
        for (line, typed) in entry.problem.lines().iter().zip(&entry.answers) {
            let shown = if opts.answers { typed.as_str() } else { "" };
            rows.push(row(
                &line.section,
                &line.item,
                String::new(),
                guard(shown),
                line.unit().to_owned(),
                result_word(line.grade(shown)).to_owned(),
                if opts.key { line.key() } else { String::new() },
            ));
        }
    }
    // The blank row before the first problem sits right under the header; drop it.
    rows.remove(1);
    csv::write(&rows)
}
