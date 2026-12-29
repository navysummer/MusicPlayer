//! Free Music Archive（FMA）音源：https://freemusicarchive.org/
//! 搜索页面为 HTML，解析 .play-item[data-track-info] 的 JSON 属性。
//! 流地址直接取 playbackUrl（/stream/ 返回 audio/mpeg），无需额外请求。

use super::{DirectUrl, OnlineSong};
use serde_json::Value;

const SEARCH_URL: &str = "https://freemusicarchive.org/search/";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Safari/537.36";

// 提取 JSON 对象里某个字段的字符串
fn jstr(v: &Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let url = format!(
        "{}?quicksearch={}&pageSize={}&page=1",
        SEARCH_URL,
        super::uri_encode(kw),
        limit.max(1)
    );
    let html = super::fetch_text(
        a,
        &url,
        &[("User-Agent", UA), ("Referer", "https://freemusicarchive.org/")],
    )?;

    let mut list = Vec::new();
    // 每个 .play-item 以 data-track-info='{...}' 标记；逐个切段解析
    let marker = "data-track-info=";
    let mut idx = 0;
    let bytes = html.as_bytes();
    let mut segments: Vec<(usize, usize)> = Vec::new(); // (json_start, json_end)
    while let Some(rel) = html[idx..].find(marker) {
        let start = idx + rel + marker.len();
        // 跳过可能的前导空白和引号
        let mut s = start;
        while s < bytes.len() && (bytes[s] == b' ' || bytes[s] == b'\t') {
            s += 1;
        }
        let quote = if s < bytes.len() && (bytes[s] == b'\'' || bytes[s] == b'"') {
            let q = bytes[s];
            s += 1;
            Some(q)
        } else {
            None
        };
        let end = match quote {
            Some(q) => {
                let rel2 = html[s..].find(char::from(q)).ok_or("fma JSON 未闭合")?;
                s + rel2
            }
            None => {
                // 无引号，到行尾
                let rel2 = html[s..].find('\n').unwrap_or(html.len() - s);
                s + rel2
            }
        };
        segments.push((s, end));
        idx = end + 1;
    }

    for (js, je) in segments {
        if list.len() >= limit.max(1) {
            break;
        }
        let raw = &html[js..je];
        let json: Value = match serde_json::from_str(raw.trim()) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let id = jstr(&json, "id");
        if id.is_empty() {
            continue;
        }
        let title = jstr(&json, "title");
        if title.is_empty() {
            continue;
        }
        let artist = jstr(&json, "artistName");
        let album = jstr(&json, "albumTitle");
        let stream_url = jstr(&json, "playbackUrl");
        if stream_url.is_empty() {
            continue;
        }
        let mut song = OnlineSong::new("fma", id, title);
        song.artist = artist;
        song.album = album;
        song.ext = "mp3".to_string();
        song.free = true;
        song.extra["stream_url"] = Value::String(stream_url);
        list.push(song);
    }
    Ok(list)
}

pub fn resolve_url(_a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let url = song.extra_str("stream_url");
    if url.is_empty() {
        return Err("fma 缺少流地址".to_string());
    }
    Ok(DirectUrl {
        url,
        referer: "https://freemusicarchive.org/".to_string(),
        ext: "mp3".to_string(),
        quality: "high".to_string(),
        preview: false,
    })
}

pub fn lyric(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}

pub fn avatar(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}
