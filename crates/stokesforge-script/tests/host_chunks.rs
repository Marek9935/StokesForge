//! A column larger than one frame crosses the channel in chunks (#639, lot L4b).
//!
//! The protocol-1 block holds 32M values while the model's cap is 100M rows, so a
//! `call` or a `reply` is cut into several frames (`wire.rs`, "Large blocks").
//! The chunk size is lowered through `STOKESFORGE_SCRIPT_CHUNK_F64`, read by both
//! sides, so that a few hundred values cross many chunk boundaries and no test
//! moves gigabytes.
//!
//! This file holds a single test: it sets the variable of its own process before
//! the engine starts (the runner inherits it) and nothing else runs beside it.
//!
//! Witnesses: reassembly that drops the last chunk (host `read_run`, or the
//! `parts` of `_client.call`) -> a column too short, red; a chunk boundary that
//! drops a value -> the bytes differ, red.

mod common;

use stokesforge_core::{Column, Project};
use stokesforge_session::Session;

#[test]
fn columns_and_cells_cross_the_chunk_boundaries_in_both_directions() {
    let _python = python_or_skip!();
    std::env::set_var(stokesforge_script::wire::CHUNK_VARIABLE, "7");

    let mut project = Project::new("Chunks").unwrap();
    project.add_workbook(project.root(), Some("Book1")).unwrap();
    let sheet = project.resolve_path("[Book1]Sheet1").unwrap();
    project
        .add_column(sheet, None, Some("A"), Column::from_f64(&[1.0, 2.0, 3.0]))
        .unwrap();
    project
        .add_column(sheet, None, Some("M"), Column::from_mixed(&[]))
        .unwrap();
    let actor = Session::spawn(project, None).unwrap();
    let engine = common::host_engine(actor.handle());

    // 7 is the chunk: below it, exactly it, a multiple of it, and across it.
    let outcome = engine
        .run(
            "import struct, math\n\
             import numpy as np\n\
             a = pyst.resolve('[Book1]Sheet1!A')\n\
             m = pyst.resolve('[Book1]Sheet1!M')\n\
             for n in (1, 6, 7, 8, 14, 1001, 1003):\n\
             \x20   src = np.array([-0.0 if i == 3 else (float('nan') if i == 4 else i * 0.1) for i in range(n)])\n\
             \x20   pyst.set_values(a, src)\n\
             \x20   back = pyst.column(a)\n\
             \x20   assert back.tobytes() == src.tobytes(), n\n\
             \x20   assert not back.flags.writeable\n\
             \x20   rev = src[::-1].copy()\n\
             \x20   pyst.set_column(a, rev)\n\
             \x20   assert pyst.column(a).tobytes() == rev.tobytes(), n\n\
             \x20   assert [struct.pack('<d', x) for x in pyst.values(a)] == [struct.pack('<d', x) for x in rev], n\n\
             \x20   texts = ['t%d' % i if i % 3 else None for i in range(n)]\n\
             \x20   pyst.set_values(m, texts)\n\
             \x20   assert pyst.values(m) == tuple(texts), n\n",
        )
        .unwrap();
    assert!(outcome.error.is_none(), "{:?}", outcome.error);
    engine.shutdown().unwrap();
    actor.shutdown().unwrap();
}
