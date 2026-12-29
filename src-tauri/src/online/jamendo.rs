//! Jamendo 音源：https://www.jamendo.com/
//! 官方站点走 /api/tracks 获取真实下载/流地址，需带 SHA1 签名的 x-jam-call 头。
//! 注意：/api/search 搜索端点在服务端已不可用（返回 500），故搜索改用公开的
//! v3.0 数据 API（https://api.jamendo.com/v3.0/tracks/），需要用户注册获得的
//! client_id（免费）。搜索结果里直接携带音频地址（audio 字段），无需二次解析。

use super::*;
use serde_json::Value;
use sha1::{Digest, Sha1};

const API: &str = "https://www.jamendo.com/api";
const VERSION: &str = "4rkl5f"; // (288174867).toString(36)
const V3_API: &str = "https://api.jamendo.com/v3.0/tracks/";

fn x_jam_call(path: &str) -> String {
    // 生成与 musicdl/yt-dlp 相同的签名：$<sha1(path+rand)>*<rand>~
    // rand 形如 "0.5310391483096057"（random.random() 的 16 位小数表示）
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut digits = String::with_capacity(16);
    let mut n = nanos;
    let first = b'1' + (n % 9) as u8; // 1..=9，避免前导零
    digits.push(first as char);
    n = n / 9 + 7;
    for _ in 1..16 {
        digits.push(char::from(b'0' + (n % 10) as u8));
        n = n / 10 + 3;
    }
    let rand = format!("0.{}", digits);
    let mut hasher = Sha1::new();
    hasher.update(format!("{}{}", path, rand).as_bytes());
    let digest = hasher.finalize();
    let hex: String = digest.iter().map(|b| format!("{:02x}", b)).collect();
    format!("${}*{}~", hex, rand)
}

// 从 track 对象里按优先级提取流/下载 URL，返回 (url, ext)。
fn pick_url(v: &Value) -> Option<(String, String)> {
    let pref = ["flac", "mp33", "mp32", "mp3", "ogg"];
    // 先看 stream 对象
    if let Some(stream) = v.get("stream").and_then(|s| s.as_object()) {
        for key in pref {
            if let Some(u) = stream.get(key).and_then(|x| x.as_str()) {
                if !u.is_empty() {
                    let ext = if key == "mp33" || key == "mp32" { "mp3" } else { key };
                    return Some((u.to_string(), ext.to_string()));
                }
            }
        }
    }
    // 再看 download 对象
    if let Some(dl) = v.get("download").and_then(|s| s.as_object()) {
        for key in pref {
            if let Some(u) = dl.get(key).and_then(|x| x.as_str()) {
                if !u.is_empty() {
                    let ext = if key == "mp33" || key == "mp32" { "mp3" } else { key };
                    return Some((u.to_string(), ext.to_string()));
                }
            }
        }
    }
    None
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize, client_id: &str) -> Result<Vec<OnlineSong>, String> {
    let client_id = client_id.trim();
    if client_id.is_empty() {
        return Err("Jamendo 搜索需要 client_id（在 https://developer.jamendo.com 免费注册后获得）。请到 设置 → 音源凭据 → Jamendo 填入 client_id。".to_string());
    }
    // 公开 v3.0 数据 API：一次请求直接返回带音频地址的搜索结果。
    let url = format!(
        "{}?client_id={}&search={}&format=json&include=musicinfo&imagesize=300&audioformat=mp32&limit={}",
        V3_API,
        uri_encode(client_id),
        uri_encode(kw),
        limit.max(1)
    );
    let v = fetch_json(a, &url, &[]).map_err(|e| format!("Jamendo 搜索失败: {}", e))?;
    let arr = v
        .pointer("/results")
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default();
    let mut out = Vec::new();
    for item in &arr {
        let id = item.get("id").and_then(|x| x.as_str()).unwrap_or("");
        if id.is_empty() {
            continue;
        }
        let mut s = OnlineSong::new("jamendo", id, item.get("name").and_then(|x| x.as_str()).unwrap_or(""));
        s.artist = item.get("artist_name").and_then(|x| x.as_str()).unwrap_or("").to_string();
        s.album = item.get("album_name").and_then(|x| x.as_str()).unwrap_or("").to_string();
        s.duration = item.get("duration").and_then(|x| x.as_u64()).unwrap_or(0);
        s.cover = item.get("image").and_then(|x| x.as_str()).unwrap_or("").to_string();
        let audio = item
            .get("audio")
            .and_then(|x| x.as_str())
            .or_else(|| item.get("audiodownload").and_then(|x| x.as_str()))
            .unwrap_or("");
        s.extra = serde_json::json!({
            "audio": audio,
            "album_id": item.get("album_id").and_then(|x| x.as_str()).unwrap_or(""),
        });
        out.push(s);
    }
    out.truncate(limit.max(1));
    Ok(out)
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    // 优先使用搜索结果里直接携带的音频地址（v3.0 API）。
    let audio = song.extra_str("audio");
    if audio.starts_with("http") {
        let ext = ext_from_url(&audio);
        let quality = if ext == "flac" { "lossless" } else { "high" };
        return Ok(DirectUrl {
            url: audio,
            referer: "https://www.jamendo.com/".to_string(),
            ext,
            quality: quality.to_string(),
            preview: false,
        });
    }
    // 兜底：经 /api/tracks?id[]={id} 获取真实 stream/download URL
    let resp = a
        .get(&format!("{}/tracks", API))
        .query("id[]", &song.id)
        .set("x-jam-call", &x_jam_call("/api/tracks"))
        .set("x-jam-version", VERSION)
        .set("x-requested-with", "XMLHttpRequest")
        .set("Referer", "https://www.jamendo.com/")
        .call()
        .map_err(|e| super::describe_err(e))?;
    let body = resp
        .into_string()
        .map_err(|e| format!("jamendo tracks 读取响应失败: {}", e))?;
    let json: Value =
        serde_json::from_str(&body).map_err(|e| format!("jamendo tracks 解析失败: {}", e))?;
    let arr = json.as_array().ok_or("jamendo tracks 响应不是数组")?;
    let item = arr.first().ok_or("jamendo tracks 返回空列表")?;
    let (url, ext) = pick_url(item).ok_or("jamendo tracks 未找到可用流地址")?;
    let quality = if ext == "flac" { "lossless".to_string() } else { "high".to_string() };
    Ok(DirectUrl {
        url,
        referer: "https://www.jamendo.com/".to_string(),
        ext,
        quality,
        preview: false,
    })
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
