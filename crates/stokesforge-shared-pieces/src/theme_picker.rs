//! The theme picker (#635): ONE component for the Apply Theme window and the
//! Theme tab of Graph Properties.
//!
//! # Layout
//!
//! Three foldable groups, **In this file**, **User** and **Default**
//! ([`ThemeGroup`]), each a grid of tiles with the theme's name only. A tile
//! shows the **specimen** of the theme (its own structure and style on
//! reference data, [`stokesforge_app_state::theme_specimen`]) drawn through the
//! one [`Drawings`] the application holds, its name under it, and how many
//! graphs follow it under that. Resting the pointer on a tile shows the specimen
//! large.
//!
//! The selection is neutral (a grey frame); **green** (a dot and a frame) marks
//! only the theme the graph concerned follows. A ★ before the name marks the
//! theme new graphs start with. Two copies of the file that bear one name say
//! their origin (Default, User) next to the count under the name (#649).

use stokesforge_app_state::figure_texts::figure_texts;
use stokesforge_app_state::theme_specimen::{reference_tree, specimen};
use stokesforge_app_state::themes::{ThemeGroup, ThemeItem, ThemeKey};
use stokesforge_app_state::tr;
use stokesforge_render_egui::drawings::ScaledDrawings;

use stokesforge_ui_memory::{Key, Slot};
use stokesforge_widgets::cursors;
use stokesforge_widgets::list_row::{
    list_row_text, list_row_text_color, paint_focus_outline, paint_row_look,
};
use stokesforge_widgets::theme;

/// What a cached drawing of the application's set stands for.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum DrawKey {
    /// The specimen of a theme, tile size.
    Tile(ThemeKey),
    /// The same specimen for the large view (its own entry: the tile and the
    /// large view are shown together and would otherwise rescale each other).
    Large(ThemeKey),
    /// A preview of the Apply Theme window: the graph before (`false`) or after.
    Preview(bool),
}

/// The set of cached drawings the application holds once.
pub type Drawings = ScaledDrawings<DrawKey>;

/// Height of a tile: the specimen, the name, the count.
const TILE_HEIGHT: f32 = 100.0;
/// Height of the specimen inside a tile.
const SPECIMEN_HEIGHT: f32 = 44.0;
/// Inner margin of a tile.
const TILE_PAD: f32 = 5.0;
/// Width of the large view, in points.
const LARGE_WIDTH: f32 = 480.0;
/// Height the large view never exceeds.
const LARGE_HEIGHT: f32 = 360.0;

/// What the groups show.
pub struct ThemePicker<'a> {
    /// The themes, in list order.
    pub items: &'a [ThemeItem],
    /// Graphs following each item (same order).
    pub counts: &'a [usize],
    /// Whether each item is the graph's own theme (same order).
    pub own: &'a [bool],
    /// The selected theme.
    pub selected: ThemeKey,
}

/// What the user did in one frame.
#[derive(Default)]
pub struct PickerClicks {
    pub clicked: Option<ThemeKey>,
}

/// Drops the drawings of themes that are no longer listed.
fn retain_listed(drawings: &mut Drawings, items: &[ThemeItem]) {
    drawings.retain(|key| match key {
        DrawKey::Tile(key) | DrawKey::Large(key) => items.iter().any(|item| item.key == *key),
        DrawKey::Preview(_) => true,
    });
}

/// Whether a group of tiles is unfolded (a group never clicked is).
struct GroupOpenKey;
impl Key for GroupOpenKey {
    type Value = bool;
}

fn group_open(ctx: &egui::Context, key: egui::Id) -> bool {
    Slot::<GroupOpenKey>::get(ctx, key).unwrap_or(true)
}

/// The three groups of tiles.
pub fn theme_picker(
    ui: &mut egui::Ui,
    salt: &str,
    drawings: &mut Drawings,
    view: &ThemePicker,
) -> PickerClicks {
    retain_listed(drawings, view.items);
    let mut clicks = PickerClicks::default();
    for group in ThemeGroup::ALL {
        let title = group.name();
        let members: Vec<usize> = view
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.group == group)
            .map(|(index, _)| index)
            .collect();
        // Open or closed, remembered for the session whichever window paints
        // it (the state is shared, the widget id is not).
        let key = egui::Id::new(("theme_group_open", group as u8));
        let open = group_open(ui.ctx(), key);
        let shown = egui::CollapsingHeader::new(theme::section_heading(title.as_str()))
            .id_salt((salt, group as u8))
            .open(Some(open))
            .show(ui, |ui| {
                if members.is_empty() {
                    ui.label(theme::secondary_text(tr!("themes-group-empty")));
                } else {
                    grid(
                        ui,
                        (salt, group as u8),
                        drawings,
                        &members,
                        view,
                        &mut clicks,
                    );
                }
            });
        if shown.header_response.clicked() {
            Slot::<GroupOpenKey>::set(ui.ctx(), key, !open);
        }
        ui.add_space(theme::SPACE_ITEM);
    }
    clicks
}

fn grid(
    ui: &mut egui::Ui,
    salt: (&str, u8),
    drawings: &mut Drawings,
    members: &[usize],
    view: &ThemePicker,
    clicks: &mut PickerClicks,
) {
    let gap = theme::SPACE_ITEM;
    let width = ui.available_width();
    let columns = ((width + gap) / (112.0 + gap)).floor().clamp(2.0, 4.0) as usize;
    let cell_w = ((width - gap * (columns - 1) as f32) / columns as f32).max(40.0);
    let rows = members.len().div_ceil(columns);
    let (area, _) = ui.allocate_exact_size(
        egui::vec2(width, rows as f32 * TILE_HEIGHT + (rows - 1) as f32 * gap),
        egui::Sense::hover(),
    );
    let texts = figure_texts();
    for (slot, index) in members.iter().enumerate() {
        let (col, row) = ((slot % columns) as f32, (slot / columns) as f32);
        let rect = egui::Rect::from_min_size(
            area.min + egui::vec2(col * (cell_w + gap), row * (TILE_HEIGHT + gap)),
            egui::vec2(cell_w, TILE_HEIGHT),
        );
        let response = tile(ui, salt, drawings, &texts, rect, *index, view);
        if response.clicked() {
            clicks.clicked = Some(view.items[*index].key);
        }
    }
}

/// Draws the specimen of `item` under `key`; its natural size.
fn draw_specimen(
    ctx: &egui::Context,
    drawings: &mut Drawings,
    key: DrawKey,
    theme: &stokesforge_plot::GraphTheme,
    texts: &stokesforge_render::FigureTexts,
) -> Option<egui::Vec2> {
    let tree = reference_tree()?;
    drawings.draw(ctx, key, tree, &specimen(theme), texts)
}

/// The theme as its tile draws it: a theme without Curves shows the automatic
/// curve colours, not the ones of the graph it was captured from.
fn shown_theme(item: &ThemeItem) -> stokesforge_plot::GraphTheme {
    let mut shown = item.theme.clone();
    if !item
        .theme
        .parts
        .contains(stokesforge_plot::ThemePart::Curves)
    {
        for panel in shown.style.panels.iter_mut() {
            for (j, series) in panel.series.iter_mut().enumerate() {
                series.line = stokesforge_plot::LineSpec::from_palette(j);
                series.symbol = stokesforge_plot::SymbolSpec::from_palette(j);
                series.symbol.shape = stokesforge_plot::SymbolShape::None;
            }
        }
    }
    shown
}

fn tile(
    ui: &mut egui::Ui,
    salt: (&str, u8),
    drawings: &mut Drawings,
    texts: &stokesforge_render::FigureTexts,
    rect: egui::Rect,
    index: usize,
    view: &ThemePicker,
) -> egui::Response {
    let item = &view.items[index];
    let selected = view.selected == item.key;
    let own = view.own.get(index).copied().unwrap_or(false);
    let shown = shown_theme(item);
    let label = if item.is_default {
        tr!("themes-name-default", name = item.name.as_str())
    } else {
        item.name.clone()
    };
    let id = ui.id().with((salt, "tile", item.key));
    let response = ui.interact(rect, id, egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, item.name.as_str())
    });
    let response = cursors::clickable(response);
    // Selection: a neutral grey (green is only for the graph's own theme).
    if selected {
        let ink = ui.visuals().text_color();
        ui.painter().rect(
            rect,
            4.0,
            ink.gamma_multiply(0.10),
            egui::Stroke::new(1.0, ink.gamma_multiply(0.45)),
            egui::StrokeKind::Inside,
        );
    } else {
        paint_row_look(ui, rect, false, response.hovered());
    }
    let specimen_rect = egui::Rect::from_min_size(
        rect.min + egui::vec2(TILE_PAD, 4.0),
        egui::vec2(rect.width() - 2.0 * TILE_PAD, SPECIMEN_HEIGHT),
    );
    let ctx = ui.ctx().clone();
    let key = DrawKey::Tile(item.key);
    let drawn = draw_specimen(&ctx, drawings, key.clone(), &shown, texts).and_then(|_| {
        drawings.paint(
            &ctx,
            &ui.painter_at(specimen_rect),
            specimen_rect,
            1.0,
            &key,
        )
    });
    if let Some(figure) = drawn {
        ui.painter().rect_stroke(
            figure,
            0.0,
            egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color),
            egui::StrokeKind::Outside,
        );
    }
    paint_name(ui, rect, specimen_rect, &label, selected);
    let count = tr!(
        "themes-tile-graphs",
        count = (view.counts.get(index).copied().unwrap_or(0) as i64)
    );
    // Two copies of the file with one name say where each comes from (#649).
    let sub = match item.origin {
        Some(origin) => tr!(
            "themes-tile-origin",
            origin = stokesforge_app_state::themes::origin_name(origin),
            count = count
        ),
        None => count,
    };
    ui.painter().text(
        egui::pos2(rect.center().x, rect.bottom() - 4.0),
        egui::Align2::CENTER_BOTTOM,
        sub,
        egui::TextStyle::Small.resolve(ui.style()),
        ui.visuals().weak_text_color(),
    );
    if item.is_default {
        let name_rect = egui::Rect::from_min_size(
            egui::pos2(rect.left(), specimen_rect.bottom()),
            egui::vec2(rect.width(), 20.0),
        );
        ui.interact(name_rect, id.with("star"), egui::Sense::hover())
            .on_hover_text(tr!("themes-default-star"));
    }
    if own {
        let green = theme::own_theme_green();
        ui.painter().rect_stroke(
            rect,
            4.0,
            egui::Stroke::new(2.0, green),
            egui::StrokeKind::Inside,
        );
        ui.painter().circle_filled(
            egui::pos2(rect.left() + TILE_PAD + 4.0, rect.top() + TILE_PAD + 4.0),
            4.0,
            green,
        );
    }
    if response.has_focus() {
        paint_focus_outline(ui, rect, selected);
    }
    response.on_hover_ui(|ui| large_view(ui, drawings, texts, item, &shown))
}

/// The name under the specimen: bold when selected, on two lines at most (the
/// large view carries it whole).
fn paint_name(
    ui: &egui::Ui,
    rect: egui::Rect,
    specimen_rect: egui::Rect,
    name: &str,
    selected: bool,
) {
    let text = list_row_text(name, selected);
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = rect.width() - 2.0 * TILE_PAD;
    job.wrap.max_rows = 2;
    job.halign = egui::Align::Center;
    text.append_to(
        &mut job,
        ui.style(),
        egui::FontSelection::Default,
        egui::Align::Center,
    );
    let galley = ui.painter().layout_job(job);
    let at = egui::pos2(rect.center().x, specimen_rect.bottom() + theme::SPACE_ITEM);
    ui.painter()
        .galley(at, galley, list_row_text_color(ui, selected, false));
}

/// The large view of a specimen: about [`LARGE_WIDTH`] points and the whole
/// name under it.
fn large_view(
    ui: &mut egui::Ui,
    drawings: &mut Drawings,
    texts: &stokesforge_render::FigureTexts,
    item: &ThemeItem,
    shown: &stokesforge_plot::GraphTheme,
) {
    let ctx = ui.ctx().clone();
    let key = DrawKey::Large(item.key);
    if let Some(natural) = draw_specimen(&ctx, drawings, key.clone(), shown, texts) {
        let scale = (LARGE_WIDTH / natural.x).min(LARGE_HEIGHT / natural.y);
        let (rect, _) = ui.allocate_exact_size(natural * scale, egui::Sense::hover());
        drawings.paint(&ctx, &ui.painter_at(rect), rect, scale, &key);
    }
    ui.label(theme::bold(item.name.as_str()));
}

/// The colours the 1st, 2nd, 3rd... curve of a layer get from `theme`
/// (`count` of them); empty when the theme sets no Curves.
fn curve_colors(theme: &stokesforge_plot::GraphTheme, count: usize) -> Vec<String> {
    let Some(layer) = theme.style.panels.first() else {
        return Vec::new();
    };
    if !theme.parts.contains(stokesforge_plot::ThemePart::Curves) || layer.series.is_empty() {
        return Vec::new();
    }
    (0..count)
        .map(|j| {
            let series = &layer.series[j % layer.series.len()];
            if series.line.style == stokesforge_plot::LineStyle::None {
                series.symbol.color.clone()
            } else {
                series.line.color.clone()
            }
        })
        .collect()
}

/// A row of `count` small dots, one per curve colour a theme with Curves sets.
pub fn curve_swatches(
    ui: &mut egui::Ui,
    theme: &stokesforge_plot::GraphTheme,
    count: usize,
) -> egui::Response {
    const RADIUS: f32 = 4.5;
    const GAP: f32 = 3.0;
    let colors = curve_colors(theme, count);
    let slots = colors.len().max(1) as f32;
    let size = egui::vec2(slots * (2.0 * RADIUS + GAP), 2.0 * RADIUS + 2.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter_at(rect);
    for (i, hex) in colors.iter().enumerate() {
        let center = egui::pos2(
            rect.left() + RADIUS + i as f32 * (2.0 * RADIUS + GAP),
            rect.center().y,
        );
        painter.circle_filled(center, RADIUS, theme::color_from_hex(hex));
        painter.circle_stroke(
            center,
            RADIUS,
            egui::Stroke::new(0.5, ui.visuals().weak_text_color()),
        );
    }
    response
}

/// The lists the picker reads from the state for the graph `own` (the graph
/// whose theme is marked green), computed once per frame.
pub struct PickerData {
    pub items: Vec<ThemeItem>,
    pub counts: Vec<usize>,
    pub own: Vec<bool>,
}

impl PickerData {
    pub fn read(
        state: &stokesforge_app_state::state::AppState,
        own: Option<stokesforge_core::NodeId>,
    ) -> Self {
        let items = state.theme_items();
        let counts = items
            .iter()
            .map(|item| state.theme_graph_count(item.key))
            .collect();
        let own = items
            .iter()
            .map(|item| own.is_some_and(|graph| state.is_graph_theme(graph, item.key)))
            .collect();
        Self { items, counts, own }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_app_state::themes::ThemeKey;
    use stokesforge_ui_testkit as kit;

    fn pickers(ui: &mut egui::Ui, salt: &str) {
        let view = ThemePicker {
            items: &[],
            counts: &[],
            own: &[],
            selected: ThemeKey::Software(0),
        };
        theme_picker(ui, salt, &mut Drawings::default(), &view);
    }

    fn draw(ctx: &egui::Context, salt: &str) -> Vec<kit::Text> {
        kit::texts(&kit::image(ctx, vec![], |ui| pickers(ui, salt)))
    }

    fn empty_groups(texts: &[kit::Text]) -> usize {
        let none = tr!("themes-group-empty");
        texts.iter().filter(|t| t.text == none).count()
    }

    /// A group never clicked is open (read through what is painted: the
    /// production key literal stays inline). Witness: `unwrap_or(false)` in
    /// `group_open`.
    #[test]
    fn a_group_never_clicked_is_open() {
        let ctx = kit::context();
        let texts = draw(&ctx, "a");
        assert_eq!(empty_groups(&texts), ThemeGroup::ALL.len());
    }

    /// The fold state is shared by every picker, whatever its `salt`. Witness:
    /// the slot keyed with `salt`.
    #[test]
    fn a_folded_group_is_folded_in_a_picker_with_another_salt() {
        let ctx = kit::context();
        draw(&ctx, "a");
        let first = draw(&ctx, "a");
        let heading = first
            .iter()
            .find(|t| t.text == ThemeGroup::ALL[0].name())
            .map(|t| t.center)
            .expect("the heading of the first group is painted");
        kit::click(&ctx, heading, egui::PointerButton::Primary, |ui| {
            pickers(ui, "a");
        });
        // The fold animation runs for a few frames.
        for _ in 0..5 {
            draw(&ctx, "a");
        }
        assert_eq!(empty_groups(&draw(&ctx, "a")), ThemeGroup::ALL.len() - 1);
        assert_eq!(empty_groups(&draw(&ctx, "b")), ThemeGroup::ALL.len() - 1);
    }

    /// #686: a selected tile with the keyboard focus has no outline. Witness:
    /// unselected, the same focused tile has one.
    #[test]
    fn a_selected_tile_never_has_the_focus_outline() {
        let ctx = kit::context();
        let stroke = ctx.global_style().visuals.selection.stroke;
        let items = [ThemeItem {
            key: ThemeKey::Software(0),
            group: ThemeGroup::ALL[0],
            name: "A".into(),
            theme: stokesforge_plot::GraphTheme::capture("A", &Default::default()),
            origin: None,
            is_default: false,
        }];
        for (selected, expected) in [(true, 0), (false, 1)] {
            let view = ThemePicker {
                items: &items,
                counts: &[],
                own: &[],
                selected: ThemeKey::Software(if selected { 0 } else { 1 }),
            };
            let draw = || {
                kit::image(&ctx, vec![], |ui| {
                    let rect =
                        egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(160.0, 160.0));
                    let mut drawings = Drawings::default();
                    let texts = figure_texts();
                    tile(ui, ("t", 0), &mut drawings, &texts, rect, 0, &view).request_focus();
                })
            };
            draw();
            let outlines = draw()
                .iter()
                .filter(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.stroke == stroke))
                .count();
            assert_eq!(outlines, expected, "selected: {selected}");
        }
    }
}
