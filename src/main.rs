mod blob;
mod decompress;
mod entry;
mod parser;
mod stream;
mod visitors;
mod wards;

use std::collections::VecDeque;
use std::env;
use std::fs::File;
use std::io::{self, BufRead, Read, Write};
use std::net::{TcpStream, ToSocketAddrs, UdpSocket};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, RwLock, mpsc};
use std::sync::atomic::{AtomicI64, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use tiny_http::{Header, Method, Response, Server, StatusCode};

use crate::parser::{ParseOptions, parse_reader};

const DEFAULT_PORT: u16 = 5600;

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn query_param(url: &str, name: &str) -> Option<String> {
    let (_, query) = url.split_once('?')?;
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k == name {
            return Some(percent_decode(v));
        }
    }
    None
}

fn resolve_port(cli_port: Option<u16>) -> u16 {
    if let Some(p) = cli_port {
        return p;
    }
    match env::var("PORT") {
        Ok(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return DEFAULT_PORT;
            }
            match trimmed.parse::<u16>() {
                Ok(p) if p > 0 => p,
                _ => {
                    eprintln!("Invalid PORT value '{trimmed}'; using {DEFAULT_PORT}");
                    DEFAULT_PORT
                }
            }
        }
        Err(_) => DEFAULT_PORT,
    }
}

fn resolve_workers() -> usize {
    for var in ["MAX_THREADS", "MAX_PARSES"] {
        if let Ok(raw) = env::var(var) {
            if let Ok(n) = raw.trim().parse::<usize>() {
                if n > 0 {
                    return n;
                }
            }
        }
    }
    std::thread::available_parallelism()
        .map(|n| n.get() * 6)
        .unwrap_or(12)
        .max(2)
}

fn print_usage() {
    eprintln!("Usage: odota-parser-haste [-serve] [-port 5600] [-bind [::]]");
    eprintln!("   or: odota-parser-haste -file <replay.dem> [-out <file|discard>] [-blob] [-stats]");
}

fn main() -> Result<()> {
    let args: Vec<String> = env::args().collect();
    let mut file_path: Option<String> = None;
    let mut out_path: Option<String> = None;
    let mut blob_mode = false;
    let mut stats_out = false;
    let mut serve = false;
    let mut cli_port: Option<u16> = None;
    let mut bind_host: Option<String> = env::var("BIND_HOST")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "-file" | "--file" => {
                i += 1;
                file_path = args.get(i).cloned();
            }
            "-out" | "--out" => {
                i += 1;
                out_path = args.get(i).cloned();
            }
            "-mode" | "--mode" => {
                i += 1;
            }
            "-blob" | "--blob" => {
                blob_mode = true;
            }
            "-stats" | "--stats" => {
                stats_out = true;
            }
            "-serve" | "--serve" => {
                serve = true;
            }
            "-port" | "--port" => {
                i += 1;
                if let Some(p) = args.get(i) {
                    cli_port = Some(p.parse()?);
                }
            }
            "-bind" | "--bind" => {
                i += 1;
                if let Some(b) = args.get(i) {
                    bind_host = Some(b.clone());
                }
            }
            "-h" | "--help" => {
                print_usage();
                return Ok(());
            }
            other => {
                bail!("unknown flag: {other}");
            }
        }
        i += 1;
    }

    if serve || file_path.is_none() {
        let port = resolve_port(cli_port);
        return run_server(bind_host.as_deref(), port);
    }

    let path = file_path.unwrap();
    let f = File::open(&path)?;
    let (bytes, stats) = parse_reader(
        f,
        ParseOptions {
            max_pings: 10000,
            collect_stats: stats_out,
            blob: blob_mode,
        },
    )?;

    match out_path.as_deref() {
        Some("discard") => {}
        Some(p) => {
            let mut out = File::create(p)?;
            out.write_all(&bytes)?;
            out.sync_all()?;
        }
        None => {
            let mut stdout = io::stdout().lock();
            stdout.write_all(&bytes)?;
            stdout.flush()?;
        }
    }

    if stats_out {
        eprintln!("{}", serde_json::to_string(&stats)?);
    }
    Ok(())
}

fn split_http_url(url: &str) -> Result<(&str, String, &str)> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| anyhow::anyhow!("only http:// URLs are supported"))?;
    let (host_port, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let connect_addr = if host_port.contains(':') {
        host_port.to_string()
    } else {
        format!("{host_port}:80")
    };
    Ok((host_port, connect_addr, path))
}

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(180);

fn connect_with_timeout(addr: &str, timeout: Duration) -> io::Result<TcpStream> {
    let mut addrs: Vec<_> = addr.to_socket_addrs()?.collect();
    // Prefer IPv4 addresses so dual-stack hosts query /ip over IPv4 and register their IPv4 address.
    addrs.sort_by_key(|a| !a.is_ipv4());
    let mut last_err = None;
    for sock_addr in addrs {
        match TcpStream::connect_timeout(&sock_addr, timeout) {
            Ok(stream) => return Ok(stream),
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap_or_else(|| {
        io::Error::new(
            io::ErrorKind::AddrNotAvailable,
            format!("could not resolve {addr}"),
        )
    }))
}

type NetErrSlot = Arc<Mutex<Option<(io::ErrorKind, String)>>>;

fn record_net_err(slot: &Option<NetErrSlot>, kind: io::ErrorKind, msg: String) {
    if let Some(s) = slot {
        if let Ok(mut g) = s.lock() {
            if g.is_none() {
                *g = Some((kind, msg));
            }
        }
    }
}

struct ChunkedReader<R> {
    inner: R,
    remaining: usize,
    done: bool,
    need_crlf: bool,
    net_err: Option<NetErrSlot>,
}

impl<R: BufRead> ChunkedReader<R> {
    fn new(inner: R) -> Self {
        Self {
            inner,
            remaining: 0,
            done: false,
            need_crlf: false,
            net_err: None,
        }
    }

    fn with_net_err(inner: R, net_err: NetErrSlot) -> Self {
        Self {
            inner,
            remaining: 0,
            done: false,
            need_crlf: false,
            net_err: Some(net_err),
        }
    }
}

impl<R: BufRead> Read for ChunkedReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.done || buf.is_empty() {
            return Ok(0);
        }
        while self.remaining == 0 {
            if self.need_crlf {
                let mut crlf = String::new();
                let n = self.inner.read_line(&mut crlf).inspect_err(|e| {
                    record_net_err(&self.net_err, e.kind(), format!("chunked trailer read: {e}"));
                })?;
                if n == 0 {
                    let msg = "truncated chunked HTTP response: EOF before chunk CRLF".to_string();
                    record_net_err(&self.net_err, io::ErrorKind::UnexpectedEof, msg.clone());
                    return Err(io::Error::new(io::ErrorKind::UnexpectedEof, msg));
                }
                self.need_crlf = false;
            }
            let mut size_line = String::new();
            let n = self.inner.read_line(&mut size_line).inspect_err(|e| {
                record_net_err(&self.net_err, e.kind(), format!("chunked header read: {e}"));
            })?;
            if n == 0 {
                let msg = "truncated chunked HTTP response: missing terminating 0 chunk".to_string();
                record_net_err(&self.net_err, io::ErrorKind::UnexpectedEof, msg.clone());
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, msg));
            }
            let hex = size_line.split(';').next().unwrap_or("").trim();
            let size = usize::from_str_radix(hex, 16).map_err(|e| {
                let msg = format!("invalid chunk size '{hex}': {e}");
                record_net_err(&self.net_err, io::ErrorKind::InvalidData, msg.clone());
                io::Error::new(io::ErrorKind::InvalidData, msg)
            })?;
            if size == 0 {
                self.done = true;
                return Ok(0);
            }
            self.remaining = size;
        }

        let to_read = buf.len().min(self.remaining);
        let n = self.inner.read(&mut buf[..to_read]).inspect_err(|e| {
            record_net_err(&self.net_err, e.kind(), format!("chunked body read: {e}"));
        })?;
        if n == 0 {
            let msg = "truncated chunked HTTP response: unexpected EOF in chunk body".to_string();
            record_net_err(&self.net_err, io::ErrorKind::UnexpectedEof, msg.clone());
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, msg));
        }
        self.remaining -= n;
        if self.remaining == 0 {
            self.need_crlf = true;
        }
        Ok(n)
    }
}

struct ExactLengthReader<R> {
    inner: R,
    expected: u64,
    received: u64,
    net_err: NetErrSlot,
}

impl<R: Read> Read for ExactLengthReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let remaining = self.expected.saturating_sub(self.received);
        if remaining == 0 || buf.is_empty() {
            return Ok(0);
        }
        let to_read = (buf.len() as u64).min(remaining) as usize;
        let n = self.inner.read(&mut buf[..to_read]).inspect_err(|e| {
            record_net_err(&Some(Arc::clone(&self.net_err)), e.kind(), format!("HTTP body read: {e}"));
        })?;
        if n == 0 {
            let msg = format!(
                "truncated HTTP response: expected {} bytes, got {}",
                self.expected, self.received
            );
            record_net_err(
                &Some(Arc::clone(&self.net_err)),
                io::ErrorKind::UnexpectedEof,
                msg.clone(),
            );
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, msg));
        }
        self.received += n as u64;
        Ok(n)
    }
}

struct DeadlineReader<R> {
    inner: R,
    deadline: Instant,
    net_err: NetErrSlot,
}

impl<R: Read> Read for DeadlineReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if Instant::now() >= self.deadline {
            let msg = "download exceeded total timeout".to_string();
            record_net_err(
                &Some(Arc::clone(&self.net_err)),
                io::ErrorKind::TimedOut,
                msg.clone(),
            );
            return Err(io::Error::new(io::ErrorKind::TimedOut, msg));
        }
        self.inner.read(buf).inspect_err(|e| {
            record_net_err(&Some(Arc::clone(&self.net_err)), e.kind(), format!("HTTP stream read: {e}"));
        })
    }
}

fn http_get_replay(url: &str) -> Result<(Box<dyn Read + Send>, NetErrSlot)> {
    let (host_port, connect_addr, path) = split_http_url(url)?;
    let deadline = Instant::now() + DOWNLOAD_TIMEOUT;
    let mut stream = connect_with_timeout(&connect_addr, CONNECT_TIMEOUT)?;
    stream.set_read_timeout(Some(Duration::from_secs(60)))?;
    stream.set_write_timeout(Some(Duration::from_secs(30)))?;

    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host_port}\r\nConnection: close\r\nUser-Agent: odota-parser-haste/0.1\r\n\r\n"
    );
    stream.write_all(req.as_bytes())?;
    stream.flush()?;

    let mut reader = io::BufReader::with_capacity(256 * 1024, stream);
    let mut status_line = String::new();
    reader.read_line(&mut status_line)?;
    let status_code: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    if status_code != 200 {
        bail!("upstream HTTP status {status_code} ({})", status_line.trim());
    }

    let mut content_length: Option<u64> = None;
    let mut is_chunked = false;
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_length = v.trim().parse().ok();
            } else if k.eq_ignore_ascii_case("transfer-encoding")
                && v.to_ascii_lowercase().contains("chunked")
            {
                is_chunked = true;
            }
        }
    }

    let net_err: NetErrSlot = Arc::new(Mutex::new(None));
    let body: Box<dyn Read + Send> = if is_chunked {
        Box::new(DeadlineReader {
            inner: ChunkedReader::with_net_err(reader, Arc::clone(&net_err)),
            deadline,
            net_err: Arc::clone(&net_err),
        })
    } else if let Some(len) = content_length {
        Box::new(DeadlineReader {
            inner: ExactLengthReader {
                inner: reader,
                expected: len,
                received: 0,
                net_err: Arc::clone(&net_err),
            },
            deadline,
            net_err: Arc::clone(&net_err),
        })
    } else {
        Box::new(DeadlineReader {
            inner: reader,
            deadline,
            net_err: Arc::clone(&net_err),
        })
    };
    Ok((body, net_err))
}

fn http_request_simple(method: &str, url: &str) -> Result<String> {
    let (host_port, connect_addr, path) = split_http_url(url)?;
    let mut stream = connect_with_timeout(&connect_addr, CONNECT_TIMEOUT)?;
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    stream.set_write_timeout(Some(Duration::from_secs(15)))?;

    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host_port}\r\nContent-Length: 0\r\nConnection: close\r\nUser-Agent: odota-parser-haste/0.1\r\n\r\n"
    );
    stream.write_all(req.as_bytes())?;
    stream.flush()?;

    let mut reader = io::BufReader::new(stream);
    let mut status_line = String::new();
    reader.read_line(&mut status_line)?;
    let status_code: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);

    let mut content_length: Option<u64> = None;
    let mut is_chunked = false;
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_length = v.trim().parse().ok();
            } else if k.eq_ignore_ascii_case("transfer-encoding")
                && v.to_ascii_lowercase().contains("chunked")
            {
                is_chunked = true;
            }
        }
    }

    let mut body = String::new();
    if is_chunked {
        ChunkedReader::new(reader).read_to_string(&mut body)?;
    } else if let Some(len) = content_length {
        reader.take(len).read_to_string(&mut body)?;
    } else {
        reader.read_to_string(&mut body)?;
    }

    if !(200..300).contains(&status_code) {
        bail!(
            "HTTP {method} {url} failed with status {status_code} ({})",
            status_line.trim()
        );
    }
    Ok(body)
}

fn with_default_port(host: &str, port: u16) -> String {
    let mut h = host.trim();
    if let Some(idx) = h.find("://") {
        h = &h[idx + 3..];
    }
    if let Some(idx) = h.find('/') {
        h = &h[..idx];
    }
    if h.is_empty() {
        return String::new();
    }
    if h.starts_with('[') {
        return if h.ends_with(']') {
            format!("{h}:{port}")
        } else {
            h.to_string()
        };
    }
    let colons = h.bytes().filter(|&b| b == b':').count();
    match colons {
        0 => format!("{h}:{port}"),
        1 => {
            if h.ends_with(':') {
                format!("{h}{port}")
            } else {
                h.to_string()
            }
        }
        _ => format!("[{h}]:{port}"),
    }
}

fn detect_local_ip(registry_host: &str) -> String {
    let target = if registry_host.contains(':') {
        registry_host.to_string()
    } else {
        format!("{registry_host}:80")
    };
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        if sock.connect(&target).is_ok() || sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                return addr.ip().to_string();
            }
        }
    }
    "127.0.0.1".to_string()
}

fn spawn_registry_heartbeat(port: u16, workers: usize) {
    let Ok(registry_host) = env::var("SERVICE_REGISTRY_HOST") else {
        return;
    };
    let registry_host = registry_host.trim().to_string();
    if registry_host.is_empty() {
        return;
    }

    std::thread::spawn(move || {
        loop {
            let host_port_res: Result<String> = (|| {
                if let Ok(ext_host) = env::var("EXTERNAL_HOSTNAME") {
                    if !ext_host.trim().is_empty() {
                        return Ok(with_default_port(&ext_host, port));
                    }
                }
                if env::var_os("EXTERNAL").is_some() {
                    let ip_url = format!("http://{registry_host}/ip");
                    let ip = http_request_simple("GET", &ip_url)?;
                    return Ok(with_default_port(&ip, port));
                }
                Ok(with_default_port(&detect_local_ip(&registry_host), port))
            })();

            match host_port_res {
                Ok(host_port) if !host_port.is_empty() => {
                    let key = env::var("RETRIEVER_SECRET").unwrap_or_default();
                    let register_url = format!(
                        "http://{registry_host}/register/parser/{host_port}?size={workers}&key={key}"
                    );
                    eprintln!("POST {register_url}");
                    if let Err(e) = http_request_simple("POST", &register_url) {
                        eprintln!("registry registration failed: {e}");
                    }
                }
                Ok(_) => {
                    eprintln!("registry registration skipped: empty advertised host");
                }
                Err(e) => {
                    eprintln!("registry host resolution failed: {e}");
                }
            }
            std::thread::sleep(Duration::from_secs(5));
        }
    });
}

fn try_acquire_slot(active: &AtomicUsize, limit: usize) -> bool {
    let mut cur = active.load(Ordering::Relaxed);
    loop {
        if cur >= limit {
            return false;
        }
        match active.compare_exchange_weak(cur, cur + 1, Ordering::AcqRel, Ordering::Relaxed) {
            Ok(_) => return true,
            Err(next) => cur = next,
        }
    }
}

struct ActiveGuard(Arc<ServerStats>);

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        self.0.active_parses.fetch_sub(1, Ordering::AcqRel);
    }
}

fn is_transient_io_error(err: &anyhow::Error) -> bool {
    for cause in err.chain() {
        if let Some(io_err) = cause.downcast_ref::<io::Error>() {
            if matches!(
                io_err.kind(),
                io::ErrorKind::TimedOut
                    | io::ErrorKind::WouldBlock
                    | io::ErrorKind::ConnectionReset
                    | io::ErrorKind::ConnectionAborted
                    | io::ErrorKind::ConnectionRefused
                    | io::ErrorKind::BrokenPipe
                    | io::ErrorKind::NotConnected
                    | io::ErrorKind::AddrNotAvailable
            ) {
                return true;
            }
        }
    }
    false
}

fn is_corrupted_replay_error(err: &anyhow::Error) -> bool {
    if is_transient_io_error(err) {
        return false;
    }
    let msg = format!("{err:#}").to_ascii_lowercase();
    if msg.contains("parser panicked:") {
        return false;
    }
    for cause in err.chain() {
        if let Some(io_err) = cause.downcast_ref::<io::Error>() {
            if matches!(
                io_err.kind(),
                io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof
            ) {
                return true;
            }
        }
    }
    msg.contains("corrupt")
        || msg.contains("no epilogue")
        || msg.contains("incomplete frame")
        || msg.contains("malformed")
        || msg.contains("invalid magic")
        || msg.contains("invalid header")
        || msg.contains("invalid data")
        || msg.contains("crc")
        || msg.contains("snappy")
        || msg.contains("bzip2")
        || msg.contains("zstd")
        || msg.contains("decompress")
        || msg.contains("unexpected eof")
        || msg.contains("failed to fill whole buffer")
        || msg.contains("overflow")
}

fn respond_parse_error(req: tiny_http::Request, label: &str, err: &anyhow::Error) {
    if is_corrupted_replay_error(err) {
        eprintln!("corrupted/truncated replay ({label}): {err:#}");
        let _ = req.respond(Response::empty(StatusCode(204)));
    } else {
        eprintln!("haste parse error ({label}): {err:#}");
        let _ = req.respond(
            Response::from_string(format!("parse error: {err}")).with_status_code(StatusCode(500)),
        );
    }
}

fn parse_reader_safe<R: Read + Send + 'static>(
    reader: R,
    opts: ParseOptions,
) -> Result<(Vec<u8>, crate::parser::ParseStats)> {
    match catch_unwind(AssertUnwindSafe(|| parse_reader(reader, opts))) {
        Ok(res) => res,
        Err(payload) => {
            let msg = payload
                .downcast_ref::<&str>()
                .copied()
                .or_else(|| payload.downcast_ref::<String>().map(|s| s.as_str()))
                .unwrap_or("unknown panic");
            bail!("parser panicked: {msg}");
        }
    }
}

const SAMPLE_LIMIT: usize = 1024;
const PARSE_WINDOW: Duration = Duration::from_secs(3600);

struct Reservoir {
    samples: Vec<u64>,
    rng_state: u64,
}

impl Reservoir {
    fn new() -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9e37_79b9_7f4a_7c15)
            | 1;
        Self {
            samples: Vec::with_capacity(SAMPLE_LIMIT),
            rng_state: seed,
        }
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        x
    }

    fn record(&mut self, count: u64, value: u64) {
        if self.samples.len() < SAMPLE_LIMIT {
            self.samples.push(value);
        } else if count > 0 {
            let idx = (self.next_u64() % count) as usize;
            if idx < SAMPLE_LIMIT {
                self.samples[idx] = value;
            }
        }
    }

    fn p50(&self) -> Option<u64> {
        if self.samples.is_empty() {
            return None;
        }
        let mut sorted = self.samples.clone();
        sorted.sort_unstable();
        Some(sorted[(sorted.len() - 1) / 2])
    }
}

struct ServerStats {
    start_time: Instant,
    instance_type: RwLock<String>,
    cpu_manufacturer: String,
    max_parses: usize,
    active_parses: AtomicUsize,
    total_parses: AtomicU64,
    rejected_requests: AtomicI64,
    download_timeouts: AtomicU64,
    parse_times: Mutex<Reservoir>,
    parse_timestamps: Mutex<VecDeque<Instant>>,
}

impl ServerStats {
    fn new(max_parses: usize) -> Self {
        let arch = match std::env::consts::ARCH {
            "x86_64" => "amd64",
            other => other,
        };
        let cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1);
        Self {
            start_time: Instant::now(),
            instance_type: RwLock::new(format!("{arch}-{cores}c")),
            cpu_manufacturer: detect_cpu_manufacturer(),
            max_parses,
            active_parses: AtomicUsize::new(0),
            total_parses: AtomicU64::new(0),
            rejected_requests: AtomicI64::new(0),
            download_timeouts: AtomicU64::new(0),
            parse_times: Mutex::new(Reservoir::new()),
            parse_timestamps: Mutex::new(VecDeque::new()),
        }
    }

    fn instance_type(&self) -> String {
        self.instance_type
            .read()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    fn record_parse(&self, duration_ms: u64) {
        let count = self.total_parses.fetch_add(1, Ordering::Relaxed) + 1;
        if let Ok(mut res) = self.parse_times.lock() {
            res.record(count, duration_ms);
        }
        let now = Instant::now();
        if let Ok(mut ts) = self.parse_timestamps.lock() {
            ts.push_back(now);
            prune_timestamps(&mut ts, now);
        }
    }

    fn parses_in_last_60_minutes(&self) -> usize {
        let now = Instant::now();
        if let Ok(mut ts) = self.parse_timestamps.lock() {
            prune_timestamps(&mut ts, now);
            ts.len()
        } else {
            0
        }
    }

    fn to_json(&self) -> String {
        let uptime_secs = self.start_time.elapsed().as_secs_f64();
        let window_secs = uptime_secs.min(PARSE_WINDOW.as_secs_f64());
        let parses_per_minute = if window_secs > 0.0 {
            self.parses_in_last_60_minutes() as f64 * 60.0 / window_secs
        } else {
            0.0
        };
        let p50_parse_time_ms = self.parse_times.lock().ok().and_then(|r| r.p50());

        serde_json::json!({
            "engine": "haste",
            "instance_type": self.instance_type(),
            "cpu_manufacturer": self.cpu_manufacturer,
            "uptime_seconds": uptime_secs,
            "total_parses": self.total_parses.load(Ordering::Relaxed),
            "parses_per_minute": parses_per_minute,
            "p50_parse_time_ms": p50_parse_time_ms,
            "download_timeouts": self.download_timeouts.load(Ordering::Relaxed),
            "active_parses": self.active_parses.load(Ordering::Relaxed),
            "max_parses": self.max_parses,
            "rejected_requests": self.rejected_requests.load(Ordering::Relaxed),
        })
        .to_string()
    }
}

fn prune_timestamps(ts: &mut VecDeque<Instant>, now: Instant) {
    while let Some(&front) = ts.front() {
        if now.saturating_duration_since(front) >= PARSE_WINDOW {
            ts.pop_front();
        } else {
            break;
        }
    }
}

fn detect_cpu_manufacturer() -> String {
    let mut vendor_id: Option<String> = None;
    let mut model_name: Option<String> = None;
    if let Ok(content) = std::fs::read_to_string("/proc/cpuinfo") {
        for line in content.lines() {
            if vendor_id.is_some() && model_name.is_some() {
                break;
            }
            let Some((k, v)) = line.split_once(':') else {
                continue;
            };
            let key = k.trim();
            let val = v.trim();
            if vendor_id.is_none() && key == "vendor_id" {
                vendor_id = Some(val.to_string());
            } else if model_name.is_none() && key == "model name" {
                model_name = Some(val.to_string());
            }
        }
    }
    if let Some(v) = vendor_id.filter(|s| !s.is_empty()) {
        return match v.as_str() {
            "AuthenticAMD" => "AMD".to_string(),
            "GenuineIntel" => "Intel".to_string(),
            _ => v,
        };
    }
    if let Some(m) = model_name {
        if m.contains("Intel") {
            return "Intel".to_string();
        }
        if m.contains("AMD") {
            return "AMD".to_string();
        }
        if m.contains("Apple") {
            return "Apple".to_string();
        }
        if m.contains("ARM") {
            return "ARM".to_string();
        }
    }
    "unknown".to_string()
}

fn http_metadata_request(
    method: &str,
    host: &str,
    path: &str,
    extra_header: (&str, &str),
) -> Option<String> {
    let timeout = Duration::from_secs(2);
    let mut stream = connect_with_timeout(&format!("{host}:80"), timeout).ok()?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\n{}: {}\r\nConnection: close\r\n\r\n",
        extra_header.0, extra_header.1
    );
    stream.write_all(req.as_bytes()).ok()?;
    let mut reader = io::BufReader::new(stream);
    let mut status_line = String::new();
    reader.read_line(&mut status_line).ok()?;
    let status: u16 = status_line.split_whitespace().nth(1)?.parse().ok()?;
    if status != 200 {
        return None;
    }
    let mut is_chunked = false;
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line).ok()?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("transfer-encoding")
                && v.to_ascii_lowercase().contains("chunked")
            {
                is_chunked = true;
            }
        }
    }
    let mut body = String::new();
    if is_chunked {
        ChunkedReader::new(reader).read_to_string(&mut body).ok()?;
    } else {
        reader.read_to_string(&mut body).ok()?;
    }
    let trimmed = body.trim().replace(['\r', '\n'], "");
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

fn spawn_instance_type_detector(stats: Arc<ServerStats>) {
    std::thread::spawn(move || {
        // 1. GCE metadata
        let detected = http_metadata_request(
            "GET",
            "metadata.google.internal",
            "/computeMetadata/v1/instance/machine-type",
            ("Metadata-Flavor", "Google"),
        )
        .and_then(|body| {
            let t = body.rsplit('/').next().unwrap_or(&body).trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        })
        // 2. AWS IMDSv2
        .or_else(|| {
            let token = http_metadata_request(
                "PUT",
                "169.254.169.254",
                "/latest/api/token",
                ("X-aws-ec2-metadata-token-ttl-seconds", "60"),
            )?;
            http_metadata_request(
                "GET",
                "169.254.169.254",
                "/latest/meta-data/instance-type",
                ("X-aws-ec2-metadata-token", &token),
            )
        });

        if let Some(inst) = detected {
            eprintln!("Detected instance type: {inst}");
            if let Ok(mut g) = stats.instance_type.write() {
                *g = inst;
            }
        }
    });
}

fn is_download_timeout(err: &anyhow::Error) -> bool {
    for cause in err.chain() {
        if let Some(io_err) = cause.downcast_ref::<io::Error>() {
            if io_err.kind() == io::ErrorKind::TimedOut {
                return true;
            }
        }
    }
    let msg = format!("{err:#}").to_ascii_lowercase();
    msg.contains("timed out") || msg.contains("timeout") || msg.contains("deadline")
}

fn handle_parse_request(mut req: tiny_http::Request, stats: &ServerStats) {
    let url = req.url().to_string();
    let (path, query) = url.split_once('?').unwrap_or((url.as_str(), ""));
    let method = req.method().clone();
    let inst_header = || Header::from_bytes("X-Instance-Type", stats.instance_type()).unwrap();

    match (method, path) {
        (Method::Get, "/blob") => {
            let Some(replay_url) = query_param(&url, "replay_url") else {
                let _ = req.respond(
                    Response::from_string("missing replay_url").with_status_code(StatusCode(400)),
                );
                return;
            };
            if !replay_url.starts_with("http://") {
                let _ = req.respond(
                    Response::from_string("invalid replay_url (expected http://)")
                        .with_status_code(StatusCode(400)),
                );
                return;
            }
            let (reader, net_err) = match http_get_replay(&replay_url) {
                Ok(r) => r,
                Err(e) => {
                    if is_download_timeout(&e) {
                        stats.download_timeouts.fetch_add(1, Ordering::Relaxed);
                    }
                    eprintln!("download failed ({replay_url}): {e:#}");
                    let _ = req.respond(
                        Response::from_string(format!("fetch replay_url failed: {e}"))
                            .with_status_code(StatusCode(500)),
                    );
                    return;
                }
            };
            let t0 = Instant::now();
            let parsed = parse_reader_safe(
                reader,
                ParseOptions {
                    max_pings: 10000,
                    collect_stats: false,
                    blob: true,
                },
            );

            match parsed {
                Ok((bytes, _)) => {
                    stats.record_parse(t0.elapsed().as_millis() as u64);
                    let header = Header::from_bytes("Content-Type", "application/json").unwrap();
                    let _ = req.respond(
                        Response::from_data(bytes)
                            .with_header(inst_header())
                            .with_header(header),
                    );
                }
                Err(e) => {
                    let recorded_net = net_err.lock().ok().and_then(|g| g.clone());
                    if let Some((kind, net_msg)) = recorded_net {
                        if kind == io::ErrorKind::TimedOut || is_download_timeout(&e) {
                            stats.download_timeouts.fetch_add(1, Ordering::Relaxed);
                        }
                        eprintln!("download failed mid-stream ({replay_url}): {net_msg}");
                        let _ = req.respond(
                            Response::from_string(format!("download failed: {net_msg}"))
                                .with_status_code(StatusCode(500)),
                        );
                    } else {
                        if is_download_timeout(&e) {
                            stats.download_timeouts.fetch_add(1, Ordering::Relaxed);
                        }
                        respond_parse_error(req, &replay_url, &e);
                    }
                }
            }
        }
        (Method::Post, "/blob") => {
            let mut body = Vec::with_capacity(32 * 1024 * 1024);
            if let Err(e) = req.as_reader().read_to_end(&mut body) {
                let _ = req.respond(
                    Response::from_string(format!("read error: {e}"))
                        .with_status_code(StatusCode(400)),
                );
                return;
            }
            let t0 = Instant::now();
            let parsed = parse_reader_safe(
                io::Cursor::new(body),
                ParseOptions {
                    max_pings: 10000,
                    collect_stats: false,
                    blob: true,
                },
            );

            match parsed {
                Ok((bytes, _)) => {
                    stats.record_parse(t0.elapsed().as_millis() as u64);
                    let header = Header::from_bytes("Content-Type", "application/json").unwrap();
                    let _ = req.respond(
                        Response::from_data(bytes)
                            .with_header(inst_header())
                            .with_header(header),
                    );
                }
                Err(e) => {
                    respond_parse_error(req, "POST /blob", &e);
                }
            }
        }
        (Method::Post, "/") => {
            let blob = query.contains("blob");
            let mut body = Vec::with_capacity(32 * 1024 * 1024);
            if let Err(e) = req.as_reader().read_to_end(&mut body) {
                let _ = req.respond(
                    Response::from_string(format!("read error: {e}"))
                        .with_status_code(StatusCode(400)),
                );
                return;
            }
            let t0 = Instant::now();
            let parsed = parse_reader_safe(
                io::Cursor::new(body),
                ParseOptions {
                    max_pings: 10000,
                    collect_stats: false,
                    blob,
                },
            );

            match parsed {
                Ok((bytes, _)) => {
                    stats.record_parse(t0.elapsed().as_millis() as u64);
                    let content_type = if blob {
                        "application/json"
                    } else {
                        "application/x-ndjson"
                    };
                    let header = Header::from_bytes("Content-Type", content_type).unwrap();
                    let _ = req.respond(
                        Response::from_data(bytes)
                            .with_header(inst_header())
                            .with_header(header),
                    );
                }
                Err(e) => {
                    respond_parse_error(req, "POST /", &e);
                }
            }
        }
        _ => {
            let _ =
                req.respond(Response::from_string("not found").with_status_code(StatusCode(404)));
        }
    }
}

fn run_server(bind_host: Option<&str>, port: u16) -> Result<()> {
    let (addr, server) = match bind_host {
        Some(host) => {
            let addr = format!("{host}:{port}");
            let srv = Server::http(&addr).map_err(|e| anyhow::anyhow!("bind {addr}: {e}"))?;
            (addr, srv)
        }
        None => {
            let v6_addr = format!("[::]:{port}");
            match Server::http(&v6_addr) {
                Ok(srv) => (v6_addr, srv),
                Err(_) => {
                    let v4_addr = format!("0.0.0.0:{port}");
                    let srv =
                        Server::http(&v4_addr).map_err(|e| anyhow::anyhow!("bind {v4_addr}: {e}"))?;
                    (v4_addr, srv)
                }
            }
        }
    };
    let max_workers = resolve_workers();
    let stats = Arc::new(ServerStats::new(max_workers));
    spawn_instance_type_detector(Arc::clone(&stats));

    eprintln!(
        "odota-parser-haste listening on http://{addr} (mode=stream, workers={max_workers}, engine=blukai/haste)"
    );

    spawn_registry_heartbeat(port, max_workers);

    let (tx, rx) = mpsc::channel::<tiny_http::Request>();
    let rx = Arc::new(Mutex::new(rx));

    let mut handles = Vec::with_capacity(max_workers);
    for _ in 0..max_workers {
        let rx = Arc::clone(&rx);
        let stats = Arc::clone(&stats);

        handles.push(std::thread::spawn(move || {
            loop {
                let req = {
                    let guard = rx.lock().unwrap();
                    guard.recv()
                };
                let Ok(req) = req else {
                    break;
                };
                let _active_guard = ActiveGuard(Arc::clone(&stats));
                handle_parse_request(req, &stats);
            }
        }));
    }

    for req in server.incoming_requests() {
        let url = req.url();
        let path = url.split('?').next().unwrap_or("/");
        match (req.method(), path) {
            (Method::Get, "/healthz") => {
                let _ = req.respond(Response::from_string("ok\n"));
            }
            (Method::Get, "/stats") => {
                let body = stats.to_json();
                let inst_header =
                    Header::from_bytes("X-Instance-Type", stats.instance_type()).unwrap();
                let header = Header::from_bytes("Content-Type", "application/json").unwrap();
                let _ = req.respond(
                    Response::from_string(body)
                        .with_header(inst_header)
                        .with_header(header),
                );
            }
            (Method::Get, "/blob") | (Method::Post, "/blob") | (Method::Post, "/") => {
                if !try_acquire_slot(&stats.active_parses, max_workers) {
                    stats.rejected_requests.fetch_add(1, Ordering::Relaxed);
                    let _ = req.respond(
                        Response::from_string("server busy").with_status_code(StatusCode(503)),
                    );
                    continue;
                }
                if tx.send(req).is_err() {
                    stats.active_parses.fetch_sub(1, Ordering::AcqRel);
                    break;
                }
            }
            _ => {
                let _ = req
                    .respond(Response::from_string("not found").with_status_code(StatusCode(404)));
            }
        }
    }

    drop(tx);
    for h in handles {
        let _ = h.join();
    }
    Ok(())
}
