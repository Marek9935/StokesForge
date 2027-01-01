//! The settings of the analysis window (#181): three blocks, the **input**
//! (series, reference), the **family settings** and the **output** (Show /
//! Keep, automatic recalculation, columns written).
//!
//! Each control writes into [`AnalysisForm`]; nothing here decides or
//! computes (`analysis.rs`), and nothing sends an action: the window
//! validates everything at once.

use stokesforge_analysis::baseline::{BaselineOp, Interpolation};
use stokesforge_analysis::correct::CorrectOp;
use stokesforge_analysis::deconv::ReconvBackground;
use stokesforge_analysis::fit::ParamSetting;
use stokesforge_analysis::integrate::Under;
use stokesforge_analysis::model::Model;
use stokesforge_analysis::ops::OperationKind;
use stokesforge_analysis::peaks::{PeakBackground, PeakShape};
use stokesforge_core::{NodeId, Tree};

use stokesforge_app_state::analysis::{
    aux_by_path, aux_candidates, aux_field_text, aux_for, aux_refusal_text, column_label,
    kind_title, series_label, AnalysisForm, BaselineShape, Category, DirectAlgorithm, InputKind,
    OutputRowId, Preset, SmoothAlgorithm, SmoothUnit,
};
use stokesforge_app_state::quantities;
use stokesforge_app_state::state::Action;
use stokesforge_app_state::tr;
use stokesforge_widgets::field_state::{self, FieldIssue};
use stokesforge_widgets::form::{choice, choice_by, ChoiceOption, Form};
use stokesforge_widgets::hover_help::{help_beside, help_text};
use stokesforge_widgets::icons::{icon_button, Icon, IconRole};
use stokesforge_widgets::number_field::{number_field, NumberResponse};
use stokesforge_widgets::theme;
use stokesforge_widgets::theme::FieldWidth;

use stokesforge_ui_memory::{Key, Slot};

/// The entries of egui memory the forms keep (#714), each under its own private
/// key. The two pending-range entries are two keys: another value type each.
struct NumberDraftKey;
impl Key for NumberDraftKey {
    type Value = (Option<f64>, String);
}
struct RangePendingKey;
impl Key for RangePendingKey {
    type Value = (Option<f64>, Option<f64>, (f64, f64));
}
struct OptionalRangePendingKey;
impl Key for OptionalRangePendingKey {
    type Value = (Option<f64>, Option<f64>, Option<(f64, f64)>);
}
struct PickRequestKey;
impl Key for PickRequestKey {
    type Value = PickRequest;
}
struct ReferenceFocusKey;
impl Key for ReferenceFocusKey {
    type Value = usize;
}
struct ModelEditingKey;
impl Key for ModelEditingKey {
    type Value = bool;
}

/// An editable real number, without bounds but **finite** (the building block
/// refuses "inf" and "nan": they would become `null` in the file and lose the
/// calculation on reload). Its identifier is that of its place in the row.
fn number(ui: &mut egui::Ui, value: &mut f64) -> bool {
    number_response(ui, value).changed
}

/// [`number`], with the field's response (to paint a refusal on it, S-N11).
fn number_response(ui: &mut egui::Ui, value: &mut f64) -> NumberResponse {
    let salt = ui.next_auto_id();
    ui.skip_ahead_auto_ids(1);
    number_field(ui, salt, value, &quantities::FREE)
}

/// An integer bounded by its magnitude; same identifier as [`number`].
fn whole<T: stokesforge_widgets::number_field::Number>(
    ui: &mut egui::Ui,
    value: &mut T,
    quantity: &quantities::Quantity,
) -> bool {
    let salt = ui.next_auto_id();
    ui.skip_ahead_auto_ids(1);
    number_field(ui, salt, value, quantity).changed
}

/// An optional number: an empty text field, `auto` or `a` means "automatic".
/// The text being typed is kept outside the model while it is not a number.
fn optional_number(ui: &mut egui::Ui, id: egui::Id, value: &mut Option<f64>) -> bool {
    optional_number_response(ui, id, value).0
}

/// What the input of an optional number says: `Some(None)` for Auto (emptied
/// field, word `auto` or letter `a`, like `number_field::read`, #247),
/// `Some(Some(n))` for a number, `None` for an unreadable input.
fn parse_optional(text: &str) -> Option<Option<f64>> {
    let trimmed = text.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("auto")
        || trimmed.eq_ignore_ascii_case("a")
    {
        return Some(None);
    }
    stokesforge_core::number_format::parse_input(trimmed).map(Some)
}

/// [`optional_number`], with the field's response (to paint a refusal on it, S-N11).
fn optional_number_response(
    ui: &mut egui::Ui,
    id: egui::Id,
    value: &mut Option<f64>,
) -> (bool, egui::Response) {
    let mut text = Slot::<NumberDraftKey>::get(ui.ctx(), id)
        .filter(|(shown, _)| shown == value)
        .map(|(_, text)| text)
        .unwrap_or_else(|| value.map(|v| v.to_string()).unwrap_or_default());
    let output = stokesforge_widgets::text_in_view::show(
        ui,
        egui::TextEdit::singleline(&mut text)
            .desired_width(theme::FIELD_WIDTH_SHORT)
            .hint_text(tr!("analysis-field-auto")),
    );
    let response = output.response.response;
    // Like `number_field`: taking focus selects all the text.
    if response.gained_focus() {
        let mut state = output.state;
        let end = egui::text::CCursor::new(text.chars().count());
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                end,
            )));
        state.store(ui.ctx(), response.id);
    }
    let mut changed = false;
    if response.changed() {
        if let Some(next) = parse_optional(&text) {
            changed = next != *value;
            *value = next;
        }
    }
    // A text that is not a number, or that says "auto" (`a`, `auto`), is
    // emptied on leaving the field: the bound becomes "auto" again and the
    // field shows its hint. While typing it is tolerated: "-" or "1e"
    // come before a number.
    if response.lost_focus() && !matches!(parse_optional(&text), Some(Some(_))) {
        text.clear();
        changed = value.is_some();
        *value = None;
    }
    Slot::<NumberDraftKey>::set(ui.ctx(), id, (*value, text));
    (changed, response)
}

/// The list of ranges `(from, to)`, one row per range.
///
/// Like [`optional_range`], each empty bound ("auto") takes the extent of the
/// data `extent`, and an unreadable text is emptied. The typed bounds live in
/// the field state (`pending`), because the model carries only the resolved
/// range. A reversed pair is swapped silently.
fn range_rows(
    ui: &mut egui::Ui,
    id: egui::Id,
    ranges: &mut Vec<(f64, f64)>,
    extent: Option<(f64, f64)>,
) {
    let mut remove = None;
    for (i, row) in ranges.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            let state_id = id.with(("pending", i));
            // `committed`: the range this field wrote itself; if the model
            // differs from it (drawn with the mouse), the model prevails.
            let (mut a, mut b) = match Slot::<RangePendingKey>::get(ui.ctx(), state_id) {
                Some((a, b, committed)) if committed == *row => (a, b),
                _ => (Some(row.0), Some(row.1)),
            };
            let (changed_a, resp_a) = optional_number_response(ui, id.with(("a", i)), &mut a);
            ui.label(tr!("analysis-field-to"));
            let (changed_b, resp_b) = optional_number_response(ui, id.with(("b", i)), &mut b);
            // No swap while typing (it would move the text under the
            // cursor): the model receives the ordered pair, the display
            // follows when both fields are left.
            if (resp_a.lost_focus() || resp_b.lost_focus())
                && !resp_a.has_focus()
                && !resp_b.has_focus()
            {
                if let (Some(x), Some(y)) = (a, b) {
                    if x > y {
                        (a, b) = (Some(y), Some(x));
                    }
                }
            }
            if changed_a || changed_b {
                let lo = a.or(extent.map(|e| e.0)).unwrap_or(row.0);
                let hi = b.or(extent.map(|e| e.1)).unwrap_or(row.1);
                *row = (lo.min(hi), lo.max(hi));
            }
            Slot::<RangePendingKey>::set(ui.ctx(), state_id, (a, b, *row));
            if icon_button(
                ui,
                Icon::Delete,
                IconRole::Danger,
                tr!("analysis-field-remove"),
            )
            .clicked()
            {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        ranges.remove(i);
    }
    if ui
        .button(tr!("analysis-field-add-range"))
        .on_hover_text(tr!("analysis-field-add-range", "hint"))
        .clicked()
    {
        // A new row covers the whole series ("auto" bounds).
        ranges.push(extent.unwrap_or((0.0, 0.0)));
        let i = ranges.len() - 1;
        Slot::<RangePendingKey>::set(ui.ctx(), id.with(("pending", i)), (None, None, ranges[i]));
    }
}

/// The list of points `(x, y)`, one row per point.
fn point_rows(ui: &mut egui::Ui, points: &mut Vec<(f64, f64)>) {
    let mut remove = None;
    for (i, (x, y)) in points.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.label(tr!("analysis-field-x"));
            number(ui, x);
            ui.label(tr!("analysis-field-y"));
            number(ui, y);
            if icon_button(
                ui,
                Icon::Delete,
                IconRole::Danger,
                tr!("analysis-field-remove"),
            )
            .clicked()
            {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        points.remove(i);
    }
}

/// An optional range: two fields and a button to remove it.
///
/// Each bound is typed alone: an empty bound ("auto") takes the extent of the
/// data `extent`; with no known extent, the range stays absent until both
/// bounds are given. A reversed pair is swapped silently. The typed bounds
/// live in the field state (`pending`), because the model carries only a
/// complete range: without that, a bound typed alone would be erased at the
/// next render.
fn optional_range(
    ui: &mut egui::Ui,
    id: egui::Id,
    range: &mut Option<(f64, f64)>,
    extent: Option<(f64, f64)>,
) {
    ui.horizontal(|ui| {
        let state_id = id.with("pending");
        // `committed`: the range this field wrote itself. If the model
        // differs from it (drawn with the mouse, remove button, another form),
        // the model prevails.
        let (mut a, mut b) = match Slot::<OptionalRangePendingKey>::get(ui.ctx(), state_id) {
            Some((a, b, committed)) if committed == *range => (a, b),
            _ => (range.map(|r| r.0), range.map(|r| r.1)),
        };
        let (changed_a, resp_a) = optional_number_response(ui, id.with("a"), &mut a);
        ui.label(tr!("analysis-field-to"));
        let (changed_b, resp_b) = optional_number_response(ui, id.with("b"), &mut b);
        // No swap while typing (it would move the text under the cursor): the
        // model receives the ordered pair, the display follows when both
        // fields are left.
        if (resp_a.lost_focus() || resp_b.lost_focus())
            && !resp_a.has_focus()
            && !resp_b.has_focus()
        {
            if let (Some(x), Some(y)) = (a, b) {
                if x > y {
                    (a, b) = (Some(y), Some(x));
                }
            }
        }
        if changed_a || changed_b {
            let lo = a.or(extent.map(|e| e.0));
            let hi = b.or(extent.map(|e| e.1));
            *range = match (lo, hi) {
                (Some(lo), Some(hi)) if a.is_some() || b.is_some() => {
                    Some((lo.min(hi), lo.max(hi)))
                }
                _ => None,
            };
        }
        Slot::<OptionalRangePendingKey>::set(ui.ctx(), state_id, (a, b, *range));
        if range.is_some()
            && icon_button(
                ui,
                Icon::Delete,
                IconRole::Danger,
                tr!("analysis-field-clear-range"),
            )
            .clicked()
        {
            *range = None;
        }
    });
}

fn caption(ui: &mut egui::Ui, text: String) {
    ui.label(stokesforge_widgets::theme::secondary_text(text));
}

/// The whole form: input, family, output, in a two-column grid (#227) whose
/// fields align from one block to the next.
pub(crate) fn form_body(
    ui: &mut egui::Ui,
    id: egui::Id,
    form: &mut AnalysisForm,
    tree: &Tree,
    graphs: &[(NodeId, String)],
) {
    stokesforge_widgets::form::form(ui, id.with("rows"), |rows| {
        input_block(rows, form, tree);
        family_chooser(rows, id, form);
        family_block(rows, id, form, tree);
        output_block(rows, id, form, graphs, tree);
    });
}

/// A list of rows (ranges, points, peaks) in the fields column.
fn field_list(rows: &mut Form<'_>, add: impl FnOnce(&mut egui::Ui)) {
    rows.field(|ui| {
        ui.vertical(add);
    });
}

fn input_block(rows: &mut Form<'_>, form: &mut AnalysisForm, tree: &Tree) {
    rows.section(tr!("analysis-block-input"));
    let count = form.series.len();
    rows.ui().horizontal(|ui| {
        if count > 1 {
            if icon_button(
                ui,
                Icon::CaretLeft,
                IconRole::Neutral,
                tr!("analysis-series-previous"),
            )
            .clicked()
                && form.current > 0
            {
                form.current -= 1;
            }
            if icon_button(
                ui,
                Icon::CaretRight,
                IconRole::Neutral,
                tr!("analysis-series-next"),
            )
            .clicked()
                && form.current + 1 < count
            {
                form.current += 1;
            }
        }
        if let Some(series) = form.series.get(form.current) {
            ui.label(series_label(tree, series));
        }
    });
    if count > 1 {
        caption(
            rows.ui(),
            tr!(
                "analysis-series-position",
                current = i64::try_from(form.current + 1).unwrap_or(i64::MAX),
                total = i64::try_from(count).unwrap_or(i64::MAX)
            ),
        );
    }
}

/// What the "Pick in Workbook" button takes from the field beside it.
const PICK_BUTTON_ROOM: f32 = 125.0;

fn pick_request_id() -> egui::Id {
    egui::Id::new("stokesforge_analysis_pick_request")
}

/// What a "Pick in Workbook" button asked for: the auxiliary column (`None`) or
/// the reference of a row of a linear combination (`Some(row)`).
#[derive(Clone, Copy, Default)]
struct PickRequest(Option<usize>);

/// The button of the auxiliary-column field asks for the pick mode; the window
/// turns it into [`Action::StartAuxPick`] once its form is no longer borrowed.
fn request_pick(ctx: &egui::Context, row: Option<usize>) {
    Slot::<PickRequestKey>::set(ctx, pick_request_id(), PickRequest(row));
}

/// Takes the request of [`request_pick`], once, as the action it stands for.
pub(crate) fn take_pick_request(ctx: &egui::Context) -> Option<Action> {
    Slot::<PickRequestKey>::take(ctx, pick_request_id())
        .map(|PickRequest(row)| row.map_or(Action::StartAuxPick, Action::StartReferencePick))
}

/// The selector of the auxiliary column (Reference / Response), at the top of
/// the family block, under "Analysis type" (#252). A text field takes a column
/// of any workbook by its Origin path (`[Book2]Sheet1!B`), and a drop-down
/// lists the columns of the series' workbook (#630); a column that cannot be
/// used is refused with its reason, the old value staying.
fn aux_block(rows: &mut Form<'_>, id: egui::Id, form: &mut AnalysisForm, tree: &Tree) {
    if !form.needs_aux() {
        return;
    }
    let candidates = aux_candidates(tree, &form.series, form.editing);
    let shown = form
        .aux
        .as_ref()
        .map(|a| aux_field_text(tree, &form.series, form.editing, a))
        .unwrap_or_default();
    let heading = if form.kind == OperationKind::Correct {
        tr!("analysis-field-reference")
    } else {
        tr!("analysis-field-response")
    };
    let mut picked = None;
    rows.row(heading, |ui| {
        let (series, editing) = (form.series.clone(), form.editing);
        let edited = field_state::edit_text_hinted(
            ui,
            id.with("aux_text"),
            (ui.available_width() - 36.0 - PICK_BUTTON_ROOM).max(100.0),
            &shown,
            &tr!("analysis-field-path-hint"),
            |text| match aux_by_path(tree, &series, editing, text) {
                Ok(aux) => field_state::Verdict::Valid(aux),
                Err(refusal) => field_state::Verdict::Refused(aux_refusal_text(refusal)),
            },
        );
        if let Some(aux) = edited.value {
            picked = Some(aux);
        }
        // The path is longer than the field: the whole of it on hover.
        if !shown.is_empty() && !edited.response.has_focus() {
            edited.response.on_hover_text(&shown);
        }
        // The list: the columns of the series' workbook, whatever their number.
        stokesforge_widgets::form::drop_list(
            ui,
            egui::ComboBox::from_id_salt(id.with("aux"))
                .selected_text("")
                .width(0.0),
            |ui| {
                for (y, label) in &candidates {
                    let current = form.aux.as_ref().is_some_and(|a| a.y == *y);
                    if ui
                        .add(
                            stokesforge_widgets::menu_sections::MenuEntry::new(label)
                                .selected(current),
                        )
                        .clicked()
                    {
                        picked = Some(aux_for(tree, *y));
                    }
                }
            },
        );
        // Browse the project and click the column (#630): the window steps aside.
        if ui
            .button(tr!("analysis-pick-button"))
            .on_hover_text(tr!("analysis-pick-button", "hint"))
            .clicked()
        {
            request_pick(ui.ctx(), None);
        }
    });
    if let Some(aux) = picked {
        form.aux = Some(aux);
    }
    if candidates.is_empty() {
        rows.note_dimmed(tr!("analysis-field-no-candidate"));
    }
}

/// The reference rows of a linear combination (#644): per row the field of the
/// auxiliary column (path, drop-down, "Pick in Workbook"), then a remove button;
/// under them "+ Add Reference", greyed at the cap with its reason. A column
/// already used by another row, like an analysed series, is refused with its
/// reason.
fn references_block(rows: &mut Form<'_>, id: egui::Id, form: &mut AnalysisForm, tree: &Tree) {
    let candidates = aux_candidates(tree, &form.series, form.editing);
    let focus_id = id.with("reference_focus");
    let mut picked: Vec<(usize, stokesforge_core::AuxRef)> = Vec::new();
    let mut remove = None;
    let many = form.references.len() > 1;
    for row in 0..form.references.len() {
        let shown = form.references[row]
            .as_ref()
            .map(|a| aux_field_text(tree, &form.series, form.editing, a))
            .unwrap_or_default();
        let heading = tr!(
            "analysis-combination-reference-row",
            index = i64::try_from(row + 1).unwrap_or(i64::MAX)
        );
        rows.row(heading, |ui| {
            let (series, editing) = (form.series.clone(), form.editing);
            let others: Vec<stokesforge_core::NodeId> = form
                .references
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != row)
                .filter_map(|(_, r)| r.as_ref().map(|r| r.y))
                .collect();
            let edited = field_state::edit_text_hinted(
                ui,
                id.with(("reference_text", row)),
                (ui.available_width() - 36.0 - PICK_BUTTON_ROOM - 28.0).max(100.0),
                &shown,
                &tr!("analysis-field-path-hint"),
                |text| match aux_by_path(tree, &series, editing, text) {
                    Ok(aux) if others.contains(&aux.y) => {
                        field_state::Verdict::Refused(aux_refusal_text(
                            stokesforge_app_state::analysis::AuxRefusal::ReferenceUsed,
                        ))
                    }
                    Ok(aux) => field_state::Verdict::Valid(aux),
                    Err(refusal) => field_state::Verdict::Refused(aux_refusal_text(refusal)),
                },
            );
            if let Some(aux) = edited.value {
                picked.push((row, aux));
            }
            if Slot::<ReferenceFocusKey>::get(ui.ctx(), focus_id) == Some(row) {
                edited.response.request_focus();
                Slot::<ReferenceFocusKey>::remove(ui.ctx(), focus_id);
            }
            if !shown.is_empty() && !edited.response.has_focus() {
                edited.response.on_hover_text(&shown);
            }
            stokesforge_widgets::form::drop_list(
                ui,
                egui::ComboBox::from_id_salt(id.with(("reference", row)))
                    .selected_text("")
                    .width(0.0),
                |ui| {
                    for (y, label) in candidates.iter().filter(|(y, _)| !others.contains(y)) {
                        let current = form.references[row].as_ref().is_some_and(|a| a.y == *y);
                        if ui
                            .add(
                                stokesforge_widgets::menu_sections::MenuEntry::new(label)
                                    .selected(current),
                            )
                            .clicked()
                        {
                            picked.push((row, aux_for(tree, *y)));
                        }
                    }
                },
            );
            if ui
                .button(tr!("analysis-pick-button"))
                .on_hover_text(tr!("analysis-pick-button", "hint"))
                .clicked()
            {
                request_pick(ui.ctx(), Some(row));
            }
            ui.add_enabled_ui(many, |ui| {
                let response = icon_button(
                    ui,
                    Icon::Delete,
                    IconRole::Danger,
                    tr!("analysis-field-remove"),
                );
                if response.clicked() {
                    remove = Some(row);
                }
            })
            .response
            .on_disabled_hover_text(tr!("analysis-combination-remove-disabled"));
        });
    }
    for (row, aux) in picked {
        if let Some(slot) = form.references.get_mut(row) {
            *slot = Some(aux);
        }
    }
    if let Some(row) = remove {
        form.remove_reference_row(row);
    }
    let disabled = form.add_reference_disabled();
    let add = rows.field(|ui| {
        ui.add_enabled(
            disabled.is_none(),
            egui::Button::new(tr!("analysis-combination-add")),
        )
        .on_hover_text(tr!("analysis-combination-add", "hint"))
        .on_disabled_hover_text(tr!(
            "disabled-analysis-reference-limit",
            max = i64::try_from(stokesforge_analysis::ops::MAX_REFERENCES).unwrap_or(i64::MAX)
        ))
        .clicked()
    });
    if add {
        if let Some(row) = form.add_reference_row() {
            Slot::<ReferenceFocusKey>::set(rows.ui().ctx(), focus_id, row);
        }
    }
    if candidates.is_empty() {
        rows.note_dimmed(tr!("analysis-field-no-candidate"));
    }
}

/// The settings of a linear combination fit (#644): the references, the sign
/// of the weights, the fitted range and, when a series has an error column,
/// its weighting as the fit offers it. No background term: correct the
/// baseline first.
fn combination_form(rows: &mut Form<'_>, id: egui::Id, form: &mut AnalysisForm, tree: &Tree) {
    references_block(rows, id, form, tree);
    let has_sigma = form.series.iter().any(|s| s.sigma.is_some());
    let extent = x_extent(form, tree);
    let c = &mut form.setup.combination;
    rows.checkbox(
        &mut c.non_negative,
        tr!("analysis-combination-non-negative"),
        Some(tr!("analysis-combination-non-negative", "hint")),
    );
    rows.row(tr!("analysis-field-range"), |ui| {
        optional_range(ui, id.with("combination-range"), &mut c.range, extent);
    });
    if has_sigma {
        rows.checkbox(
            &mut c.weighted,
            tr!("analysis-fit-weighted"),
            Some(tr!("analysis-fit-weighted", "hint")),
        );
    }
}

/// The title of the family; on creation, the "Analysis type" choice among
/// only the families of the window's category (#248), which changes them
/// live. A category with a single family (Fitting, Integrate) has nothing to
/// choose. A reopened calculation keeps its family: only its method changes.
fn family_chooser(rows: &mut Form<'_>, id: egui::Id, form: &mut AnalysisForm) {
    let kinds = Category::of(form.kind).kinds();
    if form.editing.is_some() || kinds.len() < 2 {
        rows.section(kind_title(form.kind));
        return;
    }
    rows.section(tr!("analysis-block-type"));
    let mut kind = form.kind;
    let options: Vec<_> = kinds
        .iter()
        .map(|kind| ChoiceOption::new(*kind, kind_title(*kind)))
        .collect();
    if choice(rows.ui(), id.with("family"), &mut kind, &options) {
        form.set_kind(kind);
        form.tool = form.natural_tool();
    }
}

fn family_block(rows: &mut Form<'_>, id: egui::Id, form: &mut AnalysisForm, tree: &Tree) {
    aux_block(rows, id, form, tree);
    let extent = x_extent(form, tree);
    match form.kind {
        OperationKind::Baseline => baseline_form(rows, id, form, extent),
        OperationKind::Correct => correct_form(rows, id, form),
        OperationKind::Integrate => integrate_form(rows, id, form, extent),
        OperationKind::Fit => fit_form(rows, id, form, tree),
        OperationKind::Peaks => peaks_form(rows, id, form, tree),
        OperationKind::Reconvolution => reconv_form(rows, id, form, tree),
        OperationKind::DirectDeconvolution => direct_form(rows, id, form),
        OperationKind::Smooth => smooth_form(rows, id, form),
        OperationKind::Combination => combination_form(rows, id, form, tree),
    }
}

fn baseline_form(
    rows: &mut Form<'_>,
    id: egui::Id,
    form: &mut AnalysisForm,
    extent: Option<(f64, f64)>,
) {
    let shapes = [
        ChoiceOption::new(
            BaselineShape::Constant,
            tr!("analysis-baseline-shape-constant"),
        ),
        ChoiceOption::new(
            BaselineShape::ConstantZone,
            tr!("analysis-baseline-shape-constant-zone"),
        ),
        ChoiceOption::new(
            BaselineShape::TwoPoints,
            tr!("analysis-baseline-shape-line"),
        ),
        ChoiceOption::new(BaselineShape::Zones, tr!("analysis-baseline-shape-zones")),
        ChoiceOption::new(
            BaselineShape::Anchors,
            tr!("analysis-baseline-shape-anchors"),
        ),
    ];
    if rows.field(|ui| {
        choice(
            ui,
            id.with("baseline-shape"),
            &mut form.setup.baseline.shape,
            &shapes,
        )
    }) {
        form.tool = form.natural_tool();
    }
    let b = &mut form.setup.baseline;
    match b.shape {
        BaselineShape::Constant => {
            rows.note(tr!("analysis-baseline-hint-constant"));
            let mut points = b.constant_point.into_iter().collect();
            field_list(rows, |ui| point_rows(ui, &mut points));
            b.constant_point = points.first().copied();
        }
        BaselineShape::ConstantZone => {
            rows.note(tr!("analysis-baseline-hint-constant-zone"));
            let mut zones = b.constant_zone.into_iter().collect();
            field_list(rows, |ui| {
                range_rows(ui, id.with("constant-zone"), &mut zones, extent)
            });
            b.constant_zone = zones.last().copied();
        }
        BaselineShape::TwoPoints => {
            rows.note(tr!("analysis-baseline-hint-line"));
            field_list(rows, |ui| point_rows(ui, &mut b.points));
        }
        BaselineShape::Anchors => {
            rows.note(tr!("analysis-baseline-hint-anchors"));
            field_list(rows, |ui| point_rows(ui, &mut b.points));
            rows.field(|ui| {
                choice(
                    ui,
                    id.with("baseline-interpolation"),
                    &mut b.interpolation,
                    &[
                        ChoiceOption::new(
                            Interpolation::Segments,
                            tr!("analysis-baseline-segments"),
                        ),
                        ChoiceOption::new(Interpolation::Spline, tr!("analysis-baseline-spline")),
                    ],
                )
            });
        }
        BaselineShape::Zones => {
            rows.note(tr!("analysis-baseline-hint-zones"));
            field_list(rows, |ui| {
                range_rows(ui, id.with("zones"), &mut b.zones, extent)
            });
            rows.row(tr!("analysis-baseline-degree"), |ui| {
                whole(ui, &mut b.degree, &quantities::POLYNOMIAL_DEGREE)
            });
        }
    }
    rows.field(|ui| {
        choice(
            ui,
            id.with("baseline-op"),
            &mut b.op,
            &[
                ChoiceOption::new(BaselineOp::Subtract, tr!("analysis-baseline-subtract")),
                ChoiceOption::new(BaselineOp::Divide, tr!("analysis-baseline-divide")),
            ],
        )
    });
}

fn correct_form(rows: &mut Form<'_>, id: egui::Id, form: &mut AnalysisForm) {
    rows.note(tr!("analysis-correct-hint"));
    rows.field(|ui| {
        choice(
            ui,
            id.with("correct-op"),
            &mut form.setup.correct,
            &[
                ChoiceOption::new(CorrectOp::Divide, tr!("analysis-correct-divide")),
                ChoiceOption::new(CorrectOp::Multiply, tr!("analysis-correct-multiply")),
                ChoiceOption::new(CorrectOp::Subtract, tr!("analysis-correct-subtract")),
            ],
        )
    });
}

fn integrate_form(
    rows: &mut Form<'_>,
    id: egui::Id,
    form: &mut AnalysisForm,
    extent: Option<(f64, f64)>,
) {
    let i = &mut form.setup.integrate;
    rows.note(tr!("analysis-integrate-hint"));
    field_list(rows, |ui| {
        range_rows(ui, id.with("ranges"), &mut i.ranges, extent)
    });
    rows.field(|ui| {
        choice(
            ui,
            id.with("integrate-under"),
            &mut i.under,
            &[
                ChoiceOption::new(Under::Zero, tr!("analysis-integrate-zero")),
                ChoiceOption::new(Under::Line, tr!("analysis-integrate-line")),
            ],
        )
    });
}

/// The name of a model in the dropdown.
fn model_name(model: &Model) -> String {
    match model {
        Model::Linear => tr!("analysis-model-linear"),
        Model::Polynomial { .. } => tr!("analysis-model-polynomial"),
        Model::Exponential => tr!("analysis-model-exponential"),
        Model::ExponentialOffset => tr!("analysis-model-exponential-offset"),
        Model::Exponential2 => tr!("analysis-model-exponential2"),
        Model::Logarithm => tr!("analysis-model-logarithm"),
        Model::Power => tr!("analysis-model-power"),
        Model::Gaussian => tr!("analysis-model-gaussian"),
        Model::Lorentzian => tr!("analysis-model-lorentzian"),
        Model::Custom { .. } => tr!("analysis-model-custom"),
    }
}

/// The X extent of the current input: what a bound left "auto" is worth.
fn x_extent_of(xs: &[f64]) -> Option<(f64, f64)> {
    let lo = xs.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    (lo <= hi).then_some((lo, hi))
}

fn x_extent(form: &AnalysisForm, tree: &Tree) -> Option<(f64, f64)> {
    let series = form.series.get(form.current)?;
    x_extent_of(&stokesforge_app_state::analysis::series_points(tree, series).0)
}

/// The Custom model text field with the reason of a refused model (#438).
/// Returns `true` if the text changed.
///
/// Like the Typst error of a rich text (S-T3): the frame and bubble appear once
/// the field is left, so they do not flicker while typing; the footer, the
/// preview and the table stay live. The dialog's initial focus (S-F9) lands on
/// this field without the user doing anything: only an edit, a click or a Tab
/// into the field counts as "being edited", so "Edit Calculation" on a stored
/// bad model shows its frame at once.
fn custom_model_field(ui: &mut egui::Ui, formula: &mut String, issue: Option<&str>) -> bool {
    let width = FieldWidth::Full.points(ui);
    let response = stokesforge_widgets::text_in_view::add(
        ui,
        egui::TextEdit::singleline(formula)
            .id(ui.id().with("custom_model"))
            .desired_width(width)
            .hint_text(tr!("analysis-fit-custom-example")),
    );
    let id = response.id.with("model_editing");
    let user_input = ui.input(|i| i.pointer.any_pressed() || i.key_pressed(egui::Key::Tab));
    let mut editing = Slot::<ModelEditingKey>::get(ui.ctx(), id).unwrap_or(false);
    if !response.has_focus() {
        editing = false;
    } else if response.changed() || response.clicked() || (response.gained_focus() && user_input) {
        editing = true;
    }
    Slot::<ModelEditingKey>::set(ui.ctx(), id, editing);
    if let (Some(message), false) = (issue, editing) {
        field_state::show_issue(ui, &response, &FieldIssue::refused(message));
    }
    response.changed()
}

fn fit_form(rows: &mut Form<'_>, id: egui::Id, form: &mut AnalysisForm, tree: &Tree) {
    let has_sigma = form.series.iter().any(|s| s.sigma.is_some());
    let multi = form.series.len() > 1;
    let (shown_x, shown_y) = form
        .series
        .get(form.current)
        .map(|s| stokesforge_app_state::analysis::series_points(tree, s))
        .unwrap_or_default();
    let extent = x_extent_of(&shown_x);
    let model_issue = form.model_field_issue();
    let f = &mut form.setup.fit;
    let models: Vec<ChoiceOption<Model>> = Preset::fit_models()
        .into_iter()
        .map(|model| {
            let name = model_name(&model);
            ChoiceOption::new(model, name)
        })
        .collect();
    let mut model = f.model.clone();
    // A chosen model is worth its variant: the degree of a polynomial or the
    // free formula in progress stay those of the form.
    if rows.row(tr!("analysis-fit-model"), |ui| {
        choice_by(ui, id.with("model"), &mut model, &models, |a, b| {
            std::mem::discriminant(a) == std::mem::discriminant(b)
        })
    }) {
        f.set_model(model);
    }
    if let Some(source) = stokesforge_app_state::analysis::model_formula_source(&f.model) {
        rows.field(|ui| {
            let color = ui.visuals().text_color();
            stokesforge_render_egui::formula_label(ui, source, 15.0, color);
        });
    }
    match &mut f.model {
        Model::Polynomial { degree } => {
            let before = *degree;
            rows.row(tr!("analysis-fit-degree"), |ui| {
                whole(ui, degree, &quantities::POLYNOMIAL_DEGREE)
            });
            if *degree != before {
                f.reset_params();
            }
        }
        Model::Custom { formula } => {
            rows.note(tr!("analysis-fit-custom-hint"));
            let changed = rows.field(|ui| custom_model_field(ui, formula, model_issue.as_deref()));
            if changed {
                f.reset_params();
            }
        }
        _ => {}
    }
    if f.params.len() != f.param_count() {
        f.reset_params();
    }
    if f.param_count() > 0
        && rows.field(|ui| {
            ui.button(tr!("analysis-fit-auto"))
                .on_hover_text(tr!("analysis-fit-auto", "hint"))
                .clicked()
        })
    {
        f.auto_initial(&shown_x, &shown_y);
    }
    params_table(
        rows.ui(),
        id.with("fit-params"),
        &f.param_names(),
        &mut f.params,
        multi,
        None,
    );
    rows.row(tr!("analysis-field-range"), |ui| {
        optional_range(ui, id.with("fit-range"), &mut f.range, extent);
    });
    if has_sigma {
        rows.checkbox(
            &mut f.weighted,
            tr!("analysis-fit-weighted"),
            Some(tr!("analysis-fit-weighted", "hint")),
        );
    }
}

/// The table of the parameters of a fit: starting value, fixed, bounds and,
/// for a batch, shared between the series (global fit).
fn params_table(
    ui: &mut egui::Ui,
    id: egui::Id,
    names: &[String],
    params: &mut [ParamSetting],
    shareable: bool,
    // A row the table shows but does not let the user edit, with the reason
    // (#645): its index and the tooltip.
    locked: Option<(usize, String)>,
) {
    if names.is_empty() {
        return;
    }
    egui::Grid::new(id)
        .num_columns(6)
        .striped(true)
        .show(ui, |ui| {
            ui.label("");
            ui.label(tr!("analysis-param-initial"));
            ui.label(tr!("analysis-param-fixed"));
            ui.label(tr!("analysis-param-min"));
            ui.label(tr!("analysis-param-max"));
            if shareable {
                ui.label(tr!("analysis-param-shared"));
            }
            ui.end_row();
            for (i, (name, p)) in names.iter().zip(params.iter_mut()).enumerate() {
                let reason = locked.as_ref().filter(|(row, _)| *row == i).map(|l| &l.1);
                ui.add_enabled_ui(reason.is_none(), |ui| {
                    let label = ui.add(egui::Label::new(name).sense(egui::Sense::hover()));
                    if let Some(reason) = reason {
                        label.on_disabled_hover_text(reason);
                    }
                    let (_, start) =
                        optional_number_response(ui, id.with(("initial", i)), &mut p.initial);
                    if let Some(reason) = reason {
                        start.on_disabled_hover_text(reason);
                    }
                    ui.checkbox(&mut p.fixed, "");
                    optional_number(ui, id.with(("min", i)), &mut p.min);
                    optional_number(ui, id.with(("max", i)), &mut p.max);
                    if shareable {
                        help_beside(ui, tr!("analysis-param-shared", "hint"), |ui| {
                            ui.checkbox(&mut p.shared, "")
                        });
                    }
                });
                ui.end_row();
            }
        });
}

fn peaks_form(rows: &mut Form<'_>, id: egui::Id, form: &mut AnalysisForm, tree: &Tree) {
    let extent = x_extent(form, tree);
    let p = &mut form.setup.peaks;
    // Three shapes: radios (S-C1), plus a dropdown.
    rows.row(tr!("analysis-peaks-shape"), |ui| {
        choice(
            ui,
            id.with("shape"),
            &mut p.shape,
            &[
                ChoiceOption::new(PeakShape::Gaussian, tr!("analysis-model-gaussian")),
                ChoiceOption::new(PeakShape::Lorentzian, tr!("analysis-model-lorentzian")),
                ChoiceOption::new(PeakShape::Voigt, tr!("analysis-peaks-voigt")),
            ],
        )
    });
    rows.row(tr!("analysis-peaks-background"), |ui| {
        choice(
            ui,
            id.with("peaks-background"),
            &mut p.background,
            &[
                ChoiceOption::new(PeakBackground::None, tr!("analysis-peaks-bg-none")),
                ChoiceOption::new(PeakBackground::Constant, tr!("analysis-peaks-bg-constant")),
                ChoiceOption::new(PeakBackground::Linear, tr!("analysis-peaks-bg-linear")),
            ],
        )
    });
    rows.checkbox(&mut p.link_widths, tr!("analysis-peaks-link-widths"), None);
    rows.field(|ui| {
        let mut bounded = p.center_window.is_some();
        if help_beside(ui, tr!("analysis-peaks-center-window", "hint"), |ui| {
            ui.checkbox(&mut bounded, tr!("analysis-peaks-center-window"))
                .changed()
        }) {
            p.center_window = bounded.then_some(1.0);
        }
        if let Some(window) = &mut p.center_window {
            number(ui, window);
            *window = window.abs();
        }
    });
    rows.note(tr!("analysis-peaks-hint"));
    let mut remove = None;
    field_list(rows, |ui| {
        for (i, seed) in p.seeds.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.label(tr!(
                    "analysis-peaks-seed",
                    index = i64::try_from(i + 1).unwrap_or(i64::MAX)
                ));
                number(ui, &mut seed.center);
                if icon_button(
                    ui,
                    Icon::Delete,
                    IconRole::Danger,
                    tr!("analysis-field-remove"),
                )
                .clicked()
                {
                    remove = Some(i);
                }
            });
        }
    });
    if let Some(i) = remove {
        p.seeds.remove(i);
    }
    if p.seeds.is_empty() {
        rows.row(tr!("analysis-peaks-prominence"), |ui| {
            let salt = ui.next_auto_id();
            ui.skip_ahead_auto_ids(1);
            number_field(
                ui,
                salt,
                &mut p.prominence_percent,
                &quantities::PROMINENCE_PERCENT,
            );
            help_text(ui, tr!("analysis-peaks-prominence", "hint"));
        });
        rows.row(tr!("analysis-peaks-max"), |ui| {
            whole(ui, &mut p.max_peaks, &quantities::MAX_PEAKS)
        });
    }
    rows.row(tr!("analysis-field-range"), |ui| {
        optional_range(ui, id.with("peaks-range"), &mut p.range, extent);
    });
}

fn reconv_form(rows: &mut Form<'_>, id: egui::Id, form: &mut AnalysisForm, tree: &Tree) {
    let extent = x_extent(form, tree);
    let r = &mut form.setup.reconv;
    rows.note(tr!("analysis-reconv-hint"));
    let before = r.spec.components;
    rows.row(tr!("analysis-reconv-components"), |ui| {
        whole(ui, &mut r.spec.components, &quantities::COMPONENTS)
    });
    if r.spec.components != before {
        r.resize_params();
    }
    rows.row(tr!("analysis-reconv-shift"), |ui| {
        number(ui, &mut r.spec.shift_initial);
        ui.checkbox(&mut r.spec.fit_shift, tr!("analysis-reconv-fit-shift"));
    });
    r.resize_params();
    rows.checkbox(
        &mut r.spec.subtract_response_floor,
        tr!("analysis-reconv-subtract-floor"),
        Some(tr!("analysis-reconv-subtract-floor", "hint")),
    );
    rows.row(tr!("analysis-reconv-background"), |ui| {
        let mut mode = r.spec.background;
        choice(
            ui,
            id.with("reconv-background"),
            &mut mode,
            &[
                ChoiceOption::new(ReconvBackground::None, tr!("analysis-reconv-bg-none")),
                ChoiceOption::new(
                    ReconvBackground::BeforeRise,
                    tr!("analysis-reconv-bg-before-rise"),
                ),
                ChoiceOption::new(ReconvBackground::Fitted, tr!("analysis-reconv-bg-fitted")),
            ],
        );
        if mode != r.spec.background {
            r.set_background(mode);
            // The rows below (Rise at, Result columns) change with the choice:
            // lay them out again now, not at the next input.
            ui.ctx().request_repaint();
        }
    });
    let names = r.param_names();
    let locked = r
        .background_row_locked()
        .then(|| (0, tr!("analysis-reconv-bkg-locked")));
    params_table(
        rows.ui(),
        id.with("reconv-params"),
        &names,
        &mut r.spec.params,
        false,
        locked,
    );
    rows.row(tr!("analysis-field-range"), |ui| {
        optional_range(ui, id.with("reconv-window"), &mut r.spec.window, extent);
    });
    // Advanced (S-L8): the settings that have an automatic value. Shown only
    // when one of them applies, open when one holds a value (#658).
    let rise_applies = r.spec.background == ReconvBackground::BeforeRise;
    let response_applies = r.spec.subtract_response_floor;
    if rise_applies || response_applies {
        let holds_value = (rise_applies && r.spec.rise_limit.is_some())
            || (response_applies && r.spec.response_rise_limit.is_some());
        rows.collapsible_open(
            "reconv_advanced",
            tr!("common-advanced"),
            holds_value,
            |rows| {
                if rise_applies {
                    rows.row(tr!("analysis-reconv-rise-limit"), |ui| {
                        help_beside(ui, tr!("analysis-reconv-rise-limit", "hint"), |ui| {
                            optional_number(
                                ui,
                                id.with("reconv-rise-limit"),
                                &mut r.spec.rise_limit,
                            )
                        });
                    });
                }
                if response_applies {
                    response_rise_row(
                        rows,
                        id.with("reconv-response-rise"),
                        &mut r.spec.response_rise_limit,
                    );
                }
            },
        );
    }
}

/// The "Response rise at" row of the Advanced block (#658).
fn response_rise_row(rows: &mut Form<'_>, id: egui::Id, limit: &mut Option<f64>) {
    rows.row(tr!("analysis-reconv-response-rise-limit"), |ui| {
        help_beside(
            ui,
            tr!("analysis-reconv-response-rise-limit", "hint"),
            |ui| optional_number(ui, id, limit),
        );
    });
}

fn direct_form(rows: &mut Form<'_>, id: egui::Id, form: &mut AnalysisForm) {
    let d = &mut form.setup.direct;
    rows.note(tr!("analysis-direct-hint"));
    rows.field(|ui| {
        choice(
            ui,
            id.with("direct-algorithm"),
            &mut d.algorithm,
            &[
                ChoiceOption::new(
                    DirectAlgorithm::RichardsonLucy,
                    tr!("analysis-direct-richardson-lucy"),
                ),
                ChoiceOption::new(DirectAlgorithm::Wiener, tr!("analysis-direct-wiener")),
            ],
        )
    });
    match d.algorithm {
        DirectAlgorithm::RichardsonLucy => {
            rows.row(tr!("analysis-direct-iterations"), |ui| {
                whole(ui, &mut d.iterations, &quantities::ITERATIONS)
            });
        }
        DirectAlgorithm::Wiener => {
            rows.row(tr!("analysis-direct-noise"), |ui| {
                let id = ui.id().with("noise");
                optional_number(ui, id, &mut d.noise)
            });
        }
    }
    rows.row(tr!("analysis-reconv-shift"), |ui| number(ui, &mut d.shift));
    rows.checkbox(
        &mut d.subtract_response_floor,
        tr!("analysis-reconv-subtract-floor"),
        Some(tr!("analysis-reconv-subtract-floor", "hint")),
    );
    if d.subtract_response_floor {
        rows.collapsible_open(
            "direct_advanced",
            tr!("common-advanced"),
            d.response_rise_limit.is_some(),
            |rows| {
                response_rise_row(
                    rows,
                    id.with("direct-response-rise"),
                    &mut d.response_rise_limit,
                )
            },
        );
    }
}

fn smooth_form(rows: &mut Form<'_>, id: egui::Id, form: &mut AnalysisForm) {
    let s = &mut form.setup.smooth;
    rows.note(tr!("analysis-smooth-hint"));
    rows.field(|ui| {
        choice(
            ui,
            id.with("smooth-algorithm"),
            &mut s.algorithm,
            &[
                ChoiceOption::new(
                    SmoothAlgorithm::AdjacentAverage,
                    tr!("analysis-smooth-choice-adjacent"),
                ),
                ChoiceOption::new(
                    SmoothAlgorithm::SavitzkyGolay,
                    tr!("analysis-smooth-choice-savitzky-golay"),
                ),
                ChoiceOption::new(
                    SmoothAlgorithm::Median,
                    tr!("analysis-smooth-choice-median"),
                ),
            ],
        )
    });
    rows.field(|ui| {
        choice(
            ui,
            id.with("smooth-unit"),
            &mut s.unit,
            &[
                ChoiceOption::new(SmoothUnit::Points, tr!("analysis-smooth-unit-points")),
                ChoiceOption::new(SmoothUnit::XUnits, tr!("analysis-smooth-unit-x")),
            ],
        )
    });
    match s.unit {
        SmoothUnit::Points => {
            rows.row(tr!("analysis-smooth-window-points"), |ui| {
                let mut points = s.points;
                let changed = whole(ui, &mut points, &quantities::SMOOTH_WINDOW_POINTS);
                if changed {
                    s.set_points(points);
                }
                changed
            });
        }
        SmoothUnit::XUnits => {
            rows.row(tr!("analysis-smooth-window-x"), |ui| {
                let salt = ui.next_auto_id();
                ui.skip_ahead_auto_ids(1);
                number_field(ui, salt, &mut s.x_width, &quantities::SMOOTH_WINDOW_X).changed
            });
        }
    }
    if s.algorithm == SmoothAlgorithm::SavitzkyGolay {
        rows.row(tr!("analysis-smooth-order"), |ui| {
            whole(ui, &mut s.order, &quantities::SMOOTH_ORDER)
        });
    }
}

fn output_block(
    rows: &mut Form<'_>,
    id: egui::Id,
    form: &mut AnalysisForm,
    graphs: &[(NodeId, String)],
    tree: &Tree,
) {
    rows.section(tr!("analysis-block-output"));
    if matches!(
        form.kind,
        OperationKind::Baseline | OperationKind::Correct | OperationKind::Smooth
    ) && form.editing.is_none()
    {
        let disabled = form.replacement_disabled(tree);
        if disabled.is_some() {
            form.replace_original = false;
        }
        rows.field(|ui| {
            choice(
                ui,
                id.with("original-data"),
                &mut form.replace_original,
                &[
                    ChoiceOption::new(false, tr!("analysis-output-new-column")),
                    ChoiceOption::new(true, tr!("analysis-output-replace-original"))
                        .disabled(disabled),
                ],
            )
        });
    } else {
        form.replace_original = false;
    }
    if form.replace_original {
        rows.note(tr!("analysis-output-replace-hint"));
        return;
    }
    // A section gap after each group of rows (where, which columns), so the
    // options below do not read as part of the Columns list (trial 631-1).
    destination_block(rows, id, form, tree);
    rows.ui().add_space(theme::SPACE_SECTION);
    columns_list(rows, form);
    rows.ui().add_space(theme::SPACE_SECTION);
    if form.editing.is_none() && !graphs.is_empty() {
        graph_target(rows, id, form, graphs);
    }
    if rows.checkbox(
        &mut form.auto_recalc,
        tr!("analysis-output-auto"),
        Some(tr!("analysis-output-auto", "hint")),
    ) {
        form.auto_recalc_chosen = true;
    }
    rows.checkbox(
        &mut form.low_r2_dialog,
        tr!("analysis-output-low-r2"),
        Some(tr!("analysis-output-low-r2", "hint")),
    );
    if !form.auto_recalc && form.series.len() > stokesforge_analysis::ops::HEAVY_BATCH {
        rows.note_dimmed(tr!("analysis-output-heavy"));
    }
}

/// The **Columns** row (#631): one checkbox per family of output column the
/// method can write, one under the other in the fields column, labelled
/// "Columns" like any form row. The main curve is ticked and greyed: it is
/// always written.
fn columns_list(rows: &mut Form<'_>, form: &mut AnalysisForm) {
    let items = form.output_rows();
    let mut changed = Vec::new();
    rows.row(tr!("analysis-columns-title"), |ui| {
        ui.vertical(|ui| {
            for item in &items {
                let mut on = item.checked;
                if item.locked {
                    ui.add_enabled(false, egui::Checkbox::new(&mut on, &item.label))
                        .on_disabled_hover_text(tr!("analysis-columns-main-tip"));
                    continue;
                }
                let tip = match item.id {
                    OutputRowId::Peaks => Some(tr!("analysis-column-peaks", "hint")),
                    OutputRowId::Exponentials => Some(tr!("analysis-column-exponentials", "hint")),
                    OutputRowId::References => Some(tr!("analysis-column-references", "hint")),
                    _ => None,
                };
                let response = ui.checkbox(&mut on, &item.label);
                let response = match tip {
                    Some(tip) => response.on_hover_text(tip),
                    None => response,
                };
                if response.changed() {
                    changed.push((item.id, on));
                }
            }
        });
    });
    for (row, on) in changed {
        form.set_output_row(row, on);
    }
}

/// Where the new columns go (#631), in a "Write to" row: next to the source
/// column, or into a new workbook, then a "Copy" row with one box per input
/// column to copy next to the result (the X is always copied). An existing
/// calculation keeps its destination, which is shown greyed.
fn destination_block(rows: &mut Form<'_>, id: egui::Id, form: &mut AnalysisForm, tree: &Tree) {
    let disabled = form.new_workbook_disabled();
    if let Some(calc) = form.editing.and_then(|e| tree.calculation(e)) {
        form.new_workbook = tree.calculation_destination(calc).is_some();
    } else if disabled.is_some() {
        form.new_workbook = false;
    }
    let after_disabled = form.editing.and(disabled.clone());
    rows.row(tr!("analysis-output-destination"), |ui| {
        choice(
            ui,
            id.with("destination"),
            &mut form.new_workbook,
            &[
                ChoiceOption::new(false, tr!("analysis-output-after-source"))
                    .disabled(after_disabled),
                ChoiceOption::new(true, tr!("analysis-output-new-workbook")).disabled(disabled),
            ],
        )
    });
    if !form.wants_new_workbook() {
        return;
    }
    rows.note(tr!("analysis-output-workbook-hint"));
    let candidates = form.input_candidates();
    if candidates.is_empty() {
        return;
    }
    let mut toggled = Vec::new();
    rows.row(tr!("analysis-output-copy"), |ui| {
        ui.vertical(|ui| {
            for (column, kind) in candidates {
                let name = column_label(tree, column);
                let label = match kind {
                    InputKind::Source => tr!("analysis-output-copy-source", column = name),
                    InputKind::Error => tr!("analysis-output-copy-error", column = name),
                    InputKind::Reference => tr!("analysis-output-copy-reference", column = name),
                };
                let mut on = form.copy_inputs.contains(&column);
                if ui.checkbox(&mut on, label).changed() {
                    toggled.push((column, on));
                }
            }
        });
    });
    for (column, on) in toggled {
        if on {
            form.copy_inputs.insert(column);
        } else {
            form.copy_inputs.remove(&column);
        }
    }
}

/// "Add to graph" (#200): the box, and the choice of the graph when several
/// show the curve. The retained graph stays valid: a choice that is no longer
/// among the candidates falls back to the first. Graphs are objects of the
/// project, not a fixed set of options: a dropdown whatever their number.
fn graph_target(
    rows: &mut Form<'_>,
    id: egui::Id,
    form: &mut AnalysisForm,
    graphs: &[(NodeId, String)],
) {
    if !form
        .graph
        .is_some_and(|g| graphs.iter().any(|(id, _)| *id == g))
    {
        form.graph = graphs.first().map(|(id, _)| *id);
    }
    rows.checkbox(
        &mut form.add_to_graph,
        tr!("analysis-output-to-graph"),
        Some(tr!("analysis-output-to-graph", "hint")),
    );
    if form.add_to_graph && graphs.len() > 1 {
        let shown = graphs
            .iter()
            .find(|(id, _)| Some(*id) == form.graph)
            .map(|(_, name)| name.clone())
            .unwrap_or_default();
        rows.field(|ui| {
            stokesforge_widgets::form::drop_list(
                ui,
                egui::ComboBox::from_id_salt(id.with("target-graph")).selected_text(shown),
                |ui| {
                    for (graph, name) in graphs {
                        stokesforge_widgets::menu_sections::value_entry(
                            ui,
                            &mut form.graph,
                            Some(*graph),
                            name,
                        );
                    }
                },
            );
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use super::{parse_optional, range_rows};
    use stokesforge_ui_testkit::{click, context, image, key, text_exact, texts};

    #[test]
    fn an_optional_number_reads_auto_like_the_number_field() {
        // #247: `auto` and `a` mean an emptied field.
        for text in ["", "  ", "auto", "Auto", " AUTO ", "a", "A"] {
            assert_eq!(parse_optional(text), Some(None), "{text:?}");
        }
        assert_eq!(parse_optional("2.5"), Some(Some(2.5)));
        assert_eq!(parse_optional("abc"), None);
    }

    fn red_frames(shapes: &[egui::epaint::ClippedShape]) -> usize {
        let red = stokesforge_widgets::theme::field_refused_color();
        shapes
            .iter()
            .filter(|painted_shape| {
                matches!(&painted_shape.shape, egui::Shape::Rect(rect) if rect.stroke.color == red)
            })
            .count()
    }

    /// Types `typed` in the "to" field of the range `(1, 5)`, validates with Enter,
    /// and returns the range and the red frames of the next frame.
    fn type_in_to(typed: &str) -> ((f64, f64), usize) {
        let context = context();
        let mut ranges = vec![(1.0, 5.0)];
        let id = egui::Id::new("trial");
        let paint = |ranges: &mut Vec<(f64, f64)>, events: Vec<egui::Event>| {
            image(&context, events, |ui| {
                range_rows(ui, id, ranges, None);
            })
        };
        paint(&mut ranges, vec![]);
        let shapes = paint(&mut ranges, vec![]);
        let field = text_exact(&texts(&shapes), "5").center;
        click(&context, field, egui::PointerButton::Primary, |ui| {
            range_rows(ui, id, &mut ranges, None);
        });
        paint(&mut ranges, vec![egui::Event::Text(typed.into())]);
        paint(&mut ranges, vec![key(egui::Key::Enter)]);
        let shapes = paint(&mut ranges, vec![]);
        (ranges[0], red_frames(&shapes))
    }

    /// "from" <= "to": a reversed pair is swapped silently,
    /// without a red frame.
    #[test]
    fn a_reversed_range_is_swapped_silently() {
        assert_eq!(type_in_to("0"), ((0.0, 1.0), 0));
    }

    /// An optional range accepts a single bound: typing "min" first does not
    /// erase it, and the bound left "auto" takes the extent of the data.
    #[test]
    fn a_bound_typed_alone_is_not_erased() {
        let context = context();
        let mut range: Option<(f64, f64)> = None;
        let id = egui::Id::new("optional");
        let extent = Some((0.0, 100.0));
        let paint = |range: &mut Option<(f64, f64)>, events: Vec<egui::Event>| {
            image(&context, events, |ui| {
                super::optional_range(ui, id, range, extent);
            })
        };
        paint(&mut range, vec![]);
        let shapes = paint(&mut range, vec![]);
        let field = texts(&shapes)
            .into_iter()
            .find(|t| t.text == "auto")
            .expect("the \"from\" field is empty")
            .center;
        click(&context, field, egui::PointerButton::Primary, |ui| {
            super::optional_range(ui, id, &mut range, extent);
        });
        paint(&mut range, vec![egui::Event::Text("30".into())]);
        let shapes = paint(&mut range, vec![]);
        assert_eq!(range, Some((30.0, 100.0)));
        assert!(
            texts(&shapes).iter().any(|t| t.text == "30"),
            "the typed bound stays displayed"
        );
    }

    /// "Add range" appends a row that covers the whole extent and shows two
    /// empty ("auto") bounds, not the two numbers of the extent. Witness (#714):
    /// the write of the pending bounds on the click removed.
    #[test]
    fn a_new_range_row_shows_two_auto_bounds_over_the_whole_extent() {
        let context = context();
        let mut ranges: Vec<(f64, f64)> = Vec::new();
        let id = egui::Id::new("add-range");
        let extent = Some((0.0, 100.0));
        let paint = |ranges: &mut Vec<(f64, f64)>| {
            image(&context, vec![], |ui| {
                range_rows(ui, id, ranges, extent);
            })
        };
        paint(&mut ranges);
        let shapes = paint(&mut ranges);
        let button = text_exact(&texts(&shapes), &tr!("analysis-field-add-range")).center;
        click(&context, button, egui::PointerButton::Primary, |ui| {
            range_rows(ui, id, &mut ranges, extent);
        });
        assert_eq!(ranges, vec![(0.0, 100.0)]);
        paint(&mut ranges);
        let shapes = paint(&mut ranges);
        let painted = texts(&shapes);
        let hints = painted.iter().filter(|t| t.text == "auto").count();
        assert_eq!(hints, 2, "two auto bounds: {painted:?}");
        assert!(!painted.iter().any(|t| t.text == "100"), "{painted:?}");
    }

    /// "Add Reference" asks the focus for the new row's field once: the next
    /// pass gives it the focus, and a focus the user moves away is not pulled
    /// back on the pass after. Witness (#714): the removal of the request on
    /// reading it dropped.
    #[test]
    fn add_reference_asks_the_focus_for_the_new_row_once() {
        use stokesforge_app_state::analysis::{AnalysisForm, Preset};
        let context = context();
        let project = stokesforge_core::Project::new("trial").unwrap();
        let tree = project.tree().clone();
        let mut form = AnalysisForm::new(&Preset::Combination, vec![]);
        let before = form.references.len();
        let id = egui::Id::new("add-reference");
        let paint = |form: &mut AnalysisForm, events: Vec<egui::Event>| {
            image(&context, events, |ui| {
                stokesforge_widgets::form::form(ui, "refs", |rows| {
                    super::references_block(rows, id, form, &tree);
                });
            })
        };
        paint(&mut form, vec![]);
        let shapes = paint(&mut form, vec![]);
        let button = text_exact(&texts(&shapes), &tr!("analysis-combination-add")).center;
        click(&context, button, egui::PointerButton::Primary, |ui| {
            stokesforge_widgets::form::form(ui, "refs", |rows| {
                super::references_block(rows, id, &mut form, &tree);
            });
        });
        assert_eq!(form.references.len(), before + 1, "a row was added");
        paint(&mut form, vec![]);
        paint(&mut form, vec![]);
        let focused = context
            .memory(|m| m.focused())
            .expect("the new row's field has the focus");
        // The field of the new (last) row, not another one: its id carries the row.
        // The field's `Id` is `ui.make_persistent_id` inside a row `Ui` the test
        // cannot reach, so it cannot be rebuilt here; egui prints an `Id`'s source
        // (the `("reference_text", row)` salt) only under `debug_assertions`.
        #[cfg(debug_assertions)]
        {
            let row_key = format!("(\"reference_text\", {before})");
            assert!(
                format!("{focused:?}").contains(&row_key),
                "the focus is on {focused:?}, not on the field of row {before}"
            );
        }
        context.memory_mut(|m| m.surrender_focus(focused));
        paint(&mut form, vec![]);
        assert_eq!(
            context.memory(|m| m.focused()),
            None,
            "the focus is not asked again"
        );
    }

    #[test]
    fn an_ordered_range_is_applied() {
        assert_eq!(type_in_to("9"), ((1.0, 9.0), 0));
    }

    /// Typing two digits in "to" under a larger "from" bound: the typed text
    /// stays in place while typing (no swap under the cursor, which gave
    /// "6960"), and the model receives the ordered pair.
    #[test]
    fn typing_under_a_larger_bound_does_not_swap_while_typing() {
        let context = context();
        let mut ranges = vec![(660.0, 700.0)];
        let id = egui::Id::new("typing");
        let paint = |ranges: &mut Vec<(f64, f64)>, events: Vec<egui::Event>| {
            image(&context, events, |ui| {
                range_rows(ui, id, ranges, None);
            })
        };
        paint(&mut ranges, vec![]);
        let shapes = paint(&mut ranges, vec![]);
        let field = text_exact(&texts(&shapes), "700").center;
        click(&context, field, egui::PointerButton::Primary, |ui| {
            range_rows(ui, id, &mut ranges, None);
        });
        paint(&mut ranges, vec![egui::Event::Text("9".into())]);
        let shapes = paint(&mut ranges, vec![egui::Event::Text("9".into())]);
        let shown: Vec<String> = texts(&shapes).into_iter().map(|t| t.text).collect();
        assert!(shown.contains(&"660".to_string()), "{shown:?}");
        assert!(shown.contains(&"99".to_string()), "{shown:?}");
        assert_eq!(ranges[0], (99.0, 660.0));
    }

    #[test]
    fn painting_a_constant_does_not_destroy_the_settings_of_the_other_shapes() {
        use stokesforge_app_state::analysis::{AnalysisForm, BaselineShape, Preset};
        let context = context();
        let mut form = AnalysisForm::new(&Preset::BaselineAnchors, vec![]);
        let points = vec![(1.0, 2.0), (3.0, 4.0), (5.0, 6.0)];
        let zones = vec![(1.0, 2.0), (3.0, 4.0)];
        form.setup.baseline.points = points.clone();
        form.setup.baseline.zones = zones.clone();
        form.setup.baseline.constant_point = Some((7.0, 8.0));
        form.setup.baseline.constant_zone = Some((7.0, 9.0));
        for shape in [
            BaselineShape::Constant,
            BaselineShape::ConstantZone,
            BaselineShape::Anchors,
            BaselineShape::Zones,
        ] {
            form.setup.baseline.shape = shape;
            image(&context, vec![], |ui| {
                stokesforge_widgets::form::form(ui, "constant", |rows| {
                    super::baseline_form(rows, egui::Id::new("constant"), &mut form, None);
                });
            });
            assert_eq!(form.setup.baseline.points, points);
            assert_eq!(form.setup.baseline.zones, zones);
            assert_eq!(form.setup.baseline.constant_point, Some((7.0, 8.0)));
            assert_eq!(form.setup.baseline.constant_zone, Some((7.0, 9.0)));
        }
    }

    /// #252: the reference column is chosen under "Analysis type", in the
    /// family block, like the Baseline settings, not under the input.
    #[test]
    fn the_reference_comes_under_the_analysis_type() {
        use stokesforge_app_state::analysis::{AnalysisForm, Preset};
        use stokesforge_core::Project;
        let context = context();
        let project = Project::new("trial").unwrap();
        let tree = project.tree().clone();
        let mut form = AnalysisForm::new(&Preset::Correct, vec![]);
        let shapes = image(&context, vec![], |ui| {
            super::form_body(ui, egui::Id::new("trial"), &mut form, &tree, &[]);
        });
        let painted = texts(&shapes);
        let y = |label: String| text_exact(&painted, &label).center.y;
        let input = y(stokesforge_app_state::tr!("analysis-block-input"));
        let type_ = y(stokesforge_app_state::tr!("analysis-block-type"));
        let reference = y(stokesforge_app_state::tr!("analysis-field-reference"));
        assert!(input < type_, "Input above Analysis type");
        assert!(type_ < reference, "Reference below Analysis type");
    }

    /// The analysed series in `Book`, and a Y column `B` of workbook `Other`
    /// in the folder `Lab` (#630).
    fn aux_world() -> (
        stokesforge_core::Project,
        stokesforge_app_state::analysis::AnalysisForm,
        stokesforge_core::NodeId,
        stokesforge_core::NodeId,
    ) {
        use stokesforge_app_state::analysis::{AnalysisForm, Preset};
        use stokesforge_core::{Column, Project, SeriesRef};
        let mut project = Project::new("trial").unwrap();
        let book = project.add_workbook(project.root(), Some("Book")).unwrap();
        let sheet = project.tree().children(book).unwrap()[0];
        let y = project
            .add_column(sheet, None, Some("B"), Column::from_f64(&[1.0, 2.0, 3.0]))
            .unwrap();
        let lab = project.add_folder(project.root(), "Lab").unwrap();
        let other = project.add_workbook(lab, Some("Other")).unwrap();
        let other_sheet = project.tree().children(other).unwrap()[0];
        let reference = project
            .add_column(other_sheet, None, Some("B"), Column::from_f64(&[4.0, 5.0]))
            .unwrap();
        let form = AnalysisForm::new(
            &Preset::Correct,
            vec![SeriesRef {
                x: None,
                y,
                sigma: None,
            }],
        );
        (project, form, reference, other_sheet)
    }

    fn paint_aux(
        context: &egui::Context,
        form: &mut stokesforge_app_state::analysis::AnalysisForm,
        tree: &Tree,
        events: Vec<egui::Event>,
    ) -> Vec<egui::epaint::ClippedShape> {
        image(context, events, |ui| {
            stokesforge_widgets::form::form(ui, "aux", |rows| {
                super::aux_block(rows, egui::Id::new("aux"), form, tree);
            });
        })
    }

    /// #630: a reference set in another workbook shows its path, not
    /// "Choose a column".
    #[test]
    fn the_field_shows_a_reference_of_another_workbook() {
        let context = context();
        let (project, mut form, reference, _) = aux_world();
        form.aux = Some(stokesforge_app_state::analysis::aux_for(
            project.tree(),
            reference,
        ));
        paint_aux(&context, &mut form, project.tree(), vec![]);
        let shapes = paint_aux(&context, &mut form, project.tree(), vec![]);
        let shown: Vec<String> = texts(&shapes).into_iter().map(|t| t.text).collect();
        assert!(
            shown.contains(&"/Lab/[Other]Sheet1!B".to_string()),
            "{shown:?}"
        );
    }

    /// Types `typed` in the reference field and validates with Enter.
    fn type_in_aux(typed: &str) -> (Option<stokesforge_core::NodeId>, usize) {
        let context = context();
        let (project, mut form, _, _) = aux_world();
        let tree = project.tree().clone();
        paint_aux(&context, &mut form, &tree, vec![]);
        let shapes = paint_aux(&context, &mut form, &tree, vec![]);
        let hint = stokesforge_app_state::tr!("analysis-field-path-hint");
        let field = text_exact(&texts(&shapes), &hint).center;
        click(&context, field, egui::PointerButton::Primary, |ui| {
            stokesforge_widgets::form::form(ui, "aux", |rows| {
                super::aux_block(rows, egui::Id::new("aux"), &mut form, &tree);
            });
        });
        paint_aux(
            &context,
            &mut form,
            &tree,
            vec![egui::Event::Text(typed.into())],
        );
        paint_aux(&context, &mut form, &tree, vec![key(egui::Key::Enter)]);
        let shapes = paint_aux(&context, &mut form, &tree, vec![]);
        (form.aux.map(|a| a.y), red_frames(&shapes))
    }

    #[test]
    fn a_typed_path_sets_the_reference() {
        let (project, _, reference, _) = aux_world();
        let _ = project;
        assert_eq!(type_in_aux("/Lab/[Other]Sheet1!B").0, Some(reference));
    }

    #[test]
    fn a_typed_refused_path_leaves_the_reference_unchanged_under_a_red_frame() {
        let (aux, red) = type_in_aux("[Nowhere]Sheet1!B");
        assert_eq!(aux, None);
        assert_eq!(red, 1);
    }

    /// A frame of the Custom model field with a refused model; `focus` gives it
    /// the dialog's initial focus (no user input).
    fn model_frame(
        context: &egui::Context,
        text: &mut String,
        events: Vec<egui::Event>,
        focus: bool,
    ) -> (Vec<egui::epaint::ClippedShape>, egui::Id) {
        let mut field_id = egui::Id::NULL;
        let shapes = image(context, events, |ui| {
            let id = ui.id().with("custom_model");
            field_id = id;
            if focus {
                ui.memory_mut(|m| m.request_focus(id));
            }
            custom_model_field(ui, text, Some("The model is invalid"));
        });
        (shapes, field_id)
    }

    /// #438: the Custom model frame waits while the user edits the field; the
    /// dialog's initial focus does not count as editing.
    #[test]
    fn the_model_frame_follows_the_editing_state_of_the_field() {
        let context = context();
        let mut text = "a*x+1e400".to_string();
        let frames = |shapes: &[egui::epaint::ClippedShape]| red_frames(shapes);
        // Initial focus, no user input: the frame shows (stored model).
        let (_, id) = model_frame(&context, &mut text, vec![], true);
        let (shapes, _) = model_frame(&context, &mut text, vec![], false);
        assert!(context.memory(|m| m.has_focus(id)), "the field has focus");
        assert_eq!(frames(&shapes), 1, "initial focus shows the frame");
        // A keystroke: no frame.
        model_frame(
            &context,
            &mut text,
            vec![egui::Event::Text("1".into())],
            false,
        );
        let (shapes, _) = model_frame(&context, &mut text, vec![], false);
        assert_eq!(frames(&shapes), 0, "typing hides the frame");
        // Focus lost: the frame is back.
        context.memory_mut(|m| m.surrender_focus(id));
        model_frame(&context, &mut text, vec![], false);
        let (shapes, _) = model_frame(&context, &mut text, vec![], false);
        assert_eq!(frames(&shapes), 1, "leaving the field shows the frame");
        // Click into the unfocused field: no frame.
        let pos = egui::pos2(100.0, 12.0);
        click(&context, pos, egui::PointerButton::Primary, |ui| {
            custom_model_field(ui, &mut text, Some("The model is invalid"));
        });
        let (shapes, _) = model_frame(&context, &mut text, vec![], false);
        assert!(context.memory(|m| m.has_focus(id)), "the click focused it");
        assert_eq!(frames(&shapes), 0, "a click into the field hides the frame");
    }

    /// An empty field has no reason, so nothing is painted whatever its focus.
    #[test]
    fn an_empty_model_field_has_no_frame() {
        let context = context();
        let mut text = String::new();
        let shapes = image(&context, vec![], |ui| {
            custom_model_field(ui, &mut text, None);
        });
        assert_eq!(red_frames(&shapes), 0);
    }

    /// The optional number field of an analysis form follows its caret when
    /// the page was scrolled away (#681).
    #[test]
    fn an_analysis_number_field_scrolled_out_of_view_follows_typing() {
        let mut value = Some(1.0);
        let (field, clip) = stokesforge_ui_testkit::typed_below_the_view(|ui| {
            optional_number_response(ui, egui::Id::new("caret_follow"), &mut value).1
        });
        let gap = field.bottom() - clip.bottom();
        assert!(gap.abs() <= 6.0, "the field ends on the bottom edge: {gap}");
    }
}
