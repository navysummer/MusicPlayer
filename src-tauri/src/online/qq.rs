use super::*;
use serde_json::Value;

const REF: &str = "https://y.qq.com/";

fn song_from_smartbox(v: &Value) -> OnlineSong {
    let mut s = OnlineSong::new(
        "qq",
        v.get("mid").and_then(|x| x.as_str()).unwrap_or(""),
        v.get("name").and_then(|x| x.as_str()).unwrap_or(""),
    );
    s.artist = v.get("singer").and_then(|x| x.as_str()).unwrap_or("").to_string();
    s.extra = serde_json::json!({ "mid": s.id, "albummid": "", "singer_mid": "" });
    s
}

/// Fill in album / cover / duration / mv using the musicu detail API.
fn enrich_detail(a: &ureq::Agent, s: &mut OnlineSong) {
    let mid = s.id.clone();
    if mid.is_empty() {
        return;
    }
    let payload = format!(
        r#"{{"comm":{{"ct":24,"cv":0,"format":"json"}},"songinfo":{{"method":"get_song_detail_yqq","module":"music.pf_song_detail_svr","param":{{"song_mid":"{}"}}}}}}"#,
        mid
    );
    let url = format!(
        "https://u.y.qq.com/cgi-bin/musicu.fcg?data={}",
        uri_encode(&payload)
    );
    let v = match fetch_json(a, &url, &[("Referer", REF)]) {
        Ok(v) => v,
        Err(_) => return,
    };
    let Some(t) = v.pointer("/songinfo/data/track_info") else {
        return;
    };
    if let Some(name) = t.get("name").and_then(|x| x.as_str()) {
        if !name.is_empty() {
            s.title = name.to_string();
        }
    }
    if s.artist.is_empty() {
        if let Some(arr) = t.get("singer").and_then(|x| x.as_array()) {
            let names: Vec<String> = arr
                .iter()
                .filter_map(|x| x.get("name").and_then(|n| n.as_str()).map(|n| n.to_string()))
                .collect();
            s.artist = names.join("/");
        }
    }
    if s.artist_id.is_empty() {
        if let Some(id) = t.pointer("/singer/0/mid").and_then(|x| x.as_str()) {
            s.artist_id = id.to_string();
        }
    }
    let album_mid = t.pointer("/album/mid").and_then(|x| x.as_str()).unwrap_or("");
    if album_mid.is_empty() == false {
        if s.album.is_empty() {
            if let Some(n) = t.pointer("/album/name").and_then(|x| x.as_str()) {
                s.album = n.to_string();
            }
        }
        if s.cover.is_empty() {
            s.cover = format!("https://y.gtimg.cn/music/photo_new/T002R500x500M000{}.jpg", album_mid);
        }
    }
    if s.duration == 0 {
        s.duration = t.get("interval").and_then(|x| x.as_u64()).unwrap_or(0);
    }
    let mv_vid = t.pointer("/mv/vid").and_then(|x| x.as_str()).unwrap_or("");
    if !mv_vid.is_empty() {
        s.mv_id = mv_vid.to_string();
        s.mv_source = "qq".to_string();
    }
    if let Some(obj) = s.extra.as_object_mut() {
        obj.insert("albummid".to_string(), Value::String(album_mid.to_string()));
        obj.insert(
            "singer_mid".to_string(),
            Value::String(t.pointer("/singer/0/mid").and_then(|x| x.as_str()).unwrap_or("").to_string()),
        );
        obj.insert(
            "pay_play".to_string(),
            Value::Bool(t.pointer("/pay/pay_play").and_then(|x| x.as_i64()).unwrap_or(0) == 0),
        );
    }
}

pub fn search(a: &ureq::Agent, keyword: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let url = format!(
        "https://c.y.qq.com/splcloud/fcgi-bin/smartbox_new.fcg?key={}&format=json",
        uri_encode(keyword)
    );
    let v = fetch_json(a, &url, &[("Referer", REF)]).map_err(|e| format!("QQ 音乐搜索失败: {}", e))?;
    let arr = v
        .pointer("/data/song/itemlist")
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default();
    let mut songs: Vec<OnlineSong> = arr.iter().map(song_from_smartbox).collect();
    songs.truncate(limit.max(1));

    // The smartbox endpoint returns at most 4 songs; enrich them with detail.
    let mut handles = Vec::new();
    for mut s in songs.into_iter() {
        handles.push(std::thread::spawn(move || {
            let na = agent(5, 8);
            enrich_detail(&na, &mut s);
            s
        }));
    }
    let mut out = Vec::new();
    for h in handles {
        if let Ok(s) = h.join() {
            out.push(s);
        }
    }
    Ok(out)
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong, cred: &str) -> Result<DirectUrl, String> {
    let mid = song.extra_str("mid");
    let mid = if mid.is_empty() { song.id.clone() } else { mid };
    if mid.is_empty() {
        return Err("缺少 QQ 音乐歌曲 MID".to_string());
    }

    // If a login cookie is supplied, extract musicid / musickey to unlock VIP playback.
    let cookies = parse_cookie_pairs(cred);
    let get = |keys: &[&str]| -> String {
        for (k, v) in &cookies {
            if keys.contains(&k.as_str()) && !v.is_empty() {
                return v.clone();
            }
        }
        String::new()
    };
    let musicid = get(&["musicid", "uin"]);
    let musickey = get(&["musickey", "qqmusic_key"]);
    let authenticated = !musicid.is_empty() && !musickey.is_empty();
    let login_type = if musickey.starts_with("W_X") { 1 } else { 2 };

    // Several filename schemes are tried; if any yields a purl we can build a stream URL.
    let candidates: [(&str, &str); 4] = [
        ("M800", ".mp3"),
        ("M500", ".mp3"),
        ("C400", ".m4a"),
        ("F000", ".flac"),
    ];
    for (prefix, ext) in candidates {
        let filename = format!("{}{}{}", prefix, mid, ext);
        let comm = if authenticated {
            format!(
                r#"{{"ct":19,"cv":1859,"uin":"{u}","qq":"{u}","authst":"{k}","tmeLoginType":"{t}"}}"#,
                u = musicid,
                k = musickey,
                t = login_type
            )
        } else {
            r#"{"ct":19,"cv":1859,"uin":"0"}"#.to_string()
        };
        let payload = format!(
            r#"{{"comm":{comm},"req":{{"module":"music.vkey.GetVkey","method":"UrlGetVkey","param":{{"filename":["{fn}"],"guid":"1234567890abcdef1234567890abcdef","songmid":["{mid}"],"songtype":[0]}}}}}}"#,
            comm = comm,
            fn = filename,
            mid = mid
        );
        let url = format!(
            "https://u.y.qq.com/cgi-bin/musicu.fcg?data={}",
            uri_encode(&payload)
        );
        if let Ok(v) = fetch_json(a, &url, &[("Referer", REF)]) {
            let purl = v
                .pointer("/req/data/midurlinfo/0/purl")
                .and_then(|x| x.as_str())
                .unwrap_or("");
            if !purl.is_empty() {
                let host = v
                    .pointer("/req/data/sip/0")
                    .and_then(|x| x.as_str())
                    .unwrap_or("https://ws.stream.qqmusic.qq.com/");
                let u = format!("{}{}", host.trim_end_matches('/'), purl);
                let quality = match prefix {
                    "F000" => "无损",
                    "M800" => "高品质",
                    "C400" => "高品质",
                    _ => "标准",
                };
                return Ok(DirectUrl {
                    url: https(&u),
                    referer: "https://y.qq.com/".to_string(),
                    ext: if ext == ".m4a" { "m4a".into() } else { ext.trim_start_matches('.').to_string() },
                    quality: quality.to_string(),
                    preview: false,
                });
            }
        }
    }

    let suffix = if authenticated {
        "（已携带登录 Cookie，但该歌曲可能仍受会员/版权限制）"
    } else {
        "（未登录，多数歌曲受会员/版权限制；可在设置中配置 QQ 音乐登录 Cookie 后重试）"
    };
    Err(format!("QQ 音乐接口未返回可用播放地址{}，请切换其他搜索源", suffix))
}

fn base64_decode(input: &str) -> Vec<u8> {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut lookup = [255u8; 256];
    for (i, c) in TABLE.iter().enumerate() {
        lookup[*c as usize] = i as u8;
    }
    let mut out = Vec::new();
    let mut buf = 0u32;
    let mut bits = 0u32;
    for b in input.bytes() {
        let v = lookup[b as usize];
        if v == 255 {
            continue;
        }
        buf = (buf << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    out
}

pub fn lyric(a: &ureq::Agent, song: &OnlineSong) -> Result<Option<String>, String> {
    let mid = song.extra_str("mid");
    let mid = if mid.is_empty() { song.id.clone() } else { mid };
    let url = format!(
        "https://c.y.qq.com/lyric/fcgi-bin/fcg_query_lyric_new.fcg?songmid={}&format=json&nobase64=1",
        mid
    );
    let text = fetch_text(
        a,
        &url,
        &[("Referer", "https://y.qq.com/portal/player.html")],
    )?;
    // Response may be wrapped in jsonp callback(...)
    let trimmed = text.trim();
    let json_text = if let (Some(start), Some(end)) = (trimmed.find('{'), trimmed.rfind('}')) {
        &trimmed[start..=end]
    } else {
        trimmed
    };
    let v: Value = serde_json::from_str(json_text).map_err(|e| format!("歌词解析失败: {}", e))?;
    let lrc = v.get("lyric").and_then(|x| x.as_str()).unwrap_or("");
    if lrc.trim().is_empty() {
        // If the API returned base64 (older format), try to decode it
        if let Some(b64) = v.get("lyric").and_then(|x| x.as_str()) {
            let decoded = String::from_utf8_lossy(&base64_decode(b64)).into_owned();
            if decoded.contains('[') {
                return Ok(Some(decoded));
            }
        }
        return Ok(None);
    }
    Ok(Some(lrc.to_string()))
}

pub fn avatar(a: &ureq::Agent, song: &OnlineSong) -> Result<Option<String>, String> {
    let mid = song.extra_str("singer_mid");
    if mid.is_empty() {
        // Search the singer via smartbox
        let url = format!(
            "https://c.y.qq.com/splcloud/fcgi-bin/smartbox_new.fcg?key={}&format=json",
            uri_encode(song.artist.split('/').next().unwrap_or(&song.artist))
        );
        if let Ok(v) = fetch_json(a, &url, &[("Referer", REF)]) {
            if let Some(pic) = v.pointer("/data/singer/itemlist/0/pic").and_then(|x| x.as_str()) {
                if !pic.is_empty() {
                    return Ok(Some(https(pic)));
                }
            }
        }
        return Ok(None);
    }
    Ok(Some(format!(
        "https://y.gtimg.cn/music/photo_new/T001R300x300M000{}.jpg",
        mid
    )))
}

pub fn playlist(a: &ureq::Agent, id: &str) -> Result<PlaylistResult, String> {
    let url = format!(
        "https://c.y.qq.com/qzone/fcg-bin/fcg_ucc_getcdinfo_byids_cp.fcg?disstid={}&type=1&json=1&utf8=1&onlysong=0&format=json",
        id
    );
    let text = fetch_text(
        a,
        &url,
        &[("Referer", &format!("https://y.qq.com/n/ryqq/playlist/{}", id))],
    )
    .map_err(|e| format!("歌单获取失败: {}", e))?;
    let trimmed = text.trim();
    let json_text = if trimmed.starts_with('{') {
        trimmed.to_string()
    } else if let (Some(s), Some(e)) = (trimmed.find('{'), trimmed.rfind('}')) {
        trimmed[s..=e].to_string()
    } else {
        trimmed.to_string()
    };
    let v: Value = serde_json::from_str(&json_text).map_err(|e| format!("歌单解析失败: {}", e))?;
    let cd = v
        .pointer("/cdlist/0")
        .ok_or_else(|| "歌单不存在或无权访问".to_string())?;
    let name = cd.get("dissname").and_then(|x| x.as_str()).unwrap_or("QQ 音乐歌单").to_string();
    let cover = cd.get("logo").and_then(|x| x.as_str()).map(https).unwrap_or_default();
    let description = cd.get("desc").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let arr = cd.get("songlist").and_then(|x| x.as_array()).cloned().unwrap_or_default();
    let mut songs = Vec::new();
    for t in &arr {
        let songmid = t
            .get("songmid")
            .and_then(|x| x.as_str())
            .or_else(|| t.get("mid").and_then(|x| x.as_str()))
            .unwrap_or("");
        if songmid.is_empty() {
            continue;
        }
        let mut s = OnlineSong::new(
            "qq",
            songmid,
            t.get("songname")
                .and_then(|x| x.as_str())
                .or_else(|| t.get("name").and_then(|x| x.as_str()))
                .unwrap_or(""),
        );
        let names: Vec<String> = t
            .get("singer")
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.get("name").and_then(|n| n.as_str()).map(|n| n.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        s.artist = names.join("/");
        s.artist_id = t
            .pointer("/singer/0/mid")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        s.album = t
            .get("albumname")
            .and_then(|x| x.as_str())
            .or_else(|| t.pointer("/album/name").and_then(|x| x.as_str()))
            .unwrap_or("")
            .to_string();
        let album_mid = t
            .get("albummid")
            .and_then(|x| x.as_str())
            .or_else(|| t.pointer("/album/mid").and_then(|x| x.as_str()))
            .unwrap_or("");
        if !album_mid.is_empty() {
            s.cover = format!("https://y.gtimg.cn/music/photo_new/T002R500x500M000{}.jpg", album_mid);
        }
        s.duration = t.get("interval").and_then(|x| x.as_u64()).unwrap_or(0);
        let vid = t.get("vid").and_then(|x| x.as_str()).unwrap_or("");
        if !vid.is_empty() {
            s.mv_id = vid.to_string();
            s.mv_source = "qq".to_string();
        }
        s.extra = serde_json::json!({ "mid": songmid, "albummid": album_mid, "singer_mid": s.artist_id });
        songs.push(s);
    }
    Ok(PlaylistResult {
        source: "qq".to_string(),
        name,
        cover,
        description,
        songs,
    })
}
