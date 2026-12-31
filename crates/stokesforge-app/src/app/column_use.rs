//! The window opened **after** a deletion: columns (or a sheet, a workbook)
//! that a formula column or an analysis calculation reads (#306), or cells that
//! move the data a followed transposed sheet reads (#773).
//!
//! Read-only (`[Undo] [Close]`, S-F2): `Close` does nothing, `Undo` undoes the
//! gesture. The gesture is never blocked beforehand. The texts come from the
//! state (`AppState::column_use_lines`, computed before the deletion).

use eframe::egui;

use super::dialogs::{
    modal_dialog_with, modal_read_only_with, DialogFooter, DialogNature, DialogOutcome, PlainSize,
    SizeClass,
};
use stokesforge_app_state::state::{Action, AppState, FullColumnsCopy};
use stokesforge_app_state::tr;

/// Paints the window while it is open, and pushes the answer.
pub(super) fn column_use_window(ctx: &egui::Context, state: &AppState, actions: &mut Vec<Action>) {
    let (Some(title), Some(message), Some(lines)) = (
        state.column_use_title(),
        state.column_use_message(),
        state.column_use_lines(),
    ) else {
        return;
    };
    let mut undo = false;
    let outcome = modal_read_only_with(
        ctx,
        egui::Id::new("stokesforge_column_use"),
        &title,
        PlainSize::Class(SizeClass::Small),
        |ui| {
            if ui
                .button(tr!("dialog-undo"))
                .on_hover_text(tr!("dialog-undo", "hint"))
                .clicked()
            {
                undo = true;
            }
        },
        |ui| {
            let mut message = egui::RichText::new(&message);
            if state.column_use_is_alert() {
                message = message.color(ui.visuals().error_fg_color);
            }
            ui.label(message);
            for line in &lines {
                ui.label(format!("• {line}"));
            }
            if let Some(note) = state.column_use_note() {
                ui.label(note);
            }
        },
    );
    if undo {
        actions.push(Action::UndoColumnUse);
    } else if outcome != DialogOutcome::Open {
        actions.push(Action::CloseColumnUse);
    }
}

/// Paints the Ctrl+Shift+C question while it is pending (formula columns),
/// and pushes the answer: `[Values] [Cancel] [Formulas]`, Formulas by default
/// (the behavior before the question existed).
pub(super) fn full_copy_window(ctx: &egui::Context, state: &AppState, actions: &mut Vec<Action>) {
    if state.pending_full_copy().is_none() {
        return;
    }
    let formulas = tr!("full-copy-formulas");
    let formulas_hint = tr!("full-copy-formulas", "hint");
    let mut values = false;
    let outcome = modal_dialog_with(
        ctx,
        egui::Id::new("stokesforge_full_copy"),
        &tr!("full-copy-title"),
        DialogNature::Choice(PlainSize::Default),
        DialogFooter::always(&formulas, &formulas_hint),
        |ui| {
            if ui
                .button(tr!("full-copy-values"))
                .on_hover_text(tr!("full-copy-values", "hint"))
                .clicked()
            {
                values = true;
            }
        },
        |ui| {
            ui.label(tr!("full-copy-message"));
        },
    );
    let choice = if values {
        Some(FullColumnsCopy::Values)
    } else {
        match outcome {
            DialogOutcome::Accept => Some(FullColumnsCopy::Formulas),
            DialogOutcome::Cancel => Some(FullColumnsCopy::Cancel),
            DialogOutcome::Open => None,
        }
    };
    if let Some(choice) = choice {
        actions.push(Action::ConfirmFullColumnsCopy(choice));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;
    use stokesforge_core::{
        Column, ColumnFormula, ColumnMeta, ColumnRole, FormulaPart, NodeId, Project,
    };
    use stokesforge_session::Session;

    struct Bench {
        _session: Session,
        state: AppState,
    }

    /// The window as it stands after `delete` on a sheet of an X column, a Y
    /// column, a formula reading the X column, and the transposed sheet of its
    /// second row.
    fn bench(
        delete: impl FnOnce(&mut AppState, NodeId, &[NodeId]),
    ) -> egui_kittest::Harness<'static, Bench> {
        let mut project = Project::new("P").unwrap();
        let book = project.add_workbook(project.root(), Some("Book")).unwrap();
        let sheet = project.tree().children(book).unwrap()[0];
        let cols: Vec<NodeId> = [ColumnRole::X, ColumnRole::Y, ColumnRole::Y]
            .into_iter()
            .map(|role| {
                let mut column = Column::from_f64(&[1.0, 2.0, 3.0]);
                column.set_meta(ColumnMeta {
                    role,
                    ..Default::default()
                });
                project.add_column(sheet, None, None, column).unwrap()
            })
            .collect();
        let formula = ColumnFormula::from_parts(vec![FormulaPart::Column(cols[0])]);
        project
            .set_column_meta(
                cols[2],
                ColumnMeta {
                    formula: Some(formula),
                    ..Default::default()
                },
            )
            .unwrap();
        project.transpose_rows_by_number(sheet, &[1]).unwrap();
        let session = Session::spawn(project, None).unwrap();
        let mut state = AppState::new_with_preferences(
            session.handle(),
            String::new(),
            stokesforge_app_state::preferences::Preferences::load_from(None),
        )
        .unwrap();
        delete(&mut state, sheet, &cols);
        assert!(state.column_use_lines().is_some(), "window open");
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(800.0, 600.0))
            .build_ui_state(
                |ui, bench: &mut Bench| {
                    let mut actions = Vec::new();
                    column_use_window(ui.ctx(), &bench.state, &mut actions);
                    for action in actions {
                        bench.state.dispatch(action);
                    }
                },
                Bench {
                    _session: session,
                    state,
                },
            );
        harness
            .ctx
            .set_fonts(stokesforge_render_egui::font_definitions());
        stokesforge_widgets::theme::install(&harness.ctx);
        harness.run();
        harness
    }

    /// Whether the text `wanted` was painted in the error colour.
    fn is_painted_red(harness: &egui_kittest::Harness<'static, Bench>, wanted: &str) -> bool {
        let red = harness.ctx.global_style().visuals.error_fg_color;
        harness.output().shapes.iter().any(|clipped| {
            matches!(&clipped.shape, egui::Shape::Text(text)
                if text.galley.text() == wanted
                    && text.galley.job.sections.iter().any(|s| s.format.color == red))
        })
    }

    #[test]
    fn the_row_shift_message_is_red() {
        let harness = bench(|state, sheet, _| {
            state.select_row(sheet, 0);
            state.dispatch(Action::DeleteSelectedCells { sheet });
        });
        let message = harness.state().state.column_use_message().unwrap();
        harness.get_by_label(&message);
        assert!(is_painted_red(&harness, &message));
    }

    #[test]
    fn the_column_use_message_is_not_red() {
        let harness = bench(|state, sheet, cols| {
            state.select_column(sheet, cols[0]);
            state.dispatch(Action::DeleteSelectedCells { sheet });
        });
        let message = harness.state().state.column_use_message().unwrap();
        harness.get_by_label(&message);
        assert!(!is_painted_red(&harness, &message));
    }
}
