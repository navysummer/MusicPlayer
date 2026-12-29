use super::*;
use serde_json::Value;

const REF: &str = "https://www.bilibili.com/";
const API: &str = "https://api.bilibili.com";

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut skip = false;
    for c in s.chars() {
        match c {
            '<' => skip = true,
            '>' => skip = false,
            _ if !skip => out.push(c),
            _ => {}
        }
    }
    out.trim().to_string()
}

fn full_url(u: &str) -> String {
    if u.starts_with("//") {
        format!("https:{}", u)
    } else if u.starts_with("http://") || u.starts_with("https://") {
        u.to_string()
    } else if u.is_empty() {
        String::new()
    } else {
        format!("https://{}", u)
    }
}

fn parse_duration(text: &str) -> u64 {
    let mut total = 0u64;
    for part in text.split(':') {
        if let Ok(n) = part.trim().parse::<u64>() {
            total = total * 60 + n;
        }
    }
    total
}

/// Grabs the anonymous cookies (buvid3 / b_nut) that the search API requires.
fn cookie_jar(a: &ureq::Agent) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Ok(resp) = a.get(REF).call() {
        for c in resp.all("set-cookie") {
            if let Some(pair) = c.split(';').next() {
                let pair = pair.trim();
                if !pair.is_empty() {
                    parts.push(pair.to_string());
                }
            }
        }
    }
    parts.join("; ")
}

/// GET a JSON API with cookie header, refreshing the cookie jar and retrying
/// once when the search API answers with HTTP 412.
fn get_json_with_cookie(a: &ureq::Agent, cookie: &mut String, url: &str, referer: &str) -> Result<Value, String> {
    for attempt in 0..3 {
        if cookie.is_empty() {
            *cookie = cookie_jar(a);
        }
        let mut req = a.get(url).set("Referer", referer).set("Accept", "application/json, text/plain, */*");
        if !cookie.is_empty() {
            req = req.set("Cookie", cookie.as_str());
        }
        match req.call() {
            Ok(resp) => {
                let text = read_limited(resp.into_reader(), 16 * 1024 * 1024)?;
                let v: Value = serde_json::from_str(text.trim()).map_err(|e| format!("响应解析失败: {}", e))?;
                let code = v.get("code").and_then(|c| c.as_i64()).unwrap_or(0);
                if code == -412 && attempt < 2 {
                    *cookie = cookie_jar(a);
                    continue;
                }
                if code != 0 {
                    let msg = v.get("message").and_then(|m| m.as_str()).unwrap_or("请求失败");
                    return Err(format!("B 站接口返回错误({}): {}", code, msg));
                }
                return Ok(v);
            }
            Err(ureq::Error::Status(412, _)) if attempt < 2 => {
                *cookie = cookie_jar(a);
                continue;
            }
            Err(e) => return Err(describe_err(e)),
        }
    }
    Err("B 站接口暂时不可用（请求被限制）".to_string())
}

fn song_from(v: &Value) -> OnlineSong {
    let bvid = v.get("bvid").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let title = strip_tags(v.get("title").and_then(|x| x.as_str()).unwrap_or(""));
    let mut s = OnlineSong::new("bilibili", bvid.clone(), title);
    s.artist = v.get("author").and_then(|x| x.as_str()).unwrap_or("").to_string();
    s.artist_id = v
        .get("mid")
        .and_then(|x| x.as_i64())
        .map(|x| x.to_string())
        .unwrap_or_default();
    s.album = "B 站视频".to_string();
    s.cover = full_url(v.get("pic").and_then(|x| x.as_str()).unwrap_or(""));
    let duration = v
        .get("duration")
        .and_then(|x| x.as_str())
        .map(parse_duration)
        .unwrap_or(0);
    s.duration = duration;
    s.mv_id = bvid.clone();
    s.mv_source = "bilibili".to_string();
    s.free = true;
    s.ext = "m4a".to_string();
    s.extra = serde_json::json!({
        "bvid": bvid,
        "aid": v.get("aid").and_then(|x| x.as_i64()).unwrap_or(0),
        "cid": v.get("cid").and_then(|x| x.as_i64()).map(|x| x.to_string()).unwrap_or_default(),
        "desc": v.get("description").and_then(|x| x.as_str()).unwrap_or(""),
    });
    s
}

pub fn search(a: &ureq::Agent, keyword: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let mut cookie = String::new();
    let url = format!(
        "{}/x/web-interface/search/type?search_type=video&keyword={}&page=1&page_size={}",
        API,
        uri_encode(keyword),
        limit.clamp(1, 40)
    );
    let v = get_json_with_cookie(a, &mut cookie, &url, "https://search.bilibili.com/")?;
    let arr = v
        .pointer("/data/result")
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default();
    Ok(arr.iter().filter(|it| it.get("bvid").is_some()).map(song_from).collect())
}

fn video_referer(bvid: &str) -> String {
    format!("https://www.bilibili.com/video/{}", bvid)
}

/// Fetches the view info (`cid`, owner, duration...) needed by `playurl`.
fn view_info(a: &ureq::Agent, bvid: &str) -> Result<Value, String> {
    let url = format!("{}/x/web-interface/view?bvid={}", API, uri_encode(bvid));
    fetch_json(a, &url, &[("Referer", REF)])
        .map_err(|e| format!("B 站视频信息获取失败: {}", e))
}

fn cid_of(a: &ureq::Agent, song: &OnlineSong) -> Result<(String, Value), String> {
    let bvid = if song.id.is_empty() {
        song.extra_str("bvid")
    } else {
        song.id.clone()
    };
    if bvid.is_empty() {
        return Err("缺少 B 站视频编号".to_string());
    }
    let v = view_info(a, &bvid)?;
    let cid = v
        .pointer("/data/pages/0/cid")
        .and_then(|x| x.as_i64())
        .or_else(|| v.pointer("/data/cid").and_then(|x| x.as_i64()))
        .map(|x| x.to_string())
        .ok_or_else(|| "无法获取 B 站视频分 P 信息".to_string())?;
    Ok((cid, v))
}

fn quality_label(id: i64) -> &'static str {
    match id {
        120 => "4K",
        116 => "1080P60",
        112 => "1080P+",
        80 => "1080P",
        74 => "720P60",
        64 => "720P",
        32 => "480P",
        16 => "360P",
        _ => "清晰",
    }
}

/// Calls the playurl endpoint with DASH given, returning the stream candidates.
fn playurl_dash(a: &ureq::Agent, bvid: &str, cid: &str) -> Option<(Vec<(i64, String)>, Vec<(i64, String)>)> {
    let url = format!(
        "{}/x/player/playurl?fnval=16&qn=80&fourk=1&bvid={}&cid={}",
        API,
        uri_encode(bvid),
        cid
    );
    let v = fetch_json(a, &url, &[("Referer", &video_referer(bvid))]).ok()?;
    let dash = v.pointer("/data/dash")?;
    let pick = |arr: Option<&Value>| -> Vec<(i64, String)> {
        let mut out: Vec<(i64, String)> = Vec::new();
        if let Some(list) = arr.and_then(|x| x.as_array()) {
            for item in list {
                let id = item.get("id").and_then(|x| x.as_i64()).unwrap_or(0);
                let u = item
                    .get("baseUrl")
                    .or_else(|| item.get("base_url"))
                    .and_then(|x| x.as_str())
                    .unwrap_or("");
                if !u.is_empty() {
                    out.push((id, u.to_string()));
                }
            }
        }
        out.sort_by(|a, b| b.0.cmp(&a.0));
        out
    };
    let audio = pick(dash.get("audio"));
    let video = pick(dash.get("video"));
    if audio.is_empty() && video.is_empty() {
        None
    } else {
        Some((audio, video))
    }
}

/// Fallback with `fnval=1` which returns a single muxed MP4 stream.
fn playurl_durl(a: &ureq::Agent, bvid: &str, cid: &str) -> Option<String> {
    let url = format!(
        "{}/x/player/playurl?fnval=1&qn=64&platform=html5&high_quality=1&bvid={}&cid={}",
        API,
        uri_encode(bvid),
        cid
    );
    let v = fetch_json(a, &url, &[("Referer", &video_referer(bvid))]).ok()?;
    v.pointer("/data/durl/0/url")
        .and_then(|x| x.as_str())
        .map(|s| s.to_string())
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let bvid = if song.id.is_empty() {
        song.extra_str("bvid")
    } else {
        song.id.clone()
    };
    if bvid.is_empty() {
        return Err("缺少 B 站视频编号".to_string());
    }
    let (cid, _view) = cid_of(a, song)?;
    if let Some((audio, _video)) = playurl_dash(a, &bvid, &cid) {
        if let Some((id, url)) = audio.into_iter().next() {
            return Ok(DirectUrl {
                url,
                referer: video_referer(&bvid),
                ext: "m4a".to_string(),
                quality: format!("{} ({})", quality_label(id), "音频"),
                preview: false,
            });
        }
    }
    if let Some(url) = playurl_durl(a, &bvid, &cid) {
        return Ok(DirectUrl {
            url,
            referer: video_referer(&bvid),
            ext: "mp4".to_string(),
            quality: "高清 (视频音轨)".to_string(),
            preview: false,
        });
    }
    Err("B 站未能返回可播放的视频流（可能需要登录或该视频受限）".to_string())
}

pub fn avatar(a: &ureq::Agent, song: &OnlineSong) -> Result<Option<String>, String> {
    let mid = song.artist_id.trim();
    if !mid.is_empty() {
        let url = format!("{}/x/web-interface/card?mid={}", API, uri_encode(mid));
        if let Ok(v) = fetch_json(a, &url, &[("Referer", REF)]) {
            let face = v.pointer("/data/card/face").and_then(|x| x.as_str()).unwrap_or("");
            if !face.is_empty() {
                return Ok(Some(full_url(face)));
            }
        }
    }
    let bvid = if song.id.is_empty() {
        song.extra_str("bvid")
    } else {
        song.id.clone()
    };
    if !bvid.is_empty() {
        if let Ok(v) = view_info(a, &bvid) {
            let face = v.pointer("/data/owner/face").and_then(|x| x.as_str()).unwrap_or("");
            if !face.is_empty() {
                return Ok(Some(full_url(face)));
            }
        }
    }
    Ok(None)
}

pub fn mv_detail(a: &ureq::Agent, song: &OnlineSong, port: u16) -> Result<MvInfo, String> {
    let bvid = if song.id.is_empty() {
        song.extra_str("bvid")
    } else {
        song.id.clone()
    };
    if bvid.is_empty() {
        return Err("缺少 B 站视频编号".to_string());
    }
    let (cid, view) = cid_of(a, song)?;
    let data = view.get("data").cloned().unwrap_or(Value::Null);
    let title = data
        .get("title")
        .and_then(|x| x.as_str())
        .map(strip_tags)
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| song.title.clone());
    let artist = data
        .pointer("/owner/name")
        .and_then(|x| x.as_str())
        .unwrap_or(&song.artist)
        .to_string();
    let cover = data
        .get("pic")
        .and_then(|x| x.as_str())
        .map(full_url)
        .unwrap_or_else(|| song.cover.clone());
    let duration = data.get("duration").and_then(|x| x.as_u64()).unwrap_or(song.duration);
    let referer = video_referer(&bvid);
    let mut streams: Vec<MvStream> = Vec::new();

    if let Some((_audio, video)) = playurl_dash(a, &bvid, &cid) {
        for (id, url) in video {
            streams.push(MvStream {
                quality: quality_label(id).to_string(),
                url: proxify(port, url, &referer),
            });
        }
    }
    if let Some(url) = playurl_durl(a, &bvid, &cid) {
        if !streams.iter().any(|s| s.quality.contains("高清")) {
            streams.push(MvStream {
                quality: "高清".to_string(),
                url: proxify(port, url, &referer),
            });
        }
    }
    if streams.is_empty() {
        return Err("该视频暂无可用的视频流".to_string());
    }
    Ok(MvInfo {
        title,
        artist,
        cover,
        duration,
        streams,
    })
}
