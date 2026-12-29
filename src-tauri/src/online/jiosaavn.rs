//! JioSaavn 音源：https://www.jiosaavn.com/
//! 搜索与详情走 jiosaavn.com/api.php，加密媒体地址用 DES-ECB 解密。

use super::{DirectUrl, OnlineSong};
use base64::Engine;
use serde_json::Value;

const API: &str = "https://www.jiosaavn.com/api.php";

fn des_decrypt_url(enc_url: &str) -> Option<String> {
    let ciphertext = base64::engine::general_purpose::STANDARD.decode(enc_url.trim()).ok()?;
    let mut key = [0u8; 8];
    key.copy_from_slice(b"38346591");
    use des::cipher::{BlockDecrypt, KeyInit};
    use des::cipher::generic_array::GenericArray;
    let cipher = des::Des::new_from_slice(&key).ok()?;
    let mut data = ciphertext;
    while data.len() % 8 != 0 {
        data.push(0);
    }
    for chunk in data.chunks_mut(8) {
        let mut block = GenericArray::clone_from_slice(chunk);
        cipher.decrypt_block(&mut block);
        chunk.copy_from_slice(&block);
    }
    // PKCS7 unpadding, else strip trailing NUL
    if let Some(&last) = data.last() {
        if (1..=8).contains(&last) && data.len() >= last as usize {
            let pad = last as usize;
            if data[data.len() - pad..].iter().all(|&b| b == last) {
                data.truncate(data.len() - pad);
            }
        }
    }
    let s = String::from_utf8_lossy(&data).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s.replace("http://", "https://"))
    }
}

fn song_from(v: &Value) -> Option<OnlineSong> {
    let id = v.get("id")?.as_str()?.to_string();
    let title = v
        .get("title")
        .and_then(|x| x.as_str())
        .or_else(|| v.get("song").and_then(|x| x.as_str()))
        .unwrap_or("")
        .to_string();
    let artist = v
        .get("primary_artists")
        .and_then(|x| x.as_str())
        .or_else(|| v.get("singers").and_then(|x| x.as_str()))
        .or_else(|| v.get("artists").and_then(|x| x.as_str()))
        .unwrap_or("")
        .to_string();
    let album = v.get("album").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let cover = v.get("image").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let duration = v.get("duration").and_then(|x| x.as_u64()).unwrap_or(0);
    let mut song = OnlineSong::new("jiosaavn", id, title);
    song.artist = artist;
    song.album = album;
    song.duration = duration;
    song.cover = cover;
    song.ext = "mp3".to_string();
    song.free = true;
    Some(song)
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let url = format!(
        "{}?p=1&q={}&_format=json&_marker=0&api_version=4&ctx=web6dot0&n={}&__call=search.getResults",
        API,
        super::uri_encode(kw),
        limit.max(1)
    );
    let json = super::fetch_json(a, &url, &[
        ("User-Agent", super::UA),
        ("Accept", "application/json"),
    ])?;
    let mut list = Vec::new();
    if let Some(arr) = json.get("results").and_then(|r| r.as_array()) {
        for item in arr {
            if let Some(s) = song_from(item) {
                list.push(s);
                if list.len() >= limit.max(1) {
                    break;
                }
            }
        }
    }
    Ok(list)
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let url = format!(
        "{}?__call=song.getDetails&cc=in&_format=json&_marker=0&pids={}",
        API, song.id
    );
    let json = super::fetch_json(a, &url, &[
        ("User-Agent", super::UA),
        ("Accept", "application/json"),
    ])?;
    let detail = json.get(&song.id).cloned().unwrap_or(json.clone());
    let mut play_url = detail
        .get("media_url")
        .and_then(|x| x.as_str())
        .map(|s| s.to_string())
        .unwrap_or_default();
    if play_url.is_empty() {
        for key in ["encrypted_media_url", "encrypted_drm_media_url"] {
            if let Some(e) = detail.get(key).and_then(|x| x.as_str()) {
                if let Some(u) = des_decrypt_url(e) {
                    play_url = u;
                    break;
                }
            }
        }
    }
    if play_url.is_empty() {
        play_url = detail
            .get("media_preview_url")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
    }
    if play_url.is_empty() || !play_url.starts_with("http") {
        return Err("JioSaavn 未返回可用播放地址".to_string());
    }
    // Prefer 320 quality; rewrite the bitrate segment in the URL
    for q in ["320", "160", "96", "48", "12"] {
        let candidate = replace_quality(&play_url, q);
        if !candidate.is_empty() {
            play_url = candidate;
            break;
        }
    }
    let ext = super::ext_from_url(&play_url);
    Ok(DirectUrl {
        url: play_url,
        referer: String::new(),
        ext,
        quality: "320".to_string(),
        preview: false,
    })
}

fn replace_quality(url: &str, quality: &str) -> String {
    let mut out = url.to_string();
    let mut changed = false;
    for old in ["_12.", "_48.", "_96.", "_160.", "_320."] {
        let new = format!("_{}.", quality);
        if out.contains(old) {
            out = out.replace(old, &new);
            changed = true;
        }
    }
    if changed {
        out
    } else {
        String::new()
    }
}

pub fn lyric(a: &ureq::Agent, song: &OnlineSong) -> Result<Option<String>, String> {
    let url = format!(
        "{}?__call=lyrics.getLyrics&ctx=web6dot0&api_version=4&_format=json&_marker=0%3F_marker%3D0&lyrics_id={}",
        API, song.id
    );
    let json = super::fetch_json(a, &url, &[("User-Agent", super::UA)])?;
    let text = json
        .get("lyrics")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    // Strip HTML tags
    let text = strip_tags(&text);
    if text.trim().len() > 8 {
        Ok(Some(text))
    } else {
        Ok(None)
    }
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push('\n');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

pub fn avatar(_a: &ureq::Agent, song: &OnlineSong) -> Result<Option<String>, String> {
    if song.cover.is_empty() {
        Ok(None)
    } else {
        Ok(Some(song.cover.clone()))
    }
}
