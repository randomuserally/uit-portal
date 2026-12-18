//! The school's public announcement list (`/api/public/announcements`), one page at a time.

use std::time::Duration;

use anyhow::{bail, Context, Result};
use serde_json::Value;

pub const PAGE_SIZE: u32 = 20;

fn url(category: Option<&str>, page: u32) -> String {
    let mut url =
        format!("https://portal.uit.edu.vn/api/public/announcements?page={page}&limit={PAGE_SIZE}");
    if let Some(category) = category {
        url.push_str("&category=");
        url.push_str(category);
    }
    url
}

pub async fn fetch(category: Option<&str>, page: u32) -> Result<Value> {
    // The slug goes straight into the query string, so only plain slugs are accepted.
    if let Some(c) = category {
        if c.is_empty()
            || !c
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        {
            bail!("chủ đề không hợp lệ");
        }
    }
    let client = crate::api::http_client()
        .timeout(Duration::from_secs(20))
        .build()
        .context("could not create the portal client")?;
    let response = client
        .get(url(category, page))
        .send()
        .await
        .context("Không thể kết nối với máy chủ!")?;
    if !response.status().is_success() {
        bail!("Máy chủ UIT trả về HTTP {}", response.status());
    }
    response
        .json()
        .await
        .context("Phản hồi của UIT không phải JSON hợp lệ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_the_page_url_with_an_optional_category() {
        assert!(url(None, 2).ends_with("page=2&limit=20"));
        assert!(url(Some("thong-bao-nghi-bu"), 1).ends_with("&category=thong-bao-nghi-bu"));
    }

    #[tokio::test]
    async fn rejects_categories_that_are_not_plain_slugs() {
        assert!(fetch(Some("a&page=9"), 1).await.is_err());
        assert!(fetch(Some(""), 1).await.is_err());
    }
}
