//! Joox 音源：https://www.joox.com/
//! 搜索走 cache.api.joox.com/openjoox/v2/search_type；
//! 歌曲元信息走 openjoox2/v1/track/{id}，需带 MD5 签名 secret（内置 session_key 即可）。

use super::{DirectUrl, OnlineSong};
use base64::Engine;
use serde_json::Value;

const SALT: &str = "Jo0x@t3Nc3nT";
const SESSION_KEY: &str = "2a5d97d05dc8fe238150184eaf3519ad";
const UID: &str = "142420656";

fn pquoted(v: &str) -> String {
    // Python urllib.parse.quote(v, safe="!*'()")
    let mut out = String::new();
    for b in v.bytes() {
        let c = b as char;
        if c.is_ascii_alphanumeric() || "_.-~!*'()".contains(c) {
            out.push(c);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn makesecret(params: &[(&str, &str)]) -> String {
    let qs: Vec<String> = params.iter().map(|(k, v)| format!("{}={}", k, pquoted(v))).collect();
    let s = format!("{}{}", SALT, qs.join("&"));
    format!("{:x}", md5::compute(s.as_bytes()))
}

fn decode_amp(s: &str) -> String {
    // 响应里的 URL 常带 HTML 转义的 &amp;
    s.replace("&amp;", "&")
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let url = format!(
        "https://cache.api.joox.com/openjoox/v2/search_type?country=hk&lang=zh_TW&key={}&type=0",
        super::uri_encode(kw)
    );
    let json = super::fetch_json(
        a,
        &url,
        &[
            ("Origin", "https://www.joox.com"),
            ("Referer", "https://www.joox.com/"),
            ("x-forwarded-for", "36.73.34.109"),
        ],
    )?;
    let mut list = Vec::new();
    if let Some(tracks) = json.get("tracks").and_then(|t| t.as_array()) {
        for track in tracks {
            if list.len() >= limit.max(1) {
                break;
            }
            let item = if let Some(first) = track.as_array().and_then(|x| x.first()) {
                first
            } else {
                track
            };
            let id = item.get("id").and_then(|x| x.as_str()).unwrap_or("");
            if id.is_empty() {
                continue;
            }
            let title = item.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
            if title.is_empty() {
                continue;
            }
            let artist = item
                .get("artist_list")
                .and_then(|x| x.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|s| s.get("name").and_then(|n| n.as_str()))
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default();
            let album = item.get("album_name").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let duration = item
                .get("play_duration")
                .and_then(|x| x.as_f64())
                .map(|d| d as u64)
                .unwrap_or(0);
            let cover = item
                .get("images")
                .and_then(|x| x.as_array())
                .and_then(|arr| arr.first())
                .and_then(|i| i.get("url"))
                .and_then(|u| u.as_str())
                .unwrap_or("")
                .to_string();
            let mut song = OnlineSong::new("joox", id, title);
            song.artist = artist;
            song.album = album;
            song.duration = duration;
            song.cover = cover;
            song.ext = "mp3".to_string();
            song.free = true;
            list.push(song);
        }
    }
    Ok(list)
}

fn track_meta(a: &ureq::Agent, id: &str) -> Result<Value, String> {
    let params = [
        ("country", "hk"),
        ("lang", "zh_TW"),
        ("lyric", "1"),
        ("fs", "1"),
        ("im", "0"),
        ("uid", UID),
        ("usk", SESSION_KEY),
        ("id", id),
    ];
    let secret = makesecret(&params);
    let path_id = id.replace('/', "_");
    let url = format!("https://cache.api.joox.com/openjoox2/v1/track/{}", path_id);
    let req = a
        .get(&url)
        .query("country", "hk")
        .query("lang", "zh_TW")
        .query("lyric", "1")
        .query("fs", "1")
        .query("im", "0")
        .query("uid", UID)
        .query("usk", SESSION_KEY)
        .query("secret", &secret)
        .set("Origin", "https://www.joox.com")
        .set("Referer", "https://www.joox.com/")
        .set("x-forwarded-for", "36.73.34.109");
    let text = req
        .call()
        .map_err(|e| super::describe_err(e))?
        .into_string()
        .map_err(|e| format!("joox 读取响应失败: {}", e))?;
    serde_json::from_str(&text).map_err(|e| format!("joox 解析失败: {}", e))
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let meta = track_meta(a, &song.id)?;
    let mut urls: Vec<String> = meta
        .get("play_url_list")
        .and_then(|x| x.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|u| u.as_str().map(|s| decode_amp(s)))
                .collect()
        })
        .unwrap_or_default();
    if let Some(u) = meta.get("refrain_url").and_then(|x| x.as_str()) {
        urls.push(decode_amp(u));
    }
    // 优先 mp3，其次 m4a
    let url = urls
        .iter()
        .find(|u| u.to_lowercase().contains(".mp3"))
        .or_else(|| urls.first())
        .cloned()
        .ok_or("joox 未返回播放地址")?;
    let ext = if url.to_lowercase().contains(".m4a") { "m4a" } else { "mp3" };
    Ok(DirectUrl {
        url,
        referer: "https://www.joox.com/".to_string(),
        ext: ext.to_string(),
        quality: "high".to_string(),
        preview: false,
    })
}

pub fn lyric(a: &ureq::Agent, song: &OnlineSong) -> Result<Option<String>, String> {
    let meta = track_meta(a, &song.id)?;
    let lrc = meta.get("lrc_content").and_then(|x| x.as_str()).unwrap_or("");
    if lrc.is_empty() {
        return Ok(None);
    }
    // lrc_content 为 base64 编码的 LRC 文本
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(lrc)
        .map_err(|e| format!("joox 歌词 base64 解码失败: {}", e))?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    if text.trim().is_empty() {
        Ok(None)
    } else {
        Ok(Some(text))
    }
}

pub fn avatar(_a: &ureq::Agent, song: &OnlineSong) -> Result<Option<String>, String> {
    if song.cover.is_empty() {
        Ok(None)
    } else {
        Ok(Some(song.cover.clone()))
    }
}
