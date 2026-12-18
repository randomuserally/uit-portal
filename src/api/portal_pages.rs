//! Read-only access (GET, plus the POST lookups that only return data) to the portal's student endpoints that have no dedicated API module.

use std::time::Duration;

use anyhow::{Context, Result, bail};
use reqwest::{Client, header::COOKIE, redirect::Policy};
use serde_json::Value;

use crate::api::auth;
use crate::tabs::Tab;

const BASE: &str = "https://portal.uit.edu.vn";

/// Endpoints backing a tab; a `POST ` prefix marks a POST that only reads data (never a write).
/// Empty when the tab has no usable read-only endpoint.
pub fn endpoints(tab: Tab) -> &'static [&'static str] {
    match tab {
        Tab::HoanThiVaThiLai => &["/api/sinh-vien/hoan-thi"],
        Tab::PhucKhaoDiem => &["/api/sinh-vien/phuc-khao"],
        Tab::GiayXacNhan => &["/api/sinh-vien/giay-xac-nhan"],
        Tab::XacNhanChungChi => &["/api/sinh-vien/xac-nhan-chung-chi"],
        Tab::DangKyBangDiem => &["/api/sinh-vien/xin-bang-diem"],
        Tab::GiaHanHocPhi => &["/api/sinh-vien/gia-han-hoc-phi"],
        Tab::HocBong => &["/api/sinh-vien/hoc-bong", "POST /api/sv/scholarship-kkht"],
        Tab::HocPhi => &["POST /api/sv/tuition"],
        Tab::LichThi => &["POST /api/sv/exam-schedule"],
        Tab::LichCoiThi => &["POST /api/sv/invigilator-schedule"],
        Tab::DangKyGuiXe => &["/api/sinh-vien/gui-xe", "/api/sinh-vien/xe-dang-dung"],
        Tab::DangKyNgoaiTru => &["/api/sinh-vien/ngoai-tru"],
        Tab::DangKyKhamSucKhoe => &[
            "/api/sinh-vien/kham-suc-khoe",
            "/api/sinh-vien/kham-suc-khoe/minh-chung",
        ],
        Tab::KhoaLuanTotNghiep => &["/api/sinh-vien/khoa-luan"],
        Tab::DangKyXetTotNghiep => &["/api/sinh-vien/tot-nghiep"],
        _ => &[],
    }
}

pub fn handles(tab: Tab) -> bool {
    // The notices tab has its own paged loader (`api::announcements`).
    tab == Tab::ThongBao || !endpoints(tab).is_empty()
}

pub async fn fetch(tab: Tab) -> Result<Vec<Value>> {
    let session = auth::load_session()?
        .ok_or_else(|| anyhow::anyhow!("Không tìm thấy phiên đăng nhập UIT đã lưu"))?;
    let client = crate::api::http_client()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(20))
        .build()
        .context("could not create the portal client")?;

    let mut out = Vec::new();
    for endpoint in endpoints(tab) {
        let request = match endpoint.strip_prefix("POST ") {
            None => client.get(format!("{BASE}{endpoint}")),
            Some(path) => {
                let body = if path.ends_with("invigilator-schedule") {
                    invigilator_body(&client, &session.cookies).await?
                } else if path.ends_with("/tuition") {
                    tuition_body()
                } else {
                    serde_json::json!({})
                };
                client
                    .post(format!("{BASE}{path}"))
                    .header("Origin", BASE)
                    .json(&body)
            }
        };
        let response = request
            .header(COOKIE, &session.cookies)
            .send()
            .await
            .context("Không thể kết nối với máy chủ!")?;
        if response.status().is_redirection() {
            bail!("Phiên đăng nhập UIT đã hết hạn; vui lòng đăng nhập lại.");
        }
        if !response.status().is_success() {
            let status = response.status();
            // The portal explains refusals in `{"error": "..."}` (e.g. features not enabled for the account).
            let reason = response
                .json::<Value>()
                .await
                .ok()
                .and_then(|v| v["error"].as_str().map(str::to_owned));
            match reason {
                Some(reason) => bail!("Máy chủ UIT trả về HTTP {status}: {reason}"),
                None => bail!("Máy chủ UIT trả về HTTP {status}"),
            }
        }
        let body = response
            .text()
            .await
            .context("Không thể đọc phản hồi từ máy chủ!")?;
        out.push(serde_json::from_str(&body).context("Phản hồi của UIT không phải JSON hợp lệ")?);
    }
    Ok(out)
}

/// The invigilation lookup needs a year and semester; use the portal's own defaults.
async fn invigilator_body(client: &Client, cookies: &str) -> Result<Value> {
    let years: Value = client
        .get(format!("{BASE}/api/sinh-vien/xin-bang-diem"))
        .header(COOKIE, cookies)
        .send()
        .await
        .context("Không thể kết nối với máy chủ!")?
        .json()
        .await
        .context("Không đọc được năm học mặc định")?;
    Ok(serde_json::json!({
        "year_id": years["years"]["defaultYearId"],
        "semester": years["years"]["defaultSemester"],
    }))
}

/// Field lists the portal's own tuition page asks for (read from its public page script).
fn tuition_body() -> Value {
    serde_json::json!({
        "tuition_field_list": [
            "id", "semester", "year_id", "tuition_amount", "tuition_semester", "tuition_renewal",
            "reduction_amount", "tuition_credit_number", "must_be_paid", "paid", "remaining",
            "debt_in_advance", "payment_status", "late_payment_date", "period_1_due_date",
            "period_2_due_date", "renewal_date", "tuition_status", "paid_time", "note"
        ],
        "detail_field_list": [
            "id", "subject_id", "subject_code", "subject_name", "tuition_credit_number",
            "unit_price", "additional_tuition", "amount", "repayment", "improve", "note"
        ],
    })
}
