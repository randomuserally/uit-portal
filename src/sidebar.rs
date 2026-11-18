use gpui::{
    BoxShadow, Context, IntoElement, MouseButton, Render, SharedString, Window, div, prelude::*,
    px, rgb, rgba,
};

use crate::nav::dashboard::dashboard;
use crate::tabs::{SECTIONS, Tab};

#[derive(Default)]
pub struct SidebarApp {
    active_tab: Tab,
}

impl SidebarApp {
    fn select_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.active_tab = tab;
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
}

impl Render for SidebarApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .size_full()
                    .bg(rgb(0x0c1322))
                    .child(div().w(px(240.0)))
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .p(px(24.0))
                            .text_size(px(22.0))
                            .text_color(rgb(0x123044))
                            .child(if self.active_tab == Tab::TrangChu {
                                dashboard().into_any_element()
                            } else {
                                div()
                                    .size_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(24.0))
                                    .child(self.active_tab.label())
                                    .into_any_element()
                            }),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .w(px(240.0))
                    .h_full()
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
                    ),
            )
    }
}
