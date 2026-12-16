//! `stokesforge-ole`: the COM server Word and PowerPoint start at a
//! double-click on a StokesForge graph (#579). It starts the application on
//! the data of the object (`stokesforge-app --edit-object`) and puts the
//! updates back into the document.
//!
//! Two parts:
//!
//! - **neutral** (compiled and tested everywhere): [`link`] is the caller side
//!   of the file transport with the application, [`extent`] the size rules,
//!   [`picture`] the picture of the graph, [`ids`] the frozen identity;
//! - **Windows only**: `server` (the class factory, the main loop) and `object`
//!   (IOleObject, IDataObject, IPersistStorage). Nothing registers the server
//!   here (the installer does) and nothing touches the clipboard.
//!
//! Every COM object is created with `Agile = false`, see `object.rs`; the guard
//! test `tests/agile_guard.rs` fails when one is not.

pub mod bridge;
pub mod extent;
pub mod ids;
pub mod link;
pub mod picture;
pub mod png_data;

#[cfg(windows)]
mod object;
#[cfg(windows)]
pub mod server;
#[cfg(windows)]
mod storage;
#[cfg(windows)]
mod trace;
#[cfg(windows)]
pub mod wmf;
