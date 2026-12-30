//! Apple Music 音源：官方 amp-api。
//!
//! 搜索与元数据无需登录：**开发者 token** 从 `music.apple.com` 的前端 JS bundle 中
//! 抓取（一个可匿名使用的 JWT），再用它调用 `amp-api.music.apple.com`。
//! 播放时若已配置 `media-user-token`（用户在官方登录页登录后自动捕获），则取
//! 完整曲目的 HLS（`extendedAssetUrls.enhancedHls`）；否则回退到 30s 预览片段
//! （`previews[0].url`，AAC，可直接播放）。
//!
//! 无任何平台特定代码，跨平台一致。

use super::{DirectUrl, OnlineSong};
use regex::Regex;
use serde_json::Value;
use std::sync::{Mutex, OnceLock};

const HOME: &str = "https://music.apple.com/";
const AMP_API: &str = "https://amp-api.music.apple.com/v1/catalog";
/// 默认店区（Apple 店区代码）。账号已登录时 Apple 返回用户自己的店区，
/// 但匿名搜索固定用美区可稳定返回结果（musicdl 同样默认 `us`）。
const STOREFRONT: &str = "us";

/// 缓存的开发者 token（JWT），避免每次搜索都重新拉取首页 + JS bundle。
static DEV_TOKEN: OnceLock<Mutex<Option<String>>> = OnceLock::new();

fn token_lock() -> &'static Mutex<Option<String>> {
    DEV_TOKEN.get_or_init(|| Mutex::new(None))
}

/// 从 Apple Music 前端抓取开发者 token（无需登录）。
fn dev_token(a: &ureq::Agent) -> Result<String, String> {
    if let Some(t) = token_lock().lock().unwrap().clone() {
        return Ok(t);
    }
    let headers: Vec<(&str, &str)> = vec![("Origin", HOME), ("Referer", HOME)];
    let home = super::fetch_text(a, HOME, &headers)?;
    let re = Regex::new(r#"/assets/index[~-][^/"]+\.js"#).unwrap();
    let js_path = re
        .find(&home)
        .map(|m| m.as_str().to_string())
        .ok_or_else(|| "Apple Music 前端 JS 定位失败".to_string())?;
    let js_url = format!("https://music.apple.com{}", js_path);
    let js = super::fetch_text(a, &js_url, &headers)?;
    let re2 = Regex::new(r#""(eyJ[A-Za-z0-9\-_]+\.eyJ[A-Za-z0-9\-_]+\.[A-Za-z0-9\-_]+)""#).unwrap();
    let tok = re2
        .captures(&js)
        .map(|c| c[1].to_string())
        .ok_or_else(|| "Apple Music 开发者 token 解析失败".to_string())?;
    *token_lock().lock().unwrap() = Some(tok.clone());
    Ok(tok)
}

fn api_headers(token: &str, media_user_token: &str) -> Vec<(String, String)> {
    let mut h: Vec<(String, String)> = vec![
        ("Authorization".into(), format!("Bearer {}", token)),
        ("Origin".into(), HOME.into()),
        ("Referer".into(), HOME.into()),
        ("Accept".into(), "application/json".into()),
    ];
    if !media_user_token.is_empty() {
        h.push(("media-user-token".into(), media_user_token.into()));
    }
    h
}

/// 从凭据字符串（Cookie 风格，含 `media-user-token=..`）提取媒体用户 token。
fn media_user_token(cred: &str) -> String {
    super::parse_cookie_pairs(cred)
        .into_iter()
        .find(|(k, _)| k == "media-user-token")
        .map(|(_, v)| v)
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// 公开接口
// ---------------------------------------------------------------------------

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let token = dev_token(a)?;
    let url = format!(
        "{}/{}/search?term={}&types=songs&limit={}&offset=0",
        AMP_API,
        STOREFRONT,
        super::uri_encode(kw),
        limit.max(1).min(40)
    );
    let headers = api_headers(&token, "");
    let refs: Vec<(&str, &str)> = headers.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let json = super::fetch_json(a, &url, &refs)?;
    Ok(parse_songs(&json, limit))
}

pub fn resolve_url(
    a: &ureq::Agent,
    song: &OnlineSong,
    cred: &str,
) -> Result<DirectUrl, String> {
    let token = dev_token(a)?;
    let mu = media_user_token(cred);
    let url = format!(
        "{}/{}/songs/{}?extend=extendedAssetUrls&include=lyrics,albums",
        AMP_API, STOREFRONT, song.id
    );
    let headers = api_headers(&token, &mu);
    let refs: Vec<(&str, &str)> = headers.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let json = super::fetch_json(a, &url, &refs)?;

    let attrs = json.pointer("/data/0/attributes");
    if let Some(attrs) = attrs {
        // 已登录（media-user-token）：优先完整曲目 HLS。
        if !mu.is_empty() {
            if let Some(hls) = attrs
                .pointer("/extendedAssetUrls/enhancedHls")
                .and_then(|v| v.as_str())
            {
                if !hls.is_empty() {
                    return Ok(DirectUrl {
                        url: hls.to_string(),
                        referer: HOME.to_string(),
                        ext: "m4a".to_string(),
                        quality: "HLS".to_string(),
                        preview: false,
                    });
                }
            }
        }
        // 回退 / 未登录：30s 预览片段（AAC）。
        if let Some(preview) = attrs.pointer("/previews/0/url").and_then(|v| v.as_str()) {
            if !preview.is_empty() {
                return Ok(DirectUrl {
                    url: preview.to_string(),
                    referer: HOME.to_string(),
                    ext: "m4a".to_string(),
                    quality: "预览".to_string(),
                    preview: true,
                });
            }
        }
    }
    Err("Apple Music 未找到可播放音频".to_string())
}

pub fn lyric(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    // 歌词由网易云兜底接口补齐，这里不做 Apple 专属解析。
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

fn parse_songs(v: &Value, limit: usize) -> Vec<OnlineSong> {
    let mut list = Vec::new();
    if let Some(data) = v.pointer("/results/songs/data").and_then(|x| x.as_array()) {
        for item in data.iter().take(limit) {
            if let Some(s) = song_from(item) {
                list.push(s);
            }
        }
    }
    list
}

fn song_from(item: &Value) -> Option<OnlineSong> {
    let id = item.get("id").and_then(|v| v.as_str()).unwrap_or("");
    if id.is_empty() {
        return None;
    }
    let attrs = item.get("attributes")?;
    let title = attrs.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let artist = attrs
        .get("artistName")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let album = attrs
        .get("albumName")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let duration = attrs
        .get("durationInMillis")
        .and_then(|v| v.as_u64())
        .unwrap_or(0)
        / 1000;
    let cover = attrs
        .pointer("/artwork/url")
        .and_then(|v| v.as_str())
        .map(|u| u.replace("{w}x{h}bb", "600x600bb"))
        .unwrap_or_default();

    let mut song = OnlineSong::new("apple", id, title);
    song.artist = artist;
    song.album = album;
    song.duration = duration;
    song.cover = cover;
    song.ext = "m4a".to_string();
    song.free = true;
    Some(song)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_search_response() {
        let json = serde_json::json!({
            "results": { "songs": { "data": [
                { "id": "1440841145", "attributes": {
                    "name": "成都", "artistName": "赵雷", "albumName": "无法长大",
                    "durationInMillis": 328020,
                    "artwork": { "url": "https://is1-ssl.mzstatic.com/x/{w}x{h}bb.jpg" },
                    "previews": [ { "url": "https://audio.example.com/p.m4a" } ]
                } }
            ] } }
        });
        let list = parse_songs(&json, 5);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].title, "成都");
        assert_eq!(list[0].artist, "赵雷");
        assert_eq!(list[0].duration, 328);
        assert_eq!(list[0].cover, "https://is1-ssl.mzstatic.com/x/600x600bb.jpg");
        assert_eq!(list[0].source, "apple");
    }

    #[test]
    fn extracts_media_user_token() {
        assert_eq!(media_user_token("media-user-token=abc; other=1"), "abc");
        assert_eq!(media_user_token(""), "");
    }

    #[test]
    #[ignore]
    fn apple_live_search() {
        let a = super::super::agent(10, 15);
        let list = search(&a, "成都", 5).expect("apple search");
        assert!(!list.is_empty());
        println!(
            "apple live: {} items, first = {} - {} (cover={})",
            list.len(),
            list[0].title,
            list[0].artist,
            list[0].cover
        );
    }

    #[test]
    #[ignore]
    fn apple_live_resolve_preview() {
        let a = super::super::agent(10, 15);
        let list = search(&a, "成都", 3).expect("apple search");
        let d = resolve_url(&a, &list[0], "").expect("resolve");
        println!("apple resolve(preview): {} [{}] preview={}", d.url, d.ext, d.preview);
        assert!(d.preview);
    }
}
