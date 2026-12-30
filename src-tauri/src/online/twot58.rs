//! 爱听音乐网音源：https://www.2t58.com/
//! 纯网页直链路径：/plug/down.php?ac=music&id=..&k=..，按音质依次探测。

use super::{DirectUrl, OnlineSong, fetch_text, redirect_url, probe_audio};

const BASE: &str = "https://www.2t58.com";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/149.0.0.0 Safari/537.36";
const QUALITIES: [&str; 3] = ["flac", "wav", "320"];

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let want = limit.max(1);
    let url = format!("{}/so/{}.html", BASE, super::uri_encode(kw));
    let html = fetch_text(a, &url, &[("User-Agent", UA)])?;
    let re = regex::Regex::new(r#"(?is)<li\b[^>]*>.*?<a\b[^>]*href=["']([^"']*\.html)["'][^>]*>(.*?)</a>"#).unwrap();
    let mut out = Vec::new();
    for caps in re.captures_iter(&html) {
        if out.len() >= want {
            break;
        }
        let href = caps[1].to_string();
        let title = super::strip_tags_html(&caps[2]);
        let id = href
            .trim_end_matches(".html")
            .rsplit('/')
            .next()
            .unwrap_or("")
            .to_string();
        if id.is_empty() || title.is_empty() {
            continue;
        }
        let mut s = OnlineSong::new("twot58", id.clone(), title);
        s.extra = serde_json::json!({ "song_id": id });
        out.push(s);
    }
    Ok(out)
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let id = song.extra_str("song_id");
    if id.is_empty() {
        return Err("爱听缺少歌曲 id".to_string());
    }
    let headers: [(&str, &str); 1] = [("User-Agent", UA)];
    for quality in QUALITIES {
        let cand = format!("{}/plug/down.php?ac=music&id={}&k={}", BASE, id, quality);
        let final_url = match redirect_url(a, &cand, &headers) {
            Ok(u) => u,
            Err(_) => continue,
        };
        if !probe_audio(&final_url, &headers) {
            continue;
        }
        let ext = super::ext_from_url(&final_url);
        return Ok(DirectUrl {
            url: final_url,
            referer: BASE.to_string(),
            ext,
            quality: quality.to_string(),
            preview: false,
        });
    }
    Err("爱听未找到可用直链".to_string())
}

pub fn lyric(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}

pub fn avatar(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}
