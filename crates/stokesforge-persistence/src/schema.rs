//! Transport structures ("on-disk schema"), private to the crate.
//!
//! This module does **not** know `stokesforge-core` the other way round: it is
//! `convert.rs` that knows how to build a `NodeRecord` from a `Node` and
//! the reverse, never the other way. The schema is deliberately
//! independent of the in-memory model (see the crate doc): it evolves according to the
//! version rule of `docs/persistence.md` (additive `#[serde(default)]`
//! fields; removal or rename = new version, with
//! migration) without ever deriving `Serialize` on
//! the types of `stokesforge-core`.
//!
//! All these structures are serialized **as named maps**
//! (`rmp_serde::to_vec_named`), which makes the file self-describing: a
//! field missing at read takes its default value (`#[serde(default)]`,
//! to be added on every field created after version 1) and a field unknown at
//! read is silently ignored — this is the mechanism that will make it possible
//! to add data (for example a graph specification) without
//! breaking the files already written.
//!
//! Until now this mechanism only covered the **fields** — not the
//! **variants** of the externally-tagged enums (`KindRecord`, `PlotTypeRecord`,
//! …): an unknown variant made the whole enum that carries it fail, hence
//! the whole node, hence the whole file (C5, level 2,
//! `guide-de-correction-robustesse.md` §F3). `KindRecord` and `PlotTypeRecord`
//! now write `Serialize`/`Deserialize` by hand (see
//! `unknown.rs`) to capture an unknown variant in an
//! `Unknown` variant rather than propagating the failure.

use serde::{Deserialize, Serialize};
use stokesforge_plot::RawVariant;

use crate::unknown::{deserialize_with_fallback, serialize_raw_variant};

/// File signature: the first four bytes, even before the version
/// number.
pub(crate) const MAGIC: &[u8; 4] = b"STKF";

/// Newest version number of the format that this reader/writer can produce and
/// understand. A file whose version number is higher is
/// refused without its body being read (`PersistenceError::UnsupportedVersion`).
/// The number a file is written with is [`FileBody::format_version`].
pub(crate) const FORMAT_VERSION: u32 = 2;

/// Body of the file (after the magic header + version): a complete
/// `Project`, flat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct FileBody {
    /// Identifier of the root node.
    pub(crate) root: u64,
    /// Persisted value of the identifier counter (`Project::next_id_hint`).
    pub(crate) next_id_hint: u64,
    /// All the nodes of the tree, in pre-order from the root — this
    /// order is what makes two saves of the same project identical
    /// byte for byte.
    pub(crate) nodes: Vec<NodeRecord>,
    /// Colors saved in the project, by usage
    /// (`stokesforge_plot::SavedColors`, carried by the tree). Absent from
    /// files written before they were added: `#[serde(default)]` brings them back to
    /// empty lists. Placed before `window_geometries` and `save_counter`,
    /// for the same reason as theirs (see below).
    #[serde(default)]
    pub(crate) saved_colors: SavedColorsRecord,
    /// Graph themes saved in the project (#540), in order, each a name and a
    /// `PlotSpecRecord` (`crate::themes`). Absent from earlier files: empty
    /// list. Undecodable or nameless records are dropped at read and the list is
    /// cut at `MAX_THEMES` (invariant 10). Placed before `window_geometries` and
    /// `save_counter`, for the same reason as `saved_colors`.
    #[serde(default, deserialize_with = "crate::themes::lenient_records")]
    pub(crate) project_themes: Vec<crate::themes::ThemeRecord>,
    /// Analysis calculations (#181). Absent from earlier files: empty
    /// list. Placed before `window_geometries` and `save_counter`, for the same
    /// reason as `saved_colors`.
    #[serde(default)]
    pub(crate) calculations: Vec<crate::calculations::CalculationRecord>,
    #[serde(default)]
    pub(crate) correction_traces: Vec<crate::calculations::CorrectionTraceRecord>,
    /// Linked transposed sheets (#253). Absent from earlier files:
    /// empty list. Placed before `window_geometries` and `save_counter`, for the
    /// same reason as `calculations`.
    #[serde(default)]
    pub(crate) transposes: Vec<crate::transposes::TransposeRecord>,
    /// Folders shown in manual order in the Project Manager (#425), by raw
    /// identifier. Absent from earlier files (`#[serde(default)]`: every folder
    /// is automatic, shown sorted). A key that is not a folder is dropped at
    /// read (invariant 10). Placed before `window_geometries` and `save_counter`,
    /// for the same reason as `transposes`. An older version that re-saves the
    /// file loses these orders (additive field, invariant 12).
    #[serde(default)]
    pub(crate) manual_order_folders: Vec<u64>,
    /// Geometry of the windows (position/size), by node identifier —
    /// block **separate from the undoable tree** (see the head doc of
    /// `stokesforge-session`: the geometry does not live in `Project`, never goes
    /// through a command, and never appears in `nodes` above).
    /// Absent from files written before this block was added:
    /// `#[serde(default)]` then brings it back to an empty table, which is the
    /// intended behavior — an old file described no window position,
    /// there is nothing to recover. The keys are raw `NodeId`s,
    /// as everywhere else in this schema (`root`, `parent`, …); a key
    /// that matches no node of `nodes` (corrupted file, or node
    /// deleted by a third-party tool without purging its geometry) is silently
    /// filtered at load rather than making the whole
    /// file fail (invariant 10: a data defect degrades, it does not
    /// crash) — see `load_with_geometries`. Placed **before** `save_counter`
    /// below: `tests/roundtrip.rs` (`saving_over_an_existing_valid_file_replaces_it_atomically`)
    /// relies on only the last byte of the file changing between two
    /// successive saves, which assumes that `save_counter` stays the
    /// very last serialized field.
    #[serde(default)]
    pub(crate) window_geometries: std::collections::BTreeMap<u64, WindowGeometryRecord>,
    /// Width of the columns of a sheet (#325), in logical points, by
    /// column identifier — same status as `window_geometries`: block
    /// **outside the undoable tree**, absent from earlier files
    /// (`#[serde(default)]`: empty table, the columns take the default
    /// width), raw `NodeId` keys bounded by `check_node_id`. At read,
    /// a key without a node and a value that is not a strictly positive
    /// finite real are dropped one by one (invariant 10). Placed **before**
    /// `save_counter`, which stays the last serialized field (see above).
    #[serde(default)]
    pub(crate) column_widths: std::collections::BTreeMap<u64, f32>,
    /// The graph a document of another program shows (#577): written ONLY by a
    /// graph payload (Copy Graph with Data, Include data, an update of the
    /// "edit this object" mode), never by an ordinary save, whose bytes stay
    /// what they were. Absent, or not naming a graph: the reader takes the
    /// first graph in project order (`graph_payload::decode_document`).
    /// Placed before `save_counter`, like the other additive fields.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) document_graph: Option<u64>,
    /// Save counter of the file (B8,
    /// `guide-de-correction-robustesse.md` §F2): incremented at each successful
    /// `save`. This is what lets `save` detect that another writer
    /// modified the file since the last load/save of this
    /// process, without confusing two distinct instances loaded from the same
    /// file. Absent from files written before 2026-09-11:
    /// `#[serde(default)]` then brings it back to 0, which is the intended
    /// behavior — a file without a counter has no reader anyway that
    /// retains one.
    #[serde(default)]
    pub(crate) save_counter: u64,
}

/// [`stokesforge_plot::SavedColors`], flat. Each list is bounded at
/// read (`SavedColors::bounded`), a file not being bounded.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(crate) struct SavedColorsRecord {
    #[serde(default)]
    pub(crate) curves: Vec<String>,
    #[serde(default)]
    pub(crate) text: Vec<String>,
    #[serde(default)]
    pub(crate) backgrounds: Vec<String>,
    /// Saved color gradients (#178). Absent from earlier files.
    #[serde(default)]
    pub(crate) gradients: Vec<SavedGradientRecord>,
}

/// [`stokesforge_plot::SavedGradient`], flat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SavedGradientRecord {
    pub(crate) name: String,
    pub(crate) stops: Vec<String>,
}

/// A node of the tree, flat (membership in the children of a parent is
/// rebuilt by `Tree::from_nodes`, not carried twice here — except for
/// containers, where the order of the children must be persisted explicitly).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct NodeRecord {
    /// Identifier of the node.
    pub(crate) id: u64,
    /// Short name.
    pub(crate) name: String,
    /// Identifier of the parent, `None` for the root.
    pub(crate) parent: Option<u64>,
    /// Kind and own content.
    pub(crate) kind: KindRecord,
}

/// Kind of a node, flat. "Externally tagged" enum (the
/// default behavior of `serde`): each value serializes as
/// a single-key map (the name of the variant) whose value is the
/// content — this is what keeps the file self-describing down to its
/// enums.
///
/// `Serialize`/`Deserialize` are written by hand, not derived (C5, level
/// 2, `guide-de-correction-robustesse.md` §F3 — see `unknown.rs` for the
/// mechanism): a variant that this reader does not know becomes
/// [`KindRecord::Unknown`] instead of making the whole file fail.
// The `Graph` record carries a whole `PlotSpecRecord`, much bigger than the other
// kinds; a record lives only while a file is read or written, so boxing it would
// add an indirection for nothing (#545, #550).
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum KindRecord {
    /// Folder.
    Folder {
        /// Ordered children.
        children: Vec<u64>,
    },
    /// Workbook.
    Workbook {
        /// Sheets, in tab order.
        sheets: Vec<u64>,
        hidden: bool,
        /// Window label.
        label: String,
        /// Window comment.
        comment: String,
    },
    /// Worksheet.
    Worksheet {
        /// Columns, from left to right.
        columns: Vec<u64>,
        /// Base of the automatic name of an untouched import sheet (#488):
        /// present = the sheet carries the mark. Additive side field, written
        /// only when set and absent from earlier files (`#[serde(default)]`:
        /// no mark). A reader that does not know it keeps the sheet.
        raw_modified_base: Option<String>,
    },
    /// Data column.
    Column {
        /// Data type.
        column_type: TypeRecord,
        /// Plot role.
        role: RoleRecord,
        /// Displayed unit.
        unit: String,
        /// Long name / description.
        long_name: String,
        /// Comment.
        comment: String,
        /// Display format.
        display_format: String,
        /// Values of the column.
        values: ValuesRecord,
        /// Modification counter of the data (`Column::version`). Absent
        /// from files written before 2026-09-10: `KindRecordKnown` (further
        /// down) brings this field back to 0 via `#[serde(default)]`, which is the
        /// intended behavior — a file without a counter has no reader anyway
        /// that retains one.
        version: u64,
        /// Calculation formula (`ColumnMeta::formula`), `None` for an ordinary
        /// column: text fragments and **identifiers** of the columns read
        /// (#321), never position letters. Field `formula_parts`,
        /// absent from earlier files: `KindRecordKnown` brings it back to
        /// `None` via `#[serde(default)]`. The old `formula` field (text
        /// in letters, from before #321) is no longer read — the format does not have to stay
        /// compatible during development: the column loads with its values
        /// and without a formula. The values present in `values` above are
        /// treated as a cache: `stokesforge-session::actor` triggers a
        /// recalculation after every load (see its head doc), so a
        /// disagreement between a file written by a third party and what the formula
        /// would recalculate does not survive the first `load`.
        formula_parts: Option<Vec<FormulaPartRecord>>,
        /// The parts of the formula that read a column of **another sheet**
        /// (#403): part index, sheet identifier, prefix flag. Additive side
        /// field, written only when non-empty and absent from earlier files
        /// (`#[serde(default)]`: no remote reference). A reader that does not
        /// know it sees the part as a column outside its sheet: `#REF`.
        formula_remote: Vec<RemoteRefRecord>,
        /// Metadata of the original file (`ColumnMeta::file_metadata`),
        /// key / value pairs in order. Absent from files written
        /// before this field: `KindRecordKnown` brings them back to an empty list.
        file_metadata: Vec<(String, String)>,
        /// Original header lines of the column (`ColumnMeta::original_header`,
        /// #565): additive side field, written only when non-empty and absent
        /// from earlier files (`#[serde(default)]`: none).
        original_header: Vec<(String, String)>,
        /// Free note of the column (`ColumnMeta::note`, #565): additive side
        /// field, written only when non-empty, absent from earlier files.
        note: String,
        /// The column came from an import (`ColumnMeta::imported`, #633):
        /// additive side field, written only when `true`, absent from
        /// earlier files (`false`; `KindRecordKnown` sets it to `true` when
        /// such a file still carries the old `import_source`).
        imported: bool,
        /// Value of the special x' row (`ColumnMeta::x_prime`, #164).
        /// Absent from earlier files: `None`.
        x_prime: Option<f64>,
        /// Notes the extensions keep about the column (#616): additive side
        /// field, written only when non-empty and absent from earlier files
        /// (`#[serde(default)]`: no notes). A reader that does not know it
        /// ignores it (and loses it if it re-saves the file).
        extension_notes: ExtensionNotesRecord,
    },
    /// Graph.
    Graph {
        hidden: bool,
        /// Window label.
        label: String,
        /// Window comment.
        comment: String,
        /// Description of the graph (`PlotSpec`). Absent from files written
        /// before phase R3: `KindRecordKnown` brings this field back to
        /// [`PlotSpecRecord::default`] via `#[serde(default)]`, which converts
        /// to the `PlotSpec::default()` of `stokesforge-plot` (one panel,
        /// no series) — exactly what a file without a spec already described
        /// in memory before this phase.
        spec: PlotSpecRecord,
    },
    /// Note.
    Note {
        hidden: bool,
        /// Window label.
        label: String,
        /// Window comment.
        comment: String,
        /// Text of the note.
        text: String,
    },
    /// Script Settings (#548): raw TOML text, opaque for the schema.
    ScriptSettings {
        hidden: bool,
        /// Window label.
        label: String,
        /// Window comment.
        comment: String,
        /// Raw TOML text.
        text: String,
    },
    /// Kind of node that none of the variants above names: a
    /// newer version of StokesForge wrote this file. Raw name and content,
    /// kept for a faithful rewrite.
    Unknown(RawVariant),
}

/// Strict mirror of [`KindRecord`], without [`KindRecord::Unknown`]: it is the
/// schema that a file written by this reader can produce. `unknown.rs`
/// uses it to *try* the strict decoding before falling back on
/// [`KindRecord::Unknown`] — see the head doc of this module.
// The `Graph` record carries a whole `PlotSpecRecord`, much bigger than the other
// kinds; a record lives only while a file is read or written, so boxing it would
// add an indirection for nothing (#545, #550).
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
enum KindRecordKnown {
    Folder {
        children: Vec<u64>,
    },
    Workbook {
        sheets: Vec<u64>,
        #[serde(default)]
        hidden: bool,
        label: String,
        comment: String,
    },
    Worksheet {
        columns: Vec<u64>,
        #[serde(default)]
        raw_modified_base: Option<String>,
    },
    Column {
        column_type: TypeRecord,
        role: RoleRecord,
        unit: String,
        long_name: String,
        comment: String,
        display_format: String,
        values: ValuesRecord,
        #[serde(default)]
        version: u64,
        #[serde(default)]
        formula_parts: Option<Vec<FormulaPartRecord>>,
        #[serde(default)]
        formula_remote: Vec<RemoteRefRecord>,
        #[serde(default)]
        file_metadata: Vec<(String, String)>,
        #[serde(default)]
        original_header: Vec<(String, String)>,
        #[serde(default)]
        note: String,
        /// The old column source (removed in #633): read and ignored, but
        /// its presence marks the column as imported.
        #[serde(default)]
        import_source: Option<serde::de::IgnoredAny>,
        #[serde(default)]
        imported: bool,
        #[serde(default)]
        x_prime: Option<f64>,
        #[serde(default)]
        extension_notes: ExtensionNotesRecord,
    },
    Graph {
        #[serde(default)]
        hidden: bool,
        label: String,
        comment: String,
        #[serde(default)]
        spec: PlotSpecRecord,
    },
    Note {
        #[serde(default)]
        hidden: bool,
        label: String,
        comment: String,
        text: String,
    },
    ScriptSettings {
        #[serde(default)]
        hidden: bool,
        label: String,
        comment: String,
        text: String,
    },
}

impl From<KindRecordKnown> for KindRecord {
    fn from(value: KindRecordKnown) -> Self {
        match value {
            KindRecordKnown::Folder { children } => KindRecord::Folder { children },
            KindRecordKnown::Workbook {
                sheets,
                hidden,
                label,
                comment,
            } => KindRecord::Workbook {
                sheets,
                hidden,
                label,
                comment,
            },
            KindRecordKnown::Worksheet {
                columns,
                raw_modified_base,
            } => KindRecord::Worksheet {
                columns,
                raw_modified_base,
            },
            KindRecordKnown::Column {
                column_type,
                role,
                unit,
                long_name,
                comment,
                display_format,
                values,
                version,
                formula_parts,
                formula_remote,
                file_metadata,
                original_header,
                note,
                import_source,
                imported,
                x_prime,
                extension_notes,
            } => KindRecord::Column {
                column_type,
                role,
                unit,
                long_name,
                comment,
                display_format,
                values,
                version,
                formula_parts,
                formula_remote,
                file_metadata,
                original_header,
                note,
                imported: imported || import_source.is_some(),
                x_prime,
                extension_notes,
            },
            KindRecordKnown::Graph {
                hidden,
                label,
                comment,
                spec,
            } => KindRecord::Graph {
                hidden,
                label,
                comment,
                spec,
            },
            KindRecordKnown::Note {
                hidden,
                label,
                comment,
                text,
            } => KindRecord::Note {
                hidden,
                label,
                comment,
                text,
            },
            KindRecordKnown::ScriptSettings {
                hidden,
                label,
                comment,
                text,
            } => KindRecord::ScriptSettings {
                hidden,
                label,
                comment,
                text,
            },
        }
    }
}

impl From<RawVariant> for KindRecord {
    fn from(value: RawVariant) -> Self {
        KindRecord::Unknown(value)
    }
}

impl<'de> Deserialize<'de> for KindRecord {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        deserialize_with_fallback::<D, KindRecordKnown, KindRecord>(deserializer)
    }
}

/// A fragment of a column formula (`stokesforge_core::FormulaPart`):
/// typed text, or the raw identifier of the column read (#321).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) enum FormulaPartRecord {
    /// Operators, numbers, spaces, parentheses, as typed.
    Text(String),
    /// Identifier of a column read; bounded at read (`MAX_NODE_ID`).
    Column(u64),
}

/// A part of a formula that reads a column of another sheet
/// (`stokesforge_core::RemoteRef`, #403).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct RemoteRefRecord {
    /// Index of the part in `formula_parts`; must be a `Column` part.
    pub part: u64,
    /// Identifier of the sheet the column is read in; bounded at read.
    pub sheet: u64,
    /// True if the user wrote the sheet prefix.
    pub prefixed: bool,
}

/// The notes of every extension about one column (#616): extension name to
/// setting name to value.
pub(crate) type ExtensionNotesRecord =
    std::collections::BTreeMap<String, std::collections::BTreeMap<String, NoteValueRecord>>;

/// A note value (`stokesforge_core::NoteValue`): written as a plain MessagePack
/// number or string. A value of a kind this reader does not know (a later
/// version) reads as [`NoteValueRecord::Other`] and is dropped at conversion:
/// the loss is bounded to that one value, never to the column or the file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum NoteValueRecord {
    /// A number.
    Number(f64),
    /// A text.
    Text(String),
    /// Anything else: kept out of the model.
    #[serde(skip_serializing)]
    Other(rmpv::Value),
}

/// Mirror of [`KindRecord`] **by reference**: serializes a known
/// variant without cloning its content — in particular the bytes of a
/// `Float` column, potentially large, which `Serialize` only needs to
/// read.
#[derive(Serialize)]
enum KindRecordRef<'a> {
    Folder {
        children: &'a [u64],
    },
    Workbook {
        sheets: &'a [u64],
        hidden: bool,
        label: &'a str,
        comment: &'a str,
    },
    Worksheet {
        columns: &'a [u64],
        #[serde(skip_serializing_if = "Option::is_none")]
        raw_modified_base: &'a Option<String>,
    },
    Column {
        column_type: TypeRecord,
        role: RoleRecord,
        unit: &'a str,
        long_name: &'a str,
        comment: &'a str,
        display_format: &'a str,
        values: &'a ValuesRecord,
        version: u64,
        formula_parts: &'a Option<Vec<FormulaPartRecord>>,
        #[serde(skip_serializing_if = "<[RemoteRefRecord]>::is_empty")]
        formula_remote: &'a [RemoteRefRecord],
        file_metadata: &'a Vec<(String, String)>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        original_header: &'a Vec<(String, String)>,
        #[serde(skip_serializing_if = "str::is_empty")]
        note: &'a str,
        #[serde(skip_serializing_if = "is_false")]
        imported: bool,
        x_prime: Option<f64>,
        #[serde(skip_serializing_if = "ExtensionNotesRecord::is_empty")]
        extension_notes: &'a ExtensionNotesRecord,
    },
    Graph {
        hidden: bool,
        label: &'a str,
        comment: &'a str,
        spec: &'a PlotSpecRecord,
    },
    Note {
        hidden: bool,
        label: &'a str,
        comment: &'a str,
        text: &'a str,
    },
    ScriptSettings {
        hidden: bool,
        label: &'a str,
        comment: &'a str,
        text: &'a str,
    },
}

impl Serialize for KindRecord {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match self {
            KindRecord::Folder { children } => {
                KindRecordRef::Folder { children }.serialize(serializer)
            }
            KindRecord::Workbook {
                sheets,
                hidden,
                label,
                comment,
            } => KindRecordRef::Workbook {
                sheets,
                hidden: *hidden,
                label,
                comment,
            }
            .serialize(serializer),
            KindRecord::Worksheet {
                columns,
                raw_modified_base,
            } => KindRecordRef::Worksheet {
                columns,
                raw_modified_base,
            }
            .serialize(serializer),
            KindRecord::Column {
                column_type,
                role,
                unit,
                long_name,
                comment,
                display_format,
                values,
                version,
                formula_parts,
                formula_remote,
                file_metadata,
                original_header,
                note,
                imported,
                x_prime,
                extension_notes,
            } => KindRecordRef::Column {
                column_type: *column_type,
                role: *role,
                unit,
                long_name,
                comment,
                display_format,
                values,
                version: *version,
                formula_parts,
                formula_remote,
                file_metadata,
                original_header,
                note,
                imported: *imported,
                x_prime: *x_prime,
                extension_notes,
            }
            .serialize(serializer),
            KindRecord::Graph {
                hidden,
                label,
                comment,
                spec,
            } => KindRecordRef::Graph {
                hidden: *hidden,
                label,
                comment,
                spec,
            }
            .serialize(serializer),
            KindRecord::Note {
                hidden,
                label,
                comment,
                text,
            } => KindRecordRef::Note {
                hidden: *hidden,
                label,
                comment,
                text,
            }
            .serialize(serializer),
            KindRecord::ScriptSettings {
                hidden,
                label,
                comment,
                text,
            } => KindRecordRef::ScriptSettings {
                hidden: *hidden,
                label,
                comment,
                text,
            }
            .serialize(serializer),
            KindRecord::Unknown(raw) => serialize_raw_variant(raw, serializer),
        }
    }
}

/// Data type of a column, flat.
///
/// `Mixed` only exists since the mixed-type columns. A file that
/// carries one stays readable by an **older** reader, but not
/// entirely: that reader does not know the variant name, its strict
/// decoding of `KindRecordKnown::Column` fails, and `unknown.rs`
/// files the node as [`KindRecord::Unknown`] — the loss is bounded to this
/// column, the rest of the project opens, and a rewrite restores it
/// identically (b20). This is exactly the degradation mechanism described at the
/// head of this module, applied here without any code of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum TypeRecord {
    /// Numeric.
    Numeric,
    /// Date-time.
    DateTime,
    /// Mixed types: the type is carried by the cell.
    Mixed,
}

/// Plot role of a column, flat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum RoleRecord {
    /// Abscissa.
    X,
    /// Ordinate.
    Y,
    /// Abscissa of the second layer (#167).
    X2,
    /// Ordinate of the second layer (#167).
    Y2,
    /// Abscissa of the third layer (#168).
    X3,
    /// Ordinate of the third layer (#168).
    Y3,
    /// Abscissa of the fourth layer (#168).
    X4,
    /// Ordinate of the fourth layer (#168).
    Y4,
    /// Third axis.
    Z,
    /// Error bar in X.
    XError,
    /// Error bar in Y.
    YError,
    /// Text label.
    Label,
    /// No plot role.
    None,
}

/// Values of a column, flat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) enum ValuesRecord {
    /// Concatenated little-endian `f64` (8 bytes each, `NaN` preserved bit for
    /// bit): one raw byte per byte of data, never a MessagePack
    /// array of elements — this is what keeps the file size
    /// proportional to the data rather than to their encoding.
    Float(#[serde(with = "serde_bytes")] Vec<u8>),
    /// Mixed-type column, in **three parallel arrays** rather than an
    /// array of enums.
    ///
    /// The reason is the same as for `Float` above: `to_vec_named`
    /// serializes an enum by the **name** of its variant, so a
    /// `Vec<MixedCellRecord>` would write the string `"Number"` — seven bytes —
    /// in front of each of the eight bytes of a value. One tag byte per
    /// row, then only the values that exist, costs less than a
    /// text column today and keeps the `NaN`s bit for bit.
    Mixed {
        /// One tag per row, in order: `0` = empty cell,
        /// `1` = number, `2` = text. Any other byte makes the
        /// reading of the column fail (`ConvertError::BadMixedTag`): the three
        /// arrays cannot be read back if we do not know in which one to
        /// look for the next row.
        #[serde(with = "serde_bytes")]
        tags: Vec<u8>,
        /// The values of the rows tagged `1`, in order, eight bytes
        /// little-endian each — same encoding as `Float`.
        #[serde(with = "serde_bytes")]
        numbers: Vec<u8>,
        /// The values of the rows tagged `2`, in order.
        texts: Vec<String>,
    },
}

/// Tag of an empty cell in [`ValuesRecord::Mixed`].
pub(crate) const MIXED_TAG_EMPTY: u8 = 0;
/// Tag of a numeric cell in [`ValuesRecord::Mixed`].
pub(crate) const MIXED_TAG_NUMBER: u8 = 1;
/// Tag of a text cell in [`ValuesRecord::Mixed`].
pub(crate) const MIXED_TAG_TEXT: u8 = 2;

// -- PlotSpec (phase R3) ------------------------------------------------
//
// Same pattern as `Column`/`ColumnValues`/`ValuesRecord` above, extended to
// a tree of structures: one record per `stokesforge-plot` type,
// converted by hand by `convert.rs`, never derived from the model. The `NodeId`s
// referenced by a series travel as `u64`, like those of the child
// lists of `Folder`/`Workbook`/`Worksheet` further up — same
// representation, reused rather than reinvented.
//
// Each `Default` below reproduces *by hand* that of the matching
// `stokesforge-plot` type: this module still does not know
// `stokesforge-plot` (see the head doc of the file), so no shortcut of the
// kind `PlotSpecRecord::from(PlotSpec::default())`. A test in
// `convert.rs` locks that the two worlds stay in agreement.

/// [`stokesforge_plot::PlotSpec`], flat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct PlotSpecRecord {
    pub(crate) title: String,
    /// Visibility of the title, independent of its content (#85).
    #[serde(default = "visible_by_default")]
    pub(crate) title_visible: bool,
    pub(crate) panels: Vec<PanelSpecRecord>,
    pub(crate) background: String,
    /// Added afterwards: absent from older files, brought back to the
    /// empty string (automatic color) by `#[serde(default)]`.
    #[serde(default)]
    pub(crate) title_color: String,
    /// Graph-level text colour (#550): absent from an older file and **not
    /// written when empty**, so such files stay byte-identical.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) text_color: String,
    /// Graph-level axes colour (#550), like `text_color`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) axes_color: String,
    /// Moved title (issue #53): absent from an older file, hence at its
    /// default place.
    #[serde(default)]
    pub(crate) title_anchor: Option<TextAnchorRecord>,
    /// Font and size of the title (issue #78): absent from an older
    /// file, hence those of the graph.
    #[serde(default)]
    pub(crate) title_font: TextFontRecord,
    /// Warning of out-of-date series (#198): absent from an older
    /// file, hence active.
    #[serde(default = "visible_by_default")]
    pub(crate) stale_warning: bool,
    /// Decimal separator of the ticks (#223): absent from an older
    /// file, hence the point.
    #[serde(default)]
    pub(crate) decimal_comma: bool,
    /// Width of the plot area (frame) of each grid column in points (#394):
    /// absent from an older file, hence empty = legacy (480 pt shared equally,
    /// axis bands inside). Kept as written; the reader of the spec sanitizes.
    /// Not the worksheet `column_widths`: this one is a graph's.
    #[serde(default)]
    pub(crate) frame_widths: Vec<f64>,
    /// Height of the plot area (frame) of each grid row in points (#394):
    /// absent = legacy (360 pt shared equally, bands and title inside).
    #[serde(default)]
    pub(crate) frame_heights: Vec<f64>,
    /// "Figure size = Fixed" (#405): absent from an older file, hence the
    /// figure grows with its axes.
    #[serde(default)]
    pub(crate) fixed_figure: bool,
    /// Distance from the left edge of the image to the first frame, in points
    /// (#405): absent = Auto.
    #[serde(default)]
    pub(crate) figure_left: Option<f64>,
    /// Distance from the top edge of the image to the first frame, in points
    /// (#405): absent = Auto.
    #[serde(default)]
    pub(crate) figure_top: Option<f64>,
    /// Placement of the cells (#398): absent = the regular grid; an unknown
    /// value (newer file) reads as the grid too.
    #[serde(default)]
    pub(crate) layer_placement: LayerPlacementRecord,
    /// Page of a Free graph (#426): absent = none, the figure is the
    /// bounding box of the cells (today's behaviour). Written only when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) free_page: Option<FreePageRecord>,
    /// Empty space around the outer cells of a regular grid (#505): absent =
    /// none (the figure hugs the grid). Written only when set, so a file
    /// without it stays byte for byte what it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) grid_slack: Option<GridSlackRecord>,
    /// Graph font family (#545): absent = the embedded default. Written only
    /// when set, so a file without it stays byte for byte what it was.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) text_font: String,
    /// Graph text scale (#545), a multiplier: absent = 100 %.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) text_scale: Option<f64>,
    /// The base of the graph (#634): the values every Auto field starts from.
    /// Absent = none (an old file: today's constants, fixed at opening).
    /// Written only when present, so a file without it stays byte for byte
    /// what it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) base: Option<GraphBaseRecord>,
    /// The project theme the graph follows (#635), the id of an entry of
    /// `FileBody::project_themes`. Absent = no theme. An id no theme carries
    /// reads as no theme. Written only when set, so a file without it stays
    /// byte for byte what it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) theme: Option<u64>,
}

/// [`stokesforge_plot::GraphBase`], flat. Written as held; hostile values are
/// bounded when the graph is used (`GraphBase::sanitized`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct GraphBaseRecord {
    pub(crate) title_size: f64,
    pub(crate) panel_title_size: f64,
    pub(crate) axis_title_size: f64,
    pub(crate) label_size: f64,
    pub(crate) legend_frame_width: f64,
    pub(crate) legend_row_gap: f64,
    pub(crate) legend_column_gap: f64,
    pub(crate) legend_swatch_length: f64,
    /// Distance of the automatic legend from the plot area's edges (#663);
    /// absent from an older file = 8, the constant it was drawn with.
    #[serde(default = "base_legend_margin")]
    pub(crate) legend_margin: f64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) family: String,
    #[serde(default = "base_tick_length_share")]
    pub(crate) tick_length_share: f64,
    #[serde(default = "base_tick_length")]
    pub(crate) tick_length: f64,
    #[serde(default = "base_minor_tick_share")]
    pub(crate) minor_tick_share: f64,
    #[serde(default = "base_tick_width")]
    pub(crate) tick_width: f64,
    #[serde(default = "base_color_bar_thickness")]
    pub(crate) color_bar_thickness: f64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) ink: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) ink_background: String,
}

fn base_tick_length() -> f64 {
    5.0
}
fn base_tick_length_share() -> f64 {
    0.05
}
fn base_minor_tick_share() -> f64 {
    0.5
}
fn base_legend_margin() -> f64 {
    8.0
}
fn base_tick_width() -> f64 {
    1.0
}
fn base_color_bar_thickness() -> f64 {
    12.0
}

/// [`stokesforge_plot::GridSlack`], flat, in points. Written as held.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct GridSlackRecord {
    pub(crate) left: f64,
    pub(crate) top: f64,
    pub(crate) right: f64,
    pub(crate) bottom: f64,
}

/// [`stokesforge_plot::FreePage`], flat, in points. Written as held.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct FreePageRecord {
    pub(crate) left: f64,
    pub(crate) top: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
}

/// [`stokesforge_plot::LayerPlacement`], flat. An unknown value reads as the
/// grid (graceful degradation, invariant 10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(crate) enum LayerPlacementRecord {
    Free,
    #[default]
    #[serde(other)]
    Grid,
}

/// [`stokesforge_plot::FreeFrame`], flat, in points. Written as held.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct FreeFrameRecord {
    pub(crate) left: f64,
    pub(crate) top: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
    /// Stacking key (#398); absent from an older file, hence 0.
    #[serde(default)]
    pub(crate) stack: i32,
}

/// [`stokesforge_plot::TextFont`], flat.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct TextFontRecord {
    #[serde(default)]
    pub(crate) family: String,
    #[serde(default)]
    pub(crate) size: Option<f64>,
    /// Width and alignment of the box (#244); absent from an older file.
    #[serde(default)]
    pub(crate) width: Option<f64>,
    #[serde(default)]
    pub(crate) align: TextAlignRecord,
    /// Bold and italic of the whole area (#756): written only when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) bold: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) italic: Option<bool>,
}

impl TextFontRecord {
    /// True when nothing is set: such a font is not written where it is
    /// optional (#614).
    pub(crate) fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// [`stokesforge_plot::TextAnchor`], flat.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct TextAnchorRecord {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) axis: SeriesAxisRecord,
}

impl Default for PlotSpecRecord {
    fn default() -> Self {
        Self {
            title: String::new(),
            panels: vec![PanelSpecRecord::default()],
            background: "#ffffff00".to_string(), // stokesforge_plot::TRANSPARENT
            title_color: String::new(),
            text_color: String::new(),
            axes_color: String::new(),
            title_visible: true,
            title_anchor: None,
            title_font: TextFontRecord::default(),
            stale_warning: true,
            decimal_comma: false,
            frame_widths: Vec::new(),
            frame_heights: Vec::new(),
            fixed_figure: false,
            figure_left: None,
            figure_top: None,
            layer_placement: LayerPlacementRecord::Grid,
            free_page: None,
            grid_slack: None,
            text_font: String::new(),
            text_scale: None,
            base: None,
            theme: None,
        }
    }
}

/// [`stokesforge_plot::PanelSpec`], flat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct PanelSpecRecord {
    pub(crate) title: String,
    /// Visibility of the title, independent of its content (#85).
    #[serde(default = "visible_by_default")]
    pub(crate) title_visible: bool,
    /// Moved title (issue #53), like `PlotSpecRecord::title_anchor`.
    #[serde(default)]
    pub(crate) title_anchor: Option<TextAnchorRecord>,
    /// Font and size of the panel title (issue #78).
    #[serde(default)]
    pub(crate) title_font: TextFontRecord,
    /// Color of the panel title (issue #90); absent from an older
    /// file, hence automatic.
    #[serde(default)]
    pub(crate) title_color: String,
    pub(crate) series: Vec<SeriesSpecRecord>,
    pub(crate) bottom: AxisSpecRecord,
    pub(crate) left: AxisSpecRecord,
    pub(crate) right: AxisSpecRecord,
    pub(crate) top: AxisSpecRecord,
    pub(crate) legend: LegendSpecRecord,
    /// Overlaid layer (#167); absent from an older file.
    #[serde(default)]
    pub(crate) overlay: Option<OverlaySpecRecord>,
    pub(crate) row: u64,
    pub(crate) column: u64,
    /// Free texts (issue #35): absent from an older file,
    /// `#[serde(default)]` brings them back to an empty list.
    #[serde(default)]
    pub(crate) annotations: Vec<AnnotationSpecRecord>,
    /// Graphic objects (issue #76): absent from an older file.
    #[serde(default)]
    pub(crate) shapes: Vec<ShapeSpecRecord>,
    /// Names of the series groups (#197); absent from an older file,
    /// hence all automatic.
    #[serde(default)]
    pub(crate) group_names: Vec<GroupNameRecord>,
    /// Color gradients kept by the series groups (#213); absent from an
    /// older file, hence no group has a color gradient.
    #[serde(default)]
    pub(crate) group_gradients: Vec<GroupGradientRecord>,
    /// Colour bar of the layer (#499); absent from an older file = no bar.
    #[serde(default)]
    pub(crate) color_bar: Option<ColorBarRecord>,
    /// Frame of the cell in free placement (#398); absent = none.
    #[serde(default)]
    pub(crate) free_frame: Option<FreeFrameRecord>,
    /// Background of the cell in free placement (#398); absent or empty =
    /// Auto.
    #[serde(default)]
    pub(crate) layer_background: String,
}

/// [`stokesforge_plot::ColorBarSpec`], flat (#499). Every choice is a stored
/// key; an empty or unknown key reads as the default and is kept on save.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct ColorBarRecord {
    #[serde(default)]
    pub(crate) segments: Vec<ColorBarSegmentRecord>,
    #[serde(default)]
    pub(crate) chain: bool,
    #[serde(default)]
    pub(crate) value: String,
    #[serde(default)]
    pub(crate) row_column: Option<u64>,
    #[serde(default)]
    pub(crate) scale: String,
    #[serde(default)]
    pub(crate) orientation: String,
    #[serde(default)]
    pub(crate) position: String,
    #[serde(default)]
    pub(crate) anchor: Option<TextAnchorRecord>,
    #[serde(default)]
    pub(crate) ticks: String,
    #[serde(default)]
    pub(crate) title: String,
    /// The bar's own font (#614), under `text_font`: the key `font` was
    /// written by a pre-release build for a different meaning and is ignored.
    /// Not written when default, so an older file stays byte-identical.
    #[serde(default, skip_serializing_if = "TextFontRecord::is_default")]
    pub(crate) text_font: TextFontRecord,
    /// Strip length and thickness (#499); absent = automatic, not written, so
    /// an older file stays byte-identical.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) length: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) thickness: Option<f64>,
    #[serde(default = "default_true")]
    pub(crate) visible: bool,
}

fn default_true() -> bool {
    true
}

/// One segment of a colour bar (#499).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct ColorBarSegmentRecord {
    pub(crate) group: u32,
    #[serde(default)]
    pub(crate) from: Option<f64>,
    #[serde(default)]
    pub(crate) to: Option<f64>,
    #[serde(default)]
    pub(crate) label: String,
}

/// The stops of the color gradient of a series group (#213), flat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct GroupGradientRecord {
    pub(crate) group: u32,
    pub(crate) stops: Vec<String>,
}

/// The name of a series group (#197), flat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct GroupNameRecord {
    pub(crate) group: u32,
    pub(crate) name: String,
}

/// [`stokesforge_plot::OverlaySpec`], flat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct OverlaySpecRecord {
    pub(crate) x_top: bool,
    pub(crate) y_right: bool,
    /// Number of the role layer (#168); absent from older files:
    /// 0, layer without a role.
    #[serde(default)]
    pub(crate) layer: u8,
}

/// [`stokesforge_plot::ShapeKind`], flat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum ShapeKindRecord {
    Rectangle,
    Ellipse,
    Line,
    Arrow,
}

/// [`stokesforge_plot::ShapeSpec`], flat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct ShapeSpecRecord {
    #[serde(default = "visible_by_default")]
    pub(crate) visible: bool,
    pub(crate) kind: ShapeKindRecord,
    pub(crate) x1: f64,
    pub(crate) y1: f64,
    pub(crate) x2: f64,
    pub(crate) y2: f64,
    pub(crate) axis: SeriesAxisRecord,
    #[serde(default)]
    pub(crate) line_color: String,
    pub(crate) line_width: f64,
    #[serde(default)]
    pub(crate) fill_color: String,
    /// Fixed to the plot frame (#775): the coordinates are points from this
    /// corner. Absent = data, as every file written before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) frame_corner: Option<LegendPositionRecord>,
}

/// [`stokesforge_plot::AnnotationSpec`], flat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct AnnotationSpecRecord {
    #[serde(default = "visible_by_default")]
    pub(crate) visible: bool,
    pub(crate) text: String,
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) axis: SeriesAxisRecord,
    pub(crate) color: String,
    pub(crate) size: f64,
    pub(crate) rotation: f64,
    /// Font of the text (issue #78); absent from an older file.
    #[serde(default)]
    pub(crate) font: String,
    /// Width as a fraction of the figure (#244); absent = one line.
    #[serde(default)]
    pub(crate) width: Option<f64>,
    /// Alignment in the box (#244); absent = centered.
    #[serde(default)]
    pub(crate) align: TextAlignRecord,
    /// The size follows the graph text scale (#545): absent = `false`, the
    /// stored `size` is absolute, as for every text written before this
    /// marker. Written only when set.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) follows_graph_size: bool,
    /// Fixed to the plot frame (#775): the coordinates are points from this
    /// corner. Absent = data, as every file written before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) frame_corner: Option<LegendPositionRecord>,
}

/// [`stokesforge_plot::TextAlign`], flat.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum TextAlignRecord {
    Left,
    #[default]
    Center,
    Right,
}

impl Default for PanelSpecRecord {
    fn default() -> Self {
        Self {
            title: String::new(),
            title_visible: true,
            title_anchor: None,
            title_font: TextFontRecord::default(),
            title_color: String::new(),
            series: Vec::new(),
            bottom: AxisSpecRecord::default(),
            left: AxisSpecRecord::default(),
            right: AxisSpecRecord::default(),
            top: AxisSpecRecord::hidden(),
            legend: LegendSpecRecord::default(),
            overlay: None,
            row: 0,
            column: 0,
            annotations: Vec::new(),
            shapes: Vec::new(),
            group_names: Vec::new(),
            group_gradients: Vec::new(),
            color_bar: None,
            free_frame: None,
            layer_background: String::new(),
        }
    }
}

/// [`stokesforge_plot::AxisSpec`], flat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct AxisSpecRecord {
    pub(crate) label: String,
    /// Visibility of the title, independent of its content (#85).
    #[serde(default = "visible_by_default")]
    pub(crate) title_visible: bool,
    pub(crate) unit: String,
    /// The nearest scale an older reader knows (`Log` for Ln and Log2, `Linear`
    /// for any later scale): what they open the graph with (#656).
    pub(crate) scale: AxisScaleRecord,
    /// The real scale, written only when `scale` cannot say it (#656).
    /// Additive: absent = `scale`. An unknown name reads as
    /// [`AxisScaleKindRecord::Other`], which also means "use `scale`".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) scale_kind: Option<AxisScaleKindRecord>,
    /// The offset of an Offset Reciprocal axis (#656). Additive, written only
    /// when it is not the default 273.15 (an ordinary axis carries no new
    /// key); absent reads as the default offset, and a non-finite value as
    /// well.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) scale_offset: Option<f64>,
    /// What the tick labels are multiplied by (#676). Additive, written only
    /// when it is not 1; absent, not finite or not above 0 reads as 1. Written
    /// whatever the scale, so a factor left by switching scale comes back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) tick_label_factor: Option<f64>,
    /// Significant digits of the scientific tick labels (#689). Additive,
    /// written only when not the default 2; absent or outside 1..=10 reads 2.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) tick_label_digits: Option<u8>,
    /// Notation of the tick labels (#689). Additive, written only when not
    /// Automatic; an unknown name from a later version reads Automatic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) tick_label_notation: Option<TickNotationRecord>,
    /// The unit of the top axis derived from the bottom one (#657). Additive,
    /// written only when set; a name this version does not know reads as
    /// `Other`, which means a plain mirror (invariant 10).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) derived: Option<AxisDerivationRecord>,
    pub(crate) auto_range: bool,
    pub(crate) range_min: Option<f64>,
    pub(crate) range_max: Option<f64>,
    pub(crate) grid: bool,
    pub(crate) visible: bool,
    pub(crate) inverted: bool,
    /// Added afterwards, like `PlotSpecRecord::title_color`.
    #[serde(default)]
    pub(crate) title_color: String,
    /// Moved title (issue #53), like `PlotSpecRecord::title_anchor`.
    #[serde(default)]
    pub(crate) title_anchor: Option<TextAnchorRecord>,
    /// Font and size of the axis title (issue #78).
    #[serde(default)]
    pub(crate) title_font: TextFontRecord,
    /// Added afterwards, like `PlotSpecRecord::title_color`.
    #[serde(default)]
    pub(crate) tick_color: String,
    /// Mirror axis (#176).
    #[serde(default)]
    pub(crate) mirror: bool,
    /// Tick labels (#176).
    #[serde(default = "visible_by_default")]
    pub(crate) tick_labels: bool,
    /// Ticks (#344); true by default, otherwise the old
    /// files would lose their ticks.
    #[serde(default = "visible_by_default")]
    pub(crate) ticks: bool,
    /// Direction of the ticks (#344).
    #[serde(default)]
    pub(crate) tick_direction: TickDirectionRecord,
    /// Minor ticks (#344); false by default: an old file had none.
    #[serde(default)]
    pub(crate) minor_ticks: bool,
    /// Minor ticks between two major ones (#344); absent = automatic.
    #[serde(default)]
    pub(crate) minor_tick_count: Option<u8>,
    /// One number out of n written (#344); 1 by default.
    #[serde(default = "one")]
    pub(crate) label_every: u8,
    /// Length of the major ticks, in pixels (#344, "Advanced"); absent =
    /// automatic. The raw value is kept: the renderer bounds it.
    #[serde(default)]
    pub(crate) tick_length: Option<f64>,
    /// Length of the minor ticks; absent = half the major ones.
    #[serde(default)]
    pub(crate) minor_tick_length: Option<f64>,
    /// Thickness of the ticks, in points; absent = automatic.
    #[serde(default)]
    pub(crate) tick_width: Option<f64>,
    /// Color of the ticks; empty = that of the scale.
    #[serde(default)]
    pub(crate) tick_mark_color: String,
    /// Size of the tick numbers (#545); absent = Auto. Additive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) tick_label_size: Option<f64>,
    /// Font family, bold, italic and color of the tick numbers (#756). Each
    /// additive and written only when set.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) tick_label_family: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) tick_label_bold: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) tick_label_italic: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) tick_label_color: String,
    /// Reference lines (#665); absent = none. Additive.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) reference_lines: Vec<ReferenceLineRecord>,
}

/// [`stokesforge_plot::ReferenceLine`], flat (#665).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct ReferenceLineRecord {
    pub(crate) value: f64,
    /// Colour (#686); absent = Auto. Additive.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) color: String,
    /// Dash (#686); absent = Solid. Additive.
    #[serde(default, skip_serializing_if = "ReferenceLineStyleRecord::is_solid")]
    pub(crate) style: ReferenceLineStyleRecord,
}

/// The dash of a reference line (#686). Apart from [`LineStyleRecord`] so that
/// a name this version does not know reads as Solid instead of failing the
/// file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(crate) enum ReferenceLineStyleRecord {
    Dash,
    Dot,
    #[default]
    #[serde(other)]
    Solid,
}

impl ReferenceLineStyleRecord {
    fn is_solid(&self) -> bool {
        *self == Self::Solid
    }
}

impl AxisSpecRecord {
    /// Hidden axis — the default value of the top axis of a panel
    /// (`AxisSpec::hidden` on the `stokesforge-plot` side).
    fn hidden() -> Self {
        Self {
            visible: false,
            ..Self::default()
        }
    }
}

impl Default for AxisSpecRecord {
    fn default() -> Self {
        Self {
            label: String::new(),
            unit: String::new(),
            scale: AxisScaleRecord::Linear,
            scale_kind: None,
            scale_offset: None,
            tick_label_factor: None,
            tick_label_digits: None,
            tick_label_notation: None,
            derived: None,
            auto_range: true,
            range_min: None,
            range_max: None,
            grid: false,
            visible: true,
            inverted: false,
            title_color: String::new(),
            title_visible: true,
            title_anchor: None,
            title_font: TextFontRecord::default(),
            tick_color: String::new(),
            mirror: false,
            tick_labels: true,
            ticks: true,
            tick_direction: TickDirectionRecord::Out,
            // An axis absent from the file takes the defaults of a new axis; an axis
            // present without the field (`#[serde(default)]`) had none.
            minor_ticks: true,
            minor_tick_count: None,
            label_every: 1,
            tick_length: None,
            minor_tick_length: None,
            tick_width: None,
            tick_mark_color: String::new(),
            tick_label_size: None,
            tick_label_family: String::new(),
            tick_label_bold: false,
            tick_label_italic: false,
            tick_label_color: String::new(),
            reference_lines: Vec::new(),
        }
    }
}

/// [`stokesforge_plot::TickDirection`], flat. An unknown value reads as
/// `Out` (graceful degradation, invariant 10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(crate) enum TickDirectionRecord {
    In,
    Both,
    #[default]
    #[serde(other)]
    Out,
}

/// [`stokesforge_plot::TickNotation`] other than Automatic, flat (#689). An
/// unknown value reads as `Automatic` (graceful degradation, invariant 10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(crate) enum TickNotationRecord {
    Decimal,
    Scientific,
    Engineering,
    #[default]
    #[serde(other)]
    Automatic,
}

/// [`stokesforge_plot::AxisScale`], flat: only the two scales every version
/// reads. A scale added later travels in [`AxisScaleKindRecord`], and this one
/// then holds the nearest of these two (#656).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum AxisScaleRecord {
    Linear,
    Log,
}

/// The scales added after the first format (#656), written next to
/// [`AxisScaleRecord`]. A name this version does not know reads as `Other`
/// (graceful degradation, invariant 10): the axis then takes `scale`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum AxisScaleKindRecord {
    Ln,
    Log2,
    Reciprocal,
    OffsetReciprocal,
    Probability,
    Probit,
    Logit,
    #[serde(other)]
    Other,
}

/// [`stokesforge_plot::AxisDerivation`] (#657). A name a later version added
/// reads as `Other` (graceful degradation, invariant 10): a plain mirror.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum AxisDerivationRecord {
    NmToWavenumber,
    NmToEv,
    WavenumberToNm,
    WavenumberToEv,
    EvToNm,
    #[serde(other)]
    Other,
}

/// [`stokesforge_plot::SeriesSpec`], flat. The referenced columns travel as
/// raw `u64`, as everywhere else in this schema — a `NodeId` whether the
/// targeted column survived the file or not: a dangling reference
/// is not a load error, it is discovered at resolution
/// (`stokesforge_core::resolve`), never before.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct SeriesSpecRecord {
    pub(crate) y: u64,
    pub(crate) x: Option<u64>,
    pub(crate) x_error: Option<u64>,
    pub(crate) y_error: Option<u64>,
    pub(crate) plot_type: PlotTypeRecord,
    pub(crate) name: String,
    pub(crate) line: LineSpecRecord,
    pub(crate) symbol: SymbolSpecRecord,
    pub(crate) axis: SeriesAxisRecord,
    pub(crate) visible: bool,
    pub(crate) show_in_legend: bool,
    pub(crate) bar_width: Option<f64>,
    /// The width is the derived one the software wrote (#634); absent = typed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) bar_width_auto: bool,
    pub(crate) histogram_bins: u32,
    /// `SeriesSpec::row` (#166). Absent from earlier files.
    #[serde(default)]
    pub(crate) row: Option<u64>,
    /// `SeriesSpec::group` (#177). Absent from earlier files.
    #[serde(default)]
    pub(crate) group: Option<u32>,
    /// `SeriesSpec::color_source` (#635), the number of
    /// `CurveColorSource::code`: 0 Automatic, 1 FromTheme, 2 Picked. Absent
    /// from earlier files: the reader decides from the colour (Automatic if it
    /// is the palette colour of the curve's rank, else Picked). Always written
    /// by this version, so the reading rule never meets a dark-palette curve.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) color_source: Option<u8>,
}

/// [`stokesforge_plot::PlotType`], flat.
///
/// `Serialize`/`Deserialize` written by hand, like [`KindRecord`] (C5,
/// level 2): a plot type that a future version would add becomes
/// [`PlotTypeRecord::Unknown`] rather than making the whole graph that
/// carries it fail — and the whole file with it, before this fix.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PlotTypeRecord {
    Scatter,
    Line,
    LineScatter,
    Bar,
    Histogram,
    ErrorBar,
    /// Plot type of a newer version of StokesForge.
    Unknown(RawVariant),
}

/// Strict mirror of [`PlotTypeRecord`] (without `Unknown`) — same role as
/// `KindRecordKnown`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum PlotTypeRecordKnown {
    Scatter,
    Line,
    LineScatter,
    Bar,
    Histogram,
    ErrorBar,
}

impl From<PlotTypeRecordKnown> for PlotTypeRecord {
    fn from(value: PlotTypeRecordKnown) -> Self {
        match value {
            PlotTypeRecordKnown::Scatter => PlotTypeRecord::Scatter,
            PlotTypeRecordKnown::Line => PlotTypeRecord::Line,
            PlotTypeRecordKnown::LineScatter => PlotTypeRecord::LineScatter,
            PlotTypeRecordKnown::Bar => PlotTypeRecord::Bar,
            PlotTypeRecordKnown::Histogram => PlotTypeRecord::Histogram,
            PlotTypeRecordKnown::ErrorBar => PlotTypeRecord::ErrorBar,
        }
    }
}

impl From<RawVariant> for PlotTypeRecord {
    fn from(value: RawVariant) -> Self {
        PlotTypeRecord::Unknown(value)
    }
}

impl<'de> Deserialize<'de> for PlotTypeRecord {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        deserialize_with_fallback::<D, PlotTypeRecordKnown, PlotTypeRecord>(deserializer)
    }
}

impl Serialize for PlotTypeRecord {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let known = match self {
            PlotTypeRecord::Scatter => PlotTypeRecordKnown::Scatter,
            PlotTypeRecord::Line => PlotTypeRecordKnown::Line,
            PlotTypeRecord::LineScatter => PlotTypeRecordKnown::LineScatter,
            PlotTypeRecord::Bar => PlotTypeRecordKnown::Bar,
            PlotTypeRecord::Histogram => PlotTypeRecordKnown::Histogram,
            PlotTypeRecord::ErrorBar => PlotTypeRecordKnown::ErrorBar,
            PlotTypeRecord::Unknown(raw) => return serialize_raw_variant(raw, serializer),
        };
        known.serialize(serializer)
    }
}

/// The Y side a curve, shape, text or anchor was saved with. A right Y scale
/// inside a layer no longer exists (#769): `Right` is only read (converted by
/// `right_axis`), `Left` is always written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum SeriesAxisRecord {
    Left,
    Right,
}

/// [`stokesforge_plot::LineSpec`], flat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct LineSpecRecord {
    pub(crate) color: String,
    pub(crate) style: LineStyleRecord,
    pub(crate) width: f64,
}

/// [`stokesforge_plot::LineStyle`], flat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum LineStyleRecord {
    None,
    Solid,
    Dash,
    Dot,
    DashDot,
}

/// [`stokesforge_plot::SymbolSpec`], flat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct SymbolSpecRecord {
    pub(crate) shape: SymbolShapeRecord,
    pub(crate) size: f64,
    pub(crate) color: String,
    pub(crate) edge_color: String,
    /// Additive field: a file without it reads 1 (a symbol on every row).
    #[serde(default = "default_symbol_every")]
    pub(crate) every: u32,
}

fn default_symbol_every() -> u32 {
    1
}

/// [`stokesforge_plot::SymbolShape`], flat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum SymbolShapeRecord {
    None,
    Circle,
    Square,
    Triangle,
    Diamond,
    Plus,
    Cross,
}

/// [`stokesforge_plot::LegendOffset`], flat (#663).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct LegendOffsetRecord {
    pub(crate) corner: LegendPositionRecord,
    pub(crate) x: f64,
    pub(crate) y: f64,
}

/// [`stokesforge_plot::LegendSpec`], flat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct LegendSpecRecord {
    pub(crate) visible: bool,
    pub(crate) position: LegendPositionRecord,
    /// Legend moved (issue #53), like `PlotSpecRecord::title_anchor`: its
    /// centre in data coordinates. Written only by a version before #663 (and
    /// by this one for a legend not converted yet); read as
    /// `LegendSpec::legacy_anchor`.
    #[serde(default)]
    pub(crate) anchor: Option<TextAnchorRecord>,
    /// Legend dragged (#663): offset from its nearest corner of the plot
    /// frame. Absent = not dragged, so an older file stays byte-identical; an
    /// older version reading it ignores it (legend at its corner).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) offset: Option<LegendOffsetRecord>,
    /// The anchor is the automatic place an older version wrote (#634); read
    /// as no anchor (#663), never written. Absent = dragged.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) anchor_auto: bool,
    /// Font and size of the legend (issue #77).
    #[serde(default)]
    pub(crate) font: TextFontRecord,
    /// Color of the series names (issue #90); absent from an older
    /// file, hence automatic.
    #[serde(default)]
    pub(crate) color: String,
    /// « Text from » (#499): key of the header row the entries read; absent
    /// or empty = the long name, like an older file. An unknown key (newer
    /// version) is kept as is.
    #[serde(default)]
    pub(crate) text_from: String,
    /// Custom template of « Text from » (#499); absent = empty.
    #[serde(default)]
    pub(crate) text_template: String,
    /// Column read by the row series of the legend (#499); absent = « Row N ».
    #[serde(default)]
    pub(crate) text_row_column: Option<u64>,
    /// The frame is hidden (#507). Stored as « hidden », not « shown »: a
    /// `#[serde(default)]` bool reads `false` on a file without the key, and
    /// that file's legend has its frame. Not written when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub(crate) frame_hidden: bool,
    /// Frame color, empty = automatic. Not written when empty, nor are the
    /// next fields when absent / default: an older file stays byte-identical.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) frame_color: String,
    /// Frame thickness in points, absent = 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) frame_width: Option<f64>,
    /// Background, empty = automatic, else `#RRGGBB[AA]`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) background: String,
    /// Number of columns; absent = one (0 from a damaged file reads as one).
    #[serde(default = "default_one", skip_serializing_if = "is_one")]
    pub(crate) columns: u32,
    /// Gap between rows / columns and thumbnail length in points, absent =
    /// the defaults.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) row_gap: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) column_gap: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) swatch_length: Option<f64>,
    /// `LegendSpec::whole_figure` (#775); not written when false, which is
    /// how every older file reads.
    #[serde(default, skip_serializing_if = "is_false")]
    pub(crate) whole_figure: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn default_one() -> u32 {
    1
}

fn is_one(value: &u32) -> bool {
    *value == 1
}

impl Default for LegendSpecRecord {
    fn default() -> Self {
        // `LegendSpec::default()`: visible, anchored at the top right — no
        // `#[derive(Default)]` here precisely because `bool::default()`
        // (`false`) would contradict this default value.
        Self {
            visible: true,
            position: LegendPositionRecord::default(),
            anchor: None,
            offset: None,
            anchor_auto: false,
            font: TextFontRecord::default(),
            color: String::new(),
            text_from: String::new(),
            text_template: String::new(),
            text_row_column: None,
            frame_hidden: false,
            frame_color: String::new(),
            frame_width: None,
            background: String::new(),
            columns: 1,
            row_gap: None,
            column_gap: None,
            swatch_length: None,
            whole_figure: false,
        }
    }
}

/// [`stokesforge_plot::LegendPosition`], flat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub(crate) enum LegendPositionRecord {
    TopLeft,
    #[default]
    TopRight,
    BottomLeft,
    BottomRight,
}

// The objects of earlier files were all visible.
fn visible_by_default() -> bool {
    true
}

// An axis of an earlier file wrote all its numbers (#344).
fn one() -> u8 {
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An unknown tick direction (file of a newer version) reads as
    /// "outward", without failure (invariant 10).
    #[test]
    fn an_unknown_tick_direction_reads_as_outward() {
        #[derive(Serialize)]
        enum Future {
            Diagonal,
            In,
        }
        let unknown = rmp_serde::to_vec_named(&Future::Diagonal).expect("encoding");
        let reloaded: TickDirectionRecord = rmp_serde::from_slice(&unknown).expect("decoding");
        assert_eq!(reloaded, TickDirectionRecord::Out);
        let known = rmp_serde::to_vec_named(&Future::In).expect("encoding");
        let reloaded: TickDirectionRecord = rmp_serde::from_slice(&known).expect("decoding");
        assert_eq!(reloaded, TickDirectionRecord::In);
    }

    /// A graph written before the base (#634) reads with none, and one with a
    /// base keeps its eight numbers. Witness: `#[serde(default)]` removed from
    /// `PlotSpecRecord::base` makes the old record fail to decode.
    #[test]
    fn a_graph_record_without_a_base_reads_with_none() {
        let with = PlotSpecRecord {
            base: Some(GraphBaseRecord {
                title_size: 30.0,
                panel_title_size: 16.0,
                axis_title_size: 16.0,
                label_size: 14.0,
                legend_frame_width: 1.0,
                legend_row_gap: 4.0,
                legend_column_gap: 12.0,
                legend_swatch_length: 26.0,
                legend_margin: 8.0,
                family: "Noto Sans".into(),
                tick_length: 5.0,
                minor_tick_share: 0.5,
                tick_length_share: 0.05,
                tick_width: 1.0,
                color_bar_thickness: 12.0,
                ink: String::new(),
                ink_background: String::new(),
            }),
            ..PlotSpecRecord::default()
        };
        let bytes = rmp_serde::to_vec_named(&with).expect("encoding");
        let mut value: rmpv::Value = rmp_serde::from_slice(&bytes).expect("value");
        let rmpv::Value::Map(entries) = &mut value else {
            panic!("a record is a map");
        };
        entries.retain(|(key, _)| key.as_str() != Some("base"));
        let old = rmp_serde::to_vec_named(&value).expect("encoding");
        let record: PlotSpecRecord = rmp_serde::from_slice(&old).expect("decoding");
        assert_eq!(record.base, None);
        let back: PlotSpecRecord = rmp_serde::from_slice(&bytes).expect("decoding");
        assert_eq!(back.base.map(|base| base.title_size), Some(30.0));
    }

    /// A base record written before the legend margin (#663) reads 8, the
    /// constant it was drawn with, not 0. Witness: a plain `#[serde(default)]`
    /// on the field reads 0.
    #[test]
    fn a_base_record_without_a_legend_margin_reads_8() {
        let base = GraphBaseRecord {
            title_size: 24.0,
            panel_title_size: 16.0,
            axis_title_size: 16.0,
            label_size: 14.0,
            legend_frame_width: 1.0,
            legend_row_gap: 4.0,
            legend_column_gap: 12.0,
            legend_swatch_length: 26.0,
            legend_margin: 20.0,
            family: String::new(),
            tick_length: 5.0,
            minor_tick_share: 0.5,
            tick_length_share: 0.05,
            tick_width: 1.0,
            color_bar_thickness: 12.0,
            ink: String::new(),
            ink_background: String::new(),
        };
        let bytes = rmp_serde::to_vec_named(&base).expect("encoding");
        let back: GraphBaseRecord = rmp_serde::from_slice(&bytes).expect("decoding");
        assert_eq!(back.legend_margin, 20.0);
        let mut value: rmpv::Value = rmp_serde::from_slice(&bytes).expect("value");
        let rmpv::Value::Map(entries) = &mut value else {
            panic!("a record is a map");
        };
        entries.retain(|(key, _)| key.as_str() != Some("legend_margin"));
        let old = rmp_serde::to_vec_named(&value).expect("encoding");
        let record: GraphBaseRecord = rmp_serde::from_slice(&old).expect("decoding");
        assert_eq!(record.legend_margin, 8.0);
    }

    /// A legend written before « Text from » (#499) reads as today's text
    /// (long name, then short name). Witness: removing `#[serde(default)]`
    /// from the three fields makes the decoding fail.
    #[test]
    fn a_legend_without_text_settings_reads_as_the_default() {
        #[derive(Serialize)]
        struct Before {
            visible: bool,
            position: LegendPositionRecord,
        }
        let bytes = rmp_serde::to_vec_named(&Before {
            visible: true,
            position: LegendPositionRecord::TopLeft,
        })
        .expect("encoding");
        let record: LegendSpecRecord = rmp_serde::from_slice(&bytes).expect("decoding");
        let legend = stokesforge_plot::LegendSpec::from(record);
        assert_eq!(legend.text, stokesforge_plot::LegendText::default());
    }

    /// A legend written before the box settings (#507) reads as today's look:
    /// frame shown (the bool pitfall: a `#[serde(default)]` bool reads false),
    /// one column, automatic colors and background, the default lengths.
    /// Witness: reading `frame_hidden` as « frame » (a plain bool `frame`)
    /// would hide every old frame; a missing `columns` read as 0 would draw
    /// nothing.
    #[test]
    fn a_legend_without_box_settings_reads_as_the_default() {
        #[derive(Serialize)]
        struct Before {
            visible: bool,
            position: LegendPositionRecord,
        }
        let bytes = rmp_serde::to_vec_named(&Before {
            visible: true,
            position: LegendPositionRecord::TopRight,
        })
        .expect("encoding");
        let record: LegendSpecRecord = rmp_serde::from_slice(&bytes).expect("decoding");
        let legend = stokesforge_plot::LegendSpec::from(record);
        assert_eq!(legend, stokesforge_plot::LegendSpec::default());
        assert!(legend.frame);
        assert_eq!(legend.column_count(), 1);
    }

    /// The box settings survive a round trip, and a default legend writes
    /// none of the keys (an old file stays byte-identical).
    #[test]
    fn the_legend_box_round_trips_and_a_default_one_writes_nothing() {
        let boxed = stokesforge_plot::LegendSpec {
            frame: false,
            frame_color: "#cc2244".to_string(),
            frame_width: Some(2.5),
            background: "#ffee0080".to_string(),
            columns: 3,
            row_gap: Some(7.0),
            column_gap: Some(20.5),
            swatch_length: Some(41.0),
            ..stokesforge_plot::LegendSpec::default()
        };
        let bytes = rmp_serde::to_vec_named(&LegendSpecRecord::from(&boxed)).expect("encoding");
        let back: LegendSpecRecord = rmp_serde::from_slice(&bytes).expect("decoding");
        assert_eq!(stokesforge_plot::LegendSpec::from(back), boxed);

        let plain = rmp_serde::to_vec_named(&LegendSpecRecord::from(
            &stokesforge_plot::LegendSpec::default(),
        ))
        .expect("encoding");
        let value = rmpv::decode::read_value(&mut std::io::Cursor::new(plain)).expect("value");
        let rmpv::Value::Map(fields) = value else {
            panic!("a legend is a map");
        };
        let keys: Vec<&str> = fields.iter().filter_map(|(key, _)| key.as_str()).collect();
        for new in [
            "frame_hidden",
            "frame_color",
            "frame_width",
            "background",
            "columns",
            "row_gap",
            "column_gap",
            "swatch_length",
        ] {
            assert!(!keys.contains(&new), "{new} written for a default legend");
        }
    }

    /// A choice from a newer version survives a save (kept as typed).
    #[test]
    fn an_unknown_text_source_is_kept_through_a_round_trip() {
        let record = LegendSpecRecord {
            text_from: "from_the_future".to_string(),
            ..LegendSpecRecord::default()
        };
        let legend = stokesforge_plot::LegendSpec::from(record);
        let back = LegendSpecRecord::from(&legend);
        assert_eq!(back.text_from, "from_the_future");
    }

    /// An unknown placement (newer file) reads as the grid, a known one as
    /// itself (invariant 10).
    #[test]
    fn an_unknown_layer_placement_reads_as_the_grid() {
        #[derive(Serialize)]
        enum Future {
            Floating,
            Free,
        }
        let unknown = rmp_serde::to_vec_named(&Future::Floating).expect("encoding");
        let reloaded: LayerPlacementRecord = rmp_serde::from_slice(&unknown).expect("decoding");
        assert_eq!(reloaded, LayerPlacementRecord::Grid);
        let known = rmp_serde::to_vec_named(&Future::Free).expect("encoding");
        let reloaded: LayerPlacementRecord = rmp_serde::from_slice(&known).expect("decoding");
        assert_eq!(reloaded, LayerPlacementRecord::Free);
    }

    /// The axis record as the version before #656 reads it: two scales, and no
    /// `deny_unknown_fields`, so the new `scale_kind` key is skipped.
    #[derive(Debug, Deserialize)]
    enum OldScale {
        Linear,
        Log,
    }
    #[derive(Debug, Deserialize)]
    struct OldReaderAxis {
        scale: OldScale,
    }

    fn axis_with(scale: stokesforge_plot::AxisScale) -> AxisSpecRecord {
        let spec = stokesforge_plot::AxisSpec {
            scale,
            ..stokesforge_plot::AxisSpec::default()
        };
        AxisSpecRecord::from(&spec)
    }

    /// #656: an Ln or Log2 axis is read as Log by the version before the
    /// additive field: the graph still opens there, with decade ticks.
    #[test]
    fn an_ln_axis_reads_as_log_in_an_older_version() {
        for scale in [
            stokesforge_plot::AxisScale::Ln,
            stokesforge_plot::AxisScale::Log2,
        ] {
            let bytes = rmp_serde::to_vec_named(&axis_with(scale)).expect("encoding");
            let old: OldReaderAxis = rmp_serde::from_slice(&bytes).expect("old reader");
            assert!(matches!(old.scale, OldScale::Log), "{scale:?}: {old:?}");
            let back: AxisSpecRecord = rmp_serde::from_slice(&bytes).expect("decoding");
            assert_eq!(stokesforge_plot::AxisSpec::from(back).scale, scale);
        }
    }

    /// #656: a scale name this version does not know (a later lot) falls back
    /// to `scale`, instead of losing the graph.
    #[test]
    fn an_unknown_scale_kind_uses_the_scale_field() {
        #[derive(Serialize)]
        struct Later {
            label: String,
            unit: String,
            scale: AxisScaleRecord,
            scale_kind: String,
            auto_range: bool,
            range_min: Option<f64>,
            range_max: Option<f64>,
            grid: bool,
            visible: bool,
            inverted: bool,
        }
        let later = Later {
            label: String::new(),
            unit: String::new(),
            scale: AxisScaleRecord::Log,
            scale_kind: "SomethingFromLater".to_string(),
            auto_range: true,
            range_min: None,
            range_max: None,
            grid: false,
            visible: true,
            inverted: false,
        };
        let bytes = rmp_serde::to_vec_named(&later).expect("encoding");
        let record: AxisSpecRecord = rmp_serde::from_slice(&bytes).expect("decoding");
        assert_eq!(record.scale_kind, Some(AxisScaleKindRecord::Other));
        assert_eq!(
            stokesforge_plot::AxisSpec::from(record).scale,
            stokesforge_plot::AxisScale::Log
        );
    }

    /// #656: a Linear or Log axis writes no new key, so its bytes do not move.
    #[test]
    fn linear_and_log_axes_write_no_scale_kind() {
        for scale in [
            stokesforge_plot::AxisScale::Linear,
            stokesforge_plot::AxisScale::Log,
        ] {
            let bytes = rmp_serde::to_vec_named(&axis_with(scale)).expect("encoding");
            let text = String::from_utf8_lossy(&bytes);
            assert!(!text.contains("scale_kind"), "{scale:?}");
        }
        let bytes = rmp_serde::to_vec_named(&axis_with(stokesforge_plot::AxisScale::Ln)).unwrap();
        assert!(String::from_utf8_lossy(&bytes).contains("scale_kind"));
    }

    fn axis_scaled(scale: stokesforge_plot::AxisScale, offset: f64) -> AxisSpecRecord {
        let spec = stokesforge_plot::AxisSpec {
            scale,
            scale_offset: offset,
            ..stokesforge_plot::AxisSpec::default()
        };
        AxisSpecRecord::from(&spec)
    }

    /// #656: every scale added in the second lot reads as `Linear` in the
    /// version that has no `scale_kind`, and comes back by its kind here.
    #[test]
    fn the_new_scales_read_as_linear_in_an_older_version() {
        use stokesforge_plot::AxisScale;
        for scale in [
            AxisScale::Reciprocal,
            AxisScale::OffsetReciprocal,
            AxisScale::Probability,
            AxisScale::Probit,
            AxisScale::Logit,
        ] {
            let bytes = rmp_serde::to_vec_named(&axis_scaled(scale, 273.15)).expect("encoding");
            let old: OldReaderAxis = rmp_serde::from_slice(&bytes).expect("old reader");
            assert!(matches!(old.scale, OldScale::Linear), "{scale:?}: {old:?}");
            let back: AxisSpecRecord = rmp_serde::from_slice(&bytes).expect("decoding");
            assert_eq!(stokesforge_plot::AxisSpec::from(back).scale, scale);
        }
    }

    /// #665: reference lines round-trip; an axis without any writes no key.
    /// Witness: `skip_serializing_if` dropped, or the field renamed.
    #[test]
    fn reference_lines_round_trip_and_an_empty_list_writes_no_key() {
        let plain =
            rmp_serde::to_vec_named(&AxisSpecRecord::from(&stokesforge_plot::AxisSpec::default()))
                .unwrap();
        assert!(!String::from_utf8_lossy(&plain).contains("reference_lines"));
        // An automatic line writes neither its colour nor its dash (#686).
        let automatic = AxisSpecRecord::from(&stokesforge_plot::AxisSpec {
            reference_lines: vec![stokesforge_plot::ReferenceLine::new(1.0)],
            ..stokesforge_plot::AxisSpec::default()
        });
        let bytes = rmp_serde::to_vec_named(&automatic.reference_lines).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("color") && !text.contains("style"), "{text}");
        let spec = stokesforge_plot::AxisSpec {
            reference_lines: vec![
                stokesforge_plot::ReferenceLine::new(0.0),
                stokesforge_plot::ReferenceLine {
                    color: "#ff0000".to_string(),
                    style: stokesforge_plot::LineStyle::Dash,
                    ..stokesforge_plot::ReferenceLine::new(-2.5)
                },
                stokesforge_plot::ReferenceLine {
                    style: stokesforge_plot::LineStyle::Dot,
                    ..stokesforge_plot::ReferenceLine::new(4.0)
                },
            ],
            ..stokesforge_plot::AxisSpec::default()
        };
        let bytes = rmp_serde::to_vec_named(&AxisSpecRecord::from(&spec)).unwrap();
        assert!(String::from_utf8_lossy(&bytes).contains("reference_lines"));
        let back: AxisSpecRecord = rmp_serde::from_slice(&bytes).unwrap();
        assert_eq!(
            stokesforge_plot::AxisSpec::from(back).reference_lines,
            spec.reference_lines
        );
        // A record written without the key (an older file) reads as empty.
        let old: AxisSpecRecord = rmp_serde::from_slice(&plain).unwrap();
        assert!(stokesforge_plot::AxisSpec::from(old)
            .reference_lines
            .is_empty());
    }

    /// #656: the offset of an Offset Reciprocal axis comes back; the default
    /// one writes no key; a damaged one reads as the default.
    #[test]
    fn an_offset_round_trips_and_a_damaged_one_reads_as_the_default() {
        use stokesforge_plot::{AxisScale, DEFAULT_SCALE_OFFSET};
        let bytes =
            rmp_serde::to_vec_named(&axis_scaled(AxisScale::OffsetReciprocal, 310.15)).unwrap();
        assert!(String::from_utf8_lossy(&bytes).contains("scale_offset"));
        let back: AxisSpecRecord = rmp_serde::from_slice(&bytes).unwrap();
        assert_eq!(stokesforge_plot::AxisSpec::from(back).scale_offset, 310.15);
        let plain =
            rmp_serde::to_vec_named(&axis_scaled(AxisScale::OffsetReciprocal, 273.15)).unwrap();
        assert!(!String::from_utf8_lossy(&plain).contains("scale_offset"));
        for damaged in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut record = axis_scaled(AxisScale::OffsetReciprocal, 5.0);
            record.scale_offset = Some(damaged);
            let bytes = rmp_serde::to_vec_named(&record).unwrap();
            let back: AxisSpecRecord = rmp_serde::from_slice(&bytes).unwrap();
            let spec = stokesforge_plot::AxisSpec::from(back);
            assert_eq!(spec.scale, AxisScale::OffsetReciprocal);
            assert_eq!(spec.scale_offset, DEFAULT_SCALE_OFFSET, "{damaged}");
        }
    }

    /// #676: the factor round-trips; the defaults write no key; a
    /// damaged factor reads as 1. Witness: `skip_serializing_if` dropped, or
    /// the reading filter removed.
    #[test]
    fn a_tick_label_factor_round_trips_and_the_defaults_write_no_key() {
        let plain =
            rmp_serde::to_vec_named(&AxisSpecRecord::from(&stokesforge_plot::AxisSpec::default()))
                .unwrap();
        let text = String::from_utf8_lossy(&plain);
        assert!(!text.contains("tick_label_factor"));
        let spec = stokesforge_plot::AxisSpec {
            tick_label_factor: 100.0,
            ..stokesforge_plot::AxisSpec::default()
        };
        let bytes = rmp_serde::to_vec_named(&AxisSpecRecord::from(&spec)).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("tick_label_factor"));
        let back: AxisSpecRecord = rmp_serde::from_slice(&bytes).unwrap();
        let back = stokesforge_plot::AxisSpec::from(back);
        assert_eq!(back.tick_label_factor, 100.0);
        // A factor of 1 writes nothing; an older file reads as 1.
        let one = stokesforge_plot::AxisSpec {
            tick_label_factor: 1.0,
            ..spec.clone()
        };
        let bytes = rmp_serde::to_vec_named(&AxisSpecRecord::from(&one)).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("tick_label_factor"));
        let old: AxisSpecRecord = rmp_serde::from_slice(&plain).unwrap();
        let old = stokesforge_plot::AxisSpec::from(old);
        assert_eq!(old.tick_label_factor, 1.0);
        for damaged in [f64::NAN, f64::INFINITY, 0.0, -2.0] {
            let mut record = AxisSpecRecord::from(&spec);
            record.tick_label_factor = Some(damaged);
            let bytes = rmp_serde::to_vec_named(&record).unwrap();
            let back: AxisSpecRecord = rmp_serde::from_slice(&bytes).unwrap();
            assert_eq!(
                stokesforge_plot::AxisSpec::from(back).tick_label_factor,
                1.0,
                "{damaged}"
            );
        }
    }

    /// #689: the digits round-trip; the default writes no key; a damaged
    /// value reads as 2. Witness: `skip_serializing_if` dropped, or the reading
    /// filter removed.
    #[test]
    fn tick_label_digits_round_trip_and_the_default_writes_no_key() {
        let plain =
            rmp_serde::to_vec_named(&AxisSpecRecord::from(&stokesforge_plot::AxisSpec::default()))
                .unwrap();
        assert!(!String::from_utf8_lossy(&plain).contains("tick_label_digits"));
        let spec = stokesforge_plot::AxisSpec {
            tick_label_digits: 4,
            ..stokesforge_plot::AxisSpec::default()
        };
        let bytes = rmp_serde::to_vec_named(&AxisSpecRecord::from(&spec)).unwrap();
        assert!(String::from_utf8_lossy(&bytes).contains("tick_label_digits"));
        let back: AxisSpecRecord = rmp_serde::from_slice(&bytes).unwrap();
        assert_eq!(stokesforge_plot::AxisSpec::from(back).tick_label_digits, 4);
        let old: AxisSpecRecord = rmp_serde::from_slice(&plain).unwrap();
        assert_eq!(stokesforge_plot::AxisSpec::from(old).tick_label_digits, 2);
        for damaged in [0u8, 11, 255] {
            let mut record = AxisSpecRecord::from(&spec);
            record.tick_label_digits = Some(damaged);
            let bytes = rmp_serde::to_vec_named(&record).unwrap();
            let back: AxisSpecRecord = rmp_serde::from_slice(&bytes).unwrap();
            assert_eq!(
                stokesforge_plot::AxisSpec::from(back).tick_label_digits,
                2,
                "{damaged}"
            );
        }
    }

    /// #689: the notation round-trips; Automatic writes no key; a name from a
    /// later version reads Automatic. Witness: `serde(other)` removed, or
    /// `skip_serializing_if` dropped.
    #[test]
    fn tick_label_notation_round_trips_and_the_default_writes_no_key() {
        use stokesforge_plot::TickNotation;
        let plain =
            rmp_serde::to_vec_named(&AxisSpecRecord::from(&stokesforge_plot::AxisSpec::default()))
                .unwrap();
        assert!(!String::from_utf8_lossy(&plain).contains("tick_label_notation"));
        for notation in [
            TickNotation::Decimal,
            TickNotation::Scientific,
            TickNotation::Engineering,
        ] {
            let spec = stokesforge_plot::AxisSpec {
                tick_label_notation: notation,
                ..stokesforge_plot::AxisSpec::default()
            };
            let bytes = rmp_serde::to_vec_named(&AxisSpecRecord::from(&spec)).unwrap();
            assert!(String::from_utf8_lossy(&bytes).contains("tick_label_notation"));
            let back: AxisSpecRecord = rmp_serde::from_slice(&bytes).unwrap();
            assert_eq!(
                stokesforge_plot::AxisSpec::from(back).tick_label_notation,
                notation
            );
        }
        let old: AxisSpecRecord = rmp_serde::from_slice(&plain).unwrap();
        assert_eq!(
            stokesforge_plot::AxisSpec::from(old).tick_label_notation,
            TickNotation::Automatic
        );
        #[derive(Serialize)]
        enum Future {
            Hexadecimal,
        }
        let unknown = rmp_serde::to_vec_named(&Future::Hexadecimal).unwrap();
        let reloaded: TickNotationRecord = rmp_serde::from_slice(&unknown).unwrap();
        assert_eq!(reloaded, TickNotationRecord::Automatic);
    }

    /// #657: the derived unit round-trips, the default writes no key, a name
    /// from a later version reads as a plain mirror. Witness:
    /// `skip_serializing_if` dropped, or the `Other` arm removed.
    #[test]
    fn a_derived_unit_round_trips_and_the_default_writes_no_key() {
        let plain =
            rmp_serde::to_vec_named(&AxisSpecRecord::from(&stokesforge_plot::AxisSpec::default()))
                .unwrap();
        assert!(!String::from_utf8_lossy(&plain).contains("derived"));
        for derivation in stokesforge_plot::AxisDerivation::ALL {
            let spec = stokesforge_plot::AxisSpec {
                derived: Some(derivation),
                ..stokesforge_plot::AxisSpec::default()
            };
            let bytes = rmp_serde::to_vec_named(&AxisSpecRecord::from(&spec)).unwrap();
            assert!(String::from_utf8_lossy(&bytes).contains("derived"));
            let back: AxisSpecRecord = rmp_serde::from_slice(&bytes).unwrap();
            assert_eq!(
                stokesforge_plot::AxisSpec::from(back).derived,
                Some(derivation)
            );
        }
        let old: AxisSpecRecord = rmp_serde::from_slice(&plain).unwrap();
        assert_eq!(stokesforge_plot::AxisSpec::from(old).derived, None);
    }

    /// A file written before the addition of the text colors (graph
    /// title, title and scale of the axes) reads back: the absent fields
    /// come back empty, that is to say in automatic color.
    #[test]
    fn a_spec_from_before_the_text_colors_reads_back_as_automatic() {
        #[derive(Serialize)]
        struct OldAxis {
            label: String,
            unit: String,
            scale: AxisScaleRecord,
            auto_range: bool,
            range_min: Option<f64>,
            range_max: Option<f64>,
            grid: bool,
            visible: bool,
            inverted: bool,
        }
        #[derive(Serialize)]
        struct OldSpec {
            title: String,
            panels: Vec<PanelSpecRecord>,
            background: String,
        }
        let axis = OldAxis {
            label: "Time".to_string(),
            unit: "s".to_string(),
            scale: AxisScaleRecord::Linear,
            auto_range: true,
            range_min: None,
            range_max: None,
            grid: false,
            visible: true,
            inverted: false,
        };
        let bytes = rmp_serde::to_vec_named(&axis).expect("encoding");
        let reloaded: AxisSpecRecord = rmp_serde::from_slice(&bytes).expect("decoding");
        assert_eq!(reloaded.label, "Time");
        assert_eq!(reloaded.title_color, "");
        assert_eq!(reloaded.tick_color, "");
        assert!(
            reloaded.title_visible,
            "an old axis keeps its title visible"
        );
        // #344: an old axis keeps its ticks, outward.
        assert!(reloaded.ticks, "an old axis keeps its ticks");
        assert_eq!(reloaded.tick_direction, TickDirectionRecord::Out);
        assert!(!reloaded.minor_ticks, "an old axis has no minor ticks");
        assert_eq!(reloaded.minor_tick_count, None);
        assert_eq!(
            reloaded.label_every, 1,
            "an old axis writes all its numbers"
        );
        // #344: the "Advanced" tick settings are absent = automatic.
        assert_eq!(reloaded.tick_length, None);
        assert_eq!(reloaded.minor_tick_length, None);
        assert_eq!(reloaded.tick_width, None);
        assert_eq!(reloaded.tick_mark_color, "");
        // #545: the tick numbers of an old axis are Auto.
        assert_eq!(reloaded.tick_label_size, None);

        let spec = OldSpec {
            title: "Old".to_string(),
            panels: vec![PanelSpecRecord::default()],
            background: "#000000".to_string(),
        };
        let bytes = rmp_serde::to_vec_named(&spec).expect("encoding");
        let reloaded: PlotSpecRecord = rmp_serde::from_slice(&bytes).expect("decoding");
        assert_eq!(reloaded.title, "Old");
        assert!(
            reloaded.title_visible,
            "an old graph keeps its title visible"
        );
        assert_eq!(reloaded.title_color, "");
        // #550: an old graph has no graph-level text or axes colour.
        assert_eq!(reloaded.text_color, "");
        assert_eq!(reloaded.axes_color, "");
        // And an empty one is not written: such files stay byte-identical.
        let written = rmp_serde::to_vec_named(&reloaded).expect("encoding");
        let text = String::from_utf8_lossy(&written);
        assert!(!text.contains("text_color") && !text.contains("axes_color"));
        // #398: an old graph is on the grid, and its panels have no free frame.
        assert_eq!(reloaded.layer_placement, LayerPlacementRecord::Grid);
        assert_eq!(reloaded.panels[0].free_frame, None);
        assert!(
            reloaded.stale_warning,
            "an old graph keeps the out-of-date data warning"
        );
        // #394: an old graph records no frame size = legacy 480 x 360 pt.
        assert!(reloaded.frame_widths.is_empty());
        assert!(reloaded.frame_heights.is_empty());
        // #405: nor the fixed figure or the position of the frame = Auto.
        assert!(!reloaded.fixed_figure);
        assert_eq!(reloaded.figure_left, None);
        assert_eq!(reloaded.figure_top, None);
        // #426: nor a page.
        assert_eq!(reloaded.free_page, None);
    }
}

#[cfg(test)]
mod layer_stacking_tests {
    use super::*;

    /// #398: a file written before the stacking key and the layer background
    /// reads them as 0 and Auto. Witness: `#[serde(default)]` removed from
    /// either field makes the decoding fail.
    #[test]
    fn a_panel_without_stack_or_background_reads_the_defaults() {
        let record = PanelSpecRecord {
            free_frame: Some(FreeFrameRecord {
                left: 1.0,
                top: 2.0,
                width: 3.0,
                height: 4.0,
                stack: 9,
            }),
            layer_background: "#112233".to_string(),
            ..PanelSpecRecord::default()
        };
        let bytes = rmp_serde::to_vec_named(&record).expect("encoding");
        let mut value: rmpv::Value = rmp_serde::from_slice(&bytes).expect("value");
        let rmpv::Value::Map(entries) = &mut value else {
            panic!("a record is a map");
        };
        entries.retain(|(key, _)| key.as_str() != Some("layer_background"));
        for (key, frame) in entries.iter_mut() {
            if key.as_str() == Some("free_frame") {
                if let rmpv::Value::Map(fields) = frame {
                    fields.retain(|(name, _)| name.as_str() != Some("stack"));
                }
            }
        }
        let old = rmp_serde::to_vec_named(&value).expect("encoding");
        let back: PanelSpecRecord = rmp_serde::from_slice(&old).expect("decoding");
        assert_eq!(back.layer_background, "");
        assert_eq!(back.free_frame.expect("frame").stack, 0);
    }
}

#[cfg(test)]
mod visibility_tests {
    use super::*;
    #[test]
    fn earlier_objects_without_a_visible_field_read_back_visible() {
        #[derive(Serialize)]
        struct OldText {
            text: String,
            x: f64,
            y: f64,
            axis: SeriesAxisRecord,
            color: String,
            size: f64,
            rotation: f64,
        }
        #[derive(Serialize)]
        struct OldShape {
            kind: ShapeKindRecord,
            x1: f64,
            y1: f64,
            x2: f64,
            y2: f64,
            axis: SeriesAxisRecord,
            line_width: f64,
        }
        let bytes = rmp_serde::to_vec_named(&OldText {
            text: "Peak".into(),
            x: 1.0,
            y: 2.0,
            axis: SeriesAxisRecord::Left,
            color: String::new(),
            size: 16.0,
            rotation: 0.0,
        })
        .unwrap();
        let text: AnnotationSpecRecord = rmp_serde::from_slice(&bytes).unwrap();
        let bytes = rmp_serde::to_vec_named(&OldShape {
            kind: ShapeKindRecord::Rectangle,
            x1: 0.0,
            y1: 0.0,
            x2: 1.0,
            y2: 1.0,
            axis: SeriesAxisRecord::Left,
            line_width: 1.5,
        })
        .unwrap();
        let shape: ShapeSpecRecord = rmp_serde::from_slice(&bytes).unwrap();
        assert!(text.visible);
        assert!(shape.visible);
    }
}

#[cfg(test)]
mod title_visibility_tests {
    use super::*;
    #[test]
    fn hidden_titles_and_old_absent_fields() {
        let mut record = PlotSpecRecord {
            title_visible: false,
            ..Default::default()
        };
        record.panels[0].title_visible = false;
        record.panels[0].bottom.title_visible = false;
        let bytes = rmp_serde::to_vec_named(&record).unwrap();
        let reloaded: PlotSpecRecord = rmp_serde::from_slice(&bytes).unwrap();
        assert_eq!(reloaded, record);
        let mut value = rmpv::decode::read_value(&mut std::io::Cursor::new(bytes)).unwrap();
        fn remove_field(value: &mut rmpv::Value) {
            match value {
                rmpv::Value::Map(fields) => {
                    fields.retain(|(key, _)| key.as_str() != Some("title_visible"));
                    for (_, value) in fields {
                        remove_field(value);
                    }
                }
                rmpv::Value::Array(values) => {
                    for value in values {
                        remove_field(value);
                    }
                }
                _ => {}
            }
        }
        remove_field(&mut value);
        let mut old = Vec::new();
        rmpv::encode::write_value(&mut old, &value).unwrap();
        let reloaded: PlotSpecRecord = rmp_serde::from_slice(&old).unwrap();
        assert!(reloaded.title_visible);
        assert!(reloaded.panels[0].title_visible);
        for side in [
            &reloaded.panels[0].bottom,
            &reloaded.panels[0].left,
            &reloaded.panels[0].right,
            &reloaded.panels[0].top,
        ] {
            assert!(side.title_visible);
        }
    }
}

/// Geometry of a window, as it is written in the file
/// (`crate::WindowGeometry` on the API side).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct WindowGeometryRecord {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
    /// `None`: never saved, the application applies its default
    /// layout.
    #[serde(default)]
    pub(crate) view: Option<WindowViewRecord>,
}

/// Display state of a window (`crate::WindowView`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct WindowViewRecord {
    pub(crate) mode: WindowModeRecord,
    #[serde(default)]
    pub(crate) collapsed: bool,
    #[serde(default)]
    pub(crate) stack: u32,
}

/// Mode of a window (`crate::WindowMode`). An unknown value reads as
/// `Closed`: graceful degradation, never a load failure
/// (invariant 10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum WindowModeRecord {
    Open,
    Maximized,
    #[serde(other)]
    Closed,
}

impl FileBody {
    /// The number written in the header of this body: the oldest that reads it
    /// right. 2 only with a column that follows an X value (#784), which an
    /// older version would follow by row number.
    pub(crate) fn format_version(&self) -> u32 {
        let follows_a_value = self
            .transposes
            .iter()
            .any(|link| link.rows.iter().any(|row| row.value.is_some()));
        if follows_a_value {
            FORMAT_VERSION
        } else {
            1
        }
    }
}
