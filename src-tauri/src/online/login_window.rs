//! 官方登录页弹窗：在子 webview 中打开音源官方登录页，用户在其中完成登录后，
//! 自动捕获该站点（含 HttpOnly / secure）的 Cookie 并返回，供前端保存为凭据。
//!
//! 仅适用于通过「登录后设置 Cookie」来解锁完整播放的音源（网易云 / QQ / 酷狗 /
//! Apple Music / Moov）。Jamendo 的凭据是开发者 client_id（API 密钥），并非登录
//! Cookie，不在此列。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tauri::{Manager, WebviewUrl, WindowEvent};

struct LoginSpec {
    /// 官方登录页地址（用户在此完成登录）。
    login_url: &'static str,
    /// 用于读取 Cookie 的站点地址（必须与 Cookie 的 domain 匹配）。
    cookie_url: &'static str,
    /// 登录成功后必然出现的关键 Cookie 分组：每一组内至少出现一个非空 Cookie，
    /// 且所有分组都满足，才视为已登录。这样可容忍不同登录方式设置的不同 Cookie 名。
    key_groups: &'static [&'static [&'static str]],
    title: &'static str,
}

impl LoginSpec {
    fn for_source(source: &str) -> Option<LoginSpec> {
        match source {
            "netease" => Some(LoginSpec {
                login_url: "https://music.163.com/#/login",
                cookie_url: "https://music.163.com/",
                key_groups: &[&["MUSIC_U"]],
                title: "网易云音乐登录",
            }),
            "qq" => Some(LoginSpec {
                login_url: "https://y.qq.com/",
                cookie_url: "https://y.qq.com/",
                // QQ 音乐 web 登录后会在 .qq.com 上设置 uin / skey / p_skey / qqmusic_key。
                // 取用户标识与登录密钥两组，任一组内的多个候选名出现其一即可。
                key_groups: &[&["uin", "musicid"], &["qqmusic_key", "musickey"]],
                title: "QQ 音乐登录",
            }),
            // 酷狗的登录态存于复合 Cookie `KuGoo`（值形如 a_id=..&KugooID=<userid>&t=<token>&NickName=..）。
            // effective_cookie_pairs 会把它拆成子字段，因此按子键 KugooID / t 判定；
            // 同时兼容可能存在的独立 userid / token Cookie。
            "kugou" => Some(LoginSpec {
                login_url: "https://www.kugou.com/",
                cookie_url: "https://www.kugou.com/",
                key_groups: &[&["KugooID", "userid"], &["t", "token"]],
                title: "酷狗音乐登录",
            }),
            // Apple Music web 登录后会在 .music.apple.com 上设置 media-user-token
            //（媒体用户 token，用于解锁完整曲目的 HLS 播放）。
            "apple" => Some(LoginSpec {
                login_url: "https://music.apple.com/",
                cookie_url: "https://music.apple.com/",
                key_groups: &[&["media-user-token"]],
                title: "Apple Music 登录",
            }),
            // Moov（香港）：登录后会在 moov.hk 上设置 MOOVUUID（设备 ID）与
            // MTGSESSIONID（VIP 会话）。两者须成对捕获：播放 API 会校验会话绑定的
            // 设备 ID，故要求同时出现两个 Cookie 才视为已登录。
            "moov" => Some(LoginSpec {
                login_url: "https://moov.hk/",
                cookie_url: "https://moov.hk/",
                key_groups: &[&["MOOVUUID"], &["MTGSESSIONID"]],
                title: "Moov 登录",
            }),
            _ => None,
        }
    }
}

/// 提取 Cookie 列表中的有效键值对：普通 Cookie 原样保留；酷狗的复合 Cookie `KuGoo`
/// 会再展开成 userid / token / nickname 等子字段（见 expand_compound_pairs）。
fn effective_cookie_pairs(cookies: &[tauri::webview::Cookie]) -> Vec<(String, String)> {
    let base: Vec<(String, String)> = cookies
        .iter()
        .filter(|c| !c.value().is_empty())
        .map(|c| (c.name().to_string(), c.value().to_string()))
        .collect();
    crate::online::expand_compound_pairs(&base)
}

/// 判断 Cookie 列表是否满足某个音源的登录要求（所有分组各至少命中一个非空 Cookie）。
fn cookies_logged_in(cookies: &[tauri::webview::Cookie], spec: &LoginSpec) -> bool {
    let pairs = effective_cookie_pairs(cookies);
    spec.key_groups.iter().all(|group| {
        group
            .iter()
            .any(|name| pairs.iter().any(|(k, v)| k == *name && !v.is_empty()))
    })
}

/// 打开指定音源的官方登录页弹窗，等待用户登录，返回拼接的 Cookie 字符串。
#[tauri::command]
pub async fn online_login_window(
    app: tauri::AppHandle,
    source: String,
) -> Result<String, String> {
    let spec = LoginSpec::for_source(&source)
        .ok_or_else(|| format!("音源 {} 暂不支持通过官方登录页获取凭据", source))?;
    // 在独立线程中创建窗口并轮询 Cookie，避免 Windows 上同步调用导致死锁。
    tauri::async_runtime::spawn_blocking(move || run_login_window(app, source, spec))
        .await
        .map_err(|e| e.to_string())?
}

fn run_login_window(app: tauri::AppHandle, source: String, spec: LoginSpec) -> Result<String, String> {
    let label = format!("qinyun-login-{}", source);
    // 若同名登录窗口已存在，先关闭，避免 label 冲突。
    if let Some(old) = app.get_webview_window(&label) {
        let _ = old.close();
    }

    let cookie_url =
        tauri::Url::parse(spec.cookie_url).map_err(|e| format!("Cookie 地址无效: {}", e))?;
    // 使用独立的临时（incognito）Cookie 存储：每次登录窗口都是全新的、未登录状态，
    // 不会读到持久化存储中残留的旧登录 Cookie，从而彻底避免“退出后再登录自动登录”。
    // 实测验证：incognito 存储中的 Cookie 仍可通过 cookies_for_url 正常读取。
    let win = tauri::WebviewWindowBuilder::new(
        &app,
        &label,
        WebviewUrl::External(cookie_url.clone()),
    )
    .incognito(true)
    .title(spec.title)
    .inner_size(920.0, 720.0)
    .min_inner_size(720.0, 560.0)
    .build()
    .map_err(|e| format!("打开登录窗口失败: {}", e))?;

    // 用户手动关闭窗口 → 视为取消登录。
    let closed = Arc::new(AtomicBool::new(false));
    let closed_flag = closed.clone();
    win.on_window_event(move |ev| {
        if matches!(ev, WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed) {
            closed_flag.store(true, Ordering::SeqCst);
        }
    });

    // incognito 存储本身是全新的，无需清理残留 Cookie，直接跳转登录页。
    let login_url =
        tauri::Url::parse(spec.login_url).map_err(|e| format!("登录地址无效: {}", e))?;
    let _ = win.navigate(login_url);

    let deadline = Instant::now() + Duration::from_secs(300);

    loop {
        if closed.load(Ordering::SeqCst) {
            return Err("已取消登录".to_string());
        }
        if Instant::now() >= deadline {
            let _ = win.close();
            return Err("登录超时，请重试".to_string());
        }

        // 使用 win.cookies() 读取整个 Cookie 存储（含所有域），而非 cookies_for_url。
        // 后者按「Cookie.domain == URL.domain」精确过滤，QQ/酷狗登录 Cookie 常落在更宽泛
        // 的父域（.qq.com / kugou.com）上，会被过滤掉导致永远检测不到登录。
        if let Ok(cookies) = win.cookies() {
            if cookies_logged_in(&cookies, &spec) {
                // 展开复合 Cookie（酷狗 KuGoo），使返回的凭据字符串里同时含
                // userid / token / nickname 等可直接解析的子字段。
                let joined = effective_cookie_pairs(&cookies)
                    .into_iter()
                    .map(|(k, v)| format!("{}={}", k, v))
                    .collect::<Vec<_>>()
                    .join("; ");
                let _ = win.close();
                return Ok(joined);
            }
        }

        std::thread::sleep(Duration::from_millis(600));
    }
}

/// 音源对应的域名后缀（用于按域匹配要清理的 Cookie）。
fn domain_suffix(source: &str) -> Option<&'static str> {
    match source {
        "netease" => Some("163.com"),
        "qq" => Some("qq.com"),
        "kugou" => Some("kugou.com"),
        "apple" => Some("apple.com"),
        "moov" => Some("moov.hk"),
        _ => None,
    }
}

/// 退出登录：删除该音源在登录窗口所用 Cookie 存储中的全部相关 Cookie，
/// 使站点会话真正失效。前端随后还会清空本地保存的凭据字符串。
#[tauri::command]
pub async fn online_logout(app: tauri::AppHandle, source: String) -> Result<(), String> {
    let spec = LoginSpec::for_source(&source)
        .ok_or_else(|| format!("音源 {} 暂不支持通过官方登录页获取凭据", source))?;
    // Windows 上同步读取 Cookie 会死锁，放到独立线程执行。
    tauri::async_runtime::spawn_blocking(move || run_logout(app, source, spec))
        .await
        .map_err(|e| e.to_string())?
}

fn run_logout(app: tauri::AppHandle, source: String, spec: LoginSpec) -> Result<(), String> {
    let label = format!("qinyun-login-{}", source);
    // 复用仍打开的登录窗口；否则临时创建一个与登录窗口同源的隐藏窗口，
    // 以确保访问的是同一个 Cookie 存储。
    let win = match app.get_webview_window(&label) {
        Some(w) => w,
        None => {
            let cookie_url = tauri::Url::parse(spec.cookie_url)
                .map_err(|e| format!("Cookie 地址无效: {}", e))?;
            tauri::WebviewWindowBuilder::new(
                &app,
                &label,
                WebviewUrl::External(cookie_url),
            )
            .title(spec.title)
            .inner_size(920.0, 720.0)
            .min_inner_size(720.0, 560.0)
            .visible(false)
            .build()
            .map_err(|e| format!("打开窗口失败: {}", e))?
        }
    };
    let _ = clear_cookies_for_source(&win, &source);
    let _ = win.close();
    Ok(())
}

/// 从指定 webview 窗口的 Cookie 存储中删除匹配该音源域名的全部 Cookie。
/// 返回删除数量。与登录窗口同源，可确保真正清掉残留登录态。
fn clear_cookies_for_source(win: &tauri::WebviewWindow, source: &str) -> usize {
    let Some(suffix) = domain_suffix(source) else {
        return 0;
    };
    let Ok(cookies) = win.cookies() else {
        return 0;
    };
    let mut removed = 0usize;
    for c in cookies {
        let matches = c.domain().map(|d| d.ends_with(suffix)).unwrap_or(false);
        if matches && win.delete_cookie(c).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// 返回当前登录账号的显示名（用于账号管理面板）。
#[tauri::command]
pub async fn online_account(source: String, cred: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || account_label(&source, &cred))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cookie(name: &str, value: &str) -> tauri::webview::Cookie<'static> {
        tauri::webview::Cookie::parse(format!("{}={}", name, value)).expect("cookie")
    }

    #[test]
    fn qq_detects_uin_and_qqmusic_key() {
        let spec = LoginSpec::for_source("qq").unwrap();
        let cookies = vec![cookie("uin", "1234567"), cookie("qqmusic_key", "abc")];
        assert!(cookies_logged_in(&cookies, &spec));
    }

    #[test]
    fn qq_detects_musicid_and_musickey() {
        let spec = LoginSpec::for_source("qq").unwrap();
        let cookies = vec![cookie("musicid", "1234567"), cookie("musickey", "W_Xabc")];
        assert!(cookies_logged_in(&cookies, &spec));
    }

    #[test]
    fn qq_partial_is_not_logged_in() {
        let spec = LoginSpec::for_source("qq").unwrap();
        // 只有 uin，缺少登录密钥 → 未登录。
        let cookies = vec![cookie("uin", "1234567")];
        assert!(!cookies_logged_in(&cookies, &spec));
    }

    #[test]
    fn kugou_detects_userid_and_token() {
        let spec = LoginSpec::for_source("kugou").unwrap();
        let cookies = vec![cookie("userid", "99"), cookie("token", "xyz")];
        assert!(cookies_logged_in(&cookies, &spec));
    }

    #[test]
    fn kugou_detects_compound_kugoo() {
        let spec = LoginSpec::for_source("kugou").unwrap();
        // 酷狗真实登录态：KuGoo 复合 Cookie，值为 URL 编码的 a_id=..&KugooID=..&t=..&NickName=..
        let cookies = vec![cookie(
            "KuGoo",
            "a_id%3D3116%26KugooID%3D99%26t%3Dxyz%26NickName%3Dtest",
        )];
        assert!(cookies_logged_in(&cookies, &spec));
    }

    #[test]
    fn kugou_compound_without_token_is_not_logged_in() {
        let spec = LoginSpec::for_source("kugou").unwrap();
        // 有 KugooID 但缺少 t → 未登录。
        let cookies = vec![cookie("KuGoo", "a_id%3D3116%26KugooID%3D99")];
        assert!(!cookies_logged_in(&cookies, &spec));
    }

    #[test]
    fn netease_detects_music_u() {
        let spec = LoginSpec::for_source("netease").unwrap();
        let cookies = vec![cookie("MUSIC_U", "abcdef")];
        assert!(cookies_logged_in(&cookies, &spec));
    }

    #[test]
    fn moov_detects_uuid_and_session() {
        let spec = LoginSpec::for_source("moov").unwrap();
        let cookies = vec![
            cookie("MOOVUUID", "7A1DA713-6CC7-461F-91BD-595DF18C159F"),
            cookie("MTGSESSIONID", "sess123"),
        ];
        assert!(cookies_logged_in(&cookies, &spec));
    }

    #[test]
    fn moov_without_session_is_not_logged_in() {
        let spec = LoginSpec::for_source("moov").unwrap();
        // 仅有设备 ID，缺少会话 Cookie → 未登录。
        let cookies = vec![cookie("MOOVUUID", "7A1DA713-6CC7-461F-91BD-595DF18C159F")];
        assert!(!cookies_logged_in(&cookies, &spec));
    }

}

fn account_label(source: &str, cred: &str) -> Result<String, String> {
    let cred = cred.trim();
    if cred.is_empty() {
        return Ok(String::new());
    }
    let pairs = crate::online::parse_cookie_pairs(cred);
    let get = |keys: &[&str]| -> String {
        for (k, v) in &pairs {
            if keys.contains(&k.as_str()) && !v.is_empty() {
                return v.clone();
            }
        }
        String::new()
    };
    Ok(match source {
        // 网易云通过账号接口取昵称，失败则回退用户 ID。
        "netease" => netease_account(cred).unwrap_or_else(|| {
            let uid = get(&["MUSIC_U"]);
            if uid.is_empty() {
                "网易云用户".to_string()
            } else {
                format!("网易云用户 {}", &uid[..uid.len().min(12)])
            }
        }),
        "qq" => {
            let uin = get(&["uin", "musicid"]);
            if uin.is_empty() {
                "QQ 用户".to_string()
            } else {
                format!("QQ号 {}", uin)
            }
        }
        "kugou" => {
            let uid = get(&["userid", "KugooID"]);
            if uid.is_empty() {
                "酷狗用户".to_string()
            } else {
                format!("酷狗用户 {}", uid)
            }
        }
        "apple" => {
            if get(&["media-user-token"]).is_empty() {
                "Apple Music 未登录".to_string()
            } else {
                "Apple Music 用户".to_string()
            }
        }
        "tidal" => {
            let uid = get(&["userId"]);
            if uid.is_empty() {
                "TIDAL 用户".to_string()
            } else {
                format!("TIDAL 用户 {}", uid)
            }
        }
        "moov" => {
            if get(&["MTGSESSIONID"]).is_empty() {
                "Moov 未登录".to_string()
            } else {
                "Moov 用户".to_string()
            }
        }
        _ => "已登录".to_string(),
    })
}

/// 网易云：GET /api/nuser/account/get 返回 profile.nickname（需 Cookie MUSIC_U）。
fn netease_account(cred: &str) -> Option<String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(8))
        .build();
    let headers: Vec<(&str, &str)> = vec![
        ("Referer", "https://music.163.com/"),
        ("User-Agent", crate::online::UA),
        ("Cookie", cred),
    ];
    let json = crate::online::fetch_json(
        &agent,
        "https://music.163.com/api/nuser/account/get",
        &headers,
    )
    .ok()?;
    let profile = json.get("profile")?;
    if let Some(nick) = profile.get("nickname").and_then(|v| v.as_str()) {
        if !nick.trim().is_empty() {
            return Some(nick.trim().to_string());
        }
    }
    let uid = profile
        .get("userId")
        .and_then(|v| v.as_i64().map(|i| i.to_string()))
        .or_else(|| profile.get("userId").and_then(|v| v.as_str().map(|s| s.to_string())))?;
    Some(format!("网易云用户 {}", uid))
}
