//! 酷我波点（Bodian）音源：https://bodian.kuwo.cn/
//! Kuwo 波点系 API。搜索走 bd-api.kuwo.cn，播放地址走 mobi.kuwo.cn convert_url_with_sign。

use super::{DirectUrl, OnlineSong};
use serde_json::Value;

const SEARCH: &str = "https://bd-api.kuwo.cn/api/search/music/list";
const CONVERT: &str = "https://mobi.kuwo.cn/mobi.s";
const DEV_ID: &str = "5f8a1c2b3d4e5f6a7b8c9d0e1f2a3b4c";

fn search_headers() -> [(&'static str, String); 10] {
    [
        ("User-Agent", "Dart/3.3 (dart:io)".to_string()),
        ("plat", "win".to_string()),
        ("channel", "W1".to_string()),
        ("brand", "Windows 11 Pro for Workstations".to_string()),
        ("net", "wifi".to_string()),
        ("content-type", "application/json".to_string()),
        ("ver", "1.1.5".to_string()),
        ("svrver", "13".to_string()),
        ("devid", DEV_ID.to_string()),
        ("qimei36", DEV_ID.to_string()),
    ]
}

fn headers_refs<'a>(h: &'a [(&'static str, String)]) -> Vec<(&'a str, &'a str)> {
    h.iter().map(|(k, v)| (*k, v.as_str())).collect()
}

fn song_from(v: &Value) -> Option<OnlineSong> {
    let id = v.get("id")?.as_u64()?.to_string();
    let title = v
        .get("SONGNAME")
        .and_then(|x| x.as_str())
        .or_else(|| v.get("name").and_then(|x| x.as_str()))
        .or_else(|| v.get("songName").and_then(|x| x.as_str()))
        .unwrap_or("")
        .to_string();
    let artist = v.get("artist").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let album = v.get("album").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let cover = v
        .get("albumPic")
        .and_then(|x| x.as_str())
        .or_else(|| v.get("pic").and_then(|x| x.as_str()))
        .unwrap_or("")
        .to_string();
    let duration = v.get("duration").and_then(|x| x.as_u64()).unwrap_or(0);
    let mut song = OnlineSong::new("bodian", id, title);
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
        "{}?pn=0&rn={}&keyword={}&correct=1&uid=-1&token=",
        SEARCH,
        limit.max(1),
        super::uri_encode(kw)
    );
    let headers = search_headers();
    let refs = headers_refs(&headers);
    let json = super::fetch_json(a, &url, &refs)?;
    let mut list = Vec::new();
    let data = json.get("data").and_then(|d| d.get("resultList")).and_then(|l| l.as_array());
    if let Some(arr) = data {
        for item in arr {
            if let Some(s) = song_from(item) {
                list.push(s);
            }
        }
    }
    Ok(list)
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    // 固定 user，避免随机造成不确定性
    let url = format!(
        "{}?f=web&user=850377327&source=kwplayerhd_ar_4.3.0.8_tianbao_T1A_qirui.apk&type=convert_url_with_sign&br=2000kflac&rid={}",
        CONVERT,
        song.id
    );
    let json = super::fetch_json(a, &url, &[("plat", "ar"), ("channel", "aliopen")])?;
    let play_url = json
        .get("data")
        .and_then(|d| d.get("url"))
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    if !play_url.starts_with("http") {
        return Err("波点未返回可用播放地址".to_string());
    }
    let mut ext = super::ext_from_url(&play_url);
    if ext.is_empty() {
        ext = "mp3".to_string();
    }
    Ok(DirectUrl {
        url: play_url,
        referer: "https://bodian.kuwo.cn/".to_string(),
        ext,
        quality: "lossless".to_string(),
        preview: false,
    })
}

pub fn lyric(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    // 波点歌词经 m.kuwo.cn，由全局 fallback 到网易云即可
    Ok(None)
}

pub fn avatar(_a: &ureq::Agent, song: &OnlineSong) -> Result<Option<String>, String> {
    if song.cover.is_empty() {
        Ok(None)
    } else {
        Ok(Some(song.cover.clone()))
    }
}

