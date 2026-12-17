use gpui::{
    App, Global, IntoElement, MouseButton, MouseDownEvent, Pixels, Point, WeakEntity, div,
    prelude::*,
};

use crate::sidebar::SidebarApp;
use crate::ui_config::PortalWidgetType;

#[derive(Clone, Debug)]
pub struct PinContextMenu {
    pub widget: PortalWidgetType,
    pub title: String,
    pub position: Point<Pixels>,
}

#[derive(Default)]
pub struct PinMenuGlobal {
    pub enabled: bool,
    pub sidebar: Option<WeakEntity<SidebarApp>>,
    pub active_menu: Option<PinContextMenu>,
}

impl Global for PinMenuGlobal {}

pub fn init(sidebar: WeakEntity<SidebarApp>, enabled: bool, cx: &mut App) {
    cx.set_global(PinMenuGlobal {
        enabled,
        sidebar: Some(sidebar),
        active_menu: None,
    });
}

pub fn set_enabled(enabled: bool, cx: &mut App) {
    if cx.has_global::<PinMenuGlobal>() {
        let state = cx.global_mut::<PinMenuGlobal>();
        state.enabled = enabled;
        if !enabled {
            state.active_menu = None;
        }
    }
}

pub fn open(widget: PortalWidgetType, title: impl Into<String>, position: Point<Pixels>, cx: &mut App) {
    if !cx.has_global::<PinMenuGlobal>() {
        return;
    }
    let sidebar = {
        let state = cx.global_mut::<PinMenuGlobal>();
        if !state.enabled {
            return;
        }
        state.active_menu = Some(PinContextMenu {
            widget,
            title: title.into(),
            position,
        });
        state.sidebar.clone()
    };

    if let Some(sidebar) = sidebar {
        cx.defer(move |cx| {
            let _ = sidebar.update(cx, |_, cx| cx.notify());
        });
    }
}

/// Clears any open context menu without re-entrantly updating `SidebarApp`.
/// Callers inside `SidebarApp` should follow this with `cx.notify()`.
pub fn clear(cx: &mut App) {
    if !cx.has_global::<PinMenuGlobal>() {
        return;
    }
    cx.global_mut::<PinMenuGlobal>().active_menu = None;
}

pub fn active(cx: &App) -> Option<PinContextMenu> {
    cx.try_global::<PinMenuGlobal>()
        .filter(|state| state.enabled)
        .and_then(|state| state.active_menu.clone())
}

/// Wraps any portal card/div so right-clicking it opens the "Thêm vào Trang cá nhân" menu
/// whenever Experimental UI Customization is enabled.
pub fn pinnable(
    child: impl IntoElement,
    widget: PortalWidgetType,
    title: &'static str,
) -> gpui::Div {
    div()
        .w_full()
        .min_w(gpui::px(0.0))
        .flex()
        .flex_col()
        .on_mouse_down(MouseButton::Right, move |event: &MouseDownEvent, _, cx| {
            if cx
                .try_global::<PinMenuGlobal>()
                .is_some_and(|state| state.enabled)
            {
                cx.stop_propagation();
                open(widget, title, event.position, cx);
            }
        })
        .child(child)
}
