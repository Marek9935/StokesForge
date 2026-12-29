//! The tree of the Graph Properties window (#686): the pages at the left, the
//! parts of each layer under its row. The rows are one Tab stop: a click or ↑
//! and ↓ choose a page. Nothing here writes: the pick goes back to the body,
//! which applies it after the page it leaves is drawn (#498).

use stokesforge_app_state::cell_sides::{self, PLACES};
use stokesforge_app_state::state::{PlotAxis, PlotSettingsTab};
use stokesforge_app_state::tr;
use stokesforge_plot::PlotSpec;
use stokesforge_ui_memory::{Key, Slot};
use stokesforge_widgets::keys::{KEY_ARROW_DOWN, KEY_ARROW_UP};
use stokesforge_widgets::list_row::{neighbour, tree_row};
use stokesforge_widgets::target_page::Pick;
use stokesforge_widgets::theme::{dimmed_text, page_scroll_area};
use stokesforge_widgets::tree_lines::{begin_tree, tree_children};

/// Width of the tree, at the left of every page: narrow in the default size
/// of the window, wider as the user enlarges it.
pub(super) fn tree_width(window: f32) -> f32 {
    (window * 0.28).clamp(150.0, 200.0)
}

/// Indent of one level, which holds its guide line.
const INDENT: f32 = 14.0;

/// Room between two rows, and between two groups of rows.
const ROW_GAP: f32 = 2.0;
const GROUP_GAP: f32 = 4.0;

/// A page of the window, with the layer and the axis it goes with.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct SettingsNode {
    pub(super) tab: PlotSettingsTab,
    pub(super) layer: usize,
    pub(super) axis: PlotAxis,
}

/// The page the tree last showed and the width it then had, to scroll to the
/// next one.
struct ShownNodeKey;

impl Key for ShownNodeKey {
    type Value = (SettingsNode, f32);
}

/// A row of the tree: the page it opens, its text, the full name when the
/// text is shortened, and why it is greyed.
struct Row {
    node: SettingsNode,
    text: String,
    full: Option<String>,
    reason: Option<String>,
}

impl Row {
    fn new(node: SettingsNode, text: String) -> Self {
        Self {
            node,
            text,
            full: None,
            reason: None,
        }
    }
}

/// The rows of one layer: the layer itself, its axes, then its other parts.
fn layer_rows(spec: &PlotSpec, layer: usize, current: SettingsNode) -> (Row, Vec<Row>, Vec<Row>) {
    use PlotSettingsTab as Tab;
    let node = |tab, axis| SettingsNode { tab, layer, axis };
    let part = |tab: Tab, text| Row::new(node(tab, current.axis), text);
    let sides = cell_sides::sides(spec, layer);
    let axes = PLACES
        .into_iter()
        .map(|place| {
            let axis = PlotAxis::from_side(place);
            let side = sides.iter().find(|side| side.place == place);
            Row {
                reason: side.and_then(|side| side.reason()),
                ..Row::new(
                    node(Tab::Axes, axis),
                    tr!("plot-target-axis", side = axis.key()),
                )
            }
        })
        .collect();
    let lines = Row {
        full: Some(Tab::ReferenceLines.label()),
        ..part(
            Tab::ReferenceLines,
            tr!("plot-tab-reference-lines", "short"),
        )
    };
    let parts = vec![
        lines,
        part(Tab::Legend, Tab::Legend.label()),
        part(Tab::ColorBar, Tab::ColorBar.label()),
    ];
    let title = part(
        Tab::PlotArea,
        tr!("object-manager-layer", index = (layer + 1)),
    );
    (title, axes, parts)
}

/// What the rows of one pass report.
struct Drawn<'a> {
    current: SettingsNode,
    anchor: egui::Id,
    /// The rows that can be chosen, top to bottom, and where they are.
    enabled: Vec<SettingsNode>,
    /// The row of the page on screen.
    selected: Option<egui::Rect>,
    picked: &'a mut Option<SettingsNode>,
}

impl Drawn<'_> {
    /// Draws `row`; returns the height of its middle, for the guide lines.
    fn row(&mut self, ui: &mut egui::Ui, row: Row) -> f32 {
        let selected = is_current(row.node, self.current);
        let response = ui
            .add_enabled_ui(row.reason.is_none(), |ui| tree_row(ui, &row.text, selected))
            .inner;
        let response = match (&row.reason, &row.full) {
            (Some(reason), _) => response.on_disabled_hover_text(reason),
            (None, Some(full)) => response.on_hover_text(full),
            (None, None) => response,
        };
        if response.clicked() {
            if selected {
                ui.memory_mut(|memory| memory.request_focus(self.anchor));
            } else {
                *self.picked = Some(row.node);
            }
        }
        if row.reason.is_none() {
            self.enabled.push(row.node);
        }
        if selected {
            self.selected = Some(response.rect);
        }
        response.rect.center().y
    }
}

/// Whether `node` is the page on screen.
fn is_current(node: SettingsNode, current: SettingsNode) -> bool {
    use PlotSettingsTab as Tab;
    node.tab == current.tab
        && (matches!(
            node.tab,
            Tab::Essentials | Tab::Graph | Tab::Size | Tab::Theme
        ) || node.layer == current.layer)
        && (node.tab != Tab::Axes || node.axis == current.axis)
}

/// The focus of the tree, which the body gives it when it takes a page.
pub(super) fn tree_focus_id() -> egui::Id {
    egui::Id::new("plot_settings_tree_focus")
}

/// Draws the tree, scrolling, in `ui`; `current` is the page on screen.
/// Returns the page a gesture asks for.
pub(super) fn settings_tree(
    ui: &mut egui::Ui,
    spec: &PlotSpec,
    current: SettingsNode,
    pick: &Pick,
) -> Option<SettingsNode> {
    use PlotSettingsTab as Tab;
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
    // A page of the whole graph keeps the layer and the axis of `current`.
    let global = |tab: Tab| Row::new(SettingsNode { tab, ..current }, tab.label());
    let mut picked = None;
    page_scroll_area()
        .id_salt("plot_settings_tree")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            begin_tree(ui);
            ui.spacing_mut().item_spacing.y = ROW_GAP;
            ui.spacing_mut().indent = INDENT;
            let mut drawn = Drawn {
                current,
                anchor,
                enabled: Vec::new(),
                selected: None,
                picked: &mut picked,
            };
            drawn.row(ui, global(Tab::Essentials));
            drawn.row(ui, global(Tab::Graph));
            drawn.row(ui, global(Tab::Size));
            for layer in 0..spec.panels.len() {
                let (title, axes, parts) = layer_rows(spec, layer, current);
                ui.add_space(GROUP_GAP);
                drawn.row(ui, title);
                ui.indent(("plot_tree_layer", layer), |ui| {
                    tree_children(ui, |ui, branch| {
                        let heading = ui.add(
                            egui::Label::new(dimmed_text(Tab::Axes.label())).selectable(false),
                        );
                        branch.mark(heading.rect.center().y);
                        ui.indent(("plot_tree_axes", layer), |ui| {
                            tree_children(ui, |ui, branch| {
                                for row in axes {
                                    branch.mark(drawn.row(ui, row));
                                }
                            });
                        });
                        for row in parts {
                            branch.mark(drawn.row(ui, row));
                        }
                    });
                });
            }
            ui.add_space(GROUP_GAP);
            drawn.row(ui, global(Tab::Theme));
            // Whatever changed the page (arrows, « More… »), its row is shown.
            // A new width (the scroll bar appears after the first pass) wraps
            // the rows again and moves it, so it is shown again (#760).
            let width = ui.available_width();
            let shown = Slot::<ShownNodeKey>::get(ui.ctx(), anchor);
            if !shown.is_some_and(|(node, at)| at == width && is_current(node, current)) {
                if let Some(rect) = drawn.selected {
                    ui.scroll_to_rect(rect, None);
                }
                Slot::<ShownNodeKey>::set(ui.ctx(), anchor, (current, width));
            }
            if step != 0 {
                let here = drawn
                    .enabled
                    .iter()
                    .copied()
                    .find(|node| is_current(*node, current));
                if let Some(next) = neighbour(&drawn.enabled, here, step) {
                    if Some(next) != here {
                        *drawn.picked = Some(next);
                    }
                }
            }
        });
    if picked.is_some() {
        pick.note();
    }
    picked
}
