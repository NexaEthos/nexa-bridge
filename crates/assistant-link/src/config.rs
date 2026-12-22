//! What the person chose on her computer: the Bridge's door program, the link's state, Codex and the thread.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};

/// The link's configuration, one JSON file the person writes once.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Absolute path of the `nexa-robot` program that carries the wake doors.
    pub robot: PathBuf,
    /// Absolute path of the link's private state file, written by its pairing.
    pub state: PathBuf,
    /// The workspace slug the link was approved in.
    pub workspace: String,
    /// Absolute path of Codex's own CLI.
    pub codex: PathBuf,
    /// The Codex thread a wake is queued to: its session id, or its exact name.
    pub thread: String,
}

fn plain(value: &str, extra: &[char], max: usize) -> bool {
    !value.is_empty()
        && value.chars().count() <= max
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || extra.contains(&c))
}

/// Check that a program or a file is named by its absolute path.
/// # Errors
/// The path is relative.
pub fn check_program(path: &Path, what: &str) -> Result<()> {
    ensure!(path.is_absolute(), "Name {what} by its absolute path");
    Ok(())
}

/// Check the thread's shape: one line of text, exactly as Codex shows it.
/// # Errors
/// The thread is empty, has spaces around it or holds control characters.
pub fn check_thread(thread: &str) -> Result<()> {
    ensure!(
        !thread.is_empty() && thread.trim() == thread && !thread.chars().any(char::is_control),
        "Name the Codex chat by its session id or its exact name, on one line"
    );
    Ok(())
}

impl Config {
    /// Read and check the configuration file.
    /// # Errors
    /// The file is unreadable, not the expected JSON, or names a relative path, a slug or a thread out of shape.
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read(path)
            .with_context(|| format!("Could not read the configuration {}", path.display()))?;
        let config: Self = serde_json::from_slice(&text).context(
            "The configuration is one JSON object with robot, state, workspace, codex and thread",
        )?;
        config.check()?;
        Ok(config)
    }

    /// Check every field's shape.
    /// # Errors
    /// Names the first field out of shape.
    pub fn check(&self) -> Result<()> {
        check_program(&self.robot, "the nexa-robot program")?;
        check_program(&self.state, "the link's state file")?;
        check_program(&self.codex, "Codex's CLI")?;
        if !plain(&self.workspace, &['-', '_'], 63) {
            bail!("The workspace is its slug: letters, digits, hyphens and underscores");
        }
        check_thread(&self.thread)
    }
}

#[cfg(test)]
mod tests {
    use super::Config;
    use std::path::PathBuf;

    fn config() -> Config {
        let root = std::env::temp_dir();
        Config {
            robot: root.join("Nexa Bridge.app/Contents/MacOS/nexa-robot"),
            state: root.join(".nexa-hardware/link.json"),
            workspace: "nexa-staging".to_owned(),
            codex: root.join(".local/bin/codex"),
            thread: "01a2707d-632e-7712-b867-c7baaa4bd3bb".to_owned(),
        }
    }

    #[test]
    fn a_configuration_names_absolute_paths_a_slug_and_a_thread() {
        assert!(config().check().is_ok());
        let relative = Config {
            codex: PathBuf::from("codex"),
            ..config()
        };
        assert!(relative.check().is_err());
        let named = Config {
            thread: "Fable: the release, part 2".to_owned(),
            ..config()
        };
        assert!(named.check().is_ok());
        for wrong in ["", " x", "two\nlines"] {
            let config = Config {
                thread: wrong.to_owned(),
                ..config()
            };
            assert!(config.check().is_err(), "{wrong:?}");
        }
        let slug = Config {
            workspace: "a/b".to_owned(),
            ..config()
        };
        assert!(slug.check().is_err());
    }

    #[test]
    fn an_unknown_field_is_refused() {
        let text = r#"{"robot":"/r","state":"/s","workspace":"w","codex":"/c","thread":"t","shell":"/bin/sh"}"#;
        assert!(serde_json::from_str::<Config>(text).is_err());
    }
}
