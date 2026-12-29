use super::*;
use serde_json::Value;
use std::time::{SystemTime, UNIX_EPOCH};

const APP_ID: &str = "16073360";
const SECRET: &str = "0b50b02fd0d73a9c4c8c3a781c30845f";
const REF: &str = "https://music.91q.com/player";

fn signed_url(base: &str, mut params: Vec<(String, String)>) -> String {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    params.push(("appid".to_string(), APP_ID.to_string()));
    params.push(("timestamp".to_string(), ts.to_string()));
    params.sort_by(|a, b| a.0.cmp(&b.0));
    let joined = params
        .iter()
        .map(|(k, v)| format!("{}={}", k, v))
        .collect::<Vec<_>>()
        .join("&");
    let sign = md5::hex(format!("{}{}", joined, SECRET).as_bytes());
    format!("{}?{}&sign={}", base, joined, sign)
}

fn song_from(v: &Value) -> OnlineSong {
    let tsid = v.get("TSID").and_then(|x| x.as_str()).unwrap_or("");
    let mut s = OnlineSong::new("qianqian", tsid, v.get("title").and_then(|x| x.as_str()).unwrap_or(""));
    let artists = v.get("artist").and_then(|x| x.as_array()).cloned().unwrap_or_default();
    let names: Vec<String> = artists
        .iter()
        .filter_map(|x| x.get("name").and_then(|n| n.as_str()).map(|n| n.to_string()))
        .collect();
    s.artist = names.join("/");
    s.artist_id = artists
        .first()
        .and_then(|x| x.get("artistCode").and_then(|x| x.as_str()))
        .unwrap_or("")
        .to_string();
    s.album = v.get("albumTitle").and_then(|x| x.as_str()).unwrap_or("").to_string();
    s.cover = v.get("pic").and_then(|x| x.as_str()).unwrap_or("").to_string();
    s.duration = v.get("duration").and_then(|x| x.as_u64()).unwrap_or(0);
    s.free = v.get("isVip").and_then(|x| x.as_i64()).unwrap_or(0) == 0;
    s.extra = serde_json::json!({
        "lyric_url": v.get("lyric").and_then(|x| x.as_str()).unwrap_or(""),
        "artist_pic": artists.first().and_then(|x| x.get("pic").and_then(|p| p.as_str())).unwrap_or(""),
        "album_mid": v.get("albumMid").and_then(|x| x.as_str()).unwrap_or(""),
    });
    s
}

pub fn search(a: &ureq::Agent, keyword: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let url = signed_url(
        "https://music.91q.com/v1/search",
        vec![
            ("word".to_string(), keyword.to_string()),
            ("type".to_string(), "1".to_string()),
            ("pageNo".to_string(), "1".to_string()),
            ("pageSize".to_string(), limit.to_string()),
        ],
    );
    let v = fetch_json(
        a,
        &url,
        &[("referer", REF), ("from", "web"), ("Origin", "https://music.91q.com")],
    )
    .map_err(|e| format!("千千音乐搜索失败: {}", e))?;
    let arr = v
        .pointer("/data/typeTrack")
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default();
    Ok(arr.iter().map(song_from).collect())
}

/// Extract the access_token from a credential string: either a bare token,
/// "access_token <token>", or a cookie string containing "access_token=<token>".
fn extract_token(cred: &str) -> String {
    let cred = cred.trim();
    if cred.is_empty() {
        return String::new();
    }
    if let Some(rest) = cred.strip_prefix("access_token ") {
        return rest.trim().to_string();
    }
    for (k, v) in parse_cookie_pairs(cred) {
        if k == "access_token" && !v.is_empty() {
            return v;
        }
    }
    cred.to_string()
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong, cred: &str) -> Result<DirectUrl, String> {
    // Tracklink may hand out a CDN path, but Qianqian's audio CDN rejects
    // third-party requests (403), so we only return it when it is actually usable.
    // A login access_token unlocks VIP / paid tracks.
    let token = extract_token(cred);
    let mut headers: Vec<(&str, &str)> = vec![
        ("referer", REF),
        ("from", "web"),
        ("Origin", "https://music.91q.com"),
    ];
    let auth_header: String;
    if !token.is_empty() {
        auth_header = format!("access_token {}", token);
        headers.push(("authorization", auth_header.as_str()));
    }
    let url = signed_url(
        "https://music.91q.com/v1/song/tracklink",
        vec![
            ("TSID".to_string(), song.id.clone()),
            ("rate".to_string(), "320".to_string()),
        ],
    );
    if let Ok(v) = fetch_json(a, &url, &headers) {
        let path = v.pointer("/data/path").and_then(|x| x.as_str()).unwrap_or("");
        if path.starts_with("http") {
            // Probe the first bytes to see if the CDN accepts the request.
            if let Ok(resp) = a.get(path).set("Referer", "https://music.91q.com/").set("Range", "bytes=0-63").call() {
                let ct = resp.header("content-type").unwrap_or("").to_lowercase();
                if ct.starts_with("audio") || ct.contains("octet-stream") || ct.contains("mpeg") {
                    return Ok(DirectUrl {
                        url: path.to_string(),
                        referer: "https://music.91q.com/".to_string(),
                        ext: normalize_codec_ext(&ext_from_url(path)),
                        quality: "高品质".to_string(),
                        preview: false,
                    });
                }
            }
        }
    }
    let suffix = if token.is_empty() {
        "（未登录，多数歌曲受会员/版权限制；可在设置中配置千千 access_token 后重试）"
    } else {
        "（已携带 access_token，但该歌曲可能仍受会员/版权限制）"
    };
    Err(format!("千千音乐音源未返回可用播放地址{}，请切换其他搜索源", suffix))
}

pub fn lyric(a: &ureq::Agent, song: &OnlineSong) -> Result<Option<String>, String> {
    let url = song.extra_str("lyric_url");
    if url.is_empty() {
        return Ok(None);
    }
    let text = fetch_text(a, &url, &[("Referer", "https://music.91q.com/")])?;
    if text.trim().is_empty() {
        Ok(None)
    } else {
        Ok(Some(text))
    }
}

pub fn avatar(_a: &ureq::Agent, song: &OnlineSong) -> Result<Option<String>, String> {
    let pic = song.extra_str("artist_pic");
    if pic.is_empty() {
        Ok(None)
    } else {
        Ok(Some(pic))
    }
}
