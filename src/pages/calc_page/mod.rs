//! The generic calculator page.
//!
//! RC, RL, LCR and the AC+DC network used to be four hand-copied state structs. They only
//! differ in *data*: which fields they have, how those map onto the electrical model, and how
//! the results read. A circuit describes that by implementing [`Circuit`]; [`CalcState`]
//! and [`view`] do everything else (parsing, validation, plot state, voltage-unit switching,
//! schematic placeholders, layout).
//!
//! Nothing here knows the application's `Message` or `Page`: the view returns `CalcMsg`s
//! (including `Back` and `OpenGuide`) and the host maps them. `registry.rs` lists the circuits.
//!
//! The field table (`Circuit::FIELDS`) is the single source of truth for a page's inputs: the
//! widgets, the schematic placeholders, the defaults and "does editing this change the curve?"
//! are all derived from it.

mod circuit;
mod field;
mod rolled;
mod state;
mod view;

#[cfg(test)]
mod tests;

pub use circuit::{Choice, Circuit, Fixed, PartLimits, Picker};
pub use field::{FieldKind, FieldSpec, Fields};
pub use state::{CalcMsg, CalcState, SimUi};
pub use view::view;
