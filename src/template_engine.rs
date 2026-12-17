use std::sync::Arc;

use gpui::{AnyElement, FontStyle, FontWeight, Image, div, prelude::*, px, rgb, rgba};

use crate::api::auth::DashboardStats;
use crate::api::conduct_score::ConductScore;
use crate::api::nms::Snapshot as NmsSnapshot;
use crate::api::score_table::ScoreTableResponse;
use crate::nav::timetable::{LessonStatus, TodayTimetableSummary};
use crate::ui_config::ThemeConfig;

pub struct PortalDataSnapshot {
    pub student_name: String,
    pub student_id: String,
    pub student_class: String,
    pub major: String,
    pub student_photo: Option<Arc<Image>>,
    pub school_email: Option<String>,
    pub dashboard_stats: DashboardStats,
    pub today_timetable: TodayTimetableSummary,
    pub score_table: Option<ScoreTableResponse>,
    pub score_loading: bool,
    pub score_error: Option<String>,
    pub conduct_score: Option<ConductScore>,
    pub conduct_loading: bool,
    pub conduct_error: Option<String>,
    pub nms: Option<NmsSnapshot>,
    pub nms_loading: bool,
    pub nms_error: Option<String>,
}

#[derive(Clone, Copy, Debug)]
pub struct VariableSpec {
    pub key: &'static str,
    pub group: &'static str,
    pub label: &'static str,
}

pub const ALL_VARIABLES: &[VariableSpec] = &[
    // Student
    VariableSpec {
        key: "student.name",
        group: "Sinh viên",
        label: "Họ và tên",
    },
    VariableSpec {
        key: "student.id",
        group: "Sinh viên",
        label: "MSSV",
    },
    VariableSpec {
        key: "student.class",
        group: "Sinh viên",
        label: "Lớp sinh hoạt",
    },
    VariableSpec {
        key: "student.major",
        group: "Sinh viên",
        label: "Ngành học",
    },
    VariableSpec {
        key: "student.email",
        group: "Sinh viên",
        label: "Email trường",
    },
    // Score board
    VariableSpec {
        key: "score_board.gpa",
        group: "Bảng điểm",
        label: "GPA tích lũy",
    },
    VariableSpec {
        key: "score_board.gpa_all",
        group: "Bảng điểm",
        label: "GPA toàn khóa",
    },
    VariableSpec {
        key: "score_board.gpa_prev",
        group: "Bảng điểm",
        label: "GPA học kỳ trước",
    },
    VariableSpec {
        key: "score_board.credits",
        group: "Bảng điểm",
        label: "Tín chỉ tích lũy",
    },
    VariableSpec {
        key: "score_board.credits_total",
        group: "Bảng điểm",
        label: "Tổng TC chương trình",
    },
    VariableSpec {
        key: "score_board.credits_progress",
        group: "Bảng điểm",
        label: "Tiến độ tín chỉ",
    },
    VariableSpec {
        key: "score_board.passed",
        group: "Bảng điểm",
        label: "Số môn đã đạt",
    },
    VariableSpec {
        key: "score_board.in_progress",
        group: "Bảng điểm",
        label: "Số môn đang học",
    },
    // Training / Conduct Score
    VariableSpec {
        key: "training.point",
        group: "Rèn luyện",
        label: "Điểm rèn luyện",
    },
    VariableSpec {
        key: "training.board",
        group: "Rèn luyện",
        label: "Bảng ĐRL hiện tại",
    },
    VariableSpec {
        key: "training.sections",
        group: "Rèn luyện",
        label: "Số tiêu chí ĐRL",
    },
    // Bandwidth / NMS
    VariableSpec {
        key: "bandwidth.used",
        group: "Băng thông",
        label: "Đã dùng (tháng)",
    },
    VariableSpec {
        key: "bandwidth.remaining",
        group: "Băng thông",
        label: "Còn lại",
    },
    VariableSpec {
        key: "bandwidth.limit",
        group: "Băng thông",
        label: "Hạn mức",
    },
    VariableSpec {
        key: "bandwidth.percent",
        group: "Băng thông",
        label: "Tỉ lệ sử dụng (%)",
    },
    VariableSpec {
        key: "bandwidth.download",
        group: "Băng thông",
        label: "Tải xuống",
    },
    VariableSpec {
        key: "bandwidth.upload",
        group: "Băng thông",
        label: "Tải lên",
    },
    VariableSpec {
        key: "bandwidth.today",
        group: "Băng thông",
        label: "Đã dùng hôm nay",
    },
    VariableSpec {
        key: "bandwidth.status",
        group: "Băng thông",
        label: "Trạng thái mạng",
    },
    // Timetable
    VariableSpec {
        key: "timetable.date",
        group: "Thời khóa biểu",
        label: "Ngày hôm nay",
    },
    VariableSpec {
        key: "timetable.today_count",
        group: "Thời khóa biểu",
        label: "Số buổi học hôm nay",
    },
    VariableSpec {
        key: "timetable.next_class",
        group: "Thời khóa biểu",
        label: "Môn học tiếp theo",
    },
    VariableSpec {
        key: "timetable.next_room",
        group: "Thời khóa biểu",
        label: "Phòng học tiếp theo",
    },
    VariableSpec {
        key: "timetable.next_time",
        group: "Thời khóa biểu",
        label: "Giờ học tiếp theo",
    },
];

fn clean_opt(s: Option<&str>) -> String {
    s.map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| "--".to_owned())
}

fn next_or_current_lesson<'a>(
    summary: &'a TodayTimetableSummary,
) -> Option<&'a crate::nav::timetable::TodayLesson> {
    summary
        .lessons
        .iter()
        .find(|l| matches!(l.status, LessonStatus::InProgress | LessonStatus::Upcoming))
        .or_else(|| summary.lessons.first())
}

/// Resolves a known `{namespace.field}` key to its live formatted string (or `"--"` when data is
/// still loading / unavailable). Returns `None` for unknown keys so they stay literal.
pub fn resolve_variable(key: &str, data: &PortalDataSnapshot) -> Option<String> {
    let val = match key {
        "student.name" => clean_opt((!data.student_name.is_empty()).then_some(data.student_name.as_str())),
        "student.id" => clean_opt((!data.student_id.is_empty()).then_some(data.student_id.as_str())),
        "student.class" => clean_opt((!data.student_class.is_empty()).then_some(data.student_class.as_str())),
        "student.major" => clean_opt((!data.major.is_empty()).then_some(data.major.as_str())),
        "student.email" => clean_opt(data.school_email.as_deref()),

        "score_board.gpa" => {
            if let Some(gpa) = data
                .score_table
                .as_ref()
                .and_then(|r| r.by_semester.summary.gpa_accumulated)
            {
                format!("{gpa:.2}")
            } else {
                clean_opt(data.dashboard_stats.cumulative_gpa.as_deref())
            }
        }
        "score_board.gpa_all" => {
            if let Some(gpa) = data
                .score_table
                .as_ref()
                .and_then(|r| r.by_semester.summary.gpa_all)
            {
                format!("{gpa:.2}")
            } else {
                clean_opt(data.dashboard_stats.cumulative_gpa.as_deref())
            }
        }
        "score_board.gpa_prev" => clean_opt(data.dashboard_stats.previous_semester_gpa.as_deref()),
        "score_board.credits" => {
            if let Some(credits) = data
                .score_table
                .as_ref()
                .map(|r| r.by_semester.summary.accumulated_credits)
                .filter(|&c| c > 0)
            {
                credits.to_string()
            } else {
                clean_opt(data.dashboard_stats.accumulated_credits.as_deref())
            }
        }
        "score_board.credits_total" => {
            if let Some(total) = data
                .score_table
                .as_ref()
                .map(|r| {
                    if r.by_ctdt.statistics.total_program_credit > 0 {
                        r.by_ctdt.statistics.total_program_credit
                    } else {
                        r.by_semester.summary.graduation_credits
                    }
                })
                .filter(|&c| c > 0)
            {
                total.to_string()
            } else {
                "--".to_owned()
            }
        }
        "score_board.credits_progress" => {
            clean_opt(data.dashboard_stats.credits_progress.as_deref())
        }
        "score_board.passed" => data
            .score_table
            .as_ref()
            .map(|r| r.by_ctdt.statistics.passed.to_string())
            .unwrap_or_else(|| "--".to_owned()),
        "score_board.in_progress" => data
            .score_table
            .as_ref()
            .map(|r| r.by_ctdt.statistics.in_progress.to_string())
            .unwrap_or_else(|| "--".to_owned()),

        "training.point" => {
            if let Some(score) = data
                .conduct_score
                .as_ref()
                .and_then(|c| c.total_score.as_deref())
            {
                clean_opt(Some(score))
            } else {
                clean_opt(data.dashboard_stats.conduct_score.as_deref())
            }
        }
        "training.board" => clean_opt(data.conduct_score.as_ref().map(|c| c.board_name.as_str())),
        "training.sections" => data
            .conduct_score
            .as_ref()
            .map(|c| c.sections.len().to_string())
            .unwrap_or_else(|| "--".to_owned()),

        "bandwidth.used" => data
            .nms
            .as_ref()
            .map(|s| format!("{:.2} GB", s.quota.used_total_gb))
            .unwrap_or_else(|| "--".to_owned()),
        "bandwidth.remaining" => data
            .nms
            .as_ref()
            .map(|s| {
                if s.quota.is_unlimited {
                    "Không giới hạn".to_owned()
                } else {
                    format!("{:.2} GB", s.quota.remaining_gb)
                }
            })
            .unwrap_or_else(|| "--".to_owned()),
        "bandwidth.limit" => {
            clean_opt(data.nms.as_ref().map(|s| s.quota.limit_display.as_str()))
        }
        "bandwidth.percent" => data
            .nms
            .as_ref()
            .map(|s| format!("{:.1}%", s.quota.percent_used))
            .unwrap_or_else(|| "--".to_owned()),
        "bandwidth.download" => data
            .nms
            .as_ref()
            .map(|s| format!("{:.2} GB", s.quota.used_download_gb))
            .unwrap_or_else(|| "--".to_owned()),
        "bandwidth.upload" => data
            .nms
            .as_ref()
            .map(|s| format!("{:.2} GB", s.quota.used_upload_gb))
            .unwrap_or_else(|| "--".to_owned()),
        "bandwidth.today" => data
            .nms
            .as_ref()
            .and_then(|s| {
                s.quota
                    .daily
                    .as_ref()
                    .map(|d| d.used_gb)
                    .or_else(|| s.quota.usage_stats.as_ref().map(|u| u.today_gb))
            })
            .map(|gb| format!("{gb:.2} GB"))
            .unwrap_or_else(|| "--".to_owned()),
        "bandwidth.status" => clean_opt(data.nms.as_ref().map(|s| s.quota.status_text.as_str())),

        "timetable.date" => clean_opt(
            (!data.today_timetable.date_label.is_empty())
                .then_some(data.today_timetable.date_label.as_str()),
        ),
        "timetable.today_count" => {
            if data.today_timetable.loaded {
                data.today_timetable.lessons.len().to_string()
            } else {
                "--".to_owned()
            }
        }
        "timetable.next_class" => {
            if !data.today_timetable.loaded {
                "--".to_owned()
            } else if let Some(lesson) = next_or_current_lesson(&data.today_timetable) {
                lesson.subject_name.clone()
            } else {
                "Không có lịch hôm nay".to_owned()
            }
        }
        "timetable.next_room" => {
            if !data.today_timetable.loaded {
                "--".to_owned()
            } else if let Some(lesson) = next_or_current_lesson(&data.today_timetable) {
                clean_opt((!lesson.room.is_empty()).then_some(lesson.room.as_str()))
            } else {
                "--".to_owned()
            }
        }
        "timetable.next_time" => {
            if !data.today_timetable.loaded {
                "--".to_owned()
            } else if let Some(lesson) = next_or_current_lesson(&data.today_timetable) {
                format!("{}–{}", lesson.start_time, lesson.end_time)
            } else {
                "--".to_owned()
            }
        }
        _ => return None,
    };
    Some(val)
}

/// Interpolates `{namespace.field}` tokens in `template`.
/// Unknown variables like `{foo.bar}` and malformed braces are preserved literally without panicking.
pub fn interpolate_template(template: &str, data: &PortalDataSnapshot) -> String {
    let mut output = String::with_capacity(template.len());
    let mut rest = template;

    while let Some(open_idx) = rest.find('{') {
        output.push_str(&rest[..open_idx]);
        let after_open = &rest[open_idx + 1..];

        if let Some(close_idx) = after_open.find('}') {
            let candidate = &after_open[..close_idx];
            // If another `{` appears before `}`, treat the first `{` as literal and resume from the inner `{`.
            if let Some(nested_open) = candidate.find('{') {
                output.push('{');
                output.push_str(&candidate[..nested_open]);
                rest = &after_open[nested_open..];
                continue;
            }

            let valid_key = !candidate.is_empty()
                && candidate
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.');

            if valid_key {
                if let Some(resolved) = resolve_variable(candidate, data) {
                    output.push_str(&resolved);
                } else {
                    // Edge Case 4: preserve unknown variable `{foo.bar}` as literal text.
                    output.push('{');
                    output.push_str(candidate);
                    output.push('}');
                }
            } else {
                output.push('{');
                output.push_str(candidate);
                output.push('}');
            }
            rest = &after_open[close_idx + 1..];
        } else {
            // Unclosed `{`: preserve remaining text literally.
            output.push_str(&rest[open_idx..]);
            rest = "";
            break;
        }
    }

    output.push_str(rest);
    output
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InlineSpan {
    Plain(String),
    Bold(String),
    Italic(String),
    Code(String),
}

pub fn parse_inline_markdown(line: &str) -> Vec<InlineSpan> {
    let mut spans = Vec::new();
    let mut rest = line;

    while !rest.is_empty() {
        let next_bold = rest.find("**");
        let next_code = rest.find('`');
        let next_italic = rest.find('*');

        let earliest = [
            next_bold.map(|i| (i, 0u8)),
            next_code.map(|i| (i, 1u8)),
            next_italic.map(|i| (i, 2u8)),
        ]
        .into_iter()
        .flatten()
        .min_by_key(|&(idx, priority)| (idx, priority));

        let Some((idx, kind)) = earliest else {
            spans.push(InlineSpan::Plain(rest.to_owned()));
            break;
        };

        if idx > 0 {
            spans.push(InlineSpan::Plain(rest[..idx].to_owned()));
        }

        match kind {
            0 => {
                // `**bold**`
                let after = &rest[idx + 2..];
                if let Some(end) = after.find("**")
                    && end > 0
                {
                    spans.push(InlineSpan::Bold(after[..end].to_owned()));
                    rest = &after[end + 2..];
                } else {
                    spans.push(InlineSpan::Plain("**".to_owned()));
                    rest = after;
                }
            }
            1 => {
                // `` `code` ``
                let after = &rest[idx + 1..];
                if let Some(end) = after.find('`')
                    && end > 0
                {
                    spans.push(InlineSpan::Code(after[..end].to_owned()));
                    rest = &after[end + 1..];
                } else {
                    spans.push(InlineSpan::Plain("`".to_owned()));
                    rest = after;
                }
            }
            _ => {
                // `*italic*`
                let after = &rest[idx + 1..];
                if let Some(end) = after.find('*')
                    && end > 0
                {
                    spans.push(InlineSpan::Italic(after[..end].to_owned()));
                    rest = &after[end + 1..];
                } else {
                    spans.push(InlineSpan::Plain("*".to_owned()));
                    rest = after;
                }
            }
        }
    }

    spans
}

pub fn render_template_markdown(
    template: &str,
    data: &PortalDataSnapshot,
    theme: &ThemeConfig,
    font_size: f32,
) -> AnyElement {
    let interpolated = interpolate_template(template, data);
    let text_primary = theme.text_primary.as_u32();
    let text_secondary = theme.text_secondary.as_u32();
    let accent = theme.primary_accent.as_u32();

    if interpolated.trim().is_empty() {
        return div()
            .text_size(px(font_size))
            .text_color(rgb(text_secondary))
            .child("Nhấn biểu tượng tùy chỉnh để nhập nội dung hoặc chèn biến {namespace.field}.")
            .into_any_element();
    }

    let lines = interpolated.split('\n').map(|raw_line| {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            return div().h(px((font_size * 0.6).max(6.0))).into_any_element();
        }

        let (line_text, size_mult, is_heading, is_bullet) =
            if let Some(h) = trimmed.strip_prefix("## ") {
                (h, 1.18_f32, true, false)
            } else if let Some(h) = trimmed.strip_prefix("# ") {
                (h, 1.35_f32, true, false)
            } else if let Some(b) = trimmed.strip_prefix("- ") {
                (b, 1.0_f32, false, true)
            } else {
                (raw_line, 1.0_f32, false, false)
            };

        let line_size = (font_size * size_mult).clamp(10.0, 36.0);
        let spans = parse_inline_markdown(line_text);

        let mut row = div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_baseline()
            .text_size(px(line_size))
            .text_color(rgb(text_primary));

        if is_bullet {
            row = row.child(
                div()
                    .mr(px(6.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(accent))
                    .child("•"),
            );
        }

        for span in spans {
            let el = match span {
                InlineSpan::Plain(s) => div()
                    .when(is_heading, |d| d.font_weight(FontWeight::BOLD))
                    .child(s)
                    .into_any_element(),
                InlineSpan::Bold(s) => div()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(text_primary))
                    .child(s)
                    .into_any_element(),
                InlineSpan::Italic(s) => div()
                    .italic()
                    .when(is_heading, |d| d.font_weight(FontWeight::BOLD))
                    .text_color(rgb(text_secondary))
                    .child(s)
                    .into_any_element(),
                InlineSpan::Code(s) => div()
                    .px(px(5.0))
                    .py(px(1.0))
                    .mx(px(2.0))
                    .rounded(px(4.0))
                    .bg(rgba(theme.border_color.with_alpha(0.6)))
                    .font_family("Consolas")
                    .text_size(px((line_size - 1.0).max(10.0)))
                    .text_color(rgb(text_primary))
                    .child(s)
                    .into_any_element(),
            };
            let _ = FontStyle::Italic; // ensure FontStyle import stays clean if refactored
            row = row.child(el);
        }

        row.into_any_element()
    });

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .children(lines)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::nms::Quota;
    use crate::api::score_table::{BySemester, SemesterSummary};

    fn sample_snapshot() -> PortalDataSnapshot {
        let mut score_table = ScoreTableResponse::default();
        score_table.by_semester = BySemester {
            summary: SemesterSummary {
                accumulated_credits: 84,
                gpa_accumulated: Some(3.65),
                gpa_all: Some(3.58),
                graduation_credits: 128,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut quota = Quota::default();
        quota.used_total_gb = 14.25;
        quota.remaining_gb = 35.75;
        quota.limit_display = "50 GB".to_owned();
        quota.percent_used = 28.5;

        PortalDataSnapshot {
            student_name: "Nguyễn Văn A".to_owned(),
            student_id: "23520001".to_owned(),
            student_class: "KHCL2023".to_owned(),
            major: "Khoa học Máy tính".to_owned(),
            student_photo: None,
            school_email: Some("23520001@gm.uit.edu.vn".to_owned()),
            dashboard_stats: DashboardStats {
                conduct_score: Some("88".to_owned()),
                ..Default::default()
            },
            today_timetable: TodayTimetableSummary {
                date_label: "Thứ 3 · 15/12/2026".to_owned(),
                loaded: true,
                loading: false,
                error: None,
                lessons: Vec::new(),
            },
            score_table: Some(score_table),
            score_loading: false,
            score_error: None,
            conduct_score: Some(ConductScore {
                board_name: "HK1 2026-2027".to_owned(),
                total_score: Some("92".to_owned()),
                sections: Vec::new(),
            }),
            conduct_loading: false,
            conduct_error: None,
            nms: Some(NmsSnapshot {
                quota,
                sessions: Vec::new(),
            }),
            nms_loading: false,
            nms_error: None,
        }
    }

    #[test]
    fn interpolates_known_api_variables_and_preserves_unknown_literally() {
        let data = sample_snapshot();
        let input = "GPA hiện tại:\n**{score_board.gpa}**/4.0 | ĐRL: **{training.point}** | Net: **{bandwidth.used}** | Unknown: {foo.bar}";
        let out = interpolate_template(input, &data);
        assert_eq!(
            out,
            "GPA hiện tại:\n**3.65**/4.0 | ĐRL: **92** | Net: **14.25 GB** | Unknown: {foo.bar}"
        );
    }

    #[test]
    fn renders_clean_placeholder_when_data_is_missing_or_loading() {
        let data = PortalDataSnapshot {
            student_name: String::new(),
            student_id: String::new(),
            student_class: String::new(),
            major: String::new(),
            student_photo: None,
            school_email: None,
            dashboard_stats: DashboardStats::default(),
            today_timetable: TodayTimetableSummary {
                date_label: String::new(),
                loaded: false,
                loading: true,
                error: None,
                lessons: Vec::new(),
            },
            score_table: None,
            score_loading: true,
            score_error: None,
            conduct_score: None,
            conduct_loading: true,
            conduct_error: None,
            nms: None,
            nms_loading: true,
            nms_error: None,
        };

        let out = interpolate_template(
            "{score_board.gpa} / {training.point} / {bandwidth.used} / {unclosed",
            &data,
        );
        assert_eq!(out, "-- / -- / -- / {unclosed");
    }

    #[test]
    fn parses_inline_markdown_spans_safely() {
        let spans = parse_inline_markdown("GPA: **3.65** (*tốt*) `IT001` *unclosed");
        assert_eq!(
            spans,
            vec![
                InlineSpan::Plain("GPA: ".to_owned()),
                InlineSpan::Bold("3.65".to_owned()),
                InlineSpan::Plain(" (".to_owned()),
                InlineSpan::Italic("tốt".to_owned()),
                InlineSpan::Plain(") ".to_owned()),
                InlineSpan::Code("IT001".to_owned()),
                InlineSpan::Plain(" ".to_owned()),
                InlineSpan::Plain("*".to_owned()),
                InlineSpan::Plain("unclosed".to_owned()),
            ]
        );
    }
}
