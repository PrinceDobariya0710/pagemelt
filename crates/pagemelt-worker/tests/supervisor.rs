//! Supervisor safety tests, run against the real worker binary in fake mode.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pagemelt_core::document::{
    BlockId, CheckReason, DocumentId, Fixes, JobState, PageNumber, to_markdown,
};
use pagemelt_core::limits;
use pagemelt_core::options::{ConvertOptions, EngineChoice};
use pagemelt_core::supervisor::{Library, LibraryConfig, LibraryError, LibraryEvent};
use pagemelt_core::worker::ImageSize;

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

fn block(page: u32, index: u32) -> BlockId {
    BlockId {
        page: PageNumber::new(page).unwrap(),
        index,
    }
}

#[test]
fn fixes_show_in_the_view_and_leave_the_engine_output_alone() {
    let r = rig("fix", "ok", |_| {});
    let id = r.lib.add("a.pdf").unwrap();
    wait_done(&r.lib, id);
    r.lib.save_fix(id, block(2, 0), "fixed".into()).unwrap();
    assert_eq!(r.lib.view(id).unwrap().pages[1].blocks[0].markdown, "fixed");
    assert_ne!(
        r.lib.document(id).unwrap().pages[1].blocks[0].markdown,
        "fixed"
    );
    assert!(matches!(
        r.lib.save_fix(id, block(2, 9), "x".into()),
        Err(LibraryError::UnknownBlock(_))
    ));
    assert!(matches!(
        r.lib.save_fix(DocumentId(0), block(1, 0), "x".into()),
        Err(LibraryError::UnknownDocument(_))
    ));
}

#[test]
fn confirming_reports_the_state_again() {
    let r = rig("confirm", "ok", |_| {});
    let id = r.lib.add("a.pdf").unwrap();
    wait_done(&r.lib, id);
    r.events.lock().unwrap().clear();
    r.lib.confirm_check(id, block(1, 0)).unwrap();
    assert_eq!(
        *r.events.lock().unwrap(),
        vec![LibraryEvent::State {
            id,
            state: JobState::Ready
        }]
    );
    assert!(matches!(
        r.lib.confirm_check(id, block(9, 0)),
        Err(LibraryError::UnknownBlock(_))
    ));
}

#[test]
fn currency_glyphs_are_fixed_all_at_once() {
    let r = rig("rupee", "rupee", |_| {});
    let id = r.lib.add("a.pdf").unwrap();
    assert_eq!(wait_done(&r.lib, id), JobState::Check { count: 6 });
    r.lib
        .save_fix(id, block(1, 0), "mine (C in crore)".into())
        .unwrap();
    assert!(matches!(
        r.lib.fix_all(id, CheckReason::GarbledText),
        Err(LibraryError::NoBulkFix(_))
    ));

    let glyph = CheckReason::CurrencyGlyph;
    assert_eq!(r.lib.fix_all(id, glyph).unwrap(), 6);
    let view = r.lib.view(id).unwrap();
    assert_eq!(view.pages[0].blocks[0].markdown, "mine (₹ in crore)");
    let out = to_markdown(&view, &Fixes::new());
    assert!(out.contains("| Total | ₹ 1,234 |"), "{out}");
    assert!(!out.contains("C in crore"), "{out}");
    // The uneven tables still need a look.
    assert_eq!(r.lib.state(id), Some(JobState::Check { count: 3 }));
    assert!(
        view.pages
            .iter()
            .flat_map(|p| &p.checks)
            .all(|c| c.reason == CheckReason::UnevenTableRows)
    );
    assert_eq!(r.lib.fix_all(id, glyph).unwrap(), 0);
}

#[test]
fn ignoring_all_leaves_the_text_and_survives_a_restart() {
    let store = std::env::temp_dir().join(format!("pagemelt-test-ignore-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&store);
    let r = rig("ignore", "rupee", |_| {});
    let mut config =
        LibraryConfig::new(env!("CARGO_BIN_EXE_pagemelt-worker").into(), r.dir.clone());
    config.worker_env = vec![("PAGEMELT_FAKE".into(), "rupee".into())];
    let lib = Library::open(config.clone(), &store, |_| {}).unwrap();
    let id = lib.add("a.pdf").unwrap();
    wait_done(&lib, id);
    assert_eq!(lib.confirm_all(id, CheckReason::CurrencyGlyph).unwrap(), 6);
    drop(lib);
    let lib = Library::open(config, &store, |_| {}).unwrap();
    assert_eq!(lib.state(id), Some(JobState::Check { count: 3 }));
    assert!(lib.overview()[0].edited);
    let view = lib.view(id).unwrap();
    assert!(view.pages[0].blocks[0].markdown.contains("(C in crore)"));
    assert_eq!(view.pages[0].checks.len(), 1);
}

#[test]
fn progress_is_reported_after_every_page() {
    let r = rig("progress", "ok", |_| {});
    let id = r.lib.add("a.pdf").unwrap();
    wait_done(&r.lib, id);
    let done: Vec<u32> = r
        .events
        .lock()
        .unwrap()
        .iter()
        .filter_map(|e| match e {
            LibraryEvent::State {
                state: JobState::Converting { done, total: 3 },
                ..
            } => Some(*done),
            _ => None,
        })
        .collect();
    assert_eq!(done, vec![0, 1, 2, 3]);
}

#[test]
fn files_are_queued_all_or_none() {
    let r = rig("all", "ok", |_| {});
    let good = r.dir.join("good.pdf");
    let bad = r.dir.join("bad.pdf");
    std::fs::write(&good, "%PDF-1.7\n").unwrap();
    std::fs::write(&bad, "not one").unwrap();
    let refused = r.lib.add_all(vec![good.clone(), bad], &Default::default());
    assert!(matches!(refused, Err(LibraryError::NotAPdf(name)) if name == "bad.pdf"));
    assert!(
        r.lib
            .add_all(vec![r.dir.join("missing.pdf")], &Default::default())
            .is_err()
    );
    assert!(r.lib.overview().is_empty());
    let ids = r
        .lib
        .add_all(vec![good.clone(), good], &Default::default())
        .unwrap();
    wait_done(&r.lib, ids[1]);
    let rows = r.lib.overview();
    assert_eq!(rows.iter().map(|d| d.id).collect::<Vec<_>>(), ids);
    assert_eq!(rows[0].pages, 3);
}

#[test]
fn page_image_is_rendered_once_and_then_cached() {
    let r = rig("render", "ok", |_| {});
    r.lib.pause();
    let id = r.lib.add("a.pdf").unwrap();
    let one = PageNumber::new(1).unwrap();
    let png = r.lib.page_image(id, one, ImageSize::Page, &r.dir).unwrap();
    assert_eq!(png, r.dir.join("pages").join(format!("{}-1.png", id.0)));
    assert!(std::fs::read(&png).unwrap().starts_with(b"\x89PNG"));
    assert_eq!(
        r.lib.page_image(id, one, ImageSize::Page, &r.dir).unwrap(),
        png
    );
    assert_eq!(pids(&r).len(), 1, "the cached file needed no worker");
}

/// Width and height from a PNG's header.
fn png_size(path: &std::path::Path) -> (u32, u32) {
    let bytes = std::fs::read(path).unwrap();
    let at = |i: usize| u32::from_be_bytes(bytes[i..i + 4].try_into().unwrap());
    (at(16), at(20))
}

#[test]
fn a_thumbnail_is_small_cached_apart_and_made_by_the_same_worker() {
    let r = rig("thumb", "ok", |_| {});
    r.lib.pause();
    let id = r.lib.add("a.pdf").unwrap();
    let one = PageNumber::new(1).unwrap();
    let full = r.lib.page_image(id, one, ImageSize::Page, &r.dir).unwrap();
    let thumb = r
        .lib
        .page_image(id, one, ImageSize::Thumbnail, &r.dir)
        .unwrap();
    assert_eq!(
        thumb,
        r.dir.join("pages").join(format!("{}-1-thumb.png", id.0))
    );
    assert_eq!(png_size(&thumb), (170, limits::THUMBNAIL_SIDE_PX));
    assert!(png_size(&full).1 > 1000);
    assert_eq!(pids(&r).len(), 1, "one render worker for both");
}

#[test]
fn a_render_that_crashes_or_bloats_is_an_error_not_a_hang() {
    for mode in ["crash", "garbage", "bloat"] {
        let r = rig(&format!("render-{mode}"), mode, |c| {
            c.page_timeout = Duration::from_secs(30);
            c.max_worker_bytes = 100 * 1024 * 1024;
        });
        r.lib.pause();
        let id = r.lib.add("a.pdf").unwrap();
        let two = PageNumber::new(2).unwrap();
        assert!(
            matches!(
                r.lib.page_image(id, two, ImageSize::Page, &r.dir),
                Err(LibraryError::Render { .. })
            ),
            "{mode}"
        );
    }
}

/// A file that passes the PDF check; the fake worker never reads it.
fn pdf(dir: &std::path::Path) -> PathBuf {
    let file = dir.join("a.pdf");
    std::fs::write(&file, "%PDF-1.7\n").unwrap();
    file
}

fn with_engine(engine: EngineChoice) -> ConvertOptions {
    ConvertOptions {
        engine,
        ..ConvertOptions::default()
    }
}

#[test]
fn rerun_converts_again_with_the_new_options_and_drops_edits() {
    let r = rig("rerun", "ok", |_| {});
    let id = r.lib.add(pdf(&r.dir)).unwrap();
    assert_eq!(wait_done(&r.lib, id), JobState::Ready);
    r.lib.save_fix(id, block(2, 0), "fixed".into()).unwrap();
    assert!(r.lib.overview()[0].edited);

    // The fake has no OCR, so failed pages show the new choice reached the worker.
    r.lib
        .rerun(id, &with_engine(EngineChoice::OcrEveryPage))
        .unwrap();
    assert!(matches!(wait_done(&r.lib, id), JobState::Failed { .. }));
    let row = r.lib.overview().remove(0);
    assert_eq!((row.id, row.engine), (id, EngineChoice::OcrEveryPage));
    assert!(!row.edited);
    assert!(page_numbers(&r.lib, id).is_empty());

    r.lib
        .rerun(id, &with_engine(EngineChoice::TextLayerOnly))
        .unwrap();
    assert_eq!(wait_done(&r.lib, id), JobState::Ready);
    assert_eq!(page_numbers(&r.lib, id), vec![1, 2, 3]);
    assert_ne!(r.lib.view(id).unwrap().pages[1].blocks[0].markdown, "fixed");
}

#[test]
fn rerun_replaces_a_running_job() {
    let r = rig("rerun-running", "hang", |c| {
        // Only the rerun can end the hung job in time.
        c.page_timeout = Duration::from_secs(60);
        let once = c.models.join("once").to_string_lossy().into_owned();
        c.worker_env.push(("PAGEMELT_FAKE_ONCE".into(), once));
    });
    let id = r.lib.add(pdf(&r.dir)).unwrap();
    let start = Instant::now();
    while !r.dir.join("once").exists() || page_numbers(&r.lib, id).is_empty() {
        assert!(start.elapsed() < Duration::from_secs(30), "never hung");
        std::thread::sleep(Duration::from_millis(20));
    }
    r.lib.rerun(id, &ConvertOptions::default()).unwrap();
    assert_eq!(wait_done(&r.lib, id), JobState::Ready);
    assert_eq!(page_numbers(&r.lib, id), vec![1, 2, 3]);
    let replaced_job_reported = r.events.lock().unwrap().iter().any(|e| {
        matches!(
            e,
            LibraryEvent::State {
                state: JobState::Failed { .. },
                ..
            }
        )
    });
    assert!(!replaced_job_reported);
}

#[test]
fn rerun_of_an_unknown_or_vanished_document_changes_nothing() {
    let r = rig("rerun-bad", "ok", |_| {});
    let file = pdf(&r.dir);
    let id = r.lib.add(&file).unwrap();
    wait_done(&r.lib, id);
    let options = ConvertOptions::default();
    assert!(matches!(
        r.lib.rerun(DocumentId(0), &options),
        Err(LibraryError::UnknownDocument(_))
    ));
    std::fs::remove_file(file).unwrap();
    assert!(matches!(
        r.lib.rerun(id, &options),
        Err(LibraryError::NotAPdf(_))
    ));
    assert_eq!(page_numbers(&r.lib, id), vec![1, 2, 3]);
}
