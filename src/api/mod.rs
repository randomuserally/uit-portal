pub mod announcements;
pub mod article;
pub mod auth;
#[path = "conductScore.rs"]
pub mod conduct_score;
#[path = "examSchedule.rs"]
pub mod exam_schedule;
pub mod maintenance;
pub mod nms;
pub mod portal_pages;
pub mod profile;
pub mod score_table;
pub mod timetable;

/// Base HTTP client builder for every portal request.
///
/// UIT's hosts publish two IPs and one (45.122.249.78) is unreachable on some networks. Without a
/// connect timeout the OS waits 12+ s on it before trying the live one; 2 s is split across the
/// addresses, so a dead IP costs about a second while a live connection (milliseconds) is unaffected.
pub fn http_client() -> reqwest::ClientBuilder {
    reqwest::Client::builder().connect_timeout(std::time::Duration::from_secs(2))
}
