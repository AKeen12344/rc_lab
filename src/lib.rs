//! The parts of RC Filter Lab that have no screens: the electrical models, the practice
//! worksheets and quiz, the circuit drawings and the schematic assembler.
//!
//! The application and `schematic_tool` are built on this. Nothing here may depend on the
//! application's pages, plots or simulator, and because they are in another crate the
//! compiler enforces it.
pub mod drawings;
pub mod model;
pub mod practice;
pub mod schematic;
