//! lobby-hub — zero-dependency Rust HTTP server that runs `lobby group ask`
//! for the Hermes desktop app, the web dashboard and the phone.
//!
//! Routes:
//!   GET  /                   mobile-first "Lobby Group" page (inline JS, no external assets)
//!   POST /ask                JSON {question, users, profiles|all, effort, max_profiles}
//!   GET  /api/group          query-string form of /ask (?question=&users=&profiles=&effort=)
//!   GET  /api/receipts       last 5 receipts from ~/.local/share/lobby/group-receipts
//!   GET  /api/guild          live guild queue, loop unit state, last round
//!   POST /api/guild/dispatch start the guild loop unit (idempotent)
//!   GET  /health             ok JSON with `lobby group` availability
//!
//! Every user-supplied value is validated and passed to the installed `lobby`
//! binary as argv entries through `std::process::Command` — never a shell.

pub mod extract;
pub mod guild;
pub mod json;
pub mod lobby;
pub mod rattle_integration;
pub mod rattle_wire;
pub mod receipts;
pub mod scope;
pub mod server;
pub mod validate;

pub use server::{Config, VERSION};
