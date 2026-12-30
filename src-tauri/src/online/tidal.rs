//! TIDAL 音源：官方 API（device-code OAuth 登录 + 目录搜索）。
//!
//! 登录采用 **设备码 OAuth**（与 musicdl 的 `TidalTvSession` 一致）：后端先
//! 请求 `device_authorization` 拿到用户码，弹出官方登录页（`link.tidal.com/{code}`），
//! 用户在其中登录后轮询 token 端点，最终返回 `access_token` 等凭据。
//! 搜索用官方 `api.tidalhifi.com`，需 `access_token` + `countryCode`。
//!
//! **播放不可行**：TIDAL 的音频流为加密 `vnd.tidal.bt`（需 AES 解密）或
//! DASH `mpd` 清单（需 N_m3u8DL-RE 下载），都无法在 webview 播放器中直接播放，
//! 因此 `resolve_url` 返回明确错误。
//!
//! 无任何平台特定代码，跨平台一致（弹窗用 Tauri 的 WebviewWindowBuilder）。

use super::{DirectUrl, OnlineSong};
use tauri::Manager;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

const AUTH_BASE: &str = "https://auth.tidal.com/v1/";
const API: &str = "https://api.tidal.com/v1";
const HIFIDB: &str = "https://api.tidalhifi.com/v1";
const SCOPE: &str = "r_usr+w_usr+w_sub";

/// TV 客户端凭据（musicdl / Tidal-Media-Downloader 内置的公开客户端）。
const CLIENT_ID: &str = "fX2JxdmntZWK0ixT";
const CLIENT_SECRET: &str = "1Nm5AfDAjxrgJFJbKNWLeAyKGVGmINuXPPLHVXAvxAg=";

// ---------------------------------------------------------------------------
// 凭据解析（Cookie 风格字符串：access_token=..; refresh_token=..; countryCode=..; userId=..; expiresAt=..）
// ---------------------------------------------------------------------------

fn field<'a>(pairs: &'a [(String, String)], key: &str) -> &'a str {
    pairs
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
        .unwrap_or("")
}

struct Session {
    access_token: String,
    country_code: String,
}

fn session_from_cred(cred: &str) -> Result<Session, String> {
    let pairs = super::parse_cookie_pairs(cred);
    let access_token = field(&pairs, "access_token").to_string();
    let country_code = field(&pairs, "countryCode").to_string();
    if access_token.is_empty() {
        return Err("TIDAL 需要先登录授权（账号管理 → 点击登录）".to_string());
    }
    if country_code.is_empty() {
        return Err("TIDAL 凭据缺少 countryCode，请重新登录".to_string());
    }
    Ok(Session {
        access_token,
        country_code,
    })
}

// ---------------------------------------------------------------------------
// 公开接口
// ---------------------------------------------------------------------------

pub fn search(
    a: &ureq::Agent,
    kw: &str,
    limit: usize,
    cred: &str,
) -> Result<Vec<OnlineSong>, String> {
    let sess = session_from_cred(cred)?;
    let url = format!(
        "{}/search?countryCode={}&limit={}&offset=0&query={}&types=TRACKS",
        HIFIDB,
        sess.country_code,
        limit.max(1).min(40),
        super::uri_encode(kw)
    );
    let auth = format!("Bearer {}", sess.access_token);
    let headers: Vec<(&str, &str)> = vec![
        ("Authorization", &auth),
        ("X-Tidal-Token", CLIENT_ID),
        ("Accept", "application/json"),
    ];
    let json = super::fetch_json(a, &url, &headers)?;
    Ok(parse_tracks(&json, limit))
}

pub fn resolve_url(
    _a: &ureq::Agent,
    _song: &OnlineSong,
    _cred: &str,
) -> Result<DirectUrl, String> {
    Err("TIDAL 音频流为加密（vnd.tidal.bt）或 DASH 清单，无法直接在播放器中播放；请改用其他音源".to_string())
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

// ---------------------------------------------------------------------------
// 解析
// ---------------------------------------------------------------------------

fn parse_tracks(v: &Value, limit: usize) -> Vec<OnlineSong> {
    let mut list = Vec::new();
    if let Some(items) = v.pointer("/tracks/items").and_then(|x| x.as_array()) {
        for item in items.iter().take(limit) {
            if let Some(s) = track_from(item) {
                list.push(s);
            }
        }
    }
    list
}

fn track_from(item: &Value) -> Option<OnlineSong> {
    let id = item
        .get("id")
        .and_then(|v| v.as_u64().map(|i| i.to_string()))
        .or_else(|| item.get("id").and_then(|v| v.as_str().map(|s| s.to_string())))?;
    let title = item.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let artist = item
        .get("artists")
        .and_then(|x| x.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|a| a.get("name").and_then(|n| n.as_str()))
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();
    let album = item
        .pointer("/album/title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let duration = item.get("duration").and_then(|v| v.as_u64()).unwrap_or(0);
    let cover = item
        .pointer("/album/cover")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let mut song = OnlineSong::new("tidal", id, title);
    song.artist = artist;
    song.album = album;
    song.duration = duration;
    song.cover = cover;
    song.ext = "mp3".to_string();
    song.free = true;
    Some(song)
}

// ---------------------------------------------------------------------------
// 设备码 OAuth 登录（Tauri 命令）
// ---------------------------------------------------------------------------

/// 设备码登录：打开官方登录弹窗，轮询 token，返回 Cookie 风格凭据字符串。
#[tauri::command]
pub async fn tidal_device_login(app: tauri::AppHandle) -> Result<String, String> {
    // 在独立线程中执行，避免 Windows 上同步调用导致死锁。
    tauri::async_runtime::spawn_blocking(move || run_device_login(app))
        .await
        .map_err(|e| e.to_string())?
}

fn run_device_login(app: tauri::AppHandle) -> Result<String, String> {
    let a = super::agent(8, 10);

    // 1) 设备授权：拿到 deviceCode + userCode。
    let auth_body = format!("client_id={}&scope={}", CLIENT_ID, SCOPE);
    let auth_json = super::post_form_json(
        &a,
        &format!("{}oauth2/device_authorization", AUTH_BASE),
        &[],
        &auth_body,
    )?;
    let device_code = auth_json
        .get("deviceCode")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "TIDAL 设备授权失败：缺少 deviceCode".to_string())?
        .to_string();
    let user_code = auth_json
        .get("userCode")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "TIDAL 设备授权失败：缺少 userCode".to_string())?
        .to_string();
    let user_login_url = format!("https://link.tidal.com/{}", user_code);

    // 2) 弹出官方登录窗口（跨平台 WebviewWindowBuilder + incognito）。
    let label = "qinyun-login-tidal";
    if let Some(old) = app.get_webview_window(label) {
        let _ = old.close();
    }
    let url = tauri::Url::parse(&user_login_url).map_err(|e| format!("TIDAL 登录地址无效: {}", e))?;
    let win = tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::External(url))
        .incognito(true)
        .title("TIDAL 登录")
        .inner_size(920.0, 720.0)
        .min_inner_size(720.0, 560.0)
        .build()
        .map_err(|e| format!("打开 TIDAL 登录窗口失败: {}", e))?;

    let closed = Arc::new(AtomicBool::new(false));
    let closed_flag = closed.clone();
    win.on_window_event(move |ev| {
        if matches!(ev, tauri::WindowEvent::CloseRequested { .. } | tauri::WindowEvent::Destroyed) {
            closed_flag.store(true, Ordering::SeqCst);
        }
    });

    // 3) 轮询 token 端点，直到授权完成。
    let token_body = format!(
        "client_id={}&device_code={}&client_secret={}&grant_type=urn:ietf:params:oauth:grant-type:device_code&scope={}",
        CLIENT_ID, device_code, CLIENT_SECRET, SCOPE
    );
    let token_url = format!("{}oauth2/token", AUTH_BASE);
    let deadline = Instant::now() + Duration::from_secs(300);
    let token_json = loop {
        if closed.load(Ordering::SeqCst) {
            let _ = win.close();
            return Err("已取消登录".to_string());
        }
        if Instant::now() >= deadline {
            let _ = win.close();
            return Err("TIDAL 登录超时，请重试".to_string());
        }
        match poll_token_once(&a, &token_url, &token_body) {
            Ok(v) => break v,
            Err(PollError::Pending) => std::thread::sleep(Duration::from_secs(2)),
            Err(PollError::SlowDown) => std::thread::sleep(Duration::from_secs(5)),
            Err(PollError::Fatal(e)) => {
                let _ = win.close();
                return Err(e);
            }
        }
    };

    let access_token = token_json
        .get("access_token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "TIDAL 登录失败：缺少 access_token".to_string())?
        .to_string();
    let refresh_token = token_json
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let expires_in = token_json
        .get("expires_in")
        .and_then(|v| v.as_u64())
        .unwrap_or(3600);

    // 4) 读取会话，取 userId + countryCode。
    let auth = format!("Bearer {}", access_token);
    let sess_headers: Vec<(&str, &str)> = vec![
        ("Authorization", &auth),
        ("X-Tidal-Token", CLIENT_ID),
        ("Accept", "application/json"),
    ];
    let sess = super::fetch_json(&a, &format!("{}/sessions", API), &sess_headers)?;
    let user_id = sess
        .get("userId")
        .and_then(|v| v.as_u64().map(|i| i.to_string()))
        .or_else(|| sess.get("userId").and_then(|v| v.as_str().map(|s| s.to_string())))
        .unwrap_or_default();
    let country_code = sess
        .get("countryCode")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if country_code.is_empty() {
        let _ = win.close();
        return Err("TIDAL 登录失败：未获取到 countryCode".to_string());
    }

    let _ = win.close();
    let expires_at = now_secs() + expires_in;
    Ok(format!(
        "access_token={}; refresh_token={}; countryCode={}; userId={}; expiresAt={}",
        access_token, refresh_token, country_code, user_id, expires_at
    ))
}

enum PollError {
    Pending,
    SlowDown,
    Fatal(String),
}

fn poll_token_once(
    a: &ureq::Agent,
    url: &str,
    body: &str,
) -> Result<Value, PollError> {
    let req = a
        .post(url)
        .set("Content-Type", "application/x-www-form-urlencoded")
        .set("Accept", "*/*");
    match req.send_string(body) {
        Ok(resp) => {
            let text = resp.into_string().unwrap_or_default();
            serde_json::from_str(text.trim()).map_err(|e| PollError::Fatal(format!("TIDAL 登录响应解析失败: {}", e)))
        }
        Err(ureq::Error::Status(code, resp)) => {
            let text = resp.into_string().unwrap_or_default();
            if code == 400 && text.contains("authorization_pending") {
                return Err(PollError::Pending);
            }
            if code == 400 && text.contains("slow_down") {
                return Err(PollError::SlowDown);
            }
            if code == 400 && text.contains("access_denied") {
                return Err(PollError::Fatal("TIDAL 登录被拒绝（access_denied）".to_string()));
            }
            if code == 400 && text.contains("expired_token") {
                return Err(PollError::Fatal("TIDAL 授权码已过期，请重试".to_string()));
            }
            Err(PollError::Fatal(format!("TIDAL 登录失败: HTTP {} {}", code, text)))
        }
        Err(e) => Err(PollError::Fatal(super::describe_err(e))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_search_response() {
        let json = serde_json::json!({
            "tracks": { "items": [
                { "id": 123, "title": "成都", "duration": 328,
                  "artists": [ { "name": "赵雷" } ],
                  "album": { "title": "无法长大", "cover": "https://x/c.jpg" } }
            ] }
        });
        let list = parse_tracks(&json, 5);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].title, "成都");
        assert_eq!(list[0].artist, "赵雷");
        assert_eq!(list[0].duration, 328);
        assert_eq!(list[0].source, "tidal");
    }

    #[test]
    fn session_requires_token_and_country() {
        assert!(session_from_cred("").is_err());
        assert!(session_from_cred("access_token=x").is_err());
        let s = session_from_cred("access_token=abc; countryCode=us").unwrap();
        assert_eq!(s.access_token, "abc");
        assert_eq!(s.country_code, "us");
    }

    #[test]
    #[ignore]
    fn tidal_live_search() {
        // 需先完成 TIDAL 登录拿到凭据，否则跳过。
        let a = super::super::agent(10, 15);
        let cred = std::env::var("TIDAL_CRED").unwrap_or_default();
        if cred.trim().is_empty() {
            eprintln!("TIDAL_CRED 未设置，跳过 live 搜索");
            return;
        }
        let list = search(&a, "成都", 5, &cred).expect("tidal search");
        assert!(!list.is_empty());
        println!(
            "tidal live: {} items, first = {} - {}",
            list.len(),
            list[0].title,
            list[0].artist
        );
    }
}
