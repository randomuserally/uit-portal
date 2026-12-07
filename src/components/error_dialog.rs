use gpui::{
    ClipboardItem, Context, IntoElement, MouseButton, Render, Window, div, prelude::*, px, rgb,
    rgba,
};

pub struct ErrorDialog {
    error: Option<String>,
    dialog_open: bool,
    copied: bool,
}

impl ErrorDialog {
    pub fn new(_: &mut Context<Self>) -> Self {
        Self {
            error: None,
            dialog_open: false,
            copied: false,
        }
    }

    pub fn report(&mut self, error: String, cx: &mut Context<Self>) {
        self.error = Some(error);
        self.dialog_open = false;
        self.copied = false;
        cx.notify();
    }

    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        self.error = None;
        self.dialog_open = false;
        self.copied = false;
        cx.notify();
    }
}

impl Render for ErrorDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom_0()
            .when_some(self.error.clone(), |overlay, error| {
                let banner = div()
                    .absolute()
                    .top(px(18.0))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .px(px(18.0))
                            .py(px(11.0))
                            .rounded(px(8.0))
                            .bg(rgb(0x472325))
                            .border_1()
                            .border_color(rgb(0x9b4147))
                            .text_color(rgb(0xffe6e6))
                            .font_family("Be Vietnam Pro")
                            .text_size(px(13.0))
                            .child("Đã có lỗi xảy ra.")
                            .child(
                                div()
                                    .id("error-notification-close")
                                    .px(px(10.0))
                                    .py(px(5.0))
                                    .rounded(px(5.0))
                                    .bg(rgb(0x753337))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.dismiss(cx);
                                    }))
                                    .child("×"),
                            )
                            .child(
                                div()
                                    .id("error-notification-details")
                                    .px(px(10.0))
                                    .py(px(5.0))
                                    .rounded(px(5.0))
                                    .bg(rgb(0x753337))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.dialog_open = true;
                                        this.copied = false;
                                        cx.notify();
                                    }))
                                    .child("Xem chi tiết"),
                            ),
                    );

                overlay.child(banner).when(self.dialog_open, |overlay| {
                    overlay.child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(rgba(0x000000b8))
                            .child(
                                div()
                                    .w(px(560.0))
                                    .max_h(px(500.0))
                                    .p(px(24.0))
                                    .flex()
                                    .flex_col()
                                    .gap(px(16.0))
                                    .rounded(px(12.0))
                                    .bg(rgb(0x151f31))
                                    .border_1()
                                    .border_color(rgb(0x9b4147))
                                    .text_color(rgb(0xe4f0f4))
                                    .font_family("Be Vietnam Pro")
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .text_size(px(18.0))
                                                    .font_weight(gpui::FontWeight::BOLD)
                                                    .child("Đã có lỗi xảy ra"),
                                            )
                                            .child(
                                                div()
                                                    .id("error-dialog-close")
                                                    .px(px(8.0))
                                                    .py(px(3.0))
                                                    .rounded(px(5.0))
                                                    .cursor_pointer()
                                                    .hover(|style| style.bg(rgb(0x26374a)))
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.dismiss(cx);
                                                    }))
                                                    .child("Đóng"),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("error-details-scroll")
                                            .max_h(px(340.0))
                                            .overflow_y_scroll()
                                            .p(px(12.0))
                                            .rounded(px(6.0))
                                            .bg(rgb(0x0b1220))
                                            .text_size(px(12.0))
                                            .child(error.clone()),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .text_color(rgb(0xb7d4df))
                                                    .child(
                                                        "Bạn có thể sao chép lỗi và gửi cho developer.",
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .px(px(14.0))
                                                    .py(px(7.0))
                                                    .rounded(px(5.0))
                                                    .bg(rgb(0x365fae))
                                                    .cursor_pointer()
                                                    .hover(|style| style.bg(rgb(0x426fc5)))
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(move |this, _, _, cx| {
                                                            cx.write_to_clipboard(
                                                                ClipboardItem::new_string(
                                                                    error.clone(),
                                                                ),
                                                            );
                                                            this.copied = true;
                                                            cx.notify();
                                                        }),
                                                    )
                                                    .child(if self.copied {
                                                        "Đã sao chép"
                                                    } else {
                                                        "Sao chép lỗi"
                                                    }),
                                            ),
                                    ),
                            ),
                    )
                })
            })
    }
}
