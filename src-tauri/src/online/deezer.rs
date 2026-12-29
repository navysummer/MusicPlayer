//! Deezer 音源：https://www.deezer.com/
//! 官方公开搜索 API（无需 Key）。播放使用免费 30 秒试听（preview），完整下载需第三方镜像。

use super::{DirectUrl, OnlineSong};
use serde_json::Value;

const API: &str = "https://api.deezer.com";

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let url = format!("{}/search?q={}&limit={}", API, super::uri_encode(kw), limit.max(1));
    let json = super::fetch_json(a, &url, &[])?;
    let mut list = Vec::new();
    if let Some(arr) = json.get("data").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(s) = song_from(item) {
                list.push(s);
            }
        }
    }
    Ok(list)
}

fn song_from(v: &Value) -> Option<OnlineSong> {
    let id = v.get("id")?.as_u64()?.to_string();
    let title = v.get("title").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let artist = v
        .get("artist")
        .and_then(|a| a.get("name").and_then(|x| x.as_str()))
        .unwrap_or("")
        .to_string();
    let album = v
        .get("album")
        .and_then(|a| a.get("title").and_then(|x| x.as_str()))
        .unwrap_or("")
        .to_string();
    let cover = v
        .get("album")
        .and_then(|a| a.get("cover_medium").and_then(|x| x.as_str()))
        .unwrap_or("")
        .to_string();
    let duration = v.get("duration").and_then(|x| x.as_u64()).unwrap_or(0);
    let preview = v.get("preview").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let mut song = OnlineSong::new("deezer", id, title);
    song.artist = artist;
    song.album = album;
    song.duration = duration;
    song.cover = cover;
    song.ext = "mp3".to_string();
    song.free = true;
    if !preview.is_empty() {
        song.extra["url"] = serde_json::Value::String(preview);
    }
    Some(song)
}

pub fn resolve_url(_a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let url = song.extra_str("url");
    if url.is_empty() {
        return Err("Deezer 未提供试听地址".to_string());
    }
    Ok(DirectUrl {
        url,
        referer: "https://www.deezer.com/".to_string(),
        ext: "mp3".to_string(),
        quality: "preview".to_string(),
        preview: true,
    })
}

pub fn lyric(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}

pub fn avatar(_a: &ureq::Agent, song: &OnlineSong) -> Result<Option<String>, String> {
    if song.cover.is_empty() {
        Ok(None)
    } else {
        Ok(Some(song.cover.clone()))
    }
}
