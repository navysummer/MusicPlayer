//! 乐多多音源：https://music.leedodo.com/
//! 纯网页直链路径：/req/mp3/{song_id}/。

use super::{DirectUrl, OnlineSong, fetch_text, strip_tags_html};

const BASE: &str = "https://music.leedodo.com";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/154.0.0.0 Safari/537.36";

fn article_items(html: &str) -> Vec<String> {
    let re = regex::Regex::new(r#"(?is)<article\b[^>]*class=["'][^"']*\bw-grid-item\b[^"']*["'][^>]*>(.*?)</article>"#).unwrap();
    re.captures_iter(html).map(|c| c[1].to_string()).collect()
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let want = limit.max(1);
    let url = format!("{}/?s={}&post_type=post", BASE, super::uri_encode(kw));
    let html = fetch_text(a, &url, &[("User-Agent", UA)])?;
    let mut out = Vec::new();
    for item in article_items(&html) {
        if out.len() >= want {
            break;
        }
        let Some((href, title)) = super::first_anchor_by_href(&item, r"/song/\d+") else {
            continue;
        };
        let song_id = super::path_id(&href, "song");
        if song_id.is_empty() || title.is_empty() {
            continue;
        }
        let mut s = OnlineSong::new("leedodo", song_id.clone(), title);
        let author_re = regex::Regex::new(r#"(?is)<[^>]*class=["'][^"']*\bpost_artist\b[^"']*["'][^>]*>\s*<a\b[^>]*>(.*?)</a>"#).unwrap();
        if let Some(c) = author_re.captures(&item) {
            s.artist = strip_tags_html(&c[1]);
        }
        s.extra = serde_json::json!({ "song_id": song_id, "song_url": super::urljoin(BASE, &href) });
        out.push(s);
    }
    Ok(out)
}

pub fn resolve_url(_a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let song_id = song.extra_str("song_id");
    if song_id.is_empty() {
        return Err("乐多多缺少歌曲 id".to_string());
    }
    let dl = format!("{}/req/mp3/{}/", BASE, song_id);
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
