use std::{sync::Arc, time::Duration};

use anyhow::{Context, Result, anyhow, bail};
use reqwest::{
    cookie::{CookieStore, Jar},
    header::COOKIE,
    redirect::Policy,
};
use scraper::{ElementRef, Html, Selector};
use url::Url;

const DRL_URL: &str = "https://drl.uit.edu.vn/";
const SCORE_URL: &str = "https://drl.uit.edu.vn/sinhvien/renluyensinhvien/diemrenluyen";

#[derive(Clone, Debug)]
pub struct ConductScore {
    pub board_name: String,
    pub total_score: Option<String>,
    pub sections: Vec<ScoreSection>,
}

#[derive(Clone, Debug)]
pub struct ScoreSection {
    pub title: String,
    pub total: Option<String>,
    pub activities: Vec<ScoreActivity>,
    pub children: Vec<ScoreSection>,
}

#[derive(Clone, Debug)]
pub struct ScoreActivity {
    pub name: String,
    pub possible_points: String,
    pub participated: Option<bool>,
    pub earned_points: String,
    pub note: String,
    pub status: String,
    pub participant_count: String,
}

pub async fn verify_login_request() -> Result<u16> {
    let (username, password) = crate::api::auth::load_credentials()?
        .ok_or_else(|| anyhow!("No saved UIT credentials are available in the system keyring"))?;
    let drl_url = Url::parse(DRL_URL).context("conduct-score login URL is invalid")?;
    let jar = Arc::new(Jar::default());
    let client = crate::api::http_client()
        .cookie_provider(jar.clone())
        .redirect(Policy::none())
        .timeout(Duration::from_secs(20))
        .build()
        .context("could not create the conduct-score client")?;

    let response = client
        .get(drl_url.clone())
        .send()
        .await
        .context("could not open the conduct-score login page")?;
    if !response.status().is_success() {
        bail!(
            "conduct-score login page returned HTTP {}",
            response.status()
        );
    }

    let html = response
        .text()
        .await
        .context("could not read the conduct-score login page")?;
    let form_build_id = extract_form_build_id(&html)?;

    let response = client
        .post(drl_url.clone())
        .form(&[
            ("name", username.as_str()),
            ("pass", password.as_str()),
            ("form_build_id", form_build_id.as_str()),
            ("form_id", "user_login"),
            ("op", "Đăng nhập"),
        ])
        .send()
        .await
        .context("could not submit the conduct-score login form")?;
    let status = response.status();

    if status.is_redirection() {
        store_session_cookie(&jar, &drl_url)?;
        return Ok(status.as_u16());
    }
    if !status.is_success() {
        bail!("conduct-score login submission returned HTTP {status}");
    }

    let html = response
        .text()
        .await
        .context("could not read the conduct-score login response")?;
    if contains_login_form(&html)? {
        bail!(
            "conduct-score site returned its login form again (HTTP {status}); credentials may have been rejected"
        );
    }

    store_session_cookie(&jar, &drl_url)?;
    Ok(status.as_u16())
}

pub async fn fetch_conduct_score() -> Result<ConductScore> {
    let cookie = match crate::api::auth::load_conduct_score_cookie()? {
        Some(cookie) => cookie,
        None => {
            verify_login_request()
                .await
                .context("could not create a conduct-score session from saved credentials")?;
            load_session_cookie()?
        }
    };

    match request_score_page(&cookie).await? {
        ScorePageResponse::Html(html) => parse_score_html(&html),
        ScorePageResponse::AuthenticationRequired => {
            verify_login_request()
                .await
                .context("could not refresh the conduct-score session from saved credentials")?;
            match request_score_page(&load_session_cookie()?).await? {
                ScorePageResponse::Html(html) => parse_score_html(&html),
                ScorePageResponse::AuthenticationRequired => {
                    bail!("conduct-score rejected the saved credentials")
                }
            }
        }
    }
}

fn load_session_cookie() -> Result<String> {
    crate::api::auth::load_conduct_score_cookie()?
        .ok_or_else(|| anyhow!("conduct-score login did not save a session cookie"))
}

enum ScorePageResponse {
    Html(String),
    AuthenticationRequired,
}

async fn request_score_page(cookie: &str) -> Result<ScorePageResponse> {
    let client = crate::api::http_client()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(20))
        .build()
        .context("could not create the conduct-score page client")?;
    let response = client
        .get(SCORE_URL)
        .header(COOKIE, cookie)
        .send()
        .await
        .context("could not request conduct-score results")?;

    if response.status().is_redirection()
        || response.status().as_u16() == 401
        || response.status().as_u16() == 403
    {
        return Ok(ScorePageResponse::AuthenticationRequired);
    }
    if !response.status().is_success() {
        bail!("conduct-score page returned HTTP {}", response.status());
    }

    let html = response
        .text()
        .await
        .context("could not read the conduct-score page")?;
    if contains_login_form(&html)? {
        return Ok(ScorePageResponse::AuthenticationRequired);
    }

    Ok(ScorePageResponse::Html(html))
}

fn store_session_cookie(jar: &Jar, url: &Url) -> Result<()> {
    let cookie = jar
        .cookies(url)
        .and_then(|value| value.to_str().ok().map(str::to_owned))
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| anyhow!("conduct-score login succeeded but returned no session cookie"))?;
    crate::api::auth::save_conduct_score_cookie(&cookie)
}

fn extract_form_build_id(html: &str) -> Result<String> {
    let document = Html::parse_document(html);
    let selector = Selector::parse("#user-login input[name='form_build_id']")
        .map_err(|error| anyhow!("invalid conduct-score form selector: {error}"))?;

    document
        .select(&selector)
        .next()
        .and_then(|input| input.value().attr("value"))
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| anyhow!("conduct-score login form build ID was not found"))
}

fn contains_login_form(html: &str) -> Result<bool> {
    let document = Html::parse_document(html);
    let selector = Selector::parse("#user-login")
        .map_err(|error| anyhow!("invalid conduct-score login form selector: {error}"))?;
    Ok(document.select(&selector).next().is_some())
}

fn parse_score_html(html: &str) -> Result<ConductScore> {
    let document = Html::parse_document(html);
    let login_form_selector = Selector::parse("#user-login")
        .map_err(|error| anyhow!("invalid conduct-score login selector: {error}"))?;
    if document.select(&login_form_selector).next().is_some() {
        bail!("conduct-score session expired; please log in again");
    }

    let form_selector = Selector::parse("#renluyensinhvien-xemdiem")
        .map_err(|error| anyhow!("invalid conduct-score page selector: {error}"))?;
    let form = document
        .select(&form_selector)
        .next()
        .ok_or_else(|| anyhow!("conduct-score results form was not found"))?;

    let selected_board_selector = Selector::parse("#edit-xemdiem-bangdiem option[selected]")
        .map_err(|error| anyhow!("invalid conduct-score board selector: {error}"))?;
    let board_name = form
        .select(&selected_board_selector)
        .next()
        .map(text_content)
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "Bảng điểm hiện tại".to_owned());

    let root_selector = Selector::parse("#edit-main > .fieldset-wrapper > fieldset")
        .map_err(|error| anyhow!("invalid conduct-score section selector: {error}"))?;
    let sections = form
        .select(&root_selector)
        .map(parse_section)
        .collect::<Result<Vec<_>>>()?;
    if sections.is_empty() {
        bail!("conduct-score categories were not found in the response");
    }

    let paragraph_selector = Selector::parse("p")
        .map_err(|error| anyhow!("invalid conduct-score total selector: {error}"))?;
    let total_score = form.select(&paragraph_selector).find_map(|paragraph| {
        let text = text_content(paragraph);
        text.contains("Tổng điểm rèn luyện")
            .then(|| {
                text.rsplit_once(':')
                    .map(|(_, score)| score.trim().to_owned())
            })
            .flatten()
            .filter(|score| !score.is_empty())
    });

    Ok(ConductScore {
        board_name,
        total_score,
        sections,
    })
}

fn parse_section(fieldset: ElementRef<'_>) -> Result<ScoreSection> {
    let legend_selector = Selector::parse("span.fieldset-legend")
        .map_err(|error| anyhow!("invalid conduct-score legend selector: {error}"))?;
    let title = fieldset
        .select(&legend_selector)
        .next()
        .map(text_content)
        .filter(|title| !title.is_empty())
        .ok_or_else(|| anyhow!("conduct-score section is missing its title"))?;

    let wrapper = direct_child_elements(fieldset)
        .into_iter()
        .find(|child| has_class(*child, "fieldset-wrapper"))
        .ok_or_else(|| anyhow!("conduct-score section is missing its content wrapper"))?;

    let children = direct_child_elements(wrapper)
        .into_iter()
        .filter(|child| child.value().name() == "fieldset")
        .map(parse_section)
        .collect::<Result<Vec<_>>>()?;
    let activities = direct_child_elements(wrapper)
        .into_iter()
        .find(|child| child.value().name() == "table")
        .map(parse_activities)
        .transpose()?
        .unwrap_or_default();
    let total = direct_child_elements(wrapper)
        .into_iter()
        .filter(|child| child.value().name() == "p")
        .map(text_content)
        .find_map(|text| {
            (text.contains("Tổng điểm phong trào") || text.contains("Tổng điểm tiêu chí"))
                .then(|| {
                    text.rsplit_once(':')
                        .map(|(_, total)| total.trim().to_owned())
                })
                .flatten()
                .filter(|total| !total.is_empty())
        });

    Ok(ScoreSection {
        title,
        total,
        activities,
        children,
    })
}

fn parse_activities(table: ElementRef<'_>) -> Result<Vec<ScoreActivity>> {
    let checkbox_selector = Selector::parse("input[type='checkbox']")
        .map_err(|error| anyhow!("invalid conduct-score checkbox selector: {error}"))?;
    let mut activities = Vec::new();

    for row in table.select(
        &Selector::parse("tbody tr")
            .map_err(|error| anyhow!("invalid conduct-score row selector: {error}"))?,
    ) {
        if has_class(row, "empty") {
            continue;
        }
        let cells: Vec<ElementRef<'_>> = direct_child_elements(row)
            .into_iter()
            .filter(|child| child.value().name() == "td")
            .collect();
        if cells.is_empty() {
            continue;
        }
        if cells.first().is_some_and(|cell| has_class(*cell, "empty")) {
            continue;
        }

        let cell_text = |index: usize| {
            cells
                .get(index)
                .copied()
                .map(text_content)
                .unwrap_or_default()
        };
        let participated = match (
            cells
                .get(2)
                .is_some_and(|cell| cell.select(&checkbox_selector).any(is_checked)),
            cells
                .get(3)
                .is_some_and(|cell| cell.select(&checkbox_selector).any(is_checked)),
        ) {
            (true, false) => Some(true),
            (false, true) => Some(false),
            _ => None,
        };

        activities.push(ScoreActivity {
            name: cell_text(0),
            possible_points: cell_text(1),
            participated,
            earned_points: cell_text(4),
            note: cell_text(5),
            status: cell_text(6),
            participant_count: cell_text(7),
        });
    }

    Ok(activities)
}

fn direct_child_elements(parent: ElementRef<'_>) -> Vec<ElementRef<'_>> {
    parent.children().filter_map(ElementRef::wrap).collect()
}

fn has_class(element: ElementRef<'_>, class: &str) -> bool {
    element
        .value()
        .attr("class")
        .is_some_and(|classes| classes.split_whitespace().any(|value| value == class))
}

fn is_checked(input: ElementRef<'_>) -> bool {
    input.value().attr("checked").is_some()
}

fn text_content(element: ElementRef<'_>) -> String {
    element
        .text()
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::{contains_login_form, extract_form_build_id, parse_score_html};

    #[test]
    fn reads_dynamic_build_id_from_the_login_form() {
        let html = r#"
            <form id="user-login">
                <input type="hidden" name="form_build_id" value="form-dynamic-token">
            </form>
        "#;

        assert_eq!(extract_form_build_id(html).unwrap(), "form-dynamic-token");
    }

    #[test]
    fn ignores_build_ids_outside_the_login_form() {
        let html = r#"
            <form id="search-block-form">
                <input type="hidden" name="form_build_id" value="form-search-token">
            </form>
        "#;

        assert!(extract_form_build_id(html).is_err());
    }

    #[test]
    fn detects_login_form_in_submission_response() {
        assert!(contains_login_form(r#"<form id="user-login"></form>"#).unwrap());
        assert!(!contains_login_form("<main>Welcome</main>").unwrap());
    }

    #[test]
    fn parses_nested_score_categories_and_activity_rows() {
        let html = r#"
            <form id="renluyensinhvien-xemdiem">
                <fieldset id="edit-main">
                    <div class="fieldset-wrapper">
                        <select id="edit-xemdiem-bangdiem">
                            <option selected="selected">ĐRL HK1 (2026-2027)</option>
                        </select>
                        <fieldset id="criterion">
                            <legend><span class="fieldset-legend">1. Học tập [30]</span></legend>
                            <div class="fieldset-wrapper">
                                <fieldset id="activity-group">
                                    <legend><span class="fieldset-legend">1.1. Tham gia [5]</span></legend>
                                    <div class="fieldset-wrapper">
                                        <table><tbody><tr>
                                            <td>1.1.1 Câu lạc bộ</td>
                                            <td>5</td>
                                            <td><input checked="checked" type="checkbox"></td>
                                            <td><input type="checkbox"></td>
                                            <td>5</td>
                                            <td>Ghi chú</td>
                                            <td>Đã hết hạn</td>
                                            <td>10</td>
                                        </tr></tbody></table>
                                        <p>Tổng điểm phong trào 1.1: 5/5</p>
                                    </div>
                                </fieldset>
                                <p>Tổng điểm tiêu chí 1: 5 / 30</p>
                            </div>
                        </fieldset>
                        <b><p>Tổng điểm rèn luyện : 65</p></b>
                    </div>
                </fieldset>
            </form>
        "#;

        let report = parse_score_html(html).unwrap();
        assert_eq!(report.board_name, "ĐRL HK1 (2026-2027)");
        assert_eq!(report.total_score.as_deref(), Some("65"));
        assert_eq!(report.sections[0].total.as_deref(), Some("5 / 30"));
        assert_eq!(report.sections[0].children[0].total.as_deref(), Some("5/5"));
        let activity = &report.sections[0].children[0].activities[0];
        assert_eq!(activity.name, "1.1.1 Câu lạc bộ");
        assert_eq!(activity.participated, Some(true));
        assert_eq!(activity.earned_points, "5");
        assert_eq!(activity.participant_count, "10");
    }

    #[test]
    fn rejects_login_html_as_a_score_page() {
        assert!(parse_score_html(r#"<form id="user-login"></form>"#).is_err());
    }

    #[test]
    fn skips_empty_activity_placeholders() {
        let html = r#"
            <form id="renluyensinhvien-xemdiem">
                <fieldset id="edit-main"><div class="fieldset-wrapper">
                    <fieldset><legend><span class="fieldset-legend">1. Học tập</span></legend>
                        <div class="fieldset-wrapper">
                            <table><tbody><tr class="odd">
                                <td colspan="8" class="empty message">Hiện tại chưa có dữ liệu</td>
                            </tr></tbody></table>
                        </div>
                    </fieldset>
                </div></fieldset>
            </form>
        "#;

        let report = parse_score_html(html).unwrap();
        assert!(report.sections[0].activities.is_empty());
    }
}
