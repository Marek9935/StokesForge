//! The four axes of a panel: scale, limits, grid.

use crate::style::LineStyle;
use crate::text_anchor::TextAnchor;

/// Scale of an axis.
///
/// Data-less on purpose (`Copy`, `Eq`, `Hash`): a scale that needs a
/// parameter keeps it in a separate [`AxisSpec`] field
/// ([`AxisSpec::scale_offset`]), and the pair travels as an [`AxisTransform`].
/// `Ln` and `Log2` place a point exactly where `Log` does (same screen
/// position, same domain); only the ticks and their labels differ (#656).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AxisScale {
    /// Linear scale (default).
    #[default]
    Linear,
    /// Base-10 logarithmic scale (`log10`; the stored name stays `Log`).
    Log,
    /// Natural logarithmic scale: ticks at e^n.
    Ln,
    /// Base-2 logarithmic scale: ticks at 2^n.
    Log2,
    /// Reciprocal scale: the axis works on -1/x, so it increases with x.
    Reciprocal,
    /// Offset reciprocal scale: -1/(x + offset), the offset being
    /// [`AxisSpec::scale_offset`] (273.15 turns °C into K).
    OffsetReciprocal,
    /// Probability scale: the axis works on the normal quantile of a fraction.
    Probability,
    /// Probit scale: the positions of [`AxisScale::Probability`], with its own
    /// labelling.
    Probit,
    /// Logit scale: ln(x / (1 - x)) of a fraction.
    Logit,
}

/// The offset an Offset Reciprocal axis starts with (°C to K).
pub const DEFAULT_SCALE_OFFSET: f64 = 273.15;

/// Significant digits of the scientific and engineering tick labels (#689): the
/// one constant, frozen for good (a file writes the digits only when they
/// differ from it).
pub const DEFAULT_TICK_LABEL_DIGITS: u8 = 2;
/// The digits an axis accepts (#689).
pub const TICK_LABEL_DIGITS_RANGE: std::ops::RangeInclusive<u8> = 1..=10;

/// The set of values a scale can place on its axis (#656). One place decides
/// it for the settings dialog, `pyst` and the themes, so a later scale only
/// adds a variant here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ScaleDomain {
    /// Every finite number.
    #[default]
    All,
    /// Only numbers above 0 (the logarithmic scales).
    Positive,
    /// Every finite number but 0, a range lying on one side of it
    /// (Reciprocal).
    NonZero,
    /// Every finite number but `-offset`, a range lying on one side of it
    /// (Offset Reciprocal).
    ShiftedNonZero,
    /// Fractions strictly between 0 and 1 (Probability, Probit, Logit).
    Fraction,
}

impl ScaleDomain {
    /// A value this domain can place: finite, and inside it. `offset` only
    /// matters to [`ScaleDomain::ShiftedNonZero`].
    pub fn accepts(self, value: f64, offset: f64) -> bool {
        value.is_finite()
            && match self {
                ScaleDomain::All => true,
                ScaleDomain::Positive => value > 0.0,
                ScaleDomain::NonZero => value != 0.0,
                ScaleDomain::ShiftedNonZero => value + offset != 0.0,
                ScaleDomain::Fraction => value > 0.0 && value < 1.0,
            }
    }

    /// A value this domain can place, whatever the parameter of the scale:
    /// the shifted pole of [`ScaleDomain::ShiftedNonZero`] is not looked at
    /// (a field checks it against its own offset).
    pub fn accepts_value(self, value: f64) -> bool {
        match self {
            ScaleDomain::ShiftedNonZero => value.is_finite(),
            _ => self.accepts(value, 0.0),
        }
    }

    /// Both ends of an interval are accepted (in either order) **and** the
    /// interval does not cross the pole of the domain: a range on a reciprocal
    /// axis lies on one side of 0.
    pub fn accepts_range(self, (low, high): (f64, f64), offset: f64) -> bool {
        if !(self.accepts(low, offset) && self.accepts(high, offset)) {
            return false;
        }
        match self {
            ScaleDomain::NonZero => (low < 0.0) == (high < 0.0),
            ScaleDomain::ShiftedNonZero => (low + offset < 0.0) == (high + offset < 0.0),
            _ => true,
        }
    }

    /// A range of this domain is also refused when it crosses a pole.
    pub fn has_pole(self) -> bool {
        matches!(self, ScaleDomain::NonZero | ScaleDomain::ShiftedNonZero)
    }
}

impl AxisScale {
    /// Every scale the Axes page offers, in the order of its list.
    pub const ALL: [AxisScale; 9] = [
        AxisScale::Linear,
        AxisScale::Log,
        AxisScale::Ln,
        AxisScale::Log2,
        AxisScale::Reciprocal,
        AxisScale::OffsetReciprocal,
        AxisScale::Probability,
        AxisScale::Probit,
        AxisScale::Logit,
    ];

    /// True when the tick labels of this scale can show the value times
    /// [`AxisSpec::tick_label_factor`] (#676, form 676-1 card F5): the scales
    /// whose labels are data values written as decimals (Linear, the
    /// reciprocals, Probability, Logit). The logarithmic scales write powers
    /// or decades and Probit writes probits: the factor is kept but ignored
    /// there, and the Axes page greys its row out.
    pub fn takes_label_factor(self) -> bool {
        match self {
            AxisScale::Linear
            | AxisScale::Reciprocal
            | AxisScale::OffsetReciprocal
            | AxisScale::Probability
            | AxisScale::Logit => true,
            AxisScale::Log | AxisScale::Ln | AxisScale::Log2 | AxisScale::Probit => false,
        }
    }

    /// A top axis can show a unit derived from a bottom axis of this scale
    /// (#657): Linear and Log10 only.
    pub fn allows_derived_top(self) -> bool {
        matches!(self, AxisScale::Linear | AxisScale::Log)
    }

    /// The values this scale can place.
    pub const fn domain(self) -> ScaleDomain {
        match self {
            AxisScale::Linear => ScaleDomain::All,
            AxisScale::Log | AxisScale::Ln | AxisScale::Log2 => ScaleDomain::Positive,
            AxisScale::Reciprocal => ScaleDomain::NonZero,
            AxisScale::OffsetReciprocal => ScaleDomain::ShiftedNonZero,
            AxisScale::Probability | AxisScale::Probit | AxisScale::Logit => ScaleDomain::Fraction,
        }
    }

    /// The axis is logarithmic, whatever the base.
    pub fn is_logarithmic(self) -> bool {
        matches!(self, AxisScale::Log | AxisScale::Ln | AxisScale::Log2)
    }

    /// The scale reads [`AxisSpec::scale_offset`].
    pub fn uses_offset(self) -> bool {
        self == AxisScale::OffsetReciprocal
    }

    /// The scale has a pole inside its number line: only one side of it can
    /// be shown at a time (Reciprocal, Offset Reciprocal).
    pub fn is_one_sided(self) -> bool {
        self.domain().has_pole()
    }

    /// The tick positions are not evenly spaced in the transformed space, so
    /// the ticks come from nice data values (Reciprocal, Offset Reciprocal,
    /// Probability, Logit). Linear, the logarithmic scales and Probit (labelled
    /// in probits, 5 + the normal quantile) are even in it.
    pub fn has_uneven_ticks(self) -> bool {
        matches!(
            self,
            AxisScale::Reciprocal
                | AxisScale::OffsetReciprocal
                | AxisScale::Probability
                | AxisScale::Logit
        )
    }
}

/// A scale together with its parameter: what places a value on an axis.
/// Built from an axis by [`AxisSpec::transform`]; a plain [`AxisScale`]
/// converts into it with the default offset (only [`AxisScale::OffsetReciprocal`]
/// reads it).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxisTransform {
    /// The scale.
    pub scale: AxisScale,
    /// Offset of [`AxisScale::OffsetReciprocal`]; always finite.
    pub offset: f64,
}

impl AxisTransform {
    /// A scale with its offset. A non-finite offset (a damaged file) reads as
    /// the default one, so the transform never carries a NaN.
    pub fn new(scale: AxisScale, offset: f64) -> Self {
        Self {
            scale,
            offset: if offset.is_finite() {
                offset
            } else {
                DEFAULT_SCALE_OFFSET
            },
        }
    }

    /// A value this scale can place on an axis.
    pub fn accepts(self, value: f64) -> bool {
        self.scale.domain().accepts(value, self.offset)
    }

    /// Both ends of an interval can be placed on this scale, on the same side
    /// of the pole if it has one.
    pub fn accepts_range(self, range: (f64, f64)) -> bool {
        self.scale.domain().accepts_range(range, self.offset)
    }
}

impl From<AxisScale> for AxisTransform {
    fn from(scale: AxisScale) -> Self {
        Self::new(scale, DEFAULT_SCALE_OFFSET)
    }
}

impl PartialEq<AxisScale> for AxisTransform {
    fn eq(&self, other: &AxisScale) -> bool {
        self.scale == *other
    }
}

/// Side of the panel where an axis lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AxisSide {
    /// Abscissa, at the bottom.
    Bottom,
    /// Main ordinate, on the left.
    Left,
    /// Secondary ordinate, on the right.
    Right,
    /// Secondary abscissa, at the top.
    Top,
}

/// Direction of the tick marks of an axis (#344): outside the plot area (default, like
/// Plotters), inward, or on both sides of the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TickDirection {
    /// Toward the outside of the frame (default).
    #[default]
    Out,
    /// Toward the inside of the plot area.
    In,
    /// On both sides of the line.
    Both,
}

/// How the tick labels of an axis are written (#689). A closed set: every
/// notation is one writer of the renderer's `TickFormat`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TickNotation {
    /// The writing of the scale as it always was (default): positional, `e`
    /// notation out of the usual range on the data-valued scales.
    #[default]
    Automatic,
    /// Positional, written in full, never an exponent.
    Decimal,
    /// Mantissa and power of ten, "1.5×10⁶", with the axis's significant
    /// digits.
    Scientific,
    /// The exponent a multiple of three, as an SI prefix, "250k", "1.5M",
    /// "3.3µ", with the axis's significant digits.
    Engineering,
}

/// The Typst template a new graph gives its axis titles (#506): the column's
/// long name, else its short name, then ` / units` only when the column has
/// units (the IUPAC slash). The units go through a code string, never markup:
/// a `/ ` at the start of a content block may parse as a Typst term list.
pub const AXIS_TITLE_TEMPLATE: &str =
    "#if ln != \"\" [#ln] else [#sn]#if u != \"\" { \" / \" + u }";

/// A straight line drawn across the plot area at a data value of one axis
/// (#665: Origin's reference lines), with its own colour and dash (#686).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReferenceLine {
    /// The data value on the axis the line belongs to (0 is what "Add line"
    /// proposes). Never moves the framing; drawn only when the axis scale
    /// accepts it and it lies inside the visible range.
    pub value: f64,
    /// `#RRGGBB[AA]`; empty (or unreadable) is Auto: the colour of the axis,
    /// faded. A picked colour is drawn as picked.
    pub color: String,
    /// Solid, Dash or Dot.
    pub style: LineStyle,
}

impl ReferenceLine {
    /// A line at a data value, in the automatic look.
    pub fn new(value: f64) -> Self {
        Self {
            value,
            color: String::new(),
            style: LineStyle::Solid,
        }
    }
}

/// A unit the top axis of an ordinary layer shows, derived point for point
/// from the bottom axis (#657): 500 nm at the bottom sits under 20000 cm⁻¹ at
/// the top. A closed list of presets, each a constant `k` and a law (`k / x` or
/// `k * x`); the pure forward and inverse live here (invariant 3), the ticks in
/// `stokesforge-render`. No typed constant and no free formula.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxisDerivation {
    /// Wavelength in nm at the bottom, wavenumber in cm⁻¹ at the top (1e7 / x).
    NmToWavenumber,
    /// Wavelength in nm at the bottom, photon energy in eV at the top (1239.84 / x).
    NmToEv,
    /// Wavenumber in cm⁻¹ at the bottom, wavelength in nm at the top (1e7 / x).
    WavenumberToNm,
    /// Wavenumber in cm⁻¹ at the bottom, energy in eV at the top (x * 1.23984e-4).
    WavenumberToEv,
    /// Energy in eV at the bottom, wavelength in nm at the top (1239.84 / x).
    EvToNm,
}

impl AxisDerivation {
    /// Every preset, in the order of the Unit list (after "Same as bottom").
    pub const ALL: [AxisDerivation; 5] = [
        AxisDerivation::NmToWavenumber,
        AxisDerivation::NmToEv,
        AxisDerivation::WavenumberToNm,
        AxisDerivation::WavenumberToEv,
        AxisDerivation::EvToNm,
    ];

    /// The constant `k` of the law.
    pub const fn constant(self) -> f64 {
        match self {
            AxisDerivation::NmToWavenumber | AxisDerivation::WavenumberToNm => 1e7,
            AxisDerivation::NmToEv | AxisDerivation::EvToNm => 1239.84,
            AxisDerivation::WavenumberToEv => 1.23984e-4,
        }
    }

    /// The law is `k / x` (true) or `k * x` (false).
    pub const fn is_reciprocal(self) -> bool {
        !matches!(self, AxisDerivation::WavenumberToEv)
    }

    /// The derived value of a bottom value; `None` where it has none (not
    /// finite, or 0 under `k / x`).
    pub fn forward(self, x: f64) -> Option<f64> {
        if !x.is_finite() {
            return None;
        }
        let v = if self.is_reciprocal() {
            if x == 0.0 {
                return None;
            }
            self.constant() / x
        } else {
            self.constant() * x
        };
        v.is_finite().then_some(v)
    }

    /// The bottom value of a derived value: the inverse of [`Self::forward`]
    /// (`k / x` is its own inverse).
    pub fn inverse(self, v: f64) -> Option<f64> {
        if !v.is_finite() {
            return None;
        }
        let x = if self.is_reciprocal() {
            if v == 0.0 {
                return None;
            }
            self.constant() / v
        } else {
            v / self.constant()
        };
        x.is_finite().then_some(x)
    }
}

/// An axis: title, scale, limits.
///
/// [`AxisSpec::auto_range`] takes precedence over `range_min`/`range_max`: the bounds
/// stay remembered when switching back to automatic, so that a round trip
/// through the properties panel does not lose them. This is why the
/// bounds are not merged into a single `Option<(f64, f64)>` — the
/// representation would be tighter but would lose what the user had
/// entered.
#[derive(Debug, Clone, PartialEq)]
pub struct AxisSpec {
    /// Title of the axis: one free Typst text (#506), possibly reading the
    /// column variables (see [`AXIS_TITLE_TEMPLATE`]).
    pub label: String,
    /// Visibility of the title, independent of its content (#85).
    pub title_visible: bool,
    /// Legacy (#506): the unit of an old file, shown in parentheses after the
    /// title. Loading folds it into [`AxisSpec::label`], so it is empty after
    /// a load and nothing writes it any more; the field stays so the file
    /// format does not change.
    pub unit: String,
    /// Scale.
    pub scale: AxisScale,
    /// Offset of [`AxisScale::OffsetReciprocal`] (x + offset); kept whatever
    /// the scale, so switching away and back does not lose it. Finite;
    /// anything else reads as [`DEFAULT_SCALE_OFFSET`].
    pub scale_offset: f64,
    /// Automatic framing on the data.
    pub auto_range: bool,
    /// Remembered lower bound.
    pub range_min: Option<f64>,
    /// Remembered upper bound.
    pub range_max: Option<f64>,
    /// Grid on this axis.
    pub grid: bool,
    /// Axis is displayed.
    pub visible: bool,
    /// Inverted axis (decreasing values).
    pub inverted: bool,
    /// Color of the axis title (`#RRGGBB`). Empty = automatic, see
    /// [`crate::PlotSpec::title_color`].
    pub title_color: String,
    /// Position of the axis title if it was moved (issue #53).
    pub title_anchor: Option<TextAnchor>,
    /// Font and size of the axis title (issue #78).
    pub title_font: crate::TextFont,
    /// Color of the scale — axis line, ticks and their labels, and
    /// the grid, dimmed (`#RRGGBB`). Empty = automatic.
    pub tick_color: String,
    /// Mirror axis (#176): on an ordinary layer, the top or right axis
    /// takes the scale, bounds and ticks of the bottom or left one,
    /// without a title. No effect on the other axes, nor on the right
    /// axis when a series is attached to it (it is then a real axis).
    pub mirror: bool,
    /// Tick labels are displayed; false = the line and the tick marks
    /// only (#176).
    pub tick_labels: bool,
    /// Tick marks are drawn; false = the line and the numbers
    /// only, the spacing of the numbers is kept (#344).
    pub ticks: bool,
    /// Direction of the tick marks (#344).
    pub tick_direction: TickDirection,
    /// Minor ticks drawn between the major ticks (#344),
    /// with or without the major tick marks. True for a new axis; an old
    /// file, which had none, reads back false.
    pub minor_ticks: bool,
    /// Minor ticks between two major ticks (#344); `None` =
    /// automatic (4 or 5 subdivisions depending on the step). No effect on a
    /// logarithmic scale, where they are the multiples 2 to 9.
    pub minor_tick_count: Option<u8>,
    /// One number out of `label_every` is written, the first always (#344); 1 =
    /// all. 0 reads as 1.
    pub label_every: u8,
    /// Length of the major tick marks in figure pixels (#344, section
    /// « Avancé »); `None` = automatic. The raw value is kept as
    /// is: rendering clamps it.
    pub tick_length: Option<f64>,
    /// Length of the minor tick marks in figure pixels; `None` = half of the
    /// effective major tick mark.
    pub minor_tick_length: Option<f64>,
    /// Thickness of the tick marks in points; `None` = automatic (1).
    pub tick_width: Option<f64>,
    /// Color of the tick marks (`#RRGGBB`), distinct from [`AxisSpec::tick_color`]
    /// (line and numbers). Empty = the color of the scale.
    pub tick_mark_color: String,
    /// Size of the tick numbers of this axis, set by hand (#545): absolute,
    /// the graph text scale does not multiply it. `None` = Auto, the built-in
    /// size times the scale. Resolved through [`crate::GraphText::size`].
    pub tick_label_size: Option<f64>,
    /// Font family of the tick numbers of this axis (#756), empty = the
    /// graph's font. With [`AxisSpec::tick_label_size`], bold and italic, it
    /// is read and written as one [`crate::TextFont`]
    /// ([`AxisSpec::tick_font`]).
    pub tick_label_family: String,
    /// Bold tick numbers (#756).
    pub tick_label_bold: bool,
    /// Italic tick numbers (#756).
    pub tick_label_italic: bool,
    /// Color of the tick numbers alone (`#RRGGBB`, #756); the line and the tick
    /// marks keep [`AxisSpec::tick_color`]. Empty = that color.
    pub tick_label_color: String,
    /// Reference lines of this axis (#665): lines at data values, drawn across
    /// the plot area under the curves without the grid. Empty by default;
    /// only an active axis draws them (never a mirror axis); a theme never
    /// sets them (they are data values, like the range).
    pub reference_lines: Vec<ReferenceLine>,
    /// Multiplier of the displayed tick values (#676): a tick at 0.1 reads 10
    /// with 100. Only the label text changes; the data and the framing never
    /// read it (the ticks are picked among round displayed numbers, form 676-1
    /// card F3). 1 by default; kept whatever the scale, like
    /// [`AxisSpec::scale_offset`]; read it through
    /// [`AxisSpec::tick_label_multiplier`]. A theme never carries it (card F6).
    pub tick_label_factor: f64,
    /// Significant digits of the tick labels written in scientific or
    /// engineering notation (#689): 2 by default, a fixed count. Read it
    /// through [`AxisSpec::tick_label_digits`]. Kept whatever the scale.
    pub tick_label_digits: u8,
    /// How the tick labels are written (#689): [`TickNotation::Automatic`] by
    /// default, the writing of the scale. Ignored on the Ln and Probit scales.
    pub tick_label_notation: TickNotation,
    /// The unit of the top axis of an ordinary layer, derived point for point
    /// from the bottom axis (#657); `None` = the top mirrors the bottom. Read
    /// only on the top axis, and only while it is a mirror over a linear or
    /// logarithmic bottom ([`PanelSpec::derived_top`]); kept otherwise. Its
    /// title is [`AxisSpec::label`] of the top axis, empty by default.
    pub derived: Option<AxisDerivation>,
}

impl AxisSpec {
    /// The digits of the scientific and engineering tick labels, sanitised (#689): the field
    /// when in 1..=10, else [`DEFAULT_TICK_LABEL_DIGITS`]. The one reading, for
    /// rendering and the Axes page.
    pub fn tick_label_digits(&self) -> usize {
        if TICK_LABEL_DIGITS_RANGE.contains(&self.tick_label_digits) {
            usize::from(self.tick_label_digits)
        } else {
            usize::from(DEFAULT_TICK_LABEL_DIGITS)
        }
    }

    /// The multiplier of the tick labels, sanitised: the field when finite and
    /// above 0, else 1 (0, negative, NaN and infinite read as 1); 1 on a scale
    /// that does not take a factor ([`AxisScale::takes_label_factor`]). The one
    /// reading of the factor for rendering and for the Axes page.
    pub fn tick_label_multiplier(&self) -> f64 {
        if self.scale.takes_label_factor()
            && self.tick_label_factor.is_finite()
            && self.tick_label_factor > 0.0
        {
            self.tick_label_factor
        } else {
            1.0
        }
    }

    /// The font of the tick numbers (#756): family, size, bold and italic;
    /// a box width and an alignment do not apply to them.
    pub fn tick_font(&self) -> crate::TextFont {
        crate::TextFont {
            family: self.tick_label_family.clone(),
            size: self.tick_label_size,
            bold: self.tick_label_bold.then_some(true),
            italic: self.tick_label_italic.then_some(true),
            ..crate::TextFont::default()
        }
    }

    /// Writes the font of the tick numbers; the width and alignment of `font`
    /// are ignored.
    pub fn set_tick_font(&mut self, font: &crate::TextFont) {
        self.tick_label_family.clone_from(&font.family);
        self.tick_label_size = font.size;
        self.tick_label_bold = font.is_bold();
        self.tick_label_italic = font.is_italic();
    }

    /// Hidden axis — the default value of the top axis of a panel.
    pub fn hidden() -> Self {
        Self {
            visible: false,
            ..Self::default()
        }
    }

    /// Displayed title: `label (unit)`, without empty parentheses. It joins a
    /// legacy pair (#506); with the unit always empty it is the label.
    pub fn display_label(&self) -> String {
        match (self.label.is_empty(), self.unit.is_empty()) {
            (false, false) => format!("{} ({})", self.label, self.unit),
            (false, true) => self.label.clone(),
            (true, false) => format!("({})", self.unit),
            (true, true) => String::new(),
        }
    }

    /// The axis in its canonical form: the direction is read from the order of the bounds
    /// (« De » > « À » = inverted axis), the field [`AxisSpec::inverted`] is only its
    /// trace in the file.
    ///
    /// `inverted` becomes true when the bounds are **used** and
    /// `range_min > range_max`; an inverted axis puts its remembered bounds
    /// back in decreasing order, whether `auto_range` is true or not (in
    /// automatic mode, the remembered bounds are inert, but they take back
    /// the direction of the axis). Decreasing remembered bounds under
    /// `auto_range` therefore invert nothing: the original axis did not read them.
    /// A missing or non-finite bound does not move. **The rendering is
    /// identical** to that of the original axis (`axis_range` reads "one or
    /// the other").
    #[must_use]
    pub fn orient(&self) -> Self {
        let mut axis = self.clone();
        if let (Some(min), Some(max)) = (axis.range_min, axis.range_max) {
            if !(min.is_finite() && max.is_finite()) {
                return axis;
            }
            if min > max {
                axis.inverted |= !axis.auto_range;
            } else if axis.inverted && min < max {
                axis.range_min = Some(max);
                axis.range_max = Some(min);
            }
        }
        axis
    }

    /// The scale with its offset: what places a value on this axis.
    pub fn transform(&self) -> AxisTransform {
        AxisTransform::new(self.scale, self.scale_offset)
    }

    /// True when manual framing is both requested and complete: both
    /// bounds are there and automatic is off.
    pub fn has_explicit_range(&self) -> bool {
        !self.auto_range && self.range_min.is_some() && self.range_max.is_some()
    }
}

impl Default for AxisSpec {
    fn default() -> Self {
        Self {
            label: String::new(),
            unit: String::new(),
            scale: AxisScale::Linear,
            scale_offset: DEFAULT_SCALE_OFFSET,
            auto_range: true,
            range_min: None,
            range_max: None,
            grid: false,
            visible: true,
            inverted: false,
            title_color: String::new(),
            title_visible: true,
            title_anchor: None,
            title_font: crate::TextFont::default(),
            tick_color: String::new(),
            mirror: false,
            tick_labels: true,
            ticks: true,
            tick_direction: TickDirection::Out,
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
            tick_label_factor: 1.0,
            tick_label_digits: DEFAULT_TICK_LABEL_DIGITS,
            tick_label_notation: TickNotation::Automatic,
            derived: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #676: a factor the labels cannot use reads as 1, never as a crash.
    #[test]
    fn the_tick_label_multiplier_reads_a_bad_factor_as_one() {
        let read = |factor: f64| {
            AxisSpec {
                tick_label_factor: factor,
                ..AxisSpec::default()
            }
            .tick_label_multiplier()
        };
        assert_eq!(AxisSpec::default().tick_label_multiplier(), 1.0);
        assert_eq!(read(100.0), 100.0);
        assert_eq!(read(0.001), 0.001);
        for bad in [0.0, -0.0, -1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(read(bad), 1.0, "{bad}");
        }
    }

    /// #676 card F5: the factor is kept on every scale but only read where the
    /// labels are decimal data values.
    #[test]
    fn the_tick_label_factor_is_read_only_on_the_decimal_scales() {
        for scale in AxisScale::ALL {
            let axis = AxisSpec {
                scale,
                tick_label_factor: 100.0,
                ..AxisSpec::default()
            };
            let wanted = if scale.takes_label_factor() {
                100.0
            } else {
                1.0
            };
            assert_eq!(axis.tick_label_multiplier(), wanted, "{scale:?}");
            assert_eq!(axis.tick_label_factor, 100.0, "{scale:?}");
        }
        for scale in [
            AxisScale::Log,
            AxisScale::Ln,
            AxisScale::Log2,
            AxisScale::Probit,
        ] {
            assert!(!scale.takes_label_factor(), "{scale:?}");
        }
    }

    /// #689: digits outside 1..=10 read as the default.
    #[test]
    fn the_tick_label_digits_read_a_bad_value_as_the_default() {
        let read = |digits: u8| {
            AxisSpec {
                tick_label_digits: digits,
                ..AxisSpec::default()
            }
            .tick_label_digits()
        };
        assert_eq!(AxisSpec::default().tick_label_digits(), 2);
        assert_eq!(read(4), 4);
        assert_eq!(read(1), 1);
        assert_eq!(read(10), 10);
        for bad in [0, 11, 255] {
            assert_eq!(read(bad), 2, "{bad}");
        }
    }

    /// #657: 500 nm sits under 20000 cm⁻¹, and back. Witness: drop 1e7.
    #[test]
    fn a_derivation_maps_a_bottom_value_to_the_top_one_and_back() {
        assert_eq!(AxisDerivation::NmToWavenumber.forward(500.0), Some(20000.0));
        assert_eq!(AxisDerivation::NmToWavenumber.inverse(20000.0), Some(500.0));
        assert_eq!(AxisDerivation::WavenumberToNm.forward(20000.0), Some(500.0));
        let ev = AxisDerivation::NmToEv.forward(619.92).unwrap();
        assert!((ev - 2.0).abs() < 1e-9);
        let from = AxisDerivation::WavenumberToEv.forward(20000.0).unwrap();
        assert!((from - 2.47968).abs() < 1e-9);
        assert!((AxisDerivation::EvToNm.forward(2.0).unwrap() - 619.92).abs() < 1e-9);
        for derivation in AxisDerivation::ALL {
            let v = derivation.forward(500.0).unwrap();
            assert!((derivation.inverse(v).unwrap() - 500.0).abs() < 1e-9);
            assert_eq!(derivation.forward(f64::NAN), None);
            assert_eq!(derivation.inverse(f64::INFINITY), None);
        }
        assert_eq!(AxisDerivation::NmToWavenumber.forward(0.0), None);
        assert_eq!(AxisDerivation::NmToWavenumber.inverse(0.0), None);
        assert_eq!(AxisDerivation::WavenumberToEv.forward(0.0), Some(0.0));
    }

    #[test]
    fn a_new_axis_has_no_reference_line() {
        assert!(AxisSpec::default().reference_lines.is_empty());
        assert!(AxisSpec::hidden().reference_lines.is_empty());
        let with_one = AxisSpec {
            reference_lines: vec![ReferenceLine::new(0.0)],
            ..AxisSpec::default()
        };
        assert_ne!(with_one, AxisSpec::default());
    }

    #[test]
    fn the_logarithmic_scales_share_the_positive_domain() {
        let of = |scale: AxisScale| AxisTransform::from(scale);
        assert!(of(AxisScale::Linear).accepts_range((-5.0, 0.0)));
        for scale in [AxisScale::Log, AxisScale::Ln, AxisScale::Log2] {
            let t = of(scale);
            assert!(t.accepts_range((0.1, 9.0)), "{scale:?}");
            assert!(!t.accepts(0.0), "{scale:?}");
            assert!(!t.accepts(-1.0), "{scale:?}");
            assert!(!t.accepts_range((-1.0, 5.0)), "{scale:?}");
            assert!(!t.accepts(f64::NAN), "{scale:?}");
        }
        assert!(!of(AxisScale::Linear).accepts(f64::INFINITY));
    }

    #[test]
    fn the_reciprocal_domains_refuse_the_pole_and_a_range_across_it() {
        let reciprocal = AxisTransform::from(AxisScale::Reciprocal);
        assert!(reciprocal.accepts(-3.0) && reciprocal.accepts(2.0));
        assert!(!reciprocal.accepts(0.0));
        assert!(reciprocal.accepts_range((1.0, 5.0)));
        assert!(reciprocal.accepts_range((-5.0, -1.0)));
        assert!(!reciprocal.accepts_range((-1.0, 5.0)));
        assert!(!reciprocal.accepts_range((0.0, 5.0)));
        let offset = AxisTransform::new(AxisScale::OffsetReciprocal, 273.15);
        assert!(offset.accepts(0.0) && offset.accepts(-273.0));
        assert!(!offset.accepts(-273.15));
        assert!(offset.accepts_range((-100.0, 500.0)));
        assert!(!offset.accepts_range((-300.0, 100.0)));
    }

    #[test]
    fn the_fraction_domain_excludes_both_bounds() {
        for scale in [AxisScale::Probability, AxisScale::Probit, AxisScale::Logit] {
            let t = AxisTransform::from(scale);
            assert!(t.accepts(0.5) && t.accepts(0.001) && t.accepts(0.999));
            assert!(!t.accepts(0.0) && !t.accepts(1.0), "{scale:?}");
            assert!(!t.accepts(-0.2) && !t.accepts(1.5), "{scale:?}");
            assert!(!t.accepts_range((-1.0, 0.5)), "{scale:?}");
            assert!(t.accepts_range((0.01, 0.99)), "{scale:?}");
        }
    }

    #[test]
    fn a_damaged_offset_reads_as_the_default_one() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let t = AxisTransform::new(AxisScale::OffsetReciprocal, bad);
            assert_eq!(t.offset, DEFAULT_SCALE_OFFSET);
        }
    }

    fn axis(auto: bool, inverted: bool, bounds: (Option<f64>, Option<f64>)) -> AxisSpec {
        AxisSpec {
            auto_range: auto,
            inverted,
            range_min: bounds.0,
            range_max: bounds.1,
            ..AxisSpec::default()
        }
    }

    /// Table: (auto, inverted, bounds) -> (inverted, bounds) after `orient`.
    #[test]
    fn orient_reads_the_direction_from_the_order_of_the_bounds() {
        let b = |a, z| (Some(a), Some(z));
        let table = [
            // explicit or automatic: same rules on the remembered bounds.
            (false, false, b(1.0, 5.0), false, b(1.0, 5.0)),
            (false, false, b(5.0, 1.0), true, b(5.0, 1.0)),
            (false, true, b(1.0, 5.0), true, b(5.0, 1.0)),
            (false, true, b(5.0, 1.0), true, b(5.0, 1.0)),
            (true, false, b(1.0, 5.0), false, b(1.0, 5.0)),
            (true, false, b(5.0, 1.0), false, b(5.0, 1.0)),
            (true, true, b(1.0, 5.0), true, b(5.0, 1.0)),
            (true, true, b(5.0, 1.0), true, b(5.0, 1.0)),
            // equal, absent or partial bounds: the direction does not change.
            (false, true, b(3.0, 3.0), true, b(3.0, 3.0)),
            (true, true, (None, None), true, (None, None)),
            (true, false, (None, None), false, (None, None)),
            (false, true, (Some(1.0), None), true, (Some(1.0), None)),
            (
                false,
                false,
                (Some(f64::INFINITY), Some(1.0)),
                false,
                (Some(f64::INFINITY), Some(1.0)),
            ),
        ];
        for (auto, inverted, bounds, want_inverted, want_bounds) in table {
            let got = axis(auto, inverted, bounds).orient();
            assert_eq!(
                (got.inverted, (got.range_min, got.range_max)),
                (want_inverted, want_bounds),
                "auto={auto} inverted={inverted} bounds={bounds:?}"
            );
            assert_eq!(got.auto_range, auto, "orient does not touch auto_range");
            assert_eq!(got.orient(), got, "idempotent");
        }
    }

    #[test]
    fn hidden_only_flips_visibility() {
        let hidden = AxisSpec::hidden();
        assert!(!hidden.visible);
        assert_eq!(
            AxisSpec {
                visible: true,
                ..hidden
            },
            AxisSpec::default()
        );
    }
}
