//! The assistant link: a person's own runtime that wakes her coding assistant when Agora hands it a wake.
//!
//! It asks the workspace through the Bridge's wake doors (`nexa-robot wakes`, `wake-taken`, `wake-outcome`) and
//! queues each wake to Codex with Codex's own CLI. It reads nothing of Agora and holds no MCP token: the
//! assistant reads with its own connection. Wiki: docs/wiki/assistant-link.md
#![forbid(unsafe_code)]
#![deny(warnings, rust_2018_idioms, rust_2021_compatibility)]
#![warn(missing_docs, missing_debug_implementations)]

pub mod chats;
pub mod codex;
pub mod config;
pub mod doors;
pub mod run;
pub mod wake;

/// The program's exit status once the workspace refused the link: a supervisor stops, never restarts it.
pub const ENDED_EXIT_STATUS: u8 = 77;

/// The link's declaration: a gateway's one actuation, `assistant.wake`.
#[must_use]
pub fn declaration() -> serde_json::Value {
    serde_json::json!({
        "firmware_version": env!("CARGO_PKG_VERSION"),
        "platform": {"os": std::env::consts::OS, "arch": std::env::consts::ARCH},
        "capabilities": [{"name": "assistant.wake", "kind": "actuate", "params": {}}],
    })
}
