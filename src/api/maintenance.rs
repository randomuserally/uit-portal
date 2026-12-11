use std::time::Duration;

use anyhow::{Context, Result};
use reqwest::Client;
use serde::Deserialize;

const STATUS_URL: &str = "https://portal.uit.edu.vn/api/he-thong/trang-thai";

#[derive(Clone, Debug, Deserialize)]
pub struct MaintenanceStatus {
    pub dang_nang_cap: bool,
    #[serde(default)]
    pub thong_bao: Option<String>,
}

pub async fn fetch_status() -> Result<MaintenanceStatus> {
    Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .context("could not create the portal maintenance-status client")?
        .get(STATUS_URL)
        .send()
        .await
        .context("could not fetch the portal maintenance status")?
        .error_for_status()
        .context("portal maintenance-status request returned an error status")?
        .json()
        .await
        .context("could not parse the portal maintenance status")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deserializes_maintenance_status_and_ignores_additional_fields() {
        let status: MaintenanceStatus = serde_json::from_str(
            r#"{
                "dang_nang_cap": true,
                "bat_dau": "2026-12-10T23:22:18+07:00",
                "du_kien_xong": "2026-12-10T23:32:18+07:00",
                "thu_lai_sau_giay": 435,
                "thong_bao": "Hệ thống đang nâng cấp"
            }"#,
        )
        .unwrap();

        assert!(status.dang_nang_cap);
        assert_eq!(status.thong_bao.as_deref(), Some("Hệ thống đang nâng cấp"));
    }

    #[test]
    fn deserializes_status_only_responses_for_both_states() {
        let active: MaintenanceStatus = serde_json::from_str(r#"{"dang_nang_cap":true}"#).unwrap();
        let inactive: MaintenanceStatus =
            serde_json::from_str(r#"{"dang_nang_cap":false}"#).unwrap();

        assert!(active.dang_nang_cap);
        assert!(active.thong_bao.is_none());
        assert!(!inactive.dang_nang_cap);
        assert!(inactive.thong_bao.is_none());
    }

    #[test]
    fn rejects_responses_missing_status_fields() {
        assert!(serde_json::from_str::<MaintenanceStatus>("{}").is_err());
    }
}
