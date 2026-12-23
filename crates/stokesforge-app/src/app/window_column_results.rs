//! The "Results of <column>" window (#564): every calculation that concerns a
//! column, one titled block each (method, then its inputs and the shared copy
//! table), newest on top, and a single Copy All for the whole window.
//!
//! Opened by a click on the Results cell of a column header
//! (`Action::ViewColumnResults`). One window only: a click on the Results cell
//! of another column shows that column in the same window. Read-only, hence
//! `floating_read_only_with` (a read-only dialog that does not block the
//! grid, so the next Results cell stays clickable): Copy All at the bottom, then Close. Nothing here is stored: the
//! blocks are read from the calculations of the project on every frame
//! (`AppState::column_result_blocks`).

use eframe::egui;
use stokesforge_app_state::result_table::{blocks_html, blocks_tsv, ResultBlock};
use stokesforge_app_state::state::{Action, AppState};
use stokesforge_app_state::tr;

use super::dialogs::{floating_read_only_with, DialogOutcome, PlainSize, SizeClass};
use stokesforge_shared_pieces::result_table::result_table;
use stokesforge_widgets::theme;

/// The Copy All action of a window: every block with values, headers
/// included, as text and HTML. `None` when no block has values.
fn copy_all_action(blocks: &[ResultBlock]) -> Option<Action> {
    blocks
        .iter()
        .any(|b| b.table.is_some())
        .then(|| Action::CopyResultTable {
            text: blocks_tsv(blocks),
            html: blocks_html(blocks),
        })
}

/// Paints the window while a column is shown in it.
pub(super) fn column_results_window(
    ctx: &egui::Context,
    state: &AppState,
    actions: &mut Vec<Action>,
) {
    let Some(column) = state.column_results_view() else {
        return;
    };
    let Some(node) = state.tree().node(column) else {
        actions.push(Action::CloseColumnResults);
        return;
    };
    let long_name = state.column_meta(column).long_name;
    let name = if long_name.is_empty() {
        node.name().to_string()
    } else {
        long_name
    };
    let title = tr!("column-results-title-named", name = name.as_str());
    let blocks = state.column_result_blocks(column);
    let copy_all = copy_all_action(&blocks);
    let id = egui::Id::new("stokesforge_column_results_blocks");
    // Two closures paint the window (footer, body): each fills its own list.
    let mut footer_actions = Vec::new();
    let mut body_actions = Vec::new();
    let outcome = floating_read_only_with(
        ctx,
        egui::Id::new("stokesforge_column_results"),
        &title,
        PlainSize::Class(SizeClass::Medium),
        |ui| {
            // Nothing to copy (no calculation has values): no button, as in
            // the Results pane.
            if let Some(copy_all) = &copy_all {
                if ui
                    .button(tr!("results-copy-all"))
                    .on_hover_text(tr!("results-copy-all", "hint"))
                    .clicked()
                {
                    footer_actions.push(copy_all.clone());
                }
            }
        },
        |ui| {
            if blocks.is_empty() {
                ui.label(theme::dimmed_text(tr!("column-results-none")));
                return;
            }
            theme::page_scroll_area().show(ui, |ui| {
                for block in &blocks {
                    block_contents(ui, id, block, &mut body_actions);
                    ui.add_space(theme::SPACE_SECTION);
                }
            });
        },
    );
    actions.append(&mut footer_actions);
    actions.append(&mut body_actions);
    if outcome != DialogOutcome::Open {
        actions.push(Action::CloseColumnResults);
    }
}

/// One calculation: its title, its inputs, then its table, or the "no values"
/// line with Recalculate (E2: offered although the calculation is up to date).
fn block_contents(ui: &mut egui::Ui, id: egui::Id, block: &ResultBlock, actions: &mut Vec<Action>) {
    ui.label(theme::bold(block.title.as_str()));
    for line in &block.inputs {
        ui.label(line.as_str());
    }
    match &block.table {
        Some(table) => {
            result_table(ui, id.with(("table", block.calculation.raw())), table);
        }
        None => {
            ui.label(theme::dimmed_text(tr!("results-no-values")));
            if ui
                .button(tr!("action-calculation-recalculate"))
                .on_hover_text(tr!("action-calculation-recalculate", "hint"))
                .clicked()
            {
                actions.push(Action::RecalculateCalculations(vec![block.calculation]));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_analysis::ops::Operation;
    use stokesforge_core::{CalculationDraft, Column, ColumnMeta, ColumnRole, Project, SeriesRef};
    use stokesforge_session::Session;
    use stokesforge_ui_testkit::{click, context, frame_of, painted, text_exact, texts};

    /// One column Y with two calculations that produce values (an integral and a
    /// linear fit, kept by `ApplyAnalysis`).
    fn bench() -> (Session, AppState, stokesforge_core::NodeId) {
        use stokesforge_app_state::analysis::Preset;
        let mut project = Project::new("Results").unwrap();
        let book = project.add_workbook(project.root(), Some("Book")).unwrap();
        let sheet = project.tree().children(book).unwrap()[0];
        let xs: Vec<f64> = (0..11).map(f64::from).collect();
        let x = project
            .add_column(sheet, None, Some("A"), Column::from_f64(&xs))
            .unwrap();
        let y = project
            .add_column(sheet, None, Some("B"), Column::from_f64(&xs))
            .unwrap();
        project
            .set_column_meta(
                x,
                ColumnMeta {
                    role: ColumnRole::X,
                    ..ColumnMeta::default()
                },
            )
            .unwrap();
        let session = Session::spawn(project, None).unwrap();
        let mut state = AppState::new(session.handle(), "test.stf".into()).unwrap();
        for preset in [
            Preset::Integrate,
            Preset::Fit(stokesforge_analysis::model::Model::Linear),
        ] {
            state.dispatch(Action::OpenAnalysis {
                preset,
                sheet,
                columns: vec![x, y],
            });
            state.dispatch(Action::ApplyAnalysis);
        }
        state.dispatch(Action::ViewColumnResults { column: y });
        (session, state, y)
    }

    fn frame(ctx: &egui::Context, state: &AppState, actions: &mut Vec<Action>) -> egui::FullOutput {
        frame_of(ctx, egui::vec2(900.0, 700.0), Vec::new(), |ui| {
            column_results_window(ui.ctx(), state, actions);
        })
    }

    /// One block per calculation, the window named after the column; Copy All
    /// carries both blocks, headers included. Witness: copying the first block
    /// only.
    #[test]
    fn the_window_lists_both_calculations_and_copy_all_copies_both() {
        let ctx = context();
        let (session, state, _y) = bench();
        let mut actions = Vec::new();
        for _ in 0..3 {
            frame(&ctx, &state, &mut actions);
        }
        let output = frame(&ctx, &state, &mut actions);
        assert!(painted(
            &output,
            &tr!("column-results-title-named", name = "B")
        ));
        assert!(painted(&output, "Linear Fit"));
        assert!(painted(&output, "Integration"));
        let copy = text_exact(&texts(&output.shapes), &tr!("results-copy-all")).center;
        click(&ctx, copy, egui::PointerButton::Primary, |ui| {
            column_results_window(ui.ctx(), &state, &mut actions)
        });
        let Some(Action::CopyResultTable { text, html }) = actions
            .iter()
            .find(|a| matches!(a, Action::CopyResultTable { .. }))
        else {
            panic!("{actions:?}");
        };
        for title in ["Linear Fit", "Integration"] {
            assert!(text.contains(title), "{text:?}");
            assert!(html.contains(title), "{html:?}");
        }
        session.shutdown().unwrap();
    }

    /// A calculation without values (an old file) says so and offers
    /// Recalculate although it is up to date (E2).
    #[test]
    fn a_calculation_without_values_offers_recalculate() {
        use stokesforge_analysis::integrate::{IntegrateSpec, Under};
        let mut project = Project::new("Results").unwrap();
        let book = project.add_workbook(project.root(), Some("Book")).unwrap();
        let sheet = project.tree().children(book).unwrap()[0];
        let xs: Vec<f64> = (0..5).map(f64::from).collect();
        let x = project
            .add_column(sheet, None, Some("A"), Column::from_f64(&xs))
            .unwrap();
        let y = project
            .add_column(sheet, None, Some("B"), Column::from_f64(&xs))
            .unwrap();
        let id = project
            .add_calculation(CalculationDraft {
                destination: None,
                operation: Operation::Integrate {
                    spec: IntegrateSpec {
                        ranges: vec![],
                        under: Under::Zero,
                        cumulative: false,
                        normalize: false,
                    },
                },
                series: vec![SeriesRef {
                    x: Some(x),
                    y,
                    sigma: None,
                }],
                aux: None,
                references: Vec::new(),
                outputs: vec![],
                results: vec![],
                auto_recalc: false,
                low_r2_dialog: false,
            })
            .unwrap();
        let session = Session::spawn(project, None).unwrap();
        let mut state = AppState::new(session.handle(), "test.stf".into()).unwrap();
        state.dispatch(Action::ViewColumnResults { column: y });
        let ctx = context();
        let mut actions = Vec::new();
        for _ in 0..3 {
            frame(&ctx, &state, &mut actions);
        }
        let output = frame(&ctx, &state, &mut actions);
        assert!(painted(&output, &tr!("results-no-values")));
        let button = text_exact(
            &texts(&output.shapes),
            &tr!("action-calculation-recalculate"),
        )
        .center;
        click(&ctx, button, egui::PointerButton::Primary, |ui| {
            column_results_window(ui.ctx(), &state, &mut actions)
        });
        assert!(
            actions.contains(&Action::RecalculateCalculations(vec![id])),
            "{actions:?}"
        );
        session.shutdown().unwrap();
    }
}
