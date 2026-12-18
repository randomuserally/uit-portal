//! A public announcement article (`/bai-viet/<slug>`), parsed from the page HTML into simple blocks
//! the UI can draw. Only http(s) and mailto links are kept.

use std::time::Duration;

use anyhow::{bail, Context, Result};
use scraper::{ElementRef, Html, Node, Selector};

const BASE: &str = "https://portal.uit.edu.vn";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub link: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Heading(u8, String),
    Para(Vec<Run>),
    Item(String, Vec<Run>),
    Quote(Vec<Run>),
    Table(Vec<Vec<String>>),
    Image(String),
    Rule,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Article {
    pub title: String,
    pub tags: Vec<String>,
    pub date: String,
    pub department: Option<String>,
    pub blocks: Vec<Block>,
}

pub fn article_url(slug: &str) -> String {
    format!("{BASE}/bai-viet/{slug}")
}

pub async fn fetch(slug: &str) -> Result<Article> {
    let client = crate::api::http_client()
        .timeout(Duration::from_secs(20))
        .build()
        .context("could not create the portal client")?;
    let response = client
        .get(article_url(slug))
        .send()
        .await
        .context("Không thể kết nối với máy chủ!")?;
    if !response.status().is_success() {
        bail!("Máy chủ UIT trả về HTTP {}", response.status());
    }
    let html = response
        .text()
        .await
        .context("Không thể đọc phản hồi từ máy chủ!")?;
    parse(&html)
}

const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct LoadedImage {
    pub bytes: Vec<u8>,
    pub format: image::ImageFormat,
    pub width: u32,
    #[allow(dead_code)] // kept with `width` for callers that need the aspect ratio
    pub height: u32,
}

/// Only images served by UIT itself are downloaded; anything else stays a link to the browser.
pub fn is_uit_image_url(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|u| {
        u.scheme() == "https"
            && u.host_str()
                .is_some_and(|h| h == "uit.edu.vn" || h.ends_with(".uit.edu.vn"))
    })
}

pub async fn fetch_image(url: &str) -> Result<LoadedImage> {
    if !is_uit_image_url(url) {
        bail!("ảnh không thuộc cổng UIT");
    }
    let client = crate::api::http_client()
        .timeout(Duration::from_secs(20))
        .build()
        .context("could not create the portal client")?;
    let response = client
        .get(url)
        .send()
        .await
        .context("Không thể kết nối với máy chủ!")?;
    if !response.status().is_success() {
        bail!("Máy chủ UIT trả về HTTP {}", response.status());
    }
    if response
        .content_length()
        .is_some_and(|n| n as usize > MAX_IMAGE_BYTES)
    {
        bail!("ảnh quá lớn");
    }
    let bytes = response
        .bytes()
        .await
        .context("Không thể đọc ảnh từ máy chủ!")?
        .to_vec();
    if bytes.len() > MAX_IMAGE_BYTES {
        bail!("ảnh quá lớn");
    }
    decode_info(bytes)
}

/// Format is taken from the bytes, never from the server's content type.
fn decode_info(bytes: Vec<u8>) -> Result<LoadedImage> {
    let format = image::guess_format(&bytes).context("không nhận ra định dạng ảnh")?;
    let (width, height) =
        image::ImageReader::with_format(std::io::Cursor::new(&bytes), format).into_dimensions()?;
    if width == 0 || height == 0 {
        bail!("ảnh rỗng");
    }
    Ok(LoadedImage {
        bytes,
        format,
        width,
        height,
    })
}

fn sel(css: &str) -> Selector {
    Selector::parse(css).expect("valid selector")
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn safe_url(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.starts_with("https://") || raw.starts_with("http://") || raw.starts_with("mailto:") {
        Some(raw.to_owned())
    } else if let Some(rest) = raw.strip_prefix("//") {
        Some(format!("https://{rest}"))
    } else if raw.starts_with('/') {
        Some(format!("{BASE}{raw}"))
    } else {
        None
    }
}

#[derive(Default)]
struct Builder {
    blocks: Vec<Block>,
    runs: Vec<Run>,
}

impl Builder {
    fn text(&mut self, text: &str, bold: bool, italic: bool, link: &Option<String>) {
        let mut t = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if t.is_empty() {
            // whitespace between inline siblings still separates words
            if let Some(last) = self.runs.last_mut().filter(|_| !text.is_empty()) {
                if !last.text.ends_with([' ', '\n']) {
                    last.text.push(' ');
                }
            }
            return;
        }
        if text.starts_with(char::is_whitespace) && !self.runs.is_empty() {
            t.insert(0, ' ');
        }
        if text.ends_with(char::is_whitespace) {
            t.push(' ');
        }
        self.runs.push(Run {
            text: t,
            bold,
            italic,
            link: link.clone(),
        });
    }

    fn take_runs(&mut self) -> Vec<Run> {
        let mut runs = std::mem::take(&mut self.runs);
        if let Some(first) = runs.first_mut() {
            first.text = first.text.trim_start().to_owned();
        }
        if let Some(last) = runs.last_mut() {
            last.text = last.text.trim_end().to_owned();
        }
        runs.retain(|r| !r.text.is_empty());
        runs
    }

    fn flush(&mut self) {
        let runs = self.take_runs();
        if !runs.is_empty() {
            self.blocks.push(Block::Para(runs));
        }
    }

    fn inline(&mut self, el: ElementRef, bold: bool, italic: bool, link: &Option<String>) {
        for child in el.children() {
            match child.value() {
                Node::Text(t) => self.text(t, bold, italic, link),
                Node::Element(e) => {
                    let Some(child_el) = ElementRef::wrap(child) else {
                        continue;
                    };
                    match e.name() {
                        "br" => self.runs.push(Run {
                            text: "\n".into(),
                            ..Run::default()
                        }),
                        "img" => {
                            self.flush();
                            if let Some(src) = e.attr("src").and_then(safe_url) {
                                self.blocks.push(Block::Image(src));
                            }
                        }
                        "strong" | "b" => self.inline(child_el, true, italic, link),
                        "em" | "i" => self.inline(child_el, bold, true, link),
                        "a" => {
                            let href = e.attr("href").and_then(safe_url).or_else(|| link.clone());
                            self.inline(child_el, bold, italic, &href)
                        }
                        "script" | "style" | "svg" => {}
                        _ => self.inline(child_el, bold, italic, link),
                    }
                }
                _ => {}
            }
        }
    }

    fn block(&mut self, el: ElementRef) {
        for child in el.children() {
            match child.value() {
                Node::Text(t) => self.text(t, false, false, &None),
                Node::Element(e) => {
                    let Some(c) = ElementRef::wrap(child) else {
                        continue;
                    };
                    match e.name() {
                        "p" => {
                            self.flush();
                            self.inline(c, false, false, &None);
                            self.flush();
                        }
                        n @ ("h1" | "h2" | "h3" | "h4" | "h5" | "h6") => {
                            self.flush();
                            let level = n[1..].parse().unwrap_or(3);
                            let text = squash(&c.text().collect::<String>());
                            if !text.is_empty() {
                                self.blocks.push(Block::Heading(level, text));
                            }
                        }
                        "ul" | "ol" => {
                            self.flush();
                            let ordered = e.name() == "ol";
                            for (i, li) in c
                                .children()
                                .filter_map(ElementRef::wrap)
                                .filter(|l| l.value().name() == "li")
                                .enumerate()
                            {
                                self.inline(li, false, false, &None);
                                let runs = self.take_runs();
                                if !runs.is_empty() {
                                    let marker = if ordered {
                                        format!("{}.", i + 1)
                                    } else {
                                        "•".into()
                                    };
                                    self.blocks.push(Block::Item(marker, runs));
                                }
                            }
                        }
                        "blockquote" => {
                            self.flush();
                            self.inline(c, false, false, &None);
                            let runs = self.take_runs();
                            if !runs.is_empty() {
                                self.blocks.push(Block::Quote(runs));
                            }
                        }
                        "table" => {
                            self.flush();
                            let rows: Vec<Vec<String>> = c
                                .select(&sel("tr"))
                                .map(|tr| {
                                    tr.select(&sel("th, td"))
                                        .map(|cell| squash(&cell.text().collect::<String>()))
                                        .collect()
                                })
                                .filter(|r: &Vec<String>| r.iter().any(|c| !c.is_empty()))
                                .collect();
                            if !rows.is_empty() {
                                self.blocks.push(Block::Table(rows));
                            }
                        }
                        "img" => {
                            self.flush();
                            if let Some(src) = e.attr("src").and_then(safe_url) {
                                self.blocks.push(Block::Image(src));
                            }
                        }
                        "hr" => {
                            self.flush();
                            self.blocks.push(Block::Rule);
                        }
                        "br" => self.flush(),
                        "script" | "style" | "svg" => {}
                        // a/strong/em/span at block level are inline content of an implicit paragraph
                        "a" | "strong" | "b" | "em" | "i" | "span" | "u" => {
                            let mut one = Builder::default();
                            one.runs = std::mem::take(&mut self.runs);
                            let tmp = el_wrap_inline(&mut one, c, e.name());
                            self.runs = tmp;
                        }
                        _ => {
                            self.flush();
                            self.block(c);
                            self.flush();
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

/// Inline element met in block context: keep its runs in the pending paragraph.
fn el_wrap_inline(b: &mut Builder, el: ElementRef, name: &str) -> Vec<Run> {
    let link = (name == "a")
        .then(|| el.value().attr("href").and_then(safe_url))
        .flatten();
    b.inline(
        el,
        matches!(name, "strong" | "b"),
        matches!(name, "em" | "i"),
        &link,
    );
    std::mem::take(&mut b.runs)
}

pub fn parse(html: &str) -> Result<Article> {
    let doc = Html::parse_document(html);
    let article = doc
        .select(&sel("article"))
        .next()
        .context("Không tìm thấy nội dung bài viết")?;
    let title = article
        .select(&sel("h1"))
        .next()
        .map(|h| squash(&h.text().collect::<String>()))
        .filter(|t| !t.is_empty())
        .context("Không tìm thấy tiêu đề bài viết")?;
    let tags = article
        .select(&sel("a[href^=\"/chuyen-muc/\"]"))
        .map(|a| squash(&a.text().collect::<String>()))
        .filter(|t| !t.is_empty())
        .collect();
    let date = article
        .select(&sel("time"))
        .next()
        .map(|t| squash(&t.text().collect::<String>()))
        .unwrap_or_default();
    let department = article
        .select(&sel("h1 + div > span"))
        .filter(|s| s.select(&sel("time")).next().is_none())
        .map(|s| squash(&s.text().collect::<String>()))
        .find(|t| !t.is_empty());
    let mut b = Builder::default();
    if let Some(body) = article.select(&sel(".prose-content")).next() {
        b.block(body);
        b.flush();
    }
    Ok(Article {
        title,
        tags,
        date,
        department,
        blocks: b.blocks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"<html><body><main><article>
      <a href="/bai-viet">Quay lại</a>
      <div><a href="/chuyen-muc/nghi-bu">Thông báo Nghỉ - Bù</a></div>
      <h1 class="x">Học bù   IT001</h1>
      <div><span><svg><path d=""/></svg><time dateTime="2026-12-18T01:04:41Z">Thứ Sáu, 18/12/2026</time></span><span>Phòng Đào tạo</span></div>
      <div class="prose-content text-foreground">
        <p>CBGD : <strong>Phạm An</strong></p>
        <p>Xem <a href="/media/doc/1/file">tệp đính kèm</a> và <a href="javascript:alert(1)">xấu</a><br>dòng 2</p>
        <h2>Lịch</h2>
        <ul><li>Tiết 1</li><li><em>Tiết 2</em></li></ul>
        <table><tr><th>Lớp</th><th>Phòng</th></tr><tr><td>R123</td><td>B3.22</td></tr></table>
        <p><img src="/media/x.png"></p>
        <div><span>Cuối</span> <b>bài</b></div>
      </div></article></main></body></html>"#;

    #[test]
    fn parses_header_and_body_blocks() {
        let a = parse(PAGE).unwrap();
        assert_eq!(a.title, "Học bù IT001");
        assert_eq!(a.tags, vec!["Thông báo Nghỉ - Bù"]);
        assert_eq!(a.date, "Thứ Sáu, 18/12/2026");
        assert_eq!(a.department.as_deref(), Some("Phòng Đào tạo"));
        let b = &a.blocks;
        let Block::Para(p0) = &b[0] else {
            panic!("{b:?}")
        };
        assert_eq!(p0[0].text, "CBGD : ");
        assert!(p0[1].bold && p0[1].text == "Phạm An");
        let Block::Para(p1) = &b[1] else { panic!() };
        let link = p1.iter().find(|r| r.text == "tệp đính kèm").unwrap();
        assert_eq!(
            link.link.as_deref(),
            Some("https://portal.uit.edu.vn/media/doc/1/file")
        );
        assert!(p1.iter().find(|r| r.text == "xấu").unwrap().link.is_none());
        assert!(p1.iter().any(|r| r.text == "\n"));
        assert_eq!(b[2], Block::Heading(2, "Lịch".into()));
        assert!(matches!(&b[3], Block::Item(m, r) if m == "•" && r[0].text == "Tiết 1"));
        assert!(matches!(&b[4], Block::Item(_, r) if r[0].italic));
        assert_eq!(
            b[5],
            Block::Table(vec![
                vec!["Lớp".into(), "Phòng".into()],
                vec!["R123".into(), "B3.22".into()]
            ])
        );
        assert_eq!(
            b[6],
            Block::Image("https://portal.uit.edu.vn/media/x.png".into())
        );
        let Block::Para(last) = &b[7] else { panic!() };
        assert_eq!(
            last.iter().map(|r| r.text.as_str()).collect::<String>(),
            "Cuối bài"
        );
    }

    #[test]
    fn only_uit_https_images_are_downloaded() {
        assert!(is_uit_image_url("https://portal.uit.edu.vn/media/x.png"));
        assert!(is_uit_image_url("https://uit.edu.vn/a.jpg"));
        assert!(!is_uit_image_url("http://portal.uit.edu.vn/a.png"));
        assert!(!is_uit_image_url(
            "https://evil.com/portal.uit.edu.vn/a.png"
        ));
        assert!(!is_uit_image_url("https://uit.edu.vn.evil.com/a.png"));
    }

    #[test]
    fn image_info_comes_from_the_bytes() {
        let mut png = Vec::new();
        image::DynamicImage::new_rgb8(3, 2)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let info = decode_info(png).unwrap();
        assert_eq!(
            (info.width, info.height, info.format),
            (3, 2, image::ImageFormat::Png)
        );
        assert!(decode_info(b"<html>".to_vec()).is_err());
    }

    #[test]
    fn rejects_pages_without_an_article() {
        assert!(parse("<html><body>login</body></html>").is_err());
    }
}
