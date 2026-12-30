use super::*;
use serde_json::Value;
use std::time::{SystemTime, UNIX_EPOCH};

// Kugou Android (IS_LITE) signing constants, mirrored from musicdl kugouutils.py.
const SIGNATURE_ANDROID_SECRET: &str = "LnT6xpN3khm36zse0QzvmgTZ3waWdRSA";
const SIGN_KEY_SECRET: &str = "185672dd44712f60bb1736df5a377e82";
const APPID: u32 = 3116;
const CLIENTVER: u32 = 11440;

fn random_string(n: usize) -> String {
    let chars = b"1234567890ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut x = nanos;
    let mut out = String::with_capacity(n);
    for _ in 0..n {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        out.push(chars[(x as usize) % chars.len()] as char);
    }
    out
}

fn calculatemid(seed: &str) -> String {
    let hex = md5::hex(seed.as_bytes());
    u128::from_str_radix(&hex, 16).unwrap_or(0).to_string()
}

fn get_cookie<'a>(cookies: &'a [(String, String)], keys: &[&str]) -> String {
    for (k, v) in cookies {
        if keys.contains(&k.as_str()) && !v.is_empty() {
            return v.clone();
        }
    }
    String::new()
}

fn song_from_list(v: &Value) -> OnlineSong {
    let hash = v.get("FileHash").and_then(|x| x.as_str()).unwrap_or("");
    let mut s = OnlineSong::new("kugou", hash, v.get("SongName").and_then(|x| x.as_str()).unwrap_or(""));
    // Highlighted names may contain <em> tags
    s.title = strip_tags(&s.title);
    s.artist = strip_tags(v.get("SingerName").and_then(|x| x.as_str()).unwrap_or(""));
    s.album = strip_tags(v.get("AlbumName").and_then(|x| x.as_str()).unwrap_or(""));
    s.duration = v.get("Duration").and_then(|x| x.as_u64()).unwrap_or(0);
    let img = v
        .get("Image")
        .and_then(|x| x.as_str())
        .or_else(|| v.pointer("/trans_param/union_cover").and_then(|x| x.as_str()))
        .unwrap_or("");
    if !img.is_empty() {
        s.cover = img.replace("{size}", "400");
    }
    let pay = v.get("PayType").and_then(|x| x.as_i64()).unwrap_or(0);
    s.free = pay == 0;
    let hq = v.get("HQFileHash").and_then(|x| x.as_str()).unwrap_or("");
    let sq = v.get("SQFileHash").and_then(|x| x.as_str()).unwrap_or("");
    s.extra = serde_json::json!({
        "hash": hash,
        "hq_hash": hq,
        "sq_hash": sq,
        "album_id": v.get("AlbumID").and_then(|x| x.as_str()).unwrap_or(""),
        "mv_hash": v.get("MvHash").and_then(|x| x.as_str()).unwrap_or(""),
    });
    s
}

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
    out
}

pub fn search(a: &ureq::Agent, keyword: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let url = format!(
        "https://songsearch.kugou.com/song_search_v2?format=json&keyword={}&page=1&pagesize={}&platform=WebFilter",
        uri_encode(keyword),
        limit
    );
    let v = fetch_json(a, &url, &[]).map_err(|e| format!("酷狗搜索失败: {}", e))?;
    let arr = v
        .pointer("/data/lists")
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default();
    Ok(arr.iter().map(song_from_list).collect())
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong, cred: &str) -> Result<DirectUrl, String> {
    let hash = song.extra_str("hash");
    let hash = if hash.is_empty() { song.id.clone() } else { hash };
    if hash.is_empty() {
        return Err("缺少酷狗歌曲 Hash".to_string());
    }
    let hash = hash.to_lowercase();

    // Login cookies (userid / token / dfid) unlock paid tracks; without them most
    // songs return an empty URL. Anonymous requests still work for free tracks.
    // 酷狗的登录态常存于复合 Cookie `KuGoo`（a_id=..&KugooID=<userid>&t=<token>），
    // 这里先展开它，再按子键匹配，兼容只含 KuGoo 的凭据字符串。
    let cookies = crate::online::expand_compound_pairs(&parse_cookie_pairs(cred));
    let token = get_cookie(&cookies, &["token", "t"]);
    let userid = get_cookie(&cookies, &["userid", "KugooID"]);
    let dfid_from_cookie = get_cookie(&cookies, &["dfid"]);

    // Device identity: a fresh mid per request (mirrors musicdl initdevice).
    let guid = random_string(32);
    let mid = calculatemid(&guid);
    let dfid = if dfid_from_cookie.is_empty() { random_string(24) } else { dfid_from_cookie };
    let clienttime = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let album_id = song.extra_str("album_id");

    // Build the full param set in the same order as musicdl getsongurl.
    let mut params: Vec<(String, String)> = vec![
        ("dfid".into(), dfid.clone()),
        ("mid".into(), mid.clone()),
        ("uuid".into(), "-".into()),
        ("appid".into(), APPID.to_string()),
        ("clientver".into(), CLIENTVER.to_string()),
        ("clienttime".into(), clienttime.to_string()),
        ("album_id".into(), album_id),
        ("area_code".into(), "1".into()),
        ("hash".into(), hash.clone()),
        ("ssa_flag".into(), "is_fromtrack".into()),
        ("version".into(), "11436".into()),
        ("page_id".into(), "967177915".into()),
        ("quality".into(), "128".into()),
        ("album_audio_id".into(), "0".into()),
        ("behavior".into(), "play".into()),
        ("pid".into(), "411".into()),
        ("cmd".into(), "26".into()),
        ("pidversion".into(), "3001".into()),
        ("IsFreePart".into(), "0".into()),
        ("ppage_id".into(), "356753938,823673182,967485191".into()),
        ("cdnBackup".into(), "1".into()),
        ("kcard".into(), "0".into()),
        ("module".into(), String::new()),
    ];
    if !token.is_empty() {
        params.push(("token".into(), token));
    }
    if !userid.is_empty() {
        params.push(("userid".into(), userid.clone()));
    }

    // encrypt_key: key = md5(hash + secret + appid + mid + (userid or 0))
    let key_input = format!("{}{}{}{}{}", hash, SIGN_KEY_SECRET, APPID, mid, if userid.is_empty() { "0" } else { &userid });
    let key = md5::hex(key_input.as_bytes());
    params.push(("key".into(), key));

    // signature = md5(secret + sorted_k=v + "" + secret)
    params.sort_by(|a, b| a.0.cmp(&b.0));
    let params_string = params
        .iter()
        .map(|(k, v)| format!("{}={}", k, v))
        .collect::<Vec<_>>()
        .join("");
    let signature_input = format!("{}{}{}", SIGNATURE_ANDROID_SECRET, params_string, SIGNATURE_ANDROID_SECRET);
    let signature = md5::hex(signature_input.as_bytes());
    params.push(("signature".into(), signature));

    let qs = params
        .iter()
        .map(|(k, v)| format!("{}={}", k, uri_encode(v)))
        .collect::<Vec<_>>()
        .join("&");
    let url = format!("https://gateway.kugou.com/v5/url?{}", qs);

    let clienttime_str = clienttime.to_string();
    let headers = [
        ("x-router", "trackercdn.kugou.com"),
        ("User-Agent", "Android15-1070-11083-46-0-DiscoveryDRADProtocol-wifi"),
        ("dfid", dfid.as_str()),
        ("clienttime", clienttime_str.as_str()),
        ("mid", mid.as_str()),
    ];
    let v = fetch_json(a, &url, &headers).map_err(|e| format!("酷狗播放地址解析失败: {}", e))?;
    let play = v
        .get("url")
        .and_then(|x| x.as_str())
        .or_else(|| v.get("backupUrl").and_then(|x| x.as_str()))
        .unwrap_or("");
    if play.is_empty() {
        return Err("酷狗音源未返回播放地址（未登录或该歌曲受会员/版权限制），请切换其他搜索源".to_string());
    }
    let ext = ext_from_url(play);
    Ok(DirectUrl {
        url: play.to_string(),
        referer: "https://www.kugou.com/".to_string(),
        ext,
        quality: "高品质".to_string(),
        preview: false,
    })
}

pub fn lyric(a: &ureq::Agent, song: &OnlineSong) -> Result<Option<String>, String> {
    let hash = song.extra_str("hash");
    let hash = if hash.is_empty() { song.id.clone() } else { hash };
    if hash.is_empty() {
        return Ok(None);
    }
    let duration_ms = song.duration * 1000;
    let url = format!(
        "https://krcs.kugou.com/search?ver=1&man=yes&client=mobi&keyword=&duration={}&hash={}",
        duration_ms, hash
    );
    let v = fetch_json(a, &url, &[])?;
    let c = v.pointer("/candidates/0").cloned().unwrap_or(Value::Null);
    let id = c.get("id").and_then(|x| x.as_str()).or_else(|| c.get("id").and_then(|x| x.as_i64()).map(|_| "")).unwrap_or("");
    let id = if id.is_empty() {
        c.get("id").and_then(|x| x.as_i64()).map(|x| x.to_string()).unwrap_or_default()
    } else {
        id.to_string()
    };
    let key = c.get("accesskey").and_then(|x| x.as_str()).unwrap_or("");
    if id.is_empty() || key.is_empty() {
        return Ok(None);
    }
    let dl = format!(
        "https://lyrics.kugou.com/download?ver=1&client=pc&id={}&accesskey={}&fmt=lrc&charset=utf8",
        uri_encode(&id),
        uri_encode(key)
    );
    let dv = fetch_json(a, &dl, &[])?;
    let content = dv.get("content").and_then(|x| x.as_str()).unwrap_or("");
    if content.is_empty() {
        return Ok(None);
    }
    let bytes = decode_b64(content);
    let text = String::from_utf8_lossy(&bytes).into_owned();
    if text.trim().is_empty() {
        Ok(None)
    } else {
        Ok(Some(text))
    }
}

fn decode_b64(input: &str) -> Vec<u8> {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut lookup = [255u8; 256];
    for (i, c) in TABLE.iter().enumerate() {
        lookup[*c as usize] = i as u8;
    }
    let mut out = Vec::new();
    let mut buf = 0u32;
    let mut bits = 0u32;
    for b in input.bytes() {
        if b == b'=' {
            break;
        }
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

pub fn avatar(_a: &ureq::Agent, _song: &OnlineSong) -> Result<Option<String>, String> {
    Ok(None)
}
