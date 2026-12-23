//! The one place that lists the circuits.
//!
//! Everything per-circuit in the app (the page state, the message variants, update, view,
//! the QSPICE netlist, the shared voltage unit, the menu tile) is generated from the lists
//! below, so adding a calculator is one line in [`calculators!`] plus its own page module, and
//! adding a practice worksheet is one entry in [`WorksheetId`]. `main.rs` does not change.
use crate::netlist::Analysis;
use crate::pages::bjt_page::BjtPage;
use crate::pages::calc_page::{CalcMsg, CalcState, Circuit, SimUi};
use crate::pages::{
    caps_page::CapsPage, coupled_page::CoupledPage, inds_page::IndsPage, lcr_page::LcrPage,
    rc_page::RcPage, rl_page::RlPage, supply_page::SupplyPage, transformer_page::TransformerPage,
    worksheet_page, xc_page::XcPage, xl_page::XlPage, xlcr_page::XlcrPage,
};
use crate::practice::{self, Generator};
use crate::simulator::netlister::SimJob;
use iced::{Element, Theme};

use crate::model::units::VoltageKind;

/// What the host app has to do after a calculator handled a message.
pub enum Effect {
    None,
    /// The curve moved, so the plot should re-sharpen from a coarse draw.
    CurveChanged,
    /// Run this netlist (or report why there is none) in QSPICE.
    Simulate(Result<SimJob, String>),
    /// Save this drawing (or report why it could not be rolled) as a .qsch file.
    Roll(Result<(&'static str, Vec<u8>), String>),
    Back,
    OpenGuide,
    VoltageKind(VoltageKind),
}

fn step<C: Circuit>(state: &mut CalcState<C>, msg: CalcMsg<C::Output>) -> Effect {
    match msg {
        CalcMsg::Simulate(analysis) => Effect::Simulate(state.sim_job(analysis)),
        CalcMsg::RollQsch => Effect::Roll(state.roll()),
        CalcMsg::Back => Effect::Back,
        CalcMsg::OpenGuide => Effect::OpenGuide,
        CalcMsg::VoltageKind(kind) => Effect::VoltageKind(kind),
        other => {
            if state.update(other) {
                Effect::CurveChanged
            } else {
                Effect::None
            }
        }
    }
}

macro_rules! calculators {
    ($($Id:ident => $field:ident: $page:ty, $label:literal, $blurb:literal;)+) => {
        /// Which calculator.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum CalcId { $($Id),+ }

        impl CalcId {
            pub const ALL: &'static [CalcId] = &[$(CalcId::$Id),+];

            pub fn label(self) -> &'static str {
                match self { $(CalcId::$Id => $label),+ }
            }

            pub fn blurb(self) -> &'static str {
                match self { $(CalcId::$Id => $blurb),+ }
            }
        }

        /// A message for one calculator page.
        #[derive(Debug, Clone)]
        pub enum CalcMessage {
            $($Id(CalcMsg<<$page as Circuit>::Output>)),+
        }

        /// The state of every calculator page.
        pub struct Calculators {
            $($field: CalcState<$page>),+
        }

        impl Default for Calculators {
            fn default() -> Self {
                Self { $($field: CalcState::new()),+ }
            }
        }

        impl Calculators {
            pub fn update(&mut self, msg: CalcMessage) -> Effect {
                match msg {
                    $(CalcMessage::$Id(m) => step(&mut self.$field, m)),+
                }
            }

            pub fn view<'a>(
                &'a self,
                id: CalcId,
                theme: &Theme,
                refine_step: u8,
                sim: SimUi<'a>,
            ) -> Element<'a, CalcMessage> {
                match id {
                    $(CalcId::$Id => crate::pages::calc_page::view(&self.$field, theme, refine_step, sim)
                        .map(CalcMessage::$Id)),+
                }
            }

            /// The netlist a page would run, without running it (tests use this).
            #[cfg_attr(not(test), allow(dead_code))]
            pub fn netlist(&self, id: CalcId, analysis: Analysis) -> Result<String, String> {
                match id {
                    $(CalcId::$Id => self.$field.netlist(analysis)),+
                }
            }

            /// One unit picker drives every calculator.
            pub fn set_voltage_kind(&mut self, kind: VoltageKind) {
                $(self.$field.set_voltage_kind(kind);)+
            }
        }
    };
}

calculators! {
    Rc => rc: RcPage, "RC", "First-order high / low-pass";
    Rl => rl: RlPage, "RL", "First-order RL filters";
    Lcr => lcr: LcrPage, "LCR", "Series RLC filters";
    Coupled => coupled: CoupledPage, "AC+DC", "Coupled bias network";
    Xc => xc: XcPage, "XC", "Capacitive reactance";
    Xl => xl: XlPage, "XL", "Inductive reactance";
    Xlcr => xlcr: XlcrPage, "XLCR", "Series R-L-C impedance";
    Caps => caps: CapsPage, "CAPS", "Series / parallel capacitors";
    Inds => inds: IndsPage, "INDS", "Series / parallel inductors";
    Xfmr => xfmr: TransformerPage, "XFMR", "Centre-tapped transformer";
    Supply => supply: SupplyPage, "SUPPLY", "Rectifier power supplies";
    Bjt => bjt: BjtPage, "BJT", "Transistor as a switch";
}

/// Which practice worksheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorksheetId {
    Rc,
    Rl,
    Lcr,
    Coupled,
    Xc,
    Xl,
    Caps,
    Inds,
    Xfmr,
    Supply,
    Bjt,
}

impl WorksheetId {
    pub const ALL: &'static [WorksheetId] = &[
        Self::Rc,
        Self::Rl,
        Self::Lcr,
        Self::Coupled,
        Self::Xc,
        Self::Xl,
        Self::Caps,
        Self::Inds,
        Self::Xfmr,
        Self::Supply,
        Self::Bjt,
    ];

    pub fn label(self) -> &'static str {
        CalcId::from(self).label()
    }

    pub fn blurb(self) -> &'static str {
        CalcId::from(self).blurb()
    }

    pub(crate) fn generator(self) -> Generator {
        match self {
            Self::Rc => practice::rc_problem::generate,
            Self::Rl => practice::rl_problem::generate,
            Self::Lcr => practice::lcr_problem::generate,
            Self::Coupled => practice::coupled_problem::generate,
            Self::Xc => practice::xc_problem::generate,
            Self::Xl => practice::xl_problem::generate,
            Self::Caps => practice::caps_problem::generate,
            Self::Inds => practice::inds_problem::generate,
            Self::Xfmr => practice::transformer_problem::generate,
            Self::Supply => practice::supply_problem::generate,
            Self::Bjt => practice::bjt_problem::generate,
        }
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|w| *w == self).unwrap_or(0)
    }
}

impl From<WorksheetId> for CalcId {
    fn from(w: WorksheetId) -> Self {
        match w {
            WorksheetId::Rc => CalcId::Rc,
            WorksheetId::Rl => CalcId::Rl,
            WorksheetId::Lcr => CalcId::Lcr,
            WorksheetId::Coupled => CalcId::Coupled,
            WorksheetId::Xc => CalcId::Xc,
            WorksheetId::Xl => CalcId::Xl,
            WorksheetId::Caps => CalcId::Caps,
            WorksheetId::Inds => CalcId::Inds,
            WorksheetId::Xfmr => CalcId::Xfmr,
            WorksheetId::Supply => CalcId::Supply,
            WorksheetId::Bjt => CalcId::Bjt,
        }
    }
}

/// The state of every practice worksheet.
pub struct Worksheets(Vec<worksheet_page::State>);

impl Default for Worksheets {
    fn default() -> Self {
        Self(
            WorksheetId::ALL
                .iter()
                .map(|w| worksheet_page::State::new(w.generator()))
                .collect(),
        )
    }
}

impl Worksheets {
    pub fn get(&self, id: WorksheetId) -> &worksheet_page::State {
        &self.0[id.index()]
    }

    pub fn get_mut(&mut self, id: WorksheetId) -> &mut worksheet_page::State {
        &mut self.0[id.index()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_worksheet_has_a_calculator_of_the_same_name() {
        for w in WorksheetId::ALL {
            assert_eq!(w.label(), CalcId::from(*w).label());
        }
    }

    #[test]
    fn every_calculator_builds_a_netlist_for_both_analyses() {
        let calcs = Calculators::default();
        for id in CalcId::ALL {
            for a in [Analysis::Ac, Analysis::Transient] {
                let n = calcs.netlist(*id, a).unwrap();
                assert!(n.contains(".plot v(Vout)") && n.ends_with(".end\n"));
            }
        }
    }
}
