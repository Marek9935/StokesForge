//! The operations a script asks of the host: `call{op, args}` to the logic of
//! the bridge.
//!
//! One `match` on the operation name, and one decoder of the arguments per
//! operation. Every operation runs **on the engine thread**, with nothing
//! Python around: the bridge functions are the ones the embedded engine used.
//!
//! # The table lot L3 fills
//!
//! [`OPS`] lists what is wired so far. Every other `pyst` operation of
//! `surface.rs`, `sheet_edit.rs`, `settings.rs`, `graph_size.rs`, `graph.rs`,
//! `set_graph.rs`, `groups.rs`, `themes.rs` and `analysis.rs` is ported by adding
//! a name to [`OPS`], an arm to [`serve`] and a stub to `python/pyst/`.
//!
//! | op           | arguments                     | answer                          | bridge                    |
//! |--------------|-------------------------------|---------------------------------|---------------------------|
//! | `root`       | none                          | `{id, epoch}`                   | [`bridge::root`]          |
//! | `resolve`    | `{path}`                      | `{id, epoch}`                   | [`bridge::resolve`]       |
//! | `column`     | `{id, epoch}`                 | `{version}` + the values        | [`bridge::float_buffer`]  |
//! | `set_column` | `{id, epoch, expected_version?}` + the values | `{}`            | [`bridge::set_column`]    |
//!
//! The `analysis.*` operations (`pyst.analysis`, lot L3b) are served by
//! `host/ops/analysis.rs`, reached through the last arm of [`serve`].
//!
//! A refusal is a [`Refusal`]: the `kind` is what the runner turns into an
//! exception class (`stokesforge-script/python/pyst/_client.py`).

use std::sync::Arc;

use serde_json::{json, Value};
use stokesforge_core::NodeId;

use super::analysis_ops;
use crate::bridge::{self, HostError};
use crate::context::ScriptContext;

/// The operations wired to the runner so far (see the module documentation).
/// Only the tests walk it: `serve` is the dispatch.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const OPS: &[&str] = &["root", "resolve", "column", "set_column"];

/// What a served call answers.
#[derive(Debug, Default)]
pub(crate) struct Answer {
    /// The JSON result (`None`: `{}`).
    pub(crate) result: Option<Value>,
    /// Values for the block of the reply.
    pub(crate) block: Option<Arc<Vec<f64>>>,
    /// Warnings the script must see.
    pub(crate) warnings: Vec<String>,
}

/// What a refused call says: a `kind` the runner maps to an exception class,
/// and a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Refusal {
    /// `unknown_path`, `broken_reference`, `invalid_value`, `concurrent_write`,
    /// `unknown_theme`, `type` (a wrong argument type: `TypeError`), `interrupted` or `runtime`.
    pub(crate) kind: &'static str,
    /// Raw English.
    pub(crate) message: String,
}

impl Refusal {
    /// A failure that is the runner's or the host's bug, not the script's.
    pub(crate) fn runtime(message: impl Into<String>) -> Self {
        Self {
            kind: "runtime",
            message: message.into(),
        }
    }
}

impl From<HostError> for Refusal {
    fn from(error: HostError) -> Self {
        let (kind, message) = match error {
            HostError::UnknownPath(message) => ("unknown_path", message),
            HostError::BrokenReference(message) => ("broken_reference", message),
            HostError::InvalidValue(message) => ("invalid_value", message),
            HostError::ConcurrentWrite(message) => ("concurrent_write", message),
            HostError::UnknownTheme(message) => ("unknown_theme", message),
        };
        Self { kind, message }
    }
}

/// The handle `{id, epoch}` of the arguments.
fn handle(args: &Value) -> Result<(NodeId, u64), Refusal> {
    let field = |name: &str| {
        args.get(name)
            .and_then(Value::as_u64)
            .ok_or_else(|| Refusal::runtime(format!("the call has no valid `{name}`")))
    };
    Ok((NodeId::from_raw(field("id")?), field("epoch")?))
}

fn handle_json(id: NodeId, epoch: u64) -> Value {
    json!({ "id": id.raw(), "epoch": epoch })
}

/// Serves one call.
pub(crate) fn serve(
    context: &ScriptContext,
    op: &str,
    args: &Value,
    block: Vec<f64>,
) -> Result<Answer, Refusal> {
    let session = context.session();
    match op {
        "root" => {
            let (id, epoch) = bridge::root(session)?;
            Ok(Answer {
                result: Some(handle_json(id, epoch)),
                ..Answer::default()
            })
        }
        "resolve" => {
            let path = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| Refusal::runtime("the call has no `path`"))?;
            let (id, epoch) = bridge::resolve(session, path)?;
            Ok(Answer {
                result: Some(handle_json(id, epoch)),
                ..Answer::default()
            })
        }
        "column" => {
            let (id, epoch) = handle(args)?;
            let (buffer, version) = bridge::float_buffer(session, id, epoch)?;
            context.remember_version(id, epoch, version);
            Ok(Answer {
                result: Some(json!({ "version": version })),
                block: Some(buffer),
                warnings: Vec::new(),
            })
        }
        "set_column" => {
            let (id, epoch) = handle(args)?;
            let expected = args.get("expected_version").and_then(Value::as_u64);
            bridge::set_column(context, id, epoch, block, expected)?;
            Ok(Answer::default())
        }
        other if super::ops_surface::OPS.contains(&other) => {
            super::ops_surface::serve(context, other, args, block)
        }
        // `pyst.analysis` (lot L3b): `host/ops/analysis.rs`.
        other if analysis_ops::serves(other) => analysis_ops::serve(context, other, args),
        other if super::graph_ops::OPS.contains(&other) => {
            super::graph_ops::serve(context, other, args)
        }
        other => Err(Refusal::runtime(format!(
            "the host has no operation named {other:?}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_core::{Column, Project};
    use stokesforge_session::Session;

    #[test]
    fn every_listed_operation_is_served_and_an_unknown_one_is_refused() {
        let mut project = Project::new("Ops").unwrap();
        project.add_workbook(project.root(), Some("Book1")).unwrap();
        let sheet = project.resolve_path("[Book1]Sheet1").unwrap();
        let a = project
            .add_column(sheet, None, Some("A"), Column::from_f64(&[1.0, 2.0]))
            .unwrap();
        let actor = Session::spawn(project, None).unwrap();
        let context = ScriptContext::new(
            actor.handle().with_new_identity(),
            Arc::new(crate::context::Shared::default()),
        );
        let root = serve(&context, "root", &json!({}), Vec::new()).unwrap();
        let args = root.result.unwrap();
        assert!(args["id"].is_u64() && args["epoch"].is_u64());
        let handle = json!({ "id": a.raw(), "epoch": args["epoch"] });
        for op in OPS {
            let arguments = match *op {
                "resolve" => json!({ "path": "[Book1]Sheet1!A" }),
                _ => handle.clone(),
            };
            let block = if *op == "set_column" {
                vec![5.0, 6.0]
            } else {
                Vec::new()
            };
            let answer = serve(&context, op, &arguments, block);
            assert!(answer.is_ok(), "{op}: {:?}", answer.err());
        }
        context.finish_write(true).unwrap();
        let refused = serve(&context, "no_such_op", &json!({}), Vec::new()).unwrap_err();
        assert_eq!(refused.kind, "runtime");
        // A host error keeps its kind.
        let stale = serve(
            &context,
            "resolve",
            &json!({ "path": "[Nope]A!B" }),
            Vec::new(),
        );
        assert_eq!(stale.unwrap_err().kind, "unknown_path");
    }
}
