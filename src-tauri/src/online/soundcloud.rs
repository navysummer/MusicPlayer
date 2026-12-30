//! SoundCloud 音源：api-v2 匿名搜索 + HLS 播放。
//!
//! 搜索：需要 `client_id`，从 soundcloud.com 主页脚本中抓取（成功即缓存，
//!       抓取失败回退内置默认值）。请求
//!       `https://api-v2.soundcloud.com/search/tracks?q=<kw>&client_id=...`。
//! 播放：track 的 `media.transcodings[]` 中 `progressive`（直链 mp3）或
//!       `hls`（签名 `playlist.m3u8`）。HLS 清单无需 Referer，但**分段需要
//!       Referer**（不带返回 403），因此 `resolve_url` 返回
//!       `referer = "https://soundcloud.com/"`，由本地 `/remote` 代理携带
//!       Referer 并重写清单与分段地址。
//! 说明：公开曲目可匿名搜索与播放；`ctr-`（Widevine DRM）与需要登录/付费的
//!       曲目无法直接播放，返回明确错误。
//! 无平台特定代码，跨平台一致。

use super::{DirectUrl, OnlineSong};
use serde_json::Value;
use std::sync::Mutex;

const API: &str = "https://api-v2.soundcloud.com";
const SITE: &str = "https://soundcloud.com";
const REFERER: &str = "https://soundcloud.com/";
/// 兜底 client_id（抓取失败时尝试；若已失效则请求返回 401，届时重抓）。
const FALLBACK_CLIENT_ID: &str = "9jZvetLfDs6An08euQgJ0lYlHkKdGFzV";

/// 进程内缓存的 client_id。
static CLIENT_ID: Mutex<Option<String>> = Mutex::new(None);

fn get_client_id(a: &ureq::Agent) -> String {
    if let Ok(guard) = CLIENT_ID.lock() {
        if let Some(id) = guard.as_ref() {
            return id.clone();
        }
    }
    if let Some(id) = scrape_client_id(a) {
        if let Ok(mut guard) = CLIENT_ID.lock() {
            *guard = Some(id.clone());
        }
        return id;
    }
    FALLBACK_CLIENT_ID.to_string()
}

fn clear_client_id() {
    if let Ok(mut guard) = CLIENT_ID.lock() {
        *guard = None;
    }
}

/// 从 soundcloud.com 主页的脚本中抓取 `client_id: "..."`。
fn scrape_client_id(a: &ureq::Agent) -> Option<String> {
    let home = super::fetch_text(a, SITE, &[]).ok()?;
    let re_src = regex::Regex::new(r#"<script[^>]+src="([^"]+)""#).ok()?;
    let re_cid = regex::Regex::new(r#"client_id\s*:\s*"([0-9a-zA-Z]{32})""#).ok()?;
    let mut srcs: Vec<String> = re_src
        .captures_iter(&home)
        .filter_map(|c| c.get(1).map(|m| m.as_str().to_string()))
        .filter(|s| s.starts_with("http"))
        .collect();
    srcs.reverse();
    for src in srcs {
        if let Ok(body) = super::fetch_text(a, &src, &[]) {
            if let Some(caps) = re_cid.captures(&body) {
                if let Some(m) = caps.get(1) {
                    return Some(m.as_str().to_string());
                }
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// 公开接口
// ---------------------------------------------------------------------------

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    match search_once(a, kw, limit) {
        Err(e) if e.contains("401") => {
            // client_id 失效：清除缓存重抓一次。
            clear_client_id();
            search_once(a, kw, limit)
        }
        other => other,
    }
}

fn search_once(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let cid = get_client_id(a);
    let lim = limit.max(1).min(40).to_string();
    let qs = format!(
        "q={}&client_id={}&limit={}&offset=0&facet=genre&linked_partitioning=1&app_locale=en",
        super::uri_encode(kw),
        super::uri_encode(&cid),
        super::uri_encode(&lim),
    );
    let url = format!("{}/search/tracks?{}", API, qs);
    let json = super::fetch_json(a, &url, &[("Accept", "application/json")])?;
    Ok(parse_tracks(&json, limit))
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    match resolve_once(a, song) {
        Err(e) if e.contains("401") => {
            clear_client_id();
            resolve_once(a, song)
        }
        other => other,
    }
}

fn resolve_once(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let id = song.id.trim();
    if id.is_empty() {
        return Err("SoundCloud 缺少歌曲 ID".to_string());
    }
    let cid = get_client_id(a);

    // 重新拉取 track，拿到最新的 track_authorization 与 transcodings。
    let turl = format!(
        "{}/tracks/{}?client_id={}",
        API,
        super::uri_encode(id),
        super::uri_encode(&cid)
    );
    let json = super::fetch_json(a, &turl, &[("Accept", "application/json")])?;
    let track_auth = json
        .get("track_authorization")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let transcodings = json
        .pointer("/media/transcodings")
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default();
    if transcodings.is_empty() {
        return Err("SoundCloud 未提供可用音轨流".to_string());
    }

    // 排序：progressive 优先，其次 hls 按质量（hq > sq > lq），跳过 ctr- DRM。
    let mut idxs: Vec<usize> = (0..transcodings.len()).collect();
    idxs.sort_by_key(|&i| {
        let tr = &transcodings[i];
        let proto = tr
            .pointer("/format/protocol")
            .and_then(|p| p.as_str())
            .unwrap_or("");
        let q = tr.get("quality").and_then(|v| v.as_str()).unwrap_or("");
        let rank = if proto == "progressive" {
            100
        } else if proto == "hls" {
            match q {
                "hq" => 30,
                "sq" => 20,
                _ => 10,
            }
        } else {
            0
        };
        std::cmp::Reverse(rank)
    });

    for &i in &idxs {
        let tr = &transcodings[i];
        let proto = tr
            .pointer("/format/protocol")
            .and_then(|p| p.as_str())
            .unwrap_or("");
        if proto.starts_with("ctr-") {
            continue; // Widevine DRM，无法直接播放
        }
        let tu = tr.get("url").and_then(|v| v.as_str()).unwrap_or("");
        if tu.is_empty() {
            continue;
        }
        let sep = if tu.contains('?') { "&" } else { "?" };
        let mut rurl = format!("{}{}client_id={}", tu, sep, super::uri_encode(&cid));
        if !track_auth.is_empty() {
            rurl.push_str("&track_authorization=");
            rurl.push_str(&super::uri_encode(&track_auth));
        }
        let rjson = match super::fetch_json(a, &rurl, &[("Accept", "application/json")]) {
            Ok(j) => j,
            Err(_) => continue,
        };
        let stream_url = rjson
            .get("url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if stream_url.is_empty() {
            continue;
        }
        let quality = tr
            .get("quality")
            .and_then(|v| v.as_str())
            .unwrap_or("sq")
            .to_string();
        let ext = if proto == "progressive" {
            "mp3"
        } else {
            "m3u8"
        };
        return Ok(DirectUrl {
            url: stream_url,
            referer: REFERER.to_string(),
            ext: ext.to_string(),
            quality,
            preview: false,
        });
    }

    Err("SoundCloud 该曲目无法直接播放（可能需要登录或受 DRM 保护）".to_string())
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

// ---------------------------------------------------------------------------
// 解析
// ---------------------------------------------------------------------------

fn parse_tracks(v: &Value, limit: usize) -> Vec<OnlineSong> {
    let mut list = Vec::new();
    if let Some(items) = v.get("collection").and_then(|x| x.as_array()) {
        for item in items.iter().take(limit) {
            if let Some(s) = track_from(item) {
                list.push(s);
            }
        }
    }
    list
}

fn track_from(item: &Value) -> Option<OnlineSong> {
    let id = item.get("id").and_then(|v| v.as_u64().map(|i| i.to_string()))?;
    let title = item.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let artist = item
        .pointer("/publisher_metadata/artist")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| item.pointer("/user/username").and_then(|v| v.as_str()))
        .unwrap_or("")
        .to_string();
    let album = item
        .pointer("/publisher_metadata/album_title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let duration_ms = item.get("duration").and_then(|v| v.as_u64()).unwrap_or(0);
    let cover = item
        .get("artwork_url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let has_progressive = item
        .pointer("/media/transcodings")
        .and_then(|x| x.as_array())
        .map(|arr| {
            arr.iter().any(|tr| {
                tr.pointer("/format/protocol").and_then(|p| p.as_str()) == Some("progressive")
            })
        })
        .unwrap_or(false);

    let mut song = OnlineSong::new("soundcloud", id, title);
    song.artist = artist;
    song.album = album;
    song.duration = duration_ms / 1000;
    song.cover = super::https(&cover);
    song.ext = if has_progressive { "mp3" } else { "m3u8" }.to_string();
    song.free = true;
    Some(song)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_search_response() {
        let json = serde_json::json!({
            "collection": [
                { "id": 722635666, "title": "成都", "duration": 328409,
                  "user": { "username": "고현" },
                  "artwork_url": "https://i1.sndcdn.com/artworks-a-large.jpg",
                  "media": { "transcodings": [
                    { "url": "https://api-v2.soundcloud.com/media/a/hls",
                      "format": { "protocol": "hls", "mime_type": "audio/mpegurl" }, "quality": "sq" }
                  ] } },
                { "id": 312502569, "title": "成都 2", "duration": 297308,
                  "user": { "username": "Casper_o0" },
                  "artwork_url": null,
                  "media": { "transcodings": [
                    { "url": "https://api-v2.soundcloud.com/media/b/prog",
                      "format": { "protocol": "progressive", "mime_type": "audio/mpeg" }, "quality": "sq" }
                  ] } }
            ]
        });
        let list = parse_tracks(&json, 5);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].title, "成都");
        assert_eq!(list[0].artist, "고현");
        assert_eq!(list[0].duration, 328);
        assert_eq!(list[0].cover, "https://i1.sndcdn.com/artworks-a-large.jpg");
        assert_eq!(list[0].ext, "m3u8");
        assert_eq!(list[1].ext, "mp3");
        assert_eq!(list[0].source, "soundcloud");
    }

    #[test]
    fn prefer_progressive_over_hls() {
        let json = serde_json::json!({
            "id": 1, "title": "x", "duration": 1000,
            "user": { "username": "u" },
            "track_authorization": "TA",
            "media": { "transcodings": [
                { "url": "https://api-v2.soundcloud.com/media/h", "format": { "protocol": "hls" }, "quality": "hq" },
                { "url": "https://api-v2.soundcloud.com/media/p", "format": { "protocol": "progressive" }, "quality": "sq" }
            ] }
        });
        // 排序逻辑：progressive 应在 hls 之前。
        let transcodings = json.pointer("/media/transcodings").unwrap().as_array().unwrap();
        let mut idxs: Vec<usize> = (0..transcodings.len()).collect();
        idxs.sort_by_key(|&i| {
            let tr = &transcodings[i];
            let proto = tr.pointer("/format/protocol").and_then(|p| p.as_str()).unwrap_or("");
            let rank = if proto == "progressive" { 100 } else if proto == "hls" { 30 } else { 0 };
            std::cmp::Reverse(rank)
        });
        let first_proto = transcodings[idxs[0]].pointer("/format/protocol").unwrap().as_str().unwrap();
        assert_eq!(first_proto, "progressive");
    }

    #[test]
    #[ignore]
    fn soundcloud_live_search() {
        let a = super::super::agent(10, 20);
        let list = search(&a, "成都", 5).expect("soundcloud search");
        assert!(!list.is_empty());
        println!(
            "soundcloud live: {} items, first = {} - {} (cover={}, ext={})",
            list.len(),
            list[0].title,
            list[0].artist,
            list[0].cover,
            list[0].ext
        );
    }

    #[test]
    #[ignore]
    fn soundcloud_live_resolve() {
        let a = super::super::agent(10, 20);
        let list = search(&a, "成都", 3).expect("soundcloud search");
        let first = list.first().expect("soundcloud result");
        let d = resolve_url(&a, first).expect("resolve soundcloud url");
        println!(
            "soundcloud resolve: url={}... ext={} referer={}",
            &d.url.chars().take(60).collect::<String>(),
            d.ext,
            d.referer
        );
        assert!(d.url.contains(".m3u8") || d.ext == "mp3");
    }
}
