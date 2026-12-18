use gpui::{
    AnyElement, Image, IntoElement, ObjectFit, Svg, div, img, prelude::*, px, relative, rgb, rgba,
    svg,
};
use lucide_static_svg::Icon;
use std::sync::Arc;

use crate::api::auth::{
    AcademicAdvisor, DashboardStats, GpaTrendPoint, PendingService, SchoolAnnouncement,
};
use crate::nav::timetable::{LessonStatus, TodayLesson, TodayTimetableSummary};
use crate::pin_menu::pinnable;
use crate::ui_config::{PortalWidgetType, surface_rgba, theme_colors};

const PRIMARY_COLOR: u32 = 0x3b82f6;
const ACCENT_COLOR: u32 = 0x38bdf8;
const SUCCESS_COLOR: u32 = 0x22c55e;
const WARNING_COLOR: u32 = 0xf59e0b;

pub fn dashboard(
    narrow: bool,
    student_name: &str,
    student_id: &str,
    major: &str,
    student_class: &str,
    student_photo: Option<Arc<Image>>,
    stats: &DashboardStats,
    today_timetable: &TodayTimetableSummary,
) -> impl IntoElement {
    div()
        .id("dashboard-scroll")
        .w_full()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .font_family("Be Vietnam Pro")
        .text_color(rgb(theme_colors().text))
        .child(pinnable(
            header_card(
                narrow,
                student_name,
                student_id,
                major,
                student_class,
                student_photo,
            ),
            PortalWidgetType::StudentHeader,
            "Thẻ sinh viên",
        ))
        .child(stats_grid(narrow, stats))
        .when(!stats.announcements.is_empty(), |this| {
            this.child(pinnable(
                announcements_card(
                    stats.announcements_subtitle.as_deref(),
                    &stats.announcements,
                ),
                PortalWidgetType::SchoolAnnouncements,
                "Thông báo từ nhà trường",
            ))
        })
        .child(
            div()
                .grid()
                .grid_cols(if narrow { 1 } else { 3 })
                .gap(px(16.0))
                .child(
                    div()
                        .when(!narrow, |this| this.col_span(2))
                        .flex()
                        .flex_col()
                        .gap(px(16.0))
                        .child(pinnable(
                            today_timetable_card(narrow, today_timetable),
                            PortalWidgetType::TodayTimetable,
                            "Thời khóa biểu hôm nay",
                        ))
                        .child(pinnable(
                            pending_services_card(&stats.pending_services),
                            PortalWidgetType::PendingServices,
                            "Dịch vụ đang xử lý",
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(16.0))
                        .child(pinnable(
                            advisor_card(stats.advisor.as_ref()),
                            PortalWidgetType::AcademicAdvisor,
                            "Cố vấn học tập",
                        ))
                        .child(pinnable(
                            gpa_trend_card(&stats.gpa_trend),
                            PortalWidgetType::GpaTrend,
                            "Diễn biến GPA",
                        )),
                ),
        )
}

fn lucide_icon(icon: Icon, size: f32, color: u32) -> Svg {
    svg()
        .path(format!("lucide-icons/{}-active.svg", icon.name()))
        .w(px(size))
        .h(px(size))
        .text_color(rgb(color))
        .flex_shrink_0()
}

fn card_shell_opt(framed: bool) -> gpui::Div {
    let base = div().w_full().min_w(px(0.0));
    if framed {
        base.bg(rgba(surface_rgba(theme_colors().panel)))
            .border_1()
            .border_color(rgb(theme_colors().border))
            .rounded(px(12.0))
    } else {
        base
    }
}

fn card_header(icon: Icon, title: &str, subtitle: &str) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(lucide_icon(icon, 16.0, PRIMARY_COLOR))
                .child(
                    div()
                        .text_size(px(16.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(theme_colors().text))
                        .child(title.to_owned()),
                ),
        )
        .child(
            div()
                .text_size(px(13.0))
                .text_color(rgb(theme_colors().muted))
                .child(subtitle.to_owned()),
        )
}

pub(crate) fn header_card(
    narrow: bool,
    student_name: &str,
    student_id: &str,
    major: &str,
    student_class: &str,
    student_photo: Option<Arc<Image>>,
) -> AnyElement {
    header_card_with_frame(
        true,
        narrow,
        student_name,
        student_id,
        major,
        student_class,
        student_photo,
    )
}

pub(crate) fn header_card_with_frame(
    framed: bool,
    narrow: bool,
    student_name: &str,
    student_id: &str,
    major: &str,
    student_class: &str,
    student_photo: Option<Arc<Image>>,
) -> AnyElement {
    let initials = initials_from_name(student_name);
    let profile_photo = student_photo.map_or_else(
        || {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x3b82f626))
                .text_size(px(18.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(0x93c5fd))
                .child(initials)
                .into_any_element()
        },
        |photo| {
            img(photo)
                .size_full()
                .object_fit(ObjectFit::Cover)
                .rounded(px(999.0))
                .into_any_element()
        },
    );

    let details_parts: Vec<&str> = [student_id, student_class, major]
        .into_iter()
        .filter(|part| !part.trim().is_empty())
        .collect();

    card_shell_opt(framed)
        .when(framed, |d| d.p(px(if narrow { 20.0 } else { 24.0 })))
        .child(
            div()
                .flex()
                .items_start()
                .gap(px(16.0))
                .child(
                    div()
                        .w(px(56.0))
                        .h(px(56.0))
                        .flex_shrink_0()
                        .rounded(px(999.0))
                        .overflow_hidden()
                        .border_1()
                        .border_color(rgb(theme_colors().border))
                        .child(profile_photo),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(rgb(theme_colors().muted))
                                .child("XIN CHÀO,"),
                        )
                        .child(
                            div()
                                .text_size(px(if narrow { 24.0 } else { 28.0 }))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(theme_colors().text))
                                .child(student_name.to_owned()),
                        )
                        .when(!details_parts.is_empty(), |this| {
                            this.child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap(px(8.0))
                                    .text_size(px(14.0))
                                    .text_color(rgb(theme_colors().muted))
                                    .children(details_parts.into_iter().enumerate().map(
                                        |(index, part)| {
                                            let text = if index == 0 {
                                                part.to_owned()
                                            } else {
                                                format!("· {part}")
                                            };
                                            div()
                                                .when(index == 0, |el| el.text_color(rgb(theme_colors().text)))
                                                .child(text)
                                        },
                                    )),
                            )
                        }),
                ),
        )
        .into_any_element()
}

pub(crate) fn stat_cumulative_gpa_card(stats: &DashboardStats, framed: bool) -> AnyElement {
    stat_card(
        framed,
        "GPA TÍCH LŨY",
        stats.cumulative_gpa.as_deref(),
        Icon::TrendingUp,
        PRIMARY_COLOR,
        None,
        None,
        None,
    )
}

pub(crate) fn stat_accumulated_credits_card(stats: &DashboardStats, framed: bool) -> AnyElement {
    stat_card(
        framed,
        "SỐ TC TÍCH LŨY",
        stats.accumulated_credits.as_deref(),
        Icon::BookOpen,
        ACCENT_COLOR,
        stats.credits_progress.as_deref(),
        stats.credits_details.as_deref(),
        stats.credits_completion_percent,
    )
}

pub(crate) fn stat_conduct_score_card(stats: &DashboardStats, framed: bool) -> AnyElement {
    stat_card(
        framed,
        "ĐIỂM RÈN LUYỆN",
        stats.conduct_score.as_deref(),
        Icon::Award,
        SUCCESS_COLOR,
        None,
        None,
        None,
    )
}

pub(crate) fn stat_prev_semester_gpa_card(stats: &DashboardStats, framed: bool) -> AnyElement {
    stat_card(
        framed,
        "GPA HỌC KỲ TRƯỚC",
        stats.previous_semester_gpa.as_deref(),
        Icon::TrendingUp,
        WARNING_COLOR,
        None,
        None,
        None,
    )
}

fn stats_grid(narrow: bool, stats: &DashboardStats) -> AnyElement {
    div()
        .grid()
        .grid_cols(if narrow { 2 } else { 4 })
        .gap(px(16.0))
        .child(pinnable(
            stat_cumulative_gpa_card(stats, true),
            PortalWidgetType::StatCumulativeGpa,
            "GPA Tích lũy",
        ))
        .child(pinnable(
            stat_accumulated_credits_card(stats, true),
            PortalWidgetType::StatAccumulatedCredits,
            "Số TC Tích lũy",
        ))
        .child(pinnable(
            stat_conduct_score_card(stats, true),
            PortalWidgetType::StatConductScore,
            "Điểm rèn luyện",
        ))
        .child(pinnable(
            stat_prev_semester_gpa_card(stats, true),
            PortalWidgetType::StatPrevSemesterGpa,
            "GPA Học kỳ trước",
        ))
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn stat_card(
    framed: bool,
    label: &str,
    value: Option<&str>,
    icon: Icon,
    icon_tint: u32,
    subtitle: Option<&str>,
    details: Option<&str>,
    progress_percent: Option<f32>,
) -> AnyElement {
    let display_value = value.unwrap_or("Chưa có dữ liệu");
    let is_placeholder = display_value.eq_ignore_ascii_case("Chưa có dữ liệu");

    card_shell_opt(framed)
        .when(framed, |d| d.p(px(20.0)))
        .flex()
        .flex_col()
        .justify_between()
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(rgb(theme_colors().muted))
                                .child(label.to_owned()),
                        )
                        .child(
                            div()
                                .text_size(px(if is_placeholder { 17.0 } else { 24.0 }))
                                .font_weight(if is_placeholder {
                                    gpui::FontWeight::MEDIUM
                                } else {
                                    gpui::FontWeight::SEMIBOLD
                                })
                                .text_color(rgb(if is_placeholder { theme_colors().muted } else { theme_colors().text }))
                                .child(display_value.to_owned()),
                        ),
                )
                .child(
                    div()
                        .w(px(40.0))
                        .h(px(40.0))
                        .flex_shrink_0()
                        .rounded(px(8.0))
                        .bg(rgba((icon_tint << 8) | 0x1a))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(lucide_icon(icon, 20.0, icon_tint)),
                ),
        )
        .when(subtitle.is_some() || details.is_some(), |this| {
            this.child(
                div()
                    .w_full()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .when_some(subtitle, |el, text| {
                        el.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(rgb(theme_colors().muted))
                                .child(text.to_owned()),
                        )
                    })
                    .when_some(details, |el, text| {
                        el.child(
                            div()
                                .text_size(px(11.0))
                                .text_color(rgba((theme_colors().muted << 8) | 0xcc))
                                .child(text.to_owned()),
                        )
                    }),
            )
        })
        .when_some(progress_percent, |this, percent| {
            this.child(
                div()
                    .w_full()
                    .h(px(6.0))
                    .rounded(px(999.0))
                    .bg(rgb(theme_colors().track))
                    .overflow_hidden()
                    .child(
                        div()
                            .w(relative((percent / 100.0).clamp(0.0, 1.0)))
                            .h_full()
                            .rounded(px(999.0))
                            .bg(rgb(PRIMARY_COLOR)),
                    ),
            )
        })
        .into_any_element()
}

pub(crate) fn announcements_card(
    subtitle: Option<&str>,
    announcements: &[SchoolAnnouncement],
) -> AnyElement {
    announcements_card_with_frame(true, subtitle, announcements)
}

pub(crate) fn announcements_card_with_frame(
    framed: bool,
    subtitle: Option<&str>,
    announcements: &[SchoolAnnouncement],
) -> AnyElement {
    let subtitle_text = subtitle
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{} thông báo đang hiệu lực.", announcements.len()));

    card_shell_opt(framed)
        .when(framed, |d| d.p(px(16.0)))
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(card_header(
            Icon::Megaphone,
            "Thông báo từ nhà trường",
            &subtitle_text,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .children(announcements.iter().map(announcement_article)),
        )
        .into_any_element()
}

fn announcement_article(item: &SchoolAnnouncement) -> AnyElement {
    let (border_col, bg_col) = if item.is_warning {
        (rgba(0xf59e0b66), rgba(0xf59e0b1a))
    } else {
        (rgba(0x1e293bff), rgba(0x162033ff))
    };

    div()
        .rounded(px(8.0))
        .border_1()
        .border_color(border_col)
        .bg(bg_col)
        .p(px(12.0))
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .text_size(px(14.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(theme_colors().text))
                        .child(lucide_icon(
                            Icon::Pin,
                            13.0,
                            if item.is_warning {
                                WARNING_COLOR
                            } else {
                                theme_colors().muted
                            },
                        ))
                        .child(item.title.clone()),
                )
                .when_some(item.deadline.as_ref(), |this, deadline| {
                    this.child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(10.0))
                            .text_color(rgb(theme_colors().muted))
                            .child(deadline.to_uppercase()),
                    )
                }),
        )
        .when(!item.body.is_empty(), |this| {
            this.child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(theme_colors().muted))
                    .child(item.body.clone()),
            )
        })
        .into_any_element()
}

pub(crate) fn today_timetable_card(narrow: bool, summary: &TodayTimetableSummary) -> AnyElement {
    today_timetable_card_with_frame(true, narrow, summary)
}

pub(crate) fn today_timetable_card_with_frame(
    framed: bool,
    narrow: bool,
    summary: &TodayTimetableSummary,
) -> AnyElement {
    let badge_text = if summary.loading && !summary.loaded {
        "Đang tải...".to_owned()
    } else {
        format!("{} buổi", summary.lessons.len())
    };

    card_shell_opt(framed)
        .flex()
        .flex_col()
        .child(
            div()
                .when(framed, |d| d.p(px(16.0)))
                .when(!framed, |d| d.pb(px(12.0)))
                .flex()
                .items_start()
                .justify_between()
                .gap(px(12.0))
                .child(card_header(
                    Icon::CalendarDays,
                    "Thời khóa biểu hôm nay",
                    &summary.date_label,
                ))
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(4.0))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(rgb(theme_colors().border))
                        .bg(rgb(theme_colors().subtle))
                        .text_size(px(12.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(rgb(theme_colors().text))
                        .child(badge_text),
                ),
        )
        .child(
            div()
                .when(framed, |d| d.px(px(20.0)).pb(px(20.0)))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .when(summary.loading && !summary.loaded, |this| {
                    this.child(
                        div()
                            .text_size(px(13.0))
                            .text_color(rgb(theme_colors().muted))
                            .child("Đang tải thời khóa biểu hôm nay..."),
                    )
                })
                .when(
                    !summary.loading && !summary.loaded && summary.error.is_some(),
                    |this| {
                        this.child(
                            div().text_size(px(13.0)).text_color(rgb(0xfca5a5)).child(
                                summary
                                    .error
                                    .clone()
                                    .unwrap_or_else(|| "Không thể tải thời khóa biểu.".to_owned()),
                            ),
                        )
                    },
                )
                .when(summary.loaded && summary.lessons.is_empty(), |this| {
                    this.child(
                        div()
                            .text_size(px(13.0))
                            .text_color(rgb(theme_colors().muted))
                            .child("Không có lịch học ngày hôm nay, chúc bạn nghỉ ngơi thật tốt!"),
                    )
                })
                .children(
                    summary
                        .lessons
                        .iter()
                        .map(|lesson| today_lesson_row(narrow, lesson)),
                ),
        )
        .into_any_element()
}

fn today_lesson_row(narrow: bool, lesson: &TodayLesson) -> AnyElement {
    let (accent_color, row_bg, status_label, status_text_color) = match lesson.status {
        LessonStatus::InProgress => (WARNING_COLOR, rgba(0xf59e0b14), "Đang diễn ra", 0xfdba74),
        LessonStatus::Upcoming => (PRIMARY_COLOR, rgba(0x3b82f614), "Sắp diễn ra", 0x93c5fd),
        LessonStatus::Completed => (0x475569, rgba(0x1e293b44), "Đã kết thúc", theme_colors().muted),
    };

    div()
        .rounded(px(8.0))
        .border_l_4()
        .border_color(rgb(accent_color))
        .bg(row_bg)
        .px(px(16.0))
        .py(px(12.0))
        .flex()
        .when(narrow, |this| this.flex_col().gap(px(8.0)))
        .when(!narrow, |this| this.items_center().gap(px(16.0)))
        .child(
            div()
                .w(px(132.0))
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(rgb(theme_colors().text))
                        .child(lucide_icon(Icon::Clock, 13.0, theme_colors().muted))
                        .child(format!("{} – {}", lesson.start_time, lesson.end_time)),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(rgb(theme_colors().muted))
                        .child(lesson.period_range.clone()),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(rgb(theme_colors().text))
                                .child(lesson.subject_name.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(rgb(theme_colors().muted))
                                .child(format!("({})", lesson.class_code)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(10.0))
                        .text_size(px(12.0))
                        .text_color(rgb(theme_colors().muted))
                        .when_some(lesson.class_type.as_ref(), |this, kind| {
                            this.child(
                                div()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .bg(rgb(theme_colors().subtle))
                                    .text_size(px(10.0))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(rgb(theme_colors().text))
                                    .child(kind.to_uppercase()),
                            )
                        })
                        .when(!lesson.room.is_empty(), |this| {
                            this.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(lucide_icon(Icon::MapPin, 12.0, theme_colors().muted))
                                    .child(lesson.room.clone()),
                            )
                        })
                        .when(!lesson.instructor.is_empty(), |this| {
                            this.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(lucide_icon(Icon::UserRound, 12.0, theme_colors().muted))
                                    .child(lesson.instructor.clone()),
                            )
                        }),
                ),
        )
        .child(
            div()
                .flex_shrink_0()
                .px(px(8.0))
                .py(px(3.0))
                .rounded(px(6.0))
                .bg(rgb(theme_colors().subtle))
                .text_size(px(11.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(rgb(status_text_color))
                .child(status_label),
        )
        .into_any_element()
}

pub(crate) fn pending_services_card(services: &[PendingService]) -> AnyElement {
    pending_services_card_with_frame(true, services)
}

pub(crate) fn pending_services_card_with_frame(
    framed: bool,
    services: &[PendingService],
) -> AnyElement {
    card_shell_opt(framed)
        .flex()
        .flex_col()
        .child(
            div()
                .when(framed, |d| d.p(px(16.0)))
                .when(!framed, |d| d.pb(px(10.0)))
                .child(card_header(
                    Icon::Inbox,
                    "Dịch vụ đang xử lý",
                    "Các phiếu yêu cầu chưa hoàn tất.",
                )),
        )
        .child(
            div()
                .when(services.is_empty(), |this| {
                    this.px(px(20.0)).pb(px(20.0)).child(
                        div()
                            .text_size(px(13.0))
                            .text_color(rgb(theme_colors().muted))
                            .child("Không có phiếu yêu cầu nào đang xử lý."),
                    )
                })
                .children(services.iter().enumerate().map(|(index, service)| {
                    div()
                        .when(index > 0, |this| {
                            this.border_t_1().border_color(rgb(theme_colors().border))
                        })
                        .px(px(20.0))
                        .py(px(12.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(rgb(theme_colors().text))
                                        .child(service.title.clone()),
                                )
                                .when(!service.meta.is_empty(), |this| {
                                    this.child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(rgb(theme_colors().muted))
                                            .child(service.meta.clone()),
                                    )
                                }),
                        )
                        .when(!service.status.is_empty(), |this| {
                            this.child(
                                div()
                                    .flex_shrink_0()
                                    .px(px(8.0))
                                    .py(px(3.0))
                                    .rounded(px(6.0))
                                    .bg(rgb(theme_colors().subtle))
                                    .text_size(px(11.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgb(theme_colors().text))
                                    .child(service.status.clone()),
                            )
                        })
                })),
        )
        .into_any_element()
}

pub(crate) fn advisor_card(advisor: Option<&AcademicAdvisor>) -> AnyElement {
    advisor_card_with_frame(true, advisor)
}

pub(crate) fn advisor_card_with_frame(
    framed: bool,
    advisor: Option<&AcademicAdvisor>,
) -> AnyElement {
    card_shell_opt(framed)
        .when(framed, |d| d.p(px(16.0)))
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(card_header(
            Icon::UserCheck,
            "Cố vấn học tập",
            "Liên hệ khi cần hỗ trợ về học vụ.",
        ))
        .child(match advisor {
            Some(advisor) => div()
                .flex()
                .items_start()
                .gap(px(12.0))
                .child(
                    div()
                        .w(px(40.0))
                        .h(px(40.0))
                        .flex_shrink_0()
                        .rounded(px(999.0))
                        .bg(rgba(0x38bdf826))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(ACCENT_COLOR))
                        .child(advisor.initials.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(rgb(theme_colors().text))
                                .child(advisor.name.clone()),
                        )
                        .when_some(advisor.email.as_ref(), |this, email| {
                            this.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .text_size(px(13.0))
                                    .text_color(rgb(theme_colors().muted))
                                    .child(lucide_icon(Icon::Mail, 13.0, theme_colors().muted))
                                    .child(email.clone()),
                            )
                        })
                        .when_some(advisor.phone.as_ref(), |this, phone| {
                            this.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .text_size(px(13.0))
                                    .text_color(rgb(theme_colors().muted))
                                    .child(lucide_icon(Icon::Phone, 13.0, theme_colors().muted))
                                    .child(phone.clone()),
                            )
                        }),
                )
                .into_any_element(),
            None => div()
                .text_size(px(13.0))
                .text_color(rgb(theme_colors().muted))
                .child("Chưa có dữ liệu")
                .into_any_element(),
        })
        .into_any_element()
}

pub(crate) fn gpa_trend_card(points: &[GpaTrendPoint]) -> AnyElement {
    gpa_trend_card_with_frame(true, points)
}

pub(crate) fn gpa_trend_card_with_frame(framed: bool, points: &[GpaTrendPoint]) -> AnyElement {
    card_shell_opt(framed)
        .when(framed, |d| d.p(px(16.0)))
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(card_header(
            Icon::ChartLine,
            "Diễn biến GPA",
            "So sánh GPA học kỳ gần nhất.",
        ))
        .child(if points.is_empty() {
            div()
                .text_size(px(13.0))
                .text_color(rgb(theme_colors().muted))
                .child("Chưa có dữ liệu")
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .h(px(120.0))
                        .px(px(4.0))
                        .flex()
                        .items_end()
                        .gap(px(12.0))
                        .children(points.iter().map(|point| {
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(theme_colors().text))
                                        .child(point.value_text.clone()),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .h(px(point.height_px.clamp(4.0, 92.0)))
                                        .rounded_t(px(6.0))
                                        .bg(rgb(PRIMARY_COLOR)),
                                )
                        })),
                )
                .child(div().px(px(4.0)).flex().items_end().gap(px(12.0)).children(
                    points.iter().map(|point| {
                        div()
                            .flex_1()
                            .text_center()
                            .text_size(px(10.0))
                            .text_color(rgb(theme_colors().muted))
                            .child(point.label.to_uppercase())
                    }),
                ))
                .into_any_element()
        })
        .into_any_element()
}

fn initials_from_name(name: &str) -> String {
    let initials: String = name
        .split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(2)
        .collect();
    if initials.is_empty() {
        "SV".to_owned()
    } else {
        initials.to_uppercase()
    }
}
