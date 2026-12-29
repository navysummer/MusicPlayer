//! Audius 音源：https://audius.co/
//! 公开 API，无需 Key。搜索 + 流式播放（`/v1/tracks/{id}/stream` 302 跳转到 CDN）。

use super::{DirectUrl, OnlineSong};
use serde_json::Value;

const API: &str = "https://api.audius.co/v1";

fn pick_artwork(artwork: &Value) -> String {
    for key in ["1000x1000", "480x480", "150x150"] {
        if let Some(u) = artwork.get(key).and_then(|v| v.as_str()) {
            if !u.is_empty() {
                return u.to_string();
            }
        }
    }
    String::new()
}

fn song_from(v: &Value) -> Option<OnlineSong> {
    let id = v.get("id")?.as_str()?.to_string();
    let title = v.get("title").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let user = v.get("user");
    let artist = user
        .and_then(|u| u.get("name").and_then(|x| x.as_str()))
        .or_else(|| user.and_then(|u| u.get("handle").and_then(|x| x.as_str())))
        .unwrap_or("")
        .to_string();
    let album = v
        .get("album_name")
        .and_then(|x| x.as_str())
        .or_else(|| v.get("playlist_name").and_then(|x| x.as_str()))
        .unwrap_or("")
        .to_string();
    let duration = v.get("duration").and_then(|x| x.as_f64()).unwrap_or(0.0) as u64;
    let cover = pick_artwork(v.get("artwork").unwrap_or(&Value::Null));
    let mut song = OnlineSong::new("audius", id, title);
    song.artist = artist;
    song.album = album;
    song.duration = duration;
    song.cover = cover;
    song.ext = "mp3".to_string();
    song.free = true;
    Some(song)
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let url = format!(
        "{}/tracks/search?query={}&limit={}&offset=0&app_name=musicdl",
        API,
        super::uri_encode(kw),
        limit.max(1)
    );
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

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let url = format!("{}/tracks/{}/stream?app_name=musicdl", API, song.id);
    // 探测实际扩展名（跟随 302 取 Content-Type）
    let mut ext = "mp3".to_string();
    if let Ok(resp) = a.head(&url).call() {
        if let Some(ct) = resp.header("content-type") {
            ext = super::normalize_codec_ext(&super::ext_from_url(ct));
        }
    }
    Ok(DirectUrl {
        url,
        referer: "https://audius.co/".to_string(),
        ext,
        quality: "stream".to_string(),
        preview: false,
    })
}

pub fn lyric(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    // Audius 不提供歌词
    Ok(None)
}

pub fn avatar(_a: &ureq::Agent, song: &OnlineSong) -> Result<Option<String>, String> {
    if song.cover.is_empty() {
        Ok(None)
    } else {
        Ok(Some(song.cover.clone()))
    }
}
