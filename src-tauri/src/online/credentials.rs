//! 需要凭据 / 不适用于直接播放的音源：统一返回说明性错误。
//! 这些音源在 musicdl 中要么需要用户登录/付费凭据，要么其音频流
//! 为加密或需签名解密，无法在当前播放器中直接播放。
//! 已保留在 SOURCES 中，选择后返回明确原因，避免静默失败。

use super::{DirectUrl, OnlineSong};

pub fn reason(source: &str) -> &'static str {
    match source {
        "apple" => "Apple Music 需要 Apple 开发者 token（media-user-token 或 MusicKit 密钥）才能搜索与播放完整曲目。该音源已保留，但需要配置 Apple 凭据后才能使用。",
        "qobuz" => "Qobuz 需要付费账户的 X-User-Auth-Token。该音源已保留，但需要配置 Qobuz 凭据后才能使用。",
        "soundcloud" => "SoundCloud 需要 oauth_token 与 client_id（client_id 需从其官网脚本抓取）。该音源已保留，但需要配置 SoundCloud 凭据后才能使用。",
        "youtube" => "YouTube 已内置签名解密（sig / n-token），可直接搜索与播放，无需额外凭据。",
        "spotify" => "Spotify 需要 OAuth 的 client_id 与 client_secret。该音源已保留，但需要配置 Spotify 凭据后才能使用。",
        "moov" => "Moov 需要 MOOVUUID 设备 ID 与登录 Cookie。该音源已保留，但需要配置 Moov 凭据后才能使用。",
        "streetvoice" => "StreetVoice 需要 csrf-token Cookie。该音源已保留，但需要配置 StreetVoice 凭据后才能使用。",
        "soda" => "Soda（汽水音乐）的播放地址需要第三方解密服务（qiuyu520.fun / qqovo.top），无法稳定直连播放。该音源已保留，但暂不直接支持播放。",
        "tidal" => "TIDAL 需要 OAuth access_token（登录授权），且其音频流为加密 vnd.tidal.bt 或 DASH 清单，需额外下载与解密，无法直接在播放器中播放。该音源已保留，但需要配置 TIDAL 凭据后才能使用。",
        _ => "该音源需要额外配置或暂不支持直接播放，当前不可用。",
    }
}

pub fn search(source: &str) -> Result<Vec<OnlineSong>, String> {
    Err(reason(source).to_string())
}

pub fn resolve_url(source: &str) -> Result<DirectUrl, String> {
    Err(reason(source).to_string())
}

pub fn lyric(_source: &str) -> Result<Option<String>, String> {
    Ok(None)
}

pub fn avatar(_source: &str) -> Result<Option<String>, String> {
    Ok(None)
}
