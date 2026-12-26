//! Problem sets: a batch of problems, solved or not, as a CSV file people can read and edit.
//!
//! A problem is saved as its *givens* (R, C, frequency, ...), never its answers: the program
//! works the questions out again, so a file can be written by hand and the answers can never
//! disagree with the calculators. Pure logic: no Iced, no file dialogs.
//!
//! ```text
//! Problem,Circuit,Section,Item,Given,Your answer,Unit,Result,Answer key
//! 1,RC,Given,Filter,Low-pass,,,,
//! 1,RC,Given,R,4.7,,kΩ,,
//! 1,RC,Given,C,100,,nF,,
//! 1,RC,CUTOFF,Cutoff fc,,338,Hz,correct,338.63
//! ```
//!
//! Rows with the section `Given` set the problem up; every other row is a question, and the
//! `Your answer` cell is what was typed. On reading, only the givens and the answers matter:
//! `Result` and `Answer key` are for people. Rows starting with `#` are comments, a blank
//! `Problem` or `Circuit` cell means "same as the row above", and column names are matched
//! loosely, so a hand-written file needs only `Problem`, `Circuit`, `Item` and `Given`.
mod circuits;
mod entry;
mod export;
mod import;
mod matching;
mod parse;
#[cfg(test)]
mod tests;

pub use circuits::{Circuit, Problem};
pub use entry::{generate, Entry, Kind, Line};
pub use export::{export, Export};
pub use import::import;

/// The most problems one file may hold, so a mistake cannot freeze the app.
pub const MAX_PROBLEMS: usize = 200;
