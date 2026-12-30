//! 好听音乐网音源：http://www.htqyy.com/
//! 纯网页直链路径：歌曲页脚本里 fileHost + mp3。

use super::{DirectUrl, OnlineSong, fetch_text, strip_tags_html};

const BASE: &str = "http://www.htqyy.com";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36";

fn li_items(html: &str) -> Vec<String> {
    let re = regex::Regex::new(r#"(?is)<li\b[^>]*class=["'][^"']*\bmusicItem\b[^"']*["'][^>]*>(.*?)</li>"#).unwrap();
    re.captures_iter(html).map(|c| c[1].to_string()).collect()
}

fn first_attr(frag: &str, name: &str) -> String {
    let pattern = format!(r#"(?i)\b{}\s*=\s*["']([^"']*)["']"#, regex::escape(name));
    if let Ok(re) = regex::Regex::new(&pattern) {
        if let Some(caps) = re.captures(frag) {
            return caps[1].to_string();
        }
    }
    String::new()
}

fn span_anchor_text(frag: &str, cls: &str) -> (String, String) {
    let pattern = format!(
        r#"(?is)<span\b[^>]*class=["'][^"']*\b{}\b[^"']*["'][^>]*>\s*<a\b[^>]*href=["']([^"']*)["'][^>]*>(.*?)</a>"#,
        regex::escape(cls)
    );
    if let Ok(re) = regex::Regex::new(&pattern) {
        if let Some(caps) = re.captures(frag) {
            return (caps[1].to_string(), strip_tags_html(&caps[2]));
        }
    }
    (String::new(), String::new())
}

fn plain_text_by_class(frag: &str, cls: &str) -> String {
    let pattern = format!(
        r#"(?is)<span\b[^>]*class=["'][^"']*\b{}\b[^"']*["'][^>]*>\s*<a\b[^>]*>(.*?)</a>"#,
        regex::escape(cls)
    );
    if let Ok(re) = regex::Regex::new(&pattern) {
        if let Some(caps) = re.captures(frag) {
            return strip_tags_html(&caps[1]);
        }
    }
    String::new()
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let want = limit.max(1);
    let url = format!("{}/home/search?wd={}", BASE, super::uri_encode(kw));
    let html = fetch_text(a, &url, &[("User-Agent", UA)])?;
    let mut out = Vec::new();
    for item in li_items(&html) {
        if out.len() >= want {
            break;
        }
        let song_id = first_attr(&item, "value");
        if song_id.is_empty() {
            continue;
        }
        let (play_href, title) = span_anchor_text(&item, "title");
        if play_href.is_empty() || title.is_empty() {
            continue;
        }
        let artist = plain_text_by_class(&item, "artistName");
        let album = plain_text_by_class(&item, "albumName");
        let mut s = OnlineSong::new("htqyy", song_id.clone(), title);
        s.artist = artist;
        s.album = album;
        s.extra = serde_json::json!({ "song_id": song_id, "play_url": super::urljoin(BASE, &play_href) });
        out.push(s);
    }
    Ok(out)
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let play_url = song.extra_str("play_url");
    if play_url.is_empty() {
        return Err("好听缺少播放页".to_string());
    }
    let page = fetch_text(a, &play_url, &[("User-Agent", UA)])?;
    let file_host = extract_var(&page, "fileHost");
    let mp3_path = extract_var(&page, "mp3");
    if file_host.is_empty() || mp3_path.is_empty() {
        return Err("好听歌曲页未找到直链脚本".to_string());
    }
    let dl = format!("{}{}", file_host, mp3_path);
    if !dl.starts_with("http") {
        return Err("好听未返回直链".to_string());
    }
    let ext = super::ext_from_url(&dl);
    Ok(DirectUrl {
        url: dl,
        referer: BASE.to_string(),
        ext,
        quality: "mp3".to_string(),
        preview: false,
    })
}

fn extract_var(js: &str, name: &str) -> String {
    let pattern = format!(r#"(?is)\bvar\s+{}\s*=\s*(?:"([^"]*)"|'([^']*)'|([0-9]+))\s*;"#, regex::escape(name));
    if let Ok(re) = regex::Regex::new(&pattern) {
        if let Some(caps) = re.captures(js) {
            for g in [1, 2, 3] {
                if let Some(m) = caps.get(g) {
                    return m.as_str().to_string();
                }
            }
        }
    }
    String::new()
}

pub fn lyric(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}

pub fn avatar(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}
