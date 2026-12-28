use super::rolled::{diode_kind_of, qspice_text, schematic_text};
use super::*;
use crate::model::lcr::LcrOutput;
use crate::model::supply::DiodeKind;
use crate::model::units::{format_value, VoltageKind};
use crate::netlist::{Analysis, Plan};
use crate::pages::{
    bjt_page::{BjtPage, Polarity, Setup, Timing},
    caps_page::CapsPage,
    coupled_page::CoupledPage,
    divider_page::DividerPage,
    inds_page::IndsPage,
    lcr_page::LcrPage,
    rc_page::RcPage,
    rl_page::RlPage,
    supply_page::SupplyPage,
    transformer_page::TransformerPage,
    xc_page::XcPage,
    xl_page::XlPage,
    xlcr_page::XlcrPage,
};
use crate::plot::{Model, PlotEvent};
use crate::schematic::{parts, Schematic};
use crate::simulator::netlister::SimJob;
use iced::widget::Column;

fn healthy<C: Circuit>() {
    let s = CalcState::<C>::new();
    assert!(
        s.error.is_none(),
        "default inputs should be valid: {:?}",
        s.error
    );
    assert!(s.parsed.is_some() && s.operating_point.is_some());
    // Table sanity: unique keys, exactly one frequency field and at most one AC voltage.
    let keys: std::collections::HashSet<_> = C::FIELDS.iter().map(|f| f.key).collect();
    assert_eq!(keys.len(), C::FIELDS.len());
    let count = |kind| C::FIELDS.iter().filter(|f| f.kind == kind).count();
    assert!(count(FieldKind::Frequency) <= 1);
    // A DC circuit has plain fields for its voltages, so no RMS/peak choice.
    assert!(count(FieldKind::Voltage) <= 1);
    // The output always comes from OUTPUTS: the default, the pickers and the switch.
    assert!(C::OUTPUTS.contains(&C::default_output()));
    for output in C::OUTPUTS {
        for (label, choices) in C::pickers(*output) {
            assert!(
                choices.iter().any(|c| c.value == *output),
                "the {label} picker must contain the current output"
            );
            for c in choices {
                assert!(
                    C::OUTPUTS.contains(&c.value),
                    "the {label} picker offers {} which is not in OUTPUTS",
                    c.value
                );
            }
        }
    }
    if C::SWITCH_LABEL.is_some() {
        for output in C::OUTPUTS {
            let (off, on) = C::switch_pair(*output).expect("SWITCH_LABEL needs a pair");
            assert!(
                *output == off || *output == on,
                "{output} is not in its pair"
            );
            assert!(C::OUTPUTS.contains(&off) && C::OUTPUTS.contains(&on));
        }
    }
    // Every drawing loads, and every {placeholder} in it is something this page fills in.
    // This is what keeps the layouts and the field tables from drifting apart. A drawing
    // for a resizable network may only name the fields in use at that part count.
    for output in C::OUTPUTS {
        let counts: Vec<usize> = match C::part_limits(*output) {
            Some(l) => {
                assert!(l.min <= l.initial && l.initial <= l.max, "{output}");
                (l.min..=l.max).collect()
            }
            None => vec![0],
        };
        for parts in counts {
            let file = C::schematic_for(*output, parts);
            let Ok(schematic) = Schematic::load(file) else {
                eprintln!("skipped: {file} is not in assets/schematics yet");
                continue;
            };
            let used = C::used_fields(*output, parts).min(C::FIELDS.len());
            let in_use: std::collections::HashSet<_> = C::FIELDS
                .iter()
                .take(used)
                .map(|f| f.key)
                .filter(|key| C::shows_field(*output, key))
                .collect();
            for name in schematic.placeholders() {
                assert!(
                    name == "voltage_kind"
                        || name == "diode_type"
                        || name == "source"
                        || C::derived_values(&|_| None).iter().any(|(k, _)| *k == name)
                        || in_use.contains(name.as_str()),
                    "{file} uses {{{name}}}, which the page does not supply \
                     for {output} with {parts} parts"
                );
            }
        }
    }
    // Rolling the drawing with these inputs gives a file that still parses and has
    // nothing left to fill in — the voltage rolls in as the peak amplitude Vamp takes.
    if let Ok((_, bytes)) = s.roll() {
        let left = crate::schematic::placeholders_in(&bytes).unwrap();
        assert!(
            left.is_empty(),
            "{} rolls with {left:?} unfilled",
            s.current_drawing()
        );
        let doc = qs_viewer::parse::parse(&bytes).unwrap();
        for (name, value) in parts::of(&doc) {
            assert!(
                !parts::is_stand_in(value),
                "{} rolls with {name} still {value}",
                s.current_drawing()
            );
        }
    }
    // And every file the page has loaded is one of its drawings.
    let drawings = CalcState::<C>::drawings();
    assert!(s.schematics.keys().all(|f| drawings.contains(f)));
}

#[test]
fn the_switch_page_shows_one_pair_of_timing_boxes_and_every_other_setting() {
    let mut s = CalcState::<BjtPage>::new();
    let shown = |s: &CalcState<BjtPage>| -> Vec<&str> {
        (0..BjtPage::FIELDS.len())
            .filter(|i| s.box_shown(*i))
            .map(|i| BjtPage::FIELDS[i].key)
            .collect()
    };
    let rest = ["vcc", "vin", "vlow", "load", "base", "beta"];
    assert_eq!(shown(&s), [&["frequency", "duty"][..], &rest].concat());
    s.update(CalcMsg::Output(Setup::new(Polarity::Npn, Timing::OnOff)));
    assert_eq!(shown(&s), [&["on_time", "off_time"][..], &rest].concat());
}

#[test]
fn picking_pnp_shows_its_drawing_and_a_drive_high_that_follows_vcc() {
    use crate::model::transistor::Region;
    let mut s = CalcState::<BjtPage>::new();
    let at = |key: &str| BjtPage::FIELDS.iter().position(|f| f.key == key).unwrap();
    s.update(CalcMsg::Output(Setup::new(
        Polarity::Pnp,
        Timing::FrequencyDuty,
    )));
    assert_eq!(s.current_drawing(), "bjt_switch_pnp.qsch");
    assert!(s.box_shown(at("vhigh")) && !s.box_shown(at("vin")));
    assert!(s.error.is_none(), "{:?}", s.error);
    let off = |s: &CalcState<BjtPage>| s.operating_point.unwrap().off.unwrap().region;
    assert_eq!(off(&s), Region::Cutoff);

    s.update(CalcMsg::Field(at("vcc"), "24".into()));
    assert_eq!(s.number("vhigh"), Some(24.0));
    assert_eq!(off(&s), Region::Cutoff);
    s.update(CalcMsg::Field(at("vhigh"), "5".into()));
    assert_ne!(off(&s), Region::Cutoff);

    // The load is on while V1 is low.
    s.update(CalcMsg::Field(at("duty"), "25".into()));
    assert!((s.operating_point.unwrap().duty - 0.75).abs() < 1e-3);

    let job = s.sim_job(Analysis::Transient).unwrap();
    let drawing = String::from_utf8_lossy(&job.drawing.unwrap()).into_owned();
    assert!(drawing.contains("PNP(BF=100)"), "{drawing}");
    assert!(job.builtin.contains("Q1 Vout B VCC QSW"), "{}", job.builtin);
}

#[test]
fn frequency_duty_and_on_off_times_stay_in_step() {
    let mut s = CalcState::<BjtPage>::new();
    let at = |key: &str| BjtPage::FIELDS.iter().position(|f| f.key == key).unwrap();
    let mut edit = |key: &str, text: &str| {
        s.update(CalcMsg::Field(at(key), text.into()));
        ["frequency", "duty", "on_time", "off_time"].map(|k| s.number(k).unwrap())
    };
    let close = |got: [f64; 4], want: [f64; 4]| {
        let ok = got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 1e-3 * w);
        assert!(ok, "{got:?} is not {want:?}");
    };
    close(edit("duty", "25"), [1000.0, 25.0, 250e-6, 750e-6]);
    close(edit("frequency", "2k"), [2000.0, 25.0, 125e-6, 375e-6]);
    close(edit("on_time", "625u"), [1000.0, 62.5, 625e-6, 375e-6]);
    close(edit("off_time", "1.875m"), [400.0, 25.0, 625e-6, 1.875e-3]);
    // A duty cycle of 100 % is not a square wave: the times stay and the page says so.
    close(edit("duty", "100"), [400.0, 100.0, 625e-6, 1.875e-3]);
    assert!(s.error.is_some());
}

#[test]
fn switching_between_the_two_timing_entries_converts_each_way() {
    let mut s = CalcState::<BjtPage>::new();
    let at = |key: &str| BjtPage::FIELDS.iter().position(|f| f.key == key).unwrap();
    let values = |s: &CalcState<BjtPage>| {
        ["frequency", "duty", "on_time", "off_time"].map(|k| s.number(k).unwrap())
    };
    let close = |got: [f64; 4], want: [f64; 4]| {
        let ok = got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 1e-3 * w);
        assert!(ok, "{got:?} is not {want:?}");
    };
    s.update(CalcMsg::Output(Setup::new(Polarity::Npn, Timing::OnOff)));
    close(values(&s), [1000.0, 50.0, 500e-6, 500e-6]);
    s.update(CalcMsg::Field(at("on_time"), "300u".into()));
    s.update(CalcMsg::Field(at("off_time"), "100u".into()));
    s.update(CalcMsg::Output(Setup::new(
        Polarity::Npn,
        Timing::FrequencyDuty,
    )));
    close(values(&s), [2500.0, 75.0, 300e-6, 100e-6]);
    // A box left unusable is worked out again, not left to fail out of sight.
    s.update(CalcMsg::Field(at("duty"), "100".into()));
    s.update(CalcMsg::Output(Setup::new(Polarity::Npn, Timing::OnOff)));
    close(values(&s), [2500.0, 75.0, 300e-6, 100e-6]);
    assert!(s.error.is_none(), "{:?}", s.error);
    s.update(CalcMsg::Field(at("on_time"), "".into()));
    s.update(CalcMsg::Output(Setup::new(
        Polarity::Npn,
        Timing::FrequencyDuty,
    )));
    close(values(&s), [2500.0, 75.0, 300e-6, 100e-6]);
    assert!(s.error.is_none(), "{:?}", s.error);
}

#[test]
fn the_discharge_mode_has_its_own_boxes_drawing_and_a_dc_source() {
    use crate::pages::charge_page::{ChargePage, Mode};
    let mut s = CalcState::<ChargePage>::new();
    let shown = |s: &CalcState<ChargePage>| -> Vec<&str> {
        (0..ChargePage::FIELDS.len())
            .filter(|i| s.box_shown(*i))
            .map(|i| ChargePage::FIELDS[i].key)
            .collect()
    };
    let charge = ["vin", "v0", "resistance", "capacitance", "time", "target"];
    assert_eq!(shown(&s), charge);
    s.update(CalcMsg::Output(Mode::Discharge));
    let discharge = ["vd", "vc0", "resistance", "capacitance", "time", "target_d"];
    assert_eq!(shown(&s), discharge);
    assert_eq!(s.current_drawing(), "cap_discharge.qsch");
    let point = s.operating_point.unwrap().point;
    assert!((point.capacitor_v - 12.0 * (-1.0f64).exp()).abs() < 1e-6);
    assert!((point.to_target_s.unwrap() - 4f64.ln()).abs() < 1e-6);
    let job = s.sim_job(Analysis::Transient).unwrap();
    let drawing = String::from_utf8_lossy(&job.drawing.unwrap()).into_owned();
    assert!(drawing.contains(".ic V(Vout)=12"), "{drawing}");
    assert!(drawing.contains("symbol Vsin"), "{drawing}");
    assert!(job.builtin.contains("V1 N01 0 0e0\n"), "{}", job.builtin);
}

#[test]
fn the_charge_circuit_is_a_dc_source_with_an_initial_condition() {
    use crate::pages::charge_page::ChargePage;
    let job = CalcState::<ChargePage>::new()
        .sim_job(Analysis::Transient)
        .unwrap();
    let drawing = String::from_utf8_lossy(&job.drawing.unwrap()).into_owned();
    assert!(drawing.contains(".ic V(Vout)=0"), "{drawing}");
    for deck in [&drawing, &job.builtin] {
        assert!(!deck.contains("PULSE"), "{deck}");
    }
    assert!(job.builtin.contains("V1 N01 0 1.2e1\n"), "{}", job.builtin);
}

#[test]
fn rolled_values_are_spelled_for_qspice() {
    assert_eq!(qspice_text("1M"), "1Meg");
    assert_eq!(qspice_text("SIN 0 1.4 2.5M"), "SIN 0 1.4 2.5Meg");
    assert_eq!(qspice_text("4.7µ"), "4.7u");
    assert_eq!(qspice_text("10m"), "10m");
}

#[test]
fn the_drawing_is_netlisted_only_when_it_shows_the_whole_circuit() {
    let text = |job: SimJob| {
        job.drawing
            .map(|b| String::from_utf8_lossy(&b).into_owned())
    };
    let mut rc = CalcState::<RcPage>::new();
    rc.update(CalcMsg::Field(2, "1M".into()));
    let sweep = text(rc.sim_job(Analysis::Ac).unwrap()).unwrap();
    assert!(
        sweep.contains("\"AC =1\"") && sweep.contains("\"1Meg\""),
        "{sweep}"
    );
    let wave = text(rc.sim_job(Analysis::Transient).unwrap()).unwrap();
    assert!(wave.contains("SIN 0 1.414214 1k"), "{wave}");

    assert!(text(
        CalcState::<BjtPage>::new()
            .sim_job(Analysis::Transient)
            .unwrap()
    )
    .is_ok());
    // The RL drawing has the winding resistor, which SPICE cannot take as 0 Ω.
    let mut rl = CalcState::<RlPage>::new();
    assert!(text(rl.sim_job(Analysis::Ac).unwrap()).is_ok());
    let winding = RlPage::FIELDS.iter().position(|f| f.key == "winding");
    rl.update(CalcMsg::Field(winding.unwrap(), "0".into()));
    for gap in [
        rl.sim_job(Analysis::Ac),
        CalcState::<SupplyPage>::new().sim_job(Analysis::Transient),
    ] {
        assert!(gap.unwrap().drawing.is_err());
    }
}

#[test]
fn the_bjt_drawing_rolls_a_complete_pulse_source() {
    let s = CalcState::<BjtPage>::new();
    let (_, bytes) = s.roll().unwrap();
    let text = String::from_utf8_lossy(&bytes);
    let spec = text
        .split('"')
        .find(|t| t.starts_with("PULSE"))
        .expect("the drawing's drive source");
    // A PULSE source needs all its parameters: a value of `PULSE {vin}` rolls to
    // `PULSE 5`, which QSPICE cannot simulate and so produces no waveform.
    assert!(spec.starts_with("PULSE 0 "), "{spec}");
    assert!(!spec.contains('{'), "{spec} has unfilled placeholders");
    assert!(
        spec.matches(' ').count() >= 6,
        "{spec} is missing PULSE parameters"
    );
}

#[test]
fn each_lcr_drawing_puts_the_winding_and_the_load_on_the_right_resistor() {
    let mut s = CalcState::<LcrPage>::new();
    for output in LcrPage::OUTPUTS {
        s.update(CalcMsg::Output(*output));
        let bytes = s.roll().unwrap().1;
        let doc = qs_viewer::parse::parse(&bytes).unwrap();
        let shown = parts::of(&doc);
        let value = |name| shown.iter().find(|(n, _)| *n == name).unwrap().1;
        let (load, winding) = match output {
            LcrOutput::LowPass => ("R1", "R2"),
            _ => ("R2", "R1"),
        };
        let values = s.roll_values();
        let field = |key| &values.iter().find(|(k, _)| k == key).unwrap().1;
        assert_eq!(value(load), field("resistance"), "{output}");
        assert_eq!(value(winding), field("winding"), "{output}");
    }
}

#[test]
fn the_transformer_and_rl_drawings_are_netlisted_with_every_value() {
    let netlisted = |job: Result<SimJob, String>| job.unwrap().drawing.unwrap();
    let mut transformer = CalcState::<TransformerPage>::new();
    for output in TransformerPage::OUTPUTS {
        transformer.update(CalcMsg::Output(*output));
        netlisted(transformer.sim_job(Analysis::Ac));
    }
    let mut rl = CalcState::<RlPage>::new();
    for output in RlPage::OUTPUTS {
        rl.update(CalcMsg::Output(*output));
        netlisted(rl.sim_job(Analysis::Transient));
    }
}

#[test]
fn every_page_starts_valid() {
    healthy::<RcPage>();
    healthy::<DividerPage>();
    healthy::<LcrPage>();
    healthy::<RlPage>();
    healthy::<CoupledPage>();
    healthy::<XcPage>();
    healthy::<XlPage>();
    healthy::<XlcrPage>();
    healthy::<CapsPage>();
    healthy::<SupplyPage>();
    healthy::<BjtPage>();
    healthy::<crate::pages::charge_page::ChargePage>();
    healthy::<IndsPage>();
    healthy::<TransformerPage>();
}

#[test]
fn the_dc_divider_page_uses_the_entered_values() {
    let mut s = CalcState::<DividerPage>::new();
    let point = s.operating_point.unwrap();
    assert!((point.output_v - 6.0).abs() < 1e-9);
    assert!((point.current_a - 0.0006).abs() < 1e-12);

    s.update(CalcMsg::Field(0, "10".into()));
    s.update(CalcMsg::Field(1, "1k".into()));
    s.update(CalcMsg::Field(2, "3k".into()));
    let point = s.operating_point.unwrap();
    assert!((point.output_v - 7.5).abs() < 1e-9);
    assert!((point.current_a - 0.0025).abs() < 1e-12);
    let wave = DividerPage::waveform(&s.parsed.unwrap().0).unwrap();
    assert_eq!(wave.traces.len(), 2);
    assert!(wave.traces[1].points.iter().all(|(_, v)| *v == 7.5));

    s.update(CalcMsg::Field(1, "0".into()));
    assert!(s.error.is_some());
}

#[test]
fn adding_and_removing_capacitors_stays_within_the_limits() {
    use crate::model::capnet::{CapTopology, MAX_CAPS};
    let mut s = CalcState::<CapsPage>::new();
    // Starts as three in series.
    assert_eq!(s.parts_now(), 3);
    assert_eq!(s.parsed.unwrap().0.count, 3);
    assert!(s.update(CalcMsg::AddPart)); // changes the curve
    assert_eq!(s.parsed.unwrap().0.count, 4);
    for _ in 0..10 {
        s.update(CalcMsg::AddPart);
    }
    assert_eq!(s.parts_now(), MAX_CAPS);
    for _ in 0..10 {
        s.update(CalcMsg::RemovePart);
    }
    // A series network never goes below two.
    assert_eq!(s.parts_now(), 2);
    assert_eq!(s.parsed.unwrap().0.count, 2);
    assert!(s.error.is_none());

    // Each wiring keeps its own count, and the bank needs three at least.
    s.update(CalcMsg::Output(CapTopology::SeriesBank));
    assert_eq!(s.parts_now(), 3);
    for _ in 0..5 {
        s.update(CalcMsg::RemovePart);
    }
    assert_eq!(s.parsed.unwrap().0.count, 3);
    s.update(CalcMsg::Output(CapTopology::Series));
    assert_eq!(s.parts_now(), 2, "series kept its own count");

    // The fixed pair network has no count to change.
    s.update(CalcMsg::Output(CapTopology::SeriesPair));
    s.update(CalcMsg::AddPart);
    assert_eq!(s.parsed.unwrap().0.count, 3);
}

#[test]
fn inductor_networks_add_and_remove_inductors_within_their_limits() {
    use crate::model::indnet::{IndTopology, MAX_INDS};
    let mut s = CalcState::<IndsPage>::new();
    assert_eq!(s.parsed.unwrap().0.count, 3);
    for _ in 0..10 {
        s.update(CalcMsg::AddPart);
    }
    assert_eq!(s.parsed.unwrap().0.count, MAX_INDS);
    for _ in 0..10 {
        s.update(CalcMsg::RemovePart);
    }
    assert_eq!(s.parsed.unwrap().0.count, 2);
    s.update(CalcMsg::Output(IndTopology::SeriesBank));
    for _ in 0..5 {
        s.update(CalcMsg::RemovePart);
    }
    assert_eq!(s.parsed.unwrap().0.count, 3, "the bank needs three");
    s.update(CalcMsg::Output(IndTopology::SeriesPair));
    s.update(CalcMsg::AddPart);
    assert_eq!(s.parsed.unwrap().0.count, 3, "the pair network is fixed");
    // Hidden boxes are not parsed.
    s.update(CalcMsg::Output(IndTopology::Parallel));
    s.update(CalcMsg::Field(5, "junk".into())); // l4, not in a 3-part network
    assert!(s.error.is_none(), "{:?}", s.error);
}

#[test]
fn a_removed_capacitors_box_is_not_parsed() {
    // C3's box holds junk, but with two capacitors it is not in the circuit.
    let mut s = CalcState::<CapsPage>::new();
    s.update(CalcMsg::Field(4, "junk".into())); // c3
    assert_eq!(s.error.as_deref(), Some("C3 must be a valid number"));
    s.update(CalcMsg::RemovePart);
    assert!(s.error.is_none(), "{:?}", s.error);
    // Adding it back brings the junk back into play, so the box is not silently reset.
    s.update(CalcMsg::AddPart);
    assert_eq!(s.error.as_deref(), Some("C3 must be a valid number"));
}

#[test]
fn pages_without_part_limits_ignore_add_and_remove() {
    let mut s = CalcState::<RcPage>::new();
    let before = s.texts.clone();
    s.update(CalcMsg::AddPart);
    s.update(CalcMsg::RemovePart);
    assert_eq!(s.texts, before);
    assert!(s.error.is_none() && s.parsed.is_some());
}

#[test]
fn coupled_defaults_come_from_the_reference_circuit() {
    let s = CalcState::<CoupledPage>::new();
    let by_key: Vec<_> = CoupledPage::FIELDS
        .iter()
        .zip(&s.texts)
        .map(|(f, t)| (f.key, t.as_str()))
        .collect();
    assert_eq!(
        by_key,
        [
            ("frequency", "87.226"),
            ("voltage", "2.262742"), // 3.2 V peak, as RMS
            ("r1", "50"),
            ("c1", "4.7µ"),
            ("r2", "119"),
            ("vdc", "10"),
            ("r5", "274"),
            ("r3", "0"),
            ("r4", "789"),
            ("c2", "22.6n"),
        ]
    );
}

#[test]
fn only_curve_fields_reset_the_view() {
    let curve = |i| CalcState::<CoupledPage>::changes_curve(&CalcMsg::Field(i, "1".into()));
    let name_of = |i: usize| CoupledPage::FIELDS[i].key;
    for i in 0..CoupledPage::FIELDS.len() {
        let expected = !matches!(name_of(i), "frequency" | "voltage" | "vdc");
        assert_eq!(curve(i), expected, "field {}", name_of(i));
    }
    assert!(!CalcState::<CoupledPage>::changes_curve(&CalcMsg::Plot(
        PlotEvent::Hover(None)
    )));
    assert!(CalcState::<RcPage>::changes_curve(&CalcMsg::Output(
        crate::model::rc::RcOutput::LowPass
    )));
}

#[test]
fn update_keeps_zoom_for_frequency_but_recenters_for_components() {
    let mut s = CalcState::<RcPage>::new();
    s.plot_ui.view = Some((1.0, 2.0));
    assert!(!s.update(CalcMsg::Field(0, "2000".into()))); // frequency
    assert_eq!(s.plot_ui.view, Some((1.0, 2.0)));
    assert!(s.update(CalcMsg::Field(2, "470".into()))); // resistance
    assert_eq!(s.plot_ui.view, None);
}

#[test]
fn bad_text_reports_the_field_name_and_clears_the_plot() {
    let mut s = CalcState::<RlPage>::new();
    s.update(CalcMsg::Field(4, "abc".into())); // winding
    assert_eq!(
        s.error.as_deref(),
        Some("Winding resistance must be a valid number")
    );
    assert!(s.parsed.is_none());
}

fn capacitance_of(s: &CalcState<RcPage>) -> f64 {
    s.parsed.unwrap().0.capacitance_f()
}

#[test]
fn bare_numbers_are_base_units_and_prefixed_ones_are_absolute() {
    let mut s = CalcState::<RcPage>::new();
    let cap = 3; // "capacitance", base SI: farads
    s.update(CalcMsg::Field(cap, "0.0001".into()));
    assert!((capacitance_of(&s) - 100e-6).abs() < 1e-15); // 100 µF
    s.update(CalcMsg::Field(cap, "100n".into()));
    assert!((capacitance_of(&s) - 100e-9).abs() < 1e-18); // 100 nF
    s.update(CalcMsg::Field(cap, "2.2u".into()));
    assert!((capacitance_of(&s) - 2.2e-6).abs() < 1e-15);
    s.update(CalcMsg::Field(cap, "0.1µF".into()));
    assert!((capacitance_of(&s) - 0.1e-6).abs() < 1e-15);
    s.update(CalcMsg::Field(2, "4.7k".into())); // resistance, in Ω
    assert!((s.parsed.unwrap().0.resistance_ohm() - 4700.0).abs() < 1e-9);
    s.update(CalcMsg::Field(0, "1.5k".into())); // frequency
    assert!((s.parsed.unwrap().1 - 1500.0).abs() < 1e-9);
}

#[test]
fn henries_and_volts_understand_prefixes() {
    let mut s = CalcState::<RlPage>::new();
    s.update(CalcMsg::Field(3, "0.01".into())); // inductance, base SI: henries
    assert!((s.parsed.unwrap().0.inductance_h() - 0.01).abs() < 1e-15);
    s.update(CalcMsg::Field(3, "10m".into())); // 10 mH, typed with a prefix
    assert!((s.parsed.unwrap().0.inductance_h() - 0.01).abs() < 1e-15);
    s.update(CalcMsg::Field(3, "0.5".into())); // 0.5 H
    assert!((s.parsed.unwrap().0.inductance_h() - 0.5).abs() < 1e-15);
    s.update(CalcMsg::Field(1, "500m".into())); // 500 mV RMS
    assert!((s.parsed.unwrap().0.voltage_rms() - 0.5).abs() < 1e-12);
}

#[test]
fn the_diode_dropdown_reads_the_field_box_back() {
    assert_eq!(diode_kind_of("0.7"), Some(DiodeKind::Silicon));
    // The box may hold the drop in engineering notation, as the defaults do.
    assert_eq!(diode_kind_of("700m"), Some(DiodeKind::Silicon));
    assert_eq!(diode_kind_of("0.3"), Some(DiodeKind::Germanium));
    assert_eq!(diode_kind_of("0.2"), Some(DiodeKind::Schottky));
    assert_eq!(diode_kind_of("0.5"), None);
    assert_eq!(diode_kind_of("junk"), None);
    // Picking a type writes its drop, so the model sees the same number.
    assert_eq!(DiodeKind::Schottky.drop(), 0.2);
    assert_eq!(format_value(DiodeKind::Germanium.drop()), "0.3");
}

#[test]
fn schematic_shows_every_number_in_engineering_notation() {
    let cap = &RcPage::FIELDS[3]; // capacitance
    assert_eq!(schematic_text(cap, "100n"), "100n");
    assert_eq!(schematic_text(cap, "0.1µF"), "100n");
    // Bare input is normalised too: same circuit, shorter drawing.
    assert_eq!(schematic_text(cap, "0.0000001"), "100n");
    assert_eq!(schematic_text(cap, "4.70"), "4.7");
    // Junk is not a number, so it is left for the user to see.
    assert_eq!(schematic_text(cap, "junk"), "junk");
}

#[test]
fn switching_voltage_unit_converts_text_and_keeps_the_circuit() {
    let mut s = CalcState::<RcPage>::new();
    let before = s.parsed.unwrap().0.voltage_rms();
    s.set_voltage_kind(VoltageKind::Peak);
    assert_eq!(s.texts[1], "1.414214");
    assert!((s.parsed.unwrap().0.voltage_rms() - before).abs() < 1e-5);
}

#[test]
fn switching_voltage_unit_preserves_small_prefixed_input() {
    let mut s = CalcState::<RcPage>::new();
    s.update(CalcMsg::Field(1, "100n".into()));
    s.set_voltage_kind(VoltageKind::Peak);
    assert_eq!(s.texts[1], "141.421356n");
    s.set_voltage_kind(VoltageKind::Rms);
    assert_eq!(s.texts[1], "100n");

    s.update(CalcMsg::Field(1, "2.5u".into()));
    s.set_voltage_kind(VoltageKind::Peak);
    assert_eq!(s.texts[1], "3.535534µ");
    s.set_voltage_kind(VoltageKind::Rms);
    assert_eq!(s.texts[1], "2.5µ");
}

#[test]
fn the_source_label_is_human_and_the_rolled_one_is_qspices() {
    let mut s = CalcState::<RcPage>::new();
    // A bare V reads as RMS; the frequency takes a line of its own.
    assert_eq!(s.source_text(), "1V\n1k Hz");
    let rolled = |s: &CalcState<RcPage>| {
        s.roll_values()
            .iter()
            .find(|(k, _)| k == "source")
            .map(|(_, v)| v.as_str())
            .unwrap()
            .to_owned()
    };
    assert_eq!(rolled(&s), "SIN 0 1.414214 1k");
    s.set_voltage_kind(VoltageKind::Peak);
    assert_eq!(s.source_text(), "1.414214Vpk\n1k Hz");
}

/// A circuit whose inputs validate but whose operating point always fails.
struct BadOp;

impl Circuit for BadOp {
    type Input = ();
    type Op = ();
    type Output = Fixed;

    const BREADCRUMB: &'static str = "test";
    const RESULTS_HEIGHT: Option<f32> = None;
    const FIELDS: &'static [FieldSpec] = &[
        FieldSpec::frequency(|| 1000.0),
        FieldSpec::new("load", "Load", "Load (Ω)", || 1.0),
    ];
    const OUTPUTS: &'static [Fixed] = &[Fixed::Only];

    fn default_output() -> Fixed {
        Fixed::Only
    }
    fn schematic_file(_: Fixed) -> &'static str {
        "rc_lowpass.qsch"
    }
    fn subtitle(_: Fixed) -> &'static str {
        "test circuit"
    }
    fn build(_: &Fields, _: Fixed) {}
    fn validate(_: &()) -> Result<(), String> {
        Ok(())
    }
    fn operating_point(_: &(), _: f64) -> Result<(), String> {
        Err("the operating point does not exist".into())
    }
    fn model(_: ()) -> Option<Model> {
        None
    }
    fn netlist(_: &(), _: &Plan) -> String {
        String::new()
    }
    fn result_lines<'a, M: 'a>(_: (), _: VoltageKind, lines: Column<'a, M>) -> Column<'a, M> {
        lines
    }
}

#[test]
fn an_operating_point_failure_is_reported_not_dropped() {
    let s = CalcState::<BadOp>::new();
    assert!(s.parsed.is_some(), "the inputs still parse");
    assert!(s.operating_point.is_none());
    assert_eq!(
        s.error.as_deref(),
        Some("the operating point does not exist")
    );
}
