//! One module per screen. The four calculators are thin descriptions (`Circuit` impls) that
//! `calc` turns into a working page; `home` holds the non-calculator screens.
pub mod calc;
pub mod colorcode;
pub mod coupled;
pub mod guide;
pub mod home;
pub mod lcr;
pub mod rc;
pub mod practice_color;
pub mod rl;
pub mod set;
pub mod worksheet;
