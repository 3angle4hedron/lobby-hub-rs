//! Writes vectors/scope-v1.jsonl. Every expectation is written by hand (verdict, recorded,
//! reason, matched) and asserted against the pure-Rust twin (`lobby_hub::rattle_wire::handle`),
//! the oracle the Rattle core must match.
//!
//! usage: gen-vectors <out.jsonl>

use lobby_hub::json::quote;
use lobby_hub::rattle_wire::{encode, handle, hex};
use lobby_hub::scope::Rules;

fn expected_line(verdict: &str, recorded: bool, reason: &str, matched: &[&str]) -> String {
    let mut out = format!("OK {} {} {} {}", verdict, if recorded { 1 } else { 0 }, hex(reason), matched.len());
    for m in matched {
        out.push(' ');
        out.push_str(&hex(m));
    }
    out
}

fn rules_json(r: &Rules) -> String {
    let arr = |xs: &[String]| {
        let parts: Vec<String> = xs.iter().map(|s| quote(s)).collect();
        format!("[{}]", parts.join(","))
    };
    format!(
        "{{\"goal\":{},\"in_scope\":{},\"out_of_scope\":{},\"artifacts\":{},\"definition_of_done\":{},\"ownership\":{}}}",
        quote(&r.goal),
        arr(&r.in_scope),
        arr(&r.out_of_scope),
        arr(&r.artifacts),
        arr(&r.definition_of_done),
        arr(&r.ownership)
    )
}

struct Gen {
    lines: Vec<String>,
}

impl Gen {
    #[allow(clippy::too_many_arguments)]
    fn add(
        &mut self,
        name: &str,
        rules: Option<&Rules>,
        proposal: &str,
        rationale: Option<&str>,
        verdict: &str,
        recorded: bool,
        reason: &str,
        matched: &[&str],
    ) {
        let req = encode(rules, proposal, rationale);
        let expect = expected_line(verdict, recorded, reason, matched);
        let got = handle(&req);
        assert_eq!(
            got, expect,
            "vector {name}: twin disagreed with the hand expectation\n  twin: {got}\n  hand: {expect}"
        );
        let mut obj = format!(
            "{{\"name\":{},\"rules\":{},\"proposal\":{},\"verdict\":{},\"recorded\":{},\"reason\":{},\"matched\":{}",
            quote(name),
            match rules {
                Some(r) => rules_json(r),
                None => "null".to_string(),
            },
            quote(proposal),
            quote(verdict),
            if recorded { "true" } else { "false" },
            quote(reason),
            {
                let parts: Vec<String> = matched.iter().map(|s| quote(s)).collect();
                format!("[{}]", parts.join(","))
            }
        );
        if let Some(rat) = rationale {
            obj.push_str(&format!(",\"rationale\":{}", quote(rat)));
        }
        obj.push_str(&format!(",\"expect\":{}}}", quote(&expect)));
        self.lines.push(obj);
    }

    fn raw(&mut self, name: &str, raw: &str, expect: &str) {
        let got = handle(raw);
        assert_eq!(
            got, expect,
            "vector {name}: twin disagreed with the hand expectation\n  twin: {got}\n  hand: {expect}"
        );
        let obj = format!("{{\"name\":{},\"raw\":{},\"expect\":{}}}", quote(name), quote(raw), quote(expect));
        self.lines.push(obj);
    }
}

fn sample() -> Rules {
    Rules {
        goal: "Build a lobby scope gate".into(),
        in_scope: vec!["PUT and GET /brief and /rules endpoints".into(), "scope gate rejects unrelated work".into()],
        out_of_scope: vec![
            "No telemetry or analytics".into(),
            "Unrelated work outside the deliverables and constraints".into(),
            "Anything not listed under in_scope or artifacts".into(),
        ],
        artifacts: vec!["src/server.rs".into(), "src/scope.rs".into()],
        definition_of_done: vec!["verify with cargo test".into(), "The lobby verify command passes on main".into()],
        ownership: vec!["alpha touches src/server.rs".into()],
        ..Rules::default()
    }
}

fn narrow() -> Rules {
    Rules {
        goal: "Ship the router".into(),
        in_scope: vec!["touch only src/lib.rs".into()],
        out_of_scope: vec!["no network calls".into(), "must not edit config".into()],
        artifacts: vec!["src/router.rs".into()],
        definition_of_done: vec!["cargo test passes".into()],
        ownership: vec!["bob owns docs/".into()],
        ..Rules::default()
    }
}

fn prefixes() -> Rules {
    Rules {
        goal: "Prefix test".into(),
        in_scope: vec!["endpoint handler".into()],
        out_of_scope: vec![
            "do not delete data".into(),
            "don't touch secrets".into(),
            "never send mail".into(),
            "without approval commit".into(),
            "exclude vendor code".into(),
            "avoid global state".into(),
            "forbid shell exec".into(),
            "prohibited: dark pattern".into(),
            "off limits: legacy folder".into(),
            "out of scope: mobile app".into(),
            "out of scope billing".into(),
            "must not deploy".into(),
            "not allowed".into(),
            "no logs/traces or metrics".into(),
        ],
        ..Rules::default()
    }
}

fn alternatives() -> Rules {
    Rules {
        goal: "Alt test".into(),
        in_scope: vec!["write parser".into()],
        out_of_scope: vec!["no telemetry or analytics".into(), "no logs/traces or metrics".into()],
        ..Rules::default()
    }
}

fn main() {
    let out = std::env::args().nth(1).expect("usage: gen-vectors <out.jsonl>");
    let mut g = Gen { lines: Vec::new() };
    let s = sample();
    let n = narrow();
    let p = prefixes();
    let a = alternatives();

    // --- no rules published yet: fail closed, recorded tracks the rationale
    g.add(
        "no-rules-plain",
        None,
        "Add a cryptocurrency price ticker",
        None,
        "out_of_scope",
        false,
        "no build rules published yet — the host must PUT /brief or PUT /rules first",
        &[],
    );
    g.add(
        "no-rules-with-rationale",
        None,
        "Add a cryptocurrency price ticker",
        Some("it supports the scope gate deliverables"),
        "out_of_scope",
        true,
        "no build rules published yet — the host must PUT /brief or PUT /rules first",
        &[],
    );
    g.add(
        "no-rules-whitespace-rationale",
        None,
        "anything",
        Some("   "),
        "out_of_scope",
        false,
        "no build rules published yet — the host must PUT /brief or PUT /rules first",
        &[],
    );
    g.add("no-rules-empty-proposal", None, "", None, "out_of_scope", false, "proposal is required", &[]);
    g.add(
        "no-rules-empty-proposal-with-rationale",
        None,
        "   ",
        Some("it supports the scope gate deliverables"),
        "out_of_scope",
        true,
        "proposal is required",
        &[],
    );
    g.add(
        "sample-empty-proposal-with-rationale",
        Some(&s),
        "",
        Some("it supports the scope gate deliverables"),
        "out_of_scope",
        true,
        "proposal is required",
        &[],
    );
    g.add("sample-whitespace-proposal", Some(&s), " \t\n ", None, "out_of_scope", false, "proposal is required", &[]);

    // --- in_scope: phrase match on each kind of rule (in_scope, artifact, goal)
    g.add(
        "in-scope-rule-exact",
        Some(&s),
        "PUT and GET /brief and /rules endpoints",
        None,
        "in_scope",
        false,
        "in scope: matches rule 'PUT and GET /brief and /rules endpoints'",
        &["PUT and GET /brief and /rules endpoints"],
    );
    g.add(
        "in-scope-rule-reordered-words",
        Some(&s),
        "add put/GET /BRIEF & /RULES endpoints now",
        None,
        "in_scope",
        false,
        "in scope: matches rule 'PUT and GET /brief and /rules endpoints'",
        &["PUT and GET /brief and /rules endpoints"],
    );
    g.add(
        "in-scope-rule-second-list-rule",
        Some(&s),
        "scope gate rejects unrelated work",
        None,
        "in_scope",
        false,
        "in scope: matches rule 'scope gate rejects unrelated work'",
        &["scope gate rejects unrelated work"],
    );
    g.add(
        "in-scope-artifact-phrase",
        Some(&s),
        "edit src/server.rs",
        None,
        "in_scope",
        false,
        "in scope: matches rule 'src/server.rs'",
        &["src/server.rs"],
    );
    g.add(
        "in-scope-artifact-punctuated",
        Some(&s),
        "please update SRC/SERVER.RS today",
        None,
        "in_scope",
        false,
        "in scope: matches rule 'src/server.rs'",
        &["src/server.rs"],
    );
    g.add(
        "in-scope-goal-phrase",
        Some(&s),
        "build a lobby scope gate",
        None,
        "in_scope",
        false,
        "in scope: matches rule 'Build a lobby scope gate'",
        &["Build a lobby scope gate"],
    );
    g.add(
        "in-scope-goal-through-tokens",
        Some(&s),
        "lobby gate",
        None,
        "in_scope",
        false,
        "in scope: matches rule 'gate'",
        &["gate"],
    );
    g.add(
        "in-scope-token-only",
        Some(&s),
        "alpha",
        None,
        "in_scope",
        false,
        "in scope: matches rule 'alpha'",
        &["alpha"],
    );
    g.add(
        "in-scope-ownership-token",
        Some(&s),
        "who touches src",
        None,
        "in_scope",
        false,
        "in scope: matches rule 'src'",
        &["src"],
    );
    g.add(
        "in-scope-done-token",
        Some(&s),
        "cargo",
        None,
        "in_scope",
        false,
        "in scope: matches rule 'cargo'",
        &["cargo"],
    );
    g.add(
        "in-scope-two-phrase-rules",
        Some(&s),
        "PUT and GET /brief and /rules endpoints plus scope gate rejects unrelated work",
        None,
        "in_scope",
        false,
        "in scope: matches rule 'PUT and GET /brief and /rules endpoints'",
        &["PUT and GET /brief and /rules endpoints", "scope gate rejects unrelated work"],
    );
    g.add(
        "in-scope-with-rationale",
        Some(&s),
        "Add the GET /brief endpoint",
        Some("needed for tests"),
        "in_scope",
        true,
        "in scope: matches rule 'brief' (rationale recorded)",
        &["brief"],
    );
    g.add(
        "in-scope-rule-with-rationale",
        Some(&s),
        "scope gate rejects unrelated work",
        Some("it is the deliverable"),
        "in_scope",
        true,
        "in scope: matches rule 'scope gate rejects unrelated work' (rationale recorded)",
        &["scope gate rejects unrelated work"],
    );
    g.add(
        "in-scope-goal-punctuated",
        Some(&s),
        "build a lobby-scope-gate",
        None,
        "in_scope",
        false,
        "in scope: matches rule 'Build a lobby scope gate'",
        &["Build a lobby scope gate"],
    );

    // --- narrow rules: more phrase/token shapes
    g.add(
        "narrow-in-scope-rule",
        Some(&n),
        "touch only src/lib.rs",
        None,
        "in_scope",
        false,
        "in scope: matches rule 'touch only src/lib.rs'",
        &["touch only src/lib.rs"],
    );
    g.add(
        "narrow-in-scope-artifact",
        Some(&n),
        "edit src/router.rs",
        None,
        "in_scope",
        false,
        "in scope: matches rule 'src/router.rs'",
        &["src/router.rs"],
    );
    g.add(
        "narrow-in-scope-goal-token",
        Some(&n),
        "router",
        None,
        "in_scope",
        false,
        "in scope: matches rule 'router'",
        &["router"],
    );
    g.add(
        "narrow-in-scope-ownership-token",
        Some(&n),
        "docs",
        None,
        "in_scope",
        false,
        "in scope: matches rule 'docs'",
        &["docs"],
    );
    g.add(
        "narrow-unrelated-proposal",
        Some(&n),
        "Add a cryptocurrency price ticker",
        None,
        "needs_explanation",
        false,
        "out of scope: proposal does not match any in_scope rule or artifact of 'Ship the router' — explain how it relates to the build (send rationale)",
        &[],
    );

    // --- needs_explanation target when the goal is empty
    let no_goal = Rules { goal: String::new(), in_scope: vec!["write parser".into()], ..Rules::default() };
    g.add(
        "needs-explanation-empty-goal-target",
        Some(&no_goal),
        "Add a cryptocurrency price ticker",
        None,
        "needs_explanation",
        false,
        "out of scope: proposal does not match any in_scope rule or artifact of 'the build rules' — explain how it relates to the build (send rationale)",
        &[],
    );
    g.add(
        "empty-goal-in-scope-token",
        Some(&no_goal),
        "parser",
        None,
        "in_scope",
        false,
        "in scope: matches rule 'parser'",
        &["parser"],
    );

    // --- proposal that is too short / has no usable tokens
    g.add(
        "proposal-only-short-tokens",
        Some(&s),
        "x y z",
        None,
        "needs_explanation",
        false,
        "out of scope: proposal does not match any in_scope rule or artifact of 'Build a lobby scope gate' — explain how it relates to the build (send rationale)",
        &[],
    );
    g.add(
        "proposal-only-stopwords",
        Some(&s),
        "the and for with this that",
        None,
        "needs_explanation",
        false,
        "out of scope: proposal does not match any in_scope rule or artifact of 'Build a lobby scope gate' — explain how it relates to the build (send rationale)",
        &[],
    );
    g.add(
        "proposal-digits-short",
        Some(&s),
        "do 42 7",
        None,
        "needs_explanation",
        false,
        "out of scope: proposal does not match any in_scope rule or artifact of 'Build a lobby scope gate' — explain how it relates to the build (send rationale)",
        &[],
    );
    g.add(
        "proposal-digits-long-token",
        Some(&no_goal),
        "build 1234 parser",
        None,
        "in_scope",
        false,
        "in scope: matches rule 'parser'",
        &["parser"],
    );

    // --- hard out_of_scope rules
    g.add(
        "out-rule-exact",
        Some(&s),
        "add telemetry collection",
        None,
        "out_of_scope",
        false,
        "out of scope: proposal matches prohibited rule 'No telemetry or analytics'",
        &["No telemetry or analytics"],
    );
    g.add(
        "out-rule-with-rationale",
        Some(&s),
        "add telemetry collection",
        Some("telemetry relates to the hub endpoints"),
        "out_of_scope",
        true,
        "out of scope: proposal matches prohibited rule 'No telemetry or analytics' — an explanation cannot override an explicit out_of_scope rule",
        &["No telemetry or analytics"],
    );
    g.add(
        "out-rule-alternative-second",
        Some(&a),
        "collect analytics nightly",
        None,
        "out_of_scope",
        false,
        "out of scope: proposal matches prohibited rule 'no telemetry or analytics'",
        &["no telemetry or analytics"],
    );
    g.add(
        "out-rule-alternative-first",
        Some(&a),
        "telemetry stream",
        None,
        "out_of_scope",
        false,
        "out of scope: proposal matches prohibited rule 'no telemetry or analytics'",
        &["no telemetry or analytics"],
    );
    g.add(
        "out-rule-slash-first",
        Some(&a),
        "write logs",
        None,
        "out_of_scope",
        false,
        "out of scope: proposal matches prohibited rule 'no logs/traces or metrics'",
        &["no logs/traces or metrics"],
    );
    g.add(
        "out-rule-slash-second",
        Some(&a),
        "keep traces",
        None,
        "out_of_scope",
        false,
        "out of scope: proposal matches prohibited rule 'no logs/traces or metrics'",
        &["no logs/traces or metrics"],
    );
    g.add(
        "out-rule-or-third",
        Some(&a),
        "show metrics",
        None,
        "out_of_scope",
        false,
        "out of scope: proposal matches prohibited rule 'no logs/traces or metrics'",
        &["no logs/traces or metrics"],
    );
    g.add(
        "out-rule-two-hits",
        Some(&a),
        "telemetry and traces",
        None,
        "out_of_scope",
        false,
        "out of scope: proposal matches prohibited rule 'no telemetry or analytics'",
        &["no telemetry or analytics", "no logs/traces or metrics"],
    );
    g.add(
        "out-rule-beats-in-scope-match",
        Some(&a),
        "write parser with telemetry",
        None,
        "out_of_scope",
        false,
        "out of scope: proposal matches prohibited rule 'no telemetry or analytics'",
        &["no telemetry or analytics"],
    );

    // --- negative prefix table
    for (name, proposal, rule) in [
        ("prefix-do-not", "delete data now", "do not delete data"),
        ("prefix-dont", "touch secrets now", "don't touch secrets"),
        ("prefix-never", "send mail today", "never send mail"),
        ("prefix-without", "approval commit now", "without approval commit"),
        ("prefix-exclude", "vendor code here", "exclude vendor code"),
        ("prefix-avoid", "global state here", "avoid global state"),
        ("prefix-forbid", "shell exec here", "forbid shell exec"),
        ("prefix-prohibited", "dark pattern here", "prohibited: dark pattern"),
        ("prefix-off-limits", "legacy folder here", "off limits: legacy folder"),
        ("prefix-out-of-scope-colon", "mobile app here", "out of scope: mobile app"),
        ("prefix-out-of-scope-space", "billing here", "out of scope billing"),
        ("prefix-must-not", "deploy now", "must not deploy"),
        ("prefix-not", "allowed here", "not allowed"),
    ] {
        let reason = format!("out of scope: proposal matches prohibited rule '{rule}'");
        g.add(name, Some(&p), proposal, None, "out_of_scope", false, &reason, &[rule]);
    }
    g.add(
        "prefix-alternative-table-in-scope-still",
        Some(&p),
        "add endpoint handler",
        None,
        "in_scope",
        false,
        "in scope: matches rule 'endpoint handler'",
        &["endpoint handler"],
    );

    // --- generic out_of_scope entries are ignored
    g.add(
        "generic-out-nothing-listed",
        Some(&s),
        "anything not listed under in_scope or artifacts",
        None,
        "in_scope",
        false,
        "in scope: matches rule 'scope'",
        &["scope"],
    );
    g.add(
        "generic-out-unrelated-work",
        Some(&s),
        "unrelated work outside the deliverables and constraints",
        None,
        "in_scope",
        false,
        "in scope: matches rule 'unrelated'",
        &["unrelated"],
    );
    let only_generic = Rules {
        goal: "Ship the router".into(),
        in_scope: vec!["write parser".into()],
        out_of_scope: vec![
            "".into(),
            "   ".into(),
            "Unrelated work outside the deliverables and constraints".into(),
            "Anything not listed under in_scope or artifacts".into(),
        ],
        ..Rules::default()
    };
    g.add(
        "generic-out-only-rules",
        Some(&only_generic),
        "Add a cryptocurrency price ticker",
        None,
        "needs_explanation",
        false,
        "out of scope: proposal does not match any in_scope rule or artifact of 'Ship the router' — explain how it relates to the build (send rationale)",
        &[],
    );

    // --- needs_explanation + rationale checks
    g.add(
        "rationale-too-short",
        Some(&s),
        "Add a cryptocurrency price ticker",
        Some("xyz"),
        "out_of_scope",
        true,
        "rejected: explanation is too short to check against the rules — explanation recorded, proposal rejected again",
        &[],
    );
    g.add(
        "rationale-short-eleven-chars",
        Some(&s),
        "Add a cryptocurrency price ticker",
        Some("it relates."),
        "out_of_scope",
        true,
        "rejected: explanation is too short to check against the rules — explanation recorded, proposal rejected again",
        &[],
    );
    g.add(
        "rationale-long-no-citation",
        Some(&s),
        "Add a cryptocurrency price ticker",
        Some("bananas apples oranges only"),
        "out_of_scope",
        true,
        "rejected: explanation does not cite any in_scope rule, artifact or definition-of-done item — explanation recorded, proposal rejected again",
        &[],
    );
    g.add(
        "rationale-cites-token",
        Some(&s),
        "Add a cryptocurrency price ticker",
        Some("brief endpoint"),
        "in_scope",
        true,
        "accepted with explanation: rationale ties the proposal to rule 'brief' (recorded)",
        &["brief"],
    );
    g.add(
        "rationale-cites-phrase-rule",
        Some(&s),
        "Add a cryptocurrency price ticker",
        Some("It serves the scope gate rejects unrelated work rule"),
        "in_scope",
        true,
        "accepted with explanation: rationale ties the proposal to rule 'scope gate rejects unrelated work' (recorded)",
        &["scope gate rejects unrelated work"],
    );
    g.add(
        "rationale-cites-goal-phrase",
        Some(&s),
        "Add a cryptocurrency price ticker",
        Some("It feeds the lobby scope gate deliverables: the hub endpoints need live prices for tests"),
        "in_scope",
        true,
        "accepted with explanation: rationale ties the proposal to rule 'Build a lobby scope gate' (recorded)",
        &["Build a lobby scope gate"],
    );
    g.add(
        "rationale-cites-two-phrases",
        Some(&s),
        "Add a cryptocurrency price ticker",
        Some("build a lobby scope gate and edit src/server.rs"),
        "in_scope",
        true,
        "accepted with explanation: rationale ties the proposal to rule 'src/server.rs' (recorded)",
        &["src/server.rs", "src/scope.rs", "Build a lobby scope gate"],
    );
    g.add(
        "rationale-cites-token-and-out-rule",
        Some(&s),
        "Add a cryptocurrency price ticker",
        Some("no telemetry or analytics but it lists lobby"),
        "in_scope",
        true,
        "accepted with explanation: rationale ties the proposal to rule 'lobby' (recorded)",
        &["lobby"],
    );
    g.add(
        "rationale-exactly-twelve-chars-cites-token",
        Some(&s),
        "Add a cryptocurrency price ticker",
        Some("lobby gates!"),
        "in_scope",
        true,
        "accepted with explanation: rationale ties the proposal to rule 'lobby' (recorded)",
        &["lobby"],
    );
    g.add(
        "rationale-whitespace-is-absent-needs-explanation",
        Some(&s),
        "Add a cryptocurrency price ticker",
        Some("  \t "),
        "needs_explanation",
        false,
        "out of scope: proposal does not match any in_scope rule or artifact of 'Build a lobby scope gate' — explain how it relates to the build (send rationale)",
        &[],
    );
    g.add(
        "rationale-present-but-proposal-matches",
        Some(&s),
        "edit src/scope.rs",
        Some("yes"),
        "in_scope",
        true,
        "in scope: matches rule 'src/scope.rs' (rationale recorded)",
        &["src/scope.rs"],
    );

    // --- case folding, punctuation and whitespace in tokens
    g.add(
        "case-fold-rules-upper",
        Some(&s),
        "ADD TELEMETRY COLLECTION",
        None,
        "out_of_scope",
        false,
        "out of scope: proposal matches prohibited rule 'No telemetry or analytics'",
        &["No telemetry or analytics"],
    );
    g.add(
        "punct-underscore-splits",
        Some(&no_goal),
        "write_parser_task",
        None,
        "in_scope",
        false,
        "in scope: matches rule 'write parser'",
        &["write parser"],
    );
    g.add(
        "punct-tabs-and-newlines",
        Some(&no_goal),
        "write\tparser\nnow",
        None,
        "in_scope",
        false,
        "in scope: matches rule 'write parser'",
        &["write parser"],
    );
    g.add(
        "strip-rule-leading-punct",
        Some(&no_goal),
        "write parser",
        None,
        "in_scope",
        false,
        "in scope: matches rule 'write parser'",
        &["write parser"],
    );
    g.add(
        "unicode-transport-proposal",
        Some(&no_goal),
        "write parser café",
        None,
        "in_scope",
        false,
        "in scope: matches rule 'write parser'",
        &["write parser"],
    );

    // --- same rules, phrase vs token precedence
    let dup = Rules {
        goal: "Gate".into(),
        in_scope: vec!["write parser today".into()],
        artifacts: vec!["parser".into()],
        ..Rules::default()
    };
    g.add(
        "phrase-hit-before-token-hit",
        Some(&dup),
        "write parser today",
        None,
        "in_scope",
        false,
        "in scope: matches rule 'write parser today'",
        &["write parser today", "parser"],
    );

    // --- malformed requests (raw)
    let base = encode(Some(&s), "Add the GET /brief endpoint", None);
    let base_no_rules = encode(None, "anything", None);
    let e = |code: &str| format!("ERR {code}");
    g.raw("err-empty", "", &e("bad_header"));
    g.raw("err-no-final-lf", base.trim_end(), &e("bad_header"));
    g.raw("err-wrong-version", &base.replace("LH1 SCOPE", "LH2 SCOPE"), &e("bad_header"));
    g.raw("err-trailing-space-header", &base.replace("LH1 SCOPE\n", "LH1 SCOPE \n"), &e("bad_header"));
    g.raw("err-crlf", &base.replace('\n', "\r\n"), &e("bad_header"));
    g.raw("err-bad-rules-hdr", &base.replace("RULES 1", "RULE 1"), &e("bad_rules"));
    g.raw("err-bad-rules-value", &base.replace("RULES 1", "RULES 2"), &e("bad_rules"));
    g.raw("err-bad-rules-flag-with-content", &base_no_rules.replace("GOAL \n", "GOAL 61\n"), &e("bad_rules"));
    g.raw(
        "err-bad-rules-flag-with-list",
        &base_no_rules.replace("IN 0\n", &format!("IN 1 {}\n", hex("x"))),
        &e("bad_rules"),
    );
    g.raw("err-bad-goal", &base.replace("GOAL ", "GOALL "), &e("bad_goal"));
    g.raw("err-bad-in", &base.replace("IN 2 ", "INX 2 "), &e("bad_in"));
    g.raw("err-bad-out", &base.replace("OUT 3 ", "OUTT 3 "), &e("bad_out"));
    g.raw("err-bad-art", &base.replace("ART 2 ", "ARTT 2 "), &e("bad_art"));
    g.raw("err-bad-done", &base.replace("DONE 2 ", "DONEX 2 "), &e("bad_done"));
    g.raw("err-bad-own", &base.replace("OWN 1 ", "OWNN 1 "), &e("bad_own"));
    g.raw("err-bad-proposal", &base.replace("PROPOSAL ", "PROP "), &e("bad_proposal"));
    g.raw("err-bad-rat", &base.replace("RAT ", "RATIONALE "), &e("bad_rat"));
    g.raw("err-bad-count-too-many", &base.replace("IN 2 ", "IN 1 "), &e("bad_count"));
    g.raw("err-bad-count-too-few", &encode(Some(&s), "x", None).replace("IN 2 ", "IN 3 "), &e("bad_count"));
    g.raw("err-bad-count-nondigit", &base.replace("IN 2 ", "IN two "), &e("bad_count"));
    g.raw("err-bad-count-empty", &base.replace("IN 2 ", "IN "), &e("bad_count"));
    g.raw("err-bad-count-huge", &base.replace("IN 2 ", "IN 9999999999 "), &e("bad_count"));
    g.raw("err-bad-hex-odd", &base.replace("GOAL ", "GOAL 6"), &e("bad_hex"));
    g.raw("err-bad-hex-upper", &base.replace("GOAL ", "GOAL 4E6F"), &e("bad_hex"));
    g.raw("err-bad-hex-nonhex", &base.replace("GOAL ", "GOAL zz"), &e("bad_hex"));
    g.raw(
        "err-bad-utf8-proposal",
        &base.replace(&format!("PROPOSAL {}", hex("Add the GET /brief endpoint")), "PROPOSAL ff"),
        &e("bad_utf8"),
    );
    let head = &base[..base.find("RAT ").unwrap()];
    g.raw("err-bad-utf8-rationale", &format!("{head}RAT ff\n"), &e("bad_utf8"));
    let b = base.clone();
    let lines: Vec<&str> = b.trim_end_matches('\n').split('\n').collect();
    for (name, keep) in [
        ("err-short-after-rules", 2usize),
        ("err-short-after-goal", 3),
        ("err-short-after-in", 4),
        ("err-short-after-own", 8),
        ("err-short-after-proposal", 9),
    ] {
        let raw = format!("{}\n", lines[..keep].join("\n"));
        g.raw(name, &raw, &e("short_body"));
    }
    g.raw("err-trailing-line", &format!("{base}00\n"), &e("trailing_data"));
    g.raw("err-trailing-blank-line", &format!("{base}\n"), &e("trailing_data"));

    std::fs::write(&out, format!("{}\n", g.lines.join("\n"))).expect("write vectors");
    println!("wrote {} vectors to {}", g.lines.len(), out);
}
