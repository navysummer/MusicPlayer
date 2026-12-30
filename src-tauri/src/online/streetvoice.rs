//! StreetVoice（街声）音源：https://www.streetvoice.cn/
//!
//! 搜索：GET  https://www.streetvoice.cn/search/?page=1&q=<kw>&type=song&_pjax=%23pjax-container
//!       服务端渲染 HTML，解析每个 `data-id` 窗口提取 标题/歌手/封面。
//! 播放：POST https://www.streetvoice.cn/api/v5/song/<id>/hls/file/  → `{"file": "<m3u8>"}`
//!       返回的 m3u8 为公开 HLS（清单与分段均无需 Cookie/Referer，可在
//!       macOS WKWebView 的 `<audio>` 中直接播放）。因此 `resolve_url` 返回
//!       `referer = ""`，避免被 `online_song_url` 代理而破坏相对分段地址。
//!
//! 说明：该音源公开曲目可匿名搜索与播放；个别需登录/付费的曲目 HLS 接口会报错，
//!       由通用错误路径提示。

use super::{DirectUrl, OnlineSong};

const SEARCH: &str = "https://www.streetvoice.cn/search/";
const HLS_API: &str = "https://www.streetvoice.cn/api/v5/song/";

/// 查询串百分号编码（UTF-8 字节；保留 unreserved 字符）。
fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// 解码 HTML 文本中的常见实体（`&amp;` `&lt;` `&gt;` `&quot;` `&#39;` `&#xNN;`）。
fn html_unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        rest = &rest[pos..];
        let (ch, len) = if rest.starts_with("&amp;") {
            ('&', 5)
        } else if rest.starts_with("&lt;") {
            ('<', 4)
        } else if rest.starts_with("&gt;") {
            ('>', 4)
        } else if rest.starts_with("&quot;") {
            ('"', 6)
        } else if rest.starts_with("&#39;") || rest.starts_with("&apos;") {
            ('\'', if rest.starts_with("&#39;") { 5 } else { 6 })
        } else if rest.starts_with("&nbsp;") {
            (' ', 6)
        } else {
            ('&', 1)
        };
        out.push(ch);
        rest = &rest[len..];
    }
    out.push_str(rest);
    out
}

/// 从搜索结果 HTML 解析歌曲。每个候选以 `data-id="<id>"` 定位，取其到下一个
/// `data-id` 之间的窗口，提取 封面 img src / 标题 alt（否则 h4 文本）/ 歌手 h5 文本。
/// 过滤无标题的噪音项并按 id 去重。
fn parse_songs(html: &str, limit: usize) -> Vec<OnlineSong> {
    let re_id = regex::Regex::new(r#"data-id="(\d+)""#).unwrap();
    let re_img = regex::Regex::new(r#"<img src="([^"]+)""#).unwrap();
    let re_alt = regex::Regex::new(r#"alt="([^"]*)""#).unwrap();
    let re_h5 = regex::Regex::new(r#"<h5[^>]*>\s*<a[^>]*>\s*([^<]+?)\s*</a>"#).unwrap();
    let re_h4 = regex::Regex::new(r#"<h4[^>]*>\s*<a[^>]*>\s*([^<]+?)\s*</a>"#).unwrap();

    let ids: Vec<(usize, String)> = re_id
        .captures_iter(html)
        .filter_map(|c| {
            let m = c.get(0)?;
            let id = c.get(1)?.as_str().to_string();
            Some((m.start(), id))
        })
        .collect();

    let mut out: Vec<OnlineSong> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (idx, (pos, id)) in ids.iter().enumerate() {
        if out.len() >= limit.max(1) {
            break;
        }
        let end = ids.get(idx + 1).map(|(p, _)| *p).unwrap_or(html.len());
        let w = &html[*pos..end];

        let title = re_alt
            .captures(w)
            .and_then(|c| c.get(1).map(|m| html_unescape(m.as_str().trim())))
            .filter(|t| !t.is_empty())
            .or_else(|| {
                re_h4
                    .captures(w)
                    .and_then(|c| c.get(1).map(|m| html_unescape(m.as_str().trim())))
                    .filter(|t| !t.is_empty())
            });
        let title = match title {
            Some(t) => t,
            None => continue,
        };
        let artist = re_h5
            .captures(w)
            .and_then(|c| c.get(1).map(|m| html_unescape(m.as_str().trim()).to_string()))
            .unwrap_or_default();
        let cover = re_img
            .captures(w)
            .and_then(|c| c.get(1).map(|m| m.as_str().to_string()))
            .unwrap_or_default();

        if !seen.insert(id.clone()) {
            continue;
        }
        let mut song = OnlineSong::new("streetvoice", id.clone(), title);
        song.artist = artist;
        song.cover = cover;
        song.ext = "m3u8".to_string();
        song.free = true;
        out.push(song);
    }
    out
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let url = format!(
        "{}?page=1&q={}&type=song&_pjax=%23pjax-container",
        SEARCH,
        urlencode(kw)
    );
    let html = super::fetch_text(a, &url, &[("Accept", "text/html,application/xhtml+xml")])?;
    Ok(parse_songs(&html, limit))
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let id = song.id.trim();
    if id.is_empty() {
        return Err("streetvoice 缺少歌曲 ID".to_string());
    }
    let url = format!("{}{}/hls/file/", HLS_API, id);
    let resp = a
        .post(&url)
        .set("Accept", "application/json")
        .set("Referer", "https://www.streetvoice.cn/")
        .set("X-Requested-With", "XMLHttpRequest")
        .call()
        .map_err(|e| super::describe_err(e))?;
    let text = resp
        .into_string()
        .map_err(|e| format!("streetvoice 读取响应失败: {}", e))?;
    let json: serde_json::Value = serde_json::from_str(text.trim())
        .map_err(|e| format!("streetvoice 响应解析失败: {}", e))?;
    let file = json
        .get("file")
        .and_then(|f| f.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if file.is_empty() {
        // 可能为需要登录/付费的曲目，给出明确提示。
        let msg = json
            .get("message")
            .and_then(|m| m.as_str())
            .unwrap_or("未返回播放地址");
        return Err(format!("StreetVoice 无法播放该曲目（{}）", msg));
    }
    Ok(DirectUrl {
        url: file,
        referer: String::new(),
        ext: "m3u8".to_string(),
        quality: "high".to_string(),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_song_blocks() {
        // 复现真实搜索结果结构：一个曲目卡片（play button data-id + img alt + h5 歌手）。
        let html = r#"
        <li class="list-group-item work-item item_box">
          <button class="btn btn-play js-search" data-type="search" data-id="392966"></button>
          <a href="/zhaolei_zl/songs/392966/"><img src="https://static.streetvoice.cn/x.jpg?q=1" alt="成都" /></a>
          <div class="work-item-info">
            <h4 class="text-truncate"><a href="/zhaolei_zl/songs/392966/">成都</a></h4>
            <h5 class="text-truncate"><a href="/zhaolei_zl/">赵雷</a></h5>
          </div>
        </li>
        <li class="list-group-item work-item item_box">
          <button class="btn btn-play js-search" data-type="search" data-id="618463"></button>
          <a href="/x/songs/618463/"><img src="https://static.streetvoice.cn/y.jpg" alt="A &amp; B" /></a>
          <div class="work-item-info">
            <h5 class="text-truncate"><a href="/x/">DIZLIKE</a></h5>
          </div>
        </li>
        "#;
        let songs = parse_songs(html, 20);
        assert_eq!(songs.len(), 2);
        assert_eq!(songs[0].id, "392966");
        assert_eq!(songs[0].title, "成都");
        assert_eq!(songs[0].artist, "赵雷");
        assert!(songs[0].cover.starts_with("https://static.streetvoice.cn/"));
        assert_eq!(songs[1].id, "618463");
        assert_eq!(songs[1].title, "A & B");
        assert_eq!(songs[1].artist, "DIZLIKE");
    }

    #[test]
    fn dedups_by_id_and_filters_noise() {
        let html = r#"
        <li class="work-item"><button data-id="1"></button><img src="http://a/x.jpg" alt="T1" /><h5><a href="/u/">A1</a></h5></li>
        <li class="work-item"><button data-id="1"></button><img src="http://a/y.jpg" alt="T1" /><h5><a href="/u/">A1</a></h5></li>
        <li><button data-id="9"></button></li>
        <li class="work-item"><button data-id="2"></button><img src="http://a/z.jpg" alt="T2" /><h5><a href="/v/">A2</a></h5></li>
        "#;
        let songs = parse_songs(html, 20);
        assert_eq!(songs.len(), 2);
        assert_eq!(songs[0].id, "1");
        assert_eq!(songs[1].id, "2");
    }

    #[test]
    fn html_entities_decoded() {
        assert_eq!(html_unescape("A &amp; B &lt;x&gt; &#39;q&#39;"), "A & B <x> 'q'");
    }

    #[test]
    #[ignore]
    fn streetvoice_live_search_and_resolve() {
        let a = super::super::agent(10, 20);
        let songs = search(&a, "成都", 8).expect("search failed");
        assert!(!songs.is_empty(), "no songs returned");
        let first = &songs[0];
        assert!(!first.title.is_empty());
        let url = resolve_url(&a, first).expect("resolve failed");
        assert!(url.url.contains(".m3u8"), "expected hls url, got {}", url.url);
        assert!(url.referer.is_empty(), "must be direct-play (no referer/proxy)");
    }
}
