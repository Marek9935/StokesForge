//! The **Export Graph** window (#576): the format and the box `Include data`,
//! then the system file picker, which cannot hold a box of the application.
//!
//! Type: **creation on a draft** (`DialogNature::Draft`, Small): `[Cancel]
//! [Export…]`. The state is `AppState::export_graph_window`.

use eframe::egui;
use stokesforge_app_state::export_window::ExportKind;
use stokesforge_app_state::file_picker::PickRequest;
use stokesforge_app_state::state::{export_file_name, Action, AppState};
use stokesforge_app_state::tr;

use super::dialogs::{
    modal_dialog_with, DialogFooter, DialogNature, DialogOutcome, InteractiveSize, SizeClass,
};
use stokesforge_widgets::form::form;

/// Paints the window while it is open.
pub(super) fn export_graph_window(
    ctx: &egui::Context,
    state: &mut AppState,
    actions: &mut Vec<Action>,
) {
    let Some(opened) = state.export_graph_window().cloned() else {
        return;
    };
    let mut window = opened.clone();
    let verb = tr!("export-choose-file");
    let hint = tr!("export-choose-file", "hint");
    let outcome = modal_dialog_with(
        ctx,
        egui::Id::new("stokesforge_export_graph"),
        &tr!("export-dialog-title"),
        DialogNature::Draft(InteractiveSize::Class(SizeClass::Small)),
        DialogFooter::always(&verb, &hint),
        |_| {},
        |ui| {
            form(ui, "export_graph", |form| {
                form.row(tr!("export-format"), |ui| {
                    for kind in ExportKind::ALL {
                        ui.radio_value(&mut window.kind, kind, kind.name());
                    }
                });
                form.row(String::new(), |ui| {
                    // A format that cannot carry data shows the box unticked
                    // and greyed, without forgetting the choice.
                    let carries = window.kind.carries_data();
                    let mut shown = carries && window.include_data;
                    let response = ui
                        .add_enabled(
                            carries,
                            egui::Checkbox::new(&mut shown, tr!("export-include-data")),
                        )
                        .on_disabled_hover_text(tr!("disabled-export-include-data"));
                    if response.changed() {
                        window.include_data = shown;
                    }
                    response.on_hover_text(tr!("export-include-data", "hint"));
                });
            });
        },
    );
    if window != opened {
        if let Some(stored) = state.export_graph_window_mut() {
            *stored = window.clone();
        }
    }
    match outcome {
        DialogOutcome::Open => {}
        DialogOutcome::Accept => {
            // The suggested name carries the extension of the chosen format.
            let suggested = export_file_name(state.tree(), window.graph);
            let stem = suggested.strip_suffix(".svg").unwrap_or(&suggested);
            let file_name = format!("{stem}.{}", window.kind.extension());
            actions.push(Action::CloseExportGraph);
            actions.push(Action::PickFile(PickRequest::ExportGraph {
                data: window.data(),
                kind: window.kind,
                spec: window.spec,
                file_name,
            }));
        }
        DialogOutcome::Cancel => actions.push(Action::CloseExportGraph),
    }
}

#[cfg(test)]
mod tests {
    use super::super::graph_window::tests::plotted_graph;
    use super::*;
    use stokesforge_ui_testkit::{click, context, image, text_exact, texts};

    fn draw(ctx: &egui::Context, state: &mut AppState, actions: &mut Vec<Action>) -> egui::Pos2 {
        let mut shapes = Vec::new();
        for _ in 0..3 {
            shapes = image(ctx, Vec::new(), |ui| {
                export_graph_window(ui.ctx(), state, actions);
            });
        }
        text_exact(&texts(&shapes), &tr!("export-include-data")).center
    }

    /// #576, #688: the box ticks for SVG and the picker is asked for the data;
    /// for PNG and PDF it is greyed, a click does nothing and no data are
    /// asked for.
    /// Witness: `ui.add_enabled(true, …)`.
    #[test]
    fn include_data_is_greyed_for_pdf_and_png() {
        let (session, graph) = plotted_graph();
        let mut state = AppState::new(session.handle(), String::new()).unwrap();
        let spec = stokesforge_core::compose::current_plot_spec(state.tree(), graph).unwrap();
        state.dispatch(Action::AskExportGraph {
            graph,
            spec: Box::new(spec),
        });
        let ctx = context();
        let mut actions = Vec::new();
        for (kind, ticked) in [
            (ExportKind::Pdf, false),
            (ExportKind::Png, false),
            (ExportKind::Svg, true),
        ] {
            state.export_graph_window_mut().unwrap().kind = kind;
            let at = draw(&ctx, &mut state, &mut actions);
            click(&ctx, at, egui::PointerButton::Primary, |ui| {
                export_graph_window(ui.ctx(), &mut state, &mut actions);
            });
            let window = state.export_graph_window().unwrap();
            assert_eq!(window.include_data, ticked, "{kind:?}");
        }
        let at = {
            let shapes = image(&ctx, Vec::new(), |ui| {
                export_graph_window(ui.ctx(), &mut state, &mut actions);
            });
            text_exact(&texts(&shapes), &tr!("export-choose-file")).center
        };
        actions.clear();
        click(&ctx, at, egui::PointerButton::Primary, |ui| {
            export_graph_window(ui.ctx(), &mut state, &mut actions);
        });
        assert!(
            actions.iter().any(|action| matches!(
                action,
                Action::PickFile(PickRequest::ExportGraph {
                    data: Some(carried),
                    kind: ExportKind::Svg,
                    file_name,
                    ..
                }) if *carried == graph && file_name.ends_with(".svg")
            )),
            "{actions:?}"
        );
    }
}
