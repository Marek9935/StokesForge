//! In-place editors of a graph: the free text (issue #35, with its
//! color / size / rotation bar), the title and the legend name of a series
//! (issue #53), and the formatting requested by the format bar for the
//! field being edited (`pending_format_*`, `apply_pending_*`, #77/#78).
//!
//! Moved out of `app.rs` as is (#121).
//!
//! In-place editing and dragging do not touch the model while they
//! last: the preview lives in the view (`GraphView::set_annotation_preview`),
//! like the zoom, and validation sends **one** `Action::SetAnnotation` —
//! one history entry, Escape throws the preview away. The editor state is
//! stored in egui's memory under the view's identifier: the same
//! implementation serves the floating window and the detached window, without
//! passing anything through `AppState`.

use eframe::egui;
use stokesforge_core::{NodeId, Tree};
use stokesforge_render_egui::{GraphView, TextTarget};

use stokesforge_app_state::quantities;
use stokesforge_app_state::state::{series_legend_label, Action};
use stokesforge_app_state::tr;
use stokesforge_widgets::color_picker::{ColorUsage, PickerEnv};
use stokesforge_widgets::number_field::number_field;

use crate::toolbar::saved_colors;
use stokesforge_app_state::text_format::TextFormat;
use stokesforge_ui_memory::{Key, Slot};
use stokesforge_widgets::color_picker::SavedColorRequest;
use stokesforge_widgets::inplace_edit;

/// The in-place editor of a free text, open on a view.
#[derive(Debug, Clone)]
pub(super) struct AnnotationEditor {
    pub(super) target: stokesforge_render_egui::AnnotationRef,
    pub(super) draft: stokesforge_render_egui::AnnotationSpec,
    /// The text as it is in the model; `None` for a new text.
    pub(super) original: Option<stokesforge_render_egui::AnnotationSpec>,
    /// Give the field focus on the next frame (opening).
    pub(super) focus: bool,
    /// The last center and size (screen) of the straight text rendered:
    /// an emptied text is no longer plotted, but the field must stay where it is.
    pub(super) anchor: Option<(egui::Pos2, egui::Vec2)>,
}

/// A title or a legend entry targeted by the right click (issue #53).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ContextText {
    /// A title, an axis title or the whole legend.
    Title(TextTarget),
    /// The line of series `curve` in the legend of layer `legend`, which is
    /// the curve's own layer or the one under its axis layer (#771).
    LegendEntry {
        legend: usize,
        curve: stokesforge_plot::SeriesRef,
    },
}

/// What the in-place editor of a title modifies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum TextEditTarget {
    /// The entered text of a title.
    Title(TextTarget),
    /// The name, in the legend, of a series. `legend` is the layer whose
    /// drawn legend the text settings act on (#771).
    LegendEntry {
        legend: usize,
        curve: stokesforge_plot::SeriesRef,
    },
    /// The name of a series group (#206).
    GroupName(stokesforge_plot::SeriesGroupRef),
}

/// The in-place editor of a title or a legend name (issue #53): a
/// field placed over the text. Enter or a click elsewhere validates, Escape cancels —
/// like the free text editor, without a settings bar (color and
/// size of a title are set in the graph properties).
#[derive(Debug, Clone)]
pub(super) struct TextEditor {
    pub(super) target: TextEditTarget,
    pub(super) buffer: String,
    /// The text as it was at opening: validating without having changed it
    /// sends nothing (and does not freeze a name derived from the column).
    original: String,
    /// Give the field focus on the next frame (opening).
    focus: bool,
    /// Center and size (screen) of the text plotted at opening.
    anchor: (egui::Pos2, egui::Vec2),
    /// The other curves of a merged legend line (#775), renamed with the one
    /// of [`TextEditTarget::LegendEntry`].
    also: Vec<stokesforge_plot::SeriesRef>,
}

// The keys of the egui memory this module owns (#721): private types, so no other
// module can name the entries; the other modules go through the `pub(super)`
// functions below.

/// The title / legend name editor open on a view.
struct TextEditorKey;
impl Key for TextEditorKey {
    type Value = TextEditor;
}

/// The free text editor open on a view.
struct AnnotationEditorKey;
impl Key for AnnotationEditorKey {
    type Value = AnnotationEditor;
}

/// The formatting requested by the bar, waiting for the field being edited. The
/// value is an `Option`: a pending `None` is taken and removed like a format.
struct PendingFormatKey;
impl Key for PendingFormatKey {
    type Value = Option<TextFormat>;
}

/// The orange message about a face the font lacks, said once the command of
/// the Bold or Italic click is done (#584).
struct PendingFaceWarningKey;
impl Key for PendingFaceWarningKey {
    type Value = String;
}

/// The font requested by the bar for the free text being edited: it
/// applies to the editor's draft, not to the content (issue #78).
struct PendingZoneFontKey;
impl Key for PendingZoneFontKey {
    type Value = Option<String>;
}

fn pending_format_id() -> egui::Id {
    egui::Id::new("stokesforge_pending_text_format")
}

fn pending_face_warning_id() -> egui::Id {
    egui::Id::new("stokesforge_pending_face_warning")
}

fn pending_zone_font_id() -> egui::Id {
    egui::Id::new("stokesforge_pending_zone_font")
}

/// Asks the field being edited to apply `format` at its next paint (a click on
/// the format bar with an editor open; with none open it waits for the next one).
pub(super) fn post_pending_format(ctx: &egui::Context, format: TextFormat) {
    Slot::<PendingFormatKey>::set(ctx, pending_format_id(), Some(format));
}

/// The format waiting for the field, read and removed.
fn take_pending_format(ctx: &egui::Context) -> Option<TextFormat> {
    Slot::<PendingFormatKey>::take(ctx, pending_format_id()).flatten()
}

/// Asks the free text editor to take `name` as the font of its draft.
pub(super) fn post_pending_zone_font(ctx: &egui::Context, name: String) {
    Slot::<PendingZoneFontKey>::set(ctx, pending_zone_font_id(), Some(name));
}

/// Keeps the orange message of a click on Bold or Italic for after its command.
pub(super) fn post_face_warning(ctx: &egui::Context, text: String) {
    Slot::<PendingFaceWarningKey>::set(ctx, pending_face_warning_id(), text);
}

/// The message kept by [`post_face_warning`], read and removed.
pub(super) fn take_face_warning(ctx: &egui::Context) -> Option<String> {
    Slot::<PendingFaceWarningKey>::take(ctx, pending_face_warning_id())
}

/// The editor of a title or legend name open on `view`, if any.
pub(super) fn text_editor(ctx: &egui::Context, view: &GraphView) -> Option<TextEditor> {
    Slot::<TextEditorKey>::get(ctx, text_editor_id(view))
}

/// The free text editor open on `view`, if any.
pub(super) fn annotation_editor(ctx: &egui::Context, view: &GraphView) -> Option<AnnotationEditor> {
    Slot::<AnnotationEditorKey>::get(ctx, annotation_editor_id(view))
}

/// Is a text being typed on `view`, a title, a legend name or a free text?
pub(super) fn is_editing_text(ctx: &egui::Context, view: &GraphView) -> bool {
    text_editor(ctx, view).is_some() || annotation_editor(ctx, view).is_some()
}

/// Runs `change` on the free text editor open on `view`; nothing when none is open.
pub(super) fn update_annotation_editor(
    ctx: &egui::Context,
    view: &GraphView,
    change: impl FnOnce(&mut AnnotationEditor),
) {
    if let Some(mut editor) = annotation_editor(ctx, view) {
        change(&mut editor);
        Slot::<AnnotationEditorKey>::set(ctx, annotation_editor_id(view), editor);
    }
}

/// Forgets every open editor and every pending format or font, of every view:
/// they must not outlive the project they targeted.
pub(super) fn forget_text_editing(ctx: &egui::Context) {
    Slot::<TextEditorKey>::remove_all(ctx);
    Slot::<AnnotationEditorKey>::remove_all(ctx);
    Slot::<PendingFormatKey>::remove(ctx, pending_format_id());
    Slot::<PendingZoneFontKey>::remove(ctx, pending_zone_font_id());
}

/// Test setup: the buffer of the editor open on `view`, as if it were typed.
#[cfg(test)]
pub(super) fn type_in_text_editor(ctx: &egui::Context, view: &GraphView, text: &str) {
    let mut editor = text_editor(ctx, view).expect("a text editor is open");
    editor.buffer = text.to_owned();
    Slot::<TextEditorKey>::set(ctx, text_editor_id(view), editor);
}

/// Test setup: opens `editor` as the free text editor of `view`.
#[cfg(test)]
pub(super) fn set_annotation_editor(
    ctx: &egui::Context,
    view: &GraphView,
    editor: AnnotationEditor,
) {
    Slot::<AnnotationEditorKey>::set(ctx, annotation_editor_id(view), editor);
}

/// Test setup: closes the free text editor of `view` without validating it.
#[cfg(test)]
pub(super) fn close_annotation_editor(ctx: &egui::Context, view: &GraphView) {
    Slot::<AnnotationEditorKey>::remove(ctx, annotation_editor_id(view));
}

/// Test read: is a title editor open on the view whose identifier is `view_id`
/// (the view itself may be gone, as after a new project)?
#[cfg(test)]
pub(super) fn text_editor_is_open_on(ctx: &egui::Context, view_id: egui::Id) -> bool {
    Slot::<TextEditorKey>::get(ctx, text_editor_id_of(view_id)).is_some()
}

/// Test read: the pending format, without taking it.
#[cfg(test)]
pub(super) fn peek_pending_format(ctx: &egui::Context) -> Option<Option<TextFormat>> {
    Slot::<PendingFormatKey>::get(ctx, pending_format_id())
}

/// Test read: the pending zone font, without taking it.
#[cfg(test)]
pub(super) fn peek_pending_zone_font(ctx: &egui::Context) -> Option<Option<String>> {
    Slot::<PendingZoneFontKey>::get(ctx, pending_zone_font_id())
}

/// Sets on `font` the font requested by the format bar, if there is one.
fn apply_pending_zone_font(ctx: &egui::Context, font: &mut String) {
    if let Some(Some(name)) = Slot::<PendingZoneFontKey>::take(ctx, pending_zone_font_id()) {
        *font = name;
    }
}

/// The selection a click on the format bar applies to in field `field`, in
/// characters, clamped to `length`: egui shrinks the selection of a field
/// painted without focus (#242), so we take the one the field had while it had
/// it. One read for [`apply_pending_format`] and for the check of the click
/// (`format_text`, #584).
pub(super) fn field_selection(
    ctx: &egui::Context,
    field: egui::Id,
    length: usize,
) -> std::ops::Range<usize> {
    let kept = Slot::<SelectionKeptKey>::get(ctx, field.with("selection_kept"));
    let selection = kept.map(|SelectionKept(range)| range).unwrap_or_else(|| {
        egui::TextEdit::load_state(ctx, field)
            .and_then(|state| state.cursor.char_range())
            .map_or(length..length, |range| {
                let [start, end] = range.sorted_cursors();
                start.index.0..end.index.0
            })
    });
    selection.start.min(length)..selection.end.min(length)
}

/// Applies the formatting requested by the format bar to `buffer`, according to
/// the selection that field `field` kept (egui keeps it when the
/// field loses focus on the click on the bar), then gives the field focus back with
/// the selection inside the tags.
fn apply_pending_format(ctx: &egui::Context, field: egui::Id, buffer: &mut String) {
    use egui::text::{CCursor, CCursorRange};
    // The font list of the bar (#554) hands the focus back after a pick or an
    // Escape: with the selection the field kept, since egui shrank the one of
    // a field painted without focus (#242) and a plain focus request would keep
    // the shrunk one.
    // A click on the bar applies its format in the frame of the click itself,
    // and the field, painted after, drops the focus it was just given because
    // that click is "elsewhere" for it (#587): ask again in the next frame.
    let again = Slot::<RefocusKey>::take(ctx, field.with("refocus")).is_some();
    if crate::toolbar::return_focus_asked(ctx, field) || again {
        let kept = Slot::<SelectionKeptKey>::get(ctx, field.with("selection_kept"));
        if let Some(SelectionKept(range)) = kept {
            let length = buffer.chars().count();
            let mut state = egui::TextEdit::load_state(ctx, field).unwrap_or_default();
            state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(range.start.min(length)),
                CCursor::new(range.end.min(length)),
            )));
            state.store(ctx, field);
        }
        ctx.memory_mut(|memory| memory.request_focus(field));
    }
    let Some(format) = take_pending_format(ctx) else {
        return;
    };
    let mut state = egui::TextEdit::load_state(ctx, field).unwrap_or_default();
    let length = buffer.chars().count();
    let selection = field_selection(ctx, field, length);
    let done = stokesforge_app_state::text_format::apply(buffer, selection, &format);
    *buffer = done.text;
    state.cursor.set_char_range(Some(CCursorRange::two(
        CCursor::new(done.selection.start),
        CCursor::new(done.selection.end),
    )));
    state.store(ctx, field);
    Slot::<SelectionKeptKey>::set(
        ctx,
        field.with("selection_kept"),
        SelectionKept(done.selection.clone()),
    );
    ctx.memory_mut(|memory| memory.request_focus(field));
    Slot::<RefocusKey>::set(ctx, field.with("refocus"), Refocus);
    ctx.request_repaint();
}

/// Set by [`apply_pending_format`]: the field takes the focus again in the next
/// frame, once the click on the bar is no longer "elsewhere" for it.
#[derive(Clone, Default)]
struct Refocus;

struct RefocusKey;
impl Key for RefocusKey {
    type Value = Refocus;
}

/// The last selection of the field when it had focus, in characters.
#[derive(Clone)]
struct SelectionKept(std::ops::Range<usize>);

struct SelectionKeptKey;
impl Key for SelectionKeptKey {
    type Value = SelectionKept;
}

/// Keeps the selection of field `field` if it has focus this frame, so
/// that the next click on the format bar finds it again (see
/// [`apply_pending_format`]).
fn keep_selection(ctx: &egui::Context, field: egui::Id) {
    if !ctx.memory(|memory| memory.has_focus(field)) {
        return;
    }
    let Some(range) = egui::TextEdit::load_state(ctx, field).and_then(|s| s.cursor.char_range())
    else {
        return;
    };
    let [start, end] = range.sorted_cursors();
    Slot::<SelectionKeptKey>::set(
        ctx,
        field.with("selection_kept"),
        SelectionKept(start.index.0..end.index.0),
    );
}

pub(super) fn text_editor_id(view: &GraphView) -> egui::Id {
    text_editor_id_of(view.id())
}

fn text_editor_id_of(view_id: egui::Id) -> egui::Id {
    view_id.with("text_editor")
}

/// Opens the editor on the text of a title; no effect if the title is
/// not plotted or no longer exists (the legend has no text of its own).
pub(super) fn open_text_editor(
    ctx: &egui::Context,
    view: &GraphView,
    tree: &Tree,
    graph: NodeId,
    target: TextTarget,
) {
    let Some(original) = stokesforge_core::compose::current_plot_spec(tree, graph)
        .and_then(|spec| target.text(&spec))
    else {
        return;
    };
    let Some((center, size, _)) = view.text_screen_box(target) else {
        return;
    };
    start_text_editor(
        ctx,
        view,
        TextEditTarget::Title(target),
        original,
        (center, size),
    );
}

/// Opens the editor on the name, in the legend, of a series.
pub(super) fn open_legend_entry_editor(
    ctx: &egui::Context,
    view: &GraphView,
    tree: &Tree,
    graph: NodeId,
    legend: usize,
    curve: stokesforge_plot::SeriesRef,
) {
    let Some(spec) = stokesforge_core::compose::current_plot_spec(tree, graph) else {
        return;
    };
    let Some(spec_series) = spec.series_at(curve) else {
        return;
    };
    let Some(anchor) = view.legend_entry_screen_box(legend, curve) else {
        return;
    };
    // The template of the legend that shows the line, as the drawing reads it.
    let original = series_legend_label(tree, spec_series, spec.legend_text_of(curve.panel));
    // A line merged by a whole-figure legend renames all its curves (#775).
    let mut also = view.legend_line_curves(legend, curve);
    also.retain(|&other| other != curve);
    start_text_editor(
        ctx,
        view,
        TextEditTarget::LegendEntry { legend, curve },
        original,
        anchor,
    );
    if let Some(mut editor) = Slot::<TextEditorKey>::get(ctx, text_editor_id(view)) {
        editor.also = also;
        Slot::<TextEditorKey>::set(ctx, text_editor_id(view), editor);
    }
}

pub(super) fn open_series_name_editor(
    ctx: &egui::Context,
    view: &GraphView,
    tree: &Tree,
    graph: NodeId,
    series: stokesforge_plot::SeriesRef,
) {
    let Some(spec) = stokesforge_core::compose::current_plot_spec(tree, graph) else {
        return;
    };
    let Some(value) = spec.series_at(series) else {
        return;
    };
    // The legend that draws the line; with none, that of the curve's layer.
    let legend = view.legend_listing(series).unwrap_or(series.panel);
    let anchor = view.legend_entry_screen_box(legend, series).unwrap_or((
        view.display_rect()
            .map_or(ctx.content_rect().center(), |r| r.center()),
        egui::vec2(180.0, 24.0),
    ));
    start_text_editor(
        ctx,
        view,
        TextEditTarget::LegendEntry {
            legend,
            curve: series,
        },
        series_legend_label(tree, value, spec.legend_text_of(series.panel)),
        anchor,
    );
}

/// Opens the editor on the name of a group, placed on the legend entry of
/// its first member (#206): F2 on a group selected in the graph
/// works even when the Object Manager is hidden or collapsed.
pub(super) fn open_group_name_editor_in_graph(
    ctx: &egui::Context,
    view: &GraphView,
    spec: &stokesforge_plot::PlotSpec,
    graph_group: stokesforge_plot::SeriesGroupRef,
) {
    let Some(panel) = spec.panels.get(graph_group.panel) else {
        return;
    };
    let Some(first) = panel.group_members(graph_group.group).first().copied() else {
        return;
    };
    let first = stokesforge_plot::SeriesRef::new(graph_group.panel, first);
    let anchor = view
        .legend_listing(first)
        .and_then(|legend| view.legend_entry_screen_box(legend, first))
        .unwrap_or((
            view.display_rect()
                .map_or(ctx.content_rect().center(), |r| r.center()),
            egui::vec2(180.0, 24.0),
        ));
    start_text_editor(
        ctx,
        view,
        TextEditTarget::GroupName(graph_group),
        stokesforge_app_state::object_manager::group_title(panel, graph_group.group),
        anchor,
    );
}

pub(super) fn start_text_editor(
    ctx: &egui::Context,
    view: &GraphView,
    target: TextEditTarget,
    original: String,
    anchor: (egui::Pos2, egui::Vec2),
) {
    let editor = TextEditor {
        target,
        buffer: original.clone(),
        original,
        focus: true,
        anchor,
        also: Vec::new(),
    };
    Slot::<TextEditorKey>::set(ctx, text_editor_id(view), editor);
}

/// The action that validating `editor` sends, if its text changed.
fn text_editor_action(editor: &TextEditor, graph: NodeId) -> Option<Action> {
    (editor.buffer != editor.original).then(|| match editor.target {
        TextEditTarget::Title(target) => Action::SetTextContent {
            graph,
            target,
            text: editor.buffer.clone(),
        },
        TextEditTarget::LegendEntry { curve, .. } => Action::SetLegendEntryName {
            graph,
            series: curve,
            also: editor.also.clone(),
            name: editor.buffer.clone(),
        },
        TextEditTarget::GroupName(group) => Action::RenameSeriesGroup {
            graph,
            group,
            name: editor.buffer.clone(),
        },
    })
}

/// Validates the title, legend, group-name or free-text editor still open on
/// `view`, as a click elsewhere would, for a save or a gesture that may
/// replace the project (#465, #466). The editors are egui-side, so the shell
/// does it; the actions are the usual undoable ones.
pub(super) fn commit_open_text_editors(
    ctx: &egui::Context,
    view: &mut GraphView,
    graph: NodeId,
    actions: &mut Vec<Action>,
) {
    if let Some(editor) = Slot::<TextEditorKey>::take(ctx, text_editor_id(view)) {
        actions.extend(text_editor_action(&editor, graph));
    }
    if let Some(editor) = Slot::<AnnotationEditorKey>::take(ctx, annotation_editor_id(view)) {
        commit_annotation_editor(view, graph, &editor, actions);
    }
}

/// Paints the editor of a title or a legend name, and translates its
/// validation into **one** action.
pub(super) fn text_editor_ui(
    ctx: &egui::Context,
    view: &GraphView,
    graph: NodeId,
    mut editor: TextEditor,
    actions: &mut Vec<Action>,
) {
    let id = text_editor_id(view);
    apply_pending_format(ctx, id.with("field"), &mut editor.buffer);
    let (center, size) = editor.anchor;
    let field = egui::Rect::from_center_size(
        center,
        egui::vec2((size.x + 32.0).max(180.0), (size.y + 8.0).max(24.0)),
    );
    let mut accept = false;
    let mut cancelled = false;
    let field_id = id.with("field");
    let area = egui::Area::new(id.with("area"))
        .order(egui::Order::Foreground)
        .fixed_pos(field.min)
        .constrain(true)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                // The common contract: all the text selected on opening,
                // Enter and Tab validate, Escape cancels. The "click elsewhere"
                // stays decided further down (`outside`), the field lives in a
                // separate layer.
                let shown = inplace_edit::show(
                    ui,
                    field_id,
                    // CARET-IN-VIEW(#681): canvas editor: a text on the graph canvas, no scroll area
                    egui::TextEdit::singleline(&mut editor.buffer)
                        .desired_width(field.width())
                        .hint_text(tr!("plot-text-placeholder")),
                    inplace_edit::Opening::SelectAll,
                    inplace_edit::FocusLoss::Ignored,
                    None,
                );
                keep_selection(ui.ctx(), field_id);
                editor.focus = false;
                match shown.end {
                    Some(
                        inplace_edit::EditEnd::Enter { .. } | inplace_edit::EditEnd::Tab { .. },
                    ) => accept = true,
                    Some(inplace_edit::EditEnd::Cancel) => cancelled = true,
                    _ => {}
                }
            });
        });
    let cancel = cancelled
        || ctx.input_mut(|input| input.consume_shortcut(&stokesforge_widgets::keys::KEY_ESCAPE));
    let outside = ctx
        .input(|input| {
            input
                .pointer
                .any_pressed()
                .then(|| input.pointer.interact_pos())
                .flatten()
        })
        .is_some_and(|pos| {
            !area.response.rect.contains(pos)
                && !crate::toolbar::over_format_bar(ctx, pos)
                && ctx
                    .layer_id_at(pos)
                    .is_none_or(|layer| layer.order != egui::Order::Foreground)
        });
    if cancel {
        Slot::<TextEditorKey>::remove(ctx, id);
        return;
    }
    if accept || outside {
        actions.extend(text_editor_action(&editor, graph));
        Slot::<TextEditorKey>::remove(ctx, id);
        return;
    }
    Slot::<TextEditorKey>::set(ctx, id, editor);
}

pub(super) fn annotation_editor_id(view: &GraphView) -> egui::Id {
    view.id().with("annotation_editor")
}

/// Opens the editor on an existing text; no effect if the text no longer
/// exists in the model.
pub(super) fn open_annotation_editor(
    ctx: &egui::Context,
    view: &mut GraphView,
    tree: &Tree,
    graph: NodeId,
    target: stokesforge_render_egui::AnnotationRef,
) {
    let Some(original) = stokesforge_core::compose::current_plot_spec(tree, graph)
        .and_then(|spec| target.get(&spec).cloned())
    else {
        return;
    };
    start_annotation_editor(ctx, view, target, original.clone(), Some(original), None);
}

/// Adds a text at data point `(panel, x, y)` and opens
/// the editor on it: nothing enters the model before validation.
pub(super) fn add_annotation_at(
    ctx: &egui::Context,
    view: &mut GraphView,
    tree: &Tree,
    graph: NodeId,
    (panel, x, y): (usize, f64, f64),
) {
    let Some(target) = stokesforge_core::compose::current_plot_spec(tree, graph)
        .and_then(|spec| stokesforge_render_egui::AnnotationRef::next_in(&spec, panel))
    else {
        return;
    };
    let draft = stokesforge_render_egui::AnnotationSpec::new(String::new(), x, y);
    // An empty text is not drawn, so it has no screen box yet: the field starts
    // at the clicked point, not at the center of the figure (#550 trial).
    let anchor = view
        .data_to_screen(panel, x, y)
        .map(|point| (point, egui::Vec2::ZERO));
    start_annotation_editor(ctx, view, target, draft, None, anchor);
}

fn start_annotation_editor(
    ctx: &egui::Context,
    view: &mut GraphView,
    target: stokesforge_render_egui::AnnotationRef,
    draft: stokesforge_render_egui::AnnotationSpec,
    original: Option<stokesforge_render_egui::AnnotationSpec>,
    anchor: Option<(egui::Pos2, egui::Vec2)>,
) {
    view.set_annotation_preview(Some((target, draft.clone())));
    let editor = AnnotationEditor {
        target,
        draft,
        original,
        focus: true,
        anchor,
    };
    Slot::<AnnotationEditorKey>::set(ctx, annotation_editor_id(view), editor);
}

/// Paints the in-place editor: the text field placed over the text, and
/// above it a color / size / rotation bar. Enter or a click elsewhere
/// validates, Escape cancels.
pub(super) fn annotation_editor_ui(
    ctx: &egui::Context,
    view: &mut GraphView,
    graph: NodeId,
    text_scale: f64,
    mut editor: AnnotationEditor,
    actions: &mut Vec<Action>,
) {
    let id = annotation_editor_id(view);
    apply_pending_format(ctx, id.with("field"), &mut editor.draft.text);
    apply_pending_zone_font(ctx, &mut editor.draft.font);
    // The frame of the rendered text; failing that (new text, or emptied hence no longer
    // plotted), the last known, then the center of the figure.
    if let Some((center, size, _)) = view.annotation_screen_box(editor.target) {
        editor.anchor = Some((center, size));
    }
    let (center, size) = editor.anchor.unwrap_or_else(|| {
        let center = view
            .display_rect()
            .map_or(egui::Pos2::ZERO, |rect| rect.center());
        (center, egui::Vec2::ZERO)
    });
    // The field is written in the render frame (#37): centered, at the body size of the
    // text, straight even if the text is rotated.
    let field = stokesforge_render_egui::annotation_field(
        center,
        size,
        // The size drawn: a text that follows the graph carries its text scale (#545).
        editor.draft.resolved_size(stokesforge_plot::GraphText {
            family: None,
            scale: text_scale,
            base: None,
        }),
        view.display_scale().unwrap_or(1.0),
    );

    let (project, user): (stokesforge_plot::SavedColors, stokesforge_plot::SavedColors) =
        saved_colors(ctx).unwrap_or_default();
    let mut env = PickerEnv {
        project,
        user,
        requests: Vec::new(),
    };

    let mut accept = false;
    let mut cancelled = false;
    let toolbar = egui::Area::new(id.with("toolbar"))
        .order(egui::Order::Foreground)
        .fixed_pos(field.rect.min - egui::vec2(0.0, 36.0))
        .constrain(true)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    stokesforge_widgets::color_picker::color_icon_button(
                        ui,
                        (
                            stokesforge_widgets::icons::Icon::TextColor,
                            &tr!("format-color"),
                        ),
                        ("annotation_color", id),
                        &mut editor.draft.color,
                        ColorUsage::Text,
                        Some(&tr!("plot-color-auto-graph")),
                        &mut env,
                    );
                    crate::toolbar::size_icon(ui, |response| {
                        response.on_hover_text(format!(
                            "{}\n{}",
                            tr!("format-size"),
                            tr!("format-size", "hint")
                        ));
                    });
                    // Same as the format bar: "Auto (N)" with the size really
                    // drawn (#545) while the text follows the graph.
                    let mut size = (!editor.draft.follows_graph_size).then_some(editor.draft.size);
                    let hint = size_hint(&editor.draft, text_scale);
                    let response = stokesforge_widgets::number_field::auto_number_field_effective(
                        ui,
                        ("annotation_size", id),
                        &mut size,
                        &quantities::TEXT_FORMAT_SIZE,
                        &hint,
                        Some(editor.draft.resolved_size(stokesforge_plot::GraphText {
                            family: None,
                            scale: text_scale,
                            base: None,
                        })),
                    );
                    if response.changed {
                        set_draft_size(&mut editor.draft, size);
                    }
                    ui.label(tr!("plot-text-rotation"));
                    number_field(
                        ui,
                        ("annotation_rotation", id),
                        &mut editor.draft.rotation,
                        &quantities::ROTATION,
                    );
                    // The alignment is only visible in a box of fixed
                    // width (handles of the selected text, #244); same
                    // buttons as the format bar (#246).
                    let mut requests = Vec::new();
                    crate::toolbar::align_buttons(
                        ui,
                        Some(editor.draft.align),
                        None,
                        &mut requests,
                    );
                    for request in requests {
                        if let crate::toolbar::ToolbarRequest::FormatText(
                            stokesforge_app_state::text_format::TextFormat::Align(align),
                        ) = request
                        {
                            editor.draft.align = align;
                        }
                    }
                    if ui
                        .button(tr!("plot-text-ok"))
                        .on_hover_text(tr!("plot-text-ok", "hint"))
                        .clicked()
                    {
                        accept = true;
                    }
                });
            });
        });
    // While typing, the straight field covers the text; as soon as it loses
    // focus (the rotation or the size is being set), it becomes transparent and
    // the — rotated — preview shows (#36).
    let field_id = id.with("field");
    let typing = editor.focus || ctx.memory(|memory| memory.has_focus(field_id));
    let text = egui::Area::new(id.with("text"))
        .order(egui::Order::Foreground)
        .fixed_pos(field.rect.min)
        .constrain(true)
        .show(ctx, |ui| {
            let visuals = ui.visuals().clone();
            let outline = if typing {
                visuals.selection.stroke
            } else {
                visuals.widgets.inactive.bg_stroke
            };
            if typing {
                ui.painter()
                    .rect_filled(field.rect, 2.0, visuals.extreme_bg_color);
            }
            ui.painter()
                .rect_stroke(field.rect, 2.0, outline, egui::StrokeKind::Inside);
            let padding = (field.font_size * 0.3).round() as i8;
            // The common contract, except the click elsewhere: the editor carries
            // settings (size, rotation, color) that take focus without
            // ending the input, `outside` decides (further down).
            let shown = inplace_edit::show_at(
                ui,
                field.rect,
                field_id,
                &mut editor.draft.text,
                |edit| {
                    edit.font(egui::FontId::proportional(field.font_size))
                        .frame(egui::Frame::NONE)
                        .margin(egui::Margin::same(padding))
                        .desired_width(field.rect.width())
                        .horizontal_align(egui::Align::Center)
                        .vertical_align(egui::Align::Center)
                        .text_color(if typing {
                            visuals.text_color()
                        } else {
                            egui::Color32::TRANSPARENT
                        })
                        .hint_text(tr!("plot-text-placeholder"))
                },
                inplace_edit::Opening::SelectAll,
                inplace_edit::FocusLoss::Ignored,
            );
            keep_selection(ui.ctx(), field_id);
            editor.focus = false;
            match shown.end {
                Some(inplace_edit::EditEnd::Enter { .. } | inplace_edit::EditEnd::Tab { .. }) => {
                    accept = true;
                }
                Some(inplace_edit::EditEnd::Cancel) => cancelled = true,
                _ => {}
            }
        });

    actions.extend(env.requests.into_iter().map(SavedColorRequest::into_action));

    // Escape: the open color picker consumes it first for itself.
    let cancel = cancelled
        || ctx.input_mut(|input| input.consume_shortcut(&stokesforge_widgets::keys::KEY_ESCAPE));
    // A click outside the editor (and outside any popup layer, such as
    // the color picker) validates.
    let pressed_at = ctx.input(|input| {
        input
            .pointer
            .any_pressed()
            .then(|| input.pointer.interact_pos())
            .flatten()
    });
    let outside = pressed_at.is_some_and(|pos| {
        !toolbar.response.rect.contains(pos)
            && !text.response.rect.contains(pos)
            && !crate::toolbar::over_format_bar(ctx, pos)
            && ctx
                .layer_id_at(pos)
                .is_none_or(|layer| layer.order != egui::Order::Foreground)
    });

    if cancel {
        view.set_annotation_preview(None);
        Slot::<AnnotationEditorKey>::remove(ctx, id);
        return;
    }
    if accept || outside {
        commit_annotation_editor(view, graph, &editor, actions);
        Slot::<AnnotationEditorKey>::remove(ctx, id);
        return;
    }
    view.set_annotation_preview(Some((editor.target, editor.draft.clone())));
    Slot::<AnnotationEditorKey>::set(ctx, id, editor);
}

/// The grayed text of the size field of the editor: "Auto (N)" with the size
/// the text is drawn at, the graph scale included (#545), while it follows the
/// graph; empty once a size was set by hand.
fn size_hint(draft: &stokesforge_plot::AnnotationSpec, text_scale: f64) -> String {
    let drawn = draft.resolved_size(stokesforge_plot::GraphText {
        family: None,
        scale: text_scale,
        base: None,
    });
    format!(
        "{} ({})",
        tr!("common-auto"),
        stokesforge_widgets::number_field::format_value(
            drawn,
            quantities::TEXT_FORMAT_SIZE.decimals
        )
    )
}

/// An entry of the size field: a number sets the size by hand (the text stops
/// following the graph scale), Auto gives it back.
fn set_draft_size(draft: &mut stokesforge_plot::AnnotationSpec, size: Option<f64>) {
    match size {
        Some(size) => {
            draft.size = size;
            draft.follows_graph_size = false;
        }
        None => draft.follows_graph_size = true,
    }
}

/// Validates the editor: one action, and only if something
/// changed. An emptied text is removed (an empty text is not plotted, it
/// could no longer be designated).
fn commit_annotation_editor(
    view: &mut GraphView,
    graph: NodeId,
    editor: &AnnotationEditor,
    actions: &mut Vec<Action>,
) {
    let empty = editor.draft.text.trim().is_empty();
    match (&editor.original, empty) {
        (None, true) => view.set_annotation_preview(None),
        (Some(_), true) => {
            actions.push(Action::RemoveAnnotation {
                graph,
                target: editor.target,
            });
            view.hold_preview();
        }
        (Some(original), false) if *original == editor.draft => {
            view.set_annotation_preview(None);
        }
        _ => {
            actions.push(Action::SetAnnotation {
                graph,
                target: editor.target,
                annotation: Box::new(editor.draft.clone()),
            });
            view.hold_preview();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::text::{CCursor, CCursorRange};
    use stokesforge_app_state::text_format::TextFormat;
    use stokesforge_plot::SeriesRef;
    use stokesforge_render_egui::{AnnotationRef, AnnotationSpec};

    fn context_with_selection(field: egui::Id, range: std::ops::Range<usize>) -> egui::Context {
        let ctx = egui::Context::default();
        let mut state = egui::text_edit::TextEditState::default();
        state.cursor.set_char_range(Some(CCursorRange::two(
            CCursor::new(range.start),
            CCursor::new(range.end),
        )));
        state.store(&ctx, field);
        ctx
    }

    /// #63: the formatting requested by the bar applies to the highlight
    /// that the field kept, then the selection is placed within the tags.
    #[test]
    fn the_pending_formatting_applies_to_the_field_highlight() {
        let field = egui::Id::new("field");
        let ctx = context_with_selection(field, 4..7);
        post_pending_format(&ctx, TextFormat::Bold);
        let mut buffer = "Abs 280 nm".to_owned();
        apply_pending_format(&ctx, field, &mut buffer);
        assert_eq!(buffer, "Abs #strong[280] nm");
        let state = egui::text_edit::TextEditState::load(&ctx, field).unwrap();
        let [start, end] = state.cursor.char_range().unwrap().sorted_cursors();
        assert_eq!((start.index.0, end.index.0), (12, 15));
        assert!(
            ctx.memory(|memory| memory.has_focus(field)),
            "the field regains focus after the click on the bar"
        );
        // The request is consumed: a second frame does not replay it.
        apply_pending_format(&ctx, field, &mut buffer);
        assert_eq!(buffer, "Abs #strong[280] nm");
    }

    /// #587: the click on the bar is "elsewhere" for the field in the frame that
    /// applies the format, and egui drops the focus the field was just given;
    /// the next frame asks for it again, with the selection kept, so that the
    /// typing goes on. Witness: without `Refocus` the field stays unfocused.
    #[test]
    fn the_field_gets_its_focus_back_the_frame_after_the_format() {
        let field = egui::Id::new("field");
        let ctx = context_with_selection(field, 4..7);
        post_pending_format(&ctx, TextFormat::Bold);
        let mut buffer = "Abs 280 nm".to_owned();
        apply_pending_format(&ctx, field, &mut buffer);
        ctx.memory_mut(|memory| memory.surrender_focus(field));
        assert!(!ctx.memory(|memory| memory.has_focus(field)));
        apply_pending_format(&ctx, field, &mut buffer);
        assert!(ctx.memory(|memory| memory.has_focus(field)));
        assert_eq!(buffer, "Abs #strong[280] nm");
        let state = egui::text_edit::TextEditState::load(&ctx, field).unwrap();
        let [start, end] = state.cursor.char_range().unwrap().sorted_cursors();
        assert_eq!((start.index.0, end.index.0), (12, 15));
        // Once only.
        ctx.memory_mut(|memory| memory.surrender_focus(field));
        apply_pending_format(&ctx, field, &mut buffer);
        assert!(!ctx.memory(|memory| memory.has_focus(field)));
    }

    #[test]
    fn without_a_highlight_the_cursor_receives_the_tags() {
        let field = egui::Id::new("field");
        let ctx = context_with_selection(field, 3..3);
        post_pending_format(&ctx, TextFormat::Subscript);
        let mut buffer = "H2O".to_owned();
        apply_pending_format(&ctx, field, &mut buffer);
        assert_eq!(buffer, "H2O#sub[]");
    }

    /// With no request pending, the field text stays as it is (the witness of the
    /// two previous tests).
    #[test]
    fn without_a_pending_request_the_text_stays_as_it_is() {
        let field = egui::Id::new("field");
        let ctx = context_with_selection(field, 0..3);
        let mut buffer = "H2O".to_owned();
        apply_pending_format(&ctx, field, &mut buffer);
        assert_eq!(buffer, "H2O");
        Slot::<PendingFormatKey>::set(&ctx, pending_format_id(), None);
        apply_pending_format(&ctx, field, &mut buffer);
        assert_eq!(buffer, "H2O");
    }

    /// #721: a format the bar asked for is applied by the field once, then gone:
    /// a second field painted after it finds nothing to apply. Witness: read the
    /// pending value with `get` instead of `take` (the second field would wrap too).
    #[test]
    fn a_pending_format_is_taken_once() {
        let field = egui::Id::new("field");
        let ctx = context_with_selection(field, 0..3);
        post_pending_format(&ctx, TextFormat::Bold);
        assert_eq!(take_pending_format(&ctx), Some(TextFormat::Bold));
        assert_eq!(
            take_pending_format(&ctx),
            None,
            "the second take finds nothing"
        );
        post_pending_format(&ctx, TextFormat::Bold);
        let mut first = "H2O".to_owned();
        apply_pending_format(&ctx, field, &mut first);
        let mut second = "H2O".to_owned();
        apply_pending_format(&ctx, field, &mut second);
        assert_eq!(first, "#strong[H2O]");
        assert_eq!(second, "H2O", "the request was consumed by the first field");
    }

    /// #721: a pending value written as `None` (the bar asked for nothing) gives
    /// nothing and leaves no entry behind. Witness: flatten the value type of the
    /// key to `TextFormat` (the `None` could not be stored, the entry check below
    /// and the type of the `set` fail to compile or hold).
    #[test]
    fn a_pending_none_is_taken_and_removed() {
        let ctx = egui::Context::default();
        Slot::<PendingFormatKey>::set(&ctx, pending_format_id(), None);
        assert_eq!(peek_pending_format(&ctx), Some(None), "the entry is there");
        assert_eq!(take_pending_format(&ctx), None);
        assert_eq!(peek_pending_format(&ctx), None, "and the take removed it");
    }

    /// #78: the font requested by the bar is set once on the draft
    /// of the free text, then the request is consumed.
    #[test]
    fn the_pending_font_is_set_once_on_the_draft() {
        let ctx = egui::Context::default();
        let mut font = "Fira Sans".to_owned();
        apply_pending_zone_font(&ctx, &mut font);
        assert_eq!(font, "Fira Sans", "nothing pending, nothing changes");
        post_pending_zone_font(&ctx, "Libertinus Serif".to_owned());
        apply_pending_zone_font(&ctx, &mut font);
        assert_eq!(font, "Libertinus Serif");
        font = "Fira Sans".to_owned();
        apply_pending_zone_font(&ctx, &mut font);
        assert_eq!(font, "Fira Sans", "the request is consumed");
    }

    fn editor(
        target: AnnotationRef,
        draft: AnnotationSpec,
        original: Option<AnnotationSpec>,
    ) -> AnnotationEditor {
        AnnotationEditor {
            target,
            draft,
            original,
            focus: false,
            anchor: None,
        }
    }

    /// #545: the size field of the editor says "Auto (N)" with the drawn size
    /// (16 at 150 % is 24), and an entry sets the size by hand. Witness: the
    /// hint built from the unscaled `size` says 16.
    #[test]
    fn the_editor_size_field_shows_the_drawn_size_as_auto() {
        let mut draft = AnnotationSpec::new("Peak", 1.0, 2.0);
        assert_eq!(size_hint(&draft, 1.5), "Auto (24)");
        assert_eq!(size_hint(&draft, 1.0), "Auto (16)");
        set_draft_size(&mut draft, Some(12.0));
        assert_eq!((draft.size, draft.follows_graph_size), (12.0, false));
        set_draft_size(&mut draft, None);
        assert!(draft.follows_graph_size);
    }

    /// #465/#466: a save closes the editors still open and sends their actions,
    /// as a click elsewhere would; an unchanged editor sends nothing.
    #[test]
    fn committing_the_open_editors_sends_their_actions_and_closes_them() {
        let graph = NodeId::from_raw(5);
        let mut view = GraphView::new();
        let ctx = egui::Context::default();
        let title = TextEditTarget::Title(TextTarget::Title);
        let at = (egui::pos2(200.0, 200.0), egui::vec2(80.0, 20.0));
        start_text_editor(&ctx, &view, title, "Spectrum".to_owned(), at);
        type_in_text_editor(&ctx, &view, "Other");
        let target = AnnotationRef { panel: 0, index: 0 };
        let note = AnnotationSpec::new("Peak", 1.0, 2.0);
        start_annotation_editor(&ctx, &mut view, target, note, None, None);
        let mut actions = Vec::new();
        commit_open_text_editors(&ctx, &mut view, graph, &mut actions);
        assert_eq!(actions.len(), 2, "{actions:?}");
        assert!(matches!(
            &actions[0],
            Action::SetTextContent { text, .. } if text == "Other"
        ));
        assert!(matches!(actions[1], Action::SetAnnotation { .. }));
        assert!(text_editor(&ctx, &view).is_none());
        assert!(annotation_editor(&ctx, &view).is_none());
        // Nothing open, nothing sent.
        commit_open_text_editors(&ctx, &mut view, graph, &mut actions);
        assert_eq!(actions.len(), 2);
        // An untouched editor sends nothing.
        start_text_editor(&ctx, &view, title, "Spectrum".to_owned(), at);
        let mut none = Vec::new();
        commit_open_text_editors(&ctx, &mut view, graph, &mut none);
        assert!(none.is_empty());
    }

    /// Validating the editor of a free text sends only one action, and
    /// only if something changed; an emptied text is removed.
    #[test]
    fn validating_a_free_text_sends_one_action_and_only_if_it_changed() {
        let graph = NodeId::from_raw(5);
        let target = AnnotationRef { panel: 0, index: 0 };
        let pic = AnnotationSpec::new("Peak", 1.0, 2.0);
        let blank = AnnotationSpec::new("   ", 1.0, 2.0);
        let renamed = AnnotationSpec::new("Peak 2", 1.0, 2.0);
        for (case, draft, original, expected) in [
            ("new and empty", blank.clone(), None, vec![]),
            (
                "new",
                pic.clone(),
                None,
                vec![Action::SetAnnotation {
                    graph,
                    target,
                    annotation: Box::new(pic.clone()),
                }],
            ),
            (
                "emptied",
                blank.clone(),
                Some(pic.clone()),
                vec![Action::RemoveAnnotation { graph, target }],
            ),
            ("unchanged", pic.clone(), Some(pic.clone()), vec![]),
            (
                "modified",
                renamed.clone(),
                Some(pic.clone()),
                vec![Action::SetAnnotation {
                    graph,
                    target,
                    annotation: Box::new(renamed.clone()),
                }],
            ),
        ] {
            let mut view = GraphView::new();
            view.set_annotation_preview(Some((target, draft.clone())));
            let mut actions = Vec::new();
            commit_annotation_editor(
                &mut view,
                graph,
                &editor(target, draft, original),
                &mut actions,
            );
            assert_eq!(actions, expected, "{case}");
            // With no plotted figure (no revision to wait for), the preview
            // is cleared in all cases.
            assert_eq!(view.annotation_preview(), None, "{case}");
        }
    }

    /// A frame of the title editor open on `view`, if there is one.
    fn run_text_editor(
        ctx: &egui::Context,
        view: &GraphView,
        graph: NodeId,
        events: Vec<egui::Event>,
    ) -> Vec<Action> {
        let mut actions = Vec::new();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            if let Some(editor) = text_editor(ui.ctx(), view) {
                text_editor_ui(ui.ctx(), view, graph, editor, &mut actions);
            }
        });
        output.textures_delta.clear();
        actions
    }

    fn key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn click_far() -> Vec<egui::Event> {
        let pos = egui::pos2(700.0, 500.0);
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    }

    /// #771, #775: Edit Text on the line of a right-axis curve opens the field
    /// on that line, on the source the template of the plot's legend gives, and
    /// writes that curve. Witness: the template of the curve's own layer.
    #[test]
    fn the_legend_line_editor_of_a_right_axis_curve_reads_and_writes_that_curve() {
        use stokesforge_plot::{OverlaySpec, PanelSpec, Panels, PlotSpec, SeriesSpec};
        let custom = |template: &str| stokesforge_plot::LegendText {
            from: stokesforge_plot::LegendTextFrom::Custom,
            template: template.to_owned(),
            ..Default::default()
        };
        let mut project = stokesforge_core::Project::new("Graph").unwrap();
        let root = project.root();
        let (x, y) = stokesforge_ui_testkit::xy_columns(&mut project);
        let mut base = PanelSpec::at(0, 0);
        base.series.push(SeriesSpec::new_xy(x, y));
        base.legend.text = custom("Left");
        let mut right = PanelSpec::overlay_on(&base, OverlaySpec::new(false, true));
        right.series.push(SeriesSpec::new_xy(x, y));
        right.legend.text = custom("Right");
        let spec = PlotSpec::empty("Figure").with_panels(Panels::new(vec![base, right]));
        let graph = project.add_graph(root, None, spec).unwrap();
        let session = stokesforge_session::Session::spawn(project, None).unwrap();
        let snapshot = session.handle().snapshot().unwrap();
        let ctx = egui::Context::default();
        ctx.set_fonts(stokesforge_render_egui::font_definitions());
        let mut view = GraphView::new();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 400.0));
            view.paint(ui, rect, &snapshot, graph).unwrap();
        });
        output.textures_delta.clear();

        let curve = SeriesRef::new(1, 0);
        open_legend_entry_editor(&ctx, &view, &snapshot.tree, graph, 0, curve);
        let editor = text_editor(&ctx, &view).expect("the field opens");
        assert_eq!(editor.original, "Left");
        assert_eq!(Some(editor.anchor), view.legend_entry_screen_box(0, curve));
        type_in_text_editor(&ctx, &view, "New");
        let editor = text_editor(&ctx, &view).unwrap();
        assert_eq!(
            text_editor_action(&editor, graph),
            Some(Action::SetLegendEntryName {
                graph,
                series: curve,
                also: Vec::new(),
                name: "New".to_owned(),
            })
        );
        session.shutdown().unwrap();
    }

    /// #771, #775: Rename of a right-axis curve, or of a group of them, opens
    /// on the line of the plot's legend. Witness: the curve's layer alone
    /// searched.
    #[test]
    fn renaming_a_right_axis_curve_opens_on_its_legend_line() {
        use stokesforge_plot::{OverlaySpec, PanelSpec, Panels, PlotSpec, SeriesSpec};
        {
            let mut project = stokesforge_core::Project::new("Graph").unwrap();
            let root = project.root();
            let (x, y) = stokesforge_ui_testkit::xy_columns(&mut project);
            let mut base = PanelSpec::at(0, 0);
            base.series.push(SeriesSpec::new_xy(x, y));
            let mut right = PanelSpec::overlay_on(&base, OverlaySpec::new(false, true));
            right.series = vec![SeriesSpec::new_xy(x, y), SeriesSpec::new_xy(x, y)];
            for series in &mut right.series {
                series.group = Some(1);
            }
            let spec = PlotSpec::empty("Figure").with_panels(Panels::new(vec![base, right]));
            let graph = project.add_graph(root, None, spec.clone()).unwrap();
            let session = stokesforge_session::Session::spawn(project, None).unwrap();
            let snapshot = session.handle().snapshot().unwrap();
            let ctx = egui::Context::default();
            ctx.set_fonts(stokesforge_render_egui::font_definitions());
            let mut view = GraphView::new();
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 400.0));
                view.paint(ui, rect, &snapshot, graph).unwrap();
            });
            output.textures_delta.clear();

            let curve = SeriesRef::new(1, 0);
            let line = view.legend_entry_screen_box(0, curve);
            assert!(line.is_some());
            open_series_name_editor(&ctx, &view, &snapshot.tree, graph, curve);
            assert_eq!(text_editor(&ctx, &view).map(|e| e.anchor), line);
            let group = stokesforge_plot::SeriesGroupRef { panel: 1, group: 1 };
            open_group_name_editor_in_graph(&ctx, &view, &spec, group);
            assert_eq!(text_editor(&ctx, &view).map(|e| e.anchor), line);
            session.shutdown().unwrap();
        }
    }

    /// The in-place editor of a title or a legend name (#53): it stays
    /// open as long as nothing is done, Escape closes it without writing anything, Enter
    /// or a click elsewhere validates — through an action, and only if the text
    /// changed.
    #[test]
    fn the_title_editor_validates_on_enter_or_a_click_elsewhere_and_cancels_on_escape() {
        let graph = NodeId::from_raw(5);
        let view = GraphView::new();
        let open = |ctx: &egui::Context, target: TextEditTarget, original: &str| {
            start_text_editor(
                ctx,
                &view,
                target,
                original.to_owned(),
                (egui::pos2(200.0, 200.0), egui::vec2(80.0, 20.0)),
            );
        };
        let type_text = |ctx: &egui::Context, text: &str| {
            type_in_text_editor(ctx, &view, text);
        };
        let open_now = |ctx: &egui::Context| text_editor(ctx, &view).is_some();
        let title = TextEditTarget::Title(TextTarget::Title);

        let ctx = egui::Context::default();
        open(&ctx, title, "Spectrum");
        assert!(run_text_editor(&ctx, &view, graph, Vec::new()).is_empty());
        assert!(open_now(&ctx), "without a gesture, the editor stays open");
        type_text(&ctx, "Other");
        assert!(run_text_editor(&ctx, &view, graph, vec![key(egui::Key::Escape)]).is_empty());
        assert!(
            !open_now(&ctx),
            "Escape closes the editor without writing anything"
        );

        let ctx = egui::Context::default();
        open(&ctx, title, "Spectrum");
        run_text_editor(&ctx, &view, graph, Vec::new());
        assert!(
            run_text_editor(&ctx, &view, graph, click_far()).is_empty(),
            "validating an unchanged text sends nothing"
        );
        assert!(!open_now(&ctx));

        let ctx = egui::Context::default();
        open(&ctx, title, "Spectrum");
        run_text_editor(&ctx, &view, graph, Vec::new());
        type_text(&ctx, "Absorbance");
        assert_eq!(
            run_text_editor(&ctx, &view, graph, click_far()),
            vec![Action::SetTextContent {
                graph,
                target: TextTarget::Title,
                text: "Absorbance".to_owned(),
            }]
        );
        assert!(!open_now(&ctx));

        let ctx = egui::Context::default();
        open(&ctx, title, "Spectrum");
        run_text_editor(&ctx, &view, graph, Vec::new());
        type_text(&ctx, "Absorbance");
        assert_eq!(
            run_text_editor(&ctx, &view, graph, vec![key(egui::Key::Enter)]),
            vec![Action::SetTextContent {
                graph,
                target: TextTarget::Title,
                text: "Absorbance".to_owned(),
            }],
            "Enter validates too"
        );

        let ctx = egui::Context::default();
        let series = SeriesRef::new(0, 1);
        open(
            &ctx,
            TextEditTarget::LegendEntry {
                legend: series.panel,
                curve: series,
            },
            "B",
        );
        run_text_editor(&ctx, &view, graph, Vec::new());
        type_text(&ctx, "Control");
        assert_eq!(
            run_text_editor(&ctx, &view, graph, click_far()),
            vec![Action::SetLegendEntryName {
                graph,
                series,
                also: Vec::new(),
                name: "Control".to_owned(),
            }]
        );
    }

    /// The editor of a free text (#35): the preview shows the draft, Escape
    /// throws it away without writing anything, a click elsewhere validates through an action.
    #[test]
    fn the_free_text_editor_validates_on_a_click_elsewhere_and_throws_the_preview_away_on_escape() {
        let graph = NodeId::from_raw(5);
        let target = AnnotationRef { panel: 0, index: 0 };
        let draft = AnnotationSpec::new("Peak", 1.0, 2.0);
        let run = |ctx: &egui::Context, view: &mut GraphView, events: Vec<egui::Event>| {
            let mut actions = Vec::new();
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                if let Some(editor) = annotation_editor(ui.ctx(), view) {
                    annotation_editor_ui(ui.ctx(), view, graph, 1.0, editor, &mut actions);
                }
            });
            output.textures_delta.clear();
            actions
        };
        let open_now =
            |ctx: &egui::Context, view: &GraphView| annotation_editor(ctx, view).is_some();

        let ctx = egui::Context::default();
        let mut view = GraphView::new();
        start_annotation_editor(&ctx, &mut view, target, draft.clone(), None, None);
        assert_eq!(
            view.annotation_preview(),
            Some(&(target, draft.clone())),
            "the preview shows the draft before any validation"
        );
        assert!(run(&ctx, &mut view, Vec::new()).is_empty());
        assert!(open_now(&ctx, &view));
        assert!(run(&ctx, &mut view, vec![key(egui::Key::Escape)]).is_empty());
        assert_eq!(
            view.annotation_preview(),
            None,
            "Escape throws the preview away"
        );
        assert!(!open_now(&ctx, &view));

        let ctx = egui::Context::default();
        let mut view = GraphView::new();
        start_annotation_editor(&ctx, &mut view, target, draft.clone(), None, None);
        run(&ctx, &mut view, Vec::new());
        assert_eq!(
            run(&ctx, &mut view, click_far()),
            vec![Action::SetAnnotation {
                graph,
                target,
                annotation: Box::new(draft.clone()),
            }]
        );
        assert!(!open_now(&ctx, &view));
    }
}

#[cfg(test)]
mod selection_between_two_formats {
    use super::*;
    use stokesforge_app_state::text_format::TextFormat;

    fn image(ctx: &egui::Context, field: egui::Id, buffer: &mut String, blur: bool) {
        let _ = stokesforge_ui_testkit::image(ctx, vec![], |ui| {
            if blur {
                ui.ctx().memory_mut(|m| m.surrender_focus(field));
            }
            apply_pending_format(ui.ctx(), field, buffer);
            let _ = inplace_edit::show(
                ui,
                field,
                // CARET-IN-VIEW(#681): canvas editor: a text on the graph canvas, no scroll area
                egui::TextEdit::singleline(buffer),
                inplace_edit::Opening::SelectAll,
                inplace_edit::FocusLoss::Ignored,
                None,
            );
            keep_selection(ui.ctx(), field);
        });
    }

    /// #242: B then I on the same selection — egui shrinks the selection of a field
    /// painted without focus, so the field retains it itself.
    #[test]
    fn the_selection_survives_two_formats() {
        let ctx = stokesforge_ui_testkit::context();
        let field = egui::Id::new("field");
        let mut buffer = "λ (nm)".to_owned();
        for _ in 0..3 {
            image(&ctx, field, &mut buffer, false);
        }
        for format in [TextFormat::Bold, TextFormat::Italic] {
            // The click on the bar: the field loses focus, the request is set.
            image(&ctx, field, &mut buffer, true);
            post_pending_format(&ctx, format);
            image(&ctx, field, &mut buffer, false);
            image(&ctx, field, &mut buffer, false);
        }
        assert_eq!(buffer, "#strong[#emph[λ (nm)]]");
    }
}
