//! The graph-theme gestures of the state, on **parts** (#635): apply a theme
//! to graphs, apply it into the Graph Properties draft, save a graph as a
//! theme, rename, delete, choose the default theme of new graphs, and
//! the questions the interface asks (the groups, the theme a graph follows,
//! the hand edits). The data and texts are in [`crate::themes`].
//!
//! # What a gesture does to the file
//!
//! The file always carries the whole theme of every theme used in it: applying
//! a theme from the library (User or Default) first **copies it into the
//! file** (`Command::SetProjectThemes`), once, then writes each graph
//! (`Command::SetPlotSpec`) with its link to the copy. All of it is one
//! `MacroKind::ApplyTheme` history step. A copy carries the **origin** of the
//! theme it was made from (Default, User, or File for one made in the file):
//! a copy of the same origin and name with the same content is reused, one of
//! the same origin and name that differs is replaced (its id stays, so the
//! graphs that follow it keep their link), and a copy of another origin is
//! never touched: applying the Default "Light" does not change the graphs that
//! follow the user's own "Light" (#649).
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
    differing_parts, same_theme_name, GraphTheme, PlotSpec, ThemeOrigin, ThemeParts, MAX_THEMES,
};

use super::AppState;
use crate::themes::{
    default_save_parts, part_changes, part_same, same_content, software_name, variant_look_name,
    variant_name, GraphThemeLink, RenameThemeWindow, SaveSummary, SaveThemeWindow, ThemeGroup,
    ThemeItem, ThemeKey, ThemeWindow,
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

/// One variant (#635): the current look of some graphs, listed as a theme of
/// the file until a gesture makes it one.
#[derive(Debug, Clone)]
pub(super) struct Variant {
    /// Fingerprint of the look (what the key names).
    pub(super) fingerprint: u64,
    /// Its name, kept for as long as the variant exists.
    pub(super) name: String,
    /// The theme it is: the base theme's values with the graph's own on top.
    pub(super) theme: GraphTheme,
    /// The graphs that have this look.
    pub(super) graphs: Vec<NodeId>,
}

/// What the file holds of a theme about to be applied.
enum FileCopy {
    /// A copy with this id already says the same thing.
    Same(NodeId),
    /// The copy is missing or differs: the file must be written first.
    Missing,
}

/// The name a software theme takes in a file: the catalogue's English one.
fn software_file_name(index: usize) -> String {
    crate::builtin_themes::NAMES
        .get(index)
        .map_or_else(String::new, |name| (*name).to_string())
}

impl AppState {
    // -- Questions -------------------------------------------------------------

    /// The theme `key` designates, if it still exists. A software theme is the
    /// complete original of the catalogue (it never changes, #649).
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
            ThemeKey::Variant(fingerprint) => self
                .variants
                .iter()
                .find(|variant| variant.fingerprint == fingerprint)
                .map(|variant| variant.theme.clone()),
        }
    }

    /// The variant `graph` has, if its look differs from the theme it follows
    /// (or it follows none). Read from the table [`AppState::sync_variants`]
    /// keeps.
    pub fn graph_variant(&self, graph: NodeId) -> Option<ThemeKey> {
        self.variants
            .iter()
            .find(|variant| variant.graphs.contains(&graph))
            .map(|variant| ThemeKey::Variant(variant.fingerprint))
    }

    /// Recomputes the variants of the file when the project changed since the
    /// last time (the names of those that remain are kept). Called after each
    /// action while a theme window is open, and when one opens.
    pub fn sync_variants(&mut self) {
        let stamp = (self.snapshot.epoch, self.snapshot.revision);
        if self.variant_stamp == Some(stamp) {
            return;
        }
        self.variant_stamp = Some(stamp);
        self.variants = self.compute_variants();
    }

    fn compute_variants(&self) -> Vec<Variant> {
        use std::hash::{Hash, Hasher};
        let mut found: Vec<Variant> = Vec::new();
        let mut taken: Vec<String> = self
            .snapshot
            .tree
            .project_themes()
            .iter()
            .map(|theme| theme.name.clone())
            .collect();
        for (graph, graph_name) in self.graphs() {
            let Some(spec) = self.plot_spec(graph) else {
                continue;
            };
            let link = self.graph_theme(graph).filter(|link| link.explicit);
            let base = link.and_then(|link| match link.key {
                ThemeKey::File(id) => self.theme_by_key(link.key).map(|theme| (id, theme)),
                _ => None,
            });
            let (parts, base_style, base_name, base_id) = match &base {
                Some((id, theme)) => {
                    let edits = differing_parts(&spec, theme);
                    if edits.is_empty() {
                        continue;
                    }
                    (
                        theme.parts.union(edits),
                        Some(theme.style.clone()),
                        Some(theme.name.clone()),
                        id.raw(),
                    )
                }
                None => {
                    // A graph that equals a theme has no variant.
                    if self.graph_theme(graph).is_some() {
                        continue;
                    }
                    (ThemeParts::SOFTWARE, None, None, 0)
                }
            };
            let mut forced = spec.clone();
            if let Some(current) = self.plot_spec(graph) {
                crate::frame_sizes::fix_from(&self.snapshot.tree, &current, &mut forced);
            }
            forced.force_automatic_ink();
            let captured = GraphTheme::capture_with_parts(String::new(), &forced, parts);
            let mut style = base_style.unwrap_or_else(|| captured.style.clone());
            style.copy_theme_parts(&captured, parts);
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            (base_id, parts.bits(), format!("{style:?}")).hash(&mut hasher);
            let fingerprint = hasher.finish();
            if let Some(known) = found.iter_mut().find(|v| v.fingerprint == fingerprint) {
                known.graphs.push(graph);
                continue;
            }
            // The name: kept from the table while the look exists, else the
            // next free « <Theme> N », or « <Graph> look ».
            let name = self
                .variants
                .iter()
                .find(|variant| variant.fingerprint == fingerprint)
                .map(|variant| variant.name.clone())
                .unwrap_or_else(|| {
                    let mut number = 2;
                    loop {
                        let candidate = match &base_name {
                            Some(theme) => variant_name(theme, number),
                            None if number == 2 => variant_look_name(&graph_name),
                            None => variant_name(&variant_look_name(&graph_name), number),
                        };
                        let used = |name: &String| same_theme_name(name, &candidate);
                        if !taken.iter().any(used) && !self.variants.iter().any(|v| used(&v.name)) {
                            break candidate;
                        }
                        number += 1;
                    }
                });
            taken.push(name.clone());
            found.push(Variant {
                fingerprint,
                name: name.clone(),
                theme: GraphTheme {
                    name,
                    style,
                    parts,
                    id: None,
                    origin: ThemeOrigin::File,
                },
                graphs: vec![graph],
            });
        }
        found
    }

    /// The theme new graphs start with: the one the user chose (Set as
    /// Default), Work while none is chosen or the chosen one is gone. Scripts
    /// never use it.
    pub fn default_theme_key(&self) -> Option<ThemeKey> {
        let chosen = self
            .new_graph_theme()
            .and_then(|(reference, _)| match reference {
                ThemeRef::Builtin(index) => Some(ThemeKey::Software(index)),
                ThemeRef::User(id) => Some(ThemeKey::User(id)),
                ThemeRef::Project(_) => None,
            });
        chosen.or(Some(ThemeKey::Software(crate::builtin_themes::WORK)))
    }

    /// The origin a theme designated by `key` has in a file (#649): a software
    /// theme is Default, a user theme User, a copy its own origin, a variant
    /// File.
    pub(super) fn origin_of_key(&self, key: ThemeKey) -> ThemeOrigin {
        match key {
            ThemeKey::Software(_) => ThemeOrigin::Default,
            ThemeKey::User(_) => ThemeOrigin::User,
            ThemeKey::File(id) => self
                .snapshot
                .tree
                .project_themes()
                .iter()
                .find(|theme| theme.id == Some(id))
                .map_or(ThemeOrigin::File, |theme| theme.origin),
            ThemeKey::Variant(_) => ThemeOrigin::File,
        }
    }

    /// Every theme the interface lists, by group: the file's, then the user's
    /// (library order), then the software themes, which never change (Work,
    /// Light, Dark, Article, Slides, Slides Dark: [`crate::builtin_themes::DISPLAY_ORDER`]).
    /// A theme of the file whose name another copy of the file bears too says
    /// its origin ([`ThemeItem::origin`]).
    pub fn theme_items(&self) -> Vec<ThemeItem> {
        let default = self.default_theme_key();
        let default_theme = default.and_then(|key| self.theme_by_key(key));
        let default_origin = default.map(|key| self.origin_of_key(key));
        let item = |key: ThemeKey, group: ThemeGroup, name: String, theme: GraphTheme| ThemeItem {
            key,
            group,
            name,
            theme,
            origin: None,
            is_default: default == Some(key),
        };
        let mut items = Vec::new();
        let held = self.snapshot.tree.project_themes();
        for theme in held {
            if let Some(id) = theme.id {
                let key = ThemeKey::File(id);
                let mut listed = item(key, ThemeGroup::File, theme.name.clone(), theme.clone());
                // The copy of the default theme in the file is the default too.
                listed.is_default = default_theme.as_ref().is_some_and(|chosen| {
                    default_origin == Some(theme.origin)
                        && same_theme_name(&chosen.name, &theme.name)
                        && same_content(chosen, theme)
                });
                let shared = held
                    .iter()
                    .any(|other| other.id != theme.id && same_theme_name(&other.name, &theme.name));
                listed.origin = shared.then_some(theme.origin);
                items.push(listed);
            }
        }
        for variant in &self.variants {
            items.push(item(
                ThemeKey::Variant(variant.fingerprint),
                ThemeGroup::File,
                variant.name.clone(),
                variant.theme.clone(),
            ));
        }
        for entry in self.user_themes.entries() {
            if let ThemeRef::User(id) = entry.reference {
                items.push(item(
                    ThemeKey::User(id),
                    ThemeGroup::User,
                    entry.theme.name.clone(),
                    entry.theme,
                ));
            }
        }
        for index in crate::builtin_themes::DISPLAY_ORDER {
            let Some(theme) = self.user_themes.software(index) else {
                continue;
            };
            items.push(item(
                ThemeKey::Software(index),
                ThemeGroup::Default,
                software_name(index),
                theme,
            ));
        }
        // Stable: inside a group the order above holds.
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
    /// anywhere, the software ones included.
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

    /// What a save under `name` replaces (#649): the user's theme of that name
    /// and nothing else of the library or, when there is none, the file's own
    /// copies that bear it (origin File). A Default theme is never in it: a name
    /// only a Default theme holds makes a new User theme, and so does a name only
    /// a copy of a user theme the library no longer holds (deleted, or from
    /// another machine) bears.
    pub fn replaced_by_save(&self, name: &str) -> Vec<ThemeKey> {
        let named = self.themes_named(name);
        let user: Vec<ThemeKey> = named
            .iter()
            .copied()
            .filter(|key| matches!(key, ThemeKey::User(_)))
            .collect();
        if !user.is_empty() {
            return user;
        }
        named
            .into_iter()
            .filter(|key| {
                matches!(key, ThemeKey::File(_) | ThemeKey::Variant(_))
                    && self.origin_of_key(*key) == ThemeOrigin::File
            })
            .collect()
    }

    /// True when a Default theme bears `name`: a save under it leaves that
    /// theme as it is.
    pub fn names_a_default_theme(&self, name: &str) -> bool {
        self.themes_named(name)
            .iter()
            .any(|key| matches!(key, ThemeKey::Software(_)))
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
            .filter(|item| !matches!(item.key, ThemeKey::Variant(_)))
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

    /// The copy of the file that stands for `key`: by id for a theme of the
    /// file, else the one of the same origin and name (#649).
    fn held_copy_of(&self, key: ThemeKey, origin: ThemeOrigin, name: &str) -> Option<&GraphTheme> {
        self.snapshot
            .tree
            .project_themes()
            .iter()
            .find(|held| match key {
                ThemeKey::File(id) if id.raw() != 0 => held.id == Some(id),
                _ => held.origin == origin && same_theme_name(&held.name, name),
            })
    }

    fn file_copy_of(&self, key: ThemeKey, origin: ThemeOrigin, theme: &GraphTheme) -> FileCopy {
        let name = Self::file_name_of(key, theme);
        match self.held_copy_of(key, origin, &name) {
            Some(held) if same_content(held, theme) => {
                held.id.map_or(FileCopy::Missing, FileCopy::Same)
            }
            _ => FileCopy::Missing,
        }
    }

    /// Makes the file hold `theme` under the name of `key` and the origin of
    /// its source, and returns the id of the copy: nothing is written when the
    /// file already says the same; a copy of that origin and name that differs
    /// is replaced (same id); otherwise it is added. One `SetProjectThemes`,
    /// joined to whatever macro is open.
    fn ensure_theme_in_file(&mut self, key: ThemeKey, theme: &GraphTheme) -> Option<NodeId> {
        let origin = self.origin_of_key(key);
        self.ensure_theme_in_file_as(key, origin, theme)
    }

    /// [`AppState::ensure_theme_in_file`] with the origin given (a save whose
    /// library was refused writes the copy of the user's theme all the same).
    fn ensure_theme_in_file_as(
        &mut self,
        key: ThemeKey,
        origin: ThemeOrigin,
        theme: &GraphTheme,
    ) -> Option<NodeId> {
        if let FileCopy::Same(id) = self.file_copy_of(key, origin, theme) {
            return Some(id);
        }
        let name = Self::file_name_of(key, theme);
        let mut copy = theme.clone();
        copy.name = name.clone();
        copy.origin = origin;
        let mut themes = self.snapshot.tree.project_themes().to_vec();
        let position = themes.iter().position(|held| match key {
            ThemeKey::File(id) if id.raw() != 0 => held.id == Some(id),
            _ => held.origin == origin && same_theme_name(&held.name, &name),
        });
        match position {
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
            .find(|held| held.origin == origin && same_theme_name(&held.name, &name))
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
        if let ThemeKey::Variant(fingerprint) = key {
            // A variant is the current look of its own graphs: applying it to
            // them changes nothing. Applied to another graph it becomes a
            // theme of the file, in the same step.
            let own = self.variant_graphs(fingerprint);
            if graphs.iter().all(|graph| own.contains(graph)) {
                return;
            }
            let targets = graphs.to_vec();
            self.with_materialised(key, move |state, file| {
                state.apply_theme_to_graphs(file, &targets);
            });
            return;
        }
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
        if let FileCopy::Same(id) = self.file_copy_of(key, self.origin_of_key(key), &theme) {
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

    fn variant_graphs(&self, fingerprint: u64) -> Vec<NodeId> {
        self.variants
            .iter()
            .find(|variant| variant.fingerprint == fingerprint)
            .map(|variant| variant.graphs.clone())
            .unwrap_or_default()
    }

    /// Runs `op` on the theme a gesture means: `key` itself, or, for a variant,
    /// the theme of the file it becomes **in the same history step** (a copy of
    /// its look in the file, its graphs now following it).
    fn with_materialised(&mut self, key: ThemeKey, op: impl FnOnce(&mut Self, ThemeKey)) {
        let ThemeKey::Variant(fingerprint) = key else {
            return op(self, key);
        };
        let Some(variant) = self
            .variants
            .iter()
            .find(|variant| variant.fingerprint == fingerprint)
            .cloned()
        else {
            self.fail(crate::errors::theme::error_message(
                &UserThemeError::Unknown,
            ));
            return;
        };
        if let Err(err) = self.handle.begin_macro(MacroKind::ApplyTheme) {
            self.fail(tr!(
                "error-theme-undo-group",
                cause = crate::errors::session::error_message(&err)
            ));
            return;
        }
        let mut themes = self.snapshot.tree.project_themes().to_vec();
        themes.push(variant.theme.clone());
        self.execute(Command::SetProjectThemes { themes });
        self.refresh();
        let id = self
            .snapshot
            .tree
            .project_themes()
            .iter()
            .find(|held| same_theme_name(&held.name, &variant.theme.name))
            .and_then(|held| held.id);
        let Some(id) = id else {
            let _ = self.handle.abort_macro();
            self.refresh();
            return;
        };
        for graph in &variant.graphs {
            if let Some(mut spec) = self.plot_spec(*graph) {
                spec.theme = Some(id);
                self.execute(Command::SetPlotSpec {
                    graph: *graph,
                    spec,
                });
            }
        }
        op(self, ThemeKey::File(id));
        self.end_grouped_macro();
    }

    fn after_theme_use(&mut self, key: ThemeKey, theme: &GraphTheme) {
        let reference = match key {
            ThemeKey::Software(index) => Some(ThemeRef::Builtin(index)),
            ThemeKey::User(id) => Some(ThemeRef::User(id)),
            ThemeKey::File(_) => Some(ThemeRef::project(&theme.name)),
            ThemeKey::Variant(_) => None,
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
        if let ThemeKey::Variant(fingerprint) = key {
            if self.variant_graphs(fingerprint).contains(&graph) {
                // The graph's own look: nothing to apply.
                return;
            }
            self.with_materialised(key, move |state, file| {
                state.apply_theme_into_draft_by_key(file, graph);
            });
            return;
        }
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
        // One command: the graph, the copy of the theme in the file and the link
        // are one history entry, and nothing waits for a running recalculation.
        let mut copy = theme.clone();
        copy.name = Self::file_name_of(key, &theme);
        copy.origin = self.origin_of_key(key);
        let mut themed =
            crate::theme_apply::themed_spec_parts(&self.snapshot.tree, &spec, &theme, theme.parts);
        // The preferences of a new graph win over the theme where they meet.
        themed.decimal_comma = spec.decimal_comma;
        let spec = self.with_new_graph_defaults(themed, true);
        self.execute(Command::AddGraphThemed {
            parent,
            name: None,
            spec,
            theme: Box::new(copy),
        });
    }

    // -- Save, rename, delete, default ----------------------------------

    /// Save `graph` as the theme `name`, with the ticked `parts` (#635). The
    /// graph's automatic ink is written as **forced** colours, so the theme
    /// reads the same on any background. Default themes never change (#649):
    /// a name that only a Default theme bears makes a **new User theme** of
    /// that name holding the ticked parts of the graph; a name the user's own
    /// theme (or a theme made in the file) bears replaces **only the ticked
    /// parts** of that theme and of its copy in the file. The graph then
    /// follows the result, through a copy in the file: the file part is one
    /// history step.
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
        // Saving over a variant makes it a theme of the file first.
        if let Some(variant) = self
            .themes_named(&name)
            .into_iter()
            .find(|key| matches!(key, ThemeKey::Variant(_)))
        {
            let name = name.clone();
            self.with_materialised(variant, move |state, _| {
                state.save_graph_as_theme(graph, &name, parts);
            });
            return;
        }
        let Some(mut spec) = self.spec_for_theme(graph) else {
            return;
        };
        // The frames the command will write for a graph of an older file
        // (`fix_from`) are part of what the theme keeps, so the graph that
        // follows it afterwards matches it.
        if let Some(current) = self.plot_spec(graph) {
            crate::frame_sizes::fix_from(&self.snapshot.tree, &current, &mut spec);
        }
        spec.force_automatic_ink();
        let captured = GraphTheme::capture_with_parts(name.clone(), &spec, parts);
        let named = self.replaced_by_save(&name);
        let merge = |held: &GraphTheme| {
            let mut style = held.style.clone();
            style.copy_theme_parts(&captured, parts);
            GraphTheme {
                name: held.name.clone(),
                style,
                parts: held.parts.union(parts),
                id: held.id,
                origin: held.origin,
            }
        };
        // The library first (not undoable), remembering the theme the graph
        // will follow. A library that cannot be written (read-only) does not
        // stop the save: the theme goes to the file alone and the status says so.
        let mut result: Option<(ThemeKey, ThemeOrigin, GraphTheme)> = None;
        let mut library_refused = false;
        for key in &named {
            let Some(held) = self.theme_by_key(*key) else {
                continue;
            };
            let merged = merge(&held);
            let stored = match key {
                ThemeKey::User(id) => self.user_themes.replace_theme(*id, merged.clone()),
                ThemeKey::File(_) | ThemeKey::Variant(_) | ThemeKey::Software(_) => Ok(()),
            };
            let origin = self.origin_of_key(*key);
            match stored {
                Ok(()) => {}
                Err(UserThemeError::ReadOnly) => {
                    library_refused = true;
                    // The file copy of that name still takes the merge.
                    result = result.or(Some((ThemeKey::File(NodeId::from_raw(0)), origin, merged)));
                    continue;
                }
                Err(err) => {
                    self.fail(crate::errors::theme::error_message(&err));
                    return;
                }
            }
            if result.is_none() || !matches!(key, ThemeKey::File(_)) {
                result = Some((*key, origin, merged));
            }
        }
        if named.is_empty() {
            match self.user_themes.add_theme(captured.clone()) {
                Ok(id) => {
                    result = Some((ThemeKey::User(id), ThemeOrigin::User, captured.clone()));
                }
                Err(UserThemeError::ReadOnly) => {
                    library_refused = true;
                    result = Some((
                        ThemeKey::File(NodeId::from_raw(0)),
                        ThemeOrigin::File,
                        captured.clone(),
                    ));
                }
                Err(err) => {
                    self.fail(crate::errors::theme::error_message(&err));
                    return;
                }
            }
        }
        let Some((key, origin, theme)) = result else {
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
        // The copy of the file that stands for the saved theme (the user's own
        // of that name, or the one made in the file) is replaced, or added.
        if let Some(id) = self.ensure_theme_in_file_as(key, origin, &theme) {
            self.link_graph(graph, id);
        }
        self.end_grouped_macro();
        self.notice(tr!("status-theme-saved", name = name));
        if library_refused {
            self.warn(tr!("status-theme-library-read-only"));
        }
        self.save_theme_window = None;
    }

    /// Renames the theme `key`. A software theme keeps its name.
    pub(super) fn rename_theme_by_key(&mut self, key: ThemeKey, name: &str) {
        let name = name.trim().to_string();
        if matches!(key, ThemeKey::Variant(_)) {
            self.with_materialised(key, move |state, file| {
                state.rename_theme_by_key(file, &name);
            });
            return;
        }
        let result = match key {
            ThemeKey::Variant(_) => Err(UserThemeError::Unknown),
            ThemeKey::Software(_) => Err(UserThemeError::Software),
            ThemeKey::User(id) => self.user_themes.rename(id, &name),
            ThemeKey::File(id) => {
                let mut themes = self.snapshot.tree.project_themes().to_vec();
                if name.is_empty() {
                    Err(UserThemeError::EmptyName)
                } else if themes.iter().any(|held| {
                    // A renamed copy is a copy of the file's own (#649).
                    held.id != Some(id)
                        && held.origin == ThemeOrigin::File
                        && same_theme_name(&held.name, &name)
                }) {
                    Err(UserThemeError::DuplicateName)
                } else if let Some(held) = themes.iter_mut().find(|held| held.id == Some(id)) {
                    held.name = name.clone();
                    held.origin = ThemeOrigin::File;
                    self.execute(Command::SetProjectThemes { themes });
                    Ok(())
                } else {
                    Err(UserThemeError::Unknown)
                }
            }
        };
        match result {
            Ok(()) => {
                self.rename_theme_window = None;
                self.notice(tr!("status-theme-renamed", name = name));
            }
            Err(err) => self.fail(crate::errors::theme::error_message(&err)),
        }
    }

    /// Deletes the theme `key`: a file theme (the graphs that followed it read
    /// « No theme ») or a user theme (the user's own "Light" goes like any
    /// other; the Default one stays). A software theme cannot be deleted.
    pub(super) fn delete_theme_by_key(&mut self, key: ThemeKey) {
        let name = self.theme_by_key(key).map(|theme| theme.name);
        let result = match key {
            ThemeKey::Variant(_) => {
                self.fail(tr!("themes-delete-variant"));
                return;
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
                if self.theme_selection == Some(key) {
                    self.theme_selection = None;
                }
                if let Some(window) = self.theme_window.as_mut() {
                    if window.selected == key {
                        window.selected = ThemeKey::Software(crate::builtin_themes::WORK);
                    }
                }
                if let Some(name) = name {
                    self.notice(tr!("status-theme-deleted", name = name));
                }
            }
            Err(err) => self.fail(crate::errors::theme::error_message(&err)),
        }
    }

    /// Chooses the theme new graphs start with (`None`: back to Work). A theme
    /// of the file is copied into User first (the same name; a copy of the same
    /// content is reused, and a software theme it equals is the default
    /// itself): the default lives on this machine, not in a file.
    pub(super) fn set_default_theme_by_key(&mut self, key: Option<ThemeKey>) {
        if let Some(variant @ ThemeKey::Variant(_)) = key {
            self.with_materialised(variant, |state, file| {
                state.set_default_theme_by_key(Some(file));
            });
            return;
        }
        let key = match key {
            Some(ThemeKey::File(id)) => match self.library_key_for_file_theme(id) {
                Some(found) => Some(found),
                None => return,
            },
            other => other,
        };
        let reference = match key {
            None => None,
            Some(ThemeKey::Software(index)) => Some(ThemeRef::Builtin(index)),
            Some(ThemeKey::User(id)) => Some(ThemeRef::User(id)),
            Some(ThemeKey::File(_) | ThemeKey::Variant(_)) => return,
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

    /// The library theme that stands for the file theme `id`: an equal one of
    /// the copy's own origin and name (a Default copy: the software theme; any
    /// other: the user's), else a new User theme of that name. `None` after
    /// saying why (a different User theme already bears the name, the library
    /// is read-only).
    fn library_key_for_file_theme(&mut self, id: NodeId) -> Option<ThemeKey> {
        let held = self.theme_by_key(ThemeKey::File(id))?;
        let same = |other: &GraphTheme| same_content(other, &held);
        let own_group = |key: &ThemeKey| match held.origin {
            ThemeOrigin::Default => matches!(key, ThemeKey::Software(_)),
            ThemeOrigin::User | ThemeOrigin::File => matches!(key, ThemeKey::User(_)),
        };
        let named = self.themes_named(&held.name);
        if let Some(found) = named
            .iter()
            .copied()
            .filter(own_group)
            .find(|key| self.theme_by_key(*key).is_some_and(|t| same(&t)))
        {
            return Some(found);
        }
        // A different User theme of that name: the name is taken.
        if named.iter().any(|key| matches!(key, ThemeKey::User(_))) {
            self.fail(crate::errors::theme::error_message(
                &UserThemeError::DuplicateName,
            ));
            return None;
        }
        let mut copy = held;
        copy.id = None;
        match self.user_themes.add_theme(copy) {
            Ok(user) => Some(ThemeKey::User(user)),
            Err(err) => {
                self.fail(crate::errors::theme::error_message(&err));
                None
            }
        }
    }
}

// -- The windows and what they ask ---------------------------------------------------

impl AppState {
    /// The theme Copy Theme put aside, if any (the app's own clipboard).
    pub fn theme_clipboard(&self) -> Option<&GraphTheme> {
        self.theme_clipboard.as_ref()
    }

    /// The Apply Theme window, while it is open.
    pub fn theme_window(&self) -> Option<&ThemeWindow> {
        self.theme_window.as_ref()
    }

    /// The Save <Graph> as Theme window, while it is open.
    pub fn save_theme_window(&self) -> Option<&SaveThemeWindow> {
        self.save_theme_window.as_ref()
    }

    /// The Save window, to change the name and the parts being typed.
    pub fn save_theme_window_mut(&mut self) -> Option<&mut SaveThemeWindow> {
        self.save_theme_window.as_mut()
    }

    /// The Rename window, while it is open.
    pub fn rename_theme_window(&self) -> Option<&RenameThemeWindow> {
        self.rename_theme_window.as_ref()
    }

    /// The Rename window, to change the name being typed.
    pub fn rename_theme_window_mut(&mut self) -> Option<&mut RenameThemeWindow> {
        self.rename_theme_window.as_mut()
    }

    /// The user theme whose deletion waits for its confirmation.
    pub fn pending_theme_delete(&self) -> Option<ThemeKey> {
        self.pending_theme_delete
    }

    /// The theme selected on the Theme tab of Graph Properties.
    pub fn theme_selection(&self) -> Option<ThemeKey> {
        self.theme_selection
    }

    /// True if `node` is a graph of the project.
    pub fn is_graph(&self, node: NodeId) -> bool {
        self.snapshot
            .tree
            .node(node)
            .is_some_and(|n| matches!(n.kind(), stokesforge_core::NodeKind::Graph { .. }))
    }

    /// `ids` reduced to the graphs, once each, in order: the target of a theme
    /// gesture.
    pub fn graphs_among(&self, ids: &[NodeId]) -> Vec<NodeId> {
        let mut seen = std::collections::HashSet::new();
        ids.iter()
            .copied()
            .filter(|id| self.is_graph(*id) && seen.insert(*id))
            .collect()
    }

    /// The style of `graph` as the user sees it: the open Graph Properties
    /// draft when it is on `graph`, the model otherwise.
    pub(super) fn spec_for_theme(&self, graph: NodeId) -> Option<PlotSpec> {
        self.plot_edit
            .as_ref()
            .filter(|edit| edit.graph == graph)
            .map(|edit| edit.spec.clone())
            .or_else(|| self.plot_spec(graph))
    }

    /// Copy Theme: the style of `graph` goes to the app's own clipboard.
    pub(super) fn copy_theme(&mut self, graph: NodeId) {
        let Some(spec) = self.plot_spec(graph) else {
            return;
        };
        self.theme_clipboard = Some(GraphTheme::capture(tr!("theme-copied-name"), &spec));
        self.notice(tr!("status-theme-copied"));
    }

    /// Paste Theme: Style and Size of the copied theme onto `graphs`, one undo
    /// step, no window. Nothing happens without a copied theme.
    pub(super) fn paste_theme(&mut self, graphs: &[NodeId]) {
        let Some(theme) = self.theme_clipboard.clone() else {
            return;
        };
        let graphs = self.graphs_among(graphs);
        self.apply_theme(
            &theme,
            crate::theme_window::paste_families(),
            &graphs,
            false,
        );
    }

    /// Opens the Apply Theme window on the graphs among `ids`: the theme of the
    /// first graph is selected, else the default theme; every graph is ticked.
    pub(super) fn open_apply_theme(&mut self, ids: &[NodeId]) {
        let graphs = self.graphs_among(ids);
        let Some(first) = graphs.first().copied() else {
            return;
        };
        self.sync_variants();
        let items = self.theme_items();
        let own = self
            .graph_variant(first)
            .or_else(|| self.graph_theme(first).map(|link| link.key));
        let selected = own
            .filter(|key| items.iter().any(|item| item.key == *key))
            .or_else(|| self.default_theme_key())
            .unwrap_or(ThemeKey::Software(crate::builtin_themes::WORK));
        self.theme_window = Some(ThemeWindow {
            selected,
            ticked: graphs,
        });
    }

    /// Closes the Apply Theme window with what it opened over itself (the Save
    /// and Rename windows and the delete question are its children): none is
    /// left open without its parent.
    pub(super) fn close_apply_theme(&mut self) {
        self.theme_window = None;
        self.save_theme_window = None;
        self.rename_theme_window = None;
        self.pending_theme_delete = None;
    }

    /// Apply in the Apply Theme window: one undo step on every ticked graph,
    /// the window closed.
    pub(super) fn confirm_apply_theme(&mut self) {
        let Some(window) = self.theme_window.clone() else {
            return;
        };
        self.close_apply_theme();
        self.apply_theme_to_graphs(window.selected, &window.ticked);
    }

    /// The first ticked graph before and after the theme `key` (the preview of
    /// the Apply Theme window): the link counts as a change.
    pub fn theme_preview(&self, graph: NodeId, key: ThemeKey) -> Option<(PlotSpec, PlotSpec)> {
        let theme = self.theme_by_key(key)?;
        let before = self.plot_spec(graph)?;
        let mut after = crate::theme_apply::themed_spec_parts(
            &self.snapshot.tree,
            &before,
            &theme,
            theme.parts,
        );
        // The link is not a look: the preview compares what is drawn.
        after.theme = before.theme;
        Some((before, after))
    }

    /// The hand edits a graph would lose if the theme `key` were applied: the
    /// parts the theme sets that the graph holds differently from the theme it
    /// follows.
    pub fn replaced_edits(&self, graph: NodeId, key: ThemeKey) -> ThemeParts {
        let Some(theme) = self.theme_by_key(key) else {
            return ThemeParts::NONE;
        };
        self.graph_hand_edits(graph).intersection(theme.parts)
    }

    /// How many graphs follow the theme `key` (a library theme counts the
    /// graphs that follow its own copy in the file: the one of its origin and
    /// name, #649).
    pub fn theme_graph_count(&self, key: ThemeKey) -> usize {
        if let ThemeKey::Variant(fingerprint) = key {
            return self.variant_graphs(fingerprint).len();
        }
        let Some(theme) = self.theme_by_key(key) else {
            return 0;
        };
        let name = Self::file_name_of(key, &theme);
        let origin = self.origin_of_key(key);
        let file = match key {
            ThemeKey::File(id) => Some(id),
            _ => self
                .snapshot
                .tree
                .project_themes()
                .iter()
                .find(|held| held.origin == origin && same_theme_name(&held.name, &name))
                .and_then(|held| held.id),
        };
        self.graphs()
            .into_iter()
            .filter(|(graph, _)| {
                self.graph_theme(*graph).is_some_and(|link| {
                    link.key == key || file.is_some_and(|id| link.key == ThemeKey::File(id))
                })
            })
            .count()
    }

    /// True when `key` is the theme the graph follows, or the library theme a
    /// file theme the graph follows is the copy of (same origin and name, the
    /// green mark).
    pub fn is_graph_theme(&self, graph: NodeId, key: ThemeKey) -> bool {
        // A graph with a look of its own: that look is its theme.
        if let Some(variant) = self.graph_variant(graph) {
            return key == variant;
        }
        let Some(link) = self.graph_theme(graph) else {
            return false;
        };
        if link.key == key {
            return true;
        }
        let (Some(followed), Some(theme)) = (self.theme_by_key(link.key), self.theme_by_key(key))
        else {
            return false;
        };
        matches!(link.key, ThemeKey::File(_))
            && !matches!(key, ThemeKey::File(_))
            && followed.origin == self.origin_of_key(key)
            && same_theme_name(&followed.name, &Self::file_name_of(key, &theme))
    }

    /// The name of `graph` as the theme windows list it.
    pub fn graph_name(&self, graph: NodeId) -> String {
        self.snapshot
            .tree
            .node(graph)
            .map(|node| node.name().to_owned())
            .unwrap_or_default()
    }

    /// The choices of the « Default theme » row of the Preferences: the user's
    /// themes and the software ones (a file theme cannot be the default). A
    /// name two choices share says where each comes from (« Light · User »).
    pub fn default_theme_choices(&self) -> Vec<(ThemeKey, String)> {
        let items: Vec<ThemeItem> = self
            .theme_items()
            .into_iter()
            .filter(|item| item.group != ThemeGroup::File)
            .collect();
        items
            .iter()
            .map(|item| {
                let shared = items
                    .iter()
                    .any(|other| other.key != item.key && same_theme_name(&other.name, &item.name));
                let name = if shared {
                    tr!(
                        "themes-name-origin",
                        name = item.name.clone(),
                        origin = item.group.name()
                    )
                } else {
                    item.name.clone()
                };
                (item.key, name)
            })
            .collect()
    }

    /// Opens the Save <Graph> as Theme window, preset on `theme`.
    pub(super) fn open_save_theme(&mut self, graph: NodeId, theme: Option<ThemeKey>) {
        if !self.is_graph(graph) {
            return;
        }
        let preset = theme.and_then(|key| self.theme_by_key(key).map(|t| (key, t)));
        let (name, parts) = match preset {
            Some((key, theme)) => (
                match key {
                    ThemeKey::Software(index) => software_name(index),
                    _ => theme.name.clone(),
                },
                theme.parts,
            ),
            None => (String::new(), default_save_parts()),
        };
        self.save_theme_window = Some(SaveThemeWindow {
            graph,
            preset_for: name.clone(),
            name,
            parts,
        });
    }

    /// The parts of the theme that bears `name`, if one does: what the boxes of
    /// the Save window show when that name is typed.
    pub fn theme_parts_named(&self, name: &str) -> Option<ThemeParts> {
        let key = *self.themes_named(name).first()?;
        self.theme_by_key(key).map(|theme| theme.parts)
    }

    /// What saving `window` under an existing name replaces, `None` for a new
    /// name.
    pub fn save_summary(&self, window: &SaveThemeWindow) -> Option<SaveSummary> {
        let named = self.replaced_by_save(&window.name);
        let key = *named.first()?;
        let held = self.theme_by_key(key)?;
        let spec = self.spec_for_theme(window.graph)?;
        let mut forced = spec;
        forced.force_automatic_ink();
        let captured = GraphTheme::capture_with_parts(held.name.clone(), &forced, window.parts);
        let mut merged = held.style.clone();
        merged.copy_theme_parts(&captured, window.parts);
        let changes = window
            .parts
            .iter()
            .map(|part| {
                let mut probe = held.style.clone();
                probe.copy_theme_parts(&captured, ThemeParts::only(part));
                if probe == held.style {
                    part_same(part)
                } else {
                    part_changes(part)
                }
            })
            .collect();
        Some(SaveSummary {
            name: match key {
                ThemeKey::Software(index) => software_name(index),
                _ => held.name.clone(),
            },
            changes,
            untouched: held.parts.minus(window.parts),
            default_stays: self.names_a_default_theme(&window.name),
            in_file: self
                .held_copy_of(key, self.origin_of_key(key), &held.name)
                .is_some(),
        })
    }

    /// Opens the Rename window on a file or user theme.
    pub(super) fn open_rename_theme(&mut self, theme: ThemeKey) {
        if matches!(theme, ThemeKey::Software(_)) {
            return;
        }
        let Some(held) = self.theme_by_key(theme) else {
            return;
        };
        self.rename_theme_window = Some(RenameThemeWindow {
            theme,
            name: held.name,
        });
    }

    /// Delete: a file theme at once, a user theme after its confirmation.
    pub(super) fn delete_theme(&mut self, theme: ThemeKey) {
        match theme {
            ThemeKey::User(_) => {
                if self.theme_by_key(theme).is_some() {
                    self.pending_theme_delete = Some(theme);
                }
            }
            other => self.delete_theme_by_key(other),
        }
    }

    /// The confirmation of a user theme's deletion.
    pub(super) fn confirm_delete_theme(&mut self) {
        if let Some(theme) = self.pending_theme_delete.take() {
            self.delete_theme_by_key(theme);
        }
    }

    /// Why Rename and Delete are greyed for `key`, if they are:
    /// `(rename, delete)`.
    pub fn theme_button_reasons(&self, key: ThemeKey) -> (Option<String>, Option<String>) {
        let software = matches!(key, ThemeKey::Software(_));
        let library = matches!(key, ThemeKey::User(_)).then(|| {
            self.user_themes_read_only()
                .map(|_| tr!("theme-save-mine-read-only"))
        });
        let library = library.flatten();
        let rename = if software {
            Some(tr!("themes-rename-disabled"))
        } else {
            library.clone()
        };
        let delete = match key {
            ThemeKey::Variant(_) => Some(tr!("themes-delete-variant")),
            ThemeKey::Software(_) => Some(tr!("themes-delete-software")),
            _ => library,
        };
        (rename, delete)
    }

    /// Select a tile of the Theme tab and show it on the draft of `graph`.
    pub(super) fn select_and_apply_into_draft(&mut self, key: ThemeKey, graph: NodeId) {
        self.theme_selection = Some(key);
        self.apply_theme_into_draft_by_key(key, graph);
    }
}
