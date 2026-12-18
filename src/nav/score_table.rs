use std::{cell::RefCell, rc::Rc, time::Instant};

use anyhow::anyhow;
use gpui::{
    AnyElement, Context, IntoElement, MouseButton, Render, SharedString, Window, div, prelude::*,
    px, relative, rgb, rgba, svg,
};
use lucide_static_svg::Icon;

use crate::api::{
    auth,
    score_table::{
        self as score_table_api, ByCtdt, ForeignLanguage, OutsideProgramSubject, ProgramLine,
        ProgramSemester, ScoreTableResponse, SemesterGroup, SemesterSubject,
    },
};
use crate::pin_menu::pinnable;
use crate::ui_config::{PortalWidgetType, theme_colors};

const PRIMARY: u32 = 0x3b82f6;
const SUCCESS: u32 = 0x22c55e;
const WARNING: u32 = 0xf59e0b;
const DANGER: u32 = 0xf43f5e;
const SECTION_FADE_IN_DURATION_SECS: f32 = 0.22;
const SECTION_FADE_OUT_DURATION_SECS: f32 = 0.18;
const VIEWPORT_OVERSCAN_PX: f32 = 40.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScoreTab {
    Summary,
    BySemester,
    ByCtdt,
}

#[derive(Clone, Debug, Default)]
struct SectionVisibilityState {
    in_viewport: bool,
    opacity: f32,
    target_opacity: f32,
    measured_height: Option<f32>,
}

pub struct ScoreTablePage {
    report: Option<ScoreTableResponse>,
    loading: bool,
    error: Option<String>,
    request_id: u64,
    active_tab: ScoreTab,
    section_states: Rc<RefCell<Vec<SectionVisibilityState>>>,
    program_line_states: Rc<RefCell<Vec<SectionVisibilityState>>>,
    last_anim_frame: Option<Instant>,
}

impl ScoreTablePage {
    pub fn new(_: &mut Context<Self>) -> Self {
        Self {
            report: None,
            loading: false,
            error: None,
            request_id: 0,
            active_tab: ScoreTab::Summary,
            section_states: Rc::new(RefCell::new(Vec::new())),
            program_line_states: Rc::new(RefCell::new(Vec::new())),
            last_anim_frame: None,
        }
    }

    pub fn is_loading(&self) -> bool {
        self.loading
    }

    pub fn report(&self) -> Option<&ScoreTableResponse> {
        self.report.as_ref()
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn load(&mut self, cx: &mut Context<Self>) {
        if self.report.is_some() || self.loading {
            return;
        }
        self.reload(cx);
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        self.loading = true;
        self.error = None;
        self.request_id = self.request_id.wrapping_add(1);
        let request_id = self.request_id;
        cx.notify();

        let receiver = auth::run_on_tokio(score_table_api::fetch_score_table());
        cx.spawn(async move |this, cx| {
            let result = match receiver {
                Ok(receiver) => match receiver.await {
                    Ok(result) => result,
                    Err(_) => Err(anyhow!("Không thể kết nối với máy chủ")),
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
                        let count = count_lazy_sections(this.active_tab, &report);
                        *this.section_states.borrow_mut() =
                            vec![SectionVisibilityState::default(); count];
                        *this.program_line_states.borrow_mut() =
                            vec![SectionVisibilityState::default(); count_program_lines(&report)];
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
        self.program_line_states.borrow_mut().clear();
        self.last_anim_frame = None;
        cx.notify();
    }

    fn select_tab(&mut self, tab: ScoreTab, cx: &mut Context<Self>) {
        if self.active_tab == tab {
            return;
        }
        self.active_tab = tab;
        if let Some(report) = &self.report {
            let count = count_lazy_sections(tab, report);
            *self.section_states.borrow_mut() = vec![SectionVisibilityState::default(); count];
            *self.program_line_states.borrow_mut() =
                vec![SectionVisibilityState::default(); count_program_lines(report)];
            self.last_anim_frame = None;
        }
        cx.notify();
    }

    fn step_section_animations(&mut self, window: &mut Window) {
        let mut states = self.section_states.borrow_mut();
        let mut program_line_states = self.program_line_states.borrow_mut();
        if states.is_empty() && program_line_states.is_empty() {
            self.last_anim_frame = None;
            return;
        }

        let now = Instant::now();
        let dt = self
            .last_anim_frame
            .map(|prev| now.duration_since(prev).as_secs_f32().clamp(0.001, 0.05))
            .unwrap_or(1.0 / 60.0);

        let mut animating = false;
        for state in states.iter_mut().chain(program_line_states.iter_mut()) {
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

impl Render for ScoreTablePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.step_section_animations(window);
        let narrow = window.viewport_size().width < px(980.0);
        let report = self.report.clone();
        let error = self.error.clone();
        let active_tab = self.active_tab;
        let section_states = self.section_states.clone();
        let program_line_states = self.program_line_states.clone();

        div()
            .id("score-table-page")
            .w_full()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .font_family("Be Vietnam Pro")
            .text_color(rgb(theme_colors().text))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .id("score-table-refresh")
                            .flex_shrink_0()
                            .w(px(40.0))
                            .h(px(40.0))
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
                            .on_click(cx.listener(|this, _, _, cx| this.reload(cx)))
                            .child(lucide_icon(Icon::RotateCw, 18.0, 0xc5d7e3)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(4.0))
                    .p(px(4.0))
                    .rounded(px(10.0))
                    .bg(rgb(theme_colors().subtle))
                    .border_1()
                    .border_color(rgb(theme_colors().border))
                    .child(tab_button(
                        "tab-summary",
                        "Tổng kết theo kỳ",
                        Icon::ListChecks,
                        active_tab == ScoreTab::Summary,
                        cx.listener(|this, _, _, cx| this.select_tab(ScoreTab::Summary, cx)),
                    ))
                    .child(tab_button(
                        "tab-by-semester",
                        "Chi tiết môn học",
                        Icon::BookOpen,
                        active_tab == ScoreTab::BySemester,
                        cx.listener(|this, _, _, cx| this.select_tab(ScoreTab::BySemester, cx)),
                    ))
                    .child(tab_button(
                        "tab-by-ctdt",
                        "Theo CTĐT",
                        Icon::GraduationCap,
                        active_tab == ScoreTab::ByCtdt,
                        cx.listener(|this, _, _, cx| this.select_tab(ScoreTab::ByCtdt, cx)),
                    )),
            )
            .when(self.loading && report.is_none(), |this| {
                this.child(message_card("Đang tải bảng điểm..."))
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
                let program_line_states_snapshot = program_line_states.borrow().clone();
                let content = match active_tab {
                    ScoreTab::Summary => pinnable(
                        render_summary_tab(&report),
                        PortalWidgetType::ScoreTable,
                        "Bảng điểm / GPA",
                    )
                    .into_any_element(),
                    ScoreTab::BySemester => pinnable(
                        render_by_semester_tab(
                            narrow,
                            &report,
                            &states_snapshot,
                            section_states.clone(),
                        ),
                        PortalWidgetType::ScoreTable,
                        "Bảng điểm / GPA",
                    )
                    .into_any_element(),
                    ScoreTab::ByCtdt => pinnable(
                        render_by_ctdt_tab(
                            narrow,
                            &report,
                            &states_snapshot,
                            section_states.clone(),
                            &program_line_states_snapshot,
                            program_line_states.clone(),
                        ),
                        PortalWidgetType::CtdtProgress,
                        "Tiến độ CTĐT",
                    )
                    .into_any_element(),
                };
                this.child(content)
            })
    }
}

fn count_lazy_sections(tab: ScoreTab, report: &ScoreTableResponse) -> usize {
    match tab {
        ScoreTab::Summary => 0,
        ScoreTab::BySemester => report.by_semester.semester_groups.len(),
        ScoreTab::ByCtdt => report.by_ctdt.program_scores.len(),
    }
}

fn count_program_lines(report: &ScoreTableResponse) -> usize {
    report
        .by_ctdt
        .program_scores
        .iter()
        .map(|semester| semester.lines.len())
        .sum()
}

fn lucide_icon(icon: Icon, size: f32, color: u32) -> gpui::Svg {
    svg()
        .path(format!("lucide-icons/{}-active.svg", icon.name()))
        .w(px(size))
        .h(px(size))
        .text_color(rgb(color))
        .flex_shrink_0()
}

fn tab_button(
    id: &'static str,
    label: &'static str,
    icon: Icon,
    active: bool,
    on_click: impl Fn(&gpui::MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .px(px(14.0))
        .py(px(7.0))
        .rounded(px(7.0))
        .cursor_pointer()
        .flex()
        .items_center()
        .gap(px(8.0))
        .text_size(px(13.0))
        .font_weight(if active {
            gpui::FontWeight::SEMIBOLD
        } else {
            gpui::FontWeight::MEDIUM
        })
        .when(active, |this| {
            this.bg(rgba(crate::ui_config::surface_rgba(theme_colors().panel)))
                .text_color(rgb(theme_colors().text))
                .border_1()
                .border_color(rgb(theme_colors().border))
        })
        .when(!active, |this| {
            this.text_color(rgb(theme_colors().muted))
                .hover(|style| style.text_color(rgb(theme_colors().text)))
        })
        .on_mouse_down(MouseButton::Left, on_click)
        .child(lucide_icon(
            icon,
            15.0,
            if active { theme_colors().text } else { theme_colors().muted },
        ))
        .child(label)
        .into_any_element()
}

fn card_shell() -> gpui::Div {
    div()
        .w_full()
        .min_w(px(0.0))
        .bg(rgba(crate::ui_config::surface_rgba(theme_colors().panel)))
        .border_1()
        .border_color(rgb(theme_colors().border))
        .rounded(px(10.0))
}

fn message_card(message: &'static str) -> AnyElement {
    card_shell()
        .p(px(28.0))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(13.0))
        .text_color(rgb(theme_colors().muted))
        .child(message)
        .into_any_element()
}

fn render_summary_tab(report: &ScoreTableResponse) -> AnyElement {
    if report.term_summaries.is_empty() {
        return message_card("Chưa có dữ liệu tổng kết theo kỳ.");
    }

    div()
        .w_full()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(12.0))
        .children(report.term_summaries.iter().map(|term| {
            card_shell()
                .p(px(16.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(theme_colors().text))
                                .child(term.semester_label.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(rgb(theme_colors().muted))
                                .child(format!(
                                    "TC đăng ký: {} · TC tích lũy: {}",
                                    term.total_credit, term.accumulated_credit
                                )),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.0))
                        .text_size(px(13.0))
                        .child(format!("TBHK: {}", format_opt_f64(term.average_point)))
                        .child(format!(
                            "Tích lũy: {}",
                            format_opt_f64(term.gpa_accumulated)
                        )),
                )
        }))
        .into_any_element()
}

fn render_by_semester_tab(
    narrow: bool,
    report: &ScoreTableResponse,
    states_snapshot: &[SectionVisibilityState],
    section_states: Rc<RefCell<Vec<SectionVisibilityState>>>,
) -> AnyElement {
    let summary = &report.by_semester.summary;
    let groups = &report.by_semester.semester_groups;
    let group_count = groups.len();

    div()
        .w_full()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .grid()
                .grid_cols(if narrow { 2 } else { 4 })
                .gap(px(12.0))
                .child(summary_stat_card(
                    "TC đã học",
                    summary.total_credits_all.to_string(),
                    DANGER,
                ))
                .child(summary_stat_card(
                    "TC tích lũy",
                    summary.accumulated_credits.to_string(),
                    SUCCESS,
                ))
                .child(summary_stat_card(
                    "GPA toàn khóa",
                    format_opt_f64(summary.gpa_all),
                    DANGER,
                ))
                .child(summary_stat_card(
                    "GPA tích lũy",
                    format_opt_f64(summary.gpa_accumulated),
                    DANGER,
                )),
        )
        .when(groups.is_empty(), |this| {
            this.child(message_card("Chưa có dữ liệu môn học theo học kỳ."))
        })
        .when(!groups.is_empty(), |this| {
            this.child(
                div()
                    .w_full()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .on_children_prepainted(move |bounds, window, _cx| {
                        update_viewport_states(&bounds, 0, group_count, &section_states, window);
                    })
                    .children(groups.iter().enumerate().map(|(idx, group)| {
                        let state = states_snapshot.get(idx).cloned().unwrap_or_default();
                        render_lazy_semester_group(idx, group, &state)
                    })),
            )
        })
        .into_any_element()
}

fn summary_stat_card(label: &str, value: String, value_color: u32) -> AnyElement {
    card_shell()
        .p(px(16.0))
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .text_size(px(12.0))
                .text_color(rgb(theme_colors().muted))
                .child(label.to_owned()),
        )
        .child(
            div()
                .text_size(px(22.0))
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(rgb(value_color))
                .child(value),
        )
        .into_any_element()
}

fn render_lazy_semester_group(
    idx: usize,
    group: &SemesterGroup,
    state: &SectionVisibilityState,
) -> AnyElement {
    let should_mount = state.in_viewport || state.opacity > 0.01;
    if !should_mount {
        let estimated = 52.0 + 36.0 + (group.subjects.len() as f32 * 40.0) + 40.0;
        let height = state.measured_height.unwrap_or(estimated);
        return card_shell().h(px(height)).into_any_element();
    }

    card_shell()
        .id(SharedString::from(format!("semester-group-{idx}")))
        .opacity(state.opacity)
        .flex()
        .flex_col()
        .child(
            div()
                .px(px(16.0))
                .py(px(12.0))
                .border_b_1()
                .border_color(rgb(theme_colors().border))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(theme_colors().text))
                        .child(group.semester_label.clone()),
                )
                .when_some(group.average_point, |this, avg| {
                    this.child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(theme_colors().muted))
                            .child(format!("TBHK: {avg:.2}")),
                    )
                }),
        )
        .child(
            div()
                .w_full()
                .px(px(16.0))
                .py(px(10.0))
                .border_b_1()
                .border_color(rgb(theme_colors().border))
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_size(px(11.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(rgb(theme_colors().muted))
                .child(div().w(px(78.0)).flex_shrink_0().child("Mã môn"))
                .child(div().flex_1().min_w(px(0.0)).child("Tên môn học"))
                .child(div().w(px(40.0)).text_right().child("TC"))
                .child(div().w(px(48.0)).text_right().child("QT"))
                .child(div().w(px(48.0)).text_right().child("TH"))
                .child(div().w(px(48.0)).text_right().child("GK"))
                .child(div().w(px(48.0)).text_right().child("CK"))
                .child(div().w(px(64.0)).text_right().child("Điểm TB")),
        )
        .children(group.subjects.iter().map(render_semester_subject_row))
        .child(
            div()
                .px(px(16.0))
                .py(px(10.0))
                .text_size(px(11.0))
                .text_color(rgb(theme_colors().muted))
                .child("I — Hoãn thi   ·   M — Điểm miễn   ·   Môn có học lại hoặc cải thiện (không tính vào điểm trung bình chung)"),
        )
        .into_any_element()
}

fn render_semester_subject_row(subject: &SemesterSubject) -> AnyElement {
    let course_point_display = if subject.status_point.eq_ignore_ascii_case("exempt") {
        "M".to_owned()
    } else {
        subject
            .course_point
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or("—")
            .to_owned()
    };

    div()
        .w_full()
        .px(px(16.0))
        .py(px(10.0))
        .border_b_1()
        .border_color(rgb(theme_colors().border))
        .flex()
        .items_center()
        .gap(px(8.0))
        .text_size(px(12.0))
        .child(
            div()
                .w(px(78.0))
                .flex_shrink_0()
                .text_color(rgb(theme_colors().muted))
                .child(subject.subject_code.clone()),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(rgb(theme_colors().text))
                .child(subject.subject_name.clone()),
        )
        .child(
            div()
                .w(px(40.0))
                .text_right()
                .child(subject.number_of_credit.to_string()),
        )
        .child(
            div()
                .w(px(48.0))
                .text_right()
                .text_color(rgb(theme_colors().muted))
                .child(dash_if_empty(&subject.process_point)),
        )
        .child(
            div()
                .w(px(48.0))
                .text_right()
                .text_color(rgb(theme_colors().muted))
                .child(dash_if_empty(&subject.practice_point)),
        )
        .child(
            div()
                .w(px(48.0))
                .text_right()
                .text_color(rgb(theme_colors().text))
                .child(dash_if_empty(&subject.midterm_score)),
        )
        .child(
            div()
                .w(px(48.0))
                .text_right()
                .text_color(rgb(theme_colors().muted))
                .child(dash_if_empty(&subject.final_point)),
        )
        .child(
            div()
                .w(px(64.0))
                .text_right()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(theme_colors().text))
                .child(course_point_display),
        )
        .into_any_element()
}

fn render_by_ctdt_tab(
    narrow: bool,
    report: &ScoreTableResponse,
    states_snapshot: &[SectionVisibilityState],
    section_states: Rc<RefCell<Vec<SectionVisibilityState>>>,
    program_line_states_snapshot: &[SectionVisibilityState],
    program_line_states: Rc<RefCell<Vec<SectionVisibilityState>>>,
) -> AnyElement {
    let ctdt = &report.by_ctdt;
    let accumulated = report.by_semester.summary.accumulated_credits;
    let program_count = ctdt.program_scores.len();

    div()
        .w_full()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .grid()
                .grid_cols(if narrow { 1 } else { 2 })
                .gap(px(14.0))
                .child(render_credit_progress_card(accumulated, ctdt))
                .child(render_ctdt_statistics_card(ctdt)),
        )
        .when_some(ctdt.foreign_language.as_ref(), |this, fl| {
            this.child(render_foreign_language_card(fl))
        })
        .when(!ctdt.outside_program_subjects.is_empty(), |this| {
            this.child(render_outside_program_card(&ctdt.outside_program_subjects))
        })
        .when(!ctdt.program_scores.is_empty(), |this| {
            this.child(
                div()
                    .w_full()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .on_children_prepainted(move |bounds, window, _cx| {
                        update_viewport_states(&bounds, 0, program_count, &section_states, window);
                    })
                    .children(ctdt.program_scores.iter().enumerate().scan(
                        0usize,
                        |line_offset, (idx, sem)| {
                            let state = states_snapshot.get(idx).cloned().unwrap_or_default();
                            let current_offset = *line_offset;
                            *line_offset += sem.lines.len();
                            Some(render_lazy_program_semester(
                                idx,
                                sem,
                                &state,
                                current_offset,
                                program_line_states_snapshot,
                                program_line_states.clone(),
                            ))
                        },
                    )),
            )
        })
        .into_any_element()
}

fn render_credit_progress_card(accumulated: u32, ctdt: &ByCtdt) -> AnyElement {
    let total = ctdt.statistics.total_program_credit;
    let pct = if total > 0 {
        ((accumulated as f32 / total as f32) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    card_shell()
        .p(px(18.0))
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .text_size(px(14.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(theme_colors().text))
                .child("Tiến độ tín chỉ"),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(13.0))
                .child(
                    div()
                        .text_color(rgb(theme_colors().muted))
                        .child("TC tích lũy / TC tốt nghiệp (tạm tính)"),
                )
                .child(
                    div()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(theme_colors().text))
                        .child(format!("{accumulated} / {total}")),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(13.0))
                .child(
                    div()
                        .text_color(rgb(theme_colors().muted))
                        .child("Trong CTĐT / ngoài CTĐT"),
                )
                .child(
                    div()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(theme_colors().text))
                        .child(format!(
                            "{} / {}",
                            ctdt.statistics.credit_in_ctdt, ctdt.statistics.credit_outside
                        )),
                ),
        )
        .child(
            div()
                .w_full()
                .h(px(7.0))
                .rounded(px(999.0))
                .bg(rgb(theme_colors().track))
                .overflow_hidden()
                .child(
                    div()
                        .w(relative(pct / 100.0))
                        .h_full()
                        .rounded(px(999.0))
                        .bg(rgb(WARNING)),
                ),
        )
        .child(
            div()
                .w_full()
                .text_right()
                .text_size(px(11.0))
                .text_color(rgb(theme_colors().muted))
                .child(format!("{pct:.0}% hoàn thành (tạm tính)")),
        )
        .into_any_element()
}

fn render_ctdt_statistics_card(ctdt: &ByCtdt) -> AnyElement {
    let stats = &ctdt.statistics;
    card_shell()
        .p(px(18.0))
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .text_size(px(14.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(theme_colors().text))
                .child("Thống kê môn học"),
        )
        .child(
            div()
                .grid()
                .grid_cols(2)
                .gap(px(8.0))
                .child(mini_stat_pill("Đã qua", stats.passed.to_string(), SUCCESS))
                .child(mini_stat_pill(
                    "Đang học",
                    stats.in_progress.to_string(),
                    PRIMARY,
                ))
                .child(mini_stat_pill("Nợ môn", stats.retake.to_string(), DANGER))
                .child(mini_stat_pill(
                    "Chưa học",
                    stats.not_learned.to_string(),
                    theme_colors().text,
                ))
                .child(mini_stat_pill(
                    "Ngoài CTĐT",
                    stats.outside_program.to_string(),
                    0x60a5fa,
                ))
                .child(mini_stat_pill(
                    "TC tự chọn",
                    stats.elective_learned.to_string(),
                    0xc084fc,
                ))
                .child(mini_stat_pill(
                    "GPA (thang 10)",
                    format_opt_f64(stats.accumulated_gpa),
                    theme_colors().text,
                )),
        )
        .into_any_element()
}

fn mini_stat_pill(label: &str, value: String, value_color: u32) -> AnyElement {
    div()
        .px(px(10.0))
        .py(px(7.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(rgb(theme_colors().border))
        .bg(rgb(theme_colors().subtle))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(
            div()
                .text_size(px(12.0))
                .text_color(rgb(theme_colors().muted))
                .child(label.to_owned()),
        )
        .child(
            div()
                .text_size(px(12.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(value_color))
                .child(value),
        )
        .into_any_element()
}

fn render_foreign_language_card(fl: &ForeignLanguage) -> AnyElement {
    let (badge_text, badge_color) = if fl.passed {
        ("Đạt chuẩn đầu ra", SUCCESS)
    } else {
        ("Chưa đạt chuẩn đầu ra", WARNING)
    };

    card_shell()
        .p(px(18.0))
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .text_size(px(14.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(theme_colors().text))
                .child("Chuẩn đầu ra Ngoại ngữ"),
        )
        .child(
            div().flex().child(
                div()
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded(px(6.0))
                    .bg(rgba((badge_color << 8) | 0x22))
                    .text_size(px(11.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(badge_color))
                    .child(badge_text),
            ),
        )
        .children(fl.items.iter().map(|item| {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(12.0))
                .text_size(px(13.0))
                .child(
                    div()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(theme_colors().text))
                        .child(item.cert_type.clone()),
                )
                .child(
                    div()
                        .text_color(rgb(theme_colors().muted))
                        .child(format!("Điểm: {}", item.score)),
                )
                .when(!item.test_date.is_empty(), |this| {
                    this.child(
                        div()
                            .text_color(rgb(theme_colors().muted))
                            .child(format!("Ngày thi: {}", item.test_date)),
                    )
                })
                .when(item.output_standard, |this| {
                    this.child(
                        div()
                            .px(px(8.0))
                            .py(px(2.0))
                            .rounded(px(6.0))
                            .bg(rgba(0x22c55e22))
                            .text_size(px(11.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(SUCCESS))
                            .child("Đạt"),
                    )
                })
        }))
        .into_any_element()
}

fn render_outside_program_card(subjects: &[OutsideProgramSubject]) -> AnyElement {
    card_shell()
        .flex()
        .flex_col()
        .child(
            div()
                .px(px(16.0))
                .py(px(12.0))
                .border_b_1()
                .border_color(rgb(theme_colors().border))
                .text_size(px(14.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(theme_colors().text))
                .child(format!(
                    "Môn học nằm ngoài danh sách môn học chương trình đào tạo ({})",
                    subjects.len()
                )),
        )
        .child(
            div()
                .w_full()
                .px(px(16.0))
                .py(px(10.0))
                .border_b_1()
                .border_color(rgb(theme_colors().border))
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_size(px(11.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(rgb(theme_colors().muted))
                .child(div().w(px(78.0)).flex_shrink_0().child("Mã môn"))
                .child(div().flex_1().min_w(px(0.0)).child("Tên môn học"))
                .child(div().w(px(210.0)).child("Học kỳ"))
                .child(div().w(px(54.0)).text_right().child("Số TC"))
                .child(div().w(px(64.0)).text_right().child("Điểm HP")),
        )
        .children(subjects.iter().map(|subject| {
            div()
                .w_full()
                .px(px(16.0))
                .py(px(10.0))
                .border_b_1()
                .border_color(rgb(theme_colors().border))
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_size(px(12.0))
                .child(
                    div()
                        .w(px(78.0))
                        .flex_shrink_0()
                        .text_color(rgb(theme_colors().muted))
                        .child(subject.subject_code.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(rgb(theme_colors().text))
                        .child(subject.subject_name.clone()),
                )
                .child(
                    div()
                        .w(px(210.0))
                        .text_color(rgb(theme_colors().muted))
                        .child(subject.semester_label.clone()),
                )
                .child(
                    div()
                        .w(px(54.0))
                        .text_right()
                        .child(subject.credit.to_string()),
                )
                .child(
                    div()
                        .w(px(64.0))
                        .text_right()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(theme_colors().text))
                        .child(
                            subject
                                .course_point
                                .as_deref()
                                .unwrap_or("—")
                                .to_owned(),
                        ),
                )
        }))
        .child(
            div()
                .px(px(16.0))
                .py(px(10.0))
                .text_size(px(11.0))
                .text_color(rgb(theme_colors().muted))
                .child("Tùy theo chương trình đào tạo, sinh viên có thể lựa chọn các học phần này để tính vào tín chỉ tự do hoặc trường hợp khác nếu có."),
        )
        .into_any_element()
}

fn render_lazy_program_semester(
    idx: usize,
    sem: &ProgramSemester,
    state: &SectionVisibilityState,
    line_state_offset: usize,
    line_states_snapshot: &[SectionVisibilityState],
    line_states: Rc<RefCell<Vec<SectionVisibilityState>>>,
) -> AnyElement {
    let should_mount = state.in_viewport || state.opacity > 0.01;
    if !should_mount {
        let estimated = 46.0 + 36.0 + (sem.lines.len() as f32 * 40.0);
        let height = state.measured_height.unwrap_or(estimated);
        return card_shell().h(px(height)).into_any_element();
    }

    card_shell()
        .id(SharedString::from(format!("program-semester-{idx}")))
        .opacity(state.opacity)
        .flex()
        .flex_col()
        .child(
            div()
                .px(px(16.0))
                .py(px(12.0))
                .border_b_1()
                .border_color(rgb(theme_colors().border))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(theme_colors().text))
                        .child(format!("{} (CTĐT)", sem.semester_label)),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(rgb(theme_colors().muted))
                        .child(format!("TC: {}", sem.total_credit)),
                ),
        )
        .child(
            div()
                .w_full()
                .px(px(16.0))
                .py(px(10.0))
                .border_b_1()
                .border_color(rgb(theme_colors().border))
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_size(px(11.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(rgb(theme_colors().muted))
                .child(div().w(px(78.0)).flex_shrink_0().child("Mã môn"))
                .child(div().flex_1().min_w(px(0.0)).child("Tên môn học"))
                .child(div().w(px(40.0)).text_right().child("TC"))
                .child(div().w(px(84.0)).text_center().child("Loại"))
                .child(div().w(px(64.0)).text_right().child("Điểm HP"))
                .child(div().w(px(86.0)).text_center().child("Tình trạng")),
        )
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .on_children_prepainted({
                    let line_count = sem.lines.len();
                    move |bounds, window, _cx| {
                        update_viewport_states(
                            &bounds,
                            line_state_offset,
                            line_count,
                            &line_states,
                            window,
                        );
                    }
                })
                .children(sem.lines.iter().enumerate().map(|(line_idx, line)| {
                    let state = line_states_snapshot
                        .get(line_state_offset + line_idx)
                        .cloned()
                        .unwrap_or_default();
                    render_lazy_program_line(line, &state)
                })),
        )
        .into_any_element()
}

fn render_lazy_program_line(line: &ProgramLine, state: &SectionVisibilityState) -> AnyElement {
    if !state.in_viewport && state.opacity <= 0.01 {
        return div()
            .w_full()
            .h(px(state.measured_height.unwrap_or(40.0)))
            .border_b_1()
            .border_color(rgb(theme_colors().border))
            .opacity(0.0)
            .into_any_element();
    }

    let (status_label, status_color) = match line.status.as_str() {
        "in_progress" => ("Đang học", PRIMARY),
        "passed" => ("Đã qua", SUCCESS),
        "retake" => ("Học lại", DANGER),
        _ => ("Chưa học", theme_colors().muted),
    };
    let kind_label = if line.subject_required {
        "Bắt buộc"
    } else {
        "Tự chọn"
    };

    div()
        .w_full()
        .px(px(16.0))
        .py(px(10.0))
        .border_b_1()
        .border_color(rgb(theme_colors().border))
        .flex()
        .items_center()
        .gap(px(8.0))
        .text_size(px(12.0))
        .opacity(state.opacity)
        .child(
            div()
                .w(px(78.0))
                .flex_shrink_0()
                .text_color(rgb(theme_colors().muted))
                .child(line.subject_code.clone()),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(rgb(theme_colors().text))
                .child(line.subject_name.clone()),
        )
        .child(
            div()
                .w(px(40.0))
                .text_right()
                .child(line.credit.to_string()),
        )
        .child(
            div().w(px(84.0)).flex().justify_center().child(
                div()
                    .px(px(8.0))
                    .py(px(2.0))
                    .rounded(px(5.0))
                    .border_1()
                    .border_color(rgb(theme_colors().border))
                    .bg(rgb(theme_colors().subtle))
                    .text_size(px(11.0))
                    .text_color(rgb(theme_colors().text))
                    .child(kind_label),
            ),
        )
        .child(
            div()
                .w(px(64.0))
                .text_right()
                .text_color(rgb(theme_colors().text))
                .child(line.course_point.as_deref().unwrap_or("—").to_owned()),
        )
        .child(
            div().w(px(86.0)).flex().justify_center().child(
                div()
                    .px(px(8.0))
                    .py(px(2.0))
                    .rounded(px(5.0))
                    .border_1()
                    .border_color(rgb(theme_colors().border))
                    .bg(rgba((status_color << 8) | 0x1a))
                    .text_size(px(11.0))
                    .text_color(rgb(status_color))
                    .child(status_label),
            ),
        )
        .into_any_element()
}

fn update_viewport_states(
    bounds: &[gpui::Bounds<gpui::Pixels>],
    state_offset: usize,
    count: usize,
    section_states: &Rc<RefCell<Vec<SectionVisibilityState>>>,
    window: &mut Window,
) {
    let viewport_height = f32::from(window.viewport_size().height);
    let mut states = section_states.borrow_mut();
    let mut needs_frame = false;

    for (idx, bound) in bounds.iter().take(count).enumerate() {
        let Some(state) = states.get_mut(state_offset + idx) else {
            continue;
        };
        let top = f32::from(bound.origin.y);
        let bottom = f32::from(bound.bottom());
        let height = f32::from(bound.size.height);

        let in_viewport =
            bottom >= -VIEWPORT_OVERSCAN_PX && top <= viewport_height + VIEWPORT_OVERSCAN_PX;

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
}

fn dash_if_empty(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        "—".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn format_opt_f64(value: Option<f64>) -> String {
    value
        .map(|v| format!("{v:.2}"))
        .unwrap_or_else(|| "—".to_owned())
}
