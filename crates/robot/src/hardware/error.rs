//! Wiki: docs/wiki/robot.md

use serde_json::Value;

/// Hardware observation, transport or persistence failure.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// State persistence failed.
    #[error("Hardware state file could not be accessed: {0}")]
    Io(#[from] std::io::Error),
    /// The stored document or server response is malformed.
    #[error("Hardware state or response contains invalid JSON: {0}")]
    Json(#[from] serde_json::Error),
    /// The local board could not be observed.
    #[error(transparent)]
    Board(#[from] crate::board::BoardError),
    /// The local ROS source could not be observed.
    #[error(transparent)]
    Ros(#[from] crate::ros::RosError),
    /// Agora did not answer in time; a connection a firewall holds until a person allows it ends here too.
    #[error(
        "Agora did not answer in time. Check the connection, and whether a firewall on this computer is waiting for you to allow Nexa Bridge or nexa-robot, then try again. Nothing waiting to be sent is lost"
    )]
    TimedOut,
    /// Agora could not be reached, or broke off: the cause, without the URL.
    #[error(
        "Agora could not be reached: {0}. Check the connection and the Agora address, then try again. Nothing waiting to be sent is lost"
    )]
    Transport(String),
    /// What answered is not the answer of an Agora: the cause, without the URL.
    #[error(
        "The answer was not one Agora gives: {0}. Check the Agora address. Nothing waiting to be sent is lost"
    )]
    Unreadable(String),
    /// An invariant failed; the message describes recovery.
    #[error("{0}")]
    Contract(&'static str),
    /// The platform refused this operation.
    #[error("{}", refused(*.status, .refusal.as_ref()))]
    Http {
        /// HTTP status returned by the platform.
        status: u16,
        /// Documented refusal text, when available.
        refusal: Option<Refusal>,
    },
    /// The platform judged the event itself unacceptable; it is kept aside for diagnosis, never resent as is.
    #[error("{0}")]
    Rejected(&'static str),
    /// The same pending event must wait before retrying.
    #[error("Observation retained; retry after {0} seconds with the same state file")]
    RateLimited(u64),
}

impl From<reqwest::Error> for Error {
    fn from(error: reqwest::Error) -> Self {
        if error.is_timeout() {
            return Self::TimedOut;
        }
        let decoding = error.is_decode();
        let error = error.without_url();
        let mut cause: &dyn std::error::Error = &error;
        while let Some(source) = cause.source() {
            cause = source;
        }
        if decoding {
            Self::Unreadable(cause.to_string())
        } else {
            Self::Transport(cause.to_string())
        }
    }
}

/// The platform's refusal: its stable code, when it has one, and the sentence that names the way out.
#[derive(Debug, PartialEq, Eq)]
pub struct Refusal {
    /// Stable machine-readable refusal code.
    pub code: Option<String>,
    /// Human-readable recovery instruction.
    pub detail: String,
}

impl Refusal {
    /// Read only the platform's documented text or coded refusal shapes.
    pub fn parse(body: &[u8]) -> Option<Self> {
        let value: Value = serde_json::from_slice(body).ok()?;
        match value.get("detail")? {
            Value::String(detail) => Self::new(None, detail),
            Value::Object(inner) => {
                let detail = inner.get("detail")?.as_str()?;
                let code = inner.get("code").and_then(Value::as_str);
                Self::new(code, detail)
            }
            _ => None,
        }
    }

    fn new(code: Option<&str>, detail: &str) -> Option<Self> {
        let detail = printable(detail);
        if detail.is_empty() {
            return None;
        }
        let code = code.map(printable).filter(|code| !code.is_empty());
        Some(Self { code, detail })
    }
}

/// The platform's own sentence, which names the way out; what to check only when it gave none.
fn refused(status: u16, refusal: Option<&Refusal>) -> String {
    let Some(Refusal { code, detail }) = refusal else {
        return format!(
            "Agora answered HTTP {status} and gave no reason. Check the Agora address, and in Agora whether this link was approved or removed. Nothing waiting to be sent is lost"
        );
    };
    code.as_ref().map_or_else(
        || format!("{detail} (Agora, HTTP {status})"),
        |code| format!("{detail} (Agora, HTTP {status}, {code})"),
    )
}

/// Server text reaches an operator's terminal: control characters are dropped, never interpreted.
fn printable(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_two_refusal_shapes_are_read() {
        let coded = br#"{"detail":{"code":"workspace_unavailable","detail":"The workspace is suspended","extra":"x"}}"#;
        assert_eq!(
            Refusal::parse(coded),
            Some(Refusal {
                code: Some("workspace_unavailable".into()),
                detail: "The workspace is suspended".into(),
            })
        );
        assert_eq!(
            Refusal::parse(br#"{"detail":"Device credential is unknown or revoked"}"#),
            Some(Refusal {
                code: None,
                detail: "Device credential is unknown or revoked".into(),
            })
        );
        for body in [
            &b"<html>proxy error</html>"[..],
            br#"{"message":"elsewhere"}"#,
            br#"{"detail":[{"loc":["body"],"msg":"invalid"}]}"#,
            br#"{"detail":{"code":"no_sentence"}}"#,
            br#"{"detail":"   "}"#,
        ] {
            assert_eq!(Refusal::parse(body), None);
        }
    }

    #[test]
    fn control_characters_never_reach_the_terminal() {
        let body =
            b"{\"detail\":{\"code\":\"a\\u001b[2Jb\",\"detail\":\"line\\u0007 one\\nline two\"}}";
        let refusal = Refusal::parse(body).map(|r| (r.code, r.detail));
        assert_eq!(
            refusal,
            Some((Some("a[2Jb".into()), "line oneline two".into()))
        );
        let error = Error::Http {
            status: 409,
            refusal: Refusal::parse(
                br#"{"detail":{"code":"device_not_approved","detail":"Approve it first"}}"#,
            ),
        };
        assert_eq!(
            error.to_string(),
            "Approve it first (Agora, HTTP 409, device_not_approved)"
        );
        let expired = Error::Http {
            status: 410,
            refusal: Refusal::parse(br#"{"detail":"Pairing expired; start linking again"}"#),
        };
        assert_eq!(
            expired.to_string(),
            "Pairing expired; start linking again (Agora, HTTP 410)"
        );
        let bare = Error::Http {
            status: 502,
            refusal: None,
        };
        assert!(
            bare.to_string()
                .starts_with("Agora answered HTTP 502 and gave no reason.")
        );
    }

    /// What is said of an address of this computer, asked over HTTPS, when `takes` has its listener.
    async fn asked(
        within: std::time::Duration,
        takes: impl FnOnce(tokio::net::TcpListener),
    ) -> anyhow::Result<String> {
        let _installed = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let listens = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let address = listens.local_addr()?;
        takes(listens);
        let client = super::super::client::https_client(within)?;
        let asked = client.get(format!("https://{address}/a-path")).send().await;
        let Err(failed) = asked else {
            anyhow::bail!("nothing answers there");
        };
        let said = Error::from(failed).to_string();
        anyhow::ensure!(!said.contains("a-path"), "the URL is told: {said}");
        Ok(said)
    }

    #[tokio::test]
    async fn an_agora_that_does_not_answer_is_told_from_one_that_is_not_there() -> anyhow::Result<()>
    {
        let held = asked(std::time::Duration::from_millis(300), |listens| {
            tokio::spawn(async move {
                let connection = listens.accept().await;
                std::future::pending::<()>().await;
                drop(connection);
            });
        })
        .await?;
        assert!(held.starts_with("Agora did not answer in time."), "{held}");
        assert!(held.contains("allow Nexa Bridge or nexa-robot"), "{held}");
        // Windows asks a closed port again for two seconds before it says that it is refused.
        let gone = asked(std::time::Duration::from_secs(30), drop).await?;
        assert!(gone.starts_with("Agora could not be reached: "), "{gone}");
        assert!(gone.contains("refused"), "{gone}");
        Ok(())
    }
}
