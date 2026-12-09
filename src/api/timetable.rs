use std::time::Duration;

use anyhow::{Context, Result, bail};
use chrono::{Datelike, Duration as ChronoDuration, Local, NaiveDate};
use reqwest::{Client, header::COOKIE, redirect::Policy};
use serde::Deserialize;
use url::Url;

const TIMETABLE_URL: &str = "https://portal.uit.edu.vn/api/sinh-vien/tkb";
const REGISTRATION_URL: &str = "https://portal.uit.edu.vn/api/sinh-vien/tkb/dang-ky";
const ACADEMIC_YEAR_ID: u32 = 47;
const PERIOD_TIMES: [&str; 11] = [
    "07:30", "08:15", "09:00", "10:00", "10:45", "13:00", "13:45", "14:30", "15:30", "16:15",
    "17:00",
];

#[derive(Clone, Debug)]
pub struct Timetable {
    pub week_start: NaiveDate,
    pub periods: Vec<Period>,
    pub classes: Vec<ClassMeeting>,
}

#[derive(Clone, Debug)]
pub struct Period {
    pub number: usize,
    pub time: String,
}

#[derive(Clone, Debug)]
pub struct ClassMeeting {
    pub code: String,
    pub name: String,
    pub day: usize,
    pub start_period: usize,
    pub period_count: usize,
    pub period_text: String,
    pub room: String,
    pub instructor: String,
    pub kind: ClassKind,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisteredCourse {
    pub code: String,
    pub subject_code: String,
    pub subject_name: String,
    pub credit: u32,
    pub lecturer: String,
    pub size: u32,
    pub max_size: u32,
    pub status: String,
    pub method_code: String,
    pub weekly2: u8,
    pub start_date: String,
    pub end_date: String,
    #[serde(default)]
    pub slots: Vec<ClassSlot>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ClassSlot {
    #[serde(rename = "thu")]
    pub weekday: u8,
    #[serde(rename = "tietBatDau")]
    pub start_period: usize,
    #[serde(rename = "tietKetThuc")]
    pub end_period: usize,
    #[serde(rename = "room", default)]
    pub room: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassKind {
    Regular,
    Makeup,
    Online,
    SecondChance,
}

impl Timetable {
    pub fn week_dates(&self) -> Vec<NaiveDate> {
        (0..7)
            .filter_map(|day| {
                self.week_start
                    .checked_add_signed(ChronoDuration::days(day))
            })
            .collect()
    }
}

pub fn current_week_start() -> NaiveDate {
    monday_of(Local::now().date_naive())
}

pub fn monday_of(date: NaiveDate) -> NaiveDate {
    date - ChronoDuration::days(i64::from(date.weekday().num_days_from_monday()))
}

pub async fn fetch_timetable(
    cookies: &str,
    semester: u8,
    academic_year: i32,
    start_date: NaiveDate,
) -> Result<Timetable> {
    let client = Client::builder()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(20))
        .build()
        .context("could not create the portal timetable client")?;
    let url = timetable_url(semester, academic_year, start_date)?;
    let response = client
        .get(url)
        .header(COOKIE, cookies)
        .send()
        .await
        .context("could not request the UIT timetable API")?;

    if response.status().is_redirection() {
        bail!(
            "UIT portal redirected the timetable API request; the saved session may have expired"
        );
    }
    if !response.status().is_success() {
        bail!("UIT timetable API returned HTTP {}", response.status());
    }

    let body = response
        .text()
        .await
        .context("could not read the UIT timetable API response")?;
    parse_timetable_json(&body)
}

pub async fn fetch_registered_courses(
    cookies: &str,
    semester: u8,
    academic_year: i32,
) -> Result<Vec<RegisteredCourse>> {
    let client = Client::builder()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(20))
        .build()
        .context("could not create the portal course-list client")?;
    let url = api_url(REGISTRATION_URL, semester, academic_year, None)?;
    let response = client
        .get(url)
        .header(COOKIE, cookies)
        .send()
        .await
        .context("could not request registered courses from the UIT portal")?;

    if response.status().is_redirection() {
        bail!("UIT portal redirected the course-list request; the saved session may have expired");
    }
    if !response.status().is_success() {
        bail!("UIT course-list API returned HTTP {}", response.status());
    }

    let body = response
        .text()
        .await
        .context("could not read the UIT course-list API response")?;
    parse_registration_json(&body)
}

fn timetable_url(semester: u8, academic_year: i32, start_date: NaiveDate) -> Result<Url> {
    api_url(TIMETABLE_URL, semester, academic_year, Some(start_date))
}

fn api_url(
    endpoint: &str,
    semester: u8,
    academic_year: i32,
    start_date: Option<NaiveDate>,
) -> Result<Url> {
    let mut url = Url::parse(endpoint).context("invalid UIT timetable API URL")?;
    url.query_pairs_mut()
        .append_pair("hocKy", &semester.to_string())
        .append_pair("namHoc", &academic_year.to_string())
        .append_pair("yearId", &ACADEMIC_YEAR_ID.to_string());
    if let Some(start_date) = start_date {
        url.query_pairs_mut()
            .append_pair("startDate", &start_date.format("%Y-%m-%d").to_string());
    }
    Ok(url)
}

pub fn parse_timetable_json(json: &str) -> Result<Timetable> {
    let response: ApiTimetable =
        serde_json::from_str(json).context("UIT timetable API did not return valid JSON")?;
    let week_start = NaiveDate::parse_from_str(&response.start_of_week, "%Y-%m-%d")
        .with_context(|| format!("invalid timetable startOfWeek: {}", response.start_of_week))?;
    let mut classes = Vec::with_capacity(response.lessons.len());

    for lesson in response.lessons {
        let date = NaiveDate::parse_from_str(&lesson.date, "%Y-%m-%d")
            .with_context(|| format!("invalid timetable lesson date: {}", lesson.date))?;
        if lesson.start_period == 0 || lesson.end_period < lesson.start_period {
            bail!(
                "invalid period range for timetable class {}",
                lesson.class_code
            );
        }

        let instructor = match (lesson.lecturer_title.trim(), lesson.instructor.trim()) {
            ("", name) => name.to_owned(),
            (title, "") => title.to_owned(),
            (title, name) => format!("{title} {name}"),
        };
        let period_text = if lesson.class_type.trim().is_empty() {
            format!("Tiết {}–{}", lesson.start_period, lesson.end_period)
        } else {
            format!(
                "Tiết {}–{} · {}",
                lesson.start_period, lesson.end_period, lesson.class_type
            )
        };

        classes.push(ClassMeeting {
            code: lesson.class_code,
            name: lesson.subject_name,
            day: date.weekday().num_days_from_monday() as usize,
            start_period: lesson.start_period,
            period_count: lesson.end_period - lesson.start_period + 1,
            period_text,
            room: lesson.room,
            instructor,
            kind: class_kind(&lesson.status),
        });
    }

    Ok(Timetable {
        week_start,
        periods: PERIOD_TIMES
            .iter()
            .enumerate()
            .map(|(index, time)| Period {
                number: index + 1,
                time: (*time).to_owned(),
            })
            .collect(),
        classes,
    })
}

pub fn parse_registration_json(json: &str) -> Result<Vec<RegisteredCourse>> {
    let response: ApiRegistrationList =
        serde_json::from_str(json).context("UIT course-list API did not return valid JSON")?;
    Ok(response
        .rows
        .into_iter()
        .filter(|course| course.status == "active")
        .collect())
}

fn class_kind(status: &str) -> ClassKind {
    match status.trim().to_ascii_lowercase().as_str() {
        "makeup" | "make_up" | "bu" => ClassKind::Makeup,
        "ht2" | "second_chance" => ClassKind::SecondChance,
        "online" | "truc_tuyen" => ClassKind::Online,
        _ => ClassKind::Regular,
    }
}

#[derive(Deserialize)]
struct ApiTimetable {
    #[serde(rename = "tiets", default)]
    lessons: Vec<ApiLesson>,
    #[serde(rename = "startOfWeek")]
    start_of_week: String,
}

#[derive(Deserialize)]
struct ApiRegistrationList {
    #[serde(default)]
    rows: Vec<RegisteredCourse>,
}

#[derive(Deserialize)]
struct ApiLesson {
    #[serde(rename = "maLop")]
    class_code: String,
    #[serde(rename = "tenMonHoc")]
    subject_name: String,
    #[serde(rename = "ngay")]
    date: String,
    #[serde(rename = "tietBatDau")]
    start_period: usize,
    #[serde(rename = "tietKetThuc")]
    end_period: usize,
    #[serde(rename = "phong", default)]
    room: String,
    #[serde(rename = "hinhThuc", default)]
    class_type: String,
    #[serde(rename = "tenGiangVien", default)]
    instructor: String,
    #[serde(rename = "lecturerTitle", default)]
    lecturer_title: String,
    #[serde(rename = "trangThai", default)]
    status: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    const OCTOBER_WEEK: &str = r#"
    {
      "hocKy": 1,
      "namHoc": 2026,
      "tiets": [
        {
          "maLop": "MA003.R111",
          "tenMonHoc": "Đại số tuyến tính",
          "ngay": "2026-10-12",
          "tietBatDau": 1,
          "tietKetThuc": 4,
          "phong": "B3.20",
          "hinhThuc": "LT",
          "tenGiangVien": "Phùng Minh Đức",
          "lecturerTitle": "TS",
          "trangThai": "normal"
        }
      ],
      "ngayLe": [],
      "startOfWeek": "2026-10-12"
    }
    "#;

    const DECEMBER_WEEK: &str = r#"
    {
      "hocKy": 1,
      "namHoc": 2026,
      "tiets": [
        {
          "maLop": "IT001.R110",
          "tenMonHoc": "Nhập môn lập trình",
          "ngay": "2026-12-09",
          "tietBatDau": 6,
          "tietKetThuc": 8,
          "phong": "B3.16",
          "hinhThuc": "LT",
          "tenGiangVien": "Ngô Tuấn Kiệt",
          "lecturerTitle": "ThS",
          "trangThai": "normal"
        }
      ],
      "ngayLe": [],
      "startOfWeek": "2026-12-07"
    }
    "#;

    const REGISTRATIONS: &str = r#"
    {
      "hocKy": 1,
      "yearId": 47,
      "auto": true,
      "rows": [
        {
          "id": 109110,
          "code": "CE005.R11",
          "subjectCode": "CE005",
          "subjectName": "Giới thiệu ngành Kỹ Thuật Máy tính",
          "subjectId": 13391,
          "hasSyllabus": true,
          "credit": 1,
          "lecturer": "TS Nguyễn Minh Sơn",
          "size": 109,
          "maxSize": 130,
          "status": "active",
          "methodCode": "LT",
          "weekly2": 2,
          "startDate": "2026-09-07",
          "endDate": "2026-11-14",
          "slots": [
            {
              "thu": 3,
              "tietBatDau": 6,
              "tietKetThuc": 8,
              "room": "B1.14"
            }
          ]
        },
        {
          "id": 110608,
          "code": "IEL01.1.2026.M",
          "subjectCode": "IEL01",
          "subjectName": "IELTS 1",
          "subjectId": 14749,
          "hasSyllabus": true,
          "credit": 0,
          "lecturer": "",
          "size": 0,
          "maxSize": 0,
          "status": "draft",
          "methodCode": "",
          "weekly2": 1,
          "startDate": "",
          "endDate": "",
          "slots": []
        }
      ]
    }
    "#;

    #[test]
    fn parses_lesson_fields_and_inclusive_period_range() {
        let timetable = parse_timetable_json(OCTOBER_WEEK).unwrap();
        assert_eq!(
            timetable.week_start,
            NaiveDate::from_ymd_opt(2026, 10, 12).unwrap()
        );
        assert_eq!(timetable.classes.len(), 1);
        let class = &timetable.classes[0];
        assert_eq!(class.code, "MA003.R111");
        assert_eq!(class.day, 0);
        assert_eq!(class.start_period, 1);
        assert_eq!(class.period_count, 4);
        assert_eq!(class.room, "B3.20");
        assert_eq!(class.instructor, "TS Phùng Minh Đức");
        assert_eq!(class.kind, ClassKind::Regular);
    }

    #[test]
    fn api_week_response_changes_lessons_and_week_dates() {
        let october = parse_timetable_json(OCTOBER_WEEK).unwrap();
        let december = parse_timetable_json(DECEMBER_WEEK).unwrap();

        assert_eq!(october.week_dates()[0].to_string(), "2026-10-12");
        assert_eq!(december.week_dates()[0].to_string(), "2026-12-07");
        assert_eq!(december.classes[0].code, "IT001.R110");
        assert_eq!(december.classes[0].day, 2);
        assert_eq!(december.classes[0].period_count, 3);
    }

    #[test]
    fn computes_monday_for_each_day_of_week() {
        let tuesday = NaiveDate::from_ymd_opt(2026, 12, 8).unwrap();
        assert_eq!(
            monday_of(tuesday),
            NaiveDate::from_ymd_opt(2026, 12, 7).unwrap()
        );
    }

    #[test]
    fn builds_api_query_from_filter_values_and_monday() {
        let monday = NaiveDate::from_ymd_opt(2026, 10, 12).unwrap();
        let url = timetable_url(1, 2026, monday).unwrap();
        let query: Vec<_> = url.query_pairs().into_owned().collect();

        assert_eq!(
            query,
            vec![
                ("hocKy".to_owned(), "1".to_owned()),
                ("namHoc".to_owned(), "2026".to_owned()),
                ("yearId".to_owned(), "47".to_owned()),
                ("startDate".to_owned(), "2026-10-12".to_owned()),
            ]
        );
    }

    #[test]
    fn builds_registration_query_without_a_week_date() {
        let url = api_url(REGISTRATION_URL, 1, 2026, None).unwrap();
        let query: Vec<_> = url.query_pairs().into_owned().collect();

        assert_eq!(
            query,
            vec![
                ("hocKy".to_owned(), "1".to_owned()),
                ("namHoc".to_owned(), "2026".to_owned()),
                ("yearId".to_owned(), "47".to_owned()),
            ]
        );
    }

    #[test]
    fn parses_registered_course_details_and_omits_drafts() {
        let courses = parse_registration_json(REGISTRATIONS).unwrap();

        assert_eq!(courses.len(), 1);
        let course = &courses[0];
        assert_eq!(course.code, "CE005.R11");
        assert_eq!(course.credit, 1);
        assert_eq!(course.method_code, "LT");
        assert_eq!(course.size, 109);
        assert_eq!(course.max_size, 130);
        assert_eq!(course.weekly2, 2);
        assert_eq!(course.slots[0].weekday, 3);
        assert_eq!(course.slots[0].room, "B1.14");
    }

    #[test]
    fn reports_invalid_lesson_periods() {
        let json = OCTOBER_WEEK.replace("\"tietKetThuc\": 4", "\"tietKetThuc\": 0");
        assert!(parse_timetable_json(&json).is_err());
    }

    #[test]
    fn rejects_invalid_json_with_context() {
        let error = parse_timetable_json("<html></html>").unwrap_err();
        assert!(
            error
                .to_string()
                .contains("UIT timetable API did not return valid JSON")
        );
    }
}
