use std::time::Duration;

use chrono::{Local, Timelike};
use gpui::{
    Animation, AnimationExt, BoxShadow, Context, Entity, IntoElement, MouseButton, Pixels, Render,
    ScrollHandle, ScrollWheelEvent, SharedString, Window, WindowControlArea, div, ease_in_out,
    point, prelude::*, px, rgb, rgba,
};

use crate::components::error_dialog::ErrorDialog;
use crate::nav::dashboard::dashboard;
use crate::nav::login::{LoginPage, release_login_image_cache};
use crate::nav::profile::{clear_photo_cache, profile};
use crate::tabs::{SECTIONS, Tab};

const SIDEBAR_WIDTH: f32 = 240.0;
const SIDEBAR_BREAKPOINT: f32 = 900.0;
const SIDEBAR_ANIMATION_DURATION: Duration = Duration::from_millis(280);
const SIDEBAR_CLOSE_DELAY: Duration = Duration::from_millis(320);
const LOGIN_SUCCESS_NOTICE_DURATION: Duration = Duration::from_secs(1);
const AUTH_TRANSITION_DURATION: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, PartialEq, Eq)]
enum AuthTransition {
    Login,
    LoginSuccessNotice,
    FadingOutLogin,
    FadingInDashboard,
    Dashboard,
}

pub struct SidebarApp {
    login_page: Entity<LoginPage>,
    error_dialog: Entity<ErrorDialog>,
    last_login_error_sequence: u64,
    auth_transition: AuthTransition,
    auth_transition_id: u64,
    active_tab: Tab,
    current_time: String,
    sidebar_open: bool,
    sidebar_visible: bool,
    sidebar_animation_id: u64,
    sidebar_scroll: ScrollHandle,
    sidebar_scroll_target: Pixels,
    sidebar_scroll_animating: bool,
    login_image_cache_released: bool,
}

impl SidebarApp {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let login_page = cx.new(LoginPage::new);
        let error_dialog = cx.new(ErrorDialog::new);
        cx.observe(&error_dialog, |_, _, cx| cx.notify()).detach();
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
            error_dialog,
            last_login_error_sequence: 0,
            auth_transition: AuthTransition::Login,
            auth_transition_id: 0,
            active_tab: Tab::default(),
            sidebar_open: false,
            sidebar_visible: false,
            sidebar_animation_id: 0,
            sidebar_scroll: ScrollHandle::new(),
            sidebar_scroll_target: px(0.0),
            sidebar_scroll_animating: false,
            login_image_cache_released: false,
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
    ) -> impl IntoElement {
        div()
            .w(px(46.0))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .window_control_area(area)
            .hover(move |style| style.bg(rgb(hover_color)))
            .child(content)
    }

    fn titlebar(
        &self,
        maximized: bool,
        sidebar_detached: bool,
        login: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let title_color = rgb(0xe4f0f4);
        let icon_color = rgb(0xb7d4df);

        div()
            .w_full()
            .h(px(40.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .bg(rgb(0x101a2a))
            .border_b_1()
            .border_color(rgb(0x0d3d52))
            .font_family("Be Vietnam Pro")
            .when(sidebar_detached, |this| {
                this.child(
                    div()
                        .w(px(46.0))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|style| style.bg(rgb(0x26374a)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.sidebar_open = !this.sidebar_open;
                                this.sidebar_visible = true;
                                this.sidebar_animation_id =
                                    this.sidebar_animation_id.wrapping_add(1);

                                if !this.sidebar_open {
                                    let animation_id = this.sidebar_animation_id;
                                    cx.spawn(async move |this, cx| {
                                        cx.background_executor().timer(SIDEBAR_CLOSE_DELAY).await;

                                        if this
                                            .update(cx, |this, cx| {
                                                if !this.sidebar_open
                                                    && this.sidebar_animation_id == animation_id
                                                {
                                                    this.sidebar_visible = false;
                                                    cx.notify();
                                                }
                                            })
                                            .is_err()
                                        {
                                            return;
                                        }
                                    })
                                    .detach();
                                }

                                cx.notify();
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
                    .h_full()
                    .px(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(9.0))
                    .window_control_area(WindowControlArea::Drag)
                    .child(
                        div()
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
            .when(!login, |this| {
                this.child(
                    div()
                        .id("titlebar-logout")
                        .px(px(10.0))
                        .py(px(4.0))
                        .mr(px(4.0))
                        .rounded(px(5.0))
                        .border_1()
                        .border_color(rgb(0x1f3149))
                        .text_size(px(12.0))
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
                        .child("Đăng xuất"),
                )
            })
            .when(!login, |this| {
                this.child(
                    div()
                        .h_full()
                        .px(px(14.0))
                        .flex()
                        .items_center()
                        .text_size(px(13.0))
                        .text_color(icon_color)
                        .font_weight(gpui::FontWeight::BOLD)
                        .window_control_area(WindowControlArea::Drag)
                        .child(self.current_time.clone()),
                )
            })
            .child(Self::titlebar_button(
                WindowControlArea::Min,
                div().w(px(10.0)).h(px(1.0)).bg(icon_color),
                0x26374a,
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
            ))
            .child(Self::titlebar_button(
                WindowControlArea::Close,
                div().text_size(px(19.0)).text_color(title_color).child("×"),
                0xc42b3b,
            ))
    }

    fn select_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.active_tab = tab;
        cx.notify();
    }

    fn logout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar_open = false;
        self.sidebar_visible = false;
        self.login_image_cache_released = false;
        self.auth_transition_id = self.auth_transition_id.wrapping_add(1);
        self.auth_transition = AuthTransition::Login;
        clear_photo_cache(window, cx);
        self.login_page
            .update(cx, |page, cx| page.logout(window, cx));
        cx.notify();
    }

    fn nav_button(&self, tab: Tab, cx: &mut Context<Self>) -> gpui::AnyElement {
        let is_active = self.active_tab == tab;

        let (bg_color, text_color) = if is_active {
            (rgb(0x0a627d), rgb(0xffffff))
        } else {
            (rgba(0x00000000), rgb(0xe4f0f4))
        };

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
            .when(!is_active, |this| {
                this.hover(|style| style.bg(rgb(0x125774)))
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.select_tab(tab, cx);
                }),
            )
            .child(tab.label())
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
            .child(
                div()
                    .id("sidebar-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .track_scroll(&self.sidebar_scroll)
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
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .children(SECTIONS.iter().map(|(header, tabs)| {
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .mt(px(12.0))
                            .child(
                                div()
                                    .px(px(12.0))
                                    .pb(px(4.0))
                                    .text_size(px(11.0))
                                    .text_color(rgb(0xb7d4df))
                                    .child(*header),
                            )
                            .children(tabs.iter().map(|&tab| self.nav_button(tab, cx)))
                    })),
            )
            .into_any_element()
    }
}

impl Render for SidebarApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
        let screen = if !auth_ready
            || !authenticated
            || matches!(
                self.auth_transition,
                AuthTransition::Login
                    | AuthTransition::LoginSuccessNotice
                    | AuthTransition::FadingOutLogin
            ) {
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
            let dashboard_narrow = viewport_width < px(1150.0);

            let content = div()
                .id("main-content-scroll")
                .flex_1()
                .flex_shrink()
                .overflow_y_scroll()
                .px(px(24.0))
                .py(px(24.0))
                .text_size(px(22.0))
                .text_color(rgb(0x123044))
                .child(match self.active_tab {
                    Tab::TrangChu => dashboard(
                        dashboard_narrow,
                        &student_name,
                        &student_id,
                        &major,
                        &student_class,
                        student_photo,
                        &dashboard_stats,
                    )
                    .into_any_element(),
                    Tab::HoSoCaNhan => profile(dashboard_narrow).into_any_element(),
                    tab => div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(24.0))
                        .child(tab.label())
                        .into_any_element(),
                });

            let content = if sidebar_detached {
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .flex_col()
                    .bg(rgb(0x0c1322))
                    .child(self.titlebar(window.is_maximized(), true, false, cx))
                    .child(
                        div()
                            .relative()
                            .flex_1()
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
                    .flex()
                    .flex_row()
                    .bg(rgb(0x0c1322))
                    .child(self.sidebar(cx))
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .flex()
                            .flex_col()
                            .child(self.titlebar(window.is_maximized(), false, false, cx))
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
                .child(self.titlebar(window.is_maximized(), false, true, cx))
                .child(div().relative().flex_1().child(screen))
        } else {
            div().relative().size_full().child(screen)
        };

        root.child(self.error_dialog.clone()).into_any_element()
    }
}
