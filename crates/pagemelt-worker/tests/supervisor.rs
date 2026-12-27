//! Supervisor safety tests, run against the real worker binary in fake mode.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pagemelt_core::document::{DocumentId, JobState};
use pagemelt_core::limits;
use pagemelt_core::supervisor::{Library, LibraryConfig, LibraryError, LibraryEvent};

struct Rig {
    lib: Library,
    events: Arc<Mutex<Vec<LibraryEvent>>>,
    dir: PathBuf,
}

fn rig(name: &str, fake: &str, tweak: impl FnOnce(&mut LibraryConfig)) -> Rig {
    let dir = std::env::temp_dir().join(format!("pagemelt-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut config = LibraryConfig::new(env!("CARGO_BIN_EXE_pagemelt-worker").into(), dir.clone());
    config.page_timeout = Duration::from_secs(1);
    config.worker_env = vec![
        ("PAGEMELT_FAKE".into(), fake.into()),
        ("PAGEMELT_FAKE_LOG".into(), path(&dir, "pids")),
        ("PAGEMELT_FAKE_CHILD".into(), path(&dir, "child")),
    ];
    tweak(&mut config);
    let events = Arc::new(Mutex::new(vec![]));
    let sink = Arc::clone(&events);
    let lib = Library::new(config, move |e| sink.lock().unwrap().push(e));
    Rig { lib, events, dir }
}

fn path(dir: &std::path::Path, name: &str) -> String {
    dir.join(name).to_string_lossy().into_owned()
}

fn wait_done(lib: &Library, id: DocumentId) -> JobState {
    let start = Instant::now();
    loop {
        match lib.state(id) {
            Some(JobState::Waiting | JobState::Converting { .. }) | None => {}
            Some(done) => return done,
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "document never finished"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn page_numbers(lib: &Library, id: DocumentId) -> Vec<u32> {
    lib.document(id)
        .unwrap()
        .pages
        .iter()
        .map(|p| p.number.get())
        .collect()
}

/// Page 2 is lost, pages 1 and 3 are kept, and the library carried on.
fn assert_page_two_lost(r: &Rig, id: DocumentId) {
    let state = wait_done(&r.lib, id);
    assert!(
        matches!(state, JobState::Failed { page: Some(2), .. }),
        "{state:?}"
    );
    assert_eq!(page_numbers(&r.lib, id), vec![1, 3]);
}

fn pids(r: &Rig) -> Vec<u32> {
    std::fs::read_to_string(r.dir.join("pids"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.parse().ok())
        .collect()
}

#[cfg(unix)]
fn alive(pid: u32) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(unix)]
fn assert_dies(pid: u32) {
    let start = Instant::now();
    while alive(pid) {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "process {pid} still running"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn converts_a_document() {
    let r = rig("ok", "ok", |_| {});
    let id = r.lib.add("a.pdf").unwrap();
    assert_eq!(wait_done(&r.lib, id), JobState::Ready);
    assert_eq!(page_numbers(&r.lib, id), vec![1, 2, 3]);
    let pages = r
        .events
        .lock()
        .unwrap()
        .iter()
        .filter(|e| matches!(e, LibraryEvent::Page { .. }))
        .count();
    assert_eq!(pages, 3);
}

#[test]
fn hung_worker_is_killed_after_the_page_timeout() {
    let r = rig("hang", "hang", |_| {});
    let id = r.lib.add("a.pdf").unwrap();
    assert_page_two_lost(&r, id);
    assert_eq!(pids(&r).len(), 2, "a fresh worker took over");
}

#[test]
fn crashing_worker_loses_only_the_current_page() {
    let r = rig("crash", "crash", |_| {});
    let id = r.lib.add("a.pdf").unwrap();
    assert_page_two_lost(&r, id);
}

#[test]
fn garbage_output_loses_only_the_current_page() {
    let r = rig("garbage", "garbage", |_| {});
    let id = r.lib.add("a.pdf").unwrap();
    assert_page_two_lost(&r, id);
}

#[test]
fn worker_over_the_memory_cap_is_killed() {
    let r = rig("bloat", "bloat", |c| {
        c.page_timeout = Duration::from_secs(30);
        c.max_worker_bytes = 100 * 1024 * 1024;
    });
    let id = r.lib.add("a.pdf").unwrap();
    assert_page_two_lost(&r, id);
}

#[cfg(unix)]
#[test]
fn killing_a_worker_kills_its_children() {
    let r = rig("tree", "hang_with_child", |_| {});
    let id = r.lib.add("a.pdf").unwrap();
    wait_done(&r.lib, id);
    let child: u32 = std::fs::read_to_string(r.dir.join("child"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert_dies(child);
}

#[cfg(unix)]
#[test]
fn dropping_the_library_leaves_no_worker_behind() {
    let r = rig("drop", "hang", |c| c.page_timeout = Duration::from_secs(60));
    let id = r.lib.add("a.pdf").unwrap();
    let start = Instant::now();
    while page_numbers(&r.lib, id).is_empty() {
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(20));
    }
    let worker = pids(&r)[0];
    drop(r.lib);
    assert_dies(worker);
}

#[test]
fn worker_is_replaced_after_the_document_limit() {
    let r = rig("recycle", "ok", |c| c.worker_documents = 1);
    let a = r.lib.add("a.pdf").unwrap();
    let b = r.lib.add("b.pdf").unwrap();
    assert_eq!(wait_done(&r.lib, a), JobState::Ready);
    assert_eq!(wait_done(&r.lib, b), JobState::Ready);
    let pids = pids(&r);
    assert_eq!(pids.len(), 2);
    assert_ne!(pids[0], pids[1]);
}

#[test]
fn failed_page_can_be_retried() {
    let dir = std::env::temp_dir().join(format!("pagemelt-test-retry2-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let marker = path(&dir, "once");
    let r = rig("retry2", "crash", |c| {
        c.worker_env.push(("PAGEMELT_FAKE_ONCE".into(), marker))
    });
    let id = r.lib.add("a.pdf").unwrap();
    assert_page_two_lost(&r, id);
    r.lib.retry_page(id, 2).unwrap();
    assert!(matches!(
        r.lib.retry_page(id, 1),
        Err(LibraryError::NothingToRetry(1))
    ));
    let start = Instant::now();
    while r.lib.state(id) != Some(JobState::Ready) {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "{:?}",
            r.lib.state(id)
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(page_numbers(&r.lib, id), vec![1, 2, 3]);
}

#[test]
fn missing_worker_fails_the_document_without_panicking() {
    let r = rig("missing", "ok", |c| c.worker_exe = "/no/such/worker".into());
    let id = r.lib.add("a.pdf").unwrap();
    assert!(matches!(
        wait_done(&r.lib, id),
        JobState::Failed { page: None, .. }
    ));
}

#[test]
fn queue_is_bounded_and_waiting_documents_can_be_cancelled() {
    let r = rig("queue", "ok", |_| {});
    r.lib.pause();
    let first = r.lib.add("a.pdf").unwrap();
    for _ in 1..limits::MAX_QUEUE {
        r.lib.add("a.pdf").unwrap();
    }
    assert!(matches!(r.lib.add("a.pdf"), Err(LibraryError::QueueFull)));
    r.lib.cancel(first).unwrap();
    assert_eq!(
        r.lib.state(first),
        Some(JobState::Failed {
            page: None,
            reason: "cancelled".into()
        })
    );
    r.lib.add("a.pdf").unwrap();
}
