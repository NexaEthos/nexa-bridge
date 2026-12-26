//! The loop: ask for wakes, take each one, queue it to Codex, report what Codex answered.

use std::collections::HashSet;
use std::time::Duration;

use anyhow::Result;
use serde_json::Value;

use crate::config::Config;
use crate::doors::{self, Door};
use crate::wake::{self, Agora, Wake};
use crate::{codex, wake::Outcome};

/// The workspace's longest long poll, in seconds.
const WAIT_SECONDS: u64 = 30;
/// The longest rest after a transport failure; each failure doubles the rest up to it.
const TRANSPORT_REST_MAX: Duration = Duration::from_mins(5);

/// The rest after `failures` transport failures in a row: 1, 2, 4… seconds, at most five minutes.
#[must_use]
pub fn transport_rest(failures: u32) -> Duration {
    let seconds = 1_u64.checked_shl(failures.min(16)).unwrap_or(u64::MAX);
    Duration::from_secs(seconds).min(TRANSPORT_REST_MAX)
}

/// What a refused poll means for the loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Refused {
    /// The workspace named how long to wait.
    Wait(Duration),
    /// The workspace is not able to answer now: the same as a transport failure.
    Unavailable,
    /// The link, its connection or its person is not accepted: only the person can change that.
    Ended,
}

fn refused(refusal: &Value) -> Refused {
    let refusal = &refusal["refused"];
    if let Some(seconds) = refusal["retry_after"].as_u64() {
        return Refused::Wait(Duration::from_secs(seconds));
    }
    if refusal["status"]
        .as_u64()
        .is_some_and(|status| status >= 500)
    {
        return Refused::Unavailable;
    }
    Refused::Ended
}

/// The refusal in the workspace's own words.
fn words(refusal: &Value) -> String {
    refusal["refused"]["detail"]
        .as_str()
        .map_or_else(|| refusal.to_string(), str::to_owned)
}

async fn handle(config: &Config, wake: &Wake) -> Result<()> {
    match doors::taken(config, &wake.wake_id).await? {
        Door::Answer(_) => {}
        Door::Refused(refusal) => {
            tracing::warn!(%refusal, wake = %wake.wake_id, "the workspace refused the wake's taking");
            return Ok(());
        }
    }
    let said: Outcome = codex::queue(config, wake).await;
    tracing::info!(
        wake = %wake.wake_id,
        discussion = wake.discussion_id,
        message = wake.message_id,
        outcome = ?said,
        "wake queued to Codex"
    );
    if let Door::Refused(refusal) = doors::outcome(config, &wake.wake_id, &said.body()).await? {
        tracing::warn!(%refusal, wake = %wake.wake_id, "the workspace refused the wake's outcome");
    }
    Ok(())
}

/// What Agora says of the link, told once each time it changes.
struct Said<T> {
    now: Option<Agora>,
    tell: T,
}

impl<T: FnMut(Agora)> Said<T> {
    fn hear(&mut self, agora: Agora) {
        if self.now.replace(agora) != Some(agora) {
            (self.tell)(agora);
        }
    }

    /// The first ask, and the first after a silence, wait for nothing: what Agora says is known at once.
    const fn wait(&self) -> u64 {
        match self.now {
            Some(Agora::On | Agora::Off) => WAIT_SECONDS,
            Some(Agora::NoAnswer) | None => 0,
        }
    }
}

/// One long poll after another, each wake handled once, until the workspace refuses the link: its words are returned.
/// `tell` hears what Agora says of the link, each time it changes.
pub async fn run(config: &Config, tell: impl FnMut(Agora) + Send) -> String {
    let mut handled: HashSet<String> = HashSet::new();
    let mut failures = 0_u32;
    let mut said = Said { now: None, tell };
    loop {
        match doors::wakes(config, said.wait()).await {
            Ok(Door::Answer(answer)) => match wake::parse(&answer) {
                Ok(read) => {
                    failures = 0;
                    said.hear(read.agora);
                    for wake in read.wakes {
                        if handled.contains(&wake.wake_id) {
                            continue;
                        }
                        match handle(config, &wake).await {
                            Ok(()) => {
                                handled.insert(wake.wake_id);
                            }
                            Err(error) => {
                                tracing::warn!(%error, wake = %wake.wake_id, "the wake waits for the next ask");
                            }
                        }
                    }
                }
                Err(error) => {
                    failures += 1;
                    said.hear(Agora::NoAnswer);
                    tracing::warn!(%error, "the wakes door answered out of shape");
                    tokio::time::sleep(transport_rest(failures)).await;
                }
            },
            Ok(Door::Refused(refusal)) => match refused(&refusal) {
                Refused::Ended => return words(&refusal),
                Refused::Wait(rest) => tokio::time::sleep(rest).await,
                Refused::Unavailable => {
                    failures += 1;
                    said.hear(Agora::NoAnswer);
                    tracing::warn!(%refusal, "the workspace cannot answer now; the link rests, then asks again");
                    tokio::time::sleep(transport_rest(failures)).await;
                }
            },
            Err(error) => {
                failures += 1;
                said.hear(Agora::NoAnswer);
                tracing::warn!(%error, "the wakes door failed; the link rests, then asks again");
                tokio::time::sleep(transport_rest(failures)).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Agora, Refused, Said, refused, transport_rest, words};
    use serde_json::json;
    use std::time::Duration;

    #[test]
    fn only_a_refusal_the_person_can_change_ends_the_link() {
        let inactive = json!({"refused": {"status": 409, "code": "connection_inactive", "detail": "Connect it again"}});
        assert_eq!(refused(&inactive), Refused::Ended);
        assert_eq!(words(&inactive), "Connect it again");
        assert_eq!(
            refused(&json!({"refused": {"status": 401}})),
            Refused::Ended
        );
        assert_eq!(
            refused(&json!({"refused": {"status": 429, "retry_after": 12}})),
            Refused::Wait(Duration::from_secs(12))
        );
        assert_eq!(
            refused(&json!({"refused": {"status": 503}})),
            Refused::Unavailable
        );
    }

    #[test]
    fn what_agora_says_is_told_once_and_asked_without_waiting_until_it_is_known() {
        let mut told = Vec::new();
        let mut said = Said {
            now: None,
            tell: |agora| told.push(agora),
        };
        let mut waits = vec![said.wait()];
        for agora in [
            Agora::Off,
            Agora::Off,
            Agora::On,
            Agora::NoAnswer,
            Agora::NoAnswer,
            Agora::On,
        ] {
            said.hear(agora);
            waits.push(said.wait());
        }
        assert_eq!(
            told,
            [Agora::Off, Agora::On, Agora::NoAnswer, Agora::On],
            "each change once"
        );
        assert_eq!(waits, [0, 30, 30, 30, 0, 0, 30]);
    }

    #[test]
    fn a_failing_door_is_asked_again_ever_more_slowly_up_to_five_minutes() {
        assert_eq!(transport_rest(0), Duration::from_secs(1));
        assert_eq!(transport_rest(3), Duration::from_secs(8));
        assert_eq!(transport_rest(40), Duration::from_mins(5));
    }
}
