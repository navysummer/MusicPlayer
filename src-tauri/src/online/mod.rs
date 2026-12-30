mod audius;
mod apple;
mod bilibili;
mod bodian;
mod buguyy;
mod ccmixter;
mod deezer;
mod fangpi;
mod fivesing;
mod fivesong;
mod fma;
mod gdstudio;
mod gequbao;
mod gequhai;
mod gequke;
mod heishan;
mod htqyy;
mod itunes;
mod jamendo;
mod jbsou;
mod jiosaavn;
pub mod login_window;
mod joox;
mod kkws;
mod kugou;
mod kuwo;
mod leedodo;
mod lizhi;
mod lrts;
mod mgmp3;
mod migu;
mod mitu;
mod moov;
mod mp3juice;
mod myfreemp3;
mod netease;
mod opengameart;
mod qianqian;
mod qingting;
mod qobuz;
mod qq;
mod soda;
mod sgogo;
mod soundcloud;
mod spotify;
mod streetvoice;
mod suno;
pub mod tidal;
mod tunehub;
mod twot58;
mod wikimediacommons;
mod xiageba;
mod xiaobai;
mod ximalaya;
mod xmfwav;
mod yinyuedao;
mod yinyueku;
mod youtube;

use crate::stream;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tauri::Emitter;

pub const UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

pub const SOURCES: [&str; 57] = ["netease", "kuwo", "migu", "qq", "kugou", "bilibili", "audius", "ccmixter", "deezer", "wikimediacommons", "bodian", "fivesing", "jiosaavn", "jamendo", "fma", "opengameart", "joox", "suno", "apple", "qobuz", "qianqian", "soundcloud", "youtube", "spotify", "moov", "streetvoice", "soda", "tidal", "ximalaya", "lizhi", "qingting", "lrts", "itunes", "jbsou", "xiaobai", "mp3juice", "tunehub", "gdstudio", "myfreemp3", "mitu", "buguyy", "mgmp3", "yinyueku", "gequhai", "gequke", "gequbao", "fangpi", "yinyuedao", "htqyy", "twot58", "leedodo", "sgogo", "xmfwav", "xiageba", "fivesong", "kkws", "heishan"];

// ---------------------------------------------------------------------------
// Data types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct OnlineSong {
    pub source: String,
    pub id: String,
    pub title: String,
    pub artist: String,
    pub artist_id: String,
    pub album: String,
    pub duration: u64,
    pub cover: String,
    pub ext: String,
    pub mv_id: String,
    pub mv_source: String,
    pub free: bool,
    pub extra: serde_json::Value,
}

impl OnlineSong {
    pub fn new(source: &str, id: impl Into<String>, title: impl Into<String>) -> Self {
        OnlineSong {
            source: source.to_string(),
            id: id.into(),
            title: title.into(),
            extra: serde_json::Value::Object(Default::default()),
            ..Default::default()
        }
    }

    pub fn extra_str(&self, key: &str) -> String {
        self.extra
            .get(key)
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, Default)]
pub struct DirectUrl {
    pub url: String,
    pub referer: String,
    pub ext: String,
    pub quality: String,
    pub preview: bool,
}

#[derive(Debug, Serialize)]
pub struct OnlineUrl {
    pub url: String,
    pub ext: String,
    pub quality: String,
    pub preview: bool,
    pub proxied: bool,
}

#[derive(Debug, Serialize)]
pub struct MvStream {
    pub quality: String,
    pub url: String,
}

#[derive(Debug, Serialize)]
pub struct MvInfo {
    pub title: String,
    pub artist: String,
    pub cover: String,
    pub duration: u64,
    pub streams: Vec<MvStream>,
}

#[derive(Debug, Serialize)]
pub struct PlaylistResult {
    pub source: String,
    pub name: String,
    pub cover: String,
    pub description: String,
    pub songs: Vec<OnlineSong>,
}

#[derive(Debug, Serialize)]
pub struct SourceError {
    pub source: String,
    pub message: String,
}

#[derive(Debug, Serialize)]
pub struct SearchResult {
    pub items: Vec<OnlineSong>,
    pub errors: Vec<SourceError>,
}

#[derive(Debug, Serialize)]
pub struct DownloadResult {
    pub path: String,
    pub lrc_path: Option<String>,
    pub cover_path: Option<String>,
    pub size: u64,
}

// ---------------------------------------------------------------------------
// HTTP helpers
// ---------------------------------------------------------------------------

pub fn agent(connect_s: u64, read_s: u64) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(connect_s))
        .timeout_read(Duration::from_secs(read_s))
        .user_agent(UA)
        .build()
}

pub fn describe_err(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, _) => format!("HTTP {}", code),
        ureq::Error::Transport(t) => format!("网络错误: {}", t),
    }
}

fn read_limited<R: Read>(mut reader: R, limit: u64) -> Result<String, String> {
    let mut buf = Vec::new();
    reader
        .by_ref()
        .take(limit)
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

pub fn fetch_bytes(agent: &ureq::Agent, url: &str, headers: &[(&str, &str)]) -> Result<Vec<u8>, String> {
    let mut req = agent.get(url);
    for (k, v) in headers {
        req = req.set(k, v);
    }
    match req.call() {
        Ok(resp) => {
            let mut buf = Vec::new();
            resp.into_reader()
                .take(64 * 1024 * 1024)
                .read_to_end(&mut buf)
                .map_err(|e| e.to_string())?;
            Ok(buf)
        }
        Err(e) => Err(describe_err(e)),
    }
}

pub fn fetch_text(agent: &ureq::Agent, url: &str, headers: &[(&str, &str)]) -> Result<String, String> {
    let mut req = agent.get(url).set("Accept", "*/*");
    for (k, v) in headers {
        req = req.set(k, v);
    }
    match req.call() {
        Ok(resp) => read_limited(resp.into_reader(), 32 * 1024 * 1024),
        Err(e) => Err(describe_err(e)),
    }
}

pub fn fetch_json(agent: &ureq::Agent, url: &str, headers: &[(&str, &str)]) -> Result<serde_json::Value, String> {
    let text = fetch_text(agent, url, headers)?;
    serde_json::from_str(text.trim()).map_err(|e| format!("响应解析失败: {}", e))
}

/// POST JSON body，返回响应文本。
pub fn post_json(
    agent: &ureq::Agent,
    url: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> Result<String, String> {
    let mut req = agent
        .post(url)
        .set("Content-Type", "application/json")
        .set("Accept", "*/*");
    for (k, v) in headers {
        req = req.set(k, v);
    }
    match req.send_string(body) {
        Ok(resp) => read_limited(resp.into_reader(), 32 * 1024 * 1024),
        Err(e) => Err(describe_err(e)),
    }
}

/// POST JSON body，解析为 JSON 值。
pub fn post_json_value(
    agent: &ureq::Agent,
    url: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> Result<serde_json::Value, String> {
    let text = post_json(agent, url, headers, body)?;
    serde_json::from_str(text.trim()).map_err(|e| format!("响应解析失败: {}", e))
}

pub fn post_form(
    agent: &ureq::Agent,
    url: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> Result<String, String> {
    let mut req = agent
        .post(url)
        .set("Content-Type", "application/x-www-form-urlencoded")
        .set("Accept", "*/*");
    for (k, v) in headers {
        req = req.set(k, v);
    }
    match req.send_string(body) {
        Ok(resp) => read_limited(resp.into_reader(), 32 * 1024 * 1024),
        Err(e) => Err(describe_err(e)),
    }
}

/// 简化 urljoin：base 形如 "https://host/"（以 / 结尾），path 为相对或绝对路径。
pub fn urljoin(base: &str, path: &str) -> String {
    if path.starts_with("http://") || path.starts_with("https://") {
        return path.to_string();
    }
    if path.starts_with('/') {
        let host = base.trim_end_matches('/');
        return format!("{}{}", host, path);
    }
    format!("{}{}", base.trim_end_matches('/'), path)
}

/// 跟随重定向，返回最终 URL（Range 请求，避免下载完整响应体）。
pub fn redirect_url(agent: &ureq::Agent, url: &str, headers: &[(&str, &str)]) -> Result<String, String> {
    let mut req = agent
        .get(url)
        .set("Accept", "*/*")
        .set("Range", "bytes=0-0");
    for (k, v) in headers {
        req = req.set(k, v);
    }
    match req.call() {
        Ok(resp) => Ok(resp.get_url().to_string()),
        Err(e) => Err(describe_err(e)),
    }
}

/// 轻量探测音频直链是否可用（Range 请求，检查响应不是 HTML/JSON）。
pub fn probe_audio(url: &str, headers: &[(&str, &str)]) -> bool {
    let a = agent(3, 4);
    let mut req = a.get(url).set("Accept", "*/*").set("Range", "bytes=0-0");
    for (k, v) in headers {
        req = req.set(k, v);
    }
    match req.call() {
        Ok(resp) => {
            let ct = resp.header("content-type").unwrap_or("").to_lowercase();
            !ct.contains("text/html") && !ct.contains("application/json")
        }
        Err(_) => false,
    }
}

pub fn post_form_json(
    agent: &ureq::Agent,
    url: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> Result<serde_json::Value, String> {
    let text = post_form(agent, url, headers, body)?;
    serde_json::from_str(text.trim()).map_err(|e| format!("响应解析失败: {}", e))
}

pub fn https(url: &str) -> String {
    if let Some(rest) = url.strip_prefix("http://") {
        format!("https://{}", rest)
    } else {
        url.to_string()
    }
}

pub fn ext_from_url(url: &str) -> String {
    let path = url.split('?').next().unwrap_or(url);
    let lower = path.to_lowercase();
    for ext in ["flac", "mp3", "m4a", "mp4", "aac", "ogg", "wav"] {
        if lower.ends_with(&format!(".{}", ext)) {
            return ext.to_string();
        }
    }
    // Migu style urls end with the extension behind url-encoded characters
    if lower.contains(".flac") {
        return "flac".to_string();
    }
    if lower.contains(".m4a") {
        return "m4a".to_string();
    }
    if lower.contains(".mp3") {
        return "mp3".to_string();
    }
    "mp3".to_string()
}

pub fn normalize_codec_ext(ext: &str) -> String {
    match ext.to_lowercase().as_str() {
        "flac" => "flac".into(),
        "mp3" => "mp3".into(),
        "m4a" | "aac" | "mp4" => "m4a".into(),
        "ogg" => "ogg".into(),
        _ => "mp3".into(),
    }
}

/// Parse a raw cookie/token string ("k=v; k2=v2" or newline-separated) into key/value pairs.
pub fn parse_cookie_pairs(s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for part in s.split([';', '\n', ',']) {
        let part = part.trim();
        if let Some(eq) = part.find('=') {
            let k = part[..eq].trim();
            let v = part[eq + 1..].trim();
            if !k.is_empty() {
                out.push((k.to_string(), v.to_string()));
            }
        }
    }
    out
}

/// Percent-decode a URL-encoded string（`%26` -> `&`、`%3D` -> `=`、`%XX` 一般情形）。
/// 不把 `+` 当作空格（酷狗用 encodeURIComponent，`+` 不被编码为空格）。
pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// 展开「复合 Cookie」为可匹配的键值对。
/// 酷狗的登录态存于一个名为 `KuGoo` 的复合 Cookie，其值为 URL 编码的
/// `a_id=..&KugooID=<userid>&t=<token>&NickName=..&UserName=..&Pic=..`。
/// 这里将其子字段拆成独立的键值对，使调用方可按 userid / token / nickname 等
/// 子键匹配与取用。返回原始键值对 + 展开后的子字段对。
pub fn expand_compound_pairs(pairs: &[(String, String)]) -> Vec<(String, String)> {
    let mut out = pairs.to_vec();
    for (k, v) in pairs {
        if k == "KuGoo" {
            for sub in percent_decode(v).split('&') {
                if let Some(eq) = sub.find('=') {
                    let sk = sub[..eq].trim();
                    let sv = sub[eq + 1..].trim();
                    if !sk.is_empty() {
                        out.push((sk.to_string(), sv.to_string()));
                    }
                }
            }
        }
    }
    out
}

/// Look up a per-source credential string from the optional credentials map.
pub fn cred_for<'a>(creds: &'a Option<serde_json::Value>, source: &str) -> &'a str {
    creds.as_ref()
        .and_then(|c| c.get(source))
        .and_then(|v| v.as_str())
        .unwrap_or("")
}

// ---------------------------------------------------------------------------
// Small MD5 (used for request signing)
// ---------------------------------------------------------------------------

pub mod md5 {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9,
        14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15,
        21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];

    pub fn hex(input: &[u8]) -> String {
        let mut msg = input.to_vec();
        let bit_len = (input.len() as u64).wrapping_mul(8);
        msg.push(0x80);
        while msg.len() % 64 != 56 {
            msg.push(0);
        }
        msg.extend_from_slice(&bit_len.to_le_bytes());

        let mut a0: u32 = 0x67452301;
        let mut b0: u32 = 0xefcdab89;
        let mut c0: u32 = 0x98badcfe;
        let mut d0: u32 = 0x10325476;

        for chunk in msg.chunks_exact(64) {
            let mut m = [0u32; 16];
            for (i, w) in m.iter_mut().enumerate() {
                *w = u32::from_le_bytes([
                    chunk[i * 4],
                    chunk[i * 4 + 1],
                    chunk[i * 4 + 2],
                    chunk[i * 4 + 3],
                ]);
            }
            let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
            for i in 0..64 {
                let (f, g) = match i / 16 {
                    0 => ((b & c) | (!b & d), i),
                    1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                    2 => (b ^ c ^ d, (3 * i + 5) % 16),
                    _ => (c ^ (b | !d), (7 * i) % 16),
                };
                let f = f.wrapping_add(a).wrapping_add(K[i]).wrapping_add(m[g]);
                a = d;
                d = c;
                c = b;
                b = b.wrapping_add(f.rotate_left(S[i]));
            }
            a0 = a0.wrapping_add(a);
            b0 = b0.wrapping_add(b);
            c0 = c0.wrapping_add(c);
            d0 = d0.wrapping_add(d);
        }
        let mut out = String::with_capacity(32);
        for v in [a0, b0, c0, d0] {
            for b in v.to_le_bytes() {
                out.push_str(&format!("{:02x}", b));
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------
// Minimal HTML/JS helpers (regex-based, no external parser)
// ---------------------------------------------------------------------------

/// Strip HTML tags from a fragment, trimming surrounding whitespace.
pub fn strip_tags_html(s: &str) -> String {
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

/// Extract the balanced JSON object behind `window.appData = ...` (either
/// `JSON.parse('...')` or a plain object literal).
pub fn extract_appdata(js: &str) -> Option<serde_json::Value> {
    let marker = "window.appData";
    let idx = js.find(marker)?;
    let rest = &js[idx + marker.len()..];
    let brace = rest.find('{')? + idx + marker.len();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    for (i, ch) in js[brace..].char_indices() {
        if in_str {
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
        } else {
            match ch {
                '"' => in_str = true,
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        let raw = &js[brace..brace + i + 1];
                        if let Ok(v) = serde_json::from_str(raw) {
                            return Some(v);
                        }
                        // JS single-quoted wrapper may escape inner quotes as \'
                        return serde_json::from_str(&raw.replace("\\'", "'")).ok();
                    }
                }
                _ => {}
            }
        }
    }
    None
}

/// Collect `window.NAME = value;` assignments plus any `window.appData` JSON
/// keys into a single map (appData keys take precedence).
pub fn extract_window_vars(js: &str) -> serde_json::Map<String, serde_json::Value> {
    let mut out = serde_json::Map::new();
    if let Some(app) = extract_appdata(js) {
        if let Some(obj) = app.as_object() {
            for (k, v) in obj {
                out.insert(k.clone(), v.clone());
            }
        }
    }
    let re_quoted =
        regex::Regex::new(r#"window\.(\w+)\s*=\s*(['"])(.*?)\2\s*;"#).unwrap();
    for caps in re_quoted.captures_iter(js) {
        out.insert(
            caps[1].to_string(),
            serde_json::Value::String(caps[3].to_string()),
        );
    }
    let re_num = regex::Regex::new(r#"window\.(\w+)\s*=\s*(-?\d+(?:\.\d+)?)\s*;"#).unwrap();
    for caps in re_num.captures_iter(js) {
        let name = caps[1].to_string();
        if !out.contains_key(&name) {
            if let Ok(n) = caps[2].parse::<i64>() {
                out.insert(name, serde_json::Value::Number(n.into()));
            }
        }
    }
    out
}

/// Return the inner HTML of the first `<table ... id="ID">...</table>`.
pub fn table_inner(html: &str, table_id: &str) -> String {
    let pattern = format!(
        r#"(?is)<table\b[^>]*id\s*=\s*["']{}["'][^>]*>(.*?)</table>"#,
        regex::escape(table_id)
    );
    if let Ok(re) = regex::Regex::new(&pattern) {
        if let Some(caps) = re.captures(html) {
            return caps[1].to_string();
        }
    }
    String::new()
}

/// Split a table's inner HTML into row fragments (`<tr ...>...</tr>`).
pub fn table_rows(inner: &str) -> Vec<String> {
    let re = regex::Regex::new(r"(?is)<tr\b[^>]*>(.*?)</tr>").unwrap();
    re.captures_iter(inner)
        .map(|c| c[1].to_string())
        .collect()
}

/// Extract the first value of a named HTML attribute from a fragment.
pub fn attr_value(frag: &str, name: &str) -> String {
    let pattern = format!(r#"(?i)\b{}\s*=\s*["']([^"']*)["']"#, regex::escape(name));
    if let Ok(re) = regex::Regex::new(&pattern) {
        if let Some(caps) = re.captures(frag) {
            return caps[1].to_string();
        }
    }
    String::new()
}

/// Find the first `<a ... href="...">text</a>` whose href matches `href_re`,
/// returning (full_href, inner_text).
pub fn first_anchor_by_href(frag: &str, href_re: &str) -> Option<(String, String)> {
    let pattern = format!(r#"(?is)<a\b[^>]*href=["']([^"']{})[^"']*["'][^>]*>(.*?)</a>"#, href_re);
    let re = regex::Regex::new(&pattern).ok()?;
    let caps = re.captures(frag)?;
    let text = strip_tags_html(&caps[2]);
    Some((caps[1].to_string(), text))
}

/// Split a table row into `<td ...>...</td>` cell fragments.
pub fn td_cells(row: &str) -> Vec<String> {
    let re = regex::Regex::new(r"(?is)<td\b[^>]*>(.*?)</td>").unwrap();
    re.captures_iter(row).map(|c| c[1].to_string()).collect()
}

/// Return the inner HTML of every `<div class="...">` whose class list contains `class`.
/// Uses a depth counter so nested divs are handled.
pub fn div_inner_all(html: &str, class: &str) -> Vec<String> {
    let mut out = Vec::new();
    let cls_re = regex::Regex::new(&format!(
        r#"(?i)\bclass\s*=\s*["'][^"']*\b{}\b[^"']*["']"#,
        regex::escape(class)
    ))
    .unwrap();
    let b = html.as_bytes();
    let n = b.len();
    let mut i = 0usize;
    while i < n {
        if i + 4 <= n && b[i..i + 4] == *b"<div" {
            let after = if i + 4 < n { b[i + 4] } else { b'>' };
            if after == b' ' || after == b'>' || after == b'/' {
                let mut end = i + 4;
                while end < n && b[end] != b'>' {
                    end += 1;
                }
                if end >= n {
                    break;
                }
                let open = &html[i..=end];
                let matched = cls_re.is_match(open);
                let mut depth = 1i32;
                let mut j = end + 1;
                let mut inner_end = n;
                while j < n {
                    if j + 4 <= n && b[j..j + 4] == *b"<div" {
                        let a = if j + 4 < n { b[j + 4] } else { b'>' };
                        if a == b' ' || a == b'>' || a == b'/' {
                            depth += 1;
                            j += 4;
                            continue;
                        }
                        j += 4;
                        continue;
                    }
                    if j + 6 <= n && b[j..j + 6] == *b"</div>" {
                        depth -= 1;
                        if depth == 0 {
                            inner_end = j;
                            break;
                        }
                        j += 6;
                        continue;
                    }
                    j += 1;
                }
                if matched {
                    out.push(html[end + 1..inner_end].to_string());
                }
                i = end + 1;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// Return the inner HTML of each direct `<div>` child of `inner` (depth 1).
pub fn child_divs(inner: &str) -> Vec<String> {
    let mut out = Vec::new();
    let b = inner.as_bytes();
    let n = b.len();
    let mut i = 0usize;
    while i < n {
        if i + 4 <= n && b[i..i + 4] == *b"<div" {
            let after = if i + 4 < n { b[i + 4] } else { b'>' };
            if after == b' ' || after == b'>' || after == b'/' {
                let mut end = i + 4;
                while end < n && b[end] != b'>' {
                    end += 1;
                }
                if end >= n {
                    break;
                }
                let mut depth = 1i32;
                let mut j = end + 1;
                let mut inner_end = n;
                while j < n {
                    if j + 4 <= n && b[j..j + 4] == *b"<div" {
                        let a = if j + 4 < n { b[j + 4] } else { b'>' };
                        if a == b' ' || a == b'>' || a == b'/' {
                            depth += 1;
                            j += 4;
                            continue;
                        }
                        j += 4;
                        continue;
                    }
                    if j + 6 <= n && b[j..j + 6] == *b"</div>" {
                        depth -= 1;
                        if depth == 0 {
                            inner_end = j;
                            break;
                        }
                        j += 6;
                        continue;
                    }
                    j += 1;
                }
                out.push(inner[end + 1..inner_end].to_string());
                i = end + 1;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// Capture the first numeric path segment matching `/seg/(\d+)` in `href`.
pub fn path_id(href: &str, seg: &str) -> String {
    let pattern = format!(r"/{}/\d+", regex::escape(seg));
    if let Ok(re) = regex::Regex::new(&pattern) {
        if let Some(caps) = re.captures(href) {
            if let Some(m) = caps.get(0) {
                if let Some(num) = m.as_str().split('/').last() {
                    return num.to_string();
                }
            }
        }
    }
    String::new()
}

// ---------------------------------------------------------------------------
// Per-source dispatch
// ---------------------------------------------------------------------------

fn search_one(
    source: &str,
    keyword: &str,
    limit: usize,
    creds: &Option<serde_json::Value>,
) -> Result<Vec<OnlineSong>, String> {
    let kw = keyword.trim();
    if kw.is_empty() {
        return Ok(vec![]);
    }
    let a = agent(5, 8);
    let mut list = match source {
        "netease" => netease::search(&a, kw, limit)?,
        "kuwo" => kuwo::search(&a, kw, limit)?,
        "migu" => migu::search(&a, kw, limit)?,
        "qq" => qq::search(&a, kw, limit)?,
        "kugou" => kugou::search(&a, kw, limit)?,
        "bilibili" => bilibili::search(&a, kw, limit)?,
        "audius" => audius::search(&a, kw, limit)?,
        "ccmixter" => ccmixter::search(&a, kw, limit)?,
        "deezer" => deezer::search(&a, kw, limit)?,
        "wikimediacommons" => wikimediacommons::search(&a, kw, limit)?,
        "bodian" => bodian::search(&a, kw, limit)?,
        "fivesing" => fivesing::search(&a, kw, limit)?,
        "jiosaavn" => jiosaavn::search(&a, kw, limit)?,
        "jamendo" => jamendo::search(&a, kw, limit, cred_for(creds, "jamendo"))?,
        "fma" => fma::search(&a, kw, limit)?,
        "opengameart" => opengameart::search(&a, kw, limit)?,
        "joox" => joox::search(&a, kw, limit)?,
        "suno" => suno::search(&a, kw, limit)?,
        "soda" => soda::search(&a, kw, limit)?,
        "youtube" => youtube::search(&a, kw, limit)?,
        "streetvoice" => streetvoice::search(&a, kw, limit)?,
        "spotify" => spotify::search(&a, kw, limit)?,
        "apple" => apple::search(&a, kw, limit)?,
        "tidal" => tidal::search(&a, kw, limit, cred_for(creds, "tidal"))?,
        "qobuz" => qobuz::search(&a, kw, limit)?,
        "soundcloud" => soundcloud::search(&a, kw, limit)?,
        "moov" => moov::search(&a, kw, limit, cred_for(creds, "moov"))?,
        "qianqian" => qianqian::search(&a, kw, limit)?,
        "ximalaya" => ximalaya::search(&a, kw, limit)?,
        "lizhi" => lizhi::search(&a, kw, limit)?,
        "qingting" => qingting::search(&a, kw, limit)?,
        "lrts" => lrts::search(&a, kw, limit)?,
        "itunes" => itunes::search(&a, kw, limit)?,
        "jbsou" => jbsou::search(&a, kw, limit)?,
        "xiaobai" => xiaobai::search(&a, kw, limit)?,
        "mp3juice" => mp3juice::search(&a, kw, limit)?,
        "tunehub" => tunehub::search(&a, kw, limit)?,
        "gdstudio" => gdstudio::search(&a, kw, limit)?,
        "myfreemp3" => myfreemp3::search(&a, kw, limit)?,
        "mitu" => mitu::search(&a, kw, limit)?,
        "buguyy" => buguyy::search(&a, kw, limit)?,
        "mgmp3" => mgmp3::search(&a, kw, limit)?,
        "yinyueku" => yinyueku::search(&a, kw, limit)?,
        "gequhai" => gequhai::search(&a, kw, limit)?,
        "gequke" => gequke::search(&a, kw, limit)?,
        "gequbao" => gequbao::search(&a, kw, limit)?,
        "fangpi" => fangpi::search(&a, kw, limit)?,
        "yinyuedao" => yinyuedao::search(&a, kw, limit)?,
        "htqyy" => htqyy::search(&a, kw, limit)?,
        "twot58" => twot58::search(&a, kw, limit)?,
        "leedodo" => leedodo::search(&a, kw, limit)?,
        "sgogo" => sgogo::search(&a, kw, limit)?,
        "xmfwav" => xmfwav::search(&a, kw, limit)?,
        "xiageba" => xiageba::search(&a, kw, limit)?,
        "fivesong" => fivesong::search(&a, kw, limit)?,
        "kkws" => kkws::search(&a, kw, limit)?,
        "heishan" => heishan::search(&a, kw, limit)?,
        _ => return Err(format!("未知搜索源: {}", source)),
    };
    list.truncate(limit.max(1));
    Ok(list)
}

pub fn resolve_song_url(song: &OnlineSong, creds: &Option<serde_json::Value>) -> Result<DirectUrl, String> {
    let a = agent(6, 10);
    match song.source.as_str() {
        "netease" => netease::resolve_url(&a, song, cred_for(creds, "netease")),
        "kuwo" => kuwo::resolve_url(&a, song),
        "migu" => migu::resolve_url(&a, song),
        "qq" => qq::resolve_url(&a, song, cred_for(creds, "qq")),
        "kugou" => kugou::resolve_url(&a, song, cred_for(creds, "kugou")),
        "bilibili" => bilibili::resolve_url(&a, song),
        "audius" => audius::resolve_url(&a, song),
        "ccmixter" => ccmixter::resolve_url(&a, song),
        "deezer" => deezer::resolve_url(&a, song),
        "wikimediacommons" => wikimediacommons::resolve_url(&a, song),
        "bodian" => bodian::resolve_url(&a, song),
        "fivesing" => fivesing::resolve_url(&a, song),
        "jiosaavn" => jiosaavn::resolve_url(&a, song),
        "jamendo" => jamendo::resolve_url(&a, song),
        "fma" => fma::resolve_url(&a, song),
        "opengameart" => opengameart::resolve_url(&a, song),
        "joox" => joox::resolve_url(&a, song),
        "suno" => suno::resolve_url(&a, song),
        "soda" => soda::resolve_url(&a, song),
        "youtube" => youtube::resolve_url(&a, song),
        "streetvoice" => streetvoice::resolve_url(&a, song),
        "spotify" => spotify::resolve_url(&a, song),
        "apple" => apple::resolve_url(&a, song, cred_for(creds, "apple")),
        "tidal" => tidal::resolve_url(&a, song, cred_for(creds, "tidal")),
        "qobuz" => qobuz::resolve_url(&a, song, cred_for(creds, "qobuz")),
        "soundcloud" => soundcloud::resolve_url(&a, song),
        "moov" => moov::resolve_url(&a, song, cred_for(creds, "moov")),
        "qianqian" => qianqian::resolve_url(&a, song, cred_for(creds, "qianqian")),
        "ximalaya" => ximalaya::resolve_url(&a, song),
        "lizhi" => lizhi::resolve_url(&a, song),
        "qingting" => qingting::resolve_url(&a, song, cred_for(creds, "qingting")),
        "lrts" => lrts::resolve_url(&a, song),
        "itunes" => itunes::resolve_url(&a, song),
        "jbsou" => jbsou::resolve_url(&a, song),
        "xiaobai" => xiaobai::resolve_url(&a, song),
        "mp3juice" => mp3juice::resolve_url(&a, song),
        "tunehub" => tunehub::resolve_url(&a, song),
        "gdstudio" => gdstudio::resolve_url(&a, song),
        "myfreemp3" => myfreemp3::resolve_url(&a, song),
        "mitu" => mitu::resolve_url(&a, song),
        "buguyy" => buguyy::resolve_url(&a, song),
        "mgmp3" => mgmp3::resolve_url(&a, song),
        "yinyueku" => yinyueku::resolve_url(&a, song),
        "gequhai" => gequhai::resolve_url(&a, song),
        "gequke" => gequke::resolve_url(&a, song),
        "gequbao" => gequbao::resolve_url(&a, song),
        "fangpi" => fangpi::resolve_url(&a, song),
        "yinyuedao" => yinyuedao::resolve_url(&a, song),
        "htqyy" => htqyy::resolve_url(&a, song),
        "twot58" => twot58::resolve_url(&a, song),
        "leedodo" => leedodo::resolve_url(&a, song),
        "sgogo" => sgogo::resolve_url(&a, song),
        "xmfwav" => xmfwav::resolve_url(&a, song),
        "xiageba" => xiageba::resolve_url(&a, song),
        "fivesong" => fivesong::resolve_url(&a, song),
        "kkws" => kkws::resolve_url(&a, song),
        "heishan" => heishan::resolve_url(&a, song),
        other => Err(format!("未知音源: {}", other)),
    }
}

fn source_lyric(song: &OnlineSong) -> Option<String> {
    let a = agent(5, 8);
    let res = match song.source.as_str() {
        "netease" => netease::lyric(&a, song),
        "kuwo" => kuwo::lyric(&a, song),
        "migu" => migu::lyric(&a, song),
        "qq" => qq::lyric(&a, song),
        "kugou" => kugou::lyric(&a, song),
        "bilibili" => Ok(None),
        "audius" => audius::lyric(&a, song),
        "ccmixter" => ccmixter::lyric(&a, song),
        "deezer" => deezer::lyric(&a, song),
        "wikimediacommons" => wikimediacommons::lyric(&a, song),
        "bodian" => bodian::lyric(&a, song),
        "fivesing" => fivesing::lyric(&a, song),
        "jiosaavn" => jiosaavn::lyric(&a, song),
        "jamendo" => jamendo::lyric(&a, song),
        "fma" => fma::lyric(&a, song),
        "opengameart" => opengameart::lyric(&a, song),
        "joox" => joox::lyric(&a, song),
        "suno" => suno::lyric(&a, song),
        "soda" => soda::lyric(&a, song),
        "youtube" => youtube::lyric(&a, song),
        "streetvoice" => streetvoice::lyric(&a, song),
        "spotify" => spotify::lyric(&a, song),
        "apple" => apple::lyric(&a, song),
        "tidal" => tidal::lyric(&a, song),
        "qobuz" => qobuz::lyric(&a, song),
        "soundcloud" => soundcloud::lyric(&a, song),
        "moov" => moov::lyric(&a, song),
        "qianqian" => qianqian::lyric(&a, song),
        "ximalaya" => ximalaya::lyric(&a, song),
        "lizhi" => lizhi::lyric(&a, song),
        "qingting" => qingting::lyric(&a, song),
        "lrts" => lrts::lyric(&a, song),
        "itunes" => itunes::lyric(&a, song),
        "jbsou" => jbsou::lyric(&a, song),
        "xiaobai" => xiaobai::lyric(&a, song),
        "mp3juice" => mp3juice::lyric(&a, song),
        "tunehub" => tunehub::lyric(&a, song),
        "gdstudio" => gdstudio::lyric(&a, song),
        "myfreemp3" => myfreemp3::lyric(&a, song),
        "mitu" => mitu::lyric(&a, song),
        "buguyy" => buguyy::lyric(&a, song),
        "mgmp3" => mgmp3::lyric(&a, song),
        "yinyueku" => yinyueku::lyric(&a, song),
        "gequhai" => gequhai::lyric(&a, song),
        "gequke" => gequke::lyric(&a, song),
        "gequbao" => gequbao::lyric(&a, song),
        "fangpi" => fangpi::lyric(&a, song),
        "yinyuedao" => yinyuedao::lyric(&a, song),
        "htqyy" => htqyy::lyric(&a, song),
        "twot58" => twot58::lyric(&a, song),
        "leedodo" => leedodo::lyric(&a, song),
        "sgogo" => sgogo::lyric(&a, song),
        "xmfwav" => xmfwav::lyric(&a, song),
        "xiageba" => xiageba::lyric(&a, song),
        "fivesong" => fivesong::lyric(&a, song),
        "kkws" => kkws::lyric(&a, song),
        "heishan" => heishan::lyric(&a, song),
        _ => Ok(None),
    };
    if let Ok(Some(text)) = res {
        if text.trim().len() > 8 {
            return Some(text);
        }
    }
    // Fallback: look up the same song on NetEase and use its lyric
    netease::fallback_lyric(&a, song)
}

fn source_avatar(song: &OnlineSong) -> Option<String> {
    let a = agent(5, 8);
    let res = match song.source.as_str() {
        "netease" => netease::avatar(&a, song),
        "kuwo" => kuwo::avatar(&a, song),
        "migu" => migu::avatar(&a, song),
        "qq" => qq::avatar(&a, song),
        "kugou" => kugou::avatar(&a, song),
        "bilibili" => bilibili::avatar(&a, song),
        "audius" => audius::avatar(&a, song),
        "ccmixter" => ccmixter::avatar(&a, song),
        "deezer" => deezer::avatar(&a, song),
        "wikimediacommons" => wikimediacommons::avatar(&a, song),
        "bodian" => bodian::avatar(&a, song),
        "fivesing" => fivesing::avatar(&a, song),
        "jiosaavn" => jiosaavn::avatar(&a, song),
        "jamendo" => jamendo::avatar(&a, song),
        "fma" => fma::avatar(&a, song),
        "opengameart" => opengameart::avatar(&a, song),
        "joox" => joox::avatar(&a, song),
        "suno" => suno::avatar(&a, song),
        "soda" => soda::avatar(&a, song),
        "youtube" => youtube::avatar(&a, song),
        "streetvoice" => streetvoice::avatar(&a, song),
        "spotify" => spotify::avatar(&a, song),
        "apple" => apple::avatar(&a, song),
        "tidal" => tidal::avatar(&a, song),
        "qobuz" => qobuz::avatar(&a, song),
        "soundcloud" => soundcloud::avatar(&a, song),
        "moov" => moov::avatar(&a, song),
        "qianqian" => qianqian::avatar(&a, song),
        "ximalaya" => ximalaya::avatar(&a, song),
        "lizhi" => lizhi::avatar(&a, song),
        "qingting" => qingting::avatar(&a, song),
        "lrts" => lrts::avatar(&a, song),
        "itunes" => itunes::avatar(&a, song),
        "jbsou" => jbsou::avatar(&a, song),
        "xiaobai" => xiaobai::avatar(&a, song),
        "mp3juice" => mp3juice::avatar(&a, song),
        "tunehub" => tunehub::avatar(&a, song),
        "gdstudio" => gdstudio::avatar(&a, song),
        "myfreemp3" => myfreemp3::avatar(&a, song),
        "mitu" => mitu::avatar(&a, song),
        "buguyy" => buguyy::avatar(&a, song),
        "mgmp3" => mgmp3::avatar(&a, song),
        "yinyueku" => yinyueku::avatar(&a, song),
        "gequhai" => gequhai::avatar(&a, song),
        "gequke" => gequke::avatar(&a, song),
        "gequbao" => gequbao::avatar(&a, song),
        "fangpi" => fangpi::avatar(&a, song),
        "yinyuedao" => yinyuedao::avatar(&a, song),
        "htqyy" => htqyy::avatar(&a, song),
        "twot58" => twot58::avatar(&a, song),
        "leedodo" => leedodo::avatar(&a, song),
        "sgogo" => sgogo::avatar(&a, song),
        "xmfwav" => xmfwav::avatar(&a, song),
        "xiageba" => xiageba::avatar(&a, song),
        "fivesong" => fivesong::avatar(&a, song),
        "kkws" => kkws::avatar(&a, song),
        "heishan" => heishan::avatar(&a, song),
        _ => Ok(None),
    };
    match res {
        Ok(Some(u)) if !u.is_empty() => Some(https(&u)),
        _ => {
            if !song.artist.trim().is_empty() && song.source != "netease" {
                netease::artist_pic_by_name(&a, &song.artist)
            } else {
                None
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Tauri commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn online_search(
    keyword: String,
    sources: Vec<String>,
    limit: Option<usize>,
    credentials: Option<serde_json::Value>,
) -> Result<SearchResult, String> {
    let limit = limit.unwrap_or(12).clamp(1, 40);
    let mut selected: Vec<String> = Vec::new();
    for s in sources {
        let key = s.trim().to_lowercase();
        if SOURCES.contains(&key.as_str()) && !selected.contains(&key) {
            selected.push(key);
        }
    }
    if selected.is_empty() {
        return Err("请至少选择一个搜索源".to_string());
    }

    tauri::async_runtime::spawn_blocking(move || {
        let mut handles = Vec::new();
        for src in selected.iter().cloned() {
            let kw = keyword.clone();
            let creds = credentials.clone();
            handles.push(std::thread::spawn(move || {
                let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    search_one(&src, &kw, limit, &creds)
                }));
                (src, res)
            }));
        }
        let mut items: Vec<OnlineSong> = Vec::new();
        let mut errors: Vec<SourceError> = Vec::new();
        for (src, res) in handles.into_iter().filter_map(|h| h.join().ok()) {
            match res {
                Ok(Ok(list)) => items.extend(list),
                Ok(Err(msg)) => errors.push(SourceError { source: src, message: msg }),
                Err(_) => errors.push(SourceError {
                    source: src,
                    message: "搜索时发生内部错误".to_string(),
                }),
            }
        }
        SearchResult { items, errors }
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn online_song_url(
    state: tauri::State<'_, crate::AppState>,
    song: OnlineSong,
    credentials: Option<serde_json::Value>,
) -> Result<OnlineUrl, String> {
    let port = crate::ensure_stream_port(&state)?;
    let direct = tauri::async_runtime::spawn_blocking(move || resolve_song_url(&song, &credentials))
        .await
        .map_err(|e| e.to_string())??;

    let referer = direct.referer.trim().to_string();
    let proxied = !referer.is_empty();
    let url = if proxied {
        stream::remote_url(port, &direct.url, &referer)
    } else {
        direct.url.clone()
    };
    Ok(OnlineUrl {
        url,
        ext: direct.ext,
        quality: direct.quality,
        preview: direct.preview,
        proxied,
    })
}

#[tauri::command]
pub async fn remote_stream_url(
    state: tauri::State<'_, crate::AppState>,
    url: String,
    referer: Option<String>,
) -> Result<String, String> {
    let port = crate::ensure_stream_port(&state)?;
    let ref_ = referer.unwrap_or_default();
    Ok(stream::remote_url(port, &url, &ref_))
}

#[tauri::command]
pub async fn online_lyric(song: OnlineSong) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || Ok(source_lyric(&song)))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn online_artist_avatar(song: OnlineSong) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || Ok(source_avatar(&song)))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn online_mv(
    state: tauri::State<'_, crate::AppState>,
    song: OnlineSong,
) -> Result<MvInfo, String> {
    let port = crate::ensure_stream_port(&state)?;
    tauri::async_runtime::spawn_blocking(move || resolve_mv(&song, port))
        .await
        .map_err(|e| e.to_string())?
}

fn proxify(port: u16, url: String, referer: &str) -> String {
    if referer.trim().is_empty() {
        url
    } else {
        stream::remote_url(port, &url, referer)
    }
}

fn resolve_mv(song: &OnlineSong, port: u16) -> Result<MvInfo, String> {
    let a = agent(6, 10);

    if song.source == "netease" && !song.mv_id.is_empty() {
        return netease::mv_detail(&a, &song.mv_id, port);
    }

    if song.source == "bilibili" {
        return bilibili::mv_detail(&a, song, port);
    }

    // Cross-source fallback: look the MV up on NetEase by "title artist"
    let kw = format!("{} {}", song.title.trim(), song.artist.trim());
    if let Ok(Some(mv_id)) = netease::search_mv(&a, &kw) {
        if let Ok(info) = netease::mv_detail(&a, &mv_id, port) {
            return Ok(info);
        }
    }
    Err("未找到这首歌的 MV（网易云与 B 站均无结果）".to_string())
}

// ---------------------------------------------------------------------------
// Playlist parsing
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn online_playlist(url: String) -> Result<PlaylistResult, String> {
    tauri::async_runtime::spawn_blocking(move || parse_playlist(&url))
        .await
        .map_err(|e| e.to_string())?
}

fn url_query_param(url: &str, key: &str) -> Option<String> {
    let query = url.split('?').nth(1)?;
    let query = query.split('#').next().unwrap_or(query);
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k.eq_ignore_ascii_case(key) {
                return Some(v.to_string());
            }
        }
    }
    None
}

fn path_segment_after(url: &str, marker: &str) -> Option<String> {
    let path = url.split('?').next().unwrap_or(url);
    let idx = path.find(marker)?;
    let rest = &path[idx + marker.len()..];
    let seg = rest.split('/').next()?;
    if seg.is_empty() {
        None
    } else {
        Some(seg.to_string())
    }
}

fn digits_only(s: &str) -> Option<String> {
    let d: String = s.trim().trim_end_matches('/').chars().filter(|c| c.is_ascii_digit()).collect();
    if d.is_empty() {
        None
    } else {
        Some(d)
    }
}

fn parse_playlist(url: &str) -> Result<PlaylistResult, String> {
    let raw = url.trim();
    if raw.is_empty() {
        return Err("请输入歌单链接".to_string());
    }
    // Plain numeric id -> NetEase playlist
    let lower = raw.to_lowercase();
    let a = agent(6, 12);

    if raw.chars().all(|c| c.is_ascii_digit()) {
        return netease::playlist(&a, raw, None);
    }

    if lower.contains("music.163.com") {
        let id = url_query_param(raw, "id")
            .and_then(|v| digits_only(&v))
            .or_else(|| path_segment_after(raw, "/playlist/").and_then(|v| digits_only(&v)))
            .ok_or_else(|| "未能从链接中识别网易云歌单 ID".to_string())?;
        return netease::playlist(&a, &id, None);
    }

    if lower.contains("y.qq.com") || lower.contains("qq.com") {
        let id = url_query_param(raw, "disstid")
            .and_then(|v| digits_only(&v))
            .or_else(|| path_segment_after(raw, "/playlist/").and_then(|v| digits_only(&v)))
            .or_else(|| path_segment_after(raw, "/taoge/").and_then(|v| digits_only(&v)))
            .ok_or_else(|| "未能从链接中识别 QQ 音乐歌单 ID".to_string())?;
        return qq::playlist(&a, &id);
    }

    if lower.contains("kuwo.cn") {
        let id = url_query_param(raw, "pid")
            .and_then(|v| digits_only(&v))
            .or_else(|| path_segment_after(raw, "/playlist_detail/").and_then(|v| digits_only(&v)))
            .or_else(|| path_segment_after(raw, "/playlist/").and_then(|v| digits_only(&v)))
            .ok_or_else(|| "未能从链接中识别酷我歌单 ID".to_string())?;
        return kuwo::playlist(&a, &id);
    }

    if lower.contains("bilibili.com") || lower.contains("b23.tv") {
        return Err("B 站暂不支持导入收藏夹/合集，请搜索视频直接播放".to_string());
    }
    Err("暂不支持该链接，可粘贴网易云、QQ 音乐或酷我歌单链接".to_string())
}

// ---------------------------------------------------------------------------
// Download
// ---------------------------------------------------------------------------

fn sanitize_filename(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if "/\\:*?\"<>|\0\r\n\t".contains(ch) || (ch as u32) < 0x20 {
            out.push('_');
        } else {
            out.push(ch);
        }
    }
    let trimmed = out.trim().trim_matches('.').trim().to_string();
    let mut result: String = trimmed.chars().take(120).collect();
    if result.is_empty() {
        result = "未命名曲目".to_string();
    }
    result
}

fn unique_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let mut candidate = dir.join(format!("{}.{}", stem, ext));
    let mut n = 1;
    while candidate.exists() {
        candidate = dir.join(format!("{} ({}).{}", stem, n, ext));
        n += 1;
    }
    candidate
}

#[tauri::command]
pub async fn online_download(
    app: tauri::AppHandle,
    song: OnlineSong,
    dir: String,
    credentials: Option<serde_json::Value>,
) -> Result<DownloadResult, String> {
    tauri::async_runtime::spawn_blocking(move || do_download(&app, &song, &dir, &credentials))
        .await
        .map_err(|e| e.to_string())?
}

fn emit_progress(app: &tauri::AppHandle, payload: serde_json::Value) {
    let _ = app.emit("download-progress", payload);
}

fn do_download(
    app: &tauri::AppHandle,
    song: &OnlineSong,
    dir: &str,
    creds: &Option<serde_json::Value>,
) -> Result<DownloadResult, String> {
    let dir_path = PathBuf::from(dir);
    if !dir_path.is_dir() {
        return Err(format!("下载目录不存在: {}", dir));
    }
    let base = if song.artist.trim().is_empty() {
        song.title.trim().to_string()
    } else {
        format!("{} - {}", song.title.trim(), song.artist.trim())
    };
    let stem = sanitize_filename(&base);

    let fail = |msg: String| -> Result<DownloadResult, String> {
        emit_progress(
            app,
            serde_json::json!({
                "source": song.source, "id": song.id, "title": song.title,
                "status": "error", "message": msg
            }),
        );
        Err(msg)
    };

    emit_progress(
        app,
        serde_json::json!({
            "source": song.source, "id": song.id, "title": song.title,
            "status": "resolving", "downloaded": 0, "total": 0
        }),
    );

    let direct = match resolve_song_url(song, creds) {
        Ok(d) => d,
        Err(e) => return fail(e),
    };
    let ext = if direct.ext.is_empty() {
        ext_from_url(&direct.url)
    } else {
        direct.ext.clone()
    };
    let ext = normalize_codec_ext(&ext);
    let save_path = unique_path(&dir_path, &stem, &ext);
    let stem = save_path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or(stem);

    let a = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(30))
        .user_agent(UA)
        .build();
    let mut req = a.get(&direct.url).set("Accept", "*/*");
    if !direct.referer.trim().is_empty() {
        req = req.set("Referer", direct.referer.trim());
    }
    let resp = match req.call() {
        Ok(r) => r,
        Err(e) => return fail(format!("下载失败: {}", describe_err(e))),
    };
    let total: u64 = resp
        .header("content-length")
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(0);
    let content_type = resp.header("content-type").unwrap_or("").to_lowercase();
    if content_type.contains("text/html") || content_type.contains("application/json") {
        return fail("下载地址返回的不是音频文件（可能需要会员权限）".to_string());
    }

    let mut reader = resp.into_reader();
    let mut file = match std::fs::File::create(&save_path) {
        Ok(f) => f,
        Err(e) => return fail(format!("无法创建文件: {}", e)),
    };
    use std::io::Write;
    let mut buf = vec![0u8; 64 * 1024];
    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now();
    emit_progress(
        app,
        serde_json::json!({
            "source": song.source, "id": song.id, "title": song.title,
            "status": "downloading", "downloaded": 0, "total": total, "path": save_path.to_string_lossy()
        }),
    );
    loop {
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => {
                let _ = file.flush();
                drop(file);
                let _ = std::fs::remove_file(&save_path);
                return fail(format!("下载中断: {}", e));
            }
        };
        if let Err(e) = file.write_all(&buf[..n]) {
            return fail(format!("写入文件失败: {}", e));
        }
        downloaded += n as u64;
        if last_emit.elapsed() >= Duration::from_millis(150) {
            last_emit = Instant::now();
            emit_progress(
                app,
                serde_json::json!({
                    "source": song.source, "id": song.id, "title": song.title,
                    "status": "downloading", "downloaded": downloaded, "total": total,
                    "path": save_path.to_string_lossy()
                }),
            );
        }
    }
    let _ = file.flush();
    drop(file);

    if downloaded == 0 {
        let _ = std::fs::remove_file(&save_path);
        return fail("下载内容为空".to_string());
    }

    // Lyric sidecar
    let mut lrc_path: Option<String> = None;
    if let Some(text) = source_lyric(song) {
        if !text.trim().is_empty() {
            let p = dir_path.join(format!("{}.lrc", stem));
            if std::fs::write(&p, text.as_bytes()).is_ok() {
                lrc_path = Some(p.to_string_lossy().to_string());
            }
        }
    }

    let result = DownloadResult {
        path: save_path.to_string_lossy().to_string(),
        lrc_path,
        cover_path: None,
        size: downloaded,
    };
    emit_progress(
        app,
        serde_json::json!({
            "source": song.source, "id": song.id, "title": song.title,
            "status": "done", "downloaded": downloaded, "total": total,
            "path": result.path
        }),
    );
    Ok(result)
}

/// Search helper shared by `online_search` consumers: fetch NetEase ID list by keyword.
pub fn netease_find_song_id(a: &ureq::Agent, keyword: &str) -> Option<String> {
    let kw = stream::uri_encode(keyword);
    let body = format!("s={}&type=1&limit=1&offset=0", kw);
    let v = post_form_json(
        a,
        "https://music.163.com/api/cloudsearch/pc",
        &[("Referer", "https://music.163.com/")],
        &body,
    )
    .ok()?;
    v.get("result")?
        .get("songs")?
        .as_array()?
        .first()?
        .get("id")?
        .as_i64()
        .map(|id| id.to_string())
}

// Re-export for convenience in submodules
pub use stream::uri_encode;

#[cfg(test)]
mod diag {
    use super::*;
    use std::io::Read;

    #[test]
    #[ignore]
    fn chengdu_duration() {
        let a = agent(6, 30);
        for src in ["netease", "kuwo"] {
            match search_one(src, "成都 赵雷", 5, &None) {
                Ok(list) => {
                    for s in list.iter().filter(|s| s.title.trim() == "成都").take(1) {
                        match resolve_song_url(s, &None) {
                            Ok(d) => {
                                let mut req = a.get(&d.url);
                                if !d.referer.is_empty() {
                                    req = req.set("Referer", &d.referer);
                                }
                                match req.call() {
                                    Ok(resp) => {
                                        let len = resp.header("content-length").map(|v| v.to_string());
                                        let mut reader = resp.into_reader();
                                        let mut buf = Vec::new();
                                        let _ = reader.read_to_end(&mut buf);
                                        println!(
                                            "BYTES src={} meta_dur={}s clen={:?} actual_bytes={} approx_s={:.1} preview={} url={}",
                                            src, s.duration, len, buf.len(),
                                            buf.len() as f64 / 16000.0, d.preview, &d.url[..d.url.len().min(80)]
                                        );
                                    }
                                    Err(e) => println!("FETCH src={} err={}", src, e),
                                }
                            }
                            Err(e) => println!("RESOLVE src={} err={}", src, e),
                        }
                    }
                }
                Err(e) => println!("SEARCH src={} err={}", src, e),
            }
        }
        // Inspect raw netease player/url response fields (trial detection signal).
        let u = "https://music.163.com/api/song/enhance/player/url?id=436514312&ids=%5B436514312%5D&br=320000";
        if let Ok(v) = fetch_json(&a, u, &[("Referer", "https://music.163.com/")]) {
            let x = v.get("data").and_then(|d| d.as_array()).and_then(|a| a.first()).cloned().unwrap_or(serde_json::Value::Null);
            println!(
                "RAW url={:?} fee={:?} payed={:?} freeTrialInfo={:?} size={:?} code={:?}",
                x.get("url").and_then(|u| u.as_str()).map(|u| u.len()),
                x.get("fee").and_then(|f| f.as_i64()),
                x.get("payed").and_then(|p| p.as_i64()),
                x.get("freeTrialInfo"),
                x.get("size").and_then(|s| s.as_i64()),
                v.get("code").and_then(|c| c.as_i64()),
            );
        }
    }
}

#[cfg(test)]
mod smoke {
    use super::*;

    #[test]
    #[ignore]
    fn online_smoke() {
        let items = search_one("netease", "晴天", 3, &None).unwrap();
        assert!(!items.is_empty(), "netease search empty");
        println!("netease[0] = {:?}", items[0]);
        let direct = resolve_song_url(&items[0], &None);
        println!("netease url = {:?}", direct.as_ref().map(|d| (&d.url, &d.quality, d.preview)));
        println!("netease lyric len = {:?}", source_lyric(&items[0]).map(|t| t.len()));
        println!("netease avatar = {:?}", source_avatar(&items[0]));
        println!("netease mv = {:?}", resolve_mv(&items[0], 0).map(|m| (m.title, m.streams.len())));

        for src in ["kuwo", "migu", "qq", "kugou", "bilibili"] {
            match search_one(src, "晴天", 3, &None) {
                Ok(list) => {
                    println!("{} search ok: {} items", src, list.len());
                    if let Some(first) = list.first() {
                        println!("  first = {} - {} ({})", first.title, first.artist, first.id);
                        match resolve_song_url(first, &None) {
                            Ok(d) => println!("  url = {} [{}] preview={}", &d.url[..d.url.len().min(90)], d.quality, d.preview),
                            Err(e) => println!("  url err = {}", e),
                        }
                        println!("  lyric len = {:?}", source_lyric(first).map(|t| t.len()));
                        println!("  avatar = {:?}", source_avatar(first));
                    }
                }
                Err(e) => println!("{} search err: {}", src, e),
            }
        }

        if let Ok(list) = search_one("bilibili", "晴天 周杰伦", 2, &None) {
            if let Some(first) = list.first() {
                println!("bili mv = {:?}", resolve_mv(first, 12345).map(|m| (m.title, m.streams.len(), m.streams.first().map(|s| s.url.clone()))));
            }
        }
    }

    #[test]
    #[ignore]
    fn online_smoke_international() {
        for src in ["audius", "ccmixter", "deezer", "wikimediacommons", "bodian", "fivesing", "jiosaavn", "jamendo", "fma", "opengameart", "joox", "suno", "apple", "qobuz", "soundcloud", "youtube", "spotify", "moov", "streetvoice", "soda", "tidal"] {
            match search_one(src, "hello", 3, &None) {
                Ok(list) => {
                    println!("{} search ok: {} items", src, list.len());
                    if let Some(first) = list.first() {
                        println!("  first = {} - {} ({})", first.title, first.artist, first.id);
                        match resolve_song_url(first, &None) {
                            Ok(d) => println!("  url = {} [{}] preview={}", &d.url[..d.url.len().min(80)], d.quality, d.preview),
                            Err(e) => println!("  url err = {}", e),
                        }
                        println!("  avatar = {:?}", source_avatar(first));
                    }
                }
                Err(e) => println!("{} search err: {}", src, e),
            }
        }
    }
}

#[cfg(test)]
mod smoke_proxy {
    use super::*;
    use std::io::Read;

    #[test]
    #[ignore]
    fn bilibili_proxy_stream() {
        // Live streaming through the local /remote proxy for a referer-gated Bilibili CDN url.
        let list = search_one("bilibili", "晴天 周杰伦", 2, &None).unwrap();
        let first = list.first().expect("bilibili result");
        let direct = resolve_song_url(first, &None).expect("resolve bilibili audio url");
        let mut server = crate::stream::StreamServer::new();
        let port = server.start().unwrap();
        let url = stream::remote_url(port, &direct.url, &direct.referer);
        let a = agent(5, 15);
        let resp = a.get(&url).call().expect("proxy request");
        let status = resp.status();
        let ctype = resp.header("content-type").unwrap_or("").to_string();
        let mut buf = [0u8; 64];
        let mut reader = resp.into_reader();
        let n = reader.read(&mut buf).expect("read proxy body");
        println!("proxy status={} ctype={} first={} bytes", status, ctype, n);
        assert_eq!(status, 200);
        assert!(n > 0, "proxy returned empty body");
        assert!(!ctype.contains("html"), "proxy returned html: {}", ctype);
        server.stop();
    }
}
