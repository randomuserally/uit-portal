use anyhow::anyhow;
use chrono::{Datelike, Local, NaiveDate, NaiveDateTime, NaiveTime};
use gpui::{
    AnyElement, BoxShadow, Context, IntoElement, MouseButton, Render, SharedString, Window,
    deferred, div, point, prelude::*, px, rgb, rgba, svg,
};
use lucide_static_svg::Icon;

use crate::api::{
    auth,
    exam_schedule::{self as exam_api, ExamFilter, ExamScheduleItem},
};
use crate::pin_menu::pinnable;
use crate::ui_config::{PortalWidgetType, surface_rgba};

const PANEL: u32 = 0x0f1420;
const BORDER: u32 = 0x1e293b;
const MUTED: u32 = 0x94a3b8;
const INPUT_BG: u32 = 0x0b1220;
const SUBTLE_ROW: u32 = 0x162033;
const PRIMARY: u32 = 0x3b82f6;
const PRIMARY_HOVER: u32 = 0x2563eb;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExamDropdown {
    Semester,
    AcademicYear,
    Examination,
}

pub struct ExamSchedulePage {
    items: Option<Vec<ExamScheduleItem>>,
    loading: bool,
    error: Option<String>,
    request_id: u64,
    semester_id: u8,
    academic_year_start: i32,
    exam_filter: ExamFilter,
    open_dropdown: Option<ExamDropdown>,
}

impl ExamSchedulePage {
    pub fn new(_: &mut Context<Self>) -> Self {
        let now = Local::now();
        let academic_year_start = if now.month() >= 8 {
            now.year()
        } else {
            now.year() - 1
        };

        Self {
            items: None,
            loading: false,
            error: None,
            request_id: 0,
            semester_id: 1,
            academic_year_start,
            exam_filter: ExamFilter::All,
            open_dropdown: None,
        }
    }

    pub fn is_loading(&self) -> bool {
        self.loading
    }

    pub fn load_if_empty(&mut self, cx: &mut Context<Self>) {
        if self.items.is_none() && !self.loading {
            self.load(cx);
        }
    }

    pub fn load(&mut self, cx: &mut Context<Self>) {
        self.open_dropdown = None;
        self.loading = true;
        self.error = None;
        self.request_id = self.request_id.wrapping_add(1);
        let request_id = self.request_id;
        let academic_year_start = self.academic_year_start;
        let semester_id = self.semester_id;
        let exam_filter = self.exam_filter;
        cx.notify();

        let receiver = auth::run_on_tokio(exam_api::fetch_exam_schedule(
            academic_year_start,
            semester_id,
            exam_filter,
        ));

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
                    Ok(items) => {
                        this.items = Some(items);
                        this.error = None;
                    }
                    Err(error) => {
                        this.error = Some(format!("{error:#}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.request_id = self.request_id.wrapping_add(1);
        self.items = None;
        self.loading = false;
        self.error = None;
        self.open_dropdown = None;
        cx.notify();
    }

    fn toggle_dropdown(&mut self, dropdown: ExamDropdown, cx: &mut Context<Self>) {
        self.open_dropdown = if self.open_dropdown == Some(dropdown) {
            None
        } else {
            Some(dropdown)
        };
        cx.notify();
    }

    fn close_dropdown(&mut self, cx: &mut Context<Self>) {
        if self.open_dropdown.take().is_some() {
            cx.notify();
        }
    }

    fn select_semester(&mut self, semester_id: u8, cx: &mut Context<Self>) {
        self.semester_id = semester_id;
        self.open_dropdown = None;
        cx.notify();
    }

    fn select_year(&mut self, year: i32, cx: &mut Context<Self>) {
        self.academic_year_start = year;
        self.open_dropdown = None;
        cx.notify();
    }

    fn select_exam_filter(&mut self, filter: ExamFilter, cx: &mut Context<Self>) {
        self.exam_filter = filter;
        self.open_dropdown = None;
        cx.notify();
    }

    fn year_options(&self) -> Vec<i32> {
        let now_year = Local::now().year();
        let top_year = (now_year + 1).max(2027).max(self.academic_year_start);
        let bottom_year = 2022.min(self.academic_year_start);
        (bottom_year..=top_year).rev().collect()
    }

    fn render_filter_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let semester_label = semester_display(self.semester_id);
        let year_label = format!(
            "{}–{}",
            self.academic_year_start,
            self.academic_year_start + 1
        );
        let exam_label = self.exam_filter.label();

        let semester_menu = (self.open_dropdown == Some(ExamDropdown::Semester)).then(|| {
            dropdown_menu(
                "exam-semester-menu",
                vec![
                    (1u8, "Học kỳ 1"),
                    (2u8, "Học kỳ 2"),
                    (3u8, "Học kỳ 3 (Hè)"),
                ]
                .into_iter()
                .map(|(id, label)| {
                    dropdown_option(
                        format!("exam-semester-opt-{id}"),
                        label.to_owned(),
                        self.semester_id == id,
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.select_semester(id, cx);
                        }),
                    )
                })
                .collect(),
                cx,
            )
        });

        let year_options = self.year_options();
        let year_menu = (self.open_dropdown == Some(ExamDropdown::AcademicYear)).then(|| {
            dropdown_menu(
                "exam-year-menu",
                year_options
                    .into_iter()
                    .map(|year| {
                        dropdown_option(
                            format!("exam-year-opt-{year}"),
                            format!("{year}–{}", year + 1),
                            self.academic_year_start == year,
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.select_year(year, cx);
                            }),
                        )
                    })
                    .collect(),
                cx,
            )
        });

        let exam_menu = (self.open_dropdown == Some(ExamDropdown::Examination)).then(|| {
            dropdown_menu(
                "exam-type-menu",
                [ExamFilter::All, ExamFilter::Midterm, ExamFilter::FinalTerm]
                    .into_iter()
                    .map(|filter| {
                        dropdown_option(
                            format!("exam-type-opt-{filter:?}"),
                            filter.label().to_owned(),
                            self.exam_filter == filter,
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.select_exam_filter(filter, cx);
                            }),
                        )
                    })
                    .collect(),
                cx,
            )
        });

        card_shell()
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(lucide_icon(Icon::Funnel, 15.0, MUTED))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(rgb(MUTED))
                            .child("Bộ lọc"),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .items_end()
                    .gap(px(14.0))
                    .child(dropdown_field(
                        "exam-semester-select",
                        "Học kỳ",
                        semester_label,
                        170.0,
                        self.open_dropdown == Some(ExamDropdown::Semester),
                        semester_menu,
                        cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.toggle_dropdown(ExamDropdown::Semester, cx);
                        }),
                    ))
                    .child(dropdown_field(
                        "exam-year-select",
                        "Năm học",
                        year_label,
                        185.0,
                        self.open_dropdown == Some(ExamDropdown::AcademicYear),
                        year_menu,
                        cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.toggle_dropdown(ExamDropdown::AcademicYear, cx);
                        }),
                    ))
                    .child(dropdown_field(
                        "exam-type-select",
                        "Kỳ thi",
                        exam_label.to_owned(),
                        155.0,
                        self.open_dropdown == Some(ExamDropdown::Examination),
                        exam_menu,
                        cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.toggle_dropdown(ExamDropdown::Examination, cx);
                        }),
                    ))
                    .child(
                        div()
                            .id("apply-exam-filters")
                            .h(px(38.0))
                            .px(px(16.0))
                            .rounded(px(7.0))
                            .bg(rgb(PRIMARY))
                            .hover(|style| style.bg(rgb(PRIMARY_HOVER)))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(13.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(rgb(0xffffff))
                            .when(self.loading, |this| this.opacity(0.65))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.load(cx);
                                }),
                            )
                            .child("Áp dụng"),
                    ),
            )
            .into_any_element()
    }
}

impl Render for ExamSchedulePage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Local::now().naive_local();

        let mut page = div()
            .id("exam-schedule-page")
            .w_full()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap(px(14.0))
            .font_family("Be Vietnam Pro")
            .text_color(rgb(0xe4f0f4))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.close_dropdown(cx);
                }),
            )
            .child(self.render_filter_card(cx));

        if self.loading && self.items.is_none() {
            page = page.child(message_card("Đang tải lịch thi..."));
        }

        if let Some(error) = self.error.clone() {
            page = page.child(
                div()
                    .w_full()
                    .p(px(14.0))
                    .bg(rgb(0x351e27))
                    .border_1()
                    .border_color(rgb(0x75333d))
                    .rounded(px(8.0))
                    .text_size(px(13.0))
                    .text_color(rgb(0xffd5d9))
                    .child(error),
            );
        }

        if let Some(items) = self.items.as_ref() {
            page = page
                .child(render_summary_row(items, now))
                .child(
                    div()
                        .when(self.loading, |this| this.opacity(0.55))
                        .child(pinnable(
                            render_exam_table(items, now),
                            PortalWidgetType::ExamSchedule,
                            "Lịch thi",
                        )),
                );
        }

        page
    }
}

fn render_summary_row(items: &[ExamScheduleItem], now: NaiveDateTime) -> AnyElement {
    let total = items.len();
    let midterm_count = items
        .iter()
        .filter(|item| item.examination.eq_ignore_ascii_case("midterm"))
        .count();
    let final_count = items
        .iter()
        .filter(|item| item.examination.eq_ignore_ascii_case("final_term"))
        .count();
    let upcoming_count = items.iter().filter(|item| is_upcoming(item, now)).count();

    div()
        .w_full()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.0))
        .text_size(px(13.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .text_color(rgb(MUTED))
                .child("Tổng")
                .child(
                    div()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(rgb(0xffffff))
                        .child(total.to_string()),
                )
                .child("môn thi"),
        )
        .when(midterm_count > 0, |this| {
            this.child(summary_badge(
                format!("{midterm_count} giữa kỳ"),
                0xdbeafe,
                0x1e40af,
            ))
        })
        .when(final_count > 0, |this| {
            this.child(summary_badge(
                format!("{final_count} cuối kỳ"),
                0xf3e8ff,
                0x6b21a8,
            ))
        })
        .when(upcoming_count > 0, |this| {
            this.child(summary_badge(
                format!("{upcoming_count} sắp tới"),
                0x059669,
                0xffffff,
            ))
        })
        .into_any_element()
}

fn render_exam_table(items: &[ExamScheduleItem], now: NaiveDateTime) -> AnyElement {
    if items.is_empty() {
        return message_card("Không có lịch thi cho học kỳ này.");
    }

    card_shell()
        .overflow_hidden()
        .child(
            div()
                .id("exam-schedule-table-scroll")
                .w_full()
                .min_w(px(0.0))
                .overflow_x_scroll()
                .child(
                    div()
                        .w_full()
                        .min_w(px(960.0))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .px(px(12.0))
                                .py(px(10.0))
                                .bg(rgba(0x16203388))
                                .border_b_1()
                                .border_color(rgb(BORDER))
                                .text_size(px(12.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(rgb(MUTED))
                                .child(div().w(px(88.0)).flex_shrink_0().text_center().child("STT Trong DS Thi"))
                                .child(div().flex_1().min_w(px(210.0)).child("Lớp / Môn học"))
                                .child(div().w(px(140.0)).flex_shrink_0().child("Ngày thi"))
                                .child(div().w(px(110.0)).flex_shrink_0().child("Ca thi"))
                                .child(div().w(px(76.0)).flex_shrink_0().child("Phòng"))
                                .child(div().w(px(96.0)).flex_shrink_0().text_center().child("Kỳ thi"))
                                .child(div().w(px(116.0)).flex_shrink_0().child("Hình thức"))
                                .child(div().w(px(64.0)).flex_shrink_0().text_center().child("Nhóm"))
                                .child(div().w(px(110.0)).flex_shrink_0().child("Ghi chú"))
                                .child(div().w(px(96.0)).flex_shrink_0().text_center().child("Trạng thái")),
                        )
                        .children(
                            items
                                .iter()
                                .enumerate()
                                .map(|(index, item)| render_exam_row(index, item, now)),
                        ),
                ),
        )
        .into_any_element()
}

fn render_exam_row(index: usize, item: &ExamScheduleItem, now: NaiveDateTime) -> AnyElement {
    let class_code = if !item.section_class_code.trim().is_empty() {
        item.section_class_code.trim().to_owned()
    } else if !item.section_class_id.trim().is_empty() {
        item.section_class_id.trim().to_owned()
    } else {
        item.subject_code.trim().to_owned()
    };
    let subject_name = normalize_spaces(&item.subject_name);
    let date_text = match (item.weekday.trim(), item.date.trim()) {
        ("", date) if date.is_empty() => "—".to_owned(),
        ("", date) => date.to_owned(),
        (weekday, "") => weekday.to_owned(),
        (weekday, date) => format!("{weekday}, {date}"),
    };
    let shift_text = shift_display(item.shift.as_deref());
    let time_range = match (item.start_time.trim(), item.end_time.trim()) {
        ("", "") => String::new(),
        (start, "") => start.to_owned(),
        ("", end) => end.to_owned(),
        (start, end) => format!("{start} – {end}"),
    };
    let room_text = dash_if_empty(&item.room);
    let (exam_label, exam_bg, exam_fg) = examination_badge(&item.examination);
    let format_text = format_display(&item.format);
    let group_text = item
        .group
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("—")
        .to_owned();
    let note_text = dash_if_empty(&item.note);
    let upcoming = is_upcoming(item, now);

    div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(12.0))
        .py(px(10.0))
        .when(index > 0, |this| this.border_t_1().border_color(rgb(BORDER)))
        .when(index % 2 == 1, |this| this.bg(rgba((SUBTLE_ROW << 8) | 0x44)))
        .hover(|style| style.bg(rgba(0x1e293b66)))
        .text_size(px(13.0))
        .child(
            div()
                .w(px(88.0))
                .flex_shrink_0()
                .text_center()
                .text_color(rgb(MUTED))
                .child(
                    item.stt
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or("—")
                        .to_owned(),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(210.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(rgb(MUTED))
                        .child(if class_code.is_empty() {
                            "—".to_owned()
                        } else {
                            class_code
                        }),
                )
                .child(
                    div()
                        .text_size(px(13.5))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(rgb(0xffffff))
                        .child(if subject_name.is_empty() {
                            "—".to_owned()
                        } else {
                            subject_name
                        }),
                ),
        )
        .child(
            div()
                .w(px(140.0))
                .flex_shrink_0()
                .text_color(rgb(0xe2e8f0))
                .child(date_text),
        )
        .child(
            div()
                .w(px(110.0))
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap(px(1.0))
                .child(
                    div()
                        .text_size(px(12.5))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(rgb(0xffffff))
                        .child(shift_text),
                )
                .when(!time_range.is_empty(), |this| {
                    this.child(
                        div()
                            .text_size(px(11.5))
                            .text_color(rgb(MUTED))
                            .child(time_range),
                    )
                }),
        )
        .child(
            div()
                .w(px(76.0))
                .flex_shrink_0()
                .text_size(px(12.5))
                .text_color(rgb(0xe2e8f0))
                .child(room_text),
        )
        .child(
            div()
                .w(px(96.0))
                .flex_shrink_0()
                .flex()
                .justify_center()
                .child(pill_badge(exam_label, exam_bg, exam_fg)),
        )
        .child(
            div()
                .w(px(116.0))
                .flex_shrink_0()
                .flex()
                .child(outline_badge(format_text)),
        )
        .child(
            div()
                .w(px(64.0))
                .flex_shrink_0()
                .text_center()
                .text_size(px(12.0))
                .text_color(rgb(MUTED))
                .child(group_text),
        )
        .child(
            div()
                .w(px(110.0))
                .flex_shrink_0()
                .text_size(px(12.0))
                .text_color(rgb(MUTED))
                .child(note_text),
        )
        .child(
            div()
                .w(px(96.0))
                .flex_shrink_0()
                .flex()
                .justify_center()
                .child(if upcoming {
                    pill_badge("Sắp tới".to_owned(), 0x059669, 0xffffff)
                } else {
                    pill_badge("Đã thi".to_owned(), 0x1e293b, MUTED)
                }),
        )
        .into_any_element()
}

fn dropdown_field(
    id: &'static str,
    label: &'static str,
    value: String,
    width: f32,
    is_open: bool,
    menu: Option<AnyElement>,
    on_toggle: impl Fn(&gpui::MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .w(px(width))
        .flex()
        .flex_col()
        .gap(px(5.0))
        .child(
            div()
                .text_size(px(11.5))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(rgb(MUTED))
                .child(label),
        )
        .child(
            div()
                .relative()
                .w_full()
                .child(
                    div()
                        .id(id)
                        .w_full()
                        .h(px(38.0))
                        .px(px(11.0))
                        .rounded(px(7.0))
                        .bg(rgb(INPUT_BG))
                        .border_1()
                        .border_color(rgb(if is_open { PRIMARY } else { BORDER }))
                        .cursor_pointer()
                        .hover(|style| style.border_color(rgb(0x334155)))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .on_mouse_down(MouseButton::Left, on_toggle)
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(px(13.0))
                                .text_color(rgb(0xf8fafc))
                                .child(value),
                        )
                        .child(lucide_icon(Icon::ChevronDown, 14.0, MUTED)),
                )
                .when_some(menu, |this, menu| {
                    this.child(deferred(menu).with_priority(20))
                }),
        )
        .into_any_element()
}

fn dropdown_menu(
    id: &'static str,
    options: Vec<AnyElement>,
    cx: &mut Context<ExamSchedulePage>,
) -> AnyElement {
    div()
        .id(id)
        .occlude()
        .absolute()
        .top(px(42.0))
        .left_0()
        .w_full()
        .max_h(px(220.0))
        .overflow_y_scroll()
        .p(px(4.0))
        .rounded(px(8.0))
        .bg(rgb(PANEL))
        .border_1()
        .border_color(rgb(BORDER))
        .shadow(vec![BoxShadow {
            color: rgba(0x00000088).into(),
            offset: point(px(0.0), px(8.0)),
            blur_radius: px(20.0),
            spread_radius: px(0.0),
        }])
        .flex()
        .flex_col()
        .gap(px(2.0))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|_, _, _, cx| {
                cx.stop_propagation();
            }),
        )
        .children(options)
        .into_any_element()
}

fn dropdown_option(
    id: String,
    label: String,
    selected: bool,
    on_select: impl Fn(&gpui::MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .id(SharedString::from(id))
        .px(px(10.0))
        .py(px(7.0))
        .rounded(px(6.0))
        .cursor_pointer()
        .when(selected, |this| {
            this.bg(rgba((PRIMARY << 8) | 0x2a))
                .text_color(rgb(0x93c5fd))
                .font_weight(gpui::FontWeight::SEMIBOLD)
        })
        .when(!selected, |this| {
            this.text_color(rgb(0xe2e8f0))
                .hover(|style| style.bg(rgb(SUBTLE_ROW)))
        })
        .text_size(px(12.5))
        .on_mouse_down(MouseButton::Left, on_select)
        .child(label)
        .into_any_element()
}

fn card_shell() -> gpui::Div {
    div()
        .w_full()
        .min_w(px(0.0))
        .bg(rgba(surface_rgba(PANEL)))
        .border_1()
        .border_color(rgb(BORDER))
        .rounded(px(10.0))
}

fn message_card(message: &str) -> AnyElement {
    card_shell()
        .p(px(28.0))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(13.0))
        .text_color(rgb(MUTED))
        .child(message.to_owned())
        .into_any_element()
}

fn summary_badge(label: String, bg_hex: u32, fg_hex: u32) -> AnyElement {
    pill_badge(label, bg_hex, fg_hex)
}

fn pill_badge(label: String, bg_hex: u32, fg_hex: u32) -> AnyElement {
    div()
        .px(px(8.0))
        .py(px(3.0))
        .rounded(px(6.0))
        .bg(rgb(bg_hex))
        .text_size(px(11.5))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(rgb(fg_hex))
        .whitespace_nowrap()
        .child(label)
        .into_any_element()
}

fn outline_badge(label: String) -> AnyElement {
    div()
        .px(px(8.0))
        .py(px(3.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(rgb(BORDER))
        .text_size(px(11.5))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(rgb(0xe2e8f0))
        .whitespace_nowrap()
        .child(label)
        .into_any_element()
}

fn lucide_icon(icon: Icon, size: f32, color: u32) -> gpui::Svg {
    svg()
        .path(format!("lucide-icons/{}-themed.svg", icon.name()))
        .w(px(size))
        .h(px(size))
        .text_color(rgb(color))
        .flex_shrink_0()
}

fn semester_display(semester_id: u8) -> String {
    match semester_id {
        1 => "Học kỳ 1".to_owned(),
        2 => "Học kỳ 2".to_owned(),
        _ => "Học kỳ 3 (Hè)".to_owned(),
    }
}

fn examination_badge(raw: &str) -> (String, u32, u32) {
    match raw.trim().to_ascii_lowercase().as_str() {
        "midterm" => ("Giữa kỳ".to_owned(), 0xdbeafe, 0x1e40af),
        "final_term" => ("Cuối kỳ".to_owned(), 0xf3e8ff, 0x6b21a8),
        "" => ("—".to_owned(), 0x1e293b, MUTED),
        other => (other.to_owned(), 0x1e293b, 0xe2e8f0),
    }
}

fn format_display(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "essay" => "Tự luận".to_owned(),
        "multiple_choice" | "mcq" | "quiz" => "Trắc nghiệm".to_owned(),
        "practice" | "practical" | "lab" => "Thực hành".to_owned(),
        "oral" | "interview" => "Vấn đáp".to_owned(),
        "project" | "assignment" => "Đồ án".to_owned(),
        "mixed" | "essay_and_mcq" => "Tự luận + Trắc nghiệm".to_owned(),
        "" => "—".to_owned(),
        _ => raw.trim().to_owned(),
    }
}

fn shift_display(shift: Option<&str>) -> String {
    let Some(s) = shift.map(str::trim).filter(|s| !s.is_empty()) else {
        return "—".to_owned();
    };
    if s.to_ascii_lowercase().starts_with("ca ") {
        s.to_owned()
    } else {
        format!("Ca {s}")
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

fn normalize_spaces(value: &str) -> String {
    value
        .replace('\u{00a0}', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_upcoming(item: &ExamScheduleItem, now: NaiveDateTime) -> bool {
    let Ok(date) = NaiveDate::parse_from_str(item.date.trim(), "%d/%m/%Y") else {
        return false;
    };
    let time_opt = NaiveTime::parse_from_str(item.end_time.trim(), "%H:%M")
        .or_else(|_| NaiveTime::parse_from_str(item.start_time.trim(), "%H:%M"))
        .ok();
    match time_opt {
        Some(time) => date.and_time(time) >= now,
        None => date >= now.date(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn determines_upcoming_vs_completed_exam_status() {
        let now = NaiveDate::from_ymd_opt(2026, 12, 18)
            .unwrap()
            .and_hms_opt(9, 13, 0)
            .unwrap();

        let past_exam = ExamScheduleItem {
            date: "02/11/2026".to_owned(),
            start_time: "09:30".to_owned(),
            end_time: "11:30".to_owned(),
            ..Default::default()
        };
        let future_exam = ExamScheduleItem {
            date: "13/01/2027".to_owned(),
            start_time: "09:30".to_owned(),
            end_time: "11:30".to_owned(),
            ..Default::default()
        };

        assert!(!is_upcoming(&past_exam, now));
        assert!(is_upcoming(&future_exam, now));
    }

    #[test]
    fn normalizes_nbsp_and_formats_labels() {
        assert_eq!(
            normalize_spaces("Giới\u{00a0}thiệu\u{00a0}ngành"),
            "Giới thiệu ngành"
        );
        assert_eq!(format_display("essay"), "Tự luận");
        assert_eq!(shift_display(Some("2")), "Ca 2");
        assert_eq!(examination_badge("midterm").0, "Giữa kỳ");
        assert_eq!(examination_badge("final_term").0, "Cuối kỳ");
    }
}
