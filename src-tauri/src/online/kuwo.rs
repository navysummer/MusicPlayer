use super::*;
use serde_json::Value;

const REF: &str = "https://www.kuwo.cn/";
const M_REF: &str = "https://m.kuwo.cn/";

fn strip_size_prefix(short: &str) -> &str {
    match short.split_once('/') {
        Some((first, rest)) if first.chars().all(|c| c.is_ascii_digit()) => rest,
        _ => short,
    }
}

fn album_cover(short: &str) -> String {
    if short.is_empty() {
        return String::new();
    }
    if short.starts_with("http") {
        return short.to_string();
    }
    format!("https://img1.kuwo.cn/star/albumcover/500/{}", strip_size_prefix(short))
}

fn artist_head(short: &str) -> String {
    if short.is_empty() {
        return String::new();
    }
    if short.starts_with("http") {
        return short.to_string();
    }
    format!("https://img1.kuwo.cn/star/starheads/240/{}", strip_size_prefix(short))
}

fn rid_of(id: &str) -> String {
    id.trim_start_matches("MUSIC_").chars().filter(|c| c.is_ascii_digit()).collect()
}

/// Issues a GET request to the mobile site to obtain cookies, then performs `url` with
/// `Referer` + those cookies. Returns the JSON body.
fn m_get_json(a: &ureq::Agent, url: &str, referer: &str) -> Result<Value, String> {
    let mut cookie = String::new();
    if let Ok(resp) = a.get(M_REF).set("Referer", M_REF).call() {
        let parts: Vec<String> = resp
            .all("set-cookie")
            .into_iter()
            .filter_map(|c| c.split(';').next().map(|s| s.trim().to_string()))
            .filter(|s| !s.is_empty())
            .collect();
        cookie = parts.join("; ");
    }
    for attempt in 0..2 {
        let ck = if attempt == 0 {
            cookie.clone()
        } else {
            let mut c2 = cookie.clone();
            // refresh cookie set on retry
            if let Ok(resp) = a.get(M_REF).set("Referer", M_REF).call() {
                let parts: Vec<String> = resp
                    .all("set-cookie")
                    .into_iter()
                    .filter_map(|c| c.split(';').next().map(|s| s.trim().to_string()))
                    .filter(|s| !s.is_empty())
                    .collect();
                c2 = parts.join("; ");
                cookie = c2.clone();
            }
            c2
        };
        let mut req = a.get(url).set("Referer", referer).set("Accept", "application/json, text/plain, */*");
        if !ck.is_empty() {
            req = req.set("Cookie", &ck);
        }
        let text = match req.call() {
            Ok(r) => read_limited(r.into_reader(), 16 * 1024 * 1024)?,
            Err(e) => return Err(describe_err(e)),
        };
        let v: Value = serde_json::from_str(text.trim()).map_err(|e| format!("响应解析失败: {}", e))?;
        let data_ok = v.get("data").map(|d| !d.is_null()).unwrap_or(false);
        let status = v.get("status").and_then(|s| s.as_i64()).unwrap_or(200);
        if data_ok || status == 200 && v.get("lrclist").is_none() {
            return Ok(v);
        }
        if attempt == 1 {
            return Ok(v);
        }
    }
    Err("酷我接口无响应".to_string())
}

fn song_from_abs(v: &Value) -> OnlineSong {
    let rid = v
        .get("DC_TARGETID")
        .or_else(|| v.get("rid"))
        .and_then(|x| x.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| rid_of(v.get("MUSICRID").and_then(|x| x.as_str()).unwrap_or("")));
    let mut s = OnlineSong::new("kuwo", rid.clone(), v.get("NAME").and_then(|x| x.as_str()).unwrap_or(""));
    s.artist = v.get("ARTIST").and_then(|x| x.as_str()).unwrap_or("").to_string();
    s.album = v.get("ALBUM").and_then(|x| x.as_str()).unwrap_or("").to_string();
    s.artist_id = v
        .get("ARTISTID")
        .or_else(|| v.get("artistid"))
        .and_then(|x| x.as_str().or_else(|| x.as_i64().map(|_| "")))
        .unwrap_or("")
        .to_string();
    s.duration = v
        .get("DURATION")
        .and_then(|x| x.as_str().and_then(|s| s.parse::<u64>().ok()).or_else(|| x.as_u64()))
        .unwrap_or(0);
    let cover = v
        .get("web_albumpic_short")
        .and_then(|x| x.as_str())
        .or_else(|| v.get("albumpic").and_then(|x| x.as_str()))
        .or_else(|| v.get("pic").and_then(|x| x.as_str()))
        .unwrap_or("");
    s.cover = album_cover(cover);
    let head = v
        .get("web_artistpic_short")
        .and_then(|x| x.as_str())
        .unwrap_or("");
    if v.get("MVFLAG").and_then(|x| x.as_str()) == Some("1") {
        // Kuwo MV urls are not publicly resolvable; leave mv_id empty so the
        // generic NetEase MV lookup is used instead.
    }
    s.free = true;
    s.extra = serde_json::json!({
        "rid": rid,
        "artist_pic": artist_head(head),
    });
    s
}

pub fn search(a: &ureq::Agent, keyword: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let url = format!(
        "https://www.kuwo.cn/search/searchMusicBykeyWord?vipver=1&client=kt&ft=music&cluster=0&strategy=2012&encoding=utf8&rformat=json&mobi=1&issubtitle=1&show_copyright_off=1&pn=0&rn={}&all={}",
        limit,
        uri_encode(keyword)
    );
    let v = fetch_json(
        a,
        &url,
        &[("Referer", REF), ("csrf", "x"), ("Cookie", "kw_token=x")],
    )
    .map_err(|e| format!("酷我搜索失败: {}", e))?;
    let arr = v.get("abslist").and_then(|x| x.as_array()).cloned().unwrap_or_default();
    Ok(arr.iter().map(song_from_abs).collect())
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let rid = {
        let r = song.extra_str("rid");
        if r.is_empty() {
            rid_of(&song.id)
        } else {
            rid_of(&r)
        }
    };
    if rid.is_empty() {
        return Err("缺少酷我歌曲 ID".to_string());
    }

    // 1. haitangw (full quality, flaky)
    for host in ["https://music.haitangw.cc", "https://musicapi.haitangw.net"] {
        let api = format!("{}/music/kw.php?id={}&level=lossless&type=json", host, rid);
        if let Ok(v) = fetch_json(a, &api, &[]) {
            let code = v.get("code").and_then(|c| c.as_i64()).unwrap_or(0);
            let u = v.pointer("/data/url").and_then(|x| x.as_str()).unwrap_or("");
            if code == 200 && u.starts_with("http") {
                let ext = normalize_codec_ext(&ext_from_url(u));
                return Ok(DirectUrl {
                    url: https(u),
                    referer: String::new(),
                    ext,
                    quality: "无损".to_string(),
                    preview: false,
                });
            }
        }
    }

    // 2. antiserver (works but usually a ~11s preview clip)
    let api = format!(
        "http://antiserver.kuwo.cn/anti.s?type=convert_url&format=mp3&response=url&rid=MUSIC_{}",
        rid
    );
    let text = fetch_text(a, &api, &[("Referer", "http://www.kuwo.cn/")])
        .map_err(|e| format!("酷我解析失败: {}", e))?;
    let u = text.trim();
    if u.starts_with("http") {
        return Ok(DirectUrl {
            url: https(u),
            referer: String::new(),
            ext: "mp3".to_string(),
            quality: "试听".to_string(),
            preview: true,
        });
    }
    Err("酷我暂无可用播放地址，请稍后再试或切换其他搜索源".to_string())
}

fn lrclist_to_lrc(lrclist: &[Value]) -> Option<String> {
    let mut lines: Vec<(f64, String)> = Vec::new();
    for item in lrclist {
        let text = item.get("lineLyric").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
        if text.is_empty() {
            continue;
        }
        let t: f64 = item
            .get("time")
            .and_then(|x| x.as_str().and_then(|s| s.parse::<f64>().ok()).or_else(|| x.as_f64()))
            .unwrap_or(0.0);
        lines.push((t, text));
    }
    if lines.is_empty() {
        return None;
    }
    lines.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut out = String::new();
    for (t, text) in lines {
        let total_cs = (t * 100.0).round() as u64;
        let m = total_cs / 6000;
        let s = (total_cs % 6000) / 100;
        let cs = total_cs % 100;
        out.push_str(&format!("[{:02}:{:02}.{:02}]{}\n", m, s, cs, text));
    }
    Some(out)
}

pub fn lyric(a: &ureq::Agent, song: &OnlineSong) -> Result<Option<String>, String> {
    let rid = {
        let r = song.extra_str("rid");
        if r.is_empty() {
            rid_of(&song.id)
        } else {
            rid_of(&r)
        }
    };
    let url = format!("https://m.kuwo.cn/newh5/singles/songinfoandlrc?musicId={}&httpsStatus=1", rid);
    let v = m_get_json(a, &url, "https://m.kuwo.cn/newh5/singles/songinfoandlrc")?;
    let lrclist = v.pointer("/data/lrclist").and_then(|x| x.as_array()).cloned().unwrap_or_default();
    Ok(lrclist_to_lrc(&lrclist))
}

pub fn avatar(a: &ureq::Agent, song: &OnlineSong) -> Result<Option<String>, String> {
    let _ = a;
    let pic = song.extra_str("artist_pic");
    if pic.is_empty() {
        Ok(None)
    } else {
        Ok(Some(pic))
    }
}

pub fn playlist(a: &ureq::Agent, id: &str) -> Result<PlaylistResult, String> {
    let url = format!(
        "https://m.kuwo.cn/newh5app/wapi/api/www/playlist/playListInfo?pid={}&pn=1&rn=1000",
        id
    );
    let v = fetch_json(a, &url, &[("Referer", M_REF)]).map_err(|e| format!("歌单获取失败: {}", e))?;
    let data = v.get("data").ok_or_else(|| "歌单不存在或已失效".to_string())?;
    let name = data.get("name").and_then(|x| x.as_str()).unwrap_or("酷我歌单").to_string();
    let cover = ["img500", "img300", "img", "pic"]
        .iter()
        .find_map(|k| data.get(*k).and_then(|x| x.as_str()).filter(|s| !s.is_empty()))
        .map(https)
        .unwrap_or_default();
    let description = data.get("desc").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let arr = data.get("musicList").and_then(|x| x.as_array()).cloned().unwrap_or_default();
    let mut songs = Vec::new();
    for m in &arr {
        let rid = m
            .get("rid")
            .and_then(|x| x.as_i64().map(|i| i.to_string()).or_else(|| x.as_str().map(|s| s.to_string())))
            .or_else(|| m.get("musicrid").and_then(|x| x.as_str()).map(|s| rid_of(s)))
            .unwrap_or_default();
        if rid.is_empty() {
            continue;
        }
        let mut s = OnlineSong::new("kuwo", rid.clone(), m.get("name").and_then(|x| x.as_str()).unwrap_or(""));
        s.artist = m.get("artist").and_then(|x| x.as_str()).unwrap_or("").to_string();
        s.album = m.get("album").and_then(|x| x.as_str()).unwrap_or("").to_string();
        s.artist_id = m
            .get("artistid")
            .and_then(|x| x.as_i64().map(|i| i.to_string()).or_else(|| x.as_str().map(|v| v.to_string())))
            .unwrap_or_default();
        s.duration = m.get("duration").and_then(|x| x.as_u64()).unwrap_or(0);
        let pic = m.get("pic").and_then(|x| x.as_str()).unwrap_or("");
        s.cover = if pic.starts_with("http") {
            https(pic)
        } else if pic.is_empty() {
            String::new()
        } else {
            format!("https://img1.kuwo.cn/star/albumcover/500/{}", strip_size_prefix(pic))
        };
        s.free = true;
        s.extra = serde_json::json!({ "rid": rid, "artist_pic": "" });
        songs.push(s);
    }
    Ok(PlaylistResult {
        source: "kuwo".to_string(),
        name,
        cover,
        description,
        songs,
    })
}
