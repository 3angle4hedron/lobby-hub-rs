//! Build brief -> explicit BUILD RULES, and the scope gate.
//!
//! The host writes a brief (goal, deliverables, constraints). `compile_rules` turns it into
//! explicit rules everyone in the room can read: what is in scope, what is out of scope, which
//! artifacts are expected, the definition of done, conventions and who touches what. Rules can
//! also be replaced wholesale with `PUT /rules` (for example by the host AI refining the brief).
//!
//! The scope gate never silently accepts unknown work: an unrelated proposal is rejected with
//! `needs_explanation`; if the submitter supplies a rationale it is recorded and checked against
//! the rules — accepted only when it actually ties the proposal to an in-scope rule or artifact.

use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::json::{self, quote, Json};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Brief {
    pub goal: String,
    pub deliverables: Vec<String>,
    pub constraints: Vec<String>,
    pub ownership: Vec<String>,
    pub notes: String,
    pub author: String,
    pub updated_unix: i64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rules {
    pub goal: String,
    pub in_scope: Vec<String>,
    pub out_of_scope: Vec<String>,
    pub artifacts: Vec<String>,
    pub definition_of_done: Vec<String>,
    pub conventions: Vec<String>,
    pub ownership: Vec<String>,
    pub source: String,
    pub updated_unix: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScopeCheck {
    pub ts: i64,
    pub proposal: String,
    pub rationale: String,
    pub verdict: String,
    pub reason: String,
    pub recorded: bool,
    pub matched: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct HubState {
    pub brief: Option<Brief>,
    pub rules: Option<Rules>,
    pub log: Vec<ScopeCheck>,
}

pub fn now_unix() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn vec_strings(v: &Json) -> Vec<String> {
    match v {
        Json::Str(s) => s
            .lines()
            .map(|l| l.trim().trim_start_matches(['-', '*', '•']).trim().to_string())
            .filter(|l| !l.is_empty())
            .collect(),
        Json::Arr(a) => a
            .iter()
            .filter_map(|x| x.as_str())
            .map(|s| s.trim().trim_start_matches(['-', '*', '•']).trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

fn field_strings(v: &Json, keys: &[&str]) -> Vec<String> {
    match v.get_any(keys) {
        Some(x) => vec_strings(x),
        None => Vec::new(),
    }
}

fn looks_negative(s: &str) -> bool {
    let t = s.trim().to_ascii_lowercase();
    const PREFIXES: [&str; 14] = [
        "no ",
        "not ",
        "do not",
        "don't",
        "never ",
        "out of scope",
        "exclude",
        "without ",
        "avoid ",
        "forbid",
        "must not",
        "don't ",
        "off limits",
        "prohibited",
    ];
    PREFIXES.iter().any(|p| t.starts_with(p))
}

fn looks_positive_constraint(s: &str) -> bool {
    let t = s.trim().to_ascii_lowercase();
    const PREFIXES: [&str; 8] = ["must ", "use ", "keep ", "only ", "follow ", "write ", "prefer ", "always "];
    PREFIXES.iter().any(|p| t.starts_with(p))
}

fn looks_ownership(s: &str) -> bool {
    let t = s.to_ascii_lowercase();
    t.contains(" touches ") || t.contains(" owns ") || t.contains("owner:") || t.contains("->")
}

fn push_unique(out: &mut Vec<String>, s: &str) {
    let t = s.trim();
    if !t.is_empty() && !out.iter().any(|x| x.eq_ignore_ascii_case(t)) {
        out.push(t.to_string());
    }
}

/// Parse a `PUT /brief` body. Accepts the structured shape
/// `{goal, deliverables, constraints, ownership?, notes?, author?}` and also a freeform
/// `{text}` / `{brief}` / `{body}` where the first line is the goal and bullet lines are split
/// into deliverables / constraints.
pub fn parse_brief(v: &Json, ts: i64) -> Result<Brief, String> {
    if v.as_object().is_none() {
        return Err("brief body must be a JSON object".into());
    }
    let freeform = ["text", "brief", "body"];
    let mut goal = v.get_any(&["goal", "title", "build"]).and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
    let mut deliverables = field_strings(v, &["deliverables", "deliverable"]);
    let mut constraints = field_strings(v, &["constraints", "constraint"]);
    let ownership = field_strings(v, &["ownership", "who_touches_what", "who"]);
    let notes = v.get("notes").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
    let author = v.get("author").and_then(|x| x.as_str()).unwrap_or("host").trim().to_string();

    let text = freeform.iter().find_map(|k| v.get(k).and_then(|x| x.as_str()).map(str::to_string)).unwrap_or_default();
    if !text.trim().is_empty() {
        let mut lines: Vec<String> = text.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
        if goal.is_empty() && !lines.is_empty() {
            goal = lines.remove(0).trim_start_matches(['#', '-', '*', ' ']).trim().to_string();
        }
        for line in lines {
            let is_bullet = line.starts_with('-') || line.starts_with('*') || line.starts_with('•');
            let clean = line.trim_start_matches(['-', '*', '•', ' ']).trim().to_string();
            if clean.is_empty() {
                continue;
            }
            if looks_negative(&clean) || looks_positive_constraint(&clean) {
                push_unique(&mut constraints, &clean);
            } else if is_bullet || deliverables.is_empty() {
                push_unique(&mut deliverables, &clean);
            } else {
                push_unique(&mut constraints, &clean);
            }
        }
    }

    if goal.is_empty() && deliverables.is_empty() && constraints.is_empty() && text.trim().is_empty() {
        return Err("brief needs a goal, deliverables or text".into());
    }
    // Constraints that name an owner also become ownership entries.
    let mut own = ownership;
    for c in &constraints {
        if looks_ownership(c) {
            push_unique(&mut own, c);
        }
    }
    Ok(Brief { goal, deliverables, constraints, ownership: own, notes, author, updated_unix: ts })
}

/// Extract path-like tokens (`src/x.rs`, `README.md`) from text.
fn path_tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for raw in text.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '(' | ')' | '"' | '\'' | '`')) {
        let t = raw.trim_matches(|c: char| matches!(c, '.' | ':' | '!' | '?'));
        if t.len() < 3 {
            continue;
        }
        let has_sep = t.contains('/') || (t.contains('.') && !t.starts_with('.') && !t.ends_with('.'));
        if has_sep && t.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-' | '*')) {
            push_unique(&mut out, t);
        }
    }
    out
}

/// Turn a brief into explicit BUILD RULES every participant can follow.
pub fn compile_rules(brief: &Brief, ts: i64) -> Rules {
    let mut in_scope: Vec<String> = Vec::new();
    for d in &brief.deliverables {
        push_unique(&mut in_scope, d);
    }
    if in_scope.is_empty() && !brief.goal.is_empty() {
        push_unique(&mut in_scope, &brief.goal);
    }
    let mut out_of_scope: Vec<String> = Vec::new();
    let mut conventions: Vec<String> = vec![
        "Every task spec must name the in_scope rule it implements".into(),
        "Edit only repo-relative paths listed in the task's touches".into(),
        "Do not touch files owned by another active task".into(),
    ];
    for c in &brief.constraints {
        if looks_negative(c) {
            push_unique(&mut out_of_scope, c);
        } else if looks_positive_constraint(c) {
            push_unique(&mut conventions, c);
        } else if looks_ownership(c) {
            // ownership is handled below
        } else if !c.trim().is_empty() {
            push_unique(&mut conventions, c);
        }
    }
    push_unique(&mut out_of_scope, "Unrelated work outside the deliverables and constraints");
    push_unique(&mut out_of_scope, "Anything not listed under in_scope or artifacts");

    let mut artifacts: Vec<String> = Vec::new();
    for d in &brief.deliverables {
        push_unique(&mut artifacts, d);
    }
    let mut all_text = format!("{} {}", brief.goal, brief.deliverables.join(" "));
    for c in &brief.constraints {
        all_text.push(' ');
        all_text.push_str(c);
    }
    for p in path_tokens(&all_text) {
        push_unique(&mut artifacts, &p);
    }
    if artifacts.is_empty() {
        push_unique(&mut artifacts, "whatever the in_scope rules require");
    }

    let mut definition_of_done: Vec<String> = Vec::new();
    for d in &brief.deliverables {
        push_unique(&mut definition_of_done, &format!("{d}: present, working and verified by the repo's tests"));
    }
    if definition_of_done.is_empty() {
        push_unique(&mut definition_of_done, &format!("{}: built, working and verified", brief.goal));
    }
    push_unique(&mut definition_of_done, "The lobby verify command passes on main");
    for c in &brief.constraints {
        let l = c.to_ascii_lowercase();
        if l.contains("verif") || l.contains("test") {
            push_unique(&mut definition_of_done, c);
        }
    }

    let mut ownership: Vec<String> = Vec::new();
    for o in &brief.ownership {
        push_unique(&mut ownership, o);
    }
    for c in &brief.constraints {
        if looks_ownership(c) {
            push_unique(&mut ownership, c);
        }
    }
    if ownership.is_empty() {
        push_unique(
            &mut ownership,
            "all participants: only the files listed in their claimed task's touches; nothing else",
        );
    }

    Rules {
        goal: brief.goal.clone(),
        in_scope,
        out_of_scope,
        artifacts,
        definition_of_done,
        conventions,
        ownership,
        source: "brief".into(),
        updated_unix: ts,
    }
}

/// Parse a `PUT /rules` body (structured rules, optionally wrapped in `{"rules": {...}}`).
pub fn parse_rules(v: &Json, ts: i64) -> Result<Rules, String> {
    let obj = if let Some(inner) = v.get("rules") { inner } else { v };
    if obj.as_object().is_none() {
        return Err("rules body must be a JSON object".into());
    }
    // A brief-shaped body is accepted and compiled.
    if obj.get("in_scope").is_none()
        && obj.get("inScope").is_none()
        && (obj.get("deliverables").is_some() || obj.get("constraints").is_some())
    {
        let b = parse_brief(obj, ts)?;
        return Ok(compile_rules(&b, ts));
    }
    let rules = Rules {
        goal: obj.get("goal").and_then(|x| x.as_str()).unwrap_or("").trim().to_string(),
        in_scope: field_strings(obj, &["in_scope", "inScope", "scope"]),
        out_of_scope: field_strings(obj, &["out_of_scope", "outOfScope"]),
        artifacts: field_strings(obj, &["artifacts", "artefacts", "artiface"]),
        definition_of_done: field_strings(obj, &["definition_of_done", "definitionOfDone", "done"]),
        conventions: field_strings(obj, &["conventions", "rules"]),
        ownership: field_strings(obj, &["ownership", "who_touches_what", "owners"]),
        source: obj.get("source").and_then(|x| x.as_str()).unwrap_or("explicit").to_string(),
        updated_unix: ts,
    };
    if rules.in_scope.is_empty() && rules.artifacts.is_empty() && rules.goal.is_empty() {
        return Err("rules need at least one of: goal, in_scope, artifacts".into());
    }
    Ok(rules)
}

pub fn brief_json(b: &Brief) -> Json {
    let arr = |xs: &[String]| Json::Arr(xs.iter().map(|s| Json::Str(s.clone())).collect());
    let mut m = std::collections::BTreeMap::new();
    m.insert("goal".into(), Json::Str(b.goal.clone()));
    m.insert("deliverables".into(), arr(&b.deliverables));
    m.insert("constraints".into(), arr(&b.constraints));
    m.insert("ownership".into(), arr(&b.ownership));
    m.insert("notes".into(), Json::Str(b.notes.clone()));
    m.insert("author".into(), Json::Str(b.author.clone()));
    m.insert("updated_unix".into(), Json::Num(b.updated_unix as f64));
    Json::Obj(m)
}

pub fn rules_json(r: &Rules) -> Json {
    let arr = |xs: &[String]| Json::Arr(xs.iter().map(|s| Json::Str(s.clone())).collect());
    let mut m = std::collections::BTreeMap::new();
    m.insert("goal".into(), Json::Str(r.goal.clone()));
    m.insert("in_scope".into(), arr(&r.in_scope));
    m.insert("out_of_scope".into(), arr(&r.out_of_scope));
    m.insert("artifacts".into(), arr(&r.artifacts));
    m.insert("definition_of_done".into(), arr(&r.definition_of_done));
    m.insert("conventions".into(), arr(&r.conventions));
    m.insert("ownership".into(), arr(&r.ownership));
    m.insert("source".into(), Json::Str(r.source.clone()));
    m.insert("updated_unix".into(), Json::Num(r.updated_unix as f64));
    Json::Obj(m)
}

pub fn check_json(c: &ScopeCheck) -> Json {
    let arr = |xs: &[String]| Json::Arr(xs.iter().map(|s| Json::Str(s.clone())).collect());
    let mut m = std::collections::BTreeMap::new();
    m.insert("ts".into(), Json::Num(c.ts as f64));
    m.insert("proposal".into(), Json::Str(c.proposal.clone()));
    m.insert("rationale".into(), Json::Str(c.rationale.clone()));
    m.insert("verdict".into(), Json::Str(c.verdict.clone()));
    m.insert("reason".into(), Json::Str(c.reason.clone()));
    m.insert("recorded".into(), Json::Bool(c.recorded));
    m.insert("matched".into(), arr(&c.matched));
    Json::Obj(m)
}

fn brief_from_json(v: &Json) -> Option<Brief> {
    v.as_object()?;
    let b = parse_brief(v, v.get("updated_unix").and_then(|x| x.as_i64()).unwrap_or(0)).ok()?;
    Some(Brief { updated_unix: v.get("updated_unix").and_then(|x| x.as_i64()).unwrap_or(0), ..b })
}

fn rules_from_json(v: &Json) -> Option<Rules> {
    v.as_object()?;
    let mut r = parse_rules(v, v.get("updated_unix").and_then(|x| x.as_i64()).unwrap_or(0)).ok()?;
    r.updated_unix = v.get("updated_unix").and_then(|x| x.as_i64()).unwrap_or(r.updated_unix);
    if let Some(s) = v.get("source").and_then(|x| x.as_str()) {
        r.source = s.to_string();
    }
    Some(r)
}

pub fn save_state(path: &Path, st: &HubState) -> Result<(), String> {
    let mut m = std::collections::BTreeMap::new();
    m.insert("brief".into(), st.brief.as_ref().map(brief_json).unwrap_or(Json::Null));
    m.insert("rules".into(), st.rules.as_ref().map(rules_json).unwrap_or(Json::Null));
    m.insert("log".into(), Json::Arr(st.log.iter().map(check_json).collect()));
    let text = json::to_string(&Json::Obj(m));
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, text).map_err(|e| format!("save state: {e}"))?;
    fs::rename(&tmp, path).map_err(|e| format!("save state: {e}"))?;
    Ok(())
}

pub fn load_state(path: &Path) -> HubState {
    let Ok(text) = fs::read_to_string(path) else {
        return HubState::default();
    };
    let Ok(v) = json::parse(&text) else {
        return HubState::default();
    };
    let mut st = HubState::default();
    if let Some(b) = v.get("brief") {
        st.brief = brief_from_json(b);
    }
    if let Some(r) = v.get("rules") {
        st.rules = rules_from_json(r);
    }
    if let Some(Json::Arr(log)) = v.get("log") {
        for item in log {
            if let (Some(verdict), Some(reason)) =
                (item.get("verdict").and_then(|x| x.as_str()), item.get("reason").and_then(|x| x.as_str()))
            {
                st.log.push(ScopeCheck {
                    ts: item.get("ts").and_then(|x| x.as_i64()).unwrap_or(0),
                    proposal: item.get("proposal").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    rationale: item.get("rationale").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    verdict: verdict.to_string(),
                    reason: reason.to_string(),
                    recorded: item.get("recorded").and_then(|x| x.as_bool()).unwrap_or(false),
                    matched: item
                        .get("matched")
                        .and_then(|x| x.as_array())
                        .map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_string)).collect())
                        .unwrap_or_default(),
                });
            }
        }
    }
    st
}

const STOPWORDS: &[&str] = &[
    "the", "and", "for", "with", "this", "that", "from", "into", "are", "was", "were", "you", "your", "our", "all",
    "any", "can", "will", "should", "must", "have", "has", "had", "but", "not", "only", "also", "its", "their", "them",
    "there", "then", "than", "when", "where", "what", "which", "who", "how", "why", "use", "using", "new", "make",
    "add", "get", "set", "put", "one", "two", "via", "per", "out", "off", "about", "work", "build", "thing", "same",
    "other", "each", "every", "keep", "need", "needs", "does", "did", "done", "just", "like", "more", "most", "some",
    "such", "over", "under", "between", "within", "without",
];

fn tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, out: &mut Vec<String>| {
        if cur.len() >= 3 {
            let t = std::mem::take(cur);
            if !STOPWORDS.contains(&t.as_str()) {
                out.push(t);
            }
        } else {
            cur.clear();
        }
    };
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            cur.push(ch.to_ascii_lowercase());
        } else {
            flush(&mut cur, &mut out);
        }
    }
    flush(&mut cur, &mut out);
    out.sort();
    out.dedup();
    out
}

fn normalize_phrase(s: &str) -> String {
    s.to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn corpus(rules: &Rules) -> Vec<String> {
    let mut out = Vec::new();
    let mut add = |s: &str| {
        for t in tokens(s) {
            if !out.contains(&t) {
                out.push(t);
            }
        }
    };
    add(&rules.goal);
    for x in rules.in_scope.iter().chain(&rules.artifacts).chain(&rules.ownership).chain(&rules.definition_of_done) {
        add(x);
    }
    out
}

fn is_generic_out(s: &str) -> bool {
    let t = s.to_ascii_lowercase();
    t.contains("anything not listed") || t.contains("unrelated work outside") || t.trim().is_empty()
}

fn hard_out_rules(rules: &Rules) -> Vec<&str> {
    rules.out_of_scope.iter().filter(|s| !is_generic_out(s)).map(|s| s.as_str()).collect()
}

fn strip_negative_prefix(rule: &str) -> String {
    let t = rule.trim().to_ascii_lowercase();
    for p in [
        "must not ",
        "out of scope:",
        "out of scope ",
        "do not ",
        "don't ",
        "never ",
        "without ",
        "exclude ",
        "avoid ",
        "forbid ",
        "prohibited: ",
        "off limits: ",
        "no ",
        "not ",
    ] {
        if let Some(rest) = t.strip_prefix(p) {
            return rest.trim().to_string();
        }
    }
    t
}

/// A negative rule can list alternatives ("no telemetry or analytics"): matching any one of them
/// is enough.
fn matches_out_rule(text_norm: &str, text_tokens: &[String], rule: &str) -> bool {
    if matches_rule(text_norm, text_tokens, rule) {
        return true;
    }
    let body = strip_negative_prefix(rule);
    for alt in body.split(" or ").flat_map(|a| a.split('/')) {
        let alt = alt.trim();
        if alt.is_empty() {
            continue;
        }
        if matches_rule(text_norm, text_tokens, alt) {
            return true;
        }
    }
    false
}

fn hit_out_rules(text: &str, rules: &[&str]) -> Vec<String> {
    let norm = normalize_phrase(text);
    let toks = tokens(text);
    let mut hits = Vec::new();
    for rule in rules {
        if matches_out_rule(&norm, &toks, rule) {
            push_unique(&mut hits, rule);
        }
    }
    hits
}

fn matches_rule(text_norm: &str, text_tokens: &[String], rule: &str) -> bool {
    let rn = normalize_phrase(rule);
    if rn.len() >= 4 && text_norm.contains(&rn) {
        return true;
    }
    let rt = tokens(rule);
    if rt.is_empty() {
        return false;
    }
    if rt.len() >= 2 {
        rt.iter().all(|t| text_tokens.iter().any(|x| x == t))
    } else {
        let t = &rt[0];
        t.len() >= 4 && text_tokens.iter().any(|x| x == t)
    }
}

fn hit_rules(text: &str, rules: &[&str]) -> Vec<String> {
    let norm = normalize_phrase(text);
    let toks = tokens(text);
    let mut hits = Vec::new();
    for rule in rules {
        if matches_rule(&norm, &toks, rule) {
            push_unique(&mut hits, rule);
        }
    }
    hits
}

/// The scope gate. Returns the verdict, a human reason, whether the rationale was recorded and
/// the rules that matched.
pub fn check_scope(rules: Option<&Rules>, proposal: &str, rationale: Option<&str>) -> ScopeCheck {
    check_scope_at(rules, proposal, rationale, now_unix())
}

/// The pure scope decision at a fixed timestamp: the Rattle core (`rattle/core/src/main.rt`)
/// answers exactly this for the same rules, proposal and rationale.
pub fn check_scope_at(rules: Option<&Rules>, proposal: &str, rationale: Option<&str>, ts: i64) -> ScopeCheck {
    let proposal = proposal.trim().to_string();
    let rationale_text = rationale.unwrap_or("").trim().to_string();
    let has_rationale = !rationale_text.is_empty();
    if proposal.is_empty() {
        return ScopeCheck {
            ts,
            proposal,
            rationale: rationale_text,
            verdict: "out_of_scope".into(),
            reason: "proposal is required".into(),
            recorded: has_rationale,
            matched: vec![],
        };
    }
    let Some(rules) = rules else {
        return ScopeCheck {
            ts,
            proposal,
            rationale: rationale_text,
            verdict: "out_of_scope".into(),
            reason: "no build rules published yet — the host must PUT /brief or PUT /rules first".into(),
            recorded: has_rationale,
            matched: vec![],
        };
    };

    let rule_refs: Vec<String> = rules
        .in_scope
        .iter()
        .chain(&rules.artifacts)
        .chain(std::iter::once(&rules.goal))
        .filter(|s| !s.trim().is_empty())
        .cloned()
        .collect();
    let refs: Vec<&str> = rule_refs.iter().map(|s| s.as_str()).collect();
    let norm = normalize_phrase(&proposal);
    let toks = tokens(&proposal);
    let in_corpus = corpus(rules);

    let hard_out = hard_out_rules(rules);
    let out_hits = hit_out_rules(&proposal, &hard_out);
    let phrase_hits = hit_rules(&proposal, &refs);
    let token_hits: Vec<String> = in_corpus.iter().filter(|t| toks.iter().any(|x| x == *t)).cloned().collect();
    let in_match: Vec<String> = {
        let mut m = phrase_hits;
        if m.is_empty() && !token_hits.is_empty() {
            m.push(token_hits[0].clone());
        }
        m
    };

    let verdict = |v: &str, reason: String, recorded: bool, matched: Vec<String>| ScopeCheck {
        ts,
        proposal: proposal.clone(),
        rationale: rationale_text.clone(),
        verdict: v.into(),
        reason,
        recorded,
        matched,
    };

    if !out_hits.is_empty() {
        let reason = if has_rationale {
            format!(
                "out of scope: proposal matches prohibited rule '{}' — an explanation cannot override an explicit out_of_scope rule",
                out_hits[0]
            )
        } else {
            format!("out of scope: proposal matches prohibited rule '{}'", out_hits[0])
        };
        return verdict("out_of_scope", reason, has_rationale, out_hits);
    }

    if in_match.is_empty() {
        if !has_rationale {
            let target = rules.goal.trim();
            let target = if target.is_empty() { "the build rules" } else { target };
            return verdict(
                "needs_explanation",
                format!("out of scope: proposal does not match any in_scope rule or artifact of '{target}' — explain how it relates to the build (send rationale)"),
                false,
                vec![],
            );
        }
        // Check the explanation against the rules: must reference an in-scope rule/artifact
        // and be a real explanation, not a bare "it relates".
        let r_norm = normalize_phrase(&rationale_text);
        let r_toks = tokens(&rationale_text);
        let r_phrase = hit_rules(&rationale_text, &refs);
        let r_tokens: Vec<String> = in_corpus.iter().filter(|t| r_toks.iter().any(|x| x == *t)).cloned().collect();
        let r_out = hit_out_rules(&rationale_text, &hard_out);
        let long_enough = rationale_text.chars().count() >= 12;
        let links = !r_phrase.is_empty() || !r_tokens.is_empty();
        let explains = links && long_enough && (r_out.is_empty() || !r_tokens.is_empty());
        let _ = (norm, r_norm);
        if explains {
            let matched = if !r_phrase.is_empty() { r_phrase } else { vec![r_tokens[0].clone()] };
            return verdict(
                "in_scope",
                format!("accepted with explanation: rationale ties the proposal to rule '{}' (recorded)", matched[0]),
                true,
                matched,
            );
        }
        let why = if !long_enough {
            "explanation is too short to check against the rules"
        } else {
            "explanation does not cite any in_scope rule, artifact or definition-of-done item"
        };
        return verdict(
            "out_of_scope",
            format!("rejected: {why} — explanation recorded, proposal rejected again"),
            true,
            vec![],
        );
    }

    // Proposal matches in-scope rules.
    if has_rationale {
        return verdict(
            "in_scope",
            format!("in scope: matches rule '{}' (rationale recorded)", in_match[0]),
            true,
            in_match,
        );
    }
    verdict("in_scope", format!("in scope: matches rule '{}'", in_match[0]), false, in_match)
}

/// Render the rules as a compact prompt block for group asks, planners and workers.
pub fn rules_prompt_block(brief: Option<&Brief>, rules: Option<&Rules>) -> String {
    if brief.is_none() && rules.is_none() {
        return String::new();
    }
    let mut s = String::new();
    if let Some(b) = brief {
        s.push_str("HOST BRIEF:\n");
        if !b.goal.is_empty() {
            s.push_str(&format!("GOAL: {}\n", b.goal));
        }
        if !b.deliverables.is_empty() {
            s.push_str("DELIVERABLES:\n");
            for d in &b.deliverables {
                s.push_str(&format!("- {d}\n"));
            }
        }
        if !b.constraints.is_empty() {
            s.push_str("CONSTRAINTS:\n");
            for c in &b.constraints {
                s.push_str(&format!("- {c}\n"));
            }
        }
    }
    if let Some(r) = rules {
        s.push_str("\nBUILD RULES (scope gate — everyone works on this same build; unrelated work is rejected):\n");
        let list = |label: &str, xs: &[String]| {
            if xs.is_empty() {
                return String::new();
            }
            let mut out = format!("{label}:\n");
            for x in xs {
                out.push_str(&format!("- {x}\n"));
            }
            out
        };
        if !r.goal.is_empty() {
            s.push_str(&format!("RULE GOAL: {}\n", r.goal));
        }
        s.push_str(&list("IN SCOPE", &r.in_scope));
        s.push_str(&list("OUT OF SCOPE", &r.out_of_scope));
        s.push_str(&list("ARTIFACTS", &r.artifacts));
        s.push_str(&list("DEFINITION OF DONE", &r.definition_of_done));
        s.push_str(&list("CONVENTIONS", &r.conventions));
        s.push_str(&list("WHO TOUCHES WHAT", &r.ownership));
        s.push_str("SCOPE GATE: reference the in_scope rule you implement in every task/spec. If your proposal is not in scope, explain how it relates to these rules; the explanation is checked and recorded, and only accepted if it passes.\n");
    }
    s
}

/// Helper for `quote`-based JSON builders in server.rs.
pub fn quoted_list(xs: &[String]) -> String {
    let parts: Vec<String> = xs.iter().map(|s| quote(s)).collect();
    format!("[{}]", parts.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brief_json_sample() -> Json {
        json::parse(
            r#"{
              "goal": "Build a lobby scope gate",
              "deliverables": ["PUT/GET /brief and /rules endpoints on the hub", "scope gate rejects unrelated work"],
              "constraints": ["No telemetry or analytics", "use Rust std only", "alpha touches src/server.rs", "verify with cargo test"]
            }"#,
        )
        .unwrap()
    }

    #[test]
    fn brief_compiles_to_explicit_rules() {
        let b = parse_brief(&brief_json_sample(), 100).unwrap();
        assert_eq!(b.goal, "Build a lobby scope gate");
        assert_eq!(b.deliverables.len(), 2);
        assert_eq!(b.constraints.len(), 4);
        let r = compile_rules(&b, 100);
        assert!(r.in_scope.iter().any(|x| x.contains("/brief")));
        assert!(r.out_of_scope.iter().any(|x| x.contains("No telemetry")));
        assert!(!r.artifacts.is_empty());
        assert!(r.definition_of_done.iter().any(|x| x.contains("verify")));
        assert!(r.conventions.iter().any(|x| x.contains("use Rust std only")));
        assert!(r.ownership.iter().any(|x| x.contains("src/server.rs")));
        assert_eq!(r.source, "brief");
    }

    #[test]
    fn freeform_brief_splits_goal_deliverables_constraints() {
        let v = json::parse(
            r#"{"text":"Build a lobby\n- hub endpoints\n- client panel\n- no unrelated features\n- must pass cargo test"}"#,
        )
        .unwrap();
        let b = parse_brief(&v, 1).unwrap();
        assert_eq!(b.goal, "Build a lobby");
        assert_eq!(b.deliverables.len(), 2);
        assert_eq!(b.constraints.len(), 2);
        assert!(b.constraints.iter().any(|c| c.contains("no unrelated")));
    }

    #[test]
    fn in_scope_proposal_accepted() {
        let r = compile_rules(&parse_brief(&brief_json_sample(), 1).unwrap(), 1);
        let c = check_scope(Some(&r), "Add PUT /brief endpoint", None);
        assert_eq!(c.verdict, "in_scope");
        assert!(!c.recorded);
        assert!(!c.matched.is_empty());
    }

    #[test]
    fn unrelated_proposal_needs_explanation_then_explanation_decides() {
        let r = compile_rules(&parse_brief(&brief_json_sample(), 1).unwrap(), 1);
        let c = check_scope(Some(&r), "Add a cryptocurrency price ticker", None);
        assert_eq!(c.verdict, "needs_explanation");
        assert!(!c.recorded);
        assert!(c.reason.contains("explain"));

        // A vague claim that it relates fails.
        let bad = check_scope(Some(&r), "Add a cryptocurrency price ticker", Some("it relates, trust me"));
        assert_eq!(bad.verdict, "out_of_scope");
        assert!(bad.recorded);

        // Explaining the link to an actual deliverable passes and is recorded.
        let good = check_scope(
            Some(&r),
            "Add a cryptocurrency price ticker",
            Some("It feeds the lobby scope gate deliverables: the hub endpoints need live prices for tests"),
        );
        assert_eq!(good.verdict, "in_scope");
        assert!(good.recorded);
        assert!(good.reason.contains("recorded"));
    }

    #[test]
    fn explicit_out_of_scope_rule_is_hard() {
        let r = compile_rules(&parse_brief(&brief_json_sample(), 1).unwrap(), 1);
        let c = check_scope(Some(&r), "add telemetry collection", Some("telemetry relates to the hub endpoints"));
        assert_eq!(c.verdict, "out_of_scope");
        assert!(c.reason.contains("prohibited"));
        assert!(c.recorded);
    }

    #[test]
    fn no_rules_fails_closed() {
        let c = check_scope(None, "anything", None);
        assert_eq!(c.verdict, "out_of_scope");
        assert!(c.reason.contains("no build rules"));
    }

    #[test]
    fn state_round_trips_through_file() {
        let dir = std::env::temp_dir().join(format!("lobby-hub-scope-{}", std::process::id()));
        let path = dir.join("state.json");
        let mut st = HubState::default();
        let b = parse_brief(&brief_json_sample(), 10).unwrap();
        st.rules = Some(compile_rules(&b, 10));
        st.brief = Some(b);
        st.log.push(check_scope(st.rules.as_ref(), "buy a boat", Some("it relates somehow, trust me")));
        save_state(&path, &st).unwrap();
        let loaded = load_state(&path);
        assert_eq!(loaded.brief.as_ref().unwrap().goal, "Build a lobby scope gate");
        assert_eq!(loaded.rules.as_ref().unwrap().in_scope.len(), 2);
        assert_eq!(loaded.log.len(), 1);
        assert_eq!(loaded.log[0].verdict, "out_of_scope");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn prompt_block_contains_all_sections() {
        let b = parse_brief(&brief_json_sample(), 1).unwrap();
        let r = compile_rules(&b, 1);
        let block = rules_prompt_block(Some(&b), Some(&r));
        for needle in [
            "HOST BRIEF",
            "IN SCOPE",
            "OUT OF SCOPE",
            "ARTIFACTS",
            "DEFINITION OF DONE",
            "CONVENTIONS",
            "WHO TOUCHES WHAT",
            "SCOPE GATE",
        ] {
            assert!(block.contains(needle), "missing {needle}");
        }
    }
}
