//! Lizhi（荔枝）FM 音源：https://www.lizhi.fm/
//! 搜索返回单条声音（track），播放地址通过 cdn101/cdn5 的 CDN 模板拼出。

use super::{DirectUrl, OnlineSong, fetch_json};


const UA: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 9_1 like Mac OS X) AppleWebKit/601.1.46 (KHTML, like Gecko) Version/9.0 Mobile/13B143 Safari/601.1";
const DEVICE_ID: &str = "h5-b6ef91a9-3dbb-c716-1fdd-43ba08851150";
const QUALITIES: [&str; 3] = ["_ud.mp3", "_hd.mp3", "_sd.m4a"];

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let url = format!(
        "https://m.lizhi.fm/vodapi/search/voice?deviceId={}&keywords={}&page=1&receiptData=",
        DEVICE_ID,
        super::uri_encode(kw)
    );
    let v = fetch_json(a, &url, &[("Referer", "https://m.lizhi.fm")])?;
    let mut out = Vec::new();
    if let Some(arr) = v.get("data").and_then(|d| d.as_array()) {
        for item in arr {
            if out.len() >= limit.max(1) {
                break;
            }
            let voice = item.get("voiceInfo").and_then(|x| x.as_object());
            let id = voice
                .and_then(|x| x.get("voiceId"))
                .and_then(|x| x.as_str())
                .unwrap_or("");
            if id.is_empty() {
                continue;
            }
            let name = voice
                .and_then(|x| x.get("name"))
                .and_then(|x| x.as_str())
                .unwrap_or("");
            let user = item
                .get("userInfo")
                .and_then(|x| x.get("name"))
                .and_then(|x| x.as_str())
                .unwrap_or("");
            let cover = voice
                .and_then(|x| x.get("imageUrl"))
                .and_then(|x| x.as_str())
                .unwrap_or("");
            let dur = voice
                .and_then(|x| x.get("duration"))
                .and_then(|x| x.as_f64())
                .unwrap_or(0.0) as u64;
            let track_url = item
                .get("voicePlayProperty")
                .and_then(|x| x.get("trackUrl"))
                .and_then(|x| x.as_str())
                .unwrap_or("");
            let mut s = OnlineSong::new("lizhi", id, name);
            s.artist = user.to_string();
            s.album = user.to_string();
            s.cover = cover.to_string();
            s.duration = dur;
            s.extra = serde_json::json!({
                "track_url": track_url,
                "image_url": cover,
            });
            out.push(s);
        }
    }
    Ok(out)
}

fn base_track_url(song: &OnlineSong) -> String {
    let tu = song.extra_str("track_url");
    if tu.starts_with("http") {
        return tu;
    }
    // 无 trackUrl 时，从封面 URL 里的日期路径推导 CDN 地址
    let img = song.extra_str("image_url");
    let re = regex::Regex::new(r"/(\d{4}/\d{2}/\d{2})(?:/|$)").unwrap();
    if let Some(cap) = re.captures(&img) {
        if let Some(date) = cap.get(1) {
            if !date.as_str().is_empty() {
                return format!(
                    "https://cdn101.lizhi.fm/audio/{}/{}{}",
                    date.as_str(),
                    song.id,
                    "_sd.m4a"
                );
            }
        }
    }
    String::new()
}

fn candidate_url(base: &str, quality: &str) -> String {
    // musicdl: download_url[:-7] + quality，再把 cdn5 换成 cdn101
    let stripped = if base.len() >= 7 {
        &base[..base.len() - 7]
    } else {
        base
    };
    let url = format!("{}{}", stripped, quality);
    url.replace("//cdn5.lizhi.fm/audio/", "//cdn101.lizhi.fm/audio/")
}

pub fn resolve_url(_a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let base = base_track_url(song);
    if base.is_empty() {
        return Err("荔枝缺少音频地址".to_string());
    }
    let headers = [("User-Agent", UA), ("Referer", "https://m.lizhi.fm")];
    let mut first: Option<String> = None;
    for q in QUALITIES.iter() {
        let url = candidate_url(&base, q);
        if first.is_none() {
            first = Some(url.clone());
        }
        if super::probe_audio(&url, &headers) {
            return Ok(DirectUrl {
                url,
                referer: "https://m.lizhi.fm".to_string(),
                ext: if q.ends_with(".mp3") { "mp3".into() } else { "m4a".into() },
                quality: q.trim_start_matches('_').to_string(),
                preview: false,
            });
        }
    }
    // 尽力而为：返回主候选，交由播放端尝试
    Ok(DirectUrl {
        url: first.unwrap_or(base),
        referer: "https://m.lizhi.fm".to_string(),
        ext: "m4a".to_string(),
        quality: "best".to_string(),
        preview: false,
    })
}

pub fn lyric(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}

pub fn avatar(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}
