//! The one list of practice worksheets. The app's menu, the quiz and the tests all read it, so
//! a generator added here is picked up, and tested, everywhere.
use super::{
    bjt_problem, caps_problem, charge_problem, coupled_problem, inds_problem, lcr_problem,
    rc_problem, rl_problem, supply_problem, transformer_problem, xc_problem, xl_problem, Generator,
};

macro_rules! worksheet_ids {
    ($($Id:ident => $generator:path;)+) => {
        /// Which practice worksheet.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum WorksheetId { $($Id),+ }

        impl WorksheetId {
            pub const ALL: &'static [WorksheetId] = &[$(WorksheetId::$Id),+];

            /// The variant's name, for messages that have no menu label to hand.
            pub fn name(self) -> &'static str {
                match self { $(WorksheetId::$Id => stringify!($Id),)+ }
            }

            pub fn generator(self) -> Generator {
                match self { $(WorksheetId::$Id => $generator,)+ }
            }
        }
    };
}

worksheet_ids! {
    Rc => rc_problem::generate;
    Rl => rl_problem::generate;
    Lcr => lcr_problem::generate;
    Coupled => coupled_problem::generate;
    Xc => xc_problem::generate;
    Xl => xl_problem::generate;
    Caps => caps_problem::generate;
    Inds => inds_problem::generate;
    Xfmr => transformer_problem::generate;
    Supply => supply_problem::generate;
    Bjt => bjt_problem::generate;
    Charge => charge_problem::generate;
}
