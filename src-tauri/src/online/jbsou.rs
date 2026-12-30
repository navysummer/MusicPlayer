//! JBSou 聚合搜索音源：https://www.jbsou.cn/
//! 支持 netease / qq / kugou / kuwo，POST 首页表单返回相对 url，经重定向得直链。

use super::{DirectUrl, OnlineSong, post_form_json, redirect_url, urljoin};
use serde_json::Value;

const BASE: &str = "https://www.jbsou.cn/";
const SITES: [&str; 4] = ["netease", "qq", "kugou", "kuwo"];
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/151.0.0.0 Safari/537.36";

fn jstr(v: &Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn jstr_or(v: &Value, key: &str, fallback: &str) -> String {
    let s = jstr(v, key);
    if s.is_empty() {
        fallback.to_string()
    } else {
        s
    }
}

/// 访问首页，取回 mk_visit cookie 值（document.cookie="mk_visit=..."）。
fn fetch_mk_visit(a: &ureq::Agent) -> String {
    let html_headers: [(&str, &str); 3] = [
        ("User-Agent", UA),
        ("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8"),
        ("Accept-Language", "zh-CN,zh;q=0.9,en-US;q=0.8,en;q=0.7"),
    ];
    if let Ok(text) = super::fetch_text(a, BASE, &html_headers) {
        let re = regex::Regex::new(r#"document\.cookie="mk_visit=([^;"]+)"#).unwrap();
        if let Some(cap) = re.captures(&text) {
            if let Some(m) = cap.get(1) {
                return m.as_str().to_string();
            }
        }
    }
    String::new()
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let want = limit.max(1);
    let mk = fetch_mk_visit(a);
    let cookie = if mk.is_empty() {
        String::new()
    } else {
        format!("mk_visit={}", mk)
    };
    let mut out = Vec::new();
    for src in SITES {
        if out.len() >= want {
            break;
        }
        let body = format!(
            "input={}&filter=name&type={}&page=1",
            super::uri_encode(kw),
            src
        );
        let headers: [(&str, &str); 6] = [
            ("User-Agent", UA),
            ("Origin", BASE),
            ("X-Requested-With", "XMLHttpRequest"),
            ("Referer", BASE),
            ("Accept", "application/json, text/javascript, */*; q=0.01"),
            ("Cookie", cookie.as_str()),
        ];
        let v = match post_form_json(a, BASE, &headers, &body) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let list = v.get("data").and_then(|d| d.as_array()).cloned().unwrap_or_default();
        for item in list {
            if out.len() >= want {
                break;
            }
            let songid = jstr(&item, "songid");
            let url = jstr(&item, "url");
            if songid.is_empty() || url.is_empty() {
                continue;
            }
            let mut s = OnlineSong::new("jbsou", songid, jstr(&item, "name"));
            s.artist = jstr_or(&item, "artist", "").replace('/', ", ");
            s.album = jstr(&item, "album");
            s.cover = jstr_or(&item, "cover", "");
            s.extra = serde_json::json!({
                "path": url,
                "root_source": src,
            });
            out.push(s);
        }
    }
    Ok(out)
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let path = song.extra_str("path");
    if path.is_empty() {
        return Err("JBSou 缺少下载路径".to_string());
    }
    let url = urljoin(BASE, &path);
    let headers: [(&str, &str); 2] = [("User-Agent", UA), ("Referer", BASE)];
    let final_url = redirect_url(a, &url, &headers).unwrap_or_else(|_| url.clone());
    let ext = super::ext_from_url(&final_url);
    Ok(DirectUrl {
        url: final_url,
        referer: BASE.to_string(),
        ext,
        quality: "mp3".to_string(),
        preview: false,
    })
}

pub fn lyric(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}

pub fn avatar(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}
