//! 歌海音源：https://www.gequhai.com/
//! 未配置夸克 Cookie 时走网页直链路径（/api/music）。

use super::{DirectUrl, OnlineSong, fetch_text, post_form_json, table_inner, table_rows, td_cells};

const BASE: &str = "https://www.gequhai.com";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36";

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let want = limit.max(1);
    let url = format!("{}/s/{}", BASE, super::uri_encode(kw));
    let html = fetch_text(a, &url, &[("User-Agent", UA)])?;
    let inner = table_inner(&html, "myTables");
    let mut out = Vec::new();
    for row in table_rows(&inner) {
        if out.len() >= want {
            break;
        }
        let Some((href, title)) = super::first_anchor_by_href(&row, r"/play/(\d+)") else {
            continue;
        };
        let play_id = super::path_id(&href, "play");
        if play_id.is_empty() {
            continue;
        }
        let cells = td_cells(&row);
        let singer = cells.get(2).map(|c| super::strip_tags_html(c)).unwrap_or_default();
        let mut s = OnlineSong::new("gequhai", play_id.clone(), title);
        s.artist = singer;
        s.extra = serde_json::json!({ "play_id": play_id });
        out.push(s);
    }
    Ok(out)
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let play_id = song.extra_str("play_id");
    if play_id.is_empty() {
        return Err("歌海缺少歌曲 id".to_string());
    }
    // Fetch the play page to learn the mp3_type used by /api/music.
    let page = fetch_text(a, &format!("{}/play/{}", BASE, play_id), &[("User-Agent", UA)])?;
    let vars = super::extract_window_vars(&page);
    let mp3_type = vars
        .get("mp3_type")
        .and_then(|v| v.as_i64())
        .map(|n| n.to_string())
        .unwrap_or_else(|| "0".to_string());
    let body = format!("id={}&type={}", play_id, mp3_type);
    let headers: [(&str, &str); 5] = [
        ("User-Agent", UA),
        ("Referer", &format!("{}/play/{}", BASE, play_id)),
        ("Origin", BASE),
        ("X-Requested-With", "Http"),
        ("Content-Type", "application/x-www-form-urlencoded; charset=UTF-8"),
    ];
    let v = post_form_json(a, &format!("{}/api/music", BASE), &headers, &body)?;
    let dl = v
        .get("data")
        .and_then(|d| d.get("url"))
        .and_then(|u| u.as_str())
        .unwrap_or("")
        .to_string();
    if dl.is_empty() || !dl.starts_with("http") {
        return Err("歌海未返回直链".to_string());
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

pub fn lyric(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}

pub fn avatar(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}
