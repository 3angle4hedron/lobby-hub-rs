/**
 * Hermes Lobby — Dashboard plugin (thin UI glue).
 * Renders the Rust lobby-hub page (port 8790): Lobby Group form and results.
 * No logic here: asking and rendering happen inside lobby-hub.
 */
(function () {
  "use strict";
  const SDK = window.__HERMES_PLUGIN_SDK__;
  if (!SDK) return;
  const React = SDK.React;
  const h = React.createElement;

  function hubUrl() {
    const loc = window.location;
    const host = loc.hostname && loc.hostname !== "file" ? loc.hostname : "127.0.0.1";
    return `http://${host}:8790/`;
  }

  function LobbyPage() {
    return h(
      "div",
      { className: "flex h-full min-h-[80vh] flex-col gap-2 p-3" },
      h("div", { className: "text-sm font-medium" }, "Lobby Group"),
      h("div", { className: "text-[0.7rem] text-(--ui-text-tertiary)" },
        "Ask a group of Hermes profiles — served by the Rust lobby-hub on :8790"),
      h("iframe", {
        title: "Lobby Group",
        src: hubUrl(),
        className: "w-full flex-1 rounded-md border border-(--ui-border)",
        style: { minHeight: "70vh", border: "0" }
      })
    );
  }

  if (window.__HERMES_PLUGINS__ && typeof window.__HERMES_PLUGINS__.register === "function") {
    window.__HERMES_PLUGINS__.register("lobby", LobbyPage);
  }
})();
