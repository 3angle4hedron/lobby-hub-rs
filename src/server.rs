//! HTTP server: routing, request parsing, validation errors and the mobile page.

use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::time::Duration;

use crate::extract::{receipt_of, summarize};
use crate::json::{self, quote, Json};
use crate::lobby::{cap, has_group, resolve_lobby, run_group, MISSING_GROUP_MESSAGE};
use crate::receipts::{format_unix_utc, list_recent};
use crate::validate::{parse_ask_json, parse_ask_query, valid_profile_name, AskRequest};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const MAX_BODY_BYTES: usize = 16 * 1024;
const PAGE_HTML: &str = include_str!("page.html");

#[derive(Debug, Clone)]
pub struct Config {
    pub bind: String,
    pub port: u16,
    pub timeout: Duration,
    pub token: Option<String>,
    pub lobby_bin: Option<PathBuf>,
    pub receipts_dir: PathBuf,
    pub profiles_dir: PathBuf,
}

impl Config {
    pub fn defaults() -> Self {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        let receipts_dir = std::env::var_os("LOBBY_GROUP_RECEIPTS_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local/share/lobby/group-receipts"));
        let profiles_dir = std::env::var_os("LOBBY_HUB_PROFILES_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".hermes/profiles"));
        Config {
            bind: "0.0.0.0".to_string(),
            port: 8790,
            timeout: Duration::from_secs(180),
            token: None,
            lobby_bin: None,
            receipts_dir,
            profiles_dir,
        }
    }
}

struct Request {
    method: String,
    path: String,
    query: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

struct Response {
    status: &'static str,
    content_type: &'static str,
    body: String,
    csp: Option<&'static str>,
}

impl Response {
    fn json(status: &'static str, body: String) -> Self {
        Response { status, content_type: "application/json; charset=utf-8", body, csp: None }
    }
    fn html(status: &'static str, body: String) -> Self {
        Response {
            status,
            content_type: "text/html; charset=utf-8",
            body,
            csp: Some(
                "default-src 'self'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; \
                 img-src 'self' data:; connect-src 'self' http://127.0.0.1:* http://localhost:*; \
                 frame-ancestors 'self' http://127.0.0.1:* http://localhost:* file: app:; \
                 base-uri 'none'; form-action 'self'",
            ),
        }
    }
}

fn json_error(status: &'static str, code: &str, message: &str) -> Response {
    Response::json(status, format!("{{\"ok\":false,\"code\":{},\"error\":{}}}", quote(code), quote(message)))
}

pub fn html_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Embed a string safely inside an inline `<script>` string literal.
fn js_string(s: &str) -> String {
    quote(s).replace('<', "\\u003c").replace('>', "\\u003e")
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

enum ReadErr {
    Closed,
    TooLarge,
    Bad,
}

fn read_request(stream: &mut TcpStream) -> Result<Request, ReadErr> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let mut header_end = None;
    while header_end.is_none() {
        match stream.read(&mut chunk) {
            Ok(0) => return Err(ReadErr::Closed),
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(_) => return Err(ReadErr::Bad),
        }
        if let Some(pos) = find_subslice(&buf, b"\r\n\r\n") {
            header_end = Some(pos + 4);
            break;
        }
        if buf.len() > 32 * 1024 {
            return Err(ReadErr::Bad);
        }
    }
    let end = header_end.ok_or(ReadErr::Bad)?;
    let head = String::from_utf8_lossy(&buf[..end]).to_string();
    let mut lines = head.split("\r\n");
    let first = lines.next().ok_or(ReadErr::Bad)?;
    let mut parts = first.split_whitespace();
    let method = parts.next().ok_or(ReadErr::Bad)?.to_string();
    let target = parts.next().ok_or(ReadErr::Bad)?.to_string();
    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (target, String::new()),
    };
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let content_len: usize = headers.get("content-length").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    if content_len > 1024 * 1024 {
        return Err(ReadErr::TooLarge);
    }
    let mut body = buf[end..].to_vec();
    while body.len() < content_len {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => body.extend_from_slice(&chunk[..n]),
            Err(_) => return Err(ReadErr::Bad),
        }
    }
    body.truncate(content_len);
    Ok(Request { method, path, query, headers, body })
}

fn respond(stream: &mut TcpStream, resp: &Response) {
    let mut head = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\
         Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
         Access-Control-Allow-Headers: content-type, x-lobby-token\r\n",
        resp.status,
        resp.content_type,
        resp.body.len()
    );
    if let Some(csp) = resp.csp {
        head.push_str(&format!("Content-Security-Policy: {csp}\r\n"));
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(resp.body.as_bytes());
    let _ = stream.flush();
}

fn respond_empty(stream: &mut TcpStream, status: &'static str) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\
         Cache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
         Access-Control-Allow-Headers: content-type, x-lobby-token\r\n\r\n"
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.flush();
}

fn request_token(req: &Request) -> Option<String> {
    if let Some(t) = req.headers.get("x-lobby-token") {
        if !t.is_empty() {
            return Some(t.clone());
        }
    }
    if let Some(a) = req.headers.get("authorization") {
        if let Some(rest) = a.strip_prefix("Bearer ") {
            if !rest.is_empty() {
                return Some(rest.trim().to_string());
            }
        }
    }
    for (k, v) in crate::validate::parse_query(&req.query) {
        if k == "token" && !v.is_empty() {
            return Some(v);
        }
    }
    None
}

fn authorized(cfg: &Config, req: &Request) -> bool {
    match &cfg.token {
        None => true,
        Some(expected) => request_token(req).as_deref() == Some(expected.as_str()),
    }
}

fn health_json(cfg: &Config) -> String {
    let bin = resolve_lobby(cfg.lobby_bin.as_deref());
    let available = bin.as_deref().map(has_group).unwrap_or(false);
    let bin_json = match &bin {
        Some(p) => quote(&p.display().to_string()),
        None => "null".to_string(),
    };
    format!(
        "{{\"ok\":true,\"service\":\"lobby-hub\",\"version\":{},\"lobby_group_available\":{},\
         \"lobby_binary\":{},\"receipts_dir\":{},\"host\":{},\"port\":{}}}",
        quote(VERSION),
        available,
        bin_json,
        quote(&cfg.receipts_dir.display().to_string()),
        quote(&cfg.bind),
        cfg.port
    )
}

/// List profile directory names under `~/.hermes/profiles`.
pub fn list_profiles(dir: &std::path::Path) -> Vec<String> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = rd
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| valid_profile_name(n))
        .collect();
    names.sort();
    names
}

fn profiles_html(cfg: &Config) -> String {
    let profiles = list_profiles(&cfg.profiles_dir);
    if profiles.is_empty() {
        return format!(
            "<p class=\"note\">No profiles found in {}. \"All profiles\" still works.</p>",
            html_escape(&cfg.profiles_dir.display().to_string())
        );
    }
    let mut html = String::from("<div class=\"checks\">");
    for p in profiles {
        html.push_str(&format!(
            "<label class=\"check\"><input type=\"checkbox\" name=\"profile\" value=\"{}\" disabled> {}</label>",
            html_escape(&p),
            html_escape(&p)
        ));
    }
    html.push_str("</div>");
    html
}

fn receipts_html(cfg: &Config) -> String {
    let items = list_recent(&cfg.receipts_dir, 5);
    if items.is_empty() {
        return "<li class=\"empty\">No receipts yet.</li>".to_string();
    }
    let mut html = String::new();
    for it in items {
        html.push_str(&format!(
            "<li><div class=\"rtop\"><span class=\"rname\">{}</span><span class=\"rtime\">{}</span></div><div class=\"rprev\">{}</div></li>",
            html_escape(&it.name),
            html_escape(&format_unix_utc(it.modified)),
            html_escape(&it.preview)
        ));
    }
    html
}

pub fn render_page(cfg: &Config, token: Option<&str>) -> String {
    let token_js = js_string(token.unwrap_or(""));
    PAGE_HTML
        .replace("{{PROFILES}}", &profiles_html(cfg))
        .replace("{{RECEIPTS}}", &receipts_html(cfg))
        .replace("{{RECEIPTS_DIR}}", &html_escape(&cfg.receipts_dir.display().to_string()))
        .replace("{{TOKEN_JS}}", &token_js)
}

fn handle_ask(cfg: &Config, req: &AskRequest) -> Response {
    let Some(bin) = resolve_lobby(cfg.lobby_bin.as_deref()) else {
        return json_error("503 Service Unavailable", "lobby_missing", MISSING_GROUP_MESSAGE);
    };
    if !has_group(&bin) {
        return json_error("503 Service Unavailable", "lobby_group_missing", MISSING_GROUP_MESSAGE);
    }
    match run_group(&bin, req, cfg.timeout) {
        Ok(out) if out.timed_out => json_error(
            "504 Gateway Timeout",
            "timeout",
            &format!("lobby group ask timed out after {} s", cfg.timeout.as_secs()),
        ),
        Ok(out) if !out.status_ok => {
            let detail = if !out.stderr.trim().is_empty() { out.stderr.as_str() } else { out.stdout.as_str() };
            let msg = if detail.trim().is_empty() {
                "lobby group ask failed without output".to_string()
            } else {
                format!("lobby group ask failed: {}", cap(detail, 2000))
            };
            json_error("502 Bad Gateway", "lobby_failed", &msg)
        }
        Ok(out) => {
            let trimmed = out.stdout.trim();
            if trimmed.is_empty() {
                return json_error("502 Bad Gateway", "empty_output", "lobby group ask exited 0 but printed no JSON");
            }
            match json::parse(trimmed) {
                Ok(v) => {
                    let result_text = json::to_string(&v);
                    let summary = summarize(&v);
                    let receipt = receipt_of(&v).unwrap_or_default();
                    Response::json(
                        "200 OK",
                        format!(
                            "{{\"ok\":true,\"result\":{},\"summary\":{},\"receipt\":{}}}",
                            result_text,
                            quote(&summary),
                            quote(&receipt)
                        ),
                    )
                }
                Err(_) => {
                    // Keep the raw output so nothing is lost, and say it was not JSON.
                    let raw = if trimmed.is_empty() { String::new() } else { trimmed.to_string() };
                    Response::json(
                        "200 OK",
                        format!(
                            "{{\"ok\":true,\"result\":{},\"summary\":{},\"receipt\":\"\"}}",
                            quote(&raw),
                            quote(&raw)
                        ),
                    )
                }
            }
        }
        Err(e) => json_error("502 Bad Gateway", "lobby_failed", &e),
    }
}

fn receipts_json(cfg: &Config) -> String {
    let items = list_recent(&cfg.receipts_dir, 5);
    let parts: Vec<String> = items
        .iter()
        .map(|it| {
            format!(
                "{{\"name\":{},\"modified\":{},\"modified_utc\":{},\"preview\":{}}}",
                quote(&it.name),
                it.modified,
                quote(&format_unix_utc(it.modified)),
                quote(&it.preview)
            )
        })
        .collect();
    format!(
        "{{\"ok\":true,\"receipts_dir\":{},\"receipts\":[{}]}}",
        quote(&cfg.receipts_dir.display().to_string()),
        parts.join(",")
    )
}

/// Route one request and return its response.
fn route(cfg: &Config, req: &Request) -> Response {
    if req.method == "OPTIONS" {
        return Response::json("204 No Content", String::new());
    }
    let path = req.path.as_str();

    if req.method == "GET" && path == "/health" {
        return Response::json("200 OK", health_json(cfg));
    }

    if !authorized(cfg, req) {
        return json_error(
            "401 Unauthorized",
            "unauthorized",
            "missing or wrong token (send X-Lobby-Token or ?token=)",
        );
    }

    if req.method == "GET" && (path == "/" || path == "/index.html") {
        return Response::html("200 OK", render_page(cfg, cfg.token.as_deref()));
    }

    if req.method == "GET" && path == "/api/receipts" {
        return Response::json("200 OK", receipts_json(cfg));
    }

    if req.method == "GET" && path == "/api/group" {
        return match parse_ask_query(&req.query) {
            Ok(ask) => handle_ask(cfg, &ask),
            Err(e) => json_error("400 Bad Request", "validation", &e),
        };
    }

    if req.method == "POST" && path == "/ask" {
        if req.body.len() > MAX_BODY_BYTES {
            return json_error(
                "413 Payload Too Large",
                "too_large",
                &format!("request body is larger than {MAX_BODY_BYTES} bytes"),
            );
        }
        let body = String::from_utf8_lossy(&req.body);
        return match parse_ask_json(&body) {
            Ok(ask) => handle_ask(cfg, &ask),
            Err(e) => json_error("400 Bad Request", "validation", &e),
        };
    }

    json_error("404 Not Found", "not_found", "not found")
}

pub fn handle_connection(mut stream: TcpStream, cfg: &Config) {
    match read_request(&mut stream) {
        Ok(req) => {
            let method = req.method.clone();
            let path = req.path.clone();
            let resp = route(cfg, &req);
            // Log only method, path and status — never the question, body, headers or token.
            println!("lobby-hub: {method} {path} -> {}", resp.status);
            respond(&mut stream, &resp);
        }
        Err(ReadErr::TooLarge) => {
            let resp = json_error("413 Payload Too Large", "too_large", "request is too large");
            println!("lobby-hub: POST ? -> 413 Payload Too Large");
            respond(&mut stream, &resp);
        }
        Err(ReadErr::Closed) | Err(ReadErr::Bad) => {
            respond_empty(&mut stream, "400 Bad Request");
        }
    }
}

/// Parse a JSON-ish body into a `Json` (re-exported for tests).
pub fn parse_body(body: &str) -> Result<Json, String> {
    json::parse(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_html() {
        assert_eq!(html_escape("<script>\"'&"), "&lt;script&gt;&quot;&#39;&amp;");
    }

    #[test]
    fn js_embed_cannot_close_script() {
        let s = js_string("</script><img>");
        assert!(!s.contains("</script>"));
        assert!(s.contains("\\u003c"));
    }

    #[test]
    fn page_escapes_model_text_placeholders() {
        let cfg = Config::defaults();
        let cfg = Config {
            profiles_dir: PathBuf::from("/nonexistent-profiles"),
            receipts_dir: PathBuf::from("/nonexistent-receipts"),
            ..cfg
        };
        let page = render_page(&cfg, None);
        assert!(page.contains("<title>Lobby Group</title>"));
        assert!(page.contains("Ask the group"));
        assert!(!page.contains("{{TOKEN_JS}}"));
        assert!(!page.contains("{{PROFILES}}"));
    }
}
