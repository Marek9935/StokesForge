//! Graph themes made of parts, as the application sees them (#635): the
//! identity of a theme, the three groups the interface lists, the texts of the
//! parts. The gestures that need the session are in `state/themes.rs`.
//!
//! A theme is a list of chosen **parts** (`stokesforge_plot::ThemePart`), not a
//! photograph of a graph. It lives in up to three places, and the groups say
//! which:
//!
//! - **In this file**: the project's own copy (`Tree::project_themes`). A graph
//!   follows a theme *of the file* by its id; the file carries the whole theme
//!   of every theme used in it, so it reads the same on another computer.
//! - **User**: the themes of this machine ([`crate::user_themes`]).
//! - **Default**: the software themes, which **never change** (#649): the
//!   whole catalogue in its display order, Work, Light, Dark, Article, Slides,
//!   Slides Dark (the six older built-ins of #514 were removed). Saving "Light"
//!   makes the user's own "Light" in User; the Default one stays.
//!
//! A theme has an **origin** (`stokesforge_plot::ThemeOrigin`): the copies of
//! the file keep the one of the theme they were made from, so the Default
//! "Light" and the user's "Light" coexist in a file; the list shows the origin
//! only when two copies of the file bear the same name.

use stokesforge_core::NodeId;
use stokesforge_plot::{GraphTheme, ThemePart, ThemeParts};

use crate::tr;

/// A theme designated independently of where it is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThemeKey {
    /// A theme of the project file, by its id.
    File(NodeId),
    /// A theme of the user's library, by its id.
    User(u64),
    /// A software theme, by its index in the catalogue.
    Software(usize),
    /// The current look of graphs that differs from the theme they follow
    /// (or of graphs with no theme), listed under « In this file » as a
    /// variant: derived, by a fingerprint of the look, never stored until a
    /// gesture makes it a theme of the file.
    Variant(u64),
}

/// The three groups of the theme lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThemeGroup {
    /// The project's own themes.
    File,
    /// The user's themes.
    User,
    /// The software themes.
    Default,
}

impl ThemeGroup {
    /// The three groups, in the order the interface lists them.
    pub const ALL: [ThemeGroup; 3] = [ThemeGroup::File, ThemeGroup::User, ThemeGroup::Default];

    /// The name of the group.
    pub fn name(self) -> String {
        match self {
            ThemeGroup::File => tr!("themes-group-file"),
            ThemeGroup::User => tr!("themes-group-user"),
            ThemeGroup::Default => tr!("themes-group-default"),
        }
    }
}

/// One theme as a list shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeItem {
    /// How to designate it.
    pub key: ThemeKey,
    /// The group it is listed in.
    pub group: ThemeGroup,
    /// The name shown (a software theme in the current language).
    pub name: String,
    /// The theme.
    pub theme: GraphTheme,
    /// The origin of a theme of the file, set only when another copy of the
    /// file bears the same name (#649): the list says "Light · Default" then,
    /// and just "Light" otherwise.
    pub origin: Option<stokesforge_plot::ThemeOrigin>,
    /// True when it is the theme new graphs start with.
    pub is_default: bool,
}

/// The name of an origin: the name of the group the theme comes from (#649).
pub fn origin_name(origin: stokesforge_plot::ThemeOrigin) -> String {
    match origin {
        stokesforge_plot::ThemeOrigin::File => ThemeGroup::File.name(),
        stokesforge_plot::ThemeOrigin::User => ThemeGroup::User.name(),
        stokesforge_plot::ThemeOrigin::Default => ThemeGroup::Default.name(),
    }
}

/// How a graph relates to the themes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GraphThemeLink {
    /// The theme the graph follows or matches.
    pub key: ThemeKey,
    /// True when the graph carries the link (it was given the theme); false
    /// when it only **equals** a theme (an older graph: derived, never stored).
    pub explicit: bool,
}

/// The name of a part.
pub fn part_name(part: ThemePart) -> String {
    match part {
        ThemePart::Colours => tr!("themes-part-colours"),
        ThemePart::Fonts => tr!("themes-part-fonts"),
        ThemePart::Axes => tr!("themes-part-axes"),
        ThemePart::Legend => tr!("themes-part-legend"),
        ThemePart::Curves => tr!("themes-part-curves"),
        ThemePart::Size => tr!("themes-part-size"),
    }
}

/// One line saying what a part holds.
pub fn part_hint(part: ThemePart) -> String {
    match part {
        ThemePart::Colours => tr!("themes-part-colours", "hint"),
        ThemePart::Fonts => tr!("themes-part-fonts", "hint"),
        ThemePart::Axes => tr!("themes-part-axes", "hint"),
        ThemePart::Legend => tr!("themes-part-legend", "hint"),
        ThemePart::Curves => tr!("themes-part-curves", "hint"),
        ThemePart::Size => tr!("themes-part-size", "hint"),
    }
}

/// « Colours, Fonts », or « nothing ».
pub fn parts_list(parts: ThemeParts) -> String {
    if parts.is_empty() {
        return tr!("themes-parts-none");
    }
    parts.iter().map(part_name).collect::<Vec<_>>().join(", ")
}

/// The question of a save under an existing name: only the ticked parts change.
pub fn replace_question(name: &str, parts: ThemeParts) -> String {
    tr!(
        "themes-replace-question",
        name = name.to_string(),
        parts = parts_list(parts)
    )
}

/// The name of a variant of the theme `theme` (« Dark 2 »).
pub fn variant_name(theme: &str, number: usize) -> String {
    tr!(
        "themes-variant-numbered",
        theme = theme,
        number = (number as i64)
    )
}

/// The name of the variant of a graph that follows no theme (« Iso look »).
pub fn variant_look_name(graph: &str) -> String {
    tr!("themes-variant-look", graph = graph)
}

/// The name of the software theme `index` in the current language.
pub fn software_name(index: usize) -> String {
    crate::builtin_themes::display_name(index)
}

/// True when two themes hold the same thing: the same parts and the same
/// style (the id and the name are about where it is kept, not what it is).
pub fn same_content(a: &GraphTheme, b: &GraphTheme) -> bool {
    a.parts == b.parts && a.style == b.style
}

/// The Apply Theme window (#635): the theme chosen on the left and the graphs
/// ticked on the right. The preview is the first ticked graph.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeWindow {
    /// The selected theme (a click chooses it; nothing is applied yet).
    pub selected: ThemeKey,
    /// The graphs the Apply button changes, in the order they were ticked.
    pub ticked: Vec<NodeId>,
}

/// The Save <Graph> as Theme window (#635).
#[derive(Debug, Clone, PartialEq)]
pub struct SaveThemeWindow {
    /// The graph saved.
    pub graph: NodeId,
    /// The name typed.
    pub name: String,
    /// The parts ticked.
    pub parts: ThemeParts,
    /// The name the ticked parts were last preset for: when the name typed
    /// changes to another theme's, the boxes follow that theme's parts.
    pub preset_for: String,
}

/// The Rename window (#635).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameThemeWindow {
    /// The theme renamed.
    pub theme: ThemeKey,
    /// The name typed.
    pub name: String,
}

/// What saving under an existing name replaces (the yellow summary of the Save
/// window).
#[derive(Debug, Clone, PartialEq)]
pub struct SaveSummary {
    /// The name of the theme replaced.
    pub name: String,
    /// One line per ticked part: it will change, or it is already the same.
    pub changes: Vec<String>,
    /// The parts the theme sets that this save leaves alone.
    pub untouched: ThemeParts,
    /// A Default theme bears the same name and stays as it is (#649).
    pub default_stays: bool,
    /// A copy of it in the file is replaced too.
    pub in_file: bool,
}

/// What a new Save window ticks for a theme not chosen: everything but the
/// curves.
pub fn default_save_parts() -> ThemeParts {
    ThemeParts::LEGACY_FULL
}

/// The line of a part that will change.
pub fn part_changes(part: ThemePart) -> String {
    tr!("themes-part-changes", part = part_name(part))
}

/// The line of a part that is already what the graph holds.
pub fn part_same(part: ThemePart) -> String {
    tr!("themes-part-same", part = part_name(part))
}
