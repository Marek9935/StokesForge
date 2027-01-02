//! Series properties page (#177-#179): the separate window, opened by
//! double-clicking a curve or its row in the Object Manager, which sets the
//! series of a layer (list on the left, settings on the right) and their
//! **groups**. A group is the set of series plotted together
//! ([`stokesforge_plot::PanelSpec::push_series_batch`]) or gathered by hand;
//! it sets their common style and spreads a color gradient over them.
//!
//! The window is that of [`super::plot_settings`] (same draft, same
//! validation, same history macro): [`PlotSettingsTab::Series`] no longer
//! appears in the graph's tab strip, it chooses this page. **The selection in
//! the list chooses the page** (#510): a group header opens the **group page**
//! (its name, its gradient, and the line and symbol
//! of all its curves), a curve opens the **curve page** (its own fields, its
//! group membership, and its own line and symbol). The common style is
//! **written into each series**: no exception flag to keep track of, and
//! "Leave Group" gives a series back to itself.
//!
//! **Several curves** can be selected in the list (#705), with the click rule
//! of the Project Manager (`click_select`: Ctrl toggles, Shift takes the range
//! from the anchor). The set lives in `PlotEdit::series_click` (never in egui
//! memory); the lead, the curve last clicked, is `selected`, and the pages edit
//! it alone. A selected row drags the whole set, an unselected row goes alone
//! and becomes the selection; Move Up / Move Down move the set as a block.
//! **Group headers** are selected the same way (`PlotEdit::group_click`, one
//! kind at a time: a header click on a curve page replaces the curves), drag
//! as a block and move one step together. The pure rules (click rule, grab,
//! block placement, group order) are those of the Object Manager
//! (`click_select`, `object_drag`); the two lists differ only in what they act
//! on, the model through actions there, this draft here, and the gesture table
//! of `stokesforge-ui-testkit` runs on both.
//!
//! Color gradients (#178): built in, saved in the project or for the user
//! (same pattern as colors, `SavedColors::gradients`), or custom; they are
//! deleted from the same list.
//!
//! [`PlotSettingsTab::Series`]: stokesforge_app_state::state::PlotSettingsTab::Series

use stokesforge_core::compose::{self, AxisTarget};
use stokesforge_core::{NodeId, Tree};
use stokesforge_plot::{
    gradient_colors, PanelSpec, PlotSpec, SavedColors, SeriesSlot, SeriesSpec, GRADIENT_PRESETS,
};

use stokesforge_app_state::cell_sides;
use stokesforge_app_state::click_select::{self, Click, ClickState};
use stokesforge_app_state::object_drag::{
    at_origin, gather_block_panel, group_order, groups_can_move, move_block, step_block_panel,
    step_panel, Block, DragItem, DropOver,
};
use stokesforge_app_state::object_manager::group_title;
use stokesforge_app_state::state::{series_list_entry, Action, SaveTarget, SeriesPage, SideMove};
use stokesforge_app_state::tr;
use stokesforge_ui_memory::{Key, Slot};
use stokesforge_widgets::color_picker::{
    color_field, gradient_strip, gradient_swatch, ColorUsage, PickerEnv,
};
use stokesforge_widgets::target_page::{Pick, TargetPage};
use stokesforge_widgets::theme;

use super::plot_settings::{
    series_curve_editor, series_group_editor, series_style_editor, LayerSides,
};
use stokesforge_shared_pieces::object_dnd::{self, Hover, Live};
use stokesforge_widgets::empty_state::empty_state;
use stokesforge_widgets::form::{form, ChoiceOption, Form};
use stokesforge_widgets::hover_help::help_text;
use stokesforge_widgets::list_row::{
    list_row_draggable, list_row_draggable_dimmed, raise_to_list_row_height, restore_row_height,
    with_list_row_height,
};
use stokesforge_widgets::reorder_list::reorder_row_badged;

/// Width of the series list, on the left.
const LIST_WIDTH: f32 = 190.0;
/// Height taken off the list for the Move Up / Move Down row.
const LIST_FOOTER: f32 = 34.0;
/// Starting stops of a custom color gradient: from blue to red.
const CUSTOM_STOPS: [&str; 2] = ["#0000ff", "#ff0000"];
/// Number of samples in the preview of a color gradient.
const PREVIEW_STEPS: usize = 24;
/// Number of samples in the swatch of a list entry.
const ENTRY_STEPS: usize = 12;

/// The entries of egui memory this page keeps (#715), each under its own private
/// key: the group name being typed and the four of the gradient editor.
struct GroupNameKey;
impl Key for GroupNameKey {
    type Value = String;
}
struct GradientChoiceKey;
impl Key for GradientChoiceKey {
    type Value = GradientChoice;
}
struct GradientStopsKey;
impl Key for GradientStopsKey {
    type Value = Vec<String>;
}
struct GradientNameKey;
impl Key for GradientNameKey {
    type Value = String;
}
struct GradientTargetKey;
impl Key for GradientTargetKey {
    type Value = SaveTarget;
}

/// The color gradient chosen in the list (window state, never written to the model).
#[derive(Debug, Clone, PartialEq, Eq)]
enum GradientChoice {
    /// A built-in color gradient: rank in `GRADIENT_PRESETS`.
    Preset(usize),
    /// A saved color gradient: where and under what name.
    Saved(SaveTarget, String),
    /// The stops entered in the window.
    Custom,
}

/// The curve or group a Y axis choice moves (#769).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Moved {
    Curve(usize),
    Group(u32),
}

/// The Y side of the shown layer and the move its page asks for: a move
/// changes the layers of the graph, which the page of one layer cannot do.
#[derive(Debug, Default)]
pub(super) struct SideState {
    sides: LayerSides,
    layer: usize,
    asked: Option<(Moved, AxisTarget)>,
}

impl SideState {
    pub(super) fn of(spec: &PlotSpec, layer: usize) -> Self {
        Self {
            sides: LayerSides::of(spec, layer),
            layer,
            asked: None,
        }
    }

    /// Moves what the page asked for in the draft, a new right axis taking the
    /// mirror of its side in the same edit. Going back before OK leaves nothing
    /// behind: `moves` holds what was done since the window opened. Returns
    /// where the page and the selection follow to.
    pub(super) fn apply(
        self,
        spec: &mut PlotSpec,
        moves: &mut Vec<SideMove>,
    ) -> Option<SeriesPage> {
        let (moved, target) = self.asked?;
        // Straight back, nothing edited since: the draft as it was.
        let back_to = match target {
            AxisTarget::Left => Some(compose::overlay_base(spec, self.layer)),
            AxisTarget::Right(layer) => Some(layer),
            AxisTarget::NewRight => None,
        };
        let straight_back = moves.last().is_some_and(|last| {
            let (layer, lead, group) = last.to;
            layer == self.layer
                && moved == group.map_or(Moved::Curve(lead), Moved::Group)
                && back_to == Some(last.from.0)
                && last.after == *spec
        });
        if straight_back {
            let last = moves.pop()?;
            *spec = last.before;
            return Some(last.from);
        }

        let before = spec.clone();
        let panel = spec.panels.get(self.layer)?;
        let (from, keys) = match moved {
            Moved::Curve(rank) => (
                (self.layer, rank, None),
                vec![series_key(panel.series.get(rank)?)],
            ),
            Moved::Group(group) => {
                let members = panel.group_members(group);
                let keys = members
                    .iter()
                    .filter_map(|m| panel.series.get(*m))
                    .map(series_key)
                    .collect();
                ((self.layer, *members.first()?, Some(group)), keys)
            }
        };
        let to = match moved {
            Moved::Curve(rank) => {
                let (layer, rank) = compose::move_series_to_side(spec, self.layer, rank, target)?;
                (layer, rank, None)
            }
            Moved::Group(group) => {
                let (layer, group) = compose::move_group_to_side(spec, self.layer, group, target)?;
                let first = spec
                    .panels
                    .get(layer)
                    .and_then(|panel| panel.group_members(group).first().copied());
                (layer, first.unwrap_or(0), Some(group))
            }
        };
        cell_sides::switch_off_mirrors_under_overlays(spec);
        let created = (spec.panels.len() > before.panels.len()).then_some(to.0);
        let mut selection = to;
        restore_rank(spec, &mut selection, &keys, moves);
        remove_emptied_layers(spec, &mut selection, moves);
        moves.push(SideMove {
            before,
            after: spec.clone(),
            from,
            to: selection,
            created,
        });
        Some(selection)
    }
}

/// What tells a curve apart whatever its style: the data it draws.
type SeriesKey = (NodeId, Option<NodeId>, Option<usize>);

fn series_key(series: &SeriesSpec) -> SeriesKey {
    (series.y, series.x, series.row)
}

/// Puts the curve or group just moved to `at` back where it was in that layer,
/// if it left it since the window opened: its rank among the curves still
/// there, and its group if that group is still there.
fn restore_rank(spec: &mut PlotSpec, at: &mut SeriesPage, keys: &[SeriesKey], moves: &[SideMove]) {
    let (layer, lead, group) = *at;
    let Some(first) = keys.first() else { return };
    // The first move out of this layer that still saw it there has the order.
    let Some(was) = moves.iter().find_map(|m| {
        let panel = m.before.panels.get(layer)?;
        (m.from.0 == layer && panel.series.iter().any(|s| series_key(s) == *first)).then_some(panel)
    }) else {
        return;
    };
    let order: Vec<SeriesKey> = was.series.iter().map(series_key).collect();
    let place = |key: SeriesKey| order.iter().position(|k| *k == key);
    let Some(mine) = place(*first) else { return };
    let Some(panel) = spec.panels.get_mut(layer) else {
        return;
    };
    let precedes = |panel: &PanelSpec, index: usize| {
        panel
            .series
            .get(index)
            .and_then(|s| place(series_key(s)))
            .is_some_and(|p| p < mine)
    };
    // Slots before it, the moved one not counted.
    let slot_rank = |panel: &PanelSpec| {
        panel
            .slots()
            .iter()
            .filter(|slot| match slot {
                SeriesSlot::Single(i) => precedes(panel, *i),
                SeriesSlot::Group { members, .. } => {
                    members.first().is_some_and(|i| precedes(panel, *i))
                }
            })
            .count()
    };
    if let Some(group) = group {
        let rank = slot_rank(panel);
        panel.place_group(group, rank);
        at.1 = panel.group_members(group).first().copied().unwrap_or(lead);
        return;
    }
    let former = was.series.get(mine).and_then(|s| s.group).filter(|former| {
        let theirs: Vec<SeriesKey> = was
            .group_members(*former)
            .iter()
            .filter_map(|m| was.series.get(*m))
            .map(series_key)
            .collect();
        panel.group_members(*former).iter().any(|m| {
            panel
                .series
                .get(*m)
                .is_some_and(|s| theirs.contains(&series_key(s)))
        })
    });
    let rank = match former {
        Some(former) => panel
            .group_members(former)
            .iter()
            .filter(|m| precedes(panel, **m))
            .count(),
        None => slot_rank(panel),
    };
    if let Some(order) = panel.place_series(lead, former, rank) {
        at.1 = order.iter().position(|old| *old == lead).unwrap_or(lead);
    }
}

/// Removes the right axis layers created since the window opened that hold
/// nothing any more, the right mirror of the cell coming back with the last one.
fn remove_emptied_layers(spec: &mut PlotSpec, at: &mut SeriesPage, moves: &mut [SideMove]) {
    let created: Vec<(usize, PlotSpec)> = moves
        .iter()
        .filter_map(|m| Some((m.created?, m.before.clone())))
        .collect();
    // Highest first: the indices below stay valid.
    let mut emptied: Vec<usize> = created
        .iter()
        .map(|(layer, _)| *layer)
        .filter(|layer| {
            spec.panels.get(*layer).is_some_and(|p| {
                compose::is_right_axis_layer(p)
                    && p.series.is_empty()
                    && p.shapes.is_empty()
                    && p.annotations.is_empty()
                    && [&p.bottom, &p.left, &p.right, &p.top]
                        .iter()
                        .all(|axis| axis.reference_lines.is_empty())
            })
        })
        .collect();
    emptied.sort_unstable();
    emptied.dedup();
    for layer in emptied.into_iter().rev() {
        let base = compose::overlay_base(spec, layer);
        if !spec.panels.remove_indices(&[layer]) {
            continue;
        }
        if compose::right_axis_layers(spec, base).is_empty() {
            let was = created
                .iter()
                .find(|(index, _)| *index == layer)
                .and_then(|(_, before)| before.panels.get(base));
            if let (Some(was), Some(panel)) = (was, spec.panels.get_mut(base)) {
                panel.right.mirror = was.right.mirror;
                panel.right.tick_labels = was.right.tick_labels;
            }
        }
        let shift = |index: &mut usize| {
            if *index > layer {
                *index -= 1;
            }
        };
        shift(&mut at.0);
        for m in moves.iter_mut() {
            m.created = m.created.filter(|index| *index != layer);
            if let Some(index) = &mut m.created {
                shift(index);
            }
            shift(&mut m.from.0);
            shift(&mut m.to.0);
        }
    }
}

/// Series page of the layer `panel`: the list, then the page of what it
/// selects: the group `selected_group` if any, else the series `selected`.
/// Returns `true` if the draft must be validated; see the head doc of
/// `plot_settings_window`. Saves and deletions of color gradients go out in
/// `actions`.
#[allow(clippy::too_many_arguments)]
pub(super) fn curve_settings_page(
    ui: &mut egui::Ui,
    panel: &mut PanelSpec,
    layer: usize,
    // The text setting of the legend that lists this layer's curves (#775).
    text: &stokesforge_plot::LegendText,
    tree: &Tree,
    selected: &mut usize,
    selected_group: &mut Option<u32>,
    click: &mut ClickState<usize>,
    group_click: &mut ClickState<u32>,
    env: &mut PickerEnv,
    pick: &Pick,
    drag: &mut Option<Live>,
    actions: &mut Vec<Action>,
    side: &mut SideState,
) -> bool {
    if panel.series.is_empty() {
        empty_state(ui, tr!("plot-series-empty"));
        return false;
    }
    *selected = (*selected).min(panel.series.len() - 1);
    // A group that is gone (deleted, or taken away by an Undo under the draft)
    // leaves the page to a curve that exists.
    if selected_group.is_some_and(|group| panel.group_members(group).is_empty()) {
        *selected_group = None;
    }
    normalise_selection(
        (click, group_click),
        *selected,
        *selected_group,
        (panel.series.len(), &group_order(panel)),
    );
    let mut commit = false;
    // A click in the list is applied after the page is drawn (#498): a
    // draft being typed is validated on the series it was typed for.
    let mut picked: ListPick = None;
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(LIST_WIDTH);
            commit |= series_list(
                ui,
                panel,
                layer,
                text,
                tree,
                &mut ListSel {
                    lead: &mut *selected,
                    group: &mut *selected_group,
                    click: &mut *click,
                    group_click: &mut *group_click,
                },
                (pick, &mut picked),
                drag,
            );
        });
        ui.separator();
        ui.vertical(|ui| {
            theme::page_scroll_area()
                .id_salt("curve_settings_editor")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    commit |= match *selected_group {
                        Some(group) => group_page(
                            ui,
                            panel,
                            layer,
                            tree,
                            group,
                            (selected, selected_group),
                            env,
                            actions,
                            pick,
                            side,
                        ),
                        None => {
                            let lead = (&mut *selected, &mut *click);
                            curve_page(ui, panel, layer, tree, lead, env, pick, side)
                        }
                    };
                });
        });
    });
    if let Some(picked) = picked {
        if !pick.refused() {
            match picked {
                PagePick::Curve(index, gesture) => {
                    *selected_group = None;
                    pick_curve(panel, click, selected, index, gesture);
                }
                PagePick::Group(group, gesture) => {
                    pick_group(panel, group_click, selected_group, group, gesture);
                    if let Some(first) =
                        selected_group.and_then(|lead| panel.group_members(lead).first().copied())
                    {
                        *selected = first;
                    }
                }
            }
            ui.ctx().request_repaint();
        }
    }
    commit
}

/// The page a click in the list chooses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PagePick {
    /// The page of the series of this rank, chosen with this gesture (#705).
    Curve(usize, Click),
    /// The page of this group, chosen with this gesture (#705).
    Group(u32, Click),
}

/// What the list selects: the lead (`selected`), the group page if any and the
/// curves selected together (#705).
struct ListSel<'a> {
    lead: &'a mut usize,
    group: &'a mut Option<u32>,
    click: &'a mut ClickState<usize>,
    /// The headers selected together, on a group page (#705).
    group_click: &'a mut ClickState<u32>,
}

/// A row clicked in the list, applied once the page is drawn (#498).
type ListPick = Option<PagePick>;

/// Keeps the sets of the list consistent with the lead (#705): ranks that no
/// longer exist leave the curve set, a lead outside it (changed from
/// elsewhere: Object Manager, a series that changed rank) starts it again
/// alone. One kind at a time: a group page has no curve set, a curve page no
/// group set; on a group page the headers that vanished leave the group set
/// and the lead header is always in it. `len` is the number of series and
/// `groups` the group numbers, in list order.
fn normalise_selection(
    (click, group_click): (&mut ClickState<usize>, &mut ClickState<u32>),
    lead: usize,
    group: Option<u32>,
    (len, groups): (usize, &[u32]),
) {
    let Some(lead_group) = group else {
        group_click.selection.clear();
        group_click.added.clear();
        group_click.anchor = None;
        click.selection.retain(|rank| *rank < len);
        click.added.retain(|rank| click.selection.contains(rank));
        if !click.selection.contains(&lead) {
            click.reset_to(lead);
        }
        click.anchor = click.anchor.filter(|anchor| *anchor < len);
        return;
    };
    click.selection.clear();
    click.added.clear();
    click.anchor = None;
    group_click.selection.retain(|id| groups.contains(id));
    group_click
        .added
        .retain(|id| group_click.selection.contains(id));
    if !group_click.selection.contains(&lead_group) {
        group_click.reset_to(lead_group);
    }
    group_click.anchor = group_click.anchor.filter(|id| groups.contains(id));
}

/// The curves selected in the list, in list order, the lead included.
pub(super) fn selected_set(
    click: &ClickState<usize>,
    lead: usize,
    group: Option<u32>,
) -> Vec<usize> {
    if group.is_some() {
        return Vec::new();
    }
    let mut set: Vec<usize> = click.selection.iter().copied().collect();
    if !set.contains(&lead) {
        set.push(lead);
    }
    set.sort_unstable();
    set
}

/// The headers selected in the list, in list order, the lead header included;
/// empty on a curve page.
pub(super) fn selected_group_set(
    group_click: &ClickState<u32>,
    group: Option<u32>,
    order: &[u32],
) -> Vec<u32> {
    let Some(lead) = group else {
        return Vec::new();
    };
    let mut set: Vec<u32> = group_click.selection.iter().copied().collect();
    if !set.contains(&lead) {
        set.push(lead);
    }
    set.sort_by_key(|id| order.iter().position(|o| o == id).unwrap_or(usize::MAX));
    set
}

/// A click on the header `group` (#705), by the same rule as a curve row.
/// On a curve page the curves are replaced by the header alone (one kind at
/// a time). The lead is the header clicked; when Ctrl takes the lead out, the
/// header added last before it takes over, and the set is never empty.
fn pick_group(
    panel: &PanelSpec,
    group_click: &mut ClickState<u32>,
    lead: &mut Option<u32>,
    group: u32,
    gesture: Click,
) {
    if lead.is_none() {
        group_click.reset_to(group);
        *lead = Some(group);
        return;
    }
    click_select::apply(group_click, &group_order(panel), group, gesture);
    if group_click.selection.is_empty() {
        group_click.reset_to(group);
    }
    if group_click.selection.contains(&group) {
        *lead = Some(group);
    } else if lead.is_none_or(|current| !group_click.selection.contains(&current)) {
        *lead = group_click
            .last_added()
            .or_else(|| group_click.selection.iter().next().copied());
    }
}

/// A click on the row `index` (#705): the shared rule of the Project Manager
/// decides the set (plain: alone; Ctrl: toggles; Shift: range from the anchor,
/// over the rows as the list shows them). The lead is the row clicked; when
/// Ctrl takes the lead out of the set, the curve added last before it takes
/// over, and the set is never empty.
fn pick_curve(
    panel: &PanelSpec,
    click: &mut ClickState<usize>,
    selected: &mut usize,
    index: usize,
    gesture: Click,
) {
    let order: Vec<usize> = panel
        .slots()
        .into_iter()
        .flat_map(|slot| match slot {
            SeriesSlot::Single(i) => vec![i],
            SeriesSlot::Group { members, .. } => members,
        })
        .collect();
    click_select::apply(click, &order, index, gesture);
    if click.selection.is_empty() {
        click.reset_to(index);
    }
    if click.selection.contains(&index) {
        *selected = index;
    } else if !click.selection.contains(selected) {
        // The curve added last before the one taken out leads, as on the figure
        // and in the Object Manager (`GraphView::toggle_series`).
        if let Some(next) = click.last_added() {
            *selected = next;
        }
    }
}

/// Group page: copies into the members of `group` what the series `index`
/// has just changed in its line and symbol style relative to `before` (only
/// what changed: the exceptions already set on the other fields are kept).
fn propagate_style(panel: &mut PanelSpec, group: u32, before: &SeriesSpec, index: usize) {
    let edited = panel.series[index].clone();
    for member in panel.group_members(group) {
        let other = &mut panel.series[member];
        let look = |s: &SeriesSpec| (s.line.style, s.line.width, s.symbol.shape, s.symbol.size);
        let styled = look(&edited) != look(before);
        if styled {
            other.color_source = stokesforge_plot::CurveColorSource::Picked;
        }
        if edited.line.style != before.line.style {
            other.line.style = edited.line.style;
        }
        if edited.line.width != before.line.width {
            other.line.width = edited.line.width;
        }
        // The symbol only reaches the members that draw one (#547).
        if other.plot_type.draws_symbols() {
            if edited.symbol.shape != before.symbol.shape {
                other.symbol.shape = edited.symbol.shape;
            }
            if edited.symbol.size != before.symbol.size {
                other.symbol.size = edited.symbol.size;
            }
            if edited.symbol.every != before.symbol.every {
                other.symbol.every = edited.symbol.every;
            }
        }
        // Bins and bar width (#359) only reach the members they concern.
        if edited.histogram_bins != before.histogram_bins
            && other.plot_type == stokesforge_plot::PlotType::Histogram
        {
            other.histogram_bins = edited.histogram_bins;
        }
        if edited.bar_width != before.bar_width
            && other.plot_type == stokesforge_plot::PlotType::Bar
        {
            other.bar_width = edited.bar_width;
        }
    }
}

/// The drag and drop of the list: the item grabbed (the draft changes right
/// away, without preview) and the first row hovered in the frame.
struct ListDnd {
    layer: usize,
    item: Option<DragItem>,
    /// The series dragged along with `item` (#705).
    block: Block,
    hover: Hover,
    /// The badge of the floating row ("+3"), `None` for a row grabbed alone.
    badge: Option<String>,
}

impl ListDnd {
    /// The series is one of the rows grabbed along: not drawn during the drag
    /// (#705).
    fn hides_series(&self, index: usize) -> bool {
        matches!(self.item, Some(DragItem::Series { .. })) && self.block.current.contains(&index)
    }

    /// The group is one of the headers grabbed along: not drawn during the drag
    /// (#705).
    fn hides_group(&self, id: u32) -> bool {
        matches!(self.item, Some(DragItem::Group { .. }))
            && self.block.current.contains(&(id as usize))
    }
}

/// A series row of the list; returns the vertical center of the row. Its
/// handle drags it: within its group, to another group, out of the group, or
/// among the single series.
#[allow(clippy::too_many_arguments)]
fn series_row(
    ui: &mut egui::Ui,
    panel: &mut PanelSpec,
    text: &stokesforge_plot::LegendText,
    tree: &Tree,
    index: usize,
    sel: &mut ListSel<'_>,
    dnd: &ListDnd,
    commit: &mut bool,
    (target_pick, pick): (&Pick, &mut ListPick),
    drag: &mut Option<Live>,
) -> f32 {
    // One highlight in the list: a row only on a curve page.
    let highlighted =
        sel.group.is_none() && (*sel.lead == index || sel.click.selection.contains(&index));
    let (label, fallback) = series_list_entry(tree, &panel.series[index], text);
    let row = ui
        .push_id(index, |ui| {
            with_list_row_height(ui, |ui| {
                ui.horizontal(|ui| {
                    let mut clicked = false;
                    let outcome = reorder_row_badged(
                        ui,
                        ui.id().with("row"),
                        matches!(
                            dnd.item,
                            Some(DragItem::Series { current, .. }) if current == index
                        ),
                        dnd.badge.as_deref(),
                        |ui| {
                            // "Show series": the series' box, at the head of the row.
                            let mut visible = panel.series[index].visible;
                            if ui
                                .add(egui::Checkbox::new(&mut visible, ""))
                                .on_hover_text(tr!("plot-series-show"))
                                .changed()
                            {
                                panel.series[index].visible = visible;
                                *commit = true;
                            }
                            // The whole row, outside the box, is clicked and dragged.
                            let response =
                                list_row_draggable_dimmed(ui, &label, highlighted, fallback);
                            clicked = response.clicked();
                            Some(response)
                        },
                    );
                    (outcome, clicked)
                })
            })
        })
        .inner;
    let (outcome, clicked) = row.inner;
    if clicked {
        let gesture = ui.input(|input| Click {
            secondary: false,
            shift: input.modifiers.shift,
            command: input.modifiers.command,
        });
        let plain = !gesture.shift && !gesture.command;
        if !(plain && sel.group.is_none() && *sel.lead == index) {
            target_pick.note();
        }
        *pick = Some(PagePick::Curve(index, gesture));
    }
    if outcome.grabbed {
        // A selected row takes the whole selection with it, an unselected one
        // goes alone and becomes the selection (#705).
        let set = selected_set(sel.click, *sel.lead, *sel.group);
        let together = click_select::grab_block(&set, index);
        let mut block = Block::default();
        if together.len() > 1 {
            block = Block::new(together.into_iter().filter(|rank| *rank != index).collect());
        } else {
            sel.click.reset_to(index);
        }
        *sel.lead = index;
        *sel.group = None;
        object_dnd::begin_block_in_draft(
            drag,
            DragItem::Series {
                panel: dnd.layer,
                origin: index,
                current: index,
            },
            block,
            panel,
        );
    }
    if let Some(rect) = outcome.hover {
        dnd.hover.offer(DropOver::Series {
            panel: dnd.layer,
            index,
            after: object_dnd::pointer_after(ui, rect),
        });
    }
    row.response.rect.center().y
}

/// The edited series and the selection follow the dragged element to its new
/// place in the draft (#705): `order` is the series order obtained
/// (`order[new rank] = old rank`, empty if the series did not move).
fn follow_block(
    panel: &PanelSpec,
    sel: &mut ListSel<'_>,
    drag: &mut Option<Live>,
    item: DragItem,
    block: &Block,
    order: &[usize],
) {
    if let Some(live) = drag.as_mut() {
        live.item = item;
        live.block = block.clone();
    }
    // The edited series and the set follow their places in the new order.
    if !order.is_empty() {
        let new_rank = |old: usize| order.iter().position(|o| *o == old);
        sel.click.remap(new_rank);
        if let Some(rank) = new_rank(*sel.lead) {
            *sel.lead = rank;
        }
    }
    // A block: the dragged series, wherever they went.
    if !block.is_empty() {
        if let DragItem::Series { current, .. } = item {
            *sel.lead = current;
            sel.click.selection = block.current.iter().copied().chain([current]).collect();
            sel.click.added = block.current.iter().copied().chain([current]).collect();
            sel.click.anchor = Some(current);
        }
    }
    if let Some(first) = (*sel.group).and_then(|group| panel.group_members(group).first().copied())
    {
        *sel.lead = first;
    }
}

/// The series list, arranged like the Object Manager (#197): a single series
/// is a row, a group is a collapsible node (collapsing hides no curve) whose
/// members are in a branch. Below, the row that changes the order. Returns
/// `true` if the order changed.
#[allow(clippy::too_many_arguments)]
fn series_list(
    ui: &mut egui::Ui,
    panel: &mut PanelSpec,
    layer: usize,
    text: &stokesforge_plot::LegendText,
    tree: &Tree,
    sel: &mut ListSel<'_>,
    (target_pick, pick): (&Pick, &mut ListPick),
    drag: &mut Option<Live>,
) -> bool {
    let mut commit = false;
    // A block drag given up (Escape): the draft where the grabbed row walked
    // alone goes back to what it was when the row was grabbed (#705).
    if let Some(live) = drag.take_if(|live| live.given_up && live.graph.is_none()) {
        if let Some(base) = live.base {
            let (item, block) = at_origin(live.item, &live.block);
            if *panel != base {
                *panel = base;
                commit = true;
            }
            follow_block(panel, sel, drag, item, &block, &[]);
        }
    }
    let live = object_dnd::live(ui.ctx(), drag).filter(|live| live.graph.is_none());
    let dnd = ListDnd {
        layer,
        item: live.as_ref().map(|live| live.item),
        badge: live
            .as_ref()
            .filter(|live| !live.block.is_empty())
            .map(|live| tr!("object-drag-badge", count = live.block.origin.len())),
        block: live.map(|live| live.block).unwrap_or_default(),
        hover: Hover::default(),
    };
    // RAW-SCROLL(#347): list whose height is computed with LIST_FOOTER
    egui::ScrollArea::vertical()
        .id_salt("curve_settings_list")
        .auto_shrink([false, false])
        .max_height((ui.available_height() - LIST_FOOTER).max(60.0))
        .show(ui, |ui| {
            stokesforge_widgets::tree_lines::begin_tree(ui);
            // #169: a list, so list rows (`list_row`).
            for slot in panel.slots() {
                match slot {
                    SeriesSlot::Single(index) if dnd.hides_series(index) => {}
                    SeriesSlot::Group { id, .. } if dnd.hides_group(id) => {}
                    SeriesSlot::Single(index) => {
                        series_row(
                            ui,
                            panel,
                            text,
                            tree,
                            index,
                            &mut *sel,
                            &dnd,
                            &mut commit,
                            (target_pick, &mut *pick),
                            drag,
                        );
                    }
                    SeriesSlot::Group { id, members } => {
                        let state = ui.make_persistent_id(("curve_list_group", layer, id));
                        let header =
                            egui::collapsing_header::CollapsingState::load_with_default_open(
                                ui.ctx(),
                                state,
                                true,
                            );
                        let previous_height = raise_to_list_row_height(ui);
                        header
                            .show_header(ui, |ui| {
                                // As in the Object Manager (#208): the header is
                                // highlighted when the group page is shown, and a
                                // click chooses that page.
                                let on_group = sel.group.is_some()
                                    && (*sel.group == Some(id)
                                        || sel.group_click.selection.contains(&id));
                                let title = group_title(panel, id);
                                let mut clicked = false;
                                let outcome = reorder_row_badged(
                                    ui,
                                    ui.id().with("row"),
                                    matches!(
                                        dnd.item,
                                        Some(DragItem::Group { group, .. }) if group == id
                                    ),
                                    dnd.badge.as_deref(),
                                    |ui| {
                                        let response = list_row_draggable(ui, &title, on_group);
                                        clicked = response.clicked();
                                        Some(response)
                                    },
                                );
                                // A click waits for the page (#498); a grab starts
                                // a drag, the draft is let go. A selected header
                                // takes the selected headers with it, an
                                // unselected one goes alone and becomes the
                                // selection (#705).
                                let mut block = Block::default();
                                if outcome.grabbed {
                                    let order = group_order(panel);
                                    let set =
                                        selected_group_set(sel.group_click, *sel.group, &order);
                                    let together = click_select::grab_block(&set, id);
                                    if together.len() > 1 {
                                        block = Block::new(
                                            together
                                                .iter()
                                                .filter(|group| **group != id)
                                                .map(|group| *group as usize)
                                                .collect(),
                                        );
                                    } else {
                                        sel.group_click.reset_to(id);
                                    }
                                    if let Some(first) = members.first() {
                                        *sel.lead = *first;
                                    }
                                    *sel.group = Some(id);
                                } else if clicked {
                                    let gesture = ui.input(|input| Click {
                                        secondary: false,
                                        shift: input.modifiers.shift,
                                        command: input.modifiers.command,
                                    });
                                    let plain = !gesture.shift && !gesture.command;
                                    if !(plain && on_group && sel.group_click.selection.len() <= 1)
                                    {
                                        target_pick.note();
                                    }
                                    *pick = Some(PagePick::Group(id, gesture));
                                }
                                if outcome.grabbed {
                                    object_dnd::begin_block_in_draft(
                                        drag,
                                        DragItem::Group {
                                            panel: layer,
                                            group: id,
                                        },
                                        block,
                                        panel,
                                    );
                                }
                                if let Some(rect) = outcome.hover {
                                    dnd.hover.offer(DropOver::Header {
                                        panel: layer,
                                        group: id,
                                        after: object_dnd::pointer_after(ui, rect),
                                    });
                                }
                            })
                            .body(|ui| {
                                stokesforge_widgets::tree_lines::tree_children(ui, |ui, branch| {
                                    for &member in members.iter().filter(|m| !dnd.hides_series(**m))
                                    {
                                        let y = series_row(
                                            ui,
                                            panel,
                                            text,
                                            tree,
                                            member,
                                            &mut *sel,
                                            &dnd,
                                            &mut commit,
                                            (target_pick, &mut *pick),
                                            drag,
                                        );
                                        branch.mark(y);
                                    }
                                })
                            });
                        restore_row_height(ui, previous_height);
                    }
                }
            }
            // The exit of a group that ends the list, and the drop at the end of
            // the list: the zone exists only during a drag.
            if dnd.item.is_some() {
                let row = ui.horizontal(|ui| ui.weak(tr!("object-drag-end"))).response;
                if ui.rect_contains_pointer(row.rect) {
                    dnd.hover.offer(DropOver::End { panel: layer });
                }
            }
        });
    if let (Some(item), Some(over)) = (dnd.item, dnd.hover.take()) {
        let stepped = if dnd.block.is_empty() {
            step_panel(panel, item, over).map(|(item, order)| (item, dnd.block.clone(), order))
        } else {
            // The set is read from the ranks the block ends at, not from an order.
            step_block_panel(panel, item, &dnd.block, over)
                .map(|(item, block)| (item, block, Vec::new()))
        };
        if let Some((item, block, order)) = stepped {
            follow_block(panel, sel, drag, item, &block, &order);
            commit = true;
        }
    }
    // The release of a block: it gathers at the place of the grabbed row, as
    // one more edit of the draft (#705).
    if dnd.item.is_some() && object_dnd::released(ui.ctx()) {
        let held = drag
            .as_ref()
            .filter(|live| live.graph.is_none() && !live.block.is_empty())
            .and_then(|live| Some((live.item, live.block.clone(), live.base.clone()?)));
        if let Some((item, block, base)) = held {
            // This release is handled here: the drag is not a given-up one.
            if let Some(live) = drag.as_mut() {
                live.base = None;
            }
            if let Some((item, block, _)) = gather_block_panel(panel, &base, item, &block) {
                // The selection is rebuilt from the block's ranks (a curve
                // page) or from the group numbers, which do not change.
                follow_block(panel, sel, drag, item, &block, &[]);
                commit = true;
            } else {
                // Nothing to gather: the block is where it was grabbed, and the
                // draft, where the grabbed row alone walked, goes back to it.
                if *panel != base {
                    *panel = base;
                    commit = true;
                }
                let (item, block) = at_origin(item, &block);
                follow_block(panel, sel, drag, item, &block, &[]);
            }
        }
    }
    ui.horizontal(|ui| {
        for (label, up) in [
            (tr!("action-move-series-up"), true),
            (tr!("action-move-series-down"), false),
        ] {
            // The buttons move what is selected: the group on a group page,
            // the series on a curve page.
            // Several curves selected move together, one step (#705).
            let set = selected_set(sel.click, *sel.lead, *sel.group);
            let groups = selected_group_set(sel.group_click, *sel.group, &group_order(panel));
            let movable = match *sel.group {
                Some(_) if groups.len() > 1 => groups_can_move(panel, &groups, up),
                Some(group) => panel.can_move_group(group, up),
                None if set.len() > 1 => move_block(&mut panel.clone(), &set, up).is_some(),
                None => panel.can_move_series(*sel.lead, up),
            };
            if ui
                .add_enabled(movable, egui::Button::new(label))
                .on_disabled_hover_text(if up {
                    tr!("disabled-move-first")
                } else {
                    tr!("disabled-move-last")
                })
                .clicked()
            {
                match *sel.group {
                    Some(group) if groups.len() > 1 => {
                        if panel.move_groups_block(&groups, up) {
                            if let Some(first) = panel.group_members(group).first() {
                                *sel.lead = *first;
                            }
                            commit = true;
                        }
                    }
                    Some(group) => {
                        if panel.move_group(group, up) {
                            if let Some(first) = panel.group_members(group).first() {
                                *sel.lead = *first;
                            }
                            commit = true;
                        }
                    }
                    None if set.len() > 1 => {
                        if let Some(order) = move_block(panel, &set, up) {
                            let rank = |old: usize| order.iter().position(|o| *o == old);
                            if let Some(lead) = rank(*sel.lead) {
                                *sel.lead = lead;
                            }
                            sel.click.remap(rank);
                            commit = true;
                        }
                    }
                    None => {
                        if let Some(index) = panel.move_series(*sel.lead, up) {
                            *sel.lead = index;
                            sel.click.reset_to(index);
                            commit = true;
                        }
                    }
                }
            }
        }
    });
    commit
}

#[allow(clippy::too_many_arguments)]
/// The curve page (#510): the fields of the series `index`, its group
/// membership, then its own line and symbol (this curve only). Its colors are
/// grayed out, with their reason, while the color bar of the layer gives them.
fn curve_page(
    ui: &mut egui::Ui,
    panel: &mut PanelSpec,
    layer: usize,
    tree: &Tree,
    (index, click): (&mut usize, &mut ClickState<usize>),
    env: &mut PickerEnv,
    pick: &Pick,
    side: &mut SideState,
) -> bool {
    let mut commit = false;
    // The width "Auto (...)" shows is the one the rendering would deduce.
    let auto_bar_width = {
        let resolved = stokesforge_core::resolve::resolve_series(tree, &panel.series[*index]);
        stokesforge_core::resolve::bar_width(resolved.x.as_ref().map(|x| x.as_slice()), None)
    };
    let error_columns = {
        let series = &panel.series[*index];
        stokesforge_app_state::analysis::error_candidates(
            tree,
            series.y,
            [series.x_error, series.y_error],
        )
    };
    let mut axis = side.sides.row();
    let shown = axis.side;
    // The key tells a curve page from a group page: group ids can equal ranks.
    commit |= series_curve_editor(
        ui,
        &TargetPage::new((layer, false, *index), pick),
        &mut panel.series[*index],
        auto_bar_width,
        &mut axis,
        &error_columns,
    );
    let chosen = axis.side;
    commit |= membership_editor(ui, panel, index, click);
    // The curves of a group on a visible bar take their color from it (#499).
    let group = panel.series[*index].group;
    let color_reason = group
        .filter(|group| {
            panel
                .color_bar
                .as_ref()
                .is_some_and(|bar| bar.visible && bar.segment_of(*group).is_some())
        })
        .map(|_| tr!("curve-color-by-bar"));
    let symbols = panel.series[*index].plot_type.draws_symbols();
    // A color set here overrides the gradient of the group (#510 D4).
    let hint = (color_reason.is_none()
        && group.is_some_and(|group| panel.group_gradient(group).is_some()))
    .then(|| tr!("curve-color-overrides-gradient"));
    commit |= series_style_editor(
        ui,
        // The membership page may have moved the series: the key is read again.
        &TargetPage::new((layer, false, *index), pick),
        &mut panel.series[*index],
        env,
        (color_reason, hint),
        true,
        symbols,
    );
    // This curve's only (#510 D1: a group page moves the whole group); the
    // rank is read again, the membership page may have moved it.
    if chosen != shown {
        side.asked = Some((Moved::Curve(*index), chosen.target()));
    }
    commit
}

/// The group page (#510): its gestures (name, ungroup, delete), its colors
/// (gradient) and the line and symbol of
/// all its curves, written into each member. `selected` follows the first
/// member; a group that disappears gives the page back to a curve.
#[allow(clippy::too_many_arguments)]
fn group_page(
    ui: &mut egui::Ui,
    panel: &mut PanelSpec,
    layer: usize,
    tree: &Tree,
    group: u32,
    (selected, selected_group): (&mut usize, &mut Option<u32>),
    env: &mut PickerEnv,
    actions: &mut Vec<Action>,
    pick: &Pick,
    side: &mut SideState,
) -> bool {
    let Some(first) = panel.group_members(group).first().copied() else {
        *selected_group = None;
        return false;
    };
    *selected = first;
    let mut commit = form(ui, "curve_group_form", |f| {
        f.section(tr!("curve-group-section"));
        group_editor(f, panel, layer, group, (selected, selected_group))
    });
    // Ungroup or Delete Group: the page goes back to a curve.
    if selected_group.is_none() || panel.series.is_empty() {
        return commit;
    }
    commit |= gradient_editor(ui, panel, group, env, actions);
    // What the curves share: the first member is shown, what changes is copied
    // into every member. Bins and Width only when EVERY curve has that type.
    let members = panel.group_members(group);
    let all = |plot_type: stokesforge_plot::PlotType| {
        members
            .iter()
            .all(|member| panel.series[*member].plot_type == plot_type)
    };
    let shared = (
        all(stokesforge_plot::PlotType::Histogram),
        all(stokesforge_plot::PlotType::Bar),
    );
    let auto_bar_width = {
        let resolved = stokesforge_core::resolve::resolve_series(tree, &panel.series[first]);
        stokesforge_core::resolve::bar_width(resolved.x.as_ref().map(|x| x.as_slice()), None)
    };
    // The Symbol section shows if at least one member draws symbols, with the
    // values of the first of them (#547). The page edits `first`: when `first`
    // draws none, it borrows those values for the time of the page.
    let symbol_source = panel
        .group_members(group)
        .into_iter()
        .find(|&member| panel.series[member].plot_type.draws_symbols());
    let own_symbol = panel.series[first].symbol.clone();
    if let Some(source) = symbol_source {
        panel.series[first].symbol = panel.series[source].symbol.clone();
    }
    let before = panel.series[first].clone();
    let page = TargetPage::new((layer, true, group), pick);
    let mut axis = side.sides.row();
    let shown = axis.side;
    commit |= series_group_editor(
        ui,
        &page,
        &mut panel.series[first],
        shared,
        auto_bar_width,
        &mut axis,
    );
    if axis.side != shown {
        side.asked = Some((Moved::Group(group), axis.side.target()));
    }
    commit |= series_style_editor(
        ui,
        &page,
        &mut panel.series[first],
        env,
        (None, None),
        false,
        symbol_source.is_some(),
    );
    propagate_style(panel, group, &before, first);
    if !panel.series[first].plot_type.draws_symbols() {
        panel.series[first].symbol = own_symbol;
    }
    commit
}

/// Membership of the series `index`: dropdown and « Leave Group ». A group
/// stays contiguous (#197): changing membership moves the series, `index`
/// follows it.
fn membership_editor(
    ui: &mut egui::Ui,
    panel: &mut PanelSpec,
    index: &mut usize,
    click: &mut ClickState<usize>,
) -> bool {
    let mut commit = false;
    let group = panel.series[*index].group;
    let mut chosen = group;
    let mut new_group = false;
    form(ui, "curve_membership", |f| {
        f.row(tr!("curve-group-field"), |ui| {
            let entry = |id: u32| {
                tr!(
                    "curve-group-entry",
                    group = group_title(panel, id),
                    count = panel.group_members(id).len()
                )
            };
            stokesforge_widgets::form::drop_list(
                ui,
                egui::ComboBox::from_id_salt("curve_group_choice").selected_text(match group {
                    Some(id) => entry(id),
                    None => tr!("curve-group-none"),
                }),
                |ui| {
                    stokesforge_widgets::menu_sections::value_entry(
                        ui,
                        &mut chosen,
                        None,
                        tr!("curve-group-none"),
                    );
                    for id in panel.group_ids() {
                        stokesforge_widgets::menu_sections::value_entry(
                            ui,
                            &mut chosen,
                            Some(id),
                            entry(id),
                        );
                    }
                    if ui
                        .add(stokesforge_widgets::menu_sections::MenuEntry::new(tr!(
                            "curve-group-new"
                        )))
                        .clicked()
                    {
                        new_group = true;
                    }
                },
            );
            if ui
                .add_enabled(group.is_some(), egui::Button::new(tr!("curve-group-leave")))
                .on_hover_text(tr!("curve-group-leave", "hint"))
                .on_disabled_hover_text(tr!("curve-group-leave", "disabled"))
                .clicked()
            {
                chosen = None;
            }
        });
        if new_group {
            chosen = Some(panel.next_group_id());
        }
        if chosen != group {
            // The other selected curves follow the new order with the edited one.
            if let Some(order) = panel.set_series_group_order(*index, chosen) {
                let new_rank = |old: usize| order.iter().position(|o| *o == old);
                click.remap(new_rank);
                *index = new_rank(*index).unwrap_or(*index);
                commit = true;
            }
        }
        commit
    })
}

/// The gestures of the group `group` (#197): its name, its dissolution (the
/// series stay) and its deletion with its series. Its place in the drawing
/// order is changed from the list (Move Up / Move Down). After either
/// gesture the page is a curve's: `selected_group` is cleared and `selected`
/// falls back on the group's place.
fn group_editor(
    f: &mut Form<'_>,
    panel: &mut PanelSpec,
    layer: usize,
    group: u32,
    (selected, selected_group): (&mut usize, &mut Option<u32>),
) -> bool {
    let mut commit = false;
    // The text being typed lives only as long as the focus: the rest of the
    // time, the field rereads the model (name changed elsewhere).
    let name_id = egui::Id::new(("curve_group_name", layer, group));
    // An explicit identifier holding the group: the click that moves to
    // another group is applied after this page, so the name is validated
    // on the group it was typed for (#498).
    let name_field_id = egui::Id::new(("curve_group_name_field", layer, group));
    let mut name: String = Slot::<GroupNameKey>::get(f.ui().ctx(), name_id)
        .unwrap_or_else(|| panel.group_label(group).unwrap_or_default().to_string());
    f.row(tr!("curve-group-name-field"), |ui| {
        let field = stokesforge_widgets::text_in_view::add(
            ui,
            egui::TextEdit::singleline(&mut name)
                .id(name_field_id)
                .hint_text(tr!("curve-group-name", number = group))
                .desired_width(theme::FieldWidth::Medium.points(ui)),
        );
        help_text(ui, tr!("curve-group-name-field", "hint"));
        if field.lost_focus() && panel.rename_group(group, &name) {
            commit = true;
        }
        if field.has_focus() {
            Slot::<GroupNameKey>::set(ui.ctx(), name_id, name.clone());
        } else {
            Slot::<GroupNameKey>::remove(ui.ctx(), name_id);
        }
    });
    f.field(|ui| {
        if ui
            .button(tr!("curve-group-ungroup"))
            .on_hover_text(tr!("curve-group-ungroup", "hint"))
            .clicked()
            && panel.dissolve_group(group)
        {
            *selected_group = None;
            commit = true;
        }
        if ui
            .button(tr!("curve-group-delete"))
            .on_hover_text(tr!("curve-group-delete", "hint"))
            .clicked()
        {
            let first = panel.group_members(group).first().copied().unwrap_or(0);
            if panel.remove_group(group) {
                *selected = first.min(panel.series.len().saturating_sub(1));
                *selected_group = None;
                commit = true;
            }
        }
    });
    commit
}

/// The name of a built-in color gradient.
fn gradient_label(id: &str) -> String {
    match id {
        "blue-red" => tr!("curve-gradient-blue-red"),
        "black-red" => tr!("curve-gradient-black-red"),
        "black-blue" => tr!("curve-gradient-black-blue"),
        "blue-yellow" => tr!("curve-gradient-blue-yellow"),
        "green-red" => tr!("curve-gradient-green-red"),
        "blue-white-red" => tr!("curve-gradient-blue-white-red"),
        "viridis" => tr!("curve-gradient-viridis"),
        "plasma" => tr!("curve-gradient-plasma"),
        _ => id.to_string(),
    }
}

/// The saved colors of the target `target`.
fn saved_of(env: &PickerEnv, target: SaveTarget) -> &SavedColors {
    match target {
        SaveTarget::Project => &env.project,
        SaveTarget::User => &env.user,
    }
}

/// The stops of the chosen color gradient; `custom` for a custom one (or a
/// saved one that has disappeared).
fn choice_stops(choice: &GradientChoice, env: &PickerEnv, custom: &[String]) -> Vec<String> {
    match choice {
        GradientChoice::Preset(index) => GRADIENT_PRESETS.get(*index).map_or_else(
            || custom.to_vec(),
            |preset| preset.stops.iter().map(|s| (*s).to_string()).collect(),
        ),
        GradientChoice::Saved(target, name) => saved_of(env, *target)
            .gradients
            .iter()
            .find(|gradient| &gradient.name == name)
            .map_or_else(|| custom.to_vec(), |gradient| gradient.stops.clone()),
        GradientChoice::Custom => custom.to_vec(),
    }
}

/// The choice that matches the `stops` retained by the group (#213): the one
/// the window remembers if it gives these stops, otherwise a built-in or
/// saved color gradient that carries them, otherwise the custom one.
fn identify_choice(
    stops: &[String],
    remembered: Option<&GradientChoice>,
    env: &PickerEnv,
    custom: &[String],
) -> GradientChoice {
    let same = |other: &[String]| {
        other.len() == stops.len()
            && other
                .iter()
                .zip(stops)
                .all(|(a, b)| a.eq_ignore_ascii_case(b))
    };
    if let Some(choice) = remembered {
        if same(&choice_stops(choice, env, custom)) {
            return choice.clone();
        }
    }
    if let Some(index) = GRADIENT_PRESETS.iter().position(|preset| {
        let preset: Vec<String> = preset.stops.iter().map(|s| (*s).to_string()).collect();
        same(&preset)
    }) {
        return GradientChoice::Preset(index);
    }
    for target in [SaveTarget::Project, SaveTarget::User] {
        if let Some(gradient) = saved_of(env, target)
            .gradients
            .iter()
            .find(|gradient| same(&gradient.stops))
        {
            return GradientChoice::Saved(target, gradient.name.clone());
        }
    }
    GradientChoice::Custom
}

/// An entry of the color gradient list: its colors, then its name (#213).
fn gradient_popup_entry(
    ui: &mut egui::Ui,
    choice: &mut Option<GradientChoice>,
    value: GradientChoice,
    label: String,
    stops: &[String],
) {
    // The whole row is clicked (#213): the swatch as well as the name, and the
    // room above and below them (#809: a click there would close the list).
    let row = egui::UiBuilder::new()
        .id_salt(("gradient_entry", &label))
        .sense(egui::Sense::click());
    let row = ui.scope_builder(row, |ui| {
        ui.horizontal(|ui| {
            ui.set_min_width(ui.available_width());
            let swatch = gradient_swatch(ui, &gradient_colors(stops, ENTRY_STEPS));
            if swatch.clicked() {
                *choice = Some(value.clone());
            }
            stokesforge_widgets::menu_sections::value_entry(ui, choice, Some(value.clone()), label);
        });
    });
    if row.response.clicked() {
        *choice = Some(value);
    }
}

/// Color gradients (#178, #213): choose (built-in, saved, custom), see their
/// colors in the list and as a strip, save or delete a saved gradient. It
/// spreads the colors evenly over the series of the group in the order of the
/// list, and the group **retains** it: the list shows the group's one, empty
/// until one has been chosen (the strip is then grayed out and nothing is
/// applied). A series that joins the group receives its color. The gradient
/// applies as soon as it is chosen or a stop changes (draft, validated by
/// OK). Only the group page calls it (#510).
fn gradient_editor(
    ui: &mut egui::Ui,
    panel: &mut PanelSpec,
    group: u32,
    env: &mut PickerEnv,
    actions: &mut Vec<Action>,
) -> bool {
    let choice_id = egui::Id::new("curve_gradient_choice");
    let stops_id = egui::Id::new("curve_gradient_stops");
    let name_id = egui::Id::new("curve_gradient_name");
    let target_id = egui::Id::new("curve_gradient_target");
    let remembered: Option<GradientChoice> = Slot::<GradientChoiceKey>::get(ui.ctx(), choice_id);
    let mut custom: Vec<String> = Slot::<GradientStopsKey>::get(ui.ctx(), stops_id)
        .unwrap_or_else(|| CUSTOM_STOPS.iter().map(|s| (*s).to_string()).collect());
    let mut name: String = Slot::<GradientNameKey>::get(ui.ctx(), name_id).unwrap_or_default();
    let mut target: SaveTarget =
        Slot::<GradientTargetKey>::get(ui.ctx(), target_id).unwrap_or_default();

    // What the list shows comes from the group, not from the window: empty if
    // it has received no color gradient.
    let retained: Option<Vec<String>> = panel.group_gradient(group).map(<[String]>::to_vec);
    let mut choice: Option<GradientChoice> = retained
        .as_deref()
        .map(|stops| identify_choice(stops, remembered.as_ref(), env, &custom));
    if let (Some(GradientChoice::Custom), Some(stops)) = (&choice, &retained) {
        custom.clone_from(stops);
    }

    let choice_before = choice.clone();
    let custom_before = custom.clone();
    let mut commit = false;
    {
        form(ui, "curve_gradient_form", |f| {
            f.section(tr!("curve-colors-section"));
            f.row(tr!("curve-gradient-field"), |ui| {
                let selected_text = match &choice {
                    None => String::new(),
                    Some(GradientChoice::Preset(index)) => GRADIENT_PRESETS
                        .get(*index)
                        .map_or_else(String::new, |preset| gradient_label(preset.id)),
                    Some(GradientChoice::Saved(target, name)) => tr!(
                        "curve-gradient-saved",
                        name = name.as_str(),
                        target = target.label()
                    ),
                    Some(GradientChoice::Custom) => tr!("curve-gradient-custom"),
                };
                stokesforge_widgets::form::drop_list(
                    ui,
                    egui::ComboBox::from_id_salt("curve_gradient_combo")
                        .selected_text(selected_text),
                    |ui| {
                        for (index, preset) in GRADIENT_PRESETS.iter().enumerate() {
                            let stops: Vec<String> =
                                preset.stops.iter().map(|s| (*s).to_string()).collect();
                            gradient_popup_entry(
                                ui,
                                &mut choice,
                                GradientChoice::Preset(index),
                                gradient_label(preset.id),
                                &stops,
                            );
                        }
                        for saved_target in [SaveTarget::Project, SaveTarget::User] {
                            for gradient in &saved_of(env, saved_target).gradients {
                                gradient_popup_entry(
                                    ui,
                                    &mut choice,
                                    GradientChoice::Saved(saved_target, gradient.name.clone()),
                                    tr!(
                                        "curve-gradient-saved",
                                        name = gradient.name.as_str(),
                                        target = saved_target.label()
                                    ),
                                    &gradient.stops,
                                );
                            }
                        }
                        gradient_popup_entry(
                            ui,
                            &mut choice,
                            GradientChoice::Custom,
                            tr!("curve-gradient-custom"),
                            &custom,
                        );
                    },
                );
                let saved = match &choice {
                    Some(GradientChoice::Saved(target, name)) => Some((*target, name.clone())),
                    _ => None,
                };
                if ui
                    .add_enabled(
                        saved.is_some(),
                        egui::Button::new(tr!("curve-gradient-delete")),
                    )
                    .on_hover_text(tr!("curve-gradient-delete", "hint"))
                    .on_disabled_hover_text(tr!("curve-gradient-delete", "disabled"))
                    .clicked()
                {
                    if let Some((target, name)) = saved {
                        actions.push(Action::RemoveSavedGradient { name, target });
                        // The colors already set stay: the list rereads them
                        // as a custom color gradient.
                        choice = Some(GradientChoice::Custom);
                    }
                }
            });
            if choice == Some(GradientChoice::Custom) {
                let mut remove = None;
                for (index, stop) in custom.iter_mut().enumerate() {
                    f.ui().push_id(index, |ui| {
                        color_field(
                            ui,
                            &tr!("curve-gradient-stop", number = (index + 1)),
                            stop,
                            ColorUsage::Curves,
                            None,
                            env,
                        );
                    });
                }
                f.field(|ui| {
                    if ui.button(tr!("curve-gradient-add-stop")).clicked() {
                        let last = custom.last().cloned().unwrap_or_default();
                        custom.push(last);
                    }
                    if ui
                        .add_enabled(
                            custom.len() > 2,
                            egui::Button::new(tr!("curve-gradient-remove-stop")),
                        )
                        .on_disabled_hover_text(tr!("disabled-gradient-min-colors"))
                        .clicked()
                    {
                        remove = Some(custom.len() - 1);
                    }
                });
                if let Some(index) = remove {
                    custom.remove(index);
                }
                f.row(tr!("curve-gradient-name-field"), |ui| {
                    stokesforge_widgets::text_in_view::add(
                        ui,
                        egui::TextEdit::singleline(&mut name)
                            .hint_text(tr!("curve-gradient-name-field", "hint"))
                            .desired_width(theme::FieldWidth::Short.points(ui)),
                    );
                    stokesforge_widgets::form::choice(
                        ui,
                        "curve_gradient_target",
                        &mut target,
                        &[
                            ChoiceOption::new(SaveTarget::Project, SaveTarget::Project.label()),
                            ChoiceOption::new(SaveTarget::User, SaveTarget::User.label()),
                        ],
                    );
                    if ui
                        .add_enabled(
                            !name.trim().is_empty(),
                            egui::Button::new(tr!("curve-gradient-save")),
                        )
                        .on_hover_text(tr!("curve-gradient-save", "hint"))
                        .on_disabled_hover_text(tr!("curve-gradient-save", "disabled"))
                        .clicked()
                    {
                        actions.push(Action::SaveGradient {
                            name: name.trim().to_string(),
                            stops: custom.clone(),
                            target,
                        });
                        choice = Some(GradientChoice::Saved(target, name.trim().to_string()));
                    }
                });
            }
            // No "Apply" button: like all the other settings, the color
            // gradient is written into the draft as soon as it changes
            // (choice, color stop); Cancel discards it, OK validates it (#213).
            let active = choice
                .as_ref()
                .map(|choice| choice_stops(choice, env, &custom));
            if choice != choice_before || custom != custom_before {
                if let Some(active) = &active {
                    commit |= panel.set_group_gradient(group, active);
                }
            }
            // The strip shows the group's color gradient; grayed out, empty, while it
            // has received none.
            let strip = active
                .as_deref()
                .map(|stops| gradient_colors(stops, PREVIEW_STEPS))
                .unwrap_or_default();
            gradient_strip(f.ui(), &strip);
        });
    }
    let ctx = ui.ctx();
    if let Some(choice) = choice {
        Slot::<GradientChoiceKey>::set(ctx, choice_id, choice);
    } else {
        Slot::<GradientChoiceKey>::remove(ctx, choice_id);
    }
    Slot::<GradientStopsKey>::set(ctx, stops_id, custom);
    Slot::<GradientNameKey>::set(ctx, name_id, name);
    Slot::<GradientTargetKey>::set(ctx, target_id, target);
    commit
}

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_core::NodeId;
    use stokesforge_plot::{LineStyle, PlotType};

    fn sample_panel() -> PanelSpec {
        let mut panel = PanelSpec::default();
        panel.push_series_batch(vec![SeriesSpec::new(NodeId::from_raw(1))]);
        panel.push_series_batch(
            (2..=4)
                .map(|n| SeriesSpec::new(NodeId::from_raw(n)))
                .collect(),
        );
        panel
    }

    #[test]
    fn the_changed_style_is_copied_to_the_group_without_overwriting_the_rest() {
        let mut panel = sample_panel();
        for series in &mut panel.series {
            series.plot_type = PlotType::LineScatter;
        }
        panel.series[2].line.width = 4.0; // exception set by hand
        let before = panel.series[1].clone();
        panel.series[1].line.style = LineStyle::Dash;
        panel.series[1].symbol.size = 11.0;
        propagate_style(&mut panel, 1, &before, 1);
        for member in [1, 2, 3] {
            assert_eq!(panel.series[member].line.style, LineStyle::Dash);
            assert_eq!(panel.series[member].symbol.size, 11.0);
        }
        assert_eq!(panel.series[2].line.width, 4.0, "untouched field: kept");
        assert_eq!(
            panel.series[0].line.style,
            LineStyle::Solid,
            "outside the group"
        );
        assert_eq!(
            panel.series[0].symbol.size,
            SeriesSpec::new(NodeId::from_raw(1)).symbol.size
        );
    }

    /// A style changed on the group page is a choice of the user for every
    /// member (#635): none is given back by a theme. Witness: the sources left
    /// as they were.
    #[test]
    fn a_style_changed_on_the_group_page_marks_the_members_picked() {
        let mut panel = sample_panel();
        let before = panel.series[1].clone();
        panel.series[1].line.style = LineStyle::Dash;
        propagate_style(&mut panel, 1, &before, 1);
        for member in [1, 2, 3] {
            assert_eq!(
                panel.series[member].color_source,
                stokesforge_plot::CurveColorSource::Picked
            );
        }
        assert_eq!(
            panel.series[0].color_source,
            stokesforge_plot::CurveColorSource::Automatic,
            "outside the group"
        );
    }

    /// #547: the symbol edits of a group page reach only the members that
    /// draw symbols; a Line member keeps its own.
    #[test]
    fn symbol_edits_skip_the_group_members_that_draw_none() {
        let mut panel = sample_panel();
        panel.series[1].plot_type = PlotType::Scatter;
        panel.series[2].plot_type = PlotType::Line;
        panel.series[3].plot_type = PlotType::LineScatter;
        let own = panel.series[2].symbol.clone();
        let before = panel.series[1].clone();
        panel.series[1].symbol.every = stokesforge_plot::SymbolEvery::new(5).unwrap();
        panel.series[1].symbol.size = 12.0;
        panel.series[1].symbol.shape = stokesforge_plot::SymbolShape::Square;
        propagate_style(&mut panel, 1, &before, 1);
        assert_eq!(panel.series[3].symbol.every.get(), 5);
        assert_eq!(panel.series[3].symbol.size, 12.0);
        assert_eq!(
            panel.series[3].symbol.shape,
            stokesforge_plot::SymbolShape::Square
        );
        assert_eq!(panel.series[2].symbol, own, "the Line member is untouched");
    }

    /// #547: a group page shows the Symbol section when at least one member
    /// draws symbols, and not when none does; painting the page never
    /// changes the symbol of a member that draws none.
    #[test]
    fn the_group_page_shows_the_symbol_section_when_one_member_draws_symbols() {
        let ctx = stokesforge_ui_testkit::context();
        let section = tr!("plot-series-symbol-section");
        let painted = |panel: &mut PanelSpec| {
            let mut selected = 1;
            let mut group: Option<u32> = Some(1);
            page(&ctx, panel, (&mut selected, &mut group), Vec::new());
            let (output, _) = page(&ctx, panel, (&mut selected, &mut group), Vec::new());
            stokesforge_ui_testkit::texts(&output.shapes)
                .iter()
                .any(|t| t.text == section)
        };
        let mut panel = layer_with_group();
        for series in &mut panel.series[1..=3] {
            series.plot_type = PlotType::Line;
        }
        assert!(!painted(&mut panel), "only Line members: hidden");
        panel.series[3].plot_type = PlotType::Scatter;
        panel.series[3].symbol.size = 13.0;
        let first_symbol = panel.series[1].symbol.clone();
        assert!(painted(&mut panel), "a Scatter member: shown");
        assert_eq!(
            panel.series[1].symbol, first_symbol,
            "the Line first member keeps its own symbol"
        );
    }

    /// A layer "A, [B C D]" whose group is called "Batch"; the series
    /// carry the name of their letter.
    fn layer_with_group() -> PanelSpec {
        let mut panel = PanelSpec::default();
        for (n, name) in [(1, "A"), (2, "B"), (3, "C"), (4, "D")] {
            let mut series = SeriesSpec::new(NodeId::from_raw(n));
            series.name = name.into();
            panel.series.push(series);
        }
        for series in &mut panel.series[1..=3] {
            series.group = Some(1);
        }
        assert!(panel.rename_group(1, "Batch"));
        panel
    }

    /// A frame of the series page: returns what was painted and whether it
    /// asks for validation.
    fn page(
        ctx: &egui::Context,
        panel: &mut PanelSpec,
        (selected, group): (&mut usize, &mut Option<u32>),
        events: Vec<egui::Event>,
    ) -> (egui::FullOutput, bool) {
        page_with(
            ctx,
            panel,
            (selected, group),
            &mut ClickState::default(),
            events,
        )
    }

    /// [`page`] with the set of the list kept by the caller (#705).
    fn page_with(
        ctx: &egui::Context,
        panel: &mut PanelSpec,
        (selected, group): (&mut usize, &mut Option<u32>),
        click: &mut ClickState<usize>,
        events: Vec<egui::Event>,
    ) -> (egui::FullOutput, bool) {
        page_full(
            ctx,
            panel,
            (selected, group),
            (click, &mut ClickState::default()),
            events,
        )
    }

    /// [`page_with`] with the set of the headers kept by the caller too.
    fn page_full(
        ctx: &egui::Context,
        panel: &mut PanelSpec,
        (selected, group): (&mut usize, &mut Option<u32>),
        (click, group_click): (&mut ClickState<usize>, &mut ClickState<u32>),
        events: Vec<egui::Event>,
    ) -> (egui::FullOutput, bool) {
        let project = stokesforge_core::Project::new("Series").unwrap();
        let mut env = PickerEnv::default();
        let mut actions = Vec::new();
        let mut commit = false;
        let output =
            stokesforge_ui_testkit::frame_of(ctx, egui::vec2(900.0, 700.0), events, |ui| {
                let text = panel.legend.text.clone();
                commit |= curve_settings_page(
                    ui,
                    panel,
                    0,
                    &text,
                    project.tree(),
                    selected,
                    group,
                    click,
                    group_click,
                    &mut env,
                    &Pick::default(),
                    &mut None,
                    &mut actions,
                    &mut SideState::default(),
                );
            });
        (output, commit)
    }

    fn center_of(output: &egui::FullOutput, text: &str) -> egui::Pos2 {
        stokesforge_ui_testkit::texts(&output.shapes)
            .into_iter()
            .find(|t| t.text == text)
            .unwrap_or_else(|| panic!("text absent: {text}"))
            .center
    }

    /// Left edge of the painted text: the alignment of a row, whatever the
    /// length of its label.
    fn left_of(output: &egui::FullOutput, text: &str) -> f32 {
        output
            .shapes
            .iter()
            .find_map(|painted_shape| match &painted_shape.shape {
                egui::Shape::Text(shape) if shape.galley.text() == text => {
                    Some(shape.visual_bounding_rect().left())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("text absent: {text}"))
    }

    fn click_at(
        ctx: &egui::Context,
        panel: &mut PanelSpec,
        (selected, group): (&mut usize, &mut Option<u32>),
        pos: egui::Pos2,
    ) -> bool {
        click_with(
            ctx,
            panel,
            (selected, group),
            &mut ClickState::default(),
            pos,
            egui::Modifiers::NONE,
        )
    }

    /// A click with `modifiers`, the set of the list kept by the caller (#705).
    fn click_with(
        ctx: &egui::Context,
        panel: &mut PanelSpec,
        (selected, group): (&mut usize, &mut Option<u32>),
        click: &mut ClickState<usize>,
        pos: egui::Pos2,
        modifiers: egui::Modifiers,
    ) -> bool {
        let mut commit = page_with(
            ctx,
            panel,
            (&mut *selected, &mut *group),
            &mut *click,
            vec![
                egui::Event::ModifiersChanged(modifiers),
                egui::Event::PointerMoved(pos),
            ],
        )
        .1;
        for pressed in [true, false] {
            commit |= page_with(
                ctx,
                panel,
                (&mut *selected, &mut *group),
                &mut *click,
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers,
                }],
            )
            .1;
        }
        // One more frame applies the pick, then the modifiers are let go.
        page_with(
            ctx,
            panel,
            (&mut *selected, &mut *group),
            &mut *click,
            vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)],
        );
        commit
    }

    /// #197: the series list arranges a group like the Object Manager, with a
    /// header that carries its name and its members indented below, and no
    /// longer shows it as a suffix on each row.
    #[test]
    fn the_list_arranges_a_group_under_its_named_header() {
        let ctx = stokesforge_ui_testkit::context();
        let mut panel = layer_with_group();
        let mut selected = 0;
        let mut group: Option<u32> = None;
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let (single, header, member) = (
            center_of(&output, "A"),
            center_of(&output, "Batch"),
            center_of(&output, "B"),
        );
        assert!(single.y < header.y && header.y < member.y);
        assert!(
            left_of(&output, "B") > left_of(&output, "A") + 10.0,
            "members are indented relative to a single series"
        );
        assert!(
            stokesforge_ui_testkit::texts(&output.shapes)
                .iter()
                .all(|t| !t.text.contains('·')),
            "no group as a suffix any more"
        );
    }

    /// #170, point 5: a series row with its checkbox has the single height
    /// of list rows (the box is a square of `LIST_ROW_HEIGHT`, centered on the
    /// label) and the rows follow one another with a constant step, whether
    /// the series is single, in a group or the group header. Witness: without
    /// the imposed height, the box falls back to 18 px.
    #[test]
    fn the_series_row_has_the_single_height_with_its_checkbox() {
        use stokesforge_widgets::list_row::LIST_ROW_HEIGHT;
        let ctx = stokesforge_ui_testkit::context();
        let mut panel = layer_with_group();
        let mut selected = 0;
        let mut group: Option<u32> = None;
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        for name in ["A", "B"] {
            let label = center_of(&output, name);
            let boxes: Vec<egui::Rect> = output
                .shapes
                .iter()
                .filter_map(|painted_shape| match &painted_shape.shape {
                    egui::Shape::Rect(rect)
                        if (rect.rect.width() - rect.rect.height()).abs() < 1.0
                            && (rect.rect.width() - LIST_ROW_HEIGHT).abs() < 1.0
                            && (rect.rect.center().y - label.y).abs() < 1.0
                            && rect.rect.center().x < label.x =>
                    {
                        Some(rect.rect)
                    }
                    _ => None,
                })
                .collect();
            assert!(!boxes.is_empty(), "{name}: box of LIST_ROW_HEIGHT missing");
        }
        let (a, batch, b) = (
            center_of(&output, "A"),
            center_of(&output, "Batch"),
            center_of(&output, "B"),
        );
        let step = batch.y - a.y;
        assert!(step >= LIST_ROW_HEIGHT, "rows too tight: {step}");
        assert!(
            ((b.y - batch.y) - step).abs() < 1.0,
            "constant step between single series, header and member: {step} / {}",
            b.y - batch.y
        );
    }

    /// #197: Ungroup makes its series single (style kept), Delete Group
    /// removes them; both ask for validation of the draft.
    #[test]
    fn ungroup_and_delete_a_group_from_the_window() {
        let ctx = stokesforge_ui_testkit::context();
        let mut panel = layer_with_group();
        panel.series[1].line.width = 4.5;
        let mut selected = 1;
        let mut group: Option<u32> = Some(1);
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let pos = center_of(&output, &tr!("curve-group-ungroup"));
        assert!(click_at(&ctx, &mut panel, (&mut selected, &mut group), pos));
        assert!(panel.series.iter().all(|s| s.group.is_none()));
        assert_eq!(panel.series[1].line.width, 4.5, "the style stays");
        assert_eq!(panel.series.len(), 4);
        assert_eq!(group, None, "the page is a curve's now");

        let mut panel = layer_with_group();
        let mut selected = 3;
        let mut group: Option<u32> = Some(1);
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let pos = center_of(&output, &tr!("curve-group-delete"));
        assert!(click_at(&ctx, &mut panel, (&mut selected, &mut group), pos));
        assert_eq!(panel.series.len(), 1, "A stays single");
        assert!(panel.group_names.is_empty());
        let (_, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        assert_eq!(
            selected, 0,
            "the selection falls back on an existing series"
        );
        assert_eq!(group, None, "the page is a curve's now");
    }

    /// A line width typed for one series and a click on another series row:
    /// the width goes to the series it was typed for, the clicked one opens
    /// untouched (#498). Witness: `*selected = index` applied before the page.
    #[test]
    fn a_width_typed_for_one_series_stays_on_it_when_another_row_is_clicked() {
        let ctx = stokesforge_ui_testkit::context();
        let mut panel = layer_with_group();
        let mut selected = 0; // "A", outside a group
        let mut group: Option<u32> = None;
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let width = format!("{}", panel.series[0].line.width);
        let field = center_of(&output, &width);
        click_at(&ctx, &mut panel, (&mut selected, &mut group), field);
        page(
            &ctx,
            &mut panel,
            (&mut selected, &mut group),
            vec![egui::Event::Text("7".into())],
        );
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let row = center_of(&output, "C");
        let untouched = panel.series[2].line.width;
        click_at(&ctx, &mut panel, (&mut selected, &mut group), row);
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        assert_eq!(panel.series[0].line.width, 7.0, "A took the width");
        assert_eq!(panel.series[2].line.width, untouched, "C is untouched");
        assert_eq!(selected, 2, "the clicked row is the edited series");
    }

    /// A group name typed and a click on another group header: the name is
    /// validated on the first group (#498). Witness: the pick applied before
    /// the page.
    #[test]
    fn a_group_name_typed_for_one_group_is_kept_when_another_group_is_clicked() {
        let ctx = stokesforge_ui_testkit::context();
        let mut panel = layer_with_group();
        for (n, name) in [(5, "E"), (6, "F")] {
            let mut series = SeriesSpec::new(NodeId::from_raw(n));
            series.name = name.into();
            series.group = Some(2);
            panel.series.push(series);
        }
        assert!(panel.rename_group(2, "Second"));
        let mut selected = 1; // "B", first member of "Batch"
        let mut group: Option<u32> = Some(1);
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        // "Batch" is painted twice: the list header (left) and the name field.
        let field = stokesforge_ui_testkit::texts(&output.shapes)
            .into_iter()
            .filter(|t| t.text == "Batch")
            .max_by(|a, b| a.center.x.total_cmp(&b.center.x))
            .expect("the name field")
            .center;
        click_at(&ctx, &mut panel, (&mut selected, &mut group), field);
        page(
            &ctx,
            &mut panel,
            (&mut selected, &mut group),
            vec![egui::Event::Text("Foo".into())],
        );
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let header = center_of(&output, "Second");
        click_at(&ctx, &mut panel, (&mut selected, &mut group), header);
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        // The caret sits inside the old name: the typed text is in the middle.
        assert!(
            panel
                .group_label(1)
                .is_some_and(|name| name.contains("Foo")),
            "the first group is renamed: {:?}",
            panel.group_label(1)
        );
        assert_eq!(
            panel.group_label(2),
            Some("Second"),
            "the second is untouched"
        );
        assert_eq!(group, Some(2), "the clicked group's page is open");
    }

    /// #715: the name typed for a color gradient to save is still in its field
    /// on the next pass. Witness: the write of the name at the end of
    /// `gradient_editor` removed empties the field.
    #[test]
    fn a_gradient_save_name_typed_is_still_shown_on_the_next_pass() {
        let ctx = stokesforge_ui_testkit::context();
        let mut panel = layer_with_group();
        // Two stops no preset has: the list reads them as a custom gradient,
        // which offers the name field.
        assert!(panel.set_group_gradient(1, &["#102030".to_owned(), "#a0b0c0".to_owned()]));
        let mut selected = 1;
        let mut group: Option<u32> = Some(1);
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let field = center_of(&output, &tr!("curve-gradient-name-field", "hint"));
        click_at(&ctx, &mut panel, (&mut selected, &mut group), field);
        page(
            &ctx,
            &mut panel,
            (&mut selected, &mut group),
            vec![egui::Event::Text("Mine".into())],
        );
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        assert!(
            stokesforge_ui_testkit::texts(&output.shapes)
                .iter()
                .any(|t| t.text == "Mine"),
            "the typed name is kept"
        );
    }

    /// #715: the custom stops kept while a preset is the group's gradient come
    /// back when "Custom" is picked again. Witness: the write of the stops at the
    /// end of `gradient_editor` removed gives the group the default custom stops.
    #[test]
    fn the_custom_stops_come_back_when_custom_is_picked_after_a_preset() {
        let ctx = stokesforge_ui_testkit::context();
        let mut panel = layer_with_group();
        let mine = vec!["#102030".to_owned(), "#a0b0c0".to_owned()];
        assert!(panel.set_group_gradient(1, &mine));
        let mut selected = 1;
        let mut group: Option<u32> = Some(1);
        // Two passes on the custom gradient: its stops are remembered.
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        // A preset becomes the group's gradient (as picking it would do).
        let preset: Vec<String> = GRADIENT_PRESETS[0]
            .stops
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        assert!(panel.set_group_gradient(1, &preset));
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let combo = center_of(&output, &tr!("curve-gradient-blue-red"));
        click_at(&ctx, &mut panel, (&mut selected, &mut group), combo);
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let custom = center_of(&output, &tr!("curve-gradient-custom"));
        click_at(&ctx, &mut panel, (&mut selected, &mut group), custom);
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        assert_eq!(
            panel.group_gradient(1).map(<[String]>::to_vec),
            Some(mine),
            "Custom gives back the stops kept before the preset"
        );
    }

    /// #197: joining a group places the series after its members, and
    /// the selection follows the series.
    #[test]
    fn joining_a_group_moves_the_series_and_the_selection_follows() {
        let mut panel = layer_with_group();
        let mut ui_selected = 0;
        let mut group: Option<u32> = None;
        let ctx = stokesforge_ui_testkit::context();
        // "A" (rank 0) joins group 1 by the same path as the dropdown.
        let moved = panel.set_series_group(ui_selected, Some(1)).unwrap();
        ui_selected = moved;
        assert_eq!(ui_selected, 3);
        assert_eq!(
            panel
                .series
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>(),
            ["B", "C", "D", "A"]
        );
        let (output, _) = page(&ctx, &mut panel, (&mut ui_selected, &mut group), Vec::new());
        assert!(center_of(&output, "A").y > center_of(&output, "D").y);
    }

    /// #209: joining a group **through the window's dropdown** (and not by
    /// calling `set_series_group` directly) places the series after the
    /// members, and the editor keeps the same series (`*index = moved`
    /// in `membership_editor`). Witness: before the choice, the edited series is
    /// at rank 0, which it leaves.
    #[test]
    fn the_dropdown_joins_a_group_and_the_editor_follows_the_series() {
        let ctx = stokesforge_ui_testkit::context();
        let mut panel = layer_with_group();
        let mut selected = 0; // "A", outside a group
        let mut group: Option<u32> = None;
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        // Other rows of the page also read "None": the one of the Group row.
        let row_y = center_of(&output, &tr!("curve-group-field")).y;
        let list = stokesforge_ui_testkit::texts(&output.shapes)
            .into_iter()
            .find(|t| t.text == tr!("curve-group-none") && (t.center.y - row_y).abs() < 4.0)
            .expect("the Group dropdown")
            .center;
        assert!(
            !click_at(&ctx, &mut panel, (&mut selected, &mut group), list),
            "opening the list changes nothing"
        );
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let pos = center_of(
            &output,
            &tr!("curve-group-entry", group = "Batch", count = 3),
        );
        assert!(
            click_at(&ctx, &mut panel, (&mut selected, &mut group), pos),
            "the choice asks for validation"
        );
        let names: Vec<&str> = panel.series.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["B", "C", "D", "A"], "A joins the end of the group");
        assert_eq!(panel.series[3].group, Some(1));
        assert_eq!(selected, 3);
        assert_eq!(
            panel.series[selected].name, "A",
            "the editor follows the series"
        );
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        assert!(
            stokesforge_ui_testkit::texts(&output.shapes)
                .iter()
                .any(|t| t.text == tr!("curve-group-entry", group = "Batch", count = 4)),
            "the list now shows the series' group"
        );
    }

    /// #705: the dropdown that moves the lead into a group keeps the other
    /// curves selected, mapped through the new order. Witness: `click.remap`
    /// removed from `membership_editor`: the set is reset to the lead alone.
    #[test]
    fn the_dropdown_keeps_the_set_through_the_new_order() {
        let ctx = stokesforge_ui_testkit::context();
        let mut panel = layer_with_group();
        let (mut selected, mut group) = (0, None); // "A", outside a group
        let mut click = ClickState {
            selection: [0, 2].into_iter().collect(), // A and C
            added: vec![2, 0],
            anchor: Some(0),
            ..Default::default()
        };
        page_with(
            &ctx,
            &mut panel,
            (&mut selected, &mut group),
            &mut click,
            vec![],
        );
        let (output, _) = page_with(
            &ctx,
            &mut panel,
            (&mut selected, &mut group),
            &mut click,
            vec![],
        );
        let row_y = center_of(&output, &tr!("curve-group-field")).y;
        let list = stokesforge_ui_testkit::texts(&output.shapes)
            .into_iter()
            .find(|t| t.text == tr!("curve-group-none") && (t.center.y - row_y).abs() < 4.0)
            .expect("the Group dropdown")
            .center;
        click_with(
            &ctx,
            &mut panel,
            (&mut selected, &mut group),
            &mut click,
            list,
            egui::Modifiers::NONE,
        );
        let (output, _) = page_with(
            &ctx,
            &mut panel,
            (&mut selected, &mut group),
            &mut click,
            vec![],
        );
        let pos = center_of(
            &output,
            &tr!("curve-group-entry", group = "Batch", count = 3),
        );
        click_with(
            &ctx,
            &mut panel,
            (&mut selected, &mut group),
            &mut click,
            pos,
            egui::Modifiers::NONE,
        );
        assert_eq!(names(&panel), ["B", "C", "D", "A"]);
        assert_eq!(selected, 3, "the lead follows");
        assert_eq!(sorted(&click), [1, 3], "A and C, at their new ranks");
    }

    /// #705: Ctrl+click on the lead gives the lead to the curve added last
    /// before it, not to the first one in list order (the rule of
    /// `GraphView::toggle_series`). Witness: the first curve of the list taken
    /// instead of `last_added`: the lead is A.
    #[test]
    fn taking_the_lead_out_gives_it_to_the_curve_added_last_before() {
        let ctx = stokesforge_ui_testkit::context();
        let mut panel = five_singles();
        let (mut selected, mut group, mut click) = (0, None, ClickState::default());
        for (name, modifiers) in [
            ("A", egui::Modifiers::NONE),
            ("D", egui::Modifiers::COMMAND),
            ("B", egui::Modifiers::COMMAND),
            ("B", egui::Modifiers::COMMAND),
        ] {
            click_row(
                &ctx,
                &mut panel,
                (&mut selected, &mut group),
                &mut click,
                name,
                modifiers,
            );
        }
        assert_eq!(sorted(&click), [0, 3]);
        assert_eq!(selected, 3, "D was added just before B");
    }

    /// The texts painted at the left of the list (its header and rows).
    fn bold_in_the_list(output: &egui::FullOutput, text: &str) -> Option<bool> {
        stokesforge_ui_testkit::texts(&output.shapes)
            .into_iter()
            .filter(|t| t.text == text)
            .min_by(|a, b| a.center.x.total_cmp(&b.center.x))
            .map(|t| t.bold)
    }

    /// #510: the list selection chooses the page. A group header opens the
    /// group page (Name, Ungroup, gradient; no curve fields), a member the
    /// curve page (curve fields, Leave Group; no Ungroup, no gradient).
    /// Witness: a header pick that sets only the series leaves the curve page.
    #[test]
    fn the_list_selection_chooses_the_group_page_or_the_curve_page() {
        let ctx = stokesforge_ui_testkit::context();
        let mut panel = layer_with_group();
        let mut selected = 0;
        let mut group: Option<u32> = None;
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let header = center_of(&output, "Batch");
        click_at(&ctx, &mut panel, (&mut selected, &mut group), header);
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        assert_eq!(group, Some(1));
        let shown = |output: &egui::FullOutput, key: String| {
            stokesforge_ui_testkit::texts(&output.shapes)
                .iter()
                .any(|t| t.text == key)
        };
        assert!(shown(&output, tr!("curve-group-ungroup")));
        assert!(shown(&output, tr!("curve-gradient-field")));
        assert!(!shown(&output, tr!("plot-series-plot-type")));
        assert!(!shown(&output, tr!("curve-group-leave")));

        // One highlight: the header, no row.
        assert_eq!(bold_in_the_list(&output, "Batch"), Some(true));
        for row in ["A", "B", "C", "D"] {
            assert_eq!(bold_in_the_list(&output, row), Some(false), "{row}");
        }

        let member = center_of(&output, "C");
        click_at(&ctx, &mut panel, (&mut selected, &mut group), member);
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        assert_eq!((selected, group), (2, None));
        assert!(shown(&output, tr!("curve-group-leave")));
        assert!(shown(&output, tr!("plot-series-plot-type")));
        assert!(!shown(&output, tr!("curve-group-ungroup")));
        assert!(!shown(&output, tr!("curve-gradient-field")));
        // The reverse: the row, no header.
        assert_eq!(bold_in_the_list(&output, "C"), Some(true));
        assert_eq!(bold_in_the_list(&output, "Batch"), Some(false));
        assert_eq!(bold_in_the_list(&output, "B"), Some(false));
    }

    /// #510: a width typed on the group page reaches every member, and the
    /// member page opened by the next click is untouched; the reverse, a width
    /// typed on a curve page, changes that member only. Witness: a group page
    /// that uses the same target as its first member leaves the draft
    /// unvalidated when the click moves on.
    #[test]
    fn a_width_typed_on_the_group_page_reaches_every_member_and_not_the_reverse() {
        let ctx = stokesforge_ui_testkit::context();
        // Group page, then the first member.
        let mut panel = layer_with_group();
        let mut selected = 1;
        let mut group: Option<u32> = Some(1);
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let width = format!("{}", panel.series[1].line.width);
        let field = center_of(&output, &width);
        click_at(&ctx, &mut panel, (&mut selected, &mut group), field);
        page(
            &ctx,
            &mut panel,
            (&mut selected, &mut group),
            vec![egui::Event::Text("7".into())],
        );
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let row = center_of(&output, "B");
        click_at(&ctx, &mut panel, (&mut selected, &mut group), row);
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        for (member, series) in (1..).zip(&panel.series[1..=3]) {
            assert_eq!(series.line.width, 7.0, "member {member}");
        }
        assert_eq!(
            panel.series[0].line.width,
            SeriesSpec::new(NodeId::from_raw(1)).line.width
        );
        assert_eq!((selected, group), (1, None), "the member page is open");

        // Curve page of C, then the header.
        let mut panel = layer_with_group();
        let mut selected = 2;
        let mut group: Option<u32> = None;
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let before = panel.series[2].line.width;
        let field = center_of(&output, &format!("{before}"));
        click_at(&ctx, &mut panel, (&mut selected, &mut group), field);
        page(
            &ctx,
            &mut panel,
            (&mut selected, &mut group),
            vec![egui::Event::Text("9".into())],
        );
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let header = center_of(&output, "Batch");
        click_at(&ctx, &mut panel, (&mut selected, &mut group), header);
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        assert_eq!(panel.series[2].line.width, 9.0, "C took the width");
        assert_eq!(panel.series[1].line.width, before, "B untouched");
        assert_eq!(panel.series[3].line.width, before, "D untouched");
        assert_eq!(group, Some(1), "the group page is open");

        // A draft left open on the group page does not show on the page of its
        // first member when the page changes by another way than a pick: the
        // two pages have different targets.
        let mut panel = layer_with_group();
        let mut selected = 1;
        let mut group: Option<u32> = Some(1);
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let width = format!("{}", panel.series[1].line.width);
        let field = center_of(&output, &width);
        click_at(&ctx, &mut panel, (&mut selected, &mut group), field);
        page(
            &ctx,
            &mut panel,
            (&mut selected, &mut group),
            vec![egui::Event::Text("9".into())],
        );
        group = None;
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        assert!(
            stokesforge_ui_testkit::texts(&output.shapes)
                .iter()
                .any(|t| t.text == width),
            "the member page shows its own width"
        );
    }

    /// #510: the list's Move Up / Move Down move what is selected: the whole
    /// group on a group page (which stays on it), one series within its group
    /// on a curve page. Witness: `move_series` whatever the page.
    #[test]
    fn the_list_buttons_move_the_selected_group_or_the_selected_series() {
        let ctx = stokesforge_ui_testkit::context();
        let mut panel = layer_with_group();
        let mut extra = SeriesSpec::new(NodeId::from_raw(5));
        extra.name = "E".into();
        panel.series.push(extra);
        let mut selected = 1;
        let mut group: Option<u32> = Some(1);
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let down = center_of(&output, &tr!("action-move-series-down"));
        assert!(click_at(
            &ctx,
            &mut panel,
            (&mut selected, &mut group),
            down
        ));
        let names: Vec<&str> = panel.series.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["A", "E", "B", "C", "D"], "the group moved");
        assert_eq!(group, Some(1), "the group page stays");
        assert_eq!(panel.series[selected].name, "B");

        // On a member: it moves within its group.
        let mut panel = layer_with_group();
        let mut selected = 1;
        let mut group: Option<u32> = None;
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let down = center_of(&output, &tr!("action-move-series-down"));
        assert!(click_at(
            &ctx,
            &mut panel,
            (&mut selected, &mut group),
            down
        ));
        let names: Vec<&str> = panel.series.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["A", "C", "B", "D"], "B moved within the group");
        assert_eq!(panel.series[selected].name, "B");
        assert_eq!(group, None);
    }

    /// Five single series A..E, named by their letter.
    fn five_singles() -> PanelSpec {
        let mut panel = PanelSpec::default();
        for (n, name) in [(1, "A"), (2, "B"), (3, "C"), (4, "D"), (5, "E")] {
            let mut series = SeriesSpec::new(NodeId::from_raw(n));
            series.name = name.into();
            panel.series.push(series);
        }
        panel
    }

    fn sorted(click: &ClickState<usize>) -> Vec<usize> {
        let mut set: Vec<usize> = click.selection.iter().copied().collect();
        set.sort_unstable();
        set
    }

    /// Clicks the row named `name` with `modifiers` on the live list.
    fn click_row(
        ctx: &egui::Context,
        panel: &mut PanelSpec,
        state: (&mut usize, &mut Option<u32>),
        click: &mut ClickState<usize>,
        name: &str,
        modifiers: egui::Modifiers,
    ) {
        let (selected, group) = state;
        let (output, _) = page_with(
            ctx,
            panel,
            (&mut *selected, &mut *group),
            &mut *click,
            vec![],
        );
        let pos = center_of(&output, name);
        click_with(ctx, panel, (selected, group), click, pos, modifiers);
    }

    /// #705: Ctrl+click adds a row to the selection and makes it the lead the
    /// right-hand page shows; Ctrl+click on a selected row takes it out.
    /// Witness: `click.command` not read (the second click replaces the set).
    #[test]
    fn ctrl_click_selects_two_rows_and_the_page_shows_the_lead() {
        let ctx = stokesforge_ui_testkit::context();
        let mut panel = five_singles();
        let (mut selected, mut group, mut click) = (0, None, ClickState::default());
        for (name, modifiers) in [
            ("A", egui::Modifiers::NONE),
            ("C", egui::Modifiers::COMMAND),
        ] {
            click_row(
                &ctx,
                &mut panel,
                (&mut selected, &mut group),
                &mut click,
                name,
                modifiers,
            );
        }
        assert_eq!(sorted(&click), [0, 2]);
        assert_eq!((selected, group), (2, None), "the page is the lead's");
        click_row(
            &ctx,
            &mut panel,
            (&mut selected, &mut group),
            &mut click,
            "C",
            egui::Modifiers::COMMAND,
        );
        assert_eq!(
            sorted(&click),
            [0],
            "Ctrl+click on a selected row removes it"
        );
        assert_eq!(selected, 0, "the page goes to the curve left");
    }

    /// #705: Shift+click selects the rows from the anchor to the row, in list
    /// order. Witness: `click.shift` not read (only the row is selected).
    #[test]
    fn shift_click_selects_the_range_from_the_anchor() {
        let ctx = stokesforge_ui_testkit::context();
        let mut panel = five_singles();
        let (mut selected, mut group, mut click) = (0, None, ClickState::default());
        for (name, modifiers) in [("B", egui::Modifiers::NONE), ("D", egui::Modifiers::SHIFT)] {
            click_row(
                &ctx,
                &mut panel,
                (&mut selected, &mut group),
                &mut click,
                name,
                modifiers,
            );
        }
        assert_eq!(sorted(&click), [1, 2, 3]);
        assert_eq!(selected, 3, "the row clicked is the lead");
    }

    /// #705: Move Up / Move Down move the whole selection one step.
    /// Witness: the `set.len() > 1` branch removed (only the lead moves).
    #[test]
    fn the_list_buttons_move_the_selected_block_one_step() {
        let ctx = stokesforge_ui_testkit::context();
        let mut panel = five_singles();
        let (mut selected, mut group, mut click) = (1, None, ClickState::default());
        click.selection = [1, 2].into_iter().collect();
        click.anchor = Some(1);
        let (output, _) = page_with(
            &ctx,
            &mut panel,
            (&mut selected, &mut group),
            &mut click,
            Vec::new(),
        );
        let down = center_of(&output, &tr!("action-move-series-down"));
        click_with(
            &ctx,
            &mut panel,
            (&mut selected, &mut group),
            &mut click,
            down,
            egui::Modifiers::NONE,
        );
        assert_eq!(names(&panel), ["A", "D", "B", "C", "E"], "both moved down");
        assert_eq!(sorted(&click), [2, 3], "the set follows the ranks");
        assert_eq!(panel.series[selected].name, "B", "the lead follows too");
    }

    /// #510: the colour bar is not on the group page: a group that IS on the
    /// bar shows its gradient editor and nothing of the bar (no box, no
    /// range, no break label, no chain, no link). Graph Properties › Legend
    /// holds them. Witness: the box (or any bar row) drawn again fails.
    #[test]
    fn the_group_page_has_no_color_bar_rows() {
        let ctx = stokesforge_ui_testkit::context();
        let mut panel = layer_with_group();
        for (n, name) in [(5, "E"), (6, "F")] {
            let mut series = SeriesSpec::new(NodeId::from_raw(n));
            series.name = name.into();
            series.group = Some(2);
            panel.series.push(series);
        }
        super::super::color_bar_settings::put_group_on_bar(&mut panel, 1);
        super::super::color_bar_settings::put_group_on_bar(&mut panel, 2);
        let mut selected = 1;
        let mut group: Option<u32> = Some(1);
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        let painted = stokesforge_ui_testkit::texts(&output.shapes);
        let shown = |key: String| painted.iter().any(|t| t.text == key);
        assert!(shown(tr!("curve-gradient-field")), "the page is drawn");
        for key in [
            tr!("plot-color-bar-group-on"),
            tr!("plot-color-bar-chain"),
            tr!("plot-color-bar-group-break"),
            tr!("plot-axes-from"),
        ] {
            assert!(!shown(key.clone()), "{key}");
        }
    }

    /// #510: a group that no longer exists under the draft (an Undo, a
    /// script) leaves the group page for the page of a curve that exists.
    /// Witness: a stale `selected_group` keeps drawing a page of nothing.
    #[test]
    fn a_group_removed_under_the_draft_gives_the_page_back_to_a_curve() {
        let ctx = stokesforge_ui_testkit::context();
        let mut panel = layer_with_group();
        let mut selected = 1;
        let mut group: Option<u32> = Some(1);
        page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        assert!(panel.remove_group(1));
        let (output, _) = page(&ctx, &mut panel, (&mut selected, &mut group), Vec::new());
        assert_eq!(group, None);
        assert!(selected < panel.series.len());
        assert!(stokesforge_ui_testkit::texts(&output.shapes)
            .iter()
            .any(|t| t.text == tr!("plot-series-plot-type")));
    }

    /// Opens the color picker of the line color on the curve page of series
    /// `selected`: true if the picker (its « Custom color » box) appears.
    fn line_color_opens(panel: &mut PanelSpec, selected: usize) -> bool {
        let ctx = stokesforge_ui_testkit::context();
        let mut selected = selected;
        let mut group: Option<u32> = None;
        page(&ctx, panel, (&mut selected, &mut group), Vec::new());
        let (output, _) = page(&ctx, panel, (&mut selected, &mut group), Vec::new());
        let label = center_of(&output, &tr!("plot-series-line-color"));
        let swatch = output
            .shapes
            .iter()
            .filter_map(|painted| match &painted.shape {
                egui::Shape::Rect(rect)
                    if rect.rect.width() <= 24.0
                        && (rect.rect.center().y - label.y).abs() < 3.0
                        && rect.rect.center().x > label.x + 20.0 =>
                {
                    Some(rect.rect.center())
                }
                _ => None,
            })
            .min_by(|a, b| a.x.total_cmp(&b.x))
            .expect("the color swatch");
        click_at(&ctx, panel, (&mut selected, &mut group), swatch);
        page(&ctx, panel, (&mut selected, &mut group), Vec::new());
        let (output, _) = page(&ctx, panel, (&mut selected, &mut group), Vec::new());
        stokesforge_ui_testkit::texts(&output.shapes)
            .iter()
            .any(|t| t.text == tr!("color-custom"))
    }

    /// #510 D4: a member of a gradient group keeps an editable color on its
    /// curve page; it is greyed only while a visible color bar gives it.
    /// Witness: a reason taken from the gradient too greys the first case.
    #[test]
    fn a_member_of_a_gradient_group_keeps_its_own_color_unless_the_bar_gives_it() {
        let mut panel = layer_with_group();
        let first: Vec<&str> = stokesforge_plot::GRADIENT_PRESETS[0].stops.to_vec();
        assert!(panel.set_group_gradient(1, &first));
        assert!(line_color_opens(&mut panel, 1), "gradient only: editable");
        super::super::color_bar_settings::put_group_on_bar(&mut panel, 1);
        assert!(!line_color_opens(&mut panel, 1), "bar: greyed");
    }

    /// The live series page, to drive a drag and drop frame by
    /// frame: the draft changes right away, without preview.
    struct Bench {
        project: stokesforge_core::Project,
        panel: PanelSpec,
        selected: usize,
        group: Option<u32>,
        click: ClickState<usize>,
        group_click: ClickState<u32>,
        committed: bool,
        drag: Option<Live>,
    }

    fn bench(panel: PanelSpec, selected: usize) -> egui_kittest::Harness<'static, Bench> {
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .build_ui_state(
                |ui, bench: &mut Bench| {
                    // As the shell does at the start of every pass.
                    object_dnd::forget_abandoned(ui.ctx(), &mut bench.drag);
                    let mut env = PickerEnv::default();
                    let mut actions = Vec::new();
                    let text = bench.panel.legend.text.clone();
                    bench.committed |= curve_settings_page(
                        ui,
                        &mut bench.panel,
                        0,
                        &text,
                        bench.project.tree(),
                        &mut bench.selected,
                        &mut bench.group,
                        &mut bench.click,
                        &mut bench.group_click,
                        &mut env,
                        &Pick::default(),
                        &mut bench.drag,
                        &mut actions,
                        &mut SideState::default(),
                    );
                },
                Bench {
                    project: stokesforge_core::Project::new("Series").unwrap(),
                    panel,
                    selected,
                    group: None,
                    click: ClickState::default(),
                    group_click: ClickState::default(),
                    committed: false,
                    drag: None,
                },
            );
        harness
            .ctx
            .set_fonts(stokesforge_render_egui::font_definitions());
        stokesforge_widgets::theme::install(&harness.ctx);
        harness.run();
        harness
    }

    fn handle(harness: &egui_kittest::Harness<'static, Bench>, name: &str) -> egui::Rect {
        use egui_kittest::kittest::Queryable;
        harness.get_by_label(name).rect()
    }

    /// Grabs the handle of `name` and leads it onto the top of the row of `onto`.
    fn drag(harness: &mut egui_kittest::Harness<'static, Bench>, name: &str, onto: &str) {
        let to = hold(harness, name, onto);
        harness.drop_at(to);
        harness.run();
    }

    /// [`drag`] without the release: the pointer stays on the top of the row of
    /// `onto`, whose place is returned.
    fn hold(
        harness: &mut egui_kittest::Harness<'static, Bench>,
        name: &str,
        onto: &str,
    ) -> egui::Pos2 {
        hold_to(harness, name, |harness| {
            let target = handle(harness, onto);
            egui::pos2(target.center().x, target.top() + 1.0)
        })
    }

    /// [`hold`] onto a place read once the list has closed up on the rows
    /// grabbed along.
    fn hold_to(
        harness: &mut egui_kittest::Harness<'static, Bench>,
        name: &str,
        place: impl FnOnce(&egui_kittest::Harness<'static, Bench>) -> egui::Pos2,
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
        // The target is read once the list has closed up on the rows grabbed along.
        let to = place(harness);
        for _ in 0..3 {
            harness.hover_at(to);
            harness.step();
        }
        to
    }

    fn names(panel: &PanelSpec) -> Vec<&str> {
        panel.series.iter().map(|s| s.name.as_str()).collect()
    }

    /// A single series dragged onto a member joins the group; the draft
    /// is changed right away and the edited series follows it.
    #[test]
    fn dragging_a_single_series_onto_a_member_makes_it_join_the_group() {
        let mut harness = bench(layer_with_group(), 0);
        drag(&mut harness, "A", "B");
        let bench = harness.state();
        assert!(bench.committed, "the draft is to be validated");
        let a = bench
            .panel
            .series
            .iter()
            .position(|s| s.name == "A")
            .unwrap();
        assert_eq!(bench.panel.series[a].group, Some(1));
        assert_eq!(bench.panel.group_members(1).len(), 4);
        assert_eq!(bench.selected, a, "the edited series follows its place");
    }

    /// A member dragged onto a single series leaves its group.
    #[test]
    fn dragging_a_member_onto_a_single_series_makes_it_leave_the_group() {
        let mut harness = bench(layer_with_group(), 1);
        drag(&mut harness, "B", "A");
        let bench = harness.state();
        assert_eq!(names(&bench.panel), ["B", "A", "C", "D"]);
        assert_eq!(bench.panel.series[0].group, None);
        assert_eq!(bench.panel.group_members(1), [2, 3]);
        assert_eq!(bench.selected, 0);
    }

    /// A single series and a group swap; the group is dragged as a block.
    #[test]
    fn dragging_a_group_moves_it_as_a_block_and_the_selection_follows() {
        let mut harness = bench(layer_with_group(), 2);
        drag(&mut harness, "Batch", "A");
        let bench = harness.state();
        assert_eq!(names(&bench.panel), ["B", "C", "D", "A"]);
        assert_eq!(bench.panel.group_members(1), [0, 1, 2]);
        // Grabbing the header chooses the group page, on its first series "B".
        assert_eq!(bench.group, Some(1));
        assert_eq!(bench.panel.series[bench.selected].name, "B");
    }

    /// Between two independent series, two series swap.
    #[test]
    fn dragging_an_independent_series_onto_another_swaps_them() {
        let mut panel = PanelSpec::default();
        for (n, name) in [(1, "A"), (2, "B"), (3, "C")] {
            let mut series = SeriesSpec::new(NodeId::from_raw(n));
            series.name = name.into();
            panel.series.push(series);
        }
        let mut harness = bench(panel, 0);
        drag(&mut harness, "A", "C");
        assert_eq!(names(&harness.state().panel), ["B", "C", "A"]);
        assert_eq!(harness.state().selected, 2);
    }

    /// A drag state that belongs to the Object Manager (a graph) is not the
    /// series window's: with a row drag in progress, the list shows no
    /// end-of-list row and the draft stays as it was.
    #[test]
    fn the_object_manager_drag_state_does_not_drive_the_series_list() {
        let mut harness = bench(layer_with_group(), 0);
        let from = handle(&harness, "A").center();
        harness.hover_at(from);
        harness.step();
        harness.drag_at(from);
        harness.step();
        harness.hover_at(from + egui::vec2(14.0, 0.0));
        harness.step();
        harness.state_mut().drag = Some(Live {
            graph: Some(NodeId::from_raw(9)),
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
        let target = handle(&harness, "B");
        for _ in 0..3 {
            harness.hover_at(egui::pos2(target.center().x, target.top() + 1.0));
            harness.step();
        }
        use egui_kittest::kittest::Queryable;
        assert!(
            harness.query_by_label(&tr!("object-drag-end")).is_none(),
            "no end-of-list row for a state of the Object Manager"
        );
        assert_eq!(names(&harness.state().panel), ["A", "B", "C", "D"]);
        assert!(!harness.state().committed);
    }

    /// #705: a selected row grabbed with another selected takes it along: both
    /// are gathered at the drop in list order, and the set follows their ranks.
    /// Witness: the `together` branch of the grab removed (A alone moves).
    #[test]
    fn dragging_a_selected_row_drags_the_whole_selection() {
        let mut harness = bench(five_singles(), 0);
        harness.state_mut().click.selection = [0, 2].into_iter().collect();
        harness.state_mut().click.anchor = Some(0);
        drag(&mut harness, "A", "E");
        let bench = harness.state();
        assert_eq!(names(&bench.panel), ["B", "D", "E", "A", "C"]);
        assert_eq!(
            sorted(&bench.click),
            [3, 4],
            "the set kept at its new ranks"
        );
        assert_eq!(bench.panel.series[bench.selected].name, "A");
        assert!(bench.committed);
    }

    /// #705: an unselected row dragged goes alone and becomes the selection.
    /// Witness: the `else` branch of the grab removed (the old set stays).
    #[test]
    fn dragging_an_unselected_row_moves_it_alone_and_selects_it() {
        let mut harness = bench(five_singles(), 0);
        harness.state_mut().click.selection = [0, 2].into_iter().collect();
        drag(&mut harness, "B", "E");
        let bench = harness.state();
        assert_eq!(names(&bench.panel), ["A", "C", "D", "E", "B"]);
        assert_eq!(sorted(&bench.click), [4]);
        assert_eq!(bench.selected, 4);
    }

    /// A, then group 1 "G1" [B, C], group 2 "G2" [D, E], then F.
    fn two_groups() -> PanelSpec {
        let mut panel = PanelSpec::default();
        for (n, name) in [(1, "A"), (2, "B"), (3, "C"), (4, "D"), (5, "E"), (6, "F")] {
            let mut series = SeriesSpec::new(NodeId::from_raw(n));
            series.name = name.into();
            panel.series.push(series);
        }
        for series in &mut panel.series[1..=2] {
            series.group = Some(1);
        }
        for series in &mut panel.series[3..=4] {
            series.group = Some(2);
        }
        assert!(panel.rename_group(1, "G1"));
        assert!(panel.rename_group(2, "G2"));
        panel
    }

    /// The bench of [`two_groups`] on the group page of group 1, with both
    /// headers selected.
    fn two_headers_selected() -> egui_kittest::Harness<'static, Bench> {
        let mut harness = bench(two_groups(), 1);
        let state = harness.state_mut();
        state.group = Some(1);
        state.group_click.selection = [1, 2].into_iter().collect();
        state.group_click.added = vec![2, 1];
        state.group_click.anchor = Some(1);
        harness.run();
        harness
    }

    /// #705: a selected header grabbed takes the selected headers with it: both
    /// groups are gathered at the drop, the set keeps both. Witness: the block
    /// of the header grab removed: G1 alone moves.
    #[test]
    fn dragging_a_selected_header_drags_every_selected_header() {
        let mut harness = two_headers_selected();
        drag(&mut harness, "G1", "A");
        let bench = harness.state();
        assert_eq!(names(&bench.panel), ["B", "C", "D", "E", "A", "F"]);
        assert_eq!(bench.group, Some(1), "the lead header stays the page");
        assert_eq!(
            bench.group_click.selection,
            [1, 2].into_iter().collect(),
            "both headers stay selected"
        );
        assert!(bench.committed);
    }

    /// #705: an unselected header dragged goes alone and becomes the selection.
    /// Witness: the `reset_to` of the header grab removed: the old set stays.
    #[test]
    fn dragging_an_unselected_header_moves_it_alone_and_selects_it() {
        let mut harness = bench(two_groups(), 0);
        harness.state_mut().group = Some(1);
        harness.state_mut().group_click.selection = [1].into_iter().collect();
        harness.run();
        drag(&mut harness, "G2", "A");
        let bench = harness.state();
        assert_eq!(names(&bench.panel), ["D", "E", "A", "B", "C", "F"]);
        assert_eq!(bench.group, Some(2));
        assert_eq!(bench.group_click.selection, [2].into_iter().collect());
    }

    /// #705: Move Down with two headers selected moves both one step, in one
    /// draft commit; the page stays on the group page. Witness: the
    /// `groups.len() > 1` arm removed (the lead alone moves, G1 past G2).
    #[test]
    fn the_list_buttons_move_the_selected_headers_one_step() {
        let ctx = stokesforge_ui_testkit::context();
        let mut panel = two_groups();
        let (mut selected, mut group) = (1, Some(1));
        let (mut click, mut group_click) = (ClickState::default(), ClickState::default());
        group_click.selection = [1, 2].into_iter().collect();
        group_click.anchor = Some(1);
        let (output, _) = page_full(
            &ctx,
            &mut panel,
            (&mut selected, &mut group),
            (&mut click, &mut group_click),
            Vec::new(),
        );
        let down = center_of(&output, &tr!("action-move-series-down"));
        let events = vec![
            egui::Event::PointerMoved(down),
            egui::Event::PointerButton {
                pos: down,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::PointerButton {
                pos: down,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        let (_, commit) = page_full(
            &ctx,
            &mut panel,
            (&mut selected, &mut group),
            (&mut click, &mut group_click),
            events,
        );
        assert!(commit, "one draft commit");
        assert_eq!(names(&panel), ["A", "F", "B", "C", "D", "E"]);
        assert_eq!(group, Some(1), "the group page stays");
        assert_eq!(group_click.selection, [1, 2].into_iter().collect());
    }

    /// #705: a single-row drag moves the set with the row at once, not one
    /// frame later: right after the step the set holds the new rank. Witness:
    /// the `remap` of the set removed from the step: the old rank stays.
    #[test]
    fn a_single_row_drag_remaps_the_set_in_the_same_frame() {
        use egui_kittest::kittest::Queryable;
        let mut harness = bench(five_singles(), 0);
        harness.run();
        let from = handle(&harness, "A").center();
        let target = handle(&harness, "C");
        let to = egui::pos2(target.center().x, target.top() + 1.0);
        harness.hover_at(from);
        harness.step();
        harness.drag_at(from);
        harness.step();
        harness.hover_at(from + egui::vec2(14.0, 0.0));
        harness.step();
        harness.hover_at(from + egui::vec2(20.0, 0.0));
        harness.step();
        for _ in 0..3 {
            harness.hover_at(to);
            harness.step();
            if names(&harness.state().panel)[0] != "A" {
                break;
            }
        }
        let bench = harness.state();
        assert_ne!(names(&bench.panel)[0], "A", "the row moved");
        let rank = bench
            .panel
            .series
            .iter()
            .position(|s| s.name == "A")
            .unwrap();
        assert_eq!(sorted(&bench.click), [rank], "the set follows at once");
        assert_eq!(bench.click.anchor, Some(rank));
        let _ = harness.query_by_label("A");
    }

    /// The Series list under the gesture table of the multi-selection lists
    /// (#705): the live list of `bench`, its rows clicked and dragged through
    /// AccessKit. The Object Manager runs the same table.
    struct SeriesListSurface {
        kind: stokesforge_ui_testkit::list_gestures::Kind,
        harness: Option<egui_kittest::Harness<'static, Bench>>,
        /// Where the pointer is held by a `Hold`, until the `Release`.
        holding: Option<egui::Pos2>,
    }

    impl SeriesListSurface {
        fn harness(&mut self) -> &mut egui_kittest::Harness<'static, Bench> {
            self.harness.as_mut().expect("opened")
        }

        fn label(&self, row: usize) -> String {
            match self.kind {
                stokesforge_ui_testkit::list_gestures::Kind::Curve => format!("S{row}"),
                stokesforge_ui_testkit::list_gestures::Kind::Group => format!("G{row}"),
            }
        }

        /// The number of a row, from its name ("S3", "G3").
        fn row_of(name: &str) -> usize {
            name[1..].parse().expect("a row name")
        }

        /// Frames that let egui forget the last click: two clicks in a row on
        /// one spot would be a double-click.
        fn settle(&mut self) {
            for _ in 0..40 {
                self.harness().step();
            }
        }
    }

    impl stokesforge_ui_testkit::list_gestures::ListSurface for SeriesListSurface {
        fn name(&self) -> &'static str {
            "Series list"
        }

        fn open(&mut self, kind: stokesforge_ui_testkit::list_gestures::Kind) {
            use stokesforge_ui_testkit::list_gestures::{Kind, ROWS};
            self.kind = kind;
            self.holding = None;
            let mut panel = PanelSpec::default();
            for row in 0..ROWS {
                match kind {
                    Kind::Curve => {
                        let mut series = SeriesSpec::new(NodeId::from_raw(row as u64 + 1));
                        series.name = format!("S{row}");
                        panel.series.push(series);
                    }
                    Kind::Group => {
                        for member in ["a", "b"] {
                            let mut series = SeriesSpec::new(NodeId::from_raw(2 * row as u64 + 1));
                            series.name = format!("s{row}{member}");
                            series.group = Some(row as u32 + 1);
                            panel.series.push(series);
                        }
                    }
                }
            }
            if kind == Kind::Group {
                for row in 0..ROWS {
                    assert!(panel.rename_group(row as u32 + 1, &format!("G{row}")));
                }
            }
            self.harness = Some(bench(panel, 0));
        }

        fn act(&mut self, gesture: stokesforge_ui_testkit::list_gestures::Gesture) {
            use egui_kittest::kittest::Queryable;
            use stokesforge_ui_testkit::list_gestures::Gesture;
            match gesture {
                Gesture::Click { row, shift, ctrl } => {
                    let modifiers = egui::Modifiers {
                        shift,
                        command: ctrl,
                        ctrl,
                        ..egui::Modifiers::NONE
                    };
                    let label = self.label(row);
                    self.harness()
                        .get_by_label(&label)
                        .click_modifiers(modifiers);
                    self.harness().run();
                }
                Gesture::Drag { row, onto } => {
                    let (from, onto) = (self.label(row), self.label(onto));
                    drag(self.harness(), &from, &onto);
                }
                Gesture::Hold { row, onto } => {
                    let (from, onto) = (self.label(row), self.label(onto));
                    self.holding = Some(hold(self.harness(), &from, &onto));
                    return;
                }
                Gesture::DragToEnd { row } => {
                    // The pointer goes down the list, over every row still
                    // drawn, as a hand does, before it reaches the end.
                    let from = self.label(row);
                    hold_to(self.harness(), &from, |harness| {
                        harness.get_by_label(&from).rect().center()
                    });
                    for next in 0..stokesforge_ui_testkit::list_gestures::ROWS {
                        let label = self.label(next);
                        let harness = self.harness();
                        let Some(node) = harness.query_by_label(&label) else {
                            continue;
                        };
                        let rect = node.rect();
                        harness.hover_at(egui::pos2(rect.center().x, rect.top() + 1.0));
                        harness.step();
                    }
                    let rect = self.harness().get_by_label(&tr!("object-drag-end")).rect();
                    let to = egui::pos2(rect.center().x, rect.top() + 1.0);
                    for _ in 0..3 {
                        self.harness().hover_at(to);
                        self.harness().step();
                    }
                    self.harness().drop_at(to);
                    self.harness().run();
                }
                Gesture::Release => {
                    let to = self.holding.take().expect("a held pointer");
                    self.harness().drop_at(to);
                    self.harness().run();
                }
                Gesture::HoverOn { onto } => {
                    let onto = self.label(onto);
                    let harness = self.harness();
                    let target = handle(harness, &onto);
                    let to = egui::pos2(target.center().x, target.top() + 1.0);
                    for _ in 0..3 {
                        harness.hover_at(to);
                        harness.step();
                    }
                    self.holding = Some(to);
                    return;
                }
                Gesture::Cancel => {
                    let to = self.holding.take().expect("a held pointer");
                    self.harness().key_press(egui::Key::Escape);
                    self.harness().step();
                    self.harness().drop_at(to);
                    self.harness().run();
                }
                Gesture::MoveUp | Gesture::MoveDown => {
                    let label = if gesture == Gesture::MoveUp {
                        tr!("action-move-series-up")
                    } else {
                        tr!("action-move-series-down")
                    };
                    self.harness().get_by_label(&label).click();
                    self.harness().run();
                }
            }
            self.settle();
        }

        fn selection(&mut self) -> Vec<usize> {
            let bench = self.harness().state();
            let mut rows: Vec<usize> = match bench.group {
                Some(_) => {
                    selected_group_set(&bench.group_click, bench.group, &group_order(&bench.panel))
                        .into_iter()
                        .map(|id| Self::row_of(&group_title(&bench.panel, id)))
                        .collect()
                }
                None => selected_set(&bench.click, bench.selected, None)
                    .into_iter()
                    .map(|rank| Self::row_of(&bench.panel.series[rank].name))
                    .collect(),
            };
            rows.sort_unstable();
            rows
        }

        fn order(&mut self) -> Vec<usize> {
            use egui_kittest::kittest::Queryable;
            if self.holding.is_some() {
                // In the middle of a drag: the rows that are drawn, the floating
                // one at the place of the pointer.
                let mut rows: Vec<(f32, usize)> = (0..stokesforge_ui_testkit::list_gestures::ROWS)
                    .filter_map(|row| {
                        let label = self.label(row);
                        let y = self.harness().query_by_label(&label)?.rect().center().y;
                        Some((y, row))
                    })
                    .collect();
                rows.sort_by(|a, b| a.0.total_cmp(&b.0));
                return rows.into_iter().map(|(_, row)| row).collect();
            }
            let kind = self.kind;
            let bench = self.harness().state();
            match kind {
                stokesforge_ui_testkit::list_gestures::Kind::Curve => bench
                    .panel
                    .series
                    .iter()
                    .map(|series| Self::row_of(&series.name))
                    .collect(),
                stokesforge_ui_testkit::list_gestures::Kind::Group => group_order(&bench.panel)
                    .into_iter()
                    .map(|id| Self::row_of(&group_title(&bench.panel, id)))
                    .collect(),
            }
        }

        fn badge(&mut self) -> Option<String> {
            use egui_kittest::kittest::Queryable;
            (1..stokesforge_ui_testkit::list_gestures::ROWS)
                .map(|count| tr!("object-drag-badge", count = count))
                .find(|text| self.harness().query_by_label(text).is_some())
        }
    }

    /// The whole gesture table on the Series list. Witness: the Shift branch of
    /// the header click removed (a header click taken as a plain one): the
    /// Shift and Ctrl rows of the groups fail here and not on the Object
    /// Manager.
    /// Witness: `series_row`'s `grab_block` replaced by `vec![index]`: "a
    /// selected row dragged takes the selection along" fails for the curves
    /// here and not on the Object Manager.
    /// Witness: the `*panel = base` of the release that gathers nothing removed:
    /// "a block taken past a row and brought back over it" fails here (the draft
    /// stays half moved) and not on the Object Manager.
    /// Witness: the `given_up` restore at the head of `series_list` removed: "Escape
    /// during a block drag" fails here and not on the Object Manager.
    #[test]
    fn the_series_list_answers_the_gesture_table() {
        let mut surface = SeriesListSurface {
            kind: stokesforge_ui_testkit::list_gestures::Kind::Curve,
            harness: None,
            holding: None,
        };
        stokesforge_ui_testkit::list_gestures::run_table(&mut surface);
    }
}
