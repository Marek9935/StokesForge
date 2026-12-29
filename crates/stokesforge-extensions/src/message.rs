//! The messages of the protocol, as typed JSON headers.
//!
//! Every header is an object whose `"type"` names the message. Direction and
//! content:
//!
//! | Direction | `type` | Fields | Block |
//! |---|---|---|---|
//! | host to child | `hello` | `protocol` | none |
//! | host to child | `columns` | `slot`, `epoch`, `version`, `len` | `len` values of the column |
//! | host to child | `run` | `request_id`, `tool`, `settings`, `slots`, `purpose` | none |
//! | host to child | `shutdown` | none | none |
//! | child to host | `hello` | `protocol`, `tools` (optional), `ui` (optional, see [`crate::ui`]) | none |
//! | child to host | `result` | `request_id`, `outputs` (`[{name, len, replaces?}]`), `notes` (optional), `rescale` (optional) | the outputs one after the other |
//! | child to host | `error` | `request_id` (optional), `kind`, `message` | none |
//!
//! Rules a child must follow:
//!
//! - Both sides send `hello` first, without waiting for the other. A `protocol`
//!   that differs from [`crate::handshake::PROTOCOL`] ends the session.
//! - `columns` is sent by the host **once per (slot, epoch, version)** and per
//!   source of the values (known to the host alone, never sent): the
//!   child keeps the latest block it received for each `slot` and uses it for
//!   every later `run` that lists the slot. `epoch` and `version` are echoed
//!   for diagnostics; the child never interprets them.
//! - `slots` of a `run` are positional: the i-th slot is the i-th column
//!   argument of the tool. A slot the child has never received is an `error`
//!   of kind `unknown_slot`.
//! - The host sends one `run` at a time and waits for its `result` or `error`
//!   (matching `request_id`) before the next.
//! - `slot` numbers are opaque and chosen by the host: **no node identity ever
//!   crosses this channel** (a child must not learn the project's structure).
//! - `notes`, if present, is an object of setting name to number or string;
//!   the host attaches it to the columns the result creates or overwrites and
//!   to the columns the run read (what the extension was given: the source of
//!   truth for the values its panel shows when it is opened again). The
//!   settings of a `run` and these notes are the same map, `{widget id: value}`.
//! - `replaces`, on an output, names the `inputs` id of the `ui` whose curve
//!   this output stands for: the host draws it in place of that curve.
//!   `rescale` asks the host to rescale the axes of the graph that shows the
//!   result (honoured for a button only, the host decides).
//! - An `error` without `request_id` is about the process (for instance the
//!   extension file failed to import); the child then exits.
//! - The child reads nothing but this channel. Its stdout and stderr are the
//!   host's log file (`launch`), where a traceback belongs.

use serde::{Deserialize, Serialize};

use crate::frame::WireMessage;

/// Why a run is requested: a preview may be dropped for a newer one, a commit
/// is never dropped and is the only kind that changes the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Purpose {
    /// A live preview while a setting is being dragged.
    Preview,
    /// The gesture is released: the result is written to the project.
    Commit,
}

/// Name and length of one output in the block of a `result`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputHeader {
    /// Name the tool gave to the output.
    pub name: String,
    /// Number of values.
    pub len: usize,
    /// The `inputs` id of the declared UI whose column this output replaces.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaces: Option<String>,
}

/// Messages from the host to the child.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HostMessage {
    /// First message of the host.
    Hello {
        /// Protocol version of the host.
        protocol: u32,
    },
    /// A column block (the block follows the header).
    Columns {
        /// Opaque slot chosen by the host.
        slot: u32,
        /// Project epoch the column was read in.
        epoch: u64,
        /// Version of the column.
        version: u64,
        /// Number of values in the block.
        len: usize,
    },
    /// Run a tool.
    Run {
        /// Identifier chosen by the host, echoed by the answer.
        request_id: u64,
        /// Name of the tool.
        tool: String,
        /// Settings of the gesture, plain JSON.
        settings: serde_json::Value,
        /// Slots of the column arguments, in order.
        slots: Vec<u32>,
        /// Preview or commit.
        purpose: Purpose,
    },
    /// Leave cleanly.
    Shutdown,
}

impl WireMessage for HostMessage {
    fn block_len(&self) -> usize {
        match self {
            HostMessage::Columns { len, .. } => *len,
            _ => 0,
        }
    }
}

/// Messages from the child to the host.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ChildMessage {
    /// First message of the child.
    Hello {
        /// Protocol version of the child.
        protocol: u32,
        /// Names of the tools the extension registered.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tools: Option<Vec<String>>,
        /// The panel the extension declares, as plain JSON (parsed and
        /// validated by the host, see [`crate::ui::UiDescription::parse`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ui: Option<serde_json::Value>,
    },
    /// The outputs of a run (the concatenated outputs follow the header).
    Result {
        /// The request this answers.
        request_id: u64,
        /// Name and length of each output, in block order.
        outputs: Vec<OutputHeader>,
        /// Settings recorded as notes on the written columns.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<serde_json::Map<String, serde_json::Value>>,
        /// Ask the host to rescale the axes (a button's commit).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        rescale: bool,
    },
    /// A failure, of one request or of the process.
    Error {
        /// The failed request, if the error is about one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        request_id: Option<u64>,
        /// Machine-readable kind (`tool_error`, `unknown_slot`, `unknown_tool`, `panic`…).
        kind: String,
        /// Human-readable detail (a Python traceback, for instance).
        message: String,
    },
}

impl WireMessage for ChildMessage {
    fn block_len(&self) -> usize {
        match self {
            ChildMessage::Result { outputs, .. } => outputs.iter().map(|o| o.len).sum(),
            _ => 0,
        }
    }
}
