//! OpenGameArt 音源：https://opengameart.org/
//! 搜索走基础 /art-search?keys=...（advanced 搜索当前返回 0 结果），
//! 结果链接指向 /content/{slug}；播放地址在内容页的 /sites/default/files/ 音频文件中，
//! 按质量评分挑选最佳可播放文件。

use super::{DirectUrl, OnlineSong};
use regex::Regex;

const BASE: &str = "https://opengameart.org";
const UA: &str = "Mozilla/5.0 OGA-Music-Search/1.0";

// 可播放扩展名与其基础质量分
fn quality_score(ext: &str) -> i32 {
    match ext {
        "flac" => 100,
        "wav" | "aiff" | "aif" => 95,
        "opus" => 82,
        "ogg" | "oga" => 78,
        "m4a" => 74,
        "mp3" => 70,
        "mid" | "midi" => 25,
        _ => 0,
    }
}

// 从内容页 HTML 提取所有音频文件链接（绝对 URL），返回 (url, ext)
fn extract_audio_files(html: &str) -> Vec<(String, String)> {
    let exts = ["flac", "wav", "aiff", "aif", "opus", "ogg", "oga", "m4a", "mp3"];
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut idx = 0;
    while let Some(p) = html[idx..].find("/sites/default/files/") {
        let s = idx + p;
        let seg = &html[s..(s + 200).min(html.len())];
        if seg.contains("/styles/") {
            idx = s + 20;
            continue;
        }
        let low = seg.to_lowercase();
        let mut chosen: Option<(String, &str)> = None;
        for e in exts {
            let marker = format!(".{}", e);
            if low.contains(&marker) {
                // 截取到引号/尖括号/空白
                let u = seg.split(|c: char| c == '"' || c == '\'' || c == '>' || c.is_whitespace())
                    .next()
                    .unwrap_or("")
                    .to_string();
                chosen = Some((u, e));
                break;
            }
        }
        if let Some((u, e)) = chosen {
            if !u.is_empty() && seen.insert(u.clone()) {
                let url = if u.starts_with("http") {
                    u
                } else {
                    format!("{}{}", BASE, u)
                };
                out.push((url, e.to_string()));
            }
        }
        idx = s + 20;
    }
    out
}

// 挑最佳：优先真实文件（非 *.ogg.mp3 转码预览），按质量分排序
fn pick_best(files: &[(String, String)]) -> Option<(String, String)> {
    files
        .iter()
        .max_by_key(|(url, ext)| {
            let is_preview = url.to_lowercase().contains(".mp3.ogg") || url.to_lowercase().ends_with(".ogg.mp3");
            quality_score(ext) - if is_preview { 25 } else { 0 }
        })
        .cloned()
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let url = format!("{}/art-search?keys={}", BASE, super::uri_encode(kw));
    let html = super::fetch_text(a, &url, &[("User-Agent", UA)])?;

    let re = Regex::new(r#"href="(/content/[^"]+)"[^>]*>\s*([^<]{3,})"#).unwrap();
    let mut list = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for cap in re.captures_iter(&html) {
        let href = cap[1].to_string();
        let title = cap[2].trim().to_string();
        if href == "/content/faq" || href == "/content/" || title.is_empty() || !seen.insert(href.clone()) {
            continue;
        }
        if list.len() >= limit.max(1) {
            break;
        }
        let mut song = OnlineSong::new("opengameart", href.clone(), title);
        song.ext = "ogg".to_string();
        song.free = true;
        song.extra["page_url"] = serde_json::Value::String(format!("{}{}", BASE, href));
        list.push(song);
    }
    Ok(list)
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let page_url = song.extra_str("page_url");
    if page_url.is_empty() {
        return Err("opengameart 缺少内容页地址".to_string());
    }
    let html = super::fetch_text(a, &page_url, &[("User-Agent", UA)])?;
    let files = extract_audio_files(&html);
    let (url, ext) = pick_best(&files).ok_or("opengameart 内容页未找到音频文件")?;
    let quality = match ext.as_str() {
        "flac" | "wav" | "aiff" | "aif" => "lossless",
        _ => "high",
    };
    Ok(DirectUrl {
        url,
        referer: BASE.to_string(),
        ext,
        quality: quality.to_string(),
        preview: false,
    })
}

pub fn lyric(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}

pub fn avatar(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}
