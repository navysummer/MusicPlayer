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
                    thread::spawn(move || handle_remote(request, &q, bw));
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

fn handle_remote(request: tiny_http::Request, query: &str, bytes_written: Arc<AtomicU64>) {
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
    let mut headers: Vec<Header> = Vec::new();
    if let Ok(h) = Header::from_bytes(&b"Content-Type"[..], resp.header("content-type").unwrap_or("application/octet-stream").as_bytes()) {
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