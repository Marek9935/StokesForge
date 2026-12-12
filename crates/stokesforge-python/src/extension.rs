//! The Python half of an extension process (#616).
//!
//! `stokesforge-app --extension-host <file>` runs one extension file in a
//! process of its own. This module is everything Python in that process: it
//! starts the embedded interpreter, imports the pure-Python module
//! `stokesforge_extension` (`python/stokesforge_extension.py`, embedded in the
//! binary) that the extension imports to register its tools, runs the file, and
//! calls one tool at a time.
//!
//! Like the rest of this crate it knows **no workspace type**: settings and
//! notes cross as JSON text, columns as `Arc<Vec<f64>>` (the read-only numpy
//! views are zero-copy, see [`crate::array`]), outputs as `Vec<f64>`.
//!
//! The extension author's documentation is the docstring of the Python module.

use std::ffi::CString;
use std::path::Path;
use std::sync::Arc;

use pyo3::prelude::*;
use pyo3::types::{PyList, PyString};

use crate::array::{borrowed_readonly_array, copy_array_to_vec};
use crate::interpreter::EmbeddedPython;

/// Source of the module an extension imports.
const MODULE_SOURCE: &str = include_str!("../python/stokesforge_extension.py");

/// Why loading or running failed: a machine-readable kind and a detail, a
/// Python traceback when Python raised.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionFailure {
    /// `python_unavailable`, `import_error`, `tool_error`.
    pub kind: String,
    /// Detail, raw English.
    pub message: String,
}

/// What a tool returned.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct ToolOutput {
    /// Named outputs, in order.
    pub outputs: Vec<(String, Vec<f64>)>,
    /// Settings to record as notes, as a JSON object text.
    pub notes_json: Option<String>,
}

fn failure(kind: &str, message: impl Into<String>) -> ExtensionFailure {
    ExtensionFailure {
        kind: kind.to_owned(),
        message: message.into(),
    }
}

fn traceback(py: Python<'_>, err: &PyErr) -> String {
    match err.traceback(py).and_then(|tb| tb.format().ok()) {
        Some(trace) => format!("{trace}{err}"),
        None => err.to_string(),
    }
}

/// The module `stokesforge_extension`, put in `sys.modules` by its first import.
fn module<'py>(py: Python<'py>) -> PyResult<Bound<'py, PyModule>> {
    if let Ok(existing) = py.import("stokesforge_extension") {
        return Ok(existing);
    }
    let code = CString::new(MODULE_SOURCE)
        .map_err(|_| pyo3::exceptions::PyValueError::new_err("module source has a null byte"))?;
    PyModule::from_code(
        py,
        &code,
        c"stokesforge_extension.py",
        c"stokesforge_extension",
    )
}

/// Starts the embedded interpreter (the usual isolation), runs the extension
/// file and returns the names of the tools it registered.
///
/// Call it on the **main thread**, once, after the channel was taken away from
/// the standard descriptors.
///
/// # Errors
///
/// `python_unavailable` when the interpreter cannot start, `import_error` with
/// the traceback when the file raises or registers no tool.
pub fn load(file: &Path) -> Result<Vec<String>, ExtensionFailure> {
    let embedded =
        EmbeddedPython::locate().map_err(|err| failure("python_unavailable", err.to_string()))?;
    embedded
        .initialize()
        .map_err(|err| failure("python_unavailable", err.to_string()))?;
    Python::attach(|py| {
        let run = || -> PyResult<Vec<String>> {
            let module = module(py)?;
            module.call_method1("_load", (file,))?.extract()
        };
        run().map_err(|err| failure("import_error", traceback(py, &err)))
    })
}

/// Runs one tool: `settings_json` is the settings object, `columns` the
/// arguments in order (read-only float64 arrays in Python).
///
/// # Errors
///
/// `tool_error` with the traceback when the tool raises or returns something
/// that is not one-dimensional numbers.
pub fn run(
    tool: &str,
    settings_json: &str,
    columns: &[Arc<Vec<f64>>],
) -> Result<ToolOutput, ExtensionFailure> {
    Python::attach(|py| {
        let call = || -> PyResult<ToolOutput> {
            let module = module(py)?;
            let arrays = PyList::empty(py);
            for column in columns {
                arrays.append(borrowed_readonly_array(py, column)?)?;
            }
            let answer = module.call_method1(
                "_run",
                (
                    PyString::new(py, tool),
                    PyString::new(py, settings_json),
                    arrays,
                ),
            )?;
            let (pairs, notes_json): (Bound<'_, PyList>, Option<String>) = answer.extract()?;
            let mut outputs = Vec::with_capacity(pairs.len());
            for pair in pairs.iter() {
                let (name, values): (String, Bound<'_, PyAny>) = pair.extract()?;
                outputs.push((name, copy_array_to_vec(&values)?));
            }
            Ok(ToolOutput {
                outputs,
                notes_json,
            })
        };
        call().map_err(|err| failure("tool_error", traceback(py, &err)))
    })
}
