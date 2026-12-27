//! The window may only ever show the app itself. A link in a converted document must
//! not be able to load another page into the webview, which can call the commands.

use tauri::plugin::{Builder, TauriPlugin};
use tauri::{Url, Wry};

pub fn guard() -> TauriPlugin<Wry> {
    Builder::new("navigation-guard")
        .on_navigation(|_, url| is_app_url(url, cfg!(debug_assertions)))
        .build()
}

/// `tauri://localhost` (macOS, Linux), `http://tauri.localhost` (Windows) and,
/// in debug builds, the Vite dev server.
fn is_app_url(url: &Url, debug: bool) -> bool {
    match (url.scheme(), url.host_str(), url.port()) {
        ("tauri", Some("localhost"), None) => true,
        ("http", Some("tauri.localhost"), None) => true,
        ("http", Some("localhost"), Some(1420)) => debug,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allowed(url: &str, debug: bool) -> bool {
        is_app_url(&Url::parse(url).unwrap(), debug)
    }

    #[test]
    fn only_the_app_origin_may_load() {
        assert!(allowed("tauri://localhost/index.html", false));
        assert!(allowed("http://tauri.localhost/", false));
        assert!(allowed("http://localhost:1420/", true));
        assert!(!allowed("http://localhost:1420/", false));
        for url in [
            "https://example.com/",
            "http://tauri.localhost.evil.com/",
            "http://localhost:8000/",
            "file:///etc/passwd",
            "data:text/html,x",
        ] {
            assert!(!allowed(url, true), "{url}");
        }
    }
}
