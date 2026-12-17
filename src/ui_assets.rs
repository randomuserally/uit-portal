use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{AnyElement, Image, ImageFormat, ObjectFit, div, img, prelude::*, px, rgb, svg};
use lucide_static_svg::Icon;

use crate::ui_config::{IconSource, resolve_cached_asset};

pub const CURATED_ICONS: &[(&str, &str)] = &[
    ("layout-dashboard", "Dashboard"),
    ("house", "Home"),
    ("sparkles", "Sparkles"),
    ("star", "Star"),
    ("heart", "Heart"),
    ("flame", "Flame"),
    ("book-open", "Book"),
    ("graduation-cap", "Grad"),
    ("calendar-days", "Calendar"),
    ("award", "Award"),
    ("wifi", "Wi-Fi"),
    ("wallet", "Wallet"),
    ("code", "Code"),
    ("terminal", "Terminal"),
    ("rocket", "Rocket"),
    ("compass", "Compass"),
    ("folder", "Folder"),
    ("bookmark", "Bookmark"),
    ("bell", "Bell"),
    ("circle-user-round", "User"),
    ("shield", "Shield"),
    ("zap", "Zap"),
    ("palette", "Palette"),
    ("image", "Image"),
    ("music", "Music"),
    ("coffee", "Coffee"),
    ("gamepad-2", "Game"),
    ("pin", "Pin"),
    ("file-text", "File"),
    ("sun", "Sun"),
    ("moon", "Moon"),
    ("settings", "Gear"),
];

pub fn is_valid_builtin_icon(name: &str) -> bool {
    Icon::all().iter().any(|icon| icon.name() == name)
}

#[derive(Default)]
pub struct AssetImageCache {
    icons: HashMap<PathBuf, Option<Arc<Image>>>,
    media: HashMap<PathBuf, Option<Arc<Image>>>,
    backgrounds: HashMap<(PathBuf, u8), Option<Arc<Image>>>,
}

impl AssetImageCache {
    pub fn get_icon(&mut self, stored_path: &Path) -> Option<Arc<Image>> {
        if let Some(cached) = self.icons.get(stored_path) {
            return cached.clone();
        }
        let loaded = load_icon_image_from_disk(stored_path);
        self.icons.insert(stored_path.to_path_buf(), loaded.clone());
        loaded
    }

    pub fn get_media(&mut self, stored_path: &Path) -> Option<Arc<Image>> {
        if stored_path.as_os_str().is_empty() {
            return None;
        }
        if let Some(cached) = self.media.get(stored_path) {
            return cached.clone();
        }
        let loaded = load_media_image_from_disk(stored_path);
        if self.media.len() > 32 {
            self.media.clear();
        }
        self.media.insert(stored_path.to_path_buf(), loaded.clone());
        loaded
    }

    pub fn invalidate_media(&mut self, stored_path: &Path) {
        self.media.remove(stored_path);
    }

    pub fn get_cached_background(&self, stored_path: &Path, blur_bucket: u8) -> Option<Arc<Image>> {
        self.backgrounds
            .get(&(stored_path.to_path_buf(), blur_bucket))
            .and_then(|opt| opt.clone())
    }

    pub fn has_background_entry(&self, stored_path: &Path, blur_bucket: u8) -> bool {
        self.backgrounds
            .contains_key(&(stored_path.to_path_buf(), blur_bucket))
    }

    pub fn insert_background(
        &mut self,
        stored_path: PathBuf,
        blur_bucket: u8,
        image: Option<Arc<Image>>,
    ) {
        // Keep cache bounded so sliding blur doesn't hold too many full-size textures.
        if self.backgrounds.len() > 16 {
            self.backgrounds.clear();
        }
        self.backgrounds.insert((stored_path, blur_bucket), image);
    }

    pub fn invalidate_icon(&mut self, stored_path: &Path) {
        self.icons.remove(stored_path);
    }

    pub fn clear(&mut self) {
        self.icons.clear();
        self.media.clear();
        self.backgrounds.clear();
    }
}

pub fn blur_intensity_to_bucket(blur_intensity: f32) -> u8 {
    (blur_intensity.clamp(0.0, 1.0) * 10.0).round() as u8
}

/// Loads and validates a background image (optionally applying a fast Gaussian blur for `blur_bucket > 0`).
/// Never panics on missing or corrupted files; logs a warning and returns `None`.
pub fn decode_background_image(stored_path: &Path, blur_bucket: u8) -> Option<Arc<Image>> {
    let resolved = resolve_cached_asset(stored_path)?;
    let bytes = match std::fs::read(&resolved) {
        Ok(b) if !b.is_empty() => b,
        Ok(_) => {
            eprintln!(
                "UIT-P Client: cached background asset is empty: `{}`",
                resolved.display()
            );
            return None;
        }
        Err(error) => {
            eprintln!(
                "UIT-P Client: failed to read cached background `{}`: {error}",
                resolved.display()
            );
            return None;
        }
    };

    let decoded = match image::load_from_memory(&bytes) {
        Ok(img) => img,
        Err(error) => {
            eprintln!(
                "UIT-P Client: corrupted background image `{}`: {error}",
                resolved.display()
            );
            return None;
        }
    };

    let processed = if blur_bucket > 0 {
        // Downscale before blurring for fast real-time quality & low memory footprint.
        let scaled = if decoded.width() > 720 || decoded.height() > 720 {
            decoded.thumbnail(720, 720)
        } else {
            decoded
        };
        let rgba = scaled.into_rgba8();
        let sigma = blur_bucket as f32 * 2.4;
        let blurred = image::imageops::fast_blur(&rgba, sigma);
        image::DynamicImage::ImageRgba8(blurred)
    } else if decoded.width() > 1920 || decoded.height() > 1920 {
        decoded.thumbnail(1920, 1920)
    } else {
        decoded
    };

    let mut png_bytes = Cursor::new(Vec::new());
    if let Err(error) = processed.write_to(&mut png_bytes, image::ImageFormat::Png) {
        eprintln!(
            "UIT-P Client: failed to encode background image `{}`: {error}",
            resolved.display()
        );
        return None;
    }

    Some(Arc::new(Image::from_bytes(
        ImageFormat::Png,
        png_bytes.into_inner(),
    )))
}

fn load_media_image_from_disk(stored_path: &Path) -> Option<Arc<Image>> {
    let resolved = resolve_cached_asset(stored_path)?;
    let bytes = match std::fs::read(&resolved) {
        Ok(b) if !b.is_empty() => b,
        Ok(_) => {
            eprintln!(
                "UIT-P Client: cached media asset is empty: `{}`",
                resolved.display()
            );
            return None;
        }
        Err(error) => {
            eprintln!(
                "UIT-P Client: failed to read cached media `{}`: {error}",
                resolved.display()
            );
            return None;
        }
    };

    let ext = resolved
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();

    if ext == "svg" {
        return match std::str::from_utf8(&bytes) {
            Ok(text) if text.contains("<svg") => {
                Some(Arc::new(Image::from_bytes(ImageFormat::Svg, bytes)))
            }
            _ => {
                eprintln!(
                    "UIT-P Client: invalid SVG media asset `{}`",
                    resolved.display()
                );
                None
            }
        };
    }

    // Validate raster/GIF integrity before passing bytes to GPUI.
    let decoded = match image::load_from_memory(&bytes) {
        Ok(img) => img,
        Err(error) => {
            eprintln!(
                "UIT-P Client: corrupted media image `{}`: {error}",
                resolved.display()
            );
            return None;
        }
    };

    if ext == "gif" {
        return Some(Arc::new(Image::from_bytes(ImageFormat::Gif, bytes)));
    }

    let capped = if decoded.width() > 1600 || decoded.height() > 1600 {
        decoded.thumbnail(1600, 1600)
    } else {
        decoded
    };
    let mut png_bytes = Cursor::new(Vec::new());
    if let Err(error) = capped.write_to(&mut png_bytes, image::ImageFormat::Png) {
        eprintln!(
            "UIT-P Client: failed to encode media image `{}`: {error}",
            resolved.display()
        );
        return None;
    }

    Some(Arc::new(Image::from_bytes(
        ImageFormat::Png,
        png_bytes.into_inner(),
    )))
}

fn load_icon_image_from_disk(stored_path: &Path) -> Option<Arc<Image>> {
    let resolved = resolve_cached_asset(stored_path)?;
    let bytes = match std::fs::read(&resolved) {
        Ok(b) if !b.is_empty() => b,
        Ok(_) => {
            eprintln!(
                "UIT-P Client: cached icon asset is empty: `{}`",
                resolved.display()
            );
            return None;
        }
        Err(error) => {
            eprintln!(
                "UIT-P Client: failed to read cached icon `{}`: {error}",
                resolved.display()
            );
            return None;
        }
    };

    let is_svg = resolved
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("svg"));

    if is_svg {
        match std::str::from_utf8(&bytes) {
            Ok(text) if text.contains("<svg") => {
                return Some(Arc::new(Image::from_bytes(ImageFormat::Svg, bytes)));
            }
            _ => {
                eprintln!(
                    "UIT-P Client: invalid SVG icon asset `{}`",
                    resolved.display()
                );
                return None;
            }
        }
    }

    let decoded = match image::load_from_memory(&bytes) {
        Ok(img) => img.into_rgba8(),
        Err(error) => {
            eprintln!(
                "UIT-P Client: corrupted icon image `{}`: {error}",
                resolved.display()
            );
            return None;
        }
    };

    // Center-crop to square and cap to 128x128 for crisp sidebar/card icons.
    let side = decoded.width().min(decoded.height()).max(1);
    let left = (decoded.width() - side) / 2;
    let top = (decoded.height() - side) / 2;
    let cropped = image::imageops::crop_imm(&decoded, left, top, side, side).to_image();
    let resized = if side > 128 {
        image::DynamicImage::ImageRgba8(cropped).thumbnail(128, 128)
    } else {
        image::DynamicImage::ImageRgba8(cropped)
    };

    let mut png_bytes = Cursor::new(Vec::new());
    if let Err(error) = resized.write_to(&mut png_bytes, image::ImageFormat::Png) {
        eprintln!(
            "UIT-P Client: failed to encode icon image `{}`: {error}",
            resolved.display()
        );
        return None;
    }

    Some(Arc::new(Image::from_bytes(
        ImageFormat::Png,
        png_bytes.into_inner(),
    )))
}

/// Renders either a Builtin Lucide icon or a cached CustomImage icon at `size_px`.
/// Falls back cleanly to `fallback_icon` if a custom image is missing/corrupted or a builtin name is unknown.
pub fn render_icon(
    source: &IconSource,
    fallback_icon: Icon,
    size_px: f32,
    tint_rgb: u32,
    cache: &mut AssetImageCache,
) -> AnyElement {
    match source {
        IconSource::Builtin(name) => {
            let valid_name = if is_valid_builtin_icon(name) {
                name.as_str()
            } else {
                eprintln!(
                    "UIT-P Client: unknown builtin icon `{name}`, falling back to `{}`",
                    fallback_icon.name()
                );
                fallback_icon.name()
            };
            svg()
                .path(format!("lucide-icons/{valid_name}-themed.svg"))
                .text_color(rgb(tint_rgb))
                .w(px(size_px))
                .h(px(size_px))
                .flex_shrink_0()
                .into_any_element()
        }
        IconSource::CustomImage(path) => {
            if let Some(image) = cache.get_icon(path) {
                div()
                    .w(px(size_px))
                    .h(px(size_px))
                    .flex_shrink_0()
                    .rounded(px((size_px * 0.22).clamp(2.0, 6.0)))
                    .overflow_hidden()
                    .child(img(image).size_full().object_fit(ObjectFit::Cover))
                    .into_any_element()
            } else {
                svg()
                    .path(format!("lucide-icons/{}-themed.svg", fallback_icon.name()))
                    .text_color(rgb(tint_rgb))
                    .w(px(size_px))
                    .h(px(size_px))
                    .flex_shrink_0()
                    .into_any_element()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("uit-client-assets-{label}-{nonce}"))
    }

    #[test]
    fn decodes_valid_png_and_rejects_corrupted_files_without_panicking() {
        let dir = temp_dir("decode");
        std::fs::create_dir_all(&dir).unwrap();

        let img_path = dir.join("valid.png");
        let sample = RgbaImage::from_pixel(32, 20, Rgba([40, 120, 220, 255]));
        sample.save(&img_path).unwrap();

        assert!(load_icon_image_from_disk(&img_path).is_some());
        assert!(load_media_image_from_disk(&img_path).is_some());
        assert!(decode_background_image(&img_path, 0).is_some());
        assert!(decode_background_image(&img_path, 4).is_some());

        let corrupt_path = dir.join("corrupt.png");
        std::fs::write(&corrupt_path, b"not a valid image").unwrap();
        assert!(load_icon_image_from_disk(&corrupt_path).is_none());
        assert!(load_media_image_from_disk(&corrupt_path).is_none());
        assert!(decode_background_image(&corrupt_path, 0).is_none());

        let missing_path = dir.join("missing.png");
        assert!(load_icon_image_from_disk(&missing_path).is_none());
        assert!(load_media_image_from_disk(&missing_path).is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn validates_svg_icons_safely() {
        let dir = temp_dir("svg");
        std::fs::create_dir_all(&dir).unwrap();

        let valid_svg = dir.join("ok.svg");
        std::fs::write(&valid_svg, b"<svg viewBox='0 0 24 24'></svg>").unwrap();
        assert!(load_icon_image_from_disk(&valid_svg).is_some());

        let bad_svg = dir.join("bad.svg");
        std::fs::write(&bad_svg, b"<html>not svg</html>").unwrap();
        assert!(load_icon_image_from_disk(&bad_svg).is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
