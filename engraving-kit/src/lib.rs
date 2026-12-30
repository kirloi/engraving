//! Engraving's engine. It has no window and never deletes a file: what is taken out of a place
//! is moved, and what is replaced had the same bytes.

pub mod draw;
pub mod face;
pub mod folder;
pub mod google;
pub mod icon_font;
pub mod icons;
pub mod library;
pub mod measure;
pub mod saved_file;
pub mod sort;
pub mod system;
pub mod take;
pub mod update_check;
pub mod update_install;
pub mod view;

/// Seconds since 1970.
pub fn now() -> f64 {
    chrono::Utc::now().timestamp_millis() as f64 / 1000.0
}

/// Enough of a file's fingerprint to never meet the same one twice.
pub fn hash(data: &[u8]) -> String {
    blake3::hash(data).to_hex()[..20].to_string()
}
