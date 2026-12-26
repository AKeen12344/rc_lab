//! A problem: one random circuit (or resistor) and how it maps to rows of givens and questions.
use super::matching::{norm, Given};
use super::{Kind, Line};
use crate::model::lcr::LcrOutput;
use crate::model::rc::RcOutput;
use crate::model::rl::RlOutput;
use crate::practice::{
    color_problem, coupled_problem, lcr_problem, rc_problem, rl_problem, Body, Question, Rng, Span,
    Worksheet,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Circuit {
    Rc,
    Rl,
    Lcr,
    Coupled,
    Color,
}

impl Circuit {
    pub const ALL: [Circuit; 5] = [Self::Rc, Self::Rl, Self::Lcr, Self::Coupled, Self::Color];

    pub fn name(self) -> &'static str {
        match self {
            Self::Rc => "RC",
            Self::Rl => "RL",
            Self::Lcr => "LCR",
            Self::Coupled => "AC+DC",
            Self::Color => "Color code",
        }
    }

    pub(super) fn parse(text: &str) -> Option<Self> {
        Some(match norm(text).as_str() {
            "rc" => Self::Rc,
            "rl" => Self::Rl,
            "lcr" | "rlc" => Self::Lcr,
            "acdc" | "coupled" | "acdcbias" => Self::Coupled,
            "colorcode" | "colourcode" | "color" | "colour" | "bands" | "resistorcolorcode"
            | "resistorcolourcode" => Self::Color,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Problem {
    Rc(rc_problem::Setup),
    Rl(rl_problem::Setup),
    Lcr(lcr_problem::Setup),
    Coupled(coupled_problem::Setup),
    Color(color_problem::Problem),
}

impl Problem {
    pub fn random(circuit: Circuit, rng: &mut Rng) -> Self {
        match circuit {
            Circuit::Rc => Self::Rc(rc_problem::setup(rng)),
            Circuit::Rl => Self::Rl(rl_problem::setup(rng)),
            Circuit::Lcr => Self::Lcr(lcr_problem::setup(rng)),
            Circuit::Coupled => Self::Coupled(coupled_problem::setup(rng)),
            Circuit::Color => Self::Color(color_problem::generate(rng)),
        }
    }

    pub fn circuit(&self) -> Circuit {
        match self {
            Self::Rc(_) => Circuit::Rc,
            Self::Rl(_) => Circuit::Rl,
            Self::Lcr(_) => Circuit::Lcr,
            Self::Coupled(_) => Circuit::Coupled,
            Self::Color(_) => Circuit::Color,
        }
    }

    /// The worksheet to work through. Color-code problems are not worksheets (they pick
    /// colors), so they have none.
    pub fn worksheet(&self) -> Option<Worksheet> {
        match self {
            Self::Rc(s) => Some(rc_problem::sheet(s)),
            Self::Rl(s) => Some(rl_problem::sheet(s)),
            Self::Lcr(s) => Some(lcr_problem::sheet(s)),
            Self::Coupled(s) => Some(coupled_problem::sheet(s)),
            Self::Color(_) => None,
        }
    }

    /// Every question, in asking order.
    pub fn lines(&self) -> Vec<Line> {
        if let Self::Color(p) = self {
            return color_lines(p);
        }
        let ws = self
            .worksheet()
            .expect("every other problem is a worksheet");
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

    pub(super) fn givens(&self) -> Vec<Given> {
        let hz = |f: f64| Given::quantity("Frequency", f, "Hz");
        let grid = |span: Span| Given::text("Grid", span.label());
        match self {
            Self::Rc(s) => vec![
                Given::text(
                    "Filter",
                    if s.input.output == RcOutput::LowPass {
                        "Low-pass"
                    } else {
                        "High-pass"
                    },
                ),
                Given::quantity("R", s.input.resistance_ohm(), "Ω"),
                Given::quantity("C", s.input.capacitance_f(), "F"),
                Given::quantity("Vin (RMS)", s.input.voltage_rms(), "V"),
                hz(s.frequency_hz),
                grid(s.span),
            ],
            Self::Rl(s) => vec![
                Given::text(
                    "Filter",
                    if s.input.output == RlOutput::LowPass {
                        "Low-pass"
                    } else {
                        "High-pass"
                    },
                ),
                Given::quantity("R", s.input.resistance_ohm(), "Ω"),
                Given::quantity("L", s.input.inductance_h(), "H"),
                Given::quantity("Rw", s.input.winding_ohm(), "Ω"),
                Given::quantity("Vin (RMS)", s.input.voltage_rms(), "V"),
                hz(s.frequency_hz),
                grid(s.span),
            ],
            Self::Lcr(s) => vec![
                Given::text("Filter", lcr_filter_name(s.input.output)),
                Given::quantity("R", s.input.resistance_ohm(), "Ω"),
                Given::quantity("L", s.input.inductance_h(), "H"),
                Given::quantity("Rw", s.input.winding_ohm(), "Ω"),
                Given::quantity("C", s.input.capacitance_f(), "F"),
                Given::quantity("Vin (RMS)", s.input.voltage_rms(), "V"),
                hz(s.frequency_hz),
                grid(s.span),
            ],
            Self::Coupled(s) => {
                let i = &s.input;
                vec![
                    Given::quantity("V2 (DC)", i.vdc(), "V"),
                    Given::quantity("Vin (RMS)", i.ac_rms(), "V"),
                    Given::quantity("R1", i.r1_ohm(), "Ω"),
                    Given::quantity("R2", i.r2_ohm(), "Ω"),
                    Given::quantity("R3", i.r3_ohm(), "Ω"),
                    Given::quantity("R4", i.r4_ohm(), "Ω"),
                    Given::quantity("R5", i.r5_ohm(), "Ω"),
                    Given::quantity("C1", i.c1_f(), "F"),
                    Given::quantity("C2", i.c2_f(), "F"),
                    hz(s.frequency_hz),
                    grid(s.span),
                ]
            }
            Self::Color(p) => vec![
                Given::text(
                    "Resistor A bands",
                    &p.read.as_array().map(|c| c.name()).join(" "),
                ),
                Given::quantity("Resistor B value", p.choose.resistance_ohm(), "Ω"),
                Given::quantity("Resistor B tolerance", p.choose.tolerance_percent(), "%"),
            ],
        }
    }
}

pub(super) fn lcr_filter_name(o: LcrOutput) -> &'static str {
    match o {
        LcrOutput::BandPass => "Band-pass",
        LcrOutput::LowPass => "Low-pass",
        LcrOutput::HighPass => "High-pass",
        LcrOutput::BandStop => "Band-stop",
    }
}

pub(super) fn color_lines(p: &color_problem::Problem) -> Vec<Line> {
    let mut lines: Vec<Line> = color_problem::read_questions(p.read)
        .into_iter()
        .map(|q| Line {
            section: "READ THE BANDS".into(),
            item: q.label.to_owned(),
            kind: Kind::Number(q),
        })
        .collect();
    let names = ["Band 1", "Band 2", "Band 3 (×)", "Band 4 (tol.)"];
    for (name, color) in names.iter().zip(p.choose.as_array()) {
        lines.push(Line {
            section: "CHOOSE THE BANDS".into(),
            item: (*name).into(),
            kind: Kind::Band(color),
        });
    }
    lines
}
