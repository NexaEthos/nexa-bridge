//! nexa-assistant-link — wakes the person's Codex when Agora hands a wake. See docs/wiki/assistant-link.md
#![forbid(unsafe_code)]
#![deny(warnings, rust_2018_idioms, rust_2021_compatibility)]
#![warn(missing_docs, missing_debug_implementations)]

use std::io::Write as _;
use std::path::Path;
use std::process::ExitCode;

use nexa_assistant_link::config::Config;
use nexa_assistant_link::run::run;
use nexa_assistant_link::wake::Agora;
use nexa_assistant_link::{ENDED_EXIT_STATUS, declaration};

/// Set by the desktop app: the link then stops when its stdin ends.
const SUPERVISOR_PIPE: &str = "ASSISTANT_LINK_SUPERVISOR_PIPE";

const HELP: &str = "nexa-assistant-link: wakes your Codex when a message arrives in Agora\n\n\
declaration\n    print the link's declaration, for `nexa-robot pair-declared … gateway <declaration.json> …`\n\
run <config.json>\n    ask for wakes and queue each one to Codex; the configuration names robot, state, workspace, codex and thread; prints \"on\", \"off\" or \"no_answer\" each time what Agora says of the link changes; exits with 77 once Agora refuses the link\n\n\
The link reads nothing of Agora: each wake is two integers, and Codex reads the message with its own Nexa connection.";

/// Resolve when the supervisor's pipe on stdin ends: the app that started the link is gone.
async fn pipe_closed() {
    let read = tokio::task::spawn_blocking(|| {
        std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink())
    })
    .await;
    if let Ok(Err(error)) = read {
        tracing::warn!(%error, "the supervisor's pipe failed; stopping");
    }
}

/// One JSON word a line on standard output, for whoever started the link.
fn tell(agora: Agora) {
    let said = serde_json::to_string(&agora)
        .map_err(std::io::Error::from)
        .and_then(|word| writeln!(std::io::stdout(), "{word}"));
    if let Err(error) = said {
        tracing::warn!(%error, ?agora, "what Agora says of the link could not be told");
    }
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
            let refusal = if std::env::var_os(SUPERVISOR_PIPE).is_some() {
                tokio::select! {
                    refusal = run(&config, tell) => refusal,
                    () = pipe_closed() => return Ok(ExitCode::SUCCESS),
                }
            } else {
                run(&config, tell).await
            };
            writeln!(std::io::stderr(), "Agora refused this link: {refusal}")?;
            Ok(ExitCode::from(ENDED_EXIT_STATUS))
        }
        [command] if matches!(command.as_str(), "--help" | "-h") => {
            writeln!(std::io::stdout(), "{HELP}")?;
            Ok(ExitCode::SUCCESS)
        }
        _ => anyhow::bail!("Unknown command or arguments; run nexa-assistant-link --help"),
    }
}
