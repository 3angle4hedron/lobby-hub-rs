//! Wiring to the Rattle build of the lobby-hub scope gate decision core.
//!
//! The core is a separate process that speaks the wire format in `WIRE.md` on stdin/stdout
//! (never FFI). Rattle emits static x86-64 Linux only, so on every other target — or when the
//! binary is absent, exits non-zero or answers anything but `OK` — the pure-Rust twin in
//! [`crate::rattle_wire`] answers instead, and the two are held identical by the vectors and the
//! differential sweep in `tests/rattle_twin.rs`.
//!
//! The compiler (`rattle build`) is not the core: this module must never point at
//! `~/.local/share/rattle-toolchain/rattle-main/rattle/build/rattle`. The core binary is looked
//! up at `LOBBY_HUB_RATTLE_CORE_BIN` when set, then at the install path
//! `~/.local/share/lobby-hub/lobby-hub-rattle` (built by `rattle/build.sh`).

use crate::rattle_wire::{self, ScopeDecision};
use crate::scope::Rules;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Result of one core invocation.
#[derive(Debug)]
pub struct RattleResult {
    /// Exit code of the core process.
    pub status: i32,
    /// Captured stdout.
    pub stdout: String,
    /// Captured stderr.
    pub stderr: String,
}

/// True when this build runs on the only target Rattle emits binaries for.
pub fn is_supported_target() -> bool {
    cfg!(all(target_arch = "x86_64", target_os = "linux"))
}

/// Path of the Rattle core binary, or `None` when no binary has been built/installed.
pub fn core_binary() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("LOBBY_HUB_RATTLE_CORE_BIN") {
        if !path.is_empty() {
            let p = PathBuf::from(path);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let mut p = PathBuf::from(env!("HOME"));
    p.push(".local/share/lobby-hub/lobby-hub-rattle");
    if p.is_file() {
        return Some(p);
    }
    None
}

/// Run the core process on one wire request. `None` when the binary is missing or cannot spawn.
pub fn run_core(binary: &std::path::Path, request: &str) -> Option<RattleResult> {
    let mut child =
        Command::new(binary).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().ok()?;
    child.stdin.take().and_then(|mut stdin| stdin.write_all(request.as_bytes()).ok())?;
    let output = child.wait_with_output().ok()?;
    Some(RattleResult {
        status: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

/// Run the core binary and return its response line (LF stripped), or `None` on any failure.
fn ask_core(binary: &std::path::Path, request: &str) -> Option<String> {
    let res = run_core(binary, request)?;
    if res.status != 0 {
        return None;
    }
    let line = res.stdout.trim_end_matches('\n').to_string();
    if line.starts_with("OK ") {
        Some(line)
    } else {
        None
    }
}

fn decode_response(line: &str) -> Option<ScopeDecision> {
    let mut fields = line.split(' ');
    if fields.next() != Some("OK") {
        return None;
    }
    let verdict = fields.next()?.to_string();
    let recorded = match fields.next()? {
        "1" => true,
        "0" => false,
        _ => return None,
    };
    let reason = rattle_wire::unhex(fields.next()?).ok()?;
    let count: usize = fields.next()?.parse().ok()?;
    let mut matched = Vec::with_capacity(count);
    for _ in 0..count {
        matched.push(rattle_wire::unhex(fields.next()?).ok()?);
    }
    if fields.next().is_some() {
        return None;
    }
    Some(ScopeDecision { verdict, reason, recorded, matched })
}

/// Decide the scope verdict via the Rattle core process when available, else via the Rust twin.
/// Both paths answer the same wire request, so the answer is identical by construction of the
/// differential tests.
pub fn decide_scope(rules: Option<&Rules>, proposal: &str, rationale: Option<&str>) -> ScopeDecision {
    let request = rattle_wire::encode(rules, proposal, rationale);
    if is_supported_target() {
        if let Some(binary) = core_binary() {
            if let Some(line) = ask_core(&binary, &request) {
                if let Some(decision) = decode_response(&line) {
                    return decision;
                }
            }
        }
    }
    let req = rattle_wire::ScopeRequest {
        rules: rules.cloned(),
        proposal: proposal.to_string(),
        rationale: rationale.map(str::to_string),
    };
    rattle_wire::decide(&req)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scope::{check_scope_at, Rules};

    fn rules() -> Rules {
        Rules {
            goal: "Build a lobby scope gate".into(),
            in_scope: vec!["PUT and GET /brief and /rules endpoints".into()],
            out_of_scope: vec!["No telemetry or analytics".into()],
            ..Rules::default()
        }
    }

    #[test]
    fn decide_scope_always_answers_like_the_twin() {
        let r = rules();
        let got = decide_scope(Some(&r), "Add the GET /brief endpoint", None);
        let want = check_scope_at(Some(&r), "Add the GET /brief endpoint", None, 0);
        assert_eq!(got.verdict, want.verdict);
        assert_eq!(got.reason, want.reason);
        assert_eq!(got.recorded, want.recorded);
        assert_eq!(got.matched, want.matched);
    }

    #[test]
    fn core_binary_never_points_at_the_rattle_compiler() {
        if let Some(path) = core_binary() {
            let text = path.to_string_lossy().to_string();
            assert!(!text.contains("rattle-toolchain"), "core binary must be the built core, not the compiler: {text}");
        }
    }

    #[test]
    fn missing_rules_fail_closed() {
        let got = decide_scope(None, "Add a cryptocurrency price ticker", None);
        assert_eq!(got.verdict, "out_of_scope");
        assert!(got.reason.contains("no build rules"));
    }
}
