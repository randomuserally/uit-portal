use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::anyhow;
use chrono::{Local, Timelike};
use gpui::{
    Animation, AnimationExt, Bounds, BoxShadow, Context, Entity, Image, IntoElement,
    KeystrokeEvent, MouseButton, MouseDownEvent, MouseMoveEvent, ObjectFit, Pixels, Point, Render,
    ScrollHandle, ScrollWheelEvent, SharedString, Window, WindowControlArea, div, ease_in_out, img,
    point, prelude::*, px, rgb, rgba, svg,
};

use crate::api::{auth, maintenance};
use crate::components::error_dialog::ErrorDialog;
use crate::components::text_input::{TextInput, TextInputEvent};
use crate::custom_dashboard::{self, ActiveCardInput, DashboardState};
use crate::nav::conduct_score::ConductScorePage;
use crate::nav::dashboard::dashboard;
use crate::nav::exam_schedule::ExamSchedulePage;
use crate::nav::login::{LoginPage, release_login_image_cache};
use crate::nav::nms::NmsPage;
use crate::nav::portal_pages::PortalPage;
use crate::nav::profile::ProfilePage;
use crate::nav::score_table::ScoreTablePage;
use crate::nav::timetable::TimetablePage;
use crate::settings_view::{self, SettingsEditorState};
use crate::tabs::{SECTIONS, Tab};
use crate::template_engine::PortalDataSnapshot;
use crate::ui_assets::{
    AssetImageCache, blur_intensity_to_bucket, decode_background_image, render_icon,
};
use crate::ui_config::{
    IconSource, MediaObjectFit, PortalWidgetType, ThemeConfig, UiConfig, WidgetKind,
};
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

pub(crate) fn tab_icon(tab: Tab) -> Icon {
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
        Tab::ThongBao => Icon::Bell,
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

#[derive(Clone, Debug)]
struct DraggedTab {
    tab: Tab,
    label: String,
}

struct DragTabPreview {
    label: String,
    accent: u32,
    text_color: u32,
    font_family: String,
}

impl Render for DragTabPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(12.0))
            .py(px(7.0))
            .rounded(px(8.0))
            .bg(rgb(self.accent))
            .text_color(rgb(self.text_color))
            .text_size(px(13.0))
            .font_weight(gpui::FontWeight::MEDIUM)
            .font_family(self.font_family.clone())
            .shadow(vec![BoxShadow {
                color: rgba(0x00000066).into(),
                offset: point(px(0.0), px(4.0)),
                blur_radius: px(12.0),
                spread_radius: px(0.0),
            }])
            .child(self.label.clone())
    }
}

pub struct SidebarApp {
    pub(crate) login_page: Entity<LoginPage>,
    pub(crate) timetable_page: Entity<TimetablePage>,
    pub(crate) conduct_score_page: Entity<ConductScorePage>,
    pub(crate) score_table_page: Entity<ScoreTablePage>,
    pub(crate) exam_schedule_page: Entity<ExamSchedulePage>,
    pub(crate) nms_page: Entity<NmsPage>,
    pub(crate) portal_page: Entity<PortalPage>,
    pub(crate) profile_page: Entity<ProfilePage>,
    error_dialog: Entity<ErrorDialog>,
    last_login_error_sequence: u64,
    auth_transition: AuthTransition,
    auth_transition_id: u64,
    pub(crate) active_tab: Tab,
    displayed_tab: Tab,
    pub(crate) ui_config: UiConfig,
    pub(crate) asset_cache: AssetImageCache,
    pub(crate) settings_editor: SettingsEditorState,
    pub(crate) custom_dashboard: DashboardState,
    bg_load_generation: u64,
    active_bg_image: Option<Arc<Image>>,
    page_opacity: f32,
    page_transitioning: bool,
    current_time: String,
    pub(crate) sidebar_open: bool,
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
        let (ui_config, config_error) = match crate::ui_config::load() {
            Ok(config) => (config, None),
            Err(error) => (
                UiConfig::default(),
                Some(format!("Could not load UI configuration: {error:#}")),
            ),
        };
        let login_page = cx.new(LoginPage::new);
        let timetable_page = cx.new(TimetablePage::new);
        let conduct_score_page = cx.new(ConductScorePage::new);
        let score_table_page = cx.new(ScoreTablePage::new);
        let exam_schedule_page = cx.new(ExamSchedulePage::new);
        let nms_page = cx.new(NmsPage::new);
        let portal_page = cx.new(PortalPage::new);
        let profile_page = cx.new(ProfilePage::new);
        let error_dialog = cx.new(ErrorDialog::new);
        if let Some(error) = config_error {
            error_dialog.update(cx, |dialog, cx| dialog.report(error, cx));
        }
        cx.observe(&error_dialog, |_, _, cx| cx.notify()).detach();
        cx.observe(&timetable_page, |_, _, cx| cx.notify()).detach();
        cx.observe(&conduct_score_page, |_, _, cx| cx.notify())
            .detach();
        cx.observe(&score_table_page, |_, _, cx| cx.notify())
            .detach();
        cx.observe(&exam_schedule_page, |_, _, cx| cx.notify())
            .detach();
        cx.observe(&nms_page, |_, _, cx| cx.notify()).detach();
        cx.observe(&portal_page, |_, _, cx| cx.notify()).detach();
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
                this.exam_schedule_page
                    .update(cx, |page, cx| page.clear(cx));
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

        let settings_text_input = cx.new(TextInput::new);
        let dashboard_text_input = cx.new(TextInput::new);

        cx.subscribe(
            &settings_text_input,
            |this, _, event: &TextInputEvent, cx| match event {
                TextInputEvent::Changed => {
                    this.settings_editor.input_error = None;
                    cx.notify();
                }
                TextInputEvent::Submit => {
                    settings_view::commit_active_input(this, cx);
                }
                TextInputEvent::Cancel => {
                    this.settings_editor.cancel_input();
                    cx.notify();
                }
            },
        )
        .detach();

        cx.subscribe(
            &dashboard_text_input,
            |this, _, event: &TextInputEvent, cx| match event {
                TextInputEvent::Changed => {
                    custom_dashboard::sync_live_template_buffer(this, cx);
                }
                TextInputEvent::Submit => {
                    custom_dashboard::commit_active_card_input(this, cx);
                }
                TextInputEvent::Cancel => {
                    if this.custom_dashboard.active_input
                        == Some(ActiveCardInput::TemplateContent)
                    {
                        custom_dashboard::commit_active_card_input(this, cx);
                    } else {
                        this.custom_dashboard.clear_input();
                        cx.notify();
                    }
                }
            },
        )
        .detach();

        let mut app = Self {
            current_time: Local::now().format("%H:%M").to_string(),
            login_page,
            timetable_page,
            conduct_score_page,
            score_table_page,
            exam_schedule_page,
            nms_page,
            portal_page,
            profile_page,
            error_dialog,
            last_login_error_sequence: 0,
            auth_transition: AuthTransition::Login,
            auth_transition_id: 0,
            active_tab: Tab::default(),
            displayed_tab: Tab::default(),
            ui_config,
            asset_cache: AssetImageCache::default(),
            settings_editor: SettingsEditorState::new(settings_text_input),
            custom_dashboard: DashboardState::new(cx.focus_handle(), dashboard_text_input),
            bg_load_generation: 0,
            active_bg_image: None,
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

        cx.observe_keystrokes(|this, event: &KeystrokeEvent, _, cx| {
            if event.keystroke.key == "escape" && crate::pin_menu::active(cx).is_some() {
                crate::pin_menu::clear(cx);
                cx.notify();
                return;
            }
            let mods = event.keystroke.modifiers;
            if mods.control && mods.shift && event.keystroke.key.eq_ignore_ascii_case("r") {
                this.reset_ui_to_default(cx);
            }
        })
        .detach();

        crate::pin_menu::init(cx.entity().downgrade(), app.ui_config.experimental_enabled, cx);
        crate::ui_config::set_global_surface_opacity(
            ThemeConfig::effective(&app.ui_config).surface_opacity,
        );
        app.ensure_background_image_loaded(cx);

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

    pub(crate) fn close_sidebar(&mut self, cx: &mut Context<Self>) {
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
    ) -> impl IntoElement + use<> {
        let is_macos = cfg!(target_os = "macos");
        let theme = ThemeConfig::effective(&self.ui_config);
        let customized = self.ui_config.experimental_enabled && !login;
        let has_bg = customized && self.active_bg_image.is_some();
        let title_bg_hex = if customized {
            theme.titlebar_background()
        } else {
            crate::ui_config::HexColor::new(0x101a2a)
        };
        let border_hex = if customized {
            theme.border_color.as_u32()
        } else {
            0x0d3d52
        };
        let title_color = rgb(if customized {
            theme.text_primary.as_u32()
        } else {
            0xe4f0f4
        });
        let icon_color = rgb(if customized {
            theme.text_secondary.as_u32()
        } else {
            0xb7d4df
        });
        let font_family = if customized {
            theme.font_family.clone()
        } else {
            "Be Vietnam Pro".to_owned()
        };
        let title_text = if login {
            "UIT-P Client".to_owned()
        } else if customized {
            self.ui_config.sidebar.display_label(self.active_tab)
        } else {
            self.active_tab.label().to_owned()
        };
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
            .bg(if has_bg {
                rgba(title_bg_hex.with_alpha(0.84))
            } else {
                rgb(title_bg_hex.as_u32()).into()
            })
            .border_b_1()
            .border_color(rgb(border_hex))
            .font_family(font_family)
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
                            .child(title_text),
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

    fn show_notice(&mut self, message: String, cx: &mut Context<Self>) {
        self.sidebar_reaction_notice = Some(message);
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

    pub(crate) fn select_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if tab == Tab::TrangCuaToi && !self.ui_config.experimental_enabled {
            return;
        }
        let previous_tab = self.active_tab;
        let changed = self.active_tab != tab;
        if previous_tab == Tab::TrangCuaToi && changed {
            self.custom_dashboard.reset_transient();
        }
        self.active_tab = tab;
        if tab == Tab::TrangCuaToi {
            // Auto-hide the sidebar into the detached hamburger drawer when entering Trang của tôi.
            if !self.sidebar_open {
                self.sidebar_open = true;
                self.sidebar_visible = true;
            }
            self.close_sidebar(cx);
            self.ensure_dashboard_data_loaded(cx);
        } else if previous_tab == Tab::TrangCuaToi {
            self.sidebar_open = false;
            self.sidebar_visible = false;
            self.sidebar_close_started_at = None;
            self.sidebar_animation_id = self.sidebar_animation_id.wrapping_add(1);
        }
        if tab == Tab::CaiDat {
            if self.active_indicator.visible && self.active_indicator.target_opacity > 0.0 {
                self.active_indicator.target_opacity = 0.0;
                self.indicator_animating = true;
            }
        } else if let Some((target_y, target_h)) = self.tab_layouts.borrow().relative_rect(tab) {
            if self.active_indicator.visible {
                self.active_indicator.set_target(target_y, target_h);
                self.active_indicator.target_opacity = 1.0;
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
        } else if tab == Tab::LichThi {
            self.exam_schedule_page
                .update(cx, |page, cx| page.load_if_empty(cx));
        } else if tab == Tab::HoSoCaNhan {
            self.profile_page
                .update(cx, |page, cx| page.load_if_idle(cx));
        } else if crate::api::portal_pages::handles(tab) {
            self.portal_page.update(cx, |page, cx| page.show(tab, cx));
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

    pub(crate) fn persist_ui_config(&mut self, cx: &mut Context<Self>) {
        self.ui_config.sanitize();
        crate::ui_config::set_global_surface_opacity(
            ThemeConfig::effective(&self.ui_config).surface_opacity,
        );
        if let Err(error) = crate::ui_config::save(&self.ui_config) {
            self.error_dialog.update(cx, |dialog, cx| {
                dialog.report(format!("Could not save ui_config.json: {error:#}"), cx)
            });
            return;
        }
        self.tab_layouts.borrow_mut().tabs.clear();
        cx.notify();
    }

    pub(crate) fn current_background_image(&self) -> Option<Arc<Image>> {
        if !self.ui_config.experimental_enabled || self.ui_config.background.image_asset.is_none() {
            return None;
        }
        self.active_bg_image.clone()
    }

    pub(crate) fn ensure_background_image_loaded(&mut self, cx: &mut Context<Self>) {
        if !self.ui_config.experimental_enabled {
            self.active_bg_image = None;
            return;
        }
        let Some(asset_path) = self.ui_config.background.image_asset.clone() else {
            self.active_bg_image = None;
            return;
        };

        let bucket = blur_intensity_to_bucket(self.ui_config.background.blur_intensity);
        if self.asset_cache.has_background_entry(&asset_path, bucket) {
            self.active_bg_image = self.asset_cache.get_cached_background(&asset_path, bucket);
            return;
        }

        self.bg_load_generation = self.bg_load_generation.wrapping_add(1);
        let generation = self.bg_load_generation;
        cx.spawn(async move |this, cx| {
            let asset_for_decode = asset_path.clone();
            let decoded = cx
                .background_executor()
                .spawn(async move { decode_background_image(&asset_for_decode, bucket) })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.asset_cache
                    .insert_background(asset_path, bucket, decoded.clone());
                if this.bg_load_generation == generation {
                    this.active_bg_image = decoded;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn pick_and_cache_asset(
        title: &'static str,
        filter_name: &'static str,
        extensions: &'static [&'static str],
    ) -> tokio::sync::oneshot::Receiver<Option<anyhow::Result<PathBuf>>> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        // Run rfd::FileDialog on a fresh OS thread so Windows COM initializes as STA
        // (GPUI's background_executor threads use MTA, causing CoInitializeEx STA to fail).
        let spawn_result = std::thread::Builder::new()
            .name("uit-file-dialog".to_owned())
            .spawn(move || {
                let picked = rfd::FileDialog::new()
                    .set_title(title)
                    .add_filter(filter_name, extensions)
                    .pick_file()
                    .map(|path| crate::ui_config::cache_asset_file(&path));
                let _ = tx.send(picked);
            });
        if let Err(error) = spawn_result {
            eprintln!("UIT-P Client: failed to spawn file dialog thread: {error}");
        }
        rx
    }

    /// Runs a native file dialog on its own OS thread (see `pick_and_cache_asset`).
    fn run_dialog<T: Send + 'static>(
        job: impl FnOnce() -> Option<T> + Send + 'static,
    ) -> tokio::sync::oneshot::Receiver<Option<T>> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let spawned = std::thread::Builder::new()
            .name("uit-file-dialog".to_owned())
            .spawn(move || {
                let _ = tx.send(job());
            });
        if let Err(error) = spawned {
            eprintln!("UIT-P Client: failed to spawn file dialog thread: {error}");
        }
        rx
    }

    fn save_theme_file(&mut self, title: &'static str, body: String, cx: &mut Context<Self>) {
        let receiver = Self::run_dialog(move || {
            let path = rfd::FileDialog::new()
                .set_title(title)
                .set_file_name("uit-ui-pack.json")
                .add_filter("Theme JSON", &["json"])
                .save_file()?;
            Some(std::fs::write(&path, body).map(|_| path))
        });
        cx.spawn(async move |this, cx| {
            let Ok(Some(result)) = receiver.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| match result {
                Ok(path) => this.show_notice(format!("Đã lưu {}", path.display()), cx),
                Err(error) => this.error_dialog.update(cx, |dialog, cx| {
                    dialog.report(format!("Không thể lưu tệp theme: {error}"), cx)
                }),
            });
        })
        .detach();
    }

    pub(crate) fn export_theme(&mut self, cx: &mut Context<Self>) {
        let body = crate::ui_config::pack_to_json(&self.ui_config);
        self.save_theme_file("Xuất gói giao diện", body, cx);
    }

    pub(crate) fn save_theme_sample(&mut self, cx: &mut Context<Self>) {
        let body = crate::ui_config::pack_to_json(&crate::ui_config::UiConfig::default());
        self.save_theme_file("Tải tệp gói giao diện mẫu", body, cx);
    }

    pub(crate) fn import_theme(&mut self, cx: &mut Context<Self>) {
        let receiver = Self::run_dialog(|| {
            let path = rfd::FileDialog::new()
                .set_title("Nhập gói giao diện")
                .add_filter("Theme JSON", &["json"])
                .pick_file()?;
            Some(std::fs::read_to_string(&path))
        });
        cx.spawn(async move |this, cx| {
            let Ok(Some(result)) = receiver.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                let parsed = result.map_err(anyhow::Error::from).and_then(|text| {
                    crate::ui_config::apply_pack_json(&this.ui_config, &text)
                });
                match parsed {
                    Ok((config, parts)) => {
                        this.ui_config = config;
                        this.persist_ui_config(cx);
                        let mut message = format!("Đã nhập: {}.", parts.join(", "));
                        if !this.ui_config.experimental_enabled {
                            message.push_str(" Bật chế độ thử nghiệm để áp dụng.");
                        }
                        this.show_notice(message, cx);
                    }
                    Err(error) => this.error_dialog.update(cx, |dialog, cx| {
                        dialog.report(format!("Không thể nhập gói giao diện: {error:#}"), cx)
                    }),
                }
            });
        })
        .detach();
    }

    pub(crate) fn pick_background_image(&mut self, cx: &mut Context<Self>) {
        let receiver = Self::pick_and_cache_asset(
            "Chọn ảnh nền ứng dụng",
            "Hình ảnh",
            &["png", "jpg", "jpeg", "webp"],
        );
        cx.spawn(async move |this, cx| {
            let Ok(Some(result)) = receiver.await else {
                return;
            };

            let _ = this.update(cx, |this, cx| match result {
                Ok(relative_path) => {
                    this.ui_config.background.image_asset = Some(relative_path);
                    this.persist_ui_config(cx);
                    this.ensure_background_image_loaded(cx);
                    this.show_notice("Đã cập nhật ảnh nền.".to_owned(), cx);
                }
                Err(error) => {
                    this.error_dialog.update(cx, |dialog, cx| {
                        dialog.report(format!("Không thể lưu ảnh nền: {error:#}"), cx)
                    });
                }
            });
        })
        .detach();
    }

    pub(crate) fn clear_background_image(&mut self, cx: &mut Context<Self>) {
        self.ui_config.background.image_asset = None;
        self.active_bg_image = None;
        self.bg_load_generation = self.bg_load_generation.wrapping_add(1);
        self.persist_ui_config(cx);
    }

    pub(crate) fn pick_custom_tab_icon(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if tab == Tab::CaiDat {
            return;
        }
        let receiver = Self::pick_and_cache_asset(
            "Chọn biểu tượng tùy chỉnh",
            "Biểu tượng & Ảnh",
            &["png", "jpg", "jpeg", "webp", "svg", "ico"],
        );
        cx.spawn(async move |this, cx| {
            let Ok(Some(result)) = receiver.await else {
                return;
            };

            let _ = this.update(cx, |this, cx| match result {
                Ok(relative_path) => {
                    this.asset_cache.invalidate_icon(&relative_path);
                    this.ui_config
                        .sidebar
                        .set_tab_icon(tab, Some(IconSource::CustomImage(relative_path)));
                    this.settings_editor.icon_picker_tab = None;
                    this.persist_ui_config(cx);
                    this.show_notice("Đã cập nhật biểu tượng.".to_owned(), cx);
                }
                Err(error) => {
                    this.error_dialog.update(cx, |dialog, cx| {
                        dialog.report(format!("Không thể lưu biểu tượng: {error:#}"), cx)
                    });
                }
            });
        })
        .detach();
    }

    pub(crate) fn portal_data_snapshot(&self, cx: &gpui::App) -> PortalDataSnapshot {
        let login = self.login_page.read(cx);
        let timetable = self.timetable_page.read(cx);
        let score = self.score_table_page.read(cx);
        let conduct = self.conduct_score_page.read(cx);
        let nms = self.nms_page.read(cx);
        let profile = self.profile_page.read(cx);

        PortalDataSnapshot {
            student_name: login.student_name().to_owned(),
            student_id: login.student_id().to_owned(),
            student_class: login.student_class().to_owned(),
            major: login.major().to_owned(),
            student_photo: login.student_photo(),
            school_email: profile.profile().and_then(|p| p.school_email.clone()),
            dashboard_stats: login.dashboard_stats(),
            today_timetable: timetable.today_summary(),
            score_table: score.report().cloned(),
            score_loading: score.is_loading(),
            score_error: score.error().map(str::to_owned),
            conduct_score: conduct.report().cloned(),
            conduct_loading: conduct.is_loading(),
            conduct_error: conduct.error().map(str::to_owned),
            nms: nms.snapshot().cloned(),
            nms_loading: nms.is_loading(),
            nms_error: nms.error().map(str::to_owned),
        }
    }

    pub(crate) fn ensure_dashboard_data_loaded(&mut self, cx: &mut Context<Self>) {
        let mut need_timetable = false;
        let mut need_score = false;
        let mut need_conduct = false;
        let mut need_nms = false;
        let mut need_profile = false;

        for w in &self.ui_config.dashboard.widgets {
            match &w.kind {
                WidgetKind::PortalData { widget } => match widget {
                    PortalWidgetType::TodayTimetable => need_timetable = true,
                    PortalWidgetType::ScoreTable | PortalWidgetType::CtdtProgress => {
                        need_score = true
                    }
                    PortalWidgetType::ConductScore => need_conduct = true,
                    PortalWidgetType::Bandwidth
                    | PortalWidgetType::BandwidthDaily
                    | PortalWidgetType::BandwidthStats
                    | PortalWidgetType::BandwidthSessions => need_nms = true,
                    PortalWidgetType::StudentHeader
                    | PortalWidgetType::StatCumulativeGpa
                    | PortalWidgetType::StatAccumulatedCredits
                    | PortalWidgetType::StatConductScore
                    | PortalWidgetType::StatPrevSemesterGpa
                    | PortalWidgetType::SchoolAnnouncements
                    | PortalWidgetType::PendingServices
                    | PortalWidgetType::AcademicAdvisor
                    | PortalWidgetType::GpaTrend
                    | PortalWidgetType::ExamSchedule
                    | PortalWidgetType::Tuition => {}
                },
                WidgetKind::TemplateCard { content } => {
                    if content.contains("{timetable.") {
                        need_timetable = true;
                    }
                    if content.contains("{score_board.") {
                        need_score = true;
                    }
                    if content.contains("{training.") {
                        need_conduct = true;
                    }
                    if content.contains("{bandwidth.") {
                        need_nms = true;
                    }
                    if content.contains("{student.email}") {
                        need_profile = true;
                    }
                }
                WidgetKind::MediaCard { .. } => {}
            }
        }

        if need_timetable {
            self.timetable_page.update(cx, |p, cx| p.load_if_empty(cx));
        }
        if need_score {
            self.score_table_page.update(cx, |p, cx| p.load(cx));
        }
        if need_conduct {
            self.conduct_score_page
                .update(cx, |p, cx| p.load_if_empty(cx));
        }
        if need_nms && self.nms_page.read(cx).snapshot().is_none() {
            self.nms_page.update(cx, |p, cx| p.load_once(cx));
        }
        if need_profile {
            self.profile_page.update(cx, |p, cx| p.load_if_idle(cx));
        }
    }

    pub(crate) fn pick_media_card_image(&mut self, widget_id: String, cx: &mut Context<Self>) {
        let receiver = Self::pick_and_cache_asset(
            "Chọn hình ảnh / GIF cho thẻ",
            "Hình ảnh & GIF",
            &["png", "jpg", "jpeg", "webp", "gif", "svg"],
        );
        cx.spawn(async move |this, cx| {
            let Ok(Some(result)) = receiver.await else {
                return;
            };

            let _ = this.update(cx, |this, cx| match result {
                Ok(relative_path) => {
                    this.asset_cache.invalidate_media(&relative_path);
                    if let Some(widget) = this
                        .ui_config
                        .dashboard
                        .widgets
                        .iter_mut()
                        .find(|w| w.id == widget_id)
                        && let WidgetKind::MediaCard { asset_path, .. } = &mut widget.kind
                    {
                        *asset_path = relative_path;
                    }
                    this.persist_ui_config(cx);
                    this.show_notice("Đã cập nhật ảnh thẻ.".to_owned(), cx);
                }
                Err(error) => {
                    this.error_dialog.update(cx, |dialog, cx| {
                        dialog.report(format!("Không thể lưu ảnh thẻ: {error:#}"), cx)
                    });
                }
            });
        })
        .detach();
    }

    pub(crate) fn attach_dropped_media_file(
        &mut self,
        widget_id: Option<String>,
        source_path: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let ext = source_path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg") {
            self.show_notice(
                "Định dạng không hỗ trợ (hỗ trợ PNG, JPG, WebP, GIF, SVG).".to_owned(),
                cx,
            );
            return;
        }

        let fallback_title = source_path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Thẻ hình ảnh")
            .to_owned();

        match crate::ui_config::cache_asset_file(&source_path) {
            Ok(relative_path) => {
                self.asset_cache.invalidate_media(&relative_path);
                if let Some(id) = widget_id {
                    if let Some(widget) = self
                        .ui_config
                        .dashboard
                        .widgets
                        .iter_mut()
                        .find(|w| w.id == id)
                        && let WidgetKind::MediaCard { asset_path, .. } = &mut widget.kind
                    {
                        *asset_path = relative_path;
                    }
                    self.persist_ui_config(cx);
                    self.show_notice("Đã cập nhật ảnh thẻ.".to_owned(), cx);
                } else {
                    let id = self.ui_config.dashboard.add_widget(
                        fallback_title,
                        WidgetKind::MediaCard {
                            asset_path: relative_path,
                            object_fit: MediaObjectFit::Cover,
                            overlay_text: None,
                        },
                    );
                    self.custom_dashboard.selected_widget_id = Some(id);
                    self.persist_ui_config(cx);
                    self.show_notice("Đã thêm thẻ ảnh mới.".to_owned(), cx);
                }
            }
            Err(error) => {
                self.error_dialog.update(cx, |dialog, cx| {
                    dialog.report(format!("Không thể lưu tệp ảnh kéo thả: {error:#}"), cx)
                });
            }
        }
    }

    pub(crate) fn pick_custom_widget_icon(&mut self, widget_id: String, cx: &mut Context<Self>) {
        let receiver = Self::pick_and_cache_asset(
            "Chọn biểu tượng thẻ",
            "Biểu tượng & Ảnh",
            &["png", "jpg", "jpeg", "webp", "svg", "ico"],
        );
        cx.spawn(async move |this, cx| {
            let Ok(Some(result)) = receiver.await else {
                return;
            };

            let _ = this.update(cx, |this, cx| match result {
                Ok(relative_path) => {
                    this.asset_cache.invalidate_icon(&relative_path);
                    if let Some(widget) = this
                        .ui_config
                        .dashboard
                        .widgets
                        .iter_mut()
                        .find(|w| w.id == widget_id)
                    {
                        widget.icon = Some(IconSource::CustomImage(relative_path));
                    }
                    this.custom_dashboard.icon_picker_open = false;
                    this.persist_ui_config(cx);
                    this.show_notice("Đã cập nhật biểu tượng thẻ.".to_owned(), cx);
                }
                Err(error) => {
                    this.error_dialog.update(cx, |dialog, cx| {
                        dialog.report(format!("Không thể lưu biểu tượng thẻ: {error:#}"), cx)
                    });
                }
            });
        })
        .detach();
    }

    pub(crate) fn pin_portal_widget_to_dashboard(
        &mut self,
        widget: PortalWidgetType,
        title: String,
        open_dashboard: bool,
        cx: &mut Context<Self>,
    ) {
        crate::pin_menu::clear(cx);
        if !self.ui_config.experimental_enabled {
            cx.notify();
            return;
        }
        let id = self
            .ui_config
            .dashboard
            .add_widget(title.clone(), WidgetKind::PortalData { widget });
        self.custom_dashboard.selected_widget_id = Some(id);
        self.ensure_dashboard_data_loaded(cx);
        self.persist_ui_config(cx);

        let dest_name = self.ui_config.sidebar.display_label(Tab::TrangCuaToi);
        self.show_notice(format!("Đã thêm \"{title}\" vào {dest_name}!"), cx);
        if open_dashboard {
            self.select_tab(Tab::TrangCuaToi, cx);
        }
    }

    pub(crate) fn toggle_customization(&mut self, cx: &mut Context<Self>) {
        let mut next_config = self.ui_config.clone();
        next_config.experimental_enabled = !next_config.experimental_enabled;
        if let Err(error) = crate::ui_config::save(&next_config) {
            self.error_dialog.update(cx, |dialog, cx| {
                dialog.report(format!("Could not save ui_config.json: {error:#}"), cx)
            });
            return;
        }
        self.ui_config = next_config;
        crate::pin_menu::set_enabled(self.ui_config.experimental_enabled, cx);
        crate::ui_config::set_global_surface_opacity(
            ThemeConfig::effective(&self.ui_config).surface_opacity,
        );
        self.settings_editor.reset();
        self.custom_dashboard.reset_transient();
        self.custom_dashboard.selected_widget_id = None;
        self.custom_dashboard.inspector_open = false;
        self.tab_layouts.borrow_mut().tabs.clear();
        self.ensure_background_image_loaded(cx);
        if !self.ui_config.experimental_enabled && self.active_tab == Tab::TrangCuaToi {
            self.select_tab(Tab::TrangChu, cx);
            return;
        }
        cx.notify();
    }

    pub(crate) fn reset_ui_to_default(&mut self, cx: &mut Context<Self>) {
        match crate::ui_config::reset_to_default() {
            Ok(default_config) => {
                self.ui_config = default_config;
                crate::pin_menu::set_enabled(self.ui_config.experimental_enabled, cx);
                crate::ui_config::set_global_surface_opacity(
                    ThemeConfig::effective(&self.ui_config).surface_opacity,
                );
                self.settings_editor.reset();
                self.custom_dashboard.reset_transient();
                self.custom_dashboard.selected_widget_id = None;
                self.custom_dashboard.inspector_open = false;
                self.asset_cache.clear();
                self.active_bg_image = None;
                self.bg_load_generation = self.bg_load_generation.wrapping_add(1);
                self.tab_layouts.borrow_mut().tabs.clear();
                if self.active_tab == Tab::TrangCuaToi {
                    self.select_tab(Tab::TrangChu, cx);
                }
                self.show_notice("Đã đặt lại giao diện về mặc định.".to_owned(), cx);
            }
            Err(error) => {
                self.error_dialog.update(cx, |dialog, cx| {
                    dialog.report(format!("Could not reset UI configuration: {error:#}"), cx)
                });
            }
        }
    }

    fn settings_page(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        settings_view::render_settings_page(self, cx)
    }

    fn custom_page(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        custom_dashboard::render_custom_dashboard(self, cx)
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

    fn is_active_tab_visible_in_scroll(&self) -> bool {
        if self.active_tab == Tab::CaiDat {
            return false;
        }
        if self.active_tab == Tab::TrangCuaToi {
            return self.ui_config.experimental_enabled;
        }
        if !self.ui_config.experimental_enabled {
            return true;
        }
        self.ui_config
            .sidebar
            .groups
            .iter()
            .any(|group| !group.collapsed && group.tabs.contains(&self.active_tab))
    }

    fn step_tab_indicators(&mut self, window: &mut Window, sidebar_shown: bool) {
        if let Some(pos) = self.last_sidebar_mouse_pos {
            self.sync_hover_target_from_point(pos);
        }

        if sidebar_shown {
            if !self.is_active_tab_visible_in_scroll() {
                if self.active_indicator.visible && self.active_indicator.target_opacity > 0.0 {
                    self.active_indicator.target_opacity = 0.0;
                    self.indicator_animating = true;
                }
            } else if let Some((target_y, target_h)) =
                self.tab_layouts.borrow().relative_rect(self.active_tab)
            {
                if !self.active_indicator.visible {
                    self.active_indicator.snap_to(target_y, target_h);
                    self.active_indicator.opacity = 1.0;
                    self.active_indicator.target_opacity = 1.0;
                } else if (self.active_indicator.target_y - target_y).abs() >= 0.1
                    || (self.active_indicator.target_h - target_h).abs() >= 0.1
                    || self.active_indicator.target_opacity < 1.0
                {
                    self.active_indicator.set_target(target_y, target_h);
                    self.active_indicator.target_opacity = 1.0;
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
        self.portal_page.update(cx, |page, cx| page.clear(cx));
        self.nms_page
            .update(cx, |page, cx| page.set_active(false, cx));
        self.set_maintenance_active(false, cx);
        self.auth_transition_id = self.auth_transition_id.wrapping_add(1);
        self.auth_transition = AuthTransition::Login;
        self.login_page
            .update(cx, |page, cx| page.logout(window, cx));
        cx.notify();
    }

    fn nav_button(
        &mut self,
        tab: Tab,
        group_id: Option<&str>,
        theme: &ThemeConfig,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let is_active = self.active_tab == tab;
        let experimental = self.ui_config.experimental_enabled;
        let accent = theme.primary_accent.as_u32();
        let active_text = theme.active_text_on_accent().as_u32();
        let idle_text = theme.text_primary.as_u32();

        let (bg_color, text_hex) = if is_active {
            let fallback_bg = if self.active_indicator.visible {
                rgba(0x00000000)
            } else {
                rgb(accent).into()
            };
            (fallback_bg, active_text)
        } else {
            (rgba(0x00000000), idle_text)
        };

        let default_icon = tab_icon(tab);
        let icon_element = if experimental {
            let icon_source = self
                .ui_config
                .sidebar
                .icon_for_tab(tab, default_icon.name());
            render_icon(
                &icon_source,
                default_icon,
                18.0,
                text_hex,
                &mut self.asset_cache,
            )
        } else {
            let icon_state = if is_active { "active" } else { "idle" };
            let icon_path = format!("lucide-icons/{}-{}.svg", default_icon.name(), icon_state);
            svg()
                .path(icon_path)
                .text_color(rgb(text_hex))
                .w(px(16.0))
                .h(px(16.0))
                .flex_shrink_0()
                .into_any_element()
        };

        let label = if experimental {
            self.ui_config.sidebar.display_label(tab)
        } else {
            tab.label().to_owned()
        };
        let font_family = if experimental {
            theme.font_family.clone()
        } else {
            "Be Vietnam Pro".to_owned()
        };

        let draggable = experimental && group_id.is_some() && tab != Tab::CaiDat && tab != Tab::TrangCuaToi;
        let drop_group_id = group_id.map(str::to_owned);
        let drag_label = label.clone();
        let drag_font = font_family.clone();

        let mut item = div()
            .font_family(font_family)
            .id(SharedString::from(format!("tab-{:?}", tab)))
            .w_full()
            .px(px(12.0))
            .py(px(8.0))
            .rounded(px(8.0))
            .bg(bg_color)
            .text_color(rgb(text_hex))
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
            .child(icon_element)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(label),
            );

        if draggable {
            item = item
                .child(
                    svg()
                        .path("lucide-icons/grip-vertical-themed.svg")
                        .w(px(13.0))
                        .h(px(13.0))
                        .text_color(rgba(theme.text_secondary.with_alpha(0.55)))
                        .flex_shrink_0(),
                )
                .on_drag(
                    DraggedTab {
                        tab,
                        label: drag_label,
                    },
                    move |dragged, _, _, cx| {
                        cx.new(|_| DragTabPreview {
                            label: dragged.label.clone(),
                            accent,
                            text_color: active_text,
                            font_family: drag_font.clone(),
                        })
                    },
                )
                .drag_over::<DraggedTab>(move |style, _, _, _| {
                    style.border_t_2().border_color(rgb(accent))
                });

            if let Some(target_group_id) = drop_group_id {
                item = item.on_drop(cx.listener(move |this, dragged: &DraggedTab, _, cx| {
                    this.ui_config.sidebar.move_tab_to_group(
                        dragged.tab,
                        &target_group_id,
                        Some(tab),
                    );
                    this.persist_ui_config(cx);
                }));
            }
        }

        item.into_any_element()
    }

    fn sidebar(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let experimental = self.ui_config.experimental_enabled;
        let theme = ThemeConfig::effective(&self.ui_config);
        let has_bg = experimental && self.active_bg_image.is_some();
        let sidebar_bg_hex = theme.app_background;
        let border_hex = if experimental {
            theme.border_color.as_u32()
        } else {
            0x0d3d52
        };
        let header_color = if experimental {
            theme.text_secondary.as_u32()
        } else {
            0xb7d4df
        };
        let accent = theme.primary_accent.as_u32();
        let hover_accent = if experimental {
            theme.hover_accent().as_u32()
        } else {
            0x0a394d
        };
        let font_family = if experimental {
            theme.font_family.clone()
        } else {
            "Be Vietnam Pro".to_owned()
        };

        let mut list_container = div()
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .font_family(font_family.clone())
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
                this.child(self.hover_indicator.render(hover_accent))
            })
            .when(self.active_indicator.visible, |this| {
                this.child(self.active_indicator.render(accent))
            });

        if experimental {
            let tab_layouts = Rc::clone(&self.tab_layouts);
            let personal_btn = self.nav_button(Tab::TrangCuaToi, None, &theme, cx);
            list_container = list_container.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .mt(px(4.0))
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
                            .text_color(rgb(header_color))
                            .child("CÁ NHÂN"),
                    )
                    .child(personal_btn),
            );

            let groups = self.ui_config.sidebar.groups.clone();
            for group in groups {
                let group_id = group.id.clone();
                let group_id_toggle = group_id.clone();
                let group_id_drop = group_id.clone();
                let group_id_empty_drop = group_id.clone();
                let group_tabs = group.tabs.clone();
                let collapsed = group.collapsed;
                let tab_layouts = Rc::clone(&self.tab_layouts);

                let mut group_el = div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .mt(px(12.0))
                    .on_children_prepainted(move |bounds, _, _| {
                        let mut layouts = tab_layouts.borrow_mut();
                        if collapsed {
                            for &tab in &group_tabs {
                                layouts.tabs.remove(&tab);
                            }
                        } else {
                            for (&tab, &bound) in group_tabs.iter().zip(bounds.iter().skip(1)) {
                                layouts.tabs.insert(tab, bound);
                            }
                        }
                    })
                    .child(
                        div()
                            .id(SharedString::from(format!("sidebar-group-hdr-{}", group.id)))
                            .px(px(10.0))
                            .py(px(4.0))
                            .rounded(px(6.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(6.0))
                            .cursor_pointer()
                            .hover(move |style| style.bg(rgba(theme.border_color.with_alpha(0.35))))
                            .drag_over::<DraggedTab>(move |style, _, _, _| {
                                style
                                    .bg(rgba(theme.primary_accent.with_alpha(0.25)))
                                    .border_1()
                                    .border_color(rgb(accent))
                            })
                            .on_drop(cx.listener(move |this, dragged: &DraggedTab, _, cx| {
                                this.ui_config.sidebar.move_tab_to_group(
                                    dragged.tab,
                                    &group_id_drop,
                                    None,
                                );
                                this.persist_ui_config(cx);
                            }))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.ui_config
                                        .sidebar
                                        .toggle_group_collapsed(&group_id_toggle);
                                    this.persist_ui_config(cx);
                                }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(px(11.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgb(header_color))
                                    .child(group.label.clone()),
                            )
                            .child(
                                svg()
                                    .path(if collapsed {
                                        "lucide-icons/chevron-right-themed.svg"
                                    } else {
                                        "lucide-icons/chevron-down-themed.svg"
                                    })
                                    .w(px(13.0))
                                    .h(px(13.0))
                                    .text_color(rgb(header_color))
                                    .flex_shrink_0(),
                            ),
                    );

                if !collapsed {
                    if group.tabs.is_empty() {
                        group_el = group_el.child(
                            div()
                                .id(SharedString::from(format!("sidebar-empty-{}", group.id)))
                                .px(px(12.0))
                                .py(px(8.0))
                                .rounded(px(6.0))
                                .border_1()
                                .border_color(rgba(theme.border_color.with_alpha(0.5)))
                                .text_size(px(11.0))
                                .text_color(rgba(theme.text_secondary.with_alpha(0.75)))
                                .drag_over::<DraggedTab>(move |style, _, _, _| {
                                    style
                                        .bg(rgba(theme.primary_accent.with_alpha(0.25)))
                                        .border_color(rgb(accent))
                                })
                                .on_drop(cx.listener(move |this, dragged: &DraggedTab, _, cx| {
                                    this.ui_config.sidebar.move_tab_to_group(
                                        dragged.tab,
                                        &group_id_empty_drop,
                                        None,
                                    );
                                    this.persist_ui_config(cx);
                                }))
                                .child("Kéo mục vào nhóm này..."),
                        );
                    } else {
                        for &tab in &group.tabs {
                            let btn = self.nav_button(tab, Some(&group_id), &theme, cx);
                            group_el = group_el.child(btn);
                        }
                    }
                }

                list_container = list_container.child(group_el);
            }
        } else {
            for (header, tabs) in SECTIONS {
                let tab_layouts = Rc::clone(&self.tab_layouts);
                let mut section_el = div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .mt(px(12.0))
                    .on_children_prepainted(move |bounds, _, _| {
                        let mut layouts = tab_layouts.borrow_mut();
                        for (&tab, &bound) in tabs.iter().zip(bounds.iter().skip(1)) {
                            layouts.tabs.insert(tab, bound);
                        }
                    })
                    .child(
                        div()
                            .px(px(12.0))
                            .pb(px(4.0))
                            .text_size(px(11.0))
                            .text_color(rgb(header_color))
                            .child(*header),
                    );
                for &tab in *tabs {
                    let btn = self.nav_button(tab, None, &theme, cx);
                    section_el = section_el.child(btn);
                }
                list_container = list_container.child(section_el);
            }
        }

        let footer = self.pinned_settings_footer(&theme, has_bg, cx);

        div()
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .bg(if has_bg {
                rgba(sidebar_bg_hex.with_alpha(0.84))
            } else {
                rgb(sidebar_bg_hex.as_u32()).into()
            })
            .border_r_1()
            .border_color(rgb(border_hex))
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
                        .bg(rgb(theme.titlebar_background().as_u32()))
                        .border_b_1()
                        .border_color(rgb(border_hex)),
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
                    .child(list_container),
            )
            .child(footer)
            .into_any_element()
    }

    fn pinned_settings_footer(
        &self,
        theme: &ThemeConfig,
        has_bg: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let experimental = self.ui_config.experimental_enabled;
        let is_active = self.active_tab == Tab::CaiDat;
        let accent = theme.primary_accent.as_u32();
        let hover_accent = if experimental {
            theme.hover_accent().as_u32()
        } else {
            0x0a394d
        };
        let border_hex = if experimental {
            theme.border_color.as_u32()
        } else {
            0x0d3d52
        };
        let text_hex = if is_active {
            theme.active_text_on_accent().as_u32()
        } else {
            theme.text_primary.as_u32()
        };
        let font_family = if experimental {
            theme.font_family.clone()
        } else {
            "Be Vietnam Pro".to_owned()
        };

        div()
            .flex_shrink_0()
            .px(px(12.0))
            .py(px(10.0))
            .border_t_1()
            .border_color(rgb(border_hex))
            .bg(if has_bg {
                rgba(theme.app_background.with_alpha(0.84))
            } else {
                rgb(theme.app_background.as_u32()).into()
            })
            .child(
                div()
                    .font_family(font_family)
                    .id("tab-CaiDat-pinned")
                    .w_full()
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(8.0))
                    .bg(if is_active {
                        rgb(accent).into()
                    } else {
                        rgba(0x00000000)
                    })
                    .when(!is_active, |this| {
                        this.hover(move |style| style.bg(rgb(hover_accent)))
                    })
                    .text_color(rgb(text_hex))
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
                        cx.listener(|this, _, _, cx| {
                            this.notify_sidebar_reaction(cx);
                            this.select_tab(Tab::CaiDat, cx);
                        }),
                    )
                    .child(
                        svg()
                            .path(format!("lucide-icons/{}-themed.svg", tab_icon(Tab::CaiDat).name()))
                            .text_color(rgb(text_hex))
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
                            .child(Tab::CaiDat.label()),
                    ),
            )
    }
}

impl Render for SidebarApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let any_loading = self.timetable_page.read(cx).is_loading()
            || self.conduct_score_page.read(cx).is_loading()
            || self.score_table_page.read(cx).is_loading()
            || self.exam_schedule_page.read(cx).is_loading()
            || self.nms_page.read(cx).is_loading()
            || self.portal_page.read(cx).is_loading()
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
        let sidebar_detached =
            viewport_width < px(SIDEBAR_BREAKPOINT) || self.active_tab == Tab::TrangCuaToi;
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
            let sidebar_detached =
                viewport_width < px(SIDEBAR_BREAKPOINT) || self.active_tab == Tab::TrangCuaToi;
            let compact_titlebar = viewport_width < px(520.0);
            let dashboard_narrow = viewport_width < px(1150.0);

            let theme = ThemeConfig::effective(&self.ui_config);
            crate::ui_config::set_global_theme(&theme);
            let app_bg_hex = theme.app_background;
            let bg_image = self.current_background_image();
            let bg_opacity = self.ui_config.background.opacity;
            let bg_dim_alpha = self.ui_config.background.blur_intensity * 0.72;
            let experimental = self.ui_config.experimental_enabled;

            let is_custom_dashboard = self.displayed_tab == Tab::TrangCuaToi;
            let content = if is_custom_dashboard {
                let custom_view = self.custom_page(cx);
                div()
                    .id("custom-dashboard-viewport")
                    .flex_1()
                    .size_full()
                    .min_w(px(0.0))
                    .min_h(px(0.0))
                    .overflow_hidden()
                    .opacity(self.page_opacity)
                    .child(custom_view)
                    .when(sidebar_detached, |this| {
                        this.on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, event: &MouseDownEvent, _, cx| {
                                if event.position.x >= px(SIDEBAR_WIDTH) {
                                    this.close_sidebar(cx);
                                }
                            }),
                        )
                    })
                    .into_any_element()
            } else {
                let today_timetable = self.timetable_page.read(cx).today_summary();
                let page_body = match self.displayed_tab {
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
                    Tab::LichThi => self.exam_schedule_page.clone().into_any_element(),
                    Tab::BangThong => self.nms_page.clone().into_any_element(),
                    Tab::CaiDat => self.settings_page(cx),
                    tab if crate::api::portal_pages::handles(tab) => {
                        self.portal_page.update(cx, |page, _| page.set_theme(&theme));
                        self.portal_page.clone().into_any_element()
                    }
                    tab => {
                        let label = if experimental {
                            self.ui_config.sidebar.display_label(tab)
                        } else {
                            tab.label().to_owned()
                        };
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(24.0))
                            .text_color(rgb(theme.text_primary.as_u32()))
                            .font_family(theme.font_family.clone())
                            .child(label)
                            .into_any_element()
                    }
                };

                let page = div()
                    .id("page-transition-content")
                    .w_full()
                    .opacity(self.page_opacity)
                    .child(page_body);

                div()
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
                    .text_color(rgb(theme.text_primary.as_u32()))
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
                    })
                    .into_any_element()
            };

            let titlebar_el = self.titlebar(
                window.is_maximized(),
                sidebar_detached,
                false,
                compact_titlebar,
                cx,
            );

            let bg_layer = bg_image.map(|image| {
                div()
                    .absolute()
                    .inset_0()
                    .overflow_hidden()
                    .child(
                        img(image)
                            .absolute()
                            .inset_0()
                            .size_full()
                            .object_fit(ObjectFit::Cover)
                            .opacity(bg_opacity),
                    )
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .bg(rgba(app_bg_hex.with_alpha(bg_dim_alpha))),
                    )
            });

            let content = if sidebar_detached {
                let sidebar_el = self.sidebar_visible.then(|| self.sidebar(cx));
                div()
                    .relative()
                    .size_full()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .bg(rgb(app_bg_hex.as_u32()))
                    .when_some(bg_layer, |this, layer| this.child(layer))
                    .child(titlebar_el)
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
                            .child(content)
                            .when_some(sidebar_el, |this, sidebar_el| {
                                let animation_id = self.sidebar_animation_id;
                                let opening = self.sidebar_open;

                                this.child(
                                    div()
                                        .absolute()
                                        .top_0()
                                        .left(px(if opening { -SIDEBAR_WIDTH } else { 0.0 }))
                                        .h_full()
                                        .child(sidebar_el)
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
                let sidebar_el = self.sidebar(cx);
                div()
                    .relative()
                    .size_full()
                    .overflow_hidden()
                    .flex()
                    .flex_row()
                    .bg(rgb(app_bg_hex.as_u32()))
                    .when_some(bg_layer, |this, layer| this.child(layer))
                    .child(sidebar_el)
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w(px(0.0))
                            .h_full()
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .child(titlebar_el)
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

        let root = if let Some(menu) = crate::pin_menu::active(cx) {
            let theme = ThemeConfig::effective(&self.ui_config);
            let vp = window.viewport_size();
            let menu_w = 248.0_f32;
            let menu_h = 108.0_f32;
            let left = f32::from(menu.position.x)
                .min((f32::from(vp.width) - menu_w - 12.0).max(8.0))
                .max(8.0);
            let top = f32::from(menu.position.y)
                .min((f32::from(vp.height) - menu_h - 12.0).max(8.0))
                .max(8.0);
            let dest_label = self.ui_config.sidebar.display_label(Tab::TrangCuaToi);
            let widget_kind = menu.widget;
            let title_add = menu.title.clone();
            let title_open = menu.title.clone();
            let surface = theme.surface_background.as_u32();
            let app_bg = theme.app_background.as_u32();
            let border = theme.border_color.as_u32();
            let accent = theme.primary_accent.as_u32();
            let text_primary = theme.text_primary.as_u32();
            let text_secondary = theme.text_secondary.as_u32();

            root.child(
                div()
                    .id("pin-context-menu-backdrop")
                    .occlude()
                    .absolute()
                    .inset_0()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _, _, cx| {
                            crate::pin_menu::clear(cx);
                            cx.notify();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|_, _, _, cx| {
                            crate::pin_menu::clear(cx);
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .id("pin-context-menu-box")
                            .occlude()
                            .absolute()
                            .left(px(left))
                            .top(px(top))
                            .w(px(menu_w))
                            .p(px(6.0))
                            .rounded(px(theme.border_radius.min(10.0)))
                            .bg(rgb(surface))
                            .border_1()
                            .border_color(rgb(border))
                            .font_family(theme.font_family.clone())
                            .shadow(vec![BoxShadow {
                                color: rgba(0x00000088).into(),
                                offset: point(px(0.0), px(8.0)),
                                blur_radius: px(20.0),
                                spread_radius: px(0.0),
                            }])
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|_, _, _, cx| cx.stop_propagation()),
                            )
                            .child(
                                div()
                                    .px(px(8.0))
                                    .py(px(4.0))
                                    .border_b_1()
                                    .border_color(rgba(theme.border_color.with_alpha(0.6)))
                                    .text_size(px(11.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgb(text_secondary))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(menu.title.clone()),
                            )
                            .child(
                                div()
                                    .id("pin-menu-add-only")
                                    .px(px(9.0))
                                    .py(px(7.0))
                                    .rounded(px(6.0))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(rgb(app_bg)))
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.pin_portal_widget_to_dashboard(
                                                widget_kind,
                                                title_add.clone(),
                                                false,
                                                cx,
                                            );
                                        }),
                                    )
                                    .child(
                                        svg()
                                            .path("lucide-icons/pin-themed.svg")
                                            .w(px(14.0))
                                            .h(px(14.0))
                                            .text_color(rgb(accent)),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .text_color(rgb(text_primary))
                                            .child(format!("Thêm vào {dest_label}")),
                                    ),
                            )
                            .child(
                                div()
                                    .id("pin-menu-add-and-open")
                                    .px(px(9.0))
                                    .py(px(7.0))
                                    .rounded(px(6.0))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(rgb(app_bg)))
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.pin_portal_widget_to_dashboard(
                                                widget_kind,
                                                title_open.clone(),
                                                true,
                                                cx,
                                            );
                                        }),
                                    )
                                    .child(
                                        svg()
                                            .path("lucide-icons/layout-dashboard-themed.svg")
                                            .w(px(14.0))
                                            .h(px(14.0))
                                            .text_color(rgb(text_secondary)),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .text_color(rgb(text_secondary))
                                            .child(format!("Thêm & mở {dest_label}")),
                                    ),
                            ),
                    ),
            )
        } else {
            root
        };

        root.child(self.error_dialog.clone()).into_any_element()
    }
}
