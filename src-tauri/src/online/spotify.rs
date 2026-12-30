//! Spotify 音源（Spotube 模型）：Spotify 目录搜索 + YouTube 音频播放。
//!
//! Spotify 的全曲音频受 Premium / DRM 保护，无法匿名直链；因此本源采用
//! Spotube 的做法：**搜索走 Spotify 官方 Web Player 的 pathfinder GraphQL**
//! （用 JS bundle 里 TOTP 密钥生成的匿名 access_token），**播放则把曲目映射
//! 到 YouTube**，复用已有的 YouTube 签名解密管线。
//!
//! 无任何平台特定代码，跨平台一致。

use super::{DirectUrl, OnlineSong};
use regex::Regex;
use serde_json::Value;
use sha1::{Digest, Sha1};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const HOME: &str = "https://open.spotify.com/";
const PATHFINDER: &str = "https://api-partner.spotify.com/pathfinder/v1/query";
const TOKEN_URL: &str = "https://open.spotify.com/api/token";
const SERVER_TIME_URL: &str = "https://open.spotify.com/api/server-time";
// searchDesktop 的持久化查询哈希（Spotify 每次 Web Player 发版会轮换，轮换后需更新此值）。
const SEARCH_HASH: &str = "eff59fa0a3d026b88b56fddbcf4bdfa16a186b8175a5c1a358c072e053c2e5b0";

/// 缓存的 (base32 密钥, 版本)，避免每次搜索都重新拉取 5MB 的 Web Player bundle。
static SECRET: OnceLock<Mutex<Option<(String, u32)>>> = OnceLock::new();
/// 缓存的 (access_token, 到期毫秒时间戳)。
static TOKEN: OnceLock<Mutex<Option<(String, u64)>>> = OnceLock::new();

fn secret_lock() -> &'static Mutex<Option<(String, u32)>> {
    SECRET.get_or_init(|| Mutex::new(None))
}
fn token_lock() -> &'static Mutex<Option<(String, u64)>> {
    TOKEN.get_or_init(|| Mutex::new(None))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// base32（RFC 4648，Spotify 的 TOTP 密钥用大写字母表）
// ---------------------------------------------------------------------------

const B32_ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

fn base32_encode(data: &[u8]) -> String {
    let mut out = String::new();
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    for &b in data {
        acc = (acc << 8) | (b as u32);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(B32_ALPHABET[((acc >> bits) & 0x1f) as usize] as char);
        }
        acc = if bits == 0 { 0 } else { acc & ((1 << bits) - 1) };
    }
    if bits > 0 {
        out.push(B32_ALPHABET[((acc << (5 - bits)) & 0x1f) as usize] as char);
    }
    out
}

fn base32_decode(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    for c in s.chars() {
        let v = match c.to_ascii_uppercase() {
            'A'..='Z' => (c.to_ascii_uppercase() as u8 - b'A') as u32,
            '2'..='7' => (c as u8 - b'2' + 26) as u32,
            _ => continue,
        };
        acc = (acc << 5) | v;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xff) as u8);
            acc = if bits == 0 { 0 } else { acc & ((1 << bits) - 1) };
        }
    }
    out
}

// ---------------------------------------------------------------------------
// HMAC-SHA1 / TOTP（RFC 6238，SHA-1，30 秒周期，6 位）
// ---------------------------------------------------------------------------

fn hmac_sha1(key: &[u8], msg: &[u8]) -> [u8; 20] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        let h = Sha1::digest(key);
        k[..20].copy_from_slice(&h);
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let mut inner = Sha1::new();
    inner.update(&ipad);
    inner.update(msg);
    let inner_digest = inner.finalize();
    let mut outer = Sha1::new();
    outer.update(&opad);
    outer.update(&inner_digest);
    let out = outer.finalize();
    let mut result = [0u8; 20];
    result.copy_from_slice(&out);
    result
}

fn totp(secret_b32: &str, ts: u64) -> String {
    let key = base32_decode(secret_b32);
    let counter = ts / 30;
    let msg = counter.to_be_bytes();
    let h = hmac_sha1(&key, &msg);
    let off = (h[19] & 0x0f) as usize;
    let bin = ((h[off] as u32 & 0x7f) << 24)
        | ((h[off + 1] as u32) << 16)
        | ((h[off + 2] as u32) << 8)
        | (h[off + 3] as u32);
    format!("{:06}", bin % 1_000_000)
}

/// 把 Web Player bundle 里的原始密钥变换成 TOTP 用的 base32 密钥：
/// 每个字符按 `(i % 33 + 9)` 异或，把结果拼成数字串，再取其 UTF-8 字节做 base32。
fn transform_secret(raw: &str) -> String {
    let mut digits = String::new();
    for (i, c) in raw.chars().enumerate() {
        let x = (c as u32) ^ ((i % 33 + 9) as u32);
        digits.push_str(&x.to_string());
    }
    base32_encode(digits.as_bytes())
}

/// 从 Web Player bundle 提取 (原始密钥, 版本)，取 version 最大的一组。
fn extract_secret(bundle: &str) -> Result<(String, u32), String> {
    let re = Regex::new(r#"\{secret:"((?:[^"\\]|\\.)*)"\s*,\s*version:(\d+)\}"#).unwrap();
    let mut best: Option<(String, u32)> = None;
    for cap in re.captures_iter(bundle) {
        let raw = cap[1].replace("\\\"", "\"").replace("\\\\", "\\");
        let ver: u32 = cap[2].parse().unwrap_or(0);
        if best.as_ref().map(|(_, v)| ver > *v).unwrap_or(true) {
            best = Some((raw, ver));
        }
    }
    best.ok_or_else(|| "Spotify Web Player 密钥解析失败".to_string())
}

/// 确保拿到缓存的 (base32 密钥, 版本)，必要时重新拉取 Home 页与 bundle。
fn ensure_secret(a: &ureq::Agent) -> Result<(String, u32), String> {
    if let Some(s) = secret_lock().lock().unwrap().clone() {
        return Ok(s);
    }
    let home = super::fetch_text(a, HOME, &[])?;
    let re = Regex::new(r#"https://[^"']+/web-player\.[0-9a-f]+\.js"#).unwrap();
    let bundle_url = re
        .find(&home)
        .map(|m| m.as_str().to_string())
        .ok_or_else(|| "Spotify Web Player bundle 定位失败".to_string())?;
    let bundle = super::fetch_text(a, &bundle_url, &[])?;
    let (raw, ver) = extract_secret(&bundle)?;
    let b32 = transform_secret(&raw);
    *secret_lock().lock().unwrap() = Some((b32.clone(), ver));
    Ok((b32, ver))
}

/// 获取（或复用未过期的）匿名 access_token。
fn access_token(a: &ureq::Agent) -> Result<String, String> {
    if let Some((tok, exp)) = token_lock().lock().unwrap().clone() {
        if now_ms() < exp.saturating_sub(30_000) {
            return Ok(tok);
        }
    }
    let (b32, ver) = ensure_secret(a)?;
    let srv_json = super::fetch_json(a, SERVER_TIME_URL, &[])?;
    let srv_time = srv_json
        .get("serverTime")
        .and_then(|v| v.as_i64())
        .unwrap_or(0) as u64;
    let code_client = totp(&b32, now_ms() / 1000);
    let code_server = totp(&b32, srv_time);
    let url = format!(
        "{}?reason=init&productType=web_player&totp={}&totpServer={}&totpVer={}",
        TOKEN_URL, code_client, code_server, ver
    );
    let tok = super::fetch_json(a, &url, &[])?;
    let access = tok
        .get("accessToken")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if access.is_empty() {
        return Err("Spotify 匿名令牌获取失败".to_string());
    }
    let exp = tok
        .get("accessTokenExpirationTimestampMs")
        .and_then(|v| v.as_u64())
        .unwrap_or(now_ms() + 3_600_000);
    *token_lock().lock().unwrap() = Some((access.clone(), exp));
    Ok(access)
}

// ---------------------------------------------------------------------------
// 公开接口
// ---------------------------------------------------------------------------

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let access = access_token(a)?;
    let variables = serde_json::json!({
        "searchTerm": kw,
        "offset": 0,
        "limit": limit.max(1).min(30),
        "numberOfTopResults": 5,
        "includeAudiobooks": true,
        "includePreReleases": true,
        "includeAlbumPreReleases": false,
        "includeAuthors": false,
        "includeEpisodeContentRatingsV2": false,
    });
    let vars_json = serde_json::to_string(&variables).map_err(|e| e.to_string())?;
    let ext_json = serde_json::to_string(&serde_json::json!({
        "persistedQuery": { "version": 1, "sha256Hash": SEARCH_HASH }
    }))
    .map_err(|e| e.to_string())?;
    let url = format!(
        "{}?operationName=searchDesktop&variables={}&extensions={}",
        PATHFINDER,
        super::uri_encode(&vars_json),
        super::uri_encode(&ext_json)
    );
    let auth = format!("Bearer {}", access);
    let headers: Vec<(&str, &str)> = vec![
        ("Authorization", &auth),
        ("Accept", "application/json"),
        ("app-platform", "WebPlayer"),
        ("Origin", HOME),
        ("Referer", HOME),
    ];
    let json = super::fetch_json(a, &url, &headers)?;
    Ok(parse_tracks(&json, limit))
}

fn parse_tracks(v: &Value, limit: usize) -> Vec<OnlineSong> {
    let mut list = Vec::new();
    if let Some(items) = v.pointer("/data/searchV2/tracksV2/items").and_then(|x| x.as_array()) {
        for it in items.iter().take(limit) {
            if let Some(d) = it.pointer("/item/data") {
                if let Some(s) = track_from(d) {
                    list.push(s);
                }
            }
        }
    }
    list
}

fn track_from(d: &Value) -> Option<OnlineSong> {
    let id = d.get("id").and_then(|v| v.as_str()).unwrap_or("");
    if id.is_empty() {
        return None;
    }
    let title = d.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let artist = d
        .pointer("/artists/items")
        .and_then(|x| x.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|a| a.pointer("/profile/name").and_then(|n| n.as_str()))
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();
    let duration = d
        .pointer("/duration/totalMilliseconds")
        .and_then(|v| v.as_u64())
        .unwrap_or(0)
        / 1000;
    let album = d
        .pointer("/albumOfTrack/name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let cover = d
        .pointer("/albumOfTrack/coverArt/sources")
        .and_then(|x| x.as_array())
        .and_then(|arr| {
            arr.iter()
                .max_by_key(|s| s.get("width").and_then(|w| w.as_u64()).unwrap_or(0))
        })
        .and_then(|s| s.get("url").and_then(|u| u.as_str()))
        .unwrap_or("")
        .to_string();

    let mut song = OnlineSong::new("spotify", id, title);
    song.artist = artist;
    song.album = album;
    song.duration = duration;
    song.cover = cover;
    song.ext = "m4a".to_string();
    song.free = true;
    Some(song)
}

/// 播放：把 Spotify 曲目映射到 YouTube（Spotube 的做法），复用 YouTube 音频管线。
///
/// 依次尝试「歌手 + 标题」「仅标题」两个查询，并对每次查询做 1 次重试，
/// 以规避 YouTube Music 偶发的节流（返回空结果）。
pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let mut queries: Vec<String> = Vec::new();
    if !song.artist.trim().is_empty() {
        queries.push(format!("{} {}", song.artist.trim(), song.title.trim()));
    }
    queries.push(song.title.trim().to_string());
    queries.dedup();

    let mut candidates: Vec<OnlineSong> = Vec::new();
    for q in &queries {
        for attempt in 0..2 {
            match super::youtube::search(a, q, 10) {
                Ok(list) if !list.is_empty() => {
                    candidates = list;
                    break;
                }
                // 偶发节流会返回空结果：对每个查询重试一次后再放弃。
                Ok(_) => {
                    if attempt == 0 { continue; }
                    break;
                }
                Err(_) => break,
            }
        }
        if !candidates.is_empty() {
            break;
        }
    }
    if candidates.is_empty() {
        return Err("Spotify 未找到对应的 YouTube 音频".to_string());
    }
    let best = pick_best(&candidates, song).unwrap_or_else(|| candidates[0].clone());
    super::youtube::resolve_url(a, &best)
}

/// 从 YouTube 候选里挑最匹配的：先按标题完全一致（忽略大小写），再叠加歌手匹配。
fn pick_best(candidates: &[OnlineSong], song: &OnlineSong) -> Option<OnlineSong> {
    let want_title = song.title.to_lowercase();
    let want_artists: Vec<&str> = song
        .artist
        .split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();

    // 第一轮：标题完全一致
    let title_matches: Vec<&OnlineSong> = candidates
        .iter()
        .filter(|c| c.title.to_lowercase() == want_title)
        .collect();
    if title_matches.is_empty() {
        return None;
    }
    // 第二轮：标题一致且歌手有交集
    for c in &title_matches {
        let ca = c.artist.to_lowercase();
        if want_artists.iter().any(|w| ca.contains(&w.to_lowercase())) {
            return Some((*c).clone());
        }
    }
    Some(title_matches[0].clone())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base32_roundtrip() {
        // "abc" -> "MFRGG===" padding is omitted by our encoder; verify decode(encode)==data.
        let data = b"hello, world!";
        let enc = base32_encode(data);
        assert_eq!(base32_decode(&enc), data);
    }

    #[test]
    fn totp_matches_rfc_reference() {
        // RFC 6238 附录 B 用例 8：secret="12345678901234567890"（base32 编码），T=59 -> 94287082
        // 这里用 base32 编码的密钥验证 6 位 TOTP 算法本身。
        let key = base32_encode(b"12345678901234567890");
        assert_eq!(totp(&key, 59), "287082"); // 8 位参考值截断为 6 位：94287082 -> 287082
    }

    #[test]
    fn transform_secret_is_deterministic() {
        let a = transform_secret("abc");
        let b = transform_secret("abc");
        assert_eq!(a, b);
        assert!(!a.is_empty());
    }

    #[test]
    fn parses_search_response() {
        let json = serde_json::json!({
            "data": { "searchV2": { "tracksV2": { "items": [
                { "item": { "data": {
                    "id": "7oXjFNxUNzc07VOsaQrNEy",
                    "name": "成都",
                    "artists": { "items": [ { "profile": { "name": "Zhao Lei" } } ] },
                    "duration": { "totalMilliseconds": 328020 },
                    "albumOfTrack": { "name": "無法長大",
                        "coverArt": { "sources": [ { "width": 300, "url": "https://i.scdn.co/x.jpg" } ] } }
                } } }
            ] } } }
        });
        let list = parse_tracks(&json, 5);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].title, "成都");
        assert_eq!(list[0].artist, "Zhao Lei");
        assert_eq!(list[0].duration, 328);
        assert_eq!(list[0].cover, "https://i.scdn.co/x.jpg");
        assert_eq!(list[0].source, "spotify");
    }

    #[test]
    fn pick_best_prefers_title_and_artist() {
        let make = |title: &str, artist: &str| {
            let mut s = OnlineSong::new("youtube", "vid", title);
            s.artist = artist.to_string();
            s
        };
        let song = {
            let mut s = OnlineSong::new("spotify", "id", "成都");
            s.artist = "Zhao Lei".to_string();
            s
        };
        let cands = vec![
            make("成都", "赵雷"),
            make("成都", "Zhao Lei"),
            make("其他", "x"),
        ];
        let best = pick_best(&cands, &song).unwrap();
        assert_eq!(best.artist, "Zhao Lei");
    }

    #[test]
    #[ignore]
    fn spotify_live_search() {
        let a = super::super::agent(10, 15);
        let list = search(&a, "成都", 5).expect("spotify search");
        assert!(!list.is_empty());
        println!("spotify live: {} items, first = {} - {}", list.len(), list[0].title, list[0].artist);
    }

    #[test]
    #[ignore]
    fn probe_youtube_queries() {
        let a = super::super::agent(10, 15);
        for q in ["Zhao Lei 成都", "成都", "赵雷 成都"] {
            let r = super::super::youtube::search(&a, q, 5);
            match r {
                Ok(list) => println!("q={:?} -> {} items: {:?}", q, list.len(),
                    list.iter().map(|s| format!("{} - {}", s.title, s.artist)).collect::<Vec<_>>()),
                Err(e) => println!("q={:?} -> ERR {}", q, e),
            }
        }
    }

    #[test]
    #[ignore]
    fn spotify_live_resolve() {
        let a = super::super::agent(10, 15);
        let list = search(&a, "成都", 5).expect("spotify search");
        let song = list.first().cloned().expect("no results");
        let d = resolve_url(&a, &song).expect("resolve url");
        println!("spotify resolve: {} [{}] preview={}", d.url, d.ext, d.preview);
        assert!(!d.url.is_empty());
    }
}
