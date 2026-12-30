//! LRTS（懒人听书）音源：https://www.lrts.me/
//! 搜索返回专辑/书籍（容器），这里将其扁平化为单集（episode）以便直接播放。
//! 每集播放地址由 `/ajax/getPlayPath`（或 getListenPath）解析。

use super::{DirectUrl, OnlineSong, fetch_json};
use serde_json::Value;

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/145.0.0.0 Safari/537.36";

fn jstr(v: &Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn dur_of(v: &Value) -> u64 {
    v.get("length")
        .and_then(|x| x.as_f64())
        .or_else(|| v.get("length").and_then(|x| x.as_i64()).map(|x| x as f64))
        .unwrap_or(0.0) as u64
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let url = format!(
        "https://m.lrts.me/ajax/search?keyWord={}&pageSize=40&pageNum=1&searchOption=1",
        super::uri_encode(kw)
    );
    let v = fetch_json(
        a,
        &url,
        &[("User-Agent", UA), ("Referer", "https://m.lrts.me/")],
    )?;
    let mut out: Vec<OnlineSong> = Vec::new();
    let want = limit.max(1);

    let albums = v
        .get("data")
        .and_then(|d| d.get("albumResult"))
        .and_then(|d| d.get("list"))
        .and_then(|d| d.as_array())
        .cloned()
        .unwrap_or_default();
    let books = v
        .get("data")
        .and_then(|d| d.get("bookResult"))
        .and_then(|d| d.get("list"))
        .and_then(|d| d.as_array())
        .cloned()
        .unwrap_or_default();

    // 先专辑后书籍，各展开有限个容器，避免搜索过慢
    for container in albums.iter().chain(books.iter()) {
        if out.len() >= want {
            break;
        }
        let cid = jstr(container, "id");
        if cid.is_empty() {
            continue;
        }
        let (entity_type, tracks) = if container.get("audioId").is_some() || container.get("nickName").is_some() || container.get("album_info").is_some() {
            // album
            let u = format!("https://m.lrts.me/ajax/getAlbumAudios?ablumnId={}&sortType=0", cid);
            let arr = fetch_json(a, &u, &[("User-Agent", UA)])
                .ok()
                .and_then(|x| x.get("list").and_then(|l| l.as_array()).cloned())
                .unwrap_or_default();
            ("2", arr)
        } else {
            let u = format!("https://m.lrts.me/ajax/getBookMenu?bookId={}&pageNum=1&pageSize=50&sortType=0", cid);
            let arr = fetch_json(a, &u, &[("User-Agent", UA)])
                .ok()
                .and_then(|x| x.get("list").and_then(|l| l.as_array()).cloned())
                .unwrap_or_default();
            ("3", arr)
        };
        let container_name = jstr(container, "name");
        let artist = if entity_type == "2" {
            jstr(container, "nickName")
        } else {
            jstr(container, "announcer")
        };
        let cover = jstr(container, "cover");
        for (idx, track) in tracks.iter().enumerate() {
            if out.len() >= want {
                break;
            }
            let ep_id = if entity_type == "2" {
                jstr(track, "audioId")
            } else {
                jstr(track, "id")
            };
            if ep_id.is_empty() {
                continue;
            }
            let name = jstr(track, "name");
            let mut s = OnlineSong::new("lrts", format!("{}_{}", cid, ep_id), name);
            s.artist = artist.clone();
            s.album = container_name.clone();
            s.cover = cover.clone();
            s.duration = dur_of(track);
            s.extra = serde_json::json!({
                "entity_id": cid,
                "entity_type": entity_type,
                "episode_id": ep_id,
                "section_idx": idx + 1,
            });
            out.push(s);
        }
    }
    Ok(out)
}

fn play_path(a: &ureq::Agent, song: &OnlineSong, listen: bool) -> Option<String> {
    let entity_id = song.extra_str("entity_id");
    let entity_type = song.extra_str("entity_type");
    let ep_id = song.extra_str("episode_id");
    let section = song.extra_str("section_idx");
    if entity_id.is_empty() || entity_type.is_empty() || ep_id.is_empty() {
        return None;
    }
    let url = if listen {
        format!(
            "https://m.lrts.me/ajax/getListenPath?entityId={}&entityType={}&opType=1&sections=[{}]&type=0&id={}&section={}",
            entity_id, entity_type, section, ep_id, section
        )
    } else if entity_type == "2" {
        format!(
            "https://m.lrts.me/ajax/getPlayPath?entityId={}&entityType=2&opType=1&sections=[{}]&type=0",
            entity_id, ep_id
        )
    } else {
        format!(
            "https://m.lrts.me/ajax/getPlayPath?entityId={}&entityType=3&opType=1&sections=[{}]&type=0&id={}&section={}",
            entity_id, section, ep_id, section
        )
    };
    let v = fetch_json(a, &url, &[("User-Agent", UA)]).ok()?;
    // getPlayPath 返回 list[0].path
    if let Some(p) = v.get("list").and_then(|l| l.as_array()).and_then(|arr| arr.first()) {
        let s = jstr(p, "path");
        if s.starts_with("http") {
            return Some(s);
        }
    }
    // getListenPath 返回 data.path
    let s = v
        .get("data")
        .and_then(|d| d.get("path"))
        .and_then(|x| x.as_str())
        .unwrap_or("");
    if s.starts_with("http") {
        Some(s.to_string())
    } else {
        None
    }
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let url = play_path(a, song, false).or_else(|| play_path(a, song, true))
        .ok_or_else(|| "懒人听书未获取到播放地址".to_string())?;
    let ext = super::ext_from_url(&url);
    Ok(DirectUrl {
        url,
        referer: "https://m.lrts.me/".to_string(),
        ext,
        quality: "play".to_string(),
        preview: false,
    })
}

pub fn lyric(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}

pub fn avatar(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}
