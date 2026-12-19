//! The graph-theme gestures of the state, on **parts** (#635): apply a theme
//! to graphs, apply it into the Graph Properties draft, save a graph as a
//! theme, rename, delete, restore, choose the default theme of new graphs, and
//! the questions the interface asks (the groups, the theme a graph follows,
//! the hand edits). The data and texts are in [`crate::themes`].
//!
//! # What a gesture does to the file
//!
//! The file always carries the whole theme of every theme used in it: applying
//! a theme from the library (User or Default) first **copies it into the
//! file** (`Command::SetProjectThemes`), once, then writes each graph
//! (`Command::SetPlotSpec`) with its link to the copy. All of it is one
//! `MacroKind::ApplyTheme` history step. A copy of the same name and content is
//! reused; one of the same name that differs is replaced (its id stays, so the
//! graphs that follow it keep their link).
//!
//! Applied from the Graph Properties window, the file copy rides in the
//! window's own macro (invariant 1): Cancel takes it back with the rest.
//!
//! # The theme of an older graph
//!
//! A graph without a link, or whose link names no theme of the file, reads as
//! following the theme it **equals** (every part the theme sets is identical),
//! if any: derived, never stored, cached by tree revision and library
//! generation ([`AppState::refresh_theme_links`]). The six built-ins the
//! interface hides are not candidates (T1).

use std::collections::HashMap;

use stokesforge_commands::{Command, MacroKind};
use stokesforge_core::NodeId;
use stokesforge_plot::{
    differing_parts, same_theme_name, GraphTheme, PlotSpec, ThemeParts, MAX_THEMES,
};

use super::AppState;
use crate::themes::{
    same_content, software_name, GraphThemeLink, ThemeGroup, ThemeItem, ThemeKey, VISIBLE_SOFTWARE,
};
use crate::tr;
use crate::user_themes::{ThemeRef, UserThemeError};

/// The links graphs have to the themes they equal, computed for one state of
/// the project and of the library.
#[derive(Debug, Default)]
pub(super) struct ThemeLinkCache {
    stamp: Option<(u64, stokesforge_session::Revision, u64)>,
    links: HashMap<NodeId, Option<ThemeKey>>,
}

/// What the file holds of a theme about to be applied.
enum FileCopy {
    /// A copy with this id already says the same thing.
    Same(NodeId),
    /// The copy is missing or differs: the file must be written first.
    Missing,
}

/// The name a software theme takes in a file: the catalogue's, except Slides
/// (the catalogue calls it Presentation).
fn software_file_name(index: usize) -> String {
    match index {
        4 => "Slides".to_string(),
        _ => crate::builtin_themes::NAMES
            .get(index)
            .map_or_else(String::new, |name| (*name).to_string()),
    }
}

impl AppState {
    // -- Questions -------------------------------------------------------------

    /// The theme `key` designates, if it still exists. A software theme is the
    /// complete one (its edit if the user made one).
    pub fn theme_by_key(&self, key: ThemeKey) -> Option<GraphTheme> {
        match key {
            ThemeKey::File(id) => self
                .snapshot
                .tree
                .project_themes()
                .iter()
                .find(|theme| theme.id == Some(id))
                .cloned(),
            ThemeKey::User(id) => self.user_themes.get(&ThemeRef::User(id)),
            ThemeKey::Software(index) => self.user_themes.software(index),
        }
    }

    /// The theme new graphs start with, if one is chosen and still exists.
    /// (Chosen in the preferences, `None` until the user sets one: the default
    /// of a fresh installation stays « no theme » for now.)
    pub fn default_theme_key(&self) -> Option<ThemeKey> {
        let (reference, _) = self.new_graph_theme()?;
        match reference {
            ThemeRef::Builtin(index) => Some(ThemeKey::Software(index)),
            ThemeRef::User(id) => Some(ThemeKey::User(id)),
            ThemeRef::Project(_) => None,
        }
    }

    /// Every theme the interface lists, by group: the file's, then the user's
    /// (library order, edited software themes after), then Light, Dark and
    /// Slides as shipped. The six other built-ins are not listed.
    pub fn theme_items(&self) -> Vec<ThemeItem> {
        let default = self.default_theme_key();
        let item =
            |key: ThemeKey, group: ThemeGroup, name: String, theme: GraphTheme, edited| ThemeItem {
                key,
                group,
                name,
                theme,
                edited,
                is_default: default == Some(key),
            };
        let mut items = Vec::new();
        for theme in self.snapshot.tree.project_themes() {
            if let Some(id) = theme.id {
                let key = ThemeKey::File(id);
                items.push(item(
                    key,
                    ThemeGroup::File,
                    theme.name.clone(),
                    theme.clone(),
                    false,
                ));
            }
        }
        for entry in self.user_themes.entries() {
            if let ThemeRef::User(id) = entry.reference {
                items.push(item(
                    ThemeKey::User(id),
                    ThemeGroup::User,
                    entry.theme.name.clone(),
                    entry.theme,
                    false,
                ));
            }
        }
        for index in VISIBLE_SOFTWARE {
            let Some(theme) = self.user_themes.software(index) else {
                continue;
            };
            let edited = self.user_themes.is_modified(index);
            let group = if edited {
                ThemeGroup::User
            } else {
                ThemeGroup::Default
            };
            let key = ThemeKey::Software(index);
            items.push(item(key, group, software_name(index), theme, edited));
        }
        // Stable: inside a group the order above holds (an edited software
        // theme follows the user's own, the shipped ones are in catalogue
        // order).
        items.sort_by_key(|item| {
            ThemeGroup::ALL
                .iter()
                .position(|group| *group == item.group)
        });
        items
    }

    /// The theme `graph` follows: the one its link names when the file holds
    /// it, else the one it equals (older graphs), else `None` (« No theme »).
    pub fn graph_theme(&self, graph: NodeId) -> Option<GraphThemeLink> {
        let spec = self.plot_spec(graph)?;
        if let Some(id) = spec.theme {
            if self
                .snapshot
                .tree
                .project_themes()
                .iter()
                .any(|theme| theme.id == Some(id))
            {
                return Some(GraphThemeLink {
                    key: ThemeKey::File(id),
                    explicit: true,
                });
            }
        }
        let cached = self
            .theme_link_cache_valid()
            .then(|| self.theme_links.links.get(&graph).copied());
        let inferred = match cached.flatten() {
            Some(known) => known,
            None => self.infer_theme(&spec),
        };
        inferred.map(|key| GraphThemeLink {
            key,
            explicit: false,
        })
    }

    /// The parts of the theme `graph` follows that the graph no longer matches
    /// (what was set by hand since). Empty without a theme, and for a graph
    /// that only equals a theme.
    pub fn graph_hand_edits(&self, graph: NodeId) -> ThemeParts {
        let (Some(spec), Some(link)) = (self.plot_spec(graph), self.graph_theme(graph)) else {
            return ThemeParts::NONE;
        };
        self.theme_by_key(link.key)
            .map_or(ThemeParts::NONE, |theme| differing_parts(&spec, &theme))
    }

    /// The themes that already bear `name` (case and outer spaces ignored),
    /// anywhere: what a save under that name would replace.
    pub fn themes_named(&self, name: &str) -> Vec<ThemeKey> {
        self.theme_items()
            .into_iter()
            .filter(|item| {
                same_theme_name(&item.name, name)
                    || matches!(item.key, ThemeKey::Software(index)
                        if same_theme_name(&software_file_name(index), name))
            })
            .map(|item| item.key)
            .collect()
    }

    fn theme_link_cache_valid(&self) -> bool {
        self.theme_links.stamp == Some(self.theme_link_stamp())
    }

    fn theme_link_stamp(&self) -> (u64, stokesforge_session::Revision, u64) {
        (
            self.snapshot.epoch,
            self.snapshot.revision,
            self.user_themes.generation(),
        )
    }

    /// The theme `spec` equals, among the file's, the user's and the three
    /// software themes, in that order.
    fn infer_theme(&self, spec: &PlotSpec) -> Option<ThemeKey> {
        self.theme_items()
            .into_iter()
            .filter(|item| !item.theme.parts.is_empty())
            .find(|item| differing_parts(spec, &item.theme).is_empty())
            .map(|item| item.key)
    }

    /// Computes the theme every graph without a valid link equals, once per
    /// state of the project and of the library; later calls with nothing
    /// changed cost a comparison. The interface calls it once a frame.
    pub fn refresh_theme_links(&mut self) {
        let stamp = self.theme_link_stamp();
        if self.theme_links.stamp == Some(stamp) {
            return;
        }
        let graphs: Vec<NodeId> = self
            .snapshot
            .tree
            .iter()
            .filter(|(_, node)| matches!(node.kind(), stokesforge_core::NodeKind::Graph { .. }))
            .map(|(id, _)| id)
            .collect();
        let links = graphs
            .into_iter()
            .filter_map(|graph| {
                let spec = self.plot_spec(graph)?;
                Some((graph, self.infer_theme(&spec)))
            })
            .collect();
        self.theme_links = ThemeLinkCache {
            stamp: Some(stamp),
            links,
        };
    }

    // -- The file copy -----------------------------------------------------------

    /// The name `theme` takes in the file.
    fn file_name_of(key: ThemeKey, theme: &GraphTheme) -> String {
        match key {
            ThemeKey::Software(index) => software_file_name(index),
            _ => theme.name.clone(),
        }
    }

    fn file_copy_of(&self, key: ThemeKey, theme: &GraphTheme) -> FileCopy {
        if let ThemeKey::File(id) = key {
            return FileCopy::Same(id);
        }
        let name = Self::file_name_of(key, theme);
        let found = self
            .snapshot
            .tree
            .project_themes()
            .iter()
            .find(|held| same_theme_name(&held.name, &name));
        match found {
            Some(held) if same_content(held, theme) => {
                held.id.map_or(FileCopy::Missing, FileCopy::Same)
            }
            _ => FileCopy::Missing,
        }
    }

    /// Makes the file hold `theme` under the name of `key`, and returns the
    /// id of the copy: nothing is written when the file already says the same;
    /// a copy of that name that differs is replaced (same id); otherwise it is
    /// added. One `SetProjectThemes`, joined to whatever macro is open.
    fn ensure_theme_in_file(&mut self, key: ThemeKey, theme: &GraphTheme) -> Option<NodeId> {
        if let FileCopy::Same(id) = self.file_copy_of(key, theme) {
            return Some(id);
        }
        let name = Self::file_name_of(key, theme);
        let mut copy = theme.clone();
        copy.name = name.clone();
        let mut themes = self.snapshot.tree.project_themes().to_vec();
        match themes
            .iter()
            .position(|held| same_theme_name(&held.name, &name))
        {
            Some(position) => {
                copy.id = themes[position].id;
                themes[position] = copy;
            }
            None => {
                if themes.len() >= MAX_THEMES {
                    self.fail(crate::errors::theme::error_message(&UserThemeError::Full));
                    return None;
                }
                copy.id = None;
                themes.push(copy);
            }
        }
        self.execute(Command::SetProjectThemes { themes });
        self.refresh();
        self.snapshot
            .tree
            .project_themes()
            .iter()
            .find(|held| same_theme_name(&held.name, &name))
            .and_then(|held| held.id)
    }

    // -- Apply ---------------------------------------------------------------------

    /// The spec of `graph` once `theme` is applied (its parts, the link to
    /// `id`).
    fn themed_graph(&self, current: &PlotSpec, theme: &GraphTheme, id: NodeId) -> PlotSpec {
        let mut next =
            crate::theme_apply::themed_spec_parts(&self.snapshot.tree, current, theme, theme.parts);
        next.theme = Some(id);
        next
    }

    /// Applies the theme `key` to `graphs` as **one** history step: the copy
    /// into the file once, then one `SetPlotSpec` per graph that changes (its
    /// values and its link). Nothing is written when nothing changes.
    pub(super) fn apply_theme_to_graphs(&mut self, key: ThemeKey, graphs: &[NodeId]) {
        let Some(theme) = self.theme_by_key(key) else {
            self.fail(crate::errors::theme::error_message(
                &UserThemeError::Unknown,
            ));
            return;
        };
        let graphs = self.graphs_among(graphs);
        if graphs.is_empty() {
            return;
        }
        if let FileCopy::Same(id) = self.file_copy_of(key, &theme) {
            let nothing = graphs.iter().all(|graph| {
                self.plot_spec(*graph)
                    .is_none_or(|current| self.themed_graph(&current, &theme, id) == current)
            });
            if nothing {
                return;
            }
        }
        if let Err(err) = self.handle.begin_macro(MacroKind::ApplyTheme) {
            self.fail(tr!(
                "error-theme-undo-group",
                cause = crate::errors::session::error_message(&err)
            ));
            return;
        }
        let Some(id) = self.ensure_theme_in_file(key, &theme) else {
            let _ = self.handle.abort_macro();
            self.refresh();
            return;
        };
        for graph in graphs {
            let Some(current) = self.plot_spec(graph) else {
                continue;
            };
            let spec = self.themed_graph(&current, &theme, id);
            if spec != current {
                self.execute(Command::SetPlotSpec { graph, spec });
            }
        }
        self.end_grouped_macro();
        self.after_theme_use(key, &theme);
    }

    fn after_theme_use(&mut self, key: ThemeKey, theme: &GraphTheme) {
        let reference = match key {
            ThemeKey::Software(index) => Some(ThemeRef::Builtin(index)),
            ThemeKey::User(id) => Some(ThemeRef::User(id)),
            ThemeKey::File(_) => Some(ThemeRef::project(&theme.name)),
        };
        if let Some(reference) = reference {
            match self.record_theme_use(&reference) {
                Ok(()) | Err(UserThemeError::ReadOnly) => {}
                Err(err) => self.warn(crate::errors::theme::error_message(&err)),
            }
        }
        self.notice(tr!("status-theme-applied", name = theme.name.clone()));
    }

    /// Applies the theme `key` into the draft of Graph Properties on `graph`:
    /// the file copy joins the window's macro and the spec is the draft's, so
    /// OK keeps both and Cancel takes both back (invariant 1).
    pub(super) fn apply_theme_into_draft_by_key(&mut self, key: ThemeKey, graph: NodeId) {
        let (Some(theme), Some(current)) = (self.theme_by_key(key), self.spec_for_theme(graph))
        else {
            return;
        };
        let Some(id) = self.ensure_theme_in_file(key, &theme) else {
            return;
        };
        let next = self.themed_graph(&current, &theme, id);
        if let Some(edit) = self.plot_edit.as_mut().filter(|edit| edit.graph == graph) {
            edit.spec = next;
            self.commit_plot_edit();
        }
        self.after_theme_use(key, &theme);
    }

    /// Sets the link of `graph` to the file theme `id`, leaving its values
    /// alone: in the draft when Graph Properties is editing it, else one
    /// `SetPlotSpec`.
    fn link_graph(&mut self, graph: NodeId, id: NodeId) {
        if let Some(edit) = self.plot_edit.as_mut().filter(|edit| edit.graph == graph) {
            edit.spec.theme = Some(id);
            self.commit_plot_edit();
        } else if let Some(mut spec) = self.plot_spec(graph) {
            if spec.theme != Some(id) {
                spec.theme = Some(id);
                self.execute(Command::SetPlotSpec { graph, spec });
            }
        }
    }

    // -- A new graph -----------------------------------------------------------------

    /// Creates a graph with the defaults of a new graph, in **one** history
    /// step: the legend text and axis titles of the preferences, and, if the
    /// user chose a default theme, its parts, its copy in the file and the
    /// link. `spec` is the graph as the caller built it (no defaults yet).
    pub(super) fn add_graph_with_defaults(&mut self, parent: NodeId, spec: PlotSpec) {
        let themed = self
            .default_theme_key()
            .and_then(|key| Some((key, self.theme_by_key(key)?)));
        let Some((key, theme)) = themed else {
            let spec = self.with_new_graph_defaults(spec, false);
            self.execute(Command::AddGraph {
                parent,
                name: None,
                spec,
            });
            return;
        };
        if let Err(err) = self.handle.begin_macro(MacroKind::ApplyTheme) {
            self.fail(tr!(
                "error-theme-undo-group",
                cause = crate::errors::session::error_message(&err)
            ));
            return;
        }
        let Some(id) = self.ensure_theme_in_file(key, &theme) else {
            let _ = self.handle.abort_macro();
            self.refresh();
            return;
        };
        let themed = self.themed_graph(&spec, &theme, id);
        let spec = self.with_new_graph_defaults(themed, true);
        self.execute(Command::AddGraph {
            parent,
            name: None,
            spec,
        });
        self.end_grouped_macro();
    }

    // -- Save, rename, delete, restore, default ----------------------------------

    /// Save `graph` as the theme `name`, with the ticked `parts` (#635). The
    /// graph's automatic ink is written as **forced** colours, so the theme
    /// reads the same on any background. A name that no theme bears makes a
    /// new User theme; a name that does replaces **only the ticked parts** of
    /// each theme of that name (the file's, the user's, a software theme, which
    /// then becomes an edited one under User). The graph then follows the
    /// result, through a copy in the file: the file part is one history step.
    pub(super) fn save_graph_as_theme(&mut self, graph: NodeId, name: &str, parts: ThemeParts) {
        let name = name.trim().to_string();
        if name.is_empty() {
            self.fail(crate::errors::theme::error_message(
                &UserThemeError::EmptyName,
            ));
            return;
        }
        if parts.is_empty() {
            self.fail(tr!("error-theme-no-part"));
            return;
        }
        let Some(mut spec) = self.spec_for_theme(graph) else {
            return;
        };
        spec.force_automatic_ink();
        let captured = GraphTheme::capture_with_parts(name.clone(), &spec, parts);
        let named = self.themes_named(&name);
        let merge = |held: &GraphTheme| {
            let mut style = held.style.clone();
            style.copy_theme_parts(&captured, parts);
            GraphTheme {
                name: held.name.clone(),
                style,
                colors_only: false,
                parts: held.parts.union(parts),
                id: held.id,
            }
        };
        // The library first (not undoable), remembering the theme the graph
        // will follow.
        let mut result: Option<(ThemeKey, GraphTheme)> = None;
        for key in &named {
            let Some(held) = self.theme_by_key(*key) else {
                continue;
            };
            let merged = merge(&held);
            let stored = match key {
                ThemeKey::User(id) => self.user_themes.replace_theme(*id, merged.clone()),
                ThemeKey::Software(index) => self.user_themes.set_software(*index, merged.clone()),
                ThemeKey::File(_) => Ok(()),
            };
            if let Err(err) = stored {
                self.fail(crate::errors::theme::error_message(&err));
                return;
            }
            if result.is_none() || !matches!(key, ThemeKey::File(_)) {
                result = Some((*key, merged));
            }
        }
        if named.is_empty() {
            match self.user_themes.add_theme(captured.clone()) {
                Ok(id) => result = Some((ThemeKey::User(id), captured.clone())),
                Err(err) => {
                    self.fail(crate::errors::theme::error_message(&err));
                    return;
                }
            }
        }
        let Some((key, theme)) = result else {
            return;
        };
        // The file part: one step.
        if let Err(err) = self.handle.begin_macro(MacroKind::ApplyTheme) {
            self.fail(tr!(
                "error-theme-undo-group",
                cause = crate::errors::session::error_message(&err)
            ));
            return;
        }
        // The file copy of a theme from the library follows it; a file-only
        // theme was merged above.
        let id = match key {
            ThemeKey::File(id) => {
                let mut themes = self.snapshot.tree.project_themes().to_vec();
                if let Some(held) = themes.iter_mut().find(|held| held.id == Some(id)) {
                    *held = theme.clone();
                }
                self.execute(Command::SetProjectThemes { themes });
                Some(id)
            }
            _ => self.ensure_theme_in_file(key, &theme),
        };
        if let Some(id) = id {
            self.link_graph(graph, id);
        }
        self.end_grouped_macro();
        self.notice(tr!("status-theme-saved", name = name));
    }

    /// Renames the theme `key`. A software theme keeps its name.
    pub(super) fn rename_theme_by_key(&mut self, key: ThemeKey, name: &str) {
        let name = name.trim().to_string();
        let result = match key {
            ThemeKey::Software(_) => Err(UserThemeError::Software),
            ThemeKey::User(id) => self.user_themes.rename(id, &name),
            ThemeKey::File(id) => {
                let mut themes = self.snapshot.tree.project_themes().to_vec();
                if name.is_empty() {
                    Err(UserThemeError::EmptyName)
                } else if themes
                    .iter()
                    .any(|held| held.id != Some(id) && same_theme_name(&held.name, &name))
                {
                    Err(UserThemeError::DuplicateName)
                } else if let Some(held) = themes.iter_mut().find(|held| held.id == Some(id)) {
                    held.name = name.clone();
                    self.execute(Command::SetProjectThemes { themes });
                    Ok(())
                } else {
                    Err(UserThemeError::Unknown)
                }
            }
        };
        match result {
            Ok(()) => self.notice(tr!("status-theme-renamed", name = name)),
            Err(err) => self.fail(crate::errors::theme::error_message(&err)),
        }
    }

    /// Deletes the theme `key`: a file theme (the graphs that followed it read
    /// « No theme »), a user theme, or the edit of a software theme (which is
    /// Restore original). An untouched software theme cannot be deleted.
    pub(super) fn delete_theme_by_key(&mut self, key: ThemeKey) {
        let name = self.theme_by_key(key).map(|theme| theme.name);
        let result = match key {
            ThemeKey::Software(index) if self.user_themes.is_modified(index) => {
                return self.restore_original_theme(index);
            }
            ThemeKey::Software(_) => Err(UserThemeError::Software),
            ThemeKey::User(id) => self.user_themes.delete(id),
            ThemeKey::File(id) => {
                let mut themes = self.snapshot.tree.project_themes().to_vec();
                let before = themes.len();
                themes.retain(|held| held.id != Some(id));
                if themes.len() == before {
                    Err(UserThemeError::Unknown)
                } else {
                    self.execute(Command::SetProjectThemes { themes });
                    Ok(())
                }
            }
        };
        match result {
            Ok(()) => {
                if let Some(name) = name {
                    self.notice(tr!("status-theme-deleted", name = name));
                }
            }
            Err(err) => self.fail(crate::errors::theme::error_message(&err)),
        }
    }

    /// Restore original: the software theme `index` gets its shipped value
    /// back, and the file copy of that name (if any) too, so the graphs that
    /// follow it follow the original again. The links stay.
    pub(super) fn restore_original_theme(&mut self, index: usize) {
        if let Err(err) = self.user_themes.reset_builtin(index) {
            self.fail(crate::errors::theme::error_message(&err));
            return;
        }
        let Some(original) = self.user_themes.software(index) else {
            return;
        };
        let key = ThemeKey::Software(index);
        let name = software_file_name(index);
        let held = self
            .snapshot
            .tree
            .project_themes()
            .iter()
            .any(|theme| same_theme_name(&theme.name, &name));
        if held {
            self.ensure_theme_in_file(key, &original);
        }
        self.notice(tr!("status-theme-reset", name = name));
    }

    /// Chooses the theme new graphs start with (`None`: no theme). Only a
    /// software or a user theme can be it.
    pub(super) fn set_default_theme_by_key(&mut self, key: Option<ThemeKey>) {
        let reference = match key {
            None => None,
            Some(ThemeKey::Software(index)) => Some(ThemeRef::Builtin(index)),
            Some(ThemeKey::User(id)) => Some(ThemeRef::User(id)),
            Some(ThemeKey::File(_)) => {
                self.fail(tr!("error-theme-file-default"));
                return;
            }
        };
        let name = key.and_then(|key| self.theme_by_key(key)).map(|t| t.name);
        match self.set_new_graph_theme(reference) {
            Ok(()) => match name {
                Some(name) => self.notice(tr!("status-theme-default-set", name = name)),
                None => self.notice(tr!("status-theme-default-cleared")),
            },
            Err(err) => self.fail(crate::errors::io::error_message(&err)),
        }
    }
}
