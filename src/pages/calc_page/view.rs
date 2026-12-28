//! The layout of a calculator page.

use super::rolled::{diode_kind_of, schematic_text};
use super::{CalcMsg, CalcState, Circuit, FieldKind, PartLimits, Picker, SimUi};
use crate::model::supply::DiodeKind;
use crate::model::units::format_value;
use crate::netlist::Analysis;
use crate::plot::PlotEvent;
use crate::ui::{
    diode_row, inline_field, page_shell, plot_canvas, plot_panel, schematic_view, side_panel,
    voltage_row, wave_canvas, ERROR_RED, LABEL_WIDTH,
};
use iced::{
    widget::{button, column, container, pick_list, row, text, toggler, Column},
    Alignment, Element, Fill, Length, Theme,
};

fn output_picker<'a, C: Circuit>(selected: C::Output) -> Element<'a, CalcMsg<C::Output>> {
    row![
        container(text("Output").size(12)).width(Length::Fixed(LABEL_WIDTH)),
        pick_list(C::OUTPUTS, Some(selected), CalcMsg::Output)
            .text_size(13)
            .padding(6)
            .width(Fill),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

/// A switch between the two entries of [`Circuit::switch_pair`].
fn output_switch<'a, C: Circuit>(
    label: &'static str,
    selected: C::Output,
) -> Element<'a, CalcMsg<C::Output>> {
    let Some((first, second)) = C::switch_pair(selected) else {
        // SWITCH_LABEL on a page without two outputs: a disabled switch, never a panic.
        return toggler(false).label(label).text_size(13).into();
    };
    toggler(second == selected)
        .label(label)
        .text_size(13)
        .on_toggle(move |on| CalcMsg::Output(if on { second } else { first }))
        .into()
}

fn choice_picker<'a, O: Copy + PartialEq + 'static>(
    (label, choices): Picker<O>,
    selected: O,
) -> Element<'a, CalcMsg<O>> {
    let current = choices.iter().find(|c| c.value == selected).copied();
    row![
        container(text(label).size(12)).width(Length::Fixed(LABEL_WIDTH)),
        pick_list(choices, current, |c| CalcMsg::Output(c.value))
            .text_size(13)
            .padding(6)
            .width(Fill),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

/// "Capacitors  3  [Remove] [Add]", with each button off at its limit.
fn parts_row<'a, O: Clone + 'a>(limits: PartLimits, count: usize) -> Element<'a, CalcMsg<O>> {
    row![
        container(text(limits.noun).size(12)).width(Length::Fixed(LABEL_WIDTH)),
        text(count.to_string()).size(13).width(Length::Fixed(24.0)),
        button("Remove")
            .style(button::secondary)
            .on_press_maybe((count > limits.min).then_some(CalcMsg::RemovePart)),
        button("Add")
            .style(button::secondary)
            .on_press_maybe((count < limits.max).then_some(CalcMsg::AddPart)),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

pub fn view<'a, C: Circuit>(
    state: &'a CalcState<C>,
    theme: &Theme,
    refine_step: u8,
    sim: SimUi<'a>,
) -> Element<'a, CalcMsg<C::Output>> {
    let mut side_content: Column<'a, CalcMsg<C::Output>> = column![].spacing(14).width(Fill);
    if C::SHOW_PLOT {
        side_content = side_content.push(drawing(state, theme));
    }
    side_content = side_content
        .push(inputs(state))
        .push(results(state))
        .push(qspice_panel::<C>(sim))
        .push(actions::<C>());
    let side = side_panel(side_content);
    let main = if C::SHOW_PLOT {
        plot(state, refine_step)
    } else {
        drawing(state, theme)
    };

    page_shell(
        C::BREADCRUMB,
        C::subtitle(state.output),
        CalcMsg::Back,
        main,
        side,
    )
}

/// The response over frequency, or for a rectifier the waveforms over time.
fn plot<'a, C: Circuit>(
    state: &'a CalcState<C>,
    refine_step: u8,
) -> Element<'a, CalcMsg<C::Output>> {
    if C::WAVEFORM {
        let wave = state.parsed.and_then(|(input, _)| C::waveform(&input));
        plot_panel(
            wave_canvas(wave, state.plot_ui, CalcMsg::Plot),
            "WAVEFORMS",
            state.plot_ui,
            crate::MAX_STEP,
            CalcMsg::Plot(PlotEvent::View(None)),
        )
    } else {
        let model = state.parsed.and_then(|(input, _)| C::model(input));
        let canvas = plot_canvas(
            model,
            state.parsed.map(|(_, f)| f),
            state.plot_ui,
            refine_step,
            CalcMsg::Plot,
        );
        plot_panel(
            canvas,
            model.map_or("BODE RESPONSE", |m| m.panel_title()),
            state.plot_ui,
            refine_step,
            CalcMsg::Plot(PlotEvent::View(None)),
        )
    }
}

/// The schematic, filled from the same table as the input boxes.
fn drawing<'a, C: Circuit>(
    state: &'a CalcState<C>,
    theme: &Theme,
) -> Element<'a, CalcMsg<C::Output>> {
    let shown: Vec<String> = C::FIELDS
        .iter()
        .zip(&state.texts)
        .map(|(spec, text)| schematic_text(spec, text))
        .collect();
    let mut values: Vec<(&str, &str)> = C::FIELDS
        .iter()
        .zip(&shown)
        .map(|(spec, text)| (spec.key, text.as_str()))
        .collect();
    values.push(("voltage_kind", state.voltage_kind.short()));
    if let Some(kind) = state.diode_kind() {
        values.push(("diode_type", kind.short()));
    }
    let source = state.source_text();
    values.push(("source", source.as_str()));
    let derived = state.derived_values();
    values.extend(derived.iter().map(|(key, value)| (*key, value.as_str())));
    for (part, key) in C::part_keys(state.output) {
        if let Some(&(_, value)) = values.iter().find(|(k, _)| k == key) {
            values.push((part, value));
        }
    }
    let file = C::schematic_for(state.output, state.parts_now());
    let drawing = state.schematics.get(file).unwrap_or(&state.missing);
    schematic_view(&state.schematic_cache, drawing, theme, &values)
}

/// The output pickers and one box for each field in use, under their group headings.
fn inputs<'a, C: Circuit>(state: &'a CalcState<C>) -> Element<'a, CalcMsg<C::Output>> {
    let mut inputs: Column<'a, CalcMsg<C::Output>> = column![].spacing(8).width(Fill);
    let mut group = "";
    let fields = C::FIELDS.iter().zip(&state.texts).enumerate();
    for (i, (spec, value)) in fields.filter(|(i, _)| state.field_in_use(*i)) {
        if spec.group != group {
            inputs = inputs.push(text(spec.group).size(17));
            if group.is_empty() {
                let pickers = C::pickers(state.output);
                if let Some(label) = C::SWITCH_LABEL {
                    inputs = inputs.push(output_switch::<C>(label, state.output));
                } else if pickers.is_empty() && C::OUTPUTS.len() > 1 {
                    inputs = inputs.push(output_picker::<C>(state.output));
                }
                for picker in pickers {
                    inputs = inputs.push(choice_picker(picker, state.output));
                }
                if let Some(limits) = C::part_limits(state.output) {
                    inputs = inputs.push(parts_row(limits, state.parts_now()));
                }
            }
            group = spec.group;
        }
        if !state.box_shown(i) {
            continue;
        }
        let on_change = move |v: String| CalcMsg::Field(i, v);
        inputs = inputs.push(match spec.kind {
            FieldKind::Voltage => {
                voltage_row(value, state.voltage_kind, on_change, CalcMsg::VoltageKind)
            }
            FieldKind::Diode => diode_row(
                diode_kind_of(value).unwrap_or(DiodeKind::Silicon),
                move |k| on_change(format_value(k.drop())),
            ),
            _ => inline_field(spec.label, value, on_change),
        });
    }
    inputs.into()
}

/// The operating point, or why there is none.
fn results<'a, C: Circuit>(state: &'a CalcState<C>) -> Element<'a, CalcMsg<C::Output>> {
    let mut lines = column![text(C::results_title(state.output)).size(13)].spacing(5);
    if let Some(err) = &state.error {
        lines = lines.push(text(err).size(12).color(ERROR_RED));
    } else if let Some(op) = state.operating_point {
        lines = C::result_lines(op, state.voltage_kind, lines);
    }
    let mut results = container(lines).padding(8).width(Fill);
    if let Some(h) = C::RESULTS_HEIGHT {
        results = results.height(Length::Fixed(h));
    }
    results.into()
}

/// The same values as above, run in QSPICE as a sweep or as a waveform at the entered
/// frequency.
fn qspice_panel<'a, C: Circuit>(sim: SimUi<'a>) -> Element<'a, CalcMsg<C::Output>> {
    let run = |label: &'static str, analysis| {
        button(label)
            .style(button::secondary)
            .on_press_maybe(sim.available.then_some(CalcMsg::Simulate(analysis)))
    };
    let ac_sweep = button("AC sweep")
        .style(button::secondary)
        .on_press_maybe((sim.available && C::AC_SWEEP).then_some(CalcMsg::Simulate(Analysis::Ac)));
    let status = if sim.status.is_empty() && !sim.available {
        "QSPICE needs Windows and an install (the Q button, top right)."
    } else {
        sim.status
    };
    let roll = button("Roll .qsch")
        .style(button::secondary)
        .on_press(CalcMsg::RollQsch);
    column![
        text("QSPICE").size(13),
        row![ac_sweep, run("Waveform", Analysis::Transient), roll].spacing(8),
        text(status).size(12).style(text::secondary),
        text(sim.source).size(12).style(text::secondary),
    ]
    .spacing(6)
    .into()
}

fn actions<'a, C: Circuit>() -> Element<'a, CalcMsg<C::Output>> {
    row![
        button("Back").on_press(CalcMsg::Back),
        button("Input guide")
            .style(button::secondary)
            .on_press(CalcMsg::OpenGuide),
    ]
    .spacing(8)
    .into()
}
