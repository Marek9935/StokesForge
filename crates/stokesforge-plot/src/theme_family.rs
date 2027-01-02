//! Graph themes by family (#514, #538): a theme is the whole **style** of a
//! graph, and applying it to another graph copies only the checked families.
//!
//! # Why a snapshot of a [`PlotSpec`]
//!
//! A theme is not a list of settings kept next to the spec: it is a
//! [`PlotSpec`] with every data reference removed ([`GraphTheme::capture`]).
//! Reusing the spec type means a new style field of the graph is a theme field
//! for free, and the apply code reads the theme with the same accessors the
//! renderer uses. What a theme **never** holds is stripped at capture and never
//! read at apply: columns of series, series names, free texts, shapes, dragged
//! positions, the group names, the row and segment values of a colour bar, the
//! stale warning.
//!
//! # The families
//!
//! Each style field belongs to exactly one [`ThemeFamily`], or to « never »
//! (data, identity, layout identity). The table lives in the classification
//! guard at the end of this file (`every_field_has_a_family`): it destructures
//! the spec types **without `..`**, so adding a field to [`PlotSpec`],
//! [`PanelSpec`], [`AxisSpec`], [`SeriesSpec`], [`LegendSpec`] or
//! [`ColorBarSpec`] does not compile until the field is classed there, and the
//! apply code below is then completed in the same place.
//!
//! # Shape mismatch
//!
//! The target rarely has the shape of the theme. The rules are fixed, so the
//! result is predictable:
//!
//! - **layers** (panels): the target layer `i` takes the theme layer
//!   `min(i, last)`: in order, the surplus takes the last. A theme with more
//!   layers than the target styles only the existing layers here; creating the
//!   missing ones (« Add missing layers ») needs the grid helpers of
//!   `stokesforge-core` and lives in `stokesforge-app-state`;
//! - **curves**: inside a layer, the curve `j` takes the curve `j % n` of the
//!   mapped theme layer (they cycle);
//! - **group gradients**: by rank of the group in the layer, the surplus takes
//!   the last;
//! - **axes**: a side maps to the same side;
//! - **grid sizes**: the width of column `i` is the theme's width of column
//!   `min(i, last)`, likewise for the heights of the rows;
//! - **free frames**: the ordinary layers, in order, take the frames of the
//!   theme's ordinary layers by the same `min(i, last)`, but a surplus layer is
//!   **offset** (never stacked on the frame of another one): the `j`-th surplus
//!   layer takes the last frame moved right by `j * (width + SURPLUS_GAP)`.
//!
//! Size and placement: this crate cannot measure text, so it never switches a
//! target between the regular grid and free placement. When the placements
//! differ the size family leaves the sizes alone; the application switches the
//! target first (`stokesforge_app_state::theme_apply`).
//!
//! # Parts (#635)
//!
//! What the interface calls a theme is a list of [`ThemePart`]s: Colours,
//! Fonts, Axes, Legend, Curves, Size. A part maps to families
//! ([`ThemePart::families`]) except **Colours**, which is a gate:
//! [`PlotSpec::apply_theme_parts`] copies every non-curve colour with Colours
//! and none without it, whatever the families. `every_field_has_a_family`
//! names, for each field, the part that owns it. Curve colours are never part
//! of Colours: the series carries a [`CurveColorSource`] and applying a theme
//! without Curves releases the colours the previous theme gave and recolours
//! the automatic ones for the new background ([`PlotSpec::recolour_automatic_curves`]).
//!
//! # Light and Dark
//!
//! The built-in Light and Dark themes are **complete** themes (see
//! `builtin_themes`). A colours-only record of an older file (three colours)
//! reads as a theme that sets Colours alone: the style holds those colours, and
//! applying it copies them like any other colour.

use std::collections::BTreeMap;

use crate::{
    AxisSide, AxisSpec, ColorBarSpec, CurveColorSource, FreeFrame, LayerPlacement, LegendSpec,
    LineStyle, PanelSpec, PlotSpec, ScaleDomain, SeriesSpec, SymbolShape, Theme, FALLBACK_FRAME,
    MAX_FRAME_SIZE, MIN_FRAME_SIZE,
};

/// Space, in points, left between a free frame and the one offset after it
/// when a theme has fewer layers than its target: wide enough for the tick
/// labels and the title of a layer, so the offset layers do not touch.
pub const SURPLUS_GAP: f64 = 72.0;

/// One group of style fields that a theme application copies as a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThemeFamily {
    /// Graph and layer backgrounds.
    Background,
    /// Text content: graph and layer titles, axis titles, legend text, colour
    /// bar title.
    Texts,
    /// Font, size, colour, alignment and visibility of the titles.
    TitleFonts,
    /// Scale, ticks, tick colours and tick number size, grid, mirror, decimal
    /// separator.
    Axes,
    /// Axis bounds (automatic or not, From and To, inversion).
    AxisRanges,
    /// Frame sizes, placement and page layout.
    SizeAndPage,
    /// Legend look (not its anchor, not its text).
    Legend,
    /// Line and symbol style of the curves, group gradients.
    Curves,
    /// Colour bar look (not its content, anchor or title).
    ColorBar,
}

impl ThemeFamily {
    /// Every family, in the order the interface lists them.
    pub const ALL: [ThemeFamily; 9] = [
        ThemeFamily::Background,
        ThemeFamily::Texts,
        ThemeFamily::TitleFonts,
        ThemeFamily::Axes,
        ThemeFamily::AxisRanges,
        ThemeFamily::SizeAndPage,
        ThemeFamily::Legend,
        ThemeFamily::Curves,
        ThemeFamily::ColorBar,
    ];

    /// A stable identifier (catalog keys, stored themes, tests). Never changes.
    pub const fn key(self) -> &'static str {
        match self {
            ThemeFamily::Background => "background",
            ThemeFamily::Texts => "texts",
            ThemeFamily::TitleFonts => "title-fonts",
            ThemeFamily::Axes => "axes",
            ThemeFamily::AxisRanges => "axis-ranges",
            ThemeFamily::SizeAndPage => "size-and-page",
            ThemeFamily::Legend => "legend",
            ThemeFamily::Curves => "curves",
            ThemeFamily::ColorBar => "color-bar",
        }
    }

    /// The label of the family in the English window (the `en` catalogue, ids
    /// `theme-part-*` and `theme-what-*`), which scripts accept everywhere,
    /// including without a host library (#551). A test of the application
    /// compares it with the catalogue.
    pub const fn english_name(self) -> &'static str {
        match self {
            ThemeFamily::Background => "Background",
            ThemeFamily::Texts => "Texts",
            ThemeFamily::TitleFonts => "Title fonts",
            ThemeFamily::Axes => "Axes",
            ThemeFamily::AxisRanges => "Axis ranges",
            ThemeFamily::SizeAndPage => "Size",
            ThemeFamily::Legend => "Legend",
            ThemeFamily::Curves => "Curves",
            ThemeFamily::ColorBar => "Color bar",
        }
    }

    /// The family named by `key` ([`ThemeFamily::key`]), if any.
    pub fn from_key(key: &str) -> Option<ThemeFamily> {
        ThemeFamily::ALL
            .into_iter()
            .find(|family| family.key() == key)
    }

    const fn bit(self) -> u16 {
        1 << self as u16
    }
}

/// The six parts of the **Style** box of the Apply Theme window, in the order
/// the window lists them. A script naming `style` means all six (#551).
pub const STYLE_PARTS: [ThemeFamily; 6] = [
    ThemeFamily::Background,
    ThemeFamily::TitleFonts,
    ThemeFamily::Axes,
    ThemeFamily::Legend,
    ThemeFamily::Curves,
    ThemeFamily::ColorBar,
];

/// A set of [`ThemeFamily`]. The default is **all** families.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ThemeFamilies(u16);

impl Default for ThemeFamilies {
    fn default() -> Self {
        Self::all()
    }
}

impl ThemeFamilies {
    /// No family.
    pub const fn none() -> Self {
        Self(0)
    }

    /// Every family.
    pub const fn all() -> Self {
        Self((1 << ThemeFamily::ALL.len()) - 1)
    }

    /// Exactly one family.
    pub const fn only(family: ThemeFamily) -> Self {
        Self(family.bit())
    }

    /// True if `family` is in the set.
    pub const fn contains(self, family: ThemeFamily) -> bool {
        self.0 & family.bit() != 0
    }

    /// True if the set is empty.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The set plus `family`.
    #[must_use]
    pub const fn with(self, family: ThemeFamily) -> Self {
        Self(self.0 | family.bit())
    }

    /// The set minus `family`.
    #[must_use]
    pub const fn without(self, family: ThemeFamily) -> Self {
        Self(self.0 & !family.bit())
    }

    /// The set with `family` checked or unchecked.
    #[must_use]
    pub const fn set(self, family: ThemeFamily, on: bool) -> Self {
        if on {
            self.with(family)
        } else {
            self.without(family)
        }
    }

    /// The families of the set, in [`ThemeFamily::ALL`] order.
    pub fn iter(self) -> impl Iterator<Item = ThemeFamily> {
        ThemeFamily::ALL
            .into_iter()
            .filter(move |family| self.contains(*family))
    }
}

/// The families a default theme gives to a new graph: all but the texts and
/// the axis ranges (a new graph keeps its own titles and its own ranges).
/// Scripts (`pyst.apply_theme`, #546) use the same set when none is named.
pub fn default_theme_families() -> ThemeFamilies {
    ThemeFamilies::all()
        .without(ThemeFamily::Texts)
        .without(ThemeFamily::AxisRanges)
}

/// One thing a theme sets (#635). A theme is a list of chosen parts, not a
/// photo of a graph: applying it replaces what its parts contain and leaves
/// the rest alone.
///
/// **Colours** owns every colour of the graph that is not a curve colour
/// (background, layer backgrounds, texts, titles, scales, legend text, frame
/// and background, the stored ink); **Fonts**, **Axes** and **Legend** carry
/// no colour. This is decided in one place, the colour gate of
/// [`PlotSpec::apply_theme_parts`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThemePart {
    /// Every non-curve colour.
    Colours,
    /// Fonts and sizes of the texts.
    Fonts,
    /// Scales, ticks, grid, colour bar look.
    Axes,
    /// Legend look.
    Legend,
    /// Line and marker styles and colours of the curves.
    Curves,
    /// Frame sizes, placement and page.
    Size,
}

impl ThemePart {
    /// Every part, in the order the interface lists them.
    pub const ALL: [ThemePart; 6] = [
        ThemePart::Colours,
        ThemePart::Fonts,
        ThemePart::Axes,
        ThemePart::Legend,
        ThemePart::Curves,
        ThemePart::Size,
    ];

    /// A stable identifier (catalogue keys, tests). Never changes.
    pub const fn key(self) -> &'static str {
        match self {
            ThemePart::Colours => "colours",
            ThemePart::Fonts => "fonts",
            ThemePart::Axes => "axes",
            ThemePart::Legend => "legend",
            ThemePart::Curves => "curves",
            ThemePart::Size => "size",
        }
    }

    /// The part named by `key` ([`ThemePart::key`]), if any.
    pub fn from_key(key: &str) -> Option<ThemePart> {
        ThemePart::ALL.into_iter().find(|part| part.key() == key)
    }

    /// The label of the part in the English window (the `en` catalogue), which
    /// scripts accept everywhere. A test of the application compares it with
    /// the catalogue.
    pub const fn english_name(self) -> &'static str {
        match self {
            ThemePart::Colours => "Colours",
            ThemePart::Fonts => "Fonts",
            ThemePart::Axes => "Axes",
            ThemePart::Legend => "Legend",
            ThemePart::Curves => "Curves",
            ThemePart::Size => "Size",
        }
    }

    /// The bit of the part in the file. **Frozen**: the stored number of a
    /// theme (`ThemeRecord::parts`) is the sum of these bits.
    pub const fn bit(self) -> u8 {
        match self {
            ThemePart::Colours => 1,
            ThemePart::Fonts => 2,
            ThemePart::Axes => 4,
            ThemePart::Legend => 8,
            ThemePart::Curves => 16,
            ThemePart::Size => 32,
        }
    }

    /// The families this part copies. Colours copies none: it is the colour
    /// gate. Texts and axis ranges belong to no part (a theme never sets them).
    pub const fn families(self) -> &'static [ThemeFamily] {
        match self {
            ThemePart::Colours => &[],
            ThemePart::Fonts => &[ThemeFamily::TitleFonts],
            ThemePart::Axes => &[ThemeFamily::Axes, ThemeFamily::ColorBar],
            ThemePart::Legend => &[ThemeFamily::Legend],
            ThemePart::Curves => &[ThemeFamily::Curves],
            ThemePart::Size => &[ThemeFamily::SizeAndPage],
        }
    }
}

/// A set of [`ThemePart`]. The default is **empty**.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ThemeParts(u8);

impl ThemeParts {
    /// No part.
    pub const NONE: ThemeParts = ThemeParts(0);

    /// What a theme without stored parts reads as when it was a full
    /// photograph (an older file): everything but the curves.
    pub const LEGACY_FULL: ThemeParts = ThemeParts(
        ThemePart::Colours.bit()
            | ThemePart::Fonts.bit()
            | ThemePart::Axes.bit()
            | ThemePart::Legend.bit()
            | ThemePart::Size.bit(),
    );

    /// What the software themes (Light, Dark, Slides) set.
    pub const SOFTWARE: ThemeParts = ThemeParts(
        ThemePart::Colours.bit()
            | ThemePart::Fonts.bit()
            | ThemePart::Axes.bit()
            | ThemePart::Legend.bit(),
    );

    /// Every part.
    pub const ALL: ThemeParts = ThemeParts(
        ThemePart::Colours.bit()
            | ThemePart::Fonts.bit()
            | ThemePart::Axes.bit()
            | ThemePart::Legend.bit()
            | ThemePart::Curves.bit()
            | ThemePart::Size.bit(),
    );

    /// The set of `parts`.
    pub fn of(parts: &[ThemePart]) -> Self {
        parts.iter().fold(Self::NONE, |set, part| set.with(*part))
    }

    /// Exactly one part.
    pub const fn only(part: ThemePart) -> Self {
        Self(part.bit())
    }

    /// The stored number (sum of [`ThemePart::bit`]).
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// The set a stored number reads as: the bits of unknown parts (a newer
    /// version) are dropped (invariant 10).
    pub const fn from_bits(bits: u8) -> Self {
        Self(bits & Self::ALL.0)
    }

    /// True if `part` is in the set.
    pub const fn contains(self, part: ThemePart) -> bool {
        self.0 & part.bit() != 0
    }

    /// True if the set is empty.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The set plus `part`.
    #[must_use]
    pub const fn with(self, part: ThemePart) -> Self {
        Self(self.0 | part.bit())
    }

    /// The set minus `part`.
    #[must_use]
    pub const fn without(self, part: ThemePart) -> Self {
        Self(self.0 & !part.bit())
    }

    /// The set with `part` on or off.
    #[must_use]
    pub const fn set(self, part: ThemePart, on: bool) -> Self {
        if on {
            self.with(part)
        } else {
            self.without(part)
        }
    }

    /// The parts of both sets.
    #[must_use]
    pub const fn union(self, other: ThemeParts) -> Self {
        Self(self.0 | other.0)
    }

    /// The parts of both sets at once.
    #[must_use]
    pub const fn intersection(self, other: ThemeParts) -> Self {
        Self(self.0 & other.0)
    }

    /// The parts of `self` that are not in `other`.
    #[must_use]
    pub const fn minus(self, other: ThemeParts) -> Self {
        Self(self.0 & !other.0)
    }

    /// The parts, in [`ThemePart::ALL`] order.
    pub fn iter(self) -> impl Iterator<Item = ThemePart> {
        ThemePart::ALL
            .into_iter()
            .filter(move |part| self.contains(*part))
    }

    /// The families these parts copy.
    pub fn families(self) -> ThemeFamilies {
        self.iter().fold(ThemeFamilies::none(), |set, part| {
            part.families()
                .iter()
                .fold(set, |set, family| set.with(*family))
        })
    }
}

/// Most themes one store (a project, the user's machine) keeps. A file that
/// carries more is cut at this count when read (invariant 10).
pub const MAX_THEMES: usize = 200;

/// Longest theme name, in characters. A longer name read from a file is cut.
pub const MAX_THEME_NAME_CHARS: usize = 80;

/// True when two theme names are the same name: spaces around them and letter
/// case are ignored. The rule of "a duplicate name inside one store is
/// refused" (#540); the same name in two stores is allowed.
pub fn same_theme_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// A list of themes as a store keeps it: nameless ones dropped, names trimmed
/// and cut at [`MAX_THEME_NAME_CHARS`], a later duplicate (origin, name) pair
/// dropped (case ignored), the list cut at [`MAX_THEMES`] (the first kept).
pub fn bounded_themes(themes: Vec<GraphTheme>) -> Vec<GraphTheme> {
    let mut out: Vec<GraphTheme> = Vec::new();
    for mut theme in themes {
        theme.name = theme
            .name
            .trim()
            .chars()
            .take(MAX_THEME_NAME_CHARS)
            .collect();
        if theme.name.is_empty()
            || out
                .iter()
                .any(|t| t.origin == theme.origin && same_theme_name(&t.name, &theme.name))
        {
            continue;
        }
        out.push(theme);
        if out.len() == MAX_THEMES {
            break;
        }
    }
    out
}

/// Where a theme comes from (#649). A project keeps copies of the themes its
/// graphs follow; two copies may share a name when their origins differ, so
/// applying the Default "Light" never changes the graphs that follow the
/// user's own "Light". Not serialised by this crate (the codec maps it to
/// frozen numbers, invariant 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ThemeOrigin {
    /// A theme of the file with no known origin: a theme made in the file, or
    /// read from an older file. The value of a theme outside a project too.
    #[default]
    File,
    /// A copy of a Default (software) theme.
    Default,
    /// A copy of one of the user's own themes.
    User,
}

/// A named theme: the style of a whole graph, kept as a [`PlotSpec`] with no
/// data in it.
#[derive(Debug, Clone, PartialEq)]
pub struct GraphTheme {
    /// Name shown in the interface.
    pub name: String,
    /// The style. Built by [`GraphTheme::capture`] (data stripped) or by
    /// [`GraphTheme::from_colors`].
    pub style: PlotSpec,
    /// What the theme sets (#635): applying it replaces what these parts
    /// contain. A theme read from an older file without parts reads as
    /// [`ThemeParts::LEGACY_FULL`] (a colours-only record: just Colours).
    pub parts: ThemeParts,
    /// The identity of the theme inside a project (#635): what the graphs'
    /// [`PlotSpec::theme`] link names. Allocated by the project when the theme
    /// is stored (invariant 7); `None` for a theme outside a project (the
    /// user's, the software's, one being built).
    pub id: Option<stokesforge_id::NodeId>,
    /// Where the copy comes from (#649). Only a theme kept in a project
    /// carries anything but [`ThemeOrigin::File`]; two copies of a project may
    /// share a name when their origins differ.
    pub origin: ThemeOrigin,
}

/// The placeholder column of a captured series: a spec cannot hold a series
/// without a Y column, and the theme must not name a real one.
const NO_COLUMN: stokesforge_id::NodeId = stokesforge_id::NodeId::from_raw(0);

impl GraphTheme {
    /// The theme of the graph `spec`: its style, with **every data reference
    /// removed**, so that two graphs differing only by data give equal themes.
    ///
    /// Removed: the columns and names of the series, their visibility and
    /// per-series settings that are not style (bar width, bins, row), the free
    /// texts and shapes, every dragged position, the legend and colour bar row
    /// columns, the colour bar segments, the group names, the stale warning.
    /// Kept: the layout of the layers (row, column, overlay) and the curves
    /// (type, group, line, symbol), which are the shape of the theme.
    ///
    /// The theme sets [`ThemeParts::LEGACY_FULL`]; use
    /// [`GraphTheme::capture_with_parts`] for another choice. The graph's link
    /// to a theme is cleared: a theme follows no theme.
    pub fn capture(name: impl Into<String>, spec: &PlotSpec) -> Self {
        Self::capture_with_parts(name, spec, ThemeParts::LEGACY_FULL)
    }

    /// [`GraphTheme::capture`] setting exactly `parts`.
    pub fn capture_with_parts(name: impl Into<String>, spec: &PlotSpec, parts: ThemeParts) -> Self {
        let mut style = spec.clone();
        style.stale_warning = false;
        style.title_anchor = None;
        style.theme = None;
        for panel in style.panels.iter_mut() {
            strip_panel(panel);
        }
        Self {
            name: name.into(),
            style,
            parts,
            id: None,
            origin: ThemeOrigin::File,
        }
    }

    /// A theme that sets Colours alone: `colors` written on an empty graph, so
    /// applying it gives the graph that background, text colour and axes colour
    /// and puts every colour of its own back to automatic.
    pub fn from_colors(name: impl Into<String>, colors: &Theme) -> Self {
        let mut style = PlotSpec::empty("");
        style.apply_theme(colors);
        Self {
            name: name.into(),
            style,
            parts: ThemeParts::only(ThemePart::Colours),
            id: None,
            origin: ThemeOrigin::File,
        }
    }

    /// The same theme with `parts` as what it sets.
    #[must_use]
    pub fn with_parts(mut self, parts: ThemeParts) -> Self {
        self.parts = parts;
        self
    }
}

fn strip_panel(panel: &mut PanelSpec) {
    panel.title_anchor = None;
    panel.annotations.clear();
    panel.shapes.clear();
    panel.group_names.clear();
    panel.legend.offset = None;
    panel.legend.legacy_anchor = None;
    panel.legend.text.row_column = None;
    panel.legend.whole_figure = false;
    for side in SIDES {
        let axis = panel.axis_mut(side);
        axis.title_anchor = None;
        // Data values, like the range: a theme never carries them (#665).
        axis.reference_lines.clear();
        // The display unit of the data (#676, form 676-1 card F6): never in a theme.
        axis.tick_label_factor = 1.0;
    }
    if let Some(bar) = &mut panel.color_bar {
        bar.segments.clear();
        bar.row_column = None;
        bar.anchor = None;
    }
    for series in &mut panel.series {
        let mut kept = SeriesSpec::new(NO_COLUMN);
        kept.plot_type = series.plot_type.clone();
        kept.group = series.group;
        kept.line = series.line.clone();
        kept.symbol = series.symbol.clone();
        *series = kept;
    }
}

const SIDES: [AxisSide; 4] = [
    AxisSide::Bottom,
    AxisSide::Left,
    AxisSide::Right,
    AxisSide::Top,
];

/// Index of the theme item that the target item `index` takes: the surplus
/// takes the last. `None` if the theme has no item.
fn mapped(index: usize, len: usize) -> Option<usize> {
    len.checked_sub(1).map(|last| index.min(last))
}

/// `values` resized to `count` entries by the shape-mismatch rule.
fn resized(values: &[f64], count: usize) -> Vec<f64> {
    (0..count)
        .filter_map(|i| mapped(i, values.len()).map(|j| values[j]))
        .collect()
}

/// The stored frame sizes `stored` of a theme resized to `count` entries by the
/// shape-mismatch rule, each brought into bounds (a hostile entry reads the
/// fallback size). Empty stays empty: the theme has no stored frame (legacy).
fn resized_sizes(stored: &[f64], count: usize, fallback: f64) -> Vec<f64> {
    let usable: Vec<f64> = stored
        .iter()
        .map(|v| {
            if v.is_finite() && *v > 0.0 {
                v.clamp(MIN_FRAME_SIZE, MAX_FRAME_SIZE)
            } else {
                fallback
            }
        })
        .collect();
    resized(&usable, count)
}

/// What happens to the **colours** of the style when a theme is copied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ColourRule {
    /// Each colour travels with the family it belongs to (the families
    /// application of #538).
    WithFamily,
    /// Every non-curve colour is copied, whatever the families (the Colours
    /// part).
    Copy,
    /// No non-curve colour is copied, whatever the families (a theme without
    /// the Colours part).
    Keep,
}

impl ColourRule {
    /// True when a colour of `family` is copied.
    fn copies(self, families: ThemeFamilies, family: ThemeFamily) -> bool {
        match self {
            ColourRule::WithFamily => families.contains(family),
            ColourRule::Copy => true,
            ColourRule::Keep => false,
        }
    }
}

fn apply_axis(target: &mut AxisSpec, theme: &AxisSpec, families: ThemeFamilies, rule: ColourRule) {
    if families.contains(ThemeFamily::Texts) {
        target.label = theme.label.clone();
    }
    if families.contains(ThemeFamily::TitleFonts) {
        target.title_font = theme.title_font.clone();
        target.title_visible = theme.title_visible;
    }
    if rule.copies(families, ThemeFamily::TitleFonts) {
        target.title_color = theme.title_color.clone();
    }
    if rule.copies(families, ThemeFamily::Axes) {
        target.tick_color = theme.tick_color.clone();
        target.tick_mark_color = theme.tick_mark_color.clone();
        target.tick_label_color = theme.tick_label_color.clone();
    }
    if families.contains(ThemeFamily::Axes) {
        target.scale = theme.scale;
        target.scale_offset = theme.scale_offset;
        target.visible = theme.visible;
        target.mirror = theme.mirror;
        target.tick_labels = theme.tick_labels;
        target.ticks = theme.ticks;
        target.tick_direction = theme.tick_direction;
        target.minor_ticks = theme.minor_ticks;
        target.minor_tick_count = theme.minor_tick_count;
        target.label_every = theme.label_every;
        target.tick_label_digits = theme.tick_label_digits;
        target.tick_label_notation = theme.tick_label_notation;
        target.tick_length = theme.tick_length;
        target.minor_tick_length = theme.minor_tick_length;
        target.tick_width = theme.tick_width;
        target.set_tick_font(&theme.tick_font());
        target.grid = theme.grid;
        // The unit derived from the bottom axis (#657, form 657-1 card R6) is
        // part of the axes: carried with them when the theme has one, kept on
        // the graph otherwise (a theme without a unit, such as a closed one,
        // leaves it; a closed frame keeps the numbers of a derived top, form
        // 657-2 card R5b: `PanelSpec::give_top_axis_its_numbers`).
        if theme.derived.is_some() {
            target.derived = theme.derived;
        }
    }
    if families.contains(ThemeFamily::AxisRanges) {
        target.auto_range = theme.auto_range;
        target.range_min = theme.range_min;
        target.range_max = theme.range_max;
        target.inverted = theme.inverted;
    }
    if families.contains(ThemeFamily::Axes) || families.contains(ThemeFamily::AxisRanges) {
        automatic_if_impossible_on_log(target);
    }
}

/// A scale cannot show a bound outside its domain (a log axis: not strictly
/// positive): a scale copied onto a manual range (or a range copied onto such
/// an axis) that makes it impossible sends the axis back to **automatic**, so
/// the application freezes a drawable range on the next write instead of
/// drawing nothing.
fn automatic_if_impossible_on_log(axis: &mut AxisSpec) {
    if axis.scale.domain() == ScaleDomain::All || axis.auto_range {
        return;
    }
    let transform = axis.transform();
    let impossible = |bound: Option<f64>| bound.is_some_and(|v| !transform.accepts(v));
    let across = match (axis.range_min, axis.range_max) {
        (Some(min), Some(max)) => !transform.accepts_range((min, max)),
        _ => false,
    };
    if across || impossible(axis.range_min) || impossible(axis.range_max) {
        axis.auto_range = true;
        axis.range_min = None;
        axis.range_max = None;
    }
}

fn apply_gradients(target: &mut BTreeMap<u32, Vec<String>>, theme: &BTreeMap<u32, Vec<String>>) {
    let theme: Vec<&Vec<String>> = theme.values().collect();
    for (rank, gradient) in target.values_mut().enumerate() {
        if let Some(source) = mapped(rank, theme.len()) {
            gradient.clone_from(theme[source]);
        }
    }
}

fn apply_legend(to: &mut LegendSpec, from: &LegendSpec, colours: bool) {
    to.visible = from.visible;
    to.position = from.position;
    to.font = from.font.clone();
    to.frame = from.frame;
    to.frame_width = from.frame_width;
    if colours {
        to.color = from.color.clone();
        to.frame_color = from.frame_color.clone();
        to.background = from.background.clone();
    }
    to.columns = from.columns;
    to.row_gap = from.row_gap;
    to.column_gap = from.column_gap;
    to.swatch_length = from.swatch_length;
}

fn apply_color_bar(to: &mut ColorBarSpec, from: &ColorBarSpec) {
    to.orientation = from.orientation.clone();
    to.position = from.position.clone();
    to.ticks = from.ticks.clone();
    to.scale = from.scale.clone();
    to.length = from.length;
    to.thickness = from.thickness;
    to.font = from.font.clone();
    to.visible = from.visible;
}

fn apply_panel(
    target: &mut PanelSpec,
    theme: &PanelSpec,
    theme_legend: &LegendSpec,
    families: ThemeFamilies,
    rule: ColourRule,
    first_rank: usize,
) {
    if rule.copies(families, ThemeFamily::Background) {
        target.layer_background = theme.layer_background.clone();
    }
    if families.contains(ThemeFamily::Texts) {
        target.title = theme.title.clone();
        target.legend.text.from = theme_legend.text.from.clone();
        target.legend.text.template = theme_legend.text.template.clone();
        if let (Some(bar), Some(source)) = (&mut target.color_bar, &theme.color_bar) {
            bar.title = source.title.clone();
        }
    }
    if families.contains(ThemeFamily::TitleFonts) {
        target.title_font = theme.title_font.clone();
        target.title_visible = theme.title_visible;
    }
    if rule.copies(families, ThemeFamily::TitleFonts) {
        target.title_color = theme.title_color.clone();
    }
    for side in SIDES {
        apply_axis(target.axis_mut(side), theme.axis(side), families, rule);
    }
    if families.contains(ThemeFamily::Axes) {
        // A closed theme's mirror must not strip the numbers of a top axis
        // in a derived unit (#657).
        target.give_top_axis_its_numbers();
    }
    // The legend text colour is a colour of the Legend family; under the
    // Colours part it travels with the colours even when the legend look is
    // not copied.
    if families.contains(ThemeFamily::Legend) {
        apply_legend(
            &mut target.legend,
            theme_legend,
            rule.copies(families, ThemeFamily::Legend),
        );
    } else if rule == ColourRule::Copy {
        target.legend.color = theme_legend.color.clone();
        target.legend.frame_color = theme_legend.frame_color.clone();
        target.legend.background = theme_legend.background.clone();
    }
    // An axis layer has no legend (#775); the font stored there is still what
    // a colour bar of that layer follows.
    if target.overlay.is_some() {
        target.legend.visible = false;
    }
    if families.contains(ThemeFamily::Curves) {
        if !theme.series.is_empty() {
            for (j, series) in (first_rank..).zip(target.series.iter_mut()) {
                let source = &theme.series[j % theme.series.len()];
                // The plot type is never changed, so a theme that hides what
                // this type draws (points only on a line, no marker on a
                // scatter) leaves the target's own, or the curve would vanish.
                let hides_line = series.plot_type.draws_line()
                    && !series.plot_type.draws_symbols()
                    && source.line.style == LineStyle::None;
                let hides_symbol = series.plot_type.draws_symbols()
                    && !series.plot_type.draws_line()
                    && source.symbol.shape == SymbolShape::None;
                if !hides_line {
                    series.line = source.line.clone();
                }
                if !hides_symbol {
                    series.symbol = source.symbol.clone();
                }
                // The colours now come from the theme (#635): a later theme
                // without Curves releases them.
                series.color_source = CurveColorSource::FromTheme;
            }
        }
        apply_gradients(&mut target.group_gradients, &theme.group_gradients);
    }
    if families.contains(ThemeFamily::ColorBar) {
        if let (Some(to), Some(from)) = (&mut target.color_bar, &theme.color_bar) {
            apply_color_bar(to, from);
        }
    }
}

impl PlotSpec {
    /// Copies the style of `theme` onto this graph, family by family; see the
    /// module documentation for what a family holds, how a different shape
    /// maps, and why the placement (grid or free) is never switched here.
    ///
    /// Never panics whatever the theme holds (invariant 10): a hostile size is
    /// brought into bounds when read, a theme without layers or curves copies
    /// nothing.
    pub fn apply_theme_families(&mut self, theme: &GraphTheme, families: ThemeFamilies) {
        self.apply_selected(&theme.style, families, ColourRule::WithFamily);
    }

    /// Applies the `parts` of `theme` to this graph (#635): the families the
    /// parts hold, through the same copy as [`PlotSpec::apply_theme_families`],
    /// with **one colour gate**: every non-curve colour (backgrounds, texts,
    /// titles, scales, legend text, frame and background, the stored ink) is
    /// copied with the Colours part and with it alone, so Fonts, Axes and
    /// Legend never move a colour. Texts and axis ranges are never copied.
    /// The caller passes `theme.parts` to apply the theme as a whole.
    ///
    /// Curve colours follow [`CurveColorSource`]:
    ///
    /// - a theme **with** Curves copies the line and marker styles and marks
    ///   the curves it styled [`CurveColorSource::FromTheme`];
    /// - a theme **without** Curves leaves the curves alone, but
    ///   [`CurveColorSource::Automatic`] and [`CurveColorSource::FromTheme`]
    ///   curves take the automatic palette of the graph's (new) background and
    ///   become Automatic; [`CurveColorSource::Picked`] ones stay
    ///   ([`PlotSpec::recolour_automatic_curves`]).
    ///
    /// Never panics whatever the theme holds (invariant 10).
    pub fn apply_theme_parts(&mut self, theme: &GraphTheme, parts: ThemeParts) {
        self.copy_parts(theme, parts);
        if !parts.contains(ThemePart::Curves) {
            self.recolour_automatic_curves();
        }
    }

    /// The copy of [`PlotSpec::apply_theme_parts`] without the release of the
    /// curve colours: what merging the parts of a graph into the style of a
    /// theme needs (a theme's own curves are never recoloured).
    pub fn copy_theme_parts(&mut self, theme: &GraphTheme, parts: ThemeParts) {
        self.copy_parts(theme, parts);
    }

    /// Writes the automatic ink as explicit colours (#635): the empty text,
    /// title, axes, legend and axis colours become black on a light
    /// background and white on a dark one. What a **saved** theme holds, so it
    /// does not change with the background of the graph it is applied to;
    /// automatic ink stays for hand editing.
    pub fn force_automatic_ink(&mut self) {
        let ink = if crate::is_dark_background(&self.background) {
            "#ffffff"
        } else {
            "#000000"
        };
        let fill = |color: &mut String| {
            if color.is_empty() {
                *color = ink.to_string();
            }
        };
        fill(&mut self.title_color);
        fill(&mut self.text_color);
        fill(&mut self.axes_color);
        for panel in self.panels.iter_mut() {
            fill(&mut panel.title_color);
            fill(&mut panel.legend.color);
            fill(&mut panel.legend.frame_color);
            for side in SIDES {
                let axis = panel.axis_mut(side);
                fill(&mut axis.title_color);
                fill(&mut axis.tick_color);
                fill(&mut axis.tick_mark_color);
            }
        }
    }

    /// The copy of [`PlotSpec::apply_theme_parts`], without the release of the
    /// curve colours.
    fn copy_parts(&mut self, theme: &GraphTheme, parts: ThemeParts) {
        let rule = if parts.contains(ThemePart::Colours) {
            ColourRule::Copy
        } else {
            ColourRule::Keep
        };
        self.apply_selected(&theme.style, parts.families(), rule);
    }

    /// Gives the curves whose colour is the software's (Automatic) or the
    /// previous theme's (FromTheme) the automatic colour of their rank in the
    /// palette of the graph's background ([`crate::automatic_palette`]:
    /// [`crate::DEFAULT_PALETTE`] on light, [`crate::DARK_PALETTE`] on dark)
    /// and marks them Automatic. A FromTheme curve gets its whole automatic
    /// look back (solid line, default width, default marker); an Automatic one
    /// keeps its style and a marker colour follows when it was the line
    /// colour. [`CurveColorSource::Picked`] curves are not touched.
    pub fn recolour_automatic_curves(&mut self) {
        let palette = crate::automatic_palette(&self.background);
        let first = self.first_curve_ranks();
        for (panel, first) in self.panels.iter_mut().zip(first) {
            for (rank, series) in (first..).zip(panel.series.iter_mut()) {
                if series.color_source == CurveColorSource::Picked {
                    continue;
                }
                let new = palette[rank % palette.len()];
                // What a previous theme gave the curve is not the user's: its
                // whole look goes back to the software's (solid line, default
                // width and marker), not only its colour.
                if series.color_source == CurveColorSource::FromTheme {
                    series.line = crate::LineSpec::default();
                    series.symbol = crate::SymbolSpec::default();
                    series.line.color = new.to_string();
                    series.symbol.color = new.to_string();
                    series.color_source = CurveColorSource::Automatic;
                    continue;
                }
                if series.symbol.color.eq_ignore_ascii_case(&series.line.color) {
                    series.symbol.color = new.to_string();
                }
                series.line.color = new.to_string();
                series.color_source = CurveColorSource::Automatic;
            }
        }
    }

    /// The copy behind both applications: the `families` of `style`, the
    /// non-curve colours decided by `rule`.
    fn apply_selected(&mut self, style: &PlotSpec, families: ThemeFamilies, rule: ColourRule) {
        if rule.copies(families, ThemeFamily::Background) {
            self.background = style.background.clone();
        }
        if let Some(theme_base) = style.base.as_ref() {
            self.replace_base(theme_base, families, rule);
        }
        if families.contains(ThemeFamily::Texts) {
            self.title = style.title.clone();
        }
        if families.contains(ThemeFamily::TitleFonts) {
            self.title_font = style.title_font.clone();
            self.title_visible = style.title_visible;
            self.text_font = style.text_font.clone();
            self.text_scale = style.text_scale;
        }
        if rule.copies(families, ThemeFamily::TitleFonts) {
            self.title_color = style.title_color.clone();
            self.text_color = style.text_color.clone();
        }
        if rule.copies(families, ThemeFamily::Axes) {
            self.axes_color = style.axes_color.clone();
        }
        if families.contains(ThemeFamily::Axes) {
            self.decimal_comma = style.decimal_comma;
        }
        if families.contains(ThemeFamily::SizeAndPage) {
            self.apply_size_and_page(style);
        }
        let count = style.panels.len();
        let first = self.first_curve_ranks();
        for (i, (panel, first)) in self.panels.iter_mut().zip(first).enumerate() {
            if let Some(source) = mapped(i, count) {
                // A plot's legend (#775) takes the look of the legend of the
                // theme layer's plot, never that of one of its axis layers.
                let legend = if panel.overlay.is_some() {
                    &style.panels[source].legend
                } else {
                    &style.panels[style.plot_base(source)].legend
                };
                apply_panel(panel, &style.panels[source], legend, families, rule, first);
            }
        }
    }

    /// For each layer, the colour rank of its first curve: curves are counted
    /// over the whole cell, the ordinary layer then its overlays (the order of
    /// declaration), so two layers never share a theme colour (#769).
    fn first_curve_ranks(&self) -> Vec<usize> {
        let mut counts = std::collections::BTreeMap::new();
        self.panels
            .iter()
            .map(|panel| {
                let count = counts.entry((panel.row, panel.column)).or_insert(0);
                let first = *count;
                *count += panel.series.len();
                first
            })
            .collect()
    }

    /// Applying a theme replaces the graph's base group by group (#634), each
    /// behind the family it belongs to: text sizes and family with the title
    /// fonts, ticks with the axes, legend metrics with the legend, the strip
    /// thickness with the colour bar, the stored ink with the background.
    /// Values set by hand live in the spec, not here, so they are kept. The
    /// stored ink is rewritten for the new background by the command that
    /// carries the application.
    fn replace_base(&mut self, from: &crate::GraphBase, families: ThemeFamilies, rule: ColourRule) {
        let base = self.base.get_or_insert_with(crate::GraphBase::current);
        if families.contains(ThemeFamily::TitleFonts) {
            base.title_size = from.title_size;
            base.panel_title_size = from.panel_title_size;
            base.axis_title_size = from.axis_title_size;
            base.label_size = from.label_size;
            base.family = from.family.clone();
        }
        if families.contains(ThemeFamily::Axes) {
            base.tick_length_share = from.tick_length_share;
            base.tick_length = from.tick_length;
            base.minor_tick_share = from.minor_tick_share;
            base.tick_width = from.tick_width;
        }
        if families.contains(ThemeFamily::Legend) {
            base.legend_frame_width = from.legend_frame_width;
            base.legend_row_gap = from.legend_row_gap;
            base.legend_column_gap = from.legend_column_gap;
            base.legend_swatch_length = from.legend_swatch_length;
            base.legend_margin = from.legend_margin;
        }
        if families.contains(ThemeFamily::ColorBar) {
            base.color_bar_thickness = from.color_bar_thickness;
        }
        // A theme with no ink of its own (Light and Dark) leaves the stored one:
        // the command that carries the application rewrites it if the
        // background changed.
        if rule.copies(families, ThemeFamily::Background) && !from.ink.is_empty() {
            base.ink = from.ink.clone();
            base.ink_background = from.ink_background.clone();
        }
    }

    /// The Size and page family. Only what the **current placement** of this
    /// graph uses is copied, and only from a theme in the same placement (the
    /// application switches the target first); `fixed_figure` and the page of
    /// a Free graph follow their own placement.
    fn apply_size_and_page(&mut self, theme: &PlotSpec) {
        if theme.layer_placement != self.layer_placement {
            return;
        }
        match self.layer_placement {
            LayerPlacement::Grid => {
                self.frame_widths =
                    resized_sizes(&theme.frame_widths, self.columns(), FALLBACK_FRAME.0);
                self.frame_heights =
                    resized_sizes(&theme.frame_heights, self.rows(), FALLBACK_FRAME.1);
                self.fixed_figure = theme.fixed_figure;
                self.figure_left = theme.sanitized_figure_left();
                self.figure_top = theme.sanitized_figure_top();
                self.grid_slack = theme.sanitized_grid_slack();
            }
            LayerPlacement::Free => {
                self.free_page = theme.sanitized_free_page();
                self.apply_free_frames(theme);
            }
        }
    }

    /// Free frames: the ordinary layers, in order, take those of the theme's
    /// ordinary layers; a surplus layer is offset to the right of the last
    /// frame (module documentation), so no two layers share a frame.
    fn apply_free_frames(&mut self, theme: &PlotSpec) {
        let frames: Vec<FreeFrame> = theme
            .panels
            .iter()
            .filter(|panel| panel.overlay.is_none())
            .map(PanelSpec::sanitized_free_frame)
            .collect();
        let ordinary = self.panels.iter_mut().filter(|p| p.overlay.is_none());
        for (ordinal, panel) in ordinary.enumerate() {
            let Some(source) = mapped(ordinal, frames.len()) else {
                return;
            };
            let surplus = ordinal - source;
            let mut frame = frames[source];
            if surplus > 0 {
                frame.left += surplus as f64 * (frame.width + SURPLUS_GAP);
                frame = frame.sanitized();
            }
            panel.free_frame = Some(frame);
        }
    }
}

/// The parts of `theme` that applying it would change on `spec` (#635): what
/// the graph holds by hand against what the theme sets. Only parts the theme
/// sets can differ. Pure: the curve-colour sources are bookkeeping, not a
/// value, so a part is not counted as edited because of them.
pub fn differing_parts(spec: &PlotSpec, theme: &GraphTheme) -> ThemeParts {
    // The automatic ink and the same ink written as a colour are one value (a
    // saved theme holds forced colours, a graph may hold the automatic ones):
    // both sides are compared with the ink written out.
    let mut base = spec.clone();
    base.force_automatic_ink();
    theme.parts.iter().fold(ThemeParts::NONE, |found, part| {
        let mut probe = base.clone();
        probe.copy_parts(theme, ThemeParts::only(part));
        probe.force_automatic_ink();
        for (probe_panel, panel) in probe.panels.iter_mut().zip(base.panels.iter()) {
            for (probe_series, series) in probe_panel.series.iter_mut().zip(panel.series.iter()) {
                probe_series.color_source = series.color_source;
            }
        }
        if probe == base {
            found
        } else {
            found.with(part)
        }
    })
}

/// Compile-time guard of the family table (#538): every field of the spec
/// types is named here, with the family that copies it or `never`. The
/// destructurings have **no `..`**, so a field added to one of these types
/// stops this file from compiling until it is classed: put it in a family
/// (and copy it in `apply_*` above) or in « never » with the reason.
///
/// Never called: it exists to be compiled.
#[allow(dead_code, clippy::needless_pass_by_value)]
fn every_field_has_a_family(
    plot: &PlotSpec,
    panel: &PanelSpec,
    axis: &AxisSpec,
    series: &SeriesSpec,
    legend: &LegendSpec,
    bar: &ColorBarSpec,
    base: &crate::GraphBase,
) {
    let crate::GraphBase {
        title_size: _,           // Fonts (TitleFonts)
        panel_title_size: _,     // Fonts (TitleFonts)
        axis_title_size: _,      // Fonts (TitleFonts)
        label_size: _,           // Fonts (TitleFonts)
        family: _,               // Fonts (TitleFonts)
        tick_length: _,          // Axes
        minor_tick_share: _,     // Axes
        tick_length_share: _,    // Axes
        tick_width: _,           // Axes
        legend_frame_width: _,   // Legend
        legend_row_gap: _,       // Legend
        legend_column_gap: _,    // Legend
        legend_swatch_length: _, // Legend
        legend_margin: _,        // Legend
        color_bar_thickness: _,  // Axes (ColorBar)
        ink: _,                  // Colours (Background)
        ink_background: _,       // Colours (Background)
    } = base;
    let PlotSpec {
        title: _,           // never part (Texts)
        title_visible: _,   // Fonts (TitleFonts)
        panels: _,          // per layer, below
        background: _,      // Colours (Background)
        title_color: _,     // Colours (TitleFonts)
        text_color: _,      // Colours (TitleFonts) (#550: graph-level text colour)
        axes_color: _,      // Colours (Axes) (#550: graph-level axes colour)
        title_anchor: _,    // never: dragged position
        title_font: _,      // Fonts (TitleFonts)
        stale_warning: _,   // never: state of the data
        decimal_comma: _,   // Axes
        frame_widths: _,    // Size (SizeAndPage) (grid)
        frame_heights: _,   // Size (SizeAndPage) (grid)
        fixed_figure: _,    // Size (SizeAndPage) (grid)
        figure_left: _,     // Size (SizeAndPage) (grid)
        figure_top: _,      // Size (SizeAndPage) (grid)
        layer_placement: _, // Size (SizeAndPage) (the application switches it)
        free_page: _,       // Size (SizeAndPage) (free)
        grid_slack: _,      // Size (SizeAndPage) (grid)
        text_font: _,       // Fonts (TitleFonts) (#545)
        text_scale: _,      // Fonts (TitleFonts) (#545)
        base: _,            // per group, see `replace_base` and `GraphBase` below (#634)
        theme: _,           // never: the link to the theme the graph follows (#635)
    } = plot;
    let PanelSpec {
        title: _,         // never part (Texts)
        title_visible: _, // Fonts (TitleFonts)
        title_anchor: _,  // never: dragged position
        title_font: _,    // Fonts (TitleFonts)
        title_color: _,   // Colours (TitleFonts)
        series: _,        // Curves (line, symbol); the rest is data
        bottom: _,        // the four axes, below
        left: _,
        right: _,
        top: _,
        legend: _,           // below
        overlay: _,          // never: identity of the layer
        row: _,              // never: identity of the layer
        column: _,           // never: identity of the layer
        annotations: _,      // never: free texts
        shapes: _,           // never: free shapes
        group_names: _,      // never: data names
        group_gradients: _,  // Curves
        color_bar: _,        // below
        free_frame: _,       // Size (SizeAndPage) (free)
        layer_background: _, // Colours (Background)
    } = panel;
    let AxisSpec {
        label: _,               // never part (Texts)
        title_visible: _,       // Fonts (TitleFonts)
        unit: _,                // never: legacy, empty after a load
        scale: _,               // Axes
        scale_offset: _,        // Axes (with the scale)
        auto_range: _,          // never part (AxisRanges)
        range_min: _,           // never part (AxisRanges)
        range_max: _,           // never part (AxisRanges)
        grid: _,                // Axes
        visible: _,             // Axes
        inverted: _,            // never part (AxisRanges)
        title_color: _,         // Colours (TitleFonts)
        title_anchor: _,        // never: dragged position
        title_font: _,          // Fonts (TitleFonts)
        tick_color: _,          // Colours (Axes)
        mirror: _,              // Axes
        tick_labels: _,         // Axes
        ticks: _,               // Axes
        tick_direction: _,      // Axes
        minor_ticks: _,         // Axes
        minor_tick_count: _,    // Axes
        label_every: _,         // Axes
        tick_label_digits: _,   // Axes (#689)
        tick_label_notation: _, // Axes (#689)
        tick_length: _,         // Axes
        minor_tick_length: _,   // Axes
        tick_width: _,          // Axes
        tick_mark_color: _,     // Colours (Axes)
        tick_label_size: _,     // Axes (#545: a tick property, like its colour)
        tick_label_family: _,   // Axes (#756, with the size)
        tick_label_bold: _,     // Axes (#756)
        tick_label_italic: _,   // Axes (#756)
        tick_label_color: _,    // Colours (Axes) (#756)
        reference_lines: _,     // never: data values (#665), like the range
        tick_label_factor: _,   // never: the display unit of the data (#676 card F6)
        derived: _,             // Axes (#657 card R6: the unit of the top axis, with its mirror)
    } = axis;
    let SeriesSpec {
        y: _,              // never: data
        x: _,              // never: data
        x_error: _,        // never: data
        y_error: _,        // never: data
        plot_type: _,      // never: what is plotted
        name: _,           // never: data
        line: _,           // Curves
        symbol: _,         // Curves
        visible: _,        // never: state of the data
        show_in_legend: _, // never: state of the data
        bar_width: _,      // never: tied to the data
        bar_width_auto: _, // never: tied to the data
        histogram_bins: _, // never: tied to the data
        row: _,            // never: data
        group: _,          // never: data (gradients are Curves)
        color_source: _,   // Curves (why the colours are what they are, #635)
    } = series;
    let LegendSpec {
        visible: _,       // Legend
        position: _,      // Legend
        offset: _,        // never: dragged position
        legacy_anchor: _, // never: dragged position
        font: _,          // Legend
        color: _,         // Colours (Legend)
        text: _,          // never part (Texts) (from, template); row_column is data
        frame: _,         // Legend
        frame_color: _,   // Colours (Legend)
        frame_width: _,   // Legend
        background: _,    // Colours (Legend)
        columns: _,       // Legend
        row_gap: _,       // Legend
        column_gap: _,    // Legend
        swatch_length: _, // Legend
        whole_figure: _,  // never: which curves the legend lists, a layout choice (#775)
    } = legend;
    let crate::LegendText {
        from: _,       // never part (Texts)
        template: _,   // never part (Texts)
        row_column: _, // never: data
    } = &legend.text;
    let ColorBarSpec {
        segments: _,    // never: data values
        chain: _,       // never: tied to the segments
        value: _,       // never: where the data is read
        row_column: _,  // never: data
        scale: _,       // Axes (ColorBar)
        orientation: _, // Axes (ColorBar)
        position: _,    // Axes (ColorBar)
        anchor: _,      // never: dragged position
        ticks: _,       // Axes (ColorBar)
        title: _,       // never part (Texts)
        font: _,        // Axes (ColorBar)
        length: _,      // Axes (ColorBar)
        thickness: _,   // Axes (ColorBar)
        visible: _,     // Axes (ColorBar)
    } = bar;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AxisScale, TextAnchor, THEMES};
    use stokesforge_id::NodeId;

    fn series(n: u64, color: &str) -> SeriesSpec {
        let mut s = SeriesSpec::new(NodeId::from_raw(n));
        s.line.color = color.to_string();
        s.symbol.color = color.to_string();
        s
    }

    fn graph(panels: &[&[&str]]) -> PlotSpec {
        let mut spec = PlotSpec::empty("t");
        let built: Vec<PanelSpec> = panels
            .iter()
            .enumerate()
            .map(|(i, colors)| {
                let mut p = PanelSpec::at(0, i);
                p.series = colors
                    .iter()
                    .enumerate()
                    .map(|(j, c)| series(100 * i as u64 + j as u64 + 1, c))
                    .collect();
                p
            })
            .collect();
        spec.panels = built.into();
        spec
    }

    fn theme_of(spec: &PlotSpec) -> GraphTheme {
        GraphTheme::capture("theme", spec)
    }

    /// #775: a theme never shows the legend of an axis layer, even one stored
    /// as shown (a file would read it back as the plot's legend). Witness: the
    /// `target.overlay` branch of `apply_panel` removed.
    #[test]
    fn a_theme_leaves_no_axis_legend_shown() {
        let mut base = crate::PanelSpec::at(0, 0);
        base.legend.visible = false;
        let mut axis = crate::PanelSpec::overlay_on(&base, crate::OverlaySpec::new(false, true));
        axis.legend.visible = true;
        let mut spec = PlotSpec::empty("t").with_panels(vec![base, axis]);
        let theme = theme_of(&spec);
        spec.apply_theme_families(&theme, ThemeFamilies::all());
        assert!(!spec.panels[0].legend.visible);
        assert!(!spec.panels[1].legend.visible);
    }

    fn styled() -> PlotSpec {
        let mut theme = graph(&[&["#111111"]]);
        theme.background = "#222222".into();
        theme.title = "Theme title".into();
        theme.panels.get_mut(0).unwrap().bottom.label = "Theme axis".into();
        theme.panels.get_mut(0).unwrap().bottom.scale = AxisScale::Log;
        theme.panels.get_mut(0).unwrap().bottom.auto_range = false;
        theme.panels.get_mut(0).unwrap().bottom.range_min = Some(1.0);
        theme.panels.get_mut(0).unwrap().bottom.range_max = Some(9.0);
        theme
    }

    fn panel(spec: &PlotSpec, i: usize) -> &PanelSpec {
        &spec.panels.as_slice()[i]
    }

    fn line_colors(spec: &PlotSpec, i: usize) -> Vec<String> {
        panel(spec, i)
            .series
            .iter()
            .map(|s| s.line.color.clone())
            .collect()
    }

    /// #756: a theme carries the legend's and the colour bar's bold and
    /// italic, applied with the parts that carry their fonts. Witness:
    /// `apply_legend` or `apply_color_bar` copying family and size only.
    #[test]
    fn a_theme_carries_the_bold_and_italic_of_the_legend_and_the_bar() {
        let mut source = graph(&[&["#111111"]]);
        let first = source.panels.get_mut(0).unwrap();
        first.legend.font.bold = Some(true);
        first.color_bar = Some(ColorBarSpec {
            font: crate::TextFont {
                italic: Some(true),
                ..Default::default()
            },
            ..Default::default()
        });
        let mut target = graph(&[&["#222222"]]);
        target.panels.get_mut(0).unwrap().color_bar = Some(ColorBarSpec::default());
        target.apply_theme_families(&theme_of(&source), ThemeFamilies::all());
        assert!(panel(&target, 0).legend.font.is_bold());
        let bar = panel(&target, 0).color_bar.as_ref().unwrap();
        assert_eq!(bar.font.italic, Some(true));
    }

    #[test]
    fn family_keys_are_stable_and_round_trip() {
        for family in ThemeFamily::ALL {
            assert_eq!(ThemeFamily::from_key(family.key()), Some(family));
        }
        assert_eq!(ThemeFamily::SizeAndPage.key(), "size-and-page");
        assert_eq!(ThemeFamily::from_key("nope"), None);
    }

    #[test]
    fn the_family_set_adds_and_removes() {
        let set = ThemeFamilies::none().with(ThemeFamily::Axes);
        assert!(set.contains(ThemeFamily::Axes) && !set.contains(ThemeFamily::Texts));
        assert!(set.without(ThemeFamily::Axes).is_empty());
        assert_eq!(ThemeFamilies::all().iter().count(), 9);
        assert_eq!(ThemeFamilies::default(), ThemeFamilies::all());
    }

    #[test]
    fn one_family_copies_only_its_fields() {
        let theme = theme_of(&styled());
        let mut target = graph(&[&["#aaaaaa"]]);
        let before = target.clone();
        target.apply_theme_families(&theme, ThemeFamilies::only(ThemeFamily::Background));
        let mut expected = before;
        expected.background = "#222222".into();
        assert_eq!(target, expected);
    }

    /// #545: the graph font and the text scale belong to the Title fonts
    /// family. Witness: the fields left out of the copy, or copied by another
    /// family.
    #[test]
    fn the_title_fonts_family_carries_the_graph_font_and_scale() {
        let mut source = styled();
        source.text_font = "Libertinus Sans".into();
        source.text_scale = Some(1.5);
        let theme = theme_of(&source);
        let mut target = graph(&[&["#aaaaaa"]]);
        target.apply_theme_families(&theme, ThemeFamilies::only(ThemeFamily::Texts));
        assert!(target.text_font.is_empty() && target.text_scale.is_none());
        target.apply_theme_families(&theme, ThemeFamilies::only(ThemeFamily::TitleFonts));
        assert_eq!(target.text_font, "Libertinus Sans");
        assert_eq!(target.text_scale, Some(1.5));
        // A theme without them clears a graph's own (it sets, never merges).
        let mut other = graph(&[&["#aaaaaa"]]);
        other.text_scale = Some(2.0);
        other.apply_theme_families(
            &theme_of(&styled()),
            ThemeFamilies::only(ThemeFamily::TitleFonts),
        );
        assert_eq!(other.text_scale, None);
    }

    /// #545: the tick label size of an axis is a tick property: the Axes
    /// family copies it, no other family does, and a theme on Auto clears the
    /// target's own. Witness: the field left out of `apply_axis`, or copied by
    /// the Title fonts family.
    #[test]
    fn the_axes_family_carries_the_tick_label_size() {
        // #756: family, bold, italic and number colour travel with the size.
        let mut source = styled();
        let left = &mut source.panels.get_mut(0).unwrap().left;
        left.tick_label_size = Some(20.0);
        left.tick_label_family = "Libertinus Serif".into();
        left.tick_label_bold = true;
        left.tick_label_italic = true;
        left.tick_label_color = "#ff00ff".into();
        let theme = theme_of(&source);
        let mut target = graph(&[&["#aaaaaa"]]);
        target.apply_theme_families(&theme, ThemeFamilies::only(ThemeFamily::TitleFonts));
        assert_eq!(panel(&target, 0).left.tick_label_size, None);
        target.apply_theme_families(&theme, ThemeFamilies::only(ThemeFamily::Axes));
        assert_eq!(panel(&target, 0).left.tick_label_size, Some(20.0));
        let left = &panel(&target, 0).left;
        assert_eq!(left.tick_font(), source.panels[0].left.tick_font());
        assert_eq!(left.tick_label_color, "#ff00ff");
        assert_eq!(panel(&target, 0).bottom.tick_label_size, None);
        let plain = theme_of(&styled());
        target.apply_theme_families(&plain, ThemeFamilies::only(ThemeFamily::Axes));
        assert_eq!(panel(&target, 0).left.tick_label_size, None);
    }

    /// #657 card R6: the unit of the top axis derived from the bottom one
    /// belongs to the Axes family: that family copies it (and a theme without
    /// one clears the target's), no other family does. Witness: the field
    /// left out of `apply_axis`, or copied by the Title fonts family.
    #[test]
    fn the_axes_family_carries_the_derived_top_unit() {
        let mut source = styled();
        source.panels.get_mut(0).unwrap().top.derived = Some(crate::AxisDerivation::NmToEv);
        let theme = theme_of(&source);
        let mut target = graph(&[&["#aaaaaa"]]);
        target.apply_theme_families(&theme, ThemeFamilies::only(ThemeFamily::TitleFonts));
        assert_eq!(panel(&target, 0).top.derived, None);
        target.apply_theme_families(&theme, ThemeFamilies::only(ThemeFamily::Axes));
        assert_eq!(
            panel(&target, 0).top.derived,
            Some(crate::AxisDerivation::NmToEv)
        );
        // Kept on the graph when Axes is not ticked.
        let plain = theme_of(&styled());
        target.apply_theme_families(&plain, ThemeFamilies::only(ThemeFamily::Curves));
        assert_eq!(
            panel(&target, 0).top.derived,
            Some(crate::AxisDerivation::NmToEv)
        );
        // A theme without a unit leaves the graph's one, Axes ticked or not.
        target.apply_theme_families(&plain, ThemeFamilies::only(ThemeFamily::Axes));
        assert_eq!(
            panel(&target, 0).top.derived,
            Some(crate::AxisDerivation::NmToEv)
        );
    }

    /// #769: curves are counted over the whole cell, so the first curve of a
    /// right axis layer does not take the colour of the first left one. The
    /// curve of another cell starts again. Witness: the rank counted per layer.
    #[test]
    fn a_theme_counts_the_curves_of_a_cell_across_its_layers() {
        let curve = || SeriesSpec::from_palette(stokesforge_id::NodeId::from_raw(1), 0);
        let mut base = PanelSpec::at(0, 0);
        base.series.push(curve());
        let mut right = PanelSpec::overlay_on(&base, crate::OverlaySpec::new(false, true));
        right.series.push(curve());
        let mut other = PanelSpec::at(0, 1);
        other.series.push(curve());
        let mut spec = PlotSpec::empty("").with_panels(vec![base, right, other]);

        spec.recolour_automatic_curves();
        let colour = |spec: &PlotSpec, i: usize| spec.panels[i].series[0].line.color.clone();
        assert_ne!(colour(&spec, 0), colour(&spec, 1));
        assert_eq!(colour(&spec, 0), colour(&spec, 2));

        let mut theme = PlotSpec::empty("").with_panels(vec![PanelSpec::at(0, 0)]);
        let panel = theme.panels.get_mut(0).unwrap();
        for hex in ["#111111", "#222222"] {
            let mut series = curve();
            series.line.color = hex.into();
            panel.series.push(series);
        }
        let style = theme.clone();
        spec.apply_selected(
            &style,
            ThemeFamilies::only(ThemeFamily::Curves),
            ColourRule::Copy,
        );
        assert_eq!(colour(&spec, 0), "#111111");
        assert_eq!(colour(&spec, 1), "#222222");
    }

    /// #657: on an open frame the top axis keeps what the user set (minor
    /// ticks and count, labels off) when a theme with Axes is applied: the
    /// numbers are given back to a derived top only under a closed frame.
    /// Witness: drop the `frame_closed()` guard of `give_top_axis_its_numbers`.
    #[test]
    fn an_open_frame_keeps_its_top_settings_under_a_theme_with_axes() {
        let mut target = graph(&[&["#aaaaaa"]]);
        {
            let top = &mut target.panels.get_mut(0).unwrap().top;
            top.mirror = true;
            top.derived = Some(crate::AxisDerivation::NmToEv);
            top.tick_labels = false;
            top.minor_ticks = true;
            top.minor_tick_count = Some(3);
        }
        // A theme whose top is the same plain mirror, on an open frame.
        let mut source = styled();
        {
            let top = &mut source.panels.get_mut(0).unwrap().top;
            top.mirror = true;
            top.tick_labels = false;
            top.minor_ticks = true;
            top.minor_tick_count = Some(3);
        }
        let theme = theme_of(&source);
        target.apply_theme_families(&theme, ThemeFamilies::only(ThemeFamily::Axes));
        let top = &panel(&target, 0).top;
        assert!(!panel(&target, 0).frame_closed());
        assert!(!top.tick_labels);
        assert!(top.minor_ticks);
        assert_eq!(top.minor_tick_count, Some(3));
    }

    /// #657: the one rule of the unit choice (`PanelSpec::set_top_unit`, used
    /// by the Unit list and `pyst x_top_unit`): from "Same as bottom" to a unit
    /// the top's tick labels come on and nothing else changes; from one unit
    /// to another nothing changes. Witness: drop the label line, or make it
    /// fire on every change.
    #[test]
    fn choosing_a_top_unit_turns_the_labels_on_and_nothing_else() {
        let mut spec = graph(&[&["#aaaaaa"]]);
        let panel = spec.panels.get_mut(0).unwrap();
        panel.top.mirror = true;
        panel.top.tick_labels = false;
        panel.top.ticks = false;
        panel.top.minor_ticks = true;
        panel.top.minor_tick_count = Some(2);
        let before = panel.top.clone();
        panel.set_top_unit(Some(crate::AxisDerivation::NmToEv));
        assert!(panel.top.tick_labels);
        let mut expected = before.clone();
        expected.tick_labels = true;
        expected.derived = Some(crate::AxisDerivation::NmToEv);
        assert_eq!(panel.top, expected);
        panel.top.tick_labels = false;
        panel.set_top_unit(Some(crate::AxisDerivation::NmToWavenumber));
        assert!(!panel.top.tick_labels, "unit to unit changes nothing else");
        assert_eq!(
            panel.top.derived,
            Some(crate::AxisDerivation::NmToWavenumber)
        );
        // Back to "Same as bottom" and again: the labels come on again.
        panel.set_top_unit(None);
        panel.set_top_unit(Some(crate::AxisDerivation::NmToEv));
        assert!(panel.top.tick_labels);
    }

    /// #665: reference lines are data values, like the range: no family of a
    /// theme copies them, and a theme carrying some changes nothing in the
    /// target. Witness: the field copied in `apply_axis`.
    #[test]
    fn no_theme_family_touches_the_reference_lines() {
        let mut source = styled();
        for side in [AxisSide::Bottom, AxisSide::Left, AxisSide::Right] {
            source
                .panels
                .get_mut(0)
                .unwrap()
                .axis_mut(side)
                .reference_lines = vec![crate::ReferenceLine::new(7.0)];
        }
        let theme = theme_of(&source);
        // Capturing a graph's theme leaves its lines behind.
        assert!(theme
            .style
            .panels
            .iter()
            .all(|p| p.bottom.reference_lines.is_empty() && p.left.reference_lines.is_empty()));
        // A theme that did carry some (an edited record) still changes nothing.
        let mut theme = theme;
        for side in [AxisSide::Bottom, AxisSide::Left, AxisSide::Right] {
            theme
                .style
                .panels
                .get_mut(0)
                .unwrap()
                .axis_mut(side)
                .reference_lines = vec![crate::ReferenceLine::new(7.0)];
        }
        let mut target = graph(&[&["#aaaaaa"]]);
        target.panels.get_mut(0).unwrap().left.reference_lines =
            vec![crate::ReferenceLine::new(0.0)];
        target.apply_theme_families(&theme, ThemeFamilies::all());
        let panel = panel(&target, 0);
        assert!(panel.bottom.reference_lines.is_empty());
        assert!(panel.right.reference_lines.is_empty());
        assert_eq!(
            panel.left.reference_lines,
            vec![crate::ReferenceLine::new(0.0)]
        );
    }

    #[test]
    fn the_graph_level_colors_travel_with_their_family() {
        let mut source = styled();
        source.text_color = "#123456".into();
        source.axes_color = "#654321".into();
        let theme = theme_of(&source);
        let mut target = graph(&[&["#aaaaaa"]]);
        target.text_color = "#aaaaaa".into();
        target.axes_color = "#bbbbbb".into();
        // Only the Title fonts family: the text colour moves, the axes one stays.
        target.apply_theme_families(&theme, ThemeFamilies::only(ThemeFamily::TitleFonts));
        assert_eq!(target.text_color, "#123456");
        assert_eq!(target.axes_color, "#bbbbbb");
        // Only the Axes family: the reverse.
        let mut target = graph(&[&["#aaaaaa"]]);
        target.text_color = "#aaaaaa".into();
        target.axes_color = "#bbbbbb".into();
        target.apply_theme_families(&theme, ThemeFamilies::only(ThemeFamily::Axes));
        assert_eq!(target.text_color, "#aaaaaa");
        assert_eq!(target.axes_color, "#654321");
    }

    #[test]
    fn the_texts_family_copies_the_titles_only() {
        let theme = theme_of(&styled());
        let mut target = graph(&[&["#aaaaaa"]]);
        target.apply_theme_families(&theme, ThemeFamilies::only(ThemeFamily::Texts));
        assert_eq!(panel(&target, 0).bottom.label, "Theme axis");
        assert_eq!(target.title, "Theme title");
        assert_eq!(target.background, PlotSpec::default().background);
        assert_eq!(panel(&target, 0).bottom.scale, AxisScale::Linear);
    }

    #[test]
    fn three_curves_onto_seven_cycle_inside_the_layer() {
        let theme = theme_of(&graph(&[&["#c1", "#c2", "#c3"]]));
        let mut target = graph(&[&["#0", "#1", "#2", "#3", "#4", "#5", "#6"]]);
        target.apply_theme_families(&theme, ThemeFamilies::only(ThemeFamily::Curves));
        assert_eq!(
            line_colors(&target, 0),
            ["#c1", "#c2", "#c3", "#c1", "#c2", "#c3", "#c1"]
        );
        // The data of the target series is untouched.
        assert_eq!(panel(&target, 0).series[6].y, NodeId::from_raw(7));
    }

    #[test]
    fn a_theme_never_hides_what_the_plot_type_draws() {
        // A points-only theme onto a line curve keeps the line; a theme
        // without markers onto a scatter keeps the markers (#542).
        let mut source = graph(&[&["#c1"]]);
        let theme_series = &mut source.panels.get_mut(0).unwrap().series[0];
        theme_series.line.style = LineStyle::None;
        theme_series.symbol.shape = SymbolShape::None;
        let theme = theme_of(&source);
        let mut target = graph(&[&["#a", "#b"]]);
        target.panels.get_mut(0).unwrap().series[0].plot_type = crate::PlotType::Line;
        target.panels.get_mut(0).unwrap().series[0].line.style = LineStyle::Dash;
        target.panels.get_mut(0).unwrap().series[1].plot_type = crate::PlotType::Scatter;
        target.panels.get_mut(0).unwrap().series[1].symbol.shape = SymbolShape::Square;
        target.apply_theme_families(&theme, ThemeFamilies::only(ThemeFamily::Curves));
        assert_eq!(target.panels[0].series[0].line.style, LineStyle::Dash);
        assert_eq!(target.panels[0].series[1].symbol.shape, SymbolShape::Square);
    }

    #[test]
    fn a_surplus_layer_takes_the_last_theme_layer() {
        let theme = theme_of(&graph(&[&["#c1", "#c2"], &["#d1"]]));
        let mut target = graph(&[&["#a", "#b", "#c"], &["#e", "#f", "#g", "#h"], &["#x"]]);
        target.apply_theme_families(&theme, ThemeFamilies::only(ThemeFamily::Curves));
        assert_eq!(line_colors(&target, 0), ["#c1", "#c2", "#c1"]);
        assert_eq!(line_colors(&target, 1), ["#d1", "#d1", "#d1", "#d1"]);
        assert_eq!(line_colors(&target, 2), ["#d1"]);
    }

    #[test]
    fn axis_sides_map_side_to_side() {
        let mut source = graph(&[&[]]);
        source.panels.get_mut(0).unwrap().right.label = "right".into();
        source.panels.get_mut(0).unwrap().top.label = "top".into();
        let mut target = graph(&[&[]]);
        target.apply_theme_families(&theme_of(&source), ThemeFamilies::only(ThemeFamily::Texts));
        assert_eq!(panel(&target, 0).right.label, "right");
        assert_eq!(panel(&target, 0).top.label, "top");
        assert_eq!(panel(&target, 0).left.label, "");
    }

    #[test]
    fn ranges_family_off_leaves_the_bounds() {
        let theme = theme_of(&styled());
        let mut target = graph(&[&[]]);
        target.apply_theme_families(
            &theme,
            ThemeFamilies::all().without(ThemeFamily::AxisRanges),
        );
        let axis = &panel(&target, 0).bottom;
        assert!(axis.auto_range && axis.range_min.is_none() && axis.range_max.is_none());
        assert_eq!(axis.scale, AxisScale::Log);
        target.apply_theme_families(&theme, ThemeFamilies::only(ThemeFamily::AxisRanges));
        assert!(!panel(&target, 0).bottom.auto_range);
        assert_eq!(panel(&target, 0).bottom.range_max, Some(9.0));
    }

    #[test]
    fn a_log_axis_with_an_impossible_range_goes_back_to_automatic() {
        // The theme is log, the target has a manual range through zero.
        let theme = theme_of(&styled());
        let mut target = graph(&[&[]]);
        let axis = &mut target.panels.get_mut(0).unwrap().bottom;
        axis.auto_range = false;
        axis.range_min = Some(-5.0);
        axis.range_max = Some(5.0);
        target.apply_theme_families(&theme, ThemeFamilies::only(ThemeFamily::Axes));
        let axis = &panel(&target, 0).bottom;
        assert_eq!(axis.scale, AxisScale::Log);
        assert!(axis.auto_range && axis.range_min.is_none() && axis.range_max.is_none());
        // The other way round: a range through zero copied onto a log axis.
        let mut source = graph(&[&[]]);
        let from = &mut source.panels.get_mut(0).unwrap().bottom;
        from.auto_range = false;
        from.range_min = Some(0.0);
        from.range_max = Some(10.0);
        let mut target = graph(&[&[]]);
        target.panels.get_mut(0).unwrap().bottom.scale = AxisScale::Log;
        target.apply_theme_families(
            &theme_of(&source),
            ThemeFamilies::only(ThemeFamily::AxisRanges),
        );
        assert!(panel(&target, 0).bottom.auto_range);
        // A possible range on a log axis is kept.
        let mut target = graph(&[&[]]);
        target.apply_theme_families(&theme, ThemeFamilies::all());
        assert!(!panel(&target, 0).bottom.auto_range);
        assert_eq!(panel(&target, 0).bottom.range_min, Some(1.0));
    }

    /// #656: the rule holds for every logarithmic scale through the domain of
    /// the scale, not for `Log` alone.
    #[test]
    fn an_ln_or_log2_theme_on_a_range_through_zero_goes_back_to_automatic() {
        for scale in [AxisScale::Ln, AxisScale::Log2] {
            let mut source = styled();
            source.panels.get_mut(0).unwrap().bottom.scale = scale;
            let mut target = graph(&[&[]]);
            let axis = &mut target.panels.get_mut(0).unwrap().bottom;
            axis.auto_range = false;
            axis.range_min = Some(-1.0);
            axis.range_max = Some(5.0);
            target.apply_theme_families(&theme_of(&source), ThemeFamilies::only(ThemeFamily::Axes));
            let axis = &panel(&target, 0).bottom;
            assert_eq!(axis.scale, scale);
            assert!(axis.auto_range && axis.range_min.is_none(), "{scale:?}");
        }
    }

    #[test]
    fn data_and_anchors_are_never_in_a_theme() {
        let mut source = styled();
        let tp = source.panels.get_mut(0).unwrap();
        tp.series[0].name = "theme name".into();
        tp.series[0].visible = false;
        tp.series[0].show_in_legend = false;
        tp.legend.legacy_anchor = Some(TextAnchor::new(1.0, 2.0));
        tp.legend.offset = Some(crate::LegendOffset {
            corner: crate::LegendPosition::BottomLeft,
            x: 1.0,
            y: 2.0,
        });
        tp.row = 5;
        tp.column = 6;
        let mut target = graph(&[&["#aaaaaa"]]);
        let before = target.clone();
        target.apply_theme_families(&theme_of(&source), ThemeFamilies::all());
        let (a, b) = (panel(&target, 0), panel(&before, 0));
        assert_eq!(a.series[0].y, b.series[0].y);
        assert_eq!(a.series[0].name, b.series[0].name);
        assert!(a.series[0].visible && a.series[0].show_in_legend);
        assert_eq!(a.legend.legacy_anchor, None);
        assert_eq!(a.legend.offset, None);
        assert_eq!((a.row, a.column), (b.row, b.column));
        assert_eq!(a.series[0].line.color, "#111111");
    }

    /// #634: applying a theme replaces the graph's base group by group,
    /// behind the families that were ticked, and a colour-only theme brings the
    /// software's current base. Witness: the base left alone by the
    /// application (the sizes stay 30), or a group copied behind the wrong
    /// family (the ticks change with only TitleFonts ticked).
    #[test]
    fn applying_a_theme_replaces_the_base_by_family() {
        let mut target = PlotSpec::empty("t");
        target.base = Some(crate::GraphBase {
            title_size: 30.0,
            tick_length: 9.0,
            ..crate::GraphBase::current()
        });
        let mut style = PlotSpec::empty("style");
        style.base = Some(crate::GraphBase {
            title_size: 40.0,
            tick_length: 2.0,
            family: "Fira Sans".into(),
            ..crate::GraphBase::current()
        });
        let theme = GraphTheme::capture("Mine", &style);
        target.apply_theme_families(&theme, ThemeFamilies::only(ThemeFamily::TitleFonts));
        let base = target.base.clone().expect("base");
        assert_eq!((base.title_size, base.family.as_str()), (40.0, "Fira Sans"));
        assert_eq!(base.tick_length, 9.0, "ticks belong to the Axes family");
        target.apply_theme_families(&theme, ThemeFamilies::only(ThemeFamily::Axes));
        assert_eq!(target.base.as_ref().expect("base").tick_length, 2.0);
        // Light and Dark carry the current software base.
        let mut dark = PlotSpec::empty("d");
        dark.base = Some(crate::GraphBase {
            title_size: 99.0,
            ..crate::GraphBase::current()
        });
        let light = crate::builtin_themes::original(0).expect("light");
        dark.apply_theme_parts(&light, light.parts);
        assert_eq!(dark.base.as_ref().expect("base").title_size, 24.0);
    }

    #[test]
    fn capture_strips_every_data_reference() {
        let mut spec = styled();
        spec.stale_warning = true;
        spec.title_anchor = Some(TextAnchor::new(1.0, 1.0));
        let p = spec.panels.get_mut(0).unwrap();
        p.title_anchor = Some(TextAnchor::new(1.0, 1.0));
        p.bottom.title_anchor = Some(TextAnchor::new(2.0, 2.0));
        p.legend.legacy_anchor = Some(TextAnchor::new(3.0, 3.0));
        p.legend.offset = Some(crate::LegendOffset {
            corner: crate::LegendPosition::TopLeft,
            x: 3.0,
            y: 3.0,
        });
        p.legend.text.row_column = Some(NodeId::from_raw(9));
        p.group_names.insert(1, "group".into());
        p.annotations
            .push(crate::AnnotationSpec::new("note", 1.0, 1.0));
        p.shapes.push(crate::ShapeSpec::new(
            crate::ShapeKind::Line,
            0.0,
            0.0,
            1.0,
            1.0,
        ));
        let s = &mut p.series[0];
        s.x = Some(NodeId::from_raw(2));
        s.x_error = Some(NodeId::from_raw(3));
        s.y_error = Some(NodeId::from_raw(4));
        s.name = "name".into();
        s.row = Some(1);
        p.color_bar = Some(ColorBarSpec {
            segments: vec![crate::ColorBarSegment::new(1)],
            row_column: Some(NodeId::from_raw(5)),
            anchor: Some(TextAnchor::new(4.0, 4.0)),
            ..ColorBarSpec::default()
        });
        let theme = theme_of(&spec);
        let kept = &theme.style;
        assert!(!kept.stale_warning && kept.title_anchor.is_none());
        let p = panel(kept, 0);
        assert!(p.title_anchor.is_none() && p.bottom.title_anchor.is_none());
        assert!(p.legend.legacy_anchor.is_none() && p.legend.offset.is_none());
        assert!(p.legend.text.row_column.is_none());
        assert!(p.group_names.is_empty() && p.annotations.is_empty() && p.shapes.is_empty());
        let s = &p.series[0];
        assert_eq!(s.y, NO_COLUMN);
        assert!(s.x.is_none() && s.x_error.is_none() && s.y_error.is_none());
        assert!(s.name.is_empty() && s.row.is_none());
        let bar = p.color_bar.as_ref().unwrap();
        assert!(bar.segments.is_empty() && bar.row_column.is_none() && bar.anchor.is_none());
        // The style survives.
        assert_eq!(s.line.color, "#111111");
        assert_eq!(kept.title, "Theme title");
    }

    #[test]
    fn two_captures_differing_only_by_data_are_equal_and_by_style_are_not() {
        let mut a = graph(&[&["#111111", "#222222"]]);
        let mut b = graph(&[&["#111111", "#222222"]]);
        b.panels.get_mut(0).unwrap().series[0].y = NodeId::from_raw(77);
        b.panels.get_mut(0).unwrap().series[1].name = "other".into();
        b.panels
            .get_mut(0)
            .unwrap()
            .annotations
            .push(crate::AnnotationSpec::new("note", 0.0, 0.0));
        b.panels.get_mut(0).unwrap().legend.legacy_anchor = Some(TextAnchor::new(5.0, 5.0));
        b.panels.get_mut(0).unwrap().legend.offset = Some(crate::LegendOffset {
            corner: crate::LegendPosition::TopLeft,
            x: 5.0,
            y: 5.0,
        });
        b.stale_warning = true;
        assert_eq!(theme_of(&a), theme_of(&b));
        for edit in [
            (|s: &mut PlotSpec| s.background = "#123456".into()) as fn(&mut PlotSpec),
            |s| s.panels.get_mut(0).unwrap().series[1].line.color = "#abcdef".into(),
            |s| s.panels.get_mut(0).unwrap().left.grid = true,
            |s| s.panels.get_mut(0).unwrap().legend.columns = 3,
        ] {
            let mut styled = b.clone();
            edit(&mut styled);
            assert_ne!(theme_of(&a), theme_of(&styled));
        }
        a.title = "x".into();
        assert_ne!(theme_of(&a), theme_of(&b));
    }

    #[test]
    fn grid_sizes_follow_the_last_entry() {
        let mut source = graph(&[&[]]);
        source.frame_widths = vec![100.0, 200.0];
        source.frame_heights = vec![150.0];
        let mut target = graph(&[&[], &[], &[]]);
        target.apply_theme_families(
            &theme_of(&source),
            ThemeFamilies::only(ThemeFamily::SizeAndPage),
        );
        assert_eq!(target.frame_widths, [100.0, 200.0, 200.0]);
        assert_eq!(target.frame_heights, [150.0]);
    }

    fn free_graph(frames: &[(f64, f64)]) -> PlotSpec {
        let mut spec = graph(&vec![&[][..]; frames.len()]);
        spec.layer_placement = LayerPlacement::Free;
        for (panel, (left, width)) in spec.panels.iter_mut().zip(frames) {
            panel.free_frame = Some(FreeFrame {
                left: *left,
                top: 10.0,
                width: *width,
                height: 100.0,
                stack: 0,
            });
        }
        spec
    }

    fn lefts(spec: &PlotSpec) -> Vec<f64> {
        spec.panels
            .iter()
            .map(|p| p.free_frame.unwrap().left)
            .collect()
    }

    #[test]
    fn free_frames_follow_by_index_and_surplus_layers_are_offset() {
        let theme = theme_of(&free_graph(&[(0.0, 200.0), (300.0, 150.0)]));
        // All three layers of the target sit on the same frame.
        let mut target = free_graph(&[(5.0, 80.0), (5.0, 80.0), (5.0, 80.0), (5.0, 80.0)]);
        target.apply_theme_families(&theme, ThemeFamilies::only(ThemeFamily::SizeAndPage));
        let left = lefts(&target);
        assert_eq!(&left[..2], &[0.0, 300.0]);
        assert_eq!(left[2], 300.0 + (150.0 + SURPLUS_GAP));
        assert_eq!(left[3], 300.0 + 2.0 * (150.0 + SURPLUS_GAP));
        for (i, a) in left.iter().enumerate() {
            for b in &left[i + 1..] {
                assert_ne!(a, b, "two layers share a frame");
            }
        }
    }

    #[test]
    fn size_is_left_alone_when_the_placements_differ() {
        let theme = theme_of(&free_graph(&[(0.0, 200.0)]));
        let mut target = graph(&[&[]]);
        target.frame_widths = vec![111.0];
        let before = target.clone();
        target.apply_theme_families(&theme, ThemeFamilies::only(ThemeFamily::SizeAndPage));
        assert_eq!(target, before);
    }

    /// #663: applying a theme keeps the graph's own dragged legend position.
    /// Witness: `apply_legend` copying the offset (or the theme carrying one).
    #[test]
    fn applying_a_theme_keeps_a_dragged_legend_offset() {
        let mut target = graph(&[&["#aaaaaa"]]);
        let offset = crate::LegendOffset {
            corner: crate::LegendPosition::BottomRight,
            x: 7.0,
            y: 9.0,
        };
        target.panels.get_mut(0).unwrap().legend.offset = Some(offset);
        let mut source = styled();
        source.panels.get_mut(0).unwrap().legend.columns = 3;
        target.apply_theme_families(&theme_of(&source), ThemeFamilies::all());
        assert_eq!(panel(&target, 0).legend.columns, 3, "the legend look moved");
        assert_eq!(panel(&target, 0).legend.offset, Some(offset));
    }

    /// A theme that sets Colours alone (the form older files kept Light and
    /// Dark in) gives the graph its background and global colours and puts every
    /// colour of its own back to automatic, and touches nothing else. Witness:
    /// a family copied with the Colours part.
    #[test]
    fn a_colours_only_theme_changes_only_the_colours() {
        let mut target = styled();
        target.panels.get_mut(0).unwrap().left.grid = true;
        target.panels.get_mut(0).unwrap().legend.columns = 2;
        target.title_color = "#ff0000".into();
        let before = target.clone();
        let dark = GraphTheme::from_colors("Dark", &THEMES[1]);
        target.apply_theme_parts(&dark, dark.parts);
        assert_eq!(target.background, "#1e1e1e");
        assert_eq!(target.title_color, "", "automatic again");
        assert!(panel(&target, 0).left.grid && panel(&target, 0).legend.columns == 2);
        // Nothing but colours moved.
        let mut restored = target.clone();
        restored.background = before.background.clone();
        restored.title_color = before.title_color.clone();
        assert_eq!(colours_of(&restored), colours_of(&before));
        // The automatic curve colours follow the dark background; the rest of
        // the layer is as it was.
        for (to, from) in restored.panels.iter_mut().zip(before.panels.iter()) {
            to.series.clone_from(&from.series);
        }
        assert_eq!(restored.panels, before.panels);
        // Without the Colours part nothing is copied.
        let mut other = before.clone();
        other.apply_theme_parts(&dark, ThemeParts::only(ThemePart::Fonts));
        assert_eq!(other.background, before.background);
    }

    #[test]
    fn a_hostile_theme_never_panics() {
        let mut hostile = free_graph(&[(f64::NAN, f64::NAN), (f64::INFINITY, -1.0)]);
        hostile.frame_widths = vec![f64::NAN, f64::INFINITY, -3.0];
        hostile.frame_heights = vec![f64::NAN];
        hostile.figure_left = Some(f64::NAN);
        hostile.free_page = Some(crate::FreePage {
            left: f64::NAN,
            top: 0.0,
            width: 1.0,
            height: 1.0,
        });
        let theme = theme_of(&hostile);
        let mut free = free_graph(&[(0.0, 100.0), (0.0, 100.0), (0.0, 100.0)]);
        free.apply_theme_families(&theme, ThemeFamilies::all());
        assert!(free.panels.iter().all(|p| {
            let f = p.free_frame.unwrap();
            f.left.is_finite() && f.width.is_finite()
        }));
        let mut grid_theme = theme.clone();
        grid_theme.style.layer_placement = LayerPlacement::Grid;
        let mut grid = graph(&[&[], &[]]);
        grid.apply_theme_families(&grid_theme, ThemeFamilies::all());
        assert!(grid.frame_widths.iter().all(|w| w.is_finite()));
        // A theme with no curve and an empty layer copies nothing and stays calm.
        let empty = theme_of(&graph(&[&[]]));
        let mut target = graph(&[&["#a"], &["#b"]]);
        target.apply_theme_families(&empty, ThemeFamilies::all());
        assert_eq!(target.panels.len(), 2);
    }
    // ---- #635: parts, the colour gate, curve colour sources ----

    /// Every non-curve colour of a graph, in a fixed order.
    fn colours_of(spec: &PlotSpec) -> Vec<String> {
        let mut out = vec![
            spec.background.clone(),
            spec.title_color.clone(),
            spec.text_color.clone(),
            spec.axes_color.clone(),
        ];
        if let Some(base) = &spec.base {
            out.push(base.ink.clone());
            out.push(base.ink_background.clone());
        }
        for panel in spec.panels.iter() {
            out.push(panel.layer_background.clone());
            out.push(panel.title_color.clone());
            out.push(panel.legend.color.clone());
            out.push(panel.legend.frame_color.clone());
            out.push(panel.legend.background.clone());
            for side in SIDES {
                let axis = panel.axis(side);
                out.push(axis.title_color.clone());
                out.push(axis.tick_color.clone());
                out.push(axis.tick_mark_color.clone());
            }
        }
        out
    }

    /// A graph with a colour written in every non-curve colour field.
    fn painted(color: &str) -> PlotSpec {
        let mut spec = graph(&[&["#4c78a8", "#f58518"]]);
        spec.background = color.into();
        spec.title_color = color.into();
        spec.text_color = color.into();
        spec.axes_color = color.into();
        let mut base = crate::GraphBase::current();
        base.ink = color.into();
        base.ink_background = color.into();
        spec.base = Some(base);
        let p = spec.panels.get_mut(0).unwrap();
        p.layer_background = color.into();
        p.title_color = color.into();
        p.legend.color = color.into();
        p.legend.frame_color = color.into();
        p.legend.background = color.into();
        for side in SIDES {
            let axis = p.axis_mut(side);
            axis.title_color = color.into();
            axis.tick_color = color.into();
            axis.tick_mark_color = color.into();
        }
        spec
    }

    /// A theme that differs from `painted` everywhere: another colour in every
    /// field, other fonts, axes, legend and sizes.
    fn other_theme(parts: ThemeParts) -> GraphTheme {
        let mut style = painted("#abcdef");
        style.text_scale = Some(1.5);
        style.frame_widths = vec![123.0];
        let p = style.panels.get_mut(0).unwrap();
        p.bottom.grid = true;
        p.legend.columns = 3;
        GraphTheme::capture_with_parts("Other", &style, parts)
    }

    #[test]
    fn the_parts_set_keeps_the_stored_bits_and_drops_unknown_ones() {
        assert_eq!(ThemePart::Colours.bit(), 1);
        assert_eq!(ThemePart::Size.bit(), 32);
        assert_eq!(ThemeParts::ALL.bits(), 63);
        assert_eq!(ThemeParts::from_bits(0xff), ThemeParts::ALL);
        assert_eq!(ThemeParts::from_bits(0x80), ThemeParts::NONE);
        for part in ThemePart::ALL {
            assert_eq!(ThemePart::from_key(part.key()), Some(part));
            assert_eq!(ThemeParts::from_bits(part.bit()), ThemeParts::only(part));
        }
        let set = ThemeParts::of(&[ThemePart::Fonts, ThemePart::Curves]);
        assert!(set.contains(ThemePart::Fonts) && !set.contains(ThemePart::Colours));
        assert_eq!(set.iter().count(), 2);
        assert_eq!(
            set.without(ThemePart::Fonts),
            ThemeParts::only(ThemePart::Curves)
        );
        // Colours copies no family: it is the gate.
        assert!(ThemeParts::only(ThemePart::Colours).families().is_empty());
        assert!(ThemeParts::ALL.families().contains(ThemeFamily::ColorBar));
        assert!(!ThemeParts::ALL.families().contains(ThemeFamily::Texts));
        assert!(!ThemeParts::ALL.families().contains(ThemeFamily::AxisRanges));
    }

    /// Dark sets no Curves: the Automatic curves take the dark palette, the
    /// ones the previous theme gave them go back to automatic, and the ones
    /// picked by hand stay. Witness: recolouring the Picked curve too.
    #[test]
    fn a_theme_without_curves_recolours_automatic_curves_and_keeps_picked_ones() {
        let mut target = graph(&[&["#4c78a8", "#aaaaaa", "#123456"]]);
        {
            let series = &mut target.panels.get_mut(0).unwrap().series;
            series[0].color_source = CurveColorSource::Automatic;
            series[1].color_source = CurveColorSource::FromTheme;
            series[2].color_source = CurveColorSource::Picked;
        }
        let dark = crate::builtin_themes::original(1).expect("dark");
        target.apply_theme_parts(&dark, dark.parts);
        let series = &panel(&target, 0).series;
        assert_eq!(series[0].line.color, crate::DARK_PALETTE[0]);
        assert_eq!(series[0].symbol.color, crate::DARK_PALETTE[0]);
        assert_eq!(series[1].line.color, crate::DARK_PALETTE[1]);
        assert_eq!(series[2].line.color, "#123456");
        assert_eq!(series[0].color_source, CurveColorSource::Automatic);
        assert_eq!(series[1].color_source, CurveColorSource::Automatic);
        assert_eq!(series[2].color_source, CurveColorSource::Picked);
        // Back on Light: the automatic palette follows the background again.
        let light = crate::builtin_themes::original(0).expect("light");
        target.apply_theme_parts(&light, light.parts);
        let series = &panel(&target, 0).series;
        assert_eq!(series[0].line.color, crate::DEFAULT_PALETTE[0]);
        assert_eq!(series[1].line.color, crate::DEFAULT_PALETTE[1]);
        assert_eq!(series[2].line.color, "#123456");
    }

    /// #649: a closed theme's Axes part does not strip the numbers of a right
    /// axis that carries a curve. Witness: remove the call in `apply_panel`.
    #[test]
    fn a_closed_theme_leaves_a_right_axis_curve_its_numbers() {
        let light = crate::builtin_themes::original(0).expect("light");
        let mut target = graph(&[&["#4c78a8", "#123456"]]);
        let mut layer =
            crate::PanelSpec::overlay_on(&target.panels[0], crate::OverlaySpec::new(false, true));
        layer.series.push(target.panels[0].series[1].clone());
        target.panels.push(layer);
        target.apply_theme_parts(&light, light.parts);
        let right = &panel(&target, 1).left;
        assert!(right.tick_labels && right.ticks);
    }

    /// A theme with Curves styles the curves and marks them as the theme's.
    #[test]
    fn a_theme_with_curves_marks_the_curves_it_styled_from_theme() {
        let theme = GraphTheme::capture_with_parts(
            "Curvy",
            &graph(&[&["#111111", "#222222"]]),
            ThemeParts::only(ThemePart::Curves),
        );
        let mut target = graph(&[&["#4c78a8", "#123456", "#654321"]]);
        target.panels.get_mut(0).unwrap().series[1].color_source = CurveColorSource::Picked;
        target.apply_theme_parts(&theme, theme.parts);
        let series = &panel(&target, 0).series;
        // The theme's colours cycle over the curves and replace the picked one.
        assert_eq!(line_colors(&target, 0), ["#111111", "#222222", "#111111"]);
        assert!(series
            .iter()
            .all(|s| s.color_source == CurveColorSource::FromTheme));
    }

    /// Fonts, Axes and Legend carry no colour: applying one of them moves no
    /// non-curve colour. Witness: the gate dropped (colours copied with their
    /// family again).
    #[test]
    fn fonts_axes_and_legend_alone_change_no_colour() {
        for part in [ThemePart::Fonts, ThemePart::Axes, ThemePart::Legend] {
            let theme = other_theme(ThemeParts::ALL);
            let mut target = painted("#112233");
            let before = target.clone();
            target.apply_theme_parts(&theme, ThemeParts::only(part));
            assert_eq!(colours_of(&target), colours_of(&before), "{part:?}");
            assert_ne!(target, before, "{part:?} copied nothing at all");
        }
        // And what each part does carry is copied.
        let theme = other_theme(ThemeParts::ALL);
        let mut target = painted("#112233");
        target.apply_theme_parts(&theme, ThemeParts::only(ThemePart::Fonts));
        assert_eq!(target.text_scale, Some(1.5));
        target.apply_theme_parts(&theme, ThemeParts::only(ThemePart::Legend));
        assert_eq!(panel(&target, 0).legend.columns, 3);
        target.apply_theme_parts(&theme, ThemeParts::only(ThemePart::Axes));
        assert!(panel(&target, 0).bottom.grid);
        target.apply_theme_parts(&theme, ThemeParts::only(ThemePart::Size));
        assert_eq!(target.frame_widths, vec![123.0]);
    }

    /// Colours owns every non-curve colour, the legend frame among them, and
    /// nothing else. Witness: the legend colours left out of the gate.
    #[test]
    fn colours_alone_copy_every_non_curve_colour_and_nothing_else() {
        let theme = other_theme(ThemeParts::ALL);
        let mut target = painted("#112233");
        let before = target.clone();
        target.apply_theme_parts(&theme, ThemeParts::only(ThemePart::Colours));
        assert_eq!(colours_of(&target), colours_of(&theme.style));
        assert_eq!(panel(&target, 0).legend.frame_color, "#abcdef");
        assert_eq!(panel(&target, 0).legend.columns, 1);
        // Everything but the colours is as it was: with the colours put
        // back, the graph is the one it was.
        let mut restored = target.clone();
        restored.background = before.background.clone();
        restored.title_color = before.title_color.clone();
        restored.text_color = before.text_color.clone();
        restored.axes_color = before.axes_color.clone();
        restored.base = before.base.clone();
        restored.panels = before.panels.clone();
        assert_eq!(restored, before);
        let p = target.panels.first().expect("layer");
        assert_eq!(p.legend.columns, 1);
        assert!(!p.bottom.grid);
    }

    /// The hand edits count (#635): only parts the theme sets can differ, and
    /// a part that matches does not count. Witness: the theme's parts ignored.
    #[test]
    fn differing_parts_reports_only_parts_the_theme_sets_and_the_graph_does_not_match() {
        let theme = other_theme(ThemeParts::of(&[ThemePart::Colours, ThemePart::Fonts]));
        // The graph differs in colours, legend and axes; the theme sets only
        // Colours and Fonts.
        let mut spec = painted("#112233");
        spec.panels.get_mut(0).unwrap().legend.columns = 5;
        spec.panels.get_mut(0).unwrap().bottom.grid = true;
        spec.text_scale = Some(1.5);
        let found = differing_parts(&spec, &theme);
        assert_eq!(found, ThemeParts::only(ThemePart::Colours));
        // Once the colours are the theme's, nothing differs.
        spec.apply_theme_parts(&theme, ThemeParts::only(ThemePart::Colours));
        assert_eq!(differing_parts(&spec, &theme), ThemeParts::NONE);
        // The curve-colour bookkeeping is not an edit.
        let mut curved = painted("#abcdef");
        curved.text_scale = Some(1.5);
        curved.panels.get_mut(0).unwrap().series[0].color_source = CurveColorSource::FromTheme;
        assert!(differing_parts(&curved, &theme).is_empty());
    }

    #[test]
    fn capture_clears_the_link_and_keeps_the_chosen_parts() {
        let mut spec = painted("#112233");
        spec.theme = Some(stokesforge_id::NodeId::from_raw(9));
        let theme = GraphTheme::capture_with_parts("T", &spec, ThemeParts::only(ThemePart::Axes));
        assert_eq!(theme.style.theme, None);
        assert_eq!(theme.parts, ThemeParts::only(ThemePart::Axes));
        assert_eq!(theme.id, None);
        assert_eq!(
            GraphTheme::capture("T", &spec).parts,
            ThemeParts::LEGACY_FULL
        );
        assert_eq!(
            GraphTheme::from_colors("D", &THEMES[1]).parts,
            ThemeParts::only(ThemePart::Colours)
        );
    }

    /// A theme saved from a graph holds forced ink; the graph keeps automatic
    /// ink. They are the same look: no hand edit. Witness: comparing the raw
    /// fields counts a Colours edit.
    #[test]
    fn automatic_ink_and_the_same_forced_ink_are_not_an_edit() {
        let mut spec = painted("#ffffff");
        spec.title_color.clear();
        spec.text_color.clear();
        spec.axes_color.clear();
        let mut forced = spec.clone();
        forced.force_automatic_ink();
        let theme =
            GraphTheme::capture_with_parts("T", &forced, ThemeParts::only(ThemePart::Colours));
        assert_eq!(differing_parts(&spec, &theme), ThemeParts::NONE);
        // A real difference still counts.
        spec.background = "#ffeedd".into();
        assert_eq!(
            differing_parts(&spec, &theme),
            ThemeParts::only(ThemePart::Colours)
        );
    }

    /// What an earlier theme gave a curve is not the user's: a theme without
    /// Curves gives back its WHOLE automatic look (solid line, default width and
    /// marker, palette colour), while a curve picked by hand keeps everything.
    /// Witness: only the colour recomputed (the dashes stay), or Picked reset.
    #[test]
    fn a_theme_without_curves_gives_back_the_whole_automatic_look_of_its_curves() {
        let mut source = graph(&[&["#000000", "#000000", "#000000"]]);
        for (j, s) in source
            .panels
            .get_mut(0)
            .unwrap()
            .series
            .iter_mut()
            .enumerate()
        {
            s.line.style = [LineStyle::Solid, LineStyle::Dash, LineStyle::Dot][j];
            s.line.width = 1.0;
            s.symbol.shape = SymbolShape::None;
        }
        let article = GraphTheme::capture_with_parts(
            "Article",
            &source,
            ThemeParts::of(&[ThemePart::Colours, ThemePart::Curves]),
        );
        let mut target = graph(&[&["#aaaaaa", "#bbbbbb", "#cccccc"]]);
        target.apply_theme_parts(&article, article.parts);
        {
            let series = &target.panels.get_mut(0).unwrap().series;
            assert!(series
                .iter()
                .all(|s| s.color_source == CurveColorSource::FromTheme));
        }
        // The user picks the dash of the third curve by hand.
        target.panels.get_mut(0).unwrap().series[2].color_source = CurveColorSource::Picked;
        let vt = crate::builtin_themes::original(0).expect("Light");
        target.apply_theme_parts(&vt, vt.parts);
        let series = &panel(&target, 0).series;
        let default_line = crate::LineSpec::default();
        let default_symbol = crate::SymbolSpec::default();
        for (j, s) in series.iter().take(2).enumerate() {
            assert_eq!(s.line.style, LineStyle::Solid, "curve {j}");
            assert_eq!(s.line.width, default_line.width, "curve {j}");
            assert_eq!(s.symbol.shape, default_symbol.shape, "curve {j}");
            assert_eq!(s.line.color, crate::DEFAULT_PALETTE[j]);
            assert_eq!(s.color_source, CurveColorSource::Automatic);
        }
        assert_eq!(
            series[2].line.style,
            LineStyle::Dot,
            "a picked curve keeps its style"
        );
        assert_eq!(series[2].line.color, "#000000");
    }
}
