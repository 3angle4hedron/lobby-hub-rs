Closes #

## Summary

## Testing

- [ ] `cargo fmt --all --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `RUSTDOCFLAGS='-D warnings' cargo doc --no-deps --document-private-items`
- [ ] `cargo deny check` (when `Cargo.lock` or `deny.toml` changed)
- [ ] `sh -n install.sh`
- [ ] `node --input-type=module --check < hermes/desktop/plugin.js`
- [ ] `node --check hermes/dashboard/dist/index.js`
- [ ] Ran the hub and checked `curl -sS http://127.0.0.1:8790/health` plus `POST /ask`
      (real result or the clear 503 when `lobby group` is missing)
- [ ] Tried the surface that changed (page / Hermes Desktop / dashboard / Android)

If this changes the HTTP contract or the lobby JSON keys the page reads, update
`docs/MANUAL.md`, `ARCHITECTURE.md` and `CHANGELOG.md`.
