//! Qingting（蜻蜓 FM）音源：https://m.qingting.fm/
//! 搜索返回单期节目（program），播放地址需登录态（qingting_id + access_token）
//! 并对 `/m-bff/v1/audiostreams/...` 路径做 HMAC-MD5 签名。

use super::{DirectUrl, OnlineSong, fetch_json};
use serde_json::Value;

const UA: &str = "QingTing-iOS/10.7.9.0 com.Qting.QTTour Mozilla/5.0 (iPhone; CPU iPhone OS 16_6_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Mobile/15E148";
const QT_APP_VERSION: &str = "10.7.9.0";
const HMAC_KEY: &str = "99@b8#571(bb38_b";
const DEVICE_ID: &str = "66f6e3b560ad8876e52e6e67ee535c5c";

fn jstr(v: &Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

/// HMAC-MD5（用 md5::Context 手写，hex 输出）
fn hmac_md5_hex(key: &[u8], msg: &[u8]) -> String {
    const BLOCK: usize = 64;
    let mut k = vec![0u8; BLOCK];
    if key.len() > BLOCK {
        let d = md5::compute(key);
        k[..16].copy_from_slice(&d.0);
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; BLOCK];
    let mut opad = [0x5cu8; BLOCK];
    for i in 0..BLOCK {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let mut inner = md5::Context::new();
    inner.consume(&ipad);
    inner.consume(msg);
    let inner_digest = inner.compute();
    let mut outer = md5::Context::new();
    outer.consume(&opad);
    outer.consume(&inner_digest.0);
    let d = outer.compute();
    d.0.iter().map(|b| format!("{:02x}", b)).collect()
}

fn cred_kv(cred: &str) -> Vec<(String, String)> {
    let c = cred.trim();
    if c.starts_with('{') {
        if let Ok(v) = serde_json::from_str::<Value>(c) {
            return v
                .as_object()
                .map(|o| {
                    o.iter()
                        .filter_map(|(k, val)| val.as_str().map(|s| (k.clone(), s.to_string())))
                        .collect()
                })
                .unwrap_or_default();
        }
    }
    super::parse_cookie_pairs(c)
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let url = format!(
        "https://app.qtfm.cn/m-bff/v1/search/result?k={}&sort_type=0&page=1&include=program_ondemand&pagesize={}&k_src=direct",
        super::uri_encode(kw),
        limit.max(1)
    );
    let v = fetch_json(a, &url, &[("User-Agent", UA), ("QT-App-Version", QT_APP_VERSION)])?;
    let mut out = Vec::new();
    if let Some(arr) = v
        .get("data")
        .and_then(|d| d.get("data"))
        .and_then(|d| d.as_array())
    {
        for item in arr {
            if out.len() >= limit.max(1) {
                break;
            }
            if item.get("type").and_then(|x| x.as_str()).unwrap_or("") != "program" {
                continue;
            }
            let id = jstr(item, "id");
            if id.is_empty() {
                continue;
            }
            let title = jstr(item, "title");
            let cover = jstr(item, "cover");
            let dur = item
                .get("duration")
                .and_then(|x| x.as_f64())
                .unwrap_or(0.0) as u64;
            // app url 形如 qingtingfm://...?channel_id=..&program_id=..
            let app_url = jstr(item, "url");
            let channel_id = url_param(&app_url, "channel_id");
            let mut s = OnlineSong::new("qingting", id.clone(), title);
            s.cover = cover;
            s.duration = dur;
            s.extra = serde_json::json!({
                "channel_id": channel_id,
                "program_id": id,
            });
            out.push(s);
        }
    }
    Ok(out)
}

fn url_param(url: &str, key: &str) -> String {
    let query = url.split('?').nth(1).unwrap_or("");
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return v.to_string();
            }
        }
    }
    String::new()
}

fn ensure_access_token(kv: &[(String, String)], a: &ureq::Agent) -> Result<String, String> {
    let get = |k: &str| {
        kv.iter()
            .find(|(kk, _)| kk.eq_ignore_ascii_case(k))
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    };
    let token = get("access_token");
    if !token.is_empty() {
        return Ok(token);
    }
    let qid = get("qingting_id");
    let refresh = get("refresh_token");
    if qid.is_empty() || refresh.is_empty() {
        return Err("蜻蜓 FM 需要登录态：qingting_id + access_token（或 refresh_token）".to_string());
    }
    let body = format!(
        "refresh_token={}&qingting_id={}&device_id={}&grant_type=refresh_token",
        super::uri_encode(&refresh),
        super::uri_encode(&qid),
        DEVICE_ID
    );
    let text = super::post_form(
        a,
        "https://user.qtfm.cn/u2/api/v4/auth",
        &[
            ("User-Agent", UA),
            ("Content-Type", "application/x-www-form-urlencoded"),
        ],
        &body,
    )?;
    let v: Value = serde_json::from_str(text.trim()).map_err(|e| format!("蜻蜓刷新令牌失败: {}", e))?;
    v.get("data")
        .and_then(|d| d.get("access_token"))
        .and_then(|x| x.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| "蜻蜓刷新令牌未返回 access_token".to_string())
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong, cred: &str) -> Result<DirectUrl, String> {
    let kv = cred_kv(cred);
    let get = |k: &str| {
        kv.iter()
            .find(|(kk, _)| kk.eq_ignore_ascii_case(k))
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    };
    let token = ensure_access_token(&kv, a)?;
    let qid = get("qingting_id");
    if qid.is_empty() {
        return Err("蜻蜓 FM 缺少 qingting_id".to_string());
    }
    let channel_id = song.extra_str("channel_id");
    let program_id = song.extra_str("program_id");
    if channel_id.is_empty() || program_id.is_empty() {
        return Err("蜻蜓缺少节目标识".to_string());
    }
    let path_query = format!(
        "/m-bff/v1/audiostreams/channel/{}/program/{}?access_token={}&device_id={}&qingting_id={}&type=play",
        channel_id, program_id, token, DEVICE_ID, qid
    );
    let sign = hmac_md5_hex(HMAC_KEY.as_bytes(), path_query.as_bytes());
    let url = format!("https://app.qtfm.cn{}&sign={}", path_query, sign);
    let v = fetch_json(
        a,
        &url,
        &[("User-Agent", UA), ("QT-App-Version", QT_APP_VERSION)],
    )?;
    let mut editions: Vec<Value> = Vec::new();
    if let Some(arr) = v.get("data").and_then(|d| d.get("editions")).and_then(|d| d.as_array()) {
        editions.extend(arr.iter().cloned());
    }
    if let Some(arr) = v
        .get("data")
        .and_then(|d| d.get("backup_editions"))
        .and_then(|d| d.as_array())
    {
        editions.extend(arr.iter().cloned());
    }
    // 按 (size, bitrate) 降序
    editions.sort_by(|x, y| {
        let sx = x.get("size").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let sy = y.get("size").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let bx = x.get("bitrate").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let by = y.get("bitrate").and_then(|v| v.as_f64()).unwrap_or(0.0);
        sy.partial_cmp(&sx)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(by.partial_cmp(&bx).unwrap_or(std::cmp::Ordering::Equal))
    });
    let headers = [("User-Agent", UA)];
    for ed in &editions {
        let urls = match ed.get("urls") {
            Some(Value::String(s)) => vec![s.clone()],
            Some(Value::Array(arr)) => arr
                .iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect(),
            _ => vec![],
        };
        for u in urls {
            if !u.starts_with("http") {
                continue;
            }
            if super::probe_audio(&u, &headers) {
                let ext = super::ext_from_url(&u);
                return Ok(DirectUrl {
                    url: u,
                    referer: "https://app.qtfm.cn".to_string(),
                    ext,
                    quality: format!("{}k", ed.get("bitrate").and_then(|x| x.as_f64()).unwrap_or(0.0) as u64),
                    preview: false,
                });
            }
        }
    }
    Err("蜻蜓未找到可用音频地址（请确认账号已登录）".to_string())
}

pub fn lyric(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}

pub fn avatar(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}
