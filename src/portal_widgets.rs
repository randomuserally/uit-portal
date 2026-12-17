use gpui::{
    AnyElement, Context, FontWeight, MouseButton, SharedString, div, prelude::*, px, relative, rgb,
    rgba, svg,
};

use crate::nav::dashboard as home_cards;
use crate::nav::nms as nms_cards;
use crate::sidebar::SidebarApp;
use crate::tabs::Tab;
use crate::template_engine::PortalDataSnapshot;
use crate::ui_config::{PortalWidgetType, ThemeConfig};

pub fn render_portal_widget(
    widget_id: &str,
    kind: PortalWidgetType,
    data: &PortalDataSnapshot,
    theme: &ThemeConfig,
    font_size: f32,
    cx: &mut Context<SidebarApp>,
) -> AnyElement {
    let inner = match kind {
        // Exact extracted cards from Trang chủ (borderless so there is no nested div-in-div)
        PortalWidgetType::StudentHeader => home_cards::header_card_with_frame(
            false,
            true,
            &data.student_name,
            &data.student_id,
            &data.major,
            &data.student_class,
            data.student_photo.clone(),
        ),
        PortalWidgetType::StatCumulativeGpa => {
            home_cards::stat_cumulative_gpa_card(&data.dashboard_stats, false)
        }
        PortalWidgetType::StatAccumulatedCredits => {
            home_cards::stat_accumulated_credits_card(&data.dashboard_stats, false)
        }
        PortalWidgetType::StatConductScore => {
            home_cards::stat_conduct_score_card(&data.dashboard_stats, false)
        }
        PortalWidgetType::StatPrevSemesterGpa => {
            home_cards::stat_prev_semester_gpa_card(&data.dashboard_stats, false)
        }
        PortalWidgetType::SchoolAnnouncements => {
            if data.dashboard_stats.announcements.is_empty() {
                empty_portal_message("Chưa có thông báo mới từ nhà trường.", theme, font_size)
            } else {
                home_cards::announcements_card_with_frame(
                    false,
                    data.dashboard_stats.announcements_subtitle.as_deref(),
                    &data.dashboard_stats.announcements,
                )
            }
        }
        PortalWidgetType::TodayTimetable => {
            home_cards::today_timetable_card_with_frame(false, true, &data.today_timetable)
        }
        PortalWidgetType::PendingServices => {
            home_cards::pending_services_card_with_frame(false, &data.dashboard_stats.pending_services)
        }
        PortalWidgetType::AcademicAdvisor => {
            home_cards::advisor_card_with_frame(false, data.dashboard_stats.advisor.as_ref())
        }
        PortalWidgetType::GpaTrend => {
            home_cards::gpa_trend_card_with_frame(false, &data.dashboard_stats.gpa_trend)
        }

        // Học vụ & Điểm
        PortalWidgetType::ScoreTable => {
            render_score_table_widget(widget_id, data, theme, font_size, cx)
        }
        PortalWidgetType::CtdtProgress => {
            render_ctdt_progress_widget(widget_id, data, theme, font_size, cx)
        }
        PortalWidgetType::ConductScore => {
            render_conduct_score_widget(widget_id, data, theme, font_size, cx)
        }
        PortalWidgetType::ExamSchedule => render_notice_filtered_widget(
            widget_id,
            data,
            theme,
            font_size,
            &["lịch thi", "thi ", "kiểm tra", "cuối kỳ", "giữa kỳ"],
            "Chưa có thông báo lịch thi mới.",
            Tab::LichThi,
            "Mở Lịch thi",
            cx,
        ),
        PortalWidgetType::Tuition => render_notice_filtered_widget(
            widget_id,
            data,
            theme,
            font_size,
            &["học phí", "thanh toán", "gia hạn", "nợ phí"],
            "Chưa có thông báo học phí mới.",
            Tab::HocPhi,
            "Mở Học phí",
            cx,
        ),

        // Exact extracted cards from Băng thông (NMS) (borderless)
        PortalWidgetType::BandwidthDaily => render_nms_extracted_card(
            widget_id,
            data,
            theme,
            font_size,
            |snap| nms_cards::render_daily_quota(&snap.quota, false).into_any_element(),
            cx,
        ),
        PortalWidgetType::Bandwidth => render_nms_extracted_card(
            widget_id,
            data,
            theme,
            font_size,
            |snap| nms_cards::render_month_quota(&snap.quota, false).into_any_element(),
            cx,
        ),
        PortalWidgetType::BandwidthStats => render_nms_extracted_card(
            widget_id,
            data,
            theme,
            font_size,
            |snap| nms_cards::render_usage_stats(&snap.quota, false).into_any_element(),
            cx,
        ),
        PortalWidgetType::BandwidthSessions => render_nms_extracted_card(
            widget_id,
            data,
            theme,
            font_size,
            |snap| nms_cards::render_sessions(&snap.sessions, false).into_any_element(),
            cx,
        ),
    };

    div()
        .id(SharedString::from(format!("portal-widget-scroll-{widget_id}")))
        .size_full()
        .overflow_y_scroll()
        .child(inner)
        .into_any_element()
}

fn empty_portal_message(message: &str, theme: &ThemeConfig, font_size: f32) -> AnyElement {
    div()
        .w_full()
        .py(px(16.0))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(font_size))
        .text_color(rgb(theme.text_secondary.as_u32()))
        .child(message.to_owned())
        .into_any_element()
}

fn action_pill(
    id: String,
    label: &'static str,
    theme: &ThemeConfig,
    on_press: impl Fn(&mut SidebarApp, &mut Context<SidebarApp>) + 'static,
    cx: &mut Context<SidebarApp>,
) -> AnyElement {
    let app_bg = theme.app_background.as_u32();
    let border = theme.border_color.as_u32();
    let text_secondary = theme.text_secondary.as_u32();
    let text_primary = theme.text_primary.as_u32();

    div()
        .id(SharedString::from(id))
        .px(px(8.0))
        .py(px(3.0))
        .rounded(px(5.0))
        .bg(rgb(app_bg))
        .border_1()
        .border_color(rgb(border))
        .text_size(px(11.0))
        .text_color(rgb(text_secondary))
        .cursor_pointer()
        .hover(move |s| s.text_color(rgb(text_primary)))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                on_press(this, cx);
            }),
        )
        .child(label)
        .into_any_element()
}

fn render_nms_extracted_card(
    widget_id: &str,
    data: &PortalDataSnapshot,
    theme: &ThemeConfig,
    font_size: f32,
    render_fn: impl FnOnce(&crate::api::nms::Snapshot) -> AnyElement,
    cx: &mut Context<SidebarApp>,
) -> AnyElement {
    let refresh = action_pill(
        format!("nms-ref-{widget_id}"),
        if data.nms_loading {
            "Đang tải..."
        } else {
            "Làm mới"
        },
        theme,
        |app, cx| {
            app.nms_page.update(cx, |p, cx| p.load_once(cx));
        },
        cx,
    );

    let Some(snapshot) = &data.nms else {
        return div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(font_size))
                            .text_color(rgb(theme.text_secondary.as_u32()))
                            .child(if data.nms_loading {
                                "Đang tải dữ liệu băng thông NMS..."
                            } else {
                                "Chưa có dữ liệu băng thông."
                            }),
                    )
                    .child(refresh),
            )
            .when_some(data.nms_error.clone(), |this, err| {
                this.child(
                    div()
                        .text_size(px(11.0))
                        .text_color(rgb(0xf87171))
                        .child(err),
                )
            })
            .into_any_element();
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(div().flex().justify_end().child(refresh))
        .child(render_fn(snapshot))
        .into_any_element()
}

fn render_score_table_widget(
    widget_id: &str,
    data: &PortalDataSnapshot,
    theme: &ThemeConfig,
    font_size: f32,
    cx: &mut Context<SidebarApp>,
) -> AnyElement {
    let text_primary = theme.text_primary.as_u32();
    let text_secondary = theme.text_secondary.as_u32();
    let accent = theme.primary_accent.as_u32();
    let border = theme.border_color.as_u32();

    let gpa_text = data
        .score_table
        .as_ref()
        .and_then(|r| r.by_semester.summary.gpa_accumulated)
        .map(|g| format!("{g:.2}"))
        .or_else(|| data.dashboard_stats.cumulative_gpa.clone())
        .unwrap_or_else(|| "--".to_owned());

    let credits_accum = data
        .score_table
        .as_ref()
        .map(|r| r.by_semester.summary.accumulated_credits)
        .filter(|&c| c > 0)
        .map(|c| c.to_string())
        .or_else(|| data.dashboard_stats.accumulated_credits.clone())
        .unwrap_or_else(|| "--".to_owned());

    let total_credits = data
        .score_table
        .as_ref()
        .map(|r| r.by_ctdt.statistics.total_program_credit)
        .filter(|&c| c > 0);

    let progress_pct = data.dashboard_stats.credits_completion_percent.or_else(|| {
        let r = data.score_table.as_ref()?;
        let total = r.by_ctdt.statistics.total_program_credit;
        if total > 0 {
            Some((r.by_semester.summary.accumulated_credits as f32 / total as f32) * 100.0)
        } else {
            None
        }
    });

    let prev_gpa = data
        .dashboard_stats
        .previous_semester_gpa
        .clone()
        .unwrap_or_else(|| "--".to_owned());

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px((font_size - 2.0).max(10.0)))
                                .text_color(rgb(text_secondary))
                                .child("GPA TÍCH LŨY"),
                        )
                        .child(
                            div()
                                .text_size(px((font_size * 1.9).clamp(18.0, 34.0)))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(text_primary))
                                .child(gpa_text),
                        ),
                )
                .child(action_pill(
                    format!("gpa-ref-{widget_id}"),
                    if data.score_loading {
                        "Đang tải..."
                    } else {
                        "Làm mới"
                    },
                    theme,
                    |app, cx| {
                        app.score_table_page.update(cx, |p, cx| p.reload(cx));
                    },
                    cx,
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .text_size(px((font_size - 1.0).max(10.0)))
                .child(
                    div()
                        .text_color(rgb(text_secondary))
                        .child(match total_credits {
                            Some(t) => format!("Tín chỉ: {credits_accum}/{t}"),
                            None => format!("Tín chỉ: {credits_accum}"),
                        }),
                )
                .child(
                    div()
                        .text_color(rgb(text_secondary))
                        .child(format!("HK trước: {prev_gpa}")),
                ),
        )
        .when_some(progress_pct, |this, pct| {
            this.child(
                div()
                    .w_full()
                    .h(px(6.0))
                    .rounded(px(999.0))
                    .bg(rgb(border))
                    .overflow_hidden()
                    .child(
                        div()
                            .h_full()
                            .w(relative((pct / 100.0).clamp(0.0, 1.0)))
                            .rounded(px(999.0))
                            .bg(rgb(accent)),
                    ),
            )
        })
        .when_some(data.score_error.clone(), |this, err| {
            this.child(
                div()
                    .text_size(px(11.0))
                    .text_color(rgb(0xf87171))
                    .child(err),
            )
        })
        .into_any_element()
}

fn render_ctdt_progress_widget(
    widget_id: &str,
    data: &PortalDataSnapshot,
    theme: &ThemeConfig,
    font_size: f32,
    cx: &mut Context<SidebarApp>,
) -> AnyElement {
    let text_primary = theme.text_primary.as_u32();
    let text_secondary = theme.text_secondary.as_u32();
    let accent = theme.primary_accent.as_u32();
    let border = theme.border_color.as_u32();

    let refresh = action_pill(
        format!("ctdt-ref-{widget_id}"),
        if data.score_loading {
            "Đang tải..."
        } else {
            "Làm mới"
        },
        theme,
        |app, cx| {
            app.score_table_page.update(cx, |p, cx| p.reload(cx));
        },
        cx,
    );

    let Some(report) = &data.score_table else {
        return div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(font_size))
                    .text_color(rgb(text_secondary))
                    .child(if data.score_loading {
                        "Đang tải tiến độ chương trình đào tạo..."
                    } else {
                        "Chưa có dữ liệu CTĐT."
                    }),
            )
            .child(refresh)
            .into_any_element();
    };

    let stats = &report.by_ctdt.statistics;
    let total = stats.total_program_credit.max(1);
    let pct = (stats.passed_credit as f32 / total as f32).clamp(0.0, 1.0);
    let fl_status = match &report.by_ctdt.foreign_language {
        Some(fl) if fl.passed => ("Ngoại ngữ: Đạt chuẩn", 0x22c55e_u32),
        Some(_) => ("Ngoại ngữ: Chưa đạt", 0xf59e0b_u32),
        None => ("Ngoại ngữ: Chưa cập nhật", text_secondary),
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px((font_size * 1.4).clamp(15.0, 26.0)))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(text_primary))
                        .child(format!(
                            "{} / {} TC ({:.0}%)",
                            stats.passed_credit,
                            stats.total_program_credit,
                            pct * 100.0
                        )),
                )
                .child(refresh),
        )
        .child(
            div()
                .w_full()
                .h(px(7.0))
                .rounded(px(999.0))
                .bg(rgb(border))
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(relative(pct))
                        .rounded(px(999.0))
                        .bg(rgb(accent)),
                ),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.0))
                .text_size(px((font_size - 1.5).max(10.0)))
                .text_color(rgb(text_secondary))
                .child(format!("Đã đạt: {} môn", stats.passed))
                .child(format!("· Đang học: {}", stats.in_progress))
                .child(format!("· Chưa học: {}", stats.not_learned))
                .child(format!("· Học lại: {}", stats.retake)),
        )
        .child(
            div()
                .text_size(px((font_size - 1.0).max(10.0)))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(fl_status.1))
                .child(fl_status.0),
        )
        .into_any_element()
}

fn render_conduct_score_widget(
    widget_id: &str,
    data: &PortalDataSnapshot,
    theme: &ThemeConfig,
    font_size: f32,
    cx: &mut Context<SidebarApp>,
) -> AnyElement {
    let text_primary = theme.text_primary.as_u32();
    let text_secondary = theme.text_secondary.as_u32();
    let border = theme.border_color.as_u32();

    let total_score = data
        .conduct_score
        .as_ref()
        .and_then(|c| c.total_score.clone())
        .or_else(|| data.dashboard_stats.conduct_score.clone())
        .unwrap_or_else(|| "--".to_owned());

    let board_name = data
        .conduct_score
        .as_ref()
        .map(|c| c.board_name.clone())
        .unwrap_or_else(|| "Điểm rèn luyện".to_owned());

    let mut container = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px((font_size - 2.0).max(10.0)))
                                .text_color(rgb(text_secondary))
                                .child(board_name),
                        )
                        .child(
                            div()
                                .text_size(px((font_size * 1.9).clamp(18.0, 34.0)))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(0x22c55e))
                                .child(total_score),
                        ),
                )
                .child(action_pill(
                    format!("drl-ref-{widget_id}"),
                    if data.conduct_loading {
                        "Đang tải..."
                    } else {
                        "Làm mới"
                    },
                    theme,
                    |app, cx| {
                        app.conduct_score_page.update(cx, |p, cx| p.load(cx));
                    },
                    cx,
                )),
        );

    if let Some(report) = &data.conduct_score {
        let rows = report.sections.iter().take(6).map(|sec| {
            div()
                .px(px(8.0))
                .py(px(5.0))
                .rounded(px(6.0))
                .bg(rgba(theme.app_background.with_alpha(0.55)))
                .border_1()
                .border_color(rgb(border))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px((font_size - 1.5).max(10.0)))
                        .text_color(rgb(text_primary))
                        .child(sec.title.clone()),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(px((font_size - 1.5).max(10.0)))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(text_secondary))
                        .child(sec.total.clone().unwrap_or_else(|| "--".to_owned())),
                )
        });
        container = container.child(div().flex().flex_col().gap(px(4.0)).children(rows));
    } else if let Some(err) = &data.conduct_error {
        container = container.child(
            div()
                .text_size(px(11.0))
                .text_color(rgb(0xf87171))
                .child(err.clone()),
        );
    }

    container.into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn render_notice_filtered_widget(
    widget_id: &str,
    data: &PortalDataSnapshot,
    theme: &ThemeConfig,
    font_size: f32,
    keywords: &[&str],
    empty_label: &str,
    target_tab: Tab,
    open_label: &'static str,
    cx: &mut Context<SidebarApp>,
) -> AnyElement {
    let text_primary = theme.text_primary.as_u32();
    let text_secondary = theme.text_secondary.as_u32();
    let border = theme.border_color.as_u32();

    let matching: Vec<_> = data
        .dashboard_stats
        .announcements
        .iter()
        .filter(|a| {
            let lower = format!("{} {}", a.title, a.body).to_lowercase();
            keywords.iter().any(|k| lower.contains(k))
        })
        .take(3)
        .collect();

    let open_btn = action_pill(
        format!("open-tab-{widget_id}"),
        open_label,
        theme,
        move |app, cx| {
            app.select_tab(target_tab, cx);
        },
        cx,
    );

    if matching.is_empty() {
        return div()
            .w_full()
            .py(px(16.0))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(10.0))
            .child(
                svg()
                    .path("lucide-icons/calendar-check-2-themed.svg")
                    .w(px(22.0))
                    .h(px(22.0))
                    .text_color(rgb(text_secondary)),
            )
            .child(
                div()
                    .text_size(px(font_size))
                    .text_color(rgb(text_secondary))
                    .child(empty_label.to_owned()),
            )
            .child(open_btn)
            .into_any_element();
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .children(matching.into_iter().map(|item| {
                    div()
                        .p(px(8.0))
                        .rounded(px(6.0))
                        .bg(rgba(theme.app_background.with_alpha(0.6)))
                        .border_1()
                        .border_color(rgb(border))
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(font_size))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(text_primary))
                                .child(item.title.clone()),
                        )
                        .when_some(item.deadline.clone(), |d, deadline| {
                            d.child(
                                div()
                                    .text_size(px((font_size - 2.0).max(10.0)))
                                    .text_color(rgb(0xf59e0b))
                                    .child(deadline),
                            )
                        })
                })),
        )
        .child(div().flex().justify_end().child(open_btn))
        .into_any_element()
}
