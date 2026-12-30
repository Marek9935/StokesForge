//! Sizes and placement: the figure, its plot areas and the layout they are read from.

use super::LABEL_WIDTH;
use stokesforge_app_state::frame_sizes::{
    free_fields, set_fixed_in_draft, set_free_field_in_draft, set_offset_in_draft,
    set_placement_in_draft, set_size_in_draft, set_total_in_draft, SizeLock, TotalFit,
};
use stokesforge_app_state::length_unit::LengthUnit;
use stokesforge_app_state::quantities;
use stokesforge_app_state::tr;
use stokesforge_core::compose::{FigureOffset, FrameAxis, FreeField};
use stokesforge_core::{NodeId, Tree};
use stokesforge_plot::PlotSpec;
use stokesforge_plot::{LayerPlacement, FALLBACK_FRAME};
use stokesforge_render::pipeline::SizeAxis;
use stokesforge_render_egui::FigureLayout;
use stokesforge_ui_memory::{Key, Slot};
use stokesforge_widgets::color_picker::{ColorUsage, PickerEnv};
use stokesforge_widgets::field_state::{self, FieldIssue};
use stokesforge_widgets::form::{choice, form_fixed, ChoiceOption, Form};
use stokesforge_widgets::hover_help::{help_beside, help_text};
use stokesforge_widgets::icons::{icon_button, Icon, IconRole};
use stokesforge_widgets::number_field::{
    auto_number_field, format_value, number_field, number_field_noted,
};

/// What `dialog_layout` last measured: the draft, the revision and the language
/// it was measured for, and the layout.
type LayoutMemo = (
    PlotSpec,
    stokesforge_session::Revision,
    &'static str,
    FigureLayout,
);

struct LayoutMemoKey;

impl Key for LayoutMemoKey {
    type Value = LayoutMemo;
}

/// What the panel says about a Figure size field whose value it brought back,
/// until `until` (egui time). The panel keeps it and lends it to the field (#755).
#[derive(Clone, Debug)]
struct TotalNote {
    issue: FieldIssue,
    until: f64,
}

/// The notes of the width and of the height.
type TotalNotes = [Option<TotalNote>; 2];

struct TotalNotesKey;

impl Key for TotalNotesKey {
    type Value = TotalNotes;
}

/// The layout the size fields read: the one the graph's view last published
/// when it describes the draft (same grid, same legacy or stored frames), else
/// one computed from the draft with the measurement of the exports, memoized
/// until the draft changes. The graph may not be on screen, or the draft may
/// have just fixed the frames of a legacy graph.
pub(super) fn dialog_layout(
    ctx: &egui::Context,
    graph: NodeId,
    draft: &PlotSpec,
    published: Option<FigureLayout>,
    (tree, revision): (&stokesforge_core::Tree, stokesforge_session::Revision),
) -> Option<FigureLayout> {
    let stored = !draft.frame_widths.is_empty() || !draft.frame_heights.is_empty();
    // A free graph is always measured from the draft: the origin of the image
    // moves with every value typed, and the published layout may be one edit
    // behind (#398).
    let published = published.filter(|_| draft.layer_placement == LayerPlacement::Grid);
    if let Some(layout) = published.filter(|layout| {
        layout.placement == LayerPlacement::Grid
            && layout.frame_widths.len() == draft.columns()
            && layout.frame_heights.len() == draft.rows()
            && layout.is_explicit() == stored
    }) {
        return Some(layout);
    }
    let id = egui::Id::new(("graph_size_layout", graph));
    // The revision and the language are in the memo: a renamed column changes
    // the bound texts, and the language the text of a broken reference.
    let language = stokesforge_app_state::i18n::language().tag();
    if let Some((cached, at, tag, layout)) = Slot::<LayoutMemoKey>::get(ctx, id) {
        if cached == *draft && at == revision && tag == language {
            return Some(layout);
        }
    }
    let layout = stokesforge_app_state::frame_sizes::figure_layout_in(tree, draft)?;
    Slot::<LayoutMemoKey>::set(ctx, id, (draft.clone(), revision, language, layout.clone()));
    Some(layout)
}

/// What a legacy draft is drawn with, to give it its frames when Fixed, Left or
/// Top is set on it (see [`set_size_in_draft`]).
fn drawn_frames(spec: &PlotSpec, layout: Option<&FigureLayout>) -> (Vec<f64>, Vec<f64>) {
    let pick = |stored: Option<Vec<f64>>, painted: Option<&Vec<f64>>, count, fallback| {
        stored.unwrap_or_else(|| {
            painted
                .filter(|sizes| sizes.len() == count)
                .cloned()
                .unwrap_or_else(|| vec![fallback; count])
        })
    };
    (
        pick(
            spec.sanitized_frame_widths(),
            layout.map(|layout| &layout.frame_widths),
            spec.columns(),
            FALLBACK_FRAME.0,
        ),
        pick(
            spec.sanitized_frame_heights(),
            layout.map(|layout| &layout.frame_heights),
            spec.rows(),
            FALLBACK_FRAME.1,
        ),
    )
}

/// General › Advanced › Figure size (#405): "Grows with the axes" (default) or
/// "Fixed" (room for four axes from the start). A legacy draft is given its
/// frames in the same edit.
pub(super) fn figure_size_row(
    form: &mut Form<'_>,
    spec: &mut PlotSpec,
    layout: Option<&FigureLayout>,
) -> bool {
    let options = [
        ChoiceOption::new(false, tr!("plot-figure-size-grows")),
        ChoiceOption::new(true, tr!("plot-figure-size-fixed")),
    ];
    let mut fixed = spec.fixed_figure;
    let changed = form.row(tr!("plot-figure-size"), |ui| {
        choice(ui, "plot_figure_size", &mut fixed, &options)
    });
    form.note(tr!("plot-figure-size", "hint"));
    if !changed {
        return false;
    }
    let (widths, heights) = drawn_frames(spec, layout);
    set_fixed_in_draft(spec, (&widths, &heights), fixed)
}

/// The Page page: the size of the figure and the placement of its layers.
pub(super) fn size_page(
    ui: &mut egui::Ui,
    (tree, layout): (&Tree, Option<&FigureLayout>),
    spec: &mut PlotSpec,
    size_lock: &mut Option<SizeLock>,
    unit: LengthUnit,
) -> bool {
    form_fixed(ui, LABEL_WIDTH, |form| {
        let mut commit = size_section(form, (tree, layout), spec, size_lock, unit);
        // S-L8 (#405, #426): "When axes are added" has an Auto default ("Grows
        // with the axes"), almost never changed; the plot area rows are the
        // written exception of S-L8 (they have no Auto) and sit here too, so the
        // Figure size comes first. Both live in the closed Advanced block.
        commit |= form
            .collapsible("plot_graph_advanced", tr!("common-advanced"), |form| {
                let mut commit = if spec.layer_placement == LayerPlacement::Free {
                    false
                } else {
                    plot_area_rows(form, spec, layout, unit)
                };
                commit |= figure_size_row(form, spec, layout);
                commit
            })
            .unwrap_or(false);
        commit
    })
}

/// A grid draws one frame width per column and one height per row.
fn frames_match_grid(spec: &PlotSpec, layout: Option<&FigureLayout>) -> bool {
    let (widths, heights) = drawn_frames(spec, layout);
    widths.len() == spec.columns() && heights.len() == spec.rows()
}

/// The size of the figure of the draft, in points, as `layout` lays it out.
fn figure_total(spec: &PlotSpec, layout: Option<&FigureLayout>) -> Option<(f64, f64)> {
    if spec.layer_placement == LayerPlacement::Free {
        // The extent as frames and bands add up, not the whole-point size: a
        // total typed and reached reads back as typed (#407).
        return layout.map(|layout| {
            stokesforge_render::pipeline::free_extent(spec, layout)
                .unwrap_or((f64::from(layout.size.0), f64::from(layout.size.1)))
        });
    }
    if !frames_match_grid(spec, layout) {
        return None;
    }
    // The figure the frames make once the axes and the title are added around
    // them, as the last painted figure lays them out.
    let (drawn_widths, drawn_heights) = drawn_frames(spec, layout);
    let widths = spec.sanitized_frame_widths().unwrap_or(drawn_widths);
    let heights = spec.sanitized_frame_heights().unwrap_or(drawn_heights);
    Some(layout.map_or_else(
        || (widths.iter().sum(), heights.iter().sum()),
        |layout| layout.size_with_frames(&widths, &heights),
    ))
}

/// The total width and height of the figure with their lock, when they are
/// known.
pub(super) fn figure_total_row(
    form: &mut Form<'_>,
    (tree, layout): (&Tree, Option<&FigureLayout>),
    spec: &mut PlotSpec,
    size_lock: &mut Option<SizeLock>,
    unit: LengthUnit,
) -> bool {
    figure_total(spec, layout)
        .is_some_and(|total| total_row(form, tree, spec, size_lock, total, unit))
}

/// Page › Size (#394): the width of the plot area (the frame) of each grid
/// column and its height for each grid row, in the unit of the Preferences, and
/// the size of the graph they add up to with the axes and the title (read-only).
/// Edits go into the draft like every other field of the window, in the one
/// undo step of the window; a graph from an old file is first given the frames
/// it is drawn with, so only the edited one changes.
pub(super) fn size_section(
    form: &mut Form<'_>,
    (tree, layout): (&Tree, Option<&FigureLayout>),
    spec: &mut PlotSpec,
    size_lock: &mut Option<SizeLock>,
    unit: LengthUnit,
) -> bool {
    if spec.layer_placement == LayerPlacement::Free {
        return free_size_section(form, (tree, layout), spec, size_lock, unit);
    }
    if !frames_match_grid(spec, layout) {
        return false;
    }
    form.section(tr!("plot-size"));
    let mut commit = figure_total_row(form, (tree, layout), spec, size_lock, unit);
    commit |= placement_row(form, tree, spec);
    commit
}

/// Page › Advanced: the plot area rows of a grid (#426): the width of each
/// column, the height of each row, Left and Top (a free graph has these per
/// layer, [`free_layer_rows`]). The stored model is the same as when
/// they sat in Size: only where the interface shows them moved.
pub(super) fn plot_area_rows(
    form: &mut Form<'_>,
    spec: &mut PlotSpec,
    layout: Option<&FigureLayout>,
    unit: LengthUnit,
) -> bool {
    let (drawn_widths, drawn_heights) = drawn_frames(spec, layout);
    if drawn_widths.len() != spec.columns() || drawn_heights.len() != spec.rows() {
        return false;
    }
    let symbol = unit.symbol();
    let mut commit = false;
    let quantity = quantities::frame_size(unit);
    for (axis, sizes) in [
        (FrameAxis::Column, &drawn_widths),
        (FrameAxis::Row, &drawn_heights),
    ] {
        for (index, &points) in sizes.iter().enumerate() {
            let number = index + 1;
            let label = match (axis, sizes.len() == 1) {
                (FrameAxis::Column, true) => tr!("plot-size-width", unit = symbol),
                (FrameAxis::Column, false) => {
                    tr!("plot-size-column-width", n = number, unit = symbol)
                }
                (FrameAxis::Row, true) => tr!("plot-size-height", unit = symbol),
                (FrameAxis::Row, false) => tr!("plot-size-row-height", n = number, unit = symbol),
            };
            let mut shown = unit.from_points(points);
            let id = ("graph_size", matches!(axis, FrameAxis::Row), index);
            let changed = form.row(label, |ui| {
                number_field(ui, id, &mut shown, &quantity).changed
            });
            if changed {
                commit |= set_size_in_draft(
                    spec,
                    (&drawn_widths, &drawn_heights),
                    axis,
                    index,
                    unit.to_points(shown),
                );
            }
        }
    }
    commit |= offset_rows(form, spec, layout, unit, (&drawn_widths, &drawn_heights));
    commit
}

/// General › Size › Figure size (#407, #426): the total width and height of the image,
/// two fields in the unit of the Preferences and the lock beside them. Typing
/// one resizes every plot area in proportion ([`set_total_in_draft`]) in the
/// draft, so the frame fields above follow live and the value is one step of
/// undo. A value outside what the axes allow is brought back to the nearest end,
/// orange, with a bubble that says why; with the lock closed the other field
/// follows at the ratio the image had when the lock was closed.
///
/// `image` is the size of the image as laid out now (points): it is where the
/// lock re-captures its ratio when anything else changed the image
/// ([`SizeLock::follow`]).
fn total_row(
    form: &mut Form<'_>,
    tree: &Tree,
    spec: &mut PlotSpec,
    size_lock: &mut Option<SizeLock>,
    image: (f64, f64),
    unit: LengthUnit,
) -> bool {
    if let Some(lock) = size_lock.as_mut() {
        lock.follow(image);
    }
    let quantity = quantities::figure_total(unit, 0.0, stokesforge_plot::MAX_FIGURE_EXTENT);
    form.row(tr!("plot-size-total", unit = unit.symbol()), |ui| {
        let mut commit = false;
        let notes_id = ui.make_persistent_id("graph_total_notes");
        let mut notes = Slot::<TotalNotesKey>::get(ui.ctx(), notes_id).unwrap_or_default();
        let fields = [(SizeAxis::Width, image.0), (SizeAxis::Height, image.1)];
        for (index, (axis, points)) in fields.into_iter().enumerate() {
            if index == 1 {
                ui.label(tr!("plot-size-total-by"));
            }
            let mut shown = round_to_unit(unit.from_points(points), unit);
            let note = active_note(ui, &mut notes[index]);
            let id = ("graph_total", index);
            let response = number_field_noted(ui, id, &mut shown, &quantity, note.as_ref());
            if response.note_over {
                notes[index] = None;
            }
            if response.changed {
                let target = unit.to_points(shown);
                let (changed, issues) = type_total(tree, spec, size_lock, axis, target, unit);
                commit |= changed;
                for (note, issue) in notes.iter_mut().zip(issues) {
                    if let Some(issue) = issue {
                        *note = Some(new_note(ui, issue));
                    }
                }
                ui.ctx().request_repaint();
            }
        }
        if notes.iter().any(Option::is_some) {
            Slot::<TotalNotesKey>::set(ui.ctx(), notes_id, notes);
        } else {
            Slot::<TotalNotesKey>::remove(ui.ctx(), notes_id);
        }
        let (icon, role, tooltip) = if size_lock.is_some() {
            (
                Icon::LockClosed,
                IconRole::Accent,
                tr!("plot-size-lock-closed"),
            )
        } else {
            (Icon::LockOpen, IconRole::Muted, tr!("plot-size-lock-open"))
        };
        if icon_button(ui, icon, role, tooltip).clicked() {
            *size_lock = match size_lock {
                Some(_) => None,
                None => SizeLock::close(image),
            };
        }
        help_text(ui, tr!("plot-size-total", "hint"));
        commit
    })
}

/// A note on `issue` that shows for the time of a brought-back value.
fn new_note(ui: &egui::Ui, issue: FieldIssue) -> TotalNote {
    let seconds = field_state::CLAMPED_SECONDS;
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_secs_f64(seconds));
    TotalNote {
        issue,
        until: ui.input(|input| input.time) + seconds,
    }
}

/// What `note` still has to say, forgotten past its deadline. The interface is
/// woken at the deadline, without which the frame would stay painted.
fn active_note(ui: &egui::Ui, note: &mut Option<TotalNote>) -> Option<FieldIssue> {
    let now = ui.input(|input| input.time);
    let left = note.as_ref()?.until - now;
    if left <= 0.0 {
        *note = None;
        return None;
    }
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_secs_f64(left));
    note.as_ref().map(|note| note.issue.clone())
}

/// A total typed along `axis`, in points: fits the draft and tells the lock.
/// Returns whether the draft changed, and what to say on the width and on the
/// height when their value was brought back.
fn type_total(
    tree: &Tree,
    spec: &mut PlotSpec,
    size_lock: &mut Option<SizeLock>,
    axis: SizeAxis,
    target: f64,
    unit: LengthUnit,
) -> (bool, [Option<FieldIssue>; 2]) {
    let mut issues = [None, None];
    let before = spec.clone();
    let ratio = size_lock.map(|lock| lock.ratio);
    let Some(fit) = set_total_in_draft(tree, spec, axis, target, ratio) else {
        return (false, issues);
    };
    if let Some(lock) = size_lock.as_mut() {
        lock.adopt_next();
    }
    let typed = axis as usize;
    // A value brought back is brought back to the end **as the field shows
    // it** (the minimum rounded up, the maximum rounded down, in the unit's
    // decimals): the field then reads what the bubble says, and typing what it
    // shows is accepted.
    let shown_end = |range: (f64, f64), raised: bool| {
        unit.to_points(if raised {
            round_up_in_unit(range.0, unit)
        } else {
            round_down_in_unit(range.1, unit)
        })
    };
    issues[typed] = typed_total_issue(&fit, target, unit);
    if fit.raised {
        let raised = target < fit.range.0;
        set_total_in_draft(tree, spec, axis, shown_end(fit.range, raised), ratio);
    }
    if let Some(((low, high), true)) = fit.other {
        let other_axis = match axis {
            SizeAxis::Width => SizeAxis::Height,
            SizeAxis::Height => SizeAxis::Width,
        };
        let applied = stokesforge_app_state::frame_sizes::figure_extent(tree, spec).map(|extent| {
            match other_axis {
                SizeAxis::Width => extent.0,
                SizeAxis::Height => extent.1,
            }
        });
        let below = applied.is_some_and(|size| (size - low).abs() <= (size - high).abs());
        issues[1 - typed] = Some(total_bound_issue(below, (low, high), unit));
        set_total_in_draft(tree, spec, other_axis, shown_end((low, high), below), None);
    }
    (*spec != before, issues)
}

/// What the typed field says when `fit` brought its value back.
fn typed_total_issue(fit: &TotalFit, target: f64, unit: LengthUnit) -> Option<FieldIssue> {
    // A tolerance: the minimum shown rounded up in the unit must not turn
    // orange when it is typed back.
    const EPSILON: f64 = 1e-6;
    if !fit.raised {
        return None;
    }
    if target < fit.range.0 - EPSILON {
        Some(total_bound_issue(true, fit.range, unit))
    } else if target > fit.range.1 + EPSILON {
        Some(total_bound_issue(false, fit.range, unit))
    } else {
        None
    }
}

/// The sentence of a total raised to the minimum, or lowered to the maximum, of
/// `range` (points).
fn total_bound_issue(raised: bool, range: (f64, f64), unit: LengthUnit) -> FieldIssue {
    let symbol = unit.symbol();
    let message = if raised {
        tr!(
            "plot-size-total-raised",
            minimum = format_value(round_up_in_unit(range.0, unit), unit.decimals()),
            unit = symbol
        )
    } else {
        tr!(
            "plot-size-total-lowered",
            maximum = format_value(round_down_in_unit(range.1, unit), unit.decimals()),
            unit = symbol
        )
    };
    FieldIssue::Clamped { message }
}

/// `value` rounded to the decimals the unit shows.
fn round_to_unit(value: f64, unit: LengthUnit) -> f64 {
    let scale = 10f64.powi(i32::try_from(unit.decimals()).unwrap_or(0));
    (value * scale).round() / scale
}

/// The smallest size, in the unit's decimals, that is not below `points`: the
/// minimum as shown, so that typing it back is not raised again.
fn round_up_in_unit(points: f64, unit: LengthUnit) -> f64 {
    let scale = 10f64.powi(i32::try_from(unit.decimals()).unwrap_or(0));
    (unit.from_points(points) * scale - 1e-9).ceil() / scale
}

/// The largest size, in the unit's decimals, that is not above `points`.
fn round_down_in_unit(points: f64, unit: LengthUnit) -> f64 {
    let scale = 10f64.powi(i32::try_from(unit.decimals()).unwrap_or(0));
    (unit.from_points(points) * scale + 1e-9).floor() / scale
}

/// General › Size › Layer placement (#398): Regular grid or Free. Switching
/// goes through the draft like every field of the window; going free leaves
/// every plot area where it is drawn, going back applies the grid rules of the
/// model.
fn placement_row(form: &mut Form<'_>, tree: &Tree, spec: &mut PlotSpec) -> bool {
    let options = [
        ChoiceOption::new(false, tr!("plot-size-placement-grid")),
        ChoiceOption::new(true, tr!("plot-size-placement-free")),
    ];
    let mut free = spec.layer_placement == LayerPlacement::Free;
    let changed = form.row(tr!("plot-size-placement"), |ui| {
        choice(ui, "plot_layer_placement", &mut free, &options)
    });
    changed && set_placement_in_draft(tree, spec, free)
}

/// Page › Size of a free graph (#398, #426): the Figure size first, then the
/// Layer Placement. The position, size and background of each layer are on its
/// Plot area page ([`free_layer_rows`], #686).
fn free_size_section(
    form: &mut Form<'_>,
    (tree, layout): (&Tree, Option<&FigureLayout>),
    spec: &mut PlotSpec,
    size_lock: &mut Option<SizeLock>,
    unit: LengthUnit,
) -> bool {
    form.section(tr!("plot-size"));
    let Some(layout) = layout else {
        return placement_row(form, tree, spec);
    };
    let mut commit = figure_total_row(form, (tree, Some(layout)), spec, size_lock, unit);
    commit |= placement_row(form, tree, spec);
    commit
}

/// Plot area page, Free placement: the background of the layer and Left, Top,
/// Width and Height of its plot area.
pub(super) fn free_layer_rows(
    form: &mut Form<'_>,
    spec: &mut PlotSpec,
    panel: usize,
    layout: Option<&FigureLayout>,
    unit: LengthUnit,
    env: &mut PickerEnv,
) -> bool {
    if free_fields(spec, panel).is_none() {
        return false;
    }
    let mut commit = false;
    // Background of the layer (#398): Auto paints only where the layer covers
    // another one.
    let stored = spec
        .cell_bases()
        .get(panel)
        .and_then(|&base| spec.panels.get(base))
        .map(|base| base.layer_background.clone())
        .unwrap_or_default();
    let mut background = stored.clone();
    // The picker edits the string while a gesture is under way and reports the
    // end of it: the draft follows every change, the commit flag only the end.
    let ended = form.color(
        &tr!("plot-size-layer-background"),
        &mut background,
        ColorUsage::Background,
        Some(&tr!("plot-size-layer-background-auto")),
        env,
    );
    if background != stored {
        stokesforge_core::compose::set_layer_background(spec, panel, &background);
    }
    commit |= ended;
    commit |= free_plot_area_rows(form, spec, panel, layout, unit);
    commit
}

/// Left, Top, Width and Height (#398, #426) of the plot area of a free layer, in the unit of the
/// Preferences. Left and Top are distances from the edge of the image, which
/// surrounds the layers.
fn free_plot_area_rows(
    form: &mut Form<'_>,
    spec: &mut PlotSpec,
    panel: usize,
    layout: Option<&FigureLayout>,
    unit: LengthUnit,
) -> bool {
    let symbol = unit.symbol();
    let mut commit = false;
    if layout.is_none() {
        return commit;
    }
    let Some(fields) = free_fields(spec, panel) else {
        return commit;
    };
    let size = quantities::frame_size(unit);
    let rows = [
        (
            FreeField::Left,
            tr!("plot-size-position-left", unit = symbol),
            fields.left,
            quantities::free_position(unit),
        ),
        (
            FreeField::Top,
            tr!("plot-size-position-top", unit = symbol),
            fields.top,
            quantities::free_position(unit),
        ),
        (
            FreeField::Width,
            tr!("plot-size-width", unit = symbol),
            fields.width,
            size,
        ),
        (
            FreeField::Height,
            tr!("plot-size-height", unit = symbol),
            fields.height,
            size,
        ),
    ];
    for (field, label, points, quantity) in rows {
        let mut shown = unit.from_points(points);
        let id = ("graph_free", panel, field as u8);
        let changed = form.row(label, |ui| match field {
            // The reminder of the two positions, once, on the first of them.
            FreeField::Left => help_beside(ui, tr!("plot-size-position-left", "hint"), |ui| {
                number_field(ui, id, &mut shown, &quantity).changed
            }),
            _ => number_field(ui, id, &mut shown, &quantity).changed,
        });
        if changed {
            commit |= set_free_field_in_draft(spec, panel, field, unit.to_points(shown));
        }
    }
    commit
}

/// Left and Top (#405): the distance from the left and top edges of the image
/// to the first plot area, Auto when empty. A value smaller than the axes (and
/// the title, for Top) need is raised to that minimum, and the field says why.
/// The image grows past the reserve of a Fixed figure: the note below says so.
fn offset_rows(
    form: &mut Form<'_>,
    spec: &mut PlotSpec,
    layout: Option<&FigureLayout>,
    unit: LengthUnit,
    drawn: (&[f64], &[f64]),
) -> bool {
    let symbol = unit.symbol();
    let mut commit = false;
    for (which, label, minimum, stored) in [
        (
            FigureOffset::Left,
            tr!("plot-size-left", unit = symbol),
            layout.map_or(0.0, |layout| f64::from(layout.min_left)),
            spec.sanitized_figure_left(),
        ),
        (
            FigureOffset::Top,
            tr!("plot-size-top", unit = symbol),
            layout.map_or(0.0, |layout| f64::from(layout.min_top)),
            spec.sanitized_figure_top(),
        ),
    ] {
        let quantity = quantities::figure_offset(unit, minimum);
        let too_small = stored.is_some_and(|points| points < minimum);
        let mut shown = stored.map(|points| unit.from_points(points.max(minimum)));
        let changed = form.row(label, |ui| {
            let response = auto_number_field(
                ui,
                ("graph_offset", matches!(which, FigureOffset::Top)),
                &mut shown,
                &quantity,
                &tr!("common-auto"),
            );
            if too_small {
                let minimum_text = format_value(unit.from_points(minimum), unit.decimals());
                let why = match which {
                    FigureOffset::Left => {
                        tr!(
                            "plot-size-left-raised",
                            minimum = minimum_text,
                            unit = symbol
                        )
                    }
                    FigureOffset::Top => {
                        tr!(
                            "plot-size-top-raised",
                            minimum = minimum_text,
                            unit = symbol
                        )
                    }
                };
                response.response.clone().on_hover_text(why);
            }
            response.changed
        });
        if changed {
            commit |=
                set_offset_in_draft(spec, drawn, which, shown.map(|value| unit.to_points(value)));
        }
    }
    if layout.is_some_and(|layout| spec.fixed_figure && layout.fixed_overflow) {
        form.note_dimmed(tr!("status-figure-grew"));
    }
    commit
}

#[cfg(test)]
mod tests {
    use super::{dialog_layout, LayoutMemoKey};

    use stokesforge_core::Project;
    use stokesforge_plot::LayerPlacement;
    use stokesforge_plot::{PanelSpec, PlotSpec};
    use stokesforge_ui_memory::Slot;

    /// #715: the size layout is measured again when the draft moves, and when
    /// the model's revision moves under the same draft; a call that changes
    /// nothing hands back the memo. Witness: the `cached == *draft` test dropped
    /// from the memo check leaves the first layout for the second draft; the
    /// `at == revision` test dropped leaves revision 1 in the memo.
    #[test]
    fn the_size_layout_is_measured_again_when_the_draft_or_the_revision_moves() {
        use stokesforge_core::compose::FreeField;
        let context = egui::Context::default();
        let project = Project::new("Layout").unwrap();
        let graph = project.root();
        let tree = project.tree();
        let mut draft = PlotSpec::default().with_panels(PanelSpec::at(0, 0));
        draft.layer_placement = LayerPlacement::Free;
        let memo = |context: &egui::Context| {
            Slot::<LayoutMemoKey>::get(context, egui::Id::new(("graph_size_layout", graph)))
                .expect("the memo")
        };

        let first = dialog_layout(&context, graph, &draft, None, (tree, 1)).expect("a layout");
        assert_eq!(memo(&context).3, first);
        let mut wider = draft.clone();
        assert!(stokesforge_app_state::frame_sizes::set_free_field_in_draft(
            &mut wider,
            0,
            FreeField::Width,
            300.0
        ));
        let second = dialog_layout(&context, graph, &wider, None, (tree, 1)).expect("a layout");
        assert_ne!(second, first, "another draft, another layout");
        assert_eq!(memo(&context).0, wider, "the memo follows the draft");

        dialog_layout(&context, graph, &wider, None, (tree, 2)).expect("a layout");
        assert_eq!(memo(&context).1, 2, "another revision measures again");
    }
}
