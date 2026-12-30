//! Moov 音源（香港 MOOV 音乐）。
//!
//! 搜索：匿名可搜，请求
//!       `https://search-hk.moov-music.com/search/api/search/search?value=<kw>&type=product&from=0&count=40&_=<ms>`，
//!       解析 `dataObject.primarySearch[]`（+`dataObject.secondarySearch[]`）。
//! 播放：完整曲目需登录 / VIP Cookie（musicdl 同样要求用户提供 VIP cookies）。
//!       `resolve_url` 用配置的 Cookie（含 `MOOVUUID` 设备 ID）请求
//!       `https://mtg.now.com/moov/api/content/checkout`，成功返回 HLS 清单；
//!       清单分段可能需要 Referer，故返回 `referer = "https://moov.hk/"`，
//!       由本地 `/remote` 代理携带并重写清单与分段地址。
//!       未配置登录 Cookie 或服务器拒绝（系统繁忙 / 需登录）时返回明确错误。
//! 无平台特定代码，跨平台一致。

use super::{DirectUrl, OnlineSong};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

const SEARCH_API: &str = "https://search-hk.moov-music.com/search/api/search/search";
const CONTENT_API: &str = "https://mtg.now.com/moov/api/content";
const REFERER: &str = "https://moov.hk/";

/// 构造请求头：Origin / Referer / Accept，若配置了凭据则附带 Cookie。
fn headers(cred: &str) -> Vec<(String, String)> {
    let mut h: Vec<(String, String)> = vec![
        ("Origin".into(), "https://moov.hk".into()),
        ("Referer".into(), REFERER.into()),
        ("Accept".into(), "application/json, text/javascript, */*; q=0.01".into()),
    ];
    if !cred.trim().is_empty() {
        h.push(("Cookie".into(), cred.trim().to_string()));
    }
    h
}

fn hdr_refs(h: &[(String, String)]) -> Vec<(&str, &str)> {
    h.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 设备 ID：优先取凭据中的 `MOOVUUID` Cookie；否则按 musicdl 的方式生成
/// sha256(host-user)[:16] 的 UUID v4（大写）。仅用于请求参数，不影响其它。
fn device_id(cred: &str) -> String {
    for (k, v) in super::parse_cookie_pairs(cred) {
        if k == "MOOVUUID" && !v.is_empty() {
            return v.to_uppercase();
        }
    }
    let host = std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .unwrap_or_else(|_| "qinyun".into());
    let user = std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_else(|_| "local".into());
    let digest = Sha256::digest(format!("{}-{}", host, user).as_bytes());
    let mut b = [0u8; 16];
    b.copy_from_slice(&digest[..16]);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    format!(
        "{:02X}{:02X}{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12], b[13],
        b[14], b[15]
    )
}

// ---------------------------------------------------------------------------
// 公开接口
// ---------------------------------------------------------------------------

pub fn search(
    a: &ureq::Agent,
    kw: &str,
    limit: usize,
    cred: &str,
) -> Result<Vec<OnlineSong>, String> {
    // 搜索接口同样需要 MOOVUUID 设备 ID Cookie（缺失返回 403）。
    let dev = device_id(cred);
    let mut h = headers("");
    h.push(("Cookie".into(), format!("MOOVUUID={}", dev)));
    let url = format!(
        "{}?value={}&type=product&from=0&count=40&_={}",
        SEARCH_API,
        super::uri_encode(kw),
        now_ms()
    );
    let json = super::fetch_json(a, &url, &hdr_refs(&h))?;
    Ok(parse_search(&json, limit))
}

pub fn resolve_url(
    a: &ureq::Agent,
    song: &OnlineSong,
    cred: &str,
) -> Result<DirectUrl, String> {
    let pid = song.id.trim();
    if pid.is_empty() {
        return Err("Moov 缺少歌曲 ID".to_string());
    }
    let dev = device_id(cred);

    // 先取详情以拿到可用 quality 列表（搜索项未携带）。
    let qualities = super::fetch_json(
        a,
        &format!(
            "{}/getProductDetail?productId={}",
            CONTENT_API,
            super::uri_encode(pid)
        ),
        &hdr_refs(&headers(cred)),
    )
    .ok()
    .and_then(|j| {
        j.pointer("/dataObject/qualities")
            .and_then(|q| q.as_str())
            .map(|s| s.to_string())
    })
    .unwrap_or_else(|| "HD".to_string());

    // 逆序遍历 quality（与 musicdl 一致），取第一个能返回地址的。
    let mut quals: Vec<String> = qualities
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    quals.reverse();

    let mut last_err = "Moov 未返回可播放地址（可能需登录/VIP Cookie 或曲目不可用）".to_string();
    for q in quals {
        let params = format!(
            "deviceid={}&devicetype=web&cat=playlist&refid=&reftype=&pid={}&preview=F&connect=web&streamtype=stdHlsSgl&quality={}&application=moovnext&clientver=2.0.6&carrier=csl",
            super::uri_encode(&dev),
            super::uri_encode(pid),
            super::uri_encode(&q)
        );
        let url = format!("{}/checkout?{}", CONTENT_API, params);
        let h = headers(cred);
        let json = match super::fetch_json(a, &url, &hdr_refs(&h)) {
            Ok(j) => j,
            Err(e) => {
                last_err = e;
                continue;
            }
        };
        let rc = json
            .pointer("/result/resultCode")
            .and_then(|v| v.as_str().map(|s| s.to_string()).or_else(|| v.as_i64().map(|i| i.to_string())))
            .unwrap_or_else(|| "0".to_string());
        let play = json
            .pointer("/result/dataObject/playUrl")
            .and_then(|v| v.as_str())
            .or_else(|| json.pointer("/result/dataObject/playUrlValidate").and_then(|v| v.as_str()))
            .unwrap_or("")
            .to_string();
        if !play.is_empty() && rc == "0" {
            let ext = json
                .pointer("/result/dataObject/format")
                .and_then(|v| v.as_str())
                .map(|s| s.to_lowercase())
                .unwrap_or_else(|| "m3u8".to_string());
            return Ok(DirectUrl {
                url: play,
                referer: REFERER.to_string(),
                ext,
                quality: q,
                preview: false,
            });
        }
        if let Some(msg) = json.pointer("/result/engMessage").and_then(|v| v.as_str()) {
            if !msg.trim().is_empty() {
                last_err = format!("Moov: {}", msg);
            }
        }
    }
    Err(last_err)
}

pub fn lyric(a: &ureq::Agent, song: &OnlineSong) -> Result<Option<String>, String> {
    let pid = song.id.trim();
    if pid.is_empty() {
        return Ok(None);
    }
    let url = format!(
        "{}/lyric/getLyric?pid={}&_={}",
        CONTENT_API,
        super::uri_encode(pid),
        now_ms()
    );
    let h = headers("");
    let json = match super::fetch_json(a, &url, &hdr_refs(&h)) {
        Ok(j) => j,
        Err(_) => return Ok(None),
    };
    let text = json
        .pointer("/dataObject/lyric")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if text.trim().is_empty() || text.trim() == "NULL" {
        return Ok(None);
    }
    Ok(Some(text.to_string()))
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

fn parse_search(v: &Value, limit: usize) -> Vec<OnlineSong> {
    let mut items: Vec<&Value> = Vec::new();
    if let Some(arr) = v.pointer("/dataObject/primarySearch").and_then(|x| x.as_array()) {
        items.extend(arr.iter());
    }
    if let Some(arr) = v.pointer("/dataObject/secondarySearch").and_then(|x| x.as_array()) {
        items.extend(arr.iter());
    }
    let mut list = Vec::new();
    for item in items.into_iter().take(limit) {
        if let Some(s) = song_from(item) {
            list.push(s);
        }
    }
    list
}

fn song_from(item: &Value) -> Option<OnlineSong> {
    let id = item
        .get("productId")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())?;
    let title = item
        .get("productTitle")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let artist = item
        .get("artists")
        .and_then(|x| x.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|a| a.get("name").and_then(|n| n.as_str()))
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();
    let album = item
        .get("albumTitle")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let cover = item
        .get("image")
        .and_then(|v| v.as_str())
        .or_else(|| item.get("albumCover").and_then(|v| v.as_str()))
        .or_else(|| item.get("thumbnail").and_then(|v| v.as_str()))
        .unwrap_or("")
        .to_string();

    let mut song = OnlineSong::new("moov", id, title);
    song.artist = artist;
    song.album = album;
    song.cover = super::https(&cover);
    song.ext = "m3u8".to_string();
    song.free = true;
    Some(song)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_search_response() {
        let json = serde_json::json!({
            "resultCode": "0",
            "dataObject": {
                "total": 192,
                "primarySearch": [
                    { "productId": "VATH11721124", "productTitle": "成都", "artist": "趙雷",
                      "albumTitle": "無法長大", "qualities": "HD,LL", "vipLevel": 1,
                      "artists": [ { "name": "趙雷", "refId": "00515844" } ],
                      "image": "https://images.sysapi.mtg.now.com/mposter/album/l/VATH01917947A_l.jpg" },
                    { "productId": "VASV03224753", "productTitle": "成都（Live版）", "artist": "趙雷",
                      "albumTitle": "趙雷·專場", "qualities": "HD,LL", "vipLevel": 1,
                      "artists": [ { "name": "趙雷", "refId": "00515844" } ], "image": "" }
                ],
                "secondarySearch": [
                    { "productId": "VXXX00000001", "productTitle": "成都 2", "artist": "趙雷",
                      "albumTitle": "a", "artists": [ { "name": "趙雷" } ], "image": "https://x/y.jpg" }
                ]
            }
        });
        let list = parse_search(&json, 5);
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].title, "成都");
        assert_eq!(list[0].artist, "趙雷");
        assert_eq!(list[0].album, "無法長大");
        assert_eq!(list[0].id, "VATH11721124");
        assert_eq!(list[0].source, "moov");
        assert_eq!(list[0].ext, "m3u8");
        assert!(list[0].cover.starts_with("https://"));
    }

    #[test]
    fn quality_reversal_prefers_last() {
        let mut quals: Vec<String> = "HD,LL"
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        quals.reverse();
        assert_eq!(quals, vec!["LL", "HD"]);
    }

    #[test]
    fn device_id_uses_moovuuid_cookie() {
        let id = device_id("MOOVUUID=abcdef12-3456-7890-abcd-ef1234567890; JSESSIONID=x");
        assert_eq!(id, "ABCDEF12-3456-7890-ABCD-EF1234567890");
    }

    #[test]
    fn device_id_fallback_is_uuid_v4() {
        let id = device_id("");
        let hex = id.replace('-', "");
        assert_eq!(hex.len(), 32);
        assert!(id.chars().all(|c| c.is_ascii_hexdigit() || c == '-'));
        // v4 变体/版本位。
        assert_eq!(&id[14..15], "4");
    }

    #[test]
    #[ignore]
    fn moov_live_search() {
        let a = super::super::agent(10, 20);
        let list = search(&a, "成都", 5, "").expect("moov search");
        assert!(!list.is_empty());
        println!(
            "moov live: {} items, first = {} - {} (id={}, cover={})",
            list.len(),
            list[0].title,
            list[0].artist,
            list[0].id,
            list[0].cover
        );
    }

    #[test]
    #[ignore]
    fn moov_live_resolve() {
        let a = super::super::agent(10, 20);
        let list = search(&a, "成都", 3, "").expect("moov search");
        let first = list.first().expect("moov result");
        // 未配置登录 Cookie 时应返回明确错误（而非 panic）。
        let r = resolve_url(&a, first, "");
        match r {
            Ok(d) => println!("moov resolve OK: url={} ext={}", &d.url.chars().take(60).collect::<String>(), d.ext),
            Err(e) => println!("moov resolve err (expected without login): {}", e),
        }
    }
}
