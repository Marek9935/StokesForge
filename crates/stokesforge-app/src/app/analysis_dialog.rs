//! The analysis window (#181, mockups M3 to M5) and the confirmation to
//! delete a calculation (M8).
//!
//! A **modal** window (`modal_dialog_with`) with two columns: the settings on
//! the left (`analysis_forms.rs`), the clickable preview on the right
//! (`analysis_preview.rs`), its tools and the computed values. The form lives
//! in `AppState` (`analysis_form_mut`); the window pushes only two actions,
//! `ApplyAnalysis` and `CloseAnalysis`. "Create" (or "Update" when editing)
//! is grayed out while a setting is missing or the preview computation
//! fails; the reason is written in the preview.

use eframe::egui;
use stokesforge_analysis::ops::Warning;
use stokesforge_core::number_format::format_with_uncertainty;

use super::analysis_forms::form_body;
use super::analysis_preview::{preview, PreviewOutcome, Slot};
use super::dialogs::{
    modal_confirm, modal_dialog_with, ConfirmOutcome, DialogFooter, DialogNature, DialogOutcome,
    InteractiveSize, PlainSize,
};
use super::result_table::{result_table, table_title_row};
use stokesforge_app_state::analysis::{
    issue_message, kind_title, reference_names, AnalysisForm, Category, PreviewTool,
};
use stokesforge_app_state::result_table::{input_lines, shows_values, values_table, SeriesValues};
use stokesforge_app_state::state::{Action, AppState, CalculationDelete};
use stokesforge_app_state::tr;
use stokesforge_widgets::form::{toggle_texts, ChoiceOption};
use stokesforge_widgets::theme;

/// Width of the settings column. It holds the widest form (Peak
/// Decomposition: the labels column, then "Range" with its two fields, #384);
/// a form that still exceeds it widens its column, and the preview takes only
/// what remains (see `analysis_window`).
const FORM_WIDTH: f32 = 400.0;
/// Test seam of #384: the content rect of the window and the rect given to the
/// preview, in ctx data under `id.with(LAYOUT_PROBE)`.
#[cfg(test)]
const LAYOUT_PROBE: &str = "layout-probe";
/// Height reserved for the computed values below the preview.
const VALUES_HEIGHT: f32 = 170.0;

/// Test seam of the manual screenshot bench (#367): the height of the values
/// list, in points, so that a shot can show every value without the list's
/// scroll bar. `0` keeps [`VALUES_HEIGHT`].
#[cfg(test)]
pub(super) static VALUES_HEIGHT_OVERRIDE: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(0);

/// Height of the values list: [`VALUES_HEIGHT`] (a test can override it).
fn values_height() -> f32 {
    #[cfg(test)]
    {
        let over = VALUES_HEIGHT_OVERRIDE.load(std::sync::atomic::Ordering::Relaxed);
        if over > 0 {
            return over as f32;
        }
    }
    VALUES_HEIGHT
}

/// A value and its standard error, through the common formatter (#222):
/// `12.346 ± 0.052`.
pub(super) fn format_value(value: f64, error: Option<f64>) -> String {
    format_with_uncertainty(value, error)
}

/// The sentence of a calculation warning.
pub(super) fn warning_text(warning: &Warning) -> String {
    match warning {
        Warning::SignalStepNotUniform => tr!("analysis-warning-step-not-uniform"),
        Warning::IrfStepMismatch => tr!("analysis-warning-irf-step"),
        Warning::NegativeClipped(count) => tr!(
            "analysis-warning-negative-clipped",
            count = i64::try_from(*count).unwrap_or(i64::MAX)
        ),
        Warning::NotConverged => tr!("analysis-warning-not-converged"),
        Warning::Undetermined(count) => tr!(
            "analysis-warning-undetermined",
            count = i64::try_from(*count).unwrap_or(i64::MAX)
        ),
        Warning::IrfTruncated => tr!("analysis-warning-irf-truncated"),
        Warning::BridgedReferenceGap(count) => tr!(
            "analysis-warning-bridged-reference-gap",
            count = i64::try_from(*count).unwrap_or(i64::MAX)
        ),
        Warning::DivisionByZero(count) => tr!(
            "analysis-warning-division-by-zero",
            count = i64::try_from(*count).unwrap_or(i64::MAX)
        ),
        Warning::ShiftedX => tr!("analysis-warning-shifted-x"),
        Warning::SignalRescaled => tr!("analysis-warning-signal-rescaled"),
        Warning::ReducedChi2TooLarge => tr!("analysis-warning-reduced-chi2-too-large"),
        Warning::NoPointBeforeRise => tr!("analysis-warning-no-point-before-rise"),
        Warning::NoResponsePointBeforeRise => tr!("analysis-warning-no-response-point-before-rise"),
    }
}

/// The live results zone, below the preview (#564): the warnings, then, for a
/// family that produces values, one line per value (name, value, ± in its own
/// column) for every series, and the inputs used as copyable text lines. A
/// correction, a baseline or a smoothing shows no zone, only its warnings.
fn values_panel(
    ui: &mut egui::Ui,
    id: egui::Id,
    form: &AnalysisForm,
    outcome: &PreviewOutcome,
    tree: &stokesforge_core::Tree,
    actions: &mut Vec<Action>,
) {
    // RAW-SCROLL(#347): results zone of fixed height (VALUES_HEIGHT); both ways,
    // a long reference label would push the ± column out of the pane (#644)
    egui::ScrollArea::both()
        .id_salt("stokesforge_analysis_values")
        .max_height(values_height())
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for warning in &outcome.warnings {
                ui.label(
                    egui::RichText::new(warning_text(warning))
                        .color(theme::preview_result_color(ui.visuals().dark_mode)),
                );
            }
            if outcome.skipped > 0 && !outcome.pending {
                ui.label(theme::secondary_text(tr!(
                    "analysis-skipped-rows",
                    count = i64::try_from(outcome.skipped).unwrap_or(i64::MAX)
                )));
            }
            if !shows_values(form.kind) || outcome.issue.is_some() {
                return;
            }
            let values: Vec<SeriesValues<'_>> = outcome
                .series
                .iter()
                .map(|slot| match slot {
                    Slot::Ready(result) => SeriesValues::Ready(result),
                    Slot::Calculating => SeriesValues::Calculating,
                    Slot::Failed => SeriesValues::Failed,
                })
                .collect();
            if values.is_empty() {
                ui.label(theme::dimmed_text(tr!("analysis-calculating")));
                return;
            }
            let table = values_table(tree, &form.series, &values)
                .naming_references(&reference_names(tree, &form.reference_refs(), &form.series));
            table_title_row(
                ui,
                id.with("zone"),
                Some(theme::bold(tr!("analysis-results-zone"))),
                &table,
                actions,
            );
            result_table(ui, id.with("zone"), &table);
            ui.add_space(theme::SPACE_ITEM);
            for line in input_lines(form, tree) {
                ui.label(line);
            }
        });
}

/// The analysis window, while the form is open.
pub(super) fn analysis_window(
    ctx: &egui::Context,
    state: &mut AppState,
    actions: &mut Vec<Action>,
) {
    // The pick mode hides the window; the form stays in memory (#630).
    if state.picking() {
        return;
    }
    let tree = state.tree().clone();
    let revision = state.snapshot().revision;
    let ys: Vec<stokesforge_core::NodeId> = state
        .analysis_form()
        .map(|form| form.series.iter().map(|s| s.y).collect())
        .unwrap_or_default();
    let graphs = state.graphs_plotting(&ys);
    let Some(form) = state.analysis_form_mut() else {
        return;
    };
    let id = egui::Id::new("stokesforge_analysis");
    let title = if form.editing.is_some() {
        let kind = kind_title(form.kind);
        tr!("analysis-window-edit", kind = kind.as_str())
    } else {
        // The window is that of a category (#248): its title does not change
        // when moving from one method to another.
        let category = Category::of(form.kind).title();
        tr!("analysis-window-new", kind = category.as_str())
    };
    let accept_label = if form.editing.is_some() {
        tr!("analysis-apply-update")
    } else {
        tr!("analysis-apply-create")
    };
    let accept_hint = if form.editing.is_some() {
        tr!("analysis-apply-update", "hint")
    } else {
        tr!("analysis-apply-create", "hint")
    };
    let failed_id = id.with("failed");
    let failed = ctx
        .data(|data| data.get_temp::<bool>(failed_id))
        .unwrap_or(false);
    let issues = form.issues();
    let accept_enabled = issues.is_empty() && !failed;
    // Grayed out, the button says why (S-G1, S-F10): in the footer and in its
    // tooltip: the form's first missing item, otherwise the failed preview.
    let accept_disabled = match issues.first() {
        Some(issue) => issue_message(issue),
        None => tr!("disabled-analysis-issues"),
    };

    let outcome = modal_dialog_with(
        ctx,
        id,
        &title,
        // FREE-SIZE(#300): two columns (settings of 330 and clickable preview with its tools and values): the preview needs at least 600 px of width, beyond the Large class
        DialogNature::Draft(InteractiveSize::Free(egui::vec2(1000.0, 660.0))),
        DialogFooter::gated(
            &accept_label,
            &accept_hint,
            accept_enabled,
            &accept_disabled,
        ),
        |_| {},
        |ui| {
            let full = ui.available_size();
            let content_rect = ui.max_rect();
            let line_stroke = ui.visuals().widgets.noninteractive.bg_stroke;
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(FORM_WIDTH, full.y),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        theme::page_scroll_area()
                            .id_salt("stokesforge_analysis_form")
                            .auto_shrink([false, false])
                            .show(ui, |ui| form_body(ui, id, form, &tree, &graphs));
                    },
                );
                // The vertical line runs the whole height of the body, from the
                // top of the window content down to the footer line it meets,
                // and sits in the middle of the gap between the two columns.
                // (The layout already puts one item spacing on each side.)
                let (gap_rect, _) =
                    ui.allocate_exact_size(egui::vec2(0.0, full.y), egui::Sense::hover());
                ui.painter()
                    .vline(gap_rect.center().x, content_rect.y_range(), line_stroke);
                // The width that really remains after the form, which can be
                // wider than `FORM_WIDTH` (#384): not a width computed as if it
                // had exactly that size, which pushed the preview out of the
                // window.
                let preview_width = ui.available_width().max(200.0);
                let _preview = ui.allocate_ui_with_layout(
                    egui::vec2(preview_width, full.y),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        // The preview gestures: the analysis decides its own; only
                        // peak detection offers two, as a toggle (#270, #299).
                        stokesforge_widgets::form::form(ui, id.with("tools"), |rows| {
                            if form.tool_choices().len() > 1 {
                                rows.field(|ui| {
                                    // TOOL-IN-WINDOW(#299): exception to D1/D2 for the analysis
                                    // tools; peaks need a click (position) and a drag
                                    // (range), specific to the preview, outside the Tools bar.
                                    toggle_texts(
                                        ui,
                                        id.with("tool"),
                                        &mut form.tool,
                                        &[
                                            ChoiceOption::new(
                                                PreviewTool::Points,
                                                tr!("analysis-tool-points"),
                                            )
                                            .hint(tr!("analysis-tool-points", "hint")),
                                            ChoiceOption::new(
                                                PreviewTool::Zone,
                                                tr!("analysis-tool-zone"),
                                            )
                                            .hint(tr!("analysis-tool-zone", "hint")),
                                        ],
                                    );
                                });
                            }
                            // The analysis gesture, then the navigation, in plain words (S-M1).
                            rows.note(match form.tool {
                                PreviewTool::Points => tr!("analysis-tool-points", "hint"),
                                PreviewTool::Zone => tr!("analysis-tool-zone", "hint"),
                            });
                            rows.note(tr!("analysis-preview-navigation"));
                        });
                        let plot_height =
                            (ui.available_height() - values_height() - 8.0).max(160.0);
                        let result = ui
                            .allocate_ui_with_layout(
                                egui::vec2(ui.available_width(), plot_height),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| preview(ui, id, form, &tree, revision),
                            )
                            .inner;
                        ui.data_mut(|data| data.insert_temp(failed_id, result.issue.is_some()));
                        // A line between the preview and the results (trial 564-4),
                        // from the vertical line to the right edge of the window
                        // content, like the footer line.
                        let line_y = ui.cursor().top() + ui.spacing().item_spacing.y;
                        ui.painter().hline(
                            (gap_rect.center().x)..=content_rect.right(),
                            line_y,
                            line_stroke,
                        );
                        ui.add_space(ui.spacing().item_spacing.y * 2.0);
                        values_panel(ui, id, form, &result, &tree, actions);
                    },
                );
                #[cfg(test)]
                ui.ctx().data_mut(|data| {
                    data.insert_temp(
                        id.with(LAYOUT_PROBE),
                        (content_rect, _preview.response.rect),
                    );
                });
            });
        },
    );
    if let Some(start) = super::analysis_forms::take_pick_request(ctx) {
        actions.push(start);
        return;
    }
    match outcome {
        DialogOutcome::Accept => actions.push(Action::ApplyAnalysis),
        DialogOutcome::Cancel => actions.push(Action::CloseAnalysis),
        DialogOutcome::Open => {}
    }
}

/// The confirmation to delete a calculation (M8): `Delete` keeps the columns
/// as ordinary columns, `Delete with Columns` deletes them too, `Cancel` does
/// nothing.
pub(super) fn calculation_delete_window(
    ctx: &egui::Context,
    state: &AppState,
    actions: &mut Vec<Action>,
) {
    let Some(id) = state.pending_calculation_delete() else {
        return;
    };
    let name = state.calculation_title(id);
    let columns = state
        .tree()
        .calculation(id)
        .map_or(0, |calc| calc.live_outputs(state.tree()).count());
    let accept = tr!("analysis-delete-accept");
    let accept_hint = tr!("analysis-delete-accept", "hint");
    let mut with_columns = false;
    let outcome = modal_dialog_with(
        ctx,
        egui::Id::new("stokesforge_delete_calculation"),
        &tr!("analysis-delete-title"),
        DialogNature::Choice(PlainSize::Default),
        DialogFooter::always(&accept, &accept_hint),
        |ui| {
            if ui
                .button(tr!("analysis-delete-with-columns"))
                .on_hover_text(tr!("analysis-delete-with-columns", "hint"))
                .clicked()
            {
                with_columns = true;
            }
        },
        |ui| {
            ui.label(tr!("analysis-delete-confirm", name = name.as_str()));
            ui.add_space(stokesforge_widgets::theme::SPACE_ITEM);
            ui.label(theme::secondary_text(tr!(
                "analysis-delete-columns",
                count = i64::try_from(columns).unwrap_or(i64::MAX)
            )));
        },
    );
    if with_columns {
        actions.push(Action::ConfirmDeleteCalculation(
            CalculationDelete::WithColumns,
        ));
        return;
    }
    match outcome {
        DialogOutcome::Accept => {
            actions.push(Action::ConfirmDeleteCalculation(
                CalculationDelete::Calculation,
            ));
        }
        DialogOutcome::Cancel => {
            actions.push(Action::ConfirmDeleteCalculation(CalculationDelete::Cancel));
        }
        DialogOutcome::Open => {}
    }
}

/// A shared source changes all its curves: Cancel keeps the form.
pub(super) fn analysis_replace_window(
    ctx: &egui::Context,
    state: &AppState,
    actions: &mut Vec<Action>,
) {
    if !state.pending_analysis_replacement() {
        return;
    }
    let outcome = modal_confirm(
        ctx,
        egui::Id::new("stokesforge_replace_analysis"),
        &tr!("analysis-replace-title"),
        PlainSize::Default,
        &tr!("analysis-replace-accept"),
        &tr!("analysis-output-replace-hint"),
        |ui| {
            ui.label(tr!("analysis-replace-confirm"));
        },
    );
    match outcome {
        ConfirmOutcome::Confirm => actions.push(Action::ConfirmAnalysisReplacement(true)),
        ConfirmOutcome::Cancel => actions.push(Action::ConfirmAnalysisReplacement(false)),
        ConfirmOutcome::Open => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_analysis::model::Model;
    use stokesforge_app_state::analysis::Preset;
    use stokesforge_core::{Column, ColumnMeta, ColumnRole, NodeId, Project};
    use stokesforge_session::Session;
    use stokesforge_ui_testkit::{click, context, frame_of, image, painted, text_exact, texts};

    #[test]
    fn each_warning_has_its_own_sentence_in_the_current_language() {
        use stokesforge_app_state::i18n::{build_loader, language};
        let loader = build_loader(language());
        let expected = [
            (
                Warning::SignalStepNotUniform,
                tr!(in &loader; "analysis-warning-step-not-uniform"),
            ),
            (
                Warning::IrfStepMismatch,
                tr!(in &loader; "analysis-warning-irf-step"),
            ),
            (
                Warning::NegativeClipped(4),
                tr!(in &loader; "analysis-warning-negative-clipped", count = 4_i64),
            ),
            (
                Warning::NotConverged,
                tr!(in &loader; "analysis-warning-not-converged"),
            ),
            (
                Warning::Undetermined(3),
                tr!(in &loader; "analysis-warning-undetermined", count = 3_i64),
            ),
            (
                Warning::IrfTruncated,
                tr!(in &loader; "analysis-warning-irf-truncated"),
            ),
            (
                Warning::BridgedReferenceGap(3),
                tr!(in &loader; "analysis-warning-bridged-reference-gap", count = 3_i64),
            ),
            (
                Warning::DivisionByZero(2),
                tr!(in &loader; "analysis-warning-division-by-zero", count = 2_i64),
            ),
            (
                Warning::ShiftedX,
                tr!(in &loader; "analysis-warning-shifted-x"),
            ),
            (
                Warning::SignalRescaled,
                tr!(in &loader; "analysis-warning-signal-rescaled"),
            ),
            (
                Warning::ReducedChi2TooLarge,
                tr!(in &loader; "analysis-warning-reduced-chi2-too-large"),
            ),
            (
                Warning::NoPointBeforeRise,
                tr!(in &loader; "analysis-warning-no-point-before-rise"),
            ),
            (
                Warning::NoResponsePointBeforeRise,
                tr!(in &loader; "analysis-warning-no-response-point-before-rise"),
            ),
        ];
        for (warning, text) in &expected {
            assert_eq!(&warning_text(warning), text, "{warning:?}");
            assert!(!text.is_empty());
        }
        // The number is the one of the warning.
        assert_ne!(
            warning_text(&Warning::Undetermined(3)),
            warning_text(&Warning::Undetermined(4))
        );
        assert_ne!(
            warning_text(&Warning::NegativeClipped(3)),
            warning_text(&Warning::NegativeClipped(4))
        );
        assert_ne!(
            warning_text(&Warning::BridgedReferenceGap(3)),
            warning_text(&Warning::BridgedReferenceGap(4))
        );
        assert_ne!(
            warning_text(&Warning::DivisionByZero(1)),
            warning_text(&Warning::DivisionByZero(2))
        );
    }

    #[test]
    fn results_have_three_digits_and_the_uncertainty_two() {
        assert_eq!(format_value(12.3456, None), "12.3");
        assert_eq!(format_value(12.3456, Some(0.0523)), "12.346 ± 0.052");
        assert_eq!(format_value(12.5, Some(f64::NAN)), "12.5");
        assert_eq!(format_value(0.000_012_3, None), "1.23e-5");
    }

    // -- The results zone (#564) --

    fn copied(output: &egui::FullOutput) -> Vec<String> {
        output
            .platform_output
            .commands
            .iter()
            .filter_map(|command| match command {
                egui::OutputCommand::CopyText(text) => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    fn outcome(warnings: Vec<Warning>, values: Vec<(&str, f64, Option<f64>)>) -> PreviewOutcome {
        let result = stokesforge_core::SeriesResult {
            values: values
                .into_iter()
                .map(|(key, value, error)| stokesforge_core::ResultValue {
                    key: key.to_string(),
                    index: None,
                    value,
                    error,
                })
                .collect(),
            skipped: 0,
            warnings: warnings.clone(),
        };
        PreviewOutcome {
            warnings,
            series: vec![Slot::Ready(result)],
            ..PreviewOutcome::default()
        }
    }

    /// One frame of the zone for `form`, with `events`.
    fn zone(
        ctx: &egui::Context,
        state: &AppState,
        form: &AnalysisForm,
        outcome: &PreviewOutcome,
        events: Vec<egui::Event>,
    ) -> (egui::FullOutput, Vec<Action>) {
        let mut actions = Vec::new();
        let tree = state.tree().clone();
        let output = frame_of(ctx, egui::vec2(900.0, 400.0), events, |ui| {
            values_panel(
                ui,
                egui::Id::new("zone-test"),
                form,
                outcome,
                &tree,
                &mut actions,
            );
        });
        (output, actions)
    }

    fn form_of(ids: &[NodeId], preset: &Preset) -> AnalysisForm {
        AnalysisForm::new(
            preset,
            vec![stokesforge_core::SeriesRef {
                x: Some(ids[0]),
                y: ids[1],
                sigma: None,
            }],
        )
    }

    /// A baseline shows no results zone, but its warnings still show; a fit
    /// shows the table. Witness: drawing the zone for every kind.
    #[test]
    fn a_baseline_shows_no_zone_but_its_warning_and_a_fit_shows_the_table() {
        let ctx = context();
        let (session, state, _sheet, ids) = bench();
        let warning = Warning::NegativeClipped(2);
        let result = outcome(vec![warning.clone()], vec![("area.total", 21.5, None)]);
        let baseline = form_of(&ids, &Preset::BaselineLine);
        let (shown, _) = zone(&ctx, &state, &baseline, &result, Vec::new());
        assert!(painted(&shown, &warning_text(&warning)));
        assert!(!painted(&shown, &tr!("results-header-name")), "no zone");
        let fit = form_of(&ids, &Preset::Fit(Model::Linear));
        let (shown, _) = zone(&ctx, &state, &fit, &result, Vec::new());
        assert!(painted(&shown, &tr!("results-header-name")));
        assert!(painted(&shown, &warning_text(&warning)));
        session.shutdown().unwrap();
    }

    /// A series that is not ready says so in place of its values.
    #[test]
    fn a_series_not_ready_shows_calculating() {
        let ctx = context();
        let (session, state, _sheet, ids) = bench();
        let fit = form_of(&ids, &Preset::Integrate);
        let waiting = PreviewOutcome {
            series: vec![Slot::Calculating],
            ..PreviewOutcome::default()
        };
        let (shown, _) = zone(&ctx, &state, &fit, &waiting, Vec::new());
        assert!(painted(&shown, &tr!("analysis-calculating")));
        session.shutdown().unwrap();
    }

    fn double_click(
        ctx: &egui::Context,
        at: egui::Pos2,
        mut draw: impl FnMut(Vec<egui::Event>) -> egui::FullOutput,
    ) -> Vec<String> {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        draw(vec![egui::Event::PointerMoved(at)]);
        let mut all = Vec::new();
        for event in [button(true), button(false), button(true), button(false)] {
            all.extend(copied(&draw(vec![event])));
        }
        let _ = ctx;
        all
    }

    /// A double-click on a value copies the bare exact number: a dot, no
    /// uncertainty, no unit. Witness: copying the rounded text.
    #[test]
    fn a_double_click_on_a_value_copies_the_exact_number() {
        let ctx = context();
        let (session, state, _sheet, ids) = bench();
        let fit = form_of(&ids, &Preset::Integrate);
        let result = outcome(vec![], vec![("area.total", 0.1 + 0.2, Some(0.0123))]);
        zone(&ctx, &state, &fit, &result, Vec::new());
        let (shown, _) = zone(&ctx, &state, &fit, &result, Vec::new());
        let rounded =
            stokesforge_core::number_format::format_value_and_uncertainty(0.1 + 0.2, Some(0.0123))
                .0;
        let cell = texts(&shown.shapes)
            .into_iter()
            .find(|t| t.text.trim_end_matches('\t') == rounded)
            .expect("the value is painted");
        let copies = double_click(&ctx, cell.center, |events| {
            zone(&ctx, &state, &fit, &result, events).0
        });
        assert_eq!(
            copies.last().map(String::as_str),
            Some("0.30000000000000004")
        );
        assert!(!copies.iter().any(|c| c.contains('±')));
        session.shutdown().unwrap();
    }

    /// A selection across a row keeps a tab between the cells, so that it pastes
    /// as a table. Witness: egui's default join (a space).
    #[test]
    fn a_selection_across_a_row_keeps_tabs() {
        let ctx = context();
        let (session, state, _sheet, ids) = bench();
        let fit = form_of(&ids, &Preset::Integrate);
        let result = outcome(vec![], vec![("area.total", 21.5, Some(0.5))]);
        zone(&ctx, &state, &fit, &result, Vec::new());
        let (shown, _) = zone(&ctx, &state, &fit, &result, Vec::new());
        let all = texts(&shown.shapes);
        let first = all
            .iter()
            .find(|t| t.text.trim_end_matches('\t') == tr!("results-header-name"))
            .expect("header painted");
        let last = all
            .iter()
            .rfind(|t| t.text.trim_end_matches('\t') == "0.50")
            .or_else(|| all.iter().find(|t| t.text.contains("0.5")))
            .expect("uncertainty painted");
        let (from, to) = (
            egui::pos2(first.center.x - 10.0, first.center.y),
            egui::pos2(last.center.x + 30.0, last.center.y + 22.0),
        );
        let draw = |events: Vec<egui::Event>| zone(&ctx, &state, &fit, &result, events).0;
        draw(vec![egui::Event::PointerMoved(from)]);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        draw(vec![button(from, true)]);
        draw(vec![egui::Event::PointerMoved(to)]);
        draw(vec![egui::Event::PointerMoved(to)]);
        draw(vec![button(to, false)]);
        let text = copied(&draw(vec![egui::Event::Copy])).concat();
        assert!(text.contains('\t'), "{text:?}");
        assert!(text.contains('\n'), "{text:?}");
        session.shutdown().unwrap();
    }

    /// Copy All pushes the table text and its HTML.
    #[test]
    fn copy_all_offers_the_tsv_and_the_html_table() {
        let ctx = context();
        let (session, state, _sheet, ids) = bench();
        let fit = form_of(&ids, &Preset::Integrate);
        let result = outcome(vec![], vec![("area.total", 21.5, Some(0.5))]);
        let mut actions = Vec::new();
        let tree = state.tree().clone();
        // Same frame size as `click`: Copy All sits at the right edge.
        let mut shapes = Vec::new();
        for _ in 0..2 {
            shapes = image(&ctx, Vec::new(), |ui| {
                values_panel(
                    ui,
                    egui::Id::new("zone-test"),
                    &fit,
                    &result,
                    &tree,
                    &mut Vec::new(),
                );
            });
        }
        let shown = egui::FullOutput {
            shapes,
            ..Default::default()
        };
        let button = text_exact(&texts(&shown.shapes), &tr!("results-copy-all")).center;
        click(&ctx, button, egui::PointerButton::Primary, |ui| {
            values_panel(
                ui,
                egui::Id::new("zone-test"),
                &fit,
                &result,
                &tree,
                &mut actions,
            );
        });
        let Some(Action::CopyResultTable { text, html }) = actions.first() else {
            panic!("{actions:?}");
        };
        assert!(text.starts_with(&format!(
            "{}\t{}\t{}\n",
            tr!("results-header-name"),
            tr!("results-header-value"),
            tr!("results-header-uncertainty")
        )));
        assert!(text.contains("21.5\t0.5"), "{text:?}");
        assert!(html.starts_with("<table>") && html.contains("<td>21.5</td>"));
        session.shutdown().unwrap();
    }

    /// A sheet X, Y, Y': `y = 2x + 1` and a constant reference.
    fn bench() -> (Session, AppState, NodeId, Vec<NodeId>) {
        let mut project = Project::new("Analysis").unwrap();
        let book = project.add_workbook(project.root(), Some("Book")).unwrap();
        let sheet = project.tree().children(book).unwrap()[0];
        let xs: Vec<f64> = (0..21).map(f64::from).collect();
        let ys: Vec<f64> = xs.iter().map(|x| 2.0 * x + 1.0).collect();
        let reference = vec![2.0; 21];
        let mut ids = Vec::new();
        for (name, data) in [("A", &xs), ("B", &ys), ("C", &reference)] {
            ids.push(
                project
                    .add_column(sheet, None, Some(name), Column::from_f64(data))
                    .unwrap(),
            );
        }
        project
            .set_column_meta(
                ids[0],
                ColumnMeta {
                    role: ColumnRole::X,
                    ..ColumnMeta::default()
                },
            )
            .unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), "test.stf".into()).unwrap();
        (session, state, sheet, ids)
    }

    fn frame(ctx: &egui::Context, state: &mut AppState) -> (egui::FullOutput, Vec<Action>) {
        let mut actions = Vec::new();
        let output = frame_of(ctx, egui::vec2(1200.0, 800.0), Vec::new(), |ui| {
            analysis_window(ui.ctx(), state, &mut actions);
        });
        (output, actions)
    }

    /// The "Pick in Workbook" button of the reference field asks for the pick
    /// mode (#630); the analysis types without an auxiliary column have no button.
    #[test]
    fn the_pick_button_asks_for_the_pick_mode() {
        let ctx = context();
        let (session, mut state, sheet, ids) = bench();
        state.dispatch(Action::OpenAnalysis {
            preset: Preset::Correct,
            sheet,
            columns: vec![ids[0], ids[1]],
        });
        frame(&ctx, &mut state);
        let (output, _) = frame(&ctx, &mut state);
        let label = tr!("analysis-pick-button");
        let button = text_exact(&texts(&output.shapes), &label).center;
        let mut actions = Vec::new();
        click(&ctx, button, egui::PointerButton::Primary, |ui| {
            analysis_window(ui.ctx(), &mut state, &mut actions);
        });
        assert!(actions.contains(&Action::StartAuxPick), "{actions:?}");
        session.shutdown().unwrap();

        // Witness: a smoothing has no auxiliary column, so no button.
        let ctx = context();
        let (session, mut state, sheet, ids) = bench();
        state.dispatch(Action::OpenAnalysis {
            preset: Preset::SmoothAdjacent,
            sheet,
            columns: vec![ids[0], ids[1]],
        });
        frame(&ctx, &mut state);
        let (output, _) = frame(&ctx, &mut state);
        assert!(!painted(&output, &label));
        session.shutdown().unwrap();
    }

    /// The Linear Combination Fit window (#644): one reference row to start
    /// with, "+ Add Reference" adds an empty row, the button of a row asks for
    /// the pick of that row, and at the cap the add button does nothing.
    #[test]
    fn the_combination_window_adds_rows_and_asks_the_pick_of_a_row() {
        let ctx = context();
        let (session, mut state, sheet, ids) = bench();
        state.dispatch(Action::OpenAnalysis {
            preset: Preset::Combination,
            sheet,
            columns: vec![ids[0], ids[1]],
        });
        frame(&ctx, &mut state);
        let (output, _) = frame(&ctx, &mut state);
        assert!(painted(&output, &tr!("analysis-combination-add")));
        assert!(painted(&output, &tr!("analysis-combination-non-negative")));
        assert!(painted(
            &output,
            &tr!("analysis-combination-reference-row", index = 1)
        ));
        assert!(!painted(
            &output,
            &tr!("analysis-combination-reference-row", index = 2)
        ));
        // The pick button of the only row asks for the pick of that row.
        let pick = text_exact(&texts(&output.shapes), &tr!("analysis-pick-button")).center;
        let mut actions = Vec::new();
        click(&ctx, pick, egui::PointerButton::Primary, |ui| {
            analysis_window(ui.ctx(), &mut state, &mut actions);
        });
        assert!(
            actions.contains(&Action::StartReferencePick(0)),
            "{actions:?}"
        );
        frame(&ctx, &mut state);
        let (output, _) = frame(&ctx, &mut state);
        let add = text_exact(&texts(&output.shapes), &tr!("analysis-combination-add")).center;
        click(&ctx, add, egui::PointerButton::Primary, |ui| {
            analysis_window(ui.ctx(), &mut state, &mut actions);
        });
        assert_eq!(state.analysis_form().unwrap().references.len(), 2);
        // At the cap the add button is greyed: a click adds nothing.
        while state
            .analysis_form_mut()
            .unwrap()
            .add_reference_row()
            .is_some()
        {}
        frame(&ctx, &mut state);
        let (output, _) = frame(&ctx, &mut state);
        let add = text_exact(&texts(&output.shapes), &tr!("analysis-combination-add")).center;
        click(&ctx, add, egui::PointerButton::Primary, |ui| {
            analysis_window(ui.ctx(), &mut state, &mut actions);
        });
        assert_eq!(state.analysis_form().unwrap().references.len(), 8);
        session.shutdown().unwrap();
    }

    /// While the pick mode is on the analysis window is not painted (its form
    /// stays in memory) and the small hint is: the prompt, the way out, and
    /// "Use This Column", grey until a column is selected (#630).
    #[test]
    fn while_picking_the_window_is_hidden_and_the_hint_is_painted() {
        let ctx = context();
        let (session, mut state, sheet, ids) = bench();
        state.dispatch(Action::OpenAnalysis {
            preset: Preset::Correct,
            sheet,
            columns: vec![ids[0], ids[1]],
        });
        let title = tr!(
            "analysis-window-new",
            kind = Category::of(stokesforge_analysis::ops::OperationKind::Correct).title()
        );
        let both = |ctx: &egui::Context, state: &mut AppState, events: Vec<egui::Event>| {
            let mut actions = Vec::new();
            let output = frame_of(ctx, egui::vec2(1400.0, 900.0), events, |ui| {
                analysis_window(ui.ctx(), state, &mut actions);
                crate::app::pick_mode::show_hint(ui.ctx(), state, &mut actions);
            });
            (output, actions)
        };
        both(&ctx, &mut state, Vec::new());
        let (output, _) = both(&ctx, &mut state, Vec::new());
        assert!(painted(&output, &title), "the window is painted");
        assert!(!painted(&output, &tr!("analysis-pick-escape")));

        state.dispatch(Action::StartAuxPick);
        both(&ctx, &mut state, Vec::new());
        let (output, _) = both(&ctx, &mut state, Vec::new());
        assert!(!painted(&output, &title), "no modal while picking");
        assert!(state.analysis_form().is_some(), "the form stays in memory");
        for text in [
            tr!("analysis-pick-prompt-reference"),
            tr!("analysis-pick-escape"),
            tr!("analysis-pick-use"),
        ] {
            assert!(painted(&output, &text), "the hint says {text:?}");
        }
        assert!(!painted(&output, "Selected:"), "nothing selected yet");
        // Grey: a click on it pushes nothing.
        let use_at = text_exact(&texts(&output.shapes), &tr!("analysis-pick-use")).center;
        let mut actions = Vec::new();
        click(&ctx, use_at, egui::PointerButton::Primary, |ui| {
            crate::app::pick_mode::show_hint(ui.ctx(), &state, &mut actions);
        });
        assert!(actions.is_empty(), "{actions:?}");

        state.dispatch(Action::SelectPickColumn(ids[2]));
        both(&ctx, &mut state, Vec::new());
        let (output, _) = both(&ctx, &mut state, Vec::new());
        assert!(
            painted(&output, "Selected:"),
            "the selected column is named"
        );
        let use_at = text_exact(&texts(&output.shapes), &tr!("analysis-pick-use")).center;
        click(&ctx, use_at, egui::PointerButton::Primary, |ui| {
            crate::app::pick_mode::show_hint(ui.ctx(), &state, &mut actions);
        });
        assert_eq!(actions, vec![Action::ConfirmPick]);
        session.shutdown().unwrap();
    }

    /// The hint of a pick of references says "Use This Column" for one selected
    /// column and "Use These Columns" with the count for a range (#644 trial
    /// 644-2). Witness: the label not switched on the number of columns keeps
    /// the singular.
    #[test]
    fn the_hint_says_use_these_columns_for_a_range() {
        let ctx = context();
        // Three Y columns besides the analysed one.
        let mut project = Project::new("Analysis").unwrap();
        let book = project.add_workbook(project.root(), Some("Book")).unwrap();
        let sheet = project.tree().children(book).unwrap()[0];
        let data: Vec<f64> = (0..21).map(f64::from).collect();
        let ids: Vec<NodeId> = ["A", "B", "C", "D"]
            .iter()
            .map(|name| {
                project
                    .add_column(sheet, None, Some(name), Column::from_f64(&data))
                    .unwrap()
            })
            .collect();
        let session = Session::spawn(project, None).unwrap();
        let mut state = AppState::new(session.handle(), "test.stf".into()).unwrap();
        state.dispatch(Action::OpenAnalysis {
            preset: Preset::Combination,
            sheet,
            columns: vec![ids[0]],
        });
        state.dispatch(Action::StartReferencePick(0));
        assert!(state.picking_references());
        let painted_texts = |state: &mut AppState| -> Vec<String> {
            let mut actions = Vec::new();
            let mut output = None;
            for _ in 0..2 {
                output = Some(frame_of(
                    &ctx,
                    egui::vec2(1400.0, 900.0),
                    Vec::new(),
                    |ui| {
                        crate::app::pick_mode::show_hint(ui.ctx(), state, &mut actions);
                    },
                ));
            }
            texts(&output.unwrap().shapes)
                .into_iter()
                .map(|text| text.text)
                .collect()
        };
        state.dispatch(Action::SelectPickColumn(ids[1]));
        let one = painted_texts(&mut state);
        assert!(one.contains(&tr!("analysis-pick-use")), "{one:?}");
        state.dispatch(Action::TogglePickColumn(ids[2]));
        assert!(state.pick_selects_many());
        let many = painted_texts(&mut state);
        assert!(many.contains(&tr!("analysis-pick-use-many")), "{many:?}");
        assert!(!many.contains(&tr!("analysis-pick-use")), "{many:?}");
        assert!(
            many.iter().any(|text| text.contains("2 columns")),
            "{many:?}"
        );
        session.shutdown().unwrap();
    }

    /// #384: the preview stays inside the window for every analysis, and the
    /// settings of Peak Decomposition (the widest form) fit their column:
    /// "Recalculate automatically" is painted on one line, the last tick is complete.
    #[test]
    fn the_preview_stays_inside_the_window_and_the_widest_form_fits() {
        for preset in [
            Preset::Peaks,
            Preset::Fit(Model::Linear),
            Preset::Integrate,
            Preset::Correct,
            Preset::DirectDeconvolution,
        ] {
            let ctx = context();
            let (session, mut state, sheet, ids) = bench();
            state.dispatch(Action::OpenAnalysis {
                preset: preset.clone(),
                sheet,
                columns: vec![ids[0], ids[1]],
            });
            frame(&ctx, &mut state);
            let (output, _) = frame(&ctx, &mut state);
            let (content, preview): (egui::Rect, egui::Rect) = ctx
                .data(|data| {
                    data.get_temp(egui::Id::new("stokesforge_analysis").with(LAYOUT_PROBE))
                })
                .expect("the dialog records its layout");
            assert!(
                preview.right() <= content.right() + 0.5,
                "{preset:?}: preview right edge {} beyond the window content {}",
                preview.right(),
                content.right()
            );
            if matches!(preset, Preset::Peaks) {
                let keep = tr!("analysis-output-auto");
                let rows = output
                    .shapes
                    .iter()
                    .find_map(|painted| match &painted.shape {
                        egui::Shape::Text(shape) if shape.galley.job.text == keep => {
                            Some(shape.galley.rows.len())
                        }
                        _ => None,
                    })
                    .expect("\"Recalculate automatically\" is painted");
                assert_eq!(
                    rows, 1,
                    "\"Recalculate automatically\" wrapped onto several lines"
                );
            }
            session.shutdown().unwrap();
        }
    }

    #[test]
    fn each_family_paints_without_crashing_and_titles_its_window() {
        let ctx = context();
        let presets = [
            Preset::BaselineLine,
            Preset::BaselinePolynomial,
            Preset::BaselineAnchors,
            Preset::Correct,
            Preset::Integrate,
            Preset::Fit(Model::Linear),
            Preset::Fit(Model::Polynomial { degree: 3 }),
            Preset::Fit(Model::Custom {
                formula: "a*x+b".to_string(),
            }),
            Preset::Peaks,
            Preset::Reconvolution,
            Preset::DirectDeconvolution,
        ];
        for preset in presets {
            let (session, mut state, sheet, ids) = bench();
            state.dispatch(Action::OpenAnalysis {
                preset: preset.clone(),
                sheet,
                columns: vec![ids[0], ids[1]],
            });
            // An egui window is painted only on the second frame (measuring);
            // the third exercises the memoized computation of the preview.
            frame(&ctx, &mut state);
            let (output, _) = frame(&ctx, &mut state);
            let title = tr!(
                "analysis-window-new",
                kind = Category::of(preset.kind()).title()
            );
            assert!(painted(&output, &title), "{preset:?}: title {title:?}");
            frame(&ctx, &mut state);
            session.shutdown().unwrap();
        }
    }

    /// "Analysis type" lists only the families of the window's category (#248)
    /// and changes them live; a category with a single family has no choice.
    #[test]
    fn analysis_type_lists_only_the_families_of_the_category() {
        use stokesforge_analysis::ops::OperationKind;
        let ctx = context();
        let (session, mut state, sheet, ids) = bench();
        state.dispatch(Action::OpenAnalysis {
            preset: Preset::BaselineLine,
            sheet,
            columns: vec![ids[0], ids[1]],
        });
        frame(&ctx, &mut state);
        let (output, _) = frame(&ctx, &mut state);
        let all = texts(&output.shapes);
        assert!(painted(&output, &tr!("analysis-block-type")));
        for other in [
            OperationKind::Fit,
            OperationKind::Integrate,
            OperationKind::Peaks,
        ] {
            assert!(
                !all.iter().any(|t| t.text == kind_title(other)),
                "{other:?} is not a Data Manipulation method"
            );
        }
        let correct = text_exact(&all, &kind_title(OperationKind::Correct));
        let mut actions = Vec::new();
        click(&ctx, correct.center, egui::PointerButton::Primary, |ui| {
            analysis_window(ui.ctx(), &mut state, &mut actions);
        });
        frame(&ctx, &mut state);
        assert_eq!(state.analysis_form().unwrap().kind, OperationKind::Correct);
        session.shutdown().unwrap();

        // Witness: Fitting has only one family, so no choice.
        let ctx = context();
        let (session, mut state, sheet, ids) = bench();
        state.dispatch(Action::OpenAnalysis {
            preset: Preset::Fit(Model::Linear),
            sheet,
            columns: vec![ids[0], ids[1]],
        });
        frame(&ctx, &mut state);
        let (output, _) = frame(&ctx, &mut state);
        assert!(!painted(&output, &tr!("analysis-block-type")));
        session.shutdown().unwrap();
    }

    #[test]
    fn create_is_grayed_out_while_a_setting_is_missing_then_validates() {
        let ctx = context();
        let (session, mut state, sheet, ids) = bench();
        state.dispatch(Action::OpenAnalysis {
            preset: Preset::Fit(Model::Linear),
            sheet,
            columns: vec![ids[0], ids[1]],
        });
        frame(&ctx, &mut state);
        let (output, _) = frame(&ctx, &mut state);
        let create = tr!("analysis-apply-create");
        let pos = text_exact(&texts(&output.shapes), &create).center;
        let mut actions = Vec::new();
        click(&ctx, pos, egui::PointerButton::Primary, |ui| {
            analysis_window(ui.ctx(), &mut state, &mut actions);
        });
        assert!(actions.contains(&Action::ApplyAnalysis), "{actions:?}");
        session.shutdown().unwrap();

        // A correction without a reference: "Create" is grayed out, nothing is sent.
        // Fresh context: the preview keeps its memory (result, typing pause)
        // from one window to the next.
        let ctx = context();
        let (session, mut state, sheet, ids) = bench();
        state.dispatch(Action::OpenAnalysis {
            preset: Preset::Correct,
            sheet,
            columns: vec![ids[0], ids[1]],
        });
        frame(&ctx, &mut state);
        let (output, _) = frame(&ctx, &mut state);
        assert!(painted(&output, &tr!("analysis-issue-needs-reference")));
        let pos = text_exact(&texts(&output.shapes), &create).center;
        let mut actions = Vec::new();
        click(&ctx, pos, egui::PointerButton::Primary, |ui| {
            analysis_window(ui.ctx(), &mut state, &mut actions);
        });
        assert!(!actions.contains(&Action::ApplyAnalysis), "{actions:?}");
        session.shutdown().unwrap();
    }

    #[test]
    fn a_click_on_the_preview_places_an_anchor_point() {
        let ctx = context();
        let (session, mut state, sheet, ids) = bench();
        state.dispatch(Action::OpenAnalysis {
            preset: Preset::BaselineAnchors,
            sheet,
            columns: vec![ids[0], ids[1]],
        });
        frame(&ctx, &mut state);
        frame(&ctx, &mut state);
        let mut actions = Vec::new();
        click(
            &ctx,
            egui::pos2(800.0, 300.0),
            egui::PointerButton::Primary,
            |ui| analysis_window(ui.ctx(), &mut state, &mut actions),
        );
        let points = state.analysis_form().unwrap().setup.baseline.points.len();
        assert_eq!(points, 1, "one point placed by the click");
        // A right-click at the same place removes it.
        click(
            &ctx,
            egui::pos2(800.0, 300.0),
            egui::PointerButton::Secondary,
            |ui| analysis_window(ui.ctx(), &mut state, &mut actions),
        );
        assert!(state
            .analysis_form()
            .unwrap()
            .setup
            .baseline
            .points
            .is_empty());
        session.shutdown().unwrap();
    }

    #[test]
    fn the_delete_confirmation_offers_three_outcomes() {
        let ctx = context();
        let (session, mut state, sheet, ids) = bench();
        state.dispatch(Action::OpenAnalysis {
            preset: Preset::Integrate,
            sheet,
            columns: vec![ids[0], ids[1]],
        });
        state
            .analysis_form_mut()
            .unwrap()
            .setup
            .integrate
            .cumulative = true;
        state.dispatch(Action::ApplyAnalysis);
        let calc = *state.tree().calculations().keys().next().unwrap();
        state.dispatch(Action::RequestDeleteCalculation(calc));
        let mut actions = Vec::new();
        let mut output = egui::FullOutput::default();
        for _ in 0..2 {
            output = frame_of(&ctx, egui::vec2(1200.0, 800.0), Vec::new(), |ui| {
                calculation_delete_window(ui.ctx(), &state, &mut actions);
            });
        }
        for label in [
            tr!("analysis-delete-accept"),
            tr!("analysis-delete-with-columns"),
            tr!("dialog-cancel"),
        ] {
            assert!(painted(&output, &label), "button {label:?}");
        }
        let pos = text_exact(&texts(&output.shapes), &tr!("analysis-delete-with-columns")).center;
        click(&ctx, pos, egui::PointerButton::Primary, |ui| {
            calculation_delete_window(ui.ctx(), &state, &mut actions);
        });
        assert_eq!(
            actions,
            [Action::ConfirmDeleteCalculation(
                CalculationDelete::WithColumns
            )]
        );
        session.shutdown().unwrap();
    }
}
