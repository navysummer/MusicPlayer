use anyhow::Result;
use std::fs::File;
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tiny_http::{Header, Response, Server, StatusCode};

const REMOTE_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

pub struct StreamServer {
    port: u16,
    handle: Option<thread::JoinHandle<()>>,
    stop_flag: Arc<AtomicBool>,
    bytes_written: Arc<AtomicU64>,
    active: Arc<AtomicBool>,
}

impl StreamServer {
    pub fn new() -> Self {
        StreamServer {
            port: 0,
            handle: None,
            stop_flag: Arc::new(AtomicBool::new(false)),
            bytes_written: Arc::new(AtomicU64::new(0)),
            active: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn start(&mut self) -> Result<u16> {
        self.stop_flag.store(false, Ordering::SeqCst);
        let server = Server::http("127.0.0.1:0")
            .map_err(|e| anyhow::anyhow!("Failed to start server: {}", e))?;
        self.port = server.server_addr().to_ip().unwrap().port();
        let stop_flag = self.stop_flag.clone();
        let bytes_written = self.bytes_written.clone();
        let active = self.active.clone();
        let port = self.port;

        let handle = thread::spawn(move || {
            loop {
                if stop_flag.load(Ordering::SeqCst) {
                    break;
                }
                let request = match server.recv_timeout(std::time::Duration::from_millis(500)) {
                    Ok(Some(r)) => r,
                    Ok(None) => continue,
                    Err(_) => break,
                };

                let url = request.url().to_string();
                if let Some(query) = url.strip_prefix("/remote?") {
                    let bw = bytes_written.clone();
                    let q = query.to_string();
                    let p = port;
                    thread::spawn(move || handle_remote(request, &q, bw, p));
                    continue;
                }
                let path = url
                    .strip_prefix("/stream?path=")
                    .map(uri_decode)
                    .unwrap_or_default();

                if path.is_empty() {
                    let response = Response::from_string("Invalid path")
                        .with_status_code(400);
                    let _ = request.respond(response);
                    continue;
                }

                active.store(true, Ordering::SeqCst);

                let file = match File::open(&path) {
                    Ok(f) => f,
                    Err(e) => {
                        let response = Response::from_string(format!("File not found: {}", e))
                            .with_status_code(404);
                        let _ = request.respond(response);
                        continue;
                    }
                };

                let file_size = match file.metadata() {
                    Ok(m) => m.len(),
                    Err(_) => 0,
                };

                let range_header = request.headers().iter().find(|h| {
                    h.field.to_string().to_lowercase() == "range"
                });

                let (start, end) = if let Some(rh) = range_header {
                    parse_range(rh.value.as_str(), file_size)
                } else {
                    (0, file_size.saturating_sub(1))
                };

                let content_length = end - start + 1;
                let is_partial = start > 0 || end < file_size.saturating_sub(1);

                let mut buf = vec![0u8; content_length as usize];
                let mut file = File::open(&path).unwrap();
                use std::io::Seek;
                file.seek(std::io::SeekFrom::Start(start)).ok();
                let read = file.read(&mut buf).unwrap_or(0);
                buf.truncate(read);

                if is_partial {
                    let range_header_str = format!("bytes {}-{}/{}", start, end, file_size);
                    let response = Response::from_data(buf)
                        .with_status_code(206)
                        .with_header(
                            Header::from_bytes(
                                &b"Content-Range"[..],
                                range_header_str.as_bytes(),
                            )
                            .unwrap(),
                        )
                        .with_header(
                            Header::from_bytes(
                                &b"Accept-Ranges"[..],
                                b"bytes",
                            )
                            .unwrap(),
                        );

                    let _ = request.respond(response);
                } else {
                    let response = Response::from_data(buf).with_header(
                        Header::from_bytes(&b"Accept-Ranges"[..], b"bytes").unwrap(),
                    );
                    let _ = request.respond(response);
                }

                bytes_written.fetch_add(read as u64, Ordering::SeqCst);
            }
            active.store(false, Ordering::SeqCst);
        });

        self.handle = Some(handle);
        Ok(self.port)
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn bytes_written(&self) -> u64 {
        self.bytes_written.load(Ordering::SeqCst)
    }

    pub fn is_active(&self) -> bool {
        self.active.load(Ordering::SeqCst)
    }
}

pub fn uri_encode(s: &str) -> String {
    let mut result = String::new();
    for byte in s.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                result.push(byte as char);
            }
            _ => result.push_str(&format!("%{:02X}", byte)),
        }
    }
    result
}

pub fn uri_decode(s: &str) -> String {
    fn hex(b: u8) -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        if b == b'+' {
            out.push(b' ');
        } else {
            out.push(b);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Local proxy URL for remote media (audio / video). `referer` is sent upstream.
pub fn remote_url(port: u16, url: &str, referer: &str) -> String {
    format!(
        "http://127.0.0.1:{}/remote?url={}&ref={}",
        port,
        uri_encode(url),
        uri_encode(referer)
    )
}

struct CountingReader<R: Read> {
    inner: R,
    counter: Arc<AtomicU64>,
}

impl<R: Read> Read for CountingReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n > 0 {
            self.counter.fetch_add(n as u64, Ordering::SeqCst);
        }
        Ok(n)
    }
}

fn hdr(name: &str, value: &str) -> Option<Header> {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).ok()
}

/// 判断某内容类型是否为 HLS m3u8。
fn is_hls_content_type(ct: &str) -> bool {
    let c = ct.to_lowercase();
    c.contains("mpegurl") || c.contains("m3u8") || c.contains("vnd.apple")
}

/// 把相对 URI 相对 `base_url` 解析为绝对 URL（支持 `../`、`./`、根路径）。
fn resolve_uri(base_url: &str, rel: &str) -> Option<String> {
    if rel.starts_with("http://") || rel.starts_with("https://") {
        return Some(rel.to_string());
    }
    let (scheme, rest) = if let Some(r) = base_url.strip_prefix("https://") {
        ("https", r)
    } else if let Some(r) = base_url.strip_prefix("http://") {
        ("http", r)
    } else {
        return None;
    };
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i + 1..]),
        None => (rest, ""),
    };
    if let Some(abs) = rel.strip_prefix('/') {
        return Some(format!("{}://{}/{}", scheme, host, abs));
    }
    let dir = match path.rfind('/') {
        Some(i) => &path[..=i],
        None => "",
    };
    let joined = format!("{}{}", dir, rel);
    let mut parts: Vec<&str> = Vec::new();
    for seg in joined.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    Some(format!("{}://{}/{}", scheme, host, parts.join("/")))
}

/// 重写 `#EXT-X-KEY:...URI="..."` / `#EXT-X-MAP:...URI="..."` 行中的 URI 为代理地址。
fn rewrite_quoted_uri(line: &str, base_url: &str, port: u16, referer: &str) -> String {
    let mut out = String::with_capacity(line.len() + 64);
    let mut rest = line;
    while let Some(idx) = rest.find("URI=\"") {
        let after = idx + 5;
        out.push_str(&rest[..after]);
        let inner = &rest[after..];
        let end = inner.find('"').unwrap_or(inner.len());
        let uri = &inner[..end];
        if let Some(abs) = resolve_uri(base_url, uri) {
            out.push_str(&remote_url(port, &abs, referer));
        } else {
            out.push_str(uri);
        }
        out.push('"');
        rest = &inner[end..];
    }
    out.push_str(rest);
    out
}

/// 把 HLS m3u8 清单中每个分段 / 子清单 URI 重写为本地代理地址，
/// 使后续分段请求也携带 Referer（HLS 分段通常依赖与清单相同的 Referer/Cookie）。
fn rewrite_manifest(body: &str, base_url: &str, port: u16, referer: &str) -> String {
    let mut out = String::with_capacity(body.len() + 256);
    for line in body.split_inclusive('\n') {
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            if (trimmed.starts_with("#EXT-X-KEY:") || trimmed.starts_with("#EXT-X-MAP:"))
                && line.contains("URI=")
            {
                out.push_str(&rewrite_quoted_uri(line, base_url, port, referer));
            } else {
                out.push_str(line);
            }
            continue;
        }
        if trimmed.is_empty() {
            out.push_str(line);
            continue;
        }
        let nl = if line.ends_with('\n') { "\n" } else { "" };
        match resolve_uri(base_url, trimmed) {
            Some(abs) => {
                out.push_str(&remote_url(port, &abs, referer));
                out.push_str(nl);
            }
            None => out.push_str(line),
        }
    }
    out
}

fn handle_remote(
    request: tiny_http::Request,
    query: &str,
    bytes_written: Arc<AtomicU64>,
    port: u16,
) {
    let mut url = String::new();
    let mut referer = String::new();
    for pair in query.split('&') {
        if let Some(v) = pair.strip_prefix("url=") {
            url = uri_decode(v);
        } else if let Some(v) = pair.strip_prefix("ref=") {
            referer = uri_decode(v);
        }
    }
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        let _ = request.respond(Response::from_string("Invalid url").with_status_code(400));
        return;
    }

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(30))
        .user_agent(REMOTE_UA)
        .build();
    let range = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("Range"))
        .map(|h| h.value.as_str().to_string());
    let cookie = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("Cookie"))
        .map(|h| h.value.as_str().to_string());

    let mut req = agent.get(&url).set("Accept", "*/*");
    if !referer.is_empty() {
        req = req.set("Referer", &referer);
        if let Ok(origin) = origin_of(&referer) {
            req = req.set("Origin", &origin);
        }
    }
    if let Some(r) = range.as_deref() {
        req = req.set("Range", r);
    }
    if let Some(c) = cookie.as_deref() {
        req = req.set("Cookie", c);
    }

    let resp = match req.call() {
        Ok(r) => r,
        Err(e) => {
            let _ = request.respond(
                Response::from_string(format!("Upstream error: {}", e)).with_status_code(502),
            );
            return;
        }
    };

    let status = resp.status();
    let upstream_ct = resp.header("content-type").unwrap_or("").to_string();
    let url_is_m3u8 = url.to_lowercase().contains(".m3u8");

    // HLS 清单：读取全文，把分段 / 子清单 URI 重写为本地代理地址后返回。
    if url_is_m3u8 || is_hls_content_type(&upstream_ct) {
        let mut buf = Vec::new();
        let _ = resp.into_reader().take(4 * 1024 * 1024).read_to_end(&mut buf);
        let text = String::from_utf8_lossy(&buf);
        if text.trim_start().starts_with("#EXTM3U") {
            let rewritten = rewrite_manifest(&text, &url, port, &referer);
            bytes_written.fetch_add(rewritten.len() as u64, Ordering::SeqCst);
            let mut h = Vec::new();
            if let Some(x) = hdr("Content-Type", "application/vnd.apple.mpegurl") {
                h.push(x);
            }
            if let Some(x) = hdr("Cache-Control", "no-store") {
                h.push(x);
            }
            let mut r = Response::from_data(rewritten.into_bytes()).with_status_code(200);
            for header in h {
                r = r.with_header(header);
            }
            let _ = request.respond(r);
            return;
        }
        // 非 m3u8 内容（如错误页）：按原始类型返回。
        let mut h = Vec::new();
        if let Some(x) = hdr("Content-Type", &upstream_ct) {
            h.push(x);
        }
        let mut r = Response::from_data(buf).with_status_code(status);
        for header in h {
            r = r.with_header(header);
        }
        let _ = request.respond(r);
        return;
    }

    let mut headers: Vec<Header> = Vec::new();
    if let Ok(h) = Header::from_bytes(&b"Content-Type"[..], upstream_ct.as_bytes()) {
        headers.push(h);
    }
    if let Some(cr) = resp.header("content-range") {
        if let Some(h) = hdr("Content-Range", cr) {
            headers.push(h);
        }
    }
    if let Some(ar) = resp.header("accept-ranges") {
        if let Some(h) = hdr("Accept-Ranges", ar) {
            headers.push(h);
        }
    }
    if let Some(h) = hdr("Cache-Control", "no-store") {
        headers.push(h);
    }
    let content_length = resp
        .header("content-length")
        .and_then(|v| v.trim().parse::<usize>().ok());

    let reader = CountingReader {
        inner: resp.into_reader(),
        counter: bytes_written,
    };
    let response = Response::new(StatusCode(status), headers, reader, content_length, None).boxed();
    let _ = request.respond(response);
}

fn origin_of(url: &str) -> std::result::Result<String, ()> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .ok_or(())?;
    let host = rest.split('/').next().ok_or(())?;
    let scheme = if url.starts_with("https://") { "https" } else { "http" };
    Ok(format!("{}://{}", scheme, host))
}

fn parse_range(range: &str, file_size: u64) -> (u64, u64) {
    let range = range.trim_start_matches("bytes=");
    let parts: Vec<&str> = range.split('-').collect();
    let start: u64 = parts.first().and_then(|s| s.parse().ok()).unwrap_or(0);
    let end: u64 = parts
        .get(1)
        .and_then(|s| {
            if s.is_empty() {
                None
            } else {
                s.parse().ok()
            }
        })
        .unwrap_or(file_size.saturating_sub(1));
    (start, end.min(file_size.saturating_sub(1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_uri_handles_relative_root_and_absolute() {
        let base = "https://hls.streetvoice.cn/music/zh/ao/x.m3u8";
        assert_eq!(
            resolve_uri(base, "x-00001.ts").unwrap(),
            "https://hls.streetvoice.cn/music/zh/ao/x-00001.ts"
        );
        assert_eq!(
            resolve_uri(base, "../sub/y.ts").unwrap(),
            "https://hls.streetvoice.cn/music/zh/sub/y.ts"
        );
        assert_eq!(
            resolve_uri("https://h.com/a/b.m3u8", "/abs.ts").unwrap(),
            "https://h.com/abs.ts"
        );
        assert_eq!(
            resolve_uri("https://h.com/a/b.m3u8", "https://cdn.example/z.ts").unwrap(),
            "https://cdn.example/z.ts"
        );
        assert_eq!(
            resolve_uri("https://h.com/a/b.m3u8", "./same.ts").unwrap(),
            "https://h.com/a/same.ts"
        );
    }

    #[test]
    fn rewrite_manifest_proxies_segments_and_keys() {
        let body = "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-KEY:METHOD=AES-128,URI=\"key.bin\"\n#EXTINF:9.9,\nseg-00001.ts\n#EXTINF:9.9,\nsub/seg-00002.ts\n#EXT-X-ENDLIST\n";
        let out = rewrite_manifest(body, "https://h.com/music/zh/x.m3u8", 12345, "https://h.com/");
        assert!(out.contains("/remote?url="), "expected proxied segments, got:\n{}", out);
        assert!(!out.contains("\nseg-00001.ts\n"), "relative segment should be rewritten");
        // key URI rewritten to a proxied URL
        assert!(
            out.contains("URI=\"http://127.0.0.1:12345/remote?url="),
            "EXT-X-KEY URI not rewritten, got:\n{}",
            out
        );
        // absolute segment path resolved against base dir
        assert!(out.contains("music%2Fzh%2Fseg-00001.ts") || out.contains("music/zh/seg-00001.ts"));
    }

    #[test]
    #[ignore]
    fn hls_proxy_serves_rewritten_manifest_and_segments() {
        // 用公开的 streetvoice HLS 验证代理能重写清单并转发分段。
        let m3u8 = "https://hls.streetvoice.cn/music/zh/ao/zhaolei_zl/2ca0efd351f04dabb52be80bcdb16ec5.mp3.96khls.mp3.m3u8";
        let mut server = StreamServer::new();
        let port = server.start().unwrap();
        let proxied = remote_url(port, m3u8, "https://www.streetvoice.cn/");

        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout_read(Duration::from_secs(20))
            .build();
        let manifest = agent.get(&proxied).call().unwrap().into_string().unwrap();
        assert!(manifest.contains("#EXTM3U"));
        assert!(manifest.contains("/remote?url="), "manifest not rewritten");
        // 提取第一个分段 URL 并验证可拉取。
        let seg_url = manifest
            .lines()
            .find(|l| l.contains("/remote?url=") && !l.starts_with('#'))
            .expect("no proxied segment line");
        let seg = agent.get(seg_url).call().unwrap();
        let len = seg.into_reader().take(1024).read_to_end(&mut Vec::new()).unwrap();
        assert!(len > 0, "segment body empty");
        server.stop();
    }
}