//! The « Color bar » section of the Legend tab of the graph properties window
//! (#499, step C; #510): a folded section with four sub-blocks. « Groups » (a
//! table: the box that puts a group on the bar, its gradient and its range),
//! « Breaks » (the label of the break between two neighbours on the bar and
//! the chaining, only with two groups or more), « Value » (source and scale)
//! and « Look » (position, orientation, ticks, title, font and size). Graph Properties
//! sets the objects drawn on the figure, the bar included; the Series window
//! keeps the gradient of a group.
//!
//! The page edits the draft (`PanelSpec::color_bar`) in place, like the legend
//! tab; a bar edit alone is one history entry `history-plot-color-bar` (see
//! `AppState::commit_plot_edit`). A layer with no bar shows the page with
//! « Show color bar » unticked and the other rows greyed with their reason.

use stokesforge_core::resolve::resolve_panel;
use stokesforge_core::{NodeId, Tree};
use stokesforge_plot::{
    ColorBarOrientation, ColorBarPosition, ColorBarScale, ColorBarSegment, ColorBarSpec,
    ColorBarTicks, ColorBarValue, PanelSpec, GRADIENT_PRESETS,
};

use stokesforge_app_state::object_manager::group_title;
use stokesforge_app_state::quantities;
use stokesforge_app_state::tr;
use stokesforge_ui_memory::{Key, Slot};
use stokesforge_widgets::number_field::{auto_number_field, auto_number_field_effective};

use super::plot_settings::formula_field;
use stokesforge_widgets::form::{choice, form, ChoiceOption, Form};

/// Whether the color bar was shown the previous pass (#715).
struct BarWasShownKey;
impl Key for BarWasShownKey {
    type Value = bool;
}

/// What the page asks of the panel once the form is painted.
#[derive(Default)]
struct Intent {
    /// A group to put on the bar (`true`) or take off it (`false`).
    toggle: Option<(u32, bool)>,
}

/// Puts `group` on the bar of `panel` (creating or showing the bar) and makes
/// sure its curves have a gradient to be coloured with: a group that retains
/// none gets the first preset, in the same edit (#499). True if anything
/// changed.
pub(super) fn put_group_on_bar(panel: &mut PanelSpec, group: u32) -> bool {
    let mut changed = false;
    let bar = panel.color_bar.get_or_insert_with(ColorBarSpec::default);
    if !bar.visible {
        bar.visible = true;
        changed = true;
    }
    if bar.segment_of(group).is_none() {
        bar.segments.push(ColorBarSegment::new(group));
        changed = true;
    }
    if panel.group_gradient(group).is_none() {
        let first: Vec<&str> = GRADIENT_PRESETS[0].stops.to_vec();
        changed |= panel.set_group_gradient(group, &first);
    }
    changed
}

/// Takes `group` off the bar of `panel`. True if it was on it.
pub(super) fn take_group_off_bar(panel: &mut PanelSpec, group: u32) -> bool {
    panel
        .color_bar
        .as_mut()
        .is_some_and(|bar| bar.remove_group(group))
}

/// A choice among a keyed enum's `CHOICES`, with its unknown stored value kept
/// visible and selected.
fn keyed_choice<T: Clone + PartialEq>(
    ui: &mut egui::Ui,
    id_salt: &'static str,
    value: &mut T,
    choices: &[T],
    label: impl Fn(&T) -> String,
    unknown: Option<&T>,
) -> bool {
    let mut options: Vec<ChoiceOption<T>> = choices
        .iter()
        .map(|candidate| ChoiceOption::new(candidate.clone(), label(candidate)))
        .collect();
    if let Some(unknown) = unknown {
        options.push(ChoiceOption::new(
            unknown.clone(),
            tr!("plot-color-bar-unknown"),
        ));
    }
    choice(ui, id_salt, value, &options)
}

fn value_label(value: &ColorBarValue) -> String {
    match value {
        ColorBarValue::XPrime => tr!("legend-text-from-x-prime"),
        ColorBarValue::Comments => tr!("legend-text-from-comments"),
        ColorBarValue::LongName => tr!("legend-text-from-long-name"),
        ColorBarValue::ShortName => tr!("legend-text-from-short-name"),
        ColorBarValue::Units => tr!("legend-text-from-units"),
        ColorBarValue::Unknown(_) => tr!("plot-color-bar-unknown"),
    }
}

fn position_label(position: &ColorBarPosition) -> String {
    match position {
        ColorBarPosition::TopLeft => tr!("plot-legend-top-left"),
        ColorBarPosition::TopRight => tr!("plot-legend-top-right"),
        ColorBarPosition::BottomLeft => tr!("plot-legend-bottom-left"),
        ColorBarPosition::BottomRight => tr!("plot-legend-bottom-right"),
        ColorBarPosition::Below => tr!("plot-color-bar-position-below"),
        ColorBarPosition::Right => tr!("plot-color-bar-position-right"),
        ColorBarPosition::Unknown(_) => tr!("plot-color-bar-unknown"),
    }
}

/// The unknown stored value of a keyed enum, if it is one.
macro_rules! unknown_of {
    ($value:expr, $enum:ident) => {
        match &$value {
            value @ $enum::Unknown(_) => Some(value.clone()),
            _ => None,
        }
    };
}

/// The « Color bar » section at the bottom of the Legend tab: a collapsing
/// header, **closed** unless the layer's bar is shown (it then opens by
/// itself, also when the bar becomes visible while the page is up).
/// `unfold` forces it open and scrolls it into view (opened from the bar's
/// double-click). Returns `true` if the draft must be committed.
pub(super) fn color_bar_section(
    ui: &mut egui::Ui,
    panel: &mut PanelSpec,
    tree: &Tree,
    row_columns: &[(NodeId, String)],
    unfold: bool,
    scale: super::plot_settings::TextBasis,
) -> bool {
    let shown = panel.color_bar.as_ref().is_some_and(|bar| bar.visible);
    let was_shown_id = ui.make_persistent_id("color_bar_section_was_shown");
    let was_shown = Slot::<BarWasShownKey>::get(ui.ctx(), was_shown_id);
    Slot::<BarWasShownKey>::set(ui.ctx(), was_shown_id, shown);
    ui.add_space(ui.spacing().item_spacing.y * 2.0);
    let mut header = egui::CollapsingHeader::new(tr!("plot-color-bar-section"))
        .id_salt("color_bar_section")
        .default_open(shown);
    if unfold || (shown && was_shown == Some(false)) {
        header = header.open(Some(true));
    }
    let mut commit = false;
    let response = header.show(ui, |ui| {
        commit = color_bar_editor(ui, panel, tree, row_columns, scale);
    });
    if unfold {
        response
            .header_response
            .scroll_to_me(Some(egui::Align::TOP));
    }
    commit
}

/// Edits the colour bar of `panel`. Returns `true` if the draft must be
/// committed — see the head doc of `plot_settings_window`.
pub(super) fn color_bar_editor(
    ui: &mut egui::Ui,
    panel: &mut PanelSpec,
    tree: &Tree,
    row_columns: &[(NodeId, String)],
    scale: super::plot_settings::TextBasis,
) -> bool {
    // The legend's font: what the bar's empty Font and Size follow (#614).
    let legend_font = panel.legend.font.clone();
    // A layer with no bar shows a hidden, empty one.
    let baseline = panel.color_bar.clone().unwrap_or_else(|| ColorBarSpec {
        visible: false,
        ..ColorBarSpec::default()
    });
    let mut bar = baseline.clone();
    let groups: Vec<(u32, String)> = panel
        .group_ids()
        .into_iter()
        .map(|id| (id, group_title(panel, id)))
        .collect();
    let (missing, preview) = if bar.visible {
        let resolved = resolve_panel(tree, panel);
        (
            stokesforge_render::color_bar::missing_value_count(&resolved),
            stokesforge_render::color_bar::bar_segments(&resolved),
        )
    } else {
        (0, Vec::new())
    };
    let mut intent = Intent::default();
    let colors: Vec<Vec<String>> = groups
        .iter()
        .map(|(id, _)| group_swatch_colors(panel, *id))
        .collect();

    let commit = form(ui, "plot_color_bar_page", |form| {
        let mut commit = form.checkbox(
            &mut bar.visible,
            tr!("plot-color-bar-show"),
            Some(tr!("plot-color-bar-show", "hint")),
        );
        let shown = bar.visible;
        color_bar_preview(form.ui(), &bar, &preview, &groups);
        let rows = form.enabled(shown, |form| {
            groups_block(form, &mut bar, &groups, &colors, &mut intent, &mut commit);
            breaks_block(form, &mut bar, &groups, &mut commit);
            value_section(form, &mut bar, row_columns, missing, &mut commit);
            layout_section(form, &mut bar, &legend_font, scale, &mut commit);
            commit
        });
        if !shown {
            rows.response
                .on_disabled_hover_text(tr!("disabled-color-bar-off"));
        }
        commit |= rows.inner;
        commit
    });

    let mut commit = commit;
    // The segments follow the graph's order, whatever the file stored.
    let order: Vec<u32> = groups.iter().map(|(id, _)| *id).collect();
    let bar = bar.in_graph_order(&order).into_owned();
    if bar != baseline {
        panel.color_bar = Some(bar);
    }
    if let Some((group, on)) = intent.toggle {
        if on {
            put_group_on_bar(panel, group);
        } else {
            take_group_off_bar(panel, group);
        }
        commit = true;
    }
    commit
}

/// Height of the strip of the preview, in points.
const PREVIEW_STRIP: f32 = 20.0;
/// Slices of the gradient painted in one segment of the preview.
const PREVIEW_SLICES: usize = 24;
/// Room kept on each side for the half of an end label.
const PREVIEW_INSET: f32 = 14.0;
/// Height of a row of small text above and below the strip.
const PREVIEW_ROW: f32 = 13.0;

/// A schematic of the bar under « Show color bar » (#510): one strip, a
/// segment per group on the bar in graph order, each with its gradient and a
/// width proportional to its drawn range on the bar's scale (the renderer's
/// own `segment_extents`), the group names above, the ticks of the bar's own
/// « Ticks » setting (the renderer's own `tick_marks`: ends and breaks, or
/// automatic) and the break labels under them, as plain text. Nothing when no
/// segment can be drawn.
fn color_bar_preview(
    ui: &mut egui::Ui,
    bar: &ColorBarSpec,
    segments: &[stokesforge_render::color_bar::BarSegment],
    groups: &[(u32, String)],
) {
    use stokesforge_render::color_bar::{segment_extents, tick_marks, Anchor};
    if !bar.visible || segments.is_empty() {
        return;
    }
    let with_labels = segments[..segments.len() - 1]
        .iter()
        .any(|segment| !segment.label.is_empty());
    let height =
        PREVIEW_ROW * 2.0 + PREVIEW_STRIP + if with_labels { PREVIEW_ROW } else { 0.0 } + 4.0;
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let length = (width - 2.0 * PREVIEW_INSET).floor().max(1.0) as i32;
    let (starts, lens) = segment_extents(&bar.scale.effective(), segments, length);
    let painter = ui.painter_at(rect);
    let small = egui::FontId::proportional(10.0);
    let ink = ui.visuals().text_color();
    let dim = ui.visuals().weak_text_color();
    let strip_top = rect.top() + PREVIEW_ROW;
    let x = |u: f32| rect.left() + PREVIEW_INSET + u;
    for ((segment, start), len) in segments.iter().zip(&starts).zip(&lens) {
        let strip = egui::Rect::from_min_size(
            egui::pos2(x(*start as f32), strip_top),
            egui::vec2(*len as f32, PREVIEW_STRIP),
        );
        let colors = stokesforge_plot::gradient_colors(&segment.stops, PREVIEW_SLICES);
        stokesforge_widgets::color_picker::paint_gradient_at(&painter, strip, &colors);
        if let Some((_, title)) = groups.iter().find(|(id, _)| *id == segment.group) {
            // Centred on the segment, kept inside the preview.
            let galley = painter.layout_no_wrap(title.clone(), small.clone(), dim);
            let half = galley.size().x / 2.0;
            let centre = strip.center().x.clamp(
                rect.left() + half,
                (rect.right() - half).max(rect.left() + half),
            );
            painter.galley(egui::pos2(centre - half, rect.top()), galley, dim);
        }
    }
    let below = strip_top + PREVIEW_STRIP + 2.0;
    // The ticks the bar itself draws (#510 trial: « les graduations doivent
    // être aussi présentes »), whatever its « Ticks » setting.
    for (pixel, text, anchor) in tick_marks(bar, segments, &starts, &lens) {
        let at = x(pixel as f32);
        painter.line_segment(
            [egui::pos2(at, strip_top), egui::pos2(at, below)],
            egui::Stroke::new(1.0, ink),
        );
        let align = match anchor {
            Anchor::Centre => egui::Align2::CENTER_TOP,
            Anchor::Before => egui::Align2::RIGHT_TOP,
            Anchor::After => egui::Align2::LEFT_TOP,
        };
        painter.text(egui::pos2(at, below), align, text, small.clone(), ink);
    }
    for (index, segment) in segments[..segments.len() - 1].iter().enumerate() {
        if segment.label.is_empty() {
            continue;
        }
        let gap =
            starts[index] + lens[index] + (starts[index + 1] - starts[index] - lens[index]) / 2;
        painter.text(
            egui::pos2(x(gap as f32), below + PREVIEW_ROW),
            egui::Align2::CENTER_TOP,
            &segment.label,
            small.clone(),
            dim,
        );
    }
}

/// The groups of the bar that are followed by another one, in graph order
/// (`order`): each carries the label of the break between the two. None for
/// the last group on the bar; the label of a group is kept in its segment, so
/// it comes back when a group removed after it is ticked again (#499).
pub(super) fn groups_with_a_break(bar: &ColorBarSpec, order: &[u32]) -> Vec<u32> {
    let on_bar: Vec<u32> = order
        .iter()
        .copied()
        .filter(|group| bar.segment_of(*group).is_some())
        .collect();
    on_bar
        .split_last()
        .map(|(_, rest)| rest.to_vec())
        .unwrap_or_default()
}

/// The colours a group is drawn with in the table: its gradient, else the
/// colour of its first curve (a plain swatch).
fn group_swatch_colors(panel: &PanelSpec, group: u32) -> Vec<String> {
    match panel.group_gradient(group) {
        Some(stops) => stokesforge_plot::gradient_colors(stops, SWATCH_STEPS),
        None => panel
            .group_members(group)
            .first()
            .map(|first| vec![panel.series[*first].line.color.clone()])
            .unwrap_or_default(),
    }
}

/// Slices of the gradient swatch of a group in the table.
const SWATCH_STEPS: usize = 12;

/// « Groups »: one row per group of the layer, in graph order: the box that
/// puts it on the bar (with its name), its gradient, and its range, which
/// only a group on the bar can have.
fn groups_block(
    form: &mut Form<'_>,
    bar: &mut ColorBarSpec,
    groups: &[(u32, String)],
    colors: &[Vec<String>],
    intent: &mut Intent,
    commit: &mut bool,
) {
    form.section(tr!("plot-color-bar-groups-section"));
    if groups.is_empty() {
        form.note_dimmed(tr!("plot-color-bar-no-series-groups"));
        return;
    }
    let hint_auto = tr!("common-auto");
    form.ui().push_id("color_bar_groups_table", |ui| {
        egui::Grid::new("color_bar_groups")
            .num_columns(4)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                // The column heads of the two range fields, once.
                ui.label("");
                ui.label("");
                ui.label(stokesforge_widgets::theme::secondary_text(tr!(
                    "plot-axes-from"
                )));
                ui.label(stokesforge_widgets::theme::secondary_text(tr!(
                    "analysis-field-to"
                )));
                ui.end_row();
                for ((group, title), swatch) in groups.iter().zip(colors) {
                    let group = *group;
                    let on_bar = bar.segment_of(group).is_some();
                    let mut ticked = on_bar;
                    let tick = stokesforge_widgets::hover_help::help_beside(
                        ui,
                        tr!("plot-color-bar-group-on", "hint"),
                        |ui| ui.checkbox(&mut ticked, title.as_str()).changed(),
                    );
                    if tick {
                        intent.toggle = Some((group, ticked));
                    }
                    stokesforge_widgets::color_picker::gradient_swatch(ui, swatch);
                    let mut none = (None, None);
                    let range = match bar.segments.iter_mut().find(|s| s.group == group) {
                        Some(segment) => (&mut segment.from, &mut segment.to),
                        None => (&mut none.0, &mut none.1),
                    };
                    let fields = [("color_bar_from", range.0), ("color_bar_to", range.1)];
                    for (salt, value) in fields {
                        let field = ui.add_enabled_ui(on_bar, |ui| {
                            auto_number_field(
                                ui,
                                (salt, group),
                                value,
                                &quantities::COLOR_BAR_BOUND,
                                &hint_auto,
                            )
                            .changed
                        });
                        if !on_bar {
                            field
                                .response
                                .on_disabled_hover_text(tr!("disabled-color-bar-group-off"));
                        }
                        *commit |= field.inner;
                    }
                    ui.end_row();
                }
            });
    });
}

/// « Breaks »: only with two groups on the bar or more. One row per break,
/// named by its two neighbours, with its label (kept with the left group);
/// then the chaining of the segments.
fn breaks_block(
    form: &mut Form<'_>,
    bar: &mut ColorBarSpec,
    groups: &[(u32, String)],
    commit: &mut bool,
) {
    let order: Vec<u32> = groups.iter().map(|(id, _)| *id).collect();
    let lefts = groups_with_a_break(bar, &order);
    if lefts.is_empty() {
        return;
    }
    form.section(tr!("plot-color-bar-breaks-section"));
    let on_bar: Vec<u32> = order
        .iter()
        .copied()
        .filter(|group| bar.segment_of(*group).is_some())
        .collect();
    let title_of = |id: u32| {
        groups
            .iter()
            .find(|(group, _)| *group == id)
            .map(|(_, title)| title.clone())
            .unwrap_or_default()
    };
    for (left, right) in lefts.iter().zip(on_bar.iter().skip(1)) {
        let name = tr!(
            "plot-color-bar-break-between",
            left = title_of(*left),
            right = title_of(*right)
        );
        form.ui().label(stokesforge_widgets::theme::bold(name));
        if let Some(segment) = bar.segments.iter_mut().find(|s| s.group == *left) {
            *commit |= formula_field(
                form,
                &tr!("plot-color-bar-group-break"),
                &tr!("plot-color-bar-group-break", "hint"),
                &mut segment.label,
            );
        }
    }
    *commit |= form.checkbox(
        &mut bar.chain,
        tr!("plot-color-bar-chain"),
        Some(tr!("plot-color-bar-chain", "hint")),
    );
}

/// Where the value comes from, how it maps onto the gradient, and the curves
/// left without one.
fn value_section(
    form: &mut Form<'_>,
    bar: &mut ColorBarSpec,
    row_columns: &[(NodeId, String)],
    missing: usize,
    commit: &mut bool,
) {
    form.section(tr!("plot-color-bar-value-section"));
    let unknown = unknown_of!(bar.value, ColorBarValue);
    *commit |= form.row(tr!("plot-color-bar-value-from"), |ui| {
        let changed = keyed_choice(
            ui,
            "color_bar_value_from",
            &mut bar.value,
            ColorBarValue::CHOICES,
            value_label,
            unknown.as_ref(),
        );
        stokesforge_widgets::hover_help::help_text(ui, tr!("plot-color-bar-value-from", "hint"));
        changed
    });
    if !row_columns.is_empty() {
        #[derive(Clone, Copy, PartialEq)]
        enum RowValue {
            None,
            Column,
        }
        let mut mode = if bar.row_column.is_some() {
            RowValue::Column
        } else {
            RowValue::None
        };
        let changed = form.row(tr!("plot-legend-row-text"), |ui| {
            choice(
                ui,
                "color_bar_row_value",
                &mut mode,
                &[
                    ChoiceOption::new(RowValue::None, tr!("plot-color-bar-row-none")),
                    ChoiceOption::new(RowValue::Column, tr!("plot-legend-row-column-value")),
                ],
            )
        });
        if changed {
            bar.row_column = match mode {
                RowValue::None => None,
                RowValue::Column => bar.row_column.or(row_columns.first().map(|(id, _)| *id)),
            };
            *commit = true;
        }
        if let Some(chosen) = bar.row_column.as_mut() {
            let selected = row_columns
                .iter()
                .find(|(id, _)| id == chosen)
                .map_or_else(String::new, |(_, name)| name.clone());
            *commit |= form.row(tr!("plot-legend-row-column"), |ui| {
                let mut picked = false;
                egui::ComboBox::from_id_salt("color_bar_row_column")
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        for (id, name) in row_columns {
                            picked |= ui.selectable_value(chosen, *id, name).clicked();
                        }
                    });
                picked
            });
        }
    }
    let unknown = unknown_of!(bar.scale, ColorBarScale);
    *commit |= form.row(tr!("plot-color-bar-scale"), |ui| {
        let changed = keyed_choice(
            ui,
            "color_bar_scale",
            &mut bar.scale,
            ColorBarScale::CHOICES,
            |scale| match scale {
                ColorBarScale::Log => tr!("plot-color-bar-scale-log"),
                ColorBarScale::Linear => tr!("plot-color-bar-scale-linear"),
                ColorBarScale::Unknown(_) => tr!("plot-color-bar-unknown"),
            },
            unknown.as_ref(),
        );
        stokesforge_widgets::hover_help::help_text(ui, tr!("plot-color-bar-scale-log", "hint"));
        changed
    });
    if missing > 0 {
        form.note_dimmed(tr!("plot-color-bar-no-value", count = missing));
    }
}

/// Position, orientation, ticks and title.
fn layout_section(
    form: &mut Form<'_>,
    bar: &mut ColorBarSpec,
    legend_font: &stokesforge_plot::TextFont,
    scale: super::plot_settings::TextBasis,
    commit: &mut bool,
) {
    form.section(tr!("plot-color-bar-look-section"));
    // A dragged bar's anchor wins over the position: the list then shows
    // « Dragged », and choosing any place (even the one it names) drops it.
    let mut shown: Option<ColorBarPosition> = if bar.anchor.is_some() {
        None
    } else {
        Some(bar.position.clone())
    };
    let mut options: Vec<ChoiceOption<Option<ColorBarPosition>>> = ColorBarPosition::CHOICES
        .iter()
        .map(|place| ChoiceOption::new(Some(place.clone()), position_label(place)))
        .collect();
    if bar.anchor.is_some() {
        options.insert(
            0,
            ChoiceOption::new(None, tr!("plot-color-bar-position-dragged")),
        );
    }
    if matches!(bar.position, ColorBarPosition::Unknown(_)) && bar.anchor.is_none() {
        options.push(ChoiceOption::new(
            Some(bar.position.clone()),
            tr!("plot-color-bar-unknown"),
        ));
    }
    let picked = form.row(tr!("plot-color-bar-position"), |ui| {
        choice(ui, "color_bar_position", &mut shown, &options)
    });
    if picked {
        if let Some(place) = shown {
            bar.position = place;
            bar.anchor = None;
            *commit = true;
        }
    }
    // Below / Right force the orientation (unless the bar was dragged):
    // the choice shows what is drawn, greyed with its reason.
    let forced = forced_orientation(bar);
    let mut shown = forced.clone().unwrap_or_else(|| bar.orientation.clone());
    let unknown = unknown_of!(shown, ColorBarOrientation);
    let row = form.enabled(forced.is_none(), |form| {
        form.row(tr!("plot-color-bar-orientation"), |ui| {
            keyed_choice(
                ui,
                "color_bar_orientation",
                &mut shown,
                ColorBarOrientation::CHOICES,
                |orientation| match orientation {
                    ColorBarOrientation::Vertical => tr!("plot-color-bar-orientation-vertical"),
                    ColorBarOrientation::Horizontal => {
                        tr!("plot-color-bar-orientation-horizontal")
                    }
                    ColorBarOrientation::Unknown(_) => tr!("plot-color-bar-unknown"),
                },
                unknown.as_ref(),
            )
        })
    });
    if forced.is_some() {
        row.response
            .on_disabled_hover_text(tr!("plot-color-bar-orientation", "disabled"));
    } else if row.inner {
        bar.orientation = shown;
        *commit = true;
    }
    let unknown = unknown_of!(bar.ticks, ColorBarTicks);
    *commit |= form.row(tr!("plot-color-bar-ticks"), |ui| {
        keyed_choice(
            ui,
            "color_bar_ticks",
            &mut bar.ticks,
            ColorBarTicks::CHOICES,
            |ticks| match ticks {
                ColorBarTicks::Auto => tr!("plot-color-bar-ticks-auto"),
                ColorBarTicks::Breaks => tr!("plot-color-bar-ticks-breaks"),
                ColorBarTicks::Unknown(_) => tr!("plot-color-bar-unknown"),
            },
            unknown.as_ref(),
        )
    });
    *commit |= formula_field(
        form,
        &tr!("plot-color-bar-title"),
        &tr!("plot-color-bar-title", "hint"),
        &mut bar.title,
    );
    // The bar's own font (#614): empty = the legend's, then the size of the
    // axis tick labels (the title, the size of the axis titles).
    *commit |= form.row(tr!("format-font"), |ui| {
        super::plot_settings::font_row(ui, "color_bar_font", &mut bar.font.family)
    });
    let auto_size = legend_font
        .size
        .unwrap_or_else(|| scale.auto_size(stokesforge_plot::TextRole::Label));
    *commit |= form.row(tr!("plot-text-size"), |ui| {
        auto_number_field_effective(
            ui,
            "color_bar_font_size",
            &mut bar.font.size,
            &quantities::TEXT_FORMAT_SIZE,
            &tr!(
                "common-value-auto",
                value = stokesforge_widgets::number_field::format_value(
                    auto_size,
                    quantities::TEXT_FORMAT_SIZE.decimals
                )
            ),
            Some(auto_size),
        )
        .changed
    });
}

/// The orientation the place forces, if it does: Below is horizontal, Right
/// vertical, unless the bar was dragged (its place is then its own).
pub(super) fn forced_orientation(bar: &ColorBarSpec) -> Option<ColorBarOrientation> {
    if bar.anchor.is_some() {
        return None;
    }
    match bar.position.effective() {
        ColorBarPosition::Below => Some(ColorBarOrientation::Horizontal),
        ColorBarPosition::Right => Some(ColorBarOrientation::Vertical),
        _ => None,
    }
}
