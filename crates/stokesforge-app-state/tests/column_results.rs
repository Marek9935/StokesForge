//! The Results cell of the column header and its window (#564): which
//! calculations concern a column, the text of the cell, when the row exists,
//! and the one window that shows a column's results.

use stokesforge_analysis::correct::CorrectOp;
use stokesforge_analysis::model::Model;
use stokesforge_analysis::ops::Operation;
use stokesforge_app_state::analysis::{value_label, Preset};
use stokesforge_app_state::i18n::{self, Language};
use stokesforge_app_state::result_table::{blocks_html, blocks_tsv};
use stokesforge_app_state::state::{Action, AppState};
use stokesforge_core::{
    CalculationDraft, Column, ColumnMeta, ColumnRole, NodeId, Project, SeriesRef,
};
use stokesforge_session::Session;

struct Bench {
    _session: Session,
    state: AppState,
    sheet: NodeId,
    x: NodeId,
    y: NodeId,
    /// Carries only a correction: a calculation that produces no values.
    z: NodeId,
}

fn bench() -> Bench {
    let mut project = Project::new("P").unwrap();
    let book = project.add_workbook(project.root(), Some("Book")).unwrap();
    let sheet = project.tree().children(book).unwrap()[0];
    let xs: Vec<f64> = (0..11).map(f64::from).collect();
    let ys: Vec<f64> = xs
        .iter()
        .map(|x| 2.0 * x + 1.0 + (x * 7.0).sin() * 0.1)
        .collect();
    let x = project
        .add_column(sheet, None, Some("X"), Column::from_f64(&xs))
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
    let y = project
        .add_column(sheet, None, Some("Y"), Column::from_f64(&ys))
        .unwrap();
    let z = project
        .add_column(sheet, None, Some("Z"), Column::from_f64(&ys))
        .unwrap();
    project
        .add_calculation(CalculationDraft {
            destination: None,
            operation: Operation::Correct {
                op: CorrectOp::Subtract,
            },
            series: vec![SeriesRef {
                x: Some(x),
                y: z,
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
    let state = AppState::new_with_preferences(
        session.handle(),
        "test.stf".into(),
        stokesforge_app_state::preferences::Preferences::load_from(None),
    )
    .unwrap();
    Bench {
        _session: session,
        state,
        sheet,
        x,
        y,
        z,
    }
}

fn apply(b: &mut Bench, preset: Preset) {
    b.state.dispatch(Action::OpenAnalysis {
        preset,
        sheet: b.sheet,
        columns: vec![b.x, b.y],
    });
    b.state.dispatch(Action::ApplyAnalysis);
}

/// The Y column carries the latest calculation and counts the others; the
/// output column of a calculation shows that calculation; X and a column
/// that only has a correction show nothing.
#[test]
fn the_cell_names_the_latest_calculation_and_counts_the_others() {
    let _language = i18n::test_language(Language::English);
    let mut b = bench();
    apply(&mut b, Preset::Integrate);
    assert_eq!(b.state.column_results_summary(b.y), "Integration");
    apply(&mut b, Preset::Fit(Model::Linear));
    // Latest = highest id = the fit; the integral is the "+1".
    assert_eq!(b.state.column_results_summary(b.y), "Linear Fit +1");

    // An output column belongs to the calculation that created it.
    let fit = *b.state.tree().calculations().keys().last().unwrap();
    let output = b
        .state
        .tree()
        .calculation(fit)
        .unwrap()
        .outputs
        .iter()
        .find_map(|o| o.column)
        .unwrap();
    assert_eq!(b.state.column_results_summary(output), "Linear Fit");

    assert_eq!(b.state.column_results_summary(b.x), "", "X: nothing");
    assert_eq!(
        b.state.column_results_summary(b.z),
        "",
        "a correction produces no values"
    );
    assert!(b.state.column_calculations(b.z).is_empty());
}

/// The row exists only in a sheet with a calculation that has values.
#[test]
fn the_row_exists_once_a_calculation_with_values_concerns_the_sheet() {
    let mut b = bench();
    assert!(
        !b.state.sheet_has_results(b.sheet),
        "only a correction: no row"
    );
    apply(&mut b, Preset::Fit(Model::Linear));
    assert!(b.state.sheet_has_results(b.sheet));
}

/// One window: showing another column replaces the first one.
#[test]
fn a_second_column_is_shown_in_the_same_window() {
    let mut b = bench();
    assert_eq!(b.state.column_results_view(), None);
    b.state.dispatch(Action::ViewColumnResults { column: b.y });
    assert_eq!(b.state.column_results_view(), Some(b.y));
    b.state.dispatch(Action::ViewColumnResults { column: b.x });
    assert_eq!(b.state.column_results_view(), Some(b.x));
    b.state.dispatch(Action::CloseColumnResults);
    assert_eq!(b.state.column_results_view(), None);
}

/// Copy All of the window holds the headers of every block.
#[test]
fn the_copy_of_the_blocks_holds_every_block_with_its_headers() {
    let _language = i18n::test_language(Language::English);
    let mut b = bench();
    apply(&mut b, Preset::Integrate);
    apply(&mut b, Preset::Fit(Model::Linear));
    let blocks = b.state.column_result_blocks(b.y);
    assert_eq!(blocks.len(), 2);
    assert_eq!(blocks[0].title, "Linear Fit", "newest on top");
    assert_eq!(blocks[1].title, "Integration");
    let text = blocks_tsv(&blocks);
    let html = blocks_html(&blocks);
    for title in ["Linear Fit", "Integration"] {
        assert!(text.contains(title), "{text:?}");
        assert!(html.contains(title), "{html:?}");
    }
    assert!(text.contains(&value_label("area.total", None)), "{text:?}");
    assert!(
        text.contains(&value_label(
            stokesforge_app_state::r_squared::R_SQUARED_KEY,
            None
        )),
        "{text:?}"
    );
}
