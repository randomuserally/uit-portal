use std::path::PathBuf;

use gpui::{IntoElement, div, img, prelude::*, px, rgb, rgba};

const PANEL_COLOR: u32 = 0x0f1420;
const PANEL_BORDER: u32 = 0x0d3d52;

// scrollable dashboard page

pub fn dashboard(narrow: bool, student_name: &str) -> impl IntoElement {
    div()
        .id("dashboard-scroll")
        .w_full()
        .flex()
        .flex_col()
        .gap(px(18.0))
        .font_family("Be Vietnam Pro")
        .text_color(rgb(0xffffff))
        .child(
            div()
                .flex()
                .when(narrow, |this| this.flex_col().items_start().gap(px(18.0)))
                .when(!narrow, |this| this.items_center().justify_between())
                .p(px(if narrow { 18.0 } else { 26.0 }))
                .bg(rgb(PANEL_COLOR))
                .border_1()
                .border_color(rgb(PANEL_BORDER))
                .rounded(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(if narrow { 18.0 } else { 28.0 }))
                        .when(narrow, |this| this.w_full())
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
                            div().flex_1().flex().flex_col().child(
                                div()
                                    .child(
                                        div()
                                            .text_size(px(16.0))
                                            .font_weight(gpui::FontWeight::NORMAL)
                                            .text_color(rgba(0xffffffa3))
                                            .child("XIN CHÀO,"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(25.0))
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .child(student_name.to_owned()),
                                    )
                                    .child(div().text_size(px(15.0)).child("36366767 - Khoa Kỹ thuật Máy tinh - KTMT2036.67")),
                            ),
                        ),
                )
                .child(
                    div()
                        .text_size(px(16.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .when(narrow, |this| this.w_full().h(px(90.0)))
                        .when(!narrow, |this| this.w(px(265.0)).h(px(115.0)))
                        .flex()
                        .flex_col()
                        .justify_center()
                        .text_right()
                        .child(div().border_color(rgb(PANEL_BORDER)).child("Đang học"))
                        .child(div().border_color(rgb(PANEL_BORDER)).child("KTMT"))
                        .child(div().border_color(rgb(PANEL_BORDER)).child("2026 - 2027")),
                ),
        )
        .child(
            div()
                .grid()
                .grid_cols(if narrow { 2 } else { 4 })
                .gap(px(12.0))
                .text_color(rgba(0xffffffa3))
                .text_size(px(12.0))
                .child(
                    div()
                        .p(px(26.0))
                        .bg(rgb(PANEL_COLOR))
                        .flex()
                        .flex_col()
                        .border_1()
                        .border_color(rgb(PANEL_BORDER))
                        .rounded(px(8.0))
                        .child("GPA TÍCH LŨY")
                        .child(
                            div()
                                .text_size(px(30.0))
                                .text_color(rgb(0xffffff))
                                .font_weight(gpui::FontWeight::BOLD)
                                .child("3.67"),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(rgba(0xffffffa3))
                                .font_weight(gpui::FontWeight::NORMAL)
                                .child("Xếp loại: Cao Bằng"),
                        ),
                )
                .child(
                    div()
                        .p(px(26.0))
                        .bg(rgb(PANEL_COLOR))
                        .border_1()
                        .border_color(rgb(PANEL_BORDER))
                        .rounded(px(8.0))
                        .child("SỐ TÍN CHỈ TÍCH LŨY")
                        .child(
                            div()
                                .text_size(px(30.0))
                                .text_color(rgb(0xffffff))
                                .font_weight(gpui::FontWeight::BOLD)
                                .child("12 / 999"),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(rgba(0xffffffa3))
                                .font_weight(gpui::FontWeight::NORMAL)
                                .child("Đạt: 1.2% tín chỉ tốt nghiệp"),
                        ),
                )
                .child(
                    div()
                        .p(px(26.0))
                        .bg(rgb(PANEL_COLOR))
                        .border_1()
                        .border_color(rgb(PANEL_BORDER))
                        .rounded(px(8.0))
                        .child("ĐIỂM RÈN LUYỆN")
                        .child(
                            div()
                                .text_size(px(30.0))
                                .text_color(rgba(0xffffffa3))
                                .font_weight(gpui::FontWeight::BOLD)
                                .child("Chưa có dữ liệu"),
                        )
                )
                .child(
                    div()
                        .p(px(26.0))
                        .bg(rgb(PANEL_COLOR))
                        .border_1()
                        .border_color(rgb(PANEL_BORDER))
                        .rounded(px(8.0))
                        .child("GPA HỌC KỲ TRƯỚC")
                        .child(
                            div()
                                .text_size(px(30.0))
                                .text_color(rgba(0xffffffa3))
                                .font_weight(gpui::FontWeight::BOLD)
                                .child("-4.0"),
                        ),
                )
                .child(
                    div()
                        .col_span_full()
                        .border_1()
                        .border_color(rgb(PANEL_BORDER))
                        .rounded(px(8.0))
                        .p(px(26.0))
                        .text_color(rgb(0xffffff))
                        .text_size(px(18.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .child("Thông báo từ nhà trường")
                        .child(
                            div()
                                .text_size(px(14.0))
                                .mt(px(12.0))
                                .text_color(rgb(0xffffff))
                                .font_weight(gpui::FontWeight::NORMAL)
                                .child("Chúc mừng bạn đã hoàn thành 12 tín chỉ đầu tiên! Hãy tiếp tục cố gắng để đạt được mục tiêu tốt nghiệp."),
                        ),
                ),
        )
        .child(
            div()
                .grid()
                .grid_cols(if narrow { 1 } else { 6 })
                .gap(px(12.0))
                .text_color(rgba(0xffffff))
                .text_size(px(12.0))
                .child(
                    div()
                        .col_span(4)
                        .when(narrow, |this| this.col_span_full())
                        .p(px(26.0))
                        .bg(rgb(PANEL_COLOR))
                        .text_size(px(16.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .border_1()
                        .border_color(rgb(PANEL_BORDER))
                        .rounded(px(8.0))
                        .text_color(rgb(0xffffff))
                        .child("Thời khóa biểu")
                        .child(
                            div()
                                .text_size(px(14.0))
                                .text_color(rgba(0xffffffa3))
                                .font_weight(gpui::FontWeight::NORMAL)
                                .child("Không có lịch học ngày hôm nay, chúc bạn nghỉ ngơi thật tốt!"),
                        ),
                )
                .child(
                    div()
                        .col_span(2)
                        .when(narrow, |this| this.col_span_full())
                        .p(px(26.0))
                        .bg(rgb(PANEL_COLOR))
                        .border_1()
                        .border_color(rgb(PANEL_BORDER))
                        .rounded(px(8.0))
                        .text_color(rgb(0xffffff))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_size(px(16.0))
                        .child("Cố vấn học tập")
                        .child(
                            div()
                                .text_size(px(14.0))
                                .text_color(rgba(0xffffffa3))
                                .font_weight(gpui::FontWeight::NORMAL)
                                .child("Chưa có dữ liệu"),
                        ),
                ),
            )
}
