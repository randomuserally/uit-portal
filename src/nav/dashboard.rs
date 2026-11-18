use std::path::PathBuf;

use gpui::{IntoElement, div, img, prelude::*, px, rgb, rgba};

const PANEL_COLOR: u32 = 0x0c1322;
const PANEL_BORDER: u32 = 0x0d3d52;

pub fn dashboard() -> impl IntoElement {
    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(px(18.0))
        .font_family("Be Vietnam Pro")
        .text_color(rgb(0xffffff))
        .child("Trang chủ")
        .child(
            div()
                // .flex_1()
                .flex()
                // .flex_col()
                .p(px(26.0))
                .bg(rgb(PANEL_COLOR))
                .border_1()
                .border_color(rgb(PANEL_BORDER))
                .rounded(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(28.0))
                        .child(
                            div()
                                .w(px(100.0))
                                .h(px(100.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(50.0))
                                .border_1()
                                .border_color(rgb(PANEL_BORDER))
                                .text_size(px(20.0))
                                .font_weight(gpui::FontWeight::BOLD)
                                .child(
                                    img(PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                                        .join("assets")
                                        .join("img")
                                        .join("ptd.png"))
                                    .size_full()
                                    .rounded(px(50.0))
                                    .border_1()
                                    .border_color(rgb(PANEL_BORDER)),
                                ),
                        )
                        .child(
                            div()
                                .w(px(420.0))
                                .flex()
                                .flex_col()
                                .justify_center()
                                // .gap(px(8.0))
                                .border_1()
                                // .border_color(rgb(PANEL_BORDER))
                                .rounded(px(6.0))
                                .child(
                                    div()
                                        .text_size(px(25.0))
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .child("Phonk Thanh Dog"),
                                )
                                .child(div().text_size(px(16.0)).child("36366767")),
                        ),
                ),
        )
        .child(
            div()
                .grid()
                .grid_cols(4)
                .gap(px(12.0))
                .text_color(rgba(0xffffffa3))
                .text_size(px(12.0))
                .child(
                    div()
                        .p(px(26.0))
                        .bg(rgb(PANEL_COLOR))
                        .border_1()
                        .border_color(rgb(PANEL_BORDER))
                        .rounded(px(8.0))
                        .child("GPA TÍCH LŨY"),
                )
                .child(
                    div()
                        .p(px(26.0))
                        .bg(rgb(PANEL_COLOR))
                        .border_1()
                        .border_color(rgb(PANEL_BORDER))
                        .rounded(px(8.0))
                        .child("SỐ TÍN CHỈ TÍCH LŨY"),
                )
                .child(
                    div()
                        .p(px(26.0))
                        .bg(rgb(PANEL_COLOR))
                        .border_1()
                        .border_color(rgb(PANEL_BORDER))
                        .rounded(px(8.0))
                        .child("ĐIỂM RÈN LUYỆN"),
                )
                .child(
                    div()
                        .p(px(26.0))
                        .bg(rgb(PANEL_COLOR))
                        .border_1()
                        .border_color(rgb(PANEL_BORDER))
                        .rounded(px(8.0))
                        .child("GPA HỌC KỲ TRƯỚC"),
                ),
        )
}
