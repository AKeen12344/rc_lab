//! The circuits a problem set can hold, one file each.
//!
//! To add one: implement [`SetProblem`] for its worksheet's `Setup` in a new file here, then add
//! one line to `circuits!` below. The `Circuit` and `Problem` enums, the names a file may use and
//! the error that lists them all follow from that line.
use super::matching::{norm, Given};
use super::parse::Fields;
use super::{Kind, Line};
use crate::practice::{color_problem, coupled_problem, lcr_problem, rc_problem, rl_problem};
use crate::practice::{Body, Question, Rng, Worksheet};

mod color;
mod coupled;
mod lcr;
mod rc;
mod rl;

/// What a problem set needs to know about one kind of problem.
pub(super) trait SetProblem: Sized {
    /// How the circuit is written in a saved file and shown on the page.
    const NAME: &'static str;
    /// What a hand-written file may call it, as [`norm`] leaves the text.
    const ALIASES: &'static [&'static str];

    fn random(rng: &mut Rng) -> Self;
    /// Reads the givens, reporting anything wrong into `f`.
    fn parse(f: &mut Fields) -> Option<Self>;
    fn givens(&self) -> Vec<Given>;
    /// `None` for a problem that is not worked through as a worksheet.
    fn worksheet(&self) -> Option<Worksheet>;

    /// Every question, in asking order. A problem without a worksheet must override this.
    fn lines(&self) -> Vec<Line> {
        self.worksheet().map(sheet_lines).unwrap_or_default()
    }
}

fn sheet_lines(ws: Worksheet) -> Vec<Line> {
    let mut lines = Vec::new();
    for section in &ws.sections {
        let mut add = |item: String, q: Question| {
            lines.push(Line {
                section: section.title.clone(),
                item,
                kind: Kind::Number(q),
            });
        };
        match &section.body {
            Body::Rows(rows) => rows.iter().for_each(|&i| {
                add(ws.questions[i].label.to_owned(), ws.questions[i]);
            }),
            Body::Grid(rows) => {
                for r in rows {
                    for &i in &r.cells {
                        let q = ws.questions[i];
                        add(format!("{} / {}", r.label, q.label), q);
                    }
                }
            }
        }
    }
    lines
}

macro_rules! circuits {
    ($($Id:ident => $Setup:ty),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Circuit {
            $($Id),+
        }

        impl Circuit {
            /// Every circuit, in the order a mixed set takes them.
            pub const ALL: [Circuit; [$(Self::$Id),+].len()] = [$(Self::$Id),+];

            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$Id => <$Setup as SetProblem>::NAME),+
                }
            }

            fn aliases(self) -> &'static [&'static str] {
                match self {
                    $(Self::$Id => <$Setup as SetProblem>::ALIASES),+
                }
            }
        }

        #[derive(Debug, Clone, Copy)]
        pub enum Problem {
            $($Id($Setup)),+
        }

        impl Problem {
            pub fn random(circuit: Circuit, rng: &mut Rng) -> Self {
                match circuit {
                    $(Circuit::$Id => Self::$Id(<$Setup>::random(rng))),+
                }
            }

            pub(super) fn parse(circuit: Circuit, f: &mut Fields) -> Option<Self> {
                match circuit {
                    $(Circuit::$Id => <$Setup>::parse(f).map(Self::$Id)),+
                }
            }

            pub fn circuit(&self) -> Circuit {
                match self {
                    $(Self::$Id(_) => Circuit::$Id),+
                }
            }

            /// The worksheet to work through, if the problem is one.
            pub fn worksheet(&self) -> Option<Worksheet> {
                match self {
                    $(Self::$Id(p) => p.worksheet()),+
                }
            }

            /// Every question, in asking order.
            pub fn lines(&self) -> Vec<Line> {
                match self {
                    $(Self::$Id(p) => p.lines()),+
                }
            }

            pub(super) fn givens(&self) -> Vec<Given> {
                match self {
                    $(Self::$Id(p) => p.givens()),+
                }
            }
        }
    };
}

circuits! {
    Rc => rc_problem::Setup,
    Rl => rl_problem::Setup,
    Lcr => lcr_problem::Setup,
    Coupled => coupled_problem::Setup,
    Color => color_problem::Problem,
}

impl Circuit {
    pub(super) fn parse(text: &str) -> Option<Self> {
        let text = norm(text);
        Self::ALL
            .into_iter()
            .find(|c| c.aliases().contains(&text.as_str()))
    }

    /// Every name, as a sentence lists them: "RC, RL or LCR".
    pub(super) fn name_list() -> String {
        let [rest @ .., last] = Self::ALL.map(Self::name);
        format!("{} or {last}", rest.join(", "))
    }
}
