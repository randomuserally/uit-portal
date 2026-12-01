use reqwest::{
    cookie::{CookieStore, Jar},
    header::SET_COOKIE,
    redirect::Policy,
    Client,
};
use scraper::{Html, Selector};
use std::{collections::HashMap, sync::Arc};

fn print_set_cookies(response: &reqwest::Response) {
    for cookie in response.headers().get_all(SET_COOKIE) {
        println!("Set-Cookie: {}", cookie.to_str().unwrap_or("<non-UTF8>"));
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let jar = Arc::new(Jar::default());

    let client = Client::builder()
        .cookie_provider(jar.clone())
        .redirect(Policy::limited(10))
        .build()?;

    let login_url = "https://portal.uit.edu.vn/api/auth/login";

    let response = client.get(login_url).send().await?;
    print_set_cookies(&response);

    let page_url = response.url().clone();
    let html = response.text().await?;

    let document = Html::parse_document(&html);
    let form_selector = Selector::parse("#kc-form-login")?;
    let input_selector = Selector::parse("#kc-form-login input")?;

    let form = document
        .select(&form_selector)
        .next()
        .ok_or("login form not found")?;

    let action = form
        .value()
        .attr("action")
        .ok_or("login form has no action")?;
    let action_url = page_url.join(action)?;

    let mut fields: HashMap<String, String> = document
        .select(&input_selector)
        .filter_map(|input| {
            let name = input.value().attr("name")?;
            let value = input.value().attr("value").unwrap_or("");
            Some((name.to_owned(), value.to_owned()))
        })
        .collect();

    fields.insert("username".into(), std::env::var("UIT_USR")?);
    fields.insert("password".into(), std::env::var("UIT_PSW")?);

    let result = client
        .post(action_url)
        .form(&fields)
        .send()
        .await?;

    print_set_cookies(&result);
    println!("HTTP status: {}", result.status());
    println!("Final URL: {}", result.url());

    if let Some(cookies) = jar.cookies(result.url()) {
        println!("Final cookies: {}", cookies.to_str().unwrap_or("<non-UTF8>"));
    }

    Ok(())
}