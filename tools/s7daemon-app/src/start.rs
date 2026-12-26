//! gpui's start, made a `Result`. gpui-pre fails in three ways before the quick window exists, and
//! only one of them is an error value:
//! - `WindowsPlatform::new` returns an error (OLE, DirectWrite, its hidden window), which
//!   `application()` turns into a panic (`expect("failed to initialize Windows platform")`);
//! - no adapter gives a Direct3D 11 device, not even WARP: `connect_initially` panics with
//!   `failed to initialize DirectX: …` inside `Application::run`, before the launch callback;
//! - a session that cannot show windows starts headless, and `open_window` returns an error
//!   (`cannot open windows while headless`), as it does when the window's renderer fails.
//!
//! All three happen on the main thread before the tray starts, and none inside a window
//! procedure (a panic there aborts the process: it cannot unwind through `extern "system"`), so
//! one `catch_unwind` around the start and the error of the window's creation cover them.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// The text of a panic's payload.
fn panic_text(payload: &(dyn Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "a panic without a message".into()
    }
}

/// Runs `window` (gpui's whole run); its panic becomes an error with the panic's text.
pub fn window(window: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    match catch_unwind(AssertUnwindSafe(window)) {
        Ok(result) => result,
        Err(payload) => Err(format!("gpui panicked: {}", panic_text(payload.as_ref()))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Start = Box<dyn FnOnce() -> Result<(), String>>;

    /// What `WindowsPlatform::new` gives `application()` when OLE fails.
    fn platform() -> Result<(), &'static str> {
        Err("OLE")
    }

    #[test]
    fn a_failed_start_is_an_error() {
        let table: [(&str, Start, Result<(), String>); 4] = [
            ("ran", Box::new(|| Ok(())), Ok(())),
            (
                "no window",
                Box::new(|| Err("window not made: cannot open windows while headless".into())),
                Err("window not made: cannot open windows while headless".into()),
            ),
            (
                "no device",
                Box::new(|| panic!("failed to initialize DirectX: {}", "no adapter")),
                Err("gpui panicked: failed to initialize DirectX: no adapter".into()),
            ),
            (
                "expect",
                Box::new(|| {
                    platform().expect("failed to initialize Windows platform");
                    Ok(())
                }),
                Err("gpui panicked: failed to initialize Windows platform: \"OLE\"".into()),
            ),
        ];
        for (name, run, want) in table {
            assert_eq!(window(run), want, "{name}");
        }
    }

    #[test]
    fn payloads() {
        assert_eq!(panic_text(&"text"), "text");
        assert_eq!(panic_text(&String::from("owned")), "owned");
        assert_eq!(panic_text(&7_u8), "a panic without a message");
    }
}
