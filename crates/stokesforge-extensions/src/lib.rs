//! Runs a StokesForge extension as a **separate process** (#616).
//!
//! An extension (a Python file) never runs inside the application: a crash, an
//! infinite loop or a memory blow-up in it must cost one process, not the
//! user's project. This crate holds everything around that boundary, with no
//! Python and no UI dependency:
//!
//! - [`frame`], [`message`], [`handshake`]: the framed protocol over the
//!   child's stdin/stdout (read their documentation to implement a child);
//! - [`ui`]: the description of the panel an extension may declare (#617);
//! - [`launch`]: the one function that starts the process;
//! - [`host`]: reader and writer threads, mailbox, status, stop;
//! - [`process`]: the process behind a trait, so that the application state is
//!   tested without a child binary (an in-memory `fake` under the feature
//!   `test-support`);
//! - [`python`]: the pure-Python child (#638): its files, embedded and written
//!   under a runtime folder;
//! - [`environment`]: the uv-managed Python the child runs in (#638);
//! - [`inventory`]: the environments uv built, what they take, which are unused
//!   and the 30-day rule that forgets them (#641);
//! - [`child`]: the Rust half of the child side, used by the fake child
//!   (`stokesforge-fake-extension`) of the tests;
//! - [`client`]: turns a result into a write of the session and applies the
//!   retry rules.
//!
//! Nothing on the wire names a project node: columns travel as opaque slots
//! chosen by the host.

#![cfg_attr(
    not(test),
    warn(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

pub mod child;
pub mod client;
pub mod environment;
pub mod frame;
pub mod handshake;
pub mod host;
pub mod inventory;
pub mod launch;
pub mod message;
pub mod process;
pub mod python;
pub mod ui;

#[cfg(feature = "test-support")]
pub mod fake;
