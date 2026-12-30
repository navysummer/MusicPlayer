//! 音乐岛音源：https://1mp3.top/
//! 未配置夸克 Cookie 时走网页直链路径（/geturl）。

use super::{DirectUrl, OnlineSong, child_divs, div_inner_all, fetch_text, fetch_json, strip_tags_html};

const BASE: &str = "https://1mp3.top";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36";

fn b64_decode(s: &str) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD
        .decode(s)
        .ok()
        .and_then(|v| String::from_utf8(v).ok())
        .unwrap_or_default()
}

fn col_text(frag: &str) -> String {
    let re = regex::Regex::new(r#"(?is)<div\b[^>]*>(.*?)</div>"#).unwrap();
    re.captures(frag)
        .map(|c| strip_tags_html(&c[1]))
        .unwrap_or_default()
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let want = limit.max(1);
    let url = format!("{}/search.html?keyword={}", BASE, super::uri_encode(kw));
    let html = fetch_text(a, &url, &[("User-Agent", UA)])?;
    let anchor_re = regex::Regex::new(r#"(?is)<a\b[^>]*href=["'][^"']*/mdetail/[^"']*["'][^>]*>(.*?)</a>"#).unwrap();
    let mut out = Vec::new();
    for caps in anchor_re.captures_iter(&html) {
        if out.len() >= want {
            break;
        }
        let frag = caps[0].to_string();
        let href = super::attr_value(&frag, "href");
        let token = href.rsplit('/').next().unwrap_or("").to_string();
        if token.is_empty() {
            continue;
        }
        let decoded = b64_decode(&token);
        let music_id = decoded.split('|').next().unwrap_or("").to_string();
        if music_id.is_empty() {
            continue;
        }
        // title/singer come from the first div.row > div columns inside the anchor
        let mut title = String::new();
        let mut singer = String::new();
        if let Some(row) = div_inner_all(&frag, "row").into_iter().next() {
            let cols = child_divs(&row);
            title = cols.first().map(|c| col_text(c)).unwrap_or_default();
            singer = cols.get(1).map(|c| col_text(c)).unwrap_or_default();
        }
        let mut s = OnlineSong::new("yinyuedao", music_id.clone(), title);
        s.artist = singer;
        s.extra = serde_json::json!({ "music_id": music_id, "token": token });
        out.push(s);
    }
    Ok(out)
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let token = song.extra_str("token");
    if token.is_empty() {
        return Err("音乐岛缺少歌曲 token".to_string());
    }
    let url = format!("{}/geturl?id={}&quality=exhigh&type=json", BASE, token);
    let v = fetch_json(a, &url, &[("User-Agent", UA), ("Referer", &format!("{}/", BASE))])?;
    let dl = v
        .get("data")
        .and_then(|d| d.get("url"))
        .and_then(|u| u.as_str())
        .unwrap_or("")
        .to_string();
    if dl.is_empty() || !dl.starts_with("http") {
        return Err("音乐岛未返回直链".to_string());
    }
    let ext = super::ext_from_url(&dl);
    Ok(DirectUrl {
        url: dl,
        referer: format!("{}/", BASE),
        ext,
        quality: "exhigh".to_string(),
        preview: false,
    })
}

pub fn lyric(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}

pub fn avatar(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}
