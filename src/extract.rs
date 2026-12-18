//! Flexible reading of the JSON that `lobby group ask --json` prints.
//!
//! The group feature is new; the hub therefore reads the known lobby keys
//! (`effort_plan`, `selected`, `peer_asks`, `chair`, `receipt`) plus common
//! aliases, and falls back to the raw JSON text when it meets an unexpected
//! shape. The raw JSON is always kept intact in the HTTP response `result`.

use crate::json::{to_string, Json};

fn text_of(v: &Json) -> String {
    match v {
        Json::Null => String::new(),
        Json::Bool(b) => b.to_string(),
        Json::Num(n) => to_string(&Json::Num(*n)),
        Json::Str(s) => s.clone(),
        Json::Arr(items) => items.iter().map(text_of).collect::<Vec<_>>().join(", "),
        Json::Obj(_) => to_string(v),
    }
}

/// Receipt path printed by lobby, if any.
pub fn receipt_of(result: &Json) -> Option<String> {
    for key in ["receipt", "receipt_path", "receiptPath", "receipts_dir", "receipt_glob"] {
        if let Some(s) = result.get(key).and_then(Json::as_str) {
            if !s.trim().is_empty() {
                return Some(s.trim().to_string());
            }
        }
    }
    None
}

/// Profile names from an array of strings or an array of objects with a
/// `profile` field (the lobby `effort_plan.selected` shape).
fn profile_names(v: &Json) -> Option<String> {
    match v {
        Json::Arr(items) => {
            let names: Vec<String> = items
                .iter()
                .map(|it| it.get_any(&["profile", "name"]).map(text_of).unwrap_or_else(|| text_of(it)))
                .filter(|s| !s.trim().is_empty())
                .collect();
            (!names.is_empty()).then(|| names.join(", "))
        }
        Json::Str(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        _ => None,
    }
}

/// Per-profile scores (`alpha=7, researcher=5`) from `selected`, or a scalar score.
fn score_summary(v: &Json) -> Option<String> {
    if let Some(arr) = v.as_array() {
        let parts: Vec<String> = arr
            .iter()
            .filter_map(|it| {
                let obj = it.as_object()?;
                let p = obj.get("profile").map(text_of)?;
                match obj.get("score") {
                    Some(s) if !s.is_empty() => Some(format!("{p}={}", text_of(s))),
                    _ => Some(p),
                }
            })
            .collect();
        return (!parts.is_empty()).then(|| parts.join(", "));
    }
    v.get_any(&["score", "total_score", "effort_score"]).filter(|s| !s.is_empty()).map(text_of)
}

/// Human-readable plain-text summary of the group result (used by the phone
/// app and as a fallback on the page).
pub fn summarize(result: &Json) -> String {
    let mut lines: Vec<String> = Vec::new();

    // Lobby JSON: effort_plan{selected:[{profile,score,effort}], global_effort,
    // requested_effort, ...}; older/flat shapes may carry plan{profiles,score,effort}.
    let plan = result.get_any(&["effort_plan", "plan", "planning"]);
    let plan_src = plan.unwrap_or(result);
    let mut plan_bits: Vec<String> = Vec::new();
    let profiles = plan_src
        .get_any(&["profiles", "selected_profiles", "selected", "selectedProfiles", "chosen", "seats"])
        .and_then(profile_names)
        .or_else(|| result.get_any(&["selected", "profiles"]).and_then(profile_names));
    if let Some(p) = profiles {
        plan_bits.push(format!("profiles: {p}"));
    }
    let scores = plan_src
        .get("selected")
        .and_then(score_summary)
        .or_else(|| plan_src.get("profiles").and_then(score_summary))
        .or_else(|| plan_src.get_any(&["score", "total_score", "effort_score"]).filter(|v| !v.is_empty()).map(text_of))
        .or_else(|| result.get("selected").and_then(score_summary));
    if let Some(s) = scores {
        plan_bits.push(format!("score: {s}"));
    }
    let effort = plan_src.get_any(&["global_effort", "effort"]).filter(|v| !v.is_empty()).map(text_of);
    let requested = plan_src.get_any(&["requested_effort"]).filter(|v| !v.is_empty()).map(text_of);
    if let Some(e) = effort {
        let mut label = e.clone();
        if let Some(r) = requested {
            if r != e {
                label.push_str(&format!(" (asked {r})"));
            }
        }
        plan_bits.push(format!("effort: {label}"));
    }
    if !plan_bits.is_empty() {
        lines.push(format!("Plan — {}", plan_bits.join(" · ")));
    }

    // Answers live under `selected` in the lobby JSON; older shapes used `answers`.
    if let Some(answers) = result.get_any(&["selected", "answers", "responses", "replies"]).and_then(Json::as_array) {
        for a in answers {
            let profile = a.get_any(&["profile", "agent", "name", "id"]).map(text_of).unwrap_or_else(|| "?".into());
            let effort = a.get_any(&["effort", "tier"]).map(text_of).unwrap_or_default();
            let mut header = format!("Answer — {profile}");
            if !effort.trim().is_empty() {
                header.push_str(&format!(" [{effort}]"));
            }
            lines.push(header);
            let body = a
                .get_any(&["answer", "full", "text", "content", "response", "reply", "answer_excerpt", "excerpt"])
                .map(text_of)
                .filter(|t| !t.trim().is_empty())
                .or_else(|| a.get("error").map(text_of).filter(|t| !t.trim().is_empty()))
                .unwrap_or_else(|| {
                    if result.get("dry_run").and_then(Json::as_bool) == Some(true) {
                        "(dry run — no answer)".into()
                    } else {
                        "(empty answer)".into()
                    }
                });
            for l in body.lines() {
                lines.push(format!("  {l}"));
            }
        }
    }

    if let Some(asks) = result
        .get_any(&["peer_asks", "peerAsks", "peer_questions", "peerQuestions", "questions_asked"])
        .and_then(Json::as_array)
    {
        for p in asks {
            let from = p
                .get_any(&["from", "asker", "profile_from", "source", "profile"])
                .map(text_of)
                .unwrap_or_else(|| "?".into());
            let to = p
                .get_any(&["to", "target", "profile_to", "dest", "recipient"])
                .map(text_of)
                .unwrap_or_else(|| "?".into());
            let q = p.get_any(&["question", "prompt", "ask", "text"]).map(text_of).unwrap_or_default();
            let ans = p
                .get_any(&["answer", "excerpt", "reply", "response", "answer_text"])
                .map(text_of)
                .filter(|t| !t.trim().is_empty())
                .or_else(|| p.get("error").map(text_of).filter(|t| !t.trim().is_empty()))
                .unwrap_or_default();
            let mut block = format!("Peer ask — {from} → {to}: {q}");
            if !ans.trim().is_empty() {
                for l in ans.lines() {
                    block.push_str(&format!("\n  Answer: {l}"));
                }
            }
            lines.push(block);
        }
    }

    if let Some(chair) = result.get_any(&["chair", "chair_verdict", "chairVerdict", "verdict", "final"]) {
        if !chair.is_empty() {
            let chair_profile = chair.get("profile").map(text_of).filter(|p| !p.trim().is_empty());
            let verdict = match chair {
                Json::Str(s) => s.clone(),
                Json::Obj(_) => chair
                    .get_any(&["verdict", "answer", "text", "summary", "content", "response", "decision", "error"])
                    .map(text_of)
                    .unwrap_or_else(|| to_string(chair)),
                other => text_of(other),
            };
            if !verdict.trim().is_empty() {
                let label = match chair_profile {
                    Some(p) => format!("Chair verdict ({p})"),
                    None => "Chair verdict".to_string(),
                };
                lines.push(format!("{label} — {verdict}"));
            }
        }
    }

    if let Some(r) = receipt_of(result) {
        lines.push(format!("Receipt — {r}"));
    }

    if lines.is_empty() {
        let raw = to_string(result);
        return if raw.trim() == "null" || raw.trim().is_empty() { "no result".into() } else { raw };
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::parse;

    #[test]
    fn summarizes_lobby_group_shape() {
        let v = parse(
            r#"{
                "dry_run": false,
                "question": "q",
                "users": 2,
                "effort_plan": {
                    "selected": [
                        {"profile":"game-dev","score":5,"effort":"low"},
                        {"profile":"repo-engineer","score":4,"effort":"low"}
                    ],
                    "global_effort": "low",
                    "requested_effort": "auto"
                },
                "selected": [
                    {"profile":"game-dev","role":"r","score":5,"effort":"low","ok":true,"ms":12,"answer":"yes","answer_excerpt":"yes","error":null,"peer_findings":[]},
                    {"profile":"repo-engineer","role":"r","score":4,"effort":"low","ok":true,"ms":10,"answer":"details","answer_excerpt":"details","error":null,"peer_findings":[]}
                ],
                "peer_asks": [
                    {"from":"game-dev","to":"repo-engineer","question":"why?","ok":true,"excerpt":"because","hop":1,"ms":9,"error":null}
                ],
                "chair": {"profile":"default","ok":true,"ms":40,"answer":"ship it","error":null},
                "errors": [],
                "receipt": "/tmp/receipt.json"
            }"#,
        )
        .unwrap();
        let s = summarize(&v);
        assert!(
            s.contains("Plan — profiles: game-dev, repo-engineer · score: game-dev=5, repo-engineer=4 · effort: low (asked auto)"),
            "{s}"
        );
        assert!(s.contains("Answer — game-dev [low]\n  yes"), "{s}");
        assert!(s.contains("Answer — repo-engineer [low]\n  details"), "{s}");
        assert!(s.contains("Peer ask — game-dev → repo-engineer: why?\n  Answer: because"), "{s}");
        assert!(s.contains("Chair verdict (default) — ship it"), "{s}");
        assert!(s.contains("Receipt — /tmp/receipt.json"), "{s}");
        assert_eq!(receipt_of(&v).as_deref(), Some("/tmp/receipt.json"));
    }

    #[test]
    fn summarizes_dry_run() {
        let v = parse(
            r#"{"dry_run":true,"effort_plan":{"global_effort":"low","requested_effort":"auto","selected":[{"profile":"game-dev","score":5,"effort":"low"}]},
                "selected":[{"effort":"low","profile":"game-dev","role":"r","score":5}],"peer_asks":[],"chair":null,"receipt":null}"#,
        )
        .unwrap();
        let s = summarize(&v);
        assert!(s.contains("Plan — profiles: game-dev · score: game-dev=5 · effort: low (asked auto)"), "{s}");
        assert!(s.contains("Answer — game-dev [low]\n  (dry run — no answer)"), "{s}");
        assert!(!s.contains("Chair verdict"));
        assert!(!s.contains("Receipt"));
    }

    #[test]
    fn summarizes_known_flat_shape() {
        let v = parse(
            r#"{"plan":{"profiles":["alpha","researcher"],"score":7,"effort":"high"},
                "answers":[{"profile":"alpha","effort":"high","answer":"yes"}],
                "peer_asks":[{"from":"alpha","to":"researcher","question":"why?","answer":"because"}],
                "chair":{"verdict":"ship it"},"receipt_path":"/tmp/r.json"}"#,
        )
        .unwrap();
        let s = summarize(&v);
        assert!(s.contains("Plan — profiles: alpha, researcher · score: 7 · effort: high"), "{s}");
        assert!(s.contains("Answer — alpha [high]\n  yes"), "{s}");
        assert!(s.contains("Peer ask — alpha → researcher: why?\n  Answer: because"), "{s}");
        assert!(s.contains("Chair verdict — ship it"), "{s}");
        assert!(s.contains("Receipt — /tmp/r.json"), "{s}");
    }

    #[test]
    fn summaries_tolerate_other_shapes() {
        let v = parse(
            r#"{"chair_verdict":"ok","peer_questions":[{"asker":"a","target":"b","prompt":"p","reply":"r"}],"receipt":"x"}"#,
        )
        .unwrap();
        let s = summarize(&v);
        assert!(s.contains("Chair verdict — ok"));
        assert!(s.contains("Peer ask — a → b: p"));
        assert!(s.contains("Receipt — x"));
    }

    #[test]
    fn unknown_shape_falls_back_to_raw_json() {
        let v = parse(r#"{"weird":{"a":1}}"#).unwrap();
        let s = summarize(&v);
        assert!(s.contains("\"weird\""));
        assert_eq!(summarize(&parse("{}").unwrap()), "{}");
    }
}
