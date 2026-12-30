//! 小蜜蜂音源：https://www.xmfwav.com/
//! 纯网页直链路径：歌曲页脚本里的 url。

use super::{DirectUrl, OnlineSong, fetch_text, strip_tags_html};

const BASE: &str = "https://www.xmfwav.com";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/151.0.0.0 Safari/537.36";

fn song_items(html: &str) -> Vec<String> {
    let re = regex::Regex::new(r#"(?is)<a\b[^>]*class=["'][^"']*\bsrcsong-item\b[^"']*["'][^>]*>(.*?)</a>"#).unwrap();
    re.captures_iter(html).map(|c| c[0].to_string()).collect()
}

fn js_value(js: &str, name: &str) -> String {
    let pattern = format!(r#"(?is)\b{}\s*:\s*(['"])(.*?)\1"#, regex::escape(name));
    if let Ok(re) = regex::Regex::new(&pattern) {
        if let Some(caps) = re.captures(js) {
            return caps[2].to_string().replace("\\/", "/");
        }
    }
    String::new()
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let want = limit.max(1);
    let url = format!(
        "{}/allsrc/{}?kwd={}&page=1",
        BASE,
        super::uri_encode(kw),
        super::uri_encode(kw)
    );
    let html = fetch_text(a, &url, &[("User-Agent", UA)])?;
    let mut out = Vec::new();
    for item in song_items(&html) {
        if out.len() >= want {
            break;
        }
        let href = super::attr_value(&item, "href");
        let id = super::path_id(&href, "song");
        if id.is_empty() {
            continue;
        }
        let name_re = regex::Regex::new(r#"(?is)<span[^>]*class=["'][^"']*\bsrcsong-name\b[^"']*["'][^>]*>(.*?)</span>"#).unwrap();
        let singer_re = regex::Regex::new(r#"(?is)<span[^>]*class=["'][^"']*\bsrcsinger-name\b[^"']*["'][^>]*>(.*?)</span>"#).unwrap();
        let title = name_re
            .captures(&item)
            .map(|c| strip_tags_html(&c[1]))
            .unwrap_or_default();
        let singer = singer_re
            .captures(&item)
            .map(|c| strip_tags_html(&c[1]))
            .unwrap_or_default();
        if title.is_empty() {
            continue;
        }
        let mut s = OnlineSong::new("xmfwav", id.clone(), title);
        s.artist = singer;
        s.extra = serde_json::json!({ "song_id": id });
        out.push(s);
    }
    Ok(out)
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let id = song.extra_str("song_id");
    if id.is_empty() {
        return Err("小蜜蜂缺少歌曲 id".to_string());
    }
    let page = fetch_text(a, &format!("{}/song/{}", BASE, id), &[("User-Agent", UA)])?;
    let url = js_value(&page, "url");
    if url.is_empty() {
        return Err("小蜜蜂未返回直链".to_string());
    }
    let dl = super::urljoin(BASE, &url);
    let ext = super::ext_from_url(&dl);
    Ok(DirectUrl {
        url: dl,
        referer: format!("{}/", BASE),
        ext,
        quality: "mp3".to_string(),
        preview: false,
    })
}

pub fn lyric(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}

pub fn avatar(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}
