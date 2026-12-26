//! A wake as the workspace hands it: an id and two integers, read strictly; and the one text sent to Codex.

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const WAKE_ID_LEN: usize = 36;

/// One wake: which room and which message, never content.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Wake {
    /// The workspace's id of the wake.
    pub wake_id: String,
    /// The discussion the message is in.
    pub discussion_id: u64,
    /// The message that woke the link.
    pub message_id: u64,
}

/// What Agora says of the link, told as one JSON word a line each time it changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Agora {
    /// The person turned the link on there: a message can wake it.
    On,
    /// The link is off there: Agora answers, and hands nothing.
    Off,
    /// Agora gives no usable answer; the link asks again by itself.
    NoAnswer,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    wakes: Vec<Wake>,
    enabled: bool,
}

/// What the wakes door answered: the wakes, and whether the person has the link on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wakes {
    /// The wakes to take, in the workspace's order.
    pub wakes: Vec<Wake>,
    /// The link's switch in Agora: [`Agora::On`] or [`Agora::Off`].
    pub agora: Agora,
}

/// Read the wakes door's answer; a wake whose id is not the workspace's is refused.
/// # Errors
/// The answer is not the expected JSON or a wake id is out of shape.
pub fn parse(answer: &Value) -> Result<Wakes> {
    let read: Answer =
        serde_json::from_value(answer.clone()).context("The wakes door answered no wakes")?;
    for wake in &read.wakes {
        ensure!(
            wake.wake_id.len() == WAKE_ID_LEN
                && wake
                    .wake_id
                    .chars()
                    .all(|c| c.is_ascii_hexdigit() || c == '-'),
            "A wake id is the workspace's 36-character id"
        );
    }
    Ok(Wakes {
        wakes: read.wakes,
        agora: if read.enabled { Agora::On } else { Agora::Off },
    })
}

/// The one text a wake queues to Codex: fixed, filled only with the two integers.
#[must_use]
pub fn message(wake: &Wake) -> String {
    format!(
        "New message in Agora: discussion {}, message {}. Read it with your Nexa tools and answer if it concerns you.",
        wake.discussion_id, wake.message_id
    )
}

/// What Codex's door answered, as the outcome door takes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Codex took the message into the thread's queue.
    Queued,
    /// Codex's CLI refused or could not run; the words say what it answered.
    Failed(String),
}

impl Outcome {
    /// The outcome door's body.
    #[must_use]
    pub fn body(&self) -> Value {
        match self {
            Self::Queued => json!({"outcome": "queued"}),
            Self::Failed(detail) => json!({"outcome": "failed", "detail": detail}),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Agora, Outcome, Wake, message, parse};
    use serde_json::json;

    const ID: &str = "8f0c2a7e-55f1-4d0e-9b77-2b3c4d5e6f70";

    #[test]
    fn a_wake_is_an_id_and_two_integers() {
        let read = parse(
            &json!({"wakes": [{"wake_id": ID, "discussion_id": 172, "message_id": 172_534}], "enabled": true}),
        );
        let wakes = read.map(|w| w.wakes).unwrap_or_default();
        assert_eq!(
            wakes,
            vec![Wake {
                wake_id: ID.to_owned(),
                discussion_id: 172,
                message_id: 172_534
            }]
        );
        for wrong in [
            json!({"wakes": [{"wake_id": ID, "discussion_id": "172", "message_id": 1}], "enabled": true}),
            json!({"wakes": [{"wake_id": ID, "discussion_id": -1, "message_id": 1}], "enabled": true}),
            json!({"wakes": [{"wake_id": "../x", "discussion_id": 1, "message_id": 1}], "enabled": true}),
            json!({"wakes": [{"wake_id": ID, "discussion_id": 1, "message_id": 1, "content": "hi"}], "enabled": true}),
            json!({"wakes": []}),
        ] {
            assert!(parse(&wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_switch_in_agora_is_read_with_the_wakes() {
        for (enabled, agora) in [(true, Agora::On), (false, Agora::Off)] {
            let read = parse(&json!({"wakes": [], "enabled": enabled}));
            assert_eq!(read.map(|w| w.agora).ok(), Some(agora));
        }
    }

    #[test]
    fn the_text_is_fixed_and_carries_only_the_two_integers() {
        let wake = Wake {
            wake_id: ID.to_owned(),
            discussion_id: 172,
            message_id: 172_534,
        };
        assert_eq!(
            message(&wake),
            "New message in Agora: discussion 172, message 172534. Read it with your Nexa tools and answer if it concerns you."
        );
    }

    #[test]
    fn an_outcome_is_queued_or_failed_with_words() {
        assert_eq!(Outcome::Queued.body(), json!({"outcome": "queued"}));
        assert_eq!(
            Outcome::Failed("exit 1: no thread".to_owned()).body(),
            json!({"outcome": "failed", "detail": "exit 1: no thread"})
        );
    }
}
