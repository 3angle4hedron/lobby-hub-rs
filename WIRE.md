# Wire format v1

Request on stdin, response on stdout. Every request line ends in LF (the last line too).

    LH1 SCOPE
    RULES <0|1>
    GOAL <hex-goal>
    IN <n> [<hex-rule> ...]          n items, space-separated, exactly n fields after the count
    OUT <n> [<hex-rule> ...]
    ART <n> [<hex-artifact> ...]
    DONE <n> [<hex-done> ...]
    OWN <n> [<hex-ownership> ...]
    PROPOSAL <hex-proposal>
    RAT <hex-rationale>              empty hex means no rationale

Hex is lowercase `[0-9a-f]` pairs; decoded bytes must be UTF-8. Nothing may follow the last line.
When `RULES` is `0` the hub has published no rules yet: GOAL must be empty and every list must be
`0`, else `ERR bad_rules`. A count line with a non-decimal, oversized or mismatched count is
`ERR bad_count`. Any `RAT` text that trims to empty is treated as no rationale.

The request decides the scope gate verdict for `(rules, proposal, rationale)`:

    reason, verdict, recorded, matched = check_scope_at(rules, proposal, rationale, ts=0)

exactly as `src/scope.rs::check_scope_at` does: normalize phrases and tokens, check hard
`out_of_scope` rules (generic "unrelated work outside…" / "anything not listed…" entries are
ignored) with their `or` and `/` alternatives and negative prefix table, then match in-scope rule
phrases/tokens (goal, in_scope, artifacts) and, for unmatched proposals with a rationale, check
the rationale is at least 12 characters and cites an in-scope rule or corpus token.

Response, one line + LF:

    OK <verdict> <0|1> <hex-reason> <n> [<hex-matched> ...]
    ERR <code>            bad_header | bad_rules | bad_goal | bad_in | bad_out | bad_art | bad_done |
                          bad_own | bad_proposal | bad_rat | bad_count | bad_hex | bad_utf8 |
                          short_body | trailing_data | too_large

`verdict` is `in_scope`, `needs_explanation` or `out_of_scope`; `<0|1>` is `recorded`; `<n>` is the
number of matched rules followed by their hex-encoded text in rule order.

Input above 1 MiB gets `ERR too_large`. A malformed request never yields `OK`; callers must treat
anything but `OK` (or a twin answer) as a fallback to the Rust twin.
