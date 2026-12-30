//! 觅兔音乐音源：https://www.qqmp3.vip/
//! 未配置夸克 Cookie 时走网页直链路径（api.qqmp3.vip/api/kw.php）。

use super::{DirectUrl, OnlineSong, fetch_json};
use serde_json::Value;

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36";

fn jstr(v: &Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let want = limit.max(1);
    let url = format!(
        "https://api.qqmp3.vip/api/songs.php?keyword={}&type=search",
        super::uri_encode(kw)
    );
    let headers: [(&str, &str); 3] = [
        ("User-Agent", UA),
        ("Referer", "https://www.qqmp3.vip/"),
        ("Origin", "https://www.qqmp3.vip"),
    ];
    let v = fetch_json(a, &url, &headers)?;
    let list = v.get("data").and_then(|d| d.as_array()).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for item in list {
        if out.len() >= want {
            break;
        }
        let rid = jstr(&item, "rid");
        if rid.is_empty() {
            continue;
        }
        let mut s = OnlineSong::new("mitu", rid.clone(), jstr(&item, "name"));
        s.artist = jstr(&item, "artist");
        s.cover = jstr(&item, "pic");
        s.extra = serde_json::json!({ "rid": rid });
        out.push(s);
    }
    Ok(out)
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let rid = song.extra_str("rid");
    if rid.is_empty() {
        return Err("觅兔音乐缺少歌曲 rid".to_string());
    }
    let url = format!(
        "https://api.qqmp3.vip/api/kw.php?rid={}&type=json&level=exhigh&lrc=true",
        rid
    );
    let headers: [(&str, &str); 2] = [("User-Agent", UA), ("Referer", "https://www.qqmp3.vip/")];
    let v = fetch_json(a, &url, &headers)?;
    let dl = v
        .get("data")
        .and_then(|d| d.get("url"))
        .and_then(|u| u.as_str())
        .unwrap_or("")
        .to_string();
    if dl.is_empty() || !dl.starts_with("http") {
        return Err("觅兔音乐未返回直链".to_string());
    }
    let ext = super::ext_from_url(&dl);
    Ok(DirectUrl {
        url: dl,
        referer: "https://www.qqmp3.vip/".to_string(),
        ext,
        quality: "exhigh".to_string(),
        preview: false,
    })
}

pub fn lyric(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}

pub fn avatar(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}
