//! The tree of the Graph Properties window (#686): the pages at the left, the
//! parts of each layer under its row. The rows are one Tab stop: a click or ↑
//! and ↓ choose a page. Nothing here writes: the pick goes back to the body,
//! which applies it after the page it leaves is drawn (#498).

use stokesforge_app_state::cell_sides::{self, PLACES};
use stokesforge_app_state::state::{Action, PlotAxis, PlotSettingsTab};
use stokesforge_app_state::tr;
use stokesforge_core::NodeId;
use stokesforge_plot::PlotSpec;
use stokesforge_shared_pieces::new_axis_layer::new_axis_layer_menu;
use stokesforge_widgets::keys::{KEY_ARROW_DOWN, KEY_ARROW_UP};
use stokesforge_widgets::list_row::{neighbour, paint_focus_outline, tree_row};
use stokesforge_widgets::target_page::Pick;

/// Width of the tree, at the left of every page.
pub(super) const TREE_WIDTH: f32 = 150.0;

/// Indent of the parts of a layer under its row.
const INDENT: f32 = 12.0;

/// A page of the window, with the layer and the axis it goes with.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct SettingsNode {
    pub(super) tab: PlotSettingsTab,
    pub(super) layer: usize,
    pub(super) axis: PlotAxis,
}

/// What a gesture in the tree asks for.
pub(super) enum TreeRequest {
    /// Show this page.
    Page(SettingsNode),
    /// Run New Axis Layer on the layer chosen last.
    NewLayer {
        panel: usize,
        x_top: bool,
        y_right: bool,
    },
}

/// A row of the tree: the page it opens, its text, the full name when the
/// text is shortened, and why it is greyed.
struct Row {
    node: SettingsNode,
    text: String,
    full: Option<String>,
    reason: Option<String>,
    indent: bool,
}

/// The rows of the graph, top to bottom. A page of the whole graph keeps the
/// layer and the axis of `current`.
fn rows(spec: &PlotSpec, current: SettingsNode) -> Vec<Row> {
    use PlotSettingsTab as Tab;
    let global = |tab: Tab| Row {
        node: SettingsNode { tab, ..current },
        text: tab.label(),
        full: None,
        reason: None,
        indent: false,
    };
    let mut rows = vec![global(Tab::Graph), global(Tab::Size)];
    for layer in 0..spec.panels.len() {
        let node = |tab, axis| SettingsNode { tab, layer, axis };
        let part = |tab, text| Row {
            node: node(tab, current.axis),
            text,
            full: None,
            reason: None,
            indent: true,
        };
        rows.push(Row {
            indent: false,
            ..part(
                Tab::PlotArea,
                tr!("object-manager-layer", index = (layer + 1)),
            )
        });
        let sides = cell_sides::sides(spec, layer);
        for place in PLACES {
            let axis = PlotAxis::from_side(place);
            let side = sides.iter().find(|side| side.place == place);
            rows.push(Row {
                node: node(Tab::Axes, axis),
                reason: side.and_then(|side| side.reason()),
                ..part(Tab::Axes, tr!("plot-target-axis", side = axis.key()))
            });
        }
        rows.push(Row {
            full: Some(Tab::ReferenceLines.label()),
            ..part(
                Tab::ReferenceLines,
                tr!("plot-tab-reference-lines", "short"),
            )
        });
        rows.push(part(Tab::Legend, Tab::Legend.label()));
        rows.push(part(Tab::ColorBar, Tab::ColorBar.label()));
    }
    rows.push(global(Tab::Theme));
    rows
}

/// Whether `node` is the page on screen.
fn is_current(node: SettingsNode, current: SettingsNode) -> bool {
    use PlotSettingsTab as Tab;
    node.tab == current.tab
        && (matches!(node.tab, Tab::Graph | Tab::Size | Tab::Theme) || node.layer == current.layer)
        && (node.tab != Tab::Axes || node.axis == current.axis)
}

/// The focus of the tree, which the body gives it when it takes a page.
pub(super) fn tree_focus_id() -> egui::Id {
    egui::Id::new("plot_settings_tree_focus")
}

/// Draws the tree, scrolling, in `ui`; `current` is the page on screen.
pub(super) fn settings_tree(
    ui: &mut egui::Ui,
    graph: NodeId,
    spec: &PlotSpec,
    current: SettingsNode,
    pick: &Pick,
) -> Option<TreeRequest> {
    // The one Tab stop of the rows: it holds the focus and reads the arrows.
    let anchor = tree_focus_id();
    ui.interact(
        ui.max_rect(),
        anchor,
        egui::Sense::focusable_noninteractive(),
    );
    let focused = ui.memory(|memory| memory.has_focus(anchor));
    let mut step = 0;
    if focused {
        ui.memory_mut(|memory| {
            memory.set_focus_lock_filter(
                anchor,
                egui::EventFilter {
                    vertical_arrows: true,
                    ..Default::default()
                },
            );
        });
        ui.input_mut(|input| {
            if input.consume_shortcut(&KEY_ARROW_UP) {
                step = -1;
            } else if input.consume_shortcut(&KEY_ARROW_DOWN) {
                step = 1;
            }
        });
    }
    let rows = rows(spec, current);
    let last_layer_row = rows.len() - 1;
    let mut picked = None;
    let mut actions = Vec::new();
    let mut menu_opened = false;
    stokesforge_widgets::theme::page_scroll_area()
        .id_salt("plot_settings_tree")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // Every row of one layer must fit in the small size of the window.
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut enabled = Vec::new();
            let mut rects = Vec::new();
            for (index, row) in rows.iter().enumerate() {
                if index == last_layer_row {
                    // The last row is the Theme: New Axis Layer sits under the
                    // last layer.
                    ui.horizontal(|ui| {
                        ui.spacing_mut().button_padding.y = 0.0;
                        // The short label, the full name on hover.
                        menu_opened = new_axis_layer_menu(
                            ui,
                            tr!("plot-tree-new-layer"),
                            graph,
                            Some(spec),
                            current.layer,
                            &mut actions,
                        )
                        .on_hover_text(tr!("menu-new-layer"))
                        .clicked();
                    });
                }
                let selected = is_current(row.node, current);
                let response = ui
                    .horizontal(|ui| {
                        if row.indent {
                            ui.add_space(INDENT);
                        }
                        ui.add_enabled_ui(row.reason.is_none(), |ui| {
                            tree_row(ui, &row.text, selected)
                        })
                        .inner
                    })
                    .inner;
                let response = match (&row.reason, &row.full) {
                    (Some(reason), _) => response.on_disabled_hover_text(reason),
                    (None, Some(full)) => response.on_hover_text(full),
                    (None, None) => response,
                };
                if selected && focused {
                    paint_focus_outline(ui, response.rect);
                }
                if response.clicked() {
                    if selected {
                        ui.memory_mut(|memory| memory.request_focus(anchor));
                    } else {
                        picked = Some(row.node);
                    }
                }
                if row.reason.is_none() {
                    enabled.push(row.node);
                    rects.push(response.rect);
                }
            }
            if step != 0 {
                let here = enabled
                    .iter()
                    .copied()
                    .find(|node| is_current(*node, current));
                if let Some(next) = neighbour(&enabled, here, step) {
                    if let Some(at) = enabled.iter().position(|node| *node == next) {
                        ui.scroll_to_rect(rects[at], None);
                    }
                    if Some(next) != here {
                        picked = Some(next);
                    }
                }
            }
        });
    let request = match actions.into_iter().next() {
        Some(Action::AddLayer {
            panel,
            x_top,
            y_right,
            ..
        }) => Some(TreeRequest::NewLayer {
            panel,
            x_top,
            y_right,
        }),
        _ => picked.map(TreeRequest::Page),
    };
    // Opening the menu leaves the field already: it must refuse there too.
    if request.is_some() || menu_opened {
        pick.note();
    }
    request
}
