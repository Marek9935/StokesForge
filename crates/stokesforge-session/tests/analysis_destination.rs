//! A calculation whose output columns live in another workbook (#631): the
//! automatic recalculation follows the source, and the copies of the inputs,
//! which are formula columns, follow it too.

use std::collections::BTreeMap;

use stokesforge_analysis::fit::FitSpec;
use stokesforge_analysis::model::Model;
use stokesforge_analysis::ops::Operation;
use stokesforge_commands::Command;
use stokesforge_core::{
    compute, CalculationDraft, Column, ColumnFormula, ColumnMeta, ColumnType, FormulaPart, NodeId,
    OutputDraft, Project, RemoteRef, SeriesRef, ValueBlock,
};
use stokesforge_session::{FormulaRecalc, Session, SessionHandle};

fn values(handle: &SessionHandle, column: NodeId) -> Vec<f64> {
    handle
        .snapshot()
        .unwrap()
        .tree
        .node(column)
        .unwrap()
        .as_column()
        .unwrap()
        .numeric_view()
        .unwrap()
        .to_vec()
}

/// A formula column of `sheet` that reads `source` (what the analysis window
/// writes for an input copy).
fn add_copy(handle: &SessionHandle, sheet: NodeId, source: NodeId, source_sheet: NodeId) -> NodeId {
    handle
        .execute(Command::AddColumn {
            sheet,
            index: None,
            name: None,
            column: Column::new(ColumnType::Numeric),
        })
        .unwrap();
    let column = *handle
        .snapshot()
        .unwrap()
        .tree
        .children(sheet)
        .unwrap()
        .last()
        .unwrap();
    let formula = ColumnFormula::from_parts_with_remote(
        vec![FormulaPart::Column(source)],
        BTreeMap::from([(
            0,
            RemoteRef {
                sheet: source_sheet,
                prefixed: true,
            },
        )]),
    );
    handle
        .execute(Command::SetColumnMeta {
            column,
            meta: ColumnMeta {
                formula: Some(formula),
                ..ColumnMeta::default()
            },
        })
        .unwrap();
    column
}

/// Witness: the copy holds frozen numbers (it would not follow the edit); a
/// recalculation that only looks at the source sheet leaves the output stale.
#[test]
fn the_output_and_the_copies_in_the_new_workbook_follow_the_source() {
    let mut project = Project::new("Demo").unwrap();
    let root = project.root();
    project.add_workbook(root, Some("Book1")).unwrap();
    project.add_workbook(root, Some("Out")).unwrap();
    let sheet = project.resolve_path("[Book1]Sheet1").unwrap();
    let out_sheet = project.resolve_path("[Out]Sheet1").unwrap();
    let x = project
        .add_column(
            sheet,
            None,
            Some("X"),
            Column::from_f64(&[1.0, 2.0, 3.0, 4.0]),
        )
        .unwrap();
    let y = project
        .add_column(
            sheet,
            None,
            Some("Y"),
            Column::from_f64(&[10.0, 20.0, 30.0, 40.0]),
        )
        .unwrap();
    let session = Session::spawn_with_recalc(project, None, FormulaRecalc::Full).unwrap();
    let handle = session.handle();

    let copy_x = add_copy(&handle, out_sheet, x, sheet);
    let copy_y = add_copy(&handle, out_sheet, y, sheet);

    let op = Operation::Fit {
        spec: FitSpec {
            model: Model::Linear,
            params: vec![],
        },
        range: None,
        residuals: false,
    };
    let series = vec![SeriesRef {
        x: Some(x),
        y,
        sigma: None,
    }];
    let computed = compute(&handle.snapshot().unwrap().tree, &op, &series, None, &[]).unwrap();
    handle
        .execute(Command::AddCalculation {
            draft: CalculationDraft {
                destination: Some(out_sheet),
                operation: op,
                series,
                aux: None,
                references: Vec::new(),
                outputs: computed
                    .columns
                    .iter()
                    .map(|c| OutputDraft {
                        series: c.series,
                        key: c.key.clone(),
                        index: c.index,
                        meta: ColumnMeta::default(),
                        data: c.data.clone(),
                    })
                    .collect(),
                results: computed.results,
                auto_recalc: true,
                low_r2_dialog: true,
            },
        })
        .unwrap();
    let snapshot = handle.snapshot().unwrap();
    let calc = snapshot.tree.calculations().values().next().unwrap();
    let fit = calc.outputs.iter().find(|o| o.key == "fit").unwrap();
    let fit = fit.column.unwrap();
    assert_eq!(snapshot.tree.parent(fit).unwrap(), Some(out_sheet));
    assert_eq!(values(&handle, copy_y), vec![10.0, 20.0, 30.0, 40.0]);

    handle
        .execute(Command::SetCells {
            column: y,
            start: 0,
            values: ValueBlock::Float(vec![2.0, 4.0, 6.0, 8.0]),
            expected_version: None,
        })
        .unwrap();
    let fitted = values(&handle, fit);
    assert!((fitted[3] - 8.0).abs() < 1e-9, "{fitted:?}");
    assert_eq!(values(&handle, copy_y), vec![2.0, 4.0, 6.0, 8.0]);
    assert_eq!(values(&handle, copy_x), vec![1.0, 2.0, 3.0, 4.0]);
}
