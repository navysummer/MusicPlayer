<script setup>
import { ref, watch, nextTick } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { credsFor } from "../creds.js";

const props = defineProps({
  open: Boolean,
  downloadingKeys: { type: Array, default: () => [] },
  downloadDir: { type: String, default: "" },
});
const emit = defineEmits([
  "close",
  "play",
  "add",
  "add-many",
  "download",
  "mv",
  "lyric",
  "choose-dir",
  "toast",
]);

const SOURCES = [
  { key: "netease", name: "网易云", desc: "曲库最全 · 可播放 / 下载 / MV" },
  { key: "kuwo", name: "酷我", desc: "可播放 / 下载 / 歌词" },
  { key: "migu", name: "咪咕", desc: "可播放 / 下载 / 歌词" },
  { key: "qq", name: "QQ音乐", desc: "登录凭据可解锁播放 · 搜索 / 歌词" },
  { key: "kugou", name: "酷狗", desc: "登录凭据可解锁播放 · 搜索 / 歌词" },
  { key: "bilibili", name: "哔哩哔哩", desc: "视频音轨 · 可播放 / 观赏" },
  { key: "audius", name: "Audius", desc: "去中心化 · 可播放 / 下载" },
  { key: "ccmixter", name: "ccMixter", desc: "开放授权 · 可播放 / 下载" },
  { key: "deezer", name: "Deezer", desc: "可播放(预览) / 下载" },
  { key: "wikimediacommons", name: "Wikimedia", desc: "自由曲库 · 可播放 / 下载" },
  { key: "bodian", name: "酷我波点", desc: "可播放 / 下载 / 歌词" },
  { key: "fivesing", name: "5sing", desc: "可播放 / 下载 / 歌词" },
  { key: "jiosaavn", name: "JioSaavn", desc: "印度曲库 · 可播放 / 下载" },
  { key: "jamendo", name: "Jamendo", desc: "v3.0 API · 需 client_id" },
  { key: "fma", name: "FMA", desc: "自由曲库 · 可播放 / 下载" },
  { key: "opengameart", name: "OpenGameArt", desc: "游戏音乐 · 可播放 / 下载" },
  { key: "joox", name: "Joox", desc: "可播放 / 下载 / 歌词" },
  { key: "suno", name: "Suno", desc: "需登录凭证" },
  { key: "apple", name: "Apple Music", desc: "官方搜索 · 登录后完整播放 / 否则预览" },
  { key: "qobuz", name: "Qobuz", desc: "官方搜索 · 音频流加密不可直接播放" },
  { key: "soundcloud", name: "SoundCloud", desc: "官方搜索 · HLS 流代理播放" },
  { key: "youtube", name: "YouTube", desc: "内置签名解密 · 可播放 / 歌词" },
  { key: "spotify", name: "Spotify", desc: "目录搜索 · YouTube 音频播放" },
  { key: "moov", name: "Moov", desc: "官方搜索 · 完整播放需登录/VIP Cookie" },
  { key: "qianqian", name: "千千音乐", desc: "官方搜索 · 免费曲目直链播放 / 会员需 access_token" },
  { key: "streetvoice", name: "StreetVoice", desc: "公开曲目可直接搜索 / HLS 播放" },
  { key: "soda", name: "Soda", desc: "暂不直接支持播放" },
  { key: "tidal", name: "TIDAL", desc: "官方搜索 · 需登录 · 音频流不可直接播放" },
  { key: "ximalaya", name: "喜马拉雅", desc: "声音电台 · 官方 API 可播放" },
  { key: "lizhi", name: "荔枝 FM", desc: "播客电台 · CDN 直链播放" },
  { key: "qingting", name: "蜻蜓 FM", desc: "节目电台 · 需登录态 + HMAC 签名" },
  { key: "lrts", name: "懒人听书", desc: "有声书 · 容器展开为单集播放" },
  { key: "itunes", name: "iTunes Podcast", desc: "播客 · RSS 展开单集播放" },
  { key: "jbsou", name: "JBSou 聚合", desc: "聚合网易/QQ/酷狗/酷我 · 可播放" },
  { key: "xiaobai", name: "小白聚合", desc: "聚合网易/QQ/酷狗/酷我 · 可播放" },
  { key: "mp3juice", name: "MP3Juice", desc: "YouTube/SoundCloud 聚合 · 可播放" },
  { key: "tunehub", name: "TuneHub", desc: "聚合网易/QQ/酷我 · 可播放" },
  { key: "gdstudio", name: "GDStudio", desc: "聚合多源 · 需 MD5 签名" },
  { key: "myfreemp3", name: "MyFreeMP3", desc: "网易外链重定向 · 可播放" },
  { key: "mitu", name: "觅兔音乐", desc: "网页直链 · 可播放" },
  { key: "buguyy", name: "布谷音乐", desc: "网页直链 · 可播放" },
  { key: "mgmp3", name: "MGMP3", desc: "网页直链 · 可播放" },
  { key: "yinyueku", name: "音乐库", desc: "JSON API · 可播放" },
  { key: "gequhai", name: "歌海", desc: "网页直链 · 可播放" },
  { key: "gequke", name: "歌曲课", desc: "网页直链 · 可播放" },
  { key: "gequbao", name: "歌曲宝", desc: "网页直链 · 可播放" },
  { key: "fangpi", name: "放屁网", desc: "网页直链 · 可播放" },
  { key: "yinyuedao", name: "音乐岛", desc: "网页直链 · 可播放" },
  { key: "htqyy", name: "好听音乐", desc: "网页直链 · 可播放" },
  { key: "twot58", name: "爱听音乐", desc: "多音质探测 · 可播放" },
  { key: "leedodo", name: "乐多多", desc: "网页直链 · 可播放" },
  { key: "sgogo", name: "搜狗歌", desc: "网页直链 · 可播放" },
  { key: "xmfwav", name: "小蜜蜂", desc: "网页直链 · 可播放" },
  { key: "xiageba", name: "下歌吧", desc: "搜索可用 · 下载需夸克解析" },
  { key: "fivesong", name: "五首歌", desc: "搜索可用 · 下载需夸克解析" },
  { key: "kkws", name: "快克音乐", desc: "搜索可用 · 下载需夸克解析" },
  { key: "heishan", name: "黑山音乐", desc: "搜索可用 · 下载需夸克解析" },
];

const DEFAULT_SOURCES = ["netease", "kuwo", "migu"];
const SOURCES_KEY = "qinyun.search.sources";

function loadSources() {
  try {
    const raw = localStorage.getItem(SOURCES_KEY);
    if (raw) {
      const arr = JSON.parse(raw);
      if (Array.isArray(arr)) {
        const valid = arr.filter((k) => SOURCES.some((s) => s.key === k));
        if (valid.length) return valid;
      }
    }
  } catch {
    /* ignore */
  }
  return [...DEFAULT_SOURCES];
}

const keyword = ref("");
const sources = ref(loadSources());
const loading = ref(false);
const searched = ref(false);
const results = ref([]);
const errors = ref([]);
const showImport = ref(false);
const playlistUrl = ref("");
const importing = ref(false);
const inputEl = ref(null);
const importEl = ref(null);

watch(
  sources,
  (v) => {
    try {
      localStorage.setItem(SOURCES_KEY, JSON.stringify(v));
    } catch {
      /* ignore */
    }
  },
  { deep: true }
);

watch(
  () => props.open,
  async (v) => {
    if (v) {
      await nextTick();
      inputEl.value && inputEl.value.focus();
    }
  }
);

watch(showImport, async (v) => {
  if (v) {
    await nextTick();
    importEl.value && importEl.value.focus();
  }
});

function sourceName(key) {
  return SOURCES.find((s) => s.key === key)?.name || key;
}

function toggleSource(key) {
  const idx = sources.value.indexOf(key);
  if (idx >= 0) {
    if (sources.value.length <= 1) {
      emit("toast", "请至少保留一个搜索源", true);
      return;
    }
    sources.value.splice(idx, 1);
  } else {
    sources.value.push(key);
  }
}

async function doSearch() {
  const kw = keyword.value.trim();
  if (!kw) {
    emit("toast", "请输入搜索关键词", true);
    return;
  }
  if (!sources.value.length) {
    emit("toast", "请至少选择一个搜索源", true);
    return;
  }
  loading.value = true;
  try {
    const res = await invoke("online_search", {
      keyword: kw,
      sources: [...sources.value],
      limit: 12,
      credentials: credsFor(),
    });
    results.value = res.items || [];
    errors.value = res.errors || [];
    searched.value = true;
  } catch (err) {
    emit("toast", typeof err === "string" ? err : String(err), true);
  } finally {
    loading.value = false;
  }
}

async function importPlaylist() {
  const url = playlistUrl.value.trim();
  if (!url) {
    emit("toast", "请输入歌单链接", true);
    return;
  }
  importing.value = true;
  try {
    const res = await invoke("online_playlist", { url });
    const songs = res.songs || [];
    emit("add-many", songs);
    emit("toast", `已导入《${res.name || "歌单"}》共 ${songs.length} 首`);
    playlistUrl.value = "";
    showImport.value = false;
  } catch (err) {
    emit("toast", typeof err === "string" ? err : String(err), true);
  } finally {
    importing.value = false;
  }
}

function isDownloading(song) {
  return props.downloadingKeys.includes(`${song.source}:${song.id}`);
}

function fmtDuration(sec) {
  if (!sec || !isFinite(sec) || sec <= 0) return "--:--";
  const s = Math.max(0, Math.floor(sec));
  return `${String(Math.floor(s / 60)).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}`;
}
</script>

<template>
  <div v-if="open" class="modal" @click.self="emit('close')">
    <div class="modal-card search-card">
      <div class="search-head">
        <div>
          <h3>寻音 · 搜索</h3>
          <p class="modal-hint">择一二音源，键入曲名或歌手，八方清音尽收耳畔</p>
        </div>
        <button class="icon-btn" title="关闭" @click="emit('close')">
          <svg viewBox="0 0 24 24" width="14" height="14">
            <path fill="currentColor" d="M6.4 5 12 10.6 17.6 5 19 6.4 13.4 12 19 17.6 17.6 19 12 13.4 6.4 19 5 17.6 10.6 12 5 6.4 6.4 5Z"/>
          </svg>
        </button>
      </div>

      <div class="source-row">
        <span class="source-label">搜索源</span>
        <div class="source-chips">
          <button
            v-for="s in SOURCES"
            :key="s.key"
            class="source-chip"
            :class="{ active: sources.includes(s.key) }"
            :title="s.desc"
            @click="toggleSource(s.key)"
          >
            <span class="chip-dot"></span>{{ s.name }}
          </button>
        </div>
      </div>

      <div class="search-bar">
        <input
          ref="inputEl"
          v-model="keyword"
          type="text"
          class="search-input"
          placeholder="搜索歌曲、歌手…"
          spellcheck="false"
          @keyup.enter="doSearch"
        />
        <button class="tbtn primary search-btn" :disabled="loading" @click="doSearch">
          <span v-if="loading" class="mini-spinner"></span>
          {{ loading ? "寻音中…" : "搜索" }}
        </button>
      </div>

      <div class="search-sub">
        <button class="link-btn" @click="showImport = !showImport">
          {{ showImport ? "收起歌单导入" : "导入歌单链接" }}
        </button>
        <span class="search-tip">支持网易云 / QQ 音乐 / 酷我 歌单链接</span>
      </div>

      <div v-if="showImport" class="import-bar">
        <input
          ref="importEl"
          v-model="playlistUrl"
          type="text"
          placeholder="粘贴歌单链接，或网易云歌单 ID"
          spellcheck="false"
          @keyup.enter="importPlaylist"
        />
        <button class="tbtn ghost" :disabled="importing" @click="importPlaylist">
          <span v-if="importing" class="mini-spinner"></span>
          {{ importing ? "导入中…" : "导入" }}
        </button>
      </div>

      <div v-if="errors.length" class="search-errors">
        <span v-for="err in errors" :key="err.source" class="err-chip" :title="err.message">
          {{ sourceName(err.source) }}：{{ err.message }}
        </span>
      </div>

      <div class="search-results">
        <div v-if="loading && !results.length" class="search-state">
          <div class="spinner"></div>
          <p>正在八方寻音…</p>
        </div>
        <div v-else-if="!searched" class="search-state">
          <p>选择音源，键入关键词，即可开卷寻音</p>
        </div>
        <div v-else-if="!results.length" class="search-state">
          <p>未寻得相关曲目，换些字词或音源再试</p>
        </div>
        <div
          v-for="song in results"
          :key="song.source + ':' + song.id"
          class="result-row"
        >
          <div
            class="result-cover"
            :style="song.cover ? { backgroundImage: `url(${song.cover})` } : {}"
          >
            <span v-if="!song.cover">{{ (song.title || "?").slice(0, 1) }}</span>
          </div>
          <div class="result-main">
            <div class="result-title-row">
              <span class="result-title" :title="song.title">{{ song.title }}</span>
              <span class="source-tag" :class="'tag-' + song.source">{{ sourceName(song.source) }}</span>
            </div>
            <div class="result-meta">
              <span class="result-artist">{{ song.artist || "未知艺术家" }}</span>
              <span v-if="song.album" class="result-album">{{ song.album }}</span>
            </div>
          </div>
          <div class="result-time">{{ fmtDuration(song.duration) }}</div>
          <div class="result-actions">
            <button class="row-btn primary" @click="emit('play', song)">播放</button>
            <button class="row-btn" @click="emit('add', song)">加入</button>
            <button class="row-btn" :disabled="isDownloading(song)" @click="emit('download', song)">
              {{ isDownloading(song) ? "下载中" : "下载" }}
            </button>
            <button class="row-btn" @click="emit('mv', song)">MV</button>
            <button class="row-btn" @click="emit('lyric', song)">歌词</button>
          </div>
        </div>
      </div>

      <div class="search-foot">
        <span class="download-dir-label">下载至：</span>
        <span class="download-dir" :title="downloadDir">{{ downloadDir || "未设置（首次下载时选择）" }}</span>
        <button class="link-btn" @click="emit('choose-dir')">更换目录</button>
      </div>
    </div>
  </div>
</template>
