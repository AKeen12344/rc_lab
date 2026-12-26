use super::matching::{guard, unguard, Given};
use super::*;
use crate::model::{colorcode::BandColor, lcr::LcrOutput, rc::RcOutput};
use crate::practice::{csv, Rng, Span, Verdict};

fn set(n: usize, seed: u64) -> Vec<Entry> {
    generate(None, n, &mut Rng::from_seed(seed))
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * b.abs().max(1e-30)
}

/// Two problems are the same if they ask the same questions with the same right answers.
fn same(a: &Problem, b: &Problem) -> bool {
    a.circuit() == b.circuit()
        && a.lines().len() == b.lines().len()
        && a.lines().iter().zip(b.lines()).all(|(x, y)| {
            x.section == y.section
                && x.item == y.item
                && match (x.kind, y.kind) {
                    (Kind::Number(p), Kind::Number(q)) => close(p.answer, q.answer),
                    (Kind::Band(p), Kind::Band(q)) => p == q,
                    _ => false,
                }
        })
}

fn errors(text: &str) -> Vec<String> {
    import(text)
        .expect_err("should be rejected")
        .iter()
        .map(|i| i.to_string())
        .collect()
}

#[test]
fn every_circuit_survives_a_round_trip_in_every_mode() {
    for seed in 1..=20 {
        let entries = set(15, seed);
        for mode in [Export::BLANK, Export::WITH_ANSWERS, Export::KEY] {
            let back = import(&export(&entries, mode)).unwrap_or_else(|e| panic!("{e:?}"));
            assert!(back.warnings.is_empty(), "{:?}", back.warnings);
            assert_eq!(back.entries.len(), entries.len());
            for (a, b) in entries.iter().zip(&back.entries) {
                assert!(same(&a.problem, &b.problem), "{:?}", a.problem);
            }
        }
    }
}

#[test]
fn answers_come_back_exactly_as_typed_and_graded() {
    let mut entries = set(10, 3);
    for e in &mut entries {
        for (i, (line, slot)) in e.problem.lines().iter().zip(&mut e.answers).enumerate() {
            *slot = match i % 3 {
                0 => line.key(),        // right
                1 => "abc".to_string(), // not a number (or not a color)
                _ => String::new(),     // left blank
            };
        }
    }
    let text = export(&entries, Export::WITH_ANSWERS);
    let back = import(&text).unwrap();
    for (a, b) in entries.iter().zip(&back.entries) {
        assert_eq!(a.answers, b.answers);
    }
    assert!(text.contains(",correct"));
    assert!(text.contains(",not a number"));
}

#[test]
fn a_blank_set_carries_no_answers_and_no_key() {
    let mut entries = set(5, 4);
    entries[0].answers[0] = "123".into();
    let text = export(&entries, Export::BLANK);
    assert!(!text.contains("123,"));
    assert!(!text.contains("Result"));
    assert!(!text.contains("Answer key"));
    let key = export(&entries, Export::KEY);
    assert!(key.contains("Answer key") && !key.contains("Result"));
    // The key really is the right answer: typing it in scores full marks.
    let lines = entries[1].problem.lines();
    let keyed: Vec<String> = lines.iter().map(Line::key).collect();
    assert!(lines
        .iter()
        .zip(&keyed)
        .all(|(l, k)| l.grade(k) == Verdict::Correct));
}

#[test]
fn the_file_is_readable_in_a_spreadsheet() {
    let text = export(&set(5, 5), Export::BLANK);
    assert!(text.starts_with('\u{feff}'));
    assert!(
        text.lines()
            .next()
            .unwrap()
            .ends_with("Problem,Circuit,Section,Item,Given,Your answer,Unit")
            || text.contains("Problem,Circuit,Section,Item,Given,Your answer,Unit")
    );
    assert!(text.contains("Given,R,4.7,,kΩ") || text.contains(",Given,R,"));
    assert!(
        text.contains("\r\n\r\n"),
        "problems are separated by a blank row"
    );
}

#[test]
fn givens_are_written_with_a_sensible_prefix() {
    let g = |v, u| {
        let g = Given::quantity("x", v, u);
        format!("{} {}", g.value, g.unit)
    };
    assert_eq!(g(4700.0, "Ω"), "4.7 kΩ");
    assert_eq!(g(100e-9, "F"), "100 nF");
    assert_eq!(g(2.2e-6, "F"), "2.2 µF");
    assert_eq!(g(0.0047, "H"), "4.7 mH");
    assert_eq!(g(1591.549, "Hz"), "1.591549 kHz");
    assert_eq!(g(330.0, "Ω"), "330 Ω");
    assert_eq!(g(0.5, "V"), "500 mV");
    assert_eq!(g(5.0, "%"), "5 %");
}

const MINIMAL: &str = "Problem,Circuit,Item,Given,Unit\n\
    1,RC,Filter,Low-pass,\n1,RC,R,4.7,kΩ\n1,RC,C,100,nF\n1,RC,Vin (RMS),5,V\n1,RC,Frequency,1.2,kHz\n";

const FULL: &str = "Problem,Circuit,Section,Item,Given,Your answer,Unit\n\
    1,RC,Given,Filter,Low-pass,,\n1,RC,Given,R,4.7,,kΩ\n1,RC,Given,C,100,,nF\n\
    1,RC,Given,Vin (RMS),5,,V\n1,RC,Given,Frequency,1.2,,kHz\n";

#[test]
fn a_hand_written_file_needs_only_the_givens() {
    let got = import(MINIMAL).unwrap();
    assert_eq!(got.entries.len(), 1);
    let Problem::Rc(s) = got.entries[0].problem else {
        panic!()
    };
    assert!(close(s.input.resistance_ohm(), 4700.0));
    assert!(close(s.input.capacitance_f(), 100e-9));
    assert!(close(s.frequency_hz, 1200.0));
    assert_eq!(s.span, Span::Octaves); // the default when Grid is left out
    assert_eq!(s.input.output, RcOutput::LowPass);
    assert!(got.entries[0].answers.iter().all(String::is_empty));
}

#[test]
fn names_units_and_cases_are_matched_loosely() {
    let text = "problem;circuit;name;value;units\n\
        A;rlc;type;Band stop (across L + C);\nA;;resistance;100;ohm\nA;;inductor;10;mH\nA;;winding;5;ohms\n\
        A;;capacitor;10;uF\nA;;VIN;2;v\nA;;f;500;HZ\nA;;span;Decades;\n";
    let got = import(text).unwrap();
    let Problem::Lcr(s) = got.entries[0].problem else {
        panic!()
    };
    assert_eq!(s.input.output, LcrOutput::BandStop);
    assert!(close(s.input.inductance_h(), 0.01));
    assert!(close(s.input.capacitance_f(), 10e-6));
    assert_eq!(s.span, Span::Decades);
    assert!(got.warnings.is_empty(), "{:?}", got.warnings);
}

#[test]
fn values_may_carry_their_own_unit_or_leave_it_to_the_unit_column() {
    let a = import(&MINIMAL.replace("4.7,kΩ", "4.7kΩ,")).unwrap();
    let b = import(&MINIMAL.replace("4.7,kΩ", "4700,Ω")).unwrap();
    let c = import(&MINIMAL.replace("4.7,kΩ", "4.7k,Ω")).unwrap();
    for got in [a, b, c] {
        let Problem::Rc(s) = got.entries[0].problem else {
            panic!()
        };
        assert!(close(s.input.resistance_ohm(), 4700.0));
    }
}

#[test]
fn excels_plain_csv_turns_omega_into_a_question_mark_and_it_still_reads() {
    let got = import(&MINIMAL.replace("kΩ", "k?")).unwrap();
    let Problem::Rc(s) = got.entries[0].problem else {
        panic!()
    };
    assert!(close(s.input.resistance_ohm(), 4700.0));
    // Straight from Windows-1252 bytes: 4.7 k? and 100 nF with a micro sign elsewhere.
    let bytes = b"Problem,Circuit,Item,Given,Unit\r\n1,RC,Filter,Low-pass,\r\n1,RC,R,4.7,k?\r\n\
        1,RC,C,0.1,\xB5F\r\n1,RC,Vin (RMS),5,V\r\n1,RC,Frequency,1.2,kHz\r\n";
    let got = import(&csv::decode(bytes)).unwrap();
    let Problem::Rc(s) = got.entries[0].problem else {
        panic!()
    };
    assert!(close(s.input.capacitance_f(), 0.1e-6));
}

#[test]
fn semicolon_files_and_comments_and_inherited_cells_work() {
    let text =
        "# my set\nProblem;Circuit;Item;Given;Unit\n1;RC;Filter;high-pass;\n;;R;1;k\n;;C;1;µF\n\
        ;;Vin;1;V\n# frequency next\n;;Frequency;159;Hz\n";
    let got = import(text).unwrap();
    let Problem::Rc(s) = got.entries[0].problem else {
        panic!()
    };
    assert_eq!(s.input.output, RcOutput::HighPass);
    assert!(close(s.input.resistance_ohm(), 1000.0));
}

#[test]
fn every_mistake_is_reported_at_once_with_its_row() {
    let text = "Problem,Circuit,Item,Given,Unit\n\
        1,RC,Filter,Sideways,\n1,RC,R,-5,Ω\n1,RC,C,abc,nF\n1,RC,Vin,5,V\n\
        2,XY,R,1,Ω\n\
        3,RL,Filter,High-pass,\n3,RL,R,1,k\n3,RL,L,10,mH\n3,RL,Rw,0,Ω\n3,RL,Vin,1,V\n3,RL,Frequency,1,k\n";
    let e = errors(text);
    let all = e.join("\n");
    assert!(
        all.contains(
            "Row 2: Problem 1: Filter: \"Sideways\" is not recognized (use Low-pass, High-pass)"
        ),
        "{all}"
    );
    assert!(
        all.contains("Problem 1: C: \"abc\" is not a number"),
        "{all}"
    );
    assert!(all.contains("Frequency is missing"), "{all}");
    assert!(all.contains("Problem 2") && all.contains("\"XY\""), "{all}");
    assert!(
        all.contains("Problem 3") && all.contains("Rw must be greater than zero"),
        "{all}"
    );
}

#[test]
fn a_wrong_unit_is_caught() {
    let e = errors(&MINIMAL.replace("100,nF", "100,nH"));
    assert!(e.iter().any(|m| m.contains("does not fit")), "{e:?}");
}

#[test]
fn unknown_items_and_answers_only_warn() {
    let mut text = FULL.to_string();
    text.push_str(
        "1,RC,Given,Colour,Blue,,,\n1,RC,CUTOFF,Cutoff fc,,338,Hz\n1,RC,NOPE,Nothing,,5,Hz\n",
    );
    let got = import(&text).unwrap();
    assert_eq!(got.warnings.len(), 2, "{:?}", got.warnings);
    let i = got.entries[0]
        .problem
        .lines()
        .iter()
        .position(|l| l.item == "Cutoff fc")
        .unwrap();
    assert_eq!(got.entries[0].answers[i], "338");
}

#[test]
fn answers_find_their_question_without_a_section_too() {
    let mut text = FULL.to_string();
    text.push_str("1,RC,,Cutoff fc,,338,Hz\n");
    let got = import(&text).unwrap();
    assert_eq!(got.entries[0].answers[0], "338");
}

#[test]
fn grid_answers_are_told_apart() {
    let mut entries = set(1, 9);
    entries[0] = Entry::new(Problem::random(Circuit::Rc, &mut Rng::from_seed(2)));
    let lines = entries[0].problem.lines();
    for (i, a) in entries[0].answers.iter_mut().enumerate() {
        *a = format!("{}", i + 1);
    }
    let back = import(&export(&entries, Export::WITH_ANSWERS)).unwrap();
    assert_eq!(back.entries[0].answers, entries[0].answers);
    // Gain appears in the "AT f" section and in six grid rows; all are distinct questions.
    assert!(lines.iter().filter(|l| l.item.ends_with("Gain")).count() >= 7);
}

#[test]
fn color_problems_read_bands_loosely_and_warn_about_rounding() {
    let text = "Problem,Circuit,Item,Given,Unit\n1,colour code,Resistor A bands,\"yellow, violet / red - gray\",\n\
        1,,Resistor B value,4.75,kΩ\n1,,Resistor B tolerance,5,%\n";
    let got = import(text).unwrap();
    let Problem::Color(p) = got.entries[0].problem else {
        panic!()
    };
    assert_eq!(
        p.read.as_array().map(|c| c.name()),
        ["Yellow", "Violet", "Red", "Gray"]
    );
    assert!(close(p.choose.resistance_ohm(), 4800.0) || close(p.choose.resistance_ohm(), 4700.0));
    assert_eq!(got.warnings.len(), 1, "{:?}", got.warnings);
    let e = errors(&text.replace("yellow, violet / red - gray", "black red red gold"));
    assert!(e.iter().any(|m| m.contains("four colors")), "{e:?}");
    let e = errors(&text.replace(",5,%", ",3,%"));
    assert!(e.iter().any(|m| m.contains("tolerance")), "{e:?}");
}

#[test]
fn color_band_answers_are_names_graded_in_any_case() {
    let line = Line {
        section: String::new(),
        item: String::new(),
        kind: Kind::Band(BandColor::Gold),
    };
    assert_eq!(line.grade("gold"), Verdict::Correct);
    assert_eq!(line.grade(" GOLD "), Verdict::Correct);
    assert_eq!(line.grade("silver"), Verdict::Incorrect);
    assert_eq!(line.grade("pink"), Verdict::Invalid);
    assert_eq!(line.grade(""), Verdict::Blank);
}

#[test]
fn formulas_typed_as_answers_are_defused_and_restored() {
    assert_eq!(guard("=1+1"), "'=1+1");
    assert_eq!(guard("@x"), "'@x");
    assert_eq!(guard("-3.01"), "-3.01"); // a real negative number is left alone
    assert_eq!(guard("-cmd"), "'-cmd");
    assert_eq!(guard("338"), "338");
    assert_eq!(unguard("'=1+1"), "=1+1");
    assert_eq!(unguard("'quoted"), "'quoted");
    let mut e = set(1, 1);
    e[0].answers[0] = "=2+2".into();
    let text = export(&e, Export::WITH_ANSWERS);
    assert!(text.contains("'=2+2"));
    assert_eq!(import(&text).unwrap().entries[0].answers[0], "=2+2");
}

#[test]
fn same_problem_label_on_separate_rows_is_one_problem_and_order_is_kept() {
    let a = MINIMAL.replace("1,RC", "B,RC");
    let b = MINIMAL
        .replace("1,RC", "A,RC")
        .lines()
        .skip(1)
        .collect::<Vec<_>>()
        .join("\n");
    let text = format!("{a}{b}\nB,RC,Rw,1,\n");
    let got = import(&text).unwrap();
    assert_eq!(got.entries.len(), 2);
    assert_eq!(got.warnings.len(), 1); // Rw is not an RC item
}

#[test]
fn broken_files_are_explained_not_crashed_on() {
    assert!(errors("").join(" ").contains("empty"));
    assert!(errors("Foo,Bar\n1,2").join(" ").contains("Problem"));
    assert!(errors("Problem,Circuit,Item,Given\n")
        .join(" ")
        .contains("no problems"));
    assert!(errors("Problem,Circuit,Item,Given\n1,RC,\"R,5")
        .join(" ")
        .contains("quote"));
}

#[test]
fn too_many_problems_are_refused() {
    let mut text = String::from("Problem,Circuit,Item,Given\n");
    for n in 0..=MAX_PROBLEMS {
        text.push_str(&format!("{n},RC,R,1\n"));
    }
    assert!(errors(&text).join(" ").contains("most allowed"));
}

#[test]
fn hand_edited_extremes_never_panic() {
    // Wild but parseable values: every outcome must be Ok or a clean error.
    let values = [
        "0", "-1", "1e-15", "1e15", "1e16", "5e-324", "1p", "999T", "0.000001",
    ];
    for circuit in ["RC", "RL", "LCR", "AC+DC"] {
        let items: &[&str] = match circuit {
            "RC" => &["R", "C", "Vin", "Frequency"],
            "RL" => &["R", "L", "Rw", "Vin", "Frequency"],
            "LCR" => &["R", "L", "Rw", "C", "Vin", "Frequency"],
            _ => &[
                "V2",
                "Vin",
                "R1",
                "R2",
                "R3",
                "R4",
                "R5",
                "C1",
                "C2",
                "Frequency",
            ],
        };
        for v in values {
            for hit in 0..items.len() {
                let mut text = String::from("Problem,Circuit,Item,Given\n");
                text.push_str(&format!("1,{circuit},Filter,Low-pass\n"));
                for (i, item) in items.iter().enumerate() {
                    let value = if i == hit { v } else { "1" };
                    text.push_str(&format!("1,{circuit},{item},{value}\n"));
                }
                if let Ok(got) = import(&text) {
                    // Whatever loaded must be workable end to end.
                    for e in got.entries {
                        for l in e.problem.lines() {
                            let _ = (l.key(), l.grade("1"));
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn generated_sets_cycle_through_the_circuits_or_stick_to_one() {
    let mixed = set(10, 8);
    for (n, e) in mixed.iter().enumerate() {
        assert_eq!(e.problem.circuit(), Circuit::ALL[n % 5]);
    }
    let only = generate(Some(Circuit::Lcr), 7, &mut Rng::from_seed(1));
    assert!(only.len() == 7 && only.iter().all(|e| e.problem.circuit() == Circuit::Lcr));
    assert_eq!(
        generate(None, 10_000, &mut Rng::from_seed(1)).len(),
        MAX_PROBLEMS
    );
}

#[test]
fn every_circuit_is_known_by_its_own_name_and_listed_when_one_is_not() {
    for c in Circuit::ALL {
        assert_eq!(Circuit::parse(c.name()), Some(c));
    }
    let found = errors("Problem,Circuit,Item,Given\n1,ZZ,R,1\n");
    assert!(
        found[0].contains("is not one of RC, RL, LCR, AC+DC or Color code."),
        "{found:?}"
    );
}
