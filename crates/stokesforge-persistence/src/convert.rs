//! Hand-written conversions between the transport structures
//! (`schema.rs`) and the in-memory model (`stokesforge_core`). The format is not
//! derived from the model (see the crate doc): these functions are the only
//! place where the two worlds meet.

use stokesforge_core::column::MAX_COLUMN_ROWS;
use stokesforge_core::{
    Column, ColumnFormula, ColumnMeta, ColumnRole, ColumnType, ColumnValues, CoreError,
    FormulaPart, MixedCell, Node, NodeId, NodeKind, RawSheetMark, RemoteRef, ValueBlock,
    WindowMeta,
};
use stokesforge_plot::{
    AnnotationSpec, AxisDerivation, AxisScale, AxisSpec, ColorBarOrientation, ColorBarPosition,
    ColorBarScale, ColorBarSegment, ColorBarSpec, ColorBarTicks, ColorBarValue, CurveColorSource,
    FreeFrame, FreePage, GridSlack, LayerPlacement, LegendPosition, LegendSpec, LegendText,
    LegendTextFrom, LineSpec, LineStyle, PanelSpec, PlotSpec, PlotType, SeriesSpec, ShapeKind,
    ShapeSpec, SymbolShape, SymbolSpec, TickDirection, TickNotation,
};

use crate::right_axis;
use crate::schema::{
    AnnotationSpecRecord, AxisDerivationRecord, AxisScaleKindRecord, AxisScaleRecord,
    AxisSpecRecord, ColorBarRecord, ColorBarSegmentRecord, ExtensionNotesRecord, FormulaPartRecord,
    FreeFrameRecord, FreePageRecord, GraphBaseRecord, GridSlackRecord, GroupGradientRecord,
    GroupNameRecord, KindRecord, LayerPlacementRecord, LegendOffsetRecord, LegendPositionRecord,
    LegendSpecRecord, LineSpecRecord, LineStyleRecord, NodeRecord, NoteValueRecord,
    OverlaySpecRecord, PanelSpecRecord, PlotSpecRecord, PlotTypeRecord, ReferenceLineRecord,
    ReferenceLineStyleRecord, RemoteRefRecord, RoleRecord, SavedColorsRecord, SavedGradientRecord,
    SeriesAxisRecord, SeriesSpecRecord, ShapeKindRecord, ShapeSpecRecord, SymbolShapeRecord,
    SymbolSpecRecord, TextAlignRecord, TextAnchorRecord, TextFontRecord, TickDirectionRecord,
    TickNotationRecord, TypeRecord, ValuesRecord, WindowGeometryRecord, WindowModeRecord,
    WindowViewRecord, MIXED_TAG_EMPTY, MIXED_TAG_NUMBER, MIXED_TAG_TEXT,
};

/// Upper bound of a panel coordinate (`row`/`column`) read from a file
/// (B2, `guide-de-correction-robustesse.md` §F3/F4): a screen does not hold
/// 10,000 rows or columns of subgraphs. Beyond that, `record.row as usize`
/// does not panic by itself, but the overflow moves further on, into
/// `PlotSpec::rows()`/`columns()` (`max + 1`).
pub(crate) const MAX_PANEL_POSITION: u64 = 10_000;

/// Upper bound of `histogram_bins` read from a file (B4, same section of the
/// guide) — the same as the one `stokesforge_plot::BinCount` now imposes
/// at the type level (`stokesforge_plot::MAX_HISTOGRAM_BINS`): a single figure to
/// change if it ever had to move. `ConvertError::ZeroHistogramBins`
/// already bounds the low end; this one bounds the high end, before the renderer asks for
/// the allocation that would `abort()` the process (tens of
/// gigabytes, `edges` and `counts` together).
pub(crate) use stokesforge_plot::MAX_HISTOGRAM_BINS;

/// Schema → model decoding error that is not the core's business: an
/// inconsistent float buffer length, or a column whose
/// decoded type and values do not agree (should never
/// happen for a file written by this crate — sign of a corrupted
/// file).
#[derive(Debug)]
pub(crate) enum ConvertError {
    /// The `Float` buffer of a column has a length that is not a multiple of 8
    /// (an `f64` is 8 bytes).
    BadFloatLength(usize),
    /// A tag of `ValuesRecord::Mixed` is neither `0` (empty), nor `1`
    /// (number), nor `2` (text): nothing then says in which of the two
    /// value arrays to look for the following rows.
    BadMixedTag(u8),
    /// The three arrays of `ValuesRecord::Mixed` do not agree: the
    /// tags announce more (or fewer) numbers or texts than the
    /// arrays carry.
    BadMixedLength {
        /// What the tags announce.
        expected: usize,
        /// What the corresponding array carries.
        found: usize,
        /// `"numbers"` or `"texts"`, for the message.
        what: &'static str,
    },
    /// A column of the file announces more rows than
    /// `stokesforge_core::column::MAX_COLUMN_ROWS` (#316): refused before
    /// any allocation, so that a forged file does not reserve
    /// gigabytes.
    TooManyRows {
        /// Number of rows announced by the file.
        found: usize,
        /// Accepted cap.
        limit: usize,
    },
    /// `Column::from_block` refused the rebuilt (type, values) pair.
    Core(CoreError),
    /// `histogram_bins` of a series is 0 in the file. `stokesforge-plot`
    /// expresses this field as `NonZeroU32` (decision R2: zero bins has no
    /// interesting repair, better to refuse to build it) — never
    /// happens for a file written by this crate, sign of a
    /// corrupted file or one written by a third-party tool.
    ZeroHistogramBins,
    /// `histogram_bins` exceeds [`MAX_HISTOGRAM_BINS`] (B4): same spirit as
    /// `ZeroHistogramBins`, the other end of the interval.
    HistogramBinsTooLarge(u32),
    /// `row`/`column` of a panel exceeds [`MAX_PANEL_POSITION`] (B2).
    PanelPositionOutOfBounds {
        /// Row read from the file, out of bounds.
        row: u64,
        /// Column read from the file, out of bounds.
        column: u64,
    },
}

impl From<ColumnType> for TypeRecord {
    fn from(value: ColumnType) -> Self {
        match value {
            ColumnType::Numeric => TypeRecord::Numeric,
            ColumnType::DateTime => TypeRecord::DateTime,
            ColumnType::Mixed => TypeRecord::Mixed,
        }
    }
}

impl From<TypeRecord> for ColumnType {
    fn from(value: TypeRecord) -> Self {
        match value {
            TypeRecord::Numeric => ColumnType::Numeric,
            TypeRecord::DateTime => ColumnType::DateTime,
            TypeRecord::Mixed => ColumnType::Mixed,
        }
    }
}

impl From<ColumnRole> for RoleRecord {
    fn from(value: ColumnRole) -> Self {
        match value {
            ColumnRole::X => RoleRecord::X,
            ColumnRole::Y => RoleRecord::Y,
            ColumnRole::X2 => RoleRecord::X2,
            ColumnRole::Y2 => RoleRecord::Y2,
            ColumnRole::X3 => RoleRecord::X3,
            ColumnRole::Y3 => RoleRecord::Y3,
            ColumnRole::X4 => RoleRecord::X4,
            ColumnRole::Y4 => RoleRecord::Y4,
            ColumnRole::Z => RoleRecord::Z,
            ColumnRole::XError => RoleRecord::XError,
            ColumnRole::YError => RoleRecord::YError,
            ColumnRole::Label => RoleRecord::Label,
            ColumnRole::None => RoleRecord::None,
        }
    }
}

impl From<RoleRecord> for ColumnRole {
    fn from(value: RoleRecord) -> Self {
        match value {
            RoleRecord::X => ColumnRole::X,
            RoleRecord::Y => ColumnRole::Y,
            RoleRecord::X2 => ColumnRole::X2,
            RoleRecord::Y2 => ColumnRole::Y2,
            RoleRecord::X3 => ColumnRole::X3,
            RoleRecord::Y3 => ColumnRole::Y3,
            RoleRecord::X4 => ColumnRole::X4,
            RoleRecord::Y4 => ColumnRole::Y4,
            RoleRecord::Z => ColumnRole::Z,
            RoleRecord::XError => ColumnRole::XError,
            RoleRecord::YError => ColumnRole::YError,
            RoleRecord::Label => ColumnRole::Label,
            RoleRecord::None => ColumnRole::None,
        }
    }
}

// -- PlotSpec (phase R3) ------------------------------------------------

/// The scale an older reader opens the axis with (#656): the nearest of the
/// two it knows, `Log` for every logarithmic scale and `Linear` for a scale
/// added later. The real one goes in [`scale_kind_record`].
impl From<AxisScale> for AxisScaleRecord {
    fn from(value: AxisScale) -> Self {
        match value {
            AxisScale::Log | AxisScale::Ln | AxisScale::Log2 => AxisScaleRecord::Log,
            AxisScale::Linear
            | AxisScale::Reciprocal
            | AxisScale::OffsetReciprocal
            | AxisScale::Probability
            | AxisScale::Probit
            | AxisScale::Logit => AxisScaleRecord::Linear,
        }
    }
}

/// The additive field that says the real scale, written only when
/// [`AxisScaleRecord`] cannot (nothing for Linear and Log: those files stay
/// byte-identical to the earlier ones).
fn scale_kind_record(value: AxisScale) -> Option<AxisScaleKindRecord> {
    match value {
        AxisScale::Linear | AxisScale::Log => None,
        AxisScale::Ln => Some(AxisScaleKindRecord::Ln),
        AxisScale::Log2 => Some(AxisScaleKindRecord::Log2),
        AxisScale::Reciprocal => Some(AxisScaleKindRecord::Reciprocal),
        AxisScale::OffsetReciprocal => Some(AxisScaleKindRecord::OffsetReciprocal),
        AxisScale::Probability => Some(AxisScaleKindRecord::Probability),
        AxisScale::Probit => Some(AxisScaleKindRecord::Probit),
        AxisScale::Logit => Some(AxisScaleKindRecord::Logit),
    }
}

/// The offset an axis writes: only a value that is not the default one, so no
/// file of an ordinary axis carries the key (#656). Written whatever the scale,
/// so an offset typed, then left by switching scale, comes back with the file.
fn scale_offset_record(axis: &AxisSpec) -> Option<f64> {
    (axis.scale_offset != stokesforge_plot::DEFAULT_SCALE_OFFSET).then_some(axis.scale_offset)
}

/// The offset of a file: absent or not finite reads as the default one.
fn scale_offset_from_record(offset: Option<f64>) -> f64 {
    offset
        .filter(|value| value.is_finite())
        .unwrap_or(stokesforge_plot::DEFAULT_SCALE_OFFSET)
}

/// The factor an axis writes: only a value that is not 1 (#676), whatever the
/// scale, so a factor left by switching scale comes back with the file.
fn tick_label_factor_record(axis: &AxisSpec) -> Option<f64> {
    (axis.tick_label_factor != 1.0).then_some(axis.tick_label_factor)
}

/// The factor of a file: absent, not finite or not above 0 reads as 1.
fn tick_label_factor_from_record(factor: Option<f64>) -> f64 {
    factor
        .filter(|value| value.is_finite() && *value > 0.0)
        .unwrap_or(1.0)
}

/// The digits an axis writes: only a value that is not the default (#689).
fn tick_label_digits_record(axis: &AxisSpec) -> Option<u8> {
    let digits = axis.tick_label_digits();
    (digits != usize::from(stokesforge_plot::DEFAULT_TICK_LABEL_DIGITS)).then_some(digits as u8)
}

/// The digits of a file: absent or outside 1..=10 reads as the default.
fn tick_label_digits_from_record(digits: Option<u8>) -> u8 {
    digits
        .filter(|value| stokesforge_plot::TICK_LABEL_DIGITS_RANGE.contains(value))
        .unwrap_or(stokesforge_plot::DEFAULT_TICK_LABEL_DIGITS)
}

/// The notation an axis writes: only one that is not Automatic (#689).
fn tick_label_notation_record(axis: &AxisSpec) -> Option<TickNotationRecord> {
    match axis.tick_label_notation {
        TickNotation::Automatic => None,
        TickNotation::Decimal => Some(TickNotationRecord::Decimal),
        TickNotation::Scientific => Some(TickNotationRecord::Scientific),
        TickNotation::Engineering => Some(TickNotationRecord::Engineering),
    }
}

/// The notation of a file: absent or unknown reads Automatic.
fn tick_label_notation_from_record(record: Option<TickNotationRecord>) -> TickNotation {
    match record {
        None | Some(TickNotationRecord::Automatic) => TickNotation::Automatic,
        Some(TickNotationRecord::Decimal) => TickNotation::Decimal,
        Some(TickNotationRecord::Scientific) => TickNotation::Scientific,
        Some(TickNotationRecord::Engineering) => TickNotation::Engineering,
    }
}

/// The derived unit of a top axis (#657), written only when set.
fn derived_record(axis: &AxisSpec) -> Option<AxisDerivationRecord> {
    use stokesforge_plot::AxisDerivation as D;
    axis.derived.map(|derivation| match derivation {
        D::NmToWavenumber => AxisDerivationRecord::NmToWavenumber,
        D::NmToEv => AxisDerivationRecord::NmToEv,
        D::WavenumberToNm => AxisDerivationRecord::WavenumberToNm,
        D::WavenumberToEv => AxisDerivationRecord::WavenumberToEv,
        D::EvToNm => AxisDerivationRecord::EvToNm,
    })
}

/// The derived unit of a file; a name from a later version is a plain mirror.
fn derived_from_record(record: Option<AxisDerivationRecord>) -> Option<AxisDerivation> {
    use AxisDerivation as D;
    match record? {
        AxisDerivationRecord::NmToWavenumber => Some(D::NmToWavenumber),
        AxisDerivationRecord::NmToEv => Some(D::NmToEv),
        AxisDerivationRecord::WavenumberToNm => Some(D::WavenumberToNm),
        AxisDerivationRecord::WavenumberToEv => Some(D::WavenumberToEv),
        AxisDerivationRecord::EvToNm => Some(D::EvToNm),
        AxisDerivationRecord::Other => None,
    }
}

/// The scale of a file: the kind when this version knows it, `scale`
/// otherwise (absent kind, or a name from a later version).
fn scale_from_records(scale: AxisScaleRecord, kind: Option<AxisScaleKindRecord>) -> AxisScale {
    match kind {
        Some(AxisScaleKindRecord::Ln) => AxisScale::Ln,
        Some(AxisScaleKindRecord::Log2) => AxisScale::Log2,
        Some(AxisScaleKindRecord::Reciprocal) => AxisScale::Reciprocal,
        Some(AxisScaleKindRecord::OffsetReciprocal) => AxisScale::OffsetReciprocal,
        Some(AxisScaleKindRecord::Probability) => AxisScale::Probability,
        Some(AxisScaleKindRecord::Probit) => AxisScale::Probit,
        Some(AxisScaleKindRecord::Logit) => AxisScale::Logit,
        Some(AxisScaleKindRecord::Other) | None => match scale {
            AxisScaleRecord::Linear => AxisScale::Linear,
            AxisScaleRecord::Log => AxisScale::Log,
        },
    }
}

impl From<&PlotType> for PlotTypeRecord {
    fn from(value: &PlotType) -> Self {
        match value {
            PlotType::Scatter => PlotTypeRecord::Scatter,
            PlotType::Line => PlotTypeRecord::Line,
            PlotType::LineScatter => PlotTypeRecord::LineScatter,
            PlotType::Bar => PlotTypeRecord::Bar,
            PlotType::Histogram => PlotTypeRecord::Histogram,
            PlotType::ErrorBar => PlotTypeRecord::ErrorBar,
            // The in-memory model already carries the raw name and content
            // (C5, level 2): making them go through again identically
            // is what makes two successive saves byte-identical
            // (B20) even when a series has an unknown plot type.
            PlotType::Unknown(raw) => PlotTypeRecord::Unknown(raw.clone()),
        }
    }
}

impl From<PlotTypeRecord> for PlotType {
    fn from(value: PlotTypeRecord) -> Self {
        match value {
            PlotTypeRecord::Scatter => PlotType::Scatter,
            PlotTypeRecord::Line => PlotType::Line,
            PlotTypeRecord::LineScatter => PlotType::LineScatter,
            PlotTypeRecord::Bar => PlotType::Bar,
            PlotTypeRecord::Histogram => PlotType::Histogram,
            PlotTypeRecord::ErrorBar => PlotType::ErrorBar,
            PlotTypeRecord::Unknown(raw) => PlotType::Unknown(raw),
        }
    }
}

impl From<stokesforge_plot::TextAlign> for TextAlignRecord {
    fn from(value: stokesforge_plot::TextAlign) -> Self {
        match value {
            stokesforge_plot::TextAlign::Left => Self::Left,
            stokesforge_plot::TextAlign::Center => Self::Center,
            stokesforge_plot::TextAlign::Right => Self::Right,
        }
    }
}

impl From<TextAlignRecord> for stokesforge_plot::TextAlign {
    fn from(value: TextAlignRecord) -> Self {
        match value {
            TextAlignRecord::Left => Self::Left,
            TextAlignRecord::Center => Self::Center,
            TextAlignRecord::Right => Self::Right,
        }
    }
}

impl From<LineStyle> for LineStyleRecord {
    fn from(value: LineStyle) -> Self {
        match value {
            LineStyle::None => LineStyleRecord::None,
            LineStyle::Solid => LineStyleRecord::Solid,
            LineStyle::Dash => LineStyleRecord::Dash,
            LineStyle::Dot => LineStyleRecord::Dot,
            LineStyle::DashDot => LineStyleRecord::DashDot,
        }
    }
}

impl From<LineStyleRecord> for LineStyle {
    fn from(value: LineStyleRecord) -> Self {
        match value {
            LineStyleRecord::None => LineStyle::None,
            LineStyleRecord::Solid => LineStyle::Solid,
            LineStyleRecord::Dash => LineStyle::Dash,
            LineStyleRecord::Dot => LineStyle::Dot,
            LineStyleRecord::DashDot => LineStyle::DashDot,
        }
    }
}

impl From<SymbolShape> for SymbolShapeRecord {
    fn from(value: SymbolShape) -> Self {
        match value {
            SymbolShape::None => SymbolShapeRecord::None,
            SymbolShape::Circle => SymbolShapeRecord::Circle,
            SymbolShape::Square => SymbolShapeRecord::Square,
            SymbolShape::Triangle => SymbolShapeRecord::Triangle,
            SymbolShape::Diamond => SymbolShapeRecord::Diamond,
            SymbolShape::Plus => SymbolShapeRecord::Plus,
            SymbolShape::Cross => SymbolShapeRecord::Cross,
        }
    }
}

impl From<SymbolShapeRecord> for SymbolShape {
    fn from(value: SymbolShapeRecord) -> Self {
        match value {
            SymbolShapeRecord::None => SymbolShape::None,
            SymbolShapeRecord::Circle => SymbolShape::Circle,
            SymbolShapeRecord::Square => SymbolShape::Square,
            SymbolShapeRecord::Triangle => SymbolShape::Triangle,
            SymbolShapeRecord::Diamond => SymbolShape::Diamond,
            SymbolShapeRecord::Plus => SymbolShape::Plus,
            SymbolShapeRecord::Cross => SymbolShape::Cross,
        }
    }
}

impl From<LegendPosition> for LegendPositionRecord {
    fn from(value: LegendPosition) -> Self {
        match value {
            LegendPosition::TopLeft => LegendPositionRecord::TopLeft,
            LegendPosition::TopRight => LegendPositionRecord::TopRight,
            LegendPosition::BottomLeft => LegendPositionRecord::BottomLeft,
            LegendPosition::BottomRight => LegendPositionRecord::BottomRight,
        }
    }
}

impl From<LegendPositionRecord> for LegendPosition {
    fn from(value: LegendPositionRecord) -> Self {
        match value {
            LegendPositionRecord::TopLeft => LegendPosition::TopLeft,
            LegendPositionRecord::TopRight => LegendPosition::TopRight,
            LegendPositionRecord::BottomLeft => LegendPosition::BottomLeft,
            LegendPositionRecord::BottomRight => LegendPosition::BottomRight,
        }
    }
}

impl From<&LineSpec> for LineSpecRecord {
    fn from(value: &LineSpec) -> Self {
        Self {
            color: value.color.clone(),
            style: value.style.into(),
            width: value.width,
        }
    }
}

impl From<LineSpecRecord> for LineSpec {
    fn from(value: LineSpecRecord) -> Self {
        Self {
            color: value.color,
            style: value.style.into(),
            width: value.width,
        }
    }
}

impl From<&SymbolSpec> for SymbolSpecRecord {
    fn from(value: &SymbolSpec) -> Self {
        Self {
            shape: value.shape.into(),
            size: value.size,
            color: value.color.clone(),
            edge_color: value.edge_color.clone(),
            every: value.every.get(),
        }
    }
}

impl From<SymbolSpecRecord> for SymbolSpec {
    fn from(value: SymbolSpecRecord) -> Self {
        Self {
            shape: value.shape.into(),
            size: value.size,
            color: value.color,
            edge_color: value.edge_color,
            every: stokesforge_plot::SymbolEvery::from_stored(value.every),
        }
    }
}

fn font_to_record(font: &stokesforge_plot::TextFont) -> TextFontRecord {
    TextFontRecord {
        family: font.family.clone(),
        size: font.size,
        width: font.width,
        align: font.align.into(),
        bold: font.bold,
        italic: font.italic,
    }
}

fn record_to_font(record: TextFontRecord) -> stokesforge_plot::TextFont {
    stokesforge_plot::TextFont {
        family: record.family,
        size: record.size,
        width: record.width,
        align: record.align.into(),
        bold: record.bold,
        italic: record.italic,
    }
}

impl From<&AxisSpec> for AxisSpecRecord {
    fn from(value: &AxisSpec) -> Self {
        Self {
            label: value.label.clone(),
            unit: value.unit.clone(),
            scale: value.scale.into(),
            scale_kind: scale_kind_record(value.scale),
            scale_offset: scale_offset_record(value),
            tick_label_factor: tick_label_factor_record(value),
            tick_label_digits: tick_label_digits_record(value),
            tick_label_notation: tick_label_notation_record(value),
            derived: derived_record(value),
            auto_range: value.auto_range,
            range_min: value.range_min,
            range_max: value.range_max,
            grid: value.grid,
            visible: value.visible,
            inverted: value.inverted,
            title_color: value.title_color.clone(),
            title_visible: value.title_visible,
            title_anchor: value.title_anchor.map(anchor_to_record),
            title_font: font_to_record(&value.title_font),
            tick_color: value.tick_color.clone(),
            mirror: value.mirror,
            tick_labels: value.tick_labels,
            ticks: value.ticks,
            minor_ticks: value.minor_ticks,
            minor_tick_count: value.minor_tick_count,
            label_every: value.label_every,
            tick_length: value.tick_length,
            minor_tick_length: value.minor_tick_length,
            tick_width: value.tick_width,
            tick_mark_color: value.tick_mark_color.clone(),
            tick_label_size: value.tick_label_size,
            tick_label_family: value.tick_label_family.clone(),
            tick_label_bold: value.tick_label_bold,
            tick_label_italic: value.tick_label_italic,
            tick_label_color: value.tick_label_color.clone(),
            // A value that is not a number would not survive the JSON text.
            reference_lines: value
                .reference_lines
                .iter()
                .filter(|line| line.value.is_finite())
                .map(|line| ReferenceLineRecord {
                    value: line.value,
                    color: line.color.clone(),
                    style: match line.style {
                        LineStyle::Dash => ReferenceLineStyleRecord::Dash,
                        LineStyle::Dot => ReferenceLineStyleRecord::Dot,
                        // A reference line has no other dash.
                        LineStyle::None | LineStyle::Solid | LineStyle::DashDot => {
                            ReferenceLineStyleRecord::Solid
                        }
                    },
                })
                .collect(),
            tick_direction: match value.tick_direction {
                TickDirection::Out => TickDirectionRecord::Out,
                TickDirection::In => TickDirectionRecord::In,
                TickDirection::Both => TickDirectionRecord::Both,
            },
        }
    }
}

/// The axis title of a file (#506): the old label and unit pair joined into
/// one text, the same way [`AxisSpec::display_label`] draws it, so an old file
/// keeps its look. An empty title stays empty.
fn folded_axis_title(label: String, unit: String) -> String {
    if unit.is_empty() {
        return label;
    }
    AxisSpec {
        label,
        unit,
        ..AxisSpec::default()
    }
    .display_label()
}

impl From<AxisSpecRecord> for AxisSpec {
    fn from(value: AxisSpecRecord) -> Self {
        Self {
            label: folded_axis_title(value.label, value.unit),
            unit: String::new(),
            scale: scale_from_records(value.scale, value.scale_kind),
            scale_offset: scale_offset_from_record(value.scale_offset),
            auto_range: value.auto_range,
            range_min: value.range_min,
            range_max: value.range_max,
            grid: value.grid,
            visible: value.visible,
            inverted: value.inverted,
            title_color: value.title_color,
            title_visible: value.title_visible,
            title_anchor: value.title_anchor.map(record_to_anchor),
            title_font: record_to_font(value.title_font),
            tick_color: value.tick_color,
            mirror: value.mirror,
            tick_labels: value.tick_labels,
            ticks: value.ticks,
            minor_ticks: value.minor_ticks,
            minor_tick_count: value.minor_tick_count,
            label_every: value.label_every,
            tick_length: value.tick_length,
            minor_tick_length: value.minor_tick_length,
            tick_width: value.tick_width,
            tick_mark_color: value.tick_mark_color,
            tick_label_size: value.tick_label_size,
            tick_label_family: value.tick_label_family,
            tick_label_bold: value.tick_label_bold,
            tick_label_italic: value.tick_label_italic,
            tick_label_color: value.tick_label_color,
            reference_lines: value
                .reference_lines
                .into_iter()
                .map(|line| stokesforge_plot::ReferenceLine {
                    value: line.value,
                    color: line.color,
                    style: match line.style {
                        ReferenceLineStyleRecord::Solid => LineStyle::Solid,
                        ReferenceLineStyleRecord::Dash => LineStyle::Dash,
                        ReferenceLineStyleRecord::Dot => LineStyle::Dot,
                    },
                })
                .collect(),
            tick_label_factor: tick_label_factor_from_record(value.tick_label_factor),
            tick_label_digits: tick_label_digits_from_record(value.tick_label_digits),
            tick_label_notation: tick_label_notation_from_record(value.tick_label_notation),
            derived: derived_from_record(value.derived),
            tick_direction: match value.tick_direction {
                TickDirectionRecord::Out => TickDirection::Out,
                TickDirectionRecord::In => TickDirection::In,
                TickDirectionRecord::Both => TickDirection::Both,
            },
        }
    }
}

impl From<&LegendSpec> for LegendSpecRecord {
    fn from(value: &LegendSpec) -> Self {
        Self {
            visible: value.visible,
            position: value.position.into(),
            anchor: value.legacy_anchor.map(anchor_to_record),
            offset: value.offset.map(|o| LegendOffsetRecord {
                corner: o.corner.into(),
                x: o.x,
                y: o.y,
            }),
            // Never written: the software no longer stores an automatic place (#663).
            anchor_auto: false,
            font: font_to_record(&value.font),
            color: value.color.clone(),
            // The default source is written as nothing: a file with no
            // setting stays byte-identical to an older one.
            text_from: if value.text.from == LegendTextFrom::LongName {
                String::new()
            } else {
                value.text.from.key().to_string()
            },
            text_template: value.text.template.clone(),
            text_row_column: value.text.row_column.map(NodeId::raw),
            frame_hidden: !value.frame,
            frame_color: value.frame_color.clone(),
            frame_width: value.frame_width,
            background: value.background.clone(),
            columns: value.columns.max(1),
            row_gap: value.row_gap,
            column_gap: value.column_gap,
            swatch_length: value.swatch_length,
            whole_figure: value.whole_figure,
        }
    }
}

impl From<LegendSpecRecord> for LegendSpec {
    fn from(value: LegendSpecRecord) -> Self {
        Self {
            visible: value.visible,
            position: value.position.into(),
            // A place the software wrote before #663 (`anchor_auto`) is no
            // longer stored: the legend is laid out at its corner again.
            legacy_anchor: value
                .anchor
                .filter(|_| !value.anchor_auto)
                .map(record_to_anchor),
            offset: value.offset.map(|o| stokesforge_plot::LegendOffset {
                corner: o.corner.into(),
                x: o.x,
                y: o.y,
            }),
            font: record_to_font(value.font),
            color: value.color,
            text: LegendText {
                from: LegendTextFrom::from_key(&value.text_from),
                template: value.text_template,
                row_column: value.text_row_column.map(NodeId::from_raw),
            },
            frame: !value.frame_hidden,
            frame_color: value.frame_color,
            frame_width: value.frame_width,
            background: value.background,
            columns: value.columns.max(1),
            row_gap: value.row_gap,
            column_gap: value.column_gap,
            swatch_length: value.swatch_length,
            whole_figure: value.whole_figure,
        }
    }
}

/// `SeriesSpec` → record. Infallible: the in-memory model is
/// always representable (same pattern as `kind_to_record`).
fn series_spec_to_record(series: &SeriesSpec) -> SeriesSpecRecord {
    SeriesSpecRecord {
        y: series.y.raw(),
        x: series.x.map(NodeId::raw),
        x_error: series.x_error.map(NodeId::raw),
        y_error: series.y_error.map(NodeId::raw),
        plot_type: (&series.plot_type).into(),
        name: series.name.clone(),
        line: (&series.line).into(),
        symbol: (&series.symbol).into(),
        axis: SeriesAxisRecord::Left,
        visible: series.visible,
        show_in_legend: series.show_in_legend,
        bar_width: series.bar_width,
        bar_width_auto: series.bar_width_auto,
        histogram_bins: series.histogram_bins.get(),
        row: series.row.map(|row| row as u64),
        group: series.group,
        color_source: Some(series.color_source.code()),
    }
}

/// Record → `SeriesSpec`. `histogram_bins` must be non-zero
/// ([`ConvertError::ZeroHistogramBins`]) and not exceed
/// [`MAX_HISTOGRAM_BINS`] ([`ConvertError::HistogramBinsTooLarge`], B4).
///
/// `rank` is the place of the series in its layer: a record without a colour
/// source (written before #635) reads Automatic when its line colour is the
/// default palette colour of that rank, else Picked; a number this reader does
/// not know reads Picked (the safe side: no theme recolours it).
fn record_to_series_spec(
    rank: usize,
    record: SeriesSpecRecord,
) -> Result<SeriesSpec, ConvertError> {
    // Zero and "too large" are two distinct errors even though
    // `BinCount::new` returns `None` for both: it is what the
    // file lacks (nothing vs. an absurd value), and both deserve a different
    // message.
    if record.histogram_bins == 0 {
        return Err(ConvertError::ZeroHistogramBins);
    }
    if record.histogram_bins > MAX_HISTOGRAM_BINS {
        return Err(ConvertError::HistogramBinsTooLarge(record.histogram_bins));
    }
    // Both bounds have just been checked above: `BinCount::new`
    // cannot return `None` here.
    #[allow(clippy::expect_used)]
    let histogram_bins = stokesforge_plot::BinCount::new(record.histogram_bins)
        .expect("bounds already checked above");
    let color_source = match record.color_source {
        Some(code) => CurveColorSource::from_code(code).unwrap_or(CurveColorSource::Picked),
        None => color_source_of_an_old_curve(&record.line.color, rank),
    };
    Ok(SeriesSpec {
        y: NodeId::from_raw(record.y),
        x: record.x.map(NodeId::from_raw),
        x_error: record.x_error.map(NodeId::from_raw),
        y_error: record.y_error.map(NodeId::from_raw),
        plot_type: record.plot_type.into(),
        name: record.name,
        line: record.line.into(),
        symbol: record.symbol.into(),
        visible: record.visible,
        show_in_legend: record.show_in_legend,
        bar_width: record.bar_width,
        bar_width_auto: record.bar_width_auto,
        histogram_bins,
        row: record.row.and_then(|row| usize::try_from(row).ok()),
        group: record.group,
        color_source,
    })
}

/// The colour source of a curve whose record has none (written before #635),
/// at `rank` in its layer.
pub(crate) fn color_source_of_an_old_curve(color: &str, rank: usize) -> CurveColorSource {
    if color.eq_ignore_ascii_case(stokesforge_plot::palette_color(rank)) {
        CurveColorSource::Automatic
    } else {
        CurveColorSource::Picked
    }
}

/// `TextAnchor` → record. Infallible.
fn anchor_to_record(anchor: stokesforge_plot::TextAnchor) -> TextAnchorRecord {
    TextAnchorRecord {
        x: anchor.x,
        y: anchor.y,
        axis: SeriesAxisRecord::Left,
    }
}

/// Record → `TextAnchor`. Infallible: a non-finite anchor is
/// kept as is, it is the renderer that ignores it (`TextAnchor::is_finite`).
fn record_to_anchor(record: TextAnchorRecord) -> stokesforge_plot::TextAnchor {
    stokesforge_plot::TextAnchor {
        x: record.x,
        y: record.y,
    }
}

/// `PanelSpec` → record. Infallible.
/// The colour bar of a layer → record (#499). A default choice is written as
/// nothing, an unknown one as it was read.
fn color_bar_to_record(bar: &ColorBarSpec) -> ColorBarRecord {
    let key = |key: &str, default: &str| {
        if key == default {
            String::new()
        } else {
            key.to_string()
        }
    };
    ColorBarRecord {
        segments: bar
            .segments
            .iter()
            .map(|segment| ColorBarSegmentRecord {
                group: segment.group,
                from: segment.from,
                to: segment.to,
                label: segment.label.clone(),
            })
            .collect(),
        chain: bar.chain,
        value: key(bar.value.key(), ColorBarValue::default().key()),
        row_column: bar.row_column.map(NodeId::raw),
        scale: key(bar.scale.key(), ColorBarScale::default().key()),
        orientation: key(bar.orientation.key(), ColorBarOrientation::default().key()),
        position: key(bar.position.key(), ColorBarPosition::default().key()),
        anchor: bar.anchor.map(anchor_to_record),
        ticks: key(bar.ticks.key(), ColorBarTicks::default().key()),
        title: bar.title.clone(),
        text_font: font_to_record(&bar.font),
        length: bar.length,
        thickness: bar.thickness,
        visible: bar.visible,
    }
}

fn record_to_color_bar(record: ColorBarRecord) -> ColorBarSpec {
    ColorBarSpec {
        segments: record
            .segments
            .into_iter()
            .map(|segment| ColorBarSegment {
                group: segment.group,
                from: segment.from,
                to: segment.to,
                label: segment.label,
            })
            .collect(),
        chain: record.chain,
        value: ColorBarValue::from_key(&record.value),
        row_column: record.row_column.map(NodeId::from_raw),
        scale: ColorBarScale::from_key(&record.scale),
        orientation: ColorBarOrientation::from_key(&record.orientation),
        position: ColorBarPosition::from_key(&record.position),
        anchor: record.anchor.map(record_to_anchor),
        ticks: ColorBarTicks::from_key(&record.ticks),
        title: record.title,
        font: record_to_font(record.text_font),
        length: record.length,
        thickness: record.thickness,
        visible: record.visible,
    }
}

pub(crate) fn panel_spec_to_record(panel: &PanelSpec) -> PanelSpecRecord {
    PanelSpecRecord {
        title: panel.title.clone(),
        title_visible: panel.title_visible,
        title_anchor: panel.title_anchor.map(anchor_to_record),
        title_font: font_to_record(&panel.title_font),
        title_color: panel.title_color.clone(),
        series: panel.series.iter().map(series_spec_to_record).collect(),
        bottom: (&panel.bottom).into(),
        left: (&panel.left).into(),
        right: (&panel.right).into(),
        top: (&panel.top).into(),
        legend: (&panel.legend).into(),
        overlay: panel.overlay.map(|overlay| OverlaySpecRecord {
            x_top: overlay.x_top,
            y_right: overlay.y_right,
            layer: overlay.layer,
        }),
        row: panel.row as u64,
        column: panel.column as u64,
        annotations: panel
            .annotations
            .iter()
            .map(|annotation| AnnotationSpecRecord {
                text: annotation.text.clone(),
                visible: annotation.visible,
                x: annotation.x,
                y: annotation.y,
                axis: SeriesAxisRecord::Left,
                color: annotation.color.clone(),
                size: annotation.size,
                rotation: annotation.rotation,
                font: annotation.font.clone(),
                width: annotation.width,
                align: annotation.align.into(),
                follows_graph_size: annotation.follows_graph_size,
                frame_corner: annotation.frame_corner.map(Into::into),
            })
            .collect(),
        shapes: panel.shapes.iter().map(shape_to_record).collect(),
        group_names: panel
            .group_names
            .iter()
            .map(|(group, name)| GroupNameRecord {
                group: *group,
                name: name.clone(),
            })
            .collect(),
        group_gradients: panel
            .group_gradients
            .iter()
            .map(|(group, stops)| GroupGradientRecord {
                group: *group,
                stops: stops.clone(),
            })
            .collect(),
        color_bar: panel.color_bar.as_ref().map(color_bar_to_record),
        free_frame: panel.free_frame.map(|frame| FreeFrameRecord {
            left: frame.left,
            top: frame.top,
            width: frame.width,
            height: frame.height,
            stack: frame.stack,
        }),
        layer_background: panel.layer_background.clone(),
    }
}

fn shape_to_record(shape: &ShapeSpec) -> ShapeSpecRecord {
    ShapeSpecRecord {
        kind: match shape.kind {
            ShapeKind::Rectangle => ShapeKindRecord::Rectangle,
            ShapeKind::Ellipse => ShapeKindRecord::Ellipse,
            ShapeKind::Line => ShapeKindRecord::Line,
            ShapeKind::Arrow => ShapeKindRecord::Arrow,
        },
        x1: shape.x1,
        y1: shape.y1,
        x2: shape.x2,
        y2: shape.y2,
        axis: SeriesAxisRecord::Left,
        line_color: shape.line_color.clone(),
        line_width: shape.line_width,
        fill_color: shape.fill_color.clone(),
        visible: shape.visible,
        frame_corner: shape.frame_corner.map(Into::into),
    }
}

fn record_to_shape(record: ShapeSpecRecord) -> ShapeSpec {
    ShapeSpec {
        kind: match record.kind {
            ShapeKindRecord::Rectangle => ShapeKind::Rectangle,
            ShapeKindRecord::Ellipse => ShapeKind::Ellipse,
            ShapeKindRecord::Line => ShapeKind::Line,
            ShapeKindRecord::Arrow => ShapeKind::Arrow,
        },
        x1: record.x1,
        y1: record.y1,
        x2: record.x2,
        y2: record.y2,
        line_color: record.line_color,
        line_width: record.line_width,
        fill_color: record.fill_color,
        visible: record.visible,
        frame_corner: record.frame_corner.map(Into::into),
    }
}

/// Record → `PanelSpec`. Propagates the failure of the first faulty
/// series, if there is one, and refuses a position that exceeds
/// [`MAX_PANEL_POSITION`] (B2) before the cast to `usize` — an out-of-bounds
/// `u64` does not panic here, but makes `PlotSpec::rows()`/
/// `columns()` overflow further on (`max + 1`).
fn record_to_panel_spec(record: PanelSpecRecord) -> Result<PanelSpec, ConvertError> {
    if record.row > MAX_PANEL_POSITION || record.column > MAX_PANEL_POSITION {
        return Err(ConvertError::PanelPositionOutOfBounds {
            row: record.row,
            column: record.column,
        });
    }
    let series = record
        .series
        .into_iter()
        .enumerate()
        .map(|(rank, series)| record_to_series_spec(rank, series))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(PanelSpec {
        title: record.title,
        title_visible: record.title_visible,
        title_anchor: record.title_anchor.map(record_to_anchor),
        title_font: record_to_font(record.title_font),
        title_color: record.title_color,
        series,
        bottom: record.bottom.into(),
        left: record.left.into(),
        right: record.right.into(),
        top: record.top.into(),
        legend: record.legend.into(),
        overlay: record.overlay.map(|overlay| stokesforge_plot::OverlaySpec {
            x_top: overlay.x_top,
            y_right: overlay.y_right,
            layer: overlay.layer,
        }),
        row: record.row as usize,
        column: record.column as usize,
        annotations: record
            .annotations
            .into_iter()
            .map(|annotation| AnnotationSpec {
                text: annotation.text,
                visible: annotation.visible,
                x: annotation.x,
                y: annotation.y,
                color: annotation.color,
                size: annotation.size,
                rotation: annotation.rotation,
                font: annotation.font,
                width: annotation.width,
                align: annotation.align.into(),
                follows_graph_size: annotation.follows_graph_size,
                frame_corner: annotation.frame_corner.map(Into::into),
            })
            .collect(),
        shapes: record.shapes.into_iter().map(record_to_shape).collect(),
        group_names: record
            .group_names
            .into_iter()
            .filter(|entry| !entry.name.is_empty())
            .map(|entry| (entry.group, entry.name))
            .collect(),
        group_gradients: record
            .group_gradients
            .into_iter()
            .filter(|entry| !entry.stops.is_empty())
            .map(|entry| (entry.group, entry.stops))
            .collect(),
        color_bar: record.color_bar.map(record_to_color_bar),
        free_frame: record.free_frame.map(|frame| FreeFrame {
            left: frame.left,
            top: frame.top,
            width: frame.width,
            height: frame.height,
            stack: frame.stack,
        }),
        // An unreadable color reads Auto (invariant 10).
        layer_background: if stokesforge_plot::parse_hex(&record.layer_background).is_some() {
            record.layer_background
        } else {
            String::new()
        },
    })
}

/// Saved colors → record. Infallible.
pub(crate) fn saved_colors_to_record(colors: &stokesforge_plot::SavedColors) -> SavedColorsRecord {
    SavedColorsRecord {
        curves: colors.curves.clone(),
        text: colors.text.clone(),
        backgrounds: colors.backgrounds.clone(),
        gradients: colors
            .gradients
            .iter()
            .map(|gradient| SavedGradientRecord {
                name: gradient.name.clone(),
                stops: gradient.stops.clone(),
            })
            .collect(),
    }
}

/// Record → saved colors. Infallible: an unreadable string
/// stays as it is (the renderer replaces it with a fallback
/// color), a list that is too long is bounded by `Tree::with_saved_colors`.
pub(crate) fn record_to_saved_colors(record: SavedColorsRecord) -> stokesforge_plot::SavedColors {
    stokesforge_plot::SavedColors {
        curves: record.curves,
        text: record.text,
        backgrounds: record.backgrounds,
        gradients: record
            .gradients
            .into_iter()
            .map(|gradient| stokesforge_plot::SavedGradient {
                name: gradient.name,
                stops: gradient.stops,
            })
            .collect(),
    }
}

/// `PlotSpec` → record. Infallible.
pub(crate) fn plot_spec_to_record(spec: &PlotSpec) -> PlotSpecRecord {
    PlotSpecRecord {
        title: spec.title.clone(),
        panels: spec.panels.iter().map(panel_spec_to_record).collect(),
        background: spec.background.clone(),
        title_color: spec.title_color.clone(),
        text_color: spec.text_color.clone(),
        axes_color: spec.axes_color.clone(),
        title_visible: spec.title_visible,
        title_anchor: spec.title_anchor.map(anchor_to_record),
        title_font: font_to_record(&spec.title_font),
        stale_warning: spec.stale_warning,
        decimal_comma: spec.decimal_comma,
        frame_widths: spec.frame_widths.clone(),
        frame_heights: spec.frame_heights.clone(),
        fixed_figure: spec.fixed_figure,
        figure_left: spec.figure_left,
        figure_top: spec.figure_top,
        layer_placement: match spec.layer_placement {
            LayerPlacement::Grid => LayerPlacementRecord::Grid,
            LayerPlacement::Free => LayerPlacementRecord::Free,
        },
        free_page: spec.free_page.map(|page| FreePageRecord {
            left: page.left,
            top: page.top,
            width: page.width,
            height: page.height,
        }),
        grid_slack: spec.grid_slack.map(|slack| GridSlackRecord {
            left: slack.left,
            top: slack.top,
            right: slack.right,
            bottom: slack.bottom,
        }),
        text_font: spec.text_font.clone(),
        text_scale: spec.text_scale,
        base: spec.base.as_ref().map(|base| GraphBaseRecord {
            title_size: base.title_size,
            panel_title_size: base.panel_title_size,
            axis_title_size: base.axis_title_size,
            label_size: base.label_size,
            legend_frame_width: base.legend_frame_width,
            legend_row_gap: base.legend_row_gap,
            legend_column_gap: base.legend_column_gap,
            legend_swatch_length: base.legend_swatch_length,
            legend_margin: base.legend_margin,
            family: base.family.clone(),
            tick_length_share: base.tick_length_share,
            tick_length: base.tick_length,
            minor_tick_share: base.minor_tick_share,
            tick_width: base.tick_width,
            color_bar_thickness: base.color_bar_thickness,
            ink: base.ink.clone(),
            ink_background: base.ink_background.clone(),
        }),
        theme: spec.theme.map(NodeId::raw),
    }
}

/// Record → `PlotSpec`. An empty `panels` is not a failure: it is the
/// same case as `Panels::new(Vec::new())` on the `stokesforge-plot` side, which supplies a
/// default panel rather than refusing — the `.into()` conversion on
/// `Vec<PanelSpec>` already does it.
pub(crate) fn record_to_plot_spec(record: PlotSpecRecord) -> Result<PlotSpec, ConvertError> {
    let panels = record
        .panels
        .into_iter()
        .map(record_to_panel_spec)
        .collect::<Result<Vec<_>, _>>()?;
    let mut spec = PlotSpec {
        title: record.title,
        panels: panels.into(),
        background: record.background,
        title_color: record.title_color,
        text_color: record.text_color,
        axes_color: record.axes_color,
        title_visible: record.title_visible,
        title_anchor: record.title_anchor.map(record_to_anchor),
        title_font: record_to_font(record.title_font),
        stale_warning: record.stale_warning,
        decimal_comma: record.decimal_comma,
        frame_widths: record.frame_widths,
        frame_heights: record.frame_heights,
        fixed_figure: record.fixed_figure,
        figure_left: record.figure_left,
        figure_top: record.figure_top,
        layer_placement: match record.layer_placement {
            LayerPlacementRecord::Grid => LayerPlacement::Grid,
            LayerPlacementRecord::Free => LayerPlacement::Free,
        },
        free_page: record.free_page.map(|page| FreePage {
            left: page.left,
            top: page.top,
            width: page.width,
            height: page.height,
        }),
        grid_slack: record.grid_slack.map(|slack| GridSlack {
            left: slack.left,
            top: slack.top,
            right: slack.right,
            bottom: slack.bottom,
        }),
        text_font: record.text_font,
        text_scale: record.text_scale,
        // A file can hold anything: bounded on reading (#634, invariant 10).
        base: record.base.map(|base| {
            stokesforge_plot::GraphBase {
                title_size: base.title_size,
                panel_title_size: base.panel_title_size,
                axis_title_size: base.axis_title_size,
                label_size: base.label_size,
                legend_frame_width: base.legend_frame_width,
                legend_row_gap: base.legend_row_gap,
                legend_column_gap: base.legend_column_gap,
                legend_swatch_length: base.legend_swatch_length,
                legend_margin: base.legend_margin,
                family: base.family,
                tick_length_share: base.tick_length_share,
                tick_length: base.tick_length,
                minor_tick_share: base.minor_tick_share,
                tick_width: base.tick_width,
                color_bar_thickness: base.color_bar_thickness,
                ink: base.ink,
                ink_background: base.ink_background,
            }
            .sanitized()
        }),
        theme: record.theme.map(NodeId::from_raw),
    };
    // Axis layers had legends of their own before #775.
    spec.merge_axis_legends();
    Ok(spec)
}

/// Encodes an `f64` buffer into raw little-endian bytes, 8 bytes per
/// value, `NaN` preserved bit for bit (`to_le_bytes` keeps the exact
/// bit pattern, `NaN`s included).
fn encode_floats(values: &[f64]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(values.len() * 8);
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

/// Decodes a raw little-endian byte buffer into `f64`. `Err` if the
/// length is not a multiple of 8.
/// Refuses a column of more than `limit` rows, before any allocation.
fn check_rows(len: usize, limit: usize) -> Result<(), ConvertError> {
    if len > limit {
        return Err(ConvertError::TooManyRows { found: len, limit });
    }
    Ok(())
}

fn decode_floats(bytes: &[u8], limit: usize) -> Result<Vec<f64>, ConvertError> {
    check_rows(bytes.len() / 8, limit)?;
    if !bytes.len().is_multiple_of(8) {
        return Err(ConvertError::BadFloatLength(bytes.len()));
    }
    let (chunks, _remainder) = bytes.as_chunks::<8>();
    Ok(chunks.iter().copied().map(f64::from_le_bytes).collect())
}

/// Splits a mixed-type buffer into the three parallel arrays of
/// [`ValuesRecord::Mixed`]: one tag per row, then only the values
/// that exist. Infallible — the in-memory model is always
/// representable.
fn encode_mixed(values: &[MixedCell]) -> ValuesRecord {
    let mut tags = Vec::with_capacity(values.len());
    let mut numbers = Vec::new();
    let mut texts = Vec::new();
    for cell in values {
        match cell {
            MixedCell::Empty => tags.push(MIXED_TAG_EMPTY),
            MixedCell::Number(value) => {
                tags.push(MIXED_TAG_NUMBER);
                numbers.extend_from_slice(&value.to_le_bytes());
            }
            MixedCell::Text(text) => {
                tags.push(MIXED_TAG_TEXT);
                texts.push(text.clone());
            }
        }
    }
    ValuesRecord::Mixed {
        tags,
        numbers,
        texts,
    }
}

/// Rebuilds a mixed-type buffer from the three parallel arrays.
///
/// `Err` on any inconsistency between them — unknown tag, or an array that
/// does not carry exactly what the tags announce. Same policy
/// as [`decode_floats`]: a file written by this crate never produces
/// these cases, and there is no sensible repair to attempt (slipping by one
/// row would shift all the following ones, silently).
fn decode_mixed(
    tags: &[u8],
    numbers: &[u8],
    texts: Vec<String>,
    limit: usize,
) -> Result<Vec<MixedCell>, ConvertError> {
    check_rows(tags.len(), limit)?;
    let numbers = decode_floats(numbers, limit)?;
    let expected_numbers = tags.iter().filter(|&&tag| tag == MIXED_TAG_NUMBER).count();
    if expected_numbers != numbers.len() {
        return Err(ConvertError::BadMixedLength {
            expected: expected_numbers,
            found: numbers.len(),
            what: "numbers",
        });
    }
    let expected_texts = tags.iter().filter(|&&tag| tag == MIXED_TAG_TEXT).count();
    if expected_texts != texts.len() {
        return Err(ConvertError::BadMixedLength {
            expected: expected_texts,
            found: texts.len(),
            what: "texts",
        });
    }
    let mut numbers = numbers.into_iter();
    let mut texts = texts.into_iter();
    tags.iter()
        .map(|&tag| match tag {
            MIXED_TAG_EMPTY => Ok(MixedCell::Empty),
            // The two `unwrap_or` do not happen: the counts
            // above have just been checked exact. Defensive guard
            // rather than an `expect` (invariant 10).
            MIXED_TAG_NUMBER => Ok(numbers.next().map_or(MixedCell::Empty, MixedCell::Number)),
            MIXED_TAG_TEXT => Ok(texts.next().map_or(MixedCell::Empty, MixedCell::Text)),
            other => Err(ConvertError::BadMixedTag(other)),
        })
        .collect()
}

/// Kind of a node → transport record. Infallible: the in-memory
/// model is always representable.
pub(crate) fn kind_to_record(kind: &NodeKind) -> KindRecord {
    match kind {
        NodeKind::Folder { children } => KindRecord::Folder {
            children: children.iter().map(|id| id.raw()).collect(),
        },
        NodeKind::Workbook { sheets, meta } => KindRecord::Workbook {
            sheets: sheets.iter().map(|id| id.raw()).collect(),
            hidden: meta.hidden,
            label: meta.label.clone(),
            comment: meta.comment.clone(),
        },
        NodeKind::Worksheet { columns, raw } => KindRecord::Worksheet {
            columns: columns.iter().map(|id| id.raw()).collect(),
            raw_modified_base: raw.as_ref().map(|mark| mark.modified_base.clone()),
        },
        NodeKind::Column(column) => {
            let meta = column.meta();
            let values = match column.values() {
                ColumnValues::Float(values) => ValuesRecord::Float(encode_floats(values)),
                ColumnValues::Mixed(values) => encode_mixed(values),
            };
            KindRecord::Column {
                column_type: column.column_type().into(),
                role: meta.role.into(),
                unit: meta.unit.clone(),
                long_name: meta.long_name.clone(),
                comment: meta.comment.clone(),
                display_format: meta.display_format.clone(),
                values,
                version: column.version(),
                formula_parts: meta.formula.as_ref().map(|formula| {
                    formula
                        .parts()
                        .iter()
                        .map(|part| match part {
                            FormulaPart::Text(text) => FormulaPartRecord::Text(text.clone()),
                            FormulaPart::Column(id) => FormulaPartRecord::Column(id.raw()),
                        })
                        .collect()
                }),
                formula_remote: meta
                    .formula
                    .as_ref()
                    .map(|formula| {
                        formula
                            .remote_refs()
                            .iter()
                            .map(|(index, remote)| RemoteRefRecord {
                                part: *index as u64,
                                sheet: remote.sheet.raw(),
                                prefixed: remote.prefixed,
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                file_metadata: meta
                    .file_metadata
                    .iter()
                    .map(|line| (line.key.clone(), line.value.clone()))
                    .collect(),
                original_header: meta
                    .original_header
                    .iter()
                    .map(|line| (line.key.clone(), line.value.clone()))
                    .collect(),
                note: meta.note.clone(),
                x_prime: meta.x_prime,
                extension_notes: notes_to_record(&meta.extension_notes),
                imported: meta.imported,
            }
        }
        NodeKind::Graph { meta, spec } => KindRecord::Graph {
            hidden: meta.hidden,
            label: meta.label.clone(),
            comment: meta.comment.clone(),
            spec: plot_spec_to_record(spec),
        },
        NodeKind::Note { meta, text } => KindRecord::Note {
            hidden: meta.hidden,
            label: meta.label.clone(),
            comment: meta.comment.clone(),
            text: text.clone(),
        },
        NodeKind::ScriptSettings { meta, text } => KindRecord::ScriptSettings {
            hidden: meta.hidden,
            label: meta.label.clone(),
            comment: meta.comment.clone(),
            text: text.clone(),
        },
        // The model already carries the raw name and content (C5, level 2):
        // making them go through identically is what makes two
        // successive saves byte-identical (B20) even for a node
        // of an unknown kind.
        NodeKind::Unknown(raw) => KindRecord::Unknown(raw.clone()),
    }
}

/// Transport record → kind of a node.
pub(crate) fn record_to_kind(record: KindRecord) -> Result<NodeKind, ConvertError> {
    Ok(match record {
        KindRecord::Folder { children } => NodeKind::Folder {
            children: children.into_iter().map(NodeId::from_raw).collect(),
        },
        KindRecord::Workbook {
            sheets,
            hidden,
            label,
            comment,
        } => NodeKind::Workbook {
            sheets: sheets.into_iter().map(NodeId::from_raw).collect(),
            meta: WindowMeta {
                label,
                comment,
                hidden,
            },
        },
        KindRecord::Worksheet {
            columns,
            raw_modified_base,
        } => NodeKind::Worksheet {
            columns: columns.into_iter().map(NodeId::from_raw).collect(),
            raw: raw_modified_base.map(|modified_base| RawSheetMark { modified_base }),
        },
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
        } => {
            let column_type: ColumnType = column_type.into();
            let block = match values {
                ValuesRecord::Float(bytes) => {
                    ValueBlock::Float(decode_floats(&bytes, MAX_COLUMN_ROWS)?)
                }
                ValuesRecord::Mixed {
                    tags,
                    numbers,
                    texts,
                } => ValueBlock::Mixed(decode_mixed(&tags, &numbers, texts, MAX_COLUMN_ROWS)?),
            };
            let meta = ColumnMeta {
                role: role.into(),
                unit,
                long_name,
                comment,
                display_format,
                // The identifiers read by the formula have already passed
                // `check_node_id` (`build_project_reported`). A column that
                // is no longer in the sheet degrades at calculation (`#REF`),
                // never into a panic (invariant 10).
                //
                // The remote references (#403) are checked for shape here: a
                // part index out of range or pointing at a text part is
                // dropped (that part then reads a column outside its sheet:
                // `#REF`), and a sheet that is missing or not a sheet shows
                // `#REF` at display. Never a failure of the load.
                formula: formula_parts.map(|parts| {
                    let parts: Vec<FormulaPart> = parts
                        .into_iter()
                        .map(|part| match part {
                            FormulaPartRecord::Text(text) => FormulaPart::Text(text),
                            FormulaPartRecord::Column(id) => {
                                FormulaPart::Column(NodeId::from_raw(id))
                            }
                        })
                        .collect();
                    let remote = formula_remote
                        .into_iter()
                        .filter_map(|record| {
                            let index = usize::try_from(record.part).ok()?;
                            matches!(parts.get(index), Some(FormulaPart::Column(_))).then(|| {
                                (
                                    index,
                                    RemoteRef {
                                        sheet: NodeId::from_raw(record.sheet),
                                        prefixed: record.prefixed,
                                    },
                                )
                            })
                        })
                        .collect();
                    ColumnFormula::from_parts_with_remote(parts, remote)
                }),
                // A file can carry any float: only a finite
                // value is an abscissa.
                x_prime: x_prime.filter(|value| value.is_finite()),
                // A note number is taken as is, even a NaN a hand-edited file
                // carries (invariant 10): only the request of an extension
                // refuses a non-finite one.
                extension_notes: notes_from_record(extension_notes),
                file_metadata: file_metadata
                    .into_iter()
                    .map(|(key, value)| stokesforge_core::MetaLine { key, value })
                    .collect(),
                original_header: original_header
                    .into_iter()
                    .map(|(key, value)| stokesforge_core::MetaLine { key, value })
                    .collect(),
                note,
                imported,
            };
            // `from_block_with_version`, not `from_block`: the counter must
            // go through the disk, otherwise it lies after a reload.
            let column = Column::from_block_with_version(column_type, block, meta, version)
                .map_err(ConvertError::Core)?;
            NodeKind::Column(column)
        }
        KindRecord::Graph {
            hidden,
            label,
            comment,
            spec,
        } => NodeKind::Graph {
            meta: WindowMeta {
                label,
                comment,
                hidden,
            },
            spec: record_to_plot_spec(right_axis::to_right_axis_layers(spec))?,
        },
        KindRecord::Note {
            hidden,
            label,
            comment,
            text,
        } => NodeKind::Note {
            meta: WindowMeta {
                label,
                comment,
                hidden,
            },
            text,
        },
        KindRecord::ScriptSettings {
            hidden,
            label,
            comment,
            text,
        } => NodeKind::ScriptSettings {
            meta: WindowMeta {
                label,
                comment,
                hidden,
            },
            text,
        },
        KindRecord::Unknown(raw) => NodeKind::Unknown(raw),
    })
}

/// Node → transport record. Infallible.
pub(crate) fn node_to_record(node: &Node) -> NodeRecord {
    NodeRecord {
        id: node.id().raw(),
        name: node.name().to_string(),
        parent: node.parent().map(NodeId::raw),
        kind: kind_to_record(node.kind()),
    }
}

impl From<crate::WindowMode> for WindowModeRecord {
    fn from(mode: crate::WindowMode) -> Self {
        match mode {
            crate::WindowMode::Open => WindowModeRecord::Open,
            crate::WindowMode::Maximized => WindowModeRecord::Maximized,
            crate::WindowMode::Closed => WindowModeRecord::Closed,
        }
    }
}

impl From<WindowModeRecord> for crate::WindowMode {
    fn from(mode: WindowModeRecord) -> Self {
        match mode {
            WindowModeRecord::Open => crate::WindowMode::Open,
            WindowModeRecord::Maximized => crate::WindowMode::Maximized,
            WindowModeRecord::Closed => crate::WindowMode::Closed,
        }
    }
}

impl From<crate::WindowGeometry> for WindowGeometryRecord {
    fn from(g: crate::WindowGeometry) -> Self {
        WindowGeometryRecord {
            x: g.x,
            y: g.y,
            width: g.width,
            height: g.height,
            view: g.view.map(|v| WindowViewRecord {
                mode: v.mode.into(),
                collapsed: v.collapsed,
                stack: v.stack,
            }),
        }
    }
}

impl From<WindowGeometryRecord> for crate::WindowGeometry {
    fn from(g: WindowGeometryRecord) -> Self {
        crate::WindowGeometry {
            x: g.x,
            y: g.y,
            width: g.width,
            height: g.height,
            view: g.view.map(|v| crate::WindowView {
                mode: v.mode.into(),
                collapsed: v.collapsed,
                stack: v.stack,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An axis as an old file holds it, read back (#506).
    fn loaded_axis(label: &str, unit: &str) -> AxisSpec {
        let old = AxisSpec {
            label: label.to_owned(),
            unit: unit.to_owned(),
            ..AxisSpec::default()
        };
        AxisSpec::from(AxisSpecRecord::from(&old))
    }

    /// An old label + unit pair is joined into one title at load, the way it
    /// was drawn; an empty title stays empty (nothing is filled at load).
    /// Witness: filling the empty title with the template at load.
    #[test]
    fn an_old_axis_title_is_folded_at_load() {
        for (label, unit, folded) in [
            ("Abs", "a.u.", "Abs (a.u.)"),
            ("", "s", "(s)"),
            ("Abs", "", "Abs"),
            ("", "", ""),
        ] {
            let axis = loaded_axis(label, unit);
            assert_eq!(axis.label, folded, "{label:?} + {unit:?}");
            assert!(axis.unit.is_empty());
        }
    }

    #[test]
    fn check_rows_refuses_only_beyond_the_limit() {
        assert!(check_rows(3, 3).is_ok());
        assert!(matches!(
            check_rows(4, 3),
            Err(ConvertError::TooManyRows { found: 4, limit: 3 })
        ));
    }

    #[test]
    fn column_decoders_refuse_beyond_the_row_limit() {
        assert!(decode_floats(&[0u8; 24], 3).is_ok());
        assert!(matches!(
            decode_floats(&[0u8; 32], 3),
            Err(ConvertError::TooManyRows { .. })
        ));
        assert!(decode_mixed(&[0, 0, 0], &[], vec![], 3).is_ok());
        assert!(matches!(
            decode_mixed(&[0, 0, 0, 0], &[], vec![], 3),
            Err(ConvertError::TooManyRows { .. })
        ));
    }

    /// #398: a Free graph round-trips unsanitized: negative left, a hostile
    /// size kept as written, an overlay without frame. Witness: a field
    /// dropped by one direction of the conversion.
    #[test]
    fn a_free_graph_round_trips_as_written() {
        let base = PanelSpec {
            free_frame: Some(FreeFrame {
                left: -75.5,
                top: 12.0,
                width: 1e300,
                height: 200.0,
                stack: 7,
            }),
            layer_background: "#112233".to_string(),
            ..PanelSpec::at(0, 0)
        };
        let overlay = PanelSpec::overlay_on(&base, stokesforge_plot::OverlaySpec::new(true, true));
        let spec = PlotSpec {
            layer_placement: LayerPlacement::Free,
            ..PlotSpec::empty("free").with_panels(vec![base, overlay])
        };
        let back = record_to_plot_spec(plot_spec_to_record(&spec)).unwrap();
        assert_eq!(back, spec);
        assert_eq!(back.layer_placement, LayerPlacement::Free);
        assert_eq!(back.panels[1].free_frame, None);
    }

    /// #426: the page of a Free graph round-trips as written, and a graph
    /// without a page stays without one. Witness: the field dropped by one
    /// direction of the conversion.
    #[test]
    fn a_free_page_round_trips_and_none_stays_none() {
        let page = FreePage {
            left: -10.5,
            top: 3.0,
            width: 640.0,
            height: 1e300,
        };
        let spec = PlotSpec {
            layer_placement: LayerPlacement::Free,
            free_page: Some(page),
            ..PlotSpec::empty("page")
        };
        let back = record_to_plot_spec(plot_spec_to_record(&spec)).unwrap();
        assert_eq!(back.free_page, Some(page));
        let none = PlotSpec::empty("none");
        let back = record_to_plot_spec(plot_spec_to_record(&none)).unwrap();
        assert_eq!(back.free_page, None);
    }

    /// #545: the graph font and text scale round-trip, a graph without them
    /// stays without (and writes no key), and a free text keeps its marker.
    /// Witness: the field dropped by one direction of the conversion.
    #[test]
    fn the_graph_text_settings_and_the_size_marker_round_trip() {
        let mut hand_set = stokesforge_plot::AnnotationSpec::new("a", 0.0, 0.0);
        hand_set.follows_graph_size = false;
        let spec = PlotSpec {
            text_font: "Fira Sans".to_string(),
            text_scale: Some(1.5),
            ..PlotSpec::empty("text").with_panels(vec![stokesforge_plot::PanelSpec {
                annotations: vec![
                    stokesforge_plot::AnnotationSpec::new("b", 0.0, 0.0),
                    hand_set,
                ],
                ..stokesforge_plot::PanelSpec::at(0, 0)
            }])
        };
        let back = record_to_plot_spec(plot_spec_to_record(&spec)).unwrap();
        assert_eq!(back.text_font, "Fira Sans");
        assert_eq!(back.text_scale, Some(1.5));
        assert!(back.panels[0].annotations[0].follows_graph_size);
        assert!(!back.panels[0].annotations[1].follows_graph_size);
        let none = PlotSpec::empty("none");
        let back = record_to_plot_spec(plot_spec_to_record(&none)).unwrap();
        assert!(back.text_font.is_empty());
        assert_eq!(back.text_scale, None);
        let bytes = rmp_serde::to_vec_named(&plot_spec_to_record(&none)).unwrap();
        assert!(!bytes.windows(9).any(|w| w == b"text_font"));
        assert!(!bytes.windows(10).any(|w| w == b"text_scale"));
    }

    /// #663: a legend record flagged `anchor_auto` (the place the software
    /// wrote before #663) reads as no anchor; one without the flag keeps its
    /// dragged anchor. Witness: the anchor copied whatever the flag.
    #[test]
    fn an_automatic_legend_place_reads_as_no_anchor_and_a_dragged_one_stays() {
        let dragged = LegendSpec {
            legacy_anchor: Some(stokesforge_plot::TextAnchor::new(2.0, 3.0)),
            ..LegendSpec::default()
        };
        let mut record = LegendSpecRecord::from(&dragged);
        assert!(!record.anchor_auto, "never written");
        assert_eq!(
            LegendSpec::from(record.clone()).legacy_anchor,
            dragged.legacy_anchor
        );
        record.anchor_auto = true;
        assert_eq!(LegendSpec::from(record).legacy_anchor, None);
    }

    /// #663: a dragged legend's offset round-trips through the record, and a
    /// record without it reads as not dragged and writes no key. Witness: one
    /// direction dropping the offset.
    #[test]
    fn a_legend_offset_round_trips_and_its_absence_writes_nothing() {
        let dragged = LegendSpec {
            offset: Some(stokesforge_plot::LegendOffset {
                corner: LegendPosition::BottomRight,
                x: -4.5,
                y: 12.0,
            }),
            ..LegendSpec::default()
        };
        let record = LegendSpecRecord::from(&dragged);
        assert!(record.offset.is_some());
        assert_eq!(LegendSpec::from(record).offset, dragged.offset);
        let plain = LegendSpecRecord::from(&LegendSpec::default());
        assert_eq!(plain.offset, None);
        let bytes = rmp_serde::to_vec_named(&plain).unwrap();
        assert!(!bytes.windows(6).any(|w| w == b"offset"));
        assert_eq!(LegendSpec::from(plain).offset, None);
    }

    /// #634: the base round-trips as written, a graph without one writes no
    /// key (an old file stays byte for byte), and a hostile base is bounded on
    /// reading. Witness: the field dropped by one direction, or the clamp
    /// removed (1e30 survives).
    #[test]
    fn a_graph_base_round_trips_is_absent_when_none_and_is_bounded_on_read() {
        let base = stokesforge_plot::GraphBase {
            title_size: 30.0,
            legend_swatch_length: 40.0,
            ..stokesforge_plot::GraphBase::current()
        };
        let spec = PlotSpec {
            base: Some(base.clone()),
            ..PlotSpec::empty("base")
        };
        let back = record_to_plot_spec(plot_spec_to_record(&spec)).unwrap();
        assert_eq!(back.base, Some(base));
        let none = PlotSpec::empty("none");
        let back = record_to_plot_spec(plot_spec_to_record(&none)).unwrap();
        assert_eq!(back.base, None);
        let bytes = rmp_serde::to_vec_named(&plot_spec_to_record(&none)).unwrap();
        assert!(!bytes.windows(4).any(|w| w == b"base"));
        let hostile = PlotSpec {
            base: Some(stokesforge_plot::GraphBase {
                title_size: f64::NAN,
                axis_title_size: 1e30,
                legend_row_gap: -4.0,
                ..stokesforge_plot::GraphBase::current()
            }),
            ..PlotSpec::empty("hostile")
        };
        let back = record_to_plot_spec(plot_spec_to_record(&hostile)).unwrap();
        let read = back.base.expect("base");
        assert_eq!(read.title_size, 24.0);
        assert_eq!(read.axis_title_size, 200.0);
        assert_eq!(read.legend_row_gap, 0.0);
    }

    /// #505: the empty space around a grid round-trips as written, and a graph
    /// without any stays without. Witness: the field dropped by one direction
    /// of the conversion.
    #[test]
    fn a_grid_slack_round_trips_and_none_stays_none() {
        let slack = GridSlack {
            left: 0.0,
            top: 12.5,
            right: 3.25,
            bottom: 1e300,
        };
        let spec = PlotSpec {
            grid_slack: Some(slack),
            ..PlotSpec::empty("slack")
        };
        let back = record_to_plot_spec(plot_spec_to_record(&spec)).unwrap();
        assert_eq!(back.grid_slack, Some(slack));
        let none = PlotSpec::empty("none");
        let back = record_to_plot_spec(plot_spec_to_record(&none)).unwrap();
        assert_eq!(back.grid_slack, None);
        let bytes = rmp_serde::to_vec_named(&plot_spec_to_record(&none)).unwrap();
        assert!(
            !bytes.windows(10).any(|w| w == b"grid_slack"),
            "absent when unset"
        );
        let bytes = rmp_serde::to_vec_named(&plot_spec_to_record(&spec)).unwrap();
        assert!(bytes.windows(10).any(|w| w == b"grid_slack"));
    }

    /// #398: an unreadable layer background reads Auto (invariant 10).
    /// Witness: the color kept as written.
    #[test]
    fn an_unreadable_layer_background_reads_auto() {
        let spec = PlotSpec::empty("free").with_panels(vec![PanelSpec {
            layer_background: "not a color".to_string(),
            ..PanelSpec::at(0, 0)
        }]);
        let back = record_to_plot_spec(plot_spec_to_record(&spec)).unwrap();
        assert_eq!(back.panels[0].layer_background, "");
    }

    /// A layer with two groups of two series, the first named "Café".
    fn layer_with_two_groups() -> PanelSpec {
        let mut panel = PanelSpec::default();
        for pair in [[1, 2], [3, 4]] {
            panel.push_series_batch(
                pair.iter()
                    .map(|n| SeriesSpec::new(NodeId::from_raw(*n)))
                    .collect(),
            );
        }
        assert!(panel.rename_group(1, "Café"));
        panel
    }

    fn groups(panel: &PanelSpec) -> Vec<Option<u32>> {
        panel.series.iter().map(|s| s.group).collect()
    }

    /// #209: an empty group name read from the file is dropped (the group
    /// keeps its automatic name); witness: the neighbouring non-empty name stays.
    #[test]
    fn an_empty_group_name_is_dropped_at_load() {
        let mut record = panel_spec_to_record(&layer_with_two_groups());
        record.group_names.push(GroupNameRecord {
            group: 2,
            name: String::new(),
        });
        let panel = record_to_panel_spec(record).unwrap();
        assert_eq!(
            panel.group_names,
            [(1, "Café".to_string())].into(),
            "only the empty name disappears"
        );
        assert_eq!(groups(&panel), [Some(1), Some(1), Some(2), Some(2)]);
    }

    /// #209: a file written before group names (#197), without the field
    /// `group_names`, reads back with its groups and without a name; witness: the same
    /// record with the field keeps the name.
    #[test]
    fn a_layer_without_group_names_reads_back_with_its_groups() {
        let bytes = rmp_serde::to_vec_named(&panel_spec_to_record(&layer_with_two_groups()))
            .expect("encoding");
        let reloaded: PanelSpecRecord = rmp_serde::from_slice(&bytes).expect("decoding");
        let panel = record_to_panel_spec(reloaded).unwrap();
        assert_eq!(panel.group_names, [(1, "Café".to_string())].into());

        let mut value = rmpv::decode::read_value(&mut std::io::Cursor::new(bytes)).unwrap();
        let rmpv::Value::Map(fields) = &mut value else {
            panic!("a layer is written as a map");
        };
        let before = fields.len();
        fields.retain(|(key, _)| key.as_str() != Some("group_names"));
        assert_eq!(fields.len(), before - 1, "the field existed");
        let mut old = Vec::new();
        rmpv::encode::write_value(&mut old, &value).unwrap();
        let reloaded: PanelSpecRecord =
            rmp_serde::from_slice(&old).expect("an old layer reads back");
        let panel = record_to_panel_spec(reloaded).unwrap();
        assert!(panel.group_names.is_empty());
        assert_eq!(groups(&panel), [Some(1), Some(1), Some(2), Some(2)]);
    }

    /// #499: a colour bar round-trips as written, an unknown choice of a
    /// newer version is kept, and a layer written before the bar reads none.
    /// Witness: a key dropped by one direction of the conversion.
    /// #756: family, bold, italic and colour of the tick numbers round-trip;
    /// unset, no key is written, so a file stays as before. Witness: a field
    /// dropped by a conversion, or a `skip_serializing_if` removed.
    #[test]
    fn the_tick_number_style_round_trips_and_is_optional() {
        let mut axis = AxisSpec::default();
        let write = |axis: &AxisSpec| rmp_serde::to_vec_named(&AxisSpecRecord::from(axis)).unwrap();
        let has = |bytes: &[u8], key: &str| bytes.windows(key.len()).any(|w| w == key.as_bytes());
        let keys = [
            "tick_label_family",
            "tick_label_bold",
            "tick_label_italic",
            "tick_label_color",
        ];
        let plain = write(&axis);
        assert!(keys.iter().all(|key| !has(&plain, key)));

        axis.tick_label_family = "Libertinus Serif".into();
        axis.tick_label_bold = true;
        axis.tick_label_italic = true;
        axis.tick_label_color = "#ff00ff".into();
        let styled = write(&axis);
        assert!(keys.iter().all(|key| has(&styled, key)));
        let back: AxisSpec = rmp_serde::from_slice::<AxisSpecRecord>(&styled)
            .unwrap()
            .into();
        assert_eq!(back, axis);
    }

    /// #756: bold and italic of the legend and the bar round-trip (an
    /// override `Some(false)` included); unset, neither key is written, so a
    /// file stays as before. Witness: a flag dropped by a conversion, or the
    /// `skip_serializing_if` removed.
    #[test]
    fn legend_and_bar_bold_and_italic_round_trip_and_are_optional() {
        let mut panel = PanelSpec {
            color_bar: Some(ColorBarSpec::default()),
            ..PanelSpec::at(0, 0)
        };
        let write =
            |panel: &PanelSpec| rmp_serde::to_vec_named(&panel_spec_to_record(panel)).unwrap();
        let has = |bytes: &[u8], key: &str| bytes.windows(key.len()).any(|w| w == key.as_bytes());
        let plain = write(&panel);
        assert!(!has(&plain, "bold") && !has(&plain, "italic"));

        panel.legend.font.bold = Some(true);
        panel.legend.font.italic = Some(true);
        let bar = panel.color_bar.as_mut().unwrap();
        bar.font.bold = Some(false);
        bar.font.italic = Some(true);
        let back = record_to_panel_spec(rmp_serde::from_slice(&write(&panel)).unwrap()).unwrap();
        assert_eq!(back.legend.font, panel.legend.font);
        assert_eq!(back.color_bar, panel.color_bar);
    }

    #[test]
    fn a_color_bar_round_trips_and_keeps_unknown_choices() {
        let bar = ColorBarSpec {
            segments: vec![
                ColorBarSegment {
                    group: 1,
                    from: Some(0.0),
                    to: Some(57.0),
                    label: "57 min".to_string(),
                },
                ColorBarSegment::new(2),
            ],
            chain: true,
            value: ColorBarValue::Comments,
            row_column: Some(NodeId::from_raw(9)),
            scale: ColorBarScale::Log,
            orientation: ColorBarOrientation::Unknown("diagonal".to_string()),
            position: ColorBarPosition::Below,
            anchor: None,
            ticks: ColorBarTicks::Auto,
            title: "Time".to_string(),
            font: stokesforge_plot::TextFont {
                family: "Bar Serif".to_string(),
                size: Some(18.0),
                ..stokesforge_plot::TextFont::default()
            },
            length: Some(140.0),
            thickness: Some(9.0),
            visible: false,
        };
        let panel = PanelSpec {
            color_bar: Some(bar.clone()),
            ..PanelSpec::at(0, 0)
        };
        let bytes = rmp_serde::to_vec_named(&panel_spec_to_record(&panel)).unwrap();
        let back = record_to_panel_spec(rmp_serde::from_slice(&bytes).unwrap()).unwrap();
        assert_eq!(back.color_bar, Some(bar));

        // A default bar writes none of the optional keys (`text_font`
        // included, #614): a file stays byte-identical to an older one. The
        // key `font`, written by an earlier build of the branch, is ignored,
        // not refused (checked below).
        let plain = PanelSpec {
            color_bar: Some(ColorBarSpec::default()),
            ..PanelSpec::at(0, 0)
        };
        let written = rmp_serde::to_vec_named(&panel_spec_to_record(&plain)).unwrap();
        let value = rmpv::decode::read_value(&mut std::io::Cursor::new(written)).unwrap();
        let rmpv::Value::Map(fields) = &value else {
            panic!("a layer is written as a map");
        };
        let bar_map = fields
            .iter()
            .find(|(key, _)| key.as_str() == Some("color_bar"))
            .map(|(_, bar)| bar)
            .expect("bar");
        let rmpv::Value::Map(bar_fields) = bar_map else {
            panic!("a bar is a map");
        };
        assert!(bar_fields.iter().all(|(key, _)| !matches!(
            key.as_str(),
            Some("font" | "text_font" | "length" | "thickness")
        )));
        // Witness: a set font is written, under `text_font`.
        let styled = PanelSpec {
            color_bar: Some(ColorBarSpec {
                font: stokesforge_plot::TextFont {
                    size: Some(30.0),
                    ..stokesforge_plot::TextFont::default()
                },
                ..ColorBarSpec::default()
            }),
            ..PanelSpec::at(0, 0)
        };
        let written = rmp_serde::to_vec_named(&panel_spec_to_record(&styled)).unwrap();
        assert!(
            written.windows(9).any(|w| w == b"text_font"),
            "a bar font is written"
        );

        // A `font` key left in a bar record by an earlier build is ignored.
        let mut value = rmpv::decode::read_value(&mut std::io::Cursor::new(
            rmp_serde::to_vec_named(&panel_spec_to_record(&plain)).unwrap(),
        ))
        .unwrap();
        let rmpv::Value::Map(fields) = &mut value else {
            panic!("a layer is written as a map");
        };
        for (key, bar) in fields.iter_mut() {
            if let (Some("color_bar"), rmpv::Value::Map(bar_fields)) = (key.as_str(), bar) {
                bar_fields.push((
                    rmpv::Value::from("font"),
                    rmpv::Value::Map(vec![(rmpv::Value::from("size"), rmpv::Value::from(18.0))]),
                ));
            }
        }
        let mut with_font = Vec::new();
        rmpv::encode::write_value(&mut with_font, &value).unwrap();
        let reloaded: PanelSpecRecord = rmp_serde::from_slice(&with_font).unwrap();
        assert_eq!(
            record_to_panel_spec(reloaded).unwrap().color_bar,
            Some(ColorBarSpec::default())
        );

        let none = panel_spec_to_record(&PanelSpec::at(0, 0));
        assert!(none.color_bar.is_none());
        let mut value = rmpv::decode::read_value(&mut std::io::Cursor::new(
            rmp_serde::to_vec_named(&none).unwrap(),
        ))
        .unwrap();
        let rmpv::Value::Map(fields) = &mut value else {
            panic!("a layer is written as a map");
        };
        fields.retain(|(key, _)| key.as_str() != Some("color_bar"));
        let mut old = Vec::new();
        rmpv::encode::write_value(&mut old, &value).unwrap();
        let reloaded: PanelSpecRecord = rmp_serde::from_slice(&old).unwrap();
        assert!(record_to_panel_spec(reloaded).unwrap().color_bar.is_none());
    }
}

/// The notes of a column as the record the file keeps (#616).
fn notes_to_record(notes: &stokesforge_core::ExtensionNotes) -> ExtensionNotesRecord {
    notes
        .iter()
        .map(|(extension, entry)| {
            let entry = entry
                .iter()
                .map(|(key, value)| {
                    let value = match value {
                        stokesforge_core::NoteValue::Number(number) => {
                            NoteValueRecord::Number(*number)
                        }
                        stokesforge_core::NoteValue::Text(text) => {
                            NoteValueRecord::Text(text.clone())
                        }
                    };
                    (key.clone(), value)
                })
                .collect();
            (extension.clone(), entry)
        })
        .collect()
}

/// The notes of a column read from the file; a value of a kind this version
/// does not know is dropped alone, an extension left with no value disappears.
fn notes_from_record(record: ExtensionNotesRecord) -> stokesforge_core::ExtensionNotes {
    record
        .into_iter()
        .filter_map(|(extension, entry)| {
            let entry: stokesforge_core::ExtensionNoteEntry = entry
                .into_iter()
                .filter_map(|(key, value)| match value {
                    NoteValueRecord::Number(number) => {
                        Some((key, stokesforge_core::NoteValue::Number(number)))
                    }
                    NoteValueRecord::Text(text) => {
                        Some((key, stokesforge_core::NoteValue::Text(text)))
                    }
                    NoteValueRecord::Other(_) => None,
                })
                .collect();
            (!entry.is_empty()).then_some((extension, entry))
        })
        .collect()
}

#[cfg(test)]
mod extension_notes_tests {
    use super::*;

    /// A note value of a kind this reader does not know (here a boolean, as a
    /// later version might write) loses only itself: its neighbours stay, and
    /// an extension left with no value is dropped.
    #[test]
    fn an_unknown_note_value_degrades_alone() {
        #[derive(serde::Serialize)]
        struct Wire(
            std::collections::BTreeMap<String, std::collections::BTreeMap<String, rmpv::Value>>,
        );
        let wire = Wire(
            [
                (
                    "Mixed".to_string(),
                    [
                        ("kept".to_string(), rmpv::Value::from(2.5)),
                        ("later".to_string(), rmpv::Value::Boolean(true)),
                        ("text".to_string(), rmpv::Value::from("t")),
                    ]
                    .into_iter()
                    .collect(),
                ),
                (
                    "OnlyLater".to_string(),
                    [("flag".to_string(), rmpv::Value::Boolean(false))]
                        .into_iter()
                        .collect(),
                ),
            ]
            .into_iter()
            .collect(),
        );
        let bytes = rmp_serde::to_vec_named(&wire).expect("encoded");
        let record: ExtensionNotesRecord = rmp_serde::from_slice(&bytes).expect("decoded");
        let notes = notes_from_record(record);
        assert_eq!(notes.len(), 1, "the extension with no known value is gone");
        let mixed = &notes["Mixed"];
        assert_eq!(mixed.len(), 2);
        assert_eq!(mixed["kept"], stokesforge_core::NoteValue::Number(2.5));
        assert_eq!(
            mixed["text"],
            stokesforge_core::NoteValue::Text("t".to_string())
        );
    }
}

#[cfg(test)]
mod curve_color_source_tests {
    use super::*;
    use stokesforge_plot::{palette_color, PanelSpec};

    fn spec_of(colours: &[&str]) -> PlotSpec {
        let mut panel = PanelSpec::at(0, 0);
        panel.series = colours
            .iter()
            .enumerate()
            .map(|(i, colour)| {
                let mut series = SeriesSpec::new(NodeId::from_raw(10 + i as u64));
                series.line.color = (*colour).to_string();
                series
            })
            .collect();
        PlotSpec::empty("t").with_panels(panel)
    }

    fn sources(spec: &PlotSpec) -> Vec<CurveColorSource> {
        spec.panels
            .iter()
            .flat_map(|panel| panel.series.iter().map(|series| series.color_source))
            .collect()
    }

    /// #635: a record written before the colour source reads Automatic when
    /// its line colour is the default palette colour of its rank in the layer,
    /// else Picked. Witness: the rank ignored (everything Automatic).
    #[test]
    fn a_record_without_a_colour_source_reads_from_its_colour_and_rank() {
        let spec = spec_of(&[palette_color(0), palette_color(0), "#123456"]);
        let mut record = plot_spec_to_record(&spec);
        for series in &mut record.panels[0].series {
            series.color_source = None;
        }
        let read = record_to_plot_spec(record).expect("reads");
        assert_eq!(
            sources(&read),
            [
                CurveColorSource::Automatic,
                CurveColorSource::Picked,
                CurveColorSource::Picked
            ]
        );
    }

    /// A written source is read as written, even when the colour says
    /// otherwise (a dark-palette curve is Automatic); a number from a newer
    /// version reads Picked, the side no theme recolours.
    #[test]
    fn a_written_colour_source_is_kept_and_an_unknown_one_reads_picked() {
        let mut spec = spec_of(&["#8fb8ee", "#8fb8ee", "#8fb8ee"]);
        let wanted = [
            CurveColorSource::Automatic,
            CurveColorSource::FromTheme,
            CurveColorSource::Picked,
        ];
        for (series, source) in spec
            .panels
            .get_mut(0)
            .expect("layer")
            .series
            .iter_mut()
            .zip(wanted)
        {
            series.color_source = source;
        }
        let record = plot_spec_to_record(&spec);
        assert_eq!(record_to_plot_spec(record.clone()).expect("reads"), spec);
        let mut hostile = record;
        hostile.panels[0].series[0].color_source = Some(200);
        let read = record_to_plot_spec(hostile).expect("reads");
        assert_eq!(sources(&read)[0], CurveColorSource::Picked);
    }
}
