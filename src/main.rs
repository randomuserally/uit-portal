#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod components;
mod custom_dashboard;
mod nav;
mod pin_menu;
mod portal_widgets;
mod settings_view;
mod sidebar;
mod tabs;
mod template_engine;
mod ui_assets;
mod ui_config;
mod user_settings;

use crate::sidebar::SidebarApp;
use anyhow::anyhow;
use gpui::{
    App, AppContext, Application, AssetSource, Bounds, Result, SharedString, WindowBounds,
    WindowOptions, px, size,
};
use lucide_static_svg::Icon;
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

        if let Some(icon_path) = path.strip_prefix("lucide-icons/") {
            let (icon_name, color_state) = icon_path
                .strip_suffix(".svg")
                .and_then(|path| path.rsplit_once('-'))
                .ok_or_else(|| anyhow!("invalid Lucide icon path \"{}\"", path))?;
            let icon = Icon::all()
                .iter()
                .find(|icon| icon.name() == icon_name)
                .ok_or_else(|| anyhow!("could not find Lucide icon \"{}\"", icon_name))?;
            let svg = match color_state {
                "active" => icon.svg_str().replace("currentColor", "#ffffff"),
                "idle" => icon.svg_str().replace("currentColor", "#e4f0f4"),
                "themed" => icon.svg_str().to_owned(),
                _ => {
                    return Err(anyhow!(
                        "invalid Lucide icon color state \"{}\"",
                        color_state
                    ));
                }
            };
            return Ok(Some(Cow::Owned(svg.into_bytes())));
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
    if std::env::args().any(|arg| arg == "--reset-ui") {
        match ui_config::reset_to_default() {
            Ok(_) => eprintln!("UIT-P Client: UI configuration reset to default (--reset-ui)."),
            Err(error) => eprintln!("UIT-P Client: failed to reset UI configuration: {error:#}"),
        }
    }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lucide_assets_use_the_active_and_idle_navigation_colors() {
        let active = Assets
            .load("lucide-icons/house-active.svg")
            .unwrap()
            .unwrap();
        let idle = Assets.load("lucide-icons/house-idle.svg").unwrap().unwrap();

        assert!(String::from_utf8_lossy(&active).contains("stroke=\"#ffffff\""));
        assert!(String::from_utf8_lossy(&idle).contains("stroke=\"#e4f0f4\""));
    }
}
