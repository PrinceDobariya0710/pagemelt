//! A saved library with real pages, against the worker in fake mode.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use pagemelt_core::document::{BlockId, DocumentId, JobState, PageNumber};
use pagemelt_core::supervisor::{FolderId, Library, LibraryConfig};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pagemelt-library-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.pdf"), "%PDF-1.7\n").unwrap();
    dir
}

fn open(dir: &Path, fake: &str) -> Library {
    let mut config = LibraryConfig::new(env!("CARGO_BIN_EXE_pagemelt-worker").into(), dir.into());
    config.worker_env = vec![("PAGEMELT_FAKE".into(), fake.into())];
    Library::open(config, &dir.join("library"), |_| {}).unwrap()
}

fn wait_for(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(30), "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn ready(lib: &Library, id: DocumentId) {
    wait_for("never ready", || lib.state(id) == Some(JobState::Ready));
}

fn pages(lib: &Library, id: DocumentId) -> usize {
    lib.view(id).map_or(0, |d| d.pages.len())
}

fn first_block() -> BlockId {
    BlockId {
        page: PageNumber::new(1).unwrap(),
        index: 0,
    }
}

fn text(lib: &Library, id: DocumentId) -> String {
    lib.view(id).unwrap().pages[0].blocks[0].markdown.clone()
}

#[test]
fn pages_and_fixes_survive_a_restart_and_a_copy_has_its_own() {
    let dir = scratch("fixes");
    let lib = open(&dir, "ok");
    let id = lib.add(dir.join("a.pdf")).unwrap();
    ready(&lib, id);
    lib.save_fix(id, first_block(), "mine".into()).unwrap();
    let copy = lib.copy_document(id, FolderId::DEFAULT).unwrap();
    lib.save_fix(copy, first_block(), "theirs".into()).unwrap();
    assert_eq!(
        (text(&lib, id), text(&lib, copy)),
        ("mine".into(), "theirs".into())
    );
    drop(lib);

    // A worker that would hang: what is shown must come from disk.
    let lib = open(&dir, "hang");
    assert_eq!(lib.state(id), Some(JobState::Ready));
    assert_eq!((pages(&lib, id), pages(&lib, copy)), (3, 3));
    assert_eq!(
        (text(&lib, id), text(&lib, copy)),
        ("mine".into(), "theirs".into())
    );
}

#[test]
fn quitting_during_conversion_converts_again_next_time() {
    let dir = scratch("quit");
    let lib = open(&dir, "hang");
    let id = lib.add(dir.join("a.pdf")).unwrap();
    wait_for("no first page", || pages(&lib, id) == 1);
    lib.save_fix(id, first_block(), "kept".into()).unwrap();
    drop(lib);

    let lib = open(&dir, "ok");
    ready(&lib, id);
    assert_eq!((pages(&lib, id), text(&lib, id)), (3, "kept".into()));
}

#[test]
fn deleting_a_converting_document_stops_it_and_the_queue_goes_on() {
    let dir = scratch("delete");
    let marker = dir.join("once");
    let mut config = LibraryConfig::new(env!("CARGO_BIN_EXE_pagemelt-worker").into(), dir.clone());
    // Only the delete can end the hung job in time.
    config.page_timeout = Duration::from_secs(60);
    config.worker_env = vec![
        ("PAGEMELT_FAKE".into(), "hang".into()),
        (
            "PAGEMELT_FAKE_ONCE".into(),
            marker.to_string_lossy().into_owned(),
        ),
    ];
    let lib = Library::open(config, &dir.join("library"), |_| {}).unwrap();
    let hung = lib.add(dir.join("a.pdf")).unwrap();
    let next = lib.add(dir.join("a.pdf")).unwrap();
    wait_for("never hung", || marker.exists() && pages(&lib, hung) == 1);
    let copy = lib.copy_document(hung, FolderId::DEFAULT).unwrap();
    lib.delete_document(hung).unwrap();
    ready(&lib, next);
    ready(&lib, copy);
    assert_eq!(lib.state(hung), None);
    assert!(!dir.join(format!("library/docs/{}.json", hung.0)).exists());
}

fn elapsed(lib: &Library, id: DocumentId) -> Option<u64> {
    lib.overview()
        .into_iter()
        .find(|d| d.id == id)
        .and_then(|d| d.elapsed_ms)
}

#[test]
fn conversion_time_and_failed_pages_are_recorded_and_saved() {
    let dir = scratch("timing");
    let mut config = LibraryConfig::new(env!("CARGO_BIN_EXE_pagemelt-worker").into(), dir.clone());
    // Page 2 hangs, so the job takes at least the timeout and loses that page.
    config.page_timeout = Duration::from_secs(1);
    config.worker_env = vec![("PAGEMELT_FAKE".into(), "hang".into())];
    let lib = Library::open(config, &dir.join("library"), |_| {}).unwrap();
    let id = lib.add(dir.join("a.pdf")).unwrap();
    wait_for("never failed", || {
        matches!(lib.state(id), Some(JobState::Failed { .. }))
    });
    let spent = elapsed(&lib, id).unwrap();
    assert!(spent >= 1000, "{spent}");
    assert_eq!(lib.overview()[0].failed_pages, 1);
    drop(lib);

    let lib = open(&dir, "ok");
    assert_eq!(elapsed(&lib, id), Some(spent));
    drop(lib);

    // A file saved before the time was recorded still loads.
    let saved = dir.join(format!("library/docs/{}.json", id.0));
    let old = std::fs::read_to_string(&saved).unwrap();
    let field = format!(",\"elapsed_ms\":{spent}");
    assert!(old.contains(&field));
    std::fs::write(&saved, old.replace(&field, "")).unwrap();
    let lib = open(&dir, "ok");
    assert_eq!(elapsed(&lib, id), None);
    assert_eq!(pages(&lib, id), 2);
}
