//! An assistant link's wakes through the workspace's doors. Wiki: docs/wiki/robot.md#wakes

use std::time::Duration;

use reqwest::Response;
use serde_json::Value;

use super::client::{endpoint, failure, https_client};
use super::commands::WAIT_MAX_SECONDS;
use super::{Error, Session};

/// How long past its wait the poll's answer may take to arrive.
const ANSWER_MARGIN: Duration = Duration::from_secs(15);
const WAKE_ID_LEN: usize = 36;

fn wake_suffix(wake_id: &str, door: &str) -> Result<String, Error> {
    let valid =
        wake_id.len() == WAKE_ID_LEN && wake_id.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    if !valid {
        return Err(Error::Contract(
            "A wake id is the 36-character id the workspace gave the wake",
        ));
    }
    Ok(format!("/device/wakes/{wake_id}{door}"))
}

fn outcome(body: &Value) -> Result<&Value, Error> {
    if body.is_object() {
        Ok(body)
    } else {
        Err(Error::Contract("An outcome is one JSON object"))
    }
}

async fn answer(response: Response) -> Result<Value, Error> {
    if !response.status().is_success() {
        return Err(failure(response).await);
    }
    Ok(response.json().await?)
}

impl Session {
    /// Wait up to `wait` seconds for the link's wakes: two integers each, never content.
    /// # Errors
    /// Refuses a wait beyond the workspace's; reports transport failures and refusals.
    pub async fn poll_wakes(&self, wait: u64) -> Result<Value, Error> {
        if wait > WAIT_MAX_SECONDS {
            return Err(Error::Contract(
                "The workspace holds a long poll for at most 30 seconds",
            ));
        }
        let mut url = endpoint(self, "/device/wakes")?;
        url.set_query(Some(&format!("wait_s={wait}")));
        let response = https_client(Duration::from_secs(wait) + ANSWER_MARGIN)?
            .get(url)
            .bearer_auth(&self.token)
            .send()
            .await?;
        answer(response).await
    }

    /// Tell the workspace the link took the wake.
    /// # Errors
    /// Rejects a malformed id; reports transport failures and refusals.
    pub async fn take_wake(&self, wake_id: &str) -> Result<Value, Error> {
        let url = endpoint(self, &wake_suffix(wake_id, "/taken")?)?;
        let response = https_client(ANSWER_MARGIN)?
            .post(url)
            .bearer_auth(&self.token)
            .send()
            .await?;
        answer(response).await
    }

    /// Send what the assistant's own door answered, as the link wrote it.
    /// # Errors
    /// Rejects a malformed id or body; reports transport failures and refusals.
    pub async fn report_wake(&self, wake_id: &str, body: &Value) -> Result<Value, Error> {
        let url = endpoint(self, &wake_suffix(wake_id, "/outcome")?)?;
        let response = https_client(ANSWER_MARGIN)?
            .post(url)
            .bearer_auth(&self.token)
            .json(outcome(body)?)
            .send()
            .await?;
        answer(response).await
    }
}

#[cfg(test)]
mod tests {
    use super::{outcome, wake_suffix};
    use serde_json::json;

    #[test]
    fn a_wake_id_is_the_workspaces_uuid_and_nothing_else() {
        let id = "01a2708f-d02c-7140-bf9f-df9645dae740";
        assert_eq!(
            wake_suffix(id, "/taken").ok().as_deref(),
            Some("/device/wakes/01a2708f-d02c-7140-bf9f-df9645dae740/taken")
        );
        for bad in [
            "",
            "../device",
            "01a2708f?wait_s=1",
            "01a2708f-d02c-7140-bf9f-df9645dae74/",
        ] {
            assert!(wake_suffix(bad, "").is_err(), "{bad}");
        }
    }

    #[test]
    fn an_outcome_is_one_object() {
        assert!(outcome(&json!({"outcome": "queued"})).is_ok());
        assert!(outcome(&json!(["queued"])).is_err());
        assert!(outcome(&json!("queued")).is_err());
    }
}
