#![allow(dead_code)]

use std::time::Duration;

use anyhow::{Context, Result, bail};
use reqwest::{Client, header::COOKIE, redirect::Policy};
use serde::{Deserialize, Deserializer};

use crate::api::auth;

const SCORE_TABLE_URL: &str = "https://portal.uit.edu.vn/api/sinh-vien/bang-diem";

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScoreTableResponse {
    #[serde(default)]
    pub by_semester: BySemester,
    #[serde(default)]
    pub by_ctdt: ByCtdt,
    #[serde(default)]
    pub term_summaries: Vec<TermSummary>,
    #[serde(default)]
    pub is_graduated: bool,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct BySemester {
    #[serde(default)]
    pub semester_groups: Vec<SemesterGroup>,
    #[serde(default)]
    pub exempt_subjects: Vec<ExemptSubject>,
    #[serde(default)]
    pub summary: SemesterSummary,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SemesterGroup {
    #[serde(default)]
    pub semester_key: String,
    #[serde(default)]
    pub semester_label: String,
    #[serde(default)]
    pub year_name: String,
    #[serde(default)]
    pub subjects: Vec<SemesterSubject>,
    #[serde(default)]
    pub total_credit: u32,
    #[serde(default)]
    pub average_point: Option<f64>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SemesterSubject {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub subject_code: String,
    #[serde(default)]
    pub subject_name: String,
    #[serde(default)]
    pub number_of_credit: u32,
    #[serde(default)]
    pub training_type_code: String,
    #[serde(default)]
    pub process_point: String,
    #[serde(default)]
    pub weights: Option<PointWeights>,
    #[serde(default)]
    pub midterm_score: String,
    #[serde(default)]
    pub practice_point: String,
    #[serde(default)]
    pub final_point: String,
    #[serde(default, deserialize_with = "deserialize_optional_score")]
    pub course_point: Option<String>,
    #[serde(default)]
    pub status_point: String,
    #[serde(default)]
    pub subject_required: bool,
    #[serde(default)]
    pub is_debt: bool,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct PointWeights {
    #[serde(default)]
    pub midterm: u32,
    #[serde(default)]
    pub process: u32,
    #[serde(default)]
    pub practice: u32,
    #[serde(rename = "final", default)]
    pub final_weight: u32,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ExemptSubject {
    #[serde(default)]
    pub subject_code: String,
    #[serde(default)]
    pub subject_name: String,
    #[serde(default)]
    pub number_of_credit: u32,
    #[serde(default)]
    pub training_type_code: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SemesterSummary {
    #[serde(default)]
    pub total_credits_all: u32,
    #[serde(default)]
    pub accumulated_credits: u32,
    #[serde(default)]
    pub gpa_all: Option<f64>,
    #[serde(default)]
    pub gpa_accumulated: Option<f64>,
    #[serde(default)]
    pub graduation_credits: u32,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ByCtdt {
    #[serde(default)]
    pub statistics: CtdtStatistics,
    #[serde(default)]
    pub program_scores: Vec<ProgramSemester>,
    #[serde(rename = "outsideProgramSubjects", default)]
    pub outside_program_subjects: Vec<OutsideProgramSubject>,
    #[serde(rename = "defenseEducation", default)]
    pub defense_education: Option<serde_json::Value>,
    #[serde(rename = "foreignLanguage", default)]
    pub foreign_language: Option<ForeignLanguage>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct CtdtStatistics {
    #[serde(default)]
    pub not_learned: u32,
    #[serde(default)]
    pub passed: u32,
    #[serde(default)]
    pub retake: u32,
    #[serde(default)]
    pub in_progress: u32,
    #[serde(default)]
    pub outside_program: u32,
    #[serde(default)]
    pub elective_learned: u32,
    #[serde(default)]
    pub passed_credit: u32,
    #[serde(default)]
    pub total_program_credit: u32,
    #[serde(default)]
    pub total_studied_credit: u32,
    #[serde(default)]
    pub avg_score: Option<f64>,
    #[serde(default)]
    pub accumulated_gpa: Option<f64>,
    #[serde(default)]
    pub credit_in_ctdt: u32,
    #[serde(default)]
    pub credit_outside: u32,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ProgramSemester {
    #[serde(default)]
    pub semester: u32,
    #[serde(default)]
    pub semester_label: String,
    #[serde(default)]
    pub lines: Vec<ProgramLine>,
    #[serde(default)]
    pub total_credit: u32,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ProgramLine {
    #[serde(default)]
    pub subject_id: String,
    #[serde(default)]
    pub subject_code: String,
    #[serde(default)]
    pub subject_name: String,
    #[serde(default)]
    pub credit: u32,
    #[serde(default)]
    pub credit_theory: u32,
    #[serde(default)]
    pub credit_pract: u32,
    #[serde(default)]
    pub subject_required: bool,
    #[serde(default, deserialize_with = "deserialize_optional_score")]
    pub course_point: Option<String>,
    #[serde(default)]
    pub weights: Option<PointWeights>,
    #[serde(default)]
    pub status: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct OutsideProgramSubject {
    #[serde(default)]
    pub subject_code: String,
    #[serde(default)]
    pub subject_name: String,
    #[serde(default)]
    pub credit: u32,
    #[serde(default, deserialize_with = "deserialize_optional_score")]
    pub course_point: Option<String>,
    #[serde(default)]
    pub semester_label: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ForeignLanguage {
    #[serde(default)]
    pub passed: bool,
    #[serde(default)]
    pub items: Vec<ForeignLanguageItem>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ForeignLanguageItem {
    #[serde(rename = "type", default)]
    pub cert_type: String,
    #[serde(default)]
    pub score: String,
    #[serde(default)]
    pub test_date: String,
    #[serde(default)]
    pub effective_until: String,
    #[serde(default)]
    pub output_standard: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TermSummary {
    #[serde(default, alias = "semester_label")]
    pub semester_label: String,
    #[serde(default, alias = "year_name")]
    pub year_name: String,
    #[serde(default, alias = "total_credit")]
    pub total_credit: u32,
    #[serde(default, alias = "accumulated_credit")]
    pub accumulated_credit: u32,
    #[serde(default, alias = "average_point")]
    pub average_point: Option<f64>,
    #[serde(default, alias = "gpa_accumulated")]
    pub gpa_accumulated: Option<f64>,
    #[serde(default, alias = "rank")]
    pub rank: Option<String>,
}

fn deserialize_optional_score<'de, D>(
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

pub async fn fetch_score_table() -> Result<ScoreTableResponse> {
    let session = auth::load_session()?
        .ok_or_else(|| anyhow::anyhow!("Không tìm thấy phiên đăng nhập UIT đã lưu"))?;
    fetch_score_table_with_cookies(&session.cookies).await
}

pub async fn fetch_score_table_with_cookies(cookies: &str) -> Result<ScoreTableResponse> {
    let client = Client::builder()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(20))
        .build()
        .context("could not create the UIT score-table client")?;

    let response = client
        .get(SCORE_TABLE_URL)
        .header(COOKIE, cookies)
        .send()
        .await
        .context("could not request the UIT score-table API")?;

    if response.status().is_redirection() {
        bail!("Phiên đăng nhập UIT đã hết hạn; vui lòng đăng nhập lại.");
    }
    if !response.status().is_success() {
        bail!("UIT score-table API returned HTTP {}", response.status());
    }

    let body = response
        .text()
        .await
        .context("could not read the UIT score-table API response")?;
    let parsed = parse_score_table_json(&body)?;
    if let Some(error) = parsed.error.as_deref().filter(|s| !s.trim().is_empty()) {
        bail!("UIT score-table API error: {error}");
    }
    Ok(parsed)
}

pub fn parse_score_table_json(json: &str) -> Result<ScoreTableResponse> {
    serde_json::from_str(json).context("UIT score-table API did not return valid JSON")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_score_table_response_with_semesters_ctdt_and_foreign_language() {
        let json = r#"{
            "bySemester": {
                "semester_groups": [
                    {
                        "semester_key": "semester_1",
                        "semester_label": "Học kỳ 1/2026-2027",
                        "year_name": "2026-2027",
                        "subjects": [
                            {
                                "id": "IEL01-1",
                                "subject_code": "IEL01",
                                "subject_name": "IELTS 1",
                                "number_of_credit": 6,
                                "training_type_code": "CQUI",
                                "process_point": "",
                                "weights": { "midterm": 0, "process": 30, "practice": 0, "final": 70 },
                                "midterm_score": "",
                                "practice_point": "",
                                "final_point": "",
                                "course_point": "0.0",
                                "status_point": "exempt",
                                "subject_required": false,
                                "is_debt": false,
                                "note": ""
                            },
                            {
                                "id": "MA003-3",
                                "subject_code": "MA003",
                                "subject_name": "Đại số tuyến tính",
                                "number_of_credit": 3,
                                "training_type_code": "CQUI",
                                "process_point": "",
                                "midterm_score": "7",
                                "practice_point": "",
                                "final_point": "",
                                "course_point": "",
                                "status_point": "normal",
                                "subject_required": false,
                                "is_debt": false,
                                "note": ""
                            }
                        ],
                        "total_credit": 0,
                        "average_point": null
                    }
                ],
                "exempt_subjects": [],
                "summary": {
                    "total_credits_all": 0,
                    "accumulated_credits": 12,
                    "gpa_all": null,
                    "gpa_accumulated": null,
                    "graduation_credits": 0
                }
            },
            "byCtdt": {
                "statistics": {
                    "not_learned": 53,
                    "passed": 0,
                    "retake": 0,
                    "in_progress": 5,
                    "outside_program": 2,
                    "elective_learned": 0,
                    "passed_credit": 0,
                    "total_program_credit": 128,
                    "total_studied_credit": 12,
                    "avg_score": null,
                    "accumulated_gpa": null,
                    "credit_in_ctdt": 0,
                    "credit_outside": 12
                },
                "program_scores": [
                    {
                        "semester": 1,
                        "semester_label": "Học kỳ 1",
                        "lines": [
                            {
                                "subject_id": "CE005",
                                "subject_code": "CE005",
                                "subject_name": "Giới thiệu ngành",
                                "credit": 1,
                                "credit_theory": 1,
                                "credit_pract": 0,
                                "subject_required": true,
                                "course_point": null,
                                "status": "in_progress"
                            },
                            {
                                "subject_id": "IT001",
                                "subject_code": "IT001",
                                "subject_name": "Nhập môn lập trình",
                                "credit": 4,
                                "credit_theory": 3,
                                "credit_pract": 1,
                                "subject_required": true,
                                "course_point": 8.5,
                                "status": "passed"
                            }
                        ],
                        "total_credit": 5
                    }
                ],
                "outsideProgramSubjects": [
                    {
                        "subject_code": "IEL01",
                        "subject_name": "IELTS 1",
                        "credit": 6,
                        "course_point": "0.0",
                        "semester_label": "Học kỳ 1 - năm học 2026-2027"
                    }
                ],
                "defenseEducation": null,
                "foreignLanguage": {
                    "passed": true,
                    "items": [
                        {
                            "type": "TOEIC (Listening & Reading)",
                            "score": "795",
                            "test_date": "21/05/2026",
                            "effective_until": "",
                            "output_standard": true
                        }
                    ]
                }
            },
            "termSummaries": [],
            "isGraduated": false,
            "error": null
        }"#;

        let parsed = parse_score_table_json(json).unwrap();
        assert_eq!(parsed.by_semester.summary.accumulated_credits, 12);
        assert_eq!(parsed.by_semester.semester_groups.len(), 1);
        assert_eq!(parsed.by_semester.semester_groups[0].subjects.len(), 2);
        assert_eq!(
            parsed.by_semester.semester_groups[0].subjects[0].status_point,
            "exempt"
        );
        assert_eq!(
            parsed.by_semester.semester_groups[0].subjects[1]
                .course_point
                .as_deref(),
            None
        );

        assert_eq!(parsed.by_ctdt.statistics.total_program_credit, 128);
        assert_eq!(parsed.by_ctdt.program_scores.len(), 1);
        assert_eq!(
            parsed.by_ctdt.program_scores[0].lines[1]
                .course_point
                .as_deref(),
            Some("8.5")
        );
        assert_eq!(parsed.by_ctdt.outside_program_subjects.len(), 1);
        let fl = parsed.by_ctdt.foreign_language.unwrap();
        assert!(fl.passed);
        assert_eq!(fl.items[0].score, "795");
        assert!(parsed.term_summaries.is_empty());
    }

    #[test]
    fn rejects_invalid_score_table_json() {
        assert!(parse_score_table_json("not json").is_err());
    }
}
