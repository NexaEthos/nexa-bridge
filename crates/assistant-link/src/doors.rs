//! The Bridge's wake doors, each one run of `nexa-robot` with separate arguments and no shell.

use std::path::Path;
use std::process::Stdio;

use anyhow::{Context, Result, bail};
use serde_json::Value;
use tokio::io::AsyncWriteExt as _;
use tokio::process::Command;

use crate::config::Config;

/// What one door answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Door {
    /// The workspace's answer.
    Answer(Value),
    /// The workspace's refusal, `{"refused": …}`, which waits for the person, never for a retry.
    Refused(Value),
}

/// Read a door's exit and its one JSON line: 0 is an answer, 2 a refusal, anything else a transport failure.
/// # Errors
/// The door failed in transport, or answered no JSON line.
pub fn read(code: Option<i32>, stdout: &[u8], stderr: &[u8]) -> Result<Door> {
    let line = String::from_utf8_lossy(stdout);
    let parsed = || -> Result<Value> {
        serde_json::from_str(line.trim()).context("The door answered no JSON line")
    };
    match code {
        Some(0) => Ok(Door::Answer(parsed()?)),
        Some(2) => Ok(Door::Refused(parsed()?)),
        _ => {
            let said = String::from_utf8_lossy(stderr);
            let first = said.lines().next().unwrap_or("no word on stderr");
            bail!("The Bridge's door failed ({code:?}): {first}")
        }
    }
}

async fn door(robot: &Path, args: &[&str], stdin: Option<&[u8]>) -> Result<Door> {
    let mut child = Command::new(robot)
        .args(args)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .with_context(|| format!("Could not run {}", robot.display()))?;
    if let (Some(body), Some(mut pipe)) = (stdin, child.stdin.take()) {
        pipe.write_all(body).await?;
        drop(pipe);
    }
    let out = child.wait_with_output().await?;
    read(out.status.code(), &out.stdout, &out.stderr)
}

/// Ask for wakes, waiting up to `wait` seconds.
/// # Errors
/// The door failed in transport or answered no JSON line.
pub async fn wakes(config: &Config, wait: u64) -> Result<Door> {
    let wait = wait.to_string();
    door(
        &config.robot,
        &[
            "wakes",
            path(&config.state)?,
            &config.workspace,
            wait.as_str(),
        ],
        None,
    )
    .await
}

/// Tell the workspace the link took a wake.
/// # Errors
/// The door failed in transport or answered no JSON line.
pub async fn taken(config: &Config, wake_id: &str) -> Result<Door> {
    door(
        &config.robot,
        &[
            "wake-taken",
            path(&config.state)?,
            &config.workspace,
            wake_id,
        ],
        None,
    )
    .await
}

/// Send what Codex's door answered.
/// # Errors
/// The door failed in transport or answered no JSON line.
pub async fn outcome(config: &Config, wake_id: &str, body: &Value) -> Result<Door> {
    let body = serde_json::to_vec(body)?;
    door(
        &config.robot,
        &[
            "wake-outcome",
            path(&config.state)?,
            &config.workspace,
            wake_id,
        ],
        Some(&body),
    )
    .await
}

fn path(state: &Path) -> Result<&str> {
    state
        .to_str()
        .context("The state file's path is not valid text")
}

#[cfg(test)]
mod tests {
    use super::{Door, read};
    use serde_json::json;

    #[test]
    fn zero_answers_two_refuses_anything_else_failed_in_transport() {
        assert_eq!(
            read(Some(0), b"{\"wakes\":[],\"enabled\":true}\n", b"").ok(),
            Some(Door::Answer(json!({"wakes": [], "enabled": true})))
        );
        assert_eq!(
            read(Some(2), b"{\"refused\":{\"status\":409}}\n", b"").ok(),
            Some(Door::Refused(json!({"refused": {"status": 409}})))
        );
        assert!(read(Some(1), b"", b"Error: connection reset\n").is_err());
        assert!(read(None, b"", b"").is_err());
        assert!(read(Some(0), b"not json", b"").is_err());
    }
}
