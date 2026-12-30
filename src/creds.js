// 音源登录凭据：按音源保存原始 Cookie / token / client_id 字符串。
// 保存在 localStorage，仅用于本机，后端按音源取用对应字段。

const KEY = "qinyun.source.creds";

// 支持「官方登录页弹窗」自动获取凭据的音源：后端 online_login_window
// 会在子 webview 打开官方登录页，用户登录后自动捕获该站点的 Cookie。
// 其余音源（如 Jamendo 的 client_id 是 API 密钥，非登录 Cookie）仍需手动填写。
export const POPUP_LOGIN_SOURCES = ["netease", "qq", "kugou"];

// 账号管理面板中列出的音源：4 个可用官方登录页自动获取 Cookie，
// 加上 Jamendo（client_id 为 API 密钥，需手动配置）。
export const ACCOUNT_SOURCES = [...POPUP_LOGIN_SOURCES, "jamendo"];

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
    key: "soda",
    label: "Soda（汽水音乐）",
    hint: "Soda 播放地址需第三方解密服务，暂不支持直连。留空即可。",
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
