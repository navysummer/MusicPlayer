//! 5sing（中国原创音乐基地）音源：https://5sing.kugou.com/
//! 搜索走 search.5sing.kugou.com/home/json，播放地址走 mobileapi.5sing.kugou.com/song/getSongUrl。

use super::{DirectUrl, OnlineSong};
use serde_json::Value;

const SEARCH: &str = "http://search.5sing.kugou.com/home/json";
const GETURL: &str = "http://mobileapi.5sing.kugou.com/song/getSongUrl";

fn song_from(v: &Value) -> Option<OnlineSong> {
    let id = v.get("songId")?.as_u64()?.to_string();
    let title = v.get("songName").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let artist = v.get("singer").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let album = v.get("albumName").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let cover = v.get("songImg").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let kind = v.get("typeEname").and_then(|x| x.as_str()).unwrap_or("yc").to_string();
    let duration = v
        .get("songTime")
        .and_then(|x| x.as_str())
        .or_else(|| v.get("duration").and_then(|x| x.as_str()))
        .map(|s| parse_duration(s))
        .unwrap_or(0);
    let mut song = OnlineSong::new("fivesing", id, title);
    song.artist = artist;
    song.album = album;
    song.duration = duration;
    song.cover = cover;
    song.ext = "mp3".to_string();
    song.free = true;
    song.extra = serde_json::json!({ "kind": kind });
    Some(song)
}

fn parse_duration(s: &str) -> u64 {
    let s = s.trim();
    let parts: Vec<u64> = s
        .split(':')
        .filter_map(|p| p.trim().parse::<u64>().ok())
        .collect();
    match parts.len() {
        3 => parts[0] * 3600 + parts[1] * 60 + parts[2],
        2 => parts[0] * 60 + parts[1],
        1 => parts[0],
        _ => 0,
    }
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let url = format!(
        "{}?keyword={}&sort=1&page=1&filter=0&type=0",
        SEARCH,
        super::uri_encode(kw)
    );
    let json = super::fetch_json(a, &url, &[("Referer", "https://5sing.kugou.com/")])?;
    let mut list = Vec::new();
    if let Some(arr) = json.get("list").and_then(|l| l.as_array()) {
        for item in arr {
            if let Some(s) = song_from(item) {
                list.push(s);
                if list.len() >= limit.max(1) {
                    break;
                }
            }
        }
    }
    Ok(list)
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let kind = song.extra_str("kind");
    let kind = if kind.is_empty() { "yc".to_string() } else { kind };
    let url = format!("{}?songid={}&songtype={}", GETURL, song.id, kind);
    let json = super::fetch_json(a, &url, &[("Referer", "https://5sing.kugou.com/")])?;
    let data = json.get("data");
    let mut play_url = String::new();
    for key in ["squrl", "hqurl", "lqurl"] {
        if let Some(u) = data
            .and_then(|d| d.get(key))
            .and_then(|x| x.as_str())
            .filter(|s| s.starts_with("http"))
        {
            play_url = u.to_string();
            break;
        }
    }
    if play_url.is_empty() {
        if let Some(u) = data
            .and_then(|d| d.get("squrl_backup"))
            .and_then(|x| x.as_str())
            .filter(|s| s.starts_with("http"))
        {
            play_url = u.to_string();
        }
    }
    if play_url.is_empty() {
        return Err("5sing 未返回可用播放地址".to_string());
    }
    let ext = super::ext_from_url(&play_url);
    Ok(DirectUrl {
        url: play_url,
        referer: "https://5sing.kugou.com/".to_string(),
        ext,
        quality: "sq".to_string(),
        preview: false,
    })
}

pub fn lyric(a: &ureq::Agent, song: &OnlineSong) -> Result<Option<String>, String> {
    let kind = song.extra_str("kind");
    let kind = if kind.is_empty() { "yc".to_string() } else { kind };
    let url = format!(
        "http://mobileapi.5sing.kugou.com/song/newget?songid={}&songtype={}&songfields=&userfields=",
        song.id, kind
    );
    let json = super::fetch_json(a, &url, &[("Referer", "https://5sing.kugou.com/")])?;
    let text = json
        .get("data")
        .and_then(|d| d.get("dynamicWords"))
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    if text.trim().len() > 8 {
        Ok(Some(text))
    } else {
        Ok(None)
    }
}

pub fn avatar(_a: &ureq::Agent, song: &OnlineSong) -> Result<Option<String>, String> {
    if song.cover.is_empty() {
        Ok(None)
    } else {
        Ok(Some(song.cover.clone()))
    }
}
