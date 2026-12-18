#![allow(dead_code)]

use std::time::Duration;

use anyhow::{Context, Result, bail};
use reqwest::{
    Client, StatusCode,
    header::{ACCEPT, ACCEPT_LANGUAGE, CACHE_CONTROL, CONTENT_TYPE, COOKIE, PRAGMA, REFERER},
    redirect::Policy,
};
use serde::{Deserialize, Deserializer, Serialize};

use crate::api::auth;

const EXAM_SCHEDULE_URL: &str = "https://portal.uit.edu.vn/api/sv/exam-schedule";
const EXAM_SCHEDULE_REFERER: &str = "https://portal.uit.edu.vn/sinh-vien/lich-thi";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ExamFilter {
    #[default]
    All,
    Midterm,
    FinalTerm,
}

impl ExamFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Tất cả",
            Self::Midterm => "Giữa kỳ",
            Self::FinalTerm => "Cuối kỳ",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ExamScheduleRequest {
    pub academic: Vec<serde_json::Value>,
    pub year_name: String,
    pub examination: String,
    pub semester: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct ExamScheduleResponse {
    #[serde(default, deserialize_with = "deserialize_null_vec")]
    pub items: Vec<ExamScheduleItem>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct ExamScheduleItem {
    #[serde(default, deserialize_with = "deserialize_optional_u64")]
    pub id: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_optional_string")]
    pub stt: Option<String>,
    #[serde(default, deserialize_with = "deserialize_lossy_string")]
    pub subject_code: String,
    #[serde(default, deserialize_with = "deserialize_lossy_string")]
    pub subject_name: String,
    #[serde(default, deserialize_with = "deserialize_lossy_string")]
    pub section_class_id: String,
    #[serde(default, deserialize_with = "deserialize_lossy_string")]
    pub section_class_code: String,
    #[serde(default, deserialize_with = "deserialize_lossy_string")]
    pub format: String,
    #[serde(default, deserialize_with = "deserialize_lossy_string")]
    pub examination: String,
    #[serde(default, deserialize_with = "deserialize_optional_string")]
    pub shift: Option<String>,
    #[serde(default, deserialize_with = "deserialize_lossy_string")]
    pub start_time: String,
    #[serde(default, deserialize_with = "deserialize_lossy_string")]
    pub end_time: String,
    #[serde(default, deserialize_with = "deserialize_lossy_string")]
    pub weekday: String,
    #[serde(default, deserialize_with = "deserialize_lossy_string")]
    pub date: String,
    #[serde(default, deserialize_with = "deserialize_lossy_string")]
    pub room: String,
    #[serde(default, deserialize_with = "deserialize_lossy_string")]
    pub absent: String,
    #[serde(default, deserialize_with = "deserialize_lossy_string")]
    pub note: String,
    #[serde(default, alias = "nhom", deserialize_with = "deserialize_optional_string")]
    pub group: Option<String>,
}

fn deserialize_null_vec<'de, D>(
    deserializer: D,
) -> std::result::Result<Vec<ExamScheduleItem>, D::Error>
where
    D: Deserializer<'de>,
{
    let opt = Option::<Vec<ExamScheduleItem>>::deserialize(deserializer)?;
    Ok(opt.unwrap_or_default())
}

fn deserialize_optional_u64<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<u64>, D::Error>
where
    D: Deserializer<'de>,
{
    let value: Option<serde_json::Value> = Option::deserialize(deserializer)?;
    Ok(match value {
        Some(serde_json::Value::Number(n)) => n.as_u64(),
        Some(serde_json::Value::String(s)) => s.trim().parse::<u64>().ok(),
        _ => None,
    })
}

fn deserialize_optional_string<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let value: Option<serde_json::Value> = Option::deserialize(deserializer)?;
    Ok(match value {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::String(s)) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_owned())
            }
        }
        Some(serde_json::Value::Number(n)) => Some(n.to_string()),
        Some(other) => Some(other.to_string()),
    })
}

fn deserialize_lossy_string<'de, D>(deserializer: D) -> std::result::Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value: Option<serde_json::Value> = Option::deserialize(deserializer)?;
    Ok(match value {
        None | Some(serde_json::Value::Null) => String::new(),
        Some(serde_json::Value::String(s)) => s,
        Some(serde_json::Value::Number(n)) => n.to_string(),
        Some(serde_json::Value::Bool(b)) => b.to_string(),
        Some(other) => other.to_string(),
    })
}

pub fn semester_key(semester_id: u8) -> &'static str {
    match semester_id {
        1 => "semester_1",
        2 => "semester_2",
        _ => "semester_3",
    }
}

pub fn build_request(
    academic_year_start: i32,
    semester_id: u8,
    examination: &str,
) -> ExamScheduleRequest {
    ExamScheduleRequest {
        academic: Vec::new(),
        year_name: academic_year_start.to_string(),
        examination: examination.to_owned(),
        semester: semester_key(semester_id).to_owned(),
    }
}

pub async fn fetch_exam_schedule(
    academic_year_start: i32,
    semester_id: u8,
    filter: ExamFilter,
) -> Result<Vec<ExamScheduleItem>> {
    let session = auth::load_session()?
        .ok_or_else(|| anyhow::anyhow!("Không tìm thấy phiên đăng nhập UIT đã lưu"))?;
    fetch_exam_schedule_with_cookies(&session.cookies, academic_year_start, semester_id, filter)
        .await
}

pub async fn fetch_exam_schedule_with_cookies(
    cookies: &str,
    academic_year_start: i32,
    semester_id: u8,
    filter: ExamFilter,
) -> Result<Vec<ExamScheduleItem>> {
    let client = Client::builder()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(20))
        .build()
        .context("could not create the UIT exam-schedule client")?;

    match filter {
        ExamFilter::Midterm => {
            fetch_single_exam_type(&client, cookies, academic_year_start, semester_id, "midterm")
                .await
        }
        ExamFilter::FinalTerm => {
            fetch_single_exam_type(
                &client,
                cookies,
                academic_year_start,
                semester_id,
                "final_term",
            )
            .await
        }
        ExamFilter::All => {
            let (midterm, final_term) = tokio::join!(
                fetch_single_exam_type(
                    &client,
                    cookies,
                    academic_year_start,
                    semester_id,
                    "midterm",
                ),
                fetch_single_exam_type(
                    &client,
                    cookies,
                    academic_year_start,
                    semester_id,
                    "final_term",
                ),
            );

            match (midterm, final_term) {
                (Ok(mut mid), Ok(fin)) => {
                    mid.extend(fin);
                    Ok(mid)
                }
                (Err(err), Ok(fin)) => {
                    if is_auth_error(&err) {
                        return Err(err);
                    }
                    Ok(fin)
                }
                (Ok(mid), Err(err)) => {
                    if is_auth_error(&err) {
                        return Err(err);
                    }
                    Ok(mid)
                }
                (Err(mid_err), Err(fin_err)) => {
                    if is_auth_error(&fin_err) {
                        return Err(fin_err);
                    }
                    Err(mid_err)
                }
            }
        }
    }
}

fn is_auth_error(err: &anyhow::Error) -> bool {
    err.to_string().contains("Phiên đăng nhập UIT đã hết hạn")
}

async fn fetch_single_exam_type(
    client: &Client,
    cookies: &str,
    academic_year_start: i32,
    semester_id: u8,
    examination: &str,
) -> Result<Vec<ExamScheduleItem>> {
    let payload = build_request(academic_year_start, semester_id, examination);
    let response = client
        .post(EXAM_SCHEDULE_URL)
        .header(ACCEPT, "*/*")
        .header(ACCEPT_LANGUAGE, "en-US,en;q=0.9,vi;q=0.8,vi-VN;q=0.7")
        .header(CACHE_CONTROL, "no-cache")
        .header(CONTENT_TYPE, "application/json")
        .header(PRAGMA, "no-cache")
        .header("priority", "u=1, i")
        .header(COOKIE, cookies)
        .header(REFERER, EXAM_SCHEDULE_REFERER)
        .json(&payload)
        .send()
        .await
        .context("Không thể kết nối với máy chủ để tải lịch thi!")?;

    let status = response.status();
    if status.is_redirection()
        || status == StatusCode::UNAUTHORIZED
        || status == StatusCode::FORBIDDEN
    {
        bail!("Phiên đăng nhập UIT đã hết hạn; vui lòng đăng nhập lại.");
    }
    if status == StatusCode::NOT_FOUND || status == StatusCode::NO_CONTENT {
        return Ok(Vec::new());
    }
    if !status.is_success() {
        bail!("UIT exam-schedule API returned HTTP {status}");
    }

    let body = response
        .text()
        .await
        .context("Không thể đọc phản hồi lịch thi từ máy chủ!")?;
    if body.trim().is_empty() || body.trim() == "null" {
        return Ok(Vec::new());
    }

    let parsed = parse_exam_schedule_json(&body)?;
    if let Some(error) = parsed.error.as_deref().filter(|s| !s.trim().is_empty()) {
        bail!("UIT exam-schedule API error: {error}");
    }
    Ok(parsed.items)
}

pub fn parse_exam_schedule_json(json: &str) -> Result<ExamScheduleResponse> {
    serde_json::from_str(json).context("UIT exam-schedule API did not return valid JSON")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_RESPONSE: &str = r#"{
        "items": [
            {
                "id": 1,
                "stt": 12,
                "subject_code": "MA003",
                "subject_name": "Đại số tuyến tính",
                "section_class_id": "MA003.R111",
                "section_class_code": "MA003.R111",
                "format": "essay",
                "examination": "final_term",
                "shift": "2",
                "start_time": "09:30",
                "end_time": "11:30",
                "weekday": "Thứ 4",
                "date": "13/01/2027",
                "room": "B1.20",
                "absent": "Không",
                "note": ""
            },
            {
                "id": 3,
                "stt": 28,
                "subject_code": "CE005",
                "subject_name": "Giới\u00a0thiệu\u00a0ngành\u00a0Kỹ Thuật Máy tính",
                "section_class_id": "CE005.R11",
                "section_class_code": "CE005.R11",
                "format": "essay",
                "examination": "final_term",
                "shift": "3",
                "start_time": "13:30",
                "end_time": "15:30",
                "weekday": "Thứ 3",
                "date": "12/01/2027",
                "room": "B1.14",
                "absent": "Không",
                "note": ""
            }
        ]
    }"#;

    #[test]
    fn builds_expected_request_payload() {
        let req = build_request(2026, 1, "midterm");
        let serialized = serde_json::to_string(&req).unwrap();
        assert_eq!(
            serialized,
            r#"{"academic":[],"year_name":"2026","examination":"midterm","semester":"semester_1"}"#
        );
    }

    #[test]
    fn parses_exam_schedule_items() {
        let parsed = parse_exam_schedule_json(SAMPLE_RESPONSE).unwrap();
        assert_eq!(parsed.items.len(), 2);
        assert_eq!(parsed.items[0].stt.as_deref(), Some("12"));
        assert_eq!(parsed.items[0].section_class_code, "MA003.R111");
        assert_eq!(parsed.items[0].examination, "final_term");
        assert_eq!(parsed.items[0].shift.as_deref(), Some("2"));
        assert_eq!(parsed.items[0].room, "B1.20");
    }

    #[test]
    fn handles_null_or_empty_items() {
        let parsed = parse_exam_schedule_json(r#"{"items":null}"#).unwrap();
        assert!(parsed.items.is_empty());

        let parsed_empty = parse_exam_schedule_json(r#"{"items":[]}"#).unwrap();
        assert!(parsed_empty.items.is_empty());
    }

    #[test]
    fn rejects_invalid_json() {
        assert!(parse_exam_schedule_json("<html></html>").is_err());
    }
}
