#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod components;
mod nav;
mod sidebar;
mod tabs;

use crate::sidebar::SidebarApp;
use anyhow::anyhow;
use gpui::{
    App, AppContext, Application, AssetSource, Bounds, Result, SharedString, WindowBounds,
    WindowOptions, px, size,
};
use rust_embed::RustEmbed;
use std::borrow::Cow;

#[derive(RustEmbed)]
#[folder = "assets"]
struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path.is_empty() {
            return Ok(None);
        }

        Self::get(path)
            .map(|f| Some(f.data))
            .ok_or_else(|| anyhow!("could not find asset at path \"{}\"", path))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(Self::iter()
            .filter_map(|p| p.starts_with(path).then(|| p.into()))
            .collect())
    }
}

fn main() {
    Application::new().with_assets(Assets).run(|cx: &mut App| {
        // Load fonts from the embedded Assets struct
        let font_paths = [
            "fonts/BeVietnamPro-Regular.ttf",
            "fonts/BeVietnamPro-Bold.ttf",
            "fonts/BeVietnamPro-Medium.ttf",
        ];

        let fonts: Vec<Cow<'static, [u8]>> = font_paths
            .iter()
            .map(|path| {
                Assets::get(path)
                    .unwrap_or_else(|| panic!("missing font: {}", path))
                    .data
            })
            .collect();

        cx.text_system()
            .add_fonts(fonts)
            .expect("failed to load fonts");

        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1150.0), px(700.0)),
                    cx,
                ))),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("UIT-P Client".into()),
                    appears_transparent: true,
                    ..Default::default()
                }),
                window_min_size: Some(size(px(880.0), px(480.0))),
                ..Default::default()
            },
            |_, cx| cx.new(SidebarApp::new),
        )
        .unwrap();
    });
}
