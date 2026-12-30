//! YouTube / YouTube Music 音源：基于 `innertube-rs`（YouTube.js 的 Rust 移植）。
//!
//! 该 crate 内置 QuickJS 运行时，直接执行 player 脚本里的解密例程：
//! - `sig` 签名解密（signatureCipher / cipher 的 `s` 参数）
//! - `n`-token 变换（防止限速 / 403）
//! 因此无需外置 `yt-dlp`，即可获得可直接播放的音频流地址。
//!
//! 搜索走 YouTube Music（WEB_REMIX），播放走最高码率纯音频格式（优先 mp4/m4a）。

use super::{DirectUrl, OnlineSong};
use innertube_rs::models::format::{FormatFilter, FormatType, QualityPreference};
use innertube_rs::models::search::SearchResultItem;
use innertube_rs::{Innertube, MusicSearchFilter};
use std::sync::OnceLock;

/// 全局缓存的 Innertube 客户端（内部持 Arc，克隆廉价；懒初始化并复用，
/// 避免每次搜索 / 播放都重新下载 player 脚本）。
static YT: OnceLock<tokio::sync::Mutex<Option<Innertube>>> = OnceLock::new();

fn yt_lock() -> &'static tokio::sync::Mutex<Option<Innertube>> {
    YT.get_or_init(|| tokio::sync::Mutex::new(None))
}

async fn get_yt() -> Result<Innertube, String> {
    let mut guard = yt_lock().lock().await;
    if let Some(ref yt) = *guard {
        return Ok(yt.clone());
    }
    let yt = Innertube::new()
        .await
        .map_err(|e| format!("YouTube 初始化失败: {}", e))?;
    *guard = Some(yt.clone());
    Ok(yt)
}

/// 把 "3:45" / "1:02:30" 形式的时长转成秒。
fn parse_hms(s: &str) -> u64 {
    let parts: Vec<&str> = s.split(':').collect();
    let mut total: u64 = 0;
    for p in &parts {
        if let Ok(n) = p.parse::<u64>() {
            total = total * 60 + n;
        }
    }
    total
}

/// 从 googlevideo 流地址的 `mime=` 参数推断扩展名。
fn ext_from_stream(url: &str) -> String {
    let lower = url.to_lowercase();
    let idx = lower.find("mime=");
    let mime = idx.map(|i| &lower[i + 5..]).unwrap_or("");
    if mime.starts_with("audio%2fwebm") || mime.starts_with("audio/webm") {
        "webm".to_string()
    } else if mime.starts_with("audio%2fmp4") || mime.starts_with("audio/mp4") {
        "m4a".to_string()
    } else if mime.starts_with("audio%2faac") || mime.starts_with("audio/aac") {
        "m4a".to_string()
    } else {
        "m4a".to_string()
    }
}

pub fn search(_a: &ureq::Agent, keyword: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let kw = keyword.trim().to_string();
    if kw.is_empty() {
        return Ok(vec![]);
    }
    let limit = limit.max(1);
    let kw_clone = kw.clone();
    let songs = tauri::async_runtime::block_on(async move {
        let yt = get_yt().await?;
        let res = yt
            .search_music(&kw_clone, Some(MusicSearchFilter::Songs))
            .await
            .map_err(|e| format!("YouTube Music 搜索失败: {}", e))?;
        Ok::<_, String>(res.songs)
    })?;

    if !songs.is_empty() {
        let mut out: Vec<OnlineSong> = Vec::new();
        for s in songs.into_iter().take(limit) {
            let mut item = OnlineSong::new("youtube", s.video_id, s.title);
            let artists: Vec<String> = s.artists.iter().map(|x| x.name.clone()).collect();
            item.artist = artists.join(", ");
            if let Some(album) = &s.album {
                item.album = album.title.clone();
            }
            if let Some(ms) = s.duration_ms {
                item.duration = ms / 1000;
            } else if let Some(d) = &s.duration {
                item.duration = parse_hms(d);
            }
            if let Some(t) = &s.thumbnail {
                item.cover = t.clone();
            }
            out.push(item);
        }
        return Ok(out);
    }

    // YouTube Music（WEB_REMIX）偶发被风控，返回 "No results"（messageRenderer）
    // 而非 musicShelfRenderer。此时回退到普通 YouTube 搜索（www.youtube.com），
    // 它走的是另一套客户端（WEB），通常不受影响，从而保证搜索/解析可用。
    search_plain(&kw, limit)
}

/// 普通 YouTube 搜索（非 Music 客户端）：作为 YouTube Music 被风控时的回退。
/// 只取 `Video` 类型结果，转成与音乐搜索一致的 `OnlineSong`。
fn search_plain(keyword: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let limit = limit.max(1);
    let results = tauri::async_runtime::block_on(async move {
        let yt = get_yt().await?;
        yt.search(keyword, None)
            .await
            .map_err(|e| format!("YouTube 搜索失败: {}", e))
    })?;

    let mut out: Vec<OnlineSong> = Vec::new();
    for item in results.items.into_iter().take(limit) {
        if let SearchResultItem::Video(v) = item {
            let mut song = OnlineSong::new("youtube", v.video_id, v.title);
            song.artist = v.author;
            if let Some(d) = &v.duration {
                song.duration = parse_hms(d);
            }
            if let Some(t) = v.thumbnails.first() {
                song.cover = t.url.clone();
            }
            out.push(song);
        }
    }
    Ok(out)
}

pub fn resolve_url(_a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    let video_id = song.id.clone();
    let url = tauri::async_runtime::block_on(async move {
        let yt = get_yt().await?;
        // 优先 mp4/m4a（AAC），播放器兼容性最好；若无则回退到任意音频。
        let filter = FormatFilter {
            format_type: FormatType::AudioOnly,
            quality: QualityPreference::Highest,
            container: Some("mp4".to_string()),
        };
        match yt.get_stream_url(&video_id, &filter).await {
            Ok(u) => Ok(u),
            Err(_) => {
                let fallback = FormatFilter {
                    format_type: FormatType::AudioOnly,
                    quality: QualityPreference::Highest,
                    container: None,
                };
                yt.get_stream_url(&video_id, &fallback)
                    .await
                    .map_err(|e| format!("YouTube 流解析失败: {}", e))
            }
        }
    })?;

    let ext = ext_from_stream(&url);
    Ok(DirectUrl {
        url,
        referer: "https://www.youtube.com/".to_string(),
        ext,
        quality: "最高音频".to_string(),
        preview: false,
    })
}

pub fn lyric(_a: &ureq::Agent, song: &OnlineSong) -> Result<Option<String>, String> {
    let video_id = song.id.clone();
    let text = tauri::async_runtime::block_on(async move {
        let yt = get_yt().await?;
        let lyrics = yt
            .get_music_lyrics(&video_id)
            .await
            .map_err(|e| format!("YouTube 歌词获取失败: {}", e))?;
        Ok::<_, String>(lyrics.lyrics_text)
    })?;
    if text.trim().is_empty() {
        Ok(None)
    } else {
        Ok(Some(text))
    }
}

pub fn avatar(_a: &ureq::Agent, song: &OnlineSong) -> Result<Option<String>, String> {
    if song.cover.is_empty() {
        Ok(None)
    } else {
        Ok(Some(song.cover.clone()))
    }
}
