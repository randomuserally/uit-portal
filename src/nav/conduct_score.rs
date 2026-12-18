use std::collections::HashSet;
use std::{cell::RefCell, rc::Rc, time::Instant};

use anyhow::anyhow;
use gpui::{
    Context, IntoElement, Render, SharedString, Window, div, prelude::*, px, rgb, rgba, svg,
};
use lucide_static_svg::Icon;

use crate::api::{auth, conduct_score as conduct_score_api};
use crate::pin_menu::pinnable;
use crate::ui_config::{PortalWidgetType, theme_colors};

const SECTION_FADE_IN_DURATION_SECS: f32 = 0.22;
const SECTION_FADE_OUT_DURATION_SECS: f32 = 0.18;
const VIEWPORT_OVERSCAN_PX: f32 = 40.0;

#[derive(Clone, Debug, Default)]
struct SectionVisibilityState {
    in_viewport: bool,
    opacity: f32,
    target_opacity: f32,
    measured_height: Option<f32>,
}

pub struct ConductScorePage {
    report: Option<conduct_score_api::ConductScore>,
    loading: bool,
    error: Option<String>,
    request_id: u64,
    section_states: Rc<RefCell<Vec<SectionVisibilityState>>>,
    collapsed_sections: HashSet<usize>,
    last_anim_frame: Option<Instant>,
}

impl ConductScorePage {
    pub fn new(_: &mut Context<Self>) -> Self {
        Self {
            report: None,
            loading: false,
            error: None,
            request_id: 0,
            section_states: Rc::new(RefCell::new(Vec::new())),
            collapsed_sections: HashSet::new(),
            last_anim_frame: None,
        }
    }

    pub fn is_loading(&self) -> bool {
        self.loading
    }

    pub fn report(&self) -> Option<&conduct_score_api::ConductScore> {
        self.report.as_ref()
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn load_if_empty(&mut self, cx: &mut Context<Self>) {
        if self.report.is_none() && !self.loading {
            self.load(cx);
        }
    }

    pub fn load(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        self.loading = true;
        self.error = None;
        self.request_id = self.request_id.wrapping_add(1);
        let request_id = self.request_id;
        cx.notify();

        let receiver = auth::run_on_tokio(conduct_score_api::fetch_conduct_score());
        cx.spawn(async move |this, cx| {
            let result = match receiver {
                Ok(receiver) => match receiver.await {
                    Ok(result) => result,
                    Err(_) => Err(anyhow!("conduct-score network worker stopped unexpectedly")),
                },
                Err(error) => Err(error),
            };

            let _ = this.update(cx, |this, cx| {
                if this.request_id != request_id {
                    return;
                }
                this.loading = false;
                match result {
                    Ok(report) => {
                        let count = count_tracked_sections(&report);
                        *this.section_states.borrow_mut() =
                            vec![SectionVisibilityState::default(); count];
                        this.collapsed_sections.clear();
                        this.last_anim_frame = None;
                        this.report = Some(report);
                        this.error = None;
                    }
                    Err(error) => this.error = Some(format!("{error:#}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.request_id = self.request_id.wrapping_add(1);
        self.report = None;
        self.loading = false;
        self.error = None;
        self.section_states.borrow_mut().clear();
        self.collapsed_sections.clear();
        self.last_anim_frame = None;
        cx.notify();
    }

    fn step_section_animations(&mut self, window: &mut Window) {
        let mut states = self.section_states.borrow_mut();
        if states.is_empty() {
            self.last_anim_frame = None;
            return;
        }

        let now = Instant::now();
        let dt = self
            .last_anim_frame
            .map(|prev| now.duration_since(prev).as_secs_f32().clamp(0.001, 0.05))
            .unwrap_or(1.0 / 60.0);

        let mut animating = false;
        for state in states.iter_mut() {
            let diff = state.target_opacity - state.opacity;
            if diff.abs() < 0.01 {
                state.opacity = state.target_opacity;
                continue;
            }
            let duration = if diff > 0.0 {
                SECTION_FADE_IN_DURATION_SECS
            } else {
                SECTION_FADE_OUT_DURATION_SECS
            };
            let step = dt / duration;
            if diff > 0.0 {
                state.opacity = (state.opacity + step).min(state.target_opacity);
            } else {
                state.opacity = (state.opacity - step).max(state.target_opacity);
            }
            if (state.target_opacity - state.opacity).abs() >= 0.01 {
                animating = true;
            } else {
                state.opacity = state.target_opacity;
            }
        }

        if animating {
            self.last_anim_frame = Some(now);
            window.request_animation_frame();
        } else {
            self.last_anim_frame = None;
        }
    }
}

impl Render for ConductScorePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.step_section_animations(window);
        let report = self.report.clone();
        let error = self.error.clone();
        let section_states = self.section_states.clone();
        let collapsed_sections = self.collapsed_sections.clone();

        div()
            .id("conduct-score-page")
            .w_full()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap(px(14.0))
            .font_family("Be Vietnam Pro")
            .text_color(rgb(theme_colors().text))
            .child(
                div()
                    .w_full()
                    .flex()
                    .gap(px(12.0))
                    .child(
                        div().flex_1().min_w(px(0.0)).child(pinnable(
                            div()
                                .w_full()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(12.0))
                                .p(px(18.0))
                                .bg(rgba(crate::ui_config::surface_rgba(theme_colors().panel)))
                                .border_1()
                                .border_color(rgb(theme_colors().border))
                                .rounded(px(8.0))
                                .child(
                                    div()
                                        .min_w(px(0.0))
                                        .flex_1()
                                        .flex()
                                        .flex_col()
                                        .gap(px(4.0))
                                        .child(
                                            div()
                                                .text_size(px(20.0))
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .child("Tổng điểm"),
                                        )
                                        .child(
                                            div().text_size(px(12.0)).text_color(rgb(theme_colors().muted)).child(
                                                report
                                                    .as_ref()
                                                    .map(|report| report.board_name.clone())
                                                    .unwrap_or_else(|| {
                                                        "Bảng điểm rèn luyện sinh viên".to_owned()
                                                    }),
                                            ),
                                        ),
                                )
                                .when_some(
                                    report
                                        .as_ref()
                                        .and_then(|report| report.total_score.clone()),
                                    |this, score| {
                                        this.child(
                                            div()
                                                .flex_shrink_0()
                                                .text_size(px(27.0))
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .text_color(rgb(0x38bdf8))
                                                .child(score),
                                        )
                                    },
                                ),
                            PortalWidgetType::ConductScore,
                            "Điểm rèn luyện chi tiết",
                        )),
                    )
                    .child(
                        div()
                            .id("conduct-score-refresh")
                            .flex_shrink_0()
                            .w(px(64.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(rgba(crate::ui_config::surface_rgba(theme_colors().panel)))
                            .border_1()
                            .border_color(rgb(theme_colors().border))
                            .rounded(px(8.0))
                            .cursor_pointer()
                            .when(self.loading, |this| this.opacity(0.5))
                            .hover(|style| style.bg(rgb(theme_colors().hover)))
                            .on_click(cx.listener(|this, _, _, cx| this.load(cx)))
                            .child(
                                svg()
                                    .path(format!(
                                        "lucide-icons/{}-idle.svg",
                                        Icon::RotateCw.name()
                                    ))
                                    .w(px(20.0))
                                    .h(px(20.0))
                                    .text_color(rgb(theme_colors().muted)),
                            ),
                    ),
            )
            .when(self.loading && report.is_none(), |this| {
                this.child(message_card("Đang tải bảng điểm rèn luyện..."))
            })
            .when_some(error, |this, error| {
                this.child(
                    div()
                        .w_full()
                        .p(px(14.0))
                        .bg(rgb(0x351e27))
                        .border_1()
                        .border_color(rgb(0x75333d))
                        .rounded(px(8.0))
                        .text_size(px(12.0))
                        .text_color(rgb(0xffd5d9))
                        .child(error),
                )
            })
            .when_some(report, |this, report| {
                let states_snapshot = section_states.borrow().clone();
                let mut next_index = 0usize;
                let mut next_collapse_key = 0usize;
                let mut rendered_sections = Vec::with_capacity(report.sections.len());
                for section in &report.sections {
                    let base_index = next_index;
                    next_index += section.children.len();
                    let collapse_key = next_collapse_key;
                    next_collapse_key += count_section_nodes(section);
                    rendered_sections.push(render_top_section(
                        section,
                        base_index,
                        collapse_key,
                        &states_snapshot,
                        section_states.clone(),
                        &collapsed_sections,
                        cx,
                    ));
                }
                this.children(rendered_sections)
            })
    }
}

fn count_tracked_sections(report: &conduct_score_api::ConductScore) -> usize {
    report
        .sections
        .iter()
        .map(|section| section.children.len())
        .sum()
}

fn count_section_nodes(section: &conduct_score_api::ScoreSection) -> usize {
    1 + section
        .children
        .iter()
        .map(count_section_nodes)
        .sum::<usize>()
}

fn estimate_section_height(section: &conduct_score_api::ScoreSection) -> f32 {
    if section.activities.is_empty() && section.children.is_empty() {
        118.0
    } else if section.activities.is_empty() {
        64.0
    } else {
        64.0 + 34.0 + (section.activities.len() as f32 * 40.0) + 16.0
    }
}

fn message_card(message: &'static str) -> impl IntoElement {
    div()
        .w_full()
        .p(px(18.0))
        .bg(rgba(crate::ui_config::surface_rgba(theme_colors().panel)))
        .border_1()
        .border_color(rgb(theme_colors().border))
        .rounded(px(8.0))
        .text_size(px(13.0))
        .text_color(rgb(theme_colors().muted))
        .child(message)
}

fn render_top_section(
    section: &conduct_score_api::ScoreSection,
    base_index: usize,
    collapse_key: usize,
    states_snapshot: &[SectionVisibilityState],
    section_states: Rc<RefCell<Vec<SectionVisibilityState>>>,
    collapsed_sections: &HashSet<usize>,
    cx: &mut Context<ConductScorePage>,
) -> gpui::AnyElement {
    let collapsed = collapsed_sections.contains(&collapse_key);
    let activities = if section.activities.is_empty() && section.children.is_empty() {
        Some(message_card("Hiện tại chưa có dữ liệu.").into_any_element())
    } else if section.activities.is_empty() {
        None
    } else {
        Some(render_activities(
            base_index.saturating_add(10000),
            &section.activities,
        ))
    };

    let child_count = section.children.len();

    div()
        .w_full()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(10.0))
        .p(px(14.0))
        .bg(rgba(crate::ui_config::surface_rgba(theme_colors().panel)))
        .border_1()
        .border_color(rgb(theme_colors().border))
        .rounded(px(8.0))
        .child(section_header(section, collapse_key, collapsed, cx))
        .when(!collapsed, |this| {
            this.when_some(activities, |this, activities| this.child(activities))
        })
        .when(child_count > 0, |this| {
            this.when(!collapsed, |this| {
                this.child(
                    div()
                        .w_full()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .on_children_prepainted(move |bounds, window, _cx| {
                            let viewport_height = f32::from(window.viewport_size().height);
                            let mut states = section_states.borrow_mut();
                            let mut needs_frame = false;

                            for (offset, bound) in bounds.iter().take(child_count).enumerate() {
                                let Some(state) = states.get_mut(base_index + offset) else {
                                    continue;
                                };
                                let top = f32::from(bound.origin.y);
                                let bottom = f32::from(bound.bottom());
                                let height = f32::from(bound.size.height);

                                let in_viewport = bottom >= -VIEWPORT_OVERSCAN_PX
                                    && top <= viewport_height + VIEWPORT_OVERSCAN_PX;

                                if state.in_viewport != in_viewport {
                                    state.in_viewport = in_viewport;
                                    state.target_opacity = if in_viewport { 1.0 } else { 0.0 };
                                    needs_frame = true;
                                }

                                if (state.opacity > 0.01 || in_viewport) && height > 1.0 {
                                    state.measured_height = Some(height);
                                }
                            }

                            if needs_frame {
                                window.request_animation_frame();
                            }
                        })
                        .children(section.children.iter().enumerate().map(|(offset, child)| {
                            let idx = base_index + offset;
                            let state = states_snapshot.get(idx).cloned().unwrap_or_default();
                            let child_collapse_key = collapse_key
                                + 1
                                + section.children[..offset]
                                    .iter()
                                    .map(count_section_nodes)
                                    .sum::<usize>();
                            render_lazy_subsection(
                                idx,
                                child_collapse_key,
                                child,
                                &state,
                                collapsed_sections,
                                cx,
                            )
                        })),
                )
            })
        })
        .into_any_element()
}

fn render_lazy_subsection(
    section_key: usize,
    collapse_key: usize,
    section: &conduct_score_api::ScoreSection,
    state: &SectionVisibilityState,
    collapsed_sections: &HashSet<usize>,
    cx: &mut Context<ConductScorePage>,
) -> gpui::AnyElement {
    let should_mount = state.in_viewport || state.opacity > 0.01;
    if !should_mount {
        let placeholder_height = state
            .measured_height
            .unwrap_or_else(|| estimate_section_height(section));
        return div()
            .w_full()
            .min_w(px(0.0))
            .h(px(placeholder_height))
            .bg(rgba(crate::ui_config::surface_rgba(theme_colors().panel)))
            .border_1()
            .border_color(rgb(theme_colors().border))
            .rounded(px(8.0))
            .opacity(0.0)
            .into_any_element();
    }

    let activities = if section.activities.is_empty() && section.children.is_empty() {
        Some(message_card("Hiện tại chưa có dữ liệu.").into_any_element())
    } else if section.activities.is_empty() {
        None
    } else {
        Some(render_activities(section_key, &section.activities))
    };
    let collapsed = collapsed_sections.contains(&collapse_key);

    div()
        .w_full()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(10.0))
        .p(px(14.0))
        .bg(rgba(crate::ui_config::surface_rgba(theme_colors().panel)))
        .border_1()
        .border_color(rgb(theme_colors().border))
        .rounded(px(8.0))
        .opacity(state.opacity)
        .child(section_header(section, collapse_key, collapsed, cx))
        .when(!collapsed, |this| {
            this.when_some(activities, |this, activities| this.child(activities))
                .when(!section.children.is_empty(), |this| {
                    this.children(section.children.iter().enumerate().map(|(offset, child)| {
                        let child_collapse_key = collapse_key
                            + 1
                            + section.children[..offset]
                                .iter()
                                .map(count_section_nodes)
                                .sum::<usize>();
                        render_lazy_subsection(
                            section_key * 100 + offset + 1,
                            child_collapse_key,
                            child,
                            &SectionVisibilityState {
                                in_viewport: true,
                                opacity: 1.0,
                                target_opacity: 1.0,
                                measured_height: None,
                            },
                            collapsed_sections,
                            cx,
                        )
                    }))
                })
        })
        .into_any_element()
}

fn section_header(
    section: &conduct_score_api::ScoreSection,
    collapse_key: usize,
    collapsed: bool,
    cx: &mut Context<ConductScorePage>,
) -> impl IntoElement {
    div()
        .id(SharedString::from(format!(
            "conduct-score-section-{collapse_key}"
        )))
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(10.0))
        .cursor_pointer()
        .hover(|style| style.bg(rgba((theme_colors().border << 8) | 0x44)))
        .on_click(cx.listener(move |this, _, _, cx| {
            if !this.collapsed_sections.insert(collapse_key) {
                this.collapsed_sections.remove(&collapse_key);
            }
            cx.notify();
        }))
        .child(
            div()
                .min_w(px(0.0))
                .flex_1()
                .text_size(px(14.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .child(section.title.clone()),
        )
        .child(
            svg()
                .path(format!(
                    "lucide-icons/{}-idle.svg",
                    if collapsed {
                        Icon::ChevronRight.name()
                    } else {
                        Icon::ChevronDown.name()
                    }
                ))
                .w(px(16.0))
                .h(px(16.0))
                .text_color(rgb(theme_colors().muted)),
        )
        .when_some(section.total.clone(), |this, total| {
            this.child(
                div()
                    .flex_shrink_0()
                    .text_size(px(12.0))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(rgb(0x7dd3fc))
                    .child(total),
            )
        })
}

fn render_activities(
    table_id: usize,
    activities: &[conduct_score_api::ScoreActivity],
) -> gpui::AnyElement {
    let heading = div()
        .w_full()
        .flex()
        .flex_row()
        .items_center()
        .bg(rgb(theme_colors().subtle))
        .text_size(px(10.0))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(rgb(theme_colors().muted))
        .child(
            div()
                .flex_1()
                .min_w(px(260.0))
                .p(px(8.0))
                .child("Tên hoạt động"),
        )
        .child(
            div()
                .w(px(56.0))
                .flex_shrink_0()
                .p(px(8.0))
                .text_center()
                .child("Điểm"),
        )
        .child(
            div()
                .w(px(72.0))
                .flex_shrink_0()
                .p(px(8.0))
                .text_center()
                .child("Tham gia"),
        )
        .child(
            div()
                .w(px(72.0))
                .flex_shrink_0()
                .p(px(8.0))
                .text_center()
                .child("Điểm đạt"),
        )
        .child(
            div()
                .w(px(110.0))
                .flex_shrink_0()
                .p(px(8.0))
                .child("Chú thích"),
        )
        .child(
            div()
                .w(px(130.0))
                .flex_shrink_0()
                .p(px(8.0))
                .text_center()
                .child("Trạng thái"),
        )
        .child(
            div()
                .w(px(68.0))
                .flex_shrink_0()
                .p(px(8.0))
                .text_center()
                .child("Số lượng"),
        );

    div()
        .id(SharedString::from(format!(
            "conduct-score-table-{table_id}"
        )))
        .w_full()
        .min_w(px(0.0))
        .overflow_x_scroll()
        .child(
            div()
                .min_w(px(780.0))
                .w_full()
                .flex()
                .flex_col()
                .border_1()
                .border_color(rgb(theme_colors().border))
                .rounded(px(6.0))
                .overflow_hidden()
                .child(heading)
                .children(activities.iter().map(|activity| {
                    let participated = match activity.participated {
                        Some(true) => "Có",
                        Some(false) => "Không",
                        None => "—",
                    };

                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .border_t_1()
                        .border_color(rgb(theme_colors().border))
                        .text_size(px(10.0))
                        .text_color(rgb(theme_colors().text))
                        .when(activity.participated == Some(true), |this| {
                            this.bg(rgba(0x065f4633))
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(260.0))
                                .p(px(8.0))
                                .child(activity.name.clone()),
                        )
                        .child(
                            div()
                                .w(px(56.0))
                                .flex_shrink_0()
                                .p(px(8.0))
                                .text_center()
                                .child(activity.possible_points.clone()),
                        )
                        .child(
                            div()
                                .w(px(72.0))
                                .flex_shrink_0()
                                .p(px(8.0))
                                .text_center()
                                .when(activity.participated == Some(true), |this| {
                                    this.text_color(rgb(0x86efac))
                                        .font_weight(gpui::FontWeight::BOLD)
                                })
                                .child(participated),
                        )
                        .child(
                            div()
                                .w(px(72.0))
                                .flex_shrink_0()
                                .p(px(8.0))
                                .text_center()
                                .child(activity.earned_points.clone()),
                        )
                        .child(
                            div()
                                .w(px(110.0))
                                .flex_shrink_0()
                                .p(px(8.0))
                                .child(activity.note.clone()),
                        )
                        .child(
                            div()
                                .w(px(130.0))
                                .flex_shrink_0()
                                .p(px(8.0))
                                .text_center()
                                .child(activity.status.clone()),
                        )
                        .child(
                            div()
                                .w(px(68.0))
                                .flex_shrink_0()
                                .p(px(8.0))
                                .text_center()
                                .child(activity.participant_count.clone()),
                        )
                })),
        )
        .into_any_element()
}
