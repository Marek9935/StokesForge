//! The user interface an extension declares (#617): version 1 of the UI
//! description.
//!
//! An extension may announce, in its `hello`, a description of the controls
//! StokesForge draws for it: the **inputs** (the Data rows: one column each,
//! in the order of the tool's column arguments) and the **widgets**. The host
//! parses the description with [`UiDescription::parse`]; a broken description
//! is a typed [`DescribeError`] and **never** kills the process (the host keeps
//! the error to show it, see `Host::ui`).
//!
//! ```json
//! { "version": 1, "title": "Smooth",
//!   "inputs":  [ { "id": "y", "label": "Curve" } ],
//!   "widgets": [
//!     { "type": "slider", "id": "width", "label": "Width",
//!       "min": 1, "max": 99, "step": 2, "default": 5 },
//!     { "type": "list", "id": "mode", "label": "Mode",
//!       "options": ["box", "gauss"], "default": "box" },
//!     { "type": "number", "id": "offset", "label": "Offset", "default": 0 },
//!     { "type": "text", "text": "Edges are kept as they are." },
//!     { "type": "button", "id": "apply", "label": "Apply", "rescale": true } ] }
//! ```
//!
//! - The Data field is not a widget: it is the `inputs` list.
//! - Widget kinds: `button` (`rescale`: the commit also rescales the axes),
//!   `slider` (always drawn with its number field), `list` (one of `options`),
//!   `number` (optional `min` and `max`), `text` (a static label).
//! - Ids are unique over the inputs and the widgets together. The settings
//!   that travel on the wire (the `settings` of a `run`, the notes written on
//!   the columns) are one object `{widget id: value}`: a number for a slider
//!   or a number, the chosen option for a list. Buttons and texts carry no
//!   value.
//! - `keep_results` (a boolean, `true` when absent, #767): each curve worked
//!   on keeps its own result columns; `false`: one result, which the next
//!   curve replaces.
//! - `transpose_rows` (a boolean, `false` when absent, #767): StokesForge
//!   transposes a row curve the user picks, and the extension works on the new
//!   column; `false`: the extension is sent nothing for a row.
//! - A `type` this version does not know refuses the **whole** description
//!   ([`DescribeError::UnknownWidget`]); so does a `version` above
//!   [`UI_VERSION`] ([`DescribeError::NewerVersion`]).

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Version of the description this build understands.
pub const UI_VERSION: u32 = 1;

/// One Data row: a column argument of the tool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InputDecl {
    /// Identifier (what `replaces` of a result names).
    pub id: String,
    /// Text shown beside the field.
    pub label: String,
}

/// One control of the panel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Widget {
    /// A button: a gesture that commits at once.
    Button {
        /// Identifier.
        id: String,
        /// Text of the button.
        label: String,
        /// The commit also rescales the axes of the graph that shows the result.
        #[serde(default)]
        rescale: bool,
    },
    /// A slider, always drawn with its number field.
    Slider {
        /// Identifier (key of the setting).
        id: String,
        /// Text shown beside the slider.
        label: String,
        /// Smallest value.
        min: f64,
        /// Largest value.
        max: f64,
        /// Step of the keyboard and of the rounding, if any.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        step: Option<f64>,
        /// Initial value.
        default: f64,
    },
    /// One option among several.
    List {
        /// Identifier (key of the setting).
        id: String,
        /// Text shown beside the list.
        label: String,
        /// The options, in display order.
        options: Vec<String>,
        /// The initial option (one of `options`).
        default: String,
    },
    /// A number field.
    Number {
        /// Identifier (key of the setting).
        id: String,
        /// Text shown beside the field.
        label: String,
        /// Initial value.
        default: f64,
        /// Smallest accepted value, if bounded.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<f64>,
        /// Largest accepted value, if bounded.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<f64>,
    },
    /// A static label.
    Text {
        /// The text.
        text: String,
    },
}

impl Widget {
    /// The identifier, for every kind but `text`.
    pub fn id(&self) -> Option<&str> {
        match self {
            Widget::Button { id, .. }
            | Widget::Slider { id, .. }
            | Widget::List { id, .. }
            | Widget::Number { id, .. } => Some(id),
            Widget::Text { .. } => None,
        }
    }
}

/// A widget as the application reads it: by what it **holds** (a value in a
/// range, one choice, a number, a press, a label), not by how it is drawn.
#[derive(Debug, Clone, PartialEq)]
pub enum Control<'a> {
    /// A button: a gesture that commits at once.
    Press {
        /// Identifier.
        id: &'a str,
        /// Text of the button.
        label: &'a str,
        /// The commit also rescales the axes.
        rescale: bool,
    },
    /// A value in a range.
    Range {
        /// Identifier (key of the setting).
        id: &'a str,
        /// Text beside the control.
        label: &'a str,
        /// Smallest value.
        min: f64,
        /// Largest value.
        max: f64,
        /// Step, if any.
        step: Option<f64>,
        /// Initial value.
        default: f64,
    },
    /// One option among several.
    Choice {
        /// Identifier (key of the setting).
        id: &'a str,
        /// Text beside the control.
        label: &'a str,
        /// The options.
        options: &'a [String],
        /// The initial option.
        default: &'a str,
    },
    /// A number field.
    Number {
        /// Identifier (key of the setting).
        id: &'a str,
        /// Text beside the field.
        label: &'a str,
        /// Initial value.
        default: f64,
        /// Smallest accepted value, if bounded.
        min: Option<f64>,
        /// Largest accepted value, if bounded.
        max: Option<f64>,
    },
    /// A static label.
    Note {
        /// The text.
        text: &'a str,
    },
}

impl Widget {
    /// The widget read by what it holds (see [`Control`]).
    pub fn control(&self) -> Control<'_> {
        match self {
            Widget::Button { id, label, rescale } => Control::Press {
                id,
                label,
                rescale: *rescale,
            },
            Widget::Slider {
                id,
                label,
                min,
                max,
                step,
                default,
            } => Control::Range {
                id,
                label,
                min: *min,
                max: *max,
                step: *step,
                default: *default,
            },
            Widget::List {
                id,
                label,
                options,
                default,
            } => Control::Choice {
                id,
                label,
                options,
                default,
            },
            Widget::Number {
                id,
                label,
                default,
                min,
                max,
            } => Control::Number {
                id,
                label,
                default: *default,
                min: *min,
                max: *max,
            },
            Widget::Text { text } => Control::Note { text },
        }
    }
}

/// A validated description of an extension's panel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UiDescription {
    /// Version of the description (always [`UI_VERSION`] once parsed).
    pub version: u32,
    /// Title of the panel (may be empty: the file name is used then).
    #[serde(default)]
    pub title: String,
    /// The Data rows.
    #[serde(default)]
    pub inputs: Vec<InputDecl>,
    /// The controls, in display order.
    #[serde(default)]
    pub widgets: Vec<Widget>,
    /// Does each curve keep its own result (#767)?
    #[serde(default = "keep_by_default")]
    pub keep_results: bool,
    /// Is a row picked by the user transposed for this extension (#767)?
    #[serde(default)]
    pub transpose_rows: bool,
}

fn keep_by_default() -> bool {
    true
}

/// Why a description is refused.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum DescribeError {
    /// The description comes from a newer protocol of the interface.
    #[error("the interface description has version {found}, this StokesForge understands up to {supported}")]
    NewerVersion {
        /// Version announced.
        found: u32,
        /// Newest version understood.
        supported: u32,
    },
    /// A widget of a type this version does not know.
    #[error("widget {index} has the unknown type \"{kind}\"")]
    UnknownWidget {
        /// The `type` found.
        kind: String,
        /// Position in `widgets`.
        index: usize,
    },
    /// Anything else that makes the description unusable.
    #[error("{what}: {reason}")]
    Invalid {
        /// Where, such as `widgets[2]` or `inputs[0]`.
        what: String,
        /// Why.
        reason: InvalidReason,
    },
}

/// The reasons of [`DescribeError::Invalid`].
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum InvalidReason {
    /// Not the shape the description has (missing or mistyped field).
    #[error("{0}")]
    Malformed(String),
    /// An identifier is used twice (inputs and widgets share one namespace).
    #[error("the id \"{0}\" is used twice")]
    DuplicateId(String),
    /// An identifier is empty.
    #[error("an id is empty")]
    EmptyId,
    /// A label or a text is empty.
    #[error("a label is empty")]
    EmptyLabel,
    /// `min` is not below `max`.
    #[error("min must be below max")]
    EmptyRange,
    /// A number is `NaN` or infinite.
    #[error("a number is not finite")]
    NotFinite,
    /// A step is zero or negative.
    #[error("the step must be above zero")]
    BadStep,
    /// The default is outside the bounds (or not one of the options).
    #[error("the default is out of bounds")]
    DefaultOutOfBounds,
    /// A list without options.
    #[error("the list has no options")]
    EmptyOptions,
    /// The same option twice.
    #[error("the option \"{0}\" appears twice")]
    DuplicateOption(String),
}

fn invalid(what: impl Into<String>, reason: InvalidReason) -> DescribeError {
    DescribeError::Invalid {
        what: what.into(),
        reason,
    }
}

impl UiDescription {
    /// Parses and validates the `ui` value of a hello.
    ///
    /// The value is read as plain JSON first, so that a newer version or a
    /// widget of an unknown type is reported as such rather than as a shape
    /// error.
    pub fn parse(value: &Value) -> Result<UiDescription, DescribeError> {
        let Some(object) = value.as_object() else {
            return Err(invalid(
                "ui",
                InvalidReason::Malformed("the description must be an object".into()),
            ));
        };
        let version = match object.get("version").and_then(Value::as_u64) {
            Some(version) => u32::try_from(version).unwrap_or(u32::MAX),
            None => {
                return Err(invalid(
                    "ui",
                    InvalidReason::Malformed("\"version\" must be a whole number".into()),
                ))
            }
        };
        if version == 0 {
            return Err(invalid(
                "ui",
                InvalidReason::Malformed("\"version\" starts at 1".into()),
            ));
        }
        if version > UI_VERSION {
            return Err(DescribeError::NewerVersion {
                found: version,
                supported: UI_VERSION,
            });
        }
        if let Some(Value::Array(widgets)) = object.get("widgets") {
            for (index, widget) in widgets.iter().enumerate() {
                let kind = widget.get("type").and_then(Value::as_str);
                match kind {
                    Some("button" | "slider" | "list" | "number" | "text") => {}
                    Some(other) => {
                        return Err(DescribeError::UnknownWidget {
                            kind: other.to_owned(),
                            index,
                        })
                    }
                    None => {
                        return Err(invalid(
                            format!("widgets[{index}]"),
                            InvalidReason::Malformed("\"type\" must be a text".into()),
                        ))
                    }
                }
            }
        }
        let mut description: UiDescription = serde_json::from_value(value.clone())
            .map_err(|err| invalid("ui", InvalidReason::Malformed(err.to_string())))?;
        description.version = version;
        description.validate()?;
        Ok(description)
    }

    /// Checks everything the parse checks that serde cannot (ids, labels,
    /// ranges, defaults). Public so that a description built in code is held
    /// to the same rules.
    pub fn validate(&self) -> Result<(), DescribeError> {
        let mut ids: HashSet<String> = HashSet::new();
        let mut claim = |what: &str, id: &str| -> Result<(), DescribeError> {
            if id.trim().is_empty() {
                return Err(invalid(what, InvalidReason::EmptyId));
            }
            if !ids.insert(id.to_owned()) {
                return Err(invalid(what, InvalidReason::DuplicateId(id.to_owned())));
            }
            Ok(())
        };
        for (index, input) in self.inputs.iter().enumerate() {
            let what = format!("inputs[{index}]");
            claim(&what, &input.id)?;
            non_empty(&what, &input.label)?;
        }
        for (index, widget) in self.widgets.iter().enumerate() {
            let what = format!("widgets[{index}]");
            if let Some(id) = widget.id() {
                claim(&what, id)?;
            }
            match widget {
                Widget::Button { label, .. } => non_empty(&what, label)?,
                Widget::Text { text } => non_empty(&what, text)?,
                Widget::Slider {
                    label,
                    min,
                    max,
                    step,
                    default,
                    ..
                } => {
                    non_empty(&what, label)?;
                    finite(&what, [*min, *max, *default])?;
                    if let Some(step) = step {
                        finite(&what, [*step])?;
                        if *step <= 0.0 {
                            return Err(invalid(&what, InvalidReason::BadStep));
                        }
                    }
                    if min >= max {
                        return Err(invalid(&what, InvalidReason::EmptyRange));
                    }
                    if default < min || default > max {
                        return Err(invalid(&what, InvalidReason::DefaultOutOfBounds));
                    }
                }
                Widget::Number {
                    label,
                    default,
                    min,
                    max,
                    ..
                } => {
                    non_empty(&what, label)?;
                    finite(&what, [*default])?;
                    finite(&what, min.iter().chain(max.iter()).copied())?;
                    if let (Some(min), Some(max)) = (min, max) {
                        if min >= max {
                            return Err(invalid(&what, InvalidReason::EmptyRange));
                        }
                    }
                    if min.is_some_and(|m| *default < m) || max.is_some_and(|m| *default > m) {
                        return Err(invalid(&what, InvalidReason::DefaultOutOfBounds));
                    }
                }
                Widget::List {
                    label,
                    options,
                    default,
                    ..
                } => {
                    non_empty(&what, label)?;
                    if options.is_empty() {
                        return Err(invalid(&what, InvalidReason::EmptyOptions));
                    }
                    let mut seen = HashSet::new();
                    for option in options {
                        if !seen.insert(option.as_str()) {
                            return Err(invalid(
                                &what,
                                InvalidReason::DuplicateOption(option.clone()),
                            ));
                        }
                    }
                    if !options.contains(default) {
                        return Err(invalid(&what, InvalidReason::DefaultOutOfBounds));
                    }
                }
            }
        }
        Ok(())
    }

    /// The settings at their defaults: `{widget id: value}` for every slider,
    /// number and list.
    pub fn default_settings(&self) -> Map<String, Value> {
        let mut settings = Map::new();
        for widget in &self.widgets {
            match widget {
                Widget::Slider { id, default, .. } | Widget::Number { id, default, .. } => {
                    settings.insert(id.clone(), Value::from(*default));
                }
                Widget::List { id, default, .. } => {
                    settings.insert(id.clone(), Value::from(default.clone()));
                }
                Widget::Button { .. } | Widget::Text { .. } => {}
            }
        }
        settings
    }

    /// Position of the input named `id` (the index of the column argument).
    pub fn input_index(&self, id: &str) -> Option<usize> {
        self.inputs.iter().position(|input| input.id == id)
    }
}

fn non_empty(what: &str, text: &str) -> Result<(), DescribeError> {
    if text.trim().is_empty() {
        Err(invalid(what, InvalidReason::EmptyLabel))
    } else {
        Ok(())
    }
}

fn finite(what: &str, numbers: impl IntoIterator<Item = f64>) -> Result<(), DescribeError> {
    if numbers.into_iter().all(f64::is_finite) {
        Ok(())
    } else {
        Err(invalid(what, InvalidReason::NotFinite))
    }
}
