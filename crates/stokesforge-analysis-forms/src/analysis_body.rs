//! The body of the analysis window (#181, #672): the settings on the left
//! (`analysis_forms.rs`), the clickable preview on the right
//! (`analysis_preview.rs`), its tools, the warnings and the computed values.
//!
//! The window around it (title, modal frame, footer, Accept and Cancel) stays
//! with the caller. What the body needs from outside comes in as
//! [`BodyInputs`]; what it asks for goes out as [`BodyOutcome`]: nothing
//! crosses through egui memory.

use std::sync::Arc;

use stokesforge_analysis::ops::Warning;
use stokesforge_app_state::analysis::{reference_names, AnalysisForm, PreviewTool};
use stokesforge_app_state::result_table::{input_lines, shows_values, values_table, SeriesValues};
use stokesforge_app_state::state::Action;
use stokesforge_app_state::tr;
use stokesforge_core::{NodeId, Tree};
use stokesforge_render::AutoMargins;
#[cfg(test)]
use stokesforge_ui_memory::{Key, Slot};
use stokesforge_widgets::form::{toggle_texts, ChoiceOption};
use stokesforge_widgets::theme;

use crate::analysis_forms::{form_body, take_pick_request};
use crate::analysis_preview::{preview, PreviewOutcome, SeriesSlot};
use stokesforge_shared_pieces::result_table::{result_table, table_title_row};

/// Width of the settings column. It holds the widest form (Peak
/// Decomposition: the labels column, then "Range" with its two fields, #384);
/// a form that still exceeds it widens its column, and the preview takes only
/// what remains (see [`analysis_contents`]).
const FORM_WIDTH: f32 = 400.0;
/// Test seam of #384: the content rect of the body and the rect given to the
/// preview, in egui memory under `id.with(LAYOUT_PROBE)`, in the slot of
/// `LayoutProbeKey`.
#[cfg(test)]
const LAYOUT_PROBE: &str = "layout-probe";
#[cfg(test)]
struct LayoutProbeKey;
#[cfg(test)]
impl Key for LayoutProbeKey {
    type Value = (egui::Rect, egui::Rect);
}

/// What the body reads from the shell.
pub struct BodyInputs<'a> {
    pub tree: &'a Arc<Tree>,
    pub revision: u64,
    /// The graphs that plot the series (the "Show" choice of the output block).
    pub graphs: &'a [(NodeId, String)],
    /// The user's margins, as the graph draws them (#529).
    pub margins: AutoMargins,
    /// Height reserved for the computed values below the preview.
    pub values_height: f32,
}

/// What the body hands back to the shell.
pub struct BodyOutcome {
    /// The preview computation fails: the window cannot be accepted.
    pub failed: bool,
    /// The "Pick in Workbook" button asked for the pick mode.
    pub pick: Option<Action>,
}

/// The sentence of a calculation warning.
fn warning_text(warning: &Warning) -> String {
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
                    SeriesSlot::Ready(result) => SeriesValues::Ready(result),
                    SeriesSlot::Calculating => SeriesValues::Calculating,
                    SeriesSlot::Failed => SeriesValues::Failed,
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
pub fn analysis_contents(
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
        Slot::<LayoutProbeKey>::set(
            ui.ctx(),
            id.with(LAYOUT_PROBE),
            (content_rect, _preview.response.rect),
        );
    });
    BodyOutcome {
        failed,
        pick: take_pick_request(ui.ctx()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_analysis::model::Model;
    use stokesforge_app_state::analysis::Preset;
    use stokesforge_core::{Column, ColumnMeta, ColumnRole, Project};
    use stokesforge_ui_testkit::{click, context, frame_of, image, painted, text_exact, texts};

    /// What the shell reserves below the preview (its `VALUES_HEIGHT`).
    const VALUES_HEIGHT: f32 = 170.0;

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
            series: vec![SeriesSlot::Ready(result)],
            ..PreviewOutcome::default()
        }
    }

    /// One frame of the zone for `form`, with `events`.
    fn zone(
        ctx: &egui::Context,
        tree: &Arc<Tree>,
        form: &AnalysisForm,
        outcome: &PreviewOutcome,
        events: Vec<egui::Event>,
    ) -> (egui::FullOutput, Vec<Action>) {
        let mut actions = Vec::new();
        let output = frame_of(ctx, egui::vec2(900.0, 400.0), events, |ui| {
            values_panel(
                ui,
                egui::Id::new("zone-test"),
                form,
                outcome,
                tree,
                VALUES_HEIGHT,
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
        let (tree, ids) = bench();
        let warning = Warning::NegativeClipped(2);
        let result = outcome(vec![warning.clone()], vec![("area.total", 21.5, None)]);
        let baseline = form_of(&ids, &Preset::BaselineLine);
        let (shown, _) = zone(&ctx, &tree, &baseline, &result, Vec::new());
        assert!(painted(&shown, &warning_text(&warning)));
        assert!(!painted(&shown, &tr!("results-header-name")), "no zone");
        let fit = form_of(&ids, &Preset::Fit(Model::Linear));
        let (shown, _) = zone(&ctx, &tree, &fit, &result, Vec::new());
        assert!(painted(&shown, &tr!("results-header-name")));
        assert!(painted(&shown, &warning_text(&warning)));
    }

    /// A series that is not ready says so in place of its values.
    #[test]
    fn a_series_not_ready_shows_calculating() {
        let ctx = context();
        let (tree, ids) = bench();
        let fit = form_of(&ids, &Preset::Integrate);
        let waiting = PreviewOutcome {
            series: vec![SeriesSlot::Calculating],
            ..PreviewOutcome::default()
        };
        let (shown, _) = zone(&ctx, &tree, &fit, &waiting, Vec::new());
        assert!(painted(&shown, &tr!("analysis-calculating")));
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
        let (tree, ids) = bench();
        let fit = form_of(&ids, &Preset::Integrate);
        let result = outcome(vec![], vec![("area.total", 0.1 + 0.2, Some(0.0123))]);
        zone(&ctx, &tree, &fit, &result, Vec::new());
        let (shown, _) = zone(&ctx, &tree, &fit, &result, Vec::new());
        let rounded =
            stokesforge_core::number_format::format_value_and_uncertainty(0.1 + 0.2, Some(0.0123))
                .0;
        let cell = texts(&shown.shapes)
            .into_iter()
            .find(|t| t.text.trim_end_matches('\t') == rounded)
            .expect("the value is painted");
        let copies = double_click(&ctx, cell.center, |events| {
            zone(&ctx, &tree, &fit, &result, events).0
        });
        assert_eq!(
            copies.last().map(String::as_str),
            Some("0.30000000000000004")
        );
        assert!(!copies.iter().any(|c| c.contains('±')));
    }

    /// A selection across a row keeps a tab between the cells, so that it pastes
    /// as a table. Witness: egui's default join (a space).
    #[test]
    fn a_selection_across_a_row_keeps_tabs() {
        let ctx = context();
        let (tree, ids) = bench();
        let fit = form_of(&ids, &Preset::Integrate);
        let result = outcome(vec![], vec![("area.total", 21.5, Some(0.5))]);
        zone(&ctx, &tree, &fit, &result, Vec::new());
        let (shown, _) = zone(&ctx, &tree, &fit, &result, Vec::new());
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
        let draw = |events: Vec<egui::Event>| zone(&ctx, &tree, &fit, &result, events).0;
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
    }

    /// Copy All pushes the table text and its HTML.
    #[test]
    fn copy_all_offers_the_tsv_and_the_html_table() {
        let ctx = context();
        let (tree, ids) = bench();
        let fit = form_of(&ids, &Preset::Integrate);
        let result = outcome(vec![], vec![("area.total", 21.5, Some(0.5))]);
        let mut actions = Vec::new();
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
                    VALUES_HEIGHT,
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
                VALUES_HEIGHT,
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
    }

    /// A sheet X, Y, Y': `y = 2x + 1` and a constant reference.
    fn bench() -> (Arc<Tree>, Vec<NodeId>) {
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
        (project.tree().clone(), ids)
    }

    fn inputs(tree: &Arc<Tree>) -> BodyInputs<'_> {
        BodyInputs {
            tree,
            revision: 0,
            graphs: &[],
            margins: AutoMargins::default(),
            values_height: VALUES_HEIGHT,
        }
    }

    /// One frame of the whole body, in the 1400 x 900 frame of `click`, with
    /// `events`: what it painted, and what it handed back.
    fn body(
        ctx: &egui::Context,
        form: &mut AnalysisForm,
        tree: &Arc<Tree>,
        events: Vec<egui::Event>,
    ) -> (Vec<egui::epaint::ClippedShape>, BodyOutcome) {
        let mut outcome = None;
        let shapes = image(ctx, events, |ui| {
            outcome = Some(analysis_contents(
                ui,
                egui::Id::new("body-test"),
                form,
                &inputs(tree),
                &mut Vec::new(),
            ));
        });
        (shapes, outcome.expect("the body ran"))
    }

    /// The "Pick in Workbook" button of the reference field hands the pick mode
    /// back (#630); the analysis types without an auxiliary column have no
    /// button. Witness: returning `None` for the pick.
    #[test]
    fn the_pick_button_returns_the_request_for_the_pick_mode() {
        let ctx = context();
        let (tree, ids) = bench();
        let mut form = form_of(&ids, &Preset::Correct);
        body(&ctx, &mut form, &tree, Vec::new());
        let (shapes, outcome) = body(&ctx, &mut form, &tree, Vec::new());
        assert_eq!(outcome.pick, None, "no click, no request");
        let label = tr!("analysis-pick-button");
        let button = text_exact(&texts(&shapes), &label).center;
        let mut pick = None;
        click(&ctx, button, egui::PointerButton::Primary, |ui| {
            let outcome = analysis_contents(
                ui,
                egui::Id::new("body-test"),
                &mut form,
                &inputs(&tree),
                &mut Vec::new(),
            );
            pick = pick.take().or(outcome.pick);
        });
        assert_eq!(pick, Some(Action::StartAuxPick));
        // Taken once: the pass after the click finds no request left.
        // Witness (#714): reading the request without removing it.
        let (_, outcome) = body(&ctx, &mut form, &tree, Vec::new());
        assert_eq!(outcome.pick, None, "the request is consumed by its pass");

        // A smoothing has no auxiliary column, so no button.
        let ctx = context();
        let mut form = form_of(&ids, &Preset::SmoothAdjacent);
        body(&ctx, &mut form, &tree, Vec::new());
        let (shapes, _) = body(&ctx, &mut form, &tree, Vec::new());
        assert!(!painted(
            &egui::FullOutput {
                shapes,
                ..Default::default()
            },
            &label
        ));
    }

    /// A setting that is missing makes the preview fail, and the body says so
    /// (the window then grays out Create); a complete form does not. Witness:
    /// returning `false`.
    #[test]
    fn the_body_reports_a_failed_preview_while_a_setting_is_missing() {
        let ctx = context();
        let (tree, ids) = bench();
        let mut missing = form_of(&ids, &Preset::Correct);
        assert!(!missing.issues().is_empty(), "the reference is missing");
        body(&ctx, &mut missing, &tree, Vec::new());
        let (_, outcome) = body(&ctx, &mut missing, &tree, Vec::new());
        assert!(outcome.failed);

        let ctx = context();
        let mut complete = form_of(&ids, &Preset::Integrate);
        assert!(complete.issues().is_empty());
        body(&ctx, &mut complete, &tree, Vec::new());
        let (_, outcome) = body(&ctx, &mut complete, &tree, Vec::new());
        assert!(!outcome.failed);
    }

    /// #384: the preview stays inside its space for every analysis, and the
    /// settings of Peak Decomposition (the widest form) fit their column:
    /// "Recalculate automatically" is painted on one line, the last tick is
    /// complete. The body is drawn in a fixed rect, the size of the content of
    /// the window.
    #[test]
    fn the_preview_stays_inside_the_body_and_the_widest_form_fits() {
        let (tree, ids) = bench();
        for preset in [
            Preset::Peaks,
            Preset::Fit(Model::Linear),
            Preset::Integrate,
            Preset::Correct,
            Preset::DirectDeconvolution,
        ] {
            let ctx = context();
            let mut form = form_of(&ids, &preset);
            let id = egui::Id::new("stokesforge_analysis");
            // The content rect of the free 1000 x 660 modal (`DialogNature::Draft`
            // in the shell's `analysis_window`): the window size less its frame,
            // title and footer. These 960 x 560 are an estimate, not a measure:
            // this test proves the real window only while that size matches, and
            // the shell's window tests are the proof for the whole window. The
            // shell's size is not shared, so nothing is made `pub` for a test.
            let rect = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(960.0, 560.0));
            let mut output = None;
            for _ in 0..2 {
                output = Some(frame_of(
                    &ctx,
                    egui::vec2(1000.0, 600.0),
                    Vec::new(),
                    |ui| {
                        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                            analysis_contents(ui, id, &mut form, &inputs(&tree), &mut Vec::new());
                        });
                    },
                ));
            }
            let output = output.expect("two frames");
            let (content, preview): (egui::Rect, egui::Rect) =
                Slot::<LayoutProbeKey>::get(&ctx, id.with(LAYOUT_PROBE))
                    .expect("the body records its layout");
            assert!(
                preview.right() <= content.right() + 0.5,
                "{preset:?}: preview right edge {} beyond the body {}",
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
        }
    }
}
