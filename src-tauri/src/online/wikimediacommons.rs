//! Wikimedia Commons 音源：https://commons.wikimedia.org/
//! 公开 MediaWiki API，无需 Key。搜索 audio 文件并提供原始 URL 播放。

use super::{DirectUrl, OnlineSong};
use serde_json::Value;

const API: &str = "https://commons.wikimedia.org/w/api.php";

// 去除 HTML 标签（extmetadata 中 Artist 等字段为 HTML 片段）
fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.trim().to_string()
}

fn meta(v: &Value, key: &str) -> String {
    v.get("extmetadata")
        .and_then(|m| m.get(key))
        .and_then(|x| x.get("value").or_else(|| Some(x)))
        .and_then(|x| x.as_str())
        .map(strip_tags)
        .unwrap_or_default()
}

fn song_from(page: &Value) -> Option<OnlineSong> {
    let ii = page.get("imageinfo")?.as_array()?.first()?;
    let url = ii.get("url")?.as_str()?;
    if !url.starts_with("http") {
        return None;
    }
    let mime = ii.get("mime").and_then(|x| x.as_str()).unwrap_or("");
    let ext = super::ext_from_url(url);
    if !mime.starts_with("audio/") && !ext.eq_ignore_ascii_case("mp3")
        && !ext.eq_ignore_ascii_case("ogg") && !ext.eq_ignore_ascii_case("oga")
        && !ext.eq_ignore_ascii_case("flac") && !ext.eq_ignore_ascii_case("wav")
        && !ext.eq_ignore_ascii_case("m4a") && !ext.eq_ignore_ascii_case("opus")
    {
        return None;
    }
    let pageid = page
        .get("pageid")
        .and_then(|x| x.as_u64())
        .map(|n| n.to_string())
        .unwrap_or_else(|| url.to_string());
    let title_raw = page.get("title").and_then(|x| x.as_str()).unwrap_or("");
    let title = {
        let obj = meta(ii, "ObjectName");
        if !obj.is_empty() {
            obj
        } else {
            let desc = meta(ii, "ImageDescription");
            if !desc.is_empty() {
                desc
            } else {
                title_raw.trim_start_matches("File:").to_string()
            }
        }
    };
    let artist = {
        let a = meta(ii, "Artist");
        if !a.is_empty() {
            a
        } else {
            let c = meta(ii, "Credit");
            if !c.is_empty() {
                c
            } else {
                let au = meta(ii, "Author");
                if !au.is_empty() {
                    au
                } else {
                    meta(ii, "Attribution")
                }
            }
        }
    };
    let album = {
        let c = meta(ii, "Collection");
        if !c.is_empty() {
            c
        } else {
            let cat = meta(ii, "Categories");
            if !cat.is_empty() {
                cat
            } else {
                "Wikimedia Commons".to_string()
            }
        }
    };
    let duration = ii.get("duration").and_then(|x| x.as_u64()).unwrap_or(0);
    let cover = ii.get("thumburl").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let mut song = OnlineSong::new("wikimediacommons", pageid, title);
    song.artist = artist;
    song.album = album;
    song.duration = duration;
    song.cover = cover;
    song.ext = ext;
    song.free = true;
    song.extra["url"] = serde_json::Value::String(url.to_string());
    Some(song)
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let url = format!(
        "{}?action=query&generator=search&gsrsearch={}%20filetype%3Aaudio&gsrnamespace=6&gsrlimit={}&gsroffset=0&prop=imageinfo&iiprop=url%7Csize%7Cmime%7Cextmetadata&iiurlwidth=500&format=json&formatversion=2&origin=*",
        API,
        super::uri_encode(kw),
        limit.max(1)
    );
    let json = super::fetch_json(a, &url, &[])?;
    let mut list = Vec::new();
    let pages = json.get("query").and_then(|q| q.get("pages"));
    if let Some(arr) = pages.and_then(|p| p.as_array()) {
        for page in arr {
            if let Some(s) = song_from(page) {
                list.push(s);
            }
        }
    } else if let Some(obj) = pages.and_then(|p| p.as_object()) {
        for page in obj.values() {
            if let Some(s) = song_from(page) {
                list.push(s);
            }
        }
    }
    Ok(list)
}

pub fn resolve_url(_a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let url = song.extra_str("url");
    if url.is_empty() {
        return Err("Wikimedia Commons 未提供播放地址".to_string());
    }
    Ok(DirectUrl {
        url,
        referer: "https://commons.wikimedia.org/".to_string(),
        ext: if song.ext.is_empty() { "mp3".to_string() } else { song.ext.clone() },
        quality: "stream".to_string(),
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
