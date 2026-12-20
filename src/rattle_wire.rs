//! Wire format v1 for the lobby-hub scope gate decision core (see WIRE.md).
//!
//! The pure-Rust twin of `rattle/core/src/main.rt`: given BUILD RULES, a proposal and an optional
//! rationale, it answers the same line as the Rattle build. It calls
//! [`crate::scope::check_scope_at`] with a fixed timestamp, so the scope gate in `src/scope.rs`
//! stays the one source of truth for the decision.

use crate::scope::{check_scope_at, Rules};

/// Largest request body the core accepts, before the `too_large` refusal.
pub const MAX_INPUT: usize = 1 << 20;

/// One decoded request.
#[derive(Debug, Clone, PartialEq)]
pub struct ScopeRequest {
    /// `None` when the hub has no published rules yet (fails closed).
    pub rules: Option<Rules>,
    /// Raw proposal text.
    pub proposal: String,
    /// Raw rationale text, when the caller sent one.
    pub rationale: Option<String>,
}

/// The pure decision for one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeDecision {
    /// `in_scope`, `needs_explanation` or `out_of_scope`.
    pub verdict: String,
    /// Human reason, byte-identical to the core's.
    pub reason: String,
    /// True when a rationale was supplied (and therefore recorded by the caller).
    pub recorded: bool,
    /// Rules that matched, in rule order.
    pub matched: Vec<String>,
}

fn nibble(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    }
}

/// Decode one lowercase-hex field to UTF-8 text.
pub fn unhex(s: &str) -> Result<String, &'static str> {
    if !s.len().is_multiple_of(2) {
        return Err("bad_hex");
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    let b = s.as_bytes();
    for pair in b.chunks(2) {
        let hi = nibble(pair[0]).ok_or("bad_hex")?;
        let lo = nibble(pair[1]).ok_or("bad_hex")?;
        out.push(hi << 4 | lo);
    }
    String::from_utf8(out).map_err(|_| "bad_utf8")
}

/// Encode text as lowercase hex pairs.
pub fn hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

fn list_line(key: &str, items: &[String]) -> String {
    let mut out = format!("{key} {}", items.len());
    for item in items {
        out.push(' ');
        out.push_str(&hex(item));
    }
    out
}

fn parse_list_line(line: &str, prefix: &str, code: &'static str) -> Result<Vec<String>, &'static str> {
    let rest = line.strip_prefix(prefix).ok_or(code)?;
    let mut parts = rest.split(' ');
    let count_text = parts.next().ok_or(code)?;
    if count_text.is_empty() || count_text.len() > 9 || !count_text.bytes().all(|b| b.is_ascii_digit()) {
        return Err("bad_count");
    }
    let n: usize = count_text.parse().map_err(|_| "bad_count")?;
    let mut items = Vec::new();
    for p in parts {
        if items.len() >= n {
            return Err("bad_count");
        }
        items.push(unhex(p)?);
    }
    if items.len() != n {
        return Err("bad_count");
    }
    Ok(items)
}

/// Parse one request. Every deviation from the grammar is an error code, never a guess.
pub fn parse(input: &str) -> Result<ScopeRequest, &'static str> {
    let body = input.strip_suffix('\n').ok_or("bad_header")?;
    let mut lines = body.split('\n');
    if lines.next() != Some("LH1 SCOPE") {
        return Err("bad_header");
    }
    let rules_line = lines.next().ok_or("short_body")?;
    let has_rules = match rules_line.strip_prefix("RULES ").ok_or("bad_rules")? {
        "1" => true,
        "0" => false,
        _ => return Err("bad_rules"),
    };
    let goal_line = lines.next().ok_or("short_body")?;
    let goal = unhex(goal_line.strip_prefix("GOAL ").ok_or("bad_goal")?)?;
    let in_line = lines.next().ok_or("short_body")?;
    let in_scope = parse_list_line(in_line, "IN ", "bad_in")?;
    let out_line = lines.next().ok_or("short_body")?;
    let out_of_scope = parse_list_line(out_line, "OUT ", "bad_out")?;
    let art_line = lines.next().ok_or("short_body")?;
    let artifacts = parse_list_line(art_line, "ART ", "bad_art")?;
    let done_line = lines.next().ok_or("short_body")?;
    let definition_of_done = parse_list_line(done_line, "DONE ", "bad_done")?;
    let own_line = lines.next().ok_or("short_body")?;
    let ownership = parse_list_line(own_line, "OWN ", "bad_own")?;
    let proposal_line = lines.next().ok_or("short_body")?;
    let proposal = unhex(proposal_line.strip_prefix("PROPOSAL ").ok_or("bad_proposal")?)?;
    let rat_line = lines.next().ok_or("short_body")?;
    let rat_text = unhex(rat_line.strip_prefix("RAT ").ok_or("bad_rat")?)?;
    if lines.next().is_some() {
        return Err("trailing_data");
    }
    let rules = if has_rules {
        Some(Rules { goal, in_scope, out_of_scope, artifacts, definition_of_done, ownership, ..Rules::default() })
    } else {
        if !goal.is_empty()
            || !in_scope.is_empty()
            || !out_of_scope.is_empty()
            || !artifacts.is_empty()
            || !definition_of_done.is_empty()
            || !ownership.is_empty()
        {
            return Err("bad_rules");
        }
        None
    };
    let rationale = if rat_text.is_empty() { None } else { Some(rat_text) };
    Ok(ScopeRequest { rules, proposal, rationale })
}

/// Decide the scope verdict for a parsed request.
pub fn decide(req: &ScopeRequest) -> ScopeDecision {
    let c = check_scope_at(req.rules.as_ref(), &req.proposal, req.rationale.as_deref(), 0);
    ScopeDecision { verdict: c.verdict, reason: c.reason, recorded: c.recorded, matched: c.matched }
}

/// Decode a response line (`OK <verdict> <0|1> <hex-reason> <n> [<hex-match> ...]`).
pub fn decode_response(line: &str) -> Option<ScopeDecision> {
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
    let reason = unhex(fields.next()?).ok()?;
    let count: usize = fields.next()?.parse().ok()?;
    let mut matched = Vec::with_capacity(count);
    for _ in 0..count {
        matched.push(unhex(fields.next()?).ok()?);
    }
    if fields.next().is_some() {
        return None;
    }
    Some(ScopeDecision { verdict, reason, recorded, matched })
}

/// Full request-to-response step: always exactly one line without the LF.
pub fn handle(input: &str) -> String {
    match parse(input).map(|req| decide(&req)) {
        Err(code) => format!("ERR {code}"),
        Ok(d) => {
            let mut out =
                format!("OK {} {} {} {}", d.verdict, if d.recorded { 1 } else { 0 }, hex(&d.reason), d.matched.len());
            for m in &d.matched {
                out.push(' ');
                out.push_str(&hex(m));
            }
            out
        }
    }
}

/// Encode a request; the inverse of `parse` for valid inputs.
pub fn encode(rules: Option<&Rules>, proposal: &str, rationale: Option<&str>) -> String {
    let empty = Rules::default();
    let r = rules.unwrap_or(&empty);
    format!(
        "LH1 SCOPE\nRULES {}\nGOAL {}\n{}\n{}\n{}\n{}\n{}\nPROPOSAL {}\nRAT {}\n",
        if rules.is_some() { 1 } else { 0 },
        hex(&r.goal),
        list_line("IN", &r.in_scope),
        list_line("OUT", &r.out_of_scope),
        list_line("ART", &r.artifacts),
        list_line("DONE", &r.definition_of_done),
        list_line("OWN", &r.ownership),
        hex(proposal),
        hex(rationale.unwrap_or("")),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_rules() -> Rules {
        Rules {
            goal: "Build a lobby scope gate".into(),
            in_scope: vec![
                "PUT and GET /brief and /rules endpoints".into(),
                "scope gate rejects unrelated work".into(),
            ],
            out_of_scope: vec!["No telemetry or analytics".into()],
            artifacts: vec!["src/server.rs".into()],
            definition_of_done: vec!["verify with cargo test".into()],
            ownership: vec!["alpha touches src/server.rs".into()],
            ..Rules::default()
        }
    }

    #[test]
    fn encode_parse_round_trip() {
        let rules = sample_rules();
        let text = encode(Some(&rules), "Add a cryptocurrency price ticker", Some("it supports the scope gate"));
        let parsed = parse(&text).unwrap();
        assert_eq!(parsed.proposal, "Add a cryptocurrency price ticker");
        assert_eq!(parsed.rationale.as_deref(), Some("it supports the scope gate"));
        let got = parsed.rules.unwrap();
        assert_eq!(got.goal, rules.goal);
        assert_eq!(got.in_scope, rules.in_scope);
        assert_eq!(got.out_of_scope, rules.out_of_scope);
        assert_eq!(got.artifacts, rules.artifacts);
        assert_eq!(got.definition_of_done, rules.definition_of_done);
        assert_eq!(got.ownership, rules.ownership);
    }

    #[test]
    fn no_rules_round_trips() {
        let text = encode(None, "anything", None);
        let parsed = parse(&text).unwrap();
        assert!(parsed.rules.is_none());
        assert_eq!(parsed.rationale, None);
        assert!(handle(&text).starts_with("OK out_of_scope 0 "));
    }
}
