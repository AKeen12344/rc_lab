//! The parts of RC Filter Lab that more than one executable needs.
//!
//! Today that is the schematic assembler, shared by the application and the `schematic_tool`
//! editor/checker so there is exactly one implementation of it.
pub mod qsch;
pub mod schematic;
