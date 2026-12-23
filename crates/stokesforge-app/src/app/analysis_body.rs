//! The body of the analysis window (#181, #672): the settings on the left
//! (`analysis_forms.rs`), the clickable preview on the right
//! (`analysis_preview.rs`), its tools, the warnings and the computed values.
//!
//! The window around it (title, modal frame, footer, Accept and Cancel) stays
//! with the caller. What the body needs from outside comes in as
//! [`BodyInputs`]; what it asks for goes out as [`BodyOutcome`]: nothing
//! crosses through egui memory.

use std::sync::Arc;

use eframe::egui;
use stokesforge_analysis::ops::Warning;
use stokesforge_app_state::analysis::{reference_names, AnalysisForm, PreviewTool};
use stokesforge_app_state::result_table::{input_lines, shows_values, values_table, SeriesValues};
use stokesforge_app_state::state::Action;
use stokesforge_app_state::tr;
use stokesforge_core::{NodeId, Tree};
use stokesforge_render::AutoMargins;
use stokesforge_widgets::form::{toggle_texts, ChoiceOption};
use stokesforge_widgets::theme;

use super::analysis_forms::{form_body, take_pick_request};
use super::analysis_preview::{preview, PreviewOutcome, Slot};
use super::result_table::{result_table, table_title_row};

/// Width of the settings column. It holds the widest form (Peak
/// Decomposition: the labels column, then "Range" with its two fields, #384);
/// a form that still exceeds it widens its column, and the preview takes only
/// what remains (see [`analysis_contents`]).
const FORM_WIDTH: f32 = 400.0;
/// Test seam of #384: the content rect of the body and the rect given to the
/// preview, in ctx data under `id.with(LAYOUT_PROBE)`.
#[cfg(test)]
pub(super) const LAYOUT_PROBE: &str = "layout-probe";

/// What the body reads from the shell.
pub(super) struct BodyInputs<'a> {
    pub(super) tree: &'a Arc<Tree>,
    pub(super) revision: u64,
    /// The graphs that plot the series (the "Show" choice of the output block).
    pub(super) graphs: &'a [(NodeId, String)],
    /// The user's margins, as the graph draws them (#529).
    pub(super) margins: AutoMargins,
    /// Height reserved for the computed values below the preview.
    pub(super) values_height: f32,
}

/// What the body hands back to the shell.
pub(super) struct BodyOutcome {
    /// The preview computation fails: the window cannot be accepted.
    pub(super) failed: bool,
    /// The "Pick in Workbook" button asked for the pick mode.
    pub(super) pick: Option<Action>,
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
pub(super) fn values_panel(
    ui: &mut egui::Ui,
    id: egui::Id,
    form: &AnalysisForm,
    outcome: &PreviewOutcome,
    tree: &stokesforge_core::Tree,
    values_height: f32,
    actions: &mut Vec<Action>,
) {
    // RAW-SCROLL(#347): results zone of fixed height (VALUES_HEIGHT); both ways,
    // a long reference label would push the ± column out of the pane (#644)
    egui::ScrollArea::both()
        .id_salt("stokesforge_analysis_values")
        .max_height(values_height)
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

/// The two columns of the window: settings, then preview with its tools and
/// results. Draws into the whole space of `ui`.
pub(super) fn analysis_contents(
    ui: &mut egui::Ui,
    id: egui::Id,
    form: &mut AnalysisForm,
    inputs: &BodyInputs<'_>,
    actions: &mut Vec<Action>,
) -> BodyOutcome {
    let tree = inputs.tree;
    let revision = inputs.revision;
    let values_height = inputs.values_height;
    let full = ui.available_size();
    let content_rect = ui.max_rect();
    let line_stroke = ui.visuals().widgets.noninteractive.bg_stroke;
    let mut failed = false;
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(FORM_WIDTH, full.y),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                theme::page_scroll_area()
                    .id_salt("stokesforge_analysis_form")
                    .auto_shrink([false, false])
                    .show(ui, |ui| form_body(ui, id, form, tree, inputs.graphs));
            },
        );
        // The vertical line runs the whole height of the body, from the
        // top of the window content down to the footer line it meets,
        // and sits in the middle of the gap between the two columns.
        // (The layout already puts one item spacing on each side.)
        let (gap_rect, _) = ui.allocate_exact_size(egui::vec2(0.0, full.y), egui::Sense::hover());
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
                                    ChoiceOption::new(PreviewTool::Zone, tr!("analysis-tool-zone"))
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
                let plot_height = (ui.available_height() - values_height - 8.0).max(160.0);
                let result = ui
                    .allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), plot_height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| preview(ui, id, form, tree, revision, inputs.margins),
                    )
                    .inner;
                failed = result.issue.is_some();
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
                values_panel(ui, id, form, &result, tree, values_height, actions);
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
    BodyOutcome {
        failed,
        pick: take_pick_request(ui.ctx()),
    }
}
