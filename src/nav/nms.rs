use std::time::Duration;

use anyhow::anyhow;
use gpui::{
    Context, IntoElement, MouseButton, Render, SharedString, Window, div, prelude::*, px, relative,
    rgb, rgba, svg,
};
use lucide_static_svg::Icon;

use crate::api::{auth, nms as nms_api};
use crate::pin_menu::pinnable;
use crate::ui_config::{PortalWidgetType, surface_rgba, theme_colors};

const REFRESH_INTERVAL: Duration = Duration::from_secs(60);

pub struct NmsPage {
    snapshot: Option<nms_api::Snapshot>,
    loading: bool,
    error: Option<String>,
    active: bool,
    request_id: u64,
    poll_generation: u64,
}

impl NmsPage {
    pub fn new(_: &mut Context<Self>) -> Self {
        Self {
            snapshot: None,
            loading: false,
            error: None,
            active: false,
            request_id: 0,
            poll_generation: 0,
        }
    }

    pub fn is_loading(&self) -> bool {
        self.loading
    }

    pub fn snapshot(&self) -> Option<&nms_api::Snapshot> {
        self.snapshot.as_ref()
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Fetches an NMS snapshot once on demand (e.g. for custom dashboard widgets) even when the
    /// Bandwidth tab itself is not active.
    pub fn load_once(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        self.loading = true;
        self.error = None;
        self.request_id = self.request_id.wrapping_add(1);
        let request_id = self.request_id;
        cx.notify();

        let receiver = auth::run_on_tokio(nms_api::fetch_snapshot());
        cx.spawn(async move |this, cx| {
            let result = match receiver {
                Ok(receiver) => match receiver.await {
                    Ok(result) => result,
                    Err(_) => Err(anyhow!("NMS network worker stopped unexpectedly")),
                },
                Err(error) => Err(error),
            };

            let _ = this.update(cx, |this, cx| {
                if this.request_id != request_id {
                    return;
                }
                this.loading = false;
                match result {
                    Ok(snapshot) => {
                        this.snapshot = Some(snapshot);
                        this.error = None;
                    }
                    Err(error) => this.error = Some(format!("{error:#}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn set_active(&mut self, active: bool, cx: &mut Context<Self>) {
        if self.active == active {
            return;
        }

        self.active = active;
        self.poll_generation = self.poll_generation.wrapping_add(1);
        let generation = self.poll_generation;
        if !active {
            self.request_id = self.request_id.wrapping_add(1);
            self.loading = false;
            cx.notify();
            return;
        }

        self.load(cx);
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(REFRESH_INTERVAL).await;

                let should_continue = this
                    .update(cx, |this, cx| {
                        if !this.active || this.poll_generation != generation {
                            return false;
                        }
                        this.load(cx);
                        true
                    })
                    .unwrap_or(false);
                if !should_continue {
                    break;
                }
            }
        })
        .detach();
    }

    pub fn load(&mut self, cx: &mut Context<Self>) {
        if self.loading || !self.active {
            return;
        }
        self.loading = true;
        self.error = None;
        self.request_id = self.request_id.wrapping_add(1);
        let request_id = self.request_id;
        cx.notify();

        let receiver = auth::run_on_tokio(nms_api::fetch_snapshot());
        cx.spawn(async move |this, cx| {
            let result = match receiver {
                Ok(receiver) => match receiver.await {
                    Ok(result) => result,
                    Err(_) => Err(anyhow!("NMS network worker stopped unexpectedly")),
                },
                Err(error) => Err(error),
            };

            let _ = this.update(cx, |this, cx| {
                if this.request_id != request_id || !this.active {
                    return;
                }
                this.loading = false;
                match result {
                    Ok(snapshot) => {
                        this.snapshot = Some(snapshot);
                        this.error = None;
                    }
                    Err(error) => this.error = Some(format!("{error:#}")),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for NmsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let snapshot = self.snapshot.clone();
        let error = self.error.clone();
        let loading = self.loading;
        let narrow = window.viewport_size().width < px(1000.0);

        div()
            .id("nms-page")
            .w_full()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap(px(14.0))
            .font_family("Be Vietnam Pro")
            .text_color(rgb(theme_colors().text))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .id("nms-refresh")
                            .w(px(42.0))
                            .h(px(42.0))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(rgb(theme_colors().panel))
                            .border_1()
                            .border_color(rgb(theme_colors().border))
                            .rounded(px(8.0))
                            .cursor_pointer()
                            .when(loading, |this| this.opacity(0.5))
                            .hover(|style| style.bg(rgb(theme_colors().hover)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| this.load(cx)),
                            )
                            .child(
                                svg()
                                    .path(format!(
                                        "lucide-icons/{}-idle.svg",
                                        Icon::RotateCw.name()
                                    ))
                                    .w(px(18.0))
                                    .h(px(18.0))
                                    .text_color(rgb(theme_colors().muted)),
                            ),
                    ),
            )
            .when(loading && snapshot.is_none(), |this| {
                this.child(message_card("Đang tải thông tin băng thông..."))
            })
            .when_some(error, |this, error| {
                this.child(
                    div()
                        .w_full()
                        .p(px(14.0))
                        .bg(rgb(theme_colors().tint(0xef4444).0))
                        .border_1()
                        .border_color(rgb(theme_colors().mix(0xef4444, 0.4)))
                        .rounded(px(8.0))
                        .text_size(px(12.0))
                        .text_color(rgb(theme_colors().tint(0xf87171).1))
                        .child(error),
                )
            })
            .when_some(snapshot, |this, snapshot| {
                this.child(
                    div()
                        .w_full()
                        .flex()
                        .gap(px(14.0))
                        .when(narrow, |this| this.flex_col())
                        .child(
                            div()
                                .min_w(px(0.0))
                                .when(!narrow, |this| this.flex_1())
                                .child(pinnable(
                                    render_daily_quota(&snapshot.quota, true),
                                    PortalWidgetType::BandwidthDaily,
                                    "Băng thông hôm nay (NMS)",
                                )),
                        )
                        .child(
                            div()
                                .min_w(px(0.0))
                                .when(!narrow, |this| this.flex_1())
                                .child(pinnable(
                                    render_month_quota(&snapshot.quota, true),
                                    PortalWidgetType::Bandwidth,
                                    "Băng thông tháng (NMS)",
                                )),
                        ),
                )
                .child(pinnable(
                    render_usage_stats(&snapshot.quota, true),
                    PortalWidgetType::BandwidthStats,
                    "Thống kê băng thông (NMS)",
                ))
                .child(pinnable(
                    render_sessions(&snapshot.sessions, true),
                    PortalWidgetType::BandwidthSessions,
                    "Phiên kết nối mạng (NMS)",
                ))
            })
            .when(
                !loading && self.snapshot.is_none() && self.error.is_none(),
                |this| {
                    this.child(message_card(
                        "Chưa có dữ liệu. Nhấn làm mới để tải thông tin.",
                    ))
                },
            )
    }
}

fn message_card(message: &'static str) -> impl IntoElement {
    div()
        .w_full()
        .p(px(18.0))
        .bg(rgb(theme_colors().panel))
        .border_1()
        .border_color(rgb(theme_colors().border))
        .rounded(px(8.0))
        .text_size(px(13.0))
        .text_color(rgb(theme_colors().muted))
        .child(message)
}

fn card_opt(framed: bool) -> gpui::Div {
    let base = div().w_full().min_w(px(0.0)).flex().flex_col().gap(px(12.0));
    if framed {
        base.p(px(18.0))
            .bg(rgba(surface_rgba(theme_colors().panel)))
            .border_1()
            .border_color(rgb(theme_colors().border))
            .rounded(px(10.0))
    } else {
        base
    }
}

// fn render_identity(quota: &nms_api::Quota) -> impl IntoElement {
//     card_opt(framed)
//         .child(
//             div()
//                 .text_size(px(12.0))
//                 .font_weight(gpui::FontWeight::BOLD)
//                 .text_color(rgb(0x7dd3fc))
//                 .child("THÔNG TIN TÀI KHOẢN"),
//         )
//         .child(
//             div()
//                 .flex()
//                 .flex_col()
//                 .gap(px(4.0))
//                 .child(
//                     div()
//                         .text_size(px(20.0))
//                         .font_weight(gpui::FontWeight::BOLD)
//                         .child(if quota.full_name.is_empty() {
//                             quota.username.clone()
//                         } else {
//                             quota.full_name.clone()
//                         }),
//                 )
//                 .child(
//                     div()
//                         .text_size(px(12.0))
//                         .text_color(rgb(theme_colors().muted))
//                         .child(format!(
//                             "{}  ·  {}  ·  {}",
//                             quota.username, quota.department, quota.email
//                         )),
//                 ),
//         )
//         .child(
//             div()
//                 .text_size(px(12.0))
//                 .text_color(rgb(theme_colors().muted))
//                 .child(format!(
//                     "Chu kỳ {}  ·  Cập nhật {}",
//                     display_or_dash(&quota.billing_month),
//                     display_or_dash(&quota.last_updated)
//                 )),
//         )
// }

pub(crate) fn render_daily_quota(quota: &nms_api::Quota, framed: bool) -> impl IntoElement {
    let daily = quota.daily.clone().unwrap_or_default();
    let percent = if daily.quota_gb > 0.0 {
        (daily.used_gb / daily.quota_gb * 100.0).clamp(0.0, 100.0)
    } else {
        daily.percent.clamp(0.0, 100.0)
    };
    let status_color = if daily.exceeded || quota.is_exceeded {
        0xf87171
    } else if percent >= daily.warn_percent && daily.warn_percent > 0.0 {
        0xfbbf24
    } else {
        0x34d399
    };
    let remaining = (daily.quota_gb - daily.used_gb).max(0.0);
    let limit = if daily.unlimited || quota.is_unlimited {
        "Không giới hạn".to_owned()
    } else {
        format!("{:.2} GB", daily.quota_gb)
    };
    let status = if daily.exceeded || quota.is_exceeded {
        "Đã vượt hạn mức".to_owned()
    } else if quota.status_text.is_empty() {
        "Bình thường".to_owned()
    } else {
        quota.status_text.clone()
    };
    let description = if daily.unlimited || quota.is_unlimited {
        "Tài khoản không bị giới hạn lưu lượng.".to_owned()
    } else if daily.exceeded {
        format!(
            "Đã dùng hết hạn mức ngày. Tốc độ giới hạn {} Kbps đến hết ngày.",
            daily.throttle_kbps
        )
    } else {
        format!(
            "Còn {:.2} GB tốc độ cao hôm nay. Hạn mức làm mới lúc 0 giờ mỗi ngày.",
            remaining
        )
    };

    card_opt(framed)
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
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(rgb(theme_colors().tint(0x60a5fa).1))
                                .child(format!(
                                    "HẠN MỨC HÔM NAY ({})",
                                    display_or_dash(&daily.day)
                                )),
                        )
                        .child(
                            div()
                                .mt(px(7.0))
                                .flex()
                                .items_baseline()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_size(px(34.0))
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .child(format!("{:.2}", daily.used_gb)),
                                )
                                .child(
                                    div()
                                        .text_size(px(16.0))
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(rgb(theme_colors().muted))
                                        .child(format!("/ {limit}")),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .px(px(11.0))
                        .py(px(6.0))
                        .rounded(px(16.0))
                        .bg(rgb(theme_colors().tint(0x34d399).0))
                        .border_1()
                        .border_color(rgb(status_color))
                        .text_size(px(11.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(rgb(status_color))
                        .child(status),
                ),
        )
        .child(
            div()
                .w_full()
                .h(px(11.0))
                .rounded(px(8.0))
                .bg(rgb(theme_colors().track))
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(relative((percent / 100.0) as f32))
                        .rounded(px(8.0))
                        .bg(rgb(status_color)),
                ),
        )
        .child(
            div()
                .w_full()
                .min_w(px(0.0))
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .text_size(px(12.0))
                .text_color(rgb(theme_colors().muted))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(180.0))
                        .child(format!("{description} ({percent:.1}%)")),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .child(format!("Cập nhật {}", display_or_dash(&daily.updated_at))),
                ),
        )
}

pub(crate) fn render_month_quota(quota: &nms_api::Quota, framed: bool) -> impl IntoElement {
    let percent = quota.percent_used.clamp(0.0, 100.0);
    let status_color = if quota.is_exceeded {
        0xf87171
    } else {
        0x34d399
    };
    let limit = if quota.is_unlimited {
        "Không giới hạn".to_owned()
    } else {
        display_or_dash(&quota.limit_display)
    };
    let remaining = if quota.is_unlimited {
        "Không giới hạn".to_owned()
    } else {
        format!("Còn {:.2} GB", quota.remaining_gb.max(0.0))
    };

    card_opt(framed)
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
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(rgb(theme_colors().tint(0x60a5fa).1))
                                .child(format!(
                                    "HẠN MỨC THÁNG ({})",
                                    display_or_dash(&quota.billing_month)
                                )),
                        )
                        .child(
                            div()
                                .mt(px(7.0))
                                .flex()
                                .items_baseline()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_size(px(30.0))
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .child(format!("{:.2}", quota.used_total_gb)),
                                )
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(rgb(theme_colors().muted))
                                        .child(format!("/ {limit}")),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .px(px(11.0))
                        .py(px(6.0))
                        .rounded(px(16.0))
                        .bg(rgb(theme_colors().tint(0x34d399).0))
                        .border_1()
                        .border_color(rgb(status_color))
                        .text_size(px(11.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(rgb(status_color))
                        .child(if quota.status_text.is_empty() {
                            "Chỉ thống kê".to_owned()
                        } else {
                            quota.status_text.clone()
                        }),
                ),
        )
        .child(
            div()
                .w_full()
                .h(px(9.0))
                .rounded(px(8.0))
                .bg(rgb(theme_colors().track))
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(relative((percent / 100.0) as f32))
                        .rounded(px(8.0))
                        .bg(rgb(status_color)),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(5.0))
                .text_size(px(11.0))
                .text_color(rgb(theme_colors().muted))
                .child(format!(
                    "{}  ·  Tải xuống {:.2} GB  ·  Tải lên {:.2} GB",
                    remaining, quota.used_download_gb, quota.used_upload_gb
                ))
                .child(if quota.bytes_exempted_gb > 0.0 {
                    format!(
                        "{:.2} GB lưu lượng nội bộ được miễn tính quota",
                        quota.bytes_exempted_gb
                    )
                } else {
                    quota.status_desc.clone()
                }),
        )
}

pub(crate) fn render_usage_stats(quota: &nms_api::Quota, framed: bool) -> impl IntoElement {
    let stats = quota.usage_stats.clone().unwrap_or_default();
    let max_value = stats.days.iter().map(|day| day.gb).fold(0.01_f64, f64::max);
    let chart_days = stats.days.iter().enumerate().map(|(index, day)| {
        let height = ((day.gb / max_value) * 70.0).max(3.0) as f32;
        let is_latest = index + 1 == stats.days.len();
        div()
            .flex_1()
            .min_w(px(20.0))
            .flex()
            .flex_col()
            .items_center()
            .justify_end()
            .gap(px(5.0))
            .child(
                div()
                    .text_size(px(9.0))
                    .text_color(rgb(theme_colors().muted))
                    .child(format!("{:.2}", day.gb)),
            )
            .child(
                div()
                    .w_full()
                    .h(px(height))
                    .rounded(px(4.0))
                    .bg(rgb(if is_latest { 0x0ea5e9 } else { 0x38bdf8 })),
            )
            .child(
                div()
                    .text_size(px(9.0))
                    .text_color(rgb(theme_colors().muted))
                    .child(day.day.clone()),
            )
            .into_any_element()
    });

    card_opt(framed)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .child("THỐNG KÊ LƯU LƯỢNG"),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(rgb(theme_colors().muted))
                        .child(display_or_dash(&quota.billing_month)),
                ),
        )
        .child(
            div()
                .flex()
                .gap(px(12.0))
                .child(stat_tile("Hôm nay", format!("{:.2} GB", stats.today_gb)))
                .child(stat_tile("Tháng này", format!("{:.2} GB", stats.month_gb))),
        )
        .when(!stats.days.is_empty(), |this| {
            this.child(
                div()
                    .w_full()
                    .h(px(125.0))
                    .flex()
                    .items_end()
                    .gap(px(5.0))
                    .px(px(2.0))
                    .children(chart_days),
            )
        })
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(5.0))
                .pt(px(9.0))
                .border_t_1()
                .border_color(rgb(theme_colors().border))
                .text_size(px(11.0))
                .text_color(rgb(theme_colors().muted))
                .child(format!(
                    "Trung bình ngày có dùng: {:.2} GB  ·  {} ngày",
                    stats.avg_gb, stats.active_days
                ))
                .child(format!(
                    "Cao nhất: {:.2} GB ({})",
                    stats.max_gb,
                    display_or_dash(&stats.max_day)
                ))
                .child(format!(
                    "Tháng trước ({}): {:.2} GB",
                    display_or_dash(&stats.prev_month_label),
                    stats.prev_month_gb
                )),
        )
}

fn stat_tile(label: &'static str, value: String) -> impl IntoElement {
    div()
        .flex_1()
        .min_w(px(0.0))
        .p(px(12.0))
        .bg(rgb(theme_colors().subtle))
        .rounded(px(7.0))
        .child(
            div()
                .text_size(px(11.0))
                .text_color(rgb(theme_colors().muted))
                .child(label),
        )
        .child(
            div()
                .mt(px(4.0))
                .text_size(px(20.0))
                .font_weight(gpui::FontWeight::BOLD)
                .child(value),
        )
}

pub(crate) fn render_sessions(
    sessions: &[nms_api::NetworkSession],
    framed: bool,
) -> impl IntoElement {
    let rows = sessions.iter().map(|session| {
        let status_color = if session.is_active { 0x34d399 } else { theme_colors().muted };
        let status_label = if session.is_active {
            "Đang Online"
        } else {
            "Đã ngắt"
        };
        div()
            .id(SharedString::from(format!(
                "nms-session-{}",
                session.radacctid
            )))
            .flex()
            .child(
                div()
                    .w(px(108.0))
                    .h(px(45.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .px(px(10.0))
                    .child(
                        div()
                            .px(px(8.0))
                            .py(px(3.0))
                            .rounded(px(12.0))
                            .bg(rgb(if session.is_active {
                                theme_colors().tint(0x34d399).0
                            } else {
                                theme_colors().border
                            }))
                            .text_size(px(10.0))
                            .text_color(rgb(status_color))
                            .child(status_label),
                    ),
            )
            .child(session_text_cell(session.client_ip.clone(), 130.0, false))
            .child(
                session_text_cell(session.client_mac.clone(), 155.0, false).text_color(rgb(theme_colors().muted)),
            )
            .child(session_text_cell(session.ap_ssid.clone(), 185.0, false))
            .child(
                session_text_cell(session.start_time.clone(), 165.0, false).text_color(rgb(theme_colors().muted)),
            )
            .child(session_text_cell(session.duration.clone(), 110.0, false))
            .child(
                div()
                    .w(px(200.0))
                    .h(px(45.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(8.0))
                    .px(px(10.0))
                    .text_size(px(11.0))
                    .child(
                        div()
                            .text_color(rgb(theme_colors().tint(0x34d399).1))
                            .child(format!("↓ {:.1} MB", session.download_mb)),
                    )
                    .child(div().text_color(rgb(theme_colors().muted)).child("|"))
                    .child(
                        div()
                            .text_color(rgb(theme_colors().muted))
                            .child(format!("↑ {:.1} MB", session.upload_mb)),
                    ),
            )
            .into_any_element()
    });

    card_opt(framed)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .child("THIẾT BỊ & PHIÊN TRUY CẬP"),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(rgb(theme_colors().muted))
                        .child("Các thiết bị đang hoặc vừa truy cập mạng UIT"),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(rgb(theme_colors().muted))
                        .child(format!("{} phiên", sessions.len())),
                ),
        )
        .child(
            div()
                .id("nms-session-table-scroll")
                .w_full()
                .min_w(px(0.0))
                .overflow_x_scroll()
                .child(
                    div()
                        .min_w(px(1053.0))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .flex()
                                .bg(rgb(theme_colors().subtle))
                                .border_b_1()
                                .border_color(rgb(theme_colors().border))
                                .children([
                                    session_text_cell("TRẠNG THÁI".to_owned(), 108.0, true)
                                        .into_any_element(),
                                    session_text_cell("ĐỊA CHỈ IP".to_owned(), 130.0, true)
                                        .into_any_element(),
                                    session_text_cell("ĐỊA CHỈ MAC".to_owned(), 155.0, true)
                                        .into_any_element(),
                                    session_text_cell("VỊ TRÍ AP / SSID".to_owned(), 185.0, true)
                                        .into_any_element(),
                                    session_text_cell("BẮT ĐẦU".to_owned(), 165.0, true)
                                        .into_any_element(),
                                    session_text_cell("THỜI LƯỢNG".to_owned(), 110.0, true)
                                        .into_any_element(),
                                    session_text_cell("DUNG LƯỢNG ĐÃ DÙNG".to_owned(), 200.0, true)
                                        .into_any_element(),
                                ]),
                        )
                        .when(sessions.is_empty(), |this| {
                            this.child(
                                div()
                                    .h(px(46.0))
                                    .flex()
                                    .items_center()
                                    .px(px(10.0))
                                    .text_size(px(12.0))
                                    .text_color(rgb(theme_colors().muted))
                                    .child("Không có phiên kết nối."),
                            )
                        })
                        .children(rows),
                ),
        )
}

fn session_text_cell(text: String, width: f32, header: bool) -> gpui::Div {
    let cell = div()
        .w(px(width))
        .h(px(45.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .px(px(10.0))
        .text_size(px(if header { 10.0 } else { 11.0 }))
        .child(text);

    if header {
        cell.font_weight(gpui::FontWeight::BOLD)
            .text_color(rgb(theme_colors().text))
    } else {
        cell
    }
}

fn display_or_dash(value: &str) -> String {
    if value.trim().is_empty() {
        "-".to_owned()
    } else {
        value.to_owned()
    }
}
