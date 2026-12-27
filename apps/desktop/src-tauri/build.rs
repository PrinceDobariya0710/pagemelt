fn main() {
    // Every command needs an explicit permission, so a capability can name exactly what the UI may call.
    const COMMANDS: &[&str] = &[
        "documents",
        "add_files",
        "paste_files",
        "folders",
        "create_folder",
        "rename_folder",
        "delete_folder",
        "move_document",
        "copy_document",
        "rename_document",
        "delete_document",
        "document",
        "rerun",
        "page_image",
        "save_fix",
        "confirm_check",
        "fix_all",
        "confirm_all",
        "export",
        "open_link",
        "languages",
        "indra_status",
        "download_indra",
        "settings",
        "save_settings",
    ];
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .unwrap_or_else(|e| panic!("tauri-build failed: {e:#}"));
}
