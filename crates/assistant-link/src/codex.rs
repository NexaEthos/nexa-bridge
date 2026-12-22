//! Codex's own door: `codex queue --thread=<thread> --message <text>`, separate arguments, no shell.

use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

use crate::config::Config;
use crate::wake::{Outcome, Wake, message};

/// How long Codex's CLI may take to queue one message before the link reports it failed.
const QUEUE_WAIT: Duration = Duration::from_mins(2);

/// Read how `codex queue` ended: exit 0 is queued, anything else failed with its status and first error line.
#[must_use]
pub fn outcome_of(code: Option<i32>, stderr: &[u8]) -> Outcome {
    if code == Some(0) {
        return Outcome::Queued;
    }
    let said = String::from_utf8_lossy(stderr);
    let first = said.lines().next().unwrap_or("no word on stderr");
    let status = code.map_or_else(|| "a signal".to_owned(), |c| c.to_string());
    Outcome::Failed(format!("codex queue ended with {status}: {first}"))
}

/// Queue the wake's fixed text to the person's chosen thread.
pub async fn queue(config: &Config, wake: &Wake) -> Outcome {
    let text = message(wake);
    let run = Command::new(&config.codex)
        .args([
            "queue",
            &format!("--thread={}", config.thread),
            "--message",
            &text,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output();
    match tokio::time::timeout(QUEUE_WAIT, run).await {
        Ok(Ok(out)) => outcome_of(out.status.code(), &out.stderr),
        Ok(Err(error)) => Outcome::Failed(format!("codex could not start: {error}")),
        Err(_) => Outcome::Failed("codex queue gave no answer within two minutes".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::outcome_of;
    use crate::wake::Outcome;

    #[test]
    fn exit_zero_is_queued_and_anything_else_says_why() {
        assert_eq!(outcome_of(Some(0), b""), Outcome::Queued);
        assert_eq!(
            outcome_of(Some(1), b"Error: thread not found\nmore"),
            Outcome::Failed("codex queue ended with 1: Error: thread not found".to_owned())
        );
        assert_eq!(
            outcome_of(None, b""),
            Outcome::Failed("codex queue ended with a signal: no word on stderr".to_owned())
        );
    }
}
