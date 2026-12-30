//! TuneHub 聚合音源：https://tunehub.sayqz.com/
//! 支持 netease（meting API）/ qq（官方接口）/ kuwo（官方接口）。
//! 解析：netease 走 meting url 重定向，qq/kuwo 走 tunehub 或备用 parse 接口。

use super::{DirectUrl, OnlineSong, fetch_json, post_json_value, redirect_url};
use serde_json::{json, Value};

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36";
const API_KEY: &str = "th_dd6c3fd1af25e9256f869b5839268bdca29ab70df9fe85f2";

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

/// netease：meting 搜索，返回 (id, name, artist, album, pic)。
fn search_netease(a: &ureq::Agent, kw: &str, want: usize) -> Vec<Value> {
    let url = format!(
        "https://api.qijieya.cn/meting/?server=netease&type=search&id={}",
        super::uri_encode(kw)
    );
    match fetch_json(a, &url, &[("User-Agent", UA)]) {
        Ok(v) => v
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .take(want)
            .collect(),
        Err(_) => Vec::new(),
    }
}

/// qq：官方搜索接口，返回 (id, name, artist, album, pic)。
fn search_qq(a: &ureq::Agent, kw: &str, want: usize) -> Vec<Value> {
    let payload = json!({
        "req_1": {
            "method": "DoSearchForQQMusicDesktop",
            "module": "music.search.SearchCgiService",
            "param": {"num_per_page": want, "page_num": 1, "query": kw, "search_type": "0"}
        }
    });
    let headers: [(&str, &str); 4] = [
        ("User-Agent", UA),
        ("Referer", "https://y.qq.com/"),
        ("Cookie", "uin="),
        ("Content-Type", "application/json"),
    ];
    match post_json_value(a, "https://u.y.qq.com/cgi-bin/musicu.fcg", &headers, &payload.to_string()) {
        Ok(v) => {
            let list = v
                .pointer("/req_1/data/body/song/list")
                .and_then(|x| x.as_array())
                .cloned()
                .unwrap_or_default();
            list.into_iter().take(want).collect()
        }
        Err(_) => Vec::new(),
    }
}

/// kuwo：官方搜索接口，返回 (id, name, artist, album, pic)。
fn search_kuwo(a: &ureq::Agent, kw: &str, want: usize) -> Vec<Value> {
    let url = format!(
        "http://search.kuwo.cn/r.s?client=kt&all={}&pn=0&rn={}&uid=794762570&ver=kwplayer_ar_9.2.2.1&vipver=1&show_copyright_off=1&newver=1&ft=music&cluster=0&strategy=2012&encoding=utf8&rformat=json&vermerge=1&mobi=1&issubtitle=1",
        super::uri_encode(kw),
        want
    );
    match fetch_json(a, &url, &[("User-Agent", UA)]) {
        Ok(v) => v
            .get("abslist")
            .and_then(|x| x.as_array())
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .take(want)
            .collect(),
        Err(_) => Vec::new(),
    }
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let want = limit.max(1);
    let mut out: Vec<OnlineSong> = Vec::new();
    // netease
    for item in search_netease(a, kw, want) {
        if out.len() >= want {
            break;
        }
        let id = jstr(&item, "id");
        if id.is_empty() {
            continue;
        }
        let mut s = OnlineSong::new("tunehub", id.clone(), jstr_or(&item, "name", "未知"));
        s.artist = jstr_or(&item, "artist", "");
        s.album = jstr_or(&item, "album", "");
        s.cover = jstr_or(&item, "pic", "");
        s.extra = json!({ "root_source": "netease", "id": id });
        out.push(s);
    }
    // qq
    for item in search_qq(a, kw, want) {
        if out.len() >= want {
            break;
        }
        let id = jstr(&item, "mid");
        if id.is_empty() {
            continue;
        }
        let mut s = OnlineSong::new("tunehub", id.clone(), jstr_or(&item, "name", "未知"));
        let artist: String = item
            .get("singer")
            .and_then(|x| x.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|s| s.get("name").and_then(|n| n.as_str()))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        s.artist = artist;
        s.album = item.pointer("/album/name").and_then(|x| x.as_str()).unwrap_or("").to_string();
        s.extra = json!({ "root_source": "qq", "id": id });
        out.push(s);
    }
    // kuwo
    for item in search_kuwo(a, kw, want) {
        if out.len() >= want {
            break;
        }
        let mut rid = jstr(&item, "MUSICRID");
        if rid.is_empty() {
            continue;
        }
        rid = rid.replace("MUSIC_", "");
        let mut s = OnlineSong::new("tunehub", rid.clone(), jstr_or(&item, "SONGNAME", "未知"));
        s.artist = jstr_or(&item, "ARTIST", "").replace('&', ", ");
        s.album = jstr_or(&item, "ALBUM", "");
        s.extra = json!({ "root_source": "kuwo", "id": rid });
        out.push(s);
    }
    Ok(out)
}

fn resolve_netease(a: &ureq::Agent, id: &str) -> Option<DirectUrl> {
    for br in ["400", "380", "320", "128"] {
        let url = format!(
            "https://api.qijieya.cn/meting/?server=netease&type=url&id={}&br={}",
            id, br
        );
        let headers: [(&str, &str); 2] = [("User-Agent", UA), ("Referer", "https://7tangdagui.github.io/")];
        if let Ok(final_url) = redirect_url(a, &url, &headers) {
            if super::probe_audio(&final_url, &[("User-Agent", UA)]) {
                let ext = super::ext_from_url(&final_url);
                return Some(DirectUrl {
                    url: final_url,
                    referer: "https://7tangdagui.github.io/".to_string(),
                    ext,
                    quality: format!("{}k", br),
                    preview: false,
                });
            }
        }
    }
    None
}

fn resolve_tunehub(a: &ureq::Agent, root: &str, id: &str) -> Option<DirectUrl> {
    for q in ["flac24bit", "flac", "320k", "128k"] {
        let body = json!({ "quality": q, "ids": id, "platform": root }).to_string();
        let mut url = String::new();
        // 主接口
        {
            let headers: [(&str, &str); 3] = [
                ("User-Agent", UA),
                ("X-API-Key", API_KEY),
                ("Content-Type", "application/json"),
            ];
            if let Ok(v) = post_json_value(a, "https://tunehub.sayqz.com/api/v1/parse?", &headers, &body) {
                url = v.pointer("/data/data/0/url").and_then(|x| x.as_str()).unwrap_or("").to_string();
            }
        }
        // 备用接口
        if !url.starts_with("http") {
            let headers: [(&str, &str); 4] = [
                ("User-Agent", UA),
                ("Origin", "https://7tangdagui.github.io"),
                ("Referer", "https://7tangdagui.github.io/"),
                ("Content-Type", "application/json"),
            ];
            if let Ok(v) = post_json_value(a, "https://api.yexin.de5.net/api/tunehub/parse?", &headers, &body) {
                url = v.pointer("/data/data/0/url").and_then(|x| x.as_str()).unwrap_or("").to_string();
            }
        }
        if !url.starts_with("http") {
            continue;
        }
        if super::probe_audio(&url, &[("User-Agent", UA)]) {
            let ext = super::ext_from_url(&url);
            return Some(DirectUrl {
                url,
                referer: "https://7tangdagui.github.io/".to_string(),
                ext,
                quality: q.to_string(),
                preview: false,
            });
        }
    }
    None
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let root = song.extra_str("root_source");
    let id = song.extra_str("id");
    if id.is_empty() {
        return Err("TuneHub 缺少歌曲 id".to_string());
    }
    let result = if root == "netease" {
        resolve_netease(a, &id)
    } else {
        resolve_tunehub(a, &root, &id)
    };
    result.ok_or_else(|| "TuneHub 未找到可用音频地址".to_string())
}

pub fn lyric(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}

pub fn avatar(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}
