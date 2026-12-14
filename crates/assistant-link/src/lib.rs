//! The assistant link: a person's own runtime that wakes her coding assistant when Agora hands it a wake.
//!
//! It asks the workspace through the Bridge's wake doors (`nexa-robot wakes`, `wake-taken`, `wake-outcome`) and
//! queues each wake to Codex with Codex's own CLI. It reads nothing of Agora and holds no MCP token: the
//! assistant reads with its own connection. Wiki: docs/wiki/assistant-link.md
#![forbid(unsafe_code)]
#![deny(warnings, rust_2018_idioms, rust_2021_compatibility)]
#![warn(missing_docs, missing_debug_implementations)]

pub mod codex;
pub mod config;
pub mod doors;
pub mod run;
pub mod wake;
