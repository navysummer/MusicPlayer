//! iTunes Podcast 音源：https://itunes.apple.com/
//! 搜索返回播客（容器），这里展开其 RSS feed 的若干集（episode）以便直接播放。
//! 每集直接取 enclosure URL。

use super::{DirectUrl, OnlineSong, fetch_json, fetch_text};
use serde_json::Value;

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/145.0.0.0 Safari/537.36";

fn jstr(v: &Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

/// 解析 itunes:duration（"HH:MM:SS" / "MM:SS" / 纯秒）为秒数
fn parse_duration(s: &str) -> u64 {
    let s = s.trim();
    if s.is_empty() {
        return 0;
    }
    if let Ok(n) = s.parse::<u64>() {
        return n;
    }
    if s.contains(':') {
        let parts: Vec<u64> = s
            .split(':')
            .filter_map(|p| p.trim().parse::<u64>().ok())
            .collect();
        match parts.len() {
            3 => return parts[0] * 3600 + parts[1] * 60 + parts[2],
            2 => return parts[0] * 60 + parts[1],
            _ => return parts.first().copied().unwrap_or(0),
        }
    }
    // "1小时20分" 之类
    let re = regex::Regex::new(r"(\d+)\s*(?:小时|时|h|hr)").unwrap();
    let h: u64 = re.captures(s).and_then(|c| c.get(1)).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
    let re = regex::Regex::new(r"(\d+)\s*(?:分钟|分|m|min)").unwrap();
    let m: u64 = re.captures(s).and_then(|c| c.get(1)).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
    if h > 0 || m > 0 {
        return h * 3600 + m * 60;
    }
    s.chars().filter(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0)
}

fn xml_field(item: &str, tag: &str) -> String {
    let re = regex::Regex::new(&format!(r"<{}[^>]*>(.*?)</{}>", tag, tag)).unwrap();
    if let Some(cap) = re.captures(item) {
        return cap.get(1).map(|m| m.as_str().trim().to_string()).unwrap_or_default();
    }
    // 自闭合 <enclosure url=".." /> 类
    let re = regex::Regex::new(&format!("<{}[^>]*url=\"([^\"]+)\"", tag)).unwrap();
    if let Some(cap) = re.captures(item) {
        return cap.get(1).map(|m| m.as_str().to_string()).unwrap_or_default();
    }
    String::new()
}

fn xml_attr(item: &str, tag: &str, attr: &str) -> String {
    let re = regex::Regex::new(&format!("<{}[^>]*{}=\"([^\"]+)\"", tag, attr)).unwrap();
    if let Some(cap) = re.captures(item) {
        return cap.get(1).map(|m| m.as_str().to_string()).unwrap_or_default();
    }
    String::new()
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let url = format!(
        "https://itunes.apple.com/search?term={}&limit={}&media=podcast",
        super::uri_encode(kw),
        limit.max(1)
    );
    let v = fetch_json(a, &url, &[("User-Agent", UA)])?;
    let mut out = Vec::new();
    let want = limit.max(1);
    if let Some(results) = v.get("results").and_then(|r| r.as_array()) {
        let mut expanded = 0usize;
        for pod in results {
            if out.len() >= want || expanded >= 3 {
                break;
            }
            let feed_url = jstr(pod, "feedUrl");
            let cid = jstr(pod, "collectionId");
            if feed_url.is_empty() || cid.is_empty() {
                continue;
            }
            expanded += 1;
            let collection = jstr(pod, "collectionName");
            let artist = jstr(pod, "artistName");
            let cover = if !jstr(pod, "artworkUrl600").is_empty() {
                jstr(pod, "artworkUrl600")
            } else {
                jstr(pod, "artworkUrl100")
            };
            let feed = fetch_text(a, &feed_url, &[("User-Agent", UA)]).unwrap_or_default();
            let items: Vec<&str> = feed
                .split("<item>")
                .skip(1)
                .map(|s| s.split("</item>").next().unwrap_or(""))
                .collect();
            for (idx, item) in items.iter().enumerate() {
                if out.len() >= want {
                    break;
                }
                let enclosure = xml_attr(item, "enclosure", "url");
                if enclosure.is_empty() || !enclosure.starts_with("http") {
                    continue;
                }
                let title = xml_field(item, "title");
                let title = if title.is_empty() {
                    format!("第 {} 集", idx + 1)
                } else {
                    title
                };
                let dur = parse_duration(&xml_field(item, "itunes:duration"));
                let mut s = OnlineSong::new("itunes", format!("{}ep{}", cid, idx + 1), title);
                s.artist = artist.clone();
                s.album = collection.clone();
                s.cover = cover.clone();
                s.duration = dur;
                s.extra = serde_json::json!({ "stream_url": enclosure });
                out.push(s);
            }
        }
    }
    Ok(out)
}

pub fn resolve_url(_a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let url = song.extra_str("stream_url");
    if url.is_empty() {
        return Err("iTunes 缺少播客地址".to_string());
    }
    let ext = super::ext_from_url(&url);
    Ok(DirectUrl {
        url,
        referer: String::new(),
        ext,
        quality: "episode".to_string(),
        preview: false,
    })
}

pub fn lyric(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}

pub fn avatar(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}
