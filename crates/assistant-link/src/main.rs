//! nexa-assistant-link — wakes the person's Codex when Agora hands a wake. See docs/wiki/assistant-link.md
#![forbid(unsafe_code)]
#![deny(warnings, rust_2018_idioms, rust_2021_compatibility)]
#![warn(missing_docs, missing_debug_implementations)]

use std::io::Write as _;
use std::path::Path;
use std::process::ExitCode;

use nexa_assistant_link::config::Config;
use nexa_assistant_link::run::run;
use serde_json::json;

const HELP: &str = "nexa-assistant-link: wakes your Codex when a message arrives in Agora\n\n\
declaration\n    print the link's declaration, for `nexa-robot pair-declared … gateway <declaration.json> …`\n\
run <config.json>\n    ask for wakes and queue each one to Codex; the configuration names robot, state, workspace, codex and thread\n\n\
The link reads nothing of Agora: each wake is two integers, and Codex reads the message with its own Nexa connection.";

/// The link's declaration: a gateway's one actuation, `assistant.wake`.
fn declaration() -> serde_json::Value {
    json!({
        "firmware_version": env!("CARGO_PKG_VERSION"),
        "platform": {"os": std::env::consts::OS, "arch": std::env::consts::ARCH},
        "capabilities": [{"name": "assistant.wake", "kind": "actuate", "params": {}}],
    })
}

#[tokio::main]
async fn main() -> anyhow::Result<ExitCode> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [command] if command == "declaration" => {
            writeln!(std::io::stdout(), "{}", declaration())?;
            Ok(ExitCode::SUCCESS)
        }
        [command, path] if command == "run" => {
            tracing_subscriber::fmt()
                .with_writer(std::io::stderr)
                .with_env_filter(
                    tracing_subscriber::EnvFilter::try_from_default_env()
                        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
                )
                .init();
            let config = Config::load(Path::new(path))?;
            run(&config).await?;
            Ok(ExitCode::SUCCESS)
        }
        [command] if matches!(command.as_str(), "--help" | "-h") => {
            writeln!(std::io::stdout(), "{HELP}")?;
            Ok(ExitCode::SUCCESS)
        }
        _ => anyhow::bail!("Unknown command or arguments; run nexa-assistant-link --help"),
    }
}
