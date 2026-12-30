//! 下歌吧音源：https://xiageba.liumingye.cn/
//! 搜索可用（JSON API），下载依赖夸克网盘解析，当前未内置夸克 Cookie，
//! 因此 resolve_url 返回明确提示。

use super::{DirectUrl, OnlineSong, fetch_json};

const BASE: &str = "https://xiageba.liumingye.cn";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/150.0.0.0 Safari/537.36";

fn jstr(v: &serde_json::Value, key: &str) -> String {
    v.get(key)
        .and_then(|x| x.as_str())
        .map(|s| s.to_string())
        .unwrap_or_default()
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let want = limit.max(1);
    let url = format!("{}/api/music/search?q={}&page=1&pageSize=20", BASE, super::uri_encode(kw));
    let v = fetch_json(a, &url, &[("User-Agent", UA)])?;
    let list = v.get("data").and_then(|d| d.as_array()).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for item in list {
        if out.len() >= want {
            break;
        }
        let id = jstr(&item, "id");
        if id.is_empty() {
            continue;
        }
        let mut s = OnlineSong::new("xiageba", id.clone(), jstr(&item, "title"));
        s.artist = jstr(&item, "artist");
        s.album = jstr(&item, "album");
        s.cover = jstr(&item, "cover");
        s.extra = serde_json::json!({ "song_id": id });
        out.push(s);
    }
    Ok(out)
}

pub fn resolve_url(_a: &ureq::Agent, _song: &OnlineSong) -> Result<DirectUrl, String> {
    Err("下歌吧的下载依赖夸克网盘解析，当前未配置夸克 Cookie，无法解析直链".to_string())
}

pub fn lyric(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}

pub fn avatar(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}
