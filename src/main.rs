mod api;
mod sidebar;
mod tabs;

use gpui::{App, AppContext, Application, WindowOptions};
use crate::sidebar::SidebarApp;

fn main() {
    Application::new().run(|cx: &mut App| {
        cx.open_window(
            WindowOptions {
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("Cổng thông tin UIT".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |_, cx| cx.new(|_| SidebarApp::default()),
        )
        .unwrap();
    });
}