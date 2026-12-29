//! The write client against a REAL session (#616): a result becomes one undo
//! entry named after the extension, a stale read writes nothing, a commit that
//! comes back after the project was replaced leaves the new project alone.

use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

use stokesforge_core::{Column, Project};
use stokesforge_extensions::client::{
    build_write, Declaration, OutputTarget, WriteClient, WriteJob, WriteReport,
};
use stokesforge_extensions::host::OutputData;
use stokesforge_id::NodeId;
use stokesforge_session::{ExtensionWriteError, Session, SessionHandle};

struct Fixture {
    session: Session,
    sheet: NodeId,
    a: NodeId,
}

fn fixture() -> Fixture {
    let mut project = Project::new("Demo").expect("project");
    let root = project.root();
    project.add_workbook(root, Some("Book1")).expect("workbook");
    let sheet = project.resolve_path("[Book1]Sheet1").expect("sheet");
    let a = project
        .add_column(sheet, None, Some("A"), Column::from_f64(&[1.0, 2.0, 3.0]))
        .expect("A");
    Fixture {
        session: Session::spawn(project, None).expect("actor"),
        sheet,
        a,
    }
}

/// The client under test and the channel its wake feeds.
fn client_of(handle: &SessionHandle) -> (WriteClient, mpsc::Receiver<()>) {
    let (tx, rx) = mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    let wake: stokesforge_extensions::host::Wake = Arc::new(move || {
        if let Ok(tx) = tx.lock() {
            let _ = tx.send(());
        }
    });
    (
        WriteClient::new(Arc::new(handle.with_new_identity()), wake),
        rx,
    )
}

fn report(client: &WriteClient, wake: &mpsc::Receiver<()>) -> WriteReport {
    loop {
        if let Some(r) = client.drain_reports().into_iter().next() {
            return r;
        }
        wake.recv_timeout(Duration::from_secs(20))
            .expect("a report within 20 s");
    }
}

/// `y = A * 2` written as a new column, seen at the epoch and version given.
fn double_job(f: &Fixture, handle: &SessionHandle) -> WriteJob {
    let snapshot = handle.snapshot().expect("snapshot");
    let version = snapshot
        .tree
        .node(f.a)
        .and_then(|n| n.as_column())
        .expect("A")
        .version();
    let declaration = Declaration {
        extension: "Doubler".into(),
        epoch: snapshot.epoch,
        reads: vec![(f.a, version)],
        targets: vec![("twice".into(), OutputTarget::NewColumn { sheet: f.sheet })],
        rows: Vec::new(),
        follow_up: None,
    };
    let out = vec![OutputData {
        name: "twice".into(),
        values: vec![2.0, 4.0, 6.0],
        replaces: None,
    }];
    WriteJob {
        write: build_write(&declaration, out, None).expect("write"),
        recompute: Box::new(|| None),
    }
}

#[test]
fn a_result_becomes_one_undo_entry_named_after_the_extension() {
    let f = fixture();
    let handle = f.session.handle();
    let (client, wake) = client_of(&handle);
    client.submit(double_job(&f, &handle));
    let WriteReport::Applied(outcome) = report(&client, &wake) else {
        panic!("applied");
    };
    assert!(handle.wait_recalc(Duration::from_secs(5)));
    let snapshot = handle.snapshot().expect("snapshot");
    let created = snapshot
        .tree
        .node(outcome.created[0])
        .and_then(|n| n.as_column())
        .expect("the new column");
    assert_eq!(
        created.float_values().map(|v| v.to_vec()),
        Some(vec![2.0, 4.0, 6.0])
    );
    assert_eq!(
        snapshot.history.undo_label.as_ref().map(|l| l.to_string()),
        Some("Doubler".to_string())
    );
    // One entry: a single undo removes the column and leaves nothing to undo.
    handle.undo().expect("undo");
    let after = handle.snapshot().expect("snapshot");
    assert!(!after.history.can_undo, "the write was one entry");
    assert_eq!(after.tree.children(f.sheet).expect("sheet").len(), 1);
}

#[test]
fn a_column_changed_in_between_is_an_error_and_nothing_is_overwritten() {
    let f = fixture();
    let handle = f.session.handle();
    let (client, wake) = client_of(&handle);
    let job = double_job(&f, &handle);
    // Another change of A after the gesture started.
    handle
        .execute(stokesforge_commands::Command::SetCells {
            column: f.a,
            start: 0,
            values: stokesforge_core::ValueBlock::Float(vec![7.0]),
            expected_version: None,
        })
        .expect("edit");
    client.submit(job);
    match report(&client, &wake) {
        WriteReport::Failed(ExtensionWriteError::StaleRead { column }) => {
            assert_eq!(column, f.a);
        }
        other => panic!("expected a StaleRead, got {other:?}"),
    }
    let snapshot = handle.snapshot().expect("snapshot");
    assert_eq!(snapshot.tree.children(f.sheet).expect("sheet").len(), 1);
    let a = snapshot
        .tree
        .node(f.a)
        .and_then(|n| n.as_column())
        .expect("A");
    assert_eq!(a.float_values().map(|v| v[0]), Some(7.0));
}

#[test]
fn a_commit_that_comes_back_after_a_load_leaves_the_new_project_untouched() {
    let f = fixture();
    let handle = f.session.handle();
    let (client, wake) = client_of(&handle);
    let job = double_job(&f, &handle);
    handle.new_project().expect("the project is replaced");
    client.submit(job);
    assert_eq!(report(&client, &wake), WriteReport::Discarded);
    let snapshot = handle.snapshot().expect("snapshot");
    assert!(!snapshot.history.can_undo, "nothing was written");
}
