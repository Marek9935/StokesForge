//! User preferences, kept on this machine: for now the interface language
//! (issue #41) and the toolbar layout (issue #60), the open state and view
//! settings of the Object Manager (#82, #139), and the size and position of
//! each kind of dialog (S-F8, #228).
//!
//! The layout of the three fixed panels (#148) is kept here too, see
//! [`crate::panel_layout`], and the default folders of the file dialogs
//! (`folder_projects`, `folder_import`, `folder_export`, see
//! [`crate::default_folders`]).
//!
//! Same storage as the user's colors ([`crate::user_colors`]) and the import
//! templates: a JSON file — `preferences.json` — in the StokesForge
//! configuration folder. Never a panic if it is missing, unreadable or
//! corrupted (invariant 10): it falls back to the defaults, hence English and
//! the Object Manager open.
//!
//! The language is chosen in the File › Language menu, which writes it here
//! ([`Preferences::save_language`]); the file can also be created by hand
//! (`{ "language": "fr" }`). The `STOKESFORGE_LANG` environment variable wins at
//! startup (see [`crate::i18n::choose_language`]).

use crate::length_unit::LengthUnit;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use stokesforge_render_svg::SvgTextMode;

use crate::default_folders::FolderKind;
use crate::panel_layout::PanelLayout;
use crate::state::{DEFAULT_PNG_EXPORT_SCALE, PNG_EXPORT_SCALES};

/// Groups families whose initial collapsed state can be set (#139).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectManagerGroup {
    Graph,
    Layers,
    Plots,
    Axes,
    Titles,
    Objects,
}

impl ObjectManagerGroup {
    pub const ALL: [Self; 6] = [
        Self::Graph,
        Self::Layers,
        Self::Plots,
        Self::Axes,
        Self::Titles,
        Self::Objects,
    ];
}

/// Single table of view settings. The initial values never replace the collapsed
/// state egui has already remembered for a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ObjectManagerSettings {
    pub show_scales: bool,
    pub show_titles: bool,
    pub show_objects: bool,
    pub graph_open: bool,
    pub layers_open: bool,
    pub plots_open: bool,
    pub axes_open: bool,
    pub titles_open: bool,
    pub objects_open: bool,
}

impl Default for ObjectManagerSettings {
    fn default() -> Self {
        Self {
            show_scales: false,
            show_titles: true,
            show_objects: true,
            graph_open: true,
            layers_open: true,
            plots_open: true,
            axes_open: false,
            titles_open: false,
            objects_open: false,
        }
    }
}

impl ObjectManagerSettings {
    pub fn group_open(self, group: ObjectManagerGroup) -> bool {
        match group {
            ObjectManagerGroup::Graph => self.graph_open,
            ObjectManagerGroup::Layers => self.layers_open,
            ObjectManagerGroup::Plots => self.plots_open,
            ObjectManagerGroup::Axes => self.axes_open,
            ObjectManagerGroup::Titles => self.titles_open,
            ObjectManagerGroup::Objects => self.objects_open,
        }
    }

    pub fn set_group_open(&mut self, group: ObjectManagerGroup, open: bool) {
        *match group {
            ObjectManagerGroup::Graph => &mut self.graph_open,
            ObjectManagerGroup::Layers => &mut self.layers_open,
            ObjectManagerGroup::Plots => &mut self.plots_open,
            ObjectManagerGroup::Axes => &mut self.axes_open,
            ObjectManagerGroup::Titles => &mut self.titles_open,
            ObjectManagerGroup::Objects => &mut self.objects_open,
        } = open;
    }
}

/// An entry of the Copy Graph preference (#149): an image format (a row of the
/// ordered list), or `Object` (#661), the checkbox "Editable STF graph" under
/// the list, always stored last: it adds the LibreOffice
/// drawing carrying the graph's data after the images (on Windows the OLE
/// object alone).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CopyFormat {
    Svg,
    Png,
    Pdf,
    Object,
}

impl CopyFormat {
    pub const ALL: [Self; 4] = [Self::Svg, Self::Png, Self::Pdf, Self::Object];
    /// The formats that are images: the only ones that count as "a format
    /// offered".
    pub const IMAGES: [Self; 3] = [Self::Svg, Self::Png, Self::Pdf];

    /// True for SVG, PNG and PDF.
    pub fn is_image(self) -> bool {
        self != Self::Object
    }
}

/// A row of the copy formats list: the format, offered or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CopyFormatEntry {
    pub format: CopyFormat,
    pub on: bool,
}

/// Where the object entry sits when it is added to a list (new users, and an
/// old list that lacks it): its index (the end) and its state (unticked). The
/// one place to change the default state (#661).
pub fn default_copy_object_entry(list_len: usize) -> (usize, CopyFormatEntry) {
    (
        list_len,
        CopyFormatEntry {
            format: CopyFormat::Object,
            on: false,
        },
    )
}

/// The default order and state: the three images, offered, then the OLE object,
/// not offered.
pub fn default_copy_formats() -> Vec<CopyFormatEntry> {
    let mut list: Vec<CopyFormatEntry> = CopyFormat::IMAGES
        .map(|format| CopyFormatEntry { format, on: true })
        .to_vec();
    let (index, entry) = default_copy_object_entry(list.len());
    list.insert(index, entry);
    list
}

/// Puts a list that was read (or typed) back in order: a repeated format counts
/// only the first time, a missing image is added at the end, offered, a
/// missing OLE object at its default rank and state ([`default_copy_object_entry`]), and at
/// least one **image** stays offered (copying while offering no picture would
/// make no sense): if none is, the first image of the list is ticked.
pub fn normalize_copy_formats(entries: &[CopyFormatEntry]) -> Vec<CopyFormatEntry> {
    let mut list: Vec<CopyFormatEntry> = Vec::new();
    for entry in entries {
        if list.iter().all(|kept| kept.format != entry.format) {
            list.push(*entry);
        }
    }
    for format in CopyFormat::IMAGES {
        if list.iter().all(|kept| kept.format != format) {
            list.push(CopyFormatEntry { format, on: true });
        }
    }
    // The object checkbox is not a row of the list: it stays last, with its
    // state (unticked when missing).
    let object = list
        .iter()
        .position(|kept| kept.format == CopyFormat::Object)
        .map(|at| list.remove(at));
    let (index, default) = default_copy_object_entry(list.len());
    list.insert(index, object.unwrap_or(default));
    if list
        .iter()
        .all(|entry| !(entry.on && entry.format.is_image()))
    {
        if let Some(first) = list.iter_mut().find(|entry| entry.format.is_image()) {
            first.on = true;
        }
    }
    list
}

/// Size and position of a modal dialog (S-F8, #228), in points: top-left corner
/// and size. Remembered when it closes, restored the next time it opens (brought
/// back onto the screen by the dialog).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DialogGeometry {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl DialogGeometry {
    /// A usable geometry: finite numbers and a positive size.
    pub fn is_valid(&self) -> bool {
        [self.x, self.y, self.width, self.height]
            .iter()
            .all(|value| value.is_finite())
            && self.width > 0.0
            && self.height > 0.0
    }
}

/// Size of the main window (inner size, in points) and whether it was
/// maximized, remembered between two launches (#582, F1). The position is not
/// kept: Wayland cannot place a window. `width`/`height` are the size of the
/// window when it was **not** maximized, so that un-maximizing after a launch
/// finds the same window.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MainWindowGeometry {
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}

impl MainWindowGeometry {
    /// The size the window opens at when nothing is remembered.
    pub const DEFAULT_SIZE: [f32; 2] = [1100.0, 700.0];
    /// Bounds of a believable window size, in points.
    pub const MIN_SIZE: f32 = 320.0;
    pub const MAX_SIZE: f32 = 16384.0;

    /// A usable geometry: finite numbers within the bounds.
    pub fn is_valid(&self) -> bool {
        [self.width, self.height]
            .iter()
            .all(|value| value.is_finite() && (Self::MIN_SIZE..=Self::MAX_SIZE).contains(value))
    }

    pub fn size(&self) -> [f32; 2] {
        [self.width, self.height]
    }
}

impl Default for MainWindowGeometry {
    fn default() -> Self {
        Self {
            width: Self::DEFAULT_SIZE[0],
            height: Self::DEFAULT_SIZE[1],
            maximized: false,
        }
    }
}

/// The number of dialog kinds whose geometry is kept: beyond it, the oldest key
/// (in key order) gives way. A graph-specific kind of dialog (object properties)
/// therefore does not fill the file.
pub const MAX_DIALOG_GEOMETRIES: usize = 32;

/// Size cap of a `.stf` on open (A2, #316), in MB: default value (512, that of
/// `stokesforge_persistence::DEFAULT_MAX_FILE_BYTES`) and bounds of the setting.
/// No "no limit" option: the cap protects against opening a file received from a
/// third party.
pub const DEFAULT_MAX_FILE_MB: u32 = (stokesforge_persistence::DEFAULT_MAX_FILE_BYTES >> 20) as u32;
pub const DEFAULT_MAX_FILE_BYTES: u64 = stokesforge_persistence::DEFAULT_MAX_FILE_BYTES;
pub const MIN_MAX_FILE_MB: u32 = 16;
pub const MAX_MAX_FILE_MB: u32 = 16384;

/// Global cell budget on open (B1, #316), in millions: default (1000 = one
/// billion, `stokesforge_persistence::DEFAULT_MAX_CELLS`) and bounds.
pub const DEFAULT_MAX_CELLS_M: u32 =
    (stokesforge_persistence::DEFAULT_MAX_CELLS / 1_000_000) as u32;
pub const MIN_MAX_CELLS_M: u32 = 1;
pub const MAX_MAX_CELLS_M: u32 = 10_000;

pub use stokesforge_persistence::LoadLimits;

/// The default open caps (CLI, scripts, tests).
pub fn default_load_limits() -> LoadLimits {
    stokesforge_persistence::LoadLimits::default()
}

/// Autosave (#317): default period and bounds, in minutes.
pub const DEFAULT_AUTOSAVE_MINUTES: u32 = 5;
pub const MIN_AUTOSAVE_MINUTES: u32 = 1;
pub const MAX_AUTOSAVE_MINUTES: u32 = 60;

/// Shape of the file on disk. An unknown field is ignored, a missing field takes
/// its default value: a file written by a newer version stays readable.
#[derive(Debug, Default, serde::Deserialize)]
struct PreferencesFile {
    #[serde(default, deserialize_with = "lenient")]
    language: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    object_manager_open: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    object_manager_show_scales: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    object_manager_settings: Option<ObjectManagerSettings>,
    /// `"text"` or `"outlines"` (#162); any other value: the default.
    #[serde(default, deserialize_with = "lenient")]
    svg_text: Option<String>,
    /// `"cm"`, `"mm"`, `"pt"` or `"in"` (#394); any other value: centimetres.
    #[serde(default, deserialize_with = "lenient")]
    length_unit: Option<String>,
    /// Size cap of a `.stf` on open, in MB (A2, #316). Out of bounds: brought back
    /// within the bounds; missing or unreadable: the default.
    #[serde(default, deserialize_with = "lenient")]
    max_file_mb: Option<u32>,
    /// Global cell budget on open, in millions (B1, #316); same rules as
    /// `max_file_mb`.
    #[serde(default, deserialize_with = "lenient")]
    max_cells_m: Option<u32>,
    /// Autosave (#317); missing or unreadable: on.
    #[serde(default, deserialize_with = "lenient")]
    autosave: Option<bool>,
    /// Autosave period, in minutes; out of bounds: brought back within the bounds;
    /// missing or unreadable: 5.
    #[serde(default, deserialize_with = "lenient")]
    autosave_minutes: Option<u32>,
    /// Kept raw: `toolbar::ToolbarLayout::from_json` reads it, tolerating what another
    /// version wrote there.
    #[serde(default)]
    toolbars: Option<serde_json::Value>,
    /// Dialog box when the R² of a computation is very low (#288); missing: on.
    #[serde(default, deserialize_with = "lenient")]
    analysis_low_r2_dialog: Option<bool>,
    /// Header rows of **new** workbooks: Metadata (hidden by default since #565) and x' (hidden
    /// by default).
    #[serde(default, deserialize_with = "lenient")]
    workbook_show_metadata: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    workbook_show_x_prime: Option<bool>,
    /// The Results row of **new** workbooks (#564), shown by default.
    #[serde(default, deserialize_with = "lenient")]
    workbook_show_results: Option<bool>,
    /// The most recently run analyses (#249). Kept raw: an unreadable entry is
    /// ignored without erasing the others.
    #[serde(default)]
    analysis_recent: Option<serde_json::Value>,
    /// Kept raw: an unreadable entry does not erase the others.
    #[serde(default)]
    dialogs: Option<serde_json::Value>,
    /// The Copy Graph formats, in the order offered (#148, #149). Kept raw: an
    /// unreadable list falls back to the default.
    #[serde(default)]
    copy_formats: Option<serde_json::Value>,
    /// The demo has already been offered at the first launch; missing or unreadable:
    /// not yet (#333).
    #[serde(default, deserialize_with = "lenient")]
    first_run_done: Option<bool>,
    /// The extension files the user confirmed opening (#617), as canonical
    /// paths. Kept raw: an unreadable entry is dropped without erasing the
    /// others.
    #[serde(default)]
    confirmed_extensions: Option<serde_json::Value>,
    /// The interpreter the user picked per extension file (#641): canonical
    /// path of the file to absolute path of the Python. Kept raw: an unreadable
    /// entry is dropped without erasing the others.
    #[serde(default)]
    extension_interpreters: Option<serde_json::Value>,
    /// Magnification of PNG exports (#148); a value that is not one of
    /// [`PNG_EXPORT_SCALES`], or of the wrong type: the default (×4).
    #[serde(default, deserialize_with = "lenient")]
    png_export_scale: Option<f32>,
    /// The general box over the two formula help icons below (#697); missing
    /// or unreadable: shown.
    #[serde(default, deserialize_with = "lenient")]
    show_help_icons: Option<bool>,
    /// The formula syntax help icon next to the formula fields (#148); missing or
    /// unreadable: shown.
    #[serde(default, deserialize_with = "lenient")]
    show_formula_help: Option<bool>,
    /// The "?" icon of the `F(x)=` cell of the workbook grid, shown while it is
    /// edited (#404); missing or unreadable: shown.
    #[serde(default, deserialize_with = "lenient")]
    show_column_formula_help: Option<bool>,
    /// "Don't show again" of the first-use guide of the import screen (#488);
    /// missing or unreadable: the guide is shown.
    #[serde(default, deserialize_with = "lenient")]
    import_guide_hidden: Option<bool>,
    /// Decimal comma on the axes of **new** graphs (R9, #148); missing or
    /// unreadable: decimal point.
    #[serde(default, deserialize_with = "lenient")]
    new_graph_decimal_comma: Option<bool>,
    /// Margins of the automatic axis framing (#529), an object
    /// `{left, right, bottom, top}` in percent; a missing, unreadable or
    /// out-of-range member takes its own default (see [`read_auto_margins`]).
    #[serde(default, deserialize_with = "lenient")]
    auto_margins: Option<serde_json::Value>,
    /// « Text from » of the legend of **new** graphs (#499), as a
    /// [`stokesforge_plot::LegendTextFrom`] key; missing or unreadable: the
    /// long name.
    #[serde(default, deserialize_with = "lenient")]
    new_graph_legend_text: Option<String>,
    /// Template of the legend of **new** graphs when « Text from » is
    /// Custom (#502); kept whatever the current choice, so returning to Custom
    /// finds it again. Missing or unreadable: empty.
    #[serde(default, deserialize_with = "lenient")]
    new_graph_legend_template: Option<String>,
    /// Default theme of **new** graphs (#539), a [`crate::user_themes::ThemeRef`]
    /// key (built-in or user theme); missing, unreadable or a project theme:
    /// none.
    #[serde(default, deserialize_with = "lenient")]
    new_graph_theme: Option<String>,
    /// Layout of the three fixed panels (#148), read entry by entry by
    /// [`PanelLayout::from_json`].
    #[serde(default)]
    panels: Option<serde_json::Value>,
    /// Size and maximized state of the main window (#582); read whole, an
    /// invalid block is dropped.
    #[serde(default)]
    main_window: Option<serde_json::Value>,
    /// Default folders of the file dialogs (#148), by [`FolderKind`]. A value of the
    /// wrong type or an empty string: none (the last folder used).
    #[serde(default, deserialize_with = "lenient")]
    folder_projects: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    folder_import: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    folder_export: Option<String>,
}

/// Name of the demo file in the configuration folder (#333).
pub const DEMO_FILE_NAME: &str = "demo.stf";

fn clamp_autosave_minutes(minutes: u32) -> u32 {
    minutes.clamp(MIN_AUTOSAVE_MINUTES, MAX_AUTOSAVE_MINUTES)
}

fn clamp_max_cells_m(millions: u32) -> u32 {
    millions.clamp(MIN_MAX_CELLS_M, MAX_MAX_CELLS_M)
}

fn clamp_max_file_mb(megabytes: u32) -> u32 {
    megabytes.clamp(MIN_MAX_FILE_MB, MAX_MAX_FILE_MB)
}

/// Reads a field tolerating a value of the wrong type: it falls back to its
/// default (`None`) without invalidating the other fields of the file (#297).
fn lenient<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let value = <serde_json::Value as serde::Deserialize>::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).ok())
}

/// The stored choice of the legend text of new graphs: one of the list
/// choices (Custom included, #502), otherwise (missing, unknown) the long name.
fn new_graph_legend_choice(key: Option<&str>) -> stokesforge_plot::LegendTextFrom {
    use stokesforge_plot::LegendTextFrom;
    match LegendTextFrom::from_key(key.unwrap_or_default()) {
        LegendTextFrom::Unknown(_) => LegendTextFrom::LongName,
        known => known,
    }
}

/// The user's preferences, and the file they come from.
#[derive(Debug, Clone)]
pub struct Preferences {
    language: Option<String>,
    object_manager_open: bool,
    object_manager_settings: ObjectManagerSettings,
    svg_text: SvgTextMode,
    length_unit: LengthUnit,
    max_file_mb: u32,
    max_cells_m: u32,
    autosave: bool,
    autosave_minutes: u32,
    toolbars: Option<serde_json::Value>,
    analysis_low_r2_dialog: bool,
    workbook_show_metadata: bool,
    workbook_show_x_prime: bool,
    workbook_show_results: bool,
    analysis_recent: Vec<crate::analysis_recent::RecentAnalysis>,
    dialogs: BTreeMap<String, DialogGeometry>,
    copy_formats: Vec<CopyFormatEntry>,
    first_run_done: bool,
    confirmed_extensions: Vec<PathBuf>,
    extension_interpreters: BTreeMap<PathBuf, PathBuf>,
    png_export_scale: f32,
    show_help_icons: bool,
    show_formula_help: bool,
    show_column_formula_help: bool,
    import_guide_hidden: bool,
    new_graph_decimal_comma: bool,
    auto_margins: stokesforge_render::AutoMargins,
    new_graph_legend_text: stokesforge_plot::LegendText,
    new_graph_theme: Option<crate::user_themes::ThemeRef>,
    panels: PanelLayout,
    main_window: Option<MainWindowGeometry>,
    default_folders: [Option<String>; 3],
    path: Option<PathBuf>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self::load_from(None)
    }
}

impl Preferences {
    /// Loads from the user's configuration file. File missing, unreadable or
    /// corrupted: empty preferences, no error.
    pub fn load() -> Self {
        Self::load_from(default_path())
    }

    /// Loads from `path` (`None`: nothing to load).
    pub fn load_from(path: Option<PathBuf>) -> Self {
        let file = path
            .as_deref()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|content| serde_json::from_str::<PreferencesFile>(&content).ok())
            .unwrap_or_default();
        let mut settings = file.object_manager_settings.unwrap_or_default();
        // Older versions still write a legacy field.
        // They stay prioritized and are kept up to date on every write.
        if let Some(show) = file.object_manager_show_scales {
            settings.show_scales = show;
        }
        Self {
            language: file.language,
            object_manager_open: file.object_manager_open.unwrap_or(true),
            object_manager_settings: settings,
            svg_text: match file.svg_text.as_deref() {
                Some("outlines") => SvgTextMode::Outlines,
                _ => SvgTextMode::Text,
            },
            length_unit: file
                .length_unit
                .as_deref()
                .and_then(LengthUnit::from_symbol)
                .unwrap_or_default(),
            max_file_mb: file
                .max_file_mb
                .map_or(DEFAULT_MAX_FILE_MB, clamp_max_file_mb),
            max_cells_m: file
                .max_cells_m
                .map_or(DEFAULT_MAX_CELLS_M, clamp_max_cells_m),
            autosave: file.autosave.unwrap_or(true),
            autosave_minutes: file
                .autosave_minutes
                .map_or(DEFAULT_AUTOSAVE_MINUTES, clamp_autosave_minutes),
            toolbars: file.toolbars,
            analysis_low_r2_dialog: file.analysis_low_r2_dialog.unwrap_or(true),
            workbook_show_metadata: file.workbook_show_metadata.unwrap_or(false),
            workbook_show_x_prime: file.workbook_show_x_prime.unwrap_or(false),
            workbook_show_results: file.workbook_show_results.unwrap_or(true),
            analysis_recent: read_recent_analyses(file.analysis_recent),
            dialogs: read_dialogs(file.dialogs),
            copy_formats: file
                .copy_formats
                .and_then(read_copy_formats)
                .map_or_else(default_copy_formats, |list| normalize_copy_formats(&list)),
            first_run_done: file.first_run_done.unwrap_or(false),
            confirmed_extensions: read_confirmed_extensions(file.confirmed_extensions),
            extension_interpreters: read_extension_interpreters(file.extension_interpreters),
            png_export_scale: file
                .png_export_scale
                .filter(|scale| PNG_EXPORT_SCALES.contains(scale))
                .unwrap_or(DEFAULT_PNG_EXPORT_SCALE),
            show_help_icons: file.show_help_icons.unwrap_or(true),
            show_formula_help: file.show_formula_help.unwrap_or(true),
            show_column_formula_help: file.show_column_formula_help.unwrap_or(true),
            import_guide_hidden: file.import_guide_hidden.unwrap_or(false),
            new_graph_decimal_comma: file.new_graph_decimal_comma.unwrap_or(false),
            auto_margins: read_auto_margins(file.auto_margins.as_ref()),
            new_graph_legend_text: stokesforge_plot::LegendText {
                from: new_graph_legend_choice(file.new_graph_legend_text.as_deref()),
                template: file.new_graph_legend_template.unwrap_or_default(),
                row_column: None,
            },
            new_graph_theme: file
                .new_graph_theme
                .as_deref()
                .and_then(crate::user_themes::ThemeRef::from_key)
                .filter(|theme| !matches!(theme, crate::user_themes::ThemeRef::Project(_))),
            panels: PanelLayout::from_json(file.panels.as_ref()),
            main_window: file
                .main_window
                .and_then(|value| serde_json::from_value::<MainWindowGeometry>(value).ok())
                .filter(MainWindowGeometry::is_valid),
            default_folders: [
                file.folder_projects.filter(|folder| !folder.is_empty()),
                file.folder_import.filter(|folder| !folder.is_empty()),
                file.folder_export.filter(|folder| !folder.is_empty()),
            ],
            path,
        }
    }

    /// The saved language, as written (`"fr"`, `"en"`...), if the file carries one.
    /// Its validity is judged in [`crate::i18n::Language::parse`].
    pub fn language(&self) -> Option<&str> {
        self.language.as_deref()
    }

    /// Saves the chosen language in the file, keeping the other fields it contains
    /// (written by a newer version). Creates the folder if needed. The write error
    /// is returned, never a panic: the caller shows it, and the language stays
    /// applied for the session.
    pub fn save_language(&mut self, tag: &str) -> std::io::Result<()> {
        self.language = Some(tag.to_string());
        self.save_field("language", serde_json::Value::from(tag))
    }

    /// The saved toolbar layout, as written.
    pub fn toolbars(&self) -> Option<&serde_json::Value> {
        self.toolbars.as_ref()
    }

    /// Saves the toolbar layout (same guarantees as
    /// [`Preferences::save_language`]).
    pub fn save_toolbars(&mut self, layout: serde_json::Value) -> std::io::Result<()> {
        self.toolbars = Some(layout.clone());
        self.save_field("toolbars", layout)
    }

    /// Remembered open state of the Object Manager panel; open by default.
    pub fn object_manager_open(&self) -> bool {
        self.object_manager_open
    }

    /// Remembers the open state without replacing the other preferences.
    pub fn save_object_manager_open(&mut self, open: bool) -> std::io::Result<()> {
        self.object_manager_open = open;
        self.save_field("object_manager_open", open.into())
    }

    /// Scales (axes) listed in the Object Manager; hidden by default (#111).
    pub fn object_manager_show_scales(&self) -> bool {
        self.object_manager_settings.show_scales
    }

    /// Remembers the toggle without replacing the other preferences.
    pub fn save_object_manager_show_scales(&mut self, show: bool) -> std::io::Result<()> {
        self.object_manager_settings.show_scales = show;
        self.save_field("object_manager_show_scales", show.into())
    }

    pub fn object_manager_settings(&self) -> ObjectManagerSettings {
        self.object_manager_settings
    }

    /// How an SVG export writes the text composed by Typst (#162); SVG text by
    /// default. Kept from one export to the next, never in the `.stf`.
    pub fn svg_text_mode(&self) -> SvgTextMode {
        self.svg_text
    }

    /// Remembers the mode without replacing the other preferences.
    pub fn save_svg_text_mode(&mut self, mode: SvgTextMode) -> std::io::Result<()> {
        self.svg_text = mode;
        let name = match mode {
            SvgTextMode::Text => "text",
            SvgTextMode::Outlines => "outlines",
        };
        self.save_field("svg_text", name.into())
    }

    /// The unit in which the size of a graph is shown and typed (#394);
    /// centimetres by default. The `.stf` stores points whatever it is.
    pub fn length_unit(&self) -> LengthUnit {
        self.length_unit
    }

    /// Remembers the unit without replacing the other preferences.
    pub fn save_length_unit(&mut self, unit: LengthUnit) -> std::io::Result<()> {
        self.length_unit = unit;
        self.save_field("length_unit", unit.symbol().into())
    }

    /// The default folder of a kind of file dialog, as written; `None` if empty
    /// (the last folder used, #148).
    pub fn default_folder(&self, kind: FolderKind) -> Option<&str> {
        self.default_folders[folder_index(kind)].as_deref()
    }

    /// Remembers the default folder of a kind (`None` or empty: none), keeping the
    /// other preferences. The text is stored as it is (no `~` expansion, no
    /// normalization): what the user typed or picked is what is read back.
    pub fn save_default_folder(
        &mut self,
        kind: FolderKind,
        folder: Option<&str>,
    ) -> std::io::Result<()> {
        let folder = folder.filter(|folder| !folder.is_empty());
        self.default_folders[folder_index(kind)] = folder.map(str::to_owned);
        self.save_field(kind.preferences_key(), folder.unwrap_or("").into())
    }

    /// The folder holding the preferences file: the application's configuration
    /// folder (`None` without a preferences file).
    pub fn config_folder(&self) -> Option<&Path> {
        self.path.as_deref().and_then(Path::parent)
    }

    /// The remembered layout of the Project Manager, the Object Manager and the
    /// Script Console (collapsed, detached, size and position of the window).
    pub fn panel_layout(&self) -> PanelLayout {
        self.panels
    }

    /// Remembers the layout of the panels without replacing the other preferences.
    /// Nothing is written if it did not change.
    pub fn save_panel_layout(&mut self, layout: PanelLayout) -> std::io::Result<()> {
        if self.panels == layout {
            return Ok(());
        }
        self.panels = layout;
        // No preferences file at all (a test, a bench): nothing to write, and an
        // error on every collapse would say nothing useful.
        if self.path.is_none() {
            return Ok(());
        }
        self.save_field("panels", layout.to_json())
    }

    /// The remembered size and maximized state of the main window (#582); `None`
    /// when nothing valid is kept (the window then opens at
    /// [`MainWindowGeometry::DEFAULT_SIZE`]).
    pub fn main_window(&self) -> Option<MainWindowGeometry> {
        self.main_window
    }

    /// Remembers the main window's size and maximized state without replacing
    /// the other preferences. Nothing is written if it did not change, nor for
    /// an invalid geometry.
    pub fn save_main_window(&mut self, geometry: MainWindowGeometry) -> std::io::Result<()> {
        if !geometry.is_valid() || self.main_window == Some(geometry) {
            return Ok(());
        }
        self.main_window = Some(geometry);
        if self.path.is_none() {
            return Ok(());
        }
        self.save_field(
            "main_window",
            serde_json::to_value(geometry).map_err(std::io::Error::other)?,
        )
    }

    /// Magnification of PNG exports, one of [`PNG_EXPORT_SCALES`]; ×4 by default.
    pub fn png_export_scale(&self) -> f32 {
        self.png_export_scale
    }

    /// Remembers the magnification (a value outside [`PNG_EXPORT_SCALES`] is
    /// ignored) without replacing the other preferences.
    pub fn save_png_export_scale(&mut self, scale: f32) -> std::io::Result<()> {
        if !PNG_EXPORT_SCALES.contains(&scale) {
            return Ok(());
        }
        self.png_export_scale = scale;
        self.save_field("png_export_scale", scale.into())
    }

    /// Is the general box of the help icons ticked (#697)? Yes by default.
    /// Unticked, both formula help icons are hidden whatever their own box.
    pub fn show_help_icons(&self) -> bool {
        self.show_help_icons
    }

    /// Remembers the choice without replacing the other preferences.
    pub fn save_show_help_icons(&mut self, show: bool) -> std::io::Result<()> {
        self.show_help_icons = show;
        self.save_field("show_help_icons", show.into())
    }

    /// Is the box of the formula syntax help icon ticked? Yes by default.
    pub fn show_formula_help(&self) -> bool {
        self.show_formula_help
    }

    /// Remembers the choice without replacing the other preferences.
    pub fn save_show_formula_help(&mut self, show: bool) -> std::io::Result<()> {
        self.show_formula_help = show;
        self.save_field("show_formula_help", show.into())
    }

    /// Is the "?" icon of the `F(x)=` cell shown while it is edited (#404)?
    /// Yes by default.
    pub fn show_column_formula_help(&self) -> bool {
        self.show_column_formula_help
    }

    /// Remembers the choice without replacing the other preferences.
    pub fn save_show_column_formula_help(&mut self, show: bool) -> std::io::Result<()> {
        self.show_column_formula_help = show;
        self.save_field("show_column_formula_help", show.into())
    }

    /// Has "Don't show again" been ticked on the first-use guide of the import
    /// screen (#488)? No by default: the guide shows every time until then.
    pub fn import_guide_hidden(&self) -> bool {
        self.import_guide_hidden
    }

    /// Remembers the choice without replacing the other preferences.
    pub fn save_import_guide_hidden(&mut self, hidden: bool) -> std::io::Result<()> {
        self.import_guide_hidden = hidden;
        self.save_field("import_guide_hidden", hidden.into())
    }

    /// Do **new** graphs write their numbers with a decimal comma? No by default.
    pub fn new_graph_decimal_comma(&self) -> bool {
        self.new_graph_decimal_comma
    }

    /// Remembers the choice without replacing the other preferences.
    pub fn save_new_graph_decimal_comma(&mut self, comma: bool) -> std::io::Result<()> {
        self.new_graph_decimal_comma = comma;
        self.save_field("new_graph_decimal_comma", comma.into())
    }

    /// Margins of the automatic axis framing (#529), in percent of the data
    /// extent: 0 / 0 / 1 / 5 (left / right / bottom / top) by default. A user
    /// preference, never written in a project.
    pub fn auto_margins(&self) -> stokesforge_render::AutoMargins {
        self.auto_margins
    }

    /// Remembers the margins; each is held to `0..=100` (a non-finite one
    /// takes its default).
    pub fn save_auto_margins(
        &mut self,
        margins: stokesforge_render::AutoMargins,
    ) -> std::io::Result<()> {
        self.auto_margins = clamp_auto_margins(margins);
        let m = self.auto_margins;
        self.save_field(
            "auto_margins",
            serde_json::json!({"left": m.left, "right": m.right, "bottom": m.bottom, "top": m.top}),
        )
    }

    /// « Text from » and custom template given to the legend of **new**
    /// graphs (#499, #502): the long name by default. The template is kept
    /// whatever the choice; it is read only under Custom. `row_column` is
    /// always `None`.
    pub fn new_graph_legend_text(&self) -> &stokesforge_plot::LegendText {
        &self.new_graph_legend_text
    }

    /// Remembers the choice and the template, in one write, without replacing
    /// the other preferences. The template is saved as typed (empty or
    /// invalid included: the graph falls back to the raw text, invariant 10).
    pub fn save_new_graph_legend_text(
        &mut self,
        text: stokesforge_plot::LegendText,
    ) -> std::io::Result<()> {
        let text = stokesforge_plot::LegendText {
            from: new_graph_legend_choice(Some(text.from.key())),
            template: text.template,
            row_column: None,
        };
        let fields = [
            ("new_graph_legend_text", text.from.key().into()),
            ("new_graph_legend_template", text.template.clone().into()),
        ];
        self.new_graph_legend_text = text;
        self.save_fields(fields)
    }

    /// Default theme of new graphs (#539): a built-in or a user theme, never a
    /// project theme. Whether it still exists is for the library to say (a
    /// deleted one falls back to none, see `AppState::new_graph_theme`).
    pub fn new_graph_theme(&self) -> Option<&crate::user_themes::ThemeRef> {
        self.new_graph_theme.as_ref()
    }

    /// Remembers the default theme of new graphs (`None`: no theme), in one
    /// write, without replacing the other preferences. A project theme is
    /// refused (stored as none): it belongs to one project.
    pub fn save_new_graph_theme(
        &mut self,
        theme: Option<crate::user_themes::ThemeRef>,
    ) -> std::io::Result<()> {
        let theme =
            theme.filter(|theme| !matches!(theme, crate::user_themes::ThemeRef::Project(_)));
        let value = theme
            .as_ref()
            .map_or(serde_json::Value::Null, |theme| theme.key().into());
        self.new_graph_theme = theme;
        self.save_field("new_graph_theme", value)
    }

    /// Size cap of a `.stf` on open, in MB (A2, #316); 512 by default, always within
    /// `[MIN_MAX_FILE_MB, MAX_MAX_FILE_MB]`.
    pub fn max_file_mb(&self) -> u32 {
        self.max_file_mb
    }

    /// The same cap in bytes, as passed by the session and the persistence.
    pub fn max_file_bytes(&self) -> u64 {
        u64::from(self.max_file_mb) << 20
    }

    /// Remembers the cap (brought back within the bounds) without replacing the
    /// other preferences.
    pub fn save_max_file_mb(&mut self, megabytes: u32) -> std::io::Result<()> {
        self.max_file_mb = clamp_max_file_mb(megabytes);
        self.save_field("max_file_mb", self.max_file_mb.into())
    }

    /// Global cell budget on open, in millions (B1, #316).
    pub fn max_cells_m(&self) -> u32 {
        self.max_cells_m
    }

    /// The two open caps, as the session passes them.
    pub fn load_limits(&self) -> stokesforge_persistence::LoadLimits {
        stokesforge_persistence::LoadLimits {
            max_bytes: self.max_file_bytes(),
            max_cells: u64::from(self.max_cells_m) * 1_000_000,
        }
    }

    /// Remembers the budget (brought back within the bounds).
    pub fn save_max_cells_m(&mut self, millions: u32) -> std::io::Result<()> {
        self.max_cells_m = clamp_max_cells_m(millions);
        self.save_field("max_cells_m", self.max_cells_m.into())
    }

    /// Is autosave on? Yes by default (#317).
    pub fn autosave(&self) -> bool {
        self.autosave
    }

    /// Remembers the on/off state without replacing the other preferences.
    pub fn save_autosave(&mut self, on: bool) -> std::io::Result<()> {
        self.autosave = on;
        self.save_field("autosave", on.into())
    }

    /// Autosave period, in minutes, always within
    /// `[MIN_AUTOSAVE_MINUTES, MAX_AUTOSAVE_MINUTES]`; 5 by default.
    pub fn autosave_minutes(&self) -> u32 {
        self.autosave_minutes
    }

    /// Remembers the period (brought back within the bounds).
    pub fn save_autosave_minutes(&mut self, minutes: u32) -> std::io::Result<()> {
        self.autosave_minutes = clamp_autosave_minutes(minutes);
        self.save_field("autosave_minutes", self.autosave_minutes.into())
    }

    /// Is the "very low R²" dialog box allowed (#288)? On by default; the setting
    /// of each computation turns it off too (OR).
    pub fn analysis_low_r2_dialog(&self) -> bool {
        self.analysis_low_r2_dialog
    }

    /// Remembers the choice without replacing the other preferences.
    pub fn save_analysis_low_r2_dialog(&mut self, on: bool) -> std::io::Result<()> {
        self.analysis_low_r2_dialog = on;
        self.save_field("analysis_low_r2_dialog", on.into())
    }

    /// The header rows a workbook shows when it opens: `(Metadata, x')`,
    /// `(false, false)` by default.
    pub fn workbook_header_rows(&self) -> (bool, bool) {
        (self.workbook_show_metadata, self.workbook_show_x_prime)
    }

    /// Remembers the rows of new workbooks without replacing the other
    /// preferences.
    pub fn save_workbook_header_rows(
        &mut self,
        metadata: bool,
        x_prime: bool,
    ) -> std::io::Result<()> {
        self.workbook_show_metadata = metadata;
        self.workbook_show_x_prime = x_prime;
        self.save_field("workbook_show_metadata", metadata.into())?;
        self.save_field("workbook_show_x_prime", x_prime.into())
    }

    /// Whether new workbooks show the Results row (#564); `true` by default.
    pub fn workbook_results_row(&self) -> bool {
        self.workbook_show_results
    }

    /// Remembers the Results row of new workbooks without replacing the other
    /// preferences.
    pub fn save_workbook_results_row(&mut self, shown: bool) -> std::io::Result<()> {
        self.workbook_show_results = shown;
        self.save_field("workbook_show_results", shown.into())
    }

    /// The most recently run analyses, the latest first (#249).
    pub fn analysis_recent(&self) -> &[crate::analysis_recent::RecentAnalysis] {
        &self.analysis_recent
    }

    /// Remembers the list without replacing the other preferences.
    pub fn save_analysis_recent(
        &mut self,
        list: &[crate::analysis_recent::RecentAnalysis],
    ) -> std::io::Result<()> {
        self.analysis_recent = list.to_vec();
        let value = serde_json::Value::Array(list.iter().map(|entry| entry.to_json()).collect());
        self.save_field("analysis_recent", value)
    }

    /// The Copy Graph formats, in the order they are offered.
    pub fn copy_formats(&self) -> &[CopyFormatEntry] {
        &self.copy_formats
    }

    /// Remembers the order and state of the copy formats (put back in order by
    /// [`normalize_copy_formats`]) without replacing the other preferences.
    pub fn save_copy_formats(&mut self, entries: &[CopyFormatEntry]) -> std::io::Result<()> {
        self.copy_formats = normalize_copy_formats(entries);
        let value = serde_json::to_value(&self.copy_formats).map_err(std::io::Error::other)?;
        self.save_field("copy_formats", value)
    }

    /// The remembered size and position of each kind of dialog (S-F8), by key
    /// (`app/dialogs.rs` derives it from the dialog's identifier).
    pub fn dialog_geometries(&self) -> &BTreeMap<String, DialogGeometry> {
        &self.dialogs
    }

    /// Remembers the geometry of a kind of dialog without replacing the other
    /// preferences; an invalid geometry is ignored. Beyond
    /// [`MAX_DIALOG_GEOMETRIES`] kinds, the first key is forgotten.
    pub fn save_dialog_geometry(
        &mut self,
        kind: &str,
        geometry: DialogGeometry,
    ) -> std::io::Result<()> {
        if !geometry.is_valid() || self.dialogs.get(kind) == Some(&geometry) {
            return Ok(());
        }
        self.dialogs.insert(kind.to_string(), geometry);
        while self.dialogs.len() > MAX_DIALOG_GEOMETRIES {
            let Some(first) = self.dialogs.keys().find(|key| *key != kind).cloned() else {
                break;
            };
            self.dialogs.remove(&first);
        }
        let value = serde_json::to_value(&self.dialogs).map_err(std::io::Error::other)?;
        self.save_field("dialogs", value)
    }

    /// Writes the settings together while keeping foreign preferences.
    pub fn save_object_manager_settings(
        &mut self,
        settings: ObjectManagerSettings,
    ) -> std::io::Result<()> {
        self.object_manager_settings = settings;
        self.save_fields([
            (
                "object_manager_settings",
                serde_json::to_value(settings).map_err(std::io::Error::other)?,
            ),
            ("object_manager_show_scales", settings.show_scales.into()),
        ])
    }

    fn save_field(&self, key: &str, value: serde_json::Value) -> std::io::Result<()> {
        self.save_fields([(key, value)])
    }

    fn save_fields<'a>(
        &self,
        fields: impl IntoIterator<Item = (&'a str, serde_json::Value)>,
    ) -> std::io::Result<()> {
        let Some(path) = self.path.as_deref() else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "no configuration folder",
            ));
        };
        let mut document = std::fs::read_to_string(path)
            .ok()
            .and_then(|content| serde_json::from_str::<serde_json::Value>(&content).ok())
            .and_then(|value| match value {
                serde_json::Value::Object(map) => Some(map),
                _ => None,
            })
            .unwrap_or_default();
        for (key, value) in fields {
            document.insert(key.to_string(), value);
        }
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let text = serde_json::to_string_pretty(&serde_json::Value::Object(document))
            .map_err(std::io::Error::other)?;
        // Atomic write: a concurrent reader never sees a truncated file (#250).
        let temporary = path.with_extension("json.tmp");
        std::fs::write(&temporary, text)?;
        std::fs::rename(&temporary, path).inspect_err(|_| {
            let _ = std::fs::remove_file(&temporary);
        })
    }

    /// The file the preferences come from, if there is one.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// `true` if the demo has already been offered: it opens only at the very first
    /// launch (#333).
    pub fn first_run_done(&self) -> bool {
        self.first_run_done
    }

    /// Remembers that the demo has been offered, without replacing the other
    /// preferences. Without a configuration folder, the error is returned: the demo
    /// will then come back at the next launch.
    pub fn save_first_run_done(&mut self) -> std::io::Result<()> {
        self.first_run_done = true;
        self.save_field("first_run_done", true.into())
    }

    /// The extension files the user confirmed opening (#617): canonical paths.
    pub fn confirmed_extensions(&self) -> &[PathBuf] {
        &self.confirmed_extensions
    }

    /// Remembers one more confirmed extension file, without replacing the
    /// other preferences. The path is stored as given (the caller canonicalizes
    /// it); a path already there changes nothing. A path that is not valid
    /// UTF-8 is kept for the session only and the error says so.
    pub fn save_confirmed_extension(&mut self, path: &Path) -> std::io::Result<()> {
        if self.confirmed_extensions.iter().any(|known| known == path) {
            return Ok(());
        }
        self.confirmed_extensions.push(path.to_path_buf());
        let list: Option<Vec<serde_json::Value>> = self
            .confirmed_extensions
            .iter()
            .map(|known| known.to_str().map(serde_json::Value::from))
            .collect();
        let list = list.ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, "path is not valid UTF-8")
        })?;
        self.save_field("confirmed_extensions", serde_json::Value::Array(list))
    }

    /// The interpreters picked per extension file (#641), keyed like
    /// [`Self::confirmed_extensions`] (canonical path of the file).
    pub fn extension_interpreters(&self) -> &BTreeMap<PathBuf, PathBuf> {
        &self.extension_interpreters
    }

    /// The interpreter picked for the extension file `key`, if any.
    pub fn extension_interpreter(&self, key: &Path) -> Option<&Path> {
        self.extension_interpreters.get(key).map(PathBuf::as_path)
    }

    /// Remembers `interpreter` for the extension file `key` (the caller
    /// canonicalizes it). Only an absolute path is accepted (never found
    /// through `PATH`): a relative one is `InvalidInput` and changes nothing.
    /// A path that is not valid UTF-8 is kept for the session only and the
    /// error says so.
    pub fn set_extension_interpreter(
        &mut self,
        key: &Path,
        interpreter: &Path,
    ) -> std::io::Result<()> {
        if !interpreter.is_absolute() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "the interpreter must be an absolute path",
            ));
        }
        self.extension_interpreters
            .insert(key.to_path_buf(), interpreter.to_path_buf());
        self.save_extension_interpreters()
    }

    /// Forgets the interpreter picked for `key`: the extension runs in the
    /// default environment again. Nothing is written if there was none.
    pub fn reset_extension_interpreter(&mut self, key: &Path) -> std::io::Result<()> {
        if self.extension_interpreters.remove(key).is_none() {
            return Ok(());
        }
        self.save_extension_interpreters()
    }

    fn save_extension_interpreters(&self) -> std::io::Result<()> {
        let mut map = serde_json::Map::new();
        for (file, python) in &self.extension_interpreters {
            let (Some(file), Some(python)) = (file.to_str(), python.to_str()) else {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "path is not valid UTF-8",
                ));
            };
            map.insert(file.to_string(), serde_json::Value::from(python));
        }
        self.save_field("extension_interpreters", serde_json::Value::Object(map))
    }

    /// Where the demo file lives: `demo.stf`, next to the preferences file (the
    /// user's configuration folder). `None` without a preferences file.
    pub fn demo_file_path(&self) -> Option<PathBuf> {
        self.path
            .as_deref()
            .and_then(Path::parent)
            .map(|folder| folder.join(DEMO_FILE_NAME))
    }
}

/// The confirmed extension paths read from the file: anything that is not a
/// text is dropped.
fn read_confirmed_extensions(value: Option<serde_json::Value>) -> Vec<PathBuf> {
    let Some(serde_json::Value::Array(items)) = value else {
        return Vec::new();
    };
    items
        .into_iter()
        .filter_map(|item| match item {
            serde_json::Value::String(text) if !text.is_empty() => Some(PathBuf::from(text)),
            _ => None,
        })
        .collect()
}

/// The interpreters picked per extension, read from the file: an entry that is
/// not a text pair, or whose interpreter is not an absolute path, is dropped.
fn read_extension_interpreters(value: Option<serde_json::Value>) -> BTreeMap<PathBuf, PathBuf> {
    let Some(serde_json::Value::Object(map)) = value else {
        return BTreeMap::new();
    };
    map.into_iter()
        .filter_map(|(file, python)| match python {
            serde_json::Value::String(text)
                if !file.is_empty() && Path::new(&text).is_absolute() =>
            {
                Some((PathBuf::from(file), PathBuf::from(text)))
            }
            _ => None,
        })
        .collect()
}

/// The dialog geometries read from the file: unreadable or invalid entries are
/// dropped one by one.
/// Reads the copy formats list entry by entry (invariant 10): an entry that does
/// not parse (a format written by a newer version, say) is skipped, the known
/// ones keep their order and state. `None` if the value is not an array.
fn read_copy_formats(value: serde_json::Value) -> Option<Vec<CopyFormatEntry>> {
    let serde_json::Value::Array(items) = value else {
        return None;
    };
    Some(
        items
            .into_iter()
            .filter_map(|item| serde_json::from_value::<CopyFormatEntry>(item).ok())
            .collect(),
    )
}

fn read_dialogs(value: Option<serde_json::Value>) -> BTreeMap<String, DialogGeometry> {
    let Some(serde_json::Value::Object(map)) = value else {
        return BTreeMap::new();
    };
    map.into_iter()
        .filter_map(|(kind, value)| {
            serde_json::from_value::<DialogGeometry>(value)
                .ok()
                .filter(DialogGeometry::is_valid)
                .map(|geometry| (kind, geometry))
        })
        .take(MAX_DIALOG_GEOMETRIES)
        .collect()
}

fn folder_index(kind: FolderKind) -> usize {
    match kind {
        FolderKind::Projects => 0,
        FolderKind::Import => 1,
        FolderKind::Export => 2,
    }
}

/// The recent analyses read from the file: an unreadable entry is dropped, the
/// list is capped (#249).
fn read_recent_analyses(
    value: Option<serde_json::Value>,
) -> Vec<crate::analysis_recent::RecentAnalysis> {
    let Some(serde_json::Value::Array(items)) = value else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(crate::analysis_recent::RecentAnalysis::from_json)
        .take(crate::analysis_recent::MAX_RECENT)
        .collect()
}

/// `preferences.json` file of the configuration folder
/// (`stokesforge_import::config_dir::config_dir`, #332) — the same folder as
/// `couleurs.json` and `import_recipes.json`.
///
/// Under `cfg(test)` **or** the `test-support` feature: `None`. A unit test
/// never writes into the machine's real preferences (#250); the integration
/// tests, for their part, go through `AppState::new_with_preferences` and a
/// `Preferences::load_from`. `cfg(test)` holds only for the tests of THIS
/// crate: those of `stokesforge-app`, which build an `AppState` through `new`
/// (#263), turn on `test-support` through their dev-dependency — never a normal
/// build (`tests/preferences_isolation.rs` of `stokesforge-app`).
fn default_path() -> Option<PathBuf> {
    if cfg!(any(test, feature = "test-support")) {
        return None;
    }
    stokesforge_import::config_dir::config_dir().map(|dir| dir.join("preferences.json"))
}

/// Reads the margins of the automatic framing (#529): each member of the
/// object is taken if it is a number from 0 to 100, else it keeps its default.
fn read_auto_margins(value: Option<&serde_json::Value>) -> stokesforge_render::AutoMargins {
    let defaults = stokesforge_render::AutoMargins::default();
    let member = |key: &str, default: f64| {
        value
            .and_then(|object| object.get(key))
            .and_then(serde_json::Value::as_f64)
            .filter(|percent| (0.0..=100.0).contains(percent))
            .unwrap_or(default)
    };
    stokesforge_render::AutoMargins {
        left: member("left", defaults.left),
        right: member("right", defaults.right),
        bottom: member("bottom", defaults.bottom),
        top: member("top", defaults.top),
    }
}

/// The margins held to `0..=100`; a non-finite one takes its default.
fn clamp_auto_margins(margins: stokesforge_render::AutoMargins) -> stokesforge_render::AutoMargins {
    let defaults = stokesforge_render::AutoMargins::default();
    let hold = |percent: f64, default: f64| {
        if percent.is_finite() {
            percent.clamp(0.0, 100.0)
        } else {
            default
        }
    };
    stokesforge_render::AutoMargins {
        left: hold(margins.left, defaults.left),
        right: hold(margins.right, defaults.right),
        bottom: hold(margins.bottom, defaults.bottom),
        top: hold(margins.top, defaults.top),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_run_is_pending_while_the_marker_is_missing_or_unreadable() {
        for content in ["{}", r#"{ "first_run_done": "yes" }"#] {
            let (_dir, path) = written(content);
            assert!(!Preferences::load_from(Some(path)).first_run_done());
        }
    }

    #[test]
    fn the_first_run_marker_is_written_and_keeps_the_rest() {
        let (_dir, path) = written(r#"{ "language": "fr", "future": 7 }"#);
        let mut preferences = Preferences::load_from(Some(path.clone()));
        preferences.save_first_run_done().unwrap();
        let reloaded = Preferences::load_from(Some(path.clone()));
        assert!(reloaded.first_run_done());
        assert_eq!(reloaded.language(), Some("fr"));
        let text = std::fs::read_to_string(path).unwrap();
        assert!(text.contains("\"future\""), "an unknown field is kept");
    }

    #[test]
    fn the_demo_file_sits_next_to_the_preferences_and_is_absent_without_them() {
        let (dir, path) = written("{}");
        let preferences = Preferences::load_from(Some(path));
        assert_eq!(
            preferences.demo_file_path(),
            Some(dir.path().join(DEMO_FILE_NAME))
        );
        assert_eq!(Preferences::load_from(None).demo_file_path(), None);
    }

    #[test]
    fn the_low_r2_dialog_is_on_by_default_written_and_read_back() {
        let (_dir, path) = written(r#"{ "language": "fr" }"#);
        let mut preferences = Preferences::load_from(Some(path.clone()));
        assert!(preferences.analysis_low_r2_dialog(), "on by default");
        preferences.save_analysis_low_r2_dialog(false).unwrap();
        let reloaded = Preferences::load_from(Some(path));
        assert!(!reloaded.analysis_low_r2_dialog());
        assert_eq!(reloaded.language(), Some("fr"), "the language is kept");
    }

    #[test]
    fn the_low_r2_dialog_turns_on_or_off_in_the_file_round_trip() {
        let (_dir, path) = written("{}");
        let mut preferences = Preferences::load_from(Some(path.clone()));
        for on in [false, true, false] {
            preferences.save_analysis_low_r2_dialog(on).unwrap();
            assert_eq!(preferences.analysis_low_r2_dialog(), on);
            assert_eq!(
                Preferences::load_from(Some(path.clone())).analysis_low_r2_dialog(),
                on
            );
        }
    }

    #[test]
    fn the_low_r2_dialog_is_on_without_the_field_or_without_a_file() {
        let (_dir, path) = written(r#"{ "language": "en", "analysis_keep_results": true }"#);
        assert!(Preferences::load_from(Some(path)).analysis_low_r2_dialog());
        assert!(Preferences::load_from(None).analysis_low_r2_dialog());
        let (_dir, empty) = written("");
        assert!(Preferences::load_from(Some(empty)).analysis_low_r2_dialog());
        let (_dir, null) = written(r#"{ "analysis_low_r2_dialog": null }"#);
        assert!(Preferences::load_from(Some(null)).analysis_low_r2_dialog());
    }

    #[test]
    fn the_low_r2_dialog_reads_the_field_and_ignores_unknown_fields() {
        let (_dir, path) =
            written(r#"{ "analysis_low_r2_dialog": false, "future_field": { "a": 1 } }"#);
        let mut preferences = Preferences::load_from(Some(path.clone()));
        assert!(!preferences.analysis_low_r2_dialog());
        // Writing another field keeps the unknown field and the setting.
        preferences.save_autosave_minutes(10).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("future_field"), "{text}");
        assert!(!Preferences::load_from(Some(path)).analysis_low_r2_dialog());
    }

    /// A non-boolean value makes only its own field fall back to the default; the
    /// other preferences, language included, are kept (#297).
    #[test]
    fn a_non_boolean_value_falls_back_to_the_default() {
        for raw in ["\"yes\"", "0", "1", "[]", "{}"] {
            let (_dir, path) = written(&format!(
                r#"{{ "language": "fr", "analysis_low_r2_dialog": {raw} }}"#
            ));
            let preferences = Preferences::load_from(Some(path));
            assert!(preferences.analysis_low_r2_dialog(), "{raw}");
            assert_eq!(preferences.language(), Some("fr"), "{raw}");
        }
    }

    #[test]
    fn the_header_rows_are_written_and_read_back_without_losing_the_language() {
        let (_dir, path) = written(r#"{ "language": "fr" }"#);
        let mut preferences = Preferences::load_from(Some(path.clone()));
        assert_eq!(preferences.workbook_header_rows(), (false, false));
        preferences.save_workbook_header_rows(false, true).unwrap();
        assert_eq!(
            Preferences::load_from(preferences.path.clone()).workbook_header_rows(),
            (false, true)
        );
        let reloaded = Preferences::load_from(Some(path));
        assert_eq!(reloaded.language(), Some("fr"));
    }

    #[test]
    fn the_results_row_of_new_workbooks_is_shown_by_default_and_remembered() {
        let (_dir, path) = written("{}");
        let mut preferences = Preferences::load_from(Some(path));
        assert!(preferences.workbook_results_row());
        preferences.save_workbook_results_row(false).unwrap();
        assert!(!Preferences::load_from(preferences.path.clone()).workbook_results_row());
    }

    /// S-F8 (#228): a dialog's geometry is written without losing the other
    /// preferences and read back; an unreadable entry in the file does not take the
    /// others with it, an invalid geometry is not written.
    #[test]
    fn a_dialog_geometry_is_written_and_read_back_without_losing_the_rest() {
        let (_dir, path) = written(
            r#"{ "language": "fr", "dialogs": { "damaged": { "x": "?" }, "zero_size": { "x": 0, "y": 0, "width": 0, "height": 10 } } }"#,
        );
        let mut preferences = Preferences::load_from(Some(path.clone()));
        assert!(preferences.dialog_geometries().is_empty());
        let geometry = DialogGeometry {
            x: 10.0,
            y: 20.0,
            width: 400.0,
            height: 300.0,
        };
        preferences
            .save_dialog_geometry("properties", geometry)
            .unwrap();
        preferences
            .save_dialog_geometry(
                "invalid",
                DialogGeometry {
                    width: f32::NAN,
                    ..geometry
                },
            )
            .unwrap();
        let reread = Preferences::load_from(Some(path));
        assert_eq!(reread.language(), Some("fr"));
        assert_eq!(
            reread.dialog_geometries().get("properties"),
            Some(&geometry)
        );
        assert_eq!(reread.dialog_geometries().len(), 1);
    }

    /// Beyond [`MAX_DIALOG_GEOMETRIES`] kinds, the oldest key goes; the kind just
    /// written stays.
    #[test]
    fn dialog_geometries_are_capped() {
        let (_dir, path) = written("{}");
        let mut preferences = Preferences::load_from(Some(path));
        let geometry = DialogGeometry {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 100.0,
        };
        for index in 0..MAX_DIALOG_GEOMETRIES + 3 {
            preferences
                .save_dialog_geometry(&format!("{index:03}"), geometry)
                .unwrap();
        }
        let kinds = preferences.dialog_geometries();
        assert_eq!(kinds.len(), MAX_DIALOG_GEOMETRIES);
        assert!(kinds.contains_key(&format!("{:03}", MAX_DIALOG_GEOMETRIES + 2)));
        assert!(!kinds.contains_key("000"));
    }

    fn written(content: &str) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().expect("temporary folder");
        let path = dir.path().join("preferences.json");
        std::fs::write(&path, content).expect("write");
        (dir, path)
    }

    #[test]
    fn the_saved_language_is_read_back() {
        let (_dir, path) = written(r#"{ "language": "fr" }"#);
        assert_eq!(Preferences::load_from(Some(path)).language(), Some("fr"));
    }

    #[test]
    fn the_toolbar_layout_is_written_without_losing_the_language() {
        let (_dir, path) = written(r#"{ "language": "fr" }"#);
        let mut preferences = Preferences::load_from(Some(path.clone()));
        preferences
            .save_toolbars(serde_json::json!({ "bars": [] }))
            .expect("write");
        let reread = Preferences::load_from(Some(path));
        assert_eq!(reread.language(), Some("fr"));
        assert_eq!(reread.toolbars(), Some(&serde_json::json!({ "bars": [] })));
    }

    #[test]
    fn a_missing_file_gives_no_preference() {
        let dir = tempfile::tempdir().expect("temporary folder");
        let path = dir.path().join("absent.json");
        let preferences = Preferences::load_from(Some(path));
        assert_eq!(preferences.language(), None);
        assert!(preferences.object_manager_open());
        assert_eq!(Preferences::load_from(None).language(), None);
        assert!(Preferences::load_from(None).object_manager_open());
        assert!(Preferences::default().object_manager_open());
    }

    #[test]
    fn a_corrupted_file_gives_no_preference() {
        for content in ["{ not json", "", "[1, 2]", r#"{ "language": 3 }"#] {
            let (_dir, path) = written(content);
            assert_eq!(
                Preferences::load_from(Some(path.clone())).language(),
                None,
                "{content:?}"
            );
            assert!(Preferences::load_from(Some(path)).object_manager_open());
        }
    }

    #[test]
    fn the_chosen_language_is_saved_and_read_back() {
        let dir = tempfile::tempdir().expect("temporary folder");
        let path = dir.path().join("config").join("preferences.json");
        let mut preferences = Preferences::load_from(Some(path.clone()));
        preferences.save_language("fr").expect("write");
        assert_eq!(Preferences::load_from(Some(path)).language(), Some("fr"));
    }

    #[test]
    fn saving_the_language_keeps_the_other_fields() {
        let (_dir, path) = written(r#"{ "language": "en", "future": true }"#);
        let mut preferences = Preferences::load_from(Some(path.clone()));
        preferences.save_language("fr").expect("write");
        let content = std::fs::read_to_string(&path).expect("read");
        assert!(content.contains("\"future\""), "{content}");
        assert_eq!(Preferences::load_from(Some(path)).language(), Some("fr"));
    }

    #[test]
    fn saving_over_a_corrupted_file_replaces_it_without_panic() {
        let (_dir, path) = written("{ not json");
        let mut preferences = Preferences::load_from(Some(path.clone()));
        preferences.save_language("en").expect("write");
        assert_eq!(Preferences::load_from(Some(path)).language(), Some("en"));
    }

    #[test]
    fn without_a_config_folder_saving_fails_without_panic() {
        let mut preferences = Preferences::load_from(None);
        assert!(preferences.save_language("fr").is_err());
    }

    #[test]
    fn an_unknown_field_is_ignored() {
        let (_dir, path) = written(r#"{ "language": "en", "future": true }"#);
        assert_eq!(Preferences::load_from(Some(path)).language(), Some("en"));
    }

    // -- Preferences window settings (#148, lot A) --

    /// #529: the margins are written, read back, and each unreadable or
    /// out-of-range member falls back alone.
    #[test]
    fn the_auto_margins_round_trip_and_fall_back_member_by_member() {
        let defaults = stokesforge_render::AutoMargins::default();
        let (_dir, path) = written(r#"{"language":"fr"}"#);
        let mut preferences = Preferences::load_from(Some(path.clone()));
        assert_eq!(preferences.auto_margins(), defaults, "missing: defaults");
        let margins = stokesforge_render::AutoMargins {
            left: 2.5,
            right: 3.0,
            bottom: 0.0,
            top: 100.0,
        };
        preferences.save_auto_margins(margins).unwrap();
        let reread = Preferences::load_from(Some(path));
        assert_eq!(reread.auto_margins(), margins);
        assert_eq!(reread.language(), Some("fr"));
        let (_dir, path) = written(
            r#"{"auto_margins":{"left":"x","right":-3,"bottom":250,"top":7.5},"language":"fr"}"#,
        );
        let preferences = Preferences::load_from(Some(path));
        let read = preferences.auto_margins();
        assert_eq!(read.left, defaults.left);
        assert_eq!(read.right, defaults.right);
        assert_eq!(read.bottom, defaults.bottom, "out of range: default");
        assert_eq!(read.top, 7.5);
        let (_dir, path) = written(r#"{"auto_margins":12}"#);
        let preferences = Preferences::load_from(Some(path));
        assert_eq!(preferences.auto_margins(), defaults);
    }

    /// A value of the wrong type, or outside the list, falls back to its own
    /// default and never spoils the field next to it (#297).
    #[test]
    fn lenient_reads_of_the_window_settings_keep_the_neighbours() {
        let (_dir, path) = written(
            r#"{"png_export_scale":"x2","show_help_icons":0,"show_formula_help":"no","show_column_formula_help":7,"new_graph_decimal_comma":3,"language":"fr"}"#,
        );
        let preferences = Preferences::load_from(Some(path));
        assert_eq!(preferences.png_export_scale(), 4.0);
        assert!(preferences.show_help_icons(), "unreadable: shown");
        assert!(preferences.show_formula_help());
        assert!(preferences.show_column_formula_help(), "unreadable: shown");
        assert!(!preferences.new_graph_decimal_comma());
        assert_eq!(preferences.language(), Some("fr"));
        let (_dir, path) = written(r#"{"png_export_scale":3.0,"language":"fr"}"#);
        let preferences = Preferences::load_from(Some(path));
        assert_eq!(preferences.png_export_scale(), 4.0, "not in the list");
        assert_eq!(preferences.language(), Some("fr"));
    }

    /// The window settings are written and read back, keeping the foreign fields.
    #[test]
    fn the_window_settings_round_trip_and_keep_the_other_fields() {
        let (_dir, path) = written(r#"{"language":"fr","future":{"a":1}}"#);
        let mut preferences = Preferences::load_from(Some(path.clone()));
        preferences.save_png_export_scale(2.0).unwrap();
        preferences.save_show_help_icons(false).unwrap();
        preferences.save_show_formula_help(false).unwrap();
        preferences.save_show_column_formula_help(false).unwrap();
        preferences.save_new_graph_decimal_comma(true).unwrap();
        let reread = Preferences::load_from(Some(path.clone()));
        assert_eq!(reread.png_export_scale(), 2.0);
        assert!(!reread.show_help_icons());
        assert!(!reread.show_formula_help());
        assert!(!reread.show_column_formula_help());
        assert!(reread.new_graph_decimal_comma());
        assert_eq!(reread.language(), Some("fr"));
        let text = std::fs::read_to_string(path).unwrap();
        assert!(text.contains("\"future\""), "{text}");
    }

    /// #502: the legend choice (Custom included) and its template are written
    /// together and read back; an unknown or unreadable value falls back alone.
    /// Witnesses: no template key written, or Custom mapped to the long name,
    /// fails the round trip; no `lenient` on the template fails the second part.
    #[test]
    fn the_legend_choice_and_its_template_round_trip() {
        use stokesforge_plot::{LegendText, LegendTextFrom};
        let (_dir, path) = written(r#"{"language":"fr"}"#);
        let mut preferences = Preferences::load_from(Some(path.clone()));
        preferences
            .save_new_graph_legend_text(LegendText {
                from: LegendTextFrom::Custom,
                template: "*#ln*".to_string(),
                row_column: None,
            })
            .unwrap();
        let reread = Preferences::load_from(Some(path.clone()));
        assert_eq!(reread.new_graph_legend_text().from, LegendTextFrom::Custom);
        assert_eq!(reread.new_graph_legend_text().template, "*#ln*");
        assert_eq!(reread.language(), Some("fr"));
        // Another choice keeps the template.
        let mut preferences = reread;
        preferences
            .save_new_graph_legend_text(LegendText {
                from: LegendTextFrom::Units,
                template: "*#ln*".to_string(),
                row_column: None,
            })
            .unwrap();
        let reread = Preferences::load_from(Some(path));
        assert_eq!(reread.new_graph_legend_text().from, LegendTextFrom::Units);
        assert_eq!(reread.new_graph_legend_text().template, "*#ln*");

        let (_dir, path) = written(r#"{"new_graph_legend_template":7,"language":"fr"}"#);
        let preferences = Preferences::load_from(Some(path));
        assert_eq!(preferences.new_graph_legend_text().template, "");
        assert_eq!(preferences.language(), Some("fr"));
        let (_dir, path) = written(r#"{"new_graph_legend_text":"smart_v9"}"#);
        let preferences = Preferences::load_from(Some(path));
        assert_eq!(
            preferences.new_graph_legend_text().from,
            LegendTextFrom::LongName
        );
    }

    /// #502: another save rewrites only its own key: the template stays.
    /// Witness: `save_fields` rewriting the whole document drops it.
    #[test]
    fn saving_the_decimal_comma_keeps_the_legend_template_key() {
        let (_dir, path) = written(r##"{"new_graph_legend_template":"#ln"}"##);
        let mut preferences = Preferences::load_from(Some(path.clone()));
        preferences.save_new_graph_decimal_comma(true).unwrap();
        let text = std::fs::read_to_string(path).unwrap();
        assert!(text.contains("new_graph_legend_template"), "{text}");
    }

    /// #564: the Show / Keep in Results preferences are gone; a file written by
    /// an older version still loads, the old keys are ignored and the other
    /// keys are kept.
    #[test]
    fn the_old_keep_results_preferences_are_ignored_and_the_other_keys_kept() {
        let (_dir, path) = written(
            r#"{"language":"fr","analysis_keep_results":true,"analysis_keep_by_operation":{"fit":false,"peaks":true},"autosave_minutes":7}"#,
        );
        let mut preferences = Preferences::load_from(Some(path.clone()));
        assert_eq!(preferences.language(), Some("fr"));
        assert_eq!(preferences.autosave_minutes(), 7);
        preferences.save_autosave_minutes(9).unwrap();
        let reread = Preferences::load_from(Some(path));
        assert_eq!(reread.language(), Some("fr"));
        assert_eq!(reread.autosave_minutes(), 9);
    }

    // -- Layout of the fixed panels (#148, lot B) --

    use crate::panel_layout::{PanelKind, PanelPrefs};

    #[test]
    fn a_missing_panels_key_gives_the_default_layout() {
        let (_dir, path) = written(r#"{"language":"fr"}"#);
        let preferences = Preferences::load_from(Some(path));
        assert_eq!(preferences.panel_layout(), PanelLayout::default());
        assert_eq!(
            Preferences::load_from(None).panel_layout(),
            PanelLayout::default()
        );
    }

    /// Saving the layout keeps the other fields (language, dialogs...) and is read
    /// back; an unchanged layout writes nothing.
    #[test]
    fn saving_the_panel_layout_keeps_the_other_fields() {
        let (_dir, path) = written(
            r#"{"language":"fr","dialogs":{"import":{"x":1.0,"y":2.0,"width":300.0,"height":200.0}}}"#,
        );
        let mut preferences = Preferences::load_from(Some(path.clone()));
        let mut layout = PanelLayout {
            monitors: Some(2),
            ..PanelLayout::default()
        };
        layout.panel_mut(PanelKind::Object).detached = true;
        layout.panel_mut(PanelKind::Object).size = Some([330.0, 480.0]);
        layout.panel_mut(PanelKind::Project).collapsed = true;
        preferences.save_panel_layout(layout).unwrap();
        let reread = Preferences::load_from(Some(path.clone()));
        assert_eq!(reread.panel_layout(), layout);
        assert_eq!(reread.language(), Some("fr"));
        assert!(reread.dialog_geometries().contains_key("import"));
        // Nothing to write: a missing folder is not an error then.
        let mut nowhere = Preferences::load_from(None);
        nowhere.panels = layout;
        nowhere.save_panel_layout(layout).unwrap();
    }

    /// A garbled block does not spoil the rest of the file.
    #[test]
    fn a_garbled_panels_block_falls_back_to_its_defaults() {
        let (_dir, path) = written(
            r#"{"language":"fr","panels":{"monitors":2,"project":{"collapsed":true},"object":{"detached":"yes"},"script":"x"}}"#,
        );
        let layout = Preferences::load_from(Some(path.clone())).panel_layout();
        assert!(layout.project.collapsed);
        assert!(!layout.object.detached);
        assert_eq!(layout.script, PanelPrefs::default_for(PanelKind::Script));
        let (_dir, path) = written(r#"{"language":"fr","panels":[1]}"#);
        let preferences = Preferences::load_from(Some(path));
        assert_eq!(preferences.panel_layout(), PanelLayout::default());
        assert_eq!(preferences.language(), Some("fr"));
    }

    // -- Main window size (#582, F1) --

    #[test]
    fn the_main_window_size_and_state_round_trip() {
        let (_dir, path) = written(r#"{"language":"fr"}"#);
        let mut preferences = Preferences::load_from(Some(path.clone()));
        assert_eq!(preferences.main_window(), None);
        let geometry = MainWindowGeometry {
            width: 1600.0,
            height: 900.0,
            maximized: true,
        };
        preferences.save_main_window(geometry).unwrap();
        let reread = Preferences::load_from(Some(path));
        assert_eq!(reread.main_window(), Some(geometry));
        assert_eq!(reread.language(), Some("fr"), "the other fields are kept");
    }

    #[test]
    fn an_invalid_or_missing_main_window_block_means_the_default() {
        for text in [
            r#"{"language":"fr"}"#,
            r#"{"main_window":{"width":"wide","height":700,"maximized":false}}"#,
            r#"{"main_window":{"width":10,"height":700,"maximized":false}}"#,
            r#"{"main_window":{"width":1100,"height":99999999,"maximized":false}}"#,
            r#"{"main_window":{"width":1100,"height":700}}"#,
            r#"{"main_window":[1]}"#,
        ] {
            let (_dir, path) = written(text);
            assert_eq!(
                Preferences::load_from(Some(path)).main_window(),
                None,
                "{text}"
            );
        }
        // An invalid geometry is not written either.
        let (_dir, path) = written(r#"{"language":"fr"}"#);
        let mut preferences = Preferences::load_from(Some(path.clone()));
        let bad = MainWindowGeometry {
            width: f32::NAN,
            ..MainWindowGeometry::default()
        };
        preferences.save_main_window(bad).unwrap();
        assert_eq!(Preferences::load_from(Some(path)).main_window(), None);
    }

    // -- Default folders (#148, lot C) --

    use crate::default_folders::FolderKind;

    /// A value of the wrong type or an empty string is "no default"; it spares its
    /// neighbours.
    #[test]
    fn lenient_reads_of_the_default_folders_keep_the_neighbours() {
        let (_dir, path) = written(
            r#"{"folder_import":42,"folder_export":"","folder_projects":"/p","language":"fr"}"#,
        );
        let preferences = Preferences::load_from(Some(path));
        assert_eq!(preferences.default_folder(FolderKind::Import), None);
        assert_eq!(preferences.default_folder(FolderKind::Export), None);
        assert_eq!(preferences.default_folder(FolderKind::Projects), Some("/p"));
        assert_eq!(preferences.language(), Some("fr"));
    }

    /// A Windows path is written and read back byte for byte, the foreign fields
    /// kept; clearing writes an empty text that reads as "none".
    #[test]
    fn a_default_folder_round_trips_byte_for_byte_and_keeps_foreign_fields() {
        let (_dir, path) = written(r#"{"language":"fr","future":{"a":1}}"#);
        let mut preferences = Preferences::load_from(Some(path.clone()));
        preferences
            .save_default_folder(FolderKind::Import, Some(r"C:\Data\x"))
            .unwrap();
        preferences
            .save_default_folder(FolderKind::Projects, Some("~/projets"))
            .unwrap();
        let reread = Preferences::load_from(Some(path.clone()));
        assert_eq!(
            reread.default_folder(FolderKind::Import),
            Some(r"C:\Data\x")
        );
        assert_eq!(
            reread.default_folder(FolderKind::Projects),
            Some("~/projets")
        );
        assert_eq!(reread.language(), Some("fr"));
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains("\"future\""));
        let mut cleared = reread;
        cleared
            .save_default_folder(FolderKind::Import, None)
            .unwrap();
        assert_eq!(
            Preferences::load_from(Some(path)).default_folder(FolderKind::Import),
            None
        );
    }

    #[test]
    fn the_configuration_folder_is_the_parent_of_the_preferences_file() {
        let (dir, path) = written("{}");
        assert_eq!(
            Preferences::load_from(Some(path)).config_folder(),
            Some(dir.path())
        );
        assert_eq!(Preferences::load_from(None).config_folder(), None);
    }
}

#[cfg(test)]
mod object_manager_tests {
    use super::*;

    #[test]
    fn initial_settings_tolerate_missing_incomplete_and_old_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.json");
        let defaults = ObjectManagerSettings::default();
        assert_eq!(
            Preferences::load_from(Some(path.clone())).object_manager_settings(),
            defaults
        );
        for content in ["{corrupted", "{}", r#"{"object_manager_settings":{}}"#] {
            std::fs::write(&path, content).unwrap();
            assert_eq!(
                Preferences::load_from(Some(path.clone())).object_manager_settings(),
                defaults
            );
        }
        std::fs::write(&path, r#"{"object_manager_settings":{"axes_open":true},"object_manager_show_texts":false,"object_manager_show_scales":true}"#).unwrap();
        let settings = Preferences::load_from(Some(path)).object_manager_settings();
        assert_eq!(
            settings,
            ObjectManagerSettings {
                show_scales: true,
                axes_open: true,
                ..defaults
            }
        );
    }

    #[test]
    fn settings_and_reset_preserve_foreign_preferences() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.json");
        std::fs::write(
            &path,
            r#"{"language":"fr","object_manager_open":false,"toolbars":{"bars":[]},"future":42}"#,
        )
        .unwrap();
        let mut preferences = Preferences::load_from(Some(path.clone()));
        let defaults = ObjectManagerSettings::default();
        let settings = ObjectManagerSettings {
            show_scales: true,
            show_titles: false,
            show_objects: false,
            graph_open: false,
            layers_open: false,
            plots_open: false,
            axes_open: true,
            titles_open: true,
            objects_open: false,
        };
        for expected in [settings, defaults] {
            preferences.save_object_manager_settings(expected).unwrap();
            let loaded = Preferences::load_from(Some(path.clone()));
            assert_eq!(loaded.object_manager_settings(), expected);
            assert_eq!(loaded.language(), Some("fr"));
            assert!(!loaded.object_manager_open());
            assert_eq!(loaded.toolbars(), Some(&serde_json::json!({"bars":[]})));
            let document: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            assert_eq!(document["future"], 42);
            assert_eq!(document["object_manager_show_scales"], expected.show_scales);
        }
    }
    #[test]
    fn remembered_open_state_without_losing_language_toolbars_and_unknown_fields() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.json");
        std::fs::write(
            &path,
            r#"{"language":"fr","toolbars":{"bars":[]},"future":42}"#,
        )
        .unwrap();
        let mut preferences = Preferences::load_from(Some(path.clone()));
        assert!(preferences.object_manager_open());
        preferences.save_object_manager_open(true).unwrap();
        preferences.save_language("en").unwrap();
        let reread = Preferences::load_from(Some(path.clone()));
        assert!(reread.object_manager_open());
        assert_eq!(reread.language(), Some("en"));
        assert_eq!(reread.toolbars(), Some(&serde_json::json!({"bars":[]})));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(&path).unwrap())
                .unwrap()["future"],
            42
        );
        preferences.save_object_manager_open(false).unwrap();
        assert!(!Preferences::load_from(Some(path)).object_manager_open());
    }

    #[test]
    fn scales_hidden_by_default_and_toggle_remembered() {
        assert!(!Preferences::load_from(None).object_manager_show_scales());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.json");
        std::fs::write(&path, r#"{"language":"fr"}"#).unwrap();
        let mut preferences = Preferences::load_from(Some(path.clone()));
        assert!(!preferences.object_manager_show_scales());
        preferences.save_object_manager_show_scales(true).unwrap();
        let reread = Preferences::load_from(Some(path));
        assert!(reread.object_manager_show_scales());
    }

    /// #162: SVG text by default; the choice of outlines is remembered from one
    /// session to the next, without overwriting the other preferences.
    #[test]
    fn the_length_unit_is_remembered_and_defaults_to_centimetres() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.json");
        std::fs::write(&path, r#"{"language":"fr","length_unit":"furlong"}"#).unwrap();
        let mut prefs = Preferences::load_from(Some(path.clone()));
        assert_eq!(prefs.length_unit(), LengthUnit::Cm, "unknown: the default");
        std::fs::write(&path, r#"{"length_unit":42}"#).unwrap();
        assert_eq!(
            Preferences::load_from(Some(path.clone())).length_unit(),
            LengthUnit::Cm,
            "wrong type: the default"
        );
        prefs.save_length_unit(LengthUnit::Mm).unwrap();
        assert_eq!(
            Preferences::load_from(Some(path)).length_unit(),
            LengthUnit::Mm
        );
    }

    #[test]
    fn the_svg_text_mode_is_remembered_and_defaults_to_text() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.json");
        std::fs::write(&path, r#"{"language":"fr","svg_text":"anything"}"#).unwrap();
        let mut prefs = Preferences::load_from(Some(path.clone()));
        assert_eq!(prefs.svg_text_mode(), SvgTextMode::Text);
        prefs.save_svg_text_mode(SvgTextMode::Outlines).unwrap();
        let reread = Preferences::load_from(Some(path.clone()));
        assert_eq!(reread.svg_text_mode(), SvgTextMode::Outlines);
        assert_eq!(reread.language(), Some("fr"));
        prefs.save_svg_text_mode(SvgTextMode::Text).unwrap();
        assert_eq!(
            Preferences::load_from(Some(path)).svg_text_mode(),
            SvgTextMode::Text
        );
    }

    /// B1 (#316): one billion cells with no preference, round trip, bounds, and
    /// passing to the session caps.
    #[test]
    fn the_cell_budget_defaults_to_one_billion_and_is_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.json");
        std::fs::write(&path, r#"{"language":"fr"}"#).unwrap();
        let mut prefs = Preferences::load_from(Some(path.clone()));
        assert_eq!(prefs.max_cells_m(), 1000);
        assert_eq!(prefs.load_limits().max_cells, 1_000_000_000);
        prefs.save_max_cells_m(50).unwrap();
        let reread = Preferences::load_from(Some(path.clone()));
        assert_eq!(reread.max_cells_m(), 50);
        assert_eq!(reread.load_limits().max_cells, 50_000_000);
        assert_eq!(reread.language(), Some("fr"));
        prefs.save_max_cells_m(0).unwrap();
        assert_eq!(prefs.max_cells_m(), MIN_MAX_CELLS_M);
        prefs.save_max_cells_m(u32::MAX).unwrap();
        assert_eq!(prefs.max_cells_m(), MAX_MAX_CELLS_M);
        std::fs::write(&path, r#"{"max_cells_m":"a lot"}"#).unwrap();
        assert_eq!(Preferences::load_from(Some(path)).max_cells_m(), 1000);
    }

    /// A2 (#316): 512 MB with no preference, round trip, bounds.
    #[test]
    fn the_size_cap_defaults_to_512_mb_and_is_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.json");
        std::fs::write(&path, r#"{"language":"fr"}"#).unwrap();
        let mut prefs = Preferences::load_from(Some(path.clone()));
        assert_eq!(prefs.max_file_mb(), 512);
        assert_eq!(prefs.max_file_bytes(), 512 * 1024 * 1024);
        prefs.save_max_file_mb(64).unwrap();
        let reread = Preferences::load_from(Some(path.clone()));
        assert_eq!(reread.max_file_mb(), 64);
        assert_eq!(reread.language(), Some("fr"));
        // Out of bounds: brought within them, on write as on read.
        prefs.save_max_file_mb(1).unwrap();
        assert_eq!(prefs.max_file_mb(), MIN_MAX_FILE_MB);
        prefs.save_max_file_mb(u32::MAX).unwrap();
        assert_eq!(prefs.max_file_mb(), MAX_MAX_FILE_MB);
        std::fs::write(&path, r#"{"max_file_mb":0}"#).unwrap();
        assert_eq!(
            Preferences::load_from(Some(path.clone())).max_file_mb(),
            MIN_MAX_FILE_MB
        );
        std::fs::write(&path, r#"{"max_file_mb":"a lot"}"#).unwrap();
        assert_eq!(Preferences::load_from(Some(path)).max_file_mb(), 512);
    }

    #[test]
    fn copy_formats_read_back_in_their_order() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("preferences.json");
        let mut prefs = Preferences::load_from(Some(path.clone()));
        assert_eq!(prefs.copy_formats(), default_copy_formats());
        let chosen = [
            CopyFormatEntry {
                format: CopyFormat::Pdf,
                on: true,
            },
            CopyFormatEntry {
                format: CopyFormat::Svg,
                on: false,
            },
            CopyFormatEntry {
                format: CopyFormat::Png,
                on: true,
            },
            CopyFormatEntry {
                format: CopyFormat::Object,
                on: false,
            },
        ];
        prefs.save_copy_formats(&chosen).unwrap();
        assert_eq!(
            Preferences::load_from(Some(path)).copy_formats(),
            chosen.as_slice()
        );
    }

    #[test]
    fn a_damaged_format_list_is_repaired() {
        let png_only = [CopyFormatEntry {
            format: CopyFormat::Png,
            on: false,
        }];
        let repaired = normalize_copy_formats(&png_only);
        assert_eq!(repaired.len(), 4, "the missing formats come back");
        assert_eq!(repaired[0].format, CopyFormat::Png);
        assert_eq!(repaired[3].format, CopyFormat::Object, "the object last");
        assert!(
            repaired.iter().any(|e| e.on && e.format.is_image()),
            "at least one image offered"
        );
        let duplicate = [png_only[0], png_only[0]];
        assert_eq!(normalize_copy_formats(&duplicate).len(), 4);

        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("preferences.json");
        std::fs::write(&path, r#"{"copy_formats":"anything"}"#).unwrap();
        assert_eq!(
            Preferences::load_from(Some(path)).copy_formats(),
            default_copy_formats()
        );
    }

    /// An entry this version does not know (a "data" row written during a trial
    /// of #661, or by a newer version) is skipped silently: the known ones keep
    /// their order and state, and the OLE object row is appended unticked
    /// (witness: parse the list strictly again).
    #[test]
    fn an_unknown_copy_format_entry_is_skipped() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("preferences.json");
        std::fs::write(
            &path,
            r#"{"copy_formats":[{"format":"data","on":true},{"format":"pdf","on":true},{"format":"svg","on":false},{"format":"hologram","on":true},{"format":"png","on":true}]}"#,
        )
        .unwrap();
        let read = Preferences::load_from(Some(path)).copy_formats().to_vec();
        let state: Vec<_> = read.iter().map(|e| (e.format, e.on)).collect();
        assert_eq!(
            state,
            [
                (CopyFormat::Pdf, true),
                (CopyFormat::Svg, false),
                (CopyFormat::Png, true),
                (CopyFormat::Object, false)
            ]
        );
    }

    /// An older preferences file (three images) gets the object appended,
    /// unticked (witness: insert it first or ticked); the images keep their
    /// order and state. A listed object entry is moved to the end, keeping its state
    /// or not. A new install: the three images, then the object unticked (#661).
    #[test]
    fn an_old_three_format_list_gets_the_object_last_unticked() {
        let on = |format| CopyFormatEntry { format, on: true };
        let old = [
            on(CopyFormat::Pdf),
            CopyFormatEntry {
                format: CopyFormat::Svg,
                on: false,
            },
            on(CopyFormat::Png),
        ];
        let state: Vec<_> = normalize_copy_formats(&old)
            .iter()
            .map(|e| (e.format, e.on))
            .collect();
        assert_eq!(
            state,
            [
                (CopyFormat::Pdf, true),
                (CopyFormat::Svg, false),
                (CopyFormat::Png, true),
                (CopyFormat::Object, false)
            ]
        );
        let placed = [
            on(CopyFormat::Svg),
            on(CopyFormat::Object),
            on(CopyFormat::Png),
            on(CopyFormat::Pdf),
        ];
        let moved: Vec<_> = normalize_copy_formats(&placed)
            .iter()
            .map(|e| (e.format, e.on))
            .collect();
        assert_eq!(
            moved,
            [
                (CopyFormat::Svg, true),
                (CopyFormat::Png, true),
                (CopyFormat::Pdf, true),
                (CopyFormat::Object, true)
            ],
            "the object stays last, with its state"
        );
        let defaults: Vec<_> = default_copy_formats()
            .iter()
            .map(|e| (e.format, e.on))
            .collect();
        assert_eq!(
            defaults,
            [
                (CopyFormat::Svg, true),
                (CopyFormat::Png, true),
                (CopyFormat::Pdf, true),
                (CopyFormat::Object, false)
            ]
        );
    }

    /// The OLE object is never "a format offered": with every image unticked
    /// the first image of the list is ticked again, whatever the object says
    /// (witness: count the object in the check).
    #[test]
    fn at_least_one_image_stays_offered_whatever_the_object_says() {
        let entry = |format, on| CopyFormatEntry { format, on };
        let list = [
            entry(CopyFormat::Object, true),
            entry(CopyFormat::Svg, false),
            entry(CopyFormat::Png, false),
            entry(CopyFormat::Pdf, false),
        ];
        let state: Vec<_> = normalize_copy_formats(&list)
            .iter()
            .map(|e| (e.format, e.on))
            .collect();
        assert_eq!(
            state,
            [
                (CopyFormat::Svg, true),
                (CopyFormat::Png, false),
                (CopyFormat::Pdf, false),
                (CopyFormat::Object, true)
            ]
        );
    }

    #[test]
    fn a_copy_format_list_that_is_not_an_array_gives_the_defaults() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("preferences.json");
        std::fs::write(&path, r#"{"copy_formats":{"format":"pdf","on":true}}"#).unwrap();
        assert_eq!(
            Preferences::load_from(Some(path)).copy_formats(),
            default_copy_formats()
        );
    }

    /// Autosave (#317): on and 5 minutes by default, period brought back to 1–60,
    /// unreadable value: the default; round trip.
    ///
    #[test]
    fn autosave_has_its_defaults_and_bounds() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.json");
        let parse_json = |json: &str| {
            std::fs::write(&path, json).unwrap();
            let prefs = Preferences::load_from(Some(path.clone()));
            (prefs.autosave(), prefs.autosave_minutes())
        };
        assert_eq!(parse_json("{}"), (true, 5), "missing: on, 5 minutes");
        assert_eq!(parse_json(r#"{"autosave_minutes":0}"#), (true, 1));
        assert_eq!(parse_json(r#"{"autosave_minutes":999}"#), (true, 60));
        assert_eq!(
            parse_json(r#"{"autosave_minutes":"x","autosave":"x"}"#),
            (true, 5)
        );
        assert_eq!(parse_json(r#"{"autosave":false}"#), (false, 5));

        let _ = std::fs::remove_file(&path);
        let mut prefs = Preferences::load_from(Some(path.clone()));
        prefs.save_autosave(false).unwrap();
        prefs.save_autosave_minutes(15).unwrap();
        let reread = Preferences::load_from(Some(path));
        assert_eq!((reread.autosave(), reread.autosave_minutes()), (false, 15));
        prefs.save_autosave_minutes(0).unwrap();
        assert_eq!(prefs.autosave_minutes(), 1);
        prefs.save_autosave_minutes(u32::MAX).unwrap();
        assert_eq!(prefs.autosave_minutes(), 60);
    }
}
