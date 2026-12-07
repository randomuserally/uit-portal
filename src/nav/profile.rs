use std::sync::{Arc, OnceLock};
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, Image, ImageFormat, IntoElement, Window, div, ease_out_quint,
    img, prelude::*, px, rgb,
};

const PANEL_COLOR: u32 = 0x0f1420;
const PANEL_BORDER: u32 = 0x0d3d52;

pub(crate) fn clear_photo_cache(window: &mut Window, cx: &mut App) {
    let image = profile_photo_image();
    if let Some(render_image) = image.clone().get_render_image(window, cx) {
        cx.drop_image(render_image, Some(window));
    }
    image.remove_asset(cx);
}

fn profile_photo_image() -> Arc<Image> {
    static IMAGE: OnceLock<Arc<Image>> = OnceLock::new();
    IMAGE
        .get_or_init(|| {
            Arc::new(Image::from_bytes(
                ImageFormat::Png,
                include_bytes!("../../assets/img/ptd.png").to_vec(),
            ))
        })
        .clone()
}

pub fn profile(narrow: bool) -> impl IntoElement {
    div()
        .id("profile-scroll")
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
                                    img(profile_photo_image())
                                        .size_full()
                                        .rounded(px(50.0))
                                        .border_1()
                                        .border_color(rgb(PANEL_BORDER)),
                                ),
                        )
                        .child(
                            div().flex_1().flex().flex_col().child(
                                div().child(
                                    div()
                                        .text_size(px(25.0))
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .child("Phùng Thanh Độ"),
                                ),
                            ),
                        ),
                ),
        )
        .with_animation(
            "profile-card-enter",
            Animation::new(Duration::from_millis(400)).with_easing(ease_out_quint()),
            |card, progress| card.opacity(progress),
        )
}
