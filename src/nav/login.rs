use gpui::{
    App, Context, FocusHandle, Image, ImageFormat, IntoElement, KeyDownEvent, MouseButton, Render,
    Window, div, img, prelude::*, px, rgb, rgba,
};
use std::io::Cursor;
use std::sync::Arc;
use std::sync::OnceLock;

use crate::api::auth;
use anyhow::Context as _;

#[derive(Clone, Copy)]
enum LoginField {
    Username,
    Password,
}

pub struct LoginPage {
    focus_handle: FocusHandle,
    auth_ready: bool,
    authenticated: bool,
    username: String,
    password: String,
    student_name: String,
    student_id: String,
    student_class: String,
    major: String,
    student_photo: Option<Arc<Image>>,
    dashboard_stats: auth::DashboardStats,
    active_login_field: LoginField,
    login_error: Option<String>,
    reported_error: Option<(u64, String, bool)>,
    report_sequence: u64,
    is_logging_in: bool,
    expired_notice: bool,
}

impl LoginPage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let page = Self {
            focus_handle: cx.focus_handle(),
            auth_ready: false,
            authenticated: false,
            username: String::new(),
            password: String::new(),
            student_name: String::new(),
            student_id: String::new(),
            student_class: String::new(),
            major: String::new(),
            student_photo: None,
            dashboard_stats: auth::DashboardStats::default(),
            active_login_field: LoginField::Username,
            login_error: None,
            reported_error: None,
            report_sequence: 0,
            is_logging_in: false,
            expired_notice: false,
        };

        cx.spawn(async move |this, cx| {
            let credentials = auth::load_credentials();
            let session = auth::load_session();
            let mut initial_error = credentials.as_ref().err().map(ToString::to_string);
            let credentials = credentials.ok().flatten();
            let mut authenticated = false;
            let mut student_profile = None;
            let mut expired = false;

            match session {
                Ok(Some(session)) => {
                    if session.expires_at <= now_unix_seconds() {
                        expired = true;
                        if let Err(error) = auth::clear_session() {
                            initial_error = Some(error.to_string());
                        }
                    } else {
                        let cookies = session.cookies.clone();
                        match auth::run_on_tokio(
                            async move { auth::validate_session(&cookies).await },
                        ) {
                            Ok(receiver) => match receiver.await {
                                Ok(Ok(Some(profile))) => {
                                    authenticated = true;
                                    student_profile = Some(profile);
                                }
                                Ok(Ok(None)) => {
                                    expired = true;
                                    if let Err(error) = auth::clear_session() {
                                        initial_error = Some(error.to_string());
                                    }
                                }
                                Ok(Err(error)) => initial_error = Some(error.to_string()),
                                Err(_) => {
                                    initial_error =
                                        Some("portal network worker stopped unexpectedly".into())
                                }
                            },
                            Err(error) => initial_error = Some(error.to_string()),
                        };
                    }
                }
                Ok(None) => {}
                Err(error) => initial_error = Some(error.to_string()),
            }

            let _ = this.update(cx, |this, cx| {
                this.auth_ready = true;
                this.authenticated = authenticated;
                this.expired_notice = expired;
                if let Some(error) = initial_error.as_deref() {
                    this.report_error(error.to_owned(), true);
                }
                this.login_error = initial_error;
                if let Some(profile) = student_profile {
                    this.student_name = dashboard_student_name(profile.student_name);
                    this.student_id = profile.student_id.unwrap_or_default();
                    this.major = profile.major.unwrap_or_default();
                    this.student_class = profile.student_class.unwrap_or_default();
                    this.student_photo = dashboard_student_photo(profile.photo);
                    this.dashboard_stats = profile.dashboard_stats;
                }
                if let Some((username, password)) = credentials {
                    this.username = username;
                    this.password = password;
                }
                cx.notify();
            });
        })
        .detach();

        page
    }

    pub(crate) fn is_ready(&self) -> bool {
        self.auth_ready
    }

    pub(crate) fn is_authenticated(&self) -> bool {
        self.authenticated
    }

    pub(crate) fn student_name(&self) -> &str {
        &self.student_name
    }

    pub(crate) fn student_id(&self) -> &str {
        &self.student_id
    }

    pub(crate) fn major(&self) -> &str {
        &self.major
    }

    pub(crate) fn student_class(&self) -> &str {
        &self.student_class
    }

    pub(crate) fn student_photo(&self) -> Option<Arc<Image>> {
        self.student_photo.clone()
    }

    pub(crate) fn dashboard_stats(&self) -> auth::DashboardStats {
        self.dashboard_stats.clone()
    }

    pub(crate) fn reported_error(&self) -> Option<(u64, &str, bool)> {
        self.reported_error
            .as_ref()
            .map(|(sequence, error, notify)| (*sequence, error.as_str(), *notify))
    }

    fn report_error(&mut self, error: String, notify: bool) {
        self.report_sequence = self.report_sequence.wrapping_add(1);
        self.reported_error = Some((self.report_sequence, error, notify));
    }

    pub(crate) fn logout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.authenticated = false;
        self.expired_notice = false;
        self.is_logging_in = false;
        self.password.clear();
        self.student_name.clear();
        self.student_id.clear();
        self.major.clear();
        self.student_class.clear();
        self.dashboard_stats = auth::DashboardStats::default();
        if let Some(photo) = self.student_photo.take() {
            if let Some(render_image) = photo.clone().get_render_image(window, cx) {
                cx.drop_image(render_image, Some(window));
            }
            photo.remove_asset(cx);
        }
        self.login_error = auth::clear_session().err().map(|error| error.to_string());
        if let Some(error) = self.login_error.clone() {
            self.report_error(error, true);
        }
        cx.notify();
    }

    fn login_input(
        &self,
        field: LoginField,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_active = matches!(
            (field, self.active_login_field),
            (LoginField::Username, LoginField::Username)
                | (LoginField::Password, LoginField::Password)
        );
        let value = match field {
            LoginField::Username => self.username.clone(),
            LoginField::Password => "•".repeat(self.password.chars().count()),
        };
        let placeholder = match field {
            LoginField::Username => "Nhập mã số sinh viên",
            LoginField::Password => "Nhập mật khẩu",
        };
        let value = if value.is_empty() {
            div()
                .text_color(rgb(0x667085))
                .child(placeholder)
                .into_any_element()
        } else {
            div()
                .text_color(rgb(0xe4f0f4))
                .child(value)
                .into_any_element()
        };

        div()
            .flex()
            .flex_col()
            .gap(px(7.0))
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(rgb(0xdce5f2))
                    .child(label),
            )
            .child(
                div()
                    .id(match field {
                        LoginField::Username => "login-username",
                        LoginField::Password => "login-password",
                    })
                    .w_full()
                    .h(px(42.0))
                    .px(px(12.0))
                    .flex()
                    .items_center()
                    .bg(rgb(0x101827))
                    .border_1()
                    .border_color(rgb(if is_active { 0x2864c7 } else { 0x293449 }))
                    .rounded(px(5.0))
                    .text_size(px(14.0))
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.active_login_field = field;
                            window.focus(&this.focus_handle);
                            cx.notify();
                        }),
                    )
                    .child(value),
            )
    }

    fn handle_login_key(
        &mut self,
        field: LoginField,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        if key == "enter" {
            self.start_login(cx);
            return;
        }
        if key == "tab" {
            self.active_login_field = match field {
                LoginField::Username => LoginField::Password,
                LoginField::Password => LoginField::Username,
            };
            cx.notify();
            return;
        }

        let value = match field {
            LoginField::Username => &mut self.username,
            LoginField::Password => &mut self.password,
        };
        if key == "backspace" {
            value.pop();
        } else if event.keystroke.modifiers.secondary() {
            if key == "a" {
                value.clear();
            } else if key == "v" {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    value.extend(text.chars().filter(|character| !character.is_control()));
                }
            }
        } else if let Some(character) = event.keystroke.key_char.as_ref() {
            if !character.chars().any(char::is_control) {
                value.push_str(character);
            }
        }
        self.login_error = None;
        cx.notify();
    }

    fn start_login(&mut self, cx: &mut Context<Self>) {
        if self.is_logging_in {
            return;
        }
        if self.username.trim().is_empty() || self.password.is_empty() {
            self.login_error = Some("Vui lòng nhập MSSV và mật khẩu.".to_owned());
            cx.notify();
            return;
        }

        self.is_logging_in = true;
        self.login_error = None;
        let username = self.username.trim().to_owned();
        let password = self.password.clone();
        cx.notify();

        cx.spawn(async move |this, cx| {
            let result = match auth::run_on_tokio(async move {
                let session = auth::login(&username, &password).await?;
                auth::save_login(&username, &password, &session.cookies)?;
                println!("UIT portal login succeeded; session saved to the system keyring.");
                Ok::<auth::PortalProfile, anyhow::Error>(session.profile)
            }) {
                Ok(receiver) => match receiver.await {
                    Ok(result) => result,
                    Err(_) => Err(anyhow::anyhow!(
                        "portal network worker stopped unexpectedly"
                    )),
                },
                Err(error) => Err(error),
            };

            let mut probe_drl = false;
            let _ = this.update(cx, |this, cx| {
                this.is_logging_in = false;
                match result {
                    Ok(profile) => {
                        probe_drl = true;
                        this.authenticated = true;
                        this.expired_notice = false;
                        this.password.clear();
                        this.student_name = dashboard_student_name(profile.student_name);
                        this.student_id = profile.student_id.unwrap_or_default();
                        this.major = profile.major.unwrap_or_default();
                        this.student_class = profile.student_class.unwrap_or_default();
                        this.student_photo = dashboard_student_photo(profile.photo);
                        this.dashboard_stats = profile.dashboard_stats;
                    }
                    Err(error) => {
                        let error = error.to_string();
                        let notify = error != auth::INVALID_CREDENTIALS_MESSAGE;
                        this.report_error(error.clone(), notify);
                        this.login_error = Some(error);
                    }
                }
                cx.notify();
            });

            if probe_drl {
                let result =
                    match auth::run_on_tokio(crate::api::conduct_score::verify_login_request()) {
                        Ok(receiver) => match receiver.await {
                            Ok(result) => result,
                            Err(_) => Err(anyhow::anyhow!(
                                "conduct-score network worker stopped unexpectedly"
                            )),
                        },
                        Err(error) => Err(error),
                    };
                match result {
                    Ok(status) => {
                        println!("DRL login request completed successfully (HTTP {status}).");
                    }
                    Err(error) => {
                        eprintln!("DRL login request failed: {error:#}");
                    }
                }
            }
        })
        .detach();
    } // a

    fn login_screen(&self, narrow: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let login_button = div()
            .id("login-submit")
            .px(px(20.0))
            .py(px(8.0))
            .rounded(px(5.0))
            .bg(rgb(if self.is_logging_in {
                0x2d4d82
            } else {
                0x365fae
            }))
            .text_color(rgb(0xffffff))
            .text_size(px(15.0))
            .font_weight(gpui::FontWeight::BOLD)
            .cursor_pointer()
            .hover(|style| style.bg(rgb(0x426fc5)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.focus_handle);
                    this.start_login(cx);
                }),
            )
            .child(if self.is_logging_in {
                "Đang đăng nhập..."
            } else {
                "Đăng nhập"
            });

        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(0x0b1220))
            .font_family("Be Vietnam Pro")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let active_field = this.active_login_field;
                this.handle_login_key(active_field, event, cx);
            }))
            .child(
                div()
                    .w_full()
                    .max_w(px(980.0))
                    .px(px(28.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(60.0))
                    .when(narrow, |this| {
                        this.flex_col().justify_center().gap(px(36.0))
                    })
                    .child(
                        div()
                            .when(narrow, |this| this.w_full().h(px(120.0)))
                            .when(!narrow, |this| this.w(px(390.0)).h(px(250.0)))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(img(login_logo_image()).size_full()),
                    )
                    .child(
                        div()
                            .w_full()
                            .max_w(px(470.0))
                            .p(px(36.0))
                            .flex()
                            .flex_col()
                            .gap(px(22.0))
                            .bg(rgb(0x151f31))
                            .border_1()
                            .border_color(rgb(0x293449))
                            .rounded(px(16.0))
                            .child(self.login_input(LoginField::Username, "MSSV", cx))
                            .child(self.login_input(LoginField::Password, "Mật khẩu", cx))
                            .when_some(self.login_error.clone(), |this, message| {
                                this.child(
                                    div()
                                        .text_color(rgb(0xff9b9b))
                                        .text_size(px(12.0))
                                        .child(message),
                                )
                            })
                            .child(div().flex().justify_end().child(login_button)),
                    ),
            )
            .when(self.expired_notice, |this| {
                this.child(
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
                                .w(px(390.0))
                                .p(px(24.0))
                                .flex()
                                .flex_col()
                                .gap(px(14.0))
                                .bg(rgb(0x151f31))
                                .border_1()
                                .border_color(rgb(0x293449))
                                .rounded(px(12.0))
                                .text_color(rgb(0xe4f0f4))
                                .child(
                                    div()
                                        .text_size(px(18.0))
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .child("Phiên đăng nhập đã hết hạn"),
                                )
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .child("Vui lòng đăng nhập lại để tiếp tục."),
                                )
                                .child(
                                    div().flex().justify_end().child(
                                        div()
                                            .px(px(16.0))
                                            .py(px(7.0))
                                            .rounded(px(5.0))
                                            .bg(rgb(0x365fae))
                                            .cursor_pointer()
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|this, _, _, cx| {
                                                    this.expired_notice = false;
                                                    cx.notify();
                                                }),
                                            )
                                            .child("Đã hiểu"),
                                    ),
                                ),
                        ),
                )
            })
    }
}

impl Render for LoginPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.auth_ready {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgb(0x0b1220))
                .text_color(rgb(0xe4f0f4))
                .font_family("Be Vietnam Pro")
                .child("Đang kiểm tra phiên đăng nhập...")
                .into_any_element();
        }

        self.login_screen(window.viewport_size().width < px(760.0), cx)
            .into_any_element()
    }
}

fn now_unix_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::SystemTime::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

fn login_logo_image() -> Arc<Image> {
    static IMAGE: OnceLock<Arc<Image>> = OnceLock::new();
    IMAGE
        .get_or_init(|| {
            Arc::new(Image::from_bytes(
                ImageFormat::Png,
                include_bytes!("../../assets/img/uit-20-years.png").to_vec(),
            ))
        })
        .clone()
}

pub(crate) fn release_login_image_cache(window: &mut Window, cx: &mut App) {
    let image = login_logo_image();
    match image.clone().get_render_image(window, cx) {
        Some(render_image) => cx.drop_image(render_image, Some(window)),
        None => {}
    }
    image.remove_asset(cx);
}

fn dashboard_student_name(name: Option<String>) -> String {
    name.unwrap_or_else(|| {
        eprintln!("UIT portal returned HTTP 200 but the student name could not be found.");
        "Không tìm thấy tên sinh viên".to_owned()
    })
}

fn dashboard_student_photo(photo: Option<auth::ProfilePhoto>) -> Option<Arc<Image>> {
    let photo = photo?;
    let format = ImageFormat::from_mime_type(&photo.content_type.to_ascii_lowercase());
    match format {
        Some(ImageFormat::Svg) => Some(Arc::new(Image::from_bytes(ImageFormat::Svg, photo.bytes))),
        Some(_) => match circle_crop_photo(&photo.bytes) {
            Ok(bytes) => Some(Arc::new(Image::from_bytes(ImageFormat::Png, bytes))),
            Err(error) => {
                eprintln!("UIT portal returned an invalid student photo: {error:#}");
                None
            }
        },
        None => {
            eprintln!(
                "UIT portal returned an unsupported student photo format: {}",
                photo.content_type
            );
            None
        }
    }
}

fn circle_crop_photo(bytes: &[u8]) -> anyhow::Result<Vec<u8>> {
    let image = image::load_from_memory(bytes)
        .context("could not decode the student photo")?
        .into_rgba8();
    let side = image.width().min(image.height());
    let left = (image.width() - side) / 2;
    let top = (image.height() - side) / 2;
    let mut square = image::imageops::crop_imm(&image, left, top, side, side).to_image();

    let center = side as f32 / 2.0;
    let radius_squared = center * center;
    const SAMPLES_PER_AXIS: u32 = 4;
    const TOTAL_SAMPLES: u32 = SAMPLES_PER_AXIS * SAMPLES_PER_AXIS;

    for (x, y, pixel) in square.enumerate_pixels_mut() {
        let mut covered_samples = 0;
        for sample_y in 0..SAMPLES_PER_AXIS {
            for sample_x in 0..SAMPLES_PER_AXIS {
                let dx = x as f32 + (sample_x as f32 + 0.5) / SAMPLES_PER_AXIS as f32 - center;
                let dy = y as f32 + (sample_y as f32 + 0.5) / SAMPLES_PER_AXIS as f32 - center;
                if dx * dx + dy * dy <= radius_squared {
                    covered_samples += 1;
                }
            }
        }
        pixel[3] =
            ((u32::from(pixel[3]) * covered_samples + TOTAL_SAMPLES / 2) / TOTAL_SAMPLES) as u8;
    }

    let mut encoded = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(square)
        .write_to(&mut encoded, image::ImageFormat::Png)
        .context("could not encode the circular student photo")?;
    Ok(encoded.into_inner())
}

#[cfg(test)]
mod tests {
    use super::circle_crop_photo;
    use image::{ImageFormat, Rgba, RgbaImage};
    use std::io::Cursor;

    #[test]
    fn circle_crop_centers_and_masks_the_photo() {
        let mut source = RgbaImage::from_pixel(10, 8, Rgba([255, 0, 0, 255]));
        source.put_pixel(1, 0, Rgba([0, 0, 255, 255]));
        let mut encoded_source = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(source)
            .write_to(&mut encoded_source, ImageFormat::Png)
            .unwrap();

        let cropped =
            image::load_from_memory(&circle_crop_photo(encoded_source.get_ref()).unwrap())
                .unwrap()
                .into_rgba8();

        assert_eq!((cropped.width(), cropped.height()), (8, 8));
        assert_eq!(cropped.get_pixel(0, 0)[3], 0);
        assert_eq!(cropped.get_pixel(4, 4), &Rgba([255, 0, 0, 255]));
    }
}
