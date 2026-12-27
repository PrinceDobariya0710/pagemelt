//! Pagemelt desktop shell: typed commands over a [`Backend`], progress events, and the window.

mod backend;
mod commands;
mod fixture;
mod model;
mod navigation;
mod throttle;

use std::sync::{Arc, Mutex};
use std::time::Instant;

use tauri::Manager;
use tauri_specta::{Builder, Event, collect_commands, collect_events};

use crate::backend::Backend;
use crate::model::JobProgress;
use crate::throttle::Throttle;

fn specta_builder() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new()
        .commands(collect_commands![
            commands::documents,
            commands::add_files,
            commands::document,
            commands::page_image,
            commands::save_fix,
            commands::confirm_check,
            commands::export,
            commands::open_link,
            commands::settings,
            commands::save_settings,
        ])
        .events(collect_events![JobProgress])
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
            let backend: Arc<dyn Backend> = fixture::FixtureBackend::start(
                paths.app_cache_dir()?,
                paths.app_config_dir()?,
                paths.home_dir()?,
                sink,
            );
            app.manage(backend);
            Ok(())
        })
        .run(tauri::generate_context!());
    if let Err(e) = result {
        eprintln!("pagemelt failed to start: {e}");
        std::process::exit(1);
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
