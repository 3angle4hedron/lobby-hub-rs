/**
 * Hermes Lobby — in-app dashboard plugin UI.
 * Plain IIFE: form + result presentation only. Calls /api/plugins/lobby/*
 * (same origin, session auth via SDK.fetchJSON) which runs the installed
 * `lobby group ask --json` through argv. No iframe, no external page.
 */
(function () {
  "use strict";
  const SDK = window.__HERMES_PLUGIN_SDK__;
  if (!SDK || !window.__HERMES_PLUGINS__) return;
  const React = SDK.React;
  const h = React.createElement;
  const hooks = SDK.hooks || {};
  const useState = hooks.useState || React.useState;
  const useEffect = hooks.useEffect || React.useEffect;
  const C = SDK.components || {};

  const Card = C.Card || "div";
  const CardHeader = C.CardHeader || "div";
  const CardTitle = C.CardTitle || "div";
  const CardContent = C.CardContent || "div";
  const Badge = C.Badge || "span";
  const Button = C.Button || function FallbackButton(props) {
    return h("button", Object.assign({ type: "button" }, props, {
      style: Object.assign({ minHeight: 44, padding: "8px 16px", borderRadius: 8, border: "1px solid var(--color-border, #444)", background: "transparent", color: "inherit", cursor: "pointer", opacity: props.disabled ? 0.5 : 1 }, props.style || {}),
    }));
  };
  const Input = C.Input || function FallbackInput(props) {
    return h("input", Object.assign({}, props, {
      style: Object.assign({ width: "100%", minHeight: 44, padding: "8px 12px", borderRadius: 8, border: "1px solid var(--color-border, #444)", background: "transparent", color: "inherit" }, props.style || {}),
    }));
  };
  const Label = C.Label || "label";
  const Checkbox = C.Checkbox || function FallbackCheckbox(props) {
    const p = Object.assign({}, props);
    delete p.onCheckedChange;
    return h("input", Object.assign({}, p, {
      type: "checkbox",
      checked: !!props.checked,
      onChange: function (e) { if (props.onCheckedChange) props.onCheckedChange(e.target.checked); },
      style: { width: 22, height: 22 },
    }));
  };

  function Select(props) {
    if (C.Select && C.SelectOption) {
      return h(C.Select, {
        value: props.value,
        className: props.className || "min-h-[44px]",
        disabled: props.disabled,
        onValueChange: function (v) { props.onChange(v == null ? "" : String(v)); },
      }, (props.options || []).map(function (o) {
        return h(C.SelectOption, { key: o.value, value: o.value }, o.label);
      }));
    }
    return h("select", {
      value: props.value,
      disabled: props.disabled,
      onChange: function (e) { props.onChange(e.target.value); },
      style: { width: "100%", minHeight: 44, padding: "8px 12px", borderRadius: 8, border: "1px solid var(--color-border, #444)", background: "transparent", color: "inherit" },
      children: (props.options || []).map(function (o) { return h("option", { key: o.value, value: o.value }, o.label); }),
    });
  }

  function fetchJSON(path, opts) {
    opts = opts || {};
    const init = { method: opts.method || "GET" };
    if (opts.body !== undefined) {
      init.headers = { "Content-Type": "application/json" };
      init.body = JSON.stringify(opts.body);
    }
    if (typeof SDK.fetchJSON === "function") return SDK.fetchJSON(path, init);
    return fetch(path, Object.assign({ credentials: "same-origin" }, init)).then(function (r) {
      return r.text().then(function (t) {
        let data = null;
        try { data = t ? JSON.parse(t) : null; } catch (e) { data = null; }
        if (!r.ok) {
          let msg = (data && (data.detail || data.error)) || t || ("HTTP " + r.status);
          if (typeof msg !== "string") msg = JSON.stringify(msg);
          throw new Error(msg);
        }
        return data || {};
      });
    });
  }

  function errText(err) {
    if (!err) return "";
    return typeof err === "string" ? err : (err.message || String(err));
  }

  function Panel(props) {
    return h(Card, { className: "rounded-xl border p-4 mb-3 " + (props.className || "") },
      props.title ? h(CardHeader, { className: "pb-2" }, h(CardTitle, { className: "text-base font-semibold" }, props.title)) : null,
      h(CardContent, { className: "flex flex-col gap-3" }, props.children)
    );
  }

  function Pre(props) {
    return h("pre", { style: { whiteSpace: "pre-wrap", wordBreak: "break-word", fontFamily: "ui-monospace, monospace", fontSize: 12, lineHeight: 1.45, maxHeight: 420, overflow: "auto", padding: 10, borderRadius: 8, border: "1px solid var(--color-border, #333)", background: "rgba(127,127,127,0.06)" } }, props.children);
  }

  function Pill(props) {
    return h(Badge, { className: "px-2 py-0.5 rounded-md text-xs " + (props.ok ? "bg-green-500/15" : "bg-red-500/15") }, props.children);
  }

  function first(obj, keys) {
    if (!obj || typeof obj !== "object") return undefined;
    for (let i = 0; i < keys.length; i++) {
      if (obj[keys[i]] !== undefined && obj[keys[i]] !== null && obj[keys[i]] !== "") return obj[keys[i]];
    }
    return undefined;
  }

  function textOf(v) {
    if (v == null) return "";
    if (typeof v === "string") return v;
    if (typeof v === "number" || typeof v === "boolean") return String(v);
    if (Array.isArray(v)) return v.map(textOf).join(", ");
    return JSON.stringify(v, null, 2);
  }

  function resultView(res) {
    if (!res || !res.ok) return null;
    const result = res.result && typeof res.result === "object" ? res.result : null;
    if (!result) {
      return h(Panel, { title: "Result" }, h(Pre, null, res.result_text || JSON.stringify(res, null, 2)));
    }
    const plan = first(result, ["effort_plan", "plan", "planning"]) || result;
    const selected = first(result, ["selected", "answers", "responses", "replies"]);
    const answers = Array.isArray(selected) ? selected : [];
    const peerAsks = first(result, ["peer_asks", "peerAsks", "peer_questions", "peerQuestions"]) || [];
    const chair = first(result, ["chair", "chair_verdict", "chairVerdict", "verdict", "final"]);
    const stopReason = first(result, ["stop_reason", "stopReason", "stopped_reason", "reason"]) || (result.errors && result.errors.length ? result.errors.join(" · ") : "");
    const receipt = res.receipt || first(result, ["receipt", "receipt_path", "receiptPath"]) || "";
    const selectedProfiles = Array.isArray(plan.selected) ? plan.selected : (Array.isArray(plan.profiles) ? plan.profiles : []);
    const planEffort = first(plan, ["global_effort", "effort"]);
    const requested = first(plan, ["requested_effort"]);
    return h("div", null,
      h(Panel, { title: "Plan" },
        h("div", { className: "flex flex-wrap gap-2 items-center" },
          h(Pill, { ok: true }, "effort " + textOf(planEffort || "auto") + (requested && requested !== planEffort ? " (asked " + textOf(requested) + ")" : "")),
          result.dry_run ? h(Pill, { ok: true }, "dry run") : null,
          plan && plan.users != null ? h(Pill, { ok: true }, "users " + textOf(plan.users)) : null,
          result.users != null ? h(Pill, { ok: true }, "users " + textOf(result.users)) : null
        ),
        selectedProfiles.length ? h("div", { className: "flex flex-col gap-1" },
          selectedProfiles.map(function (p, i) {
            const name = first(p, ["profile", "name"]) || textOf(p);
            return h("div", { key: i, className: "text-sm" },
              h("b", null, textOf(name)),
              p && p.score != null ? " · score " + textOf(p.score) : "",
              p && p.effort ? " · " + textOf(p.effort) : "",
              p && p.role ? h("div", { className: "text-xs opacity-60" }, textOf(p.role)) : null
            );
          })
        ) : h("div", { className: "text-sm opacity-70" }, "No profiles selected.")
      ),
      answers.length ? h(Panel, { title: "Answers (" + answers.length + ")" },
        answers.map(function (a, i) {
          const profile = first(a, ["profile", "agent", "name", "id"]) || "?";
          const body = first(a, ["answer", "full", "text", "content", "response", "reply", "answer_excerpt", "excerpt", "error"]) || (result.dry_run ? "(dry run — no answer)" : "(empty answer)");
          return h("div", { key: i, className: "rounded-lg border p-3" },
            h("div", { className: "flex flex-wrap items-center gap-2 mb-1" },
              h("b", { className: "text-sm" }, textOf(profile)),
              a && a.effort ? h(Pill, { ok: true }, textOf(a.effort)) : null,
              a && a.ms ? h("span", { className: "text-xs opacity-60" }, (Number(a.ms) / 1000).toFixed(1) + "s") : null,
              a && a.ok === false ? h(Pill, { ok: false }, "failed") : null
            ),
            h("div", { className: "text-sm whitespace-pre-wrap break-words" }, textOf(body))
          );
        })
      ) : null,
      Array.isArray(peerAsks) && peerAsks.length ? h(Panel, { title: "Peer asks (" + peerAsks.length + ")" },
        peerAsks.map(function (p, i) {
          const from = first(p, ["from", "asker", "profile_from", "source", "profile"]) || "?";
          const to = first(p, ["to", "target", "profile_to", "dest", "recipient"]) || "?";
          const q = first(p, ["question", "prompt", "ask", "text"]) || "";
          const ans = first(p, ["answer", "excerpt", "reply", "response", "answer_text", "error"]) || "";
          return h("div", { key: i, className: "rounded-lg border p-3" },
            h("div", { className: "text-sm font-semibold" }, textOf(from) + " → " + textOf(to)),
            h("div", { className: "text-sm whitespace-pre-wrap break-words" }, textOf(q)),
            ans ? h("div", { className: "text-xs whitespace-pre-wrap break-words opacity-80 mt-1" }, "Answer: " + textOf(ans)) : null
          );
        })
      ) : null,
      chair ? h(Panel, { title: "Chair verdict" + (chair && typeof chair === "object" && chair.profile ? " (" + textOf(chair.profile) + ")" : "") },
        h("div", { className: "text-sm whitespace-pre-wrap break-words" },
          typeof chair === "string" ? chair : textOf(first(chair, ["verdict", "answer", "text", "summary", "content", "response", "decision", "error"]) || chair)
        )
      ) : null,
      stopReason ? h(Panel, { title: "Stop reason" }, h("div", { className: "text-sm whitespace-pre-wrap break-words" }, textOf(stopReason))) : null,
      result.errors && result.errors.length ? h(Panel, { title: "Errors" }, h(Pre, null, result.errors.map(textOf).join("\n"))) : null,
      receipt ? h(Panel, { title: "Receipt" }, h("div", { className: "text-xs font-mono break-all" }, textOf(receipt))) : null,
      h("details", null,
        h("summary", { className: "cursor-pointer text-sm opacity-70 py-2" }, "Raw JSON result"),
        h(Pre, null, JSON.stringify(result, null, 2))
      )
    );
  }

  function LobbyPage() {
    const [question, setQuestion] = useState("");
    const [users, setUsers] = useState("1");
    const [effort, setEffort] = useState("auto");
    const [profiles, setProfiles] = useState("");
    const [untilDone, setUntilDone] = useState(false);
    const [health, setHealth] = useState(null);
    const [healthErr, setHealthErr] = useState("");
    const [busy, setBusy] = useState(false);
    const [err, setErr] = useState("");
    const [res, setRes] = useState(null);
    const [receipts, setReceipts] = useState(null);
    const [receiptsErr, setReceiptsErr] = useState("");

    function loadHealth() {
      setHealthErr("");
      fetchJSON("/api/plugins/lobby/health").then(setHealth).catch(function (e) { setHealthErr(errText(e)); });
    }
    function loadReceipts() {
      setReceiptsErr("");
      fetchJSON("/api/plugins/lobby/receipts").then(setReceipts).catch(function (e) { setReceiptsErr(errText(e)); });
    }
    useEffect(function () {
      loadHealth();
      loadReceipts();
      const t = setInterval(loadHealth, 30000);
      return function () { clearInterval(t); };
    }, []);

    function ask() {
      const q = question.trim();
      if (!q) { setErr("Question is required."); return; }
      const n = parseInt(users, 10);
      if (!(n >= 1 && n <= 64)) { setErr("Users must be 1–64."); return; }
      if (untilDone && health && health.until_done === false) { setErr("This lobby build does not support --until-done. Uncheck it or update lobby-multiplayer-rs."); return; }
      setBusy(true); setErr(""); setRes(null);
      fetchJSON("/api/plugins/lobby/ask", {
        method: "POST",
        body: { question: q, users: n, effort: effort, profiles: profiles.trim(), until_done: !!untilDone },
      }).then(function (d) {
        setRes(d);
        if (d && !d.ok) setErr(d.error || "Ask failed");
        loadReceipts();
      }).catch(function (e) { setErr(errText(e)); }).finally(function () { setBusy(false); });
    }

    const supportsUntil = !health || health.until_done !== false;
    const receiptList = receipts && Array.isArray(receipts.receipts) ? receipts.receipts : [];
    return h("div", { className: "h-full overflow-auto p-3 flex flex-col gap-2" },
      h("div", { className: "flex flex-col gap-1" },
        h("div", { className: "text-lg font-semibold" }, "Lobby Group"),
        h("div", { className: "text-xs opacity-70" }, "Ask a group of Hermes profiles — plan, answers, peer asks, chair verdict and receipt.")
      ),
      h(Panel, { title: "Group health" },
        healthErr ? h("div", { className: "text-sm text-red-400" }, healthErr) : null,
        health ? h("div", { className: "flex flex-wrap gap-2 items-center" },
          h(Pill, { ok: !!health.ok }, health.ok ? "ready" : "unavailable"),
          h("span", { className: "text-xs font-mono opacity-70" }, health.version || ""),
          h("span", { className: "text-xs opacity-70" }, (health.profiles || []).length + " profiles"),
          h(Pill, { ok: supportsUntil }, supportsUntil ? "until-done supported" : "until-done not in this build")
        ) : h("div", { className: "text-sm opacity-70" }, "Checking lobby binary…")
      ),
      h(Panel, { title: "Ask the group" },
        h("div", { className: "flex flex-col gap-1" },
          h(Label, { className: "text-xs" }, "Question"),
          h("textarea", {
            rows: 4,
            value: question,
            onChange: function (e) { setQuestion(e.target.value); },
            placeholder: "What should the group decide?",
            style: { width: "100%", padding: 10, borderRadius: 8, border: "1px solid var(--color-border, #444)", background: "transparent", color: "inherit", fontSize: 15, lineHeight: 1.45 },
          })
        ),
        h("div", { className: "flex flex-wrap gap-3 items-end" },
          h("div", { className: "flex flex-col gap-1 w-28" },
            h(Label, { className: "text-xs" }, "Users"),
            h(Input, { type: "number", min: 1, max: 64, value: users, onChange: function (e) { setUsers(e.target.value); } })
          ),
          h("div", { className: "flex flex-col gap-1 w-36" },
            h(Label, { className: "text-xs" }, "Effort"),
            h(Select, { value: effort, onChange: setEffort, options: [{ value: "auto", label: "Auto" }, { value: "low", label: "Low" }, { value: "medium", label: "Medium" }, { value: "high", label: "High" }] })
          ),
          h("div", { className: "flex flex-col gap-1 flex-1 min-w-[160px]" },
            h(Label, { className: "text-xs" }, "Profiles (blank = auto, or 'all', or a,b)"),
            h(Input, { placeholder: "auto", value: profiles, onChange: function (e) { setProfiles(e.target.value); } })
          ),
          h("label", { className: "flex items-center gap-2 text-sm min-h-[44px]" },
            h(Checkbox, { checked: untilDone, disabled: !supportsUntil, onCheckedChange: setUntilDone }),
            "Until done"
          )
        ),
        h("div", { className: "flex flex-wrap gap-2 items-center" },
          h(Button, { onClick: ask, disabled: busy || (health && !health.ok), className: "min-h-[48px] px-5 text-base font-semibold", style: { background: "var(--color-primary, #8b5cf6)", color: "var(--color-primary-foreground, #fff)" } },
            busy ? "Asking the group…" : "Ask the group"
          ),
          busy ? h("span", { className: "text-xs opacity-70" }, "Profiles answer in real time; this can take a minute.") : null,
          res ? h(Button, { onClick: function () { setRes(null); } }, "Clear result") : null
        ),
        err ? h("div", { className: "text-sm rounded-lg px-3 py-2 bg-red-500/10" }, err) : null
      ),
      resultView(res),
      h(Panel, { title: "Recent receipts" },
        h("div", { className: "flex gap-2" }, h(Button, { onClick: loadReceipts }, "Refresh receipts")),
        receiptsErr ? h("div", { className: "text-sm text-red-400" }, receiptsErr) : null,
        receiptList.length ? receiptList.map(function (r) {
          const d = r.data && typeof r.data === "object" ? r.data : null;
          const q = d ? first(d, ["question"]) : "";
          const chair = d ? first(d, ["chair", "chair_verdict", "verdict"]) : null;
          const verdict = chair && typeof chair === "object" ? first(chair, ["verdict", "answer", "text", "summary", "content", "response", "decision"]) : chair;
          return h("details", { key: r.name, className: "border-b border-white/10 pb-1" },
            h("summary", { className: "cursor-pointer text-sm py-1" },
              h("b", null, r.name), r.modified ? h("span", { className: "text-xs opacity-60" }, " · " + new Date(r.modified * 1000).toLocaleString()) : null
            ),
            q ? h("div", { className: "text-sm opacity-80" }, "Q: " + textOf(q)) : null,
            verdict ? h("div", { className: "text-sm opacity-80 mt-1" }, "Verdict: " + textOf(verdict)) : null,
            h(Pre, null, d ? JSON.stringify(d, null, 2) : (r.preview || "(unreadable receipt)"))
          );
        }) : h("div", { className: "text-sm opacity-70" }, "No receipts yet.")
      )
    );
  }

  window.__HERMES_PLUGINS__.register("lobby", LobbyPage);
})();
