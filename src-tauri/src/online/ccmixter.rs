//! CCMixter 音源：https://ccmixter.org/
//! 公开 XSPF XML API，无需 Key。

use super::{DirectUrl, OnlineSong};
use quick_xml::events::Event;
use quick_xml::Reader;

const API: &str = "https://ccmixter.org/api/query";

struct Track {
    location: String,
    title: String,
    creator: String,
    album: String,
    duration: u64,
    image: String,
    identifier: String,
}

fn parse_xspf(xml: &str) -> Vec<Track> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();
    let mut tracks: Vec<Track> = Vec::new();
    let mut cur: Option<Track> = None;
    let mut text = String::new();
    let mut in_track = false;
    let mut tag_name = String::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                if name == "track" {
                    cur = Some(Track {
                        location: String::new(),
                        title: String::new(),
                        creator: String::new(),
                        album: String::new(),
                        duration: 0,
                        image: String::new(),
                        identifier: String::new(),
                    });
                    in_track = true;
                }
                if in_track {
                    tag_name = name;
                }
                text.clear();
            }
            Ok(Event::Text(ref e)) => {
                if in_track && !tag_name.is_empty() {
                    text.push_str(&e.unescape().unwrap_or_default());
                }
            }
            Ok(Event::End(ref e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                if in_track {
                    if let Some(t) = cur.as_mut() {
                        let v = text.trim().to_string();
                        match tag_name.as_str() {
                            "location" => t.location = v,
                            "title" => t.title = v,
                            "creator" => t.creator = v,
                            "album" => t.album = v,
                            "duration" => t.duration = v.parse().unwrap_or(0),
                            "image" => t.image = v,
                            "identifier" => t.identifier = v,
                            _ => {}
                        }
                    }
                    text.clear();
                    tag_name.clear();
                }
                if name == "track" {
                    if let Some(t) = cur.take() {
                        tracks.push(t);
                    }
                    in_track = false;
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    tracks
}

pub fn search(a: &ureq::Agent, kw: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let url = format!(
        "{}?f=xspf&t=search_uploads&search_type=any&search={}&limit={}&offset=0",
        API,
        super::uri_encode(kw),
        limit.max(1)
    );
    let body = super::fetch_text(a, &url, &[])?;
    let mut list = Vec::new();
    for t in parse_xspf(&body) {
        if !t.location.starts_with("http") {
            continue;
        }
        let id = if t.identifier.is_empty() {
            t.location.clone()
        } else {
            t.identifier.clone()
        };
        let mut song = OnlineSong::new("ccmixter", id, t.title.clone());
        song.artist = t.creator.clone();
        song.album = t.album.clone();
        // XSPF 时长为毫秒
        song.duration = t.duration / 1000;
        song.cover = t.image.clone();
        song.ext = super::ext_from_url(&t.location);
        song.free = true;
        song.extra["url"] = serde_json::Value::String(t.location);
        list.push(song);
        if list.len() >= limit.max(1) {
            break;
        }
    }
    Ok(list)
}

pub fn resolve_url(_a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let url = song.extra_str("url");
    if url.is_empty() {
        return Err("CCMixter 未提供播放地址".to_string());
    }
    let mut ext = song.ext.clone();
    if ext.is_empty() {
        ext = super::ext_from_url(&url);
    }
    Ok(DirectUrl {
        url,
        referer: "https://ccmixter.org/".to_string(),
        ext,
        quality: "stream".to_string(),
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
