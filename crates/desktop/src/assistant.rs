//! The assistant link on this Mac: its pairing, its settings and its process. Wiki: docs/wiki/assistant-link.md#desktop

use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, ensure};
use nexa_assistant_link::wake::Agora;
use nexa_assistant_link::{ENDED_EXIT_STATUS, chats, config, declaration};
use nexa_robot::hardware::{self, DeclaredClass, Device, Pairing, Source};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter as _, Manager as _, State};
use tauri_plugin_opener::OpenerExt as _;
use tauri_plugin_shell::ShellExt as _;
use tauri_plugin_shell::process::{CommandChild, CommandEvent};

use crate::supervisor::{BACKOFF, HEALTHY_RUN, last_line, terminate};
use crate::{DesktopContext, err};

const LINK: &str = "nexa-assistant-link";
const DOORS: &str = "nexa-robot";
const RECORD: &str = "assistant.json";
const STATE: &str = "link.json";
const DECLARATION: &str = "declaration.json";
const CONFIG: &str = "config.json";
const CODE_ENDED: &str = "This code can no longer be approved: it expired, or was refused in Agora. Ask for a new code: your chat and the addresses stay as they are";

/// The link's lock and its one process; `generation` tells a watcher that its process was replaced.
#[derive(Default)]
pub struct Assistant {
    operations: tokio::sync::Mutex<()>,
    process: Mutex<Process>,
    listing: tokio::sync::watch::Sender<()>,
}

#[derive(Default)]
struct Process {
    generation: u64,
    child: Option<CommandChild>,
    /// What Agora last said to this process of the link; nothing until it says it.
    agora: Option<Agora>,
    detail: Option<String>,
}

/// What the person chose, and how far the pairing went; never the credential, which stays in the link's state file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Record {
    approval_origin: String,
    codex: PathBuf,
    chat: String,
    chat_title: Option<String>,
    code: Option<String>,
    verification_uri: Option<String>,
    expires_at: Option<u64>,
    workspace: Option<String>,
    on: bool,
}

#[derive(Serialize)]
pub struct View {
    paired: bool,
    codex: String,
    chat: String,
    chat_title: Option<String>,
    pairing_code: Option<String>,
    expires_at: Option<u64>,
    workspace: Option<String>,
    on: bool,
    up: bool,
    agora: Option<Agora>,
    detail: Option<String>,
}

#[derive(Deserialize)]
pub struct Begin {
    api_origin: String,
    approval_origin: String,
    label: String,
    choice: Choice,
}

/// The program and the chat, as the panel gives them: the chat by its id, its title only to show it again.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Choice {
    codex: PathBuf,
    chat: String,
    chat_title: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Check,
    OpenApproval,
    NewCode,
    TurnOn,
    TurnOff,
    Manage,
    Forget,
}

fn home(context: &DesktopContext) -> PathBuf {
    context.dir.join("assistant")
}

/// Where Codex's own installers put its command line, and where the `ChatGPT` app carries it.
fn usual_places(home: &Path) -> [PathBuf; 5] {
    let within = "Applications/ChatGPT.app/Contents/Resources/codex-cli/bin/codex";
    [
        home.join(".local/bin/codex"),
        "/opt/homebrew/bin/codex".into(),
        "/usr/local/bin/codex".into(),
        Path::new("/").join(within),
        home.join(within),
    ]
}

/// The first of the usual places that holds a program.
fn usual_codex() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    usual_places(&home).into_iter().find(|path| path.is_file())
}

fn load(dir: &Path) -> Result<Option<Record>> {
    match std::fs::read(dir.join(RECORD)) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .context("assistant.json is invalid; remove the link here and pair it again"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).context("Cannot read the assistant link's settings"),
    }
}

/// Owner-only and synced before the rename, as every other setting of this app.
fn write(dir: &Path, name: &str, value: &impl Serialize) -> Result<()> {
    use std::io::Write as _;

    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .context("Cannot create the assistant link's directory")?;
    let pending = dir.join(format!("{name}.pending"));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&pending)
        .context("Cannot write the assistant link's settings")?;
    file.write_all(&serde_json::to_vec_pretty(value)?)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&pending, dir.join(name))
        .context("Cannot commit the assistant link's settings")?;
    std::fs::File::open(dir)?.sync_all()?;
    Ok(())
}

fn remove(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error).with_context(|| format!("Cannot remove {}", path.display())),
    }
}

fn check_codex(codex: &Path) -> Result<()> {
    config::check_program(codex, "Codex's command line")?;
    ensure!(
        codex.is_file(),
        "There is no program at {}; enter where Codex's command line is",
        codex.display()
    );
    Ok(())
}

fn check_choice(codex: &Path, chat: &str) -> Result<()> {
    check_codex(codex)?;
    config::check_thread(chat)
}

impl Assistant {
    fn process(&self) -> Result<std::sync::MutexGuard<'_, Process>> {
        self.process.lock().map_err(|_| {
            anyhow::anyhow!("The assistant link's state is unavailable; restart the app")
        })
    }

    fn current(&self, generation: u64) -> bool {
        self.process()
            .is_ok_and(|process| process.generation == generation)
    }

    fn view(&self, record: Option<Record>) -> Result<View> {
        let process = self.process()?;
        let (up, agora, detail) = (
            process.child.is_some(),
            process.agora,
            process.detail.clone(),
        );
        drop(process);
        Ok(match record {
            Some(record) => View {
                paired: true,
                codex: record.codex.display().to_string(),
                chat: record.chat,
                chat_title: record.chat_title,
                pairing_code: record.code,
                expires_at: record.expires_at,
                workspace: record.workspace,
                on: record.on,
                up,
                agora,
                detail,
            },
            None => View {
                paired: false,
                codex: usual_codex().map_or_else(String::new, |path| path.display().to_string()),
                chat: String::new(),
                chat_title: None,
                pairing_code: None,
                expires_at: None,
                workspace: None,
                on: false,
                up,
                agora,
                detail,
            },
        })
    }

    /// Stop the link's process; its watcher sees another generation and leaves.
    fn halt(&self) -> Result<()> {
        let mut process = self.process()?;
        process.generation += 1;
        process.agora = None;
        process.detail = None;
        let child = process.child.take();
        drop(process);
        if let Some(error) = child.and_then(|child| terminate(LINK, child)) {
            anyhow::bail!(error);
        }
        Ok(())
    }

    fn note(&self, generation: u64, detail: String) {
        if let Ok(mut process) = self.process()
            && process.generation == generation
        {
            process.child = None;
            process.agora = None;
            process.detail = Some(detail);
        }
    }

    fn hear(&self, generation: u64, agora: Agora) {
        if let Ok(mut process) = self.process()
            && process.generation == generation
        {
            process.agora = Some(agora);
        }
    }
}

fn publish(app: &AppHandle) {
    if let Err(error) = app.emit("assistant", ()) {
        tracing::warn!(%error, "could not publish the assistant link's state");
    }
}

/// Write the link's configuration and start its process with a watcher.
fn start(app: &AppHandle, record: &Record) -> Result<()> {
    let context = app.state::<DesktopContext>();
    let dir = home(&context);
    let workspace = record
        .workspace
        .clone()
        .context("Check the browser approval before turning the link on")?;
    check_choice(&record.codex, &record.chat)?;
    let doors = std::env::current_exe()?
        .parent()
        .context("This app has no directory of its own")?
        .join(DOORS);
    let config = config::Config {
        robot: doors,
        state: dir.join(STATE),
        workspace,
        codex: record.codex.clone(),
        thread: record.chat.clone(),
    };
    config.check()?;
    write(&dir, CONFIG, &config)?;
    let link = app.state::<Assistant>();
    link.halt()?;
    let generation = link.process()?.generation;
    let app = app.clone();
    tauri::async_runtime::spawn(async move { watch(&app, generation).await });
    Ok(())
}

fn spawn(
    app: &AppHandle,
    generation: u64,
) -> Result<Option<tauri::async_runtime::Receiver<CommandEvent>>> {
    let dir = home(&app.state::<DesktopContext>());
    let link = app.state::<Assistant>();
    let mut process = link.process()?;
    if process.generation != generation {
        return Ok(None);
    }
    let (events, child) = app
        .shell()
        .sidecar(LINK)?
        .args(["run", &dir.join(CONFIG).display().to_string()])
        .env("ASSISTANT_LINK_SUPERVISOR_PIPE", "true")
        .env("NO_COLOR", "1")
        .current_dir(dir)
        .spawn()?;
    process.child = Some(child);
    process.detail = None;
    drop(process);
    Ok(Some(events))
}

/// Keep the link's process alive until it is stopped, or until Agora refuses the link for good.
async fn watch(app: &AppHandle, generation: u64) {
    let link = app.state::<Assistant>();
    let mut attempt = 0_usize;
    while link.current(generation) {
        let started = Instant::now();
        let mut said: Option<String> = None;
        let mut code = None;
        match spawn(app, generation) {
            Ok(Some(mut events)) => {
                publish(app);
                while let Some(event) = events.recv().await {
                    match event {
                        CommandEvent::Stdout(bytes) => match serde_json::from_slice(&bytes) {
                            Ok(agora) => {
                                link.hear(generation, agora);
                                publish(app);
                            }
                            Err(error) => tracing::warn!(%error, "the link said no word known"),
                        },
                        CommandEvent::Stderr(bytes) => said = last_line(&bytes).or(said),
                        CommandEvent::Error(error) => said = Some(error),
                        CommandEvent::Terminated(end) => {
                            code = end.code;
                            break;
                        }
                        _ => {}
                    }
                }
            }
            Ok(None) => return,
            Err(error) => said = Some(format!("The assistant link could not start: {error}")),
        }
        if !link.current(generation) {
            return;
        }
        let detail = said.unwrap_or_else(|| "The assistant link stopped".to_owned());
        link.note(generation, detail);
        if code == Some(i32::from(ENDED_EXIT_STATUS)) {
            turn_off_after_refusal(app, generation).await;
            publish(app);
            return;
        }
        publish(app);
        if started.elapsed() >= HEALTHY_RUN {
            attempt = 0;
        }
        tokio::time::sleep(Duration::from_secs(BACKOFF[attempt.min(BACKOFF.len() - 1)])).await;
        attempt = attempt.saturating_add(1);
    }
}

/// A refusal waits for the person: the link stays off, its reason in sight, until they turn it on again.
async fn turn_off_after_refusal(app: &AppHandle, generation: u64) {
    let link = app.state::<Assistant>();
    let _operation = link.operations.lock().await;
    if !link.current(generation) {
        return;
    }
    let dir = home(&app.state::<DesktopContext>());
    let saved = load(&dir).and_then(|record| {
        record.map_or(Ok(()), |record| {
            write(
                &dir,
                RECORD,
                &Record {
                    on: false,
                    ..record
                },
            )
        })
    });
    if let Err(error) = saved {
        tracing::error!(%error, "the refused assistant link could not be recorded as off");
    }
}

/// Start the link the person left on, when the app opens.
pub fn resume(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let link = app.state::<Assistant>();
        let _operation = link.operations.lock().await;
        let result = load(&home(&app.state::<DesktopContext>())).and_then(|record| {
            record
                .filter(|record| record.on)
                .map_or(Ok(()), |record| start(&app, &record))
        });
        if let Err(error) = result {
            tracing::error!(%error, "the assistant link did not start");
            if let Ok(mut process) = link.process() {
                process.detail = Some(error.to_string());
            }
        }
    });
}

pub fn shutdown(app: &AppHandle) {
    if let Some(link) = app.try_state::<Assistant>()
        && let Err(error) = link.halt()
    {
        tracing::error!(%error, "the assistant link did not stop");
    }
}

#[tauri::command]
pub async fn assistant_state(
    context: State<'_, DesktopContext>,
    link: State<'_, Assistant>,
) -> Result<View, String> {
    let _operation = link.operations.lock().await;
    load(&home(&context))
        .and_then(|record| link.view(record))
        .map_err(err)
}

/// Codex's own list of its chats, for the person to choose one; asked again, the list still on its way is dropped.
#[tauri::command]
pub async fn assistant_chats(
    link: State<'_, Assistant>,
    codex: PathBuf,
) -> Result<Vec<chats::Chat>, String> {
    check_codex(&codex).map_err(err)?;
    link.listing.send_replace(());
    let mut asked_again = link.listing.subscribe();
    tokio::select! {
        listed = chats::list(&codex) => listed.map_err(err),
        _ = asked_again.changed() => Err("The list was asked for again".to_owned()),
    }
}

#[tauri::command]
pub async fn assistant_begin(
    context: State<'_, DesktopContext>,
    link: State<'_, Assistant>,
    request: Begin,
) -> Result<View, String> {
    let _operation = link.operations.lock().await;
    begin(&context, request)
        .await
        .and_then(|record| link.view(Some(record)))
        .map_err(err)
}

async fn begin(context: &DesktopContext, request: Begin) -> Result<Record> {
    let dir = home(context);
    ensure!(
        load(&dir)?.is_none(),
        "This Mac already has an assistant link; remove it before pairing another"
    );
    let api = nexa_link::agora::origin(&request.api_origin)?;
    let approval = if request.approval_origin.trim().is_empty() {
        api.clone()
    } else {
        nexa_link::agora::origin(&request.approval_origin)?
    };
    check_choice(&request.choice.codex, &request.choice.chat)?;
    let state = dir.join(STATE);
    // Without its record a state file is what an interrupted pairing left: no approval ever used it.
    remove(&state)?;
    write(&dir, DECLARATION, &declaration())?;
    let source = Source::Declared {
        declaration: dir.join(DECLARATION),
        class: DeclaredClass::Gateway,
    };
    let pairing = match hardware::pair(&state, &api, &approval, source, request.label.trim()).await
    {
        Ok(pairing) => pairing,
        Err(error) => {
            remove(&state)?;
            return Err(error.into());
        }
    };
    await_approval(context, approval, request.choice, &pairing)
}

/// Keep the code Agora gave and open its page in the browser.
fn await_approval(
    context: &DesktopContext,
    approval: String,
    choice: Choice,
    pairing: &Pairing,
) -> Result<Record> {
    pairing.approval_uri(&approval)?;
    let record = pending(approval, choice, pairing, now()?);
    write(&home(context), RECORD, &record)?;
    context
        .app
        .opener()
        .open_url(&pairing.verification_uri, None::<&str>)?;
    Ok(record)
}

/// What became of the code the person was asked to approve.
#[derive(Debug, PartialEq, Eq)]
enum Approval {
    Given { workspace: String },
    Awaited,
    Ended,
}

/// Agora forgets a code that expired (410) or was refused there (401): only another code can be approved.
fn approval(answer: Result<Device, hardware::Error>) -> Result<Approval> {
    match answer {
        Ok(device) if device.status == "active" => Ok(Approval::Given {
            workspace: device
                .tenant_slug
                .context("The approved link names no workspace")?,
        }),
        Ok(_) => Ok(Approval::Awaited),
        Err(hardware::Error::Http {
            status: 401 | 410, ..
        }) => Ok(Approval::Ended),
        Err(error) => Err(error.into()),
    }
}

/// The link is approved: it is on, and its process starts.
fn approved(context: &DesktopContext, record: Record, workspace: String) -> Result<Record> {
    let record = Record {
        code: None,
        verification_uri: None,
        expires_at: None,
        workspace: Some(workspace),
        on: true,
        ..record
    };
    write(&home(context), RECORD, &record)?;
    start(&context.app, &record)?;
    Ok(record)
}

/// Another code for the same Agora, name and chat; an approval given meanwhile is taken instead.
async fn new_code(context: &DesktopContext, record: Record) -> Result<Record> {
    ensure!(record.workspace.is_none(), "This link is already approved");
    let dir = home(context);
    let state = dir.join(STATE);
    if let Approval::Given { workspace } = approval(hardware::device(&state).await)? {
        return approved(context, record, workspace);
    }
    write(&dir, DECLARATION, &declaration())?;
    let pairing = hardware::pair_again(&state, &record.approval_origin).await?;
    let choice = Choice {
        codex: record.codex,
        chat: record.chat,
        chat_title: record.chat_title,
    };
    await_approval(context, record.approval_origin, choice, &pairing)
}

fn pending(approval: String, choice: Choice, pairing: &Pairing, now: u64) -> Record {
    Record {
        approval_origin: approval,
        codex: choice.codex,
        chat: choice.chat,
        chat_title: choice.chat_title,
        code: Some(pairing.code.clone()),
        verification_uri: Some(pairing.verification_uri.clone()),
        expires_at: Some(now.saturating_add(pairing.expires_in)),
        workspace: None,
        on: false,
    }
}

fn now() -> Result<u64> {
    Ok(std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .context("Correct the system clock before pairing")?
        .as_secs())
}

#[tauri::command]
pub async fn assistant_action(
    context: State<'_, DesktopContext>,
    link: State<'_, Assistant>,
    action: Action,
) -> Result<View, String> {
    let _operation = link.operations.lock().await;
    perform(&context, &link, action)
        .await
        .and_then(|record| link.view(record))
        .map_err(err)
}

/// Point the link at another chat, or at Codex's new place; a running link starts again with it.
#[tauri::command]
pub async fn assistant_choose(
    context: State<'_, DesktopContext>,
    link: State<'_, Assistant>,
    choice: Choice,
) -> Result<View, String> {
    let _operation = link.operations.lock().await;
    choose(&context, choice)
        .and_then(|record| link.view(Some(record)))
        .map_err(err)
}

fn choose(context: &DesktopContext, choice: Choice) -> Result<Record> {
    let dir = home(context);
    let previous = load(&dir)?.context("Pair the assistant link first")?;
    check_choice(&choice.codex, &choice.chat)?;
    let record = Record {
        codex: choice.codex,
        chat: choice.chat,
        chat_title: choice.chat_title,
        ..previous
    };
    write(&dir, RECORD, &record)?;
    if record.on {
        start(&context.app, &record)?;
    }
    Ok(record)
}

async fn perform(
    context: &DesktopContext,
    link: &Assistant,
    action: Action,
) -> Result<Option<Record>> {
    let dir = home(context);
    let mut record = load(&dir)?.context("Pair the assistant link first")?;
    match action {
        Action::Check => {
            let answer = hardware::device(&dir.join(STATE)).await;
            match approval(answer)? {
                Approval::Given { workspace } => record = approved(context, record, workspace)?,
                Approval::Awaited => anyhow::bail!(
                    "Waiting for your approval in the browser; check the code there matches"
                ),
                Approval::Ended => anyhow::bail!(CODE_ENDED),
            }
        }
        Action::OpenApproval => {
            let now = now()?;
            ensure!(
                record.expires_at.is_some_and(|expiry| now < expiry),
                CODE_ENDED
            );
            let uri = record
                .verification_uri
                .as_deref()
                .context("No approval is pending")?;
            context.app.opener().open_url(uri, None::<&str>)?;
        }
        Action::NewCode => record = new_code(context, record).await?,
        Action::TurnOn => {
            start(&context.app, &record)?;
            record.on = true;
            write(&dir, RECORD, &record)?;
        }
        Action::TurnOff => {
            link.halt()?;
            record.on = false;
            write(&dir, RECORD, &record)?;
        }
        Action::Manage => {
            let url = format!("{}/integrations/assistant", record.approval_origin);
            context.app.opener().open_url(url, None::<&str>)?;
        }
        Action::Forget => {
            link.halt()?;
            for name in [STATE, CONFIG, DECLARATION, RECORD] {
                remove(&dir.join(name))?;
            }
            return Ok(None);
        }
    }
    Ok(Some(record))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt as _;

    fn pairing() -> Pairing {
        Pairing {
            verification_uri: "https://agora.example.com/bridge-pair#ABCD".into(),
            expires_in: 600,
            interval: 5,
            code: "ABCD".into(),
        }
    }

    fn choice() -> Choice {
        Choice {
            codex: "/bin/ls".into(),
            chat: "01a2707d-632e-7712-b867-c7baaa4bd3bb".into(),
            chat_title: Some("The orders".into()),
        }
    }

    #[test]
    fn a_new_link_waits_for_its_approval_and_is_off() {
        let record = pending(
            "https://agora.example.com".into(),
            choice(),
            &pairing(),
            100,
        );
        assert_eq!(record.expires_at, Some(700));
        assert_eq!(record.workspace, None);
        assert!(!record.on);
    }

    #[test]
    fn settings_are_kept_for_their_owner_alone_and_read_back() -> Result<()> {
        let dir = std::env::temp_dir().join(format!(
            "nexa-assistant-{}",
            crate::settings::generate_api_key()?
        ));
        assert_eq!(load(&dir)?, None);
        let record = pending("https://a.example.com".into(), choice(), &pairing(), 1);
        write(&dir, RECORD, &record)?;
        assert_eq!(load(&dir)?, Some(record));
        let mode = |path: &Path| std::fs::metadata(path).map(|m| m.permissions().mode() & 0o777);
        assert_eq!(mode(&dir)?, 0o700);
        assert_eq!(mode(&dir.join(RECORD))?, 0o600);
        remove(&dir.join(RECORD))?;
        remove(&dir.join(RECORD))?;
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn a_choice_is_a_program_that_exists_and_a_named_chat() {
        assert!(check_choice(Path::new("/bin/ls"), "Fable and I").is_ok());
        assert!(check_choice(Path::new("codex"), "x").is_err());
        assert!(check_choice(Path::new("/nowhere/codex"), "x").is_err());
        assert!(check_choice(Path::new("/bin/ls"), "").is_err());
    }

    fn answered(status: &str, workspace: Option<&str>) -> Result<Device, hardware::Error> {
        Ok(serde_json::from_value(serde_json::json!({
            "id": "a-device",
            "status": status,
            "device_class": "gateway",
            "tenant_slug": workspace,
        }))?)
    }

    fn refused(status: u16) -> Result<Device, hardware::Error> {
        Err(hardware::Error::Http {
            status,
            refusal: None,
        })
    }

    #[test]
    fn a_code_that_ended_is_told_from_one_that_waits_and_from_an_agora_that_fails() -> Result<()> {
        assert_eq!(
            approval(answered("active", Some("mine")))?,
            Approval::Given {
                workspace: "mine".into()
            }
        );
        assert_eq!(approval(answered("pending", None))?, Approval::Awaited);
        assert_eq!(approval(refused(410))?, Approval::Ended);
        assert_eq!(approval(refused(401))?, Approval::Ended);
        assert!(approval(refused(502)).is_err());
        assert!(approval(Err(hardware::Error::TimedOut)).is_err());
        assert!(approval(answered("active", None)).is_err());
        Ok(())
    }

    #[test]
    fn what_agora_said_belongs_to_the_process_that_heard_it() -> Result<()> {
        let link = Assistant::default();
        let shown = |link: &Assistant| link.view(None).map(|view| view.agora);
        assert_eq!(shown(&link)?, None);
        link.hear(0, Agora::Off);
        assert_eq!(shown(&link)?, Some(Agora::Off));
        link.halt()?;
        assert_eq!(shown(&link)?, None);
        link.hear(0, Agora::On);
        assert_eq!(shown(&link)?, None);
        link.hear(1, Agora::On);
        link.note(1, "it stopped".into());
        assert_eq!(shown(&link)?, None);
        Ok(())
    }

    #[test]
    fn a_link_paired_before_its_chat_had_a_title_is_still_read() -> Result<()> {
        let record = pending("https://a.example.com".into(), choice(), &pairing(), 1);
        let mut saved = serde_json::to_value(&record)?;
        if let Some(fields) = saved.as_object_mut() {
            fields.remove("chat_title");
        }
        let read: Record = serde_json::from_value(saved)?;
        assert_eq!(read.chat_title, None);
        assert_eq!(read.chat, record.chat);
        Ok(())
    }

    #[test]
    fn the_command_line_the_chatgpt_app_carries_is_among_the_usual_places() {
        let places = usual_places(Path::new("/home/me"));
        assert_eq!(places[0], Path::new("/home/me/.local/bin/codex"));
        assert!(places[3].starts_with("/Applications/ChatGPT.app"));
        assert!(places[4].starts_with("/home/me/Applications/ChatGPT.app"));
    }
}
