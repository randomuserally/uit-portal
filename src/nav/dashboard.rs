use gpui::{Image, IntoElement, ObjectFit, div, img, prelude::*, px, relative, rgb, rgba};
use std::sync::Arc;

use crate::api::auth::DashboardStats;

const PANEL_COLOR: u32 = 0x0f1420;
const PANEL_BORDER: u32 = 0x0d3d52;

// scrollable dashboard page

pub fn dashboard(
    narrow: bool,
    student_name: &str,
    student_id: &str,
    major: &str,
    student_class: &str,
    student_photo: Option<Arc<Image>>,
    stats: &DashboardStats,
) -> impl IntoElement {
    let profile_photo = student_photo.map_or_else(
        || {
            div()
                .size_full()
                .rounded(px(50.0))
                .bg(rgb(PANEL_COLOR))
                .into_any_element()
        },
        |photo| {
            img(photo)
                .size_full()
                .object_fit(ObjectFit::Cover)
                .rounded(px(50.0))
                .into_any_element()
        },
    );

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
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(50.0))
                                .overflow_hidden()
                                .border_1()
                                .border_color(rgb(PANEL_BORDER))
                                .text_size(px(20.0))
                                .font_weight(gpui::FontWeight::BOLD)
                                .child(profile_photo),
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
                                    .child(
                                        div().text_size(px(15.0)).child(format!(
                                            "{} - {} - {}",
                                            student_id, major, student_class
                                        )),
                                    ),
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
                        .text_right(),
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
                                .child(
                                    stats
                                        .cumulative_gpa
                                        .clone()
                                        .unwrap_or_else(|| "Chưa có dữ liệu".to_owned()),
                                ),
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
                                .child(
                                    stats
                                        .accumulated_credits
                                        .clone()
                                        .unwrap_or_else(|| "Chưa có dữ liệu".to_owned()),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(rgba(0xffffffa3))
                                .font_weight(gpui::FontWeight::NORMAL)
                                .child(
                                    stats
                                        .credits_progress
                                        .clone()
                                        .unwrap_or_default(),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(rgba(0xffffffa3))
                                .font_weight(gpui::FontWeight::NORMAL)
                                .child(stats.credits_details.clone().unwrap_or_default()),
                        )
                        .child(
                            div()
                                .mt(px(4.0))
                                .w_full()
                                .h(px(6.0))
                                .rounded(px(3.0))
                                .bg(rgb(0x253041))
                                .overflow_hidden()
                                .child(
                                    div()
                                        .w(relative(
                                            stats.credits_completion_percent.unwrap_or(0.0) / 100.0,
                                        ))
                                        .h_full()
                                        .rounded(px(3.0))
                                        .bg(rgb(0x3b82f6)),
                                ),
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
                                .child(
                                    stats
                                        .conduct_score
                                        .clone()
                                        .unwrap_or_else(|| "Chưa có dữ liệu".to_owned()),
                                ),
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
                                .child(stats.previous_semester_gpa.clone().unwrap_or_else(|| {
                                    "Chưa có dữ liệu".to_owned()
                                })),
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
