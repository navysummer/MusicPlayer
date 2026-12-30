//! MyFreeMP3 音源：https://www.myfreemp3.com.cn/
//! 仅支持 netease（未配置夸克 cookie 时）。解析经 music.163.com 外链重定向。

use super::{DirectUrl, OnlineSong, post_form_json, redirect_url};
use serde_json::Value;

const BASE: &str = "https://www.myfreemp3.com.cn/";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36";

fn jstr(v: &Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn jstr_or(v: &Value, key: &str, fallback: &str) -> String {
    let s = jstr(v, key);
    if s.is_empty() {
        fallback.to_string()
    } else {
        s
    }
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let want = limit.max(1);
    let body = format!("type=netease&filter=name&page=1&input={}", super::uri_encode(kw));
    let headers: [(&str, &str); 6] = [
        ("User-Agent", UA),
        ("Origin", BASE),
        ("X-Requested-With", "XMLHttpRequest"),
        ("Accept", "application/json, text/javascript, */*; q=0.01"),
        ("Referer", BASE),
        ("Content-Type", "application/x-www-form-urlencoded; charset=UTF-8"),
    ];
    let v = post_form_json(a, BASE, &headers, &body)?;
    let list = v
        .get("data")
        .and_then(|d| d.get("list"))
        .and_then(|l| l.as_array())
        .cloned()
        .unwrap_or_default();
    let mut out = Vec::new();
    for item in list {
        if out.len() >= want {
            break;
        }
        let id = jstr(&item, "id");
        if id.is_empty() {
            continue;
        }
        let mut s = OnlineSong::new("myfreemp3", id.clone(), jstr_or(&item, "title", "未知"));
        s.artist = jstr_or(&item, "author", "");
        s.cover = jstr_or(&item, "pic", "");
        s.extra = serde_json::json!({ "id": id });
        out.push(s);
    }
    Ok(out)
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let id = song.extra_str("id");
    if id.is_empty() {
        return Err("MyFreeMP3 缺少歌曲 id".to_string());
    }
    let url = format!("http://music.163.com/song/media/outer/url?id={}.mp3", id);
    let headers: [(&str, &str); 2] = [("User-Agent", UA), ("Referer", "https://music.163.com/")];
    let final_url = redirect_url(a, &url, &headers).unwrap_or_else(|_| url.clone());
    let ext = super::ext_from_url(&final_url);
    Ok(DirectUrl {
        url: final_url,
        referer: "https://music.163.com/".to_string(),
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
