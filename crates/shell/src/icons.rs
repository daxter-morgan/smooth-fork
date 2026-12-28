//! Where pictures come from. A key is an app id, a path, or one of these prefixes.
use crate::keep;
use smooth_platform::image::Pixels;
use smooth_platform::{apps, image};
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};

/// Pixels of an app icon; depends on how fine the screens are.
pub static SIZE: AtomicI32 = AtomicI32::new(64);

/// Pictures that came with notifications.
pub const FACE: &str = "face:";

/// Pictures to look at closely: only a few of them are kept.
pub const BIG: &str = "big:";

/// A card from a file of the user, and one that comes with Smooth.
pub const CARD: &str = "card:";
pub const DECK: &str = "deck:";

/// Slow; runs on a worker thread.
pub fn load(key: &str) -> Option<Pixels> {
    if let Some(p) = key.strip_prefix("preview:") {
        return keep::here().pixels(p, 256).or_else(|| apps::preview(p, 256));
    }
    if let Some(p) = key.strip_prefix(BIG) {
        return keep::here().pixels(p, crate::jobs::BIG).or_else(|| image::load(p, crate::jobs::BIG).ok()).or_else(|| apps::preview(p, 256));
    }
    if let Some(p) = key.strip_prefix(CARD) {
        return image::load(p, 420).ok();
    }
    if let Some(p) = key.strip_prefix(DECK) {
        return crate::journal::CARDS.iter().chain(crate::journal::SAINTS).find(|c| c.0 == p).and_then(|c| image::decode(c.1, 420).ok());
    }
    if let Some(p) = key.strip_prefix("wall:") {
        return image::load(p, 280).ok();
    }
    if let Some(p) = key.strip_prefix(FACE) {
        return image::load(p, 128).ok();
    }
    if key.starts_with("tray:") || key.is_empty() {
        return None;
    }
    let ext = std::path::Path::new(key).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    // An icon chosen by the user.
    if key.contains(":\\") && ["png", "jpg", "jpeg", "ico", "webp", "bmp"].contains(&ext.as_str()) {
        return image::load(key, 96).ok();
    }
    apps::icon(key, SIZE.load(Relaxed)).or_else(|| apps::sender_icon(key))
}
