//! Resistor color-code problems in a set. They pick colors, so they are not worksheets.
use super::super::matching::Given;
use super::super::parse::Fields;
use super::super::{Kind, Line};
use super::SetProblem;
use crate::model::colorcode::{encode, BandColor, Bands};
use crate::model::units::si;
use crate::practice::{color_problem, Rng, Worksheet};

impl SetProblem for color_problem::Problem {
    const NAME: &'static str = "Color code";
    const ALIASES: &'static [&'static str] = &[
        "colorcode",
        "colourcode",
        "color",
        "colour",
        "bands",
        "resistorcolorcode",
        "resistorcolourcode",
    ];

    fn random(rng: &mut Rng) -> Self {
        color_problem::generate(rng)
    }

    fn parse(f: &mut Fields) -> Option<Self> {
        let a = f.find(
            "Resistor A bands",
            &[
                "resistorabands",
                "resistora",
                "bandsa",
                "read",
                "readbands",
                "bands",
            ],
        );
        let value = f.number(
            "Resistor B value",
            &["resistorbvalue", "resistorb", "valueb", "value", "build"],
            "Ω",
        );
        let tol = f.number(
            "Resistor B tolerance",
            &["resistorbtolerance", "toleranceb", "tolerance", "tol"],
            "%",
        );

        let read = a.and_then(|i| {
            let (line, text) = (f.rows[i].line, f.rows[i].value.clone());
            let names: Vec<&str> = text.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).collect();
            let colors: Option<Vec<BandColor>> = names.iter().map(|n| BandColor::from_name(n)).collect();
            let bands = match colors.as_deref() {
                Some([a, b, c, d]) => Bands::new(*a, *b, *c, *d),
                _ => None,
            };
            if bands.is_none() {
                f.error(
                    line,
                    format!("Resistor A bands {text:?} must be four colors, like \"Yellow Violet Red Gold\" (first band not black, last band a tolerance color)."),
                );
            }
            bands
        });

        let choose = match (value, tol) {
            (Some(ohms), Some(pct)) => {
                let at = f.first_line;
                match BandColor::from_tolerance(pct).and_then(|t| encode(ohms, t)) {
                    None => {
                        f.error(
                            at,
                            "Resistor B needs a tolerance of 0.05, 0.1, 0.25, 0.5, 1, 2, 5 or 10 percent and a value from 0.1 Ω to 99 GΩ.".into(),
                        );
                        None
                    }
                    Some(e) => {
                        if !e.exact {
                            f.warnings.push((
                                at,
                                format!(
                                    "Resistor B has more than two digits, so it is shown as {}.",
                                    si(e.bands.resistance_ohm(), "Ω")
                                ),
                            ));
                        }
                        Some(e.bands)
                    }
                }
            }
            _ => None,
        };
        Some(color_problem::Problem {
            read: read?,
            choose: choose?,
        })
    }

    fn givens(&self) -> Vec<Given> {
        vec![
            Given::text(
                "Resistor A bands",
                &self.read.as_array().map(|c| c.name()).join(" "),
            ),
            Given::quantity("Resistor B value", self.choose.resistance_ohm(), "Ω"),
            Given::quantity("Resistor B tolerance", self.choose.tolerance_percent(), "%"),
        ]
    }

    fn worksheet(&self) -> Option<Worksheet> {
        None
    }

    fn lines(&self) -> Vec<Line> {
        let mut lines: Vec<Line> = color_problem::read_questions(self.read)
            .into_iter()
            .map(|q| Line {
                section: "READ THE BANDS".into(),
                item: q.label.to_owned(),
                kind: Kind::Number(q),
            })
            .collect();
        let names = ["Band 1", "Band 2", "Band 3 (×)", "Band 4 (tol.)"];
        for (name, color) in names.iter().zip(self.choose.as_array()) {
            lines.push(Line {
                section: "CHOOSE THE BANDS".into(),
                item: (*name).into(),
                kind: Kind::Band(color),
            });
        }
        lines
    }
}
