//! 歌曲宝音源：https://www.gequbao.com/
//! 未配置夸克 Cookie 时走网页直链路径（/member/common-play-url）。

use super::{DirectUrl, OnlineSong, div_inner_all, extract_appdata, fetch_text, post_form_json, strip_tags_html};

const BASE: &str = "https://www.gequbao.com";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36";

fn app_str(v: &serde_json::Value, key: &str) -> String {
    v.get(key)
        .and_then(|x| x.as_str())
        .map(|s| s.to_string())
        .unwrap_or_default()
}

fn inner_by_class(frag: &str, class: &str) -> String {
    let re = regex::Regex::new(&format!(
        r#"(?is)<[a-z]+\b[^>]*class=["'][^"']*\b{}\b[^"']*["'][^>]*>(.*?)</[a-z]+>"#,
        regex::escape(class)
    ))
    .unwrap();
    re.captures(frag)
        .map(|c| strip_tags_html(&c[1]))
        .unwrap_or_default()
}

fn search_rows(html: &str) -> Vec<String> {
    let mut rows: Vec<String> = Vec::new();
    for card in div_inner_all(html, "card") {
        if card.contains("搜索结果") {
            rows = div_inner_all(&card, "row");
            break;
        }
    }
    rows
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let want = limit.max(1);
    let url = format!("{}/s/{}", BASE, super::uri_encode(kw));
    let html = fetch_text(a, &url, &[("User-Agent", UA)])?;
    let rows = search_rows(&html);
    let anchor_re =
        regex::Regex::new(r#"(?is)<a\b[^>]*href=["'][^"']*/music/\d+[^"']*["'][^>]*>(.*?)</a>"#)
            .unwrap();
    let mut out = Vec::new();
    for row in rows {
        if out.len() >= want {
            break;
        }
        let Some(caps) = anchor_re.captures(&row) else {
            continue;
        };
        let frag = caps[0].to_string();
        let href = super::attr_value(&frag, "href");
        let id = super::path_id(&href, "music");
        if id.is_empty() {
            continue;
        }
        let title_attr = super::attr_value(&frag, "title");
        let mut title = inner_by_class(&row, "text-primary");
        if title.is_empty() {
            title = title_attr;
        }
        let artist = inner_by_class(&row, "text-jade");
        let mut s = OnlineSong::new("gequbao", id.clone(), title);
        s.artist = artist;
        s.extra = serde_json::json!({ "music_id": id });
        out.push(s);
    }
    Ok(out)
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let music_id = song.extra_str("music_id");
    if music_id.is_empty() {
        return Err("歌曲宝缺少歌曲 id".to_string());
    }
    let page = fetch_text(
        a,
        &format!("{}/music/{}", BASE, music_id),
        &[("User-Agent", UA)],
    )?;
    let app = extract_appdata(&page).ok_or_else(|| "歌曲宝页面解析失败".to_string())?;
    let play_id = app_str(&app, "play_id");
    if play_id.is_empty() {
        return Err("歌曲宝缺少播放 id".to_string());
    }
    let body = format!("id={}&purpose=play", play_id);
    let referer = format!("{}/music/{}", BASE, music_id);
    let headers: [(&str, &str); 3] = [
        ("User-Agent", UA),
        ("Referer", &referer),
        ("Content-Type", "application/x-www-form-urlencoded; charset=UTF-8"),
    ];
    let v = post_form_json(a, &format!("{}/member/common-play-url", BASE), &headers, &body)?;
    let dl = v
        .get("data")
        .and_then(|d| d.get("url"))
        .and_then(|u| u.as_str())
        .unwrap_or("")
        .to_string();
    if dl.is_empty() || !dl.starts_with("http") {
        return Err("歌曲宝未返回直链".to_string());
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
