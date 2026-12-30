<script setup>
import { ref, watch, computed } from "vue";
import { invoke } from "@tauri-apps/api/core";
import {
  CRED_SOURCES,
  ACCOUNT_SOURCES,
  POPUP_LOGIN_SOURCES,
  DEVICE_LOGIN_SOURCES,
  loadCreds,
  saveCreds,
  loginForSource,
} from "../creds.js";

const ACCOUNT_KEY = "qinyun.source.accounts";

function loadAccounts() {
  try {
    const raw = localStorage.getItem(ACCOUNT_KEY);
    if (!raw) return {};
    const o = JSON.parse(raw);
    return o && typeof o === "object" ? o : {};
  } catch {
    return {};
  }
}
function saveAccounts(o) {
  localStorage.setItem(ACCOUNT_KEY, JSON.stringify(o || {}));
}

const props = defineProps({
  open: { type: Boolean, default: false },
});
const emit = defineEmits(["close", "changed", "manual"]);

const creds = ref({});
const accounts = ref({});
const busy = ref({});
const err = ref("");
const msg = ref("");

// 需要「官方登录页弹窗」的音源 → 点击即打开官方登录页；其余（Jamendo）走手动配置。
const loginSources = computed(() => {
  const map = {};
  for (const c of CRED_SOURCES) {
    map[c.key] = c;
  }
  return ACCOUNT_SOURCES.map((key) => ({
    key,
    label: map[key]?.label || key,
    popup: POPUP_LOGIN_SOURCES.includes(key),
  }));
});

watch(
  () => props.open,
  (v) => {
    if (v) {
      creds.value = loadCreds();
      accounts.value = loadAccounts();
      err.value = "";
      msg.value = "";
      refreshAccounts();
    }
  }
);

function hasCred(key) {
  const v = creds.value[key];
  return typeof v === "string" && v.trim() !== "";
}

// 刷新已登录音源的账号显示名（重新拉取，覆盖换号登录的情况）。
async function refreshAccounts() {
  const cred = loadCreds();
  const acc = { ...loadAccounts() };
  for (const key of ACCOUNT_SOURCES) {
    const c = cred[key];
    if (typeof c !== "string" || !c.trim()) continue;
    try {
      const name = await invoke("online_account", { source: key, cred: c.trim() });
      if (name) acc[key] = name;
    } catch {
      /* 保留旧显示名 */
    }
  }
  accounts.value = acc;
  saveAccounts(acc);
}

async function login(key) {
  if (busy.value[key]) return;
  busy.value = { ...busy.value, [key]: true };
  err.value = "";
  msg.value = "";
  try {
    const cookie = await loginForSource(key);
    if (!cookie) throw new Error("未获取到登录凭据");
    creds.value = { ...creds.value, [key]: cookie };
    saveCreds(creds.value);
    try {
      const name = await invoke("online_account", { source: key, cred: cookie.trim() });
      const acc = { ...accounts.value };
      if (name) acc[key] = name;
      else delete acc[key];
      accounts.value = acc;
      saveAccounts(acc);
    } catch {
      /* 显示名非必需 */
    }
    msg.value = "登录成功，凭据已保存，当前软件全局可用。";
    emit("changed", { ...creds.value });
  } catch (e) {
    const m = typeof e === "string" ? e : String(e);
    err.value = /取消/.test(m) ? "" : m;
  } finally {
    busy.value = { ...busy.value, [key]: false };
  }
}

async function logout(key) {
  // 1) 先同步清除本地凭据与账号名——确保即便 Cookie 清理失败/超时也已退出。
  const next = { ...creds.value };
  delete next[key];
  creds.value = next;
  saveCreds(creds.value);
  const acc = { ...accounts.value };
  delete acc[key];
  accounts.value = acc;
  saveAccounts(acc);
  msg.value = "已退出登录。";
  emit("changed", { ...creds.value });
  // 2) 尽力清理该音源在 webview 中的站点 Cookie（带超时，不阻塞界面）。
  //    设备码 OAuth 登录的音源（tidal）无站点 Cookie 需清理，跳过。
  if (DEVICE_LOGIN_SOURCES.includes(key)) return;
  try {
    await Promise.race([
      invoke("online_logout", { source: key }),
      new Promise((_, rej) => setTimeout(() => rej(new Error("timeout")), 4000)),
    ]);
  } catch {
    /* 尽力而为 */
  }
}

function manual(key) {
  emit("manual", key);
}
</script>

<template>
  <div v-if="open" class="modal" @click.self="emit('close')">
    <div class="modal-card account-card">
      <h3>账号</h3>
      <p class="account-note">
        登录后凭据自动保存并在当前软件全局生效：点击歌曲播放或下载需要登录的曲目时，会自动使用已保存的账号。可在此登录或退出登录。
      </p>

      <div class="account-list">
        <div v-for="s in loginSources" :key="s.key" class="account-item">
          <div class="account-top">
            <div class="account-info">
              <span class="account-label">{{ s.label }}</span>
              <span class="account-status" :class="{ on: hasCred(s.key) }">
                {{ hasCred(s.key) ? "已登录" : "未登录" }}
              </span>
            </div>
            <div class="account-actions">
              <button
                v-if="s.popup"
                class="account-btn login"
                :disabled="!!busy[s.key]"
                @click="login(s.key)"
              >
                {{ busy[s.key] ? "登录中…" : "登录" }}
              </button>
              <button v-else class="account-btn manual" @click="manual(s.key)">
                手动配置
              </button>
              <button
                v-if="hasCred(s.key)"
                class="account-btn logout"
                @click="logout(s.key)"
              >
                退出登录
              </button>
            </div>
          </div>
          <div v-if="hasCred(s.key) && accounts[s.key]" class="account-name">
            {{ accounts[s.key] }}
          </div>
        </div>
      </div>

      <p v-if="msg" class="account-msg">{{ msg }}</p>
      <p v-if="err" class="account-err">{{ err }}</p>

      <div class="modal-actions">
        <button class="ghost" @click="emit('close')">关闭</button>
      </div>
    </div>
  </div>
</template>
