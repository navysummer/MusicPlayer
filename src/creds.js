// 音源登录凭据：按音源保存原始 Cookie / token / client_id 字符串。
// 保存在 localStorage，仅用于本机，后端按音源取用对应字段。

import { invoke } from "@tauri-apps/api/core";

const KEY = "qinyun.source.creds";

// 支持「官方登录页弹窗」自动获取凭据的音源：后端 online_login_window
// 会在子 webview 打开官方登录页，用户登录后自动捕获该站点的 Cookie。
// 其余音源（如 Jamendo 的 client_id 是 API 密钥，非登录 Cookie）仍需手动填写。
export const POPUP_LOGIN_SOURCES = ["netease", "qq", "kugou", "apple", "moov"];

// 使用「设备码 OAuth」流程登录的音源：后端 tidal_device_login 会先请求
// 设备授权码，再弹出官方登录页，轮询 token 端点返回 access_token 凭据。
export const DEVICE_LOGIN_SOURCES = ["tidal"];

// 账号管理面板中列出的音源：官方登录页 / 设备码登录自动获取凭据，
// 加上 Jamendo（client_id 为 API 密钥，需手动配置）。
export const ACCOUNT_SOURCES = [
  ...POPUP_LOGIN_SOURCES,
  ...DEVICE_LOGIN_SOURCES,
  "jamendo",
];

// 可配置凭据的音源及提示文案。
export const CRED_SOURCES = [
  {
    key: "netease",
    label: "网易云音乐",
    login: true,
    hint: "点击「网页登录」按钮，在弹出的官方登录页完成登录后，自动获取 Cookie。",
  },
  {
    key: "qq",
    label: "QQ 音乐",
    login: true,
    hint: "点击「网页登录」按钮，在弹出的官方登录页完成登录后，自动获取 Cookie。",
  },
  {
    key: "kugou",
    label: "酷狗",
    login: true,
    hint: "点击「网页登录」按钮，在弹出的官方登录页完成登录后，自动获取 Cookie。",
  },
  {
    key: "apple",
    label: "Apple Music",
    login: true,
    hint: "点击「网页登录」按钮，在弹出的 Apple Music 官方登录页完成登录后，自动捕获 media-user-token，用于播放完整曲目（未登录时仅能播放 30 秒预览）。",
  },
  {
    key: "tidal",
    label: "TIDAL",
    login: true,
    hint: "点击「登录」按钮，在弹出的 TIDAL 官方登录页完成登录后，自动完成设备码授权并保存 access_token。注意：TIDAL 音频流为加密 / DASH 清单，仅支持搜索，无法直接播放。",
  },
  {
    key: "jamendo",
    label: "Jamendo",
    login: false,
    hint: "在 developer.jamendo.com 免费注册后，复制你的 client_id（API 密钥）粘贴到下方。",
  },
  {
    key: "youtube",
    label: "YouTube",
    hint: "YouTube 已内置签名解密（sig / n-token），可直接搜索与播放，无需凭据。留空即可。",
  },
  {
    key: "moov",
    label: "Moov",
    login: true,
    hint: "点击「网页登录」按钮，在弹出的 Moov 官方登录页完成登录后，自动捕获 MOOVUUID 与 MTGSESSIONID Cookie。未登录时仅支持搜索。",
  },
  {
    key: "soda",
    label: "Soda（汽水音乐）",
    hint: "Soda 播放地址需第三方解密服务，暂不支持直连。留空即可。",
  },
  {
    key: "qianqian",
    label: "千千音乐",
    login: false,
    hint: "千千音乐免费曲目可直接播放；会员/付费曲目需登录 music.91q.com 后复制 access_token 粘贴到下方（可填 \"access_token xxx\" 或含 access_token=xxx 的 Cookie 串）。",
  },
  {
    key: "qingting",
    label: "蜻蜓 FM",
    login: false,
    hint: "蜻蜓 FM 播放需登录态：登录 m.qingting.fm 后复制该站点 Cookie 串粘贴到下方（需含 qingting_id 与 access_token，或 refresh_token 以自动换取）。",
  },
];

export function loadCreds() {
  try {
    const raw = localStorage.getItem(KEY);
    if (!raw) return {};
    const obj = JSON.parse(raw);
    return obj && typeof obj === "object" ? obj : {};
  } catch {
    return {};
  }
}

export function saveCreds(obj) {
  localStorage.setItem(KEY, JSON.stringify(obj || {}));
}

// 返回所有非空凭据对象，供 invoke 传给后端。
export function credsFor() {
  const all = loadCreds();
  const out = {};
  for (const k of Object.keys(all)) {
    const v = all[k];
    if (typeof v === "string" && v.trim()) out[k] = v.trim();
  }
  return out;
}

// 按音源选择对应的登录后端：
// - tidal 走设备码 OAuth（tidal_device_login）；
// - 其余（netease / qq / kugou / apple）走官方登录页弹窗（online_login_window）。
export async function loginForSource(source) {
  if (DEVICE_LOGIN_SOURCES.includes(source)) {
    return await invoke("tidal_device_login");
  }
  return await invoke("online_login_window", { source });
}
