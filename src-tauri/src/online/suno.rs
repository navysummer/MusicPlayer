//! Suno 音源：https://suno.com/discover
//! 走 studio-api-prod.suno.com/api/unified/feed 的 omnisearch_songs。
//! 注意：该 API 主机在当前网络下不可达（连接超时/地理限制），代码按 musicdl 实现。

use super::{DirectUrl, OnlineSong};
use base64::Engine;
use serde_json::json;
use serde_json::Value;

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Safari/537.36";
const API: &str = "https://studio-api-prod.suno.com/api/unified/feed";

// 生成 browser-token：{"token": base64url_nopad({"timestamp": millis})}
fn browser_token() -> String {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let inner = format!("{{\"timestamp\":{}}}", millis);
    let token = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(inner);
    format!("{{\"token\":\"{}\"}}", token)
}

// 生成一个类 uuid 的 device-id（本实现用时间+进程号伪随机派生，仅需非空且唯一即可）
fn device_id() -> String {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id() as u128;
    format!("{:032x}", n ^ (pid << 64))
}

fn post_feed(a: &ureq::Agent, kw: &str, page_size: usize) -> Result<Value, String> {
    let body = json!({
        "feed_id": "omnisearch_songs",
        "cursor": Value::Null,
        "page_size": page_size,
        "request_metadata": { "term": kw },
    });
    let resp = a
        .post(API)
        .set("accept", "*/*")
        .set("content-type", "application/json")
        .set("origin", "https://suno.com")
        .set("referer", "https://suno.com/")
        .set("browser-token", &browser_token())
        .set("device-id", &device_id())
        .set("user-agent", UA)
        .send_string(&body.to_string())
        .map_err(|e| match &e {
            ureq::Error::Status(401, _) | ureq::Error::Status(403, _) => {
                "Suno 需要登录凭证（Clerk 会话 + 反机器人 browser-token），无法匿名访问。该音源已保留但需要登录后才能使用。".to_string()
            }
            _ => super::describe_err(e),
        })?;
    let text = resp
        .into_string()
        .map_err(|e| format!("suno 读取响应失败: {}", e))?;
    serde_json::from_str(text.trim()).map_err(|e| format!("suno 解析失败: {}", e))
}

fn jstr(v: &Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn jstr_nested(v: &Value, keys: &[&str]) -> String {
    let mut cur = v;
    for k in keys {
        match cur.get(k) {
            Some(next) => cur = next,
            None => return String::new(),
        }
    }
    cur.as_str().unwrap_or("").to_string()
}

fn best_media_url(item: &Value, id: &str) -> (String, String) {
    // 返回 (url, ext)
    let media_urls = item.get("media_urls").and_then(|m| m.as_array()).cloned().unwrap_or_default();
    // 优先 m4a-opus，其次 mp3
    let mut found: Option<(String, String)> = None;
    for m in &media_urls {
        let ct = jstr(m, "content_type");
        let url = jstr(m, "url");
        if url.is_empty() {
            continue;
        }
        let ext = if ct == "m4a-opus" {
            "m4a".to_string()
        } else if ct == "mp3" {
            "mp3".to_string()
        } else {
            super::ext_from_url(&url)
        };
        let is_pref = ct == "m4a-opus" || ct == "mp3";
        if is_pref {
            found = Some((url, ext));
            break;
        }
    }
    if let Some(f) = found {
        return f;
    }
    let audio = jstr(item, "audio_url");
    if !audio.is_empty() {
        let ext = super::ext_from_url(&audio);
        return (audio, ext);
    }
    (format!("https://cdn1.suno.ai/{}.mp3", id), "mp3".to_string())
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let page_size = limit.max(1);
    let json = post_feed(a, kw, page_size)?;
    let mut list = Vec::new();
    let items = json
        .get("feed")
        .and_then(|f| f.get("items"))
        .and_then(|i| i.as_array())
        .cloned()
        .unwrap_or_default();
    for item in items {
        if list.len() >= limit.max(1) {
            break;
        }
        if jstr(&item, "content_type") != "clip" {
            continue;
        }
        let ci = item.get("content_item").cloned().unwrap_or(item);
        let id = jstr(&ci, "id");
        if id.is_empty() {
            continue;
        }
        let title = jstr(&ci, "title");
        if title.is_empty() {
            continue;
        }
        let artist = jstr_nested(&ci, &["persona", "name"]);
        let artist = if artist.is_empty() { jstr(&ci, "display_name") } else { artist };
        let album = jstr(&ci, "model_name");
        let cover = jstr(&ci, "image_large_url");
        let cover = if cover.is_empty() { jstr(&ci, "image_url") } else { cover };
        let duration = ci
            .get("metadata")
            .and_then(|m| m.get("duration"))
            .and_then(|d| d.as_f64())
            .map(|d| d as u64)
            .unwrap_or(0);
        let prompt = jstr_nested(&ci, &["metadata", "prompt"]);
        let (url, ext) = best_media_url(&ci, &id);
        let mut song = OnlineSong::new("suno", id, title);
        song.artist = artist;
        song.album = album;
        song.cover = cover;
        song.duration = duration;
        song.ext = ext;
        song.free = true;
        song.extra["url"] = Value::String(url);
        if !prompt.is_empty() {
            song.extra["lyric"] = Value::String(prompt);
        }
        list.push(song);
    }
    Ok(list)
}

pub fn resolve_url(_a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let url = song.extra_str("url");
    if url.is_empty() {
        return Err("suno 缺少播放地址".to_string());
    }
    let ext = if song.ext.is_empty() {
        super::ext_from_url(&url)
    } else {
        song.ext.clone()
    };
    Ok(DirectUrl {
        url,
        referer: "https://suno.com/".to_string(),
        ext,
        quality: "high".to_string(),
        preview: false,
    })
}

pub fn lyric(_a: &ureq::Agent, song: &OnlineSong) -> Result<Option<String>, String> {
    let lrc = song.extra_str("lyric");
    if lrc.trim().is_empty() {
        Ok(None)
    } else {
        Ok(Some(lrc))
    }
}

pub fn avatar(_a: &ureq::Agent, song: &OnlineSong) -> Result<Option<String>, String> {
    if song.cover.is_empty() {
        Ok(None)
    } else {
        Ok(Some(song.cover.clone()))
    }
}
