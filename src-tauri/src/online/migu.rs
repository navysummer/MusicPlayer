use super::*;
use serde_json::Value;

const KEY: &[u8] = b"Jk8qzuePiJ1qE3mDYhLQ3T73DtDoAhLP";
const REF: &str = "https://h5.nf.migu.cn/";

fn decrypt(raw: &[u8]) -> Vec<u8> {
    if raw.len() > 4 && raw[0] == 0xAB && raw[1] == 0xCD && raw[2] == 0x01 {
        let seed = raw[3] as i32;
        let mut out = Vec::with_capacity(raw.len() - 4);
        for (i, b) in raw[4..].iter().enumerate() {
            let k = KEY[i % KEY.len()] as i32;
            out.push(((*b as i32 + seed - k) & 0xFF) as u8);
        }
        out
    } else {
        raw.to_vec()
    }
}

fn migu_text(a: &ureq::Agent, url: &str) -> Result<String, String> {
    let raw = fetch_bytes(
        a,
        url,
        &[
            ("Referer", REF),
            ("Origin", REF),
            ("ua", "Android_migu"),
            ("version", "6.8.8"),
            ("channel", "014021I"),
            ("Accept", "application/json, text/plain, */*"),
        ],
    )?;
    Ok(String::from_utf8_lossy(&decrypt(&raw)).into_owned())
}

fn migu_json(a: &ureq::Agent, url: &str) -> Result<Value, String> {
    let text = migu_text(a, url)?;
    serde_json::from_str(text.trim()).map_err(|e| format!("咪咕响应解析失败: {}", e))
}

fn artists_of(v: &Value) -> (String, String) {
    let mut names = Vec::new();
    let mut id = String::new();
    if let Some(arr) = v.get("singers").and_then(|x| x.as_array()) {
        for s in arr {
            if let Some(n) = s.get("name").and_then(|x| x.as_str()) {
                names.push(n.to_string());
            }
            if id.is_empty() {
                if let Some(i) = s.get("id") {
                    id = match i {
                        Value::String(s) => s.clone(),
                        Value::Number(n) => n.to_string(),
                        _ => String::new(),
                    };
                }
            }
        }
    }
    (names.join("/"), id)
}

fn pick_cover(v: &Value) -> String {
    let mut fallback = String::new();
    if let Some(arr) = v.get("imgItems").and_then(|x| x.as_array()) {
        for it in arr {
            let kind = it.get("imgSizeType").and_then(|x| x.as_str()).unwrap_or("");
            let img = it.get("img").and_then(|x| x.as_str()).unwrap_or("");
            if img.is_empty() {
                continue;
            }
            if kind == "03" {
                return https(img);
            }
            if fallback.is_empty() {
                fallback = https(img);
            }
        }
    }
    fallback
}

fn format_list(v: &Value) -> Vec<Value> {
    let arr = v
        .get("newRateFormats")
        .and_then(|x| x.as_array())
        .filter(|a| !a.is_empty())
        .or_else(|| v.get("rateFormats").and_then(|x| x.as_array()));
    match arr {
        Some(list) => list
            .iter()
            .map(|f| {
                serde_json::json!({
                    "rt": f.get("resourceType").and_then(|x| x.as_str()).unwrap_or(""),
                    "ft": f.get("formatType").and_then(|x| x.as_str()).unwrap_or(""),
                    "file": f.get("fileType").and_then(|x| x.as_str()).or_else(|| f.get("androidFileType").and_then(|x| x.as_str())).unwrap_or("mp3"),
                })
            })
            .collect(),
        None => Vec::new(),
    }
}

fn song_from(v: &Value) -> OnlineSong {
    let cid = v.get("contentId").and_then(|x| x.as_str()).unwrap_or("");
    let mut s = OnlineSong::new("migu", cid, v.get("name").and_then(|x| x.as_str()).unwrap_or(""));
    let (artist, artist_id) = artists_of(v);
    s.artist = artist;
    s.artist_id = artist_id;
    s.album = v
        .pointer("/albums/0/name")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    s.cover = pick_cover(v);
    s.duration = v
        .get("duration")
        .and_then(|x| x.as_str().and_then(|s| s.parse::<u64>().ok()).or_else(|| x.as_u64()))
        .unwrap_or(0);
    let formats = format_list(v);
    let mv_id = v
        .pointer("/mvList/0/id")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    if !mv_id.is_empty() {
        s.mv_id = mv_id;
        s.mv_source = "migu".to_string();
    }
    let ext = formats
        .iter()
        .rev()
        .find_map(|f| f.get("file").and_then(|x| x.as_str()))
        .map(normalize_codec_ext)
        .unwrap_or_else(|| "mp3".to_string());
    s.ext = ext;
    s.free = true;
    s.extra = serde_json::json!({
        "copyrightId": v.get("copyrightId").and_then(|x| x.as_str()).unwrap_or(""),
        "lyricUrl": v.get("lyricUrl").and_then(|x| x.as_str()).unwrap_or(""),
        "formats": formats,
    });
    s
}

pub fn search(a: &ureq::Agent, keyword: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let sw = r#"{"song":1,"album":0,"singer":0,"tagSong":1,"mvSong":0,"bestShow":1}"#;
    let url = format!(
        "https://c.musicapp.migu.cn/v1.0/content/search_all.do?text={}&pageNo=1&pageSize={}&isCopyright=1&sort=1&searchSwitch={}",
        uri_encode(keyword),
        limit,
        uri_encode(sw)
    );
    let v = migu_json(a, &url).map_err(|e| format!("咪咕搜索失败: {}", e))?;
    let arr = v
        .pointer("/songResultData/result")
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default();
    Ok(arr.iter().map(song_from).collect())
}

fn try_listen_url(
    a: &ureq::Agent,
    content_id: &str,
    copyright_id: &str,
    resource_type: &str,
    tone_flag: &str,
) -> Option<String> {
    let url = format!(
        "https://c.musicapp.migu.cn/strategy/listen-url/h5/v2.4?contentId={}&copyrightId={}&resourceType={}&netType=01&toneFlag={}&scene=&lowerQualityContentId={}",
        uri_encode(content_id),
        uri_encode(copyright_id),
        uri_encode(resource_type),
        uri_encode(tone_flag),
        uri_encode(content_id)
    );
    let raw = fetch_bytes(
        a,
        &url,
        &[
            ("Referer", REF),
            ("Origin", REF),
            ("ua", "Android_migu"),
            ("version", "6.8.8"),
            ("channel", "014021I"),
            ("Content-Type", "application/json;charset=UTF-8"),
            ("birth", "h5page"),
            ("signature", "1"),
        ],
    )
    .ok()?;
    let text = String::from_utf8_lossy(&decrypt(&raw)).into_owned();
    let v: Value = serde_json::from_str(text.trim()).ok()?;
    let u = v.pointer("/data/url").and_then(|x| x.as_str()).unwrap_or("");
    if u.starts_with("http") {
        Some(u.to_string())
    } else {
        None
    }
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let content_id = song.id.as_str();
    let copyright_id = song.extra_str("copyrightId");
    if content_id.is_empty() {
        return Err("缺少咪咕歌曲 ID".to_string());
    }

    let mut candidates: Vec<(String, String)> = Vec::new();
    if let Some(arr) = song.extra.get("formats").and_then(|x| x.as_array()) {
        for f in arr {
            let rt = f.get("rt").and_then(|x| x.as_str()).unwrap_or("");
            let ft = f.get("ft").and_then(|x| x.as_str()).unwrap_or("");
            if !rt.is_empty() && !ft.is_empty() && ft != "LQ" {
                candidates.push((rt.to_string(), ft.to_string()));
            }
        }
    }
    // Preferred order, deduplicated
    let mut ordered: Vec<(String, String)> = Vec::new();
    for ft in ["ZQ", "SQ", "HQ", "PQ"] {
        for (rt, f) in &candidates {
            if f == ft {
                let pair = (rt.clone(), f.clone());
                if !ordered.contains(&pair) {
                    ordered.push(pair);
                }
            }
        }
    }
    if ordered.is_empty() {
        ordered = vec![
            ("2".to_string(), "PQ".to_string()),
            ("2".to_string(), "HQ".to_string()),
            ("E".to_string(), "SQ".to_string()),
        ];
    }

    for (rt, ft) in &ordered {
        if let Some(u) = try_listen_url(a, content_id, &copyright_id, rt, ft) {
            let ext = normalize_codec_ext(&ext_from_url(&u));
            let quality = match ft.as_str() {
                "ZQ" => "臻品母带",
                "SQ" => "无损",
                "HQ" => "高品质",
                _ => "标准",
            }
            .to_string();
            return Ok(DirectUrl {
                url: u,
                referer: String::new(),
                ext,
                quality,
                preview: false,
            });
        }
    }

    // Fallback: listenSong.do returns the audio stream directly
    let fallback = format!(
        "https://app.pd.nf.migu.cn/MIGUM3.0/v1.0/content/sub/listenSong.do?channel=mx&copyrightId={}&contentId={}&toneFlag=PQ&resourceType=2&userId=15548614588710179085069&netType=00",
        uri_encode(&copyright_id),
        uri_encode(content_id)
    );
    if !copyright_id.is_empty() {
        return Ok(DirectUrl {
            url: fallback,
            referer: String::new(),
            ext: "mp3".to_string(),
            quality: "标准".to_string(),
            preview: false,
        });
    }
    Err("咪咕暂无可用播放地址，请切换其他搜索源".to_string())
}

pub fn lyric(a: &ureq::Agent, song: &OnlineSong) -> Result<Option<String>, String> {
    let url = song.extra_str("lyricUrl");
    if url.is_empty() {
        return Ok(None);
    }
    let text = fetch_text(a, &url, &[("Referer", REF)])?;
    if text.trim().is_empty() {
        Ok(None)
    } else {
        Ok(Some(text))
    }
}

pub fn avatar(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}
