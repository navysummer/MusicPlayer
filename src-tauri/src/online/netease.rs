use super::*;
use serde_json::Value;

const REF: &str = "https://music.163.com/";

fn artists_of(v: &Value) -> (String, String) {
    let mut names = Vec::new();
    let mut id = String::new();
    if let Some(arr) = v.as_array() {
        for a in arr {
            if let Some(n) = a.get("name").and_then(|x| x.as_str()) {
                names.push(n.to_string());
            }
            if id.is_empty() {
                if let Some(i) = a.get("id").and_then(|x| x.as_i64()) {
                    id = i.to_string();
                }
            }
        }
    }
    (names.join("/"), id)
}

fn song_from_cloud(v: &Value) -> OnlineSong {
    let id = v.get("id").and_then(|x| x.as_i64()).map(|x| x.to_string()).unwrap_or_default();
    let mut s = OnlineSong::new("netease", id, v.get("name").and_then(|x| x.as_str()).unwrap_or(""));
    let (artist, artist_id) = artists_of(v.get("ar").unwrap_or(&Value::Null));
    s.artist = artist;
    s.artist_id = artist_id;
    s.album = v.pointer("/al/name").and_then(|x| x.as_str()).unwrap_or("").to_string();
    s.cover = v
        .pointer("/al/picUrl")
        .and_then(|x| x.as_str())
        .map(https)
        .unwrap_or_default();
    s.duration = v.get("dt").and_then(|x| x.as_i64()).unwrap_or(0) as u64 / 1000;
    let mv = v.get("mv").and_then(|x| x.as_i64()).unwrap_or(0);
    if mv > 0 {
        s.mv_id = mv.to_string();
        s.mv_source = "netease".to_string();
    }
    let fee = v.get("fee").and_then(|x| x.as_i64()).unwrap_or(1);
    s.free = fee == 0 || fee == 8;
    s.ext = String::new();
    s
}

fn song_from_detail(v: &Value) -> OnlineSong {
    let id = v.get("id").and_then(|x| x.as_i64()).map(|x| x.to_string()).unwrap_or_default();
    let mut s = OnlineSong::new("netease", id, v.get("name").and_then(|x| x.as_str()).unwrap_or(""));
    let (artist, artist_id) = artists_of(v.get("artists").unwrap_or(&Value::Null));
    s.artist = artist;
    s.artist_id = artist_id;
    s.album = v.pointer("/album/name").and_then(|x| x.as_str()).unwrap_or("").to_string();
    s.cover = v
        .pointer("/album/picUrl")
        .and_then(|x| x.as_str())
        .map(https)
        .unwrap_or_default();
    s.duration = v.get("duration").and_then(|x| x.as_i64()).unwrap_or(0) as u64 / 1000;
    let mv = v.get("mv").and_then(|x| x.as_i64()).unwrap_or(0);
    if mv > 0 {
        s.mv_id = mv.to_string();
        s.mv_source = "netease".to_string();
    }
    s.free = true;
    s
}

pub fn search(a: &ureq::Agent, keyword: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let body = format!(
        "s={}&type=1&limit={}&offset=0",
        uri_encode(keyword),
        limit
    );
    let v = post_form_json(a, "https://music.163.com/api/cloudsearch/pc", &[("Referer", REF)], &body)?;
    let arr = v
        .pointer("/result/songs")
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default();
    Ok(arr.iter().map(song_from_cloud).collect())
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong, cred: &str) -> Result<DirectUrl, String> {
    if song.id.is_empty() {
        return Err("缺少歌曲 ID".to_string());
    }
    let url = format!(
        "https://music.163.com/api/song/enhance/player/url?id={id}&ids=%5B{id}%5D&br=320000",
        id = song.id
    );
    // A logged-in cookie (MUSIC_U) unlocks full playback of VIP / paid tracks.
    let mut headers: Vec<(&str, &str)> = vec![("Referer", REF)];
    if !cred.trim().is_empty() {
        headers.push(("Cookie", cred.trim()));
    }
    let json = fetch_json(a, &url, &headers).map_err(|e| format!("网易云解析失败: {}", e))?;
    let item = json
        .get("data")
        .and_then(|d| d.as_array())
        .and_then(|arr| arr.first())
        .cloned()
        .unwrap_or(Value::Null);
    let direct = item.get("url").and_then(|u| u.as_str()).unwrap_or("");
    // The official /player/url returns a full stream without freeTrialInfo even
    // for a VIP track when a valid login cookie is present; a trial clip is only
    // signalled by a non-null freeTrialInfo object.
    let is_trial = item.get("freeTrialInfo").map(|x| !x.is_null()).unwrap_or(false);
    if !direct.is_empty() {
        let br = item.get("br").and_then(|b| b.as_u64()).unwrap_or(0);
        let quality = match br {
            0 => "标准".to_string(),
            b if b >= 900000 => "无损".to_string(),
            b if b >= 300000 => "高品质".to_string(),
            other => format!("{}k", other / 1000),
        };
        let mut u = https(direct);
        let ext = normalize_codec_ext(&ext_from_url(&u));
        // Only hand out mp3 links that actually look like audio
        if ext == "mp3" && u.contains("/obj/") && u.ends_with(".mp3") {
            // fine
        }
        // urls end with .mp3 usually; make result deterministic
        if !u.contains(".mp3") && !u.contains(".flac") && !u.contains(".m4a") {
            u = format!("{}&ext=.mp3", u);
        }
        return Ok(DirectUrl {
            url: u,
            referer: String::new(),
            ext,
            quality,
            preview: is_trial,
        });
    }

    // VIP / paid tracks: haitangw resolver fallback
    for host in ["https://musicapi.haitangw.net", "https://music.haitangw.cc"] {
        let api = format!("{}/music/wy.php?id={}&level=lossless&type=json", host, song.id);
        let res = fetch_json(a, &api, &[]);
        if let Ok(v) = res {
            let ok = v.get("code").and_then(|c| c.as_i64()).unwrap_or(0) == 200;
            let u = v.pointer("/data/url").and_then(|x| x.as_str()).unwrap_or("");
            if ok && u.starts_with("http") {
                let ext = normalize_codec_ext(&ext_from_url(u));
                let quality = v
                    .pointer("/data/quality")
                    .and_then(|x| x.as_str())
                    .unwrap_or("无损")
                    .to_string();
                return Ok(DirectUrl {
                    url: https(u),
                    referer: String::new(),
                    ext,
                    quality,
                    // A netease track only reaches this fallback when its own
                    // /player/url gave no playable URL, which for a paid track
                    // means no valid login cookie. The third-party resolver then
                    // tends to hand back only a short trial clip, so flag paid
                    // tracks as a preview to trigger the login prompt.
                    preview: !song.free,
                });
            }
        }
    }

    Err("该歌曲需要网易云会员，暂无可用免费地址，请切换其他搜索源".to_string())
}

pub fn lyric(a: &ureq::Agent, song: &OnlineSong) -> Result<Option<String>, String> {
    let url = format!(
        "https://music.163.com/api/song/lyric?id={}&lv=1&kv=1&tv=-1",
        song.id
    );
    let v = fetch_json(a, &url, &[("Referer", REF)])?;
    let text = v
        .pointer("/lrc/lyric")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    if text.trim().is_empty() {
        Ok(None)
    } else {
        Ok(Some(text))
    }
}

pub fn fallback_lyric(a: &ureq::Agent, song: &OnlineSong) -> Option<String> {
    let kw = format!("{} {}", song.title, song.artist);
    let kw = kw.trim();
    if kw.is_empty() || song.source == "netease" {
        return None;
    }
    let id = super::netease_find_song_id(a, kw)?;
    let url = format!("https://music.163.com/api/song/lyric?id={}&lv=1&kv=1&tv=-1", id);
    let v = fetch_json(a, &url, &[("Referer", REF)]).ok()?;
    let text = v.pointer("/lrc/lyric").and_then(|x| x.as_str()).unwrap_or("").to_string();
    if text.trim().is_empty() {
        None
    } else {
        Some(text)
    }
}

pub fn artist_pic_by_name(a: &ureq::Agent, name: &str) -> Option<String> {
    // "A/B" -> first artist
    let first = name.split('/').next().unwrap_or(name).trim();
    if first.is_empty() {
        return None;
    }
    let url = format!(
        "https://music.163.com/api/search/get/web?s={}&type=100&limit=1&offset=0",
        uri_encode(first)
    );
    let v = fetch_json(a, &url, &[("Referer", REF)]).ok()?;
    let pic = v
        .pointer("/result/artists/0/picUrl")
        .and_then(|x| x.as_str())
        .unwrap_or("");
    if pic.is_empty() {
        None
    } else {
        Some(format!("{}?param=300y300", https(pic)))
    }
}

pub fn avatar(a: &ureq::Agent, song: &OnlineSong) -> Result<Option<String>, String> {
    if !song.artist_id.is_empty() {
        let url = format!("https://music.163.com/api/artist/{}", song.artist_id);
        if let Ok(v) = fetch_json(a, &url, &[("Referer", REF)]) {
            let pic = v
                .pointer("/artist/picUrl")
                .and_then(|x| x.as_str())
                .unwrap_or("");
            if !pic.is_empty() {
                return Ok(Some(format!("{}?param=300y300", https(pic))));
            }
        }
    }
    Ok(artist_pic_by_name(a, &song.artist))
}

pub fn mv_detail(a: &ureq::Agent, mv_id: &str, _port: u16) -> Result<MvInfo, String> {
    let url = format!("https://music.163.com/api/mv/detail?id={}&type=mp4", mv_id);
    let v = fetch_json(a, &url, &[("Referer", REF)]).map_err(|e| format!("MV 信息获取失败: {}", e))?;
    let data = v.get("data").cloned().unwrap_or(Value::Null);
    let mut streams: Vec<MvStream> = Vec::new();
    if let Some(brs) = data.get("brs").and_then(|b| b.as_object()) {
        let mut keys: Vec<&String> = brs.keys().collect();
        keys.sort_by(|x, y| y.cmp(x));
        for k in keys {
            if let Some(u) = brs.get(k).and_then(|x| x.as_str()) {
                if u.starts_with("http") {
                    streams.push(MvStream {
                        quality: k.clone(),
                        url: https(u),
                    });
                }
            }
        }
    }
    if streams.is_empty() {
        return Err("该 MV 暂无可用清晰度".to_string());
    }
    Ok(MvInfo {
        title: data.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        artist: data.get("artistName").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        cover: data
            .get("cover")
            .and_then(|x| x.as_str())
            .map(https)
            .unwrap_or_default(),
        duration: data.get("duration").and_then(|x| x.as_i64()).unwrap_or(0) as u64 / 1000,
        streams,
    })
}

pub fn search_mv(a: &ureq::Agent, keyword: &str) -> Result<Option<String>, String> {
    let body = format!("s={}&type=1004&limit=1&offset=0", uri_encode(keyword));
    let v = post_form_json(a, "https://music.163.com/api/cloudsearch/pc", &[("Referer", REF)], &body)?;
    let id = v
        .pointer("/result/mvs/0/id")
        .and_then(|x| x.as_i64())
        .map(|x| x.to_string());
    Ok(id)
}

pub fn playlist(a: &ureq::Agent, id: &str, _: Option<&str>) -> Result<PlaylistResult, String> {
    let body = format!("id={}&n=1000&s=8", id);
    let v = post_form_json(
        a,
        "https://music.163.com/api/v6/playlist/detail",
        &[("Referer", REF)],
        &body,
    )
    .map_err(|e| format!("歌单获取失败: {}", e))?;
    let pl = v.get("playlist").ok_or_else(|| "歌单不存在或已被删除".to_string())?;
    let name = pl.get("name").and_then(|x| x.as_str()).unwrap_or("网易云歌单").to_string();
    let cover = pl.get("coverImgUrl").and_then(|x| x.as_str()).map(https).unwrap_or_default();
    let description = pl
        .get("description")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let mut songs: Vec<OnlineSong> = pl
        .get("tracks")
        .and_then(|x| x.as_array())
        .map(|arr| arr.iter().map(song_from_cloud).collect())
        .unwrap_or_default();

    let track_ids: Vec<String> = pl
        .get("trackIds")
        .and_then(|x| x.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|t| t.get("id").and_then(|i| i.as_i64()).map(|i| i.to_string()))
                .collect()
        })
        .unwrap_or_default();

    if track_ids.len() > songs.len() {
        let missing: Vec<&String> = track_ids.iter().skip(songs.len()).collect();
        for chunk in missing.chunks(300) {
            let ids = chunk
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(",");
            let url = format!(
                "https://music.163.com/api/song/detail?ids=%5B{}%5D",
                ids
            );
            if let Ok(dv) = fetch_json(a, &url, &[("Referer", REF)]) {
                if let Some(arr) = dv.get("songs").and_then(|x| x.as_array()) {
                    songs.extend(arr.iter().map(song_from_detail));
                }
            }
        }
    }

    Ok(PlaylistResult {
        source: "netease".to_string(),
        name,
        cover,
        description,
        songs,
    })
}
