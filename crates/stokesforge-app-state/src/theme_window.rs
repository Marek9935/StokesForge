//! What the graph-theme menus and the scripts need of the theme texts (#541,
//! #551): the names of the families a script may name, what Paste Theme
//! applies, and the facts the menus need to grey an entry with its reason. The
//! windows and gestures of themes made of parts are in [`crate::themes`] and
//! `state/themes.rs` (#635).

use stokesforge_plot::{ThemeFamilies, ThemeFamily};

use crate::tr;

/// The six parts of the **Style** box, in the order the window lists them.
pub use stokesforge_plot::STYLE_PARTS;

/// The label of `family` in the language of `loader`: what the Apply Theme
/// window shows, and what a script may name (#551).
pub fn family_name_in(
    loader: &i18n_embed::fluent::FluentLanguageLoader,
    family: ThemeFamily,
) -> String {
    match family {
        ThemeFamily::Background => tr!(in loader; "theme-part-background"),
        ThemeFamily::TitleFonts => tr!(in loader; "theme-part-title-fonts"),
        ThemeFamily::Axes => tr!(in loader; "theme-part-axes"),
        ThemeFamily::Legend => tr!(in loader; "theme-part-legend"),
        ThemeFamily::Curves => tr!(in loader; "theme-part-curves"),
        ThemeFamily::ColorBar => tr!(in loader; "theme-part-color-bar"),
        ThemeFamily::Texts => tr!(in loader; "theme-what-texts"),
        ThemeFamily::SizeAndPage => tr!(in loader; "theme-what-size"),
        ThemeFamily::AxisRanges => tr!(in loader; "theme-what-axis-ranges"),
    }
}

/// [`family_name_in`] in the current language.
pub fn family_name(family: ThemeFamily) -> String {
    family_name_in(crate::i18n::loader(), family)
}

/// The label of the Style box (the six parts) in the language of `loader`.
pub fn style_name_in(loader: &i18n_embed::fluent::FluentLanguageLoader) -> String {
    tr!(in loader; "theme-what-style")
}

/// [`style_name_in`] in the current language.
pub fn style_name() -> String {
    style_name_in(crate::i18n::loader())
}

/// What Paste Theme applies: Style and Size, never the texts nor the ranges.
pub fn paste_families() -> ThemeFamilies {
    STYLE_PARTS.iter().fold(
        ThemeFamilies::only(ThemeFamily::SizeAndPage),
        |set, part| set.with(*part),
    )
}

/// What an entry of the theme menus does for a target, with the reason when it
/// is greyed (module documentation of the menus: relevant but momentarily
/// impossible is greyed with its reason, never absent).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeMenu {
    /// Copy Theme: `Some(reason)` when greyed.
    pub copy: Option<String>,
    /// Paste Theme.
    pub paste: Option<String>,
    /// Apply Theme….
    pub apply: Option<String>,
    /// Save Theme As… (menu bar).
    pub save: Option<String>,
}

/// The state of the theme entries for `graphs` targets and a theme clipboard
/// that holds something (`clipboard`).
pub fn theme_menu(clipboard: bool, graphs: usize) -> ThemeMenu {
    let none = (graphs == 0).then(|| tr!("theme-needs-a-graph"));
    ThemeMenu {
        copy: none
            .clone()
            .or_else(|| (graphs > 1).then(|| tr!("theme-copy-one-graph"))),
        paste: none
            .clone()
            .or_else(|| (!clipboard).then(|| tr!("theme-nothing-copied"))),
        apply: none.clone(),
        save: none.or_else(|| (graphs > 1).then(|| tr!("theme-save-one-graph"))),
    }
}
