//! Soda（汽水音乐）音源：https://www.douyin.com/qishui/
//! 匿名搜索走官方 luna search/track 接口；播放走非 VIP 试听路径
//! （music.douyin.com/qishui/share/track 的 audition_url），可直连播放试听片段。
//! 完整/高品质曲目与 VIP 曲目需登录凭据且音频带 play_auth 加密，无法直连播放，
//! 故本实现仅提供可试听的免费片段。

use super::*;
use serde_json::Value;

const REF: &str = "https://music.douyin.com/qishui/";

fn song_from_track(v: &Value) -> Option<OnlineSong> {
    let track = v.pointer("/entity/track")?;
    let id = track.get("id").and_then(|x| x.as_str()).unwrap_or("");
    if id.is_empty() {
        return None;
    }
    let mut s = OnlineSong::new("soda", id, track.get("name").and_then(|x| x.as_str()).unwrap_or(""));
    let artists = track
        .get("artists")
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default();
    let names: Vec<String> = artists
        .iter()
        .filter_map(|x| x.get("name").and_then(|n| n.as_str()).map(|n| n.to_string()))
        .collect();
    s.artist = names.join(", ");
    s.album = track
        .pointer("/album/name")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    if let Some(d) = track.get("duration").and_then(|x| x.as_str()) {
        if let Ok(f) = d.parse::<f64>() {
            s.duration = (f / 1000.0) as u64;
        }
    }
    // cover: url_cover.urls[0] + uri + "~c5_500x500.jpg"
    let cover = format!(
        "{}{}~c5_500x500.jpg",
        track
            .pointer("/album/url_cover/urls/0")
            .and_then(|x| x.as_str())
            .unwrap_or(""),
        track
            .pointer("/album/url_cover/uri")
            .and_then(|x| x.as_str())
            .unwrap_or("")
    );
    if !cover.is_empty() {
        s.cover = cover;
    }
    Some(s)
}

pub fn search(a: &ureq::Agent, keyword: &str, limit: usize) -> Result<Vec<OnlineSong>, String> {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let count = limit.to_string();
    let params: Vec<(&str, &str)> = vec![
        ("device_platform", "android"),
        ("os", "android"),
        ("ssmix", "a"),
        ("cdid", "46556f98-1720-4248-83da-62b74b60b46a"),
        ("channel", "xiaomi_8478_64"),
        ("aid", "386088"),
        ("app_name", "luna"),
        ("version_code", "100198030"),
        ("version_name", "19.8.0"),
        ("manifest_version_code", "100198030"),
        ("update_version_code", "100198030"),
        ("resolution", "1080*1920"),
        ("dpi", "480"),
        ("device_type", "ABR-AL80"),
        ("device_brand", "HUAWEI"),
        ("language", "zh"),
        ("os_api", "35"),
        ("os_version", "15"),
        ("ac", "wifi"),
        ("device_model", "ABR-AL80"),
        ("save_power", "0"),
        ("font_size", "1.00"),
        ("luna_first_launch_apk_type", "normal_apk"),
        ("diversion_channel_name", "xiaomi_8478_64"),
        ("is_car_play", "0"),
        ("battery", "0.99"),
        ("network_speed", "10156"),
        ("hybrid_version_code", "100198030"),
        ("tz_name", "Asia/Shanghai"),
        ("tz_offset", "28800"),
        ("luna_register_time", "1784311292"),
        ("diversion_category_level_two", "Xiaomi%E5%95%86%E5%BA%97-%E8%87%AA%E7%84%B6"),
        ("package", "com.luna.music"),
        ("charge", "0"),
        ("luna_apk_type", "normal_apk"),
        ("output_device_type", "Phone"),
        ("volume", "1.00"),
        ("brightness", "0.08"),
        ("need_personal_recommend", "1"),
        ("is_teen_mode", "0"),
        ("sim_region", "cn"),
        ("diversion_category_level_one", "%E5%8E%82%E5%95%86%E5%95%86%E5%BA%97-%E8%87%AA%E7%84%B6"),
        ("android_device_type", "default"),
        ("iid", "2204957404569386"),
        ("device_id", "2204957404565290"),
        ("cursor", "0"),
        ("count", &count),
    ];
    let qs = params
        .iter()
        .map(|(k, v)| format!("{}={}", k, uri_encode(v)))
        .collect::<Vec<_>>()
        .join("&");
    let url = format!(
        "https://api.qishui.com/luna/search/track?{}&_rticket={}&q={}",
        qs, ts, uri_encode(keyword)
    );
    let v = fetch_json(
        a,
        &url,
        &[
            ("User-Agent", "LunaPC/3.4.0(388267242)"),
            ("Content-Type", "application/json; charset=utf-8"),
            ("Referer", REF),
        ],
    )
    .map_err(|e| format!("Soda 搜索失败: {}", e))?;
    let arr = v
        .pointer("/result_groups/0/data")
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default();
    let mut out: Vec<OnlineSong> = arr.iter().filter_map(song_from_track).collect();
    out.truncate(limit.max(1));
    Ok(out)
}

pub fn resolve_url(a: &ureq::Agent, song: &OnlineSong) -> Result<DirectUrl, String> {
    // 非 VIP 试听路径：解析分享页 _ROUTER_DATA 中的 audition_url。
    let url = format!("https://music.douyin.com/qishui/share/track?track_id={}", song.id);
    let text = fetch_text(a, &url, &[("User-Agent", UA)]).map_err(|e| format!("Soda 解析失败: {}", e))?;
    let json_text = if let (Some(start), Some(end)) = (text.find('{'), text.rfind('}')) {
        &text[start..=end]
    } else {
        return Err("Soda 页面未返回有效数据".to_string());
    };
    let v: Value = serde_json::from_str(json_text).map_err(|e| format!("Soda 数据解析失败: {}", e))?;
    let audition = v
        .pointer("/loaderData/track_page/audioWithLyricsOption/url")
        .and_then(|x| x.as_str())
        .unwrap_or("");
    if audition.is_empty() {
        return Err("Soda 未返回可试听地址（该曲目可能为 VIP 或暂不支持）".to_string());
    }
    let audition = audition.replace("\\u002F", "/").replace("%7C", "|").replace("%3D", "=");
    let ext = ext_from_url(&audition);
    Ok(DirectUrl {
        url: audition,
        referer: REF.to_string(),
        ext,
        quality: "试听".to_string(),
        preview: true,
    })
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
