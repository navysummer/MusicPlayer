//! MP3Juice 聚合音源：https://mp3juice.sc/
//! 搜索经 mp3juice.sc 的 api/v1/search，返回 YouTube 与 SoundCloud 混合结果；
//! 解析经 thetacloud 认证 / init / convert / redirect 流程获得直链。

use super::{DirectUrl, OnlineSong, fetch_json, fetch_text};
use base64::Engine;
use serde_json::Value;
use std::time::{SystemTime, UNIX_EPOCH};

const BASE: &str = "https://mp3juice.sc/";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";

fn jstr(v: &Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

/// 从首页取 apiKey（`var apiKey='...'`）。
fn fetch_api_key(a: &ureq::Agent) -> String {
    if let Ok(text) = fetch_text(a, BASE, &[("User-Agent", UA), ("Referer", BASE)]) {
        if let Some(pos) = text.find("var apiKey='") {
            let rest = &text[pos + "var apiKey='".len()..];
            if let Some(end) = rest.find('\'') {
                return rest[..end].to_string();
            }
        }
    }
    String::new()
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let want = limit.max(1);
    let api_key = fetch_api_key(a);
    if api_key.is_empty() {
        return Err("MP3Juice 获取 apiKey 失败".to_string());
    }
    let enc = base64::engine::general_purpose::STANDARD.encode(super::uri_encode(kw));
    let url = format!(
        "https://mp3juice.sc/api/v1/search?api_key={}&y=s&q={}&_={}",
        api_key,
        enc,
        now_ms()
    );
    let v = fetch_json(a, &url, &[("User-Agent", UA), ("Referer", BASE), ("Origin", BASE)])?;
    let mut out: Vec<OnlineSong> = Vec::new();
    let yt = v.get("yt").and_then(|x| x.as_array()).cloned().unwrap_or_default();
    let sc = v.get("sc").and_then(|x| x.as_array()).cloned().unwrap_or_default();
    // 交错 YouTube / SoundCloud
    let max = yt.len().max(sc.len());
    for i in 0..max {
        if out.len() >= want {
            break;
        }
        if let Some(item) = yt.get(i) {
            if out.len() < want {
                if let Some(s) = make_song(item, "youtube", &api_key) {
                    out.push(s);
                }
            }
        }
        if let Some(item) = sc.get(i) {
            if out.len() < want {
                if let Some(s) = make_song(item, "soundcloud", &api_key) {
                    out.push(s);
                }
            }
        }
    }
    Ok(out)
}

fn make_song(item: &Value, root: &str, api_key: &str) -> Option<OnlineSong> {
    let id = jstr(item, "id");
    let title = jstr(item, "title");
    if id.is_empty() || title.is_empty() {
        return None;
    }
    let mut s = OnlineSong::new("mp3juice", id.clone(), title);
    s.extra = serde_json::json!({
        "root_source": root,
        "api_key": api_key,
        "id_base64": jstr(item, "id_base64"),
        "title_base64": jstr(item, "title_base64"),
    });
    Some(s)
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let root = song.extra_str("root_source");
    let id = song.extra_str("id");
    if id.is_empty() {
        return Err("MP3Juice 缺少歌曲 id".to_string());
    }
    let mut api_key = song.extra_str("api_key");
    if api_key.is_empty() {
        api_key = fetch_api_key(a);
    }
    let url = if root == "soundcloud" {
        let idb = song.extra_str("id_base64");
        let tbk = song.extra_str("title_base64");
        if idb.is_empty() || tbk.is_empty() {
            return Err("MP3Juice SoundCloud 缺少编码信息".to_string());
        }
        format!("https://thetacloud.org/s/{}/{}/", idb, tbk)
    } else {
        // YouTube：auth -> init -> convert -> redirect -> downloadURL
        if api_key.is_empty() {
            return Err("MP3Juice 缺少 apiKey".to_string());
        }
        let auth_url = format!(
            "https://theta.thetacloud.org/api/v1/auth?api_key={}&_={}",
            api_key,
            now_ms()
        );
        let auth = fetch_json(a, &auth_url, &[("User-Agent", UA), ("Referer", BASE)])?;
        let key = jstr(&auth, "key");
        if key.is_empty() {
            return Err("MP3Juice thetacloud 认证失败".to_string());
        }
        let init_url = format!("https://theta.thetacloud.org/api/v1/init?_={}", now_ms());
        let init = fetch_json(
            a,
            &init_url,
            &[("User-Agent", UA), ("Referer", BASE), ("Authorization", &format!("Bearer {}", key))],
        )?;
        let convert_url = jstr(&init, "convertURL");
        if convert_url.is_empty() {
            return Err("MP3Juice thetacloud 初始化失败".to_string());
        }
        let secs = now_ms() / 1000;
        let conv_url = format!("{}&v={}&f=mp3&_={}", convert_url, id, secs);
        let conv = fetch_json(a, &conv_url, &[("User-Agent", UA), ("Referer", BASE)])?;
        let redirect_url = jstr(&conv, "redirectURL");
        if redirect_url.is_empty() {
            return Err("MP3Juice thetacloud 转换失败".to_string());
        }
        let redir = fetch_json(a, &redirect_url, &[("User-Agent", UA), ("Referer", BASE)])?;
        let dl = jstr(&redir, "downloadURL");
        if dl.is_empty() {
            return Err("MP3Juice thetacloud 重定向失败".to_string());
        }
        format!("{}&v={}&f=mp3&r=mp3juice.sc", dl, id)
    };
    let ext = super::ext_from_url(&url);
    Ok(DirectUrl {
        url,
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
