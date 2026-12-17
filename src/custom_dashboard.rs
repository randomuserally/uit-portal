use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    AnyElement, Bounds, BoxShadow, Context, Entity, ExternalPaths, FocusHandle, KeyDownEvent,
    KeyUpEvent, MouseButton, MouseDownEvent, MouseMoveEvent, ObjectFit, Pixels, Point,
    ScrollWheelEvent, SharedString, Window, canvas, div, fill, img, point, prelude::*, px,
    relative, rgb, rgba, size, svg,
};
use lucide_static_svg::Icon;

use crate::components::text_input::TextInput;
use crate::portal_widgets::render_portal_widget;
use crate::sidebar::SidebarApp;
use crate::tabs::Tab;
use crate::template_engine::{
    ALL_VARIABLES, PortalDataSnapshot, render_template_markdown, resolve_variable,
};
use crate::ui_assets::{CURATED_ICONS, render_icon};
use crate::ui_config::{
    CanvasRect, DashboardWidget, HexColor, IconSource, MAX_CANVAS_ZOOM, MIN_CANVAS_ZOOM,
    MIN_WIDGET_HEIGHT, MIN_WIDGET_WIDTH, MediaObjectFit, PortalWidgetType, ThemeConfig,
    ViewportMode, WidgetKind,
};

const GRID_PADDING: f32 = 16.0;
const GRID_GAP: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeEdge {
    Right,
    Bottom,
    BottomRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardSliderKind {
    Opacity,
    BorderRadius,
    FontSize,
    Padding,
}

#[derive(Clone, Debug)]
enum DashboardInteraction {
    PanCanvas {
        start_mouse: Point<Pixels>,
        start_pan: (f32, f32),
    },
    DragCanvasWidget {
        widget_id: String,
        start_mouse: Point<Pixels>,
        start_pos: (f32, f32),
    },
    ResizeCanvasWidget {
        widget_id: String,
        edge: ResizeEdge,
        start_mouse: Point<Pixels>,
        start_rect: CanvasRect,
    },
    DragGridWidget {
        widget_id: String,
        preview_cell: (u32, u32),
    },
    ResizeGridWidget {
        widget_id: String,
        preview_size: (u32, u32),
    },
    InspectorSlider {
        widget_id: String,
        kind: CardSliderKind,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveCardInput {
    Title,
    TemplateContent,
    MediaOverlayText,
}

pub struct DashboardState {
    pub focus_handle: FocusHandle,
    pub stage_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    pub selected_widget_id: Option<String>,
    pub inspector_open: bool,
    pub add_menu_open: bool,
    pub icon_picker_open: bool,
    pub variable_picker_open: bool,
    pub active_input: Option<ActiveCardInput>,
    pub text_input: Entity<TextInput>,
    pub hovered_widget_id: Option<String>,
    pub toolbar_reveal_hovered: bool,
    pub space_held: bool,
    interaction: Option<DashboardInteraction>,
    opacity_slider_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    radius_slider_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    font_slider_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    padding_slider_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
}

impl DashboardState {
    pub fn new(focus_handle: FocusHandle, text_input: Entity<TextInput>) -> Self {
        Self {
            focus_handle,
            stage_bounds: Rc::new(RefCell::new(None)),
            selected_widget_id: None,
            inspector_open: false,
            add_menu_open: false,
            icon_picker_open: false,
            variable_picker_open: false,
            active_input: None,
            text_input,
            hovered_widget_id: None,
            toolbar_reveal_hovered: false,
            space_held: false,
            interaction: None,
            opacity_slider_bounds: Rc::new(RefCell::new(None)),
            radius_slider_bounds: Rc::new(RefCell::new(None)),
            font_slider_bounds: Rc::new(RefCell::new(None)),
            padding_slider_bounds: Rc::new(RefCell::new(None)),
        }
    }

    pub fn reset_transient(&mut self) {
        self.add_menu_open = false;
        self.icon_picker_open = false;
        self.variable_picker_open = false;
        self.active_input = None;
        self.hovered_widget_id = None;
        self.toolbar_reveal_hovered = false;
        self.space_held = false;
        self.interaction = None;
    }

    pub fn start_input(
        &mut self,
        kind: ActiveCardInput,
        initial: String,
        placeholder: &str,
        font_size: f32,
        min_height: f32,
        theme: &ThemeConfig,
        window: &mut Window,
        cx: &mut Context<SidebarApp>,
    ) {
        self.active_input = Some(kind);
        let multiline = kind == ActiveCardInput::TemplateContent;
        let text_color = rgb(theme.text_primary.as_u32()).into();
        let placeholder_color = rgb(theme.text_secondary.as_u32()).into();
        let selection_color = rgba(theme.primary_accent.with_alpha(0.38)).into();
        let cursor_color = rgb(theme.primary_accent.as_u32()).into();
        self.text_input.update(cx, |input, cx| {
            input.set_multiline(multiline);
            input.set_placeholder(placeholder);
            input.set_style(
                text_color,
                placeholder_color,
                selection_color,
                cursor_color,
                font_size,
                min_height,
            );
            input.set_value(initial, cx);
            input.focus(window);
        });
    }

    pub fn clear_input(&mut self) {
        self.active_input = None;
    }

    fn slider_bounds(&self, kind: CardSliderKind) -> &Rc<RefCell<Option<Bounds<Pixels>>>> {
        match kind {
            CardSliderKind::Opacity => &self.opacity_slider_bounds,
            CardSliderKind::BorderRadius => &self.radius_slider_bounds,
            CardSliderKind::FontSize => &self.font_slider_bounds,
            CardSliderKind::Padding => &self.padding_slider_bounds,
        }
    }
}

pub fn sync_live_template_buffer(app: &mut SidebarApp, cx: &mut Context<SidebarApp>) {
    if app.custom_dashboard.active_input != Some(ActiveCardInput::TemplateContent) {
        return;
    }
    let Some(id) = app.custom_dashboard.selected_widget_id.as_deref() else {
        return;
    };
    let live_text = app.custom_dashboard.text_input.read(cx).value().to_owned();
    if let Some(w) = app
        .ui_config
        .dashboard
        .widgets
        .iter_mut()
        .find(|w| w.id == id)
        && let WidgetKind::TemplateCard { content } = &mut w.kind
    {
        *content = live_text;
    }
    cx.notify();
}

pub fn commit_active_card_input(app: &mut SidebarApp, cx: &mut Context<SidebarApp>) {
    let Some(kind) = app.custom_dashboard.active_input.take() else {
        return;
    };
    let value = app.custom_dashboard.text_input.read(cx).value().to_owned();
    let Some(id) = app.custom_dashboard.selected_widget_id.clone() else {
        cx.notify();
        return;
    };

    if let Some(w) = app
        .ui_config
        .dashboard
        .widgets
        .iter_mut()
        .find(|w| w.id == id)
    {
        match kind {
            ActiveCardInput::Title => {
                let trimmed = value.trim();
                if !trimmed.is_empty() {
                    w.title = trimmed.to_owned();
                }
            }
            ActiveCardInput::TemplateContent => {
                if let WidgetKind::TemplateCard { content } = &mut w.kind {
                    *content = value;
                }
            }
            ActiveCardInput::MediaOverlayText => {
                if let WidgetKind::MediaCard { overlay_text, .. } = &mut w.kind {
                    let trimmed = value.trim();
                    *overlay_text = if trimmed.is_empty() {
                        None
                    } else {
                        Some(trimmed.to_owned())
                    };
                }
            }
        }
    }

    app.ensure_dashboard_data_loaded(cx);
    app.persist_ui_config(cx);
}

fn zoom_around_point(
    app: &mut SidebarApp,
    local_x: f32,
    local_y: f32,
    factor: f32,
    persist: bool,
    cx: &mut Context<SidebarApp>,
) {
    let dash = &mut app.ui_config.dashboard;
    let old_zoom = dash.canvas_zoom.clamp(MIN_CANVAS_ZOOM, MAX_CANVAS_ZOOM);
    let new_zoom = (old_zoom * factor).clamp(MIN_CANVAS_ZOOM, MAX_CANVAS_ZOOM);
    if (new_zoom - old_zoom).abs() < 0.0005 {
        return;
    }

    let world_x = (local_x - dash.canvas_pan_x) / old_zoom;
    let world_y = (local_y - dash.canvas_pan_y) / old_zoom;
    dash.canvas_zoom = new_zoom;
    dash.canvas_pan_x = local_x - world_x * new_zoom;
    dash.canvas_pan_y = local_y - world_y * new_zoom;

    if persist {
        app.persist_ui_config(cx);
    } else {
        cx.notify();
    }
}

fn zoom_around_center(app: &mut SidebarApp, factor: f32, cx: &mut Context<SidebarApp>) {
    let (cx_local, cy_local) = app
        .custom_dashboard
        .stage_bounds
        .borrow()
        .map(|b| (f32::from(b.size.width) * 0.5, f32::from(b.size.height) * 0.5))
        .unwrap_or((420.0, 280.0));
    zoom_around_point(app, cx_local, cy_local, factor, true, cx);
}

fn update_card_slider_from_x(
    app: &mut SidebarApp,
    widget_id: &str,
    kind: CardSliderKind,
    x: Pixels,
    persist: bool,
    cx: &mut Context<SidebarApp>,
) {
    let bounds = *app.custom_dashboard.slider_bounds(kind).borrow();
    let Some(bounds) = bounds else {
        return;
    };
    let width = f32::from(bounds.size.width).max(1.0);
    let t = ((f32::from(x) - f32::from(bounds.origin.x)) / width).clamp(0.0, 1.0);

    if let Some(widget) = app
        .ui_config
        .dashboard
        .widgets
        .iter_mut()
        .find(|w| w.id == widget_id)
    {
        match kind {
            CardSliderKind::Opacity => {
                widget.style.opacity = Some(((0.2 + t * 0.8) * 100.0).round() / 100.0);
            }
            CardSliderKind::BorderRadius => {
                widget.style.border_radius = Some((t * 24.0).round());
            }
            CardSliderKind::FontSize => {
                widget.style.font_size = Some((10.0 + t * 14.0).round());
            }
            CardSliderKind::Padding => {
                widget.style.padding = Some((4.0 + t * 24.0).round());
            }
        }
    }

    if persist {
        app.persist_ui_config(cx);
    } else {
        cx.notify();
    }
}

fn handle_stage_mouse_move(
    app: &mut SidebarApp,
    event: &MouseMoveEvent,
    cx: &mut Context<SidebarApp>,
) {
    let Some(interaction) = app.custom_dashboard.interaction.clone() else {
        return;
    };

    // If button was released outside, finalize cleanly.
    let active_button = match &interaction {
        DashboardInteraction::PanCanvas { .. } => {
            event.pressed_button == Some(MouseButton::Middle)
                || event.pressed_button == Some(MouseButton::Left)
        }
        _ => event.pressed_button == Some(MouseButton::Left),
    };
    if !active_button {
        finalize_interaction(app, cx);
        return;
    }

    match interaction {
        DashboardInteraction::PanCanvas {
            start_mouse,
            start_pan,
        } => {
            let dx = f32::from(event.position.x - start_mouse.x);
            let dy = f32::from(event.position.y - start_mouse.y);
            app.ui_config.dashboard.canvas_pan_x = start_pan.0 + dx;
            app.ui_config.dashboard.canvas_pan_y = start_pan.1 + dy;
            cx.notify();
        }
        DashboardInteraction::DragCanvasWidget {
            widget_id,
            start_mouse,
            start_pos,
        } => {
            let zoom = app
                .ui_config
                .dashboard
                .canvas_zoom
                .clamp(MIN_CANVAS_ZOOM, MAX_CANVAS_ZOOM);
            let dx = f32::from(event.position.x - start_mouse.x) / zoom;
            let dy = f32::from(event.position.y - start_mouse.y) / zoom;
            if let Some(widget) = app
                .ui_config
                .dashboard
                .widgets
                .iter_mut()
                .find(|w| w.id == widget_id)
            {
                widget.canvas.x = (start_pos.0 + dx).round();
                widget.canvas.y = (start_pos.1 + dy).round();
            }
            cx.notify();
        }
        DashboardInteraction::ResizeCanvasWidget {
            widget_id,
            edge,
            start_mouse,
            start_rect,
        } => {
            let zoom = app
                .ui_config
                .dashboard
                .canvas_zoom
                .clamp(MIN_CANVAS_ZOOM, MAX_CANVAS_ZOOM);
            let dx = f32::from(event.position.x - start_mouse.x) / zoom;
            let dy = f32::from(event.position.y - start_mouse.y) / zoom;
            if let Some(widget) = app
                .ui_config
                .dashboard
                .widgets
                .iter_mut()
                .find(|w| w.id == widget_id)
            {
                match edge {
                    ResizeEdge::Right => {
                        widget.canvas.w = (start_rect.w + dx).max(MIN_WIDGET_WIDTH).round();
                    }
                    ResizeEdge::Bottom => {
                        widget.canvas.h = (start_rect.h + dy).max(MIN_WIDGET_HEIGHT).round();
                    }
                    ResizeEdge::BottomRight => {
                        widget.canvas.w = (start_rect.w + dx).max(MIN_WIDGET_WIDTH).round();
                        widget.canvas.h = (start_rect.h + dy).max(MIN_WIDGET_HEIGHT).round();
                    }
                }
            }
            cx.notify();
        }
        DashboardInteraction::DragGridWidget { widget_id, .. } => {
            let Some(bounds) = *app.custom_dashboard.stage_bounds.borrow() else {
                return;
            };
            let (cols, rows) = app.ui_config.dashboard.dynamic_grid_dimensions();
            let avail_w = (f32::from(bounds.size.width) - GRID_PADDING * 2.0).max(1.0);
            let avail_h = (f32::from(bounds.size.height) - GRID_PADDING * 2.0).max(1.0);
            let cell_w = avail_w / cols as f32;
            let cell_h = avail_h / rows as f32;
            let local_x = f32::from(event.position.x - bounds.origin.x) - GRID_PADDING;
            let local_y = f32::from(event.position.y - bounds.origin.y) - GRID_PADDING;

            let target_col = ((local_x / cell_w).floor().max(0.0) as u32).min(cols);
            let target_row = ((local_y / cell_h).floor().max(0.0) as u32).min(rows);
            app.custom_dashboard.interaction = Some(DashboardInteraction::DragGridWidget {
                widget_id,
                preview_cell: (target_col, target_row),
            });
            cx.notify();
        }
        DashboardInteraction::ResizeGridWidget { widget_id, .. } => {
            let Some(bounds) = *app.custom_dashboard.stage_bounds.borrow() else {
                return;
            };
            let Some(widget) = app
                .ui_config
                .dashboard
                .widgets
                .iter()
                .find(|w| w.id == widget_id)
            else {
                return;
            };
            let (cols, rows) = app.ui_config.dashboard.dynamic_grid_dimensions();
            let avail_w = (f32::from(bounds.size.width) - GRID_PADDING * 2.0).max(1.0);
            let avail_h = (f32::from(bounds.size.height) - GRID_PADDING * 2.0).max(1.0);
            let cell_w = avail_w / cols as f32;
            let cell_h = avail_h / rows as f32;
            let local_x = f32::from(event.position.x - bounds.origin.x) - GRID_PADDING;
            let local_y = f32::from(event.position.y - bounds.origin.y) - GRID_PADDING;

            let end_col = ((local_x / cell_w).ceil().max(1.0) as u32).min(cols + 2);
            let end_row = ((local_y / cell_h).ceil().max(1.0) as u32).min(rows + 2);
            let new_w = end_col.saturating_sub(widget.grid.x).max(1);
            let new_h = end_row.saturating_sub(widget.grid.y).max(1);
            app.custom_dashboard.interaction = Some(DashboardInteraction::ResizeGridWidget {
                widget_id,
                preview_size: (new_w, new_h),
            });
            cx.notify();
        }
        DashboardInteraction::InspectorSlider { widget_id, kind } => {
            update_card_slider_from_x(app, &widget_id, kind, event.position.x, false, cx);
        }
    }
}

fn finalize_interaction(app: &mut SidebarApp, cx: &mut Context<SidebarApp>) {
    let Some(interaction) = app.custom_dashboard.interaction.take() else {
        return;
    };

    match interaction {
        DashboardInteraction::DragGridWidget {
            widget_id,
            preview_cell,
        } => {
            if let Some(widget) = app
                .ui_config
                .dashboard
                .widgets
                .iter_mut()
                .find(|w| w.id == widget_id)
            {
                widget.grid.x = preview_cell.0;
                widget.grid.y = preview_cell.1;
            }
            app.persist_ui_config(cx);
        }
        DashboardInteraction::ResizeGridWidget {
            widget_id,
            preview_size,
        } => {
            if let Some(widget) = app
                .ui_config
                .dashboard
                .widgets
                .iter_mut()
                .find(|w| w.id == widget_id)
            {
                widget.grid.w = preview_size.0.max(1);
                widget.grid.h = preview_size.1.max(1);
            }
            app.persist_ui_config(cx);
        }
        DashboardInteraction::PanCanvas { .. }
        | DashboardInteraction::DragCanvasWidget { .. }
        | DashboardInteraction::ResizeCanvasWidget { .. }
        | DashboardInteraction::InspectorSlider { .. } => {
            app.persist_ui_config(cx);
        }
    }
}

pub fn render_custom_dashboard(
    app: &mut SidebarApp,
    cx: &mut Context<SidebarApp>,
) -> AnyElement {
    let theme = ThemeConfig::effective(&app.ui_config);
    let mode = app.ui_config.dashboard.viewport_mode;
    let zoom = app
        .ui_config
        .dashboard
        .canvas_zoom
        .clamp(MIN_CANVAS_ZOOM, MAX_CANVAS_ZOOM);
    let pan_x = app.ui_config.dashboard.canvas_pan_x;
    let pan_y = app.ui_config.dashboard.canvas_pan_y;

    let data_snapshot = app.portal_data_snapshot(cx);

    let toolbar_hidden = app.ui_config.dashboard.toolbar_hidden;
    let toolbar = (!toolbar_hidden).then(|| render_toolbar(app, &theme, cx));
    let stage = render_stage(app, &data_snapshot, &theme, mode, pan_x, pan_y, zoom, cx);
    let add_menu = if app.custom_dashboard.add_menu_open {
        Some(render_add_widget_menu(&theme, cx))
    } else {
        None
    };
    let inspector = if app.custom_dashboard.inspector_open {
        render_card_inspector(app, &data_snapshot, &theme, cx)
    } else {
        None
    };
    let toolbar_reveal = if toolbar_hidden {
        let hovered = app.custom_dashboard.toolbar_reveal_hovered;
        let surface = theme.surface_background.as_u32();
        let border = theme.border_color.as_u32();
        let text_primary = theme.text_primary.as_u32();
        let accent = theme.primary_accent.as_u32();
        Some(
            div()
                .id("toolbar-reveal-zone")
                .absolute()
                .top_0()
                .right_0()
                .w(px(176.0))
                .h(px(48.0))
                .flex()
                .items_start()
                .justify_end()
                .p(px(10.0))
                .on_hover(cx.listener(|this, is_hovered: &bool, _, cx| {
                    if this.custom_dashboard.toolbar_reveal_hovered != *is_hovered {
                        this.custom_dashboard.toolbar_reveal_hovered = *is_hovered;
                        cx.notify();
                    }
                }))
                .when(hovered, |zone| {
                    zone.child(
                        div()
                            .id("toolbar-reveal-btn")
                            .occlude()
                            .px(px(10.0))
                            .py(px(6.0))
                            .rounded(px(8.0))
                            .bg(rgba(theme.surface_background.with_alpha(0.92)))
                            .border_1()
                            .border_color(rgb(border))
                            .shadow(vec![BoxShadow {
                                color: rgba(0x00000066).into(),
                                offset: point(px(0.0), px(4.0)),
                                blur_radius: px(12.0),
                                spread_radius: px(0.0),
                            }])
                            .cursor_pointer()
                            .hover(move |s| s.border_color(rgb(accent)).bg(rgb(surface)))
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.ui_config.dashboard.toolbar_hidden = false;
                                    this.custom_dashboard.toolbar_reveal_hovered = false;
                                    this.persist_ui_config(cx);
                                }),
                            )
                            .child(
                                svg()
                                    .path("lucide-icons/eye-themed.svg")
                                    .w(px(13.0))
                                    .h(px(13.0))
                                    .text_color(rgb(accent)),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(rgb(text_primary))
                                    .child("Hiện thanh công cụ"),
                            ),
                    )
                }),
        )
    } else {
        None
    };

    div()
        .id("custom-dashboard-root")
        .relative()
        .size_full()
        .overflow_hidden()
        .flex()
        .flex_col()
        .font_family(theme.font_family.clone())
        .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
            handle_stage_mouse_move(this, event, cx);
        }))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                finalize_interaction(this, cx);
            }),
        )
        .on_mouse_up(
            MouseButton::Middle,
            cx.listener(|this, _, _, cx| {
                finalize_interaction(this, cx);
            }),
        )
        .when_some(toolbar, |this, bar| this.child(bar))
        .child(
            div()
                .relative()
                .flex_1()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .overflow_hidden()
                .child(stage)
                .when_some(toolbar_reveal, |this, reveal| this.child(reveal))
                .when_some(add_menu, |this, menu| this.child(menu))
                .when_some(inspector, |this, panel| this.child(panel)),
        )
        .into_any_element()
}

fn render_toolbar(
    app: &SidebarApp,
    theme: &ThemeConfig,
    cx: &mut Context<SidebarApp>,
) -> AnyElement {
    let surface = theme.surface_background.as_u32();
    let app_bg = theme.app_background.as_u32();
    let border = theme.border_color.as_u32();
    let accent = theme.primary_accent.as_u32();
    let accent_text = theme.active_text_on_accent().as_u32();
    let text_primary = theme.text_primary.as_u32();
    let text_secondary = theme.text_secondary.as_u32();

    let mode = app.ui_config.dashboard.viewport_mode;
    let is_locked = mode == ViewportMode::Locked;
    let zoom_pct = (app.ui_config.dashboard.canvas_zoom * 100.0).round() as i32;
    let (cols, rows) = app.ui_config.dashboard.dynamic_grid_dimensions();
    let page_title = app.ui_config.sidebar.display_label(Tab::TrangCuaToi);
    let has_widgets = !app.ui_config.dashboard.widgets.is_empty();

    div()
        .flex_shrink_0()
        .w_full()
        .px(px(16.0))
        .py(px(10.0))
        .bg(rgba(theme.surface_background.with_alpha(0.92)))
        .border_b_1()
        .border_color(rgb(border))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .min_w(px(0.0))
                .child(
                    div()
                        .text_size(px(16.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(rgb(text_primary))
                        .child(page_title),
                )
                // Mode toggle pill: Lock Viewport vs Unlock Viewport
                .child(
                    div()
                        .flex()
                        .items_center()
                        .p(px(3.0))
                        .rounded(px(8.0))
                        .bg(rgb(app_bg))
                        .border_1()
                        .border_color(rgb(border))
                        .gap(px(3.0))
                        .child(
                            div()
                                .id("mode-lock-viewport")
                                .px(px(10.0))
                                .py(px(5.0))
                                .rounded(px(6.0))
                                .bg(rgb(if is_locked { accent } else { app_bg }))
                                .text_color(rgb(if is_locked {
                                    accent_text
                                } else {
                                    text_secondary
                                }))
                                .text_size(px(12.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if this.ui_config.dashboard.viewport_mode
                                        != ViewportMode::Locked
                                    {
                                        this.ui_config.dashboard.viewport_mode =
                                            ViewportMode::Locked;
                                        this.custom_dashboard.interaction = None;
                                        this.persist_ui_config(cx);
                                    }
                                }))
                                .child(
                                    svg()
                                        .path("lucide-icons/lock-themed.svg")
                                        .w(px(13.0))
                                        .h(px(13.0))
                                        .text_color(rgb(if is_locked {
                                            accent_text
                                        } else {
                                            text_secondary
                                        })),
                                )
                                .child("Lock Viewport"),
                        )
                        .child(
                            div()
                                .id("mode-unlock-viewport")
                                .px(px(10.0))
                                .py(px(5.0))
                                .rounded(px(6.0))
                                .bg(rgb(if !is_locked { accent } else { app_bg }))
                                .text_color(rgb(if !is_locked {
                                    accent_text
                                } else {
                                    text_secondary
                                }))
                                .text_size(px(12.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if this.ui_config.dashboard.viewport_mode
                                        != ViewportMode::Unlocked
                                    {
                                        this.ui_config.dashboard.viewport_mode =
                                            ViewportMode::Unlocked;
                                        this.custom_dashboard.interaction = None;
                                        this.persist_ui_config(cx);
                                    }
                                }))
                                .child(
                                    svg()
                                        .path("lucide-icons/move-themed.svg")
                                        .w(px(13.0))
                                        .h(px(13.0))
                                        .text_color(rgb(if !is_locked {
                                            accent_text
                                        } else {
                                            text_secondary
                                        })),
                                )
                                .child("Unlock Viewport"),
                        ),
                )
                .when(is_locked && has_widgets, |this| {
                    this.child(
                        div()
                            .px(px(8.0))
                            .py(px(4.0))
                            .rounded(px(6.0))
                            .bg(rgb(app_bg))
                            .border_1()
                            .border_color(rgb(border))
                            .text_size(px(11.0))
                            .text_color(rgb(text_secondary))
                            .child(format!("Lưới {cols}×{rows} · Tự co giãn")),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .when(!is_locked, |this| {
                    this.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .p(px(3.0))
                            .rounded(px(8.0))
                            .bg(rgb(app_bg))
                            .border_1()
                            .border_color(rgb(border))
                            .child(
                                div()
                                    .id("canvas-zoom-out")
                                    .w(px(26.0))
                                    .h(px(26.0))
                                    .rounded(px(5.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(14.0))
                                    .text_color(rgb(text_primary))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(rgb(surface)))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        zoom_around_center(this, 1.0 / 1.15, cx);
                                    }))
                                    .child("−"),
                            )
                            .child(
                                div()
                                    .px(px(6.0))
                                    .text_size(px(12.0))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(rgb(text_primary))
                                    .child(format!("{zoom_pct}%")),
                            )
                            .child(
                                div()
                                    .id("canvas-zoom-in")
                                    .w(px(26.0))
                                    .h(px(26.0))
                                    .rounded(px(5.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(14.0))
                                    .text_color(rgb(text_primary))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(rgb(surface)))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        zoom_around_center(this, 1.15, cx);
                                    }))
                                    .child("+"),
                            ),
                    )
                    .child(
                        div()
                            .id("canvas-reset-view")
                            .px(px(10.0))
                            .py(px(6.0))
                            .rounded(px(7.0))
                            .bg(rgb(app_bg))
                            .border_1()
                            .border_color(rgb(border))
                            .text_size(px(12.0))
                            .text_color(rgb(text_primary))
                            .cursor_pointer()
                            .hover(move |s| s.bg(rgb(surface)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.ui_config.dashboard.reset_canvas_view();
                                this.persist_ui_config(cx);
                            }))
                            .child("Center / Reset View (100%)"),
                    )
                })
                .child(
                    div()
                        .id("dashboard-add-widget")
                        .px(px(12.0))
                        .py(px(6.0))
                        .rounded(px(7.0))
                        .bg(rgb(accent))
                        .text_size(px(12.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(rgb(accent_text))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.custom_dashboard.add_menu_open =
                                !this.custom_dashboard.add_menu_open;
                            cx.notify();
                        }))
                        .child("+ Thêm thẻ"),
                )
                .child(
                    div()
                        .id("dashboard-hide-toolbar")
                        .px(px(8.0))
                        .py(px(6.0))
                        .rounded(px(7.0))
                        .bg(rgb(app_bg))
                        .border_1()
                        .border_color(rgb(border))
                        .cursor_pointer()
                        .hover(move |s| s.bg(rgb(surface)))
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.ui_config.dashboard.toolbar_hidden = true;
                            this.custom_dashboard.add_menu_open = false;
                            this.custom_dashboard.toolbar_reveal_hovered = false;
                            this.persist_ui_config(cx);
                        }))
                        .child(
                            svg()
                                .path("lucide-icons/eye-off-themed.svg")
                                .w(px(13.0))
                                .h(px(13.0))
                                .text_color(rgb(text_secondary)),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(rgb(text_secondary))
                                .child("Ẩn thanh"),
                        ),
                ),
        )
        .into_any_element()
}

fn render_add_widget_menu(theme: &ThemeConfig, cx: &mut Context<SidebarApp>) -> AnyElement {
    let surface = theme.surface_background.as_u32();
    let app_bg = theme.app_background.as_u32();
    let border = theme.border_color.as_u32();
    let text_primary = theme.text_primary.as_u32();
    let text_secondary = theme.text_secondary.as_u32();

    let mut menu = div()
        .id("add-widget-dropdown")
        .occlude()
        .absolute()
        .top(px(10.0))
        .right(px(16.0))
        .w(px(276.0))
        .max_h(px(460.0))
        .overflow_y_scroll()
        .p(px(10.0))
        .rounded(px(theme.border_radius.min(12.0)))
        .bg(rgb(surface))
        .border_1()
        .border_color(rgb(border))
        .shadow(vec![BoxShadow {
            color: rgba(0x00000077).into(),
            offset: point(px(0.0), px(8.0)),
            blur_radius: px(20.0),
            spread_radius: px(0.0),
        }])
        .flex()
        .flex_col()
        .gap(px(3.0))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|_, _, _, cx| {
                cx.stop_propagation();
            }),
        );

    let mut last_category = "";
    for (idx, wt) in PortalWidgetType::ALL.into_iter().enumerate() {
        let cat = wt.category();
        if cat != last_category {
            last_category = cat;
            menu = menu.child(
                div()
                    .when(idx > 0, |d| {
                        d.mt(px(4.0))
                            .pt(px(6.0))
                            .border_t_1()
                            .border_color(rgb(border))
                    })
                    .px(px(8.0))
                    .py(px(3.0))
                    .text_size(px(10.5))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(text_secondary))
                    .child(cat),
            );
        }

        menu = menu.child(
            div()
                .id(SharedString::from(format!("add-portal-{wt:?}")))
                .px(px(10.0))
                .py(px(6.0))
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
                        let id = this.ui_config.dashboard.add_widget(
                            wt.label().to_owned(),
                            WidgetKind::PortalData { widget: wt },
                        );
                        this.custom_dashboard.selected_widget_id = Some(id);
                        this.custom_dashboard.add_menu_open = false;
                        this.ensure_dashboard_data_loaded(cx);
                        this.persist_ui_config(cx);
                    }),
                )
                .child(
                    svg()
                        .path(format!("lucide-icons/{}-themed.svg", wt.default_icon_name()))
                        .w(px(14.0))
                        .h(px(14.0))
                        .text_color(rgb(theme.primary_accent.as_u32())),
                )
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(rgb(text_primary))
                        .child(wt.label()),
                ),
        );
    }

    menu.child(
            div()
                .mt(px(4.0))
                .pt(px(6.0))
                .border_t_1()
                .border_color(rgb(border))
                .px(px(8.0))
                .pb(px(2.0))
                .text_size(px(10.5))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(text_secondary))
                .child("THẺ TÙY CHỈNH"),
        )
        .child(
            div()
                .id("add-template-card")
                .px(px(10.0))
                .py(px(7.0))
                .rounded(px(6.0))
                .cursor_pointer()
                .hover(move |s| s.bg(rgb(app_bg)))
                .flex()
                .items_center()
                .gap(px(8.0))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        let id = this.ui_config.dashboard.add_widget(
                            "Thẻ ghi chú / Template".to_owned(),
                            WidgetKind::TemplateCard {
                                content: "GPA hiện tại:\n**{score_board.gpa}**/10\nĐRL: **{training.point}**"
                                    .to_owned(),
                            },
                        );
                        this.custom_dashboard.selected_widget_id = Some(id);
                        this.custom_dashboard.add_menu_open = false;
                        this.ensure_dashboard_data_loaded(cx);
                        this.persist_ui_config(cx);
                    }),
                )
                .child(
                    svg()
                        .path("lucide-icons/file-text-themed.svg")
                        .w(px(14.0))
                        .h(px(14.0))
                        .text_color(rgb(theme.primary_accent.as_u32())),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(rgb(text_primary))
                        .child("Thẻ Template / Markdown"),
                ),
        )
        .child(
            div()
                .id("add-media-card")
                .px(px(10.0))
                .py(px(7.0))
                .rounded(px(6.0))
                .cursor_pointer()
                .hover(move |s| s.bg(rgb(app_bg)))
                .flex()
                .items_center()
                .gap(px(8.0))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        let id = this.ui_config.dashboard.add_widget(
                            "Thẻ hình ảnh".to_owned(),
                            WidgetKind::MediaCard {
                                asset_path: PathBuf::new(),
                                object_fit: MediaObjectFit::Cover,
                                overlay_text: None,
                            },
                        );
                        this.custom_dashboard.selected_widget_id = Some(id);
                        this.custom_dashboard.add_menu_open = false;
                        this.ensure_dashboard_data_loaded(cx);
                        this.persist_ui_config(cx);
                    }),
                )
                .child(
                    svg()
                        .path("lucide-icons/image-themed.svg")
                        .w(px(14.0))
                        .h(px(14.0))
                        .text_color(rgb(theme.primary_accent.as_u32())),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(rgb(text_primary))
                        .child("Thẻ Ảnh / Media"),
                ),
        )
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn render_stage(
    app: &mut SidebarApp,
    data: &PortalDataSnapshot,
    theme: &ThemeConfig,
    mode: ViewportMode,
    pan_x: f32,
    pan_y: f32,
    zoom: f32,
    cx: &mut Context<SidebarApp>,
) -> AnyElement {
    let stage_bounds_ref = Rc::clone(&app.custom_dashboard.stage_bounds);
    let focus_handle = app.custom_dashboard.focus_handle.clone();
    let has_widgets = !app.ui_config.dashboard.widgets.is_empty();
    let accent = theme.primary_accent.as_u32();

    let mut stage = div()
        .id("custom-dashboard-stage")
        .relative()
        .size_full()
        .overflow_hidden()
        .track_focus(&focus_handle)
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "space"
                && this.custom_dashboard.active_input.is_none()
                && !this.custom_dashboard.text_input.read(cx).is_focused(window)
            {
                this.custom_dashboard.space_held = true;
                cx.notify();
            }
        }))
        .on_key_up(cx.listener(|this, event: &KeyUpEvent, _, cx| {
            if event.keystroke.key == "space" {
                this.custom_dashboard.space_held = false;
                cx.notify();
            }
        }))
        .drag_over::<ExternalPaths>(move |style, _, _, _| {
            style.border_2().border_color(rgb(accent))
        })
        .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
            if let Some(first) = paths.paths().first() {
                this.attach_dropped_media_file(None, first.clone(), cx);
            }
        }))
        // Invisible full-size canvas anchor so prepaint captures exact stage bounds every frame.
        .child(
            canvas(
                move |bounds, window, _| {
                    let mut slot = stage_bounds_ref.borrow_mut();
                    if *slot != Some(bounds) {
                        *slot = Some(bounds);
                        window.request_animation_frame();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        );

    if mode == ViewportMode::Unlocked {
        let dot_color = rgba(theme.text_secondary.with_alpha(0.24));
        let origin_color = rgba(theme.primary_accent.with_alpha(0.42));

        stage = stage
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        let mut world_step = 28.0_f32;
                        while world_step * zoom < 18.0 {
                            world_step *= 2.0;
                        }
                        let screen_step = world_step * zoom;
                        let dot_size = (2.2 * zoom).clamp(1.5, 4.0);

                        let width = f32::from(bounds.size.width);
                        let height = f32::from(bounds.size.height);
                        let origin_x = f32::from(bounds.origin.x);
                        let origin_y = f32::from(bounds.origin.y);

                        let offset_x = pan_x.rem_euclid(screen_step);
                        let offset_y = pan_y.rem_euclid(screen_step);

                        let mut y = offset_y;
                        while y < height {
                            let mut x = offset_x;
                            while x < width {
                                window.paint_quad(
                                    fill(
                                        Bounds::new(
                                            point(px(origin_x + x), px(origin_y + y)),
                                            size(px(dot_size), px(dot_size)),
                                        ),
                                        dot_color,
                                    )
                                    .corner_radii(px(dot_size * 0.5)),
                                );
                                x += screen_step;
                            }
                            y += screen_step;
                        }

                        // Subtle origin crosshair at world (0, 0).
                        if pan_x >= -20.0 && pan_x <= width + 20.0 {
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(px(origin_x + pan_x), px(origin_y)),
                                    size(px(1.0), px(height)),
                                ),
                                origin_color,
                            ));
                        }
                        if pan_y >= -20.0 && pan_y <= height + 20.0 {
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(px(origin_x), px(origin_y + pan_y)),
                                    size(px(width), px(1.0)),
                                ),
                                origin_color,
                            ));
                        }
                    },
                )
                .absolute()
                .inset_0(),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    window.focus(&this.custom_dashboard.focus_handle);
                    this.custom_dashboard.add_menu_open = false;
                    this.custom_dashboard.interaction = Some(DashboardInteraction::PanCanvas {
                        start_mouse: event.position,
                        start_pan: (
                            this.ui_config.dashboard.canvas_pan_x,
                            this.ui_config.dashboard.canvas_pan_y,
                        ),
                    });
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    window.focus(&this.custom_dashboard.focus_handle);
                    this.custom_dashboard.add_menu_open = false;
                    // Left-drag on empty canvas background (or Space+Left anywhere) pans freely.
                    if this.custom_dashboard.interaction.is_none() {
                        this.custom_dashboard.selected_widget_id = None;
                        this.custom_dashboard.inspector_open = false;
                        this.custom_dashboard.variable_picker_open = false;
                        this.custom_dashboard.clear_input();
                        this.custom_dashboard.interaction = Some(DashboardInteraction::PanCanvas {
                            start_mouse: event.position,
                            start_pan: (
                                this.ui_config.dashboard.canvas_pan_x,
                                this.ui_config.dashboard.canvas_pan_y,
                            ),
                        });
                        cx.notify();
                    }
                }),
            )
            .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, window, cx| {
                cx.stop_propagation();
                let delta = event.delta.pixel_delta(window.line_height());
                let mods = event.modifiers;

                if mods.control || mods.platform {
                    let bounds = *this.custom_dashboard.stage_bounds.borrow();
                    let (local_x, local_y) = bounds
                        .map(|b| {
                            (
                                f32::from(event.position.x - b.origin.x),
                                f32::from(event.position.y - b.origin.y),
                            )
                        })
                        .unwrap_or((420.0, 280.0));
                    let scroll_y = f32::from(delta.y);
                    let factor = if scroll_y > 0.0 {
                        1.10
                    } else if scroll_y < 0.0 {
                        1.0 / 1.10
                    } else {
                        1.0
                    };
                    zoom_around_point(this, local_x, local_y, factor, false, cx);
                } else {
                    // Two-finger trackpad scroll / mouse wheel pans the infinite canvas.
                    this.ui_config.dashboard.canvas_pan_x += f32::from(delta.x);
                    this.ui_config.dashboard.canvas_pan_y += f32::from(delta.y);
                    cx.notify();
                }
            }));
    } else {
        stage = stage.on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, window, cx| {
                window.focus(&this.custom_dashboard.focus_handle);
                this.custom_dashboard.add_menu_open = false;
                if this.custom_dashboard.interaction.is_none() {
                    this.custom_dashboard.selected_widget_id = None;
                    this.custom_dashboard.inspector_open = false;
                    this.custom_dashboard.variable_picker_open = false;
                    this.custom_dashboard.clear_input();
                    cx.notify();
                }
            }),
        );
    }

    if !has_widgets {
        return stage
            .child(render_empty_state(theme, cx))
            .into_any_element();
    }

    // Render widgets according to mode.
    match mode {
        ViewportMode::Locked => {
            let bounds = *app.custom_dashboard.stage_bounds.borrow();
            let (stage_w, stage_h) = bounds
                .map(|b| (f32::from(b.size.width), f32::from(b.size.height)))
                .unwrap_or((900.0, 600.0));
            let (cols, rows) = app.ui_config.dashboard.dynamic_grid_dimensions();
            let avail_w = (stage_w - GRID_PADDING * 2.0).max(200.0);
            let avail_h = (stage_h - GRID_PADDING * 2.0).max(160.0);
            let cell_w = avail_w / cols as f32;
            let cell_h = avail_h / rows as f32;

            // Show snap-preview highlight when dragging or resizing in Locked Grid mode.
            if let Some(interaction) = app.custom_dashboard.interaction.clone() {
                match interaction {
                    DashboardInteraction::DragGridWidget {
                        widget_id,
                        preview_cell,
                    } => {
                        if let Some(w) = app
                            .ui_config
                            .dashboard
                            .widgets
                            .iter()
                            .find(|w| w.id == widget_id)
                        {
                            let px_x = GRID_PADDING + preview_cell.0 as f32 * cell_w;
                            let px_y = GRID_PADDING + preview_cell.1 as f32 * cell_h;
                            let px_w = (w.grid.w as f32 * cell_w - GRID_GAP).max(40.0);
                            let px_h = (w.grid.h as f32 * cell_h - GRID_GAP).max(40.0);
                            stage = stage.child(
                                div()
                                    .absolute()
                                    .left(px(px_x))
                                    .top(px(px_y))
                                    .w(px(px_w))
                                    .h(px(px_h))
                                    .rounded(px(theme.border_radius))
                                    .bg(rgba(theme.primary_accent.with_alpha(0.18)))
                                    .border_2()
                                    .border_color(rgb(theme.primary_accent.as_u32())),
                            );
                        }
                    }
                    DashboardInteraction::ResizeGridWidget {
                        widget_id,
                        preview_size,
                    } => {
                        if let Some(w) = app
                            .ui_config
                            .dashboard
                            .widgets
                            .iter()
                            .find(|w| w.id == widget_id)
                        {
                            let px_x = GRID_PADDING + w.grid.x as f32 * cell_w;
                            let px_y = GRID_PADDING + w.grid.y as f32 * cell_h;
                            let px_w = (preview_size.0 as f32 * cell_w - GRID_GAP).max(40.0);
                            let px_h = (preview_size.1 as f32 * cell_h - GRID_GAP).max(40.0);
                            stage = stage.child(
                                div()
                                    .absolute()
                                    .left(px(px_x))
                                    .top(px(px_y))
                                    .w(px(px_w))
                                    .h(px(px_h))
                                    .rounded(px(theme.border_radius))
                                    .bg(rgba(theme.primary_accent.with_alpha(0.18)))
                                    .border_2()
                                    .border_color(rgb(theme.primary_accent.as_u32())),
                            );
                        }
                    }
                    _ => {}
                }
            }

            let widgets = app.ui_config.dashboard.widgets.clone();
            for widget in widgets {
                let left = GRID_PADDING + widget.grid.x as f32 * cell_w;
                let top = GRID_PADDING + widget.grid.y as f32 * cell_h;
                let width = (widget.grid.w as f32 * cell_w - GRID_GAP).max(MIN_WIDGET_WIDTH);
                let height = (widget.grid.h as f32 * cell_h - GRID_GAP).max(MIN_WIDGET_HEIGHT);
                let card = render_widget_card(
                    app,
                    &widget,
                    data,
                    theme,
                    mode,
                    left,
                    top,
                    width,
                    height,
                    1.0,
                    cx,
                );
                stage = stage.child(card);
            }
        }
        ViewportMode::Unlocked => {
            // Sort by z_index ascending so higher z_index paints on top.
            let mut widgets = app.ui_config.dashboard.widgets.clone();
            widgets.sort_by_key(|w| w.z_index);

            for widget in widgets {
                let left = pan_x + widget.canvas.x * zoom;
                let top = pan_y + widget.canvas.y * zoom;
                let width = (widget.canvas.w.max(MIN_WIDGET_WIDTH)) * zoom;
                let height = (widget.canvas.h.max(MIN_WIDGET_HEIGHT)) * zoom;
                let card = render_widget_card(
                    app,
                    &widget,
                    data,
                    theme,
                    mode,
                    left,
                    top,
                    width,
                    height,
                    zoom,
                    cx,
                );
                stage = stage.child(card);
            }

            // Bottom-left canvas hint pill.
            stage = stage.child(
                div()
                    .absolute()
                    .left(px(14.0))
                    .bottom(px(12.0))
                    .px(px(10.0))
                    .py(px(5.0))
                    .rounded(px(6.0))
                    .bg(rgba(theme.surface_background.with_alpha(0.85)))
                    .border_1()
                    .border_color(rgb(theme.border_color.as_u32()))
                    .text_size(px(11.0))
                    .text_color(rgb(theme.text_secondary.as_u32()))
                    .child(if app.custom_dashboard.space_held {
                        "Chế độ kéo (Space): Kéo chuột trái để di chuyển khung nhìn"
                    } else {
                        "Kéo nền / Chuột giữa / Space+Kéo / Trackpad: Di chuyển · Ctrl+Cuộn: Thu phóng"
                    }),
            );
        }
    }

    stage.into_any_element()
}

fn render_empty_state(theme: &ThemeConfig, cx: &mut Context<SidebarApp>) -> AnyElement {
    let surface = theme.surface_background.as_u32();
    let border = theme.border_color.as_u32();
    let accent = theme.primary_accent.as_u32();
    let accent_text = theme.active_text_on_accent().as_u32();
    let text_primary = theme.text_primary.as_u32();
    let text_secondary = theme.text_secondary.as_u32();

    div()
        .relative()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.0))
        .child(
            div()
                .max_w(px(480.0))
                .p(px(28.0))
                .rounded(px(theme.border_radius))
                .bg(rgba(theme.surface_background.with_alpha(0.92)))
                .border_1()
                .border_color(rgb(border))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(14.0))
                .child(
                    svg()
                        .path("lucide-icons/layout-dashboard-themed.svg")
                        .w(px(36.0))
                        .h(px(36.0))
                        .text_color(rgb(accent)),
                )
                .child(
                    div()
                        .text_size(px(18.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(rgb(text_primary))
                        .child("Không gian cá nhân trống"),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(rgb(text_secondary))
                        .child(
                            "Tạo bố cục mẫu nhanh hoặc thêm thẻ mới. Hỗ trợ cả chế độ Lưới tự co giãn (Locked) và Canvas vô hạn kéo/thu phóng (Unlocked).",
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .mt(px(4.0))
                        .child(
                            div()
                                .id("create-starter-layout")
                                .px(px(16.0))
                                .py(px(9.0))
                                .rounded(px(8.0))
                                .bg(rgb(accent))
                                .text_size(px(13.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(rgb(accent_text))
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.ui_config.dashboard.create_starter_widgets();
                                        this.ensure_dashboard_data_loaded(cx);
                                        this.persist_ui_config(cx);
                                    }),
                                )
                                .child("Tạo bố cục mẫu"),
                        )
                        .child(
                            div()
                                .id("empty-add-card")
                                .px(px(14.0))
                                .py(px(9.0))
                                .rounded(px(8.0))
                                .bg(rgb(surface))
                                .border_1()
                                .border_color(rgb(border))
                                .text_size(px(13.0))
                                .text_color(rgb(text_primary))
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.custom_dashboard.add_menu_open = true;
                                        cx.notify();
                                    }),
                                )
                                .child("+ Thêm thẻ"),
                        ),
                ),
        )
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn render_widget_card(
    app: &mut SidebarApp,
    widget: &DashboardWidget,
    data: &PortalDataSnapshot,
    theme: &ThemeConfig,
    mode: ViewportMode,
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    zoom: f32,
    cx: &mut Context<SidebarApp>,
) -> AnyElement {
    let widget_id = widget.id.clone();
    let is_selected = app.custom_dashboard.selected_widget_id.as_deref() == Some(&widget_id);
    let is_hovered = app.custom_dashboard.hovered_widget_id.as_deref() == Some(&widget_id);
    let hide_titlebar = widget.style.hide_titlebar;

    let card_bg = widget
        .style
        .background_color
        .unwrap_or(theme.surface_background);
    let card_opacity = widget
        .style
        .opacity
        .unwrap_or(theme.surface_opacity)
        .clamp(0.15, 1.0);
    let card_border = if is_selected {
        theme.primary_accent
    } else {
        widget.style.border_color.unwrap_or(theme.border_color)
    };
    let card_radius = widget.style.border_radius.unwrap_or(theme.border_radius) * zoom.clamp(0.5, 1.5);
    let card_font = widget.style.font_size.unwrap_or(13.0) * zoom.clamp(0.6, 1.8);
    let card_pad = widget.style.padding.unwrap_or(14.0) * zoom.clamp(0.5, 1.5);

    let text_primary = theme.text_primary.as_u32();
    let text_secondary = theme.text_secondary.as_u32();
    let accent = theme.primary_accent.as_u32();

    let icon_source = widget
        .icon
        .clone()
        .unwrap_or_else(|| IconSource::Builtin("layout-dashboard".to_owned()));
    let icon_size = (16.0 * zoom).clamp(11.0, 26.0);
    let header_icon = render_icon(
        &icon_source,
        Icon::LayoutDashboard,
        icon_size,
        accent,
        &mut app.asset_cache,
    );

    let id_for_select = widget_id.clone();
    let id_for_hover = widget_id.clone();
    let id_for_drag = widget_id.clone();
    let id_for_inspect = widget_id.clone();
    let id_for_front = widget_id.clone();
    let id_for_back = widget_id.clone();
    let id_for_delete = widget_id.clone();
    let id_for_resize_r = widget_id.clone();
    let id_for_resize_b = widget_id.clone();
    let id_for_resize_br = widget_id.clone();
    let canvas_rect = widget.canvas;
    let grid_rect = widget.grid;

    let id_for_media_drop = widget_id.clone();
    let is_media_card = matches!(widget.kind, WidgetKind::MediaCard { .. });
    let body = render_widget_body(app, widget, data, theme, card_font, cx);

    let mut action_buttons = Some(
        div()
            .flex()
            .items_center()
            .gap(px(3.0))
            .flex_shrink_0()
        .when(mode == ViewportMode::Unlocked, |btns| {
            btns.child(
                div()
                    .id(SharedString::from(format!("card-front-{}", widget.id)))
                    .w(px(22.0))
                    .h(px(22.0))
                    .rounded(px(4.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgba(theme.border_color.with_alpha(0.6))))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.ui_config.dashboard.bring_to_front(&id_for_front);
                            this.persist_ui_config(cx);
                        }),
                    )
                    .child(
                        svg()
                            .path("lucide-icons/arrow-up-to-line-themed.svg")
                            .w(px(12.0))
                            .h(px(12.0))
                            .text_color(rgb(text_secondary)),
                    ),
            )
            .child(
                div()
                    .id(SharedString::from(format!("card-back-{}", widget.id)))
                    .w(px(22.0))
                    .h(px(22.0))
                    .rounded(px(4.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgba(theme.border_color.with_alpha(0.6))))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.ui_config.dashboard.send_to_back(&id_for_back);
                            this.persist_ui_config(cx);
                        }),
                    )
                    .child(
                        svg()
                            .path("lucide-icons/arrow-down-to-line-themed.svg")
                            .w(px(12.0))
                            .h(px(12.0))
                            .text_color(rgb(text_secondary)),
                    ),
            )
        })
        .child(
            div()
                .id(SharedString::from(format!("card-style-{}", widget.id)))
                .w(px(22.0))
                .h(px(22.0))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(rgba(theme.border_color.with_alpha(0.6))))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        let already = this
                            .custom_dashboard
                            .selected_widget_id
                            .as_deref()
                            == Some(&id_for_inspect)
                            && this.custom_dashboard.inspector_open;
                        this.custom_dashboard.selected_widget_id = Some(id_for_inspect.clone());
                        this.custom_dashboard.inspector_open = !already;
                        this.custom_dashboard.icon_picker_open = false;
                        this.custom_dashboard.variable_picker_open = false;
                        this.custom_dashboard.clear_input();
                        cx.notify();
                    }),
                )
                .child(
                    svg()
                        .path("lucide-icons/sliders-horizontal-themed.svg")
                        .w(px(12.0))
                        .h(px(12.0))
                        .text_color(rgb(text_secondary)),
                ),
        )
        .child(
            div()
                .id(SharedString::from(format!("card-del-{}", widget.id)))
                .w(px(22.0))
                .h(px(22.0))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(rgba(0xef444444)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.ui_config.dashboard.remove_widget(&id_for_delete);
                        if this.custom_dashboard.selected_widget_id.as_deref()
                            == Some(&id_for_delete)
                        {
                            this.custom_dashboard.selected_widget_id = None;
                            this.custom_dashboard.inspector_open = false;
                        }
                        this.persist_ui_config(cx);
                    }),
                )
                .child(
                    svg()
                        .path("lucide-icons/x-themed.svg")
                        .w(px(12.0))
                        .h(px(12.0))
                        .text_color(rgb(text_secondary)),
                ),
        ),
    );

    let show_floating_actions =
        hide_titlebar && (is_hovered || (is_selected && app.custom_dashboard.inspector_open));

    let mut card = div()
        .id(SharedString::from(format!("dash-card-{}", widget.id)))
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(width))
        .h(px(height))
        .rounded(px(card_radius))
        .bg(rgba(card_bg.with_alpha(card_opacity)))
        .border_1()
        .border_color(rgb(card_border.as_u32()))
        .shadow(vec![BoxShadow {
            color: rgba(if is_selected { 0x00000066 } else { 0x00000033 }).into(),
            offset: point(px(0.0), px(4.0)),
            blur_radius: px(if is_selected { 16.0 } else { 8.0 }),
            spread_radius: px(0.0),
        }])
        .overflow_hidden()
        .flex()
        .flex_col()
        .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
            if *hovered {
                if this.custom_dashboard.hovered_widget_id.as_deref() != Some(&id_for_hover) {
                    this.custom_dashboard.hovered_widget_id = Some(id_for_hover.clone());
                    cx.notify();
                }
            } else if this.custom_dashboard.hovered_widget_id.as_deref() == Some(&id_for_hover) {
                this.custom_dashboard.hovered_widget_id = None;
                cx.notify();
            }
        }))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                if this.sidebar_open && event.position.x >= px(240.0) {
                    this.close_sidebar(cx);
                }
                cx.stop_propagation();
                window.focus(&this.custom_dashboard.focus_handle);
                this.custom_dashboard.add_menu_open = false;

                if mode == ViewportMode::Unlocked && this.custom_dashboard.space_held {
                    this.custom_dashboard.interaction = Some(DashboardInteraction::PanCanvas {
                        start_mouse: event.position,
                        start_pan: (
                            this.ui_config.dashboard.canvas_pan_x,
                            this.ui_config.dashboard.canvas_pan_y,
                        ),
                    });
                    cx.notify();
                    return;
                }

                this.custom_dashboard.selected_widget_id = Some(id_for_select.clone());
                this.custom_dashboard.clear_input();

                // When the titlebar is hidden, allow dragging the card directly by its body.
                if hide_titlebar {
                    match mode {
                        ViewportMode::Unlocked => {
                            this.custom_dashboard.interaction =
                                Some(DashboardInteraction::DragCanvasWidget {
                                    widget_id: id_for_select.clone(),
                                    start_mouse: event.position,
                                    start_pos: (canvas_rect.x, canvas_rect.y),
                                });
                        }
                        ViewportMode::Locked => {
                            this.custom_dashboard.interaction =
                                Some(DashboardInteraction::DragGridWidget {
                                    widget_id: id_for_select.clone(),
                                    preview_cell: (grid_rect.x, grid_rect.y),
                                });
                        }
                    }
                }
                cx.notify();
            }),
        );

    if !hide_titlebar {
        card = card.child(
            div()
                .id(SharedString::from(format!("dash-hdr-{}", widget.id)))
                .flex_shrink_0()
                .px(px(card_pad.max(8.0)))
                .py(px((card_pad * 0.65).max(6.0)))
                .border_b_1()
                .border_color(rgba(theme.border_color.with_alpha(0.6)))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        if this.sidebar_open && event.position.x >= px(240.0) {
                            this.close_sidebar(cx);
                        }
                        cx.stop_propagation();
                        window.focus(&this.custom_dashboard.focus_handle);
                        this.custom_dashboard.add_menu_open = false;

                        if mode == ViewportMode::Unlocked && this.custom_dashboard.space_held {
                            this.custom_dashboard.interaction =
                                Some(DashboardInteraction::PanCanvas {
                                    start_mouse: event.position,
                                    start_pan: (
                                        this.ui_config.dashboard.canvas_pan_x,
                                        this.ui_config.dashboard.canvas_pan_y,
                                    ),
                                });
                            cx.notify();
                            return;
                        }

                        this.custom_dashboard.selected_widget_id = Some(id_for_drag.clone());
                        this.custom_dashboard.clear_input();

                        match mode {
                            ViewportMode::Unlocked => {
                                this.custom_dashboard.interaction =
                                    Some(DashboardInteraction::DragCanvasWidget {
                                        widget_id: id_for_drag.clone(),
                                        start_mouse: event.position,
                                        start_pos: (canvas_rect.x, canvas_rect.y),
                                    });
                            }
                            ViewportMode::Locked => {
                                this.custom_dashboard.interaction =
                                    Some(DashboardInteraction::DragGridWidget {
                                        widget_id: id_for_drag.clone(),
                                        preview_cell: (grid_rect.x, grid_rect.y),
                                    });
                            }
                        }
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .items_center()
                        .gap(px(7.0))
                        .child(header_icon)
                        .child(
                            div()
                                .min_w(px(0.0))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(px(card_font))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(text_primary))
                                .child(widget.title.clone()),
                        ),
                )
                .when(width > 130.0, |this| {
                    this.when_some(action_buttons.take(), |this, btns| this.child(btns))
                }),
        );
    }

    // Card body
    card = card.child(
        div()
            .flex_1()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .overflow_hidden()
            .when(!is_media_card, |d| d.p(px(card_pad)))
            .child(body),
    );

    // Floating hover-only action buttons when card titlebar is hidden
    if show_floating_actions
        && let Some(btns) = action_buttons.take()
    {
        card = card.child(
            div()
                .occlude()
                .absolute()
                .top(px(6.0))
                .right(px(6.0))
                .px(px(4.0))
                .py(px(3.0))
                .rounded(px(6.0))
                .bg(rgba(theme.surface_background.with_alpha(0.9)))
                .border_1()
                .border_color(rgb(theme.border_color.as_u32()))
                .shadow(vec![BoxShadow {
                    color: rgba(0x00000055).into(),
                    offset: point(px(0.0), px(2.0)),
                    blur_radius: px(8.0),
                    spread_radius: px(0.0),
                }])
                .child(btns),
        );
    }

    if is_media_card {
        card = card
            .drag_over::<ExternalPaths>(move |style, _, _, _| {
                style.border_2().border_color(rgb(accent))
            })
            .on_drop(cx.listener(move |this, paths: &ExternalPaths, _, cx| {
                cx.stop_propagation();
                if let Some(first) = paths.paths().first() {
                    this.attach_dropped_media_file(
                        Some(id_for_media_drop.clone()),
                        first.clone(),
                        cx,
                    );
                }
            }));
    }

    // Resize handles
    if mode == ViewportMode::Unlocked {
        // Right edge resize handle
        card = card
            .child(
                div()
                    .id(SharedString::from(format!("resize-r-{}", widget.id)))
                    .absolute()
                    .top(px(28.0))
                    .bottom(px(14.0))
                    .right_0()
                    .w(px(6.0))
                    .cursor_ew_resize()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.custom_dashboard.selected_widget_id =
                                Some(id_for_resize_r.clone());
                            this.custom_dashboard.interaction =
                                Some(DashboardInteraction::ResizeCanvasWidget {
                                    widget_id: id_for_resize_r.clone(),
                                    edge: ResizeEdge::Right,
                                    start_mouse: event.position,
                                    start_rect: canvas_rect,
                                });
                            cx.notify();
                        }),
                    ),
            )
            // Bottom edge resize handle
            .child(
                div()
                    .id(SharedString::from(format!("resize-b-{}", widget.id)))
                    .absolute()
                    .left(px(10.0))
                    .right(px(14.0))
                    .bottom_0()
                    .h(px(6.0))
                    .cursor_ns_resize()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.custom_dashboard.selected_widget_id =
                                Some(id_for_resize_b.clone());
                            this.custom_dashboard.interaction =
                                Some(DashboardInteraction::ResizeCanvasWidget {
                                    widget_id: id_for_resize_b.clone(),
                                    edge: ResizeEdge::Bottom,
                                    start_mouse: event.position,
                                    start_rect: canvas_rect,
                                });
                            cx.notify();
                        }),
                    ),
            )
            // Bottom-right corner resize grip
            .child(
                div()
                    .id(SharedString::from(format!("resize-br-{}", widget.id)))
                    .absolute()
                    .right_0()
                    .bottom_0()
                    .w(px(16.0))
                    .h(px(16.0))
                    .cursor_nwse_resize()
                    .flex()
                    .items_end()
                    .justify_end()
                    .p(px(3.0))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.custom_dashboard.selected_widget_id =
                                Some(id_for_resize_br.clone());
                            this.custom_dashboard.interaction =
                                Some(DashboardInteraction::ResizeCanvasWidget {
                                    widget_id: id_for_resize_br.clone(),
                                    edge: ResizeEdge::BottomRight,
                                    start_mouse: event.position,
                                    start_rect: canvas_rect,
                                });
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .w(px(7.0))
                            .h(px(7.0))
                            .border_r_2()
                            .border_b_2()
                            .border_color(rgba(theme.text_secondary.with_alpha(0.6))),
                    ),
            );
    } else {
        // Bottom-right grid resize grip for Locked Viewport mode
        card = card.child(
            div()
                .id(SharedString::from(format!("grid-resize-br-{}", widget.id)))
                .absolute()
                .right_0()
                .bottom_0()
                .w(px(16.0))
                .h(px(16.0))
                .cursor_nwse_resize()
                .flex()
                .items_end()
                .justify_end()
                .p(px(3.0))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.custom_dashboard.selected_widget_id = Some(id_for_resize_br.clone());
                        this.custom_dashboard.interaction =
                            Some(DashboardInteraction::ResizeGridWidget {
                                widget_id: id_for_resize_br.clone(),
                                preview_size: (grid_rect.w, grid_rect.h),
                            });
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .w(px(7.0))
                        .h(px(7.0))
                        .border_r_2()
                        .border_b_2()
                        .border_color(rgba(theme.text_secondary.with_alpha(0.6))),
                ),
        );
    }

    card.into_any_element()
}

fn render_widget_body(
    app: &mut SidebarApp,
    widget: &DashboardWidget,
    data: &PortalDataSnapshot,
    theme: &ThemeConfig,
    font_size: f32,
    cx: &mut Context<SidebarApp>,
) -> AnyElement {
    let text_primary = theme.text_primary.as_u32();
    let text_secondary = theme.text_secondary.as_u32();
    let accent = theme.primary_accent.as_u32();
    let accent_text = theme.active_text_on_accent().as_u32();

    match &widget.kind {
        WidgetKind::PortalData { widget: kind } => {
            render_portal_widget(&widget.id, *kind, data, theme, font_size, cx)
        }
        WidgetKind::TemplateCard { content } => {
            render_template_markdown(content, data, theme, font_size)
        }
        WidgetKind::MediaCard {
            asset_path,
            object_fit,
            overlay_text,
        } => {
            let media_image = app.asset_cache.get_media(asset_path);
            let fit = match object_fit {
                MediaObjectFit::Cover => ObjectFit::Cover,
                MediaObjectFit::Contain => ObjectFit::Contain,
            };
            let id_pick = widget.id.clone();

            if let Some(image) = media_image {
                div()
                    .relative()
                    .size_full()
                    .overflow_hidden()
                    .child(img(image).size_full().object_fit(fit))
                    .when_some(
                        overlay_text
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned),
                        |this, text| {
                            this.child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .right_0()
                                    .bottom_0()
                                    .px(px(12.0))
                                    .py(px(8.0))
                                    .bg(rgba(0x00000099))
                                    .text_size(px(font_size))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgb(0xffffff))
                                    .child(text),
                            )
                        },
                    )
                    .into_any_element()
            } else {
                let missing_notice = !asset_path.as_os_str().is_empty();
                div()
                    .size_full()
                    .p(px(14.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .child(
                        svg()
                            .path("lucide-icons/image-themed.svg")
                            .w(px(26.0))
                            .h(px(26.0))
                            .text_color(rgb(text_secondary)),
                    )
                    .child(
                        div()
                            .text_size(px((font_size - 1.0).max(10.0)))
                            .text_color(rgb(text_secondary))
                            .child(if missing_notice {
                                "Không thể tải ảnh đã lưu (tệp bị thiếu hoặc lỗi)."
                            } else {
                                "Kéo thả ảnh/GIF vào đây hoặc chọn từ máy"
                            }),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("media-empty-pick-{}", widget.id)))
                            .px(px(10.0))
                            .py(px(5.0))
                            .rounded(px(6.0))
                            .bg(rgb(accent))
                            .text_size(px(12.0))
                            .text_color(rgb(accent_text))
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.pick_media_card_image(id_pick.clone(), cx);
                                }),
                            )
                            .child("Chọn ảnh / GIF..."),
                    )
                    .when_some(overlay_text.clone(), |this, text| {
                        this.child(
                            div()
                                .text_size(px(font_size))
                                .text_color(rgb(text_primary))
                                .child(text),
                        )
                    })
                    .into_any_element()
            }
        }
    }
}

fn render_card_inspector(
    app: &mut SidebarApp,
    data: &PortalDataSnapshot,
    theme: &ThemeConfig,
    cx: &mut Context<SidebarApp>,
) -> Option<AnyElement> {
    let selected_id = app.custom_dashboard.selected_widget_id.clone()?;
    let widget = app
        .ui_config
        .dashboard
        .widgets
        .iter()
        .find(|w| w.id == selected_id)?
        .clone();

    let surface = theme.surface_background.as_u32();
    let app_bg = theme.app_background.as_u32();
    let border = theme.border_color.as_u32();
    let accent = theme.primary_accent.as_u32();
    let accent_text = theme.active_text_on_accent().as_u32();
    let text_primary = theme.text_primary.as_u32();
    let text_secondary = theme.text_secondary.as_u32();

    let is_editing_title = app.custom_dashboard.active_input == Some(ActiveCardInput::Title);
    let title_display = widget.title.clone();

    let icon_source = widget
        .icon
        .clone()
        .unwrap_or_else(|| IconSource::Builtin("layout-dashboard".to_owned()));
    let preview_icon = render_icon(
        &icon_source,
        Icon::LayoutDashboard,
        18.0,
        accent,
        &mut app.asset_cache,
    );

    let bg_swatches: &[u32] = &[
        0x0f1420, 0x151f31, 0x111b33, 0x1a1330, 0x0e231f, 0x26141f, 0x27272a, 0xffffff,
    ];
    let border_swatches: &[u32] = &[
        0x1e293b, 0x0a627d, 0x3b82f6, 0x7c3aed, 0x059669, 0xe11d48, 0xf59e0b, 0xcbd5e1,
    ];

    let cur_opacity = widget.style.opacity.unwrap_or(0.95);
    let cur_radius = widget.style.border_radius.unwrap_or(theme.border_radius);
    let cur_font = widget.style.font_size.unwrap_or(13.0);
    let cur_pad = widget.style.padding.unwrap_or(14.0);

    let id_title = selected_id.clone();
    let id_hide_titlebar = selected_id.clone();
    let id_icon_upload = selected_id.clone();
    let id_icon_reset = selected_id.clone();
    let id_reset_style = selected_id.clone();
    let id_delete = selected_id.clone();
    let title_for_edit = widget.title.clone();
    let titlebar_hidden = widget.style.hide_titlebar;

    let mut panel = div()
        .id("card-inspector-drawer")
        .occlude()
        .absolute()
        .top(px(10.0))
        .right(px(14.0))
        .bottom(px(14.0))
        .w(px(320.0))
        .p(px(14.0))
        .rounded(px(theme.border_radius.min(12.0)))
        .bg(rgba(theme.surface_background.with_alpha(0.97)))
        .border_1()
        .border_color(rgb(border))
        .shadow(vec![BoxShadow {
            color: rgba(0x00000080).into(),
            offset: point(px(-4.0), px(6.0)),
            blur_radius: px(20.0),
            spread_radius: px(0.0),
        }])
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|_, _, _, cx| {
                cx.stop_propagation();
            }),
        )
        // Inspector header
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(rgb(text_primary))
                        .child("Tùy chỉnh thẻ (Per-Card)"),
                )
                .child(
                    div()
                        .id("inspector-close")
                        .px(px(7.0))
                        .py(px(3.0))
                        .rounded(px(5.0))
                        .text_size(px(12.0))
                        .text_color(rgb(text_secondary))
                        .cursor_pointer()
                        .hover(move |s| s.bg(rgb(app_bg)))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.custom_dashboard.inspector_open = false;
                            this.custom_dashboard.clear_input();
                            this.custom_dashboard.icon_picker_open = false;
                            this.custom_dashboard.variable_picker_open = false;
                            cx.notify();
                        }))
                        .child("Đóng"),
                ),
        )
        // Card Title
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(rgb(text_secondary))
                        .child("Tiêu đề thẻ"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(if is_editing_title {
                            div()
                                .id("inspector-title-input")
                                .flex_1()
                                .px(px(10.0))
                                .py(px(5.0))
                                .rounded(px(6.0))
                                .bg(rgb(app_bg))
                                .border_1()
                                .border_color(rgb(accent))
                                .child(app.custom_dashboard.text_input.clone())
                                .into_any_element()
                        } else {
                            div()
                                .id("inspector-title-input")
                                .flex_1()
                                .px(px(10.0))
                                .py(px(6.0))
                                .rounded(px(6.0))
                                .bg(rgb(app_bg))
                                .border_1()
                                .border_color(rgb(border))
                                .text_size(px(12.0))
                                .text_color(rgb(text_primary))
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.custom_dashboard.selected_widget_id =
                                            Some(id_title.clone());
                                        let theme_clone = this.ui_config.theme.clone();
                                        this.custom_dashboard.start_input(
                                            ActiveCardInput::Title,
                                            title_for_edit.clone(),
                                            "Tiêu đề thẻ...",
                                            12.0,
                                            18.0,
                                            &theme_clone,
                                            window,
                                            cx,
                                        );
                                        cx.notify();
                                    }),
                                )
                                .child(title_display)
                                .into_any_element()
                        })
                        .when(is_editing_title, |this| {
                            this.child(
                                div()
                                    .id("inspector-title-save")
                                    .px(px(8.0))
                                    .py(px(6.0))
                                    .rounded(px(6.0))
                                    .bg(rgb(accent))
                                    .text_size(px(11.0))
                                    .text_color(rgb(accent_text))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        commit_active_card_input(this, cx);
                                    }))
                                    .child("Lưu"),
                            )
                        }),
                ),
        )
        // Hide card titlebar toggle
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .p(px(8.0))
                .rounded(px(7.0))
                .bg(rgb(app_bg))
                .border_1()
                .border_color(rgb(border))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(rgb(text_primary))
                                .child("Ẩn thanh tiêu đề thẻ"),
                        )
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(rgb(text_secondary))
                                .child("Nút tùy chỉnh & đóng chỉ hiện khi rê chuột"),
                        ),
                )
                .child(
                    div()
                        .id("inspector-toggle-hide-titlebar")
                        .flex_shrink_0()
                        .px(px(9.0))
                        .py(px(5.0))
                        .rounded(px(6.0))
                        .bg(rgb(if titlebar_hidden { accent } else { surface }))
                        .border_1()
                        .border_color(rgb(if titlebar_hidden { accent } else { border }))
                        .text_size(px(11.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(rgb(if titlebar_hidden {
                            accent_text
                        } else {
                            text_primary
                        }))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(w) = this
                                .ui_config
                                .dashboard
                                .widgets
                                .iter_mut()
                                .find(|w| w.id == id_hide_titlebar)
                            {
                                w.style.hide_titlebar = !w.style.hide_titlebar;
                            }
                            this.persist_ui_config(cx);
                        }))
                        .child(if titlebar_hidden { "Đang ẩn" } else { "Đang hiện" }),
                ),
        )
        // Card Icon
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(rgb(text_secondary))
                        .child("Biểu tượng thẻ"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .w(px(28.0))
                                .h(px(28.0))
                                .rounded(px(6.0))
                                .bg(rgb(app_bg))
                                .border_1()
                                .border_color(rgb(border))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(preview_icon),
                        )
                        .child(
                            div()
                                .id("inspector-icon-builtin")
                                .px(px(8.0))
                                .py(px(5.0))
                                .rounded(px(6.0))
                                .bg(rgb(if app.custom_dashboard.icon_picker_open {
                                    accent
                                } else {
                                    app_bg
                                }))
                                .border_1()
                                .border_color(rgb(border))
                                .text_size(px(11.0))
                                .text_color(rgb(if app.custom_dashboard.icon_picker_open {
                                    accent_text
                                } else {
                                    text_primary
                                }))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.custom_dashboard.icon_picker_open =
                                        !this.custom_dashboard.icon_picker_open;
                                    cx.notify();
                                }))
                                .child("Icon"),
                        )
                        .child(
                            div()
                                .id("inspector-icon-upload")
                                .px(px(8.0))
                                .py(px(5.0))
                                .rounded(px(6.0))
                                .bg(rgb(app_bg))
                                .border_1()
                                .border_color(rgb(border))
                                .text_size(px(11.0))
                                .text_color(rgb(text_primary))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.pick_custom_widget_icon(id_icon_upload.clone(), cx);
                                }))
                                .child("Tải ảnh..."),
                        )
                        .child(
                            div()
                                .id("inspector-icon-reset")
                                .px(px(7.0))
                                .py(px(5.0))
                                .rounded(px(6.0))
                                .bg(rgb(app_bg))
                                .border_1()
                                .border_color(rgb(border))
                                .text_size(px(11.0))
                                .text_color(rgb(text_secondary))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(w) = this
                                        .ui_config
                                        .dashboard
                                        .widgets
                                        .iter_mut()
                                        .find(|w| w.id == id_icon_reset)
                                    {
                                        w.icon = None;
                                    }
                                    this.persist_ui_config(cx);
                                }))
                                .child("Mặc định"),
                        ),
                ),
        );

    if app.custom_dashboard.icon_picker_open {
        let id_icon_pick = selected_id.clone();
        panel = panel.child(
            div()
                .p(px(8.0))
                .rounded(px(8.0))
                .bg(rgb(app_bg))
                .border_1()
                .border_color(rgb(border))
                .flex()
                .flex_wrap()
                .gap(px(5.0))
                .children(CURATED_ICONS.iter().enumerate().map(|(idx, &(name, _))| {
                    let id_clone = id_icon_pick.clone();
                    div()
                        .id(SharedString::from(format!("w-icon-{idx}")))
                        .w(px(28.0))
                        .h(px(28.0))
                        .rounded(px(5.0))
                        .bg(rgb(surface))
                        .border_1()
                        .border_color(rgb(border))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(w) = this
                                .ui_config
                                .dashboard
                                .widgets
                                .iter_mut()
                                .find(|w| w.id == id_clone)
                            {
                                w.icon = Some(IconSource::Builtin(name.to_owned()));
                            }
                            this.custom_dashboard.icon_picker_open = false;
                            this.persist_ui_config(cx);
                        }))
                        .child(
                            svg()
                                .path(format!("lucide-icons/{name}-themed.svg"))
                                .w(px(14.0))
                                .h(px(14.0))
                                .text_color(rgb(text_primary)),
                        )
                })),
        );
    }

    // Kind-specific editor: Template / Markdown + Insert Variable dropdown, or Media Card controls.
    match &widget.kind {
        WidgetKind::TemplateCard { content } => {
            let is_editing_tpl =
                app.custom_dashboard.active_input == Some(ActiveCardInput::TemplateContent);
            let tpl_display = if content.is_empty() {
                "Nhấn vào đây để nhập nội dung (hỗ trợ **đậm**, *nghiêng*, `code`, xuống dòng và {biến})..."
                    .to_owned()
            } else {
                content.clone()
            };
            let content_for_edit = content.clone();
            let id_tpl_start = selected_id.clone();
            let id_tpl_bold = selected_id.clone();
            let id_tpl_italic = selected_id.clone();
            let id_tpl_nl = selected_id.clone();
            let var_picker_open = app.custom_dashboard.variable_picker_open;

            let mut tpl_section = div()
                .pt(px(8.0))
                .border_t_1()
                .border_color(rgb(border))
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
                                .text_size(px(11.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(text_secondary))
                                .child("Nội dung Template / Markdown"),
                        )
                        .child(
                            div()
                                .id("inspector-insert-var-toggle")
                                .px(px(8.0))
                                .py(px(4.0))
                                .rounded(px(5.0))
                                .bg(rgb(if var_picker_open { accent } else { app_bg }))
                                .border_1()
                                .border_color(rgb(if var_picker_open { accent } else { border }))
                                .text_size(px(11.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(rgb(if var_picker_open {
                                    accent_text
                                } else {
                                    text_primary
                                }))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.custom_dashboard.variable_picker_open =
                                        !this.custom_dashboard.variable_picker_open;
                                    cx.notify();
                                }))
                                .child("+ Insert Variable"),
                        ),
                )
                .child(if is_editing_tpl {
                    div()
                        .id("inspector-template-editor")
                        .w_full()
                        .min_h(px(84.0))
                        .max_h(px(160.0))
                        .overflow_y_scroll()
                        .p(px(9.0))
                        .rounded(px(7.0))
                        .bg(rgb(app_bg))
                        .border_1()
                        .border_color(rgb(accent))
                        .child(app.custom_dashboard.text_input.clone())
                        .into_any_element()
                } else {
                    div()
                        .id("inspector-template-editor")
                        .w_full()
                        .min_h(px(84.0))
                        .max_h(px(160.0))
                        .overflow_y_scroll()
                        .p(px(9.0))
                        .rounded(px(7.0))
                        .bg(rgb(app_bg))
                        .border_1()
                        .border_color(rgb(border))
                        .text_size(px(12.0))
                        .text_color(rgb(if !content.is_empty() {
                            text_primary
                        } else {
                            text_secondary
                        }))
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.custom_dashboard.selected_widget_id =
                                    Some(id_tpl_start.clone());
                                let theme_clone = this.ui_config.theme.clone();
                                this.custom_dashboard.start_input(
                                    ActiveCardInput::TemplateContent,
                                    content_for_edit.clone(),
                                    "Nhập nội dung (**đậm**, *nghiêng*, `code`, {biến})...",
                                    12.0,
                                    66.0,
                                    &theme_clone,
                                    window,
                                    cx,
                                );
                                cx.notify();
                            }),
                        )
                        .child(tpl_display)
                        .into_any_element()
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(5.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .id("tpl-fmt-bold")
                                        .px(px(7.0))
                                        .py(px(3.0))
                                        .rounded(px(5.0))
                                        .bg(rgb(app_bg))
                                        .border_1()
                                        .border_color(rgb(border))
                                        .text_size(px(11.0))
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(rgb(text_primary))
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            append_to_template_card(
                                                this,
                                                &id_tpl_bold,
                                                "**chữ đậm**",
                                                cx,
                                            );
                                        }))
                                        .child("B"),
                                )
                                .child(
                                    div()
                                        .id("tpl-fmt-italic")
                                        .px(px(7.0))
                                        .py(px(3.0))
                                        .rounded(px(5.0))
                                        .bg(rgb(app_bg))
                                        .border_1()
                                        .border_color(rgb(border))
                                        .text_size(px(11.0))
                                        .italic()
                                        .text_color(rgb(text_primary))
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            append_to_template_card(
                                                this,
                                                &id_tpl_italic,
                                                "*nghiêng*",
                                                cx,
                                            );
                                        }))
                                        .child("I"),
                                )
                                .child(
                                    div()
                                        .id("tpl-fmt-nl")
                                        .px(px(7.0))
                                        .py(px(3.0))
                                        .rounded(px(5.0))
                                        .bg(rgb(app_bg))
                                        .border_1()
                                        .border_color(rgb(border))
                                        .text_size(px(11.0))
                                        .text_color(rgb(text_secondary))
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            append_to_template_card(this, &id_tpl_nl, "\n", cx);
                                        }))
                                        .child("↵ Xuống dòng"),
                                ),
                        )
                        .when(is_editing_tpl, |this| {
                            this.child(
                                div()
                                    .id("tpl-save-btn")
                                    .px(px(9.0))
                                    .py(px(3.0))
                                    .rounded(px(5.0))
                                    .bg(rgb(accent))
                                    .text_size(px(11.0))
                                    .text_color(rgb(accent_text))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        commit_active_card_input(this, cx);
                                    }))
                                    .child("Lưu"),
                            )
                        }),
                );

            if var_picker_open {
                let id_var_insert = selected_id.clone();
                let mut var_list = div()
                    .id("variable-picker-dropdown")
                    .max_h(px(210.0))
                    .overflow_y_scroll()
                    .p(px(8.0))
                    .rounded(px(8.0))
                    .bg(rgb(app_bg))
                    .border_1()
                    .border_color(rgb(border))
                    .flex()
                    .flex_col()
                    .gap(px(4.0));

                let mut last_group = "";
                for (v_idx, spec) in ALL_VARIABLES.iter().enumerate() {
                    if spec.group != last_group {
                        last_group = spec.group;
                        var_list = var_list.child(
                            div()
                                .mt(px(if v_idx == 0 { 0.0 } else { 4.0 }))
                                .px(px(4.0))
                                .text_size(px(10.0))
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(rgb(accent))
                                .child(spec.group),
                        );
                    }
                    let token = format!("{{{}}}", spec.key);
                    let token_for_click = token.clone();
                    let id_clone = id_var_insert.clone();
                    let preview_val =
                        resolve_variable(spec.key, data).unwrap_or_else(|| "--".to_owned());

                    var_list = var_list.child(
                        div()
                            .id(SharedString::from(format!("var-opt-{v_idx}")))
                            .px(px(7.0))
                            .py(px(5.0))
                            .rounded(px(5.0))
                            .bg(rgb(surface))
                            .border_1()
                            .border_color(rgba(theme.border_color.with_alpha(0.6)))
                            .cursor_pointer()
                            .hover(move |s| s.border_color(rgb(accent)))
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                append_to_template_card(this, &id_clone, &token_for_click, cx);
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .font_family("Consolas")
                                            .text_size(px(11.0))
                                            .text_color(rgb(text_primary))
                                            .child(token),
                                    )
                                    .child(
                                        div()
                                            .max_w(px(90.0))
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .text_size(px(10.0))
                                            .text_color(rgb(accent))
                                            .child(preview_val),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(rgb(text_secondary))
                                    .child(spec.label),
                            ),
                    );
                }

                tpl_section = tpl_section.child(var_list);
            }

            panel = panel.child(tpl_section);
        }
        WidgetKind::MediaCard {
            asset_path,
            object_fit,
            overlay_text,
        } => {
            let has_media = !asset_path.as_os_str().is_empty();
            let id_pick = selected_id.clone();
            let id_clear = selected_id.clone();
            let id_fit_cover = selected_id.clone();
            let id_fit_contain = selected_id.clone();
            let id_overlay = selected_id.clone();
            let is_editing_overlay =
                app.custom_dashboard.active_input == Some(ActiveCardInput::MediaOverlayText);
            let overlay_for_edit = overlay_text.clone().unwrap_or_default();
            let overlay_display = overlay_text
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "Chữ phủ tùy chọn (nhấn để nhập)...".to_owned());

            panel = panel.child(
                div()
                    .pt(px(8.0))
                    .border_t_1()
                    .border_color(rgb(border))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(text_secondary))
                            .child("Tùy chỉnh Ảnh / GIF (Media Card)"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .id("inspector-media-pick")
                                    .px(px(10.0))
                                    .py(px(6.0))
                                    .rounded(px(6.0))
                                    .bg(rgb(accent))
                                    .text_size(px(12.0))
                                    .text_color(rgb(accent_text))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.pick_media_card_image(id_pick.clone(), cx);
                                    }))
                                    .child("Chọn ảnh / GIF..."),
                            )
                            .when(has_media, |this| {
                                this.child(
                                    div()
                                        .id("inspector-media-clear")
                                        .px(px(9.0))
                                        .py(px(6.0))
                                        .rounded(px(6.0))
                                        .bg(rgb(app_bg))
                                        .border_1()
                                        .border_color(rgb(border))
                                        .text_size(px(12.0))
                                        .text_color(rgb(text_secondary))
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Some(w) = this
                                                .ui_config
                                                .dashboard
                                                .widgets
                                                .iter_mut()
                                                .find(|w| w.id == id_clear)
                                                && let WidgetKind::MediaCard { asset_path, .. } =
                                                    &mut w.kind
                                            {
                                                asset_path.clear();
                                            }
                                            this.persist_ui_config(cx);
                                        }))
                                        .child("Xóa ảnh"),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(rgb(text_secondary))
                                    .child("Chế độ khung:"),
                            )
                            .child(
                                div()
                                    .id("media-fit-cover")
                                    .px(px(9.0))
                                    .py(px(4.0))
                                    .rounded(px(5.0))
                                    .bg(rgb(if *object_fit == MediaObjectFit::Cover {
                                        accent
                                    } else {
                                        app_bg
                                    }))
                                    .border_1()
                                    .border_color(rgb(border))
                                    .text_size(px(11.0))
                                    .text_color(rgb(if *object_fit == MediaObjectFit::Cover {
                                        accent_text
                                    } else {
                                        text_primary
                                    }))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(w) = this
                                            .ui_config
                                            .dashboard
                                            .widgets
                                            .iter_mut()
                                            .find(|w| w.id == id_fit_cover)
                                            && let WidgetKind::MediaCard { object_fit, .. } =
                                                &mut w.kind
                                        {
                                            *object_fit = MediaObjectFit::Cover;
                                        }
                                        this.persist_ui_config(cx);
                                    }))
                                    .child("Cover"),
                            )
                            .child(
                                div()
                                    .id("media-fit-contain")
                                    .px(px(9.0))
                                    .py(px(4.0))
                                    .rounded(px(5.0))
                                    .bg(rgb(if *object_fit == MediaObjectFit::Contain {
                                        accent
                                    } else {
                                        app_bg
                                    }))
                                    .border_1()
                                    .border_color(rgb(border))
                                    .text_size(px(11.0))
                                    .text_color(rgb(if *object_fit == MediaObjectFit::Contain {
                                        accent_text
                                    } else {
                                        text_primary
                                    }))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(w) = this
                                            .ui_config
                                            .dashboard
                                            .widgets
                                            .iter_mut()
                                            .find(|w| w.id == id_fit_contain)
                                            && let WidgetKind::MediaCard { object_fit, .. } =
                                                &mut w.kind
                                        {
                                            *object_fit = MediaObjectFit::Contain;
                                        }
                                        this.persist_ui_config(cx);
                                    }))
                                    .child("Contain"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(if is_editing_overlay {
                                div()
                                    .id("inspector-media-overlay")
                                    .flex_1()
                                    .px(px(9.0))
                                    .py(px(5.0))
                                    .rounded(px(6.0))
                                    .bg(rgb(app_bg))
                                    .border_1()
                                    .border_color(rgb(accent))
                                    .child(app.custom_dashboard.text_input.clone())
                                    .into_any_element()
                            } else {
                                div()
                                    .id("inspector-media-overlay")
                                    .flex_1()
                                    .px(px(9.0))
                                    .py(px(6.0))
                                    .rounded(px(6.0))
                                    .bg(rgb(app_bg))
                                    .border_1()
                                    .border_color(rgb(border))
                                    .text_size(px(11.0))
                                    .text_color(rgb(if overlay_text.is_some() {
                                        text_primary
                                    } else {
                                        text_secondary
                                    }))
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, window, cx| {
                                            cx.stop_propagation();
                                            this.custom_dashboard.selected_widget_id =
                                                Some(id_overlay.clone());
                                            let theme_clone = this.ui_config.theme.clone();
                                            this.custom_dashboard.start_input(
                                                ActiveCardInput::MediaOverlayText,
                                                overlay_for_edit.clone(),
                                                "Chữ phủ tùy chọn...",
                                                11.0,
                                                18.0,
                                                &theme_clone,
                                                window,
                                                cx,
                                            );
                                            cx.notify();
                                        }),
                                    )
                                    .child(overlay_display)
                                    .into_any_element()
                            })
                            .when(is_editing_overlay, |this| {
                                this.child(
                                    div()
                                        .id("inspector-overlay-save")
                                        .px(px(8.0))
                                        .py(px(6.0))
                                        .rounded(px(6.0))
                                        .bg(rgb(accent))
                                        .text_size(px(11.0))
                                        .text_color(rgb(accent_text))
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            commit_active_card_input(this, cx);
                                        }))
                                        .child("Lưu"),
                                )
                            }),
                    ),
            );
        }
        WidgetKind::PortalData { .. } => {}
    }

    // Background color override swatches
    let id_bg = selected_id.clone();
    panel = panel.child(
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(rgb(text_secondary))
                    .child("Màu nền thẻ (Background Override)"),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(5.0))
                    .children(bg_swatches.iter().enumerate().map(|(idx, &hex)| {
                        let id_clone = id_bg.clone();
                        let selected = widget.style.background_color == Some(HexColor::new(hex));
                        div()
                            .id(SharedString::from(format!("card-bg-sw-{idx}")))
                            .w(px(22.0))
                            .h(px(22.0))
                            .rounded(px(5.0))
                            .bg(rgb(hex))
                            .border_2()
                            .border_color(rgb(if selected { accent } else { border }))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(w) = this
                                    .ui_config
                                    .dashboard
                                    .widgets
                                    .iter_mut()
                                    .find(|w| w.id == id_clone)
                                {
                                    w.style.background_color = Some(HexColor::new(hex));
                                }
                                this.persist_ui_config(cx);
                            }))
                    })),
            ),
    );

    // Border color override swatches
    let id_border = selected_id.clone();
    panel = panel.child(
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(rgb(text_secondary))
                    .child("Màu viền thẻ (Border Override)"),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(5.0))
                    .children(border_swatches.iter().enumerate().map(|(idx, &hex)| {
                        let id_clone = id_border.clone();
                        let selected = widget.style.border_color == Some(HexColor::new(hex));
                        div()
                            .id(SharedString::from(format!("card-bd-sw-{idx}")))
                            .w(px(22.0))
                            .h(px(22.0))
                            .rounded(px(5.0))
                            .bg(rgb(hex))
                            .border_2()
                            .border_color(rgb(if selected { accent } else { border }))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(w) = this
                                    .ui_config
                                    .dashboard
                                    .widgets
                                    .iter_mut()
                                    .find(|w| w.id == id_clone)
                                {
                                    w.style.border_color = Some(HexColor::new(hex));
                                }
                                this.persist_ui_config(cx);
                            }))
                    })),
            ),
    );

    // Per-card sliders: Opacity, Border Radius, Font Size, Padding
    panel = panel
        .child(render_card_slider(
            "Độ mờ đục (Opacity)",
            &format!("{:.0}%", cur_opacity * 100.0),
            ((cur_opacity - 0.2) / 0.8).clamp(0.0, 1.0),
            selected_id.clone(),
            CardSliderKind::Opacity,
            Rc::clone(&app.custom_dashboard.opacity_slider_bounds),
            theme,
            cx,
        ))
        .child(render_card_slider(
            "Bo góc (Border Radius)",
            &format!("{:.0} px", cur_radius),
            (cur_radius / 24.0).clamp(0.0, 1.0),
            selected_id.clone(),
            CardSliderKind::BorderRadius,
            Rc::clone(&app.custom_dashboard.radius_slider_bounds),
            theme,
            cx,
        ))
        .child(render_card_slider(
            "Cỡ chữ (Font Size)",
            &format!("{:.0} px", cur_font),
            ((cur_font - 10.0) / 14.0).clamp(0.0, 1.0),
            selected_id.clone(),
            CardSliderKind::FontSize,
            Rc::clone(&app.custom_dashboard.font_slider_bounds),
            theme,
            cx,
        ))
        .child(render_card_slider(
            "Khoảng đệm (Padding)",
            &format!("{:.0} px", cur_pad),
            ((cur_pad - 4.0) / 24.0).clamp(0.0, 1.0),
            selected_id.clone(),
            CardSliderKind::Padding,
            Rc::clone(&app.custom_dashboard.padding_slider_bounds),
            theme,
            cx,
        ))
        // Reset style & delete buttons
        .child(
            div()
                .pt(px(8.0))
                .border_t_1()
                .border_color(rgb(border))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .id("inspector-reset-style")
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(px(6.0))
                        .bg(rgb(app_bg))
                        .border_1()
                        .border_color(rgb(border))
                        .text_size(px(12.0))
                        .text_color(rgb(text_primary))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(w) = this
                                .ui_config
                                .dashboard
                                .widgets
                                .iter_mut()
                                .find(|w| w.id == id_reset_style)
                            {
                                w.style = Default::default();
                            }
                            this.persist_ui_config(cx);
                        }))
                        .child("Đặt lại kiểu"),
                )
                .child(
                    div()
                        .id("inspector-delete-card")
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(px(6.0))
                        .bg(rgb(0x472325))
                        .border_1()
                        .border_color(rgb(0x9b4147))
                        .text_size(px(12.0))
                        .text_color(rgb(0xffe6e6))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.ui_config.dashboard.remove_widget(&id_delete);
                            this.custom_dashboard.selected_widget_id = None;
                            this.custom_dashboard.inspector_open = false;
                            this.persist_ui_config(cx);
                        }))
                        .child("Xóa thẻ"),
                ),
        );

    Some(panel.into_any_element())
}

#[allow(clippy::too_many_arguments)]
fn render_card_slider(
    label: &str,
    value_text: &str,
    fraction: f32,
    widget_id: String,
    kind: CardSliderKind,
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
        .gap(px(5.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(rgb(text_primary))
                        .child(label.to_owned()),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(rgb(text_secondary))
                        .child(value_text.to_owned()),
                ),
        )
        .child(
            div()
                .id(SharedString::from(format!("card-slider-{kind:?}")))
                .w_full()
                .h(px(20.0))
                .flex()
                .items_center()
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.custom_dashboard.interaction =
                            Some(DashboardInteraction::InspectorSlider {
                                widget_id: widget_id.clone(),
                                kind,
                            });
                        update_card_slider_from_x(
                            this,
                            &widget_id,
                            kind,
                            event.position.x,
                            false,
                            cx,
                        );
                    }),
                )
                .child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(6.0))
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

fn append_to_template_card(
    app: &mut SidebarApp,
    widget_id: &str,
    snippet: &str,
    cx: &mut Context<SidebarApp>,
) {
    if app.custom_dashboard.active_input == Some(ActiveCardInput::TemplateContent) {
        app.custom_dashboard
            .text_input
            .update(cx, |input, cx| input.insert_at_cursor(snippet, cx));
        sync_live_template_buffer(app, cx);
    } else if let Some(w) = app
        .ui_config
        .dashboard
        .widgets
        .iter_mut()
        .find(|w| w.id == widget_id)
        && let WidgetKind::TemplateCard { content } = &mut w.kind
    {
        content.push_str(snippet);
    }
    app.ensure_dashboard_data_loaded(cx);
    app.persist_ui_config(cx);
}
