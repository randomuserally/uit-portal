use anyhow::{Context, Result, anyhow, bail};
use keyring::{Entry, Error as KeyringError};
use reqwest::{
    Client,
    cookie::{CookieStore, Jar},
    header::{CONTENT_TYPE, COOKIE},
    redirect::Policy,
};
use scraper::{Html, Selector};
use std::{
    collections::HashMap,
    future::Future,
    sync::Arc,
    thread,
    time::{Duration, SystemTime},
};
use url::Url;

const SERVICE: &str = "uit-portal";
const CREDENTIALS_ACCOUNT: &str = "credentials";
const SESSION_ACCOUNT: &str = "session";
const CONDUCT_SCORE_COOKIE_ACCOUNT: &str = "conduct-score-cookie";
const NMS_SESSION_ACCOUNT: &str = "nms-session";
const RAW_SECRET_PREFIX: &[u8] = b"raw:";
const CHUNKED_SECRET_PREFIX: &[u8] = b"chunks:";
// Windows Credential Manager rejects blobs over 2560 bytes (`CRED_MAX_CREDENTIAL_BLOB_SIZE`).
const MAX_KEYRING_BLOB_BYTES: usize = 2048;
const LOGIN_URL: &str = "https://portal.uit.edu.vn/api/auth/login";
const HOME_URL: &str = "https://portal.uit.edu.vn/trang-chu";
const PROFILE_IMAGE_URL: &str = "https://portal.uit.edu.vn/api/sinh-vien/anh-the";
const SESSION_SECONDS: u64 = 6 * 60 * 60;
pub const INVALID_CREDENTIALS_MESSAGE: &str =
    "Lỗi khi đăng nhập! Vui lòng kiểm tra lại MSSV và Mật khẩu và hãy thử lại sau ít phút!";

#[derive(Clone)]
pub struct SavedSession {
    pub cookies: String,
    pub expires_at: u64,
}

#[derive(Clone)]
pub struct SavedNmsSession {
    pub username: String,
    pub token: String,
    pub expires_at: u64,
}

pub struct PortalProfile {
    pub student_name: Option<String>,
    pub student_id: Option<String>,
    pub student_class: Option<String>,
    pub major: Option<String>,
    pub photo: Option<ProfilePhoto>,
    pub dashboard_stats: DashboardStats,
}

#[derive(Clone, Default)]
pub struct DashboardStats {
    pub cumulative_gpa: Option<String>,
    pub accumulated_credits: Option<String>,
    pub credits_progress: Option<String>,
    pub credits_details: Option<String>,
    pub credits_completion_percent: Option<f32>,
    pub conduct_score: Option<String>,
    pub previous_semester_gpa: Option<String>,
}

pub struct ProfilePhoto {
    pub content_type: String,
    pub bytes: Vec<u8>,
}

pub struct AuthenticatedSession {
    pub cookies: String,
    pub profile: PortalProfile,
}

pub fn run_on_tokio<F, T>(future: F) -> Result<tokio::sync::oneshot::Receiver<Result<T>>>
where
    F: Future<Output = Result<T>> + Send + 'static,
    T: Send + 'static,
{
    let (sender, receiver) = tokio::sync::oneshot::channel();
    thread::Builder::new()
        .name("uit-portal-network".to_owned())
        .spawn(move || {
            let result = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime.block_on(future),
                Err(error) => Err(error).context("could not start the portal Tokio runtime"),
            };
            let _ = sender.send(result);
        })
        .context("could not start the portal network worker")?;
    Ok(receiver)
}

trait SecretStore {
    fn get(&self, account: &str) -> Result<Option<Vec<u8>>>;
    fn set(&mut self, account: &str, secret: &[u8]) -> Result<()>;
    fn delete(&mut self, account: &str) -> Result<bool>;
}

struct KeyringSecretStore;

impl SecretStore for KeyringSecretStore {
    fn get(&self, account: &str) -> Result<Option<Vec<u8>>> {
        let entry = Entry::new(SERVICE, account).context("could not access the system keyring")?;
        match entry.get_secret() {
            Ok(secret) => Ok(Some(secret)),
            Err(KeyringError::NoEntry) => Ok(None),
            Err(error) => Err(error).context("could not read from the system keyring"),
        }
    }

    fn set(&mut self, account: &str, secret: &[u8]) -> Result<()> {
        let entry = Entry::new(SERVICE, account).context("could not access the system keyring")?;
        entry
            .set_secret(secret)
            .context("could not securely store data in the system keyring")
    }

    fn delete(&mut self, account: &str) -> Result<bool> {
        let entry = Entry::new(SERVICE, account).context("could not access the system keyring")?;
        match entry.delete_credential() {
            Ok(()) => Ok(true),
            Err(KeyringError::NoEntry) => Ok(false),
            Err(error) => Err(error).context("could not delete data from the system keyring"),
        }
    }
}

fn chunk_account(account: &str, index: usize) -> String {
    format!("{account}.chunk.{index}")
}

fn existing_chunk_count(store: &impl SecretStore, account: &str) -> usize {
    let Ok(Some(bytes)) = store.get(account) else {
        return 0;
    };
    bytes
        .strip_prefix(CHUNKED_SECRET_PREFIX)
        .and_then(|rest| std::str::from_utf8(rest).ok())
        .and_then(|count| count.parse::<usize>().ok())
        .unwrap_or(0)
}

fn delete_chunks_from(
    store: &mut impl SecretStore,
    account: &str,
    start_index: usize,
    old_count: usize,
) -> Result<()> {
    for index in start_index.. {
        let deleted = store.delete(&chunk_account(account, index))?;
        if !deleted && index >= old_count {
            break;
        }
    }
    Ok(())
}

fn store_secret_string(store: &mut impl SecretStore, account: &str, value: &str) -> Result<()> {
    let old_count = existing_chunk_count(store, account);
    let bytes = value.as_bytes();
    if RAW_SECRET_PREFIX.len() + bytes.len() <= MAX_KEYRING_BLOB_BYTES {
        let mut encoded = Vec::with_capacity(RAW_SECRET_PREFIX.len() + bytes.len());
        encoded.extend_from_slice(RAW_SECRET_PREFIX);
        encoded.extend_from_slice(bytes);
        store.set(account, &encoded)?;
        return delete_chunks_from(store, account, 0, old_count);
    }

    let chunks: Vec<&[u8]> = bytes.chunks(MAX_KEYRING_BLOB_BYTES).collect();
    for (index, chunk) in chunks.iter().enumerate() {
        store.set(&chunk_account(account, index), chunk)?;
    }

    let manifest = format!("chunks:{}", chunks.len());
    store.set(account, manifest.as_bytes())?;
    delete_chunks_from(store, account, chunks.len(), old_count)
}

fn load_secret_string(store: &impl SecretStore, account: &str) -> Result<Option<String>> {
    let Some(bytes) = store.get(account)? else {
        return Ok(None);
    };

    if let Some(raw) = bytes.strip_prefix(RAW_SECRET_PREFIX) {
        return String::from_utf8(raw.to_vec())
            .context("stored keyring data is not valid UTF-8")
            .map(Some);
    }

    if let Some(rest) = bytes.strip_prefix(CHUNKED_SECRET_PREFIX) {
        let count = std::str::from_utf8(rest)
            .context("stored keyring chunk count is not valid UTF-8")?
            .parse::<usize>()
            .context("stored keyring chunk count is malformed")?;
        let mut combined = Vec::new();
        for index in 0..count {
            let chunk = store
                .get(&chunk_account(account, index))?
                .ok_or_else(|| anyhow!("missing keyring chunk {index} for {account}"))?;
            combined.extend_from_slice(&chunk);
        }
        return String::from_utf8(combined)
            .context("stored keyring data is not valid UTF-8")
            .map(Some);
    }

    String::from_utf8(bytes)
        .context("stored keyring data is not valid UTF-8")
        .map(Some)
}

fn clear_secret_string(store: &mut impl SecretStore, account: &str) -> Result<()> {
    let old_count = existing_chunk_count(store, account);
    store.delete(account)?;
    delete_chunks_from(store, account, 0, old_count)
}

fn load_credentials_with(store: &impl SecretStore) -> Result<Option<(String, String)>> {
    let Some(stored) = load_secret_string(store, CREDENTIALS_ACCOUNT)
        .context("could not read credentials from the keyring")?
    else {
        return Ok(None);
    };

    let (username, password) = stored
        .split_once('\n')
        .ok_or_else(|| anyhow!("stored credentials are malformed"))?;
    Ok(Some((username.to_owned(), password.to_owned())))
}

fn load_session_with(store: &impl SecretStore) -> Result<Option<SavedSession>> {
    let Some(stored) = load_secret_string(store, SESSION_ACCOUNT)
        .context("could not read the session from the keyring")?
    else {
        return Ok(None);
    };

    let (expires_at, cookies) = stored
        .split_once('\n')
        .ok_or_else(|| anyhow!("stored session is malformed"))?;
    let expires_at = expires_at
        .parse::<u64>()
        .context("stored session expiry is malformed")?;
    if cookies.is_empty() {
        bail!("stored session does not contain cookies");
    }

    Ok(Some(SavedSession {
        cookies: cookies.to_owned(),
        expires_at,
    }))
}

fn load_nms_session_with(store: &impl SecretStore) -> Result<Option<SavedNmsSession>> {
    let Some(stored) = load_secret_string(store, NMS_SESSION_ACCOUNT)
        .context("could not read the NMS session from the keyring")?
    else {
        return Ok(None);
    };

    let mut fields = stored.splitn(3, '\n');
    let expires_at = fields
        .next()
        .ok_or_else(|| anyhow!("stored NMS session is malformed"))?
        .parse::<u64>()
        .context("stored NMS session expiry is malformed")?;
    let username = fields
        .next()
        .filter(|username| !username.is_empty())
        .ok_or_else(|| anyhow!("stored NMS session username is missing"))?;
    let token = fields
        .next()
        .filter(|token| !token.is_empty())
        .ok_or_else(|| anyhow!("stored NMS session token is missing"))?;

    Ok(Some(SavedNmsSession {
        username: username.to_owned(),
        token: token.to_owned(),
        expires_at,
    }))
}

fn save_nms_session_with(
    store: &mut impl SecretStore,
    username: &str,
    token: &str,
    expires_at: u64,
) -> Result<SavedNmsSession> {
    if username.trim().is_empty() || token.trim().is_empty() {
        bail!("NMS session username and token must not be empty");
    }

    store_secret_string(
        store,
        NMS_SESSION_ACCOUNT,
        &format!("{expires_at}\n{username}\n{token}"),
    )
    .context("could not securely store the NMS session token")?;

    Ok(SavedNmsSession {
        username: username.to_owned(),
        token: token.to_owned(),
        expires_at,
    })
}

fn save_login_with(
    store: &mut impl SecretStore,
    username: &str,
    password: &str,
    cookies: &str,
    expires_at: u64,
) -> Result<SavedSession> {
    store_secret_string(
        store,
        CREDENTIALS_ACCOUNT,
        &format!("{username}\n{password}"),
    )
    .context("could not securely store credentials")?;
    store_secret_string(store, SESSION_ACCOUNT, &format!("{expires_at}\n{cookies}"))
        .context("could not securely store the session cookies")?;

    Ok(SavedSession {
        cookies: cookies.to_owned(),
        expires_at,
    })
}

pub fn load_credentials() -> Result<Option<(String, String)>> {
    load_credentials_with(&KeyringSecretStore)
}

pub fn load_session() -> Result<Option<SavedSession>> {
    load_session_with(&KeyringSecretStore)
}

pub fn load_nms_session() -> Result<Option<SavedNmsSession>> {
    load_nms_session_with(&KeyringSecretStore)
}

pub fn save_nms_session(username: &str, token: &str) -> Result<SavedNmsSession> {
    let expires_at = now_unix_seconds()?
        .checked_add(18 * 60 * 60)
        .ok_or_else(|| anyhow!("NMS session expiry is out of range"))?;
    save_nms_session_with(&mut KeyringSecretStore, username, token, expires_at)
}

pub fn clear_nms_session() -> Result<()> {
    clear_secret_string(&mut KeyringSecretStore, NMS_SESSION_ACCOUNT)
        .context("could not clear the NMS session")
}

pub fn save_conduct_score_cookie(cookie: &str) -> Result<()> {
    if cookie.trim().is_empty() {
        bail!("conduct-score session cookie is empty");
    }

    store_secret_string(
        &mut KeyringSecretStore,
        CONDUCT_SCORE_COOKIE_ACCOUNT,
        cookie,
    )
    .context("could not securely store the conduct-score session cookie")
}

pub fn load_conduct_score_cookie() -> Result<Option<String>> {
    load_secret_string(&KeyringSecretStore, CONDUCT_SCORE_COOKIE_ACCOUNT)
        .context("could not read the conduct-score session cookie from the keyring")
}

pub fn save_login(username: &str, password: &str, cookies: &str) -> Result<SavedSession> {
    let expires_at = now_unix_seconds()?
        .checked_add(SESSION_SECONDS)
        .ok_or_else(|| anyhow!("session expiry is out of range"))?;
    save_login_with(
        &mut KeyringSecretStore,
        username,
        password,
        cookies,
        expires_at,
    )
}

pub fn clear_session() -> Result<()> {
    clear_secret_string(&mut KeyringSecretStore, SESSION_ACCOUNT)
        .context("could not clear the expired session")?;
    clear_nms_session()?;
    clear_secret_string(&mut KeyringSecretStore, CONDUCT_SCORE_COOKIE_ACCOUNT)
        .context("could not clear the conduct-score session cookie")?;
    clear_secret_string(&mut KeyringSecretStore, CONDUCT_SCORE_COOKIE_ACCOUNT)
        .context("could not clear the conduct-score session cookie")
}

pub async fn login(username: &str, password: &str) -> Result<AuthenticatedSession> {
    let jar = Arc::new(Jar::default());
    let client = Client::builder()
        .cookie_provider(jar.clone())
        .redirect(Policy::limited(10))
        .timeout(Duration::from_secs(20))
        .build()
        .context("could not create the portal client")?;

    let response = client
        .get(LOGIN_URL)
        .send()
        .await
        .context("could not open the portal login page")?;
    if !response.status().is_success() {
        bail!("portal login page returned HTTP {}", response.status());
    }

    let page_url = response.url().clone();
    let html = response
        .text()
        .await
        .context("could not read the portal login page")?;
    let (action_url, mut fields) = {
        let document = Html::parse_document(&html);
        let form_selector =
            Selector::parse("#kc-form-login").map_err(|error| anyhow!("{error}"))?;
        let input_selector =
            Selector::parse("#kc-form-login input").map_err(|error| anyhow!("{error}"))?;
        let form = document
            .select(&form_selector)
            .next()
            .ok_or_else(|| anyhow!("portal login form was not found"))?;
        let action = form
            .value()
            .attr("action")
            .ok_or_else(|| anyhow!("portal login form has no action"))?;
        let action_url = page_url
            .join(action)
            .context("portal login form has an invalid action URL")?;
        let fields: HashMap<String, String> = document
            .select(&input_selector)
            .filter_map(|input| {
                let name = input.value().attr("name")?;
                let value = input.value().attr("value").unwrap_or("");
                Some((name.to_owned(), value.to_owned()))
            })
            .collect();
        (action_url, fields)
    };
    fields.insert("username".to_owned(), username.to_owned());
    fields.insert("password".to_owned(), password.to_owned());

    client
        .post(action_url)
        .form(&fields)
        .send()
        .await
        .context("could not submit the portal login form")?;

    let home_url = Url::parse(HOME_URL)?;
    let verify_client = Client::builder()
        .cookie_provider(jar.clone())
        .redirect(Policy::none())
        .timeout(Duration::from_secs(20))
        .build()
        .context("could not create the portal session verifier")?;
    let response = verify_client
        .get(home_url.clone())
        .send()
        .await
        .context("could not verify the portal session")?;
    if response.status().as_u16() != 200 {
        bail!("{INVALID_CREDENTIALS_MESSAGE}");
    }

    let html = response
        .text()
        .await
        .context("could not read the portal home page")?;
    let mut profile = extract_student_profile(&html)?;
    profile.photo = fetch_profile_photo(&verify_client, None).await;
    let cookies = jar
        .cookies(&home_url)
        .and_then(|value| value.to_str().ok().map(str::to_owned))
        .filter(|cookies| !cookies.is_empty())
        .ok_or_else(|| anyhow!("portal returned HTTP 200 but no session cookies were received"))?;

    Ok(AuthenticatedSession { cookies, profile })
}

pub async fn validate_session(cookies: &str) -> Result<Option<PortalProfile>> {
    let client = Client::builder()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(20))
        .build()
        .context("could not create the portal session verifier")?;
    let response = client
        .get(HOME_URL)
        .header(COOKIE, cookies)
        .send()
        .await
        .context("could not reach the UIT portal to verify the session")?;
    if response.status().as_u16() != 200 {
        return Ok(None);
    }

    let html = response
        .text()
        .await
        .context("could not read the portal home page")?;
    let mut profile = extract_student_profile(&html)?;
    profile.photo = fetch_profile_photo(&client, Some(cookies)).await;
    Ok(Some(profile))
}

async fn fetch_profile_photo(client: &Client, cookies: Option<&str>) -> Option<ProfilePhoto> {
    let mut request = client.get(PROFILE_IMAGE_URL);
    if let Some(cookies) = cookies {
        request = request.header(COOKIE, cookies);
    }

    let photo = async {
        let response = request
            .send()
            .await
            .context("could not request the student profile photo")?;
        if response.status().as_u16() != 200 {
            bail!(
                "student profile photo endpoint returned HTTP {}",
                response.status()
            );
        }

        let content_type = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next())
            .map(str::trim)
            .filter(|value| value.starts_with("image/"))
            .ok_or_else(|| anyhow!("student profile photo response is not an image"))?
            .to_owned();
        let bytes = response
            .bytes()
            .await
            .context("could not read the student profile photo")?
            .to_vec();
        if bytes.is_empty() {
            bail!("student profile photo response was empty");
        }

        Ok::<ProfilePhoto, anyhow::Error>(ProfilePhoto {
            content_type,
            bytes,
        })
    }
    .await;

    match photo {
        Ok(photo) => Some(photo),
        Err(error) => {
            eprintln!("UIT portal: could not retrieve student profile photo: {error:#}");
            None
        }
    }
}

fn extract_student_profile(html: &str) -> Result<PortalProfile> {
    let document = Html::parse_document(html);
    let name_selector = Selector::parse(
        "p.text-xs.font-medium.uppercase.tracking-wider.text-muted-foreground + h2.font-heading",
    )
    .map_err(|error| anyhow!("invalid student-name selector: {error}"))?;
    let details_selector = Selector::parse(
        "p.text-xs.font-medium.uppercase.tracking-wider.text-muted-foreground + h2 + div span:not([aria-hidden='true'])",
    )
    .map_err(|error| anyhow!("invalid student-details selector: {error}"))?;

    let student_name = document
        .select(&name_selector)
        .next()
        .map(|heading| heading.text().collect::<String>().trim().to_owned())
        .filter(|name| !name.is_empty());
    let details: Vec<String> = document
        .select(&details_selector)
        .map(|element| element.text().collect::<String>().trim().to_owned())
        .filter(|value| !value.is_empty())
        .collect();

    Ok(PortalProfile {
        student_name,
        student_id: details.first().cloned(),
        student_class: details.get(1).cloned(),
        major: details.get(2).cloned(),
        photo: None,
        dashboard_stats: extract_dashboard_stats_from_document(&document)?,
    })
}

fn extract_dashboard_stats_from_document(document: &Html) -> Result<DashboardStats> {
    let card_selector = Selector::parse("section[aria-label='Chỉ số tổng quan'] > div")
        .map_err(|error| anyhow!("invalid dashboard-card selector: {error}"))?;
    let paragraph_selector = Selector::parse("p")
        .map_err(|error| anyhow!("invalid dashboard-text selector: {error}"))?;
    let progress_selector = Selector::parse("div[style*='width']")
        .map_err(|error| anyhow!("invalid dashboard-progress selector: {error}"))?;

    let mut stats = DashboardStats::default();
    for card in document.select(&card_selector) {
        let mut paragraphs = card.select(&paragraph_selector).map(|paragraph| {
            paragraph
                .text()
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        });
        let Some(label) = paragraphs.next() else {
            continue;
        };
        let Some(value) = paragraphs.next() else {
            continue;
        };

        match label.to_lowercase().as_str() {
            "gpa tích lũy" => stats.cumulative_gpa = Some(value),
            "số tc tích lũy" => {
                stats.accumulated_credits = Some(value);
                stats.credits_progress = paragraphs.next();
                stats.credits_details = paragraphs.next();
                stats.credits_completion_percent = card
                    .select(&progress_selector)
                    .find_map(|element| element.value().attr("style"))
                    .and_then(parse_width_percentage);
            }
            "điểm rèn luyện" => stats.conduct_score = Some(value),
            "gpa học kỳ trước" => stats.previous_semester_gpa = Some(value),
            _ => {}
        }
    }

    Ok(stats)
}

fn parse_width_percentage(style: &str) -> Option<f32> {
    let width = style.split(';').find_map(|declaration| {
        let (property, value) = declaration.split_once(':')?;
        property
            .trim()
            .eq_ignore_ascii_case("width")
            .then(|| value.trim().strip_suffix('%'))?
    })?;
    let percentage = width.parse::<f32>().ok()?;
    percentage.is_finite().then(|| percentage.clamp(0.0, 100.0))
}

fn now_unix_seconds() -> Result<u64> {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .context("system clock is before the Unix epoch")
        .map(|duration| duration.as_secs())
}

#[cfg(test)]
mod tests {
    use super::{
        MAX_KEYRING_BLOB_BYTES, NMS_SESSION_ACCOUNT, SESSION_ACCOUNT, SecretStore,
        clear_secret_string, extract_dashboard_stats_from_document, extract_student_profile,
        load_credentials_with, load_nms_session_with, load_session_with, save_login_with,
        save_nms_session_with,
    };
    use anyhow::{Result, bail};
    use keyring::Entry;
    use scraper::Html;
    use std::collections::HashMap;

    #[derive(Default)]
    struct MemoryStore {
        entries: HashMap<String, Vec<u8>>,
    }

    impl SecretStore for MemoryStore {
        fn get(&self, account: &str) -> Result<Option<Vec<u8>>> {
            Ok(self.entries.get(account).cloned())
        }

        fn set(&mut self, account: &str, secret: &[u8]) -> Result<()> {
            if secret.len() > 2560 {
                bail!("secret exceeds Windows CRED_MAX_CREDENTIAL_BLOB_SIZE");
            }
            self.entries.insert(account.to_owned(), secret.to_vec());
            Ok(())
        }

        fn delete(&mut self, account: &str) -> Result<bool> {
            Ok(self.entries.remove(account).is_some())
        }
    }

    #[test]
    fn extracts_student_profile_from_the_homepage_greeting() {
        let html = r#"
            <p class="text-xs font-medium uppercase tracking-wider text-muted-foreground">Xin chào,</p>
            <h2 class="font-heading text-2xl font-semibold text-foreground sm:text-3xl">Nguyễn Văn ABCXYZ</h2>
            <div class="flex flex-wrap items-center gap-x-3 gap-y-1 text-sm text-muted-foreground">
                <span class="font-mono text-foreground">26520000</span>
                <span aria-hidden="true">·</span>
                <span>KTMT2026.1</span>
                <span aria-hidden="true">·</span>
                <span>Khoa Kỹ thuật Máy tính</span>
            </div>
        "#;

        let profile = extract_student_profile(html).unwrap();
        assert_eq!(profile.student_name.as_deref(), Some("Nguyễn Văn ABCXYZ"));
        assert_eq!(profile.student_id.as_deref(), Some("26520000"));
        assert_eq!(profile.major.as_deref(), Some("Khoa Kỹ thuật Máy tính"));
        assert_eq!(profile.student_class.as_deref(), Some("KTMT2026.1"));
    }

    #[test]
    fn does_not_use_an_unrelated_heading_as_the_student_name() {
        let html = r#"
            <p class="text-xs font-medium uppercase tracking-wider text-muted-foreground">Xin chào,</p>
            <h2 class="other-heading">Not the student</h2>
        "#;

        assert_eq!(extract_student_profile(html).unwrap().student_name, None);
    }

    #[test]
    fn extracts_score_cards_and_credit_details_from_the_homepage() {
        let html = r#"
            <section aria-label="Chỉ số tổng quan">
                <div><p>GPA tích lũy</p><p>3.25</p></div>
                <div>
                    <p>Số TC tích lũy</p>
                    <p>12 / 128</p>
                    <p>Đạt 9.4% tín chỉ tốt nghiệp (tạm tính)</p>
                    <p>Đã học: 0 · ĐTB tích lũy: 0.00</p>
                    <div style="width: 9.4%"></div>
                </div>
                <div><p>Điểm rèn luyện</p><p>85</p></div>
                <div><p>GPA học kỳ trước</p><p>3.50</p></div>
            </section>
        "#;
        let document = Html::parse_document(html);
        let stats = extract_dashboard_stats_from_document(&document).unwrap();

        assert_eq!(stats.cumulative_gpa.as_deref(), Some("3.25"));
        assert_eq!(stats.accumulated_credits.as_deref(), Some("12 / 128"));
        assert_eq!(
            stats.credits_progress.as_deref(),
            Some("Đạt 9.4% tín chỉ tốt nghiệp (tạm tính)")
        );
        assert_eq!(
            stats.credits_details.as_deref(),
            Some("Đã học: 0 · ĐTB tích lũy: 0.00")
        );
        assert_eq!(stats.credits_completion_percent, Some(9.4));
        assert_eq!(stats.conduct_score.as_deref(), Some("85"));
        assert_eq!(stats.previous_semester_gpa.as_deref(), Some("3.50"));
    }

    #[test]
    fn missing_score_cards_leave_dashboard_stats_empty() {
        let document = Html::parse_document("<main>No score cards here</main>");
        let stats = extract_dashboard_stats_from_document(&document).unwrap();

        assert!(stats.cumulative_gpa.is_none());
        assert!(stats.accumulated_credits.is_none());
        assert!(stats.conduct_score.is_none());
        assert!(stats.previous_semester_gpa.is_none());
    }

    #[test]
    fn round_trips_small_credentials_and_prefixed_usernames() {
        let mut store = MemoryStore::default();
        save_login_with(
            &mut store,
            "chunks:23520001",
            "p@ss",
            "sid=abc",
            1_700_000_000,
        )
        .unwrap();

        assert_eq!(
            load_credentials_with(&store).unwrap(),
            Some(("chunks:23520001".to_owned(), "p@ss".to_owned()))
        );
        let session = load_session_with(&store).unwrap().unwrap();
        assert_eq!(session.cookies, "sid=abc");
        assert_eq!(session.expires_at, 1_700_000_000);
    }

    #[test]
    fn chunks_large_session_cookies_and_cleans_up_stale_chunks() {
        let mut store = MemoryStore::default();
        let large_cookies = "session=".to_owned() + &"á".repeat(MAX_KEYRING_BLOB_BYTES + 400);

        save_login_with(
            &mut store,
            "23520001",
            "secret",
            &large_cookies,
            1_800_000_000,
        )
        .unwrap();
        assert!(store.entries.len() > 2);

        let loaded = load_session_with(&store).unwrap().unwrap();
        assert_eq!(loaded.cookies, large_cookies);
        assert_eq!(loaded.expires_at, 1_800_000_000);

        save_login_with(&mut store, "23520001", "secret", "sid=small", 1_900_000_000).unwrap();
        assert_eq!(store.entries.len(), 2);
        let loaded = load_session_with(&store).unwrap().unwrap();
        assert_eq!(loaded.cookies, "sid=small");

        save_login_with(
            &mut store,
            "23520001",
            "secret",
            &large_cookies,
            2_000_000_000,
        )
        .unwrap();
        clear_secret_string(&mut store, SESSION_ACCOUNT).unwrap();
        assert!(load_session_with(&store).unwrap().is_none());
        assert_eq!(store.entries.len(), 1);
    }

    #[test]
    fn stores_and_loads_nms_tokens_with_their_account_and_expiry() {
        let mut store = MemoryStore::default();
        save_nms_session_with(&mut store, "26520001", "nms-token", 1_900_000_000).unwrap();

        let session = load_nms_session_with(&store).unwrap().unwrap();
        assert_eq!(session.username, "26520001");
        assert_eq!(session.token, "nms-token");
        assert_eq!(session.expires_at, 1_900_000_000);

        clear_secret_string(&mut store, NMS_SESSION_ACCOUNT).unwrap();
        assert!(load_nms_session_with(&store).unwrap().is_none());
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn uses_windows_native_keyring_backend() {
        let entry = Entry::new("uit-portal", "credentials").unwrap();
        assert!(
            entry
                .get_credential()
                .is::<keyring::windows::WinCredential>()
        );
    }
}
