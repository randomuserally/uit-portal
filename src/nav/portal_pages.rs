//! Read-only pages for portal tabs that only need a lookup (exam schedule, tuition, scholarships,
//! certificates, health check, graduation, ...). Each tab maps its JSON to `Section`s, which one
//! shared renderer draws as stat tiles, tables, key/value rows and status badges.

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::anyhow;
use chrono::{Datelike, Local, NaiveDate};
use gpui::{
    div, img, prelude::*, px, relative, rgb, rgba, Context, FontStyle, HighlightStyle, Image,
    ImageFormat, InteractiveText, IntoElement, ObjectFit, Render, StyledText, UnderlineStyle,
    Window,
};
use serde_json::Value;

use crate::api::announcements;
use crate::api::article::{self, Article, Block, Run};
use crate::api::{auth, portal_pages};
use crate::tabs::Tab;
use crate::ui_config::ThemeConfig;

/// Colours for the info cards, derived from the app theme so they follow the user's settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    panel: u32,
    tile: u32,
    border: u32,
    muted: u32,
    text: u32,
    accent: u32,
    link: u32,
    on_accent: u32,
    good: u32,
    warn: u32,
    bad: u32,
}

impl Palette {
    pub fn from_theme(t: &ThemeConfig) -> Self {
        let light = t.surface_background.relative_luminance() > 0.4;
        let (good, warn, bad) = if light {
            (0x059669, 0xb45309, 0xdc2626)
        } else {
            (0x34d399, 0xfbbf24, 0xf87171)
        };
        Self {
            panel: t.surface_background.as_u32(),
            tile: t.surface_background.blend(t.text_primary, 0.05).as_u32(),
            border: t.border_color.as_u32(),
            muted: t.text_secondary.as_u32(),
            text: t.text_primary.as_u32(),
            accent: t.primary_accent.as_u32(),
            link: t.primary_accent.blend(t.text_primary, 0.5).as_u32(),
            on_accent: t.active_text_on_accent().as_u32(),
            good,
            warn,
            bad,
        }
    }

    fn tone(&self, tone: Tone) -> u32 {
        match tone {
            Tone::Neutral => self.muted,
            Tone::Good => self.good,
            Tone::Warn => self.warn,
            Tone::Bad => self.bad,
        }
    }
}

impl Default for Palette {
    fn default() -> Self {
        Self::from_theme(&ThemeConfig::default())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Tone {
    #[default]
    Neutral,
    Good,
    Warn,
    Bad,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    pub main: String,
    pub sub: Option<String>,
    /// Opens in the browser when the cell is clicked.
    pub link: Option<String>,
}

fn cell(main: impl Into<String>) -> Cell {
    Cell {
        main: main.into(),
        ..Default::default()
    }
}

fn cell2(main: impl Into<String>, sub: impl Into<String>) -> Cell {
    Cell {
        main: main.into(),
        sub: Some(sub.into()),
        link: None,
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub title: Option<String>,
    pub headers: Vec<String>,
    /// Relative column widths; same length as `headers`.
    pub weights: Vec<f32>,
    pub rows: Vec<Vec<Cell>>,
    /// Row drawn with the accent colour (e.g. the next exam).
    pub highlight: Option<usize>,
}

fn table(headers: &[&str], weights: &[f32], rows: Vec<Vec<Cell>>) -> Table {
    Table {
        title: None,
        headers: headers.iter().map(|h| (*h).to_owned()).collect(),
        weights: weights.to_vec(),
        rows,
        highlight: None,
    }
}

/// One announcement in the notices list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FeedItem {
    pub title: String,
    pub slug: Option<String>,
    /// `(slug, name)` of each category.
    pub tags: Vec<(String, String)>,
    pub meta: Option<String>,
    pub day: Option<NaiveDate>,
    pub time: String,
    pub featured: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Section {
    pub title: String,
    pub badge: Option<(String, Tone)>,
    pub note: Option<String>,
    /// Big-number tiles.
    pub stats: Vec<(String, String)>,
    pub rows: Vec<(String, String)>,
    pub tables: Vec<Table>,
    /// Arrays whose field names were unknown when the API was inspected: label/value chips.
    pub items: Vec<Vec<(String, String)>>,
    /// Shown when the section has nothing else to show.
    pub empty: Option<String>,
}

impl Section {
    fn is_empty(&self) -> bool {
        self.stats.is_empty()
            && self.rows.is_empty()
            && self.items.is_empty()
            && self.tables.iter().all(|t| t.rows.is_empty())
    }
}

fn section(title: &str) -> Section {
    Section {
        title: title.to_owned(),
        ..Default::default()
    }
}

// ---- JSON helpers -------------------------------------------------------------------------

fn at<'a>(v: &'a Value, path: &str) -> &'a Value {
    path.split('.').fold(v, |v, key| &v[key])
}

fn text(v: &Value) -> String {
    match v {
        Value::String(s) if !s.trim().is_empty() => s.trim().to_owned(),
        Value::Number(n) => n.to_string(),
        Value::Bool(true) => "Có".to_owned(),
        Value::Bool(false) => "Không".to_owned(),
        _ => "—".to_owned(),
    }
}

fn yes_no(v: &Value) -> String {
    text(v)
}

fn state(v: &Value, on: &str, off: &str) -> String {
    if v.as_bool().unwrap_or(false) {
        on
    } else {
        off
    }
    .to_owned()
}

fn note(v: &Value, path: &str) -> Option<String> {
    at(v, path)
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn list<'a>(v: &'a Value, path: &str) -> &'a [Value] {
    at(v, path).as_array().map_or(&[], Vec::as_slice)
}

/// Whole number from `"7800000"`, `"7,800,000"` or a JSON number.
fn amount(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64(),
        Value::String(s) => {
            let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
            let plausible = s
                .chars()
                .all(|c| c.is_ascii_digit() || matches!(c, ',' | '.' | ' '));
            if digits.is_empty() || !plausible {
                None
            } else {
                digits.parse().ok()
            }
        }
        _ => None,
    }
}

/// `7800000` -> `7.800.000 ₫`.
fn vnd(n: i64) -> String {
    let digits = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    format!("{}{out} ₫", if n < 0 { "-" } else { "" })
}

fn money(v: &Value) -> String {
    amount(v).map_or_else(|| text(v), vnd)
}

/// Every scalar field of an object with a value; used where the portal's field names are the
/// only description (e.g. history rows that were empty when the API was inspected).
fn flat(item: &Value) -> Vec<(String, String)> {
    let Some(map) = item.as_object() else {
        return vec![("Giá trị".to_owned(), text(item))];
    };
    map.iter()
        .filter(|(_, v)| matches!(v, Value::String(_) | Value::Number(_) | Value::Bool(_)))
        .map(|(k, v)| (k.replace('_', " "), text(v)))
        .filter(|(_, v)| v != "—")
        .collect()
}

fn chips(v: &Value, path: &str) -> Vec<Vec<(String, String)>> {
    list(v, path).iter().map(flat).collect()
}

/// Rows of plain-text cells picked from each element of `path`.
fn rows_of(v: &Value, path: &str, keys: &[&str]) -> Vec<Vec<Cell>> {
    list(v, path)
        .iter()
        .map(|item| keys.iter().map(|k| cell(text(&item[*k]))).collect())
        .collect()
}

fn kv(v: &Value, fields: &[(&str, &str)]) -> Vec<(String, String)> {
    fields
        .iter()
        .map(|(label, key)| ((*label).to_owned(), text(&v[*key])))
        .collect()
}

// ---- Exam schedule ------------------------------------------------------------------------

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Items and (when given) the total count from one page of `/api/public/announcements`.
fn parse_feed(v: &Value) -> Option<(Vec<FeedItem>, Option<u64>)> {
    let items = v["items"].as_array()?;
    let feed = items
        .iter()
        .map(|i| {
            let slug = i["slug"].as_str().unwrap_or("");
            // Only plain slugs are kept, so an odd value can never alter the article URL.
            let slug = (!slug.is_empty()
                && slug
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.%".contains(&b)))
            .then(|| slug.to_owned());
            let when =
                chrono::DateTime::parse_from_rfc3339(i["publish_date"].as_str().unwrap_or(""))
                    .ok()
                    .map(|d| d.with_timezone(&Local).naive_local());
            FeedItem {
                title: text(&i["title"]),
                slug,
                tags: strings(&i["category_slugs"])
                    .into_iter()
                    .zip(strings(&i["category_names"]))
                    .collect(),
                meta: note(i, "department_name"),
                day: when.map(|d| d.date()),
                time: when.map_or_else(String::new, |d| d.format("%H:%M").to_string()),
                featured: i["is_featured"].as_bool() == Some(true),
            }
        })
        .collect();
    Some((feed, v["total"].as_u64()))
}

fn weekday_vi(d: chrono::Weekday) -> &'static str {
    use chrono::Weekday::*;
    match d {
        Mon => "Thứ Hai",
        Tue => "Thứ Ba",
        Wed => "Thứ Tư",
        Thu => "Thứ Năm",
        Fri => "Thứ Sáu",
        Sat => "Thứ Bảy",
        Sun => "Chủ nhật",
    }
}

fn day_label(day: NaiveDate, today: NaiveDate) -> String {
    match (today - day).num_days() {
        0 => "Hôm nay".to_owned(),
        1 => "Hôm qua".to_owned(),
        _ => format!("{}, {}", weekday_vi(day.weekday()), day.format("%d/%m/%Y")),
    }
}

fn exam_kind(code: &str) -> String {
    match code {
        "final_term" => "Cuối kỳ",
        "midterm" => "Giữa kỳ",
        other => other,
    }
    .to_owned()
}

fn exam_format(code: &str) -> String {
    match code {
        "essay" | "tl" => "Tự luận",
        "multiple_choice" | "tn" => "Trắc nghiệm",
        "project" => "Đồ án",
        "qna" => "Vấn đáp",
        other => other,
    }
    .to_owned()
}

fn parse_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%d/%m/%Y").ok()
}

fn exam_row(x: &Value) -> Vec<Cell> {
    let s = |k: &str| x[k].as_str().unwrap_or("").trim().to_owned();
    let times = format!("{} – {}", s("start_time"), s("end_time"));
    vec![
        cell2(text(&x["date"]), text(&x["weekday"])),
        cell2(times, format!("Ca {}", text(&x["shift"]))),
        cell2(
            text(&x["subject_name"]),
            format!("{} · {}", s("subject_code"), s("section_class_code")),
        ),
        cell(text(&x["room"])),
        cell2(exam_kind(&s("examination")), exam_format(&s("format"))),
    ]
}

fn exam_sections(v: &Value, today: NaiveDate) -> Vec<Section> {
    let headers = ["Ngày", "Giờ", "Môn thi", "Phòng", "Kỳ thi"];
    let weights = [0.17, 0.17, 0.34, 0.12, 0.20];
    let mut upcoming: Vec<(NaiveDate, &Value)> = Vec::new();
    let mut past: Vec<(NaiveDate, &Value)> = Vec::new();
    let mut unknown: Vec<&Value> = Vec::new();
    for x in list(v, "items") {
        match x["date"].as_str().and_then(parse_date) {
            Some(d) if d >= today => upcoming.push((d, x)),
            Some(d) => past.push((d, x)),
            None => unknown.push(x),
        }
    }
    upcoming.sort_by_key(|(d, x)| (*d, x["start_time"].as_str().unwrap_or("").to_owned()));
    past.sort_by_key(|(d, x)| {
        (
            std::cmp::Reverse(*d),
            x["start_time"].as_str().unwrap_or("").to_owned(),
        )
    });

    let total = list(v, "items").len();
    let mut next_note = None;
    if let Some((d, x)) = upcoming.first() {
        let days = (*d - today).num_days();
        next_note = Some(match days {
            0 => format!("Hôm nay có thi: {}", text(&x["subject_name"])),
            n => format!(
                "Kỳ thi gần nhất: {} (còn {n} ngày)",
                text(&x["subject_name"])
            ),
        });
    }

    let mut out = vec![Section {
        note: next_note,
        stats: vec![
            ("Tổng số lịch thi".into(), total.to_string()),
            ("Sắp tới".into(), upcoming.len().to_string()),
            ("Đã thi".into(), past.len().to_string()),
        ],
        empty: Some("Chưa có lịch thi.".into()),
        ..section("Tổng quan")
    }];
    if !upcoming.is_empty() || !unknown.is_empty() {
        let mut rows: Vec<Vec<Cell>> = upcoming.iter().map(|(_, x)| exam_row(x)).collect();
        rows.extend(unknown.iter().map(|x| exam_row(x)));
        let mut t = table(&headers, &weights, rows);
        t.highlight = Some(0);
        out.push(Section {
            tables: vec![t],
            ..section("Sắp tới")
        });
    }
    if !past.is_empty() {
        let rows = past.iter().map(|(_, x)| exam_row(x)).collect();
        out.push(Section {
            tables: vec![table(&headers, &weights, rows)],
            ..section("Đã thi")
        });
    }
    out
}

// ---- Tuition ------------------------------------------------------------------------------

fn tuition_tone(status: &str, remaining: Option<i64>) -> Tone {
    match (status, remaining) {
        ("fully_paid" | "paid" | "overpayment", _) => Tone::Good,
        (_, Some(n)) if n > 0 => Tone::Bad,
        _ => Tone::Warn,
    }
}

fn tuition_period(r: &Value) -> Section {
    let remaining = amount(&r["remaining"]);
    let label = note(r, "payment_status_label").unwrap_or_else(|| text(&r["payment_status"]));
    let due = [
        ("period_1_due_date_formatted", "Hạn đợt 1"),
        ("period_2_due_date_formatted", "Hạn đợt 2"),
    ]
    .iter()
    .filter_map(|(k, l)| note(r, k).map(|d| ((*l).to_owned(), d)))
    .chain(note(r, "paid_time_formatted").map(|d| ("Nộp lúc".to_owned(), d)))
    .chain(note(r, "renewal_date_formatted").map(|d| ("Gia hạn đến".to_owned(), d)))
    .collect();

    let subjects = table(
        &["Môn học", "Mã môn", "Tín chỉ", "Đơn giá", "Thành tiền"],
        &[0.36, 0.14, 0.12, 0.18, 0.20],
        list(r, "detail_ids")
            .iter()
            .map(|d| {
                vec![
                    cell(text(&d["subject_name"])),
                    cell(text(&d["subject_code"])),
                    cell(text(&d["tuition_credit_number"])),
                    cell(money(&d["unit_price"])),
                    cell(money(&d["amount"])),
                ]
            })
            .collect(),
    );
    let payments = Table {
        title: Some("Giao dịch".into()),
        ..table(
            &["Thời gian", "Ngân hàng", "Số tiền", "Trạng thái"],
            &[0.26, 0.38, 0.20, 0.16],
            list(r, "payment_ids")
                .iter()
                .map(|p| {
                    vec![
                        cell(text(&p["payment_time"])),
                        cell(text(&p["bank_name"])),
                        cell(money(&p["amount"])),
                        cell(text(&p["status"])),
                    ]
                })
                .collect(),
        )
    };
    let credits = text(&r["tuition_credit_number"]);
    Section {
        title: note(r, "period").unwrap_or_else(|| "Học phí".to_owned()),
        badge: Some((
            label,
            tuition_tone(r["payment_status"].as_str().unwrap_or(""), remaining),
        )),
        note: note(r, "note"),
        stats: vec![
            ("Học phí".into(), money(&r["tuition_amount"])),
            ("Giảm".into(), money(&r["reduction_amount"])),
            ("Phải nộp".into(), money(&r["must_be_paid"])),
            ("Đã nộp".into(), money(&r["paid"])),
            ("Còn lại".into(), money(&r["remaining"])),
            ("Số tín chỉ".into(), credits),
        ],
        rows: due,
        tables: vec![subjects, payments],
        ..Default::default()
    }
}

fn tuition_sections(v: &Value) -> Vec<Section> {
    let records = list(v, "records");
    if records.is_empty() {
        return vec![Section {
            empty: Some("Chưa có thông tin học phí.".into()),
            ..section("Học phí")
        }];
    }
    let sum = |key: &str| records.iter().filter_map(|r| amount(&r[key])).sum::<i64>();
    let debt = sum("remaining");
    let mut out = vec![Section {
        badge: Some(if debt > 0 {
            ("Còn nợ học phí".into(), Tone::Bad)
        } else {
            ("Không còn nợ".into(), Tone::Good)
        }),
        stats: vec![
            ("Tổng đã nộp".into(), vnd(sum("paid"))),
            ("Còn lại".into(), vnd(debt)),
            ("Số học kỳ".into(), records.len().to_string()),
        ],
        ..section("Tổng quan học phí")
    }];
    out.extend(records.iter().map(tuition_period));
    out
}

// ---- Per-tab mapping ----------------------------------------------------------------------

pub fn sections(tab: Tab, data: &[Value]) -> Vec<Section> {
    sections_at(tab, data, Local::now().date_naive())
}

pub fn sections_at(tab: Tab, data: &[Value], today: NaiveDate) -> Vec<Section> {
    let Some(v) = data.first() else {
        return Vec::new();
    };
    let mut out = match tab {
        Tab::HoanThiVaThiLai => vec![
            Section {
                note: note(v, "eligible.title_register"),
                rows: vec![(
                    "Trạng thái".into(),
                    state(&v["eligible"]["is_open"], "Đang mở", "Đã đóng"),
                )],
                items: chips(v, "eligible.subjects"),
                empty: Some("Không có môn nào có thể đăng ký hoãn thi.".into()),
                ..section("Đăng ký hoãn thi")
            },
            Section {
                items: chips(v, "history"),
                empty: Some("Chưa có đơn hoãn thi.".into()),
                ..section("Lịch sử hoãn thi")
            },
            Section {
                note: note(v, "reexamEligible.message"),
                rows: vec![(
                    "Trạng thái".into(),
                    state(&v["reexamEligible"]["is_open"], "Đang mở", "Đã đóng"),
                )],
                items: chips(v, "reexamEligible.items"),
                empty: Some("Không có môn nào có thể đăng ký thi lại.".into()),
                ..section("Đăng ký thi lại")
            },
            Section {
                items: chips(v, "reexamHistory"),
                empty: Some("Chưa có đơn thi lại.".into()),
                ..section("Lịch sử thi lại")
            },
        ],
        Tab::PhucKhaoDiem => vec![
            Section {
                items: chips(v, "eligible"),
                empty: Some("Không có môn nào có thể phúc khảo.".into()),
                ..section("Môn có thể phúc khảo")
            },
            Section {
                items: chips(v, "history"),
                empty: Some("Chưa có đơn phúc khảo.".into()),
                ..section("Lịch sử phúc khảo")
            },
        ],
        Tab::GiayXacNhan => {
            let mut s = vec![Section {
                tables: vec![table(
                    &["Học kỳ có thể xác nhận"],
                    &[1.0],
                    rows_of(v, "meritOptions", &["label"]),
                )],
                empty: Some("Chưa có học kỳ nào.".into()),
                ..section("Học kỳ có thể xác nhận")
            }];
            for code in ["xnsv", "vvnh", "ggt", "xntt", "drl", "udgd", "gkhk"] {
                s.push(Section {
                    items: chips(v, &format!("history.{code}")),
                    empty: Some("Chưa có yêu cầu.".into()),
                    ..section(&format!("Lịch sử {}", code.to_uppercase()))
                });
            }
            s
        }
        Tab::XacNhanChungChi => vec![
            Section {
                tables: vec![table(
                    &[
                        "Loại",
                        "Tổng điểm",
                        "Ngày thi",
                        "Ngày gửi",
                        "Trạng thái",
                        "Chuẩn đầu ra",
                    ],
                    &[0.14, 0.12, 0.16, 0.16, 0.18, 0.24],
                    list(v, "certs")
                        .iter()
                        .map(|c| {
                            vec![
                                cell(text(&c["cert_type"])),
                                cell(text(&c["tongdiem"])),
                                cell(text(&c["ngaythi"])),
                                cell(text(&c["create_date"])),
                                cell(text(&c["status"])),
                                cell(text(&c["output_standard"])),
                            ]
                        })
                        .collect(),
                )],
                empty: Some("Bạn chưa gửi chứng chỉ nào.".into()),
                ..section("Chứng chỉ đã gửi")
            },
            Section {
                tables: vec![table(
                    &["Tên", "Mã", "Nhóm"],
                    &[0.3, 0.2, 0.5],
                    rows_of(v, "certTypes", &["name", "code", "type"]),
                )],
                ..section("Loại chứng chỉ được hỗ trợ")
            },
        ],
        Tab::DangKyBangDiem => vec![
            Section {
                note: note(v, "feePaymentLocation"),
                tables: vec![table(
                    &["Loại bảng điểm", "Phí"],
                    &[0.7, 0.3],
                    list(v, "parameters")
                        .iter()
                        .map(|p| vec![cell(text(&p["display_name"])), cell(money(&p["cost"]))])
                        .collect(),
                )],
                empty: Some("Chưa có loại bảng điểm nào.".into()),
                ..section("Loại bảng điểm")
            },
            Section {
                items: chips(v, "history"),
                empty: Some("Chưa có yêu cầu.".into()),
                ..section("Lịch sử yêu cầu")
            },
        ],
        Tab::GiaHanHocPhi => {
            let open = v["periodStatus"]["open"].as_bool().unwrap_or(false);
            vec![
                Section {
                    badge: Some(if open {
                        ("Đang mở".into(), Tone::Good)
                    } else {
                        ("Đã đóng".into(), Tone::Neutral)
                    }),
                    note: Some("Đợt đăng ký gia hạn học phí".into()),
                    ..section("Trạng thái")
                },
                Section {
                    items: chips(v, "history"),
                    empty: Some("Chưa có đơn gia hạn.".into()),
                    ..section("Lịch sử gia hạn")
                },
            ]
        }
        Tab::HocBong => {
            let mut s = vec![Section {
                tables: vec![table(
                    &[
                        "Học bổng",
                        "Học kỳ",
                        "Năm học",
                        "Bắt đầu",
                        "Kết thúc",
                        "Đã đăng ký",
                    ],
                    &[0.28, 0.1, 0.14, 0.16, 0.16, 0.16],
                    list(v, "scholarships")
                        .iter()
                        .map(|c| {
                            vec![
                                cell(text(&c["name"])),
                                cell(text(&c["semester_label"])),
                                cell(text(&c["year_name"])),
                                cell(text(&c["start_date"])),
                                cell(text(&c["end_date"])),
                                cell(yes_no(&c["already_registered"])),
                            ]
                        })
                        .collect(),
                )],
                empty: Some("Hiện chưa có học bổng nào.".into()),
                ..section("Học bổng")
            }];
            if let Some(k) = data.get(1).filter(|k| k.is_object()) {
                let can = k["can_register"].as_bool().unwrap_or(false);
                s.push(Section {
                    badge: Some(if k["registered"].as_bool().unwrap_or(false) {
                        ("Đã đăng ký".into(), Tone::Good)
                    } else if can {
                        ("Có thể đăng ký".into(), Tone::Warn)
                    } else {
                        ("Chưa đủ điều kiện đăng ký".into(), Tone::Neutral)
                    }),
                    stats: vec![
                        ("Học kỳ".into(), text(&k["semester"])),
                        ("Năm học".into(), text(&k["year"])),
                    ],
                    tables: vec![
                        Table {
                            title: Some("Điều kiện".into()),
                            ..table(
                                &["Điều kiện", "Yêu cầu", "Kết quả"],
                                &[0.55, 0.2, 0.25],
                                rows_of(k, "conditions", &["name", "condition", "result"]),
                            )
                        },
                        Table {
                            title: Some("Lịch sử đăng ký".into()),
                            ..table(
                                &["Đợt", "Ngày đăng ký", "Xếp loại", "Số tiền", "Trạng thái"],
                                &[0.28, 0.24, 0.14, 0.14, 0.2],
                                list(k, "history")
                                    .iter()
                                    .map(|h| {
                                        vec![
                                            cell(text(&h["period"])),
                                            cell(text(&h["registration_date"])),
                                            cell(text(&h["rank"])),
                                            cell(money(&h["amount"])),
                                            cell(text(&h["status"])),
                                        ]
                                    })
                                    .collect(),
                            )
                        },
                    ],
                    ..section("Học bổng khuyến khích học tập")
                });
            }
            s
        }
        Tab::DangKyGuiXe => {
            let used = data.get(1).unwrap_or(&Value::Null);
            vec![
                Section {
                    stats: vec![
                        ("Phí xe máy".into(), money(&v["feeConfig"]["motorcycle"])),
                        ("Phí xe đạp".into(), money(&v["feeConfig"]["bicycle"])),
                    ],
                    ..section("Phí gửi xe")
                },
                Section {
                    items: chips(v, "records"),
                    empty: Some("Chưa có đăng ký gửi xe.".into()),
                    ..section("Đăng ký gửi xe")
                },
                Section {
                    badge: Some(if used["enabled"].as_bool().unwrap_or(false) {
                        ("Đang mở".into(), Tone::Good)
                    } else {
                        ("Đã đóng".into(), Tone::Neutral)
                    }),
                    stats: vec![("Số xe tối đa".into(), text(&used["toi_da"]))],
                    items: chips(used, "xe"),
                    empty: Some("Chưa đăng ký xe đang dùng.".into()),
                    ..section("Xe đang dùng")
                },
            ]
        }
        Tab::DangKyNgoaiTru => vec![Section {
            items: chips(v, "records"),
            empty: Some("Chưa có đăng ký ngoại trú.".into()),
            ..section("Đăng ký ngoại trú")
        }],
        Tab::DangKyKhamSucKhoe => {
            let registered = v["daDangKy"].as_bool().unwrap_or(false);
            let mut s = vec![Section {
                badge: Some(if registered {
                    ("Đã đăng ký".into(), Tone::Good)
                } else if v["dangMo"].as_bool().unwrap_or(false) {
                    ("Đang mở đăng ký".into(), Tone::Warn)
                } else {
                    ("Chưa mở đăng ký".into(), Tone::Neutral)
                }),
                note: note(v, "ghiChu"),
                rows: vec![
                    ("Đợt khám".into(), text(&v["tenDot"])),
                    ("Đủ điều kiện".into(), text(&v["duDieuKien"])),
                ],
                ..section("Đợt khám sức khỏe")
            }];
            if registered {
                s.push(Section {
                    stats: kv(
                        &v["dangKyCuaToi"],
                        &[
                            ("Ngày", "ngay"),
                            ("Ca", "ca"),
                            ("Giờ", "gio"),
                            ("Số thứ tự", "soThuTu"),
                        ],
                    ),
                    ..section("Lịch khám của bạn")
                });
            }
            let slots = list(v, "days")
                .iter()
                .flat_map(|day| {
                    let date = text(&day["ngay"]);
                    list(day, "slots").iter().map(move |slot| {
                        let left = if slot["het"].as_bool().unwrap_or(false) {
                            "Hết chỗ".to_owned()
                        } else {
                            format!("Còn {} chỗ", text(&slot["conLai"]))
                        };
                        vec![
                            cell(date.clone()),
                            cell(text(&slot["ca"])),
                            cell(text(&slot["gio"])),
                            cell(left),
                        ]
                    })
                })
                .collect();
            s.push(Section {
                tables: vec![table(
                    &["Ngày", "Ca", "Giờ", "Chỗ"],
                    &[0.3, 0.2, 0.25, 0.25],
                    slots,
                )],
                empty: Some("Chưa có khung giờ nào.".into()),
                ..section("Các khung giờ")
            });
            if let Some(m) = data.get(1).filter(|m| m.is_object()) {
                s.push(Section {
                    note: note(m, "lyDoKhoa"),
                    rows: vec![
                        ("Đã khám".into(), text(&m["daKham"])),
                        ("Nguồn".into(), text(&m["nguon"])),
                        ("Ngày khám".into(), text(&m["ngayKham"])),
                        ("Số phiếu".into(), text(&m["soPhieu"])),
                        ("Nơi khám".into(), text(&m["noiKham"]["ten"])),
                        ("Chờ duyệt".into(), text(&m["choDuyet"])),
                        ("Kết quả duyệt".into(), text(&m["trangThaiDuyetTen"])),
                        ("Lý do không duyệt".into(), text(&m["lyDoKhongDuyet"])),
                    ],
                    items: chips(m, "minhChung"),
                    ..section("Minh chứng khám ngoài")
                });
                if !list(m, "conThieu").is_empty() {
                    s.push(Section {
                        items: chips(m, "conThieu"),
                        ..section("Minh chứng còn thiếu")
                    });
                }
            }
            s
        }
        Tab::KhoaLuanTotNghiep => {
            let has = v["hasThesis"].as_bool().unwrap_or(false);
            vec![Section {
                badge: Some(if has {
                    ("Có khóa luận".into(), Tone::Good)
                } else {
                    ("Chưa có khóa luận".into(), Tone::Neutral)
                }),
                note: note(v, "message"),
                ..section("Khóa luận tốt nghiệp")
            }]
        }
        Tab::DangKyXetTotNghiep => {
            let d = &v["data"];
            let can = d["canRegister"].as_bool().unwrap_or(false);
            vec![
                Section {
                    badge: Some(if d["alreadyRegistered"].as_bool().unwrap_or(false) {
                        ("Đã đăng ký".into(), Tone::Good)
                    } else if can {
                        ("Có thể đăng ký".into(), Tone::Warn)
                    } else {
                        ("Chưa đủ điều kiện đăng ký".into(), Tone::Neutral)
                    }),
                    rows: vec![
                        ("Đợt xét".into(), text(&d["config"]["periodLabel"])),
                        ("Từ ngày".into(), text(&d["config"]["startDate"])),
                        ("Đến ngày".into(), text(&d["config"]["endDate"])),
                        ("Đang trong đợt".into(), text(&d["inRegistrationPeriod"])),
                    ],
                    ..section("Đợt xét tốt nghiệp")
                },
                Section {
                    stats: vec![
                        ("GPA".into(), text(&d["studentInfo"]["gpa"])),
                        (
                            "Tín chỉ tích lũy".into(),
                            format!(
                                "{} / {}",
                                text(&d["studentInfo"]["passedCredits"]),
                                text(&d["studentInfo"]["totalProgramCredits"])
                            ),
                        ),
                        (
                            "Điểm rèn luyện".into(),
                            text(&d["studentInfo"]["trainingScore"]),
                        ),
                    ],
                    ..section("Kết quả học tập")
                },
                Section {
                    tables: vec![table(
                        &["Điều kiện", "Tình trạng", "Ghi chú"],
                        &[0.45, 0.25, 0.3],
                        rows_of(d, "conditions", &["name", "status", "note"]),
                    )],
                    empty: Some("Chưa có điều kiện nào.".into()),
                    ..section("Điều kiện xét tốt nghiệp")
                },
                Section {
                    tables: vec![table(
                        &["Mục", "Tình trạng", "Đạt", "Hướng dẫn"],
                        &[0.28, 0.2, 0.1, 0.42],
                        rows_of(d, "debts", &["label", "statusText", "ok", "hint"]),
                    )],
                    empty: Some("Không có mục nào.".into()),
                    ..section("Công nợ & thủ tục")
                },
                Section {
                    tables: vec![table(
                        &["Loại", "Điểm", "Ngày thi", "Chuẩn đầu ra"],
                        &[0.3, 0.2, 0.25, 0.25],
                        rows_of(
                            d,
                            "foreignLanguage.items",
                            &["type", "score", "testDate", "outputStandard"],
                        ),
                    )],
                    empty: Some("Chưa có chứng chỉ ngoại ngữ.".into()),
                    ..section("Ngoại ngữ")
                },
            ]
        }
        Tab::HocPhi => tuition_sections(v),
        Tab::LichThi => exam_sections(v, today),
        Tab::LichCoiThi => vec![
            Section {
                items: chips(v, "items"),
                empty: Some("Bạn không có lịch coi thi.".into()),
                ..section("Lịch coi thi")
            },
            Section {
                items: chips(v, "periods"),
                ..section("Đợt coi thi")
            },
        ],
        _ => Vec::new(),
    };
    if let Some(error) = note(v, "error") {
        out.insert(
            0,
            Section {
                note: Some(error),
                ..section("Thông báo từ cổng")
            },
        );
    }
    out
}

// ---- Page ---------------------------------------------------------------------------------

#[derive(Default)]
struct TabState {
    sections: Option<Vec<Section>>,
    loading: bool,
    error: Option<String>,
    request_id: u64,
}

pub struct PortalPage {
    tab: Tab,
    tabs: HashMap<Tab, TabState>,
    palette: Palette,
    notices: NoticeFeed,
    article: Option<ArticleView>,
    /// Downloaded article images by URL (kept until logout).
    images: HashMap<String, ImageState>,
}

/// Categories that always get a chip, even when none of the loaded posts carries them.
/// `thong-bao` is the parent of the other notice categories (general notices).
const PINNED_CATEGORIES: &[(&str, &str)] = &[
    ("thong-bao", "Thông báo chung"),
    ("thong-bao-nghi-bu", "Thông báo Nghỉ - Bù"),
];

#[derive(Default)]
struct NoticeFeed {
    items: Vec<FeedItem>,
    total: Option<u64>,
    page: u32,
    /// Size of the last page received (decides "load more" when the total is unknown).
    last_len: usize,
    /// Selected category slug (`None` = all); filtering is done by the server.
    category: Option<String>,
    /// `(slug, name)` chips, most frequent first.
    categories: Vec<(String, String)>,
    loading: bool,
    error: Option<String>,
    request_id: u64,
}

impl NoticeFeed {
    fn has_more(&self) -> bool {
        match self.total {
            Some(total) => (self.items.len() as u64) < total,
            None => self.last_len >= announcements::PAGE_SIZE as usize,
        }
    }

    /// Pinned categories first, then the ones seen in the loaded posts.
    fn chips(&self) -> Vec<(String, String)> {
        let pinned = PINNED_CATEGORIES
            .iter()
            .map(|(s, n)| ((*s).to_owned(), (*n).to_owned()));
        pinned
            .clone()
            .chain(
                self.categories
                    .iter()
                    .filter(|(s, _)| !pinned.clone().any(|(p, _)| p == *s))
                    .cloned(),
            )
            .collect()
    }

    /// Keeps the chip list stable while filtering: it is rebuilt only from unfiltered pages.
    fn update_categories(&mut self, rebuild: bool) {
        if rebuild {
            let mut counts: Vec<((String, String), usize)> = Vec::new();
            for tag in self.items.iter().flat_map(|i| &i.tags) {
                match counts.iter_mut().find(|(t, _)| t == tag) {
                    Some((_, n)) => *n += 1,
                    None => counts.push((tag.clone(), 1)),
                }
            }
            counts.sort_by(|a, b| b.1.cmp(&a.1));
            self.categories = counts.into_iter().map(|(t, _)| t).take(12).collect();
        }
    }
}

enum ImageState {
    Loading,
    /// Image and its display width in pixels.
    Ready(Arc<Image>, f32),
    Failed,
}

/// Widest an article image is drawn (it is clipped, not rescaled, in narrower windows).
const MAX_IMAGE_WIDTH: f32 = 640.0;
const MAX_IMAGES_PER_ARTICLE: usize = 12;

struct ArticleView {
    slug: String,
    title: String,
    loading: bool,
    error: Option<String>,
    data: Option<Article>,
    request_id: u64,
}

impl PortalPage {
    pub fn new(_: &mut Context<Self>) -> Self {
        Self {
            tab: Tab::default(),
            tabs: HashMap::new(),
            palette: Palette::default(),
            notices: NoticeFeed::default(),
            article: None,
            images: HashMap::new(),
        }
    }

    /// Called by the sidebar on every render; does nothing unless the theme actually changed.
    pub fn set_theme(&mut self, theme: &ThemeConfig) {
        self.palette = Palette::from_theme(theme);
    }

    pub fn is_loading(&self) -> bool {
        self.notices.loading || self.tabs.values().any(|s| s.loading)
    }

    /// Show `tab` and (re)load its data.
    pub fn show(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.tab = tab;
        self.article = None;
        if tab == Tab::ThongBao {
            self.notices.category = None;
            self.load_notices(true, cx);
            return;
        }
        let state = self.tabs.entry(tab).or_default();
        if state.loading {
            cx.notify();
            return;
        }
        state.loading = true;
        state.error = None;
        state.request_id = state.request_id.wrapping_add(1);
        let request_id = state.request_id;
        cx.notify();

        let receiver = auth::run_on_tokio(portal_pages::fetch(tab));
        cx.spawn(async move |this, cx| {
            let result = match receiver {
                Ok(receiver) => receiver
                    .await
                    .unwrap_or_else(|_| Err(anyhow!("portal network worker stopped unexpectedly"))),
                Err(error) => Err(error),
            };
            let _ = this.update(cx, |this, cx| {
                let state = this.tabs.entry(tab).or_default();
                if state.request_id != request_id {
                    return;
                }
                state.loading = false;
                match result {
                    Ok(data) => state.sections = Some(sections(tab, &data)),
                    Err(error) => state.error = Some(format!("{error:#}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn open_article(&mut self, slug: String, title: String, cx: &mut Context<Self>) {
        let request_id = self
            .article
            .as_ref()
            .map_or(1, |a| a.request_id.wrapping_add(1));
        self.article = Some(ArticleView {
            slug: slug.clone(),
            title,
            loading: true,
            error: None,
            data: None,
            request_id,
        });
        cx.notify();
        let receiver = auth::run_on_tokio(async move { article::fetch(&slug).await });
        cx.spawn(async move |this, cx| {
            let result = match receiver {
                Ok(receiver) => receiver
                    .await
                    .unwrap_or_else(|_| Err(anyhow!("portal network worker stopped unexpectedly"))),
                Err(error) => Err(error),
            };
            let _ = this.update(cx, |this, cx| {
                let Some(view) = this.article.as_mut().filter(|a| a.request_id == request_id)
                else {
                    return;
                };
                view.loading = false;
                match result {
                    Ok(data) => {
                        let urls: Vec<String> = data
                            .blocks
                            .iter()
                            .filter_map(|b| match b {
                                Block::Image(u) if article::is_uit_image_url(u) => Some(u.clone()),
                                _ => None,
                            })
                            .take(MAX_IMAGES_PER_ARTICLE)
                            .collect();
                        view.data = Some(data);
                        this.load_images(urls, cx);
                    }
                    Err(error) => view.error = Some(format!("{error:#}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn load_notices(&mut self, reset: bool, cx: &mut Context<Self>) {
        let feed = &mut self.notices;
        if feed.loading && !reset {
            return;
        }
        if reset {
            feed.items.clear();
            feed.total = None;
            feed.page = 0;
            feed.last_len = 0;
        }
        feed.loading = true;
        feed.error = None;
        feed.request_id = feed.request_id.wrapping_add(1);
        let (request_id, page, category) = (feed.request_id, feed.page + 1, feed.category.clone());
        cx.notify();
        let receiver =
            auth::run_on_tokio(
                async move { announcements::fetch(category.as_deref(), page).await },
            );
        cx.spawn(async move |this, cx| {
            let result = match receiver {
                Ok(receiver) => receiver
                    .await
                    .unwrap_or_else(|_| Err(anyhow!("portal network worker stopped unexpectedly"))),
                Err(error) => Err(error),
            };
            let _ = this.update(cx, |this, cx| {
                let feed = &mut this.notices;
                if feed.request_id != request_id {
                    return;
                }
                feed.loading = false;
                let parsed = result.and_then(|v| {
                    parse_feed(&v)
                        .ok_or_else(|| anyhow!("Không đọc được danh sách thông báo từ cổng."))
                });
                match parsed {
                    Ok((items, total)) => {
                        feed.page = page;
                        feed.last_len = items.len();
                        if total.is_some() {
                            feed.total = total;
                        }
                        for item in items {
                            let seen = item.slug.is_some()
                                && feed.items.iter().any(|x| x.slug == item.slug);
                            if !seen {
                                feed.items.push(item);
                            }
                        }
                        let rebuild = feed.category.is_none() && page == 1;
                        feed.update_categories(rebuild);
                    }
                    Err(error) => feed.error = Some(format!("{error:#}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn set_notice_category(&mut self, category: Option<String>, cx: &mut Context<Self>) {
        if self.notices.category != category {
            self.notices.category = category;
            self.load_notices(true, cx);
        }
    }

    fn load_images(&mut self, urls: Vec<String>, cx: &mut Context<Self>) {
        for url in urls {
            if self.images.contains_key(&url) {
                continue;
            }
            self.images.insert(url.clone(), ImageState::Loading);
            let fetch_url = url.clone();
            let receiver =
                auth::run_on_tokio(async move { article::fetch_image(&fetch_url).await });
            cx.spawn(async move |this, cx| {
                let loaded = match receiver {
                    Ok(receiver) => receiver.await.ok().and_then(Result::ok),
                    Err(_) => None,
                };
                let _ = this.update(cx, |this, cx| {
                    let state = loaded
                        .and_then(|l| {
                            let format = match l.format {
                                image::ImageFormat::Png => ImageFormat::Png,
                                image::ImageFormat::Jpeg => ImageFormat::Jpeg,
                                image::ImageFormat::WebP => ImageFormat::Webp,
                                image::ImageFormat::Gif => ImageFormat::Gif,
                                image::ImageFormat::Bmp => ImageFormat::Bmp,
                                _ => return None,
                            };
                            let width = (l.width as f32).min(MAX_IMAGE_WIDTH);
                            Some(ImageState::Ready(
                                Arc::new(Image::from_bytes(format, l.bytes)),
                                width,
                            ))
                        })
                        .unwrap_or(ImageState::Failed);
                    this.images.insert(url, state);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.tabs.clear();
        self.article = None;
        self.images.clear();
        self.notices = NoticeFeed::default();
        cx.notify();
    }
}

fn card(p: Palette) -> gpui::Div {
    div()
        .w_full()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(12.0))
        .p(px(18.0))
        .bg(rgba(crate::ui_config::surface_rgba(p.panel)))
        .border_1()
        .border_color(rgb(p.border))
        .rounded(px(8.0))
}

fn badge(p: Palette, text: &str, tone: Tone) -> gpui::Div {
    let color = p.tone(tone);
    div()
        .flex_shrink_0()
        .px(px(10.0))
        .py(px(3.0))
        .rounded(px(999.0))
        .bg(rgba((color << 8) | 0x26))
        .border_1()
        .border_color(rgba((color << 8) | 0x66))
        .text_size(px(12.0))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(rgb(color))
        .child(text.to_owned())
}

fn stat_tile(p: Palette, label: &str, value: &str) -> gpui::Div {
    div()
        .flex_1()
        .min_w(px(140.0))
        .flex()
        .flex_col()
        .gap(px(4.0))
        .p(px(12.0))
        .bg(rgb(p.tile))
        .border_1()
        .border_color(rgb(p.border))
        .rounded(px(6.0))
        .child(
            div()
                .text_size(px(12.0))
                .text_color(rgb(p.muted))
                .child(label.to_owned()),
        )
        .child(
            div()
                .text_size(px(18.0))
                .font_weight(gpui::FontWeight::BOLD)
                .child(value.to_owned()),
        )
}

fn table_cell(p: Palette, frac: f32, c: &Cell) -> gpui::AnyElement {
    let main = div().text_size(px(13.0)).child(c.main.clone());
    let main = match &c.link {
        Some(url) => {
            let url = url.clone();
            main.id(gpui::SharedString::from(url.clone()))
                .cursor_pointer()
                .text_color(rgb(p.accent))
                .hover(|s| s.underline())
                .on_click(move |_, _, cx| cx.open_url(&url))
                .into_any_element()
        }
        None => main.into_any_element(),
    };
    div()
        .w(relative(frac))
        .flex_shrink_0()
        .min_w(px(0.0))
        .px(px(8.0))
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(main)
        .children(
            c.sub
                .clone()
                .map(|s| div().text_size(px(11.0)).text_color(rgb(p.muted)).child(s)),
        )
        .into_any_element()
}

fn render_table(p: Palette, t: &Table) -> gpui::Div {
    let weights = |i: usize| {
        t.weights
            .get(i)
            .copied()
            .unwrap_or(1.0 / t.headers.len().max(1) as f32)
    };
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .children(t.title.clone().map(|title| {
            div()
                .pt(px(4.0))
                .text_size(px(13.0))
                .font_weight(gpui::FontWeight::BOLD)
                .child(title)
        }))
        .child(
            div()
                .w_full()
                .flex()
                .py(px(6.0))
                .border_b_1()
                .border_color(rgb(p.border))
                .children(t.headers.iter().enumerate().map(|(i, h)| {
                    div()
                        .w(relative(weights(i)))
                        .flex_shrink_0()
                        .min_w(px(0.0))
                        .px(px(8.0))
                        .text_size(px(11.0))
                        .text_color(rgb(p.muted))
                        .child(h.to_uppercase())
                })),
        )
        .children(t.rows.iter().enumerate().map(|(r, row)| {
            let hot = t.highlight == Some(r);
            div()
                .w_full()
                .flex()
                .py(px(8.0))
                .border_b_1()
                .border_color(rgb(p.border))
                .when(hot, |d| {
                    d.bg(rgba((p.accent << 8) | 0x14))
                        .border_l_2()
                        .border_color(rgb(p.accent))
                })
                .children(
                    row.iter()
                        .enumerate()
                        .map(|(i, c)| table_cell(p, weights(i), c)),
                )
        }))
        .when(t.rows.is_empty(), |d| {
            d.child(
                div()
                    .py(px(6.0))
                    .text_size(px(12.0))
                    .text_color(rgb(p.muted))
                    .child("Không có dữ liệu."),
            )
        })
}

fn tag_chip(p: Palette, label: &str) -> gpui::Div {
    div()
        .px(px(8.0))
        .py(px(2.0))
        .rounded(px(999.0))
        .bg(rgba((p.accent << 8) | 0x33))
        .text_size(px(11.0))
        .text_color(rgb(p.text))
        .child(label.to_owned())
}

fn rich_text(p: Palette, id: usize, runs: &[Run]) -> gpui::AnyElement {
    let mut text = String::new();
    let mut highlights = Vec::new();
    let mut ranges = Vec::new();
    let mut urls = Vec::new();
    for run in runs {
        let start = text.len();
        text.push_str(&run.text);
        let end = text.len();
        if start == end {
            continue;
        }
        let mut style = HighlightStyle::default();
        if run.bold {
            style.font_weight = Some(gpui::FontWeight::BOLD);
        }
        if run.italic {
            style.font_style = Some(FontStyle::Italic);
        }
        if let Some(url) = &run.link {
            style.color = Some(rgb(p.link).into());
            style.underline = Some(UnderlineStyle {
                thickness: px(1.0),
                color: None,
                wavy: false,
            });
            ranges.push(start..end);
            urls.push(url.clone());
        }
        if style != HighlightStyle::default() {
            highlights.push((start..end, style));
        }
    }
    InteractiveText::new(
        ("article-text", id),
        StyledText::new(text).with_highlights(highlights),
    )
    .on_click(ranges, move |i, _, cx| cx.open_url(&urls[i]))
    .into_any_element()
}

fn render_block(
    p: Palette,
    idx: usize,
    b: &Block,
    images: &HashMap<String, ImageState>,
) -> gpui::AnyElement {
    match b {
        Block::Heading(level, t) => div()
            .pt(px(8.0))
            .text_size(px(match level {
                1 => 22.0,
                2 => 19.0,
                3 => 17.0,
                _ => 15.0,
            }))
            .font_weight(gpui::FontWeight::BOLD)
            .child(t.clone())
            .into_any_element(),
        Block::Para(runs) => div()
            .text_size(px(14.0))
            .child(rich_text(p, idx, runs))
            .into_any_element(),
        Block::Item(marker, runs) => div()
            .flex()
            .gap(px(8.0))
            .pl(px(10.0))
            .text_size(px(14.0))
            .child(
                div()
                    .w(px(20.0))
                    .flex_shrink_0()
                    .text_color(rgb(p.muted))
                    .child(marker.clone()),
            )
            .child(div().flex_1().min_w(px(0.0)).child(rich_text(p, idx, runs)))
            .into_any_element(),
        Block::Quote(runs) => div()
            .pl(px(12.0))
            .border_l_2()
            .border_color(rgb(p.accent))
            .text_size(px(14.0))
            .text_color(rgb(p.muted))
            .child(rich_text(p, idx, runs))
            .into_any_element(),
        Block::Table(rows) => div()
            .w_full()
            .flex()
            .flex_col()
            .border_1()
            .border_color(rgb(p.border))
            .rounded(px(6.0))
            .overflow_hidden()
            .children(rows.iter().enumerate().map(|(r, row)| {
                div()
                    .w_full()
                    .flex()
                    .when(r == 0, |d| {
                        d.bg(rgb(p.tile)).font_weight(gpui::FontWeight::SEMIBOLD)
                    })
                    .when(r > 0, |d| d.border_t_1().border_color(rgb(p.border)))
                    .children(row.iter().map(|c| {
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .px(px(10.0))
                            .py(px(6.0))
                            .text_size(px(13.0))
                            .child(c.clone())
                    }))
            }))
            .into_any_element(),
        Block::Image(url) => {
            let url = url.clone();
            match images.get(&url) {
                Some(ImageState::Ready(image, width)) => {
                    return div()
                        .id(("article-image", idx))
                        .w_full()
                        .overflow_hidden()
                        .cursor_pointer()
                        .on_click(move |_, _, cx| cx.open_url(&url))
                        .child(
                            img(image.clone())
                                .w(px(*width))
                                .rounded(px(6.0))
                                .object_fit(ObjectFit::Contain),
                        )
                        .into_any_element();
                }
                Some(ImageState::Loading) => {
                    return div()
                        .text_size(px(12.0))
                        .text_color(rgb(p.muted))
                        .child("Đang tải ảnh...")
                        .into_any_element();
                }
                _ => {}
            }
            div()
                .id(("article-image", idx))
                .w_full()
                .px(px(12.0))
                .py(px(10.0))
                .bg(rgb(p.tile))
                .border_1()
                .border_color(rgb(p.border))
                .rounded(px(6.0))
                .text_size(px(13.0))
                .text_color(rgb(p.link))
                .cursor_pointer()
                .on_click(move |_, _, cx| cx.open_url(&url))
                .child("Hình ảnh trong bài viết — nhấn để mở")
                .into_any_element()
        }
        Block::Rule => div()
            .w_full()
            .h(px(1.0))
            .bg(rgb(p.border))
            .into_any_element(),
    }
}

fn render_article(
    p: Palette,
    view: &ArticleView,
    images: &HashMap<String, ImageState>,
    cx: &mut Context<PortalPage>,
) -> gpui::Stateful<gpui::Div> {
    let url = article::article_url(&view.slug);
    let data = view.data.as_ref();
    let button = |id: &'static str, label: &'static str| {
        div()
            .id(id)
            .px(px(12.0))
            .py(px(6.0))
            .rounded(px(8.0))
            .bg(rgb(p.tile))
            .border_1()
            .border_color(rgb(p.border))
            .text_size(px(13.0))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(p.border)))
            .child(label)
    };
    let status = if view.loading {
        Some(("Đang tải bài viết...".to_owned(), p.muted))
    } else {
        view.error.clone().map(|e| (e, p.bad))
    };
    div()
        .id("portal-article")
        .w_full()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(14.0))
        .font_family("Be Vietnam Pro")
        .text_color(rgb(p.text))
        .child(
            card(p)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .child(button("article-back", "← Danh sách thông báo").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.article = None;
                                cx.notify();
                            }),
                        ))
                        .child(
                            button("article-web", "Mở trên web")
                                .on_click(move |_, _, cx| cx.open_url(&url)),
                        ),
                )
                .child(
                    div()
                        .text_size(px(20.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .child(data.map_or_else(|| view.title.clone(), |a| a.title.clone())),
                )
                .children(data.filter(|a| !a.tags.is_empty()).map(|a| {
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(6.0))
                        .children(a.tags.iter().map(|t| tag_chip(p, t)))
                }))
                .children(data.map(|a| {
                    let meta = [Some(a.date.clone()), a.department.clone()]
                        .into_iter()
                        .flatten()
                        .filter(|m| !m.is_empty())
                        .collect::<Vec<_>>()
                        .join("  ·  ");
                    div()
                        .text_size(px(12.0))
                        .text_color(rgb(p.muted))
                        .child(meta)
                }))
                .children(status.map(|(msg, color)| {
                    div().text_size(px(13.0)).text_color(rgb(color)).child(msg)
                })),
        )
        .children(data.filter(|a| !a.blocks.is_empty()).map(|a| {
            card(p).gap(px(10.0)).children(
                a.blocks
                    .iter()
                    .enumerate()
                    .map(|(i, b)| render_block(p, i, b, images)),
            )
        }))
        .children(data.filter(|a| a.blocks.is_empty()).map(|_| {
            card(p).child(
                div()
                    .text_color(rgb(p.muted))
                    .child("Bài viết không có nội dung."),
            )
        }))
}

fn render_notices(
    p: Palette,
    feed: &NoticeFeed,
    cx: &mut Context<PortalPage>,
) -> gpui::Stateful<gpui::Div> {
    let button = |id: &'static str, label: String| {
        div()
            .id(id)
            .px(px(14.0))
            .py(px(7.0))
            .rounded(px(8.0))
            .bg(rgb(p.tile))
            .border_1()
            .border_color(rgb(p.border))
            .text_size(px(13.0))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(p.border)))
            .child(label)
    };
    let status = if feed.loading {
        Some(("Đang tải thông báo...".to_owned(), p.muted))
    } else if let Some(e) = &feed.error {
        Some((e.clone(), p.bad))
    } else {
        Some((
            match feed.total {
                Some(t) => format!("Đang hiển thị {} / {t} bài", feed.items.len()),
                None => format!("Đang hiển thị {} bài", feed.items.len()),
            },
            p.muted,
        ))
    };

    let chip = |id: String, label: String, value: Option<String>, cx: &mut Context<PortalPage>| {
        let active = feed.category == value;
        div()
            .id(gpui::SharedString::from(id))
            .px(px(12.0))
            .py(px(5.0))
            .rounded(px(999.0))
            .border_1()
            .border_color(rgb(if active { p.accent } else { p.border }))
            .bg(rgb(if active { p.accent } else { p.tile }))
            .text_color(rgb(if active { p.on_accent } else { p.text }))
            .text_size(px(12.0))
            .cursor_pointer()
            .on_click(
                cx.listener(move |this, _, _, cx| this.set_notice_category(value.clone(), cx)),
            )
            .child(label)
    };
    let mut chips = vec![chip("notice-tag-all".into(), "Tất cả".into(), None, cx)];
    for (i, (slug, name)) in feed.chips().iter().enumerate() {
        chips.push(chip(
            format!("notice-tag-{i}"),
            name.clone(),
            Some(slug.clone()),
            cx,
        ));
    }

    let today = Local::now().date_naive();
    let mut rows: Vec<gpui::AnyElement> = Vec::new();
    let mut last_day: Option<Option<NaiveDate>> = None;
    for (i, f) in feed.items.iter().enumerate() {
        if last_day != Some(f.day) {
            last_day = Some(f.day);
            rows.push(
                div()
                    .pt(px(if rows.is_empty() { 0.0 } else { 8.0 }))
                    .text_size(px(12.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(p.muted))
                    .child(
                        f.day
                            .map_or_else(|| "Không rõ ngày".to_owned(), |d| day_label(d, today)),
                    )
                    .into_any_element(),
            );
        }
        let extra = f.tags.len().saturating_sub(3);
        let row = div()
            .id(gpui::SharedString::from(format!("notice-{i}")))
            .w_full()
            .flex()
            .items_start()
            .justify_between()
            .gap(px(14.0))
            .px(px(14.0))
            .py(px(11.0))
            .bg(rgb(p.tile))
            .border_1()
            .border_color(rgb(if f.featured { p.accent } else { p.border }))
            .rounded(px(8.0))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .children(f.featured.then(|| badge(p, "Nổi bật", Tone::Warn)))
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child(f.title.clone()),
                            ),
                    )
                    .when(!f.tags.is_empty() || f.meta.is_some(), |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(6.0))
                                .children(f.tags.iter().take(3).map(|(_, n)| tag_chip(p, n)))
                                .children((extra > 0).then(|| tag_chip(p, &format!("+{extra}"))))
                                .children(f.meta.clone().map(|m| {
                                    div().text_size(px(12.0)).text_color(rgb(p.muted)).child(m)
                                })),
                        )
                    }),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(px(12.0))
                    .text_color(rgb(p.muted))
                    .child(f.time.clone()),
            );
        rows.push(match &f.slug {
            Some(slug) => {
                let (slug, title) = (slug.clone(), f.title.clone());
                row.cursor_pointer()
                    .hover(|s| s.bg(rgb(p.border)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_article(slug.clone(), title.clone(), cx)
                    }))
                    .into_any_element()
            }
            None => row.into_any_element(),
        });
    }
    let more = feed.has_more() && !feed.items.is_empty();
    let empty = !feed.loading && feed.error.is_none() && feed.items.is_empty();

    div()
        .id("portal-notices")
        .w_full()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(14.0))
        .font_family("Be Vietnam Pro")
        .text_color(rgb(p.text))
        .child(
            card(p)
                .child(
                    div()
                        .text_size(px(20.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .child("Thông báo"),
                )
                .children(status.map(|(msg, color)| {
                    div().text_size(px(13.0)).text_color(rgb(color)).child(msg)
                })),
        )
        .child(
            card(p)
                .child(div().flex().flex_wrap().gap(px(8.0)).children(chips))
                .children(rows)
                .children(empty.then(|| {
                    div()
                        .text_size(px(13.0))
                        .text_color(rgb(p.muted))
                        .child("Không có thông báo nào.")
                }))
                .children(more.then(|| {
                    div().flex().justify_center().pt(px(6.0)).child(
                        button(
                            "notice-more",
                            if feed.loading {
                                "Đang tải...".into()
                            } else {
                                "Tải thêm".into()
                            },
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.load_notices(false, cx))),
                    )
                })),
        )
}

fn render_section(p: Palette, s: &Section) -> gpui::Div {
    card(p)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .text_size(px(16.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .child(s.title.clone()),
                )
                .children(s.badge.as_ref().map(|(t, tone)| badge(p, t, *tone))),
        )
        .children(
            s.note
                .clone()
                .map(|n| div().text_size(px(13.0)).text_color(rgb(p.muted)).child(n)),
        )
        .when(!s.stats.is_empty(), |d| {
            d.child(
                div()
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .gap(px(10.0))
                    .children(s.stats.iter().map(|(l, v)| stat_tile(p, l, v))),
            )
        })
        .children(s.rows.iter().map(|(label, value)| {
            div()
                .flex()
                .justify_between()
                .gap(px(12.0))
                .text_size(px(13.0))
                .child(div().text_color(rgb(p.muted)).child(label.clone()))
                .child(div().child(value.clone()))
        }))
        .children(
            s.tables
                .iter()
                .filter(|t| !t.rows.is_empty())
                .map(|t| render_table(p, t)),
        )
        .children(s.items.iter().map(|fields| {
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .gap_x(px(18.0))
                .gap_y(px(4.0))
                .p(px(10.0))
                .border_1()
                .border_color(rgb(p.border))
                .rounded(px(6.0))
                .text_size(px(13.0))
                .children(fields.iter().map(|(label, value)| {
                    div()
                        .flex()
                        .gap(px(6.0))
                        .child(div().text_color(rgb(p.muted)).child(format!("{label}:")))
                        .child(div().child(value.clone()))
                }))
        }))
        .when(s.is_empty(), |this| {
            this.child(
                div().text_size(px(13.0)).text_color(rgb(p.muted)).child(
                    s.empty
                        .clone()
                        .unwrap_or_else(|| "Không có dữ liệu.".into()),
                ),
            )
        })
}

impl Render for PortalPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        if let Some(view) = &self.article {
            return render_article(p, view, &self.images, cx).into_any_element();
        }
        if self.tab == Tab::ThongBao {
            return render_notices(p, &self.notices, cx).into_any_element();
        }
        let state = self.tabs.get(&self.tab);
        let status = match state {
            Some(s) if s.loading => Some(("Đang tải dữ liệu...".to_owned(), p.muted)),
            Some(s) => s.error.clone().map(|e| (e, p.bad)),
            None => None,
        };
        div()
            .id("portal-page")
            .w_full()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap(px(14.0))
            .font_family("Be Vietnam Pro")
            .text_color(rgb(p.text))
            .child(
                card(p)
                    .child(
                        div()
                            .text_size(px(20.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .child(self.tab.label()),
                    )
                    .children(status.map(|(msg, color)| {
                        div().text_size(px(13.0)).text_color(rgb(color)).child(msg)
                    })),
            )
            .children(
                state
                    .and_then(|s| s.sections.as_ref())
                    .into_iter()
                    .flatten()
                    .map(|s| render_section(p, s)),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn titles(s: &[Section]) -> Vec<&str> {
        s.iter().map(|s| s.title.as_str()).collect()
    }

    fn day(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn every_handled_tab_maps_empty_data_without_panicking() {
        for tab in crate::tabs::SECTIONS
            .iter()
            .flat_map(|(_, tabs)| tabs.iter().copied())
        {
            let n = portal_pages::endpoints(tab).len();
            let data = vec![json!({}); n];
            let out = sections(tab, &data);
            assert_eq!(out.is_empty(), n == 0, "{tab:?}");
        }
    }

    #[test]
    fn palette_follows_theme_and_darkens_tones_on_light_surfaces() {
        let mut theme = ThemeConfig::default();
        theme.surface_background = crate::ui_config::HexColor::new(0xffffff);
        theme.text_primary = crate::ui_config::HexColor::new(0x0f172a);
        let light = Palette::from_theme(&theme);
        assert_eq!((light.panel, light.text), (0xffffff, 0x0f172a));
        assert_ne!(light.good, Palette::default().good);
        assert_eq!(
            Palette::default().panel,
            ThemeConfig::default().surface_background.as_u32()
        );
    }

    #[test]
    fn feed_items_carry_slug_tags_day_and_reject_odd_slugs() {
        let v = json!({"total": 40, "items": [
            {"slug": "thong-bao-1", "title": "Nghỉ lớp A", "category_slugs": ["nghi-bu", "dhcq"], "category_names": ["Nghỉ - Bù", "ĐHCQ"], "department_name": "", "publish_date": "2026-12-18T04:56:34Z", "is_featured": true},
            {"slug": "a/../b?x=1", "title": "Bài lạ", "category_slugs": [], "category_names": [], "publish_date": "bad"}]});
        let (items, total) = parse_feed(&v).unwrap();
        assert_eq!(total, Some(40));
        assert_eq!(items[0].slug.as_deref(), Some("thong-bao-1"));
        assert_eq!(items[0].tags[1], ("dhcq".to_owned(), "ĐHCQ".to_owned()));
        assert!(items[0].featured && items[0].meta.is_none());
        assert!(items[0].day.is_some() && items[0].time.len() == 5);
        assert_eq!(items[1].slug, None);
        assert_eq!((items[1].day, items[1].time.as_str()), (None, ""));
        assert!(parse_feed(&json!({})).is_none());
    }

    #[test]
    fn day_labels_are_relative_then_dated() {
        let today = day("2026-12-18");
        assert_eq!(day_label(today, today), "Hôm nay");
        assert_eq!(day_label(day("2026-12-17"), today), "Hôm qua");
        assert_eq!(day_label(day("2026-12-14"), today), "Thứ Hai, 14/12/2026");
    }

    #[test]
    fn general_notices_chip_is_pinned_and_not_duplicated() {
        let mut f = NoticeFeed::default();
        f.categories = vec![
            ("dai-hoc-chinh-quy".into(), "Đại học chính quy".into()),
            ("thong-bao".into(), "Thông báo chung".into()),
        ];
        let chips = f.chips();
        assert_eq!(
            chips[0],
            ("thong-bao".to_owned(), "Thông báo chung".to_owned())
        );
        assert_eq!(chips.iter().filter(|(s, _)| s == "thong-bao").count(), 1);
        assert_eq!(chips.last().unwrap().0, "dai-hoc-chinh-quy");
    }

    #[test]
    fn notice_feed_knows_when_more_pages_exist() {
        let mut f = NoticeFeed::default();
        f.items = vec![FeedItem::default(); 20];
        f.total = Some(35);
        assert!(f.has_more());
        f.total = Some(20);
        assert!(!f.has_more());
        f.total = None;
        f.last_len = 20;
        assert!(f.has_more());
        f.last_len = 7;
        assert!(!f.has_more());
    }

    #[test]
    fn money_formats_with_dots_and_leaves_text_alone() {
        assert_eq!(vnd(7_800_000), "7.800.000 ₫");
        assert_eq!(vnd(0), "0 ₫");
        assert_eq!(money(&json!("7800000")), "7.800.000 ₫");
        assert_eq!(money(&json!("7,800,000")), "7.800.000 ₫");
        assert_eq!(money(&json!(1500)), "1.500 ₫");
        assert_eq!(money(&json!("Miễn phí")), "Miễn phí");
        assert_eq!(money(&json!("")), "—");
    }

    #[test]
    fn exams_split_into_upcoming_sorted_and_past_with_labels() {
        let exam = |d: &str, t: &str, name: &str| {
            json!({"date": d, "weekday": "Thứ 2", "shift": "1", "start_time": t, "end_time": "09:30",
                "subject_name": name, "subject_code": "IT1", "section_class_code": "IT1.P1", "room": "B1.2",
                "examination": "final_term", "format": "essay", "note": "KHÔNG Vắng thi_Ai_01/01/2026 10:00:00"})
        };
        let v = json!({"items": [exam("20/06/2026", "07:30", "B"), exam("01/01/2026", "07:30", "Old"),
                                 exam("10/06/2026", "07:30", "A")]});
        let out = sections_at(Tab::LichThi, &[v], day("2026-06-01"));
        assert_eq!(titles(&out), ["Tổng quan", "Sắp tới", "Đã thi"]);
        assert_eq!(out[0].stats[1], ("Sắp tới".into(), "2".into()));
        assert!(out[0].note.as_deref().unwrap().contains("còn 9 ngày"));
        let upcoming = &out[1].tables[0];
        assert_eq!(upcoming.rows[0][2].main, "A");
        assert_eq!(upcoming.rows[1][2].main, "B");
        assert_eq!(upcoming.highlight, Some(0));
        assert_eq!(upcoming.rows[0][4], cell2("Cuối kỳ", "Tự luận"));
        // The raw system note (with a person's name) is never shown.
        assert!(!format!("{out:?}").contains("Ai_"));
    }

    #[test]
    fn exam_without_any_row_shows_the_empty_message() {
        let out = sections_at(Tab::LichThi, &[json!({"items": []})], day("2026-06-01"));
        assert_eq!(titles(&out), ["Tổng quan"]);
        assert_eq!(out[0].stats[0].1, "0");
    }

    #[test]
    fn tuition_summarizes_debt_and_each_period() {
        let rec = |paid: &str, remaining: &str, status: &str| {
            json!({"period": "Học kỳ 1/2025-2026", "tuition_amount": "7800000", "must_be_paid": "7800000",
                "paid": paid, "remaining": remaining, "reduction_amount": "0", "payment_status": status,
                "payment_status_label": "Đã đóng đủ", "tuition_credit_number": "20",
                "detail_ids": [{"subject_name": "CSDL", "subject_code": "IT004", "unit_price": "390000", "amount": "1560000"}],
                "payment_ids": [{"payment_time": "01/01/2026", "bank_name": "SHB", "amount": 7800000, "status": "done"}]})
        };
        let v = json!({"records": [rec("7800000", "0", "fully_paid"), rec("1000000", "6800000", "partial")]});
        let out = sections(Tab::HocPhi, &[v]);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0].badge, Some(("Còn nợ học phí".into(), Tone::Bad)));
        assert_eq!(
            out[0].stats[0],
            ("Tổng đã nộp".into(), "8.800.000 ₫".into())
        );
        assert_eq!(out[0].stats[1], ("Còn lại".into(), "6.800.000 ₫".into()));
        assert_eq!(out[1].badge.as_ref().unwrap().1, Tone::Good);
        assert_eq!(out[2].badge.as_ref().unwrap().1, Tone::Bad);
        assert_eq!(out[1].tables[0].rows[0][3].main, "390.000 ₫");
        assert_eq!(out[1].tables[1].rows[0][2].main, "7.800.000 ₫");
    }

    #[test]
    fn tuition_with_no_records_shows_the_empty_message() {
        let out = sections(Tab::HocPhi, &[json!({"records": []})]);
        assert_eq!(out.len(), 1);
        assert!(out[0].is_empty());
        assert!(out[0].empty.is_some());
    }

    #[test]
    fn scholarships_map_a_table_and_badge() {
        let v = json!({"scholarships": [{"name": "KKHT", "semester_label": "HK1", "year_name": "2025",
            "start_date": "01/01/2026", "end_date": "01/02/2026", "already_registered": false}]});
        let kkht = json!({"semester": "1", "year": "2025-2026", "can_register": true, "registered": false,
            "conditions": [{"name": "GPA", "condition": ">=8", "result": "Đạt"}], "history": []});
        let out = sections(Tab::HocBong, &[v, kkht]);
        assert_eq!(titles(&out), ["Học bổng", "Học bổng khuyến khích học tập"]);
        assert_eq!(out[0].tables[0].rows[0][0].main, "KKHT");
        assert_eq!(out[0].tables[0].rows[0][5].main, "Không");
        assert_eq!(out[1].badge, Some(("Có thể đăng ký".into(), Tone::Warn)));
        assert_eq!(out[1].tables[0].rows[0][0].main, "GPA");
    }

    #[test]
    fn health_check_lists_slots_and_outside_exam_evidence() {
        let main = json!({"tenDot": "Đợt 1", "daDangKy": false, "dangMo": true, "days": [{"ngay": "2026-03-01",
            "slots": [{"ca": "Sáng", "gio": "7h-8h", "conLai": 5, "het": false},
                      {"ca": "Chiều", "gio": "1h-2h", "conLai": 0, "het": true}]}]});
        let ev = json!({"daKham": true, "choDuyet": true, "minhChung": [], "conThieu": [{"ten": "Phiếu khám"}]});
        let out = sections(Tab::DangKyKhamSucKhoe, &[main.clone(), ev]);
        let slots = &out[1].tables[0];
        assert_eq!(slots.rows.len(), 2);
        assert_eq!(slots.rows[0][3].main, "Còn 5 chỗ");
        assert_eq!(slots.rows[1][3].main, "Hết chỗ");
        assert_eq!(out[0].badge, Some(("Đang mở đăng ký".into(), Tone::Warn)));
        assert!(titles(&out).contains(&"Minh chứng khám ngoài"));
        assert!(titles(&out).contains(&"Minh chứng còn thiếu"));
        let only_main = sections(Tab::DangKyKhamSucKhoe, &[main]);
        assert!(!only_main.iter().any(|s| s.title == "Minh chứng khám ngoài"));
    }

    #[test]
    fn portal_error_message_is_shown_first() {
        let v = json!({"history": [], "error": "Không có quyền"});
        let out = sections(Tab::PhucKhaoDiem, &[v]);
        assert_eq!(out[0].title, "Thông báo từ cổng");
        assert_eq!(out[0].note.as_deref(), Some("Không có quyền"));
    }

    #[test]
    fn parking_shows_fees_as_money() {
        let a = json!({"feeConfig": {"motorcycle": 100000, "bicycle": 50000}, "records": []});
        let b = json!({"enabled": true, "toi_da": 2, "xe": []});
        let out = sections(Tab::DangKyGuiXe, &[a, b]);
        assert_eq!(out[0].stats[0], ("Phí xe máy".into(), "100.000 ₫".into()));
        assert_eq!(out[2].stats[0], ("Số xe tối đa".into(), "2".into()));
    }
}
