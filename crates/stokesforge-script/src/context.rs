//! What a script run needs on the **host** side: the session, the flags shared
//! with the client threads, the script's write group and the read-version table.
//!
//! No Python here: the context serves the out-of-process runner
//! ([`crate::host`]).
//!
//! The context lives as long as the engine: the read-version table survives from
//! one console input to the next (#312).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use stokesforge_commands::MacroKind;
use stokesforge_core::NodeId;
use stokesforge_session::SessionHandle;

use crate::bridge::HostError;
use crate::themes::ThemeLibrary;

/// State shared between the script thread, the interruption thread and the clients.
///
/// Nothing here is a Python object: these flags cross threads without
/// ever touching the GIL.
#[derive(Debug, Default)]
pub(crate) struct Shared {
    /// True as soon as a job is accepted by `ScriptEngine::run` and until
    /// its reply is ready. Serves the `Busy` refusal.
    pub(crate) busy: AtomicBool,
    /// True while the script thread is actually **inside** the script.
    pub(crate) running: AtomicBool,
    /// True when an interruption was requested for the current run.
    pub(crate) interrupt_requested: AtomicBool,
    /// Number of the current (or last) run; incremented at the start of each
    /// script. An interruption message carries the number it targeted and strikes
    /// no other script.
    pub(crate) generation: AtomicU64,
    /// Current project path, for `pyst.save()`: set by the host
    /// (`ScriptEngine::set_project_path`) and updated by `pyst.save_as`.
    /// Pure Rust data; the session itself knows no path.
    pub(crate) project_path: Mutex<Option<PathBuf>>,
    /// Path that `pyst.save()` (without argument) refuses to overwrite: the source
    /// of a read that discarded data (application guard #309).
    /// `save_as` stays allowed.
    pub(crate) protected_path: Mutex<Option<PathBuf>>,
    /// `(model, geometry)` revision of the script's last save, which the host
    /// picks up (`ScriptEngine::take_saved_revision`).
    pub(crate) saved_revision: Mutex<Option<(u64, u64)>>,
    /// The themes the host makes known to `pyst.apply_theme` (#546), set before
    /// each run. `None`: the original built-ins only. Plain data.
    pub(crate) theme_library: Mutex<Option<Arc<ThemeLibrary>>>,
}

/// What the `pyst` surface needs to serve a call: the session, and
/// what it needs to know whether to stop.
pub(crate) struct ScriptContext {
    /// Client handle to the actor that owns the `Project`.
    session: SessionHandle,
    /// Flags shared with the engine.
    shared: Arc<Shared>,
    /// Opened only at the first write; a read script never
    /// reserves the session. Atomic to stay usable with the GIL released.
    macro_open: AtomicBool,
    /// #312: version of each column as it was **read** by the
    /// script (`pyst.column`, `pyst.values`), keyed by `(node, handle
    /// epoch)`. Pure Rust data (invariant 9). The context lives as long as
    /// the script thread: the table survives from one console input to the next.
    read_versions: Mutex<HashMap<(NodeId, u64), u64>>,
    /// Warnings a served call hands to the script (a Python `UserWarning`),
    /// taken by the dispatch when the call answers.
    warnings: Mutex<Vec<String>>,
}

impl ScriptContext {
    /// A context over `session`, with no group open and no version retained.
    pub(crate) fn new(session: SessionHandle, shared: Arc<Shared>) -> Self {
        Self {
            session,
            shared,
            macro_open: AtomicBool::new(false),
            read_versions: Mutex::new(HashMap::new()),
            warnings: Mutex::new(Vec::new()),
        }
    }

    /// Queues a warning for the script, raw English.
    pub(crate) fn warn(&self, text: String) {
        if let Ok(mut warnings) = self.warnings.lock() {
            warnings.push(text);
        }
    }

    /// The warnings queued since the last call.
    pub(crate) fn take_warnings(&self) -> Vec<String> {
        self.warnings
            .lock()
            .map(|mut warnings| std::mem::take(&mut *warnings))
            .unwrap_or_default()
    }

    /// True if an interruption was requested for the current run.
    pub(crate) fn interrupt_requested(&self) -> bool {
        self.shared.interrupt_requested.load(Ordering::Acquire)
    }

    /// Retains the version read of a column (the most recent read wins).
    pub(crate) fn remember_version(&self, id: NodeId, epoch: u64, version: u64) {
        if let Ok(mut table) = self.read_versions.lock() {
            table.insert((id, epoch), version);
        }
    }

    /// Version retained for the column, if the script read it.
    pub(crate) fn remembered_version(&self, id: NodeId, epoch: u64) -> Option<u64> {
        self.read_versions
            .lock()
            .ok()
            .and_then(|table| table.get(&(id, epoch)).copied())
    }

    /// Takes the retained versions away, leaving an empty table (#552: a file
    /// run starts from nothing).
    pub(crate) fn take_versions(&self) -> HashMap<(NodeId, u64), u64> {
        self.read_versions
            .lock()
            .map(|mut table| std::mem::take(&mut *table))
            .unwrap_or_default()
    }

    /// Puts back the versions taken by [`ScriptContext::take_versions`],
    /// dropping those of the file run.
    pub(crate) fn restore_versions(&self, versions: HashMap<(NodeId, u64), u64>) {
        if let Ok(mut table) = self.read_versions.lock() {
            *table = versions;
        }
    }

    /// Forgets all the retained versions (after an `undo`).
    pub(crate) fn forget_versions(&self) {
        if let Ok(mut table) = self.read_versions.lock() {
            table.clear();
        }
    }

    /// Current project path (`None`: not saved yet).
    pub(crate) fn project_path(&self) -> Option<PathBuf> {
        self.shared
            .project_path
            .lock()
            .ok()
            .and_then(|path| path.clone())
    }

    /// The theme library the host injected (`None`: not injected).
    pub(crate) fn theme_library(&self) -> Option<Arc<ThemeLibrary>> {
        self.shared
            .theme_library
            .lock()
            .ok()
            .and_then(|library| library.clone())
    }

    /// Path that `save()` without argument refuses to overwrite.
    pub(crate) fn protected_path(&self) -> Option<PathBuf> {
        self.shared
            .protected_path
            .lock()
            .ok()
            .and_then(|path| path.clone())
    }

    /// Retains the revision saved by the script.
    pub(crate) fn record_saved(&self, revision: (u64, u64)) {
        if let Ok(mut saved) = self.shared.saved_revision.lock() {
            *saved = Some(revision);
        }
    }

    /// Retains the project path after a `pyst.save_as`.
    pub(crate) fn set_project_path(&self, path: PathBuf) {
        if let Ok(mut current) = self.shared.project_path.lock() {
            *current = Some(path);
        }
    }

    /// Handle to the actor.
    pub(crate) fn session(&self) -> &SessionHandle {
        &self.session
    }

    /// Opens the script's exclusive group. Returns true if the call just
    /// opened it: the bridge must then read again and validate its snapshot, since a
    /// load or a write may have preceded the macro acquisition.
    pub(crate) fn begin_write(&self) -> Result<bool, HostError> {
        if self.macro_open.load(Ordering::Acquire) {
            return Ok(false);
        }
        self.session
            .begin_macro(MacroKind::Script)
            .map_err(HostError::from_session)?;
        self.macro_open.store(true, Ordering::Release);
        Ok(true)
    }

    /// Ends the group with the GIL released, including after a Python exception.
    /// A requested interruption causes an abort even if the script
    /// swallowed it. Imports close only their own nested macros.
    pub(crate) fn finish_write(&self, commit: bool) -> Result<(), HostError> {
        if !self.macro_open.load(Ordering::Acquire) {
            return Ok(());
        }
        let result = if commit {
            self.session.end_macro()
        } else {
            self.session.abort_macro()
        };
        match result {
            Ok(_) => {
                self.macro_open.store(false, Ordering::Release);
                if !commit {
                    // #312: the abort undoes the script's writes: the
                    // retained versions describe nothing anymore.
                    self.forget_versions();
                }
                Ok(())
            }
            Err(error) => {
                if commit && self.session.abort_macro().is_ok() {
                    self.macro_open.store(false, Ordering::Release);
                }
                Err(HostError::from_session(error))
            }
        }
    }
}
