//! 快克音乐音源：https://www.kkws.cc/
//! 搜索可用（HTML 抓取），下载依赖夸克网盘解析，当前未内置夸克 Cookie，
//! 因此 resolve_url 返回明确提示。

use super::{DirectUrl, OnlineSong, fetch_text, strip_tags_html};

const BASE: &str = "https://www.kkws.cc";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36";

fn li_items(html: &str) -> Vec<String> {
    let re = regex::Regex::new(r#"(?is)<li\b[^>]*>(.*?)</li>"#).unwrap();
    re.captures_iter(html).map(|c| c[1].to_string()).collect()
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let want = limit.max(1);
    let url = format!("{}/search.html?key={}&page=1", BASE, super::uri_encode(kw));
    let html = fetch_text(a, &url, &[("User-Agent", UA)])?;
    let mut out = Vec::new();
    for li in li_items(&html) {
        if out.len() >= want {
            break;
        }
        // h2 a[href]
        let h2_re = regex::Regex::new(r#"(?is)<h2\b[^>]*>\s*<a\b[^>]*href=["']([^"']*)["'][^>]*>(.*?)</a>"#).unwrap();
        let Some(caps) = h2_re.captures(&li) else {
            continue;
        };
        let href = caps[1].to_string();
        let name = strip_tags_html(&caps[2]);
        if name.is_empty() || href.is_empty() {
            continue;
        }
        let detail = super::urljoin(BASE, &href);
        // 演唱：... in <small em>
        let singer_re = regex::Regex::new(r#"(?is)<small\b[^>]*>\s*<em\b[^>]*>(.*?)</em>\s*</small>"#).unwrap();
        let mut singer = String::new();
        for cap in singer_re.captures_iter(&li) {
            let t = strip_tags_html(&cap[1]);
            if let Some(rest) = t.strip_prefix("演唱：") {
                singer = rest.to_string();
            }
        }
        let mut s = OnlineSong::new("kkws", detail.clone(), name);
        s.artist = singer;
        s.extra = serde_json::json!({ "detail_url": detail });
        out.push(s);
    }
    Ok(out)
}

pub fn resolve_url(_a: &ureq::Agent, _song: &OnlineSong) -> Result<DirectUrl, String> {
    Err("快克音乐的下载依赖夸克网盘解析，当前未配置夸克 Cookie，无法解析直链".to_string())
}

pub fn lyric(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}

pub fn avatar(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}
