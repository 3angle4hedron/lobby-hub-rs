//! CLI entry point for `lobby-hub`.

use std::env;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use lobby_hub::server::{handle_connection, Config, VERSION};

fn print_help() {
    println!("lobby-hub {VERSION} — Lobby Group hub (Rust HTTP server on :8790)");
    println!();
    println!("Usage: lobby-hub [OPTIONS]");
    println!("       lobby-hub guild status|dispatch [--guild-queue F] [--guild-log F] [--systemctl-bin P]");
    println!();
    println!("Options:");
    println!("  --bind ADDR          Listen address (default 0.0.0.0)");
    println!("  --port PORT          Listen port (default 8790; 0 picks a free port)");
    println!("  --timeout SECS       `lobby group ask` timeout in seconds (default 180)");
    println!("  --token TOKEN        Require X-Lobby-Token header or ?token= on every route except /health");
    println!("  --lobby-bin PATH     Path to the `lobby` binary (default: $LOBBY_BIN, then PATH, ~/.local/bin)");
    println!("  --receipts-dir DIR   Group receipts directory (default ~/.local/share/lobby/group-receipts)");
    println!("  --profiles-dir DIR   Hermes profiles directory (default ~/.hermes/profiles)");
    println!("  --public-url URL     Public URL behind tailscale serve / cloudflared (invite links use it)");
    println!("  --state-file FILE    Brief / rules / scope log file (default ~/.local/share/lobby/hub/state.json)");
    println!("  --guild-queue FILE   Guild queue markdown (default ~/.hermes/powerkit-private/guild-queue.md)");
    println!("  --guild-log FILE     Guild loop log (default ~/.hermes/powerkit-private/guild-loop.log)");
    println!("  --systemctl-bin PATH systemctl used for the guild-loop.service state (default: systemctl)");
    println!("  -h, --help           Print this help");
    println!("  -V, --version        Print the version");
    println!();
    println!(
        "Routes: GET /, GET /health, GET /invite, GET/PUT /brief, GET/PUT /rules, POST /scope/check, GET /scope/log,"
    );
    println!("        GET /api/group, GET /api/receipts, POST /ask, GET /api/guild, POST /api/guild/dispatch");
}

fn next_value(args: &mut impl Iterator<Item = String>, flag: &str) -> String {
    match args.next() {
        Some(v) if !v.is_empty() => v,
        _ => {
            eprintln!("lobby-hub: {flag} needs a value");
            std::process::exit(2);
        }
    }
}

/// `lobby-hub guild status|dispatch`: same JSON as the HTTP routes, for the dashboard shim and scripts.
fn run_guild(cfg: &Config, sub: &str) -> i32 {
    let p = lobby_hub::server::guild_paths(cfg);
    match sub {
        "status" => {
            println!("{}", lobby_hub::guild::status_json(&p));
            0
        }
        "dispatch" => {
            let (status, body) = lobby_hub::guild::dispatch_response(&p);
            println!("{body}");
            if status == 200 {
                0
            } else {
                1
            }
        }
        other => {
            eprintln!("lobby-hub: guild needs `status` or `dispatch` (got {other:?})");
            2
        }
    }
}

fn main() {
    let mut cfg = Config::defaults();
    let mut args = env::args().skip(1).peekable();
    let guild_cmd = if args.peek().map(String::as_str) == Some("guild") {
        args.next();
        Some(args.next().unwrap_or_default())
    } else {
        None
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--bind" => cfg.bind = next_value(&mut args, "--bind"),
            "--port" => {
                let v = next_value(&mut args, "--port");
                match v.parse::<u16>() {
                    Ok(p) => cfg.port = p,
                    Err(_) => {
                        eprintln!("lobby-hub: --port must be a number 0..65535 (got {v:?})");
                        std::process::exit(2);
                    }
                }
            }
            "--timeout" => {
                let v = next_value(&mut args, "--timeout");
                match v.parse::<u64>() {
                    Ok(s) if (1..=3600).contains(&s) => cfg.timeout = Duration::from_secs(s),
                    _ => {
                        eprintln!("lobby-hub: --timeout must be seconds between 1 and 3600 (got {v:?})");
                        std::process::exit(2);
                    }
                }
            }
            "--token" => cfg.token = Some(next_value(&mut args, "--token")),
            "--lobby-bin" => cfg.lobby_bin = Some(PathBuf::from(next_value(&mut args, "--lobby-bin"))),
            "--receipts-dir" => cfg.receipts_dir = PathBuf::from(next_value(&mut args, "--receipts-dir")),
            "--profiles-dir" => cfg.profiles_dir = PathBuf::from(next_value(&mut args, "--profiles-dir")),
            "--public-url" => {
                cfg.public_url = next_value(&mut args, "--public-url").trim().trim_end_matches('/').to_string()
            }
            "--guild-queue" => cfg.guild_queue = PathBuf::from(next_value(&mut args, "--guild-queue")),
            "--guild-log" => cfg.guild_log = PathBuf::from(next_value(&mut args, "--guild-log")),
            "--systemctl-bin" => cfg.systemctl_bin = PathBuf::from(next_value(&mut args, "--systemctl-bin")),
            "--state-file" => cfg.state_file = PathBuf::from(next_value(&mut args, "--state-file")),
            "-h" | "--help" => {
                print_help();
                return;
            }
            "-V" | "--version" => {
                println!("lobby-hub {VERSION}");
                return;
            }
            other => {
                eprintln!("lobby-hub: unknown argument {other} (try --help)");
                std::process::exit(2);
            }
        }
    }

    if let Some(sub) = guild_cmd {
        std::process::exit(run_guild(&cfg, &sub));
    }

    let addr = format!("{}:{}", cfg.bind, cfg.port);
    let listener = match TcpListener::bind(&addr) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("lobby-hub: cannot bind {addr}: {e}");
            std::process::exit(1);
        }
    };
    let actual = listener.local_addr().map(|a| a.to_string()).unwrap_or_else(|_| addr.clone());
    if cfg.port == 0 {
        if let Ok(p) = listener.local_addr().map(|a| a.port()) {
            cfg.port = p;
        }
    }
    {
        let loaded = lobby_hub::scope::load_state(&cfg.state_file);
        if let Ok(mut st) = cfg.hub_state.lock() {
            *st = loaded;
        }
    }
    println!("lobby-hub {VERSION} listening on http://{actual}/");
    if !cfg.public_url.is_empty() {
        println!("lobby-hub public URL: {}", cfg.public_url);
    }
    let cfg = Arc::new(cfg);
    for stream in listener.incoming() {
        match stream {
            Ok(s) => {
                let cfg = Arc::clone(&cfg);
                thread::spawn(move || handle_connection(s, &cfg));
            }
            Err(e) => eprintln!("lobby-hub: accept error: {e}"),
        }
    }
}
