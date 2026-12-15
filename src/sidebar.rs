use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use anyhow::anyhow;
use chrono::{Local, Timelike};
use gpui::{
    Animation, AnimationExt, Bounds, BoxShadow, Context, Entity, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, Pixels, Point, Render, ScrollHandle, ScrollWheelEvent,
    SharedString, Window, WindowControlArea, div, ease_in_out, point, prelude::*, px, rgb, rgba,
    svg,
};

use crate::api::{auth, maintenance};
use crate::components::error_dialog::ErrorDialog;
use crate::nav::conduct_score::ConductScorePage;
use crate::nav::dashboard::dashboard;
use crate::nav::login::{LoginPage, release_login_image_cache};
use crate::nav::nms::NmsPage;
use crate::nav::profile::ProfilePage;
use crate::nav::score_table::ScoreTablePage;
use crate::nav::timetable::TimetablePage;
use crate::tabs::{SECTIONS, Tab};
use crate::user_settings::UserSettings;
use lucide_static_svg::Icon;

const SIDEBAR_WIDTH: f32 = 240.0;
const SIDEBAR_BREAKPOINT: f32 = 900.0;
const SIDEBAR_ANIMATION_DURATION: Duration = Duration::from_millis(280);
const SIDEBAR_CLOSE_DELAY: Duration = Duration::from_millis(320);
const SIDEBAR_REACTION_NOTICE_DURATION: Duration = Duration::from_secs(2);
const LOGIN_SUCCESS_NOTICE_DURATION: Duration = Duration::from_millis(100);
const AUTH_TRANSITION_DURATION: Duration = Duration::from_millis(100);
const PAGE_FADE_PHASE_DURATION: Duration = Duration::from_millis(100);
const MAINTENANCE_POLL_INTERVAL: Duration = Duration::from_secs(30);
const MAINTENANCE_ICON_TRANSITION_DURATION: Duration = Duration::from_millis(450);
const TAB_INDICATOR_SPRING_OMEGA: f32 = 22.0;
const TAB_HOVER_OPACITY_OMEGA: f32 = 24.0;
const TAB_HOVER_GAP_GRACE: Duration = Duration::from_millis(60);

fn tab_icon(tab: Tab) -> Icon {
    match tab {
        Tab::TrangChu => Icon::House,
        Tab::HoSoCaNhan => Icon::CircleUserRound,
        Tab::ThoiKhoaBieu => Icon::CalendarDays,
        Tab::BangDiem => Icon::GraduationCap,
        Tab::DiemRenLuyen => Icon::Award,
        Tab::KhoaLuanTotNghiep => Icon::BookOpen,
        Tab::DangKyXetTotNghiep => Icon::FileCheck,
        Tab::LichThi => Icon::CalendarCheck2,
        Tab::LichCoiThi => Icon::Eye,
        Tab::LichSinhHoat => Icon::UsersRound,
        Tab::PhieuKhaoSat => Icon::ClipboardList,
        Tab::HoanThiVaThiLai => Icon::RotateCcw,
        Tab::PhucKhaoDiem => Icon::FileSearch,
        Tab::GiayXacNhan => Icon::FileText,
        Tab::XacNhanChungChi => Icon::BadgeCheck,
        Tab::DangKyBangDiem => Icon::ScrollText,
        Tab::HocPhi => Icon::Wallet,
        Tab::GiaHanHocPhi => Icon::CalendarClock,
        Tab::HocBong => Icon::HandCoins,
        Tab::DangKyGuiXe => Icon::CarFront,
        Tab::DangKyNgoaiTru => Icon::House,
        Tab::DangKyKhamSucKhoe => Icon::HeartPulse,
        Tab::BangThong => Icon::Wifi,
        Tab::TrangCuaToi => Icon::LayoutDashboard,
        Tab::CaiDat => Icon::Settings,
    }
}

#[derive(Default)]
struct TabLayouts {
    container_y: Pixels,
    tabs: HashMap<Tab, Bounds<Pixels>>,
}

impl TabLayouts {
    fn bounds_to_relative(&self, bounds: &Bounds<Pixels>) -> (f32, f32) {
        (
            f32::from(bounds.origin.y - self.container_y),
            f32::from(bounds.size.height),
        )
    }

    fn relative_rect(&self, tab: Tab) -> Option<(f32, f32)> {
        self.tabs
            .get(&tab)
            .map(|bounds| self.bounds_to_relative(bounds))
    }

    fn tab_at_point(&self, pos: Point<Pixels>) -> Option<(Tab, f32, f32)> {
        self.tabs.iter().find_map(|(&tab, bounds)| {
            bounds.contains(&pos).then(|| {
                let (y, h) = self.bounds_to_relative(bounds);
                (tab, y, h)
            })
        })
    }
}

#[derive(Default)]
struct SlidingIndicator {
    visible: bool,
    y: f32,
    velocity_y: f32,
    target_y: f32,
    h: f32,
    target_h: f32,
    opacity: f32,
    target_opacity: f32,
}

impl SlidingIndicator {
    fn snap_to(&mut self, y: f32, h: f32) {
        self.visible = true;
        self.y = y;
        self.velocity_y = 0.0;
        self.target_y = y;
        self.h = h;
        self.target_h = h;
    }

    fn set_target(&mut self, y: f32, h: f32) {
        self.visible = true;
        self.target_y = y;
        self.target_h = h;
    }

    fn reset(&mut self) {
        *self = Self::default();
    }

    /// Advances the spring and opacity by `dt` seconds. Returns `true` if still animating.
    fn step(&mut self, dt: f32, spring_omega: f32, opacity_omega: f32) -> bool {
        if !self.visible {
            return false;
        }

        // Critically-damped spring: starts from rest with ease-in acceleration,
        // preserves momentum across rapid target changes, and settles without overshoot.
        let diff_y = self.y - self.target_y;
        let temp_y = (self.velocity_y + spring_omega * diff_y) * dt;
        let exp_y = (-spring_omega * dt).exp();
        self.y = self.target_y + (diff_y + temp_y) * exp_y;
        self.velocity_y = (self.velocity_y - spring_omega * temp_y) * exp_y;

        let alpha_h = 1.0 - (-spring_omega * dt).exp();
        self.h += (self.target_h - self.h) * alpha_h;

        let alpha_opacity = 1.0 - (-opacity_omega * dt).exp();
        self.opacity += (self.target_opacity - self.opacity) * alpha_opacity;

        let y_done = (self.y - self.target_y).abs() < 0.2 && self.velocity_y.abs() < 1.0;
        let h_done = (self.h - self.target_h).abs() < 0.2;
        let opacity_done = (self.opacity - self.target_opacity).abs() < 0.005;

        if y_done && h_done && opacity_done {
            self.y = self.target_y;
            self.velocity_y = 0.0;
            self.h = self.target_h;
            self.opacity = self.target_opacity;
            if self.target_opacity == 0.0 {
                self.visible = false;
            }
            false
        } else {
            true
        }
    }

    fn render(&self, color: u32) -> impl IntoElement {
        div()
            .absolute()
            .left_0()
            .right_0()
            .top(px(self.y))
            .h(px(self.h))
            .rounded(px(8.0))
            .bg(rgb(color))
            .opacity(self.opacity)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AuthTransition {
    Login,
    LoginSuccessNotice,
    FadingOutLogin,
    FadingInDashboard,
    Dashboard,
}

struct MaintenanceTooltip {
    message: String,
}

impl Render for MaintenanceTooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .max_w(px(320.0))
            .px(px(12.0))
            .py(px(9.0))
            .rounded(px(7.0))
            .bg(rgb(0x1b2535))
            .border_1()
            .border_color(rgb(0x334155))
            .text_size(px(12.0))
            .text_color(rgb(0xf1f5f9))
            .font_family("Be Vietnam Pro")
            .child(self.message.clone())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum LoadingBarPhase {
    #[default]
    Idle,
    Loading,
    Finishing,
    FadingOut,
}

#[derive(Default)]
struct TopLoadingBar {
    phase: LoadingBarPhase,
    progress: f32,
    opacity: f32,
    last_frame: Option<Instant>,
}

impl TopLoadingBar {
    fn step(&mut self, any_loading: bool, window: &mut Window) {
        let now = Instant::now();
        let dt = self
            .last_frame
            .map(|prev| now.duration_since(prev).as_secs_f32().clamp(0.001, 0.05))
            .unwrap_or(1.0 / 60.0);

        if any_loading {
            if self.phase != LoadingBarPhase::Loading {
                self.phase = LoadingBarPhase::Loading;
                self.progress = 0.04;
                self.opacity = 1.0;
            }
        } else if self.phase == LoadingBarPhase::Loading {
            self.phase = LoadingBarPhase::Finishing;
        }

        match self.phase {
            LoadingBarPhase::Idle => {
                self.last_frame = None;
            }
            LoadingBarPhase::Loading => {
                self.progress += (0.90 - self.progress) * (1.0 - (-2.4 * dt).exp());
                self.opacity = 1.0;
                self.last_frame = Some(now);
                window.request_animation_frame();
            }
            LoadingBarPhase::Finishing => {
                let speed = (1.0 - self.progress).max(0.15) / 0.14;
                self.progress = (self.progress + speed * dt).min(1.0);
                if self.progress >= 0.999 {
                    self.progress = 1.0;
                    self.phase = LoadingBarPhase::FadingOut;
                }
                self.last_frame = Some(now);
                window.request_animation_frame();
            }
            LoadingBarPhase::FadingOut => {
                self.opacity = (self.opacity - dt / 0.22).max(0.0);
                if self.opacity <= 0.01 {
                    self.opacity = 0.0;
                    self.progress = 0.0;
                    self.phase = LoadingBarPhase::Idle;
                    self.last_frame = None;
                } else {
                    self.last_frame = Some(now);
                    window.request_animation_frame();
                }
            }
        }
    }
}

pub struct SidebarApp {
    login_page: Entity<LoginPage>,
    timetable_page: Entity<TimetablePage>,
    conduct_score_page: Entity<ConductScorePage>,
    score_table_page: Entity<ScoreTablePage>,
    nms_page: Entity<NmsPage>,
    profile_page: Entity<ProfilePage>,
    error_dialog: Entity<ErrorDialog>,
    last_login_error_sequence: u64,
    auth_transition: AuthTransition,
    auth_transition_id: u64,
    active_tab: Tab,
    displayed_tab: Tab,
    customizable_enabled: bool,
    page_opacity: f32,
    page_transitioning: bool,
    current_time: String,
    sidebar_open: bool,
    sidebar_visible: bool,
    sidebar_animation_id: u64,
    sidebar_close_started_at: Option<Instant>,
    sidebar_reaction_notice: Option<String>,
    sidebar_reaction_notice_id: u64,
    sidebar_scroll: ScrollHandle,
    sidebar_scroll_target: Pixels,
    sidebar_scroll_animating: bool,
    login_image_cache_released: bool,
    tab_layouts: Rc<RefCell<TabLayouts>>,
    last_sidebar_mouse_pos: Option<Point<Pixels>>,
    hovered_tab: Option<Tab>,
    hover_leave_pending_since: Option<Instant>,
    hover_indicator: SlidingIndicator,
    active_indicator: SlidingIndicator,
    indicator_animating: bool,
    indicator_last_frame: Option<Instant>,
    loading_bar: TopLoadingBar,
    maintenance_polling: bool,
    maintenance_active: bool,
    maintenance_generation: u64,
    maintenance_notification: Option<String>,
    maintenance_transition_id: u64,
    maintenance_transition_from: bool,
}

impl SidebarApp {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let (settings, settings_error) = match crate::user_settings::load() {
            Ok(settings) => (settings, None),
            Err(error) => (
                UserSettings::default(),
                Some(format!("Could not load user settings: {error:#}")),
            ),
        };
        let login_page = cx.new(LoginPage::new);
        let timetable_page = cx.new(TimetablePage::new);
        let conduct_score_page = cx.new(ConductScorePage::new);
        let score_table_page = cx.new(ScoreTablePage::new);
        let nms_page = cx.new(NmsPage::new);
        let profile_page = cx.new(ProfilePage::new);
        let error_dialog = cx.new(ErrorDialog::new);
        if let Some(error) = settings_error {
            error_dialog.update(cx, |dialog, cx| dialog.report(error, cx));
        }
        cx.observe(&error_dialog, |_, _, cx| cx.notify()).detach();
        cx.observe(&timetable_page, |_, _, cx| cx.notify()).detach();
        cx.observe(&conduct_score_page, |_, _, cx| cx.notify())
            .detach();
        cx.observe(&score_table_page, |_, _, cx| cx.notify())
            .detach();
        cx.observe(&nms_page, |_, _, cx| cx.notify()).detach();
        cx.observe(&profile_page, |_, _, cx| cx.notify()).detach();
        cx.observe(&login_page, |this, login_page, cx| {
            let (auth_ready, authenticated, reported_error) = {
                let page = login_page.read(cx);
                (
                    page.is_ready(),
                    page.is_authenticated(),
                    page.reported_error()
                        .map(|(sequence, error, notify)| (sequence, error.to_owned(), notify)),
                )
            };
            this.set_maintenance_active(auth_ready && authenticated, cx);
            if auth_ready && !authenticated {
                this.profile_page
                    .update(cx, |page, cx| page.reset_if_loaded(cx));
            }
            if let Some((sequence, error, notify)) = reported_error
                && this.last_login_error_sequence != sequence
            {
                this.last_login_error_sequence = sequence;
                let _ = this.error_dialog.update(cx, |dialog, cx| {
                    if notify {
                        dialog.report(error, cx);
                    } else {
                        dialog.dismiss(cx);
                    }
                });
            }
            if auth_ready && authenticated && this.auth_transition == AuthTransition::Login {
                this.timetable_page
                    .update(cx, |page, cx| page.load_if_empty(cx));
                this.auth_transition = AuthTransition::LoginSuccessNotice;
                this.auth_transition_id = this.auth_transition_id.wrapping_add(1);
                let transition_id = this.auth_transition_id;
                cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(LOGIN_SUCCESS_NOTICE_DURATION)
                        .await;

                    let should_continue = this
                        .update(cx, |this, cx| {
                            if this.auth_transition_id != transition_id
                                || this.auth_transition != AuthTransition::LoginSuccessNotice
                            {
                                return false;
                            }
                            this.auth_transition = AuthTransition::FadingOutLogin;
                            cx.notify();
                            true
                        })
                        .unwrap_or(false);
                    if !should_continue {
                        return;
                    }

                    cx.background_executor()
                        .timer(AUTH_TRANSITION_DURATION)
                        .await;

                    let should_continue = this
                        .update(cx, |this, cx| {
                            if this.auth_transition_id != transition_id
                                || this.auth_transition != AuthTransition::FadingOutLogin
                            {
                                return false;
                            }
                            this.auth_transition = AuthTransition::FadingInDashboard;
                            cx.notify();
                            true
                        })
                        .unwrap_or(false);
                    if !should_continue {
                        return;
                    }

                    cx.background_executor()
                        .timer(AUTH_TRANSITION_DURATION)
                        .await;
                    let _ = this.update(cx, |this, cx| {
                        if this.auth_transition_id == transition_id
                            && this.auth_transition == AuthTransition::FadingInDashboard
                        {
                            this.auth_transition = AuthTransition::Dashboard;
                            cx.notify();
                        }
                    });
                })
                .detach();
            } else if auth_ready && !authenticated && this.auth_transition != AuthTransition::Login
            {
                this.auth_transition_id = this.auth_transition_id.wrapping_add(1);
                this.auth_transition = AuthTransition::Login;
            }
            cx.notify();
        })
        .detach();

        let app = Self {
            current_time: Local::now().format("%H:%M").to_string(),
            login_page,
            timetable_page,
            conduct_score_page,
            score_table_page,
            nms_page,
            profile_page,
            error_dialog,
            last_login_error_sequence: 0,
            auth_transition: AuthTransition::Login,
            auth_transition_id: 0,
            active_tab: Tab::default(),
            displayed_tab: Tab::default(),
            customizable_enabled: settings.customizable_enabled,
            page_opacity: 1.0,
            page_transitioning: false,
            sidebar_open: false,
            sidebar_visible: false,
            sidebar_animation_id: 0,
            sidebar_close_started_at: None,
            sidebar_reaction_notice: None,
            sidebar_reaction_notice_id: 0,
            sidebar_scroll: ScrollHandle::new(),
            sidebar_scroll_target: px(0.0),
            sidebar_scroll_animating: false,
            login_image_cache_released: false,
            tab_layouts: Rc::new(RefCell::new(TabLayouts::default())),
            last_sidebar_mouse_pos: None,
            hovered_tab: None,
            hover_leave_pending_since: None,
            hover_indicator: SlidingIndicator::default(),
            active_indicator: SlidingIndicator::default(),
            indicator_animating: false,
            indicator_last_frame: None,
            loading_bar: TopLoadingBar::default(),
            maintenance_polling: false,
            maintenance_active: false,
            maintenance_generation: 0,
            maintenance_notification: None,
            maintenance_transition_id: 0,
            maintenance_transition_from: false,
        };

        cx.spawn(async move |this, cx| {
            loop {
                let seconds_until_next_minute = 60 - Local::now().second();
                cx.background_executor()
                    .timer(Duration::from_secs(u64::from(seconds_until_next_minute)))
                    .await;

                let current_time = Local::now().format("%H:%M").to_string();
                if this
                    .update(cx, |this, cx| {
                        this.current_time = current_time;
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();

        app
    }

    fn titlebar_button(
        area: WindowControlArea,
        content: impl IntoElement,
        hover_color: u32,
        compact: bool,
    ) -> impl IntoElement {
        div()
            .w(px(if compact { 34.0 } else { 46.0 }))
            .h_full()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .window_control_area(area)
            .hover(move |style| style.bg(rgb(hover_color)))
            .child(content)
    }

    fn close_sidebar(&mut self, cx: &mut Context<Self>) {
        if !self.sidebar_open {
            return;
        }

        self.sidebar_open = false;
        self.sidebar_animation_id = self.sidebar_animation_id.wrapping_add(1);
        self.sidebar_close_started_at = Some(Instant::now());
        self.clear_hovered_tab(cx);

        let animation_id = self.sidebar_animation_id;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SIDEBAR_CLOSE_DELAY).await;

            if this
                .update(cx, |this, cx| {
                    if !this.sidebar_open && this.sidebar_animation_id == animation_id {
                        this.sidebar_visible = false;
                        this.reset_tab_indicators();
                        cx.notify();
                    }
                })
                .is_err()
            {
                return;
            }
        })
        .detach();
        cx.notify();
    }

    fn notify_sidebar_reaction(&mut self, cx: &mut Context<Self>) {
        if self.sidebar_open || !self.sidebar_visible {
            return;
        }

        let Some(closed_at) = self.sidebar_close_started_at else {
            return;
        };

        let reaction_time = closed_at.elapsed().as_millis();
        self.sidebar_reaction_notice =
            Some(format!("Thời gian phản ứng: {reaction_time} ms, được đấy!"));
        self.sidebar_reaction_notice_id = self.sidebar_reaction_notice_id.wrapping_add(1);
        let notice_id = self.sidebar_reaction_notice_id;

        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(SIDEBAR_REACTION_NOTICE_DURATION)
                .await;

            let _ = this.update(cx, |this, cx| {
                if this.sidebar_reaction_notice_id == notice_id {
                    this.sidebar_reaction_notice = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn titlebar(
        &self,
        maximized: bool,
        sidebar_detached: bool,
        login: bool,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_macos = cfg!(target_os = "macos");
        let title_color = rgb(0xe4f0f4);
        let icon_color = rgb(0xb7d4df);
        let maintenance_message = self.maintenance_notification.clone();
        let transition_id = self.maintenance_transition_id;
        let icon_opacity_from = if self.maintenance_transition_from {
            1.0
        } else {
            0.0
        };
        let icon_opacity_to = if self.maintenance_active { 1.0 } else { 0.0 };

        div()
            .relative()
            .w_full()
            .min_w(px(0.0))
            .h(px(40.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .bg(rgb(0x101a2a))
            .border_b_1()
            .border_color(rgb(0x0d3d52))
            .font_family("Be Vietnam Pro")
            .when(is_macos && (sidebar_detached || login), |this| {
                this.child(div().w(px(80.0)).h_full().flex_shrink_0())
            })
            .when(sidebar_detached, |this| {
                this.child(
                    div()
                        .w(px(if compact { 36.0 } else { 46.0 }))
                        .h_full()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|style| style.bg(rgb(0x26374a)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                if this.sidebar_open {
                                    this.close_sidebar(cx);
                                } else {
                                    this.sidebar_open = true;
                                    this.sidebar_visible = true;
                                    this.sidebar_close_started_at = None;
                                    this.sidebar_animation_id =
                                        this.sidebar_animation_id.wrapping_add(1);
                                    cx.notify();
                                }
                            }),
                        )
                        .child(
                            div().flex().flex_col().gap(px(3.0)).children(
                                (0..3).map(|_| div().w(px(15.0)).h(px(1.5)).bg(icon_color)),
                            ),
                        ),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .h_full()
                    .px(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(9.0))
                    .window_control_area(WindowControlArea::Drag)
                    .child(
                        div()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(px(13.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(title_color)
                            .child(if login {
                                "UIT-P Client"
                            } else {
                                self.active_tab.label()
                            }),
                    ),
            )
            .when_some(maintenance_message, |this, message| {
                this.child(
                    div()
                        .id("titlebar-maintenance-warning")
                        .w(px(20.0))
                        .h(px(20.0))
                        .mr(px(8.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(10.0))
                        .bg(rgb(0x7c2d12))
                        .border_1()
                        .border_color(rgb(0xffedd5))
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(rgb(0xffedd5))
                        .cursor_pointer()
                        .tooltip(move |_, cx| {
                            cx.new(|_| MaintenanceTooltip {
                                message: message.clone(),
                            })
                            .into()
                        })
                        .child("!")
                        .with_animation(
                            SharedString::from(format!("maintenance-icon-{transition_id}")),
                            Animation::new(MAINTENANCE_ICON_TRANSITION_DURATION)
                                .with_easing(ease_in_out),
                            move |icon, progress| {
                                icon.opacity(
                                    icon_opacity_from
                                        + (icon_opacity_to - icon_opacity_from) * progress,
                                )
                            },
                        ),
                )
            })
            .when(!login, |this| {
                this.child(
                    div()
                        .id("titlebar-logout")
                        .px(px(if compact { 6.0 } else { 10.0 }))
                        .py(px(4.0))
                        .mr(px(4.0))
                        .flex_shrink_0()
                        .rounded(px(5.0))
                        .border_1()
                        .border_color(rgb(0x1f3149))
                        .text_size(px(if compact { 10.0 } else { 12.0 }))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(icon_color)
                        .cursor_pointer()
                        .hover(move |style| style.bg(rgb(0x26374a)).text_color(title_color))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, window, cx| {
                                this.logout(window, cx);
                            }),
                        )
                        .child(if compact { "Thoát" } else { "Đăng xuất" }),
                )
            })
            .when(!login && !compact, |this| {
                this.child(
                    div()
                        .h_full()
                        .px(px(14.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .text_size(px(13.0))
                        .text_color(icon_color)
                        .font_weight(gpui::FontWeight::BOLD)
                        .window_control_area(WindowControlArea::Drag)
                        .child(self.current_time.clone()),
                )
            })
            .when(!is_macos, |this| {
                this.child(Self::titlebar_button(
                    WindowControlArea::Min,
                    div().w(px(10.0)).h(px(1.0)).bg(icon_color),
                    0x26374a,
                    compact,
                ))
                .child(Self::titlebar_button(
                    WindowControlArea::Max,
                    if maximized {
                        div()
                            .relative()
                            .w(px(14.0))
                            .h(px(14.0))
                            .child(
                                div()
                                    .absolute()
                                    .top(px(1.0))
                                    .left(px(4.0))
                                    .w(px(9.0))
                                    .h(px(9.0))
                                    .border_1()
                                    .border_color(icon_color)
                                    .bg(rgb(0x101a2a)),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top(px(4.0))
                                    .left(px(1.0))
                                    .w(px(9.0))
                                    .h(px(9.0))
                                    .border_1()
                                    .border_color(icon_color),
                            )
                            .into_any_element()
                    } else {
                        div()
                            .w(px(11.0))
                            .h(px(11.0))
                            .border_1()
                            .border_color(icon_color)
                            .into_any_element()
                    },
                    0x26374a,
                    compact,
                ))
                .child(Self::titlebar_button(
                    WindowControlArea::Close,
                    div().text_size(px(19.0)).text_color(title_color).child("×"),
                    0xc42b3b,
                    compact,
                ))
            })
            .when(self.loading_bar.phase != LoadingBarPhase::Idle, |this| {
                let progress = self.loading_bar.progress.clamp(0.0, 1.0);
                let opacity = self.loading_bar.opacity.clamp(0.0, 1.0);
                this.child(
                    div()
                        .absolute()
                        .left(px(0.0))
                        .right(px(0.0))
                        .bottom(px(0.0))
                        .h(px(2.5))
                        .opacity(opacity)
                        .child(div().h_full().w(gpui::relative(progress)).bg(rgb(0x38bdf8))),
                )
            })
    }

    fn set_maintenance_active(&mut self, active: bool, cx: &mut Context<Self>) {
        if self.maintenance_polling == active {
            return;
        }

        self.maintenance_polling = active;
        self.maintenance_generation = self.maintenance_generation.wrapping_add(1);
        let generation = self.maintenance_generation;

        if !active {
            self.set_maintenance_status(None, cx);
            return;
        }

        cx.spawn(async move |this, cx| {
            loop {
                let should_fetch = this
                    .update(cx, |this, _| {
                        this.maintenance_polling && this.maintenance_generation == generation
                    })
                    .unwrap_or(false);
                if !should_fetch {
                    break;
                }

                let result = match auth::run_on_tokio(maintenance::fetch_status()) {
                    Ok(receiver) => match receiver.await {
                        Ok(result) => result,
                        Err(_) => Err(anyhow!(
                            "maintenance-status network worker stopped unexpectedly"
                        )),
                    },
                    Err(error) => Err(error),
                };

                let should_continue = this
                    .update(cx, |this, cx| {
                        if !this.maintenance_polling || this.maintenance_generation != generation {
                            return false;
                        }
                        match result {
                            Ok(status) => {
                                let notification = if status.dang_nang_cap {
                                    Some(
                                        status
                                            .thong_bao
                                            .filter(|message| !message.is_empty())
                                            .unwrap_or_else(|| {
                                                "Hệ thống đang nâng cấp.".to_owned()
                                            }),
                                    )
                                } else {
                                    None
                                };
                                this.set_maintenance_status(notification, cx);
                            }
                            Err(error) => {
                                eprintln!("Could not fetch portal maintenance status: {error:#}");
                            }
                        }
                        true
                    })
                    .unwrap_or(false);
                if !should_continue {
                    break;
                }

                cx.background_executor()
                    .timer(MAINTENANCE_POLL_INTERVAL)
                    .await;
            }
        })
        .detach();
    }

    fn set_maintenance_status(&mut self, notification: Option<String>, cx: &mut Context<Self>) {
        let was_active = self.maintenance_active;
        let is_active = notification.is_some();
        if was_active == is_active {
            if is_active {
                self.maintenance_notification = notification;
                cx.notify();
            }
            return;
        }

        self.maintenance_transition_from = was_active;
        self.maintenance_transition_id = self.maintenance_transition_id.wrapping_add(1);
        let transition_id = self.maintenance_transition_id;
        self.maintenance_active = is_active;
        if is_active {
            self.maintenance_notification = notification;
        }
        cx.notify();

        if !is_active {
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(MAINTENANCE_ICON_TRANSITION_DURATION)
                    .await;

                let _ = this.update(cx, |this, cx| {
                    if !this.maintenance_active && this.maintenance_transition_id == transition_id {
                        this.maintenance_notification = None;
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    fn select_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if tab == Tab::TrangCuaToi && !self.customizable_enabled {
            return;
        }
        let previous_tab = self.active_tab;
        let changed = self.active_tab != tab;
        self.active_tab = tab;
        if let Some((target_y, target_h)) = self.tab_layouts.borrow().relative_rect(tab) {
            if self.active_indicator.visible {
                self.active_indicator.set_target(target_y, target_h);
                self.indicator_animating = true;
            } else {
                self.active_indicator.snap_to(target_y, target_h);
                self.active_indicator.opacity = 1.0;
                self.active_indicator.target_opacity = 1.0;
            }
        }
        if changed {
            self.animate_page_transition(cx);
        }
        if tab == Tab::ThoiKhoaBieu {
            self.timetable_page.update(cx, |page, cx| page.load(cx));
        } else if tab == Tab::BangDiem {
            self.score_table_page.update(cx, |page, cx| page.load(cx));
        } else if tab == Tab::DiemRenLuyen {
            self.conduct_score_page.update(cx, |page, cx| page.load(cx));
        } else if tab == Tab::HoSoCaNhan {
            self.profile_page
                .update(cx, |page, cx| page.load_if_idle(cx));
        }
        if tab == Tab::BangThong {
            self.nms_page
                .update(cx, |page, cx| page.set_active(true, cx));
        } else if previous_tab == Tab::BangThong {
            self.nms_page
                .update(cx, |page, cx| page.set_active(false, cx));
        }
        cx.notify();
    }

    fn toggle_customization(&mut self, cx: &mut Context<Self>) {
        let settings = UserSettings {
            customizable_enabled: !self.customizable_enabled,
        };
        if let Err(error) = crate::user_settings::save(&settings) {
            self.error_dialog.update(cx, |dialog, cx| {
                dialog.report(format!("Could not save user settings: {error:#}"), cx)
            });
            return;
        }
        self.customizable_enabled = settings.customizable_enabled;
        cx.notify();
    }

    fn settings_page(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        div()
            .w_full()
            .max_w(px(900.0))
            .mx_auto()
            .flex()
            .flex_col()
            .gap(px(20.0))
            .font_family("Be Vietnam Pro")
            .child(
                div()
                    .text_size(px(26.0))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(rgb(0xe4f0f4))
                    .child("Cài đặt"),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(20.0))
                    .p(px(20.0))
                    .rounded(px(12.0))
                    .bg(rgb(0x151f31))
                    .border_1()
                    .border_color(rgb(0x293449))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(16.0))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(rgb(0xe4f0f4))
                                    .child("Tùy chỉnh giao diện"),
                            )
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(rgb(0xb7d4df))
                                    .child("Bật các tính năng cá nhân hóa thử nghiệm của cổng thông tin."),
                            ),
                    )
                    .child(
                        div()
                            .id("customization-toggle")
                            .flex_shrink_0()
                            .px(px(14.0))
                            .py(px(8.0))
                            .rounded(px(8.0))
                            .bg(rgb(if self.customizable_enabled {
                                0x0a627d
                            } else {
                                0x293449
                            }))
                            .text_color(rgb(0xffffff))
                            .text_size(px(13.0))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_customization(cx);
                            }))
                            .child(if self.customizable_enabled {
                                "Đang bật"
                            } else {
                                "Đang tắt"
                            }),
                    ),
            )
            .child(
                div()
                    .p(px(16.0))
                    .rounded(px(10.0))
                    .bg(rgb(0x101a2a))
                    .border_1()
                    .border_color(rgb(0x293449))
                    .text_size(px(13.0))
                    .text_color(rgb(0xb7d4df))
                    .child(
                        "Các tùy chọn nền, biểu tượng và bố cục sẽ được bổ sung dần trong những phiên bản thử nghiệm tiếp theo.",
                    ),
            )
            .into_any_element()
    }

    fn custom_page(&self) -> gpui::AnyElement {
        div()
            .w_full()
            .max_w(px(1100.0))
            .mx_auto()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .font_family("Be Vietnam Pro")
            .child(
                div()
                    .text_size(px(26.0))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(rgb(0xe4f0f4))
                    .child("Trang của tôi"),
            )
            .child(
                div()
                    .w_full()
                    .min_h(px(240.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(px(24.0))
                    .rounded(px(12.0))
                    .bg(rgb(0x151f31))
                    .border_1()
                    .border_color(rgb(0x293449))
                    .text_size(px(14.0))
                    .text_color(rgb(0xb7d4df))
                    .child(
                        "Không gian cá nhân đã bật. Các widget và tùy chỉnh bố cục sẽ có trong bản thử nghiệm tiếp theo.",
                    ),
            )
            .into_any_element()
    }

    fn animate_page_transition(&mut self, cx: &mut Context<Self>) {
        if self.page_transitioning {
            return;
        }

        self.page_transitioning = true;
        cx.spawn(async move |this, cx| {
            let mut last_frame = Instant::now();
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;

                let elapsed = last_frame.elapsed().as_secs_f32();
                last_frame = Instant::now();
                let step = (elapsed / PAGE_FADE_PHASE_DURATION.as_secs_f32()).min(1.0);
                let finished = match this.update(cx, |this, cx| {
                    if this.displayed_tab != this.active_tab {
                        this.page_opacity = (this.page_opacity - step).max(0.0);
                        if this.page_opacity == 0.0 {
                            this.displayed_tab = this.active_tab;
                        }
                    } else {
                        this.page_opacity = (this.page_opacity + step).min(1.0);
                    }

                    let finished =
                        this.displayed_tab == this.active_tab && this.page_opacity == 1.0;
                    if finished {
                        this.page_transitioning = false;
                    }
                    cx.notify();
                    finished
                }) {
                    Ok(finished) => finished,
                    Err(_) => break,
                };

                if finished {
                    break;
                }
            }
        })
        .detach();
    }

    fn sync_hover_target_from_point(&mut self, pos: Point<Pixels>) -> bool {
        if let Some((tab, target_y, target_h)) = self.tab_layouts.borrow().tab_at_point(pos) {
            let had_pending_leave = self.hover_leave_pending_since.take().is_some();
            if self.hovered_tab == Some(tab)
                && self.hover_indicator.target_opacity == 1.0
                && (self.hover_indicator.target_y - target_y).abs() < 0.1
                && (self.hover_indicator.target_h - target_h).abs() < 0.1
            {
                return had_pending_leave;
            }

            if !self.hover_indicator.visible || self.hover_indicator.opacity <= 0.01 {
                self.hover_indicator.snap_to(target_y, target_h);
            } else {
                self.hover_indicator.set_target(target_y, target_h);
            }

            self.hovered_tab = Some(tab);
            self.hover_indicator.target_opacity = 1.0;
            self.indicator_animating = true;
            return true;
        }

        if self.hover_indicator.visible
            && self.hover_indicator.target_opacity > 0.0
            && self.hover_leave_pending_since.is_none()
        {
            self.hover_leave_pending_since = Some(Instant::now());
            self.indicator_animating = true;
            return true;
        }

        false
    }

    fn clear_hovered_tab(&mut self, cx: &mut Context<Self>) {
        self.last_sidebar_mouse_pos = None;
        self.hover_leave_pending_since = None;
        self.hovered_tab = None;
        if self.hover_indicator.visible && self.hover_indicator.target_opacity > 0.0 {
            self.hover_indicator.target_opacity = 0.0;
            self.indicator_animating = true;
            cx.notify();
        }
    }

    fn step_tab_indicators(&mut self, window: &mut Window, sidebar_shown: bool) {
        if let Some(pos) = self.last_sidebar_mouse_pos {
            self.sync_hover_target_from_point(pos);
        }

        if sidebar_shown {
            if let Some((target_y, target_h)) =
                self.tab_layouts.borrow().relative_rect(self.active_tab)
            {
                if !self.active_indicator.visible {
                    self.active_indicator.snap_to(target_y, target_h);
                    self.active_indicator.opacity = 1.0;
                    self.active_indicator.target_opacity = 1.0;
                } else if (self.active_indicator.target_y - target_y).abs() >= 0.1
                    || (self.active_indicator.target_h - target_h).abs() >= 0.1
                {
                    self.active_indicator.set_target(target_y, target_h);
                    self.indicator_animating = true;
                }
            } else {
                // Layouts are populated on the first prepaint; request one frame so the
                // active indicator initializes cleanly without sliding from (0, 0).
                window.request_animation_frame();
            }
        }

        if let Some(since) = self.hover_leave_pending_since
            && since.elapsed() >= TAB_HOVER_GAP_GRACE
        {
            self.hover_leave_pending_since = None;
            self.hovered_tab = None;
            self.hover_indicator.target_opacity = 0.0;
        }

        if !self.indicator_animating && self.hover_leave_pending_since.is_none() {
            return;
        }

        let now = Instant::now();
        let dt = self
            .indicator_last_frame
            .map(|prev| now.duration_since(prev).as_secs_f32().clamp(0.001, 0.05))
            .unwrap_or(1.0 / 60.0);

        let hover_animating =
            self.hover_indicator
                .step(dt, TAB_INDICATOR_SPRING_OMEGA, TAB_HOVER_OPACITY_OMEGA);
        let active_animating =
            self.active_indicator
                .step(dt, TAB_INDICATOR_SPRING_OMEGA, TAB_HOVER_OPACITY_OMEGA);

        self.indicator_animating =
            hover_animating || active_animating || self.hover_leave_pending_since.is_some();

        if self.indicator_animating {
            self.indicator_last_frame = Some(now);
            window.request_animation_frame();
        } else {
            self.indicator_last_frame = None;
        }
    }

    fn reset_tab_indicators(&mut self) {
        self.last_sidebar_mouse_pos = None;
        self.hovered_tab = None;
        self.hover_leave_pending_since = None;
        self.hover_indicator.reset();
        self.active_indicator.reset();
        self.indicator_animating = false;
        self.indicator_last_frame = None;
    }

    fn logout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar_open = false;
        self.sidebar_visible = false;
        self.reset_tab_indicators();
        self.login_image_cache_released = false;
        self.conduct_score_page
            .update(cx, |page, cx| page.clear(cx));
        self.score_table_page.update(cx, |page, cx| page.clear(cx));
        self.nms_page
            .update(cx, |page, cx| page.set_active(false, cx));
        self.set_maintenance_active(false, cx);
        self.auth_transition_id = self.auth_transition_id.wrapping_add(1);
        self.auth_transition = AuthTransition::Login;
        self.login_page
            .update(cx, |page, cx| page.logout(window, cx));
        cx.notify();
    }

    fn nav_button(&self, tab: Tab, cx: &mut Context<Self>) -> gpui::AnyElement {
        let is_active = self.active_tab == tab;

        let (bg_color, text_color) = if is_active {
            let fallback_bg = if self.active_indicator.visible {
                rgba(0x00000000)
            } else {
                rgb(0x0a627d).into()
            };
            (fallback_bg, rgb(0xffffff))
        } else {
            (rgba(0x00000000), rgb(0xe4f0f4))
        };

        let icon_state = if is_active { "active" } else { "idle" };
        let icon_path = format!("lucide-icons/{}-{}.svg", tab_icon(tab).name(), icon_state);

        div()
            .font_family("Be Vietnam Pro")
            .id(SharedString::from(format!("tab-{:?}", tab)))
            .w_full()
            .px(px(12.0))
            .py(px(8.0))
            .rounded(px(8.0))
            .bg(bg_color)
            .text_color(text_color)
            .text_size(px(14.0))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .cursor_pointer()
            .flex()
            .items_center()
            .gap(px(10.0))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.notify_sidebar_reaction(cx);
                    this.select_tab(tab, cx);
                }),
            )
            .child(
                svg()
                    .path(icon_path)
                    .text_color(text_color)
                    .w(px(16.0))
                    .h(px(16.0))
                    .flex_shrink_0(),
            )
            .child(
                div()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(tab.label()),
            )
            .into_any_element()
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .bg(rgb(0x0c1322))
            .border_r_1()
            .border_color(rgb(0x0d3d52))
            .shadow(vec![BoxShadow {
                color: rgba(0x00000040).into(),
                offset: gpui::point(px(4.0), px(0.0)),
                blur_radius: px(12.0),
                spread_radius: px(0.0),
            }])
            .when(cfg!(target_os = "macos"), |this| {
                this.child(
                    div()
                        .h(px(40.0))
                        .flex_shrink_0()
                        .bg(rgb(0x101a2a))
                        .border_b_1()
                        .border_color(rgb(0x0d3d52)),
                )
            })
            .child(
                div()
                    .id("sidebar-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .track_scroll(&self.sidebar_scroll)
                    .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                        this.last_sidebar_mouse_pos = Some(event.position);
                        if this.sync_hover_target_from_point(event.position) {
                            cx.notify();
                        }
                    }))
                    .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        if !*hovered {
                            this.clear_hovered_tab(cx);
                        }
                    }))
                    .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, window, cx| {
                        let delta = event.delta.pixel_delta(window.line_height());
                        let delta_y = if delta.y == px(0.0) { delta.x } else { delta.y };

                        if delta_y == px(0.0) {
                            return;
                        }

                        let current_offset = this.sidebar_scroll.offset().y;
                        let target_offset = if this.sidebar_scroll_animating {
                            this.sidebar_scroll_target
                        } else {
                            current_offset
                        };
                        let max_offset = this.sidebar_scroll.max_offset().height;
                        let next_target = (target_offset + delta_y).clamp(-max_offset, px(0.0));
                        if next_target == target_offset {
                            return;
                        }

                        cx.stop_propagation();
                        this.sidebar_scroll_target = next_target;
                        if !this.sidebar_scroll_animating {
                            this.sidebar_scroll_animating = true;
                            cx.spawn(async move |this, cx| {
                                loop {
                                    cx.background_executor()
                                        .timer(Duration::from_millis(16))
                                        .await;

                                    let finished = match this.update(cx, |this, cx| {
                                        let current_offset = this.sidebar_scroll.offset();
                                        let target = this.sidebar_scroll_target.clamp(
                                            -this.sidebar_scroll.max_offset().height,
                                            px(0.0),
                                        );
                                        this.sidebar_scroll_target = target;
                                        let distance = target - current_offset.y;
                                        let next_y = if distance.abs() <= px(0.5) {
                                            target
                                        } else {
                                            current_offset.y + distance * 0.22
                                        };

                                        this.sidebar_scroll
                                            .set_offset(point(current_offset.x, next_y));
                                        cx.notify();

                                        if next_y == target {
                                            this.sidebar_scroll_animating = false;
                                            true
                                        } else {
                                            false
                                        }
                                    }) {
                                        Ok(finished) => finished,
                                        Err(_) => break,
                                    };

                                    if finished {
                                        break;
                                    }
                                }
                            })
                            .detach();
                        }
                    }))
                    .px(px(12.0))
                    .py(px(8.0))
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .on_children_prepainted({
                                let tab_layouts = Rc::clone(&self.tab_layouts);
                                move |bounds, _, _| {
                                    if let Some(anchor) = bounds.first() {
                                        tab_layouts.borrow_mut().container_y = anchor.origin.y;
                                    }
                                }
                            })
                            .child(div().absolute().top_0().left_0().w_0().h_0())
                            .when(self.hover_indicator.visible, |this| {
                                this.child(self.hover_indicator.render(0x0a394d))
                            })
                            .when(self.active_indicator.visible, |this| {
                                this.child(self.active_indicator.render(0x0a627d))
                            })
                            .children(SECTIONS.iter().map(|(header, tabs)| {
                                let tab_layouts = Rc::clone(&self.tab_layouts);
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .mt(px(12.0))
                                    .on_children_prepainted(move |bounds, _, _| {
                                        let mut layouts = tab_layouts.borrow_mut();
                                        for (&tab, &bound) in tabs.iter().zip(bounds.iter().skip(1))
                                        {
                                            layouts.tabs.insert(tab, bound);
                                        }
                                    })
                                    .child(
                                        div()
                                            .px(px(12.0))
                                            .pb(px(4.0))
                                            .text_size(px(11.0))
                                            .text_color(rgb(0xb7d4df))
                                            .child(*header),
                                    )
                                    .children(tabs.iter().map(|&tab| self.nav_button(tab, cx)))
                            }))
                            .when(self.customizable_enabled, |this| {
                                let tab_layouts = Rc::clone(&self.tab_layouts);
                                this.child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .mt(px(12.0))
                                        .on_children_prepainted(move |bounds, _, _| {
                                            if let Some(&bound) = bounds.get(1) {
                                                tab_layouts
                                                    .borrow_mut()
                                                    .tabs
                                                    .insert(Tab::TrangCuaToi, bound);
                                            }
                                        })
                                        .child(
                                            div()
                                                .px(px(12.0))
                                                .pb(px(4.0))
                                                .text_size(px(11.0))
                                                .text_color(rgb(0xb7d4df))
                                                .child("CÁ NHÂN"),
                                        )
                                        .child(self.nav_button(Tab::TrangCuaToi, cx)),
                                )
                            })
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .mt(px(12.0))
                                    .on_children_prepainted({
                                        let tab_layouts = Rc::clone(&self.tab_layouts);
                                        move |bounds, _, _| {
                                            if let Some(&bound) = bounds.first() {
                                                tab_layouts
                                                    .borrow_mut()
                                                    .tabs
                                                    .insert(Tab::CaiDat, bound);
                                            }
                                        }
                                    })
                                    .child(self.nav_button(Tab::CaiDat, cx)),
                            ),
                    ),
            )
            .into_any_element()
    }
}

impl Render for SidebarApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let any_loading = self.timetable_page.read(cx).is_loading()
            || self.conduct_score_page.read(cx).is_loading()
            || self.score_table_page.read(cx).is_loading()
            || self.nms_page.read(cx).is_loading()
            || self.profile_page.read(cx).is_loading();
        self.loading_bar.step(any_loading, window);

        if self.auth_transition == AuthTransition::FadingInDashboard
            && !self.login_image_cache_released
        {
            release_login_image_cache(window, cx);
            self.login_image_cache_released = true;
        }

        let (
            auth_ready,
            authenticated,
            student_name,
            student_id,
            major,
            student_class,
            student_photo,
            dashboard_stats,
        ) = {
            let login_page = self.login_page.read(cx);
            (
                login_page.is_ready(),
                login_page.is_authenticated(),
                login_page.student_name().to_owned(),
                login_page.student_id().to_owned(),
                login_page.major().to_owned(),
                login_page.student_class().to_owned(),
                login_page.student_photo(),
                login_page.dashboard_stats(),
            )
        };

        let showing_login = !auth_ready
            || !authenticated
            || matches!(
                self.auth_transition,
                AuthTransition::Login
                    | AuthTransition::LoginSuccessNotice
                    | AuthTransition::FadingOutLogin
            );
        let viewport_width = window.viewport_size().width;
        let sidebar_detached = viewport_width < px(SIDEBAR_BREAKPOINT);
        let sidebar_shown = !showing_login && (!sidebar_detached || self.sidebar_visible);
        self.step_tab_indicators(window, sidebar_shown);

        let screen = if showing_login {
            let login = self.login_page.clone().into_any_element();
            if self.auth_transition == AuthTransition::LoginSuccessNotice {
                div()
                    .relative()
                    .size_full()
                    .child(login)
                    .child(
                        div()
                            .absolute()
                            .top(px(20.0))
                            .left_0()
                            .right_0()
                            .flex()
                            .justify_center()
                            .child(
                                div()
                                    .px(px(20.0))
                                    .py(px(11.0))
                                    .rounded(px(8.0))
                                    .bg(rgb(0x123a2a))
                                    .border_1()
                                    .border_color(rgb(0x2d8a5e))
                                    .text_color(rgb(0xd8ffe9))
                                    .text_size(px(14.0))
                                    .font_family("Be Vietnam Pro")
                                    .child("Đăng nhập thành công!"),
                            ),
                    )
                    .into_any_element()
            } else if self.auth_transition == AuthTransition::FadingOutLogin {
                div()
                    .size_full()
                    .child(login)
                    .with_animation(
                        SharedString::from(format!("login-fade-out-{}", self.auth_transition_id)),
                        Animation::new(AUTH_TRANSITION_DURATION).with_easing(ease_in_out),
                        |screen, progress| screen.opacity(1.0 - progress),
                    )
                    .into_any_element()
            } else {
                login
            }
        } else {
            let viewport_width = window.viewport_size().width;
            let sidebar_detached = viewport_width < px(SIDEBAR_BREAKPOINT);
            let compact_titlebar = viewport_width < px(520.0);
            let dashboard_narrow = viewport_width < px(1150.0);

            let today_timetable = self.timetable_page.read(cx).today_summary();
            let page = div()
                .id("page-transition-content")
                .w_full()
                .opacity(self.page_opacity)
                .child(match self.displayed_tab {
                    Tab::TrangChu => dashboard(
                        dashboard_narrow,
                        &student_name,
                        &student_id,
                        &major,
                        &student_class,
                        student_photo,
                        &dashboard_stats,
                        &today_timetable,
                    )
                    .into_any_element(),
                    Tab::HoSoCaNhan => self.profile_page.clone().into_any_element(),
                    Tab::ThoiKhoaBieu => self.timetable_page.clone().into_any_element(),
                    Tab::BangDiem => self.score_table_page.clone().into_any_element(),
                    Tab::DiemRenLuyen => self.conduct_score_page.clone().into_any_element(),
                    Tab::BangThong => self.nms_page.clone().into_any_element(),
                    Tab::TrangCuaToi => self.custom_page(),
                    Tab::CaiDat => self.settings_page(cx),
                    tab => div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(24.0))
                        .child(tab.label())
                        .into_any_element(),
                });

            let content = div()
                .id("main-content-scroll")
                .flex_1()
                .w_full()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .overflow_x_hidden()
                .overflow_y_scroll()
                .px(px(24.0))
                .py(px(24.0))
                .text_size(px(22.0))
                .text_color(rgb(0x123044))
                .child(page)
                .when(sidebar_detached, |this| {
                    this.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, _, cx| {
                            if event.position.x >= px(SIDEBAR_WIDTH) {
                                this.close_sidebar(cx);
                            }
                        }),
                    )
                });

            let content = if sidebar_detached {
                div()
                    .relative()
                    .size_full()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .bg(rgb(0x0c1322))
                    .child(self.titlebar(window.is_maximized(), true, false, compact_titlebar, cx))
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w(px(0.0))
                            .min_h(px(0.0))
                            .overflow_hidden()
                            .flex()
                            .flex_row()
                            .w_full()
                            .bg(rgb(0x0c1322))
                            .child(content)
                            .when(self.sidebar_visible, |this| {
                                let animation_id = self.sidebar_animation_id;
                                let opening = self.sidebar_open;

                                this.child(
                                    div()
                                        .absolute()
                                        .top_0()
                                        .left(px(if opening { -SIDEBAR_WIDTH } else { 0.0 }))
                                        .h_full()
                                        .child(self.sidebar(cx))
                                        .with_animation(
                                            SharedString::from(format!(
                                                "sidebar-slide-{}",
                                                animation_id
                                            )),
                                            Animation::new(SIDEBAR_ANIMATION_DURATION)
                                                .with_easing(ease_in_out),
                                            move |panel, progress| {
                                                let left = if opening {
                                                    -SIDEBAR_WIDTH * (1.0 - progress)
                                                } else {
                                                    -SIDEBAR_WIDTH * progress
                                                };
                                                panel.left(px(left))
                                            },
                                        ),
                                )
                            }),
                    )
                    .into_any_element()
            } else {
                div()
                    .relative()
                    .size_full()
                    .overflow_hidden()
                    .flex()
                    .flex_row()
                    .bg(rgb(0x0c1322))
                    .child(self.sidebar(cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .h_full()
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .child(self.titlebar(
                                window.is_maximized(),
                                false,
                                false,
                                compact_titlebar,
                                cx,
                            ))
                            .child(content),
                    )
                    .into_any_element()
            };

            if self.auth_transition == AuthTransition::FadingInDashboard {
                div()
                    .size_full()
                    .child(content)
                    .with_animation(
                        SharedString::from(format!(
                            "dashboard-fade-in-{}",
                            self.auth_transition_id
                        )),
                        Animation::new(AUTH_TRANSITION_DURATION).with_easing(ease_in_out),
                        |screen, progress| screen.opacity(progress),
                    )
                    .into_any_element()
            } else {
                content
            }
        };

        let show_login_titlebar = !auth_ready
            || !authenticated
            || matches!(
                self.auth_transition,
                AuthTransition::LoginSuccessNotice | AuthTransition::FadingOutLogin
            );

        let root = if show_login_titlebar {
            div()
                .relative()
                .size_full()
                .flex()
                .flex_col()
                .child(self.titlebar(
                    window.is_maximized(),
                    false,
                    true,
                    window.viewport_size().width < px(520.0),
                    cx,
                ))
                .child(div().relative().flex_1().child(screen))
        } else {
            div().relative().size_full().child(screen)
        };

        let root = if let Some(message) = self.sidebar_reaction_notice.clone() {
            root.child(
                div()
                    .absolute()
                    .top(px(18.0))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .px(px(18.0))
                            .py(px(11.0))
                            .rounded(px(8.0))
                            .bg(rgb(0x123a2a))
                            .border_1()
                            .border_color(rgb(0x2d8a5e))
                            .text_color(rgb(0xd8ffe9))
                            .text_size(px(14.0))
                            .font_family("Be Vietnam Pro")
                            .child(message),
                    ),
            )
        } else {
            root
        };

        root.child(self.error_dialog.clone()).into_any_element()
    }
}
