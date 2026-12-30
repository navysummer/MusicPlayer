<script setup>
import { ref, onMounted, watch, nextTick } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { getVersion } from "@tauri-apps/api/app";
import { CRED_SOURCES, loadCreds, saveCreds } from "../creds.js";

const popupBusy = ref({});
const popupErr = ref("");

const props = defineProps({
  open: { type: Boolean, default: false },
  // When set, open on the 音源凭据 tab and focus the given source's input.
  focusSource: { type: String, default: "" },
  startTab: { type: String, default: "" },
});
const emit = defineEmits(["close", "saved"]);

const links = [
  { icon: "G", label: "GitHub", href: "https://github.com/navysummer", sub: "github.com/navysummer" },
  { icon: "博", label: "博客", href: "https://www.cnblogs.com/navysummer", sub: "cnblogs.com/navysummer" },
];

const currentVersion = ref("0.0.1");
const checking = ref(false);
const checkResult = ref(null);

const activeTab = ref("about");
const creds = ref({});
const savedMsg = ref("");

onMounted(async () => {
  try {
    const v = await getVersion();
    currentVersion.value = v.replace(/^v/, "");
  } catch {
    currentVersion.value = "0.0.1";
  }
  creds.value = loadCreds();
});

// When opened for a login prompt, switch to the 音源凭据 tab and focus the
// relevant source's input.
watch(
  () => [props.open, props.startTab, props.focusSource],
  () => {
    if (!props.open) return;
    if (props.startTab) activeTab.value = props.startTab;
    if (props.focusSource) {
      nextTick(() => {
        const ta = document.querySelector(`.creds-input[data-src="${props.focusSource}"]`);
        if (ta) {
          ta.focus();
          ta.scrollIntoView({ block: "center" });
        }
      });
    }
  },
  { immediate: true }
);

function saveCredsNow() {
  saveCreds(creds.value);
  savedMsg.value = "已保存到本地，无需重启即可生效。";
  setTimeout(() => {
    savedMsg.value = "";
  }, 2500);
  emit("saved", { ...creds.value });
}

// 打开官方登录页弹窗，登录后自动捕获凭据并填入、保存。
async function popupLogin(key) {
  if (popupBusy.value[key]) return;
  popupBusy.value = { ...popupBusy.value, [key]: true };
  popupErr.value = "";
  try {
    const cookie = await invoke("online_login_window", { source: key });
    if (!cookie) throw new Error("未获取到登录凭据");
    creds.value[key] = cookie;
    saveCredsNow();
    savedMsg.value = "已从官方登录页获取凭据并保存，无需重启即可生效。";
    setTimeout(() => {
      savedMsg.value = "";
    }, 3000);
  } catch (err) {
    const msg = typeof err === "string" ? err : String(err);
    popupErr.value = /取消/.test(msg) ? "" : msg;
  } finally {
    popupBusy.value = { ...popupBusy.value, [key]: false };
  }
}

async function openExternal(url) {
  try {
    await invoke("open_external", { url });
  } catch {
    window.open(url, "_blank");
  }
}

async function checkForUpdate() {
  checking.value = true;
  checkResult.value = null;
  try {
    const res = await invoke("check_update");
    checkResult.value = {
      type: res.has_update ? "update" : res.has_release ? "ok" : "none",
      latestVersion: res.latest_version,
      url: res.url,
      message: "",
    };
  } catch (err) {
    checkResult.value = {
      type: "err",
      latestVersion: "",
      url: "",
      message: typeof err === "string" ? err : String(err),
    };
  } finally {
    checking.value = false;
  }
}

function goDownload() {
  if (checkResult.value && checkResult.value.url) {
    openExternal(checkResult.value.url);
  }
}
</script>

<template>
  <div v-if="open" class="modal" @click.self="emit('close')">
    <div class="modal-card settings-card">
      <h3>设置</h3>
      <div class="settings-tabs">
        <button class="tab" :class="{ active: activeTab === 'about' }" @click="activeTab = 'about'">关于</button>
        <button class="tab" :class="{ active: activeTab === 'creds' }" @click="activeTab = 'creds'">音源凭据</button>
      </div>

      <div v-if="activeTab === 'about'" class="settings-panel">
        <div class="about-head">
          <div class="about-mark"><span class="about-mark-inner"></span></div>
          <div class="about-title">
            <span class="about-name">琴韵</span>
            <span class="about-sub">QIN·YUN　古风音乐播放器</span>
          </div>
        </div>

        <div class="about-section">
          <h4>书卷雅意 · 一曲清音</h4>
          <ul class="feature-list">
            <li>百里音律收一匣：古典唯美风格、金玉雕纹，声色俱佳。</li>
            <li>一卷在手，万格式可听：本地音频、网络清音随取随放，今朝即开即赏。</li>
            <li>八方寻音：网易云 · 酷我 · 咪咕 · QQ音乐 · 酷狗 · 哔哩哔哩，搜索源任君择选。</li>
            <li>观画听词：在线播放、下载进度、滚动歌词、歌手头像、MV 观赏样样俱全。</li>
            <li>跨平台同游：一款可伴 Windows、macOS、Linux 世代传抄。</li>
            <li>静谧省心：即点即放，无需额外安装任何环境。</li>
            <li>体贴细节：倍速、音量、进度、歌词、列表、拖曳任意快件。</li>
          </ul>
        </div>

        <div class="about-divider"></div>

        <div class="about-section">
          <h4>版本</h4>
          <div class="update-row">
            <span class="version-tag">当前版本 v{{ currentVersion }}</span>
            <button class="update-btn" @click="checkForUpdate" :disabled="checking">
              <span v-if="checking" class="mini-spinner"></span>
              {{ checking ? "检查中…" : "检查更新" }}
            </button>
          </div>
          <div v-if="checkResult" class="update-result" :class="checkResult.type">
            <template v-if="checkResult.type === 'update'">
              <p>发现新版本 v{{ checkResult.latestVersion }}，是否前往下载？</p>
              <div class="update-actions">
                <button class="primary" @click="goDownload">前往下载</button>
                <button class="ghost" @click="checkResult = null">知道了</button>
              </div>
            </template>
            <p v-else-if="checkResult.type === 'ok'">当前已是最新版本，无需更新。</p>
            <p v-else-if="checkResult.type === 'none'">仓库暂无发布版本，敬请期待。</p>
            <p v-else>{{ checkResult.message }}</p>
          </div>
        </div>

        <div class="about-divider"></div>

        <div class="about-section">
          <h4>作者</h4>
          <ul class="author-list">
            <li>
              <span class="author-icon">名</span>
              <span class="author-main">
                <span class="author-name">navysummer</span>
                <span class="author-role">独立创作者</span>
              </span>
            </li>
            <li v-for="l in links" :key="l.href">
              <span class="author-icon">{{ l.icon }}</span>
              <span class="author-main">
                <button class="link" @click="openExternal(l.href)">{{ l.label }}</button>
                <span class="author-role">{{ l.sub }}</span>
              </span>
            </li>
            <li>
              <span class="author-icon">微</span>
              <span class="author-main">
                <span class="author-name">navysummer1001</span>
                <span class="author-role">微信 ID</span>
              </span>
            </li>
          </ul>
          <p class="about-foot">愿此卷录君心 · 谢谢使用琴韵</p>
        </div>
      </div>

      <div v-else class="settings-panel">
        <div class="creds-head">
          <h4>音源登录凭据</h4>
          <p class="creds-note">部分音源需登录后凭 Cookie / token 才能播放完整曲目。点击「网页登录」，在弹出的官方登录页完成登录后自动获取凭据并保存；个别音源（如 Jamendo 的 client_id 为 API 密钥）需手动填写。凭据仅保存在本机。</p>
        </div>
        <div class="creds-list">
          <div v-for="c in CRED_SOURCES" :key="c.key" class="creds-item">
            <div class="creds-item-head">
              <label class="creds-label">{{ c.label }}</label>
              <button
                v-if="c.login"
                class="creds-login-btn"
                :disabled="!!popupBusy[c.key]"
                @click="popupLogin(c.key)"
              >
                {{ popupBusy[c.key] ? "登录中…" : "网页登录" }}
              </button>
            </div>
            <textarea
              v-model="creds[c.key]"
              class="creds-input"
              :data-src="c.key"
              rows="2"
              spellcheck="false"
              :placeholder="c.hint"
            ></textarea>
            <p class="creds-hint">{{ c.hint }}</p>
          </div>
          <p v-if="popupErr" class="creds-err">{{ popupErr }}</p>
        </div>
        <div class="creds-actions">
          <button class="primary" @click="saveCredsNow">保存凭据</button>
          <span v-if="savedMsg" class="creds-saved">{{ savedMsg }}</span>
        </div>
      </div>

      <div class="modal-actions">
        <button class="ghost" @click="emit('close')">关闭</button>
      </div>
    </div>
  </div>
</template>