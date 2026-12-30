//! GDStudio 聚合音源：https://music.gdstudio.xyz/
//! 支持 netease / joox / kuwo / tidal / qobuz / apple / bilibili。
//! 需要 GET /time 取服务端时间，用 MD5 计算签名 s。

use super::{DirectUrl, OnlineSong, fetch_json, fetch_text};
use serde_json::Value;

const HOST: &str = "music.gdstudio.xyz";
const BASE: &str = "https://music.gdstudio.xyz/";
const TIME_URL: &str = "https://music.gdstudio.xyz/time";
const API_URL: &str = "https://music.gdstudio.xyz/api.php";
const VERSION: &str = "2026.09.25";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/149.0.0.0 Safari/537.36";
const SITES: [&str; 7] = ["netease", "joox", "kuwo", "tidal", "qobuz", "apple", "bilibili"];
const QUALITIES: [u32; 5] = [999, 740, 320, 192, 128];

fn jstr(v: &Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn jstr_or(v: &Value, key: &str, fallback: &str) -> String {
    let s = jstr(v, key);
    if s.is_empty() {
        fallback.to_string()
    } else {
        s
    }
}

fn normalize_version(v: &str) -> String {
    v.split('.')
        .map(|p| if p.len() == 1 { format!("0{}", p) } else { p.to_string() })
        .collect()
}

/// 取服务端时间（GET /time 纯文本），失败则用本地时间戳。
fn get_server_time(a: &ureq::Agent) -> String {
    if let Ok(t) = fetch_text(a, TIME_URL, &[("User-Agent", UA)]) {
        let t = t.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    secs.to_string()
}

/// 计算签名：md5(f"{time_prefix}|{host}|{version_text}|{payload}")[-8:].upper()
fn make_sign(payload: &str, server_time: &str) -> String {
    let time_prefix = &server_time[..server_time.len().min(9)];
    let version_text = normalize_version(VERSION);
    let s = format!("{}|{}|{}|{}", time_prefix, HOST, version_text, payload);
    let digest = md5::compute(s.as_bytes());
    let hex: String = digest.0.iter().map(|b| format!("{:02x}", b)).collect();
    let len = hex.len();
    hex[len - 8..].to_uppercase()
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let want = limit.max(1);
    let server_time = get_server_time(a);
    let encoded = super::uri_encode(kw);
    let sign = make_sign(&encoded, &server_time);
    let mut out = Vec::new();
    for src in SITES {
        if out.len() >= want {
            break;
        }
        let url = format!(
            "{}?types=search&count={}&pages=1&name={}&s={}&source={}",
            API_URL,
            want,
            super::uri_encode(kw),
            sign,
            src
        );
        let v = match fetch_json(a, &url, &[("User-Agent", UA), ("Referer", BASE)]) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let list = v.as_array().cloned().unwrap_or_default();
        for item in list {
            if out.len() >= want {
                break;
            }
            let url_id = jstr(&item, "url_id");
            let name = jstr_or(&item, "name", "未知");
            if url_id.is_empty() || name == "未知" {
                continue;
            }
            let id = jstr(&item, "id");
            let artist: String = item
                .get("artist")
                .and_then(|x| x.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|s| s.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default();
            let mut s = OnlineSong::new("gdstudio", if id.is_empty() { url_id.clone() } else { id }, name);
            s.artist = artist;
            s.album = jstr(&item, "album");
            s.duration = item
                .pointer("/extra_data/duration")
                .and_then(|x| x.as_f64())
                .unwrap_or(0.0) as u64;
            s.extra = serde_json::json!({
                "url_id": url_id,
                "root_source": src,
                "pic_id": jstr(&item, "pic_id"),
                "lyric_id": jstr(&item, "lyric_id"),
            });
            out.push(s);
        }
    }
    Ok(out)
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let url_id = song.extra_str("url_id");
    let root = song.extra_str("root_source");
    if url_id.is_empty() || root.is_empty() {
        return Err("GDStudio 缺少 url_id".to_string());
    }
    let server_time = get_server_time(a);
    let sign = make_sign(&super::uri_encode(&url_id), &server_time);
    for br in QUALITIES {
        let url = format!(
            "{}?types=url&id={}&source={}&br={}&s={}",
            API_URL, url_id, root, br, sign
        );
        let v = match fetch_json(a, &url, &[("User-Agent", UA), ("Referer", BASE)]) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let raw_url = jstr(&v, "url");
        if raw_url.is_empty() {
            continue;
        }
        let size = v.get("size").and_then(|x| x.as_f64()).unwrap_or(-1.0) as i64;
        let br_val = v.get("br").and_then(|x| x.as_f64()).unwrap_or(-1.0) as i64;
        if size == 0 || br_val == -1 {
            continue;
        }
        let candidate = if raw_url.starts_with("http") {
            raw_url.clone()
        } else {
            super::urljoin(BASE, &raw_url)
        };
        let headers: [(&str, &str); 2] = [("User-Agent", UA), ("Referer", BASE)];
        let mut ok = super::probe_audio(&candidate, &headers);
        if !ok {
            let proxy = format!("https://music-proxy.gdstudio.org/{}", candidate);
            ok = super::probe_audio(&proxy, &headers);
            if ok {
                let ext = super::ext_from_url(&proxy);
                return Ok(DirectUrl {
                    url: proxy,
                    referer: BASE.to_string(),
                    ext,
                    quality: format!("{}k", br),
                    preview: false,
                });
            }
        }
        if ok {
            let ext = super::ext_from_url(&candidate);
            return Ok(DirectUrl {
                url: candidate,
                referer: BASE.to_string(),
                ext,
                quality: format!("{}k", br),
                preview: false,
            });
        }
    }
    Err("GDStudio 未找到可用音频地址".to_string())
}

pub fn lyric(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}

pub fn avatar(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}
