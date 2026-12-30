//! 黑山音乐音源：https://www.163cn.cc/
//! 搜索可用（HTML 抓取），下载依赖夸克网盘解析，当前未内置夸克 Cookie，
//! 因此 resolve_url 返回明确提示。

use super::{DirectUrl, OnlineSong, fetch_text, strip_tags_html};

const BASE: &str = "https://www.163cn.cc";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/154.0.0.0 Safari/537.36";

fn li_items(html: &str) -> Vec<String> {
    let re = regex::Regex::new(r#"(?is)<li\b[^>]*>(.*?)</li>"#).unwrap();
    re.captures_iter(html).map(|c| c[1].to_string()).collect()
}

fn text_by_class(frag: &str, cls: &str) -> String {
    let pattern = format!(
        r#"(?is)<[a-z]+\b[^>]*class=["'][^"']*\b{}\b[^"']*["'][^>]*>(.*?)</[a-z]+>"#,
        regex::escape(cls)
    );
    if let Ok(re) = regex::Regex::new(&pattern) {
        if let Some(caps) = re.captures(frag) {
            return strip_tags_html(&caps[1]);
        }
    }
    String::new()
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let want = limit.max(1);
    let url = format!("{}/search.html?page=1&keyword={}", BASE, super::uri_encode(kw));
    let html = fetch_text(a, &url, &[("User-Agent", UA)])?;
    let mut out = Vec::new();
    for li in li_items(&html) {
        if out.len() >= want {
            break;
        }
        let Some((href, _)) = super::first_anchor_by_href(&li, r"/songs/\d+\.html") else {
            continue;
        };
        let id = super::path_id(&href, "songs");
        if id.is_empty() {
            continue;
        }
        let title = text_by_class(&li, "h3");
        if title.is_empty() {
            continue;
        }
        let artist = text_by_class(&li, "s");
        let detail = super::urljoin(BASE, &href);
        let mut s = OnlineSong::new("heishan", id.clone(), title);
        s.artist = artist;
        s.extra = serde_json::json!({ "song_id": id, "detail_url": detail });
        out.push(s);
    }
    Ok(out)
}

pub fn resolve_url(_a: &ureq::Agent, _song: &OnlineSong) -> Result<DirectUrl, String> {
    Err("黑山音乐的下载依赖夸克网盘解析，当前未配置夸克 Cookie，无法解析直链".to_string())
}

pub fn lyric(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}

pub fn avatar(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}
