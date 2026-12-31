//! Linked transposed sheets (#253): creation, completion, refusals, derived
//! states (stale, modified), refresh and life of the link.

use stokesforge_core::{
    transpose_value_refusal, Column, ColumnMeta, ColumnRole, ColumnType, CoreError, FollowMode,
    MixedCell, NodeId, Project, ValueBlock, XDisagreement, TRANSPOSE_MARK,
};

struct Fixture {
    project: Project,
    book: NodeId,
    sheet: NodeId,
    cols: Vec<NodeId>,
}

/// Three columns (t = 0, 10, 20) of three rows, unit "a.u.".
fn fixture() -> Fixture {
    let mut project = Project::new("P").unwrap();
    let book = project.add_workbook(project.root(), Some("Book")).unwrap();
    let sheet = project.tree().children(book).unwrap()[0];
    let mut cols = Vec::new();
    for (i, data) in [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0]]
        .iter()
        .enumerate()
    {
        let mut column = Column::from_f64(data);
        column.set_meta(ColumnMeta {
            x_prime: Some(10.0 * i as f64),
            unit: "a.u.".into(),
            ..ColumnMeta::default()
        });
        cols.push(
            project
                .add_column(sheet, None, Some(&format!("S{i}")), column)
                .unwrap(),
        );
    }
    Fixture {
        project,
        book,
        sheet,
        cols,
    }
}

fn name(p: &Project, id: NodeId) -> String {
    p.tree().get(id).unwrap().name().to_string()
}

fn values(p: &Project, id: NodeId) -> Vec<f64> {
    p.tree()
        .node(id)
        .unwrap()
        .as_column()
        .unwrap()
        .numeric_view()
        .unwrap()
        .to_vec()
}

fn children(p: &Project, id: NodeId) -> Vec<NodeId> {
    p.tree().children(id).unwrap().to_vec()
}

fn state(p: &Project, sheet: NodeId) -> (bool, bool) {
    let s = p.tree().transpose_link(sheet).unwrap().state(p.tree());
    (s.stale, s.modified)
}

#[test]
fn creates_the_sheet_after_the_source_with_x_prime_then_the_row() {
    let mut f = fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[1]).unwrap();
    assert_eq!(name(&f.project, sheet), format!("Sheet1{TRANSPOSE_MARK}"));
    let books = children(&f.project, f.book);
    assert_eq!(books, vec![f.sheet, sheet], "right after the source");
    let cols = children(&f.project, sheet);
    assert_eq!(cols.len(), 2);
    assert_eq!(name(&f.project, cols[0]), "x'");
    assert_eq!(name(&f.project, cols[1]), "Row 2");
    assert_eq!(values(&f.project, cols[0]), vec![0.0, 10.0, 20.0]);
    assert_eq!(values(&f.project, cols[1]), vec![2.0, 5.0, 8.0]);
    let meta = f
        .project
        .tree()
        .node(cols[1])
        .unwrap()
        .as_column()
        .unwrap()
        .meta()
        .clone();
    assert_eq!(meta.long_name, "Row 2 of Sheet1");
    assert_eq!(meta.unit, "a.u.");
    assert_eq!(
        f.project.tree().transposed_from(f.sheet).map(|(s, _)| s),
        Some(sheet)
    );
    assert_eq!(state(&f.project, sheet), (false, false));
}

#[test]
fn a_row_asked_again_reuses_its_column_and_a_new_row_is_appended() {
    let mut f = fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    let first = children(&f.project, sheet)[1];
    assert_eq!(f.project.transpose_rows(f.sheet, &[0]).unwrap(), sheet);
    assert_eq!(children(&f.project, sheet).len(), 2);
    assert_eq!(children(&f.project, sheet)[1], first);
    f.project.transpose_rows(f.sheet, &[2, 0]).unwrap();
    let cols = children(&f.project, sheet);
    assert_eq!(cols.len(), 3);
    assert_eq!(name(&f.project, cols[2]), "Row 3");
    assert_eq!(f.project.tree().transposes().len(), 1);
}

#[test]
fn a_short_column_gives_a_missing_cell() {
    let mut f = fixture();
    let short = f.cols[1];
    f.project.set_length(short, 1).unwrap();
    let sheet = f.project.transpose_rows(f.sheet, &[2]).unwrap();
    let row = values(&f.project, children(&f.project, sheet)[1]);
    assert_eq!(row[0], 3.0);
    assert!(row[1].is_nan());
    assert_eq!(row[2], 9.0);
}

#[test]
fn refuses_a_column_without_x_prime_and_names_its_letter() {
    let mut f = fixture();
    f.project
        .add_column(f.sheet, None, Some("Time"), Column::from_f64(&[1.0]))
        .unwrap();
    let before = f.project.tree().clone();
    let error = f.project.transpose_rows(f.sheet, &[0]).unwrap_err();
    assert_eq!(
        error,
        CoreError::TransposeNoXPrime {
            letter: "D".into(),
            name: "Time".into()
        }
    );
    assert_eq!(
        f.project.tree().as_ref(),
        before.as_ref(),
        "nothing is created"
    );
}

#[test]
fn only_y_columns_are_transposed_and_an_x_column_without_x_prime_is_skipped() {
    let mut f = fixture();
    let mut x = Column::from_f64(&[0.0, 1.0, 2.0]);
    x.set_meta(ColumnMeta {
        role: ColumnRole::X,
        ..ColumnMeta::default()
    });
    f.project
        .add_column(f.sheet, Some(0), Some("Time"), x)
        .unwrap();
    let sheet = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    let cols = children(&f.project, sheet);
    assert_eq!(values(&f.project, cols[0]), vec![0.0, 10.0, 20.0]);
    assert_eq!(values(&f.project, cols[1]), vec![1.0, 4.0, 7.0]);
    assert_eq!(state(&f.project, sheet), (false, false));
}

#[test]
fn refuses_a_text_column_but_not_a_mixed_one_without_text() {
    let mut f = fixture();
    let c = f.cols[0];
    f.project.set_column_type(c, ColumnType::Mixed).unwrap();
    assert!(f.project.transpose_rows(f.sheet, &[0]).is_ok());
    f.project
        .set_values(c, 0, ValueBlock::Mixed(vec![MixedCell::Text("n/a".into())]))
        .unwrap();
    let error = f.project.transpose_rows(f.sheet, &[1]).unwrap_err();
    assert_eq!(
        error,
        CoreError::TransposeNotNumeric {
            letter: "A".into(),
            name: "S0".into()
        }
    );
}

/// A user sheet `Sheet1T` (or `Sheet1t`) reserves the name `Sheet1ᵀ` (#494):
/// the transposed sheet is `Sheet1ᵀ 2`, the creation is never blocked.
#[test]
fn a_sheet_named_with_a_plain_t_takes_the_name_of_the_transposed_sheet() {
    let mut f = fixture();
    f.project.add_worksheet(f.book, Some("Sheet1t")).unwrap();
    let sheet = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    assert_eq!(name(&f.project, sheet), format!("Sheet1{TRANSPOSE_MARK} 2"));
}

#[test]
fn a_taken_name_is_not_reused_unless_the_sheet_is_linked() {
    let mut f = fixture();
    let squatter = f
        .project
        .add_worksheet(f.book, Some(&format!("Sheet1{TRANSPOSE_MARK}")))
        .unwrap();
    let sheet = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    assert_ne!(sheet, squatter);
    assert_eq!(name(&f.project, sheet), format!("Sheet1{TRANSPOSE_MARK} 2"));
    assert_eq!(f.project.transpose_rows(f.sheet, &[1]).unwrap(), sheet);
}

#[test]
fn stale_when_a_source_value_an_x_prime_or_the_columns_change() {
    let mut f = fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    f.project
        .set_values(f.cols[2], 0, ValueBlock::Float(vec![99.0]))
        .unwrap();
    assert_eq!(state(&f.project, sheet), (true, false));
    f.project.recalculate_transpose(sheet).unwrap();
    assert_eq!(state(&f.project, sheet), (false, false));
    assert_eq!(
        values(&f.project, children(&f.project, sheet)[1]),
        vec![1.0, 4.0, 99.0]
    );

    let mut meta = f
        .project
        .tree()
        .node(f.cols[0])
        .unwrap()
        .as_column()
        .unwrap()
        .meta()
        .clone();
    meta.x_prime = Some(-1.0);
    f.project.set_column_meta(f.cols[0], meta).unwrap();
    assert_eq!(
        state(&f.project, sheet),
        (true, false),
        "x' read with the version"
    );
    f.project.recalculate_transpose(sheet).unwrap();
    assert_eq!(
        values(&f.project, children(&f.project, sheet)[0]),
        vec![-1.0, 10.0, 20.0]
    );

    let mut extra = Column::from_f64(&[0.0]);
    extra.set_meta(ColumnMeta {
        x_prime: Some(30.0),
        ..ColumnMeta::default()
    });
    let added = f
        .project
        .add_column(f.sheet, None, Some("S3"), extra)
        .unwrap();
    assert_eq!(state(&f.project, sheet), (true, false), "column added");
    f.project.recalculate_transpose(sheet).unwrap();
    f.project.remove(added).unwrap();
    assert_eq!(state(&f.project, sheet), (true, false), "column removed");
}

#[test]
fn only_a_value_edit_of_a_linked_column_marks_the_sheet_modified() {
    let mut f = fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    let row = children(&f.project, sheet)[1];
    f.project.rename(row, "My spectrum").unwrap();
    f.project.set_column_type(row, ColumnType::Mixed).unwrap();
    f.project.set_column_type(row, ColumnType::Numeric).unwrap();
    f.project
        .add_column(sheet, None, Some("Mine"), Column::from_f64(&[1.0]))
        .unwrap();
    assert_eq!(state(&f.project, sheet), (false, false));
    f.project
        .set_values(row, 1, ValueBlock::Float(vec![-5.0]))
        .unwrap();
    assert_eq!(state(&f.project, sheet), (false, true));
}

#[test]
fn recalculating_a_modified_sheet_erases_the_edits_and_recreates_a_deleted_column() {
    let mut f = fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[0, 1]).unwrap();
    let cols = children(&f.project, sheet);
    f.project
        .set_values(cols[1], 0, ValueBlock::Float(vec![-5.0]))
        .unwrap();
    f.project.remove(cols[2]).unwrap();
    f.project.recalculate_transpose(sheet).unwrap();
    let cols = children(&f.project, sheet);
    assert_eq!(cols.len(), 3);
    assert_eq!(values(&f.project, cols[1]), vec![1.0, 4.0, 7.0]);
    assert_eq!(values(&f.project, cols[2]), vec![2.0, 5.0, 8.0]);
    assert_eq!(state(&f.project, sheet), (false, false));
}

#[test]
fn recalculating_writes_fresh_column_versions() {
    let mut f = fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    let row = children(&f.project, sheet)[1];
    let version = |p: &Project| p.tree().node(row).unwrap().as_column().unwrap().version();
    let before = version(&f.project);
    f.project.recalculate_transpose(sheet).unwrap();
    assert_ne!(version(&f.project), before, "data write: new version");
}

#[test]
fn completing_a_stale_untouched_sheet_refreshes_it() {
    let mut f = fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    f.project
        .set_values(f.cols[0], 1, ValueBlock::Float(vec![42.0]))
        .unwrap();
    f.project.transpose_rows(f.sheet, &[1]).unwrap();
    assert_eq!(state(&f.project, sheet), (false, false));
    assert_eq!(
        values(&f.project, children(&f.project, sheet)[2]),
        vec![42.0, 5.0, 8.0]
    );
}

#[test]
fn the_link_follows_a_rename_and_loses_nothing_when_the_source_goes() {
    let mut f = fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    f.project.rename(f.sheet, "New").unwrap();
    assert_eq!(name(&f.project, sheet), format!("New{TRANSPOSE_MARK}"));
    // A name the user gave themselves is no longer overwritten.
    f.project.rename(sheet, "Kinetics").unwrap();
    f.project.rename(f.sheet, "Other").unwrap();
    assert_eq!(name(&f.project, sheet), "Kinetics");
    let cols = children(&f.project, sheet);
    f.project.remove(f.sheet).unwrap();
    assert!(f.project.tree().transposes().is_empty());
    assert_eq!(children(&f.project, sheet), cols, "no data lost");
}

#[test]
fn removing_the_transposed_sheet_drops_the_link_and_a_copy_is_ordinary() {
    let mut f = fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    let copy = f.project.duplicate_worksheet(f.sheet, "Copy").unwrap();
    assert!(f.project.tree().transposed_from(copy).is_none());
    let copy_of_transposed = f.project.duplicate_worksheet(sheet, "Copy ᵀ").unwrap();
    assert!(f
        .project
        .tree()
        .transpose_link(copy_of_transposed)
        .is_none());
    f.project.remove(sheet).unwrap();
    assert!(f.project.tree().transposes().is_empty());
}

// -- #463: Recalculate automatically -------------------------------------------

fn version(p: &Project, id: NodeId) -> u64 {
    p.tree().node(id).unwrap().as_column().unwrap().version()
}

fn formula(p: &mut Project, column: NodeId, text: &str) {
    let formula = p.tree().formula_from_letters(column, text).unwrap();
    p.set_column_meta(
        column,
        ColumnMeta {
            formula: Some(formula),
            ..ColumnMeta::default()
        },
    )
    .unwrap();
}

#[test]
fn a_new_link_is_checked_and_completing_an_unchecked_one_leaves_it_unchecked() {
    let mut f = fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    assert!(f.project.tree().transpose_link(sheet).unwrap().auto_recalc);
    f.project.set_transpose_auto(sheet, false).unwrap();
    f.project.transpose_rows(f.sheet, &[0, 1]).unwrap();
    assert!(!f.project.tree().transpose_link(sheet).unwrap().auto_recalc);
}

#[test]
fn following_rewrites_the_rows_of_a_changed_source_and_only_when_checked() {
    let mut f = fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[0, 1]).unwrap();
    let cols = children(&f.project, sheet);
    f.project
        .set_values(f.cols[1], 0, ValueBlock::Float(vec![40.0]))
        .unwrap();
    assert_eq!(state(&f.project, sheet), (true, false));
    // Unchecked: nothing happens, the snapshot stays as it was.
    f.project.set_transpose_auto(sheet, false).unwrap();
    assert!(!f.project.follow_transpose(sheet).unwrap());
    assert_eq!(values(&f.project, cols[1]), vec![1.0, 4.0, 7.0]);
    // Checked: the row follows and the sheet is up to date.
    f.project.set_transpose_auto(sheet, true).unwrap();
    assert!(f.project.follow_transpose(sheet).unwrap());
    assert_eq!(values(&f.project, cols[1]), vec![1.0, 40.0, 7.0]);
    assert_eq!(values(&f.project, cols[2]), vec![2.0, 5.0, 8.0]);
    assert_eq!(state(&f.project, sheet), (false, false));
    // Up to date: a second call does nothing.
    assert!(!f.project.follow_transpose(sheet).unwrap());
}

#[test]
fn following_keeps_the_version_of_a_column_that_comes_out_the_same() {
    let mut f = fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[0, 1]).unwrap();
    let cols = children(&f.project, sheet);
    // The same value typed again: the source gets a fresh version, the numbers
    // do not change. Witness: `overwrite` instead of a comparison.
    f.project
        .set_values(f.cols[0], 0, ValueBlock::Float(vec![1.0]))
        .unwrap();
    assert_eq!(state(&f.project, sheet), (true, false));
    let before: Vec<u64> = cols.iter().map(|c| version(&f.project, *c)).collect();
    assert!(
        !f.project.follow_transpose(sheet).unwrap(),
        "nothing written"
    );
    let after: Vec<u64> = cols.iter().map(|c| version(&f.project, *c)).collect();
    assert_eq!(before, after);
    assert_eq!(state(&f.project, sheet), (false, false), "re-read");
}

#[test]
fn following_never_overwrites_a_typed_value_nor_recreates_a_deleted_column() {
    let mut f = fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[0, 1]).unwrap();
    let cols = children(&f.project, sheet);
    // Rule 4: a value typed in Row 1 stops the sheet from following.
    f.project
        .set_values(cols[1], 0, ValueBlock::Float(vec![-1.0]))
        .unwrap();
    f.project
        .set_values(f.cols[1], 0, ValueBlock::Float(vec![40.0]))
        .unwrap();
    assert_eq!(state(&f.project, sheet), (true, true));
    assert!(!f.project.follow_transpose(sheet).unwrap());
    assert_eq!(values(&f.project, cols[1])[0], -1.0);
    assert_eq!(
        values(&f.project, cols[2]),
        vec![2.0, 5.0, 8.0],
        "other rows wait"
    );
    // Relink brings it all back.
    f.project.recalculate_transpose(sheet).unwrap();
    assert_eq!(values(&f.project, cols[1]), vec![1.0, 40.0, 7.0]);
    // E8: a deleted Row column is not brought back by following.
    f.project.remove(cols[2]).unwrap();
    f.project
        .set_values(f.cols[2], 0, ValueBlock::Float(vec![70.0]))
        .unwrap();
    assert!(f.project.follow_transpose(sheet).unwrap());
    assert_eq!(children(&f.project, sheet).len(), 2, "x' and Row 1 only");
    assert_eq!(values(&f.project, cols[1]), vec![1.0, 40.0, 70.0]);
}

#[test]
fn a_source_that_cannot_be_followed_keeps_the_last_numbers_and_names_the_column() {
    let mut f = fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    let cols = children(&f.project, sheet);
    let mut bare = Column::from_f64(&[0.5, 0.5, 0.5]);
    bare.set_meta(ColumnMeta::default());
    f.project
        .add_column(f.sheet, None, Some("NoXPrime"), bare)
        .unwrap();
    let error = f.project.follow_transpose(sheet).unwrap_err();
    assert!(matches!(error, CoreError::TransposeNoXPrime { ref letter, .. } if letter == "D"));
    assert_eq!(values(&f.project, cols[1]), vec![1.0, 4.0, 7.0]);
    assert_eq!(state(&f.project, sheet), (true, false), "stays out of date");
    assert!(matches!(
        stokesforge_core::unfollowable_column(f.project.tree(), f.sheet),
        Some(CoreError::TransposeNoXPrime { .. })
    ));
}

// Rules 2 and 3 and E1: what counts as "the source calculates from its sheet".

/// Sheet2 in the same book, with one column `P`.
fn second_sheet(f: &mut Fixture) -> (NodeId, NodeId) {
    let sheet2 = f.project.add_worksheet(f.book, Some("Sheet2")).unwrap();
    let p = f
        .project
        .add_column(sheet2, None, Some("P"), Column::from_f64(&[1.0, 2.0, 3.0]))
        .unwrap();
    (sheet2, p)
}

#[test]
fn a_direct_formula_of_the_source_reading_the_followed_sheet_is_refused() {
    let mut f = fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    let cols = children(&f.project, sheet);
    let label = f
        .project
        .add_column(
            f.sheet,
            None,
            Some("Label"),
            Column::new(ColumnType::Numeric),
        )
        .unwrap();
    let text = format!("max('{}'!B)", name(&f.project, sheet));
    // Strict entry and field: refused / kept with the error.
    let entry = f.project.tree().formula_for_entry(label, &text);
    assert!(
        matches!(
            entry,
            Err(stokesforge_core::FormulaError::ReadsFollowingSheet { .. })
        ),
        "{entry:?}"
    );
    let (kept, error) = f.project.tree().formula_keeping(label, &text);
    assert!(matches!(
        error,
        Some(stokesforge_core::FormulaError::ReadsFollowingSheet { .. })
    ));
    // Stored anyway (an older file, a paste): the question sees it, whatever
    // the role of the column (case 3: a label column).
    f.project
        .set_column_meta(
            label,
            ColumnMeta {
                role: ColumnRole::Label,
                formula: Some(kept),
                ..ColumnMeta::default()
            },
        )
        .unwrap();
    let readers = f.project.tree().columns_reading_followed_sheet();
    assert_eq!(readers.get(&label), Some(&sheet));
    // Rule 3: once unchecked, rechecking is refused, the refusal names the column.
    f.project.set_transpose_auto(sheet, false).unwrap();
    assert!(f.project.tree().columns_reading_followed_sheet().is_empty());
    let refusal = f.project.set_transpose_auto(sheet, true).unwrap_err();
    assert!(
        matches!(refusal, CoreError::TransposeSourceReadsIt { ref letter, .. } if letter == "D"),
        "{refusal:?}"
    );
    assert!(!f.project.tree().transpose_link(sheet).unwrap().auto_recalc);
    // Remove the formula: the box can be checked again.
    f.project
        .set_column_meta(label, ColumnMeta::default())
        .unwrap();
    f.project.set_transpose_auto(sheet, true).unwrap();
    let _ = cols;
}

#[test]
fn a_chain_through_another_sheet_is_refused_but_another_sheet_reading_is_not() {
    let mut f = fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    let (_sheet2, p) = second_sheet(&mut f);
    // Sheet2!P reads the followed sheet, nothing comes back: allowed.
    let tname = name(&f.project, sheet);
    let text = format!("max('{tname}'!B)");
    let allowed = f.project.tree().formula_for_entry(p, &text);
    assert!(allowed.is_ok(), "{allowed:?}");
    formula(&mut f.project, p, &text);
    assert!(f.project.tree().columns_reading_followed_sheet().is_empty());
    // A column of Sheet1 reading Sheet2!P closes the chain: refused.
    let d = f
        .project
        .add_column(f.sheet, None, Some("D"), Column::new(ColumnType::Numeric))
        .unwrap();
    let chain = f.project.tree().formula_for_entry(d, "max(Sheet2!A)");
    assert!(
        matches!(
            chain,
            Err(stokesforge_core::FormulaError::ReadsFollowingSheet { .. })
        ),
        "{chain:?}"
    );
    // And the same entry in the other order: the formula of Sheet2 refused
    // when Sheet1's column already reads it.
    f.project.set_transpose_auto(sheet, false).unwrap();
    formula(&mut f.project, d, "max(Sheet2!A)");
    f.project.set_column_meta(p, ColumnMeta::default()).unwrap();
    f.project.set_transpose_auto(sheet, true).unwrap();
    let late = f.project.tree().formula_for_entry(p, &text);
    assert!(
        matches!(
            late,
            Err(stokesforge_core::FormulaError::ReadsFollowingSheet { .. })
        ),
        "{late:?}"
    );
}

#[test]
fn an_analysis_reading_the_followed_sheet_may_not_land_in_the_source() {
    use stokesforge_analysis::correct::CorrectOp;
    use stokesforge_analysis::ops::Operation;
    use stokesforge_core::{CalculationDraft, OutputDraft, SeriesRef, SeriesResult};

    let mut f = fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    let cols = children(&f.project, sheet);
    let draft = |x: NodeId, y: NodeId| CalculationDraft {
        destination: None,
        operation: Operation::Correct {
            op: CorrectOp::Divide,
        },
        series: vec![SeriesRef {
            x: Some(x),
            y,
            sigma: None,
        }],
        aux: None,
        references: Vec::new(),
        outputs: vec![OutputDraft {
            series: 0,
            key: "corrected".to_string(),
            index: None,
            meta: ColumnMeta::default(),
            data: vec![1.0, 2.0, 3.0],
        }],
        results: vec![SeriesResult::default()],
        auto_recalc: true,
        low_r2_dialog: true,
    };
    // Y in the source, x' from the followed sheet: the result lands in the
    // source (case 4). Refused, and nothing is left behind.
    let before = f.project.tree().clone();
    let refused = f.project.add_calculation(draft(cols[0], f.cols[0]));
    assert!(
        matches!(
            refused,
            Err(CoreError::CalculationReadsFollowingSheet { .. })
        ),
        "{refused:?}"
    );
    assert_eq!(f.project.tree().as_ref(), before.as_ref());
    // Analyzing a Row of the followed sheet lands in that sheet: allowed.
    f.project.add_calculation(draft(cols[0], cols[1])).unwrap();
    // An analysis with its own box unchecked is refused too (#463, G3).
    let mut manual = draft(cols[0], f.cols[0]);
    manual.auto_recalc = false;
    assert!(
        matches!(
            f.project.add_calculation(manual),
            Err(CoreError::CalculationReadsFollowingSheet { .. })
        ),
        "own box unchecked"
    );
    // Unchecked, the source may calculate from the sheet.
    f.project.set_transpose_auto(sheet, false).unwrap();
    f.project
        .add_calculation(draft(cols[0], f.cols[0]))
        .unwrap();
}

#[test]
fn a_loop_through_two_followed_sheets_is_refused() {
    let mut f = fixture();
    let first = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    let sheet2 = f.project.add_worksheet(f.book, Some("Sheet2")).unwrap();
    let mut p = Column::from_f64(&[1.0, 2.0, 3.0]);
    p.set_meta(ColumnMeta {
        x_prime: Some(5.0),
        ..ColumnMeta::default()
    });
    f.project.add_column(sheet2, None, Some("P"), p).unwrap();
    let second = f.project.transpose_rows(sheet2, &[0]).unwrap();
    // Added after the link: it is a Y column of Sheet2, so the second sheet
    // depends on it (the link is an edge of the graph).
    let q = f
        .project
        .add_column(sheet2, None, Some("Q"), Column::new(ColumnType::Numeric))
        .unwrap();
    let d = f
        .project
        .add_column(f.sheet, None, Some("D"), Column::new(ColumnType::Numeric))
        .unwrap();
    // Sheet1!D reads the second sheet: no loop yet.
    let text = format!("max('{}'!B)", name(&f.project, second));
    assert!(f.project.tree().formula_for_entry(d, &text).is_ok());
    formula(&mut f.project, d, &text);
    // Sheet2!Q reading the first sheet closes the loop D -> second sheet ->
    // Sheet2 (link) -> Q -> first sheet -> Sheet1 (link) -> D.
    let closing = format!("max('{}'!B)", name(&f.project, first));
    let refused = f.project.tree().formula_for_entry(q, &closing);
    assert!(
        matches!(
            refused,
            Err(stokesforge_core::FormulaError::ReadsFollowingSheet { .. })
        ),
        "{refused:?}"
    );
}

// -- #484: Recalculate, Relink and Analyze Rows refuse a loop -------------------

/// Stores the formula `text` on `column` the way an older file or a paste does
/// (kept although refused), with the given role and x'.
fn store_kept(p: &mut Project, column: NodeId, text: &str, role: ColumnRole, x_prime: Option<f64>) {
    let (kept, _error) = p.tree().formula_keeping(column, text);
    p.set_column_meta(
        column,
        ColumnMeta {
            role,
            formula: Some(kept),
            x_prime,
            ..ColumnMeta::default()
        },
    )
    .unwrap();
}

fn y_column(project: &mut Project, sheet: NodeId, name: &str) -> NodeId {
    project
        .add_column(sheet, None, Some(name), Column::from_f64(&[0.0, 0.0, 0.0]))
        .unwrap()
}

fn assert_reads_it(result: Result<(), CoreError>, expected_letter: &str) {
    match result {
        Err(CoreError::TransposeSourceReadsIt { letter, .. }) => {
            assert_eq!(letter, expected_letter)
        }
        other => panic!("expected TransposeSourceReadsIt, got {other:?}"),
    }
}

#[test]
fn recalculate_is_refused_for_a_chain_through_a_second_sheet() {
    let mut f = fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    let (_sheet2, p) = second_sheet(&mut f);
    let tname = name(&f.project, sheet);
    store_kept(
        &mut f.project,
        p,
        &format!("max('{tname}'!B)"),
        ColumnRole::Y,
        None,
    );
    let d = y_column(&mut f.project, f.sheet, "D");
    store_kept(
        &mut f.project,
        d,
        "max(Sheet2!A)",
        ColumnRole::Y,
        Some(30.0),
    );
    let before = f.project.tree().clone();
    assert_reads_it(f.project.recalculate_transpose(sheet), "D");
    assert_eq!(f.project.tree().as_ref(), before.as_ref());
}

#[test]
fn recalculate_is_refused_for_a_loop_through_two_followed_sheets() {
    let mut f = fixture();
    let first = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    let sheet2 = f.project.add_worksheet(f.book, Some("Sheet2")).unwrap();
    let mut p = Column::from_f64(&[1.0, 2.0, 3.0]);
    p.set_meta(ColumnMeta {
        x_prime: Some(5.0),
        ..ColumnMeta::default()
    });
    f.project.add_column(sheet2, None, Some("P"), p).unwrap();
    let second = f.project.transpose_rows(sheet2, &[0]).unwrap();
    let q = y_column(&mut f.project, sheet2, "Q");
    let d = y_column(&mut f.project, f.sheet, "D");
    let to_second = format!("max('{}'!B)", name(&f.project, second));
    let to_first = format!("max('{}'!B)", name(&f.project, first));
    store_kept(&mut f.project, d, &to_second, ColumnRole::Y, Some(30.0));
    store_kept(&mut f.project, q, &to_first, ColumnRole::Y, Some(6.0));
    assert_reads_it(f.project.recalculate_transpose(first), "D");
    assert_reads_it(f.project.recalculate_transpose(second), "B");
}

#[test]
fn recalculate_is_refused_for_a_label_column_reading_the_sheet() {
    let mut f = fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    let label = y_column(&mut f.project, f.sheet, "Label");
    let text = format!("max('{}'!B)", name(&f.project, sheet));
    store_kept(&mut f.project, label, &text, ColumnRole::Label, None);
    assert_reads_it(f.project.recalculate_transpose(sheet), "D");
}

#[test]
fn recalculate_is_not_refused_because_another_sheet_reads_the_followed_one() {
    let mut f = fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    let (_sheet2, p) = second_sheet(&mut f);
    let text = format!("max('{}'!B)", name(&f.project, sheet));
    store_kept(&mut f.project, p, &text, ColumnRole::Y, None);
    f.project.recalculate_transpose(sheet).unwrap();
}

#[test]
fn a_reader_without_x_prime_is_refused_as_no_x_prime_before_the_loop() {
    let mut f = fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    let d = y_column(&mut f.project, f.sheet, "D");
    let text = format!("max('{}'!B)", name(&f.project, sheet));
    store_kept(&mut f.project, d, &text, ColumnRole::Y, None);
    let error = f.project.recalculate_transpose(sheet).unwrap_err();
    assert!(
        matches!(error, CoreError::TransposeNoXPrime { .. }),
        "{error:?}"
    );
}

// Index mode (#493): no x' on any Y column, the x' column numbers them 1, 2, 3...

fn set_x_prime(p: &mut Project, column: NodeId, x_prime: Option<f64>) {
    let mut meta = p
        .tree()
        .node(column)
        .unwrap()
        .as_column()
        .unwrap()
        .meta()
        .clone();
    meta.x_prime = x_prime;
    p.set_column_meta(column, meta).unwrap();
}

fn long_name(p: &Project, column: NodeId) -> String {
    p.tree()
        .node(column)
        .unwrap()
        .as_column()
        .unwrap()
        .meta()
        .long_name
        .clone()
}

/// The fixture with no x' at all on its three Y columns.
fn bare_fixture() -> Fixture {
    let mut f = fixture();
    for c in f.cols.clone() {
        set_x_prime(&mut f.project, c, None);
    }
    f
}

#[test]
fn without_any_x_prime_the_x_column_numbers_the_y_columns() {
    let mut f = bare_fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[1]).unwrap();
    let cols = children(&f.project, sheet);
    assert_eq!(values(&f.project, cols[0]), vec![1.0, 2.0, 3.0]);
    assert_eq!(values(&f.project, cols[1]), vec![2.0, 5.0, 8.0]);
    assert_eq!(name(&f.project, cols[0]), "x'");
    assert_eq!(long_name(&f.project, cols[0]), "Column number");
    assert!(f
        .project
        .tree()
        .transpose_link(sheet)
        .unwrap()
        .is_index_mode());
    assert_eq!(state(&f.project, sheet), (false, false));
    // The source is never written.
    for c in &f.cols {
        let meta = f
            .project
            .tree()
            .node(*c)
            .unwrap()
            .as_column()
            .unwrap()
            .meta();
        assert_eq!(meta.x_prime, None);
    }
}

#[test]
fn the_rank_skips_the_columns_that_are_not_y() {
    let mut f = bare_fixture();
    let mut x = Column::from_f64(&[0.0, 1.0, 2.0]);
    x.set_meta(ColumnMeta {
        role: ColumnRole::X,
        ..ColumnMeta::default()
    });
    f.project
        .add_column(f.sheet, Some(0), Some("Time"), x)
        .unwrap();
    let mut label = Column::from_f64(&[0.0, 0.0, 0.0]);
    label.set_meta(ColumnMeta {
        role: ColumnRole::Label,
        ..ColumnMeta::default()
    });
    f.project
        .add_column(f.sheet, Some(2), Some("Tag"), label)
        .unwrap();
    let sheet = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    let cols = children(&f.project, sheet);
    assert_eq!(values(&f.project, cols[0]), vec![1.0, 2.0, 3.0]);
}

#[test]
fn an_x_prime_on_the_x_column_only_is_index_mode() {
    let mut f = bare_fixture();
    let mut x = Column::from_f64(&[0.0, 1.0, 2.0]);
    x.set_meta(ColumnMeta {
        role: ColumnRole::X,
        x_prime: Some(5.0),
        ..ColumnMeta::default()
    });
    f.project
        .add_column(f.sheet, Some(0), Some("Time"), x)
        .unwrap();
    let sheet = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    let cols = children(&f.project, sheet);
    assert_eq!(values(&f.project, cols[0]), vec![1.0, 2.0, 3.0]);
}

#[test]
fn real_x_prime_added_on_every_column_makes_the_index_sheet_stale_then_recalculate_takes_them() {
    let mut f = bare_fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    f.project.set_transpose_auto(sheet, false).unwrap();
    for (i, c) in f.cols.clone().into_iter().enumerate() {
        set_x_prime(&mut f.project, c, Some(10.0 * i as f64 + 0.5));
    }
    assert_eq!(state(&f.project, sheet), (true, false));
    let cols = children(&f.project, sheet);
    assert_eq!(values(&f.project, cols[0]), vec![1.0, 2.0, 3.0]);
    f.project.recalculate_transpose(sheet).unwrap();
    assert_eq!(values(&f.project, cols[0]), vec![0.5, 10.5, 20.5]);
    assert_eq!(long_name(&f.project, cols[0]), "x' of Sheet1");
    assert!(!f
        .project
        .tree()
        .transpose_link(sheet)
        .unwrap()
        .is_index_mode());
}

#[test]
fn a_followed_index_sheet_takes_real_x_prime_by_itself() {
    let mut f = bare_fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    for (i, c) in f.cols.clone().into_iter().enumerate() {
        set_x_prime(&mut f.project, c, Some(10.0 * i as f64 + 0.5));
    }
    assert!(f.project.follow_transpose(sheet).unwrap());
    let cols = children(&f.project, sheet);
    assert_eq!(values(&f.project, cols[0]), vec![0.5, 10.5, 20.5]);
    assert_eq!(long_name(&f.project, cols[0]), "x' of Sheet1");
}

#[test]
fn a_new_y_column_without_x_prime_extends_the_numbers_when_following() {
    let mut f = bare_fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    f.project
        .add_column(f.sheet, None, Some("D"), Column::from_f64(&[1.0, 2.0, 3.0]))
        .unwrap();
    assert!(f.project.follow_transpose(sheet).unwrap());
    let cols = children(&f.project, sheet);
    assert_eq!(values(&f.project, cols[0]), vec![1.0, 2.0, 3.0, 4.0]);
}

#[test]
fn an_x_prime_on_one_column_only_refuses_and_keeps_the_numbers() {
    let mut f = bare_fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    set_x_prime(&mut f.project, f.cols[0], Some(3.0));
    let error = f.project.follow_transpose(sheet).unwrap_err();
    assert!(matches!(error, CoreError::TransposeNoXPrime { ref letter, .. } if letter == "B"));
    let cols = children(&f.project, sheet);
    assert_eq!(values(&f.project, cols[0]), vec![1.0, 2.0, 3.0]);
    assert_eq!(state(&f.project, sheet), (true, false));
    assert!(matches!(
        f.project.transpose_rows(f.sheet, &[1]).unwrap_err(),
        CoreError::TransposeNoXPrime { .. }
    ));
}

#[test]
fn partial_x_prime_is_still_refused_when_creating() {
    let mut f = bare_fixture();
    set_x_prime(&mut f.project, f.cols[1], Some(3.0));
    let error = f.project.transpose_rows(f.sheet, &[0]).unwrap_err();
    assert!(matches!(error, CoreError::TransposeNoXPrime { ref letter, .. } if letter == "A"));
}

#[test]
fn real_x_prime_removed_everywhere_is_not_followed_but_recalculate_switches_to_numbers() {
    let mut f = fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    for c in f.cols.clone() {
        set_x_prime(&mut f.project, c, None);
    }
    let link = f.project.tree().transpose_link(sheet).unwrap().clone();
    assert!(link.lost_x_prime(f.project.tree()));
    assert!(
        !f.project.follow_transpose(sheet).unwrap(),
        "checked, but refuses"
    );
    let cols = children(&f.project, sheet);
    assert_eq!(values(&f.project, cols[0]), vec![0.0, 10.0, 20.0]);
    assert_eq!(state(&f.project, sheet), (true, false));
    f.project.recalculate_transpose(sheet).unwrap();
    assert_eq!(values(&f.project, cols[0]), vec![1.0, 2.0, 3.0]);
    assert_eq!(long_name(&f.project, cols[0]), "Column number");
    assert_eq!(state(&f.project, sheet), (false, false));
    let link = f.project.tree().transpose_link(sheet).unwrap();
    assert!(!link.lost_x_prime(f.project.tree()));
}

#[test]
fn a_renamed_long_name_of_the_x_column_survives_a_mode_switch() {
    let mut f = bare_fixture();
    let sheet = f.project.transpose_rows(f.sheet, &[0]).unwrap();
    let x = children(&f.project, sheet)[0];
    let mut meta = f
        .project
        .tree()
        .node(x)
        .unwrap()
        .as_column()
        .unwrap()
        .meta()
        .clone();
    meta.long_name = "Wavelength".into();
    f.project.set_column_meta(x, meta).unwrap();
    for (i, c) in f.cols.clone().into_iter().enumerate() {
        set_x_prime(&mut f.project, c, Some(i as f64));
    }
    f.project.recalculate_transpose(sheet).unwrap();
    assert_eq!(long_name(&f.project, x), "Wavelength");
}

/// Two X grids `X1, S0, X2, S1`: 450 is on row 1 of X1 and on row 2 of X2.
struct Grids {
    project: Project,
    sheet: NodeId,
    x1: NodeId,
    x2: NodeId,
}

fn grids() -> Grids {
    let mut project = Project::new("P").unwrap();
    let book = project.add_workbook(project.root(), Some("Book")).unwrap();
    let sheet = project.tree().children(book).unwrap()[0];
    let mut add = |name: &str, role, x_prime, unit: &str, data: &[f64]| {
        let mut column = Column::from_f64(data);
        column.set_meta(ColumnMeta {
            role,
            x_prime,
            unit: unit.into(),
            ..ColumnMeta::default()
        });
        project.add_column(sheet, None, Some(name), column).unwrap()
    };
    let x1 = add("X1", ColumnRole::X, None, "nm", &[400.0, 450.0, 500.0]);
    add("S0", ColumnRole::Y, Some(0.0), "", &[1.0, 2.0, 3.0]);
    let x2 = add("X2", ColumnRole::X, None, "nm", &[350.0, 400.0, 450.0]);
    add("S1", ColumnRole::Y, Some(10.0), "", &[4.0, 5.0, 6.0]);
    Grids {
        project,
        sheet,
        x1,
        x2,
    }
}

fn set_cell(p: &mut Project, column: NodeId, row: usize, value: f64) {
    p.set_values(column, row, ValueBlock::Float(vec![value]))
        .unwrap();
}

/// (#784, invariant 11) The X columns are read, so an edit of one of them
/// alone makes the sheet stale. Witness: `state` without the X inputs.
#[test]
fn an_edit_of_an_x_column_alone_makes_the_sheet_stale() {
    for which in [0, 1] {
        let mut g = grids();
        let t = g.project.transpose_rows_by_number(g.sheet, &[1]).unwrap();
        assert_eq!(state(&g.project, t), (false, false));
        let x = if which == 0 { g.x1 } else { g.x2 };
        set_cell(&mut g.project, x, 0, 401.0);
        assert_eq!(state(&g.project, t), (true, false));
        g.project.recalculate_transpose(t).unwrap();
        assert_eq!(state(&g.project, t), (false, false));
    }
}

/// (#784) The followed sheet depends on the X columns it reads, so a loop that
/// goes through the X of a second sheet is seen. Witness: the X columns left
/// out of the dependencies.
#[test]
fn a_loop_through_the_x_column_of_another_sheet_is_refused() {
    let mut g = grids();
    let t = g.project.transpose_rows_by_number(g.sheet, &[1]).unwrap();
    let book = g.project.tree().parent(g.sheet).unwrap().unwrap();
    let other = g.project.add_worksheet(book, Some("Other")).unwrap();
    let mut x = Column::from_f64(&[1.0, 2.0]);
    x.set_meta(ColumnMeta {
        role: ColumnRole::X,
        ..ColumnMeta::default()
    });
    let x = g.project.add_column(other, None, Some("X"), x).unwrap();
    y_column(&mut g.project, other, "Y");
    let text = format!("max('{}'!B)", name(&g.project, t));
    store_kept(&mut g.project, x, &text, ColumnRole::X, None);
    let t2 = g.project.transpose_rows(other, &[0]).unwrap();
    let back = y_column(&mut g.project, g.sheet, "Back");
    let text = format!("max('{}'!B)", name(&g.project, t2));
    formula(&mut g.project, back, &text);
    assert!(g
        .project
        .tree()
        .columns_reading_followed_sheet()
        .contains_key(&back));
}

/// A sheet `X (unit), S0, S1` with x' on the two Y columns.
fn with_x(unit: &str, x: &[f64]) -> (Project, NodeId, NodeId) {
    let mut project = Project::new("P").unwrap();
    let book = project.add_workbook(project.root(), Some("Book")).unwrap();
    let sheet = project.tree().children(book).unwrap()[0];
    let mut column = Column::from_f64(x);
    column.set_meta(ColumnMeta {
        role: ColumnRole::X,
        unit: unit.into(),
        ..ColumnMeta::default()
    });
    let x_id = project
        .add_column(sheet, None, Some("Wavelength"), column)
        .unwrap();
    for i in 0..2 {
        let data: Vec<f64> = (0..x.len()).map(|r| (10 * i + r) as f64).collect();
        let mut column = Column::from_f64(&data);
        column.set_meta(ColumnMeta {
            x_prime: Some(10.0 * i as f64),
            ..ColumnMeta::default()
        });
        project
            .add_column(sheet, None, Some(&format!("S{i}")), column)
            .unwrap();
    }
    (project, sheet, x_id)
}

fn x_prime(p: &Project, column: NodeId) -> Option<f64> {
    p.tree()
        .node(column)
        .unwrap()
        .as_column()
        .unwrap()
        .meta()
        .x_prime
}

/// (#784) The column of a row keeps the X value: name, long name and x'.
/// Witness: the x' not written.
#[test]
fn the_row_column_keeps_the_x_value_in_its_name_and_x_prime() {
    let (mut project, sheet, _) = with_x("nm", &[400.0, 450.5, 450.5]);
    let t = project.transpose_rows_by_number(sheet, &[1, 2]).unwrap();
    let cols = children(&project, t);
    assert_eq!(name(&project, cols[1]), "450.5 nm");
    assert_eq!(long_name(&project, cols[1]), "450.5 nm of Sheet1");
    assert_eq!(x_prime(&project, cols[1]), Some(450.5));
    // The same value a second time.
    assert_eq!(name(&project, cols[2]), "450.5 nm (2)");
    assert_eq!(long_name(&project, cols[2]), "450.5 nm (2) of Sheet1");
    assert_eq!(values(&project, cols[0]), vec![0.0, 10.0]);
}

/// (#784) No unit: the number alone. A unit a name cannot hold stays in the
/// long name only.
#[test]
fn the_name_of_a_value_column_without_a_usable_unit_is_the_number() {
    for (unit, long) in [("", "450 of Sheet1"), ("1/cm", "450 1/cm of Sheet1")] {
        let (mut project, sheet, _) = with_x(unit, &[450.0]);
        let t = project.transpose_rows(sheet, &[0]).unwrap();
        let column = children(&project, t)[1];
        assert_eq!(name(&project, column), "450", "{unit}");
        assert_eq!(long_name(&project, column), long);
    }
}

/// (#784) No usable X on the row: the column is named after the row number.
#[test]
fn a_row_without_a_usable_x_keeps_its_row_number() {
    let (mut nan, sheet, _) = with_x("nm", &[400.0, f64::NAN]);
    let t = nan.transpose_rows(sheet, &[1]).unwrap();
    let column = children(&nan, t)[1];
    assert_eq!(name(&nan, column), "Row 2");
    assert_eq!(x_prime(&nan, column), None);

    let (mut text, sheet, x) = with_x("nm", &[400.0, 450.0]);
    text.restore_column(
        x,
        ColumnType::Mixed,
        stokesforge_core::ColumnValues::Mixed(std::sync::Arc::new(vec![
            MixedCell::Number(400.0),
            MixedCell::Text("dark".into()),
        ])),
    )
    .unwrap();
    let t = text.transpose_rows(sheet, &[1]).unwrap();
    assert_eq!(name(&text, children(&text, t)[1]), "Row 2");

    let mut bare = fixture();
    let t = bare.project.transpose_rows(bare.sheet, &[1]).unwrap();
    assert_eq!(name(&bare.project, children(&bare.project, t)[1]), "Row 2");
}

/// (#784) A column the user renamed is never renamed back.
#[test]
fn a_renamed_value_column_keeps_its_name() {
    let (mut project, sheet, _) = with_x("nm", &[400.0, 450.0]);
    let t = project.transpose_rows(sheet, &[1]).unwrap();
    let column = children(&project, t)[1];
    project.rename(column, "Peak").unwrap();
    project.recalculate_transpose(t).unwrap();
    assert_eq!(name(&project, column), "Peak");
}

/// Writes `values` in `column` from the first row.
fn rewrite(p: &mut Project, column: NodeId, values: &[f64]) {
    p.set_values(column, 0, ValueBlock::Float(values.to_vec()))
        .unwrap();
}

/// A row inserted at the top of the whole sheet of [`with_x`].
fn insert_on_top(p: &mut Project, sheet: NodeId) {
    for (column, data) in [
        &[350.0, 400.0, 450.0][..],
        &[99.0, 0.0, 1.0],
        &[99.0, 10.0, 11.0],
    ]
    .iter()
    .enumerate()
    {
        let id = children(p, sheet)[column];
        rewrite(p, id, data);
    }
}

fn follow_of(p: &Project, sheet: NodeId) -> FollowMode {
    p.tree().transpose_link(sheet).unwrap().follow
}

/// (#784) A new sheet with an X follows the value: a row inserted above changes
/// nothing of what is read, and asking for it again reuses the column.
/// Witness: the rows read by number.
#[test]
fn a_followed_value_is_found_again_after_a_row_is_inserted_above() {
    let (mut project, sheet, _) = with_x("nm", &[400.0, 450.0]);
    let t = project.transpose_rows(sheet, &[1]).unwrap();
    assert_eq!(follow_of(&project, t), FollowMode::XValue);
    let column = children(&project, t)[1];
    insert_on_top(&mut project, sheet);
    project.follow_transpose(t).unwrap();
    assert_eq!(values(&project, column), vec![1.0, 11.0]);
    assert_eq!(state(&project, t), (false, false));
    project.transpose_rows(sheet, &[2]).unwrap();
    assert_eq!(children(&project, t).len(), 2);
    let link = project.tree().transpose_link(t).unwrap();
    assert_eq!(link.row_columns(project.tree(), &[2]), vec![Some(column)]);
}

/// (#784) The row number mode reads the same row whatever its X, and can be
/// left again. Witness: the mode ignored.
#[test]
fn the_row_number_mode_reads_the_row_and_switches_back_to_the_value() {
    let (mut project, sheet, _) = with_x("nm", &[400.0, 450.0]);
    let t = project.transpose_rows_by_number(sheet, &[1]).unwrap();
    assert_eq!(follow_of(&project, t), FollowMode::RowNumber);
    let column = children(&project, t)[1];
    insert_on_top(&mut project, sheet);
    project.follow_transpose(t).unwrap();
    assert_eq!(values(&project, column), vec![0.0, 10.0]);
    // Back to the value: that of the row it reads now.
    project.set_transpose_follow(t, FollowMode::XValue).unwrap();
    let x = children(&project, sheet)[0];
    rewrite(&mut project, x, &[400.0, 350.0, 450.0]);
    let ys = children(&project, sheet);
    rewrite(&mut project, ys[1], &[0.0, 99.0, 1.0]);
    rewrite(&mut project, ys[2], &[10.0, 99.0, 11.0]);
    project.follow_transpose(t).unwrap();
    assert_eq!(values(&project, column), vec![0.0, 10.0]);
}

/// (#784) A value present twice refuses the transposition and the switch to
/// the value, never the row number mode. Witness: the first occurrence taken.
#[test]
fn a_value_present_twice_is_refused_by_value_only() {
    let (mut project, sheet, _) = with_x("nm", &[450.0, 460.0, 450.0]);
    let expected = CoreError::TransposeValueDuplicated {
        value: "450 nm".into(),
        letter: "A".into(),
        name: "Wavelength".into(),
    };
    assert_eq!(
        transpose_value_refusal(project.tree(), sheet, &[2]),
        Some(expected.clone())
    );
    let before = project.tree().clone();
    assert_eq!(project.transpose_rows(sheet, &[2]), Err(expected.clone()));
    assert_eq!(project.tree(), &before, "atomic");
    let t = project.transpose_rows_by_number(sheet, &[2]).unwrap();
    assert_eq!(
        project.set_transpose_follow(t, FollowMode::XValue),
        Err(expected)
    );
    assert_eq!(follow_of(&project, t), FollowMode::RowNumber);
    assert_eq!(transpose_value_refusal(project.tree(), sheet, &[0]), None);
}

/// A sheet `X1, S0, X2, S1`: two grids.
fn two_grids(x1: &[f64], x2: &[f64]) -> (Project, NodeId) {
    let mut project = Project::new("P").unwrap();
    let book = project.add_workbook(project.root(), Some("Book")).unwrap();
    let sheet = project.tree().children(book).unwrap()[0];
    for (i, x) in [x1, x2].iter().enumerate() {
        let mut column = Column::from_f64(x);
        column.set_meta(ColumnMeta {
            role: ColumnRole::X,
            ..ColumnMeta::default()
        });
        project
            .add_column(sheet, None, Some(&format!("X{i}")), column)
            .unwrap();
        let data: Vec<f64> = (0..x.len()).map(|r| (10 * i + r) as f64).collect();
        project
            .add_column(sheet, None, Some(&format!("S{i}")), Column::from_f64(&data))
            .unwrap();
    }
    (project, sheet)
}

/// (#784) Grids that disagree on the clicked row refuse the transposition; in
/// row number mode the column is "Row N". Witness: the leftmost X taken.
#[test]
fn grids_that_disagree_are_refused_by_value() {
    let (mut project, sheet) = two_grids(&[400.0, 450.0], &[450.0, 500.0]);
    let expected = CoreError::TransposeXDisagrees(Box::new(XDisagreement {
        row: 2,
        letter: "A".into(),
        name: "X0".into(),
        value: "450".into(),
        other_letter: "C".into(),
        other_name: "X1".into(),
        other_value: "500".into(),
    }));
    assert_eq!(project.transpose_rows(sheet, &[1]), Err(expected));
    let t = project.transpose_rows_by_number(sheet, &[1]).unwrap();
    assert_eq!(name(&project, children(&project, t)[1]), "Row 2");
}

/// (#784) One grid moves alone after the transposition: the value is no longer
/// on one row, and the sheet keeps its numbers. Witness: each Y read on the
/// row of the first X.
#[test]
fn a_grid_that_moves_alone_keeps_the_numbers() {
    let (mut project, sheet) = two_grids(&[400.0, 450.0], &[400.0, 450.0]);
    let t = project.transpose_rows(sheet, &[1]).unwrap();
    let column = children(&project, t)[1];
    let x2 = children(&project, sheet)[2];
    rewrite(&mut project, x2, &[450.0, 500.0]);
    assert!(matches!(
        project.follow_transpose(t),
        Err(CoreError::TransposeXDisagrees { .. })
    ));
    assert_eq!(values(&project, column), vec![1.0, 11.0]);
    assert_eq!(state(&project, t), (true, false));
}

/// (#784) A value that is gone, or became ambiguous: the whole sheet keeps its
/// numbers and the refusal names the value and the X column. Witness: a fall
/// back to the row number.
#[test]
fn a_value_that_is_gone_keeps_every_number_of_the_sheet() {
    let (mut project, sheet, x) = with_x("nm", &[400.0, 450.0]);
    let t = project.transpose_rows(sheet, &[0, 1]).unwrap();
    let cols = children(&project, t);
    let ys = children(&project, sheet);
    rewrite(&mut project, ys[1], &[100.0, 101.0]);
    rewrite(&mut project, x, &[400.0, 451.0]);
    let expected = CoreError::TransposeValueNotFound {
        value: "450 nm".into(),
        letter: "A".into(),
        name: "Wavelength".into(),
    };
    assert_eq!(project.follow_transpose(t), Err(expected.clone()));
    assert_eq!(project.recalculate_transpose(t), Err(expected.clone()));
    let link = project.tree().transpose_link(t).unwrap();
    assert_eq!(link.missing_value(project.tree()), Some(expected));
    assert_eq!(
        values(&project, cols[1]),
        vec![0.0, 10.0],
        "the found one too"
    );
    assert_eq!(state(&project, t), (true, false));
    // Another row may still be asked for; the others stay.
    project.transpose_rows(sheet, &[1]).unwrap();
    assert_eq!(values(&project, cols[1]), vec![0.0, 10.0]);
    assert_eq!(name(&project, children(&project, t)[3]), "451 nm");

    rewrite(&mut project, x, &[450.0, 450.0]);
    let link = project.tree().transpose_link(t).unwrap();
    assert!(matches!(
        link.missing_value(project.tree()),
        Some(CoreError::TransposeValueNotFound { .. })
            | Some(CoreError::TransposeValueDuplicated { .. })
    ));
}

/// (#784) A source without an X keeps following the row number, and its link
/// remembers no X column. Witness: the value mode by default.
#[test]
fn a_source_without_x_follows_the_row_number() {
    let mut f = fixture();
    let t = f.project.transpose_rows(f.sheet, &[1]).unwrap();
    let link = f.project.tree().transpose_link(t).unwrap();
    assert_eq!(link.follow, FollowMode::RowNumber);
    assert_eq!(link.x_inputs, None);
}

/// (#784) By row number, a column whose row now holds another X takes its name
/// and x': "450 nm" never shows what was measured elsewhere. A neighbour that
/// frees a value does not make it "(2)". Witness: the labels written once.
#[test]
fn a_followed_row_number_relabels_its_value_column() {
    let (mut project, sheet, x) = with_x("nm", &[400.0, 450.0, 500.0]);
    let t = project.transpose_rows_by_number(sheet, &[0, 1]).unwrap();
    let cols = children(&project, t);
    rewrite(&mut project, x, &[450.0, 500.0, 550.0]);
    project.follow_transpose(t).unwrap();
    assert_eq!(name(&project, cols[1]), "450 nm");
    assert_eq!(long_name(&project, cols[1]), "450 nm of Sheet1");
    assert_eq!(x_prime(&project, cols[1]), Some(450.0));
    assert_eq!(name(&project, cols[2]), "500 nm");
    // Without a value any more: the row number.
    rewrite(&mut project, x, &[f64::NAN, 500.0, 550.0]);
    project.recalculate_transpose(t).unwrap();
    assert_eq!(name(&project, cols[1]), "Row 1");
    assert_eq!(long_name(&project, cols[1]), "Row 1 of Sheet1");
    assert_eq!(x_prime(&project, cols[1]), None);
}

/// (#784) Renamed, or with an x' typed by hand: left alone by the relabelling.
/// Witness: every value column relabelled.
#[test]
fn a_column_the_user_changed_is_not_relabelled() {
    let (mut project, sheet, x) = with_x("nm", &[400.0, 450.0]);
    let t = project.transpose_rows_by_number(sheet, &[0, 1]).unwrap();
    let cols = children(&project, t);
    project.rename(cols[1], "Peak").unwrap();
    let mut meta = project
        .tree()
        .node(cols[2])
        .unwrap()
        .as_column()
        .unwrap()
        .meta()
        .clone();
    meta.x_prime = Some(7.0);
    project.set_column_meta(cols[2], meta).unwrap();
    rewrite(&mut project, x, &[410.0, 460.0]);
    project.follow_transpose(t).unwrap();
    assert_eq!(name(&project, cols[1]), "Peak");
    assert_eq!(x_prime(&project, cols[1]), Some(400.0));
    assert_eq!(name(&project, cols[2]), "450 nm");
    assert_eq!(x_prime(&project, cols[2]), Some(7.0));
}

/// (#784) Switching a stale sheet to the X value takes the value its data were
/// read at, not the one its row holds now. Witness: the value of the row.
#[test]
fn a_stale_sheet_switches_to_the_value_of_the_data_it_holds() {
    let (mut project, sheet, _) = with_x("nm", &[400.0, 450.0]);
    let t = project.transpose_rows_by_number(sheet, &[1]).unwrap();
    project.set_transpose_auto(t, false).unwrap();
    let column = children(&project, t)[1];
    insert_on_top(&mut project, sheet);
    project.set_transpose_follow(t, FollowMode::XValue).unwrap();
    project.recalculate_transpose(t).unwrap();
    assert_eq!(name(&project, column), "450 nm");
    assert_eq!(values(&project, column), vec![1.0, 11.0]);
}

/// (#784) Up to date, a renamed column takes the value of the row its data
/// follow, not the one left in its x' and long name. Witness: the held x'.
#[test]
fn an_up_to_date_sheet_switches_to_the_value_of_the_row_it_reads() {
    let (mut project, sheet, x) = with_x("nm", &[400.0, 450.0]);
    let t = project.transpose_rows_by_number(sheet, &[1]).unwrap();
    project.set_transpose_follow(t, FollowMode::XValue).unwrap();
    project
        .set_transpose_follow(t, FollowMode::RowNumber)
        .unwrap();
    let column = children(&project, t)[1];
    project.rename(column, "Peak").unwrap();
    rewrite(&mut project, x, &[400.0, 460.0]);
    project.follow_transpose(t).unwrap();
    assert_eq!(x_prime(&project, column), Some(450.0));
    project.set_transpose_follow(t, FollowMode::XValue).unwrap();
    insert_on_top(&mut project, sheet);
    rewrite(&mut project, x, &[450.0, 400.0, 460.0]);
    project.follow_transpose(t).unwrap();
    assert_eq!(values(&project, column), vec![1.0, 11.0]);
}

/// (#784) A column named after its row number takes the value's name and x'
/// when the sheet switches to the X value; a renamed one keeps its name.
/// Witness: "Row 2" left without x'.
#[test]
fn switching_to_the_value_names_the_row_number_columns() {
    let (mut project, sheet, x) = with_x("nm", &[f64::NAN, f64::NAN]);
    let t = project.transpose_rows_by_number(sheet, &[0, 1]).unwrap();
    let cols = children(&project, t);
    project.rename(cols[1], "Peak").unwrap();
    rewrite(&mut project, x, &[400.0, 450.0]);
    project.follow_transpose(t).unwrap();
    assert_eq!(name(&project, cols[2]), "Row 2");
    project.set_transpose_follow(t, FollowMode::XValue).unwrap();
    assert_eq!(name(&project, cols[1]), "Peak");
    assert_eq!(name(&project, cols[2]), "450 nm");
    assert_eq!(long_name(&project, cols[2]), "450 nm of Sheet1");
    assert_eq!(x_prime(&project, cols[2]), Some(450.0));
}

/// (#784) Without any X value to follow, the choice is refused and nothing
/// changes. Witness: the mode accepted.
#[test]
fn a_sheet_without_any_x_value_cannot_follow_one() {
    let mut f = fixture();
    let t = f.project.transpose_rows(f.sheet, &[1]).unwrap();
    let before = f.project.tree().clone();
    let expected = CoreError::TransposeNoXValue {
        source_sheet: "Sheet1".into(),
    };
    let link = f.project.tree().transpose_link(t).unwrap();
    assert_eq!(
        link.value_follow_refusal(f.project.tree()),
        Some(expected.clone())
    );
    assert_eq!(
        f.project.set_transpose_follow(t, FollowMode::XValue),
        Err(expected)
    );
    assert_eq!(f.project.tree(), &before);
}
