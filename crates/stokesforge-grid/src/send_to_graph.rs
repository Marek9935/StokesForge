//! "Send to Graph" in the grid's menus (#165, #166): the entries that send the
//! selected columns or rows to an open graph, docked or detached. The shell
//! gathers the open graphs (`graph_targets.rs`: the published list, each graph's
//! title and active layer) and hands them in as [`GraphTarget`]s; the drawing
//! below takes that list and reads no egui memory (#700).
//!
//! Dragging columns (#160) does not cross from one system window to another
//! under Wayland (the source window keeps the pointer while the button is
//! held). Instead of a real system drag and drop, the right-click on a
//! selection of whole columns or rows (letters, row numbers, boxes) and the
//! Workbook menu offer, next to "Plot", **each open graph**: the same
//! [`Action::AddSeriesToGraph`] as the drop. With no open graph, the entry is
//! absent (grammar in `docs/menus.md`).

use stokesforge_app_state::state::{
    drop_payload_action, drop_rows_action, Action, ColumnDragPayload, RowDragPayload,
};
use stokesforge_app_state::tr;
use stokesforge_core::NodeId;
use stokesforge_widgets::menu_sections::{menu_button, MenuEntry};

use super::grid::GraphTarget;

/// The "Send to" entry (or submenu, with three graphs or more), absent
/// without a target.
pub fn send_to_graph_menu(
    ui: &mut egui::Ui,
    targets: &[GraphTarget],
    actions: &mut Vec<Action>,
    sheet: NodeId,
    columns: &[NodeId],
) {
    if columns.is_empty() {
        return;
    }
    if targets.is_empty() {
        return;
    }
    let payload = ColumnDragPayload {
        sheet,
        columns: columns.to_vec(),
    };
    let mut entry = |ui: &mut egui::Ui, target: &GraphTarget| {
        if ui
            .add(MenuEntry::new(tr!(
                "workbook-send-to-graph",
                graph = target.title.clone()
            )))
            .clicked()
        {
            actions.push(drop_payload_action(&payload, target.graph, target.panel));
            ui.close();
        }
    };
    if targets.len() < 3 {
        for target in targets {
            entry(ui, target);
        }
    } else {
        menu_button(ui, tr!("workbook-send-to-graph-menu"), |ui| {
            for target in targets {
                if ui.add(MenuEntry::new(target.title.clone())).clicked() {
                    actions.push(drop_payload_action(&payload, target.graph, target.panel));
                    ui.close();
                }
            }
        });
    }
}

/// "Send to" for **rows** (#166): the same list of open graphs, but the
/// action plots the rows ([`drop_rows_action`], which asks the axis question
/// if the graph already has an X).
pub fn send_rows_to_graph_menu(
    ui: &mut egui::Ui,
    targets: &[GraphTarget],
    actions: &mut Vec<Action>,
    payload: &RowDragPayload,
) {
    if targets.is_empty() {
        return;
    }
    let mut send = |ui: &mut egui::Ui, target: &GraphTarget, label: String| {
        if ui.add(MenuEntry::new(label)).clicked() {
            actions.push(drop_rows_action(payload, target.graph, target.panel));
            ui.close();
        }
    };
    if targets.len() < 3 {
        for target in targets {
            send(
                ui,
                target,
                tr!("workbook-send-to-graph", graph = target.title.clone()),
            );
        }
    } else {
        menu_button(ui, tr!("workbook-send-to-graph-menu"), |ui| {
            for target in targets {
                send(ui, target, target.title.clone());
            }
        });
    }
}

/// `Send to Graph` of a selection of rows that cannot be plotted (#493: no x'):
/// the entry stays, grayed out, with its reason on hover. Nothing when there is
/// no graph to send to, like [`send_rows_to_graph_menu`].
pub(crate) fn send_rows_to_graph_disabled(ui: &mut egui::Ui, targets: &[GraphTarget]) {
    if targets.is_empty() {
        return;
    }
    ui.add_enabled(false, egui::Button::new(tr!("workbook-send-to-graph-menu")))
        .on_disabled_hover_text(tr!("row-plot-needs-x-prime"));
}
