use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AnyElement, Bounds, Context, Entity, MouseButton, MouseDownEvent, MouseMoveEvent, ObjectFit,
    Pixels, SharedString, Window, div, img, prelude::*, px, relative, rgb, rgba, svg,
};
use lucide_static_svg::Icon;

use crate::components::text_input::TextInput;
use crate::sidebar::{SidebarApp, tab_icon};
use crate::tabs::{SECTIONS, Tab};
use crate::ui_assets::{CURATED_ICONS, render_icon};
use crate::ui_config::{
    FONT_FAMILY_OPTIONS, HexColor, IconSource, THEME_PRESETS, ThemeConfig,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsSection {
    #[default]
    Theme,
    Background,
    Sidebar,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorToken {
    PrimaryAccent,
    AppBackground,
    SurfaceBackground,
    BorderColor,
    TextPrimary,
    TextSecondary,
}

impl ColorToken {
    pub const ALL: [Self; 6] = [
        Self::PrimaryAccent,
        Self::AppBackground,
        Self::SurfaceBackground,
        Self::BorderColor,
        Self::TextPrimary,
        Self::TextSecondary,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::PrimaryAccent => "Màu nhấn chính (Primary Accent)",
            Self::AppBackground => "Nền ứng dụng (App Background)",
            Self::SurfaceBackground => "Nền thẻ / bề mặt (Card Surface)",
            Self::BorderColor => "Màu viền (Border Color)",
            Self::TextPrimary => "Màu chữ chính (Text Primary)",
            Self::TextSecondary => "Màu chữ phụ (Text Secondary)",
        }
    }

    pub fn get(self, theme: &ThemeConfig) -> HexColor {
        match self {
            Self::PrimaryAccent => theme.primary_accent,
            Self::AppBackground => theme.app_background,
            Self::SurfaceBackground => theme.surface_background,
            Self::BorderColor => theme.border_color,
            Self::TextPrimary => theme.text_primary,
            Self::TextSecondary => theme.text_secondary,
        }
    }

    pub fn set(self, theme: &mut ThemeConfig, color: HexColor) {
        match self {
            Self::PrimaryAccent => theme.primary_accent = color,
            Self::AppBackground => theme.app_background = color,
            Self::SurfaceBackground => theme.surface_background = color,
            Self::BorderColor => theme.border_color = color,
            Self::TextPrimary => theme.text_primary = color,
            Self::TextSecondary => theme.text_secondary = color,
        }
    }

    pub fn swatches(self) -> &'static [u32] {
        match self {
            Self::PrimaryAccent => &[
                0x0a627d, 0x0284c7, 0x2563eb, 0x3b82f6, 0x7c3aed, 0x9333ea, 0xdb2777, 0xe11d48,
                0xea580c, 0xd97706, 0x059669, 0x14b8a6,
            ],
            Self::AppBackground => &[
                0x0c1322, 0x090d16, 0x0f172a, 0x110c1f, 0x081714, 0x190d14, 0x18181b, 0x1c1917,
                0x1e293b, 0xe2e8f0, 0xf1f5f9, 0xffffff,
            ],
            Self::SurfaceBackground => &[
                0x0f1420, 0x151f31, 0x111b33, 0x1a1330, 0x0e231f, 0x26141f, 0x27272a, 0x1e293b,
                0x334155, 0xf8fafc, 0xf1f5f9, 0xffffff,
            ],
            Self::BorderColor => &[
                0x1e293b, 0x0d3d52, 0x223254, 0x322558, 0x1b3e37, 0x472338, 0x3f3f46, 0x475569,
                0x64748b, 0x94a3b8, 0xcbd5e1, 0xe2e8f0,
            ],
            Self::TextPrimary => &[
                0xe4f0f4, 0xffffff, 0xf8fafc, 0xf3e8ff, 0xecfdf5, 0xffe4e6, 0xfef3c7, 0xbfdbfe,
                0x94a3b8, 0x334155, 0x1e293b, 0x0f172a,
            ],
            Self::TextSecondary => &[
                0x94a3b8, 0xb7d4df, 0xcbd5e1, 0x93c5fd, 0xc4b5fd, 0x6ee7b7, 0xfda4af, 0xfcd34d,
                0x64748b, 0x475569, 0x334155, 0x1e293b,
            ],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliderKind {
    BorderRadius,
    SurfaceOpacity,
    BgOpacity,
    BgBlur,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActiveTextInput {
    HexColor(ColorToken),
    NewGroupName,
    RenameGroup(String),
    RenameTab(Tab),
}

pub struct SettingsEditorState {
    pub active_section: SettingsSection,
    pub active_input: Option<ActiveTextInput>,
    pub text_input: Entity<TextInput>,
    pub input_error: Option<String>,
    pub icon_picker_tab: Option<Tab>,
    pub dragging_slider: Option<SliderKind>,
    pub radius_slider_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    pub surface_opacity_slider_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    pub opacity_slider_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    pub blur_slider_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
}

impl SettingsEditorState {
    pub fn new(text_input: Entity<TextInput>) -> Self {
        Self {
            active_section: SettingsSection::Theme,
            active_input: None,
            text_input,
            input_error: None,
            icon_picker_tab: None,
            dragging_slider: None,
            radius_slider_bounds: Rc::new(RefCell::new(None)),
            surface_opacity_slider_bounds: Rc::new(RefCell::new(None)),
            opacity_slider_bounds: Rc::new(RefCell::new(None)),
            blur_slider_bounds: Rc::new(RefCell::new(None)),
        }
    }

    pub fn reset(&mut self) {
        self.active_input = None;
        self.input_error = None;
        self.icon_picker_tab = None;
        self.dragging_slider = None;
    }

    pub fn start_input(
        &mut self,
        target: ActiveTextInput,
        initial: String,
        placeholder: &str,
        font_size: f32,
        theme: &ThemeConfig,
        window: &mut Window,
        cx: &mut Context<SidebarApp>,
    ) {
        self.active_input = Some(target);
        self.input_error = None;
        let text_color = rgb(theme.text_primary.as_u32()).into();
        let placeholder_color = rgb(theme.text_secondary.as_u32()).into();
        let selection_color = rgba(theme.primary_accent.with_alpha(0.38)).into();
        let cursor_color = rgb(theme.primary_accent.as_u32()).into();
        self.text_input.update(cx, |input, cx| {
            input.set_multiline(false);
            input.set_placeholder(placeholder);
            input.set_style(
                text_color,
                placeholder_color,
                selection_color,
                cursor_color,
                font_size,
                (font_size * 1.45).round(),
            );
            input.set_value(initial, cx);
            input.focus(window);
        });
    }

    pub fn cancel_input(&mut self) {
        self.active_input = None;
        self.input_error = None;
    }

    fn bounds_for(&self, kind: SliderKind) -> &Rc<RefCell<Option<Bounds<Pixels>>>> {
        match kind {
            SliderKind::BorderRadius => &self.radius_slider_bounds,
            SliderKind::SurfaceOpacity => &self.surface_opacity_slider_bounds,
            SliderKind::BgOpacity => &self.opacity_slider_bounds,
            SliderKind::BgBlur => &self.blur_slider_bounds,
        }
    }
}

pub fn commit_active_input(app: &mut SidebarApp, cx: &mut Context<SidebarApp>) {
    let Some(target) = app.settings_editor.active_input.clone() else {
        return;
    };
    let value = app
        .settings_editor
        .text_input
        .read(cx)
        .value()
        .trim()
        .to_owned();

    match target {
        ActiveTextInput::HexColor(token) => match HexColor::parse_hex(&value) {
            Some(color) => {
                token.set(&mut app.ui_config.theme, color);
                app.settings_editor.cancel_input();
                app.persist_ui_config(cx);
            }
            None => {
                app.settings_editor.input_error =
                    Some("Mã màu không hợp lệ (ví dụ: #0a627d)".to_owned());
                cx.notify();
            }
        },
        ActiveTextInput::NewGroupName => {
            if !value.is_empty() {
                app.ui_config.sidebar.add_group(value);
                app.settings_editor.cancel_input();
                app.persist_ui_config(cx);
            } else {
                app.settings_editor.cancel_input();
                cx.notify();
            }
        }
        ActiveTextInput::RenameGroup(group_id) => {
            if !value.is_empty() {
                app.ui_config.sidebar.rename_group(&group_id, value);
                app.settings_editor.cancel_input();
                app.persist_ui_config(cx);
            } else {
                app.settings_editor.cancel_input();
                cx.notify();
            }
        }
        ActiveTextInput::RenameTab(tab) => {
            app.ui_config.sidebar.rename_tab(tab, value);
            app.settings_editor.cancel_input();
            app.persist_ui_config(cx);
        }
    }
}

fn update_slider_from_x(
    app: &mut SidebarApp,
    kind: SliderKind,
    x: Pixels,
    persist: bool,
    cx: &mut Context<SidebarApp>,
) {
    let bounds = *app.settings_editor.bounds_for(kind).borrow();
    let Some(bounds) = bounds else {
        return;
    };
    let width = f32::from(bounds.size.width).max(1.0);
    let t = ((f32::from(x) - f32::from(bounds.origin.x)) / width).clamp(0.0, 1.0);

    match kind {
        SliderKind::BorderRadius => {
            app.ui_config.theme.border_radius = (t * 24.0).round();
        }
        SliderKind::SurfaceOpacity => {
            let val = ((0.15 + t * 0.85) * 100.0).round() / 100.0;
            app.ui_config.theme.surface_opacity = val;
            crate::ui_config::set_global_surface_opacity(val);
        }
        SliderKind::BgOpacity => {
            app.ui_config.background.opacity = (t * 100.0).round() / 100.0;
        }
        SliderKind::BgBlur => {
            app.ui_config.background.blur_intensity = (t * 100.0).round() / 100.0;
            app.ensure_background_image_loaded(cx);
        }
    }

    if persist {
        app.persist_ui_config(cx);
    } else {
        cx.notify();
    }
}

pub fn render_settings_page(app: &mut SidebarApp, cx: &mut Context<SidebarApp>) -> AnyElement {
    let experimental_enabled = app.ui_config.experimental_enabled;
    let theme = ThemeConfig::effective(&app.ui_config);
    let surface = theme.surface_background.as_u32();
    let border = theme.border_color.as_u32();
    let text_primary = theme.text_primary.as_u32();
    let text_secondary = theme.text_secondary.as_u32();
    let accent = theme.primary_accent.as_u32();
    let accent_text = theme.active_text_on_accent().as_u32();
    let radius = theme.border_radius;
    let font = theme.font_family.clone();

    let config_path_label = crate::ui_config::ui_config_path()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "ui_config.json".to_owned());

    let mut page = div()
        .id("settings-page-root")
        .w_full()
        .max_w(px(960.0))
        .mx_auto()
        .flex()
        .flex_col()
        .gap(px(18.0))
        .font_family(font.clone())
        .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
            if let Some(kind) = this.settings_editor.dragging_slider {
                if event.pressed_button == Some(MouseButton::Left) {
                    update_slider_from_x(this, kind, event.position.x, false, cx);
                } else {
                    this.settings_editor.dragging_slider = None;
                    this.persist_ui_config(cx);
                }
            }
        }))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                if this.settings_editor.dragging_slider.take().is_some() {
                    this.persist_ui_config(cx);
                }
            }),
        )
        .child(
            div()
                .text_size(px(26.0))
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(rgb(text_primary))
                .child("Cài đặt"),
        )
        // Master toggle card
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(20.0))
                .p(px(20.0))
                .rounded(px(radius))
                .bg(rgba(theme.surface_background.with_alpha(theme.surface_opacity)))
                .border_1()
                .border_color(rgb(border))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(16.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(rgb(text_primary))
                                .child("Experimental: Enable UI Customization"),
                        )
                        .child(
                            div()
                                .text_size(px(13.0))
                                .text_color(rgb(text_secondary))
                                .child(
                                    "Bật chế độ tùy chỉnh giao diện thử nghiệm (Trang của tôi, chủ đề màu, hình nền, biểu tượng và kéo thả thanh bên).",
                                ),
                        ),
                )
                .child(
                    div()
                        .id("customization-toggle")
                        .flex_shrink_0()
                        .px(px(14.0))
                        .py(px(8.0))
                        .rounded(px(8.0))
                        .bg(rgb(if experimental_enabled { accent } else { border }))
                        .text_color(rgb(if experimental_enabled {
                            accent_text
                        } else {
                            text_primary
                        }))
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_customization(cx);
                        }))
                        .child(if experimental_enabled {
                            "Đang bật"
                        } else {
                            "Đang tắt"
                        }),
                ),
        )
        // Failsafe reset card
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(20.0))
                .p(px(20.0))
                .rounded(px(radius))
                .bg(rgba(theme.surface_background.with_alpha(theme.surface_opacity)))
                .border_1()
                .border_color(rgb(border))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(16.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(rgb(text_primary))
                                .child("Khôi phục giao diện mặc định"),
                        )
                        .child(
                            div()
                                .text_size(px(13.0))
                                .text_color(rgb(text_secondary))
                                .child(
                                    "Đặt lại toàn bộ màu sắc, hình nền và thanh bên về mặc định. Phím tắt nhanh: Ctrl+Shift+R hoặc cờ --reset-ui.",
                                ),
                        ),
                )
                .child(
                    div()
                        .id("reset-ui-default")
                        .flex_shrink_0()
                        .px(px(14.0))
                        .py(px(8.0))
                        .rounded(px(8.0))
                        .bg(rgb(0x7c2d12))
                        .border_1()
                        .border_color(rgb(0xb45309))
                        .text_color(rgb(0xffedd5))
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .cursor_pointer()
                        .hover(|style| style.bg(rgb(0x9a3412)))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.reset_ui_to_default(cx);
                        }))
                        .child("Reset UI to Default"),
                ),
        );

    if experimental_enabled {
        let active_section = app.settings_editor.active_section;
        let section_tabs = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .children([
                (SettingsSection::Theme, "Chủ đề & Màu sắc", Icon::Palette),
                (SettingsSection::Background, "Hình nền", Icon::Image),
                (
                    SettingsSection::Sidebar,
                    "Thanh bên & Biểu tượng",
                    Icon::PanelLeft,
                ),
            ]
            .into_iter()
            .map(|(sec, label, icon)| {
                let selected = active_section == sec;
                div()
                    .id(SharedString::from(format!("settings-sec-{sec:?}")))
                    .px(px(14.0))
                    .py(px(8.0))
                    .rounded(px(8.0))
                    .bg(rgb(if selected { accent } else { surface }))
                    .border_1()
                    .border_color(rgb(if selected { accent } else { border }))
                    .text_color(rgb(if selected { accent_text } else { text_primary }))
                    .text_size(px(13.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings_editor.active_section = sec;
                        this.settings_editor.cancel_input();
                        cx.notify();
                    }))
                    .child(
                        svg()
                            .path(format!("lucide-icons/{}-themed.svg", icon.name()))
                            .w(px(15.0))
                            .h(px(15.0))
                            .text_color(rgb(if selected { accent_text } else { text_secondary })),
                    )
                    .child(label)
            }));

        page = page.child(section_tabs).child(match active_section {
            SettingsSection::Theme => render_theme_section(app, &theme, cx),
            SettingsSection::Background => render_background_section(app, &theme, cx),
            SettingsSection::Sidebar => render_sidebar_section(app, &theme, cx),
        });
    } else {
        page = page.child(
            div()
                .p(px(16.0))
                .rounded(px(10.0))
                .bg(rgba(theme.surface_background.with_alpha(theme.surface_opacity)))
                .border_1()
                .border_color(rgb(border))
                .text_size(px(13.0))
                .text_color(rgb(text_secondary))
                .child(
                    "Bật \"Experimental: Enable UI Customization\" ở trên để chỉnh sửa màu sắc chủ đề, hình nền, biểu tượng và sắp xếp thanh bên.",
                ),
        );
    }

    page.child(
        div()
            .p(px(14.0))
            .rounded(px(radius.min(10.0)))
            .bg(rgb(theme.app_background.blend(theme.surface_background, 0.4).as_u32()))
            .border_1()
            .border_color(rgb(border))
            .text_size(px(12.0))
            .text_color(rgb(text_secondary))
            .child(format!("Tệp cấu hình giao diện: {config_path_label}")),
    )
    .into_any_element()
}

fn render_theme_section(
    app: &SidebarApp,
    theme: &ThemeConfig,
    cx: &mut Context<SidebarApp>,
) -> AnyElement {
    let border = theme.border_color.as_u32();
    let text_primary = theme.text_primary.as_u32();
    let accent = theme.primary_accent.as_u32();
    let accent_text = theme.active_text_on_accent().as_u32();
    let radius = theme.border_radius;
    let low_contrast = theme.has_low_text_contrast();
    let min_contrast = theme.min_text_contrast();

    let mut container = div().flex().flex_col().gap(px(16.0));

    // Edge Case 7: Low-contrast text safeguard warning
    if low_contrast {
        container = container.child(
            div()
                .p(px(14.0))
                .rounded(px(radius.min(10.0)))
                .bg(rgba(0xf59e0b22))
                .border_1()
                .border_color(rgb(0xf59e0b))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            svg()
                                .path("lucide-icons/triangle-alert-themed.svg")
                                .w(px(18.0))
                                .h(px(18.0))
                                .text_color(rgb(0xfbbf24))
                                .flex_shrink_0(),
                        )
                        .child(
                            div()
                                .text_size(px(13.0))
                                .text_color(rgb(0xfef3c7))
                                .child(format!(
                                    "Cảnh báo độ tương phản thấp ({min_contrast:.1}:1): Màu chữ chính quá gần với màu nền hoặc bề mặt thẻ. Hãy chọn màu tương phản hơn (hoặc nhấn Ctrl+Shift+R để đặt lại)."
                                )),
                        ),
                ),
        );
    }

    // Presets card
    container = container.child(
        div()
            .p(px(18.0))
            .rounded(px(radius))
            .bg(rgba(theme.surface_background.with_alpha(theme.surface_opacity)))
            .border_1()
            .border_color(rgb(border))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .text_size(px(15.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(text_primary))
                    .child("Bộ màu mẫu nhanh (Presets)"),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.0))
                    .children(THEME_PRESETS.iter().enumerate().map(|(idx, preset)| {
                        div()
                            .id(SharedString::from(format!("theme-preset-{idx}")))
                            .px(px(12.0))
                            .py(px(7.0))
                            .rounded(px(8.0))
                            .bg(rgb(preset.surface_background))
                            .border_1()
                            .border_color(rgb(preset.border_color))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                THEME_PRESETS[idx].apply_to(&mut this.ui_config.theme);
                                this.persist_ui_config(cx);
                            }))
                            .child(
                                div()
                                    .w(px(12.0))
                                    .h(px(12.0))
                                    .rounded(px(999.0))
                                    .bg(rgb(preset.primary_accent)),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(rgb(preset.text_primary))
                                    .child(preset.name),
                            )
                    })),
            ),
    );

    // Import / export / sample + how-to guide
    let text_secondary = theme.text_secondary.as_u32();
    let action = |id: &'static str, label: &'static str, primary: bool| {
        let d = div()
            .id(id)
            .px(px(14.0))
            .py(px(8.0))
            .rounded(px(8.0))
            .text_size(px(13.0))
            .font_weight(gpui::FontWeight::MEDIUM)
            .cursor_pointer();
        if primary {
            d.bg(rgb(accent)).text_color(rgb(accent_text))
        } else {
            d.bg(rgb(theme.app_background.as_u32()))
                .border_1()
                .border_color(rgb(border))
                .text_color(rgb(text_primary))
        }
        .child(label)
    };
    let guide = [
        "1. Nhấn \"Tải tệp mẫu\" để lưu một tệp gói giao diện JSON, rồi mở bằng trình soạn thảo văn bản.",
        "2. theme: các màu dạng #rrggbb (primary_accent, app_background, surface_background, border_color, text_primary, text_secondary), font_family, border_radius 0–32, surface_opacity 0.15–1.0.",
        "3. sidebar: groups (nhóm và danh sách tab), tab_labels (tên tab tự đặt), tab_icons (biểu tượng có sẵn). dashboard: widgets của \"Trang của tôi\" cùng vị trí, kích thước.",
        "4. Có thể chỉ giữ phần muốn đổi (ví dụ chỉ \"theme\"). Phần nào thiếu thì giữ nguyên như hiện tại.",
        "5. Lưu tệp rồi nhấn \"Nhập gói giao diện\". Tệp sai định dạng sẽ bị từ chối kèm lỗi và không đổi gì.",
        "6. Ảnh và biểu tượng tải từ máy (ảnh nền, icon tùy chỉnh, widget ảnh) không nằm trong gói. Cần bật chế độ thử nghiệm để gói có hiệu lực.",
    ];

    container = container.child(
        div()
            .p(px(18.0))
            .rounded(px(radius))
            .bg(rgba(theme.surface_background.with_alpha(theme.surface_opacity)))
            .border_1()
            .border_color(rgb(border))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .text_size(px(15.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(text_primary))
                    .child("Nhập / xuất gói giao diện (theme + bố cục)"),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.0))
                    .child(action("theme-import", "Nhập gói giao diện...", true).on_click(
                        cx.listener(|this, _, _, cx| this.import_theme(cx)),
                    ))
                    .child(action("theme-export", "Xuất gói giao diện...", false).on_click(
                        cx.listener(|this, _, _, cx| this.export_theme(cx)),
                    ))
                    .child(action("theme-sample", "Tải tệp mẫu", false).on_click(
                        cx.listener(|this, _, _, cx| this.save_theme_sample(cx)),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .text_size(px(12.0))
                    .text_color(rgb(text_secondary))
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(text_primary))
                            .child("Hướng dẫn tự tạo theme"),
                    )
                    .children(guide.iter().map(|line| div().child(*line))),
            ),
    );

    // Per-token color pickers
    let color_rows = ColorToken::ALL.into_iter().map(|token| {
        let current = token.get(&app.ui_config.theme);
        let is_editing = app.settings_editor.active_input == Some(ActiveTextInput::HexColor(token));
        let hex_display = current.to_hex_string();

        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .py(px(10.0))
            .border_b_1()
            .border_color(rgba(theme.border_color.with_alpha(0.5)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .w(px(22.0))
                                    .h(px(22.0))
                                    .rounded(px(6.0))
                                    .bg(rgb(current.as_u32()))
                                    .border_1()
                                    .border_color(rgb(border)),
                            )
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(rgb(text_primary))
                                    .child(token.label()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(if is_editing {
                                div()
                                    .id(SharedString::from(format!("hex-input-{token:?}")))
                                    .w(px(110.0))
                                    .px(px(10.0))
                                    .py(px(4.0))
                                    .rounded(px(6.0))
                                    .bg(rgb(theme.app_background.as_u32()))
                                    .border_1()
                                    .border_color(rgb(accent))
                                    .child(app.settings_editor.text_input.clone())
                                    .into_any_element()
                            } else {
                                div()
                                    .id(SharedString::from(format!("hex-input-{token:?}")))
                                    .w(px(110.0))
                                    .px(px(10.0))
                                    .py(px(5.0))
                                    .rounded(px(6.0))
                                    .bg(rgb(theme.app_background.as_u32()))
                                    .border_1()
                                    .border_color(rgb(border))
                                    .text_size(px(12.0))
                                    .text_color(rgb(text_primary))
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, window, cx| {
                                            let cur = token.get(&this.ui_config.theme).to_hex_string();
                                            let theme_clone = this.ui_config.theme.clone();
                                            this.settings_editor.start_input(
                                                ActiveTextInput::HexColor(token),
                                                cur,
                                                "#0a627d",
                                                12.0,
                                                &theme_clone,
                                                window,
                                                cx,
                                            );
                                            cx.notify();
                                        }),
                                    )
                                    .child(hex_display)
                                    .into_any_element()
                            })
                            .when(is_editing, |this| {
                                this.child(
                                    div()
                                        .id(SharedString::from(format!("hex-apply-{token:?}")))
                                        .px(px(10.0))
                                        .py(px(5.0))
                                        .rounded(px(6.0))
                                        .bg(rgb(accent))
                                        .text_size(px(12.0))
                                        .text_color(rgb(accent_text))
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            commit_active_input(this, cx);
                                        }))
                                        .child("Áp dụng"),
                                )
                            }),
                    ),
            )
            .when(
                is_editing && app.settings_editor.input_error.is_some(),
                |this| {
                    let msg = app
                        .settings_editor
                        .input_error
                        .clone()
                        .unwrap_or_default();
                    this.child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(0xf87171))
                            .child(msg),
                    )
                },
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.0))
                    .children(token.swatches().iter().enumerate().map(|(s_idx, &hex)| {
                        let is_selected = current.as_u32() == hex;
                        div()
                            .id(SharedString::from(format!("swatch-{token:?}-{s_idx}")))
                            .w(px(24.0))
                            .h(px(24.0))
                            .rounded(px(6.0))
                            .bg(rgb(hex))
                            .border_2()
                            .border_color(rgb(if is_selected { accent } else { border }))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                token.set(&mut this.ui_config.theme, HexColor::new(hex));
                                if this.settings_editor.active_input
                                    == Some(ActiveTextInput::HexColor(token))
                                {
                                    this.settings_editor.cancel_input();
                                }
                                this.persist_ui_config(cx);
                            }))
                    })),
            )
    });

    container = container.child(
        div()
            .p(px(18.0))
            .rounded(px(radius))
            .bg(rgba(theme.surface_background.with_alpha(theme.surface_opacity)))
            .border_1()
            .border_color(rgb(border))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .text_size(px(15.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(text_primary))
                    .mb(px(4.0))
                    .child("Tùy chỉnh từng màu (nhấn vào mã #hex để nhập trực tiếp)"),
            )
            .children(color_rows),
    );

    // Typography & Border Radius card
    container = container.child(
        div()
            .p(px(18.0))
            .rounded(px(radius))
            .bg(rgba(theme.surface_background.with_alpha(theme.surface_opacity)))
            .border_1()
            .border_color(rgb(border))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(15.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(text_primary))
                            .child("Phông chữ (Font Family)"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(8.0))
                            .children(FONT_FAMILY_OPTIONS.iter().enumerate().map(|(idx, &family)| {
                                let selected = app.ui_config.theme.font_family == family;
                                div()
                                    .id(SharedString::from(format!("font-opt-{idx}")))
                                    .px(px(12.0))
                                    .py(px(7.0))
                                    .rounded(px(8.0))
                                    .bg(rgb(if selected {
                                        accent
                                    } else {
                                        theme.app_background.as_u32()
                                    }))
                                    .border_1()
                                    .border_color(rgb(if selected { accent } else { border }))
                                    .text_size(px(13.0))
                                    .text_color(rgb(if selected {
                                        accent_text
                                    } else {
                                        text_primary
                                    }))
                                    .font_family(family)
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.ui_config.theme.font_family = family.to_owned();
                                        this.persist_ui_config(cx);
                                    }))
                                    .child(family)
                            })),
                    ),
            )
            .child(render_slider_row(
                "Bo góc toàn cục (Global Border Radius)",
                &format!("{:.0} px", app.ui_config.theme.border_radius),
                (app.ui_config.theme.border_radius / 24.0).clamp(0.0, 1.0),
                SliderKind::BorderRadius,
                Rc::clone(&app.settings_editor.radius_slider_bounds),
                theme,
                cx,
            ))
            .child(render_slider_row(
                "Độ mờ đục nền thẻ toàn cục (Global Div/Card Opacity)",
                &format!("{:.0}%", app.ui_config.theme.surface_opacity * 100.0),
                ((app.ui_config.theme.surface_opacity - 0.15) / 0.85).clamp(0.0, 1.0),
                SliderKind::SurfaceOpacity,
                Rc::clone(&app.settings_editor.surface_opacity_slider_bounds),
                theme,
                cx,
            )),
    );

    container.into_any_element()
}

fn render_background_section(
    app: &SidebarApp,
    theme: &ThemeConfig,
    cx: &mut Context<SidebarApp>,
) -> AnyElement {
    let border = theme.border_color.as_u32();
    let text_primary = theme.text_primary.as_u32();
    let text_secondary = theme.text_secondary.as_u32();
    let accent = theme.primary_accent.as_u32();
    let accent_text = theme.active_text_on_accent().as_u32();
    let radius = theme.border_radius;

    let bg = &app.ui_config.background;
    let has_image = bg.image_asset.is_some();
    let asset_label = bg
        .image_asset
        .as_ref()
        .map(|p| format!("custom_assets/{}", p.display()))
        .unwrap_or_else(|| "Chưa chọn ảnh nền".to_owned());

    let preview_image = app.current_background_image();

    div()
        .p(px(18.0))
        .rounded(px(radius))
        .bg(rgba(theme.surface_background.with_alpha(theme.surface_opacity)))
        .border_1()
        .border_color(rgb(border))
        .flex()
        .flex_col()
        .gap(px(18.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(16.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(16.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(text_primary))
                                .child("Ảnh nền ứng dụng (App Background)"),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(rgb(text_secondary))
                                .child(asset_label),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .id("pick-bg-image")
                                .px(px(14.0))
                                .py(px(8.0))
                                .rounded(px(8.0))
                                .bg(rgb(accent))
                                .text_color(rgb(accent_text))
                                .text_size(px(13.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.pick_background_image(cx);
                                }))
                                .child("Chọn ảnh nền..."),
                        )
                        .when(has_image, |this| {
                            this.child(
                                div()
                                    .id("clear-bg-image")
                                    .px(px(12.0))
                                    .py(px(8.0))
                                    .rounded(px(8.0))
                                    .bg(rgb(theme.app_background.as_u32()))
                                    .border_1()
                                    .border_color(rgb(border))
                                    .text_color(rgb(text_primary))
                                    .text_size(px(13.0))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.clear_background_image(cx);
                                    }))
                                    .child("Xóa ảnh"),
                            )
                        }),
                ),
        )
        // Live preview box
        .child(
            div()
                .relative()
                .w_full()
                .h(px(150.0))
                .rounded(px(radius.min(12.0)))
                .overflow_hidden()
                .bg(rgb(theme.app_background.as_u32()))
                .border_1()
                .border_color(rgb(border))
                .when_some(preview_image, |this, image| {
                    let dim_alpha = bg.blur_intensity * 0.72;
                    this.child(
                        img(image)
                            .absolute()
                            .inset_0()
                            .size_full()
                            .object_fit(ObjectFit::Cover)
                            .opacity(bg.opacity),
                    )
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .bg(rgba(theme.app_background.with_alpha(dim_alpha))),
                    )
                })
                .child(
                    div()
                        .relative()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(13.0))
                        .text_color(rgb(text_primary))
                        .child(if has_image {
                            "Xem trước độ mờ và độ trong suốt"
                        } else {
                            "Chọn tệp .png, .jpg hoặc .webp — tệp sẽ được sao chép an toàn vào custom_assets/"
                        }),
                ),
        )
        .child(render_slider_row(
            "Độ trong suốt ảnh nền (Opacity)",
            &format!("{:.0}%", bg.opacity * 100.0),
            bg.opacity,
            SliderKind::BgOpacity,
            Rc::clone(&app.settings_editor.opacity_slider_bounds),
            theme,
            cx,
        ))
        .child(render_slider_row(
            "Độ mờ & lớp phủ tối (Blur / Dim Overlay)",
            &format!("{:.0}%", bg.blur_intensity * 100.0),
            bg.blur_intensity,
            SliderKind::BgBlur,
            Rc::clone(&app.settings_editor.blur_slider_bounds),
            theme,
            cx,
        ))
        .child(render_slider_row(
            "Độ mờ đục nền thẻ các tab (Global Div/Card Opacity)",
            &format!("{:.0}%", app.ui_config.theme.surface_opacity * 100.0),
            ((app.ui_config.theme.surface_opacity - 0.15) / 0.85).clamp(0.0, 1.0),
            SliderKind::SurfaceOpacity,
            Rc::clone(&app.settings_editor.surface_opacity_slider_bounds),
            theme,
            cx,
        ))
        .into_any_element()
}

fn render_sidebar_section(
    app: &mut SidebarApp,
    theme: &ThemeConfig,
    cx: &mut Context<SidebarApp>,
) -> AnyElement {
    let surface = theme.surface_background.as_u32();
    let app_bg = theme.app_background.as_u32();
    let border = theme.border_color.as_u32();
    let text_primary = theme.text_primary.as_u32();
    let text_secondary = theme.text_secondary.as_u32();
    let accent = theme.primary_accent.as_u32();
    let accent_text = theme.active_text_on_accent().as_u32();
    let radius = theme.border_radius;

    let is_creating_group = app.settings_editor.active_input == Some(ActiveTextInput::NewGroupName);

    let groups_snapshot = app.ui_config.sidebar.groups.clone();
    let groups_count = groups_snapshot.len();

    let group_rows = groups_snapshot
        .into_iter()
        .enumerate()
        .map(|(idx, group)| {
            let group_id = group.id.clone();
            let group_id_collapse = group_id.clone();
            let group_id_up = group_id.clone();
            let group_id_down = group_id.clone();
            let group_id_rename = group_id.clone();
            let group_id_delete = group_id.clone();
            let is_renaming = app.settings_editor.active_input
                == Some(ActiveTextInput::RenameGroup(group.id.clone()));
            let label_for_edit = group.label.clone();

            div()
                .p(px(12.0))
                .rounded(px(8.0))
                .bg(rgb(app_bg))
                .border_1()
                .border_color(rgb(border))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .id(SharedString::from(format!("grp-collapse-{idx}")))
                                .px(px(6.0))
                                .py(px(4.0))
                                .rounded(px(5.0))
                                .bg(rgba(theme.surface_background.with_alpha(theme.surface_opacity)))
                                .border_1()
                                .border_color(rgb(border))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.ui_config
                                        .sidebar
                                        .toggle_group_collapsed(&group_id_collapse);
                                    this.persist_ui_config(cx);
                                }))
                                .child(
                                    svg()
                                        .path(if group.collapsed {
                                            "lucide-icons/chevron-right-themed.svg"
                                        } else {
                                            "lucide-icons/chevron-down-themed.svg"
                                        })
                                        .w(px(14.0))
                                        .h(px(14.0))
                                        .text_color(rgb(text_secondary)),
                                ),
                        )
                        .child(if is_renaming {
                            div()
                                .flex_1()
                                .px(px(8.0))
                                .py(px(4.0))
                                .rounded(px(5.0))
                                .bg(rgba(theme.surface_background.with_alpha(theme.surface_opacity)))
                                .border_1()
                                .border_color(rgb(accent))
                                .child(app.settings_editor.text_input.clone())
                                .into_any_element()
                        } else {
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(text_primary))
                                        .child(group.label.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(rgb(text_secondary))
                                        .child(format!("({} mục)", group.tabs.len())),
                                )
                                .into_any_element()
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .when(idx > 0, |this| {
                            this.child(
                                div()
                                    .id(SharedString::from(format!("grp-up-{idx}")))
                                    .px(px(7.0))
                                    .py(px(4.0))
                                    .rounded(px(5.0))
                                    .bg(rgba(theme.surface_background.with_alpha(theme.surface_opacity)))
                                    .border_1()
                                    .border_color(rgb(border))
                                    .text_size(px(11.0))
                                    .text_color(rgb(text_primary))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.ui_config.sidebar.move_group(&group_id_up, -1);
                                        this.persist_ui_config(cx);
                                    }))
                                    .child("↑"),
                            )
                        })
                        .when(idx + 1 < groups_count, |this| {
                            this.child(
                                div()
                                    .id(SharedString::from(format!("grp-down-{idx}")))
                                    .px(px(7.0))
                                    .py(px(4.0))
                                    .rounded(px(5.0))
                                    .bg(rgba(theme.surface_background.with_alpha(theme.surface_opacity)))
                                    .border_1()
                                    .border_color(rgb(border))
                                    .text_size(px(11.0))
                                    .text_color(rgb(text_primary))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.ui_config.sidebar.move_group(&group_id_down, 1);
                                        this.persist_ui_config(cx);
                                    }))
                                    .child("↓"),
                            )
                        })
                        .child(if is_renaming {
                            div()
                                .id(SharedString::from(format!("grp-save-{idx}")))
                                .px(px(9.0))
                                .py(px(4.0))
                                .rounded(px(5.0))
                                .bg(rgb(accent))
                                .text_size(px(12.0))
                                .text_color(rgb(accent_text))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    commit_active_input(this, cx);
                                }))
                                .child("Lưu")
                        } else {
                            div()
                                .id(SharedString::from(format!("grp-rename-{idx}")))
                                .px(px(9.0))
                                .py(px(4.0))
                                .rounded(px(5.0))
                                .bg(rgba(theme.surface_background.with_alpha(theme.surface_opacity)))
                                .border_1()
                                .border_color(rgb(border))
                                .text_size(px(12.0))
                                .text_color(rgb(text_primary))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    let theme_clone = this.ui_config.theme.clone();
                                    this.settings_editor.start_input(
                                        ActiveTextInput::RenameGroup(group_id_rename.clone()),
                                        label_for_edit.clone(),
                                        "Tên nhóm...",
                                        13.0,
                                        &theme_clone,
                                        window,
                                        cx,
                                    );
                                    cx.notify();
                                }))
                                .child("Đổi tên")
                        })
                        .when(groups_count > 1, |this| {
                            this.child(
                                div()
                                    .id(SharedString::from(format!("grp-del-{idx}")))
                                    .px(px(9.0))
                                    .py(px(4.0))
                                    .rounded(px(5.0))
                                    .bg(rgb(0x472325))
                                    .border_1()
                                    .border_color(rgb(0x9b4147))
                                    .text_size(px(12.0))
                                    .text_color(rgb(0xffe6e6))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.ui_config.sidebar.delete_group(&group_id_delete);
                                        this.persist_ui_config(cx);
                                    }))
                                    .child("Xóa"),
                            )
                        }),
                )
        });

    // Customizable tabs: TrangCuaToi + all standard portal tabs (excluding locked CaiDat).
    let mut customizable_tabs = vec![Tab::TrangCuaToi];
    for (_, tabs) in SECTIONS {
        customizable_tabs.extend_from_slice(tabs);
    }

    let mut tab_rows = Vec::with_capacity(customizable_tabs.len());
    for tab in customizable_tabs {
        let default_icon = tab_icon(tab);
        let icon_source = app
            .ui_config
            .sidebar
            .icon_for_tab(tab, default_icon.name());
        let icon_element = render_icon(
            &icon_source,
            default_icon,
            18.0,
            text_primary,
            &mut app.asset_cache,
        );
        let display_label = app.ui_config.sidebar.display_label(tab);
        let has_custom_label = app.ui_config.sidebar.tab_labels.contains_key(&tab);
        let has_custom_icon = app.ui_config.sidebar.tab_icons.contains_key(&tab);
        let is_renaming = app.settings_editor.active_input == Some(ActiveTextInput::RenameTab(tab));
        let picker_open = app.settings_editor.icon_picker_tab == Some(tab);

        let mut row = div()
            .p(px(10.0))
            .rounded(px(8.0))
            .bg(rgb(app_bg))
            .border_1()
            .border_color(rgb(border))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(icon_element)
                            .child(if is_renaming {
                                div()
                                    .flex_1()
                                    .px(px(8.0))
                                    .py(px(4.0))
                                    .rounded(px(5.0))
                                    .bg(rgba(theme.surface_background.with_alpha(theme.surface_opacity)))
                                    .border_1()
                                    .border_color(rgb(accent))
                                    .child(app.settings_editor.text_input.clone())
                                    .into_any_element()
                            } else {
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_size(px(13.0))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(rgb(text_primary))
                                            .child(display_label.clone()),
                                    )
                                    .when(has_custom_label, |this| {
                                        this.child(
                                            div()
                                                .text_size(px(11.0))
                                                .text_color(rgb(text_secondary))
                                                .child(format!("({})", tab.label())),
                                        )
                                    })
                                    .into_any_element()
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(if is_renaming {
                                div()
                                    .id(SharedString::from(format!("tab-save-{tab:?}")))
                                    .px(px(9.0))
                                    .py(px(4.0))
                                    .rounded(px(5.0))
                                    .bg(rgb(accent))
                                    .text_size(px(12.0))
                                    .text_color(rgb(accent_text))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        commit_active_input(this, cx);
                                    }))
                                    .child("Lưu")
                            } else {
                                let label_clone = display_label.clone();
                                div()
                                    .id(SharedString::from(format!("tab-rename-{tab:?}")))
                                    .px(px(9.0))
                                    .py(px(4.0))
                                    .rounded(px(5.0))
                                    .bg(rgba(theme.surface_background.with_alpha(theme.surface_opacity)))
                                    .border_1()
                                    .border_color(rgb(border))
                                    .text_size(px(12.0))
                                    .text_color(rgb(text_primary))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        let theme_clone = this.ui_config.theme.clone();
                                        this.settings_editor.start_input(
                                            ActiveTextInput::RenameTab(tab),
                                            label_clone.clone(),
                                            "Tên mục điều hướng...",
                                            13.0,
                                            &theme_clone,
                                            window,
                                            cx,
                                        );
                                        cx.notify();
                                    }))
                                    .child("Đổi tên")
                            })
                            .child(
                                div()
                                    .id(SharedString::from(format!("tab-icon-builtin-{tab:?}")))
                                    .px(px(9.0))
                                    .py(px(4.0))
                                    .rounded(px(5.0))
                                    .bg(rgb(if picker_open { accent } else { surface }))
                                    .border_1()
                                    .border_color(rgb(if picker_open { accent } else { border }))
                                    .text_size(px(12.0))
                                    .text_color(rgb(if picker_open {
                                        accent_text
                                    } else {
                                        text_primary
                                    }))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.settings_editor.icon_picker_tab =
                                            if this.settings_editor.icon_picker_tab == Some(tab) {
                                                None
                                            } else {
                                                Some(tab)
                                            };
                                        cx.notify();
                                    }))
                                    .child("Icon có sẵn"),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("tab-icon-upload-{tab:?}")))
                                    .px(px(9.0))
                                    .py(px(4.0))
                                    .rounded(px(5.0))
                                    .bg(rgba(theme.surface_background.with_alpha(theme.surface_opacity)))
                                    .border_1()
                                    .border_color(rgb(border))
                                    .text_size(px(12.0))
                                    .text_color(rgb(text_primary))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.pick_custom_tab_icon(tab, cx);
                                    }))
                                    .child("Tải ảnh..."),
                            )
                            .when(has_custom_icon || has_custom_label, |this| {
                                this.child(
                                    div()
                                        .id(SharedString::from(format!("tab-reset-{tab:?}")))
                                        .px(px(8.0))
                                        .py(px(4.0))
                                        .rounded(px(5.0))
                                        .bg(rgba(theme.surface_background.with_alpha(theme.surface_opacity)))
                                        .border_1()
                                        .border_color(rgb(border))
                                        .text_size(px(11.0))
                                        .text_color(rgb(text_secondary))
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.ui_config.sidebar.tab_labels.remove(&tab);
                                            this.ui_config.sidebar.tab_icons.remove(&tab);
                                            this.persist_ui_config(cx);
                                        }))
                                        .child("Mặc định"),
                                )
                            }),
                    ),
            );

        if picker_open {
            row = row.child(
                div()
                    .p(px(10.0))
                    .rounded(px(8.0))
                    .bg(rgba(theme.surface_background.with_alpha(theme.surface_opacity)))
                    .border_1()
                    .border_color(rgb(border))
                    .flex()
                    .flex_wrap()
                    .gap(px(6.0))
                    .children(CURATED_ICONS.iter().enumerate().map(|(i_idx, &(name, _))| {
                        let is_selected = matches!(
                            &icon_source,
                            IconSource::Builtin(cur) if cur == name
                        );
                        div()
                            .id(SharedString::from(format!("icon-pick-{tab:?}-{i_idx}")))
                            .w(px(32.0))
                            .h(px(32.0))
                            .rounded(px(6.0))
                            .bg(rgb(if is_selected { accent } else { app_bg }))
                            .border_1()
                            .border_color(rgb(if is_selected { accent } else { border }))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.ui_config.sidebar.set_tab_icon(
                                    tab,
                                    Some(IconSource::Builtin(name.to_owned())),
                                );
                                this.settings_editor.icon_picker_tab = None;
                                this.persist_ui_config(cx);
                            }))
                            .child(
                                svg()
                                    .path(format!("lucide-icons/{name}-themed.svg"))
                                    .w(px(16.0))
                                    .h(px(16.0))
                                    .text_color(rgb(if is_selected {
                                        accent_text
                                    } else {
                                        text_primary
                                    })),
                            )
                    })),
            );
        }

        tab_rows.push(row);
    }

    div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        // Groups management card
        .child(
            div()
                .p(px(18.0))
                .rounded(px(radius))
                .bg(rgba(theme.surface_background.with_alpha(theme.surface_opacity)))
                .border_1()
                .border_color(rgb(border))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(15.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(text_primary))
                                .child("Nhóm thanh bên (Sidebar Groups)"),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(rgb(text_secondary))
                                .child(
                                    "Kéo và thả trực tiếp các mục trong thanh bên trái để sắp xếp hoặc chuyển nhóm. Xóa một nhóm sẽ tự động chuyển các mục còn lại vào nhóm \"CHUNG\".",
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(if is_creating_group {
                            div()
                                .id("new-group-input")
                                .flex_1()
                                .px(px(12.0))
                                .py(px(7.0))
                                .rounded(px(8.0))
                                .bg(rgb(app_bg))
                                .border_1()
                                .border_color(rgb(accent))
                                .child(app.settings_editor.text_input.clone())
                                .into_any_element()
                        } else {
                            div()
                                .id("new-group-input")
                                .flex_1()
                                .px(px(12.0))
                                .py(px(8.0))
                                .rounded(px(8.0))
                                .bg(rgb(app_bg))
                                .border_1()
                                .border_color(rgb(border))
                                .text_size(px(13.0))
                                .text_color(rgb(text_secondary))
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, window, cx| {
                                        let theme_clone = this.ui_config.theme.clone();
                                        this.settings_editor.start_input(
                                            ActiveTextInput::NewGroupName,
                                            String::new(),
                                            "Nhập tên nhóm mới (ví dụ: ƯU TIÊN)...",
                                            13.0,
                                            &theme_clone,
                                            window,
                                            cx,
                                        );
                                        cx.notify();
                                    }),
                                )
                                .child("Nhập tên nhóm mới (ví dụ: ƯU TIÊN)...")
                                .into_any_element()
                        })
                        .child(
                            div()
                                .id("create-group-btn")
                                .px(px(14.0))
                                .py(px(8.0))
                                .rounded(px(8.0))
                                .bg(rgb(accent))
                                .text_size(px(13.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(rgb(accent_text))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if this.settings_editor.active_input
                                        == Some(ActiveTextInput::NewGroupName)
                                    {
                                        commit_active_input(this, cx);
                                    } else {
                                        this.ui_config.sidebar.add_group("NHÓM MỚI".to_owned());
                                        this.persist_ui_config(cx);
                                    }
                                }))
                                .child("+ Thêm nhóm"),
                        ),
                )
                .children(group_rows),
        )
        // Tab labels and icons card
        .child(
            div()
                .p(px(18.0))
                .rounded(px(radius))
                .bg(rgba(theme.surface_background.with_alpha(theme.surface_opacity)))
                .border_1()
                .border_color(rgb(border))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(15.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(text_primary))
                                .child("Tên mục & Biểu tượng tùy chỉnh (Custom Icons)"),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(rgb(text_secondary))
                                .child(
                                    "Đổi tên bất kỳ mục nào (kể cả Trang của tôi) hoặc tải ảnh .png, .jpg, .svg, .ico (tự động cắt vuông 18×18px). Mục Cài đặt luôn được ghim cố định.",
                                ),
                        ),
                )
                .children(tab_rows),
        )
        .into_any_element()
}

fn render_slider_row(
    label: &str,
    value_text: &str,
    fraction: f32,
    kind: SliderKind,
    bounds_ref: Rc<RefCell<Option<Bounds<Pixels>>>>,
    theme: &ThemeConfig,
    cx: &mut Context<SidebarApp>,
) -> impl IntoElement {
    let frac = fraction.clamp(0.0, 1.0);
    let accent = theme.primary_accent.as_u32();
    let border = theme.border_color.as_u32();
    let text_primary = theme.text_primary.as_u32();
    let text_secondary = theme.text_secondary.as_u32();

    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(rgb(text_primary))
                        .child(label.to_owned()),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(text_secondary))
                        .child(value_text.to_owned()),
                ),
        )
        .child(
            div()
                .id(SharedString::from(format!("slider-{kind:?}")))
                .w_full()
                .h(px(24.0))
                .flex()
                .items_center()
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        this.settings_editor.dragging_slider = Some(kind);
                        update_slider_from_x(this, kind, event.position.x, false, cx);
                    }),
                )
                .child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(8.0))
                        .rounded(px(999.0))
                        .bg(rgb(border))
                        .on_children_prepainted(move |bounds, _, _| {
                            if let Some(&track_bounds) = bounds.first() {
                                *bounds_ref.borrow_mut() = Some(track_bounds);
                            }
                        })
                        .child(div().absolute().inset_0())
                        .child(
                            div()
                                .h_full()
                                .w(relative(frac))
                                .rounded(px(999.0))
                                .bg(rgb(accent)),
                        ),
                ),
        )
}
