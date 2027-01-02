//! Painted Object Manager (#81–#85, #102, #111, #113): the
//! [`stokesforge_app_state::object_manager::ObjectTree`] tree as rows,
//! visibility checkboxes, context menus, drag by handle (series, groups, free
//! objects; `object_dnd.rs`) and keyboard shortcuts (Delete, F2, Ctrl+arrows).
//! The model (projection of the `PlotSpec`, filters) stays in
//! `stokesforge_app_state::object_manager`; the selection lives in the
//! `GraphView`. What touches the view (selection, properties, renaming) goes up
//! as an [`ObjectManagerRequest`], run after painting by
//! [`StokesForgeApp::run_object_manager_request`], which also serves the menu
//! "Graph › Selected Content". One piece of code for the fixed panel and the
//! detached window. The settings (#139) come from the single table
//! `preferences::ObjectManagerSettings`; egui keeps priority for the groups
//! already seen, including after Reset.
//! The legend sample receives the same gestures as the series name (#151): a
//! zone that was only painted left its right click to the background.
//!
//! The fixed or detached panel (#100),
//! [`StokesForgeApp::object_manager_panel`], and the running of requests have
//! joined it (#122). Headers, layers, series, axes and objects are painted by
//! sections (#124), without changing the egui scopes and ids nor the order of
//! requests and tree connectors.

use eframe::egui;
use stokesforge_core::{NodeId, Tree};
use stokesforge_render_egui::GraphView;
use stokesforge_ui_memory::{Key, Slot};

use stokesforge_app_state::object_drag::{DragItem, DropOver};
use stokesforge_app_state::object_manager::{
    linked_texts, GroupRow, LayerRow, LayerSlot, ObjectRow, ObjectTree, SeriesRow, Shown,
    VisibilityTarget as T,
};
use stokesforge_app_state::preferences::{ObjectManagerGroup, ObjectManagerSettings};
use stokesforge_app_state::state::{active_graph, Action, LinkedTextEdit};
use stokesforge_app_state::tr;
use stokesforge_widgets::icons::{icon_image, Icon, IconRole};

use super::graph_text_edit::{
    open_annotation_editor, open_legend_entry_editor, open_series_name_editor, open_text_editor,
    ContextText,
};
use super::graph_window::open_shape_properties;
use super::tab::active_tab_kind;
use super::tab::Tab;
use super::window_chrome::{panel_header, PanelPlacement, PANEL_STRIP_THICKNESS};
use super::StokesForgeApp;
use stokesforge_shared_pieces::analysis_menu::analysis_open_menu;
use stokesforge_shared_pieces::object_dnd::{self, Hover};
use stokesforge_widgets::empty_state::empty_state;
use stokesforge_widgets::inplace_edit;
use stokesforge_widgets::keys::shortcut_text_delete;
use stokesforge_widgets::keys::{
    SHORTCUT_MOVE_SERIES_DOWN, SHORTCUT_MOVE_SERIES_UP, SHORTCUT_RENAME_OBJECT,
};
use stokesforge_widgets::list_row::{
    composed_list_row, list_row_grip, list_row_text, list_row_text_color, neighbour,
    raise_to_list_row_height, read_navigation, restore_row_height, NavKey,
};
use stokesforge_widgets::menu_sections::{context_menu, menu_button, MenuEntry, MenuSections};
use stokesforge_widgets::reorder_list::reorder_row_badged;

#[derive(Clone, Copy)]
pub(super) enum ObjectManagerRequest {
    Select(stokesforge_app_state::object_manager::VisibilityTarget),
    /// A click on a row of a multi-selectable kind (curve, text, shape or
    /// group) with a modifier, or a right click (#705): the selection changes
    /// by the shared click rule.
    SelectSet(
        stokesforge_app_state::object_manager::VisibilityTarget,
        stokesforge_app_state::click_select::Click,
    ),
    Analysis(
        stokesforge_app_state::object_manager::VisibilityTarget,
        stokesforge_app_state::analysis::Category,
    ),
    Properties(stokesforge_app_state::object_manager::VisibilityTarget),
    /// A double-click on a curve row (#705): Properties, with the set the first
    /// click replaced put back (the clicked curve leads).
    OpenSeries(stokesforge_plot::SeriesRef),
    Rename(stokesforge_plot::SeriesRef),
    /// Edits a series group's name in place (#197).
    RenameGroup(stokesforge_plot::SeriesGroupRef),
    /// Edits the title, the axis title or the legend entry in place.
    EditText(ContextText),
    /// The "Move with Data" tick of a text or a shape (#775), for the whole
    /// selection when it is inside it: converted with the figure of the view.
    MoveWithData(
        stokesforge_app_state::object_manager::VisibilityTarget,
        bool,
    ),
}

pub(super) fn selected_manager_target(
    view: &GraphView,
) -> Option<stokesforge_app_state::object_manager::VisibilityTarget> {
    use stokesforge_app_state::object_manager::VisibilityTarget as T;
    view.selected_group()
        .map(T::SeriesGroup)
        .or_else(|| view.selected_series().map(T::Series))
        .or_else(|| view.selected_annotation().map(T::Annotation))
        .or_else(|| view.selected_shape().map(T::Shape))
        .or_else(|| view.selected_text().map(T::Text))
}
pub(super) fn select_manager_target(
    view: &mut GraphView,
    target: Option<stokesforge_app_state::object_manager::VisibilityTarget>,
    spec: &stokesforge_plot::PlotSpec,
) {
    use stokesforge_app_state::object_manager::VisibilityTarget as T;
    use stokesforge_render_egui::TreeNode;
    // An object target forgets the node last chosen (#737); a layer, "Series" or
    // "Axes" header sets it, after the layer was made active.
    let node = match target {
        Some(T::Panel(i)) => Some(TreeNode::Layer(i)),
        Some(T::Group(i)) => Some(TreeNode::Series(i)),
        Some(T::Axes(i)) => Some(TreeNode::Axes(i)),
        Some(T::Axis(axis)) => Some(TreeNode::Axis(axis.panel, axis.side)),
        _ => None,
    };
    match target {
        Some(T::Series(t)) => view.select_series(Some(t), spec),
        Some(T::SeriesGroup(t)) => view.select_series_group(Some(t), spec),
        Some(T::Annotation(t)) => view.select_annotation(Some(t), spec),
        Some(T::Shape(t)) if t.get(spec).is_some() => {
            view.set_tool(stokesforge_render_egui::GraphTool::Pointer);
            view.select_shape(Some(t));
        }
        Some(T::Text(t)) => view.select_text(Some(t), spec),
        Some(T::Panel(i) | T::Group(i) | T::Axes(i)) => view.set_active_panel(i, spec),
        Some(T::Axis(axis)) => {
            view.set_active_panel(axis.panel, spec);
        }
        _ => {
            view.select_annotation(None, spec);
        }
    }
    view.choose_tree_node(node);
}

/// What the Object Manager shows as selected (#737): the selected object, else
/// the layer, "Series" or "Axes" header or the axis chosen last. Only the
/// Object Manager reads this; `selected_manager_target` stays the objects.
pub(super) fn selected_tree_target(
    view: &GraphView,
) -> Option<stokesforge_app_state::object_manager::VisibilityTarget> {
    use stokesforge_app_state::object_manager::VisibilityTarget as T;
    use stokesforge_render_egui::TreeNode;
    selected_manager_target(view).or_else(|| {
        view.chosen_tree_node().map(|node| match node {
            TreeNode::Layer(i) => T::Panel(i),
            TreeNode::Series(i) => T::Group(i),
            TreeNode::Axes(i) => T::Axes(i),
            TreeNode::Axis(panel, side) => {
                T::Axis(stokesforge_app_state::object_manager::AxisRef { panel, side })
            }
        })
    })
}

/// Analyzable series of the target, in plotting order. A "row" series is
/// analyzed through the transposed sheet linked to its sheet (#253); a group
/// that mixes column curves and row curves cannot be analyzed in one go
/// (`analysis-needs-same-curves`).
pub(super) fn analysis_sources(
    spec: &stokesforge_plot::PlotSpec,
    target: T,
) -> Vec<stokesforge_plot::SeriesRef> {
    match target {
        T::Series(source) => spec
            .panels
            .get(source.panel)
            .and_then(|p| p.series.get(source.index))
            .map(|_| vec![source])
            .unwrap_or_default(),
        T::SeriesGroup(group) => spec
            .panels
            .get(group.panel)
            .map(|panel| {
                let members: Vec<_> = panel
                    .series
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| s.group == Some(group.group))
                    .collect();
                let rows = members.iter().filter(|(_, s)| s.row.is_some()).count();
                if rows != 0 && rows != members.len() {
                    return Vec::new();
                }
                members
                    .into_iter()
                    .map(|(index, _)| stokesforge_plot::SeriesRef::new(group.panel, index))
                    .collect()
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// The object of a multi-selection a target stands for, `None` for what is
/// never multi-selected (graph, layer, axes). Which objects can
/// be selected together is the rule of [`stokesforge_render_egui::ObjectRef::kind`].
pub(super) fn object_ref_of(target: T) -> Option<stokesforge_render_egui::ObjectRef> {
    use stokesforge_render_egui::ObjectRef;
    match target {
        T::Series(s) => Some(ObjectRef::Series(s)),
        T::Annotation(a) => Some(ObjectRef::Annotation(a)),
        T::Shape(s) => Some(ObjectRef::Shape(s)),
        T::SeriesGroup(g) => Some(ObjectRef::Group(g)),
        T::Text(t) => Some(ObjectRef::Text(t)),
        _ => None,
    }
}

/// The target of an object of a selection.
pub(super) fn target_of(object: stokesforge_render_egui::ObjectRef) -> T {
    use stokesforge_render_egui::ObjectRef;
    match object {
        ObjectRef::Series(s) => T::Series(s),
        ObjectRef::Annotation(a) => T::Annotation(a),
        ObjectRef::Shape(s) => T::Shape(s),
        ObjectRef::Group(g) => T::SeriesGroup(g),
        ObjectRef::Text(t) => T::Text(t),
    }
}

/// True if `a` and `b` can sit in one selection
/// ([`stokesforge_render_egui::same_selection`]).
pub(super) fn same_selection(a: T, b: T) -> bool {
    match (object_ref_of(a), object_ref_of(b)) {
        (Some(a), Some(b)) => stokesforge_render_egui::same_selection(a, b),
        _ => false,
    }
}

/// The selection as targets, lead included, in reading order (#705): what the
/// menus and Delete act on. Empty when the selection is none of the
/// multi-selectable kinds.
pub(super) fn selected_manager_set(view: &GraphView) -> Vec<T> {
    view.selected_object_set()
        .into_iter()
        .map(target_of)
        .collect()
}

/// The targets a menu or a key acts on (#705): the whole selection when `target`
/// is in a selection of several, `target` alone otherwise.
pub(super) fn set_targets(set: &[T], target: T) -> Vec<T> {
    if set.len() > 1 && set.contains(&target) {
        set.to_vec()
    } else {
        vec![target]
    }
}

/// What a click on a row of a multi-selectable kind asks (#705): a plain click,
/// or a right click outside the selection, replaces it; the other clicks go
/// through the shared rule.
fn click_request(
    set: &[T],
    target: T,
    click: stokesforge_app_state::click_select::Click,
) -> ObjectManagerRequest {
    let inside = set.len() > 1 && set.contains(&target);
    let replaces = click == Default::default()
        || (click.secondary && !inside && !click.shift && !click.command);
    if replaces || object_ref_of(target).is_none() {
        ObjectManagerRequest::Select(target)
    } else {
        ObjectManagerRequest::SelectSet(target, click)
    }
}

/// The modifiers and the button of the click `response` received.
fn click_of(
    ui: &egui::Ui,
    response: &egui::Response,
) -> stokesforge_app_state::click_select::Click {
    let modifiers = ui.input(|input| input.modifiers);
    stokesforge_app_state::click_select::Click {
        secondary: response.secondary_clicked(),
        shift: modifiers.shift,
        command: modifiers.command,
    }
}

/// What the Delete key does to `target`, `set` being the selection: the
/// removal of the object (of the whole set when it has several), or, for a
/// linked text (title, axis title, legend, colour bar), hiding it (the whole
/// set when it has several, #732), its content kept (#746); nothing for texts
/// already hidden.
pub(super) fn delete_action(
    graph: NodeId,
    target: T,
    set: &[T],
    spec: &stokesforge_plot::PlotSpec,
) -> Option<Action> {
    if let T::Text(text) = target {
        // A set of linked texts is hidden in one history entry (#732).
        if set.len() > 1 && set.contains(&target) {
            let shown: Vec<T> = set
                .iter()
                .copied()
                .filter(|t| matches!(t, T::Text(t) if t.visible(spec) == Some(true)))
                .collect();
            return (!shown.is_empty()).then_some(Action::SetPlotVisibilitySet {
                graph,
                targets: shown,
                visible: false,
            });
        }
        return (text.visible(spec) == Some(true)).then_some(Action::SetPlotVisibility {
            graph,
            target,
            visible: false,
        });
    }
    if !target.removable(spec) {
        return None;
    }
    Some(match target {
        T::Series(series) if set.len() > 1 => Action::RemoveSeriesSet {
            graph,
            panel: series.panel,
            sources: set
                .iter()
                .filter_map(|t| match t {
                    T::Series(s) => Some(s.index),
                    _ => None,
                })
                .collect(),
        },
        _ if set.len() > 1 => Action::RemovePlotObjects {
            graph,
            targets: set.to_vec(),
        },
        _ => Action::RemovePlotObject { graph, target },
    })
}

/// The curves a menu or a key acts on (#705): the whole selection when `series`
/// is in it, `series` alone otherwise. `set` is the selection in list order.
pub(super) fn series_targets(
    set: &[stokesforge_plot::SeriesRef],
    series: stokesforge_plot::SeriesRef,
) -> Vec<stokesforge_plot::SeriesRef> {
    stokesforge_app_state::click_select::grab_block(set, series)
}

/// The groups a menu or a key acts on (#705): the whole selection when `group`
/// is in a selection of several groups, `group` alone otherwise.
pub(super) fn group_targets(
    set: &[T],
    group: stokesforge_plot::SeriesGroupRef,
) -> Vec<stokesforge_plot::SeriesGroupRef> {
    let groups: Vec<_> = set
        .iter()
        .filter_map(|t| match t {
            T::SeriesGroup(g) => Some(*g),
            _ => None,
        })
        .collect();
    stokesforge_app_state::click_select::grab_block(&groups, group)
}

/// Analyzable curves of several groups, in plotting order: the union of their
/// members; none if it mixes column curves and row curves.
pub(super) fn analysis_sources_of_groups(
    spec: &stokesforge_plot::PlotSpec,
    groups: &[stokesforge_plot::SeriesGroupRef],
) -> Vec<stokesforge_plot::SeriesRef> {
    let mut members: Vec<stokesforge_plot::SeriesRef> = groups
        .iter()
        .filter_map(|group| {
            spec.panels.get(group.panel).map(|panel| {
                panel
                    .group_members(group.group)
                    .into_iter()
                    .map(|index| stokesforge_plot::SeriesRef::new(group.panel, index))
                    .collect::<Vec<_>>()
            })
        })
        .flatten()
        .collect();
    members.sort_by_key(|s| (s.panel, s.index));
    analysis_sources_of(spec, &members)
}

fn groups_can_move(
    spec: &stokesforge_plot::PlotSpec,
    groups: &[stokesforge_plot::SeriesGroupRef],
    up: bool,
) -> bool {
    let Some(first) = groups.first() else {
        return false;
    };
    let ids: Vec<u32> = groups.iter().map(|g| g.group).collect();
    spec.panels
        .get(first.panel)
        .is_some_and(|panel| stokesforge_app_state::object_drag::groups_can_move(panel, &ids, up))
}

/// Analyzable curves of a selection of curves, in plotting order: none if it
/// mixes column curves and row curves (`analysis-needs-same-curves`).
pub(super) fn analysis_sources_of(
    spec: &stokesforge_plot::PlotSpec,
    series: &[stokesforge_plot::SeriesRef],
) -> Vec<stokesforge_plot::SeriesRef> {
    let existing: Vec<_> = series
        .iter()
        .copied()
        .filter(|s| spec.series_at(*s).is_some())
        .collect();
    let rows = existing
        .iter()
        .filter(|s| spec.series_at(**s).is_some_and(|spec| spec.row.is_some()))
        .count();
    if rows != 0 && rows != existing.len() {
        return Vec::new();
    }
    existing
}

/// Whether the block `series` of one layer can move one step (#705).
fn block_can_move(
    spec: &stokesforge_plot::PlotSpec,
    series: &[stokesforge_plot::SeriesRef],
    up: bool,
) -> bool {
    let Some(first) = series.first() else {
        return false;
    };
    let indices: Vec<usize> = series.iter().map(|s| s.index).collect();
    spec.panels.get(first.panel).is_some_and(|panel| {
        stokesforge_app_state::object_drag::move_block(&mut panel.clone(), &indices, up).is_some()
    })
}

/// Where [`object_node_menu`] is painted: the figure's right-click and
/// Graph › Selection paint the same menu as the Object Manager minus its own
/// entries (Group, #720).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MenuSurface {
    ObjectManager,
    Figure,
}

/// **The** menu of a graph object (#152): the same on a right click in the
/// figure, on its Object Manager node and under Graph › Selection (which wraps
/// it in its submenu; the right click shows it flat). Sections of the grammar
/// of `docs/menus.md`, a section with nothing for the target being **absent**:
///
/// 1. main — Show Data / Analysis (curve), Analysis (group),
///    Edit Text / Reset Position (texts),
///    Select Members (group);
/// 2. organize — Rename (curve, group), Move Up/Down (curve, group),
///    Group (curve, greyed unless two are selected, #720), Ungroup (group), Bring to Front / Send to Back (object),
///    Hide (curve, text, shape, axis, group; a title or legend shows Del beside
///    it, since the key hides it, #746);
///    Closed Frame (layer and axes group, toggle, #344);
/// 3. delete — Delete (curve, free text, object), Delete Group (group
///    and its series);
/// 4. `Properties…`, always last.
#[allow(clippy::too_many_arguments)]
pub(super) fn object_node_menu(
    ui: &mut egui::Ui,
    surface: MenuSurface,
    graph: NodeId,
    target: T,
    set: &[T],
    spec: &stokesforge_plot::PlotSpec,
    shown: Shown,
    actions: &mut Vec<Action>,
    requests: &mut Vec<ObjectManagerRequest>,
) {
    // A target inside the selection of several: Delete (and Hide of groups,
    // texts and shapes)
    // acts on all of them; for a curve also Show Data, Analysis, Move and Hide;
    // the rest on the target (#705).
    let chosen = set_targets(set, target);
    let curves: Vec<stokesforge_plot::SeriesRef> = match target {
        T::Series(_) => chosen
            .iter()
            .filter_map(|t| match t {
                T::Series(s) => Some(*s),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    let several = chosen.len() > 1;
    let groups = match target {
        T::SeriesGroup(group) => group_targets(&chosen, group),
        _ => Vec::new(),
    };
    let many_groups = groups.len() > 1;
    let many = curves.len() > 1;
    let sources: Vec<usize> = curves.iter().map(|s| s.index).collect();
    let exists = target.exists(spec);
    let visibility = target.visibility_shown(spec, shown);
    let editable_text = match target {
        T::Annotation(_) => Some(true),
        T::Text(text) => Some(!matches!(
            text,
            stokesforge_plot::TextTarget::Legend { .. }
                | stokesforge_plot::TextTarget::ColorBar { .. }
                | stokesforge_plot::TextTarget::TickLabels { .. }
        )),
        _ => None,
    };
    // Reset Position puts back every moved text of the set (#732).
    let moved_texts: Vec<stokesforge_plot::TextTarget> = chosen
        .iter()
        .filter_map(|t| match t {
            T::Text(text) if text.is_moved(spec) => Some(*text),
            _ => None,
        })
        .collect();
    // Tick numbers never move: a set of them only has no entry at all (#756).
    let movable = chosen.iter().any(|t| {
        matches!(t, T::Text(text)
            if !matches!(text, stokesforge_plot::TextTarget::TickLabels { .. }))
    });
    let text_moved = (matches!(target, T::Text(_)) && movable).then_some(!moved_texts.is_empty());
    let deletable = target.removable(spec) && !matches!(target, T::Text(_));
    let mut sections = MenuSections::new();
    sections.section(
        ui,
        matches!(target, T::Series(_) | T::SeriesGroup(_))
            || text_moved.is_some()
            || editable_text == Some(true),
        |ui| {
            if matches!(target, T::SeriesGroup(_))
                && ui
                    .add_enabled(exists, MenuEntry::new(tr!("action-select-group-series")))
                    .on_hover_text(tr!("action-select-group-series", "hint"))
                    .on_disabled_hover_text(tr!("disabled-object-gone"))
                    .clicked()
            {
                requests.push(ObjectManagerRequest::Select(target));
                ui.close();
            }
            if let T::Series(series) = target {
                if ui
                    .add_enabled(exists, MenuEntry::new(tr!("action-show-graph-data")))
                    .on_disabled_hover_text(tr!("disabled-object-gone"))
                    .clicked()
                {
                    actions.push(if many {
                        Action::ShowSeriesSetData {
                            graph,
                            series: curves.clone(),
                        }
                    } else {
                        Action::ShowSeriesData { graph, series }
                    });
                    ui.close();
                }
            }
            if matches!(target, T::Series(_) | T::SeriesGroup(_)) {
                analysis_open_menu(
                    ui,
                    !if many_groups {
                        analysis_sources_of_groups(spec, &groups)
                    } else if many {
                        analysis_sources_of(spec, &curves)
                    } else {
                        analysis_sources(spec, target)
                    }
                    .is_empty(),
                    tr!("analysis-needs-same-curves"),
                    |category| requests.push(ObjectManagerRequest::Analysis(target, category)),
                );
            }
            if editable_text == Some(true)
                && ui
                    .add_enabled(exists, MenuEntry::new(tr!("action-edit-text")))
                    .on_disabled_hover_text(tr!("disabled-object-gone"))
                    .clicked()
            {
                match target {
                    T::Annotation(_) => requests.push(ObjectManagerRequest::Properties(target)),
                    T::Text(text) => {
                        requests.push(ObjectManagerRequest::EditText(ContextText::Title(text)))
                    }
                    _ => {}
                }
                ui.close();
            }
            if let (T::Text(text), Some(moved)) = (target, text_moved) {
                reset_position_entry(ui, moved, actions, || {
                    if several {
                        Action::SetLinkedTexts {
                            graph,
                            edits: moved_texts
                                .iter()
                                .map(|text| LinkedTextEdit::ResetPlace(*text))
                                .collect(),
                        }
                    } else {
                        Action::SetTextAnchor {
                            graph,
                            target: text,
                            anchor: None,
                        }
                    }
                });
            }
        },
    );
    sections.section(
        ui,
        // Every object has Hide or Show.
        true,
        |ui| {
            if let T::Series(series) = target {
                if ui
                    .add_enabled(
                        exists,
                        MenuEntry::new(tr!("action-rename-series"))
                            .shortcut_text(ui.ctx().format_shortcut(&SHORTCUT_RENAME_OBJECT)),
                    )
                    .on_disabled_hover_text(tr!("disabled-object-gone"))
                    .clicked()
                {
                    requests.push(ObjectManagerRequest::Rename(series));
                    ui.close();
                }
                let panel = spec.panels.get(series.panel);
                let moves = [
                    (tr!("action-move-series-up"), SHORTCUT_MOVE_SERIES_UP, true),
                    (
                        tr!("action-move-series-down"),
                        SHORTCUT_MOVE_SERIES_DOWN,
                        false,
                    ),
                ];
                for (label, shortcut, up) in moves {
                    let movable = if many {
                        block_can_move(spec, &curves, up)
                    } else {
                        panel.is_some_and(|p| p.can_move_series(series.index, up))
                    };
                    if ui
                        .add_enabled(
                            movable,
                            MenuEntry::new(label)
                                .shortcut_text(ui.ctx().format_shortcut(&shortcut)),
                        )
                        .on_disabled_hover_text(move_reason(up))
                        .clicked()
                    {
                        actions.push(if many {
                            Action::MoveSeriesBlock {
                                graph,
                                panel: series.panel,
                                sources: sources.clone(),
                                up,
                            }
                        } else {
                            Action::MoveSeries { graph, series, up }
                        });
                        ui.close();
                    }
                }
                // Gathers the selected curves of this layer into one group
                // (#720): the Object Manager only, and absent with a single
                // curve.
                if many
                    && surface == MenuSurface::ObjectManager
                    && ui
                        .add_enabled(exists, MenuEntry::new(tr!("action-group-series")))
                        .on_hover_text(tr!("action-group-series", "hint"))
                        .on_disabled_hover_text(tr!("disabled-object-gone"))
                        .clicked()
                {
                    actions.push(Action::GroupSeries {
                        graph,
                        panel: series.panel,
                        sources: sources.clone(),
                    });
                    ui.close();
                }
            }
            if let T::SeriesGroup(group) = target {
                if ui
                    .add_enabled(
                        exists,
                        MenuEntry::new(tr!("action-rename-group"))
                            .shortcut_text(ui.ctx().format_shortcut(&SHORTCUT_RENAME_OBJECT)),
                    )
                    .on_disabled_hover_text(tr!("disabled-object-gone"))
                    .clicked()
                {
                    requests.push(ObjectManagerRequest::RenameGroup(group));
                    ui.close();
                }
                let panel = spec.panels.get(group.panel);
                let moves = [
                    (tr!("action-move-series-up"), SHORTCUT_MOVE_SERIES_UP, true),
                    (
                        tr!("action-move-series-down"),
                        SHORTCUT_MOVE_SERIES_DOWN,
                        false,
                    ),
                ];
                for (label, shortcut, up) in moves {
                    let movable = if many_groups {
                        groups_can_move(spec, &groups, up)
                    } else {
                        panel.is_some_and(|p| p.can_move_group(group.group, up))
                    };
                    if ui
                        .add_enabled(
                            movable,
                            MenuEntry::new(label)
                                .shortcut_text(ui.ctx().format_shortcut(&shortcut)),
                        )
                        .on_disabled_hover_text(move_reason(up))
                        .clicked()
                    {
                        actions.push(if many_groups {
                            Action::MoveGroupsBlock {
                                graph,
                                panel: group.panel,
                                groups: groups.iter().map(|g| g.group).collect(),
                                up,
                            }
                        } else {
                            Action::MoveSeriesGroup { graph, group, up }
                        });
                        ui.close();
                    }
                }
                if ui
                    .add_enabled(exists, MenuEntry::new(tr!("action-ungroup-series")))
                    .on_hover_text(tr!("action-ungroup-series", "hint"))
                    .on_disabled_hover_text(tr!("disabled-object-gone"))
                    .clicked()
                {
                    actions.push(Action::UngroupSeries { graph, group });
                    ui.close();
                }
            }
            if let T::Shape(object) = target {
                // Several shapes selected: they go to the front or the back
                // together (#705).
                let mut shapes: Vec<stokesforge_plot::ShapeRef> = chosen
                    .iter()
                    .filter_map(|t| match t {
                        T::Shape(s) if s.panel == object.panel => Some(*s),
                        _ => None,
                    })
                    .collect();
                // The clicked one leads the replay.
                shapes.sort_by_key(|s| *s != object);
                let count = spec
                    .panels
                    .get(object.panel)
                    .map_or(0, |panel| panel.shapes.len());
                for order in [
                    stokesforge_app_state::state::ShapeOrder::ToFront,
                    stokesforge_app_state::state::ShapeOrder::ToBack,
                ] {
                    let (label, hint, index) = match order {
                        stokesforge_app_state::state::ShapeOrder::ToFront => (
                            tr!("action-bring-to-front"),
                            tr!("action-bring-to-front", "hint"),
                            count.saturating_sub(1),
                        ),
                        stokesforge_app_state::state::ShapeOrder::ToBack => (
                            tr!("action-send-to-back"),
                            tr!("action-send-to-back", "hint"),
                            0,
                        ),
                    };
                    if ui
                        .add_enabled(exists, MenuEntry::new(label))
                        .on_hover_text(hint)
                        .on_disabled_hover_text(tr!("disabled-object-gone"))
                        .clicked()
                    {
                        if shapes.len() > 1 {
                            // The selection follows by the replayed order.
                            actions.push(Action::ReorderShapes {
                                graph,
                                targets: shapes.clone(),
                                order,
                            });
                        } else {
                            actions.push(Action::ReorderShape {
                                graph,
                                target: object,
                                order,
                            });
                            // The rank changes: the selection follows the object.
                            requests.push(ObjectManagerRequest::Select(T::Shape(
                                stokesforge_plot::ShapeRef { index, ..object },
                            )));
                        }
                        ui.close();
                    }
                }
            }
            if let (T::Panel(layer), stokesforge_plot::LayerPlacement::Free) =
                (target, spec.layer_placement)
            {
                layer_stacking_items(ui, graph, spec, layer, actions);
            }
            // The curves whose legend lines the tick shows, and its state:
            // the clicked curve's, or all the members of the clicked group
            // (#757).
            let listed = match target {
                // All the curves of a layer (#775).
                T::Panel(layer) => spec
                    .panels
                    .get(layer)
                    .filter(|panel| !panel.series.is_empty())
                    .map(|panel| {
                        let curves = (0..panel.series.len())
                            .map(|index| stokesforge_plot::SeriesRef::new(layer, index))
                            .collect();
                        let checked = panel.series.iter().all(|s| s.show_in_legend);
                        (curves, checked)
                    }),
                T::Series(series) => {
                    let checked = spec.series_at(series).is_some_and(|s| s.show_in_legend);
                    Some((curves.clone(), checked))
                }
                T::SeriesGroup(group) => {
                    let members = |group: stokesforge_plot::SeriesGroupRef| {
                        T::SeriesGroup(group)
                            .contents(spec)
                            .into_iter()
                            .filter_map(|leaf| match leaf {
                                T::Series(series) => Some(series),
                                _ => None,
                            })
                    };
                    let checked =
                        members(group).all(|s| spec.series_at(s).is_some_and(|s| s.show_in_legend));
                    Some((groups.iter().copied().flat_map(members).collect(), checked))
                }
                _ => None,
            };
            if let Some((series, checked)) = listed {
                let from = match target {
                    T::Panel(_) => LegendTickOn::Layer,
                    _ => LegendTickOn::Curve,
                };
                show_in_legend_entry(ui, graph, spec, series, checked, from, actions);
            }
            if matches!(target, T::Annotation(_) | T::Shape(_)) {
                move_with_data_entry(ui, spec, target, &chosen, requests);
            }
            let mut hide = MenuEntry::new(if visibility.checked {
                tr!("action-hide-content")
            } else {
                tr!("action-show-content")
            });
            // The Delete key hides a linked text ([`delete_action`]).
            if visibility.checked && matches!(target, T::Text(_)) {
                hide = hide.shortcut_text(shortcut_text_delete());
            }
            if ui
                .add_enabled(visibility.enabled, hide)
                .on_disabled_hover_text(visibility_reason(target, spec))
                .clicked()
            {
                actions.push(match target {
                    T::Series(series) if many => Action::SetSeriesSetVisibility {
                        graph,
                        panel: series.panel,
                        sources: sources.clone(),
                        visible: !visibility.checked,
                    },
                    T::SeriesGroup(_) | T::Annotation(_) | T::Shape(_) | T::Text(_) if several => {
                        Action::SetPlotVisibilitySet {
                            graph,
                            targets: chosen.clone(),
                            visible: !visibility.checked,
                        }
                    }
                    _ => Action::SetPlotVisibility {
                        graph,
                        target,
                        visible: !visibility.checked,
                    },
                });
                ui.close();
            }
        },
    );
    // A layer always offers Delete (#357); it is greyed for the last cell,
    // with the reason.
    let is_layer = matches!(target, T::Panel(_));
    sections.section(ui, deletable || is_layer, |ui| {
        if ui
            .add_enabled(
                deletable,
                MenuEntry::new(tr!("action-delete-content")).shortcut_text(shortcut_text_delete()),
            )
            .on_disabled_hover_text(tr!("error-last-layer"))
            .clicked()
        {
            actions.push(match target {
                T::Series(series) if many => Action::RemoveSeriesSet {
                    graph,
                    panel: series.panel,
                    sources: sources.clone(),
                },
                _ if several => Action::RemovePlotObjects {
                    graph,
                    targets: chosen.clone(),
                },
                _ => Action::RemovePlotObject { graph, target },
            });
            ui.close();
        }
    });
    sections.section(ui, true, |ui| {
        if ui
            .add_enabled(exists, MenuEntry::new(tr!("action-properties")))
            .on_hover_text(tr!("action-properties", "hint"))
            .on_disabled_hover_text(tr!("disabled-object-gone"))
            .clicked()
        {
            requests.push(ObjectManagerRequest::Properties(target));
            ui.close();
        }
    });
}

/// The "Move with Data" tick (#775) on the texts and shapes of `targets`:
/// ticked only if all of them move with the data. A display toggle: the menu
/// stays open.
fn move_with_data_entry(
    ui: &mut egui::Ui,
    spec: &stokesforge_plot::PlotSpec,
    target: T,
    targets: &[T],
    requests: &mut Vec<ObjectManagerRequest>,
) {
    let state = stokesforge_app_state::object_frame::moves_with_data(spec, targets);
    let mut moves = state.unwrap_or(true);
    if ui
        .add_enabled(
            state.is_some(),
            egui::Checkbox::new(&mut moves, tr!("action-move-with-data")),
        )
        .on_hover_text(tr!("action-move-with-data", "hint"))
        .on_disabled_hover_text(tr!("disabled-object-gone"))
        .changed()
    {
        requests.push(ObjectManagerRequest::MoveWithData(target, moves));
    }
}

/// Which menu holds the "Show in Legend" tick; its hint depends on it.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum LegendTickOn {
    /// A curve or a series group.
    Curve,
    /// A layer (#775).
    Layer,
    /// A legend line: the colour bar has not replaced it (a curve of the bar
    /// without a value keeps its line).
    Line,
}

/// The "Show in Legend" tick (#757), shared by the menus of a curve, of a series
/// group, of a layer and of a legend line: it lists or unlists the lines of `series`, the
/// curves staying on the graph. A display toggle: the menu stays open.
pub(super) fn show_in_legend_entry(
    ui: &mut egui::Ui,
    graph: NodeId,
    spec: &stokesforge_plot::PlotSpec,
    series: Vec<stokesforge_plot::SeriesRef>,
    checked: bool,
    from: LegendTickOn,
    actions: &mut Vec<Action>,
) {
    let on_color_bar = series.iter().any(|target| {
        let panel = spec.panels.get(target.panel);
        let group = spec.series_at(*target).and_then(|s| s.group);
        panel
            .and_then(|panel| panel.color_bar.as_ref())
            .zip(group)
            .is_some_and(|(bar, group)| bar.visible && bar.segment_of(group).is_some())
    });
    let hint = if on_color_bar && from != LegendTickOn::Line {
        tr!("action-show-in-legend", "color-bar")
    } else if from == LegendTickOn::Layer {
        tr!("action-show-in-legend", "layer")
    } else {
        tr!("action-show-in-legend", "hint")
    };
    let exists = series
        .iter()
        .any(|target| spec.series_at(*target).is_some());
    let mut shown = checked;
    if ui
        .add_enabled(
            exists,
            egui::Checkbox::new(&mut shown, tr!("action-show-in-legend")),
        )
        .on_hover_text(hint)
        .on_disabled_hover_text(tr!("disabled-object-gone"))
        .changed()
    {
        actions.push(Action::SetSeriesLegendShown {
            graph,
            series,
            shown,
        });
    }
}

/// Bring to Front / Send to Back of a layer in free placement (#398), greyed
/// with the reason when the layer already is in front or at the back. The caller
/// shows them only in free placement.
pub(super) fn layer_stacking_items(
    ui: &mut egui::Ui,
    graph: NodeId,
    spec: &stokesforge_plot::PlotSpec,
    panel: usize,
    actions: &mut Vec<Action>,
) {
    use stokesforge_core::compose::{is_at_back, is_in_front};
    if ui
        .add_enabled(
            !is_in_front(spec, panel),
            MenuEntry::new(tr!("action-layer-bring-to-front")),
        )
        .on_hover_text(tr!("action-layer-bring-to-front", "hint"))
        .on_disabled_hover_text(tr!("action-layer-bring-to-front", "disabled"))
        .clicked()
    {
        actions.push(Action::BringLayerToFront { graph, panel });
        ui.close();
    }
    if ui
        .add_enabled(
            !is_at_back(spec, panel),
            MenuEntry::new(tr!("action-layer-send-to-back")),
        )
        .on_hover_text(tr!("action-layer-send-to-back", "hint"))
        .on_disabled_hover_text(tr!("action-layer-send-to-back", "disabled"))
        .clicked()
    {
        actions.push(Action::SendLayerToBack { graph, panel });
        ui.close();
    }
}

/// Reset Position of a title or a legend, or of a set of them (#732), greyed
/// while nothing has moved; `action` is what the click sends.
pub(super) fn reset_position_entry(
    ui: &mut egui::Ui,
    moved: bool,
    actions: &mut Vec<Action>,
    action: impl FnOnce() -> Action,
) {
    if ui
        .add_enabled(moved, MenuEntry::new(tr!("action-reset-text-position")))
        .on_hover_text(tr!("action-reset-text-position", "hint"))
        .on_disabled_hover_text(tr!("disabled-text-not-moved"))
        .clicked()
    {
        actions.push(action());
        ui.close();
    }
}

/// Why a series or a group can no longer move up or down (#226).
fn move_reason(up: bool) -> String {
    if up {
        tr!("disabled-move-first")
    } else {
        tr!("disabled-move-last")
    }
}

/// Why an object's Show/Hide checkbox or entry is grayed out (#226): a mirror
/// axis already drawn by a layer above, otherwise nothing to toggle.
fn visibility_reason(
    target: stokesforge_app_state::object_manager::VisibilityTarget,
    spec: &stokesforge_plot::PlotSpec,
) -> String {
    target
        .blocked_reason(spec)
        .unwrap_or_else(|| tr!("disabled-visibility-empty"))
}

fn object_visibility(
    ui: &mut egui::Ui,
    graph: NodeId,
    target: stokesforge_app_state::object_manager::VisibilityTarget,
    spec: &stokesforge_plot::PlotSpec,
    shown: Shown,
    actions: &mut Vec<Action>,
) {
    let state = target.visibility_shown(spec, shown);
    let mut checked = state.checked;
    if ui
        .add_enabled(
            state.enabled,
            egui::Checkbox::new(&mut checked, "").indeterminate(state.mixed),
        )
        .on_hover_text(tr!("object-manager-visibility"))
        .on_disabled_hover_text(visibility_reason(target, spec))
        .changed()
    {
        actions.push(Action::SetPlotVisibility {
            graph,
            target,
            visible: checked,
        });
    }
}

/// The name of a family in the "Expand by Default" lists (menu and Preferences).
pub(super) fn object_manager_group_label(group: ObjectManagerGroup) -> String {
    match group {
        ObjectManagerGroup::Layers => tr!("object-manager-expand-layers"),
        ObjectManagerGroup::Plots => tr!("object-manager-expand-plots"),
        ObjectManagerGroup::Axes => tr!("object-manager-axes"),
        ObjectManagerGroup::Titles => tr!("object-manager-titles"),
        ObjectManagerGroup::Objects => tr!("object-manager-objects"),
    }
}

/// The Object Manager settings menu, **flat** (#152): it is the right-click
/// menu on the panel background, without a "Settings ▸" wrapper. The
/// checkboxes keep the menu open (#114). The settings touch neither the
/// `PlotSpec` nor egui's current collapse states.
pub(super) fn object_manager_settings_contents(
    ui: &mut egui::Ui,
    settings: ObjectManagerSettings,
    actions: &mut Vec<Action>,
) {
    let mut sections = MenuSections::new();
    sections.section(ui, true, |ui| {
        let mut show = settings.show_scales;
        if ui
            .checkbox(&mut show, tr!("object-manager-show-axes"))
            .on_hover_text(tr!("object-manager-show-axes", "hint"))
            .changed()
        {
            actions.push(Action::SetObjectManagerShowScales(show));
        }
        let mut show = settings.show_titles;
        if ui
            .checkbox(&mut show, tr!("object-manager-show-titles"))
            .on_hover_text(tr!("object-manager-show-titles", "hint"))
            .changed()
        {
            actions.push(Action::SetObjectManagerShowTitles(show));
        }
        let mut show = settings.show_objects;
        if ui
            .checkbox(&mut show, tr!("object-manager-show-objects"))
            .on_hover_text(tr!("object-manager-show-objects", "hint"))
            .changed()
        {
            actions.push(Action::SetObjectManagerShowObjects(show));
        }
        menu_button(ui, tr!("object-manager-default-expansion"), |ui| {
            for group in ObjectManagerGroup::ALL {
                let label = object_manager_group_label(group);
                let mut open = settings.group_open(group);
                if ui.checkbox(&mut open, label).changed() {
                    actions.push(Action::SetObjectManagerGroupOpen { group, open });
                }
            }
        })
        .response
        .on_hover_text(tr!("object-manager-default-expansion", "hint"));
    });
    sections.section(ui, true, |ui| {
        if ui
            .add(MenuEntry::new(tr!("object-manager-reset")))
            .on_hover_text(tr!("object-manager-reset", "hint"))
            .clicked()
        {
            actions.push(Action::ResetObjectManagerSettings);
            ui.close();
        }
    });
}

/// The same settings under View › Object Manager: the top menu's wrapper, the
/// content being that of the right click on the background. Also works in a
/// detached window.
pub(super) fn object_manager_settings_menu(
    ui: &mut egui::Ui,
    settings: ObjectManagerSettings,
    actions: &mut Vec<Action>,
) {
    object_manager_settings_contents(ui, settings, actions);
}

/// One content for the Object Manager, wherever it sits.
pub(super) fn object_manager_contents(
    ui: &mut egui::Ui,
    tree: &Tree,
    model: Option<&stokesforge_app_state::object_manager::ObjectTree>,
    spec: Option<&stokesforge_plot::PlotSpec>,
    settings: ObjectManagerSettings,
    drag: &mut Option<object_dnd::Live>,
    actions: &mut Vec<Action>,
) -> Vec<ObjectManagerRequest> {
    use stokesforge_app_state::object_manager::VisibilityTarget as T;
    let mut requests = Vec::new();
    let background = ui.interact(
        ui.available_rect_before_wrap(),
        ui.make_persistent_id("object_manager_background"),
        egui::Sense::click(),
    );
    context_menu(&background, |ui| {
        object_manager_settings_contents(ui, settings, actions)
    });
    let (Some(model), Some(spec)) = (model, spec) else {
        empty_state(ui, tr!("object-manager-no-graph"));
        return requests;
    };
    // During a drag, the list is painted from the gesture's preview (the real
    // spec only changes on release).
    let live = object_dnd::live(ui.ctx(), drag).filter(|live| live.graph == Some(model.graph));
    let item = live.as_ref().map(|live| live.item);
    let mut preview_model;
    let (model, shown_spec) = match live.as_ref().and_then(|live| live.preview.as_ref()) {
        Some(preview) => {
            preview_model = stokesforge_app_state::object_manager::object_tree_of_spec(
                tree,
                model.graph,
                preview,
                item.map(DragItem::target),
                Shown::from(settings),
            );
            // The block dragged along stays selected where the preview puts it.
            if let (Some(item), Some(live)) = (item, live.as_ref().filter(|l| !l.block.is_empty()))
            {
                let lead = item.target();
                let set: Vec<T> = std::iter::once(lead)
                    .chain(stokesforge_app_state::object_drag::block_targets(
                        item,
                        &live.block,
                    ))
                    .collect();
                preview_model.mark(lead, &set);
            }
            (&preview_model, preview)
        }
        None => (model, spec),
    };
    let focus = ui.make_persistent_id(("object_manager_keys", model.graph));
    // #126: register the anchor before the rows. egui gives its focus back on
    // click release, since Rect::NOTHING is never hovered; the clicked row
    // then claims it. A click elsewhere always gives it back, and an edit
    // field keeps its own keys.
    ui.interact(
        egui::Rect::NOTHING,
        focus,
        egui::Sense::focusable_noninteractive(),
    );
    let mut selected = None;
    let paint = ObjectManagerPaint {
        tree,
        spec: shown_spec,
        graph: model.graph,
        focus,
        settings,
        item,
        hover: Hover::default(),
        grabbed: std::cell::Cell::new(None),
        grabbed_block: std::cell::RefCell::new(Default::default()),
        set: model.set.clone(),
        hidden: match (item, live.as_ref()) {
            (Some(item), Some(live)) => {
                stokesforge_app_state::object_drag::block_targets(item, &live.block)
            }
            _ => Vec::new(),
        },
        badge: live
            .as_ref()
            .filter(|live| !live.block.is_empty())
            .map(|live| tr!("object-drag-badge", count = live.block.origin.len())),
        visible: std::cell::RefCell::new(Vec::new()),
        lead: model.lead,
        stand: std::cell::Cell::new(None),
    };
    // RAW-SCROLL(#347): tree: the area under the last row is the drop target of object_dnd::end_of_frame
    egui::ScrollArea::both().show(ui, |ui| {
        stokesforge_widgets::tree_lines::begin_tree(ui);
        paint.roots(ui, model, actions, &mut requests, &mut selected);
    });
    // A grab made while painting the rows takes effect before the end of this
    // frame, as when it was written at once.
    if let Some(item) = paint.grabbed.take() {
        object_dnd::begin_block(drag, Some(model.graph), item, paint.grabbed_block.take());
    }
    object_dnd::end_of_frame(
        ui.ctx(),
        drag,
        model.graph,
        spec,
        paint.hover.take(),
        actions,
    );
    // The lead of a selection of several curves is the one last clicked, not the
    // last row painted (#705). The keyboard acts on visible rows only (#737):
    // with the lead folded away it has no target.
    if let Some(lead) = model.lead {
        selected = paint.visible.borrow().contains(&lead).then_some(lead);
    }
    if ui.memory(|m| m.focused()) == Some(focus) {
        // ↑ ↓: the neighboring visible selectable row; Enter: its properties,
        // like the double-click (#170, point 6). Ctrl+↑ / Ctrl+↓ (move a
        // series) do not go through here: `series_shortcuts` below.
        match ui.input_mut(read_navigation) {
            Some(key @ (NavKey::Up | NavKey::Down)) => {
                let step = if key == NavKey::Up { -1 } else { 1 };
                let visible = paint.visible.borrow();
                let hidden = !selected.is_some_and(|row| visible.contains(&row));
                let next = match paint.stand.get().filter(|_| hidden) {
                    Some((rank, listed)) => if step < 0 {
                        rank.checked_sub(1)
                    } else {
                        Some(rank + usize::from(listed))
                    }
                    .and_then(|at| visible.get(at).copied()),
                    None => neighbour(&visible, selected, step),
                };
                if let Some(next) = next {
                    requests.push(ObjectManagerRequest::Select(next));
                    ui.ctx().request_repaint();
                }
            }
            Some(NavKey::Enter) => {
                if let Some(target) = selected {
                    requests.push(ObjectManagerRequest::Properties(target));
                }
            }
            // Shift + ↑ / ↓ extends the selection by one row (#705), over the rows
            // that can sit in it with the lead: the range stops at the edge of
            // the kind and of the layer, as the Shift+click does.
            Some(key @ (NavKey::ExtendUp | NavKey::ExtendDown)) => {
                let step = if key == NavKey::ExtendUp { -1 } else { 1 };
                if let Some(lead) = selected {
                    let rows: Vec<_> = paint
                        .visible
                        .borrow()
                        .iter()
                        .filter(|row| same_selection(lead, **row))
                        .copied()
                        .collect();
                    if let Some(next) = neighbour(&rows, selected, step) {
                        requests.push(ObjectManagerRequest::SelectSet(
                            next,
                            stokesforge_app_state::click_select::Click {
                                shift: true,
                                ..Default::default()
                            },
                        ));
                        ui.ctx().request_repaint();
                    }
                }
            }
            None => {}
        }
        // A selected title keeps the keys when its row is not painted: category
        // collapsed, or titles not listed (#738).
        let selected = selected.or(model.linked_selection);
        if let Some(target) = selected {
            // A linked text takes the key too: it is hidden, not removed.
            if (target.removable(spec) || matches!(target, T::Text(_)))
                && ui.input_mut(|i| i.consume_shortcut(&stokesforge_widgets::keys::KEY_DELETE))
            {
                actions.extend(delete_action(model.graph, target, &paint.set, spec));
            }
            match target {
                T::Series(series) => series_shortcuts(
                    ui.ctx(),
                    model.graph,
                    series,
                    &paint.curves(),
                    spec,
                    actions,
                    &mut requests,
                ),
                T::SeriesGroup(group) => group_shortcuts(
                    ui.ctx(),
                    model.graph,
                    group,
                    &paint.set,
                    spec,
                    actions,
                    &mut requests,
                ),
                _ => {}
            }
        }
    }
    requests
}

// Painting arguments common to the sections: no extra Ui nor egui scope. The
// selection and the events stay accumulated by the bodies actually unfolded,
// in the order of their rows.
struct ObjectManagerPaint<'a> {
    tree: &'a Tree,
    spec: &'a stokesforge_plot::PlotSpec,
    graph: NodeId,
    focus: egui::Id,
    settings: ObjectManagerSettings,
    /// The dragged item, at its place in the preview.
    item: Option<DragItem>,
    /// The row the dragged item hovers, seen during painting.
    hover: Hover,
    /// The item grabbed this frame, recorded while painting (`&self`) and
    /// applied to the drag slot before the end of the frame.
    grabbed: std::cell::Cell<Option<DragItem>>,
    /// The series grabbed along with `grabbed` (#705).
    grabbed_block: std::cell::RefCell<stokesforge_app_state::object_drag::Block>,
    /// The selected targets of the lead's kind, the lead included, in list
    /// order (#705); empty for a selection of one.
    set: Vec<T>,
    /// The rows grabbed along with the floating one: not drawn during the
    /// gesture, they come back gathered at the drop (#705).
    hidden: Vec<T>,
    /// The badge of the floating row ("+3"): how many rows come with it.
    badge: Option<String>,
    /// The selectable rows **painted** this frame, in reading order: what ↑ and
    /// ↓ walk through (#170, point 6); a collapsed section is not in it.
    visible: std::cell::RefCell<Vec<T>>,
    /// The lead of a multi-selection, if any.
    lead: Option<T>,
    /// The folded node lit in place of the selected row (#737): its rank in
    /// `visible` and whether it is listed there ("Objects" is not). Where ↑ and
    /// ↓ start from; nothing else acts on it.
    stand: std::cell::Cell<Option<(usize, bool)>>,
}

/// Whether a selected row, or chosen header, is inside the node of `layer`.
fn layer_holds_selection(layer: &LayerRow) -> bool {
    series_holds_selection(layer)
        || layer.series_selected
        // "Axes" is listed only with its rows (Show Axes).
        || (layer.axes_selected && !layer.axes.is_empty())
        || layer
            .axes
            .iter()
            .chain(&layer.titles)
            .chain(&layer.objects)
            .any(|row| row.selected)
}

/// The same for its "Series" node.
fn series_holds_selection(layer: &LayerRow) -> bool {
    layer.series.iter().any(|row| row.selected)
        || layer
            .slots
            .iter()
            .any(|slot| matches!(slot, LayerSlot::Group(group) if group.selected))
}

impl ObjectManagerPaint<'_> {
    /// Whether the folded node about to be painted stands in for the selected
    /// row it hides (#737): a picture only, never the lead. It is recorded for
    /// ↑ and ↓; `has_lead` takes the record from an earlier node. A node still
    /// folding paints its rows, so it lights only once its body is gone.
    fn stand_in(
        &self,
        ctx: &egui::Context,
        state: &egui::collapsing_header::CollapsingState,
        holds: bool,
        listed: bool,
        has_lead: bool,
    ) -> bool {
        let lit = holds && !state.is_open() && state.openness(ctx) <= 0.0;
        if lit && (self.stand.get().is_none() || has_lead) {
            self.stand.set(Some((self.visible.borrow().len(), listed)));
        }
        lit
    }

    /// The selected curves of the set (#705).
    fn curves(&self) -> Vec<stokesforge_plot::SeriesRef> {
        self.set
            .iter()
            .filter_map(|t| match t {
                T::Series(s) => Some(*s),
                _ => None,
            })
            .collect()
    }

    /// A layer, "Series" or "Axes" header, painted like a group header: a list
    /// row that shows `selected`, and that makes the target the lead (#737). Its checkbox takes the row height,
    /// like that of a curve: egui centers the box in a square of that side, so
    /// another height would put it at another distance from the strip (#760).
    #[allow(clippy::too_many_arguments)]
    fn header(
        &self,
        ui: &mut egui::Ui,
        text: &str,
        target: T,
        selected: bool,
        lit: bool,
        lead: &mut Option<T>,
        actions: &mut Vec<Action>,
        requests: &mut Vec<ObjectManagerRequest>,
    ) {
        // A header is a row the arrows walk through, in reading order (#737).
        self.visible.borrow_mut().push(target);
        if selected {
            *lead = Some(target);
        }
        let selected = selected || lit;
        composed_list_row(ui, selected, false, |ui| {
            object_visibility(
                ui,
                self.graph,
                target,
                self.spec,
                Shown::from(self.settings),
                actions,
            );
            let label =
                list_row_text(text, selected).color(list_row_text_color(ui, selected, false));
            let response = list_row_grip(ui, label, selected);
            // A click, or a right click that then opens the menu, chooses the
            // node and gives the tree the keyboard focus, like a row (#726).
            if response.clicked() || response.secondary_clicked() {
                requests.push(ObjectManagerRequest::Select(target));
                ui.memory_mut(|m| m.request_focus(self.focus));
            }
            if response.double_clicked() {
                requests.push(ObjectManagerRequest::Properties(target));
            }
            context_menu(&response, |ui| {
                object_node_menu(
                    ui,
                    MenuSurface::ObjectManager,
                    self.graph,
                    target,
                    &self.set,
                    self.spec,
                    Shown::from(self.settings),
                    actions,
                    requests,
                )
            });
        });
    }

    /// The first level of the tree: the graph title, then the layers. The graph
    /// itself has no row: everything is in it, so the row would only cost one
    /// level of indentation (#760).
    fn roots(
        &self,
        ui: &mut egui::Ui,
        model: &ObjectTree,
        actions: &mut Vec<Action>,
        requests: &mut Vec<ObjectManagerRequest>,
        selected: &mut Option<T>,
    ) {
        if let Some(title) = &model.graph_title {
            // Under no node, so without a connector; set in by the width of the
            // fold arrow it lacks, level with the layers.
            ui.indent((self.graph, "graph title"), |ui| {
                let title = std::slice::from_ref(title);
                let mut branch = stokesforge_widgets::tree_lines::TreeBranch::default();
                self.objects(ui, title, &mut branch, actions, requests, selected);
            });
        } else if model.linked_selection == Some(T::Text(stokesforge_plot::TextTarget::Title)) {
            // Selected but not listed: ↑ and ↓ start above the first row.
            self.stand.set(Some((0, false)));
        }
        for layer in &model.layers {
            self.layer(ui, layer, actions, requests, selected);
        }
    }

    fn layer(
        &self,
        ui: &mut egui::Ui,
        layer: &LayerRow,
        actions: &mut Vec<Action>,
        requests: &mut Vec<ObjectManagerRequest>,
        selected: &mut Option<T>,
    ) {
        let id = ui.make_persistent_id((self.graph, layer.index));
        // The toggle is placed before the header's content: the row height is
        // raised around the whole header (#737), the body takes it back.
        let compact = raise_to_list_row_height(ui);
        let state = egui::collapsing_header::CollapsingState::load_with_default_open(
            ui.ctx(),
            id,
            self.settings.group_open(ObjectManagerGroup::Layers),
        );
        // With the titles not listed, a selected one has no row and no category:
        // the layer lights up, folded or not (#738).
        let lit = if layer.title_selected && !self.settings.show_titles {
            if self.stand.get().is_none() {
                self.stand.set(Some((self.visible.borrow().len(), true)));
            }
            true
        } else {
            self.stand_in(ui.ctx(), &state, layer_holds_selection(layer), true, false)
        };
        state
            .show_header(ui, |ui| {
                self.header(
                    ui,
                    &tr!("object-manager-layer", index = (layer.index + 1)),
                    T::Panel(layer.index),
                    layer.selected,
                    lit,
                    selected,
                    actions,
                    requests,
                );
            })
            .body(|ui| {
                restore_row_height(ui, compact);
                stokesforge_widgets::tree_lines::tree_children(ui, |ui, branch| {
                    let y = self.series(ui, layer, actions, requests, selected);
                    branch.mark(y);
                    if !layer.axes.is_empty() {
                        let y = self.axes(ui, layer, actions, requests, selected);
                        branch.mark(y);
                    }
                    if !layer.titles.is_empty() {
                        let y = self.titles(ui, layer, actions, requests, selected);
                        branch.mark(y);
                    }
                    self.object_group(
                        ui,
                        Some(layer.index),
                        &layer.objects,
                        branch,
                        actions,
                        requests,
                        selected,
                    );
                })
            });

        restore_row_height(ui, compact);
    }

    fn series(
        &self,
        ui: &mut egui::Ui,
        layer: &LayerRow,
        actions: &mut Vec<Action>,
        requests: &mut Vec<ObjectManagerRequest>,
        selected: &mut Option<T>,
    ) -> f32 {
        let id = ui.make_persistent_id((self.graph, layer.index, "group"));
        // The toggle is placed before the header's content: the row height is
        // raised around the whole header (#737), the body takes it back.
        let compact = raise_to_list_row_height(ui);
        let state = egui::collapsing_header::CollapsingState::load_with_default_open(
            ui.ctx(),
            id,
            self.settings.group_open(ObjectManagerGroup::Plots),
        );
        let lit = self.stand_in(ui.ctx(), &state, series_holds_selection(layer), true, false);
        let (group_toggle, _, _) = state
            .show_header(ui, |ui| {
                self.header(
                    ui,
                    &tr!("object-manager-group"),
                    T::Group(layer.index),
                    layer.series_selected,
                    lit,
                    selected,
                    actions,
                    requests,
                );
            })
            .body(|ui| {
                restore_row_height(ui, compact);
                stokesforge_widgets::tree_lines::tree_children(ui, |ui, branch| {
                    // A series group (#177, #197) is a parent node like the
                    // others: collapsible header, members in a branch. A single
                    // series stays one level up.
                    for slot in &layer.slots {
                        let y = match slot {
                            LayerSlot::Single(rank) => {
                                let series = &layer.series[*rank];
                                if self.hidden.contains(&T::Series(series.target)) {
                                    continue;
                                }
                                if series.selected {
                                    *selected = Some(T::Series(series.target));
                                }
                                self.series_row(ui, series, actions, requests)
                            }
                            LayerSlot::Group(group) => {
                                if self.hidden.contains(&T::SeriesGroup(group.target)) {
                                    continue;
                                }
                                self.series_group(ui, layer, group, actions, requests, selected)
                            }
                        };
                        branch.mark(y);
                    }
                    // Exit of a group that ends the list (and drop at the end
                    // of the list): the zone exists only during a drag of a
                    // series or a group of this layer.
                    if matches!(
                        self.item,
                        Some(DragItem::Series { panel, .. } | DragItem::Group { panel, .. })
                            if panel == layer.index
                    ) {
                        let y = self.end_zone(ui, layer.index);
                        branch.mark(y);
                    }
                })
            });

        restore_row_height(ui, compact);
        group_toggle.rect.center().y
    }

    /// The "end of the list" zone: a grayed row under the last series.
    fn end_zone(&self, ui: &mut egui::Ui, panel: usize) -> f32 {
        let row = ui.horizontal(|ui| ui.weak(tr!("object-drag-end"))).response;
        if ui.rect_contains_pointer(row.rect) {
            self.hover.offer(DropOver::End { panel });
        }
        row.rect.center().y
    }

    /// A series group (#197): the node, its mixed visibility checkbox, its name
    /// (editable in place) and its members in a `tree_lines` branch. The
    /// initial collapse state is that of "Series" (#139).
    fn series_group(
        &self,
        ui: &mut egui::Ui,
        layer: &LayerRow,
        group: &GroupRow,
        actions: &mut Vec<Action>,
        requests: &mut Vec<ObjectManagerRequest>,
        selected: &mut Option<T>,
    ) -> f32 {
        let id =
            ui.make_persistent_id((self.graph, layer.index, "series-group", group.target.group));
        // The toggle is placed before the header's content: the row height is
        // raised around the whole header (#737), the body takes it back.
        let compact = raise_to_list_row_height(ui);
        let state = egui::collapsing_header::CollapsingState::load_with_default_open(
            ui.ctx(),
            id,
            self.settings.group_open(ObjectManagerGroup::Plots),
        );
        let members = || group.members.iter().map(|rank| &layer.series[*rank]);
        let lit = self.stand_in(
            ui.ctx(),
            &state,
            members().any(|series| series.selected),
            true,
            members().any(|series| Some(T::Series(series.target)) == self.lead),
        );
        let (toggle, _, _) = state
            .show_header(ui, |ui| {
                if group.selected {
                    *selected = Some(T::SeriesGroup(group.target));
                }
                self.group_header(ui, group, lit, actions, requests);
            })
            .body(|ui| {
                restore_row_height(ui, compact);
                stokesforge_widgets::tree_lines::tree_children(ui, |ui, branch| {
                    for rank in &group.members {
                        let series = &layer.series[*rank];
                        if self.hidden.contains(&T::Series(series.target)) {
                            continue;
                        }
                        if series.selected {
                            *selected = Some(T::Series(series.target));
                        }
                        let y = self.series_row(ui, series, actions, requests);
                        branch.mark(y);
                    }
                })
            });
        restore_row_height(ui, compact);
        toggle.rect.center().y
    }

    /// A group's header: a list row (#169) under the checkbox and the name,
    /// selectable, opening the series window on double-click. Its handle moves
    /// the group as a block; a series dragged onto it joins it (lower half) or
    /// is placed before it (upper half).
    fn group_header(
        &self,
        ui: &mut egui::Ui,
        group: &GroupRow,
        lit: bool,
        actions: &mut Vec<Action>,
        requests: &mut Vec<ObjectManagerRequest>,
    ) {
        let target = T::SeriesGroup(group.target);
        let selected = group.selected || lit;
        self.visible.borrow_mut().push(target);
        composed_list_row(ui, selected, false, |ui| {
            let renaming = group_rename_of(ui.ctx(), self.graph, group.target);
            if let Some(rename) = renaming {
                object_visibility(
                    ui,
                    self.graph,
                    target,
                    self.spec,
                    Shown::from(self.settings),
                    actions,
                );
                group_name_editor(ui, self.graph, group, rename, actions);
                return;
            }
            let outcome = reorder_row_badged(
                ui,
                ui.id().with("row"),
                self.item.is_some_and(|item| item.target() == target),
                self.badge.as_deref(),
                |ui| {
                    object_visibility(
                        ui,
                        self.graph,
                        target,
                        self.spec,
                        Shown::from(self.settings),
                        actions,
                    );
                    let text = list_row_text(&group.name, selected)
                        .color(list_row_text_color(ui, selected, false));
                    let response = list_row_grip(ui, text, selected);
                    if response.clicked() || response.secondary_clicked() {
                        requests.push(click_request(&self.set, target, click_of(ui, &response)));
                        ui.memory_mut(|memory| memory.request_focus(self.focus));
                    }
                    if response.double_clicked() {
                        requests.push(ObjectManagerRequest::Properties(target));
                    }
                    context_menu(&response, |ui| {
                        object_node_menu(
                            ui,
                            MenuSurface::ObjectManager,
                            self.graph,
                            target,
                            &self.set,
                            self.spec,
                            Shown::from(self.settings),
                            actions,
                            requests,
                        )
                    });
                    Some(response)
                },
            );
            if outcome.grabbed {
                self.grabbed.set(Some(DragItem::Group {
                    panel: group.target.panel,
                    group: group.target.group,
                }));
                // A selected header takes the whole selection of groups
                // with it, an unselected one goes alone and becomes the
                // selection (#705).
                let block = group_targets(&self.set, group.target);
                if block.len() > 1 {
                    self.grabbed_block
                        .replace(stokesforge_app_state::object_drag::Block::new(
                            block
                                .iter()
                                .filter(|g| **g != group.target)
                                .map(|g| g.group as usize)
                                .collect(),
                        ));
                } else {
                    requests.push(ObjectManagerRequest::Select(target));
                }
                ui.memory_mut(|memory| memory.request_focus(self.focus));
            }
            if let Some(rect) = outcome.hover {
                self.hover.offer(DropOver::Header {
                    panel: group.target.panel,
                    group: group.target.group,
                    after: object_dnd::pointer_after(ui, rect),
                });
            }
        });
    }

    fn axes(
        &self,
        ui: &mut egui::Ui,
        layer: &LayerRow,
        actions: &mut Vec<Action>,
        requests: &mut Vec<ObjectManagerRequest>,
        selected: &mut Option<T>,
    ) -> f32 {
        let id = ui.make_persistent_id((self.graph, layer.index, "axes"));
        // The toggle is placed before the header's content: the row height is
        // raised around the whole header (#737), the body takes it back.
        let compact = raise_to_list_row_height(ui);
        // The default comes from the preferences (#139), without overriding a collapse state already chosen.
        let state = egui::collapsing_header::CollapsingState::load_with_default_open(
            ui.ctx(),
            id,
            self.settings.group_open(ObjectManagerGroup::Axes),
        );
        let lit = self.stand_in(
            ui.ctx(),
            &state,
            layer.axes.iter().any(|row| row.selected),
            true,
            false,
        );
        let (axes_toggle, _, _) = state
            .show_header(ui, |ui| {
                self.header(
                    ui,
                    &tr!("object-manager-axes"),
                    T::Axes(layer.index),
                    layer.axes_selected,
                    lit,
                    selected,
                    actions,
                    requests,
                );
            })
            .body(|ui| {
                restore_row_height(ui, compact);
                stokesforge_widgets::tree_lines::tree_children(ui, |ui, branch| {
                    self.objects(ui, &layer.axes, branch, actions, requests, selected);
                })
            });

        restore_row_height(ui, compact);
        axes_toggle.rect.center().y
    }

    /// The "Titles and Legend" category (#738). Its header has a checkbox for
    /// the whole category and, like "Objects", is not selectable.
    fn titles(
        &self,
        ui: &mut egui::Ui,
        layer: &LayerRow,
        actions: &mut Vec<Action>,
        requests: &mut Vec<ObjectManagerRequest>,
        selected: &mut Option<T>,
    ) -> f32 {
        let id = ui.make_persistent_id((self.graph, layer.index, "titles"));
        let compact = raise_to_list_row_height(ui);
        let state = egui::collapsing_header::CollapsingState::load_with_default_open(
            ui.ctx(),
            id,
            self.settings.group_open(ObjectManagerGroup::Titles),
        );
        // Folded, it lights in place of the selected title it hides (#737).
        let holds = layer.titles.iter().any(|row| row.selected);
        let lit = self.stand_in(ui.ctx(), &state, holds, false, false);
        let (toggle, _, _) = state
            .show_header(ui, |ui| {
                composed_list_row(ui, lit, false, |ui| {
                    object_visibility(
                        ui,
                        self.graph,
                        T::Titles(layer.index),
                        self.spec,
                        Shown::from(self.settings),
                        actions,
                    );
                    ui.label(list_row_text(&tr!("object-manager-titles"), lit));
                });
            })
            .body(|ui| {
                restore_row_height(ui, compact);
                stokesforge_widgets::tree_lines::tree_children(ui, |ui, branch| {
                    self.objects(ui, &layer.titles, branch, actions, requests, selected);
                });
            });
        restore_row_height(ui, compact);
        toggle.rect.center().y
    }

    #[allow(clippy::too_many_arguments)]
    fn object_group(
        &self,
        ui: &mut egui::Ui,
        layer: Option<usize>,
        objects: &[ObjectRow],
        branch: &mut stokesforge_widgets::tree_lines::TreeBranch,
        actions: &mut Vec<Action>,
        requests: &mut Vec<ObjectManagerRequest>,
        selected: &mut Option<T>,
    ) {
        if objects.is_empty() {
            return;
        }
        let id = ui.make_persistent_id((self.graph, layer, "objects"));
        let compact = raise_to_list_row_height(ui);
        let state = egui::collapsing_header::CollapsingState::load_with_default_open(
            ui.ctx(),
            id,
            self.settings.group_open(ObjectManagerGroup::Objects),
        );
        let holds = objects.iter().any(|row| row.selected);
        let lit = self.stand_in(ui.ctx(), &state, holds, false, false);
        let (toggle, _, _) = state
            .show_header(ui, |ui| {
                composed_list_row(ui, lit, false, |ui| {
                    ui.label(list_row_text(&tr!("object-manager-objects"), lit));
                });
            })
            .body(|ui| {
                restore_row_height(ui, compact);
                stokesforge_widgets::tree_lines::tree_children(ui, |ui, branch| {
                    self.objects(ui, objects, branch, actions, requests, selected);
                });
            });
        restore_row_height(ui, compact);
        branch.mark(toggle.rect.center().y);
    }

    fn objects(
        &self,
        ui: &mut egui::Ui,
        objects: &[ObjectRow],
        branch: &mut stokesforge_widgets::tree_lines::TreeBranch,
        actions: &mut Vec<Action>,
        requests: &mut Vec<ObjectManagerRequest>,
        selected: &mut Option<T>,
    ) {
        for object in objects {
            if self.hidden.contains(&object.target) {
                continue;
            }
            let y = object_manager_object_row(
                ui, self.graph, object, self.spec, self.focus, self, actions, requests,
            );
            branch.mark(y);
            if object.selected {
                *selected = Some(object.target);
            }
        }
    }

    fn series_row(
        &self,
        ui: &mut egui::Ui,
        series: &SeriesRow,
        actions: &mut Vec<Action>,
        requests: &mut Vec<ObjectManagerRequest>,
    ) -> f32 {
        self.visible.borrow_mut().push(T::Series(series.target));
        ui.push_id(series.target, |ui| {
            // #169: a list row, background placed under the checkbox and the swatch.
            let target = series.target;
            let row = composed_list_row(ui, series.selected, false, |ui| {
                // The handle first (like the copy formats of the
                // preferences): the row is dragged, the others move aside.
                let outcome = reorder_row_badged(
                    ui,
                    ui.id().with("row"),
                    self.item
                        .is_some_and(|item| item.target() == T::Series(target)),
                    self.badge.as_deref(),
                    |ui| {
                        object_visibility(
                            ui,
                            self.graph,
                            T::Series(target),
                            self.spec,
                            Shown::from(self.settings),
                            actions,
                        );
                        let (rect, swatch) = ui.allocate_exact_size(
                            egui::vec2(28.0, 18.0),
                            egui::Sense::click_and_drag(),
                        );
                        ui.painter().extend(stokesforge_render_egui::series_swatch(
                            self.tree,
                            &series.spec,
                            rect,
                        ));
                        if series.stale {
                            let image = stokesforge_widgets::icons::icon_image(
                                stokesforge_widgets::icons::Icon::Stale,
                                stokesforge_widgets::icons::IconRole::Neutral,
                            )
                            .sense(egui::Sense::hover());
                            ui.add(image).on_hover_text(tr!("stale-series-hint"));
                        }
                        let text = list_row_text(&series.label, series.selected).color(
                            list_row_text_color(ui, series.selected, series.label_fallback),
                        );
                        // #151: the legend swatch is part of the target,
                        // like the name. The whole row, checkbox aside, grabs
                        // and clicks: we join the gestures before handling
                        // selection and properties.
                        let response = list_row_grip(ui, text, series.selected).union(swatch);
                        if response.clicked() || response.secondary_clicked() {
                            // A right click outside a selection of several
                            // replaces it, as a plain click does.
                            requests.push(click_request(
                                &self.set,
                                T::Series(target),
                                click_of(ui, &response),
                            ));
                            ui.memory_mut(|memory| memory.request_focus(self.focus));
                        }
                        if response.double_clicked() {
                            requests.push(ObjectManagerRequest::OpenSeries(target));
                        }
                        context_menu(&response, |ui| {
                            object_node_menu(
                                ui,
                                MenuSurface::ObjectManager,
                                self.graph,
                                T::Series(target),
                                &self.set,
                                self.spec,
                                Shown::from(self.settings),
                                actions,
                                requests,
                            )
                        });
                        Some(response)
                    },
                );
                if outcome.grabbed {
                    self.grabbed.set(Some(DragItem::Series {
                        panel: target.panel,
                        origin: target.index,
                        current: target.index,
                    }));
                    // A selected row takes the whole selection with it, an
                    // unselected one goes alone and becomes the selection
                    // (#705).
                    let block = series_targets(&self.curves(), target);
                    if block.len() > 1 {
                        self.grabbed_block
                            .replace(stokesforge_app_state::object_drag::Block::new(
                                block
                                    .iter()
                                    .filter(|s| **s != target)
                                    .map(|s| s.index)
                                    .collect(),
                            ));
                    } else {
                        requests.push(ObjectManagerRequest::Select(T::Series(target)));
                    }
                    ui.memory_mut(|memory| memory.request_focus(self.focus));
                }
                if let Some(rect) = outcome.hover {
                    self.hover.offer(DropOver::Series {
                        panel: target.panel,
                        index: target.index,
                        after: object_dnd::pointer_after(ui, rect),
                    });
                }
            });
            row.center().y
        })
        .inner
    }
}

pub(super) fn series_shortcuts(
    ctx: &egui::Context,
    graph: NodeId,
    series: stokesforge_plot::SeriesRef,
    set: &[stokesforge_plot::SeriesRef],
    spec: &stokesforge_plot::PlotSpec,
    actions: &mut Vec<Action>,
    requests: &mut Vec<ObjectManagerRequest>,
) {
    if ctx.input_mut(|i| i.consume_shortcut(&stokesforge_widgets::keys::SHORTCUT_RENAME_OBJECT)) {
        requests.push(ObjectManagerRequest::Rename(series));
    }
    let curves = series_targets(set, series);
    for (shortcut, up) in [
        (&stokesforge_widgets::keys::SHORTCUT_MOVE_SERIES_UP, true),
        (&stokesforge_widgets::keys::SHORTCUT_MOVE_SERIES_DOWN, false),
    ] {
        if curves.len() > 1 {
            if ctx.input_mut(|i| i.consume_shortcut(shortcut)) && block_can_move(spec, &curves, up)
            {
                actions.push(Action::MoveSeriesBlock {
                    graph,
                    panel: series.panel,
                    sources: curves.iter().map(|s| s.index).collect(),
                    up,
                });
            }
        } else if ctx.input_mut(|i| i.consume_shortcut(shortcut))
            && spec
                .panels
                .get(series.panel)
                .is_some_and(|p| p.can_move_series(series.index, up))
        {
            actions.push(Action::MoveSeries { graph, series, up });
        }
    }
}

/// Shortcuts of a selected series group (#197): F2 renames,
/// Ctrl+↑/↓ moves it as a block. Delete is the one of all contents.
pub(super) fn group_shortcuts(
    ctx: &egui::Context,
    graph: NodeId,
    group: stokesforge_plot::SeriesGroupRef,
    set: &[T],
    spec: &stokesforge_plot::PlotSpec,
    actions: &mut Vec<Action>,
    requests: &mut Vec<ObjectManagerRequest>,
) {
    if ctx.input_mut(|i| i.consume_shortcut(&stokesforge_widgets::keys::SHORTCUT_RENAME_OBJECT)) {
        requests.push(ObjectManagerRequest::RenameGroup(group));
    }
    let groups = group_targets(set, group);
    for (shortcut, up) in [
        (&stokesforge_widgets::keys::SHORTCUT_MOVE_SERIES_UP, true),
        (&stokesforge_widgets::keys::SHORTCUT_MOVE_SERIES_DOWN, false),
    ] {
        if groups.len() > 1 {
            if ctx.input_mut(|i| i.consume_shortcut(shortcut)) && groups_can_move(spec, &groups, up)
            {
                actions.push(Action::MoveGroupsBlock {
                    graph,
                    panel: group.panel,
                    groups: groups.iter().map(|g| g.group).collect(),
                    up,
                });
            }
        } else if ctx.input_mut(|i| i.consume_shortcut(shortcut))
            && spec
                .panels
                .get(group.panel)
                .is_some_and(|p| p.can_move_group(group.group, up))
        {
            actions.push(Action::MoveSeriesGroup { graph, group, up });
        }
    }
}

/// The group rename in progress (#197), held in egui's memory under the
/// graph's identity: the fixed panel and its detached copy share the same
/// editor, which exists only in the tree.
#[derive(Clone)]
struct GroupRename {
    target: stokesforge_plot::SeriesGroupRef,
    original: String,
    buffer: String,
}

/// Key of the group-name editor, one per graph (#723): private to this module.
struct GroupRenameKey;
impl Key for GroupRenameKey {
    type Value = GroupRename;
}

fn group_rename_id(graph: NodeId) -> egui::Id {
    egui::Id::new(("object_manager_group_rename", graph))
}

fn group_rename_of(
    ctx: &egui::Context,
    graph: NodeId,
    target: stokesforge_plot::SeriesGroupRef,
) -> Option<GroupRename> {
    Slot::<GroupRenameKey>::get(ctx, group_rename_id(graph))
        .filter(|rename| rename.target == target)
}

/// For the tests of the other surfaces (graph shortcuts): is a rename of the
/// group `target` pending?
#[cfg(test)]
pub(super) fn group_rename_pending(
    ctx: &egui::Context,
    graph: NodeId,
    target: stokesforge_plot::SeriesGroupRef,
) -> bool {
    group_rename_of(ctx, graph, target).is_some()
}

/// Opens the editor of the name of the group `group` in the tree.
pub(super) fn open_group_name_editor(
    ctx: &egui::Context,
    spec: &stokesforge_plot::PlotSpec,
    graph: NodeId,
    group: stokesforge_plot::SeriesGroupRef,
) {
    let Some(panel) = spec.panels.get(group.panel) else {
        return;
    };
    if panel.group_members(group.group).is_empty() {
        return;
    }
    let name = stokesforge_app_state::object_manager::group_title(panel, group.group);
    Slot::<GroupRenameKey>::set(
        ctx,
        group_rename_id(graph),
        GroupRename {
            target: group,
            original: name.clone(),
            buffer: name,
        },
    );
}

/// The name field in place of the label, under the common contract of
/// [`inplace_edit`](stokesforge_widgets::inplace_edit): Enter, Tab or a click elsewhere
/// commit (a single action, and none if the name did not change), Escape cancels.
fn group_name_editor(
    ui: &mut egui::Ui,
    graph: NodeId,
    group: &GroupRow,
    mut rename: GroupRename,
    actions: &mut Vec<Action>,
) {
    let id = group_rename_id(graph);
    let shown = inplace_edit::show(
        ui,
        id.with("field"),
        egui::TextEdit::singleline(&mut rename.buffer).desired_width(160.0),
        inplace_edit::Opening::SelectAll,
        inplace_edit::FocusLoss::Ends,
        None,
    );
    match shown
        .end
        .map(|end| inplace_edit::resolve(end, rename.buffer == rename.original, false))
    {
        Some(inplace_edit::Resolution::Close { write, .. }) => {
            if write {
                actions.push(Action::RenameSeriesGroup {
                    graph,
                    group: group.target,
                    name: rename.buffer.clone(),
                });
            }
            Slot::<GroupRenameKey>::remove(ui.ctx(), id);
        }
        _ => Slot::<GroupRenameKey>::set(ui.ctx(), id, rename),
    }
}

#[allow(clippy::too_many_arguments)]
fn object_manager_object_row(
    ui: &mut egui::Ui,
    graph: NodeId,
    object: &stokesforge_app_state::object_manager::ObjectRow,
    spec: &stokesforge_plot::PlotSpec,
    focus: egui::Id,
    dnd: &ObjectManagerPaint<'_>,
    actions: &mut Vec<Action>,
    requests: &mut Vec<ObjectManagerRequest>,
) -> f32 {
    dnd.visible.borrow_mut().push(object.target);
    ui.push_id(object.target, |ui| {
        // #169: a list row, background placed under the checkbox and the icon.
        // A free text or a shape is reordered **within its category**; the
        // axes do not move.
        let draggable = match object.target {
            T::Annotation(r) => Some((
                DragItem::Text {
                    panel: r.panel,
                    origin: r.index,
                    current: r.index,
                },
                DropOver::Text {
                    panel: r.panel,
                    index: r.index,
                },
            )),
            T::Shape(r) => Some((
                DragItem::Shape {
                    panel: r.panel,
                    origin: r.index,
                    current: r.index,
                },
                DropOver::Shape {
                    panel: r.panel,
                    index: r.index,
                },
            )),
            _ => None,
        };
        let row = composed_list_row(ui, object.selected, false, |ui| {
            let mut body = |ui: &mut egui::Ui| {
                object_visibility(ui, graph, object.target, spec, Shown::BASE, actions);
                let icon = match object.kind {
                    stokesforge_app_state::object_manager::ObjectKind::Text
                    | stokesforge_app_state::object_manager::ObjectKind::Linked => Icon::TextTool,
                    stokesforge_app_state::object_manager::ObjectKind::Axis => Icon::Axis,
                    stokesforge_app_state::object_manager::ObjectKind::Shape(kind) => match kind {
                        stokesforge_plot::ShapeKind::Rectangle => Icon::ShapeRectangle,
                        stokesforge_plot::ShapeKind::Ellipse => Icon::ShapeEllipse,
                        stokesforge_plot::ShapeKind::Line => Icon::ShapeLine,
                        stokesforge_plot::ShapeKind::Arrow => Icon::ShapeArrow,
                    },
                };
                // A linked text is labelled by its role: the tooltip gives
                // the text itself, the legend and the colour bar have none.
                let hint = match object.target {
                    T::Text(t) => t.text(spec).unwrap_or_else(|| object.label.clone()),
                    _ => object.label.clone(),
                };
                let icon = ui
                    .add(icon_image(icon, IconRole::Neutral).sense(egui::Sense::click_and_drag()))
                    .on_hover_text(&hint);
                let text = list_row_text(&object.label, object.selected)
                    .color(list_row_text_color(ui, object.selected, false));
                let mut grip = list_row_grip(ui, text, object.selected);
                if matches!(object.target, T::Text(_)) {
                    grip = grip.on_hover_text(&hint);
                }
                let response = grip.union(icon);
                if response.clicked() || response.secondary_clicked() {
                    requests.push(click_request(
                        &dnd.set,
                        object.target,
                        click_of(ui, &response),
                    ));
                    ui.memory_mut(|m| m.request_focus(focus));
                }
                if response.double_clicked() {
                    requests.push(ObjectManagerRequest::Properties(object.target));
                }
                context_menu(&response, |ui| {
                    object_node_menu(
                        ui,
                        MenuSurface::ObjectManager,
                        graph,
                        object.target,
                        &dnd.set,
                        spec,
                        Shown::BASE,
                        actions,
                        requests,
                    )
                });
                response
            };
            let Some((item, over)) = draggable else {
                body(ui);
                return;
            };
            let outcome = reorder_row_badged(
                ui,
                ui.id().with("row"),
                dnd.item
                    .is_some_and(|dragged| dragged.target() == object.target),
                dnd.badge.as_deref(),
                |ui| Some(body(ui)),
            );
            if outcome.grabbed {
                dnd.grabbed.set(Some(item));
                // A selected row takes the selected rows of its category
                // with it (texts among texts, shapes among shapes), in the
                // order of the list at the drop; an unselected row goes
                // alone and becomes the selection (#705).
                let block =
                    stokesforge_app_state::click_select::grab_block(&dnd.set, object.target);
                let others: Vec<usize> = block
                    .iter()
                    .filter(|t| **t != object.target)
                    .filter_map(|t| match (t, object.target) {
                        (T::Annotation(a), T::Annotation(_)) => Some(a.index),
                        (T::Shape(s), T::Shape(_)) => Some(s.index),
                        _ => None,
                    })
                    .collect();
                if !others.is_empty() {
                    dnd.grabbed_block
                        .replace(stokesforge_app_state::object_drag::Block::new(others));
                }
                if block.len() == 1 {
                    requests.push(ObjectManagerRequest::Select(object.target));
                }
                ui.memory_mut(|m| m.request_focus(focus));
            }
            if outcome.hover.is_some() {
                dnd.hover.offer(over);
            }
        });
        row.center().y
    })
    .inner
}

impl StokesForgeApp {
    /// The docked Object Manager. A detached one is painted by its own window
    /// (`detached_panel.rs`) with the same [`Self::object_manager_body`].
    pub(super) fn object_manager_panel(
        &mut self,
        ui: &mut egui::Ui,
        active_tab: Option<Tab>,
        actions: &mut Vec<Action>,
    ) {
        if !self.state.object_manager_open() || self.om_detached {
            return;
        }
        let ctx = ui.ctx().clone();
        let collapsed = self.om_collapsed;
        let panel = if collapsed {
            egui::Panel::right("stokesforge_object_manager_collapsed")
                .exact_size(PANEL_STRIP_THICKNESS)
                .resizable(false)
                .frame(egui::Frame::side_top_panel(ui.style()).inner_margin(0))
                .show_separator_line(false)
        } else {
            egui::Panel::right("stokesforge_object_manager")
                .default_size(300.0)
                .size_range(180.0..=500.0)
        };
        panel.show(ui, |ui| {
            let header = panel_header(
                ui,
                &tr!("action-object-manager"),
                PanelPlacement::Right,
                collapsed,
            );
            self.om_collapsed ^= header.toggle_collapse;
            if header.detach {
                self.om_detached = true;
            }
            if !collapsed {
                self.object_manager_body(ui, &ctx, active_tab, actions, None);
            }
        });
    }

    /// The contents of the Object Manager for the graph in front: THE painter of
    /// the panel, docked and detached. The tree and the selection are read from
    /// the shared state, so that the panel follows a selection made anywhere at
    /// once. `window` is the detached window that paints it: while a dialog is
    /// open in the main window only a selection goes through, the rest would
    /// open an editor, a window or an analysis, or write (#471).
    pub(super) fn object_manager_body(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        active_tab: Option<Tab>,
        actions: &mut Vec<Action>,
        window: Option<egui::ViewportId>,
    ) {
        let graph = active_graph(active_tab_kind(active_tab));
        let tree = self.state.snapshot().tree.clone();
        let settings = self.state.object_manager_settings();
        let selection =
            graph.and_then(|graph| self.read_graph_view(graph, selected_tree_target).flatten());
        let spec =
            graph.and_then(|graph| stokesforge_core::compose::current_plot_spec(&tree, graph));
        let mut model = graph.and_then(|graph| {
            stokesforge_app_state::object_manager::object_tree_with_selection(
                &tree,
                graph,
                selection,
                Shown::from(settings),
            )
        });
        // Several objects selected (#705): their rows are marked, the lead is the
        // one last clicked.
        if let (Some(model), Some(graph), Some(lead)) = (model.as_mut(), graph, selection) {
            let set = self
                .read_graph_view(graph, selected_manager_set)
                .unwrap_or_default();
            if set.len() > 1 && set.contains(&lead) {
                model.mark(lead, &set);
            }
        }
        let requests = object_manager_contents(
            ui,
            &tree,
            model.as_ref(),
            spec.as_ref(),
            settings,
            &mut self.drag_live,
            actions,
        );
        if let Some(graph) = graph {
            self.run_object_manager_requests(ctx, graph, requests, actions, window);
        }
    }

    /// Runs the gestures the panel returned. `window` is the detached window that
    /// painted them: while a dialog is open in the main window only a selection
    /// goes through, the rest is refused with the band of that window (#471).
    pub(super) fn run_object_manager_requests(
        &mut self,
        ctx: &egui::Context,
        graph: NodeId,
        requests: Vec<ObjectManagerRequest>,
        actions: &mut Vec<Action>,
        window: Option<egui::ViewportId>,
    ) {
        let dialog = window.and(self.state.open_dialog());
        let mut refused = None;
        for request in requests {
            match dialog {
                Some(open) if !matches!(request, ObjectManagerRequest::Select(_)) => {
                    refused = Some(open);
                }
                _ => self.run_object_manager_request(ctx, graph, request, actions),
            }
        }
        if let (Some(viewport), Some(open)) = (window, refused) {
            self.refuse_in_window(ctx, viewport, open);
        }
    }

    /// The tree and the Graph menu share the same view gestures and Action.
    pub(super) fn run_object_manager_request(
        &mut self,
        ctx: &egui::Context,
        graph: NodeId,
        request: ObjectManagerRequest,
        actions: &mut Vec<Action>,
    ) {
        let tree = self.state.tree().clone();
        self.with_graph_view(graph, |view| {
            apply_object_request(ctx, view, &tree, graph, request, actions)
        });
        ctx.request_repaint();
    }
}

/// The rows of the kind of `target`, in the order the Object Manager lists
/// them: curves in slot order, texts then shapes, groups in slot order, or the
/// linked texts of the whole graph (the order a Shift range runs through).
fn reading_order(
    spec: &stokesforge_plot::PlotSpec,
    target: stokesforge_render_egui::ObjectRef,
) -> Vec<stokesforge_render_egui::ObjectRef> {
    use stokesforge_plot::{AnnotationRef, SeriesGroupRef, ShapeRef};
    use stokesforge_render_egui::{ObjectRef, SelectionKind};
    if target.kind() == SelectionKind::LinkedText {
        return std::iter::once(stokesforge_plot::TextTarget::Title)
            .chain((0..spec.panels.len()).flat_map(|panel| linked_texts(spec, panel)))
            .map(ObjectRef::Text)
            .collect();
    }
    let Some((at, panel)) = target
        .panel()
        .and_then(|at| Some((at, spec.panels.get(at)?)))
    else {
        return Vec::new();
    };
    match target.kind() {
        SelectionKind::Curve => panel
            .slots()
            .into_iter()
            .flat_map(|slot| match slot {
                stokesforge_plot::SeriesSlot::Single(i) => vec![i],
                stokesforge_plot::SeriesSlot::Group { members, .. } => members,
            })
            .map(|index| ObjectRef::Series(stokesforge_plot::SeriesRef::new(at, index)))
            .collect(),
        SelectionKind::FreeObject => (0..panel.annotations.len())
            .map(|index| ObjectRef::Annotation(AnnotationRef { panel: at, index }))
            .chain(
                (0..panel.shapes.len())
                    .map(|index| ObjectRef::Shape(ShapeRef { panel: at, index })),
            )
            .collect(),
        SelectionKind::SeriesGroup => stokesforge_app_state::object_drag::group_order(panel)
            .into_iter()
            .map(|id| ObjectRef::Group(SeriesGroupRef::new(at, id)))
            .collect(),
        SelectionKind::LinkedText => Vec::new(),
    }
}

/// A click on a row of a multi-selectable kind with a modifier, or a right click
/// (#705). The selection changes by the shared click rule over the rows that
/// can sit in it, in list order; Ctrl toggles as a Ctrl+click on the figure
/// does. A selection that cannot take the object is replaced by the object
/// alone.
pub(super) fn select_by_click(
    view: &mut GraphView,
    target: stokesforge_render_egui::ObjectRef,
    click: stokesforge_app_state::click_select::Click,
    spec: &stokesforge_plot::PlotSpec,
) {
    use stokesforge_app_state::click_select::{apply, ClickState};
    let set = view.selected_object_set();
    let same_kind = set
        .iter()
        .all(|o| stokesforge_render_egui::same_selection(*o, target));
    if !same_kind || set.is_empty() {
        replace_selection(view, target, spec);
        return;
    }
    if click.command && !click.shift && !click.secondary {
        view.toggle_object(target, spec);
        return;
    }
    let order = reading_order(spec, target);
    let anchor = view
        .selected_anchor()
        .filter(|a| stokesforge_render_egui::same_selection(*a, target));
    let mut state = ClickState {
        selection: set.iter().copied().collect(),
        anchor,
        lead: None,
        added: set.clone(),
    };
    apply(&mut state, &order, target, click);
    if state.selection == set.iter().copied().collect() {
        // A right click inside the set keeps it and makes the object clicked the
        // lead: Properties and Rename then act on it (#705).
        if click.secondary && set.contains(&target) {
            view.select_object_set(target, &set, anchor, spec);
        }
        return;
    }
    let mut chosen: Vec<_> = state.selection.into_iter().collect();
    chosen.sort_by_key(|o| o.sort_key());
    if chosen.contains(&target) {
        view.select_object_set(target, &chosen, state.anchor, spec);
    } else if let Some(lead) = chosen.first().copied() {
        view.select_object_set(lead, &chosen, state.anchor, spec);
    }
}

/// The selection becomes `target` alone.
fn replace_selection(
    view: &mut GraphView,
    target: stokesforge_render_egui::ObjectRef,
    spec: &stokesforge_plot::PlotSpec,
) {
    select_manager_target(view, Some(target_of(target)), spec);
}

/// Runs an object request on the graph view: the same for the panel,
/// Graph › Selection and the right click in the figure (#152).
pub(super) fn apply_object_request(
    ctx: &egui::Context,
    view: &mut GraphView,
    tree: &Tree,
    graph: NodeId,
    request: ObjectManagerRequest,
    actions: &mut Vec<Action>,
) {
    let Some(spec) = stokesforge_core::compose::current_plot_spec(tree, graph) else {
        return;
    };
    match request {
        ObjectManagerRequest::MoveWithData(target, move_with_data) => {
            actions.push(Action::SetMoveWithData {
                graph,
                targets: set_targets(&selected_manager_set(view), target),
                move_with_data,
                transforms: view.layer_transforms(),
            });
        }
        ObjectManagerRequest::Select(target) => {
            // The click may be the first of a double-click: keep the set it
            // replaces for `OpenSeries` and Properties (#705).
            if let Some(object) = object_ref_of(target) {
                view.remember_object_set_before_click(object, ctx);
            }
            select_manager_target(view, Some(target), &spec);
            // A click on a layer, group or axes header, or on an axis row, leaves
            // nothing selected in the figure: Delete, Enter, F2 and Ctrl+arrows
            // no longer act on the object selected before (#726, #737). With
            // nothing selected it changes nothing, the active tool included.
            if matches!(target, T::Panel(_) | T::Group(_) | T::Axes(_) | T::Axis(_))
                && selected_manager_target(view).is_some()
            {
                view.select_annotation(None, &spec);
            }
        }
        ObjectManagerRequest::OpenSeries(series) => {
            view.restore_set_before_click(series, ctx, &spec);
            apply_object_request(
                ctx,
                view,
                tree,
                graph,
                ObjectManagerRequest::Properties(T::Series(series)),
                actions,
            );
        }
        ObjectManagerRequest::SelectSet(target, click) => {
            if let Some(object) = object_ref_of(target) {
                // The curve joins or replaces the objects: the header chosen
                // before is forgotten (#737).
                view.choose_tree_node(None);
                select_by_click(view, object, click, &spec)
            }
        }
        ObjectManagerRequest::Analysis(target, category) => {
            actions.push(Action::OpenGraphAnalysis {
                preset: super::analysis_menu::published_category_preset(ctx, category),
                graph,
                series: match target {
                    T::Series(series) => {
                        let curves = series_targets(&view.selected_series_set(), series);
                        if curves.len() > 1 {
                            analysis_sources_of(&spec, &curves)
                        } else {
                            analysis_sources(&spec, target)
                        }
                    }
                    T::SeriesGroup(group) => {
                        let groups = group_targets(&selected_manager_set(view), group);
                        if groups.len() > 1 {
                            analysis_sources_of_groups(&spec, &groups)
                        } else {
                            analysis_sources(&spec, target)
                        }
                    }
                    _ => analysis_sources(&spec, target),
                },
                spec: Box::new(view.framed_spec(&spec)),
            });
        }
        ObjectManagerRequest::Rename(series) => {
            open_series_name_editor(ctx, view, tree, graph, series)
        }
        ObjectManagerRequest::RenameGroup(group) => {
            open_group_name_editor(ctx, &spec, graph, group)
        }
        ObjectManagerRequest::EditText(ContextText::Title(target)) => {
            open_text_editor(ctx, view, tree, graph, target)
        }
        ObjectManagerRequest::EditText(ContextText::LegendEntry { legend, curve }) => {
            open_legend_entry_editor(ctx, view, tree, graph, legend, curve)
        }
        ObjectManagerRequest::Properties(target) => {
            // Inside a selection of its kind the set is kept, the object becomes
            // its lead: the window opens on it (and lists the set, for curves).
            // The first click of a double-click replaced the set: it comes back.
            match object_ref_of(target) {
                Some(object) => {
                    view.restore_object_set_before_click(object, ctx, &spec);
                    select_by_click(
                        view,
                        object,
                        stokesforge_app_state::click_select::Click {
                            secondary: true,
                            ..Default::default()
                        },
                        &spec,
                    )
                }
                None => select_manager_target(view, Some(target), &spec),
            }
            match target {
                T::Annotation(t) => open_annotation_editor(ctx, view, tree, graph, t),
                T::Shape(t) => open_shape_properties(ctx, view, &spec, t),
                _ => actions.push(Action::OpenObjectProperties { graph, target }),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;
    use stokesforge_core::Project;
    use stokesforge_plot::{
        AnnotationRef, AnnotationSpec, PanelSpec, Panels, PlotSpec, SeriesRef, SeriesSpec,
        ShapeKind, ShapeRef, ShapeSpec, TextTarget,
    };
    use stokesforge_ui_testkit::frame_of;

    use stokesforge_app_state::object_manager::VisibilityTarget as T;

    #[test]
    fn group_analysis_keeps_its_members_and_the_view_spec() {
        let (project, graph, mut spec, _) = three_series();
        spec.panels.get_mut(0).unwrap().series[0].group = Some(7);
        spec.panels.get_mut(0).unwrap().series[2].group = Some(7);
        let target = T::SeriesGroup(stokesforge_plot::SeriesGroupRef::new(0, 7));
        let sources = analysis_sources(&spec, target);
        assert_eq!(sources, vec![SeriesRef::new(0, 0), SeriesRef::new(0, 2)]);
        let ctx = egui::Context::default();
        let mut view = GraphView::default();
        let mut actions = Vec::new();
        apply_object_request(
            &ctx,
            &mut view,
            project.tree(),
            graph,
            ObjectManagerRequest::Analysis(
                T::Series(SeriesRef::new(0, 0)),
                stokesforge_app_state::analysis::Category::DataManipulation,
            ),
            &mut actions,
        );
        assert!(
            matches!(actions.as_slice(), [Action::OpenGraphAnalysis { graph: g, series, spec: s, .. }]
            if *g == graph && series == &[SeriesRef::new(0, 0)] && **s == view.framed_spec(&stokesforge_core::compose::current_plot_spec(project.tree(), graph).unwrap()))
        );
        spec.panels.get_mut(0).unwrap().series[2].row = Some(0);
        assert!(
            analysis_sources(&spec, target).is_empty(),
            "a group mixing columns and rows is not analyzed in one go"
        );
        spec.panels.get_mut(0).unwrap().series[0].row = Some(1);
        assert_eq!(
            analysis_sources(&spec, target),
            vec![SeriesRef::new(0, 0), SeriesRef::new(0, 2)],
            "a group of rows is analyzed through its transposed sheet (#253)"
        );
        assert_eq!(
            analysis_sources(&spec, T::Series(SeriesRef::new(0, 0))),
            vec![SeriesRef::new(0, 0)],
            "a row curve is analyzable"
        );
    }

    /// #398: the layer menu offers Bring to Front / Send to Back in Free only,
    /// never on the grid, and greys the one that does nothing out.
    #[test]
    fn the_layer_menu_offers_stacking_only_in_free_placement() {
        use egui_kittest::kittest::Queryable;
        use stokesforge_plot::{FreeFrame, LayerPlacement};
        let cell = |column: usize| PanelSpec {
            free_frame: Some(FreeFrame {
                left: column as f64 * 100.0,
                top: 0.0,
                width: 200.0,
                height: 150.0,
                stack: 0,
            }),
            ..PanelSpec::at(0, column)
        };
        let grid = PlotSpec::default().with_panels(Panels::new([cell(0), cell(1)]));
        let free = PlotSpec {
            layer_placement: LayerPlacement::Free,
            ..grid.clone()
        };
        let menu = |spec: PlotSpec| {
            let mut harness = egui_kittest::Harness::builder()
                .with_size(egui::vec2(500.0, 400.0))
                .build_ui_state(
                    |ui, spec: &mut PlotSpec| {
                        let mut actions = Vec::new();
                        let mut requests = Vec::new();
                        object_node_menu(
                            ui,
                            MenuSurface::ObjectManager,
                            NodeId::from_raw(1),
                            T::Panel(0),
                            &[],
                            spec,
                            Shown::BASE,
                            &mut actions,
                            &mut requests,
                        );
                    },
                    spec,
                );
            harness
                .ctx
                .set_fonts(stokesforge_render_egui::font_definitions());
            stokesforge_widgets::theme::install(&harness.ctx);
            harness.run();
            harness
        };
        let on_grid = menu(grid);
        assert!(on_grid.query_by_label("Bring to Front").is_none());
        assert!(on_grid.query_by_label("Send to Back").is_none());
        let in_free = menu(free);
        assert!(in_free.query_by_label("Bring to Front").is_some());
        assert!(in_free.query_by_label("Send to Back").is_some());
    }

    /// A graph of three series ("First", "Second", "Last"), the first selected,
    /// and its Object Manager tree.
    fn three_series() -> (
        Project,
        NodeId,
        PlotSpec,
        stokesforge_app_state::object_manager::ObjectTree,
    ) {
        let mut project = Project::new("Objects").unwrap();
        let root = project.root();
        let mut panel = PanelSpec::default();
        for name in ["First", "Second", "Last"] {
            let mut series = SeriesSpec::new(NodeId::from_raw(900));
            series.name = name.into();
            panel.series.push(series);
        }
        let spec = PlotSpec::default().with_panels(panel);
        let graph = project.add_graph(root, None, spec.clone()).unwrap();
        let model = stokesforge_app_state::object_manager::object_tree(
            project.tree(),
            graph,
            Some(SeriesRef::new(0, 0)),
        )
        .unwrap();
        (project, graph, spec, model)
    }

    /// A frame of the Object Manager on a 600 × 500 screen: the output, the
    /// actions and the requests of the frame.
    fn image(
        ctx: &egui::Context,
        tree: &Tree,
        model: Option<&stokesforge_app_state::object_manager::ObjectTree>,
        spec: Option<&PlotSpec>,
        events: Vec<egui::Event>,
    ) -> (egui::FullOutput, Vec<Action>, Vec<ObjectManagerRequest>) {
        image_with(
            ctx,
            tree,
            model,
            spec,
            ObjectManagerSettings::default(),
            events,
        )
    }

    /// [`image`] with the "Objects" group unfolded: its texts and shapes have rows.
    fn image_open(
        ctx: &egui::Context,
        tree: &Tree,
        model: Option<&stokesforge_app_state::object_manager::ObjectTree>,
        spec: Option<&PlotSpec>,
        events: Vec<egui::Event>,
    ) -> (egui::FullOutput, Vec<Action>, Vec<ObjectManagerRequest>) {
        let settings = ObjectManagerSettings {
            objects_open: true,
            ..Default::default()
        };
        image_with(ctx, tree, model, spec, settings, events)
    }

    fn image_with(
        ctx: &egui::Context,
        tree: &Tree,
        model: Option<&stokesforge_app_state::object_manager::ObjectTree>,
        spec: Option<&PlotSpec>,
        settings: ObjectManagerSettings,
        events: Vec<egui::Event>,
    ) -> (egui::FullOutput, Vec<Action>, Vec<ObjectManagerRequest>) {
        let mut actions = Vec::new();
        let mut requests = Vec::new();
        let output = frame_of(ctx, egui::vec2(600.0, 500.0), events, |ui| {
            requests =
                object_manager_contents(ui, tree, model, spec, settings, &mut None, &mut actions);
        });
        (output, actions, requests)
    }

    fn text_center(output: &egui::FullOutput, text: &str) -> egui::Pos2 {
        output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(shape) if shape.galley.text() == text => {
                    Some(shape.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("text missing: {text}"))
    }

    fn pointer(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// Drives a real click on a painted surface, without calling the menu
    /// directly: root popups and submenus take part in the gesture.
    fn click_menu(
        paint: &impl Fn(Vec<egui::Event>) -> (egui::FullOutput, Vec<Action>, Vec<ObjectManagerRequest>),
        pos: egui::Pos2,
        button: egui::PointerButton,
    ) -> (egui::FullOutput, Vec<Action>, Vec<ObjectManagerRequest>) {
        paint(vec![egui::Event::PointerMoved(pos)]);
        paint(vec![egui::Event::PointerButton {
            pos,
            button,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }]);
        paint(vec![egui::Event::PointerButton {
            pos,
            button,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }])
    }

    #[test]
    fn right_click_on_the_display_background_toggles_the_filters_and_keeps_menus_open() {
        use stokesforge_ui_testkit::painted;
        let (project, _, spec, model) = three_series();
        let ctx = stokesforge_ui_testkit::context();
        ctx.all_styles_mut(|style| style.animation_time = 0.0);
        let paint = |events| image(&ctx, project.tree(), Some(&model), Some(&spec), events);
        paint(Vec::new());
        paint(Vec::new());
        click_menu(
            &paint,
            egui::pos2(300.0, 300.0),
            egui::PointerButton::Secondary,
        );
        let output = paint(Vec::new()).0;
        assert!(
            painted(&output, &tr!("object-manager-show-axes")),
            "the settings are at the first level, without a wrapper"
        );
        assert!(painted(&output, &tr!("object-manager-reset")));
        {
            let key = tr!("object-manager-show-axes");
            let expected = Action::SetObjectManagerShowScales(true);
            let output = paint(Vec::new()).0;
            let (_, actions, requests) = click_menu(
                &paint,
                text_center(&output, &key),
                egui::PointerButton::Primary,
            );
            assert_eq!(actions, vec![expected]);
            assert!(requests.is_empty());
            assert!(egui::Popup::is_any_open(&ctx));
            let output = paint(Vec::new()).0;
            assert!(
                painted(&output, &tr!("object-manager-reset")),
                "the root menu stays open"
            );
            assert!(painted(&output, &tr!("object-manager-show-axes")));
            assert!(painted(&output, &tr!("object-manager-show-axes")));
        }
    }

    /// The background settings stay available without a graph; the five
    /// toggles keep their chain open, while Reset closes it.
    #[test]
    fn right_click_without_a_graph_sets_the_five_defaults_then_resets() {
        use stokesforge_ui_testkit::painted;
        let project = Project::new("Settings").unwrap();
        let settings = ObjectManagerSettings::default();
        let ctx = stokesforge_ui_testkit::context();
        ctx.all_styles_mut(|style| style.animation_time = 0.0);
        let paint = |events| image(&ctx, project.tree(), None, None, events);
        paint(Vec::new());
        paint(Vec::new());
        click_menu(
            &paint,
            egui::pos2(200.0, 150.0),
            egui::PointerButton::Secondary,
        );
        let output = paint(Vec::new()).0;
        click_menu(
            &paint,
            text_center(&output, &tr!("object-manager-default-expansion")),
            egui::PointerButton::Primary,
        );
        paint(Vec::new());
        for (group, label) in [
            (
                ObjectManagerGroup::Layers,
                tr!("object-manager-expand-layers"),
            ),
            (
                ObjectManagerGroup::Plots,
                tr!("object-manager-expand-plots"),
            ),
            (ObjectManagerGroup::Axes, tr!("object-manager-axes")),
            (ObjectManagerGroup::Titles, tr!("object-manager-titles")),
            (ObjectManagerGroup::Objects, tr!("object-manager-objects")),
        ] {
            let output = paint(Vec::new()).0;
            let (_, actions, requests) = click_menu(
                &paint,
                text_center(&output, &label),
                egui::PointerButton::Primary,
            );
            assert_eq!(
                actions,
                vec![Action::SetObjectManagerGroupOpen {
                    group,
                    open: !settings.group_open(group)
                }]
            );
            assert!(requests.is_empty());
            let output = paint(Vec::new()).0;
            assert!(egui::Popup::is_any_open(&ctx));
            assert!(painted(&output, &tr!("object-manager-show-axes")));
            assert!(painted(&output, &tr!("object-manager-default-expansion")));
            assert!(painted(&output, &label));
        }
        let output = paint(Vec::new()).0;
        let (_, actions, requests) = click_menu(
            &paint,
            text_center(&output, &tr!("object-manager-reset")),
            egui::PointerButton::Primary,
        );
        assert_eq!(actions, vec![Action::ResetObjectManagerSettings]);
        assert!(requests.is_empty());
        paint(Vec::new());
        assert!(!egui::Popup::is_any_open(&ctx));
        let output = paint(Vec::new()).0;
        assert!(!painted(&output, &tr!("object-manager-reset")));
    }

    #[test]
    fn right_click_on_a_series_grays_the_extremes_and_closes_after_a_move() {
        use stokesforge_ui_testkit::{painted, text_exact, texts};
        for (row, source, disabled, enabled, up) in [
            (
                "First",
                SeriesRef::new(0, 0),
                tr!("action-move-series-up"),
                tr!("action-move-series-down"),
                false,
            ),
            (
                "Last",
                SeriesRef::new(0, 2),
                tr!("action-move-series-down"),
                tr!("action-move-series-up"),
                true,
            ),
        ] {
            let (project, graph, spec, model) = three_series();
            let ctx = stokesforge_ui_testkit::context();
            ctx.all_styles_mut(|style| style.animation_time = 0.0);
            let paint = |events| image(&ctx, project.tree(), Some(&model), Some(&spec), events);
            paint(Vec::new());
            let output = paint(Vec::new()).0;
            let (_, actions, requests) = click_menu(
                &paint,
                text_center(&output, row),
                egui::PointerButton::Secondary,
            );
            assert!(actions.is_empty());
            assert!(requests.iter().any(|request| matches!(request,
                ObjectManagerRequest::Select(T::Series(series)) if *series == source)));
            let output = paint(Vec::new()).0;
            assert!(
                painted(&output, &enabled) && painted(&output, &disabled),
                "the moves are flat, without an Order submenu"
            );
            let labels = texts(&output.shapes);
            assert_ne!(
                text_exact(&labels, &disabled).color,
                text_exact(&labels, &enabled).color,
                "the extreme is grayed out"
            );
            let (_, actions, requests) = click_menu(
                &paint,
                text_center(&output, &disabled),
                egui::PointerButton::Primary,
            );
            assert!(
                actions.is_empty() && requests.is_empty(),
                "the forbidden move produces nothing"
            );
            assert!(
                egui::Popup::is_any_open(&ctx),
                "a click on a grayed-out item leaves the menu open (#764)"
            );
            let output = paint(Vec::new()).0;
            let (_, actions, requests) = click_menu(
                &paint,
                text_center(&output, &enabled),
                egui::PointerButton::Primary,
            );
            assert_eq!(
                actions,
                vec![Action::MoveSeries {
                    graph,
                    series: source,
                    up
                }]
            );
            assert!(requests.is_empty());
            paint(Vec::new());
            assert!(
                !egui::Popup::is_any_open(&ctx),
                "the whole menu chain is closed"
            );
            let output = paint(Vec::new()).0;
            assert!(!painted(&output, &enabled));
        }
    }

    fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }
    /// Groups have independent identities; collapsing the series leaves the
    /// layer's axes and objects in place, and the other way round.
    #[test]
    fn collapsing_a_group_preserves_the_other_tree_sections() {
        let mut project = Project::new("Objects").unwrap();
        let mut spec = PlotSpec::empty("Global title");
        let panel = spec.panels.get_mut(0).unwrap();
        let mut series = SeriesSpec::new(NodeId::from_raw(900));
        series.name = "Curve".into();
        panel.series.push(series);
        panel
            .annotations
            .push(AnnotationSpec::new("Free note", 0.0, 0.0));
        let graph = project
            .add_graph(project.root(), None, spec.clone())
            .unwrap();
        let model = stokesforge_app_state::object_manager::object_tree_with_selection(
            project.tree(),
            graph,
            None,
            stokesforge_app_state::object_manager::Shown {
                scales: true,
                ..stokesforge_app_state::object_manager::Shown::BASE
            },
        )
        .unwrap();
        let ctx = egui::Context::default();
        stokesforge_widgets::theme::install(&ctx);
        egui_extras::install_image_loaders(&ctx);
        ctx.all_styles_mut(|style| style.animation_time = 0.0);
        let paint = |events| image(&ctx, project.tree(), Some(&model), Some(&spec), events);
        let labels = |output: &egui::FullOutput| {
            output
                .shapes
                .iter()
                .filter_map(|painted| match &painted.shape {
                    egui::Shape::Text(text) if !text.galley.text().is_empty() => {
                        Some(text.galley.text().to_string())
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let toggle = |output: &egui::FullOutput, label: &str| {
            let center = text_center(output, label);
            output
                .shapes
                .iter()
                .find_map(|painted| match &painted.shape {
                    egui::Shape::Path(path) if path.closed && path.points.len() == 3 => {
                        let rect = egui::Rect::from_points(&path.points);
                        ((rect.center().y - center.y).abs() < 4.0 && rect.right() < center.x)
                            .then_some(rect.center())
                    }
                    _ => None,
                })
                .expect("collapse arrow painted on the header")
        };
        paint(Vec::new());
        let (output, actions, requests) = paint(Vec::new());
        assert!(actions.is_empty() && requests.is_empty());
        // No row for the graph itself (#760).
        let mut expected = vec![
            tr!("object-manager-layer", index = 1),
            tr!("object-manager-group"),
            "Curve".into(),
            tr!("object-manager-axes"),
        ];
        for axis in &model.layers[0].axes {
            assert!(
                !labels(&output).contains(&axis.label),
                "the axes are collapsed by default"
            );
        }
        assert!(!model.layers[0].objects.is_empty());
        expected.push(tr!("object-manager-objects"));
        assert_eq!(
            labels(&output),
            expected,
            "the sections follow the graph order, \"Objects\" collapsed by default"
        );

        let click_toggle = |output: &egui::FullOutput, label: &str| {
            let pos = toggle(output, label);
            for events in [
                vec![egui::Event::PointerMoved(pos)],
                vec![pointer(pos, true)],
                vec![pointer(pos, false)],
            ] {
                let (_, actions, requests) = paint(events);
                assert!(
                    actions.is_empty() && requests.is_empty(),
                    "collapsing is not a model mutation"
                );
            }
            paint(Vec::new()).0
        };
        let collapsed = click_toggle(&output, &tr!("object-manager-group"));
        let texts = labels(&collapsed);
        assert!(!texts.iter().any(|text| text == "Curve"));
        assert!(texts.contains(&tr!("object-manager-objects")));
        for axis in &model.layers[0].axes {
            assert!(
                !texts.contains(&axis.label),
                "collapsing the plots group does not expand the axes"
            );
        }
        let expanded = click_toggle(&collapsed, &tr!("object-manager-group"));
        assert!(labels(&expanded).iter().any(|text| text == "Curve"));
        let with_axes = click_toggle(&expanded, &tr!("object-manager-axes"));
        let texts = labels(&with_axes);
        assert!(texts.iter().any(|text| text == "Curve"));
        assert!(texts.contains(&tr!("object-manager-objects")));
        for axis in &model.layers[0].axes {
            assert!(
                texts.contains(&axis.label),
                "witness: a click on \"Axes\" expands the scales"
            );
        }
        let collapsed = click_toggle(&with_axes, &tr!("object-manager-axes"));
        let texts = labels(&collapsed);
        assert!(texts.iter().any(|text| text == "Curve"));
        for axis in &model.layers[0].axes {
            assert!(
                !texts.contains(&axis.label),
                "a second click collapses the axes, and only them"
            );
        }
    }

    /// Each family has a painted witness; changing the default must change a
    /// new context, without replacing the states of the groups already seen.
    #[test]
    fn the_initial_settings_change_each_new_group_and_preserve_the_groups_already_seen() {
        use stokesforge_ui_testkit::painted;
        let mut project = Project::new("Settings").unwrap();
        let mut spec = PlotSpec::empty("Title");
        spec.title = "Global text".into();
        let panel = spec.panels.get_mut(0).unwrap();
        let mut series = SeriesSpec::new(NodeId::from_raw(900));
        series.name = "Witness curve".into();
        panel.title = "Local title".into();
        panel.series.push(series);
        panel
            .annotations
            .push(AnnotationSpec::new("Local text", 0.0, 0.0));
        let graph = project
            .add_graph(project.root(), None, spec.clone())
            .unwrap();
        let settings = ObjectManagerSettings {
            show_scales: true,
            ..Default::default()
        };
        let model = stokesforge_app_state::object_manager::object_tree_with_selection(
            project.tree(),
            graph,
            None,
            stokesforge_app_state::object_manager::Shown {
                scales: true,
                titles: true,
                objects: true,
            },
        )
        .unwrap();
        let paint = |ctx: &egui::Context, settings| {
            let mut actions = Vec::new();
            let output = frame_of(ctx, egui::vec2(800.0, 700.0), Vec::new(), |ui| {
                let requests = object_manager_contents(
                    ui,
                    project.tree(),
                    Some(&model),
                    Some(&spec),
                    settings,
                    &mut None,
                    &mut actions,
                );
                assert!(requests.is_empty());
            });
            assert!(
                actions.is_empty(),
                "a view default does not mutate the model"
            );
            output
        };
        for (group, witness) in [
            (ObjectManagerGroup::Layers, tr!("object-manager-group")),
            (ObjectManagerGroup::Plots, "Witness curve".into()),
            (
                ObjectManagerGroup::Axes,
                model.layers[0].axes[0].label.clone(),
            ),
            (
                ObjectManagerGroup::Titles,
                tr!("object-manager-layer-title"),
            ),
            (ObjectManagerGroup::Objects, "Local text".into()),
        ] {
            let ctx = stokesforge_ui_testkit::context();
            ctx.all_styles_mut(|style| style.animation_time = 0.0);
            paint(&ctx, settings);
            let baseline = paint(&ctx, settings);
            if group == ObjectManagerGroup::Titles {
                assert!(
                    !painted(&baseline, &tr!("object-manager-layer-title")),
                    "\"Titles and Legend\" is collapsed at first sight"
                );
                assert!(painted(&baseline, &tr!("object-manager-graph-title")));
                assert!(painted(&baseline, &tr!("object-manager-titles")));
            }
            let expected = settings.group_open(group);
            assert_eq!(
                painted(&baseline, &witness),
                expected,
                "default witness {group:?}"
            );
            let mut changed = settings;
            changed.set_group_open(group, !expected);
            paint(&ctx, changed);
            assert_eq!(
                painted(&paint(&ctx, changed), &witness),
                expected,
                "the group already seen keeps its state {group:?}"
            );
            let fresh = stokesforge_ui_testkit::context();
            fresh.all_styles_mut(|style| style.animation_time = 0.0);
            paint(&fresh, changed);
            let output = paint(&fresh, changed);
            assert_eq!(
                painted(&output, &witness),
                !expected,
                "the new group reads the setting {group:?}"
            );
            // Reset gives back the defaults without changing the groups seen.
            paint(&fresh, ObjectManagerSettings::default());
            assert_eq!(
                painted(&paint(&fresh, ObjectManagerSettings::default()), &witness),
                !expected
            );
        }
    }

    /// F2 renames and Ctrl+↓ moves down the selected series (keyboard, no drag).
    #[test]
    fn f2_and_ctrl_arrow_act_on_the_selected_series() {
        let (project, _graph, spec, model) = three_series();
        let ctx = egui::Context::default();
        stokesforge_widgets::theme::install(&ctx);
        let image = |events| image(&ctx, project.tree(), Some(&model), Some(&spec), events);
        image(Vec::new());
        let (output, _, _) = image(Vec::new());
        // A click on the row gives the panel keyboard focus.
        let on = text_center(&output, "First");
        image(vec![egui::Event::PointerMoved(on)]);
        image(vec![pointer(on, true)]);
        image(vec![pointer(on, false)]);
        let (_, actions, requests) = image(vec![key(egui::Key::F2, egui::Modifiers::NONE)]);
        assert!(actions.is_empty());
        assert!(requests.iter().any(|r| matches!(
            r,
            ObjectManagerRequest::Rename(SeriesRef { panel: 0, index: 0 })
        )));
        let (_, actions, _) = image(vec![key(egui::Key::ArrowDown, egui::Modifiers::CTRL)]);
        assert!(matches!(
            actions.as_slice(),
            [Action::MoveSeries {
                series: SeriesRef { panel: 0, index: 0 },
                up: false,
                ..
            }]
        ));
    }

    /// A live Object Manager: the spec and its tree do not change (the model is
    /// written only on release), the actions accumulate.
    struct Bench {
        project: Project,
        model: stokesforge_app_state::object_manager::ObjectTree,
        spec: PlotSpec,
        settings: ObjectManagerSettings,
        drag: Option<object_dnd::Live>,
        actions: Vec<Action>,
        /// Foreign reorderable rows painted under the Object Manager (like
        /// Preferences), 0 for none.
        foreign: usize,
        /// Every request the Object Manager asked for, in order.
        requests: Vec<ObjectManagerRequest>,
    }

    type Fixture = (
        Project,
        NodeId,
        PlotSpec,
        stokesforge_app_state::object_manager::ObjectTree,
    );

    fn bench(fixture: Fixture) -> egui_kittest::Harness<'static, Bench> {
        bench_with(fixture, ObjectManagerSettings::default())
    }

    fn bench_with(
        fixture: Fixture,
        settings: ObjectManagerSettings,
    ) -> egui_kittest::Harness<'static, Bench> {
        bench_with_dt(fixture, settings, 0.25)
    }

    /// [`bench_with`] with `step_dt` seconds per frame: a double-click needs
    /// frames shorter than egui's double-click delay.
    fn bench_with_dt(
        (project, _graph, spec, model): Fixture,
        settings: ObjectManagerSettings,
        step_dt: f32,
    ) -> egui_kittest::Harness<'static, Bench> {
        let mut harness = egui_kittest::Harness::builder()
            .with_step_dt(step_dt)
            .with_size(egui::vec2(420.0, 420.0))
            .build_ui_state(
                |ui, bench: &mut Bench| {
                    object_dnd::forget_abandoned(ui.ctx(), &mut bench.drag);
                    let paint = |ui: &mut egui::Ui, bench: &mut Bench| {
                        let requests = object_manager_contents(
                            ui,
                            bench.project.tree(),
                            Some(&bench.model),
                            Some(&bench.spec),
                            bench.settings,
                            &mut bench.drag,
                            &mut bench.actions,
                        );
                        bench.requests.extend(requests);
                    };
                    if bench.foreign == 0 {
                        paint(ui, bench);
                        return;
                    }
                    ui.allocate_ui(egui::vec2(400.0, 250.0), |ui| paint(ui, bench));
                    for index in 0..bench.foreign {
                        stokesforge_widgets::reorder_list::reorder_row(
                            ui,
                            egui::Id::new(("foreign-row", index)),
                            format!("foreign-grip-{index}"),
                            "drag",
                            |ui| {
                                ui.label(format!("Foreign {index}"));
                            },
                        );
                    }
                },
                Bench {
                    project,
                    model,
                    spec,
                    settings,
                    drag: None,
                    actions: Vec::new(),
                    foreign: 0,
                    requests: Vec::new(),
                },
            );
        harness
            .ctx
            .set_fonts(stokesforge_render_egui::font_definitions());
        stokesforge_widgets::theme::install(&harness.ctx);
        harness.run();
        harness
    }

    /// A row's grab area (its label), by name.
    fn handle(harness: &egui_kittest::Harness<'static, Bench>, name: &str) -> egui::Rect {
        harness.get_by_label(name).rect()
    }

    /// Grabs the handle of `name`, takes it to the point `target_of` (over
    /// several frames, like a hand) and releases. The emitted actions are returned.
    fn drag(
        harness: &mut egui_kittest::Harness<'static, Bench>,
        name: &str,
        target_of: impl Fn(&egui_kittest::Harness<'static, Bench>) -> egui::Pos2,
    ) -> Vec<Action> {
        let from = handle(harness, name).center();
        harness.hover_at(from);
        harness.step();
        harness.drag_at(from);
        harness.step();
        harness.hover_at(from + egui::vec2(14.0, 0.0));
        harness.step();
        harness.hover_at(from + egui::vec2(20.0, 0.0));
        harness.step();
        // The target is read once: the list reorders under the pointer.
        let to = target_of(harness);
        for _ in 0..3 {
            harness.hover_at(to);
            harness.step();
        }
        assert!(
            harness.state().actions.is_empty(),
            "the preview does not write the model"
        );
        harness.drop_at(to);
        harness.run();
        std::mem::take(&mut harness.state_mut().actions)
    }

    /// [`drag`] without the release: the pointer stays where the drop would
    /// be, which is returned.
    fn hold(
        harness: &mut egui_kittest::Harness<'static, Bench>,
        name: &str,
        target_of: impl Fn(&egui_kittest::Harness<'static, Bench>) -> egui::Pos2,
    ) -> egui::Pos2 {
        let from = handle(harness, name).center();
        harness.hover_at(from);
        harness.step();
        harness.drag_at(from);
        harness.step();
        harness.hover_at(from + egui::vec2(14.0, 0.0));
        harness.step();
        harness.hover_at(from + egui::vec2(20.0, 0.0));
        harness.step();
        let to = target_of(harness);
        for _ in 0..3 {
            harness.hover_at(to);
            harness.step();
        }
        to
    }

    /// Five curves C0..C4 in one layer.
    fn five_series() -> Fixture {
        let mut project = Project::new("Objects").unwrap();
        let root = project.root();
        let mut panel = PanelSpec::default();
        for name in ["C0", "C1", "C2", "C3", "C4"] {
            let mut series = SeriesSpec::new(NodeId::from_raw(900));
            series.name = name.into();
            panel.series.push(series);
        }
        let spec = PlotSpec::default().with_panels(panel);
        let graph = project.add_graph(root, None, spec.clone()).unwrap();
        let model = stokesforge_app_state::object_manager::object_tree(
            project.tree(),
            graph,
            Some(SeriesRef::new(0, 0)),
        )
        .unwrap();
        (project, graph, spec, model)
    }

    /// The rows among C0..C4 that are painted, in the order they are painted,
    /// the floating one at the place of the pointer.
    fn painted_curves(harness: &egui_kittest::Harness<'static, Bench>) -> Vec<usize> {
        use egui_kittest::kittest::Queryable;
        let mut rows: Vec<(f32, usize)> = (0..5)
            .filter_map(|row| {
                let label = format!("C{row}");
                let y = harness.query_by_label(&label)?.rect().center().y;
                Some((y, row))
            })
            .collect();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        rows.into_iter().map(|(_, row)| row).collect()
    }

    /// Four curves selected, one grabbed (#705): during the drag
    /// only the grabbed row is drawn, floating with "+3", the three others
    /// disappear from the list; on the release the block gathers where the
    /// grabbed row is (one `PlaceSeries`). Witness: the `hidden` skip of
    /// `layer.slots` removed: the three others are still drawn; or the `badge`
    /// of the paint left `None`; or the badge laid out after the row's full-width
    /// content (`paint_badge` placed from the layout): it ends outside the window.
    #[test]
    fn a_block_drag_moves_only_the_grabbed_curve_and_carries_a_badge() {
        use egui_kittest::kittest::Queryable;
        let (project, graph, spec, mut model) = five_series();
        let at = |index| T::Series(SeriesRef::new(0, index));
        model.mark(at(3), &[at(0), at(1), at(2), at(3)]);
        let settings = ObjectManagerSettings::default();
        let mut harness = bench_with((project, graph, spec, model), settings);
        let to = hold(&mut harness, "C3", top_of("C4"));
        assert_eq!(painted_curves(&harness), vec![4, 3]);
        let badge = harness
            .query_by_label(&tr!("object-drag-badge", count = 3))
            .expect("the floating row carries +3")
            .rect();
        // The badge is drawn, not only listed: on the line of the floating
        // row, at the right of its name, and inside the window.
        let name = handle(&harness, "C3");
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(420.0, 420.0));
        assert!(
            badge.left() >= name.right() - 1.0
                && (badge.center().y - name.center().y).abs() <= name.height()
                && screen.contains_rect(badge),
            "badge {badge:?} against the name {name:?} in {screen:?}"
        );
        harness.drop_at(to);
        harness.run();
        let actions = std::mem::take(&mut harness.state_mut().actions);
        assert!(
            matches!(
                actions.as_slice(),
                [Action::PlaceSeries { source, also, group: None, position: 1, .. }]
                    if source.index == 3 && also == &vec![0, 1, 2]
            ),
            "{actions:?}"
        );
    }

    /// Six curves C0..C5 in one layer, the ranges of `grouped` made groups.
    fn six_series(grouped: &[std::ops::Range<usize>]) -> Fixture {
        let mut project = Project::new("Objects").unwrap();
        let root = project.root();
        let mut panel = PanelSpec::default();
        for name in ["C0", "C1", "C2", "C3", "C4", "C5"] {
            let mut series = SeriesSpec::new(NodeId::from_raw(900));
            series.name = name.into();
            panel.series.push(series);
        }
        for range in grouped {
            panel
                .group_series(&range.clone().collect::<Vec<_>>())
                .unwrap();
        }
        let spec = PlotSpec::default().with_panels(panel);
        let graph = project.add_graph(root, None, spec.clone()).unwrap();
        let model = stokesforge_app_state::object_manager::object_tree(
            project.tree(),
            graph,
            Some(SeriesRef::new(0, 0)),
        )
        .unwrap();
        (project, graph, spec, model)
    }

    /// Curves 1, 2, 4 and 6 selected (C0, C1, C3, C5), one grabbed and taken
    /// down the list, over every row, to "End of the list" and released: the
    /// four land together in list order whichever row was grabbed, in a flat
    /// layer and with groups (#705). Witness: the gathering of the release
    /// (`finish_block`) putting the grabbed row first among the block.
    #[test]
    #[allow(clippy::single_range_in_vec_init)]
    fn a_block_dropped_on_the_end_of_the_list_keeps_its_list_order() {
        use egui_kittest::kittest::Queryable;
        let patterns: [&[std::ops::Range<usize>]; 4] = [&[], &[0..6], &[0..3, 3..6], &[1..3, 4..6]];
        for grouped in patterns {
            for grabbed in [1usize, 3] {
                let (project, graph, spec, mut model) = six_series(grouped);
                let at = |index| T::Series(SeriesRef::new(0, index));
                model.mark(at(grabbed), &[at(0), at(1), at(3), at(5)]);
                let mut harness = bench_with(
                    (project, graph, spec.clone(), model),
                    ObjectManagerSettings::default(),
                );
                let name = format!("C{grabbed}");
                let from = handle(&harness, &name).center();
                harness.hover_at(from);
                harness.step();
                harness.drag_at(from);
                harness.step();
                harness.hover_at(from + egui::vec2(14.0, 0.0));
                harness.step();
                harness.hover_at(from + egui::vec2(20.0, 0.0));
                harness.step();
                for row in 0..6 {
                    let label = format!("C{row}");
                    let Some(node) = harness.query_by_label(&label) else {
                        continue;
                    };
                    let rect = node.rect();
                    harness.hover_at(egui::pos2(rect.center().x, rect.top() + 1.0));
                    harness.step();
                }
                let end = handle(&harness, &tr!("object-drag-end"));
                let to = egui::pos2(end.center().x, end.top() + 1.0);
                for _ in 0..3 {
                    harness.hover_at(to);
                    harness.step();
                }
                harness.drop_at(to);
                harness.run();
                let actions = std::mem::take(&mut harness.state_mut().actions);
                let [Action::PlaceSeries {
                    source,
                    also,
                    group,
                    position,
                    ..
                }] = actions.as_slice()
                else {
                    panic!("{grouped:?}, grabbed {grabbed}: {actions:?}");
                };
                let mut placed = spec.panels[0].clone();
                let mut moved = also.clone();
                moved.push(source.index);
                let order = placed
                    .place_series_block(&moved, *group, *position)
                    .unwrap();
                let selected: Vec<usize> = order
                    .into_iter()
                    .filter(|old| [0, 1, 3, 5].contains(old))
                    .collect();
                assert_eq!(
                    selected,
                    [0, 1, 3, 5],
                    "{grouped:?}, grabbed {grabbed}: {actions:?}"
                );
            }
        }
    }

    /// Escape during a block drag (#705, #701): the others come back at their
    /// place, nothing is pushed to the model and the drag slot ends empty, also
    /// when the button is released afterwards. Witness: the `hidden` rows
    /// still skipped once the payload is gone, or the release after Escape
    /// gathering the block.
    #[test]
    fn escape_during_a_block_drag_pushes_nothing_and_empties_the_slot() {
        use egui_kittest::kittest::Queryable;
        let (project, graph, spec, mut model) = five_series();
        let at = |index| T::Series(SeriesRef::new(0, index));
        model.mark(at(3), &[at(0), at(1), at(3)]);
        let mut harness = bench_with(
            (project, graph, spec, model),
            ObjectManagerSettings::default(),
        );
        let to = hold(&mut harness, "C3", top_of("C4"));
        assert!(harness.state().drag.is_some(), "the drag is live");
        assert_eq!(painted_curves(&harness), vec![2, 4, 3]);
        harness.key_press(egui::Key::Escape);
        harness.step();
        harness.drop_at(to);
        harness.run();
        assert!(harness.state().actions.is_empty(), "nothing is pushed");
        assert!(harness.state().drag.is_none(), "the slot is emptied");
        assert_eq!(painted_curves(&harness), vec![0, 1, 2, 3, 4]);
        for count in 1..5 {
            assert!(
                harness
                    .query_by_label(&tr!("object-drag-badge", count = count))
                    .is_none(),
                "no badge"
            );
        }
    }

    /// A curve grabbed alone floats without a badge. Witness: the badge
    /// painted whatever the block (a "+0").
    #[test]
    fn a_single_curve_drag_carries_no_badge() {
        use egui_kittest::kittest::Queryable;
        let (project, graph, spec, mut model) = five_series();
        let at = |index| T::Series(SeriesRef::new(0, index));
        model.mark(at(0), &[at(0), at(1)]);
        let settings = ObjectManagerSettings::default();
        let mut harness = bench_with((project, graph, spec, model), settings);
        hold(&mut harness, "C3", top_of("C4"));
        assert_eq!(painted_curves(&harness), vec![0, 1, 2, 4, 3]);
        for count in 0..5 {
            assert!(
                harness
                    .query_by_label(&tr!("object-drag-badge", count = count))
                    .is_none(),
                "no badge"
            );
        }
    }

    /// The top of the row of `name` (upper half).
    fn top_of(name: &'static str) -> impl Fn(&egui_kittest::Harness<'static, Bench>) -> egui::Pos2 {
        move |harness| {
            let rect = handle(harness, name);
            egui::pos2(rect.center().x, rect.top() + 1.0)
        }
    }

    /// The first frames of a grab on the handle of `name`: hover, press, move.
    fn grab(harness: &mut egui_kittest::Harness<'static, Bench>, name: &str) {
        let from = handle(harness, name).center();
        harness.hover_at(from);
        harness.step();
        harness.drag_at(from);
        harness.step();
        harness.hover_at(from + egui::vec2(14.0, 0.0));
        harness.step();
    }

    /// #705: a double-click on a curve of the selection opens Properties on
    /// it AND keeps the set: the first click of the double-click is a plain
    /// click, which replaces the set, and the double-click puts it back, the
    /// clicked curve leading. Enter does the same without any click. Witness:
    /// `remember_set_before_click` not called by `Select` (or the restore of
    /// `OpenSeries` removed): the set is {Fourth} alone.
    #[test]
    fn a_double_click_on_a_curve_of_the_set_keeps_the_set_for_properties() {
        let mut project = Project::new("Objects").unwrap();
        let root = project.root();
        let mut panel = PanelSpec::default();
        for name in ["First", "Second", "Third", "Fourth"] {
            let mut series = SeriesSpec::new(NodeId::from_raw(900));
            series.name = name.into();
            panel.series.push(series);
        }
        let spec = PlotSpec::default().with_panels(panel);
        let graph = project.add_graph(root, None, spec.clone()).unwrap();
        let model = stokesforge_app_state::object_manager::object_tree(project.tree(), graph, None)
            .unwrap();
        let tree = project.tree().clone();
        let (second, fourth) = (SeriesRef::new(0, 1), SeriesRef::new(0, 3));
        let mut view = GraphView::new();
        let mut harness = bench_with_dt(
            (project, graph, spec.clone(), model),
            ObjectManagerSettings::default(),
            0.02,
        );
        let mut actions = Vec::new();
        view.select_series_set(fourth, &[second], None, &spec);
        // Two clicks in a row on the row: a double-click for egui.
        let at = handle(&harness, "Fourth").center();
        harness.hover_at(at);
        harness.step();
        for _ in 0..2 {
            harness.drag_at(at);
            harness.step();
            harness.drop_at(at);
            harness.step();
        }
        harness.run();
        for request in std::mem::take(&mut harness.state_mut().requests) {
            apply_object_request(&harness.ctx, &mut view, &tree, graph, request, &mut actions);
        }
        assert_eq!(view.selected_series_set(), vec![second, fourth]);
        assert_eq!(
            view.selected_series(),
            Some(fourth),
            "the clicked curve leads"
        );
        assert!(actions.contains(&Action::OpenObjectProperties {
            graph,
            target: T::Series(fourth),
        }));
        // Enter asks for the Properties of the lead, which keeps the set.
        actions.clear();
        apply_object_request(
            &harness.ctx,
            &mut view,
            &tree,
            graph,
            ObjectManagerRequest::Properties(T::Series(fourth)),
            &mut actions,
        );
        assert_eq!(view.selected_series_set(), vec![second, fourth]);
        assert_eq!(actions.len(), 1);
    }

    /// The grab selects the row on its own frame (#705): the drop then keeps
    /// the moved item selected. Witness: remove the `requests.push` of the
    /// series grab.
    #[test]
    fn a_grab_returns_select_on_the_grab_frame() {
        let mut harness = bench(three_series());
        let from = handle(&harness, "First").center();
        harness.hover_at(from);
        harness.step();
        harness.drag_at(from);
        harness.step();
        harness.state_mut().requests.clear();
        // The drag starts with the first move.
        harness.hover_at(from + egui::vec2(14.0, 0.0));
        harness.step();
        assert!(
            harness.state().requests.iter().any(|request| matches!(
                request,
                ObjectManagerRequest::Select(T::Series(target)) if *target == SeriesRef::new(0, 0)
            )),
            "the grab selects the grabbed series"
        );
    }

    /// A grab and a hovered row in the same frame: the preview exists at the
    /// end of that frame, the grab being applied before the end of the frame.
    #[test]
    fn a_grab_is_seen_by_the_end_of_its_own_frame() {
        let mut harness = bench(three_series());
        let from = handle(&harness, "First").center();
        harness.hover_at(from);
        harness.step();
        harness.drag_at(from);
        harness.step();
        assert!(harness.state().drag.is_none(), "nothing grabbed yet");
        harness.hover_at(top_of("Last")(&harness));
        harness.step();
        let live = harness.state().drag.as_ref().expect("the grab is recorded");
        assert!(
            live.preview.is_some(),
            "the hovered row moved the preview on the grab frame"
        );
    }

    /// A state of the series window (no graph) is not the Object Manager's:
    /// the real spec is painted, no end zone, and nothing is pushed on release.
    #[test]
    fn a_series_window_drag_state_does_not_drive_the_object_manager() {
        let mut harness = bench(three_series());
        grab(&mut harness, "First");
        harness.state_mut().drag = Some(object_dnd::Live {
            graph: None,
            block: Default::default(),
            item: DragItem::Series {
                panel: 0,
                origin: 0,
                current: 0,
            },
            preview: None,
            base: None,
            given_up: false,
        });
        let to = handle(&harness, "Last").center();
        for _ in 0..3 {
            harness.hover_at(to);
            harness.step();
        }
        assert!(
            harness.query_by_label(&tr!("object-drag-end")).is_none(),
            "no end zone for another state"
        );
        assert!(
            handle(&harness, "First").top() < handle(&harness, "Last").top(),
            "the real spec is painted"
        );
        harness.drop_at(to);
        harness.run();
        assert!(harness.state().actions.is_empty());
    }

    /// An Object Manager drag abandoned with Escape leaves no trace: a later
    /// row drag elsewhere (Preferences, same payload type) neither repaints
    /// the old preview nor pushes the old placement (#701).
    #[test]
    fn an_escaped_drag_does_not_come_back_with_a_foreign_row_drag() {
        let mut harness = bench(three_series());
        harness.state_mut().foreign = 3;
        harness.run();
        let from = handle(&harness, "First").center();
        harness.hover_at(from);
        harness.step();
        harness.drag_at(from);
        harness.step();
        harness.hover_at(from + egui::vec2(14.0, 0.0));
        harness.step();
        let to = handle(&harness, "Last").center();
        for _ in 0..3 {
            harness.hover_at(to);
            harness.step();
        }
        assert!(
            harness
                .state()
                .drag
                .as_ref()
                .is_some_and(|l| l.preview.is_some()),
            "the preview exists before Escape"
        );
        harness.key_press(egui::Key::Escape);
        harness.step();
        harness.drop_at(to);
        harness.run();
        // A foreign row drag, over several frames.
        let grip = harness.get_by_label("foreign-grip-1").rect().center();
        harness.hover_at(grip);
        harness.step();
        harness.drag_at(grip);
        harness.step();
        for dy in [6.0, 14.0, 22.0] {
            harness.hover_at(grip + egui::vec2(0.0, dy));
            harness.step();
        }
        assert!(
            handle(&harness, "First").top() < handle(&harness, "Last").top(),
            "the Object Manager still paints the real order"
        );
        assert!(
            harness.query_by_label(&tr!("object-drag-end")).is_none(),
            "no end zone from an abandoned drag"
        );
        harness.drop_at(grip + egui::vec2(0.0, 22.0));
        harness.run();
        assert!(
            harness.state().actions.is_empty(),
            "the abandoned drag pushes nothing: {:?}",
            harness.state().actions
        );
    }

    /// A shell on a graph with the series `columns` (all in one panel); the
    /// first `grouped` of them form a group with a colour gradient.
    fn shell_with_series(
        columns: &[u64],
        grouped: usize,
    ) -> (
        stokesforge_session::Session,
        crate::app::StokesForgeApp,
        NodeId,
        egui::Context,
    ) {
        let mut project = Project::new("Objects").unwrap();
        let root = project.root();
        let mut panel = PanelSpec::default();
        if grouped > 0 {
            panel.push_series_batch(
                columns[..grouped]
                    .iter()
                    .map(|n| SeriesSpec::new(NodeId::from_raw(*n)))
                    .collect(),
            );
            let group = panel.series[0].group.unwrap();
            assert!(panel.set_group_gradient(group, &["#ff0000", "#0000ff"]));
        }
        for n in &columns[grouped..] {
            panel.push_series_batch(vec![SeriesSpec::new(NodeId::from_raw(*n))]);
        }
        let spec = PlotSpec::default().with_panels(panel);
        let graph = project.add_graph(root, None, spec).unwrap();
        let session = stokesforge_session::Session::spawn(project, None).unwrap();
        let state =
            stokesforge_app_state::state::AppState::new(session.handle(), String::new()).unwrap();
        let app = crate::app::StokesForgeApp::new(state);
        (session, app, graph, egui::Context::default())
    }

    fn spec_of(app: &crate::app::StokesForgeApp, graph: NodeId) -> PlotSpec {
        stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap()
    }

    fn select(app: &mut crate::app::StokesForgeApp, graph: NodeId, target: SeriesRef) {
        let spec = spec_of(app, graph);
        app.with_graph_view(graph, |view| view.select_series(Some(target), &spec));
    }

    /// B, selected, dropped last into a gradient group: it changes colour and
    /// rank, and stays selected at its new rank (#705). Witness: remove both
    /// `moved_selection` and the `by_data` branch of `selection_after_history`
    /// (either alone is rescued by the other; the twin test below is the
    /// witness of `moved_selection` alone).
    #[test]
    fn a_series_dropped_into_a_gradient_group_stays_selected() {
        let (session, mut app, graph, ctx) = shell_with_series(&[11, 12, 13], 3);
        select(&mut app, graph, SeriesRef::new(0, 1));
        let group = spec_of(&app, graph).panels[0].series[0].group;
        app.dispatch_action(
            &ctx,
            Action::PlaceSeries {
                graph,
                source: SeriesRef::new(0, 1),
                also: Vec::new(),
                group,
                position: 2,
            },
        );
        assert_eq!(app.selected_series(graph), Some(SeriesRef::new(0, 2)));
        assert_eq!(spec_of(&app, graph).panels[0].series[2].y.raw(), 12);
        // Undo: the series is still B, at its old rank.
        app.dispatch_action(&ctx, Action::Undo);
        assert_eq!(app.selected_series(graph), Some(SeriesRef::new(0, 1)));
        assert_eq!(spec_of(&app, graph).panels[0].series[1].y.raw(), 12);
        app.dispatch_action(&ctx, Action::Redo);
        assert_eq!(app.selected_series(graph), Some(SeriesRef::new(0, 2)));
        session.shutdown().unwrap();
    }

    /// Grouping two selected series selects the new group row, not the series
    /// (#720); an invalid grouping leaves the selection alone. Witness: remove
    /// the `grouped_selection` arm of `dispatch_action`.
    #[test]
    fn grouping_selected_series_selects_the_new_group() {
        use stokesforge_render_egui::ObjectRef;
        let (session, mut app, graph, ctx) = shell_with_series(&[11, 12, 13, 14], 0);
        let spec = spec_of(&app, graph);
        app.with_graph_view(graph, |view| {
            view.select_series_set(SeriesRef::new(0, 0), &[SeriesRef::new(0, 2)], None, &spec)
        });
        // Nothing to group (rank outside the layer): the selection stays.
        app.dispatch_action(
            &ctx,
            Action::GroupSeries {
                graph,
                panel: 0,
                sources: vec![0, 9],
            },
        );
        assert_eq!(selection_set(&app, graph).len(), 2);
        app.dispatch_action(
            &ctx,
            Action::GroupSeries {
                graph,
                panel: 0,
                sources: vec![2, 0],
            },
        );
        let panel = &spec_of(&app, graph).panels[0];
        let id = panel.series[0].group.expect("A is grouped");
        assert_eq!(panel.series[1].group, Some(id));
        let group = stokesforge_plot::SeriesGroupRef::new(0, id);
        assert_eq!(
            app.read_graph_view(graph, |view| view.selected_group())
                .unwrap(),
            Some(group)
        );
        assert_eq!(
            app.read_graph_view(graph, |view| view.selected_object_set())
                .unwrap(),
            vec![ObjectRef::Group(group)]
        );
        session.shutdown().unwrap();
    }

    fn selection_set(app: &crate::app::StokesForgeApp, graph: NodeId) -> Vec<SeriesRef> {
        app.read_graph_view(graph, |view| view.selected_series_set())
            .unwrap()
    }

    /// Two series selected and dropped together: both stay selected at their new
    /// ranks, through Undo and Redo (#705). Witness: the replay mapping only the
    /// lead (the `extras` of `history_selections` not followed).
    #[test]
    fn a_multi_drop_and_its_undo_keep_every_series_selected() {
        let (session, mut app, graph, ctx) = shell_with_series(&[11, 12, 13, 14], 0);
        let spec = spec_of(&app, graph);
        app.with_graph_view(graph, |view| {
            view.select_series_set(SeriesRef::new(0, 0), &[SeriesRef::new(0, 2)], None, &spec)
        });
        app.dispatch_action(
            &ctx,
            Action::PlaceSeries {
                graph,
                source: SeriesRef::new(0, 0),
                also: vec![2],
                group: None,
                position: 3,
            },
        );
        let columns: Vec<u64> = spec_of(&app, graph).panels[0]
            .series
            .iter()
            .map(|s| s.y.raw())
            .collect();
        assert_eq!(columns, [12, 14, 11, 13]);
        assert_eq!(
            selection_set(&app, graph),
            vec![SeriesRef::new(0, 2), SeriesRef::new(0, 3)]
        );
        assert_eq!(app.selected_series(graph), Some(SeriesRef::new(0, 2)));
        app.dispatch_action(&ctx, Action::Undo);
        assert_eq!(
            selection_set(&app, graph),
            vec![SeriesRef::new(0, 0), SeriesRef::new(0, 2)]
        );
        app.dispatch_action(&ctx, Action::Redo);
        assert_eq!(
            selection_set(&app, graph),
            vec![SeriesRef::new(0, 2), SeriesRef::new(0, 3)]
        );
        session.shutdown().unwrap();
    }

    /// Delete with two series selected is one history entry, and nothing stays
    /// selected (#705). Witness: `RemoveSeriesSet` replaced by two
    /// `RemovePlotObject`: Undo brings back one series only.
    #[test]
    fn deleting_two_selected_series_is_one_history_entry() {
        let (session, mut app, graph, ctx) = shell_with_series(&[11, 12, 13, 14], 0);
        let spec = spec_of(&app, graph);
        app.with_graph_view(graph, |view| {
            view.select_series_set(SeriesRef::new(0, 1), &[SeriesRef::new(0, 2)], None, &spec)
        });
        app.dispatch_action(
            &ctx,
            Action::RemoveSeriesSet {
                graph,
                panel: 0,
                sources: vec![1, 2],
            },
        );
        assert_eq!(spec_of(&app, graph).panels[0].series.len(), 2);
        assert!(selection_set(&app, graph).is_empty());
        app.dispatch_action(&ctx, Action::Undo);
        assert_eq!(spec_of(&app, graph).panels[0].series.len(), 4);
        session.shutdown().unwrap();
    }

    /// The dropped series has an identical twin in its group: no content
    /// match can tell them apart, only the replayed drop does (#705).
    /// Witness: remove the `moved_selection` branch, the twin matches exactly
    /// at the old rank and the selection stays at index 1.
    #[test]
    fn a_dropped_series_with_an_identical_twin_stays_selected_at_its_rank() {
        let (session, mut app, graph, ctx) = shell_with_series(&[11, 12, 12], 3);
        select(&mut app, graph, SeriesRef::new(0, 1));
        let group = spec_of(&app, graph).panels[0].series[0].group;
        app.dispatch_action(
            &ctx,
            Action::PlaceSeries {
                graph,
                source: SeriesRef::new(0, 1),
                also: Vec::new(),
                group,
                position: 2,
            },
        );
        assert_eq!(app.selected_series(graph), Some(SeriesRef::new(0, 2)));
        session.shutdown().unwrap();
    }

    /// Ctrl+Down on one of two identical series selects the exact final rank.
    /// Witness: remove the `MoveSeries` arm of `moved_selection`, the selection
    /// stays at index 0.
    #[test]
    fn a_step_move_of_two_identical_series_keeps_the_moved_one_selected() {
        let (session, mut app, graph, ctx) = shell_with_series(&[7, 7, 8], 0);
        select(&mut app, graph, SeriesRef::new(0, 0));
        app.dispatch_action(
            &ctx,
            Action::MoveSeries {
                graph,
                series: SeriesRef::new(0, 0),
                up: false,
            },
        );
        assert_eq!(app.selected_series(graph), Some(SeriesRef::new(0, 1)));
        session.shutdown().unwrap();
    }

    /// The curves chosen in the Series list become the graph's set, lead and
    /// anchor included (#705). Witness: the `select_series_set` call removed
    /// from `select_from_series_list`: the set is the lead alone.
    #[test]
    fn the_series_list_set_becomes_the_selection_of_the_graph() {
        let (session, mut app, graph, _ctx) = shell_with_series(&[11, 12, 13], 0);
        app.select_from_series_list((
            graph,
            T::Series(SeriesRef::new(0, 2)),
            vec![T::Series(SeriesRef::new(0, 0))],
            Some(T::Series(SeriesRef::new(0, 0))),
        ));
        assert_eq!(
            selection_set(&app, graph),
            vec![SeriesRef::new(0, 0), SeriesRef::new(0, 2)]
        );
        assert_eq!(app.selected_series(graph), Some(SeriesRef::new(0, 2)));
        let anchor = app
            .read_graph_view(graph, |view| view.series_anchor())
            .unwrap();
        assert_eq!(anchor, Some(SeriesRef::new(0, 0)), "the list's own anchor");
        session.shutdown().unwrap();
    }

    /// The headers chosen in the Series list become the graph's set of groups,
    /// the lead leading (#705). Witness: `select_from_series_list` handing the
    /// set over for curves only: the graph holds the lead group alone.
    #[test]
    fn the_series_list_headers_become_the_selection_of_the_graph() {
        use stokesforge_render_egui::ObjectRef;
        let (session, mut app, graph, _ctx) = shell_with_objects();
        let spec = spec_of(&app, graph);
        let ids = stokesforge_app_state::object_drag::group_order(&spec.panels[0]);
        let group = |i: usize| stokesforge_plot::SeriesGroupRef::new(0, ids[i]);
        app.select_from_series_list((
            graph,
            T::SeriesGroup(group(2)),
            vec![T::SeriesGroup(group(0))],
            Some(T::SeriesGroup(group(0))),
        ));
        let mut set = object_set(&app, graph);
        set.sort_by_key(|object| match object {
            ObjectRef::Group(group) => group.group,
            _ => u32::MAX,
        });
        assert_eq!(
            set,
            vec![ObjectRef::Group(group(0)), ObjectRef::Group(group(2))]
        );
        assert_eq!(
            app.read_graph_view(graph, |view| view.selected_group())
                .flatten(),
            Some(group(2)),
            "the lead leads"
        );
        session.shutdown().unwrap();
    }

    /// Properties of a group of a selection opens the Series window on its
    /// page with the headers selected in its list (#705). Witness:
    /// `seed_group_selection` not called after the dispatch: the list holds
    /// the lead header alone.
    #[test]
    fn properties_inside_a_selection_of_groups_open_the_window_with_the_set() {
        use stokesforge_render_egui::ObjectRef;
        let (session, mut app, graph, ctx) = shell_with_objects();
        let spec = spec_of(&app, graph);
        let ids = stokesforge_app_state::object_drag::group_order(&spec.panels[0]);
        let group = |i: usize| stokesforge_plot::SeriesGroupRef::new(0, ids[i]);
        app.with_graph_view(graph, |view| {
            view.select_object_set(
                ObjectRef::Group(group(0)),
                &[ObjectRef::Group(group(2))],
                None,
                &spec,
            )
        });
        let tree = app.state.tree().clone();
        let mut actions = Vec::new();
        app.with_graph_view(graph, |view| {
            apply_object_request(
                &ctx,
                view,
                &tree,
                graph,
                ObjectManagerRequest::Properties(T::SeriesGroup(group(2))),
                &mut actions,
            )
        });
        for action in actions {
            app.dispatch_action(&ctx, action);
        }
        let edit = app.state.plot_edit().unwrap();
        assert_eq!(
            edit.selected_group,
            Some(ids[2]),
            "the window opens on the lead"
        );
        assert_eq!(
            edit.group_click.selection,
            [ids[0], ids[2]].into_iter().collect(),
            "the list shows the set"
        );
        session.shutdown().unwrap();
    }

    /// Properties of a curve of a selection opens the Series window on that
    /// curve with the whole set selected in its list, and the graph keeps the
    /// set (#705). Witness: `seed_series_selection` not called after the
    /// dispatch: the list holds the lead alone.
    #[test]
    fn properties_inside_a_selection_open_the_window_with_the_set() {
        let (session, mut app, graph, ctx) = shell_with_series(&[11, 12, 13], 0);
        let spec = spec_of(&app, graph);
        app.with_graph_view(graph, |view| {
            view.select_series_set(SeriesRef::new(0, 0), &[SeriesRef::new(0, 1)], None, &spec)
        });
        let tree = app.state.tree().clone();
        let mut actions = Vec::new();
        app.with_graph_view(graph, |view| {
            apply_object_request(
                &ctx,
                view,
                &tree,
                graph,
                ObjectManagerRequest::Properties(T::Series(SeriesRef::new(0, 1))),
                &mut actions,
            )
        });
        assert_eq!(
            selection_set(&app, graph),
            vec![SeriesRef::new(0, 0), SeriesRef::new(0, 1)],
            "the graph keeps the set"
        );
        for action in actions {
            app.dispatch_action(&ctx, action);
        }
        let edit = app.state.plot_edit().unwrap();
        assert_eq!(edit.selected_series, 1, "the window opens on the lead");
        let mut set: Vec<usize> = edit.series_click.selection.iter().copied().collect();
        set.sort_unstable();
        assert_eq!(set, [0, 1], "the list shows the set");
        session.shutdown().unwrap();
    }

    /// Ctrl+click taking the lead out gives it to the curve added last before it
    /// (#705), as the Series list does. Witness: `toggle_series` taking another
    /// curve (the first of the list): the lead is A.
    #[test]
    fn taking_the_lead_out_of_the_set_gives_it_to_the_last_added() {
        let (_project, _graph, spec, _model) = three_series();
        let (a, b, c) = (
            SeriesRef::new(0, 0),
            SeriesRef::new(0, 1),
            SeriesRef::new(0, 2),
        );
        let mut view = GraphView::new();
        view.select_series(Some(a), &spec);
        view.toggle_series(c, &spec);
        view.toggle_series(b, &spec);
        view.toggle_series(b, &spec);
        assert_eq!(view.selected_series_set(), vec![a, c]);
        assert_eq!(view.selected_series(), Some(c));
    }

    /// The order of addition survives a right click inside the set (#705):
    /// C, B, A added in that order; right click on B, then Ctrl+click B off:
    /// the lead goes to A, the curve added last. Witness: `select_series_set`
    /// rebuilding the extras in list order: the lead goes to C.
    #[test]
    fn a_right_click_inside_the_set_keeps_the_order_of_addition() {
        let (_project, _graph, spec, _model) = three_series();
        let (a, b, c) = (
            SeriesRef::new(0, 0),
            SeriesRef::new(0, 1),
            SeriesRef::new(0, 2),
        );
        let mut view = GraphView::new();
        view.select_series(Some(c), &spec);
        view.toggle_series(b, &spec);
        view.toggle_series(a, &spec);
        let right = stokesforge_app_state::click_select::Click {
            secondary: true,
            ..Default::default()
        };
        select_series_by_click(&mut view, b, right, &spec);
        view.toggle_series(b, &spec);
        assert_eq!(view.selected_series(), Some(a));
    }

    /// A block move replays with the view's lead, not the first source (#705).
    /// Witness: `sources.first()` passed as the lead: the moved item is rank 2.
    #[test]
    fn a_block_step_move_replays_with_the_lead_of_the_view() {
        let (session, mut app, graph, _ctx) = shell_with_series(&[11, 12, 13, 14], 0);
        let spec = spec_of(&app, graph);
        app.with_graph_view(graph, |view| {
            view.select_series_set(SeriesRef::new(0, 2), &[SeriesRef::new(0, 1)], None, &spec)
        });
        let (_, replay, _) = app
            .moved_selection(&Action::MoveSeriesBlock {
                graph,
                panel: 0,
                sources: vec![1, 2],
                up: false,
            })
            .unwrap();
        assert_eq!(replay.moved, T::Series(SeriesRef::new(0, 3)));
        session.shutdown().unwrap();
    }

    /// The shell empties a stale slot at the start of a root pass when no row
    /// drag payload exists (#701). Witness: remove the call from `ui`.
    #[test]
    fn a_root_pass_without_a_row_drag_empties_the_drag_slot() {
        use crate::app::test_support::bench::{Bench, Pass};
        let mut bench = Bench::new();
        bench.start();
        let (_project, graph, spec, _model) = three_series();
        bench.app.drag_live = Some(object_dnd::Live {
            graph: Some(graph),
            block: Default::default(),
            item: DragItem::Series {
                panel: 0,
                origin: 0,
                current: 0,
            },
            preview: Some(spec),
            base: None,
            given_up: false,
        });
        bench.root(Pass::root());
        assert!(bench.app.drag_live.is_none(), "the stale slot is emptied");
    }

    /// Drag "First" onto "Last": a single action, on release, with the final
    /// rank.
    #[test]
    fn dragging_a_single_series_emits_one_placement_on_release() {
        let mut harness = bench(three_series());
        let actions = drag(&mut harness, "First", |h| handle(h, "Last").center());
        assert!(
            matches!(
                actions.as_slice(),
                [Action::PlaceSeries {
                    source: SeriesRef { panel: 0, index: 0 },
                    group: None,
                    position: 2,
                    ..
                }]
            ),
            "{actions:?}"
        );
        harness.run();
        assert!(
            harness.state().actions.is_empty(),
            "the drop does not repeat on the next frame"
        );
    }

    /// Dropping a series where it was asks for nothing.
    #[test]
    fn releasing_in_place_asks_for_nothing() {
        let mut harness = bench(three_series());
        let actions = drag(&mut harness, "Second", |h| handle(h, "Second").center());
        assert!(actions.is_empty());
    }

    /// A single series dragged onto a group member enters it, at the rank of
    /// the hovered row.
    #[test]
    fn dragging_a_single_series_onto_a_member_makes_it_enter_the_group() {
        let mut harness = bench(named_group());
        let actions = drag(&mut harness, "First", top_of("Second"));
        assert!(
            matches!(
                actions.as_slice(),
                [Action::PlaceSeries {
                    source: SeriesRef { panel: 0, index: 0 },
                    group: Some(1),
                    ..
                }]
            ),
            "{actions:?}"
        );
    }

    /// A member dragged onto a single series leaves its group.
    #[test]
    fn dragging_a_member_onto_a_single_series_makes_it_leave_the_group() {
        let mut harness = bench(named_group());
        let actions = drag(&mut harness, "Last", top_of("First"));
        assert!(
            matches!(
                actions.as_slice(),
                [Action::PlaceSeries {
                    source: SeriesRef { panel: 0, index: 2 },
                    group: None,
                    position: 0,
                    ..
                }]
            ),
            "{actions:?}"
        );
    }

    /// The "end of the list" zone exists only during a drag, and takes a member
    /// out of a group that ends the list.
    #[test]
    fn the_end_zone_takes_a_member_out_of_a_group_that_ends_the_list() {
        let mut harness = bench(named_group());
        assert!(
            harness.query_by_label(&tr!("object-drag-end")).is_none(),
            "no zone outside a drag"
        );
        let actions = drag(&mut harness, "Last", |h| {
            h.get_by_label(&tr!("object-drag-end")).rect().center()
        });
        assert!(
            matches!(
                actions.as_slice(),
                [Action::PlaceSeries {
                    source: SeriesRef { panel: 0, index: 2 },
                    group: None,
                    position: 2,
                    ..
                }]
            ),
            "{actions:?}"
        );
    }

    /// A group is dragged as a block by the handle of its header.
    #[test]
    fn dragging_a_group_header_moves_it_as_a_block() {
        let mut harness = bench(named_group());
        let actions = drag(&mut harness, "Sets", top_of("First"));
        assert!(
            matches!(
                actions.as_slice(),
                [Action::PlaceSeriesGroup {
                    group: stokesforge_plot::SeriesGroupRef { panel: 0, group: 1 },
                    position: 0,
                    ..
                }]
            ),
            "{actions:?}"
        );
    }

    /// A free text is reordered among the texts; never among the shapes.
    #[test]
    fn free_objects_keep_their_category_when_dragged() {
        let mut project = Project::new("Objects").unwrap();
        let root = project.root();
        let mut panel = PanelSpec::default();
        for note in ["Peak", "Trough"] {
            panel.annotations.push(AnnotationSpec::new(note, 0.0, 0.0));
        }
        for kind in [ShapeKind::Line, ShapeKind::Arrow] {
            panel.shapes.push(ShapeSpec::new(kind, 0.0, 0.0, 1.0, 1.0));
        }
        let spec = PlotSpec::default().with_panels(panel);
        let graph = project.add_graph(root, None, spec.clone()).unwrap();
        let model = stokesforge_app_state::object_manager::object_tree_with_selection(
            project.tree(),
            graph,
            None,
            stokesforge_app_state::object_manager::Shown::BASE,
        )
        .unwrap();
        let settings = ObjectManagerSettings {
            objects_open: true,
            ..ObjectManagerSettings::default()
        };
        let mut harness = bench_with((project, graph, spec, model), settings);
        let actions = drag(&mut harness, "Trough", top_of("Peak"));
        assert!(
            matches!(
                actions.as_slice(),
                [Action::ReorderObject {
                    target: T::Annotation(AnnotationRef { panel: 0, index: 1 }),
                    index: 0,
                    ..
                }]
            ),
            "{actions:?}"
        );
        // A text onto a shape: nothing moves.
        let actions = drag(&mut harness, "Peak", |h| {
            handle(h, &tr!("tool-line")).center()
        });
        assert!(actions.is_empty(), "{actions:?}");
    }

    /// #151: the right click must target the aimed row, even if another curve
    /// is selected. The painted menu is common to the detached panel.
    #[test]
    fn right_click_deletes_the_targeted_curve_and_closes_the_menu() {
        use stokesforge_ui_testkit::painted;
        for swatch in [false, true] {
            let (project, graph, spec, model) = three_series();
            let ctx = stokesforge_ui_testkit::context();
            let paint = |events| image(&ctx, project.tree(), Some(&model), Some(&spec), events);
            paint(Vec::new());
            let (output, _, _) = paint(Vec::new());
            let row = if swatch {
                let text_rect = output
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Text(text) if text.galley.text() == "Second" => {
                            Some(text.visual_bounding_rect())
                        }
                        _ => None,
                    })
                    .unwrap();
                // The legend line is right to the left of the button.
                egui::pos2(text_rect.left() - 24.0, text_rect.center().y)
            } else {
                text_center(&output, "Second")
            };
            let (_, actions, requests) = click_menu(&paint, row, egui::PointerButton::Secondary);
            assert!(actions.is_empty());
            assert!(requests.iter().any(|request| matches!(request,
                ObjectManagerRequest::Select(T::Series(series)) if *series == SeriesRef::new(0, 1)
            )));
            let (output, _, _) = paint(Vec::new());
            let delete = text_center(&output, &tr!("action-delete-content"));
            let (_, actions, _) = click_menu(&paint, delete, egui::PointerButton::Primary);
            assert_eq!(
                actions,
                vec![Action::RemovePlotObject {
                    graph,
                    target: T::Series(SeriesRef::new(0, 1)),
                }]
            );
            let (output, actions, _) = paint(Vec::new());
            assert!(actions.is_empty());
            assert!(!painted(&output, &tr!("action-delete-content")));
        }
    }

    #[test]
    fn right_click_analyzes_the_targeted_curve_in_the_object_manager() {
        let (project, _, spec, model) = three_series();
        let ctx = stokesforge_ui_testkit::context();
        let paint = |events| image(&ctx, project.tree(), Some(&model), Some(&spec), events);
        paint(Vec::new());
        let (output, _, _) = paint(Vec::new());
        let row = text_center(&output, "Second");
        click_menu(&paint, row, egui::PointerButton::Secondary);
        let (output, _, _) = paint(Vec::new());
        let submenu = text_center(&output, &tr!("menu-analysis"));
        click_menu(&paint, submenu, egui::PointerButton::Primary);
        let (output, _, _) = paint(Vec::new());
        let entry = text_center(&output, &tr!("action-analysis-open-data-manipulation"));
        let (_, actions, requests) = click_menu(&paint, entry, egui::PointerButton::Primary);
        assert!(
            actions.is_empty(),
            "the view must still provide the framing"
        );
        assert!(requests.iter().any(|request| matches!(request,
            ObjectManagerRequest::Analysis(T::Series(series), stokesforge_app_state::analysis::Category::DataManipulation) if *series == SeriesRef::new(0, 1)
        )));
    }

    /// The menu of a curve inside a selection of two acts on both (#705): Show
    /// Data once per curve, Hide in one multi-target action, Delete in one,
    /// Move as a block; Analysis stays one request, expanded to the set where the
    /// view applies it. Witness: `many` forced to false in `object_node_menu`:
    /// every action is the single-target one.
    #[test]
    fn the_menu_of_a_selected_curve_acts_on_the_whole_selection() {
        let (project, graph, spec, mut model) = three_series();
        model.mark(
            T::Series(SeriesRef::new(0, 0)),
            &[
                T::Series(SeriesRef::new(0, 0)),
                T::Series(SeriesRef::new(0, 1)),
            ],
        );
        let ctx = stokesforge_ui_testkit::context();
        let paint = |events| image(&ctx, project.tree(), Some(&model), Some(&spec), events);
        paint(Vec::new());
        let (output, _, _) = paint(Vec::new());
        let row = text_center(&output, "Second");
        let (_, _, requests) = click_menu(&paint, row, egui::PointerButton::Secondary);
        assert!(
            requests
                .iter()
                .all(|r| !matches!(r, ObjectManagerRequest::Select(_))),
            "a right click inside the selection does not replace it"
        );
        let entry = |label: String| {
            let (output, _, _) = paint(Vec::new());
            let at = text_center(&output, &label);
            let (_, actions, _) = click_menu(&paint, at, egui::PointerButton::Primary);
            actions
        };
        assert_eq!(
            entry(tr!("action-hide-content")),
            vec![Action::SetSeriesSetVisibility {
                graph,
                panel: 0,
                sources: vec![0, 1],
                visible: false,
            }]
        );
        click_menu(&paint, row, egui::PointerButton::Secondary);
        assert_eq!(
            entry(tr!("action-show-graph-data")),
            vec![Action::ShowSeriesSetData {
                graph,
                series: vec![SeriesRef::new(0, 0), SeriesRef::new(0, 1)],
            }]
        );
        click_menu(&paint, row, egui::PointerButton::Secondary);
        assert_eq!(
            entry(tr!("action-move-series-down")),
            vec![Action::MoveSeriesBlock {
                graph,
                panel: 0,
                sources: vec![0, 1],
                up: false,
            }]
        );
        click_menu(&paint, row, egui::PointerButton::Secondary);
        assert_eq!(
            entry(tr!("action-delete-content")),
            vec![Action::RemoveSeriesSet {
                graph,
                panel: 0,
                sources: vec![0, 1],
            }]
        );
    }

    /// #757: the Show in Legend tick inside a selection of two acts on both,
    /// with the clicked curve's inverse, and leaves the menu open. Witnesses:
    /// `curves` cut to the clicked one; each curve toggled on its own.
    #[test]
    fn the_legend_tick_of_a_selected_curve_gives_all_the_inverse_of_the_clicked_one() {
        let (project, graph, mut spec, mut model) = three_series();
        spec.panels.get_mut(0).unwrap().series[0].show_in_legend = false;
        let set = [
            T::Series(SeriesRef::new(0, 0)),
            T::Series(SeriesRef::new(0, 1)),
        ];
        model.mark(set[0], &set);
        let ctx = stokesforge_ui_testkit::context();
        let paint = |events| image(&ctx, project.tree(), Some(&model), Some(&spec), events);
        paint(Vec::new());
        // "Second" is listed, so the tick gives `false` to both; "First" is
        // not, so it gives `true` to both.
        for (name, shown) in [("Second", false), ("First", true)] {
            let (output, _, _) = paint(Vec::new());
            let row = text_center(&output, name);
            click_menu(&paint, row, egui::PointerButton::Secondary);
            let (output, _, _) = paint(Vec::new());
            let at = text_center(&output, &tr!("action-show-in-legend"));
            let (_, actions, _) = click_menu(&paint, at, egui::PointerButton::Primary);
            assert_eq!(
                actions,
                vec![Action::SetSeriesLegendShown {
                    graph,
                    series: vec![SeriesRef::new(0, 0), SeriesRef::new(0, 1)],
                    shown,
                }],
                "{name}"
            );
            let (output, _, _) = paint(Vec::new());
            assert!(
                stokesforge_ui_testkit::painted(&output, &tr!("action-show-in-legend")),
                "a display toggle keeps the menu open"
            );
        }
    }

    /// #775: a layer node ticks or unticks all its curves, in one history
    /// entry; ticked only when all are listed. Witnesses: the `T::Panel` arm
    /// of `listed` removed; its state taken from the first curve.
    #[test]
    fn the_legend_tick_of_a_layer_acts_on_all_its_curves() {
        use stokesforge_app_state::state::AppState;
        let (_, _, mut spec, _) = three_series();
        spec.panels.get_mut(0).unwrap().series[1].show_in_legend = false;
        let mut project = Project::new("Objects").unwrap();
        let graph = project
            .add_graph(project.root(), None, spec.clone())
            .unwrap();
        let model = stokesforge_app_state::object_manager::object_tree(project.tree(), graph, None)
            .unwrap();
        let session = stokesforge_session::Session::spawn(project, None).unwrap();
        let mut state = AppState::new(session.handle(), "test.stf".into()).unwrap();
        let ctx = stokesforge_ui_testkit::context();
        let paint = |events| image(&ctx, state.tree(), Some(&model), Some(&spec), events);
        paint(Vec::new());
        let (output, _, _) = paint(Vec::new());
        let row = text_center(&output, &tr!("object-manager-layer", index = 1));
        click_menu(&paint, row, egui::PointerButton::Secondary);
        let (output, _, _) = paint(Vec::new());
        let at = text_center(&output, &tr!("action-show-in-legend"));
        let (_, actions, _) = click_menu(&paint, at, egui::PointerButton::Primary);
        assert_eq!(
            actions,
            vec![Action::SetSeriesLegendShown {
                graph,
                series: (0..3).map(|i| SeriesRef::new(0, i)).collect(),
                shown: true,
            }]
        );
        let read = |state: &AppState| {
            stokesforge_core::compose::current_plot_spec(state.tree(), graph).unwrap()
        };
        for action in actions {
            state.dispatch(action);
        }
        assert!(read(&state).panels[0]
            .series
            .iter()
            .all(|s| s.show_in_legend));
        state.dispatch(Action::Undo);
        assert_eq!(read(&state), spec);
        session.shutdown().unwrap();
    }

    /// #775: the tick of a text asks for it to be fixed, ticked while it moves
    /// with the data. Witness: the entry left out of the node menu.
    #[test]
    fn the_move_with_data_tick_of_a_text_asks_for_the_change() {
        let mut spec = PlotSpec::default().with_panels(PanelSpec::default());
        spec.panels
            .get_mut(0)
            .unwrap()
            .annotations
            .push(AnnotationSpec::new("peak", 1.0, 1.0));
        let mut project = Project::new("Objects").unwrap();
        let graph = project
            .add_graph(project.root(), None, spec.clone())
            .unwrap();
        let model = stokesforge_app_state::object_manager::object_tree(project.tree(), graph, None)
            .unwrap();
        let ctx = stokesforge_ui_testkit::context();
        let paint = |events| image_open(&ctx, project.tree(), Some(&model), Some(&spec), events);
        paint(Vec::new());
        let (output, _, _) = paint(Vec::new());
        let row = text_center(&output, "peak");
        click_menu(&paint, row, egui::PointerButton::Secondary);
        let (output, _, _) = paint(Vec::new());
        let at = text_center(&output, &tr!("action-move-with-data"));
        let (_, _, requests) = click_menu(&paint, at, egui::PointerButton::Primary);
        let target = T::Annotation(AnnotationRef { panel: 0, index: 0 });
        assert!(
            requests.iter().any(|request| matches!(
                request,
                ObjectManagerRequest::MoveWithData(t, false) if *t == target
            )),
            "no request"
        );
    }

    /// #757: the tick of a series group is on only when all its members are
    /// listed, and acts on all of them. Witness: the first member only.
    #[test]
    fn the_legend_tick_of_a_group_acts_on_all_its_members() {
        let (project, graph, mut spec, _) = three_series();
        let panel = spec.panels.get_mut(0).unwrap();
        panel.series[0].group = Some(1);
        panel.series[1].group = Some(1);
        panel.series[1].show_in_legend = false;
        panel.group_names.insert(1, "Mine".into());
        let mut project = project;
        let graph_with_group = project
            .add_graph(project.root(), None, spec.clone())
            .unwrap();
        assert_ne!(graph, graph_with_group);
        let model = stokesforge_app_state::object_manager::object_tree(
            project.tree(),
            graph_with_group,
            None,
        )
        .unwrap();
        let ctx = stokesforge_ui_testkit::context();
        let paint = |events| image(&ctx, project.tree(), Some(&model), Some(&spec), events);
        paint(Vec::new());
        let (output, _, _) = paint(Vec::new());
        let row = text_center(&output, "Mine");
        click_menu(&paint, row, egui::PointerButton::Secondary);
        let (output, _, _) = paint(Vec::new());
        let at = text_center(&output, &tr!("action-show-in-legend"));
        let (_, actions, _) = click_menu(&paint, at, egui::PointerButton::Primary);
        assert_eq!(
            actions,
            vec![Action::SetSeriesLegendShown {
                graph: graph_with_group,
                series: vec![SeriesRef::new(0, 0), SeriesRef::new(0, 1)],
                shown: true,
            }]
        );
    }

    /// Group in the menu of two selected curves (#720): one `GroupSeries` with
    /// both ranks; with one curve the entry is absent. Witness: the `many`
    /// gate removed (the single curve would show the entry).
    #[test]
    fn the_group_entry_needs_two_selected_curves() {
        let (project, graph, spec, mut model) = three_series();
        let ctx = stokesforge_ui_testkit::context();
        let first = T::Series(SeriesRef::new(0, 0));
        // One curve: no entry.
        {
            let paint = |events| image(&ctx, project.tree(), Some(&model), Some(&spec), events);
            paint(Vec::new());
            let (output, _, _) = paint(Vec::new());
            let row = text_center(&output, "Second");
            click_menu(&paint, row, egui::PointerButton::Secondary);
            let (output, _, _) = paint(Vec::new());
            let has = |text: String| {
                output.shapes.iter().any(
                    |shape| matches!(&shape.shape, egui::Shape::Text(t) if t.galley.text() == text),
                )
            };
            assert!(has(tr!("action-rename-series")));
            assert!(!has(tr!("action-group-series")));
        }
        model.mark(first, &[first, T::Series(SeriesRef::new(0, 1))]);
        let ctx = stokesforge_ui_testkit::context();
        let paint = |events| image(&ctx, project.tree(), Some(&model), Some(&spec), events);
        paint(Vec::new());
        let (output, _, _) = paint(Vec::new());
        let row = text_center(&output, "Second");
        click_menu(&paint, row, egui::PointerButton::Secondary);
        let (output, _, _) = paint(Vec::new());
        let at = text_center(&output, &tr!("action-group-series"));
        let (_, actions, _) = click_menu(&paint, at, egui::PointerButton::Primary);
        assert_eq!(
            actions,
            vec![Action::GroupSeries {
                graph,
                panel: 0,
                sources: vec![0, 1],
            }]
        );
    }

    /// #746: a free text of a selection of three has Hide, and it hides the
    /// three in one history entry. Witness: the set branch limited to groups.
    #[test]
    fn hide_on_a_text_of_a_set_hides_the_set_in_one_step() {
        use super::super::project_manager::tests::click_at;
        use stokesforge_app_state::state::AppState;
        use stokesforge_plot::AnnotationRef;
        use stokesforge_session::Session;
        let mut project = Project::new("Objects").unwrap();
        let root = project.root();
        let mut spec = PlotSpec::empty("Objects");
        for text in ["Alpha", "Beta", "Gamma"] {
            spec.panels
                .get_mut(0)
                .unwrap()
                .annotations
                .push(stokesforge_render_egui::AnnotationSpec::new(text, 0.0, 0.0));
        }
        let graph = project.add_graph(root, None, spec.clone()).unwrap();
        let session = Session::spawn(project, None).unwrap();
        let mut state = AppState::new(session.handle(), "test.stf".into()).unwrap();
        let set: Vec<T> = (0..3)
            .map(|index| T::Annotation(AnnotationRef { panel: 0, index }))
            .collect();
        let context = egui::Context::default();
        context.set_fonts(stokesforge_render_egui::font_definitions());
        let mut actions = Vec::new();
        let mut paint = |context: &egui::Context, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 300.0),
                )),
                events,
                ..Default::default()
            };
            let mut output = context.run_ui(input, |ui| {
                object_node_menu(
                    ui,
                    MenuSurface::Figure,
                    graph,
                    set[1],
                    &set,
                    &spec,
                    Shown::BASE,
                    &mut actions,
                    &mut Vec::new(),
                );
            });
            output.textures_delta.clear();
            output
        };
        let first = paint(&context, Vec::new());
        let at = text_center(&first, &tr!("action-hide-content"));
        click_at(&context, at, egui::Modifiers::NONE, &mut paint);
        assert_eq!(
            actions,
            vec![Action::SetPlotVisibilitySet {
                graph,
                targets: set.clone(),
                visible: false,
            }]
        );
        let shown = |state: &AppState| {
            stokesforge_core::compose::current_plot_spec(state.tree(), graph)
                .unwrap()
                .panels[0]
                .annotations
                .iter()
                .filter(|a| a.visible)
                .count()
        };
        for action in actions {
            state.dispatch(action);
        }
        assert_eq!(shown(&state), 0);
        state.dispatch(Action::Undo);
        assert_eq!(shown(&state), 3);
        session.shutdown().unwrap();
    }

    /// Two layers with a title and a legend, under a graph title; the legend
    /// of the first layer has been dragged.
    fn titled_spec() -> (Project, NodeId, PlotSpec) {
        let (mut project, _, mut spec, _) = two_layers(None);
        spec.title = "Headline".to_string();
        for (index, panel) in spec.panels.iter_mut().enumerate() {
            panel.title = format!("Layer title {index}");
        }
        // The four axis titles, for their order in a set.
        let first = spec.panels.get_mut(0).unwrap();
        first.bottom.label = "Bottom".into();
        first.left.label = "Left".into();
        first.right.label = "Right".into();
        first.top.label = "Top".into();
        spec.panels.get_mut(0).unwrap().legend.offset = Some(stokesforge_plot::LegendOffset {
            corner: stokesforge_plot::LegendPosition::TopLeft,
            x: 10.0,
            y: 10.0,
        });
        let graph = project
            .add_graph(project.root(), None, spec.clone())
            .unwrap();
        (project, graph, spec)
    }

    fn linked(text: TextTarget) -> T {
        T::Text(text)
    }

    /// Delete on a set of three titles hides the three in one action (#732).
    /// Witness: the set branch of `delete_action` removed: the lead alone.
    #[test]
    fn delete_on_a_set_of_titles_hides_them_all_at_once() {
        let (_project, graph, spec) = titled_spec();
        let set = vec![
            linked(TextTarget::Title),
            linked(TextTarget::PanelTitle { panel: 1 }),
            linked(TextTarget::Legend { panel: 0 }),
        ];
        assert_eq!(
            delete_action(graph, set[1], &set, &spec),
            Some(Action::SetPlotVisibilitySet {
                graph,
                targets: set.clone(),
                visible: false,
            })
        );
    }

    /// Reset Position in the menu of a set with one moved member out of two is
    /// enabled and sends one action over the moved ones; Hide hides both
    /// (#732). Witness: `moved_texts` read from the lead alone: the entry is
    /// disabled (the lead has not moved).
    #[test]
    fn the_menu_of_a_set_of_titles_resets_and_hides_the_set() {
        let (project, graph, spec) = titled_spec();
        let (title, legend) = (
            linked(TextTarget::Title),
            linked(TextTarget::Legend { panel: 0 }),
        );
        let shown = Shown::from(ObjectManagerSettings::default());
        let mut model = stokesforge_app_state::object_manager::object_tree_with_selection(
            project.tree(),
            graph,
            None,
            shown,
        )
        .unwrap();
        model.mark(title, &[title, legend]);
        let entries = [
            (
                tr!("action-reset-text-position"),
                Action::SetLinkedTexts {
                    graph,
                    edits: vec![LinkedTextEdit::ResetPlace(TextTarget::Legend { panel: 0 })],
                },
            ),
            (
                tr!("action-hide-content"),
                Action::SetPlotVisibilitySet {
                    graph,
                    targets: vec![title, legend],
                    visible: false,
                },
            ),
        ];
        for (label, expected) in entries {
            let ctx = stokesforge_ui_testkit::context();
            let paint = |events| image(&ctx, project.tree(), Some(&model), Some(&spec), events);
            paint(Vec::new());
            let (output, _, _) = paint(Vec::new());
            let row = text_center(&output, &tr!("object-manager-graph-title"));
            click_menu(&paint, row, egui::PointerButton::Secondary);
            let (output, _, _) = paint(Vec::new());
            let at = text_center(&output, &label);
            let (_, actions, _) = click_menu(&paint, at, egui::PointerButton::Primary);
            assert_eq!(actions, vec![expected], "{label}");
        }
    }

    /// Tick numbers alone offer no Reset Position, not even greyed; with a
    /// title in the set it is there (#756). Witness: the entry offered for any
    /// text.
    #[test]
    fn tick_numbers_alone_offer_no_reset_position() {
        let (_project, graph, spec) = titled_spec();
        let numbers = |side| linked(TextTarget::TickLabels { panel: 0, side });
        let (x, y) = (
            numbers(stokesforge_plot::AxisSide::Bottom),
            numbers(stokesforge_plot::AxisSide::Left),
        );
        for (set, offered) in [
            (vec![x, y], false),
            (vec![x, linked(TextTarget::Title)], true),
        ] {
            let ctx = stokesforge_ui_testkit::context();
            let paint = || {
                stokesforge_ui_testkit::frame_of(&ctx, egui::vec2(400.0, 300.0), Vec::new(), |ui| {
                    object_node_menu(
                        ui,
                        MenuSurface::Figure,
                        graph,
                        x,
                        &set,
                        &spec,
                        Shown::BASE,
                        &mut Vec::new(),
                        &mut Vec::new(),
                    );
                })
            };
            paint();
            let output = paint();
            // The menu is painted: Hide is always there.
            text_center(&output, &tr!("action-hide-content"));
            let label = tr!("action-reset-text-position");
            let painted = output.shapes.iter().any(|clipped| {
                matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text() == label)
            });
            assert_eq!(painted, offered, "{set:?}");
        }
    }

    /// Ctrl + click then Shift + click on rows of titles and legends build the
    /// same set as on the figure, across layers (#732). Witnesses:
    /// `object_ref_of` without linked texts (no `SelectSet`); `reading_order`
    /// without them (the range holds its two ends only); the ranks of the right
    /// and top axis titles swapped in `sort_key` (the set is not in the list's
    /// order).
    #[test]
    fn clicks_on_title_rows_build_a_set_across_layers() {
        use stokesforge_app_state::click_select::Click;
        use stokesforge_render_egui::ObjectRef;
        let (_project, _graph, spec) = titled_spec();
        let (title, last) = (TextTarget::Title, TextTarget::Legend { panel: 1 });
        let ctrl = Click {
            command: true,
            ..Default::default()
        };
        let shift = Click {
            shift: true,
            ..Default::default()
        };
        for click in [ctrl, shift] {
            assert!(matches!(
                click_request(&[], linked(last), click),
                ObjectManagerRequest::SelectSet(..)
            ));
        }
        let mut view = GraphView::new();
        view.select_text(Some(title), &spec);
        select_by_click(&mut view, ObjectRef::Text(last), ctrl, &spec);
        assert_eq!(
            view.selected_object_set(),
            vec![ObjectRef::Text(title), ObjectRef::Text(last)]
        );
        view.select_text(Some(title), &spec);
        select_by_click(&mut view, ObjectRef::Text(last), shift, &spec);
        let every: Vec<_> = std::iter::once(title)
            .chain(linked_texts(&spec, 0))
            .chain(linked_texts(&spec, 1))
            .map(ObjectRef::Text)
            .collect();
        assert!(every.len() > 3, "{every:?}");
        assert_eq!(view.selected_object_set(), every);
    }

    /// #746: Delete in the Object Manager hides a selected title, as on the
    /// figure. Witness: `delete_action` sending `RemovePlotObject` for a text.
    #[test]
    fn delete_in_the_object_manager_hides_a_title() {
        let (project, graph, mut spec, mut model) = three_series();
        spec.title = "Headline".to_string();
        let title = T::Text(stokesforge_plot::TextTarget::Title);
        model.mark(title, &[title]);
        let ctx = stokesforge_ui_testkit::context();
        let paint = |events| image(&ctx, project.tree(), Some(&model), Some(&spec), events);
        paint(Vec::new());
        // A click on a row gives the tree the keyboard.
        let (output, _, _) = paint(Vec::new());
        let row = text_center(&output, "First");
        click_menu(&paint, row, egui::PointerButton::Primary);
        let (_, actions, _) = paint(vec![egui::Event::Key {
            key: egui::Key::Delete,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        assert_eq!(
            actions,
            vec![Action::SetPlotVisibility {
                graph,
                target: title,
                visible: false,
            }]
        );
    }

    /// #738: a title selected while its category is collapsed keeps the Delete
    /// key, listed or not: it hides the title, the layer chosen earlier stays.
    /// Witness: the selection read from the rows only removes the layer.
    #[test]
    fn delete_with_the_titles_category_collapsed_hides_the_title_not_the_layer() {
        let (mut project, _, mut spec, _) = two_layers(None);
        spec.panels.get_mut(1).unwrap().title = "Headline".to_string();
        let graph = project
            .add_graph(project.root(), None, spec.clone())
            .unwrap();
        let title = T::Text(stokesforge_plot::TextTarget::PanelTitle { panel: 1 });
        for show_titles in [true, false] {
            let settings = ObjectManagerSettings {
                show_titles,
                ..Default::default()
            };
            let shown = Shown::from(settings);
            let tree_of = |selected| {
                stokesforge_app_state::object_manager::object_tree_with_selection(
                    project.tree(),
                    graph,
                    selected,
                    shown,
                )
                .unwrap()
            };
            let model = tree_of(None);
            let ctx = stokesforge_ui_testkit::context();
            let layer = tr!("object-manager-layer", index = 2);
            {
                let paint = |events| {
                    image_with(
                        &ctx,
                        project.tree(),
                        Some(&model),
                        Some(&spec),
                        settings,
                        events,
                    )
                };
                paint(Vec::new());
                let (output, _, _) = paint(Vec::new());
                click_menu(
                    &paint,
                    text_center(&output, &layer),
                    egui::PointerButton::Primary,
                );
            }
            // The title is selected in the figure; its category is collapsed.
            let model = tree_of(Some(title));
            let paint = |events| {
                image_with(
                    &ctx,
                    project.tree(),
                    Some(&model),
                    Some(&spec),
                    settings,
                    events,
                )
            };
            let (_, actions, _) = paint(vec![key(egui::Key::Delete, egui::Modifiers::NONE)]);
            assert_eq!(
                actions,
                vec![Action::SetPlotVisibility {
                    graph,
                    target: title,
                    visible: false,
                }],
                "show_titles: {show_titles}"
            );
        }
    }

    /// #738: a real click on the "Graph Title" row and on a row of "Titles and
    /// Legend" selects that text in the figure. Witness: the `T::Text` arm of
    /// `select_manager_target` removed.
    #[test]
    fn a_click_on_a_title_row_selects_the_text_in_the_figure() {
        use stokesforge_plot::TextTarget;
        let (mut project, _, mut spec, _) = two_layers(None);
        spec.title = "Headline".to_string();
        spec.panels.get_mut(0).unwrap().title = "Local".to_string();
        let graph = project
            .add_graph(project.root(), None, spec.clone())
            .unwrap();
        let settings = ObjectManagerSettings {
            titles_open: true,
            ..Default::default()
        };
        for (label, text) in [
            (tr!("object-manager-graph-title"), TextTarget::Title),
            (
                tr!("object-manager-layer-title"),
                TextTarget::PanelTitle { panel: 0 },
            ),
        ] {
            let model = stokesforge_app_state::object_manager::object_tree_with_selection(
                project.tree(),
                graph,
                None,
                Shown::from(settings),
            )
            .unwrap();
            let ctx = stokesforge_ui_testkit::context();
            ctx.all_styles_mut(|style| style.animation_time = 0.0);
            let paint = |events| {
                image_with(
                    &ctx,
                    project.tree(),
                    Some(&model),
                    Some(&spec),
                    settings,
                    events,
                )
            };
            paint(Vec::new());
            let (output, _, _) = paint(Vec::new());
            let (_, _, requests) = click_menu(
                &paint,
                text_center(&output, &label),
                egui::PointerButton::Primary,
            );
            let mut view = GraphView::new();
            let mut actions = Vec::new();
            for request in requests {
                apply_object_request(
                    &ctx,
                    &mut view,
                    project.tree(),
                    graph,
                    request,
                    &mut actions,
                );
            }
            assert_eq!(view.selected_text(), Some(text), "{label}");
        }
    }

    /// Group is the Object Manager's own entry (#720): the same two selected
    /// curves give it in the Object Manager and not on the figure's right
    /// click or under Graph > Selection. Witness: the `surface` gate removed.
    #[test]
    fn the_group_entry_is_offered_in_the_object_manager_only() {
        use egui_kittest::kittest::Queryable;
        let (_project, _graph, spec, _model) = three_series();
        let set = [
            T::Series(SeriesRef::new(0, 0)),
            T::Series(SeriesRef::new(0, 1)),
        ];
        let menu = |surface: MenuSurface| {
            let mut harness = egui_kittest::Harness::builder()
                .with_size(egui::vec2(500.0, 400.0))
                .build_ui_state(
                    move |ui, spec: &mut PlotSpec| {
                        let mut actions = Vec::new();
                        let mut requests = Vec::new();
                        object_node_menu(
                            ui,
                            surface,
                            NodeId::from_raw(1),
                            set[1],
                            &set,
                            spec,
                            Shown::BASE,
                            &mut actions,
                            &mut requests,
                        );
                    },
                    spec.clone(),
                );
            harness
                .ctx
                .set_fonts(stokesforge_render_egui::font_definitions());
            stokesforge_widgets::theme::install(&harness.ctx);
            harness.run();
            harness
        };
        let label = tr!("action-group-series");
        assert!(menu(MenuSurface::ObjectManager)
            .query_by_label(&label)
            .is_some());
        let figure = menu(MenuSurface::Figure);
        assert!(figure.query_by_label(&label).is_none());
        assert!(figure
            .query_by_label(&tr!("action-show-graph-data"))
            .is_some());
    }

    /// Analysis of a selection of curves: the union in plotting order, none when
    /// it mixes column curves and row curves (the menu entry is then greyed with
    /// `analysis-needs-same-curves`). Witness: the `rows` test removed.
    #[test]
    fn analysis_sources_of_a_selection_refuse_mixed_row_and_column_curves() {
        let (_project, _graph, mut spec, _model) = three_series();
        let (a, b, c) = (
            SeriesRef::new(0, 0),
            SeriesRef::new(0, 1),
            SeriesRef::new(0, 2),
        );
        assert_eq!(analysis_sources_of(&spec, &[a, c]), vec![a, c]);
        spec.series_at_mut(b).unwrap().row = Some(0);
        assert!(analysis_sources_of(&spec, &[a, b]).is_empty(), "mixed");
        assert_eq!(analysis_sources_of(&spec, &[b]), vec![b], "rows alone");
    }

    /// Analysis with {A, B} selected opens the analysis of both, in plotting
    /// order (#705). Witness: `series_targets` removed from the `Analysis` arm
    /// of `apply_object_request`: the series is [A] alone.
    #[test]
    fn analysis_with_two_curves_selected_takes_both() {
        let (project, graph, spec, _model) = three_series();
        let (a, b) = (SeriesRef::new(0, 0), SeriesRef::new(0, 1));
        let ctx = egui::Context::default();
        let mut view = GraphView::default();
        view.select_series_set(b, &[a], None, &spec);
        let mut actions = Vec::new();
        apply_object_request(
            &ctx,
            &mut view,
            project.tree(),
            graph,
            ObjectManagerRequest::Analysis(
                T::Series(a),
                stokesforge_app_state::analysis::Category::DataManipulation,
            ),
            &mut actions,
        );
        assert!(
            matches!(actions.as_slice(), [Action::OpenGraphAnalysis { series, .. }] if series == &[a, b]),
            "{actions:?}"
        );
    }

    /// A right click inside the selection keeps it and makes the curve pointed
    /// at the lead, outside it replaces it by that curve (#705, the rule of the
    /// Project Manager). Witness: the secondary branch of `apply` always
    /// replacing, or the lead not moved: the first assertions fail.
    #[test]
    fn a_right_click_keeps_a_selection_it_is_inside_and_replaces_it_outside() {
        let (_project, _graph, spec, _model) = three_series();
        let (a, b, c) = (
            SeriesRef::new(0, 0),
            SeriesRef::new(0, 1),
            SeriesRef::new(0, 2),
        );
        let mut view = GraphView::new();
        view.select_series_set(a, &[b], None, &spec);
        let right = stokesforge_app_state::click_select::Click {
            secondary: true,
            ..Default::default()
        };
        select_series_by_click(&mut view, b, right, &spec);
        assert_eq!(view.selected_series_set(), vec![a, b]);
        assert_eq!(
            view.selected_series(),
            Some(b),
            "the lead is the curve clicked"
        );
        select_series_by_click(&mut view, c, right, &spec);
        assert_eq!(view.selected_series_set(), vec![c]);
    }

    /// Shift + click takes the range from the anchor, clipped to the layer's
    /// curves, and the lead is the curve clicked (#705). Witness: the anchor not
    /// kept by `select_series_set`: the range starts at the lead.
    #[test]
    fn a_shift_click_takes_the_range_from_the_anchor() {
        let (_project, _graph, spec, _model) = three_series();
        let (a, b, c) = (
            SeriesRef::new(0, 0),
            SeriesRef::new(0, 1),
            SeriesRef::new(0, 2),
        );
        let mut view = GraphView::new();
        view.select_series(Some(a), &spec);
        let shift = stokesforge_app_state::click_select::Click {
            shift: true,
            ..Default::default()
        };
        select_series_by_click(&mut view, c, shift, &spec);
        assert_eq!(view.selected_series_set(), vec![a, b, c]);
        assert_eq!(view.selected_series(), Some(c));
        select_series_by_click(&mut view, b, shift, &spec);
        assert_eq!(
            view.selected_series_set(),
            vec![a, b],
            "from the anchor, not the lead"
        );
    }

    /// #169: the selected series is a list row — pale accent background under
    /// the checkbox, the swatch and the name, accent bar on the left, name in
    /// bold —, as in the Project Manager; no longer the `selection.bg_fill`
    /// of a button. Witness: the unselected series.
    #[test]
    fn the_selected_series_is_a_list_row_with_a_bar() {
        let (project, _graph, spec, model) = three_series();
        let ctx = stokesforge_ui_testkit::context();
        image(&ctx, project.tree(), Some(&model), Some(&spec), Vec::new());
        let (output, _, _) = image(&ctx, project.tree(), Some(&model), Some(&spec), Vec::new());
        let rects = |fill: egui::Color32| -> Vec<(usize, egui::Rect)> {
            output
                .shapes
                .iter()
                .enumerate()
                .filter_map(|(index, shape)| match &shape.shape {
                    egui::Shape::Rect(rect) if rect.fill == fill => Some((index, rect.rect)),
                    _ => None,
                })
                .collect()
        };
        let marks = stokesforge_ui_testkit::selected_row_marks(&output.shapes);
        let rows = stokesforge_ui_testkit::selected_row_backgrounds(&output.shapes);
        assert_eq!(rows.len(), 1, "a single selected row: {rows:?}");
        assert_eq!(marks.len(), 1, "a single bar: {marks:?}");
        let (row_index, row) = rows[0];
        let mark = marks[0];
        assert_eq!(mark.left(), row.left(), "the bar is at the left of the row");
        assert_eq!(mark.height(), row.height());
        let first = text_center(&output, "First");
        assert!(row.y_range().contains(first.y), "the row carries the name");
        assert!(row.left() < first.x - 30.0, "and the checkbox, the swatch");
        assert!(
            row.right() > 400.0,
            "over the whole remaining width: {row:?}"
        );
        let first_index = output
            .shapes
            .iter()
            .position(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == "First"))
            .unwrap();
        assert!(
            row_index < first_index,
            "the background goes under the name"
        );
        let button_fill = ctx.global_style().visuals.selection.bg_fill;
        assert!(rects(button_fill).is_empty(), "no more button background");
        let painted_texts = stokesforge_ui_testkit::texts(&output.shapes);
        let is_bold = |name: &str| painted_texts.iter().any(|t| t.text == name && t.bold);
        assert!(is_bold("First"), "the selected series is bold");
        assert!(
            !is_bold("Second") && !is_bold("Last"),
            "witness: the others"
        );
    }

    /// #737: on a layer, "Series" or "Axes" header, the collapse triangle (and
    /// so the tree connector) is level with the label, in a row of
    /// `LIST_ROW_HEIGHT`. Witness: the row height raised inside `show_header`
    /// only: the triangle sits above the label.
    #[test]
    fn the_triangle_of_a_header_row_is_level_with_its_label() {
        use stokesforge_widgets::list_row::LIST_ROW_HEIGHT;
        let (project, graph, spec, _) = layers(1, None);
        let settings = ObjectManagerSettings {
            show_scales: true,
            ..ObjectManagerSettings::default()
        };
        for target in [T::Panel(0), T::Group(0), T::Axes(0)] {
            let model = stokesforge_app_state::object_manager::object_tree_with_selection(
                project.tree(),
                graph,
                Some(target),
                Shown {
                    scales: true,
                    objects: true,
                    ..Shown::BASE
                },
            )
            .unwrap();
            let ctx = stokesforge_ui_testkit::context();
            ctx.all_styles_mut(|style| style.animation_time = 0.0);
            let mut output = None;
            for _ in 0..3 {
                output = Some(frame_of(&ctx, egui::vec2(600.0, 500.0), Vec::new(), |ui| {
                    object_manager_contents(
                        ui,
                        project.tree(),
                        Some(&model),
                        Some(&spec),
                        settings,
                        &mut None,
                        &mut Vec::new(),
                    );
                }));
            }
            let output = output.unwrap();
            let marks = stokesforge_ui_testkit::selected_row_marks(&output.shapes);
            assert_eq!(marks.len(), 1, "{target:?}: one selected row");
            let row = marks[0];
            assert_eq!(row.height(), LIST_ROW_HEIGHT, "{target:?}");
            let on_row = |y: &f32| row.y_range().contains(*y);
            let labels: Vec<f32> = output
                .shapes
                .iter()
                .filter_map(|item| match &item.shape {
                    egui::Shape::Text(text) if !text.galley.text().is_empty() => {
                        Some(text.pos.y + text.galley.rect.center().y)
                    }
                    _ => None,
                })
                .filter(on_row)
                .collect();
            // The triangle is the only closed three-point path.
            let triangles: Vec<f32> = output
                .shapes
                .iter()
                .filter_map(|item| match &item.shape {
                    egui::Shape::Path(path) if path.closed && path.points.len() == 3 => {
                        Some(item.shape.visual_bounding_rect().center().y)
                    }
                    _ => None,
                })
                .filter(on_row)
                .collect();
            assert_eq!((labels.len(), triangles.len()), (1, 1), "{target:?}");
            assert!(
                (triangles[0] - labels[0]).abs() <= 0.5,
                "{target:?}: triangle at {}, label at {}",
                triangles[0],
                labels[0]
            );
        }
    }

    /// #170, point 5: a selected group, series and free object paint a
    /// background of the same height, `LIST_ROW_HEIGHT`; the L connectors
    /// (#112) aim at the center of that height. Witness: without the imposed
    /// height, the row falls back to that of its widgets (18 px) and the test
    /// fails.
    #[test]
    fn group_series_and_object_have_the_same_row_height() {
        use stokesforge_widgets::list_row::LIST_ROW_HEIGHT;
        let (mut project, graph, mut spec, _) = three_series();
        let panel = spec.panels.get_mut(0).unwrap();
        panel.series[1].group = Some(1);
        panel.series[2].group = Some(1);
        assert!(panel.rename_group(1, "Sets"));
        panel
            .shapes
            .push(ShapeSpec::new(ShapeKind::Rectangle, 0.0, 0.0, 1.0, 1.0));
        project
            .set_plot_spec(graph, spec.clone())
            .expect("spec with group and shape");
        let settings = ObjectManagerSettings {
            objects_open: true,
            ..ObjectManagerSettings::default()
        };
        let targets = [
            ("layer", T::Panel(0)),
            ("series header", T::Group(0)),
            (
                "group",
                T::SeriesGroup(stokesforge_plot::SeriesGroupRef::new(0, 1)),
            ),
            ("series", T::Series(SeriesRef::new(0, 0))),
            ("object", T::Shape(ShapeRef { panel: 0, index: 0 })),
        ];
        for (kind, target) in targets {
            let model = stokesforge_app_state::object_manager::object_tree_with_selection(
                project.tree(),
                graph,
                Some(target),
                stokesforge_app_state::object_manager::Shown::BASE,
            )
            .unwrap();
            let ctx = stokesforge_ui_testkit::context();
            let mut actions = Vec::new();
            let mut output = None;
            for _ in 0..3 {
                output = Some(frame_of(&ctx, egui::vec2(600.0, 500.0), Vec::new(), |ui| {
                    object_manager_contents(
                        ui,
                        project.tree(),
                        Some(&model),
                        Some(&spec),
                        settings,
                        &mut None,
                        &mut actions,
                    );
                }));
            }
            let output = output.unwrap();
            let backgrounds = stokesforge_ui_testkit::selected_row_marks(&output.shapes);
            assert_eq!(backgrounds.len(), 1, "{kind}: one selected row");
            assert_eq!(backgrounds[0].height(), LIST_ROW_HEIGHT, "{kind}");
            // The background imposes its minimum height: the row itself must
            // fill it, so the row's text is centered in the background.
            let centers: Vec<f32> = output
                .shapes
                .iter()
                .filter_map(|item| match &item.shape {
                    egui::Shape::Text(text) if !text.galley.text().is_empty() => {
                        let y = text.pos.y + text.galley.rect.center().y;
                        backgrounds[0].y_range().contains(y).then_some(y)
                    }
                    _ => None,
                })
                .collect();
            assert!(!centers.is_empty(), "{kind}: a text on the row");
            for y in centers {
                assert!(
                    (y - backgrounds[0].center().y).abs() < 1.0,
                    "{kind}: text at {y}, row centered at {}",
                    backgrounds[0].center().y
                );
            }
        }
    }

    /// Three series, the last two in a group named "Sets" (#197), and the
    /// Object Manager tree of that graph.
    fn named_group() -> (
        Project,
        NodeId,
        PlotSpec,
        stokesforge_app_state::object_manager::ObjectTree,
    ) {
        let (mut project, graph, mut spec, _) = three_series();
        let panel = spec.panels.get_mut(0).unwrap();
        panel.series[1].group = Some(1);
        panel.series[2].group = Some(1);
        assert!(panel.rename_group(1, "Sets"));
        project
            .set_plot_spec(graph, spec.clone())
            .expect("spec with group");
        let model = stokesforge_app_state::object_manager::object_tree(project.tree(), graph, None)
            .unwrap();
        (project, graph, spec, model)
    }

    /// #177, #197: a group is a parent node like the others — a header that
    /// carries its name, then its series in a branch, further right than the
    /// header; a single series stays one level up.
    #[test]
    fn a_group_is_a_parent_node_whose_members_are_in_a_branch() {
        let (project, _, spec, model) = named_group();
        let ctx = stokesforge_ui_testkit::context();
        image(&ctx, project.tree(), Some(&model), Some(&spec), Vec::new());
        let (output, _, _) = image(&ctx, project.tree(), Some(&model), Some(&spec), Vec::new());
        let single = text_center(&output, "First");
        let member = text_center(&output, "Second");
        let header = text_center(&output, "Sets");
        assert!(
            header.y > single.y && header.y < member.y,
            "the header precedes its members: {header:?}"
        );
        assert!(
            member.x > header.x && text_center(&output, "Last").x > header.x,
            "the members are further right than the header"
        );
        assert_eq!(
            stokesforge_ui_testkit::texts(&output.shapes)
                .iter()
                .filter(|t| t.text == tr!("curve-group-name", number = 1))
                .count(),
            0,
            "the given name replaces \"Group 1\" everywhere"
        );
    }

    /// #197: collapsing a group hides its rows, never its curves — the group's
    /// visibility checkbox is mixed when its members differ.
    #[test]
    fn collapsing_a_group_hides_its_rows_and_not_its_curves() {
        let (project, _, mut spec, _) = named_group();
        spec.panels.get_mut(0).unwrap().series[2].visible = false;
        let mut project = project;
        let graph = project.tree().node(project.root()).unwrap().children()[0];
        project.set_plot_spec(graph, spec.clone()).unwrap();
        let model = stokesforge_app_state::object_manager::object_tree(project.tree(), graph, None)
            .unwrap();
        let ctx = stokesforge_ui_testkit::context();
        ctx.all_styles_mut(|style| style.animation_time = 0.0);
        let paint = |events| image(&ctx, project.tree(), Some(&model), Some(&spec), events);
        paint(Vec::new());
        let (output, _, _) = paint(Vec::new());
        let header = text_center(&output, "Sets");
        let target = stokesforge_plot::SeriesGroupRef::new(0, 1);
        let state = T::SeriesGroup(target).visibility(&spec);
        assert!(state.mixed && !state.checked, "mixed checkbox: {state:?}");
        // The collapse triangle of the header's row, where it is painted.
        let arrow = output
            .shapes
            .iter()
            .filter_map(|item| match &item.shape {
                egui::Shape::Path(path) if path.closed && path.points.len() == 3 => {
                    Some(item.shape.visual_bounding_rect().center())
                }
                _ => None,
            })
            .find(|triangle| (triangle.y - header.y).abs() < 6.0)
            .expect("triangle of the group header");
        click_menu(&paint, arrow, egui::PointerButton::Primary);
        paint(Vec::new());
        let (output, _, _) = paint(Vec::new());
        assert!(
            stokesforge_ui_testkit::texts(&output.shapes)
                .iter()
                .all(|t| t.text != "Second" && t.text != "Last"),
            "the members of a collapsed group are no longer listed"
        );
        assert!(
            stokesforge_ui_testkit::texts(&output.shapes)
                .iter()
                .any(|t| t.text == "First"),
            "witness: the single series stays"
        );
        assert_eq!(
            T::SeriesGroup(target).contents(&spec).len(),
            2,
            "collapsing removes no curve from the group"
        );
    }

    /// #197: the header is selected, opens on double-click and carries the
    /// group gestures on right click — sections of `docs/menus.md`.
    #[test]
    fn a_group_header_is_selected_opens_and_has_its_menu() {
        let (project, graph, spec, model) = named_group();
        let target = stokesforge_plot::SeriesGroupRef::new(0, 1);
        let ctx = stokesforge_ui_testkit::context();
        ctx.all_styles_mut(|style| style.animation_time = 0.0);
        let paint = |events| image(&ctx, project.tree(), Some(&model), Some(&spec), events);
        paint(Vec::new());
        let (output, _, _) = paint(Vec::new());
        let header = text_center(&output, "Sets");
        let (_, actions, requests) = click_menu(&paint, header, egui::PointerButton::Primary);
        assert!(actions.is_empty());
        assert!(requests
            .iter()
            .any(|r| matches!(r, ObjectManagerRequest::Select(T::SeriesGroup(g)) if *g == target)));
        // Right click: the group's menu.
        click_menu(&paint, header, egui::PointerButton::Secondary);
        let output = paint(Vec::new()).0;
        use stokesforge_ui_testkit::painted;
        for entry in [
            tr!("action-select-group-series"),
            tr!("action-rename-group"),
            tr!("action-ungroup-series"),
            tr!("action-delete-content"),
            tr!("action-properties"),
        ] {
            assert!(painted(&output, &entry), "{entry}");
        }
        let (_, actions, _) = click_menu(
            &paint,
            text_center(&output, &tr!("action-ungroup-series")),
            egui::PointerButton::Primary,
        );
        assert_eq!(
            actions,
            vec![Action::UngroupSeries {
                graph,
                group: target
            }]
        );
    }

    /// #197: renaming a group is done in place, in the tree — Enter commits in
    /// one action, an unchanged name emits none.
    #[test]
    fn renaming_a_group_in_place_emits_one_action_on_commit() {
        let (project, graph, spec, model) = named_group();
        let target = stokesforge_plot::SeriesGroupRef::new(0, 1);
        let ctx = stokesforge_ui_testkit::context();
        let paint = |events| image(&ctx, project.tree(), Some(&model), Some(&spec), events);
        paint(Vec::new());
        open_group_name_editor(&ctx, &spec, graph, target);
        paint(Vec::new());
        paint(Vec::new());
        paint(vec![egui::Event::Text("Blanks".into())]);
        let (_, actions, _) = paint(vec![key(egui::Key::Enter, egui::Modifiers::NONE)]);
        assert_eq!(
            actions,
            vec![Action::RenameSeriesGroup {
                graph,
                group: target,
                name: "Blanks".into()
            }]
        );
        assert!(
            group_rename_of(&ctx, graph, target).is_none(),
            "the editor closes"
        );
    }

    /// A graph of two layers ("Curve 0" in the first, "Curve 1" in the second),
    /// with `selected` as the series selected in the figure.
    fn two_layers(
        selected: Option<SeriesRef>,
    ) -> (
        Project,
        NodeId,
        PlotSpec,
        stokesforge_app_state::object_manager::ObjectTree,
    ) {
        layers(2, selected)
    }

    /// A graph of `count` layers, each with one series "Curve <column>".
    fn layers(
        count: usize,
        selected: Option<SeriesRef>,
    ) -> (
        Project,
        NodeId,
        PlotSpec,
        stokesforge_app_state::object_manager::ObjectTree,
    ) {
        let mut project = Project::new("Objects").unwrap();
        let root = project.root();
        let layer = |column: usize| {
            let mut panel = PanelSpec::at(0, column);
            let mut series = SeriesSpec::new(NodeId::from_raw(900));
            series.name = format!("Curve {column}");
            panel.series.push(series);
            panel
        };
        let spec = PlotSpec::default().with_panels(Panels::new((0..count).map(layer)));
        let graph = project.add_graph(root, None, spec.clone()).unwrap();
        let model =
            stokesforge_app_state::object_manager::object_tree(project.tree(), graph, selected)
                .unwrap();
        (project, graph, spec, model)
    }

    /// A graph and its view, painted the way `object_manager_body` paints it:
    /// the model is rebuilt every frame from the view (`selected_tree_target`),
    /// and the requests of every frame are applied to the view as the app does
    /// (#737). Real pointer clicks; nothing plants the focus.
    struct ViewBench {
        project: Project,
        graph: NodeId,
        spec: PlotSpec,
        view: std::cell::RefCell<GraphView>,
        ctx: egui::Context,
        settings: ObjectManagerSettings,
    }

    type Frame = (egui::FullOutput, Vec<Action>, Vec<ObjectManagerRequest>);

    impl ViewBench {
        /// `count` layers of one curve each ("Curve 0", "Curve 1"...), the
        /// scales listed so that the "Axes" headers exist.
        fn new(count: usize) -> Self {
            Self::new_with(count, false)
        }

        /// [`Self::new`], with the "Axes" groups unfolded when `axes_open`.
        fn new_with(count: usize, axes_open: bool) -> Self {
            let (project, graph, spec, _) = layers(count, None);
            Self::build(project, graph, spec, axes_open)
        }

        fn of(project: Project, graph: NodeId, spec: PlotSpec) -> Self {
            Self::build(project, graph, spec, false)
        }

        fn build(project: Project, graph: NodeId, spec: PlotSpec, axes_open: bool) -> Self {
            let ctx = stokesforge_ui_testkit::context();
            ctx.all_styles_mut(|style| style.animation_time = 0.0);
            let bench = Self {
                project,
                graph,
                spec,
                view: std::cell::RefCell::new(GraphView::new()),
                ctx,
                settings: ObjectManagerSettings {
                    show_scales: true,
                    axes_open,
                    ..Default::default()
                },
            };
            bench.paint(Vec::new());
            bench
        }

        /// One frame; its requests are applied to the view before it returns.
        fn paint(&self, events: Vec<egui::Event>) -> Frame {
            let model = {
                let view = self.view.borrow();
                let selection = selected_tree_target(&view);
                let mut model = stokesforge_app_state::object_manager::object_tree_with_selection(
                    self.project.tree(),
                    self.graph,
                    selection,
                    Shown::from(self.settings),
                )
                .unwrap();
                let set = selected_manager_set(&view);
                if let Some(lead) = selection.filter(|lead| set.len() > 1 && set.contains(lead)) {
                    model.mark(lead, &set);
                }
                model
            };
            let mut actions = Vec::new();
            let mut requests = Vec::new();
            let output = frame_of(&self.ctx, egui::vec2(600.0, 500.0), events, |ui| {
                requests = object_manager_contents(
                    ui,
                    self.project.tree(),
                    Some(&model),
                    Some(&self.spec),
                    self.settings,
                    &mut None,
                    &mut actions,
                );
            });
            for request in requests.clone() {
                apply_object_request(
                    &self.ctx,
                    &mut self.view.borrow_mut(),
                    self.project.tree(),
                    self.graph,
                    request,
                    &mut actions,
                );
            }
            (output, actions, requests)
        }

        /// A real click on the text `text` as painted now; the requests of the
        /// click, then one frame to settle.
        fn click_with(
            &self,
            text: &str,
            button: egui::PointerButton,
            modifiers: egui::Modifiers,
        ) -> Vec<ObjectManagerRequest> {
            let pos = text_center(&self.paint(Vec::new()).0, text);
            let event = |pressed| egui::Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers,
            };
            self.paint(vec![
                egui::Event::ModifiersChanged(modifiers),
                egui::Event::PointerMoved(pos),
            ]);
            self.paint(vec![event(true)]);
            let requests = self.paint(vec![event(false)]).2;
            self.paint(vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)]);
            requests
        }

        fn click(&self, text: &str) -> Vec<ObjectManagerRequest> {
            self.click_with(text, egui::PointerButton::Primary, egui::Modifiers::NONE)
        }

        /// A frame with `events`, once the panel has settled.
        fn press(&self, key_name: egui::Key) -> Frame {
            self.paint(Vec::new());
            self.paint(vec![key(key_name, egui::Modifiers::NONE)])
        }

        /// The selected rows painted now: their accent bars, and the texts
        /// written in bold.
        fn selected(&self) -> (usize, Vec<String>) {
            let output = self.paint(Vec::new()).0;
            let bold = stokesforge_ui_testkit::texts(&output.shapes)
                .into_iter()
                .filter(|t| t.bold)
                .map(|t| t.text)
                .collect();
            (
                stokesforge_ui_testkit::selected_row_marks(&output.shapes).len(),
                bold,
            )
        }
    }

    impl ViewBench {
        /// Folds or unfolds the node whose header reads `text`: a click on the
        /// triangle of its row.
        fn toggle(&self, text: &str) {
            self.click_triangle(text);
            self.paint(Vec::new());
        }

        /// The click of [`Self::toggle`], with no frame after it.
        fn click_triangle(&self, text: &str) {
            let output = self.paint(Vec::new()).0;
            let y = text_center(&output, text).y;
            let pos = output
                .shapes
                .iter()
                .filter_map(|item| match &item.shape {
                    egui::Shape::Path(path) if path.closed && path.points.len() == 3 => {
                        Some(item.shape.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            let pos = *pos
                .iter()
                .find(|triangle| (triangle.y - y).abs() < 6.0)
                .unwrap_or_else(|| panic!("{text} at {y}: triangles {pos:?}"));
            let event = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            self.paint(vec![egui::Event::PointerMoved(pos)]);
            self.paint(vec![event(true)]);
            self.paint(vec![event(false)]);
        }
    }

    fn lit(text: &str) -> (usize, Vec<String>) {
        (1, vec![text.to_string()])
    }

    /// #737: the row of what is selected, hidden in a folded node, lights the
    /// nearest visible ancestor in its place, and the row again once unfolded.
    /// A row that does not exist lights nothing.
    /// Witness: `stand_in` answering false.
    #[test]
    fn a_folded_selection_lights_its_nearest_visible_ancestor() {
        use stokesforge_render_egui::TreeNode;
        let bench = ViewBench::new(2);
        let series = tr!("object-manager-group");
        let axes = tr!("object-manager-axes");
        bench
            .view
            .borrow_mut()
            .select_series(Some(SeriesRef::new(0, 0)), &bench.spec);
        assert_eq!(bench.selected(), lit("Curve 0"));
        // The first "Series" row is that of layer 1.
        bench.toggle(&series);
        assert_eq!(bench.selected(), lit(&series));
        bench.toggle(&series);
        assert_eq!(bench.selected(), lit("Curve 0"), "unfolded");
        bench.toggle(&layer_text(1));
        assert_eq!(bench.selected(), lit(&layer_text(1)));

        // An axis: "Axes" is folded by default.
        let mut bench = ViewBench::new(1);
        bench
            .view
            .borrow_mut()
            .choose_tree_node(Some(TreeNode::Axis(0, stokesforge_plot::AxisSide::Bottom)));
        assert_eq!(bench.selected(), lit(&axes));
        bench.toggle(&axes);
        let (count, bold) = bench.selected();
        assert_eq!(count, 1, "the axis row: {bold:?}");
        assert_ne!(bold, vec![axes]);
        bench.settings.show_scales = false;
        assert_eq!(bench.selected(), (0, Vec::new()), "Show Axes off");

        // "Axes" chosen, then Show Axes off with the layer folded: the header
        // is not listed, so nothing stands in for it.
        bench.settings.show_scales = true;
        bench
            .view
            .borrow_mut()
            .choose_tree_node(Some(TreeNode::Axes(0)));
        bench.toggle(&layer_text(1));
        assert_eq!(bench.selected(), lit(&layer_text(1)), "folded on Axes");
        bench.settings.show_scales = false;
        assert_eq!(bench.selected(), (0, Vec::new()), "no Axes row");

        // A text selected with Show Objects off has no row either.
        let (mut project, graph, mut spec, _) = layers(1, None);
        spec.panels
            .get_mut(0)
            .unwrap()
            .annotations
            .push(stokesforge_plot::AnnotationSpec::new("Peak", 0.0, 0.0));
        project.set_plot_spec(graph, spec.clone()).unwrap();
        let mut bench = ViewBench::of(project, graph, spec);
        bench.settings.show_objects = false;
        bench.view.borrow_mut().select_annotation(
            Some(stokesforge_render_egui::AnnotationRef { panel: 0, index: 0 }),
            &bench.spec,
        );
        assert_eq!(bench.selected(), (0, Vec::new()), "Show Objects off");
    }

    /// #738: a selected title lights the folded "Titles and Legend" header,
    /// and the layer row when the titles are not listed; the graph title, under
    /// no node, then lights nothing (#760). Witness: `title_selected` ignored by
    /// the layer row.
    #[test]
    fn a_hidden_selected_title_lights_its_nearest_row() {
        use stokesforge_app_state::object_manager::VisibilityTarget as T;
        use stokesforge_plot::TextTarget;
        let (mut project, graph, mut spec, _) = layers(1, None);
        spec.title = "Big".to_string();
        spec.panels.get_mut(0).unwrap().title = "Top".to_string();
        project.set_plot_spec(graph, spec.clone()).unwrap();
        let mut bench = ViewBench::of(project, graph, spec);
        let titles = tr!("object-manager-titles");
        let select = |bench: &ViewBench, text| {
            select_manager_target(
                &mut bench.view.borrow_mut(),
                Some(T::Text(text)),
                &bench.spec,
            );
        };

        select(&bench, TextTarget::PanelTitle { panel: 0 });
        assert_eq!(bench.selected(), lit(&titles), "category folded");
        bench.toggle(&titles);
        assert_eq!(bench.selected(), lit(&tr!("object-manager-layer-title")));
        bench.settings.show_titles = false;
        assert_eq!(bench.selected(), lit(&layer_text(1)), "not listed");
        bench.toggle(&layer_text(1));
        assert_eq!(bench.selected(), lit(&layer_text(1)), "layer folded");

        select(&bench, TextTarget::Title);
        assert_eq!(bench.selected(), (0, Vec::new()), "graph title not listed");
        bench.settings.show_titles = true;
        assert_eq!(bench.selected(), lit(&tr!("object-manager-graph-title")));
    }

    /// #760: the graph has no row of its own; its title, which has no fold
    /// arrow, is the first row, level with the layers. Witness: the title
    /// painted without `indent`.
    #[test]
    fn the_tree_starts_with_the_graph_title_level_with_the_layers() {
        use stokesforge_app_state::object_manager::VisibilityTarget as T;
        use stokesforge_plot::TextTarget;
        let (mut project, graph, mut spec, _) = layers(2, None);
        spec.title = "Big".to_string();
        project.set_plot_spec(graph, spec.clone()).unwrap();
        let bench = ViewBench::of(project, graph, spec);
        let strip = |target| {
            select_manager_target(&mut bench.view.borrow_mut(), Some(target), &bench.spec);
            bench.paint(Vec::new());
            let output = bench.paint(Vec::new()).0;
            let name = bench.project.tree().node(graph).unwrap().name();
            assert!(!stokesforge_ui_testkit::painted(&output, name), "{name}");
            stokesforge_ui_testkit::selected_row_marks(&output.shapes)[0]
        };
        // The layer first: a selected title hides the chosen layer.
        let layer = strip(T::Panel(0));
        let title = strip(T::Text(TextTarget::Title));
        assert!(
            (title.left() - layer.left()).abs() < 0.1,
            "{title:?} {layer:?}"
        );
        assert!(title.bottom() <= layer.top() + 0.5, "{title:?} {layer:?}");
    }

    /// #737: while a node folds, its rows are still painted, so it does not
    /// light yet: never two highlighted rows. Witness: `stand_in` reading
    /// `is_open` alone.
    #[test]
    fn a_folding_node_lights_only_once_its_rows_are_gone() {
        let bench = ViewBench::new(1);
        bench.click("Curve 0");
        bench.ctx.all_styles_mut(|style| style.animation_time = 0.2);
        let series = tr!("object-manager-group");
        bench.click_triangle(&series);
        let mut frames = Vec::new();
        for _ in 0..30 {
            frames.push(bench.selected());
        }
        assert!(frames.iter().all(|(count, _)| *count == 1), "{frames:?}");
        assert_eq!(frames.first(), Some(&lit("Curve 0")), "still folding");
        assert_eq!(frames.last(), Some(&lit(&series)));
    }

    /// The accent bar of the one selected row of `output`, and where the
    /// content of that row starts: the leftmost thing painted in its height,
    /// the bar and the background aside.
    fn row_content_left(output: &egui::FullOutput) -> (egui::Rect, f32) {
        let marks = stokesforge_ui_testkit::selected_row_marks(&output.shapes);
        assert_eq!(marks.len(), 1, "one selected row");
        let mark = marks[0];
        let background = stokesforge_ui_testkit::selected_row_backgrounds(&output.shapes)[0].0;
        let left = output
            .shapes
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != background && *index != background + 1)
            .filter(|(_, item)| match &item.shape {
                egui::Shape::Text(text) => !text.galley.text().is_empty(),
                _ => true,
            })
            .map(|(_, item)| item.shape.visual_bounding_rect())
            // The panel's own frame is taller than the row, the collapse
            // triangle and the tree lines are left of it.
            .filter(|rect| mark.y_range().contains(rect.center().y))
            .filter(|rect| rect.height() <= mark.height() && rect.left() >= mark.left() - 0.5)
            .map(|rect| rect.left())
            .fold(f32::INFINITY, f32::min);
        (mark, left)
    }

    /// #737, #760: on every selected row the content starts clear of the
    /// accent strip, by the padding of a list row and no more, and every checkbox
    /// is at the same distance from it, with or without a fold arrow. Witness: one
    /// row back to a bare `horizontal`; the "Objects" label padded twice; the
    /// checkbox of a header at the height before the row's.
    #[test]
    fn every_selected_row_is_clear_of_the_accent_strip() {
        use stokesforge_app_state::object_manager::{AxisRef, VisibilityTarget as T};
        use stokesforge_plot::{AxisSide, SeriesGroupRef, ShapeKind, ShapeSpec, TextTarget};
        let fresh = || {
            let (mut project, graph, mut spec, _) = three_series();
            spec.title = "Big".to_string();
            let panel = spec.panels.get_mut(0).unwrap();
            panel.title = "Top".to_string();
            panel.series[1].group = Some(1);
            panel.series[2].group = Some(1);
            assert!(panel.rename_group(1, "Sets"));
            panel
                .shapes
                .push(ShapeSpec::new(ShapeKind::Rectangle, 0.0, 0.0, 1.0, 1.0));
            project.set_plot_spec(graph, spec.clone()).unwrap();
            ViewBench::of(project, graph, spec)
        };
        let select = |bench: &ViewBench, target: T| {
            select_manager_target(&mut bench.view.borrow_mut(), Some(target), &bench.spec);
        };
        let group = SeriesGroupRef::new(0, 1);
        let axis = AxisRef {
            panel: 0,
            side: AxisSide::Bottom,
        };
        let shape = T::Shape(ShapeRef { panel: 0, index: 0 });
        type SetUp<'a> = &'a dyn Fn(&mut ViewBench);
        let cases: [(&str, SetUp<'_>); 11] = [
            ("graph title", &|bench| {
                select(bench, T::Text(TextTarget::Title))
            }),
            ("layer", &|bench| select(bench, T::Panel(0))),
            ("Series", &|bench| select(bench, T::Group(0))),
            ("Axes", &|bench| select(bench, T::Axes(0))),
            ("Titles, lit", &|bench| {
                select(bench, T::Text(TextTarget::PanelTitle { panel: 0 }));
                bench.toggle(&tr!("object-manager-titles"));
            }),
            ("Objects, lit", &|bench| select(bench, shape)),
            ("group", &|bench| select(bench, T::SeriesGroup(group))),
            ("group renaming", &|bench| {
                select(bench, T::SeriesGroup(group));
                open_group_name_editor(&bench.ctx, &bench.spec, bench.graph, group);
            }),
            ("curve", &|bench| {
                select(bench, T::Series(SeriesRef::new(0, 0)))
            }),
            ("axis", &|bench| {
                bench.toggle(&tr!("object-manager-axes"));
                select(bench, T::Axis(axis));
            }),
            ("shape", &|bench| {
                bench.toggle(&tr!("object-manager-objects"));
                select(bench, shape);
            }),
        ];
        let mut boxes = Vec::new();
        for (name, set_up) in cases {
            let mut bench = fresh();
            set_up(&mut bench);
            bench.paint(Vec::new());
            let (mark, left) = row_content_left(&bench.paint(Vec::new()).0);
            assert!(left >= mark.right() + 2.0, "{name}: {left} {mark:?}");
            assert!(
                left < mark.left() + 11.0,
                "{name}: padded once, {left} {mark:?}"
            );
            // "Objects" is the one row without a checkbox.
            if name != "Objects, lit" {
                boxes.push((name, left - mark.right()));
            }
        }
        let (_, gap) = boxes[0];
        assert!(
            boxes.iter().all(|(_, at)| (at - gap).abs() < 0.1),
            "{boxes:?}"
        );
    }

    /// #737: a lit ancestor is only a picture, and the keyboard never acts on
    /// a row that is not visible: with one or several curves folded away,
    /// Delete removes neither the layer standing in nor the curves. Witness:
    /// the header setting `lead` from `lit` too (Delete removes layer 1); the
    /// hidden `model.lead` kept as the keyboard target (several curves).
    #[test]
    fn delete_never_removes_the_node_that_stands_in() {
        for curves in [1, 2] {
            let (mut project, graph, mut spec, _) = layers(2, None);
            if curves == 2 {
                let mut series = SeriesSpec::new(NodeId::from_raw(900));
                series.name = "Curve 9".into();
                spec.panels.get_mut(0).unwrap().series.push(series);
                project.set_plot_spec(graph, spec.clone()).unwrap();
            }
            let bench = ViewBench::of(project, graph, spec);
            // The click gives the tree the focus; the curves are then selected.
            bench.click(&layer_text(2));
            bench.toggle(&layer_text(1));
            bench.click(&layer_text(2));
            {
                let mut view = bench.view.borrow_mut();
                view.select_series(Some(SeriesRef::new(0, 0)), &bench.spec);
                if curves == 2 {
                    view.toggle_series(SeriesRef::new(0, 1), &bench.spec);
                }
            }
            assert_eq!(selected_manager_set(&bench.view.borrow()).len(), curves);
            assert_eq!(bench.selected(), lit(&layer_text(1)), "{curves}");
            for (name, modifiers) in [
                (egui::Key::Delete, egui::Modifiers::NONE),
                (egui::Key::Enter, egui::Modifiers::NONE),
                (egui::Key::F2, egui::Modifiers::NONE),
                (egui::Key::ArrowUp, egui::Modifiers::COMMAND),
                (egui::Key::ArrowDown, egui::Modifiers::COMMAND),
                (egui::Key::ArrowDown, egui::Modifiers::SHIFT),
            ] {
                bench.paint(Vec::new());
                let (_, actions, requests) = bench.paint(vec![key(name, modifiers)]);
                assert!(actions.is_empty(), "{curves} {name:?}: {actions:?}");
                assert!(requests.is_empty(), "{curves} {name:?}");
            }
        }
    }

    /// #737: a folded series group stands in for its selected members: one
    /// lights its group only, members in two folded groups light both, and
    /// Delete never removes a group. Witness: the group's `stand_in` answering
    /// false; the hidden `model.lead` kept as the keyboard target.
    #[test]
    #[allow(clippy::single_range_in_vec_init)]
    fn a_folded_series_group_stands_in_for_its_members() {
        for members in [&[0usize][..], &[0, 3]] {
            let (project, graph, spec, _) = six_series(&[0..3, 3..6]);
            let bench = ViewBench::of(project, graph, spec);
            let group = |number: usize| tr!("curve-group-name", number = number);
            bench.click("C0");
            bench.toggle(&group(1));
            bench.toggle(&group(2));
            // The click gives the tree the focus back after the folds.
            bench.click(&tr!("object-manager-group"));
            {
                let mut view = bench.view.borrow_mut();
                view.select_series(Some(SeriesRef::new(0, members[0])), &bench.spec);
                for member in &members[1..] {
                    view.toggle_series(SeriesRef::new(0, *member), &bench.spec);
                }
            }
            let names: Vec<String> = (1..=members.len()).map(group).collect();
            assert_eq!(bench.selected(), (members.len(), names));
            let (_, actions, requests) = bench.press(egui::Key::Delete);
            assert!(actions.is_empty(), "{members:?}: {actions:?}");
            assert!(requests.is_empty(), "{members:?}");
        }
    }

    /// #737: free texts under the folded "Objects" light it, several of them
    /// once; ↑ and ↓ start from the lit row. Witness: the arrows ignoring
    /// `stand`: ↓ goes to the first row, ↑ to the last.
    #[test]
    fn the_arrows_start_from_the_lit_row() {
        let (mut project, graph, mut spec, _) = layers(2, None);
        let panel = spec.panels.get_mut(0).unwrap();
        for name in ["Peak", "Dip"] {
            panel
                .annotations
                .push(stokesforge_plot::AnnotationSpec::new(name, 0.0, 0.0));
        }
        project.set_plot_spec(graph, spec.clone()).unwrap();
        let bench = ViewBench::of(project, graph, spec);
        let objects = tr!("object-manager-objects");
        bench.click(&layer_text(2));
        let text = stokesforge_render_egui::AnnotationRef { panel: 0, index: 0 };
        {
            let mut view = bench.view.borrow_mut();
            view.select_annotation(Some(text), &bench.spec);
            view.toggle_object(
                stokesforge_render_egui::ObjectRef::Annotation(
                    stokesforge_render_egui::AnnotationRef { panel: 0, index: 1 },
                ),
                &bench.spec,
            );
            view.toggle_object(
                stokesforge_render_egui::ObjectRef::Annotation(text),
                &bench.spec,
            );
            view.toggle_object(
                stokesforge_render_egui::ObjectRef::Annotation(text),
                &bench.spec,
            );
        }
        assert_eq!(selected_manager_set(&bench.view.borrow()).len(), 2);
        assert_eq!(bench.selected(), lit(&objects), "both under one node");

        bench
            .view
            .borrow_mut()
            .select_annotation(Some(text), &bench.spec);
        assert_eq!(bench.selected(), lit(&objects));
        let (_, _, requests) = bench.press(egui::Key::ArrowDown);
        assert!(matches!(
            requests[..],
            [ObjectManagerRequest::Select(T::Panel(1))]
        ));

        // ↑ from "Objects": the listed row above it, the "Axes" header.
        bench
            .view
            .borrow_mut()
            .select_annotation(Some(text), &bench.spec);
        let (_, _, requests) = bench.press(egui::Key::ArrowUp);
        assert!(matches!(
            requests[..],
            [ObjectManagerRequest::Select(T::Axes(0))]
        ));

        // From a listed header: the row above the "Series" of layer 1. The
        // click after the fold gives the tree the focus back.
        bench.toggle(&tr!("object-manager-group"));
        bench.click(&layer_text(2));
        bench
            .view
            .borrow_mut()
            .select_series(Some(SeriesRef::new(0, 0)), &bench.spec);
        let (_, _, requests) = bench.press(egui::Key::ArrowUp);
        assert!(matches!(
            requests[..],
            [ObjectManagerRequest::Select(T::Panel(0))]
        ));
    }

    fn layer_text(index: usize) -> String {
        tr!("object-manager-layer", index = index)
    }

    /// Clicks the headers of `clicks` in turn on a graph of `count` layers, then
    /// presses Delete with nothing selected in the figure (#357, #723, #726,
    /// #737). Nothing plants the focus: only the clicks give it.
    fn click_headers_then_delete(count: usize, clicks: &[String]) -> (NodeId, Vec<Action>) {
        let bench = ViewBench::new(count);
        for text in clicks {
            bench.click(text);
        }
        let (_, actions, _) = bench.press(egui::Key::Delete);
        (bench.graph, actions)
    }

    /// #357, #726, #737: Delete right after a click on a layer row, with nothing
    /// selected in the figure, removes that layer; the click is the real one, it
    /// gives the tree the focus and the layer chosen is the node of the view.
    /// Witnesses: `select_manager_target` never storing the node, or the header
    /// not taking the focus, leaves no action.
    #[test]
    fn delete_after_a_click_on_a_layer_row_removes_that_layer() {
        let (graph, actions) = click_headers_then_delete(2, &[layer_text(2)]);
        assert_eq!(
            actions,
            vec![Action::RemovePlotObject {
                graph,
                target: T::Panel(1),
            }]
        );
    }

    /// #737: a curve selected in the figure after a header hides the header: the
    /// curve alone is the selection and Delete removes it, not the layer.
    /// Two guards, each enough alone: the getter of the view hides the node, and
    /// `selected_tree_target` answers the object first. Witness: removing both
    /// highlights the layer too, and Delete removes it.
    #[test]
    fn a_series_selected_in_the_figure_after_a_layer_header_hides_the_header() {
        let bench = ViewBench::new(2);
        bench.click(&layer_text(2));
        bench
            .view
            .borrow_mut()
            .select_series(Some(SeriesRef::new(0, 0)), &bench.spec);
        assert_eq!(bench.selected(), (1, vec!["Curve 0".to_string()]));
        bench.click("Curve 0");
        let (_, actions, _) = bench.press(egui::Key::Delete);
        assert_eq!(
            actions,
            vec![Action::RemovePlotObject {
                graph: bench.graph,
                target: T::Series(SeriesRef::new(0, 0)),
            }]
        );
    }

    /// #726: a click on a group or axes header after a layer header replaces the
    /// node chosen, Delete removes nothing. Witness: Group and Axes no longer
    /// replace the node makes Delete remove layer 2.
    #[test]
    fn delete_after_a_group_or_axes_header_removes_nothing() {
        for header in [tr!("object-manager-group"), tr!("object-manager-axes")] {
            let (_, actions) = click_headers_then_delete(2, &[layer_text(2), header]);
            assert!(actions.is_empty(), "{actions:?}");
        }
    }

    /// #357, #726: the last layer cannot be removed. Witness: dropping the
    /// `removable` check makes Delete remove layer 1.
    #[test]
    fn delete_after_a_click_on_the_only_layer_removes_nothing() {
        let (_, actions) = click_headers_then_delete(1, &[layer_text(1)]);
        assert!(actions.is_empty(), "{actions:?}");
    }

    /// #726, #737: a series selected in the figure, then a click on the "Layer 2"
    /// header: the selection is gone, the header alone is highlighted and Delete
    /// removes the layer, not the series. Witness: dropping the clearing in
    /// `apply_object_request` makes Delete remove the series.
    #[test]
    fn a_layer_header_click_clears_the_selection_so_delete_removes_the_layer() {
        let bench = ViewBench::new(2);
        bench
            .view
            .borrow_mut()
            .select_series(Some(SeriesRef::new(0, 0)), &bench.spec);
        assert!(selected_manager_target(&bench.view.borrow()).is_some());
        bench.click(&layer_text(2));
        assert_eq!(selected_manager_target(&bench.view.borrow()), None);
        assert_eq!(bench.view.borrow().active_panel(&bench.spec), 1);
        let (_, actions, _) = bench.press(egui::Key::Delete);
        assert_eq!(
            actions,
            vec![Action::RemovePlotObject {
                graph: bench.graph,
                target: T::Panel(1),
            }]
        );
    }

    /// #737: a click on a layer, "Series" or "Axes" header shows exactly one
    /// highlighted row, in bold, that of the header. Witness: painting the header
    /// with `selected` false leaves no highlighted row.
    #[test]
    fn a_selected_header_is_one_highlighted_bold_row() {
        for header in [
            layer_text(2),
            tr!("object-manager-group"),
            tr!("object-manager-axes"),
        ] {
            let bench = ViewBench::new(2);
            assert_eq!(bench.selected(), (0, vec![]), "{header}: nothing yet");
            bench.click(&header);
            assert_eq!(bench.selected(), (1, vec![header.clone()]), "{header}");
        }
    }

    /// #737: a click on an axis row highlights it and clears the curve selection,
    /// like a header. Witness: leaving `T::Axis` out of the clearing of
    /// `apply_object_request` keeps the curve highlighted too; not storing the
    /// node leaves nothing highlighted.
    #[test]
    fn a_click_on_an_axis_row_highlights_it_and_clears_the_curve_selection() {
        let bench = ViewBench::new_with(2, true);
        let axis = tr!("plot-target-axis", side = "bottom");
        bench.click("Curve 0");
        assert_eq!(bench.selected(), (1, vec!["Curve 0".to_string()]));
        bench.click(&axis);
        assert_eq!(bench.selected(), (1, vec![axis.clone()]));
        assert_eq!(selected_manager_target(&bench.view.borrow()), None);
        assert_eq!(
            selected_tree_target(&bench.view.borrow()),
            Some(T::Axis(stokesforge_app_state::object_manager::AxisRef {
                panel: 0,
                side: stokesforge_plot::AxisSide::Bottom,
            }))
        );
        // Delete does nothing on an axis.
        let (_, actions, _) = bench.press(egui::Key::Delete);
        assert!(actions.is_empty(), "{actions:?}");
    }

    /// #737: an axis row, then a curve row: the curve alone. Witness:
    /// `select_manager_target` not clearing the node for an object target.
    #[test]
    fn an_axis_row_then_a_curve_row_leaves_only_the_curve() {
        let bench = ViewBench::new_with(2, true);
        bench.click(&tr!("plot-target-axis", side = "bottom"));
        bench.click("Curve 0");
        assert_eq!(bench.selected(), (1, vec!["Curve 0".to_string()]));
        bench.view.borrow_mut().select_series(None, &bench.spec);
        assert_eq!(bench.selected(), (0, vec![]), "the axis is forgotten");
    }

    /// #726, #737: a click on an axis row with nothing selected only makes the
    /// layer active: the drawing tool stays. Witness: clearing unconditionally
    /// resets it to the pointer.
    #[test]
    fn an_axis_click_with_nothing_selected_keeps_the_tool() {
        let (project, graph, spec, _) = two_layers(None);
        let ctx = stokesforge_ui_testkit::context();
        let mut view = GraphView::new();
        view.set_tool(stokesforge_render_egui::GraphTool::ZoomBox);
        apply_object_request(
            &ctx,
            &mut view,
            project.tree(),
            graph,
            ObjectManagerRequest::Select(T::Axis(stokesforge_app_state::object_manager::AxisRef {
                panel: 1,
                side: stokesforge_plot::AxisSide::Left,
            })),
            &mut Vec::new(),
        );
        assert_eq!(view.tool(), stokesforge_render_egui::GraphTool::ZoomBox);
        assert_eq!(view.active_panel(&spec), 1);
    }

    /// #737: ↓ and ↑ walk the headers with the rows, in reading order; arriving on
    /// a header sends the same Select as a click, so the layer becomes active and
    /// the objects are cleared. Witness: leaving the headers out of `visible`
    /// skips them (↓ from "Layer 2" goes to its curve).
    #[test]
    fn the_arrows_walk_the_headers_in_reading_order() {
        let bench = ViewBench::new(2);
        bench.click(&layer_text(1));
        let mut walked = vec![selected_tree_target(&bench.view.borrow())];
        for _ in 0..7 {
            bench.press(egui::Key::ArrowDown);
            walked.push(selected_tree_target(&bench.view.borrow()));
        }
        assert_eq!(
            walked,
            [
                T::Panel(0),
                T::Group(0),
                T::Series(SeriesRef::new(0, 0)),
                T::Axes(0),
                T::Panel(1),
                T::Group(1),
                T::Series(SeriesRef::new(1, 0)),
                T::Axes(1),
            ]
            .map(Some)
        );
        assert_eq!(bench.view.borrow().active_panel(&bench.spec), 1);
    }

    /// #737: ↓ from "Layer 2" selects its "Series" header; ↑ from the first curve
    /// of layer 1 selects its "Series" header, then the layer, each as a click
    /// does (one highlighted row, the curve cleared). Witness: not pushing the
    /// headers in `visible`.
    #[test]
    fn the_arrows_reach_a_header_as_a_click_does() {
        let bench = ViewBench::new(2);
        bench.click(&layer_text(2));
        let (_, _, requests) = bench.press(egui::Key::ArrowDown);
        assert!(
            requests
                .iter()
                .any(|r| matches!(r, ObjectManagerRequest::Select(T::Group(1)))),
            "↓ from Layer 2"
        );
        let group = tr!("object-manager-group");
        assert_eq!(bench.selected(), (1, vec![group.clone()]));

        bench.click("Curve 0");
        let (_, _, requests) = bench.press(egui::Key::ArrowUp);
        assert!(
            requests
                .iter()
                .any(|r| matches!(r, ObjectManagerRequest::Select(T::Group(0)))),
            "↑ from the first curve"
        );
        assert_eq!(selected_manager_target(&bench.view.borrow()), None);
        assert_eq!(bench.selected(), (1, vec![group]));
        let (_, _, requests) = bench.press(egui::Key::ArrowUp);
        assert!(
            requests
                .iter()
                .any(|r| matches!(r, ObjectManagerRequest::Select(T::Panel(0)))),
            "↑ from the Series header"
        );
        assert_eq!(bench.selected(), (1, vec![layer_text(1)]));
        assert_eq!(bench.view.borrow().active_panel(&bench.spec), 0);
    }

    /// #705, #737: Shift+↓ from a header does nothing: only rows of a kind can
    /// be selected together. Witness: letting a header into the Shift range
    /// makes it send a `SelectSet`.
    #[test]
    fn shift_arrows_on_a_header_do_nothing() {
        let bench = ViewBench::new(2);
        bench.click(&layer_text(1));
        bench.paint(Vec::new());
        let (_, _, requests) = bench.paint(vec![key(egui::Key::ArrowDown, egui::Modifiers::SHIFT)]);
        assert!(
            !requests.iter().any(|r| matches!(
                r,
                ObjectManagerRequest::SelectSet(..) | ObjectManagerRequest::Select(_)
            )),
            "no selection request"
        );
        assert_eq!(
            selected_tree_target(&bench.view.borrow()),
            Some(T::Panel(0))
        );
    }

    /// #737: a series selected, then a header: the header alone is highlighted.
    /// Witness: `apply_object_request` no longer clearing the objects leaves two
    /// highlighted rows (the curve and the header).
    #[test]
    fn a_series_selected_then_a_header_leaves_one_highlighted_row() {
        let bench = ViewBench::new(2);
        bench.click("Curve 0");
        assert_eq!(bench.selected(), (1, vec!["Curve 0".to_string()]));
        bench.click(&layer_text(2));
        assert_eq!(bench.selected(), (1, vec![layer_text(2)]));
    }

    /// #737: a header, then a curve row: the curve alone. Witness:
    /// `select_manager_target` not clearing the node for an object target leaves
    /// the header highlighted too once the curve is deselected, and the layer
    /// header bold now.
    #[test]
    fn a_header_then_a_curve_row_leaves_only_the_curve() {
        let bench = ViewBench::new(2);
        bench.click(&layer_text(2));
        bench.click("Curve 0");
        assert_eq!(bench.selected(), (1, vec!["Curve 0".to_string()]));
        assert_eq!(bench.view.borrow().chosen_tree_node(), None);
        bench.view.borrow_mut().select_series(None, &bench.spec);
        assert_eq!(bench.selected(), (0, vec![]), "the node is forgotten");
    }

    /// #737: a header, then Ctrl+click on a curve: the curve alone and the node
    /// forgotten. Witness: not clearing the node in the `SelectSet` branch brings
    /// the header back when the curve is deselected.
    #[test]
    fn a_header_then_a_ctrl_click_on_a_curve_leaves_the_curve_alone() {
        let bench = ViewBench::new(2);
        bench.click(&layer_text(2));
        let requests = bench.click_with(
            "Curve 0",
            egui::PointerButton::Primary,
            egui::Modifiers::COMMAND,
        );
        assert!(
            requests
                .iter()
                .any(|r| matches!(r, ObjectManagerRequest::SelectSet(..))),
            "the Ctrl+click goes through the shared click rule"
        );
        assert_eq!(bench.selected(), (1, vec!["Curve 0".to_string()]));
        bench.view.borrow_mut().select_series(None, &bench.spec);
        assert_eq!(bench.selected(), (0, vec![]), "no header comes back");
    }

    /// #705, #737: two curves selected show their two rows and no header.
    /// Witness: marking the header too (`selected_tree_target` answering the node
    /// before the objects) shows three.
    #[test]
    fn two_selected_curves_show_their_two_rows_and_no_header() {
        let (project, graph, spec, _) = three_series();
        let bench = ViewBench::of(project, graph, spec);
        bench.click("First");
        bench.click_with(
            "Second",
            egui::PointerButton::Primary,
            egui::Modifiers::COMMAND,
        );
        assert_eq!(
            bench.selected(),
            (2, vec!["First".to_string(), "Second".to_string()])
        );
    }

    /// #737: Enter on a header asks for its properties, like the double-click.
    /// Witness: a header that is not the lead (`*lead = Some(target)` removed)
    /// sends nothing.
    #[test]
    fn enter_on_a_header_asks_for_its_properties() {
        let bench = ViewBench::new(2);
        bench.click(&layer_text(2));
        let (_, _, requests) = bench.press(egui::Key::Enter);
        assert!(
            requests
                .iter()
                .any(|r| matches!(r, ObjectManagerRequest::Properties(T::Panel(1)))),
            "no Properties request"
        );
    }

    /// #737: Enter on a selected "Series" header (clicked first) asks for its
    /// properties, like the double-click.
    #[test]
    fn enter_on_a_series_header_asks_for_its_properties() {
        let bench = ViewBench::new(2);
        bench.click(&tr!("object-manager-group"));
        assert_eq!(bench.selected(), (1, vec![tr!("object-manager-group")]));
        let (_, _, requests) = bench.press(egui::Key::Enter);
        assert!(
            requests
                .iter()
                .any(|r| matches!(r, ObjectManagerRequest::Properties(T::Group(0)))),
            "no Properties request ({} requests)",
            requests.len()
        );
    }

    /// #737: one click on layer 1's "Series" header chooses it when another
    /// header ("Layer 3") was highlighted: the first click is never swallowed.
    #[test]
    fn one_click_on_a_series_header_moves_the_highlight_from_another_header() {
        let bench = ViewBench::new(3);
        bench.click(&layer_text(3));
        assert_eq!(bench.selected(), (1, vec![layer_text(3)]));
        bench.click(&tr!("object-manager-group"));
        assert_eq!(
            selected_tree_target(&bench.view.borrow()),
            Some(T::Group(0))
        );
        assert_eq!(bench.selected(), (1, vec![tr!("object-manager-group")]));
    }

    /// #726: a right-click on a layer header chooses the layer and gives the tree
    /// the keyboard focus, like the rows, and still opens the menu. Witness:
    /// dropping the right-click branch of the header sends no Select
    /// and leaves the tree without focus.
    #[test]
    fn a_right_click_on_a_layer_header_chooses_it_and_takes_the_focus() {
        let (project, graph, spec, model) = two_layers(None);
        let ctx = stokesforge_ui_testkit::context();
        ctx.all_styles_mut(|style| style.animation_time = 0.0);
        let focused = std::cell::Cell::new(false);
        let paint = |events| {
            let mut actions = Vec::new();
            let mut requests = Vec::new();
            let output = frame_of(&ctx, egui::vec2(600.0, 500.0), events, |ui| {
                let anchor = ui.make_persistent_id(("object_manager_keys", graph));
                requests = object_manager_contents(
                    ui,
                    project.tree(),
                    Some(&model),
                    Some(&spec),
                    ObjectManagerSettings::default(),
                    &mut None,
                    &mut actions,
                );
                focused.set(ui.memory(|m| m.focused()) == Some(anchor));
            });
            (output, actions, requests)
        };
        paint(Vec::new());
        let (output, _, _) = paint(Vec::new());
        assert!(!focused.get());
        let row = text_center(&output, &tr!("object-manager-layer", index = 2));
        let (_, _, requests) = click_menu(&paint, row, egui::PointerButton::Secondary);
        assert!(
            requests
                .iter()
                .any(|r| matches!(r, ObjectManagerRequest::Select(T::Panel(1)))),
            "the right-click chooses the layer node"
        );
        let output = paint(Vec::new()).0;
        assert!(focused.get(), "the tree has the keyboard focus");
        assert!(
            stokesforge_ui_testkit::painted(&output, &tr!("action-properties")),
            "the menu is open"
        );
    }

    /// #726: a header click with nothing selected only makes the layer active:
    /// the drawing tool stays. Witness: clearing unconditionally resets it to the
    /// pointer.
    #[test]
    fn a_layer_header_click_with_nothing_selected_keeps_the_tool() {
        let (project, graph, spec, _) = two_layers(None);
        let ctx = stokesforge_ui_testkit::context();
        let mut view = GraphView::new();
        view.set_tool(stokesforge_render_egui::GraphTool::ZoomBox);
        apply_object_request(
            &ctx,
            &mut view,
            project.tree(),
            graph,
            ObjectManagerRequest::Select(T::Panel(1)),
            &mut Vec::new(),
        );
        assert_eq!(view.tool(), stokesforge_render_egui::GraphTool::ZoomBox);
        assert_eq!(view.active_panel(&spec), 1);
    }

    #[test]
    fn the_colored_line_takes_focus_for_delete_and_opens_the_properties() {
        let (project, graph, spec, model) = three_series();
        let ctx = stokesforge_ui_testkit::context();
        let paint = |events| image(&ctx, project.tree(), Some(&model), Some(&spec), events);
        paint(Vec::new());
        let (output, _, _) = paint(Vec::new());
        let text_rect = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "First" => {
                    Some(text.visual_bounding_rect())
                }
                _ => None,
            })
            .unwrap();
        let swatch = egui::pos2(text_rect.left() - 24.0, text_rect.center().y);
        let (_, actions, requests) = click_menu(&paint, swatch, egui::PointerButton::Primary);
        assert!(actions.is_empty());
        assert!(requests.iter().any(|r| matches!(r,
            ObjectManagerRequest::Select(T::Series(s)) if *s == SeriesRef::new(0, 0)
        )));
        paint(Vec::new());
        let (_, actions, _) = paint(vec![key(egui::Key::Delete, egui::Modifiers::NONE)]);
        assert_eq!(
            actions,
            vec![Action::RemovePlotObject {
                graph,
                target: T::Series(SeriesRef::new(0, 0)),
            }]
        );
        let mut properties = false;
        for _ in 0..2 {
            let (_, _, requests) = click_menu(&paint, swatch, egui::PointerButton::Primary);
            properties |= requests.iter().any(|r| {
                matches!(r,
                    ObjectManagerRequest::OpenSeries(s) if *s == SeriesRef::new(0, 0)
                )
            });
        }
        assert!(
            properties,
            "the double-click on the line opens the properties"
        );
    }

    /// #170, point 6: in the focused Object Manager, ↑ and ↓ select the
    /// neighboring visible row (bounded), Enter asks for the selection's
    /// properties like the double-click, Shift+↓ does nothing, and Ctrl+↓ stays
    /// the series move (no selection). Without focus, no key.
    #[test]
    fn arrows_and_enter_walk_through_the_object_manager_rows() {
        let (project, graph, spec, _model) = three_series();
        // The middle series is the selection: ↑ and ↓ each have a neighbor.
        let model = stokesforge_app_state::object_manager::object_tree(
            project.tree(),
            graph,
            Some(SeriesRef::new(0, 1)),
        )
        .unwrap();
        let ctx = egui::Context::default();
        stokesforge_widgets::theme::install(&ctx);
        let image = |events| image(&ctx, project.tree(), Some(&model), Some(&spec), events);
        let selects = |requests: &[ObjectManagerRequest]| -> Vec<SeriesRef> {
            requests
                .iter()
                .filter_map(|request| match request {
                    ObjectManagerRequest::Select(T::Series(series)) => Some(*series),
                    _ => None,
                })
                .collect()
        };
        image(Vec::new());
        let (output, _, _) = image(Vec::new());
        // Without panel focus, the arrows are not for us.
        let (_, _, requests) = image(vec![key(egui::Key::ArrowDown, egui::Modifiers::NONE)]);
        assert!(selects(&requests).is_empty(), "without focus");

        // A click on the middle row gives the panel focus.
        let row = text_center(&output, "Second");
        image(vec![egui::Event::PointerMoved(row)]);
        image(vec![pointer(row, true)]);
        image(vec![pointer(row, false)]);
        image(Vec::new());

        let (_, _, requests) = image(vec![key(egui::Key::ArrowDown, egui::Modifiers::NONE)]);
        assert_eq!(
            selects(&requests),
            vec![SeriesRef::new(0, 2)],
            "↓: the next one"
        );
        let (_, _, requests) = image(vec![key(egui::Key::ArrowUp, egui::Modifiers::NONE)]);
        assert_eq!(
            selects(&requests),
            vec![SeriesRef::new(0, 0)],
            "↑: the previous one"
        );
        // Witness: `NavKey::ExtendDown` read as `None` (the old swallow): no
        // request at all.
        let (_, _, requests) = image(vec![key(egui::Key::ArrowDown, egui::Modifiers::SHIFT)]);
        assert!(selects(&requests).is_empty(), "Shift+↓ is not a plain move");
        assert!(
            requests.iter().any(|request| matches!(
                request,
                ObjectManagerRequest::SelectSet(T::Series(series), click)
                    if *series == SeriesRef::new(0, 2) && click.shift && !click.command
            )),
            "Shift+↓ extends the selection to the next curve: {}",
            requests.len()
        );

        // Ctrl+↓ stays "move the series down": one action, no selection.
        let (_, actions, requests) = image(vec![key(egui::Key::ArrowDown, egui::Modifiers::CTRL)]);
        assert_eq!(
            actions,
            vec![Action::MoveSeries {
                graph,
                series: SeriesRef::new(0, 1),
                up: false,
            }]
        );
        assert!(selects(&requests).is_empty(), "Ctrl+↓ does not change row");

        // Enter: the properties of the selected series, like the double-click.
        let (_, actions, requests) = image(vec![key(egui::Key::Enter, egui::Modifiers::NONE)]);
        assert!(actions.is_empty());
        assert!(requests.iter().any(|request| matches!(
            request,
            ObjectManagerRequest::Properties(T::Series(series)) if *series == SeriesRef::new(0, 1)
        )));
    }

    /// Shift+↓ on the last curve of a layer does not reach the next layer: the
    /// range stops at the edge of the lead's layer, as the Shift+click does
    /// (#705). Witness: the `layer` filter removed from the curves of the Shift
    /// arrow: the request reaches the first curve of the next layer.
    #[test]
    fn shift_arrow_stops_at_the_edge_of_the_layer() {
        let mut project = Project::new("Objects").unwrap();
        let root = project.root();
        let layers: Vec<PanelSpec> = [
            (0, 0, ["L1 first", "L1 last"]),
            (1, 2, ["L2 first", "L2 last"]),
        ]
        .into_iter()
        .map(|(row, column, names)| {
            let mut panel = PanelSpec::at(row, column);
            for name in names {
                let mut series = SeriesSpec::new(NodeId::from_raw(900));
                series.name = name.into();
                panel.series.push(series);
            }
            panel
        })
        .collect();
        let spec = PlotSpec::default().with_panels(layers);
        let graph = project.add_graph(root, None, spec.clone()).unwrap();
        let model = stokesforge_app_state::object_manager::object_tree(
            project.tree(),
            graph,
            Some(SeriesRef::new(0, 1)),
        )
        .unwrap();
        let ctx = egui::Context::default();
        stokesforge_widgets::theme::install(&ctx);
        let image = |events| image(&ctx, project.tree(), Some(&model), Some(&spec), events);
        image(Vec::new());
        let (output, _, _) = image(Vec::new());
        let row = text_center(&output, "L1 last");
        image(vec![egui::Event::PointerMoved(row)]);
        image(vec![pointer(row, true)]);
        image(vec![pointer(row, false)]);
        image(Vec::new());
        let (_, _, requests) = image(vec![key(egui::Key::ArrowDown, egui::Modifiers::SHIFT)]);
        // At the edge the cursor stays on the last curve of the layer.
        assert!(
            !requests.iter().any(|request| matches!(
                request,
                ObjectManagerRequest::SelectSet(T::Series(series), _) if series.panel != 0
            )),
            "no extension to the next layer"
        );
    }

    /// A click on a curve row asks the shared click rule for what its modifiers
    /// mean (#705): plain stays a plain selection, Ctrl and Shift go through
    /// `SelectSeries`. Witness: the modifiers not read: the three clicks give
    /// the same request.
    #[test]
    fn clicks_on_a_curve_row_carry_their_modifiers() {
        let (project, _graph, spec, model) = three_series();
        let ctx = egui::Context::default();
        stokesforge_widgets::theme::install(&ctx);
        let image = |events| image(&ctx, project.tree(), Some(&model), Some(&spec), events);
        image(Vec::new());
        let (output, _, _) = image(Vec::new());
        let row = text_center(&output, "Second");
        let click_with = |modifiers: egui::Modifiers| {
            let mut all = Vec::new();
            for events in [
                vec![
                    egui::Event::ModifiersChanged(modifiers),
                    egui::Event::PointerMoved(row),
                ],
                vec![pointer(row, true)],
                vec![pointer(row, false)],
                vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)],
            ] {
                all.extend(image(events).2);
            }
            all
        };
        let second = SeriesRef::new(0, 1);
        assert!(click_with(egui::Modifiers::NONE)
            .iter()
            .any(|r| matches!(r, ObjectManagerRequest::Select(T::Series(s)) if *s == second)));
        assert!(click_with(egui::Modifiers::COMMAND)
            .iter()
            .any(|r| matches!(
                r,
                ObjectManagerRequest::SelectSet(T::Series(s), click)
                    if *s == second && click.command && !click.shift
            )));
        assert!(click_with(egui::Modifiers::SHIFT).iter().any(|r| matches!(
            r,
            ObjectManagerRequest::SelectSet(T::Series(s), click)
                if *s == second && click.shift && !click.command
        )));
    }

    /// First and Last selected: grabbing First takes Last along, in one
    /// placement of two sources (#705). Witness: the `block.len() > 1` branch
    /// of the grab removed: `also` is empty.
    #[test]
    fn grabbing_a_selected_row_drags_the_whole_selection() {
        let (project, graph, spec, mut model) = three_series();
        model.mark(
            T::Series(SeriesRef::new(0, 0)),
            &[
                T::Series(SeriesRef::new(0, 0)),
                T::Series(SeriesRef::new(0, 2)),
            ],
        );
        let mut harness = bench((project, graph, spec, model));
        let actions = drag(&mut harness, "First", top_of("Second"));
        assert!(
            matches!(
                actions.as_slice(),
                [Action::PlaceSeries {
                    source: SeriesRef { panel: 0, index: 0 },
                    also,
                    group: None,
                    position: 1,
                    ..
                }] if also == &[2]
            ),
            "{actions:?}"
        );
        assert!(
            !harness
                .state()
                .requests
                .iter()
                .any(|r| matches!(r, ObjectManagerRequest::Select(_))),
            "the grab keeps the selection: {:?}",
            harness.state().requests.len()
        );
    }

    /// Grabbing a row outside the selection takes that row alone, which becomes
    /// the selection (#705). Witness: the block taken whatever the row.
    #[test]
    fn grabbing_an_unselected_row_goes_alone_and_becomes_the_selection() {
        let (project, graph, spec, mut model) = three_series();
        model.mark(
            T::Series(SeriesRef::new(0, 0)),
            &[
                T::Series(SeriesRef::new(0, 0)),
                T::Series(SeriesRef::new(0, 2)),
            ],
        );
        let mut harness = bench((project, graph, spec, model));
        let actions = drag(&mut harness, "Second", top_of("First"));
        assert!(
            matches!(
                actions.as_slice(),
                [Action::PlaceSeries {
                    source: SeriesRef { panel: 0, index: 1 },
                    also,
                    ..
                }] if also.is_empty()
            ),
            "{actions:?}"
        );
        assert!(harness.state().requests.iter().any(|r| matches!(
            r,
            ObjectManagerRequest::Select(T::Series(s)) if *s == SeriesRef::new(0, 1)
        )));
    }

    /// Delete removes the selected object, but only when the panel has keyboard
    /// focus (a click on a row gives it): without it, the key belongs to another
    /// widget. The double-click asks for the properties.
    #[test]
    fn delete_acts_only_on_the_focused_panel_and_the_double_click_opens_the_properties() {
        let (project, graph, spec, model) = three_series();
        let ctx = egui::Context::default();
        stokesforge_widgets::theme::install(&ctx);
        let image = |events| image(&ctx, project.tree(), Some(&model), Some(&spec), events);
        image(Vec::new());
        let (output, _, _) = image(Vec::new());
        let (_, actions, _) = image(vec![key(egui::Key::Delete, egui::Modifiers::NONE)]);
        assert!(actions.is_empty(), "without focus, Delete is not for us");

        // #126: a single click must suffice, without starting a drag.
        let row = text_center(&output, "First");
        image(vec![egui::Event::PointerMoved(row)]);
        image(vec![pointer(row, true)]);
        let (_, actions, requests) = image(vec![pointer(row, false)]);
        assert!(actions.is_empty(), "a click does not move the series");
        assert!(requests.iter().any(|r| {
            matches!(r, ObjectManagerRequest::Select(T::Series(s)) if *s == SeriesRef::new(0, 0))
        }));
        // A frame without an event must not give the focus back.
        image(Vec::new());
        let (_, actions, requests) = image(vec![key(egui::Key::F2, egui::Modifiers::NONE)]);
        assert!(actions.is_empty());
        assert!(requests.iter().any(|r| matches!(
            r,
            ObjectManagerRequest::Rename(SeriesRef { panel: 0, index: 0 })
        )));
        for (key_name, up) in [
            (egui::Key::ArrowDown, Some(false)),
            (egui::Key::ArrowUp, None),
        ] {
            let (_, actions, _) = image(vec![key(key_name, egui::Modifiers::CTRL)]);
            let expected: Vec<_> = up
                .into_iter()
                .map(|up| Action::MoveSeries {
                    graph,
                    series: SeriesRef::new(0, 0),
                    up,
                })
                .collect();
            assert_eq!(actions, expected);
        }
        let (_, actions, _) = image(vec![key(egui::Key::Delete, egui::Modifiers::NONE)]);
        assert_eq!(
            actions,
            vec![Action::RemovePlotObject {
                graph,
                target: T::Series(SeriesRef::new(0, 0)),
            }]
        );

        // Double-click: two close clicks on the same row.
        let mut properties = false;
        for _ in 0..2 {
            image(vec![pointer(row, true)]);
            let (_, _, requests) = image(vec![pointer(row, false)]);
            properties |= requests.iter().any(
                |r| matches!(r, ObjectManagerRequest::OpenSeries(s) if *s == SeriesRef::new(0, 0)),
            );
        }
        assert!(
            properties,
            "the double-click asks for the series properties"
        );

        // Witness: a click outside the rows gives the panel focus back.
        let elsewhere = egui::pos2(550.0, 450.0);
        image(vec![egui::Event::PointerMoved(elsewhere)]);
        image(vec![pointer(elsewhere, true)]);
        image(vec![pointer(elsewhere, false)]);
        for (pressed_key, modifiers) in [
            (egui::Key::F2, egui::Modifiers::NONE),
            (egui::Key::ArrowDown, egui::Modifiers::CTRL),
            (egui::Key::Delete, egui::Modifiers::NONE),
        ] {
            let (_, actions, requests) = image(vec![key(pressed_key, modifiers)]);
            assert!(
                actions.is_empty() && requests.is_empty(),
                "the panel gave its keys back"
            );
        }
    }

    /// A row's checkbox toggles its object's visibility: one action, to the
    /// opposite of the state shown.
    #[test]
    fn a_row_checkbox_toggles_the_visibility_of_its_object() {
        for visible in [true, false] {
            let mut project = Project::new("Objects").unwrap();
            let root = project.root();
            let mut panel = PanelSpec::default();
            for name in ["First", "Second"] {
                let mut series = SeriesSpec::new(NodeId::from_raw(900));
                series.name = name.into();
                panel.series.push(series);
            }
            panel.series[1].visible = visible;
            let spec = PlotSpec::default().with_panels(panel);
            let graph = project.add_graph(root, None, spec.clone()).unwrap();
            let model =
                stokesforge_app_state::object_manager::object_tree(project.tree(), graph, None);
            let ctx = egui::Context::default();
            stokesforge_widgets::theme::install(&ctx);
            let image = |events| image(&ctx, project.tree(), model.as_ref(), Some(&spec), events);
            image(Vec::new());
            let (output, _, _) = image(Vec::new());
            // The checkbox is the square painted on the row, left of the label.
            let label = text_center(&output, "Second");
            let at = output
                .shapes
                .iter()
                .filter_map(|painted| match &painted.shape {
                    egui::Shape::Rect(rect)
                        // The checkbox is one row high (#170); the handle,
                        // on its left, 16 px.
                        if (rect.rect.width() - rect.rect.height()).abs() < 1.0
                            && (rect.rect.width() - stokesforge_widgets::list_row::LIST_ROW_HEIGHT)
                                .abs()
                                < 1.0
                            && (rect.rect.center().y - label.y).abs() < 4.0
                            && rect.rect.center().x < label.x =>
                    {
                        Some(rect.rect.center())
                    }
                    _ => None,
                })
                .min_by(|a, b| a.x.total_cmp(&b.x))
                .expect("visibility checkbox painted on the row");
            image(vec![egui::Event::PointerMoved(at)]);
            image(vec![pointer(at, true)]);
            let (_, actions, _) = image(vec![pointer(at, false)]);
            assert_eq!(
                actions,
                vec![Action::SetPlotVisibility {
                    graph,
                    target: T::Series(SeriesRef::new(0, 1)),
                    visible: !visible,
                }],
                "visible = {visible}"
            );
        }
    }

    /// Without an active graph, the panel says so and asks for nothing.
    /// The panel ([`StokesForgeApp::object_manager_panel`]) is painted only when
    /// open: anchored to the right edge; detached, its own window paints it.
    #[test]
    fn the_object_manager_is_painted_only_when_open_anchored_right_or_detached() {
        use egui::containers::panel::PanelState;
        let (project, graph, _, _) = three_series();
        let session = stokesforge_session::Session::spawn(project, None).unwrap();
        let state =
            stokesforge_app_state::state::AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 700.0));
        let paint = |app: &mut StokesForgeApp, context: &egui::Context| {
            let mut actions = Vec::new();
            let mut output = egui::FullOutput::default();
            for _ in 0..2 {
                output.textures_delta.clear();
                output = context.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |ui| app.object_manager_panel(ui, Some(Tab::Graph(graph)), &mut actions),
                );
            }
            output.textures_delta.clear();
            assert!(actions.is_empty(), "painting asks for nothing");
            output
        };
        let is_painted = |output: &egui::FullOutput, needle: &str| {
            output.shapes.iter().any(|painted| {
                matches!(&painted.shape,
                    egui::Shape::Text(shape) if shape.galley.job.text.contains(needle))
            })
        };
        let id = egui::Id::new("stokesforge_object_manager");

        app.state.set_object_manager_open_for_test(false);
        let context = egui::Context::default();
        egui_extras::install_image_loaders(&context);
        let output = paint(&mut app, &context);
        assert!(!is_painted(&output, "First"), "closed: nothing is painted");
        assert!(PanelState::load(&context, id).is_none());

        app.state.set_object_manager_open_for_test(true);
        let output = paint(&mut app, &context);
        assert!(is_painted(&output, &tr!("action-object-manager")));
        assert!(is_painted(&output, "First"), "witness: the tree is painted");
        let docked = PanelState::load(&context, id).unwrap().outer_rect;
        assert_eq!(docked.right(), screen.right(), "anchored to the right edge");

        app.om_detached = true;
        let context = egui::Context::default();
        egui_extras::install_image_loaders(&context);
        let output = paint(&mut app, &context);
        assert!(
            !is_painted(&output, "First"),
            "the root paints nothing: the window paints its own panel"
        );
        assert!(
            PanelState::load(&context, id).is_none(),
            "no more anchored panel"
        );
        session.shutdown().unwrap();
    }

    #[test]
    fn without_a_graph_the_panel_says_so_and_asks_for_nothing() {
        let (project, _, spec, model) = three_series();
        let ctx = egui::Context::default();
        let (output, actions, requests) =
            image(&ctx, project.tree(), None, Some(&spec), Vec::new());
        assert!(actions.is_empty() && requests.is_empty());
        text_center(&output, &tr!("object-manager-no-graph"));
        // Witness: with a graph, the message is not painted.
        let (output, _, _) = image(&ctx, project.tree(), Some(&model), Some(&spec), Vec::new());
        assert!(!output.shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Text(text) if text.galley.text() == tr!("object-manager-no-graph"))));
    }

    /// The Object Manager's selection and the view's are the same: selecting a
    /// target then reading it back returns the same target, for each kind of
    /// object; a vanished target selects nothing.
    #[test]
    fn selecting_then_reading_back_a_target_returns_the_same_target() {
        let mut spec = PlotSpec::empty("Title");
        let panel = spec.panels.get_mut(0).unwrap();
        panel.series.push(SeriesSpec::new(NodeId::from_raw(900)));
        panel
            .annotations
            .push(AnnotationSpec::new("Text", 0.0, 0.0));
        panel
            .shapes
            .push(ShapeSpec::new(ShapeKind::Rectangle, 0.0, 0.0, 1.0, 1.0));
        let annotation = AnnotationRef { panel: 0, index: 0 };
        let shape = ShapeRef { panel: 0, index: 0 };
        let mut view = GraphView::new();
        for target in [
            T::Series(SeriesRef::new(0, 0)),
            T::Annotation(annotation),
            T::Shape(shape),
            T::Text(TextTarget::Title),
        ] {
            select_manager_target(&mut view, Some(target), &spec);
            assert_eq!(selected_manager_target(&view), Some(target));
        }
        select_manager_target(&mut view, None, &spec);
        assert_eq!(selected_manager_target(&view), None, "None deselects");

        select_manager_target(&mut view, Some(T::Shape(shape)), &spec);
        let gone = ShapeRef { index: 5, ..shape };
        select_manager_target(&mut view, Some(T::Shape(gone)), &spec);
        assert_eq!(
            selected_manager_target(&view),
            None,
            "a vanished object does not stay selected"
        );
    }

    /// A layer with three texts ("Alpha", "Beta", "Gamma"), a rectangle and two
    /// series groups, the first text selected, and its Object Manager tree.
    fn texts_shapes_and_groups() -> (
        Project,
        NodeId,
        PlotSpec,
        stokesforge_app_state::object_manager::ObjectTree,
    ) {
        texts_shapes_and_n_groups(2)
    }

    fn texts_shapes_and_n_groups(
        groups: u64,
    ) -> (
        Project,
        NodeId,
        PlotSpec,
        stokesforge_app_state::object_manager::ObjectTree,
    ) {
        let mut project = Project::new("Objects").unwrap();
        let root = project.root();
        let mut panel = PanelSpec::default();
        for text in ["Alpha", "Beta", "Gamma"] {
            panel.annotations.push(AnnotationSpec::new(text, 0.0, 0.0));
        }
        panel
            .shapes
            .push(ShapeSpec::new(ShapeKind::Rectangle, 0.0, 0.0, 1.0, 1.0));
        for group in 0..groups {
            panel.push_series_batch(
                [900 + 2 * group, 901 + 2 * group]
                    .iter()
                    .map(|n| SeriesSpec::new(NodeId::from_raw(*n)))
                    .collect(),
            );
        }
        let spec = PlotSpec::default().with_panels(panel);
        let graph = project.add_graph(root, None, spec.clone()).unwrap();
        let model = stokesforge_app_state::object_manager::object_tree_of_spec(
            project.tree(),
            graph,
            &spec,
            Some(T::Annotation(AnnotationRef { panel: 0, index: 0 })),
            stokesforge_app_state::object_manager::Shown::BASE,
        );
        (project, graph, spec, model)
    }

    /// [`select_by_click`] on a curve.
    fn select_series_by_click(
        view: &mut GraphView,
        series: SeriesRef,
        click: stokesforge_app_state::click_select::Click,
        spec: &PlotSpec,
    ) {
        select_by_click(
            view,
            stokesforge_render_egui::ObjectRef::Series(series),
            click,
            spec,
        )
    }

    fn text(index: usize) -> T {
        T::Annotation(AnnotationRef { panel: 0, index })
    }

    /// A click on a text, a shape or a group header asks the shared click rule
    /// for what its modifiers mean (#705): plain stays a plain selection, Ctrl
    /// and Shift go through `SelectSet`. Witness: `click_request` replaced by
    /// the plain `Select` on the object rows: the Ctrl click gives `Select`.
    #[test]
    fn clicks_on_a_text_a_shape_and_a_group_row_carry_their_modifiers() {
        let (project, _graph, spec, model) = texts_shapes_and_groups();
        let ctx = egui::Context::default();
        stokesforge_widgets::theme::install(&ctx);
        let image = |events| image_open(&ctx, project.tree(), Some(&model), Some(&spec), events);
        image(Vec::new());
        let (output, _, _) = image(Vec::new());
        let group = T::SeriesGroup(stokesforge_plot::SeriesGroupRef::new(
            0,
            spec.panels[0].series[0].group.unwrap(),
        ));
        let rectangle = tr!("tool-rectangle");
        let rows = [
            ("Beta", text(1)),
            (
                rectangle.as_str(),
                T::Shape(ShapeRef { panel: 0, index: 0 }),
            ),
            ("Group 1", group),
        ];
        for (label, target) in rows {
            let row = text_center(&output, label);
            let click_with = |modifiers: egui::Modifiers| {
                let mut all = Vec::new();
                for events in [
                    vec![
                        egui::Event::ModifiersChanged(modifiers),
                        egui::Event::PointerMoved(row),
                    ],
                    vec![pointer(row, true)],
                    vec![pointer(row, false)],
                    vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)],
                ] {
                    all.extend(image(events).2);
                }
                all
            };
            assert!(
                click_with(egui::Modifiers::NONE)
                    .iter()
                    .any(|r| matches!(r, ObjectManagerRequest::Select(t) if *t == target)),
                "plain click on {label}"
            );
            assert!(
                click_with(egui::Modifiers::COMMAND)
                    .iter()
                    .any(|r| matches!(
                        r,
                        ObjectManagerRequest::SelectSet(t, click)
                            if *t == target && click.command && !click.shift
                    )),
                "Ctrl click on {label}"
            );
            assert!(
                click_with(egui::Modifiers::SHIFT).iter().any(|r| matches!(
                    r,
                    ObjectManagerRequest::SelectSet(t, click)
                        if *t == target && click.shift && !click.command
                )),
                "Shift click on {label}"
            );
        }
    }

    /// Delete with two texts marked, or two group headers, is one action over
    /// the set, never one per row (#705). Witness: the `paint.set.len() > 1`
    /// branch removed: a single `RemovePlotObject` of the lead.
    #[test]
    fn delete_acts_on_the_whole_set_of_texts_or_of_groups() {
        let ids: Vec<u32> = {
            let (_p, _g, spec, _m) = texts_shapes_and_groups();
            spec.panels[0]
                .slots()
                .iter()
                .filter_map(|slot| match slot {
                    stokesforge_plot::SeriesSlot::Group { id, .. } => Some(*id),
                    _ => None,
                })
                .collect()
        };
        let group =
            |index: usize| T::SeriesGroup(stokesforge_plot::SeriesGroupRef::new(0, ids[index]));
        let cases = [
            ("Alpha", vec![text(0), text(2)]),
            ("Group 1", vec![group(0), group(1)]),
        ];
        for (label, set) in cases {
            let (project, graph, spec, mut model) = texts_shapes_and_groups();
            model.mark(set[0], &set);
            let ctx = egui::Context::default();
            stokesforge_widgets::theme::install(&ctx);
            let image =
                |events| image_open(&ctx, project.tree(), Some(&model), Some(&spec), events);
            image(Vec::new());
            let (output, _, _) = image(Vec::new());
            let row = text_center(&output, label);
            image(vec![egui::Event::PointerMoved(row)]);
            image(vec![pointer(row, true)]);
            image(vec![pointer(row, false)]);
            image(Vec::new());
            let (_, actions, _) = image(vec![key(egui::Key::Delete, egui::Modifiers::NONE)]);
            assert_eq!(
                actions,
                vec![Action::RemovePlotObjects {
                    graph,
                    targets: set.clone(),
                }],
                "{label}"
            );
        }
    }

    /// Shift+↓ extends the selection of texts and shapes, which are one kind
    /// (one kind of free objects), to the next row of the layer (#705).
    /// Witness: the filter on `same_selection` replaced by the series filter:
    /// no request.
    #[test]
    fn shift_arrow_extends_over_texts_and_shapes() {
        let (project, _graph, spec, mut model) = texts_shapes_and_groups();
        model.mark(text(2), &[text(2)]);
        let ctx = egui::Context::default();
        stokesforge_widgets::theme::install(&ctx);
        let image = |events| image_open(&ctx, project.tree(), Some(&model), Some(&spec), events);
        image(Vec::new());
        let (output, _, _) = image(Vec::new());
        let row = text_center(&output, "Gamma");
        image(vec![egui::Event::PointerMoved(row)]);
        image(vec![pointer(row, true)]);
        image(vec![pointer(row, false)]);
        image(Vec::new());
        let (_, _, requests) = image(vec![key(egui::Key::ArrowDown, egui::Modifiers::SHIFT)]);
        assert!(
            requests.iter().any(|r| matches!(
                r,
                ObjectManagerRequest::SelectSet(T::Shape(_), click) if click.shift
            )),
            "the range goes on to the shape: {}",
            requests.len()
        );
    }

    /// The menu of a text inside a selection of several acts on the set for
    /// Delete, and on the clicked text for Edit Text (#705). Witness: `several`
    /// forced to false in `object_node_menu`: a single `RemovePlotObject`.
    #[test]
    fn the_menu_of_a_selected_text_deletes_the_whole_selection() {
        let (project, graph, spec, mut model) = texts_shapes_and_groups();
        model.mark(text(0), &[text(0), text(1)]);
        let ctx = stokesforge_ui_testkit::context();
        let paint = |events| image_open(&ctx, project.tree(), Some(&model), Some(&spec), events);
        paint(Vec::new());
        let (output, _, _) = paint(Vec::new());
        let row = text_center(&output, "Beta");
        let (_, _, requests) = click_menu(&paint, row, egui::PointerButton::Secondary);
        assert!(
            requests
                .iter()
                .all(|r| !matches!(r, ObjectManagerRequest::Select(_))),
            "a right click inside the selection does not replace it"
        );
        let entry = |label: String| {
            let (output, _, _) = paint(Vec::new());
            let at = text_center(&output, &label);
            click_menu(&paint, at, egui::PointerButton::Primary)
        };
        let (_, _, requests) = entry(tr!("action-edit-text"));
        assert!(
            requests.iter().any(|r| matches!(
                r,
                ObjectManagerRequest::Properties(t) if *t == text(1)
            )),
            "Edit Text acts on the clicked text"
        );
        click_menu(&paint, row, egui::PointerButton::Secondary);
        let (_, actions, _) = entry(tr!("action-delete-content"));
        assert_eq!(
            actions,
            vec![Action::RemovePlotObjects {
                graph,
                targets: vec![text(0), text(1)],
            }]
        );
    }

    /// Texts selected as a set, an Undo and a Redo of an edit of the figure:
    /// every text of the set follows, not only the lead (#705). Witness:
    /// `extras` of `history_selections` taken from the curves only: the set
    /// shrinks to its lead.
    #[test]
    fn undo_and_redo_keep_a_set_of_texts_selected() {
        let (project, graph, spec, _model) = texts_shapes_and_groups();
        let session = stokesforge_session::Session::spawn(project, None).unwrap();
        let state =
            stokesforge_app_state::state::AppState::new(session.handle(), String::new()).unwrap();
        let mut app = crate::app::StokesForgeApp::new(state);
        let ctx = egui::Context::default();
        let refs = |ranks: &[usize]| -> Vec<stokesforge_render_egui::ObjectRef> {
            ranks
                .iter()
                .map(|index| {
                    stokesforge_render_egui::ObjectRef::Annotation(AnnotationRef {
                        panel: 0,
                        index: *index,
                    })
                })
                .collect()
        };
        app.with_graph_view(graph, |view| {
            let set = refs(&[2, 0]);
            view.select_object_set(set[0], &set[1..], None, &spec)
        });
        let moved = |x: f64, text: &str| Box::new(AnnotationSpec::new(text, x, 5.0));
        app.dispatch_action(
            &ctx,
            Action::SetFreeObjects {
                graph,
                annotations: vec![
                    (AnnotationRef { panel: 0, index: 0 }, moved(4.0, "Alpha")),
                    (AnnotationRef { panel: 0, index: 2 }, moved(4.0, "Gamma")),
                ],
                shapes: Vec::new(),
            },
        );
        let selected = |app: &crate::app::StokesForgeApp| {
            app.read_graph_view(graph, |view| view.selected_object_set())
                .unwrap()
        };
        assert_eq!(selected(&app), refs(&[0, 2]));
        app.dispatch_action(&ctx, Action::Undo);
        assert_eq!(selected(&app), refs(&[0, 2]), "Undo");
        app.dispatch_action(&ctx, Action::Redo);
        assert_eq!(selected(&app), refs(&[0, 2]), "Redo");
        // A multi-delete leaves nothing selected; its Undo brings the texts back.
        app.dispatch_action(
            &ctx,
            Action::RemovePlotObjects {
                graph,
                targets: vec![text(0), text(2)],
            },
        );
        assert!(selected(&app).is_empty());
        assert_eq!(spec_of(&app, graph).panels[0].annotations.len(), 1);
        app.dispatch_action(&ctx, Action::Undo);
        assert_eq!(spec_of(&app, graph).panels[0].annotations.len(), 3);
        session.shutdown().unwrap();
    }

    /// The shell of a graph with three texts, a shape and three series groups.
    fn shell_with_objects() -> (
        stokesforge_session::Session,
        crate::app::StokesForgeApp,
        NodeId,
        egui::Context,
    ) {
        let (project, graph, _spec, _model) = texts_shapes_and_n_groups(3);
        let session = stokesforge_session::Session::spawn(project, None).unwrap();
        let state =
            stokesforge_app_state::state::AppState::new(session.handle(), String::new()).unwrap();
        (
            session,
            crate::app::StokesForgeApp::new(state),
            graph,
            egui::Context::default(),
        )
    }

    fn object_set(
        app: &crate::app::StokesForgeApp,
        graph: NodeId,
    ) -> Vec<stokesforge_render_egui::ObjectRef> {
        app.read_graph_view(graph, |view| view.selected_object_set())
            .unwrap()
    }

    /// Two texts selected and dropped together: both stay selected at their new
    /// ranks, through Undo and Redo (#705). Witness: `also` dropped from the
    /// `ReorderObject` arm of `moved_selection`: the companion is not followed.
    #[test]
    fn a_dropped_block_of_texts_stays_selected_through_undo() {
        use stokesforge_render_egui::ObjectRef;
        let (session, mut app, graph, ctx) = shell_with_objects();
        let spec = spec_of(&app, graph);
        let at = |index| ObjectRef::Annotation(AnnotationRef { panel: 0, index });
        app.with_graph_view(graph, |view| {
            view.select_object_set(at(2), &[at(0)], None, &spec)
        });
        app.dispatch_action(
            &ctx,
            Action::ReorderObject {
                graph,
                target: text(2),
                also: vec![0],
                index: 0,
            },
        );
        let names: Vec<_> = spec_of(&app, graph).panels[0]
            .annotations
            .iter()
            .map(|a| a.text.clone())
            .collect();
        assert_eq!(names, ["Alpha", "Gamma", "Beta"]);
        assert_eq!(object_set(&app, graph), vec![at(0), at(1)]);
        app.dispatch_action(&ctx, Action::Undo);
        assert_eq!(object_set(&app, graph), vec![at(0), at(2)]);
        session.shutdown().unwrap();
    }

    /// Two texts moved together on the figure: Undo leaves both selected
    /// (#705). Witness: the `extras` of `history_selections` not followed.
    #[test]
    fn undo_after_a_multi_move_keeps_both_texts_selected() {
        use stokesforge_render_egui::ObjectRef;
        let (session, mut app, graph, ctx) = shell_with_objects();
        let spec = spec_of(&app, graph);
        let at = |index| ObjectRef::Annotation(AnnotationRef { panel: 0, index });
        app.with_graph_view(graph, |view| {
            view.select_object_set(at(1), &[at(0)], None, &spec)
        });
        let moved = |index: usize| {
            let mut annotation = spec.panels[0].annotations[index].clone();
            annotation.x += 5.0;
            (AnnotationRef { panel: 0, index }, Box::new(annotation))
        };
        app.dispatch_action(
            &ctx,
            Action::SetFreeObjects {
                graph,
                annotations: vec![moved(0), moved(1)],
                shapes: Vec::new(),
            },
        );
        assert_eq!(spec_of(&app, graph).panels[0].annotations[0].x, 5.0);
        assert_eq!(object_set(&app, graph), vec![at(0), at(1)]);
        app.dispatch_action(&ctx, Action::Undo);
        assert_eq!(spec_of(&app, graph).panels[0].annotations[0].x, 0.0);
        assert_eq!(object_set(&app, graph), vec![at(0), at(1)]);
        session.shutdown().unwrap();
    }

    /// The drag of a set of titles is one history entry, and the set stays
    /// selected through Undo and Redo (#732). Witness: `object_ref_of` without
    /// linked texts: the set is reduced to its lead after Undo.
    #[test]
    fn a_moved_set_of_titles_stays_selected_through_undo_and_redo() {
        use stokesforge_render_egui::ObjectRef;
        let (session, mut app, graph, ctx) = shell_with_objects();
        let mut spec = spec_of(&app, graph);
        spec.title = "Headline".to_string();
        spec.panels.get_mut(0).unwrap().title = "Layer".to_string();
        app.dispatch_action(&ctx, Action::SetPlotSpec { graph, spec });
        let spec = spec_of(&app, graph);
        let (title, layer) = (TextTarget::Title, TextTarget::PanelTitle { panel: 0 });
        let set = vec![ObjectRef::Text(title), ObjectRef::Text(layer)];
        app.with_graph_view(graph, |view| {
            view.select_object_set(set[1], &[set[0]], None, &spec)
        });
        let anchor = stokesforge_plot::TextAnchor::new(1.0, 2.0);
        app.dispatch_action(
            &ctx,
            Action::SetLinkedTexts {
                graph,
                edits: vec![
                    LinkedTextEdit::Anchor(title, anchor),
                    LinkedTextEdit::Anchor(layer, anchor),
                ],
            },
        );
        let places = |app: &crate::app::StokesForgeApp| {
            let spec = spec_of(app, graph);
            [title.anchor(&spec), layer.anchor(&spec)]
        };
        assert_eq!(places(&app), [Some(anchor); 2]);
        app.dispatch_action(&ctx, Action::Undo);
        assert_eq!(places(&app), [None; 2], "one step");
        assert_eq!(object_set(&app, graph), set);
        app.dispatch_action(&ctx, Action::Redo);
        assert_eq!(places(&app), [Some(anchor); 2]);
        assert_eq!(object_set(&app, graph), set);
        session.shutdown().unwrap();
    }

    /// Two series groups moved one step together: both stay selected, through
    /// Undo (#705). Witness: the `MoveGroupsBlock` arm removed from
    /// `moved_selection` and the follow list: the lead (first member, id) is
    /// lost or shifted.
    #[test]
    fn a_block_move_of_groups_keeps_both_selected_through_undo() {
        use stokesforge_plot::SeriesGroupRef;
        use stokesforge_render_egui::ObjectRef;
        let (session, mut app, graph, ctx) = shell_with_objects();
        let spec = spec_of(&app, graph);
        let ids: Vec<u32> = spec.panels[0]
            .slots()
            .iter()
            .filter_map(|slot| match slot {
                stokesforge_plot::SeriesSlot::Group { id, .. } => Some(*id),
                _ => None,
            })
            .collect();
        let at = |i: usize| ObjectRef::Group(SeriesGroupRef::new(0, ids[i]));
        app.with_graph_view(graph, |view| {
            view.select_object_set(at(1), &[at(2)], None, &spec)
        });
        // G2 and G3 each swap with the group above them.
        app.dispatch_action(
            &ctx,
            Action::MoveGroupsBlock {
                graph,
                panel: 0,
                groups: vec![ids[1], ids[2]],
                up: true,
            },
        );
        let after = spec_of(&app, graph);
        let order: Vec<u32> = after.panels[0]
            .slots()
            .iter()
            .filter_map(|slot| match slot {
                stokesforge_plot::SeriesSlot::Group { id, .. } => Some(*id),
                _ => None,
            })
            .collect();
        assert_eq!(order, vec![ids[1], ids[2], ids[0]]);
        assert_eq!(object_set(&app, graph), vec![at(1), at(2)]);
        assert_eq!(
            app.read_graph_view(graph, |view| view.selected_group())
                .flatten()
                .map(|g| g.group),
            Some(ids[1]),
            "the lead keeps leading"
        );
        app.dispatch_action(&ctx, Action::Undo);
        assert_eq!(object_set(&app, graph), vec![at(1), at(2)]);
        session.shutdown().unwrap();
    }

    /// Grabbing a selected text takes the selected texts along: one
    /// `ReorderObject` with the others in `also` (#705). Witness: the block of
    /// `object_manager_object_row` not recorded: `also` is empty.
    #[test]
    fn dragging_a_selected_text_takes_the_selected_texts_along() {
        let (project, graph, spec, mut model) = texts_shapes_and_groups();
        model.mark(text(2), &[text(0), text(2)]);
        let settings = ObjectManagerSettings {
            objects_open: true,
            ..ObjectManagerSettings::default()
        };
        let mut harness = bench_with((project, graph, spec, model), settings);
        let actions = drag(&mut harness, "Gamma", top_of("Beta"));
        assert!(
            matches!(
                actions.as_slice(),
                [Action::ReorderObject {
                    target: T::Annotation(AnnotationRef { panel: 0, index: 2 }),
                    also,
                    index: 0,
                    ..
                }] if also == &vec![0]
            ),
            "{actions:?}"
        );
    }

    /// Grabbing a text that is not selected moves it alone and selects it: one
    /// `ReorderObject` with no companion, and a `Select` of that text (#705).
    /// Witness: `others` of `object_manager_object_row` built from `dnd.set`
    /// again: `also` holds the two selected texts.
    #[test]
    fn dragging_an_unselected_text_goes_alone_and_becomes_the_selection() {
        let (project, graph, spec, mut model) = texts_shapes_and_groups();
        model.mark(text(0), &[text(0), text(2)]);
        let settings = ObjectManagerSettings {
            objects_open: true,
            ..ObjectManagerSettings::default()
        };
        let mut harness = bench_with((project, graph, spec, model), settings);
        let actions = drag(&mut harness, "Beta", top_of("Alpha"));
        assert!(
            matches!(
                actions.as_slice(),
                [Action::ReorderObject {
                    target: T::Annotation(AnnotationRef { panel: 0, index: 1 }),
                    also,
                    ..
                }] if also.is_empty()
            ),
            "{actions:?}"
        );
        assert!(
            harness.state().requests.iter().any(|request| matches!(
                request,
                ObjectManagerRequest::Select(T::Annotation(AnnotationRef { panel: 0, index: 1 }))
            )),
            "no Select of the grabbed text"
        );
    }

    /// Grabbing a selected group header takes the selected groups along: one
    /// `PlaceSeriesGroup` with the others in `also` (#705). Witness: the block
    /// of the header grab not recorded: `also` is empty.
    #[test]
    fn dragging_a_selected_group_header_takes_the_selected_groups_along() {
        let (project, graph, spec, mut model) = texts_shapes_and_n_groups(3);
        let ids: Vec<u32> = spec.panels[0]
            .slots()
            .iter()
            .filter_map(|slot| match slot {
                stokesforge_plot::SeriesSlot::Group { id, .. } => Some(*id),
                _ => None,
            })
            .collect();
        let group = |i: usize| T::SeriesGroup(stokesforge_plot::SeriesGroupRef::new(0, ids[i]));
        model.mark(group(0), &[group(0), group(2)]);
        let settings = ObjectManagerSettings {
            objects_open: true,
            ..ObjectManagerSettings::default()
        };
        let mut harness = bench_with((project, graph, spec, model), settings);
        let actions = drag(&mut harness, "Group 1", top_of("Group 2"));
        assert!(
            matches!(
                actions.as_slice(),
                [Action::PlaceSeriesGroup { group, also, .. }]
                    if group.group == ids[0] && also == &vec![ids[2]]
            ),
            "{actions:?}"
        );
    }

    /// Two shapes of three brought to the front together: one entry, the two
    /// on top in their order, both still selected at their new ranks, through
    /// Undo (#705). Witness: `ReorderShapes` leaving out the `ReorderShapes`
    /// arm of `moved_selection`: the selection keeps the old ranks.
    #[test]
    fn bringing_two_shapes_to_the_front_keeps_them_selected() {
        use stokesforge_render_egui::ObjectRef;
        let (session, mut app, graph, ctx) = shell_with_objects();
        let rect = |x: f64| ShapeSpec::new(ShapeKind::Rectangle, x, 0.0, x + 1.0, 1.0);
        for (index, x) in [(1, 1.0), (2, 2.0)] {
            app.dispatch_action(
                &ctx,
                Action::SetShape {
                    graph,
                    target: ShapeRef { panel: 0, index },
                    shape: Box::new(rect(x)),
                },
            );
        }
        let at = |index| ShapeRef { panel: 0, index };
        let spec = spec_of(&app, graph);
        app.with_graph_view(graph, |view| {
            view.select_object_set(
                ObjectRef::Shape(at(0)),
                &[ObjectRef::Shape(at(1))],
                None,
                &spec,
            )
        });
        app.dispatch_action(
            &ctx,
            Action::ReorderShapes {
                graph,
                targets: vec![at(0), at(1)],
                order: stokesforge_app_state::state::ShapeOrder::ToFront,
            },
        );
        let xs = |app: &crate::app::StokesForgeApp| -> Vec<f64> {
            spec_of(app, graph).panels[0]
                .shapes
                .iter()
                .map(|s| s.x1)
                .collect()
        };
        assert_eq!(xs(&app), [2.0, 0.0, 1.0]);
        assert_eq!(
            object_set(&app, graph),
            vec![ObjectRef::Shape(at(1)), ObjectRef::Shape(at(2))]
        );
        app.dispatch_action(&ctx, Action::Undo);
        assert_eq!(xs(&app), [0.0, 1.0, 2.0]);
        assert_eq!(
            object_set(&app, graph),
            vec![ObjectRef::Shape(at(0)), ObjectRef::Shape(at(1))]
        );
        session.shutdown().unwrap();
    }

    /// The group ids of the first layer, in order.
    fn group_ids(spec: &PlotSpec) -> Vec<u32> {
        spec.panels[0]
            .slots()
            .iter()
            .filter_map(|slot| match slot {
                stokesforge_plot::SeriesSlot::Group { id, .. } => Some(*id),
                _ => None,
            })
            .collect()
    }

    /// The menu of a group inside a selection of two groups moves them as one
    /// block, and Ctrl+Up on the focused row does the same (#705). Witness:
    /// `many_groups` forced to false in the menu, or the `groups.len() > 1`
    /// branch of `group_shortcuts` removed: a single `MoveSeriesGroup`.
    #[test]
    fn the_menu_and_the_shortcut_of_selected_groups_move_them_as_a_block() {
        let (project, graph, spec, mut model) = texts_shapes_and_n_groups(3);
        let ids = group_ids(&spec);
        let group = |i: usize| stokesforge_plot::SeriesGroupRef::new(0, ids[i]);
        model.mark(
            T::SeriesGroup(group(1)),
            &[T::SeriesGroup(group(1)), T::SeriesGroup(group(2))],
        );
        let ctx = stokesforge_ui_testkit::context();
        let paint = |events| image_open(&ctx, project.tree(), Some(&model), Some(&spec), events);
        paint(Vec::new());
        let (output, _, _) = paint(Vec::new());
        let row = text_center(&output, "Group 2");
        click_menu(&paint, row, egui::PointerButton::Secondary);
        let (output, _, _) = paint(Vec::new());
        let at = text_center(&output, &tr!("action-move-series-up"));
        let (_, actions, _) = click_menu(&paint, at, egui::PointerButton::Primary);
        let block = Action::MoveGroupsBlock {
            graph,
            panel: 0,
            groups: vec![ids[1], ids[2]],
            up: true,
        };
        assert_eq!(actions, vec![block.clone()], "the menu");
        // The shortcut, called as the focused tree does.
        let mut actions = Vec::new();
        let mut requests = Vec::new();
        let set = [T::SeriesGroup(group(1)), T::SeriesGroup(group(2))];
        frame_of(
            &ctx,
            egui::vec2(200.0, 100.0),
            vec![key(egui::Key::ArrowUp, egui::Modifiers::CTRL)],
            |_ui| {
                group_shortcuts(
                    &ctx,
                    graph,
                    group(1),
                    &set,
                    &spec,
                    &mut actions,
                    &mut requests,
                );
            },
        );
        assert_eq!(actions, vec![block], "the shortcut");
    }

    /// Analysis of several groups takes the union of their curves in plotting
    /// order, and none when it mixes column curves and row curves, which greys
    /// the menu entry (#705). Witness: the union replaced by the first group's
    /// curves: the union assertion fails; the `rows` test of
    /// `analysis_sources_of` removed: the mixed case returns curves.
    #[test]
    fn analysis_of_several_groups_is_the_union_and_refuses_mixed_rows() {
        let (_project, _graph, mut spec, _model) = texts_shapes_and_n_groups(3);
        let ids = group_ids(&spec);
        let group = |i: usize| stokesforge_plot::SeriesGroupRef::new(0, ids[i]);
        let members = |i: usize| -> Vec<SeriesRef> {
            spec.panels[0]
                .group_members(ids[i])
                .into_iter()
                .map(|index| SeriesRef::new(0, index))
                .collect()
        };
        let mut union = members(2);
        union.extend(members(0));
        union.sort_by_key(|s| s.index);
        assert_eq!(
            analysis_sources_of_groups(&spec, &[group(2), group(0)]),
            union
        );
        assert!(union.len() > members(0).len());
        for member in members(1) {
            spec.series_at_mut(member).unwrap().row = Some(0);
        }
        assert!(
            analysis_sources_of_groups(&spec, &[group(0), group(1)]).is_empty(),
            "a row group with a column group"
        );
        assert!(!analysis_sources_of_groups(&spec, &[group(1)]).is_empty());
    }

    /// The menu of a shape inside a selection of two shapes sends Bring to
    /// Front as ONE `ReorderShapes`, the clicked shape leading (#705). Witness: the `shapes.len() > 1` branch of the Shape
    /// section of `object_node_menu` removed: a single `ReorderShape` of the
    /// clicked shape.
    #[test]
    fn the_menu_of_a_selected_shape_brings_every_selected_shape_to_the_front() {
        let mut project = Project::new("Objects").unwrap();
        let mut panel = PanelSpec::default();
        panel
            .shapes
            .push(ShapeSpec::new(ShapeKind::Line, 0.0, 0.0, 1.0, 1.0));
        panel
            .shapes
            .push(ShapeSpec::new(ShapeKind::Rectangle, 0.0, 0.0, 1.0, 1.0));
        panel
            .shapes
            .push(ShapeSpec::new(ShapeKind::Ellipse, 0.0, 0.0, 1.0, 1.0));
        let spec = PlotSpec::default().with_panels(panel);
        let graph = project
            .add_graph(project.root(), None, spec.clone())
            .unwrap();
        let mut model = stokesforge_app_state::object_manager::object_tree_of_spec(
            project.tree(),
            graph,
            &spec,
            None,
            stokesforge_app_state::object_manager::Shown::BASE,
        );
        let shape = |index| T::Shape(ShapeRef { panel: 0, index });
        model.mark(shape(0), &[shape(0), shape(1)]);
        let ctx = stokesforge_ui_testkit::context();
        let paint = |events| image_open(&ctx, project.tree(), Some(&model), Some(&spec), events);
        paint(Vec::new());
        let (output, _, _) = paint(Vec::new());
        let row = text_center(&output, &tr!("tool-rectangle"));
        click_menu(&paint, row, egui::PointerButton::Secondary);
        let (output, _, _) = paint(Vec::new());
        let at = text_center(&output, &tr!("action-bring-to-front"));
        let (_, actions, _) = click_menu(&paint, at, egui::PointerButton::Primary);
        assert_eq!(
            actions,
            vec![Action::ReorderShapes {
                graph,
                targets: vec![
                    ShapeRef { panel: 0, index: 1 },
                    ShapeRef { panel: 0, index: 0 }
                ],
                order: stokesforge_app_state::state::ShapeOrder::ToFront,
            }]
        );
    }
}
