use reqwest::header::COOKIE;

pub async fn req_sched(cookie: &str) -> Result<String, Box<dyn std::error::Error>> {
    let client = reqwest::Client::new();

    let response = client
        .get("https://portal.uit.edu.vn/api/sinh-vien/tkb/dang-ky")
        .header(COOKIE, cookie)
        .send()
        .await?
        .text()
        .await?;

    Ok(response)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cookie = std::env::var("UMS_PORTAL_SESSION")?;
    let response = req_sched(&cookie).await?;
    println!("{}", response);
    Ok(())
}
