//! Conformance: every vector in vectors/scope-v1.jsonl must produce the recorded response
//! through the wire codec, both in-process (the Rust twin) and through the real Rattle binary
//! when `LOBBY_HUB_RATTLE_CORE_BIN` names it (`rattle/check.sh` sets it). A vector both sides
//! pass is the only thing "agree" means.

use lobby_hub::json::{parse as parse_json, Json};
use lobby_hub::rattle_wire::{decode_response, encode, handle, unhex};
use lobby_hub::scope::Rules;
use std::collections::BTreeSet;
use std::io::Write;
use std::process::{Command, Stdio};

fn vectors() -> Vec<Json> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/vectors/scope-v1.jsonl")).unwrap();
    text.lines().map(|l| parse_json(l).unwrap()).collect()
}

fn s(v: &Json, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn list(v: &Json, key: &str) -> Vec<String> {
    v.get(key)
        .and_then(|x| x.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
        .unwrap_or_default()
}

fn rules_of(v: &Json) -> Option<Rules> {
    let r = v.get("rules")?;
    r.as_object()?;
    Some(Rules {
        goal: s(r, "goal"),
        in_scope: list(r, "in_scope"),
        out_of_scope: list(r, "out_of_scope"),
        artifacts: list(r, "artifacts"),
        definition_of_done: list(r, "definition_of_done"),
        ownership: list(r, "ownership"),
        ..Rules::default()
    })
}

fn request(v: &Json) -> String {
    if let Some(raw) = v.get("raw").and_then(|x| x.as_str()) {
        return raw.to_string();
    }
    let rules = rules_of(v);
    let rationale = v.get("rationale").and_then(|x| x.as_str());
    encode(rules.as_ref(), &s(v, "proposal"), rationale)
}

fn core_path() -> Option<String> {
    match std::env::var("LOBBY_HUB_RATTLE_CORE_BIN") {
        Ok(path) => {
            assert!(std::path::Path::new(&path).is_file(), "LOBBY_HUB_RATTLE_CORE_BIN {path} is not a file");
            Some(path)
        }
        Err(_) => None,
    }
}

fn run_binary_bytes(binary: &str, req: &[u8]) -> String {
    let mut child = Command::new(binary).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(req).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "core exited {}", out.status);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.ends_with('\n'), "response must end in LF: {text:?}");
    text.trim_end_matches('\n').to_string()
}

fn run_binary(binary: &str, req: &str) -> String {
    run_binary_bytes(binary, req.as_bytes())
}

#[test]
fn vectors_pass_in_process() {
    let all = vectors();
    assert!(all.len() >= 100, "vector file shrank to {}", all.len());
    for v in &all {
        let name = s(v, "name");
        let got = handle(&request(v));
        assert_eq!(got, s(v, "expect"), "{name}");
        if v.get("raw").is_some() {
            continue;
        }
        let d = decode_response(&got).unwrap_or_else(|| panic!("{name}: response does not decode: {got}"));
        assert_eq!(d.verdict, s(v, "verdict"), "{name}");
        assert_eq!(d.recorded, v.get("recorded").and_then(|x| x.as_bool()).unwrap(), "{name}");
        assert_eq!(d.reason, s(v, "reason"), "{name}");
        assert_eq!(d.matched, list(v, "matched"), "{name}");
    }
}

#[test]
fn vectors_pass_through_the_binary() {
    let Some(binary) = core_path() else {
        return;
    };
    for v in &vectors() {
        assert_eq!(run_binary(&binary, &request(v)), s(v, "expect"), "{}", s(v, "name"));
    }
}

/// A vector set that never expects a refusal, or never expects a verdict, would pass a core
/// that accepts everything or refuses everything.
#[test]
fn vectors_cover_every_outcome_and_refusal_code() {
    let all = vectors();
    let seen: BTreeSet<String> = all
        .iter()
        .map(|v| {
            let e = s(v, "expect");
            if e.starts_with("OK ") {
                e.split(' ').nth(1).unwrap().to_string()
            } else {
                e
            }
        })
        .collect();
    for want in [
        "in_scope",
        "needs_explanation",
        "out_of_scope",
        "ERR bad_header",
        "ERR bad_rules",
        "ERR bad_goal",
        "ERR bad_in",
        "ERR bad_out",
        "ERR bad_art",
        "ERR bad_done",
        "ERR bad_own",
        "ERR bad_proposal",
        "ERR bad_rat",
        "ERR bad_count",
        "ERR bad_hex",
        "ERR bad_utf8",
        "ERR short_body",
        "ERR trailing_data",
    ] {
        assert!(seen.contains(want), "no vector expects {want}");
    }
    let recorded_yes = all
        .iter()
        .filter(|v| s(v, "expect").starts_with("OK ") && v.get("recorded") == Some(&Json::Bool(true)))
        .count();
    let recorded_no = all
        .iter()
        .filter(|v| s(v, "expect").starts_with("OK ") && v.get("recorded") == Some(&Json::Bool(false)))
        .count();
    assert!(recorded_yes >= 10 && recorded_no >= 10, "recorded coverage {recorded_yes}/{recorded_no}");
    let matched_some = all
        .iter()
        .filter(|v| v.get("matched").and_then(|x| x.as_array()).map(|a| !a.is_empty()).unwrap_or(false))
        .count();
    let matched_none = all
        .iter()
        .filter(|v| v.get("matched").and_then(|x| x.as_array()).map(|a| a.is_empty()).unwrap_or(false))
        .count();
    assert!(matched_some >= 10 && matched_none >= 10, "matched coverage {matched_some}/{matched_none}");
    // Rule-kind coverage: vectors that accept via artifact, goal and in_scope rule text.
    let reasons: Vec<String> =
        all.iter().filter(|v| s(v, "expect").starts_with("OK in_scope")).map(|v| s(v, "reason")).collect();
    for needle in ["src/server.rs", "Build a lobby scope gate", "scope gate rejects unrelated work", "brief"] {
        assert!(reasons.iter().any(|r| r.contains(needle)), "no in_scope vector matched {needle}");
    }
}

/// A well-formed request must never answer like a malformed one, and vice versa.
#[test]
fn malformed_requests_fail_loud_and_never_ok() {
    let binary = core_path();
    let sample = Rules {
        goal: "Build a lobby scope gate".into(),
        in_scope: vec!["PUT and GET /brief and /rules endpoints".into()],
        out_of_scope: vec!["No telemetry or analytics".into()],
        ..Rules::default()
    };
    let good = encode(Some(&sample), "Add the GET /brief endpoint", None);
    let ok = handle(&good);
    assert!(ok.starts_with("OK in_scope "), "{ok}");
    let cases: &[(&str, String, &str)] = &[
        ("empty", String::new(), "ERR bad_header"),
        ("no-final-lf", good.trim_end().to_string(), "ERR bad_header"),
        ("wrong-version", good.replace("LH1 SCOPE", "LH2 SCOPE"), "ERR bad_header"),
        ("crlf", good.replace('\n', "\r\n"), "ERR bad_header"),
        ("bad-rules", good.replace("RULES 1", "RULES 9"), "ERR bad_rules"),
        ("bad-goal", good.replace("GOAL ", "GOL "), "ERR bad_goal"),
        ("bad-in", good.replace("IN 1 ", "INX 1 "), "ERR bad_in"),
        ("bad-out", good.replace("OUT 1 ", "OUTX 1 "), "ERR bad_out"),
        ("bad-art", good.replace("ART 0", "ART"), "ERR bad_art"),
        ("bad-done", good.replace("DONE 0", "DONE"), "ERR bad_done"),
        ("bad-own", good.replace("OWN 0", "OWN"), "ERR bad_own"),
        ("bad-proposal", good.replace("PROPOSAL ", "PROP "), "ERR bad_proposal"),
        ("bad-rat", good.replace("RAT ", "RATE "), "ERR bad_rat"),
        ("bad-count", good.replace("IN 1 ", "IN 2 "), "ERR bad_count"),
        ("odd-hex", good.replace("GOAL ", "GOAL 6"), "ERR bad_hex"),
        ("upper-hex", good.replace("GOAL ", "GOAL 4E"), "ERR bad_hex"),
        ("non-hex", good.replace("GOAL ", "GOAL zz"), "ERR bad_hex"),
        (
            "bad-utf8",
            good.replace(
                &format!("PROPOSAL {}", lobby_hub::rattle_wire::hex("Add the GET /brief endpoint")),
                "PROPOSAL ff",
            ),
            "ERR bad_utf8",
        ),
        ("trailing", format!("{good}00\n"), "ERR trailing_data"),
        ("short", "LH1 SCOPE\nRULES 1\nGOAL \n".to_string(), "ERR short_body"),
    ];
    for (name, req, want) in cases {
        let got = handle(req);
        assert_eq!(&got, want, "{name}");
        assert!(!got.starts_with("OK"), "{name} must never answer OK");
        if let Some(binary) = &binary {
            let got = run_binary(binary, req);
            assert_eq!(&got, want, "{name} via binary");
            assert!(!got.starts_with("OK"), "{name} must never answer OK via binary");
        }
    }
}

#[test]
fn encode_parse_round_trip() {
    let sample = Rules {
        goal: "Gate".into(),
        in_scope: vec!["write parser".into()],
        out_of_scope: vec!["no telemetry".into()],
        artifacts: vec!["src/lib.rs".into()],
        definition_of_done: vec!["cargo test passes".into()],
        ownership: vec!["bob owns docs/".into()],
        ..Rules::default()
    };
    let text = encode(Some(&sample), "write parser", Some("because"));
    let req = lobby_hub::rattle_wire::parse(&text).unwrap();
    let r = req.rules.unwrap();
    assert_eq!(r.goal, "Gate");
    assert_eq!(r.in_scope, vec!["write parser".to_string()]);
    assert_eq!(r.out_of_scope, vec!["no telemetry".to_string()]);
    assert_eq!(r.artifacts, vec!["src/lib.rs".to_string()]);
    assert_eq!(r.definition_of_done, vec!["cargo test passes".to_string()]);
    assert_eq!(r.ownership, vec!["bob owns docs/".to_string()]);
    assert_eq!(req.proposal, "write parser");
    assert_eq!(req.rationale.as_deref(), Some("because"));
}

#[test]
fn oversized_input_is_refused_by_the_binary() {
    let Some(binary) = core_path() else {
        return;
    };
    let big = "0".repeat((1 << 20) + 16);
    assert_eq!(run_binary(&binary, &big), "ERR too_large");
}

#[test]
fn oversized_input_is_too_large_even_when_the_cut_splits_a_utf8_sequence() {
    let Some(binary) = core_path() else {
        return;
    };
    let mut data = b"LH1 SCOPE\n".to_vec();
    data.resize((1 << 20) - 1, b'a');
    data.extend_from_slice("€".as_bytes());
    assert!(data.len() > (1 << 20));
    assert_eq!(run_binary_bytes(&binary, &data), "ERR too_large");
}

/// Differential check of the Rattle build against the twin on pseudo-random requests. Only runs
/// when `LOBBY_HUB_RATTLE_CORE_BIN` names that build; fixed vectors cannot cover the cross
/// product of rule texts, proposals, rationales and whitespace shapes. The pools are ASCII-only:
/// Rattle folds with `to_ascii_lowercase` while the twin's `lower` helpers fold ASCII in the same
/// places, so the two stay comparable.
#[test]
fn other_build_agrees_with_the_twin_on_random_requests() {
    let Some(binary) = core_path() else {
        return;
    };
    const GOALS: &[&str] = &[
        "Build a lobby scope gate",
        "Ship the router",
        "Gate",
        "",
        "Keep the parser fast and small",
        "Wire lobby-hub to the rattle core",
    ];
    const IN_RULES: &[&str] = &[
        "PUT and GET /brief and /rules endpoints",
        "scope gate rejects unrelated work",
        "write parser",
        "touch only src/lib.rs",
        "edit src/server.rs",
        "cargo test passes",
        "endpoint handler",
        "small fast parser",
        "hub endpoints",
    ];
    const OUT_RULES: &[&str] = &[
        "No telemetry or analytics",
        "no logs/traces or metrics",
        "must not edit config",
        "do not delete data",
        "never send mail",
        "without approval commit",
        "exclude vendor code",
        "avoid global state",
        "forbid shell exec",
        "Unrelated work outside the deliverables and constraints",
        "Anything not listed under in_scope or artifacts",
        "",
        "prohibited: dark pattern",
        "off limits: legacy folder",
        "out of scope: mobile app",
    ];
    const ARTIFACTS: &[&str] = &["src/server.rs", "src/scope.rs", "src/router.rs", "docs/guide.md", "parser.rs"];
    const DONE: &[&str] = &["verify with cargo test", "The lobby verify command passes on main", "cargo test passes"];
    const OWNERSHIP: &[&str] = &["alpha touches src/server.rs", "bob owns docs/", ""];
    const PROPOSALS: &[&str] = &[
        "Add a cryptocurrency price ticker",
        "Add the GET /brief endpoint",
        "add telemetry collection",
        "collect analytics nightly",
        "write parser",
        "write parser today",
        "touch only src/lib.rs",
        "edit src/server.rs",
        "scope gate rejects unrelated work",
        "anything not listed under in_scope or artifacts",
        "unrelated work outside the deliverables and constraints",
        "lobby gate",
        "alpha",
        "cargo",
        "x y z",
        "",
        "   ",
        "build a lobby scope gate",
        "ADD TELEMETRY COLLECTION",
        "telemetry and traces",
        "keep traces",
        "show metrics",
        "write\tparser\nnow",
        "write_parser_task",
        "parser",
        "delete data now",
        "touch secrets now",
        "mobile app here",
        "café 42",
        "a very long proposal with many words that still does not cite any rule at all",
    ];
    const RATIONALES: &[&str] = &[
        "",
        "   ",
        "xyz",
        "it relates.",
        "hub endpoint",
        "brief endpoint",
        "lobby gates!",
        "bananas apples oranges only",
        "build a lobby scope gate and edit src/server.rs",
        "It serves the scope gate rejects unrelated work rule",
        "it supports the scope gate deliverables for the /brief endpoint tests",
        "no telemetry or analytics but it lists lobby",
        "this cites nothing but is long enough",
        "write parser because",
    ];
    const WORDS: &[&str] = &[
        "add",
        "write",
        "parser",
        "brief",
        "scope",
        "gate",
        "lobby",
        "telemetry",
        "analytics",
        "cargo",
        "test",
        "src",
        "server",
        "rs",
        "lobby-hub",
        "unrelated",
        "work",
        "no",
        "not",
        "must",
        "never",
        "avoid",
        "x",
        "42",
        "deadbe12",
        "a_b",
        "with",
        "the",
        "and",
        "dry",
        "hub",
        "endpoint",
        "endpoints",
        "rules",
        "verify",
        "data",
    ];
    let mut state: u64 = 0x9E3779B97F4A7C15;
    let mut next = move || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (state >> 33) as usize
    };
    let mut verdicts: BTreeSet<String> = BTreeSet::new();
    let mut saw_recorded = false;
    let mut saw_unrecorded = false;
    let mut saw_matched = false;
    let mut saw_unmatched = false;
    let pick_list = |next: &mut dyn FnMut() -> usize, pool: &[&str]| -> Vec<String> {
        let n = next() % 4;
        let mut out = Vec::new();
        for _ in 0..n {
            let item = pool[next() % pool.len()];
            if !out.iter().any(|x: &String| x == item) {
                out.push(item.to_string());
            }
        }
        out
    };
    for i in 0..1200 {
        let rules: Option<Rules> = if i % 29 == 0 {
            None
        } else if i % 5 == 0 {
            // Decision-wrinkle template: fixed sample rules with random fields mixed in.
            let mut r = Rules {
                goal: GOALS[next() % GOALS.len()].to_string(),
                in_scope: pick_list(&mut next, IN_RULES),
                out_of_scope: pick_list(&mut next, OUT_RULES),
                artifacts: pick_list(&mut next, ARTIFACTS),
                definition_of_done: pick_list(&mut next, DONE),
                ownership: pick_list(&mut next, OWNERSHIP),
                ..Rules::default()
            };
            if r.in_scope.is_empty() && r.artifacts.is_empty() && r.goal.is_empty() {
                r.goal = "Ship the router".to_string();
            }
            Some(r)
        } else {
            Some(Rules {
                goal: GOALS[next() % GOALS.len()].to_string(),
                in_scope: pick_list(&mut next, IN_RULES),
                out_of_scope: pick_list(&mut next, OUT_RULES),
                artifacts: pick_list(&mut next, ARTIFACTS),
                definition_of_done: pick_list(&mut next, DONE),
                ownership: pick_list(&mut next, OWNERSHIP),
                ..Rules::default()
            })
        };
        let proposal = if i % 7 == 0 {
            // Free-form ASCII proposal from the word pool.
            let n = 1 + next() % 7;
            let mut p = String::new();
            for j in 0..n {
                if j > 0 {
                    p.push(if next() % 6 == 0 { '\t' } else { ' ' });
                }
                p.push_str(WORDS[next() % WORDS.len()]);
            }
            p
        } else {
            PROPOSALS[next() % PROPOSALS.len()].to_string()
        };
        let rationale = if next() % 3 == 0 {
            let n = 1 + next() % 8;
            let mut r = String::new();
            for j in 0..n {
                if j > 0 {
                    r.push(' ');
                }
                r.push_str(WORDS[next() % WORDS.len()]);
            }
            Some(r)
        } else {
            let r = RATIONALES[next() % RATIONALES.len()];
            if r.is_empty() {
                None
            } else {
                Some(r.to_string())
            }
        };
        let req = encode(rules.as_ref(), &proposal, rationale.as_deref());
        let twin = handle(&req);
        let got = run_binary(&binary, &req);
        assert_eq!(got, twin, "case {i}: proposal={proposal:?} rationale={rationale:?} rules={rules:?}");
        if let Some(d) = decode_response(&twin) {
            if d.verdict == "in_scope" && !d.recorded {
                saw_unrecorded = true;
            }
            verdicts.insert(d.verdict);
            if d.recorded {
                saw_recorded = true;
            }
            if d.matched.is_empty() {
                saw_unmatched = true;
            } else {
                saw_matched = true;
            }
        }
    }
    for want in ["in_scope", "needs_explanation", "out_of_scope"] {
        assert!(verdicts.contains(want), "sweep never hit verdict {want}: {verdicts:?}");
    }
    assert!(saw_recorded && saw_unrecorded, "sweep missed recorded true/false");
    assert!(saw_matched && saw_unmatched, "sweep missed matched empty/non-empty");
}

#[test]
fn unhex_rejects_bad_hex() {
    assert_eq!(unhex("6"), Err("bad_hex"));
    assert_eq!(unhex("zz"), Err("bad_hex"));
    assert_eq!(unhex("ff"), Err("bad_utf8"));
    assert_eq!(unhex("4e6f"), Ok("No".to_string()));
}
