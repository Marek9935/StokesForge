//! The Axes page: the axis edited, its written range and the editors of an axis.

use super::axis_labels::{
    axis_display_rows, label_digits_row, label_every_row, label_notation_row,
};
use super::axis_scale::axis_scale_rows;
use super::axis_ticks::{
    advanced_ticks_block, axis_ticks_section, minor_ticks_rows, tick_direction_row,
};
use super::axis_title::axis_title_rows;
use super::fields::TextBasis;
use super::reference_lines::axis_reference_section;
use super::PanelBounds;
use stokesforge_app_state::cell_sides::{self, PLACES};
use stokesforge_app_state::state::PlotAxis;
use stokesforge_app_state::tr;
use stokesforge_core::Tree;
use stokesforge_plot::{AxisScale, AxisSide, AxisSpec, PlotSpec};
use stokesforge_ui_memory::{Key, Slot};
use stokesforge_widgets::color_picker::PickerEnv;
use stokesforge_widgets::form::{form, Form};
use stokesforge_widgets::tab_strip::tab_strip_left_with_reasons;
use stokesforge_widgets::target_page::{Pick, TargetPage};

pub(super) struct RangeTouchedKey;

impl Key for RangeTouchedKey {
    type Value = bool;
}

pub(super) struct AutoAskedKey;

impl Key for AutoAskedKey {
    type Value = bool;
}

pub(super) fn range_touched_id() -> egui::Id {
    egui::Id::new("stokesforge_axis_range_touched")
}

/// Did From, To or Auto of an axis page act since the last call?
pub(super) fn take_range_touched(ctx: &egui::Context) -> bool {
    Slot::<RangeTouchedKey>::take(ctx, range_touched_id()).unwrap_or(false)
}

pub(super) fn auto_asked_id() -> egui::Id {
    egui::Id::new("stokesforge_axis_auto_asked")
}

/// Did the Auto button of an axis page get clicked since the last call? The
/// editor only says so; the page that owns the whole draft computes (#529).
pub(super) fn take_auto_asked(ctx: &egui::Context) -> bool {
    Slot::<AutoAskedKey>::take(ctx, auto_asked_id()).unwrap_or(false)
}

/// The axis of the draft the page of `place` edits, with the rule of
/// [`axes_settings_page`] (an overlaid layer's top / right edits its own
/// bottom / left). `None` for a mirror side or one that is not available.
pub(super) fn target_axis(
    spec: &mut PlotSpec,
    layer: usize,
    place: PlotAxis,
) -> Option<&mut AxisSpec> {
    let side = cell_sides::sides(spec, layer)
        .into_iter()
        .find(|side| side.place == place.side())
        .filter(|side| side.available() && !side.mirror)?;
    let field = side.field?;
    let panel = spec.panels.get_mut(layer)?;
    Some(if side.own_scale {
        if field == AxisSide::Bottom {
            &mut panel.bottom
        } else {
            &mut panel.left
        }
    } else {
        panel.axis_mut(field)
    })
}

/// The field of layer `layer` that the page of `place` writes, the one
/// [`target_axis`] edits: an overlaid layer's top / right page writes its own
/// bottom / left (`SideUse::field`, `cell_sides`). `None` for a mirror side or
/// one that is not available.
pub(super) fn range_field(spec: &PlotSpec, layer: usize, place: PlotAxis) -> Option<AxisSide> {
    cell_sides::sides(spec, layer)
        .into_iter()
        .find(|side| side.place == place.side())
        .filter(|side| side.available() && !side.mirror)?
        .field
}

/// The Auto button (#529): the axis takes the range the automatic framing
/// computes now, with the user's margins, written as From / To; it does not
/// follow the data afterwards. An axis with no data stays on Auto. `true` when
/// the draft changed, so that an unchanged result is no history entry.
pub(super) fn write_auto_range(
    spec: &mut PlotSpec,
    layer: usize,
    place: PlotAxis,
    before: &AxisSpec,
    tree: &Tree,
    margins: stokesforge_render::AutoMargins,
) -> bool {
    let mut probe = spec.clone();
    if let Some(axis) = target_axis(&mut probe, layer, place) {
        axis.auto_range = true;
    }
    stokesforge_app_state::frame_sizes::freeze_ranges(tree, &mut probe, margins);
    let computed = target_axis(&mut probe, layer, place).map(|axis| axis.clone());
    let Some(axis) = target_axis(spec, layer, place) else {
        return false;
    };
    if let Some(computed) = computed {
        *axis = computed;
    }
    *axis != *before
}

/// Axes page: a vertical strip at the left chooses the side of the cell
/// (fixed), the shared editor is at its right and alone scrolls (S-L9, #393).
///
/// Always the four sides, Bottom, Left, Right, Top, on every layer (#396): an
/// axis is named where it is drawn, and a side that another layer holds is
/// greyed out with the reason in its own bubble. What each side edits is the
/// rule of [`cell_sides`] (the Object Manager asks it too). `chosen_axis` is
/// moved to a usable side when the chosen one is taken.
pub(super) fn axes_settings_page(
    ui: &mut egui::Ui,
    spec: &mut PlotSpec,
    panel_index: usize,
    chosen_axis: &mut PlotAxis,
    bounds: Option<PanelBounds>,
    env: &mut PickerEnv,
    pick: &Pick,
) -> bool {
    let sides = cell_sides::sides(spec, panel_index);
    *chosen_axis = PlotAxis::from_side(cell_sides::usable_place(
        spec,
        panel_index,
        chosen_axis.side(),
    ));
    // #169: the axes are a set of tabs (one page per axis), so the common
    // strip. #393 (S-L9): they are the secondary level under the Graph
    // Properties tabs, so a vertical strip at the left of the page; it stays
    // fixed and only the page of the axis scrolls.
    let tabs: Vec<(PlotAxis, String)> = PLACES
        .into_iter()
        .map(|place| {
            let axis = PlotAxis::from_side(place);
            (axis, axis.label())
        })
        .collect();
    let side_of = |axis: &PlotAxis| sides.iter().find(|side| side.place == axis.side()).copied();
    // The row takes the whole height left: `ui.horizontal` would hand the
    // scroll area about one row.
    let size = ui.available_size();
    let ui_ctx = &ui.ctx().clone();
    // A side click is applied after the page it leaves is drawn (#498).
    let mut picked = None;
    let commit = ui
        .allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Min), |ui| {
            tab_strip_left_with_reasons(
                ui,
                &tabs,
                *chosen_axis,
                &|axis| side_of(axis).and_then(|side| side.reason()),
                |axis| {
                    if axis != *chosen_axis {
                        pick.note();
                        picked = Some(axis);
                    }
                },
            );
            let Some(side) = side_of(chosen_axis).filter(|side| side.available()) else {
                return false;
            };
            let Some(field) = side.field else {
                return false;
            };
            ui.vertical(|ui| {
                let computed = bounds.and_then(|bounds| match field {
                    AxisSide::Bottom => bounds.bottom,
                    AxisSide::Left => bounds.left,
                    _ => bounds.right,
                });
                // The points this axis' scale hides, as the last draw counted
                // them (#684).
                let hidden = bounds.map_or((0, 0), |bounds| {
                    let h = bounds.hidden;
                    match (side.own_scale, field) {
                        // An overlaid layer's own axes are drawn at the top and
                        // on the right.
                        (true, AxisSide::Bottom) => (h.top, h.of_top),
                        (true, _) => (h.right, h.of_right),
                        (false, AxisSide::Bottom) => (h.bottom, h.of_bottom),
                        (false, AxisSide::Left) => (h.left, h.of_left),
                        (false, AxisSide::Top) => (h.top, h.of_top),
                        (false, AxisSide::Right) => (h.right, h.of_right),
                    }
                });
                let scale = TextBasis::of(spec);
                let Some(panel) = spec.panels.get_mut(panel_index) else {
                    return false;
                };
                // The unit of the top axis reads the bottom scale (#657).
                let bottom_scale = panel.bottom.scale;
                let decimal_comma = &mut spec.decimal_comma;
                stokesforge_widgets::theme::page_scroll_area()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let page = TargetPage::new((panel_index, field), pick);
                        form(ui, "plot_axis_page", |form| {
                            let mut commit = if side.mirror {
                                let unit = panel.top.derived;
                                let commit = mirror_axis_editor(
                                    form,
                                    &page,
                                    panel.axis_mut(field),
                                    env,
                                    (field == AxisSide::Top).then_some(bottom_scale),
                                );
                                // The unit goes through the one rule of
                                // the panel (#657), as in pyst.
                                if field == AxisSide::Top && panel.top.derived != unit {
                                    let chosen = std::mem::replace(&mut panel.top.derived, unit);
                                    panel.set_top_unit(chosen);
                                }
                                commit
                            } else if side.own_scale {
                                // An overlaid layer's top / right: the axis
                                // fields plus the "Own scale" of the layer.
                                let own = panel.overlay.as_mut().map(|overlay| {
                                    if field == AxisSide::Bottom {
                                        &mut overlay.x_top
                                    } else {
                                        &mut overlay.y_right
                                    }
                                });
                                let axis = if field == AxisSide::Bottom {
                                    &mut panel.bottom
                                } else {
                                    &mut panel.left
                                };
                                axis_editor(form, &page, axis, (computed, hidden), own, scale, env)
                            } else {
                                axis_editor(
                                    form,
                                    &page,
                                    panel.axis_mut(field),
                                    (computed, hidden),
                                    None,
                                    scale,
                                    env,
                                )
                            };
                            // Setting of the whole graph (#223), put under the
                            // axes display.
                            commit |= form.checkbox(
                                decimal_comma,
                                tr!("plot-axes-decimal-comma"),
                                Some(tr!("plot-axes-decimal-comma", "hint")),
                            );
                            commit
                        })
                    })
                    .inner
            })
            .inner
        })
        .inner;
    if let Some(axis) = picked {
        if !pick.refused() {
            *chosen_axis = axis;
            ui_ctx.request_repaint();
        }
    }
    commit
}

/// Edits a mirror axis (#176): it takes the scale of the opposite axis and has neither
/// its own title nor axis color; one chooses to show it, with or without
/// tick labels, and to set its ticks (like any axis,
/// each for itself).
///
/// On the top axis (`bottom_scale` is `Some`), the Advanced block also holds
/// the unit derived from the bottom axis and its title (#657).
fn mirror_axis_editor(
    form: &mut Form<'_>,
    page: &TargetPage<'_>,
    axis: &mut AxisSpec,
    env: &mut PickerEnv,
    bottom_scale: Option<AxisScale>,
) -> bool {
    form.section(tr!("plot-axes-display-section"));
    let mut commit = form.checkbox(&mut axis.mirror, tr!("plot-axes-show-mirror"), None);
    commit |= form.field(|ui| {
        ui.add_enabled(
            axis.mirror,
            egui::Checkbox::new(&mut axis.tick_labels, tr!("plot-axes-show-tick-labels")),
        )
        .on_disabled_hover_text(tr!("disabled-mirror-off"))
        .changed()
    });
    commit |= label_every_row(form, page, axis, axis.mirror);
    // A derived top axis writes its own numbers (#657), so its notation and
    // digits are its own too (#689); the bottom's factor never applies there.
    let derived = axis.mirror
        && axis.derived.is_some()
        && bottom_scale.is_some_and(|scale| scale.allows_derived_top());
    if derived {
        commit |= label_notation_row(form, axis, true);
        commit |= label_digits_row(form, page, axis, true);
    }
    form.note(tr!("plot-axes-mirror-note"));
    form.section(tr!("plot-axes-ticks-section"));
    commit |= form.field(|ui| {
        ui.add_enabled(
            axis.mirror,
            egui::Checkbox::new(&mut axis.ticks, tr!("plot-axes-show-ticks")),
        )
        .on_disabled_hover_text(tr!("disabled-mirror-off"))
        .changed()
    });
    commit |= tick_direction_row(form, axis, axis.mirror, tr!("disabled-mirror-off"));
    commit |= minor_ticks_rows(form, page, axis, axis.mirror, tr!("disabled-mirror-off"));
    commit |= advanced_ticks_block(
        form,
        page,
        axis,
        axis.mirror,
        tr!("disabled-mirror-off"),
        env,
        bottom_scale,
    );
    commit
}

/// Edits an [`AxisSpec`], in four groups: the axis title (one free text and
/// its colour, #506), its scale (logarithmic, From/To bounds: the axis direction is read
/// from their order), its display (axis, numbers, grid, color) and its
/// ticks (tick marks, direction, minor ticks, "Advanced" block). Returns `true` if the draft must be committed — see the head doc
/// of `plot_settings_window`.
fn axis_editor(
    form: &mut Form<'_>,
    page: &TargetPage<'_>,
    axis: &mut AxisSpec,
    (computed, hidden): (Option<(f64, f64)>, (usize, usize)),
    own_scale: Option<&mut bool>,
    scale: TextBasis,
    env: &mut PickerEnv,
) -> bool {
    let mut commit = false;
    commit |= axis_title_rows(form, page, axis, scale, env);
    let (scale_commit, scale_enabled) =
        axis_scale_rows(form, page, axis, (computed, hidden), own_scale);
    commit |= scale_commit;
    commit |= axis_display_rows(form, page, axis, scale, scale_enabled, env);
    commit |= axis_reference_section(form, page, axis, scale_enabled);
    commit |= axis_ticks_section(form, page, axis, env);
    commit
}

#[cfg(test)]
mod tests {
    use super::super::fields::TextBasis;
    use super::super::tests::is_painted;
    use super::super::PanelBounds;
    use super::{axes_settings_page, axis_editor};
    use stokesforge_app_state::state::PlotAxis;
    use stokesforge_app_state::tr;
    use stokesforge_plot::{PanelSpec, PlotSpec};
    use stokesforge_ui_testkit::{image, text_exact, texts, Text};
    use stokesforge_widgets::color_picker::PickerEnv;
    use stokesforge_widgets::form::form;
    use stokesforge_widgets::target_page::{Pick, TargetPage};

    fn paint_axis(
        context: &egui::Context,
        axis: &mut stokesforge_plot::AxisSpec,
        computed: Option<(f64, f64)>,
    ) -> (bool, Vec<Text>) {
        paint_axis_hiding(context, axis, computed, (0, 0))
    }

    fn paint_axis_hiding(
        context: &egui::Context,
        axis: &mut stokesforge_plot::AxisSpec,
        computed: Option<(f64, f64)>,
        hidden: (usize, usize),
    ) -> (bool, Vec<Text>) {
        let mut env = PickerEnv {
            project: Default::default(),
            user: Default::default(),
            requests: Vec::new(),
        };
        let mut commit = true;
        let painted = texts(&image(context, Vec::new(), |ui| {
            commit = form(ui, "trial", |form| {
                axis_editor(
                    form,
                    &TargetPage::keyed("trial"),
                    axis,
                    (computed, hidden),
                    None,
                    TextBasis::of(&PlotSpec::empty("")),
                    &mut env,
                )
            });
        }));
        (commit, painted)
    }

    /// #684: the note under the Type row says how many points the scale hides,
    /// and nothing when none. Witness: a note painted at 0, or never painted.
    #[test]
    fn the_type_row_is_followed_by_a_note_when_the_scale_hides_points() {
        let context = egui::Context::default();
        let mut axis = stokesforge_plot::AxisSpec::default();
        let (_, quiet) = paint_axis_hiding(&context, &mut axis, None, (0, 3));
        assert!(!is_painted(
            &quiet,
            &tr!("plot-axes-hidden-points-note", count = 2, of = 3)
        ));
        // "2 of 3": the hidden count and the points that had a value to place.
        let (_, noted) = paint_axis_hiding(&context, &mut axis, None, (2, 3));
        assert!(is_painted(
            &noted,
            "2 of 3 points are outside this scale: hidden"
        ));
        let (_, wrong) = paint_axis_hiding(&context, &mut axis, None, (2, 5));
        assert!(!is_painted(
            &wrong,
            "2 of 3 points are outside this scale: hidden"
        ));
        let (_, one) = paint_axis_hiding(&context, &mut axis, None, (1, 4));
        assert!(is_painted(
            &one,
            "1 of 4 points is outside this scale: hidden"
        ));
    }

    /// #221, #344: under Auto, From and To show the computed bounds, in
    /// display order (an inverted axis shows the upper bound first),
    /// without writing them into the spec. Witness: outside Auto, they show the typed
    /// bounds and not the computed ones.
    #[test]
    fn under_auto_from_and_to_show_the_computed_bounds_in_display_order() {
        let context = stokesforge_ui_testkit::context();
        let mut axis = stokesforge_plot::AxisSpec::default();
        assert!(axis.auto_range);
        let (commit, painted) = paint_axis(&context, &mut axis, Some((7.0, 4000.0)));
        assert!(!commit, "painting commits nothing");
        assert!(is_painted(&painted, &tr!("plot-axes-from")));
        assert!(is_painted(&painted, "4000"), "{painted:?}");
        assert!(text_exact(&painted, "7").center.x < text_exact(&painted, "4000").center.x);
        assert_eq!((axis.range_min, axis.range_max), (None, None));

        axis.inverted = true;
        let (commit, painted) = paint_axis(&context, &mut axis, Some((7.0, 4000.0)));
        assert!(!commit);
        assert!(
            text_exact(&painted, "4000").center.x < text_exact(&painted, "7").center.x,
            "inverted axis: the upper bound first"
        );
        assert_eq!((axis.range_min, axis.range_max), (None, None));

        axis.inverted = false;
        axis.auto_range = false;
        axis.range_min = Some(-5.0);
        axis.range_max = Some(8.0);
        let (_, painted) = paint_axis(&context, &mut axis, Some((7.0, 4000.0)));
        assert!(is_painted(&painted, "8"), "{painted:?}");
        assert!(!is_painted(&painted, "4000"), "{painted:?}");
    }

    /// #170, point 1 (#344): under Auto, the bound fields show the bounds the
    /// graph published — for a logarithmic axis from 1 to 1000, the values and
    /// not their logarithms — and the Auto button, already active, is grayed
    /// out: hovering it says why. The shell half asserts what the graph
    /// publishes (`graph_window`).
    #[test]
    fn bound_fields_show_the_bounds_and_the_grayed_auto_button_says_why() {
        let context = stokesforge_ui_testkit::context();
        stokesforge_widgets::theme::install(&context);
        context.all_styles_mut(|style| style.interaction.tooltip_delay = 0.0);
        let bounds = PanelBounds {
            index: 0,
            bottom: Some((1.0, 1000.0)),
            ..Default::default()
        };
        let mut panel = PanelSpec::at(0, 0);
        panel.bottom.scale = stokesforge_plot::AxisScale::Log;
        assert!(panel.bottom.auto_range, "precondition: automatic scale");
        let mut env = PickerEnv {
            project: Default::default(),
            user: Default::default(),
            requests: Vec::new(),
        };
        let mut paint = |panel: &mut PanelSpec, pointer: Option<egui::Pos2>| {
            let mut axis = PlotAxis::Bottom;
            let mut spec = PlotSpec::empty("Figure")
                .with_panels(stokesforge_plot::Panels::new(vec![panel.clone()]));
            let events = pointer.map(egui::Event::PointerMoved).into_iter().collect();
            let shapes = image(&context, events, |ui| {
                axes_settings_page(
                    ui,
                    &mut spec,
                    0,
                    &mut axis,
                    Some(bounds),
                    &mut env,
                    &Pick::default(),
                );
            });
            if let Some(edited) = spec.panels.first() {
                *panel = edited.clone();
            }
            texts(&shapes)
        };
        // The form grid is measured on the first frame.
        paint(&mut panel, None);
        let painted = paint(&mut panel, None);
        assert!(
            painted.iter().any(|t| t.text == "1000"),
            "the published upper bound is displayed: {:?}",
            painted.iter().map(|t| &t.text).collect::<Vec<_>>()
        );
        // The Auto button stays enabled (#529) and hovering says what it does.
        let reason = tr!("plot-axes-from-auto", "hint");
        assert!(
            !painted.iter().any(|t| t.text == reason),
            "witness: without hovering, no explanation"
        );
        let button = text_exact(&painted, &tr!("plot-axes-from-auto")).center;
        let mut seen = Vec::new();
        for _ in 0..4 {
            seen = paint(&mut panel, Some(button));
        }
        assert!(
            seen.iter().any(|t| t.text == reason),
            "hovering the Auto button says what it does: {:?}",
            seen.iter().map(|t| &t.text).collect::<Vec<_>>()
        );
        assert_eq!(
            panel.bottom.range_max, None,
            "nothing is written without a gesture"
        );
    }

    /// The axis editor paints the tick rows and the direction choice (the
    /// first half of the shell's window test of the same name).
    #[test]
    fn the_full_axis_editor_paints_its_ticks_and_their_direction() {
        let context = stokesforge_ui_testkit::context();
        let mut axis = stokesforge_plot::AxisSpec::default();
        let (_, painted) = paint_axis(&context, &mut axis, None);
        assert!(is_painted(&painted, &tr!("plot-axes-show-ticks")));
        assert!(is_painted(&painted, &tr!("plot-axes-tick-direction")));
    }
}
