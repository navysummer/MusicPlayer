//! 音乐库音源：http://yinyueku.cn/
//! 纯 JSON POST API：search（types=search）与 url（types=url）。

use super::{DirectUrl, OnlineSong, post_form_json};
use serde_json::Value;

const BASE: &str = "http://yinyueku.cn/api.php?";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/151.0.0.0 Safari/537.36";

fn jstr(v: &Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn headers() -> [(&'static str, &'static str); 6] {
    [
        ("User-Agent", UA),
        ("Referer", BASE),
        ("Origin", "http://yinyueku.cn"),
        ("X-Requested-With", "XMLHttpRequest"),
        ("Accept", "application/json, text/javascript, */*; q=0.01"),
        ("Content-Type", "application/x-www-form-urlencoded; charset=UTF-8"),
    ]
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let want = limit.max(1);
    let body = format!(
        "types=search&count={}&pages=1&name={}",
        want,
        super::uri_encode(kw)
    );
    let v = post_form_json(a, BASE, &headers(), &body)?;
    let list = v.as_array().cloned().unwrap_or_default();
    let mut out = Vec::new();
    for item in list {
        if out.len() >= want {
            break;
        }
        let id = jstr(&item, "id");
        let source = jstr(&item, "source");
        let sign = jstr(&item, "sign");
        if id.is_empty() || source.is_empty() || sign.is_empty() {
            continue;
        }
        let mut s = OnlineSong::new("yinyueku", id.clone(), jstr(&item, "name"));
        s.artist = jstr(&item, "artist");
        s.album = jstr(&item, "album");
        s.extra = serde_json::json!({
            "id": id,
            "source": source,
            "sign": sign,
            "pic_id": jstr(&item, "pic_id"),
            "lyric_id": jstr(&item, "lyric_id"),
        });
        out.push(s);
    }
    Ok(out)
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let id = song.extra_str("id");
    let source = song.extra_str("source");
    let sign = song.extra_str("sign");
    if id.is_empty() || source.is_empty() || sign.is_empty() {
        return Err("音乐库缺少歌曲参数".to_string());
    }
    let body = format!("types=url&id={}&source={}&sign={}", id, source, sign);
    let v = post_form_json(a, BASE, &headers(), &body)?;
    let dl = jstr(&v, "url");
    if dl.is_empty() || !dl.starts_with("http") {
        return Err("音乐库未返回直链".to_string());
    }
    let ext = super::ext_from_url(&dl);
    Ok(DirectUrl {
        url: dl,
        referer: "http://yinyueku.cn/".to_string(),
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
