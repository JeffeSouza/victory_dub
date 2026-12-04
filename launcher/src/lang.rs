//! The language of the backend's messages (errors, toasts, progress). The UI
//! resolves `Language=auto` and tells the backend which one it shows.

use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn set_english(on: bool) {
    ENGLISH.store(on, Ordering::Relaxed);
}

/// `pt` or `en`, as the UI last said.
pub fn tr(pt: &str, en: &str) -> String {
    if ENGLISH.load(Ordering::Relaxed) { en } else { pt }.to_string()
}
