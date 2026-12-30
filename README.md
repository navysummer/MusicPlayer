# 琴韵 · 古风音乐播放器

基于 **Tauri v2 + Vite 8 + Vue 3** 构建的跨平台古风音乐播放器。

## 功能特性

- ◆ 支持本地音频文件播放（mp3 · flac · wav · ogg · aac · m4a · wma 等主流格式）
- ◆ 支持网络音频地址播放
- ◆ 多音源在线搜索（网易云 · 酷我 · 咪咕 · QQ音乐 · 酷狗 · 哔哩哔哩 · Audius · ccMixter · Deezer · Wikimedia · 酷我波点 · 5sing · JioSaavn · Jamendo · FMA · OpenGameArt · Joox · Suno · Apple Music · Qobuz · SoundCloud · YouTube · Spotify · Moov · StreetVoice · Soda · TIDAL · 喜马拉雅 · 荔枝 FM · 蜻蜓 FM · 懒人听书 · iTunes Podcast · JBSou 聚合 · 小白聚合 · MP3Juice · TuneHub · GDStudio · MyFreeMP3 · 觅兔音乐 · 布谷音乐 · MGMP3 · 音乐库 · 歌海 · 歌曲课 · 歌曲宝 · 放屁网 · 音乐岛 · 好听音乐 · 爱听音乐 · 乐多多 · 搜狗歌 · 小蜜蜂 · 下歌吧 · 五首歌 · 快克音乐 · 黑山音乐，共 57 个音源），可自选搜索源（快捷键 S）
- ◆ 在线播放与下载（可查看下载进度，自动生成 LRC 歌词文件）
- ◆ 在线歌词展示（随播放滚动）与词卷预览
- ◆ 歌手头像展示（在线曲目信息区）
- ◆ MV 观赏（网易云 MV 与 B 站视频，多清晰度切换）
- ◆ 歌单链接导入（网易云 / QQ 音乐 / 酷我）
- ◆ 文件夹扫描批量导入
- ◆ 唱片封面展示（ID3 标签内嵌封面）
- ◆ 滚动歌词展示（LRC 歌词文件 + 内嵌歌词）
- ◆ 四种播放模式：循环 · 单曲 · 随机 · 顺序
- ◆ 古风水墨金玉界面

> 说明：**YouTube 已内置 yt-dlp 风格的签名解密**（基于 `innertube-rs`，内嵌 QuickJS 执行 player 的 `sig` 解密与 `n`-token 变换），可搜索、播放与获取歌词，无需外置工具或凭据。QQ音乐 / 酷狗支持搜索、歌词与**登录凭据解锁播放**——在「设置 → 登录凭据」中粘贴对应登录 Cookie / Token 即可播放（QQ 需 `uin` + `qqmusic_key`，酷狗需 `userid` + `token`）。Jamendo 已改用官方 v3.0 API，需填写应用 `client_id`（developer.jamendo.com 申请）。Soda（汽水音乐）支持搜索与非 VIP 试听片段，完整 / VIP 曲目因音频加密暂无法直连播放。Apple Music、Qobuz、SoundCloud、Spotify、Moov、Suno、TIDAL 需要对应账户凭据（登录 / token）。StreetVoice（街声）公开曲目可匿名搜索，播放为公开 HLS 流、可直接在应用内播放。在线播放与下载请优先选择网易云、酷我、咪咕、哔哩哔哩、Audius、ccMixter、Deezer、酷我波点、5sing、JioSaavn、FMA、OpenGameArt、Joox、YouTube、StreetVoice 等可直接播放的音源。
>
> 更多音源：**喜马拉雅 / 荔枝 FM / 蜻蜓 FM / 懒人听书 / iTunes Podcast**（电台与有声书，蜻蜓需登录态）；**JBSou / 小白 / MP3Juice / TuneHub / GDStudio / MyFreeMP3**（聚合类）；**觅兔 / 布谷 / MGMP3 / 音乐库 / 歌海 / 歌曲课 / 歌曲宝 / 放屁网 / 音乐岛 / 好听音乐 / 爱听音乐 / 乐多多 / 搜狗歌 / 小蜜蜂**（第三方网站，走网页直链）；**下歌吧 / 五首歌 / 快克音乐 / 黑山音乐**（仅支持搜索，下载依赖夸克网盘解析，当前未内置夸克 Cookie）。

## 开发

```bash
pnpm install
pnpm tauri dev
```

## 构建

```bash
pnpm tauri build
```

## 平台支持

- ◆ Windows 10/11（x86_64 · ARM64）
- ◆ macOS 11+（Intel · Apple Silicon，DMG）
- ◆ Linux（x86_64 · ARM64，AppImage · deb · rpm）
- ◆ Android（APK）
- ◆ iOS（IPA，需自行签名）

## 自动化发布

推送标签 `v*` 即可触发 GitHub Actions 自动构建全平台产物并发布 Release：

```bash
git tag v0.0.1
git push origin v0.0.1
```