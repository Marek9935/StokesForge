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

/// The page the tree last showed, to scroll to the next one, with the width it
/// had then while its layout is still settling.
struct ShownNodeKey;

impl Key for ShownNodeKey {
    type Value = (SettingsNode, Option<f32>);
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
    // One legend per plot, or for the figure (#775): its row sits under the
    // layer that holds it.
    let legend = (spec.legend_of(layer) == layer).then(|| part(Tab::Legend, Tab::Legend.label()));
    let parts = std::iter::once(lines)
        .chain(legend)
        .chain(std::iter::once(part(Tab::ColorBar, Tab::ColorBar.label())))
        .collect();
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
            // The scroll bar, which appears a pass later, wraps the rows again
            // and moves it: it is shown again until a pass keeps the width.
            // A later resize leaves the scroll to the user (#760).
            let width = ui.available_width();
            let settling = match Slot::<ShownNodeKey>::get(ui.ctx(), anchor) {
                Some((node, settling)) if is_current(node, current) => {
                    settling.map(|at| at != width)
                }
                _ => Some(true),
            };
            if let Some(moved) = settling {
                if let Some(rect) = drawn.selected.filter(|_| moved) {
                    ui.scroll_to_rect(rect, None);
                }
                let next = (current, moved.then_some(width));
                Slot::<ShownNodeKey>::set(ui.ctx(), anchor, next);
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

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_plot::PanelSpec;
    use stokesforge_ui_testkit::{context, frame_of, selected_row_marks, texts};

    /// A width at which rows wrap once the scroll bar takes its room.
    const NARROW: f32 = 100.0;

    /// The tree on the Theme page, its last row, in a window of one size.
    fn pass(
        context: &egui::Context,
        size: egui::Vec2,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        let spec = PlotSpec::default().with_panels(PanelSpec::at(0, 0));
        let current = SettingsNode {
            tab: PlotSettingsTab::Theme,
            layer: 0,
            axis: PlotAxis::from_side(PLACES[0]),
        };
        let pick = Pick::default();
        frame_of(context, size, events, |ui| {
            settings_tree(ui, &spec, current, &pick);
        })
    }

    /// Passes until the scroll animation is over.
    fn settle(context: &egui::Context, size: egui::Vec2) -> egui::FullOutput {
        for _ in 0..30 {
            pass(context, size, Vec::new());
        }
        pass(context, size, Vec::new())
    }

    /// Whether the strip of the selected row is wholly inside what the tree
    /// shows.
    fn selected_in_view(output: &egui::FullOutput) -> bool {
        output.shapes.iter().any(|shape| {
            selected_row_marks(std::slice::from_ref(shape))
                .first()
                .is_some_and(|mark| shape.clip_rect.contains_rect(*mark))
        })
    }

    fn height_of(output: &egui::FullOutput, label: &str) -> f32 {
        let found = texts(&output.shapes).into_iter().find(|t| t.text == label);
        found
            .unwrap_or_else(|| panic!("{label:?} painted"))
            .center
            .y
    }

    /// #760: the scroll bar appears a pass after the page is shown and wraps
    /// rows above it: the selected row ends in view all the same. Witness: no
    /// second scroll.
    #[test]
    fn the_selected_row_is_in_view_once_the_scroll_bar_has_appeared() {
        let context = context();
        let output = settle(&context, egui::vec2(NARROW, 200.0));
        assert!(selected_in_view(&output));
    }

    /// #760: a resize once the page is shown keeps the offset the user chose.
    /// Witness: scroll again on any new width.
    #[test]
    fn a_resize_keeps_the_offset_the_user_scrolled_to() {
        let context = context();
        let size = egui::vec2(200.0, 200.0);
        settle(&context, size);
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, 1000.0),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        };
        let over = egui::Event::PointerMoved(egui::pos2(80.0, 100.0));
        pass(&context, size, vec![over, wheel]);
        let scrolled = settle(&context, size);
        assert!(!selected_in_view(&scrolled));
        let essentials = PlotSettingsTab::Essentials.label();
        let resized = settle(&context, egui::vec2(180.0, 200.0));
        assert_eq!(
            height_of(&resized, &essentials),
            height_of(&scrolled, &essentials)
        );
    }
}
