use chrono::{Datelike, Duration, Local, NaiveDate, NaiveTime, Timelike};
use gpui::{
    Context, IntoElement, MouseButton, Render, ScrollHandle, SharedString, Window, div, prelude::*,
    px, rgb, rgba,
};

use crate::api::timetable::{ClassKind, ClassMeeting, RegisteredCourse, Timetable};
use crate::api::{auth, timetable as timetable_api};
use crate::pin_menu::pinnable;
use crate::ui_config::{PortalWidgetType, theme_colors};

const ROW_HEIGHT: f32 = 48.0;
const TIME_COLUMN_WIDTH: f32 = 80.0;
const DAY_COLUMN_WIDTH: f32 = 104.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Courses,
    Week,
}

#[derive(Clone, Copy)]
enum Filter {
    Semester,
    AcademicYear,
}

pub struct TimetablePage {
    timetable: Option<Timetable>,
    current_week_timetable: Option<Timetable>,
    courses: Vec<RegisteredCourse>,
    loading: bool,
    error: Option<String>,
    view: View,
    semester_id: u8,
    academic_year_start: i32,
    week_start: chrono::NaiveDate,
    scroll: ScrollHandle,
}

#[derive(Clone, Debug)]
pub struct TodayLesson {
    pub start_time: String,
    pub end_time: String,
    pub period_range: String,
    pub class_type: Option<String>,
    pub subject_name: String,
    pub class_code: String,
    pub room: String,
    pub instructor: String,
    pub status: LessonStatus,
}

#[derive(Clone, Debug)]
pub struct TodayTimetableSummary {
    pub date_label: String,
    pub loaded: bool,
    pub loading: bool,
    pub error: Option<String>,
    pub lessons: Vec<TodayLesson>,
}

impl TimetablePage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let now = Local::now();
        cx.spawn(async move |this, cx| {
            loop {
                let seconds_until_next_minute = 60 - Local::now().second();
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(u64::from(
                        seconds_until_next_minute,
                    )))
                    .await;

                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            timetable: None,
            current_week_timetable: None,
            courses: Vec::new(),
            loading: false,
            error: None,
            view: View::Week,
            semester_id: 1,
            academic_year_start: if now.month() >= 8 {
                now.year()
            } else {
                now.year() - 1
            },
            week_start: timetable_api::current_week_start(),
            scroll: ScrollHandle::new(),
        }
    }

    pub fn is_loading(&self) -> bool {
        self.loading
    }

    pub fn load_if_empty(&mut self, cx: &mut Context<Self>) {
        if self.current_week_timetable.is_none() && !self.loading {
            self.load(cx);
        }
    }

    pub fn today_summary(&self) -> TodayTimetableSummary {
        let now = Local::now();
        let today = now.date_naive();
        let day_index = today.weekday().num_days_from_monday() as usize;
        let date_label = format!(
            "{} · {}",
            weekday_label(day_index),
            today.format("%d/%m/%Y")
        );
        let current_week = timetable_api::current_week_start();

        let source_timetable = self
            .current_week_timetable
            .as_ref()
            .filter(|tt| tt.week_start == current_week)
            .or_else(|| {
                self.timetable
                    .as_ref()
                    .filter(|tt| tt.week_start == current_week)
            });

        let Some(timetable) = source_timetable else {
            return TodayTimetableSummary {
                date_label,
                loaded: false,
                loading: self.loading,
                error: self.error.clone(),
                lessons: Vec::new(),
            };
        };

        let now_time = now.time();
        let mut day_classes: Vec<&ClassMeeting> = timetable
            .classes
            .iter()
            .filter(|class| class.day == day_index)
            .collect();
        day_classes.sort_by_key(|class| class.start_period);

        let lessons = day_classes
            .into_iter()
            .filter_map(|class| {
                let (start, end) = lesson_times(class, &timetable.periods)?;
                let status = lesson_status(class, &timetable.periods, now_time)?;
                let (period_range, class_type) = match class.period_text.split_once(" · ") {
                    Some((period, kind)) => (period.to_owned(), Some(kind.to_owned())),
                    None => (class.period_text.clone(), None),
                };
                Some(TodayLesson {
                    start_time: start.format("%H:%M").to_string(),
                    end_time: end.format("%H:%M").to_string(),
                    period_range,
                    class_type,
                    subject_name: class.name.clone(),
                    class_code: class.code.clone(),
                    room: class.room.clone(),
                    instructor: class.instructor.clone(),
                    status,
                })
            })
            .collect();

        TodayTimetableSummary {
            date_label,
            loaded: true,
            loading: self.loading,
            error: self.error.clone(),
            lessons,
        }
    }

    pub fn load(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        self.loading = true;
        self.error = None;
        cx.notify();

        let semester_id = self.semester_id;
        let academic_year_start = self.academic_year_start;
        let week_start = self.week_start;
        let receiver = auth::run_on_tokio(async move {
            let session = auth::load_session()?
                .ok_or_else(|| anyhow::anyhow!("No saved UIT session is available"))?;
            let cookies = session.cookies;
            let (timetable, courses) = tokio::try_join!(
                timetable_api::fetch_timetable(
                    &cookies,
                    semester_id,
                    academic_year_start,
                    week_start,
                ),
                timetable_api::fetch_registered_courses(&cookies, semester_id, academic_year_start,),
            )?;
            Ok((timetable, courses))
        });

        cx.spawn(async move |this, cx| {
            let result = match receiver {
                Ok(receiver) => match receiver.await {
                    Ok(result) => result,
                    Err(_) => Err(anyhow::anyhow!(
                        "UIT timetable network worker stopped unexpectedly"
                    )),
                },
                Err(error) => Err(error),
            };
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                match result {
                    Ok((timetable, courses)) => {
                        this.week_start = timetable.week_start;
                        if timetable.week_start == timetable_api::current_week_start() {
                            this.current_week_timetable = Some(timetable.clone());
                        }
                        this.timetable = Some(timetable);
                        this.courses = courses;
                    }
                    Err(error) => this.error = Some(format!("{error:#}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn load_week(&mut self, week_start: NaiveDate, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        self.loading = true;
        self.error = None;
        cx.notify();

        let semester_id = self.semester_id;
        let academic_year_start = self.academic_year_start;
        let receiver = auth::run_on_tokio(async move {
            let session = auth::load_session()?
                .ok_or_else(|| anyhow::anyhow!("No saved UIT session is available"))?;
            timetable_api::fetch_timetable(
                &session.cookies,
                semester_id,
                academic_year_start,
                week_start,
            )
            .await
        });

        cx.spawn(async move |this, cx| {
            let result = match receiver {
                Ok(receiver) => match receiver.await {
                    Ok(result) => result,
                    Err(_) => Err(anyhow::anyhow!(
                        "UIT timetable network worker stopped unexpectedly"
                    )),
                },
                Err(error) => Err(error),
            };
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                match result {
                    Ok(timetable) => {
                        this.week_start = timetable.week_start;
                        if timetable.week_start == timetable_api::current_week_start() {
                            this.current_week_timetable = Some(timetable.clone());
                        }
                        this.timetable = Some(timetable);
                    }
                    Err(error) => this.error = Some(format!("{error:#}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn select_view(&mut self, view: View, cx: &mut Context<Self>) {
        self.view = view;
        cx.notify();
    }

    fn shift_week(&mut self, offset: i64, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        if let Some(week_start) = self
            .week_start
            .checked_add_signed(Duration::days(offset * 7))
        {
            self.load_week(week_start, cx);
        }
    }

    fn go_to_current_week(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        let week_start = timetable_api::current_week_start();
        self.load_week(week_start, cx);
    }

    fn shift_filter(&mut self, filter: Filter, amount: i32, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        match filter {
            Filter::Semester => {
                self.semester_id = (i32::from(self.semester_id) - 1 + amount)
                    .rem_euclid(3)
                    .wrapping_add(1) as u8;
            }
            Filter::AcademicYear => {
                if let Some(year) = self.academic_year_start.checked_add(amount) {
                    self.academic_year_start = year;
                }
            }
        }
        cx.notify();
    }

    fn week_view(&self, timetable: &Timetable, cx: &mut Context<Self>) -> impl IntoElement {
        let dates = timetable.week_dates();
        let now = Local::now();
        let today = now.date_naive();
        let current_time_y = if dates.iter().any(|&date| date == today) {
            current_time_offset_y(&timetable.periods, now.time())
        } else {
            None
        };
        let classes = timetable.classes.clone();
        let week_title = match (dates.first(), dates.last()) {
            (Some(start), Some(end)) => format!(
                "Tuần {} – {}",
                start.format("%d/%m"),
                end.format("%d/%m/%Y")
            ),
            _ => "Lịch tuần".to_owned(),
        };

        let days = [
            "Thứ 2",
            "Thứ 3",
            "Thứ 4",
            "Thứ 5",
            "Thứ 6",
            "Thứ 7",
            "Chủ nhật",
        ];

        div()
            .w_full()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(self.legend())
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(12.0))
                    .py(px(8.0))
                    .bg(rgba(crate::ui_config::surface_rgba(theme_colors().panel)))
                    .border_1()
                    .border_color(rgb(theme_colors().border))
                    .rounded(px(8.0))
                    .child(
                        div()
                            .id("previous-week")
                            .cursor_pointer()
                            .text_size(px(12.0))
                            .text_color(rgb(theme_colors().text))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| this.shift_week(-1, cx)),
                            )
                            .child("‹  Tuần trước"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .child(week_title),
                            )
                            .child(
                                div()
                                    .id("current-week")
                                    .cursor_pointer()
                                    .text_size(px(11.0))
                                    .text_color(rgb(theme_colors().tint(0x60a5fa).1))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| this.go_to_current_week(cx)),
                                    )
                                    .child("Về tuần này"),
                            ),
                    )
                    .child(
                        div()
                            .id("next-week")
                            .cursor_pointer()
                            .text_size(px(12.0))
                            .text_color(rgb(theme_colors().text))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| this.shift_week(1, cx)),
                            )
                            .child("Tuần sau  ›"),
                    ),
            )
            .child(
                div()
                    .id("week-scroll")
                    .w_full()
                    .min_w(px(0.0))
                    .overflow_x_scroll()
                    .child(
                        div()
                            .w_full()
                            .min_w(px(TIME_COLUMN_WIDTH + DAY_COLUMN_WIDTH * 7.0))
                            .flex()
                            .flex_col()
                            .border_1()
                            .border_color(rgb(theme_colors().border))
                            .rounded(px(8.0))
                            .overflow_hidden()
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .bg(rgba(crate::ui_config::surface_rgba(theme_colors().panel)))
                                    .border_b_1()
                                    .border_color(rgb(theme_colors().border))
                                    .child(
                                        div()
                                            .w(px(TIME_COLUMN_WIDTH))
                                            .flex_shrink_0()
                                            .h(px(52.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .text_size(px(11.0))
                                            .text_color(rgb(theme_colors().muted))
                                            .child("Tiết"),
                                    )
                                    .children((0..7).map(|day| {
                                        let date = dates.get(day).copied();
                                        let is_today = date == Some(today);
                                        div()
                                            .flex_1()
                                            .min_w(px(DAY_COLUMN_WIDTH))
                                            .h(px(52.0))
                                            .flex()
                                            .flex_col()
                                            .items_center()
                                            .justify_center()
                                            .border_l_1()
                                            .border_color(rgb(theme_colors().border))
                                            .when(is_today, |this| this.bg(rgb(theme_colors().tint(0x60a5fa).0)))
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .font_weight(gpui::FontWeight::BOLD)
                                                    .when(is_today, |this| {
                                                        this.text_color(rgb(theme_colors().tint(0x60a5fa).1))
                                                    })
                                                    .child(days[day]),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(10.0))
                                                    .text_color(rgb(if is_today {
                                                        theme_colors().tint(0x60a5fa).1
                                                    } else {
                                                        theme_colors().muted
                                                    }))
                                                    .child(date.map_or_else(
                                                        || String::new(),
                                                        |date| date.format("%d/%m/%Y").to_string(),
                                                    )),
                                            )
                                    })),
                            )
                            .child(
                                div()
                                    .relative()
                                    .w_full()
                                    .flex()
                                    .child(
                                        div()
                                            .w(px(TIME_COLUMN_WIDTH))
                                            .flex_shrink_0()
                                            .flex()
                                            .flex_col()
                                            .children(timetable.periods.iter().map(|period| {
                                                let period = period.clone();
                                                div()
                                                    .h(px(ROW_HEIGHT))
                                                    .flex_shrink_0()
                                                    .flex()
                                                    .flex_col()
                                                    .items_center()
                                                    .justify_center()
                                                    .border_b_1()
                                                    .border_color(rgb(theme_colors().border))
                                                    .child(
                                                        div()
                                                            .text_size(px(11.0))
                                                            .font_weight(gpui::FontWeight::BOLD)
                                                            .child(format!(
                                                                "Tiết {}",
                                                                period.number
                                                            )),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(9.0))
                                                            .text_color(rgb(theme_colors().muted))
                                                            .child(period.time),
                                                    )
                                            })),
                                    )
                                    .children((0..7).map(|day| {
                                        let is_today = dates.get(day).copied() == Some(today);
                                        day_column(day, &classes, timetable.periods.len(), is_today)
                                    }))
                                    .when_some(current_time_y, |this, y| {
                                        this.child(
                                            div()
                                                .absolute()
                                                .left(px(TIME_COLUMN_WIDTH))
                                                .right_0()
                                                .top(px(y - 1.0))
                                                .h(px(2.0))
                                                .bg(rgb(0xef4444))
                                                .child(
                                                    div()
                                                        .absolute()
                                                        .left(px(-4.0))
                                                        .top(px(-3.0))
                                                        .w(px(8.0))
                                                        .h(px(8.0))
                                                        .rounded_full()
                                                        .bg(rgb(0xef4444)),
                                                ),
                                        )
                                    }),
                            ),
                    ),
            )
    }

    fn legend(&self) -> impl IntoElement {
        div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.0))
            .px(px(12.0))
            .py(px(10.0))
            .bg(rgba(crate::ui_config::surface_rgba(theme_colors().panel)))
            .rounded(px(8.0))
            .text_size(px(11.0))
            .text_color(rgb(theme_colors().muted))
            .child("Chú thích:")
            .child(legend_badge("Lịch thường", 0x60a5fa))
            .child(legend_badge("Lịch bù", 0x34d399))
            .child(legend_badge("HT2", 0xc084fc))
            .child(legend_badge("Trực tuyến", 0x818cf8))
    }

    fn course_list(&self, courses: &[RegisteredCourse]) -> impl IntoElement {
        div()
            .id("course-list-scroll")
            .w_full()
            .min_w(px(0.0))
            .overflow_x_scroll()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .p(px(12.0))
            .bg(rgba(crate::ui_config::surface_rgba(theme_colors().panel)))
            .border_1()
            .border_color(rgb(theme_colors().border))
            .rounded(px(8.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(10.0))
                    .py(px(8.0))
                    .text_size(px(11.0))
                    .text_color(rgb(theme_colors().muted))
                    .child(div().w(px(32.0)).flex_shrink_0().child("#"))
                    .child(div().flex_1().min_w(px(180.0)).child("Lớp / Môn học"))
                    .child(div().w(px(42.0)).flex_shrink_0().child("TC"))
                    .child(div().w(px(56.0)).flex_shrink_0().child("HTGD"))
                    .child(
                        div()
                            .w(px(310.0))
                            .flex_shrink_0()
                            .child("Lịch học / Thời gian"),
                    )
                    .child(div().w(px(190.0)).flex_shrink_0().child("Giảng viên"))
                    .child(
                        div()
                            .w(px(72.0))
                            .flex_shrink_0()
                            .text_right()
                            .child("Sĩ số"),
                    ),
            )
            .children(courses.iter().enumerate().map(|(index, course)| {
                let date_range = match (
                    format_portal_date(&course.start_date),
                    format_portal_date(&course.end_date),
                ) {
                    (Some(start), Some(end)) => format!("{start} – {end}"),
                    _ => String::new(),
                };
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(10.0))
                    .py(px(12.0))
                    .border_t_1()
                    .border_color(rgb(theme_colors().border))
                    .child(
                        div()
                            .w(px(32.0))
                            .flex_shrink_0()
                            .text_size(px(10.0))
                            .text_color(rgb(theme_colors().muted))
                            .child((index + 1).to_string()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(180.0))
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .child(course.code.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(rgb(theme_colors().muted))
                                    .child(format!(
                                        "{} {}",
                                        course.subject_code, course.subject_name
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .w(px(42.0))
                            .flex_shrink_0()
                            .text_size(px(12.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .child(course.credit.to_string()),
                    )
                    .child(
                        div()
                            .w(px(56.0))
                            .flex_shrink_0()
                            .text_size(px(11.0))
                            .child(course.method_code.clone()),
                    )
                    .child(
                        div()
                            .w(px(310.0))
                            .flex_shrink_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .children(course.slots.iter().map(|slot| {
                                div().text_size(px(11.0)).child(format!(
                                    "{}, tiết {}–{}, {}",
                                    weekday_label_from_portal(slot.weekday),
                                    slot.start_period,
                                    slot.end_period,
                                    slot.room
                                ))
                            }))
                            .when(course.weekly2 == 2, |this| {
                                this.child(
                                    div()
                                        .text_size(px(9.0))
                                        .text_color(rgb(theme_colors().tint(0xfbbf24).1))
                                        .child("Cách tuần"),
                                )
                            })
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(rgb(theme_colors().muted))
                                    .child(date_range),
                            ),
                    )
                    .child(
                        div()
                            .w(px(190.0))
                            .flex_shrink_0()
                            .text_size(px(11.0))
                            .child(course.lecturer.clone()),
                    )
                    .child(
                        div()
                            .w(px(72.0))
                            .flex_shrink_0()
                            .text_size(px(11.0))
                            .text_right()
                            .child(format!("{}/{}", course.size, course.max_size)),
                    )
            }))
            .when(courses.is_empty(), |this| {
                this.child(
                    div()
                        .px(px(10.0))
                        .py(px(16.0))
                        .text_size(px(12.0))
                        .text_color(rgb(theme_colors().muted))
                        .child("Không có lớp đăng ký trong học kỳ này."),
                )
            })
    }
}

impl Render for TimetablePage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let has_content = match self.view {
            View::Week => self.timetable.is_some(),
            View::Courses => !self.courses.is_empty(),
        };
        let now = Local::now();
        let today_summary = if self.view == View::Week {
            self.timetable.as_ref().and_then(|timetable| {
                timetable
                    .week_dates()
                    .iter()
                    .position(|&date| date == now.date_naive())
                    .map(|day| {
                        pinnable(
                            today_lessons(day, &timetable.classes, &timetable.periods, now.time()),
                            PortalWidgetType::TodayTimetable,
                            "Thời khóa biểu hôm nay",
                        )
                        .into_any_element()
                    })
            })
        } else {
            None
        };

        let page = div()
            .id("timetable-page")
            .w_full()
            .min_w(px(0.0))
            .h_full()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .font_family("Be Vietnam Pro")
            .text_size(px(13.0))
            .text_color(rgb(theme_colors().text))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(20.0))
                    .p(px(12.0))
                    .bg(rgba(crate::ui_config::surface_rgba(theme_colors().panel)))
                    .border_1()
                    .border_color(rgb(theme_colors().border))
                    .rounded(px(8.0))
                    .child(filter_control(
                        "Học kỳ",
                        format!("Học kỳ {}", self.semester_id),
                        Filter::Semester,
                        cx,
                    ))
                    .child(filter_control(
                        "Năm học",
                        format!(
                            "{}-{}",
                            self.academic_year_start,
                            self.academic_year_start + 1
                        ),
                        Filter::AcademicYear,
                        cx,
                    ))
                    .child(
                        div()
                            .id("apply-timetable-filters")
                            .px(px(12.0))
                            .py(px(8.0))
                            .rounded(px(6.0))
                            .bg(rgb(0x3b82f6))
                            .cursor_pointer()
                            .text_size(px(11.0))
                            .text_color(rgb(0xffffff))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| this.load(cx)),
                            )
                            .child("Áp dụng"),
                    )
                    .when_some(today_summary, |this, summary| this.child(summary)),
            )
            .child(
                div()
                    .flex()
                    .gap(px(4.0))
                    .p(px(4.0))
                    .bg(rgb(theme_colors().border))
                    .rounded(px(8.0))
                    .child(view_tab(
                        "Theo ĐKHP",
                        self.view == View::Courses,
                        "courses-tab",
                        View::Courses,
                        cx,
                    ))
                    .child(view_tab(
                        "Lịch tuần",
                        self.view == View::Week,
                        "week-tab",
                        View::Week,
                        cx,
                    )),
            )
            .when(self.loading && !has_content, |this| {
                this.child(
                    div()
                        .p(px(16.0))
                        .text_color(rgb(theme_colors().muted))
                        .child("Đang tải thời khóa biểu…"),
                )
            })
            .when_some(self.error.clone(), |this, error| {
                this.child(
                    div()
                        .p(px(12.0))
                        .w_full()
                        .min_w(px(0.0))
                        .bg(rgb(theme_colors().tint(0xef4444).0))
                        .border_1()
                        .border_color(rgb(theme_colors().mix(0xef4444, 0.4)))
                        .rounded(px(8.0))
                        .text_color(rgb(theme_colors().tint(0xf87171).1))
                        .text_size(px(13.0))
                        .child(format!("Không thể tải thời khóa biểu: {error}")),
                )
            });

        let content = match self.view {
            View::Week => self
                .timetable
                .as_ref()
                .map(|timetable| self.week_view(timetable, cx).into_any_element())
                .unwrap_or_else(|| div().into_any_element()),
            View::Courses => self.course_list(&self.courses).into_any_element(),
        };

        page.child(
            div()
                .id("timetable-content-scroll")
                .flex_1()
                .w_full()
                .min_w(px(0.0))
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .when(self.loading && has_content, |this| this.opacity(0.45))
                .child(content),
        )
    }
}

fn current_time_offset_y(periods: &[timetable_api::Period], now: NaiveTime) -> Option<f32> {
    const PERIOD_MINUTES: f32 = 45.0;
    let now_minutes = (now.hour() * 60 + now.minute()) as f32 + now.second() as f32 / 60.0;
    let mut prev_end: Option<f32> = None;

    for (index, period) in periods.iter().enumerate() {
        let Ok(start) = NaiveTime::parse_from_str(&period.time, "%H:%M") else {
            continue;
        };
        let start_minutes = (start.hour() * 60 + start.minute()) as f32;
        let end_minutes = start_minutes + PERIOD_MINUTES;

        if let Some(prev) = prev_end
            && now_minutes > prev
            && now_minutes < start_minutes
        {
            return Some(index as f32 * ROW_HEIGHT);
        }

        if now_minutes >= start_minutes && now_minutes <= end_minutes {
            let progress = (now_minutes - start_minutes) / PERIOD_MINUTES;
            return Some((index as f32 + progress) * ROW_HEIGHT);
        }

        prev_end = Some(end_minutes);
    }

    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LessonStatus {
    Completed,
    InProgress,
    Upcoming,
}

fn lesson_times(
    class: &ClassMeeting,
    periods: &[timetable_api::Period],
) -> Option<(NaiveTime, NaiveTime)> {
    const PERIOD_MINUTES: i64 = 45;
    let start_period_index = class.start_period.checked_sub(1)?;
    let last_period_index = start_period_index.checked_add(class.period_count.checked_sub(1)?)?;
    let start = NaiveTime::parse_from_str(&periods.get(start_period_index)?.time, "%H:%M").ok()?;
    let last_start =
        NaiveTime::parse_from_str(&periods.get(last_period_index)?.time, "%H:%M").ok()?;
    let (end, day_offset) = last_start.overflowing_add_signed(Duration::minutes(PERIOD_MINUTES));
    if day_offset != 0 {
        return None;
    }
    Some((start, end))
}

fn lesson_status(
    class: &ClassMeeting,
    periods: &[timetable_api::Period],
    now: NaiveTime,
) -> Option<LessonStatus> {
    let (start, end) = lesson_times(class, periods)?;
    Some(if now >= end {
        LessonStatus::Completed
    } else if now >= start {
        LessonStatus::InProgress
    } else {
        LessonStatus::Upcoming
    })
}

fn today_lessons(
    day: usize,
    classes: &[ClassMeeting],
    periods: &[timetable_api::Period],
    now: NaiveTime,
) -> impl IntoElement {
    let mut lessons: Vec<&ClassMeeting> = classes.iter().filter(|class| class.day == day).collect();
    lessons.sort_by_key(|class| class.start_period);

    div()
        .id("today-lessons")
        .flex_1()
        .min_w(px(280.0))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.0))
        .border_l_1()
        .border_color(rgb(theme_colors().border))
        .pl(px(12.0))
        .child(
            div()
                .w(px(112.0))
                .flex_shrink_0()
                .text_size(px(11.0))
                .font_weight(gpui::FontWeight::BOLD)
                .child("Lịch học hôm nay"),
        )
        .when(lessons.is_empty(), |this| {
            this.child(
                div()
                    .text_size(px(11.0))
                    .text_color(rgb(theme_colors().muted))
                    .child("Hôm nay không có tiết học."),
            )
        })
        .children(
            lessons
                .into_iter()
                .filter_map(|class| today_lesson_card(class, periods, now)),
        )
}

fn today_lesson_card(
    class: &ClassMeeting,
    periods: &[timetable_api::Period],
    now: NaiveTime,
) -> Option<gpui::AnyElement> {
    let (start, end) = lesson_times(class, periods)?;
    let status = lesson_status(class, periods, now)?;
    let (hue, label) = match status {
        LessonStatus::Completed => (0x9ca3af, "Đã kết thúc"),
        LessonStatus::InProgress => (0xfb923c, "Đang diễn ra"),
        LessonStatus::Upcoming => (0x60a5fa, "Sắp diễn ra"),
    };
    let (background, accent) = theme_colors().tint(hue);

    Some(
        div()
            .flex_1()
            .min_w(px(280.0))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(12.0))
            .px(px(10.0))
            .py(px(8.0))
            .bg(rgb(background))
            .rounded(px(6.0))
            .child(
                div()
                    .w(px(100.0))
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(rgb(accent))
                            .child(format!(
                                "{} – {}",
                                start.format("%H:%M"),
                                end.format("%H:%M")
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(9.0))
                            .text_color(rgb(accent))
                            .child(label),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(140.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .child(format!("{} · {}", class.code, class.name)),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(rgb(accent))
                            .child(format!(
                                "{} · {} · {}",
                                class.period_text, class.room, class.instructor
                            )),
                    ),
            )
            .into_any_element(),
    )
}

fn day_column(
    day: usize,
    classes: &[ClassMeeting],
    period_count: usize,
    is_today: bool,
) -> impl IntoElement {
    let mut day_classes: Vec<&ClassMeeting> =
        classes.iter().filter(|class| class.day == day).collect();
    day_classes.sort_by_key(|class| class.start_period);

    let mut current_period = 1;
    let mut cells = Vec::new();
    for class in day_classes {
        if class.start_period > current_period {
            cells.push(empty_periods(class.start_period - current_period, is_today));
        }
        cells.push(class_card(class));
        current_period = class.start_period + class.period_count;
    }
    if current_period <= period_count {
        cells.push(empty_periods(period_count + 1 - current_period, is_today));
    }

    div()
        .flex_1()
        .min_w(px(DAY_COLUMN_WIDTH))
        .flex()
        .flex_col()
        .border_l_1()
        .border_color(rgb(theme_colors().border))
        .children(cells)
}

fn empty_periods(count: usize, is_today: bool) -> gpui::AnyElement {
    let background = if is_today {
        theme_colors().mix(0x60a5fa, 0.07)
    } else {
        theme_colors().input
    };
    (0..count)
        .fold(div().flex().flex_col(), |column, _| {
            column.child(
                div()
                    .h(px(ROW_HEIGHT))
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(rgb(theme_colors().border))
                    .bg(rgb(background)),
            )
        })
        .into_any_element()
}

fn class_card(class: &ClassMeeting) -> gpui::AnyElement {
    let hue = match class.kind {
        ClassKind::Regular => 0x60a5fa,
        ClassKind::Makeup => 0x34d399,
        ClassKind::Online => 0xc084fc,
        ClassKind::SecondChance => 0xfbbf24,
    };
    let (background, accent) = theme_colors().tint(hue);

    div()
        .h(px(ROW_HEIGHT * class.period_count as f32))
        .flex_shrink_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(3.0))
        .px(px(5.0))
        .py(px(6.0))
        .border_b_1()
        .border_color(rgb(theme_colors().border))
        .bg(rgb(background))
        .text_center()
        .child(
            div()
                .text_size(px(9.0))
                .text_color(rgb(accent))
                .child(class.code.clone()),
        )
        .child(
            div()
                .text_size(px(11.0))
                .font_weight(gpui::FontWeight::BOLD)
                .child(class.name.clone()),
        )
        .child(
            div()
                .text_size(px(9.0))
                .text_color(rgb(theme_colors().muted))
                .child(class.period_text.clone()),
        )
        .child(
            div()
                .text_size(px(9.0))
                .text_color(rgb(theme_colors().muted))
                .child(class.room.clone()),
        )
        .child(div().text_size(px(9.0)).child(class.instructor.clone()))
        .into_any_element()
}

fn weekday_label(index: usize) -> &'static str {
    match index {
        0 => "Thứ 2",
        1 => "Thứ 3",
        2 => "Thứ 4",
        3 => "Thứ 5",
        4 => "Thứ 6",
        5 => "Thứ 7",
        _ => "Chủ nhật",
    }
}

fn weekday_label_from_portal(weekday: u8) -> String {
    match weekday {
        1 | 8 => "Chủ nhật".to_owned(),
        2..=7 => weekday_label(usize::from(weekday - 2)).to_owned(),
        _ => format!("Thứ {weekday}"),
    }
}

fn format_portal_date(value: &str) -> Option<String> {
    NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .ok()
        .map(|date| date.format("%d/%m/%Y").to_string())
}

fn filter_control(
    label: &'static str,
    value: String,
    filter: Filter,
    cx: &mut Context<TimetablePage>,
) -> impl IntoElement {
    let previous = cx.listener(move |this, _, _, cx| this.shift_filter(filter, -1, cx));
    let next = cx.listener(move |this, _, _, cx| this.shift_filter(filter, 1, cx));

    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(
            div()
                .text_size(px(10.0))
                .text_color(rgb(theme_colors().muted))
                .child(label),
        )
        .child(
            div()
                .min_w(px(180.0))
                .flex()
                .items_center()
                .justify_between()
                .px(px(8.0))
                .py(px(5.0))
                .bg(rgb(theme_colors().input))
                .border_1()
                .border_color(rgb(theme_colors().border))
                .rounded(px(6.0))
                .text_size(px(11.0))
                .child(
                    div()
                        .id(SharedString::from(format!("{label}-previous")))
                        .px(px(4.0))
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, previous)
                        .child("‹"),
                )
                .child(value)
                .child(
                    div()
                        .id(SharedString::from(format!("{label}-next")))
                        .px(px(4.0))
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, next)
                        .child("›"),
                ),
        )
}

fn legend_badge(label: &'static str, hue: u32) -> impl IntoElement {
    let (background, foreground) = theme_colors().tint(hue);
    div()
        .px(px(7.0))
        .py(px(3.0))
        .rounded(px(5.0))
        .bg(rgb(background))
        .text_color(rgb(foreground))
        .child(label)
}

fn view_tab(
    label: &'static str,
    active: bool,
    id: &'static str,
    view: View,
    cx: &mut Context<TimetablePage>,
) -> impl IntoElement {
    div()
        .id(SharedString::from(id))
        .px(px(12.0))
        .py(px(7.0))
        .rounded(px(6.0))
        .cursor_pointer()
        .when(active, |this| this.bg(rgba(crate::ui_config::surface_rgba(theme_colors().panel))))
        .text_color(if active { rgb(theme_colors().text) } else { rgb(theme_colors().muted) })
        .text_size(px(11.0))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| this.select_view(view, cx)),
        )
        .child(label)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn periods() -> Vec<timetable_api::Period> {
        ["07:30", "08:15"]
            .iter()
            .enumerate()
            .map(|(index, time)| timetable_api::Period {
                number: index + 1,
                time: (*time).to_owned(),
            })
            .collect()
    }

    fn class() -> ClassMeeting {
        ClassMeeting {
            code: "CS101".to_owned(),
            name: "Programming".to_owned(),
            day: 0,
            start_period: 1,
            period_count: 2,
            period_text: "Tiết 1–2".to_owned(),
            room: "B3.16".to_owned(),
            instructor: "Instructor".to_owned(),
            kind: ClassKind::Regular,
        }
    }

    #[test]
    fn lesson_status_changes_at_start_and_end_times() {
        let periods = periods();
        let class = class();

        assert_eq!(
            lesson_status(&class, &periods, NaiveTime::from_hms_opt(7, 29, 0).unwrap()),
            Some(LessonStatus::Upcoming)
        );
        assert_eq!(
            lesson_status(&class, &periods, NaiveTime::from_hms_opt(7, 30, 0).unwrap()),
            Some(LessonStatus::InProgress)
        );
        assert_eq!(
            lesson_status(&class, &periods, NaiveTime::from_hms_opt(9, 0, 0).unwrap()),
            Some(LessonStatus::Completed)
        );
    }
}
