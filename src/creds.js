// 音源登录凭据：按音源保存原始 Cookie / token / client_id 字符串。
// 保存在 localStorage，仅用于本机，后端按音源取用对应字段。

const KEY = "qinyun.source.creds";

// 可配置凭据的音源及提示文案。
export const CRED_SOURCES = [
  {
    key: "qq",
    label: "QQ 音乐",
    hint: "登录 y.qq.com 后，从浏览器开发者工具复制 Cookie（需包含 uin 与 qqmusic_key）。",
  },
  {
    key: "kugou",
    label: "酷狗",
    hint: "登录 kugou.com 后，复制 Cookie（需包含 userid 与 token）。",
  },
  {
    key: "qianqian",
    label: "千千",
    hint: "登录 music.91q.com 后，复制 access_token（或包含 access_token= 的 Cookie）。",
  },
  {
    key: "jamendo",
    label: "Jamendo",
    hint: "在 developer.jamendo.com 免费注册后，复制你的 client_id（API 密钥）。",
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
