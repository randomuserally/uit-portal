use std::{time::Duration, time::SystemTime};

use anyhow::{Context, Result, anyhow, bail};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, de::DeserializeOwned};

use super::auth;

const LOGIN_URL: &str = "https://nms.uit.edu.vn/api/auth/login";
const QUOTA_URL: &str = "https://nms.uit.edu.vn/api/user/my-quota";
const SESSIONS_URL: &str = "https://nms.uit.edu.vn/api/user/my-sessions";
const REFERER: &str = "https://nms.uit.edu.vn/";

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Quota {
    pub username: String,
    pub full_name: String,
    pub department: String,
    pub email: String,
    pub billing_month: String,
    pub used_total_gb: f64,
    pub raw_total_gb: f64,
    pub bytes_exempted_gb: f64,
    pub bytes_exempted_mb: f64,
    pub used_download_gb: f64,
    pub used_upload_gb: f64,
    pub limit_display: String,
    pub remaining_gb: f64,
    pub percent_used: f64,
    pub is_exceeded: bool,
    pub is_unlimited: bool,
    pub status_text: String,
    pub status_badge: String,
    pub status_desc: String,
    pub last_updated: String,
    pub last_reconciled: String,
    pub daily: Option<DailyQuota>,
    pub usage_stats: Option<UsageStats>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct DailyQuota {
    pub day: String,
    pub quota_gb: f64,
    pub warn_percent: f64,
    pub used_gb: f64,
    pub percent: f64,
    pub exceeded: bool,
    pub exceeded_at: String,
    pub updated_at: String,
    pub unlimited: bool,
    pub mode: String,
    pub applies: bool,
    pub throttle_kbps: f64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct UsageStats {
    pub today_gb: f64,
    pub month_gb: f64,
    pub month_label: String,
    pub avg_gb: f64,
    pub active_days: u64,
    pub max_day: String,
    pub max_gb: f64,
    pub prev_month_label: String,
    pub prev_month_gb: f64,
    pub days: Vec<DailyUsage>,
    pub quota_gb: f64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct DailyUsage {
    pub day: String,
    pub gb: f64,
    pub sessions: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct NetworkSession {
    pub radacctid: u64,
    pub session_id: String,
    pub is_active: bool,
    pub nas_ip: String,
    pub nas_port: String,
    pub client_ip: String,
    pub client_mac: String,
    pub ap_ssid: String,
    pub start_time: String,
    pub stop_time: String,
    pub duration: String,
    pub upload_mb: f64,
    pub download_mb: f64,
    pub terminate_cause: String,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub quota: Quota,
    pub sessions: Vec<NetworkSession>,
}

#[derive(Deserialize)]
struct LoginResponse {
    success: bool,
    session_token: Option<String>,
}

#[derive(Debug)]
enum FetchError {
    Unauthorized,
    Other(anyhow::Error),
}

impl From<anyhow::Error> for FetchError {
    fn from(error: anyhow::Error) -> Self {
        Self::Other(error)
    }
}

pub async fn fetch_snapshot() -> Result<Snapshot> {
    let (username, password) = auth::load_credentials()?
        .ok_or_else(|| anyhow!("No saved UIT credentials are available in the system keyring"))?;
    let client = crate::api::http_client()
        .timeout(Duration::from_secs(20))
        .build()
        .context("could not create the NMS client")?;
    let token = get_session_token(&client, &username, &password, false).await?;

    match fetch_with_token(&client, &username, &token).await {
        Ok(snapshot) => Ok(snapshot),
        Err(FetchError::Unauthorized) => {
            let token = get_session_token(&client, &username, &password, true).await?;
            fetch_with_token(&client, &username, &token)
                .await
                .map_err(FetchError::into_result)
        }
        Err(error) => Err(error.into_result()),
    }
}

fn into_result(error: FetchError) -> anyhow::Error {
    match error {
        FetchError::Unauthorized => anyhow!("NMS rejected the refreshed session token"),
        FetchError::Other(error) => error,
    }
}

impl FetchError {
    fn into_result(self) -> anyhow::Error {
        into_result(self)
    }
}

async fn fetch_with_token(
    client: &Client,
    username: &str,
    token: &str,
) -> std::result::Result<Snapshot, FetchError> {
    let quota_url = format!(
        "{QUOTA_URL}?username={}",
        url::form_urlencoded::byte_serialize(username.as_bytes()).collect::<String>()
    );
    let sessions_url = format!(
        "{SESSIONS_URL}?username={}",
        url::form_urlencoded::byte_serialize(username.as_bytes()).collect::<String>()
    );
    let (quota, sessions) = tokio::try_join!(
        get_json::<Quota>(client, &quota_url, token),
        get_json::<Vec<NetworkSession>>(client, &sessions_url, token),
    )?;
    if quota.username.is_empty() || !quota.username.eq_ignore_ascii_case(username) {
        return Err(FetchError::Unauthorized);
    }
    Ok(Snapshot { quota, sessions })
}

async fn get_json<T: DeserializeOwned>(
    client: &Client,
    url: &str,
    token: &str,
) -> std::result::Result<T, FetchError> {
    let response = client
        .get(url)
        .header("accept", "*/*")
        .header("x-session-token", token)
        .header("referer", REFERER)
        .send()
        .await
        .context("could not retrieve NMS data")?;
    if matches!(
        response.status(),
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
    ) {
        return Err(FetchError::Unauthorized);
    }
    if !response.status().is_success() {
        return Err(FetchError::Other(anyhow!(
            "NMS request returned HTTP {}",
            response.status()
        )));
    }
    let value: serde_json::Value = response
        .json()
        .await
        .context("NMS returned an invalid response")
        .map_err(FetchError::Other)?;
    if value.get("success").and_then(serde_json::Value::as_bool) == Some(false)
        || value
            .get("error")
            .is_some_and(|error| !error.is_null() && error.as_str() != Some(""))
    {
        return Err(FetchError::Unauthorized);
    }
    serde_json::from_value(value)
        .context("NMS returned an unexpected response shape")
        .map_err(FetchError::Other)
}

async fn get_session_token(
    client: &Client,
    username: &str,
    password: &str,
    force_login: bool,
) -> Result<String> {
    if !force_login {
        if let Some(session) = auth::load_nms_session()?
            && session.username == username
            && session.expires_at > now_unix_seconds()?.saturating_add(30)
        {
            return Ok(session.token);
        }
    }

    let response = client
        .post(LOGIN_URL)
        .header("accept", "*/*")
        .header("content-type", "application/json")
        .header("referer", REFERER)
        .json(&serde_json::json!({ "username": username, "password": password }))
        .send()
        .await
        .context("could not log in to the NMS service")?;
    if !response.status().is_success() {
        bail!("NMS login returned HTTP {}", response.status());
    }
    let login: LoginResponse = response
        .json()
        .await
        .context("NMS returned an invalid login response")?;
    if !login.success {
        bail!("NMS login was rejected; check the saved UIT credentials");
    }
    let token = login
        .session_token
        .filter(|token| !token.trim().is_empty())
        .ok_or_else(|| anyhow!("NMS login succeeded without returning a session token"))?;
    auth::save_nms_session(username, &token)?;
    Ok(token)
}

fn now_unix_seconds() -> Result<u64> {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .context("system clock is before the Unix epoch")
        .map(|duration| duration.as_secs())
}
