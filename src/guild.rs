//! Guild page backend: live view of the private guild queue file, the
//! `guild-loop.service` user unit, the last loop round, and a dispatch action.
//!
//! The queue parser mirrors the loop script's own selection rule
//! (`grep -E '^[0-9]+\. \[ \]' | grep -v owner`) so the page never shows an item
//! as workable that the loop would skip, or the other way round.

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::json::quote;

/// The only unit this hub will ever query or start. Fixed, never taken from a request.
pub const GUILD_UNIT: &str = "guild-loop.service";

/// Bytes read from the end of the loop log; the log grows without bound (114 KB in one day).
const LOG_TAIL_BYTES: u64 = 256 * 1024;
const TITLE_CHARS: usize = 140;
const SYSTEMCTL_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueItem {
    /// `7` for a top-level item, `7a` / `22A` for a sub-item.
    pub id: String,
    pub done: bool,
    /// Same rule as the loop script: the line contains the lowercase word `owner`.
    pub owner: bool,
    pub sub: bool,
    pub title: String,
}

fn short_title(rest: &str) -> String {
    let cut = [" (round", " | ", " ROUND"].iter().filter_map(|m| rest.find(m)).min().unwrap_or(rest.len());
    let t = rest[..cut].trim();
    // chars(), not byte slicing: titles carry en dashes and backticks.
    t.chars().take(TITLE_CHARS).collect()
}

fn parse_marker(s: &str) -> Option<(bool, &str)> {
    let s = s.strip_prefix('[')?;
    let mark = s.chars().next()?;
    let done = match mark {
        ' ' => false,
        'x' | 'X' => true,
        _ => return None,
    };
    let rest = s[mark.len_utf8()..].strip_prefix(']')?;
    Some((done, rest.trim_start()))
}

pub fn parse_queue(text: &str) -> Vec<QueueItem> {
    let mut items = Vec::new();
    for line in text.lines() {
        let owner = line.contains("owner");
        let trimmed = line.trim_start();
        let sub = trimmed.len() != line.len();
        if !sub {
            let digits: String = line.chars().take_while(char::is_ascii_digit).collect();
            let Some(after) = line[digits.len()..].strip_prefix(". ") else { continue };
            if digits.is_empty() {
                continue;
            }
            if let Some((done, rest)) = parse_marker(after) {
                items.push(QueueItem { id: digits, done, owner, sub: false, title: short_title(rest) });
            }
        } else if let Some(after) = trimmed.strip_prefix("- ") {
            let Some((id, tail)) = after.split_once(' ') else { continue };
            if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
                continue;
            }
            if let Some((done, rest)) = parse_marker(tail) {
                items.push(QueueItem { id: id.to_string(), done, owner, sub: true, title: short_title(rest) });
            }
        }
    }
    items
}

/// First top-level open item the loop would actually work.
pub fn next_item(items: &[QueueItem]) -> Option<&QueueItem> {
    items.iter().find(|i| !i.sub && !i.done && !i.owner)
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct LastRound {
    pub cycle_line: String,
    pub metrics: String,
    pub receipt: String,
}

pub fn parse_last_round(log: &str) -> LastRound {
    let mut r = LastRound::default();
    for line in log.lines() {
        if line.contains(" cycle ") && (line.contains(": lobby rc=") || line.contains("dispatching")) {
            r.cycle_line = line.to_string();
        } else if line.starts_with("group metrics:") {
            r.metrics = line.to_string();
        } else if let Some(p) = line.strip_prefix("receipt: ") {
            r.receipt = p.trim().to_string();
        }
    }
    r
}

/// Read at most `LOG_TAIL_BYTES` from the end of `path`; a cut first line is dropped.
pub fn read_tail(path: &Path) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let start = len.saturating_sub(LOG_TAIL_BYTES);
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = Vec::new();
    f.take(LOG_TAIL_BYTES).read_to_end(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf).into_owned();
    Some(if start > 0 { text.split_once('\n').map(|x| x.1.to_string()).unwrap_or_default() } else { text })
}

/// Run `systemctl --user <args>` with a hard timeout. Argv only, never a shell.
fn systemctl(bin: &Path, args: &[&str]) -> Result<(bool, String), String> {
    let mut child = Command::new(bin)
        .arg("--user")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot run {}: {e}", bin.display()))?;
    let t0 = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if t0.elapsed() > SYSTEMCTL_TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("systemctl timed out".to_string());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(format!("systemctl wait failed: {e}")),
        }
    }
    let out = child.wait_with_output().map_err(|e| format!("systemctl output: {e}"))?;
    let text =
        String::from_utf8_lossy(if out.stdout.is_empty() { &out.stderr } else { &out.stdout }).trim().to_string();
    Ok((out.status.success(), text))
}

/// `active`, `inactive`, `failed`, … or `unknown` when systemctl cannot be asked.
pub fn unit_state(bin: &Path) -> String {
    match systemctl(bin, &["is-active", GUILD_UNIT]) {
        Ok((_, s)) if !s.is_empty() => s.lines().next().unwrap_or("unknown").to_string(),
        _ => "unknown".to_string(),
    }
}

/// Timestamp text from `systemctl show -p ActiveEnterTimestamp --value`; `n/a` and blank mean none.
pub fn parse_since(raw: &str) -> String {
    let t = raw.trim();
    if t == "n/a" {
        String::new()
    } else {
        t.to_string()
    }
}

/// When the unit last entered `active`; empty unless it is running now.
fn unit_since(bin: &Path, state: &str) -> String {
    if !is_running(state) {
        return String::new();
    }
    match systemctl(bin, &["show", GUILD_UNIT, "-p", "ActiveEnterTimestamp", "--value"]) {
        Ok((true, out)) => parse_since(&out),
        _ => String::new(),
    }
}

pub fn is_running(state: &str) -> bool {
    matches!(state, "active" | "activating" | "reloading")
}

fn item_json(i: &QueueItem) -> String {
    format!(
        "{{\"id\":{},\"done\":{},\"owner\":{},\"sub\":{},\"title\":{}}}",
        quote(&i.id),
        i.done,
        i.owner,
        i.sub,
        quote(&i.title)
    )
}

pub struct GuildPaths<'a> {
    pub queue: &'a Path,
    pub log: &'a Path,
    pub systemctl: &'a Path,
}

pub fn status_json(p: &GuildPaths) -> String {
    let queue_text = fs::read_to_string(p.queue).ok();
    let items = queue_text.as_deref().map(parse_queue).unwrap_or_default();
    let top: Vec<&QueueItem> = items.iter().filter(|i| !i.sub).collect();
    let open: Vec<&QueueItem> = top.iter().copied().filter(|i| !i.done).collect();
    let owner_open = open.iter().filter(|i| i.owner).count();
    let work_open = open.len() - owner_open;
    let round = read_tail(p.log).map(|t| parse_last_round(&t)).unwrap_or_default();
    let state = unit_state(p.systemctl);
    let since = unit_since(p.systemctl, &state);
    let next = next_item(&items).map(item_json).unwrap_or_else(|| "null".to_string());
    let rows: Vec<String> = items.iter().map(item_json).collect();
    format!(
        "{{\"ok\":true,\"queue_found\":{},\"unit\":{},\"loop_state\":{},\"since\":{},\"total\":{},\"done\":{},\"open\":{},\"owner_open\":{},\"workable_open\":{},\"next\":{},\"last_round\":{{\"cycle\":{},\"metrics\":{},\"receipt\":{}}},\"items\":[{}]}}",
        queue_text.is_some(),
        quote(GUILD_UNIT),
        quote(&state),
        quote(&since),
        top.len(),
        top.len() - open.len(),
        open.len(),
        owner_open,
        work_open,
        next,
        quote(&round.cycle_line),
        quote(&round.metrics),
        quote(&round.receipt),
        rows.join(",")
    )
}

pub enum Dispatch {
    Started { next: String, state: String },
    AlreadyRunning { state: String },
    QueueClear,
    QueueMissing,
    Failed(String),
}

/// Start the guild loop unit. Idempotent: a running loop is reported, never restarted,
/// so a double click cannot kill a round in flight.
pub fn dispatch(p: &GuildPaths) -> Dispatch {
    let Ok(text) = fs::read_to_string(p.queue) else { return Dispatch::QueueMissing };
    let items = parse_queue(&text);
    let Some(next) = next_item(&items).map(item_json) else { return Dispatch::QueueClear };
    let state = unit_state(p.systemctl);
    if is_running(&state) {
        return Dispatch::AlreadyRunning { state };
    }
    match systemctl(p.systemctl, &["start", GUILD_UNIT]) {
        Ok((true, _)) => Dispatch::Started { next, state: unit_state(p.systemctl) },
        Ok((false, msg)) => Dispatch::Failed(msg),
        Err(e) => Dispatch::Failed(e),
    }
}

/// Dispatch as an HTTP-shaped (status, JSON body) pair; shared by the route and the CLI.
pub fn dispatch_response(p: &GuildPaths) -> (u16, String) {
    let err = |status: u16, code: &str, msg: &str| {
        (status, format!("{{\"ok\":false,\"code\":{},\"error\":{}}}", quote(code), quote(msg)))
    };
    match dispatch(p) {
        Dispatch::Started { next, state } => {
            (200, format!("{{\"ok\":true,\"started\":true,\"loop_state\":{},\"next\":{next}}}", quote(&state)))
        }
        Dispatch::AlreadyRunning { state } => {
            err(409, "already_running", &format!("guild loop is already {state}; it works the next item itself"))
        }
        Dispatch::QueueClear => err(409, "queue_clear", "no open non-owner item left in the queue"),
        Dispatch::QueueMissing => err(404, "queue_missing", "guild queue file not found"),
        Dispatch::Failed(e) => err(502, "dispatch_failed", &e.chars().take(400).collect::<String>()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const Q: &str = "# Guild queue\n\
1. [x] done thing (round 1: ok)\n\
2. [ ] Seats: builder - owner decisions\n\
3. [ ] Build a Guild page – sidebar | note\n\
\x20  - 3a [ ] sub open\n\
\x20  - 3b [x] sub done\n\
4. [ ] later item\n\
not an item\n\
10. [X] big\n";

    #[test]
    fn parses_ids_marks_and_titles() {
        let it = parse_queue(Q);
        let ids: Vec<&str> = it.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["1", "2", "3", "3a", "3b", "4", "10"]);
        assert!(it[0].done && !it[1].done && it[6].done);
        assert_eq!(it[0].title, "done thing");
        assert_eq!(it[2].title, "Build a Guild page – sidebar");
        assert!(it[3].sub && it[3].id == "3a");
    }

    #[test]
    fn owner_rule_matches_loop_script() {
        let it = parse_queue(Q);
        assert!(it[1].owner);
        assert!(!it[2].owner);
        assert_eq!(next_item(&it).unwrap().id, "3");
    }

    #[test]
    fn next_skips_done_owner_and_subitems() {
        let q = "1. [x] a\n2. [ ] needs owner\n   - 2a [ ] sub\n";
        assert!(next_item(&parse_queue(q)).is_none());
    }

    #[test]
    fn multibyte_title_cut_does_not_panic() {
        let long = format!("1. [ ] {}\n", "–".repeat(400));
        let it = parse_queue(&long);
        assert_eq!(it[0].title.chars().count(), TITLE_CHARS);
    }

    #[test]
    fn malformed_markers_are_ignored() {
        assert!(parse_queue("1. [?] x\n1.[ ] y\n. [ ] z\n1. [ x\n").is_empty());
        assert!(parse_queue("").is_empty());
    }

    #[test]
    fn last_round_takes_the_latest_lines() {
        let log = "2026-12-19T01:00:00-06:00 cycle 5: 13 open item(s); dispatching\n\
group metrics: rounds=1 stopped=no_answer wall_ms=1\n\
receipt: /r/a.json\n\
2026-12-19T02:00:00-06:00 cycle 5: lobby rc=0\n\
group metrics: rounds=3 stopped=done wall_ms=2\n\
receipt: /r/b.json\n";
        let r = parse_last_round(log);
        assert!(r.cycle_line.ends_with("cycle 5: lobby rc=0"));
        assert!(r.metrics.contains("stopped=done"));
        assert_eq!(r.receipt, "/r/b.json");
        assert_eq!(parse_last_round(""), LastRound::default());
    }

    #[test]
    fn since_is_the_trimmed_timestamp_or_empty() {
        assert_eq!(parse_since("Sat 2026-12-19 00:38:12 CST\n"), "Sat 2026-12-19 00:38:12 CST");
        assert_eq!(parse_since(""), "");
        assert_eq!(parse_since("n/a\n"), "");
    }

    #[test]
    fn status_json_carries_since_key() {
        let missing = Path::new("/nonexistent/guild-test");
        let p = GuildPaths { queue: missing, log: missing, systemctl: missing };
        assert!(status_json(&p).contains("\"since\":\"\""));
    }

    #[test]
    fn running_states() {
        assert!(is_running("active") && is_running("activating"));
        assert!(!is_running("inactive") && !is_running("failed") && !is_running("unknown"));
    }
}
