//! Ximalaya（喜马拉雅）音源：https://www.ximalaya.com/
//! 搜索返回单条声音（track）。播放地址优先用官方移动端 API
//! `m.ximalaya.com/tracks/{id}.json`（无需签名），失败再用电信代理 API。

use super::{DirectUrl, OnlineSong, fetch_json};
use serde_json::Value;

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36";

fn jstr(v: &Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn cover_of(v: &Value) -> String {
    for k in ["cover_path", "coverMiddle", "coverLarge", "coverSmall", "trackCoverPath"] {
        let s = jstr(v, k);
        if !s.is_empty() {
            return s;
        }
    }
    String::new()
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let url = format!(
        "https://www.ximalaya.com/revision/search?core=track&kw={}&page=1&rows={}&spellchecker=true&condition=relation&device=web",
        super::uri_encode(kw),
        limit.max(1)
    );
    let v = fetch_json(
        a,
        &url,
        &[("User-Agent", UA), ("Referer", "https://www.ximalaya.com/")],
    )?;
    let mut out = Vec::new();
    if let Some(arr) = v
        .get("data")
        .and_then(|d| d.get("result"))
        .and_then(|d| d.get("response"))
        .and_then(|d| d.get("docs"))
        .and_then(|d| d.as_array())
    {
        for item in arr {
            if out.len() >= limit.max(1) {
                break;
            }
            let id = jstr(item, "id");
            if id.is_empty() {
                continue;
            }
            let title = jstr(item, "title");
            let nickname = jstr(item, "nickname");
            let album = jstr(item, "album_title");
            let dur = item
                .get("duration")
                .and_then(|x| x.as_f64())
                .unwrap_or(0.0) as u64;
            let cover = cover_of(item);
            let mut s = OnlineSong::new("ximalaya", id, title);
            s.artist = nickname;
            s.album = album;
            s.duration = dur;
            s.cover = cover;
            out.push(s);
        }
    }
    Ok(out)
}

fn official_v2(a: &ureq::Agent, id: &str) -> Option<String> {
    let url = format!("https://m.ximalaya.com/tracks/{}.json", id);
    let v = fetch_json(
        a,
        &url,
        &[
            ("User-Agent", UA),
            ("Referer", &format!("https://m.ximalaya.com/sound/{}", id)),
        ],
    )
    .ok()?;
    let ret = v.get("ret").and_then(|x| x.as_i64()).unwrap_or(0);
    if !matches!(ret, 0 | 200) {
        return None;
    }
    for k in ["play_path_64", "play_path_32", "play_path"] {
        let s = jstr(&v, k);
        if s.starts_with("http") {
            return Some(s);
        }
    }
    None
}

fn telecom_api(a: &ureq::Agent, id: &str) -> Option<String> {
    let url = format!("https://api.telecom.ac.cn/ximalaya?all=0&trackid={}", id);
    let v = fetch_json(a, &url, &[("User-Agent", UA)]).ok()?;
    if let Some(arr) = v.get("AudioUrls").and_then(|x| x.as_array()) {
        for item in arr {
            let u = jstr(item, "url");
            if u.starts_with("http") {
                return Some(u);
            }
        }
    }
    None
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let id = song.id.trim();
    if id.is_empty() {
        return Err("喜马拉雅缺少声音 ID".to_string());
    }
    let url = official_v2(a, id)
        .or_else(|| telecom_api(a, id))
        .ok_or_else(|| "喜马拉雅未获取到播放地址（可能为付费/版权内容）".to_string())?;
    let ext = super::ext_from_url(&url);
    Ok(DirectUrl {
        url,
        referer: "https://m.ximalaya.com/".to_string(),
        ext,
        quality: "play".to_string(),
        preview: false,
    })
}

pub fn lyric(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}

pub fn avatar(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}
