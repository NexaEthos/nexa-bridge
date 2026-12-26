//! The chats Codex lists of itself: `codex app-server`, one JSON-RPC message a line on its stdio.

use std::path::Path;
use std::process::Stdio;

use anyhow::{Context as _, Result, bail};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::io::{
    AsyncBufRead, AsyncBufReadExt as _, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _,
    BufReader,
};
use tokio::process::Command;

/// One chat of the person's Codex, as a list shows it: never what was said in it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Chat {
    /// The session id `codex queue --thread` takes; unlike a name it never changes.
    pub id: String,
    /// Its name, else the first line it opens with.
    pub title: String,
    /// The directory it works in, by its last name alone.
    pub folder: String,
    /// When it was last used, in seconds since the epoch.
    pub used_at: i64,
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value[key]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

fn chat(thread: &Value) -> Result<Chat> {
    let id = text(thread, "id").context("Codex listed a chat without its id")?;
    let title = text(thread, "name")
        .or_else(|| text(thread, "preview").and_then(|preview| preview.lines().next()))
        .unwrap_or("Untitled chat");
    let folder = text(thread, "cwd")
        .and_then(|cwd| Path::new(cwd).file_name())
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let used_at = thread["updatedAt"]
        .as_i64()
        .context("Codex listed a chat without its last use")?;
    Ok(Chat {
        id: id.to_owned(),
        title: title.to_owned(),
        folder,
        used_at,
    })
}

async fn say(codex: &mut (impl AsyncWrite + Unpin), message: &Value) -> Result<()> {
    codex.write_all(format!("{message}\n").as_bytes()).await?;
    codex.flush().await?;
    Ok(())
}

/// The answer to one request; what Codex says of its own accord meanwhile is passed over.
async fn answer(codex: &mut (impl AsyncBufRead + Unpin), id: u64) -> Result<Value> {
    let mut line = String::new();
    loop {
        line.clear();
        if codex.read_line(&mut line).await? == 0 {
            bail!("Codex ended before it listed its chats");
        }
        let mut said: Value =
            serde_json::from_str(&line).context("Codex answered something that is not JSON")?;
        if said["id"] != id || said.get("method").is_some() {
            continue;
        }
        if let Some(refusal) = said.get("error") {
            bail!(
                "Codex did not list its chats: {}",
                text(refusal, "message").unwrap_or("it gave no reason")
            );
        }
        return Ok(said["result"].take());
    }
}

/// Greet Codex, then read its list to the last page, the chat used last first.
async fn ask(
    hears: &mut (impl AsyncWrite + Unpin),
    says: &mut (impl AsyncBufRead + Unpin),
) -> Result<Vec<Chat>> {
    let client = json!({"name": "nexa_bridge", "title": "Nexa Bridge", "version": env!("CARGO_PKG_VERSION")});
    let hello = json!({"id": 0, "method": "initialize", "params": {"clientInfo": client}});
    say(hears, &hello).await?;
    answer(says, 0).await?;
    say(hears, &json!({"method": "initialized"})).await?;
    let mut chats = Vec::new();
    let mut cursor = Value::Null;
    for id in 1_u64.. {
        let params = json!({"sortKey": "updated_at", "cursor": cursor});
        say(
            hears,
            &json!({"id": id, "method": "thread/list", "params": params}),
        )
        .await?;
        let mut page = answer(says, id).await?;
        let threads = page["data"]
            .as_array()
            .context("Codex answered without a list of chats")?;
        for thread in threads {
            chats.push(chat(thread)?);
        }
        cursor = page["nextCursor"].take();
        if cursor.is_null() {
            break;
        }
    }
    Ok(chats)
}

/// Ask the person's own Codex for the chats it would show, archived ones left out.
/// # Errors
/// Codex does not start, ends early, or refuses; the message carries its own first words when it had any.
pub async fn list(codex: &Path) -> Result<Vec<Chat>> {
    let mut child = Command::new(codex)
        .arg("app-server")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .with_context(|| format!("Codex could not start from {}", codex.display()))?;
    let mut hears = child.stdin.take().context("Codex took no input")?;
    let mut says = BufReader::new(child.stdout.take().context("Codex gave no output")?);
    let mut complains = child.stderr.take().context("Codex gave no errors")?;
    // Read as it comes, so that a talkative Codex never waits on a full pipe.
    let said = tokio::spawn(async move {
        let mut said = Vec::new();
        complains.read_to_end(&mut said).await.map(|_| said)
    });
    let asked = ask(&mut hears, &mut says).await;
    drop(hears);
    child.kill().await?;
    let Err(error) = asked else { return asked };
    let said = said.await??;
    let said = String::from_utf8_lossy(&said);
    match said.lines().find(|line| !line.trim().is_empty()) {
        Some(first) => bail!("{error}. Codex said: {}", first.trim()),
        None => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::{Chat, ask};
    use serde_json::{Value, json};
    use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};

    /// Codex's side of the talk: one line back for each line that asks something.
    async fn codex(answers: Vec<Value>) -> (anyhow::Result<Vec<Chat>>, Vec<Value>) {
        let (ours, theirs) = tokio::io::duplex(4096);
        let (says, mut hears) = tokio::io::split(ours);
        let (from_us, mut to_us) = tokio::io::split(theirs);
        let played = tokio::spawn(async move {
            let mut asked = Vec::new();
            let mut answers = answers.into_iter();
            let mut lines = BufReader::new(from_us).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let message: Value = serde_json::from_str(&line).unwrap_or_default();
                let is_request = message.get("id").is_some();
                asked.push(message);
                if !is_request {
                    continue;
                }
                let Some(answer) = answers.next() else { break };
                let lines = format!("{{\"method\":\"remoteControl/status/changed\"}}\n{answer}\n");
                if to_us.write_all(lines.as_bytes()).await.is_err() {
                    break;
                }
            }
            asked
        });
        let mut says = BufReader::new(says);
        let chats = ask(&mut hears, &mut says).await;
        drop((hears, says));
        (chats, played.await.unwrap_or_default())
    }

    fn thread(id: &str, name: Option<&str>, preview: &str, cwd: &str) -> Value {
        json!({"id": id, "name": name, "preview": preview, "cwd": cwd, "updatedAt": 5})
    }

    #[tokio::test]
    async fn every_page_is_read_and_a_chat_has_a_title_a_folder_and_its_last_use()
    -> anyhow::Result<()> {
        let (chats, asked) = codex(vec![
            json!({"id": 0, "result": {}}),
            json!({"id": 1, "result": {"nextCursor": "more", "data": [
                thread("a", Some("The orders"), "hello", "/work/shop"),
                thread("b", None, "Look after the shop\nand more", "/"),
            ]}}),
            json!({"id": 2, "result": {"nextCursor": null, "data": [thread("c", Some(" "), "", "/work/mill")]}}),
        ])
        .await;
        let told: Vec<_> = chats?
            .into_iter()
            .map(|chat| (chat.id, chat.title, chat.folder, chat.used_at))
            .collect();
        let expected = [
            ("a", "The orders", "shop"),
            ("b", "Look after the shop", ""),
            ("c", "Untitled chat", "mill"),
        ]
        .map(|(id, title, folder)| (id.to_owned(), title.to_owned(), folder.to_owned(), 5));
        assert_eq!(told, expected);
        let methods: Vec<_> = asked
            .iter()
            .map(|message| message["method"].as_str())
            .collect();
        let expected = ["initialize", "initialized", "thread/list", "thread/list"];
        assert_eq!(methods, expected.map(Some));
        assert_eq!(asked[3]["params"]["cursor"], "more");
        Ok(())
    }

    #[tokio::test]
    async fn a_refusal_and_an_early_end_say_so() {
        let refusal = json!({"id": 1, "error": {"code": -32601, "message": "unknown method"}});
        let (refused, _) = codex(vec![json!({"id": 0, "result": {}}), refusal]).await;
        assert_eq!(
            refused.map_err(|error| error.to_string()),
            Err("Codex did not list its chats: unknown method".to_owned())
        );
        let (ended, _) = codex(vec![json!({"id": 0, "result": {}})]).await;
        assert_eq!(
            ended.map_err(|error| error.to_string()),
            Err("Codex ended before it listed its chats".to_owned())
        );
    }
}
