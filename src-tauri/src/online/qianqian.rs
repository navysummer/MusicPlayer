//! 千千音乐（百度音乐）音源：https://music.91q.com/
//! 官方 v1 API：搜索 /v1/search，播放 /v1/song/tracklink，均带 appid+timestamp+sign
//! （按参数名排序后拼接，追加固定 secret 后取 MD5）。免费曲目 tracklink 直接返回
//! CDN 直链；会员/付费曲目需携带登录 access_token，否则返回空路径。

use super::*;
use serde_json::Value;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const APP_ID: &str = "16073360";
const SECRET: &str = "0b50b02fd0d73a9c4c8c3a781c30845f";
const REF: &str = "https://music.91q.com/player";

/// music.91q.com 的服务端仅接受 TLS 1.2（对携带 TLS 1.3 supported_versions 的
/// ClientHello 直接回 protocol_version 告警断开）。ureq 默认 rustls 会协商 TLS 1.3，
/// 故本音源使用仅启用 TLS 1.2 的专用 Agent。
fn agent12() -> ureq::Agent {
    let mut roots = ureq::rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let tls = ureq::rustls::ClientConfig::builder_with_protocol_versions(&[&ureq::rustls::version::TLS12])
        .with_root_certificates(roots)
        .with_no_client_auth();
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(20))
        .user_agent(UA)
        .tls_config(Arc::new(tls))
        .build()
}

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

fn song_from(v: &Value) -> Option<OnlineSong> {
    let tsid = v.get("TSID").and_then(|x| x.as_str()).unwrap_or("");
    if tsid.is_empty() {
        return None;
    }
    let mut s = OnlineSong::new("qianqian", tsid, v.get("title").and_then(|x| x.as_str()).unwrap_or(""));
    let artists = v.get("artist").and_then(|x| x.as_array()).cloned().unwrap_or_default();
    let names: Vec<String> = artists
        .iter()
        .filter_map(|x| x.get("name").and_then(|n| n.as_str()).map(|n| n.to_string()))
        .collect();
    s.artist = names.join(", ");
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
    Some(s)
}

pub fn search(_a: &ureq::Agent, keyword: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let a = agent12();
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
        &a,
        &url,
        &[
            ("Referer", REF),
            ("from", "web"),
            ("Origin", "https://music.91q.com"),
        ],
    )
    .map_err(|e| format!("千千音乐搜索失败: {}", e))?;
    let arr = v
        .pointer("/data/typeTrack")
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default();
    let mut out: Vec<OnlineSong> = arr.iter().filter_map(song_from).collect();
    out.truncate(limit.max(1));
    Ok(out)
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

pub fn resolve_url(_a: &ureq::Agent, song: &OnlineSong, cred: &str) -> Result<DirectUrl, String> {
    let a = agent12();
    // 依次尝试 320/128/64 kbps，返回第一条带 CDN 直链的。会员曲目需 access_token。
    let token = extract_token(cred);
    let mut headers: Vec<(&str, &str)> = vec![
        ("Referer", REF),
        ("from", "web"),
        ("Origin", "https://music.91q.com"),
    ];
    let auth_header: String;
    if !token.is_empty() {
        auth_header = format!("access_token {}", token);
        headers.push(("authorization", auth_header.as_str()));
    }
    for rate in ["320", "128", "64"] {
        let url = signed_url(
            "https://music.91q.com/v1/song/tracklink",
            vec![("TSID".to_string(), song.id.clone()), ("rate".to_string(), rate.to_string())],
        );
        if let Ok(v) = fetch_json(&a, &url, &headers) {
            let path = v.pointer("/data/path").and_then(|x| x.as_str()).unwrap_or("");
            if path.starts_with("http") {
                return Ok(DirectUrl {
                    url: path.to_string(),
                    referer: "https://music.91q.com/".to_string(),
                    ext: normalize_codec_ext(&ext_from_url(path)),
                    quality: format!("{}kbps", rate),
                    preview: false,
                });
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

pub fn lyric(_a: &ureq::Agent, song: &OnlineSong) -> Result<Option<String>, String> {
    let a = agent12();
    let url = song.extra_str("lyric_url");
    if url.is_empty() {
        return Ok(None);
    }
    let text = fetch_text(&a, &url, &[("Referer", "https://music.91q.com/")])?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signing_matches_musicdl() {
        // 对照 musicdl qianqian.py：params 按 key 排序，串接后追加 secret 取 MD5。
        let url = signed_url(
            "https://music.91q.com/v1/search",
            vec![
                ("word".to_string(), "成都".to_string()),
                ("type".to_string(), "1".to_string()),
                ("pageNo".to_string(), "1".to_string()),
                ("pageSize".to_string(), "5".to_string()),
            ],
        );
        // url 中 timestamp/sign 由运行时生成，此处仅校验前缀与参数都存在。
        assert!(url.starts_with("https://music.91q.com/v1/search?"));
        assert!(url.contains("word=成都"));
        assert!(url.contains("appid=16073360"));
        assert!(url.contains("sign="));
    }

    #[test]
    fn extract_token_variants() {
        assert_eq!(extract_token(""), "");
        assert_eq!(extract_token("abc123"), "abc123");
        assert_eq!(extract_token("access_token tok123"), "tok123");
        assert_eq!(extract_token("a=1; access_token=tok456; b=2"), "tok456");
    }

    #[test]
    #[ignore]
    fn qianqian_live_search() {
        let a = super::super::agent(10, 20);
        let list = search(&a, "成都", 5).expect("qianqian search");
        assert!(!list.is_empty());
        println!(
            "qianqian live: {} items, first = {} - {} (id={}, free={})",
            list.len(),
            list[0].title,
            list[0].artist,
            list[0].id,
            list[0].free
        );
    }

    #[test]
    #[ignore]
    fn qianqian_live_resolve() {
        let a = super::super::agent(10, 20);
        // 用非会员曲目（免费）做端到端 resolve 校验。
        let mut song = OnlineSong::new("qianqian", "T10065449222", "成都西九龙");
        song.artist = "邓典果DDG,KIV".to_string();
        let d = resolve_url(&a, &song, "").expect("resolve qianqian");
        println!(
            "qianqian resolve: url={}... ext={} quality={} referer={}",
            &d.url.chars().take(60).collect::<String>(),
            d.ext,
            d.quality,
            d.referer
        );
        assert!(d.url.starts_with("http"));
        assert!(!d.url.is_empty());
    }
}
