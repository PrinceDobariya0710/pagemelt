//! Pagemelt desktop shell: typed commands over a [`Backend`], progress events, and the window.

mod backend;
mod commands;
mod library_backend;
mod model;
mod navigation;
mod settings;
mod throttle;

use std::sync::{Arc, Mutex};
use std::time::Instant;

use tauri::{Manager, RunEvent};
use tauri_specta::{Builder, Event, collect_commands, collect_events};

use crate::backend::Backend;
use crate::library_backend::LibraryBackend;
use crate::model::{IndraDownload, JobProgress};
use crate::settings::SettingsStore;
use crate::throttle::Throttle;

fn specta_builder() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new()
        .commands(collect_commands![
            commands::documents,
            commands::add_files,
            commands::paste_files,
            commands::folders,
            commands::create_folder,
            commands::rename_folder,
            commands::delete_folder,
            commands::move_document,
            commands::copy_document,
            commands::rename_document,
            commands::delete_document,
            commands::document,
            commands::rerun,
            commands::page_image,
            commands::save_fix,
            commands::confirm_check,
            commands::fix_all,
            commands::confirm_all,
            commands::export,
            commands::open_link,
            commands::languages,
            commands::settings,
            commands::save_settings,
            commands::indra_status,
            commands::download_indra,
        ])
        .events(collect_events![JobProgress, IndraDownload])
        // Document ids are small counters; they stay far below 2^53.
        .dangerously_cast_bigints_to_number()
}

pub fn run() {
    let builder = specta_builder();

    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(navigation::guard())
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            builder.mount_events(app)?;
            let handle = app.handle().clone();
            let throttle = Mutex::new(Throttle::default());
            let sink: backend::ProgressSink = Arc::new(move |p: JobProgress| {
                let allowed = throttle
                    .lock()
                    .map(|mut t| t.allow(p.id, &p.state, Instant::now()))
                    .unwrap_or(true);
                if allowed && let Err(e) = p.emit(&handle) {
                    eprintln!("could not emit progress: {e}");
                }
            });
            let paths = app.path();
            let backend: Arc<dyn Backend> = Arc::new(LibraryBackend::start(
                library_backend::config(&paths.resource_dir()?)?,
                paths.app_cache_dir()?,
                &paths.app_data_dir()?.join("library"),
                paths.app_data_dir()?.join("indra-models"),
                SettingsStore::load(&paths.app_config_dir()?, &paths.home_dir()?),
                sink,
            )?);
            app.manage(backend);
            Ok(())
        })
        .build(tauri::generate_context!());
    match result {
        Ok(app) => app.run(|app, event| {
            // The process exits without dropping state, so stop the workers here.
            if let RunEvent::Exit = event
                && let Some(backend) = app.try_state::<Arc<dyn Backend>>()
            {
                backend.shutdown();
            }
        }),
        Err(e) => {
            eprintln!("pagemelt failed to start: {e}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    /// Regenerates `src/bindings.ts`; a changed file in git means the types drifted.
    #[test]
    fn export_typescript_bindings() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../src/bindings.ts");
        super::specta_builder()
            .export(specta_typescript::Typescript::default(), path)
            .unwrap();
    }
}
