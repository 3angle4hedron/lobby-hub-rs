//! HTTP server: routing, request parsing, validation errors and the mobile page.

use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::extract::{receipt_of, summarize};
use crate::guild::{self, GuildPaths};
use crate::json::{self, quote, Json};
use crate::lobby::{cap, has_group, resolve_lobby, run_group, MISSING_GROUP_MESSAGE};
use crate::receipts::{format_unix_utc, list_recent};
use crate::scope::{self, Brief, HubState, Rules, ScopeCheck};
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
    /// Public URL the hub is reachable at behind `tailscale serve` / `cloudflared`.
    /// Empty means the hub advertises `http://<bind>:<port>` in invite links.
    pub public_url: String,
    /// Where brief / rules / recorded scope explanations persist.
    pub state_file: PathBuf,
    /// Guild queue markdown, loop log and the systemctl binary behind /api/guild.
    pub guild_queue: PathBuf,
    pub guild_log: PathBuf,
    pub systemctl_bin: PathBuf,
    /// Shared brief -> BUILD RULES + scope-gate state (behind one lock).
    pub hub_state: Arc<Mutex<HubState>>,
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
        let state_file = std::env::var_os("LOBBY_HUB_STATE_FILE")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local/share/lobby/hub/state.json"));
        let guild_dir = home.join(".hermes/powerkit-private");
        let public_url =
            std::env::var("LOBBY_HUB_PUBLIC_URL").unwrap_or_default().trim().trim_end_matches('/').to_string();
        Config {
            bind: "0.0.0.0".to_string(),
            port: 8790,
            timeout: Duration::from_secs(180),
            token: None,
            lobby_bin: None,
            receipts_dir,
            profiles_dir,
            public_url,
            state_file,
            guild_queue: std::env::var_os("LOBBY_HUB_GUILD_QUEUE")
                .map(PathBuf::from)
                .unwrap_or_else(|| guild_dir.join("guild-queue.md")),
            guild_log: guild_dir.join("guild-loop.log"),
            systemctl_bin: PathBuf::from("systemctl"),
            hub_state: Arc::new(Mutex::new(HubState::default())),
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
         Access-Control-Allow-Methods: GET, POST, PUT, OPTIONS\r\n\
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
         Access-Control-Allow-Methods: GET, POST, PUT, OPTIONS\r\n\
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

fn invite_base(cfg: &Config) -> String {
    let p = cfg.public_url.trim().trim_end_matches('/');
    if !p.is_empty() {
        return p.to_string();
    }
    let host = if cfg.bind == "0.0.0.0" || cfg.bind.is_empty() { "127.0.0.1" } else { cfg.bind.as_str() };
    format!("http://{host}:{}", cfg.port)
}

fn invite_link(cfg: &Config, token: &str) -> String {
    let base = invite_base(cfg);
    if token.is_empty() {
        format!("{base}/invite")
    } else {
        format!("{base}/?token={token}")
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
         \"lobby_binary\":{},\"receipts_dir\":{},\"host\":{},\"port\":{},\
         \"public_url\":{},\"invite_base\":{},\"invite_requires_token\":{},\"invite_hint\":{}}}",
        quote(VERSION),
        available,
        bin_json,
        quote(&cfg.receipts_dir.display().to_string()),
        quote(&cfg.bind),
        cfg.port,
        quote(&cfg.public_url),
        quote(&invite_base(cfg)),
        cfg.token.is_some(),
        quote("GET /invite with the hub token returns the invite link (hub URL + token); `lobby join <invite>` prints the worker command")
    )
}

fn brief_get_json(cfg: &Config) -> String {
    let st = cfg.hub_state.lock().unwrap();
    let brief = st.brief.as_ref().map(scope::brief_json).unwrap_or(Json::Null);
    let rules = st.rules.as_ref().map(scope::rules_json).unwrap_or(Json::Null);
    format!("{{\"ok\":true,\"brief\":{},\"rules\":{}}}", json::to_string(&brief), json::to_string(&rules))
}

fn rules_get_json(cfg: &Config) -> String {
    let st = cfg.hub_state.lock().unwrap();
    let rules = st.rules.as_ref().map(scope::rules_json).unwrap_or(Json::Null);
    format!("{{\"ok\":true,\"rules\":{}}}", json::to_string(&rules))
}

fn scope_log_json(cfg: &Config) -> String {
    let st = cfg.hub_state.lock().unwrap();
    let items: Vec<String> = st.log.iter().rev().take(100).map(|c| json::to_string(&scope::check_json(c))).collect();
    format!("{{\"ok\":true,\"count\":{},\"log\":[{}]}}", st.log.len(), items.join(","))
}

fn invite_get_json(cfg: &Config) -> String {
    let base = invite_base(cfg);
    let token = cfg.token.clone().unwrap_or_default();
    let link = invite_link(cfg, &token);
    format!(
        "{{\"ok\":true,\"public_url\":{},\"invite_base\":{},\"token\":{},\"url\":{},\"invite\":{},\
         \"invite_url\":{},\"signed\":{},\"use\":{}}}",
        quote(&base),
        quote(&base),
        quote(&token),
        quote(&base),
        quote(&link),
        quote(&link),
        !token.is_empty(),
        quote("lobby join <invite>  # prints the worker command; the app accepts the invite URL + token")
    )
}

fn too_large() -> Response {
    json_error("413 Payload Too Large", "too_large", &format!("request body is larger than {MAX_BODY_BYTES} bytes"))
}

fn parse_json_body(req: &Request) -> Result<Json, Response> {
    if req.body.len() > MAX_BODY_BYTES {
        return Err(too_large());
    }
    let body = String::from_utf8_lossy(&req.body);
    if body.trim().is_empty() {
        return Err(json_error("400 Bad Request", "validation", "request body is empty: send a JSON object"));
    }
    json::parse(body.trim())
        .map_err(|e| json_error("400 Bad Request", "validation", &format!("invalid JSON body: {e}")))
}

fn save_state_quiet(cfg: &Config, st: &HubState) {
    if let Err(e) = scope::save_state(&cfg.state_file, st) {
        eprintln!("lobby-hub: {e}");
    }
}

fn handle_put_brief(cfg: &Config, req: &Request) -> Response {
    let v = match parse_json_body(req) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let ts = scope::now_unix();
    let brief: Brief = match scope::parse_brief(&v, ts) {
        Ok(b) => b,
        Err(e) => return json_error("400 Bad Request", "validation", &e),
    };
    let rules: Rules = if let Some(rv) = v.get("rules") {
        match scope::parse_rules(rv, ts) {
            Ok(r) => r,
            Err(e) => return json_error("400 Bad Request", "validation", &e),
        }
    } else {
        scope::compile_rules(&brief, ts)
    };
    let mut st = cfg.hub_state.lock().unwrap();
    st.brief = Some(brief);
    st.rules = Some(rules);
    save_state_quiet(cfg, &st);
    let out = format!(
        "{{\"ok\":true,\"brief\":{},\"rules\":{}}}",
        json::to_string(&scope::brief_json(st.brief.as_ref().unwrap())),
        json::to_string(&scope::rules_json(st.rules.as_ref().unwrap()))
    );
    Response::json("200 OK", out)
}

fn handle_put_rules(cfg: &Config, req: &Request) -> Response {
    let v = match parse_json_body(req) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let ts = scope::now_unix();
    let rules = match scope::parse_rules(&v, ts) {
        Ok(r) => r,
        Err(e) => return json_error("400 Bad Request", "validation", &e),
    };
    let mut st = cfg.hub_state.lock().unwrap();
    st.rules = Some(rules);
    save_state_quiet(cfg, &st);
    let out = format!("{{\"ok\":true,\"rules\":{}}}", json::to_string(&scope::rules_json(st.rules.as_ref().unwrap())));
    Response::json("200 OK", out)
}

fn handle_scope_check(cfg: &Config, req: &Request) -> Response {
    let v = match parse_json_body(req) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let proposal = v.get("proposal").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
    if proposal.is_empty() {
        return json_error("400 Bad Request", "validation", "proposal is required");
    }
    if proposal.chars().count() > 4000 {
        return json_error("400 Bad Request", "validation", "proposal is longer than 4000 characters");
    }
    let rationale = v
        .get_any(&["rationale", "explanation", "why"])
        .and_then(|x| x.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if let Some(r) = &rationale {
        if r.chars().count() > 4000 {
            return json_error("400 Bad Request", "validation", "rationale is longer than 4000 characters");
        }
    }
    let mut st = cfg.hub_state.lock().unwrap();
    let decision = crate::rattle_integration::decide_scope(st.rules.as_ref(), &proposal, rationale.as_deref());
    let mut check: ScopeCheck = ScopeCheck {
        ts: scope::now_unix(),
        proposal: proposal.clone(),
        rationale: rationale.clone().unwrap_or_default(),
        verdict: decision.verdict,
        reason: decision.reason,
        recorded: decision.recorded,
        matched: decision.matched,
    };
    check.recorded = rationale.is_some();
    if check.recorded {
        st.log.push(check.clone());
        if st.log.len() > 500 {
            let drop_n = st.log.len() - 500;
            st.log.drain(0..drop_n);
        }
        save_state_quiet(cfg, &st);
    }
    let accepted = check.verdict == "in_scope";
    let out = format!(
        "{{\"ok\":true,\"verdict\":{},\"reason\":{},\"recorded\":{},\"accepted\":{},\
         \"matched\":{},\"proposal\":{},\"rationale\":{}}}",
        quote(&check.verdict),
        quote(&check.reason),
        check.recorded,
        accepted,
        scope::quoted_list(&check.matched),
        quote(&check.proposal),
        quote(&check.rationale)
    );
    Response::json("200 OK", out)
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
    let prelude = {
        let st = cfg.hub_state.lock().unwrap();
        scope::rules_prompt_block(st.brief.as_ref(), st.rules.as_ref())
    };
    let owned;
    let ask = if prelude.is_empty() {
        req
    } else {
        owned = {
            let mut a = req.clone();
            a.question = format!("{prelude}\nQUESTION:\n{}", req.question);
            a
        };
        &owned
    };
    let Some(bin) = resolve_lobby(cfg.lobby_bin.as_deref()) else {
        return json_error("503 Service Unavailable", "lobby_missing", MISSING_GROUP_MESSAGE);
    };
    if !has_group(&bin) {
        return json_error("503 Service Unavailable", "lobby_group_missing", MISSING_GROUP_MESSAGE);
    }
    match run_group(&bin, ask, cfg.timeout) {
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

pub fn guild_paths(cfg: &Config) -> GuildPaths<'_> {
    GuildPaths { queue: &cfg.guild_queue, log: &cfg.guild_log, systemctl: &cfg.systemctl_bin }
}

fn handle_guild_dispatch(cfg: &Config) -> Response {
    let (status, body) = guild::dispatch_response(&guild_paths(cfg));
    let status = match status {
        200 => "200 OK",
        404 => "404 Not Found",
        409 => "409 Conflict",
        _ => "502 Bad Gateway",
    };
    Response::json(status, body)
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

    if req.method == "GET" && path == "/api/guild" {
        return Response::json("200 OK", guild::status_json(&guild_paths(cfg)));
    }
    if req.method == "POST" && path == "/api/guild/dispatch" {
        return handle_guild_dispatch(cfg);
    }

    if req.method == "GET" && path == "/api/receipts" {
        return Response::json("200 OK", receipts_json(cfg));
    }

    if req.method == "GET" && path == "/brief" {
        return Response::json("200 OK", brief_get_json(cfg));
    }
    if req.method == "PUT" && path == "/brief" {
        return handle_put_brief(cfg, req);
    }
    if req.method == "GET" && path == "/rules" {
        return Response::json("200 OK", rules_get_json(cfg));
    }
    if req.method == "PUT" && path == "/rules" {
        return handle_put_rules(cfg, req);
    }
    if req.method == "POST" && path == "/scope/check" {
        return handle_scope_check(cfg, req);
    }
    if req.method == "GET" && path == "/scope/log" {
        return Response::json("200 OK", scope_log_json(cfg));
    }
    if req.method == "GET" && path == "/invite" {
        return Response::json("200 OK", invite_get_json(cfg));
    }
    // Legacy alias for clients that send POST /scope.
    if req.method == "POST" && path == "/scope" {
        return handle_scope_check(cfg, req);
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
