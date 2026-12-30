//! 布谷音源：https://buguyy.top/
//! 未配置夸克 Cookie 时走网页直链路径（api/geturl）。

use super::{DirectUrl, OnlineSong, fetch_json};
use serde_json::Value;

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/151.0.0.0 Safari/537.36";

fn jstr(v: &Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let want = limit.max(1);
    let url = format!("https://buguyy.top/api/search?keyword={}", super::uri_encode(kw));
    let headers: [(&str, &str); 2] = [
        ("User-Agent", UA),
        ("Referer", "https://buguyy.top/"),
    ];
    let v = fetch_json(a, &url, &headers)?;
    let list = v.get("data").and_then(|d| d.as_array()).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for item in list {
        if out.len() >= want {
            break;
        }
        let id = jstr(&item, "id");
        if id.is_empty() {
            continue;
        }
        let mut s = OnlineSong::new("buguyy", id.clone(), jstr(&item, "title"));
        s.artist = jstr(&item, "singer");
        s.album = jstr(&item, "album");
        s.cover = jstr(&item, "picurl");
        s.extra = serde_json::json!({ "id": id });
        out.push(s);
    }
    Ok(out)
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let id = song.extra_str("id");
    if id.is_empty() {
        return Err("布谷音源缺少歌曲 id".to_string());
    }
    let url = format!("https://buguyy.top/api/geturl?id={}", id);
    let headers: [(&str, &str); 2] = [("User-Agent", UA), ("Referer", "https://buguyy.top/")];
    let v = fetch_json(a, &url, &headers)?;
    let dl = jstr(&v, "url");
    if dl.is_empty() || !dl.starts_with("http") {
        return Err("布谷音源未返回直链".to_string());
    }
    let ext = super::ext_from_url(&dl);
    Ok(DirectUrl {
        url: dl,
        referer: "https://buguyy.top/".to_string(),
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
