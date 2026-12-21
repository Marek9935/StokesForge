//! The user's graph themes seen from the application state (#539): the
//! library on this machine ([`crate::user_themes`]), the default theme of new
//! graphs, and the entry points the interface (#514 S4, S5) will call.
//!
//! Nothing here is in the history: the library is a user preference, like the
//! user's colours. A refused or failed change is returned as a
//! [`UserThemeError`] for the interface to put into a sentence.
//!
//! The default theme of new graphs rides in the spec of the creation command
//! itself ([`AppState::with_new_graph_defaults`]): one command, one history
//! step. Graphs made by scripts never go through it.

use stokesforge_plot::GraphTheme;

use super::AppState;
use crate::user_themes::{ReadOnlyReason, ThemeRef, UserThemeError, UserThemes};

impl AppState {
    /// The user's theme library (read access).
    pub fn user_themes(&self) -> &UserThemes {
        &self.user_themes
    }

    /// The themes a script may name (#546): the built-ins (they never change,
    /// #649), each under its key, its English name
    /// and its name in every catalogue language (never the pseudo-locale),
    /// then the user's themes. Set on the engine before **every** run: the
    /// library changes between two runs of the same engine. The themes of the
    /// project are not here, a script reads them from the project it runs on.
    pub(crate) fn script_theme_library(&self) -> stokesforge_script::ThemeLibrary {
        use crate::i18n::{build_loader, Language};
        use stokesforge_script::{ThemeLibrary, ThemeLibraryEntry, ThemeSource};
        let loaders: Vec<_> = Language::ALL
            .into_iter()
            .filter(|language| *language != Language::PseudoEnglish)
            .map(build_loader)
            .collect();
        // Work first among the built-ins (the display order, #649), the user's
        // themes after them in their order.
        let mut library = self.user_themes.entries();
        library.sort_by_key(|entry| match entry.reference {
            ThemeRef::Builtin(index) => crate::builtin_themes::DISPLAY_ORDER
                .iter()
                .position(|shown| *shown == index)
                .map_or((0, usize::MAX), |at| (0, at)),
            _ => (1, 0),
        });
        let entries = library
            .into_iter()
            .filter_map(|entry| match entry.reference {
                ThemeRef::Builtin(index) => {
                    let key = crate::builtin_themes::KEYS.get(index)?;
                    let english = crate::builtin_themes::NAMES.get(index)?;
                    let mut names = vec![(*key).to_owned(), (*english).to_owned()];
                    names.extend(
                        loaders
                            .iter()
                            .map(|loader| crate::builtin_themes::display_name_in(loader, index)),
                    );
                    Some(ThemeLibraryEntry::new(
                        ThemeSource::Builtin,
                        format!("builtin:{key}"),
                        (*english).to_owned(),
                        names,
                        // The complete software theme (#635): a script applies
                        // its parts, as the interface does.
                        self.user_themes.software(index).unwrap_or(entry.theme),
                        // A built-in never changes (#649); the `modified` key of
                        // `pyst` stays, frozen, always false.
                        false,
                    ))
                }
                ThemeRef::User(id) => Some(ThemeLibraryEntry::new(
                    ThemeSource::User,
                    format!("user:{id}"),
                    entry.theme.name.clone(),
                    vec![entry.theme.name.clone()],
                    entry.theme,
                    false,
                )),
                ThemeRef::Project(_) => None,
            })
            .collect();
        let family_names = stokesforge_plot::ThemeFamily::ALL
            .into_iter()
            .flat_map(|family| {
                loaders.iter().map(move |loader| {
                    (family, crate::theme_window::family_name_in(loader, family))
                })
            })
            .collect();
        let style_names = loaders
            .iter()
            .map(crate::theme_window::style_name_in)
            .collect();
        ThemeLibrary::new(entries).with_family_names(family_names, style_names)
    }

    /// Why the library cannot be changed this session, if it cannot.
    pub fn user_themes_read_only(&self) -> Option<&ReadOnlyReason> {
        self.user_themes.read_only()
    }

    /// Reads and writes the library in `path` instead of the configuration
    /// folder, for tests.
    pub fn use_user_themes_file(&mut self, path: std::path::PathBuf) {
        self.user_themes = UserThemes::load_from(Some(path));
    }

    /// Saves the style of `graph` as a new user theme; returns its id.
    pub fn add_user_theme(
        &mut self,
        name: &str,
        graph: stokesforge_core::NodeId,
    ) -> Result<u64, UserThemeError> {
        let spec = self.spec_for_theme(graph).ok_or(UserThemeError::Unknown)?;
        self.user_themes.add_from_graph(name, &spec)
    }

    /// Deletes a user theme. A default theme that was this one falls back to
    /// none when read ([`AppState::new_graph_theme`]).
    pub fn delete_user_theme(&mut self, id: u64) -> Result<(), UserThemeError> {
        self.user_themes.delete(id)
    }

    /// Counts one application of a theme (a project theme included).
    pub fn record_theme_use(&mut self, reference: &ThemeRef) -> Result<(), UserThemeError> {
        self.user_themes.record_use(reference)
    }

    /// The default theme of new graphs, if it is set **and still exists**
    /// (a deleted user theme reads as none).
    pub fn new_graph_theme(&self) -> Option<(ThemeRef, GraphTheme)> {
        let reference = self.object_manager_preferences.new_graph_theme()?.clone();
        let theme = self.user_themes.get(&reference)?;
        Some((reference, theme))
    }

    /// A default theme that named a built-in the user had edited (a version 1
    /// themes file) now names the user theme that edit became (#649): the
    /// edited look stays the default. Done once, when the state is built, while
    /// the library still knows the migration; a preference that cannot be
    /// written is retried by the next start (the library is rewritten without
    /// the memory of it, so the built-in then reads as itself).
    pub(super) fn remap_default_theme_after_migration(&mut self) {
        let Some(ThemeRef::Builtin(index)) = self.object_manager_preferences.new_graph_theme()
        else {
            return;
        };
        let Some(id) = self.user_themes.migrated_override(*index) else {
            return;
        };
        let _ = self.set_new_graph_theme(Some(ThemeRef::User(id)));
    }

    /// Chooses the default theme of new graphs (`None`: no theme). A project
    /// theme is refused: only a built-in or a user theme can be the default.
    pub fn set_new_graph_theme(&mut self, theme: Option<ThemeRef>) -> std::io::Result<()> {
        self.object_manager_preferences.save_new_graph_theme(theme)
    }
}
