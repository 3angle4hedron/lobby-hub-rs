//! Integration tests: real `lobby-hub` process, real TCP, fake `lobby`
//! shell scripts for the group subcommand. No model calls.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::thread;
use std::time::Duration;

use lobby_hub::json::{self, Json};

struct Hub {
    child: Child,
    port: u16,
    _out: BufReader<ChildStdout>,
    dir: PathBuf,
}

impl Drop for Hub {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn temp_dir(tag: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("lobby-hub-it-{tag}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_script(path: &Path, body: &str) {
    fs::write(path, body).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(path).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(path, perms).unwrap();
    }
}

fn spawn_hub(dir: &Path, lobby: &Path, extra: &[&str], timeout: &str) -> Hub {
    let profiles = dir.join("profiles");
    fs::create_dir_all(profiles.join("eni")).unwrap();
    fs::create_dir_all(profiles.join("researcher")).unwrap();
    fs::create_dir_all(profiles.join("Bad Name")).unwrap();
    fs::write(profiles.join("not-a-dir"), "x").unwrap();
    let receipts = dir.join("receipts");
    fs::create_dir_all(&receipts).unwrap();

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_lobby-hub"));
    cmd.args(["--bind", "127.0.0.1", "--port", "0", "--timeout", timeout])
        .args(["--lobby-bin", lobby.to_str().unwrap()])
        .args(["--profiles-dir", profiles.to_str().unwrap()])
        .args(["--receipts-dir", receipts.to_str().unwrap()])
        .args(extra)
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = cmd.spawn().expect("spawn lobby-hub");
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    out.read_line(&mut line).expect("read startup line");
    let port = line
        .split("http://127.0.0.1:")
        .nth(1)
        .and_then(|s| s.split('/').next())
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or_else(|| panic!("bad startup line: {line:?}"));
    Hub { child, port, _out: out, dir: dir.to_path_buf() }
}

struct HttpResp {
    status: u16,
    headers: String,
    body: String,
}

fn http(port: u16, method: &str, path: &str, headers: &[(&str, &str)], body: Option<&str>) -> HttpResp {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let body = body.unwrap_or("");
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    req.push_str(body);
    stream.write_all(req.as_bytes()).unwrap();
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).unwrap();
    let text = String::from_utf8_lossy(&buf).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status =
        head.lines().next().and_then(|l| l.split_whitespace().nth(1)).and_then(|s| s.parse::<u16>().ok()).unwrap_or(0);
    HttpResp { status, headers: head.to_ascii_lowercase(), body: body.to_string() }
}

fn lobby_missing(dir: &Path) -> PathBuf {
    let p = dir.join("lobby-missing");
    write_script(
        &p,
        "#!/bin/sh\nif [ \"$1\" = group ] && [ \"$2\" = --help ]; then\n  echo 'error: unrecognized subcommand group' >&2\n  exit 2\nfi\nexit 2\n",
    );
    p
}

fn lobby_working(dir: &Path, args_file: &Path) -> PathBuf {
    let p = dir.join("lobby-working");
    let af = args_file.to_str().unwrap();
    write_script(
        &p,
        &format!(
            "#!/bin/sh\nif [ \"$1\" = group ] && [ \"$2\" = --help ]; then exit 0; fi\n\
             if [ \"$1\" = group ] && [ \"$2\" = ask ]; then\n  : > '{af}'\n  for a in \"$@\"; do printf '%s\\n' \"$a\" >> '{af}'; done\n  \
             printf '%s\\n' '{{\"dry_run\":false,\"question\":\"ship it\",\"users\":3,\"effort_plan\":{{\"global_effort\":\"high\",\"requested_effort\":\"high\",\"k\":2,\"selected\":[{{\"profile\":\"eni\",\"score\":7,\"effort\":\"high\"}},{{\"profile\":\"researcher\",\"score\":5,\"effort\":\"medium\"}}]}},\"selected\":[{{\"profile\":\"eni\",\"effort\":\"high\",\"score\":7,\"ok\":true,\"answer\":\"yes <b>bold</b>\",\"answer_excerpt\":\"yes <b>bold</b>\",\"peer_findings\":[{{\"from\":\"eni\",\"to\":\"researcher\",\"question\":\"inner?\",\"ok\":true,\"excerpt\":\"inner answer\"}}]}},{{\"profile\":\"researcher\",\"effort\":\"medium\",\"score\":5,\"ok\":true,\"answer\":\"details\",\"answer_excerpt\":\"details\",\"peer_findings\":[]}}],\"peer_asks\":[{{\"from\":\"eni\",\"to\":\"researcher\",\"question\":\"why?\",\"ok\":true,\"excerpt\":\"because\"}}],\"chair\":{{\"profile\":\"default\",\"ok\":true,\"answer\":\"ship it\",\"error\":null}},\"errors\":[],\"receipt\":\"/tmp/group-receipt.json\"}}'\n  exit 0\nfi\nexit 2\n"
        ),
    );
    p
}

const WORKING_EXPECTED: &[&str] = &[
    "group",
    "ask",
    "--question",
    "ship it? $(touch PWNED) 'quoted'",
    "--users",
    "3",
    "--profiles",
    "eni,researcher",
    "--max-profiles",
    "2",
    "--effort",
    "high",
    "--json",
];

#[test]
fn health_and_page_work_without_lobby_group() {
    let dir = temp_dir("missing");
    let lobby = lobby_missing(&dir);
    let hub = spawn_hub(&dir, &lobby, &[], "5");

    let health = http(hub.port, "GET", "/health", &[], None);
    assert_eq!(health.status, 200);
    let v = json::parse(&health.body).unwrap();
    assert_eq!(v.get("ok").and_then(Json::as_bool), Some(true));
    assert_eq!(v.get("lobby_group_available").and_then(Json::as_bool), Some(false));
    assert_eq!(v.get("service").and_then(Json::as_str), Some("lobby-hub"));

    let page = http(hub.port, "GET", "/", &[], None);
    assert_eq!(page.status, 200);
    assert!(page.body.contains("<title>Lobby Group</title>"));
    assert!(page.body.contains("Ask the group"));
    assert!(page.body.contains("value=\"eni\""));
    assert!(page.body.contains("value=\"researcher\""));
    assert!(!page.body.contains("Bad Name"));
    assert!(page.headers.contains("content-security-policy: default-src 'self'"));
    assert!(page.headers.contains("frame-ancestors 'self' http://127.0.0.1:*"));
    assert!(page.headers.contains("cache-control: no-store"));
    assert!(!page.headers.contains("x-frame-options"));
    // No external assets.
    assert!(!page.body.contains("src=\"http"));
    assert!(!page.body.contains("href=\"http"));
    assert!(!page.body.contains("https://"));

    for (method, path, body) in
        [("POST", "/ask", Some(r#"{"question":"hello"}"#)), ("GET", "/api/group?question=hello", None)]
    {
        let r = http(hub.port, method, path, &[("Content-Type", "application/json")], body);
        assert_eq!(r.status, 503, "{method} {path}: {}", r.body);
        let v = json::parse(&r.body).unwrap();
        assert_eq!(v.get("ok").and_then(Json::as_bool), Some(false));
        assert_eq!(v.get("code").and_then(Json::as_str), Some("lobby_group_missing"));
        assert!(v.get("error").and_then(Json::as_str).unwrap().contains("lobby group not installed yet"));
        assert!(r.headers.contains("cache-control: no-store"));
    }
}

#[test]
fn ask_runs_lobby_with_exact_argv_and_no_shell() {
    let dir = temp_dir("working");
    let args_file = dir.join("args.txt");
    let lobby = lobby_working(&dir, &args_file);
    let hub = spawn_hub(&dir, &lobby, &[], "5");

    let health = http(hub.port, "GET", "/health", &[], None);
    assert!(health.body.contains("\"lobby_group_available\":true"));

    let body = r#"{"question":"  ship it? $(touch PWNED) 'quoted'  ","users":3,"profiles":["eni","researcher"],"effort":"high","max_profiles":2}"#;
    let r = http(hub.port, "POST", "/ask", &[("Content-Type", "application/json")], Some(body));
    assert_eq!(r.status, 200, "{}", r.body);
    let v = json::parse(&r.body).unwrap();
    assert_eq!(v.get("ok").and_then(Json::as_bool), Some(true));
    let summary = v.get("summary").and_then(Json::as_str).unwrap();
    assert!(
        summary.contains("Plan — profiles: eni, researcher · score: eni=7, researcher=5 · effort: high"),
        "{summary}"
    );
    assert!(summary.contains("Answer — eni [high]\n  yes <b>bold</b>"), "{summary}");
    assert!(summary.contains("Answer — researcher [medium]\n  details"), "{summary}");
    assert!(summary.contains("Peer ask — eni → researcher: why?\n  Answer: because"), "{summary}");
    assert!(summary.contains("Chair verdict (default) — ship it"), "{summary}");
    assert!(summary.contains("Receipt — /tmp/group-receipt.json"), "{summary}");
    assert_eq!(v.get("receipt").and_then(Json::as_str), Some("/tmp/group-receipt.json"));
    let result = v.get("result").unwrap();
    assert_eq!(result.get("effort_plan").and_then(|p| p.get("global_effort")).and_then(Json::as_str), Some("high"));
    assert_eq!(result.get("chair").and_then(|c| c.get("answer")).and_then(Json::as_str), Some("ship it"));

    let got: Vec<String> = fs::read_to_string(&args_file).unwrap().lines().map(str::to_string).collect();
    let expected: Vec<String> = WORKING_EXPECTED.iter().map(|s| s.to_string()).collect();
    assert_eq!(got, expected);
    // The `$(touch PWNED)` part must never have been executed.
    assert!(!Path::new("PWNED").exists());
    assert!(!dir.join("PWNED").exists());

    // GET /api/group is the same pipeline with query parameters.
    let r = http(
        hub.port,
        "GET",
        "/api/group?question=what+is+up%3F&users=2&profiles=eni&effort=low&max_profiles=1",
        &[],
        None,
    );
    assert_eq!(r.status, 200, "{}", r.body);
    let v = json::parse(&r.body).unwrap();
    assert_eq!(v.get("ok").and_then(Json::as_bool), Some(true));
    let got: Vec<String> = fs::read_to_string(&args_file).unwrap().lines().map(str::to_string).collect();
    assert_eq!(
        got,
        vec![
            "group",
            "ask",
            "--question",
            "what is up?",
            "--users",
            "2",
            "--profiles",
            "eni",
            "--max-profiles",
            "1",
            "--effort",
            "low",
            "--json"
        ]
    );
}

#[test]
fn validation_rejects_bad_requests() {
    let dir = temp_dir("validate");
    let args_file = dir.join("args.txt");
    let lobby = lobby_working(&dir, &args_file);
    let hub = spawn_hub(&dir, &lobby, &[], "5");
    let hdrs = [("Content-Type", "application/json")];

    let cases: Vec<(String, u16, &str)> = vec![
        (r#"{"question":""}"#.into(), 400, "question is required"),
        (r#"{"question":"   "}"#.into(), 400, "question is required"),
        (r#"{}"#.into(), 400, "question is required"),
        (r#"{"question":123}"#.into(), 400, "question must be a string"),
        (format!(r#"{{"question":"{}"}}"#, "a".repeat(4001)), 400, "too long"),
        (r#"{"question":"q","users":0}"#.into(), 400, "users must be between"),
        (r#"{"question":"q","users":65}"#.into(), 400, "users must be between"),
        (r#"{"question":"q","users":"abc"}"#.into(), 400, "whole number"),
        (r#"{"question":"q","profiles":["../etc"]}"#.into(), 400, "invalid profile name"),
        (r#"{"question":"q","profiles":[]}"#.into(), 400, "profiles must not be empty"),
        (r#"{"question":"q","effort":"ultra"}"#.into(), 400, "effort must be one of"),
        (r#"{"question":"q","max_profiles":0}"#.into(), 400, "max_profiles must be between"),
        (r#"{"question":"q","max_profiles":33}"#.into(), 400, "max_profiles must be between"),
        ("not json".into(), 400, "invalid JSON body"),
        ("[]".into(), 400, "must be a JSON object"),
        (r#"{"question":"q"} trailing"#.into(), 400, "invalid JSON body"),
    ];
    for (body, status, needle) in cases {
        let r = http(hub.port, "POST", "/ask", &hdrs, Some(&body));
        assert_eq!(r.status, status, "body {body:?} -> {}", r.body);
        let v = json::parse(&r.body).unwrap();
        assert_eq!(v.get("code").and_then(Json::as_str), Some("validation"));
        assert!(v.get("error").and_then(Json::as_str).unwrap().contains(needle), "body {body:?}: got {}", r.body);
    }

    // GET validation too.
    let r = http(hub.port, "GET", "/api/group?question=q&users=999", &[], None);
    assert_eq!(r.status, 400);
    assert!(r.body.contains("users must be between"));

    // Oversized POST body is refused before parsing.
    let big = format!(r#"{{"question":"{}"}}"#, "a".repeat(17_000));
    let r = http(hub.port, "POST", "/ask", &hdrs, Some(&big));
    assert_eq!(r.status, 413);
    assert!(r.body.contains("too_large"));

    // None of the rejected requests reached the lobby binary.
    assert!(!args_file.exists());
}

#[test]
fn token_gate_covers_all_routes_but_health() {
    let dir = temp_dir("token");
    let args_file = dir.join("args.txt");
    let lobby = lobby_working(&dir, &args_file);
    let hub = spawn_hub(&dir, &lobby, &["--token", "s3cret"], "5");

    let health = http(hub.port, "GET", "/health", &[], None);
    assert_eq!(health.status, 200);

    for (method, path, body) in [
        ("GET", "/", None),
        ("GET", "/api/receipts", None),
        ("GET", "/api/group?question=q", None),
        ("POST", "/ask", Some(r#"{"question":"q"}"#)),
    ] {
        let r = http(hub.port, method, path, &[], body);
        assert_eq!(r.status, 401, "{method} {path}: {}", r.body);
        assert!(r.body.contains("unauthorized"));
    }

    // Wrong token refused.
    let r = http(hub.port, "POST", "/ask", &[("X-Lobby-Token", "wrong")], Some(r#"{"question":"q"}"#));
    assert_eq!(r.status, 401);

    // Header token works.
    let r = http(hub.port, "POST", "/ask", &[("X-Lobby-Token", "s3cret")], Some(r#"{"question":"q"}"#));
    assert_eq!(r.status, 200, "{}", r.body);

    // Query token works for the page and GET.
    let page = http(hub.port, "GET", "/?token=s3cret", &[], None);
    assert_eq!(page.status, 200);
    assert!(page.body.contains("\"s3cret\""));
    let r = http(hub.port, "GET", "/api/receipts?token=s3cret", &[], None);
    assert_eq!(r.status, 200);
    let r = http(hub.port, "GET", "/api/group?question=q&token=s3cret", &[], None);
    assert_eq!(r.status, 200, "{}", r.body);
    // Bearer header works too.
    let r = http(hub.port, "GET", "/api/receipts", &[("Authorization", "Bearer s3cret")], None);
    assert_eq!(r.status, 200);
}

#[test]
fn recent_receipts_show_on_page_and_api() {
    let dir = temp_dir("receipts");
    let lobby = lobby_missing(&dir);
    let hub = spawn_hub(&dir, &lobby, &[], "5");
    let receipts = hub.dir.join("receipts");
    for i in 0..7 {
        fs::write(
            receipts.join(format!("receipt-{i}.json")),
            format!("{{\"n\":{i},\"note\":\"<script>alert(1)</script>\"}}"),
        )
        .unwrap();
        thread::sleep(Duration::from_millis(15));
    }
    let page = http(hub.port, "GET", "/", &[], None);
    assert_eq!(page.status, 200);
    // Newest 5 shown, oldest 2 omitted.
    assert!(page.body.contains("receipt-6.json"));
    assert!(page.body.contains("receipt-2.json"));
    assert!(!page.body.contains("receipt-1.json"));
    assert!(!page.body.contains("receipt-0.json"));
    assert!(!page.body.contains("<script>alert(1)"));
    assert!(page.body.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));

    let api = http(hub.port, "GET", "/api/receipts", &[], None);
    assert_eq!(api.status, 200);
    let v = json::parse(&api.body).unwrap();
    let items = v.get("receipts").and_then(Json::as_array).unwrap();
    assert_eq!(items.len(), 5);
    assert_eq!(items[0].get("name").and_then(Json::as_str), Some("receipt-6.json"));
    assert!(items[0].get("preview").and_then(Json::as_str).unwrap().contains("<script>"));
}

#[test]
fn timeout_failure_and_non_json_output() {
    let dir = temp_dir("timeout");
    let slow = dir.join("lobby-slow");
    write_script(&slow, "#!/bin/sh\nif [ \"$1\" = group ] && [ \"$2\" = --help ]; then exit 0; fi\nexec sleep 10\n");
    let hub = spawn_hub(&dir, &slow, &[], "1");
    let r = http(hub.port, "POST", "/ask", &[], Some(r#"{"question":"q"}"#));
    assert_eq!(r.status, 504, "{}", r.body);
    assert!(r.body.contains("\"timeout\""));
    drop(hub);
    let _ = fs::remove_dir_all(&dir);

    let dir = temp_dir("fail");
    let fail = dir.join("lobby-fail");
    write_script(
        &fail,
        "#!/bin/sh\nif [ \"$1\" = group ] && [ \"$2\" = --help ]; then exit 0; fi\necho 'no healthy seats' >&2\nexit 3\n",
    );
    let hub = spawn_hub(&dir, &fail, &[], "5");
    let r = http(hub.port, "POST", "/ask", &[], Some(r#"{"question":"q"}"#));
    assert_eq!(r.status, 502, "{}", r.body);
    assert!(r.body.contains("\"lobby_failed\""));
    assert!(r.body.contains("no healthy seats"));
    drop(hub);
    let _ = fs::remove_dir_all(&dir);

    let dir = temp_dir("text");
    let text = dir.join("lobby-text");
    write_script(
        &text,
        "#!/bin/sh\nif [ \"$1\" = group ] && [ \"$2\" = --help ]; then exit 0; fi\nprintf 'plain text answer\\n'\n",
    );
    let hub = spawn_hub(&dir, &text, &[], "5");
    let r = http(hub.port, "POST", "/ask", &[], Some(r#"{"question":"q"}"#));
    assert_eq!(r.status, 200, "{}", r.body);
    let v = json::parse(&r.body).unwrap();
    assert_eq!(v.get("ok").and_then(Json::as_bool), Some(true));
    assert_eq!(v.get("result").and_then(Json::as_str), Some("plain text answer"));
}

#[test]
fn cors_preflight_and_missing_routes() {
    let dir = temp_dir("cors");
    let lobby = lobby_missing(&dir);
    let hub = spawn_hub(&dir, &lobby, &[], "5");

    let opt = http(hub.port, "OPTIONS", "/ask", &[("Origin", "null"), ("Access-Control-Request-Method", "POST")], None);
    assert_eq!(opt.status, 204);
    assert!(opt.headers.contains("access-control-allow-origin: *"));
    assert!(opt.headers.contains("access-control-allow-headers: content-type, x-lobby-token"));
    assert!(opt.headers.contains("access-control-allow-methods: get, post, options"));

    let r = http(hub.port, "GET", "/nope", &[], None);
    assert_eq!(r.status, 404);
    assert!(r.body.contains("not_found"));
    let r = http(hub.port, "POST", "/health", &[], None);
    assert_eq!(r.status, 404);
}
