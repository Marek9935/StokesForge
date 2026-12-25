//! The analysis window (#181, mockups M3 to M5) and the confirmation to
//! delete a calculation (M8).
//!
//! A **modal** window (`modal_dialog_with`) whose body (`analysis_body.rs`) has
//! two columns: the settings on the left (`analysis_forms.rs`), the clickable
//! preview on the right (`analysis_preview.rs`), its tools and the computed
//! values. The window reads the published margins and hands them in; the body
//! hands back whether the preview failed and the pick request. The form lives
//! in `AppState` (`analysis_form_mut`); the window pushes only two actions,
//! `ApplyAnalysis` and `CloseAnalysis`. "Create" (or "Update" when editing)
//! is grayed out while a setting is missing or the preview computation
//! fails; the reason is written in the preview.

use eframe::egui;
use stokesforge_core::number_format::format_with_uncertainty;

use super::dialogs::{
    modal_confirm, modal_dialog_with, ConfirmOutcome, DialogFooter, DialogNature, DialogOutcome,
    InteractiveSize, PlainSize,
};
use super::graph_window::published_auto_margins;
use stokesforge_analysis_forms::analysis_body::{analysis_contents, BodyInputs};
use stokesforge_app_state::analysis::{issue_message, kind_title, Category};
use stokesforge_app_state::state::{Action, AppState, CalculationDelete};
use stokesforge_app_state::tr;
use stokesforge_ui_memory::{Key, Slot};
use stokesforge_widgets::theme;

/// Key of "the last body pass failed", one per dialog (#724): private to this
/// module.
struct FailedKey;
impl Key for FailedKey {
    type Value = bool;
}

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
    let failed = Slot::<FailedKey>::get(ctx, failed_id).unwrap_or(false);
    let issues = form.issues();
    let accept_enabled = issues.is_empty() && !failed;
    // Grayed out, the button says why (S-G1, S-F10): in the footer and in its
    // tooltip: the form's first missing item, otherwise the failed preview.
    let accept_disabled = match issues.first() {
        Some(issue) => issue_message(issue),
        None => tr!("disabled-analysis-issues"),
    };

    let mut pick = None;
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
            let body = analysis_contents(
                ui,
                id,
                form,
                &BodyInputs {
                    tree: &tree,
                    revision,
                    graphs: &graphs,
                    margins: published_auto_margins(ui.ctx()),
                    values_height: values_height(),
                },
                actions,
            );
            Slot::<FailedKey>::set(ui.ctx(), failed_id, body.failed);
            pick = body.pick;
        },
    );
    if let Some(start) = pick {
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
    use stokesforge_ui_testkit::{click, context, frame_of, painted, text_exact, texts};

    #[test]
    fn results_have_three_digits_and_the_uncertainty_two() {
        assert_eq!(format_value(12.3456, None), "12.3");
        assert_eq!(format_value(12.3456, Some(0.0523)), "12.346 ± 0.052");
        assert_eq!(format_value(12.5, Some(f64::NAN)), "12.5");
        assert_eq!(format_value(0.000_012_3, None), "1.23e-5");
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

    /// A preview whose computation fails while the form has no missing item
    /// (a column of nothing but NaN): the body reports it in one frame, and the
    /// next frame's footer greys Create with its reason (#724: the flag lives in
    /// one `Slot` between the two frames). Witness: the body's flag never set.
    #[test]
    fn a_failed_preview_greys_create_in_the_next_frame() {
        let ctx = context();
        let mut project = Project::new("Failing").unwrap();
        let book = project.add_workbook(project.root(), Some("Book")).unwrap();
        let sheet = project.tree().children(book).unwrap()[0];
        let xs: Vec<f64> = (0..21).map(f64::from).collect();
        let nothing = vec![f64::NAN; 21];
        let mut ids = Vec::new();
        for (name, data) in [("A", &xs), ("B", &nothing)] {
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
        let mut state = AppState::new(session.handle(), "test.stf".into()).unwrap();
        state.dispatch(Action::OpenAnalysis {
            preset: Preset::Fit(Model::Linear),
            sheet,
            columns: vec![ids[0], ids[1]],
        });
        let mut output = frame(&ctx, &mut state).0;
        for _ in 0..4 {
            output = frame(&ctx, &mut state).0;
        }
        assert!(
            painted(&output, &tr!("disabled-analysis-issues")),
            "the footer says why Create is greyed"
        );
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
