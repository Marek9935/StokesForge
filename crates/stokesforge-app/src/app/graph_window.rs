//! Graph window: the figure ([`graph_view_contents`], a single piece of code
//! for the floating window and the detached window), the drop zone for
//! columns ([`graph_drop_target`]), the context menu of the figure, the
//! signals of the view ([`annotation_interactions`]: in-place editors,
//! drag, Delete), the order and properties of graphic objects, and the
//! export request ([`request_graph_export`]). The in-place editors themselves
//! live in `graph_text_edit.rs`.
//!
//! Moved out of `app.rs` as is (#121).

use std::collections::HashMap;

use eframe::egui;
use stokesforge_core::{NodeId, Tree};
use stokesforge_render_egui::edge_band::DropAnchor;
use stokesforge_render_egui::{
    AxisSide, FigureLayout, GraphView, PlotComponent, TextTarget, DEFAULT_FIGURE_SIZE,
};
use stokesforge_session::Snapshot;

use stokesforge_app_state::cell_sides;
use stokesforge_app_state::object_manager::{AxisRef, VisibilityTarget};
use stokesforge_app_state::quantities;
use stokesforge_app_state::spring_load::{spring_load_remaining, spring_load_step};
use stokesforge_app_state::state::{
    drop_payload_action, drop_rows_action, Action, AppState, ColumnDragPayload, LinkedTextEdit,
    PlotAxis, PlotSettingsTab, PlotTarget, RowDragPayload,
};
use stokesforge_app_state::tr;
use stokesforge_widgets::color_picker::{color_field, ColorUsage, PickerEnv};
use stokesforge_widgets::number_field::number_field;

use super::analysis_handles::calculation_handles;
use super::dialogs::{modal_dialog, DialogOutcome, InteractiveSize};
use super::graph_text_edit::{
    add_annotation_at, annotation_editor, annotation_editor_ui, open_annotation_editor,
    open_group_name_editor_in_graph, open_legend_entry_editor, open_series_name_editor,
    open_text_editor, text_editor, text_editor_ui, ContextText,
};
use super::object_manager_ui::{
    apply_object_request, delete_action, group_shortcuts, object_node_menu, reset_position_entry,
    select_manager_target, selected_manager_set, series_shortcuts, MenuSurface,
    ObjectManagerRequest,
};
use crate::toolbar::saved_colors;
use stokesforge_graph_properties::plot_settings::PanelBounds;
use stokesforge_grid::grid::keyboard_focus_outside_grid;
use stokesforge_ui_memory::{DragPayload, Key, Slot};
use stokesforge_widgets::color_picker::SavedColorRequest;
use stokesforge_widgets::keys::{
    SHORTCUT_COPY, SHORTCUT_COPY_GRAPH_WITH_DATA, SHORTCUT_EXPORT_GRAPH,
};
use stokesforge_widgets::menu_sections::{context_menu, menu_button, MenuEntry, MenuSections};

/// Wraps [`graph_contents`] in a drop zone for dragging a
/// selection of workbook columns — the counterpart, on the target side, of the
/// grab zone placed by `grid_contents` of the grid crate at the edge of the grid. Called by
/// [`tab_contents`](crate::app::contents::tab_contents), hence identically for a tab in a floating window
/// and for a detached tab (`detached_graph.rs`): it is the
/// only
/// entry point that both use — no
/// separate drop code to maintain for the detached case.
///
/// A hover with an active [`ColumnDragPayload`] records this window as the
/// drop target (`file_drop::set_drop_target`): the window paints its own
/// border in `theme::drop_target_stroke`, the same as for an external file
/// (#386), nothing inside the content. A release over it pushes
/// [`stokesforge_app_state::state::drop_payload_action`] into `actions`, converted into
/// [`Action::AddSeriesToGraph`]. Releasing anywhere other than over a graph
/// pushes nothing: the payload is taken only if the pointer is inside
/// this rectangle at the moment of release.
pub(super) fn graph_drop_target(
    ui: &mut egui::Ui,
    state: &AppState,
    actions: &mut Vec<Action>,
    graph_views: &mut HashMap<NodeId, GraphView>,
    graph_id: NodeId,
    front: bool,
) {
    let tab_rect = ui.max_rect();
    // A `Response` covering the whole tab, even with `Sense::hover()`,
    // takes part in egui's target selection and wins the primary drag
    // over the `GraphView`. That was the difference with the detached window,
    // which calls `graph_view_contents` directly, and the cause of the
    // inoperative pan in the main window. The drop target does not need
    // to be a widget: reading the pointer and egui's payload is enough.
    let pointer_in_tab = ui.rect_contains_pointer(tab_rect);
    let hovering = pointer_in_tab
        && (DragPayload::<ColumnDragPayload>::is_active(ui.ctx())
            || DragPayload::<RowDragPayload>::is_active(ui.ctx()));
    // Columns dropped on one of the four edge bands of the figure make a new
    // cell beside the one nearest the pointer (#357, #503); dropped on the line
    // between two graphs, a new cell between them (#504).
    let pointer = ui.input(|input| input.pointer.latest_pos());
    let columns_over = pointer_in_tab && DragPayload::<ColumnDragPayload>::is_active(ui.ctx());
    let place = pointer.filter(|_| columns_over).and_then(|pos| {
        graph_views
            .get(&graph_id)
            .and_then(|view| view.drop_place(pos, None))
    });
    if pointer_in_tab && ui.input(|input| input.pointer.any_released()) {
        // Targeted layer: the active layer of the graph (#161).
        // `take` leaves a payload of another type (rows used to get lost).
        if let Some(payload) = DragPayload::<ColumnDragPayload>::take(ui.ctx()) {
            if let Some(place) = place {
                actions.push(match place.anchor {
                    DropAnchor::Cell { row, column } => Action::AddCellAt {
                        graph: graph_id,
                        row,
                        column,
                        side: place.side,
                        columns: payload.columns.clone(),
                    },
                    DropAnchor::Panel(panel) => Action::AddCell {
                        graph: graph_id,
                        panel,
                        side: place.side,
                        columns: payload.columns.clone(),
                    },
                });
            } else {
                let panel = published_active_panel(ui.ctx(), graph_id);
                actions.push(drop_payload_action(&payload, graph_id, panel));
            }
        } else if let Some(payload) = DragPayload::<RowDragPayload>::take(ui.ctx()) {
            // Rows (#166): the state decides the axis, and asks the question
            // if the graph already has an X.
            let panel = published_active_panel(ui.ctx(), graph_id);
            actions.push(drop_rows_action(&payload, graph_id, panel));
        }
    }
    graph_contents(ui, state, actions, graph_views, graph_id, front);
    spring_load_raise(ui, columns_over);
    if hovering {
        super::file_drop::set_drop_target(ui.ctx(), ui.layer_id());
    }
    if columns_over {
        if let Some(view) = graph_views.get(&graph_id) {
            view.paint_drop_places(ui.painter(), place);
        }
    }
}

/// Spring-loaded raise (#504): while columns are dragged, a floating graph
/// window that is not in front and has the pointer on its visible part comes
/// to the front after [`stokesforge_app_state::spring_load::SPRING_LOAD_DELAY`], so the drop can land on it. View
/// state only: no action, no model change, no history step. Detached windows
/// (their own OS window receives nothing during a drag started in the main
/// window), the maximized window and the docked tab have no stack, so they
/// are left out by the layer order test.
fn spring_load_raise(ui: &egui::Ui, columns_over: bool) {
    let ctx = ui.ctx();
    let layer = ui.layer_id();
    let behind = layer.order == super::window_chrome::FLOATING_WINDOW_ORDER
        && ctx.top_layer_id().is_some_and(|top| top != layer);
    let key = layer.id.with("spring_load");
    let now = ui.input(|input| input.time);
    let mut since: Option<f64> = Slot::<SpringLoadKey>::get(ctx, key).flatten();
    if spring_load_step(&mut since, columns_over && behind, now) {
        ctx.move_to_top(layer);
        ctx.request_repaint();
    } else if let Some(left) = spring_load_remaining(since, now) {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
    }
    Slot::<SpringLoadKey>::set(ctx, key, since);
}

/// Since when the columns held over a covered graph window have been on its
/// visible part (#504); per window.
struct SpringLoadKey;
impl Key for SpringLoadKey {
    type Value = Option<f64>;
}

/// Opens the properties dialog of a graphic object: the Object Manager
/// (double-click on its row) and the figure (double-click on the object) go
/// through here (#113).
pub(super) fn open_shape_properties(
    ctx: &egui::Context,
    view: &mut GraphView,
    spec: &stokesforge_plot::PlotSpec,
    target: stokesforge_plot::ShapeRef,
) {
    view.set_tool(stokesforge_render_egui::GraphTool::Pointer);
    view.select_shape(Some(target));
    if let Some(draft) = target.get(spec).cloned() {
        Slot::<ShapePropertiesKey>::set(
            ctx,
            view.id().with("shape_properties"),
            ShapeProperties {
                target,
                draft,
                macro_open: false,
            },
        );
    }
}

/// The open properties dialog of a graphic object, per view.
struct ShapePropertiesKey;
impl Key for ShapePropertiesKey {
    type Value = ShapeProperties;
}

#[derive(Clone)]
struct ShapeProperties {
    target: stokesforge_plot::ShapeRef,
    draft: stokesforge_plot::ShapeSpec,
    /// The history macro is open (first setting applied).
    macro_open: bool,
}

/// Live settings (S-F1): each change of the draft is applied right
/// away inside a history macro; OK keeps it (a single entry),
/// Cancel aborts it and the object returns to its opening state.
fn shape_properties_ui(
    ctx: &egui::Context,
    view: &GraphView,
    graph: NodeId,
    actions: &mut Vec<Action>,
) {
    let id = view.id().with("shape_properties");
    let Some(mut edit) = Slot::<ShapePropertiesKey>::get(ctx, id) else {
        return;
    };
    let (project, user): (stokesforge_plot::SavedColors, stokesforge_plot::SavedColors) =
        saved_colors(ctx).unwrap_or_default();
    let mut env = PickerEnv {
        project,
        user,
        requests: Vec::new(),
    };
    let before = edit.draft.clone();
    // "Move with Data" (#775) converts through the layer as drawn.
    let transform = view
        .layer_transforms()
        .into_iter()
        .find(|(layer, _)| *layer == edit.target.panel)
        .map(|(_, transform)| transform);
    let outcome = modal_dialog(
        ctx,
        id.with("dialog"),
        &tr!("object-properties-title"),
        InteractiveSize::Default,
        |ui| {
            let moves = edit.draft.frame_corner.is_none();
            let convert = |draft: &stokesforge_plot::ShapeSpec| {
                transform.and_then(|transform| {
                    stokesforge_app_state::object_frame::set_shape(&transform, draft, !moves)
                })
            };
            let mut ticked = moves;
            let toggled = ui
                .add_enabled(
                    convert(&edit.draft).is_some(),
                    egui::Checkbox::new(&mut ticked, tr!("action-move-with-data")),
                )
                .on_hover_text(tr!("action-move-with-data", "hint"))
                .on_disabled_hover_text(tr!("error-move-with-data"))
                .changed();
            if edit.draft.frame_corner.is_some() {
                ui.label(stokesforge_widgets::theme::secondary_text(tr!(
                    "object-fixed-coordinates"
                )));
            }
            for (coordinate, value) in [
                ("X1", &mut edit.draft.x1),
                ("Y1", &mut edit.draft.y1),
                ("X2", &mut edit.draft.x2),
                ("Y2", &mut edit.draft.y2),
            ] {
                ui.horizontal(|ui| {
                    ui.label(tr!("object-coordinate", coordinate = coordinate));
                    number_field(
                        ui,
                        ("shape_coordinate", coordinate),
                        value,
                        &quantities::FREE,
                    );
                });
            }
            color_field(
                ui,
                &tr!("format-object-line-color"),
                &mut edit.draft.line_color,
                ColorUsage::Curves,
                Some(&tr!("format-object-line-color", "hint")),
                &mut env,
            );
            if edit.draft.kind.is_closed() {
                color_field(
                    ui,
                    &tr!("format-object-fill-color"),
                    &mut edit.draft.fill_color,
                    ColorUsage::Background,
                    Some(&tr!("format-object-fill-color", "hint")),
                    &mut env,
                );
            }
            ui.horizontal(|ui| {
                ui.label(tr!("format-object-line-width"));
                number_field(
                    ui,
                    "shape_line_width",
                    &mut edit.draft.line_width,
                    &quantities::SHAPE_LINE_WIDTH,
                );
            });
            // Only now: the click on the tick takes the focus from a field, and
            // the field commits its number, typed in the former unit, when it
            // is drawn. The fields show the result on the next frame.
            if toggled {
                if let Some(converted) = convert(&edit.draft) {
                    edit.draft = converted;
                    ui.ctx().request_repaint();
                }
            }
        },
    );
    actions.extend(env.requests.into_iter().map(SavedColorRequest::into_action));
    let changed = edit.draft != before;
    if changed {
        if !edit.macro_open {
            actions.push(Action::BeginShapeEdit);
            edit.macro_open = true;
        }
        actions.push(Action::SetShape {
            graph,
            target: edit.target,
            shape: Box::new(edit.draft.clone()),
        });
    }
    match outcome {
        DialogOutcome::Accept => {
            if edit.macro_open {
                actions.push(Action::EndShapeEdit { keep: true });
            }
            Slot::<ShapePropertiesKey>::remove(ctx, id);
        }
        DialogOutcome::Cancel => {
            if edit.macro_open {
                actions.push(Action::EndShapeEdit { keep: false });
            }
            Slot::<ShapePropertiesKey>::remove(ctx, id);
        }
        DialogOutcome::Open => {
            Slot::<ShapePropertiesKey>::set(ctx, id, edit);
        }
    }
}

/// An open graph — the **visible rendering** of phase R4 (task 4.6).
/// Content of a [`Tab::Graph`](crate::app::tab::Tab::Graph).
///
/// This is not a sketch of the final graph window: like this whole
/// bench, it is the proof that the end-to-end integration holds. What it
/// really shows, and no test shows:
///
/// - the figure itself, with its real fonts and its real HiDPI;
/// - the return to the initial framing, to abandon a zoom or a pan without
///   changing the data or the description of the graph.
fn graph_contents(
    ui: &mut egui::Ui,
    state: &AppState,
    actions: &mut Vec<Action>,
    graph_views: &mut HashMap<NodeId, GraphView>,
    graph_id: NodeId,
    front: bool,
) {
    let view = graph_views.entry(graph_id).or_default();
    graph_view_in(ui, view, state.snapshot(), graph_id, actions, front);
}

fn auto_margins_id() -> egui::Id {
    egui::Id::new("stokesforge_auto_margins")
}

/// Publishes the user's margins of the automatic framing (#529), every frame by
/// the root, so that a detached window (no `AppState`) draws with them too.
pub(super) fn publish_auto_margins(ctx: &egui::Context, margins: stokesforge_render::AutoMargins) {
    Slot::<AutoMarginsKey>::set(ctx, auto_margins_id(), margins);
}

struct AutoMarginsKey;
impl Key for AutoMarginsKey {
    type Value = stokesforge_render::AutoMargins;
}

/// The margins [`publish_auto_margins`] published; the defaults before the
/// first frame of the root.
pub(super) fn published_auto_margins(ctx: &egui::Context) -> stokesforge_render::AutoMargins {
    Slot::<AutoMarginsKey>::get(ctx, auto_margins_id()).unwrap_or_default()
}

/// Body of [`graph_contents`], factored over a [`GraphView`] and a
/// [`Snapshot`] already in hand rather than over `&AppState`/the table
/// [`StokesForgeApp::graph_views`](crate::app::StokesForgeApp::graph_views): this is what lets
/// the detached graph window (`detached_graph.rs`) paint a detached `Tab::Graph` with
/// **exactly** this function — no degraded version. `GraphView` does not have the global lock problem of
/// `AppState` that the cell/note input buffers have (its cache and its
/// navigation are already scoped per graph): no need for a separate
/// "detached" variant, unlike `grid_contents` of the grid crate/
/// [`note_contents`](crate::app::contents::note_contents).
pub(super) fn graph_view_contents(
    ui: &mut egui::Ui,
    view: &mut GraphView,
    snapshot: &Snapshot,
    graph_id: NodeId,
    actions: &mut Vec<Action>,
) {
    graph_view_in(ui, view, snapshot, graph_id, actions, true);
}

/// [`graph_view_contents`] for a graph that is, or is not, the content window in
/// front of its viewport (#727): a graph behind reads none of the figure's keys
/// (Delete, series and group shortcuts, annotation Delete) so that they reach the
/// window in front. A detached graph and a maximized one are always in front.
fn graph_view_in(
    ui: &mut egui::Ui,
    view: &mut GraphView,
    snapshot: &Snapshot,
    graph_id: NodeId,
    actions: &mut Vec<Action>,
    front: bool,
) {
    // The data an extension previews is drawn in place of the snapshot's, for
    // this graph's layout and paint only (#617).
    let extensions = super::extension_panel::published(ui.ctx());
    view.set_data_preview(extensions.generation, extensions.tree.clone());
    if extensions.tree.is_some() {
        // The latency measurement (`STOKESFORGE_EXTENSION_STATS`): this pass draws it.
        stokesforge_app_state::extension_stats::drawn(extensions.generation);
    }
    // The bands of the extensions attached to this graph: a strip cut from the
    // right of the available area, so that floating, maximised and detached
    // graphs all get it. Hidden in the Page Layout Mode.
    let bands = if view.layout_mode() {
        Vec::new()
    } else {
        super::extension_panel::bands_of(&extensions, graph_id)
    };
    if bands.is_empty() {
        graph_figure_contents(ui, view, snapshot, graph_id, actions, front);
        return;
    }
    let full = ui.available_rect_before_wrap();
    let width = super::extension_panel::BAND_WIDTH.min(full.width() * 0.6);
    let strip = egui::Rect::from_min_max(egui::pos2(full.right() - width, full.top()), full.max);
    let figure = egui::Rect::from_min_max(full.min, egui::pos2(strip.left(), full.bottom()));
    let mut figure_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(figure)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    figure_ui.set_clip_rect(ui.clip_rect().intersect(figure));
    graph_figure_contents(&mut figure_ui, view, snapshot, graph_id, actions, front);
    super::extension_panel::paint_bands(ui, strip, &bands, actions);
    ui.advance_cursor_after_rect(full);
}

/// The figure of [`graph_view_contents`], without the bands of the extensions.
fn graph_figure_contents(
    ui: &mut egui::Ui,
    view: &mut GraphView,
    snapshot: &Snapshot,
    graph_id: NodeId,
    actions: &mut Vec<Action>,
    front: bool,
) {
    let available = ui.available_size_before_wrap();
    // Page Layout Mode (#426): the view is fed with the unit, the snapping
    // grid and the ratio lock. Its keys are not read here: the root and the
    // detached viewports read them before any window is painted.
    super::page_layout::feed_view(ui.ctx(), view, graph_id);
    let layout_mode = view.layout_mode();
    super::page_layout::publish_layout_mode(ui.ctx(), graph_id, layout_mode);
    let controls_height = if layout_mode {
        super::page_layout::controls_height(ui.ctx(), graph_id)
    } else {
        0.0
    };
    // The figure takes everything left after the Page Layout Mode strip (#666:
    // outside that mode nothing is reserved). Reserving its full height avoids the same auto-growing mechanism that has
    // already hit the workbook windows: an overrun would make
    // `rect` change every frame, hence cause a cache miss on hover.
    let (area, _) = ui.allocate_exact_size(
        egui::vec2(available.x, (available.y - controls_height).max(0.0)),
        egui::Sense::hover(),
    );
    // In the mode, the rulers take a strip at the top and at the left, and the
    // figure leaves a margin around it (`LAYOUT_GRAB_MARGIN`).
    let strips = layout_mode.then(|| super::page_layout::split_strips(area));
    let outer = strips.as_ref().map_or(area, |strips| strips.figure);
    let contain = if layout_mode {
        outer.shrink(stokesforge_render_egui::LAYOUT_GRAB_MARGIN)
    } else {
        outer
    };
    // The displayed rectangle follows the available space (F11) with the ratio of
    // the figure (`GraphView::figure_layout`, #394: the sum of the cell sizes
    // plus the title band): "contain" scaling, bounded by the
    // limiting dimension. `paint_scaled` lays the figure out at its own size and
    // then enlarges or shrinks the shapes, text included: no
    // tick mark is recomputed for the window size (point 3 of
    // `retours-2026-09-24-bugs.md`). The child Ui bounds the
    // interactions without growing the parent window.
    publish_figure_area(ui.ctx(), graph_id, area.size());
    // The user's margins of the automatic framing (#529), before the layout
    // is read: the last tick label can move the right margin.
    view.set_figure_texts(
        &stokesforge_app_state::figure_texts::figure_texts()
            .with_margins(published_auto_margins(ui.ctx())),
    );
    // #512: a handle drag takes this frame's pointer before the figure is
    // sized, so the size drawn is not one frame behind the display scale.
    if layout_mode {
        view.advance_handle_drag(ui.ctx());
    }
    let layout = view.figure_layout(ui.ctx(), snapshot, graph_id).ok();
    let (fig_w, fig_h) = layout.as_ref().map_or(DEFAULT_FIGURE_SIZE, |l| l.size);
    if let Some(layout) = layout.clone() {
        publish_figure_layout(ui.ctx(), graph_id, layout);
    }
    let scale = if fig_w > 0 && fig_h > 0 {
        (contain.width() / fig_w as f32)
            .min(contain.height() / fig_h as f32)
            .max(0.0)
    } else {
        0.0
    };
    let rect = egui::Rect::from_center_size(
        contain.center(),
        egui::vec2(fig_w as f32 * scale, fig_h as f32 * scale),
    );
    // #512: a gesture that may grow the page (an outer edge of a regular grid,
    // an Alt line) draws the figure anchored at the opposite page edge, at the
    // scale of the drag, so the handle stays under the cursor; the display zooms out at the edge of `contain`. The
    // centred fit above comes back at the release.
    let rect = if layout_mode {
        view.set_layout_contain(contain);
        view.handle_drag_rect((fig_w as f32, fig_h as f32))
            .unwrap_or(rect)
    } else {
        rect
    };
    let mut figure_ui = ui.new_child(egui::UiBuilder::new().max_rect(outer));
    // The Page Layout Mode leaves a margin inside `outer` (#426).
    figure_ui.set_clip_rect(ui.clip_rect().intersect(outer));
    // A transparent background ("None" color, or partial opacity) shows on
    // white: without it, the figure would take the color of the window,
    // which is not that of the export. This white is painted **only here**,
    // under the figure, never in `stokesforge-render`: the SVG/PNG/PDF export
    // of a graph without a background stays transparent (invariant 5, read
    // the other way; test `a_colorless_background_gives_a_transparent_png`).
    let background = stokesforge_core::compose::current_plot_spec(&snapshot.tree, graph_id)
        .map(|spec| spec.background)
        .unwrap_or_default();
    if let Some(backdrop) = display_backdrop(&background) {
        figure_ui.painter().rect_filled(rect, 0.0, backdrop);
    }
    // The box the number fields of the layout strip edit: read before the
    // canvas is painted, because a click on another box there selects it in
    // this very frame and the typed number must go to the box it was typed
    // for (#498).
    let inspected_box = view.selected_box();
    match view.paint_scaled(&figure_ui, rect, snapshot, graph_id) {
        Ok(_) => {
            publish_axis_bounds(ui.ctx(), view, graph_id);
            if let Some(spec) =
                stokesforge_core::compose::current_plot_spec(&snapshot.tree, graph_id)
            {
                layer_badges(&figure_ui, view, &spec, graph_id, outer);
            }
            graph_context_menu(ui, view, &snapshot.tree, graph_id, actions);
            annotation_interactions(ui, view, &snapshot.tree, graph_id, actions, front);
            if let Some(spec) =
                stokesforge_core::compose::current_plot_spec(&snapshot.tree, graph_id)
            {
                calculation_handles(ui, view, &snapshot.tree, graph_id, &spec, actions);
            }
            if !layout_mode
                && front
                && !keyboard_focus_outside_grid(ui.ctx())
                && !super::project_manager::owns_keyboard(ui.ctx())
            {
                if let Some(spec) =
                    stokesforge_core::compose::current_plot_spec(&snapshot.tree, graph_id)
                {
                    if let Some(group) = view.selected_group() {
                        // A selected group (#197): same gestures as with the
                        // Object Manager keyboard; renaming is done in place
                        // in the graph (#206), as the tree may be hidden
                        // or folded.
                        let mut requests = Vec::new();
                        group_shortcuts(
                            ui.ctx(),
                            graph_id,
                            group,
                            &selected_manager_set(view),
                            &spec,
                            actions,
                            &mut requests,
                        );
                        for request in requests {
                            if let ObjectManagerRequest::RenameGroup(group) = request {
                                open_group_name_editor_in_graph(ui.ctx(), view, &spec, group);
                            }
                        }
                        if ui.input_mut(|i| {
                            i.consume_shortcut(&stokesforge_widgets::keys::KEY_DELETE)
                        }) {
                            let set = selected_manager_set(view);
                            actions.push(if set.len() > 1 {
                                Action::RemovePlotObjects {
                                    graph: graph_id,
                                    targets: set,
                                }
                            } else {
                                Action::RemovePlotObject {
                                    graph: graph_id,
                                    target: stokesforge_app_state::object_manager::VisibilityTarget::SeriesGroup(group),
                                }
                            });
                        }
                    } else if let Some(series) = view.selected_series() {
                        let mut requests = Vec::new();
                        let set = view.selected_series_set();
                        series_shortcuts(
                            ui.ctx(),
                            graph_id,
                            series,
                            &set,
                            &spec,
                            actions,
                            &mut requests,
                        );
                        for request in requests {
                            if let ObjectManagerRequest::Rename(series) = request {
                                open_series_name_editor(
                                    ui.ctx(),
                                    view,
                                    &snapshot.tree,
                                    graph_id,
                                    series,
                                );
                            }
                        }
                        if ui.input_mut(|i| {
                            i.consume_shortcut(&stokesforge_widgets::keys::KEY_DELETE)
                        }) {
                            // Delete removes every selected curve at once (#705).
                            actions.push(if set.len() > 1 {
                                Action::RemoveSeriesSet {
                                    graph: graph_id,
                                    panel: series.panel,
                                    sources: set.iter().map(|s| s.index).collect(),
                                }
                            } else {
                                Action::RemovePlotObject {
                                    graph: graph_id,
                                    target: stokesforge_app_state::object_manager::VisibilityTarget::Series(
                                        series,
                                    ),
                                }
                            });
                        }
                    }
                }
            }
            shape_properties_ui(ui.ctx(), view, graph_id, actions);
            if let Some(strips) = &strips {
                let unit = super::page_layout::length_unit(ui.ctx());
                super::page_layout::paint_rulers(ui, strips, view, unit);
                let (controls, _) = ui.allocate_exact_size(
                    egui::vec2(available.x, controls_height),
                    egui::Sense::hover(),
                );
                let mut strip_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(controls)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                strip_ui.set_clip_rect(ui.clip_rect().intersect(controls));
                if let Some(spec) =
                    stokesforge_core::compose::current_plot_spec(&snapshot.tree, graph_id)
                {
                    super::page_layout::inspector(
                        &mut strip_ui,
                        view,
                        &spec,
                        layout.as_ref(),
                        graph_id,
                        inspected_box,
                        actions,
                    );
                }
            }
        }
        Err(err) => {
            // Inside `area`: nothing is reserved below it (#666).
            let mut err_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(area)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            err_ui.colored_label(
                err_ui.visuals().error_fg_color,
                stokesforge_app_state::errors::render::error_message(&err),
            );
        }
    }
}

fn axis_bounds_id(graph: NodeId) -> egui::Id {
    egui::Id::new(("stokesforge_axis_bounds", graph))
}

fn ascending((a, b): (f64, f64)) -> (f64, f64) {
    (a.min(b), a.max(b))
}

/// Publishes the bounds of the last draw of `graph`: the properties window,
/// which does not have the [`GraphView`], shows them grayed out under "Auto range".
fn publish_axis_bounds(ctx: &egui::Context, view: &GraphView, graph: NodeId) {
    let Some(drawn) = view.last_drawn() else {
        return;
    };
    let bounds: Vec<PanelBounds> = drawn
        .panels
        .iter()
        .map(|panel| PanelBounds {
            index: panel.index,
            bottom: Some(ascending(panel.x_range)),
            left: Some(ascending(panel.y_range)),
            hidden: panel.hidden_points,
        })
        .collect();
    Slot::<AxisBoundsKey>::set(ctx, axis_bounds_id(graph), bounds);
}

/// The bounds of every layer of a graph, as its last painted view published them.
struct AxisBoundsKey;
impl Key for AxisBoundsKey {
    type Value = Vec<PanelBounds>;
}

/// Publishes bounds by hand: the tests of the properties window, which
/// have no painted view, need them for the From / To fields under Auto.
#[cfg(test)]
pub(super) fn set_published_axis_bounds(
    ctx: &egui::Context,
    graph: NodeId,
    bounds: Vec<PanelBounds>,
) {
    Slot::<AxisBoundsKey>::set(ctx, axis_bounds_id(graph), bounds);
}

/// The bounds published for every layer of `graph`; empty for lack of a
/// painted view. The properties window reads them and hands them to its body.
pub(super) fn published_all_axis_bounds(ctx: &egui::Context, graph: NodeId) -> Vec<PanelBounds> {
    Slot::<AxisBoundsKey>::get(ctx, axis_bounds_id(graph)).unwrap_or_default()
}

/// The bounds published for the layer `panel` of `graph`; `None` for lack of a
/// painted view.
#[cfg(test)]
pub(super) fn published_axis_bounds(
    ctx: &egui::Context,
    graph: NodeId,
    panel: usize,
) -> Option<PanelBounds> {
    Slot::<AxisBoundsKey>::get(ctx, axis_bounds_id(graph))?
        .into_iter()
        .find(|bounds| bounds.index == panel)
}

/// Publishes the layout of the figure of `graph`, as its view last laid it out
/// (#394): the size in points, the title band and the cell breakpoints. The PNG
/// resolution labels of the menus and the size fields of Graph Properties read
/// it without a [`GraphView`], and the window that follows the figure compares
/// the size with the previous one.
fn publish_figure_layout(ctx: &egui::Context, graph: NodeId, layout: FigureLayout) {
    Slot::<FigureLayoutKey>::set(ctx, figure_layout_id(graph), layout);
}

/// The layout of the figure of a graph, as its view last laid it out.
struct FigureLayoutKey;
impl Key for FigureLayoutKey {
    type Value = FigureLayout;
}

/// The area the figure of a graph is contained in.
struct FigureAreaKey;
impl Key for FigureAreaKey {
    type Value = egui::Vec2;
}

/// Publishes the area the figure of `graph` is contained in (the window's
/// content, controls left out): the window that follows the figure measures
/// what its frame adds around it (#394).
fn publish_figure_area(ctx: &egui::Context, graph: NodeId, area: egui::Vec2) {
    Slot::<FigureAreaKey>::set(ctx, egui::Id::new(("stokesforge_figure_area", graph)), area);
}

/// The area `graph`'s figure was last contained in; `None` before a painted view.
pub(super) fn published_figure_area(ctx: &egui::Context, graph: NodeId) -> Option<egui::Vec2> {
    Slot::<FigureAreaKey>::get(ctx, egui::Id::new(("stokesforge_figure_area", graph)))
}

/// The figure layout `graph` last published; `None` for lack of a painted view.
pub(super) fn published_figure_layout(ctx: &egui::Context, graph: NodeId) -> Option<FigureLayout> {
    Slot::<FigureLayoutKey>::get(ctx, figure_layout_id(graph))
}

/// The stored position of the top-left corner of the image of `graph`, in page
/// points, when the figure is in free placement (#398); `None` on the grid.
/// The window follows its moves so that page coordinates stay still on screen.
pub(super) fn published_figure_origin(ctx: &egui::Context, graph: NodeId) -> Option<(f64, f64)> {
    published_figure_layout(ctx, graph)
        .filter(|layout| layout.placement == stokesforge_plot::LayerPlacement::Free)
        .map(|layout| layout.free_origin)
}

/// The figure size `graph` last published, in points.
pub(super) fn published_figure_size(ctx: &egui::Context, graph: NodeId) -> Option<(u32, u32)> {
    published_figure_layout(ctx, graph).map(|layout| layout.size)
}

fn figure_layout_id(graph: NodeId) -> egui::Id {
    egui::Id::new(("stokesforge_figure_layout", graph))
}

/// The active layer of `graph`, as its last painted view published it
/// (#161): readable from a workbook menu or a neighboring window, which
/// have no access to the [`GraphView`]. The first layer for lack of a painted view.
pub(super) fn published_active_panel(ctx: &egui::Context, graph: NodeId) -> usize {
    Slot::<ActivePanelKey>::get(ctx, active_panel_id(graph)).unwrap_or(0)
}

/// The active layer of a graph, as its last painted view published it.
struct ActivePanelKey;
impl Key for ActivePanelKey {
    type Value = usize;
}

fn active_panel_id(graph: NodeId) -> egui::Id {
    egui::Id::new(("stokesforge_active_panel", graph))
}

/// Publishes the active layer by hand: the tests of the menus and windows
/// that read [`published_active_panel`] have no painted view.
#[cfg(test)]
pub(super) fn set_published_active_panel(ctx: &egui::Context, graph: NodeId, panel: usize) {
    Slot::<ActivePanelKey>::set(ctx, active_panel_id(graph), panel);
}

/// Publishes the layer selection by hand (see [`set_published_active_panel`]).
#[cfg(test)]
pub(super) fn set_published_layer_selection(
    ctx: &egui::Context,
    graph: NodeId,
    layers: Vec<usize>,
) {
    Slot::<LayerSelectionKey>::set(ctx, layer_selection_id(graph), layers);
}

/// The other layers selected with Shift + click in `graph` (#398), as its last
/// painted view published them: base layers in click order, the active layer
/// not among them. Read by the Layout menu of the bar, which has no access to
/// the [`GraphView`]. Empty on the grid and for lack of a painted view.
pub(super) fn published_layer_selection(ctx: &egui::Context, graph: NodeId) -> Vec<usize> {
    Slot::<LayerSelectionKey>::get(ctx, layer_selection_id(graph)).unwrap_or_default()
}

/// The extra layers selected in a graph, as its last painted view published them.
struct LayerSelectionKey;
impl Key for LayerSelectionKey {
    type Value = Vec<usize>;
}

fn layer_selection_id(graph: NodeId) -> egui::Id {
    egui::Id::new(("stokesforge_layer_selection", graph))
}

/// Layer marker (#161), Origin style: a small number per
/// layer at the top left of its own cell (#395; side by side for the overlays of
/// one cell, in the corner of the window for a layer not drawn), the active layer's highlighted;
/// clicking a number activates the layer. Interface marker painted over the
/// figure: never in the export nor in the figure copy.
fn layer_badges(
    ui: &egui::Ui,
    view: &mut GraphView,
    spec: &stokesforge_plot::PlotSpec,
    graph: NodeId,
    outer: egui::Rect,
) {
    let active = view.active_panel(spec);
    let extra = view.extra_layers(spec);
    let bases = spec.cell_bases();
    Slot::<ActivePanelKey>::set(ui.ctx(), active_panel_id(graph), active);
    Slot::<LayerSelectionKey>::set(ui.ctx(), layer_selection_id(graph), extra.clone());
    // Free placement (#398): a thin outline around each selected frame, the
    // reference included while other layers are selected. Interface overlay,
    // never exported.
    if !extra.is_empty() {
        let stroke = egui::Stroke::new(1.5, ui.visuals().selection.bg_fill);
        for &base in bases.get(active).iter().copied().chain(&extra) {
            if let Some(rect) = view.plot_rect_screen(base) {
                ui.painter()
                    .rect_stroke(rect, 0.0, stroke, egui::StrokeKind::Outside);
            }
        }
    }
    let side = 18.0;
    let gap = 3.0;
    // Badges already placed per anchor (the cell's outer corner, or the window
    // corner for a layer not drawn): overlays of one cell go side by side.
    let mut placed: Vec<(egui::Pos2, usize)> = Vec::new();
    for index in 0..spec.panels.len() {
        let anchor = view
            .cell_rect_screen(index)
            .map_or(outer.left_top(), |cell| cell.left_top());
        let slot = match placed.iter_mut().find(|(pos, _)| *pos == anchor) {
            Some((_, count)) => {
                *count += 1;
                *count - 1
            }
            None => {
                placed.push((anchor, 1));
                0
            }
        };
        let rect = egui::Rect::from_min_size(
            anchor + egui::vec2(4.0 + slot as f32 * (side + gap), 4.0),
            egui::vec2(side, side),
        );
        if !outer.contains_rect(rect) {
            continue;
        }
        let number = index + 1;
        let response = ui
            .interact(
                rect,
                view.id().with(("layer_badge", index)),
                egui::Sense::click(),
            )
            .on_hover_text(tr!("plot-layer-badge", "hint", n = number.to_string()));
        let selected = index == active || bases.get(index).is_some_and(|base| extra.contains(base));
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::Button,
                ui.is_enabled(),
                selected,
                tr!("plot-layer-badge-accessible", n = number.to_string()),
            )
        });
        let visuals = ui.visuals();
        let (fill, ink) = if index == active {
            (visuals.selection.bg_fill, visuals.selection.stroke.color)
        } else if response.hovered() {
            (
                visuals.widgets.hovered.bg_fill,
                visuals.widgets.hovered.fg_stroke.color,
            )
        } else {
            (
                visuals.widgets.inactive.bg_fill,
                visuals.widgets.inactive.fg_stroke.color,
            )
        };
        let painter = ui.painter();
        painter.rect_filled(rect, 3.0, fill);
        if selected && index != active {
            painter.rect_stroke(
                rect,
                3.0,
                egui::Stroke::new(1.5, visuals.selection.bg_fill),
                egui::StrokeKind::Inside,
            );
        }
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            number.to_string(),
            egui::FontId::proportional(11.0),
            ink,
        );
        if response.clicked() {
            // Shift + click selects without changing the reference (#398).
            if ui.input(|input| input.modifiers.shift)
                && spec.layer_placement == stokesforge_plot::LayerPlacement::Free
            {
                view.toggle_extra_layer(index, spec);
                let extra = view.extra_layers(spec);
                Slot::<LayerSelectionKey>::set(ui.ctx(), layer_selection_id(graph), extra);
            } else {
                view.set_active_panel(index, spec);
                view.clear_extra_layers();
                Slot::<ActivePanelKey>::set(ui.ctx(), active_panel_id(graph), index);
                Slot::<LayerSelectionKey>::set(
                    ui.ctx(),
                    layer_selection_id(graph),
                    Vec::<usize>::new(),
                );
            }
            // The badge is a click in the figure (#737).
            view.show_active_layer(spec);
        }
    }
}

/// Display white under a figure whose background is (semi-)transparent —
/// `None` under an opaque background, which already covers everything. The
/// transparent background is thus seen composed over white, as the automatic ink
/// judges it (`stokesforge_render::color::over_white`).
fn display_backdrop(background: &str) -> Option<egui::Color32> {
    stokesforge_widgets::color_picker::parse_hex(background)
        .is_some_and(|[_, _, _, alpha]| alpha < 255)
        .then_some(egui::Color32::WHITE)
}

/// The [`ContextHit`] of a figure, written at the right-click and read while the
/// menu is open.
struct ContextHitKey;
impl Key for ContextHitKey {
    type Value = ContextHit;
}

/// What the right-click targeted in the figure, read **at the time of the click** and
/// remembered: the menu stays open for several frames, during which the
/// pointer moves.
#[derive(Debug, Clone, Copy)]
struct ContextHit {
    /// The component, for the grayed header and the properties page of the background.
    target: PlotTarget,
    /// The object that has its own menu (curve, free text, object, title,
    /// legend, axis) — the same as in the Object Manager.
    object: Option<VisibilityTarget>,
    /// A legend entry: no Object Manager node, its own menu.
    legend_entry: Option<ContextText>,
    /// The egui pixel of the click: insertion point of a text or a shape.
    pos: Option<egui::Pos2>,
    /// The data point under the click, for "Add Text".
    point: Option<(usize, f64, f64)>,
    /// The layer under the click (#398): the plot area's, else the active one.
    layer: Option<usize>,
}

/// Context menu of the figure (#152): a right-click (without dragging — the
/// secondary drag remains the rubber-band zoom of `stokesforge-render-egui`)
/// opens **the menu of the targeted object**, that of the Object Manager
/// ([`object_node_menu`]), or, on the background and the plot area, Add Text,
/// Insert Object, Export and Properties…. A right-click on a curve
/// selects it. The grayed header names the target: the figure is the only place
/// where it is not obvious.
fn graph_context_menu(
    ui: &egui::Ui,
    view: &mut GraphView,
    tree: &Tree,
    graph_id: NodeId,
    actions: &mut Vec<Action>,
) {
    let Some(response) = view.response().cloned() else {
        return;
    };
    let hit_id = response.id.with("context_hit");
    if response.secondary_clicked() {
        let spec = stokesforge_core::compose::current_plot_spec(tree, graph_id);
        let pos = response.interact_pointer_pos();
        let component = pos.and_then(|pos| view.component_at(pos));
        let annotation = pos.and_then(|pos| view.annotation_at(pos));
        let shape = pos.and_then(|pos| view.shape_at(pos));
        let series = pos
            .filter(|_| matches!(component, None | Some(PlotComponent::PlotArea { .. })))
            .zip(spec.as_ref())
            .and_then(|(pos, spec)| view.series_at(pos, spec));
        let target = match (annotation, shape) {
            (Some(annotation), _) => PlotTarget::Annotation(annotation),
            (None, Some(shape)) => PlotTarget::Object(shape),
            (None, None) => plot_target(
                component,
                &|panel, side| match spec.as_ref() {
                    Some(spec) => PlotAxis::from_side(cell_sides::place_of(spec, panel, side)),
                    None => PlotAxis::from_side(side),
                },
                &|rank| {
                    view.last_drawn()
                        .and_then(|last| last.panels.get(rank))
                        .map_or(rank, |drawn| drawn.index)
                },
            ),
        };
        let object = if let Some(annotation) = annotation {
            Some(VisibilityTarget::Annotation(annotation))
        } else if let Some(shape) = shape {
            Some(VisibilityTarget::Shape(shape))
        } else if let Some(series) = series {
            Some(VisibilityTarget::Series(series))
        } else {
            match component {
                Some(PlotComponent::Text(text)) => Some(VisibilityTarget::Text(text)),
                Some(
                    PlotComponent::Axis { panel, side } | PlotComponent::TickLabels { panel, side },
                ) => axis_target(view, panel, side),
                _ => None,
            }
        };
        // Title, axis title, legend or legend entry targeted (issue #53).
        let legend_entry = match component {
            Some(PlotComponent::LegendEntry { panel, curve }) => view
                .last_drawn()
                .and_then(|last| last.panels.get(panel))
                .map(|drawn| ContextText::LegendEntry {
                    legend: drawn.index,
                    curve,
                }),
            _ => None,
        };
        // A right-click on an object selects it, like a simple click.
        // Inside a selection of several curves it keeps the selection (#705).
        let inside = object.is_some_and(|object| {
            let set = selected_manager_set(view);
            set.len() > 1 && set.contains(&object)
        });
        if let (Some(spec), Some(object)) = (spec.as_ref(), object) {
            match super::object_manager_ui::object_ref_of(object) {
                // The set is kept, the object pointed at becomes its lead.
                Some(reference) if inside => super::object_manager_ui::select_by_click(
                    view,
                    reference,
                    stokesforge_app_state::click_select::Click {
                        secondary: true,
                        ..Default::default()
                    },
                    spec,
                ),
                _ => select_manager_target(view, Some(object), spec),
            }
            // An axis leaves the selected object alone: no node under it (#737).
            view.drop_node_under_selection();
        }
        let layer = match component {
            Some(PlotComponent::PlotArea { panel }) => view
                .last_drawn()
                .and_then(|last| last.panels.get(panel))
                .map(|drawn| drawn.index),
            _ => None,
        }
        .or_else(|| spec.as_ref().map(|spec| view.active_panel(spec)));
        let hit = ContextHit {
            target,
            object,
            legend_entry,
            pos,
            point: pos.and_then(|pos| view.data_at(pos)),
            layer,
        };
        Slot::<ContextHitKey>::set(ui.ctx(), hit_id, hit);
    }
    let mut requests = Vec::new();
    let mut insert = None;
    // The legend lines the open menu aims at (#757); empty without one.
    let mut aimed = Vec::new();
    context_menu(&response, |ui| {
        let hit: ContextHit = Slot::<ContextHitKey>::get(ui.ctx(), hit_id).unwrap_or(ContextHit {
            target: PlotTarget::Background,
            object: None,
            legend_entry: None,
            pos: None,
            point: None,
            layer: None,
        });
        ui.weak(hit.target.label());
        let spec = stokesforge_core::compose::current_plot_spec(tree, graph_id);
        match (hit.object, hit.legend_entry, spec.as_ref()) {
            (Some(object), _, Some(spec)) => object_node_menu(
                ui,
                MenuSurface::Figure,
                graph_id,
                object,
                &selected_manager_set(view),
                spec,
                stokesforge_app_state::object_manager::Shown::BASE,
                actions,
                &mut requests,
            ),
            (None, Some(entry), _) => {
                aimed = legend_entry_menu(
                    ui,
                    view,
                    tree,
                    graph_id,
                    entry,
                    &selected_manager_set(view),
                    actions,
                    &mut requests,
                );
            }
            _ => background_menu(ui, view, tree, graph_id, &hit, actions, &mut insert),
        }
    });
    view.paint_legend_marks(ui.painter(), &aimed);
    let ctx = ui.ctx().clone();
    for request in requests {
        apply_object_request(&ctx, view, tree, graph_id, request, actions);
    }
    if let Some((pos, kind)) = insert {
        if let Some(spec) = stokesforge_core::compose::current_plot_spec(tree, graph_id) {
            view.insert_shape_at(pos, kind, &spec);
        }
    }
}

/// Legend entry: edit its text, Reset Position, the Show in Legend tick of its
/// curve (#757) and Hide of the whole legend, then `Properties…` (Legend page).
#[allow(clippy::too_many_arguments)]
fn legend_entry_menu(
    ui: &mut egui::Ui,
    view: &GraphView,
    tree: &Tree,
    graph_id: NodeId,
    entry: ContextText,
    set: &[VisibilityTarget],
    actions: &mut Vec<Action>,
    requests: &mut Vec<ObjectManagerRequest>,
) -> Vec<stokesforge_plot::SeriesRef> {
    // The curves of the tick, handed back to be marked in the legend (#757).
    let mut aimed = Vec::new();
    // The legend that shows the line (#746), whatever the curve's own layer.
    let legend = match entry {
        ContextText::LegendEntry { legend, .. } => {
            Some(stokesforge_plot::TextTarget::Legend { panel: legend })
        }
        _ => None,
    };
    let spec = stokesforge_core::compose::current_plot_spec(tree, graph_id);
    let legend = legend.zip(spec.as_ref());
    let mut sections = MenuSections::new();
    sections.section(ui, true, |ui| {
        if ui.add(MenuEntry::new(tr!("action-edit-text"))).clicked() {
            requests.push(ObjectManagerRequest::EditText(entry));
            ui.close();
        }
        if let Some((legend, spec)) = legend {
            reset_position_entry(ui, legend.is_moved(spec), actions, || {
                Action::SetTextAnchor {
                    graph: graph_id,
                    target: legend,
                    anchor: None,
                }
            });
        }
    });
    sections.section(ui, legend.is_some(), |ui| {
        if let Some((legend, spec)) = legend {
            // The line of its curve, or of every selected curve when its curve
            // is one of them (#757).
            if let ContextText::LegendEntry {
                legend: holder,
                curve,
            } = entry
            {
                let checked = spec.series_at(curve).is_some_and(|s| s.show_in_legend);
                // A line merged by a whole-figure legend acts on all its
                // curves (#775).
                for target in
                    super::object_manager_ui::set_targets(set, VisibilityTarget::Series(curve))
                {
                    let VisibilityTarget::Series(series) = target else {
                        continue;
                    };
                    for other in view.legend_line_curves(holder, series) {
                        if !aimed.contains(&other) {
                            aimed.push(other);
                        }
                    }
                }
                super::object_manager_ui::show_in_legend_entry(
                    ui,
                    graph_id,
                    spec,
                    aimed.clone(),
                    checked,
                    super::object_manager_ui::LegendTickOn::Line,
                    actions,
                );
            }
            if ui.add(MenuEntry::new(tr!("action-hide-legend"))).clicked() {
                actions.push(Action::SetPlotVisibility {
                    graph: graph_id,
                    target: VisibilityTarget::Text(legend),
                    visible: false,
                });
                ui.close();
            }
        }
    });
    sections.section(ui, true, |ui| {
        if ui
            .add(MenuEntry::new(tr!("action-properties")))
            .on_hover_text(tr!("action-properties", "hint"))
            .clicked()
        {
            // The legend clicked, not that of the active layer (#775).
            if let ContextText::LegendEntry { legend, .. } = entry {
                actions.push(Action::OpenObjectProperties {
                    graph: graph_id,
                    target: VisibilityTarget::Text(stokesforge_plot::TextTarget::Legend {
                        panel: legend,
                    }),
                });
            }
            ui.close();
        }
    });
    aimed
}

/// Figure background and plot area: Add Text, Insert Object ▸, the themes,
/// Layout ▸ and New Axis Layer ▸, Export ▸, then `Properties…` on the
/// component's page.
fn background_menu(
    ui: &mut egui::Ui,
    view: &mut GraphView,
    tree: &Tree,
    graph_id: NodeId,
    hit: &ContextHit,
    actions: &mut Vec<Action>,
    insert: &mut Option<(egui::Pos2, stokesforge_render_egui::ShapeKind)>,
) {
    let mut sections = MenuSections::new();
    sections.section(ui, true, |ui| {
        if ui
            .add_enabled(hit.point.is_some(), MenuEntry::new(tr!("action-add-text")))
            .on_hover_text(tr!("action-add-text", "hint"))
            .on_disabled_hover_text(tr!("action-add-text", "disabled"))
            .clicked()
        {
            if let Some(point) = hit.point {
                add_annotation_at(ui.ctx(), view, tree, graph_id, point);
            }
            ui.close();
        }
        menu_button(ui, tr!("menu-insert-object"), |ui| {
            for (label, kind) in [
                (
                    tr!("tool-rectangle"),
                    stokesforge_render_egui::ShapeKind::Rectangle,
                ),
                (
                    tr!("tool-ellipse"),
                    stokesforge_render_egui::ShapeKind::Ellipse,
                ),
                (tr!("tool-line"), stokesforge_render_egui::ShapeKind::Line),
                (tr!("tool-arrow"), stokesforge_render_egui::ShapeKind::Arrow),
            ] {
                if ui
                    .add_enabled(hit.point.is_some(), MenuEntry::new(label))
                    .on_disabled_hover_text(tr!("action-add-text", "disabled"))
                    .clicked()
                {
                    *insert = hit.pos.map(|pos| (pos, kind));
                    ui.close();
                }
            }
        });
    });
    // Graph themes (#541): exactly Copy Theme, Paste Theme and Apply Theme….
    sections.section(ui, true, |ui| {
        super::theme_menu::theme_menu_entries(ui, &[graph_id], false, actions);
    });
    // Layout (#398): the content of the Layout menu of the bar, one level
    // down (an accepted exception to the depth of two, `docs/menus.md`). The
    // reference is the layer under the click.
    let spec = stokesforge_core::compose::current_plot_spec(tree, graph_id);
    if let Some(spec) = spec.as_ref() {
        let extra = view.extra_layers(spec);
        // Inside the selection of layers the reference stays the active layer.
        let active = hit
            .layer
            .filter(|layer| !view.layer_in_selection(*layer, spec))
            .unwrap_or_else(|| view.active_panel(spec));
        sections.section(ui, true, |ui| {
            menu_button(ui, tr!("menu-layout"), |ui| {
                super::menus::layout_menu_contents(
                    ui, tree, graph_id, spec, active, &extra, actions,
                );
            });
            super::menus::new_axis_layer_menu(ui, graph_id, Some(spec), active, actions);
        });
    }
    sections.section(ui, true, |ui| {
        menu_button(ui, tr!("menu-export"), |ui| {
            if ui
                .add(
                    MenuEntry::new(tr!("action-export-graph"))
                        .shortcut_text(ui.ctx().format_shortcut(&SHORTCUT_EXPORT_GRAPH)),
                )
                .on_hover_text(tr!("action-export-graph", "hint"))
                .clicked()
            {
                request_graph_export(Some(view), tree, graph_id, actions);
                ui.close();
            }
            if ui
                .add(
                    MenuEntry::new(tr!("action-copy-graph"))
                        .shortcut_text(ui.ctx().format_shortcut(&SHORTCUT_COPY)),
                )
                .on_hover_text(tr!("action-copy-graph", "hint"))
                .clicked()
            {
                if let Some(spec) = stokesforge_core::compose::current_plot_spec(tree, graph_id) {
                    actions.push(Action::CopyGraphFigure {
                        graph: graph_id,
                        spec: Box::new(view.framed_spec(&spec)),
                    });
                }
                ui.close();
            }
            if ui
                .add(
                    MenuEntry::new(tr!("action-copy-graph-with-data"))
                        .shortcut_text(ui.ctx().format_shortcut(&SHORTCUT_COPY_GRAPH_WITH_DATA)),
                )
                .on_hover_text(super::figure_copy::copy_with_data_hint())
                .clicked()
            {
                if let Some(spec) = stokesforge_core::compose::current_plot_spec(tree, graph_id) {
                    actions.push(Action::CopyGraphWithData {
                        graph: graph_id,
                        spec: Box::new(view.framed_spec(&spec)),
                    });
                }
                ui.close();
            }
        });
    });
    sections.section(ui, true, |ui| {
        if ui
            .add(MenuEntry::new(tr!("action-properties")))
            .on_hover_text(tr!("action-properties", "hint"))
            .clicked()
        {
            actions.push(hit.target.open_settings(graph_id));
            ui.close();
        }
    });
}

/// Properties pages: a single set for Graph and its right-click.
pub(super) fn graph_properties_menu(ui: &mut egui::Ui, graph: NodeId, actions: &mut Vec<Action>) {
    for (label, hint, tab) in [
        (
            tr!("menu-graph-properties"),
            tr!("menu-graph-properties", "hint"),
            PlotSettingsTab::Essentials,
        ),
        (
            tr!("menu-graph-plot-area"),
            tr!("menu-graph-plot-area", "hint"),
            PlotSettingsTab::PlotArea,
        ),
        (
            tr!("menu-graph-axes"),
            tr!("menu-graph-axes", "hint"),
            PlotSettingsTab::Axes,
        ),
        (
            tr!("menu-graph-series"),
            tr!("menu-graph-series", "hint"),
            PlotSettingsTab::Series,
        ),
        (
            tr!("menu-graph-legend"),
            tr!("menu-graph-legend", "hint"),
            PlotSettingsTab::Legend,
        ),
        (
            tr!("menu-graph-theme"),
            tr!("menu-graph-theme", "hint"),
            PlotSettingsTab::Theme,
        ),
    ] {
        if ui.add(MenuEntry::new(label)).on_hover_text(hint).clicked() {
            actions.push(Action::OpenPlotSettings {
                graph,
                tab,
                axis: None,
                section: None,
            });
            ui.close();
        }
    }
}

/// The one history entry of a set of titles and legends moved together on the
/// figure (`GraphEvent::LinkedTextsMoved`, #732).
fn moved_linked_texts_action(
    graph: NodeId,
    anchors: Vec<(stokesforge_plot::TextTarget, stokesforge_plot::TextAnchor)>,
    offsets: Vec<(usize, stokesforge_plot::LegendOffset)>,
) -> Action {
    Action::SetLinkedTexts {
        graph,
        edits: anchors
            .into_iter()
            .map(|(target, anchor)| LinkedTextEdit::Anchor(target, anchor))
            .chain(
                offsets
                    .into_iter()
                    .map(|(panel, offset)| LinkedTextEdit::LegendOffset(panel, offset)),
            )
            .collect(),
    }
}

/// The one history entry of a set of texts and shapes moved together on the
/// figure (`GraphEvent::FreeObjectsMoved`, #705).
fn moved_free_objects_action(
    graph: NodeId,
    annotations: Vec<(
        stokesforge_plot::AnnotationRef,
        stokesforge_render_egui::AnnotationSpec,
    )>,
    shapes: Vec<(
        stokesforge_plot::ShapeRef,
        stokesforge_render_egui::ShapeSpec,
    )>,
) -> Action {
    Action::SetFreeObjects {
        graph,
        annotations: annotations
            .into_iter()
            .map(|(target, annotation)| (target, Box::new(annotation)))
            .collect(),
        shapes: shapes
            .into_iter()
            .map(|(target, shape)| (target, Box::new(shape)))
            .collect(),
    }
}

fn annotation_interactions(
    ui: &egui::Ui,
    view: &mut GraphView,
    tree: &Tree,
    graph: NodeId,
    actions: &mut Vec<Action>,
    front: bool,
) {
    for event in view.take_events() {
        match event {
            stokesforge_render_egui::GraphEvent::PlaceText { panel, x, y } => {
                add_annotation_at(ui.ctx(), view, tree, graph, (panel, x, y));
                view.set_tool(stokesforge_render_egui::GraphTool::Pointer);
            }
            stokesforge_render_egui::GraphEvent::EditAnnotation(target) => {
                open_annotation_editor(ui.ctx(), view, tree, graph, target);
            }
            stokesforge_render_egui::GraphEvent::AnnotationMoved { target, annotation } => {
                actions.push(Action::SetAnnotation {
                    graph,
                    target,
                    annotation: Box::new(annotation),
                });
            }
            stokesforge_render_egui::GraphEvent::FreeObjectsMoved {
                annotations,
                shapes,
            } => {
                actions.push(moved_free_objects_action(graph, annotations, shapes));
            }
            stokesforge_render_egui::GraphEvent::LinkedTextsMoved { anchors, offsets } => {
                actions.push(moved_linked_texts_action(graph, anchors, offsets));
            }
            stokesforge_render_egui::GraphEvent::ShapeChanged { target, shape } => {
                actions.push(Action::SetShape {
                    graph,
                    target,
                    shape: Box::new(shape),
                });
            }
            stokesforge_render_egui::GraphEvent::EditText(target) => {
                open_text_editor(ui.ctx(), view, tree, graph, target);
            }
            stokesforge_render_egui::GraphEvent::EditLegendEntry { legend, curve } => {
                open_legend_entry_editor(ui.ctx(), view, tree, graph, legend, curve)
            }
            stokesforge_render_egui::GraphEvent::OpenAxisProperties { panel, side } => {
                if let Some(target) = axis_target(view, panel, side) {
                    actions.push(Action::OpenObjectProperties { graph, target });
                }
            }
            stokesforge_render_egui::GraphEvent::OpenColorBarProperties { panel } => {
                actions.push(Action::OpenObjectProperties {
                    graph,
                    target: stokesforge_app_state::object_manager::VisibilityTarget::Text(
                        stokesforge_plot::TextTarget::ColorBar { panel },
                    ),
                });
            }
            stokesforge_render_egui::GraphEvent::OpenSeriesProperties(series) => {
                actions.push(Action::OpenObjectProperties {
                    graph,
                    target: stokesforge_app_state::object_manager::VisibilityTarget::Series(series),
                });
            }
            stokesforge_render_egui::GraphEvent::OpenShapeProperties(shape) => {
                if let Some(spec) = stokesforge_core::compose::current_plot_spec(tree, graph) {
                    open_shape_properties(ui.ctx(), view, &spec, shape);
                }
            }
            stokesforge_render_egui::GraphEvent::TextResized { target, width } => {
                if let Some(mut font) = stokesforge_core::compose::current_plot_spec(tree, graph)
                    .and_then(|spec| target.font(&spec))
                {
                    font.width = Some(width);
                    actions.push(Action::SetTextFont {
                        graph,
                        target,
                        font,
                    });
                }
            }
            stokesforge_render_egui::GraphEvent::GridFramesEdited {
                widths,
                heights,
                figure,
                slack,
            } => {
                actions.push(Action::SetGridFrames {
                    graph,
                    widths,
                    heights,
                    figure,
                    slack,
                });
            }
            stokesforge_render_egui::GraphEvent::GridCellMoved { panel, target } => {
                actions.push(Action::MoveGridCell {
                    graph,
                    panel,
                    target,
                });
            }
            stokesforge_render_egui::GraphEvent::LayoutEdited { frames, page } => {
                actions.push(Action::SetFreeLayout {
                    graph,
                    frames,
                    page,
                });
            }
            stokesforge_render_egui::GraphEvent::ColorBarResized {
                panel,
                length,
                thickness,
                anchor,
            } => {
                actions.push(Action::SetColorBarSize {
                    graph,
                    panel,
                    length,
                    thickness,
                    anchor,
                });
            }
            stokesforge_render_egui::GraphEvent::LegendMoved { panel, offset } => {
                actions.push(Action::SetLegendOffset {
                    graph,
                    panel,
                    offset,
                });
            }
            stokesforge_render_egui::GraphEvent::TextMoved { target, anchor } => {
                actions.push(Action::SetTextAnchor {
                    graph,
                    target,
                    anchor: Some(anchor),
                });
            }
        }
    }
    // The editor of a title or a legend name, if one is open.
    if let Some(editor) = text_editor(ui.ctx(), view) {
        text_editor_ui(ui.ctx(), view, graph, editor, actions);
        return;
    }
    match annotation_editor(ui.ctx(), view) {
        Some(editor) => {
            let scale = stokesforge_core::compose::current_plot_spec(tree, graph)
                .map_or(1.0, |spec| spec.graph_text().scale);
            annotation_editor_ui(ui.ctx(), view, graph, scale, editor, actions)
        }
        None => {
            // After the editors: the Esc that closes one does nothing else.
            escape_deselects(ui.ctx(), view, tree, graph, front);
            // Delete removes the selected text or object, or hides the
            // selected title or legend, when no field has
            // focus (otherwise the key belongs to the input), and only in the
            // window in front of its viewport (#727).
            let typing = !front
                || keyboard_focus_outside_grid(ui.ctx())
                || super::project_manager::owns_keyboard(ui.ctx());
            let set = selected_manager_set(view);
            if set.len() > 1
                && (view.selected_annotation().is_some() || view.selected_shape().is_some())
            {
                // Several texts and shapes: one action, one history entry (#705).
                if !typing
                    && ui.ctx().input_mut(|input| {
                        input.consume_shortcut(&stokesforge_widgets::keys::KEY_DELETE)
                    })
                {
                    actions.push(Action::RemovePlotObjects {
                        graph,
                        targets: set,
                    });
                    view.clear_annotation_selection();
                    view.select_shape(None);
                }
            } else if let Some(target) = view.selected_annotation() {
                if !typing
                    && ui.ctx().input_mut(|input| {
                        input.consume_shortcut(&stokesforge_widgets::keys::KEY_DELETE)
                    })
                {
                    actions.push(Action::RemoveAnnotation { graph, target });
                    view.clear_annotation_selection();
                }
            } else if let Some(text) = view.selected_text() {
                // A title, a legend or a colour bar is hidden, never emptied
                // (#746).
                if !typing
                    && ui.ctx().input_mut(|input| {
                        input.consume_shortcut(&stokesforge_widgets::keys::KEY_DELETE)
                    })
                {
                    if let Some(spec) = stokesforge_core::compose::current_plot_spec(tree, graph) {
                        let target = VisibilityTarget::Text(text);
                        actions.extend(delete_action(graph, target, &set, &spec));
                    }
                }
            } else if let Some(target) = view.selected_shape() {
                // Graphic objects (issue #76): same gesture.
                if !typing
                    && ui.ctx().input_mut(|input| {
                        input.consume_shortcut(&stokesforge_widgets::keys::KEY_DELETE)
                    })
                {
                    actions.push(Action::RemoveShape { graph, target });
                    view.select_shape(None);
                }
            }
        }
    }
}

/// Esc clears the selection of the figure (#791), one thing per press: the key
/// is left to a dialog, a popup, a field, the pick mode and the Page Layout
/// Mode, and it is consumed only if something is selected. A window behind
/// takes no key (#727), and a press in progress on the pointer keeps the
/// selection it is dragging.
fn escape_deselects(
    ctx: &egui::Context,
    view: &mut GraphView,
    tree: &Tree,
    graph: NodeId,
    front: bool,
) {
    if !front
        || view.layout_mode()
        || super::pick_mode::active(ctx)
        || super::dialogs::modal_shown(ctx)
        || super::page_layout::popup_was_open(ctx)
        // egui drops the focus on Esc at the start of the pass (#406): the
        // mark of the last frame says a field was being typed in.
        || super::page_layout::field_had_focus(ctx)
        || keyboard_focus_outside_grid(ctx)
        || super::project_manager::owns_keyboard(ctx)
        || ctx.input(|input| input.pointer.any_down())
    {
        return;
    }
    let Some(spec) = stokesforge_core::compose::current_plot_spec(tree, graph) else {
        return;
    };
    if view.has_selection(&spec)
        && ctx.input_mut(|input| input.consume_shortcut(&stokesforge_widgets::keys::KEY_ESCAPE))
    {
        view.clear_selection();
    }
}

/// Opens the **Export Graph** window (#576), whose answer asks where to export
/// the graph (issue #34). The exported spec is the one the view
/// shows, zoom included ([`GraphView::framed_spec`]); without a view (graph not
/// yet painted), the saved framing. The format is read from the chosen
/// extension.
pub(super) fn request_graph_export(
    view: Option<&GraphView>,
    tree: &Tree,
    graph: NodeId,
    actions: &mut Vec<Action>,
) {
    let Some(spec) = stokesforge_core::compose::current_plot_spec(tree, graph) else {
        return;
    };
    let spec = match view {
        Some(view) => view.framed_spec(&spec),
        None => spec,
    };
    actions.push(Action::AskExportGraph {
        graph,
        spec: Box::new(spec),
    });
}

/// The rendered rank may differ from the rank in the spec (omitted panels):
/// address the axis by the layer's position, like the Object Manager (#113).
fn axis_target(view: &GraphView, panel: usize, side: AxisSide) -> Option<VisibilityTarget> {
    let drawn = view.last_drawn()?.panels.get(panel)?;
    Some(VisibilityTarget::Axis(AxisRef {
        panel: drawn.index,
        side: field_of(side),
    }))
}

/// The field of the layer that a hit-test side designates (#396): on an
/// overlaid layer the rendering reports the field it draws (its X axis as
/// `Bottom` at the top, its Y axis as `Left` on the right).
fn field_of(side: AxisSide) -> stokesforge_plot::AxisSide {
    match side {
        AxisSide::Bottom => stokesforge_plot::AxisSide::Bottom,
        AxisSide::Left => stokesforge_plot::AxisSide::Left,
        AxisSide::Right => stokesforge_plot::AxisSide::Right,
        AxisSide::Top => stokesforge_plot::AxisSide::Top,
    }
}

/// Label and tab of the component. The address of the axes is kept apart
/// by `axis_target`, to open the properties of the targeted layer.
/// `place` names an axis where it is drawn: it takes a layer of the spec (not
/// its rank among the drawn layers) and the field of that layer.
fn plot_target(
    component: Option<PlotComponent>,
    place: &dyn Fn(usize, stokesforge_plot::AxisSide) -> PlotAxis,
    drawn_index: &dyn Fn(usize) -> usize,
) -> PlotTarget {
    match component {
        None => PlotTarget::Background,
        Some(PlotComponent::Title) => PlotTarget::Title,
        Some(PlotComponent::PlotArea { .. }) => PlotTarget::PlotArea,
        Some(PlotComponent::Axis { panel, side } | PlotComponent::TickLabels { panel, side }) => {
            PlotTarget::Axis(place(drawn_index(panel), field_of(side)))
        }
        // The context menu reads the free text through `GraphView::annotation_at`,
        // which gives its address in the spec; this fallback is not used.
        Some(PlotComponent::Annotation { .. }) => PlotTarget::PlotArea,
        // Same for a graphic object (`GraphView::shape_at`).
        Some(PlotComponent::Shape { .. }) => PlotTarget::PlotArea,
        // Titles and legend (issue #53): their properties are those of the
        // component, as before they could be designated in their own right.
        Some(PlotComponent::Text(target)) => match target {
            TextTarget::Title => PlotTarget::Title,
            TextTarget::PanelTitle { .. } => PlotTarget::LayerTitle,
            TextTarget::AxisTitle { panel, side } => PlotTarget::AxisTitle(place(panel, side)),
            TextTarget::TickLabels { panel, side } => PlotTarget::Axis(place(panel, side)),
            TextTarget::Legend { .. } => PlotTarget::Legend,
            TextTarget::ColorBar { .. } => PlotTarget::ColorBar,
        },
        Some(PlotComponent::LegendEntry { .. }) => PlotTarget::Legend,
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use stokesforge_ui_testkit::xy_columns;

    use stokesforge_app_state::state::ShapeOrder;
    use stokesforge_core::Project;
    use stokesforge_plot::{PanelSpec, PlotSpec, SeriesSpec, ShapeKind, ShapeRef, ShapeSpec};
    use stokesforge_session::Session;

    use super::super::project_manager::tests::{click_at, find_text_center};
    use super::super::tab::Tab;
    use super::super::window_chrome::{show_floating_window, window_header, HeaderPlacement};
    use super::super::window_placement::GRAPH_WINDOW_SIZE;

    /// A workbook of two columns and a graph titled "Figure" that plots
    /// them — the common project of the `app` tests that need a
    /// plotted graph (`format.rs`, `window_detach.rs`, `app.rs`).
    pub(in crate::app) fn plotted_graph() -> (Session, NodeId) {
        let mut project = Project::new("Graph").unwrap();
        let root = project.root();
        let (x, y) = xy_columns(&mut project);
        let mut panel = PanelSpec::at(0, 0);
        panel.series.push(SeriesSpec::new_xy(x, y));
        let graph = project
            .add_graph(root, None, PlotSpec::empty("Figure").with_panels(panel))
            .unwrap();
        (Session::spawn(project, None).unwrap(), graph)
    }

    /// [`plotted_graph`] with its axis ranges already written, as a graph
    /// created by this version is (#529): reopening it changes nothing.
    pub(in crate::app) fn plotted_graph_written() -> (Session, NodeId) {
        let mut project = Project::new("Graph").unwrap();
        let root = project.root();
        let (x, y) = xy_columns(&mut project);
        let mut panel = PanelSpec::at(0, 0);
        panel.series.push(SeriesSpec::new_xy(x, y));
        let graph = project
            .add_graph(root, None, PlotSpec::empty("Figure").with_panels(panel))
            .unwrap();
        stokesforge_app_state::frame_sizes::freeze_loaded_graphs(
            &mut project,
            stokesforge_render::AutoMargins::default(),
        );
        (Session::spawn(project, None).unwrap(), graph)
    }
    /// #12: a background with no color or semi-transparent is displayed over
    /// white; an opaque background needs no underlay.
    #[test]
    fn the_display_backdrop_only_underlays_transparent_backgrounds() {
        assert_eq!(
            display_backdrop(stokesforge_plot::TRANSPARENT),
            Some(egui::Color32::WHITE)
        );
        assert_eq!(display_backdrop("#12345680"), Some(egui::Color32::WHITE));
        assert_eq!(display_backdrop("#123456"), None);
    }

    #[test]
    fn the_rendering_keeps_its_ratio_and_scales_into_the_available_area() {
        // F11: the graph keeps the ratio of `DEFAULT_FIGURE_SIZE` but is
        // scaled "contain" — maximized in the available area, taking
        // the limiting dimension (width or height) — rather than
        // painted at a fixed size and cropped. Point 3 of the report of 2026-09-24:
        // it is a **zoom** of the reference rendering, never a new layout
        // at the displayed size — the cached shapes must be
        // identical whatever the window size.
        let (session, graph) = plotted_graph();
        let snapshot = session.handle().snapshot().unwrap();
        let context = egui::Context::default();
        context.set_fonts(stokesforge_render_egui::font_definitions());
        let mut view = GraphView::new();
        let (fig_w, fig_h) = DEFAULT_FIGURE_SIZE;
        let mut reference_shapes: Option<Vec<egui::Shape>> = None;

        for size in [
            GRAPH_WINDOW_SIZE,
            egui::vec2(320.0, 260.0),
            egui::vec2(200.0, 100.0),
        ] {
            let contents = egui::Rect::from_min_size(egui::pos2(300.0, 300.0), size);
            // #666: outside Page Layout Mode nothing is reserved under the figure.
            let visible = contents;
            let scale = (visible.width() / fig_w as f32).min(visible.height() / fig_h as f32);
            let expected_size = egui::vec2(fig_w as f32 * scale, fig_h as f32 * scale);
            for frame in 0..3 {
                // The wheel is below the contents, outside the figure: it
                // must not zoom it.
                let pos = egui::pos2(visible.center().x, visible.bottom() + 10.0);
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1400.0, 1200.0),
                    )),
                    events: vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::MouseWheel {
                            unit: egui::MouseWheelUnit::Point,
                            delta: egui::vec2(0.0, 4.0),
                            modifiers: egui::Modifiers::NONE,
                            phase: egui::TouchPhase::Move,
                        },
                    ],
                    ..Default::default()
                };
                let misses = view.cache().misses();
                let mut output = context.run_ui(input, |ui| {
                    let mut content_ui = ui.new_child(egui::UiBuilder::new().max_rect(contents));
                    content_ui.set_clip_rect(contents);
                    graph_view_contents(
                        &mut content_ui,
                        &mut view,
                        &snapshot,
                        graph,
                        &mut Vec::new(),
                    );
                });
                output.textures_delta.clear();
                assert_eq!(
                    published_figure_area(&context, graph),
                    Some(size),
                    "the figure area is the whole contents (#666)"
                );
                let rect = view.cache().key().unwrap().rect;
                assert!(
                    (rect.size() - egui::vec2(fig_w as f32, fig_h as f32)).length() < 0.1,
                    "the layout must stay at the reference size, got {:?} for an \
                     area of {size:?}",
                    rect.size()
                );
                let display = view.display_rect().unwrap();
                assert!(
                    (display.size() - expected_size).length() < 0.1,
                    "expected displayed size for an area of {size:?}: {expected_size:?}, \
                     got {:?}",
                    display.size()
                );
                assert!(
                    visible.contains_rect(display),
                    "the scaled figure must fit in the visible area"
                );
                assert_eq!(
                    view.view().generation(),
                    0,
                    "interaction outside the figure"
                );
                if frame > 0 {
                    assert_eq!(view.cache().misses(), misses, "recomputed without change");
                }
                // Check the shapes actually sent to egui, not
                // only the rectangle computed before rendering.
                assert!(!view.cache().shapes().is_empty());
                if let Some(reference) = &reference_shapes {
                    assert_eq!(
                        view.cache().shapes(),
                        reference.as_slice(),
                        "the displayed size must not re-lay out the figure (area of {size:?})"
                    );
                } else {
                    reference_shapes = Some(view.cache().shapes().to_vec());
                }
                let transform = egui::emath::TSTransform::new(
                    display.min.to_vec2(),
                    display.width() / fig_w as f32,
                );
                for shape in view.cache().shapes() {
                    let mut displayed = shape.clone();
                    // The text is laid out again at the displayed size (#18):
                    // same transformation as `GraphView::paint_scaled`. A
                    // Typst text (titles, legend: #32) changes texture
                    // there, rasterized at the displayed size (#31): a
                    // mesh is thus compared on its geometry alone, to within a
                    // pixel: it is snapped to the grid of physical
                    // pixels on screen (#86).
                    stokesforge_render_egui::scaled::transform_shape(
                        &context,
                        &mut displayed,
                        transform,
                        &mut |_| None,
                    );
                    let same = |painted: &egui::Shape| match (painted, &displayed) {
                        (egui::Shape::Mesh(a), egui::Shape::Mesh(b)) => {
                            a.indices == b.indices
                                && a.vertices.len() == b.vertices.len()
                                && a.vertices.iter().zip(&b.vertices).all(|(p, q)| {
                                    (p.pos - q.pos).abs().max_elem() <= 1.0 && p.uv == q.uv
                                })
                        }
                        (a, b) => a == b,
                    };
                    assert!(
                        output.shapes.iter().any(|painted| same(&painted.shape)
                            && visible.contains_rect(painted.clip_rect)),
                        "graph shape outside the visible area"
                    );
                }
            }
        }
    }

    #[test]
    fn ctrl_pan_reaches_the_figure_under_the_drop_zone() {
        let (session, graph) = plotted_graph();
        let state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        let context = egui::Context::default();
        context.set_fonts(stokesforge_render_egui::font_definitions());
        let mut graph_views = HashMap::new();
        let mut actions = Vec::new();
        let contents =
            egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(560.0, 540.0));

        let mut paint = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1400.0, 1200.0),
                )),
                events,
                ..Default::default()
            };
            let mut output = context.run_ui(input, |ui| {
                let mut content_ui = ui.new_child(egui::UiBuilder::new().max_rect(contents));
                content_ui.set_clip_rect(contents);
                graph_drop_target(
                    &mut content_ui,
                    &state,
                    &mut actions,
                    &mut graph_views,
                    graph,
                    true,
                );
            });
            output.textures_delta.clear();
        };

        let start = egui::pos2(380.0, 322.0);
        paint(vec![egui::Event::PointerMoved(start)]);
        let end = start + egui::vec2(30.0, -20.0);
        // Ctrl + drag: the graph pan (#318); a simple drag no longer
        // moves the view.
        let ctrl = egui::Modifiers {
            ctrl: true,
            command: true,
            ..egui::Modifiers::NONE
        };
        paint(vec![
            egui::Event::ModifiersChanged(ctrl),
            egui::Event::PointerButton {
                pos: start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: ctrl,
            },
        ]);
        paint(vec![egui::Event::PointerMoved(end)]);
        paint(vec![egui::Event::PointerMoved(
            end + egui::vec2(20.0, -10.0),
        )]);

        assert!(
            graph_views.get(&graph).unwrap().view().generation() > 0,
            "the drop target must not intercept the figure's pan"
        );
    }

    #[test]
    fn ctrl_pan_reaches_the_figure_in_the_floating_window() {
        let (session, graph) = plotted_graph();
        let state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        let context = egui::Context::default();
        context.set_fonts(stokesforge_render_egui::font_definitions());
        let mut graph_views = HashMap::new();
        let mut actions = Vec::new();
        let tab = Tab::Graph(graph);
        let id = egui::Id::new(("content_window", tab));
        let panel_center = std::cell::Cell::new(None);

        let mut paint = |events: Vec<egui::Event>| {
            let is_initial_frame = events.is_empty();
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1400.0, 1200.0),
                )),
                events,
                ..Default::default()
            };
            let mut output = context.run_ui(input, |ui| {
                show_floating_window(
                    ui.ctx(),
                    id,
                    egui::Rect::from_min_size(egui::pos2(100.0, 100.0), GRAPH_WINDOW_SIZE),
                    ui.ctx().content_rect(),
                    true,
                    |ui| {
                        let _ = window_header(
                            ui,
                            id,
                            "Figure",
                            Some(tab),
                            false,
                            HeaderPlacement::Floating,
                        );
                        graph_drop_target(ui, &state, &mut actions, &mut graph_views, graph, true);
                    },
                    |_, _| {},
                );
            });
            output.textures_delta.clear();
            if is_initial_frame {
                let view = graph_views.get(&graph).unwrap();
                let panel = &view.last_drawn().unwrap().panels[0];
                let figure = view.display_rect().unwrap();
                let scale = figure.width() / DEFAULT_FIGURE_SIZE.0 as f32;
                panel_center.set(Some(egui::pos2(
                    figure.min.x
                        + (panel.pixel_origin.0 as f32 + panel.pixel_size.0 as f32 / 2.0) * scale,
                    figure.min.y
                        + (panel.pixel_origin.1 as f32 + panel.pixel_size.1 as f32 / 2.0) * scale,
                )));
            }
        };

        paint(Vec::new());
        let start = panel_center.get().unwrap();
        paint(vec![egui::Event::PointerMoved(start)]);
        let end = start + egui::vec2(30.0, -20.0);
        // Ctrl + drag: the graph pan (#318); a simple drag no longer
        // moves the view.
        let ctrl = egui::Modifiers {
            ctrl: true,
            command: true,
            ..egui::Modifiers::NONE
        };
        paint(vec![
            egui::Event::ModifiersChanged(ctrl),
            egui::Event::PointerButton {
                pos: start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: ctrl,
            },
        ]);
        paint(vec![egui::Event::PointerMoved(end)]);
        paint(vec![egui::Event::PointerMoved(
            end + egui::vec2(20.0, -10.0),
        )]);

        assert!(
            graph_views.get(&graph).unwrap().view().generation() > 0,
            "the floating window must not intercept the figure's pan"
        );
    }

    /// #113: both gestures must address the targeted layer and side.
    /// The row in the grid differs here from the layer index.
    #[test]
    fn axis_gestures_open_the_right_layer() {
        // `line`: the pointer is on the axis line, 2 points inside the edge
        // of the plot area (#385), instead of on its numbers.
        for (context_menu, line) in [(false, false), (true, false), (false, true), (true, true)] {
            let (session, graph) = plotted_graph();
            let mut state = AppState::new(session.handle(), "test.stf".into()).unwrap();
            let mut spec =
                stokesforge_core::compose::current_plot_spec(state.tree(), graph).unwrap();
            spec.panels.push(PanelSpec::at(0, 1));
            state.dispatch(Action::SetPlotSpec { graph, spec });
            let context = egui::Context::default();
            context.set_fonts(stokesforge_render_egui::font_definitions());
            let mut view = GraphView::new();
            let mut actions = Vec::new();
            {
                let mut paint = |events| {
                    let input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(900.0, 900.0),
                        )),
                        events,
                        ..Default::default()
                    };
                    let mut output = context.run_ui(input, |ui| {
                        graph_view_contents(ui, &mut view, state.snapshot(), graph, &mut actions);
                    });
                    output.textures_delta.clear();
                };
                paint(Vec::new());
            }
            let drawn = &view.last_drawn().unwrap().panels[1];
            let figure = view.response().unwrap().rect;
            let scale = figure.width() / DEFAULT_FIGURE_SIZE.0 as f32;
            let dx = if line { 1.0 } else { -5.0 * scale };
            let pos = figure.min
                + egui::vec2(
                    drawn.pixel_origin.0 as f32 * scale + dx,
                    (drawn.pixel_origin.1 as f32 + drawn.pixel_size.1 as f32 / 2.0) * scale,
                );
            assert_eq!(
                view.component_at(pos),
                Some(PlotComponent::Axis {
                    panel: 1,
                    side: AxisSide::Left
                })
            );
            let button = if context_menu {
                egui::PointerButton::Secondary
            } else {
                egui::PointerButton::Primary
            };
            let mut events = vec![egui::Event::PointerMoved(pos)];
            let presses: &[bool] = if context_menu {
                &[true, false]
            } else {
                &[true, false, true, false]
            };
            for &pressed in presses {
                events.push(egui::Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let mut paint = |events| {
                let mut output = context.run_ui(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        graph_view_contents(ui, &mut view, state.snapshot(), graph, &mut actions);
                    },
                );
                output.textures_delta.clear();
                output
            };
            paint(events);
            if context_menu {
                let output = paint(Vec::new());
                let properties = find_text_center(&output.shapes, &tr!("action-properties"));
                // The menu must keep the original layer when the pointer leaves it.
                click_at(&context, properties, egui::Modifiers::NONE, |_, events| {
                    paint(events)
                });
            }
            assert_eq!(actions.len(), 1);
            state.dispatch(actions.pop().unwrap());
            assert_eq!(state.plot_settings().unwrap().axis, PlotAxis::Left);
            assert_eq!(state.plot_edit().unwrap().selected_panel, 1);
        }
    }

    /// Each component designated by the rendering opens the properties tab that
    /// sets it; a click in the void opens the background.
    #[test]
    fn plot_target_maps_each_component_to_its_properties() {
        use stokesforge_render_egui::TextTarget as T;
        // An ordinary layer: a side is named by its own field.
        let named = |component| {
            plot_target(component, &|_, side| PlotAxis::from_side(side), &|rank| {
                rank
            })
        };
        assert_eq!(named(None), PlotTarget::Background);
        assert_eq!(named(Some(PlotComponent::Title)), PlotTarget::Title);
        assert_eq!(
            named(Some(PlotComponent::PlotArea { panel: 0 })),
            PlotTarget::PlotArea
        );
        for (side, axis) in [
            (AxisSide::Bottom, PlotAxis::Bottom),
            (AxisSide::Left, PlotAxis::Left),
            (AxisSide::Right, PlotAxis::Right),
            (AxisSide::Top, PlotAxis::Top),
        ] {
            assert_eq!(
                named(Some(PlotComponent::Axis { panel: 0, side })),
                PlotTarget::Axis(axis)
            );
        }
        assert_eq!(
            named(Some(PlotComponent::Text(T::Title))),
            PlotTarget::Title
        );
        assert_eq!(
            named(Some(PlotComponent::Text(T::PanelTitle { panel: 0 }))),
            PlotTarget::LayerTitle
        );
        assert_eq!(
            PlotTarget::LayerTitle.settings_page().0,
            PlotSettingsTab::PlotArea
        );
        for (side, axis) in [
            (stokesforge_plot::AxisSide::Bottom, PlotAxis::Bottom),
            (stokesforge_plot::AxisSide::Left, PlotAxis::Left),
            (stokesforge_plot::AxisSide::Right, PlotAxis::Right),
        ] {
            assert_eq!(
                named(Some(PlotComponent::Text(T::AxisTitle { panel: 0, side }))),
                PlotTarget::AxisTitle(axis)
            );
        }
        assert_eq!(
            named(Some(PlotComponent::Text(T::Legend { panel: 0 }))),
            PlotTarget::Legend
        );
        assert_eq!(
            named(Some(PlotComponent::LegendEntry {
                panel: 0,
                curve: stokesforge_plot::SeriesRef::new(0, 0)
            })),
            PlotTarget::Legend
        );
        // The colour bar opens its own page.
        assert_eq!(
            named(Some(PlotComponent::Text(T::ColorBar { panel: 0 }))),
            PlotTarget::ColorBar
        );
        assert_eq!(
            PlotTarget::ColorBar.settings_page().0,
            PlotSettingsTab::ColorBar
        );
    }

    /// #396: on an overlaid layer the rendering reports the field it draws; the
    /// menu header and the page that opens name the axis where it is drawn.
    #[test]
    fn an_overlaid_layer_axis_is_named_where_it_is_drawn() {
        use stokesforge_plot::{OverlaySpec, Panels};
        let base = PanelSpec::at(0, 0);
        let overlay = PanelSpec::overlay_on(&base, OverlaySpec::new(true, true));
        let spec = PlotSpec::empty("Figure").with_panels(Panels::new(vec![base, overlay]));
        let named = |component| {
            plot_target(
                component,
                &|panel, side| PlotAxis::from_side(cell_sides::place_of(&spec, panel, side)),
                &|rank| rank,
            )
        };
        let axis = |panel, side| PlotComponent::Axis { panel, side };
        assert_eq!(
            named(Some(axis(1, AxisSide::Bottom))),
            PlotTarget::Axis(PlotAxis::Top)
        );
        assert_eq!(
            named(Some(axis(1, AxisSide::Left))),
            PlotTarget::Axis(PlotAxis::Right)
        );
        assert_eq!(
            named(Some(axis(0, AxisSide::Bottom))),
            PlotTarget::Axis(PlotAxis::Bottom)
        );
        assert_eq!(
            PlotTarget::Axis(PlotAxis::Top).label(),
            tr!("plot-target-axis", side = "top")
        );
        assert_eq!(
            named(Some(PlotComponent::Text(
                stokesforge_plot::TextTarget::AxisTitle {
                    panel: 1,
                    side: stokesforge_plot::AxisSide::Left
                }
            ))),
            PlotTarget::AxisTitle(PlotAxis::Right)
        );
    }

    /// A graph with a title, a curve with its legend and a rectangle.
    fn titled_graph() -> (Session, NodeId) {
        let mut project = Project::new("Graph").unwrap();
        let root = project.root();
        let (x, y) = xy_columns(&mut project);
        let mut panel = PanelSpec::at(0, 0);
        panel.series.push(SeriesSpec::new_xy(x, y));
        panel
            .shapes
            .push(ShapeSpec::new(ShapeKind::Rectangle, 0.6, 0.1, 0.8, 0.3));
        let mut spec = PlotSpec::empty("Figure").with_panels(panel);
        spec.title = "Headline".to_string();
        let graph = project.add_graph(root, None, spec).unwrap();
        (Session::spawn(project, None).unwrap(), graph)
    }

    /// Opens the figure's right-click menu on the first pixel `pick` accepts,
    /// and hands the painted menu to `then` with the ways to click and to hover
    /// in it.
    fn with_figure_menu(
        session: &Session,
        graph: NodeId,
        pick: impl Fn(&GraphView, &PlotSpec, egui::Pos2) -> bool,
        then: impl FnOnce(
            &egui::FullOutput,
            &dyn Fn(&egui::FullOutput, &str) -> egui::FullOutput,
            &dyn Fn(&egui::FullOutput, &str) -> egui::FullOutput,
        ),
    ) -> Vec<Action> {
        with_selected_figure_menu(session, graph, &[], pick, then)
    }

    /// [`with_figure_menu`] with `selected` curves selected before the right
    /// click, the first one leading.
    fn with_selected_figure_menu(
        session: &Session,
        graph: NodeId,
        selected: &[stokesforge_plot::SeriesRef],
        pick: impl Fn(&GraphView, &PlotSpec, egui::Pos2) -> bool,
        then: impl FnOnce(
            &egui::FullOutput,
            &dyn Fn(&egui::FullOutput, &str) -> egui::FullOutput,
            &dyn Fn(&egui::FullOutput, &str) -> egui::FullOutput,
        ),
    ) -> Vec<Action> {
        use stokesforge_ui_testkit::{context as new_context, frame_of};
        let state = AppState::new(session.handle(), "test.stf".into()).unwrap();
        let spec = stokesforge_core::compose::current_plot_spec(state.tree(), graph).unwrap();
        let context = new_context();
        context.all_styles_mut(|style| {
            style.animation_time = 0.0;
            style.interaction.tooltip_delay = 0.0;
        });
        let view = std::cell::RefCell::new(GraphView::new());
        let actions = std::cell::RefCell::new(Vec::new());
        let paint = |events| {
            frame_of(&context, egui::vec2(1200.0, 900.0), events, |ui| {
                graph_view_contents(
                    ui,
                    &mut view.borrow_mut(),
                    state.snapshot(),
                    graph,
                    &mut actions.borrow_mut(),
                );
            })
        };
        paint(Vec::new());
        if let Some((lead, others)) = selected.split_first() {
            view.borrow_mut()
                .select_series_set(*lead, others, None, &spec);
        }
        paint(Vec::new());
        let pos = {
            let view = view.borrow();
            let display = view.display_rect().unwrap();
            (0..240 * 320)
                .map(|i| {
                    display.min
                        + egui::vec2(
                            display.width() * (i % 320) as f32 / 320.0,
                            display.height() * (i / 320) as f32 / 240.0,
                        )
                })
                .find(|pos| pick(&view, &spec, *pos))
                .expect("a pixel of the targeted case")
        };
        paint(vec![egui::Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            paint(vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }]);
        }
        let output = paint(Vec::new());
        let click = |output: &egui::FullOutput, label: &str| {
            let at = find_text_center(&output.shapes, label);
            click_at(&context, at, egui::Modifiers::NONE, |_, events| {
                paint(events)
            });
            paint(Vec::new())
        };
        let hover = |output: &egui::FullOutput, label: &str| {
            let at = find_text_center(&output.shapes, label);
            // Half a second of frames: the bubble wants a pointer at rest.
            for _ in 0..30 {
                paint(vec![egui::Event::PointerMoved(at)]);
            }
            paint(Vec::new())
        };
        then(&output, &click, &hover);
        let actions = actions.borrow().clone();
        actions
    }

    /// #764: the menu open on a curve moves to an axis at once, and a click
    /// just above Properties… (the strip of its rule) does nothing. Witness: a
    /// raw `response.context_menu` in `graph_context_menu`.
    #[test]
    fn the_figure_menu_moves_at_once_and_ignores_the_rule_above_properties() {
        use stokesforge_ui_testkit::{context as new_context, frame_of};
        let (session, graph) = plotted_graph();
        let state = AppState::new(session.handle(), "test.stf".into()).unwrap();
        let spec = stokesforge_core::compose::current_plot_spec(state.tree(), graph).unwrap();
        let context = new_context();
        context.all_styles_mut(|style| style.animation_time = 0.0);
        let view = std::cell::RefCell::new(GraphView::new());
        let actions = std::cell::RefCell::new(Vec::new());
        let paint = |events| {
            frame_of(&context, egui::vec2(1200.0, 900.0), events, |ui| {
                graph_view_contents(
                    ui,
                    &mut view.borrow_mut(),
                    state.snapshot(),
                    graph,
                    &mut actions.borrow_mut(),
                );
            })
        };
        paint(Vec::new());
        paint(Vec::new());
        let find = |pick: &dyn Fn(&GraphView, egui::Pos2) -> bool| {
            let view = view.borrow();
            let display = view.display_rect().unwrap();
            (0..240 * 320)
                .map(|i| {
                    display.min
                        + egui::vec2(
                            display.width() * (i % 320) as f32 / 320.0,
                            display.height() * (i / 320) as f32 / 240.0,
                        )
                })
                .find(|pos| pick(&view, *pos))
                .expect("a pixel of the targeted case")
        };
        // The rightmost part of the curve, so that the menu leaves the left axis clear.
        let curve = find(&|view, pos| {
            pos.x > view.display_rect().unwrap().center().x
                && view.series_at(pos, &spec) == Some(stokesforge_plot::SeriesRef::new(0, 0))
        });
        let axis = find(&|view, pos| {
            matches!(
                view.component_at(pos),
                Some(PlotComponent::Axis {
                    side: stokesforge_render::AxisSide::Left,
                    ..
                })
            )
        });
        let right_click = |pos| {
            paint(vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                paint(vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Secondary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }]);
            }
            paint(Vec::new());
            paint(Vec::new())
        };
        let left_click = |pos| {
            click_at(&context, pos, egui::Modifiers::NONE, |_, events| {
                paint(events)
            });
            paint(Vec::new())
        };
        let output = right_click(curve);
        assert!(painted_text(&output, &tr!("action-show-graph-data")));
        let output = right_click(axis);
        assert!(
            !painted_text(&output, &tr!("action-show-graph-data"))
                && painted_text(&output, &tr!("action-properties")),
            "the axis's menu, after one right-click"
        );
        let properties = find_text_center(&output.shapes, &tr!("action-properties"));
        let output = left_click(properties - egui::vec2(0.0, 12.5));
        assert!(
            painted_text(&output, &tr!("action-properties")),
            "still open"
        );
        assert_eq!(*actions.borrow(), Vec::new(), "no action");
        let output = left_click(properties);
        assert_eq!(actions.borrow().len(), 1, "one action");
        assert!(!painted_text(&output, &tr!("action-properties")), "closed");
        session.shutdown().unwrap();
    }

    fn painted_text(output: &egui::FullOutput, label: &str) -> bool {
        output.shapes.iter().any(|painted| match &painted.shape {
            egui::Shape::Text(shape) => shape.galley.job.text == label,
            _ => false,
        })
    }

    fn on_legend_entry(view: &GraphView, _: &PlotSpec, pos: egui::Pos2) -> bool {
        matches!(
            view.component_at(pos),
            Some(PlotComponent::LegendEntry { .. })
        )
    }

    /// #746: the menu of a legend entry, in order. Witness: the Hide section
    /// moved after Properties….
    #[test]
    fn a_legend_entry_offers_the_legend_entries_after_edit_text() {
        let (session, graph) = titled_graph();
        with_figure_menu(&session, graph, on_legend_entry, |output, _, _| {
            let heights: Vec<f32> = [
                tr!("action-edit-text"),
                tr!("action-reset-text-position"),
                tr!("action-hide-legend"),
                tr!("action-properties"),
            ]
            .iter()
            .map(|label| find_text_center(&output.shapes, label).y)
            .collect();
            assert!(heights.windows(2).all(|w| w[0] < w[1]), "{heights:?}");
        });
        session.shutdown().unwrap();
    }

    /// #746: Hide from a legend entry hides the legend, not its curve, in one
    /// undo step. Witness: the series of the entry targeted instead.
    #[test]
    fn hide_on_a_legend_entry_hides_the_legend_and_keeps_the_curve() {
        let (session, graph) = titled_graph();
        let actions = with_figure_menu(&session, graph, on_legend_entry, |output, click, _| {
            click(output, &tr!("action-hide-legend"));
        });
        let mut state = AppState::new(session.handle(), "test.stf".into()).unwrap();
        let spec = |state: &AppState| {
            stokesforge_core::compose::current_plot_spec(state.tree(), graph).unwrap()
        };
        let legend = stokesforge_plot::TextTarget::Legend { panel: 0 };
        for action in actions {
            state.dispatch(action);
        }
        assert_eq!(legend.visible(&spec(&state)), Some(false));
        let curve = VisibilityTarget::Series(stokesforge_plot::SeriesRef::new(0, 0));
        assert!(curve.visibility(&spec(&state)).checked);
        state.dispatch(Action::Undo);
        assert_eq!(legend.visible(&spec(&state)), Some(true));
        session.shutdown().unwrap();
    }

    /// #757: the Show in Legend tick of a legend line takes its own curve out
    /// of the legend, the legend staying, in one undo step. The first curve is
    /// already out, so the line clicked has row 0 and rank 1. Witnesses: the
    /// row number used as the rank; the legend targeted instead.
    #[test]
    fn show_in_legend_on_a_legend_entry_acts_on_its_own_curve() {
        let mut project = Project::new("Graph").unwrap();
        let root = project.root();
        let (x, y) = xy_columns(&mut project);
        let mut panel = PanelSpec::at(0, 0);
        panel.series.push(SeriesSpec::new_xy(x, y));
        panel.series.push(SeriesSpec::new_xy(x, y));
        panel.series[0].show_in_legend = false;
        let spec = PlotSpec::empty("Figure").with_panels(panel);
        let graph = project.add_graph(root, None, spec).unwrap();
        let session = Session::spawn(project, None).unwrap();
        let actions = with_figure_menu(&session, graph, on_legend_entry, |output, click, _| {
            click(output, &tr!("action-show-in-legend"));
        });
        assert_eq!(
            actions,
            vec![Action::SetSeriesLegendShown {
                graph,
                series: vec![stokesforge_plot::SeriesRef::new(0, 1)],
                shown: false,
            }]
        );
        session.shutdown().unwrap();
    }

    /// #757: on the line of a selected curve the tick acts on every selected
    /// curve; outside the selection, on the line's curve alone. Witnesses: the
    /// line's curve alone in the first case; the selection always in the second.
    #[test]
    fn show_in_legend_on_a_selected_legend_line_acts_on_the_selection() {
        use stokesforge_plot::SeriesRef;
        let mut project = Project::new("Graph").unwrap();
        let root = project.root();
        let (x, y) = xy_columns(&mut project);
        let mut panel = PanelSpec::at(0, 0);
        for _ in 0..3 {
            panel.series.push(SeriesSpec::new_xy(x, y));
        }
        let spec = PlotSpec::empty("Figure").with_panels(panel);
        let graph = project.add_graph(root, None, spec).unwrap();
        let session = Session::spawn(project, None).unwrap();
        // The line aimed at is the first one.
        for (selected, expected) in [([0, 1], vec![0, 1]), ([1, 2], vec![0])] {
            let actions = with_selected_figure_menu(
                &session,
                graph,
                &selected.map(|i| SeriesRef::new(0, i)),
                |view, _, pos| {
                    matches!(
                        view.component_at(pos),
                        Some(PlotComponent::LegendEntry { curve, .. }) if curve.index == 0
                    )
                },
                |output, click, _| {
                    click(output, &tr!("action-show-in-legend"));
                },
            );
            assert_eq!(
                actions,
                vec![Action::SetSeriesLegendShown {
                    graph,
                    series: expected.into_iter().map(|i| SeriesRef::new(0, i)).collect(),
                    shown: false,
                }]
            );
        }
        session.shutdown().unwrap();
    }

    /// #757: a curve of a group on the colour bar with no value there keeps its
    /// line, so the tick of that line has the ordinary tooltip. Witness:
    /// `on_legend_line` ignored.
    #[test]
    fn the_tick_of_a_legend_line_never_says_the_colour_bar_replaces_it() {
        use stokesforge_plot::{ColorBarSegment, ColorBarSpec};
        let mut project = Project::new("Graph").unwrap();
        let root = project.root();
        let (x, y) = xy_columns(&mut project);
        let mut panel = PanelSpec::at(0, 0);
        let mut series = SeriesSpec::new_xy(x, y);
        series.group = Some(1);
        panel.series.push(series);
        panel.color_bar = Some(ColorBarSpec {
            segments: vec![ColorBarSegment::new(1)],
            ..ColorBarSpec::default()
        });
        let spec = PlotSpec::empty("Figure").with_panels(panel);
        let graph = project.add_graph(root, None, spec).unwrap();
        let session = Session::spawn(project, None).unwrap();
        with_figure_menu(&session, graph, on_legend_entry, |output, _, hover| {
            let hovered = hover(output, &tr!("action-show-in-legend"));
            let ordinary = tr!("action-show-in-legend", "hint");
            assert!(painted_text(&hovered, &ordinary), "{ordinary}");
        });
        session.shutdown().unwrap();
    }

    /// #757: while the menu of a legend line is open, the lines its tick acts on
    /// are outlined; nothing else is, and nothing is selected. Witnesses: the row
    /// number used as the rank; the mark painted from `ContextHit` alone; the
    /// clicked line only; the box kept from the click; `select_text(None)` in the
    /// menu; the curve selected by the right click; a mark on every menu.
    #[test]
    fn the_menu_of_a_legend_line_outlines_the_lines_it_acts_on() {
        use stokesforge_plot::{SeriesRef, TextTarget};
        use stokesforge_render_egui::ObjectRef;
        use stokesforge_ui_testkit::{context as new_context, frame_of};
        let mut project = Project::new("Graph").unwrap();
        let root = project.root();
        let (x, y) = xy_columns(&mut project);
        let mut panel = PanelSpec::at(0, 0);
        for _ in 0..3 {
            panel.series.push(SeriesSpec::new_xy(x, y));
        }
        // Rank 1 has no line: rank 2 is the second row.
        panel.series[1].show_in_legend = false;
        panel.series.push(SeriesSpec::new_xy(x, y));
        let spec = PlotSpec::empty("Figure").with_panels(panel);
        let graph = project.add_graph(root, None, spec).unwrap();
        let session = Session::spawn(project, None).unwrap();
        let mut state = AppState::new(session.handle(), "test.stf".into()).unwrap();
        let spec = stokesforge_core::compose::current_plot_spec(state.tree(), graph).unwrap();
        let context = new_context();
        context.all_styles_mut(|style| style.animation_time = 0.0);
        let view = std::cell::RefCell::new(GraphView::new());
        let actions = std::cell::RefCell::new(Vec::new());
        let paint = |state: &AppState, events| {
            frame_of(&context, egui::vec2(1200.0, 900.0), events, |ui| {
                graph_view_contents(
                    ui,
                    &mut view.borrow_mut(),
                    state.snapshot(),
                    graph,
                    &mut actions.borrow_mut(),
                );
            })
        };
        paint(&state, Vec::new());
        paint(&state, Vec::new());
        let pixel = |pick: &dyn Fn(&GraphView, egui::Pos2) -> bool| {
            let view = view.borrow();
            let display = view.display_rect().unwrap();
            (0..240 * 320)
                .map(|i| {
                    display.min
                        + egui::vec2(
                            display.width() * (i % 320) as f32 / 320.0,
                            display.height() * (i / 320) as f32 / 240.0,
                        )
                })
                .find(|pos| pick(&view, *pos))
                .expect("a pixel of the targeted case")
        };
        let line = |rank: usize| {
            pixel(&|view, pos| {
                matches!(
                    view.component_at(pos),
                    Some(PlotComponent::LegendEntry { curve, .. }) if curve.index == rank
                )
            })
        };
        // The curves whose line is outlined, and the number of outlines.
        let marked = |output: &egui::FullOutput| {
            let outlines: Vec<egui::Rect> = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Rect(rect)
                        if rect.fill == egui::Color32::TRANSPARENT
                            && rect.stroke.color == egui::Color32::from_rgb(90, 150, 255) =>
                    {
                        Some(rect.rect)
                    }
                    _ => None,
                })
                .collect();
            let ranks: Vec<usize> = (0..4)
                .filter(|rank| {
                    view.borrow()
                        .legend_entry_screen_box(0, SeriesRef::new(0, *rank))
                        .is_some_and(|(center, size)| {
                            let inside = egui::Rect::from_center_size(center, size).shrink(1.0);
                            outlines.contains(&inside)
                        })
                })
                .collect();
            (ranks, outlines.len())
        };
        let press = |state: &AppState, pos: egui::Pos2, button| {
            paint(state, vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                paint(
                    state,
                    vec![egui::Event::PointerButton {
                        pos,
                        button,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    }],
                );
            }
            paint(state, Vec::new())
        };
        let escape = |state: &AppState| {
            paint(
                state,
                vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
            paint(state, Vec::new())
        };
        let secondary = egui::PointerButton::Secondary;

        // One line, its own; closing takes the mark away and selects nothing.
        let output = press(&state, line(2), secondary);
        assert_eq!(marked(&output), (vec![2], 1));
        assert_eq!(marked(&escape(&state)), (vec![], 0));
        assert_eq!(view.borrow().selected_object_set(), Vec::new());
        assert_eq!(*actions.borrow(), Vec::new());

        // A curve of a selection: every selected curve.
        view.borrow_mut().select_series_set(
            SeriesRef::new(0, 0),
            &[SeriesRef::new(0, 2)],
            None,
            &spec,
        );
        let output = press(&state, line(2), secondary);
        assert_eq!(marked(&output), (vec![0, 2], 2));

        // Unticked: the marked lines leave the legend with their outlines, the
        // menu staying open.
        let at = find_text_center(&output.shapes, &tr!("action-show-in-legend"));
        press(&state, at, egui::PointerButton::Primary);
        let taken: Vec<Action> = actions.borrow_mut().drain(..).collect();
        assert_eq!(
            taken,
            vec![Action::SetSeriesLegendShown {
                graph,
                series: vec![SeriesRef::new(0, 0), SeriesRef::new(0, 2)],
                shown: false,
            }]
        );
        for action in taken {
            state.dispatch(action);
        }
        paint(&state, Vec::new());
        let output = paint(&state, Vec::new());
        assert_eq!(marked(&output), (vec![], 0));
        find_text_center(&output.shapes, &tr!("action-show-in-legend"));
        escape(&state);

        // The selected legend keeps its outline under the line's.
        let legend = TextTarget::Legend { panel: 0 };
        view.borrow_mut().select_text(Some(legend), &spec);
        let output = press(&state, line(3), secondary);
        assert_eq!(marked(&output), (vec![3], 1));
        assert_eq!(
            view.borrow().selected_object_set(),
            vec![ObjectRef::Text(legend)]
        );
        escape(&state);

        // Neither the legend frame nor a curve marks a line.
        let frame = pixel(
            &|view, pos| matches!(view.component_at(pos), Some(PlotComponent::Text(t)) if t == legend),
        );
        let output = press(&state, frame, secondary);
        find_text_center(&output.shapes, &tr!("action-properties"));
        assert_eq!(marked(&output), (vec![], 0));
        escape(&state);
        let curve = pixel(&|view, pos| view.series_at(pos, &spec).is_some());
        let output = press(&state, curve, secondary);
        find_text_center(&output.shapes, &tr!("action-show-in-legend"));
        assert_eq!(marked(&output), (vec![], 0));
        session.shutdown().unwrap();
    }

    /// A graph of one left curve and `right` curves on a right axis layer, the
    /// legend of layer 0 moved.
    fn right_axis_graph(right: usize) -> (Session, NodeId) {
        use stokesforge_plot::{OverlaySpec, Panels};
        let mut project = Project::new("Graph").unwrap();
        let root = project.root();
        let (x, y) = xy_columns(&mut project);
        let mut base = PanelSpec::at(0, 0);
        base.series.push(SeriesSpec::new_xy(x, y));
        base.legend.offset = Some(stokesforge_plot::LegendOffset {
            corner: stokesforge_plot::LegendPosition::TopLeft,
            x: 40.0,
            y: 40.0,
        });
        let mut over = PanelSpec::overlay_on(&base, OverlaySpec::new(false, true));
        over.series = (0..right).map(|_| SeriesSpec::new_xy(x, y)).collect();
        let spec = PlotSpec::empty("Figure").with_panels(Panels::new(vec![base, over]));
        let graph = project.add_graph(root, None, spec).unwrap();
        (Session::spawn(project, None).unwrap(), graph)
    }

    fn on_right_line(view: &GraphView, _: &PlotSpec, pos: egui::Pos2) -> bool {
        matches!(
            view.component_at(pos),
            Some(PlotComponent::LegendEntry { curve, .. }) if curve.panel == 1
        )
    }

    /// #771: the menu of a right-axis line ticks its own curve, and hides and
    /// puts back the legend that shows it. Witnesses: the two layers swapped.
    #[test]
    fn the_menu_of_a_right_axis_line_ticks_its_curve_and_acts_on_the_shown_legend() {
        use stokesforge_plot::{SeriesRef, TextTarget};
        let (session, graph) = right_axis_graph(1);
        let legend = TextTarget::Legend { panel: 0 };
        for (label, expected) in [
            (
                tr!("action-show-in-legend"),
                Action::SetSeriesLegendShown {
                    graph,
                    series: vec![SeriesRef::new(1, 0)],
                    shown: false,
                },
            ),
            (
                tr!("action-hide-legend"),
                Action::SetPlotVisibility {
                    graph,
                    target: VisibilityTarget::Text(legend),
                    visible: false,
                },
            ),
            (
                tr!("action-reset-text-position"),
                Action::SetTextAnchor {
                    graph,
                    target: legend,
                    anchor: None,
                },
            ),
        ] {
            let actions = with_figure_menu(&session, graph, on_right_line, |output, click, _| {
                click(output, &label);
            });
            assert_eq!(actions, vec![expected], "{label}");
        }
        session.shutdown().unwrap();
    }

    /// The outlines the open menu paints: the positions in `boxes` that are
    /// outlined, and the total number of outlines.
    fn outlined(
        output: &egui::FullOutput,
        boxes: &[Option<(egui::Pos2, egui::Vec2)>],
    ) -> (Vec<usize>, usize) {
        let outlines: Vec<egui::Rect> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect)
                    if rect.fill == egui::Color32::TRANSPARENT
                        && rect.stroke.color == egui::Color32::from_rgb(90, 150, 255) =>
                {
                    Some(rect.rect)
                }
                _ => None,
            })
            .collect();
        let lines = boxes
            .iter()
            .enumerate()
            .filter(|(_, line)| {
                line.is_some_and(|(center, size)| {
                    outlines.contains(&egui::Rect::from_center_size(center, size).shrink(1.0))
                })
            })
            .map(|(line, _)| line)
            .collect();
        (lines, outlines.len())
    }

    /// #771: the menu of a right-axis line outlines that line, or the lines of
    /// the selected curves it belongs to. Witness: the two layers swapped.
    #[test]
    fn the_menu_of_a_right_axis_line_outlines_the_lines_it_acts_on() {
        use stokesforge_plot::SeriesRef;
        let (session, graph) = right_axis_graph(3);
        // The boxes of the lines, filled from the view the menu opens on: the
        // left curve, then the three right ones.
        let curves = [(0, 0), (1, 0), (1, 1), (1, 2)].map(|(p, i)| SeriesRef::new(p, i));
        for (selected, expected) in [(vec![], vec![1]), (vec![1, 2], vec![1, 2])] {
            let selected: Vec<SeriesRef> = selected.into_iter().map(|i| curves[i]).collect();
            let boxes = std::cell::RefCell::new(Vec::new());
            let actions = with_selected_figure_menu(
                &session,
                graph,
                &selected,
                |view, _, pos| {
                    *boxes.borrow_mut() = curves
                        .iter()
                        .map(|curve| view.legend_entry_screen_box(0, *curve))
                        .collect();
                    matches!(
                        view.component_at(pos),
                        Some(PlotComponent::LegendEntry { curve, .. }) if curve == curves[1]
                    )
                },
                |output, _, _| {
                    let count = expected.len();
                    assert_eq!(outlined(output, &boxes.borrow()), (expected, count));
                },
            );
            assert_eq!(actions, Vec::new());
        }
        session.shutdown().unwrap();
    }

    /// #775: the line of two same-looking curves of two plots, in a
    /// whole-figure legend, ticks and renames both. Witness: the line's first
    /// curve alone.
    #[test]
    fn a_merged_legend_line_acts_on_all_its_curves() {
        use stokesforge_plot::{Panels, SeriesRef};
        let mut project = Project::new("Graph").unwrap();
        let root = project.root();
        let (x, y) = xy_columns(&mut project);
        let mut first = PanelSpec::at(0, 0);
        first.series.push(SeriesSpec::new_xy(x, y));
        let mut second = PanelSpec::at(0, 1);
        second.series.push(SeriesSpec::new_xy(x, y));
        let mut spec = PlotSpec::empty("Figure").with_panels(Panels::new(vec![first, second]));
        spec.set_legend_whole_figure(0, true);
        let graph = project.add_graph(root, None, spec).unwrap();
        let session = Session::spawn(project, None).unwrap();
        let both = vec![SeriesRef::new(0, 0), SeriesRef::new(1, 0)];
        let actions = with_figure_menu(&session, graph, on_legend_entry, |output, click, _| {
            click(output, &tr!("action-show-in-legend"));
        });
        assert_eq!(
            actions,
            vec![Action::SetSeriesLegendShown {
                graph,
                series: both.clone(),
                shown: false,
            }]
        );
        let snapshot = session.handle().snapshot().unwrap();
        let ctx = egui::Context::default();
        ctx.set_fonts(stokesforge_render_egui::font_definitions());
        let mut view = GraphView::new();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 400.0));
            view.paint(ui, rect, &snapshot, graph).unwrap();
        });
        output.textures_delta.clear();
        assert_eq!(view.legend_line_curves(0, both[1]), both);
        super::super::graph_text_edit::open_legend_entry_editor(
            &ctx,
            &view,
            &snapshot.tree,
            graph,
            0,
            both[0],
        );
        super::super::graph_text_edit::type_in_text_editor(&ctx, &view, "Both");
        let mut actions = Vec::new();
        super::super::graph_text_edit::commit_open_text_editors(
            &ctx,
            &mut view,
            graph,
            &mut actions,
        );
        assert_eq!(
            actions,
            vec![Action::SetLegendEntryName {
                graph,
                series: both[0],
                also: vec![both[1]],
                name: "Both".to_owned(),
            }]
        );
        session.shutdown().unwrap();
    }

    /// #746: Reset Position from a legend entry is greyed, with its reason,
    /// while the legend has not moved; once moved it puts it back. Witness:
    /// the entry always enabled.
    #[test]
    fn reset_position_on_a_legend_entry_needs_a_moved_legend() {
        let (session, graph) = titled_graph();
        let actions = with_figure_menu(&session, graph, on_legend_entry, |output, click, hover| {
            let hovered = hover(output, &tr!("action-reset-text-position"));
            click(&hovered, &tr!("action-reset-text-position"));
            let reason = tr!("disabled-text-not-moved");
            assert!(painted_text(&hovered, &reason), "{reason}");
        });
        assert_eq!(actions, Vec::new(), "greyed while not moved");
        session.shutdown().unwrap();

        let mut project = Project::new("Graph").unwrap();
        let root = project.root();
        let (x, y) = xy_columns(&mut project);
        let mut panel = PanelSpec::at(0, 0);
        panel.series.push(SeriesSpec::new_xy(x, y));
        panel.legend.offset = Some(stokesforge_plot::LegendOffset {
            corner: stokesforge_plot::LegendPosition::TopLeft,
            x: 40.0,
            y: 40.0,
        });
        let spec = PlotSpec::empty("Figure").with_panels(panel);
        let graph = project.add_graph(root, None, spec).unwrap();
        let session = Session::spawn(project, None).unwrap();
        let actions = with_figure_menu(&session, graph, on_legend_entry, |output, click, _| {
            click(output, &tr!("action-reset-text-position"));
        });
        assert_eq!(
            actions,
            vec![Action::SetTextAnchor {
                graph,
                target: stokesforge_plot::TextTarget::Legend { panel: 0 },
                anchor: None,
            }]
        );
        session.shutdown().unwrap();
    }

    /// #398: the right-click of a free figure offers the Layout menu one level
    /// down (`Layout ▸ Align ▸ Left`): Bring to Front and Align are not painted
    /// flat any more, and choosing Left sends the arrange action for the layer
    /// under the click. Witness: keeping the flat stacking section.
    #[test]
    fn right_click_offers_the_layout_menu_one_level_down() {
        use stokesforge_ui_testkit::{context as new_context, frame_of};
        let (session, graph) = plotted_graph();
        let mut state = AppState::new(session.handle(), "test.stf".into()).unwrap();
        state.dispatch(Action::AddCell {
            graph,
            panel: 0,
            side: stokesforge_core::compose::CellSide::Right,
            columns: Vec::new(),
        });
        state.dispatch(Action::SetLayerPlacement { graph, free: true });
        let context = new_context();
        context.all_styles_mut(|style| style.animation_time = 0.0);
        let view = std::cell::RefCell::new(GraphView::new());
        let actions = std::cell::RefCell::new(Vec::new());
        let paint = |events| {
            frame_of(&context, egui::vec2(1200.0, 900.0), events, |ui| {
                graph_view_contents(
                    ui,
                    &mut view.borrow_mut(),
                    state.snapshot(),
                    graph,
                    &mut actions.borrow_mut(),
                );
            })
        };
        paint(Vec::new());
        paint(Vec::new());
        let pos = view.borrow().plot_rect_screen(1).expect("drawn").center();
        paint(vec![egui::Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            paint(vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }]);
        }
        let output = paint(Vec::new());
        let painted = |output: &egui::FullOutput, label: &str| {
            output.shapes.iter().any(|painted| match &painted.shape {
                egui::Shape::Text(shape) => shape.galley.job.text == label,
                _ => false,
            })
        };
        assert!(
            painted(&output, &tr!("menu-layout")),
            "Layout ▸ on the background"
        );
        for flat in [tr!("action-layer-bring-to-front"), tr!("menu-layout-align")] {
            assert!(!painted(&output, &flat), "{flat} only under Layout ▸");
        }
        let at = find_text_center(&output.shapes, &tr!("menu-layout"));
        click_at(&context, at, egui::Modifiers::NONE, |_, events| {
            paint(events)
        });
        let output = paint(Vec::new());
        for entry in [
            tr!("menu-layer-placement"),
            tr!("menu-new-layer-beside"),
            tr!("action-layer-bring-to-front"),
            tr!("action-delete-layer"),
        ] {
            assert!(painted(&output, &entry), "{entry} under Layout ▸");
        }
        let at = find_text_center(&output.shapes, &tr!("menu-layout-align"));
        click_at(&context, at, egui::Modifiers::NONE, |_, events| {
            paint(events)
        });
        let output = paint(Vec::new());
        let at = find_text_center(&output.shapes, &tr!("action-layout-align-left"));
        click_at(&context, at, egui::Modifiers::NONE, |_, events| {
            paint(events)
        });
        assert_eq!(
            *actions.borrow(),
            vec![Action::ArrangeLayers {
                graph,
                active: 1,
                extra: Vec::new(),
                arrange: stokesforge_app_state::state::LayerArrange::Align(
                    stokesforge_core::compose::AlignEdge::Left
                ),
            }],
            "the layer under the click is the reference"
        );
        session.shutdown().unwrap();
    }

    /// Opens `New Axis Layer ▸` by a right-click in the second cell of a
    /// two-cell graph that already has `overlays` overlaid layers there, then
    /// clicks Right Y (Linked X). Returns the graph and the actions sent.
    fn right_click_new_axis_layer(overlays: usize) -> (NodeId, Vec<Action>) {
        use stokesforge_ui_testkit::{context as new_context, frame_of};
        let (session, graph) = plotted_graph();
        let mut state = AppState::new(session.handle(), "test.stf".into()).unwrap();
        state.dispatch(Action::AddCell {
            graph,
            panel: 0,
            side: stokesforge_core::compose::CellSide::Right,
            columns: Vec::new(),
        });
        for _ in 0..overlays {
            state.dispatch(Action::AddLayer {
                graph,
                panel: 1,
                x_top: false,
                y_right: true,
            });
        }
        let context = new_context();
        context.all_styles_mut(|style| style.animation_time = 0.0);
        let view = std::cell::RefCell::new(GraphView::new());
        let actions = std::cell::RefCell::new(Vec::new());
        let paint = |events| {
            frame_of(&context, egui::vec2(1200.0, 900.0), events, |ui| {
                graph_view_contents(
                    ui,
                    &mut view.borrow_mut(),
                    state.snapshot(),
                    graph,
                    &mut actions.borrow_mut(),
                );
            })
        };
        paint(Vec::new());
        paint(Vec::new());
        let pos = view.borrow().plot_rect_screen(1).expect("drawn").center();
        paint(vec![egui::Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            paint(vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }]);
        }
        let output = paint(Vec::new());
        let layout = find_text_center(&output.shapes, &tr!("menu-layout"));
        let at = find_text_center(&output.shapes, &tr!("menu-new-layer"));
        assert!(at.y > layout.y, "New Axis Layer sits below Layout");
        click_at(&context, at, egui::Modifiers::NONE, |_, events| {
            paint(events)
        });
        let output = paint(Vec::new());
        let at = find_text_center(&output.shapes, &tr!("action-new-layer-right-y"));
        click_at(&context, at, egui::Modifiers::NONE, |_, events| {
            paint(events)
        });
        session.shutdown().unwrap();
        (graph, actions.take())
    }

    /// #662: the right-click of a figure offers `New Axis Layer ▸` below
    /// Layout, on the layer under the click. Witness: passing panel 0, or
    /// removing the call.
    #[test]
    fn right_click_adds_an_axis_layer_to_the_layer_under_the_click() {
        let (graph, actions) = right_click_new_axis_layer(0);
        assert_eq!(
            actions,
            vec![Action::AddLayer {
                graph,
                panel: 1,
                x_top: false,
                y_right: true,
            }]
        );
    }

    /// #168, #662, #769: with four overlaid layers the entries of the right-click
    /// are disabled. Witness: enabling them whatever the count.
    #[test]
    fn right_click_disables_the_axis_layers_of_a_full_box() {
        let (_, actions) = right_click_new_axis_layer(stokesforge_core::compose::MAX_OVERLAYS);
        assert_eq!(actions, Vec::new());
    }

    /// #576: the right-click Export ▸ pushes the copy with data with the graph
    /// of the window, whatever the formats ticked (#577).
    #[test]
    fn right_click_export_copies_the_graph_with_data() {
        use stokesforge_ui_testkit::{context as new_context, frame_of};
        {
            let (session, graph) = plotted_graph();
            let state = AppState::new(session.handle(), "test.stf".into()).unwrap();
            let context = new_context();
            context.all_styles_mut(|style| style.animation_time = 0.0);
            let view = std::cell::RefCell::new(GraphView::new());
            let actions = std::cell::RefCell::new(Vec::new());
            let paint = |events| {
                frame_of(&context, egui::vec2(1200.0, 900.0), events, |ui| {
                    graph_view_contents(
                        ui,
                        &mut view.borrow_mut(),
                        state.snapshot(),
                        graph,
                        &mut actions.borrow_mut(),
                    );
                })
            };
            paint(Vec::new());
            paint(Vec::new());
            // A pixel of the plot area outside any curve: the background menu.
            let spec = stokesforge_core::compose::current_plot_spec(state.tree(), graph).unwrap();
            let pos = {
                let view = view.borrow();
                let rect = view.plot_rect_screen(0).expect("drawn");
                (1..100)
                    .map(|i| rect.lerp_inside(egui::vec2(i as f32 / 100.0, 0.1)))
                    .find(|pos| {
                        view.series_at(*pos, &spec).is_none()
                            && matches!(
                                view.component_at(*pos),
                                Some(PlotComponent::PlotArea { .. })
                            )
                    })
                    .expect("a pixel of the background")
            };
            paint(vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                paint(vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Secondary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }]);
            }
            let output = paint(Vec::new());
            let at = find_text_center(&output.shapes, &tr!("menu-export"));
            click_at(&context, at, egui::Modifiers::NONE, |_, events| {
                paint(events)
            });
            let output = paint(Vec::new());
            // Both copy entries show their shortcut (#661; witness: drop the
            // `shortcut_text` of the entries).
            for shortcut in [&SHORTCUT_COPY, &SHORTCUT_COPY_GRAPH_WITH_DATA] {
                let text = context.format_shortcut(shortcut);
                assert!(
                    output.shapes.iter().any(|painted| matches!(
                        &painted.shape,
                        egui::Shape::Text(shape) if shape.galley.job.text == text
                    )),
                    "{text} beside its entry"
                );
            }
            let at = find_text_center(&output.shapes, &tr!("action-copy-graph-with-data"));
            click_at(&context, at, egui::Modifiers::NONE, |_, events| {
                paint(events)
            });
            let expected = vec![Action::CopyGraphWithData {
                graph,
                spec: Box::new(view.borrow().framed_spec(&spec)),
            }];
            assert_eq!(*actions.borrow(), expected);
            session.shutdown().unwrap();
        }
    }

    /// #170: each badge is named like a layer and announces its
    /// selection (the reference and the layers selected with Shift + click).
    /// Witness: announcing the active layer only.
    #[test]
    fn layer_badges_announce_their_number_and_selection() {
        // The active layer alone, then with other layers selected (#398).
        for (active, extra) in [(0, vec![]), (1, vec![]), (0, vec![2]), (1, vec![0, 2])] {
            let context = egui::Context::default();
            context.enable_accesskit();
            let mut spec = PlotSpec::empty("Figure");
            spec.panels.push(PanelSpec::at(0, 1));
            spec.panels.push(PanelSpec::at(0, 2));
            spec.layer_placement = stokesforge_plot::LayerPlacement::Free;
            let mut view = GraphView::new();
            view.set_active_panel(active, &spec);
            for &panel in &extra {
                view.toggle_extra_layer(panel, &spec);
            }
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(300.0, 200.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    layer_badges(
                        ui,
                        &mut view,
                        &spec,
                        NodeId::from_raw(2),
                        ui.available_rect_before_wrap(),
                    );
                },
            );
            output.textures_delta.clear();
            let mut badges: Vec<_> = output
                .platform_output
                .accesskit_update
                .expect("accessibility tree")
                .nodes
                .into_iter()
                .filter(|(_, node)| node.role() == egui::accesskit::Role::Button)
                .map(|(_, node)| {
                    assert!(!node.is_disabled());
                    let bounds = node.bounds().expect("badge rectangle");
                    assert!(bounds.x1 > bounds.x0 && bounds.y1 > bounds.y0);
                    (node.label().unwrap().to_owned(), node.toggled())
                })
                .collect();
            let mut expected: Vec<_> = (0..3)
                .map(|index| {
                    (
                        tr!("plot-layer-badge-accessible", n = (index + 1).to_string()),
                        Some(if index == active || extra.contains(&index) {
                            egui::accesskit::Toggled::True
                        } else {
                            egui::accesskit::Toggled::False
                        }),
                    )
                })
                .collect();
            // The publication order of AccessKit nodes is not that
            // of painting: compare the descriptions, without that order.
            badges.sort_by(|a, b| a.0.cmp(&b.0));
            expected.sort_by(|a, b| a.0.cmp(&b.0));
            assert_eq!(badges, expected);
        }
    }

    /// Paints the graph `spec` in a 900x700 window and returns the view and the
    /// AccessKit bounds of the layer badges by number (#395).
    fn painted_badges(
        spec: PlotSpec,
    ) -> (GraphView, std::collections::BTreeMap<usize, egui::Rect>) {
        let mut project = Project::new("Badges").unwrap();
        let root = project.root();
        let graph = project.add_graph(root, None, spec).unwrap();
        let session = Session::spawn(project, None).unwrap();
        let snapshot = session.handle().snapshot().unwrap();
        let context = egui::Context::default();
        context.enable_accesskit();
        context.set_fonts(stokesforge_render_egui::font_definitions());
        let mut view = GraphView::new();
        let mut bounds = std::collections::BTreeMap::new();
        for _ in 0..2 {
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(900.0, 700.0),
                    )),
                    ..Default::default()
                },
                |ui| graph_view_contents(ui, &mut view, &snapshot, graph, &mut Vec::new()),
            );
            output.textures_delta.clear();
            bounds.clear();
            let nodes = output
                .platform_output
                .accesskit_update
                .expect("accessibility tree")
                .nodes;
            for (_, node) in nodes {
                if node.role() != egui::accesskit::Role::Button {
                    continue;
                }
                let label = node.label().unwrap_or_default().to_owned();
                for n in 1..=3 {
                    if label == tr!("plot-layer-badge-accessible", n = n.to_string()) {
                        let b = node.bounds().expect("badge rectangle");
                        bounds.insert(
                            n - 1,
                            egui::Rect::from_min_max(
                                egui::pos2(b.x0 as f32, b.y0 as f32),
                                egui::pos2(b.x1 as f32, b.y1 as f32),
                            ),
                        );
                    }
                }
            }
        }
        (view, bounds)
    }

    /// The window of a graph, painted headless frame by frame.
    struct PaintedGraph {
        context: egui::Context,
        snapshot: stokesforge_session::Snapshot,
        graph: NodeId,
        _session: Session,
        view: GraphView,
        actions: Vec<Action>,
    }

    impl PaintedGraph {
        fn new(spec: PlotSpec) -> Self {
            let mut project = Project::new("Badges").unwrap();
            let root = project.root();
            let graph = project.add_graph(root, None, spec).unwrap();
            let session = Session::spawn(project, None).unwrap();
            let snapshot = session.handle().snapshot().unwrap();
            let context = egui::Context::default();
            context.enable_accesskit();
            context.set_fonts(stokesforge_render_egui::font_definitions());
            let mut painted = Self {
                context,
                snapshot,
                graph,
                _session: session,
                view: GraphView::new(),
                actions: Vec::new(),
            };
            painted.frame(Vec::new());
            painted.frame(Vec::new());
            painted
        }

        fn frame(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
            let mut output = self.context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(900.0, 700.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    graph_view_contents(
                        ui,
                        &mut self.view,
                        &self.snapshot,
                        self.graph,
                        &mut self.actions,
                    )
                },
            );
            output.textures_delta.clear();
            output
        }

        fn click(&mut self, at: egui::Pos2, button: egui::PointerButton, mods: egui::Modifiers) {
            self.frame(vec![
                egui::Event::ModifiersChanged(mods),
                egui::Event::PointerMoved(at),
            ]);
            for pressed in [true, false] {
                self.frame(vec![egui::Event::PointerButton {
                    pos: at,
                    button,
                    pressed,
                    modifiers: mods,
                }]);
            }
        }

        /// The centre of the badge of layer `number`.
        fn badge(&mut self, number: &str) -> egui::Pos2 {
            let bounds = self
                .frame(Vec::new())
                .platform_output
                .accesskit_update
                .expect("accessibility tree")
                .nodes
                .into_iter()
                .find(|(_, node)| {
                    node.label() == Some(tr!("plot-layer-badge-accessible", n = number).as_str())
                })
                .and_then(|(_, node)| node.bounds())
                .expect("the badge");
            egui::pos2(
                ((bounds.x0 + bounds.x1) / 2.0) as f32,
                ((bounds.y0 + bounds.y1) / 2.0) as f32,
            )
        }

        /// A point on an axis of the figure, searched from the bottom right
        /// (the top left is under the layer badges).
        fn axis_point(&self) -> egui::Pos2 {
            (0..700)
                .rev()
                .flat_map(|y| (0..900).rev().map(move |x| egui::pos2(x as f32, y as f32)))
                .find(|at| {
                    matches!(
                        self.view.component_at(*at),
                        Some(PlotComponent::Axis { .. })
                    )
                })
                .expect("an axis")
        }
    }

    fn two_free_layers() -> PlotSpec {
        use stokesforge_plot::Panels;
        let mut spec = PlotSpec::empty("Figure")
            .with_panels(Panels::new(vec![PanelSpec::at(0, 0), PanelSpec::at(0, 1)]));
        spec.layer_placement = stokesforge_plot::LayerPlacement::Free;
        spec
    }

    /// #737: a click on a layer badge leaves the header of the active layer
    /// chosen in the Object Manager, Shift + click included; with a text
    /// selected it keeps no node. Delete typed in the figure afterwards removes
    /// no layer. Witness: drop `show_active_layer` in `layer_badges` (the
    /// planted node stays); `show_active_layer` ignoring the selection.
    #[test]
    fn a_click_on_a_layer_badge_chooses_the_active_layer_in_the_object_manager() {
        use stokesforge_render_egui::{TextTarget, TreeNode};
        for (mods, active) in [(egui::Modifiers::NONE, 1), (egui::Modifiers::SHIFT, 0)] {
            for held in [false, true] {
                let what = format!("{mods:?}, text selected: {held}");
                let spec = two_free_layers();
                let mut painted = PaintedGraph::new(spec.clone());
                if held {
                    painted.view.select_text(Some(TextTarget::Title), &spec);
                    painted.frame(Vec::new());
                }
                painted.view.choose_tree_node(Some(TreeNode::Series(0)));
                let at = painted.badge("2");
                painted.click(at, egui::PointerButton::Primary, mods);
                assert_eq!(painted.view.active_panel(&spec), active, "{what}");
                if held {
                    painted.view.select_text(None, &spec);
                    assert_eq!(painted.view.chosen_tree_node(), None, "{what}");
                    continue;
                }
                assert_eq!(
                    painted.view.chosen_tree_node(),
                    Some(TreeNode::Layer(active)),
                    "{what}"
                );
                // Delete typed with the figure in front reads only texts and shapes.
                painted.frame(Vec::new());
                painted.frame(vec![egui::Event::Key {
                    key: egui::Key::Delete,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }]);
                assert!(
                    !painted
                        .actions
                        .iter()
                        .any(|a| matches!(a, Action::RemovePlotObject { .. })),
                    "{what}: {:?}",
                    painted.actions
                );
            }
        }
    }

    /// The middle one of the points of the figure on the component `wanted`.
    fn point_on(painted: &PaintedGraph, wanted: PlotComponent) -> egui::Pos2 {
        let points: Vec<_> = (0..700)
            .flat_map(|y| (0..900).map(move |x| egui::pos2(x as f32, y as f32)))
            .filter(|at| painted.view.component_at(*at) == Some(wanted))
            .collect();
        *points
            .get(points.len() / 2)
            .expect("the component is drawn")
    }

    /// #756: a click on the numbers of an axis selects them (the top mirror
    /// stands for its source), Ctrl + click adds and removes them, a click on
    /// the line chooses the axis as before, Ctrl + drag on the numbers still
    /// pans that scale and Escape clears. Witnesses: `tick_labels_clicked`
    /// left out of the click (nothing selected); the pan taken for a drag of
    /// the labels.
    #[test]
    fn a_click_on_tick_numbers_selects_them_and_on_the_line_the_axis() {
        use stokesforge_render_egui::{AxisSide as Drawn, TextTarget, TreeNode};
        let side = |side| TextTarget::TickLabels { panel: 0, side };
        let (bottom, left) = (
            side(stokesforge_plot::AxisSide::Bottom),
            side(stokesforge_plot::AxisSide::Left),
        );
        let mut spec = PlotSpec::empty("Figure");
        let top = &mut spec.panels.get_mut(0).unwrap().top;
        top.visible = true;
        top.mirror = true;
        top.tick_labels = true;
        let mut painted = PaintedGraph::new(spec.clone());
        let numbers = |side| PlotComponent::TickLabels { panel: 0, side };
        let x = point_on(&painted, numbers(Drawn::Bottom));
        let y = point_on(&painted, numbers(Drawn::Left));
        let mirror = point_on(&painted, numbers(Drawn::Top));
        let line = point_on(
            &painted,
            PlotComponent::Axis {
                panel: 0,
                side: Drawn::Bottom,
            },
        );
        let primary = egui::PointerButton::Primary;
        let (none, ctrl) = (egui::Modifiers::NONE, egui::Modifiers::COMMAND);

        painted.click(mirror, primary, none);
        assert_eq!(painted.view.selected_text(), Some(bottom), "the mirror");
        painted.click(x, primary, none);
        assert_eq!(painted.view.selected_text(), Some(bottom));
        assert_eq!(painted.view.chosen_tree_node(), None);
        painted.click(y, primary, ctrl);
        assert_eq!(painted.view.selected_object_set().len(), 2);
        assert_eq!(painted.view.selected_text(), Some(left));
        painted.click(y, primary, ctrl);
        assert_eq!(painted.view.selected_object_set().len(), 1);

        painted.click(line, primary, none);
        assert_eq!(painted.view.selected_text(), None, "the line");
        assert!(matches!(
            painted.view.chosen_tree_node(),
            Some(TreeNode::Axis(0, stokesforge_plot::AxisSide::Bottom))
        ));

        painted.click(x, primary, none);
        let range = |painted: &PaintedGraph| {
            let framed = painted.view.framed_spec(&spec);
            let panel = &framed.panels[0];
            (panel.bottom.clone(), panel.left.clone())
        };
        let before = range(&painted);
        painted.frame(vec![
            egui::Event::ModifiersChanged(ctrl),
            egui::Event::PointerMoved(x),
        ]);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: primary,
            pressed,
            modifiers: ctrl,
        };
        painted.frame(vec![button(x, true)]);
        let to = x + egui::vec2(60.0, 0.0);
        painted.frame(vec![egui::Event::PointerMoved(to)]);
        painted.frame(vec![egui::Event::PointerMoved(to)]);
        painted.frame(vec![button(to, false)]);
        let after = range(&painted);
        assert_ne!(after.0, before.0, "the X scale panned");
        assert_eq!(after.1, before.1, "that scale only");
        assert_eq!(painted.view.selected_text(), Some(bottom));

        painted.frame(vec![
            egui::Event::ModifiersChanged(none),
            stokesforge_ui_testkit::key(egui::Key::Escape),
        ]);
        assert_eq!(painted.view.selected_text(), None, "Escape");
        assert!(painted.actions.is_empty(), "{:?}", painted.actions);
    }

    /// #737: a right-click on an axis of the figure chooses its row, unless a
    /// text stays selected, then no node is kept. Witness: drop
    /// `drop_node_under_selection` in `graph_context_menu`.
    #[test]
    fn a_right_click_on_an_axis_chooses_it_only_with_no_object_selected() {
        use stokesforge_render_egui::{TextTarget, TreeNode};
        for held in [false, true] {
            let spec = two_free_layers();
            let mut painted = PaintedGraph::new(spec.clone());
            if held {
                painted.view.select_text(Some(TextTarget::Title), &spec);
                painted.frame(Vec::new());
            }
            let at = painted.axis_point();
            painted.click(at, egui::PointerButton::Secondary, egui::Modifiers::NONE);
            if held {
                assert!(painted.view.selected_text().is_some(), "still selected");
                painted.view.select_text(None, &spec);
                assert_eq!(painted.view.chosen_tree_node(), None);
            } else {
                assert!(
                    matches!(painted.view.chosen_tree_node(), Some(TreeNode::Axis(..))),
                    "{:?}",
                    painted.view.chosen_tree_node()
                );
            }
        }
    }

    /// #737: a left click on an axis names the node a right-click on the same
    /// axis names. Witness: drop the `TreeNode::Axis` assignment of
    /// `handle_navigation`.
    #[test]
    fn a_left_click_on_an_axis_chooses_what_a_right_click_chooses() {
        use stokesforge_render_egui::TreeNode;
        let chosen = |button| {
            let mut painted = PaintedGraph::new(two_free_layers());
            let at = painted.axis_point();
            painted.click(at, button, egui::Modifiers::NONE);
            painted.view.chosen_tree_node()
        };
        let left = chosen(egui::PointerButton::Primary);
        assert!(matches!(left, Some(TreeNode::Axis(..))), "{left:?}");
        assert_eq!(left, chosen(egui::PointerButton::Secondary));
    }

    /// #395: with two cells side by side, each badge sits in its own cell, at
    /// its top left, not in the window corner.
    #[test]
    fn each_layer_badge_sits_at_the_top_left_of_its_cell() {
        use stokesforge_plot::Panels;
        let spec = PlotSpec::empty("Figure")
            .with_panels(Panels::new(vec![PanelSpec::at(0, 0), PanelSpec::at(0, 1)]));
        let (view, badges) = painted_badges(spec);
        for index in 0..2 {
            let cell = view.cell_rect_screen(index).expect("drawn");
            let badge = badges[&index];
            assert!(cell.contains_rect(badge), "badge {index} inside its cell");
            assert!(
                (badge.min - cell.left_top()).length() < 8.0,
                "badge {index} in the corner of its cell"
            );
        }
        let second = view.cell_rect_screen(1).unwrap();
        assert!(
            !second.contains(badges[&0].center()),
            "badge 1 not in cell 2"
        );
    }

    /// #395: overlays of one cell share its corner, side by side in layer order;
    /// a layer that is not drawn keeps the window corner.
    #[test]
    fn overlay_badges_sit_side_by_side_in_their_cell() {
        use stokesforge_plot::{OverlaySpec, Panels};
        let base = PanelSpec::at(0, 0);
        let overlay = PanelSpec::overlay_on(&base, OverlaySpec::new(true, true));
        let (view, badges) =
            painted_badges(PlotSpec::empty("Figure").with_panels(Panels::new(vec![base, overlay])));
        let cell = view.cell_rect_screen(0).unwrap();
        assert_eq!(view.cell_rect_screen(1), Some(cell), "same cell");
        assert_eq!(badges[&0].min.y, badges[&1].min.y);
        assert!(badges[&1].min.x > badges[&0].max.x - 0.5, "side by side");
        assert!(cell.contains_rect(badges[&0]) && cell.contains_rect(badges[&1]));
    }

    /// #395: a layer with no drawn cell (no figure painted yet) keeps its badge at
    /// the corner of the window, one slot per layer as before.
    #[test]
    fn an_undrawn_layer_badge_stays_at_the_window_corner() {
        use stokesforge_plot::Panels;
        let context = egui::Context::default();
        context.enable_accesskit();
        let spec = PlotSpec::empty("Figure")
            .with_panels(Panels::new(vec![PanelSpec::at(0, 0), PanelSpec::at(0, 1)]));
        let mut view = GraphView::new();
        let mut output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(300.0, 200.0),
                )),
                ..Default::default()
            },
            |ui| {
                layer_badges(
                    ui,
                    &mut view,
                    &spec,
                    NodeId::from_raw(2),
                    ui.available_rect_before_wrap(),
                );
            },
        );
        output.textures_delta.clear();
        let mut xs: Vec<(f64, f64)> = output
            .platform_output
            .accesskit_update
            .unwrap()
            .nodes
            .into_iter()
            .filter(|(_, n)| n.role() == egui::accesskit::Role::Button)
            .map(|(_, n)| {
                let b = n.bounds().unwrap();
                (b.x0, b.y0)
            })
            .collect();
        xs.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(xs.len(), 2);
        assert!(xs[0].0 < 10.0 && xs[0].1 < 10.0, "badge 1 at the corner");
        assert!(
            xs[1].0 > 20.0 && xs[1].0 < 35.0 && xs[1].1 < 10.0,
            "badge 2 beside it"
        );
    }

    /// #161: the numbered marker activates a layer, the column drop
    /// targets it, a layer that disappears falls back to the first.
    #[test]
    fn the_active_layer_follows_the_marker_and_targets_the_drop() {
        let (session, graph) = plotted_graph();
        let mut state = AppState::new(session.handle(), "test.stf".into()).unwrap();
        let mut spec = stokesforge_core::compose::current_plot_spec(state.tree(), graph).unwrap();
        spec.panels.push(PanelSpec::at(0, 1));
        state.dispatch(Action::SetPlotSpec { graph, spec });
        let context = egui::Context::default();
        context.set_fonts(stokesforge_render_egui::font_definitions());
        let mut view = GraphView::new();
        let paint = |view: &mut GraphView, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 900.0),
                )),
                events,
                ..Default::default()
            };
            let mut output = context.run_ui(input, |ui| {
                graph_view_contents(ui, view, state.snapshot(), graph, &mut Vec::new());
            });
            output.textures_delta.clear();
        };
        let spec = stokesforge_core::compose::current_plot_spec(state.tree(), graph).unwrap();
        paint(&mut view, Vec::new());
        assert_eq!(view.active_panel(&spec), 0, "new graph: the first");

        let cell = view.cell_rect_screen(1).expect("layer 2 is drawn");
        let badge = cell.left_top() + egui::vec2(4.0 + 9.0, 4.0 + 9.0);
        let click = |pressed| egui::Event::PointerButton {
            pos: badge,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        paint(&mut view, vec![egui::Event::PointerMoved(badge)]);
        paint(&mut view, vec![click(true)]);
        paint(&mut view, vec![click(false)]);
        assert_eq!(view.active_panel(&spec), 1, "marker 2 activates layer 2");
        assert_eq!(published_active_panel(&context, graph), 1);

        let payload = ColumnDragPayload {
            sheet: NodeId::from_raw(7),
            columns: vec![NodeId::from_raw(8)],
        };
        assert_eq!(
            drop_payload_action(&payload, graph, published_active_panel(&context, graph)),
            drop_payload_action(&payload, graph, 1),
            "the drop targets the active layer"
        );

        let mut one = spec.clone();
        one.panels = stokesforge_plot::Panels::one(PanelSpec::at(0, 0));
        assert_eq!(view.active_panel(&one), 0, "layer gone: the first");
    }

    /// #161: an Object Manager layer node makes it active, without
    /// touching the selection; a nonexistent layer is ignored.
    #[test]
    fn an_object_manager_layer_node_activates_it() {
        let mut spec = stokesforge_plot::PlotSpec::empty("");
        spec.panels.push(PanelSpec::at(0, 1));
        let mut view = GraphView::new();
        select_manager_target(&mut view, Some(VisibilityTarget::Panel(1)), &spec);
        assert_eq!(view.active_panel(&spec), 1);
        select_manager_target(&mut view, Some(VisibilityTarget::Group(7)), &spec);
        assert_eq!(view.active_panel(&spec), 1, "nonexistent layer: unchanged");
        select_manager_target(&mut view, Some(VisibilityTarget::Axes(0)), &spec);
        assert_eq!(view.active_panel(&spec), 0);
    }

    /// Dragging columns from a workbook: released on the graph, it
    /// adds a series (one action); released elsewhere, nothing. Hovering with
    /// a payload outlines the graph, absent without a payload.
    #[test]
    fn dropping_columns_on_the_graph_adds_a_series_and_elsewhere_nothing() {
        let (session, graph) = plotted_graph();
        let state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        let context = egui::Context::default();
        context.set_fonts(stokesforge_render_egui::font_definitions());
        let contents =
            egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(560.0, 540.0));
        let payload = ColumnDragPayload {
            sheet: NodeId::from_raw(7),
            columns: vec![NodeId::from_raw(8), NodeId::from_raw(9)],
        };
        let mut graph_views = HashMap::new();
        // One frame; `drag` sets the drag payload (the workbook does it
        // when the gesture starts, outside this bench).
        let mut paint = |events: Vec<egui::Event>, drag: bool| {
            let mut actions = Vec::new();
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1400.0, 1200.0),
                )),
                events,
                ..Default::default()
            };
            let mut output = context.run_ui(input, |ui| {
                if drag {
                    DragPayload::<ColumnDragPayload>::begin(ui.ctx(), payload.clone());
                }
                // Through the real window frame: the drop border is the
                // window's, not a stroke inside the content (#386).
                show_floating_window(
                    ui.ctx(),
                    egui::Id::new("drop_bench_window"),
                    contents,
                    ui.ctx().content_rect(),
                    false,
                    |ui| {
                        graph_drop_target(ui, &state, &mut actions, &mut graph_views, graph, true);
                    },
                    |_, _| {},
                );
            });
            output.textures_delta.clear();
            (output, actions)
        };
        let outline = |output: &egui::FullOutput| {
            output.shapes.iter().any(|painted| {
                matches!(&painted.shape,
                    egui::Shape::Rect(rect) if rect.rect == contents && rect.stroke == stokesforge_widgets::theme::drop_target_stroke())
            })
        };
        // No drop-coloured stroke anywhere else (nothing inside the content).
        let strokes_count = |output: &egui::FullOutput| {
            output
                .shapes
                .iter()
                .filter(|painted| {
                    matches!(&painted.shape,
                    egui::Shape::Rect(rect) if rect.stroke == stokesforge_widgets::theme::drop_target_stroke())
                })
                .count()
        };
        let release = |pos| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        };

        let inside = egui::pos2(380.0, 322.0);
        // Warm-up: the window's layer answers the pointer from the second frame.
        paint(vec![egui::Event::PointerMoved(inside)], false);
        let (output, actions) = paint(vec![egui::Event::PointerMoved(inside)], false);
        assert!(!outline(&output), "no outline without a drag in progress");
        assert!(actions.is_empty());
        let (output, actions) = paint(vec![egui::Event::PointerMoved(inside)], true);
        assert!(
            outline(&output),
            "hovering with a payload outlines the graph window's border"
        );
        assert_eq!(strokes_count(&output), 1, "a single drop stroke");
        assert!(actions.is_empty(), "hovering alone adds nothing");
        let (_, actions) = paint(vec![release(inside)], false);
        assert_eq!(
            actions,
            vec![drop_payload_action(&payload, graph, 0)],
            "a release on the graph adds the series"
        );

        let outside = egui::pos2(900.0, 900.0);
        paint(vec![egui::Event::PointerMoved(outside)], true);
        let (_, actions) = paint(vec![release(outside)], false);
        assert!(actions.is_empty(), "released outside the graph, nothing");

        // #357: released on the right edge band, the columns make a cell
        // beside the one nearest the pointer; on the bottom band, below it.
        let right_edge = egui::pos2(contents.max.x - 8.0, 300.0);
        paint(vec![egui::Event::PointerMoved(right_edge)], true);
        let (_, actions) = paint(vec![release(right_edge)], false);
        assert_eq!(
            actions,
            vec![Action::AddCellAt {
                graph,
                row: 0,
                column: 0,
                side: stokesforge_core::compose::CellSide::Right,
                columns: payload.columns.clone(),
            }],
            "a release on the right band adds a cell to the right"
        );
        // The figure is centred in the window, its bottom is at about y = 575 (#666: no strip under it).
        let bottom_edge = egui::pos2(300.0, 565.0);
        paint(vec![egui::Event::PointerMoved(bottom_edge)], true);
        let (_, actions) = paint(vec![release(bottom_edge)], false);
        assert_eq!(
            actions,
            vec![Action::AddCellAt {
                graph,
                row: 0,
                column: 0,
                side: stokesforge_core::compose::CellSide::Below,
                columns: payload.columns.clone(),
            }],
            "a release on the bottom band adds a cell below"
        );

        // #503: the left and top bands make a cell on that side (the figure is
        // centred in the window: its top is at about y = 151).
        let left_edge = egui::pos2(contents.min.x + 8.0, 300.0);
        paint(vec![egui::Event::PointerMoved(left_edge)], true);
        let (_, actions) = paint(vec![release(left_edge)], false);
        assert_eq!(
            actions,
            vec![Action::AddCellAt {
                graph,
                row: 0,
                column: 0,
                side: stokesforge_core::compose::CellSide::Left,
                columns: payload.columns.clone(),
            }],
            "a release on the left band adds a cell to the left"
        );
        let top_edge = egui::pos2(380.0, 175.0);
        paint(vec![egui::Event::PointerMoved(top_edge)], true);
        let (_, actions) = paint(vec![release(top_edge)], false);
        assert_eq!(
            actions,
            vec![Action::AddCellAt {
                graph,
                row: 0,
                column: 0,
                side: stokesforge_core::compose::CellSide::Above,
                columns: payload.columns.clone(),
            }],
            "a release on the top band adds a cell above"
        );

        // Rows (#166): the drop produces the rows action. Regression:
        // taking a `ColumnDragPayload` emptied the rows payload before
        // it was read, and nothing got plotted.
        let rows = RowDragPayload {
            sheet: NodeId::from_raw(7),
            rows: vec![0, 2],
        };
        DragPayload::<RowDragPayload>::begin(&context, rows.clone());
        paint(vec![egui::Event::PointerMoved(inside)], false);
        let (_, actions) = paint(vec![release(inside)], false);
        assert_eq!(
            actions,
            vec![drop_rows_action(&rows, graph, 0)],
            "a release of rows on the graph plots the rows"
        );
    }

    /// #503 (retour 2): columns dropped on the left band beside the **first**
    /// row of a 2 x 2 grid send the grid position (row 0, column 0), whoever
    /// sits there; the second row's segment sends row 1. Witness: the segment
    /// reference replaced by the cell nearest the pointer (a layer, not a
    /// position).
    #[test]
    fn columns_dropped_on_a_band_segment_send_its_grid_position() {
        let mut project = Project::new("Grid").unwrap();
        let root = project.root();
        let (x, y) = xy_columns(&mut project);
        let panels: Vec<PanelSpec> = [(0, 0), (0, 1), (1, 0), (1, 1)]
            .into_iter()
            .map(|(row, column)| {
                let mut panel = PanelSpec::at(row, column);
                panel.series.push(SeriesSpec::new_xy(x, y));
                panel
            })
            .collect();
        let graph = project
            .add_graph(root, None, PlotSpec::empty("Figure").with_panels(panels))
            .unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        let context = egui::Context::default();
        context.set_fonts(stokesforge_render_egui::font_definitions());
        let contents =
            egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(560.0, 540.0));
        let payload = ColumnDragPayload {
            sheet: NodeId::from_raw(7),
            columns: vec![NodeId::from_raw(8)],
        };
        let graph_views = std::cell::RefCell::new(HashMap::new());
        let paint = |events: Vec<egui::Event>, drag: bool| {
            let mut actions = Vec::new();
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1400.0, 1200.0),
                )),
                events,
                ..Default::default()
            };
            let mut output = context.run_ui(input, |ui| {
                if drag {
                    DragPayload::<ColumnDragPayload>::begin(ui.ctx(), payload.clone());
                }
                show_floating_window(
                    ui.ctx(),
                    egui::Id::new("drop_bench_window"),
                    contents,
                    ui.ctx().content_rect(),
                    false,
                    |ui| {
                        graph_drop_target(
                            ui,
                            &state,
                            &mut actions,
                            &mut graph_views.borrow_mut(),
                            graph,
                            true,
                        );
                    },
                    |_, _| {},
                );
            });
            output.textures_delta.clear();
            actions
        };
        let release = |pos| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        };
        let inside = egui::pos2(380.0, 322.0);
        paint(vec![egui::Event::PointerMoved(inside)], false);
        paint(vec![egui::Event::PointerMoved(inside)], false);
        let segments = graph_views
            .borrow()
            .get(&graph)
            .expect("the view is drawn")
            .band_segments(stokesforge_core::compose::CellSide::Left);
        assert_eq!(segments.len(), 2, "one segment per row");
        for (row, segment) in segments.iter().enumerate() {
            let bounds = egui::Rect::from_points(&segment.polygon);
            let pos = bounds.center();
            paint(vec![egui::Event::PointerMoved(pos)], true);
            let actions = paint(vec![release(pos)], false);
            assert_eq!(
                actions,
                vec![Action::AddCellAt {
                    graph,
                    row,
                    column: 0,
                    side: stokesforge_core::compose::CellSide::Left,
                    columns: payload.columns.clone(),
                }],
                "row {row}"
            );
        }
        session.shutdown().unwrap();
    }

    /// #504 (G6): columns dropped on the line between two graphs make a new
    /// cell between them: at the grid position left of the line, on its right.
    /// Elsewhere inside a graph they are a series as before. Witness: the line
    /// test removed from `GraphView::drop_place`.
    #[test]
    fn dropping_columns_on_the_line_between_two_graphs_adds_a_cell_between_them() {
        let (session, graph) = plotted_graph();
        let mut state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        state.dispatch(Action::AddCell {
            graph,
            panel: 0,
            side: stokesforge_core::compose::CellSide::Right,
            columns: Vec::new(),
        });
        let context = egui::Context::default();
        context.set_fonts(stokesforge_render_egui::font_definitions());
        let contents =
            egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(560.0, 540.0));
        let payload = ColumnDragPayload {
            sheet: NodeId::from_raw(7),
            columns: vec![NodeId::from_raw(8), NodeId::from_raw(9)],
        };
        let mut graph_views = HashMap::new();
        let paint =
            |views: &mut HashMap<NodeId, GraphView>, events: Vec<egui::Event>, drag: bool| {
                let mut actions = Vec::new();
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1400.0, 1200.0),
                    )),
                    events,
                    ..Default::default()
                };
                let mut output = context.run_ui(input, |ui| {
                    if drag {
                        DragPayload::<ColumnDragPayload>::begin(ui.ctx(), payload.clone());
                    }
                    show_floating_window(
                        ui.ctx(),
                        egui::Id::new("between_bench_window"),
                        contents,
                        ui.ctx().content_rect(),
                        false,
                        |ui| {
                            graph_drop_target(ui, &state, &mut actions, views, graph, true);
                        },
                        |_, _| {},
                    );
                });
                output.textures_delta.clear();
                actions
            };
        let release = |pos| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        };
        let warm = egui::pos2(380.0, 330.0);
        for _ in 0..3 {
            paint(
                &mut graph_views,
                vec![egui::Event::PointerMoved(warm)],
                false,
            );
        }
        let cell = graph_views[&graph].cell_rect_screen(0).expect("first cell");
        let on_line = egui::pos2(cell.max.x + 1.0, cell.center().y);
        paint(
            &mut graph_views,
            vec![egui::Event::PointerMoved(on_line)],
            true,
        );
        let actions = paint(&mut graph_views, vec![release(on_line)], false);
        assert_eq!(
            actions,
            vec![Action::AddCellAt {
                graph,
                row: 0,
                column: 0,
                side: stokesforge_core::compose::CellSide::Right,
                columns: payload.columns.clone(),
            }],
            "a release on the line adds a cell between the two graphs"
        );
        let inside = egui::pos2(cell.center().x, cell.center().y);
        paint(
            &mut graph_views,
            vec![egui::Event::PointerMoved(inside)],
            true,
        );
        let actions = paint(&mut graph_views, vec![release(inside)], false);
        assert_eq!(
            actions,
            vec![drop_payload_action(&payload, graph, 0)],
            "inside a graph, away from the line: a series"
        );
        session.shutdown().unwrap();
    }

    #[test]
    fn right_click_on_a_shape_selects_before_the_submenu_and_keeps_its_target() {
        let mut project = Project::new("Menu target").unwrap();
        let mut spec = PlotSpec::empty("Shapes");
        for (a, b) in [(0.2, 0.4), (0.6, 0.8)] {
            spec.panels.get_mut(0).unwrap().shapes.push(ShapeSpec::new(
                ShapeKind::Rectangle,
                a,
                a,
                b,
                b,
            ));
        }
        let graph = project.add_graph(project.root(), None, spec).unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), "test.stf".into()).unwrap();
        let object = ShapeRef { panel: 0, index: 0 };
        let other = ShapeRef { index: 1, ..object };
        for properties in [true, false] {
            let context = stokesforge_ui_testkit::context();
            context.all_styles_mut(|style| style.animation_time = 0.0);
            let view = std::cell::RefCell::new(GraphView::new());
            let actions = std::cell::RefCell::new(Vec::new());
            let paint = |events| {
                stokesforge_ui_testkit::frame_of(
                    &context,
                    egui::vec2(1200.0, 900.0),
                    events,
                    |ui| {
                        graph_view_contents(
                            ui,
                            &mut view.borrow_mut(),
                            state.snapshot(),
                            graph,
                            &mut actions.borrow_mut(),
                        );
                    },
                )
            };
            paint(Vec::new());
            paint(Vec::new());
            let pos = {
                let view = view.borrow();
                let shape = view.drawn_shape(object).unwrap();
                let display = view.display_rect().unwrap();
                let scale = display.width() / DEFAULT_FIGURE_SIZE.0 as f32;
                display.min
                    + egui::vec2(
                        shape.p1.0 as f32 * scale,
                        ((shape.p1.1 + shape.p2.1) / 2.0) as f32 * scale,
                    )
            };
            assert_eq!(
                view.borrow().shape_at(pos),
                Some(object),
                "witness: the click reaches the shape"
            );
            view.borrow_mut().select_shape(Some(other));
            paint(vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                paint(vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Secondary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }]);
            }
            let output = paint(Vec::new());
            assert_eq!(
                view.borrow().selected_shape(),
                Some(object),
                "the selection precedes any submenu opening"
            );
            assert!(actions.borrow().is_empty());
            // The object's menu is flat: neither "Properties ▸" nor "Objects ▸".
            let label = if properties {
                tr!("action-properties")
            } else {
                tr!("action-bring-to-front")
            };
            let pos = find_text_center(&output.shapes, &label);
            click_at(&context, pos, egui::Modifiers::NONE, |_, events| {
                paint(events)
            });
            if properties {
                paint(Vec::new());
                assert!(actions.borrow().is_empty());
                let id = view.borrow().id().with("shape_properties");
                assert!(
                    Slot::<ShapePropertiesKey>::get(&context, id).is_some(),
                    "Properties… opens the window of the targeted object"
                );
            } else {
                assert_eq!(
                    *actions.borrow(),
                    vec![Action::ReorderShape {
                        graph,
                        target: object,
                        order: ShapeOrder::ToFront,
                    }]
                );
            }
            assert!(!egui::Popup::is_any_open(&context));
        }
        session.shutdown().unwrap();
    }

    /// #705: a right click on the figure inside the selection of curves {A, B}
    /// keeps it and makes the curve pointed at the lead; outside it, the curve
    /// pointed at replaces it. Witness: `inside` forced to false: the set is
    /// {B} after the first click.
    #[test]
    fn a_right_click_on_the_figure_keeps_the_set_inside_and_replaces_it_outside() {
        use stokesforge_plot::SeriesRef;
        use stokesforge_ui_testkit::{context as new_context, frame_of};
        let mut project = Project::new("Graph").unwrap();
        let root = project.root();
        let book = project.add_workbook(root, Some("Book1")).unwrap();
        let sheet = project.tree().children(book).unwrap()[0];
        let xs: Vec<f64> = (0..=100).map(f64::from).collect();
        let mut add = |name: &str, values: Vec<f64>| {
            project
                .add_column(
                    sheet,
                    None,
                    Some(name),
                    stokesforge_core::Column::from_f64(&values),
                )
                .unwrap()
        };
        let x = add("X", xs.clone());
        let up = add("Y1", xs.clone());
        let down = add("Y2", xs.iter().map(|v| 100.0 - v).collect());
        let flat = add("Y3", vec![50.0; 101]);
        let mut panel = PanelSpec::at(0, 0);
        for y in [up, down, flat] {
            panel.series.push(SeriesSpec::new_xy(x, y));
        }
        let graph = project
            .add_graph(root, None, PlotSpec::empty("Figure").with_panels(panel))
            .unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), "test.stf".into()).unwrap();
        let spec = stokesforge_core::compose::current_plot_spec(state.tree(), graph).unwrap();
        let (a, b, c) = (
            SeriesRef::new(0, 0),
            SeriesRef::new(0, 1),
            SeriesRef::new(0, 2),
        );
        let context = new_context();
        context.all_styles_mut(|style| style.animation_time = 0.0);
        let view = std::cell::RefCell::new(GraphView::new());
        let actions = std::cell::RefCell::new(Vec::new());
        let paint = |events| {
            frame_of(&context, egui::vec2(1200.0, 900.0), events, |ui| {
                graph_view_contents(
                    ui,
                    &mut view.borrow_mut(),
                    state.snapshot(),
                    graph,
                    &mut actions.borrow_mut(),
                );
            })
        };
        paint(Vec::new());
        paint(Vec::new());
        let on = |wanted: SeriesRef| {
            let view = view.borrow();
            let display = view.display_rect().unwrap();
            (0..120)
                .flat_map(|iy| (0..160).map(move |ix| (ix, iy)))
                .map(|(ix, iy)| {
                    display.min
                        + egui::vec2(
                            display.width() * ix as f32 / 160.0,
                            display.height() * iy as f32 / 120.0,
                        )
                })
                .find(|pos| {
                    view.series_at(*pos, &spec) == Some(wanted)
                        && matches!(
                            view.component_at(*pos),
                            Some(PlotComponent::PlotArea { .. })
                        )
                })
                .expect("a pixel of the curve")
        };
        let right_click = |pos: egui::Pos2| {
            paint(vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                paint(vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Secondary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }]);
            }
            paint(Vec::new());
        };
        view.borrow_mut().select_series_set(a, &[b], None, &spec);
        right_click(on(b));
        assert_eq!(view.borrow().selected_series_set(), vec![a, b]);
        assert_eq!(view.borrow().selected_series(), Some(b), "the lead moved");
        paint(vec![stokesforge_ui_testkit::key(egui::Key::Escape)]);
        right_click(on(c));
        assert_eq!(view.borrow().selected_series_set(), vec![c]);
        session.shutdown().unwrap();
    }

    /// #705: a right click on a text of the figure inside the selection of texts
    /// {Alpha, Beta} keeps it and makes the text pointed at the lead; on a text
    /// outside it, that text replaces the selection. Witness: `inside` read for
    /// curves only: the set is {Beta} after the first click.
    #[test]
    fn a_right_click_on_a_text_keeps_the_set_inside_and_replaces_it_outside() {
        use stokesforge_plot::AnnotationRef;
        use stokesforge_render_egui::ObjectRef;
        use stokesforge_ui_testkit::{context as new_context, frame_of};
        let mut project = Project::new("Graph").unwrap();
        let root = project.root();
        let mut spec = PlotSpec::empty("Figure");
        for (text, x, y) in [("Alpha", 0.2, 0.8), ("Beta", 0.6, 0.8), ("Gamma", 0.4, 0.2)] {
            spec.panels
                .get_mut(0)
                .unwrap()
                .annotations
                .push(stokesforge_render_egui::AnnotationSpec::new(text, x, y));
        }
        let graph = project.add_graph(root, None, spec.clone()).unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), "test.stf".into()).unwrap();
        let spec = stokesforge_core::compose::current_plot_spec(state.tree(), graph).unwrap();
        let text = |index| ObjectRef::Annotation(AnnotationRef { panel: 0, index });
        let context = new_context();
        context.all_styles_mut(|style| style.animation_time = 0.0);
        let view = std::cell::RefCell::new(GraphView::new());
        let actions = std::cell::RefCell::new(Vec::new());
        let paint = |events| {
            frame_of(&context, egui::vec2(1200.0, 900.0), events, |ui| {
                graph_view_contents(
                    ui,
                    &mut view.borrow_mut(),
                    state.snapshot(),
                    graph,
                    &mut actions.borrow_mut(),
                );
            })
        };
        paint(Vec::new());
        paint(Vec::new());
        let centre = |index: usize| {
            view.borrow()
                .annotation_screen_box(AnnotationRef { panel: 0, index })
                .expect("text drawn")
                .0
        };
        let right_click = |pos: egui::Pos2| {
            paint(vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                paint(vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Secondary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }]);
            }
            paint(Vec::new());
        };
        view.borrow_mut()
            .select_object_set(text(0), &[text(1)], None, &spec);
        right_click(centre(1));
        assert_eq!(
            view.borrow().selected_object_set(),
            vec![text(0), text(1)],
            "the set is kept"
        );
        assert_eq!(
            view.borrow().selected_annotation(),
            Some(AnnotationRef { panel: 0, index: 1 }),
            "the lead moved"
        );
        paint(vec![stokesforge_ui_testkit::key(egui::Key::Escape)]);
        right_click(centre(2));
        assert_eq!(view.borrow().selected_object_set(), vec![text(2)]);
        session.shutdown().unwrap();
    }

    /// The same on titles (#732): a right-click on a title of a set keeps the
    /// set, that title leading; on a title outside it, the title is selected
    /// alone. Witness: `T::Text` removed from `object_ref_of`: the set is
    /// replaced by the title clicked.
    #[test]
    fn a_right_click_on_a_title_keeps_the_set_inside_and_replaces_it_outside() {
        use stokesforge_plot::TextTarget;
        use stokesforge_render_egui::ObjectRef;
        use stokesforge_ui_testkit::{context as new_context, frame_of};
        let mut project = Project::new("Graph").unwrap();
        let root = project.root();
        let mut spec = PlotSpec::empty("Figure");
        let panel = spec.panels.get_mut(0).unwrap();
        panel.title = "Layer".into();
        panel.left.label = "Signal".into();
        let graph = project.add_graph(root, None, spec).unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), "test.stf".into()).unwrap();
        let spec = stokesforge_core::compose::current_plot_spec(state.tree(), graph).unwrap();
        let (title, layer) = (TextTarget::Title, TextTarget::PanelTitle { panel: 0 });
        let axis = TextTarget::AxisTitle {
            panel: 0,
            side: stokesforge_plot::AxisSide::Left,
        };
        let context = new_context();
        context.all_styles_mut(|style| style.animation_time = 0.0);
        let view = std::cell::RefCell::new(GraphView::new());
        let actions = std::cell::RefCell::new(Vec::new());
        let paint = |events| {
            frame_of(&context, egui::vec2(1200.0, 900.0), events, |ui| {
                graph_view_contents(
                    ui,
                    &mut view.borrow_mut(),
                    state.snapshot(),
                    graph,
                    &mut actions.borrow_mut(),
                );
            })
        };
        paint(Vec::new());
        paint(Vec::new());
        let right_click = |target: TextTarget| {
            let pos = view
                .borrow()
                .text_screen_box(target)
                .expect("title drawn")
                .0;
            paint(vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                paint(vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Secondary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }]);
            }
            paint(Vec::new());
        };
        view.borrow_mut().select_object_set(
            ObjectRef::Text(title),
            &[ObjectRef::Text(layer)],
            None,
            &spec,
        );
        right_click(layer);
        assert_eq!(
            view.borrow().selected_object_set(),
            vec![ObjectRef::Text(title), ObjectRef::Text(layer)],
            "the set is kept"
        );
        assert_eq!(view.borrow().selected_text(), Some(layer), "the lead moved");
        paint(vec![stokesforge_ui_testkit::key(egui::Key::Escape)]);
        right_click(axis);
        assert_eq!(
            view.borrow().selected_object_set(),
            vec![ObjectRef::Text(axis)]
        );
        session.shutdown().unwrap();
    }

    /// #666: outside Page Layout Mode the figure takes the whole contents; in the
    /// mode the inspector strip stays reserved under it.
    #[test]
    fn page_layout_mode_keeps_its_strip_under_the_figure() {
        let (session, graph) = plotted_graph();
        let snapshot = session.handle().snapshot().unwrap();
        let context = egui::Context::default();
        context.set_fonts(stokesforge_render_egui::font_definitions());
        let size = GRAPH_WINDOW_SIZE;
        let contents = egui::Rect::from_min_size(egui::pos2(300.0, 300.0), size);
        let mut view = GraphView::new();
        view.set_layout_mode(true);
        for _ in 0..3 {
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1400.0, 1200.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    let mut content_ui = ui.new_child(egui::UiBuilder::new().max_rect(contents));
                    content_ui.set_clip_rect(contents);
                    graph_view_contents(
                        &mut content_ui,
                        &mut view,
                        &snapshot,
                        graph,
                        &mut Vec::new(),
                    );
                },
            );
            output.textures_delta.clear();
        }
        let strip = super::super::page_layout::controls_height(&context, graph);
        assert!(strip > 0.0);
        assert_eq!(
            published_figure_area(&context, graph),
            Some(egui::vec2(size.x, size.y - strip)),
            "the layout strip stays reserved under the figure"
        );
        session.shutdown().unwrap();
    }

    /// #152: the right-click opens the menu **of the targeted object**. On a curve,
    /// Show Data, the organizing gestures, Delete and Properties… — without
    /// Add Text, Export or Reset Zoom; on the background, Add Text, Insert Object ▸,
    /// Export ▸ and Properties… — without Show Data, Reset Zoom or "Properties ▸".
    /// Reset Zoom is painted nowhere (#666): neither in the menu nor under the figure.
    #[test]
    fn right_click_on_the_figure_opens_the_curve_menu_or_the_background_menu() {
        use stokesforge_ui_testkit::{context as new_context, frame_of};
        let (session, graph) = plotted_graph();
        let state = AppState::new(session.handle(), "test.stf".into()).unwrap();
        let spec = stokesforge_core::compose::current_plot_spec(state.tree(), graph).unwrap();
        let series = stokesforge_plot::SeriesRef::new(0, 0);
        for on_curve in [true, false] {
            let context = new_context();
            context.all_styles_mut(|style| style.animation_time = 0.0);
            let view = std::cell::RefCell::new(GraphView::new());
            let actions = std::cell::RefCell::new(Vec::new());
            let paint = |events| {
                frame_of(&context, egui::vec2(1200.0, 900.0), events, |ui| {
                    graph_view_contents(
                        ui,
                        &mut view.borrow_mut(),
                        state.snapshot(),
                        graph,
                        &mut actions.borrow_mut(),
                    );
                })
            };
            paint(Vec::new());
            paint(Vec::new());
            // A pixel of the curve, or of the plot area outside any curve.
            let pos = {
                let view = view.borrow();
                let display = view.display_rect().unwrap();
                let mut found = None;
                'scan: for iy in 0..120 {
                    for ix in 0..160 {
                        let pos = display.min
                            + egui::vec2(
                                display.width() * ix as f32 / 160.0,
                                display.height() * iy as f32 / 120.0,
                            );
                        let hit = view.series_at(pos, &spec);
                        let area =
                            matches!(view.component_at(pos), Some(PlotComponent::PlotArea { .. }));
                        if area && (hit == Some(series)) == on_curve {
                            found = Some(pos);
                            break 'scan;
                        }
                    }
                }
                found.expect("a pixel of the targeted case")
            };
            paint(vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                paint(vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Secondary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }]);
            }
            let output = paint(Vec::new());
            let painted = |label: &str| {
                output.shapes.iter().any(|painted| match &painted.shape {
                    egui::Shape::Text(shape) => shape.galley.job.text == label,
                    _ => false,
                })
            };
            let resets = output
                .shapes
                .iter()
                .filter(|painted| match &painted.shape {
                    egui::Shape::Text(shape) => shape.galley.job.text == tr!("action-reset-zoom"),
                    _ => false,
                })
                .count();
            assert_eq!(
                resets, 0,
                "no Reset Zoom, neither in the right-click menu nor under the figure (#666)"
            );
            assert!(!painted(&tr!("menu-properties")), "no \"Properties ▸\"");
            assert!(painted(&tr!("action-properties")), "Properties… direct");
            if on_curve {
                assert_eq!(view.borrow().selected_series(), Some(series));
                for present in [
                    tr!("menu-analysis"),
                    tr!("action-show-graph-data"),
                    tr!("action-rename-series"),
                    tr!("action-move-series-up"),
                    tr!("action-hide-content"),
                    tr!("action-delete-content"),
                ] {
                    assert!(painted(&present), "{present} on a curve");
                }
                for absent in [
                    tr!("action-add-text"),
                    tr!("menu-export"),
                    tr!("action-copy-theme"),
                ] {
                    assert!(!painted(&absent), "{absent} makes no sense on a curve");
                }
                let at = find_text_center(&output.shapes, &tr!("action-show-graph-data"));
                click_at(&context, at, egui::Modifiers::NONE, |_, events| {
                    paint(events)
                });
                assert_eq!(
                    *actions.borrow(),
                    vec![Action::ShowSeriesData { graph, series }]
                );
            } else {
                for present in [
                    tr!("action-add-text"),
                    tr!("menu-insert-object"),
                    tr!("menu-export"),
                ] {
                    assert!(painted(&present), "{present} on the background");
                }
                assert!(
                    !painted(&tr!("action-show-graph-data")),
                    "Show Data only on a curve"
                );
                // #541: exactly Copy Theme, Paste Theme and Apply Theme… in
                // one section, between Insert Object ▸ and Layout ▸.
                let heights: Vec<f32> = [
                    tr!("menu-insert-object"),
                    tr!("action-copy-theme"),
                    tr!("action-paste-theme"),
                    tr!("action-apply-theme"),
                    tr!("menu-layout"),
                ]
                .iter()
                .map(|label| find_text_center(&output.shapes, label).y)
                .collect();
                assert!(
                    heights.windows(2).all(|pair| pair[0] < pair[1]),
                    "the theme section: {heights:?}"
                );
                assert!(
                    !painted(&tr!("action-save-theme-as")),
                    "Save Theme As… is in the Graph menu only"
                );
                let at = find_text_center(&output.shapes, &tr!("menu-insert-object"));
                click_at(&context, at, egui::Modifiers::NONE, |_, events| {
                    paint(events)
                });
                let output = paint(Vec::new());
                let at = find_text_center(&output.shapes, &tr!("tool-rectangle"));
                click_at(&context, at, egui::Modifiers::NONE, |_, events| {
                    paint(events)
                });
                paint(Vec::new());
                assert!(
                    actions
                        .borrow()
                        .iter()
                        .any(|action| matches!(action, Action::SetShape { .. })),
                    "the shape is placed at the clicked point: {:?}",
                    actions.borrow()
                );
            }
        }
        session.shutdown().unwrap();
    }

    /// Bring to front, send to back and deletion of a graphic object:
    /// one action each, and the selection follows the object to its new rank.
    #[test]
    fn object_order_and_deletion_go_through_its_single_menu() {
        let mut project = Project::new("Objects").unwrap();
        let root = project.root();
        let mut spec = PlotSpec::empty("Objects");
        for _ in 0..3 {
            spec.panels.get_mut(0).unwrap().shapes.push(ShapeSpec::new(
                ShapeKind::Rectangle,
                0.0,
                0.0,
                1.0,
                1.0,
            ));
        }
        let graph = project.add_graph(root, None, spec.clone()).unwrap();
        let _ = project.tree().clone();
        let object = ShapeRef { panel: 0, index: 1 };
        let context = egui::Context::default();
        context.set_fonts(stokesforge_render_egui::font_definitions());
        let mut actions = Vec::new();
        let mut requests = Vec::new();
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
                    VisibilityTarget::Shape(object),
                    &[],
                    &spec,
                    stokesforge_app_state::object_manager::Shown::BASE,
                    &mut actions,
                    &mut requests,
                );
            });
            output.textures_delta.clear();
            output
        };
        let first = paint(&context, Vec::new());
        let front = find_text_center(&first.shapes, &tr!("action-bring-to-front"));
        let back = find_text_center(&first.shapes, &tr!("action-send-to-back"));
        let delete = find_text_center(&first.shapes, &tr!("action-delete-content"));

        click_at(&context, front, egui::Modifiers::NONE, &mut paint);
        click_at(&context, back, egui::Modifiers::NONE, &mut paint);
        click_at(&context, delete, egui::Modifiers::NONE, &mut paint);
        assert_eq!(
            actions,
            vec![
                Action::ReorderShape {
                    graph,
                    target: object,
                    order: ShapeOrder::ToFront,
                },
                Action::ReorderShape {
                    graph,
                    target: object,
                    order: ShapeOrder::ToBack,
                },
                Action::RemovePlotObject {
                    graph,
                    target: VisibilityTarget::Shape(object),
                },
            ]
        );
        let followed: Vec<_> = requests
            .iter()
            .filter_map(|request| match request {
                ObjectManagerRequest::Select(VisibilityTarget::Shape(shape)) => Some(shape.index),
                _ => None,
            })
            .collect();
        assert_eq!(
            followed,
            vec![2, 0],
            "the selection follows the moved object"
        );
    }

    /// The rank the selection takes after "bring to front" (the last) and
    /// "send to back" (the first), checked button by button.
    #[test]
    fn the_selection_takes_the_rank_of_front_or_back() {
        let mut project = Project::new("Objects").unwrap();
        let root = project.root();
        let mut spec = PlotSpec::empty("Objects");
        for _ in 0..3 {
            spec.panels.get_mut(0).unwrap().shapes.push(ShapeSpec::new(
                ShapeKind::Ellipse,
                0.0,
                0.0,
                1.0,
                1.0,
            ));
        }
        let graph = project.add_graph(root, None, spec.clone()).unwrap();
        let object = ShapeRef { panel: 0, index: 1 };
        for (label, expected) in [
            (tr!("action-bring-to-front"), 2),
            (tr!("action-send-to-back"), 0),
        ] {
            let context = egui::Context::default();
            context.set_fonts(stokesforge_render_egui::font_definitions());
            let mut requests = Vec::new();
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
                        VisibilityTarget::Shape(object),
                        &[],
                        &spec,
                        stokesforge_app_state::object_manager::Shown::BASE,
                        &mut Vec::new(),
                        &mut requests,
                    );
                });
                output.textures_delta.clear();
                output
            };
            let first = paint(&context, Vec::new());
            let at = find_text_center(&first.shapes, &label);
            click_at(&context, at, egui::Modifiers::NONE, &mut paint);
            assert!(
                requests.iter().any(|request| matches!(
                    request,
                    ObjectManagerRequest::Select(VisibilityTarget::Shape(shape))
                        if *shape == ShapeRef { index: expected, ..object }
                )),
                "{label}"
            );
        }
    }

    /// While the Project Manager has the keyboard (#423), Delete does not remove
    /// the selected object of the graph in front. Witness: remove `owns_keyboard`
    /// from the `typing` test of `annotation_interactions`.
    #[test]
    fn a_focused_project_manager_keeps_delete() {
        use stokesforge_render_egui::AnnotationRef;
        let mut project = Project::new("Objects").unwrap();
        let root = project.root();
        let mut spec = PlotSpec::empty("Objects");
        spec.panels.get_mut(0).unwrap().annotations.push(
            stokesforge_render_egui::AnnotationSpec::new("Peak", 0.0, 0.0),
        );
        let graph = project.add_graph(root, None, spec.clone()).unwrap();
        let tree = project.tree().clone();
        let text = AnnotationRef { panel: 0, index: 0 };
        let delete = egui::Event::Key {
            key: egui::Key::Delete,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let run = |focused: bool| {
            let context = egui::Context::default();
            super::super::project_manager::set_focus_for_test(&context, focused);
            let mut view = GraphView::new();
            view.select_annotation(Some(text), &spec);
            let mut actions = Vec::new();
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 300.0),
                )),
                events: vec![delete.clone()],
                ..Default::default()
            };
            let mut output = context.run_ui(input, |ui| {
                annotation_interactions(ui, &mut view, &tree, graph, &mut actions, true);
            });
            output.textures_delta.clear();
            actions
        };
        assert!(run(true).is_empty(), "Delete belongs to the panel");
        assert_eq!(
            run(false).len(),
            1,
            "witness: without the panel focus it deletes"
        );
    }

    /// Delete removes the selected free text or object when no field
    /// has focus; during input, the key belongs to the field.
    #[test]
    fn delete_removes_the_selection_except_while_typing() {
        use stokesforge_render_egui::AnnotationRef;
        let mut project = Project::new("Objects").unwrap();
        let root = project.root();
        let mut spec = PlotSpec::empty("Objects");
        spec.panels.get_mut(0).unwrap().annotations.push(
            stokesforge_render_egui::AnnotationSpec::new("Peak", 0.0, 0.0),
        );
        spec.panels.get_mut(0).unwrap().shapes.push(ShapeSpec::new(
            ShapeKind::Line,
            0.0,
            0.0,
            1.0,
            1.0,
        ));
        let graph = project.add_graph(root, None, spec.clone()).unwrap();
        let tree = project.tree().clone();
        let text = AnnotationRef { panel: 0, index: 0 };
        let shape = ShapeRef { panel: 0, index: 0 };
        let delete = egui::Event::Key {
            key: egui::Key::Delete,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        // Two frames: the first sets (or not) the focus on a field, the
        // second sends Delete.
        let run = |view: &mut GraphView, typing: bool| {
            let context = egui::Context::default();
            let mut actions = Vec::new();
            let mut buffer = String::new();
            for events in [Vec::new(), vec![delete.clone()]] {
                let first = events.is_empty();
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(400.0, 300.0),
                    )),
                    events,
                    ..Default::default()
                };
                let mut output = context.run_ui(input, |ui| {
                    let field = ui.text_edit_singleline(&mut buffer);
                    if typing && first {
                        field.request_focus();
                    }
                    annotation_interactions(ui, view, &tree, graph, &mut actions, true);
                });
                output.textures_delta.clear();
            }
            actions
        };

        let mut view = GraphView::new();
        view.select_annotation(Some(text), &spec);
        assert!(
            run(&mut view, true).is_empty(),
            "Delete belongs to the field"
        );
        assert_eq!(view.selected_annotation(), Some(text));
        assert_eq!(
            run(&mut view, false),
            vec![Action::RemoveAnnotation {
                graph,
                target: text
            }]
        );
        assert_eq!(view.selected_annotation(), None);

        let mut view = GraphView::new();
        view.select_shape(Some(shape));
        assert!(
            run(&mut view, true).is_empty(),
            "Delete belongs to the field"
        );
        assert_eq!(
            run(&mut view, false),
            vec![Action::RemoveShape {
                graph,
                target: shape
            }]
        );
        assert_eq!(view.selected_shape(), None);

        // Witness: without a selection, Delete removes nothing.
        assert!(run(&mut GraphView::new(), false).is_empty());
    }

    /// #746: Delete on a selected title, axis title, legend or colour bar
    /// hides it and keeps its content; nothing once hidden, nothing while
    /// typing. Witnesses: the text arm sending `RemovePlotObject`; `visible`
    /// toggled instead of false; the `typing` guard removed.
    #[test]
    fn delete_hides_a_linked_text_and_keeps_its_content() {
        use stokesforge_app_state::object_manager::VisibilityTarget as T;
        use stokesforge_plot::{AxisSide, TextTarget};
        let mut project = Project::new("Objects").unwrap();
        let root = project.root();
        let mut spec = PlotSpec::empty("Objects");
        spec.title = "Headline".to_string();
        let panel = spec.panels.get_mut(0).unwrap();
        panel.axis_mut(AxisSide::Left).label = "Intensity".to_string();
        panel.color_bar = Some(stokesforge_plot::ColorBarSpec::default());
        let graph = project.add_graph(root, None, spec).unwrap();
        let session = Session::spawn(project, None).unwrap();
        let mut state = AppState::new(session.handle(), "test.stf".into()).unwrap();
        let spec = |state: &AppState| {
            stokesforge_core::compose::current_plot_spec(state.tree(), graph).unwrap()
        };
        let delete = egui::Event::Key {
            key: egui::Key::Delete,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let run = |state: &AppState, view: &mut GraphView, typing: bool| {
            let context = egui::Context::default();
            let mut actions = Vec::new();
            let mut buffer = String::new();
            for events in [Vec::new(), vec![delete.clone()]] {
                let first = events.is_empty();
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(400.0, 300.0),
                    )),
                    events,
                    ..Default::default()
                };
                let mut output = context.run_ui(input, |ui| {
                    let field = ui.text_edit_singleline(&mut buffer);
                    if typing && first {
                        field.request_focus();
                    }
                    annotation_interactions(ui, view, state.tree(), graph, &mut actions, true);
                });
                output.textures_delta.clear();
            }
            actions
        };
        for text in [
            TextTarget::Title,
            TextTarget::AxisTitle {
                panel: 0,
                side: AxisSide::Left,
            },
            TextTarget::Legend { panel: 0 },
            TextTarget::ColorBar { panel: 0 },
            // #756: the tick numbers too.
            TextTarget::TickLabels {
                panel: 0,
                side: AxisSide::Bottom,
            },
        ] {
            let mut view = GraphView::new();
            view.select_text(Some(text), &spec(&state));
            assert!(run(&state, &mut view, true).is_empty(), "{text:?}: typing");
            let actions = run(&state, &mut view, false);
            assert_eq!(
                actions,
                vec![Action::SetPlotVisibility {
                    graph,
                    target: T::Text(text),
                    visible: false,
                }],
                "{text:?}"
            );
            for action in actions {
                state.dispatch(action);
            }
            let hidden = spec(&state);
            assert_eq!(text.visible(&hidden), Some(false), "{text:?}");
            assert_eq!(hidden.title, "Headline");
            assert_eq!(hidden.panels[0].axis(AxisSide::Left).label, "Intensity");
            assert!(
                run(&state, &mut view, false).is_empty(),
                "{text:?}: already hidden"
            );
            state.dispatch(Action::Undo);
            assert_eq!(text.visible(&spec(&state)), Some(true), "{text:?}: undone");
            state.dispatch(Action::Redo);
        }
        session.shutdown().unwrap();
    }

    /// A set of texts and shapes moved on the figure reaches the history as
    /// ONE `SetFreeObjects` carrying every member (#705). Witness: the shapes
    /// dropped from the mapping: the action lists the texts only.
    #[test]
    fn a_moved_set_of_free_objects_becomes_one_set_free_objects_action() {
        use stokesforge_plot::{AnnotationRef, ShapeKind, ShapeRef};
        use stokesforge_render_egui::{AnnotationSpec, ShapeSpec};
        let graph = Project::new("Objects").unwrap().root();
        let text = AnnotationRef { panel: 0, index: 1 };
        let shape = ShapeRef { panel: 0, index: 0 };
        let moved_text = AnnotationSpec::new("Beta", 3.0, 4.0);
        let moved_shape = ShapeSpec::new(ShapeKind::Line, 1.0, 2.0, 3.0, 4.0);
        assert_eq!(
            moved_free_objects_action(
                graph,
                vec![(text, moved_text.clone())],
                vec![(shape, moved_shape.clone())],
            ),
            Action::SetFreeObjects {
                graph,
                annotations: vec![(text, Box::new(moved_text))],
                shapes: vec![(shape, Box::new(moved_shape))],
            }
        );
    }

    /// Delete with two texts selected on the figure is **one** action over the
    /// set, and nothing stays selected (#705). Witness: the `set.len() > 1`
    /// branch removed: a single `RemoveAnnotation` of the lead.
    #[test]
    fn delete_removes_every_selected_text_in_one_action() {
        use stokesforge_app_state::object_manager::VisibilityTarget as T;
        use stokesforge_plot::AnnotationRef;
        use stokesforge_render_egui::ObjectRef;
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
        let tree = project.tree().clone();
        let text = |index| AnnotationRef { panel: 0, index };
        let delete = egui::Event::Key {
            key: egui::Key::Delete,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let context = egui::Context::default();
        let mut view = GraphView::new();
        view.select_object_set(
            ObjectRef::Annotation(text(0)),
            &[ObjectRef::Annotation(text(2))],
            None,
            &spec,
        );
        let mut actions = Vec::new();
        for events in [Vec::new(), vec![delete]] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 300.0),
                )),
                events,
                ..Default::default()
            };
            let mut output = context.run_ui(input, |ui| {
                annotation_interactions(ui, &mut view, &tree, graph, &mut actions, true);
            });
            output.textures_delta.clear();
        }
        assert_eq!(
            actions,
            vec![Action::RemovePlotObjects {
                graph,
                targets: vec![T::Annotation(text(0)), T::Annotation(text(2))],
            }]
        );
        assert!(view.selected_object_set().is_empty());
    }

    /// #209: the shortcuts of a **group** selected in the graph (#197)
    /// — Delete, F2, Ctrl+↑/↓ — target the group, not its first series;
    /// Ctrl+↑/↓ asks for nothing when the group is already at the edge, and an
    /// input in progress keeps its keys. Layer "A, [B C]".
    #[test]
    fn shortcuts_of_a_selected_group_target_the_group() {
        use super::super::object_manager_ui::group_rename_pending;
        use stokesforge_app_state::object_manager::VisibilityTarget;
        use stokesforge_plot::{SeriesGroupRef, SeriesRef};

        let mut project = Project::new("Groups").unwrap();
        let root = project.root();
        let (x, y) = xy_columns(&mut project);
        let mut panel = PanelSpec::at(0, 0);
        panel.series.push(SeriesSpec::new_xy(x, y));
        panel.push_series_batch(vec![SeriesSpec::new_xy(x, y), SeriesSpec::new_xy(x, y)]);
        let spec = PlotSpec::empty("Groups").with_panels(panel);
        let group = SeriesGroupRef::new(0, spec.panels[0].group_ids()[0]);
        let graph = project.add_graph(root, None, spec.clone()).unwrap();
        let session = Session::spawn(project, None).unwrap();
        let snapshot = session.handle().snapshot().unwrap();

        let key = |key: egui::Key, modifiers: egui::Modifiers| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        // Two frames: the first paints the graph (and sets or not the focus
        // on a field), the second sends the key. Returns the actions and the
        // context, which keeps the name editor if any.
        let run = |view: &mut GraphView, event: egui::Event, typing: bool| {
            let context = egui::Context::default();
            context.set_fonts(stokesforge_render_egui::font_definitions());
            let mut actions = Vec::new();
            let mut buffer = String::new();
            for events in [Vec::new(), vec![event.clone()]] {
                let first = events.is_empty();
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(900.0, 700.0),
                    )),
                    events,
                    ..Default::default()
                };
                let mut output = context.run_ui(input, |ui| {
                    let field = ui.text_edit_singleline(&mut buffer);
                    if typing && first {
                        field.request_focus();
                    }
                    graph_view_contents(ui, view, &snapshot, graph, &mut actions);
                });
                output.textures_delta.clear();
            }
            (actions, context)
        };
        let group_view = || {
            let mut view = GraphView::new();
            view.select_series_group(Some(group), &spec);
            assert_eq!(view.selected_group(), Some(group));
            view
        };

        let delete = key(egui::Key::Delete, egui::Modifiers::NONE);
        assert_eq!(
            run(&mut group_view(), delete.clone(), false).0,
            vec![Action::RemovePlotObject {
                graph,
                target: VisibilityTarget::SeriesGroup(group),
            }]
        );
        // Witness: the same key on the first series alone targets only it.
        let mut view = GraphView::new();
        view.select_series(Some(SeriesRef::new(0, 1)), &spec);
        assert_eq!(
            run(&mut view, delete.clone(), false).0,
            vec![Action::RemovePlotObject {
                graph,
                target: VisibilityTarget::Series(SeriesRef::new(0, 1)),
            }]
        );
        assert!(
            run(&mut group_view(), delete, true).0.is_empty(),
            "Delete belongs to the field"
        );

        assert_eq!(
            run(
                &mut group_view(),
                key(egui::Key::ArrowUp, egui::Modifiers::CTRL),
                false
            )
            .0,
            vec![Action::MoveSeriesGroup {
                graph,
                group,
                up: true
            }]
        );
        assert!(
            run(
                &mut group_view(),
                key(egui::Key::ArrowDown, egui::Modifiers::CTRL),
                false
            )
            .0
            .is_empty(),
            "the group is already at the bottom"
        );

        let mut f2_view = group_view();
        let (actions, context) = run(
            &mut f2_view,
            key(egui::Key::F2, egui::Modifiers::NONE),
            false,
        );
        assert!(actions.is_empty(), "F2 does not act on the model");
        // #206: the editor opens in the graph, not in the tree.
        assert!(!group_rename_pending(&context, graph, group));
        let editor = super::super::graph_text_edit::text_editor(&context, &f2_view)
            .expect("F2 opens the name editor in the graph");
        assert_eq!(
            editor.target,
            super::super::graph_text_edit::TextEditTarget::GroupName(group)
        );
        // Witness: F2 on a single series does not rename its group.
        let mut view = GraphView::new();
        view.select_series(Some(SeriesRef::new(0, 1)), &spec);
        let (_, context) = run(&mut view, key(egui::Key::F2, egui::Modifiers::NONE), false);
        assert!(!group_rename_pending(&context, graph, group));
        assert!(super::super::graph_text_edit::text_editor(&context, &view)
            .is_some_and(|editor| editor.target
                != super::super::graph_text_edit::TextEditTarget::GroupName(group)));
        session.shutdown().unwrap();
    }

    // -- Published bounds and grayed fields (#170, point 1; #221) -------------

    /// A graph with one curve (x on the abscissa, y = 1, 2, 3…) whose layer `adjust`
    /// tunes, painted for three frames; returns what is needed to read the published
    /// bounds and the geometry of the last figure.
    fn painted_graph(
        xs: &[f64],
        adjust: impl FnOnce(&mut PanelSpec),
    ) -> (Session, NodeId, egui::Context, GraphView) {
        let mut project = Project::new("Bounds").unwrap();
        let root = project.root();
        let book = project.add_empty_workbook(root, None).unwrap();
        let sheet = project.add_worksheet(book, None).unwrap();
        let ys: Vec<f64> = (1..=xs.len()).map(|n| n as f64).collect();
        let x = project
            .add_column(sheet, None, None, stokesforge_core::Column::from_f64(xs))
            .unwrap();
        let y = project
            .add_column(sheet, None, None, stokesforge_core::Column::from_f64(&ys))
            .unwrap();
        let mut panel = PanelSpec::at(0, 0);
        panel.series.push(SeriesSpec::new_xy(x, y));
        adjust(&mut panel);
        let graph = project
            .add_graph(root, None, PlotSpec::empty("Bounds").with_panels(panel))
            .unwrap();
        let session = Session::spawn(project, None).unwrap();
        let snapshot = session.handle().snapshot().unwrap();
        let context = egui::Context::default();
        context.set_fonts(stokesforge_render_egui::font_definitions());
        let mut view = GraphView::new();
        let contents =
            egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(560.0, 540.0));
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1400.0, 1200.0),
                )),
                ..Default::default()
            };
            let mut output = context.run_ui(input, |ui| {
                let mut content_ui = ui.new_child(egui::UiBuilder::new().max_rect(contents));
                content_ui.set_clip_rect(contents);
                graph_view_contents(
                    &mut content_ui,
                    &mut view,
                    &snapshot,
                    graph,
                    &mut Vec::new(),
                );
            });
            output.textures_delta.clear();
        }
        (session, graph, context, view)
    }

    /// #170, point 1: the bounds that the properties window shows grayed out
    /// are those of the draw (`DrawnPanel`), published **in ascending order**
    /// even when the axis is inverted (the draw then returns them descending).
    #[test]
    fn published_bounds_are_those_of_the_draw_in_ascending_order() {
        let (session, graph, context, view) =
            painted_graph(&[0.0, 1.0, 2.0], |panel| panel.bottom.inverted = true);
        let drawn = &view.last_drawn().unwrap().panels[0];
        assert!(
            drawn.x_range.0 > drawn.x_range.1,
            "precondition: the inverted axis is drawn backwards, {:?}",
            drawn.x_range
        );
        let published = published_axis_bounds(&context, graph, 0).expect("published bounds");
        assert_eq!(
            published.bottom,
            Some((drawn.x_range.1, drawn.x_range.0)),
            "ascending despite the inversion"
        );
        assert_eq!(
            published.left,
            Some((
                drawn.y_range.0.min(drawn.y_range.1),
                drawn.y_range.0.max(drawn.y_range.1)
            ))
        );
        assert_eq!(published_axis_bounds(&context, graph, 7), None);
        session.shutdown().unwrap();
    }

    /// #170, point 1 (#344): the bounds a logarithmic axis from 1 to 1000
    /// publishes for the properties window are the values, not their
    /// logarithms. The fields that show them under Auto, and the grayed Auto
    /// button, are tested in `stokesforge-graph-properties`, from a literal
    /// `PanelBounds`.
    #[test]
    fn a_logarithmic_axis_publishes_its_bounds_as_values_not_logarithms() {
        let (session, graph, context, _view) = painted_graph(&[1.0, 10.0, 1000.0], |panel| {
            panel.bottom.scale = stokesforge_plot::AxisScale::Log;
        });
        let published = published_axis_bounds(&context, graph, 0).expect("published for layer 0");
        let (low, high) = published.bottom.expect("the bottom axis has bounds");
        assert!(
            (high - 1000.0).abs() < 1.0,
            "the upper bound is 1000, not its logarithm: {high}"
        );
        assert!(low > 0.0 && low <= 1.0, "the lower bound is a value: {low}");
        session.shutdown().unwrap();
    }

    /// #504, #722: columns held over a window that is covered bring it to the top
    /// once the delay is up, and the pointer leaving restarts the timer.
    /// Witness: `since` never stored (remove the `Slot::set` of
    /// `spring_load_raise`): the delay never elapses and the window stays behind.
    #[test]
    fn columns_held_over_a_covered_window_raise_it_once_and_leaving_restarts_the_timer() {
        let ctx = stokesforge_ui_testkit::context();
        let behind = egui::Id::new("behind");
        let front = egui::Id::new("front");
        let behind_layer =
            egui::LayerId::new(super::super::window_chrome::FLOATING_WINDOW_ORDER, behind);
        let pass = |time: f64, over: bool| {
            let input = egui::RawInput {
                time: Some(time),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let order = super::super::window_chrome::FLOATING_WINDOW_ORDER;
                egui::Area::new(behind).order(order).show(ui.ctx(), |ui| {
                    spring_load_raise(ui, over);
                    ui.label("behind");
                });
                egui::Area::new(front).order(order).show(ui.ctx(), |ui| {
                    ui.label("front");
                });
            });
            output.textures_delta.clear();
            ctx.top_layer_id() == Some(behind_layer)
        };
        // The delay is 1 s: the timer runs from the first pass over the covered window.
        assert!(
            !pass(0.0, false),
            "both windows exist, the front one on top"
        );
        assert!(!pass(0.1, true), "the timer starts");
        assert!(!pass(0.9, true), "not before the delay");
        assert!(
            !pass(0.95, false),
            "the pointer leaves: the timer is cleared"
        );
        assert!(!pass(1.0, true), "back: the timer starts again");
        assert!(!pass(1.95, true), "0.95 s since coming back: not yet");
        assert!(
            pass(2.0, true),
            "the delay is up: the window comes to the top"
        );
    }

    /// The properties window of a rectangle drawn on a plot, driven by pointer
    /// events, the actions of each frame applied by the application's own
    /// dispatch.
    struct PropertiesBench {
        session: Session,
        app: crate::app::StokesForgeApp,
        context: egui::Context,
        view: GraphView,
        graph: NodeId,
    }

    const OBJECT: ShapeRef = ShapeRef { panel: 0, index: 0 };

    impl PropertiesBench {
        fn open() -> Self {
            let mut project = Project::new("Graph").unwrap();
            let root = project.root();
            let book = project.add_workbook(root, Some("Book1")).unwrap();
            let sheet = project.tree().children(book).unwrap()[0];
            let values: Vec<f64> = (0..=100).map(f64::from).collect();
            let mut add = |name: &str| {
                let column = stokesforge_core::Column::from_f64(&values);
                project.add_column(sheet, None, Some(name), column).unwrap()
            };
            let (x, y) = (add("X"), add("Y"));
            let mut panel = PanelSpec::at(0, 0);
            panel.series.push(SeriesSpec::new_xy(x, y));
            panel.shapes.push(ShapeSpec::new(
                ShapeKind::Rectangle,
                25.0,
                30.0,
                60.0,
                70.0,
            ));
            let graph = project
                .add_graph(root, None, PlotSpec::empty("Figure").with_panels(panel))
                .unwrap();
            let session = Session::spawn(project, None).unwrap();
            let state = AppState::new(session.handle(), "test.stf".into()).unwrap();
            let context = stokesforge_ui_testkit::context();
            context.all_styles_mut(|style| style.animation_time = 0.0);
            let mut bench = Self {
                session,
                app: crate::app::StokesForgeApp::new(state),
                context,
                view: GraphView::new(),
                graph,
            };
            bench.settle();
            let spec =
                stokesforge_core::compose::current_plot_spec(bench.app.state.tree(), graph).unwrap();
            open_shape_properties(&bench.context, &mut bench.view, &spec, OBJECT);
            bench.settle();
            bench
        }

        fn frame(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
            let mut actions = Vec::new();
            let (state, view, graph) = (&self.app.state, &mut self.view, self.graph);
            let output = stokesforge_ui_testkit::frame_of(
                &self.context,
                egui::vec2(1200.0, 900.0),
                events,
                |ui| graph_view_contents(ui, view, state.snapshot(), graph, &mut actions),
            );
            self.app.dispatch_actions(&self.context, actions);
            output
        }

        fn settle(&mut self) -> egui::FullOutput {
            self.frame(Vec::new());
            self.frame(Vec::new());
            self.frame(Vec::new())
        }

        /// A click; returns the frame that follows the release.
        fn click(&mut self, at: egui::Pos2) -> egui::FullOutput {
            self.frame(vec![egui::Event::PointerMoved(at)]);
            for pressed in [true, false] {
                self.frame(vec![egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }]);
            }
            self.frame(Vec::new())
        }

        fn click_on(&mut self, label: &str) -> egui::FullOutput {
            let output = self.settle();
            let at = find_text_center(&output.shapes, label);
            self.click(at)
        }

        /// The field right of the label of `coordinate`.
        fn click_field(&mut self, coordinate: &str) {
            let output = self.settle();
            let label = find_text_center(
                &output.shapes,
                &tr!("object-coordinate", coordinate = coordinate),
            );
            self.click(label + egui::vec2(50.0, 0.0));
        }

        /// Replaces the text of the focused field, without validating it.
        fn type_over(&mut self, text: &str) {
            self.frame(vec![egui::Event::Key {
                key: egui::Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            }]);
            self.frame(vec![egui::Event::Text(text.into())]);
        }

        fn shape(&self) -> ShapeSpec {
            let spec = stokesforge_core::compose::current_plot_spec(self.app.state.tree(), self.graph)
                .unwrap();
            OBJECT.get(&spec).unwrap().clone()
        }

        fn drawn(&self) -> [(f64, f64); 2] {
            let shape = self.view.drawn_shape(OBJECT).unwrap();
            [
                (f64::from(shape.p1.0), f64::from(shape.p1.1)),
                (f64::from(shape.p2.0), f64::from(shape.p2.1)),
            ]
        }
    }

    fn assert_same_place(before: [(f64, f64); 2], after: [(f64, f64); 2]) {
        for (a, b) in before.into_iter().zip(after) {
            assert!(
                (a.0 - b.0).abs() <= 1.0 && (a.1 - b.1).abs() <= 1.0,
                "the shape moved: {before:?} -> {after:?}"
            );
        }
    }

    /// Each of the four numbers of the shape is written in the window.
    fn assert_fields_show(output: &egui::FullOutput, shape: &ShapeSpec) {
        for value in [shape.x1, shape.y1, shape.x2, shape.y2] {
            find_text_center(
                &output.shapes,
                &stokesforge_core::number_format::format_grid(value),
            );
        }
    }

    /// #775: "Move with Data" ticked while X1 has the focus converts the four
    /// numbers, both ways, and nothing moves. Witness: conversion applied before
    /// the fields: X1 keeps its number of the other unit and the shape jumps.
    #[test]
    fn move_with_data_with_x1_focused_converts_every_field_and_moves_nothing() {
        let mut bench = PropertiesBench::open();
        let placed = bench.drawn();
        for (focus_x1, fixed) in [(false, true), (true, false), (true, true)] {
            if focus_x1 {
                bench.click_field("X1");
            }
            assert!(bench.context.text_edit_focused(), "a field has the focus");
            let output = bench.click_on(&tr!("action-move-with-data"));
            let shape = bench.shape();
            assert_eq!(shape.frame_corner.is_some(), fixed);
            assert_fields_show(&output, &shape);
            bench.settle();
            assert_eq!(bench.shape(), shape, "nothing written back later");
            assert_same_place(placed, bench.drawn());
        }
        bench.session.shutdown().unwrap();
    }

    /// #775: a number typed in X1 and not validated counts: it is committed in
    /// the unit it was typed in, then converted. Witness: conversion applied
    /// before the fields: the typed number is read as points.
    #[test]
    fn a_number_typed_and_not_validated_is_committed_before_the_conversion() {
        let mut bench = PropertiesBench::open();
        bench.click_field("X1");
        bench.type_over("40");
        bench.click_on(&tr!("action-move-with-data"));
        bench.settle();
        assert!(bench.shape().frame_corner.is_some());
        let fixed = bench.drawn();
        bench.click_on(&tr!("action-move-with-data"));
        bench.settle();
        let shape = bench.shape();
        assert_eq!(shape.frame_corner, None);
        assert!((shape.x1 - 40.0).abs() < 0.5, "x1 = {}", shape.x1);
        assert!((shape.x2 - 60.0).abs() < 0.5, "x2 = {}", shape.x2);
        assert_same_place(fixed, bench.drawn());
        bench.session.shutdown().unwrap();
    }

    /// #775: Cancel gives back the object of the opening, after a typed number
    /// (validated or not) and after the tick.
    #[test]
    fn cancel_of_the_shape_properties_restores_the_object() {
        let mut failed = Vec::new();
        for case in ["typed", "validated", "ticked"] {
            let mut bench = PropertiesBench::open();
            let opened = bench.shape();
            if case == "ticked" {
                bench.click_on(&tr!("action-move-with-data"));
            } else {
                bench.click_field("X1");
                bench.type_over("40");
                if case == "validated" {
                    bench.frame(vec![stokesforge_ui_testkit::key(egui::Key::Enter)]);
                }
            }
            if case != "typed" {
                bench.settle();
                assert_ne!(bench.shape(), opened, "witness: applied live ({case})");
            }
            bench.click_on(&tr!("dialog-cancel"));
            bench.settle();
            let id = bench.view.id().with("shape_properties");
            assert!(Slot::<ShapePropertiesKey>::get(&bench.context, id).is_none());
            if bench.shape() != opened {
                failed.push(case);
            }
            bench.session.shutdown().unwrap();
        }
        assert!(failed.is_empty(), "not restored: {failed:?}");
    }
}
