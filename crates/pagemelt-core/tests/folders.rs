//! Folders and documents through the public interface. The worker does not exist,
//! so every document fails to convert; `pagemelt-worker`'s tests cover pages.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use pagemelt_core::document::{DocumentId, JobState};
use pagemelt_core::options::ConvertOptions;
use pagemelt_core::supervisor::{FolderContents, FolderId, Library, LibraryConfig, LibraryError};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pagemelt-folders-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.pdf"), "%PDF-1.7\n").unwrap();
    dir
}

fn open(dir: &Path) -> Library {
    let config = LibraryConfig::new("no-worker".into(), dir.into());
    Library::open(config, &dir.join("library"), |_| {}).unwrap()
}

fn add(lib: &Library, dir: &Path, folder: FolderId) -> DocumentId {
    let id = lib
        .add_all_to(vec![dir.join("a.pdf")], &ConvertOptions::default(), folder)
        .unwrap()[0];
    let start = Instant::now();
    while matches!(
        lib.state(id),
        Some(JobState::Waiting | JobState::Converting { .. })
    ) {
        assert!(start.elapsed() < Duration::from_secs(10), "never finished");
        std::thread::sleep(Duration::from_millis(5));
    }
    id
}

fn rows(lib: &Library) -> Vec<(DocumentId, FolderId, String)> {
    lib.overview()
        .into_iter()
        .map(|d| (d.id, d.folder, d.name))
        .collect()
}

#[test]
fn default_is_always_there_and_protected() {
    let dir = scratch("default");
    let lib = open(&dir);
    assert_eq!(lib.folders().len(), 1);
    assert_eq!(lib.folders()[0].id, FolderId::DEFAULT);
    assert!(matches!(
        lib.rename_folder(FolderId::DEFAULT, "Mine"),
        Err(LibraryError::DefaultFolder)
    ));
    assert!(matches!(
        lib.delete_folder(FolderId::DEFAULT, FolderContents::Delete),
        Err(LibraryError::DefaultFolder)
    ));
    assert!(matches!(
        lib.create_folder(" default "),
        Err(LibraryError::NameTaken(_))
    ));
    let ids = lib
        .add_all(vec![dir.join("a.pdf")], &ConvertOptions::default())
        .unwrap();
    assert_eq!(
        rows(&lib),
        vec![(ids[0], FolderId::DEFAULT, "a.pdf".into())]
    );
}

#[test]
fn folders_can_be_created_renamed_and_deleted() {
    let dir = scratch("crud");
    let lib = open(&dir);
    let tax = lib.create_folder("  Tax  ").unwrap();
    assert_eq!(tax.name, "Tax");
    let work = lib.create_folder("Work").unwrap();
    for bad in ["", "   ", "a/b", "a\nb", &"x".repeat(256)] {
        assert!(matches!(
            lib.create_folder(bad),
            Err(LibraryError::InvalidName)
        ));
    }
    assert!(matches!(
        lib.rename_folder(work.id, "TAX"),
        Err(LibraryError::NameTaken(_))
    ));
    lib.rename_folder(tax.id, "TAX").unwrap();
    assert!(matches!(
        lib.rename_folder(FolderId(99), "X"),
        Err(LibraryError::UnknownFolder)
    ));

    let kept = add(&lib, &dir, tax.id);
    let gone = add(&lib, &dir, work.id);
    lib.delete_folder(tax.id, FolderContents::MoveToDefault)
        .unwrap();
    lib.delete_folder(work.id, FolderContents::Delete).unwrap();
    assert_eq!(rows(&lib), vec![(kept, FolderId::DEFAULT, "a.pdf".into())]);
    assert_eq!(lib.state(gone), None);
    assert!(dir.join("a.pdf").exists());
    assert!(matches!(
        lib.add_all_to(vec![dir.join("a.pdf")], &ConvertOptions::default(), tax.id),
        Err(LibraryError::UnknownFolder)
    ));
}

#[test]
fn documents_can_be_moved_copied_renamed_and_deleted() {
    let dir = scratch("docs");
    let lib = open(&dir);
    let tax = lib.create_folder("Tax").unwrap().id;
    let first = add(&lib, &dir, FolderId::DEFAULT);
    lib.move_document(first, tax).unwrap();
    let copy = lib.copy_document(first, FolderId::DEFAULT).unwrap();
    lib.rename_document(copy, "Scan of May").unwrap();
    assert_eq!(
        rows(&lib),
        vec![
            (first, tax, "a.pdf".into()),
            (copy, FolderId::DEFAULT, "Scan of May".into()),
        ]
    );
    assert!(lib.move_document(first, FolderId(99)).is_err());
    assert!(lib.rename_document(copy, "../x").is_err());
    lib.delete_document(first).unwrap();
    assert!(matches!(
        lib.delete_document(first),
        Err(LibraryError::UnknownDocument(_))
    ));
    assert_eq!(rows(&lib).len(), 1);
    assert!(dir.join("a.pdf").exists());
}

#[test]
fn the_library_comes_back_after_a_restart() {
    let dir = scratch("restart");
    let lib = open(&dir);
    let tax = lib.create_folder("Tax").unwrap().id;
    let id = add(&lib, &dir, tax);
    lib.rename_document(id, "May").unwrap();
    let state = lib.state(id);
    let (folders, before) = (lib.folders(), rows(&lib));
    drop(lib);

    let lib = open(&dir);
    assert_eq!(lib.folders(), folders);
    assert_eq!(rows(&lib), before);
    assert_eq!(lib.state(id), state);
    let next = add(&lib, &dir, FolderId::DEFAULT);
    assert!(next > id);
}

#[test]
fn a_damaged_library_file_is_set_aside_not_overwritten() {
    let dir = scratch("damaged");
    std::fs::create_dir_all(dir.join("library")).unwrap();
    std::fs::write(dir.join("library/library.json"), "{oops").unwrap();
    let lib = open(&dir);
    lib.create_folder("New").unwrap();
    let aside = std::fs::read_to_string(dir.join("library/library.json.bad")).unwrap();
    assert_eq!(aside, "{oops");
}

#[cfg(unix)]
#[test]
fn saved_documents_are_readable_by_their_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch("private");
    let library = dir.join("library");
    std::fs::create_dir_all(&library).unwrap();
    std::fs::set_permissions(&library, PermissionsExt::from_mode(0o755)).unwrap();
    let lib = open(&dir);
    let id = add(&lib, &dir, FolderId::DEFAULT);
    drop(lib);
    let mode = |p: PathBuf| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(library.clone()), 0o700);
    assert_eq!(mode(library.join("docs")), 0o700);
    assert_eq!(mode(library.join("library.json")), 0o600);
    assert_eq!(mode(library.join(format!("docs/{}.json", id.0))), 0o600);
}
